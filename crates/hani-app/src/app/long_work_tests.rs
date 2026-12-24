// SPDX-License-Identifier: AGPL-3.0-only

//! What may be done while a long work runs beside the window, and what
//! becomes of it (issue 460). Each holds the worker back with a [`Hold`] or
//! waits for its answer by its channel: none sleeps, and none reads a clock.

use std::collections::BTreeMap;

use hani_core::BrickCoord;
use hani_core::paint::layers::Blend;
use hani_core::testing::{assert_same_bytes, mesh_bytes};
use iced::Vector;

use super::super::redraw::Why;
use super::super::test_support::*;
use super::super::{BrushKind, DragKind, Tool};
use super::*;
use crate::message::{
    LayersMessage, MeasureMessage, Message, PaintingMessage, PointerButton, PointerEvent,
    SmoothBodyMessage,
};

/// The voxel the documents here are resampled to: twice their own, which is
/// the least work there is that changes everything.
const COARSER: f32 = 2.0 * super::super::VOXEL_SIZE_MM;

/// Two bodies in one place, the first in hand: a small ball with a stroke, a
/// mask and paint, a copy of it, and another stroke on the first. With
/// entries to undo.
fn two_bodies() -> Hani {
    let mut app = with_ball(6.0);
    app.viewport_size = glam::Vec2::new(SIZE.x, SIZE.y);
    stroke(&mut app, 0.0);
    update(&mut app, Message::BrushKindChanged(BrushKind::Paint));
    update(&mut app, Message::Painting(PaintingMessage::Coated));
    update(&mut app, Message::ToolChanged(Tool::Mask));
    stroke(&mut app, 0.0);
    update(&mut app, Message::ToolChanged(Tool::Sculpt));
    update(&mut app, Message::BrushKindChanged(BrushKind::Draw));
    update(&mut app, Message::BodyDuplicated);
    // The two are in one place, and there a press is the first body's.
    let first = another(&app);
    update(&mut app, Message::BodySelected(first));
    stroke(&mut app, 30.0);
    assert_eq!(app.doc.body_count(), 2, "{}", app.status);
    let all = app.doc.totals();
    assert!(all.mask_dense_bricks > 0 && all.paint_dense_bricks > 0, "{all:?}");
    app
}

fn pointer(app: &mut Hani, event: PointerEvent) {
    update(app, Message::Pointer(event));
}

fn button_down(app: &mut Hani, at: Vector) {
    pointer(app, PointerEvent::Moved { position: at, size: SIZE });
    pointer(app, PointerEvent::Pressed { button: PointerButton::Left, position: at, size: SIZE });
}

fn button_up(app: &mut Hani) {
    pointer(app, PointerEvent::Released { button: PointerButton::Left });
}

/// A press and a release of the brush in hand, `across` from the middle.
fn stroke(app: &mut Hani, across: f32) {
    let before = app.history.revision();
    button_down(app, centre_of_viewport() + Vector::new(across, 0.0));
    button_up(app);
    while app.rows_owed() {
        update(app, Message::Frame);
    }
    assert_ne!(app.history.revision(), before, "the stroke did nothing: {}", app.status);
}

/// The other body than the one in hand.
fn another(app: &Hani) -> NodeId {
    let mut ids = app.doc.bodies().map(|(id, _)| id);
    ids.find(|id| *id != app.doc.active()).expect("two bodies")
}

/// The document as the file of it: every body's field, mask and layers, the
/// rows and the voxel size.
fn in_a_file(app: &Hani) -> Vec<u8> {
    let mut bytes = Vec::new();
    let state = app.project_state();
    hani_core::project::write(&mut bytes, &app.doc, &state).expect("written in memory");
    bytes
}

/// What the renderer has been told to draw since this was last asked: the
/// last mesh of each brick of each body.
fn drawn(app: &Hani) -> BTreeMap<(NodeId, BrickCoord), Vec<u8>> {
    let mut drawn = BTreeMap::new();
    app.shared.drain_pending_for_tests(|body, coord, mesh| {
        drawn.insert((body, coord), mesh_bytes(mesh));
    });
    drawn
}

/// A resample to [`COARSER`] begun, its worker held.
fn resampling(app: &mut Hani) -> Hold {
    let hold = app.long_work.hold_the_next();
    update(app, Message::Resample(COARSER));
    assert!(app.long_work.is_running(), "it was not begun: {}", app.status);
    hold
}

/// Let the worker go, wait for its answer, and send the one frame that takes
/// it.
fn let_it_land(app: &mut Hani, hold: Hold) {
    drop(hold);
    settle_long_work(app);
}

const THROWN_AWAY: &str = "not resampled: the model changed while it was being resampled";

/// The resample beside the window leaves the document the one done in one
/// go leaves (what `Message::Resample` did before issue 460), to the bit:
/// every body, its field, mask and paint, the rows, and every mesh the
/// renderer is given. With a thread and, as in the browser, without; and the
/// status line says the same things in the same order.
#[test]
fn the_document_is_the_one_a_resample_in_one_go_leaves() {
    let mut in_one_go = two_bodies();
    drop(drawn(&in_one_go));
    in_one_go.doc.resample(COARSER);
    in_one_go.rebuild_everything();
    let (file, meshes) = (in_a_file(&in_one_go), drawn(&in_one_go));
    assert!(!meshes.is_empty());

    for threads in [true, false] {
        let mut app = two_bodies();
        app.long_work.threads = threads;
        drop(drawn(&app));
        app.shared.take_pool_reset_for_tests();
        app.unsaved = false;
        let before = in_a_file(&app);
        update(&mut app, Message::Resample(COARSER));
        assert_eq!(app.status, "resampling to 0.500 mm", "threads: {threads}");
        assert_same_bytes(&in_a_file(&app), &before, "the document before it lands");
        settle_long_work(&mut app);
        assert!(app.status.starts_with("resampled to 0.500 mm, "), "{}", app.status);

        assert_same_bytes(&in_a_file(&app), &file, "the document");
        assert!(drawn(&app) == meshes, "the renderer is given other meshes, threads: {threads}");
        assert!(app.shared.take_pool_reset_for_tests(), "the old bricks are still drawn");
        assert!(app.unsaved, "it is not marked to be saved");
        assert!(!app.history.can_undo(), "the history is of another lattice");
    }
}

/// A change to anything the resample was made from, while it runs, and the
/// result is not laid over it: the document is as the change left it, and
/// the status line says so.
#[test]
fn a_change_to_any_body_while_it_runs_throws_the_resample_away() {
    type Change = fn(&mut Hani);
    let changes: [(&str, Change); 11] = [
        ("a stroke", |app| stroke(app, -30.0)),
        ("an undo", |app| update(app, Message::Undo)),
        ("the mask alone", |app| update(app, Message::MaskAllApplied)),
        ("the paint alone", |app| {
            update(app, Message::BrushKindChanged(BrushKind::Paint));
            update(app, Message::Painting(PaintingMessage::Colour([10, 200, 30])));
            update(app, Message::Painting(PaintingMessage::Coated));
        }),
        ("the body not in hand", |app| {
            let active = app.doc.active();
            update(app, Message::BodySelected(another(app)));
            update(app, Message::MaskAllApplied);
            update(app, Message::BodySelected(active));
        }),
        ("a body added", |app| update(app, Message::BodyDuplicated)),
        ("a body deleted", |app| {
            update(app, Message::BodyDeleted);
            assert_eq!(app.doc.body_count(), 1, "{}", app.status);
        }),
        ("the rows in another order", |app| {
            let row = app.doc.nodes()[0].id;
            update(app, Message::BodySelected(row));
            for (over, fraction) in [(0, 0.5), (1, 0.9)] {
                update(app, Message::BodyRowDragged { over, fraction });
            }
            button_up(app);
            assert_eq!(app.doc.nodes()[1].id, row, "the row did not move: {}", app.status);
        }),
        ("the working size", |app| {
            update(app, Message::WorkingSizeTyped("30".into()));
            update(app, Message::WorkingSizeCommitted);
        }),
        // It writes no entry of the history until it is let go.
        ("a mask's slider still held", |app| {
            update(app, Message::MaskAmountChanged(0.6));
            assert!(app.mask_grab.is_some(), "{}", app.status);
        }),
        ("a file opened over it", |app| {
            let folder = Scratch::new("long-work-open");
            let path = folder.join("other.hani");
            let mut other = with_ball(5.0);
            other.save_project(&path);
            app.unsaved = false;
            update(app, Message::OpenChosen(Some(path)));
        }),
    ];
    for (what, change) in changes {
        let mut app = two_bodies();
        let before = in_a_file(&app);
        let hold = resampling(&mut app);
        change(&mut app);
        let changed = in_a_file(&app);
        assert!(changed != before, "{what}: nothing changed: {}", app.status);
        let (voxel, entries) = (app.doc.voxel_size(), app.history.stats());
        let_it_land(&mut app, hold);

        assert_eq!(app.status, THROWN_AWAY, "{what}");
        assert_eq!(app.doc.voxel_size(), voxel, "{what}");
        assert_same_bytes(&in_a_file(&app), &changed, what);
        assert_eq!(app.history.stats(), entries, "{what}: the history went with it");
    }
}

/// An undo that puts a whole stack of layers back puts its paint's counts
/// back with it, and a stroke after it comes to the very counts there were at
/// the press, over other paint. The history says that it is other paint.
#[test]
fn other_paint_that_comes_to_the_same_counts_is_a_change() {
    let mut app = two_bodies();
    update(&mut app, Message::BrushKindChanged(BrushKind::Paint));
    let counts = |app: &Hani| {
        app.doc.bodies().map(|(body, volume)| Content::of(body, volume)).collect::<Vec<_>>()
    };
    update(&mut app, Message::Layers(LayersMessage::Added));
    let added = app.doc.active_volume().layers().active();
    update(&mut app, Message::Layers(LayersMessage::Deleted(added)));
    update(&mut app, Message::Painting(PaintingMessage::Colour([200, 30, 10])));
    stroke(&mut app, 0.0);
    let (at_the_press, was) = (counts(&app), in_a_file(&app));

    let hold = resampling(&mut app);
    for _ in 0..3 {
        update(&mut app, Message::Undo);
    }
    update(&mut app, Message::Painting(PaintingMessage::Colour([10, 200, 30])));
    stroke(&mut app, 0.0);
    assert_eq!(counts(&app), at_the_press, "the counts tell them apart, so this tests nothing");
    let changed = in_a_file(&app);
    assert!(changed != was, "it is the same paint, so this tests nothing");
    let_it_land(&mut app, hold);
    assert_eq!(app.status, THROWN_AWAY);
    assert_same_bytes(&in_a_file(&app), &changed, "the document");
}

/// Looking round, another body or brush in hand, a row hidden or named, is
/// no change to what is resampled: it is put in place, and what was done
/// meanwhile stands.
#[test]
fn looking_round_while_it_runs_does_not_lose_the_resample() {
    let mut app = two_bodies();
    let (hidden, chosen) = (app.doc.active(), another(&app));
    let hold = resampling(&mut app);
    let eye = app.camera.eye();
    let at = Vector::new(5.0, 5.0);
    pointer(
        &mut app,
        PointerEvent::Pressed { button: PointerButton::Right, position: at, size: SIZE },
    );
    let on = Vector::new(120.0, 60.0);
    pointer(&mut app, PointerEvent::Moved { position: on, size: SIZE });
    pointer(&mut app, PointerEvent::Released { button: PointerButton::Right });
    assert_ne!(app.camera.eye(), eye, "the view did not turn");
    update(&mut app, Message::BodySelected(chosen));
    update(&mut app, Message::BodyVisibilityToggled(hidden));
    update(&mut app, Message::BodyRenameBegan(chosen));
    update(&mut app, Message::BodyRenameEdited("Head".into()));
    update(&mut app, Message::BodyRenameSubmitted);
    update(&mut app, Message::BrushKindChanged(BrushKind::Clay));
    let_it_land(&mut app, hold);

    assert!(app.status.starts_with("resampled to 0.500 mm"), "{}", app.status);
    assert_eq!(app.doc.voxel_size(), COARSER);
    assert_eq!(app.doc.active(), chosen);
    assert_eq!(app.doc.node(chosen).expect("it is there").name, "Head");
    assert!(!app.doc.node(hidden).expect("it is there").visible, "the eye was put back");
}

/// The layer paint goes to is a choice made at any time: one made while the
/// work runs stands, under the resample and under the Smooth.
#[test]
fn the_layer_chosen_while_it_runs_is_the_one_in_hand_after() {
    for message in [Message::Resample(COARSER), Message::SmoothBody(SmoothBodyMessage::Applied)] {
        let mut app = two_bodies();
        let layers = app.doc.active_volume().layers().len();
        app.doc.active_volume_mut().add_layer("Second", Blend::Normal);
        assert_eq!(app.doc.active_volume().layers().len(), layers + 1);
        let first = app.doc.active_volume().layer_stack()[0].0.id;
        app.doc.active_volume_mut().set_active_layer(layers);
        let hold = app.long_work.hold_the_next();
        update(&mut app, message.clone());
        app.doc.active_volume_mut().set_active_layer(0);
        let_it_land(&mut app, hold);

        assert!(!app.status.contains("not "), "{message:?}: {}", app.status);
        let volume = app.doc.active_volume();
        assert_eq!(volume.layers().active(), 0, "{message:?} took the layer in hand back");
        assert_eq!(volume.layer_stack()[0].0.id, first);
    }
}

/// An answer that comes under a stroke waits for its end, and is then of a
/// body that has changed: the stroke is whole, and one entry.
#[test]
fn an_answer_waits_for_the_stroke_in_hand() {
    for message in [Message::Resample(COARSER), Message::SmoothBody(SmoothBodyMessage::Applied)] {
        let mut app = two_bodies();
        let hold = app.long_work.hold_the_next();
        update(&mut app, message.clone());
        let entries = app.history.stats().undo_entries;
        let middle = centre_of_viewport();
        button_down(&mut app, middle);
        assert!(matches!(app.drag.map(|drag| drag.kind), Some(DragKind::Sculpt(..))));
        drop(hold);
        app.long_work.wait_for_the_answer();
        for step in 1..4 {
            let position = middle + Vector::new(6.0 * step as f32, 0.0);
            pointer(&mut app, PointerEvent::Moved { position, size: SIZE });
            update(&mut app, Message::Frame);
            assert!(app.long_work.is_running(), "{message:?} was put down under the stroke");
            assert!(app.drag.is_some(), "{message:?} ended the stroke");
        }
        button_up(&mut app);
        while app.rows_owed() {
            update(&mut app, Message::Frame);
        }
        update(&mut app, Message::Frame);
        assert!(!app.long_work.is_running());
        assert!(app.status.contains("changed while it was being"), "{}", app.status);
        assert_eq!(app.history.stats().undo_entries, entries + 1, "{message:?}");
    }
}

/// A line being drawn for a cut has changed nothing yet and names what it is
/// over: the answer waits for that too, and is put in place when the line is
/// let go of without a cut.
#[test]
fn an_answer_waits_for_a_cuts_line() {
    let mut app = two_bodies();
    update(&mut app, Message::ToolChanged(Tool::Cut));
    let hold = resampling(&mut app);
    // A press and no travel: a line of no length cuts nothing.
    button_down(&mut app, Vector::new(40.0, 40.0));
    assert!(matches!(app.drag.map(|drag| drag.kind), Some(DragKind::Cutting(..))));
    drop(hold);
    app.long_work.wait_for_the_answer();
    update(&mut app, Message::Frame);
    assert_eq!(app.doc.voxel_size(), super::super::VOXEL_SIZE_MM, "put down under the line");
    button_up(&mut app);
    update(&mut app, Message::Frame);
    assert_eq!(app.doc.voxel_size(), COARSER, "{}", app.status);
}

/// A slider's release that is owed when the answer comes is paid on what it
/// was begun on, and its entry is of the bodies that are there.
#[test]
fn a_number_owing_when_it_lands_is_paid_on_the_document_that_stands() {
    let mut app = two_bodies();
    let hold = resampling(&mut app);
    update(&mut app, Message::MaskAmountChanged(0.6));
    let entries = app.history.stats().undo_entries;
    let_it_land(&mut app, hold);
    assert_eq!(app.status, THROWN_AWAY);
    update(&mut app, Message::MaskAmountReleased);
    assert_eq!(app.history.stats().undo_entries, entries + 1, "the slider's entry is lost");
    let masked = mask_bytes(&app);
    update(&mut app, Message::Undo);
    assert_ne!(mask_bytes(&app), masked, "its undo did nothing");
}

/// The gizmo in hand when the answer comes is put down with the bodies it
/// was on, and is on the new ones after.
#[test]
fn the_gizmo_is_on_the_new_body_after() {
    let mut app = two_bodies();
    update(&mut app, Message::ToolChanged(Tool::Transform));
    let was = app.gizmo.expect("the gizmo is armed").origin();
    let hold = resampling(&mut app);
    let_it_land(&mut app, hold);
    assert!(app.status.starts_with("resampled"), "{}", app.status);
    let now = app.gizmo.expect("the gizmo was not armed again").origin();
    assert!(now.distance(was) < 2.0 * COARSER, "it is at {now}, and was at {was}");
    let landed = format!("{:?}", app.gizmo);
    app.disarm_gizmo(true);
    app.arm_gizmo().expect("it can be moved");
    assert_eq!(landed, format!("{:?}", app.gizmo), "it is of the body that went");
}

/// One at a time: a second press of either is refused, says what runs, and
/// leaves it running.
#[test]
fn a_second_long_work_is_refused_and_says_what_runs() {
    let smooth = Message::SmoothBody(SmoothBodyMessage::Applied);
    let (resampling, resampled) = ("still resampling to 0.500 mm", "resampled to 0.500 mm");
    for (first, second, says, lands) in [
        (Message::Resample(COARSER), Message::Resample(1.0), resampling, resampled),
        (Message::Resample(COARSER), smooth.clone(), resampling, resampled),
        (smooth, Message::Resample(COARSER), "still smoothing ", "smoothed "),
    ] {
        let mut app = two_bodies();
        let hold = app.long_work.hold_the_next();
        update(&mut app, first);
        update(&mut app, second);
        assert!(app.status.starts_with(says), "{}", app.status);
        let_it_land(&mut app, hold);
        assert!(app.status.starts_with(lands), "{}", app.status);
        update(&mut app, Message::Frame);
        assert!(!app.long_work.is_running(), "the second was begun after all");
    }
}

/// A worker that panics leaves the document as it was, says so, and is no
/// bar to the next. It is said over a tool's prompt, as a lost work is.
#[test]
fn a_worker_that_dies_says_so_and_leaves_the_document() {
    let smooth = Message::SmoothBody(SmoothBodyMessage::Applied);
    for (message, says) in [
        (Message::Resample(COARSER), "not resampled: the resampling stopped"),
        (smooth, " not smoothed: the smoothing stopped"),
    ] {
        let mut app = two_bodies();
        let before = in_a_file(&app);
        let hold = app.long_work.hold_the_next();
        update(&mut app, message.clone());
        update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
        hold.have_it_die();
        settle_long_work(&mut app);
        assert!(app.status.ends_with(says), "{}", app.status);
        assert_eq!(app.status_shown().0, app.status, "the prompt is over it");
        assert_same_bytes(&in_a_file(&app), &before, "the document");

        update(&mut app, message);
        settle_long_work(&mut app);
        assert!(!app.status.contains("not "), "{}", app.status);
    }
}

/// How far it is, on the status line, a frame at a time, and what came of
/// the resample over a tool's prompt, as when the press itself said it.
#[test]
fn the_status_line_says_how_far_it_is_and_what_came_of_it() {
    let mut app = two_bodies();
    let hold = resampling(&mut app);
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    let prompt = app.status_shown().0.to_string();
    assert!(app.frames_for(Why::LongWork), "no frame would come to say it");
    update(&mut app, Message::Frame);
    assert_eq!(app.status, "resampling to 0.500 mm 0%");
    assert_eq!(app.status_shown().0, prompt, "how far it is hides the prompt");
    hold.let_it_work();
    update(&mut app, Message::Frame);
    assert_eq!(app.status, "resampling to 0.500 mm 100%");
    let_it_land(&mut app, hold);
    assert!(app.status_shown().0.starts_with("resampled to 0.500 mm"), "{}", app.status);
    assert!(!app.frames_for(Why::LongWork), "it asks for frames when it is done");
}

/// A save while it runs is of the document as it is, and what lands after it
/// is still to be saved.
#[test]
fn a_save_while_it_runs_is_of_the_document_as_it_is() {
    let folder = Scratch::new("long-work-save");
    let path = folder.join("sculpt.hani");
    let mut app = two_bodies();
    app.net = crate::app::net::Net::at(folder.join("autosave.hani"));
    app.recent = crate::recent::Recent::load_from(Some(folder.join("recent")));
    let was = digest(&app);
    let hold = resampling(&mut app);
    app.save_project(&path);
    assert!(app.status.starts_with("saved "), "{}", app.status);
    assert!(!app.unsaved);
    let mut opened = with_ball(5.0);
    opened.open_project(&path);
    assert_eq!(opened.doc.voxel_size(), super::super::VOXEL_SIZE_MM, "{}", opened.status);
    assert_eq!(digest(&opened), was, "the file is not of the document as it was");

    let_it_land(&mut app, hold);
    assert_eq!(app.doc.voxel_size(), COARSER, "a save is no change: {}", app.status);
    assert!(app.unsaved, "the resample is not marked to be saved");
}

/// New while it runs is a new document at once: what was being made is not
/// put in it, and until its worker is done another is refused.
#[test]
fn a_new_sculpt_while_it_runs_is_left_alone() {
    let mut app = two_bodies();
    let hold = resampling(&mut app);
    app.unsaved = false;
    update(&mut app, Message::NewSculpt);
    assert_eq!(app.doc.body_count(), 1, "{}", app.status);
    let new = in_a_file(&app);
    update(&mut app, Message::Resample(1.0));
    assert_eq!(app.status, "still resampling to 0.500 mm");
    let_it_land(&mut app, hold);
    assert_eq!(app.status, THROWN_AWAY);
    assert_same_bytes(&in_a_file(&app), &new, "the new document");
    assert!(!app.unsaved, "a work thrown away marked the new document");
}

/// Open while it runs, of a file with the same bodies under the same rows:
/// it is another document all the same, and nothing is laid over it.
#[test]
fn a_file_opened_while_it_runs_is_left_alone() {
    let folder = Scratch::new("long-work-open");
    let path = folder.join("sculpt.hani");
    let mut app = two_bodies();
    app.net = crate::app::net::Net::at(folder.join("autosave.hani"));
    app.recent = crate::recent::Recent::load_from(Some(folder.join("recent")));
    app.save_project(&path);
    let hold = resampling(&mut app);
    app.open_project(&path);
    let opened = in_a_file(&app);
    let_it_land(&mut app, hold);
    assert_eq!(app.status, THROWN_AWAY);
    assert_same_bytes(&in_a_file(&app), &opened, "the document opened");
    assert!(!app.unsaved, "a work thrown away marked the document opened");
}

/// Closing the window waits for no long work, and asks about none: with
/// nothing unsaved it closes at the press.
#[test]
fn a_close_does_not_wait_for_it() {
    use iced_runtime::futures::futures::StreamExt;
    let mut app = two_bodies();
    let _hold = resampling(&mut app);
    app.unsaved = false;
    let task = app.update(Message::CloseRequested(iced::window::Id::unique()));
    assert!(app.confirm.is_none(), "it asked");
    let mut actions = iced_runtime::task::into_stream(task).expect("a task");
    let closed = std::iter::from_fn(|| pollster::block_on(actions.next())).any(|action| {
        matches!(action, iced_runtime::Action::Window(iced_runtime::window::Action::Close(_)))
    });
    assert!(closed, "the window stayed");
}
