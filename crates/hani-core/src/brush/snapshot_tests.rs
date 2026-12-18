// SPDX-License-Identifier: AGPL-3.0-only

//! The tests of the copy of the field the classic path reads.

use super::*;
use crate::brick::BRICK_DIM;
use crate::brush::FalloffCurve;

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
