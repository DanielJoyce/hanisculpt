// SPDX-License-Identifier: AGPL-3.0-only

//! The sweep against brute force, its brick fill against its own value, and
//! its cut, mask, mirror and undo through the volume and the document.

use std::collections::HashSet;
use std::f32::consts::TAU;

use glam::{DVec2, DVec3, Quat};
use proptest::prelude::*;
use proptest::test_runner::TestCaseResult;

use super::*;
use crate::body::Document;
use crate::brush::{MirrorAxis, Symmetry, SymmetryFrame};
use crate::generate::feathered;
use crate::outline::EDGES_READ;
use crate::testing::{Marks, assert_same_field, float_in, meshes};
use crate::undo::{History, UndoOutcome};

/// A frame turned by three angles, with its origin where asked.
fn turned(angles: (f32, f32, f32), origin: Vec3) -> Frame {
    let turn = Quat::from_euler(glam::EulerRot::ZYX, angles.0, angles.1, angles.2);
    Frame::new(origin, [turn * Vec3::X, turn * Vec3::Y, turn * Vec3::Z]).expect("a turn is a frame")
}

fn square(origin: Vec3) -> Frame {
    Frame::new(origin, [Vec3::X, Vec3::Y, Vec3::Z]).unwrap()
}

/// A C: a square twenty-four across with a slot eight high cut into it from
/// the right, two thirds of the way in.
fn c_shape() -> Vec<Vec2> {
    [
        (-12.0, -12.0),
        (12.0, -12.0),
        (12.0, -4.0),
        (-4.0, -4.0),
        (-4.0, 4.0),
        (12.0, 4.0),
        (12.0, 12.0),
        (-12.0, 12.0),
    ]
    .map(|(x, y)| Vec2::new(x, y))
    .to_vec()
}

/// A closed wavy outline of `count` points round the origin.
fn wavy(count: usize, radius: f32) -> Vec<Vec2> {
    (0..count)
        .map(|index| {
            let turn = index as f32 / count as f32 * TAU;
            let r = radius * (1.0 + 0.3 * (7.0 * turn).sin() + 0.1 * (31.0 * turn).cos());
            Vec2::new(turn.cos(), turn.sin()) * r
        })
        .collect()
}

// ---------------------------------------------------------------- brute force

/// Where `at` is in the sweep's frame, in double precision.
fn local64(sweep: &Sweep, at: Vec3) -> DVec3 {
    let from = at.as_dvec3() - sweep.frame.origin.as_dvec3();
    let axes = sweep.frame.axes.map(|axis| axis.as_dvec3());
    DVec3::new(from.dot(axes[0]), from.dot(axes[1]), from.dot(axes[2]))
}

fn segment64(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let along = b - a;
    let length = along.length_squared();
    let t = if length == 0.0 { 0.0 } else { ((p - a).dot(along) / length).clamp(0.0, 1.0) };
    (p - (a + along * t)).length()
}

/// The distance from `p` to the cone the rays through `(a, 1)` and `(b, 1)`
/// bound: the least of the points of the wedge's own span, of its two rays
/// and of the eye, each kept only where it lies on the wedge.
fn wedge64(p: DVec3, a: DVec2, b: DVec2) -> f64 {
    let (a, b) = (a.extend(1.0), b.extend(1.0));
    let (aa, ab, bb) = (a.dot(a), a.dot(b), b.dot(b));
    let (pa, pb) = (p.dot(a), p.dot(b));
    let mut best = p.length();
    if pa > 0.0 {
        best = best.min((p - a * (pa / aa)).length());
    }
    if pb > 0.0 {
        best = best.min((p - b * (pb / bb)).length());
    }
    let det = aa * bb - ab * ab;
    if det > 1e-14 * aa * bb {
        let alpha = (pa * bb - pb * ab) / det;
        let beta = (pb * aa - pa * ab) / det;
        if alpha >= 0.0 && beta >= 0.0 {
            best = best.min((p - a * alpha - b * beta).length());
        }
    }
    best
}

/// The even-odd rule by a ray going UP, where the code's goes right, so the
/// two agree only by being right.
fn inside_upward(outline: &[Vec2], q: DVec2) -> bool {
    let mut odd = false;
    for index in 0..outline.len() {
        let a = outline[index].as_dvec2();
        let b = outline[(index + 1) % outline.len()].as_dvec2();
        if (a.x > q.x) != (b.x > q.x) {
            let y = a.y + (q.x - a.x) / (b.x - a.x) * (b.y - a.y);
            if q.y < y {
                odd = !odd;
            }
        }
    }
    odd
}

/// The distance to the surface, which side by the even-odd rule, and the
/// depth.
fn brute(sweep: &Sweep, at: Vec3) -> (f64, bool, f64) {
    let p = local64(sweep, at);
    let points = sweep.outline();
    let edges = (0..points.len())
        .map(|index| (points[index].as_dvec2(), points[(index + 1) % points.len()].as_dvec2()));
    match sweep.projection {
        Projection::Swept => {
            let q = p.truncate();
            let distance = edges.map(|(a, b)| segment64(q, a, b)).fold(f64::INFINITY, f64::min);
            (distance, inside_upward(points, q), p.z)
        }
        Projection::FromEye => {
            let distance = edges.map(|(a, b)| wedge64(p, a, b)).fold(f64::INFINITY, f64::min);
            let inside = p.z > 0.0 && inside_upward(points, p.truncate() / p.z);
            (distance, inside, p.z)
        }
    }
}

fn brute_value(sweep: &Sweep, distance: f64, inside: bool, depth: f64) -> f64 {
    let region = if inside { distance } else { -distance };
    let mut value = match sweep.side {
        Side::Inside => region,
        Side::Outside => -region,
    };
    if sweep.projection == Projection::FromEye && sweep.side == Side::Outside {
        value = value.min(depth);
    }
    if let Some(cap) = sweep.cap {
        value = value.min(cap as f64 - depth);
    }
    value
}

/// Whether the sweep's value at `at` is the brute force's, within `tolerance`.
/// On the outline itself the two rays may call the side differently, and
/// either is the same value to within the distance.
fn agrees(sweep: &Sweep, at: Vec3, tolerance: f64) -> Result<(), String> {
    let got = sweep.value(at) as f64;
    let (distance, inside, depth) = brute(sweep, at);
    let want = brute_value(sweep, distance, inside, depth);
    if (got - want).abs() <= tolerance {
        return Ok(());
    }
    if distance <= tolerance
        && (got - brute_value(sweep, distance, !inside, depth)).abs() <= tolerance
    {
        return Ok(());
    }
    Err(format!(
        "at {at}: the sweep says {got}, brute force {want} (distance {distance}, inside {inside})"
    ))
}

// ---------------------------------------------------------------- strategies

/// Outlines on a coarse grid, which repeat points and line three up often,
/// or anywhere, which crosses itself often.
fn outlines(scale: f32) -> impl Strategy<Value = Vec<Vec2>> {
    let grid = prop::collection::vec((-6i32..=6, -6i32..=6), 3..14).prop_map(move |points| {
        points.into_iter().map(|(x, y)| Vec2::new(x as f32, y as f32) * scale).collect()
    });
    let free = prop::collection::vec((-6.0f32..6.0, -6.0f32..6.0), 3..14)
        .prop_map(move |points| points.into_iter().map(|(x, y)| Vec2::new(x, y) * scale).collect());
    prop_oneof![grid, free]
}

fn angles() -> impl Strategy<Value = (f32, f32, f32)> {
    (-3.2f32..3.2, -3.2f32..3.2, -3.2f32..3.2)
}

fn sides() -> impl Strategy<Value = Side> {
    prop::bool::ANY.prop_map(|inside| if inside { Side::Inside } else { Side::Outside })
}

fn projections() -> impl Strategy<Value = Projection> {
    prop::bool::ANY.prop_map(|swept| if swept { Projection::Swept } else { Projection::FromEye })
}

fn points(around: f32, count: usize) -> impl Strategy<Value = Vec<Vec3>> {
    prop::collection::vec(
        (-around..around, -around..around, -around..around)
            .prop_map(|(x, y, z)| Vec3::new(x, y, z)),
        count,
    )
}

/// The outline's scale for a projection: millimetres swept, and the size of
/// a picture one unit from the eye.
fn scale_of(projection: Projection) -> f32 {
    match projection {
        Projection::Swept => 1.5,
        Projection::FromEye => 0.06,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Swept, the value is the distance in the frame's plane to the outline,
    /// positive on the taken side, with the cap by the minimum.
    #[test]
    fn the_swept_value_is_the_distance_to_the_outline(
        outline in outlines(1.5),
        angles in angles(),
        origin in (-5.0f32..5.0, -5.0f32..5.0, -5.0f32..5.0),
        side in sides(),
        cap in prop::option::of(-10.0f32..10.0),
        at in points(20.0, 24),
    ) {
        let origin = Vec3::new(origin.0, origin.1, origin.2);
        let sweep = Sweep::new(&outline, turned(angles, origin), Projection::Swept, side, cap);
        prop_assume!(sweep.is_some());
        let sweep = sweep.unwrap();
        for at in at {
            let at = origin + at;
            if let Err(why) = agrees(&sweep, at, 1e-3) {
                prop_assert!(false, "{}", why);
            }
        }
    }

    /// From the eye, the value is the distance to the fan, positive inside
    /// the cone in front of the eye, against a wedge distance worked by least
    /// squares with its two weights kept from going negative.
    #[test]
    fn the_value_from_the_eye_is_the_distance_to_the_fan(
        outline in outlines(0.06),
        angles in angles(),
        origin in (-5.0f32..5.0, -5.0f32..5.0, -5.0f32..5.0),
        side in sides(),
        cap in prop::option::of(0.0f32..40.0),
        at in points(20.0, 24),
        depth in prop::collection::vec(-5.0f32..40.0, 24),
    ) {
        let origin = Vec3::new(origin.0, origin.1, origin.2);
        let frame = turned(angles, origin);
        let sweep = Sweep::new(&outline, frame, Projection::FromEye, side, cap);
        prop_assume!(sweep.is_some());
        let sweep = sweep.unwrap();
        // Half the points round the cone's axis, where the fan is.
        for (index, (offset, depth)) in at.into_iter().zip(depth).enumerate() {
            let at = if index % 2 == 0 {
                origin + offset
            } else {
                origin + frame.axes[2] * depth + (offset.x * frame.axes[0] + offset.y * frame.axes[1]) * depth.abs() * 0.02
            };
            if let Err(why) = agrees(&sweep, at, 1e-3) {
                prop_assert!(false, "{}", why);
            }
        }
    }

    /// The value moves no further than the point does, near the eye and
    /// behind it, wherever the nearest facet changes and wherever the side
    /// does. What the module documentation proves, tried.
    #[test]
    fn the_value_from_the_eye_moves_no_further_than_the_point(
        outline in outlines(0.06),
        angles in angles(),
        side in sides(),
        cap in prop::option::of(0.0f32..3.0),
        at in points(3.0, 32),
        step in points(0.25, 32),
    ) {
        let frame = turned(angles, Vec3::ZERO);
        let sweep = Sweep::new(&outline, frame, Projection::FromEye, side, cap);
        prop_assume!(sweep.is_some());
        let sweep = sweep.unwrap();
        for (at, step) in at.into_iter().zip(step) {
            let (here, there) = (sweep.value(at), sweep.value(at + step));
            let moved = step.length();
            prop_assert!(
                (here - there).abs() <= moved * (1.0 + 1e-4) + 1e-5,
                "from {} by {}: the value went from {} to {}", at, step, here, there
            );
        }
    }

    /// [`Sweep::takes`] is the value above nothing, swept and from the eye,
    /// either side, capped or not: the one rule of what goes, asked without
    /// the distance.
    #[test]
    fn what_a_sweep_takes_is_where_its_value_is_above_nothing(
        projection in projections(),
        outline in outlines(1.0),
        angles in angles(),
        origin in (-5.0f32..5.0, -5.0f32..5.0, -5.0f32..5.0),
        side in sides(),
        cap in prop::option::of(-10.0f32..30.0),
        at in points(20.0, 48),
    ) {
        let scale = scale_of(projection);
        let outline: Vec<Vec2> = outline.into_iter().map(|point| point * scale).collect();
        let origin = Vec3::new(origin.0, origin.1, origin.2);
        let sweep = Sweep::new(&outline, turned(angles, origin), projection, side, cap);
        prop_assume!(sweep.is_some());
        let sweep = sweep.unwrap();
        for at in at {
            let at = origin + at;
            let value = sweep.value(at);
            if value != 0.0 {
                prop_assert_eq!(sweep.takes(at), value > 0.0, "at {}: the value is {}", at, value);
            }
        }
    }

    /// The brick fill is [`Sweep::value_within`], to the bit, at every voxel:
    /// the edges it leaves out of each box, the tree it asks where they are
    /// many, the side asked once for a box and the saturated boxes change no
    /// voxel.
    #[test]
    fn the_brick_fill_is_the_value_to_the_bit(
        projection in projections(),
        outline in prop::collection::vec((-6.0f32..6.0, -6.0f32..6.0), 3..24),
        on_grid in prop::bool::ANY,
        angles in angles(),
        origin in (-20.0f32..20.0, -20.0f32..20.0, -20.0f32..20.0),
        side in sides(),
        cap in prop::option::of(-10.0f32..30.0),
        brick in (-2i32..=1, -2i32..=1, -2i32..=1),
        reach in 0.25f32..5.0,
    ) {
        let scale = scale_of(projection);
        let outline: Vec<Vec2> = outline
            .into_iter()
            .map(|(x, y)| if on_grid { Vec2::new(x.round(), y.round()) } else { Vec2::new(x, y) } * scale)
            .collect();
        let origin = Vec3::new(origin.0, origin.1, origin.2);
        let sweep = Sweep::new(&outline, turned(angles, origin), projection, side, cap);
        prop_assume!(sweep.is_some());
        let sweep = sweep.unwrap();
        let coord = IVec3::new(brick.0, brick.1, brick.2) * BRICK_DIM as i32;
        if let Err(why) = fill_is_value(&sweep, coord, 0.5, reach) {
            prop_assert!(false, "{}", why);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// What a box is classed by bounds the value at every voxel in it, swept
    /// by its reach across the frame and along it, from the eye by its half
    /// diagonal, turned every way and capped or not.
    #[test]
    fn the_range_over_a_box_holds_every_voxel(
        projection in projections(),
        outline in prop::collection::vec((-6.0f32..6.0, -6.0f32..6.0), 3..10),
        angles in angles(),
        origin in (-8.0f32..8.0, -8.0f32..8.0, -8.0f32..8.0),
        side in sides(),
        cap in prop::option::of(-6.0f32..12.0),
        corner in (-12i32..12, -12i32..12, -12i32..12),
    ) {
        let scale = scale_of(projection);
        let outline: Vec<Vec2> = outline.into_iter().map(|(x, y)| Vec2::new(x, y) * scale).collect();
        let origin = Vec3::new(origin.0, origin.1, origin.2);
        let sweep = Sweep::new(&outline, turned(angles, origin), projection, side, cap);
        prop_assume!(sweep.is_some());
        let sweep = sweep.unwrap();
        // A box of nine voxels a side, a voxel of half a millimetre.
        let (voxel, cells) = (0.5f32, 9);
        let corner = IVec3::new(corner.0, corner.1, corner.2);
        let half = Vec3::splat(0.5 * (cells - 1) as f32 * voxel);
        let centre = corner.as_vec3() * voxel + half;
        let (least, most) = sweep.range_over_box(centre, half);
        for z in 0..cells {
            for y in 0..cells {
                for x in 0..cells {
                    let at = (corner + IVec3::new(x, y, z)).as_vec3() * voxel;
                    let value = sweep.value(at);
                    prop_assert!(
                        least - 1e-4 <= value && value <= most + 1e-4,
                        "{} at {} is outside {}..{}", value, at, least, most
                    );
                }
            }
        }
    }
}

/// Every voxel of one brick's fill against [`Sweep::value_within`].
fn fill_is_value(sweep: &Sweep, origin: IVec3, voxel_size: f32, reach: f32) -> Result<(), String> {
    let mut values = Box::new([f32::NAN; VOXELS]);
    sweep.fill_brick(origin, voxel_size, reach, &mut values, &mut Workspace::default());
    for z in 0..BRICK_DIM {
        for y in 0..BRICK_DIM {
            for x in 0..BRICK_DIM {
                let cell = origin + IVec3::new(x as i32, y as i32, z as i32);
                let want = sweep.value_within(cell.as_vec3() * voxel_size, reach);
                let got = values[brick_index(x, y, z)];
                if got.to_bits() != want.to_bits() {
                    return Err(format!(
                        "brick at {origin}, voxel {cell}: the fill wrote {got}, the value is {want}"
                    ));
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- the value

#[test]
fn what_cuts_nothing_sensible_is_refused() {
    let frame = square(Vec3::ZERO);
    let triangle = [Vec2::ZERO, Vec2::X, Vec2::Y];
    let make = |outline: &[Vec2]| Sweep::new(outline, frame, Projection::Swept, Side::Inside, None);
    assert!(make(&triangle).is_some(), "the control");
    assert!(make(&[Vec2::ZERO, Vec2::X]).is_none(), "two points");
    assert!(make(&[Vec2::ZERO, Vec2::X, Vec2::X, Vec2::ZERO]).is_none(), "two points, repeated");
    assert!(
        make(&[Vec2::ZERO, Vec2::X, Vec2::new(3.0, 0.0), Vec2::new(-2.0, 0.0)]).is_none(),
        "on one line"
    );
    assert!(make(&[Vec2::ZERO, Vec2::X, Vec2::new(f32::NAN, 1.0)]).is_none(), "not a number");
    assert!(
        Sweep::new(&triangle, frame, Projection::Swept, Side::Inside, Some(f32::INFINITY))
            .is_none(),
        "a cap at infinity"
    );
    assert!(Frame::new(Vec3::ZERO, [Vec3::X, Vec3::X * 2.0, Vec3::Z]).is_none(), "two axes alike");
    assert!(
        Frame::new(Vec3::ZERO, [Vec3::X, Vec3::Y, Vec3::X + Vec3::Y]).is_none(),
        "three in a plane"
    );
    // Repeats, the closing point and three in a line are kept as the outline
    // they mean.
    let kept =
        make(&[Vec2::ZERO, Vec2::ZERO, Vec2::X, Vec2::new(2.0, 0.0), Vec2::Y, Vec2::ZERO]).unwrap();
    assert_eq!(kept.outline(), &[Vec2::ZERO, Vec2::X, Vec2::new(2.0, 0.0), Vec2::Y]);
}

/// Walked along lines through the eye and across the facets of a star, in
/// steps of a micrometre, the value never jumps.
#[test]
fn the_value_from_the_eye_does_not_jump() {
    let star: Vec<Vec2> = (0..10)
        .map(|index| {
            let turn = index as f32 / 10.0 * TAU;
            Vec2::new(turn.cos(), turn.sin()) * if index % 2 == 0 { 0.3 } else { 0.1 }
        })
        .collect();
    for side in [Side::Inside, Side::Outside] {
        let sweep = Sweep::new(
            &star,
            turned((0.3, -0.2, 0.9), Vec3::new(1.0, 2.0, 3.0)),
            Projection::FromEye,
            side,
            None,
        )
        .unwrap();
        let frame = sweep.frame();
        let into = |p: Vec3| {
            frame.origin + frame.axes[0] * p.x + frame.axes[1] * p.y + frame.axes[2] * p.z
        };
        for (from, to) in [
            (Vec3::new(-1.0, -0.2, -2.0), Vec3::new(1.0, 0.2, 2.0)),
            (Vec3::new(-0.5, 0.0, 1.0), Vec3::new(0.5, 0.0, 1.0)),
            (Vec3::new(0.0, -0.4, 0.5), Vec3::new(0.05, 0.4, 0.5)),
            (Vec3::new(0.2, 0.2, -1.0), Vec3::new(0.2, 0.2, 1.0)),
        ] {
            let steps = 20_000;
            let mut last = sweep.value(into(from));
            for step in 1..=steps {
                let at = into(from.lerp(to, step as f32 / steps as f32));
                let value = sweep.value(at);
                let moved = (to - from).length() / steps as f32;
                assert!(
                    (value - last).abs() <= moved * 1.01 + 1e-5,
                    "{side:?}: jumped from {last} to {value} at {at}"
                );
                last = value;
            }
        }
    }
}

/// Nothing behind the eye is taken, from inside or outside the cone.
#[test]
fn nothing_behind_the_eye_is_taken() {
    let outline = c_shape().iter().map(|point| *point * 0.02).collect::<Vec<_>>();
    for side in [Side::Inside, Side::Outside] {
        let frame = turned((0.4, 0.1, -0.7), Vec3::new(-3.0, 1.0, 2.0));
        let sweep = Sweep::new(&outline, frame, Projection::FromEye, side, None).unwrap();
        for index in 0..2000 {
            let t = index as f32;
            let behind = frame.origin
                + frame.axes[0] * (t * 0.37).sin() * 20.0
                + frame.axes[1] * (t * 0.11).cos() * 20.0
                - frame.axes[2] * (0.01 + (t * 0.23).sin().abs() * 20.0);
            assert!(sweep.value(behind) < 0.0, "{side:?}: {behind} behind the eye would be taken");
        }
        assert!(sweep.value(frame.origin) <= 0.0, "{side:?}: the eye itself would be taken");
    }
}

/// A thousand points, with repeats and points in a line among them, fill to
/// the bit swept and from the eye, the eye's own brick and a neighbour
/// included.
#[test]
fn a_thousand_points_fill_to_the_bit() {
    let mut outline = Vec::new();
    for (index, point) in wavy(1000, 12.0).into_iter().enumerate() {
        outline.push(point);
        if index % 50 == 0 {
            outline.push(point);
        }
        if index % 37 == 0 {
            outline.push(point * 1.0001);
        }
    }
    let swept = Sweep::new(
        &outline,
        turned((0.2, 0.5, -0.3), Vec3::new(1.0, -2.0, 0.5)),
        Projection::Swept,
        Side::Inside,
        Some(9.0),
    )
    .unwrap();
    for brick in [IVec3::new(-1, -1, -1), IVec3::ZERO] {
        fill_is_value(&swept, brick * BRICK_DIM as i32, 0.5, 2.0).unwrap();
    }
    let small: Vec<Vec2> = outline.iter().map(|point| *point * 0.03).collect();
    let eye = Vec3::new(3.0, 2.0, 1.0);
    let from_eye =
        Sweep::new(&small, turned((0.1, -0.4, 0.2), eye), Projection::FromEye, Side::Outside, None)
            .unwrap();
    for brick in [IVec3::ZERO, IVec3::new(0, 0, 1)] {
        fill_is_value(&from_eye, brick * BRICK_DIM as i32, 0.25, 1.0).unwrap();
    }
}

/// Strokes back and forth, 36 mm across and 44 high, each leaning 15 mm over
/// its half: the lines a hand hatches on a slant, joined into one outline.
fn slanting_hatch(strokes: usize) -> Vec<Vec2> {
    (0..strokes)
        .map(|stroke| {
            let x = 36.0 * stroke as f32 / strokes as f32 - 18.0;
            if stroke % 2 == 0 { Vec2::new(x - 15.0, -22.0) } else { Vec2::new(x + 15.0, 22.0) }
        })
        .collect()
}

/// The edges read for each voxel of the brick at the middle, to measure them
/// and to tell the side, and the brick held to the value.
fn read_a_voxel(outline: &[Vec2], projection: Projection, origin: Vec3) -> usize {
    let voxel = 0.25;
    let reach = cut_reach(voxel);
    let sweep = Sweep::new(outline, square(origin), projection, Side::Inside, None).unwrap();
    let mut values = Box::new([0.0; VOXELS]);
    let mut work = Workspace::default();
    EDGES_READ.set(0);
    sweep.fill_brick(IVec3::ZERO, voxel, reach, &mut values, &mut work);
    let read = EDGES_READ.get() / VOXELS;
    fill_is_value(&sweep, IVec3::ZERO, voxel, reach).unwrap();
    read
}

/// **A slanting hatch is not asked whole at every voxel.** The box round a
/// slanting edge is mostly not the edge, so a tree of them holds nearly every
/// place and opens nearly every box; the edges near a box of voxels are few
/// all the same.
#[test]
fn a_slanting_hatch_reads_few_edges_a_voxel() {
    let hatch = slanting_hatch(400);
    let seen: Vec<Vec2> = hatch.iter().map(|point| *point / 80.0).collect();
    let swept = read_a_voxel(&hatch, Projection::Swept, Vec3::ZERO);
    let from_eye = read_a_voxel(&seen, Projection::FromEye, Vec3::Z * -80.0);
    // 59 and 67 of them; 660 and 663 with the tree asked at every voxel.
    assert!(swept <= 100, "{swept} edges read a voxel, of 400");
    assert!(from_eye <= 100, "{from_eye} edges read a voxel from the eye, of 400");
}

/// **An outline that is small and dense is not listed whole for every voxel**
/// though the brick's middle is as far from all of it as from any: a search
/// that reads every edge does not make a list of every edge worth its while.
#[test]
fn a_small_dense_outline_is_not_tried_whole_at_every_voxel() {
    let round: Vec<Vec2> =
        (0..2000).map(|step| Vec2::from_angle(TAU * step as f32 / 2000.0) * (0.3 / 80.0)).collect();
    let read = read_a_voxel(&round, Projection::FromEye, Vec3::Z * -80.0);
    // 26 of them; 316 when a list may be as long as all the search looked at.
    assert!(read <= 100, "{read} edges read a voxel, of 2000");
}

/// The rule of [`a_disc_holds_the_box_and_no_more_than_it_listed`], of one
/// box, and a place on it and on the disc by the three of `way`.
fn holds_the_box(
    middle: Vec3,
    spread: f32,
    size: f32,
    eye: bool,
    way: (f32, f32, f32),
) -> TestCaseResult {
    let projection = if eye { Projection::FromEye } else { Projection::Swept };
    let outline = [Vec2::ZERO, Vec2::X, Vec2::Y].map(|point| point * 10f32.powf(size));
    let sweep = Sweep::new(&outline, square(Vec3::ZERO), projection, Side::Inside, None).unwrap();
    let Some((at, radius)) = sweep.disc(middle, spread) else { return Ok(()) };

    let around = Vec2::from_angle(way.0) * (1.0 - way.1 * way.1).sqrt();
    let voxel = sweep.picture(middle + around.extend(way.1) * spread).unwrap();
    prop_assert!(voxel.distance(at) <= radius * (1.0 + 1e-4), "{} is not in it", voxel);

    let edge = at + Vec2::from_angle(way.2) * radius;
    let away = match projection {
        Projection::Swept => edge.distance(middle.truncate()),
        Projection::FromEye => ray_distance(edge.extend(1.0).normalize(), middle),
    };
    prop_assert!(away <= 2.0 * spread * (1.0 + 1e-4), "{} away, spread {}", away, spread);
    Ok(())
}

proptest! {
    /// What the side of a voxel is told by rests on two promises of
    /// [`Sweep::disc`]: the picture of every place in a box is in the disc,
    /// and whatever an outline has in the disc is within two spreads of the
    /// box's middle, where the box has listed it.
    #[test]
    fn a_disc_holds_the_box_and_no_more_than_it_listed(
        middle in prop::array::uniform3(-20.0f32..20.0),
        spread in float_in(0.1..4.0),
        size in 0.0f32..7.0,
        eye in any::<bool>(),
        way in (0.0f32..TAU, -1.0f32..1.0, 0.0f32..TAU),
    ) {
        holds_the_box(Vec3::from(middle), spread, size, eye, way)?;
    }
}

/// The case that pull request 659 recorded: a small box well off the line of
/// sight, seen from the eye.
#[test]
fn a_disc_holds_a_small_box_far_to_the_side() {
    let middle = Vec3::new(0.0, -16.013035, 7.628003);
    holds_the_box(middle, 0.1, 0.0, true, (0.0, -0.50270885, 0.0)).unwrap();
}

// ---------------------------------------------------------------- the cut

const VOXEL: f32 = 0.5;

fn ball(voxel: f32, centre: Vec3, radius: f32) -> Volume {
    let mut volume = Volume::new(voxel);
    volume.seed_sphere(centre, radius);
    volume.mark_everything_dirty();
    volume
}

/// The cut, voxel by voxel, is the convex cut's arithmetic on the sweep's
/// value: `cut_voxel` of the old value, the value in voxels and the mask's
/// freedom, at every voxel the body had, to the bit. No brick appears.
fn assert_cut_is_the_value(before: &Volume, after: &Volume, sweep: &Sweep, what: &str) {
    let voxel_size = before.voxel_size();
    let had: HashSet<BrickCoord> = before.brick_coords().collect();
    for coord in after.brick_coords() {
        assert!(had.contains(&coord), "{what}: the cut made a brick at {coord:?}");
    }
    let mask = (!before.mask().is_free()).then_some(before.mask());
    for coord in before.brick_coords() {
        let freedom = Freedom::resolve(mask, coord);
        for z in 0..BRICK_DIM {
            for y in 0..BRICK_DIM {
                for x in 0..BRICK_DIM {
                    let cell = coord.origin() + IVec3::new(x as i32, y as i32, z as i32);
                    let free =
                        freedom.uniform().unwrap_or_else(|| freedom.at(brick_index(x, y, z)));
                    let value = sweep.value(cell.as_vec3() * voxel_size) / voxel_size;
                    let want = cut_voxel(before.sample_voxel(cell), value, free);
                    let got = after.sample_voxel(cell);
                    assert_eq!(
                        got.to_bits(),
                        want.to_bits(),
                        "{what}: voxel {cell} is {got}, the cut of the value is {want}"
                    );
                }
            }
        }
    }
}

/// The sweeps the volume tests cut with: swept and from the eye, both sides,
/// capped and not, an eye inside the body, a frame turned off the lattice.
fn sweeps() -> Vec<(&'static str, Sweep)> {
    let tilted = turned((0.3, -0.5, 0.2), Vec3::new(1.0, -0.5, 0.25));
    let star: Vec<Vec2> = wavy(40, 7.0);
    let picture: Vec<Vec2> = c_shape().iter().map(|point| *point * 0.03).collect();
    vec![
        (
            "a C swept",
            Sweep::new(&c_shape(), tilted, Projection::Swept, Side::Inside, None).unwrap(),
        ),
        (
            "a C swept, capped",
            Sweep::new(&c_shape(), tilted, Projection::Swept, Side::Inside, Some(4.0)).unwrap(),
        ),
        (
            "outside a star swept",
            Sweep::new(&star, tilted, Projection::Swept, Side::Outside, None).unwrap(),
        ),
        (
            "a C from an eye inside the body",
            Sweep::new(
                &picture,
                turned((0.1, 0.2, 0.3), Vec3::new(2.0, 1.0, -3.0)),
                Projection::FromEye,
                Side::Inside,
                None,
            )
            .unwrap(),
        ),
        (
            "outside a star from an eye outside, capped",
            Sweep::new(
                &wavy(40, 0.2),
                turned((0.0, 0.1, 0.0), Vec3::new(0.0, 0.0, -30.0)),
                Projection::FromEye,
                Side::Outside,
                Some(36.0),
            )
            .unwrap(),
        ),
    ]
}

#[test]
fn the_cut_is_the_value_at_every_voxel() {
    for (what, sweep) in sweeps() {
        let before = ball(VOXEL, Vec3::new(0.5, -0.25, 0.0), 14.0);
        let mut after = ball(VOXEL, Vec3::new(0.5, -0.25, 0.0), 14.0);
        let counts = after.clip_sweep(&sweep);
        assert!(counts.changed > 0, "{what}: the fixture is not cut");
        assert_cut_is_the_value(&before, &after, &sweep, what);
    }
}

/// A C takes the C and leaves the gap, and what is beside it.
#[test]
fn a_c_takes_the_c_and_leaves_the_gap() {
    let sweep =
        Sweep::new(&c_shape(), square(Vec3::ZERO), Projection::Swept, Side::Inside, None).unwrap();
    let mut volume = ball(VOXEL, Vec3::ZERO, 20.0);
    assert!(volume.clip_sweep(&sweep).changed > 0);
    for (at, taken) in [
        (Vec3::new(-8.0, 0.0, 0.0), true),
        (Vec3::new(0.0, 8.0, 5.0), true),
        (Vec3::new(8.0, -8.0, -5.0), true),
        (Vec3::new(4.0, 0.0, 0.0), false),
        (Vec3::new(8.0, 0.0, 8.0), false),
        (Vec3::new(15.0, 0.0, 0.0), false),
        (Vec3::new(0.0, -15.0, 0.0), false),
    ] {
        let sample = volume.sample_world(at);
        assert_eq!(sample > 0.0, taken, "at {at} the field is {sample}");
    }
}

/// A far cap stops the sweep there: swept toward +Z with a cap at 5, the C
/// goes below and stays above.
#[test]
fn a_far_cap_stops_the_sweep_there() {
    let sweep =
        Sweep::new(&c_shape(), square(Vec3::ZERO), Projection::Swept, Side::Inside, Some(5.0))
            .unwrap();
    let mut volume = ball(VOXEL, Vec3::ZERO, 20.0);
    assert!(volume.clip_sweep(&sweep).changed > 0);
    assert!(volume.sample_world(Vec3::new(-8.0, 0.0, -10.0)) > 0.0, "short of the cap, kept");
    assert!(volume.sample_world(Vec3::new(-8.0, 0.0, 3.0)) > 0.0, "just short of the cap, kept");
    assert!(volume.sample_world(Vec3::new(-8.0, 0.0, 7.0)) < 0.0, "past the cap, taken");
    assert!(volume.sample_world(Vec3::new(-8.0, 0.0, 12.0)) < 0.0, "far past the cap, taken");

    let eye = Sweep::new(
        &[Vec2::new(-0.3, -0.3), Vec2::new(0.3, -0.3), Vec2::new(0.3, 0.3), Vec2::new(-0.3, 0.3)],
        square(Vec3::new(0.0, 0.0, -30.0)),
        Projection::FromEye,
        Side::Inside,
        Some(32.0),
    )
    .unwrap();
    let mut volume = ball(VOXEL, Vec3::ZERO, 20.0);
    assert!(volume.clip_sweep(&eye).changed > 0);
    assert!(volume.sample_world(Vec3::new(0.0, 0.0, -10.0)) > 0.0, "in the cone, short of the cap");
    assert!(volume.sample_world(Vec3::new(0.0, 0.0, 5.0)) < 0.0, "in the cone, past the cap");
}

/// An eye inside the body: the cone in front goes, nothing behind does.
#[test]
fn an_eye_inside_the_body_takes_only_what_is_in_front() {
    let picture =
        [Vec2::new(-0.3, -0.3), Vec2::new(0.3, -0.3), Vec2::new(0.3, 0.3), Vec2::new(-0.3, 0.3)];
    for side in [Side::Inside, Side::Outside] {
        let sweep =
            Sweep::new(&picture, square(Vec3::ZERO), Projection::FromEye, side, None).unwrap();
        let mut volume = ball(VOXEL, Vec3::ZERO, 20.0);
        assert!(volume.clip_sweep(&sweep).changed > 0);
        let in_cone = volume.sample_world(Vec3::new(0.0, 0.0, 10.0)) > 0.0;
        let beside = volume.sample_world(Vec3::new(10.0, 0.0, 5.0)) > 0.0;
        assert_eq!(in_cone, side == Side::Inside, "{side:?}: in the cone");
        assert_eq!(beside, side == Side::Outside, "{side:?}: beside the cone");
        for behind in
            [Vec3::new(0.0, 0.0, -10.0), Vec3::new(10.0, 0.0, -5.0), Vec3::new(0.0, 0.0, -1.5)]
        {
            assert!(
                volume.sample_world(behind) < 0.0,
                "{side:?}: {behind}, behind the eye, was taken"
            );
        }
    }
}

/// The square column through the bench's middle, to be had as a sweep and as
/// four planes.
const COLUMN: f32 = 12.0;

/// An outline round material: the bricks wholly inside it go without being
/// made dense, and the ones made dense are within reach of its wall, where
/// the wall is measured by brute force. No brick is left wholly in the taken
/// region.
#[test]
fn an_outline_round_material_drops_whole_bricks_and_promotes_few() {
    let voxel = 0.25;
    let outline = [
        Vec2::new(-COLUMN, -COLUMN),
        Vec2::new(COLUMN, -COLUMN),
        Vec2::new(COLUMN, COLUMN),
        Vec2::new(-COLUMN, COLUMN),
    ];
    let sweep =
        Sweep::new(&outline, square(Vec3::ZERO), Projection::Swept, Side::Inside, None).unwrap();
    let before = ball(voxel, Vec3::ZERO, 20.0);
    let mut volume = ball(voxel, Vec3::ZERO, 20.0);
    let counts = volume.clip_sweep(&sweep);
    assert!(counts.removed > 0, "no brick inside the outline was dropped whole");

    let band = NARROW_BAND * voxel;
    let half = Vec3::splat(0.5 * (BRICK_DIM as f32 - 1.0) * voxel);
    let mut near_the_wall = 0;
    for coord in before.brick_coords() {
        let centre = coord.origin().as_vec3() * voxel + half;
        let (distance, _, _) = brute(&sweep, centre);
        if distance < (half.length() + band) as f64 + 1e-3 && before.brick(coord).is_some() {
            near_the_wall += 1;
        }
    }
    assert!(
        counts.crossed <= near_the_wall,
        "{} bricks made dense, {} within reach of the wall",
        counts.crossed,
        near_the_wall
    );
    for coord in volume.brick_coords() {
        let centre = coord.origin().as_vec3() * voxel + half;
        let (distance, inside, depth) = brute(&sweep, centre);
        let value = brute_value(&sweep, distance, inside, depth);
        assert!(
            value - (half.length() as f64) < band as f64,
            "a brick at {coord:?} is left wholly in the taken region"
        );
    }
    assert_cut_is_the_value(&before, &volume, &sweep, "a column through a ball");

    // The same cut again works through the bricks its wall runs in and moves
    // no voxel of them: none is changed, recorded for undo or remeshed.
    volume.drain_dirty(|_| {});
    volume.begin_stroke();
    let again = volume.clip_sweep(&sweep);
    assert!(again.crossed > 0, "the second cut crossed nothing");
    assert_eq!(again.changed, 0, "bricks changed by a cut already made");
    assert_eq!(volume.dirty_count(), 0, "bricks to remesh after it");
    assert!(volume.end_stroke().is_none(), "something to undo after it");
}

// ---------------------------------------------------------------- mirrors

/// A mirrored sweep is the sweep of the mirrored body: a ball off the middle
/// cut by a sweep, and its mirror image cut by the mirrored sweep, are each
/// other's mirror image to the bit.
#[test]
fn a_mirrored_sweep_cuts_the_mirrored_body() {
    for (what, sweep) in sweeps() {
        let mut drawn = ball(VOXEL, Vec3::new(5.0, 2.0, 1.0), 12.0);
        let mut mirrored = ball(VOXEL, Vec3::new(-5.0, 2.0, 1.0), 12.0);
        let twins = Symmetry::X.mirrored_cutters(&Cutter::Sweep(sweep.clone()), Vec3::ZERO);
        assert_eq!(twins.len(), 1);
        let Cutter::Sweep(twin) = &twins[0] else { panic!("a sweep mirrors to a sweep") };
        let mirror = |cell: IVec3| IVec3::new(-cell.x, cell.y, cell.z);
        let compare = |drawn: &Volume, mirrored: &Volume, when: &str| {
            for coord in drawn.brick_coords() {
                for z in 0..BRICK_DIM as i32 {
                    for y in 0..BRICK_DIM as i32 {
                        for x in 0..BRICK_DIM as i32 {
                            let cell = coord.origin() + IVec3::new(x, y, z);
                            let (a, b) =
                                (drawn.sample_voxel(cell), mirrored.sample_voxel(mirror(cell)));
                            assert_eq!(
                                a.to_bits(),
                                b.to_bits(),
                                "{what}, {when}: {cell} is {a}, its mirror {b}"
                            );
                        }
                    }
                }
            }
        };
        compare(&drawn, &mirrored, "before");
        drawn.clip_sweep(&sweep);
        mirrored.clip_sweep(twin);
        compare(&drawn, &mirrored, "after");
        compare(&mirrored, &drawn, "after, the other way");
    }
}

/// Radial copies and a body's turned symmetry frame carry the sweep round:
/// each copy's value at a point's image is the sweep's at the point.
#[test]
fn radial_and_framed_copies_carry_the_sweep_round() {
    let frame = SymmetryFrame {
        origin: Vec3::new(3.0, -1.0, 2.0),
        rotation: Quat::from_rotation_y(0.7) * Quat::from_rotation_x(0.3),
    };
    let symmetries = [
        Symmetry::OFF.with_radial(5, MirrorAxis::Y),
        Symmetry::X.in_frame(frame),
        Symmetry::X.with_axis(MirrorAxis::Z, true).with_radial(3, MirrorAxis::Y).in_frame(frame),
    ];
    for (what, sweep) in sweeps() {
        for symmetry in symmetries {
            let places = symmetry.twins(Vec3::ZERO);
            let flips = places.copies();
            let twins = symmetry.mirrored_cutters(&Cutter::Sweep(sweep.clone()), Vec3::ZERO);
            assert_eq!(twins.len(), flips.len());
            for (twin, flip) in twins.iter().zip(flips) {
                let Cutter::Sweep(twin) = twin else { panic!("a sweep turns to a sweep") };
                for index in 0..200 {
                    let t = index as f32;
                    let at = Vec3::new((t * 0.71).sin(), (t * 0.37).cos(), (t * 0.13).sin()) * 18.0;
                    let (here, there) = (sweep.value(at), twin.value(flip.point(at)));
                    assert!(
                        (here - there).abs() < 1e-3,
                        "{what}, {symmetry:?}: {here} at {at}, {there} at its image"
                    );
                }
            }
        }
    }

    // And in the field: a notch at +X goes round to +Z, -X and -Z.
    let notch = Sweep::new(
        &[Vec2::new(-3.0, -3.0), Vec2::new(3.0, -3.0), Vec2::new(3.0, 3.0), Vec2::new(-3.0, 3.0)],
        Frame::new(Vec3::new(30.0, 0.0, 0.0), [Vec3::Y, Vec3::Z, -Vec3::X]).unwrap(),
        Projection::Swept,
        Side::Inside,
        Some(14.0),
    )
    .unwrap();
    let mut doc = Document::from_volume(ball(VOXEL, Vec3::ZERO, 20.0));
    let cutter = Cutter::Sweep(notch);
    let mut cutters =
        Symmetry::OFF.with_radial(4, MirrorAxis::Y).mirrored_cutters(&cutter, Vec3::ZERO);
    cutters.push(cutter);
    let visible = vec![true; doc.nodes().len()];
    assert!(doc.clip_cutters(&cutters, &visible).bricks > 0);
    let volume = doc.volume(doc.active()).unwrap();
    for at in [
        Vec3::new(18.0, 0.0, 0.0),
        Vec3::new(0.0, 0.0, 18.0),
        Vec3::new(-18.0, 0.0, 0.0),
        Vec3::new(0.0, 0.0, -18.0),
    ] {
        assert!(volume.sample_world(at) > 0.0, "the notch did not reach {at}");
    }
    for at in [Vec3::new(0.0, 18.0, 0.0), Vec3::new(13.0, 0.0, 13.0), Vec3::new(14.0, 0.0, 0.0)] {
        assert!(volume.sample_world(at) < 0.0, "{at} was taken");
    }
}

// ---------------------------------------------------------------- the mask

/// A mask drawn with a sweep is the feather of its value, byte for byte, at
/// every voxel of the body; its cap by a feather no wider than the band
/// (issue 407).
#[test]
fn the_mask_through_a_sweep_is_the_feather_of_its_value() {
    let volume = ball(VOXEL, Vec3::new(0.5, -0.25, 0.0), 14.0);
    for (what, sweep) in sweeps() {
        for feather_mm in [0.1, 2.0 * VOXEL, 5.0] {
            let mask = volume.cutters_mask(&[Cutter::Sweep(sweep.clone())], feather_mm);
            let feather = feather_mm.max(VOXEL);
            let of_the_cap = feather.min(crate::NARROW_BAND * VOXEL);
            let (line, cap) = sweep.apart();
            for coord in volume.brick_coords() {
                for z in 0..BRICK_DIM as i32 {
                    for y in 0..BRICK_DIM as i32 {
                        for x in 0..BRICK_DIM as i32 {
                            let cell = coord.origin() + IVec3::new(x, y, z);
                            let at = cell.as_vec3() * VOXEL;
                            let short = cap.map_or(f32::INFINITY, |cap| cap.short_of(at));
                            let line = line.value(at);
                            assert_eq!(line.min(short), sweep.value(at), "{what}: {cell}");
                            // As the mask scales it, to the bit.
                            let short = short * (feather / of_the_cap);
                            let want = feathered(line.min(short) / feather);
                            assert_eq!(mask.at(cell), want, "{what}, feather {feather_mm}: {cell}");
                        }
                    }
                }
            }
        }
    }
}

/// A sweep's own mask, then the sweep's cut: every voxel lands where the
/// convex cut's arithmetic puts it with that freedom, feather and all, so
/// what the mask protects outright is spared exactly; bricks the cut would
/// have dropped whole are kept where the mask covers them. Mask All spares
/// everything.
#[test]
fn a_mask_through_a_sweep_spares_exactly_what_it_protects() {
    let voxel = 0.25;
    let outline = [
        Vec2::new(-COLUMN, -COLUMN),
        Vec2::new(COLUMN, -COLUMN),
        Vec2::new(COLUMN, COLUMN),
        Vec2::new(-COLUMN, COLUMN),
    ];
    let column =
        Sweep::new(&outline, square(Vec3::ZERO), Projection::Swept, Side::Inside, None).unwrap();
    let mut unmasked = ball(voxel, Vec3::ZERO, 20.0);
    assert!(
        unmasked.clip_sweep(&column).removed > 0,
        "the fixture has no brick the cut drops whole"
    );

    // The mask a smaller column draws, so that some of what the cut drops is
    // covered and some is not. It spans -2 to 10 on X and Y, which holds the
    // brick from 0 to 8 whole with the feather to spare.
    let small: Vec<Vec2> = outline.iter().map(|point| *point * 0.5 + Vec2::new(4.0, 4.0)).collect();
    let masking =
        Sweep::new(&small, square(Vec3::ZERO), Projection::Swept, Side::Inside, None).unwrap();
    // As drawn, and collapsed to tiles as a merge leaves it: a brick wholly
    // protected is spared in the one as in the other (issue 394).
    let masked = |collapsed: bool| {
        let mut volume = ball(voxel, Vec3::ZERO, 20.0);
        let mut mask = volume.cutters_mask(&[Cutter::Sweep(masking.clone())], 3.0 * voxel);
        if collapsed {
            mask.collapse();
        }
        volume.replace_mask(mask);
        volume
    };
    let mut drawn = masked(false);
    drawn.begin_stroke();
    let by_voxel = drawn.clip_sweep(&column);
    let kept = drawn.end_stroke().map(|edit| edit.bytes());
    assert_cut_is_the_value(&masked(false), &drawn, &column, "under a sweep's mask as drawn");
    let before = masked(true);
    let mut after = masked(true);
    after.begin_stroke();
    let counts = after.clip_sweep(&column);
    assert_eq!(kept, after.end_stroke().map(|edit| edit.bytes()));
    assert!(counts.changed > 0 && counts.spared_by_mask > 0, "{counts:?}");
    assert_eq!(by_voxel, counts, "as drawn, and in tiles");
    assert_cut_is_the_value(&before, &after, &column, "under a sweep's mask in tiles");
    assert!(after.sample_world(Vec3::new(4.0, 4.0, 0.0)) < 0.0, "the masked middle was cut");
    assert!(after.sample_world(Vec3::new(-8.0, -8.0, 0.0)) > 0.0, "the unmasked corner was spared");

    let mut all = ball(voxel, Vec3::ZERO, 20.0);
    all.mask_mut_unrecorded().set_inverted(true);
    let counts = all.clip_sweep(&column);
    assert_eq!(counts.changed, 0, "Mask All let the cut through");
    assert!(counts.spared_by_mask > 0, "Mask All reported nothing spared");
    assert_same_field(&all, &ball(voxel, Vec3::ZERO, 20.0), "a sweep under Mask All");
}

// ---------------------------------------------------------------- undo

/// One ctrl+Z puts back every bit a mirrored sweep took, as one entry.
#[test]
fn undo_restores_the_field_exactly() {
    for (what, sweep) in sweeps() {
        let mut doc = Document::from_volume(ball(VOXEL, Vec3::new(2.0, 0.0, 0.0), 14.0));
        let id = doc.active();
        let cutter = Cutter::Sweep(sweep);
        let mut cutters = Symmetry::X.mirrored_cutters(&cutter, Vec3::ZERO);
        cutters.push(cutter);
        let visible = vec![true; doc.nodes().len()];
        let outcome = doc.clip_cutters(&cutters, &visible);
        let entry = outcome.entry.unwrap_or_else(|| panic!("{what}: the cut changed nothing"));
        let mut history = History::new(256 * 1024 * 1024);
        history.push(entry);
        assert!(matches!(history.undo(&mut doc, &visible), UndoOutcome::Applied(_)));
        assert_same_field(
            doc.volume(id).unwrap(),
            &ball(VOXEL, Vec3::new(2.0, 0.0, 0.0), 14.0),
            what,
        );
    }
}

/// A cut marks every brick it leaves drawn differently, and so does its undo:
/// the ones it goes through, the ones it drops and the ones beside them that
/// read across. Neither marks one that reads nothing it changed.
#[test]
fn a_cut_and_its_undo_mark_what_they_draw_differently() {
    for (what, sweep) in sweeps() {
        let mut doc = Document::from_volume(ball(VOXEL, Vec3::new(2.0, 0.0, 0.0), 14.0));
        let id = doc.active();
        let visible = vec![true; doc.nodes().len()];
        let whole = meshes(doc.volume(id).unwrap());
        let mut marks = Marks::of(doc.volume_mut(id).unwrap());

        let entry = doc.clip_cutters(&[Cutter::Sweep(sweep)], &visible).entry.unwrap();
        let (_, differently) = marks.hold(doc.volume_mut(id).unwrap(), what);
        assert!(differently > 0, "{what}: nothing was cut");

        let mut history = History::new(256 * 1024 * 1024);
        history.push(entry);
        assert!(matches!(history.undo(&mut doc, &visible), UndoOutcome::Applied(_)));
        marks.hold(doc.volume_mut(id).unwrap(), what);
        let undone = meshes(doc.volume(id).unwrap());
        assert!(undone == whole, "{what}: undo did not put it back");
    }
}

// ---------------------------------------------------------------- cost

/// What a brick of the sweep costs filled, against the value worked voxel by
/// voxel over every segment, which is the per-voxel cost the fill is built
/// not to pay. Sixteen bricks across a wavy outline at a quarter of a
/// millimetre, one thread, the best of three. Prints; decides nothing. Run
/// by hand, in release:
/// `cargo test --release -p hani-core what_a_sweep_costs -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_a_sweep_costs() {
    use web_time::Instant;
    let voxel = 0.25;
    let reach = cut_reach(voxel);
    let bricks: Vec<IVec3> = (-2..2)
        .flat_map(|x| (-2..2).map(move |y| IVec3::new(x, y, 0) * BRICK_DIM as i32))
        .collect();
    for projection in [Projection::Swept, Projection::FromEye] {
        for count in [16, 64, 256, 1000] {
            let (outline, origin) = match projection {
                Projection::Swept => (wavy(count, 9.0), Vec3::ZERO),
                Projection::FromEye => (wavy(count, 0.3), Vec3::new(0.0, 0.0, -30.0)),
            };
            let sweep =
                Sweep::new(&outline, square(origin), projection, Side::Inside, None).unwrap();
            let mut values = Box::new([0.0; VOXELS]);
            let mut work = Workspace::default();
            let mut fill = f64::INFINITY;
            let mut each = f64::INFINITY;
            for _ in 0..3 {
                let started = Instant::now();
                for origin in &bricks {
                    sweep.fill_brick(*origin, voxel, reach, &mut values, &mut work);
                }
                fill = fill.min(started.elapsed().as_secs_f64() * 1e3);
                let started = Instant::now();
                for origin in &bricks {
                    for (slot, value) in values.iter_mut().enumerate() {
                        let (x, y, z) = (
                            slot % BRICK_DIM,
                            slot / BRICK_DIM % BRICK_DIM,
                            slot / (BRICK_DIM * BRICK_DIM),
                        );
                        let cell = *origin + IVec3::new(x as i32, y as i32, z as i32);
                        *value = sweep.value_within(cell.as_vec3() * voxel, reach);
                    }
                }
                each = each.min(started.elapsed().as_secs_f64() * 1e3);
            }
            eprintln!(
                "{projection:?} {count:>5} points: {:.2} ms a brick filled, {:.2} ms a brick voxel by voxel",
                fill / bricks.len() as f64,
                each / bricks.len() as f64
            );
        }
    }
}
