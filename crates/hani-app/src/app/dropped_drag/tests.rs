// SPDX-License-Identifier: AGPL-3.0-only

//! A drag that ends without its release, for every kind of drag and every
//! road that ends one (issues 583, 584 and 609). Driven by the
//! application's messages and pointer events, on a small ball.
//!
//! A stroke is held to the same stroke let go where the road took it: the
//! same field, mask and paint to the bit, and the same one entry. A thing
//! not yet set down is held to nothing at all.

use super::super::row_tests::{self, CENTRE, drag, held, line, moved, released};
use super::super::test_support::{
    BodyBytes, Scratch, body_bytes, digest, field_kept, key_repeat_event, key_window_event, update,
    with_ball,
};
use super::super::{DragKind, Hani, Tool};
use crate::app::adding::Insert;
use crate::app::maps::MapOf;
use crate::app::{
    AddMessage, BrushMessage, ConfirmChoice, DocumentMessage, KeysMessage, PenButtonMessage,
    SaveMessage, StudioMessage, ViewMessage, Workspace, WorkspaceMessage,
};
use crate::app::{LensMessage, PreferencesMessage, ShortcutsMessage};
use crate::devices::spacemouse::ButtonAction;
use crate::message::{Message, PointerButton, PointerEvent};
use crate::pen::{PenAction, PenButton};
use hani_core::BrushKind;
use hani_core::solid::{BuiltInMap, Form};

/// What a case drags.
#[derive(Debug, Clone, Copy, PartialEq)]
enum With {
    Brush(BrushKind),
    Mask,
    /// The paint brush, in Paint.
    Paint,
    /// Shift held over the paint brush, across a stroke of paint already
    /// there.
    Blend,
    /// Shift held over a part in hand.
    Smoothing,
    /// The stamp: one, or a row every so many widths.
    Stamp(f32),
    /// A part in hand, or a cable.
    Insert(Insert),
}

impl With {
    /// What works on the model as it is dragged, and is kept.
    const STROKES: [With; 8] = [
        With::Brush(BrushKind::Draw),
        With::Brush(BrushKind::Move),
        With::Mask,
        With::Paint,
        With::Smoothing,
        With::Stamp(0.0),
        With::Stamp(1.0),
        With::Blend,
    ];
    /// What is kept only by its release. A laid cable and a map are put on
    /// the model at every move of their drag, in a stroke that is held open;
    /// a ball and a hung cable are a preview until then.
    const PARTS: [With; 4] = [
        With::Insert(Insert::Shape(Form::Ball)),
        With::Insert(Insert::Laid),
        With::Insert(Insert::Hung),
        With::Insert(Insert::Map(MapOf::BuiltIn(BuiltInMap::Stud))),
    ];
}

/// How a drag is ended without its release.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Road {
    /// A second button, let go before the first or after it. The pen's
    /// barrel button is the right one.
    Second(PointerButton, Order),
    NumberKey,
    /// Another tool, from its key.
    Tool,
    Brush,
    Workspace,
    /// Help's list of keys, a card.
    Shortcuts,
    Preferences,
    /// The part put away, from the palette.
    PutAway,
}

/// Which of two buttons comes up first.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Order {
    SecondFirst,
    FirstFirst,
}

impl Road {
    const EVERY: [Road; 10] = [
        Road::Second(PointerButton::Right, Order::SecondFirst),
        Road::Second(PointerButton::Right, Order::FirstFirst),
        Road::Second(PointerButton::Middle, Order::SecondFirst),
        Road::NumberKey,
        Road::Tool,
        Road::Brush,
        Road::Workspace,
        Road::Shortcuts,
        Road::Preferences,
        Road::PutAway,
    ];

    /// The road taken, and the first button's release after it wherever it
    /// comes, which finds nothing to end.
    fn take(self, app: &mut Hani, at: [f32; 2]) {
        match self {
            Road::Second(button, order) => {
                update(app, down(button, at));
                let ups = match order {
                    Order::SecondFirst => [button, PointerButton::Left],
                    Order::FirstFirst => [PointerButton::Left, button],
                };
                for button in ups {
                    update(app, Message::Pointer(PointerEvent::Released { button }));
                }
                return;
            }
            Road::NumberKey => update(app, Message::Keys(KeysMessage::Library(1))),
            Road::Tool => {
                let other = if app.tool == Tool::Mask { Tool::Sculpt } else { Tool::Mask };
                update(app, Message::ToolChanged(other));
            }
            Road::Brush => update(app, Message::Brush(BrushMessage::Kind(BrushKind::Clay))),
            Road::Workspace => {
                let painting = app.desk.now == Workspace::Paint;
                let to = if painting { Workspace::Sculpt } else { Workspace::Paint };
                update(app, Message::Workspace(WorkspaceMessage::Chosen(to)));
            }
            Road::Shortcuts => update(app, Message::Shortcuts(ShortcutsMessage::Opened)),
            Road::Preferences => update(app, Message::Preferences(PreferencesMessage::Opened)),
            Road::PutAway => update(app, Message::Add(AddMessage::Chosen(None))),
        }
        update(app, moved([at[0] + 30.0, at[1] + 30.0]));
        update(app, released());
    }
}

fn down(button: PointerButton, at: [f32; 2]) -> Message {
    let position = iced::Vector::new(at[0], at[1]);
    Message::Pointer(PointerEvent::Pressed { button, position, size: row_tests::SIZE })
}

/// A small ball with `with` in hand, and nothing unsaved.
fn holding(with: With) -> Hani {
    let mut app = with_ball(8.0);
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
    update(&mut app, Message::Brush(BrushMessage::Radius(1.0)));
    match with {
        With::Brush(kind) => {
            update(&mut app, Message::Brush(BrushMessage::Kind(kind)));
            update(&mut app, Message::Brush(BrushMessage::Radius(1.0)));
        }
        With::Mask => {
            update(&mut app, Message::ToolChanged(Tool::Mask));
            update(&mut app, Message::Brush(BrushMessage::Radius(1.0)));
        }
        With::Paint => {
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
            update(&mut app, Message::Brush(BrushMessage::Radius(1.0)));
            assert_eq!(app.brush.kind, BrushKind::Paint);
        }
        With::Blend => {
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
            update(&mut app, Message::Brush(BrushMessage::Radius(1.0)));
            let middle = CENTRE[0] + 30.0;
            drag(&mut app, &line([middle, CENTRE[1] - 40.0], [middle, CENTRE[1] + 50.0], 5), 1);
            shift(&mut app, true);
            assert!(app.blends_by_shift());
        }
        With::Smoothing => {
            take_up(&mut app, Insert::Shape(Form::Ball));
            shift(&mut app, true);
        }
        With::Stamp(along) => {
            update(&mut app, Message::Studio(StudioMessage::StampToggled(true)));
            update(&mut app, Message::Studio(StudioMessage::StampAlongChanged(along)));
            // Small, so that a row has several in the drag.
            update(&mut app, Message::Brush(BrushMessage::Radius(0.5)));
            assert!(app.stamping());
        }
        With::Insert(insert) => take_up(&mut app, insert),
    }
    app.unsaved = false;
    app
}

fn take_up(app: &mut Hani, insert: Insert) {
    update(app, Message::Add(AddMessage::Chosen(Some(insert))));
    assert_eq!(app.inserts.what, Some(insert), "{}", app.status);
}

fn shift(app: &mut Hani, down: bool) {
    let event = PointerEvent::Modifiers { shift: down, control: false, alt: false };
    update(app, Message::Pointer(event));
}

fn settle(app: &mut Hani) {
    for _ in 0..4 {
        update(app, Message::Frame);
    }
}

/// The drag of every case: across the middle of the ball.
fn across() -> Vec<[f32; 2]> {
    line(CENTRE, [CENTRE[0] + 60.0, CENTRE[1] + 10.0], 5)
}

/// Where [`across`] ends.
fn end() -> [f32; 2] {
    *across().last().expect("a point")
}

/// Everything a drag leaves on the document.
#[derive(Debug, Clone, PartialEq)]
struct Left {
    body: BodyBytes,
    nodes: usize,
    entries: usize,
    unsaved: bool,
}

fn left(app: &Hani) -> Left {
    Left {
        body: body_bytes(app),
        nodes: app.doc.node_count(),
        entries: app.history.stats().undo_entries,
        unsaved: app.unsaved,
    }
}

/// No drag, no press of a part, no preview of one, nothing placed.
fn nothing_is_held(app: &Hani, case: &str) {
    assert!(app.drag.is_none(), "{case}: a drag is still held");
    assert!(app.inserts.press.is_none(), "{case}: the part's press was kept");
    assert!(app.inserts.preview.is_empty(), "{case}: the part's preview stayed");
    assert!(app.waiting_shape().is_none(), "{case}: a part was placed");
    assert!(!app.doc.active_volume().is_recording(), "{case}: a stroke is still open");
}

/// The cards down, Draw in hand in Sculpt, no key held; then a stroke of
/// it, which is one entry that one undo takes away and nothing more.
fn the_next_stroke_is_its_own(app: &mut Hani, case: &str) {
    update(app, Message::Preferences(PreferencesMessage::Closed));
    update(app, Message::Shortcuts(ShortcutsMessage::Closed));
    assert!(!app.modal_open(), "{case}: a card is still up");
    shift(app, false);
    update(app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    if app.tool != Tool::Sculpt {
        update(app, Message::ToolChanged(Tool::Sculpt));
    }
    update(app, Message::Studio(StudioMessage::StampToggled(false)));
    update(app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
    update(app, Message::Brush(BrushMessage::Radius(1.0)));
    let before = left(app);
    drag(app, &line([CENTRE[0] - 20.0, CENTRE[1] - 40.0], [CENTRE[0] - 50.0, CENTRE[1]], 3), 1);
    let after = left(app);
    assert_ne!(after.body.field, before.body.field, "{case}: the next stroke did nothing");
    assert_eq!(after.entries, before.entries + 1, "{case}: the next stroke is not one entry");
    update(app, Message::Undo);
    assert_eq!(
        field_kept(app),
        before.body.field,
        "{case}: one undo of the next stroke took more or less"
    );
}

/// `with` dragged and let go, and the same drag ended by each road: the
/// same document to the bit, one undo entry, and one undo from what was
/// there before.
fn a_stroke_is_kept(with: With) {
    let mut whole = holding(with);
    let before = left(&whole);
    held(&mut whole, &across(), 1);
    update(&mut whole, released());
    settle(&mut whole);
    let whole = left(&whole);
    assert_eq!(whole.entries, before.entries + 1, "{with:?}: let go, not one entry");
    assert!(whole.unsaved);
    for road in Road::EVERY {
        let case = format!("{with:?}, {road:?}");
        let mut app = holding(with);
        held(&mut app, &across(), 1);
        road.take(&mut app, end());
        settle(&mut app);
        nothing_is_held(&app, &case);
        let dropped = left(&app);
        assert_eq!(dropped.entries, whole.entries, "{case}: not one entry");
        assert!(dropped == whole, "{case}: not what letting go leaves");
        the_next_stroke_is_its_own(&mut app, &case);
        update(&mut app, Message::Undo);
        let undone = Left { unsaved: before.unsaved, ..left(&app) };
        assert!(undone == before, "{case}: one undo is not back to the bit");
    }
}

#[test]
fn draw_and_move_taken_from_the_hand_are_kept() {
    a_stroke_is_kept(With::STROKES[0]);
    a_stroke_is_kept(With::STROKES[1]);
}

#[test]
fn a_mask_and_a_paint_stroke_taken_from_the_hand_are_kept() {
    a_stroke_is_kept(With::STROKES[2]);
    a_stroke_is_kept(With::STROKES[3]);
}

#[test]
fn a_blend_taken_from_the_hand_is_kept() {
    a_stroke_is_kept(With::STROKES[7]);
}

#[test]
fn a_smoothing_taken_from_the_hand_is_kept() {
    a_stroke_is_kept(With::STROKES[4]);
}

#[test]
fn a_stamp_and_a_row_taken_from_the_hand_are_kept() {
    a_stroke_is_kept(With::STROKES[5]);
    a_stroke_is_kept(With::STROKES[6]);
}

/// A part or a cable not yet set down, ended by each road: nothing of it
/// anywhere, and nothing to undo.
#[test]
fn a_part_taken_from_the_hand_sets_nothing_down() {
    for with in With::PARTS {
        for road in Road::EVERY {
            let case = format!("{with:?}, {road:?}");
            let mut app = holding(with);
            let before = left(&app);
            held(&mut app, &across(), 1);
            assert!(app.inserts.press.is_some(), "{case}: nothing was dragged");
            road.take(&mut app, end());
            settle(&mut app);
            nothing_is_held(&app, &case);
            assert!(left(&app) == before, "{case}: something of the part was left");
            the_next_stroke_is_its_own(&mut app, &case);
        }
    }
}

/// What a drag of a kind looks like while it is held, so that the cases
/// above are the kinds they say.
#[test]
fn each_case_is_the_drag_it_says() {
    for with in With::STROKES.into_iter().chain(With::PARTS) {
        let mut app = holding(with);
        held(&mut app, &across()[..2], 1);
        let kind = app.drag.expect("a drag").kind;
        match with {
            With::Mask => assert!(matches!(kind, DragKind::Masking(_)), "{with:?}: {kind:?}"),
            _ => assert!(matches!(kind, DragKind::Sculpt(..)), "{with:?}: {kind:?}"),
        }
        assert_eq!(app.smooths_over(), with == With::Smoothing, "{with:?}");
    }
}

/// A new sculpt asked for mid-drag, or the file chosen to be opened: a
/// stroke ends on the document it was drawn on, whose card then asks about
/// it, and none of a stroke or a part reaches the next one.
#[test]
fn nothing_held_reaches_another_sculpt() {
    let folder = Scratch::new("584-open");
    let path = folder.join("plain.hani");
    with_ball(6.0).save_project(&path);
    for asked in [
        Message::Document(DocumentMessage::NewSculpt),
        Message::Document(DocumentMessage::OpenChosen(Some(path))),
    ] {
        let fresh = {
            let mut app = with_ball(8.0);
            app.unsaved = false;
            update(&mut app, asked.clone());
            left(&app)
        };
        for with in
            [With::STROKES[0], With::Mask, With::Smoothing, With::Stamp(0.0), With::PARTS[0]]
        {
            let case = format!("{asked:?}, {with:?}");
            let stroke = !matches!(with, With::Insert(_));
            let mut app = holding(with);
            held(&mut app, &across(), 1);
            update(&mut app, asked.clone());
            assert_eq!(app.confirm.is_some(), stroke, "{case}: the card asks about what was kept");
            nothing_is_held(&app, &case);
            if stroke {
                assert_eq!(app.history.stats().undo_entries, 1, "{case}");
                update(
                    &mut app,
                    Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)),
                );
            }
            assert_eq!(app.history.stats().undo_entries, 0, "{case}");
            update(&mut app, moved(end()));
            update(&mut app, released());
            settle(&mut app);
            nothing_is_held(&app, &case);
            assert!(left(&app) == fresh, "{case}: something reached the next sculpt");
            the_next_stroke_is_its_own(&mut app, &case);
        }
    }
}

/// The document swapped with no message before it to end the drag, as the
/// replay of a session does it: `Hani::end_gestures` ends it.
#[test]
fn a_document_put_aside_takes_its_stroke_with_it() {
    for with in [With::STROKES[0], With::PARTS[0], With::PARTS[1]] {
        let mut app = holding(with);
        held(&mut app, &across(), 1);
        app.reset_sculpt_to(8.0);
        nothing_is_held(&app, &format!("{with:?}"));
        assert_eq!(app.history.stats().undo_entries, 0, "{with:?}");
    }
}

/// How a step of the history is asked for. The last two go past the
/// guards every message meets.
#[derive(Debug, Clone, Copy, PartialEq)]
enum By {
    Keys,
    Puck,
    Pen,
}

impl By {
    const EVERY: [By; 3] = [By::Keys, By::Puck, By::Pen];

    fn run(self, app: &mut Hani, action: ButtonAction) {
        match self {
            By::Keys => {
                let message = match action {
                    ButtonAction::Undo => Message::Undo,
                    ButtonAction::Redo => Message::Redo,
                    ButtonAction::ToggleSymmetry => {
                        Message::SymmetryAxisToggled(hani_core::MirrorAxis::X)
                    }
                    other => panic!("no key for {other:?} here"),
                };
                update(app, message);
            }
            By::Puck => app.run_puck_button(action),
            By::Pen => {
                // Bound without a message, which would end the drag itself.
                app.pen_buttons.bindings.set(PenButton::Upper, PenAction::Run(action));
                update(
                    app,
                    Message::PenButton(PenButtonMessage::Pressed(
                        PenButton::Upper,
                        crate::pen::PenPress::Down,
                    )),
                );
                update(
                    app,
                    Message::PenButton(PenButtonMessage::Pressed(
                        PenButton::Upper,
                        crate::pen::PenPress::Up,
                    )),
                );
            }
        }
    }
}

/// Undo and redo pressed in the middle of a stroke. The undo takes back the
/// stroke in hand and no other, and nothing of it is laid by the moves that
/// go on after; a redo brings it back whole, and a redo in the middle of a
/// stroke has nothing to bring back.
///
/// Three seconds: seven strokes by three roads, each whole and cut short.
#[test]
fn undo_and_redo_mid_stroke_find_the_stroke_whole() {
    for with in With::STROKES {
        // Move is a stroke of the brush as Draw is.
        if with == With::STROKES[1] {
            continue;
        }
        let mut whole = holding(with);
        let before = left(&whole);
        held(&mut whole, &across(), 1);
        update(&mut whole, released());
        settle(&mut whole);
        let whole = left(&whole);
        for by in By::EVERY {
            let case = format!("{with:?}, {by:?}");
            let mut app = holding(with);
            held(&mut app, &across(), 1);
            by.run(&mut app, ButtonAction::Undo);
            nothing_is_held(&app, &case);
            assert!(left(&app).body == before.body, "{case}: the undo left some of the stroke");
            update(&mut app, moved([end()[0] + 30.0, end()[1]]));
            settle(&mut app);
            update(&mut app, released());
            settle(&mut app);
            assert!(left(&app).body == before.body, "{case}: the stroke went on past the undo");
            assert_eq!(app.history.stats().undo_entries, before.entries, "{case}");
            by.run(&mut app, ButtonAction::Redo);
            settle(&mut app);
            assert!(left(&app) == whole, "{case}: the redo is not the whole stroke");

            let mut app = holding(with);
            held(&mut app, &across(), 1);
            by.run(&mut app, ButtonAction::Redo);
            nothing_is_held(&app, &case);
            update(&mut app, released());
            settle(&mut app);
            assert!(left(&app) == whole, "{case}: a redo mid-stroke is not a release");
        }
    }
}

/// Undo and redo with a part or a cable in hand put that down and stop
/// there: the stroke before it is still on the model and still the entry on
/// top, and the next undo is the one that takes it.
///
/// A second and a half: four parts by three roads, undo and redo, each on
/// a stroke of its own.
#[test]
fn undo_and_redo_with_a_part_in_hand_only_drop_it() {
    for with in With::PARTS {
        for by in By::EVERY {
            for action in [ButtonAction::Undo, ButtonAction::Redo] {
                let case = format!("{with:?}, {by:?}, {action:?}");
                let mut app = holding(With::STROKES[0]);
                let fresh = digest(&app);
                drag(&mut app, &across(), 1);
                let With::Insert(insert) = with else { unreachable!("{with:?} is no part") };
                take_up(&mut app, insert);
                let before = left(&app);
                assert_eq!(before.entries, 1);
                held(&mut app, &across(), 1);
                assert!(app.inserts.press.is_some(), "{case}: nothing was dragged");
                by.run(&mut app, action);
                nothing_is_held(&app, &case);
                update(&mut app, moved([end()[0] + 30.0, end()[1]]));
                update(&mut app, released());
                settle(&mut app);
                assert!(left(&app) == before, "{case}: more than the part went");
                by.run(&mut app, ButtonAction::Undo);
                assert_eq!(digest(&app), fresh, "{case}: the next undo is not the stroke's");
            }
        }
    }
}

/// A stroke, and the body then moved by the gizmo's handle, which is still
/// held or let go. What was moved is in no entry until the gizmo is put
/// away.
fn a_body_moved(let_go: bool) -> Hani {
    let mut app = holding(With::STROKES[0]);
    drag(&mut app, &across(), 1);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    if app.tool != Tool::Transform {
        update(&mut app, Message::ToolChanged(Tool::Transform));
    }
    let origin = app.gizmo.expect("the gizmo is armed").origin();
    let size = app.viewport_size;
    let scale = crate::gizmo::world_per_pixel(&app.camera, origin, size.y);
    let along = |pixels: f32| {
        let at = origin + glam::Vec3::X * (pixels * scale);
        app.camera.pixel_of(at, size).expect("in the view").to_array()
    };
    let path = [along(34.0), along(80.0)];
    held(&mut app, &path, 1);
    assert!(app.gizmo.expect("armed").grabbed.is_some(), "no handle was taken");
    if let_go {
        update(&mut app, released());
        settle(&mut app);
    }
    app
}

/// Undo, redo and the mirror asked for by the keys, a button of the puck or
/// one of the pen, while a body is being moved: the same document and the
/// same history whichever was asked, and every step taken back in turn, to
/// the ball before the stroke. The puck's and the pen's went past the guard
/// that makes the move an entry, and the stroke before it was undone under
/// a body that had moved: it could never be taken back.
///
/// A second and a half: a whole body is resampled in each of eighteen runs.
#[test]
fn a_step_asked_for_past_the_guards_finds_the_gizmo_s_move_an_entry() {
    let fresh = digest(&holding(With::STROKES[0]));
    for let_go in [true, false] {
        for action in [ButtonAction::Undo, ButtonAction::Redo, ButtonAction::ToggleSymmetry] {
            let run = |by: By| {
                let mut app = a_body_moved(let_go);
                by.run(&mut app, action);
                update(&mut app, released());
                settle(&mut app);
                let after = (digest(&app), app.history.stats().undo_entries);
                let mut walk = Vec::new();
                for _ in 0..4 {
                    by.run(&mut app, ButtonAction::Undo);
                    settle(&mut app);
                    walk.push(digest(&app));
                }
                (after, walk)
            };
            let case = format!("{action:?}, let go {let_go}");
            let keys = run(By::Keys);
            assert_eq!(*keys.1.last().expect("undos"), fresh, "{case}: the keys do not walk back");
            for by in [By::Puck, By::Pen] {
                assert!(run(by) == keys, "{case}: {by:?} is not as the keys");
            }
        }
    }
}

/// Escape, and a second button, with the gizmo's handle in hand: the body
/// is where it was at the press, no entry made, and the gizmo still armed.
#[test]
fn the_gizmo_s_drag_given_up_is_as_if_never_made() {
    use iced::keyboard::{Key, Modifiers, key::Named};
    let escape =
        Message::KeyPressed { key: Key::Named(Named::Escape), modifiers: Modifiers::empty() };
    for message in [escape, down(PointerButton::Right, CENTRE)] {
        let case = format!("{message:?}");
        let mut app = a_body_moved(false);
        update(&mut app, message);
        nothing_is_held(&app, &case);
        assert_eq!(app.status, "cancelled the drag");
        let gizmo = app.gizmo.expect("still armed");
        assert!(gizmo.grabbed.is_none(), "{case}: the handle is still held");
        assert_eq!(gizmo.placement, gizmo.pinned, "{case}: the body stayed dragged");
        update(&mut app, Message::ToolChanged(Tool::Sculpt));
        assert_eq!(app.history.stats().undo_entries, 1, "{case}: a move was kept");
    }
}

/// A number key still held as a stroke is begun, repeating all through it:
/// the stroke is the one with no key held. Each repeat was a press, and the
/// first one ended the stroke.
#[test]
fn a_number_key_held_through_a_stroke_does_not_end_it() {
    let run = |repeats: bool| {
        let mut app = holding(With::STROKES[0]);
        let window = iced::window::Id::unique();
        let status = iced::event::Status::Ignored;
        let none = iced::keyboard::Modifiers::empty();
        let press = super::super::key_event(key_window_event("2", none), status, window);
        update(&mut app, press.expect("a key pressed is a message"));
        update(&mut app, Message::Brush(BrushMessage::Radius(1.0)));
        let path = across();
        for at in 1..path.len() {
            // `held` presses at its first point, so the rest are moves.
            if at == 1 {
                held(&mut app, &path[..2], 1);
            } else {
                update(&mut app, moved(path[at]));
                update(&mut app, Message::Frame);
            }
            if repeats
                && let Some(message) =
                    super::super::key_event(key_repeat_event("2", none), status, window)
            {
                update(&mut app, message);
            }
        }
        update(&mut app, released());
        settle(&mut app);
        left(&app)
    };
    let alone = run(false);
    assert_eq!(alone.entries, 1);
    assert!(run(true) == alone, "a held number key cut the stroke short");
}

/// What a hand does in the middle of a stroke does not end it: the brush
/// sized or its strength set, the symmetry turned on, a frame, a modifier.
/// Then the release ends it as one entry.
#[test]
fn a_stroke_goes_on_past_what_a_hand_does_in_it() {
    let mid = || {
        [
            Message::Brush(BrushMessage::RadiusScaled(1.1)),
            Message::Brush(BrushMessage::Radius(1.2)),
            Message::Brush(BrushMessage::Strength(0.5)),
            Message::SymmetryAxisToggled(hani_core::MirrorAxis::X),
            Message::View(ViewMessage::FramedOnActive),
            Message::Lens(LensMessage::FieldOfView(40.0)),
            Message::Frame,
        ]
    };
    for message in mid() {
        let case = format!("{message:?}");
        // The mirror turned on is an entry of its own.
        let entries = 1 + usize::from(matches!(message, Message::SymmetryAxisToggled(_)));
        let mut app = holding(With::STROKES[0]);
        held(&mut app, &across(), 1);
        update(&mut app, message);
        assert!(app.drag.is_some(), "{case} ended the stroke");
        update(&mut app, released());
        settle(&mut app);
        nothing_is_held(&app, &case);
        assert_eq!(app.history.stats().undo_entries, entries, "{case}");
    }
}

/// The same button pressed again after a release that was never heard: the
/// stroke before it is whole, and the two are two entries.
#[test]
fn a_press_after_a_release_never_heard_is_a_second_stroke() {
    let mut app = holding(With::STROKES[0]);
    held(&mut app, &across(), 1);
    // From where the first ended, so that the way there lays nothing more.
    drag(&mut app, &line(end(), [CENTRE[0], CENTRE[1] + 50.0], 3), 1);
    assert_eq!(app.history.stats().undo_entries, 2);

    let mut one = holding(With::STROKES[0]);
    drag(&mut one, &across(), 1);
    update(&mut app, Message::Undo);
    assert_eq!(digest(&app), digest(&one), "the first stroke is not as it was let go");
}

/// A part's drag ended by a number key, the part taken up again, and a
/// smoothing over it taken by a second button: the smoothing is kept whole.
/// The press the first drag left once made the end of the second one give
/// up the smoothing's own record (issue 584, the third review).
#[test]
fn a_smoothing_after_a_dropped_part_is_kept() {
    for insert in [Insert::Shape(Form::Ball), Insert::Laid] {
        let run = |dropped_first: bool| {
            let mut app = holding(With::Insert(insert));
            if dropped_first {
                held(&mut app, &across(), 1);
                update(&mut app, Message::Keys(KeysMessage::Library(1)));
                update(&mut app, released());
                take_up(&mut app, insert);
            }
            update(&mut app, Message::Brush(BrushMessage::Radius(1.0)));
            shift(&mut app, true);
            held(&mut app, &across(), 1);
            assert!(app.smooths_over(), "{insert:?}: not a smoothing");
            update(&mut app, down(PointerButton::Right, end()));
            left(&app)
        };
        let alone = run(false);
        assert_eq!(alone.entries, 1, "{insert:?}");
        assert!(run(true) == alone, "{insert:?}: the smoothing read the dropped part's press");
    }
}

/// An orbit and a pan under a card end where they are, and the camera does
/// not follow the pointer once the card is down.
#[test]
fn a_turn_of_the_view_ends_under_a_card() {
    for button in [PointerButton::Right, PointerButton::Middle] {
        let mut app = holding(With::STROKES[0]);
        update(&mut app, moved(CENTRE));
        update(&mut app, down(button, CENTRE));
        update(&mut app, moved(end()));
        assert!(app.drag.is_some(), "{button:?}: no drag of the view");
        // A move waits for the next message, and is made before the card.
        update(&mut app, Message::Preferences(PreferencesMessage::Opened));
        assert!(app.drag.is_none(), "{button:?}: still held under the card");
        let view = (app.camera.yaw, app.camera.pitch, app.camera.target);
        update(&mut app, Message::Pointer(PointerEvent::Released { button }));
        update(&mut app, Message::Preferences(PreferencesMessage::Closed));
        update(&mut app, moved(CENTRE));
        assert_eq!((app.camera.yaw, app.camera.pitch, app.camera.target), view, "{button:?}");
        the_next_stroke_is_its_own(&mut app, &format!("{button:?}"));
    }
}

/// Nor does a turn or a pan go on in the workspace entered under it.
#[test]
fn a_turn_of_the_view_ends_as_the_workspace_changes() {
    for button in [PointerButton::Right, PointerButton::Middle] {
        let mut app = holding(With::STROKES[0]);
        update(&mut app, down(button, CENTRE));
        assert!(app.drag.is_some(), "{button:?}: no drag of the view");
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
        assert!(app.drag.is_none(), "{button:?}: still held in the other workspace");
    }
}

/// The autosave waits for a stroke in hand, and no longer for one a card
/// ended, whose release never comes.
#[test]
fn the_autosave_does_not_wait_for_a_stroke_a_card_ended() {
    let directory = Scratch::new("dropped-drag-net");
    let mut app = holding(With::STROKES[0]);
    app.net = crate::app::net::Net::at(directory.join("autosave.hani"));
    app.unsaved = true;
    assert!(app.autosave_due().is_some(), "the fixture has nowhere to write its net");
    held(&mut app, &across(), 1);
    assert!(app.autosave_due().is_none(), "the net was due in the middle of a stroke");
    update(&mut app, Message::Preferences(PreferencesMessage::Opened));
    assert!(app.autosave_due().is_some(), "the net still waits for the stroke's release");
}

// --- out of the window (issue 398) --------------------------------------------------

fn went(app: &mut Hani) {
    update(app, Message::Pointer(PointerEvent::Left));
}

fn came_back(app: &mut Hani) {
    update(app, Message::Pointer(PointerEvent::Entered));
}

/// **A stroke whose pointer comes back with nothing heard of it since it
/// left ended where it was last seen**: to the bit what letting go there
/// leaves, one entry, and the moves after it, the pointer's own with no
/// button down, sculpt nothing. A part is set down there, as a release
/// there sets it down.
#[test]
fn a_drag_whose_release_was_not_heard_ended_where_it_was_seen() {
    for with in With::STROKES.into_iter().chain(With::PARTS) {
        let mut whole = holding(with);
        held(&mut whole, &across(), 1);
        update(&mut whole, released());
        settle(&mut whole);

        let mut app = holding(with);
        held(&mut app, &across(), 1);
        went(&mut app);
        settle(&mut app);
        assert!(app.drag.is_some(), "{with:?}: leaving ended it");
        came_back(&mut app);
        assert!(app.drag.is_none(), "{with:?}: a drag with no button down");
        update(&mut app, moved([CENTRE[0] - 40.0, CENTRE[1] + 40.0]));
        settle(&mut app);
        assert!(left(&app) == left(&whole), "{with:?}: not what letting go there leaves");
    }
}

/// **A drag goes on while the window hears the pointer**, out of it and
/// back in: the system tells a window of a pointer with a button down
/// wherever it is. The same bytes as the same moves with no edge crossed.
#[test]
fn a_drag_seen_outside_the_window_goes_on() {
    let path = across();
    let outside = [CENTRE[0] + 30.0, -40.0];
    let back = [CENTRE[0] + 40.0, CENTRE[1] + 30.0];
    for with in With::STROKES {
        let run = |edges: bool| {
            let mut app = holding(with);
            held(&mut app, &path, 1);
            if edges {
                went(&mut app);
            }
            update(&mut app, moved(outside));
            // The move is made in both, and not with the next.
            update(&mut app, Message::Frame);
            if edges {
                came_back(&mut app);
            }
            assert!(app.drag.is_some(), "{with:?}, edges {edges}: the drag ended");
            update(&mut app, moved(back));
            update(&mut app, released());
            settle(&mut app);
            left(&app)
        };
        assert!(run(true) == run(false), "{with:?}: the window's edge changed the stroke");
    }
}

/// The view's own drags alike, and the button that ends is the drag's.
#[test]
fn a_turn_of_the_view_ends_with_a_release_not_heard() {
    for button in [PointerButton::Right, PointerButton::Middle] {
        let mut app = holding(With::STROKES[0]);
        update(&mut app, down(button, CENTRE));
        update(&mut app, moved(end()));
        went(&mut app);
        came_back(&mut app);
        assert!(app.drag.is_none(), "{button:?}: still held");
        let view = (app.camera.yaw, app.camera.pitch, app.camera.target);
        update(&mut app, moved(CENTRE));
        settle(&mut app);
        assert_eq!((app.camera.yaw, app.camera.pitch, app.camera.target), view, "{button:?}");
    }
}

/// With nothing held the edge of the window is nothing: what an action said
/// stays said, and nothing is changed. Nor is a key pressed with the
/// pointer away the pointer heard.
#[test]
fn the_window_s_edge_with_nothing_held_is_nothing() {
    let mut app = holding(With::Insert(Insert::Shape(Form::Ball)));
    drag(&mut app, &across(), 1);
    let (said, before) = (app.status_shown().0.to_string(), left(&app));
    went(&mut app);
    came_back(&mut app);
    settle(&mut app);
    assert_eq!(app.status_shown().0, said);
    assert!(left(&app) == before);

    let mut app = holding(With::STROKES[0]);
    held(&mut app, &across(), 1);
    went(&mut app);
    shift(&mut app, true);
    shift(&mut app, false);
    came_back(&mut app);
    assert!(app.drag.is_none(), "a key was taken for the pointer");
}

/// A finger's drag is not the pointer's: the pointer coming back into the
/// window leaves it, and the finger's own lift ends it.
#[test]
fn a_finger_s_drag_does_not_end_as_the_pointer_comes_back() {
    use crate::message::TouchPhase;
    let mut app = holding(With::STROKES[0]);
    let touch = |app: &mut Hani, phase, at: [f32; 2]| {
        let position = iced::Vector::new(at[0], at[1]);
        let size = row_tests::SIZE;
        update(app, Message::Pointer(PointerEvent::Touch { finger: 1, phase, position, size }));
    };
    touch(&mut app, TouchPhase::Down, CENTRE);
    for at in across() {
        touch(&mut app, TouchPhase::Moved, at);
    }
    settle(&mut app);
    assert!(app.drag.is_some(), "the finger draws nothing");
    went(&mut app);
    came_back(&mut app);
    assert!(app.drag.is_some(), "the pointer ended the finger's drag");
    touch(&mut app, TouchPhase::Up, end());
    settle(&mut app);
    assert!(app.drag.is_none());
    assert_eq!(app.history.stats().undo_entries, 1);
}
