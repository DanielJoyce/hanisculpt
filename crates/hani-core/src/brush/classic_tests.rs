// SPDX-License-Identifier: AGPL-3.0-only

//! The tests of the classic path (`brush/classic.rs`).

use super::*;
use crate::brick::{INSIDE, OUTSIDE};
use crate::brush::{FalloffCurve, MirrorAxis};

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

/// What a build without contracts does with a brush that does not stamp:
/// nothing. It goes to no voxel and copies none, and leaves nothing to mesh
/// again or to undo. Asked of the function behind the doors, which is what
/// such a build runs.
#[test]
fn a_brush_that_does_not_stamp_does_nothing_past_the_contract() {
    let done_by = |kind: BrushKind| {
        let mut volume = sphere();
        let (point, normal) = surface(&volume);
        volume.take_dirty(&mut Vec::new());
        let before = crate::testing::field_digest(&volume);
        volume.begin_stroke();
        let stamp = Stamp::new(point, normal, BrushDirection::Add).with_tangent(Vec3::Y);
        let mut scratch = BrushScratch::new();
        let ((), tally) = crate::testing::tally::counted(|| {
            brush(kind).stamp(&mut volume, &stamp, &mut scratch, Skipping::On);
        });
        [
            ("changed", crate::testing::field_digest(&volume) != before),
            ("visited", tally.all_visited() > 0),
            ("copied", tally.copied_bytes > 0),
            ("marked", volume.dirty_count() > 0),
            ("recorded", volume.end_stroke().is_some()),
        ]
        .into_iter()
        .filter_map(|(what, did)| did.then_some(what))
        .collect::<Vec<_>>()
    };
    let everything = ["changed", "visited", "copied", "marked", "recorded"];
    assert_eq!(done_by(BrushKind::Draw), everything, "the fixture");
    for kind in BrushKind::ALL.into_iter().filter(|kind| !kind.stamps()) {
        assert!(done_by(kind).is_empty(), "{kind}: {:?}", done_by(kind));
    }
}

/// Nor does it end a frame of Smooth that waits, as a stamp that writes does
/// before it: it is sent away before a stamp is begun.
#[test]
fn a_brush_that_does_not_stamp_leaves_a_waiting_frame_of_smooth() {
    for kind in BrushKind::ALL.into_iter().filter(|kind| *kind != BrushKind::Smooth) {
        let mut volume = sphere();
        let (point, normal) = surface(&volume);
        let stamp = Stamp::new(point, normal, BrushDirection::Add).with_tangent(Vec3::Y);
        let mut scratch = BrushScratch::new();
        scratch.smooth_by_frames(true);
        volume.begin_stroke();
        brush(BrushKind::Smooth).apply(&mut volume, &stamp, &mut scratch);
        assert!(scratch.frame_open(), "the fixture: no frame waits");
        brush(kind).stamp(&mut volume, &stamp, &mut scratch, Skipping::On);
        assert_eq!(scratch.frame_open(), !kind.stamps(), "{kind}");
        scratch.finish_frame(&mut volume);
        drop(volume.end_stroke());
    }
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
        smooth.apply(&mut volume, &Stamp::new(point, normal, BrushDirection::Add), &mut scratch);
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
        flatten.apply(&mut volume, &Stamp::new(point, normal, BrushDirection::Add), &mut scratch);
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
    for kind in
        [BrushKind::Draw, BrushKind::Inflate, BrushKind::Clay, BrushKind::Pinch, BrushKind::Move]
    {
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
