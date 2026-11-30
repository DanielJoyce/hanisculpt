// SPDX-License-Identifier: AGPL-3.0-only

//! A shape set down beside another with the insert brush, through the
//! pointer, at the brush's defaults: what the join does to two shapes that
//! do not touch.
//!
//! Found by the maintainer (issue 240): "When using the insert brush to
//! insert something next to something else ( the regular brush that
//! modifies an existing object ), the inserted mesh will become distorted
//! by any already inserted meshes near them, like the other meshes have a
//! force field. Doesn't even have to touch."
//!
//! The join was soft, 3 voxels, unless asked otherwise, and a soft join is
//! the smooth minimum of the two values at each voxel, which draws together
//! shapes nearer than its width whether they touch or not. It is one voxel
//! now unless asked (`app/adding.rs`, `DEFAULT_BLEND`), which draws
//! together only shapes under half a voxel apart.

use glam::{IVec3, Vec2, Vec3};
use hani_core::combine::BoolOp;
use hani_core::solid::{Form, Placed};

use super::Hani;
use super::adding::Insert;
use crate::message::{AddMessage, Message, PointerButton, PointerEvent};

const SIZE: iced::Vector = iced::Vector { x: 800.0, y: 600.0 };

/// The brush's default lift: a shape's middle half its size off the
/// surface.
const LIFT: f32 = 0.5;

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
    // As if a frame followed: a move waits for one. See `pointer_in`.
    app.handle_moves();
}

fn press(app: &mut Hani, at: Vec2) {
    let position = iced::Vector::new(at.x, at.y);
    update(
        app,
        Message::Pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position,
            size: SIZE,
        }),
    );
}

fn move_to(app: &mut Hani, at: Vec2) {
    let position = iced::Vector::new(at.x, at.y);
    update(app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
}

/// A drag that leaves the shape placed: the release alone.
fn drag_placing(app: &mut Hani, from: Vec2, to: Vec2) {
    press(app, from);
    for step in 1..=12 {
        move_to(app, from.lerp(to, step as f32 / 12.0));
    }
    update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
}

/// An application with a ball in hand at the default lift, joined as
/// `blend` asks, or as the brush's default when it is `None`.
fn with_balls(blend: Option<f32>) -> Hani {
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    update(&mut app, Message::Add(AddMessage::LiftChanged(LIFT)));
    if let Some(blend) = blend {
        update(&mut app, Message::Add(AddMessage::BlendChanged(blend)));
    }
    // The viewport's size comes with the pointer.
    move_to(&mut app, Vec2::new(5.0, 5.0));
    app
}

/// Where a drag from `from` to `to` on the fresh ball sets a ball down: its
/// middle and its radius, in millimetres. What `Hani::add_to` works out.
fn seat(app: &Hani, from: Vec2, to: Vec2) -> (Vec3, f32) {
    let point = app.surface_under(from).expect("the ball is under the press");
    let normal = app.doc.active_volume().gradient_world(point);
    let (origin, ray) = app.ray_through(to);
    let drag = origin + ray * ((point - origin).dot(normal) / ray.dot(normal)) - point;
    let size = drag.length();
    let placed =
        Placed::on(Form::Ball, point, normal, drag, size, LIFT).expect("a ball can be set down");
    (placed.centre, placed.half)
}

/// The pixel to drag to from `from`, along x, for `measure` of the seat to
/// come to `want`, where it shrinks as the drag grows: found by halving.
fn release_for(app: &Hani, from: Vec2, want: f32, measure: &dyn Fn((Vec3, f32)) -> f32) -> Vec2 {
    let at = |x: f32| measure(seat(app, from, Vec2::new(x, from.y)));
    let (mut near, mut far) = (from.x + 1.0, from.x + 300.0);
    for _ in 0..60 {
        let middle = (near + far) * 0.5;
        if at(middle) > want { near = middle } else { far = middle }
    }
    let found = at(near);
    assert!((found - want).abs() < 0.05 && found >= want, "{found} for {want}");
    Vec2::new(near, from.y)
}

/// Nearer nought than this, in voxels, a value that goes from outside to
/// inside is the surface grazing a voxel and no bridge.
///
/// A join of one voxel takes a little off a value beside the one surface
/// wherever the other is within a voxel of it: 0.000025 of a voxel where
/// the other is 0.99 off (arithmetic: a quarter of the square of a
/// hundredth). A voxel that happens to hold less than that goes inside.
/// None did on Linux or Windows; one did on macOS on 2026-11-30, in the
/// run for pull request 246 (1 mm balls a voxel apart: "1 bridged", and
/// the edges beside it counted as moved by a whole voxel), where the same
/// balls are set down a rounding apart. A twentieth of a voxel is far over
/// the one and far under a bridge, which is solid where the two set down
/// alone are a quarter of a voxel and more outside.
const GRAZE: f32 = 0.05;

/// What one pair measures against each ball as if it had been set down
/// alone, by where the surface crosses the edges between voxels.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Crossings {
    /// Edges the surface crosses, set down alone.
    edges: usize,
    /// The most a crossing moved, in voxels. Where an edge is crossed in
    /// one and not the other, as far as the value at its end moved.
    moved: f32,
    /// Voxels outside, set down alone, and solid now: a bridge.
    bridged: usize,
}

/// A ball of `radius` mm set down by the insert brush in Sculpt, and a
/// second of the same size beside it, its surface `gap` voxels off the
/// first's; the first is joined into the body when the second is set down,
/// the second when a press is made where nothing is. What the folder
/// showed and what the bake left, against the two set down alone: the
/// body as the first left it, and the second joined to the body as it was
/// before either, as softly, the union of the two. Wherever the first
/// plays no part in the second's join, that is the fold, to the bit; so
/// what differs is the one ball's doing to the other.
fn two_balls(blend: Option<f32>, radius: f32, gap: f32) -> (Crossings, Crossings) {
    let mut app = with_balls(blend);
    let soft = blend.unwrap_or(super::adding::DEFAULT_BLEND);
    let voxel = app.doc.voxel_size();
    let body = app.doc.active();
    let before = app.doc.volume(body).expect("the body").shape_only();
    let from_a = Vec2::new(360.0, 300.0);
    let to_a = release_for(&app, from_a, -radius, &|(_, half)| -half);
    let first = seat(&app, from_a, to_a);
    // About two radii and the gap on, at this view: a drag of 48 pixels
    // made a ball of 4.1 mm here.
    let from_b = from_a + Vec2::new(12.0 * (2.0 * radius + gap * voxel), 0.0);
    let to_b = release_for(&app, from_b, gap, &|(centre, half)| {
        (centre.distance(first.0) - first.1 - half) / voxel
    });
    let second = seat(&app, from_b, to_b);
    drag_placing(&mut app, from_a, to_a);
    drag_placing(&mut app, from_b, to_b);
    let folder = app.inserts.placed.expect("the second is placed");
    let rows = app.doc.children_of(folder);
    assert_eq!(rows[0], body);
    let base = app.doc.volume(body).expect("the body").shape_only();
    let shape = app.doc.volume(rows[1]).expect("the shape").shape_only();
    let shown = app.doc.boolean_result(folder).expect("a result").shape_only();
    let (c1, c2, r) = (first.0, second.0, first.1.max(second.1));
    let lo = ((c1.min(c2) - Vec3::splat(r + 1.0)) / voxel).floor().as_ivec3();
    let hi = ((c1.max(c2) + Vec3::splat(r + 1.0)) / voxel).ceil().as_ivec3();
    let alone = |v: IVec3| {
        let second_alone =
            BoolOp::Add.apply_soft(before.sample_voxel(v), shape.sample_voxel(v), soft);
        base.sample_voxel(v).min(second_alone)
    };
    let measure = |field: &dyn Fn(IVec3) -> f32| {
        let mut crossings = Crossings::default();
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let v = IVec3::new(x, y, z);
                    let (was, now) = (alone(v), field(v));
                    crossings.bridged += usize::from(was >= GRAZE && now < 0.0);
                    for step in [IVec3::X, IVec3::Y, IVec3::Z] {
                        let (was2, now2) = (alone(v + step), field(v + step));
                        let crossed = ((was < 0.0) != (was2 < 0.0), (now < 0.0) != (now2 < 0.0));
                        let moved = match crossed {
                            (false, false) => continue,
                            (true, true) => (now / (now - now2) - was / (was - was2)).abs(),
                            // Crossed in one and not the other: the surface
                            // went past an end of the edge. It moved as far
                            // as that end's value did, which is a distance
                            // in voxels; a whole voxel only where a value
                            // changed by one.
                            _ => (now - was).abs().max((now2 - was2).abs()).min(1.0),
                        };
                        crossings.edges += usize::from(crossed.0);
                        crossings.moved = crossings.moved.max(moved);
                    }
                }
            }
        }
        crossings
    };
    let as_shown = measure(&|v| shown.sample_voxel(v));
    // Joined: the next press bakes it. Press where nothing is.
    press(&mut app, Vec2::new(5.0, 5.0));
    update(&mut app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    assert!(!app.doc.combines(folder), "the folder was not baked");
    let baked = app.doc.volume(body).expect("the body").shape_only();
    (as_shown, measure(&|v| baked.sample_voxel(v)))
}

/// At the insert brush's defaults, a ball set down beside another that it
/// does not touch is not changed by it, nor is the other, nor the body:
/// for balls of 1 to 4 mm at the default lift, a voxel to 8 voxels apart,
/// shown and baked, the surface crosses the edges between voxels where it
/// would with each set down alone, to within what the mesher's reading of
/// the voxels a voxel off it allows, and nothing between the two is made
/// solid. Half a voxel apart and nearer, the two are drawn together.
/// Printed beside it: what the old default of 3 voxels did to the pairs.
#[test]
fn at_the_defaults_a_shape_beside_another_is_not_changed_by_it() {
    for radius in [1.0, 2.0, 4.0] {
        for gap in [1.0, 2.0, 4.0, 8.0] {
            let (shown, baked) = two_balls(None, radius, gap);
            let (old_shown, old_baked) = two_balls(Some(3.0), radius, gap);
            eprintln!(
                "{radius} mm, {gap} voxels apart: at the default, over {} edges a crossing moved up \
                 to {:.3} shown and {:.3} baked, {} and {} bridged; at the old default of 3, up to \
                 {:.3} and {:.3}, {} and {} bridged",
                shown.edges,
                shown.moved,
                baked.moved,
                shown.bridged,
                baked.bridged,
                old_shown.moved,
                old_baked.moved,
                old_shown.bridged,
                old_baked.bridged
            );
            assert!(shown.edges > 0, "{radius} mm, {gap} voxels apart: nothing measured");
            // Where a field is nought, a voxel or more from the other ball,
            // the two values differ by a voxel or more and a join of one
            // voxel is hard: the surface itself is not moved. The mesher
            // puts it on an edge from the values at the edge's two ends, up
            // to a voxel off it, and an end within a voxel of both balls is
            // softened. On an edge pointing straight at the other ball the
            // crossing moves by up to a sixth of a voxel a voxel apart, and
            // by up to 0.021 two apart (arithmetic); from three, an end a
            // voxel off the one surface is two off the other and nothing
            // moves.
            let most = if gap >= 3.0 {
                0.0
            } else if gap >= 2.0 {
                0.021
            } else {
                1.0 / 6.0
            };
            assert!(
                shown.moved <= most && shown.bridged == 0,
                "{radius} mm, {gap} voxels apart, shown: {shown:?}"
            );
            // And the bake has the crossings the folder showed.
            assert_eq!(baked, shown, "{radius} mm, {gap} voxels apart, baked");
            if gap == 1.0 {
                assert!(old_shown.bridged > 0, "the old default bridged {radius} mm a voxel apart");
            }
        }
        // Nearer than half a voxel, midway between the two both values are
        // under a quarter of a voxel and the join takes a quarter off: a
        // bridge, where a voxel falls in it. Half a voxel apart the middle
        // is nought, touching (arithmetic); whether a voxel is solid there
        // is where the lattice falls, so that is printed, not held.
        for gap in [0.25, 0.4, 0.5] {
            let (shown, baked) = two_balls(None, radius, gap);
            eprintln!(
                "{radius} mm, {gap} voxels apart: {} voxels bridged shown, {} baked",
                shown.bridged, baked.bridged
            );
            if gap < 0.5 {
                assert!(shown.bridged > 0, "{radius} mm, {gap} voxels apart: not drawn together");
            }
            assert_eq!(baked, shown, "{radius} mm, {gap} voxels apart, baked");
        }
    }
}
