// SPDX-License-Identifier: AGPL-3.0-only

//! Every tool in both views, perspective and orthographic (issue 420): what
//! is pressed on the screen is what changes, whichever way the view is
//! projected. The camera's own promises are `camera/projection_tests.rs`;
//! here they are asked of the tools that stand on them, by their messages
//! and the pointer.

use super::test_support::*;
use super::*;
use crate::message::{LensMessage, PointerEvent, TouchPhase};
use glam::{IVec3, Vec2, Vec3};
use hani_core::BrushKind;
use iced::Vector;

/// The view turned, tipped and rolled, closer in than it opens and with its
/// target off the middle of the ball: none of what is special about the
/// view the application opens with.
fn an_awkward_view(orthographic: bool) -> Hani {
    let mut app = app();
    update(&mut app, Message::Lens(LensMessage::Perspective(!orthographic)));
    app.camera.target = Vec3::new(4.0, -3.0, 2.0);
    app.camera.yaw = -0.7;
    app.camera.pitch = 0.45;
    app.camera.roll = 0.3;
    app.camera.distance *= 0.7;
    app.publish_camera();
    app
}

fn moved(app: &mut Hani, at: Vector) {
    app.on_pointer(PointerEvent::Moved { position: at, size: SIZE });
}

/// Where the middle of `voxels` is drawn.
fn drawn_at(app: &Hani, voxels: &[IVec3]) -> Vec2 {
    let sum: Vec3 = voxels.iter().map(|at| at.as_vec3()).sum();
    let middle = sum / voxels.len() as f32 * app.doc.voxel_size();
    app.camera.pixel_of(middle, Vec2::new(SIZE.x, SIZE.y)).expect("in the view")
}

/// Every second voxel along each axis whose distance is not what it was.
fn carved(before: &hani_core::Volume, after: &hani_core::Volume) -> Vec<IVec3> {
    let far = (MODEL_RADIUS_MM * 1.3 / after.voxel_size()) as i32;
    let along = || (-far..far).step_by(2);
    along()
        .flat_map(|x| along().flat_map(move |y| along().map(move |z| IVec3::new(x, y, z))))
        .filter(|at| before.sample_voxel(*at) != after.sample_voxel(*at))
        .collect()
}

/// Each brush, each paint that is laid where the pointer goes and the mask,
/// drawn along a short line off the middle of the view: what it changed is
/// drawn round the middle of that line, in either view, and for Move
/// round the press, whose surface it carries. The decal has a test of its
/// own that asks more of it (`app/decal.rs`).
#[test]
fn every_tool_works_where_it_is_pressed_in_both_views() {
    let (from, to) = (Vector::new(480.0, 230.0), Vector::new(510.0, 245.0));
    let pressed = Vec2::new(from.x, from.y);
    let middle = (pressed + Vec2::new(to.x, to.y)) * 0.5;
    let draw = |app: &mut Hani| {
        press(app, from);
        for step in 1..=4 {
            let way = step as f32 / 4.0;
            moved(app, Vector::new(from.x + 30.0 * way, from.y + 15.0 * way));
            update(app, Message::Frame);
        }
        release(app);
    };
    let holds = |app: &Hani, voxels: &[IVec3], round: Vec2, what: &str| {
        assert!(!voxels.is_empty(), "{what} changed nothing");
        let at = drawn_at(app, voxels);
        let a_millimetre = SIZE.y / (app.camera.half_height() * 2.0);
        let off = at.distance(round) / a_millimetre;
        assert!(off < 1.0, "{what} is drawn at {at}, {off} mm from {round}");
    };
    for orthographic in [false, true] {
        for kind in BrushKind::ALL.into_iter().filter(|kind| *kind != BrushKind::Paint) {
            let mut app = an_awkward_view(orthographic);
            update(&mut app, Message::Brush(BrushMessage::Kind(kind)));
            update(&mut app, Message::Brush(BrushMessage::Radius(3.0)));
            let before = app.doc.active_volume().shape_only();
            draw(&mut app);
            let changed = carved(&before, app.doc.active_volume());
            // A ball has no crease to pinch and no bump to smooth off, so
            // those two may leave it as it was.
            let idle = matches!(kind, BrushKind::Pinch | BrushKind::Smooth) && changed.is_empty();
            if !idle {
                let round = if kind == BrushKind::Move { pressed } else { middle };
                holds(&app, &changed, round, &format!("{kind:?}, orthographic {orthographic}"));
            }
        }
        for touch in [
            PaintTouch::Loaded,
            PaintTouch::Sponge,
            PaintTouch::Wash,
            PaintTouch::Contrast,
            PaintTouch::Airbrush,
        ] {
            let mut app = an_awkward_view(orthographic);
            update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
            update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
            update(&mut app, Message::Brush(BrushMessage::Radius(2.0)));
            // The airbrush sprays by the clock, so how much of a line it
            // lays is the machine's: it is pressed and let go.
            let round = if touch == PaintTouch::Airbrush {
                press(&mut app, from);
                release(&mut app);
                pressed
            } else {
                draw(&mut app);
                middle
            };
            let laid: Vec<IVec3> = painted_cells(&app).into_iter().map(|(at, _)| at).collect();
            holds(&app, &laid, round, &format!("{touch:?}, orthographic {orthographic}"));
        }
        let mut app = an_awkward_view(orthographic);
        update(&mut app, Message::ToolChanged(Tool::Mask));
        update(&mut app, Message::Brush(BrushMessage::Radius(2.0)));
        draw(&mut app);
        let masked: Vec<IVec3> = stored_mask(&app)
            .into_iter()
            .flat_map(|(coord, bytes)| {
                (0..bytes.0.len()).filter(move |index| bytes.0[*index] > 0).map(move |index| {
                    let side = hani_core::BRICK_DIM;
                    let (x, y, z) = (index % side, index / side % side, index / side / side);
                    coord.origin() + IVec3::new(x as i32, y as i32, z as i32)
                })
            })
            .collect();
        holds(&app, &masked, middle, &format!("the mask, orthographic {orthographic}"));
    }
}

/// The airbrush's spot is the size set, however far the orthographic view
/// is zoomed and whatever the field of view it would go back to (issue
/// 418). It was measured from an eye that view does not have: at the
/// opening view and at a quarter of its distance the spots were half and a
/// quarter as wide as the ring.
#[test]
fn an_orthographic_airbrush_sprays_the_size_set_at_any_zoom() {
    let sprayed = |orthographic: bool, zoom: f32, degrees: f32| {
        let mut app = app();
        update(&mut app, Message::Lens(LensMessage::FieldOfView(degrees)));
        update(&mut app, Message::Lens(LensMessage::Perspective(!orthographic)));
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Airbrush)));
        update(&mut app, Message::Brush(BrushMessage::Radius(4.0)));
        app.camera.distance *= zoom;
        app.publish_camera();
        press(&mut app, centre_of_viewport());
        release(&mut app);
        covered_voxels(&app)
    };
    let set = sprayed(true, 1.0, 45.0);
    assert!(set > 0, "nothing was sprayed");
    for (zoom, degrees) in [(0.25, 45.0), (3.0, 45.0), (1.0, 12.0), (0.5, 90.0)] {
        assert_eq!(sprayed(true, zoom, degrees), set, "at {zoom} of the distance, {degrees}");
    }
    // In perspective it is held at the eye, and nearer is narrower.
    assert!(sprayed(false, 0.6, 45.0) < sprayed(false, 1.0, 45.0));
}

/// The lens changed under a pointer that has not moved: the brush's ring is
/// on what is under the pointer now. It stayed on what had been, tens of
/// pixels off, and the wheel zoomed about that.
#[test]
fn the_ring_is_under_the_pointer_after_a_change_of_lens() {
    let mut app = app();
    let at = Vector::new(480.0, 230.0);
    moved(&mut app, at);
    let changes = [
        LensMessage::Perspective(false),
        LensMessage::Perspective(true),
        LensMessage::FieldOfView(80.0),
        LensMessage::Flipped,
    ];
    for change in changes {
        let what = format!("{change:?}");
        update(&mut app, Message::Lens(change));
        let hover = app.hover.expect("the pointer is over the ball");
        let drawn = app.camera.pixel_of(hover, Vec2::new(SIZE.x, SIZE.y)).expect("in view");
        let off = drawn.distance(Vec2::new(at.x, at.y));
        assert!(off < 1.0, "{what}: the ring is {off} px from the pointer");
    }
}

/// Two fingers spread apart bring what is under them nearer, and so does the
/// puck pushed in, by the same in either view.
#[test]
fn fingers_and_the_puck_zoom_alike_in_both_views() {
    let zoomed = |orthographic: bool| {
        let mut app = an_awkward_view(orthographic);
        let opened = app.camera.half_height();
        let mut finger = |finger: u64, phase: TouchPhase, x: f32| {
            let position = Vector::new(x, 300.0);
            app.on_pointer(PointerEvent::Touch { finger, phase, position, size: SIZE });
        };
        finger(1, TouchPhase::Down, 380.0);
        finger(2, TouchPhase::Down, 420.0);
        for step in 1..=10 {
            finger(1, TouchPhase::Moved, 380.0 - step as f32 * 8.0);
            finger(2, TouchPhase::Moved, 420.0 + step as f32 * 8.0);
        }
        finger(1, TouchPhase::Up, 300.0);
        finger(2, TouchPhase::Up, 500.0);
        let spread = app.camera.half_height() / opened;
        assert!(spread < 0.8, "orthographic {orthographic}: spread apart to {spread}");
        // Each axis in turn, the zoom among them.
        for axis in 0..6 {
            app.spacemouse.simulate(std::array::from_fn(|at| if at == axis { 300 } else { 0 }));
            app.drive_from_spacemouse(16.0);
        }
        (spread, app.camera.half_height() / opened)
    };
    let (perspective, orthographic) = (zoomed(false), zoomed(true));
    assert!(perspective.1 != perspective.0, "the puck moved nothing");
    assert!((perspective.0 - orthographic.0).abs() < 1.0e-3, "{perspective:?} {orthographic:?}");
    assert!((perspective.1 - orthographic.1).abs() < 1.0e-3, "{perspective:?} {orthographic:?}");
}

/// Undo and redo across a change of projection put back the model and not
/// the view: the projection is the application's, and no entry holds it.
#[test]
fn undo_across_a_change_of_projection_leaves_the_view() {
    let mut app = an_awkward_view(false);
    let clean = digest(&app);
    press(&mut app, centre_of_viewport());
    release(&mut app);
    let sculpted = digest(&app);
    assert_ne!(sculpted, clean, "the press changed nothing");
    update(&mut app, Message::Lens(LensMessage::Flipped));
    let seen = app.camera;
    update(&mut app, Message::Undo);
    assert_eq!((digest(&app), app.camera), (clean, seen));
    update(&mut app, Message::Redo);
    assert_eq!((digest(&app), app.camera), (sculpted, seen));
}
