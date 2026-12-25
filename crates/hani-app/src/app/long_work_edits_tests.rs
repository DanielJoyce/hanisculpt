// SPDX-License-Identifier: AGPL-3.0-only

//! The merge, the cuts, the splits and the revolve as long works (issue 679): what each
//! leaves, and what may happen to the document between the press and the
//! landing. What holds of every long work, whichever it is, is in
//! `long_work_tests.rs`, whose document and helpers these use.

use hani_core::PrimitiveKind;
use hani_core::sever::Disc;
use hani_core::testing::assert_same_bytes;
use iced::Vector;

use super::super::ring_cut::CutWay;
use super::super::ring_cut::tests::{set_proposal, take_up_part};
use super::super::test_support::*;
use super::super::workbench::Piece;
use super::super::{Hani, Tool};
use super::long_work_tests::*;
use super::*;
use crate::message::{
    Message, PointerEvent, RevolveMessage, RingMessage, SketchMessage, SmoothBodyMessage,
    WorkbenchMessage, Workspace,
};
use crate::sketch::Shape;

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
const ALL: [Work; 8] = [
    Work::Merge,
    Work::StraightCut,
    Work::DrawnCut,
    Work::Split,
    Work::SplitMasked,
    Work::Part,
    Work::RingCut,
    Work::Revolve,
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
                update(app, Message::BodySelected(upper));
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
        }
    }

    /// What begins it: the row's button, or the drag's release.
    fn press(self, app: &mut Hani) {
        let middle = centre_of_viewport();
        match self {
            Work::Merge => update(app, Message::BodyMergedDown),
            Work::Split => update(app, Message::BodySplitConfirmed),
            Work::SplitMasked => update(app, Message::BodySplitMasked),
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
            update(&mut app, Message::BodySelected(in_hand));
            assert_same_bytes(&in_a_file(&app), &before, "the document after an undo");
            update(&mut app, Message::Redo);
            update(&mut app, Message::BodySelected(in_hand_after));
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
            let (before, entries) = (in_a_file(&app), app.history.stats());
            if at_the_end {
                hold.let_it_work();
            }
            update(&mut app, Message::LongWorkStopped);
            update(&mut app, Message::Frame);
            assert!(!app.long_work.is_running());
            assert!(app.status.ends_with(": stopped"), "{work:?}: {}", app.status);
            assert_same_bytes(&in_a_file(&app), &before, "the document");
            assert_eq!(app.history.stats(), entries, "{work:?}");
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
        ("a mask", |app| update(app, Message::MaskAllApplied)),
        ("an undo", |app| update(app, Message::Undo)),
        ("the other body deleted", |app| {
            update(app, Message::BodySelected(another(app)));
            update(app, Message::BodyDeleted);
            assert_eq!(app.doc.body_count(), 1, "{}", app.status);
        }),
        ("a body put between", |app| update(app, Message::PrimitiveAdded(PrimitiveKind::Cube))),
        ("a new document", |app| {
            app.unsaved = false;
            update(app, Message::NewSculpt);
        }),
    ];
    for work in OF_BODIES {
        for (what, change) in changes {
            let (mut app, hold) = work.begun();
            change(&mut app);
            let (changed, entries) = (in_a_file(&app), app.history.stats());
            it_ends_now(&mut app, work.changed());
            drop(hold);
            update(&mut app, Message::Frame);
            assert_same_bytes(&in_a_file(&app), &changed, what);
            assert_eq!(app.history.stats(), entries, "{work:?}, {what}");
        }
    }
}

/// The bodies are all watched, by what they are made of and not by the
/// history alone: a mask's slider still held on the other body has written no
/// entry, and ends it. A row renamed or hidden has written one, and does not.
#[test]
fn a_merge_and_a_cut_are_of_what_every_body_is_made_of() {
    for work in OF_BODIES {
        let (mut app, _hold) = work.begun();
        let other = another(&app);
        update(&mut app, Message::BodySelected(other));
        let entries = app.history.revision();
        update(&mut app, Message::MaskAmountChanged(0.6));
        assert_eq!(app.history.revision(), entries, "the slider wrote an entry");
        it_ends_now(&mut app, work.changed());

        let (mut app, hold) = work.begun();
        let (lower, entries) = (app.doc.nodes()[1].id, app.history.revision());
        update(&mut app, Message::BodyRenameBegan(lower));
        update(&mut app, Message::BodyRenameEdited("Head".into()));
        update(&mut app, Message::BodyRenameSubmitted);
        update(&mut app, Message::BodyVisibilityToggled(lower));
        assert_ne!(app.history.revision(), entries, "no entry was written");
        let_it_land(&mut app, hold);
        assert!(app.status.starts_with(work.done()), "{work:?}: {}", app.status);
        assert_eq!(app.doc.node(lower).expect("it is there").name, "Head", "{work:?}");
    }
}

/// A stroke under way when the answer comes is not ended by it. It is a
/// change to what a merge or a cut was made from, and none to a revolve, which
/// waits for the pen to be up and lands.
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
        update(&mut app, Message::WorkspaceChosen(Workspace::Sculpt));
        update(&mut app, Message::ToolChanged(Tool::Sculpt));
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
        let lands = usize::from(work == Work::Revolve);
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
    update(&mut app, Message::BodySelected(gone));
    update(&mut app, Message::BodyDeleted);
    let_it_land(&mut app, hold);
    assert_eq!(app.doc.body_count(), 2, "{}", app.status);
}

/// A merge puts its body in hand if what went into it is in hand still: another
/// body taken up meanwhile stays there, for the Delete that comes next.
#[test]
fn a_merge_leaves_in_hand_what_was_taken_up_meanwhile() {
    for taken_up in [false, true] {
        let mut app = two_bodies();
        update(&mut app, Message::PrimitiveAdded(PrimitiveKind::Cube));
        let [upper, lower, third] = [0, 1, 2].map(|at| app.doc.nodes()[at].id);
        update(&mut app, Message::BodySelected(upper));
        let hold = app.long_work.hold_the_next();
        Work::Merge.press(&mut app);
        if taken_up {
            update(&mut app, Message::BodySelected(third));
        }
        let_it_land(&mut app, hold);
        assert!(app.doc.node(upper).is_none(), "{}", app.status);
        assert_eq!(app.doc.active(), if taken_up { third } else { lower });
        update(&mut app, Message::BodyDeleted);
        assert_eq!(app.doc.node(lower).is_some(), taken_up, "the wrong body was deleted");
    }
}

/// A Dynamic brush goes by the model's size, and a merge is no change of it to
/// the hand: the target, in hand as it lands, is larger by what went into it.
#[test]
fn a_merge_leaves_a_dynamic_brush_the_size_it_was() {
    let mut app = Work::Merge.ready();
    app.doc.active_volume_mut().seed_sphere(glam::Vec3::X * 12.0, 6.0);
    update(&mut app, Message::DynamicRadiusToggled(true));
    let hold = app.long_work.hold_the_next();
    Work::Merge.press(&mut app);
    let target = another(&app);
    update(&mut app, Message::BodySelected(target));
    let (radius, size) = (app.brush.radius, app.model_radius);
    let_it_land(&mut app, hold);
    assert!(app.model_radius > size, "the fixture's merge makes it no larger: {}", app.status);
    assert_eq!(app.brush.radius, radius);
}

/// The new body is asked room for beside a save's copy, by what it holds: with
/// room for no more than the document as it is, the save is waited for first.
#[test]
fn a_revolve_is_asked_room_for_beside_a_save() {
    for has_room in [true, false] {
        let (mut app, hold) = Work::Revolve.begun();
        let folder = Scratch::new("revolved-beside-a-save");
        let charged = charged(&app);
        let _over = busy_until_waited_for(&app);
        drop(app.begin_save(folder.join("held.hani")));
        with_ceiling(&mut app, charged * if has_room { 20 } else { 2 });
        app.make_room_to_change(0);
        assert!(app.saves.under_way(), "the fixture has no room for the copy alone");
        let_it_land(&mut app, hold);
        assert_eq!(app.doc.body_count(), 3, "{}", app.status);
        assert_eq!(app.saves.under_way(), has_room, "whether the save was waited for");
        app.take_every_answer();
    }
}

/// Another document, or this one at another voxel size, has no place for it.
#[test]
fn a_revolve_is_not_put_in_another_document() {
    let (mut app, _hold) = Work::Revolve.begun();
    app.unsaved = false;
    update(&mut app, Message::NewSculpt);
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
/// runs, and that one is not lost by it. A cut and a revolve whose line is
/// kept up in Edit keep it, for the press that comes after.
#[test]
fn a_press_while_another_runs_is_refused_and_keeps_the_line() {
    for work in ALL {
        for edit in [false, true] {
            let drawn = [Work::StraightCut, Work::DrawnCut, Work::Part, Work::Revolve];
            if edit && !drawn.contains(&work) {
                continue;
            }
            let mut app = work.ready();
            update(&mut app, Message::Sketch(SketchMessage::Edit(edit)));
            update(&mut app, Message::Sketch(SketchMessage::RevolveEdit(edit)));
            update(&mut app, Message::Sketch(SketchMessage::PartEdit(edit)));
            let hold = app.long_work.hold_the_next();
            update(&mut app, Message::SmoothBody(SmoothBodyMessage::Applied));
            work.press(&mut app);
            if edit {
                update(&mut app, Message::Sketch(SketchMessage::Apply));
                assert!(app.sketch.sketcher.editing(), "{work:?}: the line went");
            }
            assert!(app.status.starts_with("still smoothing "), "{work:?}: {}", app.status);
            if work == Work::Split {
                // Its card stays up, and the answer waits for it.
                assert!(app.pending_split.is_some());
                update(&mut app, Message::BodySplitCancelled);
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
        update(&mut app, Message::BodySplitCancelled);
        app.unsaved = false;
        app
    };
    for ends in ["landed", "stopped", "changed"] {
        let mut app = ready();
        let (before, entries) = (in_a_file(&app), app.history.stats());
        let hold = app.long_work.hold_the_next();
        update(&mut app, Message::BodySplit);
        assert!(app.long_work.is_running() && app.pending_split.is_none(), "{}", app.status);
        match ends {
            "landed" => let_it_land(&mut app, hold),
            "stopped" => {
                hold.let_it_work();
                update(&mut app, Message::LongWorkStopped);
                update(&mut app, Message::Frame);
            }
            _ => {
                update(&mut app, Message::MaskAllApplied);
                it_ends_now(&mut app, "the model changed while its parts were looked for");
                assert!(app.pending_split.is_none());
                continue;
            }
        }
        assert_eq!(app.pending_split.is_some(), ends == "landed", "{ends}: {}", app.status);
        assert_same_bytes(&in_a_file(&app), &before, "the document");
        assert_eq!(app.history.stats(), entries, "{ends}");
        assert!(!app.unsaved, "{ends}");
    }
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
            update(&mut app, Message::BodySelected(other));
        }
        let_it_land(&mut app, hold);
        let first = app.doc.nodes()[0].id;
        assert!(app.doc.node(first).expect("a row").name.ends_with(" masked"));
        assert_eq!(app.doc.active(), if taken_up { other } else { first }, "{}", app.status);
    }
}
