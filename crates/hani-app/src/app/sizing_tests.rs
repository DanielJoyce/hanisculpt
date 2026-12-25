// SPDX-License-Identifier: AGPL-3.0-only

//! The S and U drags and the `[` and `]` keys, by the keys and the pointer
//! a person uses (issue 442): what U moves in Paint and what the paint laid
//! after it is, and that under Cut and with a sketched mask up nothing
//! moves. The table over every tool is `takes_tests.rs`'s
//! `the_drags_and_keys_do_what_the_description_says`.

use super::super::adding::Insert;
use super::super::test_support::{
    SIZE, app, centre_of_viewport, drag_holding, key_down, key_up, land_what_was_begun,
    most_covered, painted, same_field, update,
};
use super::super::{DragKind, Hani, Tool};
use crate::message::{
    AddMessage, Message, PointerButton, PointerEvent, Rail, SketchMessage, Workspace,
};
use iced::Vector;

/// What any of the four could move: the brush's size and strength, the
/// paint's opacity, every number kept for another tool, and the length
/// of the undo history.
fn numbers(app: &Hani) -> String {
    let entries = app.history.stats().undo_entries;
    let brush = (app.brush.radius, app.brush.strength);
    format!("{brush:?} {} {:?} {entries}", app.painting.opacity, app.every_own())
}

/// S and U dragged, then `[` and `]` pressed.
fn every_gesture(app: &mut Hani) {
    drag_holding(app, "s");
    drag_holding(app, "u");
    key_down(app, "[");
    key_down(app, "]");
}

fn pointer(app: &mut Hani, event: PointerEvent) {
    update(app, Message::Pointer(event));
}

/// A stroke across the middle of the ball, there and back: one coat.
fn stroke(app: &mut Hani) {
    let middle = centre_of_viewport();
    let left = PointerButton::Left;
    pointer(app, PointerEvent::Pressed { button: left, position: middle, size: SIZE });
    for step in [20.0, 40.0, 20.0, 0.0] {
        let position = Vector::new(middle.x + step, middle.y);
        pointer(app, PointerEvent::Moved { position, size: SIZE });
    }
    pointer(app, PointerEvent::Released { button: left });
}

/// An application with no welcome over it.
fn started() -> Hani {
    let mut app = app();
    app.welcome = false;
    app
}

/// U in Paint moves the opacity, which is the weight Paint's bar shows, and
/// not the sculpt strength, which it does not; and the paint laid after it
/// is at that opacity. Before issue 442 U moved the strength here, which no
/// paint reads.
#[test]
fn u_in_paint_moves_the_opacity_and_the_paint_laid_after_is_at_it() {
    let mut app = started();
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    let (strength, before) = (app.brush.strength, app.painting.opacity);
    let entries = app.history.stats().undo_entries;

    drag_holding(&mut app, "u");
    let opacity = app.painting.opacity;
    assert!(opacity < before - 0.1, "U took the opacity from {before} to {opacity}");
    assert_eq!(
        app.brush.strength, strength,
        "U moved the strength, which Paint's bar does not show"
    );
    assert_eq!(app.history.stats().undo_entries, entries, "U, a setting, was recorded for undo");

    stroke(&mut app);
    let laid = most_covered(&painted(&app));
    let wanted = (opacity * 255.0).round() as u8;
    assert!(laid.abs_diff(wanted) <= 1, "laid at {laid} of 255 after U set {opacity}: {wanted}");
}

/// Under Cut the bar shows no size and no weight, so S, U, `[` and `]` move
/// nothing: before issue 442 S and the brackets sized a brush the cut does
/// not use, and U moved its strength.
#[test]
fn under_cut_s_u_and_the_brackets_change_nothing() {
    let mut app = started();
    update(&mut app, Message::RailChosen(Rail::Cut));
    let before = numbers(&app);
    every_gesture(&mut app);
    assert_eq!(numbers(&app), before, "a gesture under Cut moved a number");
}

/// With a sketched mask up the bar greys the size and the weight, which the
/// sketch does not read, so S, U, `[` and `]` move nothing (issue 351).
#[test]
fn with_a_sketched_mask_up_s_u_and_the_brackets_change_nothing() {
    let mut app = started();
    update(&mut app, Message::RailChosen(Rail::Mask));
    let line = Some(crate::sketch::Shape::Line);
    update(&mut app, Message::Sketch(SketchMessage::MaskShape(line)));
    let before = numbers(&app);
    every_gesture(&mut app);
    assert_eq!(numbers(&app), before, "a gesture over a sketched mask moved a number");
}

/// A press, a move from `from` to `to` in twelve steps, and a release, as
/// a person makes them.
fn press_drag_release(app: &mut Hani, from: Vector, to: Vector) {
    let left = PointerButton::Left;
    pointer(app, PointerEvent::Pressed { button: left, position: from, size: SIZE });
    for step in 1..=12 {
        let along = step as f32 / 12.0;
        let position =
            Vector::new(from.x + (to.x - from.x) * along, from.y + (to.y - from.y) * along);
        pointer(app, PointerEvent::Moved { position, size: SIZE });
    }
    pointer(app, PointerEvent::Released { button: left });
}

/// The cable hung on Transform's Place: a body of its own, not a change
/// to the one in hand.
fn cable(app: &Hani) -> &hani_core::Volume {
    let node = app.doc.nodes().iter().find(|node| node.name == "Cable");
    node.and_then(|node| node.volume()).expect("the fixture hung no cable")
}

/// The pointer seen at `at`.
fn moved(app: &mut Hani, at: Vector) {
    pointer(app, PointerEvent::Moved { position: at, size: SIZE });
}

/// A hung cable on Transform's Place is as thick as the radius, which the
/// Space card shows there though the bar does not: S and `]` size it, and
/// the cable laid after is the one the card's own number would have laid
/// at that size. In the first round of issue 442 both were refused there,
/// as Place's bar shows no size.
#[test]
fn s_and_the_brackets_size_a_cable_on_place_and_the_cable_laid_after_is_that_thick() {
    let placing = || {
        let mut app = started();
        update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
        update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Hung))));
        update(&mut app, Message::Add(AddMessage::SagChanged(0.6)));
        app
    };
    // Low on the ball either side of its middle, so that the cable hangs
    // out under it (`adding.rs`'s `a_cable_is_hung_between_two_points`).
    let hang = |app: &mut Hani| {
        press_drag_release(app, Vector::new(250.0, 420.0), Vector::new(550.0, 420.0));
    };

    let mut sized = placing();
    assert_eq!(sized.rail_lit(), Rail::Place, "the fixture has no cable on Place");
    let before = sized.brush.radius;
    drag_holding(&mut sized, "s");
    let dragged = sized.brush.radius;
    assert!(dragged < before * 0.7, "S took the cable's radius from {before} to {dragged}");
    key_down(&mut sized, "]");
    let radius = sized.brush.radius;
    assert!(radius > dragged * 1.05, "`]` took the cable's radius from {dragged} to {radius}");

    let mut typed = placing();
    update(&mut typed, Message::BrushRadiusChanged(radius));
    let mut wide = placing();
    update(&mut wide, Message::BrushRadiusChanged(before));
    for app in [&mut sized, &mut typed, &mut wide] {
        hang(app);
    }
    let (sized, typed, wide) = (cable(&sized), cable(&typed), cable(&wide));
    assert!(!hani_core::testing::same_field(typed, wide), "the fixture's two sizes hang one cable");
    assert!(
        hani_core::testing::same_field(sized, typed),
        "the cable hung after S and `]` is not {radius} mm thick"
    );
}

/// S held where it is heeded, and then the cut taken up by its key: the
/// drag is refused part way, and a press and drag cuts as it does with no
/// key held, and as it does with `c` pressed before S. In the first round
/// of issue 442 the press was the refused drag's, which moved nothing, and
/// the cut was lost.
#[test]
fn a_cut_taken_up_under_a_held_s_cuts() {
    let middle = centre_of_viewport();
    let cut = |app: &mut Hani| {
        let (from, to) = (Vector::new(SIZE.x * 0.1, middle.y), Vector::new(SIZE.x * 0.9, middle.y));
        press_drag_release(app, from, to);
        land_what_was_begun(app);
    };

    let mut held = started();
    moved(&mut held, middle);
    key_down(&mut held, "s");
    moved(&mut held, Vector::new(middle.x - 12.0, middle.y));
    key_down(&mut held, "c");
    assert_eq!(held.tool, Tool::Cut, "`c` did not take up the cut");
    // After `c`: the move's radius is paid by the next thing a person
    // does (`Hani::pay_what_others_owe`), and `c` is that.
    let radius = held.brush.radius;
    cut(&mut held);
    key_up(&mut held, "s");
    assert_eq!(held.brush.radius, radius, "the cut's drag moved the radius");

    let mut plain = started();
    key_down(&mut plain, "c");
    cut(&mut plain);
    assert!(!same_field(&plain, &started()), "the fixture's line cuts nothing");
    assert!(
        same_field(&held, &plain),
        "with S held the press and drag did not cut: {}",
        held.status
    );
}

/// S held where it is heeded, and then Print chosen, which puts Look in
/// hand: the drag is refused part way, and a left drag turns the view as it
/// does with no key held. The press is Look's either way. This is for the
/// moves after it: a move path that still returned whenever S was held
/// took them all, and the view never turned.
#[test]
fn a_look_taken_up_under_a_held_s_turns_the_view() {
    let middle = centre_of_viewport();
    let mut held = started();
    moved(&mut held, middle);
    key_down(&mut held, "s");
    moved(&mut held, Vector::new(middle.x - 12.0, middle.y));
    update(&mut held, Message::WorkspaceChosen(Workspace::Print));
    assert_eq!(held.tool, Tool::Look, "Print did not put Look in hand");
    assert!(held.sizing.is_some(), "S is no longer held, so nothing here is tried");
    assert!(!held.sizing_heeded(), "Look heeded S");

    let to = Vector::new(middle.x + 120.0, middle.y);
    let yaw = held.camera.yaw;
    press_drag_release(&mut held, middle, to);
    key_up(&mut held, "s");
    let turned = (held.camera.yaw - yaw).abs();

    let mut plain = started();
    update(&mut plain, Message::WorkspaceChosen(Workspace::Print));
    moved(&mut plain, middle);
    let yaw = plain.camera.yaw;
    press_drag_release(&mut plain, middle, to);
    let plainly = (plain.camera.yaw - yaw).abs();
    assert!(plainly > 0.0, "the fixture's drag turns nothing under Look");
    assert!(
        turned > plainly * 0.5,
        "the drag turned the view by {turned} with S held, and by {plainly} with no key"
    );
}

/// Where S is heeded, a press with it held is still the S drag's: it lays
/// no stroke, and the drag moves the radius.
#[test]
fn a_press_under_a_heeded_s_is_the_drag_s() {
    let middle = centre_of_viewport();
    let left = PointerButton::Left;
    let mut app = started();
    moved(&mut app, middle);
    key_down(&mut app, "s");
    pointer(&mut app, PointerEvent::Pressed { button: left, position: middle, size: SIZE });
    assert_eq!(app.drag.map(|drag| drag.kind), Some(DragKind::Sizing), "S lost the press");
    let radius = app.brush.radius;
    moved(&mut app, Vector::new(middle.x + 60.0, middle.y));
    pointer(&mut app, PointerEvent::Released { button: left });
    key_up(&mut app, "s");
    let now = app.brush.radius;
    assert!(now > radius * 1.2, "the drag took the radius from {radius} to {now}");
    assert!(same_field(&app, &started()), "the press under S laid a stroke");
}
