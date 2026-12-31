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
use crate::app::{
    AddMessage, BrushMessage, DocumentMessage, Rail, SketchMessage, Workspace, WorkspaceMessage,
};
use crate::message::{Message, PointerButton, PointerEvent};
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
    app.page = None;
    app
}

/// U in Paint moves the opacity, which is the weight Paint's bar shows, and
/// not the sculpt strength, which it does not; and the paint laid after it
/// is at that opacity. Before issue 442 U moved the strength here, which no
/// paint reads.
#[test]
fn u_in_paint_moves_the_opacity_and_the_paint_laid_after_is_at_it() {
    let mut app = started();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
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
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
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
    update(&mut typed, Message::Brush(BrushMessage::Radius(radius)));
    let mut wide = placing();
    update(&mut wide, Message::Brush(BrushMessage::Radius(before)));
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
    update(&mut held, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Print)));
    assert_eq!(held.tool, Tool::Look, "Print did not put Look in hand");
    assert!(held.sizing.is_some(), "S is no longer held, so nothing here is tried");
    assert!(!held.sizing_heeded(), "Look heeded S");

    let to = Vector::new(middle.x + 120.0, middle.y);
    let yaw = held.camera.yaw;
    press_drag_release(&mut held, middle, to);
    key_up(&mut held, "s");
    let turned = (held.camera.yaw - yaw).abs();

    let mut plain = started();
    update(&mut plain, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Print)));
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

// --- a key held across something else (issue 539) -------------------------

/// The pointer over the middle, with `key` held.
fn held(app: &mut Hani, key: &str) {
    moved(app, centre_of_viewport());
    key_down(app, key);
}

/// The pointer `left` pixels to the left of the middle, taken in by a frame.
fn drawn(app: &mut Hani, left: f32) {
    let middle = centre_of_viewport();
    moved(app, Vector::new(middle.x - left, middle.y));
    update(app, Message::Frame);
}

/// What a U drag of 12 pixels to the left takes off, and what an S drag
/// leaves.
const U_BY_TWELVE: f32 = 12.0 * 0.002;
const S_BY_TWELVE: f32 = 12.0 * 0.006;

fn near(now: f32, wanted: f32, what: &str) {
    assert!((now - wanted).abs() < 1.0e-4, "{what}: {now}, not {wanted}");
}

/// A brush taken up under a held U or S goes on from its own number by the
/// travel after it: the ticket's case, where Clay came up at 0.15 and 12
/// pixels took it to 0.02.
#[test]
fn a_brush_taken_up_under_a_held_key_goes_on_from_its_own_number() {
    for held_key in ["u", "s"] {
        let mut app = started();
        key_down(&mut app, "2");
        let clays = (app.brush.strength, app.brush.radius);
        key_down(&mut app, "1");
        held(&mut app, held_key);
        drawn(&mut app, 60.0);
        key_down(&mut app, "2");
        assert_eq!((app.brush.strength, app.brush.radius), clays, "not Clay's own");
        drawn(&mut app, 72.0);
        let (strength, radius) = clays;
        if held_key == "u" {
            near(app.brush.strength, strength - U_BY_TWELVE, "U, 12 px on");
        } else {
            near(app.brush.radius, radius * (-S_BY_TWELVE).exp(), "S, 12 px on");
        }
        // And back to where it was taken up, at what it was taken up at.
        drawn(&mut app, 60.0);
        near(app.brush.strength, strength, "drawn back");
        near(app.brush.radius, radius, "drawn back");
    }
}

/// A brush of the palette of the same kind as the one in hand sets the size
/// under a held S, and the drag goes on from that: the kind is no sign of it.
#[test]
fn a_palette_brush_of_the_same_kind_is_gone_on_from() {
    let mut app = started();
    let (at, kind, size) = app
        .studio
        .presets
        .palette()
        .iter()
        .enumerate()
        .find_map(|(at, (preset, _))| Some((at, preset.kind, preset.size_mm?)))
        .expect("a brush with a size on the palette");
    let chosen = || Message::Studio(crate::app::StudioMessage::PresetChosen(at));
    update(&mut app, chosen());
    let size = size.min(app.max_radius());
    held(&mut app, "s");
    drawn(&mut app, 60.0);
    assert_ne!(app.brush.radius, size, "S moved nothing");
    update(&mut app, chosen());
    assert_eq!((app.brush.kind, app.brush.radius), (kind, size), "not the brush's size");
    drawn(&mut app, 72.0);
    near(app.brush.radius, size * (-S_BY_TWELVE).exp(), "12 px on");
}

/// Two brushes at the same strength are two brushes: Draw dragged past the
/// end, Clay taken up at that same end, and the drag back is Clay's from
/// there, and does not wait for the pointer to come back to where Draw
/// reached the end.
#[test]
fn a_brush_taken_up_at_the_number_the_drag_left_is_its_own() {
    let mut app = started();
    let right = |app: &mut Hani, across: f32| drawn(app, -across);
    key_down(&mut app, "1");
    held(&mut app, "u");
    right(&mut app, 360.0);
    let most = app.brush.strength;
    right(&mut app, 380.0);
    assert_eq!(app.brush.strength, most, "the fixture did not reach the end");
    key_up(&mut app, "u");
    key_down(&mut app, "2");
    update(&mut app, Message::Brush(BrushMessage::Strength(most)));
    key_down(&mut app, "1");
    held(&mut app, "u");
    right(&mut app, 380.0);
    key_down(&mut app, "2");
    assert_eq!(app.brush.strength, most, "Clay is not where Draw was left");
    right(&mut app, 368.0);
    near(app.brush.strength, most - U_BY_TWELVE, "Clay, 12 px back");
}

/// A radius set by its slider or by `[` under a held S is gone on from, and
/// not written over from the old anchor.
#[test]
fn a_number_set_under_a_held_key_is_gone_on_from() {
    let mut app = started();
    held(&mut app, "s");
    drawn(&mut app, 60.0);
    update(&mut app, Message::Brush(BrushMessage::Radius(3.0)));
    drawn(&mut app, 72.0);
    near(app.brush.radius, 3.0 * (-S_BY_TWELVE).exp(), "after the slider");
    key_down(&mut app, "[");
    let stepped = app.brush.radius;
    drawn(&mut app, 84.0);
    near(app.brush.radius, stepped * (-S_BY_TWELVE).exp(), "after the bracket");
}

/// Dragged past the end of its range and back, the number leaves the end
/// where the pointer crossed it, as it always did: held at the end is not
/// set by something else.
#[test]
fn a_drag_past_the_end_and_back_returns_to_where_it_began() {
    let mut app = started();
    let strength = app.brush.strength;
    held(&mut app, "u");
    drawn(&mut app, 900.0);
    drawn(&mut app, 950.0);
    assert!(app.brush.strength < strength, "U moved nothing");
    drawn(&mut app, 0.0);
    near(app.brush.strength, strength, "drawn back");
}

/// A key held across File > New ends with the document it was held on.
#[test]
fn a_held_key_ends_with_its_document() {
    for key in ["s", "u"] {
        let mut app = started();
        held(&mut app, key);
        drawn(&mut app, 24.0);
        let documents = app.documents;
        update(&mut app, Message::Document(DocumentMessage::NewSculpt));
        assert_ne!(app.documents, documents, "no new document");
        assert!(app.sizing.is_none(), "{key} goes on in the new document");
        let before = (app.brush.radius, app.brush.strength);
        drawn(&mut app, 96.0);
        assert_eq!((app.brush.radius, app.brush.strength), before, "{key}");
        // Its release is nothing, and pressed again it is a drag again.
        key_up(&mut app, key);
        held(&mut app, key);
        drawn(&mut app, 24.0);
        assert_ne!((app.brush.radius, app.brush.strength), before, "{key} is dead");
    }
}

/// S and U held together: the first has the pointer, and letting go of
/// either leaves the other, which goes on by the travel after.
#[test]
fn letting_go_of_one_key_does_not_end_the_others_drag() {
    let numbers = |app: &Hani, first: &str| {
        let both = [app.brush.radius, app.brush.strength];
        if first == "s" { both } else { [both[1], both[0]] }
    };
    for (first, second) in [("s", "u"), ("u", "s")] {
        for lets_go in [first, second] {
            let mut app = started();
            let before = numbers(&app, first);
            held(&mut app, first);
            drawn(&mut app, 24.0);
            key_down(&mut app, second);
            drawn(&mut app, 48.0);
            let both = numbers(&app, first);
            assert_ne!(both[0], before[0], "{first} moved nothing");
            assert_eq!(both[1], before[1], "{second} took {first}'s pointer");

            key_up(&mut app, lets_go);
            assert!(app.sizing_heeded(), "letting go of {lets_go} ended both");
            drawn(&mut app, 60.0);
            let after = numbers(&app, first);
            let (goes_on, stays) = if lets_go == first { (1, 0) } else { (0, 1) };
            assert_eq!(after[stays], both[stays], "{first} {second}, {lets_go} let go");
            assert_ne!(after[goes_on], both[goes_on], "{first} {second}, {lets_go} let go");
            if lets_go == first {
                let by_twelve = match second {
                    "u" => both[1] - U_BY_TWELVE,
                    _ => both[1] * (-S_BY_TWELVE).exp(),
                };
                near(after[1], by_twelve, "by the travel before it as well");
            }

            key_up(&mut app, if lets_go == first { second } else { first });
            assert!(app.sizing.is_none(), "a gesture with no key held");
        }
    }
}
