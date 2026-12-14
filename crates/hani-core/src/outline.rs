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
/// even-odd rule.
pub fn signed_distance(outline: &[Vec2], p: Vec2) -> f32 {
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

/// An outline's signed distance on a grid, read bilinearly.
///
/// The revolve's way of making the cost per voxel not grow with the number of
/// points: the distance is worked out once per grid point and every voxel
/// reads four of them. A point off the grid reads its nearest edge of it, so
/// a caller makes the grid cover everything it will ask about.
pub(crate) struct Table {
    low: Vec2,
    step: f32,
    width: usize,
    height: usize,
    values: Vec<f32>,
}

impl Table {
    /// The grid from `low` to at least `high`, `step` apart.
    pub(crate) fn new(outline: &[Vec2], low: Vec2, high: Vec2, step: f32) -> Self {
        let width = ((high.x - low.x) / step).ceil() as usize + 2;
        let height = ((high.y - low.y) / step).ceil() as usize + 2;
        let values = (0..width * height)
            .into_par_iter()
            .map(|index| {
                let at = low + Vec2::new((index % width) as f32, (index / width) as f32) * step;
                signed_distance(outline, at)
            })
            .collect();
        Table { low, step, width, height, values }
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

#[cfg(test)]
mod tests {
    use super::*;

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
