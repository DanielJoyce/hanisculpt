// SPDX-License-Identifier: AGPL-3.0-only

//! The sparse brick volume: storage, sampling, editing and dirty tracking.

use contracts::debug_requires;
use glam::{IVec3, Vec3};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::apron::ApronBuffer;
use crate::brick::{
    APRON_DIM, APRON_HALO, APRON_VOXELS, BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, INSIDE,
    NARROW_BAND, OUTSIDE, Stored, apron_index, brick_index,
};
use crate::mask::{self, MaskBrick, MaskField, MaskSlab, PROTECTED, UNMASKED};
use crate::mesh::{BrickMesh, MeshScratch, mesh_apron, within_cells};
use crate::paint::field::{PaintBrick, PaintField};
use crate::progress::{Steps, Told};
use crate::region::FieldRegion;
use crate::tally::{self, Grid, Part};
use crate::undo::{StrokeEdit, loose, unpacked};

// The voxels of a brick with detail in it that an edit cannot change. See
// `volume/settled.rs`.
pub(crate) mod settled;
pub use settled::Settled;

// Which bricks of a box an edit opens, for the field, the mask and the paint
// alike. See `volume/plan.rs`.
pub(crate) mod plan;
pub(crate) use plan::Visit;
pub use plan::{BrickPreview, BrickVerdict};
use plan::{PARALLEL_VOXEL_THRESHOLD, Plan, visits_of};

// What a write changed of a brick, which is what is marked for the remesh.
// See `volume/altered.rs`.
mod altered;

// The bricks to be meshed again, and where in each the paint changed.
mod dirty;
pub(crate) use altered::Altered;
use altered::{Row, row_to_write};

// The bricks of the mask and of a layer of paint, and what is asked of all of
// them at a move or a release. See `volume/kept.rs`.
pub(crate) mod kept;
// The one way the mask and the paint are written, across the cores or not.
// See `volume/side_write.rs`.
pub(crate) mod side_write;
use side_write::{Lifted, Recorded, Writing};
// The write of all three grids in one pass, for an edit that moves them by one
// warp. See `volume/together.rs`.
pub(crate) mod together;

// How a vertex reads the mask, the paint and the finish round it. See
// `volume/corners.rs`.
pub(crate) mod corners;

// The doors an edit of the mask goes through. See `volume/mask_edit.rs`.
mod mask_edit;

// The voxels of a brick that matter to an edit of the paint, as bits. See
// `volume/near.rs`.
mod near;
pub(crate) use near::{MIDDLE, Near, Place, row_of, voxels};
pub(crate) use settled::{
    Around, Bits, Lines, NO_BITS, above_nought, below_nought as solid_in_line, ends as line_ends,
    in_band as line_in_band, settled_lines, worn,
};

// Reading the field between its voxels with the brick it is in kept. See
// `volume/sampler.rs`.
mod sampler;
pub use sampler::{Held, Sampler};

// A region laid onto the mask, added or taken away. See
// `volume/mask_region.rs`.
mod mask_region;
pub use mask_region::RegionOp;

// The marks for the remesh reach as far as a mesh reads. See
// `volume/marks_tests.rs`.
#[cfg(test)]
mod marks_tests;

// The mask's door leaves what every voxel visited on one core leaves. See
// `volume/mask_edit_tests.rs`.
#[cfg(test)]
mod mask_edit_tests;

// The mask is drawn where it is held. See `volume/mask_drawn_tests.rs`.
#[cfg(test)]
mod mask_drawn_tests;

// A body made from another keeps what was set on it. See
// `volume/made_into_tests.rs`.
#[cfg(test)]
mod made_into_tests;

// What reads or writes every voxel gives what a voxel at a time gives. See
// `volume/scan_tests.rs`.
#[cfg(test)]
mod scan_tests;

// A copy of a body shares its dense bricks until one is written. See
// `volume/shared_tests.rs`.
#[cfg(test)]
mod shared_tests;

// What a mask and a layer keep of themselves is what a fresh count finds. See
// `volume/kept_tests.rs`.
#[cfg(test)]
mod kept_tests;
#[cfg(test)]
pub(crate) use settled::without as without_settled;

/// Whether a test has the shortcuts off on this thread: see
/// [`settled::without`]. An edit that has a run of voxels to offer asks, and
/// offers none, so that what a run writes has a voxel at a time to be
/// compared with.
#[cfg(test)]
pub(crate) fn shortcuts_off() -> bool {
    settled::off()
}

#[cfg(not(test))]
#[inline(always)]
pub(crate) fn shortcuts_off() -> bool {
    false
}
use settled::{Ball, Surroundings};

/// Counters for the debug overlay and the memory budget.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct VolumeStats {
    /// Bricks holding a full voxel array.
    pub dense_bricks: usize,
    /// Bricks collapsed to a single tile value, which cost no voxel storage.
    pub uniform_bricks: usize,
    /// Mask bricks, of which [`VolumeStats::mask_dense_bricks`] carry an array.
    ///
    /// Counted apart from the field's bricks rather than folded into them,
    /// because a mask brick can exist where no field brick does -- a protection
    /// value over empty space is exactly what stops Draw growing material there
    /// -- so the two censuses do not cover the same coordinates.
    pub mask_bricks: usize,
    /// Mask bricks holding a full byte array, at 32,768 bytes each.
    pub mask_dense_bricks: usize,
    /// Bytes of mask data, excluding the map that indexes it.
    pub mask_bytes: usize,
    /// Paint bricks a file holds, of which [`VolumeStats::paint_dense_bricks`]
    /// carry an array: the paint and every layer's, and not what a stack is
    /// put together into, which is worked out again on open.
    pub paint_bricks: usize,
    /// Paint bricks holding a full array, at 131,072 bytes each.
    pub paint_dense_bricks: usize,
    /// Bytes of voxel data, mask data, and the maps that index them.
    pub resident_bytes: usize,
}

/// Two censuses summed, every counter of them: a destructure rather than a
/// list of fields, so a counter added to [`VolumeStats`] cannot be left out
/// of a document's totals.
impl std::ops::AddAssign for VolumeStats {
    fn add_assign(&mut self, other: VolumeStats) {
        let VolumeStats {
            dense_bricks,
            uniform_bricks,
            mask_bricks,
            mask_dense_bricks,
            mask_bytes,
            paint_bricks,
            paint_dense_bricks,
            resident_bytes,
        } = other;
        self.dense_bricks += dense_bricks;
        self.uniform_bricks += uniform_bricks;
        self.mask_bricks += mask_bricks;
        self.mask_dense_bricks += mask_dense_bricks;
        self.mask_bytes += mask_bytes;
        self.paint_bricks += paint_bricks;
        self.paint_dense_bricks += paint_dense_bricks;
        self.resident_bytes += resident_bytes;
    }
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    /// How many times [`Volume::duplicated`] has run on THIS thread.
    ///
    /// Read it through [`copies_made_on_this_thread`].
    ///
    /// This exists so that a caller which promises to refuse a copy *before*
    /// allocating it can be held to that promise. The promise is worth a
    /// counter: a copy can come to all the memory of the body it was made of,
    /// as it is written, and a guard that has been hoisted below the copy still
    /// refuses, still reports the right numbers, and still leaves the document
    /// untouched -- so every assertion a test can make about the DOCUMENT
    /// passes either way. Nothing but a count of the copies distinguishes the
    /// two.
    ///
    /// Under `test-support` as well as `cfg(test)`, because the callers that
    /// have to be pinned are the application's.
    ///
    /// **Thread-local rather than a global**, because the test harness runs
    /// tests in parallel threads: a shared counter would make the assertion
    /// race against every other test that duplicates anything.
    static COPIES_MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The value of that counter, for a test that needs to see a copy NOT happen.
///
/// Take it before and after and compare the difference; the absolute value is
/// whatever the rest of the thread has done.
#[cfg(any(test, feature = "test-support"))]
pub fn copies_made_on_this_thread() -> usize {
    COPIES_MADE.with(std::cell::Cell::get)
}

/// What an edit does to a voxel, and where it can, to a run of them at once.
///
/// Every closure of the shape `edit_voxels_where` takes is one, a voxel at a
/// time. An edit with more to offer says so through [`VoxelEdit::run`]: see
/// [`Volume::edit_voxels_by_runs`].
pub trait VoxelEdit: Sync {
    /// Whether the edit works from what each voxel held **before the open
    /// stroke**. One that does is asked through [`VoxelEdit::since`] for
    /// every voxel, and through nothing else.
    const SINCE: bool = false;

    /// The value a voxel is to hold, given what it holds: its coordinate, its
    /// position in the world, its value, and how much of the edit the mask
    /// lets through, in `0..=1`.
    fn voxel(&self, voxel: IVec3, position: Vec3, value: f32, free: f32) -> f32;

    /// Do the edit to a run of voxels along X, the first of them `first` and
    /// their values `values`, all of them under the one `free`. Write what
    /// changes and leave what does not, clamped to the band as a voxel at a
    /// time is. Returns how many voxels from the first were dealt with,
    /// which may be none or fewer than were offered, and whether any of them
    /// changed. The rest are done a voxel at a time.
    ///
    /// What a run writes has to be what [`VoxelEdit::voxel`] would have
    /// written, to the bit: the two are the same edit.
    #[inline(always)]
    fn run(
        &self,
        _first: IVec3,
        _values: &mut [f32],
        _voxel_size: f32,
        _free: f32,
    ) -> (usize, bool) {
        (0, false)
    }

    /// Do the edit to a run of voxels along X as [`VoxelEdit::run`] does,
    /// and to all of it, given what the brick they are in held before the
    /// open stroke as well: `before`, read at `local`, which is where the
    /// first voxel is in the brick, and on along X. With no stroke open it
    /// is `None`, and what a voxel held before is what it holds. A run may
    /// be one voxel. Returns whether any of them changed.
    ///
    /// Read out of the stroke's undo record, which has every brick an edit
    /// writes as it was before the first edit that wrote it, so that an edit
    /// which works from the body as it was needs no copy of its box
    /// ([`Volume::snapshot_before`]): neither the time a copy takes, nor the
    /// memory, nor its bound on how big the box may be.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn since(
        &self,
        first: IVec3,
        values: &mut [f32],
        _before: Option<Held<'_>>,
        _local: IVec3,
        voxel_size: f32,
        free: f32,
    ) -> bool {
        self.run(first, values, voxel_size, free).1
    }
}

impl<F> VoxelEdit for F
where
    F: Fn(IVec3, Vec3, f32, f32) -> f32 + Sync,
{
    #[inline(always)]
    fn voxel(&self, voxel: IVec3, position: Vec3, value: f32, free: f32) -> f32 {
        self(voxel, position, value, free)
    }
}

/// The fewest voxels worth offering to [`VoxelEdit::run`].
const SHORTEST_RUN: i32 = 4;

/// What an edit says of itself: see [`Volume::edit_voxels_leaving`].
pub(crate) type Leave<'a> =
    dyn Fn(BrickCoord, Held<'_>, &mut [u32; BRICK_DIM * BRICK_DIM]) + Sync + 'a;

/// Where the voxels of a brick that an edit is not to visit come from.
#[derive(Clone, Copy)]
enum Skips<'a> {
    /// Nowhere: every voxel of the visit is visited.
    None,
    /// From the field: the voxels settled at an end of the band. Only a
    /// brick with detail in it has any, since one that holds a single value
    /// has been narrowed by the planner already. See `volume/settled.rs`.
    Settled(&'a Surroundings<'a>),
    /// From the edit itself.
    Given(&'a Leave<'a>),
}

impl Skips<'_> {
    /// Fill `lines` with the voxels of one brick not to visit, a bit each.
    /// Returns whether it did: `false` leaves `lines` as it was, to be
    /// passed over.
    fn lines(
        self,
        coord: BrickCoord,
        held: Held<'_>,
        lines: &mut [u32; BRICK_DIM * BRICK_DIM],
    ) -> bool {
        match self {
            Skips::None => false,
            Skips::Settled(_) if matches!(held, Held::Uniform(_)) => false,
            Skips::Settled(surroundings) => {
                surroundings.settled(coord.0, lines);
                true
            }
            Skips::Given(leave) => {
                lines.fill(0);
                leave(coord, held, lines);
                true
            }
        }
    }
}

/// One brick lifted out of the map for the duration of an edit across the
/// cores, and what the edit did to it.
///
/// Taking bricks out is what lets the writing phase hold several mutable bricks
/// at once, and it costs a pointer move each rather than a scan of the volume.
struct Taken {
    visit: Visit,
    lifted: Lifted<Brick>,
    altered: Altered,
}

/// Working space for [`Volume::edit_voxels_where`], kept between calls.
///
/// A stroke lays down thousands of stamps and the budget forbids allocating in
/// that path, so all three buffers live on the volume and are reused.
#[derive(Default)]
struct EditScratch {
    /// Which bricks the last edit visited, and what it knew of them.
    plan: Plan<f32>,
    /// For the edits that leave settled voxels alone: where in `line_store`
    /// the lines of bits of each brick of the plan's grid are, laid out as `fills`
    /// is, and which bricks were asked for. See `volume/settled.rs`.
    lines: Vec<u32>,
    line_store: Vec<Lines>,
    lines_wanted: Vec<BrickCoord>,
    /// Bricks lifted out of the map by the parallel path.
    taken: Vec<Taken>,
}

/// An edit that has been planned and not written: [`Volume::plan_edit`].
pub(crate) struct Planned {
    /// The volume's own, with the plan in it.
    scratch: EditScratch,
    reach: i32,
    use_mask: bool,
    /// The field and the mask that it was planned on: [`Volume::written`].
    written: (u64, u64),
}

impl Planned {
    /// What of a copy of the box `lo` to `hi` the edit can read, reading
    /// `reads` voxels from each it visits.
    fn reads_of(&self, lo: IVec3, hi: IVec3, reads: i32) -> Wanted {
        let visits = self.scratch.plan.visits.iter();
        Wanted::of(lo, hi, reads, visits.map(|visit| (visit.lo, visit.hi)))
    }
}

/// What of a box is wanted of a copy of it: of each brick one box, which
/// holds every part asked for of that brick.
struct Wanted {
    min: IVec3,
    size: IVec3,
    /// The inclusive voxel box of each brick, X fastest from `min`, and one
    /// that ends before it begins for a brick with nothing asked of it.
    boxes: Vec<(IVec3, IVec3)>,
}

impl Wanted {
    const NOTHING: (IVec3, IVec3) = (IVec3::MAX, IVec3::MIN);

    /// The inclusive boxes `parts` and `reads` voxels round each, as much of
    /// them as is in the copy of the box `lo` to `hi`, which has a voxel more
    /// on every side.
    fn of(lo: IVec3, hi: IVec3, reads: i32, parts: impl Iterator<Item = (IVec3, IVec3)>) -> Self {
        let round = IVec3::splat(reads);
        let (lo, hi) = (lo - IVec3::ONE, hi + IVec3::ONE);
        let min = BrickCoord::containing(lo).0;
        let size = BrickCoord::containing(hi).0 - min + IVec3::ONE;
        let count = size.element_product() as usize;
        let mut wanted = Self { min, size, boxes: vec![Self::NOTHING; count] };
        for (from, to) in parts {
            for part in visits_of((from - round).max(lo), (to + round).min(hi)) {
                let slot = wanted.slot(part.coord);
                let (least, most) = wanted.boxes[slot];
                wanted.boxes[slot] = (least.min(part.lo), most.max(part.hi));
            }
        }
        wanted
    }

    fn slot(&self, coord: BrickCoord) -> usize {
        let at = coord.0 - self.min;
        (at.x + self.size.x * (at.y + self.size.y * at.z)) as usize
    }

    fn of_brick(&self, coord: BrickCoord) -> (IVec3, IVec3) {
        self.boxes[self.slot(coord)]
    }

    fn voxels(&self) -> usize {
        let of = |(from, to): &(IVec3, IVec3)| match from.cmple(*to).all() {
            true => (*to - *from + IVec3::ONE).element_product() as usize,
            false => 0,
        };
        self.boxes.iter().map(of).sum()
    }
}

/// One brick's protection, resolved once per brick and applied per voxel.
///
/// The whole point of resolving it here rather than inside the edit is that
/// `edit` is `Fn(..) + Sync` and the parallel path runs it across cores, so
/// there is nowhere to cache a map lookup and no interior mutability to hang
/// one off. A probe per voxel is millions of `FxHashMap` lookups on a large
/// stamp against a couple of hundred if the slab is resolved per brick.
///
/// `pub(crate)` for [`crate::clip`], which is not a brush and still has to
/// resolve exactly the same thing. **A second copy of the polarity rule is how
/// an inverted mask gets sculpted straight through**, so the cut borrows this
/// one rather than reading the mask itself: the polarity and the share are
/// [`mask::resolved`] and [`mask::free`], the one rule every writer asks, and
/// the absent-means-stored-zero reading and the hoist on [`Freedom::uniform`]
/// are decided once, here.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Freedom<'a> {
    slab: MaskSlab<'a>,
    /// The mask's polarity, applied to each stored byte by
    /// [`mask::resolved`] before [`mask::free`] turns it into the factor in
    /// `0..=1` the edit multiplies by. The factor landing exactly on 0.0 and
    /// 1.0 at the ends is checked over all 256 bytes and both polarities by
    /// `every_mask_factor_stays_inside_zero_to_one`, because the brush weight
    /// staying inside `0..=1` is what makes smooth, flatten and clay blend
    /// toward their target instead of extrapolating away from it.
    inverted: bool,
}

impl Freedom<'_> {
    /// Nothing is protected: every voxel feels the whole of the edit.
    ///
    /// What an edit that passed `use_mask` as false gets, and it is a real
    /// resolution rather than a sentinel -- [`Freedom::uniform`] answers
    /// `Some(1.0)`, so the loop hoists exactly as it does for an unmasked body.
    const OPEN: Freedom<'static> = Freedom { slab: MaskSlab::Free, inverted: false };

    /// This brick's protection, or [`Freedom::OPEN`] when the edit is not
    /// masked at all.
    pub(crate) fn resolve(mask: Option<&MaskField>, coord: BrickCoord) -> Freedom<'_> {
        let Some(mask) = mask else {
            return Freedom::OPEN;
        };
        // Absent means STORED BYTE 0, never "free". Under inversion -- which is
        // exactly what Mask All is -- byte 0 resolves to fully protected, so an
        // arm that short-circuited an absent brick to 1.0 would sculpt at full
        // strength straight through the single most-used masking state.
        Freedom { slab: mask.slab(coord), inverted: mask.inverted() }
    }

    /// The factor the whole brick shares, or `None` when it carries detail.
    /// This is the test the voxel loop hoists on.
    #[inline]
    pub(crate) fn uniform(&self) -> Option<f32> {
        self.slab.fill().map(|byte| mask::free(mask::resolved(byte, self.inverted)))
    }

    /// [`Freedom::uniform`], with a brick that holds all its voxels read
    /// through for whether they are one value. For a cut, which is made once
    /// and does for a brick that is wholly free or wholly protected what it
    /// does for no other (issue 394). **Not for a brush**: that asks for each
    /// brick at every stamp, and would read 32 KB to be told no.
    pub(crate) fn uniform_read_through(&self) -> Option<f32> {
        let byte = self.slab.fill_read_through()?;
        Some(mask::free(mask::resolved(byte, self.inverted)))
    }

    /// The factor for one voxel of a brick that carries detail.
    #[inline]
    pub(crate) fn at(&self, index: usize) -> f32 {
        mask::free(mask::resolved(self.slab.byte_at(index), self.inverted))
    }
}

/// What an edit works by in every brick it visits.
struct Pass<'a, F> {
    edit: &'a F,
    voxel_size: f32,
    mask: Option<&'a MaskField>,
    skips: Skips<'a>,
    ball: Option<&'a Ball>,
}

/// A row of a brick that an edit goes over some of.
#[derive(Clone, Copy)]
struct Line {
    /// Where the row begins among the brick's voxels.
    row: usize,
    /// Its first voxel, whichever of the row are visited, in the world's
    /// voxels and in the brick's.
    start: IVec3,
    local: IVec3,
    /// The first and the last voxel visited, along X in the row.
    from: i32,
    to: i32,
    /// Those between them that the edit cannot change, a bit each.
    rest: u32,
}

impl Line {
    /// The voxels visited, first and last.
    #[inline]
    fn span(&self) -> (IVec3, IVec3) {
        (self.start + IVec3::X * self.from, self.start + IVec3::X * self.to)
    }
}

/// Apply an edit to the voxels of one brick, and say what of it changed.
///
/// **The brick is opened at its first change and not before** ([`Lifted`]):
/// until then each row is written on a copy of it. A brush's box takes in
/// bricks that come out as they went in, more of them than change under a wide
/// one, and each was made dense, or copied for the stroke's record, to find
/// that out (issue 667).
fn write_voxels<F: VoxelEdit>(
    pass: &Pass<'_, F>,
    visit: &Visit,
    lifted: &mut Lifted<Brick>,
    recorder: Option<&Recorded<Brick>>,
) -> Altered {
    let (coord, lo, hi) = (visit.coord, visit.lo, visit.hi);
    let origin = coord.origin();
    let freedom = Freedom::resolve(pass.mask, coord);
    let mut settled = [0u32; BRICK_DIM * BRICK_DIM];
    let held = Held::of(Some(&lifted.brick));
    let settled = pass.skips.lines(coord, held, &mut settled).then_some(&settled);
    let mut visited = tally::Visited::of(Grid::Field);
    let rows = (lo.z..=hi.z).flat_map(|wz| (lo.y..=hi.y).map(move |wy| (wy, wz)));
    let lines = rows.filter_map(|(wy, wz)| {
        let (y, z) = ((wy - origin.y) as usize, (wz - origin.z) as usize);
        // The voxels of this line the edit cannot change, a bit each.
        // See `volume/settled.rs`.
        let rest = settled.map_or(0, |lines| lines[y + z * BRICK_DIM]);
        if rest == u32::MAX {
            return None;
        }
        // The part of the line that can be in the edit's ball, where it
        // has one. See `Ball` in `volume/settled.rs`.
        let (from, to) = match pass.ball {
            None => (lo.x, hi.x),
            Some(ball) => ball.span(wy, wz).map(|(from, to)| (lo.x.max(from), hi.x.min(to)))?,
        };
        let (from, to) = (from - origin.x, to - origin.x);
        visited.add(|| (from..=to).filter(|x| (rest >> x) & 1 == 0).count());
        let start = IVec3::new(origin.x, wy, wz);
        Some(Line { row: brick_index(0, y, z), start, local: start - origin, from, to, rest })
    });

    // What the brick held before the open stroke, for an edit that works from
    // it: as the stroke recorded it, or as it is while the stroke has not
    // changed it. `None` with no stroke open.
    let recorded = recorder.map(|recorder| recorder.get(&coord));
    let mut altered = Altered::NONE;

    // Neither, until something changes. **The edit is called from one place**
    // for both: from two, its arithmetic was not made part of the loop, and a
    // map took twice as long (`docs/PERFORMANCE.md`, under issue 667).
    let mut writing = Writing::AsItWas(lifted);
    let mut opened_from = None;
    for line in lines {
        let mut copy = None;
        let (values, before) = match &mut writing {
            Writing::ToWrite(data) => (row_to_write(data, line.row), opened_from),
            Writing::AsItWas(lifted) => {
                let held = Held::of(Some(&lifted.brick));
                let before = recorded.map(|was| was.map_or(held, |was| Held::of(was.as_ref())));
                (copy.insert(held.row(line.row)), before)
            }
        };
        // Kept as it was, a cache line or two, so that what changed of it
        // is found where it is known to have changed. Not where the box
        // so far has this part of the line in it: most lines of a ball,
        // past its middle.
        let (from, to) = line.span();
        let was = if altered.holds(from, to) { None } else { Some(*values) };
        if write_line(pass, &line, values, freedom, before)
            && let Some(was) = &was
        {
            altered.row(line.start, was, values);
        }
        if let Some(values) = copy
            && !altered.is_none()
            && let Writing::AsItWas(lifted) =
                std::mem::replace(&mut writing, Writing::ToWrite(&mut []))
        {
            let (data, prior) = lifted.open();
            *row_to_write(data, line.row) = values;
            opened_from = recorded.map(|was| Held::of(was.or(prior).and_then(Option::as_ref)));
            writing = Writing::ToWrite(data);
        }
    }
    altered
}

/// Apply an edit to one row of a brick, whose voxels are `values`, returning
/// whether anything changed.
///
/// A generic function rather than a closure, so that the brush's per voxel
/// maths, which for the resampling brushes is an eight tap trilinear read,
/// inlines into the loop.
///
/// `free` is the fourth argument handed to the edit: how much of itself the
/// edit is allowed to apply to this voxel, in `0..=1`. It is resolved from the
/// brick's mask through the `brick_index` the field write already computed, so
/// a masked voxel costs one extra `u8` load and no address arithmetic.
#[inline]
fn write_line<F: VoxelEdit>(
    pass: &Pass<'_, F>,
    line: &Line,
    values: &mut Row<f32>,
    freedom: Freedom<'_>,
    before: Option<Held<'_>>,
) -> bool {
    let &Pass { edit, voxel_size, .. } = pass;
    let &Line { row, start, local, to, rest, .. } = line;
    // Hoisted, so an unmasked body -- and a body whose mask collapsed this
    // brick to a tile -- pays nothing per voxel at all.
    let uniform = freedom.uniform();
    let mut changed = false;
    let mut x = line.from;
    while x <= to {
        // Past every voxel from here that is not to be visited, in
        // one step and not a voxel at a time: a line of a brick a
        // solid is being joined to is mostly those.
        let left = (rest >> x).trailing_ones() as i32;
        if left != 0 {
            x += left;
            continue;
        }
        let voxel = start + IVec3::X * x;
        let at = x as usize;
        // An edit that works from the field before the stroke is
        // asked the one way, a voxel at a time where the mask is not
        // one value. See `VoxelEdit::since`.
        if F::SINCE {
            let (run, free) = match uniform {
                Some(free) => {
                    let open = (!(rest >> x)).trailing_ones() as i32;
                    (open.min(to - x + 1), free)
                }
                None => (1, freedom.at(row + at)),
            };
            let values = &mut values[at..at + run as usize];
            let local = local + IVec3::X * x;
            changed |= edit.since(voxel, values, before, local, voxel_size, free);
            x += run;
            continue;
        }
        // A run of voxels that are all to be visited, under one
        // freedom, is offered to the edit whole. See `VoxelEdit`.
        if let Some(free) = uniform {
            let open = (!(rest >> x)).trailing_ones() as i32;
            let run = open.min(to - x + 1);
            if run >= SHORTEST_RUN {
                let values = &mut values[at..at + run as usize];
                let (done, did) = edit.run(voxel, values, voxel_size, free);
                changed |= did;
                if done > 0 {
                    x += done as i32;
                    continue;
                }
            }
        }
        let free = match uniform {
            Some(free) => free,
            None => freedom.at(row + at),
        };
        let position = voxel.as_vec3() * voxel_size;
        let old = values[at];
        let new = edit.voxel(voxel, position, old, free).clamp(INSIDE, OUTSIDE);
        if new != old {
            values[at] = new;
            changed = true;
        }
        x += 1;
    }
    changed
}

/// A sparse grid of bricks at a fixed world space voxel size.
///
/// Only bricks that carry detail are stored. Absent bricks read as [`OUTSIDE`],
/// and solid interiors are stored as [`Brick::Uniform`] tiles, so empty space
/// and solid space both cost nothing.
pub struct Volume {
    voxel_size: f32,
    bricks: FxHashMap<BrickCoord, Brick>,
    /// How much of a brush stroke each voxel is allowed to feel.
    ///
    /// A second sparse map BESIDE the bricks and not inside them, and inside
    /// the volume rather than beside it. [`crate::mask`]'s module documentation
    /// gives the three reasons for the first and the two for the second; each
    /// of them is a silent failure rather than a preference.
    mask: MaskField,
    /// The bricks to mesh again, and where in each the paint is to be put
    /// together again first.
    dirty: dirty::Dirty,
    /// Prior contents of every brick touched since the stroke began, or `None`
    /// when no stroke is in progress. The inner `None` means the brick did not
    /// exist, which undo has to restore just as faithfully as any content.
    recorder: Option<Recorded<Brick>>,
    /// The same, for the mask, and a second map rather than a widened first
    /// one.
    ///
    /// A sculpt stroke fills the first and leaves this empty, because it never
    /// writes the mask; a mask stroke does the reverse. Merging them would put
    /// a `None` in the field list for every mask brick a paint stroke created
    /// and vice versa, and `apply_edit` would then remove field bricks a mask
    /// stroke never touched.
    mask_recorder: Option<FxHashMap<BrickCoord, Option<MaskBrick>>>,
    /// And a third, for the paint, on the terms the second sets out. See
    /// [`crate::paint::field`].
    paint_recorder: Option<FxHashMap<BrickCoord, Option<PaintBrick>>>,
    /// The mask's polarity when the current stroke opened, once something in
    /// the stroke has changed it. See [`crate::undo::StrokeEdit`].
    mask_polarity: Option<bool>,
    /// The body's paint: a colour and a coverage for each voxel of its
    /// surface. See [`crate::paint::field`]. **The active layer's**: the
    /// other layers of the stack are in `layers`. See
    /// [`crate::paint::layers`].
    paint: PaintField,
    /// The body's other layers of paint, and the composite of the stack.
    layers: crate::paint::layers::Layers,
    /// How far the paint is from where its material is, left over by the
    /// Moves that carried it. See [`crate::paint::drift`].
    pub(crate) drift: crate::paint::drift::Drift,
    /// How strongly a wash or a contrast pools by the occlusion. See
    /// [`crate::paint::occlusion`].
    pub(crate) pooling: f32,
    /// How far it reaches round a recess. See `paint/occlusion.rs`.
    pub(crate) pooling_reach: f32,
    /// The colour of the surface nobody painted, sRGB: what a film is seen
    /// over there.
    bare: [u8; 3],
    /// The form at coarser scales, kept for paint that reads the shape. See
    /// `paint/ball.rs`. Derived: never saved, never in an undo entry.
    relief: crate::paint::ball::ReliefCache,
    /// Counts every write to the field, so that what is derived from the
    /// field can tell it is stale.
    field_generation: u64,
    /// Counts the strokes opened on this body, so that what is kept for a
    /// stroke's stamps can tell the stroke is another. Never saved.
    strokes_begun: u64,
    /// The field's bricks written since the kept relief was built, noted
    /// only while one is kept: what a refresh puts the stack together
    /// again near.
    /// By brick, the box of its voxels written: what a refresh works the
    /// relief out again round, which a whole brick (3.2 mm at a tenth of a
    /// millimetre) made several times larger for a small stroke.
    field_touched: FxHashMap<BrickCoord, (IVec3, IVec3)>,
    scratch: EditScratch,
}

/// Note that voxels `lo` to `hi` of brick `coord` were written: the box of
/// those written in each brick grows to take them.
fn note_touched(
    touched: &mut FxHashMap<BrickCoord, (IVec3, IVec3)>,
    coord: BrickCoord,
    lo: IVec3,
    hi: IVec3,
) {
    touched
        .entry(coord)
        .and_modify(|(was_lo, was_hi)| {
            *was_lo = was_lo.min(lo);
            *was_hi = was_hi.max(hi);
        })
        .or_insert((lo, hi));
}

/// The count of writes a new volume starts from: a span of its own, so
/// that no two volumes made in a run share a count. What is derived from a
/// field (a brush's smoothed copy, the paint's relief) tells it is stale by
/// the count and by where the volume is, and a volume put in another's place
/// must not be taken for it.
fn first_generation() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static VOLUMES: AtomicU64 = AtomicU64::new(0);
    VOLUMES.fetch_add(1, Ordering::Relaxed) << 40
}

impl Volume {
    /// An empty volume with the given world space voxel size.
    ///
    /// Resolution is uniform and independent of object size. Making detail
    /// finer means resampling the whole volume, which is a deliberate explicit
    /// operation, not something a brush does.
    pub fn new(voxel_size: f32) -> Self {
        assert!(voxel_size > 0.0, "voxel size must be positive");
        Self {
            voxel_size,
            bricks: FxHashMap::default(),
            mask: MaskField::default(),
            dirty: dirty::Dirty::default(),
            recorder: None,
            mask_recorder: None,
            paint_recorder: None,
            mask_polarity: None,
            paint: PaintField::default(),
            layers: crate::paint::layers::Layers::default(),
            drift: crate::paint::drift::Drift::default(),
            pooling: crate::paint::occlusion::POOLING,
            pooling_reach: crate::paint::occlusion::POOLING_REACH,
            bare: crate::paint::layers::CLAY,
            relief: crate::paint::ball::ReliefCache::default(),
            field_generation: first_generation(),
            strokes_begun: 0,
            field_touched: FxHashMap::default(),
            scratch: EditScratch::default(),
        }
    }

    /// The empty body that another is to be made in from this one, at a voxel
    /// size of its own, with what is set on this one and is not its voxels.
    ///
    /// **Every road that makes a body from another starts here** and not from
    /// [`Volume::new`]: a copy, a move, a turn, a resample, a deform, a part
    /// of a body, a body lifted out of one. Each brings the field, the mask
    /// and the layers in its own way. What they would all bring alike is here,
    /// so that none can forget it: four of them did (issue 703).
    pub(crate) fn made_into(&self, voxel_size: f32) -> Volume {
        // Every field by its name and no `..`, so that one added to `Volume`
        // is asked about here: a setting is kept below, and something of the
        // body's own is brought by each road, a copy's
        // ([`Volume::duplicated`]) the first.
        let Volume {
            pooling,
            pooling_reach,
            bare,
            // Brought by the road, where the voxels go.
            bricks: _,
            mask: _,
            paint: _,
            layers: _,
            // Brought by a copy alone: any other road puts the paint down anew.
            drift: _,
            // Given for the new body.
            voxel_size: _,
            // The new body's own: what is to be drawn again, and a stroke,
            // which is not carried over ([`Volume::duplicated`]).
            dirty: _,
            recorder: _,
            mask_recorder: _,
            paint_recorder: _,
            mask_polarity: _,
            strokes_begun: _,
            // Derived from the field, and made again when asked for.
            relief: _,
            field_generation: _,
            field_touched: _,
            scratch: _,
        } = self;
        let mut made = Volume::new(voxel_size);
        made.pooling = *pooling;
        made.pooling_reach = *pooling_reach;
        made.bare = *bare;
        made
    }

    #[inline]
    pub fn voxel_size(&self) -> f32 {
        self.voxel_size
    }

    /// This body's mask.
    ///
    /// **`pub` rather than `pub(crate)`, as it was first written.** A masked row
    /// in `benches/budget.rs` is needed, or the budget gate only ever measures unmasked
    /// strokes and stays green through a regression to a map lookup per voxel;
    /// a bench links this crate as an ordinary dependency, so it cannot reach a
    /// `pub(crate)` item and there is no other route to a mask on a `Volume`.
    /// `hani-app` needs one for the same reason.
    ///
    /// The half of the original claim that was load-bearing survives: a mask is
    /// only reachable THROUGH the volume that owns it, so no expression can
    /// hand one body's mesher, serialiser or brush another body's mask. What is
    /// given up is "nothing outside this crate can hold a [`MaskField`]", which
    /// never protected those three -- all of them live inside this crate.
    #[inline]
    pub fn mask(&self) -> &MaskField {
        &self.mask
    }

    /// The mask to write bare, recording nothing and marking nothing for the
    /// remesh: **for a test's fixture only.**
    ///
    /// A body's mask is changed through a door that records the bricks it
    /// overwrites and marks them for the remesh: [`Volume::edit_mask`], the
    /// recorder of `volume/mask_region.rs`, [`Volume::replace_mask`],
    /// [`Volume::flip_mask_polarity`], and a merge's
    /// `Volume::union_mask_from`. A bare write is a change undo cannot put
    /// back, which is what a Move did (issue 424). So this exists only where
    /// tests are built: the crate's own, and another crate's through the
    /// `test-support` feature. A bare write in code that ships fails the
    /// build of the application and of the browser, which do not turn that
    /// feature on.
    #[cfg(any(test, feature = "test-support"))]
    #[inline]
    pub fn mask_mut_unrecorded(&mut self) -> &mut MaskField {
        &mut self.mask
    }

    /// The body's paint: a colour and a coverage for each voxel of its
    /// surface. See [`crate::paint::field`].
    #[inline]
    pub fn paint(&self) -> &PaintField {
        &self.paint
    }

    /// For the operations that rebuild a body and hand it its paint whole.
    /// An edit of the paint goes through [`Volume::edit_paint`], which is
    /// what a stroke's recorder sees.
    #[inline]
    pub fn paint_mut(&mut self) -> &mut PaintField {
        &mut self.paint
    }

    /// The slope of the field at `voxel`, which is at `index` of its brick,
    /// `field`.
    #[inline]
    pub(crate) fn slope_in(&self, field: &Brick, voxel: IVec3, index: usize) -> Vec3 {
        crate::brush::facing::Slope::new(&self.bricks, field, voxel, index).read()
    }

    /// The bricks of the field, for a walk that reads it a brick at a time
    /// (`paint::field::each_paintable`).
    pub(crate) fn bricks(&self) -> &FxHashMap<BrickCoord, Brick> {
        &self.bricks
    }

    /// What an edit of the paint needs of a volume, borrowed apart: the
    /// field's bricks to say which voxels are surface, the mask, the paint,
    /// and the open stroke's record of it. For `paint/field.rs`, which is
    /// where those edits are written.
    pub(crate) fn paint_parts(&mut self) -> crate::paint::field::PaintParts<'_> {
        crate::paint::field::PaintParts {
            bricks: &self.bricks,
            mask: &self.mask,
            paint: &mut self.paint,
            recorder: &mut self.paint_recorder,
        }
    }

    /// Write how far the paint of the voxels of `visits` has drifted, where
    /// `edit` says. See [`crate::paint::drift`].
    pub(crate) fn edit_drift(
        &mut self,
        visits: &mut [plan::Visit<()>],
        edit: impl Fn(IVec3) -> Option<Vec3> + Sync,
    ) {
        self.drift.edit(&self.bricks, visits, edit);
    }

    // ------------------------------------------------------------- layers

    /// The body's layers of paint. See [`crate::paint::layers`].
    #[inline]
    pub fn layers(&self) -> &crate::paint::layers::Layers {
        &self.layers
    }

    /// Every layer with what it is, bottom to top, the active one's paint
    /// being [`Volume::paint`].
    pub fn layer_stack(&self) -> Vec<(crate::paint::layers::LayerMeta, &PaintField)> {
        self.layers.stack(&self.paint)
    }

    /// The paint as it is seen: the stack put together, which for one plain
    /// layer is that layer. What the renderer, the exports and Pick from
    /// model read.
    #[inline]
    pub fn display_paint(&self) -> &PaintField {
        if self.layers.is_plain() { &self.paint } else { self.layers.composite() }
    }

    /// The finish at a voxel, as the stack puts it together: none where no
    /// varnish or metal is shown over it. See [`crate::paint::finish`].
    #[cfg(any(test, feature = "test-support"))]
    pub fn finish_at(&self, voxel: IVec3) -> crate::paint::finish::FinishAmounts {
        if !self.layers.has_varnish() {
            return crate::paint::finish::FinishAmounts::NONE;
        }
        crate::paint::finish::FinishAmounts::from_bytes(self.layers.finish().at(voxel))
    }

    /// The finish at a point between voxels, `at` in voxels, blended from
    /// the eight round it: what an export's roughness and metal picture is
    /// baked from.
    pub fn finish_sampled(&self, at: Vec3) -> crate::paint::finish::FinishAmounts {
        if !self.layers.has_varnish() {
            return crate::paint::finish::FinishAmounts::NONE;
        }
        crate::paint::finish::finish_sampled(self.layers.finish(), at)
    }

    /// Put the composite together again wherever what it is made of changed
    /// ([`dirty::Dirty`]).
    ///
    /// Only where the stack is not one plain layer. A voxel's crease is
    /// asked of the field only where a layer that pools has paint.
    fn put_the_layers_together(&mut self) {
        if self.layers.is_plain() {
            return;
        }
        let _visiting = tally::during(Part::Visiting(Grid::Paint));
        // A stroke that changed the field has ended, or an undo has: the
        // relief is built again and what it changed is put together again.
        self.refresh_relief();
        let changed: Vec<(BrickCoord, Altered)> = self.dirty.paint().collect();
        if changed.is_empty() {
            return;
        }
        let relief = self.layers.reads_the_shape().then(|| {
            let pooled = self.layers.pooled_bricks(&self.paint);
            let wanted = changed.iter().map(|(coord, _)| *coord);
            self.relief_for_film(wanted.filter(|coord| pooled.contains(coord)).collect())
        });
        let mut bricks: Vec<_> = changed
            .into_iter()
            .map(|(coord, voxels)| {
                let left = self.film_is_left_to_the_strokes_end(coord);
                (coord, voxels, left, self.layers.take_composed(coord))
            })
            .collect();
        if let Some(relief) = &relief {
            let whole = bricks
                .iter()
                .filter(|(coord, voxels, left, _)| !left && *voxels == Altered::whole(*coord));
            self.films_put_together(relief, whole.map(|(coord, ..)| *coord));
        }
        // Across every core, the bricks and the rows of each: a stamp's few
        // bricks are fewer than the cores, and so are the films put right in a
        // frame (`films_next` of `paint/ball.rs`).
        {
            let this = &*self;
            let ball = self.film_ball();
            bricks.par_iter_mut().for_each(|(coord, voxels, left, composed)| {
                // How much of a crease each voxel is, by the rolling ball.
                // See `paint/ball.rs`.
                let crease = |voxel: IVec3| {
                    relief.as_ref().map_or(0.0, |relief| this.crease_with(relief, ball, voxel))
                };
                let read = left.then(|| this.lines_read(*coord, *voxels)).flatten();
                let (paint, read) = (&this.paint, read.as_ref());
                this.layers.put_together(*coord, paint, *voxels, composed, this.bare, crease, read);
            });
        }
        for (coord, .., composed) in bricks {
            self.layers.store_composed(coord, composed);
        }
    }

    /// Whether of brick `coord` only the film that a mesh reads is put together
    /// while the open stroke goes on, and the rest after it.
    ///
    /// So it is in and beside the bricks whose field the stroke has written:
    /// its end ([`Volume::refresh_relief`]) has the whole film of those put
    /// together again as it is ([`Volume::films_near_touched`]), the relief
    /// under them being worked out anew; and one whose film has gone by then
    /// is put together there and then ([`Volume::restack_where_a_film_went`]). A film is the dear part of a stack, and
    /// of the voxels one lay in under a stroke of *Draw* a mesh read 36 in a
    /// hundred (counted, issue 238). Not where the relief is worked out at once,
    /// in a test or an example, which may read any voxel of it. Asked on the
    /// thread the stroke is on: which of the two it is, each thread has its own.
    fn film_is_left_to_the_strokes_end(&self, coord: BrickCoord) -> bool {
        let beside = || (0..27).map(|at| IVec3::new(at % 3, at / 3 % 3, at / 9) - 1);
        self.is_recording()
            && crate::paint::ball::relief_in_background()
            && beside().any(|by| self.field_touched.contains_key(&BrickCoord(coord.0 + by)))
            && self.layers.pools_in(coord, &self.paint)
    }

    /// Put together again each brick of `recorded`, the layers and bricks whose
    /// paint a stroke changed, that a film was in and none is any more: a Move
    /// that carries the last of a wash out of a brick. What the stroke left
    /// there ([`Volume::film_is_left_to_the_strokes_end`]) waits for no relief,
    /// and so nothing else would come back for it.
    fn restack_where_a_film_went(
        &mut self,
        recorded: impl Iterator<Item = (crate::paint::layers::LayerId, BrickCoord)>,
    ) {
        let films: FxHashSet<_> =
            self.layers.metas().iter().filter(|meta| meta.pools()).map(|meta| meta.id).collect();
        let went: FxHashSet<BrickCoord> = recorded
            .filter(|(layer, _)| films.contains(layer))
            .map(|(_, coord)| coord)
            .filter(|coord| !self.layers.pools_in(*coord, &self.paint))
            .collect();
        for coord in went {
            self.restack_brick(coord);
        }
    }

    /// Which voxels of brick `coord` a mesh reads the paint of, over the lines
    /// that `voxels` crosses.
    fn lines_read(&self, coord: BrickCoord, voxels: Altered) -> Option<crate::mesh::ReadLines> {
        let (lo, hi) = voxels.within(coord.origin(), coord.max_voxel()).span()?;
        let (lo, hi) = (lo - coord.origin(), hi - coord.origin());
        let mut scratch = crate::mesh::KeptScratch::take();
        let last = APRON_DIM as i32 - 1;
        let (from, to) = (IVec3::new(0, lo.y, lo.z), IVec3::new(last, hi.y + 2, hi.z + 2));
        self.gather_apron_within(coord, from, to, &mut scratch.apron);
        let lines = |at: IVec3| [at.y as usize, at.z as usize];
        Some(crate::mesh::lines_read(scratch.apron.samples(), lines(lo), lines(hi)))
    }

    /// Whether a shown layer pools by the shape of the surface.
    pub(crate) fn layers_read_the_shape(&self) -> bool {
        !self.layers.is_plain() && self.layers.reads_the_shape()
    }

    /// The colour of the surface nobody painted, sRGB.
    pub fn bare(&self) -> [u8; 3] {
        self.bare
    }

    /// The unpainted surface is this colour, sRGB: a stack with a blend that
    /// reads what is under it is put together again over it.
    pub fn set_bare(&mut self, bare: [u8; 3]) {
        if bare == self.bare {
            return;
        }
        self.bare = bare;
        if !self.layers.is_plain() && self.layers.reads_the_ground() {
            self.restack();
        }
    }

    /// Put the whole stack together again. See [`Self::set_pooling`].
    pub(crate) fn restack(&mut self) {
        self.layers_changed();
    }

    /// The relief this volume keeps for paint. See `paint/ball.rs`.
    pub(crate) fn relief_cache(&self) -> &crate::paint::ball::ReliefCache {
        &self.relief
    }

    /// How many writes the field has had: what derived data is stale by.
    pub fn field_generation(&self) -> u64 {
        self.field_generation
    }

    /// How many strokes have been opened on this body
    /// ([`Volume::begin_stroke`]): what tells one stroke from the next to
    /// whatever is kept across a stroke's stamps.
    pub fn strokes_begun(&self) -> u64 {
        self.strokes_begun
    }

    /// A brick of the field was written.
    #[inline]
    fn field_written(&mut self, coord: BrickCoord) {
        self.field_written_in(coord, coord.origin(), coord.max_voxel());
    }

    /// The voxels from `lo` to `hi` of brick `coord` of the field were
    /// written.
    #[inline]
    fn field_written_in(&mut self, coord: BrickCoord, lo: IVec3, hi: IVec3) {
        self.field_generation = self.field_generation.wrapping_add(1);
        if self.relief.is_held() {
            note_touched(&mut self.field_touched, coord, lo, hi);
        }
    }

    /// Forget which bricks of the field have been written.
    pub(crate) fn forget_field_touched(&mut self) {
        self.field_touched.clear();
    }

    /// The box, millimetres, round every brick of the field written since
    /// the relief was last built; `None` if none was.
    pub(crate) fn field_touched_region(&self) -> Option<Vec<crate::paint::far_field::Region>> {
        if self.field_touched.is_empty() {
            return None;
        }
        let mut out: Vec<_> = self
            .field_touched
            .values()
            .map(|(lo, hi)| crate::paint::far_field::Region {
                lo: lo.as_vec3() * self.voxel_size,
                hi: (*hi + IVec3::ONE).as_vec3() * self.voxel_size,
            })
            .collect();
        out.sort_unstable_by(|a, b| {
            a.lo.to_array().partial_cmp(&b.lo.to_array()).unwrap_or(std::cmp::Ordering::Equal)
        });
        Some(out)
    }

    /// Mark for putting together again every brick a film lies in
    /// within `reach_mm` of a brick of the field written since the relief
    /// was last built, and forget them.
    pub(crate) fn restack_near_touched(&mut self, reach_mm: f32) {
        for coord in self.films_near_touched(reach_mm) {
            self.mark_brick_and_neighbours_dirty(coord);
        }
    }

    /// Every brick a layer that pools has paint in within `reach_mm` of a
    /// brick of the field written since the relief was last built; the
    /// written ones are forgotten. Only those: one with other paint alone
    /// would wait for a relief that no picture asks for.
    pub(crate) fn films_near_touched(&mut self, reach_mm: f32) -> Vec<BrickCoord> {
        if self.field_touched.is_empty() {
            return Vec::new();
        }
        let brick_mm = crate::brick::BRICK_DIM as f32 * self.voxel_size;
        let reach = (reach_mm / brick_mm).ceil().max(1.0) as i32;
        let mut near: FxHashSet<BrickCoord> = FxHashSet::default();
        for (coord, _) in self.field_touched.drain() {
            for dz in -reach..=reach {
                for dy in -reach..=reach {
                    for dx in -reach..=reach {
                        near.insert(BrickCoord(coord.0 + IVec3::new(dx, dy, dz)));
                    }
                }
            }
        }
        self.layers
            .pooled_bricks(&self.paint)
            .into_iter()
            .filter(|coord| near.contains(coord))
            .collect()
    }

    /// Copy brick `coord` of this volume's field into `into`: what the
    /// relief is worked out from off the window's thread, while this volume
    /// goes on changing. A dense brick's voxels are shared until one of the
    /// two is written.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn copy_field_brick(&self, into: &mut Volume, coord: BrickCoord) {
        if let Some(brick) = self.bricks.get(&coord) {
            into.bricks.insert(coord, brick.clone());
        }
    }

    /// Mark every brick any layer has paint in, so the composite and the
    /// mesh follow a change to the stack itself.
    fn layers_changed(&mut self) {
        self.layers.forget_composite();
        for coord in self.layers.painted_bricks(&self.paint) {
            self.mark_brick_and_neighbours_dirty(coord);
        }
    }

    /// Run `edit` once for each layer, with that layer swapped in as the
    /// volume's paint field and its stroke record as the volume's: what an
    /// operation that carries the paint with the surface does to carry all
    /// of it. `edit` is given the layer's place in the stack.
    pub fn edit_each_layer(&mut self, mut edit: impl FnMut(&mut Volume, usize)) {
        if !self.layers.has_layers() {
            edit(self, 0);
            return;
        }
        let active = self.layers.active();
        for index in 0..self.layers.len() {
            if index == active {
                edit(self, index);
                continue;
            }
            let Volume { layers, paint, paint_recorder, .. } = self;
            layers.swap_with(index, paint, paint_recorder);
            edit(self, index);
            let Volume { layers, paint, paint_recorder, .. } = self;
            layers.swap_with(index, paint, paint_recorder);
        }
    }

    /// Every layer's paint, bottom to top: what a pass that fills a rebuilt
    /// body's layers reads from.
    pub fn layer_fields(&self) -> Vec<&PaintField> {
        (0..self.layers.len()).map(|index| self.layers.field(index, &self.paint)).collect()
    }

    /// The whole stack, for an undo entry or the file.
    pub fn layer_state(&self) -> crate::paint::layers::LayerState {
        self.layers.state(&self.paint)
    }

    /// Whether the stack, and which layer is active, may be changed: not
    /// while a stroke is open. The stroke's record of the active layer is
    /// the volume's own and stays when another is made active, so what it
    /// holds of the one would be put back into the other (issue 684). Every
    /// door to the stack of a body in a document asks it. The two that do
    /// not, [`Volume::carry_layers_from`] and
    /// [`Volume::take_empty_layers_of`], are the crate's own and give a body
    /// just built its first stack, before any stroke can be on it.
    fn layers_may_change(&self) -> bool {
        !self.is_recording()
    }

    /// Put a whole stack back, and hand out the one that was there.
    #[debug_requires(self.layers_may_change())]
    pub fn restore_layers(
        &mut self,
        state: crate::paint::layers::LayerState,
    ) -> crate::paint::layers::LayerState {
        let previous = self.layer_state();
        self.layers_changed();
        self.paint = self.layers.restore(state);
        self.layers_changed();
        previous
    }

    /// A new layer above the active one, made active. `None` when the stack
    /// is full.
    #[debug_requires(self.layers_may_change())]
    pub fn add_layer(
        &mut self,
        name: impl Into<String>,
        blend: crate::paint::layers::Blend,
    ) -> Option<crate::paint::layers::LayerId> {
        let id = self.layers.add(name, blend, &mut self.paint)?;
        self.layers_changed();
        Some(id)
    }

    /// A copy of the layer at `index` over it, made active. `None` when
    /// the stack is full.
    #[debug_requires(self.layers_may_change())]
    pub fn duplicate_layer(&mut self, index: usize) -> Option<crate::paint::layers::LayerId> {
        let id = self.layers.duplicate(index, &mut self.paint)?;
        self.layers_changed();
        Some(id)
    }

    /// Take the layers with these ids out of the stack: what undoing a coat
    /// does. See [`crate::paint::layers::TakenLayers`].
    #[debug_requires(self.layers_may_change())]
    pub fn take_layers(
        &mut self,
        ids: &[crate::paint::layers::LayerId],
    ) -> crate::paint::layers::TakenLayers {
        self.layers_changed();
        let taken = self.layers.take(ids, &mut self.paint);
        self.layers_changed();
        taken
    }

    /// Give the stack these settings in this order, and hand back what it
    /// had. See [`crate::undo::Change::LayerSettings`].
    #[debug_requires(self.layers_may_change())]
    pub fn arrange_layers(
        &mut self,
        metas: Vec<crate::paint::layers::LayerMeta>,
        active: crate::paint::layers::LayerId,
    ) -> (Vec<crate::paint::layers::LayerMeta>, crate::paint::layers::LayerId) {
        let had = self.layers.arrange(metas, active, &mut self.paint);
        self.layers_changed();
        had
    }

    /// Put layers taken out back: what redoing a coat does.
    #[debug_requires(self.layers_may_change())]
    pub fn put_layers_back(&mut self, taken: crate::paint::layers::TakenLayers) {
        self.layers_changed();
        self.layers.put_back(taken, &mut self.paint);
        self.layers_changed();
    }

    /// Make the layer at `index` the one strokes go to.
    #[debug_requires(self.layers_may_change())]
    pub fn set_active_layer(&mut self, index: usize) {
        self.layers.swap_active(index, &mut self.paint);
    }

    /// Whether anything is painted on the layer at `index`.
    pub fn layer_is_painted(&self, index: usize) -> bool {
        self.layers.stack(&self.paint).get(index).is_some_and(|(_, field)| !field.is_empty())
    }

    /// Change what a layer is: its name, blend, opacity, shown, locked. One
    /// with paint on it goes on holding what it does: see
    /// [`LayerMeta::blends`](crate::paint::layers::LayerMeta::blends).
    #[debug_requires(self.layers_may_change())]
    #[debug_requires(
        !self.layer_is_painted(index)
            || self.layers.metas().get(index).is_none_or(|was| was.holds() == meta.holds()),
        "a painted layer holds what it did"
    )]
    pub fn set_layer_meta(&mut self, index: usize, meta: crate::paint::layers::LayerMeta) {
        self.layers.set_meta(index, meta);
        self.layers_changed();
    }

    /// Delete the layer at `index`; the last is emptied instead.
    #[debug_requires(self.layers_may_change())]
    pub fn delete_layer(&mut self, index: usize) {
        self.layers_changed();
        self.layers.delete(index, &mut self.paint);
        self.layers_changed();
    }

    /// Move a layer up or down the stack.
    #[debug_requires(self.layers_may_change())]
    pub fn reorder_layer(&mut self, from: usize, to: usize) {
        self.layers.reorder(from, to);
        self.layers_changed();
    }

    /// Merge the layer at `index` into the one under it.
    #[debug_requires(self.layers_may_change())]
    pub fn merge_layer_down(
        &mut self,
        index: usize,
    ) -> Result<crate::paint::layers::Merged, crate::paint::layers::MergeRefused> {
        let merged = self.layers.merge_down(index, &mut self.paint, self.bare);
        self.layers_changed();
        merged
    }

    /// The whole stack into one layer, with its metal and varnishes kept
    /// over it; refused, the stack left as it was, when that would need
    /// more layers than a body holds. See `paint/flatten.rs`.
    #[debug_requires(self.layers_may_change())]
    pub fn flatten_layers(&mut self) -> Result<(), crate::paint::flatten::TooManyLayers> {
        self.layers_changed();
        let flattened = self.layers.flatten(&mut self.paint, self.bare);
        self.layers_changed();
        flattened
    }

    /// A new layer at the place `at` of the stack, with nothing on it, within
    /// a stroke or without: what a merge adds for paint this body has no
    /// layer for (`paint/joined.rs`). Which layer is active does not change,
    /// so the stroke's record of it stays that layer's, and the new one has
    /// a record of its own.
    pub(crate) fn insert_layer(
        &mut self,
        at: usize,
        of: impl FnOnce(crate::paint::layers::LayerId) -> crate::paint::layers::LayerMeta,
    ) -> crate::paint::layers::LayerId {
        let recording = self.is_recording();
        let id = self.layers.insert(at, of, recording);
        self.layers_changed();
        id
    }

    /// Take every layer of `source` through `f` onto this body: for an
    /// operation that rebuilds a body from another, a shift, a warp, a turn,
    /// a resample.
    pub(crate) fn carry_layers_from(
        &mut self,
        source: &Volume,
        f: impl Fn(&PaintField) -> PaintField,
    ) {
        (self.layers, self.paint) = source.layers.mapped(&source.paint, f);
    }

    /// The same layers as `source`, every one empty, for a pass that then
    /// fills each through [`Volume::edit_each_layer`].
    pub(crate) fn take_empty_layers_of(&mut self, source: &Volume) {
        self.layers = source.layers.emptied();
        self.paint = PaintField::default();
    }

    /// Swap a whole mask onto this body and hand back the one that was there.
    ///
    /// **The engine under Clear, Mask All and every absolute filter**, and a
    /// swap rather than a rewrite for the reason
    /// [`crate::undo::Change::NodeRemoved`] moves a node rather than cloning
    /// it: the mask that comes off is the ONLY copy of itself, so a Clear on a
    /// gigabyte of protection allocates nothing at all and peak memory does not
    /// rise -- it merely does not fall until the history entry holding it is
    /// evicted.
    ///
    /// Every brick either side of the swap is marked dirty, with its
    /// neighbours, because the mask is baked into a vertex attribute at mesh
    /// time: a mask brick that goes away is only off the screen once the bricks
    /// it covered have been remeshed, which is the same class of bug as undoing
    /// a carve and seeing the old triangles stay.
    ///
    /// **Polarity travels with the field and is not a separate argument.** That
    /// is what makes Mask All one change and not two -- `cleared(true)` is
    /// clear-then-invert as a single value -- and it is what makes undoing one
    /// put both halves back together, which is the only state either half is
    /// meaningful in.
    pub fn replace_mask(&mut self, mask: MaskField) -> MaskField {
        // Marked while each field is a local, because the marking needs
        // `&mut self` and `self.mask.brick_coords()` would be holding a
        // shared borrow of it.
        self.mark_mask_bricks_dirty(&mask);
        let previous = std::mem::replace(&mut self.mask, mask);
        self.mark_mask_bricks_dirty(&previous);
        // **Past the one that just left, and not merely one on from its own.**
        // An absolute filter builds every step of a drag from the SAME
        // snapshot, so each of them arrives carrying `snapshot.revision + 1` --
        // one number for a blur at 0.3 and a blur at 0.9. The standing card is
        // keyed on it. See [`MaskField::advance_revision_past`].
        self.mask.advance_revision_past(previous.revision());
        previous
    }

    /// Take this body's mask off, leaving an empty one of the same polarity.
    ///
    /// The grab half of an absolute filter gesture: the snapshot the filter
    /// re-applies from is MOVED out to the caller, so a drag holds the snapshot
    /// and the field being built and never a third copy. Dropping the returned
    /// value is how the caller discards the previous change of the same
    /// gesture before building the next one.
    pub fn take_mask(&mut self) -> MaskField {
        let blank = self.mask.cleared(self.mask.inverted());
        self.replace_mask(blank)
    }

    /// Flip the mask's polarity, and hand back the undo entry for it.
    ///
    /// O(1) in time, memory and undo, whatever the mask holds: the entry
    /// carries one bool. Without it, ctrl+I on a lightly masked 45,567-brick
    /// model allocates 1.04 GiB from one keystroke.
    ///
    /// **It marks NOTHING dirty, and that is the payoff of resolving polarity
    /// in the shader rather than baking it into the mesh.** The vertex
    /// attribute carries the STORED byte -- see
    /// [`crate::MaskField::bytes_weighted_at_cells`] -- and `Uniforms::mask_inverted`
    /// resolves it per draw, so an Invert is one word written to the GPU
    /// instead of a whole-body remesh: 71 ms on the reference dragon and
    /// roughly 475 ms at the brick count the mesh pool is sized for.
    pub fn flip_mask_polarity(&mut self) -> StrokeEdit {
        let was = self.mask.inverted();
        self.mask.set_inverted(!was);
        StrokeEdit::from_parts(Vec::new(), Vec::new(), Some(was))
    }

    /// Mark every brick a mask holds an entry for, and their neighbours.
    ///
    /// `mask` is a parameter and never `self.mask`, which is what lets this
    /// iterate one field while dirtying the volume that is about to hold it.
    fn mark_mask_bricks_dirty(&mut self, mask: &MaskField) {
        self.dirty.expect(mask.brick_coords().len());
        for coord in mask.brick_coords() {
            self.dirty.mesh_alone(coord.origin(), coord.max_voxel());
        }
    }

    /// Run `work` with this volume's mask lifted off it.
    ///
    /// The mask lives INSIDE the volume -- see [`crate::mask`] for why -- and
    /// everything that applies it needs `&mut self` at the same moment, which
    /// the borrow checker forbids while `&self.mask` is alive.
    /// [`Volume::edit_voxels_where`] makes exactly this move inline; this exists
    /// because [`crate::clip`] is a different module and so cannot reach the
    /// field at all.
    ///
    /// A scoped helper rather than a `take`/`put` pair on purpose. Between those
    /// two an early return leaves the body's mask behind, and a mask that
    /// vanishes on one code path is a loss nothing downstream would report.
    ///
    /// `None` is handed over when the mask protects nothing anywhere, so a
    /// caller on an unmasked body can take the path it took before masks
    /// existed rather than a path that merely computes the same answer.
    pub(crate) fn with_mask_lifted<R>(
        &mut self,
        work: impl FnOnce(&mut Self, Option<&MaskField>) -> R,
    ) -> R {
        let mask = std::mem::take(&mut self.mask);
        let out = work(self, (!mask.is_free()).then_some(&mask));
        self.mask = mask;
        out
    }

    /// Scale the whole model in world space, without touching a single voxel.
    ///
    /// This is free, and the reason is worth stating because it is not obvious:
    /// **distances are stored in voxels, not in millimetres.** The field is
    /// therefore scale-free, and how big the model is in the world is decided
    /// entirely by `voxel_size`. Making the model 2.7 times smaller is the same
    /// operation as making the voxel 2.7 times smaller, and neither resamples
    /// anything -- the bricks are bit-identical afterwards.
    ///
    /// **It buys no detail.** The model still has exactly as many voxels across
    /// it as it did before, so the finest feature it can hold is unchanged. What
    /// it changes is what one voxel MEASURES, which is the only thing that
    /// decides whether the detail already there is enough for a given printer.
    /// A caller offering this to a user should say so; see the detail panel.
    pub fn rescale(&mut self, factor: f32) {
        assert!(factor.is_finite() && factor > 0.0, "a scale factor must be finite and positive");
        self.voxel_size *= factor;
        // Worked out in millimetres of the size it was, which nothing of the
        // field's own count of its writes tells (issue 806).
        self.relief = crate::paint::ball::ReliefCache::default();
    }

    /// A copy of this field, with every brick moved by `offset_bricks`.
    ///
    /// **The copy is its own body from the first write**: nothing written to
    /// either is seen by the other. Until then the two share the voxels of
    /// their dense bricks ([`crate::brick::Voxels`]), so that the copy costs
    /// its map, and a brick is copied when one of them first writes it. In a
    /// stroke that copy is one the stroke makes anyway, of the brick as it was
    /// before it (issue 649).
    ///
    /// **Named, and deliberately not `impl Clone`.** A `Volume` is the heaviest
    /// thing this application holds, and `.clone()` is one syllable that would
    /// hide what it can come to: a copy of the 765 MB dragon is 6,120 handles
    /// when it is made and another 765 MB once every brick of it is written.
    /// Deriving `Clone` would also make it available to every `#[derive]` above
    /// every type that ever comes to hold a `Volume`, which is how a copy gets
    /// made by a struct update nobody read.
    ///
    /// # Why this is not `rotated(identity)`
    ///
    /// [`Volume::rotated`] walks 32,768 scalars per dense brick, because a
    /// quarter turn genuinely moves every voxel to a different index inside its
    /// brick. A translation by WHOLE BRICKS moves no voxel within its brick, so
    /// each one is a `Brick::clone`, which shares a dense brick's voxels. The
    /// offset is in bricks rather than in voxels for exactly that reason: a
    /// sub-brick offset would have to rebuild every brick from two neighbours,
    /// which is the resample this whole lattice exists to avoid, and it would
    /// cost the surface a little detail on the way through.
    ///
    /// The copy comes back with **every** brick marked dirty, because nothing
    /// else will mark them -- the same rule and the same reason as
    /// [`crate::primitive::build`]. A body whose bricks were never meshed sits
    /// in the document, exports correctly, and is invisible on screen for the
    /// rest of the session. This project has shipped that twice.
    pub fn duplicated(&self, offset_bricks: IVec3) -> Volume {
        #[cfg(any(test, feature = "test-support"))]
        COPIES_MADE.with(|made| made.set(made.get() + 1));
        let _copying = tally::during(Part::Copying);
        let mut copy = self.made_into(self.voxel_size);
        copy.bricks.reserve(self.bricks.len());
        for (coord, brick) in &self.bricks {
            copy.bricks.insert(BrickCoord(coord.0 + offset_bricks), brick.clone());
        }
        // The mask moves with the body it protects. A copy that arrived
        // unmasked would have no undo and nothing on screen to say so: the
        // duplicate looks right, and the protection the user painted is gone.
        copy.mask = self.mask.translated(offset_bricks);
        // And the paint, every layer of it, for the same reason.
        copy.carry_layers_from(self, |field| field.translated(offset_bricks));
        copy.drift = self.drift.translated(offset_bricks);
        // A stroke in progress is NOT carried over. `recorder` holds the prior
        // contents of the bricks this volume's own gesture touched, and those
        // name an undo entry that belongs to the body being copied; a copy that
        // arrived mid-recording would end that stroke by restoring the
        // original's bricks into the wrong body. `Volume::new` leaves it
        // `None`, which is "no stroke here", which is the truth about a field
        // that has never been edited.
        copy.mark_everything_dirty();
        copy
    }

    /// [`Volume::duplicated`] in the same place, with the layers put together
    /// as they are here ([`Volume::display_paint`], [`Volume::finish_sampled`]). Any
    /// other copy has them put together anew when it is meshed, and until then
    /// shows none.
    pub(crate) fn duplicated_as_seen(&self) -> Volume {
        let mut copy = self.duplicated(IVec3::ZERO);
        copy.layers.put_together_as(&self.layers);
        copy
    }

    /// [`Volume::duplicated_as_seen`] to be gone on with where this one is:
    /// the relief its films are put together from is shared with it, and
    /// marked is only what is still to be put together here. Nothing is put
    /// together for it, and so nothing kept that this body does not keep too.
    /// With no layer that reads the shape there is no such film, and the
    /// relief comes along only for one that is to read it: `reads`.
    pub(crate) fn duplicated_to_go_on(&self, reads: bool) -> Volume {
        let mut copy = self.duplicated_as_seen();
        copy.dirty = self.dirty.to_put_together();
        if reads {
            copy.field_generation = self.field_generation;
            copy.field_touched = self.field_touched.clone();
            copy.relief = self.relief.for_a_copy(self.pooling_reach);
            for coord in self.films_to_put_right() {
                copy.dirty.brick_alone(coord);
            }
        }
        copy
    }

    /// A copy of this field's SHAPE alone: its bricks, at its voxel size,
    /// and nothing of the mask, the paint or its layers. The voxels are
    /// shared until written, as in [`Volume::duplicated`].
    ///
    /// What a body kept as a model is (the application's insert brushes):
    /// asked for by the maintainer on 2026-11-28, "Leave the paint for now.
    /// No paint." A copy by [`Volume::duplicated`] carries both, which is
    /// right for a duplicate in the document and wrong for a shape to be set
    /// down in another one. Every brick comes back dirty, for the reason
    /// `duplicated` gives.
    #[contracts::debug_ensures(ret.brick_count() == self.brick_count())]
    pub fn shape_only(&self) -> Volume {
        #[cfg(any(test, feature = "test-support"))]
        COPIES_MADE.with(|made| made.set(made.get() + 1));
        let _copying = tally::during(Part::Copying);
        let mut copy = self.made_into(self.voxel_size);
        copy.bricks = self.bricks.clone();
        copy.mark_everything_dirty();
        copy
    }

    // ---------------------------------------------------------------- sampling

    /// Distance value at a world voxel coordinate.
    #[inline]
    pub fn sample_voxel(&self, voxel: IVec3) -> f32 {
        let coord = BrickCoord::containing(voxel);
        match self.bricks.get(&coord) {
            None => OUTSIDE,
            Some(brick) => {
                let local = voxel - coord.origin();
                brick.get(local.x as usize, local.y as usize, local.z as usize)
            }
        }
    }

    /// Trilinearly interpolated distance at a world space point. For a run of
    /// reads near each other keep one [`Volume::sampler`], which this makes
    /// for its one read.
    pub fn sample_world(&self, point: Vec3) -> f32 {
        self.sampler().sample(point)
    }

    /// Surface normal at a world space point, from central differences.
    ///
    /// Returns `Vec3::Y` where the field is flat, so callers never receive a
    /// zero vector.
    pub fn gradient_world(&self, point: Vec3) -> Vec3 {
        self.sampler().gradient(point)
    }

    // ------------------------------------------------------------------- apron

    /// Fill `apron` with this brick's voxels plus the one voxel halo taken from
    /// its 26 neighbours.
    ///
    /// The buffer covers world voxels `origin - 1` through `origin + BRICK_DIM`
    /// inclusive on each axis. Every sample is written exactly once: the 27
    /// source bricks tile the buffer exactly, and absent ones contribute
    /// [`OUTSIDE`], so there is no prefill pass.
    ///
    /// The brick itself need not exist. An absent brick next to an edited one
    /// still has to be meshed, because its apron sees the edit and the tiling
    /// scheme assigns those boundary quads to it.
    pub fn gather_apron(&self, coord: BrickCoord, apron: &mut ApronBuffer) {
        self.gather_apron_within(coord, IVec3::ZERO, IVec3::splat(APRON_DIM as i32 - 1), apron);
    }

    /// [`Volume::gather_apron`] of the samples from `low` to `high` of the
    /// apron (each 0 to 33) and no others: the rest of the buffer is what
    /// it was. For a reader of part of a brick's mesh
    /// ([`Volume::brick_surface_within`]).
    pub(crate) fn gather_apron_within(
        &self,
        coord: BrickCoord,
        low: IVec3,
        high: IVec3,
        apron: &mut ApronBuffer,
    ) {
        let full_lo = coord.apron_origin();
        let apron_lo = full_lo + low;
        let apron_hi = full_lo + high;
        let samples = apron.samples_mut();

        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let neighbour = BrickCoord(coord.0 + IVec3::new(dx, dy, dz));
                    let n_lo = neighbour.origin();
                    let n_hi = neighbour.max_voxel();

                    // World voxel range this neighbour contributes.
                    let lo = apron_lo.max(n_lo);
                    let hi = apron_hi.min(n_hi);
                    if lo.cmpgt(hi).any() {
                        continue;
                    }

                    let run = (hi.x - lo.x + 1) as usize;
                    let rows = (hi.y - lo.y + 1) as usize;
                    let planes = (hi.z - lo.z + 1) as usize;
                    // Where the first sample of this neighbour's part goes,
                    // and from there by strides: the kind of brick and the
                    // arithmetic of an index are settled once for the part
                    // and not once for each of its lines. A part is 1024
                    // lines of 32 for the brick itself, and of one sample
                    // each for the two bricks either side of it along X,
                    // which with the others is 3468 lines an apron. A profile
                    // had the gather at as many instructions as the surface
                    // nets it feeds (`docs/PERFORMANCE.md`).
                    let first = apron_index(
                        (lo.x - full_lo.x) as usize,
                        (lo.y - full_lo.y) as usize,
                        (lo.z - full_lo.z) as usize,
                    );
                    match self.bricks.get(&neighbour) {
                        Some(Brick::Dense(data)) => {
                            let from = brick_index(
                                (lo.x - n_lo.x) as usize,
                                (lo.y - n_lo.y) as usize,
                                (lo.z - n_lo.z) as usize,
                            );
                            for plane in 0..planes {
                                for row in 0..rows {
                                    let a = first + row * APRON_DIM + plane * APRON_DIM * APRON_DIM;
                                    let b = from + row * BRICK_DIM + plane * BRICK_DIM * BRICK_DIM;
                                    if run == 1 {
                                        samples[a] = data[b];
                                    } else {
                                        samples[a..a + run].copy_from_slice(&data[b..b + run]);
                                    }
                                }
                            }
                        }
                        other => {
                            // Absent reads as outside.
                            let value = match other {
                                Some(Brick::Uniform(value)) => *value,
                                _ => OUTSIDE,
                            };
                            for plane in 0..planes {
                                for row in 0..rows {
                                    let a = first + row * APRON_DIM + plane * APRON_DIM * APRON_DIM;
                                    if run == 1 {
                                        samples[a] = value;
                                    } else {
                                        samples[a..a + run].fill(value);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        apron.set_coord(coord);
    }

    // ----------------------------------------------------------------- meshing

    /// Whether a varnish or a metal is laid anywhere on it and shown, so that
    /// its meshes carry a finish.
    pub(crate) fn shows_a_finish(&self) -> bool {
        self.layers.has_varnish() && !self.layers.finish().is_empty()
    }

    /// Mesh one brick into `out`, in world space.
    ///
    /// This is the only public path from voxels to triangles, and it gathers
    /// the apron itself. That is what makes the apron rule structural rather
    /// than a convention someone has to remember.
    ///
    /// **It also fills [`BrickMesh::mask`], and that is the whole reason the
    /// mask lives inside the volume** rather than beside it: this function
    /// takes only `&self`, so there is no expression that could hand one body's
    /// mesher another body's mask. The apron does not carry it: the eight
    /// voxels round a vertex are looked up by where they are in the world, so
    /// both bricks either side of a seam read the same eight and there is no
    /// step there. They are in the apron's box, no further out than the field
    /// is read, so what an edit marks for the remesh covers them
    /// ([`crate::mesh::MESH_REACH`]). See `volume/corners.rs`.
    pub fn mesh_brick(&self, coord: BrickCoord, scratch: &mut MeshScratch, out: &mut BrickMesh) {
        if self.neighbourhood_has_no_surface(coord) {
            out.clear();
            return;
        }
        self.gather_apron(coord, &mut scratch.apron);
        if !apron_straddles_zero(scratch.apron.samples()) {
            // **The second gate, and it catches what the first cannot.**
            // `neighbourhood_has_no_surface` does not ask a brick that has
            // voxels of its own, and one of those can be all one sign: the
            // band is three voxels wide on each side of the surface, so it
            // reaches into bricks the surface does not.
            //
            // The gather has been paid by this point and is mostly `memcpy` of
            // contiguous runs. What is skipped is surface nets over 35,937
            // cells, which is the expensive half.
            out.clear();
            return;
        }
        mesh_apron(&scratch.apron, coord, self.voxel_size, &mut scratch.surface_nets, out);
        if out.vertices.is_empty() {
            return;
        }
        let finishing = self.shows_a_finish();
        let painted = !self.display_paint().is_empty();
        // Where each vertex is in its cell, which a body with no mask and no
        // paint has no use for.
        scratch.within.clear();
        if painted || finishing || !self.mask.stores_nothing() {
            within_cells(scratch.apron.samples(), &scratch.surface_nets, &mut scratch.within);
        }
        self.mask.bytes_weighted_at_cells(coord, &out.cells, &scratch.within, &mut out.mask);
        // The paint, free for a body with none.
        // The stack put together, which for one plain layer is that layer.
        // See `paint/layers.rs`.
        // Blended over each cell's eight corners by where the vertex is in
        // the cell, so a boundary between two paints is a blend and not a
        // staircase of triangles, and a soft edge is drawn where it was
        // laid. See `PaintField::rgba_weighted_at_cells`.
        if !painted && !finishing {
            out.paint.resize(out.vertices.len(), crate::paint::field::BARE);
        } else {
            self.display_paint().rgba_weighted_at_cells(
                coord,
                &out.cells,
                &scratch.within,
                &mut out.paint,
            );
            // The finish a varnish or a metal laid, where one is shown,
            // blended as the colour is: until 2026-11-28 it was the nearest
            // voxel's code, and changed along a staircase of triangles where
            // the colour beside it faded. See `paint/finish.rs`.
            if finishing {
                crate::paint::finish::finish_weighted_at_cells(
                    self.layers.finish(),
                    coord,
                    &out.cells,
                    &scratch.within,
                    &mut out.finish,
                );
                crate::paint::finish::none_if_bare(&mut out.finish);
            }
        }
        debug_assert_eq!(
            out.mask.len(),
            out.vertices.len(),
            "one mask byte per vertex, or the pool writes a short attribute slice"
        );
    }
}

impl Volume {
    /// The mesher's own geometry for part of one brick, before any paint,
    /// mask or cut is put on it, into `scratch.surface_nets`: a vertex in
    /// apron coordinates for each cell from `low` to `high` of the brick's
    /// apron (each 0 to 32) the surface is in, the cell each came from, and
    /// three indices a triangle, for the quads of the cells a cell or more
    /// above `low` that the brick owns.
    ///
    /// The same gate, the same gather and the same mesher as
    /// [`Volume::mesh_brick`] (`surface_nets_within`), so what is drawn from
    /// it lies on the drawn surface to the bit (`mesh_brick`'s second gate,
    /// an apron of one sign, only saves the mesher's own finding that there
    /// is nothing): a vertex `local` in the apron is at
    /// `(local + origin - 1) * voxel_size` in the world, as `mesh_apron`
    /// puts it. Issue 240's catch preview draws the drawn surface itself
    /// this way.
    ///
    /// Only the samples from a voxel below `low` to two past `high` are
    /// gathered (the mesher reads from `low` to one past), and which of the
    /// apron those are is handed back: a reader may ask the field of those
    /// of the apron and no others. `None` where there is no surface there.
    pub(crate) fn brick_surface_within(
        &self,
        coord: BrickCoord,
        low: IVec3,
        high: IVec3,
        scratch: &mut MeshScratch,
    ) -> Option<(IVec3, IVec3)> {
        scratch.surface_nets.indices.clear();
        if self.neighbourhood_has_no_surface(coord) {
            return None;
        }
        let top = IVec3::splat(APRON_DIM as i32 - 1);
        let (from, to) = ((low - IVec3::ONE).max(IVec3::ZERO), (high + IVec3::splat(2)).min(top));
        self.gather_apron_within(coord, from, to, &mut scratch.apron);
        let (low, high) =
            (low.to_array().map(|at| at as usize), high.to_array().map(|at| at as usize));
        crate::mesh::surface_nets_within(
            scratch.apron.samples(),
            low,
            high,
            &mut scratch.surface_nets,
        );
        (!scratch.surface_nets.indices.is_empty()).then_some((from, to))
    }
}

/// Whether an apron holds values either side of zero, so a surface can cross it.
///
/// Surface nets emits a vertex only where a cell's eight corners straddle zero,
/// so an apron entirely one side of zero produces nothing at all. Answering that
/// costs one linear scan of 39,304 floats -- which the CPU does at memory speed
/// and can vectorise -- against a surface-nets pass over 35,937 cells, which it
/// cannot.
///
/// **Zero counts as being on both sides**, so an apron containing one is sent
/// down the full path. `>= 0` and `> 0` split the lattice differently and which
/// convention the mesher uses is not this function's to assume. It counted as
/// not positive alone until 2026-12-30, and a hollow of exact zeros in the
/// solid, which the mesher draws, was not drawn (issue 643).
///
/// The two accumulators are deliberately kept separate rather than short
/// circuiting on the first sign change: a branch per sample would cost more
/// than the arithmetic on the overwhelmingly common case, which is an apron
/// that is entirely one sign and has to be read to the end anyway.
#[inline]
fn apron_straddles_zero(samples: &[f32; APRON_VOXELS]) -> bool {
    let mut any_not_negative = false;
    let mut any_not_positive = false;
    for value in samples {
        any_not_negative |= *value >= 0.0;
        any_not_positive |= *value <= 0.0;
    }
    any_not_negative && any_not_positive
}

impl Volume {
    /// Whether no surface can pass through a brick with no voxels of its own,
    /// decided without gathering its apron.
    ///
    /// **This is the cut's single biggest saving, and it is a saving on the
    /// remesh rather than on the cut.** Measured on the budget harness: a plane
    /// through the middle of the fixture dirties 669 bricks and **540 of them
    /// mesh to nothing** -- 81%. A shaped cut is much the same, 63% to 68%.
    /// Every one of those still paid a 34-cubed apron gather (39,304 samples
    /// copied) and a full surface-nets pass over 35,937 cells, to emit zero
    /// triangles. That is what a cut does: it removes material, so most of what
    /// it dirties ends up empty on one side or solid on the other.
    ///
    /// # Why it is sound
    ///
    /// A brick's mesh comes from its apron, and the apron is gathered from
    /// exactly this brick and its 26 neighbours. One stored as a single value
    /// -- a tile, or absent, which reads as [`OUTSIDE`] -- puts that value in
    /// it and no other. A `Dense` neighbour puts in only what lies within
    /// [`APRON_HALO`] of this brick: a face of 1,024 voxels, an edge of 32 or
    /// a corner, which are read where they are. Surface nets emits a vertex
    /// only where a cell's corners straddle zero, so if all of those values
    /// are strictly one side of zero, no cell can straddle and the mesh is
    /// empty.
    ///
    /// Until issue 631 any `Dense` neighbour sent the brick to the gather, and
    /// that is most of the bricks round a shell: of the 872 of the starting
    /// ball, 552 have no voxels of their own, 544 of those gathered an apron,
    /// and none of them had a triangle.
    ///
    /// A brick that is itself `Dense` is not asked: its own 32,768 voxels
    /// would have to be read, which is what this is trying to avoid, and it
    /// nearly always has surface in it.
    ///
    /// **Zero is treated as a crossing**, not as a sign. `>= 0` and `> 0` split
    /// the lattice differently and the mesher's convention is not this
    /// function's to assume, so a stored zero anywhere sends the brick down the
    /// full path rather than guessing which side it belongs to.
    fn neighbourhood_has_no_surface(&self, coord: BrickCoord) -> bool {
        if matches!(self.bricks.get(&coord), Some(Brick::Dense(_))) {
            return false;
        }
        // Which voxels of a neighbour, a step along an axis away, the apron
        // reads.
        let read = |step: i32| match step {
            -1 => BRICK_DIM - APRON_HALO..BRICK_DIM,
            0 => 0..BRICK_DIM,
            _ => 0..APRON_HALO,
        };
        let mut positive = false;
        let mut negative = false;
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let neighbour = BrickCoord(coord.0 + IVec3::new(dx, dy, dz));
                    let mut neither = false;
                    let mut note = |value: f32| {
                        let (above, below) = (value > 0.0, value < 0.0);
                        positive |= above;
                        negative |= below;
                        // Nought, or not a number.
                        neither |= !(above | below);
                    };
                    match self.bricks.get(&neighbour) {
                        // Absent reads as outside, which is the common case and
                        // the one this exists for: the air a cut opens up.
                        None => note(OUTSIDE),
                        Some(Brick::Uniform(value)) => note(*value),
                        Some(Brick::Dense(data)) => {
                            for z in read(dz) {
                                for y in read(dy) {
                                    let line = brick_index(0, y, z);
                                    for value in &data[line..line + BRICK_DIM][read(dx)] {
                                        note(*value);
                                    }
                                }
                            }
                        }
                    }
                    if neither || (positive && negative) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Mesh many bricks at once, across every core.
    ///
    /// `out` must already hold one mesh per coordinate; they are reused rather
    /// than allocated, so a stroke settles into steady state without touching
    /// the allocator. Each worker keeps its own scratch, which is why this does
    /// not take one.
    ///
    /// Meshing is read only on the volume and every brick is independent, so
    /// this is close to linear in the core count. Worth it: at the M2 target
    /// size a full mesh takes over two seconds on one core, and a stroke's
    /// remesh reaches 70 percent of its budget.
    pub fn mesh_bricks(&self, coords: &[BrickCoord], out: &mut [BrickMesh]) {
        self.mesh_bricks_telling(coords, out, None);
    }

    /// [`Volume::mesh_bricks`], a step a brick. Stopped, what is not meshed yet
    /// is left as it was.
    pub(crate) fn mesh_bricks_telling(
        &self,
        coords: &[BrickCoord],
        out: &mut [BrickMesh],
        steps: Option<&Steps<'_>>,
    ) {
        crate::mesh::each_of(coords, out, |coord, scratch, mesh| {
            if steps.is_none_or(Steps::goes_on) {
                self.mesh_brick(*coord, scratch, mesh);
                steps.inspect(|steps| steps.step(1));
            }
        });
    }

    // ---------------------------------------------------------- dirty tracking

    /// Mark for the remesh every brick whose drawn mesh a change to an
    /// inclusive world voxel range can change: the range grown by
    /// [`crate::mesh::MESH_REACH`] on every side ([`crate::mesh::bricks_reached`]),
    /// because a brick's apron reads a voxel into each neighbour and its
    /// crease shading reads one more.
    pub fn mark_dirty_voxel_range(&mut self, min_voxel: IVec3, max_voxel: IVec3) {
        self.dirty.changed(min_voxel, max_voxel);
    }

    /// Mark the bricks that the field this one takes the place of had, and
    /// every brick whose mesh read them: each is meshed again, to nothing
    /// where this field has nothing, and the renderer lets go of what it
    /// drew there. The brick past the last of a field owns the quads on its
    /// low faces, so those with voxels are not all of them.
    pub fn mark_where_it_was(&mut self, was: impl IntoIterator<Item = BrickCoord>) {
        for coord in was {
            self.dirty.unwritten(coord.origin(), coord.max_voxel());
        }
    }

    /// Take from `was`, whose place this copy of it takes, what is of the
    /// body and not of what it is made of: the layer in hand, and the marks not
    /// meshed yet. The layer by its id: what was written may have put others
    /// in below it (`paint/joined.rs`).
    pub(crate) fn stands_for(&mut self, was: &mut Volume) {
        if let Some(at) = self.layers.index_of(was.layers.active_id()) {
            self.set_active_layer(at);
        }
        self.dirty.take_over(&mut was.dirty);
    }

    /// Mark every brick that can carry geometry: those with data, plus their
    /// neighbours, because a brick with no voxels of its own still owns the
    /// quads on its low faces.
    ///
    /// This is a load time operation, used after seeding or opening a model.
    /// It is proportional to the whole volume and so must never run per frame.
    pub fn mark_everything_dirty(&mut self) {
        self.dirty.expect(self.bricks.len());
        for coord in self.bricks.keys() {
            self.dirty.unwritten(coord.origin(), coord.max_voxel());
        }
    }

    #[inline]
    pub fn dirty_count(&self) -> usize {
        self.dirty.len()
    }

    /// Move the dirty set into `out`, keeping both allocations.
    pub fn take_dirty(&mut self, out: &mut Vec<BrickCoord>) {
        out.clear();
        self.drain_dirty(|coord| out.push(coord));
    }

    /// Move the dirty set out one coordinate at a time, keeping the set's
    /// allocation.
    ///
    /// A callback rather than a returned iterator so that a caller collecting
    /// several volumes' dirty sets into ONE list -- which is what
    /// [`crate::body::Document::take_dirty`] does, so that the remesh can tag
    /// each coordinate with the body it came from -- needs no scratch vector
    /// per volume. A per-body scratch would be an allocation on the stroke
    /// path, which is the one path in this engine that must never touch the
    /// allocator.
    pub fn drain_dirty(&mut self, mut visit: impl FnMut(BrickCoord)) {
        // The composite of the paint, put together again in the bricks about
        // to be meshed, which are the ones anything changed. See
        // `paint/layers.rs`.
        self.put_the_layers_together();
        tally::marked(|| self.dirty_count());
        for coord in self.dirty.drain() {
            visit(coord);
        }
    }

    /// The lowest and the highest brick marked by a change since the last
    /// drain, or since the bounds were measured, each way.
    pub(crate) fn dirty_over(&self) -> Option<(BrickCoord, BrickCoord)> {
        self.dirty.over()
    }

    /// Whoever keeps [`Volume::world_bounds`] has just asked for them: what is
    /// marked so far is in them.
    pub(crate) fn bounds_measured(&mut self) {
        self.dirty.forget_over();
    }

    // ------------------------------------------------------------------ editing

    /// Inclusive voxel bounds covering a world space box.
    pub fn voxel_bounds(&self, min_world: Vec3, max_world: Vec3) -> (IVec3, IVec3) {
        (
            (min_world / self.voxel_size).floor().as_ivec3(),
            (max_world / self.voxel_size).ceil().as_ivec3(),
        )
    }

    /// World space position of a voxel's centre.
    #[inline]
    pub fn voxel_position(&self, voxel: IVec3) -> Vec3 {
        voxel.as_vec3() * self.voxel_size
    }

    /// Copy the field over an inclusive voxel box into `region`, grown by one
    /// voxel on every side so gradients and neighbour averages are available
    /// throughout the box.
    ///
    /// Brushes read from this copy rather than from the volume so that every
    /// voxel sees the same starting field, whatever order the writes happen in.
    ///
    /// Copied brick by brick in contiguous runs along X rather than by sampling
    /// each voxel. A stamp of radius 12 voxels covers about 20 000 samples, and
    /// looking every one of them up through the brick map put the fast drag
    /// case within one percent of the edit budget on its own.
    ///
    /// A plane of the box at a time, across every core once there is enough of
    /// it to be worth the hand off. The planes are disjoint and the volume is
    /// only read, so there is nothing to synchronise. It is worth doing: a
    /// 20 mm brush at a quarter millimetre voxel copies sixteen megabytes, and
    /// one core moves that at about the speed one core can write memory, which
    /// was a third of the whole stamp.
    ///
    /// For a stamp, which knows what it will visit, there is a copy of no more
    /// than that ([`Volume::plan_edit`]).
    ///
    /// Every element of the box is written exactly once -- the bricks tile it
    /// -- which is what lets [`FieldRegion::resize`] hand back a dirty buffer
    /// rather than zeroing it first.
    pub fn snapshot(&self, lo: IVec3, hi: IVec3, region: &mut FieldRegion) {
        self.snapshot_of(lo, hi, None, region, |coord| self.bricks.get(&coord));
    }

    /// [`Volume::snapshot`] of the field **as it was before the open
    /// stroke**: each brick the stroke has changed is copied from the
    /// stroke's own undo record and not from the volume. With no stroke
    /// open it is [`Volume::snapshot`].
    ///
    /// What lets a stroke lay one layer however often it crosses itself:
    /// every stamp works from what was there before any of them. See
    /// `brush::compound::layer`, and [`Volume::edit_paint_bricks`], which is
    /// the same idea for paint.
    pub fn snapshot_before(&self, lo: IVec3, hi: IVec3, region: &mut FieldRegion) {
        self.snapshot_of(lo, hi, None, region, |coord| self.brick_before(coord));
    }

    /// The brick at `coord` as it was before the open stroke: out of the
    /// stroke's undo record if the stroke has changed it, and the brick the
    /// volume holds if it has not or no stroke is open.
    #[inline]
    pub(crate) fn brick_before_stroke(&self, coord: BrickCoord) -> Option<&Brick> {
        self.brick_before(coord)
    }

    #[inline]
    fn brick_before(&self, coord: BrickCoord) -> Option<&Brick> {
        match self.recorder.as_ref().and_then(|recorder| recorder.get(&coord)) {
            Some(prior) => prior.as_ref(),
            None => self.bricks.get(&coord),
        }
    }

    /// [`Volume::sample_voxel`] of the field as it was before the open
    /// stroke.
    pub fn sample_voxel_before(&self, voxel: IVec3) -> f32 {
        let coord = BrickCoord::containing(voxel);
        match self.brick_before(coord) {
            None => OUTSIDE,
            Some(brick) => {
                let local = voxel - coord.origin();
                brick.get(local.x as usize, local.y as usize, local.z as usize)
            }
        }
    }

    /// [`Volume::sample_world`] of the field as it was before the open
    /// stroke.
    pub fn sample_world_before(&self, point: Vec3) -> f32 {
        self.sampler_before().sample(point)
    }

    /// [`Volume::gradient_world`] of the field as it was before the open
    /// stroke: the way the surface faced there.
    pub fn gradient_world_before(&self, point: Vec3) -> Vec3 {
        self.sampler_before().gradient(point)
    }

    /// What an edit planned by [`Volume::plan_edit`] can read of the field,
    /// copied into `region` as [`Volume::snapshot`] of the box `lo` to `hi`
    /// would have it, and no more than that: `reads` voxels round each part of
    /// the box that the edit visits.
    ///
    /// Most of the box of a large brush is bricks that its plan leaves out, so
    /// the plan comes first and the copy after it (issue 53). A voxel further
    /// than `reads` from every one visited may hold anything: where debug
    /// assertions are on it is not a number, so that an edit which reads one is
    /// found out.
    pub(crate) fn snapshot_for(
        &self,
        planned: &Planned,
        lo: IVec3,
        hi: IVec3,
        reads: i32,
        region: &mut FieldRegion,
    ) {
        let wanted = planned.reads_of(lo, hi, reads);
        self.snapshot_of(lo, hi, Some(&wanted), region, |coord| self.bricks.get(&coord));
    }

    /// [`Volume::snapshot_for`] of the field as it was before the open stroke,
    /// as [`Volume::snapshot_before`] has it.
    pub(crate) fn snapshot_before_for(
        &self,
        planned: &Planned,
        lo: IVec3,
        hi: IVec3,
        reads: i32,
        region: &mut FieldRegion,
    ) {
        let wanted = planned.reads_of(lo, hi, reads);
        self.snapshot_of(lo, hi, Some(&wanted), region, |coord| self.brick_before(coord));
    }

    /// [`Volume::snapshot`] of the box `lo` to `hi`, of no more of it than the
    /// inclusive boxes `parts` and `reads` voxels round each.
    pub(crate) fn snapshot_round(
        &self,
        lo: IVec3,
        hi: IVec3,
        region: &mut FieldRegion,
        reads: i32,
        parts: impl Iterator<Item = (IVec3, IVec3)>,
    ) {
        let wanted = Wanted::of(lo, hi, reads, parts);
        self.snapshot_of(lo, hi, Some(&wanted), region, |coord| self.bricks.get(&coord));
    }

    /// The copy that the snapshots of the field share, with where a brick
    /// comes from left to the caller.
    fn snapshot_of<'a>(
        &'a self,
        lo: IVec3,
        hi: IVec3,
        wanted: Option<&Wanted>,
        region: &mut FieldRegion,
        brick_at: impl Fn(BrickCoord) -> Option<&'a Brick> + Sync,
    ) {
        Self::copy_box(lo, hi, wanted, region, brick_at, |brick, from, row| match brick {
            None => row.fill(OUTSIDE),
            Some(Brick::Uniform(value)) => row.fill(*value),
            Some(Brick::Dense(data)) => row.copy_from_slice(&data[from..from + row.len()]),
        });
    }

    /// The copy itself, of the field or of the mask: `held` finds what is at
    /// a brick, once for each plane of it, and `lay` writes a run along X of
    /// it, from the index in the brick it is given. All of the box, or what is
    /// `wanted` of it.
    fn copy_box<B>(
        lo: IVec3,
        hi: IVec3,
        wanted: Option<&Wanted>,
        region: &mut FieldRegion,
        held: impl Fn(BrickCoord) -> B + Sync,
        lay: impl Fn(&B, usize, &mut [f32]) + Sync,
    ) {
        /// Samples to copy below which the copy stays on one core.
        const PARALLEL_SNAPSHOT_THRESHOLD: usize = 8 * BRICK_VOXELS;

        let _copying = tally::during(Part::Copying);
        let lo = lo - IVec3::ONE;
        let hi = hi + IVec3::ONE;
        let size = hi - lo + IVec3::ONE;
        let values = region.resize(lo, hi);
        // See [`Volume::snapshot_for`].
        #[cfg(debug_assertions)]
        if wanted.is_some() {
            values.fill(f32::NAN);
        }
        let samples = wanted.map_or(values.len(), Wanted::voxels);
        tally::copied(|| samples * size_of::<f32>());

        let b_min = BrickCoord::containing(lo).0;
        let b_max = BrickCoord::containing(hi).0;
        let plane = (size.x * size.y) as usize;

        let fill_plane = |wz: i32, slab: &mut [f32]| {
            let bz = BrickCoord::containing(IVec3::new(lo.x, lo.y, wz)).0.z;
            for by in b_min.y..=b_max.y {
                for bx in b_min.x..=b_max.x {
                    let coord = BrickCoord::new(bx, by, bz);
                    let brick_lo = coord.origin();
                    let (part_lo, part_hi) = match wanted {
                        None => (brick_lo, coord.max_voxel()),
                        Some(wanted) => wanted.of_brick(coord),
                    };

                    // The part of this brick's column that falls inside the box.
                    let from_x = lo.x.max(part_lo.x);
                    let to_x = hi.x.min(part_hi.x);
                    let from_y = lo.y.max(part_lo.y);
                    let to_y = hi.y.min(part_hi.y);
                    if from_x > to_x || from_y > to_y || wz < part_lo.z || wz > part_hi.z {
                        continue;
                    }

                    let run = (to_x - from_x + 1) as usize;
                    let brick = held(coord);

                    for wy in from_y..=to_y {
                        let start = ((from_x - lo.x) + (wy - lo.y) * size.x) as usize;
                        let from = brick_index(
                            (from_x - brick_lo.x) as usize,
                            (wy - brick_lo.y) as usize,
                            (wz - brick_lo.z) as usize,
                        );
                        lay(&brick, from, &mut slab[start..start + run]);
                    }
                }
            }
        };

        if samples >= PARALLEL_SNAPSHOT_THRESHOLD {
            values.par_chunks_mut(plane).enumerate().for_each(|(index, slab)| {
                fill_plane(lo.z + index as i32, slab);
            });
        } else {
            for (index, slab) in values.chunks_mut(plane).enumerate() {
                fill_plane(lo.z + index as i32, slab);
            }
        }
    }

    /// Apply `edit` to every voxel in an inclusive voxel box, allocating bricks
    /// as needed and marking the affected region dirty.
    ///
    /// `edit` receives the voxel coordinate, its world position and its current
    /// value, and returns the new value, which is clamped to the narrow band.
    ///
    /// Cost is proportional to the box, never to the size of the model. That
    /// property is the whole point of the brick grid and must not regress.
    ///
    /// **Not masked.** The voxeliser and the tests are the callers, and neither
    /// is a brush. The plane cut is NOT one of them despite the shape of what it
    /// does: it classifies bricks itself, because its `Removes` verdict deletes
    /// a whole brick rather than writing voxels and no multiply in this path
    /// could reach that. It answers for the mask on its own -- see
    /// [`crate::clip`].
    pub fn edit_voxels(
        &mut self,
        v_min: IVec3,
        v_max: IVec3,
        edit: impl Fn(IVec3, Vec3, f32) -> f32 + Sync,
    ) {
        self.edit_voxels_where(
            v_min,
            v_max,
            0,
            false,
            Settled::NONE,
            |_| BrickVerdict::Whole,
            |voxel, position, value, _free| edit(voxel, position, value),
        );
    }

    /// Apply `edit` to an inclusive voxel box, leaving out whatever `decide`
    /// says cannot change.
    ///
    /// A skipped brick is not read, not made dense, not recorded for undo and
    /// not written. That is what makes it worth having: a brush box grows with
    /// the cube of the radius, but the part of it near the surface does not,
    /// and everything else is deep interior or far exterior that the edit
    /// cannot change. Promoting those to dense costs 128 KB and a memset each
    /// before the edit discovers it had nothing to do.
    ///
    /// `reach` is how many voxels past the one it is writing the edit can read,
    /// and it is what [`BrickVerdict::OnlyNearDifferentNeighbours`] is resolved
    /// against. Declaring too little is a silently wrong result, so an edit
    /// that starts resampling from further away has to widen this at the same
    /// time. Zero means it reads only the voxel it writes. It may be more than
    /// a brick, and the bricks that far off are asked.
    ///
    /// `decide` is called once per brick of the box, in an unspecified order,
    /// and must be a pure function of the preview: it decides whether work
    /// happens, so an answer that varies for the same brick makes the result
    /// depend on iteration order.
    ///
    /// # `use_mask` is a `bool` and not an `Option<&MaskField>`
    ///
    /// Forced by the borrow checker rather than preferred. The mask lives
    /// inside the volume, and both callers hold a `&mut Volume`, so
    /// `volume.edit_voxels_where(.., &volume.mask, ..)` would need a shared
    /// borrow of `self.mask` outliving call activation while `&mut self` is
    /// live; two phase borrows do not rescue it. The fix is the one `scratch`
    /// already uses below: lift the mask off `self` for the duration and put it
    /// back. That also means no expression can hand one body's edit another
    /// body's mask, which is half the reason the mask lives inside `Volume` at
    /// all.
    ///
    /// An edit that passes `false` sees a `free` of exactly 1.0 at every voxel
    /// and a [`BrickPreview::mask`] of `Some(`[`UNMASKED`]`)` at every brick.
    #[allow(clippy::too_many_arguments)]
    pub fn edit_voxels_where(
        &mut self,
        v_min: IVec3,
        v_max: IVec3,
        reach: i32,
        use_mask: bool,
        settled: Settled,
        decide: impl Fn(&BrickPreview) -> BrickVerdict,
        edit: impl Fn(IVec3, Vec3, f32, f32) -> f32 + Sync,
    ) {
        self.edit_voxels_skipping(v_min, v_max, reach, use_mask, settled, None, decide, edit);
    }

    /// [`Volume::edit_voxels_where`], for an edit that can say for itself
    /// which voxels of a brick it would leave exactly as they are.
    ///
    /// `leave` is asked once for each brick the edit visits, on whichever
    /// thread is about to write it, and sets a bit for each voxel that is not
    /// to be visited: a `u32` a line of the brick, lines indexed `y + z * 32`,
    /// the brick's lowest voxel at bit 0 of line 0. It is handed what the
    /// brick holds, and lines of noughts. **A bit set is a promise** that `edit`
    /// would return that
    /// voxel's value unchanged, as [`Settled`] is: nothing here can check it,
    /// and a wrong one is a voxel that should have been written and was not.
    ///
    /// For an edit that knows more than the field does. A solid being joined
    /// knows how far it is from a point, and so that all of a block of voxels
    /// is out of its reach, from one question asked at the block's middle.
    pub fn edit_voxels_leaving(
        &mut self,
        v_min: IVec3,
        v_max: IVec3,
        use_mask: bool,
        decide: impl Fn(&BrickPreview) -> BrickVerdict,
        leave: impl Fn(BrickCoord, Held<'_>, &mut [u32; BRICK_DIM * BRICK_DIM]) + Sync,
        edit: impl Fn(IVec3, Vec3, f32, f32) -> f32 + Sync,
    ) {
        self.edit_voxels_skipping(
            v_min,
            v_max,
            0,
            use_mask,
            Settled::NONE,
            Some(&leave),
            decide,
            edit,
        );
    }

    /// [`Volume::edit_voxels_where`], for an edit that can do a run of voxels
    /// at once: see [`VoxelEdit::run`]. Everything else is the same, and so
    /// is what is written.
    ///
    /// Apart from its sibling because a closure's arguments can only be
    /// worked out for it where a closure is what is asked for, and every
    /// other edit in the crate is a closure.
    #[allow(clippy::too_many_arguments)]
    pub fn edit_voxels_by_runs(
        &mut self,
        v_min: IVec3,
        v_max: IVec3,
        reach: i32,
        use_mask: bool,
        settled: Settled,
        decide: impl Fn(&BrickPreview) -> BrickVerdict,
        edit: impl VoxelEdit,
    ) {
        self.edit_voxels_skipping(v_min, v_max, reach, use_mask, settled, None, decide, edit);
    }

    /// [`Volume::edit_voxels_leaving`], for an edit that works from what each
    /// voxel held before the open stroke: see [`VoxelEdit::since`].
    pub(crate) fn edit_voxels_since(
        &mut self,
        v_min: IVec3,
        v_max: IVec3,
        use_mask: bool,
        decide: impl Fn(&BrickPreview) -> BrickVerdict,
        leave: impl Fn(BrickCoord, Held<'_>, &mut [u32; BRICK_DIM * BRICK_DIM]) + Sync,
        edit: impl VoxelEdit,
    ) {
        let (none, given) = (Settled::NONE, Some(&leave as &Leave<'_>));
        self.edit_voxels_skipping(v_min, v_max, 0, use_mask, none, given, decide, edit);
    }

    /// [`Volume::edit_voxels_since`] of the bricks `visits` lists, strictly
    /// ascending in z, y and x, for an edit that has worked out for itself
    /// which it may change and where in each. `asked` is about how many voxels
    /// that is, or how many times one is asked of something, which says
    /// whether it is worth the other cores.
    ///
    /// For an edit whose bricks lie along a line, where a plan of the box they
    /// are in is a plan of the empty space beside it.
    pub(crate) fn edit_visits_since(
        &mut self,
        visits: &[Visit],
        asked: i64,
        leave: impl Fn(BrickCoord, Held<'_>, &mut [u32; BRICK_DIM * BRICK_DIM]) + Sync,
        edit: &impl VoxelEdit,
    ) {
        let _visiting = tally::during(Part::Visiting(Grid::Field));
        let mut taken = std::mem::take(&mut self.scratch.taken);
        let mask = std::mem::take(&mut self.mask);
        let skips = Skips::Given(&leave);
        #[cfg(test)]
        let skips = if settled::off() { Skips::None } else { skips };
        let pass = Pass { edit, voxel_size: self.voxel_size, mask: Some(&mask), skips, ball: None };
        if asked >= PARALLEL_VOXEL_THRESHOLD {
            self.edit_planned_across_cores(visits, &mut taken, &pass);
        } else {
            self.edit_planned_on_one_core(visits, &pass);
        }
        self.mask = mask;
        self.scratch.taken = taken;
    }

    #[allow(clippy::too_many_arguments)]
    fn edit_voxels_skipping(
        &mut self,
        v_min: IVec3,
        v_max: IVec3,
        reach: i32,
        use_mask: bool,
        settled: Settled,
        given: Option<&Leave<'_>>,
        decide: impl Fn(&BrickPreview) -> BrickVerdict,
        edit: impl VoxelEdit,
    ) {
        let planned = self.plan_edit(v_min, v_max, reach, use_mask, decide);
        self.write_planned_leaving(planned, settled, given, edit);
    }

    /// The first half of [`Volume::edit_voxels_where`]: which bricks of the box
    /// the edit will visit, and how much of each. The second is
    /// [`Volume::write_planned`], and nothing may write this body between them.
    ///
    /// For an edit that reads a copy of the field: what it visits says how much
    /// of the field it can read ([`Volume::snapshot_for`]).
    pub(crate) fn plan_edit(
        &mut self,
        v_min: IVec3,
        v_max: IVec3,
        reach: i32,
        use_mask: bool,
        decide: impl Fn(&BrickPreview) -> BrickVerdict,
    ) -> Planned {
        // Lifted off the volume, and put back when the edit is written, so
        // that the next stamp reuses the same allocations.
        let mut scratch = std::mem::take(&mut self.scratch);
        let mask = use_mask.then_some(&self.mask);
        self.plan_visits(v_min, v_max, reach, mask, decide, &mut scratch.plan);
        Planned { scratch, reach, use_mask, written: self.written() }
    }

    /// What a write of the field or the mask moves on.
    fn written(&self) -> (u64, u64) {
        (self.field_generation, self.mask.revision())
    }

    /// Write the edit that [`Volume::plan_edit`] planned. `settled` is
    /// [`Volume::edit_voxels_where`]'s.
    pub(crate) fn write_planned(
        &mut self,
        planned: Planned,
        settled: Settled,
        edit: impl VoxelEdit,
    ) {
        self.write_planned_leaving(planned, settled, None, edit);
    }

    fn write_planned_leaving(
        &mut self,
        planned: Planned,
        settled: Settled,
        given: Option<&Leave<'_>>,
        edit: impl VoxelEdit,
    ) {
        let Planned { mut scratch, reach, use_mask, written } = planned;
        debug_assert_eq!(written, self.written(), "written since it was planned");
        // What a test compares a skip against: the same edit, every voxel
        // visited.
        #[cfg(test)]
        let (given, settled) =
            if settled::off() { (None, Settled::NONE) } else { (given, settled) };
        let ball =
            settled.within.map(|(centre, radius)| Ball::new(centre, radius, self.voxel_size));
        let _visiting = tally::during(Part::Visiting(Grid::Field));
        // Lifted off the volume while the bricks are written, and put back at
        // the end. See the note on [`Volume::edit_voxels_where`] on why the
        // mask has to travel this way rather than as a parameter.
        let mask = std::mem::take(&mut self.mask);
        let masking = use_mask.then_some(&mask);

        let voxels = scratch.plan.voxels;

        // The voxels of the visited bricks that the edit has said it cannot
        // change, found before anything is written. See `volume/settled.rs`.
        let parallel = voxels >= PARALLEL_VOXEL_THRESHOLD;
        let settled =
            self.make_lines(&mut scratch, reach, settled, voxels, parallel).then_some(settled);
        let surroundings = settled.map(|claim| Surroundings {
            fills: &scratch.plan.fills,
            lines: &scratch.lines,
            store: &scratch.line_store,
            grid_min: scratch.plan.grid_min,
            grid_size: scratch.plan.grid_size,
            reach,
            claim,
        });

        let skips = match (given, surroundings.as_ref()) {
            (Some(leave), _) => Skips::Given(leave),
            (None, Some(surroundings)) => Skips::Settled(surroundings),
            (None, None) => Skips::None,
        };

        let ball = ball.as_ref();
        let pass = Pass { edit: &edit, voxel_size: self.voxel_size, mask: masking, skips, ball };
        if parallel {
            self.edit_planned_across_cores(&scratch.plan.visits, &mut scratch.taken, &pass);
        } else {
            self.edit_planned_on_one_core(&scratch.plan.visits, &pass);
        }

        // The bricks that changed were marked dirty as they were found, each
        // with whichever neighbours' aprons read what it changed. It used to
        // be the whole box, whatever of it had changed, and the box of a brush
        // many bricks across is mostly bricks the surface is nowhere near:
        // each was handed to the remesh to find that out.
        self.mask = mask;
        self.scratch = scratch;
    }

    /// Make the lines of bits the settled voxels are found from, for an edit
    /// that claims some. Returns whether they were made: `false` leaves the
    /// edit visiting every voxel, as it would with nothing claimed.
    ///
    /// Not for a small edit. The lines are a pass over every brick with
    /// detail in it that the edit's bricks touch, and below about a brick's
    /// worth of voxels to visit that pass costs more than the voxels it
    /// spares. The line is drawn from `stroke_profile` (`docs/PERFORMANCE.md`).
    fn make_lines(
        &self,
        scratch: &mut EditScratch,
        reach: i32,
        claim: Settled,
        voxels: i64,
        parallel: bool,
    ) -> bool {
        /// Voxels to visit below which the lines are not worth making.
        const WORTH_IT: i64 = BRICK_VOXELS as i64;

        if !claim.any() || voxels < WORTH_IT || !(0..=settled::MOST_REACH).contains(&reach) {
            return false;
        }
        #[cfg(test)]
        if settled::off() {
            return false;
        }
        let _planning = tally::during(Part::Planning);
        let EditScratch { plan, lines, line_store, lines_wanted, .. } = scratch;
        let Plan {
            fills,
            grid_min,
            grid_size,
            visits,
            #[cfg(test)]
            stats,
            ..
        } = plan;
        let (grid_min, grid_size) = (*grid_min, *grid_size);
        let at = |brick: IVec3| {
            let local = brick - grid_min;
            (local.x + local.y * grid_size.x + local.z * grid_size.x * grid_size.y) as usize
        };

        // Which bricks' lines are wanted: a visited brick with detail in it,
        // and each of the 26 round it that has detail too.
        lines.clear();
        lines.resize(fills.len(), settled::NO_LINES);
        lines_wanted.clear();
        for visit in visits.iter() {
            if fills[at(visit.coord.0)].is_some() {
                continue;
            }
            #[cfg(test)]
            {
                stats.bricks_settled += 1;
            }
            for index in 0..27 {
                let offset = IVec3::new(index % 3, index / 3 % 3, index / 9) - IVec3::ONE;
                let brick = visit.coord.0 + offset;
                let slot = at(brick);
                if fills[slot].is_none() && lines[slot] == settled::NO_LINES {
                    lines[slot] = lines_wanted.len() as u32;
                    lines_wanted.push(BrickCoord(brick));
                }
            }
        }
        if lines_wanted.is_empty() {
            return false;
        }
        // Kept from stamp to stamp, so that a stroke allocates these once.
        if line_store.len() < lines_wanted.len() {
            line_store.resize(lines_wanted.len(), Lines::EMPTY);
        }
        let read = |(lines, coord): (&mut Lines, &BrickCoord)| match self.bricks.get(coord) {
            Some(Brick::Dense(data)) => lines.read(data),
            // The planner saw detail here a moment ago and nothing has been
            // written since. Were it not so, lines that claim nothing.
            _ => *lines = Lines::EMPTY,
        };
        let store = &mut line_store[..lines_wanted.len()];
        if parallel {
            store.par_iter_mut().zip(lines_wanted.par_iter()).for_each(read);
        } else {
            store.iter_mut().zip(lines_wanted.iter()).for_each(read);
        }
        true
    }

    /// Which bricks of a box an edit of the field will visit, and how much of
    /// each: [`Plan::make`] of the field's bricks. An edit that passed no mask
    /// sees one that protects nothing.
    ///
    /// Always with the ring round the box, whatever the reach:
    /// `Volume::make_lines` reads it.
    fn plan_visits(
        &self,
        v_min: IVec3,
        v_max: IVec3,
        reach: i32,
        mask: Option<&MaskField>,
        decide: impl Fn(&BrickPreview) -> BrickVerdict,
        plan: &mut Plan<f32>,
    ) {
        plan.make(
            v_min,
            v_max,
            Some(reach),
            |coord| self.brick_fill(coord),
            |coord| mask.map_or(Some(UNMASKED), |mask| mask.protection_fill(coord)),
            decide,
        );
    }

    /// One brick at a time, resolving and writing each before moving on.
    fn edit_planned_on_one_core<F: VoxelEdit>(&mut self, visits: &[Visit], pass: &Pass<'_, F>) {
        for visit in visits {
            let coord = visit.coord;
            let mut lifted = Lifted::out_of(&mut self.bricks, self.recorder.as_ref(), coord);
            let altered = write_voxels(pass, visit, &mut lifted, self.recorder.as_ref());
            lifted.put_back(&mut self.bricks, self.recorder.as_mut(), coord);
            self.field_altered(coord, altered);
        }
    }

    /// Lift the planned bricks out of the map, write them across every core,
    /// then put them back.
    ///
    /// Lifting them is what allows several to be held mutably at once, and it
    /// costs a pointer move each rather than a scan of the whole volume.
    ///
    /// The promotion to dense happens inside the parallel phase rather than
    /// while the bricks are being lifted out. It is a 128 KB allocation and
    /// memset per brick, and a large brush plans enough of them that doing it
    /// on one thread was a third of the cost of the whole edit. The copy for
    /// the stroke's record is made there too, and that of a brick another body
    /// shares (issue 649).
    ///
    /// # What makes this safe to run across cores
    ///
    /// Each entry owns its brick outright for the duration, so the parallel
    /// phase shares nothing mutable; `edit` is `Sync` and only reads, and what
    /// the resampling brushes read is a *copy* taken before the edit rather
    /// than the volume being written. The one precondition that is not
    /// self-evident is that `visits` holds each brick at most once -- a repeat
    /// would lift the tile left in the first one's place, edit that, and then
    /// overwrite the first entry's work on the way back in, losing an edit
    /// silently and only sometimes. `plan_visits` walks a brick range and emits
    /// one visit per brick, so it holds; the assertion below is what keeps it
    /// holding if that ever stops being how visits are produced.
    fn edit_planned_across_cores<F: VoxelEdit>(
        &mut self,
        visits: &[Visit],
        taken: &mut Vec<Taken>,
        pass: &Pass<'_, F>,
    ) {
        debug_assert!(
            visits.windows(2).all(|pair| {
                let (a, b) = (pair[0].coord.0, pair[1].coord.0);
                (a.z, a.y, a.x) < (b.z, b.y, b.x)
            }),
            "visits must be strictly ascending, and so each brick at most once"
        );
        taken.clear();
        taken.extend(visits.iter().map(|visit| Taken {
            visit: *visit,
            lifted: Lifted::out_of(&mut self.bricks, self.recorder.as_ref(), visit.coord),
            altered: Altered::NONE,
        }));

        // Every brick is now a disjoint piece of memory that this thread owns,
        // and `edit` only reads, so there is nothing to synchronise. The mask
        // is shared and read-only for the whole stroke, so resolving each
        // brick's slab in here rather than while lifting the bricks out costs a
        // map lookup per brick on a worker instead of on this thread. The
        // stroke's record is as still: what goes into it goes in below.
        let recorder = self.recorder.as_ref();
        taken.par_iter_mut().for_each(|Taken { visit, lifted, altered }| {
            *altered = write_voxels(pass, visit, lifted, recorder);
        });

        let _marking = tally::during(Part::Marking);
        for Taken { visit, lifted, altered } in taken.drain(..) {
            lifted.put_back(&mut self.bricks, self.recorder.as_mut(), visit.coord);
            self.field_altered(visit.coord, altered);
        }
    }

    /// How many bricks the last edit decided to visit.
    ///
    /// For tests that need to see the skipping actually happening rather than
    /// just agreeing with the unskipped path, which it would also do if it
    /// skipped nothing.
    #[cfg(test)]
    pub(crate) fn last_visited_bricks(&self) -> usize {
        self.scratch.plan.visits.len()
    }

    /// What the last edit's planning phase decided.
    ///
    /// See [`plan::PlanStats`] for why the brick counts alone mislead.
    #[cfg(test)]
    pub(crate) fn last_plan(&self) -> plan::PlanStats {
        self.scratch.plan.stats
    }

    /// Apply `edit` to every voxel whose world position falls inside the
    /// inclusive world space box.
    pub fn edit_box(
        &mut self,
        min_world: Vec3,
        max_world: Vec3,
        edit: impl Fn(Vec3, f32) -> f32 + Sync,
    ) {
        let (v_min, v_max) = self.voxel_bounds(min_world, max_world);
        self.edit_voxels(v_min, v_max, |_, position, value| edit(position, value));
    }

    // -------------------------------------------------------------------- undo

    /// Begin recording the prior contents of every brick a stroke touches.
    ///
    /// One stroke is one undo entry, so this is called when the button goes
    /// down and [`Volume::end_stroke`] when it comes back up. Recording is per
    /// brick and happens on first touch only, so a stroke that passes over the
    /// same brick a hundred times still costs one snapshot of it.
    ///
    /// **Opening a recorder over a live one is a bug and no longer silent.**
    /// It used to overwrite the map, which threw away every brick recorded so
    /// far: the stroke went on carving, the entry that was finally pushed
    /// restored only the tail of it, and nothing anywhere said so. With more
    /// than one body it is also how a recorder ends up open on the body the
    /// user is NOT sculpting -- and `record_for_undo` does nothing at all when
    /// no recorder is open, so that carve is pushed nowhere, never sets
    /// `unsaved`, and does not even raise the discard prompt on the way out.
    /// A caller that cannot know whether a stroke is already live asks
    /// [`Volume::is_recording`] first.
    pub fn begin_stroke(&mut self) {
        debug_assert!(
            self.recorder.is_none(),
            "a stroke is already being recorded, and opening another would discard it"
        );
        // A stroke reads the relief as it stands however stale, so it has
        // to stand fresh when the stroke opens. See `paint/ball.rs`.
        self.refresh_relief();
        self.strokes_begun = self.strokes_begun.wrapping_add(1);
        self.recorder = Some(FxHashMap::default());
        self.mask_recorder = Some(FxHashMap::default());
        self.paint_recorder = Some(FxHashMap::default());
        // Every layer keeps a record of its own, since Move and Bulk carry
        // them all. See `paint/layers.rs`.
        self.layers.open_recorders();
        self.drift.begin_stroke();
        self.mask_polarity = None;
    }

    /// Whether the stroke being recorded has changed the paint of the
    /// layer in hand at the voxel `cell`. `false` with none open.
    pub(crate) fn painted_this_stroke(&self, cell: IVec3) -> bool {
        let recorded = self.paint_recorder.as_ref();
        recorded.and_then(|bricks| bricks.get(&BrickCoord::containing(cell))).is_some_and(
            |before| {
                let before =
                    before.as_ref().map_or(crate::paint::field::BARE, |brick| brick.at(cell));
                self.paint().at(cell) != before
            },
        )
    }

    /// Finish recording and return the undo entry, or `None` if the stroke
    /// changed nothing.
    ///
    /// **The only place the mask collapses.** Deliberately here rather than per
    /// edit: [`crate::Brick::is_collapsible`]'s saturated-only rule is an
    /// anti-thrash heuristic for a brick the next stamp is about to rewrite, and
    /// waiting for the end of the gesture removes the thrash it guards against.
    ///
    /// The collapse runs BEFORE the recording is taken and that is safe: it
    /// changes how a mask brick is stored and not one value any voxel reads
    /// back, while the recorder holds bricks copied out before the stroke wrote
    /// them.
    pub fn end_stroke(&mut self) -> Option<StrokeEdit> {
        {
            let _scanning = tally::during(Part::Scanning);
            self.mask.collapse();
            self.paint.collapse();
            self.layers.collapse_all();
        }
        // Each layer's record under its id, the active one's from the
        // volume's own recorder. Taken before the field's, which returns
        // early when no stroke was open.
        let active = self.layers.active_id();
        let mut paints: Vec<_> = self
            .paint_recorder
            .take()
            .unwrap_or_default()
            .into_iter()
            .map(|(coord, brick)| ((active, coord), brick))
            .collect();
        paints.extend(self.layers.take_records());
        // Paint that anything but a Move laid has not drifted.
        let mut drift = std::mem::take(&mut self.drift);
        let fields = self.layer_fields();
        let now = |layer, coord| fields[self.layers.index_of(layer)?].brick(coord);
        drift.forget_round(&paints, now, &self.bricks);
        let drifts = drift.end_stroke();
        self.drift = drift;
        let recorder = self.recorder.take()?;
        let masks = self.mask_recorder.take().unwrap_or_default();
        // The stroke is over: what reads the relief reads it fresh again.
        // See `paint/ball.rs`.
        self.refresh_relief();
        self.restack_where_a_film_went(paints.iter().map(|(at, _)| *at));
        let _copying = tally::during(Part::Copying);
        let edit = StrokeEdit::from_recording(recorder, masks, self.mask_polarity.take());
        let (paints, drifts) = (loose(paints), loose(drifts));
        // A stroke that changed paint and nothing else is still a stroke.
        match edit {
            Some(edit) => Some(edit.with_paints(paints).with_drifts(drifts)),
            // Paint that has drifted and not moved is nothing anyone sees,
            // so there is nothing to undo. The drift stands.
            None if paints.is_empty() => None,
            None => Some(StrokeEdit::default().with_paints(paints).with_drifts(drifts)),
        }
    }

    /// True while a stroke is being recorded.
    #[inline]
    pub fn is_recording(&self) -> bool {
        self.recorder.is_some()
    }

    /// The bricks of the field the open stroke has written, in a fixed
    /// order, and none with no stroke open. What each was before is
    /// [`Volume::brick_before_stroke`] of it. For what reads the whole of a
    /// stroke's change and nothing else of the body: `solid/lifted.rs`.
    pub(crate) fn stroke_bricks(&self) -> Vec<BrickCoord> {
        let mut coords: Vec<BrickCoord> = self
            .recorder
            .as_ref()
            .map_or_else(Vec::new, |recorder| recorder.keys().copied().collect());
        coords.sort_unstable();
        coords
    }

    /// Heap bytes the open stroke recorder is holding, or zero when none is.
    ///
    /// **This is the transient peak, and it is not the number history budgets
    /// against.** [`crate::StrokeEdit`] packs what it is given, so
    /// [`crate::StrokeEdit::bytes`] reports what the entry costs once it is
    /// pushed; between [`Volume::begin_stroke`] and [`Volume::end_stroke`] the
    /// recorder holds every captured brick as it found it, at 128 KB each for a
    /// dense one (one shared with another body is counted in full). A cut along
    /// the widest axis of a large scan therefore peaks at hundreds of megabytes
    /// that the history budget never sees, is never charged for, and would not
    /// refuse.
    ///
    /// It exists to be measured. Nothing enforces a limit on it today, and a
    /// limit invented without a measurement is how a legitimate cut on a large
    /// body starts being refused; anything that does eventually refuse should
    /// quote this rather than a ratio.
    pub fn recorder_bytes(&self) -> usize {
        let Some(recorder) = self.recorder.as_ref() else {
            return 0;
        };
        // The map's own entries are counted too. They are small beside a dense
        // brick, but a cut that captured ten thousand absent bricks holds ten
        // thousand entries and no heap at all, and reporting zero for that
        // would read as "the recorder is empty".
        let entries = recorder.len() * (size_of::<BrickCoord>() + size_of::<Option<Brick>>());
        entries + recorder.values().filter_map(Option::as_ref).map(Brick::heap_bytes).sum::<usize>()
    }

    /// Capture a brick's prior contents if a stroke is being recorded and this
    /// is the first time it has been touched. Returns whether it recorded.
    pub(crate) fn record_for_undo(&mut self, coord: BrickCoord) -> bool {
        let Some(recorder) = self.recorder.as_ref() else {
            return false;
        };
        if recorder.contains_key(&coord) {
            return false;
        }
        let _copying = tally::during(Part::Copying);
        let prior = self.bricks.get(&coord).map(Brick::before_a_write);
        self.recorder.as_mut().expect("checked just above").insert(coord, prior);
        true
    }

    /// Swap a set of bricks back into the volume and return what was there, so
    /// the caller can undo the undo.
    ///
    /// What each restored brick changes is marked for the remesh, as any
    /// write's is ([`Altered`]): a brick put back as it stands marks nothing.
    /// **The mask half is marked too**, and that is not symmetry for its own sake: the mask is baked
    /// into a vertex attribute at mesh time, so a mask brick put back by an undo
    /// is only on screen once the bricks it covers have been remeshed. Undoing a
    /// mask stroke and seeing the old tint stay is the same class of bug as
    /// undoing a carve and seeing the old triangles stay.
    pub fn apply_edit(&mut self, edit: StrokeEdit) -> StrokeEdit {
        let _copying = tally::during(Part::Copying);
        let (bricks, masks, paints, drifts, polarity) = edit.into_parts();
        // The paint half, on the mask half's terms and for its reason: it
        // is baked into the vertices at mesh time.
        let drift_inverse = self.drift.put_back(unpacked(drifts));
        let mut paint_inverse = Vec::with_capacity(paints.len());
        for ((layer, coord), brick) in unpacked(paints) {
            // Into the layer it was recorded on, wherever that is in the
            // stack now. One deleted since was put back by its own undo
            // first, being later in the history.
            let Some(field) = self.layers.field_mut(layer, &mut self.paint) else {
                continue;
            };
            let previous = field.brick(coord).cloned();
            field.restore_brick(coord, brick);
            let altered = Altered::of_side(coord, previous.as_ref(), field.brick(coord));
            paint_inverse.push(((layer, coord), previous));
            self.paint_altered(altered);
        }
        let mut inverse = Vec::with_capacity(bricks.len());
        for (coord, brick) in bricks {
            // Unpacked on the way in and packed on the way out: the live map
            // only ever holds a real `Brick`, and history only ever a
            // `Stored` one.
            let previous = match brick {
                Some(brick) => self.bricks.insert(coord, brick.brick()),
                None => self.bricks.remove(&coord),
            };
            inverse.push((coord, previous.as_ref().map(Stored::of)));
            let altered = Altered::of_field(coord, previous.as_ref(), self.brick(coord));
            self.field_altered(coord, altered);
        }

        let mut mask_inverse = Vec::with_capacity(masks.len());
        for (coord, brick) in unpacked(masks) {
            let previous = self.mask.brick(coord).cloned();
            self.mask.restore_brick(coord, brick);
            let altered = Altered::of_side(coord, previous.as_ref(), self.mask.brick(coord));
            mask_inverse.push((coord, previous));
            self.mask_altered(altered);
        }

        let polarity = polarity.map(|was| {
            let now = self.mask.inverted();
            self.mask.set_inverted(was);
            // **Nothing is marked dirty, deliberately.** It once had a
            // `mark_everything_dirty` here on the reading that polarity is
            // resolved at read, so every brick reads differently. It is
            // resolved at read by the SHADER: the vertex attribute carries the
            // stored byte and `Uniforms::mask_inverted` applies the flip per
            // draw, so a remesh would rebuild every brick to the bytes it
            // already holds. Undoing an Invert has to cost what the Invert cost
            // -- one word to the GPU -- or ctrl+Z after a Mask All is a 475 ms
            // whole-body remesh at the brick count the pool is sized for.
            now
        });

        // As a stroke's end does, and for its reason: the relief is told of
        // the change before anyone asks it. A brush that asked first found it
        // out of date and began an empty one, and the films near the next
        // change waited for chunks that nobody was working out.
        self.refresh_relief();

        StrokeEdit::from_parts(inverse, loose(mask_inverse), polarity)
            .with_paints(loose(paint_inverse))
            .with_drifts(loose(drift_inverse))
    }

    /// Put back, as it was before the open stroke, every brick the stroke
    /// has changed of those an inclusive voxel box touches, and mark what
    /// that moves for a remesh. The stroke stays open and its record whole:
    /// what is put back can be changed again and is still one undo.
    ///
    /// **By the brick, from the stroke's own record.** A gesture that is set
    /// down again on every frame (a shape being dragged out, a map) first
    /// puts the body back, and did it a voxel at a time: a copy of the whole
    /// box as it was before the stroke, and then every voxel of the box
    /// compared with it. A profile of a shape being dragged out had that at a
    /// third of everything the gesture did
    /// (`what_setting_a_shape_down_costs` under callgrind,
    /// `docs/PERFORMANCE.md`). The stroke's record already holds each brick
    /// it has changed as it was, and only those: putting them back is a copy
    /// of each, and a brick the stroke has not changed is not looked at.
    ///
    /// A whole brick is put back, where the box may touch only part of it.
    /// The caller is one that owns the stroke: whatever else of that brick
    /// the stroke changed goes back with it. A brick that held one value
    /// before the stroke holds one value again, and one that was not there
    /// is gone, where a voxel at a time left 128 KB of that value behind.
    pub fn restore_before(&mut self, lo: IVec3, hi: IVec3) {
        let _copying = tally::during(Part::Copying);
        let Volume { recorder, bricks, dirty, field_generation, field_touched, relief, .. } = self;
        let Some(recorder) = recorder.as_ref() else {
            return;
        };
        let (from, to) = (BrickCoord::containing(lo).0, BrickCoord::containing(hi).0);
        for z in from.z..=to.z {
            for y in from.y..=to.y {
                for x in from.x..=to.x {
                    let coord = BrickCoord::new(x, y, z);
                    let Some(prior) = recorder.get(&coord) else {
                        continue;
                    };
                    // To the bit, so that a nought of the other sign is put
                    // back too.
                    let altered = Altered::of_field(coord, bricks.get(&coord), prior.as_ref());
                    match (prior, bricks.get_mut(&coord)) {
                        (Some(Brick::Dense(was)), Some(Brick::Dense(voxels))) => {
                            // The very voxels the record holds, or a copy of
                            // them that nothing has changed.
                            if altered.is_none() {
                                continue;
                            }
                            // Into the 128 KB it has, with no new ones, unless
                            // a copy of the body shares them. A share of the
                            // record's every time was tried, and the next edit
                            // then allocates every brick again.
                            voxels.put_back(was);
                        }
                        (Some(was), _) => {
                            bricks.insert(coord, was.clone());
                        }
                        (None, _) => {
                            bricks.remove(&coord);
                        }
                    }
                    let Some((lo, hi)) = altered.span() else {
                        continue;
                    };
                    *field_generation = field_generation.wrapping_add(1);
                    if relief.is_held() {
                        note_touched(field_touched, coord, lo, hi);
                    }
                    dirty.changed(lo, hi);
                }
            }
        }
    }

    /// Put the paint of `coord` together again and mesh it, and mesh the
    /// bricks round it, whose mesh reads its colours at their shared face.
    pub(crate) fn restack_brick(&mut self, coord: BrickCoord) {
        self.dirty.mesh_alone(coord.origin(), coord.max_voxel());
        self.dirty.brick_alone(coord);
    }

    /// Mark a brick and the twenty-six around it as needing a remesh: a
    /// change anywhere in it reaches the bricks round it
    /// ([`Volume::mark_dirty_voxel_range`] of the whole brick).
    fn mark_brick_and_neighbours_dirty(&mut self, coord: BrickCoord) {
        self.mark_dirty_voxel_range(coord.origin(), coord.max_voxel());
    }

    /// Take the greater protection of this body's mask and `other`, through
    /// the recorder: a merge's mask half, [`MaskField::union_max_from`].
    ///
    /// A door of its own beside [`Volume::edit_mask`] because the union is
    /// whole bricks against another field, not a closure over a box, and
    /// does in one comparison what a box walk would do a voxel at a time.
    /// Each brick it changes is recorded on first touch and marked for the
    /// remesh, so undoing a merge puts the target's mask back (issue 424).
    ///
    /// Left where it is when it is stopped.
    pub(crate) fn union_mask_from(
        &mut self,
        other: &MaskField,
        also: impl Iterator<Item = BrickCoord>,
        told: Told<'_>,
    ) {
        let _visiting = tally::during(Part::Visiting(Grid::Mask));
        let mut mask = std::mem::take(&mut self.mask);
        let mut changed = Vec::new();
        mask.union_max_from(other, also, told, |coord, prior| changed.push((coord, prior)));
        self.mask = mask;
        for (coord, prior) in changed {
            self.mask_altered(Altered::of_side(coord, prior.as_ref(), self.mask.brick(coord)));
            if let Some(recorder) = self.mask_recorder.as_mut() {
                recorder.entry(coord).or_insert(prior);
            }
        }
    }

    /// Copy the resolved protection over a box into a region, as `0..=255`
    /// floats.
    ///
    /// A [`FieldRegion`] and not a `u8` twin of it, and that is reuse rather
    /// than laziness: the blur a mask brush applies is exactly
    /// [`FieldRegion::neighbour_average`], which already exists, is already
    /// tested against a ramp and a constant, and is already the kernel Smooth
    /// runs on the field. Four bytes per voxel instead of one buys that, on a
    /// box the smoothing brush already snapshots at the same size.
    ///
    /// The region is grown by one voxel on every side by [`Volume::snapshot`]'s
    /// own rule, so the average is available at every voxel of the core box
    /// without a bounds check at the rim.
    pub fn snapshot_mask(&self, lo: IVec3, hi: IVec3, region: &mut FieldRegion) {
        self.snapshot_mask_of(lo, hi, None, region);
    }

    /// [`Volume::snapshot_mask`] of no more of the box than the inclusive boxes
    /// `parts` and `reads` voxels round each, as [`Volume::snapshot_round`] is
    /// of the field.
    pub(crate) fn snapshot_mask_round(
        &self,
        lo: IVec3,
        hi: IVec3,
        region: &mut FieldRegion,
        reads: i32,
        parts: impl Iterator<Item = (IVec3, IVec3)>,
    ) {
        self.snapshot_mask_of(lo, hi, Some(&Wanted::of(lo, hi, reads, parts)), region);
    }

    fn snapshot_mask_of(
        &self,
        lo: IVec3,
        hi: IVec3,
        wanted: Option<&Wanted>,
        region: &mut FieldRegion,
    ) {
        let mask = &self.mask;
        let read = |byte| f32::from(mask.resolve(byte));
        Self::copy_box(
            lo,
            hi,
            wanted,
            region,
            |coord| mask.slab(coord),
            |slab, from, row| match slab {
                MaskSlab::Dense(data) => {
                    let bytes = &data[from..from + row.len()];
                    row.iter_mut().zip(bytes).for_each(|(value, &byte)| *value = read(byte));
                }
                _ => row.fill(read(slab.byte_at(from))),
            },
        );
    }

    /// Whether paint at `cell` is on THIS body's surface: the cell is in
    /// band and one of the 27 cells around it is solid.
    ///
    /// The rule the mesher reads by, near enough: a vertex sits in a cell the
    /// zero crossing passes through, which has a solid corner within one step.
    /// "In band" alone is not it -- the outer band of a neighbouring body, or
    /// of material a cut removed, is in band with nothing solid anywhere near,
    /// and paint left there is not this body's.
    pub(crate) fn has_material_at(&self, cell: IVec3) -> bool {
        if !PaintField::paintable(self.sample_voxel(cell)) {
            return false;
        }
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if self.sample_voxel(cell + IVec3::new(dx, dy, dz)) < 0.0 {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Mean resolved protection over this body, as a fraction in `0..=1`.
    ///
    /// **What the standing overlay card's percentage is.** Denominated over the
    /// union of the bricks that hold geometry and the bricks that hold
    /// protection, which is the honest denominator for both directions of the
    /// mistake: counting only mask bricks would report a dab on one brick as
    /// 100%, and counting only field bricks would leave protection painted in
    /// empty space -- exactly what stops Draw growing material there -- out of
    /// the number entirely.
    ///
    /// Reads the bricks of the mask written since the last release and no
    /// other: the mask keeps what the rest add up to (`volume/kept.rs`). The
    /// overlay card asks it at every move of a stroke that changes the mask.
    pub fn mask_fill(&self) -> f32 {
        let _scanning = tally::during(Part::Scanning);
        let beside = self.mask.brick_coords().filter(|coord| !self.bricks.contains_key(coord));
        let bricks = self.bricks.len() + beside.count();
        if bricks == 0 {
            return 0.0;
        }
        let sum = self.mask.protection_sum(bricks);
        sum as f32 / (bricks as f32 * BRICK_VOXELS as f32 * PROTECTED as f32)
    }

    /// Seed a sphere, replacing anything already in the volume within its
    /// bounds.
    ///
    /// Bricks fully outside the band are left absent and bricks fully inside
    /// become uniform tiles, so a large sphere allocates only its shell.
    pub fn seed_sphere(&mut self, centre: Vec3, radius: f32) {
        let voxel_size = self.voxel_size;
        let band = NARROW_BAND * voxel_size;
        let v_min = ((centre - radius - band * 2.0) / voxel_size).floor().as_ivec3();
        let v_max = ((centre + radius + band * 2.0) / voxel_size).ceil().as_ivec3();
        let b_min = BrickCoord::containing(v_min).0;
        let b_max = BrickCoord::containing(v_max).0;

        for bz in b_min.z..=b_max.z {
            for by in b_min.y..=b_max.y {
                for bx in b_min.x..=b_max.x {
                    let coord = BrickCoord::new(bx, by, bz);
                    let origin = coord.origin();
                    let box_min = origin.as_vec3() * voxel_size;
                    let box_max = coord.max_voxel().as_vec3() * voxel_size;

                    // Distance from the sphere centre to the nearest and
                    // farthest points of the brick decides whether the brick
                    // needs voxels at all.
                    let nearest = centre.clamp(box_min, box_max).distance(centre);
                    let farthest = (centre - box_min).abs().max((centre - box_max).abs()).length();

                    self.field_written(coord);
                    if nearest - radius >= band {
                        self.bricks.remove(&coord);
                        self.dirty.brick_alone(coord);
                        continue;
                    }
                    if farthest - radius <= -band {
                        self.bricks.insert(coord, Brick::Uniform(INSIDE));
                        self.dirty.brick_alone(coord);
                        continue;
                    }

                    let mut brick = Brick::dense_filled(OUTSIDE);
                    let data = brick.make_dense();
                    for z in 0..BRICK_DIM {
                        for y in 0..BRICK_DIM {
                            for x in 0..BRICK_DIM {
                                let position = (origin + IVec3::new(x as i32, y as i32, z as i32))
                                    .as_vec3()
                                    * voxel_size;
                                let distance = position.distance(centre) - radius;
                                data[brick_index(x, y, z)] =
                                    (distance / voxel_size).clamp(INSIDE, OUTSIDE);
                            }
                        }
                    }
                    self.bricks.insert(coord, brick);
                    self.dirty.brick_alone(coord);
                }
            }
        }
    }

    // ------------------------------------------------------------------- stats

    pub fn stats(&self) -> VolumeStats {
        let mut stats = VolumeStats::default();
        let mut voxel_bytes = 0;
        for brick in self.bricks.values() {
            match brick {
                Brick::Uniform(_) => stats.uniform_bricks += 1,
                Brick::Dense(_) => stats.dense_bricks += 1,
            }
            voxel_bytes += brick.heap_bytes();
        }
        // Hash map overhead: one key plus one enum slot per entry, and the map
        // keeps roughly 8/7 of that in capacity.
        let entry = size_of::<BrickCoord>() + size_of::<Brick>();
        stats.resident_bytes = voxel_bytes + self.bricks.capacity() * entry;
        // And the mask, on the same basis. It is part of `resident_bytes`
        // because that is the number the 6 GiB ceiling is checked against, and
        // a generated mask writes a value at every surface voxel -- leaving it
        // out under-reports by up to 25% at the moment the document is largest.
        self.mask.add_to_stats(&mut stats);
        // And the paint, on the same basis and for the same reason. Missing
        // it is how the growth guard, the debug overlay and every bug report
        // come to under-report a painted document.
        self.paint.add_to_stats(&mut stats);
        self.layers.add_to_stats(&mut stats);
        self.drift.add_to_stats(&mut stats);
        stats
    }

    /// The most bricks this body's stack of layers can be put together
    /// into, colour and finish, each a full array: none for one plain layer.
    /// What the project's writer charges for them, as the reader does.
    pub(crate) fn most_composed(&self) -> u64 {
        self.layers.most_composed(&self.paint)
    }

    #[inline]
    pub fn brick_count(&self) -> usize {
        self.bricks.len()
    }

    /// How big the CONTENT is, wherever in the world it sits: half the diagonal
    /// of [`Volume::world_bounds`].
    ///
    /// Derived from the brick extents rather than from the surface, so it costs
    /// a walk of the map's keys instead of a mesh: it is used to size interface
    /// affordances -- how far a mirror plane should reach, what a brush radius
    /// means as a fraction of the model, how far back to put the camera -- and
    /// those need "about how big" rather than a tight bound.
    ///
    /// **This replaced `bounding_radius`, which measured from the world
    /// origin** as `furthest.max(low.abs().max(high.abs()).length())`. That was
    /// indistinguishable from this one while there was a single body seeded at
    /// the origin, and wrong the moment a body sits anywhere else: a 5 mm cube
    /// 100 mm out reported over 100 mm, so the camera framed empty space and a
    /// Dynamic brush came out twenty times too big. It was deleted rather than
    /// kept beside this, because the two differ only in a case that did not
    /// exist yet and the wrong one was the one with the obvious name.
    ///
    /// **`surface_bounds` was refused for this**, though it would be tighter.
    /// It reads the outermost bricks, which is about a millisecond on a large
    /// ball and not for each frame, and saves nothing on a plate a brick or two
    /// thick, where every brick is outermost: some 20 ms at 3,872 dense bricks
    /// (measured in the review of pull request 731). And this figure is refreshed on every
    /// remesh, which is to say on every pointer event of every stroke.
    ///
    /// `None` when the volume is empty, which is the caller's cue to fall back
    /// rather than divide by zero.
    pub fn content_radius(&self) -> Option<f32> {
        let (low, high) = self.world_bounds()?;
        Some((high - low).length() * 0.5)
    }

    /// Iterate the coordinates of every stored brick. Used by tests and by the
    /// initial full mesh after seeding.
    pub fn brick_coords(&self) -> impl Iterator<Item = BrickCoord> + '_ {
        self.bricks.keys().copied()
    }

    /// The brick at a coordinate, if it is stored.
    #[inline]
    pub(crate) fn brick(&self, coord: BrickCoord) -> Option<&Brick> {
        self.bricks.get(&coord)
    }

    /// The single value every voxel of a brick holds, or `None` when it carries
    /// detail.
    ///
    /// An absent brick counts as [`OUTSIDE`], which is what it reads as. One
    /// map lookup, and it is the whole basis of the skipping: an edit that
    /// cannot change a constant only has to be told which bricks are one.
    #[inline]
    pub(crate) fn brick_fill(&self, coord: BrickCoord) -> Option<f32> {
        match self.bricks.get(&coord) {
            None => Some(OUTSIDE),
            Some(Brick::Uniform(value)) => Some(*value),
            Some(Brick::Dense(_)) => None,
        }
    }

    /// Room for `count` more bricks, taken at once: a map grown as they come
    /// is held twice over at its last doubling.
    pub(crate) fn expect_bricks(&mut self, count: usize) {
        self.bricks.reserve(count);
    }

    /// Put a brick in directly. Used when building a volume from another one.
    pub(crate) fn insert_brick(&mut self, coord: BrickCoord, brick: Brick) {
        self.field_written(coord);
        self.bricks.insert(coord, brick);
    }

    /// Take a brick out, handing over its storage.
    ///
    /// For an operation that rewrites a brick in place: cloning it out and
    /// inserting the copy back costs a second 128 KB copy on top of the one
    /// `record_for_undo` already makes, and the original is about to be
    /// discarded anyway.
    pub(crate) fn take_brick(&mut self, coord: BrickCoord) -> Option<Brick> {
        self.field_written(coord);
        self.bricks.remove(&coord)
    }

    /// Drop a brick, handing its storage straight to the recorder.
    ///
    /// **The pair it replaces copies 128 KB it did not have to.**
    /// `record_for_undo` clones the brick out of the map so undo has the prior,
    /// and a bare remove then throws the original away -- so the clone existed
    /// only because the two steps could not see each other. Where a brick is
    /// being dropped rather than rewritten, the original IS the prior, and it
    /// can be moved into the recorder instead.
    ///
    /// A cut is where this pays: it drops whole bricks by the hundred. On the
    /// budget harness a plane through the middle of the fixture removes 151
    /// bricks outright, and every dense one of those was a 128 KB memcpy that
    /// bought nothing.
    ///
    /// The first-touch rule is preserved exactly: a brick already in the
    /// recorder keeps the contents recorded the first time, and this one is
    /// discarded, which is what makes a stroke that passes over a brick twice
    /// still restore the state before the stroke rather than before the second
    /// pass. [`Volume::take_brick`] is the equivalent for rewriting in place,
    /// where a copy really is needed because the brick is going back.
    ///
    /// **There is deliberately no bare remover beside this.** There was, and
    /// its only caller was the cut, which paired it with `record_for_undo` --
    /// so every dropped brick was cloned and then discarded. A bare remover is
    /// exactly the shape a future caller reaches for, and it would pay the same
    /// cost again, so it is gone rather than kept for symmetry. A caller with
    /// no recorder open loses nothing by using this one.
    ///
    /// Whether a voxel changed: see [`Volume::put_brick_recording`].
    pub(crate) fn remove_brick_recording(&mut self, coord: BrickCoord) -> bool {
        self.put_brick_recording(coord, None)
    }

    /// Put `brick` where a brick was, or nothing, handing what was there
    /// straight to the recorder: [`Volume::remove_brick_recording`] for a
    /// brick that was rewritten in a copy of its own, away from the volume.
    ///
    /// What it changes is marked for the remesh here, and by no caller
    /// ([`Altered`]). Whether it changed a voxel: where it does not, nothing
    /// is recorded or marked, and what was there stays, but that one value
    /// held a voxel at a time gives way to a tile.
    pub(crate) fn put_brick_recording(&mut self, coord: BrickCoord, brick: Option<Brick>) -> bool {
        let altered = Altered::of_field(coord, self.brick(coord), brick.as_ref());
        self.put_altered_recording(coord, brick, altered)
    }

    /// [`Volume::put_brick_recording`] where what `brick` changes is known
    /// already: worked out off the thread that has the volume, or all of it.
    pub(crate) fn put_altered_recording(
        &mut self,
        coord: BrickCoord,
        brick: Option<Brick>,
        altered: Altered,
    ) -> bool {
        debug_assert!(
            Altered::of_field(coord, self.brick(coord), brick.as_ref())
                .span()
                .is_none_or(|(lo, hi)| altered.holds(lo, hi)),
            "a voxel is changed that would not be marked"
        );
        if altered.is_none() {
            match (self.brick(coord), brick) {
                (Some(Brick::Dense(_)), Some(tile @ Brick::Uniform(_))) => {
                    self.insert_brick(coord, tile);
                }
                (Some(_), None) => drop(self.take_brick(coord)),
                _ => {}
            }
            return false;
        }
        self.field_altered(coord, altered);
        let prior = match brick {
            Some(brick) => self.bricks.insert(coord, brick),
            None => self.bricks.remove(&coord),
        };
        if let Some(recorder) = self.recorder.as_mut() {
            recorder.entry(coord).or_insert(prior);
        }
        true
    }

    /// World space bounds of the SURFACE, or `None` when there is none.
    ///
    /// [`Volume::world_bounds`] answers from brick extents, which round out to
    /// whole 32 voxel bricks and so over-report by up to 8 mm a side at a
    /// 0.25 mm voxel. That is fine for framing a camera and useless for telling
    /// someone how big their print will be, which is what this is for.
    ///
    /// Reads the outermost dense bricks on each side, and goes over the list of
    /// the rest, so it can be asked at the end of a stroke; not each frame.
    pub fn surface_bounds(&self) -> Option<(Vec3, Vec3)> {
        // A uniform tile is entirely interior or entirely empty, so it holds
        // no surface and contributes no bound of its own.
        self.bounds_where(false, |value| value.abs() < NARROW_BAND)
    }

    /// World space bounds of everything that is not the empty outside: the
    /// surface's, and any solid there is with no band round it. Read as
    /// [`Volume::surface_bounds`] is.
    pub(crate) fn material_bounds(&self) -> Option<(Vec3, Vec3)> {
        self.bounds_where(true, |value| value < OUTSIDE)
    }

    /// World space bounds of the voxels `holds` is true of, those of the
    /// bricks of one value among them where `uniform` says so.
    ///
    /// From the outside in: on each side of each axis a layer of bricks at a
    /// time, up to the first layer that holds such a voxel, since none farther
    /// in can be beyond it. A brick is read at most once, and one that lies in
    /// the box found so far is not read.
    fn bounds_where(
        &self,
        uniform: bool,
        holds: impl Fn(f32) -> bool + Copy + Sync,
    ) -> Option<(Vec3, Vec3)> {
        let mut bricks: Vec<(BrickCoord, &Brick, bool)> = (self.bricks.iter())
            .filter(|(_, brick)| match brick {
                Brick::Dense(_) => true,
                Brick::Uniform(value) => uniform && holds(*value),
            })
            .map(|(coord, brick)| (*coord, brick, false))
            .collect();
        const ACROSS_FROM: usize = 24;
        let last = IVec3::splat(BRICK_DIM as i32 - 1);
        let mut found: Option<(IVec3, IVec3)> = None;
        for (axis, from_low) in (0..3).flat_map(|axis| [(axis, true), (axis, false)]) {
            let depth = |coord: BrickCoord| if from_low { coord.0[axis] } else { -coord.0[axis] };
            bricks.sort_unstable_by_key(|(coord, ..)| depth(*coord));
            for layer in bricks.chunk_by_mut(|a, b| depth(a.0) == depth(b.0)) {
                let origin = layer[0].0.origin()[axis];
                // The box reaches this layer already, or past it.
                let reached = found.is_some_and(|(lo, hi)| match from_low {
                    true => lo[axis] <= origin,
                    false => hi[axis] >= origin + last[axis],
                });
                if reached {
                    break;
                }
                let to_read: Vec<(BrickCoord, &Brick)> = (layer.iter_mut())
                    .filter(|(coord, _, read)| {
                        let origin = coord.origin();
                        !*read
                            && !found.is_some_and(|(lo, hi)| {
                                lo.cmple(origin).all() && hi.cmpge(origin + last).all()
                            })
                    })
                    .map(|(coord, brick, read)| {
                        *read = true;
                        (*coord, *brick)
                    })
                    .collect();
                let reads = |(coord, brick): &(BrickCoord, &Brick)| {
                    let (lo, hi) = match brick {
                        Brick::Dense(data) => bounds_in(data, holds)?,
                        Brick::Uniform(_) => (IVec3::ZERO, last),
                    };
                    Some((coord.origin() + lo, coord.origin() + hi))
                };
                let wider = |a: (IVec3, IVec3), b: (IVec3, IVec3)| (a.0.min(b.0), a.1.max(b.1));
                // A few are read sooner than the other cores wake.
                let widened = if to_read.len() < ACROSS_FROM {
                    to_read.iter().filter_map(reads).reduce(wider)
                } else {
                    to_read.par_iter().filter_map(reads).reduce_with(wider)
                };
                found = match (found, widened) {
                    (Some(a), Some(b)) => Some(wider(a, b)),
                    (a, b) => a.or(b),
                };
                // One of this layer's voxels is as far out as any can be.
                let ends_here = found.is_some_and(|(lo, hi)| match from_low {
                    true => lo[axis] <= origin + last[axis],
                    false => hi[axis] >= origin,
                });
                if ends_here {
                    break;
                }
            }
        }
        found.map(|(lo, hi)| (self.voxel_position(lo), self.voxel_position(hi)))
    }

    /// World space bounds of every stored brick, or `None` when empty.
    ///
    /// Brick extents rather than the surface itself, so this is a little loose,
    /// which is what a caller wanting to cover the content needs.
    pub fn world_bounds(&self) -> Option<(Vec3, Vec3)> {
        let mut minimum = IVec3::splat(i32::MAX);
        let mut maximum = IVec3::splat(i32::MIN);
        for coord in self.bricks.keys() {
            minimum = minimum.min(coord.origin());
            maximum = maximum.max(coord.max_voxel());
        }
        if minimum.x > maximum.x {
            return None;
        }
        Some((minimum.as_vec3() * self.voxel_size, maximum.as_vec3() * self.voxel_size))
    }
}

/// The lowest and the highest voxel of a brick that `holds` is true of, on
/// each axis, or `None` where there is none.
///
/// A line at a time, with no branch and no index worked out for a voxel, so
/// that the compiler does several voxels at once. Voxel by voxel it was
/// 13 ms of the 86 the application's start took on one processor
/// (issue 631).
fn bounds_in(data: &[f32; BRICK_VOXELS], holds: impl Fn(f32) -> bool) -> Option<(IVec3, IVec3)> {
    let mut lo = IVec3::MAX;
    let mut hi = IVec3::MIN;
    // For each x, whether any line had a voxel of the band there.
    let mut across = [0u32; BRICK_DIM];
    let (lines, _) = data.as_chunks::<BRICK_DIM>();
    for (index, line) in lines.iter().enumerate() {
        let mut any = 0;
        for (value, across) in line.iter().zip(&mut across) {
            let held = u32::from(holds(*value));
            *across |= held;
            any |= held;
        }
        if any != 0 {
            let (y, z) = ((index % BRICK_DIM) as i32, (index / BRICK_DIM) as i32);
            (lo.y, hi.y) = (lo.y.min(y), hi.y.max(y));
            (lo.z, hi.z) = (lo.z.min(z), hi.z.max(z));
        }
    }
    lo.x = across.iter().position(|any| *any != 0)? as i32;
    hi.x = across.iter().rposition(|any| *any != 0)? as i32;
    Some((lo, hi))
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mask::PROTECTED;

    /// A shape alone is the field to the bit, and nothing of the mask or
    /// the paint: what a body kept as an insert brush's model is.
    #[test]
    fn a_shape_alone_is_the_field_and_not_its_mask_or_paint() {
        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::ZERO, 12.0);
        let cell = IVec3::new(0, 0, 24);
        volume.mask_mut_unrecorded().write(cell, PROTECTED);
        volume.paint_mut().write(cell, [1, 2, 3, 255]);
        let shape = volume.shape_only();
        assert_eq!(shape.voxel_size(), volume.voxel_size());
        assert_eq!(shape.brick_count(), volume.brick_count());
        for z in -30..=30 {
            for x in -30..=30 {
                let at = IVec3::new(x, z / 2, z);
                assert_eq!(shape.sample_voxel(at).to_bits(), volume.sample_voxel(at).to_bits());
            }
        }
        assert_eq!((volume.mask().at(cell), volume.paint().at(cell)), (PROTECTED, [1, 2, 3, 255]));
        assert_eq!((shape.mask().at(cell), shape.paint().at(cell)), (0, crate::paint::field::BARE));
        assert!(shape.paint().is_empty());
    }

    #[test]
    fn absent_bricks_read_as_outside() {
        let volume = Volume::new(0.1);
        assert_eq!(volume.sample_voxel(IVec3::new(1000, -2000, 3)), OUTSIDE);
    }

    #[test]
    fn seeding_a_sphere_allocates_only_the_shell() {
        let mut volume = Volume::new(1.0);
        // Radius 60 voxels: the interior spans several whole bricks, which
        // must become uniform tiles rather than dense allocations.
        volume.seed_sphere(Vec3::ZERO, 60.0);
        let stats = volume.stats();
        assert!(stats.uniform_bricks > 0, "interior should collapse to tiles");
        assert!(stats.dense_bricks > 0, "shell should be dense");
        // A dense-everything implementation would allocate the full 5 cubed
        // brick bounding box or more.
        assert!(
            stats.dense_bricks < 100,
            "shell should not need {} dense bricks",
            stats.dense_bricks
        );
    }

    #[test]
    fn interior_of_a_seeded_sphere_reads_as_inside() {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::ZERO, 60.0);
        assert_eq!(volume.sample_voxel(IVec3::ZERO), INSIDE);
        assert!(volume.sample_world(Vec3::new(0.0, 0.0, 0.0)) < 0.0);
        assert!(volume.sample_world(Vec3::new(200.0, 0.0, 0.0)) > 0.0);
    }

    #[test]
    fn gather_apron_writes_every_sample() {
        // Fill the neighbourhood with distinguishable values, then check the
        // apron reproduces the world field exactly at every one of its 34 cubed
        // samples. A gather that missed a region would leave a stale value.
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::splat(16.0), 20.0);

        let mut apron = ApronBuffer::new();
        let coord = BrickCoord::new(0, 0, 0);
        volume.gather_apron(coord, &mut apron);

        let origin = coord.origin();
        for z in 0..crate::brick::APRON_DIM {
            for y in 0..crate::brick::APRON_DIM {
                for x in 0..crate::brick::APRON_DIM {
                    let world = origin - IVec3::ONE + IVec3::new(x as i32, y as i32, z as i32);
                    assert_eq!(
                        apron.get(x, y, z),
                        volume.sample_voxel(world),
                        "apron mismatch at local ({x}, {y}, {z})"
                    );
                }
            }
        }
        assert_eq!(apron.coord(), Some(coord));
    }

    /// Run one edit down the serial path and the same edit down the parallel
    /// one, with no bricks skipped, and hand back both volumes.
    ///
    /// `mask` is threaded through because the two paths resolve it in different
    /// places -- the serial one on this thread while it holds the brick, the
    /// parallel one inside the rayon closure -- so a mask that arrived at the
    /// wrong brick would show up here and nowhere else.
    fn both_paths(
        build: impl Fn() -> Volume,
        lo: IVec3,
        hi: IVec3,
        mask: Option<&MaskField>,
        edit: impl Fn(IVec3, Vec3, f32, f32) -> f32 + Sync,
    ) -> (Volume, Volume) {
        let mut one_core = build();
        let mut planned = Plan::default();
        one_core.plan_visits(lo, hi, 0, mask, |_: &BrickPreview| BrickVerdict::Whole, &mut planned);
        let visits = std::mem::take(&mut planned.visits);
        let voxel_size = one_core.voxel_size;
        let pass = Pass { edit: &edit, voxel_size, mask, skips: Skips::None, ball: None };
        one_core.edit_planned_on_one_core(&visits, &pass);

        let mut many_cores = build();
        many_cores.plan_visits(
            lo,
            hi,
            0,
            mask,
            |_: &BrickPreview| BrickVerdict::Whole,
            &mut planned,
        );
        let visits = std::mem::take(&mut planned.visits);
        many_cores.edit_planned_across_cores(&visits, &mut Vec::new(), &pass);

        (one_core, many_cores)
    }

    #[test]
    fn the_two_edit_paths_agree_exactly() {
        // There are two implementations of the same edit, chosen by how much
        // work the plan holds, because the one that parallelises has to lift
        // bricks out of the map and doing that for small stamps costs more than
        // it saves. Two implementations of one thing need pinning together.
        let build = || {
            let mut volume = Volume::new(1.0);
            volume.seed_sphere(Vec3::new(6.0, -3.0, 2.0), 30.0);
            volume.take_dirty(&mut Vec::new());
            volume
        };

        // A box spanning several bricks, including a brick it clips but whose
        // voxels the edit leaves alone, so the rollback path is exercised too.
        let lo = IVec3::new(-40, -20, -10);
        let hi = IVec3::new(20, 30, 40);
        let edit = |voxel: IVec3, _position: Vec3, value: f32| {
            if voxel.x > 10 { value } else { value - 0.25 }
        };

        let (one_core, many_cores) =
            both_paths(build, lo, hi, None, move |voxel, position, value, _free| {
                edit(voxel, position, value)
            });

        assert_eq!(
            one_core.stats(),
            many_cores.stats(),
            "the two paths left different amounts of storage allocated"
        );
        for z in lo.z - 2..=hi.z + 2 {
            for y in lo.y - 2..=hi.y + 2 {
                for x in lo.x - 2..=hi.x + 2 {
                    let voxel = IVec3::new(x, y, z);
                    assert_eq!(
                        one_core.sample_voxel(voxel),
                        many_cores.sample_voxel(voxel),
                        "the two edit paths disagree at {voxel:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn both_edit_paths_record_the_same_undo_entry() {
        let build = || {
            let mut volume = Volume::new(1.0);
            volume.seed_sphere(Vec3::ZERO, 30.0);
            volume.take_dirty(&mut Vec::new());
            volume.begin_stroke();
            volume
        };
        let lo = IVec3::new(-40, -20, -10);
        let hi = IVec3::new(20, 30, 40);
        let edit = |voxel: IVec3, _: Vec3, value: f32| {
            if voxel.x > 10 { value } else { value - 0.25 }
        };

        let (mut one_core, mut many_cores) =
            both_paths(build, lo, hi, None, move |voxel, position, value, _free| {
                edit(voxel, position, value)
            });

        let from_one = one_core.end_stroke().expect("the edit changed something");
        let from_many = many_cores.end_stroke().expect("the edit changed something");
        assert_eq!(from_one.len(), from_many.len(), "different numbers of bricks snapshotted");
        assert_eq!(from_one.bytes(), from_many.bytes());
    }

    /// Also of a brick further off than the 26 beside it, under a reach that
    /// gets past them (issue 874).
    #[test]
    fn a_narrowed_brick_covers_exactly_what_the_neighbour_that_differs_can_reach() {
        // One differing neighbour at a time, all 342 up to three bricks off. The realistic
        // case below cannot pin this down: around a real surface several
        // neighbours differ at once, and the bounding box of their slabs hides
        // a slab that is a voxel short on one face, or a corner neighbour that
        // never gets looked at.
        let middle = BrickCoord::new(4, 4, 4);
        let mut volume = Volume::new(1.0);
        // The brick and all within four of it hold one value, so the only
        // thing that can reach into it is the one made dense below.
        for at in 0..9 * 9 * 9 {
            let coord = BrickCoord::new(at % 9, at / 9 % 9, at / 81);
            volume.insert_brick(coord, Brick::Uniform(INSIDE));
        }
        for dz in -3..=3 {
            for dy in -3..=3 {
                for dx in -3..=3 {
                    let offset = IVec3::new(dx, dy, dz);
                    if offset == IVec3::ZERO {
                        continue;
                    }
                    let other = BrickCoord(middle.0 + offset);
                    volume.insert_brick(other, Brick::dense_filled(OUTSIDE));
                    for reach in [1, 2, 7, 32, 33, 45, 64, 65, 70] {
                        let mut planned = Plan::default();
                        volume.plan_visits(
                            middle.origin(),
                            middle.max_voxel(),
                            reach,
                            None,
                            |preview: &BrickPreview| {
                                assert_eq!(preview.uniform, Some(INSIDE), "wrong brick offered");
                                BrickVerdict::OnlyNearDifferentNeighbours
                            },
                            &mut planned,
                        );

                        // The neighbour, grown by the reach, over the brick.
                        let want_lo = middle.origin().max(other.origin() - reach);
                        let want_hi = middle.max_voxel().min(other.max_voxel() + reach);
                        if want_lo.cmpgt(want_hi).any() {
                            assert!(
                                planned.visits.is_empty(),
                                "a neighbour at {offset:?} is out of a reach of {reach}"
                            );
                            continue;
                        }

                        assert_eq!(planned.visits.len(), 1, "offset {offset:?} reach {reach}");
                        let visit = planned.visits[0];
                        assert_eq!(
                            (visit.lo, visit.hi),
                            (want_lo, want_hi),
                            "a neighbour at {offset:?} reaching {reach} voxels should narrow the \
                             brick to {want_lo:?}..{want_hi:?}"
                        );
                    }
                    volume.insert_brick(other, Brick::Uniform(INSIDE));
                }
            }
        }
    }

    #[test]
    fn narrowing_a_uniform_brick_leaves_out_only_what_nothing_can_reach() {
        // The invariant the whole optimisation rests on. When a brush says it
        // leaves a constant alone, the planner narrows the brick to whatever
        // sits within `reach` of a neighbour holding something else -- and
        // everything it leaves out has to be genuinely unreachable, or a stamp
        // quietly stops working part way into a brick.
        //
        // Checked against the field itself rather than against the planner's
        // own reasoning: find where the brick's neighbourhood stops holding the
        // value, grow that by the reach, and the visit has to cover it.
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::splat(64.0), 46.0);

        for reach in [1, 2, 5] {
            let mut planned = Plan::default();
            let lo = IVec3::splat(-8);
            let hi = IVec3::splat(136);
            let uniforms = std::cell::RefCell::new(Vec::new());
            volume.plan_visits(
                lo,
                hi,
                reach,
                None,
                |preview: &BrickPreview| match preview.uniform {
                    Some(value) => {
                        uniforms.borrow_mut().push((preview.coord, value));
                        BrickVerdict::OnlyNearDifferentNeighbours
                    }
                    None => BrickVerdict::Skip,
                },
                &mut planned,
            );

            let uniforms = uniforms.into_inner();
            assert!(!uniforms.is_empty(), "the test needs uniform bricks to be worth running");
            let mut narrowed = 0;
            let mut dropped = 0;

            for (coord, value) in uniforms {
                let visit =
                    planned.visits.iter().find(|visit| visit.coord == coord).map(|v| (v.lo, v.hi));

                // Where the neighbourhood stops holding `value`, as a box.
                let from = coord.origin() - IVec3::splat(reach);
                let to = coord.max_voxel() + IVec3::splat(reach);
                let mut different_lo = IVec3::splat(i32::MAX);
                let mut different_hi = IVec3::splat(i32::MIN);
                for z in from.z..=to.z {
                    for y in from.y..=to.y {
                        for x in from.x..=to.x {
                            let voxel = IVec3::new(x, y, z);
                            if volume.sample_voxel(voxel) != value {
                                different_lo = different_lo.min(voxel);
                                different_hi = different_hi.max(voxel);
                            }
                        }
                    }
                }

                // Anything within `reach` of a differing voxel could change, so
                // the visit has to cover all of it. Covering more than that is
                // allowed and does happen: the planner asks whether a whole
                // neighbouring brick differs, not whether the voxels close
                // enough to matter do, so it can keep a slab that nothing
                // actually reaches into.
                let must_lo = (different_lo - IVec3::splat(reach)).max(coord.origin());
                let must_hi = (different_hi + IVec3::splat(reach)).min(coord.max_voxel());
                let must_change = must_lo.cmple(must_hi).all();

                let Some((visit_lo, visit_hi)) = visit else {
                    assert!(
                        !must_change,
                        "brick {coord:?} was dropped whole at reach {reach}, but \
                         {must_lo:?}..{must_hi:?} of it is within reach of something else"
                    );
                    dropped += 1;
                    continue;
                };
                if must_change {
                    assert!(
                        visit_lo.cmple(must_lo).all() && visit_hi.cmpge(must_hi).all(),
                        "brick {coord:?} at reach {reach} was narrowed to \
                         {visit_lo:?}..{visit_hi:?}, which leaves out {must_lo:?}..{must_hi:?}"
                    );
                }
                if (visit_lo, visit_hi) != (coord.origin(), coord.max_voxel()) {
                    narrowed += 1;
                }
            }

            assert!(dropped > 0, "no uniform brick was dropped whole at reach {reach}");
            assert!(narrowed > 0, "no uniform brick was narrowed to a slab at reach {reach}");
        }
    }

    #[test]
    fn the_plan_counters_account_for_every_brick_of_the_box() {
        // The counters are what the skipping is judged by, so they have to be
        // arithmetic rather than an impression. Every brick of the box lands
        // in exactly one of the three tallies, and the voxels actually visited
        // are a subset of the ones the box covers.
        //
        // The narrowed count is the one worth pinning: a brick narrowed to a
        // slab still counts as one visited brick, so a brick ratio reads a
        // saving of ninety odd percent inside that brick as no saving at all.
        // That is what sent a previous session looking in the wrong place.
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::splat(64.0), 46.0);

        let mut planned = Plan::default();
        volume.plan_visits(
            IVec3::splat(-8),
            IVec3::splat(136),
            2,
            None,
            |preview: &BrickPreview| match preview.uniform {
                Some(_) => BrickVerdict::OnlyNearDifferentNeighbours,
                None => BrickVerdict::Whole,
            },
            &mut planned,
        );

        let plan = planned.stats;
        assert_eq!(
            plan.bricks_skipped + plan.bricks_whole + plan.bricks_narrowed,
            plan.bricks_in_box,
            "the three verdicts do not add up to the box: {plan:?}"
        );
        assert!(plan.bricks_narrowed > 0 && plan.bricks_skipped > 0, "nothing to count: {plan:?}");
        assert!(planned.voxels < plan.voxels_in_box, "nothing was left out: {plan:?}");

        let visited: i64 = planned
            .visits
            .iter()
            .map(|visit| (visit.hi - visit.lo + IVec3::ONE).as_i64vec3().element_product())
            .sum();
        assert_eq!(visited, planned.voxels, "the voxel count disagrees with the visits");
    }

    #[test]
    fn meshing_in_parallel_gives_the_same_result_as_one_at_a_time() {
        // Meshing across cores is only safe because bricks are independent and
        // the volume is read only during it. If that ever stopped being true
        // the difference would be intermittent and awful to chase, so pin it.
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::new(10.0, -6.0, 4.0), 40.0);

        let mut coords: Vec<BrickCoord> = Vec::new();
        volume.take_dirty(&mut coords);
        coords.sort();
        assert!(coords.len() > 8, "the test needs enough bricks to be worth parallelising");

        let mut scratch = MeshScratch::new();
        let mut serial = BrickMesh::default();

        let mut parallel = vec![BrickMesh::default(); coords.len()];
        volume.mesh_bricks(&coords, &mut parallel);

        for (coord, from_many) in coords.iter().zip(parallel.iter()) {
            volume.mesh_brick(*coord, &mut scratch, &mut serial);
            assert_eq!(
                serial.vertices, from_many.vertices,
                "brick {coord:?} meshed differently in parallel"
            );
            assert_eq!(serial.indices, from_many.indices, "brick {coord:?} indices differ");
        }
    }

    /// One mask byte per vertex, blended from the eight voxels round it by how
    /// near each is.
    ///
    /// The attribute is what the viewport tints with, so a mesher that read
    /// the wrong voxels would put the tint somewhere other than the protection
    /// it is reporting, and every gesture downstream would still behave
    /// correctly. That two bricks agree at a seam is
    /// `volume/mask_drawn_tests.rs`'s to hold.
    #[test]
    fn every_vertex_carries_the_stored_mask_round_it() {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::ZERO, 20.0);
        // Half the ball, so the meshed bricks straddle the mask's own edge.
        volume.edit_mask(IVec3::splat(-30), IVec3::new(0, 30, 30), |_, _, _| PROTECTED);

        let mut coords: Vec<BrickCoord> = Vec::new();
        volume.take_dirty(&mut coords);
        let mut scratch = MeshScratch::new();
        let mut mesh = BrickMesh::default();

        let mut protected = 0;
        let mut free = 0;
        let mut mixed = 0;
        for coord in &coords {
            volume.mesh_brick(*coord, &mut scratch, &mut mesh);
            assert_eq!(mesh.mask.len(), mesh.vertices.len(), "brick {coord:?} is a byte short");
            for ((vertex, cell), byte) in mesh.vertices.iter().zip(&mesh.cells).zip(&mesh.mask) {
                // The eight voxels of its cell, each by how near it is.
                let near = Vec3::ONE - (Vec3::from_array(vertex.position) - cell.as_vec3());
                let mut blend = 0.0;
                for corner in 0..8 {
                    let corner = IVec3::new(corner & 1, corner >> 1 & 1, corner >> 2 & 1);
                    let weight = (corner.as_vec3() - near).abs().element_product();
                    blend += weight * f32::from(volume.mask().byte_at(*cell + corner));
                }
                assert!(
                    (f32::from(*byte) - blend).abs() < 0.51,
                    "brick {coord:?} drew {byte} at {cell:?} where {blend} is held"
                );
                match *byte {
                    PROTECTED => protected += 1,
                    UNMASKED => free += 1,
                    _ => mixed += 1,
                }
            }
        }
        assert!(protected > 0 && free > 0, "the fixture masked all or none of the surface");
        assert!(mixed > 0, "no vertex was between the two");
    }

    /// The STORED byte and never the resolved one, which is what makes Invert a
    /// uniform write instead of a remesh of the whole body.
    #[test]
    fn flipping_the_polarity_does_not_change_one_byte_of_the_mesh() {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::ZERO, 20.0);
        volume.edit_mask(IVec3::splat(-30), IVec3::new(0, 30, 30), |_, _, _| PROTECTED);

        let coord = BrickCoord::new(-1, 0, 0);
        let mut scratch = MeshScratch::new();
        let mut before = BrickMesh::default();
        volume.mesh_brick(coord, &mut scratch, &mut before);
        assert!(before.mask.contains(&PROTECTED), "the fixture masked nothing");

        volume.mask_mut_unrecorded().set_inverted(true);
        let mut after = BrickMesh::default();
        volume.mesh_brick(coord, &mut scratch, &mut after);
        assert_eq!(before.mask, after.mask, "the polarity was baked into the attribute");
    }

    /// An unmasked body still carries the attribute, as a run of zeros.
    ///
    /// Not an optimisation left on the floor: the pool writes this into a
    /// vertex buffer that the previous tenant of the slice wrote too, so a body
    /// that supplied nothing would be tinted with whatever was there before.
    #[test]
    fn an_unmasked_body_meshes_one_zero_per_vertex() {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::ZERO, 20.0);
        let mut coords: Vec<BrickCoord> = Vec::new();
        volume.take_dirty(&mut coords);

        let mut scratch = MeshScratch::new();
        let mut mesh = BrickMesh::default();
        let mut vertices = 0;
        for coord in &coords {
            volume.mesh_brick(*coord, &mut scratch, &mut mesh);
            assert_eq!(mesh.mask.len(), mesh.vertices.len());
            assert!(mesh.mask.iter().all(|byte| *byte == UNMASKED));
            vertices += mesh.vertices.len();
        }
        assert!(vertices > 0, "the fixture meshed nothing");
    }

    #[test]
    fn meshing_reuses_the_buffers_it_is_given() {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::ZERO, 20.0);
        let mut coords: Vec<BrickCoord> = Vec::new();
        volume.take_dirty(&mut coords);

        let mut meshes = vec![BrickMesh::default(); coords.len()];
        volume.mesh_bricks(&coords, &mut meshes);
        let capacities: Vec<usize> = meshes.iter().map(|mesh| mesh.vertices.capacity()).collect();

        volume.mesh_bricks(&coords, &mut meshes);
        for (mesh, capacity) in meshes.iter().zip(capacities) {
            assert_eq!(mesh.vertices.capacity(), capacity, "a buffer was reallocated");
        }
    }

    #[test]
    fn a_snapshot_reproduces_the_field_exactly() {
        // The snapshot copies brick by brick for speed rather than sampling
        // each voxel, so it can silently disagree with the volume at a brick
        // boundary. Every brush reads through it, so that would be wrong
        // everywhere at once.
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::new(20.0, -12.0, 33.0), 26.0);

        let mut region = FieldRegion::new();
        // Reused, and `FieldRegion::resize` deliberately does not clear: a
        // snapshot claims to write every element of the box, and the way that
        // claim breaks is a stale value left over from the last stamp. So take
        // one snapshot elsewhere first, and let this one land on top of it.
        volume.snapshot(IVec3::splat(-200), IVec3::splat(-140), &mut region);
        // Deliberately straddling several bricks, including negative ones.
        let lo = IVec3::new(-40, -20, 25);
        let hi = IVec3::new(6, 14, 70);
        volume.snapshot(lo, hi, &mut region);

        for z in lo.z - 1..=hi.z + 1 {
            for y in lo.y - 1..=hi.y + 1 {
                for x in lo.x - 1..=hi.x + 1 {
                    let voxel = IVec3::new(x, y, z);
                    assert_eq!(
                        region.get(voxel),
                        volume.sample_voxel(voxel),
                        "snapshot disagrees at {voxel:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn editing_marks_neighbours_dirty_only_when_the_edit_reaches_them() {
        let mut volume = Volume::new(1.0);

        // Well inside brick (0,0,0): only that brick becomes dirty.
        volume.edit_box(Vec3::splat(10.0), Vec3::splat(12.0), |_, d| d - 1.0);
        let mut dirty: Vec<_> = Vec::new();
        volume.take_dirty(&mut dirty);
        assert_eq!(dirty, vec![BrickCoord::new(0, 0, 0)]);

        // Touching the far face of brick (0,0,0) must also dirty the neighbour
        // whose apron reads those voxels.
        volume.edit_box(Vec3::new(10.0, 10.0, 31.0), Vec3::new(12.0, 12.0, 31.0), |_, d| d - 1.0);
        volume.take_dirty(&mut dirty);
        dirty.sort();
        assert!(dirty.contains(&BrickCoord::new(0, 0, 0)));
        assert!(dirty.contains(&BrickCoord::new(0, 0, 1)), "apron neighbour must remesh");
    }

    #[test]
    fn edits_that_change_nothing_do_not_leave_allocations_behind() {
        let mut volume = Volume::new(1.0);
        // An edit that returns the value unchanged over empty space.
        volume.edit_box(Vec3::splat(1.0), Vec3::splat(40.0), |_, d| d);
        assert_eq!(volume.stats().dense_bricks, 0);
        assert_eq!(volume.brick_count(), 0);
    }

    /// The failure this replaced `bounding_radius` to avoid: the same shape,
    /// moved away from the origin, used to report its DISTANCE instead of its
    /// size, and everything sized off it -- the camera, the mirror plane, the
    /// Dynamic brush -- came out proportionally wrong.
    ///
    /// The tolerance is one brick diagonal because the bound rounds out to
    /// whole 32-voxel bricks, so where the sphere happens to fall against the
    /// lattice can add a brick to a side. It is nowhere near the 100 mm the old
    /// measure would have reported, which is what the second assertion pins.
    #[test]
    fn the_content_radius_measures_the_content_and_not_its_distance_from_the_origin() {
        let mut here = Volume::new(0.5);
        here.seed_sphere(Vec3::ZERO, 5.0);
        let mut far = Volume::new(0.5);
        far.seed_sphere(Vec3::new(100.0, 0.0, 0.0), 5.0);

        let centred = here.content_radius().expect("a seeded sphere has content");
        let displaced = far.content_radius().expect("a seeded sphere has content");
        let brick_diagonal = BRICK_DIM as f32 * 0.5 * 3.0f32.sqrt();
        assert!(
            (centred - displaced).abs() <= brick_diagonal,
            "the same 5 mm ball measured {centred} at the origin and {displaced} at 100 mm"
        );
        assert!(displaced < 50.0, "a 5 mm ball 100 mm out reported a radius of {displaced}");

        let (low, _) = far.world_bounds().expect("a seeded sphere has bounds");
        assert!(low.x > 50.0, "the fixture is not actually off origin");
    }

    #[test]
    fn an_empty_volume_has_no_content_radius() {
        assert_eq!(Volume::new(0.25).content_radius(), None);
    }

    /// **The whole promise of duplicate**: the copy is the same field, and
    /// writing to one does not touch the other.
    ///
    /// Bit-identical rather than approximately equal, and per BRICK rather than
    /// by sampling a handful of points. Sampling would pass on a copy that had
    /// been rebuilt by trilinear resampling, which is exactly the implementation
    /// this one is written to avoid -- and a resample loses a little of the
    /// surface every time it runs, so a duplicate that quietly went through one
    /// would degrade a model a user duplicated a few times with nothing on
    /// screen saying so. Uniform tiles are compared as tiles for the same
    /// reason: a copy that promoted an interior tile to a dense brick would
    /// hold the same values and cost 128 KB apiece.
    #[test]
    fn a_copy_holds_the_same_field_brick_for_brick() {
        // The same fixture as `seeding_a_sphere_allocates_only_the_shell`,
        // because it is the one sized to produce both kinds of brick: the
        // interior spans whole bricks, so there are tiles as well as a shell.
        let mut source = Volume::new(1.0);
        source.seed_sphere(Vec3::ZERO, 60.0);
        let copy = source.duplicated(IVec3::ZERO);

        assert_eq!(copy.voxel_size(), source.voxel_size());
        assert_eq!(copy.brick_count(), source.brick_count(), "the copy holds a different map");
        assert_eq!(copy.stats().dense_bricks, source.stats().dense_bricks);
        assert_eq!(copy.stats().uniform_bricks, source.stats().uniform_bricks);
        assert!(source.stats().uniform_bricks > 0, "the fixture must exercise tiles as well");

        for coord in source.brick_coords() {
            match (source.brick(coord), copy.brick(coord)) {
                (Some(Brick::Uniform(here)), Some(Brick::Uniform(there))) => {
                    assert_eq!(here, there, "the tile at {coord:?} differs");
                }
                (Some(Brick::Dense(here)), Some(Brick::Dense(there))) => {
                    assert_eq!(here, there, "the brick at {coord:?} differs");
                }
                (here, there) => {
                    panic!("the brick at {coord:?} changed kind: {here:?} became {there:?}");
                }
            }
        }
    }

    /// Two bodies, not one body in two rows. The copy owns its own storage, so
    /// a stroke on either leaves the other exactly as it was.
    #[test]
    fn writing_to_a_copy_leaves_the_original_alone() {
        let mut source = Volume::new(0.5);
        source.seed_sphere(Vec3::ZERO, 20.0);
        let before = source.sample_voxel(IVec3::ZERO);

        let mut copy = source.duplicated(IVec3::ZERO);
        copy.edit_box(Vec3::splat(-30.0), Vec3::splat(30.0), |_, _| OUTSIDE);

        assert_eq!(copy.sample_voxel(IVec3::ZERO), OUTSIDE, "the copy was not written to");
        assert_eq!(
            source.sample_voxel(IVec3::ZERO),
            before,
            "writing to the copy reached the original, so the two share storage"
        );
    }

    /// A whole-brick offset moves bricks and changes not one voxel, which is
    /// the property that lets the copy be a memcpy instead of a resample.
    #[test]
    fn an_offset_copy_moves_whole_bricks_and_rewrites_no_voxel() {
        let mut source = Volume::new(0.5);
        source.seed_sphere(Vec3::ZERO, 20.0);
        let offset = IVec3::new(3, -2, 7);
        let copy = source.duplicated(offset);

        assert_eq!(copy.brick_count(), source.brick_count());
        for coord in source.brick_coords() {
            let moved = BrickCoord(coord.0 + offset);
            let here = source.brick(coord).expect("the coordinate came from the source");
            let there = copy.brick(moved).expect("every brick moved by the offset");
            match (here, there) {
                (Brick::Uniform(a), Brick::Uniform(b)) => assert_eq!(a, b),
                (Brick::Dense(a), Brick::Dense(b)) => assert_eq!(a, b),
                _ => panic!("the brick at {coord:?} changed kind on the way to {moved:?}"),
            }
        }
    }

    /// **A copy that never reaches the GPU is the failure this project has
    /// shipped twice**: the row is in the document, the export is right, and
    /// the viewport is empty for the rest of the session.
    ///
    /// The dirty set covers each stored brick's neighbours as well, because a
    /// brick with no voxels of its own still owns the quads on its low faces,
    /// so the count is at least the brick count and not equal to it.
    #[test]
    fn a_copy_arrives_with_every_brick_dirty() {
        let mut source = Volume::new(0.5);
        source.seed_sphere(Vec3::ZERO, 20.0);
        // Drained, so the source is in the state a body is in after its first
        // remesh -- which is the state every body a user can duplicate is in.
        source.take_dirty(&mut Vec::new());
        assert_eq!(source.dirty_count(), 0, "the fixture must start clean");

        let copy = source.duplicated(IVec3::ZERO);
        assert!(
            copy.dirty_count() >= copy.brick_count(),
            "a copy of {} bricks arrived with {} dirty",
            copy.brick_count(),
            copy.dirty_count()
        );
    }

    /// A mask brick costs exactly 32,768 bytes and `resident_bytes` counts
    /// every one of them.
    ///
    /// **Asserted in BYTES rather than as a 1.25x ratio**, and the ratio fails
    /// on two counts: `resident_bytes` carries a map-overhead term that adding
    /// a mask does not scale, and a fully masked volume's mask bricks collapse
    /// to tiles at end of stroke and cost nothing at all, so the ratio there is
    /// 1.0. This is the assertion that stops the 6 GiB guard under-predicting
    /// by a quarter, and it is written before anything can create a mask.
    #[test]
    fn a_dense_mask_costs_exactly_32768_bytes_a_brick_and_resident_bytes_says_so() {
        let coords = [BrickCoord::new(0, 0, 0), BrickCoord::new(1, 0, 0), BrickCoord::new(0, 1, 0)];
        let mut volume = Volume::new(0.5);
        for coord in coords {
            volume.insert_brick(coord, Brick::dense_filled(0.5));
        }
        let before = volume.stats();
        assert_eq!(before.mask_bricks, 0, "an untouched volume reported a mask");
        assert_eq!(before.mask_bytes, 0);

        for coord in coords {
            let origin = coord.origin();
            for z in 0..BRICK_DIM as i32 {
                for y in 0..BRICK_DIM as i32 {
                    for x in 0..BRICK_DIM as i32 {
                        // One feathered voxel per brick, so the brick cannot
                        // collapse to a tile and the dense case is the one
                        // being measured.
                        let value = if (x, y, z) == (0, 0, 0) { 128 } else { crate::PROTECTED };
                        volume.mask_mut_unrecorded().write(origin + IVec3::new(x, y, z), value);
                    }
                }
            }
        }
        volume.mask_mut_unrecorded().collapse();

        let after = volume.stats();
        assert_eq!(after.mask_bricks, coords.len());
        assert_eq!(after.mask_dense_bricks, coords.len(), "a feathered brick collapsed anyway");
        assert_eq!(
            after.mask_bytes,
            32_768 * coords.len(),
            "a dense mask brick is exactly a quarter of a field brick"
        );
        assert_eq!(after.dense_bricks, before.dense_bricks, "the field census moved");
        assert_eq!(
            after.resident_bytes - before.resident_bytes,
            after.mask_bytes + volume.mask().map_bytes(),
            "resident_bytes has to grow by the mask's bytes plus its own map, to the byte"
        );
    }

    /// The mask travels with the body it protects, at the same WORLD point.
    ///
    /// A duplicate that arrived unmasked has no undo and nothing on screen to
    /// say so: the copy looks right and the protection the user painted is
    /// gone.
    #[test]
    fn a_copy_carries_the_mask_to_the_same_world_point() {
        let mut source = Volume::new(0.5);
        source.seed_sphere(Vec3::ZERO, 20.0);
        let cell = IVec3::new(3, 4, 5);
        source.mask_mut_unrecorded().write(cell, crate::PROTECTED);

        let offset = IVec3::new(2, 0, 0);
        let copy = source.duplicated(offset);
        let moved = cell + offset * BRICK_DIM as i32;

        assert_eq!(copy.mask().at(moved), crate::PROTECTED, "the copy lost the mask");
        assert_eq!(copy.mask().at(cell), crate::UNMASKED, "the mask did not move with the body");
        assert_eq!(source.mask().at(cell), crate::PROTECTED, "the original's mask moved");
    }

    /// The mask factor handed to every edit stays inside `0..=1`, over all 256
    /// stored bytes and both polarities.
    ///
    /// The hard constraint the blending brushes rest on. Smooth, flatten and
    /// clay all compute `value + (target - value) * weight` and are stable only
    /// while `weight` is a legal lerp factor: above 1 it extrapolates past the
    /// target, below 0 it extrapolates away from it, and neither shows up as a
    /// panic or a NaN. It shows up as a surface that grows a crust over a
    /// stroke, which is a bug report and not a test failure.
    ///
    /// All 256 bytes and both polarities, because the resolution is one fused
    /// multiply-add over constants that differ per polarity and the ends of the
    /// byte range are exactly where a rounding error would land.
    #[test]
    fn every_mask_factor_stays_inside_zero_to_one() {
        let coord = BrickCoord::new(0, 0, 0);
        let origin = coord.origin();
        // One voxel per protection value, laid along X and wrapping onto the
        // next row, so a single dense brick carries the whole range.
        let cell_of = |value: u8| {
            origin + IVec3::new(value as i32 % BRICK_DIM as i32, value as i32 / BRICK_DIM as i32, 0)
        };

        for inverted in [false, true] {
            let mut mask = MaskField::default();
            mask.set_inverted(inverted);
            for value in 0..=u8::MAX {
                mask.write(cell_of(value), value);
            }

            let freedom = Freedom::resolve(Some(&mask), coord);
            assert!(
                freedom.uniform().is_none(),
                "inverted {inverted}: the fixture has to carry detail, or nothing per voxel is \
                 being measured"
            );

            for value in 0..=u8::MAX {
                let local = cell_of(value) - origin;
                let index = brick_index(local.x as usize, local.y as usize, local.z as usize);
                let free = freedom.at(index);
                assert!(
                    (0.0..=1.0).contains(&free),
                    "inverted {inverted}: protection {value} resolved to a factor of {free}, \
                     which is not a legal lerp factor"
                );
                // The value the user painted really is the protection felt.
                let wanted = (u8::MAX - value) as f32 / u8::MAX as f32;
                assert!(
                    (free - wanted).abs() < 1.0e-6,
                    "inverted {inverted}: protection {value} should leave {wanted} of the brush \
                     and left {free}"
                );
            }

            // The ends exactly, because "close to zero" is a brush that still
            // moves fully protected material and "close to one" is a stroke
            // that never quite reaches its target.
            let free_at = |value: u8| {
                let local = cell_of(value) - origin;
                freedom.at(brick_index(local.x as usize, local.y as usize, local.z as usize))
            };
            assert_eq!(free_at(PROTECTED), 0.0, "inverted {inverted}: fully protected is not zero");
            assert_eq!(free_at(UNMASKED), 1.0, "inverted {inverted}: unmasked is not one");
        }

        // The two hoisted arms, which is what an unmasked body and a collapsed
        // brick actually take.
        assert_eq!(Freedom::OPEN.uniform(), Some(1.0), "an unmasked edit is not fully free");
        assert_eq!(Freedom::OPEN.at(17), 1.0, "an unmasked edit is not fully free per voxel");
        assert_eq!(
            Freedom::resolve(None, coord).uniform(),
            Some(1.0),
            "an edit that passed use_mask false is not fully free"
        );

        // Absent means STORED BYTE 0, never "free". Under inversion -- which is
        // what Mask All is -- an absent brick is fully protected, and an arm
        // that short-circuited it to 1.0 would sculpt at full strength straight
        // through the most-used masking state there is.
        let mut empty = MaskField::default();
        assert_eq!(Freedom::resolve(Some(&empty), coord).uniform(), Some(1.0));
        empty.set_inverted(true);
        assert_eq!(
            Freedom::resolve(Some(&empty), coord).uniform(),
            Some(0.0),
            "an absent brick under inversion was read as free"
        );
    }

    /// Both edit paths resolve the same mask at the same voxel.
    ///
    /// They resolve it in different places -- the serial one on this thread
    /// while it holds the brick, the parallel one inside the rayon closure --
    /// so a slab fetched for the wrong brick shows up here and in no
    /// field-versus-field comparison, because both paths would fetch the same
    /// wrong slab.
    ///
    /// The edit writes the factor it was handed straight into the field, so the
    /// assertion is against the mask itself rather than against the other path.
    #[test]
    fn both_edit_paths_resolve_the_mask_at_the_voxel_it_belongs_to() {
        let lo = IVec3::new(-40, -20, -10);
        let hi = IVec3::new(20, 30, 40);

        for inverted in [false, true] {
            let mut mask = MaskField::default();
            mask.set_inverted(inverted);
            // A gradient that varies along every axis and crosses brick
            // boundaries, so a slab taken from the neighbouring brick or an
            // index computed from the wrong origin lands on a different value.
            for z in lo.z..=hi.z {
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        let cell = IVec3::new(x, y, z);
                        let value = (x * 7 + y * 13 + z * 29).rem_euclid(256) as u8;
                        mask.write(cell, value);
                    }
                }
            }

            let build = || {
                let mut volume = Volume::new(1.0);
                volume.seed_sphere(Vec3::new(6.0, -3.0, 2.0), 30.0);
                volume.take_dirty(&mut Vec::new());
                volume
            };
            // The factor itself, mapped into the narrow band so the clamp in
            // `write_voxels` cannot swallow it.
            let (one_core, many_cores) =
                both_paths(build, lo, hi, Some(&mask), |_, _, _, free| INSIDE + free);

            for z in lo.z..=hi.z {
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        let cell = IVec3::new(x, y, z);
                        let wanted = INSIDE + (u8::MAX - mask.at(cell)) as f32 / u8::MAX as f32;
                        assert!(
                            (one_core.sample_voxel(cell) - wanted).abs() < 1.0e-6,
                            "inverted {inverted}: the serial path read the wrong mask at \
                             {cell:?}: {} against {wanted}",
                            one_core.sample_voxel(cell)
                        );
                        assert!(
                            (many_cores.sample_voxel(cell) - wanted).abs() < 1.0e-6,
                            "inverted {inverted}: the parallel path read the wrong mask at \
                             {cell:?}: {} against {wanted}",
                            many_cores.sample_voxel(cell)
                        );
                    }
                }
            }
        }
    }

    /// The planner sees a fully protected brick as unskippable-by-mask only
    /// when the protection RESOLVES to 255, not when the stored byte does.
    ///
    /// Reading the stored byte instead would fire the skip on the fully FREE
    /// bricks the moment Invert is on, which is masking inside out.
    #[test]
    fn the_previewed_mask_is_resolved_protection_and_not_the_stored_byte() {
        let coord = BrickCoord::new(0, 0, 0);
        let origin = coord.origin();

        let mut mask = MaskField::default();
        assert_eq!(mask.protection_fill(coord), Some(UNMASKED), "an absent brick is not free");
        mask.set_inverted(true);
        assert_eq!(
            mask.protection_fill(coord),
            Some(PROTECTED),
            "an absent brick under inversion is not fully protected"
        );

        // Fully protected under each polarity, painted and then collapsed the
        // way a stroke leaves it.
        for inverted in [false, true] {
            let mut mask = MaskField::default();
            mask.set_inverted(inverted);
            for z in 0..BRICK_DIM as i32 {
                for y in 0..BRICK_DIM as i32 {
                    for x in 0..BRICK_DIM as i32 {
                        mask.write(origin + IVec3::new(x, y, z), PROTECTED);
                    }
                }
            }
            mask.collapse();
            assert_eq!(
                mask.protection_fill(coord),
                Some(PROTECTED),
                "inverted {inverted}: a fully protected brick did not read as protected"
            );
            // And a brick that carries detail is not uniform, whatever it holds.
            mask.write(origin, 128);
            assert_eq!(
                mask.protection_fill(coord),
                None,
                "inverted {inverted}: a brick with a feathered voxel read as uniform"
            );
        }
    }

    /// Copying a volume mid-stroke must not carry the recording with it. The
    /// prior contents in there name bricks of the body being copied, and
    /// restoring them into the copy would undo the wrong body.
    #[test]
    fn a_copy_taken_mid_stroke_is_not_recording() {
        let mut source = Volume::new(0.5);
        source.seed_sphere(Vec3::ZERO, 20.0);
        source.begin_stroke();
        source.edit_box(Vec3::splat(-5.0), Vec3::splat(5.0), |_, _| INSIDE);
        assert!(source.is_recording(), "the fixture must actually be mid-stroke");

        let mut copy = source.duplicated(IVec3::ZERO);
        assert!(!copy.is_recording(), "the copy inherited the original's recording");
        assert!(copy.end_stroke().is_none(), "the copy handed back an edit it never made");
    }

    #[test]
    fn a_copy_carries_the_paint_to_the_same_world_point() {
        let mut source = Volume::new(0.5);
        source.seed_sphere(Vec3::ZERO, 20.0);
        let cell = IVec3::new(3, 4, 5);
        let red = [200, 10, 10, 255];
        source.paint_mut().write(cell, red);

        let offset = IVec3::new(2, 0, 0);
        let copy = source.duplicated(offset);
        let moved = cell + offset * BRICK_DIM as i32;

        assert_eq!(copy.paint().at(moved), red, "the copy lost the paint");
        assert_eq!(copy.paint().at(cell), crate::paint::field::BARE, "the paint did not move");
        assert_eq!(source.paint().at(cell), red, "the original's paint moved");
    }
}
