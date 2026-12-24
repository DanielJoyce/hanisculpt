// SPDX-License-Identifier: AGPL-3.0-only

//! A brush's stroke along a sketched line, laid over the frames after it
//! is applied (issue 414; `app/rows.rs`, `app/sketch_stroke.rs`), driven by
//! the application's messages.
//!
//! * A frame at a time it is the stroke it is laid whole, to the bit, for
//!   every brush, and one undo entry, made when the last of it is laid.
//! * The status line says it is being laid for as long as it is.
//! * What reads or changes the body finds it finished.
//! * What the hand does meanwhile is not in it.
//!
//! None of them asks the clock: a frame of no time is out of time after the
//! first thing it lays, whatever the machine.

use super::rows::LAYING;
use super::sketch_stroke::stroke_pixels;
use super::sketch_stroke_tests::{
    SETUPS, Setup, across, changed, modifiers, moved, pressed, released, set_up, vector,
};
use super::test_support::{SIZE, body_bytes, update};
use super::*;
use crate::message::{PaintTouch, Workspace};
use crate::sketch::Shape;
use std::time::Duration;

/// Draw a Line across the ball and let it go, which applies it.
fn line_applied(app: &mut Hani) {
    part_of_a_line_applied(app, 1.0);
}

/// The same with a line that goes only so much of the way across.
fn part_of_a_line_applied(app: &mut Hani, share: f32) {
    let (from, to) = across(app);
    pressed(app, from);
    moved(app, from.lerp(to, share));
    released(app);
}

/// A Line just applied, with no time in a frame: all but the first of it
/// is owed.
fn owing(setup: Setup) -> Hani {
    let mut app = set_up(setup, Some(Shape::Line));
    app.studio.rows.budget = Some(Duration::ZERO);
    line_applied(&mut app);
    assert!(app.rows_owed(), "{setup:?}: the whole line was laid as it was applied");
    app
}

/// The same line laid with all the time there is.
fn whole(setup: Setup) -> Hani {
    let mut app = set_up(setup, Some(Shape::Line));
    line_applied(&mut app);
    assert!(!app.rows_owed(), "{setup:?}: something is owed with no limit of time");
    app
}

fn frames_until_laid(app: &mut Hani) -> usize {
    let mut frames = 0;
    while app.rows_owed() {
        update(app, Message::Frame);
        frames += 1;
        assert!(frames < 1000, "the line was never laid");
    }
    frames
}

/// **A line is laid by the frames after Apply, and is the stroke it is
/// laid whole**: for every setup, a hand's frame of moves to a frame of no
/// time, the field, the paint and the mask to the bit, one undo entry when
/// the last is laid and none before, and the status line saying so until
/// then. Smooth among them: what a frame of the window has time for is not
/// in the stroke.
///
/// Over a second in the dev profile (3.5 s on an i7-10850H): seven setups,
/// each a line laid twice on a ball of its own.
#[test]
fn a_line_is_laid_over_the_frames_after_it_and_is_the_same_stroke() {
    for setup in SETUPS {
        let before = body_bytes(&set_up(setup, None));
        let mut app = owing(setup);
        let entries = app.history.stats().undo_entries;
        assert!(app.drag.is_none(), "{setup:?}: a drag is held");
        assert!(app.stroke_under_way(), "{setup:?}: the stroke is taken for over");
        assert_eq!(app.status_shown(), (LAYING, false), "{setup:?}: nothing says it is laid");
        update(&mut app, Message::Frame);
        assert!(app.rows_owed(), "{setup:?}: the next frame laid all the rest");
        assert_eq!(app.history.stats().undo_entries, entries, "{setup:?}: an entry too soon");

        let frames = 1 + frames_until_laid(&mut app);
        if !matches!(setup, Setup::Row) {
            let (from, to) = across(&app);
            let moves = stroke_pixels(&[from, to], false).len() - 1;
            // One group at Apply, which is the first frame's work, and one
            // in each frame after that.
            assert_eq!(frames, moves.div_ceil(4), "{setup:?}: {moves} moves");
        }
        assert_ne!(app.status_shown().0, LAYING, "{setup:?}: said to be laid when it is");
        assert_eq!(app.history.stats().undo_entries, entries + 1, "{setup:?}: one undo entry");
        let laid = body_bytes(&app);
        assert!(changed(setup, &before, &laid), "{setup:?}: nothing was laid");
        assert!(laid == body_bytes(&whole(setup)), "{setup:?}: not the stroke laid whole");
    }
}

/// **A sponge's line, whose stamps wait for the shape read in the
/// background, is laid by the frames too**, and is the line laid whole. A
/// quarter of the line, since a sponge's stamps are dear in the dev profile.
#[test]
fn a_line_of_a_sponge_waits_for_the_shape_and_is_the_same_stroke() {
    use hani_core::paint::ball::set_relief_in_background;
    let sponge = || {
        let mut app = set_up(Setup::Paint, Some(Shape::Line));
        update(&mut app, Message::PaintTouchChosen(PaintTouch::Sponge));
        app
    };
    let mut reference = sponge();
    let before = body_bytes(&reference);
    part_of_a_line_applied(&mut reference, 0.25);
    let reference = body_bytes(&reference);
    assert_ne!(reference.paint, before.paint, "nothing was laid");

    let mut app = sponge();
    let entries = app.history.stats().undo_entries;
    app.studio.rows.budget = Some(Duration::ZERO);
    set_relief_in_background(true);
    part_of_a_line_applied(&mut app, 0.25);
    assert!(app.rows_owed(), "the whole line was laid as it was applied");
    frames_until_laid(&mut app);
    // An action finishes what still waits for the shape.
    app.finish_waiting_stamps();
    assert!(body_bytes(&app) == reference, "not the stroke laid whole");
    assert_eq!(app.history.stats().undo_entries, entries + 1, "not one undo entry");

    // And one in the middle of the line finds both laid.
    let mut app = sponge();
    app.studio.rows.budget = Some(Duration::ZERO);
    part_of_a_line_applied(&mut app, 0.25);
    update(&mut app, Message::BrushRadiusChanged(2.0));
    set_relief_in_background(false);
    assert!(app.painting.waiting.is_empty(), "stamps wait for the shape after an action");
    assert!(body_bytes(&app) == reference, "an action found part of the line");
    assert_eq!(app.history.stats().undo_entries, entries + 1, "an action found no entry");
}

/// However many groups of a line one message lays, the bricks they changed
/// are meshed once, and not once a group.
#[test]
fn a_line_laid_at_once_is_meshed_once() {
    let mut app = set_up(Setup::Brush, Some(Shape::Line));
    // The new document's own meshing is counted in the frame before.
    update(&mut app, Message::Frame);
    line_applied(&mut app);
    update(&mut app, Message::Frame);
    let meshed = app.phases.last().meshed as usize;
    update(&mut app, Message::Undo);
    let changed = app.perf.dirty_bricks;
    assert!(changed > 0, "the undo meshed nothing");
    // The press is meshed by itself.
    assert!(meshed <= 2 * changed, "{meshed} bricks meshed where {changed} changed");
}

/// **What reads or changes the body finds the stroke finished**: each of
/// these in the middle of one leaves nothing owed, and the whole of the
/// stroke in the body as an entry of its own. An undo then takes the whole
/// of it back.
#[test]
fn what_reads_the_body_finds_the_line_laid_whole() {
    let before = body_bytes(&set_up(Setup::Brush, None));
    let reference = body_bytes(&whole(Setup::Brush));
    let folder = hani_core::testing::Scratch::new("a-line-saved");
    let path = folder.join("line.hani");

    let mut app = owing(Setup::Brush);
    update(&mut app, Message::Undo);
    assert!(!app.rows_owed(), "undo: something is still owed");
    assert!(body_bytes(&app) == before, "undo: part of the line is left");
    update(&mut app, Message::Redo);
    assert!(body_bytes(&app) == reference, "undo: it was not the whole line");

    let (middle, _) = super::sketch_stroke_tests::ball(&app);
    let does: [(&str, Message); 6] = [
        ("save", Message::SaveChosen(Some(path.clone()))),
        ("workspace", Message::WorkspaceChosen(Workspace::Paint)),
        ("a number", Message::BrushStrengthChanged(0.9)),
        ("a brush", Message::BrushKindChanged(hani_core::BrushKind::Inflate)),
        ("a new document", Message::NewSculpt),
        (
            "a press",
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Right,
                position: vector(middle),
                size: SIZE,
            }),
        ),
    ];
    for (case, message) in does {
        let mut app = owing(Setup::Brush);
        let entries = app.history.stats().undo_entries;
        update(&mut app, message);
        let _ = app.settle_saves();
        assert!(!app.rows_owed(), "{case}: something is still owed");
        assert!(body_bytes(&app) == reference, "{case}: the line was cut short");
        assert_eq!(app.history.stats().undo_entries, entries + 1, "{case}: not one undo entry");
    }
    let mut opened = super::test_support::app();
    update(&mut opened, Message::OpenChosen(Some(path)));
    assert!(body_bytes(&opened).field == reference.field, "the file holds part of the line");
}

/// So does what comes by another road than a message: a press a finger
/// held still makes on a frame, and the end of every gesture, before a
/// document is left or the window closed.
#[test]
fn a_press_on_a_frame_and_a_close_find_the_line_laid_whole() {
    let reference = body_bytes(&whole(Setup::Brush));
    for press in [true, false] {
        let mut app = owing(Setup::Brush);
        let entries = app.history.stats().undo_entries;
        if press {
            // Off the model, where it turns the view and lays nothing.
            let position = vector(Vec2::splat(2.0));
            let button = PointerButton::Right;
            app.on_pointer(PointerEvent::Pressed { button, position, size: SIZE });
        } else {
            drop(app.end_gestures());
        }
        assert!(!app.rows_owed(), "press {press}: something is still owed");
        assert!(body_bytes(&app) == reference, "press {press}: the line was cut short");
        assert_eq!(app.history.stats().undo_entries, entries + 1, "press {press}: no entry");
    }
}

/// The brush's size changed by moving the pointer, which is a move and lets
/// what is owed wait, does not change the size of what is left of the line.
#[test]
fn the_brush_sized_by_a_move_leaves_the_line_as_it_was_applied() {
    let reference = body_bytes(&whole(Setup::Brush));
    let mut app = owing(Setup::Brush);
    let radius = app.brush.radius;
    // The key held that sizes the brush, without the message that begins
    // it, which finishes the line by itself.
    app.sizing_started(SizingTarget::Radius);
    assert!(app.rows_owed(), "the fixture owes nothing");
    let at = app.cursor.expect("no pointer");
    // Two moves in a frame: the first lays the rest, and only the last of a
    // frame's moves may mesh.
    moved(&mut app, at + Vec2::new(40.0, 0.0));
    moved(&mut app, at + Vec2::new(50.0, 0.0));
    update(&mut app, Message::Frame);
    assert_ne!(app.brush.radius, radius, "the move sized nothing");
    let mut unmeshed = Vec::new();
    app.doc.take_dirty(&mut unmeshed);
    assert!(unmeshed.is_empty(), "{} bricks were laid on and not meshed", unmeshed.len());
    frames_until_laid(&mut app);
    assert!(body_bytes(&app) == reference, "the line was laid with another brush");
}

/// **What the hand does while a line is laid is not in it**: the view
/// turned by the puck, Shift held, a pen's pressure and lean, the lead, the
/// window made smaller. And each is as the hand left it between the frames.
#[test]
fn a_line_is_laid_as_it_was_applied_whatever_the_hand_does() {
    let reference = body_bytes(&whole(Setup::Brush));
    let mut app = owing(Setup::Brush);
    app.camera.yaw += 0.7;
    app.publish_camera();
    app.viewport_size = Vec2::new(500.0, 400.0);
    app.studio.lazy_px = 30.0;
    app.pressure_enabled = true;
    app.tilt_enabled = true;
    app.tablet.feed(crate::tablet::PenState {
        in_proximity: true,
        pressure: 0.3,
        eraser: false,
        tilt: Vec2::new(0.5, 0.45),
    });
    modifiers(&mut app, true, false);
    let yaw = app.camera.yaw;
    update(&mut app, Message::Frame);
    assert!(app.rows_owed(), "nothing was left to lay under the hand");
    assert_eq!(app.camera.yaw, yaw, "the view went back to the line's");
    assert_eq!(app.viewport_size, Vec2::new(500.0, 400.0), "the window's size was put back");
    assert_eq!(app.studio.lazy_px, 30.0, "the lead was left off");
    assert!(app.pressure_enabled && app.tilt_enabled, "the pressure or the lean was left off");
    assert!(app.drag.is_none(), "the line's drag was left held");
    frames_until_laid(&mut app);
    assert!(body_bytes(&app) == reference, "what the hand did is in the line");
}

/// **The ring is on the surface the line left**, under a pointer that has
/// not moved since the line was let go.
#[test]
fn the_ring_is_on_the_surface_as_the_line_left_it() {
    let mut app = owing(Setup::Brush);
    let at = app.cursor.expect("no pointer");
    let early = app.hover.expect("no ring while the line is laid");
    frames_until_laid(&mut app);
    let under = app.surface_under(at).expect("nothing under the pointer");
    let hover = app.hover.expect("no ring under the pointer");
    assert!(early.distance(under) > 1.0e-3, "the line laid nothing under the pointer");
    assert!(hover.distance(under) < 1.0e-3, "the ring is at {hover}, the pointer over {under}");
}

/// **A line of paint still being laid is laid whole before LAYERS changes
/// anything** (issue 684): its button is up, so the panel is not refused,
/// and the layer chosen is chosen after the last of it. One undo puts back
/// the paint of the layer it was drawn on.
#[test]
fn a_layer_chosen_as_a_line_is_laid_finds_it_whole() {
    use crate::message::LayersMessage;
    let layered = |app: &Hani| {
        let volume = app.doc.active_volume();
        let fields = volume.layer_fields();
        let cells = fields.iter().map(|field| hani_core::testing::painted_cells(volume, field));
        cells.collect::<Vec<_>>()
    };
    let over_two = || {
        let mut app = set_up(Setup::Paint, Some(Shape::Line));
        update(&mut app, Message::Layers(LayersMessage::Added));
        app
    };
    let mut reference = over_two();
    let before = layered(&reference);
    line_applied(&mut reference);
    assert!(!reference.rows_owed());

    let mut app = over_two();
    app.studio.rows.budget = Some(Duration::ZERO);
    line_applied(&mut app);
    assert!(app.rows_owed(), "the whole line was laid as it was applied");
    update(&mut app, Message::Layers(LayersMessage::Chosen(0)));
    assert!(!app.rows_owed(), "something is still owed");
    assert_eq!(app.doc.active_volume().layers().active(), 0, "refused: {}", app.status);
    assert!(layered(&app) == layered(&reference), "not the line laid whole");
    update(&mut app, Message::Undo);
    assert!(layered(&app) == before, "the undo put back other paint");
}
