// SPDX-License-Identifier: AGPL-3.0-only

//! The tree against the walk over every edge, to the bit.

use glam::Vec2;
use proptest::prelude::*;
use proptest::test_runner::TestCaseResult;

use super::*;
use crate::outline::{Table, contains, edges, signed_distance};
use crate::testing::float_in;

/// The least square of a distance to any edge, by a walk over them all.
fn walked(points: &[Vec2], axis_is_open: bool, p: Vec2) -> f32 {
    edges(points)
        .filter(|(a, b)| !(axis_is_open && a.x == 0.0 && b.x == 0.0))
        .fold(f32::INFINITY, |least, (a, b)| least.min(segment_distance_squared(p, a, b)))
}

/// Outlines of every kind the revolve and the sweep draw. In any order, so
/// concave and self-crossing; half of them on whole millimetres, so that
/// points are doubled, edges have no length, lie along the axes and run back
/// over each other; some a line folded over and walked back, as an open
/// profile's section is; and some with points on the axis `x = 0`.
fn outlines() -> impl Strategy<Value = Vec<Vec2>> {
    (
        prop::collection::vec((-8.0f32..8.0, -8.0f32..8.0), 1..60),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        // How far out it lies, for the rounding of a place there.
        prop::sample::select(vec![0.0f32, 0.0, 300.0]),
    )
        .prop_map(|(points, on_grid, there_and_back, beside_axis, out)| {
            let mut points: Vec<Vec2> = points
                .into_iter()
                .map(
                    |(x, y)| {
                        if on_grid { Vec2::new(x.round(), y.round()) } else { Vec2::new(x, y) }
                    },
                )
                .collect();
            if beside_axis {
                for point in &mut points {
                    point.x = (point.x - 1.0).max(0.0);
                }
            }
            if there_and_back {
                let back: Vec<Vec2> =
                    points.iter().rev().map(|point| Vec2::new(-point.x, point.y)).collect();
                points.extend(back);
            }
            for point in &mut points {
                point.y += out;
            }
            points
        })
}

/// Places to ask from, against an outline's points: anywhere round them, on a
/// point, a hair from one, and level with one, where a ray grazes a corner.
fn place(points: &[Vec2], kind: u8, pick: usize, free: (f32, f32)) -> Vec2 {
    let corner = points[pick % points.len()];
    let free = Vec2::new(free.0, free.1);
    match kind {
        0 => corner,
        1 => corner + free * 1e-4,
        2 => Vec2::new(free.x, corner.y),
        3 => Vec2::new(corner.x, corner.y + free.y),
        _ => Vec2::new(free.x, points[0].y + free.y),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// The nearest edge's distance, the ones within reach and the even-odd
    /// rule are the walk's, wherever the search begins and whatever it is
    /// capped at; and so is the side told from another place by the edges
    /// near it, however far apart the two are.
    #[test]
    fn the_tree_answers_what_the_walk_over_every_edge_does(
        points in outlines(),
        axis_is_open in any::<bool>(),
        asks in prop::collection::vec(
            (0u8..6, 0usize..200, (-12.0f32..12.0, -12.0f32..12.0), 0u32..200, 0.0f32..6.0),
            24,
        ),
    ) {
        let tree = if axis_is_open {
            EdgeTree::beside_axis(points.clone())
        } else {
            EdgeTree::new(points.clone())
        };
        let mut found = Vec::new();
        let mut from = points[0];
        for (kind, pick, free, near, reach) in asks {
            let p = place(&points, kind, pick, free);
            let around = p.distance(from) + tree.slack();
            prop_assert!(tree.within_distance(from, around, usize::MAX, &mut found));
            let told = tree.contains_from(&found, from, tree.contains(from), p);
            prop_assert_eq!(told, contains(&points, p), "the side of {} from {}", p, from);
            from = p;
            let near = near % points.len() as u32;
            let want = walked(&points, axis_is_open, p);
            let got = tree.nearest_squared(p, near, f32::INFINITY);
            prop_assert_eq!(got.measure.to_bits(), want.to_bits(), "nearest to {}", p);
            let held = tree.nearest_squared(p, near, reach * reach);
            prop_assert_eq!(held.measure.to_bits(), want.min(reach * reach).to_bits(), "held, {}", p);
            prop_assert_eq!(tree.contains(p), contains(&points, p), "the side of {}", p);
            prop_assert!(tree.within_distance(p, reach, usize::MAX, &mut found));
            let all: Vec<u32> = (0..points.len() as u32)
                .filter(|&index| {
                    let (a, b) = tree.edge(index);
                    segment_distance_squared(p, a, b) <= reach * reach
                })
                .collect();
            prop_assert_eq!(&found, &all, "within {} of {}", reach, p);
            if !all.is_empty() {
                prop_assert!(!tree.within_distance(p, reach, all.len() - 1, &mut found));
            }
        }
    }
}

/// The rule of [`the_table_is_the_walk_at_every_grid_point`], of one outline
/// and one grid.
fn is_the_walk(
    points: &[Vec2],
    corner: (f32, f32),
    size: (f32, f32),
    reach: f32,
) -> TestCaseResult {
    let low = Vec2::new(corner.0, corner.1 + points[0].y);
    let high = low + Vec2::new(size.0, size.1);
    let step = 0.25;
    let table = Table::new(&EdgeTree::new(points.to_vec()), low, high, step, reach);
    let walk =
        Table::from_fn(low, high, step, |at| signed_distance(points, at).clamp(-reach, reach));
    prop_assert!(table == walk, "the table is not the walk");
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// The table holds the walk's signed distance at every grid point, to the
    /// bit, and past its reach the reach with the same sign.
    #[test]
    fn the_table_is_the_walk_at_every_grid_point(
        points in outlines(),
        corner in (-11.0f32..-6.0, -11.0f32..-6.0),
        size in (3.0f32..14.0, 3.0f32..14.0),
        reach in float_in(0.3..4.0),
    ) {
        is_the_walk(&points, corner, size, reach)?;
    }
}

/// The case that pull request 659 recorded: an outline with an edge of no
/// length, and one that goes back through its first point.
#[test]
fn the_table_of_an_outline_with_an_edge_of_no_length_is_the_walk() {
    let points = [
        (0.0, 0.0),
        (7.443964, 4.754276),
        (0.0, -6.2865076),
        (-0.0, -6.2865076),
        (-7.443964, 4.754276),
        (-0.0, 0.0),
    ]
    .map(Vec2::from);
    is_the_walk(&points, (-9.802821, -6.0), (3.0, 13.248828), 0.3).unwrap();
}

/// **The tree is asked because it asks few.** Of a circle of 4096 edges, a
/// place near the outline measures some tens, wherever the search begins; a
/// walk measures them all. From the middle every edge ties, and all of them
/// may be asked.
#[test]
fn a_place_near_a_dense_outline_measures_few_edges() {
    let circle: Vec<Vec2> = (0..4096)
        .map(|step| Vec2::from_angle(std::f32::consts::TAU * step as f32 / 4096.0) * 50.0)
        .collect();
    let tree = EdgeTree::new(circle);
    for step in 0..64u32 {
        let p = Vec2::from_angle(step as f32 * 0.3) * (45.0 + 0.15 * step as f32);
        let asked = std::cell::Cell::new(0);
        tree.nearest(
            step * 64,
            f32::INFINITY,
            |node| p.distance_squared(p.clamp(node.low, node.high)) * (1.0 - 1e-5),
            |index| {
                asked.set(asked.get() + 1);
                tree.edge_distance_squared(index, p)
            },
        );
        assert!(asked.get() <= 128, "{} edges measured from {p}", asked.get());
    }
}

/// The same of a slanting hatch, whose every box holds nearly every place: a
/// table over the middle of 400 strokes reads 99 edges a grid point, where a
/// tree asked at every one of them reads 705.
#[test]
fn a_table_over_a_slanting_hatch_reads_few_edges() {
    let hatch: Vec<Vec2> = (0..400)
        .map(|stroke| {
            let x = 0.09 * stroke as f32 - 18.0;
            if stroke % 2 == 0 { Vec2::new(x - 15.0, -22.0) } else { Vec2::new(x + 15.0, 22.0) }
        })
        .collect();
    let tree = EdgeTree::new(hatch.clone());
    let (low, high, step, reach) = (Vec2::splat(-2.0), Vec2::splat(2.0), 0.125, 0.75);
    // On this thread alone, where the count is kept.
    let alone = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
    let (table, read) = alone.install(|| {
        EDGES_READ.set(0);
        let table = Table::new(&tree, low, high, step, reach);
        (table, EDGES_READ.get())
    });
    let walk =
        Table::from_fn(low, high, step, |at| signed_distance(&hatch, at).clamp(-reach, reach));
    assert!(table == walk, "the table is not the walk");
    let points = 34 * 34;
    assert!(read <= 150 * points, "{} edges read a grid point, of 400", read / points);
}
