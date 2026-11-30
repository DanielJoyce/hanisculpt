// SPDX-License-Identifier: AGPL-3.0-only

//! World space overlay geometry: the brush cursor and the mirror planes.
//!
//! Both are built here, in the application, and handed to `hani-gpu` as plain
//! coloured vertices. `hani-core` never learns that a screen exists, and the
//! GPU crate never learns what a brush is.
//!
//! # Why the brush needs a cursor at all
//!
//! Before this there was none: nothing told you where the brush was or how big
//! it was until after you had pressed. Every sculpting tool draws a ring for the
//! same reason a pen has a visible nib.
//!
//! The ring is **pushed onto the surface** rather than drawn as a flat disc at
//! the hit point: the field is a signed distance, so `position - value *
//! gradient` walks toward the surface, and that is the difference between a ring
//! that wraps a form and a decal floating through it.
//!
//! It takes a few steps rather than one, and the reason is specific to this
//! engine. Distances are **clamped to the narrow band**, ±3 voxels, so however
//! far a point actually is from the surface one step can only ever move it three
//! voxels. A wide brush on a tight form starts further out than that: at a 10 mm
//! radius on a 20 mm ball the rim begins 2.36 mm off the surface, which is more
//! than the band carries at a 0.5 mm voxel. One step left the ring visibly
//! floating; see [`SURFACE_STEPS`].

use glam::Vec3;
use hani_core::{Brush, BrushDirection, FalloffCurve, MaskOp, MirrorAxis, Symmetry, Volume};
use hani_gpu::OverlayBatch;

use crate::theme::{self, linear};

/// Segments in a ring. Sixty four is smooth at any size the interface offers
/// and is still only 128 line vertices.
const RING_SEGMENTS: usize = 64;

/// Gradient steps used to settle a ring vertex onto the surface.
///
/// One is not enough: the narrow band clamp caps a single step at three voxels,
/// and a wide brush's rim starts further out than that. Four covers twelve
/// voxels, which is past anything the radius slider can ask for, and the loop
/// stops early once it is within a tenth of a voxel.
const SURFACE_STEPS: usize = 4;

/// How far outside the model a mirror plane reaches, as a fraction of the
/// model's bounding radius. Enough to read as a plane rather than as a patch.
const PLANE_OVERSHOOT: f32 = 1.25;

/// Opacity of a mirror plane. Low on purpose: it is a reference, and it sits in
/// front of the thing being worked on.
const PLANE_ALPHA: f32 = 0.10;

/// What the pointer is currently doing, which the ring's colour reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorMood {
    /// Adding material.
    Add,
    /// Removing it — `ctrl`, or the eraser end of the stylus.
    Subtract,
    /// Mid gesture, resizing the brush rather than sculpting with it.
    Sizing,
    /// Over a body that is not the active one, where a press SELECTS rather
    /// than sculpts.
    ///
    /// **This overrides the add/subtract pair rather than sitting beside it.**
    /// Holding ctrl over another body would otherwise draw the red ring that
    /// means "this takes away" over a press that takes nothing away at all.
    ///
    /// Drawn as an unfilled ring — the outer ring alone, in a neutral colour —
    /// and deliberately not as a fourth hue: the three hues are spent, and the
    /// difference this is reporting is a verb rather than an intensity.
    Selecting,
    /// Painting protection in. The mask tool's plain left drag.
    ///
    /// **A hue outside the matcap's own gamut**, which is the same argument the
    /// mask's viewport tint is made on: the clay is deliberately warm, its
    /// coolest pixel is a fill-lit cavity at `b - r = +17`, and a ring that
    /// merely desaturates would read as "a bit darker" rather than as a
    /// different tool. A cool blue at full saturation cannot be mistaken for
    /// anything the model can be.
    Masking,
    /// Taking it away — `ctrl`, `alt`, or the eraser end of the stylus.
    ///
    /// Not [`CursorMood::Subtract`]'s red. Red means "this removes material",
    /// and unmasking removes no material at all — it is the *reverse* of the
    /// blue ring beside it, so it is drawn as the pale end of the same hue
    /// rather than as a different one. Add and Subtract can afford two hues
    /// because they really are two things; these two are one thing and its
    /// inverse.
    Unmasking,
}

/// The distance, as a fraction of the radius, at which a falloff curve has
/// fallen to half weight.
///
/// Drawn as an inner ring, which is ZBrush's Focal Shift readout: it is what
/// makes the four curves legible as shapes rather than as four names. Found by
/// bisection rather than by a table per curve, so adding a curve to
/// [`FalloffCurve`] cannot leave a stale number here.
fn half_weight_distance(falloff: FalloffCurve) -> f32 {
    let (mut low, mut high) = (0.0f32, 1.0f32);
    // Twenty steps resolves to about one part in a million, far finer than a
    // pixel at any radius the interface offers.
    for _ in 0..20 {
        let middle = (low + high) * 0.5;
        if falloff.weight(middle) > 0.5 {
            low = middle;
        } else {
            high = middle;
        }
    }
    (low + high) * 0.5
}

/// Two unit vectors spanning the plane across `normal`.
fn tangent_frame(normal: Vec3) -> (Vec3, Vec3) {
    let normal = normal.normalize_or(Vec3::Y);
    // Cross with whichever world axis the normal is least aligned with, so the
    // product never collapses.
    let a = normal.abs();
    let axis = if a.x <= a.y && a.x <= a.z {
        Vec3::X
    } else if a.y <= a.z {
        Vec3::Y
    } else {
        Vec3::Z
    };
    let u = normal.cross(axis).normalize_or(Vec3::X);
    (u, normal.cross(u).normalize_or(Vec3::Z))
}

/// How near nought, in voxels, the field has to be for a ring point to be on
/// the surface. A tenth of a voxel is closer than a pixel at any sane zoom.
const ON_SURFACE: f32 = 0.1;

/// How much fainter a stretch of the ring with no surface under it is drawn.
const OFF_MODEL_ALPHA: f32 = 0.35;

/// Where a point of the ring is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
enum RingPoint {
    /// On the surface the mesher draws.
    On(Vec3),
    /// On the ring's own flat circle: there is no surface under it.
    Off(Vec3),
}

impl RingPoint {
    fn at(self) -> Vec3 {
        match self {
            RingPoint::On(at) | RingPoint::Off(at) => at,
        }
    }
}

/// Whether `at`, where the field reads within a tenth of a voxel of nought,
/// is on the surface the mesher draws: the field changes sign within half a
/// voxel either way along `way` (the gradient the walk last stepped down,
/// or the ring's axis), inside being below nought and nought outside as the
/// mesher has it. Where the field is lowered toward nought and not through
/// it, between two shapes set down near each other with a soft join (issue
/// 240), it does not, and the walk's point is not on the surface however
/// near nought it reads.
fn settled(volume: &Volume, at: Vec3, way: Vec3) -> bool {
    let half = way * (volume.voxel_size() * 0.5);
    let inside = |point: Vec3| volume.sample_world(point) < 0.0;
    inside(at - half) != inside(at + half)
}

/// Put a point of the ring onto the surface, or onto the ring's flat circle
/// where there is no surface under it.
///
/// First a walk down the gradient, a few steps: each step can move at most
/// [`hani_core::NARROW_BAND`] voxels because that is where the field
/// saturates, so a single step is not enough for a wide brush on a tight
/// form. Where the walk lands on the surface the mesher draws, that is the
/// point.
///
/// Issue 240, the maintainer: "the brush cursor doesn't always project to
/// the surface", with pictures of a ring in spikes and in mid air. The walk
/// alone stopped wherever the field read under a tenth of a voxel, which
/// between two soft-joined shapes is a sheet in the air; and where the field
/// is flat (past the band, out over a gap or off the model's edge) the
/// gradient falls back to `+Y`, and four steps of three voxels each drew a
/// spike twelve voxels long.
///
/// So a walk that does not land is followed by the pick's own question
/// ([`hani_core::raycast`], which steps by the stored distance and crosses
/// empty bricks whole, and stops only where the field is below nought):
/// first down the walk's gradient where it ended in the band, and then
/// down the ring's axis from `reach` above the point to `reach` below it. Where it meets the surface, that is the point;
/// where it does not, the point stays where it is on the flat circle, and
/// the ring is drawn fainter there.
fn onto_surface(volume: &Volume, at: Vec3, across: Vec3, reach: f32) -> RingPoint {
    let voxel_size = volume.voxel_size();
    let mut walked = at;
    let mut way = across;
    for step in 0..SURFACE_STEPS {
        let value = volume.sample_world(walked);
        if !value.is_finite() {
            break;
        }
        // Past the band the field is flat and its gradient says nothing:
        // the walk would go up `+Y`. The ray down the axis finds the
        // surface, or that there is none.
        if step == 0 && value.abs() >= hani_core::NARROW_BAND {
            return down_the_axis(volume, at, across, reach);
        }
        if value.abs() < ON_SURFACE {
            if settled(volume, walked, way) {
                return RingPoint::On(walked);
            }
            break;
        }
        way = volume.gradient_world(walked);
        walked -= way * (value * voxel_size);
    }
    // A walk that ends in the band without landing, as at a sharp edge
    // where it zigzags, is finished by a ray down its gradient, the way the
    // surface is, for as far as the band reaches.
    let value = volume.sample_world(walked);
    if value.is_finite() && value.abs() < hani_core::NARROW_BAND {
        let way = volume.gradient_world(walked) * value.signum();
        let band = hani_core::NARROW_BAND * voxel_size;
        let from = walked + way * if value < 0.0 { band } else { 0.0 };
        if let Some(hit) = hani_core::raycast(volume, from, -way, band * 2.0)
            && hit.distance > 0.0
        {
            return RingPoint::On(hit.position);
        }
    }
    down_the_axis(volume, at, across, reach)
}

/// The surface under `at` along the ring's axis, from `reach` above it to
/// `reach` below, as the pick finds it; or `at` itself, off the model.
fn down_the_axis(volume: &Volume, at: Vec3, across: Vec3, reach: f32) -> RingPoint {
    let from = at + across * reach;
    match hani_core::raycast(volume, from, -across, reach * 2.0) {
        // A ray that starts inside the model reports where it starts.
        Some(hit) if hit.distance > 0.0 => RingPoint::On(hit.position),
        _ => RingPoint::Off(at),
    }
}

/// A ring of the given radius around a surface point, following the surface.
///
/// Every segment is drawn, so the ring is always whole and always the
/// brush's size: one with an end off the model fainter.
fn push_ring(
    batch: &mut OverlayBatch,
    volume: &Volume,
    centre: Vec3,
    normal: Vec3,
    radius: f32,
    colour: [f32; 4],
) {
    if radius <= 0.0 {
        return;
    }
    let (u, v) = tangent_frame(normal);
    let across = normal.normalize_or(Vec3::Y);
    // As far as the rim of a ball of the ring's radius falls away from its
    // tangent plane, and a few voxels more.
    let reach = radius + volume.voxel_size() * 4.0;
    let point = |step: usize| {
        let angle = step as f32 / RING_SEGMENTS as f32 * std::f32::consts::TAU;
        let (sin, cos) = angle.sin_cos();
        onto_surface(volume, centre + (u * cos + v * sin) * radius, across, reach)
    };
    let faint = [colour[0], colour[1], colour[2], colour[3] * OFF_MODEL_ALPHA];
    let first = point(0);
    let mut previous = first;
    for step in 1..=RING_SEGMENTS {
        let next = if step == RING_SEGMENTS { first } else { point(step) };
        let shade = match (previous, next) {
            (RingPoint::On(_), RingPoint::On(_)) => colour,
            _ => faint,
        };
        batch.push_line(previous.at(), next.at(), shade);
        previous = next;
    }
}

/// Rebuild the whole world overlay for one frame.
///
/// Clears and refills `batch` rather than returning a new one, because this runs
/// on input events and the per frame path must not allocate.
///
/// `volume` is the body the pick returned rather than the active one, which is
/// what keeps the ring on the surface it is actually over. Building it against
/// a volume that does not contain the point is worse than stale: far from any
/// surface `sample_world` returns the clamped outside value and `gradient_world`
/// falls through `try_normalize` to `Vec3::Y`, so `onto_surface` would draw a
/// confident flat ring three millimetres below nothing.
///
/// `mirror_centre` is where the enabled mirror planes are drawn, and it is the
/// same number the engine mirrors about — see `MIRROR_CENTRE`. Drawing them at
/// the world origin regardless would be a promise the sculpt does not keep the
/// day the centre moves.
///
/// `hover` is the surface point under the pointer, or `None` when the pointer is
/// off the model — in which case there is no ring, which is itself the useful
/// signal that a press would do nothing.
#[allow(clippy::too_many_arguments)]
pub fn build(
    batch: &mut OverlayBatch,
    volume: &Volume,
    brush: &Brush,
    symmetry: Symmetry,
    mirror_centre: Vec3,
    hover: Option<Vec3>,
    mood: CursorMood,
    model_radius: f32,
) {
    batch.clear();

    // --- mirror planes ----------------------------------------------------
    // Only the enabled ones, which is the whole point: turning on X should show
    // where X cuts. Drawn first so the ring reads over them.
    //
    // All three share the accent rather than getting a colour each: the tokens
    // hold no second and third hue, the strip already says which axes are on,
    // and a plane's orientation says which one it is.
    let reach = (model_radius * PLANE_OVERSHOOT).max(1.0);
    let plane_colour = linear(theme::ACCENT, PLANE_ALPHA);
    // In the symmetry's frame, which is the body's own: the planes move and
    // turn with it. See `app/symmetry_frame.rs`.
    let frame = symmetry.frame();
    let mirror_centre = frame.origin + mirror_centre;
    let turn = |along: Vec3| frame.rotation * along;
    for axis in MirrorAxis::ALL {
        if !symmetry.axis(axis) {
            continue;
        }
        // The two axes of the frame the plane spans.
        let (u, v) = match axis {
            MirrorAxis::X => (turn(Vec3::Y), turn(Vec3::Z)),
            MirrorAxis::Y => (turn(Vec3::X), turn(Vec3::Z)),
            MirrorAxis::Z => (turn(Vec3::X), turn(Vec3::Y)),
        };
        batch.push_quad(
            mirror_centre + (-u - v) * reach,
            mirror_centre + (u - v) * reach,
            mirror_centre + (u + v) * reach,
            mirror_centre + (-u + v) * reach,
            plane_colour,
        );
    }
    // Radial copies: a half plane out from the axis at each copy's start,
    // fainter than a mirror's. See `app/radial.rs`.
    let copies = symmetry.radial();
    if copies > 1 {
        let (along, out) = match symmetry.radial_axis() {
            MirrorAxis::X => (Vec3::X, Vec3::Y),
            MirrorAxis::Y => (Vec3::Y, Vec3::X),
            MirrorAxis::Z => (Vec3::Z, Vec3::X),
        };
        let spoke_colour = linear(theme::ACCENT, PLANE_ALPHA * 0.6);
        for k in 0..copies {
            let angle = std::f32::consts::TAU * f32::from(k) / f32::from(copies);
            let side = turn(glam::Quat::from_axis_angle(along, angle) * out);
            let up = turn(along);
            batch.push_quad(
                mirror_centre - up * reach,
                mirror_centre + up * reach,
                mirror_centre + up * reach + side * reach,
                mirror_centre - up * reach + side * reach,
                spoke_colour,
            );
        }
    }

    // --- the brush cursor -------------------------------------------------
    let Some(centre) = hover else {
        return;
    };
    let normal = volume.gradient_world(centre);
    let colour = match mood {
        CursorMood::Add => linear(theme::ACCENT, 0.95),
        // Red for removing material, which is the convention and reads instantly
        // as "this takes away".
        CursorMood::Subtract => linear(theme::ERROR, 0.95),
        CursorMood::Sizing => linear(theme::ACCENT_HOT, 1.0),
        CursorMood::Selecting => linear(theme::TEXT, 0.95),
        CursorMood::Masking => linear(theme::MASK, 0.95),
        CursorMood::Unmasking => linear(theme::MASK_PALE, 0.95),
    };

    push_ring(batch, volume, centre, normal, brush.radius, colour);
    // The inner ring is where the brush has fallen to half strength. Skipped
    // when it would sit on top of the outer one -- and skipped entirely while a
    // press would only select, because there is no stroke for a falloff to
    // describe and the empty middle is what makes that ring read as unfilled.
    if mood == CursorMood::Selecting {
        return;
    }
    let inner = brush.radius * half_weight_distance(brush.falloff);
    if inner > brush.radius * 0.08 && inner < brush.radius * 0.92 {
        push_ring(batch, volume, centre, normal, inner, [colour[0], colour[1], colour[2], 0.45]);
    }
}

/// Which mood a cursor should have.
///
/// `selecting` is answered before the stroke direction because it overrides it:
/// see [`CursorMood::Selecting`]. Sizing outranks even that, because a sizing
/// gesture is not a press on anything.
///
/// `masking` is `Some` only while the mask tool is live, and it outranks the
/// add/subtract pair for the same reason `selecting` does: in mask mode a press
/// changes no geometry at all, so a ring saying "this adds" or "this removes"
/// would be describing a stroke that is not going to happen. It sits BELOW
/// sizing, because a sizing drag is not a press on anything whichever tool is
/// chosen. Blur takes the masking colour rather than a third: it is neither
/// adding protection nor taking it away, and the ring's job here is to say
/// which tool is live, which the strip's live `blur` label already qualifies.
pub fn mood(
    direction: BrushDirection,
    sizing: bool,
    selecting: bool,
    masking: Option<MaskOp>,
) -> CursorMood {
    if sizing {
        return CursorMood::Sizing;
    }
    if let Some(op) = masking {
        return match op {
            MaskOp::Lower => CursorMood::Unmasking,
            MaskOp::Raise | MaskOp::Blur => CursorMood::Masking,
        };
    }
    if selecting {
        return CursorMood::Selecting;
    }
    match direction {
        BrushDirection::Add => CursorMood::Add,
        BrushDirection::Subtract => CursorMood::Subtract,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hani_core::BrushKind;

    fn sphere() -> Volume {
        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::ZERO, 20.0);
        volume
    }

    fn brush(radius: f32, falloff: FalloffCurve) -> Brush {
        Brush { kind: BrushKind::Draw, radius, falloff, ..Brush::default() }
    }

    /// Every curve's half weight point, checked against the curve itself rather
    /// than against numbers written down here.
    #[test]
    fn the_inner_ring_sits_where_the_brush_is_at_half_strength() {
        for curve in FalloffCurve::ALL {
            let d = half_weight_distance(curve);
            assert!((0.0..=1.0).contains(&d), "{curve} gave {d}");
            assert!(
                (curve.weight(d) - 0.5).abs() < 1.0e-3,
                "{curve} is {} at {d}, not half",
                curve.weight(d)
            );
        }
    }

    /// Sharp concentrates toward the centre and wide spreads out, so their half
    /// weight rings must sit on opposite sides of the linear one. This is the
    /// property that makes the inner ring worth drawing.
    #[test]
    fn a_sharper_curve_has_a_tighter_inner_ring() {
        let sharp = half_weight_distance(FalloffCurve::Sharp);
        let linear_curve = half_weight_distance(FalloffCurve::Linear);
        let wide = half_weight_distance(FalloffCurve::Wide);
        assert!(sharp < linear_curve, "sharp {sharp} should be tighter than linear");
        assert!(wide > linear_curve, "wide {wide} should be broader than linear");
    }

    #[test]
    fn no_hover_means_no_ring_at_all() {
        let volume = sphere();
        let mut batch = OverlayBatch::default();
        build(
            &mut batch,
            &volume,
            &brush(3.0, FalloffCurve::Smooth),
            Symmetry::OFF,
            Vec3::ZERO,
            None,
            CursorMood::Add,
            20.0,
        );
        assert!(batch.is_empty(), "a pointer off the model should draw nothing");
    }

    #[test]
    fn the_ring_lands_on_the_surface_at_the_brush_radius() {
        let volume = sphere();
        let mut batch = OverlayBatch::default();
        let centre = Vec3::new(0.0, 0.0, 20.0);
        let radius = 4.0;
        build(
            &mut batch,
            &volume,
            &brush(radius, FalloffCurve::Smooth),
            Symmetry::OFF,
            Vec3::ZERO,
            Some(centre),
            CursorMood::Add,
            20.0,
        );

        assert!(!batch.lines.is_empty(), "the ring did not draw");
        let mut on_surface = 0;
        let mut at_radius = 0;
        for vertex in &batch.lines {
            let p = Vec3::from_array(vertex.position);
            // Pushed onto the surface, so the field should read near zero.
            if volume.sample_world(p).abs() < 1.0 {
                on_surface += 1;
            }
            // The outer ring is at the radius; the inner one is closer, so only
            // check that nothing exceeds it.
            let across = (p - centre).length();
            assert!(across <= radius * 1.2, "a ring vertex was {across} from the centre");
            if (across - radius).abs() < radius * 0.15 {
                at_radius += 1;
            }
        }
        assert!(on_surface > batch.lines.len() / 2, "most of the ring should lie on the surface");
        assert!(at_radius > 0, "no vertex sat at the brush radius");
    }

    /// The ring has to wrap a form rather than float through it, which is the
    /// whole reason for the Newton step.
    #[test]
    fn the_ring_follows_curvature_rather_than_staying_flat() {
        let volume = sphere();
        let mut batch = OverlayBatch::default();
        let centre = Vec3::new(0.0, 0.0, 20.0);
        // A radius large enough that a flat disc would visibly leave the sphere.
        build(
            &mut batch,
            &volume,
            &brush(10.0, FalloffCurve::Smooth),
            Symmetry::OFF,
            Vec3::ZERO,
            Some(centre),
            CursorMood::Add,
            20.0,
        );

        // A flat ring would keep every vertex at z = 20. Following the sphere
        // pulls the rim back toward the centre of the model.
        let deepest = batch.lines.iter().map(|v| v.position[2]).fold(f32::MAX, f32::min);
        assert!(deepest < 19.0, "the ring stayed flat: nearest z was {deepest}");
    }

    /// The outer ring alone, as a press that selects draws it, around `centre`.
    fn ring_of(volume: &Volume, centre: Vec3, radius: f32) -> OverlayBatch {
        let mut batch = OverlayBatch::default();
        build(
            &mut batch,
            volume,
            &brush(radius, FalloffCurve::Linear),
            Symmetry::OFF,
            Vec3::ZERO,
            Some(centre),
            CursorMood::Selecting,
            20.0,
        );
        batch
    }

    /// How the ring of `radius` at `centre` lies against the mesh: the
    /// segments drawn at full strength, those drawn faint, and the furthest
    /// from the mesh, in voxels, of the full segments' ends and middles (a
    /// middle less half its segment's length, which a chord across a convex
    /// edge is inside the solid by at most).
    /// Asserts the ring is whole and its faint points are on its flat circle.
    fn measured(volume: &Volume, centre: Vec3, radius: f32) -> (usize, usize, f32) {
        let truth = crate::mesh_truth::MeshTruth::of(volume);
        assert!(!truth.is_empty());
        let batch = ring_of(volume, centre, radius);
        assert_eq!(batch.lines.len(), RING_SEGMENTS * 2, "the ring is not whole");
        // The ring's own colour when a press would select, at full strength.
        let full = crate::theme::linear(crate::theme::TEXT, 0.95)[3];
        let normal = volume.gradient_world(centre);
        let (mut on, mut off, mut worst) = (0, 0, 0.0_f32);
        for segment in batch.lines.as_chunks::<2>().0 {
            let (a, b) =
                (Vec3::from_array(segment[0].position), Vec3::from_array(segment[1].position));
            if segment[0].colour[3] < full * 0.99 {
                off += 1;
                continue;
            }
            on += 1;
            worst = worst.max(truth.distance(a)).max(truth.distance(b));
            // A chord across a convex edge sits inside the solid by up to
            // half its length; past that, it is off the mesh.
            let length = a.distance(b) / volume.voxel_size();
            worst = worst.max(truth.distance((a + b) * 0.5) - length * 0.5);
        }
        // A faint stretch is on the ring's own circle.
        for vertex in &batch.lines {
            let at = Vec3::from_array(vertex.position);
            let flat = at - centre;
            let across = flat - normal * flat.dot(normal);
            if (across.length() - radius).abs() > radius * 0.01 {
                assert!(truth.distance(at) < 1.0, "a point {at} on neither");
            }
        }
        (on, off, worst)
    }

    /// Two rods side by side along z, 5.2 mm thick, a gap of about a
    /// millimetre between them, joined softly over three voxels as a shape
    /// set down in Sculpt is: the middle of the gap is lowered toward nought
    /// and not through it.
    fn soft_rods() -> Volume {
        crate::mesh_truth::fixtures::soft_rods()
    }

    /// Issue 240: "the brush cursor doesn't always project to the surface".
    /// Every segment of the ring drawn at full strength lies on the mesh,
    /// its ends and its middle, over the soft join's gap, where the field is
    /// lowered toward nought in the air, and past the rods' sides and end,
    /// where it is flat and the walk alone drew spikes along `+Y`. The ring
    /// is always whole: what has no surface under it is drawn faint on the
    /// ring's own circle. Measured against the mesh the mesher builds, and
    /// not by the test the code draws by.
    #[test]
    fn every_point_of_the_ring_is_on_the_mesh_or_on_its_own_circle() {
        let volume = soft_rods();
        for (centre, radius, least) in [
            (Vec3::new(-3.1, 2.6, 0.0), 2.0, RING_SEGMENTS),
            (Vec3::new(-3.1, 2.6, 0.0), 3.0, RING_SEGMENTS / 2),
            (Vec3::new(-3.1, 2.6, 0.0), 5.0, RING_SEGMENTS / 4),
            (Vec3::new(3.1, 2.6, 4.0), 4.0, RING_SEGMENTS / 4),
            (Vec3::new(-3.1, 2.6, 7.0), 6.0, RING_SEGMENTS / 8),
        ] {
            assert!(volume.sample_world(centre).abs() < 0.2, "{centre} is not on a rod");
            let (on, off, worst) = measured(&volume, centre, radius);
            eprintln!("ring of {radius} at {centre}: {on} on, {off} faint, {worst:.2} voxels off");
            assert!(on >= least, "a ring of {radius} at {centre} drew only {on} on the model");
            assert!(worst <= 0.75, "a ring of {radius} at {centre} is {worst} voxels off the mesh");
        }
    }

    /// Issue 240: a ring wrapping over the edge of a box whose faces lie on
    /// the lattice's planes, where the voxels of the faces hold exactly
    /// nought, is whole and on the mesh, as one on a box off the planes is.
    #[test]
    fn a_ring_wraps_over_the_edge_of_a_face_on_a_lattice_plane() {
        for half in [12.0_f32, 12.13] {
            let volume = crate::mesh_truth::fixtures::box_at(half);
            for x in [half - 1.5, half - 1.0] {
                let (on, off, worst) = measured(&volume, Vec3::new(x, 0.0, half), 2.0);
                assert_eq!((on, off), (RING_SEGMENTS, 0), "the box at {half}, centre {x}");
                assert!(worst <= 0.75, "the box at {half}, centre {x}: {worst} voxels off");
            }
        }
    }

    /// A brush larger than the body: the ring is still whole and the
    /// brush's size, faint where it leaves the body.
    #[test]
    fn a_brush_larger_than_the_body_still_draws_its_ring() {
        let mut volume = Volume::new(0.1);
        volume.seed_sphere(Vec3::ZERO, 3.0);
        let top = Vec3::new(0.0, 3.0, 0.0);
        for radius in [5.0_f32, 10.0] {
            let (on, off, _) = measured(&volume, top, radius);
            assert_eq!(on + off, RING_SEGMENTS, "a ring of {radius}");
            assert!(off > RING_SEGMENTS / 2, "a ring of {radius} over a ball of 3 drew {on} on it");
        }
    }

    /// The ring as it was drawn before issue 240: the walk alone, every
    /// point drawn where it stopped. For [`what_the_ring_costs`].
    fn old_ring(batch: &mut OverlayBatch, volume: &Volume, centre: Vec3, radius: f32) {
        let walk = |at: Vec3| {
            let mut at = at;
            for _ in 0..SURFACE_STEPS {
                let value = volume.sample_world(at);
                if value.abs() < 0.1 {
                    break;
                }
                at -= volume.gradient_world(at) * (value * volume.voxel_size());
            }
            at
        };
        let normal = volume.gradient_world(centre);
        let (u, v) = tangent_frame(normal);
        for r in [radius, radius * 0.5] {
            let point = |step: usize| {
                let angle = step as f32 / RING_SEGMENTS as f32 * std::f32::consts::TAU;
                walk(centre + (u * angle.cos() + v * angle.sin()) * r)
            };
            let mut previous = point(0);
            for step in 1..=RING_SEGMENTS {
                let next = point(step % RING_SEGMENTS);
                batch.push_line(previous, next, [1.0; 4]);
                previous = next;
            }
        }
    }

    /// What the ring costs a pointer move, before issue 240 and now, timed
    /// in turn in one process: on a ball of 3 mm at 0.1 mm a voxel, the
    /// centre on top, where a large brush is larger than the body, and on
    /// the ball the application opens with. Both rings, release, least of
    /// ten. A measurement, run by hand:
    /// `cargo test --release -p hani-app -- --ignored what_the_ring_costs --nocapture`.
    #[test]
    #[ignore = "a measurement, run by hand"]
    fn what_the_ring_costs() {
        let mut small = Volume::new(0.1);
        small.seed_sphere(Vec3::ZERO, 3.0);
        let mut large = Volume::new(0.25);
        large.seed_sphere(Vec3::ZERO, 30.0);
        for (what, volume, top) in
            [("a ball of 3 mm", &small, 3.0_f32), ("a ball of 30 mm", &large, 30.0)]
        {
            let centre = Vec3::new(0.0, top, 0.0);
            for radius in [2.0_f32, 5.0, 10.0] {
                let mut batch = OverlayBatch::default();
                let (mut before, mut now) = (f64::MAX, f64::MAX);
                for _ in 0..10 {
                    batch.clear();
                    let started = web_time::Instant::now();
                    old_ring(&mut batch, volume, centre, radius);
                    before = before.min(started.elapsed().as_secs_f64() * 1000.0);
                    let started = web_time::Instant::now();
                    build(
                        &mut batch,
                        volume,
                        &brush(radius, FalloffCurve::Linear),
                        Symmetry::OFF,
                        Vec3::ZERO,
                        Some(centre),
                        CursorMood::Add,
                        20.0,
                    );
                    now = now.min(started.elapsed().as_secs_f64() * 1000.0);
                }
                eprintln!("{what}, {radius} mm: before {before:.3} ms, now {now:.3} ms");
            }
        }
    }

    #[test]
    fn only_the_enabled_mirror_planes_are_drawn() {
        let volume = sphere();
        let mut batch = OverlayBatch::default();
        let quad_vertices = 6;

        for (symmetry, expected) in [
            (Symmetry::OFF, 0),
            (Symmetry::X, 1),
            (Symmetry::OFF.with_axis(MirrorAxis::Y, true), 1),
            (Symmetry::X.with_axis(MirrorAxis::Z, true), 2),
        ] {
            build(
                &mut batch,
                &volume,
                &brush(3.0, FalloffCurve::Smooth),
                symmetry,
                Vec3::ZERO,
                None,
                CursorMood::Add,
                20.0,
            );
            assert_eq!(
                batch.surfaces.len(),
                expected * quad_vertices,
                "{} should draw {expected} plane(s)",
                symmetry.label()
            );
        }
    }

    #[test]
    fn a_mirror_plane_lies_on_its_own_axis_and_reaches_past_the_model() {
        let volume = sphere();
        let mut batch = OverlayBatch::default();
        let model_radius = 20.0;
        build(
            &mut batch,
            &volume,
            &brush(3.0, FalloffCurve::Smooth),
            Symmetry::X,
            Vec3::ZERO,
            None,
            CursorMood::Add,
            model_radius,
        );

        let mut reach: f32 = 0.0;
        for vertex in &batch.surfaces {
            let p = Vec3::from_array(vertex.position);
            assert_eq!(p.x, 0.0, "the X mirror plane left the x = 0 plane");
            reach = reach.max(p.length());
        }
        assert!(reach > model_radius, "the plane stopped inside the model: {reach}");
    }

    #[test]
    fn carving_and_sizing_change_the_cursor_colour() {
        let volume = sphere();
        let centre = Vec3::new(0.0, 0.0, 20.0);
        let colour_for = |mood| {
            let mut batch = OverlayBatch::default();
            build(
                &mut batch,
                &volume,
                &brush(3.0, FalloffCurve::Smooth),
                Symmetry::OFF,
                Vec3::ZERO,
                Some(centre),
                mood,
                20.0,
            );
            batch.lines[0].colour
        };

        let add = colour_for(CursorMood::Add);
        assert_ne!(add, colour_for(CursorMood::Subtract), "carving looks like adding");
        assert_ne!(add, colour_for(CursorMood::Sizing), "sizing looks like adding");
        // The two mask rings against everything else and against each other.
        // Masking sharing a colour with adding is the failure this is really
        // about: it would say "this stroke changes the model" over one that
        // changes no geometry at all.
        let masking = colour_for(CursorMood::Masking);
        let unmasking = colour_for(CursorMood::Unmasking);
        assert_ne!(masking, add, "masking looks like adding");
        assert_ne!(masking, colour_for(CursorMood::Subtract), "masking looks like carving");
        assert_ne!(masking, unmasking, "unmasking looks like masking");
        assert_ne!(unmasking, colour_for(CursorMood::Subtract), "unmasking looks like carving");
    }

    #[test]
    fn the_mood_follows_the_stroke_direction_unless_sizing() {
        assert_eq!(mood(BrushDirection::Add, false, false, None), CursorMood::Add);
        assert_eq!(mood(BrushDirection::Subtract, false, false, None), CursorMood::Subtract);
        // Sizing wins: mid gesture the pointer is not sculpting at all, so the
        // direction it would have used is not what the ring should report.
        assert_eq!(mood(BrushDirection::Add, true, false, None), CursorMood::Sizing);
        assert_eq!(mood(BrushDirection::Subtract, true, false, None), CursorMood::Sizing);
        // And over a body that is not the active one the press selects, which
        // outranks the direction and is outranked by sizing.
        assert_eq!(mood(BrushDirection::Subtract, false, true, None), CursorMood::Selecting);
        assert_eq!(mood(BrushDirection::Add, true, true, None), CursorMood::Sizing);
    }

    /// Mask mode outranks the stroke direction, and is outranked by sizing.
    ///
    /// The first half is the one worth pinning: in mask mode a press changes no
    /// geometry, so an Add or Subtract ring would be describing a stroke that is
    /// not going to happen -- and `stroke_direction` is still computed and still
    /// passed, because the caller has no reason to suppress it.
    #[test]
    fn the_mask_tool_owns_the_ring_whichever_way_the_brush_is_pointing() {
        for direction in [BrushDirection::Add, BrushDirection::Subtract] {
            assert_eq!(mood(direction, false, false, Some(MaskOp::Raise)), CursorMood::Masking);
            assert_eq!(mood(direction, false, false, Some(MaskOp::Lower)), CursorMood::Unmasking);
            // Blur is neither adding protection nor taking it away, and the ring
            // says which tool is live rather than which of the three.
            assert_eq!(mood(direction, false, false, Some(MaskOp::Blur)), CursorMood::Masking);
            // A sizing drag is not a press on anything, whichever tool is live.
            assert_eq!(mood(direction, true, false, Some(MaskOp::Raise)), CursorMood::Sizing);
        }
    }
}
