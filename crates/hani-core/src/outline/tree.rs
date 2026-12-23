// SPDX-License-Identifier: AGPL-3.0-only

//! Which edges of an outline can be nearest to a point, and which a ray from
//! it crosses, without asking them all.
//!
//! [`EdgeTree`] is a closed outline with a tree of boxes over it. An edge's
//! neighbours along the outline are its neighbours in the plane, so the tree
//! is made by halving the list of edges, in order: it is built in one pass
//! and has no cell size to choose. (A grid over the outline's box, the first
//! thought of issue 393, has to be fine for the short edges and then walks a
//! long one through thousands of cells.)
//!
//! **It leaves next to nothing out where many edges are long and slant.** The
//! box round a slanting edge is mostly not the edge, so in a slanting hatch
//! nearly every box holds nearly every point, and is opened. So a caller that
//! asks of many places close together lists the edges near them all once
//! ([`EdgeTree::within`]), and when they are few beside what the tree looked
//! at ([`Nearest::asked`]) it asks the list: which is nearest by trying them,
//! and which side by what lies between one place and the next
//! ([`EdgeTree::contains_from`]).
//!
//! **What it answers is what the walk over every edge answers, to the bit.**
//! The arithmetic of an edge is the outline module's own
//! ([`segment_distance_squared`], [`crosses`]) and the least of a list does
//! not depend on its order; the tree only leaves out edges whose box shows
//! that they are further, or that no ray from the point can cross them, with
//! the boxes and the distances to them held slack by more than the arithmetic
//! rounds. The tests hold every answer to the plain walk.
//!
//! The sweep cutter (`crate::sweep`) and the revolve's table (`Table`) ask
//! it. From the eye the sweep measures facets and not edges, so
//! [`EdgeTree::nearest`] and [`EdgeTree::within`] take the measure, and what
//! bounds it over a box, from the caller.

use glam::Vec2;

use super::{crosses, segment_distance_squared};

/// The most edges a leaf holds.
const LEAF: usize = 4;

/// Room for the boxes a descent has still to look at: one a level at the
/// most, of a tree halved to its leaves, and 32 levels hold every edge a
/// `u32` counts.
const DEPTH: usize = 33;

/// A box round the edges `first..end`, in the order of a walk that goes into
/// each box before the next: the first half of a box's edges is the node
/// after it, and `after` is the node past both halves.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Node {
    pub(crate) low: Vec2,
    pub(crate) high: Vec2,
    first: u32,
    end: u32,
    after: u32,
}

impl Node {
    /// No more than the square of the distance from `p` to any edge in the
    /// box, as [`segment_distance_squared`] works it out.
    #[inline]
    fn distance_squared(&self, p: Vec2) -> f32 {
        let past = (self.low - p).max(p - self.high).max(Vec2::ZERO);
        past.length_squared() * (1.0 - 1e-5)
    }

    fn is_leaf(&self) -> bool {
        (self.end - self.first) as usize <= LEAF
    }
}

/// The edge nearest to a point: its measure, and which it is. It is also
/// where the next search near by begins ([`EdgeTree::nearest`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Nearest {
    pub(crate) measure: f32,
    pub(crate) edge: u32,
    /// How many boxes and edges it took to find: the most edges worth trying
    /// one by one, for this place or one close by, before asking the tree.
    pub(crate) asked: u32,
}

/// A closed outline and the tree over its edges. See the module's words.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EdgeTree {
    points: Vec<Vec2>,
    /// Whether an edge with both ends at `x = 0` is no surface, as for a
    /// revolve's ring: see [`EdgeTree::beside_axis`].
    axis_is_open: bool,
    nodes: Vec<Node>,
}

impl EdgeTree {
    /// The outline `points`, the last joined back to the first.
    #[contracts::debug_requires(!points.is_empty() && points.len() < u32::MAX as usize)]
    #[contracts::debug_requires(points.iter().all(|point| point.is_finite()))]
    pub(crate) fn new(points: Vec<Vec2>) -> Self {
        let mut nodes = Vec::with_capacity(points.len());
        build(&points, 0, points.len(), &mut nodes);
        EdgeTree { points, axis_is_open: false, nodes }
    }

    /// The same, of a loop beside the axis `x = 0`: an edge with both ends on
    /// the axis is inside the solid the loop spins into and not on its
    /// surface, so it is nobody's nearest.
    pub(crate) fn beside_axis(points: Vec<Vec2>) -> Self {
        EdgeTree { axis_is_open: true, ..Self::new(points) }
    }

    pub(crate) fn points(&self) -> &[Vec2] {
        &self.points
    }

    #[inline]
    pub(crate) fn edge(&self, index: u32) -> (Vec2, Vec2) {
        #[cfg(test)]
        EDGES_READ.with(|read| read.set(read.get() + 1));
        let next = index as usize + 1;
        (self.points[index as usize], self.points[if next == self.points.len() { 0 } else { next }])
    }

    /// The square of the distance from `p` to one edge, or infinity for one
    /// that is no surface.
    #[inline]
    pub(crate) fn edge_distance_squared(&self, index: u32, p: Vec2) -> f32 {
        let (a, b) = self.edge(index);
        if self.axis_is_open && a.x == 0.0 && b.x == 0.0 {
            return f32::INFINITY;
        }
        segment_distance_squared(p, a, b)
    }

    /// The square of the distance from `p` to the nearest edge, and the edge.
    /// To the bit wherever it is less than `cap`; elsewhere the edge is any.
    ///
    /// `near` is an edge to try first. The one that was nearest to a point
    /// close by leaves little else to look at.
    #[inline]
    pub(crate) fn nearest_squared(&self, p: Vec2, near: u32, cap: f32) -> Nearest {
        self.nearest(
            near,
            cap,
            |node| node.distance_squared(p),
            |index| self.edge_distance_squared(index, p),
        )
    }

    /// The least square of the distance from `p` to any of `edges`.
    #[inline]
    pub(crate) fn least_squared(&self, edges: &[u32], p: Vec2) -> f32 {
        edges
            .iter()
            .fold(f32::INFINITY, |least, &index| least.min(self.edge_distance_squared(index, p)))
    }

    /// The edges whose distance from `p` is at most `limit`, put in `out`, if
    /// they are no more than `most`: [`EdgeTree::within`]. An edge on the axis
    /// is one of them, since a ray crosses it.
    pub(crate) fn within_distance(
        &self,
        p: Vec2,
        limit: f32,
        most: usize,
        out: &mut Vec<u32>,
    ) -> bool {
        self.within(
            limit * limit,
            most,
            |node| node.distance_squared(p),
            |index| {
                let (a, b) = self.edge(index);
                segment_distance_squared(p, a, b)
            },
            out,
        )
    }

    /// The distance from `p` to the nearest edge, negative inside.
    pub(crate) fn signed_distance(&self, p: Vec2) -> f32 {
        let distance = self.nearest_squared(p, 0, f32::INFINITY).measure.sqrt();
        if self.contains(p) { -distance } else { distance }
    }

    /// The least `measure` of any edge that is less than `cap`, beginning
    /// with the edge `near`. `bound` is no more than the measure of any edge
    /// in a box.
    #[inline]
    pub(crate) fn nearest(
        &self,
        near: u32,
        cap: f32,
        bound: impl Fn(&Node) -> f32,
        measure: impl Fn(u32) -> f32,
    ) -> Nearest {
        let mut best = Nearest { measure: measure(near).min(cap), edge: near, asked: 1 };
        // The boxes not yet looked in, each with its bound, the nearest last.
        let mut ahead = [(0.0f32, 0u32); DEPTH];
        ahead[0] = (bound(&self.nodes[0]), 0);
        let mut count = 1;
        while count > 0 {
            count -= 1;
            let (least, mut at) = ahead[count];
            if least >= best.measure {
                continue;
            }
            loop {
                let node = &self.nodes[at as usize];
                if node.is_leaf() {
                    best.asked += node.end - node.first;
                    for index in node.first..node.end {
                        let measure = measure(index);
                        if measure < best.measure {
                            best = Nearest { measure, edge: index, ..best };
                        }
                    }
                    break;
                }
                best.asked += 2;
                let one = at + 1;
                let other = self.nodes[one as usize].after;
                let (to_one, to_other) =
                    (bound(&self.nodes[one as usize]), bound(&self.nodes[other as usize]));
                let ((nearer, next), further) = if to_one <= to_other {
                    ((to_one, one), (to_other, other))
                } else {
                    ((to_other, other), (to_one, one))
                };
                if further.0 < best.measure {
                    ahead[count] = further;
                    count += 1;
                }
                if nearer >= best.measure {
                    break;
                }
                at = next;
            }
        }
        best
    }

    /// The edges whose `measure` is at most `limit`, put in `out`, in the
    /// outline's order. `bound` as for [`EdgeTree::nearest`]. When they are
    /// more than `most` it says so with `false`, and `out` is not all of them.
    pub(crate) fn within(
        &self,
        limit: f32,
        most: usize,
        bound: impl Fn(&Node) -> f32,
        measure: impl Fn(u32) -> f32,
        out: &mut Vec<u32>,
    ) -> bool {
        out.clear();
        let mut at = 0;
        while let Some(node) = self.nodes.get(at) {
            if out.len() > most {
                return false;
            }
            if bound(node) > limit {
                at = node.after as usize;
                continue;
            }
            if node.is_leaf() {
                out.extend((node.first..node.end).filter(|index| measure(*index) <= limit));
            }
            at += 1;
        }
        out.len() <= most
    }

    /// Whether `p` is inside by the even-odd rule: [`super::contains`].
    ///
    /// A box level with the point and wholly to its right is not opened. Of
    /// the edges in it the ray crosses the ones with an end either side of
    /// its height, and along a run of joined edges that is an odd number
    /// exactly when the run's two ends are either side of it.
    #[inline]
    pub(crate) fn contains(&self, p: Vec2) -> bool {
        let mut odd = false;
        let mut at = 0;
        while let Some(node) = self.nodes.get(at) {
            if p.y < node.low.y || p.y > node.high.y || p.x >= node.high.x {
                at = node.after as usize;
                continue;
            }
            if p.x < node.low.x {
                let (start, _) = self.edge(node.first);
                let (_, end) = self.edge(node.end - 1);
                odd ^= (start.y > p.y) != (end.y > p.y);
                at = node.after as usize;
                continue;
            }
            if node.is_leaf() {
                for index in node.first..node.end {
                    let (a, b) = self.edge(index);
                    odd ^= crosses(a, b, p);
                }
            }
            at += 1;
        }
        odd
    }

    /// Whether `p` is inside, told from which side `from` is on: `inside` with
    /// what lies between the two. `near` holds every edge no further from
    /// `from` than `p` is and [`EdgeTree::slack`] more; others in it do no
    /// harm. It is [`EdgeTree::contains`], to the bit.
    ///
    /// Go from `from` up or down to the height of `p`, and then along to it.
    /// On the first leg the ray toward `+x` sweeps over the ends of edges to
    /// the right of `from`, and gains or loses a crossing of an edge with each
    /// of its ends that it passes; so an edge that neither leg meets has
    /// changed as its two ends say. Each point is the end of two edges, so
    /// over all the edges the ends come to nothing, and what an edge near
    /// adds is how its own change differs from what its ends say.
    #[inline]
    pub(crate) fn contains_from(&self, near: &[u32], from: Vec2, inside: bool, p: Vec2) -> bool {
        let passed = |end: Vec2| end.x > from.x && (end.y > p.y) != (end.y > from.y);
        near.iter().fold(inside, |inside, &index| {
            let (a, b) = self.edge(index);
            inside ^ crosses(a, b, p) ^ crosses(a, b, from) ^ passed(a) ^ passed(b)
        })
    }

    /// More than the arithmetic of [`crosses`] and of a distance rounds a
    /// place on an edge by: eighty odd steps of the outline's
    /// farthest coordinate.
    pub(crate) fn slack(&self) -> f32 {
        let all = &self.nodes[0];
        1e-5 * all.low.abs().max(all.high.abs()).max_element()
    }
}

#[cfg(test)]
thread_local! {
    /// How many times an edge of any outline was read on this thread, to
    /// measure it or to ask whether a ray crosses it: what the tree and the
    /// lists are there to keep down, and nothing else can see.
    pub(crate) static EDGES_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The node of the edges `first..end` and everything under it, put after what
/// is in `nodes`; the corners of the box the edges fill. Halved each time, so
/// it calls itself no deeper than 32.
fn build(points: &[Vec2], first: usize, end: usize, nodes: &mut Vec<Node>) -> (Vec2, Vec2) {
    let here = nodes.len();
    nodes.push(Node {
        low: Vec2::ZERO,
        high: Vec2::ZERO,
        first: first as u32,
        end: end as u32,
        after: 0,
    });
    let (low, high) = if end - first > LEAF {
        let middle = first.midpoint(end);
        let one = build(points, first, middle, nodes);
        let other = build(points, middle, end, nodes);
        (one.0.min(other.0), one.1.max(other.1))
    } else {
        (first..=end)
            .map(|index| points[index % points.len()])
            .fold((points[first], points[first]), |(low, high), at| (low.min(at), high.max(at)))
    };
    // Wider than its edges by more than a place on one of them is rounded,
    // which goes with the edge's length and with how far out it is.
    let slack = 1e-5 * (high - low).max_element() + 1e-6 * low.abs().max(high.abs()).max_element();
    let after = nodes.len() as u32;
    let node = &mut nodes[here];
    (node.low, node.high, node.after) = (low - slack, high + slack, after);
    (low, high)
}

#[cfg(test)]
mod tests;
