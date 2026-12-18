// SPDX-License-Identifier: AGPL-3.0-only

//! Brushes: falloff weighted modification of the distance field.
//!
//! Every brush reads from a snapshot of the affected box taken before any
//! writing starts, so each voxel sees the same starting field and the result
//! does not depend on which voxel happened to be visited first. See
//! [`crate::region`].
//!
//! # Working in an implicit field
//!
//! A mesh sculptor moves vertices. There are no vertices here, so each brush is
//! whatever operation on the distance field produces the same visible effect.
//! They fall into two groups.
//!
//! Three of them blend the value toward a target, which is inherently stable
//! because the target is itself a legal distance:
//!
//! - Smooth blends toward the average of the neighbouring values.
//! - Flatten blends toward the tangent plane under the cursor.
//! - Clay blends toward a plane held slightly outside the surface, kept to the
//!   direction that adds material, which is how clay is actually built up.
//!
//! Four of them move material, and those have to be handled with more care.
//! Inflate offsets the whole level set, which moves every point of the surface
//! along its own normal, and is the natural operation on a distance field.
//! Draw, pinch and move instead resample the field from a shifted position:
//! draw reads from behind along the stroke normal, which slides the patch
//! outward, pinch reads from slightly nearer the brush axis, which squeezes a
//! ridge into a crease, and move reads from behind along the drag, which pulls
//! the patch after the pointer.
//!
//! Move is the odd one out in a second way: it is the only brush whose unit of
//! work is a whole gesture rather than a stamp. See [`MoveStroke`].
//!
//! Draw and pinch were both first written the obvious way, as a value the
//! brush adds or amplifies, and both had to be rewritten. Anything that
//! multiplies a displacement by the local gradient, or that amplifies the
//! difference from a local average, has gain above one somewhere and turns its
//! own rounding error into visible crust over the course of a stroke. Warping
//! where the field is read from cannot introduce detail that was not there.
//! Move was written that way from the start for the same reason.
//!
//! # Reading outside the box being written
//!
//! The brushes that warp the domain read the field from somewhere other than
//! the voxel they are writing, so the box that is snapshotted is not the box
//! that is edited. [`Brush::read_reach`] is how far past the radius the reads
//! can go, and it is what separates the two boxes.
//!
//! Getting that wrong fails silently. [`FieldRegion::get`] clamps a read
//! outside the stored box to its edge rather than panicking, so a read that
//! overshoots smears the rim value across the brush instead of crashing, and
//! every value it produces is still legally inside the narrow band. Nothing
//! but looking at the model catches it.
//!
//! None of these preserve the eikonal property: after many overlapping stamps
//! the gradient magnitude drifts from 1 and the surface moves slightly less per
//! stamp than the nominal displacement. Clamping to the narrow band bounds the
//! drift, and [`MAX_STAMP_VOXELS`] keeps any single stamp small enough that the
//! field stays well formed. A renormalisation pass belongs with the GPU
//! rewrite, not here.

use contracts::debug_requires;
use glam::{IVec3, Vec3};

use crate::brick::{INSIDE, OUTSIDE};
use crate::mask::PROTECTED;
use crate::pattern::{Pattern, Prepared};
use crate::region::FieldRegion;
use crate::volume::{BrickPreview, BrickVerdict, Volume};

pub mod alpha;
// Where a stroke that builds up holds its plane. See `brush/build_up.rs`.
mod build_up;
pub mod compound;
// How far a smooth reaches. See `brush/reach.rs`.
pub mod reach;
// A brush's arithmetic, a run of voxels at a time. See `brush/runs.rs`.
mod runs;
pub mod stamp;
// What a brush is drawn with and along: the surface pattern, the path between
// two pointer events, and the symmetry a body keeps. They were in the crate's
// root until 2026-12-15.
pub mod pattern;
pub mod stroke;
pub mod symmetry_frames;
// How a brush's weight falls off from its centre.
mod falloff;
#[cfg(test)]
mod falloff_tests;
// What a brush does, and which way.
mod kind;
#[cfg(test)]
mod kind_tests;
// Move: one gesture, not stamps.
mod move_stroke;

pub use falloff::FalloffCurve;
pub use kind::{BrushDirection, BrushKind};
pub use move_stroke::MoveStroke;
pub use symmetry_frames::{Flip, MirrorAxis, Symmetry, SymmetryFrame};
// The mask's operation is its stroke's.
pub use crate::mask::stroke::MaskOp;

/// How far outside the surface the clay plane sits, as a fraction of radius,
/// at full strength and full pressure.
///
/// Zero would make clay identical to flatten. Too large and it stops following
/// the form and just deposits a slab.
///
/// A stroke that builds up holds the plane this times the strength and the
/// pressure off the surface, and never more than [`MAX_STAMP_VOXELS`] off it,
/// so that the strength sets how fast clay builds and no strength runs away.
/// A stroke that lays one layer holds it here whatever the strength. See
/// `brush/build_up.rs`.
const CLAY_OFFSET: f32 = 0.35;

/// Most a single stamp may move the surface, in voxels.
///
/// This one is load bearing. The field only carries a real distance inside the
/// narrow band, so a stamp that displaces further than about a voxel saturates
/// everything it touches, and the next stamp has no usable field left to read.
/// The result is a crust of aliased spikes rather than a smooth push, and every
/// value in it is still legally inside the band, so nothing but looking at it
/// catches the problem.
///
/// Strokes get their reach from laying down many small stamps, not from one
/// big one, which is also what makes stroke interpolation worth having.
///
/// Clay, and every brush that levels to a plane held off the surface, keeps
/// to it too: its plane is held no further off than this, so a stamp lifts
/// the middle no further. Until issue 179 nothing held it, and a stroke of
/// clay that built up ran away. See `brush/build_up.rs`.
const MAX_STAMP_VOXELS: f32 = 1.0;

/// Displacement per stamp as a fraction of the brush radius, before the cap.
///
/// Only small brushes ever fall below the cap, which is the point: a brush one
/// voxel across should not shove the surface a whole voxel per stamp.
const STAMP_FRACTION_OF_RADIUS: f32 = 0.25;

/// How far pinch drags the field toward the brush axis per stamp, in voxels.
///
/// Kept under one voxel so the warped read stays inside the snapshot's padding.
const PINCH_PULL_VOXELS: f32 = 0.85;

/// Rotate a surface normal by a lean, giving the direction a tilted stylus is
/// pushing in.
///
/// `lean` is a world space vector whose length is the tilt angle in radians and
/// whose direction is the way the pen is leaning. Only the part of it lying in
/// the surface's tangent plane can steer anything: a lean straight into or out
/// of the surface would just be asking the brush to push harder, which is what
/// pressure is for.
///
/// Every brush reads the stamp normal, so tilting it steers all of them at
/// once. Draw pushes clay sideways, the clay and flatten planes tip over so a
/// surface can be flattened at an angle, and pinch's axis leans with the pen.
///
/// The application no longer hands a brush that levels a leaned normal
/// (`hani-app/src/app/pen_strokes.rs`): a plane tipped about every stamp's
/// own centre is a row of wedges, and in a stroke that builds up each is set
/// down on the last one's face and tipped again.
///
/// An upright pen returns the normal unchanged, so nothing about the existing
/// behaviour depends on a tablet being present.
pub fn lean_normal(normal: Vec3, lean: Vec3) -> Vec3 {
    let angle = lean.length();
    if angle < 1.0e-5 {
        return normal;
    }
    let Some(direction) = lean.try_normalize() else {
        return normal;
    };
    let Some(tangential) = (direction - normal * direction.dot(normal)).try_normalize() else {
        // Leaning exactly along the normal steers nothing.
        return normal;
    };
    (normal * angle.cos() + tangential * angle.sin()).normalize_or(normal)
}

/// One application of a brush at a point.
#[derive(Debug, Clone, Copy)]
pub struct Stamp {
    /// Where the brush is centred, in world space.
    pub centre: Vec3,
    /// Outward surface normal at that point, used by the directional brushes
    /// and by the flatten and clay planes.
    pub normal: Vec3,
    /// Stylus pressure from 0 to 1, scaling strength. Defaults to 1, which is
    /// what a mouse always reports.
    pub pressure: f32,
    /// Which way the stroke is travelling, in world space, read by the
    /// patterns that comb. A zero vector means "not known": the patterns cope
    /// by picking any direction across the surface. They normalise it, so its
    /// length does not matter.
    pub tangent: Vec3,
    pub direction: BrushDirection,
}

impl Stamp {
    pub fn new(centre: Vec3, normal: Vec3, direction: BrushDirection) -> Self {
        Self { centre, normal, pressure: 1.0, tangent: Vec3::ZERO, direction }
    }

    pub fn with_pressure(mut self, pressure: f32) -> Self {
        self.pressure = pressure.clamp(0.0, 1.0);
        self
    }

    /// Set the stroke's direction of travel, which is what combs a hair
    /// pattern along the drag. See [`Stamp::tangent`].
    pub fn with_tangent(mut self, tangent: Vec3) -> Self {
        self.tangent = tangent;
        self
    }
}

/// Whether a stamp may leave out the bricks it can prove it would not change.
///
/// Two spellings of one operation, which is the shape that goes quietly wrong,
/// so they are pinned against each other by a test rather than trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Skipping {
    On,
    Off,
}

/// Reusable working memory for stamping.
///
/// Holding one across a stroke is what keeps sculpting out of the allocator.
#[derive(Debug, Default)]
pub struct BrushScratch {
    pub(crate) region: FieldRegion,
    /// The smoothed copy a Smooth stamp moves the surface toward. See
    /// `brush/reach.rs`.
    reach: reach::ReachScratch,
}

impl BrushScratch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the wider move of Smooth's stamps waits for
    /// [`BrushScratch::finish_frame`], to be made once for all of a frame's
    /// stamps, or is made by each stamp, as it is unless this is asked for.
    /// See `brush/reach/frame.rs`.
    pub fn smooth_by_frames(&mut self, on: bool) {
        self.reach.frame.on = on;
    }

    /// The end of a frame: the wider move of Smooth's stamps since the last
    /// call, made once. Nothing if none waits, or if the field has been
    /// written since by something other than those stamps.
    pub fn finish_frame(&mut self, volume: &mut Volume) {
        self.reach.finish_frame(volume, &mut self.region);
    }

    /// Whether a frame is open: a stamp of Smooth laid since the last
    /// [`BrushScratch::finish_frame`]. A caller that ends its frames ends
    /// one that is open on every way out of a frame and of a stroke.
    pub fn frame_open(&self) -> bool {
        self.reach.frame.is_open()
    }
}

/// A configured brush.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Brush {
    pub kind: BrushKind,
    /// Radius of influence in world units.
    pub radius: f32,
    /// How hard one stamp bites. Keep well below 1: a stroke lays down many
    /// overlapping stamps, so this is per stamp and not per stroke.
    pub strength: f32,
    pub falloff: FalloffCurve,
    /// A surface pattern multiplied into the weight. See [`crate::pattern`]:
    /// it modifies whichever brush is selected rather than being a brush of
    /// its own.
    pub pattern: Pattern,
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            kind: BrushKind::Draw,
            radius: 3.0,
            strength: 0.15,
            falloff: FalloffCurve::Smooth,
            pattern: Pattern::default(),
        }
    }
}

impl Brush {
    /// Spacing between stamps along a stroke, in world units.
    ///
    /// A quarter of the radius keeps consecutive stamps heavily overlapped, so
    /// a fast drag leaves a continuous cut instead of a dotted trail. Never
    /// smaller than a voxel, or a slow drag would stamp the same voxels over
    /// and over for no visible gain.
    ///
    /// Move does not use this: a gesture is one locked warp recomputed per
    /// pointer event, not a trail of stamps. See [`MoveStroke`].
    pub fn spacing(&self, voxel_size: f32) -> f32 {
        (self.radius * 0.25).max(voxel_size)
    }

    /// Apply one stamp, plus its mirrors when symmetry is on.
    ///
    /// `centre` is the point the enabled mirror planes pass through. See
    /// [`Symmetry`] for why it is threaded through as a parameter and why every
    /// caller passes the lattice origin today.
    #[debug_requires(self.kind.stamps(), "Move is a MoveStroke and Paint a PaintStroke, not stamps")]
    pub fn apply_symmetric(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        symmetry: Symmetry,
        centre: Vec3,
        scratch: &mut BrushScratch,
    ) {
        self.apply(volume, stamp, scratch);
        if symmetry.is_off() {
            return;
        }
        let mut twins = [*stamp; Symmetry::MAX_MIRRORS];
        let count = symmetry.mirrors(stamp, centre, &mut twins);
        for twin in &twins[..count] {
            self.apply(volume, twin, scratch);
        }
    }

    /// How far past its own radius one stamp reads the field, in world units.
    ///
    /// The brushes that warp the domain resample from `position - shift`
    /// rather than reading the voxel they are writing, and nothing about the
    /// radius covers that shift. This is the bound on it: the shift is the
    /// per-stamp displacement scaled by a weight that never exceeds `gain`, so
    /// `gain * displacement` bounds it whatever the falloff curve does in
    /// between.
    ///
    /// Deliberately a crude bound rather than a tight one. The tight bound
    /// depends on the maximum slope of the falloff curve, on
    /// [`STAMP_FRACTION_OF_RADIUS`] and on the snapshot's padding all at once,
    /// and a bound that three unrelated constants have to agree on is a bound
    /// that breaks the first time one of them moves. This one costs at most a
    /// voxel of extra snapshot and cannot break that way.
    ///
    /// Move is absent because it never reaches this code: [`MoveStroke`] works
    /// out its own boxes, and the cap on its drag is what lets the box it reads
    /// and the box it writes be the same one.
    ///
    /// The value brushes read only the voxel they write, or its immediate
    /// neighbours, which the snapshot's padding already covers.
    /// Whether this brush reads the field anywhere other than the voxel it is
    /// writing, and therefore needs a snapshot taken before the edit.
    ///
    /// Three of the seven do: draw and pinch resample through
    /// [`FieldRegion::sample`], and smooth averages its neighbours. The rest
    /// compute a new value from the old one and a plane, and never look at the
    /// copy at all.
    ///
    /// Taking the snapshot regardless was costing them a great deal. It is a
    /// straight copy of the read box, which at an 80 voxel radius is 15.9 MB,
    /// measured at **0.95 ms of Clay's 2.21 ms total** -- forty five percent of
    /// the brush's cost spent copying memory nothing would read.
    ///
    /// `reads_the_field_elsewhere_is_honest` pins this against drift: it runs
    /// every brush that answers `false` against a deliberately poisoned region
    /// and requires an identical field, so adding a `region` read to one of
    /// them without updating this fails loudly rather than silently sampling
    /// stale data.
    fn reads_the_field(&self) -> bool {
        match self.kind {
            BrushKind::Draw | BrushKind::Pinch | BrushKind::Smooth => true,
            // Move and Paint never reach this path: Move is a gesture of its
            // own (`MoveStroke`), and Paint has no field work.
            BrushKind::Clay
            | BrushKind::Flatten
            | BrushKind::Inflate
            | BrushKind::Move
            | BrushKind::Paint => false,
        }
    }

    fn read_reach(&self, voxel_size: f32, gain: f32, displacement: f32) -> f32 {
        let voxels = match self.kind {
            BrushKind::Draw => gain * displacement,
            BrushKind::Pinch => gain * PINCH_PULL_VOXELS,
            BrushKind::Move
            | BrushKind::Clay
            | BrushKind::Smooth
            | BrushKind::Inflate
            | BrushKind::Flatten
            | BrushKind::Paint => 0.0,
        };
        voxels * voxel_size
    }

    /// Whether one stamp provably leaves a region alone, given that the region
    /// and everything the stamp can read around it already hold the single
    /// value `value` at every voxel.
    ///
    /// This is what lets a large brush ignore the deep interior and the far
    /// exterior, which between them are most of its box: a 20 mm brush at a
    /// quarter millimetre voxel spans four million voxels and only a shell a
    /// few voxels thick around the surface carries anything it can act on.
    ///
    /// It is a claim about the arithmetic in [`Brush::apply`] and it has to
    /// stay true of it. `every_brush_skips_only_what_it_would_not_have_changed`
    /// runs every brush both ways and compares the field bit for bit, so a
    /// wrong answer here fails a test rather than showing up as a quiet dent in
    /// somebody's model.
    fn leaves_constant_alone(&self, value: f32, direction: BrushDirection) -> bool {
        // A floor rather than a necessity. Every brush below that answers yes
        // would in fact leave any constant alone, saturated or not, and a
        // uniform brick part way through the band can exist -- a tile that an
        // edit clipped but never reached is put back exactly as it was. But a
        // constant mid band value means a flat patch of real surface, which is
        // where a brush is supposed to be doing something, and a claim that
        // holds only for the two ends of the band is a much easier one for the
        // next brush to keep. Removing this line does not break anything
        // today; keeping it means it cannot.
        if value != INSIDE && value != OUTSIDE {
            return false;
        }
        match self.kind {
            // Resampling a constant field gives the constant back, whatever the
            // weight and wherever it reads from, provided everything it can
            // read is covered by the halo -- which is what `apply` declares.
            BrushKind::Draw | BrushKind::Pinch | BrushKind::Move => true,
            // The mean of six equal values is that value, so the blend has
            // nothing to blend toward.
            BrushKind::Smooth => true,
            // Writes nothing to the field anywhere, so it leaves every constant
            // alone. Never asked: `stamp` returns before the planner runs.
            BrushKind::Paint => true,
            // Adding a constant offset lands back on the clamp it started at,
            // but only in the direction the clamp is already holding: inflating
            // outward cannot make solid interior any more solid, and carving
            // cannot make empty space any emptier.
            BrushKind::Inflate => match direction {
                BrushDirection::Add => value == INSIDE,
                BrushDirection::Subtract => value == OUTSIDE,
            },
            // Both blend toward a plane, and the plane's own value varies
            // across the region. Far enough behind it the blend does clamp
            // straight back, but proving that needs the region's box and the
            // plane together, and neither of them is the expensive case: these
            // two are the cheapest brushes there are. They get the radius
            // culling and nothing more.
            BrushKind::Clay | BrushKind::Flatten => false,
        }
    }

    /// Apply one stamp.
    ///
    /// Work is proportional to the brush volume, never to the size of the
    /// model.
    #[debug_requires(self.kind.stamps(), "Move is a MoveStroke and Paint a PaintStroke, not stamps")]
    pub fn apply(&self, volume: &mut Volume, stamp: &Stamp, scratch: &mut BrushScratch) {
        self.stamp(volume, stamp, scratch, Skipping::On);
    }

    /// One stamp, with the option of visiting every brick of the box whether it
    /// can change or not.
    ///
    /// The two are meant to produce identical fields and identical undo
    /// entries, and `skipping_leaves_the_same_field_and_the_same_undo_entry`
    /// is what holds them to it. Nothing outside that test asks for
    /// [`Skipping::Off`]: it exists so the optimisation has something honest to
    /// be compared against.
    fn stamp(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        scratch: &mut BrushScratch,
        skipping: Skipping,
    ) {
        if self.radius <= 0.0 || self.strength <= 0.0 || stamp.pressure <= 0.0 {
            return;
        }
        // A frame's kept stamps of Smooth have their wider move made before
        // any other stamp writes the field (Shift let go of in a frame), and
        // when a group of them is full: the stamp is then the first of a
        // frame, made whole. See `brush/reach/frame.rs`.
        let kept = self.kind == BrushKind::Smooth && scratch.reach.frame.on;
        if !(kept && scratch.reach.frame.begun && !scratch.reach.frame.full()) {
            scratch.finish_frame(volume);
        }
        // A stamp of Smooth, whose writes the copy outlives.
        scratch.reach.smoothing = self.kind == BrushKind::Smooth;

        // Move is a gesture and not a stamp, and its path is `MoveStroke`;
        // Paint has no field work, and its stroke is the caller's to lay. The
        // public doors require a brush that stamps; this is what the release
        // build does if one is sent here all the same.
        if !self.kind.stamps() {
            return;
        }

        let voxel_size = volume.voxel_size();
        let inverse_radius = 1.0 / self.radius;
        let gain = self.strength * stamp.pressure;
        // Displacement at full weight, in voxels, capped so one stamp can never
        // saturate the narrow band. See MAX_STAMP_VOXELS.
        let displacement =
            (self.radius / voxel_size * STAMP_FRACTION_OF_RADIUS).min(MAX_STAMP_VOXELS);
        let field_sign = stamp.direction.field_sign();

        // Two boxes, not one. The box being written is the brush's own reach.
        // The box being read is that grown by however far the warp resamples
        // from, which for the brushes that only read the voxel they write is
        // not at all. Reading and writing the same box is correct for those and
        // silently wrong for the rest -- see the module docs.
        let extent = Vec3::splat(self.radius);
        let (lo, hi) = volume.voxel_bounds(stamp.centre - extent, stamp.centre + extent);
        let read_extent = extent + Vec3::splat(self.read_reach(voxel_size, gain, displacement));
        let (read_lo, read_hi) =
            volume.voxel_bounds(stamp.centre - read_extent, stamp.centre + read_extent);

        // Smooth reaches further than its six neighbours, the further the
        // bigger the brush, whatever its strength. Made ready from the field
        // before the stamp, as the snapshot is. See `brush/reach.rs`.
        let further = match self.kind {
            // Or, where the caller ends its frames, the old stamp, kept for
            // its wider move at the frame's end: every stamp of a frame but
            // its first, which is made whole. See `brush/reach/frame.rs`.
            BrushKind::Smooth if scratch.reach.frame.on && scratch.reach.frame.begun => {
                let pattern = if self.pattern.is_off() {
                    Prepared::OFF
                } else {
                    self.pattern.prepare(voxel_size, stamp.normal, stamp.tangent)
                };
                scratch.reach.defer(
                    volume,
                    stamp.centre,
                    self.radius,
                    gain,
                    displacement,
                    self.falloff,
                    pattern,
                );
                None
            }
            BrushKind::Smooth => {
                scratch.reach.frame.begun = true;
                reach::Further::of(
                    volume,
                    stamp.centre,
                    self.radius,
                    gain,
                    displacement,
                    &mut scratch.reach,
                )
            }
            _ => None,
        };

        // Only the resampling brushes need the copy. See `reads_the_field`.
        if self.reads_the_field() {
            volume.snapshot(read_lo, read_hi, &mut scratch.region);
        }
        let region = &scratch.region;

        // Reference plane for clay and flatten, in world space. Clay holds it
        // just outside the surface so material builds up to it, as far as
        // the strength says and no further than a stamp may move the surface:
        // see `brush/build_up.rs`.
        let plane_point = match self.kind {
            BrushKind::Clay => {
                let held = build_up::plane_height(self.radius, CLAY_OFFSET, gain, voxel_size);
                stamp.centre + stamp.normal * (held * stamp.direction.outward_sign())
            }
            _ => stamp.centre,
        };

        // Resolved once per stamp rather than per voxel: the projection axes
        // and the reciprocal scale do not vary inside one stamp.
        let pattern = if self.pattern.is_off() {
            Prepared::OFF
        } else {
            self.pattern.prepare(voxel_size, stamp.normal, stamp.tangent)
        };

        let kind = self.kind;
        let falloff = self.falloff;
        let centre = stamp.centre;
        let stroke_normal = stamp.normal;
        let direction = stamp.direction;

        // Which of that box can actually change. Without this a large brush
        // pays for its whole bounding cube: the corners the ball never reaches,
        // and the deep interior and far exterior that are already saturated at
        // one value. Both are far bigger than the shell of surface the stamp is
        // really working on.
        //
        // How far past the voxel it is writing the stamp reads, which is what
        // the volume resolves the constant regions against. It comes from the
        // same `read_reach` the snapshot is sized with, so a brush that starts
        // resampling from further away widens both together.
        let read_voxels = (self.read_reach(voxel_size, gain, displacement) / voxel_size).ceil()
            as i32
            // The trilinear tap lands one voxel past wherever the warp reads,
            // and the value brushes that warp nothing still read their six
            // axis neighbours.
            + 1;
        let radius = self.radius;
        let decide = |preview: &BrickPreview| {
            if skipping == Skipping::Off {
                return BrickVerdict::Whole;
            }
            // Nothing here may be written at all, and unlike every other skip
            // in this function that needs no reasoning about neighbours: the
            // mask kills the write rather than the read. Resolved protection,
            // so this fires on a Mask All rather than in spite of one.
            if preview.mask == Some(PROTECTED) {
                return BrickVerdict::Skip;
            }
            // A voxel further from the centre than the radius gets its own
            // value back, so a brick the ball misses cannot change. Grown by a
            // voxel so this is a bound on the per voxel test rather than a race
            // with the last bit of its rounding.
            let slack = Vec3::splat(voxel_size);
            let box_min = preview.lo.as_vec3() * voxel_size - slack;
            let box_max = preview.hi.as_vec3() * voxel_size + slack;
            if centre.clamp(box_min, box_max).distance(centre) >= radius {
                return BrickVerdict::Skip;
            }
            match preview.uniform {
                Some(value) if self.leaves_constant_alone(value, direction) => {
                    BrickVerdict::OnlyNearDifferentNeighbours
                }
                // The two that blend toward a plane, which the claim above
                // cannot make because the target varies across the brick.
                // Here the brick's own box is in hand, so the target's range
                // over it can be worked out and the claim made properly. See
                // `blend_toward_plane_clamps_back`.
                Some(value)
                    if matches!(kind, BrushKind::Clay | BrushKind::Flatten)
                        && blend_toward_plane_clamps_back(
                            value,
                            box_min,
                            box_max,
                            plane_point,
                            stroke_normal,
                            voxel_size,
                        ) =>
                {
                    // Not `OnlyNearDifferentNeighbours`: these two read the
                    // voxel they write and nothing else, so there is no
                    // neighbour that could reach in, and the whole box is
                    // provably left alone rather than all but a rim of it.
                    BrickVerdict::Skip
                }
                _ => BrickVerdict::Whole,
            }
        };

        // Squared, so the voxels outside the brush never pay for a square root.
        // The box handed to `edit_voxels_where` is a CUBE and the brush is a
        // SPHERE, so a little under half of everything visited is outside the
        // radius and exists only to be rejected -- and `Vec3::distance` is a
        // `sqrt` each time. Comparing squares rejects them with a dot product
        // and a compare, and the root is then taken only for the voxels that
        // are actually going to be written.
        let radius_squared = self.radius * self.radius;

        // What `decide` says of a brick that holds one value, said of a
        // voxel: wherever everything this stamp can read holds one end of the
        // band, and this brush leaves that end alone, the voxel is not
        // visited. See `volume/settled.rs`.
        let settled = match skipping {
            // And outside the brush's ball nothing changes, which the edit
            // below begins by asking of every voxel it is given.
            Skipping::On => crate::Settled::ends(
                self.leaves_constant_alone(INSIDE, direction),
                self.leaves_constant_alone(OUTSIDE, direction),
            )
            .inside_ball(centre, self.radius),
            Skipping::Off => crate::Settled::NONE,
        };

        // Every brush here is offered runs of voxels, where it can take
        // them: with no pattern, and with the shortcuts on, so that with
        // them off every voxel still goes through the closure below and the
        // two can be compared. The run is the studio's kernel doing the one
        // action this brush is, which `compound.rs` holds to the closure
        // below bit for bit. See `brush/runs.rs`.
        let run = compound::Actions::of(kind)
            .filter(|_| skipping == Skipping::On && pattern.is_off())
            .map(|actions| runs::Kernel {
                centre,
                radius_squared,
                inverse_radius,
                slope: compound::Profile::of(falloff).slope(),
                gain,
                displacement,
                direction,
                normal: stroke_normal,
                actions,
                // Upstream's Pinch spreads under the invert key.
                pinch_turn: direction.outward_sign(),
                // Only a gather asks which way the stroke is going.
                along: None,
                plane_point,
                region,
                further: further.as_ref(),
            });

        volume.edit_voxels_by_runs(
            lo,
            hi,
            read_voxels,
            true,
            settled,
            decide,
            runs::Edit {
                run,
                voxel: |voxel: IVec3, position: Vec3, value: f32, free: f32| {
                    let offset = position - centre;
                    if offset.length_squared() >= radius_squared {
                        return value;
                    }
                    let distance = offset.length() * inverse_radius;
                    let shaped = falloff.weight(distance) * gain;
                    if shaped <= 0.0 {
                        return value;
                    }
                    // The pattern is one extra multiply, and the mask a second, and
                    // both are evaluated only for voxels the falloff has not already
                    // zeroed. Both stay in 0..=1, so the product does too and the
                    // blending brushes below keep a legal lerp factor -- which is what
                    // makes smooth, flatten and clay converge on their target instead
                    // of extrapolating away from it.
                    //
                    // **Kept apart from the mask, because two brushes cannot fold it
                    // in.** See the `Flatten` and `Clay` arms: their target is a
                    // plane distance that can be far outside the narrow band, and
                    // scaling the lerp factor by the mask does not scale the RESULT
                    // when both the masked and the unmasked blend overshoot the band
                    // and clamp to the same edge. Everything else here is either a
                    // displacement, where a factor on the weight is a factor on the
                    // move, or blends toward a target already in band.
                    let patterned = shaped * pattern.weight(position);
                    if patterned <= 0.0 || free <= 0.0 {
                        return value;
                    }
                    let weight = patterned * free;

                    match kind {
                        BrushKind::Inflate => value + field_sign * weight * displacement,

                        BrushKind::Draw => {
                            // Translate the field along the stroke normal, which slides
                            // this patch of surface out from under the cursor.
                            //
                            // The tempting version, weighting an offset by how much the
                            // local gradient faces the stroke, does not survive a
                            // stroke: wherever the field is flat or saturated that
                            // gradient is noise, and multiplying a displacement by it
                            // turns the noise into geometry. A resample cannot
                            // introduce detail that was not already there.
                            let shift = stroke_normal
                                * (weight * displacement * voxel_size * direction.outward_sign());
                            region.sample((position - shift) / voxel_size)
                        }

                        BrushKind::Smooth => match &further {
                            // Reaching further. See `brush/reach.rs`.
                            Some(further) => {
                                further.write(region, voxel, value, value, patterned, free)
                            }
                            None => {
                                let average = region.neighbour_average(voxel);
                                value + (average - value) * weight
                            }
                        },

                        BrushKind::Pinch => {
                            // Read the field from slightly closer to the brush axis,
                            // which drags the surface sideways and squeezes whatever
                            // ridge runs through the brush into a crease.
                            //
                            // The obvious alternative, an unsharp mask on the values,
                            // looks the same for one stamp and then compounds: it is a
                            // high pass filter with gain above 1, so across a stroke it
                            // amplifies its own rounding error into a crust. Warping
                            // the domain only ever resamples what is already there.
                            let to_centre = centre - position;
                            // Along the surface only. Pulling along the normal as well
                            // would make pinch quietly double as inflate.
                            let lateral = to_centre - stroke_normal * to_centre.dot(stroke_normal);
                            let Some(direction_to_axis) = lateral.try_normalize() else {
                                return value;
                            };
                            let spread = match direction {
                                BrushDirection::Add => 1.0,
                                BrushDirection::Subtract => -1.0,
                            };
                            let pull = direction_to_axis
                                * (weight * PINCH_PULL_VOXELS * voxel_size * spread);
                            region.sample((position + pull) / voxel_size)
                        }

                        // **The mask is applied to the RESULT, not to the lerp
                        // factor, and this is the one brush family where that
                        // distinction has teeth.**
                        //
                        // `plane` is the signed distance to the stroke's reference
                        // plane in voxels and is unbounded -- a voxel at the rim of a
                        // wide brush on a curved surface is tens of voxels from it.
                        // Folding the mask into `weight` then means the masked blend
                        // overshoots the narrow band just as the unmasked one does,
                        // and `edit_voxels_where`'s clamp puts both on the same edge:
                        // a half protected voxel was carved exactly as hard as an
                        // unprotected one. Measured before this changed: 505 of
                        // 15,536 moved Flatten voxels and 2,783 of 28,444 Clay voxels
                        // took the full unmasked effect through half protection.
                        //
                        // So the unmasked result is computed first and clamped to
                        // what the field can actually hold, and the mask then chooses
                        // a point between the voxel's own value and that. Both ends
                        // are in band, so the result is too.
                        //
                        // **Unmasked is bit-identical**, which is what made this
                        // safe to change in a shipped brush: an unmasked edit resolves
                        // `free` to exactly 1.0 through `Freedom::OPEN`, so `weight`
                        // was already `patterned`, and the `free >= 1.0` arm returns
                        // the clamped value the caller's own clamp produced anyway.
                        BrushKind::Flatten => {
                            let plane = (position - plane_point).dot(stroke_normal) / voxel_size;
                            let target =
                                (value + (plane - value) * patterned).clamp(INSIDE, OUTSIDE);
                            admit(value, target, free)
                        }

                        BrushKind::Move => {
                            // Unreachable: `stamp` returns before any of this, because
                            // a gesture is not a stamp.
                            value
                        }

                        BrushKind::Paint => {
                            // Unreachable: `stamp` returns before any of this, because
                            // paint writes no field value.
                            value
                        }

                        // The same shape as `Flatten` above, and the same reason.
                        BrushKind::Clay => {
                            let plane = (position - plane_point).dot(stroke_normal) / voxel_size;
                            let blended = value + (plane - value) * patterned;
                            // Keep only the half of the operation that moves material
                            // the way the user asked for. Without this, clay carves
                            // away any bump standing above its plane.
                            //
                            // Applied to the UNMASKED blend, before the mask admits
                            // a fraction of it. The other order would let the mask
                            // pull a voxel back across `value` and turn the direction
                            // guard into the thing it was guarding against.
                            let kept = match direction {
                                BrushDirection::Add => blended.min(value),
                                BrushDirection::Subtract => blended.max(value),
                            };
                            admit(value, kept.clamp(INSIDE, OUTSIDE), free)
                        }
                    }
                },
            },
        );
        // The kept copy may serve the next stamp. See `brush/reach.rs`.
        scratch.reach.stamped(volume);
    }
}

/// How much of a finished edit the mask lets through.
///
/// `target` is what the brush would have written with no mask at all, already
/// clamped to what the field can hold; the result is that far from `value` in
/// proportion to `free`. Both ends are in band, so the answer is too.
///
/// **This exists because a factor on the lerp is not a factor on the result.**
/// Most of the brushes fold the mask into their weight and are right to: a
/// displacement scaled by `free` moves `free` as far, and a blend toward a
/// target that is already in band cannot overshoot. Flatten and Clay blend
/// toward a plane distance that is unbounded, so scaling their weight scales an
/// overshoot that the clamp then flattens back to the same band edge either way
/// -- which is a mask that does nothing.
///
/// # Why `free >= 1.0` takes `target` rather than the lerp
///
/// Bit identity, and the same reason `clip::cut_voxel` has the same branch:
/// `value + (target - value) * 1.0` is not `target` in binary floating point
/// whenever `target - value` rounds. An unmasked edit resolves `free` to
/// exactly 1.0 through `Freedom::OPEN`, so without this arm every unmasked
/// Flatten and Clay stroke in every model would shift in the last bit on the
/// build that introduced it.
#[inline]
fn admit(value: f32, target: f32, free: f32) -> f32 {
    if free >= 1.0 { target } else { value + (target - value) * free }
}

/// Whether clay's and flatten's blend toward a plane provably clamps straight
/// back to `value` everywhere in a world space box already holding `value`.
///
/// Both compute `value + (plane - value) * weight` and clamp the result to the
/// narrow band, where `plane` is the signed distance to the reference plane in
/// voxels and `weight` is somewhere in `0..=1`. So whenever `plane` sits at or
/// beyond a saturated `value` on the same side, the blend can only push further
/// out and the clamp puts it straight back. Clay's extra `min`/`max` against
/// `value` moves it the same way or not at all, so it does not weaken this.
///
/// That is a claim about a whole box rather than about one value, which is why
/// it cannot live in [`Brush::leaves_constant_alone`] alongside the others: the
/// plane's distance varies across a brick, so the brick's extent has to be in
/// hand. `plane` is linear in position, so its range over the box is its value
/// at the centre give or take the box's half extent projected onto the normal
/// -- there is no need to visit the eight corners.
///
/// Conservative in the only direction that matters: a box grown by slack widens
/// that range and so makes the claim harder to satisfy, never easier.
fn blend_toward_plane_clamps_back(
    value: f32,
    box_min: Vec3,
    box_max: Vec3,
    plane_point: Vec3,
    plane_normal: Vec3,
    voxel_size: f32,
) -> bool {
    // In voxels, because that is the unit `apply` puts the plane distance in
    // and the unit the band's own bounds are expressed in.
    let middle = ((box_min + box_max) * 0.5 - plane_point).dot(plane_normal) / voxel_size;
    let spread = ((box_max - box_min) * 0.5).dot(plane_normal.abs()) / voxel_size;
    if value == INSIDE {
        middle + spread <= INSIDE
    } else if value == OUTSIDE {
        middle - spread >= OUTSIDE
    } else {
        // Same floor as `leaves_constant_alone`: a constant part way through
        // the band is a flat patch of real surface, which is where these two
        // are meant to be doing something.
        false
    }
}

#[cfg(test)]
impl Brush {
    /// One stamp of any brush, for the tests that run every kind: Move as a
    /// whole gesture of its own [`MoveStroke`], pressed at the stamp's centre
    /// and dragged by `stamp.tangent` in one pointer event, and every other
    /// kind through [`Brush::apply`]. A tangent of zero drags nothing, as a
    /// gesture that has not moved does not.
    pub(crate) fn stamp_or_drag(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        scratch: &mut BrushScratch,
    ) {
        self.stamp_or_drag_where(volume, stamp, scratch, Skipping::On);
    }

    fn stamp_or_drag_where(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        scratch: &mut BrushScratch,
        skipping: Skipping,
    ) {
        if self.kind != BrushKind::Move {
            self.stamp(volume, stamp, scratch, skipping);
            return;
        }
        if stamp.tangent == Vec3::ZERO {
            return;
        }
        let mut gesture = MoveStroke::new();
        gesture.begin(volume, self, stamp.centre, Symmetry::OFF, Vec3::ZERO);
        gesture.drag_to_where(volume, stamp.centre + stamp.tangent, stamp.pressure, skipping);
        gesture.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brick::{INSIDE, OUTSIDE};

    fn sphere() -> Volume {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::ZERO, 24.0);
        volume
    }

    /// A point on the surface of the seeded sphere, and its outward normal.
    fn surface(volume: &Volume) -> (Vec3, Vec3) {
        let point = Vec3::new(24.0, 0.0, 0.0);
        (point, volume.gradient_world(point))
    }

    fn brush(kind: BrushKind) -> Brush {
        Brush { kind, radius: 8.0, strength: 0.4, ..Brush::default() }
    }

    #[test]
    fn adding_and_removing_move_the_field_in_opposite_directions() {
        for kind in [BrushKind::Draw, BrushKind::Clay, BrushKind::Inflate] {
            let mut volume = sphere();
            let (point, normal) = surface(&volume);
            let before = volume.sample_world(point);
            let mut scratch = BrushScratch::new();

            brush(kind).apply(
                &mut volume,
                &Stamp::new(point, normal, BrushDirection::Add),
                &mut scratch,
            );
            let added = volume.sample_world(point);

            let mut volume = sphere();
            brush(kind).apply(
                &mut volume,
                &Stamp::new(point, normal, BrushDirection::Subtract),
                &mut scratch,
            );
            let removed = volume.sample_world(point);

            assert!(added < before, "{kind} did not add material: {before} then {added}");
            assert!(removed > before, "{kind} did not remove material: {before} then {removed}");
        }
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "Move is a MoveStroke and Paint a PaintStroke, not stamps")]
    fn a_move_sent_to_the_stamp_road_is_refused() {
        let mut volume = sphere();
        let (point, normal) = surface(&volume);
        brush(BrushKind::Move).apply(
            &mut volume,
            &Stamp::new(point, normal, BrushDirection::Add).with_tangent(Vec3::Y),
            &mut BrushScratch::new(),
        );
    }

    /// Paint is laid by `crate::paint::stroke`, and has no field work: the
    /// stamp road refuses it, where it once did nothing (issue 190's slot
    /// stamp had a test that it changed neither the field nor the paint).
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "Move is a MoveStroke and Paint a PaintStroke, not stamps")]
    fn a_paint_sent_to_the_stamp_road_is_refused() {
        let mut volume = sphere();
        let (point, normal) = surface(&volume);
        brush(BrushKind::Paint).apply(
            &mut volume,
            &Stamp::new(point, normal, BrushDirection::Add),
            &mut BrushScratch::new(),
        );
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "Move is a MoveStroke and Paint a PaintStroke, not stamps")]
    fn a_paint_sent_to_the_mirrored_stamp_road_is_refused() {
        let mut volume = sphere();
        let (point, normal) = surface(&volume);
        brush(BrushKind::Paint).apply_symmetric(
            &mut volume,
            &Stamp::new(point, normal, BrushDirection::Add),
            Symmetry::OFF,
            Vec3::ZERO,
            &mut BrushScratch::new(),
        );
    }

    #[test]
    fn every_brush_keeps_values_inside_the_narrow_band() {
        for kind in BrushKind::ALL {
            let mut volume = sphere();
            let (point, normal) = surface(&volume);
            let mut scratch = BrushScratch::new();
            let brush = Brush { kind, radius: 8.0, strength: 0.9, ..Brush::default() };

            for _ in 0..40 {
                brush.stamp_or_drag(
                    &mut volume,
                    // Across the surface, so move has a drag to follow rather
                    // than declining to do anything and passing for free.
                    &Stamp::new(point, normal, BrushDirection::Add).with_tangent(Vec3::Y),
                    &mut scratch,
                );
            }

            for step in -12..=12 {
                let probe = point + normal * step as f32;
                let value = volume.sample_world(probe);
                assert!(
                    (INSIDE..=OUTSIDE).contains(&value),
                    "{kind} left the band at {probe:?}: {value}"
                );
                assert!(value.is_finite(), "{kind} produced a non finite value");
            }
        }
    }

    #[test]
    fn smooth_reduces_roughness() {
        // Build a bumpy patch, then check smoothing flattens the variation.
        let mut volume = sphere();
        let (point, normal) = surface(&volume);
        let mut scratch = BrushScratch::new();

        let poke = Brush {
            kind: BrushKind::Draw,
            radius: 3.0,
            strength: 0.8,
            falloff: FalloffCurve::Sharp,
            ..Brush::default()
        };
        for offset in [-6.0_f32, -2.0, 2.0, 6.0] {
            let at = point + Vec3::new(0.0, offset, 0.0);
            poke.apply(&mut volume, &Stamp::new(at, normal, BrushDirection::Add), &mut scratch);
        }

        let roughness = |volume: &Volume| {
            let mut total = 0.0;
            for step in -8..=8 {
                let a = volume.sample_world(point + Vec3::new(0.0, step as f32, 0.0));
                let b = volume.sample_world(point + Vec3::new(0.0, step as f32 + 1.0, 0.0));
                total += (b - a).abs();
            }
            total
        };

        let before = roughness(&volume);
        let smooth = Brush {
            kind: BrushKind::Smooth,
            radius: 10.0,
            strength: 0.9,
            falloff: FalloffCurve::Wide,
            ..Brush::default()
        };
        for _ in 0..12 {
            smooth.apply(
                &mut volume,
                &Stamp::new(point, normal, BrushDirection::Add),
                &mut scratch,
            );
        }
        let after = roughness(&volume);

        assert!(after < before, "smoothing did not reduce roughness: {before} then {after}");
    }

    #[test]
    fn pinch_is_the_opposite_of_smooth() {
        // Smooth pulls the surface toward its local average and pinch squeezes
        // it toward the brush axis. They should not move a probe beside the
        // stroke the same way, which is what a sign error would look like.
        let mut volume = sphere();
        let (point, normal) = surface(&volume);
        let mut scratch = BrushScratch::new();

        let probe = point + Vec3::new(0.0, 2.0, 0.0);
        let base = volume.sample_world(probe);

        let mut smoothed = sphere();
        brush(BrushKind::Smooth).apply(
            &mut smoothed,
            &Stamp::new(point, normal, BrushDirection::Add),
            &mut scratch,
        );
        let after_smooth = smoothed.sample_world(probe);

        brush(BrushKind::Pinch).apply(
            &mut volume,
            &Stamp::new(point, normal, BrushDirection::Add),
            &mut scratch,
        );
        let after_pinch = volume.sample_world(probe);

        // Smooth pulls toward the local average, pinch pushes away from it.
        assert!(
            (after_smooth - base).signum() != (after_pinch - base).signum()
                || (after_smooth - base).abs() < 1.0e-7,
            "smooth moved to {after_smooth} and pinch to {after_pinch} from {base}, same direction"
        );
    }

    #[test]
    fn flatten_pulls_a_bump_down_toward_the_plane() {
        let mut volume = sphere();
        let (point, normal) = surface(&volume);
        let mut scratch = BrushScratch::new();

        let bump = Brush {
            kind: BrushKind::Draw,
            radius: 4.0,
            strength: 0.9,
            falloff: FalloffCurve::Sharp,
            ..Brush::default()
        };
        for _ in 0..4 {
            bump.apply(&mut volume, &Stamp::new(point, normal, BrushDirection::Add), &mut scratch);
        }

        // Height of the surface along the normal, found by walking outward.
        let height = |volume: &Volume| {
            let mut last = 0.0;
            for step in 0..80 {
                let t = step as f32 * 0.25;
                if volume.sample_world(point + normal * t) >= 0.0 {
                    return last;
                }
                last = t;
            }
            last
        };

        let raised = height(&volume);
        let flatten = Brush {
            kind: BrushKind::Flatten,
            radius: 8.0,
            strength: 0.8,
            falloff: FalloffCurve::Wide,
            ..Brush::default()
        };
        for _ in 0..10 {
            flatten.apply(
                &mut volume,
                &Stamp::new(point, normal, BrushDirection::Add),
                &mut scratch,
            );
        }
        assert!(height(&volume) < raised, "flatten did not bring the bump down");
    }

    #[test]
    fn clay_only_adds_when_adding() {
        // Clay's plane sits outside the surface, so without the one sided clamp
        // it would shave off anything already standing proud of that plane.
        let mut volume = sphere();
        let (point, normal) = surface(&volume);
        let mut scratch = BrushScratch::new();

        let spike = Brush {
            kind: BrushKind::Draw,
            radius: 2.5,
            strength: 1.0,
            falloff: FalloffCurve::Sharp,
            ..Brush::default()
        };
        for _ in 0..6 {
            spike.apply(&mut volume, &Stamp::new(point, normal, BrushDirection::Add), &mut scratch);
        }

        let probes: Vec<Vec3> =
            (-6..=6).map(|step| point + Vec3::new(0.0, step as f32, 0.0) + normal * 0.5).collect();
        let before: Vec<f32> = probes.iter().map(|p| volume.sample_world(*p)).collect();

        brush(BrushKind::Clay).apply(
            &mut volume,
            &Stamp::new(point, normal, BrushDirection::Add),
            &mut scratch,
        );

        for (probe, was) in probes.iter().zip(before) {
            let now = volume.sample_world(*probe);
            assert!(now <= was + 1.0e-6, "clay removed material at {probe:?}: {was} then {now}");
        }
    }

    #[test]
    fn draw_follows_the_stroke_direction_and_inflate_does_not() {
        // This is the whole difference between the two. Draw translates the
        // patch along the direction the stroke is pushing, so a stroke coming
        // in at an angle to the surface bites by the cosine of that angle.
        // Inflate offsets the level set, so every point moves along its own
        // normal by the same amount whichever way the stroke points.
        let mut scratch = BrushScratch::new();
        let point = Vec3::new(24.0, 0.0, 0.0);
        // The surface normal at `point` is along X, so this comes in at 45
        // degrees to it.
        let tilted = Vec3::new(1.0, 1.0, 0.0).normalize();

        let mut bite = |kind: BrushKind, stroke_normal: Vec3| {
            let mut volume = sphere();
            let before = volume.sample_world(point);
            let brush = Brush { kind, radius: 8.0, strength: 1.0, ..Brush::default() };
            brush.apply(
                &mut volume,
                &Stamp::new(point, stroke_normal, BrushDirection::Add),
                &mut scratch,
            );
            before - volume.sample_world(point)
        };

        let draw_square_on = bite(BrushKind::Draw, Vec3::X);
        let draw_at_an_angle = bite(BrushKind::Draw, tilted);
        assert!(draw_square_on > 0.0, "draw did nothing at all");
        assert!(
            draw_at_an_angle < draw_square_on * 0.9,
            "draw ignored the stroke direction: {draw_at_an_angle} against {draw_square_on}"
        );
        // Should land near cos 45 degrees, which is what makes it a projection
        // rather than an arbitrary reduction.
        let ratio = draw_at_an_angle / draw_square_on;
        assert!(
            (ratio - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.15,
            "the bite fell off by {ratio}, which is not the cosine of the angle"
        );

        let inflate_square_on = bite(BrushKind::Inflate, Vec3::X);
        let inflate_at_an_angle = bite(BrushKind::Inflate, tilted);
        assert!(
            (inflate_at_an_angle - inflate_square_on).abs() < 1.0e-5,
            "inflate should not care about the stroke direction: \
             {inflate_at_an_angle} against {inflate_square_on}"
        );
    }

    #[test]
    fn no_brush_carves_a_pit_where_it_should_raise_a_bump() {
        // The failure mode that only shows up on screen: a stamp big enough to
        // saturate the narrow band destroys the gradient it just wrote, and the
        // next stamp reads noise from it. The surface comes out as a crust of
        // aliased spikes while every value stays legally inside the band.
        //
        // A stroke of overlapping stamps must leave a surface that is still
        // smooth, measured here as the height varying gently across the bump.
        for kind in [
            BrushKind::Draw,
            BrushKind::Inflate,
            BrushKind::Clay,
            BrushKind::Pinch,
            BrushKind::Move,
        ] {
            let mut volume = sphere();
            let mut scratch = BrushScratch::new();
            let (point, normal) = surface(&volume);
            let brush = Brush { kind, radius: 8.0, strength: 0.9, ..Brush::default() };

            for step in -4..=4 {
                let at = point + Vec3::new(0.0, step as f32 * 2.0, 0.0);
                for _ in 0..4 {
                    brush.stamp_or_drag(
                        &mut volume,
                        &Stamp::new(at, normal, BrushDirection::Add).with_tangent(Vec3::Y),
                        &mut scratch,
                    );
                }
            }

            // Walk across the worked area and measure the surface height at
            // each step. Neighbouring samples should differ by a fraction of a
            // voxel, not leap about.
            let heights: Vec<f32> = (-8..=8)
                .map(|step| {
                    let probe = point + Vec3::new(0.0, step as f32, 0.0);
                    let mut last = 0.0;
                    for walk in 0..200 {
                        let t = walk as f32 * 0.1;
                        if volume.sample_world(probe + normal * t) >= 0.0 {
                            return last;
                        }
                        last = t;
                    }
                    last
                })
                .collect();

            let worst_jump =
                heights.windows(2).map(|pair| (pair[1] - pair[0]).abs()).fold(0.0_f32, f32::max);
            assert!(
                worst_jump < 2.0,
                "{kind} left a surface that jumps {worst_jump} units between neighbouring \
                 samples, which is the crust a saturating stamp produces: {heights:?}"
            );
        }
    }

    #[test]
    fn pressure_scales_the_bite() {
        let (point, normal) = surface(&sphere());
        let mut scratch = BrushScratch::new();
        let brush = brush(BrushKind::Draw);

        let mut bite = |pressure: f32| {
            let mut volume = sphere();
            let before = volume.sample_world(point);
            let stamp = Stamp::new(point, normal, BrushDirection::Add).with_pressure(pressure);
            brush.apply(&mut volume, &stamp, &mut scratch);
            before - volume.sample_world(point)
        };

        let light = bite(0.25);
        let full = bite(1.0);
        assert!(light > 0.0, "a light touch should still cut");
        assert!(light < full, "pressure did not scale the stroke: {light} against {full}");
        assert_eq!(bite(0.0), 0.0, "zero pressure should do nothing");
    }

    #[test]
    fn x_symmetry_mirrors_the_stroke_across_the_origin() {
        let mut volume = sphere();
        let mut scratch = BrushScratch::new();
        let at = Vec3::new(12.0, 20.0, 0.0);
        let normal = volume.gradient_world(at);
        let mirrored_probe = Vec3::new(-at.x, at.y, at.z);
        let before = volume.sample_world(mirrored_probe);

        brush(BrushKind::Draw).apply_symmetric(
            &mut volume,
            &Stamp::new(at, normal, BrushDirection::Add),
            Symmetry::X,
            Vec3::ZERO,
            &mut scratch,
        );

        assert!(
            volume.sample_world(mirrored_probe) < before,
            "the mirrored half of the stroke never landed"
        );
    }

    #[test]
    fn y_symmetry_mirrors_a_real_stroke_to_the_other_side() {
        let mut volume = sphere();
        let mut scratch = BrushScratch::new();
        let at = Vec3::new(0.0, 20.0, 12.0);
        let normal = volume.gradient_world(at);
        let mirrored_probe = Vec3::new(at.x, -at.y, at.z);
        let before = volume.sample_world(mirrored_probe);

        brush(BrushKind::Draw).apply_symmetric(
            &mut volume,
            &Stamp::new(at, normal, BrushDirection::Add),
            Symmetry::OFF.with_axis(MirrorAxis::Y, true),
            Vec3::ZERO,
            &mut scratch,
        );

        assert!(
            volume.sample_world(mirrored_probe) < before,
            "the y mirrored half of the stroke never landed"
        );
    }

    #[test]
    fn symmetry_off_leaves_the_other_side_untouched() {
        let mut volume = sphere();
        let mut scratch = BrushScratch::new();
        let at = Vec3::new(12.0, 20.0, 0.0);
        let normal = volume.gradient_world(at);
        let mirrored_probe = Vec3::new(-at.x, at.y, at.z);
        let before = volume.sample_world(mirrored_probe);

        brush(BrushKind::Draw).apply_symmetric(
            &mut volume,
            &Stamp::new(at, normal, BrushDirection::Add),
            Symmetry::OFF,
            Vec3::ZERO,
            &mut scratch,
        );
        assert_eq!(volume.sample_world(mirrored_probe), before);
    }

    #[test]
    fn a_stamp_far_from_the_model_does_not_disturb_it() {
        let mut volume = sphere();
        let mut scratch = BrushScratch::new();
        let probe = Vec3::new(24.0, 0.0, 0.0);
        let before = volume.sample_world(probe);

        brush(BrushKind::Draw).apply(
            &mut volume,
            &Stamp::new(Vec3::splat(2000.0), Vec3::Y, BrushDirection::Add),
            &mut scratch,
        );
        assert_eq!(volume.sample_world(probe), before);
    }

    #[test]
    fn stamp_spacing_never_falls_below_a_voxel() {
        let tiny = Brush { radius: 0.01, ..Brush::default() };
        assert_eq!(tiny.spacing(0.25), 0.25);
        let large = Brush { radius: 8.0, ..Brush::default() };
        assert_eq!(large.spacing(0.25), 2.0);
    }
}
#[cfg(test)]
mod snapshot_tests {
    use super::*;
    use crate::brick::BRICK_DIM;

    /// A brush that reports it does not read the field must genuinely not read
    /// it, proved by handing it a poisoned copy.
    ///
    /// Skipping the snapshot is only sound while that holds, and "sound because
    /// nobody currently reads it" is the kind of invariant that rots the moment
    /// somebody adds a `region.sample` to one of these arms. Poisoning the copy
    /// makes that a failing test rather than a silent read of stale data.
    #[test]
    fn reads_the_field_elsewhere_is_honest() {
        for kind in BrushKind::ALL {
            let brush = Brush {
                kind,
                radius: 6.0,
                strength: 0.7,
                falloff: FalloffCurve::Smooth,
                ..Brush::default()
            };
            if brush.reads_the_field() || !kind.stamps() {
                continue;
            }

            let build = |poison: bool| {
                let mut volume = Volume::new(0.5);
                volume.seed_sphere(Vec3::ZERO, 12.0);
                volume.mark_everything_dirty();
                let mut dirty = Vec::new();
                volume.take_dirty(&mut dirty);

                let mut scratch = BrushScratch::new();
                if poison {
                    // Fill the region with a value nothing in a real field
                    // would hold, over a box that overlaps the brush. If the
                    // brush reads it, the result cannot help but differ.
                    let lo = IVec3::splat(-64);
                    let hi = IVec3::splat(64);
                    let values = scratch.region.resize(lo, hi);
                    values.fill(-999.0);
                }
                let at = Vec3::new(0.0, 0.0, 12.0);
                let normal = volume.gradient_world(at);
                brush.apply_symmetric(
                    &mut volume,
                    &Stamp::new(at, normal, BrushDirection::Add),
                    Symmetry::OFF,
                    Vec3::ZERO,
                    &mut scratch,
                );
                volume
            };

            let clean = build(false);
            let poisoned = build(true);
            for coord in clean.brick_coords() {
                let origin = coord.origin();
                for step in 0..BRICK_DIM {
                    let voxel =
                        origin + IVec3::new(step as i32, (step % 11) as i32, (step % 7) as i32);
                    assert_eq!(
                        clean.sample_voxel(voxel),
                        poisoned.sample_voxel(voxel),
                        "{kind} read the snapshot despite reporting it does not, at {voxel:?}"
                    );
                }
            }
        }
    }

    /// The counterpart: a brush that DOES report reading the field had better
    /// be affected by poisoning it, or the test above proves nothing.
    #[test]
    fn a_resampling_brush_really_does_read_the_copy() {
        let brush = Brush {
            kind: BrushKind::Draw,
            radius: 6.0,
            strength: 0.7,
            falloff: FalloffCurve::Smooth,
            ..Brush::default()
        };
        assert!(brush.reads_the_field());

        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::ZERO, 12.0);
        volume.mark_everything_dirty();
        let mut dirty = Vec::new();
        volume.take_dirty(&mut dirty);
        let before = volume.sample_world(Vec3::new(0.0, 0.0, 12.0));

        let mut scratch = BrushScratch::new();
        let at = Vec3::new(0.0, 0.0, 12.0);
        let normal = volume.gradient_world(at);
        brush.apply_symmetric(
            &mut volume,
            &Stamp::new(at, normal, BrushDirection::Add),
            Symmetry::OFF,
            Vec3::ZERO,
            &mut scratch,
        );
        assert_ne!(
            volume.sample_world(Vec3::new(0.0, 0.0, 12.0)),
            before,
            "draw changed nothing, so the poisoning test above has no control"
        );
    }
}

/// The optimisation that lets a large brush cost less than its bounding box:
/// bricks it can prove it would not change are never read, never made dense
/// and never written.
///
/// Everything here is about that proof. An optimisation that changes the
/// sculpt is a bug, and this one would fail quietly if it were wrong -- a dent
/// that does not appear, on one brush, in one direction, only when the surface
/// happens to sit a couple of bricks away.
#[cfg(test)]
mod skipping_tests {
    use super::*;
    use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, INSIDE, OUTSIDE, brick_index};
    use crate::testing::{assert_marked_where_drawn_differently, assert_same_field, meshes};

    /// Every FIELD brush, both ways round the stroke, which is the grid the
    /// claims in [`Brush::leaves_constant_alone`] are made over.
    ///
    /// Paint is left out because it has no field path to make claims about:
    /// `apply` refuses it (`a_paint_sent_to_the_stamp_road_is_refused`).
    fn every_brush() -> impl Iterator<Item = (BrushKind, BrushDirection)> {
        BrushKind::ALL.into_iter().filter(|kind| *kind != BrushKind::Paint).flat_map(|kind| {
            [BrushDirection::Add, BrushDirection::Subtract].map(move |d| (kind, d))
        })
    }

    /// A stamp with everything the directional brushes need filled in, so no
    /// brush passes a test by declining to do anything.
    fn stamp_at(centre: Vec3, normal: Vec3, direction: BrushDirection) -> Stamp {
        Stamp::new(centre, normal, direction)
            .with_tangent(normal.cross(Vec3::Z).normalize_or(Vec3::Y))
    }

    /// A solid half space, `x <= surface`, over a block of bricks wide enough
    /// that whole bricks of interior and whole bricks of empty space both sit
    /// two bricks clear of the one the surface passes through.
    ///
    /// A sphere small enough to test with quickly cannot arrange that. A brick
    /// is 32 voxels and the halo disqualifies the brick next to the surface, so
    /// a stamp has to reach two of them before it finds a constant it is
    /// allowed to skip. The slab puts that within a radius the test can afford
    /// to run, and every dense brick in it is the same brick, so building one
    /// and cloning it costs a memcpy instead of a million evaluations.
    fn slab(surface: f32) -> Volume {
        let mut volume = Volume::new(1.0);
        let span = -1..=7;
        let mut transition: Option<Brick> = None;

        for z in span.clone() {
            for y in span.clone() {
                for x in span.clone() {
                    let coord = BrickCoord::new(x, y, z);
                    let origin = coord.origin();
                    let near = origin.x as f32 - surface;
                    let far = (origin.x + BRICK_DIM as i32 - 1) as f32 - surface;
                    if far <= INSIDE {
                        volume.insert_brick(coord, Brick::Uniform(INSIDE));
                    } else if near >= OUTSIDE {
                        // Left absent, which already reads as OUTSIDE.
                    } else {
                        let brick = transition.get_or_insert_with(|| {
                            let mut data = vec![0.0_f32; BRICK_VOXELS];
                            for vz in 0..BRICK_DIM {
                                for vy in 0..BRICK_DIM {
                                    for vx in 0..BRICK_DIM {
                                        data[brick_index(vx, vy, vz)] =
                                            ((origin.x + vx as i32) as f32 - surface)
                                                .clamp(INSIDE, OUTSIDE);
                                    }
                                }
                            }
                            let data: Box<[f32; BRICK_VOXELS]> =
                                data.into_boxed_slice().try_into().expect("one brick of values");
                            Brick::Dense(data)
                        });
                        volume.insert_brick(coord, brick.clone());
                    }
                }
            }
        }
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// Where the surface sits in [`slab`], and the three places a stamp is put
    /// against it: on the surface, two bricks into the solid, and two bricks
    /// out into the empty side.
    const SURFACE: f32 = 3.0 * BRICK_DIM as f32;
    const STAND_OFF: f32 = 44.0;

    /// How many bricks one stamp visits, with and without the skipping.
    fn visits(brush: Brush, at: Vec3, direction: BrushDirection) -> (usize, usize) {
        let mut with = slab(SURFACE);
        brush.stamp_or_drag_where(
            &mut with,
            &stamp_at(at, Vec3::X, direction),
            &mut BrushScratch::new(),
            Skipping::On,
        );
        let mut without = slab(SURFACE);
        brush.stamp_or_drag_where(
            &mut without,
            &stamp_at(at, Vec3::X, direction),
            &mut BrushScratch::new(),
            Skipping::Off,
        );
        (with.last_visited_bricks(), without.last_visited_bricks())
    }

    #[test]
    fn a_saturated_field_is_left_alone_by_every_brush_that_says_so() {
        // The claim under test, stated the other way round: wherever
        // `leaves_constant_alone` answers yes, running the stamp anyway must
        // change nothing at all. Checked with the skipping switched OFF, so it
        // is the brush arithmetic being measured and not the shortcut agreeing
        // with itself.
        let centre = Vec3::splat(BRICK_DIM as f32 * 2.5);
        let mut ever_changed = false;

        for value in [INSIDE, OUTSIDE] {
            for (kind, direction) in every_brush() {
                // A block of bricks all holding one value. OUTSIDE is what an
                // absent brick already reads as, so leaving them out is the
                // same field and covers the absent case as well.
                let build = || {
                    let mut volume = Volume::new(1.0);
                    if value != OUTSIDE {
                        for z in 0..5 {
                            for y in 0..5 {
                                for x in 0..5 {
                                    volume.insert_brick(
                                        BrickCoord::new(x, y, z),
                                        Brick::Uniform(value),
                                    );
                                }
                            }
                        }
                    }
                    volume
                };

                let mut volume = build();
                let brush = Brush { kind, radius: 12.0, strength: 0.9, ..Brush::default() };
                brush.stamp_or_drag_where(
                    &mut volume,
                    &stamp_at(centre, Vec3::X, direction),
                    &mut BrushScratch::new(),
                    Skipping::Off,
                );

                let untouched = build();
                let claim = brush.leaves_constant_alone(value, direction);
                if claim {
                    assert_same_field(
                        &volume,
                        &untouched,
                        &format!("{kind} {direction:?} claims it leaves a field of {value} alone"),
                    );
                } else {
                    ever_changed |= volume.brick_count() != untouched.brick_count();
                }
            }
        }

        assert!(
            ever_changed,
            "no brush changed a saturated field at all, so this test cannot tell a mistake \
             from a pass"
        );
    }

    #[test]
    fn skipping_leaves_the_same_field_and_the_same_undo_entry() {
        // Bit for bit, every brush, both directions.
        //
        // Two stamps against the slab. The first sits on the surface, where the
        // ball reaches two bricks into the solid and the deep ones are a
        // constant the resampling brushes can skip. The second stands off in
        // the empty side, where the far ones are a constant of the other sign.
        // Between them every branch of `leaves_constant_alone` is reached with
        // a real stamp behind it.
        let stamps = [
            Vec3::new(SURFACE, 100.0, 100.0),
            Vec3::new(SURFACE - STAND_OFF, 100.0, 100.0),
            Vec3::new(SURFACE + STAND_OFF, 100.0, 100.0),
        ];

        for (kind, direction) in every_brush() {
            let brush = Brush { kind, radius: 48.0, strength: 0.5, ..Brush::default() };

            let run = |skipping| {
                let mut volume = slab(SURFACE);
                volume.begin_stroke();
                let mut scratch = BrushScratch::new();
                let mut visited = 0;
                for at in stamps {
                    brush.stamp_or_drag_where(
                        &mut volume,
                        &stamp_at(at, Vec3::X, direction),
                        &mut scratch,
                        skipping,
                    );
                    visited += volume.last_visited_bricks();
                }
                (volume, visited)
            };

            let (mut skipped, visited_when_skipping) = run(Skipping::On);
            let (mut whole, visited_when_not) = run(Skipping::Off);

            // Correctness first. Skipping that changes the sculpt is a bug;
            // skipping that saves nothing is only a missed optimisation, and
            // checking the cheap-but-less-important property first would hide
            // the expensive-but-vital one.
            assert_same_field(&skipped, &whole, &format!("{kind} {direction:?}"));
            assert!(
                visited_when_skipping < visited_when_not,
                "{kind} {direction:?} skipped nothing: {visited_when_skipping} bricks either way"
            );

            match (skipped.end_stroke(), whole.end_stroke()) {
                (Some(a), Some(b)) => {
                    assert_eq!(a.len(), b.len(), "{kind} {direction:?} recorded a different undo");
                    assert_eq!(a.bytes(), b.bytes(), "{kind} {direction:?} undo entry differs");
                }
                (None, None) => {}
                (a, b) => panic!(
                    "{kind} {direction:?} recorded an undo entry one way and not the other: \
                     {} against {}",
                    a.is_some(),
                    b.is_some()
                ),
            }
        }
    }

    #[test]
    fn a_stroke_of_overlapping_stamps_survives_the_skipping() {
        // The single stamp cases above cannot catch a brick that is safely
        // skipped once and then has to be picked up again when a later stamp
        // moves the surface into it. Cheap enough at a small radius to run as
        // a real stroke.
        for (kind, direction) in every_brush() {
            let brush = Brush { kind, radius: 9.0, strength: 0.8, ..Brush::default() };
            let run = |skipping| {
                let mut volume = Volume::new(1.0);
                volume.seed_sphere(Vec3::splat(48.0), 30.0);
                volume.take_dirty(&mut Vec::new());
                volume.begin_stroke();
                let mut scratch = BrushScratch::new();
                for step in 0..24 {
                    let angle = step as f32 / 24.0 * std::f32::consts::TAU;
                    let at = Vec3::splat(48.0) + Vec3::new(angle.cos(), angle.sin(), 0.35) * 30.0;
                    let normal = volume.gradient_world(at);
                    brush.stamp_or_drag_where(
                        &mut volume,
                        &stamp_at(at, normal, direction),
                        &mut scratch,
                        skipping,
                    );
                }
                volume
            };

            let mut skipped = run(Skipping::On);
            let mut whole = run(Skipping::Off);
            assert_same_field(&skipped, &whole, &format!("{kind} {direction:?} over a stroke"));
            assert_eq!(
                skipped.end_stroke().map(|edit| (edit.len(), edit.bytes())),
                whole.end_stroke().map(|edit| (edit.len(), edit.bytes())),
                "{kind} {direction:?} recorded a different undo entry over a stroke"
            );
        }
    }

    /// The same over a stroke of stamps big enough to have bricks with
    /// detail in them to settle voxels of (`volume/settled.rs`), which the
    /// stroke above is too small for: a voxel settled for one stamp has to be
    /// picked up again when a later stamp moves the surface towards it.
    #[test]
    fn a_stroke_of_big_overlapping_stamps_survives_the_settled_voxels() {
        let mut settled_some = 0;
        let ball = || {
            let mut volume = Volume::new(1.0);
            volume.seed_sphere(Vec3::splat(80.0), 60.0);
            volume
        };
        let drawn_before = meshes(&ball());
        for (kind, direction) in every_brush() {
            let brush = Brush { kind, radius: 22.0, strength: 0.8, ..Brush::default() };
            let run = |skipping| {
                let mut volume = ball();
                volume.take_dirty(&mut Vec::new());
                volume.begin_stroke();
                let mut scratch = BrushScratch::new();
                let mut settled = 0;
                for step in 0..10 {
                    let angle = step as f32 / 40.0 * std::f32::consts::TAU;
                    let at = Vec3::splat(80.0) + Vec3::new(angle.cos(), angle.sin(), 0.35) * 60.0;
                    let normal = volume.gradient_world(at);
                    brush.stamp_or_drag_where(
                        &mut volume,
                        &stamp_at(at, normal, direction),
                        &mut scratch,
                        skipping,
                    );
                    settled += volume.last_plan().bricks_settled;
                }
                let mut dirty = Vec::new();
                volume.take_dirty(&mut dirty);
                dirty.sort_unstable();
                (volume, dirty, settled)
            };

            let (mut skipped, skipped_dirty, settled) = run(Skipping::On);
            let (mut whole, whole_dirty, none) = run(Skipping::Off);
            assert_eq!(none, 0, "{kind} {direction:?}: the comparison settled voxels too");
            assert_same_field(&skipped, &whole, &format!("{kind} {direction:?} over a big stroke"));
            assert_eq!(
                skipped.end_stroke().map(|edit| (edit.len(), edit.bytes())),
                whole.end_stroke().map(|edit| (edit.len(), edit.bytes())),
                "{kind} {direction:?} recorded a different undo entry over a big stroke"
            );
            assert_eq!(
                skipped_dirty, whole_dirty,
                "{kind} {direction:?} left different bricks to remesh"
            );
            // And what the marks are for: no brick is left with the mesh
            // it had that the stroke changed, the crease shading with the
            // rest.
            for (volume, dirty, way) in
                [(&skipped, &skipped_dirty, "skipping"), (&whole, &whole_dirty, "visiting")]
            {
                assert_marked_where_drawn_differently(
                    &drawn_before,
                    &meshes(volume),
                    dirty,
                    &format!("{kind} {direction:?} over a big stroke, {way}"),
                );
            }
            settled_some += usize::from(settled > 0);
        }
        assert!(settled_some >= 6, "only {settled_some} of the runs settled any voxel");
    }

    /// A brush a run of voxels at a time (`brush/runs.rs`) is that brush a
    /// voxel at a time, to the bit: each of upstream's six, each falloff,
    /// both ways, at a voxel size that is a power of two and at one that is
    /// not, on a ball that is not on the lattice, with a brick under a mask
    /// that lets half through and one under a mask that lets nothing
    /// through, over a stroke of stamps that overlap. With the shortcuts off
    /// no run is offered, and that is what it is compared with.
    #[test]
    fn every_brush_by_runs_is_that_brush() {
        let kinds = [
            BrushKind::Draw,
            BrushKind::Inflate,
            BrushKind::Smooth,
            BrushKind::Pinch,
            BrushKind::Flatten,
            BrushKind::Clay,
        ];
        // Each brush with each falloff, and the way and the voxel size
        // taking turns, so that every pair of them is met.
        for (turn, (kind, falloff)) in kinds
            .into_iter()
            .flat_map(|kind| FalloffCurve::ALL.map(|curve| (kind, curve)))
            .enumerate()
        {
            for half in 0..2 {
                let direction = match (turn + half) % 2 {
                    0 => BrushDirection::Add,
                    _ => BrushDirection::Subtract,
                };
                let (voxel_size, strength) = [(1.0f32, 0.9f32), (0.3, 0.35)][half];
                let middle = Vec3::new(41.3, 39.9, 44.6) * voxel_size;
                let ball = 31.7 * voxel_size;
                let brush = Brush {
                    kind,
                    radius: 19.4 * voxel_size,
                    strength,
                    falloff,
                    ..Brush::default()
                };
                let run = |skipping| {
                    let mut volume = Volume::new(voxel_size);
                    volume.seed_sphere(middle, ball);
                    // Half through over one brick the stroke crosses, and
                    // nothing through over the one beside it.
                    let side = BRICK_DIM as i32;
                    for (brick, level) in [(IVec3::new(2, 1, 1), 128u8), (IVec3::new(2, 2, 1), 255)]
                    {
                        let origin = BrickCoord(brick).origin();
                        for index in 0..side * side * side {
                            let cell = IVec3::new(
                                index % side,
                                index / side % side,
                                index / (side * side),
                            );
                            volume.mask_mut().write(origin + cell, level);
                        }
                    }
                    volume.mask_mut().collapse();
                    volume.take_dirty(&mut Vec::new());
                    volume.begin_stroke();
                    let mut scratch = BrushScratch::new();
                    for step in 0..9 {
                        let angle = step as f32 * 0.21;
                        let towards = Vec3::new(angle.cos(), angle.sin(), 0.3).normalize();
                        let at = middle + towards * ball;
                        brush.stamp_or_drag_where(
                            &mut volume,
                            &stamp_at(at, towards, direction),
                            &mut scratch,
                            skipping,
                        );
                    }
                    let undo = volume.end_stroke().map(|edit| (edit.len(), edit.bytes()));
                    (volume, undo)
                };
                let what = format!("{kind} {falloff:?} {direction:?} at voxel {voxel_size}");
                let before = runs::DONE_BY_RUNS.get();
                let (by_runs, runs_undo) = run(Skipping::On);
                let taken = runs::DONE_BY_RUNS.get() - before;
                let (by_voxels, voxels_undo) = run(Skipping::Off);
                assert_eq!(
                    runs::DONE_BY_RUNS.get() - before,
                    taken,
                    "{what}: the comparison took runs too"
                );
                crate::testing::assert_same_bits(&by_runs, &by_voxels, &what);
                assert_eq!(runs_undo, voxels_undo, "{what}: the undo entry differs");
                assert!(runs_undo.is_some(), "{what}: the stroke changed nothing");
                // The stamps are small enough to be made on this thread,
                // which is where the count is kept.
                #[cfg(target_arch = "x86_64")]
                assert!(taken > 0, "{what}: no voxel was done by a run");
            }
        }
    }

    #[test]
    fn the_constant_skip_reaches_past_what_a_radius_cull_alone_would() {
        // Two things at once. That the constant skip is doing anything at all
        // -- a brush that uses it has to visit strictly fewer bricks than one
        // that cannot, at the same radius in the same place. And that
        // inflate's answer really does turn on the direction: it can leave
        // solid interior alone only while it is adding and empty space alone
        // only while it is carving, and getting that backwards would erode a
        // model from the inside where nobody looks.
        //
        // The control is inflate pushed the way it cannot skip, which is the
        // one brush and direction left with no constant test of any kind, so
        // what it visits is what the radius cull alone leaves behind. Flatten
        // used to serve as that control and no longer can: it proves its own
        // constants against the plane it blends toward. A control has to be
        // something that provably lacks the feature, not something that
        // happens not to have it yet.
        let brush = |kind| Brush { kind, radius: 48.0, strength: 0.5, ..Brush::default() };
        let deep = Vec3::new(SURFACE - STAND_OFF, 100.0, 100.0);
        let clear = Vec3::new(SURFACE + STAND_OFF, 100.0, 100.0);

        for (where_, at, saturating) in [
            ("into the solid", deep, BrushDirection::Add),
            ("out in the open", clear, BrushDirection::Subtract),
        ] {
            let (control, whole) = visits(brush(BrushKind::Inflate), at, saturating.inverted());
            assert!(control < whole, "the radius cull did nothing, so there is no control here");

            // Move is in here too. It proves its constants against the locked
            // copy rather than against the brick's neighbours -- see
            // `MoveStroke` -- but the property being asserted is the same one:
            // a brush that can leave a saturated region alone has to visit
            // strictly fewer bricks than the radius cull alone leaves behind.
            for kind in [
                BrushKind::Draw,
                BrushKind::Smooth,
                BrushKind::Pinch,
                BrushKind::Move,
                BrushKind::Clay,
                BrushKind::Flatten,
            ] {
                let (skipped, _) = visits(brush(kind), at, saturating);
                assert!(
                    skipped < control,
                    "{kind} {where_}: skipped {skipped} of {control}, so the constant test \
                     bought nothing over the radius cull"
                );
            }

            let (with_grain, _) = visits(brush(BrushKind::Inflate), at, saturating);
            assert!(
                with_grain < control,
                "inflate {where_} should leave a constant it can only push against the clamp \
                 alone, and visit less than the same brush pushed the other way"
            );
        }
    }

    // ------------------------------------------------------- masked skipping

    /// A sphere with enough curvature under the stamp that every one of the
    /// seven brushes has something to do there.
    ///
    /// [`slab`] cannot serve: its field is linear, so smooth's neighbour
    /// average, flatten's plane and a tangential Move warp all hand a voxel its
    /// own value straight back, and a control that asks "did the unmasked stamp
    /// change anything" would fail on three brushes for reasons that have
    /// nothing to do with masking.
    fn ball() -> Volume {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::splat(48.0), 30.0);
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// A point on [`ball`]'s surface, chosen off the axes so the stamp box
    /// straddles brick boundaries in two dimensions.
    const ON_THE_BALL: Vec3 = Vec3::new(66.0, 72.0, 48.0);

    /// Every voxel of every brick the inclusive box touches, set to whatever
    /// `protection` says for that voxel.
    ///
    /// WHOLE bricks, and that is the point rather than convenience: a brick
    /// protected only in part carries detail, so `MaskField::protection_fill`
    /// answers `None` and the planner cannot see it at all. Painting whole
    /// bricks is what lets one fixture put a mask the planner acts on and a
    /// mask only the per voxel multiply can act on side by side.
    fn paint_bricks(volume: &mut Volume, lo: IVec3, hi: IVec3, protection: impl Fn(IVec3) -> u8) {
        let b_lo = BrickCoord::containing(lo).0;
        let b_hi = BrickCoord::containing(hi).0;
        for bz in b_lo.z..=b_hi.z {
            for by in b_lo.y..=b_hi.y {
                for bx in b_lo.x..=b_hi.x {
                    let origin = BrickCoord::new(bx, by, bz).origin();
                    for z in 0..BRICK_DIM as i32 {
                        for y in 0..BRICK_DIM as i32 {
                            for x in 0..BRICK_DIM as i32 {
                                let cell = origin + IVec3::new(x, y, z);
                                volume.mask_mut().write(cell, protection(cell));
                            }
                        }
                    }
                }
            }
        }
    }

    /// One protection value over whole bricks.
    fn protect_bricks(volume: &mut Volume, lo: IVec3, hi: IVec3, value: u8) {
        paint_bricks(volume, lo, hi, |_| value);
    }

    /// A smooth ramp of protection, never 0 and never 255.
    ///
    /// No brick collapses to a tile and none of them qualifies for the
    /// planner's skip, which is what makes this the arm where the per voxel
    /// multiply is the only thing doing any work. Smooth in WORLD space rather
    /// than restarting per brick, because a ramp that restarts at a brick
    /// boundary is a step, and a step is what the mask must never carry.
    fn feathered(cell: IVec3) -> u8 {
        let across = cell.as_vec3().dot(Vec3::ONE) * 0.05;
        ((0.5 + 0.4 * across.sin()) * u8::MAX as f32) as u8
    }

    /// The largest difference between two fields over an inclusive voxel box.
    ///
    /// The counterpart to [`assert_same_field`], for the controls: a test that
    /// only ever asserts "nothing changed" passes just as well when the stamp
    /// was never applied at all.
    fn worst_difference(a: &Volume, b: &Volume, lo: IVec3, hi: IVec3) -> f32 {
        let mut worst = 0.0_f32;
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let voxel = IVec3::new(x, y, z);
                    worst = worst.max((a.sample_voxel(voxel) - b.sample_voxel(voxel)).abs());
                }
            }
        }
        worst
    }

    /// Skipping leaves the same field and the same undo entry THROUGH A MASK
    /// too, and visits fewer bricks than the same stroke unmasked.
    ///
    /// This is the answer to the question the mask raised, put as a test
    /// rather than as an argument: does a mask leave the uniform-brick skip
    /// correct, merely conservative, or wrong?
    ///
    /// Correct, and the reasoning is that every proof in `decide` is quantified
    /// over ALL weights in `0..=1` rather than over a particular one -- the
    /// radius cull is position-only, [`Brush::leaves_constant_alone`] argues
    /// from the constant value "whatever the weight and wherever inside it the
    /// read lands", `blend_toward_plane_clamps_back` states its premise as
    /// "`weight` is somewhere in `0..=1`", and Move's verdict spans the
    /// displacement box from zero outwards. A mask factor in `0..=1` turns a
    /// legal weight into another legal weight, so all four survive verbatim.
    ///
    /// It becomes conservative only in the sense that a fully protected brick
    /// was already unchangeable and nothing told the planner, which is what the
    /// new skip fixes. The third assertion is what pins that down: the masked
    /// stroke visits STRICTLY FEWER bricks than the unmasked one. A stroke over
    /// a masked region gets cheaper, not dearer.
    ///
    /// Three arms INTERLEAVED brick by brick, and every part of that sentence
    /// was arrived at by watching a weaker fixture stay green under a
    /// deliberately broken skip.
    ///
    /// The arms are fully protected tiles, which the planner skips outright;
    /// HALF protected tiles, which it can see and must not skip; and a
    /// feathered ramp, which it cannot see at all. Drop the middle one and a
    /// skip written as "any uniform mask brick" or "any protection over half"
    /// passes everything here, because a two-arm fixture holds no uniform brick
    /// between the extremes for it to bite on. Interleaving them by brick
    /// rather than laying them out in blocks is what puts a different arm in
    /// every neighbouring brick, so a slab fetched for the wrong coordinate
    /// lands on a different protection instead of the same one.
    ///
    /// The radius is large rather than the 9 the tests above use, and that is
    /// load-bearing too: at radius 9 only two bricks of the box are inside the
    /// ball at all, so the radius cull reaches the rest before the mask does
    /// and two of the three arms are never exercised.
    #[test]
    fn skipping_through_a_mask_leaves_the_same_field_and_visits_fewer_bricks() {
        let at = ON_THE_BALL;
        let radius = 24.0;
        let reach = Vec3::splat(radius + 2.0);
        let (lo, hi) = ball().voxel_bounds(at - reach, at + reach);
        let arm_of = |cell: IVec3| {
            let brick = BrickCoord::containing(cell).0;
            match (brick.x + brick.y + brick.z).rem_euclid(3) {
                0 => PROTECTED,
                1 => PROTECTED / 2,
                _ => feathered(cell),
            }
        };

        for (kind, direction) in every_brush() {
            let brush = Brush { kind, radius, strength: 0.8, ..Brush::default() };
            let normal = ball().gradient_world(at);
            let stamp = stamp_at(at, normal, direction);

            let run = |masked: bool, skipping: Skipping| {
                let mut volume = ball();
                if masked {
                    paint_bricks(&mut volume, lo, hi, arm_of);
                    // Only the two uniform arms collapse to tiles; the ramp
                    // carries detail and stays dense, which is the point.
                    volume.mask_mut().collapse();
                }
                volume.begin_stroke();
                brush.stamp_or_drag_where(&mut volume, &stamp, &mut BrushScratch::new(), skipping);
                let visited = volume.last_visited_bricks();
                (volume, visited)
            };

            let (mut skipped, visited_when_skipping) = run(true, Skipping::On);
            let (mut whole, visited_when_not) = run(true, Skipping::Off);
            let (_, visited_unmasked) = run(false, Skipping::On);

            assert_same_field(&skipped, &whole, &format!("{kind} {direction:?} through a mask"));
            match (skipped.end_stroke(), whole.end_stroke()) {
                (Some(a), Some(b)) => {
                    assert_eq!(
                        (a.len(), a.bytes()),
                        (b.len(), b.bytes()),
                        "{kind} {direction:?} recorded a different undo entry through a mask"
                    );
                }
                (None, None) => {}
                (a, b) => panic!(
                    "{kind} {direction:?} recorded an undo entry one way and not the other \
                     through a mask: {} against {}",
                    a.is_some(),
                    b.is_some()
                ),
            }

            assert!(
                visited_when_skipping < visited_when_not,
                "{kind} {direction:?} skipped nothing through a mask: \
                 {visited_when_skipping} bricks either way"
            );
            assert!(
                visited_when_skipping < visited_unmasked,
                "{kind} {direction:?} did not get CHEAPER for being masked: \
                 {visited_when_skipping} bricks masked against {visited_unmasked} unmasked"
            );
        }
    }

    /// What shape the protection under the stamp is in.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Protection {
        /// Mask All: an empty map under inversion. O(1), the most-used masking
        /// state there is, and the one an "absent means free" reading of the
        /// mask sculpts straight through.
        Everything,
        /// Painted fully protected and then collapsed, the way end of stroke
        /// leaves it. Uniform tiles, so the planner can see it.
        Tiles,
        /// Painted fully protected and left dense. The planner cannot see it,
        /// so the per voxel multiply is the only thing standing between the
        /// brush and the material.
        Dense,
    }

    /// A fully masked block feels no brush at all, and a half masked one feels
    /// half of it.
    ///
    /// **The four skipping tests above pass under every mask bug, which is why
    /// this exists.** `skipping_leaves_the_same_field_and_the_same_undo_entry`
    /// compares On against Off through the SAME per voxel closure over fixtures
    /// carrying no mask, so an inverted sense, a slab fetched for the wrong
    /// brick, an off-by-one index or the mask ignored entirely all give
    /// identical results on both sides of it; and
    /// `the_constant_skip_reaches_past_what_a_radius_cull_alone_would` asserts
    /// only that fewer bricks were visited, never that the field is right.
    ///
    /// Three claims per brush and direction, and the third is the one that
    /// keeps the first two honest.
    ///
    /// - Fully protected: the field is bit identical to not stamping at all,
    ///   nothing was recorded for undo, and no brick was promoted to dense --
    ///   which is what [`assert_same_field`] compares the representation for.
    /// - Fully protected as tiles: nothing was even visited, so the new skip
    ///   really is firing rather than the multiply quietly doing the work.
    /// - Half protected: the field differs from BOTH the untouched fixture and
    ///   the unmasked stamp. Without it, a mask that protected everything
    ///   always would pass every assertion above.
    #[test]
    fn a_fully_masked_block_feels_no_brush_at_all() {
        let at = ON_THE_BALL;
        let radius = 9.0;
        // Everything the stamp can write, plus slack, in whole bricks.
        let reach = Vec3::splat(radius + 2.0);
        let (lo, hi) = ball().voxel_bounds(at - reach, at + reach);

        for (kind, direction) in every_brush() {
            let brush = Brush { kind, radius, strength: 0.8, ..Brush::default() };
            let untouched = ball();
            let normal = untouched.gradient_world(at);
            let stamp = stamp_at(at, normal, direction);

            // The control the other three rest on: this stamp does something.
            let mut plain = ball();
            brush.stamp_or_drag(&mut plain, &stamp, &mut BrushScratch::new());
            let moved = worst_difference(&plain, &untouched, lo, hi);
            assert!(
                moved > 1.0e-3,
                "{kind} {direction:?} changed nothing without a mask, so this test cannot tell \
                 a mistake from a pass"
            );

            for protection in [Protection::Everything, Protection::Tiles, Protection::Dense] {
                let mut volume = ball();
                match protection {
                    Protection::Everything => volume.mask_mut().set_inverted(true),
                    Protection::Tiles => {
                        protect_bricks(&mut volume, lo, hi, PROTECTED);
                        volume.mask_mut().collapse();
                    }
                    Protection::Dense => protect_bricks(&mut volume, lo, hi, PROTECTED),
                }

                volume.begin_stroke();
                brush.stamp_or_drag(&mut volume, &stamp, &mut BrushScratch::new());
                let visited = volume.last_visited_bricks();

                assert_same_field(
                    &volume,
                    &untouched,
                    &format!("{kind} {direction:?} through a {protection:?} mask"),
                );
                assert!(
                    volume.end_stroke().is_none(),
                    "{kind} {direction:?} recorded an undo entry for a stroke it was not \
                     allowed to make, through a {protection:?} mask"
                );

                match protection {
                    // The mask kills the write, so there is nothing to visit.
                    Protection::Everything | Protection::Tiles => assert_eq!(
                        visited, 0,
                        "{kind} {direction:?} visited {visited} bricks through a {protection:?} \
                         mask, so the skip is not firing"
                    ),
                    // The planner cannot see a dense mask, so the multiply is
                    // the only thing protecting the material -- and this is the
                    // arm that would catch it being dropped.
                    Protection::Dense => assert!(
                        visited > 0,
                        "{kind} {direction:?} skipped a dense mask, so the multiply was never \
                         exercised"
                    ),
                }
            }

            // Half protected differs from both, which is what stops a mask that
            // protects everything from passing this whole test.
            let mut half = ball();
            protect_bricks(&mut half, lo, hi, PROTECTED / 2);
            half.mask_mut().collapse();
            brush.stamp_or_drag(&mut half, &stamp, &mut BrushScratch::new());
            let from_untouched = worst_difference(&half, &untouched, lo, hi);
            let from_plain = worst_difference(&half, &plain, lo, hi);
            assert!(
                from_untouched > 1.0e-3,
                "{kind} {direction:?} did nothing at all through a half mask"
            );
            assert!(
                from_plain > 1.0e-3,
                "{kind} {direction:?} ignored a half mask: it did exactly what it does unmasked"
            );
        }
    }

    /// **`admit` must hand back its target untouched at full freedom**, which
    /// is the whole reason an unmasked Flatten or Clay stroke is unchanged by
    /// the mask moving out of their weight.
    ///
    /// `value + (target - value) * 1.0` is NOT `target` in binary floating
    /// point whenever `target - value` rounds -- the same fact `clip::cut_voxel`
    /// documents and branches on. An unmasked edit resolves `free` to exactly
    /// 1.0 through `Freedom::OPEN`, so losing this arm would shift the last bit
    /// of every voxel of every unmasked Flatten and Clay stroke in every model,
    /// and no geometric assertion in this file would notice.
    ///
    /// Verified once against the real thing rather than only here: stamping
    /// both brushes unmasked, before and after this change, produced identical
    /// checksums over the whole affected box for both directions.
    #[test]
    fn full_freedom_admits_the_target_to_the_bit() {
        let mut rng = crate::testing::Noise::seeded(0x5ee_d10);
        for _ in 0..200_000 {
            // Values across the band and a little past it, since `target`
            // arrives clamped but `value` is whatever the field held.
            let value = INSIDE + (rng.below(1_000_001) as f32 / 1_000_000.0) * (OUTSIDE - INSIDE);
            let target = INSIDE + (rng.below(1_000_001) as f32 / 1_000_000.0) * (OUTSIDE - INSIDE);
            assert_eq!(
                admit(value, target, 1.0).to_bits(),
                target.to_bits(),
                "admit({value}, {target}, 1.0) did not return the target unchanged"
            );
        }
        // And it really does interpolate below that, or the branch above would
        // be hiding a mask that does nothing.
        assert!((admit(-3.0, 3.0, 0.5) - 0.0).abs() < 1.0e-6);
        assert_eq!(admit(-3.0, 3.0, 0.0), -3.0);
    }

    /// **A half-protected voxel must get half the stroke, and for the two
    /// brushes that blend toward a PLANE it did not.**
    ///
    /// The mask enters as a factor on the brush weight, and for a lerp toward a
    /// target that is the right place for it -- as long as the target is in
    /// range. Flatten and Clay blend toward the signed distance to the stroke's
    /// reference plane, in voxels, which is unbounded: a voxel near the edge of
    /// a wide brush on a curved surface can be tens of voxels from that plane.
    /// The blend then overshoots the narrow band by so much that halving it
    /// still overshoots, and the clamp in `edit_voxels_where` puts both the
    /// masked and the unmasked result on the same band edge. The mask does
    /// nothing at all for those voxels.
    ///
    /// Measured before the fix: 505 of 15,536 moved Flatten voxels and 2,783 of
    /// 28,444 Clay voxels took the FULL unmasked effect through half
    /// protection.
    ///
    /// **`a_fully_masked_block_feels_no_brush_at_all` cannot see this.** Its
    /// half-protected arm asserts only that the result differs from both the
    /// untouched fixture and the unmasked stamp -- which is true of a result
    /// that is 99% of the way to the unmasked one. This asserts the fraction.
    ///
    /// Smooth is the control: it blends toward a local average, which is in
    /// band by construction, so it was always right and must stay right.
    /// Smooth has a bump on the ball to take away: a brush this big and this
    /// strong reaches past the six neighbours (`brush::reach`), and over the
    /// bare ball that leaves the surface where it is.
    #[test]
    fn a_half_masked_stroke_moves_a_voxel_half_way() {
        // A byte of 127 out of 255 leaves `1.0 - 127/255` of the stroke.
        const HELD: u8 = PROTECTED / 2;
        let free = 1.0 - HELD as f32 / 255.0;

        let at = ON_THE_BALL;
        // Wide enough that the reference plane is far from the voxels at the
        // rim, which is the only place the overshoot happens.
        let radius = 24.0;
        let reach = Vec3::splat(radius + 2.0);
        let (lo, hi) = ball().voxel_bounds(at - reach, at + reach);

        for kind in [BrushKind::Flatten, BrushKind::Clay, BrushKind::Smooth] {
            for direction in [BrushDirection::Add, BrushDirection::Subtract] {
                let brush = Brush { kind, radius, strength: 1.0, ..Brush::default() };
                let fixture = || {
                    let mut volume = ball();
                    if kind == BrushKind::Smooth {
                        let bump = Vec3::splat(9.0);
                        let (low, high) = volume.voxel_bounds(at - bump, at + bump);
                        volume.edit_voxels(low, high, |_, position, value| {
                            value.min(position.distance(at) - 6.0)
                        });
                        volume.take_dirty(&mut Vec::new());
                    }
                    volume
                };
                let untouched = fixture();
                let normal = untouched.gradient_world(at);
                let stamp = stamp_at(at, normal, direction);

                let mut unmasked = fixture();
                brush.apply(&mut unmasked, &stamp, &mut BrushScratch::new());

                let mut masked = fixture();
                paint_bricks(&mut masked, lo, hi, |_| HELD);
                brush.apply(&mut masked, &stamp, &mut BrushScratch::new());

                let mut moved = 0usize;
                let mut worst = 0.0f32;
                let mut worst_at = None;
                for z in lo.z..=hi.z {
                    for y in lo.y..=hi.y {
                        for x in lo.x..=hi.x {
                            let cell = IVec3::new(x, y, z);
                            let was = untouched.sample_voxel(cell);
                            let full = unmasked.sample_voxel(cell);
                            // Only voxels the stroke actually moved can say
                            // anything about what a fraction of it does.
                            if (full - was).abs() < 0.05 {
                                continue;
                            }
                            moved += 1;
                            let got = masked.sample_voxel(cell);
                            let want = was + (full - was) * free;
                            if (got - want).abs() > worst {
                                worst = (got - want).abs();
                                worst_at = Some((cell, was, full, got, want));
                            }
                        }
                    }
                }

                assert!(moved > 100, "{kind} {direction:?} moved only {moved} voxels unmasked");
                assert!(
                    worst < 1.0e-3,
                    "{kind} {direction:?}: a half protected voxel is {worst} away from half \
                     the stroke, worst at {worst_at:?}"
                );
            }
        }
    }

    /// A ball small enough that one brush can empty whole bricks of it, sitting
    /// on the brick lattice so that emptying it saturates bricks rather than
    /// leaving every one of them straddling the surface.
    fn small_ball() -> Volume {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::splat(16.0), 20.0);
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// A solid half space `x <= 0`, as a real distance field.
    ///
    /// [`slab`] cannot serve here either, and for a second reason: it clones one
    /// transition brick into every brick column that straddles the surface, so
    /// its zero crossing is not where `surface` says it is. That is harmless to
    /// the On-against-Off comparisons it was written for, which only ever ask
    /// the two paths to agree, and fatal to anything that measures where the
    /// surface actually ended up.
    fn half_space() -> Volume {
        let mut volume = Volume::new(1.0);
        volume.edit_voxels(IVec3::new(-24, -40, -40), IVec3::new(32, 40, 40), |_, position, _| {
            position.x
        });
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// A masked carving stroke still saturates the bricks it is allowed to
    /// carve, so they still qualify for the collapse that releases their
    /// 128 KB.
    ///
    /// The failure this rules out is a slow one rather than a wrong picture:
    /// masking that leaves bricks dense and part way through the band where an
    /// unmasked carve would have emptied them, so the allocations pile up over
    /// a session and nothing ever releases them.
    #[test]
    fn a_masked_carving_stroke_still_leaves_bricks_is_collapsible_accepts() {
        let at = Vec3::splat(16.0);
        // Wide enough that whole bricks sit well inside the falloff, which is
        // what it takes to saturate one: a brick is 32 voxels across, so its
        // corners are 27.7 from its centre and a brush that only just covers it
        // leaves them at a weight that never fills the band.
        let brush =
            Brush { kind: BrushKind::Inflate, radius: 48.0, strength: 0.9, ..Brush::default() };

        let carve = |masked: bool| {
            let mut volume = small_ball();
            if masked {
                // The near half in X, so the stroke has both something it may
                // carve and something it may not.
                protect_bricks(
                    &mut volume,
                    IVec3::new(-8, -8, -8),
                    IVec3::new(15, 40, 40),
                    PROTECTED,
                );
                volume.mask_mut().collapse();
            }
            let mut scratch = BrushScratch::new();
            for _ in 0..20 {
                brush.apply(
                    &mut volume,
                    &stamp_at(at, Vec3::X, BrushDirection::Subtract),
                    &mut scratch,
                );
            }
            let collapsible = volume
                .brick_coords()
                .filter(|coord| match volume.brick(*coord) {
                    Some(brick @ Brick::Dense(_)) => brick.is_collapsible().is_some(),
                    _ => false,
                })
                .count();
            (collapsible, volume.stats().dense_bricks)
        };

        let (plain_collapsible, plain_dense) = carve(false);
        let (masked_collapsible, masked_dense) = carve(true);

        assert!(
            plain_collapsible > 0,
            "the unmasked carve saturated nothing, so this test cannot tell a mistake from a pass"
        );
        assert!(
            masked_collapsible > 0,
            "a masked carve left no dense brick the collapse would accept, against \
             {plain_collapsible} unmasked"
        );
        assert!(
            masked_dense <= plain_dense,
            "masking made MORE dense bricks than not masking at all: {masked_dense} against \
             {plain_dense}"
        );
    }

    /// Thirty overlapping stamps through a half mask move the surface about
    /// half as far.
    ///
    /// A QUANTITATIVE claim, which is the whole of its value: "the masked
    /// result lies between the old surface and the new one" is satisfied by a
    /// mask read at the wrong strength, a mask applied on the first stamp and
    /// then forgotten, or a mask resolved from a neighbouring brick over a
    /// stroke that walks across brick boundaries. All three move the ratio well
    /// outside the window below, and the last of them is the reason this is
    /// thirty stamps rather than one.
    ///
    /// **It does NOT catch the comb-filter spelling of the multiply, and the
    /// plan expected it to.** Measured this session: replacing the scaled
    /// displacement with `value + (drawn - value) * free` leaves this ratio
    /// unchanged to three figures, because a domain warp over a locally linear
    /// field differs from a blend toward that same warp only to second order in
    /// the shift, and Draw's shift is a fraction of a voxel. The blend IS
    /// caught, by
    /// `a_masked_move_gesture_ends_where_the_drag_ended_however_many_events_it_took`,
    /// where a whole gesture's displacement compounds across events instead of
    /// being recomputed from a locked copy -- also measured, at 0.33 against a
    /// tolerance of 0.001.
    #[test]
    fn thirty_stamps_through_a_half_mask_move_the_surface_about_half_as_far() {
        let at = Vec3::ZERO;
        let radius = 12.0;
        let reach = Vec3::splat(radius + 2.0);
        let (lo, hi) = half_space().voxel_bounds(at - reach, at + reach);
        let brush = Brush { kind: BrushKind::Draw, radius, strength: 0.08, ..Brush::default() };

        // Where the surface sits along X at a point across the stamp, found by
        // marching rather than assumed, because the whole question is where the
        // surface ended up.
        let surface_x = |volume: &Volume, y: f32| {
            let mut last = -16.0_f32;
            for step in 0..4000 {
                let x = -16.0 + step as f32 * 0.01;
                if volume.sample_world(Vec3::new(x, y, 0.0)) >= 0.0 {
                    return last;
                }
                last = x;
            }
            last
        };

        // Peak to trough of the profile across the stamp: the crest under the
        // brush against the untouched surface out past its rim.
        let peak_to_trough = |volume: &Volume| {
            let mut lowest = f32::MAX;
            let mut highest = f32::MIN;
            for step in -16..=16 {
                let height = surface_x(volume, step as f32);
                lowest = lowest.min(height);
                highest = highest.max(height);
            }
            highest - lowest
        };

        let stroke = |protection: Option<u8>| {
            let mut volume = half_space();
            if let Some(value) = protection {
                protect_bricks(&mut volume, lo, hi, value);
                volume.mask_mut().collapse();
            }
            let mut scratch = BrushScratch::new();
            for _ in 0..30 {
                brush.apply(&mut volume, &stamp_at(at, Vec3::X, BrushDirection::Add), &mut scratch);
            }
            peak_to_trough(&volume)
        };

        // 128 and not 127.5: protection is an integer, so the closest a half
        // mask gets to exactly half is one part in 255 away from it.
        const HALF: u8 = 128;
        let free = (u8::MAX - HALF) as f32 / u8::MAX as f32;

        let whole = stroke(None);
        let halved = stroke(Some(HALF));
        assert!(whole > 0.5, "the unmasked stroke barely moved the surface: {whole} voxels");

        // A few percent and not a rounding: measured at 0.520 against the 0.498
        // the mask asks for. The residual is the warp saturating, not the mask
        // being wrong -- the full strength stroke carries the surface far
        // enough that the falloff where it now sits has fallen away, so it
        // advances slightly less than linearly while the half strength one
        // stays in the linear regime. The strength is deliberately low for that
        // reason: at 0.3 the same measurement gives 0.61, which says more about
        // saturation than about the mask.
        let ratio = halved / whole;
        assert!(
            (ratio - free).abs() < 0.05,
            "thirty stamps through a mask leaving {free} of the brush moved the surface \
             {halved} voxels against {whole} unmasked, a ratio of {ratio}"
        );
    }
}

#[cfg(test)]
mod move_tests;

// A Move under a mask, undone and redone (issue 424).
#[cfg(test)]
mod move_undo_tests;

#[cfg(test)]
mod tilt_tests {
    use super::*;

    #[test]
    fn an_upright_pen_leaves_the_normal_alone() {
        // The whole feature has to be invisible without a tablet.
        let normal = Vec3::new(0.3, 0.9, -0.2).normalize();
        assert_eq!(lean_normal(normal, Vec3::ZERO), normal);
    }

    #[test]
    fn leaning_rotates_the_normal_by_exactly_that_angle() {
        let normal = Vec3::Y;
        let angle = 0.4_f32;
        let tilted = lean_normal(normal, Vec3::X * angle);

        assert!((tilted.length() - 1.0).abs() < 1.0e-5, "the result must stay a unit vector");
        let measured = normal.dot(tilted).clamp(-1.0, 1.0).acos();
        assert!((measured - angle).abs() < 1.0e-4, "rotated by {measured} instead of {angle}");
        // And it leaned the way the pen did.
        assert!(tilted.x > 0.0, "leaned along minus X: {tilted:?}");
    }

    #[test]
    fn only_the_tangential_part_of_a_lean_steers() {
        let normal = Vec3::Y;
        // Leaning straight along the normal cannot mean anything directional.
        assert_eq!(lean_normal(normal, Vec3::Y * 0.5), normal);

        // A lean partly into the surface still steers by its tangential part,
        // rotating within the plane the pen is leaning in.
        let tilted = lean_normal(normal, Vec3::new(0.3, 0.3, 0.0));
        assert!(tilted.x > 0.0);
        assert!((tilted.length() - 1.0).abs() < 1.0e-5);
    }

    #[test]
    fn opposite_leans_give_opposite_results() {
        let normal = Vec3::Z;
        let left = lean_normal(normal, Vec3::X * 0.3);
        let right = lean_normal(normal, -Vec3::X * 0.3);
        assert!((left.x + right.x).abs() < 1.0e-5, "{left:?} against {right:?}");
        assert!((left.z - right.z).abs() < 1.0e-5);
    }

    #[test]
    fn a_leaning_pen_steers_where_the_clay_goes() {
        // The point of the whole thing: the same stroke on the same spot moves
        // material to a different place when the pen is leaned.
        let mut scratch = BrushScratch::new();
        let point = Vec3::new(24.0, 0.0, 0.0);
        let brush = Brush { kind: BrushKind::Draw, radius: 8.0, strength: 1.0, ..Brush::default() };

        let mut sculpt = |lean: Vec3| {
            let mut volume = Volume::new(1.0);
            volume.seed_sphere(Vec3::ZERO, 24.0);
            let normal = lean_normal(volume.gradient_world(point), lean);
            for _ in 0..6 {
                brush.apply(
                    &mut volume,
                    &Stamp::new(point, normal, BrushDirection::Add),
                    &mut scratch,
                );
            }
            // Where the material ended up, measured to one side of the stroke.
            volume.sample_world(point + Vec3::new(0.0, 6.0, 0.0))
        };

        let upright = sculpt(Vec3::ZERO);
        let leaned_towards = sculpt(Vec3::Y * 0.7);
        let leaned_away = sculpt(-Vec3::Y * 0.7);

        assert!(
            leaned_towards < upright,
            "leaning toward the probe should have pushed clay that way: {upright} then {leaned_towards}"
        );
        assert!(
            leaned_away > leaned_towards,
            "leaning the other way should not pile material in the same place"
        );
    }
}
