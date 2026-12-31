// SPDX-License-Identifier: AGPL-3.0-only

//! What may be done while a long work runs beside the window, and what
//! becomes of it (issue 460). Each holds the worker back with a [`Hold`] or
//! waits for its answer by its channel: none sleeps, and none reads a clock.

use std::collections::{BTreeMap, HashSet};
use std::thread::ThreadId;

use hani_core::paint::layers::Blend;
use hani_core::testing::{assert_same_bytes, mesh_bytes};
use hani_core::{BrickCoord, PrimitiveKind};
use iced::Vector;

use super::super::pressing;
use super::super::redraw::Why;
use super::super::test_support::*;
use super::super::workbench::Piece;
use super::super::{BrushKind, DragKind, Tool};
use super::*;
use crate::app::{
    BrushMessage, LayersMessage, MeasureMessage, PaintingMessage, SmoothBodyMessage,
    TitleBarMessage, ViewMessage, WorkbenchMessage,
};
use crate::app::{
    ConfirmChoice, DocumentMessage, MaskMessage, OutlinerMessage, SaveMessage, SizeMessage,
};
use crate::message::{Message, PointerButton, PointerEvent};
use crate::viewport::DrawnForTests;

/// The voxel the documents here are resampled to: twice their own, which is
/// the least work there is that changes everything.
const COARSER: f32 = 2.0 * super::super::VOXEL_SIZE_MM;

/// Two bodies in one place, the first in hand: a small ball with a stroke, a
/// mask and paint, a copy of it, and another stroke on the first. With
/// entries to undo.
pub(super) fn two_bodies() -> Hani {
    let mut app = with_ball(6.0);
    app.viewport_size = glam::Vec2::new(SIZE.x, SIZE.y);
    stroke(&mut app, 0.0);
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
    update(&mut app, Message::Painting(PaintingMessage::Coated));
    update(&mut app, Message::ToolChanged(Tool::Mask));
    stroke(&mut app, 0.0);
    update(&mut app, Message::ToolChanged(Tool::Sculpt));
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
    update(&mut app, Message::Outliner(OutlinerMessage::Duplicated));
    // The two are in one place, and there a press is the first body's.
    let first = another(&app);
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(first)));
    stroke(&mut app, 30.0);
    assert_eq!(app.doc.body_count(), 2, "{}", app.status);
    let all = app.doc.totals();
    assert!(all.mask_dense_bricks > 0 && all.paint_dense_bricks > 0, "{all:?}");
    app
}

pub(super) fn pointer(app: &mut Hani, event: PointerEvent) {
    update(app, Message::Pointer(event));
}

pub(super) fn button_down(app: &mut Hani, at: Vector) {
    pointer(app, PointerEvent::Moved { position: at, size: SIZE });
    pointer(app, PointerEvent::Pressed { button: PointerButton::Left, position: at, size: SIZE });
}

pub(super) fn button_up(app: &mut Hani) {
    pointer(app, PointerEvent::Released { button: PointerButton::Left });
}

/// A press and a release of the brush in hand, `across` from the middle.
pub(super) fn stroke(app: &mut Hani, across: f32) {
    let before = app.history.revision();
    button_down(app, centre_of_viewport() + Vector::new(across, 0.0));
    button_up(app);
    while app.rows_owed() {
        update(app, Message::Frame);
    }
    assert_ne!(app.history.revision(), before, "the stroke did nothing: {}", app.status);
}

/// The other body than the one in hand.
pub(super) fn another(app: &Hani) -> NodeId {
    let mut ids = app.doc.bodies().map(|(id, _)| id);
    ids.find(|id| *id != app.doc.active()).expect("two bodies")
}

/// The document as the file of it: every body's field, mask and layers, the
/// rows and the voxel size.
pub(super) fn in_a_file(app: &Hani) -> Vec<u8> {
    let mut bytes = Vec::new();
    let state = app.project_state();
    hani_core::project::write(&mut bytes, &app.doc, &state).expect("written in memory");
    bytes
}

/// How often the history was written to, undone or redone, and how often it was
/// emptied. Not what it weighs, which goes down in any frame that packs an
/// entry (`History::go_on_packing`).
pub(super) fn history(app: &Hani) -> (u64, u64) {
    (app.history.revision(), app.history.times_cleared())
}

/// What the renderer has been told to draw since this was last asked: the
/// last mesh of each brick of each body.
pub(super) fn drawn(app: &Hani) -> BTreeMap<(NodeId, BrickCoord), Vec<u8>> {
    let mut drawn = BTreeMap::new();
    app.shared.drain_pending_for_tests(|body, coord, mesh| {
        drawn.insert((body, coord), mesh_bytes(mesh));
    });
    drawn
}

/// A resample to [`COARSER`] begun, its worker held.
fn resampling(app: &mut Hani) -> Hold {
    let hold = app.long_work.hold_the_next();
    update(app, Message::Size(SizeMessage::Resample(COARSER)));
    assert!(app.long_work.is_running(), "it was not begun: {}", app.status);
    hold
}

/// Let the worker go, wait for its answer, and send the one frame that takes
/// it.
pub(super) fn let_it_land(app: &mut Hani, hold: Hold) {
    drop(hold);
    settle_long_work(app);
}

/// The next frame ends the work and says why, with its worker still held.
#[track_caller]
pub(super) fn it_ends_now(app: &mut Hani, says: &str) {
    assert!(asks_for_frames(app), "no frame would come to end it");
    update(app, Message::Frame);
    assert!(!app.long_work.is_running(), "it goes on: {}", app.status);
    assert!(app.status.ends_with(says), "{}", app.status);
}

/// Let the worker go and have its answer come, with a frame after it, while
/// something it has to wait for is up: it is still to land, and asks for no
/// frame till then.
pub(super) fn let_it_come_and_wait(app: &mut Hani, hold: Hold) {
    drop(hold);
    app.long_work.wait_for_the_answer();
    update(app, Message::Frame);
    let waits = app.long_work.is_running() || app.long_work.put_by.is_some();
    assert!(waits, "it did not wait: {}", app.status);
    assert!(!asks_for_frames(app), "it asks for frames, which cannot end the wait");
}

/// Whether a long work asks for frames, under either of its names.
fn asks_for_frames(app: &Hani) -> bool {
    app.frames_for(Why::LongWork) || app.frames_for(Why::SmoothBody)
}

/// What it waited for is over: it asks for a frame, and that one takes it.
pub(super) fn it_lands_now(app: &mut Hani) {
    assert!(asks_for_frames(app), "no frame would come to take it");
    update(app, Message::Frame);
    let waits = app.long_work.is_running() || app.long_work.put_by.is_some();
    assert!(!waits, "it still waits: {}", app.status);
}

/// Have the work that waits have taken so long, so that no test of what is
/// said of it reads a clock.
fn it_took(app: &mut Hani, time: Duration) {
    let Some(Running { answer: Answer::Here(Some(done)), .. }) = &mut app.long_work.put_by else {
        panic!("none is put by: {}", app.status);
    };
    done.took = time;
}

/// One of the workbench's buttons.
pub(super) fn bench(app: &mut Hani, message: WorkbenchMessage) {
    update(app, Message::Workbench(message));
}

/// The two long works there are.
fn both() -> [Message; 2] {
    [Message::Size(SizeMessage::Resample(COARSER)), Message::SmoothBody(SmoothBodyMessage::Applied)]
}

const THROWN_AWAY: &str = "not resampled: the model changed while it was being resampled";

/// The resample beside the window leaves the document the one done in one
/// go leaves (what `SizeMessage::Resample` did before issue 460), to the bit:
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
        update(&mut app, Message::Size(SizeMessage::Resample(COARSER)));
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

/// In the browser a work is done in its press, and a click made while that
/// held the page comes before the frame after it: the work is in place when
/// the click is acted on, and the click does to it what it does to any model
/// (issue 679). Until then the stroke threw the work away.
#[test]
fn a_click_before_the_frame_finds_what_was_done_at_once_in_place() {
    let mut app = two_bodies();
    app.long_work.threads = false;
    update(&mut app, Message::Size(SizeMessage::Resample(COARSER)));
    assert!(app.long_work.is_running(), "it was not begun: {}", app.status);
    stroke(&mut app, 0.0);
    assert!(!app.long_work.is_running(), "it waits: {}", app.status);
    assert_eq!(app.doc.voxel_size(), COARSER, "thrown away: {}", app.status);
    assert!(app.history.can_undo(), "the stroke is not the new model's");
}

/// A mesh of the old model that no frame has uploaded yet when the new one
/// lands is not drawn after it. It is one at a place where the new model has
/// no brick, as a model of some size has them; on this small one it is queued
/// by hand. What is drawn is what the document is meshed to afresh.
#[test]
fn a_mesh_of_the_old_model_still_queued_is_not_drawn_after_it_lands() {
    let mut app = two_bodies();
    let mut now = DrawnForTests::new();
    app.shared.apply_for_tests(&mut now);
    let hold = resampling(&mut app);
    let (body, coord) = *now.keys().next().expect("something is drawn");
    let (mut queued, far) = (None, BrickCoord::new(900, coord.0.y, coord.0.z));
    app.rebuild_view();
    app.shared.drain_pending_for_tests(|_, _, mesh| {
        if !mesh.is_empty() {
            queued = Some(mesh.clone());
        }
    });
    app.shared.publish(body, far, queued.expect("a mesh of the old model"));
    let_it_land(&mut app, hold);
    assert_eq!(app.doc.voxel_size(), COARSER, "{}", app.status);
    app.shared.apply_for_tests(&mut now);
    assert!(!now.contains_key(&(body, far)), "a brick of the old model is drawn over the new");

    let mut afresh = DrawnForTests::new();
    app.rebuild_everything();
    app.shared.apply_for_tests(&mut afresh);
    assert!(!afresh.is_empty() && now == afresh, "another mesh is drawn");
}

/// What a body keeps of its mask and its paint, so as not to read them all at
/// every move (`hani_core`'s `volume/kept.rs`), is right in one that is set
/// down from beside the window: the card says what it says of the same body
/// read from a file, and a stroke of each folds what it kept, where the
/// engine's contract counts it afresh.
#[test]
fn what_a_body_keeps_of_its_mask_and_paint_is_right_when_it_lands() {
    let folder = Scratch::new("long-work-kept");
    let path = folder.join("landed.hani");
    let fills = |app: &Hani| -> Vec<f32> {
        app.doc.bodies().map(|(_, volume)| volume.mask_fill()).collect()
    };
    for message in both() {
        let mut app = two_bodies();
        app.net = crate::app::net::Net::at(folder.join("autosave.hani"));
        app.recent = crate::recent::Recent::load_from(Some(folder.join("recent")));
        update(&mut app, message.clone());
        settle_long_work(&mut app);
        assert!(!app.status.contains("not "), "{}", app.status);
        app.save_project(&path);
        let mut read = with_ball(5.0);
        read.open_project(&path);
        assert!(fills(&app).iter().all(|fill| *fill > 0.0), "{message:?}: no mask, so no test");
        assert_eq!(fills(&app), fills(&read), "{message:?}");

        for body in [app.doc.active(), another(&app)] {
            // The two are in one place: alone, a press is this one's.
            update(&mut app, Message::Outliner(OutlinerMessage::Selected(body)));
            update(&mut app, Message::Outliner(OutlinerMessage::SoloEntered(body)));
            update(&mut app, Message::ToolChanged(Tool::Mask));
            stroke(&mut app, -30.0);
            update(&mut app, Message::ToolChanged(Tool::Sculpt));
            update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
            update(&mut app, Message::Painting(PaintingMessage::Colour([10, 200, 30])));
            stroke(&mut app, -30.0);
        }
        app.save_project(&path);
        read.open_project(&path);
        assert_eq!(fills(&app), fills(&read), "{message:?}, after a stroke of each");
    }
}

/// A change to anything the resample was made from, while it runs, ends it in
/// the next frame, with the worker still at it: the document is as the change
/// left it, the status line says so, and another may be begun at once.
#[test]
fn a_change_to_any_body_while_it_runs_throws_the_resample_away() {
    type Change = fn(&mut Hani);
    let changes: [(&str, Change); 11] = [
        ("a stroke", |app| stroke(app, -30.0)),
        ("an undo", |app| update(app, Message::Undo)),
        ("the mask alone", |app| update(app, Message::Mask(MaskMessage::AllApplied))),
        ("the paint alone", |app| {
            update(app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
            update(app, Message::Painting(PaintingMessage::Colour([10, 200, 30])));
            update(app, Message::Painting(PaintingMessage::Coated));
        }),
        ("the body not in hand", |app| {
            let active = app.doc.active();
            update(app, Message::Outliner(OutlinerMessage::Selected(another(app))));
            update(app, Message::Mask(MaskMessage::AllApplied));
            update(app, Message::Outliner(OutlinerMessage::Selected(active)));
        }),
        ("a body added", |app| update(app, Message::Outliner(OutlinerMessage::Duplicated))),
        ("a body deleted", |app| {
            update(app, Message::Outliner(OutlinerMessage::Deleted));
            assert_eq!(app.doc.body_count(), 1, "{}", app.status);
        }),
        ("the rows in another order", |app| {
            let row = app.doc.nodes()[0].id;
            update(app, Message::Outliner(OutlinerMessage::Selected(row)));
            for (over, fraction) in [(0, 0.5), (1, 0.9)] {
                update(app, Message::Outliner(OutlinerMessage::RowDragged { over, fraction }));
            }
            button_up(app);
            assert_eq!(app.doc.nodes()[1].id, row, "the row did not move: {}", app.status);
        }),
        ("the working size", |app| {
            update(app, Message::Size(SizeMessage::Longest(30.0)));
        }),
        // It writes no entry of the history until it is let go.
        ("a mask's slider still held", |app| {
            update(app, Message::Mask(MaskMessage::AmountChanged(0.6)));
            assert!(app.mask_grab.is_some(), "{}", app.status);
        }),
        ("a file opened over it", |app| {
            let folder = Scratch::new("long-work-open");
            let path = folder.join("other.hani");
            let mut other = with_ball(5.0);
            other.save_project(&path);
            app.unsaved = false;
            update(app, Message::Document(DocumentMessage::OpenChosen(Some(path))));
        }),
    ];
    for (what, change) in changes {
        let mut app = two_bodies();
        let before = in_a_file(&app);
        let hold = resampling(&mut app);
        change(&mut app);
        let changed = in_a_file(&app);
        assert!(changed != before, "{what}: nothing changed: {}", app.status);
        let (voxel, entries) = (app.doc.voxel_size(), history(&app));
        it_ends_now(&mut app, THROWN_AWAY);

        assert_eq!(app.doc.voxel_size(), voxel, "{what}");
        assert_same_bytes(&in_a_file(&app), &changed, what);
        assert_eq!(history(&app), entries, "{what}: the history went with it");
        let _ = app.end_gestures();
        let finer = voxel / 0.8;
        update(&mut app, Message::Size(SizeMessage::Resample(finer)));
        assert!(app.long_work.is_running(), "{what}: {}", app.status);
        drop(hold);
        settle_long_work(&mut app);
        assert_eq!(app.doc.voxel_size(), finer, "{what}: {}", app.status);
    }
}

/// An undo that puts a whole stack of layers back puts its paint's counts
/// back with it, and a stroke after it comes to the very counts there were at
/// the press, over other paint. The history says that it is other paint.
#[test]
fn other_paint_that_comes_to_the_same_counts_is_a_change() {
    let mut app = two_bodies();
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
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
    // After what the last undo said it did.
    assert!(app.status.ends_with(THROWN_AWAY), "{}", app.status);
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
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(chosen)));
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(hidden)));
    update(&mut app, Message::Outliner(OutlinerMessage::RenameBegan(chosen)));
    update(&mut app, Message::Outliner(OutlinerMessage::RenameEdited("Head".into())));
    update(&mut app, Message::Outliner(OutlinerMessage::RenameSubmitted));
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Clay)));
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
    for message in [
        Message::Size(SizeMessage::Resample(COARSER)),
        Message::SmoothBody(SmoothBodyMessage::Applied),
    ] {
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

/// A stroke begun while it runs, or when its answer is about to be taken, ends
/// it, and is not ended by it: the stroke is whole, and one entry.
#[test]
fn a_stroke_ends_it_and_goes_on() {
    for message in [
        Message::Size(SizeMessage::Resample(COARSER)),
        Message::SmoothBody(SmoothBodyMessage::Applied),
    ] {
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
            assert!(!app.long_work.is_running(), "{message:?} goes on under the stroke");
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
    update(&mut app, Message::Mask(MaskMessage::AmountChanged(0.6)));
    let entries = app.history.stats().undo_entries;
    let_it_land(&mut app, hold);
    assert_eq!(app.status, THROWN_AWAY);
    update(&mut app, Message::Mask(MaskMessage::AmountReleased));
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
        (
            Message::Size(SizeMessage::Resample(COARSER)),
            Message::Size(SizeMessage::Resample(1.0)),
            resampling,
            resampled,
        ),
        (Message::Size(SizeMessage::Resample(COARSER)), smooth.clone(), resampling, resampled),
        (smooth, Message::Size(SizeMessage::Resample(COARSER)), "still smoothing ", "smoothed "),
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
        (Message::Size(SizeMessage::Resample(COARSER)), "not resampled: the resampling stopped"),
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

/// One that dies while the workbench is up has nothing to put in the model:
/// it is said at once, and is no bar to a work on the piece.
#[test]
fn a_worker_that_dies_behind_the_workbench_is_no_bar_there() {
    let mut app = two_bodies();
    let hold = resampling(&mut app);
    bench(&mut app, WorkbenchMessage::Opened(Piece::Copy));
    hold.have_it_die();
    settle_long_work(&mut app);
    assert!(app.on_the_bench());
    assert!(app.status.ends_with("not resampled: the resampling stopped"), "{}", app.status);
    update(&mut app, Message::SmoothBody(SmoothBodyMessage::Applied));
    settle_long_work(&mut app);
    assert!(app.status.starts_with("smoothed "), "{}", app.status);
}

/// How far it is, on the status line, a frame at a time, and what came of
/// the resample over a tool's prompt, as when the press itself said it.
#[test]
fn the_status_line_says_how_far_it_is_and_what_came_of_it() {
    let mut app = two_bodies();
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    let prompt = app.status_shown().0.to_string();
    let hold = resampling(&mut app);
    assert!(app.frames_for(Why::LongWork), "no frame would come to say it");
    update(&mut app, Message::Frame);
    assert_eq!(app.status, "resampling to 0.500 mm 0%");
    let said = app.status.clone();
    update(&mut app, Message::Frame);
    assert!(app.status.is(&said), "said again with nothing new to say");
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
/// put in it, and another may be begun though its worker has not ended.
#[test]
fn a_new_sculpt_while_it_runs_is_left_alone() {
    let mut app = two_bodies();
    let hold = resampling(&mut app);
    app.unsaved = false;
    update(&mut app, Message::Document(DocumentMessage::NewSculpt));
    assert_eq!(app.doc.body_count(), 1, "{}", app.status);
    let new = in_a_file(&app);
    it_ends_now(&mut app, THROWN_AWAY);
    assert_same_bytes(&in_a_file(&app), &new, "the new document");
    assert!(!app.unsaved, "a work thrown away marked the new document");
    update(&mut app, Message::Size(SizeMessage::Resample(1.0)));
    settle_long_work(&mut app);
    assert!(app.status.starts_with("resampled to 1.000 mm"), "{}", app.status);
    drop(hold);
    update(&mut app, Message::Frame);
    assert_eq!(app.doc.voxel_size(), 1.0, "the first came after all: {}", app.status);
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
    it_ends_now(&mut app, THROWN_AWAY);
    assert!(app.status.starts_with("opened "), "what Open said is gone: {}", app.status);
    drop(hold);
    assert_same_bytes(&in_a_file(&app), &opened, "the document opened");
    assert!(!app.unsaved, "a work thrown away marked the document opened");
}

/// Closing the window waits for no long work, and asks about none: with
/// nothing unsaved it closes at the press.
#[test]
fn a_close_does_not_wait_for_it() {
    let mut app = two_bodies();
    let _hold = resampling(&mut app);
    app.unsaved = false;
    let task =
        app.update(Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())));
    assert!(app.confirm.is_none(), "it asked");
    let closed = answers_of(task).into_iter().any(|action| {
        matches!(action, iced_runtime::Action::Window(iced_runtime::window::Action::Close(_)))
    });
    assert!(closed, "the window stayed");
}

/// What the work shares out goes to threads the window's own work never
/// waits for, as many of them as the window has: on the window's pool a
/// stroke made meanwhile is queued behind it.
#[test]
fn it_shares_its_work_out_on_a_pool_of_its_own() {
    fn workers() -> HashSet<ThreadId> {
        rayon::broadcast(|_| std::thread::current().id()).into_iter().collect()
    }
    let mut app = two_bodies();
    let (send, theirs) = mpsc::channel();
    let words = Words {
        doing: "counting".into(),
        not_done: "not counted".into(),
        stopped: "it stopped",
        changed: "it changed",
    };
    let begun = app.begin_long_work(words, Of::Document, move |_| {
        send.send(workers()).expect("the test waits");
        Some(Box::new(|_, _| ()))
    });
    assert!(begun.is_some(), "{}", app.status);
    let theirs = waited_for("the work", move || theirs.recv()).expect("the work was done");
    settle_long_work(&mut app);
    let windows = workers();
    assert!(theirs.is_disjoint(&windows), "it is on the window's threads");
    assert_eq!(theirs.len(), windows.len(), "the setting's number of threads");
}

/// With no thread to be had for it the work is not begun: the status line
/// says so, the document is as it was, and it is no bar to the next.
#[test]
fn with_no_threads_to_be_had_it_is_not_begun_and_says_so() {
    for message in both() {
        let mut app = two_bodies();
        let before = in_a_file(&app);
        app.long_work.none_left = true;
        update(&mut app, message.clone());
        assert!(!app.long_work.is_running(), "{message:?}");
        assert!(app.status.contains("not "), "{}", app.status);
        assert!(app.status.ends_with(": no thread could be started for it"), "{}", app.status);
        assert_same_bytes(&in_a_file(&app), &before, "the document");

        app.long_work.none_left = false;
        update(&mut app, message);
        settle_long_work(&mut app);
        assert!(!app.status.contains("not "), "{}", app.status);
    }
}

/// One small body in two pieces, for Split, at [`COARSER`]: a cube is sized by
/// the ball it is put beside.
pub(super) fn in_two_pieces() -> Hani {
    let mut app = with_ball(5.0);
    app.viewport_size = glam::Vec2::new(SIZE.x, SIZE.y);
    update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
    let upper = app.doc.nodes()[0].id;
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(upper)));
    merge_down(&mut app);
    assert_eq!(app.doc.body_count(), 1, "{}", app.status);
    resampled_to(&mut app, COARSER);
    app
}

/// Split's card holds the parts it found, of the body as it was. While
/// another work runs none are looked for. An answer that comes under the card
/// waits, and the parts are not made meanwhile; cancelled, the work lands, and
/// a split asked for then is of what it made.
#[test]
fn an_answer_waits_for_the_split_card() {
    let smooth = Message::SmoothBody(SmoothBodyMessage::Applied);
    for message in [
        Message::Size(SizeMessage::Resample(COARSER / 2.0)),
        Message::Size(SizeMessage::Resample(COARSER * 2.0)),
        smooth,
    ] {
        let mut after = in_two_pieces();
        update(&mut after, message.clone());
        settle_long_work(&mut after);
        let landed = in_a_file(&after);
        split_into_parts(&mut after);
        assert_eq!(after.doc.body_count(), 2, "{}", after.status);

        let mut app = in_two_pieces();
        let hold = app.long_work.hold_the_next();
        update(&mut app, message.clone());
        update(&mut app, Message::Outliner(OutlinerMessage::Split));
        assert!(app.question.is_none() && app.status.starts_with("still "), "{}", app.status);
        update(&mut app, Message::LongWorkStopped);
        drop(hold);

        look_for_parts(&mut app);
        assert!(app.question.is_some(), "{}", app.status);
        let before = in_a_file(&app);
        let hold = app.long_work.hold_the_next();
        update(&mut app, message);
        let_it_come_and_wait(&mut app, hold);
        update(&mut app, Message::Outliner(OutlinerMessage::SplitConfirmed));
        assert!(app.question.is_some(), "the card went unanswered: {}", app.status);
        assert_same_bytes(&in_a_file(&app), &before, "the document under the card");
        update(&mut app, Message::Outliner(OutlinerMessage::SplitCancelled));
        it_lands_now(&mut app);
        assert_same_bytes(&in_a_file(&app), &landed, "what landed");
        split_into_parts(&mut app);
        assert_same_bytes(&in_a_file(&app), &in_a_file(&after), "the parts after it");
    }
}

/// How far it is goes over its own last line and over nothing else: what a
/// save said, that it failed above all, is there to be read, and what comes
/// of the work is still said.
#[test]
fn how_far_it_is_does_not_hide_what_was_said_meanwhile() {
    let folder = Scratch::new("long-work-said");
    let nowhere = folder.join("no").join("such").join("folder.hani");
    for (path, says) in [(folder.join("a.hani"), "saved "), (nowhere, "could not write ")] {
        let mut app = two_bodies();
        app.net = crate::app::net::Net::at(folder.join("autosave.hani"));
        app.recent = crate::recent::Recent::load_from(Some(folder.join("recent")));
        let hold = resampling(&mut app);
        update(&mut app, Message::Frame);
        assert_eq!(app.status, "resampling to 0.500 mm 0%");
        app.save_project(&path);
        let said = app.status.clone();
        assert!(said.starts_with(says), "{said}");
        update(&mut app, Message::Frame);
        assert_eq!(app.status, said, "written over by how far it is");
        hold.let_it_work();
        update(&mut app, Message::Frame);
        assert_eq!(app.status, said, "written over by how far it is");
        let_it_land(&mut app, hold);
        assert!(app.status.starts_with("resampled to 0.500 mm"), "{}", app.status);
    }
}

/// The workbench sets the document aside. An answer that comes meanwhile is
/// not judged against the piece on it: it is put by, the piece is left alone,
/// and it is put in the document when that is back. A work on the piece may
/// be done meanwhile, and ends with the piece if the bench is left first; and
/// what is said of the one put by is how long it took, whatever it waited.
#[test]
fn an_answer_waits_for_the_workbench_to_be_left() {
    for message in both() {
        let mut stayed = two_bodies();
        update(&mut stayed, message.clone());
        settle_long_work(&mut stayed);

        let mut app = two_bodies();
        let hold = app.long_work.hold_the_next();
        update(&mut app, message);
        bench(&mut app, WorkbenchMessage::Opened(Piece::Ball));
        assert!(app.on_the_bench(), "{}", app.status);
        let piece = in_a_file(&app);
        let_it_come_and_wait(&mut app, hold);
        assert_same_bytes(&in_a_file(&app), &piece, "the piece on the bench");
        update(&mut app, Message::SmoothBody(SmoothBodyMessage::Applied));
        settle_long_work(&mut app);
        assert!(app.status.starts_with("smoothed "), "{}", app.status);
        assert!(in_a_file(&app) != piece, "the piece was not smoothed");
        it_took(&mut app, Duration::from_secs(7));
        let _unfinished = app.long_work.hold_the_next();
        update(&mut app, Message::SmoothBody(SmoothBodyMessage::Applied));
        assert!(app.long_work.is_running(), "{}", app.status);
        bench(&mut app, WorkbenchMessage::Left);
        it_lands_now(&mut app);
        assert!(!app.status.contains("not "), "{}", app.status);
        assert!(app.status.contains("7000 ms"), "{}", app.status);
        assert_same_bytes(&in_a_file(&app), &in_a_file(&stayed), "the document");
    }
}

/// A document changed before the bench was opened is a change after it.
#[test]
fn a_change_made_before_the_workbench_is_one_after_it() {
    let mut app = two_bodies();
    let hold = resampling(&mut app);
    stroke(&mut app, -30.0);
    let changed = in_a_file(&app);
    bench(&mut app, WorkbenchMessage::Opened(Piece::Ball));
    let_it_come_and_wait(&mut app, hold);
    bench(&mut app, WorkbenchMessage::Left);
    it_lands_now(&mut app);
    assert!(app.status.ends_with(THROWN_AWAY), "{}", app.status);
    assert_same_bytes(&in_a_file(&app), &changed, "the document");
}

/// A work on the piece itself is put in the piece while the bench is up, and
/// goes with the piece when it is left before that, saying what it was of.
/// The document is not touched by either.
#[test]
fn a_work_on_the_piece_stays_on_the_workbench() {
    for message in both() {
        for left_first in [false, true] {
            let mut app = two_bodies();
            let before = in_a_file(&app);
            bench(&mut app, WorkbenchMessage::Opened(Piece::Copy));
            let piece = in_a_file(&app);
            let hold = app.long_work.hold_the_next();
            update(&mut app, message.clone());
            assert!(app.long_work.is_running(), "{}", app.status);
            if left_first {
                bench(&mut app, WorkbenchMessage::Left);
                let_it_land(&mut app, hold);
                let says = ": it was of the piece on the workbench";
                assert!(app.status.ends_with(says), "{}", app.status);
            } else {
                let_it_land(&mut app, hold);
                assert!(!app.status.contains("not "), "{}", app.status);
                assert!(in_a_file(&app) != piece, "{message:?} is not in the piece");
                bench(&mut app, WorkbenchMessage::Left);
            }
            assert_same_bytes(&in_a_file(&app), &before, "the document");
        }
    }
}

/// New, Open and closing the window, asked for on the workbench with work
/// unsaved, leave the bench and ask: the answer waits for that card too.
/// Cancelled, it is put in the document; New gone on with, it is of a
/// document that went.
#[test]
fn new_open_and_close_from_the_workbench_ask_before_it_lands() {
    let close = Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique()));
    for (message, choice) in [
        (Message::Document(DocumentMessage::NewSculpt), ConfirmChoice::Cancel),
        (Message::Document(DocumentMessage::OpenRequested), ConfirmChoice::Cancel),
        (close, ConfirmChoice::Cancel),
        (Message::Document(DocumentMessage::NewSculpt), ConfirmChoice::Discard),
    ] {
        let mut app = two_bodies();
        app.unsaved = true;
        let hold = resampling(&mut app);
        bench(&mut app, WorkbenchMessage::Opened(Piece::Ball));
        update(&mut app, message.clone());
        assert!(!app.on_the_bench() && app.confirm.is_some(), "{message:?}: {}", app.status);
        let_it_come_and_wait(&mut app, hold);
        assert_eq!(app.doc.body_count(), 2, "{message:?}: the model is not back");
        update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(choice)));
        it_lands_now(&mut app);
        if matches!(choice, ConfirmChoice::Cancel) {
            assert_eq!(app.doc.voxel_size(), COARSER, "{message:?}: {}", app.status);
        } else {
            assert_eq!(app.status, THROWN_AWAY, "{message:?}");
            assert_eq!(app.doc.body_count(), 1, "{message:?}");
        }
    }
}

/// A save from the workbench is of the model as it is, with the answer still
/// waiting; that is put in the model after it, and is still to be saved.
#[test]
fn a_save_from_the_workbench_is_of_the_model_as_it_is() {
    let folder = Scratch::new("long-work-bench-save");
    let path = folder.join("sculpt.hani");
    let mut app = two_bodies();
    app.net = crate::app::net::Net::at(folder.join("autosave.hani"));
    app.recent = crate::recent::Recent::load_from(Some(folder.join("recent")));
    app.project_path = Some(path.clone());
    let was = digest(&app);
    let hold = resampling(&mut app);
    bench(&mut app, WorkbenchMessage::Opened(Piece::Ball));
    let_it_come_and_wait(&mut app, hold);
    update(&mut app, Message::Save(SaveMessage::Requested));
    let _ = app.settle_saves();
    assert!(!app.on_the_bench());
    let mut opened = with_ball(5.0);
    opened.open_project(&path);
    assert_eq!(digest(&opened), was, "the file is not of the model as it was: {}", opened.status);
    it_lands_now(&mut app);
    assert_eq!(app.doc.voxel_size(), COARSER, "{}", app.status);
    assert!(app.unsaved, "the resample is not marked to be saved");
}

/// Between leaving the bench and the frame that lands what was put by, no
/// other work is begun: it would change the document under it, and lose it.
#[test]
fn what_was_put_by_is_not_lost_to_a_press_before_it_lands() {
    let mut app = two_bodies();
    let hold = resampling(&mut app);
    bench(&mut app, WorkbenchMessage::Opened(Piece::Ball));
    let_it_come_and_wait(&mut app, hold);
    bench(&mut app, WorkbenchMessage::Left);
    update(&mut app, Message::SmoothBody(SmoothBodyMessage::Applied));
    assert!(app.status.ends_with(": done, waiting for the model"), "{}", app.status);
    it_lands_now(&mut app);
    assert_eq!(app.doc.voxel_size(), COARSER, "{}", app.status);
}

/// A work that a change has ended bars no other, though no frame has come to
/// say that it is over.
#[test]
fn a_work_that_is_over_refuses_nothing_before_the_frame_that_says_so() {
    let mut app = two_bodies();
    let _held = resampling(&mut app);
    update(&mut app, Message::Mask(MaskMessage::AllApplied));
    assert!(app.long_work.is_running(), "a frame has come: {}", app.status);
    update(&mut app, Message::Size(SizeMessage::Resample(1.0)));
    assert_eq!(app.status, "resampling to 1.000 mm");
    settle_long_work(&mut app);
    assert_eq!(app.doc.voxel_size(), 1.0, "{}", app.status);
}

/// Stop, on either: the document is as it was, the status line says so, what
/// was copied is let go, and the next may be begun with the first worker still
/// at its last piece. A stop that comes when the work is over does nothing.
#[test]
fn stop_ends_it_and_leaves_the_document() {
    for message in both() {
        let mut app = two_bodies();
        app.unsaved = false;
        let before = in_a_file(&app);
        let hold = app.long_work.hold_the_next();
        update(&mut app, message.clone());
        update(&mut app, Message::Frame);
        update(&mut app, Message::LongWorkStopped);
        assert!(!app.long_work.is_running());
        assert!(app.status.ends_with(": stopped"), "{}", app.status);
        assert!(app.status.contains("not "), "{}", app.status);
        assert_same_bytes(&in_a_file(&app), &before, "the document");
        assert!(!app.unsaved && !asks_for_frames(&app), "{message:?}");

        update(&mut app, message.clone());
        settle_long_work(&mut app);
        assert!(!app.status.contains("not "), "{}", app.status);
        drop(hold);
        let (landed, said) = (in_a_file(&app), app.status.clone());
        update(&mut app, Message::LongWorkStopped);
        update(&mut app, Message::Frame);
        assert_eq!(app.status, said, "a stop with nothing to stop");
        assert_same_bytes(&in_a_file(&app), &landed, "what landed");
    }
}

/// A stop pressed when the answer has come, and no frame has taken it: it is
/// stopped, and nothing lands.
#[test]
fn a_stop_as_the_work_ends_is_a_stop() {
    let mut app = two_bodies();
    let before = in_a_file(&app);
    let hold = resampling(&mut app);
    hold.let_it_work();
    drop(hold);
    update(&mut app, Message::LongWorkStopped);
    update(&mut app, Message::Frame);
    assert_eq!(app.status, "not resampled: stopped");
    assert_same_bytes(&in_a_file(&app), &before, "the document");
}

/// What a stopped work holds is let go when its worker has heard, and it
/// hears by its progress.
#[test]
fn a_stopped_work_hears_it_and_lets_go_of_what_it_holds() {
    let mut app = two_bodies();
    let (held, let_go) = mpsc::channel::<()>();
    let words = Words {
        doing: "waiting".into(),
        not_done: "not waited".into(),
        stopped: "it died",
        changed: "it changed",
    };
    app.begin_long_work(words, Of::Document, move |progress| {
        let _held = held;
        while !progress.is_stopped() {
            std::thread::yield_now();
        }
        None
    });
    update(&mut app, Message::LongWorkStopped);
    let gone = waited_for("the worker to end", move || let_go.recv());
    assert!(gone.is_err(), "nothing was sent");
}

/// A panic in the work is reported as a work's, whichever of its threads it is
/// on: its own, or one of its pool.
#[test]
fn every_thread_of_it_has_the_name_a_report_goes_by() {
    let mut app = two_bodies();
    let (send, names) = mpsc::channel();
    let words = Words {
        doing: "naming".into(),
        not_done: "not named".into(),
        stopped: "it died",
        changed: "it changed",
    };
    app.begin_long_work(words, Of::Document, move |_| {
        let name = || std::thread::current().name().map(str::to_string);
        let _ = send.send(name());
        for theirs in rayon::broadcast(|_| name()) {
            let _ = send.send(theirs);
        }
        None
    });
    let names: Vec<_> = waited_for("the names", move || names.iter().collect());
    assert!(names.len() > 1, "only {} threads were asked", names.len());
    for name in names {
        assert_eq!(name.as_deref(), Some(crate::crash::OUTLIVED));
    }
}

/// The button is beside the progress for as long as there is something to
/// stop, sends the stop, and says of what in its tip.
#[test]
fn the_status_line_has_a_stop_while_it_runs() {
    if pressing::stands_down("the status line's Stop") {
        return;
    }
    let mut app = two_bodies();
    assert!(!pressing::Screen::of(app.status_bar()).shows("Stop"));
    let hold = resampling(&mut app);
    {
        let mut screen = pressing::Screen::of(app.status_bar());
        assert!(screen.has_tip("Stop resampling to 0.500 mm"));
        let said = screen.press("Stop");
        assert!(matches!(said[..], [Message::LongWorkStopped]), "{said:?}");
    }
    let_it_land(&mut app, hold);
    assert!(!pressing::Screen::of(app.status_bar()).shows("Stop"));
}

/// A body turned by the gizmo while a resample runs may yet be put back by
/// Escape, and then it is the very body the work was of: it lands.
#[test]
fn a_gizmo_put_back_has_changed_nothing() {
    for put_back in [true, false] {
        let mut app = two_bodies();
        update(&mut app, Message::ToolChanged(Tool::Transform));
        let hold = resampling(&mut app);
        let mut gizmo = app.gizmo.expect("the gizmo is armed");
        gizmo.placement.translation += glam::Vec3::X * 5.0;
        app.gizmo = Some(gizmo);
        app.rebake_gizmo();
        assert!(app.gizmo_base.is_some(), "nothing was baked: {}", app.status);
        update(&mut app, Message::Frame);
        assert!(app.long_work.is_running(), "it was not waited for: {}", app.status);
        app.disarm_gizmo(!put_back);
        if put_back {
            let_it_land(&mut app, hold);
            assert_eq!(app.doc.voxel_size(), COARSER, "{}", app.status);
        } else {
            it_ends_now(&mut app, THROWN_AWAY);
        }
    }
}

/// Meshes made for a window that has changed since, creases shown or a folder
/// made to combine, are not drawn: what is drawn is what the document is
/// meshed to there and then.
#[test]
fn meshes_made_ahead_are_not_drawn_where_they_are_no_longer_right() {
    let combined = |app: &mut Hani| {
        let folder = app.doc.nodes().iter().find(|node| !node.is_body()).expect("a folder").id;
        update(app, Message::Boolean(super::super::BooleanMessage::Combine(folder)));
        assert!(app.doc.has_booleans(), "{}", app.status);
    };
    let creases = |app: &mut Hani| update(app, Message::View(ViewMessage::CavityToggled));
    type Change<'a> = &'a dyn Fn(&mut Hani);
    let changes: [(&str, Change<'_>); 2] = [("creases", &creases), ("a folder", &combined)];
    for (what, change) in changes {
        for message in both() {
            let mut app = two_bodies();
            // A folder made while it runs would end a resample.
            update(&mut app, Message::Outliner(OutlinerMessage::Grouped));
            let hold = app.long_work.hold_the_next();
            update(&mut app, message.clone());
            hold.let_it_work();
            change(&mut app);
            let was = drawn(&app);
            let_it_land(&mut app, hold);
            if app.status.contains("not smoothed") {
                // The history is what a Smooth adds its entry to.
                continue;
            }
            assert!(!app.status.contains("not "), "{what}, {message:?}: {}", app.status);
            let mut now = was;
            if app.shared.take_pool_reset_for_tests() {
                now.clear();
            }
            now.extend(drawn(&app));
            app.rebuild_everything();
            let mut afresh = drawn(&app);
            now.retain(|_, mesh| !mesh.is_empty());
            afresh.retain(|_, mesh| !mesh.is_empty());
            assert!(!afresh.is_empty(), "{what}, {message:?}");
            assert!(now == afresh, "{what}, {message:?}: another mesh is drawn");
        }
    }
}
