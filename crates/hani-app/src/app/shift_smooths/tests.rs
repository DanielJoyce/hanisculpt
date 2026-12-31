// SPDX-License-Identifier: AGPL-3.0-only

//! Shift over an insert, a cable and the stamp in Sculpt smooths, as the
//! Smooth brush does at its own strength and falloff (issue 570), at the
//! size of the tool in hand where it has one and at Smooth's own where it
//! has none (issue 446). Driven by the
//! application's messages and pointer events, with a frame between moves
//! as the window gives them (`row_tests::drag`).

use super::super::row_tests::{CENTRE, drag, held, line};
use super::super::test_support::{app_of_its_own, digest, same_field, update};
use super::*;
use crate::app::adding::Insert;
use crate::app::maps::MapOf;
use crate::app::takes::ToolInHand;
use crate::app::{
    AddMessage, BrushMessage, DocumentMessage, KeysMessage, StudioMessage, WorkspaceMessage,
};
use crate::message::{Message, PointerButton, PointerEvent};
use crate::pen::{PenAction, PenButton};
use hani_core::BrushKind;
use hani_core::solid::{BuiltInMap, Form};

/// The Smooth brush's strength, set apart from the one it opens at so that
/// a smoothing at any other strength is told apart.
const SMOOTH: f32 = 0.6;

/// What is in hand for a case: an insert of each kind, and the stamp, set
/// down one at a time and laid in a row.
#[derive(Debug, Clone, Copy)]
enum InHand {
    Insert(Insert),
    Stamp { along: f32 },
}

fn every_kind(app: &Hani) -> Vec<InHand> {
    vec![
        InHand::Insert(Insert::Shape(Form::Ball)),
        InHand::Insert(Insert::Body(app.doc.active())),
        InHand::Insert(Insert::Map(MapOf::BuiltIn(BuiltInMap::Stud))),
        InHand::Insert(Insert::Laid),
        InHand::Insert(Insert::Hung),
        InHand::Insert(Insert::Nothing),
        InHand::Stamp { along: 0.0 },
        InHand::Stamp { along: 1.0 },
    ]
}

/// An application with the Smooth brush at [`SMOOTH`] and [`SMOOTH_RADIUS`]
/// and Draw in hand again at [`RADIUS`], a brush small enough for a row of
/// stamps to be laid along [`across`], as it opens otherwise.
pub(super) fn opened() -> Hani {
    let mut app = app_of_its_own();
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Smooth)));
    update(&mut app, Message::Brush(BrushMessage::Strength(SMOOTH)));
    update(&mut app, Message::Brush(BrushMessage::Radius(SMOOTH_RADIUS)));
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
    update(&mut app, Message::Brush(BrushMessage::Radius(RADIUS)));
    app
}

/// The brush's radius, in millimetres: a row's (`app/rows/tests.rs`), and
/// so the size of every part, cable and row first taken up.
const RADIUS: f32 = 1.0;

/// The Smooth brush's own radius, set apart from [`RADIUS`] so that a
/// smoothing at the one is told from a smoothing at the other.
const SMOOTH_RADIUS: f32 = 2.0;

/// The radius Shift smooths at over `what` (issue 446, as the maintainer
/// decided it on 2026-12-20: "Radius coming over is fine"): the size of the
/// tool in hand where it has one, as a part, a cable and a row of stamps
/// have; the Smooth brush's own where it has none, as a single stamp has
/// not: its size is its picture's.
fn shift_radius(what: InHand) -> f32 {
    match what {
        InHand::Stamp { along: 0.0 } => SMOOTH_RADIUS,
        InHand::Insert(_) | InHand::Stamp { .. } => RADIUS,
    }
}

fn take_up(app: &mut Hani, what: InHand) {
    match what {
        InHand::Insert(insert) => {
            update(app, Message::Add(AddMessage::Chosen(Some(insert))));
            assert_eq!(app.inserts.what, Some(insert), "{what:?} was not taken up: {}", app.status);
        }
        InHand::Stamp { along } => {
            update(app, Message::Studio(StudioMessage::StampToggled(true)));
            update(app, Message::Studio(StudioMessage::StampAlongChanged(along)));
            assert!(app.stamping(), "the stamp was not taken up");
        }
    }
}

pub(super) fn keys(app: &mut Hani, shift: bool) {
    update(app, Message::Pointer(PointerEvent::Modifiers { shift, control: false, alt: false }));
}

/// The stroke of every case: across the middle of the ball, in moves a
/// frame apart.
pub(super) fn across() -> Vec<[f32; 2]> {
    line(CENTRE, [CENTRE[0] + 60.0, CENTRE[1] + 10.0], 8)
}

/// The same stroke laid with the Smooth brush itself in hand, at the size
/// Shift smooths at over a part or a cable.
fn smoothed_by_the_brush() -> Hani {
    smoothed_as(Way::default(), RADIUS)
}

/// How a stroke is laid: its moves handled `per_frame` to a frame, and
/// with the mirror across X or not.
#[derive(Debug, Clone, Copy)]
struct Way {
    per_frame: usize,
    mirrored: bool,
}

impl Default for Way {
    fn default() -> Self {
        Self { per_frame: 1, mirrored: false }
    }
}

/// Every way a case is laid: as the window gives moves, several moves to a
/// frame (`Hani::batching`), and mirrored.
const WAYS: [Way; 3] = [
    Way { per_frame: 1, mirrored: false },
    Way { per_frame: 3, mirrored: false },
    Way { per_frame: 1, mirrored: true },
];

fn mirror(app: &mut Hani, way: Way) {
    if way.mirrored {
        update(app, Message::SymmetryAxisToggled(hani_core::MirrorAxis::X));
    }
}

/// The stroke laid `way` with the Smooth brush itself in hand, at
/// `radius`.
fn smoothed_as(way: Way, radius: f32) -> Hani {
    let mut app = opened();
    mirror(&mut app, way);
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Smooth)));
    update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
    assert_eq!(app.brush.strength, SMOOTH);
    assert_eq!(app.brush.radius, radius);
    drag(&mut app, &across(), way.per_frame);
    app
}

/// The stroke laid `way` by the Smooth brush itself, at each radius
/// [`shift_radius`] gives.
struct ByTheBrush {
    at_the_tools: Hani,
    at_smooths_own: Hani,
}

impl ByTheBrush {
    fn laid(way: Way) -> Self {
        Self {
            at_the_tools: smoothed_as(way, RADIUS),
            at_smooths_own: smoothed_as(way, SMOOTH_RADIUS),
        }
    }

    /// What a Shift drag over `what` is to give.
    fn over(&self, what: InHand) -> &Hani {
        if shift_radius(what) == SMOOTH_RADIUS { &self.at_smooths_own } else { &self.at_the_tools }
    }
}

/// For each insert and the stamp: Shift held, a drag on the ball smooths it
/// as the Smooth brush does at its own strength, adds no body and sets
/// nothing down, and is one undo, which takes away the smoothing.
///
/// Laid as the window gives moves, several to a frame, and mirrored.
#[test]
fn shift_over_every_insert_and_the_stamp_smooths_at_smooths_own_strength() {
    for way in WAYS {
        let by_the_brush = ByTheBrush::laid(way);
        for what in every_kind(&opened()) {
            let by_the_brush = by_the_brush.over(what);
            let what = (what, way);
            let mut app = opened();
            mirror(&mut app, way);
            take_up(&mut app, what.0);
            let (nodes, entries) = (app.doc.node_count(), app.history.stats().undo_entries);
            let fresh = digest(&app);
            keys(&mut app, true);
            let brush = app.effective_brush();
            assert_eq!(brush.radius, shift_radius(what.0), "{what:?}: another radius");
            assert_eq!(brush.strength, SMOOTH, "{what:?}: another strength");
            drag(&mut app, &across(), way.per_frame);
            keys(&mut app, false);
            assert_ne!(digest(&app), fresh, "{what:?}: Shift and a drag smoothed nothing");
            assert!(same_field(&app, by_the_brush), "{what:?}: not the Smooth brush at its own");
            assert_eq!(app.doc.node_count(), nodes, "{what:?}: something was added");
            assert!(app.waiting_shape().is_none(), "{what:?}: a shape was placed");
            assert_eq!(app.history.stats().undo_entries, entries + 1, "{what:?}: not one entry");
            update(&mut app, Message::Undo);
            assert_eq!(digest(&app), fresh, "{what:?}: the undo did not take the smoothing away");
            assert_eq!(app.doc.node_count(), nodes, "{what:?}: the undo took away a body");
        }
    }
}

/// Without Shift the same drag sets the insert or the stamp down as before:
/// a field that is not the smoothing's, or for an insert brush with no
/// model in it, nothing.
#[test]
fn without_shift_the_same_drag_sets_it_down() {
    let by_the_brush = smoothed_by_the_brush();
    for what in every_kind(&opened()) {
        let mut app = opened();
        take_up(&mut app, what);
        let fresh = digest(&app);
        drag(&mut app, &across(), 1);
        app.finish_placed();
        let untouched = digest(&app) == fresh;
        if matches!(what, InHand::Insert(Insert::Nothing)) {
            assert!(untouched, "an insert brush with no model set something down");
        } else {
            assert!(!untouched, "{what:?}: nothing was set down");
            assert!(!same_field(&app, &by_the_brush), "{what:?}: smoothed with no key held");
        }
    }
}

/// With Ctrl what is set down cuts, whatever brush is under it: also one
/// with no opposite of its own (issue 440).
///
/// Before it the direction asked the brush alone, and with Smooth, Flatten
/// or Move under it a part was added with Ctrl held as without.
#[test]
fn ctrl_cuts_with_what_is_set_down_whatever_brush_is_under_it() {
    for kind in [BrushKind::Draw, BrushKind::Smooth, BrushKind::Flatten, BrushKind::Move] {
        for what in every_kind(&opened()) {
            // Stamp is greyed under Move.
            if matches!((kind, what), (BrushKind::Move, InHand::Stamp { .. })) {
                continue;
            }
            let mut app = opened();
            update(&mut app, Message::Brush(BrushMessage::Kind(kind)));
            take_up(&mut app, what);
            let control = |control| PointerEvent::Modifiers { shift: false, control, alt: false };
            assert_eq!(app.stroke_direction(), BrushDirection::Add, "{what:?} over {kind:?}");
            update(&mut app, Message::Pointer(control(true)));
            assert_eq!(app.stroke_direction(), BrushDirection::Subtract, "{what:?} over {kind:?}");
        }
    }
    // And the clay goes: a ball set down in the middle of the model.
    let mut app = opened();
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Smooth)));
    take_up(&mut app, InHand::Insert(Insert::Shape(Form::Ball)));
    let before = crate::app::test_support::solid_voxels(&app);
    let held = PointerEvent::Modifiers { shift: false, control: true, alt: false };
    update(&mut app, Message::Pointer(held));
    drag(&mut app, &across(), 1);
    app.finish_placed();
    assert!(crate::app::test_support::solid_voxels(&app) < before, "nothing was cut");
}

/// Shift with Ctrl is Shift: a smoothing has no opposite, whatever brush or
/// part it is held over, and its ring does not go red (issue 440).
#[test]
fn shift_with_ctrl_smooths_as_shift_does() {
    let stroked = |control: bool| {
        let mut app = opened();
        let held = PointerEvent::Modifiers { shift: true, control, alt: false };
        update(&mut app, Message::Pointer(held));
        assert_eq!(app.stroke_direction(), BrushDirection::Add, "Ctrl {control}");
        drag(&mut app, &across(), 1);
        app
    };
    let fresh = digest(&opened());
    let (with, without) = (stroked(true), stroked(false));
    assert_ne!(digest(&with), fresh, "Shift with Ctrl smoothed nothing");
    assert!(same_field(&with, &without));
}

/// While Shift is held over an insert or the stamp, what is in hand is the
/// Smooth brush on every surface that asks (`Hani::tool_in_hand`), with
/// Smooth's name and no prompt of the thing in hand; let go, they come
/// back. In Transform's Place a part in hand is a part whatever is held.
#[test]
fn while_shift_is_held_the_hand_is_smooths() {
    for what in every_kind(&opened()) {
        let mut app = opened();
        take_up(&mut app, what);
        let (in_hand, prompt) = (app.tool_in_hand(), app.prompt());
        assert_ne!(in_hand, ToolInHand::Field { laid: false }, "{what:?}");
        keys(&mut app, true);
        assert_eq!(app.tool_in_hand(), ToolInHand::Field { laid: false }, "{what:?}");
        assert_eq!(app.live_tool_label(), "SMOOTH", "{what:?}");
        assert_eq!(app.prompt(), None, "{what:?}: the prompt of the thing in hand stayed");
        keys(&mut app, false);
        assert_eq!(app.tool_in_hand(), in_hand, "{what:?}");
        assert_eq!(app.prompt(), prompt, "{what:?}");
    }
    let mut app = opened();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    take_up(&mut app, InHand::Insert(Insert::Shape(Form::Ball)));
    keys(&mut app, true);
    assert_eq!(app.tool_in_hand(), ToolInHand::Shape, "Shift changed Place");
}

/// The pen's button set to smooth does over an insert what Shift does.
#[test]
fn the_pens_smooth_button_smooths_over_an_insert() {
    let by_the_brush = smoothed_by_the_brush();
    let mut app = opened();
    update(
        &mut app,
        Message::PenButton(PenButtonMessage::Set(PenButton::Upper, PenAction::Smooth)),
    );
    take_up(&mut app, InHand::Insert(Insert::Shape(Form::Ball)));
    let nodes = app.doc.node_count();
    update(
        &mut app,
        Message::PenButton(PenButtonMessage::Pressed(PenButton::Upper, crate::pen::PenPress::Down)),
    );
    drag(&mut app, &across(), 1);
    update(
        &mut app,
        Message::PenButton(PenButtonMessage::Pressed(PenButton::Upper, crate::pen::PenPress::Up)),
    );
    assert!(same_field(&app, &by_the_brush), "the pen's button did not smooth over the insert");
    assert_eq!(app.doc.node_count(), nodes);
    assert!(app.waiting_shape().is_none());
}

/// A drag is what it began as. Shift going down in the middle of an
/// insert's drag does not make it a smoothing: the insert is set down whole,
/// as with no key held. Shift let go in the middle of a smoothing does not
/// set the insert down: the field is the Smooth brush's.
#[test]
fn a_drag_is_what_it_began_as() {
    let by_the_brush = ByTheBrush::laid(Way::default());
    let points = across();
    let (first, rest) = points.split_at(3);
    for what in every_kind(&opened()) {
        let by_the_brush = by_the_brush.over(what);
        let mut set_down = opened();
        take_up(&mut set_down, what);
        drag(&mut set_down, &points, 1);
        set_down.finish_placed();

        // Shift down after the press.
        let mut late = opened();
        take_up(&mut late, what);
        let nodes = late.doc.node_count();
        lay(&mut late, first, rest, true);
        late.finish_placed();
        keys(&mut late, false);
        assert!(same_field(&late, &set_down), "{what:?}: Shift down mid-drag changed what it set");
        assert_eq!(late.doc.node_count(), nodes, "{what:?}");

        // Shift let go after the press.
        let mut early = opened();
        take_up(&mut early, what);
        let entries = early.history.stats().undo_entries;
        keys(&mut early, true);
        lay(&mut early, first, rest, false);
        assert!(
            same_field(&early, by_the_brush),
            "{what:?}: Shift let go mid-drag, and the field is not the Smooth brush's"
        );
        assert_eq!(early.doc.node_count(), nodes, "{what:?}: Shift let go mid-drag added a body");
        assert!(early.waiting_shape().is_none(), "{what:?}: a shape was placed");
        assert_eq!(early.history.stats().undo_entries, entries + 1, "{what:?}: not one entry");
    }
}

/// A drag through `first` and then `rest`, as `row_tests::drag` lays one,
/// with Shift set to `shift` between the two.
fn lay(app: &mut Hani, first: &[[f32; 2]], rest: &[[f32; 2]], shift: bool) {
    lay_then(app, first, rest, 1, |app| keys(app, shift));
}

/// A drag through `first` and then `rest`, as `row_tests::drag` lays one
/// with `per_frame` moves between two frames, with `midway` done between
/// the two, its button down. The frames are counted through `midway`, so
/// it can come between two moves of one frame.
pub(super) fn lay_then(
    app: &mut Hani,
    first: &[[f32; 2]],
    rest: &[[f32; 2]],
    per_frame: usize,
    midway: impl FnOnce(&mut Hani),
) {
    let moved = |to: [f32; 2]| {
        Message::Pointer(PointerEvent::Moved {
            position: iced::Vector::new(to[0], to[1]),
            size: super::super::test_support::SIZE,
        })
    };
    let (press, between) = first.split_first().expect("a press");
    update(app, moved(*press));
    update(app, Message::Frame);
    update(
        app,
        Message::Pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: iced::Vector::new(press[0], press[1]),
            size: super::super::test_support::SIZE,
        }),
    );
    update(app, Message::Frame);
    let per_frame = per_frame.max(1);
    let mut moves = 0;
    let mut move_to = |app: &mut Hani, to: [f32; 2]| {
        update(app, moved(to));
        moves += 1;
        if moves % per_frame == 0 {
            update(app, Message::Frame);
        }
    };
    for to in between {
        move_to(app, *to);
    }
    midway(app);
    for to in rest {
        move_to(app, *to);
    }
    if moves % per_frame != 0 {
        update(app, Message::Frame);
    }
    update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    for _ in 0..4 {
        update(app, Message::Frame);
    }
}

/// How an insert's drag is ended without its button coming up.
#[derive(Debug, Clone, Copy)]
enum Abandoned {
    /// A second button pressed during the drag takes it, as an orbit.
    BySecondButton,
    /// The workspace changed during the drag, and back.
    ByWorkspace,
}

/// An insert's drag ended `how`, and then Shift and a drag: the drag given
/// up sets nothing down and leaves no preview, and the Shift drag only
/// smooths, one undo entry that one undo takes away (the review of pull
/// request 573). Before, the press was kept, and the smoothing's release
/// set the shape down where the drag given up had left it and dropped the
/// smoothing's record for undo.
fn a_drag_given_up_sets_nothing_down(how: Abandoned) {
    let by_the_brush = smoothed_by_the_brush();
    let points = line(CENTRE, [CENTRE[0] + 40.0, CENTRE[1]], 4);
    let kinds = every_kind(&opened())
        .into_iter()
        .filter(|what| matches!(what, InHand::Insert(insert) if *insert != Insert::Nothing));
    for what in kinds {
        let mut app = opened();
        take_up(&mut app, what);
        let (nodes, entries, fresh) =
            (app.doc.node_count(), app.history.stats().undo_entries, digest(&app));
        // The drag, ended before its button comes up.
        held(&mut app, &points, 1);
        match how {
            Abandoned::BySecondButton => {
                let at = iced::Vector::new(points[4][0], points[4][1]);
                let size = super::super::test_support::SIZE;
                for event in [
                    PointerEvent::Pressed { button: PointerButton::Right, position: at, size },
                    PointerEvent::Released { button: PointerButton::Right },
                    PointerEvent::Released { button: PointerButton::Left },
                ] {
                    update(&mut app, Message::Pointer(event));
                }
            }
            Abandoned::ByWorkspace => {
                update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
                let event = PointerEvent::Released { button: PointerButton::Left };
                update(&mut app, Message::Pointer(event));
                update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
            }
        }
        for _ in 0..4 {
            update(&mut app, Message::Frame);
        }
        assert!(app.inserts.press.is_none(), "{what:?}, {how:?}: the press was kept");
        assert!(app.inserts.preview.is_empty(), "{what:?}, {how:?}: the preview stayed");
        assert_eq!(digest(&app), fresh, "{what:?}, {how:?}: the drag given up set something down");
        assert_eq!(app.doc.node_count(), nodes, "{what:?}, {how:?}: a body was added");

        keys(&mut app, true);
        drag(&mut app, &across(), 1);
        keys(&mut app, false);
        assert!(same_field(&app, &by_the_brush), "{what:?}, {how:?}: not the Smooth brush's");
        assert_eq!(app.doc.node_count(), nodes, "{what:?}, {how:?}: the Shift drag added a body");
        assert!(app.waiting_shape().is_none(), "{what:?}, {how:?}: a shape was placed");
        assert_eq!(
            app.history.stats().undo_entries,
            entries + 1,
            "{what:?}, {how:?}: not one entry"
        );
        update(&mut app, Message::Undo);
        assert_eq!(digest(&app), fresh, "{what:?}, {how:?}: one undo is not back to the bit");
    }
}

#[test]
fn a_drag_taken_by_a_second_button_sets_nothing_down() {
    a_drag_given_up_sets_nothing_down(Abandoned::BySecondButton);
}

#[test]
fn a_drag_ended_by_a_change_of_workspace_sets_nothing_down() {
    a_drag_given_up_sets_nothing_down(Abandoned::ByWorkspace);
}

/// Shift over a part in hand changes the bar, the ring, the prompt and the
/// preview, and not the Tool tab: that stays the tool in hand's, as Draw's
/// stays Draw's under Shift. A panel that changed its whole layout for a
/// key held a moment would be worse than one that stays (the lead's
/// default on the review of pull request 573, for the maintainer to flip).
#[test]
fn under_shift_the_tool_tab_stays_the_tool_in_hands() {
    for insert in [None, Some(Insert::Shape(Form::Ball)), Some(Insert::Laid)] {
        let mut app = opened();
        if let Some(insert) = insert {
            take_up(&mut app, InHand::Insert(insert));
        }
        let tab = |app: &Hani| {
            (
                app.holding_a_part(),
                app.brush_docked(),
                app.live_brush_name(),
                app.tool_tab(Workspace::Sculpt).len(),
            )
        };
        let without = tab(&app);
        keys(&mut app, true);
        assert_eq!(app.live_tool_label(), "SMOOTH", "{insert:?}: the bar did not give way");
        assert_eq!(tab(&app), without, "{insert:?}: the Tool tab changed under Shift");
    }
}

/// An insert's drag ended by a road that leaves its press behind, and then
/// a Shift drag: the smoothing does not draw the preview left behind, sets
/// nothing down, lets go of the press, and is one undo entry that one undo
/// takes away (the re-check of pull request 573). Before, the smoothing's
/// release set the old shape down and dropped its own record for undo.
fn a_smoothing_sets_down_nothing_left_behind(road: &str, ends: fn(&mut Hani)) {
    let points = line(CENTRE, [CENTRE[0] + 40.0, CENTRE[1]], 4);
    let ball = Insert::Shape(Form::Ball);
    let mut app = opened();
    take_up(&mut app, InHand::Insert(ball));
    held(&mut app, &points, 1);
    ends(&mut app);
    if app.inserts.what != Some(ball) {
        take_up(&mut app, InHand::Insert(ball));
    }
    for _ in 0..4 {
        update(&mut app, Message::Frame);
    }
    let (nodes, entries, before) =
        (app.doc.node_count(), app.history.stats().undo_entries, digest(&app));

    keys(&mut app, true);
    held(&mut app, &across(), 1);
    assert!(app.inserts.preview.is_empty(), "{road}: the preview left behind was drawn");
    update(&mut app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    for _ in 0..4 {
        update(&mut app, Message::Frame);
    }
    keys(&mut app, false);
    assert_ne!(digest(&app), before, "{road}: the Shift drag smoothed nothing");
    assert_eq!(app.doc.node_count(), nodes, "{road}: the Shift drag set a body down");
    assert!(app.waiting_shape().is_none(), "{road}: a shape was placed");
    assert!(app.inserts.press.is_none(), "{road}: the press left behind was kept");
    assert_eq!(app.history.stats().undo_entries, entries + 1, "{road}: not one entry");
    update(&mut app, Message::Undo);
    assert_eq!(digest(&app), before, "{road}: one undo is not back to the bit");
}

/// A number key mid-drag takes up a library brush; let go, and the Ball
/// taken up again.
#[test]
fn a_smoothing_after_a_number_key_mid_drag_sets_nothing_down() {
    a_smoothing_sets_down_nothing_left_behind("a number key", |app| {
        update(app, Message::Keys(KeysMessage::Library(1)));
        update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    });
}

/// A new sculpt mid-drag: the old document's Ball is not set down in the
/// new one.
#[test]
fn a_smoothing_after_a_new_sculpt_mid_drag_sets_nothing_down() {
    a_smoothing_sets_down_nothing_left_behind("a new sculpt", |app| {
        update(app, Message::Document(DocumentMessage::NewSculpt));
        update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    });
}

/// Where this pull request's rule meets issue 446's: what Shift smooths
/// over, and at what size. A cable at a thickness of its own is smoothed
/// over at that thickness; a Ball, whose size is the brush's, at the
/// brush's; a single stamp, which has no size but its picture's, at the
/// Smooth brush's own. The size is asked of the tool in hand Shift aside
/// (`Hani::tool_in_hand_shift_aside`): asked of the tool in hand, which
/// under Shift is Smooth's and reads a radius, the stamp would smooth at
/// the brush's size (issue 590; before it, that road never returned: the
/// tool in hand asked the brush whether it levels, and the brush asked
/// the tool in hand for its radius).
#[test]
fn shift_smooths_at_the_size_of_the_tool_in_hand_where_it_has_one() {
    const CABLE: f32 = 1.5;
    let cases = [
        (InHand::Insert(Insert::Laid), Some(CABLE), CABLE),
        (InHand::Insert(Insert::Shape(Form::Ball)), None, RADIUS),
        (InHand::Stamp { along: 0.0 }, None, SMOOTH_RADIUS),
    ];
    for (what, own, smooths_at) in cases {
        let mut app = opened();
        take_up(&mut app, what);
        if let Some(own) = own {
            update(&mut app, Message::Brush(BrushMessage::Radius(own)));
        }
        let size = app.brush.radius;
        keys(&mut app, true);
        assert_eq!(app.tool_in_hand(), ToolInHand::Field { laid: false }, "{what:?}");
        assert_eq!(app.effective_brush().radius, smooths_at, "{what:?}: Shift's size");
        drag(&mut app, &across(), 1);
        keys(&mut app, false);
        assert_eq!(app.brush.radius, size, "{what:?}: the tool's own size moved");
        assert!(
            same_field(&app, &smoothed_as(Way::default(), smooths_at)),
            "{what:?}: not the Smooth brush at {smooths_at} mm"
        );
    }
}
