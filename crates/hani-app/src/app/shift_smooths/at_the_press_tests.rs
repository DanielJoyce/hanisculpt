// SPDX-License-Identifier: AGPL-3.0-only

//! Whether a stroke smooths is decided at its press and held to its
//! release, for every tool (issue 576). The maintainer, 2026-12-21: "In
//! general shift should be disabled while in a stroke." Driven by the
//! application's messages and pointer events.

use super::super::row_tests::{CENTRE, digest, drag, line};
use super::super::test_support::{mask_bytes, painted, update};
use super::tests::{across, keys, lay_then, opened};
use super::*;
use crate::app::adding::Insert;
use crate::message::{AddMessage, Message, PointerButton, PointerEvent, Workspace};
use crate::pen::{PenAction, PenButton};
use hani_core::BrushKind;
use hani_core::solid::Form;

/// What a case strokes with.
#[derive(Debug, Clone, Copy)]
enum With {
    Brush(BrushKind),
    Mask,
    Insert(Insert),
    /// The paint brush, in Paint, where Shift smooths the shape.
    Paint,
}

const EVERY: [With; 7] = [
    With::Brush(BrushKind::Draw),
    With::Brush(BrushKind::Clay),
    With::Brush(BrushKind::Smooth),
    With::Brush(BrushKind::Move),
    With::Mask,
    With::Insert(Insert::Shape(Form::Ball)),
    With::Paint,
];

/// What smooths: Shift, or the pen's upper button set to smooth.
#[derive(Debug, Clone, Copy)]
enum By {
    Shift,
    Pen,
}

fn hold(app: &mut Hani, by: By, down: bool) {
    match by {
        By::Shift => keys(app, down),
        By::Pen => update(app, Message::PenButton(PenButton::Upper, down)),
    }
}

/// An application with `with` in hand. For the mask, a stroke of it
/// already laid across the ball, so that a blur has something to blur.
fn holding(with: With) -> Hani {
    let mut app = opened();
    update(&mut app, Message::PenButtonSet(PenButton::Upper, PenAction::Smooth));
    match with {
        With::Brush(kind) => update(&mut app, Message::BrushKindChanged(kind)),
        With::Mask => {
            update(&mut app, Message::ToolChanged(Tool::Mask));
            drag(&mut app, &across(), 1);
        }
        With::Insert(insert) => {
            update(&mut app, Message::Add(AddMessage::Chosen(Some(insert))));
            assert_eq!(app.inserts.what, Some(insert), "{with:?}: {}", app.status);
        }
        With::Paint => {
            update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
            assert_eq!(app.brush.kind, BrushKind::Paint, "{with:?}");
        }
    }
    app
}

/// The stroke of every case: down across the ball, crossing [`across`].
fn down() -> Vec<[f32; 2]> {
    line([CENTRE[0] + 20.0, CENTRE[1] - 30.0], [CENTRE[0] + 30.0, CENTRE[1] + 30.0], 8)
}

/// Everything a stroke leaves, once a part set down is finished.
#[derive(Debug, PartialEq)]
struct Left {
    field: u64,
    mask: Vec<u8>,
    paint: Vec<hani_core::paint::field::Rgba>,
    undo_entries: usize,
}

fn left(app: &mut Hani) -> Left {
    app.finish_placed();
    Left {
        field: digest(app),
        mask: mask_bytes(app),
        paint: painted(app),
        undo_entries: app.history_stats.undo_entries,
    }
}

/// The stroke laid with `by` held from before its press to after its
/// release, or not at all.
fn laid_throughout(with: With, by: By, held: bool) -> Left {
    let mut app = holding(with);
    let before = app.history_stats.undo_entries;
    if held {
        hold(&mut app, by, true);
    }
    drag(&mut app, &down(), 1);
    if held {
        hold(&mut app, by, false);
    }
    let left = left(&mut app);
    if !matches!(with, With::Insert(_)) {
        assert_eq!(left.undo_entries, before + 1, "{with:?}, {by:?}, held {held}: not one entry");
    }
    left
}

/// The stroke laid with `by` changed half way, from `pressed` at the press
/// to its opposite: equal to the bit to the stroke laid with it at
/// `pressed` throughout, and one undo entry as that is. Mid-stroke, the
/// ring's brush, the bar and the mask's operation are the stroke's. What
/// differs, said; nothing if nothing does.
fn changed_half_way(with: With, by: By, pressed: bool) -> Vec<String> {
    let throughout = laid_throughout(with, by, pressed);
    let mut app = holding(with);
    if pressed {
        hold(&mut app, by, true);
    }
    let points = down();
    let (first, rest) = points.split_at(4);
    let shown = |app: &Hani| (app.effective_brush(), app.live_tool_label(), app.mask_op());
    let (mut at_the_press, mut mid_stroke) = (None, None);
    lay_then(&mut app, first, rest, |app| {
        at_the_press = Some(shown(app));
        hold(app, by, !pressed);
        mid_stroke = Some(shown(app));
    });
    let after = Some(shown(&app));
    if !pressed {
        hold(&mut app, by, false);
    }
    let what = format!("{with:?}, {by:?}, pressed {pressed}");
    let mut wrong = Vec::new();
    if left(&mut app) != throughout {
        wrong.push(format!("{what}: the stroke changed half way"));
    }
    if mid_stroke != at_the_press {
        wrong.push(format!("{what}: what is shown left the stroke"));
    }
    if !matches!(with, With::Brush(BrushKind::Smooth)) && after == at_the_press {
        wrong.push(format!("{what}: after the release, not the key's"));
    }
    wrong
}

/// Every kind of stroke, changed half way by `by` from each of `pressed`.
fn every_stroke_changed_half_way(by: By, pressed: &[bool]) {
    let wrong: Vec<String> = EVERY
        .into_iter()
        .flat_map(|with| pressed.iter().flat_map(move |&at| changed_half_way(with, by, at)))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn shift_pressed_half_way_through_a_stroke_changes_nothing() {
    every_stroke_changed_half_way(By::Shift, &[false]);
}

#[test]
fn shift_let_go_half_way_through_a_stroke_changes_nothing() {
    every_stroke_changed_half_way(By::Shift, &[true]);
}

#[test]
fn the_pens_smooth_button_half_way_through_a_stroke_changes_nothing() {
    every_stroke_changed_half_way(By::Pen, &[false, true]);
}

/// A stroke begun under Shift and taken by a second button leaves no
/// choice behind: with Shift let go, the next press is Draw's.
#[test]
fn a_stroke_given_up_leaves_no_choice_behind() {
    let mut app = holding(With::Brush(BrushKind::Draw));
    keys(&mut app, true);
    let points = down();
    let (first, rest) = points.split_at(4);
    lay_then(&mut app, first, &[], |_| {});
    let at = iced::Vector::new(rest[0][0], rest[0][1]);
    let size = super::super::test_support::SIZE;
    for event in [
        PointerEvent::Pressed { button: PointerButton::Right, position: at, size },
        PointerEvent::Released { button: PointerButton::Right },
        PointerEvent::Released { button: PointerButton::Left },
    ] {
        update(&mut app, Message::Pointer(event));
    }
    keys(&mut app, false);
    assert_eq!(app.effective_brush().kind, BrushKind::Draw);
    assert_eq!(app.live_tool_label(), "DRAW");
}
