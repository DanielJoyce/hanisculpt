// SPDX-License-Identifier: AGPL-3.0-only

//! Whether a stroke smooths is decided at its press and held to its
//! release, for every tool (issue 576). The maintainer, 2026-12-21: "In
//! general shift should be disabled while in a stroke." Driven by the
//! application's messages and pointer events.
//!
//! A line of the Stroke strip or the mask's strip drawn by a drag that
//! applies at its release is laid with what that drag began as (pull
//! request 594's review), so its cases are here beside the strokes. An
//! Apply that is a press of its own, Enter, reads the keys at that press,
//! with a knot of the line held or not.

use std::sync::Mutex;

use super::super::row_tests::{CENTRE, drag, line};
use super::super::test_support::{BodyBytes, body_bytes, update};
use super::tests::{across, keys, lay_then, opened};
use super::*;
use crate::app::adding::Insert;
use crate::app::{AddMessage, BrushMessage, SketchMessage, StudioMessage, WorkspaceMessage};
use crate::message::{Message, PointerButton, PointerEvent};
use crate::pen::{PenAction, PenButton};
use crate::sketch::Shape;
use hani_core::BrushKind;
use hani_core::solid::Form;

/// What a case strokes with.
#[derive(Debug, Clone, Copy, PartialEq)]
enum With {
    Brush(BrushKind),
    Mask,
    Insert(Insert),
    /// The stamp in Sculpt, one of them.
    Stamp,
    /// The paint brush, in Paint, over a stroke of paint already laid,
    /// which Shift blends (issue 575).
    Paint,
    /// Draw laid along a Line drawn on its Stroke strip, Edit off: the
    /// line's release is its Apply.
    SketchDraw,
    /// A laid cable set down along a Line of the Stroke strip, or smoothed
    /// over.
    SketchCable,
    /// The mask's Line, Edit off, over a stroke of the mask already laid.
    SketchMask,
}

/// All but the stamp, which has a test of its own at the one pace that
/// found a fault in it, for what each kind here costs.
const EVERY: [With; 10] = [
    With::Brush(BrushKind::Draw),
    With::Brush(BrushKind::Clay),
    With::Brush(BrushKind::Smooth),
    With::Brush(BrushKind::Move),
    With::Mask,
    With::Insert(Insert::Shape(Form::Ball)),
    With::Paint,
    With::SketchDraw,
    With::SketchCable,
    With::SketchMask,
];

/// How a drag is laid: so many moves between two frames, and the key
/// changed before the move numbered `split`, counted from the press.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pace {
    per_frame: usize,
    split: usize,
}

/// A move a frame, the key between two frames.
const A_MOVE_A_FRAME: Pace = Pace { per_frame: 1, split: 4 };
/// Three moves a frame, as a mouse sends them, the key between the first
/// and the second of one frame's.
const THREE_A_FRAME: Pace = Pace { per_frame: 3, split: 5 };

/// What is held: Shift, or the pen's upper button set to smooth; Ctrl, or
/// the pen's lower button set to invert, or its eraser.
#[derive(Debug, Clone, Copy, PartialEq)]
enum By {
    Shift,
    Pen,
    Ctrl,
    PenInverts,
    Eraser,
}

impl By {
    /// The key that does the same.
    fn key(self) -> Self {
        match self {
            Self::Shift | Self::Pen => Self::Shift,
            Self::Ctrl | Self::PenInverts | Self::Eraser => Self::Ctrl,
        }
    }
}

fn hold(app: &mut Hani, by: By, down: bool) {
    match by {
        By::Shift => keys(app, down),
        By::Pen => update(
            app,
            Message::PenButton(PenButtonMessage::Pressed(
                PenButton::Upper,
                crate::pen::PenPress::of(down),
            )),
        ),
        By::Ctrl => {
            let keys = PointerEvent::Modifiers { shift: false, control: down, alt: false };
            update(app, Message::Pointer(keys));
        }
        By::PenInverts => update(
            app,
            Message::PenButton(PenButtonMessage::Pressed(
                PenButton::Lower,
                crate::pen::PenPress::of(down),
            )),
        ),
        // The pen out of range, as it is lifted: an eraser no more.
        By::Eraser => app.tablet.simulate(crate::tablet::PenState {
            in_proximity: down,
            pressure: 1.0,
            eraser: down,
            tilt: glam::Vec2::ZERO,
        }),
    }
}

/// An application with `with` in hand. For the mask and the paint brush, a
/// stroke of it already laid across the ball, so that a blur and a blend
/// have something to work on.
fn holding(with: With) -> Hani {
    let mut app = opened();
    update(
        &mut app,
        Message::PenButton(PenButtonMessage::Set(PenButton::Upper, PenAction::Smooth)),
    );
    update(
        &mut app,
        Message::PenButton(PenButtonMessage::Set(PenButton::Lower, PenAction::Invert)),
    );
    match with {
        With::Brush(kind) => update(&mut app, Message::Brush(BrushMessage::Kind(kind))),
        With::Mask => {
            update(&mut app, Message::ToolChanged(Tool::Mask));
            drag(&mut app, &across(), 1);
        }
        With::Insert(insert) => {
            update(&mut app, Message::Add(AddMessage::Chosen(Some(insert))));
            assert_eq!(app.inserts.what, Some(insert), "{with:?}: {}", app.status);
        }
        With::Stamp => {
            update(&mut app, Message::Studio(StudioMessage::StampToggled(true)));
            update(&mut app, Message::Studio(StudioMessage::StampAlongChanged(0.0)));
            assert!(app.stamping(), "{with:?}");
        }
        With::Paint => {
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
            assert_eq!(app.brush.kind, BrushKind::Paint, "{with:?}");
            drag(&mut app, &across(), 1);
        }
        With::SketchDraw | With::SketchCable => {
            if with == With::SketchCable {
                update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Laid))));
            }
            update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Line))));
            assert!(app.stroke_sketches() && !app.sketch_settings().stroke_edit, "{with:?}");
        }
        With::SketchMask => {
            update(&mut app, Message::ToolChanged(Tool::Mask));
            drag(&mut app, &across(), 1);
            update(&mut app, Message::Sketch(SketchMessage::MaskShape(Some(Shape::Line))));
            assert!(!app.sketch_settings().mask_edit, "{with:?}");
        }
    }
    app
}

/// The stroke of every case: down across the ball, crossing [`across`].
fn down() -> Vec<[f32; 2]> {
    line([CENTRE[0] + 20.0, CENTRE[1] - 30.0], [CENTRE[0] + 30.0, CENTRE[1] + 30.0], 8)
}

/// Everything a stroke leaves, once a part set down is finished.
#[derive(Debug, Clone, PartialEq)]
struct Left {
    body: BodyBytes,
    undo_entries: usize,
}

fn left(app: &mut Hani) -> Left {
    app.finish_placed();
    Left { body: body_bytes(app), undo_entries: app.history.stats().undo_entries }
}

/// The stroke laid at `pace` with `held`, a key, down from before its press
/// to after its release, or nothing at all. The pen's Smooth and Invert make
/// the stroke that their key does, so either's half-way case is held to this.
fn laid_throughout(with: With, held: Option<By>, pace: Pace) -> Left {
    let mut app = holding(with);
    let before = app.history.stats().undo_entries;
    if let Some(key) = held {
        hold(&mut app, key, true);
    }
    let points = down();
    let (first, rest) = points.split_at(pace.split);
    lay_then(&mut app, first, rest, pace.per_frame, |_| {});
    if let Some(key) = held {
        hold(&mut app, key, false);
    }
    let left = left(&mut app);
    if !matches!(with, With::Insert(_) | With::SketchCable) {
        assert_eq!(left.undo_entries, before + 1, "{with:?}, held {held:?}: not one entry");
    }
    left
}

/// [`laid_throughout`], laid once for all the tests of this file: only
/// what is in hand, the key and the moves a frame make it, and not the test
/// that asks or where its key changes.
fn throughout(with: With, held: Option<By>, pace: Pace) -> Left {
    type Laid = Vec<((With, Option<By>, usize), Left)>;
    static LAID: Mutex<Laid> = Mutex::new(Vec::new());
    let key = (with, held, pace.per_frame);
    let known = |laid: &Laid| laid.iter().find(|(of, _)| *of == key).map(|(_, left)| left.clone());
    if let Some(left) = known(&LAID.lock().unwrap()) {
        return left;
    }
    let left = laid_throughout(with, held, pace);
    LAID.lock().unwrap().push((key, left.clone()));
    left
}

/// The stroke laid at `pace` with `by` changed half way, from `pressed` at
/// the press to its opposite: equal to the bit to the stroke laid with it
/// at `pressed` throughout, and one undo entry as that is. Mid-stroke, the
/// ring's brush, the bar and the mask's operation are the stroke's. What
/// differs, said; nothing if nothing does.
fn changed_half_way(with: With, by: By, pressed: bool, pace: Pace) -> Vec<String> {
    let throughout = throughout(with, pressed.then_some(by.key()), pace);
    let mut app = holding(with);
    if pressed {
        hold(&mut app, by, true);
    }
    let points = down();
    let (first, rest) = points.split_at(pace.split);
    let shown = |app: &Hani| {
        (app.effective_brush(), app.live_tool_label(), app.mask_op(), app.stroke_direction())
    };
    let (mut at_the_press, mut mid_stroke) = (None, None);
    lay_then(&mut app, first, rest, pace.per_frame, |app| {
        at_the_press = Some(shown(app));
        hold(app, by, !pressed);
        mid_stroke = Some(shown(app));
    });
    let after = Some(shown(&app));
    if !pressed {
        hold(&mut app, by, false);
    }
    let what = format!("{with:?}, {by:?}, pressed {pressed}, {pace:?}");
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

/// Every kind of stroke, changed half way by `by` from each of `pressed`
/// at each of `paces`.
fn every_stroke_changed_half_way(by: By, pressed: &[bool], paces: &[Pace]) {
    let wrong: Vec<String> = EVERY
        .into_iter()
        .flat_map(|with| {
            pressed.iter().flat_map(move |&at| {
                paces.iter().flat_map(move |&pace| changed_half_way(with, by, at, pace))
            })
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn shift_pressed_half_way_through_a_stroke_changes_nothing() {
    every_stroke_changed_half_way(By::Shift, &[false], &[A_MOVE_A_FRAME, THREE_A_FRAME]);
}

#[test]
fn shift_let_go_half_way_through_a_stroke_changes_nothing() {
    every_stroke_changed_half_way(By::Shift, &[true], &[A_MOVE_A_FRAME, THREE_A_FRAME]);
}

#[test]
fn the_pens_smooth_button_half_way_through_a_stroke_changes_nothing() {
    every_stroke_changed_half_way(By::Pen, &[false, true], &[A_MOVE_A_FRAME, THREE_A_FRAME]);
}

/// Ctrl, and the pen's Invert, are read at the press too, for every kind of
/// stroke (issue 601; the maintainer, 2026-12-29: "601, same for shift"): a
/// line drawn on a strip and laid at its release takes the direction its drag
/// began with, and the ring and the bar show that one all along it.
#[test]
fn ctrl_half_way_through_a_stroke_changes_nothing() {
    every_stroke_changed_half_way(By::Ctrl, &[false, true], &[A_MOVE_A_FRAME, THREE_A_FRAME]);
}

#[test]
fn the_pens_invert_and_its_eraser_half_way_through_a_stroke_change_nothing() {
    every_stroke_changed_half_way(By::PenInverts, &[false, true], &[THREE_A_FRAME]);
    every_stroke_changed_half_way(By::Eraser, &[false, true], &[A_MOVE_A_FRAME]);
}

/// The moves kept for the frame wait past the key while a stroke of the mask
/// is under way, as a stroke of Sculpt's do: handled early they lay another
/// stroke.
#[test]
fn a_mask_strokes_moves_wait_for_the_frame_when_ctrl_changes() {
    let mut wrong = Vec::new();
    for by in [By::Ctrl, By::PenInverts] {
        for pressed in [false, true] {
            let mut app = holding(With::Mask);
            hold(&mut app, by, pressed);
            let points = down();
            let (first, rest) = points.split_at(THREE_A_FRAME.split);
            lay_then(&mut app, first, rest, THREE_A_FRAME.per_frame, |app| {
                let kept = app.moves.len();
                hold(app, by, !pressed);
                if kept == 0 || app.moves.len() != kept {
                    wrong.push(format!("{by:?}: of {kept} moves {} wait", app.moves.len()));
                }
            });
        }
    }
    let lowered = throughout(With::Mask, Some(By::Ctrl), A_MOVE_A_FRAME);
    assert_ne!(lowered, throughout(With::Mask, None, A_MOVE_A_FRAME), "Ctrl lowers nothing");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A stroke of the mask pressed off the model and dragged onto it is a
/// stroke of its own, of the op at its press: what the stroke before it gave
/// is not held against it.
#[test]
fn a_stroke_of_the_mask_pressed_off_the_model_is_one_of_its_own() {
    let laid = |app: &mut Hani, press: [f32; 2]| {
        let mut points = vec![press];
        points.extend(down());
        lay_then(app, &points[..1], &points[1..], 1, |_| {});
        body_bytes(app)
    };
    let off = [4.0, 4.0];
    let mut app = holding(With::Mask);
    laid(&mut app, down()[0]);
    let once = body_bytes(&app);
    hold(&mut app, By::Ctrl, true);
    let lowered = laid(&mut app, off);
    assert_ne!(once, lowered, "the second stroke gave nothing");

    let mut other = holding(With::Mask);
    laid(&mut other, down()[0]);
    hold(&mut other, By::Ctrl, true);
    assert_eq!(laid(&mut other, down()[0]), lowered, "not the stroke pressed on the model");
}

/// The stamp is a path of its own: its moves too wait for the frame when
/// the pen's button changes (issue 609).
#[test]
fn the_pens_smooth_button_half_way_through_a_stamp_changes_nothing() {
    let wrong: Vec<String> = [false, true]
        .into_iter()
        .flat_map(|pressed| changed_half_way(With::Stamp, By::Pen, pressed, THREE_A_FRAME))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The sketch kinds, set to Edit: a line drawn stays up until its Apply.
const SKETCHED: [With; 3] = [With::SketchDraw, With::SketchCable, With::SketchMask];

/// A Line of `with`'s strip drawn with Edit on and nothing held, then Enter
/// with `by` at `at_enter`. With `knot` set, Enter comes while the line's
/// end knot is held under the pointer, pressed with `by` at `knot`.
fn entered(with: With, by: By, at_enter: bool, knot: Option<bool>) -> Left {
    let mut app = holding(with);
    let edit = match with {
        With::SketchMask => SketchMessage::MaskEdit(true),
        _ => SketchMessage::StrokeEdit(true),
    };
    update(&mut app, Message::Sketch(edit));
    let points = down();
    lay_then(&mut app, &points[..1], &points[1..], 1, |_| {});
    assert!(app.sketch.sketcher.is_up(), "{with:?}: no line up to edit");
    let end = *points.last().unwrap();
    let pointer = |event| Message::Pointer(event);
    let (at, size) = (iced::Vector::new(end[0], end[1]), super::super::test_support::SIZE);
    if let Some(at_the_knot) = knot {
        hold(&mut app, by, at_the_knot);
        update(&mut app, pointer(PointerEvent::Moved { position: at, size }));
        update(&mut app, Message::Frame);
        let pressed = PointerEvent::Pressed { button: PointerButton::Left, position: at, size };
        update(&mut app, pointer(pressed));
        assert!(app.drag.is_some(), "{with:?}: the knot was not taken");
    }
    hold(&mut app, by, at_enter);
    // What is shown is what Enter is about to apply, a knot held or not.
    let shown = match by.key() {
        By::Shift => app.smoothing(),
        _ => app.mask_op() == MaskOp::Lower,
    };
    assert_eq!(shown, at_enter, "{with:?}, {by:?}, knot {knot:?}: not Enter's shown");
    super::super::sketch_stroke_tests::key(&mut app, iced::keyboard::key::Named::Enter);
    if knot.is_some() {
        update(&mut app, pointer(PointerEvent::Released { button: PointerButton::Left }));
    }
    for _ in 0..4 {
        update(&mut app, Message::Frame);
    }
    assert!(!app.sketch.sketcher.is_up(), "{with:?}: Enter applied nothing");
    hold(&mut app, by, false);
    left(&mut app)
}

/// Enter is a press of its own and reads the keys as they are at it, even
/// with a knot of the line held under the pointer since a press made with
/// them otherwise (the review of pull request 594, round two). Before, the
/// Apply took the knot's press.
#[test]
fn enter_with_a_knot_held_reads_the_keys_at_enter() {
    let mut wrong = Vec::new();
    for with in SKETCHED {
        for by in [By::Shift, By::Pen, By::Ctrl, By::PenInverts] {
            let plain = entered(with, by, false, None);
            let smoothed = entered(with, by, true, None);
            assert_ne!(plain, smoothed, "{with:?}, {by:?}: the key at Enter changes nothing");
            for (at_the_knot, at_enter, want) in [(false, true, &smoothed), (true, false, &plain)] {
                if entered(with, by, at_enter, Some(at_the_knot)) != *want {
                    wrong.push(format!("{with:?}, {by:?}: knot {at_the_knot}, Enter {at_enter}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "the Apply took the knot's press:\n{}", wrong.join("\n"));
}

/// In Transform's Place a part in hand is set down whatever is held, so a
/// drag begun with Shift held shows no smoothing before its press or along
/// it, and sets the part down.
#[test]
fn in_place_shift_shows_no_smoothing_while_a_part_is_set_down() {
    let mut app = opened();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    assert_eq!(app.tool, Tool::Sculpt, "{}", app.status);
    let nodes = app.doc.node_count();
    keys(&mut app, true);
    let shown = |app: &Hani| (app.effective_brush().kind, app.live_tool_label());
    let before = shown(&app);
    let points = down();
    let (first, rest) = points.split_at(4);
    let mut along = None;
    lay_then(&mut app, first, rest, 1, |app| along = Some(shown(app)));
    keys(&mut app, false);
    for (when, (kind, label)) in [("before the press", before), ("along the drag", along.unwrap())]
    {
        assert!(kind != BrushKind::Smooth && label != "SMOOTH", "{when}: {kind:?}, {label}");
    }
    app.finish_placed();
    assert_eq!(app.doc.node_count(), nodes + 1, "the part was not set down");
}

/// A stroke begun under Shift and taken by a second button leaves no
/// choice behind: with Shift let go, the next press is Draw's.
#[test]
fn a_stroke_given_up_leaves_no_choice_behind() {
    let mut app = holding(With::Brush(BrushKind::Draw));
    keys(&mut app, true);
    let points = down();
    let (first, rest) = points.split_at(4);
    lay_then(&mut app, first, &[], 1, |_| {});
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
