// SPDX-License-Identifier: AGPL-3.0-only

//! Issue 240: what the catch preview draws, through the application, held
//! to the mesh the mesher builds; and which operations leave the stored
//! field reading "surface" where the mesher draws none (ghosts), or none
//! where it draws one (holes), counted on the ball the application opens
//! with by driving it with its own messages and pointer events (the deforms:
//! on a smaller one).
//!
//! The preview is the mesher's own triangles under the ring: each test
//! holds what it shows to the mesh, triangle for triangle and to the bit,
//! and holds the mesh under the ring to what it shows. Each case first
//! shows the fault it is for on the preview as it was drawn before (a
//! square a voxel across at each voxel of the half layer, a step of its
//! value down the unit gradient: [`old_squares`]): squares off the mesh,
//! and triangles of the mesh no square covers. The counts of the old half
//! layer are [`hani_core::testing::Census`]. Run with `--nocapture` to read
//! them; the pull request quotes them.

use std::collections::HashSet;

use glam::{Vec2, Vec3};
use hani_core::solid::Form;
use hani_core::testing::Census;
use hani_core::{BrickCoord, BrickMesh, Volume};

use super::adding::Insert;
use super::test_support::SIZE;
use super::*;
use crate::message::{PointerButton, PointerEvent};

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

/// A drag from one pixel to another, in a dozen moves, released, noting
/// every point of the surface the pointer is over on the way.
fn drag_noting(app: &mut Hani, from: Vec2, to: Vec2, over: &mut Vec<Vec3>) {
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

fn drag(app: &mut Hani, from: Vec2, to: Vec2) {
    drag_noting(app, from, to, &mut Vec::new());
}

const MIDDLE: Vec2 = Vec2::new(400.0, 300.0);

/// A triangle as its three corners' bits, in order of the bits.
type Key = [[u32; 3]; 3];

fn key(corners: [Vec3; 3]) -> Key {
    let mut key = corners.map(|corner| corner.to_array().map(f32::to_bits));
    key.sort_unstable();
    key
}

/// The triangles of the mesh the mesher builds for every brick within
/// `reach` of `centre`, as the viewport is sent them.
fn mesh_near(volume: &Volume, centre: Vec3, reach: f32) -> Vec<[Vec3; 3]> {
    let (lo, hi) = volume.voxel_bounds(centre - Vec3::splat(reach), centre + Vec3::splat(reach));
    let (lo, hi) = (BrickCoord::containing(lo).0, BrickCoord::containing(hi).0);
    let mut coords = Vec::new();
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                coords.push(BrickCoord::new(x, y, z));
            }
        }
    }
    let mut meshes = vec![BrickMesh::default(); coords.len()];
    volume.mesh_bricks(&coords, &mut meshes);
    let mut out = Vec::new();
    for mesh in &meshes {
        let at = |index: u32| Vec3::from_array(mesh.vertices[index as usize].position);
        for corner in mesh.indices.as_chunks::<3>().0 {
            out.push([at(corner[0]), at(corner[1]), at(corner[2])]);
        }
    }
    out
}

/// Ask the application for the sponge's preview at `hover`, the plain
/// sponge, which lays something wherever it reaches, at `radius`.
fn sponge_preview(app: &mut Hani, hover: Vec3, radius: f32) -> hani_core::paint::catch::CatchMesh {
    update(app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
    update(app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Sponge)));
    app.catch.sponge = hani_core::paint::catch::Sponge::PLAIN;
    app.brush.radius = radius;
    app.hover = Some(hover);
    app.catch_points()
}

/// How the preview lies against the mesh: the triangles it shows that are
/// not triangles of the mesh, to the bit, and the triangles of the mesh
/// wholly within the ring and two voxels in from it that it does not show,
/// but for those turned away from the brush, which takes no paint there
/// (issue 648, `brush/facing.rs` of the core). And how many it shows.
fn preview_against_mesh(app: &mut Hani, hover: Vec3, radius: f32) -> (usize, usize, usize) {
    let caught = sponge_preview(app, hover, radius);
    let volume = app.doc.active_volume();
    let voxel = volume.voxel_size();
    let drawn = mesh_near(volume, hover, radius + voxel * 4.0);
    let drawn_keys: HashSet<Key> = drawn.iter().map(|corners| key(*corners)).collect();
    let shown: HashSet<Key> = caught
        .triangles
        .iter()
        .map(|triangle| key(triangle.map(|index| caught.points[index as usize])))
        .collect();
    let off = shown.iter().filter(|triangle| !drawn_keys.contains(*triangle)).count();
    let inside = radius - voxel * 2.0;
    let ways = hani_core::testing::side_under(volume, hover, radius);
    let missing = drawn
        .iter()
        .filter(|corners| corners.iter().all(|corner| corner.distance(hover) < inside))
        .filter(|corners| !shown.contains(&key(**corners)))
        .filter(|[a, b, c]| {
            let facing = (*b - *a).cross(*c - *a).normalize_or_zero();
            ways.iter().any(|way| facing.dot(*way) > -0.1)
        })
        .count();
    (shown.len(), off, missing)
}

/// The preview as it was drawn before issue 240, for a sponge: a square a
/// voxel across at each voxel of the half layer whose step of its value
/// down the unit gradient is within the ring, turned by
/// `any_orthonormal_pair` of the normal there. Its middle and its turn.
fn old_squares(volume: &Volume, centre: Vec3, radius: f32) -> Vec<(Vec3, Vec3, Vec3, Vec3)> {
    let voxel = volume.voxel_size();
    let (lo, hi) = volume.voxel_bounds(centre - Vec3::splat(radius), centre + Vec3::splat(radius));
    let mut out = Vec::new();
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let cell = glam::IVec3::new(x, y, z);
                let value = volume.sample_voxel(cell);
                if !(-0.5..0.5).contains(&value) {
                    continue;
                }
                let normal = hani_core::surface::gradient(|v| volume.sample_voxel(v), cell)
                    .normalize_or_zero();
                if normal == Vec3::ZERO {
                    continue;
                }
                let middle = (cell.as_vec3() - normal * value) * voxel;
                if middle.distance(centre) > radius {
                    continue;
                }
                let (across, along) = normal.any_orthonormal_pair();
                out.push((middle, normal, across, along));
            }
        }
    }
    out
}

/// The old drawing's faults under the ring: the furthest of its squares'
/// middles from the mesh, in voxels; and of the triangles of the mesh
/// wholly within the ring and two voxels in, seven points of each (its
/// middle, the middles of its edges and the points a third of the way from
/// its middle to its corners), how many no square covers (none has the
/// point within half a voxel of its middle either way across it and a
/// voxel either way off it), and how many points there are.
fn old_faults(volume: &Volume, centre: Vec3, radius: f32) -> (f32, usize, usize) {
    let voxel = volume.voxel_size();
    let squares = old_squares(volume, centre, radius);
    let truth = crate::mesh_truth::MeshTruth::of(volume);
    let floating = squares.iter().map(|square| truth.distance(square.0)).fold(0.0, f32::max);
    let inside = radius - voxel * 2.0;
    let under: Vec<Vec3> = truth
        .triangles()
        .iter()
        .filter(|corners| corners.iter().all(|corner| corner.distance(centre) < inside))
        .flat_map(|[a, b, c]| {
            let middle = (*a + *b + *c) / 3.0;
            [
                middle,
                (*a + *b) * 0.5,
                (*b + *c) * 0.5,
                (*c + *a) * 0.5,
                middle.lerp(*a, 1.0 / 3.0),
                middle.lerp(*b, 1.0 / 3.0),
                middle.lerp(*c, 1.0 / 3.0),
            ]
        })
        .collect();
    let covered = |middle: Vec3| {
        squares.iter().any(|(at, normal, across, along)| {
            let d = (middle - *at) / voxel;
            d.dot(*across).abs() <= 0.5 && d.dot(*along).abs() <= 0.5 && d.dot(*normal).abs() <= 1.0
        })
    };
    let gaps = under.iter().filter(|middle| !covered(**middle)).count();
    (floating, gaps, under.len())
}

/// Where the pick finds the body straight down `-y` through `x`, `z`.
fn on_the_body(volume: &Volume, x: f32, z: f32) -> Vec3 {
    hani_core::raycast(volume, Vec3::new(x, 40.0, z), -Vec3::Y, 80.0)
        .map(|hit| hit.position)
        .expect("nothing under the pointer")
}

/// A fixture in the application, at its own voxel.
fn app_with(volume: Option<Volume>) -> Hani {
    let mut app = test_support::app();
    if let Some(volume) = volume {
        crate::app::test_support::resampled_to(&mut app, volume.voxel_size());
        crate::app::test_support::with_field(&mut app, volume);
    }
    app
}

/// Issue 240, through the application and against the mesh: over a soft
/// add's gap (the maintainer's own case), a soft cut's skin, a soft keep's
/// rim, balls whose fields are steeper or shallower than a distance, a box
/// whose faces lie on the lattice's planes and one whose do not, and the
/// ball the application opens with. Each first shows its fault on the old
/// drawing: squares in the air over the soft joins and the shallow ball,
/// triangles of the mesh no square covers everywhere else (the steep
/// balls' holes, and on a true distance the gaps between the zigzag rows
/// the lead saw on a screen). Then the preview: every triangle it shows is
/// one of the mesh's, to the bit, and every one of the mesh under the ring
/// that is not turned away from the brush is shown.
#[test]
fn the_preview_is_the_mesh_under_the_ring() {
    use crate::mesh_truth::fixtures::*;
    // What, the body, where over it from above, the brush, and the old
    // drawing's fault: squares in the air, or the mesh uncovered.
    #[derive(PartialEq)]
    enum Fault {
        Floating,
        Gaps,
    }
    // Where over each, from above along x at the given z: the first
    // place, and four more half a millimetre apart.
    type Case = (&'static str, Option<Volume>, (f32, f32), f32, Fault);
    let cases: Vec<Case> = vec![
        // On a rod's inner side, the ring over the gap.
        ("soft add", Some(soft_rods()), (1.0, 0.0), 3.0, Fault::Floating),
        // The soft cut opens the top of the skin: over the rim of the hole.
        ("soft cut", Some(soft_cut()), (2.5, 0.3), 3.0, Fault::Floating),
        ("soft keep", Some(soft_keep()), (0.0, 0.3), 3.0, Fault::Gaps),
        ("an eighth", Some(scaled_ball(0.125)), (0.6, 0.4), 3.0, Fault::Floating),
        ("two and a half", Some(scaled_ball(2.5)), (0.6, 0.4), 3.0, Fault::Gaps),
        ("four", Some(scaled_ball(4.0)), (0.6, 0.4), 3.0, Fault::Gaps),
        ("eight", Some(scaled_ball(8.0)), (0.6, 0.4), 3.0, Fault::Gaps),
        // Square to the faces the old squares tiled them; at the edge on
        // the lattice's planes they stood out from the corner the mesher
        // cuts, and off the planes they left gaps round it.
        ("box on the planes", Some(box_at(8.0)), (5.0, 6.0), 3.0, Fault::Floating),
        ("box off the planes", Some(box_at(8.13)), (5.0, 6.0), 3.0, Fault::Gaps),
        ("the ball", None, (7.0, 6.0), 3.0, Fault::Gaps),
    ];
    for (what, volume, (x, z), radius, fault) in cases {
        let mut app = app_with(volume);
        let mut shown_fault = false;
        for step in 0..5 {
            let volume = app.doc.active_volume();
            let Some(hover) = hani_core::raycast(
                volume,
                Vec3::new(x + step as f32 * 0.5, 40.0, z),
                -Vec3::Y,
                80.0,
            )
            .map(|hit| hit.position) else {
                continue;
            };
            assert!(volume.sample_world(hover).abs() < 0.5, "{what}: {hover} is not on the body");
            let (floating, gaps, under) = old_faults(volume, hover, radius);
            let (shown, off, missing) = preview_against_mesh(&mut app, hover, radius);
            eprintln!(
                "{what} at {hover}: the old squares up to {floating:.2} voxels off the mesh, \
                 {gaps} of {under} points of the mesh under the ring uncovered; now {shown} \
                 triangles shown, {off} not the mesh's, {missing} of the mesh's missing"
            );
            shown_fault |= match fault {
                // The old squares lay on a distance within a few hundredths
                // of a voxel of the mesh.
                Fault::Floating => floating > 0.5,
                Fault::Gaps => gaps > 0,
            };
            assert!(under > 200, "{what}: {under} points under the ring");
            assert_eq!((off, missing), (0, 0), "{what} at {hover}: of {shown} shown");
        }
        assert!(shown_fault, "{what}: the old drawing showed no fault");
    }
}

/// The census of the box round where the pointer was, and as far again as
/// the brush reaches and two millimetres more.
fn census_where(app: &Hani, over: &[Vec3], radius: f32) -> Census {
    let volume = app.doc.active_volume();
    let lo = over.iter().copied().fold(Vec3::splat(f32::MAX), Vec3::min);
    let hi = over.iter().copied().fold(Vec3::splat(f32::MIN), Vec3::max);
    let reach = Vec3::splat(radius * 2.0 + 2.0);
    let (lo, hi) = volume.voxel_bounds(lo - reach, hi + reach);
    volume.surface_census(lo, hi)
}

/// The preview at points along the strokes is the mesh, whatever the
/// strokes left: at the middle of the middle stroke and at each end of it.
fn the_preview_holds_along(app: &mut Hani, what: &str, over: &[Vec3], radius: f32) {
    let middle = over.len() / 2;
    for hover in [over[middle], over[middle.saturating_sub(4)], over[(middle + 4) % over.len()]] {
        let (shown, off, missing) = preview_against_mesh(app, hover, radius.max(1.0));
        assert!(shown > 0, "{what}: nothing shown at {hover}");
        assert_eq!((off, missing), (0, 0), "{what}: at {hover}, of {shown} shown");
    }
}

/// Eight strokes of each sculpting brush across the ball at full strength,
/// at radii from half a millimetre to five, then Smooth over them: the
/// preview is the mesh under the ring. The old half layer's ghosts and
/// holes are printed, as measured, and the brushes that leave steep fields
/// are seen to hole it.
#[test]
fn strokes_of_each_sculpting_brush() {
    let mut steep_holes = 0;
    for kind in BrushKind::ALL {
        if matches!(kind, BrushKind::Paint) {
            continue;
        }
        for radius in [0.5_f32, 1.0, 2.0, 5.0] {
            let mut app = test_support::app();
            update(&mut app, Message::Brush(BrushMessage::Kind(kind)));
            // Held to the most the kind may have.
            update(&mut app, Message::Brush(BrushMessage::Strength(1.0)));
            update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
            let mut over = Vec::new();
            // Strokes beside each other, close enough that a pinch draws
            // their sides together.
            for k in 0..8 {
                let y = (k as f32 - 3.5) * 3.0;
                let (from, to) = (MIDDLE + Vec2::new(-60.0, y), MIDDLE + Vec2::new(60.0, y));
                drag_noting(&mut app, from, to, &mut over);
            }
            assert!(over.len() > 8, "the strokes missed the ball");
            let what = format!("{} at {radius} mm", kind.label());
            let census = census_where(&app, &over, radius);
            eprintln!("{what}: the old half layer {census:?}");
            if matches!(kind, BrushKind::Draw | BrushKind::Clay | BrushKind::Inflate)
                && radius <= 2.0
            {
                steep_holes += census.holes;
            }
            let strokes = over.clone();
            the_preview_holds_along(&mut app, &what, &strokes, radius);
            update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Smooth)));
            update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
            let (from, to) = (MIDDLE + Vec2::new(-60.0, 0.0), MIDDLE + Vec2::new(60.0, 0.0));
            let mut smoothed = Vec::new();
            drag_noting(&mut app, from, to, &mut smoothed);
            let census = census_where(&app, &smoothed, radius);
            eprintln!("{what}, then smoothed: the old half layer {census:?}");
            the_preview_holds_along(&mut app, &format!("{what}, then smoothed"), &smoothed, radius);
        }
    }
    assert!(steep_holes > 100, "the steep strokes holed the old half layer {steep_holes} times");
}

/// Balls set down close together with the insert brush in Sculpt, each
/// joined with the soft join it has by default (three voxels), as the
/// maintainer's model was made: the old half layer has ghosts, and the
/// preview over the gaps is the mesh.
#[test]
fn shapes_set_down_close_together_and_joined_softly() {
    let mut app = test_support::app();
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    // Small balls dragged out side by side on the ball's face, a few
    // pixels apart, so that the gaps between them run from touching to a
    // few voxels.
    let mut over = Vec::new();
    for (k, gap) in [0.0_f32, 14.0, 26.0, 36.0, 44.0].into_iter().enumerate() {
        let from = MIDDLE + Vec2::new(-90.0 + gap * 3.0, (k as f32 - 2.0) * 9.0);
        drag_noting(&mut app, from, from + Vec2::new(16.0, 0.0), &mut over);
    }
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.doc.node_count(), 1, "the shapes were not joined into the body");
    let census = app.doc.active_volume().surface_census_of_every_brick();
    eprintln!("balls set down and joined softly: the old half layer {census:?}");
    assert!(census.ghosts > 0, "the soft joins made no ghost of the old half layer");
    for hover in over.iter().step_by(6) {
        let hover = on_the_body(app.doc.active_volume(), hover.x, hover.z);
        let (shown, off, missing) = preview_against_mesh(&mut app, hover, 2.0);
        assert_eq!((off, missing), (0, 0), "at {hover}, of {shown} shown");
    }
}

/// Each deformer, applied to the ball with shapes set down on it: the
/// preview on the shape and round it is the mesh. On a 10 mm ball, since a
/// deform works the whole body out anew (issue 195); the old half layer's
/// few holes (1 to 3 of 190,000 to 270,000 crossings on the 30 mm ball) are
/// not met on it.
#[test]
fn a_deform_of_each_kind() {
    for kind in hani_core::deform::DeformKind::ALL {
        let mut app = test_support::with_ball(10.0);
        update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
        drag(&mut app, MIDDLE, MIDDLE + Vec2::new(40.0, 0.0));
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        update(&mut app, Message::Deform(DeformMessage::Kind(kind)));
        update(&mut app, Message::Deform(DeformMessage::Applied));
        let census = app.doc.active_volume().surface_census_of_every_brick();
        eprintln!("{kind:?}: the old half layer {census:?}");
        for (x, z) in [(0.5, 0.5), (4.0, 0.5), (-4.0, 0.5), (0.5, 4.0), (0.5, -4.0)] {
            let hover = on_the_body(app.doc.active_volume(), x, z);
            let (shown, off, missing) = preview_against_mesh(&mut app, hover, 3.0);
            assert!(shown > 0, "{kind:?}: nothing shown at {hover}");
            assert_eq!((off, missing), (0, 0), "{kind:?}: at {hover}, of {shown} shown");
        }
    }
}
