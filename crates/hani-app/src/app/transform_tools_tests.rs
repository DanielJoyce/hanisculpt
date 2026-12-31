// SPDX-License-Identifier: AGPL-3.0-only

//! Transform's tools taking over from each other, through the application's
//! messages: one of them in hand at a time, the part that was put down kept
//! with how it goes on, and the status line saying what was done and undone
//! (issues 721, 363, 332, 327 and 353).

use super::cut_tests::take_up_part_with_a_line;
use super::row_tests::{app, drag, line, moved, update};
use super::test_support::{land_what_was_begun, settle_long_work, with_ceiling};
use super::{Hani, Insert, Tool};
use crate::app::KeepMessage;
use crate::app::{
    AddMessage, MeasureMessage, OutlinerMessage, Rail, RevolveMessage, SketchMessage,
    StudioMessage, Workspace, WorkspaceMessage,
};
use crate::message::Message;

fn enter(app: &mut Hani, workspace: Workspace) {
    update(app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
}

fn a_box() -> Insert {
    Insert::Shape(hani_core::solid::Form::Box)
}

fn take_up_the_box(app: &mut Hani) {
    update(app, Message::Add(AddMessage::Chosen(Some(a_box()))));
}

/// Transform, on a body the gizmo is refused for, which leaves Measure.
fn refused_the_gizmo() -> Hani {
    let mut app = app();
    with_ceiling(&mut app, 1);
    enter(&mut app, Workspace::Transform);
    assert!(app.gizmo.is_none(), "the fixture has the gizmo up");
    assert_eq!(app.rail_lit(), Rail::Measure, "the fixture did not fall back to Measure");
    app
}

/// Issue 721: with the gizmo refused, Part pressed once left Measure armed
/// over it, and Part's drag was two points of a measurement. Each of the
/// rail's buttons is what is in hand after one press; the gizmo, refused,
/// is Measure again.
#[test]
fn one_press_of_the_rail_puts_measuring_down() {
    for (chosen, lit) in [
        (Rail::Part, Rail::Part),
        (Rail::Place, Rail::Place),
        (Rail::Measure, Rail::Measure),
        (Rail::Transform, Rail::Measure),
    ] {
        let mut app = refused_the_gizmo();
        update(&mut app, Message::RailChosen(chosen));
        assert_eq!(app.rail_lit(), lit, "{chosen:?} pressed");
        assert_eq!(app.measure.armed, lit == Rail::Measure, "{chosen:?} pressed");
        // And a frame later.
        update(&mut app, Message::Frame);
        assert_eq!(app.rail_lit(), lit, "{chosen:?}, a frame on");
    }
}

/// And Part's line parts, where it measured.
#[test]
fn a_line_of_part_after_measure_parts_the_body() {
    let mut app = refused_the_gizmo();
    take_up_part_with_a_line(&mut app);
    with_ceiling(&mut app, u64::MAX);
    let bodies = app.doc.body_count();
    drag(&mut app, &line([100.0, 300.0], [700.0, 300.0], 8), 1);
    settle_long_work(&mut app);
    assert_eq!(app.doc.body_count(), bodies + 1, "{}", app.status);
    assert!(app.measure.from.is_none(), "the line was measured");
}

/// Issue 363: the revolve's axis puts the part in hand down, as Part does,
/// so that the rail no longer lights Place over a press that draws the
/// revolve's line. Place takes the same part up again and puts the axis
/// away.
#[test]
fn the_axis_and_a_part_are_not_in_hand_together() {
    let mut app = app();
    enter(&mut app, Workspace::Transform);
    take_up_the_box(&mut app);
    assert_eq!(app.rail_lit(), Rail::Place);

    update(&mut app, Message::Revolve(RevolveMessage::Armed(true)));
    assert!(app.revolve.armed);
    assert!(!app.inserting(), "the part is in hand under the axis");
    assert_ne!(app.rail_lit(), Rail::Place);

    update(&mut app, Message::RailChosen(Rail::Place));
    assert_eq!(app.inserts.what, Some(a_box()), "Place took another part up");
    assert!(!app.revolve.armed, "the axis stayed up over the part");

    // A part chosen from the tab, and not by the rail.
    update(&mut app, Message::Revolve(RevolveMessage::Armed(true)));
    take_up_the_box(&mut app);
    assert!(!app.revolve.armed, "the axis stayed up over a part chosen");

    // The axis put away does not bring the part back by itself: Place does.
    update(&mut app, Message::Revolve(RevolveMessage::Armed(true)));
    update(&mut app, Message::Revolve(RevolveMessage::Armed(false)));
    assert!(!app.inserting());
}

/// The axis put up, a drag makes the revolve's body and sets no part down.
#[test]
fn the_revolve_makes_its_body_where_a_part_was_in_hand() {
    let mut app = app();
    enter(&mut app, Workspace::Transform);
    take_up_the_box(&mut app);
    update(&mut app, Message::Revolve(RevolveMessage::Armed(true)));
    update(&mut app, Message::Sketch(SketchMessage::RevolveEdit(false)));
    update(&mut app, moved([400.0, 300.0]));
    let axis = app.revolve_axis_x().expect("on screen");
    let bodies = app.doc.body_count();
    drag(&mut app, &[[axis, 210.0], [axis + 90.0, 220.0], [axis + 90.0, 380.0], [axis, 390.0]], 1);
    land_what_was_begun(&mut app);
    assert_eq!(app.doc.body_count(), bodies + 1, "{}", app.status);
    assert!(!app.inserting(), "a part is in hand after the revolve");
}

/// Issue 332: how a part goes on is each workspace's own, as the part is.
/// A lift set in Transform was Sculpt's too, whose brush then read as
/// changed though nothing of it had been.
#[test]
fn each_workspace_keeps_how_its_part_goes_on() {
    let mut app = app();
    take_up_the_box(&mut app);
    update(&mut app, Message::Add(AddMessage::LiftChanged(1.5)));
    let sculpts = app.inserts.part_setup();
    let changed = app.changed_from();

    enter(&mut app, Workspace::Transform);
    let fresh = super::adding::PartSetup::default();
    assert_eq!(app.inserts.part_setup(), fresh, "Sculpt's lift is Transform's");
    take_up_the_box(&mut app);
    update(&mut app, Message::Add(AddMessage::LiftChanged(-2.0)));
    let transforms = app.inserts.part_setup();
    assert_ne!(transforms, sculpts);

    enter(&mut app, Workspace::Paint);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(app.inserts.what, Some(a_box()));
    assert_eq!(app.inserts.part_setup(), sculpts, "Transform's lift is Sculpt's");
    assert_eq!(app.changed_from(), changed, "Sculpt's brush reads as changed");

    enter(&mut app, Workspace::Transform);
    assert_eq!(app.inserts.part_setup(), transforms, "Transform's own lift went");
}

/// Issue 327: Revert in Transform puts the part down, and the gizmo taken
/// up in its place wrote its hint over what Revert had said.
#[test]
fn revert_says_what_it_did_in_transform_as_in_sculpt() {
    let mut said = Vec::new();
    for workspace in [Workspace::Sculpt, Workspace::Transform] {
        let mut app = app();
        update(&mut app, Message::Studio(StudioMessage::PresetChosen(0)));
        let kept = app.kept_as.from.clone().expect("a brush off the palette has a name");
        let actions =
            hani_core::brush::compound::Actions { push: 0.4, inflate: 0.3, ..Default::default() };
        update(&mut app, Message::Studio(StudioMessage::ActionsChosen(actions)));
        enter(&mut app, workspace);
        if workspace == Workspace::Transform {
            update(&mut app, Message::RailChosen(Rail::Place));
        }
        update(&mut app, Message::Keep(KeepMessage::Revert));
        assert!(!app.inserting(), "{workspace:?}: a part is still in hand");
        assert!(app.status.contains(&kept), "{workspace:?}: {}", app.status);
        said.push(app.status.clone());
    }
    assert_eq!(said[0], said[1]);
}

/// A tool pressed for still gives its hint: only what the workspace takes
/// up by itself is silent.
#[test]
fn a_tool_pressed_for_still_gives_its_hint() {
    let mut app = app();
    enter(&mut app, Workspace::Transform);
    update(&mut app, Message::RailChosen(Rail::Part));
    assert_eq!(app.tool, Tool::Part);
    let part = app.status.clone();
    assert!(!part.is_empty());
    update(&mut app, Message::RailChosen(Rail::Transform));
    assert_ne!(app.status, part, "the gizmo said nothing");
}

/// Issue 353: undo and redo say what they did, and not what the thing
/// undone said when it was done.
#[test]
fn undo_and_redo_say_what_they_did() {
    let mut app = app();
    let name = app.active_body_name();
    update(&mut app, Message::Outliner(OutlinerMessage::Duplicated));
    assert!(app.status.starts_with("duplicated"), "{}", app.status);
    let done = app.status.clone();
    let copy = app.active_body_name();
    update(&mut app, Message::Undo);
    assert_eq!(app.status, format!("undid: {done}; {name} in hand"));
    update(&mut app, Message::Redo);
    assert_eq!(app.status, format!("redid: {done}; {copy} in hand"));
    assert!(done.contains(&name));

    // On the ball in the middle of the view, and not on the copy beside it.
    let original = app.doc.nodes()[0].id;
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(original)));
    drag(&mut app, &line([330.0, 300.0], [470.0, 300.0], 8), 1);
    update(&mut app, Message::Undo);
    assert_eq!(app.status, "undid: a stroke");
    update(&mut app, Message::Undo);
    assert_eq!(app.status, format!("undid: {done}"), "the second undo names the first");
}

/// And the ticket's own: a split.
#[test]
fn undo_names_the_split_it_takes_back() {
    let mut app = app();
    take_up_part_with_a_line(&mut app);
    let name = app.active_body_name();
    drag(&mut app, &line([100.0, 300.0], [700.0, 300.0], 8), 1);
    settle_long_work(&mut app);
    update(&mut app, Message::Undo);
    assert_eq!(app.status, format!("undid: parted {name} in two; {name} in hand"));
}

/// With nothing left to take back or do again, the line says so and does not
/// go on naming the last step.
#[test]
fn undo_and_redo_with_nothing_left_say_so() {
    let mut app = app();
    update(&mut app, Message::Outliner(OutlinerMessage::Duplicated));
    update(&mut app, Message::Undo);
    update(&mut app, Message::Undo);
    assert_eq!(app.status, "nothing to undo");
    update(&mut app, Message::Redo);
    update(&mut app, Message::Redo);
    assert_eq!(app.status, "nothing to redo");
}

/// An entry given no name is not passed over in silence, or the line would
/// go on naming what was undone.
#[test]
fn an_entry_with_no_name_is_still_said_to_be_undone() {
    assert_eq!(super::step_said("undid", None), "undid one step");
    assert_eq!(super::step_said("redid", Some("")), "redid one step");
}

/// Measure armed by its own message is put down by a part taken up, too.
#[test]
fn a_part_chosen_puts_measuring_down() {
    let mut app = app();
    enter(&mut app, Workspace::Transform);
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    take_up_the_box(&mut app);
    assert_eq!(app.rail_lit(), Rail::Place, "Measure has the part's press");
}

/// Issue 721 by its other road: a tool taken up by its key puts measuring
/// down and is in hand. A brush chosen is no change of tool, and is kept
/// under Measure (`app/takes_reads_tests.rs`).
#[test]
fn a_tool_taken_up_by_its_key_puts_measuring_down() {
    for (workspace, message, lit) in [
        (Workspace::Sculpt, Message::ToolChanged(Tool::Mask), Rail::Mask),
        (Workspace::Sculpt, Message::ToolChanged(Tool::Cut), Rail::Cut),
        (Workspace::Transform, Message::ToolChanged(Tool::Transform), Rail::Transform),
        (Workspace::Transform, Message::ToolChanged(Tool::Part), Rail::Part),
        (Workspace::Paint, Message::ToolChanged(Tool::Mask), Rail::Mask),
    ] {
        let mut app = app();
        enter(&mut app, workspace);
        update(&mut app, Message::RailChosen(Rail::Measure));
        assert!(app.measure.armed, "the fixture is not measuring in {workspace:?}");
        update(&mut app, message.clone());
        assert!(!app.measure.armed, "{message:?} in {workspace:?} left Measure armed");
        assert_eq!(app.rail_lit(), lit, "{message:?} in {workspace:?}");
    }
}

/// Measure armed over a tool, by the viewport's own button: one press of that
/// tool's button or key takes it up again, and the next puts it down.
#[test]
fn a_tool_under_measuring_is_taken_up_and_not_put_down() {
    for (workspace, tool, rail) in [
        (Workspace::Sculpt, Tool::Mask, Rail::Mask),
        (Workspace::Sculpt, Tool::Cut, Rail::Cut),
        (Workspace::Transform, Tool::Part, Rail::Part),
        (Workspace::Transform, Tool::Transform, Rail::Transform),
    ] {
        for press in [Message::RailChosen(rail), Message::ToolChanged(tool)] {
            let mut app = app();
            enter(&mut app, workspace);
            if app.tool != tool {
                update(&mut app, Message::ToolChanged(tool));
            }
            update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
            assert_eq!((app.tool, app.rail_lit()), (tool, Rail::Measure), "the fixture");
            update(&mut app, press.clone());
            assert_eq!((app.tool, app.rail_lit()), (tool, rail), "{press:?} over measuring");
            assert_eq!(app.gizmo.is_some(), tool == Tool::Transform, "{press:?}: the gizmo");
            if workspace == Workspace::Sculpt {
                update(&mut app, press.clone());
                assert_eq!(app.tool, Tool::Sculpt, "{press:?} again");
            }
        }
    }
}

/// And under the revolve's axis: W put the gizmo down with the axis, and left
/// the brush in hand in Transform until the next message.
#[test]
fn the_gizmo_under_the_axis_is_taken_up_and_not_put_down() {
    let mut app = app();
    enter(&mut app, Workspace::Transform);
    update(&mut app, Message::Revolve(RevolveMessage::Armed(true)));
    update(&mut app, Message::ToolChanged(Tool::Transform));
    assert!(!app.revolve.armed, "the axis stayed up");
    assert_eq!((app.tool, app.rail_lit()), (Tool::Transform, Rail::Transform));
    assert!(app.gizmo.is_some(), "the gizmo is lit and not up");
}

/// W and C with a part in hand put the part down for the gizmo and Part, as
/// their buttons do: the mode took the part up again, and the line said the
/// gizmo was up.
#[test]
fn a_tools_key_over_a_part_takes_the_tool_up() {
    for (tool, rail) in [(Tool::Transform, Rail::Transform), (Tool::Part, Rail::Part)] {
        let mut app = app();
        enter(&mut app, Workspace::Transform);
        take_up_the_box(&mut app);
        update(&mut app, Message::ToolChanged(tool));
        assert_eq!((app.tool, app.rail_lit()), (tool, rail), "{tool:?}: {}", app.status);
        assert_eq!(app.gizmo.is_some(), tool == Tool::Transform, "{tool:?}: the gizmo");
        update(&mut app, Message::RailChosen(Rail::Place));
        assert_eq!(app.inserts.what, Some(a_box()), "{tool:?}: Place took another part up");
    }
}
