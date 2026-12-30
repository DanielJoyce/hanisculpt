// SPDX-License-Identifier: AGPL-3.0-only

//! The tests of Move, the gesture of `brush/move_stroke.rs`.

use glam::IVec3;

use super::compound::{MOST_PLATEAU, Profile, Shape};
use super::move_stroke::{MOVE_DRAG_MARGIN, MOVE_SETTLE_VOXELS, max_drag};
use super::*;
use crate::brick::{INSIDE, OUTSIDE};
use crate::mask::{PROTECTED, UNMASKED};
use crate::paint::field::{BARE, Rgba, tone};
use crate::testing::float_in;

/// Where the sphere's surface is along a ray from the origin through
/// `(24, y, 0)`, which is how a bump is measured without assuming it has
/// stayed put.
fn surface_radius(volume: &Volume, y: f32) -> f32 {
    let direction = Vec3::new(24.0, y, 0.0).normalize();
    let mut last = 0.0;
    for step in 0..400 {
        let t = 20.0 + step as f32 * 0.05;
        if volume.sample_world(direction * t) >= 0.0 {
            return last;
        }
        last = t;
    }
    last
}

/// Where along Y the raised material sits, weighted by how much of it there
/// is. A drag should carry this along with it.
fn bump_centre(volume: &Volume) -> f32 {
    bump(volume).0
}

/// Where the raised material sits along Y, and how much of it there is.
fn bump(volume: &Volume) -> (f32, f32) {
    let mut weighted = 0.0;
    let mut total = 0.0;
    for step in -12..=12 {
        let y = step as f32;
        let raised = (surface_radius(volume, y) - 24.0).max(0.0);
        weighted += y * raised;
        total += raised;
    }
    assert!(total > 0.0, "there is no bump to measure");
    (weighted / total, total)
}

/// A sphere with a lump on it at `(24, 0, 0)`, which is something a drag
/// can visibly carry. Dragging an unblemished sphere is a no op by
/// definition, because a sphere slid sideways is the same sphere.
pub(super) fn sphere_with_a_bump() -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::ZERO, 24.0);
    let mut scratch = BrushScratch::new();
    let poke = Brush {
        kind: BrushKind::Draw,
        radius: 5.0,
        strength: 0.9,
        falloff: FalloffCurve::Sharp,
        ..Brush::default()
    };
    let at = Vec3::new(24.0, 0.0, 0.0);
    for _ in 0..6 {
        poke.apply(&mut volume, &Stamp::new(at, Vec3::X, BrushDirection::Add), &mut scratch);
    }
    volume
}

/// A field rising steadily along X at `slope` per voxel, over a box wide
/// enough to hold a stamp and everything it can read.
///
/// Not a distance field, deliberately. A warp of a linear field is exactly
/// a subtraction, so the answer a resample should give is known in closed
/// form and any deviation is the resample reading the wrong place. The
/// slope is kept small enough that nothing clips against the narrow band.
fn ramp_along_x(slope: f32) -> Volume {
    let mut volume = Volume::new(1.0);
    let half = 24;
    volume
        .edit_voxels(IVec3::splat(-half), IVec3::splat(half), |_, position, _| position.x * slope);
    volume
}

/// One gesture: press at `at`, then drag through each waypoint in turn.
///
/// This is what the application does. Every event re-warps the copy locked
/// by the press, so the waypoints in between change what the user sees
/// while the drag is happening and leave no trace in where it ends up.
fn gesture(volume: &mut Volume, brush: &Brush, at: Vec3, through: &[Vec3]) {
    gesture_shaped(volume, brush, Profile::of(brush.falloff), at, through);
}

/// [`gesture`] with a cross-section of its own.
fn gesture_shaped(
    volume: &mut Volume,
    brush: &Brush,
    profile: Profile,
    at: Vec3,
    through: &[Vec3],
) {
    let mut stroke = MoveStroke::new();
    let scratch = &mut BrushScratch::new();
    stroke.begin_shaped(scratch.settle(volume), brush, profile, at, Symmetry::OFF, Vec3::ZERO);
    for point in through {
        stroke.drag_to(BrushScratch::new().settle(volume), *point, 1.0);
    }
    stroke.end(scratch.settle(volume));
}

#[test]
fn dragging_carries_the_material_along_the_drag() {
    // The whole point of the brush.
    let mut volume = sphere_with_a_bump();
    let before = bump_centre(&volume);

    let brush = Brush { kind: BrushKind::Move, radius: 9.0, strength: 0.8, ..Brush::default() };
    let at = Vec3::new(24.0, 0.0, 0.0);
    gesture(&mut volume, &brush, at, &[at + Vec3::Y * 4.0]);

    let after = bump_centre(&volume);
    assert!(after > before + 0.5, "the bump did not travel with the drag: {before} then {after}");

    // And the other way puts it back on the other side of where it began,
    // which rules out a drift that happens to point at plus Y.
    let mut volume = sphere_with_a_bump();
    gesture(&mut volume, &brush, at, &[at - Vec3::Y * 4.0]);
    assert!(
        bump_centre(&volume) < before - 0.5,
        "the drag ignored its own direction: {before} then {}",
        bump_centre(&volume)
    );
}

#[test]
fn a_drag_out_and_back_returns_the_form() {
    // The property locking the field at the start of a gesture exists for,
    // and the one the old incremental version could not have: the way back
    // is not undoing the way out, it is the same warp of the same locked
    // copy by a drag that has shrunk to nothing. Nothing accumulates, so
    // nothing is lost on the way.
    //
    // Not bit exact, and it cannot be -- every event resamples the locked
    // field with trilinear interpolation, and the final one resamples it at
    // a coordinate that is a float division away from the voxel it started
    // on. A thousandth of a voxel is the size of that, and it is three
    // orders of magnitude below what the old version left behind.
    let original = sphere_with_a_bump();
    let mut volume = sphere_with_a_bump();
    let started_at = bump_centre(&original);
    let (_, started_with) = bump(&original);

    let brush = Brush { kind: BrushKind::Move, radius: 9.0, strength: 0.8, ..Brush::default() };
    let at = Vec3::new(24.0, 0.0, 0.0);

    // Out in several events, so this is a gesture and not a single warp,
    // then all the way back to where the button went down.
    let mut waypoints: Vec<Vec3> = (1..=8).map(|step| at + Vec3::Y * step as f32 * 0.5).collect();
    waypoints.extend((0..=8).rev().map(|step| at + Vec3::Y * step as f32 * 0.5));
    gesture(&mut volume, &brush, at, &waypoints);

    let mut worst = 0.0_f32;
    for step in -10..=10 {
        for out in -3..=3 {
            let probe = Vec3::new(24.0 + out as f32, step as f32, 0.0);
            worst = worst.max((volume.sample_world(probe) - original.sample_world(probe)).abs());
        }
    }
    assert!(
        worst < 1.0e-3,
        "a drag out and back did not return the form: worst difference {worst}"
    );

    let (ended_at, ended_with) = bump(&volume);
    assert!(
        (ended_at - started_at).abs() < 0.05,
        "the bump did not come back to where it started: {started_at} then {ended_at}"
    );
    assert!(
        (ended_with - started_with).abs() < started_with * 0.01,
        "the round trip lost material: {started_with} then {ended_with}"
    );
}

#[test]
fn the_surface_follows_the_pointer_by_the_whole_drag() {
    // Not "something changed" -- how far. On a ramp of known slope a domain
    // warp is exactly a subtraction, so the change in value at a voxel,
    // divided by the slope, is how far the field moved under it.
    //
    // At the brush centre the falloff is 1, so the answer is the whole
    // drag. Anything less and the surface is lagging behind the pointer,
    // which is exactly what the incremental version did.
    let slope = 0.05;
    for radius in [3.0_f32, 8.0, 20.0] {
        let brush = Brush { kind: BrushKind::Move, radius, strength: 1.0, ..Brush::default() };
        // Comfortably inside the cap, so this is measuring the follow and
        // not the clamp.
        let drag = brush.max_drag(1.0) * 0.5;

        let before = ramp_along_x(slope);
        let mut volume = ramp_along_x(slope);
        gesture(&mut volume, &brush, Vec3::ZERO, &[Vec3::X * drag]);

        let moved = (before.sample_world(Vec3::ZERO) - volume.sample_world(Vec3::ZERO)) / slope;
        assert!(
            (moved - drag).abs() < 0.05,
            "a radius {radius} brush dragged {drag} moved the field {moved}"
        );
    }
}

#[test]
fn strength_scales_how_much_of_the_drag_the_surface_follows() {
    let slope = 0.05;
    let follow = |strength: f32| {
        let brush = Brush { kind: BrushKind::Move, radius: 12.0, strength, ..Brush::default() };
        let before = ramp_along_x(slope);
        let mut volume = ramp_along_x(slope);
        gesture(&mut volume, &brush, Vec3::ZERO, &[Vec3::X * 4.0]);
        (before.sample_world(Vec3::ZERO) - volume.sample_world(Vec3::ZERO)) / slope
    };

    // Both are under the 6 mm cap a radius 12 smooth brush has, so this is
    // strength doing the scaling rather than the clamp.
    assert!((follow(1.0) - 4.0).abs() < 0.05, "full strength did not follow: {}", follow(1.0));
    assert!((follow(0.5) - 2.0).abs() < 0.05, "half strength did not halve: {}", follow(0.5));
}

/// Every shape a brush can show, with no flat middle, with some and with the
/// most there can be.
fn profiles() -> impl Iterator<Item = Profile> {
    Shape::ALL.into_iter().flat_map(|shape| {
        [0.0, 0.5, MOST_PLATEAU].into_iter().map(move |plateau| Profile { shape, plateau })
    })
}

#[test]
fn one_step_reads_where_the_cross_section_takes_it_from() {
    // On a ramp the value at a voxel says precisely where it came from.
    //
    // It is also what says that the gesture has the cross-section the brush
    // shows, its flat middle and its dome with it (issue 440).
    let slope = 0.1;
    let radius = 6.0;
    let brush = Brush { kind: BrushKind::Move, radius, strength: 1.0, ..Brush::default() };
    for profile in profiles() {
        let drag = max_drag(profile, radius, 1.0);

        let mut volume = ramp_along_x(slope);
        gesture_shaped(&mut volume, &brush, profile, Vec3::ZERO, &[Vec3::X * drag]);

        for y in -6..=6 {
            for x in -6..=6 {
                let probe = Vec3::new(x as f32, y as f32, 0.0);
                // The dome is upright at its rim. Its last voxel is a
                // straight side, as steep as the step was reckoned for.
                let steepest = profile.max_slope(1.0 / radius) / radius;
                let side = (radius - probe.length()).max(0.0) * steepest;
                let weight = profile.weight(probe.length() / radius).min(side);
                let expected = (probe.x - drag * weight) * slope;
                let measured = volume.sample_world(probe);
                assert!(
                    (measured - expected).abs() < 0.02,
                    "{profile:?} read from the wrong place at {probe:?}: {measured} against \
                     the {expected} a read from {} back gives",
                    drag * weight
                );
            }
        }
    }
}

/// A drag of many steps takes a flat middle the whole of the way, and folds
/// nothing on it whatever the cross-section: along the drag no voxel comes from
/// behind the one before it.
#[test]
fn a_drag_of_many_steps_takes_a_flat_middle_along_and_folds_nothing() {
    let slope = 0.05;
    for profile in profiles() {
        for radius in [2.5_f32, 6.0, 10.0] {
            let brush = Brush { kind: BrushKind::Move, radius, strength: 1.0, ..Brush::default() };
            let far = 10.0;
            let mut volume = ramp_along_x(slope);
            gesture_shaped(&mut volume, &brush, profile, Vec3::ZERO, &[Vec3::X * far]);
            let from = |x: f32, y: f32| volume.sample_world(Vec3::new(x, y, 0.0)) / slope;
            let what = format!("a radius {radius} {profile:?}");
            // The middle goes by all of a step while the step is no longer
            // than the middle is wide, with a voxel to spare for the sampling
            // of each lock; of a curve, by what the curve is there.
            if profile.plateau * radius >= max_drag(profile, radius, 1.0) + 1.0 {
                assert!(from(far, 0.0).abs() < 0.05, "{what} left {} behind", from(far, 0.0));
            }
            for y in -3..=3 {
                for x in -20..20 {
                    let (one, next) = (from(x as f32, y as f32), from(x as f32 + 1.0, y as f32));
                    assert!(next >= one - 1.0e-3, "{what} folds at {x}, {y}: {one}, {next}");
                }
            }
        }
    }
}

#[test]
fn the_cap_uses_the_margin_the_constant_says() {
    for falloff in FalloffCurve::ALL {
        let brush = Brush { kind: BrushKind::Move, radius: 10.0, falloff, ..Brush::default() };
        let steepness = brush.max_drag(1.0) * falloff.max_slope() / brush.radius;
        assert!((steepness - MOVE_DRAG_MARGIN).abs() < 1.0e-5, "{falloff}: {steepness}");
    }
}

proptest::proptest! {
    /// No lock carries one voxel over the next, whatever the brush shows: what
    /// two voxels are moved by never differs by as much as they are apart. A
    /// shape added with a slope that is told wrong fails here, and so does the
    /// dome, whose slope has no end, if the lattice is left out of the cap.
    #[test]
    fn the_cap_keeps_every_cross_section_short_of_folding(
        shape in proptest::sample::select(&Shape::ALL),
        plateau in 0.0..=MOST_PLATEAU,
        radius in 0.5_f32..200.0,
        voxel_size in float_in(0.05..2.0),
        from in 0.0_f32..=1.0,
        apart in 1.0_f32..4.0,
    ) {
        let profile = Profile { shape, plateau };
        let cap = max_drag(profile, radius, voxel_size);
        // One of the two is at the rim or within, and the other further out.
        let (near, apart) = (from * radius, apart * voxel_size);
        let moved = |out: f32| cap * profile.weight(out / radius);
        let closer = moved(near) - moved(near + apart);
        proptest::prop_assert!(
            closer <= apart * (MOVE_DRAG_MARGIN + 0.01),
            "voxels {apart} apart come {closer} closer under a cap of {cap}"
        );
    }
}

proptest::proptest! {
    // Each case drags a brush over a small field, a lock at a time.
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(24))]

    /// However short a step of the cross-section is, steps one after another
    /// carry the surface as far as the pointer goes, and end in the same place
    /// in however many events it goes there.
    #[test]
    fn step_after_step_goes_where_the_pointer_goes(
        shape in proptest::sample::select(&Shape::ALL),
        plateau in proptest::prop_oneof![proptest::strategy::Just(0.0), 0.0..=MOST_PLATEAU],
        radius in 2.0_f32..12.0,
        step in 0.26_f32..2.0,
    ) {
        let profile = Profile { shape, plateau };
        let brush = Brush { kind: BrushKind::Move, radius, strength: 1.0, ..Brush::default() };
        let far = 6.0;
        let carried = |step: f32| {
            let mut volume = ramp_along_x(0.05);
            let mut scratch = BrushScratch::new();
            let mut stroke = MoveStroke::new();
            let locked = scratch.settle(&mut volume);
            stroke.begin_shaped(locked, &brush, profile, Vec3::ZERO, Symmetry::OFF, Vec3::ZERO);
            let mut out = 0.0_f32;
            while out < far {
                out = (out + step).min(far);
                stroke.drag_to(scratch.settle(&mut volume), Vec3::X * out, 1.0);
            }
            stroke.holds().expect("it is held").x
        };
        let (reached, at_once) = (carried(step), carried(far));
        // What is left is too short to lay.
        proptest::prop_assert!(
            (far - reached).abs() < MOVE_SETTLE_VOXELS + 0.01,
            "{profile:?} at {radius} voxels stopped at {reached} of {far}"
        );
        proptest::prop_assert!((at_once - far).abs() < 0.01, "in one event it stopped at {at_once}");
    }
}

#[test]
fn a_stroke_that_has_not_travelled_yet_drags_nothing() {
    // A press with no drag yet has no direction of travel. Picking one
    // would drag the surface somewhere the user never pointed.
    let mut volume = sphere_with_a_bump();
    let before: Vec<f32> =
        (-8..=8).map(|step| volume.sample_world(Vec3::new(24.0, step as f32, 0.0))).collect();

    let brush = Brush { kind: BrushKind::Move, radius: 9.0, strength: 0.8, ..Brush::default() };
    let at = Vec3::new(24.0, 0.0, 0.0);
    gesture(&mut volume, &brush, at, &[at]);

    for (step, was) in (-8..=8).zip(before) {
        let now = volume.sample_world(Vec3::new(24.0, step as f32, 0.0));
        assert_eq!(now, was, "a directionless stamp moved the field at y {step}");
    }
}

#[test]
fn a_dragged_model_still_exports_watertight() {
    let mut volume = sphere_with_a_bump();
    let brush = Brush { kind: BrushKind::Move, radius: 9.0, strength: 0.8, ..Brush::default() };

    // Several gestures that turn a corner, so the drag direction changes
    // under the same material rather than only ever pushing one way.
    for (at, to) in [
        (Vec3::new(24.0, 0.0, 0.0), Vec3::new(24.0, 4.0, 0.0)),
        (Vec3::new(24.0, 4.0, 0.0), Vec3::new(24.0, 4.0, 4.0)),
        (Vec3::new(23.0, 4.0, 4.0), Vec3::new(23.0, 0.0, 4.0)),
    ] {
        gesture(&mut volume, &brush, at, &[to]);
    }

    for step in -12..=12 {
        let value = volume.sample_world(Vec3::new(24.0, step as f32, 0.0));
        assert!((INSIDE..=OUTSIDE).contains(&value), "the drag left the band: {value}");
    }

    let (_, report) = volume.export_mesh();
    assert!(report.is_printable(), "a dragged model must still print: {}", report.summary());
}

#[test]
fn a_mirrored_gesture_drags_the_twin_the_other_way() {
    // The mirror reflects the drag as well as the position. A twin that
    // kept the original drag would pull both halves the same way, which is
    // not symmetry.
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::ZERO, 24.0);
    let mut scratch = BrushScratch::new();
    let poke = Brush {
        kind: BrushKind::Draw,
        radius: 5.0,
        strength: 0.9,
        falloff: FalloffCurve::Sharp,
        ..Brush::default()
    };
    // A bump on each side, so there is something on the mirrored half for
    // the twin to carry.
    for at in [Vec3::new(24.0, 0.0, 0.0), Vec3::new(-24.0, 0.0, 0.0)] {
        let normal = at.normalize();
        for _ in 0..6 {
            poke.apply(&mut volume, &Stamp::new(at, normal, BrushDirection::Add), &mut scratch);
        }
    }

    let brush = Brush { kind: BrushKind::Move, radius: 9.0, strength: 1.0, ..Brush::default() };
    let at = Vec3::new(24.0, 0.0, 0.0);
    let mut stroke = MoveStroke::new();
    stroke.begin(BrushScratch::new().settle(&mut volume), &brush, at, Symmetry::X, Vec3::ZERO);
    stroke.drag_to(BrushScratch::new().settle(&mut volume), at + Vec3::Y * 3.0, 1.0);
    stroke.end(BrushScratch::new().settle(&mut volume));

    // Both bumps rose along plus Y, because the mirror is across x and Y is
    // untouched by it.
    let rise = |x: f32| {
        let mut weighted = 0.0;
        let mut total = 0.0;
        for step in -12..=12 {
            let y = step as f32;
            let direction = Vec3::new(x, y, 0.0).normalize();
            let mut last = 0.0;
            for walk in 0..400 {
                let t = 20.0 + walk as f32 * 0.05;
                if volume.sample_world(direction * t) >= 0.0 {
                    break;
                }
                last = t;
            }
            let raised = (last - 24.0).max(0.0);
            weighted += y * raised;
            total += raised;
        }
        assert!(total > 0.0, "there is no bump at x {x} to measure");
        weighted / total
    };

    assert!(rise(24.0) > 0.5, "the gesture itself did not carry its bump: {}", rise(24.0));
    assert!(rise(-24.0) > 0.5, "the mirrored twin never landed: {}", rise(-24.0));
    assert!(
        (rise(24.0) - rise(-24.0)).abs() < 0.3,
        "the twin drifted a different distance from the original: {} against {}",
        rise(24.0),
        rise(-24.0)
    );
}

/// A masked body is dragged in half the steps, and that is bought rather than
/// free.
///
/// [`Brush::max_drag`] is derived from the condition that a domain warp
/// stops being invertible once `drag * max_slope / radius` reaches one. Under
/// a mask the gradient the warp applies is that of `weight * free`, and the
/// mask contributes a second term to it, so the cap has to come down or a
/// mask edge becomes a fold in the geometry. Halved on one bool probe, so
/// an unmasked body keeps the whole of its reach.
#[test]
fn a_masked_body_is_dragged_in_steps_of_half_the_cap() {
    let brush = Brush { kind: BrushKind::Move, radius: 9.0, strength: 0.8, ..Brush::default() };
    let reach = |mask: bool| {
        let mut volume = sphere_with_a_bump();
        if mask {
            volume.mask_mut_unrecorded().write(IVec3::new(400, 400, 400), PROTECTED);
        }
        let mut stroke = MoveStroke::new();
        let at = Vec3::new(24.0, 0.0, 0.0);
        let mut scratch = BrushScratch::new();
        stroke.begin(scratch.settle(&mut volume), &brush, at, Symmetry::OFF, Vec3::ZERO);
        stroke.longest_step()
    };

    let unmasked = reach(false);
    let masked = reach(true);
    assert!(
        (unmasked - brush.max_drag(1.0)).abs() < 1.0e-4,
        "the steps of an unmasked body are not its cap: {unmasked} against {}",
        brush.max_drag(1.0)
    );
    assert!(
        (masked - unmasked * 0.5).abs() < 1.0e-4,
        "a masked body did not halve the drag cap: {masked} against {unmasked} unmasked"
    );
}

/// **A mask must travel with the material, not sit in the air waiting.**
///
/// Reported from the running app: with the rest of a hand masked, dragging
/// a finger towards the ring made the finger "inherit mask while moving --
/// like there is a sticky mask in the air there". It is exactly that. The
/// warp resamples the FIELD from `position - displacement * free` and never
/// touches the mask, so a voxel's protection is whatever happened to be at
/// the place the material arrived at. Drag unmasked material into masked
/// space and it comes out masked, and no further stroke will touch it.
///
/// `Volume::warped` -- the whole-body version of this same domain warp --
/// carries the mask through it, and so do `shifted`, `rotated` and
/// `resampled`, each with a test saying so. The brush was the one warp that
/// did not.
///
/// A PARTIAL mask ahead of the drag rather than a full one, because `free`
/// scales the displacement: fully protected space admits no material at
/// all, so the bug cannot be shown there. Half protected is where material
/// arrives AND protection is waiting for it.
///
/// **The LEADING EDGE is the only place this can be seen**, and that is the
/// test rather than an accident of it. A voxel deep inside the masked slab
/// is fed by material that was itself masked, so 127 there is the right
/// answer; only where unmasked material crosses in does the mask have to
/// give way. Measured on this fixture: the edge voxel goes 127 -> 43 with
/// the fix and stays at 127 without it, because without it nothing writes
/// the mask at all.
#[test]
fn material_dragged_into_masked_space_does_not_pick_up_its_mask() {
    let brush = Brush { kind: BrushKind::Move, radius: 9.0, strength: 0.8, ..Brush::default() };
    let at = Vec3::new(24.0, 0.0, 0.0);
    let mut volume = sphere_with_a_bump();

    // The near edge of the masked slab: inside the brush box, which at
    // radius 9 about x=24 is x in 15..=33, and the first voxel unmasked
    // material reaches. A voxel past the box is never visited by the warp
    // at all and one deeper in is fed by masked material, so neither would
    // prove anything.
    let ahead = IVec3::new(28, 0, 0);
    assert_eq!(volume.mask().at(ahead), UNMASKED, "the fixture starts unmasked");
    for x in 28..40 {
        for y in -6..6 {
            for z in -6..6 {
                volume.mask_mut_unrecorded().write(IVec3::new(x, y, z), PROTECTED / 2);
            }
        }
    }

    let mut stroke = MoveStroke::new();
    stroke.begin(BrushScratch::new().settle(&mut volume), &brush, at, Symmetry::OFF, Vec3::ZERO);
    stroke.drag_to(BrushScratch::new().settle(&mut volume), at + Vec3::X * 8.0, 1.0);
    stroke.end(BrushScratch::new().settle(&mut volume));

    // The material that arrived brought its own protection with it, which
    // was none. Not the half-mask that was hanging in the air.
    assert!(
        volume.mask().at(ahead) < PROTECTED / 4,
        "unmasked material dragged into masked space came out masked: {} at {ahead:?}",
        volume.mask().at(ahead)
    );
}

/// Every layer of paint travels with the material under a Move, not
/// only the active one: the same fixture, with red on one layer and
/// blue on the one over it, and the lower one active.
#[test]
fn every_layer_travels_with_the_material_under_a_move() {
    const RED: crate::paint::field::Rgba = [200, 30, 20, 255];
    const BLUE: crate::paint::field::Rgba = [20, 40, 210, 128];
    let brush = Brush { kind: BrushKind::Move, radius: 9.0, strength: 0.8, ..Brush::default() };
    let at = Vec3::new(24.0, 0.0, 0.0);
    let mut volume = sphere_with_a_bump();
    let lo = IVec3::new(12, -12, -12);
    let hi = IVec3::new(40, 12, 12);
    let paint_depth = 1.5;
    let cells = || {
        (lo.x..=hi.x).flat_map(|x| {
            (lo.y..=hi.y).flat_map(move |y| (lo.z..=hi.z).map(move |z| IVec3::new(x, y, z)))
        })
    };
    let near: Vec<IVec3> =
        cells().filter(|cell| volume.sample_voxel(*cell).abs() < paint_depth).collect();
    let unpainted_before: Vec<IVec3> =
        cells().filter(|cell| volume.sample_voxel(*cell).abs() >= paint_depth).collect();
    let near = &near;
    let near_only = |rgba| {
        move |cell: IVec3, _: Vec3, held, _: u8| if near.contains(&cell) { rgba } else { held }
    };
    volume.edit_paint(lo, hi, near_only(RED));
    volume.add_layer("Over", crate::paint::layers::Blend::Normal).expect("room");
    volume.edit_paint(lo, hi, near_only(BLUE));
    volume.set_active_layer(0);

    let mut stroke = MoveStroke::new();
    volume.begin_stroke();
    stroke.begin(BrushScratch::new().settle(&mut volume), &brush, at, Symmetry::OFF, Vec3::ZERO);
    stroke.drag_to(BrushScratch::new().settle(&mut volume), at + Vec3::X * 8.0, 1.0);
    stroke.end(BrushScratch::new().settle(&mut volume));
    let edit = volume.end_stroke().expect("a stroke");

    let mut arrived = 0;
    for x in lo.x..=hi.x {
        for y in -3..=3 {
            for z in -3..=3 {
                let cell = IVec3::new(x, y, z);
                if volume.sample_voxel(cell).abs() >= 0.5 || !unpainted_before.contains(&cell) {
                    continue;
                }
                arrived += 1;
                let layers: Vec<_> =
                    volume.layer_fields().iter().map(|field| field.at(cell)).collect();
                assert_eq!(layers, vec![RED, BLUE], "{cell:?} arrived without its layers");
            }
        }
    }
    assert!(arrived > 0, "the drag moved no surface cell, so this proves nothing");

    // And one undo takes both layers back.
    volume.apply_edit(edit);
    for cell in &unpainted_before {
        if volume.sample_voxel(*cell).abs() < 0.5 {
            let layers: Vec<_> =
                volume.layer_fields().iter().map(|field| field.at(*cell)).collect();
            assert_eq!(
                layers,
                vec![crate::paint::field::BARE; 2],
                "undo left a layer's paint at {cell:?}"
            );
        }
    }
}

/// Under a mask the paint moves as far as the material does and no
/// further: a fully protected patch keeps its colour in place, and a Move
/// that ignored the mask on the paint pass would drag paint out from
/// under material that did not move.
#[test]
fn paint_under_protection_stays_put_under_a_move() {
    let brush = Brush { kind: BrushKind::Move, radius: 9.0, strength: 0.8, ..Brush::default() };
    let at = Vec3::new(24.0, 0.0, 0.0);
    let mut volume = sphere_with_a_bump();
    let lo = IVec3::new(12, -12, -12);
    let hi = IVec3::new(40, 12, 12);
    // Two colours side by side across the drag, so a shift is visible.
    volume.edit_paint(lo, hi, |cell, _, _, _| if cell.x < 25 { tone(2) } else { tone(4) });
    volume.edit_mask(lo, hi, |_, _, _| PROTECTED);
    let before: Vec<(IVec3, Rgba)> = (lo.x..=hi.x)
        .flat_map(|x| (-3..=3).flat_map(move |y| (-3..=3).map(move |z| IVec3::new(x, y, z))))
        .map(|cell| (cell, volume.paint().at(cell)))
        .collect();

    let mut stroke = MoveStroke::new();
    stroke.begin(BrushScratch::new().settle(&mut volume), &brush, at, Symmetry::OFF, Vec3::ZERO);
    stroke.drag_to(BrushScratch::new().settle(&mut volume), at + Vec3::X * 8.0, 1.0);
    stroke.end(BrushScratch::new().settle(&mut volume));

    assert!(before.iter().any(|(_, paint)| *paint != BARE), "the fixture holds no paint");
    for (cell, paint) in before {
        assert_eq!(volume.paint().at(cell), paint, "protected paint moved at {cell:?}");
    }
}

/// One Move gesture on a painted body is one undo entry that carries the
/// paint bricks, and applying it puts every voxel's paint back. This is
/// where a bare write of the paint would be caught; the mask's twin of it
/// is `brush/move_undo_tests.rs`.
#[test]
fn undoing_a_move_puts_the_paint_back() {
    let brush = Brush { kind: BrushKind::Move, radius: 9.0, strength: 0.8, ..Brush::default() };
    let at = Vec3::new(24.0, 0.0, 0.0);
    let mut volume = sphere_with_a_bump();
    let lo = IVec3::new(12, -12, -12);
    let hi = IVec3::new(40, 12, 12);
    volume.edit_paint(lo, hi, |cell, _, _, _| tone(1 + ((cell.x + cell.y + cell.z) & 1) as u8));
    let before: Vec<(IVec3, Rgba)> = (lo.x..=hi.x)
        .flat_map(|x| {
            (lo.y..=hi.y).flat_map(move |y| (lo.z..=hi.z).map(move |z| IVec3::new(x, y, z)))
        })
        .map(|cell| (cell, volume.paint().at(cell)))
        .collect();

    volume.begin_stroke();
    let mut stroke = MoveStroke::new();
    stroke.begin(BrushScratch::new().settle(&mut volume), &brush, at, Symmetry::OFF, Vec3::ZERO);
    stroke.drag_to(BrushScratch::new().settle(&mut volume), at + Vec3::X * 8.0, 1.0);
    stroke.end(BrushScratch::new().settle(&mut volume));
    let edit = volume.end_stroke().expect("a drag recorded nothing");
    assert!(edit.paint_len() > 0, "the gesture recorded no paint brick");
    assert!(before.iter().any(|(cell, paint)| volume.paint().at(*cell) != *paint), "nothing moved");

    volume.apply_edit(edit);
    for (cell, paint) in before {
        assert_eq!(volume.paint().at(cell), paint, "undo did not put the paint back at {cell:?}");
    }
}

/// A masked gesture ends where the drag ended, however many pointer events
/// it took to get there.
///
/// **The suite has no analogue of this and cannot grow one by accident.**
/// `Skipping::Off` reaches Move only through `stamp_or_drag_where`, which locks,
/// drags and releases around a SINGLE event, so every equivalence test in
/// the file exercises the one-event path, and an accumulation from event to
/// event would hide. All of it is within one step: a whole one is not taken
/// back, but followed by another.
///
/// The failure it rules out is the tempting spelling of the multiply:
/// blending the warped value against the old one,
/// `value + (warped - value) * free`, instead of scaling the displacement.
/// Nothing about one event distinguishes the two -- both leave the surface
/// half way -- but the blend compounds over events, so thirty of them land
/// somewhere thirty times further on than three do, and the gesture drifts
/// on while the pointer stands still.
///
/// Both runs end on the same waypoint, and the one before it is the
/// opposite end of the drag, so [`MOVE_SETTLE_VOXELS`] cannot swallow the
/// last event of either. Not bit exact for the same reason
/// `a_drag_out_and_back_returns_the_form` is not: a brick that one run
/// classified as uniform and the other did not is resampled rather than
/// left alone, and the two answers differ by the interpolation.
#[test]
fn a_masked_move_gesture_ends_where_the_drag_ended_however_many_events_it_took() {
    let brush = Brush { kind: BrushKind::Move, radius: 9.0, strength: 0.8, ..Brush::default() };
    let at = Vec3::new(24.0, 0.0, 0.0);
    let out = |along: f32| at + Vec3::Y * along;

    // A protection ramp across the brush, feathered rather than stepped --
    // which is a rule and not a preference, because a step in the mask is a
    // fold in the geometry once the combined gradient reaches one.
    let build = || {
        let mut volume = sphere_with_a_bump();
        for z in -14..=14 {
            for y in -14..=14 {
                for x in 10..=38 {
                    let across = ((x - 24) as f32 / 28.0 + 0.5).clamp(0.0, 1.0);
                    let protection = (across * u8::MAX as f32).round() as u8;
                    volume.mask_mut_unrecorded().write(IVec3::new(x, y, z), protection);
                }
            }
        }
        volume.mask_mut_unrecorded().collapse();
        volume
    };

    let run = |waypoints: &[Vec3]| {
        let mut volume = build();
        gesture(&mut volume, &brush, at, waypoints);
        volume
    };

    let mut many: Vec<Vec3> = (0..28).map(|step| out((step as f32 * 0.7).sin() * 2.5)).collect();
    many.extend([out(-2.5), out(2.5)]);
    let few = run(&[out(2.5), out(-2.5), out(2.5)]);
    let many = run(&many);

    let mut worst = 0.0_f32;
    for z in -12..=12 {
        for y in -12..=12 {
            for x in 12..=36 {
                let probe = IVec3::new(x, y, z);
                worst = worst.max((few.sample_voxel(probe) - many.sample_voxel(probe)).abs());
            }
        }
    }
    assert!(
        worst < 1.0e-3,
        "a masked gesture to the same waypoint landed somewhere else depending on how many \
         events it took: worst difference {worst}"
    );

    // And the control, or the two could agree by both doing nothing: the
    // gesture moved the surface, and moved it LESS than the same gesture
    // without a mask.
    let untouched = sphere_with_a_bump();
    let mut unmasked = sphere_with_a_bump();
    gesture(&mut unmasked, &brush, at, &[out(3.0), out(-3.0), out(3.0)]);

    let mut masked_travel = 0.0_f32;
    let mut plain_travel = 0.0_f32;
    for z in -12..=12 {
        for y in -12..=12 {
            for x in 12..=36 {
                let probe = IVec3::new(x, y, z);
                let was = untouched.sample_voxel(probe);
                masked_travel = masked_travel.max((few.sample_voxel(probe) - was).abs());
                plain_travel = plain_travel.max((unmasked.sample_voxel(probe) - was).abs());
            }
        }
    }
    assert!(masked_travel > 1.0e-3, "the masked gesture moved nothing at all");
    assert!(
        masked_travel < plain_travel,
        "the mask did not hold the gesture back at all: {masked_travel} against \
         {plain_travel} unmasked"
    );
}

#[test]
fn a_gesture_straddling_a_mirror_plane_still_reads_the_field() {
    // Two anchors close enough to overlap is the one case where a voxel's
    // displacement is a sum rather than a single term, and where a read may
    // leave both brushes: so the bricks are locked a step further round.
    // One that is not locked reads as air in a release build.
    //
    // The brush sits half a radius from the plane and is dragged away from
    // it, so what is read at its middle is a full cap nearer the twin. On a
    // ramp the right answer is arithmetic.
    let slope = 0.1;
    let radius = 6.0;
    let brush = Brush { kind: BrushKind::Move, radius, strength: 1.0, ..Brush::default() };
    let cap = brush.max_drag(1.0);
    let at = Vec3::new(radius * 0.5, 0.0, 0.0);

    let mut volume = ramp_along_x(slope);
    let mut stroke = MoveStroke::new();
    stroke.begin(BrushScratch::new().settle(&mut volume), &brush, at, Symmetry::X, Vec3::ZERO);
    // Away from the plane, so the read at `at` goes further from the twin
    // rather than back toward it.
    stroke.drag_to(BrushScratch::new().settle(&mut volume), at - Vec3::X * cap, 1.0);
    stroke.end(BrushScratch::new().settle(&mut volume));

    // At the brush centre the falloff is 1 and the twin's is 0, so the
    // field is read from a whole cap along plus X.
    let expected = (at.x + cap) * slope;
    let measured = volume.sample_world(at);
    assert!(
        (measured - expected).abs() < 0.02,
        "{measured} against the {expected} a read from {} gives",
        at.x + cap
    );
}

#[test]
fn a_whole_gesture_is_one_undo_entry_however_many_events_it_takes() {
    // Re-warping the locked copy on every event writes over the same bricks
    // again and again. That is only safe because `record_for_undo` captures
    // a brick on FIRST touch, so what history holds is the field as it
    // stood before the gesture, not as the previous event left it.
    let original = sphere_with_a_bump();
    let mut volume = sphere_with_a_bump();
    let brush = Brush { kind: BrushKind::Move, radius: 9.0, strength: 1.0, ..Brush::default() };
    let at = Vec3::new(24.0, 0.0, 0.0);

    volume.begin_stroke();
    let mut stroke = MoveStroke::new();
    stroke.begin(BrushScratch::new().settle(&mut volume), &brush, at, Symmetry::OFF, Vec3::ZERO);
    for step in 1..=10 {
        stroke.drag_to(
            BrushScratch::new().settle(&mut volume),
            at + Vec3::Y * step as f32 * 0.4,
            1.0,
        );
    }
    stroke.end(BrushScratch::new().settle(&mut volume));
    let edit = volume.end_stroke().expect("a gesture that moved the surface recorded nothing");

    assert!(bump_centre(&volume) > bump_centre(&original) + 0.5, "the gesture did nothing");

    volume.apply_edit(edit);
    for step in -10..=10 {
        for out in -3..=3 {
            let probe = Vec3::new(24.0 + out as f32, step as f32, 0.0);
            assert_eq!(
                volume.sample_world(probe),
                original.sample_world(probe),
                "undoing the gesture did not restore {probe:?}"
            );
        }
    }
}

#[test]
fn an_event_that_has_not_moved_the_pointer_costs_nothing() {
    // The warp is recomputed from scratch every event, so repeating one has
    // to be recognised rather than redone. Observed through the dirty set,
    // which is what a redundant pass would refill.
    let mut volume = sphere_with_a_bump();
    let brush = Brush { kind: BrushKind::Move, radius: 9.0, strength: 1.0, ..Brush::default() };
    let at = Vec3::new(24.0, 0.0, 0.0);
    let mut dirty = Vec::new();

    let mut stroke = MoveStroke::new();
    stroke.begin(BrushScratch::new().settle(&mut volume), &brush, at, Symmetry::OFF, Vec3::ZERO);
    stroke.drag_to(BrushScratch::new().settle(&mut volume), at + Vec3::Y * 3.0, 1.0);
    volume.take_dirty(&mut dirty);
    assert!(!dirty.is_empty(), "the first event of a gesture must do the work");

    stroke.drag_to(BrushScratch::new().settle(&mut volume), at + Vec3::Y * 3.0, 1.0);
    volume.take_dirty(&mut dirty);
    assert!(dirty.is_empty(), "the same drag was applied twice");

    // Nor is one that is not a quarter of a voxel on.
    stroke.drag_to(BrushScratch::new().settle(&mut volume), at + Vec3::Y * 3.2, 1.0);
    volume.take_dirty(&mut dirty);
    assert!(dirty.is_empty(), "a drag of a fifth of a voxel was applied");
    stroke.end(BrushScratch::new().settle(&mut volume));
}

/// Issue 438: a Move gesture has an anchor at each of a symmetry's places
/// once, each the old loop's to the bit, in its order: under one mirror,
/// three and six round Y, and the first half of the old loop under
/// sixteen round Y with three mirrors.
#[test]
fn a_gesture_is_anchored_at_each_place_once() {
    use super::symmetry_frames::symmetry_tests::{old_twins, roads_symmetries};
    let mut volume = sphere_with_a_bump();
    let brush = Brush { kind: BrushKind::Move, radius: 6.0, strength: 1.0, ..Brush::default() };
    let at = Vec3::new(14.1, 9.7, 17.3);
    let centre = Vec3::new(0.5, -0.25, 0.75);
    for (name, symmetry) in roads_symmetries() {
        let mut stroke = MoveStroke::new();
        stroke.begin(BrushScratch::new().settle(&mut volume), &brush, at, symmetry, centre);
        let places = stroke.anchor_places();
        assert_eq!(places.len(), symmetry.twins(centre).len(), "{name}");
        let old = old_twins(symmetry, centre);
        for (index, (origin, flip)) in places.into_iter().enumerate() {
            let bits = |origin: Vec3, flip: glam::Mat3| {
                (origin.to_array().map(f32::to_bits), flip.to_cols_array().map(f32::to_bits))
            };
            assert_eq!(
                bits(origin, flip),
                bits(old[index].point(at), old[index].linear),
                "{name}: anchor {index}"
            );
        }
        stroke.end(BrushScratch::new().settle(&mut volume));
    }
}

/// What issue 287 cost Move, which sums every anchor's drag: under sixteen
/// round Y with three mirrors each place had two anchors, and the material
/// under the pointer went twice as far as the pointer did. Now, where no
/// other copy reaches, it goes as far as with symmetry off, to the bit.
///
/// The press is where every mirror image of it falls between two turns,
/// a sixteenth of a turn apart: so the 64 places are 32 round a ring a
/// little under 7 mm apart, and a brush of 3 mm reaches none but its own.
#[test]
fn under_sixteen_turns_and_three_mirrors_the_material_goes_as_far_as_the_pointer() {
    let ball = || {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::ZERO, 40.0);
        volume
    };
    // A sixteenth of a turn is 22.5 degrees; at 61.875 degrees round from
    // X, each mirror image is half of that from the nearest turn.
    let round = 61.875_f32.to_radians();
    let out = (40.0_f32 * 40.0 - 20.0 * 20.0).sqrt();
    let at = Vec3::new(out * round.cos(), 20.0, out * round.sin());
    let brush = Brush { kind: BrushKind::Move, radius: 3.0, strength: 1.0, ..Brush::default() };
    let (_, all) = super::symmetry_frames::symmetry_tests::roads_symmetries()[3];
    let dragged = |symmetry: Symmetry| {
        let mut volume = ball();
        let mut stroke = MoveStroke::new();
        volume.begin_stroke();
        stroke.begin(BrushScratch::new().settle(&mut volume), &brush, at, symmetry, Vec3::ZERO);
        stroke.drag_to(BrushScratch::new().settle(&mut volume), at + Vec3::Y * 1.5, 1.0);
        stroke.end(BrushScratch::new().settle(&mut volume));
        let _ = volume.end_stroke();
        volume
    };
    let (alone, mirrored, still) = (dragged(Symmetry::OFF), dragged(all), ball());
    let (lo, hi) = alone.voxel_bounds(at - Vec3::splat(3.0), at + Vec3::splat(3.0));
    let mut moved = 0;
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let voxel = IVec3::new(x, y, z);
                if (voxel.as_vec3() - at).length() > 3.2 {
                    continue;
                }
                let one = alone.sample_voxel(voxel);
                assert_eq!(one.to_bits(), mirrored.sample_voxel(voxel).to_bits(), "at {voxel}");
                moved += usize::from(one != still.sample_voxel(voxel));
            }
        }
    }
    assert!(moved > 0, "the drag moved nothing");
}
