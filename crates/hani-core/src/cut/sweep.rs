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
//! Stage K1 of `docs/SKETCH.md` (issue 386). The application does not build
//! one yet; stage K2 is the sketch that will.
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
//! A voxel measures only the segments within reach of its block, not all of
//! them: a crossed brick keeps the segments within reach of it, and each
//! block of eight voxels a side keeps the ones within reach of the block. So
//! a voxel's cost grows with how densely the outline runs where it passes the
//! block, not with how many segments it has elsewhere; an outline of a
//! thousand points packed into a few millimetres still costs a thousand
//! there. The even-odd test is split the same way: a segment far from the
//! block crosses a voxel's ray exactly when its height straddles the
//! voxel's, and which side of the block it lies on is known once for the
//! block, so those are counted by a binary search in their sorted heights and
//! only the near ones are tested. A block no segment reaches is wholly one
//! side and saturated, and is written without measuring anything. What does
//! grow with the count is the work of a crossed brick and of a block before
//! its voxels, a pass over the segments to keep the near ones.
//! `docs/PERFORMANCE.md` has the timings.
//!
//! What is written is **the value itself, to the bit**, wherever it is less
//! than the reach in size: `the_brick_fill_is_the_value_to_the_bit` holds the
//! fast path to [`Sweep::value`] for random outlines, frames and bricks.
//! Beyond the reach it is the reach, with the value's sign, and the cut and
//! the mask both saturate there.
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
//! * **Bricks that reach the eye's plane** test every segment for the
//!   even-odd rule, since a picture of their box is not bounded there. A cut
//!   from an eye inside the model pays that in the few bricks round it.

use glam::{IVec3, Vec2, Vec3};
use rayon::prelude::*;

use crate::brick::{BRICK_DIM, Brick, BrickCoord, NARROW_BAND, OUTSIDE, brick_index};
use crate::brush::Flip;
use crate::clip::{ClipCounts, ClipPlane, Cut, cut_voxel};
use crate::mask::{MaskField, UNMASKED};
use crate::outline::{contains, crosses, edges, segment_distance_squared};
use crate::tally::{self, Grid, Part};
use crate::volume::{Freedom, Volume};

/// Voxels in a brick.
const VOXELS: usize = BRICK_DIM * BRICK_DIM * BRICK_DIM;

/// Voxels along a side of the blocks a crossed brick is measured in.
const BLOCK: usize = 8;

/// Crossed bricks measured at once before they are written: enough to keep
/// every core busy, and 8 MB of values at the most.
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

/// A closed outline carried through space, as a cutter. See the module
/// documentation.
#[derive(Debug, Clone, PartialEq)]
pub struct Sweep {
    outline: Vec<Vec2>,
    frame: Frame,
    projection: Projection,
    side: Side,
    cap: Option<f32>,
    /// One per edge, from the eye only.
    facets: Vec<Facet>,
    /// The largest size of a coordinate of the outline: the scale the
    /// even-odd split's margin is taken against.
    extent: f32,
}

/// The circle in the even-odd test's plane that holds the picture of a box.
struct Disc {
    centre: Vec2,
    radius: f32,
}

/// What a crossed brick keeps between voxels, reused from brick to brick.
#[derive(Default)]
pub(crate) struct Workspace {
    /// Segments within reach of the brick, and of the block.
    near: Vec<u32>,
    block_near: Vec<u32>,
    /// Segments the even-odd test has to try at every voxel of the brick and
    /// of the block; the heights of the ends of the ones wholly to the right.
    candidates: Vec<u32>,
    right: Vec<f32>,
    block_candidates: Vec<u32>,
    block_right: Vec<f32>,
}

/// How many of `sorted` are above `y`, as the even-odd test counts.
#[inline]
fn above(sorted: &[f32], y: f32) -> usize {
    sorted.len() - sorted.partition_point(|&height| height <= y)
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
        let extent = points.iter().fold(0.0f32, |most, point| most.max(point.abs().max_element()));
        let facets = match projection {
            Projection::Swept => Vec::new(),
            Projection::FromEye => edges(&points).map(|(a, b)| Facet::new(a, b)).collect(),
        };
        Some(Sweep { outline: points, frame, projection, side, cap, facets, extent })
    }

    /// The outline as kept: closed, no point repeating the one before it.
    pub fn outline(&self) -> &[Vec2] {
        &self.outline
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

    /// The sweep sent through a mirror or a turn. Its value at `flip.point(p)`
    /// is this one's at `p`: even-odd does not care which way the outline
    /// winds, and the frame carries the rest.
    pub fn mirrored(&self, flip: Flip) -> Self {
        Sweep { frame: self.frame.mirrored(flip), ..self.clone() }
    }

    /// The signed distance at `at`, in millimetres, positive where material
    /// goes. See the module documentation.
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
                edges(&self.outline)
                    .fold(f32::INFINITY, |least, (a, b)| {
                        least.min(segment_distance_squared(q, a, b))
                    })
                    .sqrt()
            }
            Projection::FromEye => {
                self.facets.iter().fold(f32::INFINITY, |least, facet| least.min(facet.distance(p)))
            }
        };
        let inside = self.picture(p).is_some_and(|q| contains(&self.outline, q));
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
        // Past the outline's extent the even-odd count is nought, and the
        // count is the cost.
        let inside = self
            .picture(p)
            .is_some_and(|q| q.abs().max_element() <= self.extent && contains(&self.outline, q));
        self.combine(1.0, inside, p.z) > 0.0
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

    #[inline]
    fn edge(&self, index: u32) -> (Vec2, Vec2) {
        let index = index as usize;
        (self.outline[index], self.outline[(index + 1) % self.outline.len()])
    }

    /// The distance from `p`, in the frame, to one segment's part of the
    /// surface: its swept band, or its facet.
    #[inline]
    fn edge_distance(&self, index: u32, p: Vec3) -> f32 {
        match self.projection {
            Projection::Swept => {
                let (a, b) = self.edge(index);
                segment_distance_squared(p.truncate(), a, b).sqrt()
            }
            Projection::FromEye => self.facets[index as usize].distance(p),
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
        match self.projection {
            Projection::FromEye => {
                let middle = self.value(centre);
                let reach = half.length();
                (middle - reach, middle + reach)
            }
            Projection::Swept => {
                let p = self.frame.local(centre);
                let q = p.truncate();
                let nearest = edges(&self.outline)
                    .fold(f32::INFINITY, |least, (a, b)| {
                        least.min(segment_distance_squared(q, a, b))
                    })
                    .sqrt();
                let shape = self.shape(nearest, contains(&self.outline, q), p.z);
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

    /// The circle in the even-odd test's plane that holds every voxel of a
    /// box, or `None` from the eye when the box comes within half a voxel of
    /// the eye's plane, where its picture is not bounded.
    fn disc_of_box(&self, centre: Vec3, half: Vec3, voxel_size: f32) -> Option<Disc> {
        match self.projection {
            Projection::Swept => Some(Disc {
                centre: self.frame.local(centre).truncate(),
                radius: self.across(half),
            }),
            Projection::FromEye => {
                // A box wholly in front of the eye has the hull of its
                // corners' pictures for its picture.
                let mut pictures = [Vec2::ZERO; 8];
                for (index, picture) in pictures.iter_mut().enumerate() {
                    let sign = |bit: usize| if index & bit == 0 { -1.0 } else { 1.0 };
                    let corner = centre + half * Vec3::new(sign(1), sign(2), sign(4));
                    let p = self.frame.local(corner);
                    if p.z <= 0.5 * voxel_size {
                        return None;
                    }
                    *picture = p.truncate() / p.z;
                }
                let middle = pictures.iter().copied().sum::<Vec2>() / 8.0;
                let radius =
                    pictures.iter().map(|picture| picture.distance(middle)).fold(0.0, f32::max);
                Some(Disc { centre: middle, radius })
            }
        }
    }

    /// Split segments for the even-odd test over a disc: the ones near it go
    /// in `candidates` to be tried at every voxel; of the rest, the ends'
    /// heights of those to the right go in `right`, sorted, and those to the
    /// left are dropped.
    ///
    /// A segment that keeps clear of the disc by the margin crosses a voxel's
    /// ray exactly when its heights straddle the voxel's and it lies to the
    /// right: the part of it level with the disc cannot pass from one side to
    /// the other without crossing the disc. Which side, is read where it is
    /// nearest the disc's height. A segment whose heights do not reach the
    /// disc's straddles no voxel, and its two ends count the same for every
    /// voxel, whichever list it lands in.
    fn split(
        &self,
        disc: &Disc,
        among: impl Iterator<Item = u32>,
        candidates: &mut Vec<u32>,
        right: &mut Vec<f32>,
    ) {
        candidates.clear();
        right.clear();
        // Far above any rounding of a picture or of the crossing's place,
        // which are some units in the seventh figure.
        let margin = 1e-4 * (1.0 + disc.centre.abs().max_element() + disc.radius + self.extent);
        for index in among {
            let (a, b) = self.edge(index);
            if segment_distance_squared(disc.centre, a, b).sqrt() <= disc.radius + margin {
                candidates.push(index);
                continue;
            }
            if a.y == b.y {
                continue;
            }
            let y = disc.centre.y.clamp(a.y.min(b.y), a.y.max(b.y));
            let x = a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x);
            if x > disc.centre.x {
                right.push(a.y);
                right.push(b.y);
            }
        }
        right.sort_unstable_by(f32::total_cmp);
    }

    /// Whether a voxel at `p` in the frame is inside, by the split the brick
    /// and the block made, or by every segment when there is none.
    #[inline]
    fn inside_by(&self, p: Vec3, split: Option<(&[u32], &[f32], &[f32])>) -> bool {
        let Some(q) = self.picture(p) else {
            return false;
        };
        let Some((candidates, right, more_right)) = split else {
            return contains(&self.outline, q);
        };
        let mut odd = (above(right, q.y) + above(more_right, q.y)) % 2 == 1;
        for &index in candidates {
            let (a, b) = self.edge(index);
            odd ^= crosses(a, b, q);
        }
        odd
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
        // Rounding of a place in the frame is far below this; it keeps a
        // segment at the edge of reach from being dropped by it.
        let slack = 0.5 * voxel_size;
        let half = Vec3::splat(0.5 * (BRICK_DIM as f32 - 1.0) * voxel_size);
        let centre = origin.as_vec3() * voxel_size + half;
        let middle = self.frame.local(centre);
        let limit = reach + self.across(half) + slack;
        work.near.clear();
        for index in 0..self.outline.len() as u32 {
            if self.edge_distance(index, middle) <= limit {
                work.near.push(index);
            }
        }
        let brick_disc = self.disc_of_box(centre, half, voxel_size);
        if let Some(disc) = &brick_disc {
            self.split(disc, 0..self.outline.len() as u32, &mut work.candidates, &mut work.right);
        }

        let block_half = Vec3::splat(0.5 * (BLOCK as f32 - 1.0) * voxel_size);
        let block_limit = reach + self.across(block_half) + slack;
        let blocks = (BRICK_DIM / BLOCK) as i32;
        for bz in 0..blocks {
            for by in 0..blocks {
                for bx in 0..blocks {
                    let first = IVec3::new(bx, by, bz) * BLOCK as i32;
                    let block_centre = (origin + first).as_vec3() * voxel_size + block_half;
                    let block_middle = self.frame.local(block_centre);
                    work.block_near.clear();
                    for &index in &work.near {
                        if self.edge_distance(index, block_middle) <= block_limit {
                            work.block_near.push(index);
                        }
                    }
                    let brick_split = brick_disc
                        .as_ref()
                        .map(|_| (work.candidates.as_slice(), work.right.as_slice(), &[][..]));
                    let voxels = (0..BLOCK as i32).flat_map(|z| {
                        (0..BLOCK as i32)
                            .flat_map(move |y| (0..BLOCK as i32).map(move |x| IVec3::new(x, y, z)))
                    });

                    if work.block_near.is_empty() {
                        // No segment within reach of any voxel here: one side
                        // throughout, and saturated.
                        let at = (origin + first).as_vec3() * voxel_size;
                        let inside = self.inside_by(self.frame.local(at), brick_split);
                        for offset in voxels {
                            let local = first + offset;
                            let at = (origin + local).as_vec3() * voxel_size;
                            let depth = self.frame.local(at).z;
                            out[brick_index(
                                local.x as usize,
                                local.y as usize,
                                local.z as usize,
                            )] = self.combine(reach, inside, depth);
                        }
                        continue;
                    }

                    let block_split =
                        match (&brick_disc, self.disc_of_box(block_centre, block_half, voxel_size))
                        {
                            (Some(_), Some(disc)) => {
                                self.split(
                                    &disc,
                                    work.candidates.iter().copied(),
                                    &mut work.block_candidates,
                                    &mut work.block_right,
                                );
                                Some((
                                    work.block_candidates.as_slice(),
                                    work.right.as_slice(),
                                    work.block_right.as_slice(),
                                ))
                            }
                            _ => brick_split,
                        };
                    for offset in voxels {
                        let local = first + offset;
                        let at = (origin + local).as_vec3() * voxel_size;
                        let p = self.frame.local(at);
                        let nearest =
                            work.block_near.iter().fold(f32::INFINITY, |least, &index| {
                                least.min(self.edge_distance_squared_or_not(index, p))
                            });
                        let nearest = self.finish_distance(nearest);
                        let inside = self.inside_by(p, block_split);
                        out[brick_index(local.x as usize, local.y as usize, local.z as usize)] =
                            self.combine(nearest.min(reach), inside, p.z);
                    }
                }
            }
        }
    }

    /// One segment's distance as the minimum is taken over it: squared for
    /// the swept band, whose root is taken once after, as
    /// [`Sweep::value_within`] does; plain for a facet.
    #[inline]
    fn edge_distance_squared_or_not(&self, index: u32, p: Vec3) -> f32 {
        match self.projection {
            Projection::Swept => {
                let (a, b) = self.edge(index);
                segment_distance_squared(p.truncate(), a, b)
            }
            Projection::FromEye => self.facets[index as usize].distance(p),
        }
    }

    /// The minimum of [`Sweep::edge_distance_squared_or_not`] as a distance.
    #[inline]
    fn finish_distance(&self, least: f32) -> f32 {
        match self.projection {
            Projection::Swept => least.sqrt(),
            Projection::FromEye => least,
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
        match cutter {
            Cutter::Planes(planes) => self.clip_convex(planes),
            Cutter::Sweep(sweep) => self.clip_sweep(sweep),
        }
    }

    /// Cut away where a sweep's value is positive, in the same way and under
    /// the same mask as [`Volume::clip_convex`]: a brick wholly taken is
    /// dropped, one wholly kept is not touched, and only a crossed one is made
    /// dense. Bracket it in [`Volume::begin_stroke`] and
    /// [`Volume::end_stroke`] to make it undoable.
    pub fn clip_sweep(&mut self, sweep: &Sweep) -> ClipCounts {
        self.with_mask_lifted(|volume, mask| volume.clip_sweep_masked(sweep, mask))
    }

    fn clip_sweep_masked(&mut self, sweep: &Sweep, mask: Option<&MaskField>) -> ClipCounts {
        let _visiting = tally::during(Part::Visiting(Grid::Field));
        let voxel_size = self.voxel_size();
        let band = NARROW_BAND * voxel_size;
        let reach = cut_reach(voxel_size);
        let half = Vec3::splat(0.5 * (BRICK_DIM as f32 * voxel_size - voxel_size));

        let coords: Vec<BrickCoord> = self.brick_coords().collect();
        // A long outline costs each brick's middle a pass over every segment,
        // so these are worked out on every core.
        let verdicts: Vec<Cut> = coords
            .par_iter()
            .map(|coord| {
                sweep.classify_box(coord.origin().as_vec3() * voxel_size + half, half, band)
            })
            .collect();

        let mut counts = ClipCounts::default();
        let mut touched: Vec<BrickCoord> = Vec::new();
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
                    self.remove_brick_recording(coord);
                    counts.changed += 1;
                    counts.removed += 1;
                    touched.push(coord);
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

        for chunk in crossing.chunks(CHUNK) {
            let filled: Vec<Box<[f32; VOXELS]>> = chunk
                .par_iter()
                .map_init(Workspace::default, |work, coord| {
                    let mut values = Box::new([0.0; VOXELS]);
                    sweep.fill_brick(coord.origin(), voxel_size, reach, &mut values, work);
                    values
                })
                .collect();
            for (&coord, values) in chunk.iter().zip(filled) {
                let Some(present) = self.brick(coord) else {
                    continue;
                };
                let freedom = Freedom::resolve(mask, coord);
                let uniform = freedom.uniform();
                if uniform.is_some_and(|free| free <= 0.0) {
                    // Fully protected: left where it is, and counted as
                    // spared only when the cut would have moved a voxel.
                    let moved = (0..BRICK_DIM).any(|z| {
                        (0..BRICK_DIM).any(|y| {
                            (0..BRICK_DIM).any(|x| {
                                let old = present.get(x, y, z);
                                let slot = brick_index(x, y, z);
                                cut_voxel(old, values[slot] / voxel_size, 1.0) != old
                            })
                        })
                    });
                    if moved {
                        counts.spared_by_mask += 1;
                    }
                    continue;
                }
                self.record_for_undo(coord);
                let Some(mut brick) = self.take_brick(coord) else {
                    continue;
                };
                counts.crossed += 1;
                let data = brick.make_dense();
                for slot in 0..VOXELS {
                    let free = match uniform {
                        Some(free) => free,
                        None => freedom.at(slot),
                    };
                    data[slot] = cut_voxel(data[slot], values[slot] / voxel_size, free);
                }
                match brick.is_collapsible() {
                    Some(value) if value >= OUTSIDE => {}
                    Some(value) => self.insert_brick(coord, Brick::Uniform(value)),
                    None => self.insert_brick(coord, brick),
                }
                counts.changed += 1;
                touched.push(coord);
            }
        }

        for coord in touched {
            self.mark_dirty_voxel_range(coord.origin(), coord.max_voxel());
        }
        counts
    }
}

#[cfg(test)]
mod tests;
