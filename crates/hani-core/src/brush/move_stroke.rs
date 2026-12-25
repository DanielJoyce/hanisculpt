// SPDX-License-Identifier: AGPL-3.0-only

//! Move: one gesture, not stamps. [`MoveStroke`] locks the field at the press
//! and warps that copy by the whole drag at every pointer event, and
//! [`Brush::max_drag`] is the furthest it may carry the surface.

use glam::{IVec3, Vec3};
use rustc_hash::FxHashSet;

use super::{Brush, FalloffCurve, Skipping, Symmetry, Writable};
use crate::brick::{BRICK_DIM, BrickCoord};
use crate::mask::PROTECTED;
use crate::paint::drift::{DriftRegion, STRAY};
use crate::paint::field::{BARE, PaintField, PaintRegion, Rgba, bricks_between};
use crate::region::FieldRegion;
use crate::volume::plan::Plan;
use crate::volume::{BrickPreview, BrickVerdict, Volume};

/// Fraction of the fold threshold a whole Move gesture is allowed to use.
///
/// A domain warp folds the field back through itself once the displacement
/// changes faster than the distance it is spread over, which happens at
/// `radius / falloff.max_slope()` exactly. Backing off to three quarters of
/// that keeps the warp comfortably invertible for every falloff curve, and
/// buys a property the reads depend on: the source of every voxel a Move
/// touches stays inside the brush's own box, so the box that is read and the
/// box that is written are the same one. See [`MoveStroke`].
pub(super) const MOVE_DRAG_MARGIN: f32 = 0.75;

/// How far the drag has to change before a Move gesture redoes its warp, in
/// voxels.
///
/// The warp is recomputed from the locked field every pointer event, so an
/// event that has not moved the pointer by a visible amount would repeat a
/// whole pass over the brush box for an identical result. Below a quarter of a
/// voxel the answer is the same to within the interpolation, so it is skipped.
///
/// This is also what makes dragging on past the cap free: once the
/// displacement has clamped, further motion the same way leaves it unchanged.
const MOVE_SETTLE_VOXELS: f32 = 0.25;

impl Brush {
    /// Furthest one Move gesture may carry the surface, in world units.
    ///
    /// The displacement is the drag times a falloff, so it changes by up to
    /// `drag * falloff.max_slope() / radius` per unit of distance across the
    /// brush. Once that reaches 1 the warp stops being invertible and the field
    /// folds back through itself, which is a crease that no amount of narrow
    /// band clamping catches. [`MOVE_DRAG_MARGIN`] backs off from that
    /// threshold, giving half the radius for the default smooth falloff, three
    /// quarters for the linear one and a quarter for the two steep cubics.
    ///
    /// It is not much of a restriction in practice, because this formulation
    /// saturates near there anyway: the source of a voxel is `p - drag * w(p)`,
    /// and solving for where material actually lands shows it stops advancing
    /// somewhere around two thirds of the radius however far the pointer goes.
    /// Past the cap the surface simply stops following, which is a shape the
    /// user can see and work with. It does not tear, and it does not smear a
    /// rim value across the brush, because the cap is exactly what keeps every
    /// read inside the locked box.
    pub fn max_drag(&self) -> f32 {
        self.radius * MOVE_DRAG_MARGIN / self.falloff.max_slope()
    }
}

/// One locked copy of the field: the gesture itself, or one of its mirrors.
///
/// The box is fixed at the moment the gesture starts and never moves, which is
/// what makes every pointer event write over exactly the voxels the last one
/// wrote and leave no residue behind.
#[derive(Debug, Clone, Copy, Default)]
struct MoveAnchor {
    /// Where the gesture was locked, in world space.
    origin: Vec3,
    /// The turn or reflection this anchor's copy applies to the drag: the
    /// identity for the gesture itself.
    flip: glam::Mat3,
    /// Inclusive voxel box that gets written, which is the brush's own reach.
    lo: IVec3,
    hi: IVec3,
}

/// Which bricks of one locked copy hold a single value everywhere: of the
/// field, of the mask (its resolved protection) or of a layer of the paint.
///
/// The warp resamples from the copy, so what a voxel ends up holding is decided
/// by the copy and not by the volume being written. Answering "was everything
/// this brick could pull from already the same value" needs the copy classified
/// the way [`Volume::edit_voxels_where`] classifies the volume, and it is
/// classified once per lock rather than once per pointer event.
#[derive(Debug)]
struct LockedFills<V> {
    /// Inclusive voxel box the copy stores, taken from it rather than
    /// reconstructed, because a read outside it is answered otherwise.
    lo: IVec3,
    hi: IVec3,
    /// What a read outside that box is answered with, or `None` where it is
    /// answered by the box's own rim.
    outside: Option<V>,
    /// Minimum brick of the grid, and its extent in bricks.
    min: IVec3,
    size: IVec3,
    /// `Some(v)` when every voxel of that brick held `v` at the lock, laid out
    /// with X fastest from `min`.
    fills: Vec<Option<V>>,
}

impl<V> Default for LockedFills<V> {
    fn default() -> Self {
        Self {
            lo: IVec3::ZERO,
            hi: IVec3::ZERO,
            outside: None,
            min: IVec3::ZERO,
            size: IVec3::ZERO,
            fills: Vec::new(),
        }
    }
}

impl<V: Copy + PartialEq> LockedFills<V> {
    /// Classify every brick the copy covers, the inclusive voxel box it
    /// stores being `bounds`, and `outside` what it answers for a voxel out of
    /// that box if not its rim. Reuses the last lock's storage.
    fn build(
        &mut self,
        (lo, hi): (IVec3, IVec3),
        outside: Option<V>,
        fill: impl Fn(BrickCoord) -> Option<V>,
    ) {
        self.lo = lo;
        self.hi = hi;
        self.outside = outside;
        self.min = BrickCoord::containing(lo).0;
        self.size = BrickCoord::containing(hi).0 - self.min + IVec3::ONE;

        self.fills.clear();
        self.fills.reserve(self.size.as_i64vec3().element_product().max(0) as usize);
        for z in 0..self.size.z {
            for y in 0..self.size.y {
                for x in 0..self.size.x {
                    let coord = BrickCoord(self.min + IVec3::new(x, y, z));
                    self.fills.push(fill(coord));
                }
            }
        }
    }

    /// What the brick at `coord` held everywhere at the lock, if one value.
    /// `None` for a brick the copy does not cover.
    fn at(&self, coord: BrickCoord) -> Option<V> {
        let brick = coord.0 - self.min;
        if brick.cmplt(IVec3::ZERO).any() || brick.cmpge(self.size).any() {
            return None;
        }
        let index = brick.x + brick.y * self.size.x + brick.z * self.size.x * self.size.y;
        self.fills[index as usize]
    }

    /// Whether every brick the inclusive voxel box touches, of those the copy
    /// covers, held the same one value.
    fn one_value_in(&self, lo: IVec3, hi: IVec3) -> bool {
        let brick_at = |voxel: IVec3| BrickCoord::containing(voxel.clamp(self.lo, self.hi));
        let (from, to) = (brick_at(lo), brick_at(hi));
        let first = self.at(from);
        first.is_some() && bricks_between(from.0, to.0).all(|coord| self.at(coord) == first)
    }

    /// Which part of an inclusive voxel range could read something other than
    /// `value` out of the copy, given that the warp displaces a voxel by
    /// somewhere in the voxel box `back_min..=back_max`.
    ///
    /// `None` when everything the range can reach held `value`, so it is
    /// untouchable. Otherwise a bounding box of the part that is not, which is
    /// exact whenever the differing bricks all lie on one side -- the usual
    /// case, because what makes one differ is the surface passing through it.
    ///
    /// [`Volume::edit_voxels_where`] answers the same question for the brushes
    /// that read the volume they write. This is the version for a warp, and it
    /// differs in the two ways that matter: the grid is the locked copy rather
    /// than the volume, and the reach is a box offset along the drag rather
    /// than a couple of voxels in every direction.
    fn reachable_from_elsewhere(
        &self,
        lo: IVec3,
        hi: IVec3,
        back_min: IVec3,
        back_max: IVec3,
        value: V,
    ) -> Option<(IVec3, IVec3)> {
        let read_lo = lo - back_max;
        let read_hi = hi - back_min;
        // A read past the stored box is answered by its rim, or by one value.
        // The rim is what the clamped range takes in; the value is asked for
        // by itself.
        let past = read_lo.cmplt(self.lo).any() || read_hi.cmpgt(self.hi).any();
        if past && self.outside.is_some_and(|outside| outside != value) {
            return Some((lo, hi));
        }
        let read_lo = read_lo.clamp(self.lo, self.hi);
        let read_hi = read_hi.clamp(self.lo, self.hi);

        let dim = BRICK_DIM as i32;
        let b_min = BrickCoord::containing(read_lo).0;
        let b_max = BrickCoord::containing(read_hi).0;
        let mut bad_lo = IVec3::MAX;
        let mut bad_hi = IVec3::MIN;
        for bz in b_min.z..=b_max.z {
            for by in b_min.y..=b_max.y {
                for bx in b_min.x..=b_max.x {
                    if self.at(BrickCoord::new(bx, by, bz)) == Some(value) {
                        continue;
                    }
                    // The part of that brick the range actually reads.
                    let origin = IVec3::new(bx, by, bz) * dim;
                    bad_lo = bad_lo.min(origin.max(read_lo));
                    bad_hi = bad_hi.max((origin + IVec3::splat(dim - 1)).min(read_hi));
                }
            }
        }
        if bad_lo.cmpgt(bad_hi).any() {
            return None;
        }
        // Which voxels read the rim from beyond it is not worth working out:
        // it only arises at the outer edge of the box, so all of them are
        // resolved.
        if past {
            return Some((lo, hi));
        }

        // A voxel reads from itself minus the displacement, so the ones that
        // could have read the differing material are that material shifted
        // forward by the same box.
        let touched_lo = (bad_lo + back_min).max(lo);
        let touched_hi = (bad_hi + back_max).min(hi);
        touched_lo.cmple(touched_hi).all().then_some((touched_lo, touched_hi))
    }
}

/// One anchor's locked copy of the field, and what is known about its bricks.
#[derive(Debug, Default)]
struct Locked {
    field: FieldRegion,
    fills: LockedFills<f32>,
    /// The mask over the same box, snapshotted with the field.
    ///
    /// **Both warps read from the lock, which is what makes the gesture a pure
    /// function of the drag.** `free` used to be read LIVE at the destination
    /// voxel; once the warp writes the mask, a live read would feed the next
    /// event a mask this event moved, and the displacement would drift while
    /// the pointer stood still. That is the accumulation this file's own
    /// warning is about. Locked, both fields resample from the same frozen
    /// pair by the same displacement, so dragging out and back returns the
    /// mask exactly as it returns the form.
    ///
    /// A `FieldRegion` and not a `u8` twin, for the reason
    /// `Volume::snapshot_mask` already gives: it exists, it is tested, and it
    /// samples.
    mask: FieldRegion,
    mask_fills: LockedFills<u8>,
    /// False when the body carries no mask at all, so the second pass and the
    /// per voxel multiply are both skipped entirely.
    masked: bool,
    /// The paint ([`crate::paint::field`]) over the same box, snapshotted
    /// with the field, on the terms the mask is: read from the lock so
    /// dragging out and back returns it. A box a layer, bottom to top. See
    /// `paint/layers.rs`. `coloured` is false when the body carries no
    /// paint, so the third pass is skipped.
    rgba: Vec<PaintRegion>,
    rgba_fills: Vec<LockedFills<Rgba>>,
    coloured: bool,
    /// How far that paint was from its material at the lock, from which the
    /// voxel to take it from is worked out. See `paint/drift.rs`.
    drift: DriftRegion,
    /// The bricks whose drift this gesture writes: those that can be handed
    /// any paint but the one they hold. Settled at the lock, for the furthest
    /// the gesture can drag, so that what an event leaves does not hang on
    /// the events before it.
    drifting: FxHashSet<BrickCoord>,
}

impl Locked {
    /// The share of the drag that the mask left `voxel` at the lock.
    ///
    /// The lock holds resolved protection as whole bytes
    /// (`Volume::snapshot_mask`), so it is asked of the one rule,
    /// `mask::free`, as every other brush and paint tool asks it.
    fn free(&self, voxel: IVec3) -> f32 {
        if self.masked { crate::mask::free(self.mask.get(voxel) as u8) } else { 1.0 }
    }
}

/// A Move gesture, holding the field as it stood when the button went down.
///
/// # Why the field is locked rather than warped a little at a time
///
/// The obvious formulation resamples the field a little further along on every
/// stamp. It does not work, and the failure is not a tuning problem: a stamp
/// that displaces the field further than about a voxel saturates the narrow
/// band, so each stamp's warp is tiny, while the brush centre advances a whole
/// spacing per stamp. Only material dead centre at full falloff weight keeps
/// pace with the pointer and everything else slides out from under the brush.
/// Measured, before this replaced it: a full viewport drag moved the surface
/// **0.02 mm** at the default 3 mm radius. Finer spacing was tried and does not
/// fix it -- it buys a millimetre at large radii for six times the cost, and
/// nothing at all at the default radius.
///
/// So the field is copied once, at the start, and every pointer event warps
/// that same copy by the TOTAL drag from where the gesture began. Nothing
/// accumulates, so nothing has to be small. That is what Nomad and ZBrush do
/// with a locked vertex selection, and it buys the same two properties:
///
/// - **Out and back returns the form.** The way back is not undoing the way
///   out; it is the same warp with a drag that has shrunk to nothing.
/// - **The surface follows the pointer**, at the full drag rather than a
///   fiftieth of it.
///
/// One pointer event is cheaper than it was: the old version took a snapshot
/// and ran a pass over the brush box for each of the N stamps it interpolated,
/// and this runs one pass over one box and takes no snapshot at all after the
/// first. Measured through the application, the worst event of a radius 20 mm
/// drag went from 20 ms to 14 ms, and the default radius from 0.6 ms to 0.5 ms.
///
/// A whole drag costs MORE, and it is worth being straight about why: the old
/// version only did anything once the pointer had travelled a full stamp
/// spacing, which at that radius is 5 mm, so it sat out most events. This
/// re-warps whenever the pointer has moved a quarter of a voxel. Per millimetre
/// of surface actually moved it is still the cheaper of the two, by a third.
/// What is left is the cost of one pass over the brush box, which at 20 mm and
/// a quarter millimetre voxel is four million voxels and belongs to
/// [`Volume::edit_voxels`], not here.
///
/// # The warp, and why the read box is the write box
///
/// A voxel at `p` reads from `p - drag * falloff(|p - origin| / radius)`. That
/// is the standard approximation to the inverse of a falloff warp, which has no
/// closed form; it is stable, and it is a domain warp rather than a value edit,
/// so it cannot invent detail that was not already in the field.
///
/// Because the drag is capped at [`Brush::max_drag`], the distance from the
/// origin to a read, `u * radius + drag * w(u)`, rises monotonically in `u` and
/// so peaks at the rim, where the falloff is zero and it is exactly the radius.
/// Every read therefore lands inside the box that is written, and the one voxel
/// of padding [`Volume::snapshot`] adds covers the interpolation. That matters
/// more than it sounds: [`FieldRegion::get`] clamps a read outside its box to
/// the edge rather than panicking, so getting this wrong would smear the rim
/// value across the brush while every value stayed legally inside the narrow
/// band and every test still passed.
///
/// # Symmetry
///
/// Each mirror is an anchor of its own with its own locked copy, and every
/// anchor contributes its own displacement to every voxel, summed. Applying
/// the twins one after another instead would have each rewrite the last one's
/// work from the field as it stood before it, wherever two boxes overlap near
/// a mirror plane. The sum is clamped to the same cap, which is what keeps the
/// bound above true when a voxel is inside two brushes at once -- and the
/// copies are only grown to cover that when two anchors are close enough for
/// it to arise, so symmetry used away from a mirror plane costs nothing extra.
///
/// # What a pointer event is allowed to leave out
///
/// The box is the brush's whole bounding cube and the ball fills only half of
/// it, and inside the ball most of what a large brush covers is deep interior
/// or empty space. Neither can change, and the argument is the one every other
/// brush uses with one extra term for the warp.
///
/// - Outside every falloff the warp hands a voxel its own value straight back,
///   so a brick the ball never reaches is untouchable. That is half the cube.
/// - A brick holding one value everywhere gets that value back **if everything
///   the warp could pull into it held that value too**. Resampling a constant
///   region gives the constant, whatever the weight and wherever inside it the
///   read lands. The region it can pull from is the brick grown by the largest
///   displacement the warp applies anywhere in it, which is the drag scaled by
///   the falloff weight at the brick's nearest point -- so the bricks furthest
///   from the origin, where the weight has fallen away, barely reach past
///   themselves at all, and those are exactly the ones deepest in the material.
///
/// The second is why Move could not simply be handed the volume's own constant
/// test. That test asks about a brick and its 26 neighbours; the warp reads
/// from the LOCKED COPY, tens of voxels away, and it is the copy that has to be
/// saturated. So the copy is classified when it is taken -- once per lock,
/// which is a few hundred map lookups against a pass over four million voxels
/// -- and [`LockedFills`] is what answers it.
#[derive(Debug, Default)]
pub struct MoveStroke {
    /// Empty when no gesture is in progress. `locked` is kept allocated across
    /// gestures and is only ever read at indices below this length.
    anchors: Vec<MoveAnchor>,
    locked: Vec<Locked>,
    /// Locked with the anchors, so dragging the radius slider mid-gesture
    /// cannot invalidate the boxes that were snapshotted for it.
    brush: Brush,
    max_drag: f32,
    /// The displacement already standing in the volume, so an event that has
    /// not moved the pointer is free.
    applied: Vec3,
}

impl MoveStroke {
    pub fn new() -> Self {
        Self::default()
    }

    /// True while a gesture is locked and being dragged.
    #[inline]
    pub fn is_active(&self) -> bool {
        !self.anchors.is_empty()
    }

    /// Where each anchor is and the turn or reflection it gives the drag,
    /// in order: what a test holds to the twins of the old loop.
    #[cfg(test)]
    pub(super) fn anchor_places(&self) -> Vec<(Vec3, glam::Mat3)> {
        self.anchors.iter().map(|anchor| (anchor.origin, anchor.flip)).collect()
    }

    /// Lock the field around `at`, plus one copy per mirror.
    ///
    /// `centre` is the point the enabled mirror planes pass through; see
    /// [`Symmetry`].
    ///
    /// Reuses whatever storage the last gesture left behind. The snapshots are
    /// the whole cost of a Move gesture that is not a pointer event, and they
    /// are taken exactly once.
    ///
    /// The field comes through the door ([`BrushScratch::settle`]), so what
    /// is locked is not a field a frame of Smooth has yet to finish.
    ///
    /// [`BrushScratch::settle`]: super::BrushScratch::settle
    pub fn begin(
        &mut self,
        volume: Writable<'_>,
        brush: &Brush,
        at: Vec3,
        symmetry: Symmetry,
        centre: Vec3,
    ) {
        let volume: &Volume = &volume;
        self.anchors.clear();
        self.applied = Vec3::ZERO;
        self.brush = *brush;
        self.max_drag = brush.max_drag() * mask_drag_scale(volume);
        if brush.radius <= 0.0 || brush.strength <= 0.0 {
            return;
        }

        for flip in symmetry.twins(centre).iter() {
            let origin = flip.point(at);
            let (lo, hi) = volume.voxel_bounds(
                origin - Vec3::splat(brush.radius),
                origin + Vec3::splat(brush.radius),
            );
            // The linear part and not the whole flip: this is applied to
            // the drag vector, which is a direction and takes no offset.
            self.anchors.push(MoveAnchor { origin, flip: flip.linear, lo, hi });
        }

        // A voxel can only be inside two brushes at once if two anchors are
        // within a diameter of each other, which happens when the gesture is
        // working near a mirror plane. Only then is a voxel's displacement a
        // sum rather than a single term, and only then does the argument that
        // every read lands inside the brush's own box stop covering it -- so
        // only then does the copy have to grow by the cap. Symmetry used away
        // from the plane, which is most of the time, costs nothing extra.
        let diameter = brush.radius * 2.0;
        let crowded = self.anchors.iter().enumerate().any(|(index, one)| {
            self.anchors[index + 1..]
                .iter()
                .any(|other| one.origin.distance(other.origin) < diameter)
        });
        let read = Vec3::splat(brush.radius + if crowded { self.max_drag } else { 0.0 });

        // The furthest from itself that a voxel's paint can come.
        let reach = (self.max_drag / volume.voxel_size()).ceil() as i32 + 1 + STRAY;
        for (index, anchor) in self.anchors.iter().enumerate() {
            if self.locked.len() <= index {
                self.locked.push(Locked::default());
            }
            let (read_lo, read_hi) =
                volume.voxel_bounds(anchor.origin - read, anchor.origin + read);
            let locked = &mut self.locked[index];
            volume.snapshot(read_lo, read_hi, &mut locked.field);
            locked.fills.build(locked.field.bounds(), None, |coord| volume.brick_fill(coord));
            // Only when there is one. An unmasked body pays nothing for any of
            // this: no snapshot, no second pass, no multiply.
            locked.masked = !volume.mask().is_free();
            if locked.masked {
                volume.snapshot_mask(read_lo, read_hi, &mut locked.mask);
                let mask = volume.mask();
                locked
                    .mask_fills
                    .build(locked.mask.bounds(), None, |coord| mask.protection_fill(coord));
            }
            // Every layer, each from its own lock, since every layer goes
            // with the material.
            let layers = volume.layer_fields();
            locked.coloured = layers.iter().any(|layer| !layer.is_empty());
            locked.rgba.resize_with(layers.len(), Default::default);
            locked.rgba_fills.resize_with(layers.len(), Default::default);
            locked.drifting.clear();
            if locked.coloured {
                let (near_lo, near_hi) = (read_lo - STRAY, read_hi + STRAY);
                volume.drift.lock(near_lo, near_hi, &mut locked.drift);
                for (index, layer) in layers.iter().enumerate() {
                    volume.snapshot_layer_paint(index, near_lo, near_hi, &mut locked.rgba[index]);
                    let bounds = locked.rgba[index].bounds();
                    locked.rgba_fills[index]
                        .build(bounds, Some(BARE), |coord| layer.brick_fill(coord));
                }
                let (first, last) =
                    (BrickCoord::containing(anchor.lo).0, BrickCoord::containing(anchor.hi).0);
                locked.drifting.extend(bricks_between(first, last).filter(|coord| {
                    let lo = coord.origin().max(anchor.lo) - reach;
                    let hi = coord.max_voxel().min(anchor.hi) + reach;
                    locked.rgba_fills.iter().any(|fills| !fills.one_value_in(lo, hi))
                }));
            }
        }
    }

    /// Warp the locked field so the material under the origin follows the
    /// pointer to `to`.
    ///
    /// One pass over each anchor's box, however far the gesture has travelled
    /// and however many events it has taken to get there. Nothing accumulates:
    /// this writes the same answer whether it is the first event of the gesture
    /// or the thousandth.
    pub fn drag_to(&mut self, volume: Writable<'_>, to: Vec3, pressure: f32) {
        self.drag_to_where(volume, to, pressure, Skipping::On);
    }

    /// One pointer event, with the option of visiting every brick of the box
    /// whether it can change or not.
    ///
    /// The two are meant to produce identical fields and identical undo
    /// entries, and `skipping_leaves_the_same_field_and_the_same_undo_entry`
    /// holds Move to that alongside every other brush, through
    /// `Brush::stamp_or_drag`. Nothing outside the tests asks for
    /// [`Skipping::Off`].
    pub(super) fn drag_to_where(
        &mut self,
        mut volume: Writable<'_>,
        to: Vec3,
        pressure: f32,
        skipping: Skipping,
    ) {
        let volume: &mut Volume = &mut volume;
        let Some(anchor) = self.anchors.first() else {
            return;
        };
        let gain = super::gain(self.brush.strength, pressure);
        let drag = ((to - anchor.origin) * gain).clamp_length_max(self.max_drag);
        if !drag.is_finite() {
            return;
        }

        let voxel_size = volume.voxel_size();
        if drag.distance(self.applied) < voxel_size * MOVE_SETTLE_VOXELS {
            return;
        }
        self.applied = drag;

        let warp = self.warp(voxel_size);

        for (anchor, locked) in self.anchors.iter().zip(&self.locked) {
            let field = &locked.field;
            // Zero reach: this never answers `OnlyNearDifferentNeighbours`,
            // because what it has to prove is about the locked copy and not
            // about the brick's neighbours in the volume.
            let masked = locked.masked;
            let locked_mask = &locked.mask;
            // `use_mask` stays ON, and what is protected is nevertheless read
            // from the LOCKED mask and not the live one, here and in
            // `Warp::verdict`: the second pass below moves the mask, and a live
            // read would feed the next event a mask this event had just moved,
            // so the drag would creep while the pointer stood still. That is
            // the accumulation this file warns about.
            volume.edit_voxels_where(
                anchor.lo,
                anchor.hi,
                0,
                true,
                crate::Settled::NONE,
                |preview| warp.verdict(skipping, locked, &locked.fills, 0, preview),
                |voxel, position, value, _| {
                    let free = locked.free(voxel);
                    // Explicitly, and not by way of a zero displacement. A zero
                    // displacement makes the warp resample the LOCKED COPY at
                    // the voxel, which is the value at lock time rather than the
                    // value now; within a gesture those coincide by induction,
                    // but this is a different expression and it is exactly the
                    // class of difference the On against Off equivalence test
                    // exists to catch.
                    if free <= 0.0 {
                        return value;
                    }
                    let Some(displacement) = warp.displacement(position) else {
                        // Outside every falloff, so no drag this gesture could
                        // have would move it and it still holds its locked
                        // value. Resampling would be eight reads and seven
                        // interpolations to arrive back at itself, over the near
                        // half of the box that a ball does not fill.
                        //
                        // The test is the falloff and NOT the displacement: a
                        // displacement of zero is what a drag that has come back
                        // to where it started produces, and those voxels are
                        // exactly the ones that have to be written to put the
                        // form back.
                        return value;
                    };
                    // Inside, this reads from behind along the drag, which is
                    // also what puts the field back where a previous, longer
                    // drag had moved it from: nothing here accumulates.
                    //
                    // The mask scales the DISPLACEMENT rather than blending the
                    // warped value against the old one. A partly applied domain
                    // warp is still a domain warp and still cannot invent
                    // detail; a blend between two resamples is a comb filter,
                    // and across the thirty overlapping stamps of a real stroke
                    // that is a visible ghost.
                    field.sample((position - displacement * free) / voxel_size)
                },
            );

            // **The mask travels with the material.** Reported as a mask that
            // hangs in the air: drag an unmasked finger towards a masked ring
            // and the finger arrives masked, because the warp moved the field
            // and left protection nailed to the lattice. Every other warp in
            // the workspace carries the mask -- `shifted`, `rotated`,
            // `resampled` and `warped` all do, each with a test -- and this was
            // the one that did not.
            //
            // The same displacement and the same `free`, resampled from the
            // same lock, so the two fields cannot come apart. Second pass
            // rather than folded into the first because `edit_voxels_where`
            // hands back one `f32` per voxel and that one is the field's.
            //
            // Through `edit_mask`, the door that records, and never a bare
            // write: the mask is the document like the field and the paint,
            // and a bare write is a carry that undo cannot put back (issue
            // 424). The door records each brick once, before the first write,
            // so the mirrors of one gesture share one snapshot of a brick
            // they both reach. Protection is resolved on both sides, as the
            // lock is.
            if masked {
                volume.edit_mask_where(
                    anchor.lo,
                    anchor.hi,
                    None,
                    |preview| warp.verdict(skipping, locked, &locked.mask_fills, 0, preview),
                    |voxel, position, current| {
                        let free = locked.free(voxel);
                        if free <= 0.0 {
                            // Protected voxels do not move, so their protection
                            // does not either. Leaving them is not an
                            // optimisation: writing them would resample at zero
                            // displacement and could round a saturated byte down
                            // off PROTECTED.
                            return current;
                        }
                        let Some(displacement) = warp.displacement(position) else {
                            return current;
                        };
                        let from = (position - displacement * free) / voxel_size;
                        locked_mask.sample(from).clamp(0.0, PROTECTED as f32).round() as u8
                    },
                );
            }

            // **The paint travels with the material too**, by the same
            // displacement and the same `free`, a layer at a time from each
            // one's own lock. From the voxel whose paint belongs there, by the
            // drift, which is not always the nearest; and what it is still out
            // by is the drift the next lock reads.
            if locked.coloured {
                let stray = if locked.drift.any() { STRAY } else { 0 };
                volume.edit_each_layer(|volume, layer| {
                    let locked_rgba = &locked.rgba[layer];
                    let fills = &locked.rgba_fills[layer];
                    volume.edit_paint_where(
                        anchor.lo,
                        anchor.hi,
                        |preview| warp.verdict(skipping, locked, fills, stray, preview),
                        |voxel, position, held, _| {
                            let free = locked.free(voxel);
                            if free <= 0.0 {
                                return held;
                            }
                            let Some(displacement) = warp.displacement(position) else {
                                return held;
                            };
                            let shift = displacement * free;
                            if shift == Vec3::ZERO {
                                return locked_rgba.get(voxel);
                            }
                            let from = (position - shift) / voxel_size;
                            locked_rgba.get(locked.drift.source(from).0)
                        },
                    );
                });
                let mut plan = Plan::default();
                plan.make(
                    anchor.lo,
                    anchor.hi,
                    None,
                    |_| None::<Rgba>,
                    |_| None,
                    |preview| {
                        if locked.drifting.contains(&preview.coord)
                            && warp.displacements(preview.lo, preview.hi).is_some()
                        {
                            BrickVerdict::Whole
                        } else {
                            BrickVerdict::Skip
                        }
                    },
                );
                volume.edit_drift(&mut plan.visits, |voxel| {
                    let position = voxel.as_vec3() * voxel_size;
                    let free = locked.free(voxel);
                    let shift = warp.displacement(position)? * free;
                    if free <= 0.0 {
                        return None;
                    }
                    if shift == Vec3::ZERO {
                        return Some(locked.drift.at(voxel));
                    }
                    // The place the paint belongs is carried by the warp where
                    // it is, and not by the warp here.
                    let off = locked.drift.source((position - shift) / voxel_size).1;
                    let there = position + off * voxel_size;
                    let carried = warp.displacement(there).unwrap_or(Vec3::ZERO) * free;
                    Some(off + (carried - shift) / voxel_size)
                });
            }
        }
    }

    /// The displacement that stands in the volume.
    fn warp(&self, voxel_size: f32) -> Warp<'_> {
        Warp {
            anchors: &self.anchors,
            drag: self.applied,
            inverse_radius: 1.0 / self.brush.radius,
            falloff: self.brush.falloff,
            cap: self.max_drag,
            voxel_size,
        }
    }

    /// Give the paint of the surface it lies on to what this lock brought into
    /// the band from outside it, which came with none.
    ///
    /// A voxel takes its paint from the nearest one and its field from the
    /// eight round the place, so at the band's edge it can be in the band by
    /// seven of them and handed the paint of the one that is out of it and
    /// holds none. That voxel may have been in the band before, so what is new
    /// here is the material and not the place. Left bare, it is drawn inward
    /// by later moves until the clay shows (issue 754).
    ///
    /// Called once a lock, when it is done with and before [`Self::end`] or
    /// the next [`Self::begin`]: a drag that goes on would write over it. The
    /// number of voxels given paint, over every layer.
    pub fn carry_paint(&self, mut volume: Writable<'_>) -> usize {
        let volume: &mut Volume = &mut volume;
        if self.applied == Vec3::ZERO {
            return 0;
        }
        let voxel_size = volume.voxel_size();
        let warp = self.warp(voxel_size);
        let coloured = self.anchors.iter().zip(&self.locked).filter(|(_, locked)| locked.coloured);
        let carried = coloured.map(|(anchor, locked)| {
            volume.carry_paint_where(anchor.lo, anchor.hi, |voxel| {
                let position = voxel.as_vec3() * voxel_size;
                warp.displacement(position).is_some_and(|displacement| {
                    let from = (position - displacement * locked.free(voxel)) / voxel_size;
                    let source = locked.drift.source(from).0;
                    !PaintField::paintable(locked.field.get(source))
                })
            })
        });
        carried.sum()
    }

    /// Release the lock, keeping the buffers for the next gesture.
    pub fn end(&mut self) {
        self.anchors.clear();
        self.applied = Vec3::ZERO;
    }

    /// How far the surface has actually been carried so far, after the gain
    /// and the fold-safe clamp.
    ///
    /// The caller needs this to know when a gesture has used up its allowance
    /// and should re-anchor. It is not the same as the distance the pointer has
    /// travelled -- strength scales it down and [`Brush::max_drag`] caps it.
    pub fn applied(&self) -> Vec3 {
        self.applied
    }

    /// Whether the gesture has reached the furthest it can safely warp in one
    /// lock, so the caller should snapshot again and carry on from there.
    pub fn is_at_the_limit(&self) -> bool {
        self.max_drag > 0.0 && self.applied.length() >= self.max_drag * 0.98
    }
}

/// What [`Brush::max_drag`] is multiplied by while a body carries a mask.
///
/// One half, and it buys back a fold bound rather than being cautious for the
/// sake of it. [`Brush::max_drag`] is derived from the condition that the warp
/// stops being invertible once `drag * max_slope / radius` reaches 1; with a
/// mask the gradient the warp actually applies is that of `w * free`, and
/// `|grad(w * free)| <= |grad w| + |grad free|`. Halving the cap covers the
/// second term exactly when the mask's own gradient is no steeper than the
/// brush's falloff, which holds for any mask painted at a comparable radius
/// and for any blurred one. It does not hold for a mask painted with a much
/// smaller brush, which is why every path that writes the mask writes a
/// FEATHERED edge and never a step -- see [`crate::mask`].
///
/// One bool probe per gesture, not per event: an unmasked body pays nothing and
/// keeps the full cap.
fn mask_drag_scale(volume: &Volume) -> f32 {
    if volume.mask().is_free() { 1.0 } else { 0.5 }
}

/// What one pointer event does to space: every anchor's share of the drag.
/// The field, the mask and the paint are all moved by this one.
struct Warp<'a> {
    anchors: &'a [MoveAnchor],
    drag: Vec3,
    inverse_radius: f32,
    falloff: FalloffCurve,
    cap: f32,
    voxel_size: f32,
}

impl Warp<'_> {
    /// How far what is under `position` is displaced, summed over every mirror,
    /// or `None` when the position is outside every falloff and so is not this
    /// gesture's to write at all.
    ///
    /// The distinction matters: a voxel inside the falloff with the drag back at
    /// zero has a displacement of zero too, and it is precisely those that have to
    /// be rewritten from the locked copy to put the form back.
    #[inline]
    fn displacement(&self, position: Vec3) -> Option<Vec3> {
        let weight = |anchor: &MoveAnchor| {
            self.falloff.weight(position.distance(anchor.origin) * self.inverse_radius)
        };
        // The overwhelmingly common case, and the one the bound on the read box was
        // proved for. Kept separate so symmetry costs nothing when it is off.
        if let [only] = self.anchors {
            let weight = weight(only);
            return (weight > 0.0).then(|| self.drag * weight);
        }

        let mut total = Vec3::ZERO;
        let mut reached = false;
        for anchor in self.anchors {
            let weight = weight(anchor);
            if weight > 0.0 {
                total += anchor.flip * self.drag * weight;
                reached = true;
            }
        }
        // Continuous, so two overlapping brushes crease rather than tear, and it is
        // what keeps the summed reach inside the copies that were taken for it.
        reached.then(|| total.clamp_length_max(self.cap))
    }

    /// The box every displacement in the inclusive voxel box `lo..=hi` lies
    /// in, in voxels and rounded outward by the one further voxel a read's
    /// trilinear cell straddles. `None` when no falloff reaches the box.
    ///
    /// A box rather than a radius. Every anchor's contribution is the drag
    /// scaled by a weight between zero and its largest here, so the total
    /// lies inside the box spanned by those segments -- and the final clamp
    /// to the cap, and what the mask holds back, only shrink it. Direction is
    /// the whole point: the source region is this box swept BACK along the
    /// drag, and at a 20 mm radius that is a couple of bricks against the
    /// hundred an isotropic grow by the same distance would have to look at.
    ///
    /// The falloff never rises with distance, so evaluating it at the box's
    /// nearest point to each anchor bounds it over the whole box.
    ///
    /// The cull is the WEIGHT and not the displacement, for the same reason
    /// the per voxel test is: a drag that has come back to where it started
    /// displaces nothing anywhere, and those voxels are precisely the ones
    /// that have to be rewritten from the locked copy to put the form back.
    fn displacements(&self, lo: IVec3, hi: IVec3) -> Option<(IVec3, IVec3)> {
        // Grown by a voxel so this bounds the per voxel test rather than
        // racing the last bit of its rounding.
        let slack = Vec3::splat(self.voxel_size);
        let box_min = lo.as_vec3() * self.voxel_size - slack;
        let box_max = hi.as_vec3() * self.voxel_size + slack;
        let mut back_min = Vec3::ZERO;
        let mut back_max = Vec3::ZERO;
        let mut reached = false;
        for one in self.anchors {
            let near = one.origin.clamp(box_min, box_max).distance(one.origin);
            let weight = self.falloff.weight(near * self.inverse_radius);
            if weight <= 0.0 {
                continue;
            }
            reached = true;
            let far = one.flip * self.drag * weight;
            back_min += far.min(Vec3::ZERO);
            back_max += far.max(Vec3::ZERO);
        }
        reached.then(|| {
            (
                (back_min / self.voxel_size).floor().as_ivec3() - IVec3::ONE,
                (back_max / self.voxel_size).ceil().as_ivec3() + IVec3::ONE,
            )
        })
    }

    /// Which bricks of an anchor's box this event could change at all, asked
    /// alike for the field, the mask and each layer of the paint, `fills`
    /// being what the lock knows of the grid asked about and `stray` how much
    /// further than the warp it reads. See the docs of
    /// [`MoveStroke`]: the ball misses half the cube, and of what is left the
    /// bricks that already hold one value can only change if the region the
    /// warp pulls them from held something else.
    ///
    /// The value is the one the brick holds NOW (`preview.uniform`) and not
    /// the one it held at the lock. A longer drag before this one may have
    /// brought something in, and then a brick the lock knows as one value is
    /// the very one that has to be written, to take it out again.
    fn verdict<V: Copy + PartialEq>(
        &self,
        skipping: Skipping,
        locked: &Locked,
        fills: &LockedFills<V>,
        stray: i32,
        preview: &BrickPreview<V>,
    ) -> BrickVerdict {
        if skipping == Skipping::Off {
            return BrickVerdict::Whole;
        }
        // Nothing here may be written at all: what was protected at the lock
        // stays where it is for the whole gesture, and so do its protection
        // and its paint.
        if locked.masked && locked.mask_fills.at(preview.coord) == Some(PROTECTED) {
            return BrickVerdict::Skip;
        }
        let Some((back_min, back_max)) = self.displacements(preview.lo, preview.hi) else {
            return BrickVerdict::Skip;
        };
        let Some(value) = preview.uniform else {
            return BrickVerdict::Whole;
        };
        let (back_min, back_max) = (back_min - stray, back_max + stray);
        match fills.reachable_from_elsewhere(preview.lo, preview.hi, back_min, back_max, value) {
            None => BrickVerdict::Skip,
            Some((near_lo, near_hi)) => BrickVerdict::OnlyWithin(near_lo, near_hi),
        }
    }
}
