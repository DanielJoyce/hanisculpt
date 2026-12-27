// SPDX-License-Identifier: AGPL-3.0-only

//! Part's tests (issue 270, piece 3c): what parts is Transform's Part
//! alone, what carves is Sculpt's cut alone, Print holds neither, and a
//! line under way does not outlive its workspace. A ring proposed across a
//! change of workspace is `ring_cut`'s test
//! (`a_change_of_workspace_drops_a_ring_proposed`), beside the ring.

use super::super::cut_tests::take_up_part_with_a_line;
use super::super::test_support::*;
use super::*;
use crate::message::{PointerEvent, Workspace};
use iced::Vector;

/// The press and the move of a line across the middle of the view, left
/// to right, not let go.
fn a_line_under_way(app: &mut Hani) {
    let middle_y = SIZE.y / 2.0;
    press(app, Vector::new(SIZE.x * 0.1, middle_y));
    app.on_pointer(PointerEvent::Moved {
        position: Vector::new(SIZE.x * 0.9, middle_y),
        size: SIZE,
    });
    assert!(app.drag.is_some(), "the line was not under way");
    assert!(app.sketch.sketcher.is_up(), "the line has no points");
}

/// A line under way, Sculpt's carving one or Part's, is dropped by a
/// change of workspace: nothing cut or parted then or at the release that
/// follows in the new workspace, no undo entry, and no line left to draw
/// (the lead's fifth decision). Without it the release in the new
/// workspace finished the cut there: a carve in Transform, or a parting in
/// Print.
#[test]
fn a_change_of_workspace_drops_a_line_under_way() {
    let sculpt = |app: &mut Hani| {
        app.camera.yaw = 0.0;
        app.camera.pitch = 0.0;
        app.publish_camera();
        update(app, Message::ToolChanged(Tool::Cut));
        assert_eq!(app.tool, Tool::Cut);
    };
    let part = |app: &mut Hani| take_up_part_with_a_line(app);
    /// A name, how the tool is taken up, and the workspaces to change to.
    type Road<'a> = (&'a str, &'a dyn Fn(&mut Hani), [Workspace; 3]);
    let roads: [Road; 2] = [
        ("Sculpt's cut", &sculpt, [Workspace::Transform, Workspace::Paint, Workspace::Print]),
        ("Part's line", &part, [Workspace::Sculpt, Workspace::Paint, Workspace::Print]),
    ];
    for (name, take_up, workspaces) in roads {
        for to in workspaces {
            let mut app = app();
            take_up(&mut app);
            let undo = app.history.stats();
            let bricks = app.doc.active_volume().brick_count();
            a_line_under_way(&mut app);
            update(&mut app, Message::WorkspaceChosen(to));
            assert!(app.drag.is_none(), "{name}, then {to:?}: the drag is still open");
            assert!(!app.sketch.sketcher.is_up(), "{name}, then {to:?}: the line is still drawn");
            release(&mut app);
            assert_eq!(app.doc.body_count(), 1, "{name}, then {to:?}: parted");
            assert_eq!(
                app.doc.active_volume().brick_count(),
                bricks,
                "{name}, then {to:?}: carved"
            );
            assert_eq!(app.history.stats(), undo, "{name}, then {to:?}: wrote to the history");
        }
    }
}

/// Each cut is held to its workspace whatever sends for it: the cut is
/// Sculpt's, Part is Transform's, nothing in hand is Print's. The tool's
/// own message, as a menu, a tablet button or a test would send it, is
/// refused elsewhere, and leaves what was in hand. C, which goes by
/// `Workspace::key_in`, is `workspace`'s `keys_and_the_cut_follow_the_mode`.
#[test]
fn each_cut_is_held_to_its_workspace() {
    for (workspace, takes) in [
        (Workspace::Sculpt, [true, false, false]),
        (Workspace::Transform, [false, true, false]),
        (Workspace::Paint, [false, false, false]),
        (Workspace::Print, [false, false, true]),
    ] {
        for (tool, taken) in [Tool::Cut, Tool::Part, Tool::Look].into_iter().zip(takes) {
            let mut app = app();
            update(&mut app, Message::WorkspaceChosen(workspace));
            if app.tool == tool {
                // Print opens with nothing in hand already.
                assert!(taken, "{workspace:?} opened with {tool:?}");
                continue;
            }
            let before = app.tool;
            update(&mut app, Message::ToolChanged(tool));
            if taken {
                assert_eq!(app.tool, tool, "{workspace:?} refused {tool:?}");
            } else {
                assert_eq!(app.tool, before, "{workspace:?} took up {tool:?}");
            }
        }
        // And the rail's road to Part, which is not the tool's message.
        let mut app = app();
        update(&mut app, Message::WorkspaceChosen(workspace));
        update(&mut app, Message::RailChosen(crate::message::Rail::Part));
        assert_eq!(app.tool == Tool::Part, workspace == Workspace::Transform, "{workspace:?}");
    }
}

/// Print's drag, with nothing in hand, turns the view, and with Shift
/// moves it, over the body or off it; it never strokes, cuts or measures,
/// and leaves nothing to undo (the lead's second decision).
#[test]
fn print_s_drag_turns_the_view_and_changes_nothing() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Print));
    assert_eq!(app.tool, Tool::Look);
    let undo = app.history.stats();
    let bricks = app.doc.active_volume().brick_count();
    for (from, to) in [
        (centre_of_viewport(), Vector::new(SIZE.x * 0.7, SIZE.y * 0.6)),
        (Vector::new(10.0, 10.0), Vector::new(200.0, 40.0)),
    ] {
        let yaw = app.camera.yaw;
        press(&mut app, from);
        app.on_pointer(PointerEvent::Moved { position: to, size: SIZE });
        release(&mut app);
        assert_ne!(app.camera.yaw, yaw, "a drag from {from:?} did not turn the view");
        app.shift = true;
        let (yaw, target) = (app.camera.yaw, app.camera.target);
        press(&mut app, from);
        app.on_pointer(PointerEvent::Moved { position: to, size: SIZE });
        release(&mut app);
        app.shift = false;
        assert_eq!(app.camera.yaw, yaw, "a Shift drag turned the view");
        assert_ne!(app.camera.target, target, "a Shift drag from {from:?} did not move the view");
    }
    assert_eq!(app.tool, Tool::Look, "a drag took something up");
    assert!(!app.measure.armed, "a drag measured");
    assert_eq!(app.doc.active_volume().brick_count(), bricks, "a drag changed the body");
    assert_eq!(app.doc.body_count(), 1);
    assert_eq!(app.history.stats(), undo, "a drag left something to undo");
}

/// C with a part in hand in Transform takes Part up and puts the part
/// down, kept for Place, as the rail's button does; Part does not give way
/// to Place again at the next message.
#[test]
fn c_with_a_part_in_hand_takes_up_part() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    let shapes = Workspace::Transform.palette_places().expect("the Add group").start;
    update(&mut app, Message::Studio(crate::message::StudioMessage::PresetChosen(shapes)));
    assert!(app.inserting(), "no part in hand");
    update(
        &mut app,
        Message::KeyPressed {
            key: iced::keyboard::Key::Character("c".into()),
            modifiers: iced::keyboard::Modifiers::default(),
        },
    );
    assert_eq!(app.tool, Tool::Part, "C with a part in hand took up {:?}", app.tool);
    assert!(!app.inserting(), "the part is still in hand");
    assert!(
        app.desk.memory[Workspace::Transform as usize].insert.is_some(),
        "the part was not kept for Place"
    );
    update(&mut app, Message::Ring(crate::message::RingMessage::SeeThrough(0.5)));
    assert_eq!(app.tool, Tool::Part, "Place took over from Part");
}

/// PART and PARTING KEY are on Transform's Tool tab while Part is in hand
/// and not otherwise, before SYMMETRY; Print's Export tab has no PARTING
/// KEY. The rows of `folds`' table hold the same with each other thing in
/// hand; this holds it across Part taken up and put down.
#[test]
fn part_s_panels_come_and_go_with_part() {
    use crate::message::PanelSection;
    let sections = |app: &Hani| -> Vec<PanelSection> {
        app.tool_tab(Workspace::Transform)
            .into_iter()
            .filter_map(|block| match block {
                super::super::folds::Block::Panel(panel) => Some(panel.which),
                _ => None,
            })
            .collect()
    };
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    assert!(!sections(&app).contains(&PanelSection::Part), "PART with the gizmo in hand");
    update(&mut app, Message::RailChosen(crate::message::Rail::Part));
    let with_part = sections(&app);
    let at = |which| with_part.iter().position(|section| *section == which);
    assert_eq!(at(PanelSection::Part), Some(0), "{with_part:?}");
    assert_eq!(at(PanelSection::PartingKey), Some(1), "{with_part:?}");
    assert_eq!(at(PanelSection::Symmetry), Some(2), "{with_part:?}");
    let open: Vec<PanelSection> = app
        .tool_tab(Workspace::Transform)
        .into_iter()
        .filter_map(|block| match block {
            super::super::folds::Block::Panel(panel) if panel.open => Some(panel.which),
            _ => None,
        })
        .collect();
    assert!(
        open.contains(&PanelSection::Part) && open.contains(&PanelSection::PartingKey),
        "PART and PARTING KEY do not start open: {open:?}"
    );
    update(&mut app, Message::RailChosen(crate::message::Rail::Transform));
    assert!(!sections(&app).contains(&PanelSection::PartingKey), "PARTING KEY stayed");
}

/// Part's line, once it has parted, is put down to the gizmo, and the
/// status line keeps what the parting said. Driven by messages, so that
/// what `update` does after the release (`keep_to_the_mode` and the
/// gizmo armed again) runs as it does on a screen. Put down to the brush,
/// as the cut is, Transform took the gizmo up again by its rail button and
/// its hint was written over "parted ...": issue 327's fault, met here as
/// it was by the ring's *Part with pegs*
/// (`part_with_pegs_keys_the_arm_to_the_body`).
#[test]
fn part_s_line_once_parted_lights_the_gizmo_and_keeps_its_word() {
    let mut app = app();
    take_up_part_with_a_line(&mut app);
    let middle_y = SIZE.y / 2.0;
    let pointer = |app: &mut Hani, event: PointerEvent| update(app, Message::Pointer(event));
    pointer(
        &mut app,
        PointerEvent::Pressed {
            button: crate::message::PointerButton::Left,
            position: Vector::new(SIZE.x * 0.1, middle_y),
            size: SIZE,
        },
    );
    pointer(
        &mut app,
        PointerEvent::Moved { position: Vector::new(SIZE.x * 0.9, middle_y), size: SIZE },
    );
    pointer(&mut app, PointerEvent::Released { button: crate::message::PointerButton::Left });
    settle_long_work(&mut app);

    assert_eq!(app.doc.body_count(), 2, "the line did not part the body");
    assert_eq!(app.tool, Tool::Transform, "Part was not put down to the gizmo");
    assert!(app.gizmo.is_some(), "the gizmo was not armed again on a half");
    assert!(
        app.status.starts_with("parted "),
        "the parting's word was written over: {}",
        app.status
    );
}

/// A key pressed on the keyboard, bare.
fn key(character: &str) -> Message {
    Message::KeyPressed {
        key: iced::keyboard::Key::Character(character.into()),
        modifiers: iced::keyboard::Modifiers::default(),
    }
}

/// How many points of a 25 by 25 grid through the middle of the scene are
/// inside a body: what a carve takes away and a parting does not.
fn solid_points(app: &Hani) -> usize {
    let mut solid = 0;
    for x in -12..=12 {
        for y in -12..=12 {
            let at = glam::Vec3::new(x as f32, y as f32, 0.0);
            if app.doc.bodies().any(|(_, volume)| volume.sample_world(at) < 0.0) {
                solid += 1;
            }
        }
    }
    solid
}

/// A line across the middle of the view by the application's pointer
/// messages, with a key pressed after the move and before the release.
fn a_line_with_a_key_before_the_release(app: &mut Hani, character: &str) {
    let middle_y = SIZE.y / 2.0;
    let pointer = |app: &mut Hani, event: PointerEvent| update(app, Message::Pointer(event));
    pointer(
        app,
        PointerEvent::Pressed {
            button: crate::message::PointerButton::Left,
            position: Vector::new(SIZE.x * 0.1, middle_y),
            size: SIZE,
        },
    );
    pointer(app, PointerEvent::Moved { position: Vector::new(SIZE.x * 0.9, middle_y), size: SIZE });
    update(app, key(character));
    pointer(app, PointerEvent::Released { button: crate::message::PointerButton::Left });
    land_what_was_begun(app);
}

/// Part's line under way in Transform, and a key pressed before the
/// release that puts Part down (W for the gizmo, C for Part again) or
/// takes a part to place up (1): the release parts, for the press began
/// a parting, and carves nothing. The reviewer's probe of pull request
/// 352 (H1), kept: the release asked the tool in hand then, which was no
/// longer Part, and carved the body in Transform, solid 625 to 300, with
/// the gizmo's hint on the status line.
#[test]
fn a_key_during_part_s_line_parts_and_carves_nothing() {
    for character in ["w", "c", "1"] {
        let mut app = app();
        take_up_part_with_a_line(&mut app);
        let solid = solid_points(&app);
        a_line_with_a_key_before_the_release(&mut app, character);
        // The gizmo is armed again by the frame.
        update(&mut app, Message::Frame);
        assert_eq!(app.desk.now, Workspace::Transform);
        assert_eq!(app.doc.body_count(), 2, "{character}: the line did not part the body");
        let after = solid_points(&app);
        assert!(
            after * 100 >= solid * 95,
            "{character}: the line carved, solid {solid} to {after}"
        );
        assert!(app.drag.is_none(), "{character}: the drag is still open");
        assert!(!app.sketch.sketcher.is_up(), "{character}: the line is still drawn");
        assert!(
            app.status.starts_with("parted "),
            "{character}: the parting's word was written over: {}",
            app.status
        );
        if character == "1" {
            // The part to place is still in hand: the release put nothing
            // down over it.
            assert_eq!(app.rail_lit(), crate::message::Rail::Place, "1: Place was put down");
        } else {
            let gizmo = app.gizmo.as_ref().expect("the gizmo was not armed again");
            assert!(
                app.doc.node(gizmo.body).is_some(),
                "{character}: the gizmo is on a body that is gone"
            );
        }
    }
}

/// Part's line stays drawn while it is under way, whatever key has put
/// Part down since its press, for the release still parts along it. Drawn
/// only while Part or the cut was in hand, it went from the screen at W
/// and the release parted along a line no longer shown.
#[test]
fn part_s_line_stays_drawn_after_a_key_puts_part_down() {
    let mut app = app();
    take_up_part_with_a_line(&mut app);
    a_line_under_way(&mut app);
    update(&mut app, key("w"));
    assert_ne!(app.tool, Tool::Part, "W did not put Part down");
    let drawing = app.sketch_drawing().expect("the line went from the screen at W");
    assert!(drawing.line.len() >= 2, "the line went from the screen at W");
}

/// The mirror, in Sculpt: a key pressed during the carving cut's drag (C,
/// which puts the cut down, or M, which takes the mask up) and then the
/// release. The release carves, for the press began a carving cut, and
/// never parts; the drag is closed; and what the key took up is still in
/// hand after it, for the cut is put down only if it is still in hand.
#[test]
fn a_key_during_the_cut_s_drag_carves_and_never_parts() {
    for (character, then) in [("c", Tool::Sculpt), ("m", Tool::Mask)] {
        let mut app = app();
        app.camera.yaw = 0.0;
        app.camera.pitch = 0.0;
        app.publish_camera();
        update(&mut app, Message::ToolChanged(Tool::Cut));
        assert_eq!(app.tool, Tool::Cut);
        let solid = solid_points(&app);
        let undo = app.history.stats().undo_entries;
        a_line_with_a_key_before_the_release(&mut app, character);
        assert_eq!(app.doc.body_count(), 1, "{character}: the cut parted the body");
        let after = solid_points(&app);
        assert!(after < solid, "{character}: the cut carved nothing, solid {solid} to {after}");
        assert_eq!(app.history.stats().undo_entries, undo + 1, "{character}: no undo entry");
        assert!(app.drag.is_none(), "{character}: the drag is still open");
        assert!(!app.sketch.sketcher.is_up(), "{character}: the line is still drawn");
        assert_eq!(app.tool, then, "{character}: the release put down what the key took up");
    }
}
