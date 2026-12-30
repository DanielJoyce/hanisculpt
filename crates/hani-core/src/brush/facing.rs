// SPDX-License-Identifier: AGPL-3.0-only

//! Which way the surface faces, against the way a brush is pressed on it:
//! the one place that says what of the model a stamp of paint is on.
//!
//! A stamp's reach is a distance across the surface (`stroke::Sweep`), and
//! takes everything a radius above and below it. On a form thinner than the
//! brush, an ear or a cloak or a leaf, that is the far side as well, and
//! until issue 648 the far side was painted.
//!
//! Two questions, and two ramps, because side on is where they part:
//!
//! - [`Side::takes`]: how much of what a stamp lays goes on a voxel. **All**
//!   of it down to side on, a right angle from the way the stamp is pressed,
//!   and **none** from [`TURNED_AWAY`] on. The side of a cube beside an edge,
//!   the rim of a wall and the wall of a groove are side on to a stamp on the
//!   flat beside them, and are painted by it.
//! - [`speaks`]: how much a voxel counts where a stamp asks what is under
//!   it. None of it side on, all of it from about seventy degrees up. Smooth
//!   reads its mean by it, and a decal fades by it.
//!
//! No line is drawn by either: both are ramps in the cosine of the angle.
//!
//! The way a surface faces does not say all there is: a ridge's far flank is
//! turned away and in plain sight, and the back of a fold may lean toward the
//! stamp. What lays by a brush's reach asks `behind::takes` (`brush/behind.rs`),
//! which asks this first.

use contracts::*;
use glam::{IVec3, Vec3};
use rustc_hash::FxHashMap;

use crate::brick::{BRICK_DIM, Brick, BrickCoord, OUTSIDE};
use crate::brush::{Flip, Stamp};
use crate::volume::Volume;

/// The cosine of the angle from which a surface takes nothing: about 96
/// degrees from the way the stamp is pressed. The paint fades out from side
/// on to here, over a tenth of the radius of a round form.
///
/// Measured in issue 648 on a 2 mm ball under a 6 mm stamp, half a
/// millimetre a voxel: of the 609 voxels of its far half, a fade that ended
/// at -0.3 (107 degrees) still changed 116 and this one changes none. The
/// side of a cube, a groove, and a ridge with flanks of 30 and 45 degrees
/// pressed on one of them took the same paint by either as with no rule.
const TURNED_AWAY: f32 = -0.1;

/// The shortest slope of the field that says a way out by itself. On a true
/// distance a slope is one long. In the middle of a wall a voxel or so thick
/// it is nearly nothing, and which way it points is rounding.
pub(super) const A_SLOPE: f32 = 0.5;

/// How near side on, by the slope along a way, rounding may say either: a slope is
/// no longer than six, and rounded to some 1e-6 of that.
const NEXT_TO: f32 = 1e-3;

/// How many lines are let down along each side of the footprint
/// ([`on_its_side`]): 9, of which the 69 inside the brush's circle are asked.
const LINES: i32 = 9;

/// The side of the model a stamp is on, by the two ways it faces: a surface
/// is on it that either of them faces ([`Side::takes`]).
///
/// Neither does alone. By the point, a dab on the flank of a rivet leaves the
/// far flank bare, in plain sight. By the footprint, a stroke along the rim
/// of a wall leaves a face of it bare: both faces are side on to the rim, a
/// tilt of six degrees takes all of the paint off one, and the lines let down
/// on a rounded edge tilt the mean by as much. Measured in the review of pull
/// request 699: at 34 of 378 places across the rims of walls of 3 to 16
/// voxels the face nearer the stroke had under half its paint, and by the two
/// ways at none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Side {
    /// The way of the surface at the point the stamp is pressed on.
    point: Vec3,
    /// The way of the surface under the whole footprint ([`on_its_side`]),
    /// and the point's own until that is asked.
    footprint: Vec3,
}

impl Side {
    pub(crate) fn at(normal: Vec3) -> Self {
        Self { point: normal, footprint: normal }
    }

    /// The side as a symmetry's copy sees it.
    pub(crate) fn turned(self, flip: Flip) -> Self {
        Self { point: flip.direction(self.point), footprint: flip.direction(self.footprint) }
    }

    /// The side a sweep between two stamps is on.
    pub(crate) fn and(self, other: Self) -> Self {
        Self {
            point: between(self.point, other.point),
            footprint: between(self.footprint, other.footprint),
        }
    }

    /// How much of what a stamp on this side lays a voxel takes, 0..=1, by
    /// the `slope` of the field there: the most that either way gives
    /// ([`takes`]).
    #[inline]
    pub(crate) fn takes(&self, slope: Vec3) -> f32 {
        let by_footprint = takes(slope, self.footprint);
        if by_footprint >= 1.0 { by_footprint } else { by_footprint.max(takes(slope, self.point)) }
    }

    /// Whether that is all of it: said without a length for all but those next to
    /// side on.
    #[inline]
    pub(crate) fn takes_all_of(&self, slope: Vec3) -> bool {
        let most = slope.dot(self.footprint).max(slope.dot(self.point));
        most >= 0.0 || (most > -NEXT_TO || most.is_nan()) && self.takes(slope) >= 1.0
    }

    /// Whether it is so of every slope in the box from `lo` to `hi`: only for
    /// speed, so not of one next to side on.
    #[inline]
    pub(crate) fn takes_all(&self, lo: Vec3, hi: Vec3) -> bool {
        let least = |way: Vec3| (lo * way).min(hi * way).element_sum();
        least(self.footprint) > NEXT_TO || least(self.point) > NEXT_TO
    }

    /// How much a surface of this `slope`, so long, is turned right about from the
    /// ground under the footprint, 0..=1 ([`ABOUT`]).
    #[inline]
    pub(crate) fn opposed(&self, slope: Vec3, length: f32) -> f32 {
        let cosine = slope.dot(self.footprint) / length.max(A_SLOPE);
        ((-cosine - ABOUT.0) / (ABOUT.1 - ABOUT.0)).clamp(0.0, 1.0)
    }

    /// Whether a surface of this `slope` is more than 60 degrees from either way
    /// of this side. Of two that are back to back, within 60 degrees or so, and
    /// neither turned right about, one always is (arithmetic, of flat forms: across
    /// a bent one back to back is taken a little wider, `BENT` of `behind.rs`).
    #[inline]
    pub(crate) fn aslant(&self, slope: Vec3) -> bool {
        slope.dot(self.footprint).min(slope.dot(self.point)) < 0.5 * slope.length()
    }

    /// The way the surface under the whole footprint faces.
    pub(crate) fn way(self) -> Vec3 {
        self.footprint
    }

    /// Its two ways, each of length one or nought.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn ways(self) -> [Vec3; 2] {
        [self.point, self.footprint].map(Vec3::normalize_or_zero)
    }
}

/// Half way between two ways, of length one, or nought where they are
/// opposite.
pub(crate) fn between(one: Vec3, other: Vec3) -> Vec3 {
    (one.normalize_or_zero() + other.normalize_or_zero()).normalize_or_zero()
}

/// `stamp`, a brush of `radius` set down on `volume`, with the way its side of
/// the model faces under the whole footprint worked out, beside the way at the
/// one point under its middle. Asked once a stamp, before its mirrors, by all
/// that lays by a brush's reach.
///
/// Dabbed on the flank of a rivet or a wart, the slope at the point is that
/// of the flank, and the far flank, in plain sight beside it, is turned away
/// from it. The surface under the brush as a whole is the ground the rivet
/// stands on.
///
/// **It is the surface in sight from the side the stamp is pressed on**: from
/// a radius above the stamp, lines a little apart are let down on to the
/// model square to its surface there, and the mean is of where each first
/// lands. So the back of a ball or of a wall is never in it, however large
/// the brush. As many lines are asked of a large brush as of a small one.
///
/// Measured in the review of pull request 699: a half ball of 4 voxels on a
/// flat, under a stamp of 12 pressed on its flank, takes the paint it took
/// before there was a rule. By the slope at the point its far flank took
/// none.
pub(crate) fn on_its_side(volume: &Volume, stamp: &Stamp, radius: f32) -> Stamp {
    let up = stamp.surface.point.normalize_or_zero();
    if up == Vec3::ZERO || radius <= 0.0 {
        return *stamp;
    }
    let (right, ahead) = up.any_orthonormal_pair();
    let voxel = volume.voxel_size();
    let mut sampler = volume.sampler();
    let mut sum = Vec3::ZERO;
    for line in 0..LINES * LINES {
        let across = |at: i32| (at - LINES / 2) as f32 / (LINES as f32 * 0.5);
        let (x, y) = (across(line % LINES), across(line / LINES));
        if x * x + y * y > 1.0 {
            continue;
        }
        let from = stamp.centre + (right * x + ahead * y + up) * radius;
        let mut down = 0.0;
        while down <= radius * 2.0 {
            let at = from - up * down;
            let gap = sampler.sample(at);
            // Inside the model from the first: another part of it is above
            // the brush, and what is under that is not in sight.
            if gap < 0.0 && down == 0.0 {
                break;
            }
            if gap <= LANDED {
                sum += sampler.gradient(at);
                break;
            }
            down += gap * voxel;
        }
    }
    Stamp { surface: Side { footprint: sum.normalize_or(up), ..stamp.surface }, ..*stamp }
}

/// How near the surface, in voxels, a line is taken to have landed.
const LANDED: f32 = 0.25;

/// The cosine past side on from which a surface begins to be turned right about
/// from the ground under a stamp, and at which it is: 110 and 120 degrees.
///
/// Between the far flank of a ridge and the back of a leaf that thins to its
/// rim. Of strokes on leaves 12 by 7 mm and 0.8 to 2.4 mm thick, brushes of 2 to
/// 6 mm, in the middle and toward the rim, the backs took paint on 4 vertices
/// that the way they face alone keeps bare, where with no such limit it was
/// up to 1,210 of some 2,000 a stroke; and ridges of 66 degrees are covered. From 0.4
/// to 0.55 it was 99, and at 0.3 to 0.4 ridges of 66 are lost (measured).
const ABOUT: (f32, f32) = (0.35, 0.5);

/// How much of what a stamp lays a voxel takes, 0..=1, by the `slope` of the
/// field there ([`crate::surface::gradient`]) and one way the side the stamp
/// is on faces, `towards`: of length one, or nought where the brush has no
/// way of its own (a sweep between two stamps back to back), which paints all
/// it reaches.
///
/// A voxel the slope says nothing of is taken for side on, and painted: it
/// is the one voxel of a thin wall that both its sides are drawn from.
#[inline]
#[debug_requires(towards == Vec3::ZERO || towards.is_normalized(), "a way, or none")]
#[debug_ensures((0.0..=1.0).contains(&ret), "a share")]
fn takes(slope: Vec3, towards: Vec3) -> f32 {
    let along = slope.dot(towards);
    // Turned toward the stamp or side on, which is nearly all of them: no
    // length is asked for. Nor does a field that holds no number say anything.
    if along >= 0.0 || along.is_nan() {
        return 1.0;
    }
    let cosine = along / slope.length().max(A_SLOPE);
    (1.0 - cosine / TURNED_AWAY).clamp(0.0, 1.0)
}

/// How much a voxel whose surface faces `normal` counts where a stamp whose
/// surface faces `towards` asks what is under it, 0..=1: all of it when they
/// agree, none of it side on or turned away.
#[inline]
#[debug_ensures((0.0..=1.0).contains(&ret), "a share")]
pub(crate) fn speaks(normal: Vec3, towards: Vec3) -> f32 {
    ((normal.dot(towards) - 0.05) / 0.25).clamp(0.0, 1.0)
}

/// The slope of the field at one voxel of an edit, not worked
/// out until [`Slope::read`] asks for it.
#[derive(Clone, Copy)]
pub(crate) struct Slope<'a> {
    bricks: &'a FxHashMap<BrickCoord, Brick>,
    /// The voxel's own brick, and where in it the voxel is.
    field: &'a Brick,
    voxel: IVec3,
    index: usize,
}

impl<'a> Slope<'a> {
    #[inline]
    pub(crate) fn new(
        bricks: &'a FxHashMap<BrickCoord, Brick>,
        field: &'a Brick,
        voxel: IVec3,
        index: usize,
    ) -> Self {
        Self { bricks, field, voxel, index }
    }

    /// The field at the voxel itself.
    #[inline]
    pub(crate) fn value(&self) -> f32 {
        match self.field {
            Brick::Dense(values) => values[self.index],
            Brick::Uniform(value) => *value,
        }
    }

    /// [`crate::surface::gradient`] at the voxel: out of the voxel's own
    /// brick where its six neighbours are in it, which is five in six of
    /// them (arithmetic: 30 cubed of 32 cubed).
    #[inline]
    pub fn read(&self) -> Vec3 {
        const ROW: usize = BRICK_DIM;
        const PLANE: usize = BRICK_DIM * BRICK_DIM;
        // The places along x, y and z, all but the first and the last of each.
        const INNER: usize = BRICK_DIM - 2;
        let index = self.index;
        let inner = |place: usize| place.wrapping_sub(1) < INNER;
        if let Brick::Dense(values) = self.field
            && inner(index % ROW)
            && inner(index / ROW % ROW)
            && inner(index / PLANE)
        {
            return Vec3::new(
                values[index + 1] - values[index - 1],
                values[index + ROW] - values[index - ROW],
                values[index + PLANE] - values[index - PLANE],
            ) * 0.5;
        }
        self.at_an_edge()
    }

    /// The same where one or more of the six are in the bricks beside, and only
    /// those looked up there.
    #[inline(never)]
    fn at_an_edge(&self) -> Vec3 {
        let held = |brick: &Brick, index: usize| match brick {
            Brick::Dense(values) => values[index],
            Brick::Uniform(value) => *value,
        };
        let beside = |step: IVec3, index: usize| {
            let coord = BrickCoord(BrickCoord::containing(self.voxel).0 + step);
            self.bricks.get(&coord).map_or(OUTSIDE, |brick| held(brick, index))
        };
        let along = |axis: IVec3, step: usize| {
            let (at, whole) = (self.index / step % BRICK_DIM, step * (BRICK_DIM - 1));
            let after = if at + 1 < BRICK_DIM {
                held(self.field, self.index + step)
            } else {
                beside(axis, self.index - whole)
            };
            let before = if at > 0 {
                held(self.field, self.index - step)
            } else {
                beside(-axis, self.index + whole)
            };
            after - before
        };
        Vec3::new(
            along(IVec3::X, 1),
            along(IVec3::Y, BRICK_DIM),
            along(IVec3::Z, BRICK_DIM * BRICK_DIM),
        ) * 0.5
    }
}

#[cfg(test)]
#[path = "facing_tests.rs"]
pub(super) mod tests;
