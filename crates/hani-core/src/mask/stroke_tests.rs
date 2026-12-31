// SPDX-License-Identifier: AGPL-3.0-only

//! The mask brush: the tool that writes protection instead of distance.
//!
//! A file of its own, matching the shape of `brush/move_tests.rs` and
//! `brush/skipping_tests.rs` -- these all run against a masked fixture, and the
//! assertions are about a different map from the one every test in
//! `brush/classic_tests.rs` is about.

use super::*;
use crate::brick::{BRICK_DIM, BrickCoord};
use crate::brush::compound::Shape;
use crate::brush::{BrushDirection, BrushKind};
use crate::tally::{Grid, counted};
use crate::testing::mask_dab;
use glam::IVec3;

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

/// The one property the whole mask design rests on at this layer: painting
/// protection changes protection and NOTHING about the field.
///
/// A field that moved here would mean the mask tool had become a very quiet
/// sculpt brush, which is the failure a user would find days later in an
/// exported print rather than on screen.
#[test]
fn a_mask_stamp_changes_the_mask_and_not_one_field_value() {
    let mut volume = sphere();
    let (point, normal) = surface(&volume);
    let before: Vec<(BrickCoord, Vec<f32>)> = volume
        .brick_coords()
        .map(|coord| {
            let origin = coord.origin();
            let values = (0..BRICK_DIM as i32)
                .flat_map(move |z| {
                    (0..BRICK_DIM as i32).flat_map(move |y| {
                        (0..BRICK_DIM as i32).map(move |x| origin + IVec3::new(x, y, z))
                    })
                })
                .collect::<Vec<_>>();
            (coord, values)
        })
        .map(|(coord, cells)| {
            (coord, cells.into_iter().map(|cell| volume.sample_voxel(cell)).collect())
        })
        .collect();

    mask_dab(
        &mut volume,
        &brush(BrushKind::Draw),
        &Stamp::new(point, normal, BrushDirection::Add),
        MaskOp::Raise,
    );

    assert!(volume.mask_fill() > 0.0, "the mask stamp painted nothing at all");
    for (coord, values) in before {
        let origin = coord.origin();
        for (index, expected) in values.into_iter().enumerate() {
            let x = index % BRICK_DIM;
            let y = (index / BRICK_DIM) % BRICK_DIM;
            let z = index / (BRICK_DIM * BRICK_DIM);
            let cell = origin + IVec3::new(x as i32, y as i32, z as i32);
            assert_eq!(
                volume.sample_voxel(cell),
                expected,
                "the mask stamp moved the field at {cell:?}"
            );
        }
    }
}

/// Raise and Lower are each other's inverse in direction, whichever brush
/// happens to be selected.
///
/// **Every brush, and that is the point.** The direction of a mask stroke is
/// worked out by the caller and must never consult
/// `BrushKind::is_directional`, which answers false for Smooth, Flatten and
/// Move -- so a mask painter that reused the field's own direction rule
/// would invert for three of the seven and there would be nothing on screen
/// to say which three. This pins the half that lives in this crate: the op
/// decides, and the brush kind does not enter into it.
#[test]
fn lowering_the_mask_undoes_raising_it_with_every_brush_selected() {
    for kind in BrushKind::ALL {
        let mut volume = sphere();
        let (point, normal) = surface(&volume);
        let stamp = Stamp::new(point, normal, BrushDirection::Add);

        mask_dab(&mut volume, &brush(kind), &stamp, MaskOp::Raise);
        let raised = volume.mask_fill();
        assert!(raised > 0.0, "{kind}: raising painted nothing");

        for _ in 0..12 {
            mask_dab(&mut volume, &brush(kind), &stamp, MaskOp::Lower);
        }
        assert!(
            volume.mask_fill() < raised * 0.1,
            "{kind}: lowering left {} of {raised}",
            volume.mask_fill()
        );
    }
}

/// Erasing a mask reaches the FREE state, not merely a small number.
///
/// This is the half of the quantiser's asymmetry that a fill percentage
/// cannot see. [`crate::MaskField::collapse`] drops a brick only when it is
/// uniformly `UNMASKED`, so a residue of two levels left behind by a rounded
/// erase is permanent in every way the user meets it: the body reads as
/// masked forever, the standing card goes on naming it, Move's cap goes on
/// being halved, and erasing again cannot help because the residue is
/// exactly where the blend has stopped moving. That is why `Lower` floors
/// unconditionally where `Raise` snaps only within a level of its target --
/// see the note in `MaskStroke`.
#[test]
fn erasing_a_mask_clears_it_to_the_free_state_and_not_to_a_residue() {
    let mut volume = sphere();
    let (point, normal) = surface(&volume);
    let stamp = Stamp::new(point, normal, BrushDirection::Add);

    mask_dab(&mut volume, &brush(BrushKind::Draw), &stamp, MaskOp::Raise);
    assert!(!volume.mask().is_free(), "raising left the mask free");

    // The same brush, at the same place, stroked until it has nothing left
    // to take: a weak stroke removes a level at a time by design.
    for _ in 0..64 {
        mask_dab(&mut volume, &brush(BrushKind::Draw), &stamp, MaskOp::Lower);
    }
    volume.mask_mut_unrecorded().collapse();
    assert!(volume.mask().is_free(), "erasing left {} behind", volume.mask_fill());
}

/// Repeated strokes converge on the target rather than overshooting it.
///
/// This is what "blend toward a legal target with a weight in 0..=1" buys,
/// and it is the same argument Smooth, Flatten and Clay rest on. A mask
/// painter written as `value += weight * 255` would pass a one-stroke test
/// and then saturate a whole brush footprint to a hard edge over a few,
/// which is the step the storage design forbids.
#[test]
fn repeated_mask_stamps_converge_on_full_protection_and_never_pass_it() {
    let mut volume = sphere();
    let (point, normal) = surface(&volume);
    let stamp = Stamp::new(point, normal, BrushDirection::Add);
    let cell = (point / volume.voxel_size()).round().as_ivec3();

    let mut previous = 0u8;
    for pass in 0..30 {
        mask_dab(&mut volume, &brush(BrushKind::Draw), &stamp, MaskOp::Raise);
        let now = volume.mask().at(cell);
        assert!(now >= previous, "pass {pass} went backwards: {previous} then {now}");
        previous = now;
    }
    assert_eq!(previous, PROTECTED, "thirty stamps did not reach the target");
}

/// The rim of a mask stroke is feathered, not a step.
///
/// A rule rather than a preference, with three independent justifications in
/// `crate::mask`. The sharpest of them is that a step in the mask is a fold
/// in the geometry under Move, which no amount of narrow-band clamping
/// catches.
#[test]
fn a_mask_stroke_leaves_a_feathered_rim_rather_than_a_step() {
    let mut volume = sphere();
    let (point, normal) = surface(&volume);
    mask_dab(
        &mut volume,
        &brush(BrushKind::Draw),
        &Stamp::new(point, normal, BrushDirection::Add),
        MaskOp::Raise,
    );

    // Sampled along the surface away from the centre, out past the radius.
    let mut seen = Vec::new();
    for step in 0..=8 {
        let along = point + Vec3::new(0.0, step as f32, 0.0);
        let cell = (along / volume.voxel_size()).round().as_ivec3();
        seen.push(volume.mask().at(cell));
    }
    assert!(seen[0] > 0, "the centre of the stroke was not masked");
    assert_eq!(*seen.last().expect("eight samples"), UNMASKED, "the mask leaked past the rim");
    let between = seen.iter().filter(|value| (1..PROTECTED).contains(value)).count();
    assert!(between >= 3, "only {between} intermediate values: this is a step, not a feather");
}

/// And it still has a rim after three hundred strokes over one place,
/// which the one-stroke test above cannot see.
///
/// The one-stroke profile is feathered whatever the arithmetic does,
/// because the falloff supplies the shape. What eats a feather is
/// repetition: a quantiser that moves every touched voxel by a level a
/// stroke drives the whole footprint to `PROTECTED` however small its
/// weight was. When the mask was blended stamp by stamp, 300 stamps on
/// this fixture gave `[255 x 8, 0]` -- not one intermediate value left,
/// and a full 255 step against the untouched voxel outside the radius,
/// which is exactly the mask gradient [`mask_drag_scale`]'s half-margin
/// assumes cannot happen. Many stamps in one stroke are
/// `a_stroke_fades_to_nothing_at_its_radius_however_many_stamps`'s.
///
/// **What is asserted is what the arithmetic can actually promise**: the
/// centre still arrives at `PROTECTED`, and the grade in between survives.
#[test]
fn three_hundred_strokes_still_leave_a_grade_between_the_centre_and_the_rim() {
    let mut volume = sphere();
    let (point, normal) = surface(&volume);
    let stamp = Stamp::new(point, normal, BrushDirection::Add);
    for _ in 0..300 {
        mask_dab(&mut volume, &brush(BrushKind::Draw), &stamp, MaskOp::Raise);
    }

    let mut seen = Vec::new();
    for step in 0..=8 {
        let along = point + Vec3::new(0.0, step as f32, 0.0);
        let cell = (along / volume.voxel_size()).round().as_ivec3();
        seen.push(volume.mask().at(cell));
    }
    assert_eq!(seen[0], PROTECTED, "scrubbing no longer reaches full protection: {seen:?}");
    let between = seen.iter().filter(|value| (1..PROTECTED).contains(value)).count();
    assert!(between >= 3, "{seen:?} has {between} intermediate values: the rim ratcheted flat");
}

/// Blur softens what is there and reads a SNAPSHOT rather than the values it
/// is writing.
///
/// The two-phase shape is the whole of the correctness here. Reading the
/// live mask would make each voxel average a mixture of old and new values
/// and the answer would depend on which voxel was visited first -- the same
/// hazard `crate::region` exists for on the field side, which is why blur
/// borrows that machinery rather than inventing a second copy of it.
#[test]
fn blurring_pulls_a_hard_mask_edge_toward_its_neighbours() {
    let mut volume = sphere();
    let (point, normal) = surface(&volume);
    let stamp = Stamp::new(point, normal, BrushDirection::Add);

    // A deliberately hard edge: a block of full protection with nothing
    // feathering it, written straight into the mask.
    for z in -3..=3 {
        for y in -3..=3 {
            for x in -3..=3 {
                let cell = (point / volume.voxel_size()).round().as_ivec3() + IVec3::new(x, y, z);
                volume.mask_mut_unrecorded().write(cell, PROTECTED);
            }
        }
    }
    let edge = (point / volume.voxel_size()).round().as_ivec3() + IVec3::new(0, 3, 0);
    assert_eq!(volume.mask().at(edge), PROTECTED, "the fixture did not build an edge");

    for _ in 0..4 {
        mask_dab(&mut volume, &brush(BrushKind::Draw), &stamp, MaskOp::Blur);
    }
    let softened = volume.mask().at(edge);
    assert!(softened < PROTECTED, "the edge stayed hard at {softened}");
    assert!(softened > UNMASKED, "the blur erased the mask instead of softening it");
}

/// A mask stroke on a masked body is still just protection: the field the
/// mask itself protects is never consulted, and a fully protected voxel is
/// not immune to being UNMASKED.
///
/// Worth pinning because the obvious mistake -- running the mask painter
/// through the same `use_mask` multiply the field edits use -- makes the
/// mask self-protecting, and a fully masked body can then never be unmasked
/// by the tool that masked it.
#[test]
fn the_mask_does_not_protect_itself_from_being_edited() {
    let mut volume = sphere();
    let (point, normal) = surface(&volume);
    let stamp = Stamp::new(point, normal, BrushDirection::Add);
    let cell = (point / volume.voxel_size()).round().as_ivec3();

    for _ in 0..30 {
        mask_dab(&mut volume, &brush(BrushKind::Draw), &stamp, MaskOp::Raise);
    }
    assert_eq!(volume.mask().at(cell), PROTECTED, "the fixture did not fully protect it");

    for _ in 0..30 {
        mask_dab(&mut volume, &brush(BrushKind::Draw), &stamp, MaskOp::Lower);
    }
    assert_eq!(volume.mask().at(cell), UNMASKED, "a full mask could not be taken off again");
}

/// Painting protection under an inverted mask paints PROTECTION.
///
/// `MaskField::write` applies polarity on both sides, and so does
/// `edit_brick`; the trap is a painter that writes the stored byte and
/// leaves the user painting holes in their own Mask All.
#[test]
fn painting_under_an_inverted_mask_still_paints_protection() {
    let mut volume = sphere();
    let (point, normal) = surface(&volume);
    volume.mask_mut_unrecorded().set_inverted(true);
    let cell = (point / volume.voxel_size()).round().as_ivec3();
    assert_eq!(volume.mask().at(cell), PROTECTED, "inversion did not protect everything");

    let stamp = Stamp::new(point, normal, BrushDirection::Add);
    for _ in 0..30 {
        mask_dab(&mut volume, &brush(BrushKind::Draw), &stamp, MaskOp::Lower);
    }
    assert_eq!(volume.mask().at(cell), UNMASKED, "unmasking under inversion did not free it");
    for _ in 0..30 {
        mask_dab(&mut volume, &brush(BrushKind::Draw), &stamp, MaskOp::Raise);
    }
    assert_eq!(volume.mask().at(cell), PROTECTED, "masking under inversion did not protect it");
}

/// A masked stroke over a mask is a stroke that does nothing to the field.
///
/// The end-to-end claim, on the two halves together: paint protection, then
/// sculpt through it, and the field comes back bit-identical to not having
/// sculpted at all.
#[test]
fn sculpting_through_a_mask_this_brush_painted_leaves_the_field_alone() {
    let mut volume = sphere();
    let (point, normal) = surface(&volume);
    let mut scratch = BrushScratch::new();
    let stamp = Stamp::new(point, normal, BrushDirection::Add);

    // A wide mask, so the whole of the narrower sculpt brush lands inside
    // it: the rim of a feathered mask is deliberately not full protection.
    let painter = Brush { radius: 20.0, strength: 1.0, ..brush(BrushKind::Draw) };
    for _ in 0..40 {
        mask_dab(&mut volume, &painter, &stamp, MaskOp::Raise);
    }

    let before: Vec<f32> = (-6..=6)
        .map(|step| volume.sample_world(point + Vec3::new(0.0, step as f32, 0.0)))
        .collect();
    let carver = Brush { radius: 5.0, strength: 0.6, ..brush(BrushKind::Draw) };
    for _ in 0..5 {
        carver.apply(&mut volume, &stamp, &mut scratch);
    }
    for (index, expected) in before.into_iter().enumerate() {
        let step = index as i32 - 6;
        assert_eq!(
            volume.sample_world(point + Vec3::new(0.0, step as f32, 0.0)),
            expected,
            "a fully masked stroke moved the field at step {step}"
        );
    }
}

/// A stamp of the mask's brush is asked about the voxels of its ball, and not
/// about the rest of the bricks it is in.
#[test]
fn a_mask_stamp_visits_its_ball() {
    for op in [MaskOp::Raise, MaskOp::Blur] {
        let mut volume = sphere();
        let (point, normal) = surface(&volume);
        let stamp = Stamp::new(point, normal, BrushDirection::Add);
        if op == MaskOp::Blur {
            // Something of more than one value to blur, everywhere.
            volume.edit_mask(IVec3::splat(-64), IVec3::splat(64), |voxel, _, _| {
                (voxel.element_sum() & 1) as u8 * 200
            });
        }
        let brush = Brush { radius: 20.0, ..brush(BrushKind::Draw) };
        let ((), tally) = counted(|| {
            let mut scratch = BrushScratch::new();
            let mut stroke = MaskStroke::new(op);
            stroke.stamp(&brush, &mut volume, &stamp, Symmetry::OFF, Vec3::ZERO, &mut scratch);
        });
        // Three voxels for the rim: the ball is narrowed to with room for a
        // rounding.
        let ball = (4.0 / 3.0 * std::f64::consts::PI * 23.0_f64.powi(3)) as u64;
        let visited = tally.visited_in(Grid::Mask);
        assert!((1..=ball).contains(&visited), "{op:?}: {visited} visited, {ball} in the ball");
    }
}

/// The bytes a cast rounds to are the ones the library's rounding gives.
#[test]
fn a_byte_is_rounded_as_the_library_rounds() {
    let near = |value: f32| [value.next_down(), value, value.next_up()];
    for half in 0..=510 {
        for value in near(half as f32 * 0.5).into_iter().chain(near(half as f32 * 0.5 + 0.2)) {
            let clamped = |value: f32| value.clamp(0.0, 255.0) as u8;
            assert_eq!(byte_near(value), clamped(value.round()), "{value} to the nearest");
            assert_eq!(byte_up(value), clamped(value.ceil()), "{value} up");
        }
    }
}

/// What a stamp is not asked about it would have left alone: with every voxel
/// of its bricks asked about, the mask is the same, for each thing it does, at
/// small sizes and large, on a brick's border and off it.
#[test]
fn a_mask_stamp_narrowed_to_its_ball_is_the_same_stamp() {
    for op in [MaskOp::Raise, MaskOp::Lower, MaskOp::Blur] {
        for (radius, centre) in [
            (1.2, Vec3::new(31.6, 0.2, -0.4)),
            (3.0, Vec3::new(31.5, 32.0, 0.0)),
            (17.3, Vec3::new(20.1, -9.7, 3.3)),
        ] {
            let stamped = |narrowed: bool| {
                let mut volume = sphere();
                volume.edit_mask(IVec3::splat(-40), IVec3::splat(64), |voxel, _, _| {
                    (voxel.x * 7 + voxel.y * 31 + voxel.z * 101).rem_euclid(256) as u8
                });
                let stamp = Stamp::new(centre, Vec3::X, BrushDirection::Add);
                let brush = Brush { radius, strength: 1.0, ..brush(BrushKind::Draw) };
                // Round, whose rim is steep: a ball a hair too small shows.
                let round = Profile { shape: Shape::Round, plateau: 0.5 };
                let dab = |volume: &mut Volume| {
                    let mut scratch = BrushScratch::new();
                    let mut stroke = MaskStroke::new(op);
                    stroke.stamp_shaped(
                        &brush,
                        round,
                        volume,
                        &stamp,
                        Symmetry::OFF,
                        Vec3::ZERO,
                        &mut scratch,
                    );
                };
                match narrowed {
                    true => dab(&mut volume),
                    false => crate::volume::without_settled(|| dab(&mut volume)),
                }
                volume
            };
            let (narrowed, all) = (stamped(true), stamped(false));
            let mut changed = 0;
            for z in -24..=24 {
                for y in -30..=52 {
                    for x in -2..=52 {
                        let voxel = IVec3::new(x, y, z);
                        let (got, want) = (narrowed.mask().at(voxel), all.mask().at(voxel));
                        assert_eq!(got, want, "{op:?} of {radius} at {voxel}");
                        let was = (x * 7 + y * 31 + z * 101).rem_euclid(256) as u8;
                        changed += u32::from(got != was);
                    }
                }
            }
            assert!(changed > 0, "{op:?} of {radius} changed nothing");
        }
    }
}

/// Blur copies the mask it reads and not the box round its stamp.
#[test]
fn a_blur_copies_what_it_reads() {
    let mut volume = sphere();
    // A mask in the bricks of one end of the stamp alone.
    volume.edit_mask(IVec3::new(32, 0, 0), IVec3::new(63, 31, 31), |voxel, _, _| {
        (voxel.element_sum() & 1) as u8 * 200
    });
    let stamp = Stamp::new(Vec3::new(24.0, 0.0, 0.0), Vec3::X, BrushDirection::Add);
    let brush = Brush { radius: 30.0, ..brush(BrushKind::Draw) };
    let ((), tally) = counted(|| mask_dab(&mut volume, &brush, &stamp, MaskOp::Blur));
    let whole = 63 * 63 * 63 * 4;
    assert!((1..whole / 2).contains(&tally.copied_bytes), "{tally:?}, of a box of {whole}");
}
