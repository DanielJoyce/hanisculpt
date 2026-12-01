// SPDX-License-Identifier: AGPL-3.0-only

//! Voxels near nought with no crossing beside them, pushed out to their
//! side.
//!
//! A smoothing lowers a thin thing toward nought and not through it: four
//! presses of the whole-body Smooth at full strength on a rod three voxels
//! across erased it and left 267 voxels under half a voxel with no
//! neighbour across nought (six before; four passes of the brush left 14),
//! and 1,175 on a plate two voxels thick (the review of pull request 250).
//! Such a voxel says the surface is near and the lattice says it is not:
//! the mesher draws nothing there, but whatever reads the band for the
//! surface (the paint's foot, the catch preview's old squares) finds one.
//! On a true distance no voxel is one: a neighbour along the axis the
//! surface faces most is at least `1 / √3` further on, past nought
//! (arithmetic). So such a voxel is taken to its own side's half voxel,
//! which leaves which side of the surface every voxel is on as it was.

use glam::IVec3;

use crate::surface::{SIX, inside};

/// How near nought a voxel must be, in voxels, to want a crossing beside it.
pub(crate) const NEAR: f32 = 0.5;

/// What a voxel holding `value`, with `six` its neighbours' values, is to
/// hold: its side's [`NEAR`] if it is nearer nought and no neighbour is
/// across, and nothing where it is to be left.
#[inline]
pub(crate) fn pushed_out(value: f32, six: [f32; 6]) -> Option<f32> {
    if value.abs() >= NEAR {
        return None;
    }
    let side = inside(value);
    if six.iter().any(|&beside| inside(beside) != side) {
        return None;
    }
    Some(if side { -NEAR } else { NEAR })
}

/// [`pushed_out`] at `voxel`, its values read by `at`.
#[inline]
pub(crate) fn pushed_out_at(at: impl Fn(IVec3) -> f32, voxel: IVec3) -> Option<f32> {
    pushed_out(at(voxel), SIX.map(|side| at(voxel + side)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// On a plane at any tilt and offset, a true distance, no voxel is
        /// pushed out.
        #[test]
        fn a_distance_has_nothing_to_push_out(
            nx in -1.0_f32..1.0, ny in -1.0_f32..1.0, nz in -1.0_f32..1.0,
            offset in -2.0_f32..2.0,
            x in -3_i32..3, y in -3_i32..3, z in -3_i32..3,
        ) {
            let normal = glam::Vec3::new(nx, ny, nz);
            prop_assume!(normal.length() > 0.1);
            let normal = normal.normalize();
            let at = |voxel: IVec3| voxel.as_vec3().dot(normal) - offset;
            prop_assert_eq!(pushed_out_at(at, IVec3::new(x, y, z)), None);
        }
    }

    /// A voxel near nought with every neighbour on its side goes to its
    /// side's half voxel, and one with a neighbour across stays.
    #[test]
    fn a_ghost_goes_to_its_side_and_a_crossing_stays() {
        assert_eq!(pushed_out(0.2, [0.8; 6]), Some(NEAR));
        assert_eq!(pushed_out(-0.2, [-0.8; 6]), Some(-NEAR));
        assert_eq!(pushed_out(0.2, [0.8, -0.1, 0.8, 0.8, 0.8, 0.8]), None);
        assert_eq!(pushed_out(0.7, [0.8; 6]), None);
    }
}
