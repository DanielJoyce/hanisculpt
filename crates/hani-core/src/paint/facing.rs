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
//! - [`takes`]: how much of what a stamp lays goes on a voxel. **All** of it
//!   down to side on, a right angle from the way the stamp is pressed, and
//!   **none** from [`TURNED_AWAY`] on. The side of a cube beside an edge, the
//!   rim of a wall and the wall of a groove are side on to a stamp on the
//!   flat beside them, and are painted by it.
//! - [`speaks`]: how much a voxel counts where a stamp asks what is under
//!   it. None of it side on, all of it from about seventy degrees up. Smooth
//!   reads its mean by it, and a decal fades by it.
//!
//! No line is drawn by either: both are ramps in the cosine of the angle.

use contracts::*;
use glam::Vec3;

use crate::brush::Stamp;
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
const A_SLOPE: f32 = 0.5;

/// How many lines are let down along each side of the footprint
/// ([`on_its_side`]): 9, of which the 69 inside the brush's circle are asked.
const LINES: i32 = 9;

/// `stamp`, a brush of `radius` set down on `volume`, with the way its side
/// of the model faces taken over the whole footprint and not at the one
/// point under its middle. Asked once a stamp, before its mirrors, by all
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
    let up = stamp.surface.normalize_or_zero();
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
    Stamp { surface: sum.normalize_or(up), ..*stamp }
}

/// How near the surface, in voxels, a line is taken to have landed.
const LANDED: f32 = 0.25;

/// How much of what a stamp lays a voxel takes, 0..=1, by the `slope` of the
/// field there ([`crate::surface::gradient`]) and the way the side
/// of the model the stamp is on faces, `towards`, of length one, or nought where the brush has no way
/// of its own (a sweep between two stamps back to back), which paints all it
/// reaches.
///
/// A voxel the slope says nothing of is taken for side on, and painted: it
/// is the one voxel of a thin wall that both its sides are drawn from.
#[inline]
#[debug_requires(towards == Vec3::ZERO || towards.is_normalized(), "a way, or none")]
#[debug_ensures((0.0..=1.0).contains(&ret), "a share")]
pub(crate) fn takes(slope: Vec3, towards: Vec3) -> f32 {
    let along = slope.dot(towards);
    // Turned toward the stamp or side on, which is nearly all of them: no
    // length is asked for.
    if along >= 0.0 {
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

#[cfg(test)]
#[path = "facing_tests.rs"]
mod tests;
