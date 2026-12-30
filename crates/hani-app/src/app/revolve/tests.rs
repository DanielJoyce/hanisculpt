// SPDX-License-Identifier: AGPL-3.0-only

//! The revolve's profile as a sketch (issue 389), driven by the
//! application's messages and pointer events.

use glam::{Vec2, Vec3};
use iced::Vector;
use iced::keyboard::key::Named;

use super::*;
use crate::app::ring_cut::CutWay;
use crate::app::sketching::SketchSettings;
use crate::app::test_support::{SIZE, app, land_what_was_begun, press, release, update};
use crate::message::{MeasureMessage, PointerEvent, Workspace};
use hani_core::brush::MirrorAxis;

fn at(x: f32, y: f32) -> Vector {
    Vector::new(x, y)
}

fn moved(app: &mut Hani, x: f32, y: f32) {
    app.on_pointer(PointerEvent::Moved { position: at(x, y), size: SIZE });
}

/// A left drag through `pixels`, the button let go at the last.
fn draw(app: &mut Hani, pixels: &[(f32, f32)]) {
    moved(app, pixels[0].0, pixels[0].1);
    press(app, at(pixels[0].0, pixels[0].1));
    for (x, y) in &pixels[1..] {
        moved(app, *x, *y);
    }
    release(app);
}

fn key(app: &mut Hani, named: Named) {
    update(
        app,
        Message::KeyPressed {
            key: iced::keyboard::Key::Named(named),
            modifiers: iced::keyboard::Modifiers::empty(),
        },
    );
    land_what_was_begun(app);
}

/// Escape, as the application hears it.
fn escape(app: &mut Hani) {
    update(app, Message::MenuClosed);
}

/// What the tips `draw` makes say, in the order made.
fn tips_of<T>(draw: impl FnOnce() -> T) -> Vec<String> {
    crate::ui::DRAWN_TIPS.with(|tips| tips.borrow_mut().clear());
    drop(draw());
    crate::ui::DRAWN_TIPS.with(|tips| tips.take())
}

/// The application with the axis up and the pointer over the view, and
/// where the axis is drawn.
fn armed() -> (Hani, f32) {
    let mut app = app();
    update(&mut app, Message::Revolve(RevolveMessage::Armed(true)));
    moved(&mut app, 400.0, 300.0);
    let axis_x = app.revolve_axis_x().expect("the target is on screen");
    (app, axis_x)
}

/// An upright line `across` pixels right of the axis, from 150 down to
/// 450: 31 points.
fn upright(axis_x: f32, across: f32) -> Vec<(f32, f32)> {
    (0..=30).map(|step| (axis_x + across, 150.0 + step as f32 * 10.0)).collect()
}

/// A loop of 48 points round (`x`, `y`), let go on its first point.
fn round(x: f32, y: f32, radius: f32) -> Vec<(f32, f32)> {
    (0..=48)
        .map(|step| {
            let turn = step as f32 / 48.0 * std::f32::consts::TAU;
            (x + radius * turn.cos(), y + radius * turn.sin())
        })
        .collect()
}

/// A pixel's distance across the axis on the revolve's plane, in mm, with
/// the camera and window as they are now.
fn across_mm(app: &Hani, pixel: Vec2) -> Vec2 {
    Hani::on_revolve_plane(&app.camera, app.viewport_size, pixel).expect("on the plane")
}

/// The point of a line on the glass at height `y`, between the two of its
/// points either side.
fn on_line(line: &[Vec2], y: f32) -> Option<Vec2> {
    line.windows(2).find_map(|pair| {
        let (a, b) = (pair[0], pair[1]);
        let (low, high) = (a.y.min(b.y), a.y.max(b.y));
        (low <= y && y <= high && high > low).then(|| a.lerp(b, (y - a.y) / (b.y - a.y)))
    })
}

fn made(app: &Hani) -> &hani_core::Volume {
    app.doc.volume(app.doc.active()).expect("a body")
}

// --- what is made ---------------------------------------------------------

/// The line drawn beside the axis, Freehand in Edit as is the default, is
/// up until Revolve (Enter) spins it into a body round the axis: inside the
/// line all the way round, outside it beyond, and the model it was drawn
/// over untouched. The assertions are those of the test this replaced,
/// which drew the line with the revolve's own collection.
#[test]
fn a_line_beside_the_axis_becomes_a_body_round_it() {
    let (mut app, axis_x) = armed();
    let bodies = app.doc.body_count();
    let before = app.doc.active_volume().sample_world(Vec3::ZERO);
    assert!(app.revolve_layer().is_some(), "the axis is drawn");
    draw(&mut app, &upright(axis_x, 60.0));
    assert_eq!(app.doc.body_count(), bodies, "spun at the release with Edit on");
    assert!(app.sketch.sketcher.editing(), "the profile is not up: {}", app.status);
    key(&mut app, Named::Enter);
    assert_eq!(app.doc.body_count(), bodies + 1, "{}", app.status);
    assert!(!app.revolve.armed, "put away once it has made one");
    assert!(!app.sketch.sketcher.is_up(), "the profile outlived its body");
    let made = made(&app);
    let (target, up) = axis_of(&app.camera);
    let across = across_mm(&app, Vec2::new(axis_x + 60.0, 300.0)).x;
    let right = app.camera.right();
    let facing = (app.camera.target - app.camera.eye()).normalize();
    assert!(made.sample_world(target + right * across * 0.9) < 0.0, "inside the drawn line");
    assert!(made.sample_world(target + right * across * 1.1) > 0.0, "outside it");
    assert!(made.sample_world(target - right * across * 0.9) < 0.0, "and on the far side");
    assert!(made.sample_world(target + facing * across * 0.9) < 0.0, "and all the way round");
    assert!(made.sample_world(target + up * across * 10.0) > 0.0, "it ends");
    assert_eq!(
        app.doc.volume(app.doc.nodes()[0].id).expect("a body").sample_world(Vec3::ZERO),
        before,
        "the model it was drawn over changed"
    );
    assert!(app.status.starts_with("revolved a line of"), "{}", app.status);
    drop(app.revolve_panel());
}

/// With Edit off the release spins the line, and the Revolve button
/// spins one up as Enter does.
#[test]
fn with_edit_off_the_release_spins_and_the_button_spins_a_line_up() {
    let (mut app, axis_x) = armed();
    let bodies = app.doc.body_count();
    update(&mut app, Message::Sketch(SketchMessage::RevolveEdit(false)));
    draw(&mut app, &upright(axis_x, 60.0));
    assert_eq!(app.doc.body_count(), bodies + 1, "{}", app.status);
    assert!(!app.sketch.sketcher.is_up());

    let (mut app, axis_x) = armed();
    draw(&mut app, &upright(axis_x, 60.0));
    update(&mut app, Message::Sketch(SketchMessage::Apply));
    land_what_was_begun(&mut app);
    assert_eq!(app.doc.body_count(), bodies + 1, "{}", app.status);
}

/// A dot is refused with its own sentence, and nothing is made; Escape
/// then puts the axis away.
#[test]
fn a_dot_makes_nothing_and_escape_puts_it_away() {
    let (mut app, _) = armed();
    let bodies = app.doc.body_count();
    draw(&mut app, &[(500.0, 300.0)]);
    assert_eq!(app.doc.body_count(), bodies);
    assert_eq!(app.status, "nothing revolved: draw a line beside the axis");
    assert!(app.revolve.armed, "a refusal put the axis away");
    escape(&mut app);
    assert!(!app.revolve.armed);
    assert_eq!(app.status, "revolve put away");
}

/// A Freehand loop let go on its start closes, and is spun as a ring: solid
/// where the loop was, all the way round, and open down the axis.
#[test]
fn a_closed_loop_beside_the_axis_is_spun_into_a_ring() {
    let (mut app, axis_x) = armed();
    let bodies = app.doc.body_count();
    draw(&mut app, &round(axis_x + 120.0, 300.0, 40.0));
    let up = app.revolve_profile_drawn().expect("the loop is up");
    assert!(up.closed, "a loop let go on its start did not close");
    key(&mut app, Named::Enter);
    assert_eq!(app.doc.body_count(), bodies + 1, "{}", app.status);
    assert!(app.status.starts_with("revolved a closed line"), "{}", app.status);
    let made = made(&app);
    let (target, up) = axis_of(&app.camera);
    let right = app.camera.right();
    let facing = (app.camera.target - app.camera.eye()).normalize();
    let middle = across_mm(&app, Vec2::new(axis_x + 120.0, 300.0)).x;
    let outer = across_mm(&app, Vec2::new(axis_x + 180.0, 300.0)).x;
    let tube = across_mm(&app, Vec2::new(axis_x + 120.0, 240.0)).y;
    assert!(made.sample_world(target + right * middle) < 0.0, "not solid in the loop");
    assert!(made.sample_world(target - right * middle) < 0.0, "nor across the axis");
    assert!(made.sample_world(target + facing * middle) < 0.0, "nor all the way round");
    assert!(made.sample_world(target) > 0.0, "solid on the axis: the ring has no hole");
    assert!(made.sample_world(target + right * outer) > 0.0, "solid beyond the loop");
    assert!(made.sample_world(target + right * middle + up * tube) > 0.0, "solid above it");
}

/// A closed loop across the axis is refused with its own sentence, and
/// nothing is made; the axis stays up for another.
#[test]
fn a_closed_loop_across_the_axis_is_refused() {
    let (mut app, axis_x) = armed();
    let bodies = app.doc.body_count();
    draw(&mut app, &round(axis_x, 300.0, 60.0));
    key(&mut app, Named::Enter);
    assert_eq!(app.doc.body_count(), bodies);
    assert_eq!(app.status, "nothing revolved: a closed line must stay on one side of the axis");
    assert!(app.revolve.armed);
    assert!(!app.unsaved);
}

/// Shift holds a Line to steps of 15 degrees: one drawn a few degrees off
/// upright is upright, and spun into a cylinder as wide at both ends.
#[test]
fn shift_steps_a_line_upright() {
    let (mut app, axis_x) = armed();
    update(&mut app, Message::Sketch(SketchMessage::RevolveShape(Shape::Line)));
    app.shift = true;
    // 10 px across in 300 down: 1.9 degrees off upright (arithmetic).
    draw(&mut app, &[(axis_x + 60.0, 150.0), (axis_x + 70.0, 450.0)]);
    let line = app.revolve_profile_drawn().expect("the line is up").line();
    assert!((line[0].x - line[1].x).abs() < 0.5, "not stepped upright: {line:?}");
    app.shift = false;
    key(&mut app, Named::Enter);
    let made = made(&app);
    let (target, up) = axis_of(&app.camera);
    let right = app.camera.right();
    for y in [180.0, 420.0] {
        let point = across_mm(&app, Vec2::new(line[0].x, y));
        let side = target + up * point.y;
        assert!(made.sample_world(side + right * point.x * 0.9) < 0.0, "thin at {y}");
        assert!(made.sample_world(side + right * point.x * 1.1) > 0.0, "wide at {y}");
    }
}

/// The view turned, zoomed and the window resized with the profile up:
/// the line stays on the glass, and Revolve spins it about the axis as the
/// camera has it then, at the size it now stands for. A scale of the
/// interface reaches the viewport as a change of its logical size, which
/// the resize is.
#[test]
fn the_view_turned_zoomed_and_resized_spins_the_line_as_it_stands_then() {
    let (mut app, axis_x) = armed();
    let line = upright(axis_x, 120.0);
    draw(&mut app, &line);
    let drawn = app.revolve_profile_drawn().expect("up").line();
    let turned = (app.camera.yaw, app.camera.pitch);
    // A turn with the right button.
    moved(&mut app, 700.0, 500.0);
    app.on_pointer(PointerEvent::Pressed {
        button: PointerButton::Right,
        position: at(700.0, 500.0),
        size: SIZE,
    });
    moved(&mut app, 740.0, 470.0);
    app.on_pointer(PointerEvent::Released { button: PointerButton::Right });
    assert_ne!((app.camera.yaw, app.camera.pitch), turned, "the right drag turned nothing");
    // A zoom with the wheel.
    let distance = app.camera.distance;
    app.on_pointer(PointerEvent::Scrolled { amount: 2.0, position: at(400.0, 300.0), size: SIZE });
    assert_ne!(app.camera.distance, distance, "the wheel zoomed nothing");
    // A smaller window.
    let size = Vector::new(640.0, 480.0);
    app.on_pointer(PointerEvent::Moved { position: at(320.0, 240.0), size });
    assert_eq!(app.revolve_profile_drawn().expect("still up").line(), drawn, "the line moved");
    key(&mut app, Named::Enter);
    assert!(app.status.starts_with("revolved"), "{}", app.status);
    let made = made(&app);
    let (target, up) = axis_of(&app.camera);
    let right = app.camera.right();
    // Along the line as fitted, every 30 px down it.
    let mut sampled = 0;
    for pixel in (0..=8).filter_map(|step| on_line(&drawn, 180.0 + step as f32 * 30.0)) {
        let point = across_mm(&app, pixel);
        let side = target + up * point.y;
        assert!(made.sample_world(side + right * point.x * 0.9) < 0.0, "hollow inside {pixel}");
        assert!(made.sample_world(side + right * point.x * 1.1) > 0.0, "solid past {pixel}");
        sampled += 1;
    }
    assert_eq!(sampled, 9, "the line does not reach from 180 to 420");
}

// --- the state machine ----------------------------------------------------

/// The axis put away, by its button or with its button still down, takes
/// the profile with it, and no release or Enter after spins it.
#[test]
fn the_axis_put_away_takes_the_profile_with_it() {
    let (mut app, axis_x) = armed();
    let bodies = app.doc.body_count();
    draw(&mut app, &upright(axis_x, 60.0));
    update(&mut app, Message::Revolve(RevolveMessage::Armed(false)));
    assert!(!app.sketch.sketcher.is_up(), "the profile outlived its axis");
    key(&mut app, Named::Enter);
    assert_eq!(app.doc.body_count(), bodies);

    // Half drawn, the button down.
    let (mut app, axis_x) = armed();
    let line = upright(axis_x, 60.0);
    moved(&mut app, line[0].0, line[0].1);
    press(&mut app, at(line[0].0, line[0].1));
    for (x, y) in &line[1..] {
        moved(&mut app, *x, *y);
    }
    update(&mut app, Message::Revolve(RevolveMessage::Armed(false)));
    release(&mut app);
    key(&mut app, Named::Enter);
    assert_eq!(app.doc.body_count(), bodies, "the release spun a line its axis had gone from");
    assert!(app.drag.is_none());
}

/// Another tool taken up puts the axis away and the profile with it.
#[test]
fn another_tool_puts_the_axis_away() {
    let (mut app, axis_x) = armed();
    let bodies = app.doc.body_count();
    draw(&mut app, &upright(axis_x, 60.0));
    let tool = app.tool;
    let other = if tool == Tool::Mask { Tool::Cut } else { Tool::Mask };
    update(&mut app, Message::ToolChanged(other));
    assert_ne!(app.tool, tool, "the fixture took up no other tool");
    assert!(!app.revolve.armed, "the axis stayed up under {:?}", app.tool);
    assert!(!app.sketch.sketcher.is_up() || app.sketch.purpose != Some(CutDrag::Revolve));
    key(&mut app, Named::Enter);
    assert_eq!(app.doc.body_count(), bodies);
}

/// The axis put up takes a sketch up for another tool: Part's Line, here,
/// which Enter would otherwise part the body with.
#[test]
fn the_axis_put_up_takes_another_tools_sketch() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    update(&mut app, Message::RailChosen(crate::message::Rail::Part));
    update(&mut app, Message::Ring(crate::message::RingMessage::Way(CutWay::Line)));
    update(&mut app, Message::Sketch(SketchMessage::PartEdit(true)));
    draw(&mut app, &[(100.0, 300.0), (700.0, 300.0)]);
    assert_eq!(app.sketch.purpose, Some(CutDrag::Line), "the fixture drew no Line: {}", app.status);
    update(&mut app, Message::Revolve(RevolveMessage::Armed(true)));
    assert!(!app.sketch.sketcher.is_up(), "Part's line stayed up under the axis");
    assert_eq!(app.sketch.purpose, None);
}

/// Another workspace puts the axis away and the profile with it.
#[test]
fn another_workspace_puts_the_axis_away() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    update(&mut app, Message::Revolve(RevolveMessage::Armed(true)));
    moved(&mut app, 400.0, 300.0);
    let axis_x = app.revolve_axis_x().expect("on screen");
    let bodies = app.doc.body_count();
    draw(&mut app, &upright(axis_x, 60.0));
    assert!(app.sketch.sketcher.editing());
    update(&mut app, Message::WorkspaceChosen(Workspace::Sculpt));
    assert!(!app.revolve.armed);
    assert!(!app.sketch.sketcher.is_up(), "the profile outlived its workspace");
    key(&mut app, Named::Enter);
    assert_eq!(app.doc.body_count(), bodies);
}

/// A new document takes the profile, which was drawn over the one that
/// went; the axis stays up for the next.
#[test]
fn a_new_document_takes_the_profile() {
    let (mut app, axis_x) = armed();
    draw(&mut app, &upright(axis_x, 60.0));
    app.reset_sculpt();
    assert!(!app.sketch.sketcher.is_up(), "the profile outlived its document");
    let bodies = app.doc.body_count();
    key(&mut app, Named::Enter);
    assert_eq!(app.doc.body_count(), bodies);
}

/// The body made is one entry: one undo takes it, and the redo brings it
/// back. Undo with a profile up leaves the profile, which is on the glass.
#[test]
fn the_body_is_one_undo_and_undo_leaves_a_profile_up() {
    let (mut app, axis_x) = armed();
    let bodies = app.doc.body_count();
    update(&mut app, Message::Sketch(SketchMessage::RevolveEdit(false)));
    draw(&mut app, &upright(axis_x, 60.0));
    assert_eq!(app.doc.body_count(), bodies + 1, "{}", app.status);
    update(&mut app, Message::Undo);
    assert_eq!(app.doc.body_count(), bodies, "one undo did not take the body");
    update(&mut app, Message::Redo);
    assert_eq!(app.doc.body_count(), bodies + 1, "the redo did not bring it back");

    update(&mut app, Message::Revolve(RevolveMessage::Armed(true)));
    update(&mut app, Message::Sketch(SketchMessage::RevolveEdit(true)));
    draw(&mut app, &upright(axis_x, 90.0));
    update(&mut app, Message::Undo);
    assert_eq!(app.doc.body_count(), bodies, "{}", app.status);
    assert!(app.sketch.sketcher.editing(), "undo dropped the profile");
    key(&mut app, Named::Enter);
    assert_eq!(app.doc.body_count(), bodies + 1, "{}", app.status);
}

/// Escape takes the profile first and leaves the axis; the next puts the
/// axis away.
#[test]
fn escape_takes_the_profile_and_then_the_axis() {
    let (mut app, axis_x) = armed();
    draw(&mut app, &upright(axis_x, 60.0));
    escape(&mut app);
    assert!(!app.sketch.sketcher.is_up(), "Escape left the profile");
    assert!(app.revolve.armed, "the first Escape put the axis away");
    assert_eq!(app.status, "cancelled the profile");
    escape(&mut app);
    assert!(!app.revolve.armed, "the second Escape left the axis");
    assert!(!app.unsaved);
}

/// A press on the navigation cube is the cube's: no profile begins, and a
/// profile up stays up while the view turns to the face pressed.
#[test]
fn a_press_on_the_cube_is_the_cubes() {
    let (mut app, axis_x) = armed();
    let cube = (0..SIZE.x as i32)
        .step_by(4)
        .flat_map(|x| (0..SIZE.y as i32).step_by(4).map(move |y| Vec2::new(x as f32, y as f32)))
        .find(|pixel| {
            crate::navcube::pick(&app.camera, app.viewport_size, *pixel)
                .is_some_and(|part| part.extremes == 1)
        })
        .expect("a face of the cube on screen");
    draw(&mut app, &[(cube.x, cube.y)]);
    assert!(app.flight.take().is_some(), "the cube did not turn the view: {}", app.status);
    assert!(!app.sketch.sketcher.is_up(), "a press on the cube began a profile");
    assert!(app.drag.is_none());
    assert!(app.revolve.armed);

    draw(&mut app, &upright(axis_x, 60.0));
    let drawn = app.revolve_profile_drawn().expect("up").line();
    draw(&mut app, &[(cube.x, cube.y)]);
    assert!(app.flight.is_some(), "the cube did not turn the view with a profile up");
    assert_eq!(app.revolve_profile_drawn().expect("still up").line(), drawn);
}

/// A second button while the profile's is down does nothing, and the
/// profile goes on to be spun.
#[test]
fn a_second_button_while_drawing_does_nothing() {
    let (mut app, axis_x) = armed();
    let bodies = app.doc.body_count();
    update(&mut app, Message::Sketch(SketchMessage::RevolveEdit(false)));
    let line = upright(axis_x, 60.0);
    moved(&mut app, line[0].0, line[0].1);
    press(&mut app, at(line[0].0, line[0].1));
    for (x, y) in &line[1..15] {
        moved(&mut app, *x, *y);
    }
    app.on_pointer(PointerEvent::Pressed {
        button: PointerButton::Right,
        position: at(line[15].0, line[15].1),
        size: SIZE,
    });
    app.on_pointer(PointerEvent::Released { button: PointerButton::Right });
    for (x, y) in &line[15..] {
        moved(&mut app, *x, *y);
    }
    release(&mut app);
    assert_eq!(app.doc.body_count(), bodies + 1, "{}", app.status);
}

/// The profile has no mirror twin and shades nothing, with a mirror plane
/// on; the axis layer draws its reflection across the axis.
#[test]
fn the_profile_has_no_twin_and_no_region() {
    let (mut app, axis_x) = armed();
    update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
    draw(&mut app, &upright(axis_x, 60.0));
    let shown = app.sketch_drawing().expect("the profile is drawn");
    assert!(shown.twins.is_empty(), "the profile has a twin");
    assert!(shown.region.is_empty(), "the profile shades a region");
    let line = app.revolve_profile_drawn().expect("up").line();
    for (pixel, image) in line.iter().zip(mirrored(&line, axis_x)) {
        assert!((pixel.x - axis_x + (image.x - axis_x)).abs() < 1e-3, "{pixel} {image}");
        assert_eq!(pixel.y, image.y);
    }
    assert!(app.revolve_layer().is_some());
}

// --- the bar and what is kept ---------------------------------------------

/// With the axis up the bar has the four shapes and Edit, each with a tip,
/// and no Flip or Through; Revolve and Drop come while a profile is up.
#[test]
fn the_bar_has_the_shapes_and_edit_and_revolve_only_while_a_profile_is_up() {
    let (mut app, axis_x) = armed();
    let tips = tips_of(|| app.sketch_bar());
    assert_eq!(tips.len(), 5, "{tips:?}");
    assert_eq!(
        tips[0], "A straight line from the press to the release, spun round the axis",
        "{tips:?}"
    );
    assert_eq!(tips[4], "Keep the finished line up to move its points before it is spun");
    for word in ["other side", "all the way through"] {
        assert!(tips.iter().all(|tip| !tip.contains(word)), "{word}: {tips:?}");
    }
    draw(&mut app, &upright(axis_x, 60.0));
    let tips = tips_of(|| app.sketch_bar());
    assert_eq!(tips.len(), 7, "{tips:?}");
    assert_eq!(tips[5], "Spin the line round the axis into a new body (Enter)");
    assert_eq!(tips[6], "Put the line away without revolving (Escape)");
    update(&mut app, Message::Revolve(RevolveMessage::Armed(false)));
    // What is left is the tool's own bar, the brush's Stroke strip under
    // Sculpt (`app/sketch_stroke.rs`), as it is with no axis ever armed.
    let left = tips_of(|| app.sketch_bar());
    let own = super::super::test_support::app();
    assert_eq!(app.tool, own.tool);
    assert_eq!(left, tips_of(|| own.sketch_bar()), "the revolve's bar outlived its axis");
    assert!(!left.is_empty(), "no Stroke strip under Sculpt");
    for tip in [&tips[0], &tips[4], &tips[5], &tips[6]] {
        assert!(!left.contains(tip), "the revolve's own {tip:?} is on the bar: {left:?}");
    }
}

/// The shape changed with a profile up takes the profile, which was drawn
/// as the other; Edit changed leaves it.
#[test]
fn the_shape_changed_takes_the_profile_up() {
    let (mut app, axis_x) = armed();
    draw(&mut app, &upright(axis_x, 60.0));
    update(&mut app, Message::Sketch(SketchMessage::RevolveEdit(true)));
    assert!(app.sketch.sketcher.editing(), "Edit took the profile");
    update(&mut app, Message::Sketch(SketchMessage::RevolveShape(Shape::Freehand)));
    assert!(app.sketch.sketcher.editing(), "the same shape took the profile");
    update(&mut app, Message::Sketch(SketchMessage::RevolveShape(Shape::Curve)));
    assert!(!app.sketch.sketcher.is_up(), "a profile drawn as Freehand stayed up as a Curve");
}

/// The revolve's shape and Edit come back as they were kept, nonsense in
/// their place is the default (Freehand, Edit on), and neither touches the
/// cut's, the mask's or Part's.
#[test]
fn the_revolves_settings_are_kept_apart_from_the_others() {
    let default = SketchSettings::default();
    assert_eq!((default.revolve_shape, default.revolve_edit), (Shape::Freehand, true));
    for shape in Shape::ALL {
        for edit in [false, true] {
            let settings = SketchSettings { revolve_shape: shape, revolve_edit: edit, ..default };
            assert_eq!(SketchSettings::from_setting(&settings.setting()), settings);
        }
    }
    let read = SketchSettings::from_setting("revolve_shape = spiral\nrevolve_edit = maybe\n");
    assert_eq!(read, default);
    let read = SketchSettings::from_setting("revolve_shape = line\nrevolve_edit = false\n");
    assert_eq!(read, SketchSettings { revolve_shape: Shape::Line, revolve_edit: false, ..default });

    let (mut app, _) = armed();
    let before = app.sketch.settings;
    update(&mut app, Message::Sketch(SketchMessage::RevolveShape(Shape::Polyline)));
    update(&mut app, Message::Sketch(SketchMessage::RevolveEdit(!before.revolve_edit)));
    let after = app.sketch.settings;
    assert_eq!(
        SketchSettings {
            revolve_shape: before.revolve_shape,
            revolve_edit: before.revolve_edit,
            ..after
        },
        before,
        "the revolve's controls moved another tool's settings"
    );
    assert_eq!((after.revolve_shape, after.revolve_edit), (Shape::Polyline, !before.revolve_edit));
    update(&mut app, Message::Sketch(SketchMessage::Shape(Shape::Curve)));
    update(&mut app, Message::Sketch(SketchMessage::MaskEdit(!after.mask_edit)));
    update(&mut app, Message::Sketch(SketchMessage::PartEdit(!after.part_edit)));
    let last = app.sketch.settings;
    assert_eq!((last.revolve_shape, last.revolve_edit), (after.revolve_shape, after.revolve_edit));
}

// --- at the axis (the review of pull request 408) ---------------------------

/// The axis up, with Edit as `edit`.
fn armed_with(edit: bool) -> (Hani, f32) {
    let (mut app, axis_x) = armed();
    update(&mut app, Message::Sketch(SketchMessage::RevolveEdit(edit)));
    (app, axis_x)
}

/// A ball's outline as a hand draws it: an arc of 41 points from the top of
/// the axis round to the right and back to its foot, the circle's middle
/// at (`axis_x`, 300), `off_top` and `off_bottom` pixels right of the axis
/// at its two ends, and the arc between them leaning from one to the other.
fn ball(axis_x: f32, radius: f32, off_top: f32, off_bottom: f32) -> Vec<(f32, f32)> {
    (0..=40)
        .map(|step| {
            let t = step as f32 / 40.0;
            let turn = std::f32::consts::PI * t;
            let off = off_top + (off_bottom - off_top) * t;
            (axis_x + off + radius * turn.sin(), 300.0 - radius * turn.cos())
        })
        .collect()
}

/// A half disc against the axis: down the axis `off` pixels right of it,
/// from 300 - `radius` to 300 + `radius`, then a half circle out to the right
/// and back to the first point.
fn half_disc(axis_x: f32, off: f32, radius: f32) -> Vec<(f32, f32)> {
    let mut pixels = Vec::new();
    for step in 0..=20 {
        pixels.push((axis_x + off, 300.0 - radius + 2.0 * radius * step as f32 / 20.0));
    }
    for step in 1..=40 {
        let turn = std::f32::consts::PI * step as f32 / 40.0;
        pixels.push((axis_x + off + radius * turn.sin(), 300.0 + radius * turn.cos()));
    }
    pixels
}

/// A click at (`x`, `y`).
fn click(app: &mut Hani, x: f32, y: f32) {
    moved(app, x, y);
    press(app, at(x, y));
    release(app);
}

/// A Polyline through `points`, closed by a click on the first.
fn closed_polyline(app: &mut Hani, points: &[(f32, f32)]) {
    update(app, Message::Sketch(SketchMessage::RevolveShape(Shape::Polyline)));
    for (x, y) in points.iter().chain(&points[..1]) {
        click(app, *x, *y);
    }
}

/// Spun with Edit off, or with Edit on and then Enter; whether a body was
/// made, and what the status line said.
fn spun(app: &mut Hani, edit: bool, bodies: usize) -> Result<(), String> {
    if edit {
        key(app, Named::Enter);
    }
    if app.doc.body_count() == bodies + 1 { Ok(()) } else { Err(app.status.clone()) }
}

/// **A ball drawn from the axis round and back to it is solid.** Its ends
/// are a ball's width apart, within the reach that closes a Freehand line
/// for a small one, and closed by the chord between them it was spun into
/// a ring round a hole down the axis, or refused as too thin (the review of
/// pull request 408, *ball r 12 with Edit on* and the rest). An end within
/// [`AXIS_SNAP_PX`] of the axis keeps the line open for the axis to close.
/// Each of the radii the review drew, each end 0, 1 and 2 pixels either
/// side and 3 on the near side, with Edit on and off: inside at the ball's
/// middle, on the axis.
#[test]
fn a_ball_drawn_from_the_axis_and_back_is_solid() {
    let mut faults = Vec::new();
    for radius in [8.0f32, 12.0, 13.5] {
        for off in [0.0f32, 1.0, -1.0, 2.0, -2.0, 3.0] {
            for edit in [true, false] {
                let (mut app, axis_x) = armed_with(edit);
                let bodies = app.doc.body_count();
                draw(&mut app, &ball(axis_x, radius, off, off));
                if edit {
                    let up = app.revolve_profile_drawn().expect("the arc is up");
                    if up.closed {
                        faults.push(format!("r {radius} off {off}: the arc closed"));
                    }
                }
                let case = format!("r {radius} off {off} edit {edit}");
                if let Err(why) = spun(&mut app, edit, bodies) {
                    faults.push(format!("{case}: nothing made: {why}"));
                    continue;
                }
                let middle = made(&app).sample_world(app.camera.target);
                if middle >= 0.0 {
                    faults.push(format!("{case}: outside at the middle, {middle:.2}"));
                }
            }
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

/// **A small ball drawn a little off the axis is solid too** (issue 412):
/// its outline never goes further from where it began than the reach that
/// closes a line, and its ends are further from each other than from the
/// axis, so the axis closes it. From 5 pixels off, past the snap, it was spun
/// round a hole. A loop is a ring still, a small one let go short too.
#[test]
fn a_small_ball_drawn_a_little_off_the_axis_is_solid() {
    let mut faults = Vec::new();
    for radius in [8.0f32, 10.0, 12.0, 13.5] {
        for off in [4.5f32, 5.0, 6.0, 8.0, -5.0, -8.0] {
            for edit in [true, false] {
                let (mut app, axis_x) = armed_with(edit);
                let bodies = app.doc.body_count();
                let mut arc = ball(axis_x, radius, off.abs(), off.abs());
                if off < 0.0 {
                    // Drawn up from its foot, on the other side.
                    arc = arc.iter().rev().map(|(x, y)| (2.0 * axis_x - x, *y)).collect();
                }
                draw(&mut app, &arc);
                let case = format!("r {radius} off {off} edit {edit}");
                match spun(&mut app, edit, bodies) {
                    Err(why) => faults.push(format!("{case}: nothing made: {why}")),
                    Ok(()) => {
                        let middle = made(&app).sample_world(app.camera.target);
                        if middle >= 0.0 {
                            faults.push(format!("{case}: outside at the middle, {middle:.2}"));
                        }
                    }
                }
            }
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");

    let (mut app, axis_x) = armed_with(true);
    draw(&mut app, &round(axis_x + 40.0, 300.0, 16.0));
    assert!(app.revolve_profile_drawn().expect("the loop is up").closed, "a loop 32 px across");

    for radius in [8.0f32, 10.0, 13.0] {
        for off in [5.0f32, 20.0, 40.0, 100.0] {
            for short in [4.0f32, 8.0, 12.0] {
                // A small one that near, with that much of it wanting, is as
                // much a ball's outline as a loop.
                if off == 5.0 && short > radius {
                    continue;
                }
                let (mut app, axis_x) = armed_with(true);
                let turn = std::f32::consts::TAU - short / radius;
                let middle = axis_x + off + radius;
                let arc: Vec<(f32, f32)> = (0..=40)
                    .map(|k| std::f32::consts::PI + turn * k as f32 / 40.0)
                    .map(|at| (middle + radius * at.cos(), 300.0 + radius * at.sin()))
                    .collect();
                draw(&mut app, &arc);
                let closed = app.revolve_profile_drawn().expect("the loop is up").closed;
                assert!(closed, "a loop of {radius} px, {off} off, let go {short} short");
            }
        }
    }
}

/// The cut's Freehand line still closes on its ends wherever it is drawn:
/// the axis keeps only the revolve's open.
#[test]
fn the_axis_keeps_only_the_revolves_line_open() {
    let mut app = app();
    update(&mut app, Message::ToolChanged(Tool::Cut));
    update(&mut app, Message::Sketch(SketchMessage::Shape(Shape::Freehand)));
    update(&mut app, Message::Sketch(SketchMessage::Edit(true)));
    moved(&mut app, 400.0, 300.0);
    let axis_x = app.revolve_axis_x().expect("the target is on screen");
    draw(&mut app, &ball(axis_x, 12.0, 0.0, 0.0));
    let up = app.sketch.sketcher.picture().expect("the cut's line is up");
    assert!(up.sketch.closed, "the cut's arc, ends 24 pixels apart, did not close");
}

/// **A half disc drawn against the axis is solid on the axis.** A line down
/// the axis by hand is a pixel or three off it, and the core's snap, half a
/// voxel, is a pixel at the first view: drawn 2 or 3 pixels right, or 2
/// left, the half disc was spun round a hole, or refused as crossing the
/// axis (the review of pull request 408). Points within [`AXIS_SNAP_PX`] are
/// put on the axis. Its ends are on the axis, so it is left open, and its
/// run down the axis is not taken for surface.
#[test]
fn a_half_disc_against_the_axis_is_solid_on_it() {
    let mut faults = Vec::new();
    for off in [0.0f32, 1.0, 2.0, 3.0, -1.0, -2.0, -3.0] {
        for edit in [true, false] {
            let (mut app, axis_x) = armed_with(edit);
            let bodies = app.doc.body_count();
            draw(&mut app, &half_disc(axis_x, off, 60.0));
            let case = format!("off {off} edit {edit}");
            if let Err(why) = spun(&mut app, edit, bodies) {
                faults.push(format!("{case}: nothing made: {why}"));
                continue;
            }
            let (target, up) = axis_of(&app.camera);
            let half = across_mm(&app, Vec2::new(axis_x, 270.0)).y;
            for (name, at) in [("middle", target), ("above", target + up * half)] {
                let inside = made(&app).sample_world(at);
                if inside >= 0.0 {
                    faults.push(format!("{case}: outside on the axis, {name}, {inside:.2}"));
                }
            }
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

/// **A closed profile a little off the axis meshes whole.** A rectangle
/// whose near side was more than half a voxel off the axis (0.125 mm) and
/// less than a voxel and a bit was spun round a hole a voxel or two wide,
/// whose mesh had non-manifold edges (the review of pull request 408,
/// `probe_snap_and_crossing_meet`). Within [`AXIS_SNAP_PX`] the near side is
/// put on the axis: solid on it, and no edge of the mesh open or shared by
/// more than two triangles.
///
/// Looked at level, so that the axis is the grid's: at the opening view's
/// slant even a line 40 pixels from the axis meshes with non-manifold
/// edges, which is not the axis' doing (said in the pull request).
#[test]
fn a_rectangle_a_little_off_the_axis_meshes_whole() {
    for near_mm in [0.1251f32, 0.2, 0.3] {
        let (mut app, _) = armed_with(false);
        app.camera.yaw = 0.0;
        app.camera.pitch = 0.0;
        moved(&mut app, 400.0, 300.0);
        let axis_x = app.revolve_axis_x().expect("the axis is up");
        let per_px = across_mm(&app, Vec2::new(axis_x + 100.0, 300.0)).x / 100.0;
        let near = axis_x + near_mm / per_px;
        assert!(near - axis_x <= AXIS_SNAP_PX, "{near_mm} mm is past the snap at {per_px} mm");
        let bodies = app.doc.body_count();
        closed_polyline(
            &mut app,
            &[(near, 220.0), (near + 40.0, 220.0), (near + 40.0, 380.0), (near, 380.0)],
        );
        assert_eq!(app.doc.body_count(), bodies + 1, "{near_mm} mm: {}", app.status);
        let made = made(&app);
        assert!(made.sample_world(app.camera.target) < 0.0, "{near_mm} mm: hollow on the axis");
        let (_, report) = made.export_mesh();
        assert_eq!(
            (report.non_manifold_edges, report.boundary_edges),
            (0, 0),
            "{near_mm} mm: {}",
            report.summary()
        );
    }
}

/// Past the snap on the far side a closed profile still crosses the axis,
/// and is refused.
#[test]
fn a_closed_profile_past_the_snap_across_the_axis_is_refused() {
    let (mut app, axis_x) = armed_with(false);
    let bodies = app.doc.body_count();
    let far = axis_x - AXIS_SNAP_PX - 2.0;
    closed_polyline(
        &mut app,
        &[(far, 220.0), (axis_x + 60.0, 220.0), (axis_x + 60.0, 380.0), (far, 380.0)],
    );
    assert_eq!(app.doc.body_count(), bodies);
    assert_eq!(app.status, "nothing revolved: a closed line must stay on one side of the axis");
}

/// **A profile refused with Edit on stays up**, with the status line that
/// says why, to be mended by its knots; with Edit off it goes, as before.
/// Both refusals a drawn profile meets: across the axis, and too thin.
#[test]
fn a_profile_refused_in_edit_stays_up() {
    let across = |app: &mut Hani, axis_x: f32| draw(app, &round(axis_x + 20.0, 300.0, 60.0));
    let thin = |app: &mut Hani, axis_x: f32| {
        // A sliver: 140 pixels long and 1 high, half a pixel deep at most.
        closed_polyline(
            app,
            &[(axis_x + 60.0, 300.0), (axis_x + 200.0, 300.0), (axis_x + 130.0, 301.0)],
        )
    };
    type Drawing<'a> = &'a dyn Fn(&mut Hani, f32);
    let cases: [(&str, Drawing, &str); 2] = [
        ("across", &across, "nothing revolved: a closed line must stay on one side of the axis"),
        ("thin", &thin, "nothing revolved: the line is too thin"),
    ];
    for (name, draw_it, said) in cases {
        let (mut app, axis_x) = armed_with(true);
        let bodies = app.doc.body_count();
        draw_it(&mut app, axis_x);
        let drawn = app.revolve_profile_drawn().expect("the profile is up");
        key(&mut app, Named::Enter);
        assert_eq!(app.doc.body_count(), bodies, "{name}");
        assert!(app.status.starts_with(said), "{name}: {}", app.status);
        assert!(app.sketch.sketcher.editing(), "{name}: the refused profile went");
        assert_eq!(app.revolve_profile_drawn(), Some(drawn), "{name}: not as it was drawn");
        assert!(app.revolve.armed, "{name}");

        let (mut app, axis_x) = armed_with(false);
        draw_it(&mut app, axis_x);
        assert_eq!(app.doc.body_count(), bodies, "{name}");
        assert!(app.status.starts_with(said), "{name}: {}", app.status);
        assert!(!app.sketch.sketcher.is_up(), "{name}: up with Edit off");
    }
}

/// **The revolve armed in Transform makes a body**, where its button is,
/// with a body to move and with none. With the active body hidden the
/// gizmo is refused, Transform falls back to measuring, and measuring had
/// the press before the axis: the profile drawn was taken for the two
/// points of a measurement and nothing was made. The axis put up puts
/// measuring down, and measuring put up puts the axis away.
#[test]
fn the_revolve_armed_in_transform_makes_a_body() {
    for hidden in [false, true] {
        let mut app = app();
        update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
        if hidden {
            // A second body, so that the first may be hidden, and the
            // hidden one chosen: there is then nothing for the gizmo.
            update(&mut app, Message::Revolve(RevolveMessage::Armed(true)));
            update(&mut app, Message::Sketch(SketchMessage::RevolveEdit(false)));
            moved(&mut app, 400.0, 300.0);
            let axis_x = app.revolve_axis_x().expect("on screen");
            draw(&mut app, &upright(axis_x, 60.0));
            let second = app.doc.active();
            update(&mut app, Message::ActiveBodyVisibilityToggled);
            update(&mut app, Message::BodySelected(second));
            update(&mut app, Message::WorkspaceChosen(Workspace::Sculpt));
            update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
            assert!(app.gizmo.is_none(), "the fixture left the gizmo up");
            assert!(app.measure.armed, "the fixture did not fall back to measuring");
        } else {
            assert!(app.gizmo.is_some(), "the fixture has no gizmo up");
        }
        update(&mut app, Message::Revolve(RevolveMessage::Armed(true)));
        update(&mut app, Message::Sketch(SketchMessage::RevolveEdit(false)));
        assert!(!app.measure.armed, "hidden {hidden}: measuring stayed up under the axis");
        moved(&mut app, 400.0, 300.0);
        let axis_x = app.revolve_axis_x().expect("on screen");
        let bodies = app.doc.body_count();
        draw(&mut app, &upright(axis_x, 90.0));
        assert_eq!(app.doc.body_count(), bodies + 1, "hidden {hidden}: {}", app.status);
    }
    let (mut app, _) = armed();
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    assert!(!app.revolve.armed, "measuring and the axis were up together");
}

/// The axis put up over another tool's sketch says that sketch went.
#[test]
fn the_axis_put_up_says_another_tools_sketch_went() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    update(&mut app, Message::RailChosen(crate::message::Rail::Part));
    update(&mut app, Message::Ring(crate::message::RingMessage::Way(CutWay::Line)));
    update(&mut app, Message::Sketch(SketchMessage::PartEdit(true)));
    draw(&mut app, &[(100.0, 300.0), (700.0, 300.0)]);
    assert_eq!(app.sketch.purpose, Some(CutDrag::Line), "the fixture drew no Line: {}", app.status);
    update(&mut app, Message::Revolve(RevolveMessage::Armed(true)));
    assert_eq!(app.status, "revolve: Part's line put away; draw beside the axis");
    update(&mut app, Message::Revolve(RevolveMessage::Armed(false)));
    update(&mut app, Message::Revolve(RevolveMessage::Armed(true)));
    assert_eq!(app.status, "revolve: draw a line beside the axis");
}

/// The ends of an open profile on the axis: all but the innermost of each
/// run go, and a profile all on the axis is one point.
#[test]
fn an_open_profile_loses_its_runs_on_the_axis_at_its_ends() {
    let v = |x: f32, y: f32| Vec2::new(x, y);
    let line = vec![v(0.0, 0.0), v(0.0, 1.0), v(0.0, 2.0), v(1.0, 3.0), v(0.0, 4.0), v(0.0, 5.0)];
    assert_eq!(off_the_axis_at_the_ends(line), vec![v(0.0, 2.0), v(1.0, 3.0), v(0.0, 4.0)]);
    let middle = vec![v(1.0, 0.0), v(0.0, 1.0), v(0.0, 2.0), v(1.0, 3.0)];
    assert_eq!(off_the_axis_at_the_ends(middle.clone()), middle);
    assert_eq!(off_the_axis_at_the_ends(vec![v(0.0, 0.0), v(0.0, 1.0)]), vec![v(0.0, 0.0)]);
}
