// SPDX-License-Identifier: AGPL-3.0-only

//! Copies of a Move whose balls keep apart and whose boxes meet at a corner
//! (found in review of issue 860). The corner of one box then holds voxels of
//! the other ball, written from this box's own locked copy, which has to go as
//! far as they are read from.

use glam::{IVec3, Quat, Vec3};
use proptest::prelude::*;

use super::super::compound::{Profile, Shape};
use super::super::symmetry_frames::SymmetryFrame;
use super::super::{Brush, BrushKind, BrushScratch, MirrorAxis, Symmetry};
use super::MoveStroke;
use crate::region::FieldRegion;
use crate::{NARROW_BAND, Volume};

const MIDDLE: Vec3 = Vec3::splat(48.0);
const RADIUS: f32 = 12.0;

/// Ground with waves in it: a surface under every ball, nowhere the same.
fn ground() -> Volume {
    let mut volume = Volume::new(1.0);
    volume.edit_voxels(IVec3::ZERO, IVec3::splat(96), |_, at, _| {
        let wave = 3.0 * ((at.x * 0.35).sin() + (at.z * 0.3).cos());
        (at.y - MIDDLE.y - wave).clamp(-NARROW_BAND, NARROW_BAND)
    });
    volume
}

/// How many voxels that a drag of `way` moves are not what the same warp reads
/// from the whole of the body, and by how much the furthest off is.
fn off(plateau: f32, symmetry: Symmetry, at: Vec3, way: Vec3) -> (usize, f32) {
    let mut volume = ground();
    let mut whole = FieldRegion::new();
    volume.snapshot(IVec3::splat(-16), IVec3::splat(112), &mut whole);
    let brush = Brush { kind: BrushKind::Move, radius: RADIUS, strength: 1.0, ..Brush::default() };
    let profile = Profile { shape: Shape::Smooth, plateau };
    let mut stroke = MoveStroke::new();
    let mut scratch = BrushScratch::new();
    let body = scratch.settle(&mut volume);
    stroke.begin_shaped(body, &brush, profile, at, symmetry, MIDDLE);
    stroke.drag_to(scratch.settle(&mut volume), at + way, 1.0);

    let (mut many, mut most) = (0, 0.0_f32);
    for anchor in &stroke.anchors {
        for z in anchor.lo.z..=anchor.hi.z {
            for y in anchor.lo.y..=anchor.hi.y {
                for x in anchor.lo.x..=anchor.hi.x {
                    let voxel = IVec3::new(x, y, z);
                    let Some(shift) = stroke.summed(voxel.as_vec3()) else { continue };
                    let right = whole.sample(voxel.as_vec3() - shift);
                    let by = (right - volume.sample_voxel(voxel)).abs();
                    if by > 1e-3 {
                        many += 1;
                        most = most.max(by);
                    }
                }
            }
        }
    }
    (many, most)
}

/// Every way in the plane of the ground, by eighths of a turn.
fn ways() -> impl Iterator<Item = Vec3> {
    (0..8).map(|eighth| Quat::from_rotation_y(eighth as f32 * 0.785) * Vec3::X * RADIUS)
}

/// [`off`] for every one of [`ways`], smooth and half flat: nought.
fn none_is_off(symmetry: Symmetry, at: Vec3) {
    for plateau in [0.0, 0.5] {
        for way in ways() {
            let (many, most) = off(plateau, symmetry, at, way);
            assert_eq!(many, 0, "flat {plateau}, dragged by {way}: off by up to {most} voxels");
        }
    }
}

/// Four copies round an axis, gripped 1.45 radii from it: 2.05 radii from one
/// to the next.
#[test]
fn copies_round_an_axis_whose_boxes_meet_at_a_corner_read_the_body_there() {
    let symmetry = Symmetry::OFF.with_radial(4, MirrorAxis::Y);
    none_is_off(symmetry, MIDDLE + Vec3::X * RADIUS * 1.45);
}

/// One mirror, in a frame turned by an eighth: the two are as far apart as
/// those, and a mirror along the lattice has no such corner.
#[test]
fn a_mirror_in_a_turned_frame_whose_boxes_meet_at_a_corner_reads_the_body_there() {
    let rotation = Quat::from_rotation_y(std::f32::consts::FRAC_PI_4);
    let symmetry = Symmetry::OFF
        .with_axis(MirrorAxis::X, true)
        .in_frame(SymmetryFrame { origin: Vec3::ZERO, rotation });
    none_is_off(symmetry, MIDDLE + rotation * Vec3::X * RADIUS * 1.025);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// However the frame is turned, for copies from a diameter apart to where
    /// no two boxes can meet, with a mirror (and so closer) or without.
    #[test]
    fn what_a_drag_moves_is_read_from_the_body(
        turned in prop::array::uniform3(-3.2_f32..3.2),
        mirrored in any::<bool>(),
        copies in 2_u8..=4,
        apart in 2.0_f32..3.5,
        round in -3.2_f32..3.2,
        way in prop::array::uniform3(-1.0_f32..1.0).prop_filter("a way", |way| {
            Vec3::from_array(*way).length() > 0.1
        }),
        plateau in 0.0_f32..0.9,
    ) {
        let rotation = Quat::from_euler(glam::EulerRot::XYZ, turned[0], turned[1], turned[2]);
        let symmetry = Symmetry::OFF
            .with_axis(MirrorAxis::X, mirrored)
            .with_radial(copies, MirrorAxis::Y)
            .in_frame(SymmetryFrame { origin: Vec3::ZERO, rotation });
        let from_the_axis = apart / (2.0 * (std::f32::consts::PI / f32::from(copies)).sin());
        let at = rotation * Quat::from_rotation_y(round) * Vec3::X * from_the_axis * RADIUS;
        let way = Vec3::from_array(way).normalize() * RADIUS;
        let (many, most) = off(plateau, symmetry, MIDDLE + at, way);
        prop_assert_eq!(many, 0, "off by up to {} voxels", most);
    }
}
