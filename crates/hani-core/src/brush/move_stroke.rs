// SPDX-License-Identifier: AGPL-3.0-only

//! Move: one gesture, not stamps. [`MoveStroke`] locks the body at the press
//! and warps what it locked by the whole way the hand has gone since.

mod course;
#[cfg(test)]
mod course_tests;
#[cfg(test)]
pub(super) mod probe;
mod store;
mod trace;

use contracts::debug_requires;
use glam::{IVec3, Vec3};

use self::course::{Course, Reach};
use self::store::Store;
use self::trace::{Grids, Past, Survey, Which};
use super::compound::Profile;
use super::{Brush, Flip, Skipping, Symmetry, Writable};
use crate::brick::BrickCoord;
use crate::mask::PROTECTED;
use crate::paint::drift::STRAY;
use crate::paint::field::{BARE, PaintField, bricks_between};
use crate::tally::{self, Part};
use crate::volume::plan::Visit;
use crate::volume::{BrickVerdict, Volume};

/// Fraction of the fold threshold a step of Move is allowed to use.
///
/// A domain warp folds the field back through itself once the displacement
/// changes faster than the distance it is spread over, which happens at
/// `radius / profile.max_slope(..)` exactly. Backing off to three quarters of
/// that keeps the warp comfortably invertible for every cross-section, and
/// buys a property the reads depend on: where a step brings anything from is
/// inside the brush's own ball.
pub(super) const MOVE_DRAG_MARGIN: f32 = 0.75;

/// How far the drag has to change before Move redoes its warp, in voxels.
///
/// An event that has not moved the pointer by a visible amount would repeat a
/// whole pass for an identical result. Below a quarter of a voxel the answer
/// is the same to within the interpolation, so it is skipped. A step that is
/// a whole one is taken however little it adds to the last.
pub(super) const MOVE_SETTLE_VOXELS: f32 = 0.25;

/// What of a step's length is the whole of it, for the rounding of a length
/// clamped to it.
const SHORT_OF_IT: f32 = 0.9999;

/// How far a lock carries, in radii of the brush.
///
/// Only the steps since the last lay are laid, so a longer lock costs a drag
/// nothing more a frame; what grows is the way each voxel is traced back, by
/// the passing of an edge at the most, and the bricks kept from the lock. And
/// a drag is resampled once a lock, so a longer one is the sharper.
const RADII_A_LOCK: f32 = 2.0;

impl Brush {
    /// Furthest one step of Move carries the surface, in world units, on a
    /// lattice of `voxel_size`, with the brush's own curve.
    ///
    /// The displacement is the step times a falloff, so it changes by up to
    /// `step * max_slope / radius` per unit of distance across the brush. Once
    /// that reaches 1 the warp stops being invertible and the field folds back
    /// through itself, which is a crease that no amount of narrow band clamping
    /// catches. [`MOVE_DRAG_MARGIN`] backs off from that threshold, giving half
    /// the radius for the default smooth falloff, three quarters for the linear
    /// one and a quarter for the two steep cubics.
    ///
    /// Steps follow one another, each from where the last one left what was
    /// pressed, and warps that do not fold do not when they are put together.
    pub fn max_drag(&self, voxel_size: f32) -> f32 {
        max_drag(Profile::of(self.falloff), self.radius, voxel_size)
    }
}

/// [`Brush::max_drag`] of a cross-section that need not be a falloff curve.
///
/// A flat middle leaves the slope less of the radius to fall over, so a step
/// may be a small part of a voxel, which costs next to nothing: only the edge
/// going by is worked out ([`Course`]), in as many steps however wide it is.
/// No voxel's width is allowed for in it, though no voxel would come over the
/// next in one step that asked only that: the steps are put together between
/// the voxels, and the next would fold what this one brought too near.
///
/// The dome is upright at the rim, where no step at all would be short enough.
/// So its last voxel is a straight side ([`Reach`]).
#[debug_requires(radius > 0.0 && voxel_size > 0.0, "a brush and a lattice of some size")]
#[debug_ensures(ret > 0.0 && ret < radius.max(voxel_size), "a step carries less than the brush")]
pub(super) fn max_drag(profile: Profile, radius: f32, voxel_size: f32) -> f32 {
    radius * MOVE_DRAG_MARGIN / profile.max_slope(voxel_size / radius)
}

/// A drag of Move, holding the body as it stood when the button went down.
///
/// # One warp, however far the hand has gone
///
/// What carries a surface a long way without folding it is many short warps,
/// each from where the last one left what was pressed ([`Brush::max_drag`]).
/// Laid one after another they cost as many passes over the brush, and each
/// blurs what the last one left: a drag of 18 mm with a flat middle over a mask
/// was up to a hundred of them, and a press after it waited for them all
/// (issue 860). So they are not laid. The way is kept as a row of steps, and
/// what is written of a voxel is what stood at the lock where all the steps
/// together bring it from, sampled once. `move_stroke/course.rs` is that way
/// back; `move_stroke/trace.rs` finds which voxels it is asked of.
///
/// **The field, the mask, the paint and its drift all come from one place**,
/// so none can come apart from another.
///
/// **What hangs on the way alone.** Every voxel is written from the lock and
/// not from what the last event left, so a drag ends the same to the bit in
/// however many events and frames it came, and a voxel that a longer drag
/// moved is put back by a shorter one. An event writes only what the steps
/// that are new since the last one reach: the others bring what the rest come
/// from, to the bit, from where they did.
///
/// **What is owed waits.** [`MoveStroke::pull_to`] only adds to the way, and
/// [`MoveStroke::lay`] writes what has been added, all in one pass, so a frame
/// lays once whatever came in since the last.
///
/// # When it locks again
///
/// After [`RADII_A_LOCK`], at a step that hangs on the way alone. A lock costs
/// no copy: the bricks are shared until the drag writes them
/// (`move_stroke/store.rs`), and are taken as the brush comes to them.
///
/// # The mask
///
/// It holds back a share of every step, and it goes with the material. So the
/// share is asked of the mask where the material came from, which is the same
/// for all of its way: what was protected stays where it is, whatever is
/// dragged up against it. Asked of the lattice at each step instead, material
/// would be let go or caught as it passed under a mask that had moved on.
///
/// # Symmetry
///
/// Each copy of the brush has a way of its own, and every voxel is carried by
/// all that reach it, summed. One after another instead, each would rewrite
/// what the last one wrote wherever two of them overlap near a mirror plane.
/// The sum of a step is held to what one of them carries.
#[derive(Default)]
pub struct MoveStroke {
    /// Every copy of the brush, its own place first.
    flips: Vec<Flip>,
    /// Locked with the drag, so that a slider moved meanwhile changes nothing
    /// of it.
    brush: Brush,
    /// The furthest a step goes, in world units.
    step: f32,
    /// Steps a lock carries.
    steps: usize,
    /// Where each whole step since the lock began, and where the last ended,
    /// in world units. Empty when nothing is dragged.
    way: Vec<Vec3>,
    /// The step after those, which is not a whole one, or not yet.
    last: Vec3,
    /// The first step that is not laid as it stands, counted from one. `None`
    /// with nothing owed.
    owed: Option<usize>,
    /// What is laid of this lock.
    course: Course,
    store: Store,
    /// How many voxels the locks before this one gave paint.
    painted: usize,
}

impl MoveStroke {
    pub fn new() -> Self {
        Self::default()
    }

    /// True while something is held and dragged.
    #[inline]
    pub fn is_active(&self) -> bool {
        !self.way.is_empty()
    }

    /// Lock the body around `at`, once for each copy that `symmetry` makes of
    /// the brush about `centre`.
    ///
    /// The body comes through the door ([`BrushScratch::settle`]), so what is
    /// locked is not a field a frame of Smooth has yet to finish.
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
        self.begin_shaped(volume, brush, Profile::of(brush.falloff), at, symmetry, centre);
    }

    /// [`MoveStroke::begin`] with a cross-section that is more than the
    /// brush's own falloff curve: one with a flat middle, which is carried
    /// whole.
    pub fn begin_shaped(
        &mut self,
        mut volume: Writable<'_>,
        brush: &Brush,
        profile: Profile,
        at: Vec3,
        symmetry: Symmetry,
        centre: Vec3,
    ) {
        self.finish(&mut volume);
        if brush.radius <= 0.0 || brush.strength <= 0.0 {
            return;
        }
        let voxel_size = volume.voxel_size();
        self.brush = *brush;
        self.step = max_drag(profile, brush.radius, voxel_size) * mask_drag_scale(&volume);
        self.steps = (RADII_A_LOCK * brush.radius / self.step).ceil() as usize;
        self.flips = symmetry.twins(centre).iter().copied().collect();
        self.way.push(at);
        self.course.reach = Reach {
            radius: brush.radius / voxel_size,
            step: self.step / voxel_size,
            slope: profile.slope(),
            steepest: profile.max_slope(voxel_size / brush.radius) * voxel_size / brush.radius,
        };
        self.store = Store::of(&volume);
    }

    /// Take what is held to `to`, and write it: [`MoveStroke::pull_to`] and
    /// [`MoveStroke::lay`] until nothing is owed.
    pub fn drag_to(&mut self, volume: Writable<'_>, to: Vec3, pressure: f32) {
        self.drag_to_where(volume, to, pressure, Skipping::On);
    }

    /// [`MoveStroke::drag_to`], with the option of writing every voxel that
    /// the drag reaches whether it can change or not.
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
        self.pull_to(to, pressure, volume.voxel_size());
        while self.is_behind() {
            self.lay_a_lock(&mut volume, skipping);
        }
    }

    /// Take what is held to `to`, or as much of the way as the strength and
    /// the pressure leave it, without writing it yet.
    ///
    /// Always in steps from where the last whole one ended, so that where a
    /// straight pull ends does not hang on how many events it came in.
    pub fn pull_to(&mut self, to: Vec3, pressure: f32, voxel_size: f32) {
        let from = self.way.len();
        while let Some(&at) = self.way.last() {
            let Some(drag) = self.drag_between(at, to, pressure) else {
                return;
            };
            if drag.length() >= self.step * SHORT_OF_IT {
                self.way.push(at + drag);
                continue;
            }
            let whole = self.way.len() > from;
            if whole || drag.distance(self.last) >= voxel_size * MOVE_SETTLE_VOXELS {
                self.last = drag;
                self.owed = Some(self.owed.map_or(from, |owed| owed.min(from)));
            }
            return;
        }
    }

    /// Whether some of the way is not written yet.
    #[inline]
    pub fn is_behind(&self) -> bool {
        self.owed.is_some()
    }

    /// Write what is owed of the way, or as much of it as one lock carries:
    /// one pass, which [`MoveStroke::is_behind`] says whether another follows.
    pub fn lay(&mut self, mut volume: Writable<'_>) {
        self.lay_a_lock(&mut volume, Skipping::On);
    }

    /// Where what was pressed is now, with what is owed laid. `None` with
    /// nothing held.
    pub fn holds(&self) -> Option<Vec3> {
        self.way.last().map(|&at| at + self.last)
    }

    /// Write what is owed, and let go: in the stroke it was dragged in, whose
    /// undo entry holds what this writes. How many voxels were given paint,
    /// over every layer and all of the drag ([`MoveStroke::carry_paint`]).
    pub fn end(&mut self, mut volume: Writable<'_>) -> usize {
        self.finish(&mut volume)
    }

    fn finish(&mut self, volume: &mut Volume) -> usize {
        while self.is_behind() {
            self.lay_a_lock(volume, Skipping::On);
        }
        self.close(volume);
        // The bricks with it, which are otherwise no body's own to write.
        self.store = Store::default();
        self.way.clear();
        self.last = Vec3::ZERO;
        std::mem::take(&mut self.painted)
    }

    fn lay_a_lock(&mut self, volume: &mut Volume, skipping: Skipping) {
        let Some(owed) = self.owed.take() else {
            return;
        };
        let voxel_size = volume.voxel_size();
        // Only the whole steps of a lock that is used up: what comes after
        // them is the next one's, whichever event brings it.
        let used_up = self.way.len() > self.steps;
        let whole = &self.way[..self.way.len().min(self.steps + 1)];
        let end = (!used_up).then(|| whole[whole.len() - 1] + self.last);
        self.course.ways = self
            .flips
            .iter()
            .map(|flip| whole.iter().copied().chain(end).map(|at| flip.point(at) / voxel_size))
            .map(Iterator::collect)
            .collect();
        let from = if skipping == Skipping::Off { 1 } else { owed };
        self.write(volume, from, skipping);
        if used_up {
            self.close(volume);
            self.store = Store::of(volume);
            self.way.drain(..self.steps);
            self.owed = (self.way.len() > 1 || self.last != Vec3::ZERO).then_some(1);
        }
    }

    /// The bricks that the steps from `from` on reach, of each copy, as the
    /// box of their voxels.
    fn boxes(&self, from: usize) -> Vec<(IVec3, IVec3)> {
        let radius = self.course.reach.radius;
        let each = self.course.ways.iter().map(|way| {
            let (lo, hi) = way[from - 1..self.course.steps()]
                .iter()
                .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), at| {
                    (lo.min(*at), hi.max(*at))
                });
            let brick = |at: Vec3| BrickCoord::containing(at.floor().as_ivec3());
            (brick(lo - radius).origin(), brick(hi + radius + 1.0).max_voxel())
        });
        each.collect()
    }

    /// Write the way as it stands, where the steps from `from` on reach.
    fn write(&mut self, volume: &mut Volume, from: usize, skipping: Skipping) {
        #[cfg(test)]
        probe::lap(0);
        let boxes = self.boxes(from);
        let found = {
            let _scanning = tally::during(Part::Scanning);
            // Where a voxel comes from is within a step of the brush, and what
            // is read there within the reach of a paint's drift.
            let margin = self.course.reach.step.ceil() as i32 + STRAY + 2;
            let mut coords: Vec<_> = boxes
                .iter()
                .flat_map(|&(lo, hi)| {
                    let (lo, hi) = (lo - margin, hi + margin);
                    bricks_between(BrickCoord::containing(lo).0, BrickCoord::containing(hi).0)
                })
                .collect();
            coords.sort_unstable_by_key(|coord| coord.0.to_array());
            coords.dedup();
            self.store.load(volume, &coords);
            let grids = Grids::kept(&self.store);
            self.survey(volume, from, grids, skipping, 0).find(&boxes)
        };
        #[cfg(test)]
        probe::lap(1);
        let store = &self.store;
        for (owner, &(lo, hi)) in boxes.iter().enumerate() {
            let decide = |which, coord| match found.of(owner, coord) {
                Some(brick) if brick.writes(which) => BrickVerdict::Whole,
                _ => BrickVerdict::Skip,
            };
            let leave = |which, coord, lines: &mut _| {
                if let Some(brick) = found.of(owner, coord) {
                    brick.leave(which, lines);
                }
            };
            // Through the doors that record, all of it: a grid written past
            // them is one that undo cannot put back (issue 424). The mask of
            // the body is not asked, here or below, but the lock's: what is
            // protected now has been moved by this drag.
            volume.edit_voxels_leaving(
                lo,
                hi,
                false,
                |preview| decide(Which::FIELD, preview.coord),
                |coord, _, lines| leave(Which::FIELD, coord, lines),
                |voxel, _, value, _| {
                    found.source(voxel).map_or(value, |from| store.field.sample(from, |held| held))
                },
            );
            if store.is_masked() {
                volume.edit_mask_leaving(
                    lo,
                    hi,
                    None,
                    |preview| decide(Which::MASK, preview.coord),
                    Some(&|coord, _, lines| leave(Which::MASK, coord, lines)),
                    |voxel, _, held| {
                        found.source(voxel).map_or(held, |from| {
                            store.protection(from).clamp(0.0, f32::from(PROTECTED)).round() as u8
                        })
                    },
                );
            }
            let Some(paint) = &store.paint else {
                continue;
            };
            volume.edit_each_layer(|volume, index| {
                let Some(place) = paint.layers.iter().position(|(layer, _)| *layer == index) else {
                    return;
                };
                let (which, layer) = (Which::layer(place), &paint.layers[place].1);
                volume.edit_paint_leaving(
                    lo,
                    hi,
                    |preview| decide(which, preview.coord),
                    Some(&|coord, _, lines| leave(which, coord, lines)),
                    |voxel, _, held, _| match found.source(voxel) {
                        None => held,
                        Some(from) if from == voxel.as_vec3() => layer.at(voxel),
                        // Copied and never blended, from the voxel whose paint
                        // belongs there. See `paint/drift.rs`.
                        Some(from) => {
                            let from = paint.source(from).0;
                            // Out of the band a voxel keeps what it held as it
                            // left it, which hangs on the events it came in.
                            // Bare, it is given paint as the lock ends.
                            let has = PaintField::paintable(store.field.at(from));
                            if has { layer.at(from) } else { BARE }
                        }
                    },
                );
            });
        }
    }

    fn past(&self) -> Past<'_> {
        Past { course: &self.course, kept: &self.store }
    }

    fn survey<'a>(
        &'a self,
        volume: &'a Volume,
        until: usize,
        grids: Grids,
        skipping: Skipping,
        margin: i32,
    ) -> Survey<'a> {
        let layers = volume.layer_fields();
        Survey { past: self.past(), volume, layers, until, grids, skipping, margin }
    }

    /// What is done once a lock, when nothing more is laid of it: give paint
    /// to what came with none, and write what the paint is out by.
    fn close(&mut self, volume: &mut Volume) {
        if self.course.steps() > 0 && self.store.paint.is_some() {
            self.painted += self.carry_paint(volume);
            self.leave_the_drift(volume);
        }
        self.course.ways.clear();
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
    fn carry_paint(&self, volume: &mut Volume) -> usize {
        let past = self.past();
        let Some(paint) = &self.store.paint else {
            return 0;
        };
        let from_outside = |voxel: IVec3| {
            past.of(voxel.as_vec3(), 1).is_some_and(|from| {
                !PaintField::paintable(self.store.field.at(paint.source(from.at).0))
            })
        };
        let boxes = self.boxes(1);
        boxes.iter().map(|&(lo, hi)| volume.carry_paint_where(lo, hi, from_outside)).sum()
    }

    /// Write what the paint of each voxel is out by, now that nothing more is
    /// laid of this lock: the next is all that reads it. See
    /// [`crate::paint::drift`].
    fn leave_the_drift(&self, volume: &mut Volume) {
        let Some(paint) = &self.store.paint else {
            return;
        };
        // As far round a change of paint as another drag may look for it.
        let grids = Grids::layers(&self.store);
        let found = self.survey(volume, 1, grids, Skipping::On, STRAY + 1).find(&self.boxes(1));
        let mut visits: Vec<_> = found
            .coords()
            .map(|coord| Visit { coord, lo: coord.origin(), hi: coord.max_voxel(), state: () })
            .collect();
        let (past, steps) = (self.past(), self.course.steps());
        volume.edit_drift(&mut visits, |voxel| {
            found.source(voxel)?;
            let at = voxel.as_vec3();
            let from = past.of(at, 1)?;
            if from.at == at {
                return None;
            }
            // Where the paint belongs is carried by the drag from where it is
            // itself, and not as what is at the voxel is.
            let off = paint.source(from.at).1;
            let back = past.course.back(at + off, from.free, steps);
            Some(off + (from.at + off - back))
        });
    }

    /// The step that takes what is held from `from` toward `to`, after the
    /// gain and no longer than what cannot fold. `None` for no number.
    fn drag_between(&self, from: Vec3, to: Vec3, pressure: f32) -> Option<Vec3> {
        let way = to - from;
        let far = way.length();
        let share = if far > 0.0 { self.carried(far, pressure) / far } else { 0.0 };
        let drag = (way * share).clamp_length_max(self.step);
        drag.is_finite().then_some(drag)
    }

    /// How far a pointer `far` away takes the material, in as many steps as it
    /// is.
    ///
    /// Within one step it is the gain's share of the way. Past one, every step
    /// but the last goes as far as it can and the next takes its share of what
    /// is left, so what the pull falls short by is what it falls short by in
    /// the last: a step over the gain, less a step.
    fn carried(&self, far: f32, pressure: f32) -> f32 {
        let gain = super::gain(self.brush.strength, pressure);
        if far * gain <= self.step { far * gain } else { far - self.step * (1.0 / gain - 1.0) }
    }

    #[cfg(test)]
    pub(super) fn longest_step(&self) -> f32 {
        self.step
    }

    /// Where each copy of the brush is and the turn or reflection it gives the
    /// drag, in order: what a test holds to the twins of the old loop.
    #[cfg(test)]
    pub(super) fn anchor_places(&self) -> Vec<(Vec3, glam::Mat3)> {
        self.flips.iter().map(|flip| (flip.point(self.way[0]), flip.linear)).collect()
    }
}

/// What [`Brush::max_drag`] is multiplied by while a body carries a mask.
///
/// One half, and it buys back a fold bound rather than being cautious for the
/// sake of it. [`Brush::max_drag`] is derived from the condition that the warp
/// stops being invertible once `drag * max_slope / radius` reaches 1; with a
/// mask the gradient the warp actually applies is that of `w * free`, and
/// `|grad(w * free)| <= |grad w| + |grad free|`. Halving the cap covers the
/// second term when the mask's own gradient is no steeper than the brush's
/// falloff: a mask painted at a comparable radius with the same
/// cross-section, or a blurred one.
///
/// **It does not cover a steeper mask, and nothing here looks for one.** One
/// painted with a much smaller brush is steeper, and so, at the same radius,
/// is one painted with a wider flat middle than Move's: flat to 0.95 it falls
/// over a twentieth of the radius, which for a brush of 12 voxels is under
/// one. A step of Move's smooth curve carries 3 voxels there over a mask, so
/// across that edge the bound is broken three times over and the surface can
/// fold. Every path that writes the mask feathers its edge ([`crate::mask`]),
/// which makes the fall a voxel wide at the least and does not make it wide
/// enough for this.
///
/// One bool probe per gesture, not per event: an unmasked body pays nothing and
/// keeps the full cap.
fn mask_drag_scale(volume: &Volume) -> f32 {
    if volume.mask().is_free() { 1.0 } else { 0.5 }
}
