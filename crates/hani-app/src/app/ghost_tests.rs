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
    assert_eq!((census.ghosts, census.holes), (0, 0), "{census:?}");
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

/// A drag as [`drag`] makes it, noting every point of the surface the
/// pointer is over on the way.
fn drag_noting(app: &mut Hani, from: Vec2, to: Vec2, over: &mut Vec<glam::Vec3>) {
    pointer(
        app,
        PointerEvent::Pressed { button: PointerButton::Left, position: at(from), size: SIZE },
    );
    over.extend(app.hover);
    for step in 1..=12 {
        let position = at(from.lerp(to, step as f32 / 12.0));
        pointer(app, PointerEvent::Moved { position, size: SIZE });
        over.extend(app.hover);
    }
    pointer(app, PointerEvent::Released { button: PointerButton::Left });
}

/// The census of the box round where the pointer was, and as far again as
/// the brush reaches and two millimetres more.
fn census_where(app: &Hani, over: &[glam::Vec3], radius: f32) -> Census {
    let volume = app.doc.active_volume();
    let lo = over.iter().copied().fold(glam::Vec3::splat(f32::MAX), glam::Vec3::min);
    let hi = over.iter().copied().fold(glam::Vec3::splat(f32::MIN), glam::Vec3::max);
    let reach = glam::Vec3::splat(radius * 2.0 + 2.0);
    let (lo, hi) = volume.voxel_bounds(lo - reach, hi + reach);
    volume.surface_census(lo, hi)
}

/// Eight strokes of each sculpting brush across the ball at full strength,
/// at radii from half a millimetre to five, then Smooth over them: the
/// preview's squares have no ghost and no hole. The old half layer's ghosts
/// and holes are printed, as measured.
#[test]
fn strokes_of_each_sculpting_brush() {
    for kind in BrushKind::ALL {
        if matches!(kind, BrushKind::Paint) {
            continue;
        }
        for radius in [0.5_f32, 1.0, 2.0, 5.0] {
            let mut app = test_support::app();
            update(&mut app, Message::BrushKindChanged(kind));
            update(&mut app, Message::BrushStrengthChanged(1.0));
            update(&mut app, Message::BrushRadiusChanged(radius));
            let mut over = Vec::new();
            // Strokes beside each other, close enough that a pinch draws
            // their sides together.
            for k in 0..8 {
                let y = (k as f32 - 3.5) * 3.0;
                let (from, to) = (MIDDLE + Vec2::new(-60.0, y), MIDDLE + Vec2::new(60.0, y));
                drag_noting(&mut app, from, to, &mut over);
            }
            assert!(!over.is_empty(), "the strokes missed the ball");
            let what = format!("{} at {radius} mm", kind.label());
            drawn_right(&what, census_where(&app, &over, radius));
            update(&mut app, Message::BrushKindChanged(BrushKind::Smooth));
            let (from, to) = (MIDDLE + Vec2::new(-60.0, 0.0), MIDDLE + Vec2::new(60.0, 0.0));
            drag_noting(&mut app, from, to, &mut over);
            drawn_right(&format!("{what}, then smoothed"), census_where(&app, &over, radius));
        }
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

/// How the catch preview's squares, as the application asks for them, lie
/// against the mesh the mesher builds: how many there are, the furthest
/// square from the mesh, in voxels, and the furthest vertex of the mesh
/// under the ring from the nearest square. The sponge covers everything it
/// reaches, so every vertex under the ring is one it would lay paint on.
fn preview_against_mesh(
    volume: Option<hani_core::Volume>,
    hover: glam::Vec3,
    radius: f32,
) -> (usize, f32, f32) {
    let mut app = test_support::app();
    update(&mut app, Message::BrushKindChanged(BrushKind::Paint));
    update(&mut app, Message::PaintTouchChosen(crate::message::PaintTouch::Sponge));
    app.touch.sponge = hani_core::paint::touch::Sponge::PLAIN;
    if let Some(volume) = volume {
        update(&mut app, Message::Resample(volume.voxel_size()));
        app.doc.replace_active_volume(volume);
    }
    app.brush.radius = radius;
    app.hover = Some(hover);
    let caught = app.catch_points();
    let volume = app.doc.active_volume();
    let voxel = volume.voxel_size();
    let truth = crate::mesh_truth::MeshTruth::of(volume);
    let off = caught.iter().map(|point| truth.distance(point.at)).fold(0.0, f32::max);
    let uncovered = truth
        .vertices()
        .iter()
        .filter(|vertex| vertex.distance(hover) < radius - voxel)
        .map(|vertex| {
            let nearest =
                caught.iter().map(|point| point.at.distance(*vertex)).fold(f32::MAX, f32::min);
            nearest / voxel
        })
        .fold(0.0, f32::max);
    (caught.len(), off, uncovered)
}

/// Issue 240, measured against the mesh and through the application: over
/// a soft add's gap, a soft cut's skin, a soft keep's rim, balls whose
/// fields are steeper or shallower than a distance, a box whose faces lie
/// on the lattice's planes and one whose do not, and the ball the
/// application opens with, every square the preview shows is on the mesh,
/// and every vertex of the mesh under the ring has a square near it.
#[test]
fn the_preview_s_squares_are_on_the_mesh_and_cover_it() {
    use crate::mesh_truth::fixtures::*;
    use glam::Vec3;
    let cases: Vec<(&str, Option<hani_core::Volume>, Vec3, f32)> = vec![
        ("soft add", Some(soft_rods()), Vec3::new(-3.1, 2.6, 0.0), 3.0),
        ("soft cut", Some(soft_cut()), Vec3::new(0.0, 6.0, 0.0), 3.0),
        ("soft keep", Some(soft_keep()), Vec3::new(0.5, 0.0, 0.0), 2.0),
        ("an eighth", Some(scaled_ball(0.125)), Vec3::new(0.0, 5.0, 0.0), 3.0),
        ("two and a half", Some(scaled_ball(2.5)), Vec3::new(0.0, 5.0, 0.0), 3.0),
        ("four", Some(scaled_ball(4.0)), Vec3::new(0.0, 5.0, 0.0), 3.0),
        ("eight", Some(scaled_ball(8.0)), Vec3::new(0.0, 5.0, 0.0), 3.0),
        ("box on the planes", Some(box_at(8.0)), Vec3::new(8.0, 8.0, 0.0), 2.0),
        ("box off the planes", Some(box_at(8.13)), Vec3::new(8.13, 8.13, 0.0), 2.0),
        ("the ball", None, Vec3::new(0.0, 30.0, 0.0), 3.0),
    ];
    for (what, volume, hover, radius) in cases {
        let (count, off, uncovered) = preview_against_mesh(volume, hover, radius);
        eprintln!(
            "{what}: {count} squares, at most {off:.2} voxels off the mesh, \
             a vertex at most {uncovered:.2} voxels from a square"
        );
        assert!(count > 20, "{what}: {count} squares");
        assert!(off <= 0.75, "{what}: a square {off} voxels off the mesh");
        assert!(uncovered <= 1.0, "{what}: a vertex {uncovered} voxels from any square");
    }
}
