// SPDX-License-Identifier: AGPL-3.0-only

//! The tests of the symmetry types (`brush/symmetry_frames.rs`): the planes,
//! the radial copies, the frame and the label.

use super::*;
use crate::brush::BrushDirection;

/// The reason symmetry became a set: the combinations are the useful part.
/// Radial copies go round their axis evenly, each turned with its
/// normal and its tangent; with a plane as well, every turn of the
/// mirror too.
#[test]
fn radial_copies_go_round_their_axis() {
    let stamp = Stamp {
        tangent: Vec3::Z,
        ..Stamp::new(Vec3::new(5.0, 2.0, 0.0), Vec3::X, BrushDirection::Add)
    };
    let mut twins = [stamp; Symmetry::MAX_MIRRORS];
    let four = Symmetry::OFF.with_radial(4, MirrorAxis::Y);
    assert!(!four.is_off());
    assert_eq!(four.mirrors(&stamp, Vec3::ZERO, &mut twins), 3);
    for twin in &twins[..3] {
        // Round the Y axis: the same height and distance from it, and the
        // normal still pointing straight out from the axis.
        assert!((twin.centre.y - 2.0).abs() < 1e-5);
        let flat = Vec3::new(twin.centre.x, 0.0, twin.centre.z);
        assert!((flat.length() - 5.0).abs() < 1e-4);
        assert!(twin.normal.dot(flat.normalize()) > 0.9999, "the normal did not turn");
    }
    let quarter = glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * stamp.centre;
    assert!(twins[..3].iter().any(|twin| twin.centre.distance(quarter) < 1e-4));

    let with_x = Symmetry::X.with_radial(3, MirrorAxis::Y);
    assert_eq!(with_x.mirrors(&stamp, Vec3::ZERO, &mut twins), 5, "3 turns of 2, less one");
    let most = Symmetry { enabled: [true; 3], ..Symmetry::OFF }
        .with_radial(Symmetry::MAX_RADIAL, MirrorAxis::Z);
    assert_eq!(most.mirrors(&stamp, Vec3::ZERO, &mut twins), Symmetry::MAX_MIRRORS);
}

/// In a body's frame, the planes are the frame's: turned a quarter about
/// Z and moved to x = 10, X mirroring reflects across the frame's own X
/// plane there; and every copy undoes by `source_of`.
#[test]
fn a_frame_carries_the_planes() {
    let frame = SymmetryFrame {
        origin: Vec3::new(10.0, 0.0, 0.0),
        rotation: glam::Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
    };
    let symmetry = Symmetry::X.in_frame(frame);
    let mut flips = [Flip::IDENTITY; Symmetry::MAX_MIRRORS];
    assert_eq!(symmetry.flips(Vec3::ZERO, &mut flips), 1);
    // The frame's X is the world's Y, through (10, 0, 0): a point above
    // it lands the same distance below.
    let at = Vec3::new(10.0, 3.0, 1.0);
    let twin = flips[0].point(at);
    assert!(twin.distance(Vec3::new(10.0, -3.0, 1.0)) < 1e-5, "{twin}");
    assert!(flips[0].direction(Vec3::Y).distance(-Vec3::Y) < 1e-5);
    assert!(flips[0].source_of(twin).distance(at) < 1e-5);

    // Radial copies in the frame turn about its own axis.
    let round = Symmetry::OFF.with_radial(2, MirrorAxis::X).in_frame(frame);
    assert_eq!(round.flips(Vec3::ZERO, &mut flips), 1);
    // Half a turn about the frame's X, the world's Y through x = 10.
    let turned = flips[0].point(Vec3::new(12.0, 5.0, 0.0));
    assert!(turned.distance(Vec3::new(8.0, 5.0, 0.0)) < 1e-4, "{turned}");
}

#[test]
fn each_axis_mirrors_across_its_own_plane_and_combinations_reach_every_octant() {
    let stamp = Stamp::new(Vec3::new(3.0, 5.0, 7.0), Vec3::new(1.0, 0.0, 0.0), BrushDirection::Add);
    let mut twins = [stamp; Symmetry::MAX_MIRRORS];

    // One plane gives one twin, with exactly that component negated.
    for (axis, expected) in [
        (MirrorAxis::X, Vec3::new(-3.0, 5.0, 7.0)),
        (MirrorAxis::Y, Vec3::new(3.0, -5.0, 7.0)),
        (MirrorAxis::Z, Vec3::new(3.0, 5.0, -7.0)),
    ] {
        let count = Symmetry::OFF.with_axis(axis, true).mirrors(&stamp, Vec3::ZERO, &mut twins);
        assert_eq!(count, 1, "{} alone should give one twin", axis.label());
        assert_eq!(twins[0].centre, expected);
    }

    // Two planes give three twins, three planes give seven: every octant
    // except the one the original is already in.
    let two = Symmetry::OFF.with_axis(MirrorAxis::X, true).with_axis(MirrorAxis::Y, true);
    assert_eq!(two.mirrors(&stamp, Vec3::ZERO, &mut twins), 3);

    let all = Symmetry { enabled: [true; 3], ..Symmetry::OFF };
    let count = all.mirrors(&stamp, Vec3::ZERO, &mut twins);
    assert_eq!(count, 7, "three planes, every octant but the stamp's own");

    let mut octants: Vec<[bool; 3]> = twins[..count]
        .iter()
        .map(|twin| [twin.centre.x < 0.0, twin.centre.y < 0.0, twin.centre.z < 0.0])
        .collect();
    octants.sort();
    octants.dedup();
    assert_eq!(octants.len(), 7, "the twins overlapped instead of covering seven octants");
    assert!(
        !octants.contains(&[false, false, false]),
        "a twin landed on top of the original stamp"
    );
}

#[test]
fn a_mirrored_normal_is_reflected_along_with_the_position() {
    let stamp = Stamp::new(Vec3::new(4.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), BrushDirection::Add);
    let mut twins = [stamp; Symmetry::MAX_MIRRORS];
    Symmetry::X.mirrors(&stamp, Vec3::ZERO, &mut twins);

    // Still pointing out of the sphere, not back into it. Reflecting the
    // position without the normal would make the mirrored stamp carve.
    assert_eq!(twins[0].normal, Vec3::new(-1.0, 0.0, 0.0));
    assert!(twins[0].normal.dot(twins[0].centre) > 0.0);
}

/// The centre parameter, measured somewhere it can actually be wrong.
///
/// Every call site passes the lattice origin today, so with the centre at
/// zero a mirror that ignored the parameter entirely would pass every other
/// test in this file. This is the one that fails the day the offset is
/// dropped -- and the one that fails if it is applied to the normal or the
/// tangent as well, which would send the twin's material the wrong way.
#[test]
fn a_mirror_about_an_offset_centre_moves_the_position_and_not_the_direction() {
    let stamp = Stamp::new(Vec3::new(12.0, 3.0, 0.0), Vec3::X, BrushDirection::Add)
        .with_tangent(Vec3::new(0.0, 0.0, 1.0));
    let mut twins = [stamp; Symmetry::MAX_MIRRORS];

    let centre = Vec3::new(10.0, 0.0, 0.0);
    assert_eq!(Symmetry::X.mirrors(&stamp, centre, &mut twins), 1);
    // Two millimetres past the plane at x = 10 goes to two before it, and
    // the axes the plane does not cross are untouched.
    assert_eq!(twins[0].centre, Vec3::new(8.0, 3.0, 0.0));
    // A direction has no position to be reflected about, so it takes the
    // sign alone: an offset here would push every twin along +x by twice
    // the centre.
    assert_eq!(twins[0].normal, Vec3::NEG_X);
    assert_eq!(twins[0].tangent, Vec3::new(0.0, 0.0, 1.0));

    // And a centre of zero is the behaviour every caller has today.
    assert_eq!(Symmetry::X.mirrors(&stamp, Vec3::ZERO, &mut twins), 1);
    assert_eq!(twins[0].centre, Vec3::new(-12.0, 3.0, 0.0));
}

#[test]
fn symmetry_off_produces_no_twins_at_all() {
    let stamp = Stamp::new(Vec3::X, Vec3::X, BrushDirection::Add);
    let mut twins = [stamp; Symmetry::MAX_MIRRORS];
    assert!(Symmetry::OFF.is_off());
    assert_eq!(Symmetry::OFF.mirrors(&stamp, Vec3::ZERO, &mut twins), 0);
    assert_eq!(Symmetry::default(), Symmetry::OFF);
}

#[test]
fn the_label_names_every_enabled_plane() {
    assert_eq!(Symmetry::OFF.label(), "Off");
    assert_eq!(Symmetry::X.label(), "X");
    assert_eq!(
        Symmetry::OFF.with_axis(MirrorAxis::X, true).with_axis(MirrorAxis::Z, true).label(),
        "XZ"
    );
    assert_eq!(Symmetry { enabled: [true; 3], ..Symmetry::OFF }.label(), "XYZ");
    assert_eq!(Symmetry::OFF.with_radial(6, MirrorAxis::Y).label(), "6 round Y");
    assert_eq!(Symmetry::X.with_radial(3, MirrorAxis::Z).label(), "X, 3 round Z");
}
