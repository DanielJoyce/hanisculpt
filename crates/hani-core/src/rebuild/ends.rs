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
//!   [`crate::Volume::redistance`] straight after; that moves the surface by a
//!   little, and a resample does not run it.

use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::brick::{BRICK_DIM, Brick, BrickCoord, INSIDE, NARROW_BAND, OUTSIDE};
use crate::mesh::MESH_REACH;
use crate::volume::{Around, Lines, NO_BITS, Near, Settled, settled_lines};

/// How far round a voxel all has to be at the same old end for it to be put at
/// the new one.
///
/// A mesh reads [`MESH_REACH`] past the corners of a cell the surface is in,
/// and such a cell, one voxel wide, is not all at one end. So no voxel this
/// far from anything else is read by one.
pub(super) const CLEAR: i32 = MESH_REACH as i32 + 1;

// And nothing is nearer than the end of the band says.
const _: () = assert!(CLEAR as f32 >= NARROW_BAND, "a ray would step past what is nearer");

/// Which voxels of a brick of the new field are at an old end, `short` being
/// what the two were rescaled to, the inside first. `None` for a brick of one
/// value, which is one of those, or an end already.
///
/// Taken as a brick is made, while its values are at hand: once every brick of
/// a large body is made the first of them have long left the caches.
pub(super) fn lines_of(brick: &Brick, short: (f32, f32)) -> Option<Box<Lines>> {
    match brick {
        Brick::Uniform(_) => None,
        Brick::Dense(data) => Some(Box::new(Lines::at_or_past(data, short))),
    }
}

/// The end of the new band on the side of `value`.
fn end_of(value: f32) -> f32 {
    if value < 0.0 { INSIDE } else { OUTSIDE }
}

/// Put the voxels of `row` whose bits are in `clear` at the end each is on the
/// side of, a run of them at a time: a run is all at one end, each of its
/// voxels being within [`CLEAR`] of the next.
fn put_ends(row: &mut [f32; BRICK_DIM], clear: u32) {
    let mut left = clear;
    while left != 0 {
        let from = left.trailing_zeros() as usize;
        let run = (left >> from).trailing_ones() as usize;
        let end = end_of(row[from]);
        row[from..from + run].fill(end);
        left &= !(u32::MAX >> (BRICK_DIM - run) << from);
    }
}

/// `made` with every voxel that came from an end of the old band, and has
/// nothing else within [`CLEAR`], at that end of the new one. A brick that
/// comes to one end throughout is kept as that, or not at all where it is
/// outside.
///
/// `made` is the whole of the new field, each brick with its [`lines_of`]: one
/// that is not in it is empty. One that came from an end alone is that one
/// value still, and is given voxels only where some of them stay as they are.
/// `goes_on` is asked at each brick, and once it says no what is left is of no
/// use to anyone.
pub(super) fn put_back(
    made: Vec<(BrickCoord, Brick, Option<Box<Lines>>)>,
    goes_on: impl Fn() -> bool + Sync,
) -> Vec<(BrickCoord, Brick)> {
    let (bricks, lines): (Vec<_>, Vec<_>) =
        made.into_iter().map(|(coord, brick, lines)| ((coord, brick), lines)).unzip();
    let around: FxHashMap<BrickCoord, Around<'_>> = bricks
        .iter()
        .zip(&lines)
        .map(|((coord, brick), lines)| {
            let around = match (brick, lines) {
                (Brick::Uniform(value), _) => Around::Fill(end_of(*value)),
                (Brick::Dense(_), Some(lines)) => Around::Detail(lines),
                (Brick::Dense(_), None) => unreachable!("every detailed brick has its lines"),
            };
            (*coord, around)
        })
        .collect();
    bricks
        .into_par_iter()
        .filter(|_| goes_on())
        .filter_map(|(coord, mut brick)| {
            if matches!(brick, Brick::Uniform(value) if value == end_of(value)) {
                return Some((coord, brick));
            }
            let near = Near::round(coord, |coord| {
                around.get(&coord).copied().unwrap_or(Around::Fill(OUTSIDE))
            });
            let mut clear = NO_BITS;
            settled_lines(near.all(), CLEAR, Settled::ends(true, true), &mut clear);
            if clear.iter().all(|bits| *bits == u32::MAX) {
                let first = match &brick {
                    Brick::Uniform(value) => *value,
                    Brick::Dense(data) => data[0],
                };
                let end = end_of(first);
                return (end == INSIDE).then_some((coord, Brick::Uniform(end)));
            }
            for (row, clear) in brick.open().as_chunks_mut::<BRICK_DIM>().0.iter_mut().zip(&clear) {
                put_ends(row, *clear);
            }
            Some((coord, brick))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// It asks at each brick, so that a stopped resample does not go over every
    /// brick of the body once more (issue 679).
    #[test]
    fn it_asks_at_every_brick_whether_to_go_on() {
        const BRICKS: usize = 40;
        // How many were asked, and what is left, of a work wanted `times` times.
        let after = |times: usize| {
            let made = (0..BRICKS as i32)
                .map(|x| (BrickCoord::new(x, 0, 0), Brick::Uniform(INSIDE / 2.0), None))
                .collect();
            let asked = AtomicUsize::new(0);
            let built = put_back(made, || asked.fetch_add(1, Ordering::Relaxed) < times);
            (asked.into_inner(), built.len())
        };
        assert_eq!(after(usize::MAX), (BRICKS, BRICKS));
        // Stopped five bricks into it.
        assert_eq!(after(5), (BRICKS, 5));
    }

    /// Runs of bits, to the ends of the row and past nothing.
    #[test]
    fn only_the_voxels_of_the_bits_are_put_at_their_end() {
        for clear in [0, u32::MAX, 1, 1 << 31, 0xffff_0000, 0x0000_ffff, 0x8f00_70e1] {
            let was: [f32; BRICK_DIM] =
                std::array::from_fn(|x| if x < 12 { INSIDE } else { OUTSIDE } / 2.0);
            // A run crosses from one end to the other nowhere.
            let clear = clear & !(0b11 << 11);
            let mut row = was;
            put_ends(&mut row, clear);
            for x in 0..BRICK_DIM {
                let want = if clear >> x & 1 == 1 { was[x] * 2.0 } else { was[x] };
                assert_eq!(row[x], want, "voxel {x} of {clear:032b}");
            }
        }
    }
}
