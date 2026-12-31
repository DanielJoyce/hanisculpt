// SPDX-License-Identifier: AGPL-3.0-only

//! Which body is in hand after an undo and a redo, for every operation that
//! puts another one there, by the application's messages (issue 811). The
//! rule itself, over any run of them, is in `hani_core`, `undo/hand_tests.rs`.

use hani_core::combine::BoolOp;
use hani_core::{NodeId, PrimitiveKind};

use super::test_support::{
    app, land_what_was_begun, look_for_parts, merge_down, press_the_puck, split_the_mask_off,
    update,
};
use super::{Hani, Tool};
use crate::app::{HollowMessage, OutlinerMessage, Workspace, WorkspaceMessage};
use crate::message::Message;
use crate::spacemouse::ButtonAction;

/// Three bodies, the middle one in hand.
fn three() -> Hani {
    let mut app = app();
    for kind in [PrimitiveKind::Cube, PrimitiveKind::Sphere] {
        update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveAdded(kind)));
    }
    let middle = app.doc.nodes()[1].id;
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(middle)));
    app
}

/// The body in hand put in a folder: the folder.
fn grouped(app: &mut Hani) -> NodeId {
    update(app, Message::Outliner(OutlinerMessage::Grouped));
    let at = app.doc.index_of(app.doc.active()).expect("the body in hand has a row");
    app.doc.nodes()[at - 1].id
}

/// Combined with the row below it, and the second row of the two in hand:
/// the first is the base, which holds what the bake makes.
fn combined(app: &mut Hani) -> NodeId {
    update(app, Message::Boolean(super::BooleanMessage::WithBelow(BoolOp::Cut)));
    let folder = app.doc.nodes().iter().find(|row| !row.is_body()).expect("a folder").id;
    let at = app.doc.index_of(folder).expect("its row");
    let second = app.doc.nodes()[at + 2].id;
    update(app, Message::Outliner(OutlinerMessage::Selected(second)));
    folder
}

fn masked(app: &mut Hani) {
    hani_core::testing::mask_where(app.doc.active_volume_mut(), |world| world.y > 0.0);
}

type Step = fn(&mut Hani);

/// The operations that put another body in hand: what is made ready first,
/// and the operation.
const MOVES: [(&str, Step, Step); 10] = [
    (
        "add",
        |_| (),
        |app| update(app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube))),
    ),
    ("duplicate", |_| (), |app| update(app, Message::Outliner(OutlinerMessage::Duplicated))),
    ("delete", |_| (), |app| update(app, Message::Outliner(OutlinerMessage::Deleted))),
    (
        "hide",
        |_| (),
        |app| update(app, Message::Outliner(OutlinerMessage::ActiveVisibilityToggled)),
    ),
    (
        "delete a folder",
        |app| {
            grouped(app);
        },
        |app| {
            let at = app.doc.index_of(app.doc.active()).expect("a row");
            let folder = app.doc.nodes()[at - 1].id;
            update(app, Message::Outliner(OutlinerMessage::FolderDeleted(folder)));
        },
    ),
    ("merge down", |_| (), merge_down),
    ("split along the mask", masked, split_the_mask_off),
    ("extract", masked, |app| update(app, Message::Hollow(HollowMessage::ExtractApplied))),
    (
        "bake",
        |app| {
            combined(app);
        },
        |app| update(app, Message::Boolean(super::BooleanMessage::Bake)),
    ),
    (
        "join what was placed",
        |app| {
            let folder = combined(app);
            let at = app.doc.index_of(folder).expect("its row");
            let [body, shape] = [1, 2].map(|on| app.doc.nodes()[at + on].id);
            app.inserts.placed = vec![super::placed::Placed::of(folder, body, shape)];
        },
        Hani::finish_placed,
    ),
];

fn in_hand(app: &Hani) -> NodeId {
    assert_eq!(app.model_radius_body, app.doc.active(), "framed by a body that is not in hand");
    app.doc.active()
}

/// Undone, the body that was in hand before is in hand, and redone the one
/// the operation left there, as often as it is done; and with another body
/// taken up since.
#[test]
fn an_undo_puts_the_body_back_in_hand_that_was_before_the_operation() {
    for (what, make_ready, operate) in MOVES {
        let mut app = three();
        make_ready(&mut app);
        let before = in_hand(&app);
        operate(&mut app);
        let after = in_hand(&app);
        assert_ne!(before, after, "{what} left the hand where it was: {}", app.status);
        for turn in 0..2 {
            update(&mut app, Message::Undo);
            assert_eq!(in_hand(&app), before, "{what} undone, turn {turn}: {}", app.status);
            update(&mut app, Message::Redo);
            assert_eq!(in_hand(&app), after, "{what} redone, turn {turn}: {}", app.status);
        }
        let third = app.doc.nodes().iter().rfind(|row| row.is_body() && row.id != after);
        let Some(third) = third.map(|row| row.id) else {
            panic!("{what} left one body");
        };
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(third)));
        update(&mut app, Message::Undo);
        assert_eq!(in_hand(&app), before, "{what} undone with another body in hand");
    }
}

/// What does not move the hand does not move it undone or redone either,
/// whichever body is in hand by then.
#[test]
fn an_undo_of_what_left_the_hand_alone_leaves_it_alone() {
    let mut app = three();
    let [first, middle, last] = [0, 1, 2].map(|at| app.doc.nodes()[at].id);
    let folder = grouped(&mut app);
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(last)));
    update(&mut app, Message::Outliner(OutlinerMessage::FolderDeleted(folder)));
    assert_eq!(in_hand(&app), last, "a delete elsewhere moved the hand");
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(first)));
    // The delete, and the folder made before it.
    for message in [Message::Undo, Message::Undo, Message::Redo, Message::Redo] {
        update(&mut app, message);
        assert_eq!(in_hand(&app), first, "{}", app.status);
    }
    assert!(app.doc.volume(middle).is_none(), "the delete was not redone");
}

/// Three bodies, the first in a folder that is in hand in Transform, with the
/// gizmo on it; and before that, `first` done with the second in hand.
fn folder_in_hand(first: Step) -> (Hani, NodeId) {
    let mut app = three();
    let [in_folder, second] = [0, 1].map(|at| app.doc.nodes()[at].id);
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(in_folder)));
    let folder = grouped(&mut app);
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(second)));
    first(&mut app);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(folder)));
    assert_eq!(app.tool, Tool::Transform);
    assert_eq!(gizmo_on(&app), Some(folder), "{}", app.status);
    assert_eq!(in_hand(&app), in_folder);
    (app, folder)
}

fn gizmo_on(app: &Hani) -> Option<NodeId> {
    app.gizmo.as_ref().map(|gizmo| gizmo.body)
}

/// Where an undo or a redo puts another body in hand, a folder in hand is put
/// down, as it is where a body is picked: the gizmo is on the body that the
/// status line names, and not on the folder, whose bodies it would move.
#[test]
fn an_undo_that_moves_the_hand_puts_a_folder_down() {
    let delete: Step = |app| update(app, Message::Outliner(OutlinerMessage::Deleted));
    let undone: Step = |app| {
        update(app, Message::Outliner(OutlinerMessage::Deleted));
        update(app, Message::Undo);
    };
    let steps: [(&str, Step, Step); 4] = [
        ("undo", delete, |app| update(app, Message::Undo)),
        ("the puck's undo", delete, |app| press_the_puck(app, ButtonAction::Undo)),
        ("redo", undone, |app| update(app, Message::Redo)),
        ("the puck's redo", undone, |app| press_the_puck(app, ButtonAction::Redo)),
    ];
    for (what, first, step) in steps {
        let (mut app, folder) = folder_in_hand(first);
        let before = in_hand(&app);
        step(&mut app);
        assert_ne!(in_hand(&app), before, "{what} left the hand: {}", app.status);
        assert!(app.status.ends_with(" in hand"), "{what}: {}", app.status);
        assert_eq!(app.gizmo_folder(), None, "{what} left {folder:?} in hand");
        assert_eq!(gizmo_on(&app), Some(in_hand(&app)), "{what}: {}", app.status);
    }
}

/// And where it leaves the hand alone the folder stays in hand, with the
/// gizmo on it.
#[test]
fn an_undo_that_leaves_the_hand_alone_leaves_a_folder_in_hand() {
    let (mut app, folder) = folder_in_hand(|_| ());
    let last = app.doc.nodes().iter().rfind(|row| row.is_body()).expect("a body").id;
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(last)));
    for message in [Message::Undo, Message::Redo] {
        update(&mut app, message);
        assert_eq!(app.gizmo_folder(), Some(folder), "{}", app.status);
        assert_eq!(gizmo_on(&app), Some(folder), "{}", app.status);
    }
}

/// The eye of the body in hand puts another in hand, and the folder down; the
/// eye of one that is not leaves the folder.
#[test]
fn hiding_the_body_in_hand_puts_a_folder_down() {
    let (mut app, folder) = folder_in_hand(|_| ());
    let last = app.doc.nodes().iter().rfind(|row| row.is_body()).expect("a body").id;
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(last)));
    assert_eq!(app.gizmo_folder(), Some(folder), "{}", app.status);
    let before = in_hand(&app);
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(folder)));
    assert_ne!(in_hand(&app), before, "{}", app.status);
    assert_eq!(app.gizmo_folder(), None, "{}", app.status);
    assert_eq!(gizmo_on(&app), Some(in_hand(&app)), "{}", app.status);
}

/// A split that is answered with another body in hand than the one it is of:
/// its parts are in hand, and the undo gives that other one back.
#[test]
fn an_undo_of_a_split_answered_with_another_body_in_hand_gives_that_one_back() {
    let mut app = three();
    merge_down(&mut app);
    let source = app.doc.active();
    look_for_parts(&mut app);
    assert!(app.question.is_some(), "no card: {}", app.status);
    let other = app.doc.nodes().iter().find(|row| row.id != source).expect("another body").id;
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(other)));
    update(&mut app, Message::Outliner(OutlinerMessage::SplitConfirmed));
    land_what_was_begun(&mut app);
    let part = in_hand(&app);
    assert!(part != source && part != other, "the split left the hand: {}", app.status);
    update(&mut app, Message::Undo);
    assert_eq!(in_hand(&app), other, "{}", app.status);
    update(&mut app, Message::Redo);
    assert_eq!(in_hand(&app), part, "{}", app.status);
}

/// The line under the model says when the hand goes to another body, which it
/// does though you have picked one since, and that the one it goes to is not
/// drawn; and says nothing of it where the hand stays.
#[test]
fn an_undo_that_moves_the_hand_says_to_which_body() {
    let mut app = three();
    let [first, middle] = [0, 1].map(|at| app.doc.nodes()[at].id);
    let middle_name = app.body_name(middle);
    let deleted = format!("deleted {middle_name}");
    update(&mut app, Message::Outliner(OutlinerMessage::Deleted));
    let after_name = app.body_name(app.doc.active());

    update(&mut app, Message::Outliner(OutlinerMessage::Selected(first)));
    update(&mut app, Message::Outliner(OutlinerMessage::SoloEntered(first)));
    update(&mut app, Message::Undo);
    let hidden = format!("undid: {deleted}; {middle_name} in hand, hidden by solo");
    assert_eq!(app.status, hidden);
    assert_eq!(app.solo, Some(first), "the undo left solo");
    update(&mut app, Message::Outliner(OutlinerMessage::SoloExited));
    update(&mut app, Message::Redo);
    assert_eq!(app.status, format!("redid: {deleted}; {after_name} in hand"));
    update(&mut app, Message::Undo);
    assert_eq!(app.status, format!("undid: {deleted}; {middle_name} in hand"));

    // Solo of the body that goes is no solo by the time it is said.
    update(&mut app, Message::Outliner(OutlinerMessage::SoloEntered(middle)));
    update(&mut app, Message::Redo);
    assert_eq!(app.status, format!("redid: {deleted}; {after_name} in hand"));
    update(&mut app, Message::Undo);

    // The hand stays, and nothing is said of it.
    let in_hand = app.active_body_name();
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(first)));
    update(&mut app, Message::Undo);
    assert_eq!(app.active_body_name(), in_hand);
    assert!(app.status.starts_with("undid: ") && !app.status.contains("in hand"), "{}", app.status);
}

/// A body with nothing in it has no brick to mesh, so that no finished mesh
/// says it is in hand again: the camera is told by the undo.
#[test]
fn an_empty_body_put_back_in_hand_is_the_one_the_camera_measures() {
    let mut app = three();
    let empty = app.doc.active();
    let voxel = app.doc.active_volume().voxel_size();
    *app.doc.active_volume_mut() = hani_core::Volume::new(voxel);
    update(&mut app, Message::Outliner(OutlinerMessage::Deleted));
    assert_ne!(in_hand(&app), empty, "{}", app.status);
    update(&mut app, Message::Undo);
    assert_eq!(in_hand(&app), empty, "{}", app.status);
}
