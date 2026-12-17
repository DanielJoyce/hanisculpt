// SPDX-License-Identifier: AGPL-3.0-only

//! The S and U drags and the `[` and `]` keys, by the keys and the pointer
//! a person uses (issue 442): what U moves in Paint and what the paint laid
//! after it is, and that under Cut and with a sketched mask up nothing
//! moves. The table over every tool is `takes_tests.rs`'s
//! `the_drags_and_keys_do_what_the_description_says`.

use super::super::Hani;
use super::super::test_support::{
    SIZE, app, centre_of_viewport, drag_holding, key_down, most_covered, painted, update,
};
use crate::message::{Message, PointerButton, PointerEvent, Rail, SketchMessage, Workspace};
use iced::Vector;

/// What any of the four could move: the brush's size and strength, the
/// paint's opacity, every strength kept for another tool, and the length
/// of the undo history.
fn numbers(app: &Hani) -> String {
    let entries = app.history.stats().undo_entries;
    let brush = (app.brush.radius, app.brush.strength);
    format!("{brush:?} {} {:?} {entries}", app.painting.opacity, app.strengths)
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
