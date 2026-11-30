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
//! shapes nearer than its width whether they touch or not. It is hard now
//! unless asked (`app/adding.rs`, `DEFAULT_BLEND`).

use glam::{IVec3, Vec2, Vec3};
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

/// What one pair measures, between the two balls and more than a voxel off
/// the model's ball: voxels not the hard join, and voxels outside both
/// turned solid (a bridge).
#[derive(Debug, Default, PartialEq)]
struct Between {
    off: usize,
    bridged: usize,
}

/// A ball of `radius` mm set down by the insert brush in Sculpt, and a
/// second of the same size beside it, its surface `gap` voxels off the
/// first's; the first is joined into the body when the second is set down,
/// the second when a press is made where nothing is. What the folder
/// showed and what the bake left, between the two.
fn two_balls(blend: Option<f32>, radius: f32, gap: f32) -> (Between, Between) {
    let mut app = with_balls(blend);
    let voxel = app.doc.voxel_size();
    let body = app.doc.active();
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
    let model = super::MODEL_RADIUS_MM;
    let (c1, c2, r) = (first.0, second.0, first.1.max(second.1));
    let lo = ((c1.min(c2) - Vec3::splat(r + 1.0)) / voxel).floor().as_ivec3();
    let hi = ((c1.max(c2) + Vec3::splat(r + 1.0)) / voxel).ceil().as_ivec3();
    let measure = |field: &dyn Fn(IVec3) -> f32| {
        let mut between = Between::default();
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let v = IVec3::new(x, y, z);
                    let p = v.as_vec3() * voxel;
                    let d1 = (p.distance(c1) - first.1) / voxel;
                    let d2 = (p.distance(c2) - second.1) / voxel;
                    let db = (p.length() - model) / voxel;
                    let reach = 1.5 + gap;
                    if !(d1 > 0.0 && d2 > 0.0 && d1 < reach && d2 < reach && db > 1.0) {
                        continue;
                    }
                    let hard = base.sample_voxel(v).min(shape.sample_voxel(v));
                    let now = field(v);
                    between.off += usize::from(now.to_bits() != hard.to_bits());
                    between.bridged += usize::from(hard >= 0.0 && now < 0.0);
                }
            }
        }
        between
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
/// does not touch is not changed by it, nor is the other: for balls of 1
/// to 4 mm at the default lift, a voxel to 8 voxels apart, between the two
/// the folder shows and the bake leaves the hard join, to the bit.
#[test]
fn at_the_defaults_a_shape_beside_another_is_not_changed_by_it() {
    for radius in [1.0, 2.0, 4.0] {
        for gap in [1.0, 2.0, 4.0, 8.0] {
            let (shown, baked) = two_balls(None, radius, gap);
            assert_eq!(shown, Between::default(), "{radius} mm, {gap} voxels apart, shown");
            assert_eq!(baked, Between::default(), "{radius} mm, {gap} voxels apart, baked");
        }
    }
}

/// With a soft join of 3 voxels asked for, the smooth minimum draws two
/// balls a voxel apart together, as its tooltip says: the case the
/// maintainer reported, now only when asked. Printed for the pull request.
#[test]
fn a_soft_join_asked_for_draws_near_shapes_together() {
    for radius in [1.0, 4.0] {
        let (shown, baked) = two_balls(Some(3.0), radius, 1.0);
        eprintln!(
            "{radius} mm, a voxel apart, soft 3: {} voxels off the hard join and {} bridged \
             shown, {} and {} baked",
            shown.off, shown.bridged, baked.off, baked.bridged
        );
        assert!(shown.bridged > 0 && baked.bridged == shown.bridged, "{shown:?} {baked:?}");
    }
}
