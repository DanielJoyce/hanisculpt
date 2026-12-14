// SPDX-License-Identifier: AGPL-3.0-only

//! The sketch's state machine and its geometry on the glass. Time is set
//! by each test, from one instant taken at its start and never read again.

use super::*;
use proptest::prelude::*;

const SLOP: f32 = 4.0;

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

/// A click: press and release at one place, `at` milliseconds after `t0`.
fn click(
    sketcher: &mut Sketcher,
    at: Vec2,
    t0: Instant,
    ms: u64,
    shape: Shape,
    edit: bool,
) -> Event {
    let now = t0 + Duration::from_millis(ms);
    let pressed = sketcher.press(at, now, shape, edit, SLOP);
    if matches!(pressed, Event::Apply(_)) {
        return pressed;
    }
    let released = sketcher.release(at, now, false, edit, true, SLOP);
    if matches!(released, Event::Nothing) { pressed } else { released }
}

fn applied(event: Event) -> Sketch {
    match event {
        Event::Apply(sketch) => sketch,
        other => panic!("expected a sketch to apply, got {other:?}"),
    }
}

#[test]
fn a_line_is_its_two_ends_however_the_hand_moved() {
    let t0 = Instant::now();
    let mut sketcher = Sketcher::default();
    sketcher.press(v(100.0, 300.0), t0, Shape::Line, false, SLOP);
    // A wide bow on the way: a Line takes no notice of it.
    for step in 1..20 {
        let x = 100.0 + step as f32 * 20.0;
        sketcher
            .moved(v(x, 300.0 - 80.0 * (step as f32 / 20.0 * std::f32::consts::PI).sin()), false);
    }
    let sketch = applied(sketcher.release(v(500.0, 300.0), t0, false, false, true, SLOP));
    assert_eq!(sketch.knots, vec![Knot::corner(v(100.0, 300.0)), Knot::corner(v(500.0, 300.0))]);
    assert!(!sketch.closed);
    assert!(!sketcher.is_up());
}

#[test]
fn a_click_is_not_a_sketch() {
    let t0 = Instant::now();
    for shape in Shape::ALL {
        let mut sketcher = Sketcher::default();
        sketcher.press(v(10.0, 10.0), t0, shape, false, SLOP);
        sketcher.moved(v(12.0, 11.0), false);
        let event = sketcher.release(v(12.0, 11.0), t0, false, false, true, SLOP);
        if matches!(shape, Shape::Line | Shape::Freehand) {
            assert_eq!(event, Event::Refused, "{shape:?}");
            assert!(!sketcher.is_up());
        } else {
            // One point placed; Enter finds too few.
            assert_eq!(sketcher.enter(false, SLOP), Event::Refused, "{shape:?}");
        }
    }
}

#[test]
fn shift_holds_a_line_to_fifteen_degree_steps() {
    let t0 = Instant::now();
    let mut sketcher = Sketcher::default();
    sketcher.press(v(0.0, 0.0), t0, Shape::Line, false, SLOP);
    let sketch = applied(sketcher.release(v(100.0, 31.0), t0, true, false, true, SLOP));
    let end = sketch.knots[1].at;
    let degrees = end.to_angle().to_degrees();
    assert!((degrees - 15.0).abs() < 1e-3, "{degrees}");
    assert!((end.length() - v(100.0, 31.0).length()).abs() < 1e-3);
}

#[test]
fn a_polyline_is_a_click_a_point_and_a_double_click_ends_it_open() {
    let t0 = Instant::now();
    let mut sketcher = Sketcher::default();
    let points = [v(100.0, 100.0), v(200.0, 120.0), v(300.0, 100.0)];
    for (index, point) in points.iter().enumerate() {
        assert_eq!(
            click(&mut sketcher, *point, t0, 1000 * index as u64, Shape::Polyline, false),
            Event::Changed
        );
    }
    let sketch = applied(click(&mut sketcher, points[2], t0, 2300, Shape::Polyline, false));
    assert_eq!(sketch.knots.iter().map(|knot| knot.at).collect::<Vec<_>>(), points.to_vec());
    assert!(sketch.knots.iter().all(|knot| !knot.smooth));
    assert!(!sketch.closed);
    // The double click's release found nothing up, and did nothing.
    assert!(!sketcher.is_up());
}

#[test]
fn two_clicks_further_apart_in_time_than_a_double_click_are_two_points() {
    let t0 = Instant::now();
    let mut sketcher = Sketcher::default();
    click(&mut sketcher, v(100.0, 100.0), t0, 0, Shape::Curve, false);
    click(&mut sketcher, v(200.0, 100.0), t0, 1000, Shape::Curve, false);
    // 401 ms after, at the same place: not a double click, and not a
    // second point either, for it is on the last.
    assert_eq!(
        click(&mut sketcher, v(200.0, 100.0), t0, 1401, Shape::Curve, false),
        Event::Changed
    );
    // 400 ms after that release: a double click.
    let sketch = applied(click(&mut sketcher, v(202.0, 101.0), t0, 1801, Shape::Curve, false));
    assert_eq!(sketch.knots.len(), 2);
    assert!(sketch.knots.iter().all(|knot| knot.smooth));
}

#[test]
fn a_click_on_the_first_point_closes_it_and_enter_ends_it_open() {
    let t0 = Instant::now();
    let square = [v(100.0, 100.0), v(200.0, 100.0), v(200.0, 200.0), v(100.0, 200.0)];
    let mut sketcher = Sketcher::default();
    for (index, point) in square.iter().enumerate() {
        click(&mut sketcher, *point, t0, 1000 * index as u64, Shape::Polyline, false);
    }
    let closed = applied(click(&mut sketcher, v(105.0, 103.0), t0, 9000, Shape::Polyline, false));
    assert!(closed.closed);
    assert_eq!(closed.knots.len(), 4);

    let mut sketcher = Sketcher::default();
    for (index, point) in square.iter().enumerate() {
        click(&mut sketcher, *point, t0, 1000 * index as u64, Shape::Polyline, false);
    }
    let open = applied(sketcher.enter(false, SLOP));
    assert!(!open.closed);
    assert_eq!(open.knots.len(), 4);
}

#[test]
fn a_tool_that_takes_no_closed_sketch_never_closes_one() {
    let t0 = Instant::now();
    let mut sketcher = Sketcher::default();
    sketcher.press(v(100.0, 100.0), t0, Shape::Freehand, false, SLOP);
    for step in 1..100 {
        sketcher.moved(v(100.0 + step as f32, 100.0 + (step as f32).min(50.0)), false);
    }
    let event = sketcher.release(v(100.0, 101.0), t0, false, false, false, SLOP);
    assert!(!applied(event).closed);

    let mut sketcher = Sketcher::default();
    let square = [v(100.0, 100.0), v(200.0, 100.0), v(200.0, 200.0), v(100.0, 200.0)];
    for (index, point) in square.iter().enumerate() {
        let now = t0 + Duration::from_millis(1000 * index as u64);
        sketcher.press(*point, now, Shape::Polyline, false, SLOP);
        sketcher.release(*point, now, false, false, false, SLOP);
    }
    let now = t0 + Duration::from_secs(9);
    sketcher.press(v(100.0, 100.0), now, Shape::Polyline, false, SLOP);
    // On the first point, with no closing: a fifth point, on the first.
    assert_eq!(sketcher.release(v(100.0, 100.0), now, false, false, false, SLOP), Event::Changed);
    assert!(!applied(sketcher.enter(false, SLOP)).closed);
}

#[test]
fn backspace_takes_back_the_last_point_and_the_last_of_all_drops_it() {
    let t0 = Instant::now();
    let mut sketcher = Sketcher::default();
    click(&mut sketcher, v(100.0, 100.0), t0, 0, Shape::Polyline, false);
    click(&mut sketcher, v(200.0, 100.0), t0, 1000, Shape::Polyline, false);
    assert_eq!(sketcher.backspace(), Event::Changed);
    assert_eq!(sketcher.backspace(), Event::Dropped);
    assert!(!sketcher.is_up());
    assert_eq!(sketcher.backspace(), Event::Nothing);
}

#[test]
fn escape_drops_what_is_drawn_and_then_puts_the_tool_down() {
    let t0 = Instant::now();
    let mut sketcher = Sketcher::default();
    click(&mut sketcher, v(100.0, 100.0), t0, 0, Shape::Polyline, false);
    assert_eq!(sketcher.escape(), Event::Dropped);
    assert_eq!(sketcher.escape(), Event::PutDown);
}

#[test]
fn a_release_with_no_press_and_a_second_press_do_nothing() {
    let t0 = Instant::now();
    let mut sketcher = Sketcher::default();
    assert_eq!(sketcher.release(v(1.0, 1.0), t0, false, false, true, SLOP), Event::Nothing);
    assert!(!sketcher.is_up());
    sketcher.press(v(0.0, 0.0), t0, Shape::Line, false, SLOP);
    sketcher.moved(v(50.0, 0.0), false);
    // A second finger, or another button, mid-line.
    assert_eq!(sketcher.press(v(300.0, 300.0), t0, Shape::Line, false, SLOP), Event::Nothing);
    let sketch = applied(sketcher.release(v(80.0, 0.0), t0, false, false, true, SLOP));
    assert_eq!(sketch.knots[0].at, v(0.0, 0.0));
}

#[test]
fn a_release_whose_press_was_elsewhere_places_no_point() {
    let t0 = Instant::now();
    let mut sketcher = Sketcher::default();
    click(&mut sketcher, v(100.0, 100.0), t0, 0, Shape::Polyline, false);
    click(&mut sketcher, v(200.0, 100.0), t0, 1000, Shape::Polyline, false);
    // A press on the bar is not seen; its release is.
    assert_eq!(sketcher.release(v(300.0, 0.0), t0, false, false, true, SLOP), Event::Nothing);
    assert_eq!(applied(sketcher.enter(false, SLOP)).knots.len(), 2);
}

#[test]
fn a_freehand_line_released_near_its_start_is_closed() {
    let t0 = Instant::now();
    let mut sketcher = Sketcher::default();
    let centre = v(300.0, 300.0);
    let at = |turn: f32| centre + Vec2::from_angle(turn * std::f32::consts::TAU) * 100.0;
    sketcher.press(at(0.0), t0, Shape::Freehand, false, SLOP);
    for step in 1..96 {
        sketcher.moved(at(step as f32 / 100.0), false);
    }
    // 2 * 100 * sin(0.04 pi) = 25 px from its start, inside the 28.
    let sketch = applied(sketcher.release(at(0.96), t0, false, false, true, SLOP));
    assert!(sketch.closed);
    assert!(sketch.knots.iter().all(|knot| knot.smooth));
    // Fitted to 3 px, a circle of 100 px is far fewer points than drawn.
    assert!(sketch.knots.len() < 40, "{}", sketch.knots.len());

    // Never further than the reach from its start: a scribble, open.
    let mut sketcher = Sketcher::default();
    sketcher.press(v(0.0, 0.0), t0, Shape::Freehand, false, SLOP);
    for step in 1..10 {
        sketcher.moved(v(step as f32 * 2.0, (step % 2) as f32 * 10.0), false);
    }
    assert!(!applied(sketcher.release(v(10.0, 0.0), t0, false, false, true, SLOP)).closed);
}

/// A finished Polyline up in Edit.
fn up_in_edit(t0: Instant) -> Sketcher {
    let mut sketcher = Sketcher::default();
    for (index, point) in [v(100.0, 100.0), v(200.0, 100.0), v(300.0, 100.0)].iter().enumerate() {
        click(&mut sketcher, *point, t0, 1000 * index as u64, Shape::Polyline, true);
    }
    assert_eq!(sketcher.enter(true, SLOP), Event::Changed);
    assert!(sketcher.editing());
    sketcher
}

fn knots(sketcher: &Sketcher) -> Vec<Knot> {
    sketcher.picture().expect("a sketch up").sketch.knots
}

#[test]
fn in_edit_a_knot_is_dragged_and_dropped_on_its_neighbour_is_taken_out() {
    let t0 = Instant::now();
    let mut sketcher = up_in_edit(t0);
    let later = t0 + Duration::from_secs(10);
    sketcher.press(v(203.0, 98.0), later, Shape::Polyline, true, SLOP);
    sketcher.moved(v(200.0, 160.0), false);
    sketcher.release(v(200.0, 160.0), later, false, true, true, SLOP);
    assert_eq!(knots(&sketcher)[1].at, v(200.0, 160.0));

    let later = later + Duration::from_secs(10);
    sketcher.press(v(200.0, 160.0), later, Shape::Polyline, true, SLOP);
    sketcher.moved(v(295.0, 102.0), false);
    sketcher.release(v(295.0, 102.0), later, false, true, true, SLOP);
    assert_eq!(knots(&sketcher).len(), 2);
    // Two is the fewest an open sketch has: dropped on a neighbour again,
    // the knot stays.
    let later = later + Duration::from_secs(10);
    sketcher.press(v(300.0, 100.0), later, Shape::Polyline, true, SLOP);
    sketcher.moved(v(101.0, 100.0), false);
    sketcher.release(v(101.0, 100.0), later, false, true, true, SLOP);
    assert_eq!(knots(&sketcher).len(), 2);
}

#[test]
fn in_edit_a_double_click_on_a_knot_makes_it_smooth_and_a_click_on_the_line_adds_one() {
    let t0 = Instant::now();
    let mut sketcher = up_in_edit(t0);
    let later = t0 + Duration::from_secs(10);
    click(&mut sketcher, v(200.0, 100.0), later, 0, Shape::Polyline, true);
    click(&mut sketcher, v(201.0, 101.0), later, 300, Shape::Polyline, true);
    assert!(knots(&sketcher)[1].smooth);
    assert!(!knots(&sketcher)[0].smooth);

    click(&mut sketcher, v(150.0, 105.0), later, 5000, Shape::Polyline, true);
    let after = knots(&sketcher);
    assert_eq!(after.len(), 4);
    assert_eq!(after[1].at, v(150.0, 100.0));
    // Backspace with the pointer on it takes it out again.
    assert_eq!(sketcher.backspace(), Event::Changed);
    assert_eq!(knots(&sketcher).len(), 3);
    // Apply hands it over.
    assert_eq!(applied(sketcher.apply(SLOP)).knots.len(), 3);
    assert!(!sketcher.is_up());
}

#[test]
fn cleaning_takes_out_a_line_that_goes_out_and_straight_back() {
    let (a, b, c) = (v(0.0, 0.0), v(10.0, 0.0), v(20.0, 0.0));
    assert_eq!(cleaned(vec![a, b, c, b], false), vec![a, b]);
    assert_eq!(cleaned(vec![a, a, b, b, c], false), vec![a, b, c]);
    assert_eq!(cleaned(vec![a, b, v(10.0, 10.0), a], true), vec![a, b, v(10.0, 10.0)]);
    // A turn is not a spike.
    assert_eq!(cleaned(vec![a, b, v(10.0, 10.0)], false).len(), 3);
}

#[test]
fn a_line_carried_round_takes_the_side_it_is_told_to() {
    let line = [v(100.0, 300.0), v(500.0, 300.0)];
    let left = carried_round(&line, 4000.0, false).expect("a region");
    // Drawn left to right on the glass, whose y runs down: its left is up.
    assert!(outline::contains(&left, v(300.0, 290.0)));
    assert!(!outline::contains(&left, v(300.0, 310.0)));
    // Carried on past its ends, it takes the whole of its side.
    assert!(outline::contains(&left, v(-2000.0, 290.0)));
    assert!(outline::contains(&left, v(3000.0, 290.0)));
    let right = carried_round(&line, 4000.0, true).expect("a region");
    assert!(outline::contains(&right, v(300.0, 310.0)));
    assert!(!outline::contains(&right, v(300.0, 290.0)));
}

proptest! {
    /// Whatever goes in, what comes out has no point on the one before it
    /// and no spike's tip, so the core is never handed a crack of no width.
    #[test]
    fn cleaning_leaves_no_repeat_and_no_spike(
        raw in prop::collection::vec((0i32..6, 0i32..6), 0..24),
        closed in any::<bool>(),
    ) {
        let points: Vec<Vec2> = raw.iter().map(|(x, y)| v(*x as f32 * 10.0, *y as f32 * 10.0)).collect();
        let out = cleaned(points, closed);
        for pair in out.windows(2) {
            prop_assert!(pair[0].distance(pair[1]) > 1e-3);
        }
        for three in out.windows(3) {
            let (into, back) = (three[1] - three[0], three[2] - three[1]);
            prop_assert!(!(into.perp_dot(back).abs() < 1e-3 && into.dot(back) < 0.0), "{out:?}");
        }
        if closed && out.len() > 1 {
            prop_assert!(out[0].distance(out[out.len() - 1]) > 1e-3);
        }
    }

    /// A bowed line, either way and however bowed, closed round its left
    /// holds every point a little to its left along the whole of it and
    /// none a little to its right. This is what the cut's side rests on:
    /// one side, the same all along, never the hollow of the bow.
    #[test]
    fn a_bowed_line_carried_round_holds_its_left_all_along(
        bow in -120.0f32..120.0,
        chord in 60.0f32..500.0,
        turn in 0.0f32..std::f32::consts::TAU,
    ) {
        let along = Vec2::from_angle(turn);
        let across = v(along.y, -along.x);
        let start = v(400.0, 300.0) - along * chord / 2.0;
        let line: Vec<Vec2> = (0..=32)
            .map(|step| {
                let t = step as f32 / 32.0;
                start + along * chord * t + across * bow * 4.0 * t * (1.0 - t)
            })
            .collect();
        let region = carried_round(&line, 8000.0, false).expect("a region");
        for pair in line.windows(2).skip(2).take(28) {
            let middle = (pair[0] + pair[1]) * 0.5;
            let direction = (pair[1] - pair[0]).normalize();
            let left = v(direction.y, -direction.x);
            prop_assert!(outline::contains(&region, middle + left * 2.0), "left of {middle}");
            prop_assert!(!outline::contains(&region, middle - left * 2.0), "right of {middle}");
        }
    }

    /// Shift's steps are fifteen degrees and keep the length.
    #[test]
    fn a_stepped_line_is_on_a_step_and_as_long(x in -500.0f32..500.0, y in -500.0f32..500.0) {
        prop_assume!(v(x, y).length() > 1.0);
        let end = stepped(Vec2::ZERO, v(x, y));
        let steps = end.to_angle().to_degrees() / ANGLE_STEP_DEGREES;
        prop_assert!((steps - steps.round()).abs() < 1e-3);
        prop_assert!((end.length() - v(x, y).length()).abs() < 1e-2);
    }

    /// Any order of presses, moves, releases and keys: nothing panics, and
    /// whatever is applied has the knots it needs and is not a click.
    #[test]
    fn any_order_of_events_applies_only_whole_sketches(
        events in prop::collection::vec((0u8..7, 0i32..40, 0i32..40, 0u64..600), 1..60),
        shape in 0usize..4,
        edit in any::<bool>(),
        closes in any::<bool>(),
    ) {
        let t0 = Instant::now();
        let shape = Shape::ALL[shape];
        let mut sketcher = Sketcher::default();
        let mut now = t0;
        for (kind, x, y, wait) in events {
            now += Duration::from_millis(wait);
            let at = v(x as f32 * 10.0, y as f32 * 10.0);
            let event = match kind {
                0 => sketcher.press(at, now, shape, edit, SLOP),
                1 | 2 => sketcher.moved(at, kind == 2),
                3 => sketcher.release(at, now, false, edit, closes, SLOP),
                4 => sketcher.enter(edit, SLOP),
                5 => sketcher.backspace(),
                _ => sketcher.escape(),
            };
            if let Event::Apply(sketch) = event {
                prop_assert!(sketch.spans(SLOP));
                let fewest = if sketch.closed { 3 } else { 2 };
                prop_assert!(sketch.knots.len() >= fewest);
                prop_assert!(closes || !sketch.closed);
                prop_assert!(sketch.line().len() >= 2);
            }
            if let Some(picture) = sketcher.picture() {
                let _ = picture.sketch.line();
            }
        }
    }
}
