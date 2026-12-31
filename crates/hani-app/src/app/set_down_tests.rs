// SPDX-License-Identifier: AGPL-3.0-only

//! A model on its way into the document (issue 230).

use hani_core::testing::same_field;

use super::super::adding::Insert;
use super::super::long_work::Hold;
use super::super::test_support::{
    SIZE, app_of_its_own, centre_of_viewport, press, release, settle_long_work, solid_voxels,
    update, with_ceiling,
};
use super::*;
use crate::app::{AddMessage, ModelsMessage, OutlinerMessage, Workspace, WorkspaceMessage};
use crate::message::{Message, PointerButton, PointerEvent};

/// A new insert brush in hand with a gear in it.
fn with_a_gear(name: &str) -> Hani {
    let gear = models::tests::gear_obj(9, 9.0, 12.0, 4.0);
    let gear = models::keep(name, gear.as_bytes(), "obj").expect("kept");
    let mut app = app_of_its_own();
    app.page = None;
    update(&mut app, Message::Studio(crate::app::StudioMessage::PresetNamed(name.to_string())));
    update(&mut app, Message::Models(ModelsMessage::NewBrush));
    update(&mut app, Message::Models(ModelsMessage::FileTaken(Some(Ok(gear)))));
    assert_eq!(app.inserts.what, Some(Insert::Model(gear)), "{}", app.status);
    app
}

/// A drag out from the middle of the window, its button still down.
fn dragged_out(app: &mut Hani, pixels: f32) {
    press(app, centre_of_viewport());
    let position = centre_of_viewport() + iced::Vector::new(pixels, 0.0);
    update(app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
    update(app, Message::Frame);
}

/// The button let go, and what it began held as if it were long.
fn let_go(app: &mut Hani) -> Hold {
    let held = app.long_work.hold_the_next();
    update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    assert!(app.long_work.is_running(), "nothing was begun: {}", app.status);
    held
}

fn land(app: &mut Hani, held: Hold) {
    drop(held);
    settle_long_work(app);
}

/// A thin plate with a post on it, as the corners of two boxes.
fn plate_and_post() -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let boxes = [([0.0, 0.0, 0.0], [40.0, 40.0, 1.5]), ([1.0, 1.0, 1.0], [2.5, 2.5, 12.0])];
    for (which, (low, high)) in boxes.into_iter().enumerate() {
        for corner in 0..8 {
            let at = |axis: usize| if corner >> axis & 1 == 1 { high[axis] } else { low[axis] };
            writeln!(out, "v {} {} {}", at(0), at(1), at(2)).expect("written");
        }
        for face in
            [[1, 3, 4, 2], [5, 6, 8, 7], [1, 2, 6, 5], [3, 7, 8, 4], [1, 5, 7, 3], [2, 4, 8, 6]]
        {
            let [a, b, c, d] = face.map(|corner| corner + which * 8);
            writeln!(out, "f {a} {b} {c} {d}").expect("written");
        }
    }
    out
}

/// A thin model dragged out so small that nothing of it is left is refused at
/// that size alone: it has its picture still.
#[test]
fn a_model_refused_at_one_size_keeps_its_picture() {
    let kept = models::keep("Plate and post", plate_and_post().as_bytes(), "obj").expect("kept");
    let mut app = with_a_gear("Gear by a plate");
    app.inserts.group.as_mut().expect("in hand").models.push(models::Model::Kept(kept));
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Model(kept)))));
    assert!(models::ready_to_picture(kept, &app.asking()).is_ok(), "{}", app.status);
    let before = app.doc.node_count();
    dragged_out(&mut app, 5.0);
    let held = let_go(&mut app);
    land(&mut app, held);
    assert_eq!(app.doc.node_count(), before, "it was not too small: {}", app.status);
    assert!(app.status.contains("too thin"), "{}", app.status);
    assert!(models::ready_to_picture(kept, &app.asking()).is_ok(), "its picture is gone");
}

/// The soft join is the one there was as the button was let go.
#[test]
fn the_soft_join_is_as_it_was_at_the_release() {
    let mut app = with_a_gear("Gear joined softly");
    update(&mut app, Message::Add(AddMessage::BlendChanged(2.0)));
    dragged_out(&mut app, 40.0);
    let held = let_go(&mut app);
    update(&mut app, Message::Add(AddMessage::BlendChanged(5.0)));
    land(&mut app, held);
    let blends: Vec<_> = app
        .doc
        .nodes()
        .iter()
        .map(|node| app.doc.bool_state(node.id).blend)
        .filter(|b| *b > 0)
        .collect();
    assert_eq!(blends, [4], "{}", app.status);
}

/// A model that is let go is drawn as the drag had it and is not in the
/// document until it is made; then it is there whole, as one step of undo.
#[test]
fn a_model_let_go_is_drawn_until_it_lands_as_one_step() {
    let mut app = with_a_gear("Gear on its way");
    dragged_out(&mut app, 40.0);
    let before = (app.history.revision(), app.doc.node_count(), solid_voxels(&app));
    let held = let_go(&mut app);
    assert_eq!(
        (app.history.revision(), app.doc.node_count(), solid_voxels(&app)),
        before,
        "something was changed before it was made"
    );
    let shown = app.on_its_way().map(|(shown, cut)| (shown.len(), cut));
    assert!(shown.is_some_and(|(triangles, cut)| triangles > 0 && !cut), "{shown:?}");
    assert!(app.status.starts_with("setting down Gear on its way"), "{}", app.status);
    // Past the first frame, which writes how far it is under the prompt.
    update(&mut app, Message::Frame);
    assert_eq!(app.status_shown().0, super::super::adding::SETTING_DOWN);
    land(&mut app, held);
    assert!(app.inserts.on_its_way.is_none(), "it is drawn still");
    assert_ne!(app.status_shown().0, super::super::adding::SETTING_DOWN);
    assert_eq!(app.doc.node_count(), before.1 + 2, "{}", app.status);
    assert_eq!(app.status, "Gear on its way placed, adding: joined when done");
    update(&mut app, Message::Undo);
    assert_eq!((app.doc.node_count(), solid_voxels(&app)), (before.1, before.2));
}

/// A model that is to be a body of its own is not drawn as one that takes
/// away, while it is on its way, with the invert key held.
#[test]
fn a_model_that_will_be_its_own_body_is_not_drawn_as_a_cut() {
    for (separate, cuts) in [(true, false), (false, true)] {
        let mut app = with_a_gear("Gear with Ctrl");
        update(&mut app, Message::Add(AddMessage::SeparateToggled(separate)));
        let held = PointerEvent::Modifiers { shift: false, control: true, alt: false };
        update(&mut app, Message::Pointer(held));
        dragged_out(&mut app, 40.0);
        let held = let_go(&mut app);
        let shown = app.on_its_way().map(|(shown, cut)| (shown.len(), cut));
        assert!(
            shown.is_some_and(|(triangles, cut)| triangles > 0 && cut == cuts),
            "separate {separate}: {shown:?}"
        );
        land(&mut app, held);
    }
}

/// What is done to the body meanwhile is kept, under the model in the history:
/// the first undo takes the model, and the second the stroke.
#[test]
fn a_stroke_made_meanwhile_is_kept() {
    let mut app = with_a_gear("Gear and a stroke");
    dragged_out(&mut app, 40.0);
    let bare = solid_voxels(&app);
    let held = let_go(&mut app);
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    press(&mut app, centre_of_viewport() + iced::Vector::new(-60.0, 0.0));
    app.on_pointer(PointerEvent::Released { button: PointerButton::Left });
    let sculpted = solid_voxels(&app);
    assert_ne!(sculpted, bare, "the stroke did nothing");
    land(&mut app, held);
    assert!(solid_voxels(&app) > sculpted, "{}", app.status);
    update(&mut app, Message::Undo);
    assert_eq!(solid_voxels(&app), sculpted, "the stroke went with it");
    update(&mut app, Message::Undo);
    assert_eq!(solid_voxels(&app), bare);
}

/// The insert put away, or Transform open, there is no next press to join what
/// lands: it is joined as it lands, in the one step.
#[test]
fn a_model_nobody_waits_for_is_joined_as_it_lands() {
    let away = Message::Add(AddMessage::Chosen(None));
    for (what, message) in [
        ("put away", away),
        ("Transform", Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform))),
    ] {
        let mut app = with_a_gear(&format!("Gear, {what}"));
        dragged_out(&mut app, 40.0);
        let (rows, bare) = (app.doc.node_count(), solid_voxels(&app));
        let held = let_go(&mut app);
        update(&mut app, message);
        land(&mut app, held);
        assert_eq!(app.doc.node_count(), rows, "{what}: left in its folder: {}", app.status);
        assert!(solid_voxels(&app) > bare, "{what}: {}", app.status);
        assert!(app.status.ends_with("joined to the body"), "{what}: {}", app.status);
        assert!(app.inserts.placed.is_empty(), "{what}");
        update(&mut app, Message::Undo);
        assert_eq!((app.doc.node_count(), solid_voxels(&app)), (rows, bare), "{what}");
    }
}

/// It goes to the body it was dragged out on, with another in hand, which
/// stays in hand.
#[test]
fn a_model_goes_to_the_body_it_was_dragged_out_on() {
    let mut app = with_a_gear("Gear for the first body");
    let first = app.doc.active();
    dragged_out(&mut app, 40.0);
    let bare = solid_voxels(&app);
    let held = let_go(&mut app);
    update(
        &mut app,
        Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
    );
    let second = app.doc.active();
    assert_ne!(first, second);
    let cube = app.doc.active_volume().shape_only();
    land(&mut app, held);
    assert_eq!(app.doc.active(), second, "the hand was moved");
    assert_eq!(app.doc.parent_of(second), None, "it went to the body in hand");
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert!(same_field(app.doc.active_volume(), &cube));
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(first)));
    assert!(solid_voxels(&app) > bare, "{}", app.status);
}

/// The body gone, nothing is placed and the status line says so; as a body of
/// its own it needs none.
#[test]
fn a_model_whose_body_is_gone() {
    for separate in [false, true] {
        let mut app = with_a_gear(&format!("Gear for a body gone, {separate}"));
        let first = app.doc.active();
        update(
            &mut app,
            Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
        );
        let cube = app.doc.active();
        update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(cube)));
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(first)));
        update(&mut app, Message::Add(AddMessage::SeparateToggled(separate)));
        dragged_out(&mut app, 40.0);
        let held = let_go(&mut app);
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(first)));
        update(&mut app, Message::Outliner(OutlinerMessage::Deleted));
        assert!(app.doc.node(first).is_none(), "{}", app.status);
        let rows = app.doc.node_count();
        land(&mut app, held);
        assert_eq!(app.doc.node_count(), rows + usize::from(separate), "{}", app.status);
        assert_eq!(app.status.ends_with("the body it was set down on is gone"), !separate);
        assert!(app.on_its_way().is_none());
    }
}

/// A cut whose body was hidden meanwhile cannot be made: it waits, as any
/// shape that could not be joined, and the status line says why.
#[test]
fn a_cut_whose_body_is_hidden_waits() {
    let mut app = with_a_gear("Gear for a body hidden");
    let on = app.doc.active();
    update(
        &mut app,
        Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
    );
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(on)));
    update(&mut app, Message::ToolChanged(crate::app::Tool::Sculpt));
    dragged_out(&mut app, 40.0);
    app.inserts.cut = true;
    let bare = solid_voxels(&app);
    let held = let_go(&mut app);
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(on)));
    land(&mut app, held);
    assert!(app.status.contains("is hidden"), "{}", app.status);
    assert_eq!(app.inserts.placed.len(), 1);
    update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(on)));
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(on)));
    assert_eq!(app.doc.body_count(), 2, "{}", app.status);
    assert!(solid_voxels(&app) < bare, "nothing was cut");
}

/// Stopped, or the document begun anew, it is not set down and not drawn.
#[test]
fn a_model_stopped_or_of_another_document_is_not_set_down() {
    for stopped in [true, false] {
        let mut app = with_a_gear(&format!("Gear stopped, {stopped}"));
        dragged_out(&mut app, 40.0);
        let held = let_go(&mut app);
        if stopped {
            app.stop_long_work();
        } else {
            app.reset_sculpt();
        }
        update(&mut app, Message::Frame);
        assert!(!app.long_work.is_running());
        assert!(app.status.contains("not set down"), "{}", app.status);
        drop(held);
        update(&mut app, Message::Frame);
        assert_eq!(app.doc.node_count(), 1);
        assert!(app.inserts.on_its_way.is_none(), "it is drawn still");
    }
}

/// While one is on its way the next press of a model drags nothing out, and
/// says what is under way; a shape is set down as ever.
#[test]
fn the_next_press_waits_for_the_model() {
    let mut app = with_a_gear("Gear and the next");
    dragged_out(&mut app, 40.0);
    let held = let_go(&mut app);
    press(&mut app, centre_of_viewport());
    assert!(app.inserts.press.is_none() && !app.doc.active_volume().is_recording());
    assert!(app.status.starts_with("still setting down"), "{}", app.status);
    app.on_pointer(PointerEvent::Released { button: PointerButton::Left });
    let ball = Insert::Shape(solid::Form::Ball);
    update(&mut app, Message::Add(AddMessage::Chosen(Some(ball))));
    let rows = app.doc.node_count();
    dragged_out(&mut app, 30.0);
    app.on_pointer(PointerEvent::Released { button: PointerButton::Left });
    assert_eq!(app.doc.node_count(), rows + 2, "{}", app.status);
    land(&mut app, held);
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.doc.node_count(), 1, "one of them was not joined");
}

/// With no threads, as in a browser, it is made in the release and lands on
/// the frame after it, and is the same.
#[test]
fn a_model_is_the_same_with_no_threads() {
    let set_down = |threads: bool| {
        let mut app = with_a_gear("Gear with and without threads");
        update(&mut app, Message::Add(AddMessage::SeparateToggled(true)));
        app.long_work.threads = threads;
        dragged_out(&mut app, 40.0);
        release(&mut app);
        let made = app.doc.nodes().last().and_then(hani_core::Node::volume).expect("a body");
        assert_eq!(app.doc.body_count(), 2, "{}", app.status);
        made.shape_only()
    };
    assert!(same_field(&set_down(true), &set_down(false)));
}

/// What a model comes to is held to the room there is as it lands, and not to
/// what there was as it was let go (issue 277).
#[test]
fn a_model_there_is_no_longer_room_for_is_not_set_down() {
    for workspace in [Workspace::Sculpt, Workspace::Transform] {
        let mut app = with_a_gear(&format!("Gear with no room in {workspace:?}"));
        let gear = app.inserts.what;
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
        update(&mut app, Message::Add(AddMessage::Chosen(gear)));
        dragged_out(&mut app, 40.0);
        let before = (app.doc.node_count(), app.charged());
        let held = let_go(&mut app);
        with_ceiling(&mut app, before.1);
        land(&mut app, held);
        assert!(app.status.contains("memory ceiling"), "{workspace:?}: {}", app.status);
        assert_eq!((app.doc.node_count(), app.charged()), before, "{workspace:?}");
        assert!(app.inserts.on_its_way.is_none(), "{workspace:?}: it is drawn still");
    }
}
