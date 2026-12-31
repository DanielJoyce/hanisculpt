// SPDX-License-Identifier: AGPL-3.0-only

//! The tests of the symmetry types (`brush/symmetry_frames.rs`): the planes,
//! the radial copies, the frame and the label, and the reference every road
//! that walks the twins is held to (issue 438).

use super::*;
use crate::brush::BrushDirection;

/// The places every road walked before issue 438, each written out by its
/// own loop: the stamp's own, then every turn of every combination of the
/// enabled planes, with no turn left out. Where the radial count is even and
/// both planes through its axis are on, each place is in here twice (issue
/// 287). The reference the roads are held to: [`Symmetry::twins`] is this to
/// the bit where nothing repeats, and its first half where it does.
pub(crate) fn old_twins(symmetry: Symmetry, centre: Vec3) -> Vec<Flip> {
    let origin = symmetry.frame.origin + centre;
    let turn = glam::Mat3::from_quat(symmetry.frame.rotation);
    let back = turn.transpose();
    let axis = match symmetry.radial_axis {
        MirrorAxis::X => Vec3::X,
        MirrorAxis::Y => Vec3::Y,
        MirrorAxis::Z => Vec3::Z,
    };
    let copies = symmetry.radial();
    let mut out = vec![Flip::IDENTITY];
    for k in 0..copies {
        let spin = glam::Mat3::from_axis_angle(
            axis,
            std::f32::consts::TAU * f32::from(k) / f32::from(copies),
        );
        for combination in 0..8usize {
            if k == 0 && combination == 0 {
                continue;
            }
            let flips = |index: usize| combination & (1 << index) != 0;
            if (0..3).any(|index| flips(index) && !symmetry.enabled[index]) {
                continue;
            }
            let mut sign = Vec3::ONE;
            for index in 0..3 {
                if flips(index) {
                    sign[index] = -1.0;
                }
            }
            let local = spin * glam::Mat3::from_diagonal(sign);
            let linear = exact(turn * local * back);
            out.push(Flip { linear, offset: origin - linear * origin });
        }
    }
    out
}

/// A twin of the old loop's carried to its place, as the old loop carried
/// it: the stamp itself for the first.
pub(crate) fn old_stamps(symmetry: Symmetry, centre: Vec3, stamp: &Stamp) -> Vec<Stamp> {
    old_twins(symmetry, centre)
        .into_iter()
        .enumerate()
        .map(|(index, flip)| if index == 0 { *stamp } else { flip.carry(stamp) })
        .collect()
}

/// The symmetries the roads are held to the old loop under (the brief of
/// issue 438): one mirror, three, and six round Y with none; and the one
/// issue 287 saw doubled, sixteen round Y with all three.
pub(crate) fn roads_symmetries() -> [(&'static str, Symmetry); 4] {
    let all = Symmetry { enabled: [true; 3], ..Symmetry::OFF };
    [
        ("mirror X", Symmetry::X),
        ("mirrors X Y Z", all),
        ("six round Y", Symmetry::OFF.with_radial(6, MirrorAxis::Y)),
        ("sixteen round Y with X Y Z", all.with_radial(Symmetry::MAX_RADIAL, MirrorAxis::Y)),
    ]
}

/// A flip's every bit, to say "the same" without the rounding `==` allows
/// (`-0.0 == 0.0`).
pub(crate) fn bits(flip: Flip) -> [u32; 12] {
    let mut out = [0; 12];
    let numbers = flip.linear.to_cols_array().into_iter().chain(flip.offset.to_array());
    for (slot, number) in out.iter_mut().zip(numbers) {
        *slot = number.to_bits();
    }
    out
}

/// Whether two flips put a stamp in one place to within a rounding. Two
/// different places of a symmetry differ by a sixteenth of a turn at the
/// least, a difference of 0.07 in an entry (arithmetic: 1 - cos(TAU/16)), so
/// a thousandth is a rounding and not a place.
fn same_place(a: Flip, b: Flip, scale: f32) -> bool {
    let linear = (a.linear - b.linear).to_cols_array().into_iter().all(|d| d.abs() < 1e-3);
    linear && a.offset.distance(b.offset) < 1e-3 * (1.0 + scale)
}

/// How many different places there are among `flips`, to within a rounding.
fn distinct(flips: &[Flip], scale: f32) -> usize {
    let mut seen: Vec<Flip> = Vec::new();
    for flip in flips {
        if !seen.iter().any(|other| same_place(*other, *flip, scale)) {
            seen.push(*flip);
        }
    }
    seen.len()
}

/// The order of the group, by the table at [`Symmetry::twins`].
fn order(symmetry: Symmetry) -> usize {
    let planes = symmetry.enabled.iter().filter(|on| **on).count();
    let n = usize::from(symmetry.radial());
    let along = symmetry.radial_axis.index();
    let both_through = (0..3).filter(|index| *index != along).all(|index| symmetry.enabled[index]);
    let all = n << planes;
    if n % 2 == 0 && both_through { all / 2 } else { all }
}

/// Every radial count, every set of planes and every axis.
fn every_symmetry() -> impl Iterator<Item = Symmetry> {
    (1..=Symmetry::MAX_RADIAL).flat_map(|copies| {
        MirrorAxis::ALL.into_iter().flat_map(move |axis| {
            (0..8usize).map(move |set| Symmetry {
                enabled: [set & 1 != 0, set & 2 != 0, set & 4 != 0],
                ..Symmetry::OFF.with_radial(copies, axis)
            })
        })
    })
}

/// What holds of the twins of one symmetry: each place once; every place the
/// old loop reached, reached; the count the order of the group; and what is
/// kept is the old loop's to the bit, in its order.
fn holds(symmetry: Symmetry, centre: Vec3) -> Result<(), String> {
    let scale = symmetry.frame.origin.length() + centre.length();
    let twins = symmetry.twins(centre);
    let old = old_twins(symmetry, centre);
    for (index, flip) in twins.iter().enumerate() {
        if let Some(other) =
            twins[..index].iter().position(|other| same_place(*other, *flip, scale))
        {
            return Err(format!("{symmetry:?}: twins {other} and {index} are one place"));
        }
    }
    if let Some(lost) =
        old.iter().position(|flip| !twins.iter().any(|t| same_place(*t, *flip, scale)))
    {
        return Err(format!("{symmetry:?}: the old loop's place {lost} is not among the twins"));
    }
    if twins.len() != distinct(&old, scale) || twins.len() != order(symmetry) {
        return Err(format!(
            "{symmetry:?}: {} twins, {} places among the old loop's {}, an order of {}",
            twins.len(),
            distinct(&old, scale),
            old.len(),
            order(symmetry)
        ));
    }
    let kept: Vec<[u32; 12]> = old[..twins.len()].iter().map(|flip| bits(*flip)).collect();
    let now: Vec<[u32; 12]> = twins.iter().map(|flip| bits(*flip)).collect();
    if kept != now {
        return Err(format!("{symmetry:?}: the twins are not the old loop's to the bit"));
    }
    Ok(())
}

/// Issue 287: every radial count from 1 to 16, every set of planes and every
/// axis, in no frame and in a turned one, puts a stamp in each place once,
/// as many as the group has, and those the old loop put it in to the bit.
#[test]
fn each_place_once_for_every_count_and_every_set_of_planes() {
    let frame = SymmetryFrame {
        origin: Vec3::new(3.0, -1.0, 2.0),
        rotation: glam::Quat::from_rotation_y(0.7) * glam::Quat::from_rotation_x(0.3),
    };
    let mut cases = 0;
    let mut most = 0;
    for symmetry in every_symmetry() {
        for framed in [symmetry, symmetry.in_frame(frame)] {
            holds(framed, Vec3::new(0.5, 0.25, -1.0)).unwrap_or_else(|said| panic!("{said}"));
            cases += 1;
        }
        most = most.max(symmetry.twins(Vec3::ZERO).len());
    }
    assert_eq!(cases, 16 * 3 * 8 * 2);
    assert_eq!(most, Symmetry::MAX_TWINS, "the most places is not the array's size");
}

/// The case of issue 287 by name: sixteen round an axis with all three
/// planes was 128 stamps at 64 places, each twice; it is 64.
#[test]
fn sixteen_round_an_axis_with_three_planes_is_sixty_four_places() {
    let all = Symmetry { enabled: [true; 3], ..Symmetry::OFF };
    for axis in MirrorAxis::ALL {
        let most = all.with_radial(Symmetry::MAX_RADIAL, axis);
        assert_eq!(old_twins(most, Vec3::ZERO).len(), 128);
        assert_eq!(most.twins(Vec3::ZERO).len(), 64);
    }
    // An odd count does not repeat: fifteen with all three is 120.
    assert_eq!(all.with_radial(15, MirrorAxis::Y).twins(Vec3::ZERO).len(), 120);
    // Nor does an even count with one plane through its axis off.
    let two = all.with_axis(MirrorAxis::Z, false).with_radial(16, MirrorAxis::Y);
    assert_eq!(two.twins(Vec3::ZERO).len(), 64);
    assert_eq!(old_twins(two, Vec3::ZERO).len(), 64);
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(512))]

    /// What holds in no frame holds in any frame and about any centre.
    #[test]
    fn each_place_once_in_any_frame(
        copies in 1..=Symmetry::MAX_RADIAL,
        axis in 0..3usize,
        set in 0..8usize,
        turn in proptest::array::uniform3(-3.2f32..3.2),
        origin in proptest::array::uniform3(-100.0f32..100.0),
        centre in proptest::array::uniform3(-50.0f32..50.0),
    ) {
        let frame = SymmetryFrame {
            origin: Vec3::from(origin),
            rotation: glam::Quat::from_euler(glam::EulerRot::XYZ, turn[0], turn[1], turn[2]),
        };
        let symmetry = Symmetry {
            enabled: [set & 1 != 0, set & 2 != 0, set & 4 != 0],
            ..Symmetry::OFF.with_radial(copies, MirrorAxis::ALL[axis])
        }
        .in_frame(frame);
        let held = holds(symmetry, Vec3::from(centre));
        proptest::prop_assert!(held.is_ok(), "{}", held.unwrap_err());
    }
}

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
    let four = Symmetry::OFF.with_radial(4, MirrorAxis::Y);
    assert!(!four.is_off());
    let places = four.twins(Vec3::ZERO);
    let twins: Vec<Stamp> = places.stamps(&stamp).skip(1).collect();
    assert_eq!(twins.len(), 3);
    for twin in &twins {
        // Round the Y axis: the same height and distance from it, and the
        // normal still pointing straight out from the axis.
        assert!((twin.centre.y - 2.0).abs() < 1e-5);
        let flat = Vec3::new(twin.centre.x, 0.0, twin.centre.z);
        assert!((flat.length() - 5.0).abs() < 1e-4);
        assert!(twin.normal.dot(flat.normalize()) > 0.9999, "the normal did not turn");
    }
    let quarter = glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * stamp.centre;
    assert!(twins.iter().any(|twin| twin.centre.distance(quarter) < 1e-4));

    let with_x = Symmetry::X.with_radial(3, MirrorAxis::Y);
    assert_eq!(with_x.twins(Vec3::ZERO).len(), 6, "3 turns of 2");
}

/// A quarter turn, a half turn and a mirror are exact, in no frame and in
/// one that is itself quarter turns or lies along the axis (issue 605): every
/// entry nought or one, and a point of the lattice taken to a point of it to
/// the bit and back. The frames are turned as the gizmo turns them, a turn on
/// a turn.
#[test]
fn a_turn_that_is_an_axis_but_for_rounding_is_exact() {
    use std::f32::consts::FRAC_PI_2;
    let quarter = |axis: MirrorAxis| match axis {
        MirrorAxis::X => glam::Quat::from_rotation_x(FRAC_PI_2),
        MirrorAxis::Y => glam::Quat::from_rotation_y(FRAC_PI_2),
        MirrorAxis::Z => glam::Quat::from_rotation_z(FRAC_PI_2),
    };
    let mut frames = vec![glam::Quat::IDENTITY];
    for step in 0..40 {
        let last = frames[frames.len() - 1];
        frames.push((quarter(MirrorAxis::ALL[step * step % 3]) * last).normalize());
    }
    let exactly = |entry: f32| entry == 0.0 || entry.abs() == 1.0;
    let at = Vec3::new(37.0, -12.0, 5.0);
    let mut rounded = 0;
    for rotation in frames {
        let frame = SymmetryFrame { origin: Vec3::new(2.0, -8.0, 16.0), rotation };
        for symmetry in every_symmetry().filter(|one| [1, 2, 4].contains(&one.radial())) {
            for flip in symmetry.in_frame(frame).twins(Vec3::ONE).iter() {
                assert!(flip.linear.to_cols_array().into_iter().all(exactly), "{flip:?}");
                let there = flip.point(at);
                assert_eq!(there, there.round(), "{flip:?}");
                assert_eq!(flip.inverse().point(there), at, "{flip:?}");
            }
        }
        let turned = glam::Mat3::from_quat(rotation).to_cols_array();
        rounded += turned.into_iter().filter(|entry| !exactly(*entry)).count();
    }
    // Control: the frames themselves are off by a rounding.
    assert!(rounded > 20, "{rounded} entries rounded");
    // About its own axis a frame may lie at any angle.
    let leaned = SymmetryFrame { origin: Vec3::ZERO, rotation: glam::Quat::from_rotation_y(0.7) };
    let four = Symmetry::OFF.with_radial(4, MirrorAxis::Y).in_frame(leaned);
    for flip in four.twins(Vec3::ZERO).iter() {
        assert!(flip.linear.to_cols_array().into_iter().all(exactly), "{flip:?}");
    }
}

/// And a turn that is no axis is not taken for one: of seven and of eleven
/// copies every entry off the axis is the turn's own to the bit.
#[test]
fn a_turn_of_seven_or_eleven_is_not_touched() {
    for copies in [7, 11] {
        let twins = Symmetry::OFF.with_radial(copies, MirrorAxis::Y).twins(Vec3::ZERO);
        for (k, flip) in twins.iter().enumerate().skip(1) {
            let turn = std::f32::consts::TAU * k as f32 / f32::from(copies);
            let own = glam::Mat3::from_axis_angle(Vec3::Y, turn);
            for (column, entry) in [(0, 0), (0, 2), (2, 0), (2, 2)] {
                let (now, was) = (flip.linear.col(column)[entry], own.col(column)[entry]);
                assert_eq!(now.to_bits(), was.to_bits(), "{copies} copies, {k}");
            }
            assert_eq!(flip.linear.y_axis, Vec3::Y, "its axis is the axis");
        }
    }
}

/// In a body's frame, the planes are the frame's: turned a quarter about
/// Z and moved to x = 10, X mirroring reflects across the frame's own X
/// plane there; and every copy is undone by its inverse.
#[test]
fn a_frame_carries_the_planes() {
    let frame = SymmetryFrame {
        origin: Vec3::new(10.0, 0.0, 0.0),
        rotation: glam::Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
    };
    let symmetry = Symmetry::X.in_frame(frame);
    let twins = symmetry.twins(Vec3::ZERO);
    let flips = twins.copies();
    assert_eq!(flips.len(), 1);
    // The frame's X is the world's Y, through (10, 0, 0): a point above
    // it lands the same distance below.
    let at = Vec3::new(10.0, 3.0, 1.0);
    let twin = flips[0].point(at);
    assert!(twin.distance(Vec3::new(10.0, -3.0, 1.0)) < 1e-5, "{twin}");
    assert!(flips[0].direction(Vec3::Y).distance(-Vec3::Y) < 1e-5);
    assert!(flips[0].inverse().point(twin).distance(at) < 1e-5);

    // Radial copies in the frame turn about its own axis.
    let round = Symmetry::OFF.with_radial(2, MirrorAxis::X).in_frame(frame);
    let twins = round.twins(Vec3::ZERO);
    let flips = twins.copies();
    assert_eq!(flips.len(), 1);
    // Half a turn about the frame's X, the world's Y through x = 10.
    let turned = flips[0].point(Vec3::new(12.0, 5.0, 0.0));
    assert!(turned.distance(Vec3::new(8.0, 5.0, 0.0)) < 1e-4, "{turned}");
}

#[test]
fn each_axis_mirrors_across_its_own_plane_and_combinations_reach_every_octant() {
    let stamp = Stamp::new(Vec3::new(3.0, 5.0, 7.0), Vec3::new(1.0, 0.0, 0.0), BrushDirection::Add);
    let copies = |symmetry: Symmetry| -> Vec<Stamp> {
        symmetry.twins(Vec3::ZERO).stamps(&stamp).skip(1).collect()
    };

    // One plane gives one twin, with exactly that component negated.
    for (axis, expected) in [
        (MirrorAxis::X, Vec3::new(-3.0, 5.0, 7.0)),
        (MirrorAxis::Y, Vec3::new(3.0, -5.0, 7.0)),
        (MirrorAxis::Z, Vec3::new(3.0, 5.0, -7.0)),
    ] {
        let twins = copies(Symmetry::OFF.with_axis(axis, true));
        assert_eq!(twins.len(), 1, "{} alone should give one twin", axis.label());
        assert_eq!(twins[0].centre, expected);
    }

    // Two planes give three twins, three planes give seven: every octant
    // except the one the original is already in.
    let two = Symmetry::OFF.with_axis(MirrorAxis::X, true).with_axis(MirrorAxis::Y, true);
    assert_eq!(copies(two).len(), 3);

    let all = Symmetry { enabled: [true; 3], ..Symmetry::OFF };
    let twins = copies(all);
    assert_eq!(twins.len(), 7, "three planes, every octant but the stamp's own");

    let mut octants: Vec<[bool; 3]> = twins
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
    let twins = Symmetry::X.twins(Vec3::ZERO);
    let twin = twins.stamps(&stamp).nth(1).expect("a twin across X");

    // Still pointing out of the sphere, not back into it. Reflecting the
    // position without the normal would make the mirrored stamp carve.
    assert_eq!(twin.normal, Vec3::new(-1.0, 0.0, 0.0));
    assert!(twin.normal.dot(twin.centre) > 0.0);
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

    let centre = Vec3::new(10.0, 0.0, 0.0);
    let twins = Symmetry::X.twins(centre);
    assert_eq!(twins.copies().len(), 1);
    let twin = twins.stamps(&stamp).nth(1).expect("a twin across X");
    // Two millimetres past the plane at x = 10 goes to two before it, and
    // the axes the plane does not cross are untouched.
    assert_eq!(twin.centre, Vec3::new(8.0, 3.0, 0.0));
    // A direction has no position to be reflected about, so it takes the
    // sign alone: an offset here would push every twin along +x by twice
    // the centre.
    assert_eq!(twin.normal, Vec3::NEG_X);
    assert_eq!(twin.tangent, Vec3::new(0.0, 0.0, 1.0));

    // And a centre of zero is the behaviour every caller has today.
    let twins = Symmetry::X.twins(Vec3::ZERO);
    let twin = twins.stamps(&stamp).nth(1).expect("a twin across X");
    assert_eq!(twin.centre, Vec3::new(-12.0, 3.0, 0.0));
}

/// Off is the stamp's own place alone, and the stamp itself, untouched.
#[test]
fn symmetry_off_is_the_stamp_alone() {
    let stamp = Stamp::new(Vec3::new(-0.0, 1.0, 2.0), Vec3::X, BrushDirection::Add);
    assert!(Symmetry::OFF.is_off());
    let twins = Symmetry::OFF.twins(Vec3::ZERO);
    assert_eq!(twins.len(), 1);
    assert!(twins.copies().is_empty());
    let own = twins.stamps(&stamp).next().expect("the stamp's own place");
    assert_eq!(bits(twins[0]), bits(Flip::IDENTITY));
    assert_eq!(bits(own.twin), bits(Flip::IDENTITY));
    assert_eq!(own.centre.x.to_bits(), (-0.0f32).to_bits(), "the stamp went through a multiply");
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
