// SPDX-License-Identifier: AGPL-3.0-only

//! Outlines in a plane: the 2D geometry that the revolve and the sweep cutter
//! read, with no screen in it.
//!
//! A closed outline is a list of points with the last joined back to the
//! first. Inside and outside are by the even-odd rule, so an outline that
//! crosses itself still has an inside: a point is inside when a ray from it
//! crosses the outline an odd number of times.
//!
//! What is here was in three places before stage K1 of the sketch (issue
//! 386): the revolve's signed distance, its half-voxel table and its thinning
//! in `revolve.rs`, and Douglas-Peucker in the application's `cut.rs`. They
//! moved without a change to their arithmetic; the revolve's field is pinned
//! to the bit by `the_revolve_makes_the_field_it_made_before_the_outline_moved`.

use glam::Vec2;
use rayon::prelude::*;

mod tree;

#[cfg(test)]
pub(crate) use tree::EDGES_READ;
pub(crate) use tree::{EdgeTree, Nearest, Node};

/// Distance from `point` to the segment from `from` to `to`, clamped to its
/// ends. A segment of no length is its one point.
pub fn distance_to_segment(point: Vec2, from: Vec2, to: Vec2) -> f32 {
    let along = to - from;
    let length_squared = along.length_squared();
    if length_squared <= f32::EPSILON {
        return point.distance(from);
    }
    let t = ((point - from).dot(along) / length_squared).clamp(0.0, 1.0);
    point.distance(from + along * t)
}

/// The square of the distance from `p` to the segment from `a` to `b`.
///
/// The revolve's own arithmetic, kept as it was so that its field does not
/// move: [`distance_to_segment`] rounds differently, and the two are not
/// interchangeable to the bit.
#[inline]
pub fn segment_distance_squared(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let edge = b - a;
    let to = p - a;
    let along = (to.dot(edge) / edge.length_squared().max(1e-12)).clamp(0.0, 1.0);
    (to - edge * along).length_squared()
}

/// Whether the ray from `p` toward `+x` crosses the edge from `a` to `b`.
///
/// Half open in `y`: an edge counts where one end is above `p` and the other
/// is not, so a ray through a vertex counts the two edges that meet there
/// once between them, and a level edge never counts.
#[inline]
pub fn crosses(a: Vec2, b: Vec2, p: Vec2) -> bool {
    (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
}

/// The edges of a closed outline, the last point joined back to the first.
#[inline]
pub fn edges(outline: &[Vec2]) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
    let count = outline.len();
    (0..count).map(move |i| (outline[i], outline[(i + 1) % count]))
}

/// Whether `p` is inside a closed outline, by the even-odd rule.
pub fn contains(outline: &[Vec2], p: Vec2) -> bool {
    edges(outline).fold(false, |inside, (a, b)| inside ^ crosses(a, b, p))
}

/// Signed distance from `p` to a closed outline, negative inside by the
/// even-odd rule, by a walk over every edge: what [`EdgeTree`] is held to.
#[cfg(test)]
pub(crate) fn signed_distance(outline: &[Vec2], p: Vec2) -> f32 {
    let mut nearest = f32::INFINITY;
    let mut inside = false;
    for (a, b) in edges(outline) {
        nearest = nearest.min(segment_distance_squared(p, a, b));
        if crosses(a, b, p) {
            inside = !inside;
        }
    }
    let distance = nearest.sqrt();
    if inside { -distance } else { distance }
}

/// Grid points along a side of the tiles a [`Table`] is filled in.
const TILE: usize = 8;

/// An outline's signed distance on a grid, read bilinearly.
///
/// The revolve's way of making the cost per voxel not grow with the number of
/// points: the distance is worked out once per grid point and every voxel
/// reads four of them. A point off the grid reads its nearest edge of it, so
/// a caller makes the grid cover everything it will ask about.
#[derive(Debug, PartialEq)]
pub(crate) struct Table {
    low: Vec2,
    step: f32,
    width: usize,
    height: usize,
    values: Vec<f32>,
}

impl Table {
    /// The grid from `low` to at least `high`, `step` apart. A distance of
    /// `reach` or more is held at `reach`, with its sign; one of less is the
    /// distance to the bit.
    ///
    /// Filled a tile at a time. A tile no edge is within reach of is one side
    /// throughout, and is written from its middle; so what a grid costs goes
    /// with the length of the outline and not with the area it is spread over
    /// times its points (issue 410).
    #[contracts::debug_requires(step > 0.0 && reach > 0.0)]
    #[contracts::debug_ensures(ret.values.iter().all(|value| value.abs() <= reach))]
    pub(crate) fn new(outline: &EdgeTree, low: Vec2, high: Vec2, step: f32, reach: f32) -> Self {
        let width = ((high.x - low.x) / step).ceil() as usize + 2;
        let height = ((high.y - low.y) / step).ceil() as usize + 2;
        // From the middle of a tile to its corner, and half a step for the
        // rounding of a place.
        let half = 0.5 * (TILE - 1) as f32;
        let spread = (half * std::f32::consts::SQRT_2 + 0.5) * step;
        let mut values = vec![0.0; width * height];
        values.par_chunks_mut(width * TILE).enumerate().for_each(|(tile, rows)| {
            let row = tile * TILE;
            let mut near = 0;
            let mut listed = Vec::new();
            for column in (0..width).step_by(TILE) {
                let columns = column..(column + TILE).min(width);
                let middle = low + (Vec2::new(column as f32, row as f32) + half) * step;
                let nearest = outline.nearest_squared(middle, near, f32::INFINITY);
                near = nearest.edge;
                let distance = nearest.measure.sqrt();
                let inside = outline.contains(middle);
                let one_side = (distance > spread).then_some(inside);
                // The edges that can be nearest to a grid point of the tile,
                // or lie between it and the middle, when they are fewer than
                // the tree looks at: as in a box of the sweep.
                let limit = distance.min(reach) + 2.0 * spread;
                let short = distance <= reach + spread
                    && outline.slack() <= spread
                    && outline.within_distance(middle, limit, nearest.asked as usize, &mut listed);
                for (up, values) in rows.chunks_mut(width).enumerate() {
                    if let Some(inside) = one_side.filter(|_| distance > reach + spread) {
                        values[columns.clone()].fill(if inside { -reach } else { reach });
                        continue;
                    }
                    let mut near = nearest.edge;
                    for x in columns.clone() {
                        let at = low + Vec2::new(x as f32, (row + up) as f32) * step;
                        let measure = if short {
                            outline.least_squared(&listed, at)
                        } else {
                            let cap = reach * reach * (1.0 + 1e-5);
                            let nearest = outline.nearest_squared(at, near, cap);
                            near = nearest.edge;
                            nearest.measure
                        };
                        let distance = measure.sqrt().min(reach);
                        let inside = match one_side {
                            Some(inside) => inside,
                            None if short => outline.contains_from(&listed, middle, inside, at),
                            None => outline.contains(at),
                        };
                        values[x] = if inside { -distance } else { distance };
                    }
                }
            }
        });
        Table { low, step, width, height, values }
    }

    /// The grid from `low` to at least `high`, `step` apart, of what
    /// `distance` says at each grid point, one after another: what
    /// [`Table::new`] is held to.
    #[cfg(test)]
    pub(crate) fn from_fn(
        low: Vec2,
        high: Vec2,
        step: f32,
        distance: impl Fn(Vec2) -> f32,
    ) -> Self {
        let width = ((high.x - low.x) / step).ceil() as usize + 2;
        let height = ((high.y - low.y) / step).ceil() as usize + 2;
        let values = (0..width * height)
            .map(|index| {
                distance(low + Vec2::new((index % width) as f32, (index / width) as f32) * step)
            })
            .collect();
        Table { low, step, width, height, values }
    }

    /// Whether a circle of `radius` fits inside `outline`, which this is the
    /// table of: asked of the outline and not of the grid points, so that the
    /// answer is the same wherever the grid lies (issue 409). One that fits
    /// always does; one too large by a sixteenth never does; between them it
    /// is either's.
    ///
    /// Each grid point stands for the square round it, and no point of a
    /// square is deeper than its middle by more than the way between them. A
    /// square that could still hold the circle's middle is cut in four, down
    /// to a sixteenth of the radius.
    #[contracts::debug_requires(radius > 0.0)]
    pub(crate) fn has_room_for(&self, outline: &EdgeTree, radius: f32) -> bool {
        const SLACK: f32 = 1.0 / 16.0;
        if self.values.iter().any(|value| -value >= radius) {
            return true;
        }
        let corner = |half: f32| half * std::f32::consts::SQRT_2;
        let mut squares: Vec<(Vec2, f32)> = Vec::new();
        let half = 0.5 * self.step;
        for (index, value) in self.values.iter().enumerate() {
            if corner(half) - value < radius {
                continue;
            }
            let at = Vec2::new((index % self.width) as f32, (index / self.width) as f32);
            squares.push((self.low + at * self.step, half));
            while let Some((middle, half)) = squares.pop() {
                let deep = -outline.signed_distance(middle);
                if deep >= radius {
                    return true;
                }
                if deep + corner(half) < radius {
                    continue;
                }
                if corner(half) <= SLACK * radius {
                    return true;
                }
                let half = 0.5 * half;
                for (x, y) in [(-half, -half), (half, -half), (-half, half), (half, half)] {
                    squares.push((middle + Vec2::new(x, y), half));
                }
            }
        }
        false
    }

    /// The distance at `p`, from the four grid points round it.
    pub(crate) fn at(&self, p: Vec2) -> f32 {
        let grid = ((p - self.low) / self.step)
            .clamp(Vec2::ZERO, Vec2::new((self.width - 2) as f32, (self.height - 2) as f32));
        let base = grid.floor();
        let frac = grid - base;
        let (x, y) = (base.x as usize, base.y as usize);
        let value = |dx: usize, dy: usize| self.values[(y + dy) * self.width + x + dx];
        let bottom = value(0, 0) + (value(1, 0) - value(0, 0)) * frac.x;
        let top = value(0, 1) + (value(1, 1) - value(0, 1)) * frac.x;
        bottom + (top - bottom) * frac.y
    }
}

/// `points` thinned so that no two in a row are nearer than `spacing`, the
/// last one always kept.
pub fn thinned(points: &[Vec2], spacing: f32) -> Vec<Vec2> {
    let mut out: Vec<Vec2> = Vec::with_capacity(points.len());
    for (index, point) in points.iter().enumerate() {
        let last = index + 1 == points.len();
        match out.last() {
            Some(previous) if previous.distance(*point) < spacing && !last => {}
            _ => out.push(*point),
        }
    }
    out
}

/// Douglas-Peucker: drop every point that lies within `epsilon` of the line
/// its neighbours already describe.
///
/// Iterative rather than recursive. A pointer path can carry thousands of
/// points and the recursion depth of the textbook form is bounded only by the
/// path length, which is a stack overflow driven by how long someone held the
/// button down.
pub fn simplify(path: &[Vec2], epsilon: f32) -> Vec<Vec2> {
    if path.len() <= 2 {
        return path.to_vec();
    }
    let mut keep = vec![false; path.len()];
    keep[0] = true;
    keep[path.len() - 1] = true;

    let mut pending = vec![(0usize, path.len() - 1)];
    while let Some((start, end)) = pending.pop() {
        if end <= start + 1 {
            continue;
        }
        let mut worst = 0.0;
        let mut at = start;
        for (index, point) in path.iter().enumerate().take(end).skip(start + 1) {
            let distance = distance_to_segment(*point, path[start], path[end]);
            if distance > worst {
                worst = distance;
                at = index;
            }
        }
        if worst > epsilon {
            keep[at] = true;
            pending.push((start, at));
            pending.push((at, end));
        }
    }

    path.iter().zip(keep).filter_map(|(point, keep)| keep.then_some(*point)).collect()
}

/// A point of a sketch: where it is, and whether the line bends smoothly
/// through it (`smooth`) or turns a corner there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Knot {
    pub at: Vec2,
    pub smooth: bool,
}

impl Knot {
    pub fn corner(at: Vec2) -> Self {
        Knot { at, smooth: false }
    }

    pub fn smooth(at: Vec2) -> Self {
        Knot { at, smooth: true }
    }
}

/// How many segments a run of `count` knots has, open or closed.
pub fn segments(count: usize, closed: bool) -> usize {
    match (count, closed) {
        (0 | 1, _) => 0,
        (2, _) => 1,
        (count, true) => count,
        (count, false) => count - 1,
    }
}

/// The knots flattened to a polyline: through every knot, with no point of
/// the line further than `tolerance` from it. Closed, the last point is not
/// the first again.
///
/// Between two knots the line is straight when either is a corner, and
/// otherwise the centripetal Catmull-Rom curve through them and their
/// neighbours (at an open end, the knot's own reflection through it), which
/// passes through each knot, so that a knot is its own handle.
#[contracts::debug_requires(tolerance > 0.0)]
#[contracts::debug_ensures(ret.len() >= knots.len().min(1))]
pub fn flattened(knots: &[Knot], closed: bool, tolerance: f32) -> Vec<Vec2> {
    let mut out = Vec::with_capacity(knots.len() * 4);
    if let Some(first) = knots.first() {
        out.push(first.at);
    }
    for index in 0..segments(knots.len(), closed) {
        flatten_segment(knots, closed, index, tolerance, &mut out);
    }
    if closed && out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    out
}

/// Segment `index` of the knots, from knot `index` to the next, flattened
/// and appended to `out` without its first point.
pub fn flatten_segment(
    knots: &[Knot],
    closed: bool,
    index: usize,
    tolerance: f32,
    out: &mut Vec<Vec2>,
) {
    let count = knots.len();
    let (a, b) = (knots[index], knots[(index + 1) % count]);
    if !a.smooth || !b.smooth || a.at == b.at {
        out.push(b.at);
        return;
    }
    // The neighbours: round the loop when closed, and at an open end the
    // knot's reflection through its one neighbour, so the end runs straight
    // at the curve.
    let before =
        if index > 0 || closed { knots[(index + count - 1) % count].at } else { 2.0 * a.at - b.at };
    let after =
        if index + 2 < count || closed { knots[(index + 2) % count].at } else { 2.0 * b.at - a.at };
    let curve = Centripetal::new(before, a.at, b.at, after);
    // Halved until the piece's Bezier points show that no point of it is
    // further from its chord than the tolerance; at most 2^12 pieces a
    // segment. (Samples of the piece are not enough: three of them, at its
    // quarters and its middle, read a cubic up to 9% nearer its chord than
    // it is, issue 481.)
    let mut pending = vec![(1.0f32, b.at, 0u32)];
    let mut from = (0.0f32, a.at);
    while let Some((t, at, depth)) = pending.pop() {
        if depth < 12 && (depth == 0 || strays(curve.between(from.0, t)) > tolerance) {
            let middle = (from.0 + t) * 0.5;
            pending.push((t, at, depth + 1));
            pending.push((middle, curve.at(middle), depth + 1));
            continue;
        }
        out.push(at);
        from = (t, at);
    }
}

/// One span of a centripetal Catmull-Rom curve, from `p1` at 0 to `p2` at 1.
///
/// The Barry and Goldman pyramid makes a cubic, which is held by its Bezier
/// points: its ends, and a third of the pyramid's tangent at each end in
/// from it.
struct Centripetal {
    bezier: [Vec2; 4],
}

impl Centripetal {
    fn new(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2) -> Self {
        // The knot parameters step by the square roots of the distances
        // between the points. Never zero apart, so that no weight below
        // divides by nothing: two neighbours on one place make that end
        // straight, which is right.
        let step = |a: Vec2, b: Vec2| a.distance(b).sqrt().max(1e-4);
        let (d0, d1, d2) = (step(p0, p1), step(p1, p2), step(p2, p3));
        // The pyramid's tangents at `p1` and `p2`, a unit of knot parameter
        // at a time; the span is `d1` of them.
        let m1 = (p1 - p0) / d0 - (p2 - p0) / (d0 + d1) + (p2 - p1) / d1;
        let m2 = (p2 - p1) / d1 - (p3 - p1) / (d1 + d2) + (p3 - p2) / d2;
        Centripetal { bezier: [p1, p1 + m1 * (d1 / 3.0), p2 - m2 * (d1 / 3.0), p2] }
    }

    /// The point at `s` from 0 at `p1` to 1 at `p2`; the ends are the knots
    /// themselves, to the bit.
    fn at(&self, s: f32) -> Vec2 {
        let [b0, b1, b2, b3] = self.bezier;
        if s <= 0.0 {
            return b0;
        }
        if s >= 1.0 {
            return b3;
        }
        let u = 1.0 - s;
        b0 * (u * u * u) + b1 * (3.0 * u * u * s) + b2 * (3.0 * u * s * s) + b3 * (s * s * s)
    }

    /// How fast the point moves at `s`, per unit of `s`.
    fn velocity(&self, s: f32) -> Vec2 {
        let [b0, b1, b2, b3] = self.bezier;
        let u = 1.0 - s;
        ((b1 - b0) * (u * u) + (b2 - b1) * (2.0 * u * s) + (b3 - b2) * (s * s)) * 3.0
    }

    /// The Bezier points of the piece from `from` to `to`.
    fn between(&self, from: f32, to: f32) -> [Vec2; 4] {
        let third = (to - from) / 3.0;
        let (start, end) = (self.at(from), self.at(to));
        [start, start + self.velocity(from) * third, end - self.velocity(to) * third, end]
    }
}

/// How far the cubic with Bezier points `q` can be from the chord between
/// its ends: never less than the furthest it is.
///
/// When both inner points lie across the chord's own length, so does the
/// whole curve, and its distance across is `3s(1-s)((1-s)d1 + s d2)` of the
/// inner points' distances `d1` and `d2`, never more than three quarters of
/// the larger. Otherwise the curve lies in the hull of its four points, and
/// no point of the hull is further from the chord than its furthest corner.
fn strays(q: [Vec2; 4]) -> f32 {
    let chord = q[3] - q[0];
    let length_squared = chord.length_squared();
    if length_squared > f32::EPSILON {
        let along = |p: Vec2| (p - q[0]).dot(chord) / length_squared;
        if (0.0..=1.0).contains(&along(q[1])) && (0.0..=1.0).contains(&along(q[2])) {
            let across = |p: Vec2| (p - q[0]).perp_dot(chord).abs() / length_squared.sqrt();
            return 0.75 * across(q[1]).max(across(q[2]));
        }
    }
    distance_to_segment(q[1], q[0], q[3]).max(distance_to_segment(q[2], q[0], q[3]))
}

/// The area a closed outline encloses by the even-odd rule, by rows `step`
/// apart, each measured exactly across: a figure of eight counts both
/// loops, where the shoelace sum takes one from the other.
#[contracts::debug_requires(step > 0.0)]
#[contracts::debug_ensures(ret >= 0.0)]
pub fn even_odd_area(outline: &[Vec2], step: f32) -> f32 {
    if outline.len() < 3 {
        return 0.0;
    }
    let (low, high) = outline
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), p| (low.min(p.y), high.max(p.y)));
    let rows = ((high - low) / step).ceil().max(1.0) as usize;
    let height = (high - low) / rows as f32;
    let mut crossings = Vec::new();
    let mut area = 0.0f32;
    for row in 0..rows {
        let y = low + (row as f32 + 0.5) * height;
        crossings.clear();
        for (a, b) in edges(outline) {
            if (a.y > y) != (b.y > y) {
                crossings.push(a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x));
            }
        }
        crossings.sort_unstable_by(f32::total_cmp);
        area +=
            crossings.as_chunks::<2>().0.iter().map(|[low, high]| high - low).sum::<f32>() * height;
    }
    area
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn knots_strategy() -> impl Strategy<Value = (Vec<Knot>, bool)> {
        (
            proptest::collection::vec(
                ((-400.0f32..400.0, -400.0f32..400.0), any::<bool>())
                    .prop_map(|((x, y), smooth)| Knot { at: Vec2::new(x, y), smooth }),
                2..9,
            ),
            any::<bool>(),
        )
    }

    proptest! {
        /// The flattening passes through every knot, in order, and no point
        /// of the curve it stands for is further from it than the tolerance
        /// (checked at a hundred points of every segment).
        #[test]
        fn the_flattening_passes_through_every_knot_within_the_tolerance(
            (knots, closed) in knots_strategy()
        ) {
            let line = flattened(&knots, closed, 0.25);
            let mut at = 0;
            for knot in &knots {
                let found = line[at..].iter().position(|p| *p == knot.at);
                prop_assert!(found.is_some() || (closed && knot.at == knots[0].at),
                    "knot {:?} is not on the line", knot.at);
                at += found.unwrap_or(0);
            }
            for index in 0..segments(knots.len(), closed) {
                let (a, b) = (knots[index], knots[(index + 1) % knots.len()]);
                let mut piece = vec![a.at];
                flatten_segment(&knots, closed, index, 0.25, &mut piece);
                if !a.smooth || !b.smooth || a.at == b.at {
                    prop_assert_eq!(piece, vec![a.at, b.at]);
                    continue;
                }
                let count = knots.len();
                let before = if index > 0 || closed { knots[(index + count - 1) % count].at }
                    else { 2.0 * a.at - b.at };
                let after = if index + 2 < count || closed { knots[(index + 2) % count].at }
                    else { 2.0 * b.at - a.at };
                let curve = Centripetal::new(before, a.at, b.at, after);
                for step in 0..=100 {
                    let p = curve.at(step as f32 / 100.0);
                    let off = piece.windows(2)
                        .map(|pair| distance_to_segment(p, pair[0], pair[1]))
                        .fold(f32::INFINITY, f32::min);
                    // A hundredth of a pixel over, for the rounding of a
                    // point some hundreds of pixels from the origin.
                    prop_assert!(off <= 0.25 + 0.01 + 2e-6 * p.length() * 100.0,
                        "segment {}: the curve is {} px off its flattening", index, off);
                }
            }
        }

        /// The flatness the subdivision asks never reads a cubic nearer its
        /// chord than it is (checked at two thousand points of it), however
        /// its four points lie: bowed, S-shaped, looped or running back past
        /// an end.
        #[test]
        fn a_cubic_never_strays_further_than_its_flatness_says(
            q in proptest::array::uniform4((-400.0f32..400.0, -400.0f32..400.0)
                .prop_map(|(x, y)| Vec2::new(x, y)))
        ) {
            let bound = strays(q);
            let u = |s: f32| 1.0 - s;
            let worst = (0..=2000)
                .map(|step| {
                    let s = step as f32 / 2000.0;
                    let at = q[0] * u(s).powi(3) + q[1] * (3.0 * u(s) * u(s) * s)
                        + q[2] * (3.0 * u(s) * s * s) + q[3] * s.powi(3);
                    distance_to_segment(at, q[0], q[3])
                })
                .fold(0.0f32, f32::max);
            // A thousandth of a pixel for the rounding of points some
            // hundreds of pixels from the origin.
            prop_assert!(worst <= bound + 1e-3,
                "{:?} strays {} from its chord, and its flatness says {}", q, worst, bound);
        }

        /// A convex polygon's even-odd area is its shoelace area, to the
        /// row height times its width.
        #[test]
        fn the_even_odd_area_of_a_convex_polygon_is_its_shoelace_area(
            sides in 3usize..24, radius in 5.0f32..300.0, turn in 0.0f32..6.3,
        ) {
            let polygon: Vec<Vec2> = (0..sides)
                .map(|k| {
                    let angle = turn + std::f32::consts::TAU * k as f32 / sides as f32;
                    Vec2::new(angle.cos(), angle.sin()) * radius
                })
                .collect();
            let shoelace = edges(&polygon).map(|(a, b)| a.perp_dot(b)).sum::<f32>().abs() * 0.5;
            let step = radius / 200.0;
            let area = even_odd_area(&polygon, step);
            prop_assert!((area - shoelace).abs() <= 2.0 * radius * step,
                "{} sides of {}: {} against {}", sides, radius, area, shoelace);
        }
    }

    /// Corners only, the flattening is the knots; smooth knots in a ring
    /// round a circle stay within a pixel of it.
    #[test]
    fn corners_are_the_knots_and_a_smooth_ring_is_round() {
        let square = [Vec2::ZERO, Vec2::X * 100.0, Vec2::splat(100.0), Vec2::Y * 100.0];
        let corners: Vec<Knot> = square.iter().map(|at| Knot::corner(*at)).collect();
        assert_eq!(flattened(&corners, true, 0.25), square.to_vec());
        assert_eq!(flattened(&corners, false, 0.25), square.to_vec());

        let ring: Vec<Knot> = (0..8)
            .map(|k| {
                let angle = std::f32::consts::TAU * k as f32 / 8.0;
                Knot::smooth(Vec2::new(angle.cos(), angle.sin()) * 100.0)
            })
            .collect();
        let line = flattened(&ring, true, 0.25);
        assert!(line.len() > 32, "eight smooth knots made only {} points", line.len());
        for p in &line {
            assert!((p.length() - 100.0).abs() < 1.0, "{p:?} is {} from the centre", p.length());
        }
    }

    /// Issue 481: a span that hooks round at its start, between two smooth
    /// knots whose neighbours are corners far off, and then bows gently.
    /// Halved until three samples of each piece were within a quarter
    /// pixel of its chord, one piece was 0.27 px off between its samples.
    #[test]
    fn a_span_that_hooks_at_its_start_is_flattened_within_the_tolerance() {
        let knots = [
            Knot::smooth(Vec2::new(-52.604248, -109.45899)),
            Knot::corner(Vec2::new(80.09185, -361.35394)),
            Knot::corner(Vec2::new(-249.90187, -215.9663)),
            Knot::smooth(Vec2::new(81.126205, 59.869614)),
        ];
        let mut piece = vec![knots[3].at];
        flatten_segment(&knots, true, 3, 0.25, &mut piece);
        let curve = Centripetal::new(knots[2].at, knots[3].at, knots[0].at, knots[1].at);
        let worst = (0..=4000)
            .map(|step| {
                let p = curve.at(step as f32 / 4000.0);
                piece
                    .windows(2)
                    .map(|pair| distance_to_segment(p, pair[0], pair[1]))
                    .fold(f32::INFINITY, f32::min)
            })
            .fold(0.0f32, f32::max);
        assert!(worst <= 0.25, "the span is {worst} px off its flattening");
    }

    /// A figure of eight: the shoelace sum takes one loop from the other,
    /// the even-odd area counts both.
    #[test]
    fn a_figure_of_eight_has_the_area_of_both_loops() {
        let bow = [Vec2::ZERO, Vec2::new(2.0, 2.0), Vec2::new(2.0, 0.0), Vec2::new(0.0, 2.0)];
        let shoelace = edges(&bow).map(|(a, b)| a.perp_dot(b)).sum::<f32>().abs() * 0.5;
        assert!(shoelace < 1e-6, "the shoelace sum is {shoelace}");
        let area = even_odd_area(&bow, 0.001);
        assert!((area - 2.0).abs() < 0.01, "the two triangles are 2, not {area}");
        assert_eq!(even_odd_area(&[Vec2::ZERO, Vec2::X, Vec2::ZERO], 0.1), 0.0);
    }

    /// A unit square, and a bow tie that crosses itself.
    #[test]
    fn the_even_odd_rule_holds_on_a_square_and_a_bow_tie() {
        let square = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
        assert!(contains(&square, Vec2::splat(0.5)));
        assert!(!contains(&square, Vec2::new(1.5, 0.5)));
        assert!((signed_distance(&square, Vec2::splat(0.5)) + 0.5).abs() < 1e-6);
        assert!((signed_distance(&square, Vec2::new(2.0, 0.5)) - 1.0).abs() < 1e-6);

        let bow = [Vec2::ZERO, Vec2::new(2.0, 2.0), Vec2::new(2.0, 0.0), Vec2::new(0.0, 2.0)];
        assert!(contains(&bow, Vec2::new(0.4, 1.0)), "the left lobe");
        assert!(contains(&bow, Vec2::new(1.6, 1.0)), "the right lobe");
        assert!(!contains(&bow, Vec2::new(1.0, 1.7)), "above the crossing");
    }

    /// A zero-length edge is its point to both distances.
    #[test]
    fn a_segment_of_no_length_is_its_point() {
        let p = Vec2::new(3.0, 4.0);
        assert_eq!(distance_to_segment(p, Vec2::ZERO, Vec2::ZERO), 5.0);
        assert_eq!(segment_distance_squared(p, Vec2::ZERO, Vec2::ZERO), 25.0);
    }
}
