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
//! [`Lifted`], a brick out of its map and opened at its first change, are the
//! parts all three share.

use glam::IVec3;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, OUTSIDE, brick_index};
use crate::mask::MaskBrick;
use crate::paint::field::{BARE, PaintBrick, Rgba};
use crate::tally::{Grid, Visited};

use super::altered::{Altered, Row, row_at};
use super::kept::KeptBricks;
use super::plan::Visit;
use super::settled::{Bits, NO_BITS};
use super::{Held, Leave};

/// A brick of one of a body's three grids, the field, the mask and the paint:
/// a tile of one value, or a value a voxel.
pub(crate) trait GridBrick: Clone + Send + Sync {
    type Value: Copy + PartialEq + Send + Sync + bytemuck::NoUninit;
    const GRID: Grid;
    /// What a voxel of a brick that is not there holds.
    const ABSENT: Self::Value;
    /// Voxels to visit from which an edit goes across the cores.
    ///
    /// Each grid has its own, measured with its own brushes
    /// (`what_a_stamp_across_the_cores_costs`; `docs/PERFORMANCE.md`, under
    /// issue 667). The mask's and the paint's are far below the field's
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
    /// The brick as it is, for the record of the stroke about to write it.
    fn before_a_write(&self) -> Self;
}

/// A brick of a grid beside the field, which keeps what is asked of it whole
/// ([`KeptBricks`]).
pub(crate) trait SideBrick: GridBrick {
    /// The one value every voxel of the brick holds, if there is one.
    fn one_value(&self) -> Option<Self::Value>;
    /// Every voxel of the brick added up, for what is asked of the whole grid
    /// ([`KeptBricks::sum`]).
    fn sum(&self) -> u64;
}

/// Where a brick is lifted out of to be written, and put back.
pub(crate) trait Bricks<B> {
    /// Lift the brick at `coord` out, to be written and put back by
    /// [`Bricks::put_back`]. A tile is left in its place and not a gap:
    /// thousands of removals a stroke leave enough deletion markers in the
    /// table to cost 20 percent of it, measured on the field's.
    fn lift(&mut self, coord: BrickCoord) -> Option<B>;
    /// Put back a brick that was lifted out, and whether it changed.
    fn put_back(&mut self, coord: BrickCoord, brick: B, changed: bool);
}

/// The field's, which keeps nothing about itself here.
impl<B: GridBrick> Bricks<B> for FxHashMap<BrickCoord, B> {
    fn lift(&mut self, coord: BrickCoord) -> Option<B> {
        let held = self.get_mut(&coord)?;
        Some(std::mem::replace(held, B::tile(B::ABSENT)))
    }

    fn put_back(&mut self, coord: BrickCoord, brick: B, _: bool) {
        self.insert(coord, brick);
    }
}

impl GridBrick for Brick {
    type Value = f32;
    const GRID: Grid = Grid::Field;
    const ABSENT: f32 = OUTSIDE;
    const ACROSS_FROM: i64 = super::plan::PARALLEL_VOXEL_THRESHOLD;

    fn tile(value: f32) -> Self {
        Brick::Uniform(value)
    }

    #[inline]
    fn held(&self) -> Held<'_, f32> {
        Held::of(Some(self))
    }

    #[inline]
    fn at(&self, index: usize) -> f32 {
        match self {
            Brick::Uniform(value) => *value,
            Brick::Dense(data) => data[index],
        }
    }

    fn open(&mut self) -> &mut [f32; BRICK_VOXELS] {
        Brick::open(self)
    }

    fn before_a_write(&self) -> Self {
        Brick::before_a_write(self)
    }
}

impl GridBrick for MaskBrick {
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
        self.byte_at(index)
    }

    fn open(&mut self) -> &mut [u8; BRICK_VOXELS] {
        MaskBrick::open(self)
    }

    fn before_a_write(&self) -> Self {
        MaskBrick::before_a_write(self)
    }
}

impl SideBrick for MaskBrick {
    fn one_value(&self) -> Option<u8> {
        self.is_collapsible()
    }

    /// The bytes as they are stored: [`crate::MaskField`] applies the polarity
    /// to the sum.
    fn sum(&self) -> u64 {
        match self {
            MaskBrick::Uniform(value) => u64::from(*value) * BRICK_VOXELS as u64,
            // In runs that a `u16` cannot overflow in, so that the compiler
            // does several bytes at once.
            MaskBrick::Dense(data) => data
                .chunks(128)
                .map(|run| u64::from(run.iter().map(|byte| u16::from(*byte)).sum::<u16>()))
                .sum(),
        }
    }
}

impl GridBrick for PaintBrick {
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

    fn open(&mut self) -> &mut [Rgba; BRICK_VOXELS] {
        PaintBrick::open(self)
    }

    fn before_a_write(&self) -> Self {
        PaintBrick::before_a_write(self)
    }
}

impl SideBrick for PaintBrick {
    fn one_value(&self) -> Option<Rgba> {
        self.is_collapsible()
    }

    /// Nothing asks what paint adds up to.
    #[inline]
    fn sum(&self) -> u64 {
        0
    }
}

/// What the open stroke has recorded of a grid: each brick it changed as it
/// was before, `None` for one that was not there.
pub(crate) type Recorded<B> = FxHashMap<BrickCoord, Option<B>>;

/// A brick out of its map while an edit writes it, and what the edit did.
pub(super) struct Lifted<B> {
    /// The brick, or the tile that one which is not there reads as.
    pub(super) brick: B,
    /// Whether it was in the map.
    there: bool,
    /// Whether a stroke is open and has yet to record this brick, and so
    /// wants it as it was before the first voxel changes.
    unrecorded: bool,
    /// The brick as it was, for that stroke, once it has changed: `None`
    /// inside for one that was not there.
    prior: Option<Option<B>>,
    changed: bool,
}

impl<B: GridBrick> Lifted<B> {
    /// Lift the brick at `coord` out of `bricks`: [`Bricks::lift`].
    pub(super) fn out_of(
        bricks: &mut impl Bricks<B>,
        recorder: Option<&Recorded<B>>,
        coord: BrickCoord,
    ) -> Self {
        let lifted = bricks.lift(coord);
        let there = lifted.is_some();
        let brick = lifted.unwrap_or_else(|| B::tile(B::ABSENT));
        let unrecorded = recorder.is_some_and(|recorder| !recorder.contains_key(&coord));
        Lifted { brick, there, unrecorded, prior: None, changed: false }
    }

    /// The voxels to write, at the brick's first change, and the brick as it
    /// was, kept for the record of a stroke that has yet to have it.
    ///
    /// Out of line, so that [`Opened::put`] stays small enough to be made
    /// part of the loop that calls it for every voxel. An edit that went over
    /// a whole masked and painted ball and changed nothing took 20.6 ms with
    /// this in line, and 7.9 without.
    #[cold]
    #[inline(never)]
    pub(super) fn open(&mut self) -> (&mut [B::Value; BRICK_VOXELS], Option<&Option<B>>) {
        self.changed = true;
        if self.unrecorded {
            self.prior = Some(self.there.then(|| self.brick.before_a_write()));
        }
        (self.brick.open(), self.prior.as_ref())
    }

    /// Put the brick back into its map, and what it was into the stroke's
    /// record.
    pub(super) fn put_back(
        self,
        bricks: &mut impl Bricks<B>,
        recorder: Option<&mut Recorded<B>>,
        coord: BrickCoord,
    ) {
        if self.there || self.changed {
            bricks.put_back(coord, self.brick, self.changed);
        }
        if let (Some(prior), Some(recorder)) = (self.prior, recorder) {
            recorder.insert(coord, prior);
        }
    }
}

/// One brick while an edit writes it.
///
/// Two references and nothing to let go of, so that the loop over the voxels
/// can keep them in registers. With the record in here, a stamp of paint of
/// 10 mm at 0.0625 mm took 8% more.
pub(crate) struct Opened<'a, B: GridBrick> {
    voxels: Writing<'a, B>,
    /// What the open stroke recorded of the brick, if it has.
    recorded: Option<&'a Option<B>>,
}

/// Where an edit reads and writes the voxels of its brick.
pub(super) enum Writing<'a, B: GridBrick> {
    /// Nothing has changed: the brick.
    AsItWas(&'a mut Lifted<B>),
    /// Something has: the brick's voxels, which nobody else holds. Kept for
    /// the rest of the edit, so that whether another copy of the body shares
    /// them is asked once a brick and not once a voxel.
    ToWrite(&'a mut [B::Value]),
}

impl<B: GridBrick> Opened<'_, B> {
    /// What the voxel at `index` holds.
    #[inline]
    pub(crate) fn held(&self, index: usize) -> B::Value {
        match &self.voxels {
            Writing::ToWrite(voxels) => voxels[index],
            Writing::AsItWas(lifted) => lifted.brick.at(index),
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
        if let Writing::AsItWas(_) = self.voxels
            && let Writing::AsItWas(lifted) =
                std::mem::replace(&mut self.voxels, Writing::ToWrite(&mut []))
        {
            self.voxels = Writing::ToWrite(lifted.open().0);
        }
        if let Writing::ToWrite(voxels) = &mut self.voxels {
            voxels[index] = value;
        }
    }

    /// The row that begins at `index`, as it is.
    #[inline]
    fn row(&self, index: usize) -> Row<B::Value> {
        match &self.voxels {
            Writing::ToWrite(voxels) => *row_at(voxels, index),
            Writing::AsItWas(lifted) => lifted.brick.held().row(index),
        }
    }

    /// Every voxel of the inclusive box `lo..=hi` of the brick at `coord`,
    /// X fastest, with its index in the brick; and what `each` changed of
    /// them.
    #[inline]
    pub(crate) fn each_voxel(
        &mut self,
        coord: BrickCoord,
        lo: IVec3,
        hi: IVec3,
        each: impl FnMut(&mut Self, IVec3, usize),
    ) -> Altered {
        self.each_voxel_but(&NO_BITS, coord, lo, hi, each)
    }

    /// What `leave` says of the brick, for [`Opened::each_voxel_but`]: the
    /// voxels that the edit would give back as they are. See
    /// [`Volume::edit_voxels_leaving`].
    ///
    /// [`Volume::edit_voxels_leaving`]: crate::Volume::edit_voxels_leaving
    pub(crate) fn left(&self, coord: BrickCoord, leave: Option<&Leave<'_, B::Value>>) -> Bits {
        let mut left = NO_BITS;
        if let (Some(leave), Writing::AsItWas(lifted)) = (leave, &self.voxels)
            && !super::shortcuts_off()
        {
            leave(coord, lifted.brick.held(), &mut left);
        }
        left
    }

    /// [`Opened::each_voxel`], passing over the voxels with a bit in `left`.
    #[inline]
    pub(crate) fn each_voxel_but(
        &mut self,
        left: &Bits,
        coord: BrickCoord,
        lo: IVec3,
        hi: IVec3,
        mut each: impl FnMut(&mut Self, IVec3, usize),
    ) -> Altered {
        let mut visited = Visited::of(B::GRID);
        let origin = coord.origin();
        let mut altered = Altered::NONE;
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                let row = brick_index(0, (y - origin.y) as usize, (z - origin.z) as usize);
                let left = left[row / BRICK_DIM];
                let (from, count) = (lo.x - origin.x, hi.x - lo.x + 1);
                let wanted = !left & (u32::MAX >> (BRICK_DIM as i32 - count)) << from;
                if wanted == 0 {
                    continue;
                }
                visited.add(|| wanted.count_ones() as usize);
                let known = altered.holds(IVec3::new(lo.x, y, z), IVec3::new(hi.x, y, z));
                let was = (!known).then(|| self.row(row));
                for x in lo.x..=hi.x {
                    if left >> (x - origin.x) & 1 != 0 {
                        continue;
                    }
                    let voxel = IVec3::new(x, y, z);
                    let local = voxel - origin;
                    let index = brick_index(local.x as usize, local.y as usize, local.z as usize);
                    each(self, voxel, index);
                }
                if let (Writing::ToWrite(voxels), Some(was)) = (&self.voxels, &was) {
                    altered.row(IVec3::new(origin.x, y, z), was, row_at(voxels, row));
                }
            }
        }
        altered
    }
}

/// Write the visited bricks of one grid with `edit`, which says what it
/// changed of each, and hand that on.
///
/// Across the cores from [`GridBrick::ACROSS_FROM`] voxels, and one brick
/// after another below it or where there is one brick.
pub(crate) fn write_bricks<B: SideBrick, T: Send>(
    bricks: &mut KeptBricks<B>,
    recorder: &mut Option<Recorded<B>>,
    visits: &mut [Visit<T>],
    edit: impl Fn(&mut Visit<T>, &mut Opened<'_, B>) -> Altered + Sync,
) -> Vec<Altered> {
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
        let recorded = recorder.and_then(|recorder| recorder.get(&visit.coord));
        let altered = edit(visit, &mut Opened { voxels: Writing::AsItWas(lifted), recorded });
        debug_assert_eq!(altered.is_none(), !lifted.changed, "opened at its first change");
        altered
    };
    if !across || super::shortcuts_off() {
        return visits
            .iter_mut()
            .map(|visit| {
                let mut lifted = Lifted::out_of(bricks, recorder.as_ref(), visit.coord);
                let altered = write(visit, &mut lifted, recorder.as_ref());
                lifted.put_back(bricks, recorder.as_mut(), visit.coord);
                altered
            })
            .collect();
    }

    // Lifted out on this thread, a pointer move each; written wherever; and
    // put back on this thread.
    let recorded = recorder.as_ref();
    let mut lifted: Vec<Lifted<B>> =
        visits.iter().map(|visit| Lifted::out_of(bricks, recorded, visit.coord)).collect();
    let altered = visits
        .par_iter_mut()
        .zip(lifted.par_iter_mut())
        .map(|(visit, lifted)| write(visit, lifted, recorded))
        .collect();
    for (visit, lifted) in visits.iter().zip(lifted) {
        lifted.put_back(bricks, recorder.as_mut(), visit.coord);
    }
    altered
}
