// SPDX-License-Identifier: AGPL-3.0-only

//! A model of the library, made from a mesh, dragged far off the edge of what
//! it is set down on (issue 277). A map that size took the application down,
//! and a shape did before it; a model is the third kind of insert, made again
//! from its mesh as the button is let go, at the size it was dragged to, and
//! set down once more in each mirror.

use glam::Vec3;
use hani_core::MirrorAxis;
use iced::Vector;

use super::adding::Insert;
use super::test_support::*;
use super::*;
use crate::message::{AddMessage, Workspace};

/// What the ceiling has over what the document is charged here. As much as
/// makes the largest insert half as wide again as the least there is, so that
/// it is the memory that holds it, and no more, since the test makes a model
/// of that size: at the shipped ceiling it is twice as wide again.
const ROOM: u64 = 2 << 30;

/// `model` dragged out from the right of the ball to thousands of pixels off
/// it and let go, with symmetry on: it is there on both sides, at the largest
/// an insert may be and no larger, inside the ceiling, and one undo takes it
/// back.
fn dragged_far_a_model_is_held_and_set_down(workspace: Workspace) {
    let mut app = app_of_its_own();
    update(&mut app, Message::WorkspaceChosen(workspace));
    update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
    let gear = models::tests::gear_obj(12, 9.0, 12.0, 4.0);
    let gear = models::keep("Gear dragged far", gear.as_bytes(), "obj").expect("kept");
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Model(gear)))));
    // Its middle on the surface, and not over it.
    update(&mut app, Message::Add(AddMessage::LiftChanged(0.0)));
    let ceiling = app.charged() + ROOM;
    with_ceiling(&mut app, ceiling);
    let (bodies, before, charge) = (app.doc.body_count(), digest(&app), app.charged());
    let largest = app.largest_insert_mm();
    assert!(largest > 1.1 * MAX_RADIUS_VOXELS * app.doc.voxel_size(), "it is not the memory's");

    let from = Vector::new(550.0, 300.0);
    press(&mut app, from);
    let (point, _) = app.inserts.press.expect("the press found the ball");
    assert!(point.x > 5.0, "the press is by the mirror plane: {point}");
    for x in [-3000.0, -300_000.0] {
        let position = Vector::new(x, 300.0);
        update(&mut app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
        update(&mut app, Message::Frame);
        assert!(!app.inserts.preview.is_empty(), "nothing is shown at {x}");
        assert_eq!(digest(&app), before, "the drag changed the body in hand");
    }
    release(&mut app);

    let set_down = app.doc.nodes().iter().find(|node| node.name == "Gear dragged far");
    let made = set_down.and_then(|node| node.volume()).expect("the model is a body");
    assert_eq!(app.doc.body_count(), bodies + 1, "{}", app.status);
    assert_eq!(digest(&app), before, "the body it was set down on changed");
    // Its middle is on the surface at the press, and in it there; the gear
    // lies along the surface, a sixth as thick as it is wide.
    for middle in [point, Vec3::new(-point.x, point.y, point.z)] {
        assert!(made.sample_world(middle) < 0.0, "nothing is set down at {middle}");
    }
    let (low, high) = made.world_bounds().expect("it has a surface");
    let (from_press, across) = ((high - point).max(point - low).max_element(), high - low);
    assert!(across.max_element() > largest, "it is only {across} across, of {largest} asked for");
    assert!(from_press < largest + 2.0 * point.length() + 2.0, "it reaches {from_press}");
    let held = app.charged();
    assert!(charge < held && held <= app.ceiling, "{held} bytes of {}", app.ceiling);

    update(&mut app, Message::Undo);
    assert_eq!((app.doc.body_count(), digest(&app)), (bodies, before), "not one undo");
}

#[test]
fn a_model_dragged_far_in_sculpt_is_held_at_the_largest() {
    dragged_far_a_model_is_held_and_set_down(Workspace::Sculpt);
}

#[test]
fn a_model_dragged_far_in_transform_is_held_at_the_largest() {
    dragged_far_a_model_is_held_and_set_down(Workspace::Transform);
}

/// The drag is held to the room by one copy of what it sets down, and never to
/// less than a brush: what every copy comes to is asked as the button is let
/// go. With no room for them the document is as it was, in both workspaces,
/// and with room to the byte they go in.
#[test]
fn an_insert_whose_copies_pass_the_ceiling_is_not_set_down() {
    for workspace in [Workspace::Sculpt, Workspace::Transform] {
        let mut app = app_of_its_own();
        update(&mut app, Message::WorkspaceChosen(workspace));
        update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
        let ball = Insert::Shape(hani_core::solid::Form::Ball);
        update(&mut app, Message::Add(AddMessage::Chosen(Some(ball))));
        let (charge, before) = (app.charged(), digest(&app));
        let set_down = |app: &mut Hani| {
            press(app, Vector::new(550.0, 300.0));
            let position = Vector::new(590.0, 300.0);
            update(app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
            update(app, Message::Frame);
            release(app);
        };
        set_down(&mut app);
        let took = app.charged() - charge;
        assert!(took > 0, "{workspace:?}: nothing was set down: {}", app.status);
        update(&mut app, Message::Undo);
        let rows = app.doc.node_count();

        with_ceiling(&mut app, charge + took - 1);
        set_down(&mut app);
        assert!(app.status.contains("memory ceiling"), "{workspace:?}: {}", app.status);
        assert_eq!(app.doc.node_count(), rows, "{workspace:?}");
        assert!(app.history.can_redo(), "{workspace:?}: a refusal is no step of the history");
        assert_eq!((app.charged(), digest(&app)), (charge, before), "{workspace:?}");

        with_ceiling(&mut app, charge + took);
        set_down(&mut app);
        assert_eq!(app.charged(), charge + took, "{workspace:?}: {}", app.status);
    }
}
