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
//! A brick is opened when a voxel of it first changes, once, and not before.
//! That is when the stroke's record takes it as it was and when voxels that
//! another copy of the body holds are copied ([`crate::brick::Voxels`]). So
//! one that an edit visits and leaves as it was is neither made dense nor
//! copied, and stays shared.
//!
//! The field has a write of its own (`Volume::edit_planned_across_cores`):
//! its edits take runs of voxels and leave out settled ones. The plan, and
//! the voxels of a dense brick with what is kept of them for the record, are
//! the parts all three share.

use glam::IVec3;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::brick::{BRICK_VOXELS, BrickCoord, brick_index};
use crate::mask::MaskBrick;
use crate::paint::field::{BARE, PaintBrick, Rgba};
use crate::tally::{self, Grid, voxels_between};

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
    fn at(&self, index: usize) -> Self::Value;
    /// The brick's voxels to write some of, made dense if it was a tile.
    fn open(&mut self) -> &mut [Self::Value; BRICK_VOXELS];
    /// The brick as it is, for the record of the stroke about to write it.
    fn before_a_write(&self) -> Self;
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
    fn at(&self, index: usize) -> u8 {
        self.byte_at(index)
    }

    fn open(&mut self) -> &mut [u8; BRICK_VOXELS] {
        MaskBrick::open(self)
    }

    fn before_a_write(&self) -> Self {
        MaskBrick::before_a_write(self)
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
    fn at(&self, index: usize) -> Rgba {
        self.rgba_at(index)
    }

    fn open(&mut self) -> &mut [Rgba; BRICK_VOXELS] {
        PaintBrick::open(self)
    }

    fn before_a_write(&self) -> Self {
        PaintBrick::before_a_write(self)
    }
}

/// What the open stroke has recorded of a grid: each brick it changed as it
/// was before, `None` for one that was not there.
pub(crate) type Recorded<B> = FxHashMap<BrickCoord, Option<B>>;

/// A brick out of its map while an edit writes it.
struct Lifted<B> {
    /// The brick, or the tile that one which is not there reads as.
    brick: B,
    /// Whether it was in the map.
    there: bool,
}

impl<B: SideBrick> Lifted<B> {
    /// Lift the brick at `coord` out of `bricks`.
    ///
    /// A tile is left in its place and not a gap: thousands of removals a
    /// stroke leave enough deletion markers in the table to cost 20 percent
    /// of it, measured on the field's.
    fn out_of(bricks: &mut FxHashMap<BrickCoord, B>, coord: BrickCoord) -> Self {
        let absent = B::tile(B::ABSENT);
        match bricks.get_mut(&coord) {
            Some(held) => Lifted { brick: std::mem::replace(held, absent), there: true },
            None => Lifted { brick: absent, there: false },
        }
    }
}

/// One brick while an edit writes it.
pub(crate) struct Opened<'a, B: SideBrick> {
    voxels: Held<'a, B>,
    /// [`Lifted::there`].
    there: bool,
    /// What the open stroke recorded of it, if it has.
    recorded: Option<&'a Option<B>>,
    /// Whether a stroke is open and has yet to record this brick, and so
    /// wants it as it was before the first voxel changes.
    unrecorded: bool,
    /// The brick as it was, for a stroke that has yet to record it and is
    /// changing it: `None` inside for one that was not there.
    prior: Option<Option<B>>,
}

/// Where an edit reads and writes the voxels of its brick.
enum Held<'a, B: SideBrick> {
    /// Nothing has changed: the brick.
    AsItWas(&'a mut B),
    /// Something has: the brick's voxels, which nobody else holds. Kept for
    /// the rest of the edit, so that whether another copy of the body shares
    /// them is asked once a brick and not once a voxel.
    ToWrite(&'a mut [B::Value]),
}

impl<'a, B: SideBrick> Opened<'a, B> {
    fn new(
        lifted: &'a mut Lifted<B>,
        recorder: Option<&'a Recorded<B>>,
        coord: BrickCoord,
    ) -> Self {
        let recorded = recorder.and_then(|recorder| recorder.get(&coord));
        Self {
            voxels: Held::AsItWas(&mut lifted.brick),
            there: lifted.there,
            recorded,
            unrecorded: recorder.is_some() && recorded.is_none(),
            prior: None,
        }
    }

    /// What the voxel at `index` holds.
    #[inline]
    pub(crate) fn held(&self, index: usize) -> B::Value {
        match &self.voxels {
            Held::ToWrite(voxels) => voxels[index],
            Held::AsItWas(brick) => brick.at(index),
        }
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
        if let Held::AsItWas(_) = self.voxels {
            self.open();
        }
        if let Held::ToWrite(voxels) = &mut self.voxels {
            voxels[index] = value;
        }
    }

    /// Take the brick for the record and open it, at its first change.
    ///
    /// Out of line, so that [`Opened::put`] stays small enough to be made
    /// part of the loop that calls it for every voxel. An edit that went over
    /// a whole masked and painted ball and changed nothing took 20.6 ms with
    /// this in line, and 7.9 without.
    #[cold]
    #[inline(never)]
    fn open(&mut self) {
        self.voxels = match std::mem::replace(&mut self.voxels, Held::ToWrite(&mut [])) {
            Held::AsItWas(brick) => {
                if self.unrecorded {
                    self.prior = Some(self.there.then(|| brick.before_a_write()));
                }
                Held::ToWrite(brick.open())
            }
            opened => opened,
        };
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

    /// What the edit did, with the brick and the stroke's record let go of.
    fn close(self) -> Written<B> {
        Written { changed: matches!(self.voxels, Held::ToWrite(_)), prior: self.prior }
    }
}

/// What an edit did to one brick.
struct Written<B> {
    changed: bool,
    /// See [`Opened::prior`].
    prior: Option<Option<B>>,
}

impl<B: SideBrick> Written<B> {
    /// Put the brick back, and what it was into the stroke's record.
    /// Whether it changed.
    fn put_back(
        self,
        lifted: Lifted<B>,
        bricks: &mut FxHashMap<BrickCoord, B>,
        recorder: Option<&mut Recorded<B>>,
        coord: BrickCoord,
    ) -> bool {
        if lifted.there || self.changed {
            bricks.insert(coord, lifted.brick);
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
    let write = |visit: &mut Visit<T>, lifted: &mut Lifted<B>, recorder: Option<&Recorded<B>>| {
        let mut opened = Opened::new(lifted, recorder, visit.coord);
        edit(visit, &mut opened);
        opened.close()
    };
    if !across || super::shortcuts_off() {
        return visits
            .iter_mut()
            .map(|visit| {
                let mut lifted = Lifted::out_of(bricks, visit.coord);
                let written = write(visit, &mut lifted, recorder.as_ref());
                written.put_back(lifted, bricks, recorder.as_mut(), visit.coord)
            })
            .collect();
    }

    // Lifted out on this thread, a pointer move each; written wherever; and
    // put back on this thread.
    let mut lifted: Vec<Lifted<B>> =
        visits.iter().map(|visit| Lifted::out_of(bricks, visit.coord)).collect();
    let recorded = recorder.as_ref();
    let written: Vec<Written<B>> = visits
        .par_iter_mut()
        .zip(lifted.par_iter_mut())
        .map(|(visit, lifted)| write(visit, lifted, recorded))
        .collect();
    visits
        .iter()
        .zip(lifted.into_iter().zip(written))
        .map(|(visit, (lifted, written))| {
            written.put_back(lifted, bricks, recorder.as_mut(), visit.coord)
        })
        .collect()
}
