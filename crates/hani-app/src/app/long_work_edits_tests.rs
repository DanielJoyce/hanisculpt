// SPDX-License-Identifier: AGPL-3.0-only

//! The merge, the cuts, the splits, the revolve and a long cable as long works
//! (issue 679): what each leaves, and what may happen to the document between
//! the press and the landing. What holds of every long work, whichever it is, is in
//! `long_work_tests.rs`, whose document and helpers these use.

use hani_core::PrimitiveKind;
use hani_core::sever::Disc;
use hani_core::testing::assert_same_bytes;
use iced::Vector;

use super::super::adding::Insert;
use super::super::ring_cut::CutWay;
use super::super::ring_cut::tests::{set_proposal, take_up_part};
use super::super::test_support::*;
use super::super::workbench::Piece;
use super::super::{BrushKind, Hani, Tool};
use super::long_work_tests::*;
use super::*;
use crate::app::{
    AddMessage, BrushMessage, CoatsMessage, DocumentMessage, LayersMessage, MaskMessage,
    OutlinerMessage, PaintingMessage, RevolveMessage, RingMessage, SketchMessage,
    SmoothBodyMessage, WorkbenchMessage, Workspace, WorkspaceMessage,
};
use crate::message::{Message, PointerEvent};
use crate::sketch::Shape;
use crate::spacemouse::ButtonAction;

/// The works that make of the document's own bodies, and the one that adds a
/// body to them.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Work {
    Merge,
    StraightCut,
    DrawnCut,
    /// From its card's Yes: the walk that raises the card is a work of its
    /// own, and puts nothing in the document.
    Split,
    SplitMasked,
    Part,
    RingCut,
    Revolve,
    /// A long cable laid into the body in hand along a line, with the softest
    /// join; any cable is long to these.
    Cable,
    /// The same made a body of its own, on Transform's Place.
    CableOnPlace,
}

/// Those a change to any body ends.
const OF_BODIES: [Work; 7] = [
    Work::Merge,
    Work::StraightCut,
    Work::DrawnCut,
    Work::Split,
    Work::SplitMasked,
    Work::Part,
    Work::RingCut,
];
const ALL: [Work; 10] = [
    Work::Merge,
    Work::StraightCut,
    Work::DrawnCut,
    Work::Split,
    Work::SplitMasked,
    Work::Part,
    Work::RingCut,
    Work::Revolve,
    Work::Cable,
    Work::CableOnPlace,
];

impl Work {
    /// The two bodies, with all that the press needs in hand.
    fn ready(self) -> Hani {
        let mut app = two_bodies();
        if self == Work::Split {
            // Another part, clear of the ball that is there.
            app.doc.active_volume_mut().seed_sphere(glam::Vec3::X * 16.0, 4.0);
            app.remesh_dirty();
        }
        self.take_up(&mut app);
        app
    }

    fn take_up(self, app: &mut Hani) {
        match self {
            Work::Merge => {
                let upper = app.doc.nodes()[0].id;
                update(app, Message::Outliner(OutlinerMessage::Selected(upper)));
            }
            Work::StraightCut => cut_with(app, Shape::Line),
            Work::DrawnCut => cut_with(app, Shape::Freehand),
            Work::Split => look_for_parts(app),
            Work::SplitMasked => {}
            Work::Part => {
                if app.tool != Tool::Part {
                    take_up_part(app);
                }
                update(app, Message::Ring(RingMessage::Way(CutWay::Line)));
            }
            Work::RingCut => {
                if app.tool != Tool::Part {
                    take_up_part(app);
                }
                let (body, across) = (app.doc.active(), glam::Vec3::X);
                set_proposal(app, body, &Disc::round(across * 2.0, across, 9.0));
            }
            Work::Revolve => {
                update(app, Message::Revolve(RevolveMessage::Armed(true)));
                update(app, Message::Sketch(SketchMessage::RevolveEdit(false)));
            }
            Work::Cable | Work::CableOnPlace => {
                let on_place = self == Work::CableOnPlace;
                let workspace = if on_place { Workspace::Transform } else { Workspace::Sculpt };
                update(app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
                update(app, Message::Add(AddMessage::Chosen(Some(Insert::Laid))));
                update(app, Message::Brush(BrushMessage::Radius(1.0)));
                update(app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Line))));
                update(app, Message::Sketch(SketchMessage::StrokeEdit(false)));
                assert_eq!(app.inserts.separate, on_place);
                app.inserts.blend = hani_core::solid::MOST_BLEND;
                app.inserts.long_join = 0;
            }
        }
    }

    /// What begins it: the row's button, or the drag's release.
    fn press(self, app: &mut Hani) {
        let middle = centre_of_viewport();
        match self {
            Work::Merge => update(app, Message::Outliner(OutlinerMessage::MergedDown)),
            Work::Split => update(app, Message::Outliner(OutlinerMessage::SplitConfirmed)),
            Work::SplitMasked => update(app, Message::Mask(MaskMessage::SplitOff)),
            Work::RingCut => update(app, Message::Ring(RingMessage::Split)),
            Work::StraightCut | Work::Part => {
                drag(app, &[Vector::new(80.0, middle.y), Vector::new(720.0, middle.y)]);
            }
            Work::DrawnCut => {
                let turn = |step: usize| step as f32 / 24.0 * std::f32::consts::TAU;
                let round: Vec<_> = (0..=24)
                    .map(|step| middle + Vector::new(turn(step).cos(), turn(step).sin()) * 30.0)
                    .collect();
                drag(app, &round);
            }
            Work::Revolve => {
                let axis = app.revolve_axis_x().expect("the target is on the screen");
                let line = [250.0, 300.0, 350.0].map(|y| Vector::new(axis + 40.0, y));
                drag(app, &line);
            }
            Work::Cable | Work::CableOnPlace => {
                drag(app, &[-40.0, 40.0].map(|x| middle + Vector::new(x, 12.0)));
            }
        }
    }

    /// Pressed, with the worker held.
    fn begun(self) -> (Hani, Hold) {
        let mut app = self.ready();
        let hold = app.long_work.hold_the_next();
        self.press(&mut app);
        assert!(app.long_work.is_running(), "{self:?} was not begun: {}", app.status);
        (app, hold)
    }

    /// What the status line begins with when it is in place.
    fn done(self) -> &'static str {
        match self {
            Work::Merge => "merged ",
            Work::StraightCut | Work::DrawnCut => "cut ",
            Work::Split | Work::SplitMasked | Work::RingCut => "split ",
            Work::Part => "parted ",
            Work::Revolve => "revolved ",
            Work::Cable => "laid a cable",
            Work::CableOnPlace => "Cable added as a body of its own",
        }
    }

    /// What it ends with when the document was changed under it.
    fn changed(self) -> &'static str {
        match self {
            Work::Merge => " not merged: the model changed while it was being merged",
            Work::StraightCut | Work::DrawnCut => {
                "not cut: the model changed while it was being cut"
            }
            Work::Split | Work::SplitMasked | Work::RingCut => {
                " not split: the model changed while it was being split"
            }
            Work::Part => " not parted: the model changed while it was being parted",
            Work::Revolve => "nothing revolved: the whole model was replaced, turned or scaled",
            Work::Cable => "cable not laid: the model changed while it was being laid",
            Work::CableOnPlace => {
                "Cable not set down: the whole model was replaced, turned or scaled"
            }
        }
    }
}

fn cut_with(app: &mut Hani, shape: Shape) {
    update(app, Message::ToolChanged(Tool::Cut));
    update(app, Message::Sketch(SketchMessage::Shape(shape)));
}

/// A left drag through `points`, by the pointer's messages, waiting for
/// nothing.
fn drag(app: &mut Hani, points: &[Vector]) {
    button_down(app, points[0]);
    for position in &points[1..] {
        pointer(app, PointerEvent::Moved { position: *position, size: SIZE });
    }
    button_up(app);
}

/// The press changes nothing but the status line. The landing is one entry of
/// the history, which one undo takes back to the byte and one redo puts back.
/// What the renderer is given is what the document is meshed to afresh. And
/// with no thread, as in the browser, the document is the same one.
#[test]
fn each_lands_whole_as_one_entry() {
    for work in ALL {
        let mut left = Vec::new();
        for threads in [true, false] {
            let mut app = work.ready();
            app.long_work.threads = threads;
            app.unsaved = false;
            let mut shown = drawn(&app);
            let (before, entries) = (in_a_file(&app), app.history.stats().undo_entries);
            let (bodies, in_hand) = (app.doc.body_count(), app.doc.active());
            work.press(&mut app);
            assert_same_bytes(&in_a_file(&app), &before, "the document before it lands");
            assert!(!app.unsaved, "{work:?}: the press marked it");
            settle_long_work(&mut app);
            assert!(app.status.starts_with(work.done()), "{work:?}: {}", app.status);
            assert!(app.unsaved, "{work:?} is not marked to be saved");
            assert_eq!(app.history.stats().undo_entries, entries + 1, "{work:?}");
            let (after, in_hand_after) = (in_a_file(&app), app.doc.active());
            assert!(after != before, "{work:?} changed nothing");

            shown.extend(drawn(&app));
            shown.retain(|(body, _), mesh| app.doc.volume(*body).is_some() && !mesh.is_empty());
            app.rebuild_everything();
            let mut afresh = drawn(&app);
            afresh.retain(|_, mesh| !mesh.is_empty());
            assert!(shown == afresh, "{work:?}, threads {threads}: another mesh is drawn");

            update(&mut app, Message::Undo);
            assert_eq!(app.doc.body_count(), bodies, "{work:?}: {}", app.status);
            // Which body is in hand is no part of an entry.
            update(&mut app, Message::Outliner(OutlinerMessage::Selected(in_hand)));
            assert_same_bytes(&in_a_file(&app), &before, "the document after an undo");
            update(&mut app, Message::Redo);
            update(&mut app, Message::Outliner(OutlinerMessage::Selected(in_hand_after)));
            assert_same_bytes(&in_a_file(&app), &after, "the document after a redo");
            left.push(after);
        }
        assert_same_bytes(&left[1], &left[0], "without a thread");
    }
}

/// Stopped while it is worked on, or when its answer has come and no frame has
/// taken it: the document and what is drawn are as they were, and the same
/// press may be made again at once.
#[test]
fn a_stop_leaves_the_document_and_the_next_press_works() {
    for work in ALL {
        for at_the_end in [false, true] {
            let (mut app, hold) = work.begun();
            app.unsaved = false;
            let _ = drawn(&app);
            let (before, entries) = (in_a_file(&app), history(&app));
            if at_the_end {
                hold.let_it_work();
            }
            update(&mut app, Message::LongWorkStopped);
            update(&mut app, Message::Frame);
            assert!(!app.long_work.is_running());
            assert!(app.status.ends_with(": stopped"), "{work:?}: {}", app.status);
            assert_same_bytes(&in_a_file(&app), &before, "the document");
            assert_eq!(history(&app), entries, "{work:?}");
            assert!(!app.unsaved && drawn(&app).is_empty(), "{work:?}: something was put down");

            work.take_up(&mut app);
            work.press(&mut app);
            settle_long_work(&mut app);
            drop(hold);
            assert!(app.status.starts_with(work.done()), "{work:?}: {}", app.status);
        }
    }
}

/// A body changed, another deleted, the rows in another order, and another
/// document: each ends a merge and a cut in the next frame, with the worker
/// still at it, and stands as it was made.
#[test]
fn a_change_ends_a_merge_and_a_cut() {
    type Change = fn(&mut Hani);
    let changes: [(&str, Change); 5] = [
        ("a mask", |app| update(app, Message::Mask(MaskMessage::AllApplied))),
        ("an undo", |app| update(app, Message::Undo)),
        ("the other body deleted", |app| {
            update(app, Message::Outliner(OutlinerMessage::Selected(another(app))));
            update(app, Message::Outliner(OutlinerMessage::Deleted));
            assert_eq!(app.doc.body_count(), 1, "{}", app.status);
        }),
        ("a body put between", |app| {
            update(app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)))
        }),
        ("a new document", |app| {
            app.unsaved = false;
            update(app, Message::Document(DocumentMessage::NewSculpt));
        }),
    ];
    for work in OF_BODIES {
        for (what, change) in changes {
            let (mut app, hold) = work.begun();
            change(&mut app);
            let (changed, entries) = (in_a_file(&app), history(&app));
            it_ends_now(&mut app, work.changed());
            drop(hold);
            update(&mut app, Message::Frame);
            assert_same_bytes(&in_a_file(&app), &changed, what);
            assert_eq!(history(&app), entries, "{work:?}, {what}");
        }
    }
}

/// A cable laid into the body in hand is of that body and of the history: a
/// stroke on it, an undo and another document end it and stand as they were
/// made. Another workspace, or another body in hand, does not, and it lands on
/// the body it was laid along.
#[test]
fn a_change_ends_a_long_cable_and_another_workspace_does_not() {
    type Change = fn(&mut Hani);
    let ends: [(&str, Change); 3] = [
        ("a stroke", |app| {
            update(app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
            update(app, Message::Sketch(SketchMessage::StrokeShape(None)));
            stroke(app, -30.0);
        }),
        ("an undo", |app| update(app, Message::Undo)),
        ("a new document", |app| {
            app.unsaved = false;
            update(app, Message::Document(DocumentMessage::NewSculpt));
        }),
    ];
    for (what, change) in ends {
        let (mut app, hold) = Work::Cable.begun();
        change(&mut app);
        let (changed, entries) = (in_a_file(&app), history(&app));
        it_ends_now(&mut app, Work::Cable.changed());
        assert!(app.on_its_way().is_none(), "{what}: the cable is still drawn");
        drop(hold);
        update(&mut app, Message::Frame);
        assert_same_bytes(&in_a_file(&app), &changed, what);
        assert_eq!(history(&app), entries, "{what}");
    }

    let (mut app, hold) = Work::Cable.begun();
    let (shown, cuts) = app.on_its_way().expect("the cable is not drawn while it is laid");
    assert!(!shown.is_empty() && !cuts);
    // How far it is, on every frame, and not the prompt for the next line.
    for _ in 0..2 {
        update(&mut app, Message::Frame);
        assert_eq!(app.status_line().0, "laying the cable 0%");
    }
    let (body, other) = (app.doc.active(), another(&app));
    let was = app.doc.volume(body).expect("it is there").duplicated(glam::IVec3::ZERO);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(other)));
    let_it_land(&mut app, hold);
    assert!(app.status.starts_with(Work::Cable.done()), "{}", app.status);
    assert_eq!(app.doc.active(), other, "the body in hand went");
    assert!(app.on_its_way().is_none(), "still drawn");
    let now = app.doc.volume(body).expect("it is there");
    assert!(!hani_core::testing::same_field(now, &was), "it was laid on another body");
}

/// The bodies are all watched, by what they are made of and not by the
/// history alone: a mask's slider still held on the other body has written no
/// entry, and ends it. A row renamed or hidden has written one, and does not.
#[test]
fn a_merge_and_a_cut_are_of_what_every_body_is_made_of() {
    for work in OF_BODIES {
        let (mut app, _hold) = work.begun();
        let other = another(&app);
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(other)));
        let entries = app.history.revision();
        update(&mut app, Message::Mask(MaskMessage::AmountChanged(0.6)));
        assert_eq!(app.history.revision(), entries, "the slider wrote an entry");
        it_ends_now(&mut app, work.changed());

        let (mut app, hold) = work.begun();
        let (lower, entries) = (app.doc.nodes()[1].id, app.history.revision());
        update(&mut app, Message::Outliner(OutlinerMessage::RenameBegan(lower)));
        update(&mut app, Message::Outliner(OutlinerMessage::RenameEdited("Head".into())));
        update(&mut app, Message::Outliner(OutlinerMessage::RenameSubmitted));
        update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(lower)));
        assert_ne!(app.history.revision(), entries, "no entry was written");
        let_it_land(&mut app, hold);
        assert!(app.status.starts_with(work.done()), "{work:?}: {}", app.status);
        assert_eq!(app.doc.node(lower).expect("it is there").name, "Head", "{work:?}");
    }
}

/// A stroke under way when the answer comes is not ended by it. It is a
/// change to what a merge, a cut or a cable laid into the body was made from,
/// and none to a revolve or a cable of its own, which wait for the pen to be up
/// and land.
#[test]
fn a_stroke_goes_on_whatever_lands() {
    for work in ALL {
        let mut app = work.ready();
        if work == Work::Merge {
            update(&mut app, Message::ToolChanged(Tool::Sculpt));
        }
        let hold = app.long_work.hold_the_next();
        work.press(&mut app);
        // From Transform, where a parted line leaves the gizmo in hand.
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        update(&mut app, Message::ToolChanged(Tool::Sculpt));
        // Not another cable.
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
        update(&mut app, Message::Sketch(SketchMessage::StrokeShape(None)));
        let entries = app.history.stats().undo_entries;
        let middle = centre_of_viewport();
        button_down(&mut app, middle);
        assert!(app.drag.is_some(), "{work:?}: no stroke was begun: {}", app.status);
        drop(hold);
        app.long_work.wait_for_the_answer();
        for step in 1..4 {
            let position = middle + Vector::new(6.0 * step as f32, 0.0);
            pointer(&mut app, PointerEvent::Moved { position, size: SIZE });
            update(&mut app, Message::Frame);
            assert!(app.drag.is_some(), "{work:?} ended the stroke");
        }
        button_up(&mut app);
        while app.rows_owed() {
            update(&mut app, Message::Frame);
        }
        update(&mut app, Message::Frame);
        assert!(!app.long_work.is_running(), "{work:?}");
        let lands = usize::from(matches!(work, Work::Revolve | Work::CableOnPlace));
        assert_eq!(app.doc.body_count(), 2 + lands, "{work:?}: {}", app.status);
        assert_eq!(app.history.stats().undo_entries, entries + 1 + lands, "{work:?}");
    }
}

/// A revolve is of no body: what is done to them while it is filled stands,
/// and it is added to them after. It is in hand only if nothing else has been
/// since.
#[test]
fn a_revolve_lands_beside_what_was_done_meanwhile() {
    let (mut app, hold) = Work::Revolve.begun();
    let_it_land(&mut app, hold);
    let made = app.doc.active();
    assert_eq!(app.doc.node(made).expect("it is there").name, "Revolved");

    let (mut app, hold) = Work::Revolve.begun();
    stroke(&mut app, -30.0);
    let kept = app.doc.active();
    let (gone, changed) = (another(&app), digest(&app));
    let_it_land(&mut app, hold);
    assert_eq!(app.doc.body_count(), 3, "{}", app.status);
    assert_eq!((app.doc.active(), digest(&app)), (kept, changed), "the body in hand went");
    update(&mut app, Message::Undo);
    assert_eq!(app.doc.body_count(), 2, "one undo does not take it away");
    assert_eq!(digest(&app), changed, "the undo was of the stroke");

    let (mut app, hold) = Work::Revolve.begun();
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(gone)));
    update(&mut app, Message::Outliner(OutlinerMessage::Deleted));
    let_it_land(&mut app, hold);
    assert_eq!(app.doc.body_count(), 2, "{}", app.status);
}

/// A merge puts its body in hand if what went into it is in hand still: another
/// body taken up meanwhile stays there, for the Delete that comes next.
#[test]
fn a_merge_leaves_in_hand_what_was_taken_up_meanwhile() {
    for taken_up in [false, true] {
        let mut app = two_bodies();
        update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
        let [upper, lower, third] = [0, 1, 2].map(|at| app.doc.nodes()[at].id);
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(upper)));
        let hold = app.long_work.hold_the_next();
        Work::Merge.press(&mut app);
        if taken_up {
            update(&mut app, Message::Outliner(OutlinerMessage::Selected(third)));
        }
        let_it_land(&mut app, hold);
        assert!(app.doc.node(upper).is_none(), "{}", app.status);
        assert_eq!(app.doc.active(), if taken_up { third } else { lower });
        update(&mut app, Message::Outliner(OutlinerMessage::Deleted));
        assert_eq!(app.doc.node(lower).is_some(), taken_up, "the wrong body was deleted");
    }
}

/// A Dynamic brush goes by the model's size, and a merge is no change of it to
/// the hand: the target, in hand as it lands, is larger by what went into it.
#[test]
fn a_merge_leaves_a_dynamic_brush_the_size_it_was() {
    let mut app = Work::Merge.ready();
    app.doc.active_volume_mut().seed_sphere(glam::Vec3::X * 12.0, 6.0);
    update(&mut app, Message::Brush(BrushMessage::DynamicRadius(true)));
    let hold = app.long_work.hold_the_next();
    Work::Merge.press(&mut app);
    let target = another(&app);
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(target)));
    let (radius, size) = (app.brush.radius, app.model_radius);
    let_it_land(&mut app, hold);
    assert!(app.model_radius > size, "the fixture's merge makes it no larger: {}", app.status);
    assert_eq!(app.brush.radius, radius);
}

/// The new body is asked room for beside a save's copy, by what it holds: with
/// room for no more than the document as it is, the save's copy is waited for
/// first.
#[test]
fn a_revolve_is_asked_room_for_beside_a_save() {
    for has_room in [true, false] {
        let (mut app, hold) = Work::Revolve.begun();
        let folder = Scratch::new("revolved-beside-a-save");
        let charged = charged(&app);
        let waited_for = busy_until_waited_for(&app);
        drop(app.begin_save(folder.join("held.hani")));
        with_ceiling(&mut app, charged * if has_room { 20 } else { 2 });
        app.make_room_to_change(0);
        let waited = || waited_for.load(std::sync::atomic::Ordering::Acquire);
        assert!(!waited(), "the fixture has no room for the copy alone");
        let_it_land(&mut app, hold);
        assert_eq!(app.doc.body_count(), 3, "{}", app.status);
        assert_eq!(!waited(), has_room, "whether the save was waited for");
        drop(app.settle_saves());
    }
}

/// A new body that the ceiling has no room for is not put in the document.
#[test]
fn a_revolve_past_the_ceiling_is_refused() {
    let (mut app, hold) = Work::Revolve.begun();
    let (bodies, no_room) = (app.doc.body_count(), charged(&app));
    let revision = app.history.revision();
    with_ceiling(&mut app, no_room);
    let_it_land(&mut app, hold);
    assert_eq!(app.doc.body_count(), bodies, "{}", app.status);
    assert!(app.status.contains("ceiling"), "{}", app.status);
    assert_eq!(app.history.revision(), revision);
}

/// Another document, or this one at another voxel size, has no place for it.
#[test]
fn a_revolve_is_not_put_in_another_document() {
    let (mut app, _hold) = Work::Revolve.begun();
    app.unsaved = false;
    update(&mut app, Message::Document(DocumentMessage::NewSculpt));
    let new = in_a_file(&app);
    it_ends_now(&mut app, Work::Revolve.changed());
    assert_same_bytes(&in_a_file(&app), &new, "the new document");
    assert!(!app.unsaved);
}

/// The workbench has the document aside: the answer is put by, the piece is
/// left alone, and it lands in the document when that is back.
#[test]
fn each_waits_for_the_workbench_to_be_left() {
    for work in ALL {
        let mut stayed = work.ready();
        work.press(&mut stayed);
        settle_long_work(&mut stayed);
        // The same way after it: the bench puts an insert away.
        bench(&mut stayed, WorkbenchMessage::Opened(Piece::Ball));
        bench(&mut stayed, WorkbenchMessage::Left);

        let (mut app, hold) = work.begun();
        bench(&mut app, WorkbenchMessage::Opened(Piece::Ball));
        assert!(app.on_the_bench(), "{}", app.status);
        let piece = in_a_file(&app);
        let_it_come_and_wait(&mut app, hold);
        assert_same_bytes(&in_a_file(&app), &piece, "the piece on the bench");
        bench(&mut app, WorkbenchMessage::Left);
        it_lands_now(&mut app);
        assert!(app.status.starts_with(work.done()), "{work:?}: {}", app.status);
        assert_same_bytes(&in_a_file(&app), &in_a_file(&stayed), "the document");
    }
}

/// While another long work runs a press is refused, at once and saying what
/// runs, and that one is not lost by it. A cut, a revolve and a cable whose line
/// is kept up in Edit keep it, for the press that comes after.
#[test]
fn a_press_while_another_runs_is_refused_and_keeps_the_line() {
    for work in ALL {
        for edit in [false, true] {
            let drawn = [
                Work::StraightCut,
                Work::DrawnCut,
                Work::Part,
                Work::Revolve,
                Work::Cable,
                Work::CableOnPlace,
            ];
            if edit && !drawn.contains(&work) {
                continue;
            }
            let mut app = work.ready();
            update(&mut app, Message::Sketch(SketchMessage::Edit(edit)));
            update(&mut app, Message::Sketch(SketchMessage::RevolveEdit(edit)));
            update(&mut app, Message::Sketch(SketchMessage::PartEdit(edit)));
            update(&mut app, Message::Sketch(SketchMessage::StrokeEdit(edit)));
            let hold = app.long_work.hold_the_next();
            update(&mut app, Message::SmoothBody(SmoothBodyMessage::Applied));
            work.press(&mut app);
            if edit {
                // As a cable that was cut would leave it, and this one adds.
                app.inserts.cut = true;
                update(&mut app, Message::Sketch(SketchMessage::Apply));
                assert!(app.sketch.sketcher.editing(), "{work:?}: the line went");
                assert!(app.inserts.cut, "{work:?}: a refusal changed what is in hand");
            }
            assert!(app.status.starts_with("still smoothing "), "{work:?}: {}", app.status);
            if work == Work::Split {
                // Its card stays up, and the answer waits for it.
                assert!(app.question.is_some());
                update(&mut app, Message::Outliner(OutlinerMessage::SplitCancelled));
            }
            let_it_land(&mut app, hold);
            assert!(app.status.starts_with("smoothed "), "{work:?}: {}", app.status);
            if edit {
                update(&mut app, Message::Sketch(SketchMessage::Apply));
                settle_long_work(&mut app);
                assert!(app.status.starts_with(work.done()), "{work:?}: {}", app.status);
            }
        }
    }
}

/// What cannot be done is said at the press and nothing is begun: a cut that
/// comes near no body, and a revolve in a document that holds no more.
#[test]
fn what_cannot_be_done_is_said_at_the_press() {
    let mut app = Work::StraightCut.ready();
    // Far enough off that the line is well clear of the bodies' bricks.
    app.camera.distance *= 4.0;
    app.publish_camera();
    drag(&mut app, &[Vector::new(80.0, 10.0), Vector::new(720.0, 10.0)]);
    assert!(!app.long_work.is_running());
    assert_eq!(app.status, "the cut missed the model");

    let mut app = Work::Revolve.ready();
    while app.doc.body_count() < hani_core::MAX_BODIES {
        let empty = Volume::new(app.doc.voxel_size());
        app.doc.add_body("Full".to_string(), empty);
    }
    Work::Revolve.press(&mut app);
    assert!(!app.long_work.is_running());
    assert!(app.status.starts_with("could not add Revolved: "), "{}", app.status);
}

/// Split's walk puts nothing in the document: it raises the card when it lands,
/// and stopped, or with the body changed meanwhile, it raises none.
#[test]
fn the_walk_for_parts_raises_the_card_when_it_lands() {
    let ready = || {
        let mut app = Work::Split.ready();
        update(&mut app, Message::Outliner(OutlinerMessage::SplitCancelled));
        app.unsaved = false;
        app
    };
    for ends in ["landed", "stopped", "changed"] {
        let mut app = ready();
        let (before, entries) = (in_a_file(&app), app.history.stats());
        let hold = app.long_work.hold_the_next();
        update(&mut app, Message::Outliner(OutlinerMessage::Split));
        assert!(app.long_work.is_running() && app.question.is_none(), "{}", app.status);
        match ends {
            "landed" => let_it_land(&mut app, hold),
            "stopped" => {
                hold.let_it_work();
                update(&mut app, Message::LongWorkStopped);
                update(&mut app, Message::Frame);
            }
            _ => {
                update(&mut app, Message::Mask(MaskMessage::AllApplied));
                it_ends_now(&mut app, "the model changed while its parts were looked for");
                assert!(app.question.is_none());
                continue;
            }
        }
        assert_eq!(app.question.is_some(), ends == "landed", "{ends}: {}", app.status);
        assert_same_bytes(&in_a_file(&app), &before, "the document");
        assert_eq!(app.history.stats(), entries, "{ends}");
        assert!(!app.unsaved, "{ends}");
    }
}

/// How many voxels of every body are inside it.
fn solid_in_all(app: &Hani) -> usize {
    app.doc.bodies().map(|(_, volume)| hani_core::testing::solid_voxels(volume)).sum()
}

/// Split's card holds a plan of the body as it was found. The puck's buttons
/// do nothing behind it (issue 655), and if anything else came to change the
/// body there, as what a button runs does here, a Yes after it is refused
/// and the card goes: a redo under it brought back clay the plan does not
/// name, which the split then left out (issue 784). What is no change of a
/// body's content, a name put back, does not end it.
#[test]
fn a_card_is_not_answered_with_a_plan_of_what_has_changed() {
    type Change = fn(&mut Hani);
    // A body more, merged into the one the card is of, clear of it.
    let grown: Change = |app| {
        let body = app.doc.active();
        update(app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
        let more = app.doc.active();
        update(app, Message::Outliner(OutlinerMessage::Selected(body)));
        for (over, fraction) in [(0, 0.5), (1, 0.9)] {
            update(app, Message::Outliner(OutlinerMessage::RowDragged { over, fraction }));
        }
        button_up(app);
        update(app, Message::Outliner(OutlinerMessage::Selected(more)));
        merge_down(app);
        assert_eq!(app.doc.active(), body, "{}", app.status);
    };
    let sculpted: Change = |app| stroke(app, 0.0);
    let masked: Change = |app| update(app, Message::Mask(MaskMessage::AllApplied));
    let painted: Change = |app| {
        update(app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
        update(app, Message::Painting(PaintingMessage::Coated));
    };
    let renamed: Change = |app| {
        let body = app.doc.active();
        update(app, Message::Outliner(OutlinerMessage::RenameBegan(body)));
        update(app, Message::Outliner(OutlinerMessage::RenameEdited("Head".into())));
        update(app, Message::Outliner(OutlinerMessage::RenameSubmitted));
    };
    for (what, change, splits) in [
        ("a part more", grown, false),
        ("a stroke", sculpted, false),
        ("a mask", masked, false),
        ("a coat of paint", painted, false),
        ("a name", renamed, true),
    ] {
        for (button, undone_first) in [(ButtonAction::Undo, false), (ButtonAction::Redo, true)] {
            let says = format!("{button:?} of {what}");
            let mut app = in_two_pieces();
            let (source, entries) = (app.doc.active(), app.history.revision());
            change(&mut app);
            assert_ne!(app.history.revision(), entries, "{says}: it was not made");
            if undone_first {
                update(&mut app, Message::Undo);
            }
            update(&mut app, Message::Outliner(OutlinerMessage::Selected(source)));
            look_for_parts(&mut app);
            assert!(app.question.is_some(), "{says}: {}", app.status);
            let entries = app.history.revision();
            press_the_puck(&mut app, button);
            assert_eq!(app.history.revision(), entries, "{says}: it acted behind the card");
            app.run_puck_button(button);
            assert_ne!(app.history.revision(), entries, "{says}: it did nothing");

            let (before, solid, entries) = (in_a_file(&app), solid_in_all(&app), history(&app));
            update(&mut app, Message::Outliner(OutlinerMessage::SplitConfirmed));
            assert!(app.question.is_none(), "{says}: the card stays up");
            let begun = app.long_work.is_running();
            if begun {
                settle_long_work(&mut app);
            }
            assert_eq!(solid_in_all(&app), solid, "{says}: clay came or went");
            assert_eq!(begun, splits, "{says}: {}", app.status);
            if splits {
                assert_eq!(app.doc.body_count(), 2, "{says}: {}", app.status);
                continue;
            }
            let refused = "not split: the model changed while it was being split";
            assert!(app.status.ends_with(refused), "{says}: {}", app.status);
            assert_same_bytes(&in_a_file(&app), &before, &says);
            assert_eq!(history(&app), entries, "{says}");
        }
    }
}

/// A file chosen while the card is up, in a chooser opened before it, is
/// another document, whose first body has the id the card names. The card goes
/// with the document it was of.
#[test]
fn the_card_goes_with_its_document() {
    let folder = Scratch::new("split-card-open");
    let path = folder.join("other.hani");
    in_two_pieces().save_project(&path);

    let mut app = in_two_pieces();
    stroke(&mut app, 0.0);
    app.unsaved = false;
    update(&mut app, Message::Document(DocumentMessage::OpenRequested));
    look_for_parts(&mut app);
    let source = app.asked_to_split().expect("the card").source;
    let documents = app.documents;
    update(&mut app, Message::Document(DocumentMessage::OpenChosen(Some(path))));
    assert_ne!(app.documents, documents, "it was not opened: {}", app.status);
    assert!(app.doc.volume(source).is_some(), "the card names no body of the other document");
    assert!(app.question.is_none(), "the card of the document that went is up");

    let (before, entries) = (in_a_file(&app), history(&app));
    update(&mut app, Message::Outliner(OutlinerMessage::SplitConfirmed));
    assert!(!app.long_work.is_running(), "{}", app.status);
    assert_same_bytes(&in_a_file(&app), &before, "the other document");
    assert_eq!(history(&app), entries);
}

/// What only the work finds out is said when it lands, with the document as it
/// was: and a ring that does not go round is there still, to be moved.
#[test]
fn a_body_that_cannot_be_divided_is_left_whole() {
    for work in [Work::RingCut, Work::Part] {
        let mut app = work.ready();
        if work == Work::RingCut {
            let (body, across) = (app.doc.active(), glam::Vec3::X);
            set_proposal(&mut app, body, &Disc::round(across * 2.0, across, 2.0));
        } else {
            app.camera.distance *= 4.0;
            app.publish_camera();
        }
        app.unsaved = false;
        let (before, entries) = (in_a_file(&app), app.history.stats());
        if work == Work::RingCut {
            work.press(&mut app);
        } else {
            drag(&mut app, &[Vector::new(80.0, 10.0), Vector::new(720.0, 10.0)]);
        }
        settle_long_work(&mut app);
        let says = match work {
            Work::RingCut => "not split: the ring does not go all the way round",
            _ => "not parted: the line misses",
        };
        assert!(app.status.starts_with(says), "{}", app.status);
        assert_same_bytes(&in_a_file(&app), &before, "the document");
        assert_eq!(app.history.stats(), entries, "{work:?}");
        assert!(!app.unsaved, "{work:?}");
        assert_eq!(app.ring_cut.proposal.is_some(), work == Work::RingCut, "{work:?}");
    }
}

/// The parts are in hand if what they are of was, and another body taken up
/// meanwhile stays there.
#[test]
fn a_split_leaves_in_hand_what_was_taken_up_meanwhile() {
    for taken_up in [false, true] {
        let (mut app, hold) = Work::SplitMasked.begun();
        let other = another(&app);
        if taken_up {
            update(&mut app, Message::Outliner(OutlinerMessage::Selected(other)));
        }
        let_it_land(&mut app, hold);
        let first = app.doc.nodes()[0].id;
        assert!(app.doc.node(first).expect("a row").name.ends_with(" masked"));
        assert_eq!(app.doc.active(), if taken_up { other } else { first }, "{}", app.status);
    }
}

/// What hides a body: its own eye, or that of the folder it is in.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hidden {
    ByItsEye,
    ByItsFolder,
}

impl Hidden {
    /// Two bodies, the one in hand in a folder if it is that which hides it.
    fn ready(self) -> (Hani, NodeId) {
        let mut app = two_bodies();
        let body = app.doc.active();
        if self == Hidden::ByItsFolder {
            update(&mut app, Message::Outliner(OutlinerMessage::Grouped));
            update(&mut app, Message::Outliner(OutlinerMessage::Selected(body)));
        }
        (app, body)
    }

    /// Close the eye, and give the row it is of.
    fn hide(self, app: &mut Hani, body: NodeId) -> NodeId {
        let folder = app.doc.nodes().iter().find(|node| node.volume().is_none());
        let row = folder.map_or(body, |folder| folder.id);
        assert_eq!(row != body, self == Hidden::ByItsFolder);
        update(app, Message::Outliner(OutlinerMessage::VisibilityToggled(row)));
        assert!(!app.doc.node(row).expect("a row").visible, "not hidden: {}", app.status);
        row
    }
}

/// Undo to where the history had `entries` and the file was `before`, and redo
/// to where it is now: none refused, and the same bytes, once the body in hand
/// is picked again (a pick is no entry). Gives what each step said, in order.
fn walked(app: &mut Hani, entries: usize, before: &[u8], what: &str) -> Vec<String> {
    let (now, in_hand) = (in_a_file(app), app.doc.active());
    let more = app.history.stats().undo_entries - entries;
    assert!(more > 1, "{what} did nothing: {}", app.status);
    let mut said = Vec::new();
    for _ in 0..more {
        update(app, Message::Undo);
        assert!(!app.status.is_a_refusal(), "{what}: {}", app.status);
        said.push(app.status.to_string());
    }
    assert_same_bytes(&in_a_file(app), before, what);
    for _ in 0..more {
        update(app, Message::Redo);
        assert!(!app.status.is_a_refusal(), "{what}: {}", app.status);
        said.push(app.status.to_string());
    }
    update(app, Message::Outliner(OutlinerMessage::Selected(in_hand)));
    assert_same_bytes(&in_a_file(app), &now, what);
    said
}

/// What is done to a body that is hidden is undone: the undo shows the body and
/// says so, and what is under it is undone after it. Until issue 908 it was
/// refused, and with it all that was under it.
#[test]
fn an_edit_of_a_hidden_body_is_undone_in_view() {
    let edits = [
        Message::Coats(CoatsMessage::BaseCoat),
        Message::Coats(CoatsMessage::Zenithal),
        Message::Coats(CoatsMessage::VarnishCoat),
        Message::Layers(LayersMessage::Added),
        Message::Mask(MaskMessage::AllApplied),
        Message::Mask(MaskMessage::Inverted),
        Message::Mask(MaskMessage::Cleared),
    ];
    for edit in edits {
        for hidden in [Hidden::ByItsEye, Hidden::ByItsFolder] {
            let what = format!("{edit:?}, {hidden:?}");
            let (mut app, body) = hidden.ready();
            let (before, entries) = (in_a_file(&app), app.history.stats().undo_entries);
            let row = hidden.hide(&mut app, body);
            update(&mut app, Message::Outliner(OutlinerMessage::Selected(body)));
            update(&mut app, edit.clone());

            let name = app.doc.node(row).expect("a row").name.clone();
            update(&mut app, Message::Undo);
            let at = app.doc.index_of(body).expect("the body");
            assert!(app.drawn_nodes()[at], "{what}: undone out of sight");
            update(&mut app, Message::Redo);
            let said = walked(&mut app, entries, &before, &what);
            assert!(said[0].contains(&format!("; showing {name}")), "{what}: {}", said[0]);
            assert!(!said[1].contains("; showing"), "{what}: {}", said[1]);
            assert!(said[3].contains(&format!("; hiding {name}")), "{what}: {}", said[3]);
            assert!(!app.doc.node(row).expect("a row").visible, "{what}: the redo left it shown");
        }
    }

    // A body put beside it and taken away again opens nothing.
    let (mut app, body) = Hidden::ByItsFolder.ready();
    let (before, entries) = (in_a_file(&app), app.history.stats().undo_entries);
    Hidden::ByItsFolder.hide(&mut app, body);
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(body)));
    update(&mut app, Message::Outliner(OutlinerMessage::Duplicated));
    let said = walked(&mut app, entries, &before, "a duplicate");
    assert!(!said[0].contains("showing"), "{}", said[0]);
}

/// Solo stays on over an undo that opens an eye, and the status line does not say
/// that a body is shown which solo hides; one that solo shows is said as it is.
#[test]
fn an_undo_under_solo_says_what_solo_hides() {
    for hidden in [Hidden::ByItsEye, Hidden::ByItsFolder] {
        let (mut app, body) = hidden.ready();
        let other = another(&app);
        let row = hidden.hide(&mut app, body);
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(body)));
        update(&mut app, Message::Mask(MaskMessage::Inverted));
        update(&mut app, Message::Outliner(OutlinerMessage::SoloEntered(other)));
        update(&mut app, Message::Undo);
        assert_eq!(app.solo, Some(other), "{hidden:?}: {}", app.status);
        let said = format!("; showing {}, hidden by solo", app.body_name(row));
        assert!(app.status.contains(&said), "{hidden:?}: {}", app.status);

        update(&mut app, Message::Outliner(OutlinerMessage::SoloExited));
        update(&mut app, Message::Redo);
        assert!(!app.status.contains("solo"), "{hidden:?}: {}", app.status);
    }

    // A step may show several bodies, and solo hide some of them.
    let mut app = two_bodies();
    let (body, other) = (app.doc.active(), another(&app));
    let step = hani_core::Applied { touched: body, opened: vec![body, other], closed: vec![] };
    let (first, second) = (app.body_name(body), app.body_name(other));
    assert_eq!(app.eyes_said(&step), format!("; showing {first}, {second}"));
    update(&mut app, Message::Outliner(OutlinerMessage::SoloEntered(other)));
    let said = format!("; showing {second}; showing {first}, hidden by solo");
    assert_eq!(app.eyes_said(&step), said);
}

/// A body named or hidden while a work on it runs does not end the work: it
/// lands, and it and all before it is undone and redone to the byte.
#[test]
fn what_lands_on_a_body_hidden_meanwhile_is_undone_and_redone() {
    let coat = Message::Coats(crate::app::CoatsMessage::Spongechop);
    let smooth = Message::SmoothBody(SmoothBodyMessage::Applied);
    let works = OF_BODIES.into_iter().chain([Work::Cable, Work::CableOnPlace]);
    let presses: Vec<(Option<Work>, Option<Message>)> = works
        .map(|work| (Some(work), None))
        .chain([(None, Some(coat)), (None, Some(smooth))])
        .collect();
    for (work, message) in presses {
        for hidden in [Hidden::ByItsEye, Hidden::ByItsFolder] {
            // A merge is into the body below, which is in no folder here.
            if (work, hidden) == (Some(Work::Merge), Hidden::ByItsFolder) {
                continue;
            }
            let what = format!("{work:?} {message:?}, {hidden:?}");
            let (mut app, body) = hidden.ready();
            if work == Some(Work::Split) {
                app.doc.active_volume_mut().seed_sphere(glam::Vec3::X * 16.0, 4.0);
                app.remesh_dirty();
            }
            if let Some(work) = work {
                work.take_up(&mut app);
            }
            let changed = if work == Some(Work::Merge) { app.doc.nodes()[1].id } else { body };
            let hold = app.long_work.hold_the_next();
            if let Some(work) = work {
                work.press(&mut app);
            }
            if let Some(message) = message.clone() {
                update(&mut app, message);
            }
            assert!(app.long_work.is_running(), "{what}: {}", app.status);
            let (before, entries) = (in_a_file(&app), app.history.stats().undo_entries);
            update(&mut app, Message::Outliner(OutlinerMessage::RenameBegan(changed)));
            update(&mut app, Message::Outliner(OutlinerMessage::RenameEdited("Head".into())));
            update(&mut app, Message::Outliner(OutlinerMessage::RenameSubmitted));
            hidden.hide(&mut app, changed);
            let_it_land(&mut app, hold);
            assert!(!app.status.is_a_refusal(), "{what}: {}", app.status);
            let now = app.history.stats().undo_entries;
            assert_eq!(now, entries + 3, "{what}: {}", app.status);
            walked(&mut app, entries, &before, &what);
        }
    }
}
