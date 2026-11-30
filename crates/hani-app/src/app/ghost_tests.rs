// SPDX-License-Identifier: AGPL-3.0-only

//! Issue 240: which operations leave the stored field reading "surface"
//! where the mesher draws none (ghosts), or no "surface" where it draws one
//! (holes), counted on the ball the application opens with by driving it
//! with its own messages and pointer events; and that what the catch
//! preview draws now has neither, whatever the operation left.
//!
//! The counts are [`hani_core::surface::Census`]: `ghosts` and `holes` are
//! what the preview drew before issue 240 (every voxel within half a voxel
//! of nought, a step of its value down the unit gradient), `square_ghosts`
//! and `square_holes` what it draws now. Run with `--nocapture` to read
//! them; the pull request quotes them.

use glam::Vec2;
use hani_core::solid::Form;
use hani_core::surface::Census;

use super::adding::Insert;
use super::test_support::SIZE;
use super::*;
use crate::message::{AddMessage, DeformMessage, PointerButton, PointerEvent};

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
    // As if a frame followed: a move waits for one. See `pointer_in`.
    app.handle_moves();
}

fn pointer(app: &mut Hani, event: PointerEvent) {
    update(app, Message::Pointer(event));
}

fn at(point: Vec2) -> iced::Vector {
    iced::Vector::new(point.x, point.y)
}

/// A drag from one pixel to another, in a dozen moves, released.
fn drag(app: &mut Hani, from: Vec2, to: Vec2) {
    pointer(
        app,
        PointerEvent::Pressed { button: PointerButton::Left, position: at(from), size: SIZE },
    );
    for step in 1..=12 {
        pointer(
            app,
            PointerEvent::Moved { position: at(from.lerp(to, step as f32 / 12.0)), size: SIZE },
        );
    }
    pointer(app, PointerEvent::Released { button: PointerButton::Left });
}

const MIDDLE: Vec2 = Vec2::new(400.0, 300.0);

fn census(app: &Hani) -> Census {
    app.doc.active_volume().surface_census_of_every_brick()
}

/// What the preview draws now has no ghost and no hole.
fn drawn_right(what: &str, census: Census) {
    eprintln!("{what}: {census:?}");
    assert_eq!(
        (census.square_ghosts, census.square_holes),
        (0, 0),
        "{what}: the preview's squares have ghosts or holes: {census:?}"
    );
}

/// The ball the application opens with is a distance: nothing either way.
#[test]
fn the_ball_it_opens_with_has_no_ghosts_and_no_holes() {
    let app = test_support::app();
    let census = census(&app);
    drawn_right("the ball", census);
    assert_eq!((census.ghosts, census.holes, census.stranded), (0, 0, 0), "{census:?}");
}

/// Balls set down close together with the insert brush in Sculpt, each
/// joined with the soft join it has by default (three voxels), as the
/// maintainer's model was made.
#[test]
fn shapes_set_down_close_together_and_joined_softly() {
    let mut app = test_support::app();
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    // Small balls dragged out side by side on the ball's face, a few
    // pixels apart, so that the gaps between them run from touching to a
    // few voxels.
    for (k, gap) in [0.0_f32, 14.0, 26.0, 36.0, 44.0].into_iter().enumerate() {
        let from = MIDDLE + Vec2::new(-90.0 + gap * 3.0, (k as f32 - 2.0) * 9.0);
        drag(&mut app, from, from + Vec2::new(16.0, 0.0));
    }
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.doc.node_count(), 1, "the shapes were not joined into the body");
    drawn_right("balls set down and joined softly", census(&app));
}

/// Three pairs of strokes of each sculpting brush across the ball at full
/// strength, then Smooth over them.
#[test]
fn strokes_of_each_sculpting_brush() {
    for kind in BrushKind::ALL {
        if matches!(kind, BrushKind::Paint) {
            continue;
        }
        let mut app = test_support::app();
        update(&mut app, Message::BrushKindChanged(kind));
        update(&mut app, Message::BrushStrengthChanged(1.0));
        // Strokes beside each other, close enough that a pinch draws their
        // sides together.
        for _ in 0..3 {
            drag(&mut app, MIDDLE + Vec2::new(-80.0, -6.0), MIDDLE + Vec2::new(80.0, -6.0));
            drag(&mut app, MIDDLE + Vec2::new(-80.0, 6.0), MIDDLE + Vec2::new(80.0, 6.0));
        }
        drawn_right(kind.label(), census(&app));
        update(&mut app, Message::BrushKindChanged(BrushKind::Smooth));
        drag(&mut app, MIDDLE + Vec2::new(-80.0, 0.0), MIDDLE + Vec2::new(80.0, 0.0));
        drawn_right(&format!("{}, then smoothed", kind.label()), census(&app));
    }
}

/// Each deformer, applied to the ball with shapes set down on it.
#[test]
fn a_deform_of_each_kind() {
    for kind in hani_core::deform::DeformKind::ALL {
        let mut app = test_support::app();
        update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
        drag(&mut app, MIDDLE, MIDDLE + Vec2::new(40.0, 0.0));
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        update(&mut app, Message::Deform(DeformMessage::Kind(kind)));
        update(&mut app, Message::Deform(DeformMessage::Applied));
        drawn_right(&format!("{kind:?}"), census(&app));
    }
}
