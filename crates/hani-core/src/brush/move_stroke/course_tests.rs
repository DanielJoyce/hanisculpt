// SPDX-License-Identifier: AGPL-3.0-only

//! That what a [`Course`] passes over at once is what its steps come to one by
//! one, and that the box it says a box comes from holds all that does.

use proptest::prelude::*;

use super::super::compound::{MOST_PLATEAU, Profile, Shape};
use super::*;

/// The way back step by step, with nothing passed over.
fn one_by_one(course: &Course, mut at: Vec3, free: f32) -> Vec3 {
    let most = course.reach.step;
    for step in (1..=course.steps()).rev() {
        let carried = course.ways.iter().map(|way| {
            let weight = course.reach.weight(at.distance(way[step - 1]));
            (way[step] - way[step - 1]) * weight
        });
        at -= carried.sum::<Vec3>().clamp_length_max(most) * free;
    }
    at
}

prop_compose! {
    /// The way of a brush and its copies across up to three planes near it, of
    /// whole steps that turn as they go, and a shorter one at the end.
    fn courses()(
        shape in prop::sample::select(&Shape::ALL),
        plateau in prop_oneof![Just(0.0), Just(MOST_PLATEAU), 0.0..=MOST_PLATEAU],
        radius in 2.0_f32..30.0,
        slowed in prop_oneof![Just(1.0_f32), Just(0.5)],
        turns in prop::collection::vec(-0.6_f32..0.6, 2..60),
        last in 0.0_f32..1.0,
        planes in 0_usize..4,
        from in prop::array::uniform3(0.0_f32..12.0),
    ) -> Course {
        let profile = Profile { shape, plateau };
        let step = max_drag(profile, radius, 1.0) * slowed;
        let steepest = profile.max_slope(1.0 / radius) / radius;
        let reach = Reach { radius, step, slope: profile.slope(), steepest };
        let (mut at, mut angle) = (Vec3::from_array(from), 0.0_f32);
        let mut way = vec![at];
        for (index, turn) in turns.iter().enumerate() {
            angle += turn;
            let long = if index + 1 == turns.len() { step * last } else { step };
            at += Vec3::new(angle.cos(), angle.sin() * 0.8, angle.sin() * 0.6) * long;
            way.push(at);
        }
        let mut ways = vec![way];
        for plane in 0..planes {
            let across = |at: &Vec3| {
                let mut at = *at;
                at[plane] = -at[plane];
                at
            };
            let more: Vec<Vec<Vec3>> =
                ways.iter().map(|way| way.iter().map(across).collect()).collect();
            ways.extend(more);
        }
        Course { ways, reach }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    /// The runs that are passed over, out of reach and under the flat middle,
    /// come to what their steps do.
    #[test]
    fn what_is_passed_over_is_what_the_steps_come_to(
        course in courses(),
        off in prop::array::uniform3(-1.3_f32..1.3),
        along in 0.0_f32..=1.0,
        free in prop_oneof![Just(1.0_f32), 0.0_f32..=1.0],
    ) {
        let way = &course.ways[0];
        let at = way[(along * course.steps() as f32) as usize]
            + Vec3::from_array(off) * course.reach.radius;
        let (at_once, slowly) = (course.back(at, free, course.steps()), one_by_one(&course, at, free));
        prop_assert!(at_once.distance(slowly) < 0.01, "{at_once} at once and {slowly} one by one");
        // What no step reaches is where it was, and the last that does is the
        // one it is traced from.
        match course.reached(at, 1) {
            None => prop_assert_eq!(at_once, at),
            Some(step) => prop_assert_eq!(course.back(at, free, step), at_once),
        }
    }

    /// Every place of a box comes from within the box it is said to come from,
    /// whatever share of the way each was left.
    #[test]
    fn a_box_comes_from_within_the_box_it_is_said_to(
        course in courses(),
        off in prop::array::uniform3(-1.3_f32..1.3),
        along in 0.0_f32..=1.0,
        side in prop::sample::select(&[3.0_f32, 7.0, 15.0, 31.0]),
        shares in (0.0_f32..=1.0, 0.0_f32..=1.0),
        places in prop::collection::vec((prop::array::uniform3(0.0_f32..=1.0), 0.0_f32..=1.0), 16),
        until in 0.0_f32..1.0,
    ) {
        let steps = course.steps();
        let until = 1 + (until * steps as f32) as usize;
        let lo = course.ways[0][(along * steps as f32) as usize]
            + Vec3::from_array(off) * course.reach.radius - side * 0.5;
        let free = (shares.0.min(shares.1), shares.0.max(shares.1));
        let within = course.back_from((lo, lo + side), free, until);
        for (place, share) in places {
            let at = lo + Vec3::from_array(place) * side;
            let share = free.0 + (free.1 - free.0) * share;
            let Some(from) = course.reached(at, until) else { continue };
            let from = course.back(at, share, from);
            let Some((least, most)) = within else {
                return Err(TestCaseError::fail(format!("{at} is said not to be reached")));
            };
            prop_assert!(
                from.cmpge(least).all() && from.cmple(most).all(),
                "{at} comes from {from}, out of {least} to {most}"
            );
        }
    }
}
