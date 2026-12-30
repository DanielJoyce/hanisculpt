// SPDX-License-Identifier: AGPL-3.0-only

//! What a body made from another keeps of it ([`Volume::made_into`]), over
//! every road that makes one (issue 703).

use glam::{IVec3, Vec3};

use super::Volume;
use crate::body::Document;
use crate::cut::clip::ClipPlane;
use crate::cut::part::PartPlan;
use crate::deform::{Axis, DeformKind, Deformation};
use crate::extract::Extraction;
use crate::orientation::{AxisRotation, Facing};
use crate::pyramid::FormPyramid;
use crate::similarity::Similarity;
use crate::solid::{Lift, lifted};

/// What is set on a body and is not its voxels, each by its name.
///
/// Taken apart with no `..`, so that a field added to `Volume` does not
/// compile until it is said here whether it is such a setting: then it is
/// asked of every road below.
fn settings(volume: &Volume) -> Vec<(&'static str, u32)> {
    let Volume {
        pooling,
        pooling_reach,
        bare,
        voxel_size: _,
        drift: _,
        bricks: _,
        mask: _,
        paint: _,
        layers: _,
        dirty: _,
        recorder: _,
        mask_recorder: _,
        paint_recorder: _,
        mask_polarity: _,
        relief: _,
        field_generation: _,
        strokes_begun: _,
        field_touched: _,
        scratch: _,
    } = volume;
    let [red, green, blue] = *bare;
    vec![
        ("pooling", pooling.to_bits()),
        ("pooling_reach", pooling_reach.to_bits()),
        ("bare", u32::from_be_bytes([0, red, green, blue])),
    ]
}

/// Two balls apart, one of them masked over on a side, with every setting
/// another than the usual and a stroke open that has added a third.
fn body() -> Volume {
    let mut body = Volume::new(0.5);
    body.seed_sphere(Vec3::ZERO, 8.0);
    body.edit_mask(
        IVec3::splat(-20),
        IVec3::splat(20),
        |_, at, _| if at.x > 0.0 { 255 } else { 0 },
    );
    body.set_pooling(3.0);
    body.set_pooling_reach(4.0);
    body.set_bare([92, 138, 88]);
    for ((name, set), (_, usual)) in settings(&body).into_iter().zip(settings(&Volume::new(0.5))) {
        assert_ne!(set, usual, "the fixture leaves {name} as it is on a new body");
    }
    let other = |at: Vec3| (at.distance(Vec3::new(24.0, 0.0, 0.0)) - 4.0) / 0.5;
    body.edit_box(Vec3::new(17.0, -7.0, -7.0), Vec3::new(31.0, 7.0, 7.0), |at, value| {
        value.min(other(at))
    });
    body.begin_stroke();
    let third = |at: Vec3| (at.distance(Vec3::new(-24.0, 0.0, 0.0)) - 4.0) / 0.5;
    body.edit_box(Vec3::new(-31.0, -7.0, -7.0), Vec3::new(-17.0, 7.0, 7.0), |at, value| {
        value.min(third(at))
    });
    body
}

#[test]
fn a_body_made_from_another_keeps_what_was_set_on_it() {
    let body = body();
    let wanted = settings(&body);
    let place = |scale: f32| {
        Similarity::about(Vec3::ZERO, glam::Quat::from_rotation_y(0.5), Vec3::splat(scale), Vec3::X)
    };
    let twist = Deformation { kind: DeformKind::Twist, axis: Axis::Y, amount: 30.0 };
    let plate = Extraction { thickness_mm: 2.0, inward: 0.5, offset_mm: 0.0, feathered: false };
    let form = FormPyramid::build(&body, 2);
    let middle = ClipPlane { point: Vec3::ZERO, normal: Vec3::Y };
    let (above, below) =
        body.parted(&PartPlan { plane: middle, islands: Vec::new(), keys: Vec::new() });
    let mut roads: Vec<(&str, Volume)> = vec![
        ("copied", body.duplicated(IVec3::ONE)),
        ("its shape alone", body.shape_only()),
        ("moved by bricks", body.shifted(IVec3::splat(32))),
        ("moved by part of a brick", body.shifted(IVec3::splat(5))),
        ("turned and scaled", body.warped(place(1.2))),
        ("made finer", body.resampled(0.25)),
        ("made coarser", body.resampled(0.75)),
        ("turned by a quarter", body.rotated(AxisRotation::taking(Facing::Up, Facing::Front))),
        ("deformed", body.deformed(twist).expect("a surface")),
        ("hollowed", body.shelled(2.0).expect("hollowed")),
        ("extracted", body.extracted(plate).expect("a masked part")),
        ("inflated", body.bulked(&form, 0, 0.25).expect("a bulk")),
        ("with less detail", body.with_detail_gain(&form, 0, 0.5).expect("a gain")),
        ("a level of its pyramid", body.coarsened()),
        ("what a stroke added", lifted(&body, Lift::Added)),
        ("above a parting", above),
        ("below a parting", below),
    ];
    let split = |along_the_mask: bool| {
        let mut document = Document::from_volume(body.duplicated(IVec3::ZERO));
        let source = document.active();
        if along_the_mask {
            document.split_masked(source).expect("a half masked body divides");
        } else {
            let plan = document.split_plan(source).expect("a body to look at");
            document.split(plan).expect("three parts");
        }
        assert!(document.body_count() > 1, "nothing was split");
        document.bodies().map(|(_, part)| part.duplicated(IVec3::ZERO)).collect::<Vec<_>>()
    };
    roads.extend(split(true).into_iter().map(|part| ("a side of a mask", part)));
    roads.extend(split(false).into_iter().map(|part| ("a part split off", part)));
    for (road, made) in roads {
        assert!(made.brick_coords().next().is_some(), "{road}: nothing was made");
        assert_eq!(settings(&made), wanted, "{road}");
    }
    // One with nothing in it comes back by a shorter way.
    let mut empty = Volume::new(0.5);
    empty.set_pooling(3.0);
    empty.set_pooling_reach(4.0);
    empty.set_bare([92, 138, 88]);
    for (road, made) in [
        ("an empty one resampled", empty.resampled(0.25)),
        ("an empty one scaled", empty.warped(place(1.2))),
    ] {
        assert_eq!(settings(&made), wanted, "{road}");
    }
}
