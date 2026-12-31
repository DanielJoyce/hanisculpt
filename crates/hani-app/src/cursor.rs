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
use hani_core::brush::compound::Profile;
use hani_core::{Brush, BrushDirection, MaskOp, MirrorAxis, Sampler, Symmetry, Volume};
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
    /// Removing it: `ctrl`, or the eraser end of the stylus.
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
    /// Drawn as an unfilled ring (the outer ring alone, in a neutral colour)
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
    /// Taking it away: `ctrl`, `alt`, or the eraser end of the stylus.
    ///
    /// Not [`CursorMood::Subtract`]'s red. Red means "this removes material",
    /// and unmasking removes no material at all: it is the *reverse* of the
    /// blue ring beside it, so it is drawn as the pale end of the same hue
    /// rather than as a different one. Add and Subtract can afford two hues
    /// because they really are two things; these two are one thing and its
    /// inverse.
    Unmasking,
}

/// The distance, as a fraction of the radius, at which a cross-section has
/// fallen to half weight.
///
/// Drawn as an inner ring, which is ZBrush's Focal Shift readout: it is what
/// makes the shapes legible as shapes rather than as names, and where a flat
/// middle shows on the model. Found by bisection rather than by a table per
/// shape, so adding one cannot leave a stale number here.
fn half_weight_distance(profile: Profile) -> f32 {
    let (mut low, mut high) = (0.0f32, 1.0f32);
    // Twenty steps resolves to about one part in a million, far finer than a
    // pixel at any radius the interface offers.
    for _ in 0..20 {
        let middle = (low + high) * 0.5;
        if profile.weight(middle) > 0.5 {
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
/// It is dashed as well ([`DASH`]): under Add or Subtract the inner falloff
/// ring is drawn at 0.45, and a faint outer stretch at a third of 0.95 could
/// be taken for it (the second review of pull request 248).
const OFF_MODEL_ALPHA: f32 = 0.3;

/// A faint stretch of the ring is drawn as dashes this many segments long,
/// with gaps as long between them.
const DASH: usize = 2;

/// How far, in voxels, a point of the ring on the surface is drawn out of
/// it (the way out as its finding knows it). A point is on the field's surface, which is
/// up to 0.42 voxel from the mesher's flat facets (measured, over the rods);
/// the lines' depth bias toward the viewer is a few steps of the depth
/// buffer, a small part of that at a working distance, so a ring drawn on
/// the point went under the facets by turns and looked dashed: seen on
/// pictures from the viewport's renderer of the inner falloff ring over a
/// ball (`app/preview_pictures.rs`), where it could be taken for the faint
/// stretches, which are dashed on purpose. In a browser the lines have no
/// bias at all. Drawing only: where the point is measured is where it is.
pub(crate) const LIFT: f32 = 0.5;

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

/// How a point of the ring was put on the surface, for the tests that
/// count which way does the work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    /// The walk down the gradient landed.
    Walked,
    /// A ray in along the walk's gradient, from outside where the walk
    /// ended.
    AlongTheGradient,
    /// A ray down the ring's axis.
    DownTheAxis,
    /// Nothing: the point is on the ring's flat circle.
    Nowhere,
}

/// Whether `at`, where the field reads within a tenth of a voxel of nought,
/// is on the surface the mesher draws: the field changes sign within half a
/// voxel either way along `way` (the gradient the walk last stepped down,
/// or the ring's axis), inside being below nought and nought outside as the
/// mesher has it. Where the field is lowered toward nought and not through
/// it, between two shapes set down near each other with a soft join (issue
/// 240), it does not, and the walk's point is not on the surface however
/// near nought it reads.
fn settled(sampler: &mut Sampler<'_>, at: Vec3, way: Vec3) -> bool {
    let half = way * (sampler.volume().voxel_size() * 0.5);
    let below = sampler.sample(at - half) < 0.0;
    below != (sampler.sample(at + half) < 0.0)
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
/// ([`hani_core::raycast()`], which steps by the stored distance and crosses
/// empty bricks whole, and stops only where the field is below nought):
/// first in along the walk's gradient from outside the band's reach where
/// the walk ended in the band, and then down the ring's axis from `reach`
/// above the point to `reach` below it. Where it meets the surface, that
/// is the point; where it does not, the point stays where it is on the
/// flat circle, and the ring is drawn fainter and dashed there.
///
/// Until the second review of pull request 248 a walk that ended inside
/// started the ray along its gradient deeper inside, where the pick reports
/// only that it started inside, and it never landed. Started from outside,
/// it is what puts on the surface the points where a ring wraps over the
/// edge of a face on the lattice's planes and the ray down the axis passes
/// the edge by (`which_way_finds_the_ring`).
///
/// With the point, which way is out of the surface there as near as the
/// finding knows it (the walk's last gradient, or the ray's way back), or
/// the gradient where the ray down the axis landed, for drawing it out from the facets ([`LIFT`]).
///
/// Every read through `sampler`, which the ring's points share: a point's
/// walk, its rays and the next point's are near each other, mostly in one
/// brick, and a read in the brick the sampler keeps looks nothing up
/// (issue 54, `hani_core::Sampler`).
fn onto_surface(
    sampler: &mut Sampler<'_>,
    at: Vec3,
    across: Vec3,
    reach: f32,
) -> (RingPoint, Found, Vec3) {
    let voxel_size = sampler.volume().voxel_size();
    let mut walked = at;
    let mut way = across;
    for step in 0..SURFACE_STEPS {
        let value = sampler.sample(walked);
        if !value.is_finite() {
            break;
        }
        // Past the band the field is flat and its gradient says nothing:
        // the walk would go up `+Y`. The ray down the axis finds the
        // surface, or that there is none.
        if step == 0 && value.abs() >= hani_core::NARROW_BAND {
            return down_the_axis_by(sampler, at, across, reach);
        }
        if value.abs() < ON_SURFACE {
            if settled(sampler, walked, way) {
                return (RingPoint::On(walked), Found::Walked, way);
            }
            break;
        }
        way = sampler.gradient(walked);
        walked -= way * (value * voxel_size);
    }
    let value = sampler.sample(walked);
    if value.is_finite() && value.abs() < hani_core::NARROW_BAND {
        let out = sampler.gradient(walked);
        let band = hani_core::NARROW_BAND * voxel_size;
        let from = walked + out * (band + value.max(0.0) * voxel_size).min(band * 2.0);
        if let Some(hit) = hani_core::raycast_with(sampler, from, -out, band * 3.0)
            && hit.distance > 0.0
        {
            return (RingPoint::On(hit.position), Found::AlongTheGradient, out);
        }
    }
    down_the_axis_by(sampler, at, across, reach)
}

/// [`down_the_axis_by`] with a sampler of its own.
#[cfg(test)]
fn down_the_axis(volume: &Volume, at: Vec3, across: Vec3, reach: f32) -> (RingPoint, Found, Vec3) {
    down_the_axis_by(&mut volume.sampler(), at, across, reach)
}

/// The surface under `at` along the ring's axis, from `reach` above it to
/// `reach` below, as the pick finds it; or `at` itself, off the model.
/// Read through the ring's sampler.
fn down_the_axis_by(
    sampler: &mut Sampler<'_>,
    at: Vec3,
    across: Vec3,
    reach: f32,
) -> (RingPoint, Found, Vec3) {
    let from = at + across * reach;
    match hani_core::raycast_with(sampler, from, -across, reach * 2.0) {
        // A ray that starts inside the model reports where it starts.
        // The axis is no way out of a surface that slopes from it.
        Some(hit) if hit.distance > 0.0 => {
            (RingPoint::On(hit.position), Found::DownTheAxis, sampler.gradient(hit.position))
        }
        _ => (RingPoint::Off(at), Found::Nowhere, across),
    }
}

/// The ring's points, [`RING_SEGMENTS`] of them, round `centre` at `radius`
/// across `normal`, each on the surface or on the ring's flat circle.
fn ring_points(
    volume: &Volume,
    centre: Vec3,
    normal: Vec3,
    radius: f32,
) -> impl Iterator<Item = (RingPoint, Found, Vec3)> + '_ {
    let (u, v) = tangent_frame(normal);
    let across = normal.normalize_or(Vec3::Y);
    // As far as the rim of a ball of the ring's radius falls away from its
    // tangent plane, and a few voxels more.
    let reach = radius + volume.voxel_size() * 4.0;
    let mut sampler = volume.sampler();
    (0..RING_SEGMENTS).map(move |step| {
        let angle = step as f32 / RING_SEGMENTS as f32 * std::f32::consts::TAU;
        let (sin, cos) = angle.sin_cos();
        onto_surface(&mut sampler, centre + (u * cos + v * sin) * radius, across, reach)
    })
}

/// A ring of the given radius around a surface point, following the surface.
///
/// Always the brush's size: a stretch with an end off the model is drawn
/// fainter and dashed, on the ring's own flat circle.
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
    // On the stack: this runs on every pointer move.
    let mut points = [RingPoint::Off(centre); RING_SEGMENTS];
    let lift = volume.voxel_size() * LIFT;
    for (slot, (point, _, out)) in
        points.iter_mut().zip(ring_points(volume, centre, normal, radius))
    {
        *slot = match point {
            RingPoint::On(at) => RingPoint::On(at + out * lift),
            off => off,
        };
    }
    let faint = [colour[0], colour[1], colour[2], colour[3] * OFF_MODEL_ALPHA];
    for step in 0..RING_SEGMENTS {
        let (from, to) = (points[step], points[(step + 1) % RING_SEGMENTS]);
        match (from, to) {
            (RingPoint::On(_), RingPoint::On(_)) => batch.push_line(from.at(), to.at(), colour),
            _ if (step / DASH).is_multiple_of(2) => batch.push_line(from.at(), to.at(), faint),
            _ => {}
        }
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
/// same number the engine mirrors about (see `MIRROR_CENTRE`). Drawing them at
/// the world origin regardless would be a promise the sculpt does not keep the
/// day the centre moves.
///
/// `hover` is the surface point under the pointer, or `None` when the pointer is
/// off the model, in which case there is no ring, which is itself the useful
/// signal that a press would do nothing.
#[allow(clippy::too_many_arguments)]
pub fn build(
    batch: &mut OverlayBatch,
    volume: &Volume,
    brush: &Brush,
    profile: Profile,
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
    // The inner ring is where the brush has fallen to half strength, however
    // near the outer one that is: a middle flat to 0.95 has it at 0.975, and
    // with none drawn the widest middles all looked like one another. Skipped
    // while a press would only select, because there is no stroke for a falloff
    // to describe and the empty middle is what makes that ring read as unfilled.
    if mood == CursorMood::Selecting {
        return;
    }
    let inner = brush.radius * half_weight_distance(profile);
    if inner > brush.radius * 0.08 {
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
    use hani_core::brush::compound::Shape;
    use hani_core::{BrushKind, FalloffCurve};

    fn sphere() -> Volume {
        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::ZERO, 20.0);
        volume
    }

    fn brush(radius: f32, falloff: FalloffCurve) -> Brush {
        Brush { kind: BrushKind::Draw, radius, falloff, ..Brush::default() }
    }

    /// [`super::build`], for a brush whose cross-section is its curve.
    #[allow(clippy::too_many_arguments)]
    fn build(
        batch: &mut OverlayBatch,
        volume: &Volume,
        brush: &Brush,
        symmetry: Symmetry,
        centre: Vec3,
        hover: Option<Vec3>,
        mood: CursorMood,
        model_radius: f32,
    ) {
        let profile = Profile::of(brush.falloff);
        super::build(batch, volume, brush, profile, symmetry, centre, hover, mood, model_radius);
    }

    /// Every cross-section's half weight point, the Round shape's and those
    /// with a flat middle too, checked against the cross-section itself
    /// rather than against numbers written down here.
    #[test]
    fn the_inner_ring_sits_where_the_brush_is_at_half_strength() {
        for shape in Shape::ALL {
            for plateau in [0.0, 0.4, 0.95] {
                let profile = Profile { shape, plateau };
                let d = half_weight_distance(profile);
                assert!((plateau..=1.0).contains(&d), "{profile:?} gave {d}");
                assert!(
                    (profile.weight(d) - 0.5).abs() < 1.0e-3,
                    "{profile:?} is {} at {d}, not half",
                    profile.weight(d)
                );
            }
        }
    }

    /// Sharp concentrates toward the centre and wide spreads out, so their half
    /// weight rings must sit on opposite sides of the linear one. This is the
    /// property that makes the inner ring worth drawing.
    #[test]
    fn a_sharper_curve_has_a_tighter_inner_ring() {
        let sharp = half_weight_distance(Profile::of(FalloffCurve::Sharp));
        let linear_curve = half_weight_distance(Profile::of(FalloffCurve::Linear));
        let wide = half_weight_distance(Profile::of(FalloffCurve::Wide));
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

    /// How the ring of `radius` at `centre` lies against the mesh: its
    /// points on the model, its points off it, and the furthest from the
    /// mesh, in voxels, of the points on it and of the middles of the
    /// segments between two of them (a middle less half its segment's
    /// length, which a chord across a convex edge is inside the solid by at
    /// most). Every point on the model is measured, whether a segment
    /// beside it is drawn faint or not. Asserts the points off the model
    /// are on the ring's flat circle, and that the drawn ring has a full
    /// segment between every two points on the model and a faint dash or a
    /// gap everywhere else.
    fn measured(volume: &Volume, centre: Vec3, radius: f32) -> (usize, usize, f32) {
        let truth = crate::mesh_truth::MeshTruth::of(volume);
        assert!(!truth.is_empty());
        let normal = volume.gradient_world(centre);
        let points: Vec<RingPoint> =
            ring_points(volume, centre, normal, radius).map(|(point, ..)| point).collect();
        assert_eq!(points.len(), RING_SEGMENTS);
        let (mut on, mut off, mut worst) = (0, 0, 0.0_f32);
        let mut both = 0;
        for (step, point) in points.iter().enumerate() {
            match point {
                RingPoint::On(at) => {
                    on += 1;
                    worst = worst.max(truth.distance(*at));
                    if let RingPoint::On(next) = points[(step + 1) % RING_SEGMENTS] {
                        both += 1;
                        let length = at.distance(next) / volume.voxel_size();
                        worst = worst.max(truth.distance((*at + next) * 0.5) - length * 0.5);
                    }
                }
                RingPoint::Off(at) => {
                    off += 1;
                    let flat = *at - centre;
                    let across = flat - normal * flat.dot(normal);
                    assert!(
                        (across.length() - radius).abs() <= radius * 0.01,
                        "a point {at} off the model and off the ring's circle"
                    );
                }
            }
        }
        // The ring as drawn: full where both ends are on the model.
        let batch = ring_of(volume, centre, radius);
        let full = crate::theme::linear(crate::theme::TEXT, 0.95)[3];
        let drawn_full =
            batch.lines.as_chunks::<2>().0.iter().filter(|line| line[0].colour[3] >= full * 0.99);
        assert_eq!(drawn_full.count(), both, "full segments");
        let faint = RING_SEGMENTS - both;
        let dashes = batch.lines.len() / 2 - both;
        assert!(dashes <= faint && dashes * 2 + DASH * 2 >= faint, "{dashes} dashes of {faint}");
        (on, off, worst)
    }

    /// Two rods side by side along z, 5.2 mm thick, a gap of about a
    /// millimetre between them, joined softly over three voxels as a shape
    /// set down in Sculpt is: the middle of the gap is lowered toward nought
    /// and not through it.
    fn soft_rods() -> Volume {
        crate::mesh_truth::fixtures::soft_rods()
    }

    /// The ring as it was before issue 240 (the walk alone, each point
    /// drawn where it stopped), measured as [`measured`] measures: its
    /// points, and the furthest of them from the mesh in voxels.
    fn the_old_ring_s_worst(volume: &Volume, centre: Vec3, radius: f32) -> f32 {
        let truth = crate::mesh_truth::MeshTruth::of(volume);
        let normal = volume.gradient_world(centre);
        let (u, v) = tangent_frame(normal);
        (0..RING_SEGMENTS)
            .map(|step| {
                let angle = step as f32 / RING_SEGMENTS as f32 * std::f32::consts::TAU;
                let mut at = centre + (u * angle.cos() + v * angle.sin()) * radius;
                for _ in 0..SURFACE_STEPS {
                    let value = volume.sample_world(at);
                    if value.abs() < 0.1 {
                        break;
                    }
                    at -= volume.gradient_world(at) * (value * volume.voxel_size());
                }
                truth.distance(at)
            })
            .fold(0.0, f32::max)
    }

    /// Issue 240: "the brush cursor doesn't always project to the surface".
    /// Every point of the ring on the model lies on the mesh, and every
    /// segment between two such, its middle too, over the soft join's gap,
    /// where the field is lowered toward nought in the air, and past the
    /// rods' sides and end, where it is flat and the walk alone drew spikes
    /// along `+Y`. The ring is always the brush's size: what has no surface
    /// under it is drawn faint and dashed on the ring's own circle. Measured
    /// against the mesh the mesher builds, and not by the test the code
    /// draws by; and each case first shown off the mesh as the ring was.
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
            let old = the_old_ring_s_worst(&volume, centre, radius);
            let (on, off, worst) = measured(&volume, centre, radius);
            eprintln!(
                "ring of {radius} at {centre}: {on} on, {off} off, {worst:.2} voxels off the \
                 mesh; the old ring {old:.2}"
            );
            assert!(on >= least, "a ring of {radius} at {centre} has only {on} on the model");
            assert!(worst <= 0.5, "a ring of {radius} at {centre} is {worst} voxels off the mesh");
            // Rings of 2 and 3 lie wholly on one rod, where the old one was
            // right too, and one of 4 by the rods' end strays by little;
            // those of 5 and 6 reach past the rods' sides and end.
            if radius >= 5.0 {
                assert!(old > 1.0, "the old ring of {radius} at {centre} was on the mesh: {old}");
            }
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
                // Where the box's edge lies on the lattice the mesher cuts
                // the corner the field holds, by up to 0.7 of a voxel.
                assert!(worst <= 0.75, "the box at {half}, centre {x}: {worst} voxels off");
            }
        }
    }

    /// A brush larger than the body: the ring is still the brush's size,
    /// faint where it leaves the body.
    #[test]
    fn a_brush_larger_than_the_body_still_draws_its_ring() {
        let mut volume = Volume::new(0.1);
        volume.seed_sphere(Vec3::ZERO, 3.0);
        let top = Vec3::new(0.0, 3.0, 0.0);
        for radius in [5.0_f32, 10.0] {
            let (on, off, worst) = measured(&volume, top, radius);
            assert_eq!(on + off, RING_SEGMENTS, "a ring of {radius}");
            assert!(off > RING_SEGMENTS / 2, "a ring of {radius} over a ball of 3 drew {on} on it");
            assert!(worst <= 0.5, "a ring of {radius}: {worst} voxels off");
        }
    }

    /// Which way puts the ring's points on the surface, over the fixtures
    /// the tests use. A measurement, run by hand:
    /// `cargo test -p hani-app -- --ignored which_way_finds_the_ring --nocapture`.
    #[test]
    #[ignore = "a measurement, run by hand"]
    fn which_way_finds_the_ring() {
        let rods = soft_rods();
        let boxes =
            [crate::mesh_truth::fixtures::box_at(12.0), crate::mesh_truth::fixtures::box_at(12.13)];
        let mut small = Volume::new(0.1);
        small.seed_sphere(Vec3::ZERO, 3.0);
        let mut cases: Vec<(&Volume, Vec3, f32)> = Vec::new();
        for radius in [2.0_f32, 3.0, 5.0, 8.0] {
            for centre in [
                Vec3::new(-3.1, 2.6, 0.0),
                Vec3::new(3.1, 2.6, 4.0),
                Vec3::new(-3.1, 2.6, 7.0),
                Vec3::new(-1.5, 1.4, 0.0),
            ] {
                if rods.sample_world(centre).abs() < 0.5 {
                    cases.push((&rods, centre, radius));
                }
            }
        }
        for volume in &boxes {
            for x in [10.5_f32, 11.0, 11.5] {
                for radius in [1.0_f32, 2.0, 4.0] {
                    cases.push((volume, Vec3::new(x, 0.0, 12.0), radius));
                }
            }
        }
        for radius in [1.0_f32, 2.5, 5.0] {
            cases.push((&small, Vec3::new(0.0, 3.0, 0.0), radius));
        }
        let mut tally: std::collections::BTreeMap<String, usize> = Default::default();
        let (mut both, mut only, mut apart) = (0, 0, 0.0_f32);
        for (volume, centre, radius) in cases {
            let normal = volume.gradient_world(centre);
            let across = normal.normalize_or(Vec3::Y);
            let reach = radius + volume.voxel_size() * 4.0;
            let (u, v) = tangent_frame(normal);
            for (step, (point, found, _)) in ring_points(volume, centre, normal, radius).enumerate()
            {
                *tally.entry(format!("{found:?}")).or_default() += 1;
                if found == Found::AlongTheGradient {
                    // What the ray down the axis would have found instead.
                    let angle = step as f32 / RING_SEGMENTS as f32 * std::f32::consts::TAU;
                    let at = centre + (u * angle.cos() + v * angle.sin()) * radius;
                    match down_the_axis(volume, at, across, reach).0 {
                        RingPoint::On(instead) => {
                            both += 1;
                            apart = apart.max(instead.distance(point.at()) / volume.voxel_size());
                        }
                        RingPoint::Off(_) => only += 1,
                    }
                }
            }
        }
        for (found, count) in tally {
            eprintln!("{found}: {count}");
        }
        eprintln!(
            "along the gradient: the axis finds the same {both} times, up to {apart:.2} voxels \
             apart, and nothing {only} times"
        );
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

    /// A figure 30 mm tall at `voxel` mm, as `shape_costs` and
    /// `sample_costs` in the core build it: legs, a body ringed with folds,
    /// arms, and a head with fine grooves.
    fn figure(voxel: f32) -> Volume {
        fn capsule(p: Vec3, a: Vec3, b: Vec3, r: f32) -> f32 {
            let ab = b - a;
            let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
            (p - (a + ab * t)).length() - r
        }
        let mut volume = Volume::new(voxel);
        let (lo, hi) = (Vec3::new(-11.0, -1.5, -6.5), Vec3::new(11.0, 31.0, 6.5));
        volume.edit_box(lo, hi, move |p, _| {
            let legs = capsule(p, Vec3::new(-2.5, 1.5, 0.0), Vec3::new(-2.0, 11.0, 0.0), 2.0)
                .min(capsule(p, Vec3::new(2.5, 1.5, 0.0), Vec3::new(2.0, 11.0, 0.0), 2.0));
            let body = capsule(p, Vec3::new(0.0, 11.0, 0.0), Vec3::new(0.0, 19.0, 0.0), 4.5);
            let arms = capsule(p, Vec3::new(-4.0, 19.0, 0.0), Vec3::new(-9.0, 12.0, 1.5), 1.4)
                .min(capsule(p, Vec3::new(4.0, 19.0, 0.0), Vec3::new(9.0, 12.0, 1.5), 1.4));
            let head = (p - Vec3::new(0.0, 25.0, 0.0)).length() - 4.0;
            let mut d = legs.min(body).min(arms).min(head);
            for ring in 0..5 {
                let q = Vec3::new(p.x, p.y - (12.0 + ring as f32 * 1.6), p.z);
                d = d.max(-((Vec3::new(q.x, 0.0, q.z).length() - 4.6).hypot(q.y) - 0.45));
            }
            for groove in 0..4 {
                let turn = groove as f32 * 0.8;
                let n = Vec3::new(turn.cos(), 0.3, turn.sin()).normalize();
                let q = p - Vec3::new(0.0, 25.0, 0.0);
                d = d.max(-(((q - n * q.dot(n)).length() - 4.0).hypot(q.dot(n)) - 0.15));
            }
            (d / voxel).clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
        });
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// What the ring costs a pointer move on the figure at 0.1 mm and on
    /// the ball the application opens with (issue 54): the ring built at
    /// each of the points a grid of rays over the model lands on, both
    /// rings, 2 and 5 mm. Release, least and median of fifteen, and a sum
    /// of every bit of every ring: the same sum is the same rings. A
    /// measurement, run by hand:
    /// `cargo test --release -p hani-app -- --ignored what_a_ring_costs_on_a_figure --nocapture`.
    #[test]
    #[ignore = "a measurement, run by hand"]
    fn what_a_ring_costs_on_a_figure() {
        let fine = figure(0.1);
        let mut ball = Volume::new(0.25);
        ball.seed_sphere(Vec3::ZERO, crate::app::MODEL_RADIUS_MM);
        for (what, volume) in [("the figure at 0.1 mm", &fine), ("the opening ball", &ball)] {
            let (low, high) = volume.surface_bounds().expect("a surface");
            let middle = (low + high) * 0.5;
            let size = (high - low).length();
            let back = Vec3::new(0.35, 0.25, 1.0).normalize();
            let eye = middle + back * size * 1.5;
            let right = Vec3::Y.cross(back).normalize();
            let up = back.cross(right);
            let hovers: Vec<Vec3> = (0..24 * 24)
                .filter_map(|index| {
                    let (u, v) =
                        ((index % 24) as f32 / 23.0 - 0.5, (index / 24) as f32 / 23.0 - 0.5);
                    let aim = middle + (right * u + up * v) * size * 0.9;
                    hani_core::raycast(volume, eye, (aim - eye).normalize(), size * 3.0)
                        .map(|hit| hit.position)
                })
                .collect();
            for radius in [2.0_f32, 5.0] {
                let brush = brush(radius, FalloffCurve::Smooth);
                let mut batch = OverlayBatch::default();
                let mut sum = 0xcbf2_9ce4_8422_2325_u64;
                let mut times = Vec::new();
                for run in 0..15 {
                    let started = web_time::Instant::now();
                    for hover in &hovers {
                        build(
                            &mut batch,
                            volume,
                            &brush,
                            Symmetry::OFF,
                            Vec3::ZERO,
                            Some(*hover),
                            CursorMood::Add,
                            20.0,
                        );
                        if run == 0 {
                            for vertex in &batch.lines {
                                for value in vertex.position {
                                    sum = (sum ^ u64::from(value.to_bits()))
                                        .wrapping_mul(0x0000_0100_0000_01b3);
                                }
                            }
                        }
                    }
                    times.push(started.elapsed().as_secs_f64() * 1.0e6 / hovers.len() as f64);
                }
                times.sort_by(f64::total_cmp);
                eprintln!(
                    "ring, {what}, {radius} mm: {:.1} us a ring least, {:.1} median ({} rings), \
                     sum {sum:016x}",
                    times[0],
                    times[7],
                    hovers.len()
                );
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
