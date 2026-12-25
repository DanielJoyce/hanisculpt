// SPDX-License-Identifier: AGPL-3.0-only

//! The ends of the band put back after a rebuild that fell short of them
//! (issue 681).
//!
//! Values are held in voxels, so on a lattice of larger voxels the end of the
//! old band is less than the end of the new one: three old voxels are 2.7 at
//! 1.11 times the voxel. Stored so, the whole inside of a body is a value a
//! little short of [`INSIDE`], which nothing takes for solid: each brick of it
//! was kept as 32,768 copies of that value, and everything that passes over
//! what is all one end went through them.
//!
//! A value at the old end says "this far or further". So it is put at the new
//! end where that is known to be true and where nothing that is drawn reads
//! it: where every voxel within [`CLEAR`] of it is at the same old end. Nearer
//! the surface it is left as it was rescaled, for two reasons.
//!
//! - **The mesh.** Its normals and its crease shading read past the cells the
//!   surface is in. With every old end put at the new one, as a scale does it
//!   ([`crate::transform::Moved`]), the mesh of 32 bricks in 32 was another at
//!   1.5 times the voxel, on a ball (measured).
//! - **A ray.** It steps as far as the value it reads, and near the surface
//!   the new end claims more room than there is. A scale is put right by
//!   [`Volume::redistance`] straight after; that moves the surface by a
//!   little, and a resample does not run it.

use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::brick::{BRICK_DIM, Brick, BrickCoord, INSIDE, NARROW_BAND, OUTSIDE};
use crate::mesh::MESH_REACH;
use crate::shell::settled;
use crate::volume::{Around, Lines, NO_BITS, Near, Settled, settled_lines};

/// How far round a voxel all has to be at the same old end for it to be put at
/// the new one.
///
/// A mesh reads [`MESH_REACH`] past the corners of a cell the surface is in,
/// and such a cell, one voxel wide, is not all at one end. So no voxel this
/// far from anything else is read by one.
pub(super) const CLEAR: i32 = MESH_REACH as i32 + 1;

/// What an old end has to be more than on the new lattice for a brick to be
/// asked, before its voxels are made, whether all round it is at that end too:
/// what it is at twice the voxel. From there the box of old voxels to be read
/// for it costs what [`put_back`] is spared, or more (measured, both in
/// `docs/PERFORMANCE.md`). The answer is the same to the bit.
pub(super) const WORTH_ASKING: f32 = NARROW_BAND / 2.0;

// And nothing is nearer than the end of the band says.
const _: () = assert!(CLEAR as f32 >= NARROW_BAND, "a ray would step past what is nearer");

/// Put the voxels of `built` that came from an end of the old band, and have
/// nothing else within [`CLEAR`], at that end of the new one. `short` is what
/// the two ends were rescaled to, the inside first. A brick that comes to one
/// end throughout is kept as that, or not at all where it is outside.
///
/// `built` is the whole of the new field: a brick that is not in it is empty.
pub(super) fn put_back(built: &mut Vec<(BrickCoord, Brick)>, short: (f32, f32)) {
    let lines: Vec<Option<Lines>> = built
        .par_iter()
        .map(|(_, brick)| match brick {
            Brick::Uniform(_) => None,
            Brick::Dense(data) => Some(Lines::at_or_past(data, short)),
        })
        .collect();
    let around: FxHashMap<BrickCoord, Around<'_>> = built
        .iter()
        .zip(&lines)
        .map(|((coord, brick), lines)| {
            let around = match (brick, lines) {
                (Brick::Uniform(value), _) => Around::Fill(*value),
                (Brick::Dense(_), Some(lines)) => Around::Detail(lines),
                (Brick::Dense(_), None) => unreachable!("every detailed brick has its lines"),
            };
            (*coord, around)
        })
        .collect();
    *built = std::mem::take(built)
        .into_par_iter()
        .filter_map(|(coord, mut brick)| {
            if matches!(brick, Brick::Uniform(_)) {
                return Some((coord, brick));
            }
            let near = Near::round(coord, |coord| {
                around.get(&coord).copied().unwrap_or(Around::Fill(OUTSIDE))
            });
            let mut clear = NO_BITS;
            settled_lines(near.all(), CLEAR, Settled::ends(true, true), &mut clear);
            let data = brick.open();
            for (row, bits) in data.as_chunks_mut::<BRICK_DIM>().0.iter_mut().zip(&clear) {
                if *bits == 0 {
                    continue;
                }
                for (x, value) in row.iter_mut().enumerate() {
                    if bits >> x & 1 == 1 {
                        *value = if *value < 0.0 { INSIDE } else { OUTSIDE };
                    }
                }
            }
            settled(brick).map(|brick| (coord, brick))
        })
        .collect();
}
