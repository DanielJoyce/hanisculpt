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

use glam::Vec3;

use crate::brick::{INSIDE, OUTSIDE};
use crate::pattern::Pattern;
use crate::region::FieldRegion;
use crate::volume::Volume;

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
// The classic path: one stamp of one of the six brushes.
mod classic;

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
