// SPDX-License-Identifier: AGPL-3.0-only

//! The sweep: a cutter that need not be convex.
//!
//! A closed outline in two dimensions, set in a frame (an origin and three
//! axes), and carried through space one of two ways:
//!
//! * **Swept** along the frame's third axis: the same outline at every depth.
//! * **From the eye**: the frame's origin is the eye, the outline lies on the
//!   plane one unit along the third axis, and every point of it is a ray from
//!   the eye. Two neighbouring rays bound a flat wedge, a facet, and the
//!   facets together are the fan.
//!
//! Which side goes is the sweep's own: what the outline encloses (by the
//! even-odd rule, so an outline that crosses itself still encloses
//! something), or what it leaves out. A far cap along the third axis, when
//! there is one, stops the cut at that depth.
//!
//! Stage K1 of `docs/SKETCH.md` (issue 386). The application's sketch builds
//! one (stage K2), and so does a mask by an outline.
//!
//! # The value
//!
//! [`Sweep::value`] is a signed distance in millimetres, positive where
//! material goes, as [`crate::ClipPlane::distance`] is:
//!
//! * swept, the exact distance in the frame's plane from the point's place in
//!   it to the outline, which is the exact distance in space to the swept
//!   surface;
//! * from the eye, the exact distance to the fan, positive inside the cone the
//!   outline makes from the eye and negative outside it; behind the eye is
//!   outside;
//! * the cap, and for the outside of a cone the eye's own plane, by the
//!   minimum, as planes combine.
//!
//! **The value changes by no more than the distance moved**, which is what
//! lets a brick be classed from its middle and the half diagonal of its box.
//! For the swept value it is a distance in a plane, and a point's place in an
//! orthonormal frame moves no further than the point. Swept, it is tighter
//! than that: the distance to the outline moves no further than the point's
//! place across the frame, and the cap no further than its depth, so a box is
//! classed by the farthest its corners reach across the frame and, for the
//! cap, along it. A brick along the sweep's axis is classed by the diagonal
//! of a face where the half diagonal would have taken in more bricks than
//! the planes of the same prism do. For the fan it is
//! proved, not bounded: the size of the value is the distance to a closed set
//! (the fan), which changes by no more than the distance moved, and its sign
//! changes only across the fan, since the even-odd test of a point's picture
//! changes only where the picture crosses the outline, the picture runs off
//! to infinity (outside) as a point nears the eye's plane from in front, and
//! behind the eye is outside too. A value whose size is a distance to a set
//! and whose sign changes only on that set changes by no more than the
//! distance moved: two points of one sign are covered by the distance, and two
//! of opposite signs have the set between them, so the two sizes add to no
//! more than the way from one to the other through it. A minimum of values
//! that each change by no more than the distance moved does the same. So the
//! fan's value has no jump where the nearest facet changes, near the eye or
//! anywhere else.
//!
//! # What a voxel costs
//!
//! Which edge is nearest and which side a point is on are asked of a tree
//! over the outline ([`EdgeTree`]), so a brick is classed without a pass over
//! every edge, however many there are.
//!
//! A crossed brick is halved into boxes down to four voxels a side. A box
//! that no edge can reach is one side throughout and saturated, and is
//! written without measuring anything; one of four voxels that an edge does
//! reach is measured.
//!
//! Each box lists the edges that can be nearest to a voxel of it, the ones no
//! further from its middle than the nearest is and its own width, out of the
//! list of the box round it. While they are no more than half of what the tree
//! looks at to find the nearest to one place, whatever is in the box asks the
//! list. That is what a slanting hatch needs, whose long edges are in one
//! another's boxes. Where an outline runs so densely that a small box lists
//! very many, each voxel asks the tree, beginning with the edge that was
//! nearest to the voxel before it.
//!
//! The side is one for a box the outline does not run through. In one it
//! does, a voxel's is told from the middle's by the edges that can lie
//! between the two ([`EdgeTree::contains_from`]), and by the tree where there
//! is no list or the box is close to the eye. So the cost goes with the
//! surface the cut makes and with how many edges crowd round a place on it,
//! and not with how many the outline has. `docs/PERFORMANCE.md` has the
//! timings.
//!
//! What is written is **the value itself, to the bit**, wherever it is less
//! than the reach in size: `the_brick_fill_is_the_value_to_the_bit` holds the
//! fast path to [`Sweep::value`], which walks every edge, for random
//! outlines, frames and bricks. Beyond the reach it is the reach, with the
//! value's sign, and the cut and the mask both saturate there.
//!
//! A table of the distance on a grid of half a voxel, as the revolve has, was
//! the other way the plan offered. It was not built: it reads the distance
//! bilinearly, so it is not the value to the bit, and from the eye the
//! outline's picture shrinks with depth, so no one grid step suits every
//! depth.
//!
//! # Not done
//!
//! * **No open outlines.** The core takes closed ones; a sketch that is a
//!   line is closed by its caller (stage K2).
//! * **A box behind the eye** is as far from every facet, the eye being the
//!   nearest place of each, so the tree has nothing to leave out and tries
//!   them all. A cut from an eye inside the model pays that where it classes
//!   the bricks behind it.

use glam::{IVec3, Vec2, Vec3, Vec4};
use rayon::prelude::*;

use crate::brick::{BRICK_DIM, Brick, BrickCoord, NARROW_BAND, brick_index};
use crate::brush::Flip;
use crate::clip::{ClipCounts, ClipPlane, Cut, cut_voxel};
use crate::mask::{MaskField, UNMASKED};
use crate::outline::{EdgeTree, Nearest, Node, contains, edges, segment_distance_squared};
use crate::progress::{Shared, Told};
use crate::shell::settled;
use crate::tally::{self, Grid, Part};
use crate::volume::{Altered, Freedom, Volume};

/// Voxels in a brick.
const VOXELS: usize = BRICK_DIM * BRICK_DIM * BRICK_DIM;

/// Voxels along a side of the smallest boxes a crossed brick is halved into.
const CELL: usize = 4;

/// How many sizes of box there are, a brick and [`CELL`] voxels a side among
/// them.
const SIZES: usize = (BRICK_DIM / CELL).ilog2() as usize + 1;

/// Crossed bricks cut at once before they are put back: enough to keep every
/// core busy, and 8 MB of bricks at the most.
const CHUNK: usize = 64;

/// An origin and three orthonormal axes. The outline lies in the plane of
/// the first two; the third is the depth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub origin: Vec3,
    pub axes: [Vec3; 3],
}

impl Frame {
    /// Made orthonormal in order: the first axis is kept in direction, the
    /// second loses what it had along the first, the third what it had along
    /// both. `None` when the origin is not finite or an axis has nothing left
    /// once the others are taken out.
    pub fn new(origin: Vec3, axes: [Vec3; 3]) -> Option<Self> {
        if !origin.is_finite() || axes.iter().any(|axis| !axis.is_finite()) {
            return None;
        }
        let kept = |rest: Vec3, given: Vec3| {
            (rest.length() > 1e-3 * given.length()).then(|| rest.normalize())
        };
        let first = axes[0].try_normalize()?;
        let second = kept(axes[1] - first * axes[1].dot(first), axes[1])?;
        let third =
            kept(axes[2] - first * axes[2].dot(first) - second * axes[2].dot(second), axes[2])?;
        Some(Frame { origin, axes: [first, second, third] })
    }

    /// Where `at` is in the frame: across, up and depth, in millimetres.
    #[inline]
    pub fn local(&self, at: Vec3) -> Vec3 {
        let from = at - self.origin;
        Vec3::new(from.dot(self.axes[0]), from.dot(self.axes[1]), from.dot(self.axes[2]))
    }

    /// The frame sent through a mirror or a turn: the origin is a position,
    /// the axes are directions. An orthonormal map keeps them orthonormal, so
    /// a point's place in the mirrored frame is its source's place in this
    /// one.
    pub fn mirrored(&self, flip: Flip) -> Self {
        Frame { origin: flip.point(self.origin), axes: self.axes.map(|axis| flip.direction(axis)) }
    }
}

/// How the outline is carried through space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Projection {
    /// Along the frame's third axis, the same at every depth.
    Swept,
    /// From the frame's origin, through the outline on the plane one unit
    /// along the third axis.
    FromEye,
}

/// Which side of the outline goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// What the outline encloses, by the even-odd rule.
    Inside,
    /// What it leaves out; from the eye, only in front of the eye.
    Outside,
}

/// One facet of the fan: the flat wedge between the rays through two
/// neighbouring points of the outline, in the frame.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Facet {
    /// Unit directions of the two rays.
    a: Vec3,
    b: Vec3,
    /// Unit normal of the wedge's plane, `a` cross `b` in direction. `None`
    /// for a wedge of no width, which is its rays.
    normal: Option<Vec3>,
}

impl Facet {
    fn new(a: Vec2, b: Vec2) -> Self {
        let edge = b - a;
        // `(a, 1)` cross `(b, 1)`, written as `(a, 1)` cross `(b - a, 0)` so
        // that two near rays do not lose their normal to cancellation.
        let normal = Vec3::new(-edge.y, edge.x, a.perp_dot(edge)).try_normalize();
        Facet { a: a.extend(1.0).normalize(), b: b.extend(1.0).normalize(), normal }
    }

    /// The distance from `p`, in the frame, to the wedge.
    ///
    /// Inside the wedge's own span the distance is to its plane; elsewhere it
    /// is to the nearer of its two rays, and a ray's nearest point to a point
    /// behind the eye is the eye. The wedge is less than half a turn wide
    /// (both rays point into the half space in front), so its span is where
    /// `p` is on the inner side of both rays' planes with the normal.
    #[inline]
    fn distance(&self, p: Vec3) -> f32 {
        if let Some(normal) = self.normal
            && self.a.cross(p).dot(normal) >= 0.0
            && p.cross(self.b).dot(normal) >= 0.0
        {
            return p.dot(normal).abs();
        }
        ray_distance(self.a, p).min(ray_distance(self.b, p))
    }
}

/// The distance from `p` to the ray from the frame's origin along `direction`
/// (a unit vector).
#[inline]
fn ray_distance(direction: Vec3, p: Vec3) -> f32 {
    let along = p.dot(direction);
    if along > 0.0 { (p - direction * along).length() } else { p.length() }
}

/// No more than the distance from `p`, in the frame, to any facet through the
/// edges in a box of the picture, as [`Facet::distance`] works it out.
///
/// The facets lie in the pyramid from the eye through the box, and `p` is at
/// least as far from the pyramid as it is past any one of its four sides.
#[inline]
fn pyramid_bound(node: &Node, p: Vec3) -> f32 {
    let slopes = Vec4::new(node.high.x, node.low.x, node.high.y, node.low.y);
    let past = (Vec4::new(p.x, -p.x, p.y, -p.y) + Vec4::new(-p.z, p.z, -p.z, p.z) * slopes)
        .max(Vec4::ZERO);
    let squared = (past * past / (Vec4::ONE + slopes * slopes)).max_element();
    // A facet's distance is rounded with how far the point is from the eye.
    squared.sqrt() - 1e-5 * p.length()
}

/// A closed outline carried through space, as a cutter. See the module
/// documentation.
#[derive(Debug, Clone, PartialEq)]
pub struct Sweep {
    outline: EdgeTree,
    frame: Frame,
    projection: Projection,
    side: Side,
    cap: Option<f32>,
    /// One per edge, from the eye only.
    facets: Vec<Facet>,
}

/// The cap of a [`Sweep`], apart from it.
#[derive(Clone, Copy)]
pub(crate) struct Cap {
    depth: f32,
    frame: Frame,
}

impl Cap {
    /// How far `at` is short of the cap, in millimetres; negative past it.
    pub(crate) fn short_of(&self, at: Vec3) -> f32 {
        self.depth - self.frame.local(at).z
    }

    /// The least and the most of [`Cap::short_of`] in a box, from its middle
    /// and its half extent.
    pub(crate) fn range_over_box(&self, centre: Vec3, half: Vec3) -> (f32, f32) {
        let middle = self.short_of(centre);
        let along = (half * self.frame.axes[2]).abs().element_sum();
        (middle - along, middle + along)
    }
}

/// What a crossed brick keeps between voxels, reused from brick to brick.
#[derive(Default)]
pub(crate) struct Workspace {
    /// The edges that can be nearest to a voxel of the box being filled, and
    /// of each box round it, the largest first.
    near: [Vec<u32>; SIZES],
    /// Those of them that can lie between two voxels of the smallest box.
    between: Vec<u32>,
}

/// The brick being filled.
struct Filling<'a> {
    origin: IVec3,
    voxel_size: f32,
    /// Past which the distance is held.
    reach: f32,
    /// How far a voxel of a box is from the box's middle, as the distance to
    /// the surface sees it, for a box whose half extent is one: see
    /// [`Sweep::across`].
    across: f32,
    out: &'a mut [f32; VOXELS],
    between: &'a mut Vec<u32>,
}

/// What a box hands to the boxes it is halved into.
#[derive(Clone, Copy)]
struct Round<'a> {
    /// The edge a search in the tree begins with.
    near: u32,
    /// The edges that can be nearest to a voxel of the box, when they are no
    /// more than half of what the tree looked at for its middle
    /// ([`Nearest::asked`]).
    edges: Option<&'a [u32]>,
    /// The place the side of any voxel in the box can be told from by those
    /// edges, when it can.
    side: Option<Known>,
}

/// A place in the outline's plane, and whether it is inside the outline.
#[derive(Clone, Copy)]
struct Known {
    at: Vec2,
    inside: bool,
}

/// The voxels of a box of `side` voxels a side whose first is `first`.
fn voxels(first: IVec3, side: i32) -> impl Iterator<Item = IVec3> {
    (0..side).flat_map(move |z| {
        (0..side).flat_map(move |y| (0..side).map(move |x| first + IVec3::new(x, y, z)))
    })
}

impl Sweep {
    /// A sweep, or `None` when it would cut nothing sensible:
    ///
    /// * a point, the frame or the cap is not finite;
    /// * fewer than three points are left once a point that repeats the one
    ///   before it (or the first, at the end) is dropped;
    /// * every point lies on one line, which encloses nothing and would leave
    ///   everything but a crack.
    pub fn new(
        outline: &[Vec2],
        frame: Frame,
        projection: Projection,
        side: Side,
        cap: Option<f32>,
    ) -> Option<Self> {
        if outline.iter().any(|point| !point.is_finite()) || cap.is_some_and(|cap| !cap.is_finite())
        {
            return None;
        }
        // Built by `Frame::new` it is orthonormal already; this is for one
        // put together by hand.
        let frame = Frame::new(frame.origin, frame.axes)?;
        let mut points: Vec<Vec2> = Vec::with_capacity(outline.len());
        for &point in outline {
            if points.last() != Some(&point) {
                points.push(point);
            }
        }
        while points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        if points.len() < 3 {
            return None;
        }
        let start = points[0];
        let far = points
            .iter()
            .copied()
            .max_by(|a, b| a.distance_squared(start).total_cmp(&b.distance_squared(start)))?;
        let length = far.distance(start);
        let along = (far - start) / length;
        let breadth =
            points.iter().map(|point| along.perp_dot(*point - start).abs()).fold(0.0, f32::max);
        if breadth <= length * 1e-6 {
            return None;
        }
        let facets = match projection {
            Projection::Swept => Vec::new(),
            Projection::FromEye => edges(&points).map(|(a, b)| Facet::new(a, b)).collect(),
        };
        Some(Sweep { outline: EdgeTree::new(points), frame, projection, side, cap, facets })
    }

    /// The outline as kept: closed, no point repeating the one before it.
    pub fn outline(&self) -> &[Vec2] {
        self.outline.points()
    }

    pub fn frame(&self) -> Frame {
        self.frame
    }

    pub fn projection(&self) -> Projection {
        self.projection
    }

    pub fn side(&self) -> Side {
        self.side
    }

    pub fn cap(&self) -> Option<f32> {
        self.cap
    }

    /// The sweep without its cap, and how far short of the cap a place is,
    /// for what treats the two apart. The smaller of the two is the value.
    pub(crate) fn apart(&self) -> (Sweep, Option<Cap>) {
        let cap = self.cap.map(|depth| Cap { depth, frame: self.frame });
        (Sweep { cap: None, ..self.clone() }, cap)
    }

    /// The sweep sent through a mirror or a turn. Its value at `flip.point(p)`
    /// is this one's at `p`: even-odd does not care which way the outline
    /// winds, and the frame carries the rest.
    pub fn mirrored(&self, flip: Flip) -> Self {
        Sweep { frame: self.frame.mirrored(flip), ..self.clone() }
    }

    /// The signed distance at `at`, in millimetres, positive where material
    /// goes. See the module documentation.
    ///
    /// Worked out from every edge, one after another: it is what the brick
    /// fill is held to, and not what a cut or a shading asks.
    pub fn value(&self, at: Vec3) -> f32 {
        self.value_within(at, f32::INFINITY)
    }

    /// [`Sweep::value`] with the distance to the outline held to `reach`:
    /// what a brick is filled with. To the bit the value wherever the
    /// distance to the outline is less than `reach`.
    pub(crate) fn value_within(&self, at: Vec3, reach: f32) -> f32 {
        let p = self.frame.local(at);
        let nearest = match self.projection {
            Projection::Swept => {
                let q = p.truncate();
                edges(self.outline())
                    .fold(f32::INFINITY, |least, (a, b)| {
                        least.min(segment_distance_squared(q, a, b))
                    })
                    .sqrt()
            }
            Projection::FromEye => {
                self.facets.iter().fold(f32::INFINITY, |least, facet| least.min(facet.distance(p)))
            }
        };
        let inside = self.picture(p).is_some_and(|q| contains(self.outline(), q));
        self.combine(nearest.min(reach), inside, p.z)
    }

    /// Whether the sweep takes the material at `at`: [`Sweep::value`] above
    /// nothing, asked without the distance to the outline, which sizes the
    /// value and does not sign it. Half the work of the value, for a layer
    /// that asks it of every point it shades (issue 399). Off the outline it
    /// is the value's sign exactly; on it the value is nothing and this may
    /// say either.
    pub fn takes(&self, at: Vec3) -> bool {
        let p = self.frame.local(at);
        self.combine(1.0, self.inside(p), p.z) > 0.0
    }

    /// Which side of the outline a point at `p` in the frame is on.
    #[inline]
    fn inside(&self, p: Vec3) -> bool {
        self.picture(p).is_some_and(|q| self.outline.contains(q))
    }

    /// Where the even-odd test is made for a point at `p` in the frame:
    /// `None` behind the eye, which is outside.
    #[inline]
    fn picture(&self, p: Vec3) -> Option<Vec2> {
        match self.projection {
            Projection::Swept => Some(p.truncate()),
            Projection::FromEye => (p.z > 0.0).then(|| p.truncate() / p.z),
        }
    }

    /// The value from its parts: the distance to the outline, which side of
    /// it, and the depth.
    #[inline]
    fn combine(&self, nearest: f32, inside: bool, depth: f32) -> f32 {
        let value = self.shape(nearest, inside, depth);
        match self.cap {
            Some(cap) => value.min(cap - depth),
            None => value,
        }
    }

    /// [`Sweep::combine`] short of the cap.
    #[inline]
    fn shape(&self, nearest: f32, inside: bool, depth: f32) -> f32 {
        let region = if inside { nearest } else { -nearest };
        let value = match self.side {
            Side::Inside => region,
            Side::Outside => -region,
        };
        if self.projection == Projection::FromEye && self.side == Side::Outside {
            // Nothing behind the eye.
            value.min(depth)
        } else {
            value
        }
    }

    /// The facet of one edge, from the eye. Counted as [`EdgeTree::edge`]
    /// counts the edges.
    #[inline]
    fn facet(&self, index: u32) -> &Facet {
        #[cfg(test)]
        crate::outline::EDGES_READ.with(|read| read.set(read.get() + 1));
        &self.facets[index as usize]
    }

    /// The edge nearest to `p`, in the frame, and its distance squared when
    /// swept, plain from the eye; `cap` is a measure of the same kind, past
    /// which it does not matter. The search begins with the edge `near`.
    #[inline]
    fn nearest(&self, p: Vec3, near: u32, cap: f32) -> Nearest {
        match self.projection {
            Projection::Swept => self.outline.nearest_squared(p.truncate(), near, cap),
            Projection::FromEye => self.outline.nearest(
                near,
                cap,
                |node| pyramid_bound(node, p),
                |index| self.facet(index).distance(p),
            ),
        }
    }

    /// The edges no further than `limit` from `p`, in the frame, put in `out`:
    /// out of `from` when there is such a list, and otherwise from the tree,
    /// if they are no more than `most`.
    fn within(
        &self,
        p: Vec3,
        limit: f32,
        from: Option<&[u32]>,
        most: usize,
        out: &mut Vec<u32>,
    ) -> bool {
        if let Some(from) = from {
            out.clear();
            match self.projection {
                Projection::Swept => {
                    let q = p.truncate();
                    out.extend(from.iter().filter(|&&index| {
                        self.outline.edge_distance_squared(index, q) <= limit * limit
                    }));
                }
                Projection::FromEye => {
                    out.extend(from.iter().filter(|&&index| self.facet(index).distance(p) <= limit))
                }
            }
            return out.len() <= most;
        }
        match self.projection {
            Projection::Swept => self.outline.within_distance(p.truncate(), limit, most, out),
            Projection::FromEye => self.outline.within(
                limit,
                most,
                |node| pyramid_bound(node, p),
                |index| self.facet(index).distance(p),
                out,
            ),
        }
    }

    /// The measure of [`Sweep::nearest`] as a distance.
    #[inline]
    fn as_distance(&self, measure: f32) -> f32 {
        match self.projection {
            Projection::Swept => measure.sqrt(),
            Projection::FromEye => measure,
        }
    }

    /// What one cutter does to a box from its middle and its half extent,
    /// against a band in millimetres. Sound because the value changes by no
    /// more than the distance moved (the module documentation).
    pub(crate) fn classify_box(&self, centre: Vec3, half: Vec3, band: f32) -> Cut {
        let (least, most) = self.range_over_box(centre, half);
        if most <= -band {
            Cut::Keeps
        } else if least >= band {
            Cut::Removes
        } else {
            Cut::Crosses
        }
    }

    /// Bounds on the value over a box. From the eye, the value at the middle
    /// and the half diagonal. Swept, the shape's value moves no further than
    /// a point's place across the frame and the cap's no further than its
    /// depth, so each is bounded by its own reach, and the minimum of the
    /// two bounds bounds the minimum.
    fn range_over_box(&self, centre: Vec3, half: Vec3) -> (f32, f32) {
        let p = self.frame.local(centre);
        let nearest = self.as_distance(self.nearest(p, 0, f32::INFINITY).measure);
        let inside = self.inside(p);
        match self.projection {
            Projection::FromEye => {
                let middle = self.combine(nearest, inside, p.z);
                let reach = half.length();
                (middle - reach, middle + reach)
            }
            Projection::Swept => {
                let shape = self.shape(nearest, inside, p.z);
                let across = self.across(half);
                let (mut least, mut most) = (shape - across, shape + across);
                if let Some(cap) = self.cap {
                    let along = (half * self.frame.axes[2]).abs().element_sum();
                    least = least.min(cap - p.z - along);
                    most = most.min(cap - p.z + along);
                }
                (least, most)
            }
        }
    }

    /// How far a voxel of a box with half extent `half` can be from its
    /// middle, as the distance to the surface sees it: across the frame when
    /// swept, since depth does not move the swept distance, and in space from
    /// the eye.
    ///
    /// Across the frame it is the farthest corner with its depth taken out,
    /// the square root of `|half|^2` less the least square of a corner's
    /// depth; the corners come in opposite pairs, so four are tried.
    fn across(&self, half: Vec3) -> f32 {
        match self.projection {
            Projection::FromEye => half.length(),
            Projection::Swept => {
                let t = half * self.frame.axes[2];
                let least = [t.x + t.y + t.z, t.x + t.y - t.z, t.x - t.y + t.z, -t.x + t.y + t.z]
                    .into_iter()
                    .fold(f32::INFINITY, |least, depth| least.min(depth.abs()));
                (half.length_squared() - least * least).max(0.0).sqrt()
            }
        }
    }

    /// Every voxel of the brick at voxel `origin` filled with
    /// [`Sweep::value_within`] `reach`, to the bit, in the brick's order.
    pub(crate) fn fill_brick(
        &self,
        origin: IVec3,
        voxel_size: f32,
        reach: f32,
        out: &mut [f32; VOXELS],
        work: &mut Workspace,
    ) {
        let across = self.across(Vec3::ONE);
        let between = &mut work.between;
        let mut filling = Filling { origin, voxel_size, reach, across, out, between };
        let round = Round { near: 0, edges: None, side: None };
        self.fill_box(&mut filling, IVec3::ZERO, BRICK_DIM as i32, round, &mut work.near);
    }

    /// The part of [`Sweep::fill_brick`] in the box of `side` voxels a side
    /// whose first is `first`, inside the box `round`; `lists` has room for
    /// this box's edges and those of the boxes in it. The edge nearest to its
    /// middle, for the next search to begin with.
    fn fill_box(
        &self,
        filling: &mut Filling,
        first: IVec3,
        side: i32,
        round: Round,
        lists: &mut [Vec<u32>],
    ) -> u32 {
        let voxel_size = filling.voxel_size;
        let half = 0.5 * (side as f32 - 1.0) * voxel_size;
        let middle =
            self.frame.local((filling.origin + first).as_vec3() * voxel_size + Vec3::splat(half));
        // How far the distance can be from the middle's anywhere in the box.
        // Rounding of a place in the frame is far below half a voxel.
        let spread = half * filling.across + 0.5 * voxel_size;
        let Nearest { measure, edge, asked } = match round.edges {
            // An edge that is nearest to the middle and matters to a voxel
            // here is one of these.
            Some(edges) => {
                Nearest { measure: self.least_of(edges, middle), edge: round.near, asked: u32::MAX }
            }
            None => self.nearest(middle, round.near, f32::INFINITY),
        };
        let nearest = self.as_distance(measure);
        let inside = self.side_of(middle, round);
        if nearest > filling.reach + spread {
            // No edge within reach of any voxel here: one side throughout,
            // and saturated.
            self.fill_saturated(filling, first, side, inside);
            return edge;
        }
        // The nearest edge to any voxel here is this near the middle: the
        // voxel is no further from the middle's own than the first two, and
        // the middle from the voxel's no further than all three.
        let limit = nearest.min(filling.reach) + 2.0 * spread;
        let (near, lists) = lists.split_first_mut().expect("a list for every size of box");
        // Half of what was looked at, and not all of it: a search that has to
        // read every edge of a small outline far off looks at more than that
        // many, with its boxes, and the whole outline is no list to carry to
        // every voxel.
        let short = self.within(middle, limit, round.edges, asked as usize / 2, near);
        let disc = self.disc(middle, spread);
        let round = Round {
            near: edge,
            edges: short.then_some(near.as_slice()),
            side: disc.filter(|_| short).map(|(at, _)| Known { at, inside }),
        };
        if side as usize > CELL {
            let side = side / 2;
            let mut near = edge;
            for corner in voxels(IVec3::ZERO, 2) {
                let round = Round { near, ..round };
                near = self.fill_box(filling, first + corner * side, side, round, lists);
            }
            return edge;
        }
        // The side changes only across the outline, so a box it does not run
        // through is one side. In one it does, only the edges that can lie
        // between the middle and a voxel have a say.
        let one_side = (nearest > spread).then_some(inside);
        let round = match (one_side, round.edges, disc) {
            (None, Some(edges), Some((at, radius))) => {
                filling.between.clear();
                filling.between.extend(edges.iter().filter(|&&index| {
                    self.outline.edge_distance_squared(index, at) <= radius * radius
                }));
                round
            }
            _ => round,
        };
        // Past the reach an edge is as good as none, and a measure a little
        // more than the reach says so.
        let cap = match self.projection {
            Projection::Swept => filling.reach * filling.reach,
            Projection::FromEye => filling.reach,
        } * (1.0 + 1e-5);
        let mut near = edge;
        for local in voxels(first, side) {
            let at = (filling.origin + local).as_vec3() * voxel_size;
            let p = self.frame.local(at);
            let measure = match round.edges {
                Some(edges) => self.least_of(edges, p),
                None => {
                    let nearest = self.nearest(p, near, cap);
                    near = nearest.edge;
                    nearest.measure
                }
            };
            let inside = one_side.unwrap_or_else(|| {
                self.side_of(p, Round { edges: Some(filling.between), ..round })
            });
            let nearest = self.as_distance(measure).min(filling.reach);
            filling.out[brick_index(local.x as usize, local.y as usize, local.z as usize)] =
                self.combine(nearest, inside, p.z);
        }
        edge
    }

    /// Which side of the outline a point of the box `round` is on.
    #[inline]
    fn side_of(&self, p: Vec3, round: Round) -> bool {
        match (round.side, round.edges, self.picture(p)) {
            (Some(known), Some(edges), Some(q)) => {
                self.outline.contains_from(edges, known.at, known.inside, q)
            }
            _ => self.inside(p),
        }
    }

    /// The picture of every voxel no further than `spread` from `middle` is
    /// in the disc of this middle and radius, and so is every edge that can
    /// lie between two of them, with the outline's slack.
    ///
    /// `None` when an edge in the disc can be further from `middle` than
    /// twice the spread, which is as far as a box is sure to have listed them:
    /// close to the eye or behind it, and beside an outline so far across that
    /// its slack is as much as a box.
    fn disc(&self, middle: Vec3, spread: f32) -> Option<(Vec2, f32)> {
        let slack = self.outline.slack();
        match self.projection {
            Projection::Swept => (slack <= spread).then(|| (middle.truncate(), spread + slack)),
            Projection::FromEye => {
                if middle.z <= spread {
                    return None;
                }
                // With `q` the middle's picture, a voxel `d` away has its own
                // `(d.xy - q d.z) / z` from it, and `z` is at least the
                // middle's less the spread. An edge as far from `q` as the
                // radius has a place of its facet, level with the middle,
                // that many times the middle's depth away.
                let q = middle.truncate() / middle.z;
                let lean = (1.0 + q.length_squared()).sqrt();
                let radius = spread * lean / (middle.z - spread) + slack;
                (radius * middle.z <= 2.0 * spread).then_some((q, radius))
            }
        }
    }

    /// The least measure of a list of edges, all tried.
    #[inline]
    fn least_of(&self, edges: &[u32], p: Vec3) -> f32 {
        match self.projection {
            Projection::Swept => self.outline.least_squared(edges, p.truncate()),
            Projection::FromEye => edges
                .iter()
                .fold(f32::INFINITY, |least, &index| least.min(self.facet(index).distance(p))),
        }
    }

    /// A box no edge is within reach of, all of it on one side.
    fn fill_saturated(&self, filling: &mut Filling, first: IVec3, side: i32, inside: bool) {
        let by_depth = self.cap.is_some()
            || (self.projection == Projection::FromEye && self.side == Side::Outside);
        if by_depth {
            for local in voxels(first, side) {
                let at = (filling.origin + local).as_vec3() * filling.voxel_size;
                let depth = self.frame.local(at).z;
                filling.out[brick_index(local.x as usize, local.y as usize, local.z as usize)] =
                    self.combine(filling.reach, inside, depth);
            }
            return;
        }
        let value = self.combine(filling.reach, inside, 0.0);
        for z in first.z..first.z + side {
            for y in first.y..first.y + side {
                let start = brick_index(first.x as usize, y as usize, z as usize);
                filling.out[start..start + side as usize].fill(value);
            }
        }
    }
}

/// What a cut takes away: the region a convex set of planes agrees on, or a
/// sweep.
#[derive(Debug, Clone, PartialEq)]
pub enum Cutter {
    /// The intersection of the planes' positive sides, as
    /// [`Volume::clip_convex`] takes it.
    Planes(Vec<ClipPlane>),
    Sweep(Sweep),
}

impl Cutter {
    /// A set of no planes, which takes nothing (see [`Volume::clip_convex`]).
    /// A sweep is never empty.
    pub fn is_empty(&self) -> bool {
        matches!(self, Cutter::Planes(planes) if planes.is_empty())
    }

    /// The cutter sent through a mirror or a turn.
    pub fn mirrored(&self, flip: Flip) -> Self {
        match self {
            Cutter::Planes(planes) => {
                Cutter::Planes(planes.iter().map(|plane| plane.mirrored(flip)).collect())
            }
            Cutter::Sweep(sweep) => Cutter::Sweep(sweep.mirrored(flip)),
        }
    }

    /// Whether the cutter can change anything in a box, from its middle and
    /// half extent, against a band in millimetres. False only when every
    /// brick in the box would be kept.
    pub(crate) fn reaches(&self, centre: Vec3, half: Vec3, band: f32) -> bool {
        match self {
            // Wholly behind any one plane by the band: kept throughout.
            Cutter::Planes(planes) => {
                planes.iter().all(|plane| plane.range_over_box(centre, half).1 > -band)
            }
            Cutter::Sweep(sweep) => sweep.classify_box(centre, half, band) != Cut::Keeps,
        }
    }
}

/// The cut's reach in millimetres: past it, a voxel saturates whatever is
/// written there (`OUTSIDE` is three voxels, and this is four).
pub(crate) fn cut_reach(voxel_size: f32) -> f32 {
    NARROW_BAND * voxel_size + voxel_size
}

impl Volume {
    /// Cut away what one cutter takes: [`Volume::clip_convex`] for planes,
    /// [`Volume::clip_sweep`] for a sweep.
    pub fn clip_cutter(&mut self, cutter: &Cutter) -> ClipCounts {
        self.clip_cutter_telling(cutter, None)
    }

    /// [`Volume::clip_cutter`], left where it is when it is stopped.
    pub(crate) fn clip_cutter_telling(&mut self, cutter: &Cutter, told: Told<'_>) -> ClipCounts {
        match cutter {
            Cutter::Planes(planes) => self.clip_convex_telling(planes, told),
            Cutter::Sweep(sweep) => {
                self.with_mask_lifted(|volume, mask| volume.clip_sweep_masked(sweep, mask, told))
            }
        }
    }

    /// Cut away where a sweep's value is positive, in the same way and under
    /// the same mask as [`Volume::clip_convex`]: a brick wholly taken is
    /// dropped, one wholly kept is not touched, and only a crossed one is made
    /// dense. Bracket it in [`Volume::begin_stroke`] and
    /// [`Volume::end_stroke`] to make it undoable.
    pub fn clip_sweep(&mut self, sweep: &Sweep) -> ClipCounts {
        self.with_mask_lifted(|volume, mask| volume.clip_sweep_masked(sweep, mask, None))
    }

    fn clip_sweep_masked(
        &mut self,
        sweep: &Sweep,
        mask: Option<&MaskField>,
        told: Told<'_>,
    ) -> ClipCounts {
        let _visiting = tally::during(Part::Visiting(Grid::Field));
        let voxel_size = self.voxel_size();
        let band = NARROW_BAND * voxel_size;
        let reach = cut_reach(voxel_size);
        let half = Vec3::splat(0.5 * (BRICK_DIM as f32 * voxel_size - voxel_size));

        let coords: Vec<BrickCoord> = self.brick_coords().collect();
        let verdicts: Vec<Cut> = coords
            .par_iter()
            .map(|coord| {
                sweep.classify_box(coord.origin().as_vec3() * voxel_size + half, half, band)
            })
            .collect();

        let mut counts = ClipCounts::default();
        let mut crossing: Vec<BrickCoord> = Vec::new();
        for (coord, mut verdict) in coords.into_iter().zip(verdicts) {
            counts.classified += 1;
            // As the convex cut: a drop cannot be done by halves, so a brick
            // the mask has anything to say about is resolved voxel by voxel.
            if verdict == Cut::Removes
                && mask.is_some_and(|mask| mask.protection_fill(coord) != Some(UNMASKED))
            {
                verdict = Cut::Crosses;
            }
            match verdict {
                Cut::Removes => {
                    if self.remove_brick_recording(coord) {
                        counts.changed += 1;
                        counts.removed += 1;
                    }
                }
                Cut::Keeps => {}
                Cut::Crosses => {
                    // Absent already reads as OUTSIDE.
                    if self.brick(coord).is_some() {
                        crossing.push(coord);
                    }
                }
            }
        }

        // What takes the time is the bricks crossed, so they are what is told.
        let shared = Shared::of(told, crossing.len());
        for chunk in crossing.chunks(CHUNK) {
            let volume = &*self;
            let done: Vec<Crossed> = chunk
                .par_iter()
                .map_init(
                    || (Workspace::default(), Box::new([0.0; VOXELS])),
                    |(work, values), &coord| {
                        if Shared::takes_the_next(&shared) {
                            volume.cut_brick(sweep, coord, mask, reach, values, work)
                        } else {
                            Crossed::Left
                        }
                    },
                )
                .collect();
            for (&coord, crossed) in chunk.iter().zip(done) {
                match crossed {
                    Crossed::Left => counts.crossed += 1,
                    Crossed::Spared => counts.spared_by_mask += 1,
                    Crossed::Cut(brick, altered) => {
                        self.put_altered_recording(coord, brick, altered);
                        counts.crossed += 1;
                        counts.changed += 1;
                    }
                }
            }
        }

        counts
    }

    /// What a sweep makes of one crossed brick. Nothing is written here, so
    /// that a chunk of them is done at once.
    fn cut_brick(
        &self,
        sweep: &Sweep,
        coord: BrickCoord,
        mask: Option<&MaskField>,
        reach: f32,
        values: &mut [f32; VOXELS],
        work: &mut Workspace,
    ) -> Crossed {
        let Some(present) = self.brick(coord) else {
            return Crossed::Left;
        };
        let voxel_size = self.voxel_size();
        sweep.fill_brick(coord.origin(), voxel_size, reach, values, work);
        let freedom = Freedom::resolve(mask, coord);
        let uniform = freedom.uniform();
        // Fully protected, it is left where it is, and counted as spared only
        // when the cut would have moved a voxel.
        let protected = uniform.is_some_and(|free| free <= 0.0);
        let mut brick = present.clone();
        let mut moved = false;
        for (slot, (voxel, value)) in brick.make_dense().iter_mut().zip(values.iter()).enumerate() {
            let free = match uniform {
                Some(_) if protected => 1.0,
                Some(free) => free,
                None => freedom.at(slot),
            };
            let cut = cut_voxel(*voxel, value / voxel_size, free);
            moved |= cut != *voxel;
            *voxel = cut;
        }
        match (moved, protected) {
            (false, _) => Crossed::Left,
            (true, true) => Crossed::Spared,
            (true, false) => {
                let brick = settled(brick);
                let altered = Altered::of_field(coord, Some(present), brick.as_ref());
                Crossed::Cut(brick, altered)
            }
        }
    }
}

/// What came of a brick the sweep crosses.
enum Crossed {
    /// No voxel of it moves: the outline passes it by, or what goes there had
    /// gone. It cost a fill, and is neither recorded for undo nor remeshed.
    Left,
    /// One would have, and the mask covers it all.
    Spared,
    /// What it is now, `None` when nothing is left of it, and what of it
    /// that changes.
    Cut(Option<Brick>, Altered),
}

#[cfg(test)]
mod tests;
