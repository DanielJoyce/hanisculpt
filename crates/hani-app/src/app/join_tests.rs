// SPDX-License-Identifier: AGPL-3.0-only

//! A shape set down beside another with the insert brush, through the
//! pointer: what the soft join does to two shapes that do not touch.
//!
//! Found by the maintainer (issue 240): "When using the insert brush to
//! insert something next to something else ( the regular brush that
//! modifies an existing object ), the inserted mesh will become distorted
//! by any already inserted meshes near them, like the other meshes have a
//! force field. Doesn't even have to touch."

use glam::{IVec3, Vec2, Vec3};
use hani_core::solid::{Form, Placed};

use super::Hani;
use super::adding::Insert;
use crate::message::{AddMessage, Message, PointerButton, PointerEvent};
use hani_core::combine::BoolOp;

const SIZE: iced::Vector = iced::Vector { x: 800.0, y: 600.0 };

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

/// An application with a ball in hand, resting on the surface, with the
/// default soft join.
fn with_balls() -> Hani {
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    update(&mut app, Message::Add(AddMessage::LiftChanged(1.0)));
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
        Placed::on(Form::Ball, point, normal, drag, size, 1.0).expect("a ball can be set down");
    (placed.centre, placed.half)
}

/// The pixel to drag to from `from`, along x, for a ball whose surface is
/// `gap` voxels from the ball `(centre, half)`: found by halving.
fn release_for_gap(app: &Hani, first: (Vec3, f32), from: Vec2, gap: f32) -> Vec2 {
    let voxel = app.doc.voxel_size();
    let gap_at = |x: f32| {
        let (centre, half) = seat(app, from, Vec2::new(x, from.y));
        (centre.distance(first.0) - first.1 - half) / voxel
    };
    // Further along x, the ball is bigger and the gap smaller.
    let (mut near, mut far) = (from.x + 2.0, from.x + 300.0);
    for _ in 0..60 {
        let middle = (near + far) * 0.5;
        if gap_at(middle) > gap { near = middle } else { far = middle }
    }
    let at = Vec2::new(near, from.y);
    let found = gap_at(near);
    assert!((found - gap).abs() < 0.05 && found >= gap, "a gap of {found} for {gap}");
    at
}

/// How far the surface of `shown` is from the surface of `alone`, along
/// the normal of `alone`, at the most, over the surface of `alone` where
/// `keep` says so; in voxels. And how many points of that surface have no
/// surface of `shown` within four voxels: bridged over, or gone.
fn surface_moves(
    shown: &dyn Fn(Vec3) -> f32,
    alone: &dyn Fn(Vec3) -> f32,
    keep: &dyn Fn(Vec3) -> bool,
    box_of: (IVec3, IVec3),
    voxel: f32,
) -> (f32, usize, usize, f32) {
    let (mut most, mut lost, mut looked, mut turned) = (0.0_f32, 0, 0, 0.0_f32);
    let (lo, hi) = box_of;
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let at = IVec3::new(x, y, z).as_vec3() * voxel;
                let value = alone(at);
                if value.abs() > 0.5 || !keep(at) {
                    continue;
                }
                let h = voxel * 0.5;
                let gradient = |field: &dyn Fn(Vec3) -> f32, at: Vec3| {
                    Vec3::new(
                        field(at + Vec3::X * h) - field(at - Vec3::X * h),
                        field(at + Vec3::Y * h) - field(at - Vec3::Y * h),
                        field(at + Vec3::Z * h) - field(at - Vec3::Z * h),
                    )
                    .normalize_or_zero()
                };
                let normal = gradient(alone, at);
                if normal == Vec3::ZERO {
                    continue;
                }
                looked += 1;
                let on = at - normal * value * voxel;
                // The crossing of each along the normal nearest `on`.
                let crossing = |field: &dyn Fn(Vec3) -> f32| {
                    let mut nearest: Option<f32> = None;
                    let steps = 80;
                    let mut before = field(on - normal * 4.0 * voxel);
                    for step in 1..=steps {
                        let t = -4.0 + 8.0 * step as f32 / steps as f32;
                        let now = field(on + normal * t * voxel);
                        if (before < 0.0) != (now < 0.0) {
                            let back = t - 8.0 / steps as f32;
                            let crossing = back + (t - back) * before / (before - now);
                            if nearest.is_none_or(|was| crossing.abs() < was.abs()) {
                                nearest = Some(crossing);
                            }
                        }
                        before = now;
                    }
                    nearest
                };
                match (crossing(shown), crossing(alone)) {
                    (Some(there), Some(here)) => {
                        most = most.max((there - here).abs());
                        // How far the shading there turned: the normal the
                        // mesher reads, against the normal alone.
                        let turned_to = gradient(shown, on + normal * there * voxel);
                        let alone_there = gradient(alone, on + normal * here * voxel);
                        if turned_to != Vec3::ZERO && alone_there != Vec3::ZERO {
                            turned = turned.max(turned_to.angle_between(alone_there).to_degrees());
                        }
                    }
                    _ => lost += 1,
                }
            }
        }
    }
    (most, lost, looked, turned)
}

/// A field given voxel by voxel, read between its voxels as a body's is.
fn between(value: &dyn Fn(IVec3) -> f32, at: Vec3, voxel: f32) -> f32 {
    let grid = at / voxel;
    let base = grid.floor();
    let frac = grid - base;
    let b = base.as_ivec3();
    let c = |dx: i32, dy: i32, dz: i32| value(b + IVec3::new(dx, dy, dz));
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x00 = lerp(c(0, 0, 0), c(1, 0, 0), frac.x);
    let x10 = lerp(c(0, 1, 0), c(1, 1, 0), frac.x);
    let x01 = lerp(c(0, 0, 1), c(1, 0, 1), frac.x);
    let x11 = lerp(c(0, 1, 1), c(1, 1, 1), frac.x);
    lerp(lerp(x00, x10, frac.y), lerp(x01, x11, frac.y), frac.z)
}

/// What the reproduction measures of one field for one gap: how far each
/// ball's surface moved from where the hard join has it, the most, in
/// voxels; how far its normal turned, in degrees; how many points of the
/// two surfaces were bridged over; and how many voxels away from the
/// model's own ball are not bit for bit the hard join.
#[derive(Debug, Default)]
struct Moved {
    first: f32,
    second: f32,
    turned: f32,
    lost: usize,
    off: usize,
}

/// Two balls set down on the model's ball by the insert brush in Sculpt,
/// resting on it, the second `gap` voxels from the first; measured away
/// from the model's ball, where only the two balls are. What the soft join
/// as it was before issue 240 made of the same two fields (the smooth
/// minimum at every voxel, which is [`BoolOp::apply_soft`] with a weight of
/// one throughout), what the folder shows, and what the bake leaves.
fn two_balls(gap: f32) -> [Moved; 3] {
    let mut app = with_balls();
    let voxel = app.doc.voxel_size();
    let body = app.doc.active();
    let (from_a, to_a) = (Vec2::new(330.0, 300.0), Vec2::new(378.0, 300.0));
    let from_b = Vec2::new(440.0, 300.0);
    let first = seat(&app, from_a, to_a);
    let to_b = release_for_gap(&app, first, from_b, gap);
    let second = seat(&app, from_b, to_b);
    drag_placing(&mut app, from_a, to_a);
    drag_placing(&mut app, from_b, to_b);
    let folder = app.inserts.placed.expect("the second is placed");
    let rows = app.doc.children_of(folder);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0], body);
    let soft = app.doc.bool_state(rows[1]).blend_voxels();
    assert_eq!(soft, super::adding::DEFAULT_BLEND, "not the brush's default join");
    let base = app.doc.volume(body).expect("the body").shape_only();
    let shape = app.doc.volume(rows[1]).expect("the shape").shape_only();
    let shown = app.doc.boolean_result(folder).expect("a result").shape_only();

    // Where only the two balls are: further from the model's ball than any
    // join with it reaches.
    let radius = super::MODEL_RADIUS_MM;
    let clear = |at: Vec3| at.length() - radius > 12.0 * voxel;
    let low = first.0.min(second.0) - Vec3::splat(first.1.max(second.1) + 4.0 * voxel);
    let high = first.0.max(second.0) + Vec3::splat(first.1.max(second.1) + 4.0 * voxel);
    let box_of = ((low / voxel).floor().as_ivec3(), (high / voxel).ceil().as_ivec3());
    let hard_voxel = |at: IVec3| base.sample_voxel(at).min(shape.sample_voxel(at));
    let pointwise_voxel = |at: IVec3| {
        BoolOp::Add.apply_soft(base.sample_voxel(at), shape.sample_voxel(at), soft, 1.0)
    };
    let hard = |at: Vec3| between(&hard_voxel, at, voxel);
    // Each ball's surface is where its own field is the nearer.
    let on_first = |at: Vec3| clear(at) && base.sample_world(at) <= shape.sample_world(at);
    let on_second = |at: Vec3| clear(at) && base.sample_world(at) > shape.sample_world(at);
    let measure = |field: &dyn Fn(IVec3) -> f32| {
        let read = |at: Vec3| between(field, at, voxel);
        let (first, lost_a, looked_a, turned_a) =
            surface_moves(&read, &hard, &on_first, box_of, voxel);
        let (second, lost_b, looked_b, turned_b) =
            surface_moves(&read, &hard, &on_second, box_of, voxel);
        assert!(looked_a > 500 && looked_b > 500, "{looked_a} and {looked_b} looked at");
        let (lo, hi) = box_of;
        let mut off = 0;
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let at = IVec3::new(x, y, z);
                    if clear(at.as_vec3() * voxel) {
                        off += usize::from(field(at).to_bits() != hard_voxel(at).to_bits());
                    }
                }
            }
        }
        Moved { first, second, turned: turned_a.max(turned_b), lost: lost_a + lost_b, off }
    };
    let as_it_was = measure(&pointwise_voxel);
    let as_shown = measure(&|at| shown.sample_voxel(at));

    // Joined: the next press bakes it. Press where nothing is.
    press(&mut app, Vec2::new(5.0, 5.0));
    update(&mut app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    assert!(!app.doc.combines(folder), "the folder was not baked");
    let baked = app.doc.volume(body).expect("the body").shape_only();
    let as_baked = measure(&|at| baked.sample_voxel(at));
    [as_it_was, as_shown, as_baked]
}

/// A ball set down beside another, not touching, is not changed by it, nor
/// is the other: at gaps of 1, 2, 4 and 8 voxels, with the brush's default
/// soft join of 3 voxels, away from the model's ball the folder shows, and
/// the bake leaves, the hard join bit for bit. The soft join as it was
/// bridged the two at a voxel apart.
#[test]
fn a_shape_set_down_beside_another_is_not_changed_by_it() {
    let all: Vec<(f32, [Moved; 3])> =
        [1.0, 2.0, 4.0, 8.0].into_iter().map(|gap| (gap, two_balls(gap))).collect();
    for (gap, measured) in &all {
        for (name, moved) in ["as it was", "shown", "baked"].iter().zip(measured) {
            eprintln!(
                "gap {gap}, {name}: first moved {:.3}, second {:.3}, normal turned {:.1} deg, \
                 {} bridged, {} voxels off the hard join",
                moved.first, moved.second, moved.turned, moved.lost, moved.off
            );
        }
    }
    for (gap, [as_it_was, shown, baked]) in &all {
        assert_eq!((shown.off, shown.lost), (0, 0), "a gap of {gap} voxels, shown: {shown:?}");
        assert_eq!((baked.off, baked.lost), (0, 0), "a gap of {gap} voxels, baked: {baked:?}");
        // The fixture is the one the maintainer's report is about: the join
        // as it was bridged the two at a voxel apart.
        if *gap <= 1.0 {
            assert!(as_it_was.off > 0 && as_it_was.lost > 0, "{as_it_was:?}");
        }
    }
}
