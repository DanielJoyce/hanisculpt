// SPDX-License-Identifier: AGPL-3.0-only

//! The tests of the copy of the field the classic path reads.

use super::*;
use crate::brick::BRICK_DIM;
use crate::brush::FalloffCurve;
use crate::brush::alpha::Alpha;
use crate::brush::compound::{Actions, Compound, Layer, Profile};
use crate::region::FieldRegion;
use crate::tally::{Grid, counted};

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
                let voxel = origin + IVec3::new(step as i32, (step % 11) as i32, (step % 7) as i32);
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

/// A brush of 40 voxels on a ball of 90, and the middle of the ball's top.
fn wide(actions: Actions) -> (Compound, Volume, Stamp) {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::ZERO, 90.0);
    let compound = Compound {
        actions,
        radius: 40.0,
        strength: 0.4,
        profile: Profile::default(),
        pattern: Default::default(),
    };
    (compound, volume, Stamp::new(Vec3::Y * 90.0, Vec3::Y, BrushDirection::Add))
}

/// The box round a brush of 40 voxels is 81 of them a side, and the surface
/// goes through a slab of it. A brush that reads the field copies what its
/// plan visits and not the box (issue 53).
#[test]
fn a_stamp_copies_what_it_can_read_and_not_its_box() {
    const BOX: u64 = 81 * 81 * 81 * 4;
    for actions in [Actions::DRAW, Actions::PINCH, Actions::GATHER] {
        let (compound, mut volume, stamp) = wide(actions);
        let mut scratch = BrushScratch::new();
        // With no stroke open, so that nothing is copied for its record.
        let ((), tally) = counted(|| compound.apply(&mut volume, &stamp, None, &mut scratch));
        assert!(tally.copied_bytes * 5 < BOX * 4, "{actions:?}: {tally:?} of {BOX}");
        assert!(tally.copied_bytes > 0, "{actions:?} read nothing");

        // And a layer of it, whose copy is of the field before the stroke.
        // The stroke's record is a copy too, of each brick once.
        let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
        let (_, mut volume, _) = wide(actions);
        volume.begin_stroke();
        layer.begin(true);
        let ((), tally) =
            counted(|| compound.lay(&mut volume, &stamp, None, &mut layer, &mut scratch));
        let record = volume.stroke_bricks().len() as u64 * (BRICK_DIM as u64).pow(3) * 4;
        let read = tally.copied_bytes - record;
        let mut whole = FieldRegion::new();
        let ((), all) = counted(|| {
            let far = Vec3::splat(40.0 * std::f32::consts::SQRT_2);
            let (lo, hi) = volume.voxel_bounds(stamp.centre - far, stamp.centre + far);
            volume.snapshot(lo, hi, &mut whole);
        });
        assert!(read > 0 && read * 20 < all.copied_bytes * 19, "{actions:?}: {read} of {all:?}");
    }
}

/// A layer that reads no voxel but the one it writes asks the stroke's record
/// what that held, and copies the field for that record alone: each brick it
/// changes, once. And it is not asked about a voxel that is out of its reach.
#[test]
fn a_layer_copies_nothing_it_does_not_change_and_visits_its_reach() {
    let (compound, mut volume, stamp) = wide(Actions::CLAY);
    let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
    volume.begin_stroke();
    layer.begin(true);
    let ((), tally) = counted(|| compound.lay(&mut volume, &stamp, None, &mut layer, &mut scratch));
    let brick = (BRICK_DIM as u64).pow(3) * 4;
    let changed = volume.stroke_bricks().len() as u64;
    assert!(changed > 0, "it laid nothing");
    assert!(tally.copied_bytes <= changed * brick, "{tally:?}, {changed} bricks");
    // A ball of the root of two of the radius, and three voxels for its rim.
    let reach = (4.0 / 3.0 * std::f64::consts::PI * (40.0 * 2.0_f64.sqrt() + 3.0).powi(3)) as u64;
    assert!(tally.visited_in(Grid::Field) <= reach, "{tally:?}, and {reach} in reach");
}

/// A layer keeps what it gave a brick's voxels, 128 KB of it, for a brick it
/// gave something, and a tip that is empty there gives nothing.
#[test]
fn a_layer_keeps_nothing_of_a_brick_its_tip_is_empty_over() {
    let bricks = |heights: &[f32]| {
        let tip = Alpha::from_heights(4, 4, heights).expect("a square of heights");
        let (compound, mut volume, stamp) = wide(Actions::DRAW);
        let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
        volume.begin_stroke();
        layer.begin(true);
        compound.lay(&mut volume, &stamp, Some(&tip), &mut layer, &mut scratch);
        layer.bricks()
    };
    assert_eq!(bricks(&[0.0; 16]), 0);
    assert!(bricks(&[1.0; 16]) > 0, "a tip that is not empty laid nothing");
}
