// SPDX-License-Identifier: AGPL-3.0-only

//! The one way an edit writes the grids a body has beside its field: the
//! mask, and each layer of the paint.
//!
//! An edit hands over the bricks it visits, planned by [`super::plan`] or
//! worked out by a stroke that knows its own, and a function that writes one
//! of them through an [`Opened`]. Here each brick is lifted out of its map,
//! written, on this thread or across the cores, and put back with the open
//! stroke's undo record of it. What a voxel holds afterwards does not depend
//! on which core wrote it, since each brick is written by one hand from what
//! it held and from what the edit only reads.
//!
//! A brick is opened and copied when a voxel of it first changes and not
//! before. So one that an edit visits and leaves as it was is never made
//! dense and there is nothing to put back.
//!
//! The field has a write of its own (`Volume::edit_planned_across_cores`).
//! Its dense bricks are shared between copies of a body until one is
//! written, so what its undo record keeps is a pointer taken before the
//! write; and its edits take runs of voxels and leave out settled ones. The
//! plan is the part all three share.

use glam::IVec3;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::brick::{BRICK_VOXELS, BrickCoord, brick_index};
use crate::mask::MaskBrick;
use crate::paint::field::{BARE, PaintBrick, Rgba};
use crate::tally::{self, Grid, voxels_between};

use super::Held;
use super::plan::Visit;

/// A brick of a grid beside the field: a tile of one value, or a value a
/// voxel.
pub(crate) trait SideBrick: Clone + Send + Sync {
    type Value: Copy + PartialEq + Send + Sync;
    const GRID: Grid;
    /// What a voxel of a brick that is not there holds.
    const ABSENT: Self::Value;
    /// Voxels to visit from which an edit goes across the cores.
    ///
    /// Each grid has its own, measured with its own brushes
    /// (`what_a_stamp_across_the_cores_costs`; `docs/PERFORMANCE.md`, under
    /// issue 667), and far below the field's
    /// ([`super::plan::PARALLEL_VOXEL_THRESHOLD`]): a voxel of these costs a
    /// lookup of the field or a pigment's blend, where the field's edits
    /// take a run of voxels at a time.
    const ACROSS_FROM: i64;

    fn tile(value: Self::Value) -> Self;
    /// All of it as a read sees it, for a reader of many of its voxels.
    fn held(&self) -> Held<'_, Self::Value>;
    fn at(&self, index: usize) -> Self::Value;
    /// The brick's voxels to write some of, made dense if it was a tile.
    fn open(&mut self) -> &mut [Self::Value; BRICK_VOXELS];
}

impl SideBrick for MaskBrick {
    type Value = u8;
    const GRID: Grid = Grid::Mask;
    const ABSENT: u8 = crate::mask::UNMASKED;
    /// A stamp of 8 voxels of radius loses by the cores and one of 12 gains.
    const ACROSS_FROM: i64 = BRICK_VOXELS as i64 / 4;

    fn tile(value: u8) -> Self {
        MaskBrick::Uniform(value)
    }

    #[inline]
    fn held(&self) -> Held<'_, u8> {
        match self {
            MaskBrick::Uniform(value) => Held::Uniform(*value),
            MaskBrick::Dense(data) => Held::Dense(data),
        }
    }

    #[inline]
    fn at(&self, index: usize) -> u8 {
        match self {
            MaskBrick::Uniform(value) => *value,
            MaskBrick::Dense(data) => data[index],
        }
    }

    #[inline]
    fn open(&mut self) -> &mut [u8; BRICK_VOXELS] {
        MaskBrick::open(self)
    }
}

impl SideBrick for PaintBrick {
    type Value = Rgba;
    const GRID: Grid = Grid::Paint;
    const ABSENT: Rgba = BARE;
    /// A stamp of 4 voxels of radius loses by the cores and one of 6 gains.
    const ACROSS_FROM: i64 = BRICK_VOXELS as i64 / 16;

    fn tile(value: Rgba) -> Self {
        PaintBrick::Uniform(value)
    }

    #[inline]
    fn held(&self) -> Held<'_, Rgba> {
        match self {
            PaintBrick::Uniform(value) => Held::Uniform(*value),
            PaintBrick::Dense(data) => Held::Dense(data),
        }
    }

    #[inline]
    fn at(&self, index: usize) -> Rgba {
        self.rgba_at(index)
    }

    #[inline]
    fn open(&mut self) -> &mut [Rgba; BRICK_VOXELS] {
        PaintBrick::open(self)
    }
}

/// What the open stroke has recorded of a grid: each brick it changed as it
/// was before, `None` for one that was not there.
pub(crate) type Recorded<B> = FxHashMap<BrickCoord, Option<B>>;

/// One brick while an edit writes it.
pub(crate) struct Opened<'a, B: SideBrick> {
    /// The brick, lifted out of its map. `None` while there is none.
    brick: Option<B>,
    /// What the open stroke recorded of it, if it has.
    recorded: Option<&'a Option<B>>,
    /// Whether a stroke is open and has yet to record this brick, and so
    /// wants it as it was before the first voxel changes.
    unrecorded: bool,
    changed: bool,
    prior: Option<B>,
}

impl<'a, B: SideBrick> Opened<'a, B> {
    /// Lift the brick at `coord` out of `bricks`.
    ///
    /// A tile is left in its place and not a gap: thousands of removals a
    /// stroke leave enough deletion markers in the table to cost 20 percent
    /// of it, measured on the field's.
    fn lift(
        bricks: &mut FxHashMap<BrickCoord, B>,
        recorder: Option<&'a Recorded<B>>,
        coord: BrickCoord,
    ) -> Self {
        let recorded = recorder.and_then(|recorder| recorder.get(&coord));
        Self {
            brick: bricks.get_mut(&coord).map(|held| std::mem::replace(held, B::tile(B::ABSENT))),
            recorded,
            unrecorded: recorder.is_some() && recorded.is_none(),
            changed: false,
            prior: None,
        }
    }

    /// What the voxel at `index` holds.
    #[inline]
    pub(crate) fn held(&self, index: usize) -> B::Value {
        self.brick.as_ref().map_or(B::ABSENT, |brick| brick.at(index))
    }

    /// What it held before the open stroke, which is what it holds where
    /// the stroke has not changed this brick, or none is open. For an edit
    /// that asks it of a voxel before it writes that voxel.
    #[inline]
    pub(crate) fn before(&self, index: usize) -> B::Value {
        match self.recorded {
            None => self.held(index),
            Some(before) => before.as_ref().map_or(B::ABSENT, |brick| brick.at(index)),
        }
    }

    /// Write `value`, and nothing if the voxel holds it already.
    #[inline]
    pub(crate) fn put(&mut self, index: usize, value: B::Value) {
        if self.held(index) == value {
            return;
        }
        if !self.changed {
            self.changed = true;
            if self.unrecorded {
                self.prior = self.brick.clone();
            }
        }
        self.brick.get_or_insert_with(|| B::tile(B::ABSENT)).open()[index] = value;
    }

    /// Every voxel of the inclusive box `lo..=hi` of the brick at `coord`,
    /// X fastest, with its index in the brick.
    #[inline]
    pub(crate) fn each_voxel(
        &mut self,
        coord: BrickCoord,
        lo: IVec3,
        hi: IVec3,
        mut each: impl FnMut(&mut Self, IVec3, usize),
    ) {
        tally::visited(B::GRID, || voxels_between(lo, hi));
        let origin = coord.origin();
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let voxel = IVec3::new(x, y, z);
                    let local = voxel - origin;
                    let index = brick_index(local.x as usize, local.y as usize, local.z as usize);
                    each(self, voxel, index);
                }
            }
        }
    }

    /// Let go of the stroke's record, to write to it.
    fn close(self) -> Closed<B> {
        let Self { brick, changed, unrecorded, prior, .. } = self;
        Closed { brick, changed, prior: (changed && unrecorded).then_some(prior) }
    }
}

/// One brick written, on its way back.
struct Closed<B> {
    brick: Option<B>,
    changed: bool,
    /// The brick as it was, for a stroke that has yet to record it.
    prior: Option<Option<B>>,
}

impl<B: SideBrick> Closed<B> {
    /// Put the brick back, and what it was into the stroke's record.
    /// Whether it changed.
    fn put_back(
        self,
        bricks: &mut FxHashMap<BrickCoord, B>,
        recorder: Option<&mut Recorded<B>>,
        coord: BrickCoord,
    ) -> bool {
        if let Some(brick) = self.brick {
            bricks.insert(coord, brick);
        }
        if let (Some(prior), Some(recorder)) = (self.prior, recorder) {
            recorder.insert(coord, prior);
        }
        self.changed
    }
}

/// Write the visited bricks of one grid with `edit`, and say which of the
/// visits changed anything.
///
/// Across the cores from [`SideBrick::ACROSS_FROM`] voxels, and one brick
/// after another below it or where there is one brick.
pub(crate) fn write_bricks<B: SideBrick, T: Send>(
    bricks: &mut FxHashMap<BrickCoord, B>,
    recorder: &mut Option<Recorded<B>>,
    visits: &mut [Visit<T>],
    edit: impl Fn(&mut Visit<T>, &mut Opened<'_, B>) + Sync,
) -> Vec<bool> {
    debug_assert!(
        {
            let mut seen: Vec<[i32; 3]> =
                visits.iter().map(|visit| visit.coord.0.to_array()).collect();
            seen.sort_unstable();
            seen.windows(2).all(|pair| pair[0] != pair[1])
        },
        "each brick at most once"
    );
    debug_assert!(
        visits.iter().all(|visit| {
            visit.lo.cmpge(visit.coord.origin()).all()
                && visit.hi.cmple(visit.coord.max_voxel()).all()
        }),
        "the box edited is inside its brick"
    );
    let voxels: i64 = visits.iter().map(Visit::voxels).sum();
    let across = visits.len() > 1 && voxels >= B::ACROSS_FROM;
    if !across || super::shortcuts_off() {
        return visits
            .iter_mut()
            .map(|visit| {
                let mut opened = Opened::lift(bricks, recorder.as_ref(), visit.coord);
                edit(visit, &mut opened);
                opened.close().put_back(bricks, recorder.as_mut(), visit.coord)
            })
            .collect();
    }

    // Lifted out on this thread, a pointer move each; written wherever; and
    // put back on this thread.
    let mut opened: Vec<Opened<'_, B>> =
        visits.iter().map(|visit| Opened::lift(bricks, recorder.as_ref(), visit.coord)).collect();
    visits
        .par_iter_mut()
        .zip(opened.par_iter_mut())
        .for_each(|(visit, opened)| edit(visit, opened));
    let closed: Vec<Closed<B>> = opened.into_iter().map(Opened::close).collect();
    visits
        .iter()
        .zip(closed)
        .map(|(visit, closed)| closed.put_back(bricks, recorder.as_mut(), visit.coord))
        .collect()
}
