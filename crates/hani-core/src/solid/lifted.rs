// SPDX-License-Identifier: AGPL-3.0-only

//! What a stroke has added to a body, lifted off it as a body of its own.
//!
//! Issue 278. A vector displacement map is stamped into the body it is
//! dragged on, as a difference (`solid/relief.rs`): where the map does
//! nothing the body is exactly as it was, and that is the picture a drag
//! shows. Released as a body of its own it was something else, the map's
//! shape standing on a square slab, the plate its shape was voxelised on,
//! and the maintainer saw the slab: "Displacement brushes look nice until
//! released, then the brush and some kind of square base is inserted as
//! well."
//!
//! A map on its own has no underside. The shape it describes is a surface
//! moved, and what is under that surface is the body it was moved on. So a
//! body of its own is made from the two things there are: the body **as it
//! was before the stroke** and the body **as the stroke has left it**,
//! which is the one the drag showed. Both are in hand while the stroke is
//! open, the first as the stroke's undo record. [`lifted`] reads the bricks
//! the stroke wrote, and nothing else of the body, and keeps:
//!
//! * [`Lift::Added`]: what is inside the body now and was not before. What
//!   a map RAISES. Where a map lowers the surface nothing is kept: a body
//!   set beside another can add to it and cannot dig it.
//! * [`Lift::Taken`]: what was inside the body and is not now, which is the
//!   cutter that makes the change when it is taken out of the body. What a
//!   map LOWERS, or a map turned inside out with the invert key. Where it
//!   raises, nothing.
//!
//! # The construction
//!
//! With `b` the field before and `d` the field now, each a distance in
//! voxels and negative inside, what was added is where `d < 0` and `b > 0`:
//! the field `max(d, -b)`. Taken as it stands that has two faults.
//!
//! Its underside is the body's own surface said a second time, by a second
//! field. United with the body it was lifted from, the two surfaces meet
//! edge on and the field of the union comes to nought along the whole of
//! the join, inside the result. So the underside is put [`ROOT`] voxels
//! under the surface as it was: `max(d, -b - ROOT)`, a root of a voxel and
//! a half that overlaps the body it stands on.
//!
//! And with a root, wherever the stroke changed NOTHING `d` is `b` and that
//! field is `max(b, -b - ROOT)`, which is negative from the surface down to
//! the root's depth: a skin over the whole of the body, as far as the
//! bricks read go. That is the square plate come back a voxel and a half
//! thick. So a voxel is part of what was added only where the two fields
//! DIFFER there, by more than [`DIFFERS`], the way round that adds; and
//! everywhere else it is empty, and holds the far end of the band, not a
//! small distance that a later brush could bring out as a sheet.
//!
//! The side of the body is then a step, where the difference passes
//! [`DIFFERS`], and not a slope: at its thinnest the body is [`DIFFERS`]
//! over the surface and [`ROOT`] under it, two voxels, which is more than
//! a voxel is from corner to corner (arithmetic: the square root of
//! three), so that a sheet of it has voxels inside it whichever way it
//! lies across the grid. A wedge thinning to nothing was worked through
//! first and dropped on paper: where it is under a voxel thick, which
//! voxels fall inside it turns on how the surface lies across the grid,
//! and its edge is a fringe of specks.
//!
//! # No speck
//!
//! A map with a grain to it raises a great many places by a fraction of a
//! voxel, each of which would be a crumb of its own. A piece is kept only
//! if somewhere it **stands a voxel proud**: it holds a voxel that was
//! outside the body and is now more than a voxel inside it. The pieces are
//! found by going from each such voxel through its neighbours that are
//! inside ([`keep_what_stands_proud`]). So every piece of the result is one
//! the map raised by more than a voxel somewhere, and a relief that is
//! nowhere a voxel high leaves nothing at all: a body with no brick in it.
//! It is not a nicety. With the rule taken out, the Shingle that comes
//! with the application, 64 voxels across on the tests' ball, is five
//! pieces, four of them specks at the foot of its overhang (counted by
//! `a_map_lifted_is_what_it_added_and_no_plate`).
//!
//! A speck's voxels are emptied. The band round it, the voxels outside it
//! that say how near it was, is left where it is in a brick of a piece
//! that is kept or in a brick beside one, and dropped with its brick
//! everywhere else.
//!
//! # What is held, and by what
//!
//! Each of these is a rule for every voxel, and the tests
//! (`lifted/tests.rs`) hold it for the three maps that come with the
//! application and for maps drawn at random, both ways round:
//!
//! * no voxel inside the result is outside the body the stroke left;
//! * every voxel inside the result is one where the two bodies differ by
//!   more than [`DIFFERS`]: where the stroke did nothing there is nothing;
//! * every voxel the stroke raised by more than a voxel is inside the
//!   result, so the result united with the body before is the body now,
//!   within a voxel, wherever the stroke raised it;
//! * the result has a mesh with no open edge, and no piece that does not
//!   stand a voxel proud.
//!
//! For a map whose displacement is not nought at the edge of its square
//! the same hold. Its edge is a cliff the shape of the square in the body
//! the drag shows (`VectorMap::sample`), and the body of its own has that
//! cliff for a side.

use contracts::debug_requires;
use glam::IVec3;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, INSIDE, OUTSIDE};
use crate::volume::Volume;

/// How far under the surface as it was the underside of what was added is,
/// in voxels: its root in the body it stands on. See the module
/// documentation. With [`DIFFERS`] it comes to two voxels, the thinnest the
/// body is anywhere, and it leaves a voxel of the band between the
/// underside and where the two fields stop differing by [`DIFFERS`]
/// (arithmetic: the band is three voxels, and under a part raised by more
/// than that the field now is its end, so the two differ by `3 - depth`).
pub const ROOT: f32 = 1.5;

/// By how much the field now and the field before differ, in voxels, where
/// a voxel is part of what the stroke added. Half a voxel: less is the same
/// surface, and it is what leaves [`ROOT`] its voxel of band.
pub const DIFFERS: f32 = 0.5;

/// How far inside the body now a voxel that was outside it is, in voxels,
/// for the piece it is in to be kept: a piece stands this proud somewhere,
/// or it is a speck.
pub const PROUD: f32 = 1.0;

/// Which part of a stroke's change is lifted off the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lift {
    /// What the stroke added to the body.
    Added,
    /// What the stroke took out of it: the cutter that makes the change.
    Taken,
}

impl Lift {
    /// Fields are read the way round that makes the lift an adding: for
    /// what was taken, inside out.
    fn sign(self) -> f32 {
        match self {
            Lift::Added => 1.0,
            Lift::Taken => -1.0,
        }
    }
}

/// What one voxel of the lifted body holds, from what the body held there
/// before the stroke and holds now, and whether the voxel stands proud.
#[inline]
fn lifted_voxel(before: f32, now: f32, sign: f32) -> (f32, bool) {
    let (was, is) = (sign * before, sign * now);
    if was - is <= DIFFERS {
        return (OUTSIDE, false);
    }
    (is.max(-was - ROOT).clamp(INSIDE, OUTSIDE), was > 0.0 && is < -PROUD)
}

/// How many 64-bit words hold a bit for each voxel of a brick.
const WORDS: usize = BRICK_VOXELS / 64;

/// A bit for each voxel of a brick, or no storage while none is set.
#[derive(Default)]
struct Bits(Vec<u64>);

impl Bits {
    fn all() -> Self {
        Self(vec![u64::MAX; WORDS])
    }

    #[inline]
    fn get(&self, index: usize) -> bool {
        self.0.get(index / 64).is_some_and(|word| word >> (index % 64) & 1 == 1)
    }

    #[inline]
    fn set(&mut self, index: usize) {
        if self.0.is_empty() {
            self.0 = vec![0; WORDS];
        }
        self.0[index / 64] |= 1 << (index % 64);
    }
}

/// One brick of what a stroke changed, lifted: what it holds, and which of
/// its voxels stand proud.
struct Built {
    coord: BrickCoord,
    brick: Brick,
    proud: Bits,
}

impl Built {
    #[inline]
    fn inside(&self, index: usize) -> bool {
        match &self.brick {
            Brick::Uniform(value) => *value < 0.0,
            Brick::Dense(values) => values[index] < 0.0,
        }
    }
}

/// The one value a brick holds, if it holds one: a brick that is not there
/// is all outside.
fn one_value(brick: Option<&Brick>) -> Option<f32> {
    match brick {
        None => Some(OUTSIDE),
        Some(Brick::Uniform(value)) => Some(*value),
        Some(Brick::Dense(_)) => None,
    }
}

#[inline]
fn value_at(brick: Option<&Brick>, index: usize) -> f32 {
    match brick {
        None => OUTSIDE,
        Some(Brick::Uniform(value)) => *value,
        Some(Brick::Dense(values)) => values[index],
    }
}

/// One brick the stroke wrote, lifted, or nothing where none of it is part
/// of what the stroke added.
fn lift_brick(volume: &Volume, coord: BrickCoord, sign: f32) -> Option<Built> {
    let (was, is) = (volume.brick_before_stroke(coord), volume.brick(coord));
    if let (Some(before), Some(now)) = (one_value(was), one_value(is)) {
        let (value, proud) = lifted_voxel(before, now, sign);
        return (value < OUTSIDE).then(|| Built {
            coord,
            brick: Brick::Uniform(value),
            proud: if proud { Bits::all() } else { Bits::default() },
        });
    }
    // Nothing is made for a brick until a voxel of it is found to be part
    // of what was added: most bricks a stamp writes are of the body's own
    // surface round about, where it changed nothing.
    let first = (0..BRICK_VOXELS).find(|index| {
        lifted_voxel(value_at(was, *index), value_at(is, *index), sign).0 < OUTSIDE
    })?;
    let mut brick = Brick::dense_filled(OUTSIDE);
    let values = brick.make_dense();
    let mut proud = Bits::default();
    for (index, value) in values.iter_mut().enumerate().skip(first) {
        let (lifted, stands) = lifted_voxel(value_at(was, index), value_at(is, index), sign);
        *value = lifted;
        if stands {
            proud.set(index);
        }
    }
    Some(Built { coord, brick, proud })
}

/// For each voxel of each brick, whether it is in a piece that stands a
/// voxel proud somewhere: reached from a voxel that does, through
/// neighbours across a face that are inside.
fn keep_what_stands_proud(built: &[Built], slot_of: &FxHashMap<BrickCoord, usize>) -> Vec<Bits> {
    const DIM: usize = BRICK_DIM;
    let mut kept: Vec<Bits> = built.iter().map(|_| Bits::default()).collect();
    let mut reached: Vec<(u32, u32)> = Vec::new();
    for (slot, brick) in built.iter().enumerate() {
        for index in 0..BRICK_VOXELS {
            if !brick.proud.get(index) || kept[slot].get(index) {
                continue;
            }
            debug_assert!(brick.inside(index), "a voxel that stands proud is inside");
            kept[slot].set(index);
            reached.push((slot as u32, index as u32));
            while let Some((slot, index)) = reached.pop() {
                let (slot, index) = (slot as usize, index as usize);
                let local = [index % DIM, index / DIM % DIM, index / (DIM * DIM)];
                let stride = [1, DIM, DIM * DIM];
                for axis in 0..3 {
                    for up in [false, true] {
                        let edge = if up { DIM - 1 } else { 0 };
                        let (next_slot, next) = if local[axis] != edge {
                            let next = if up { index + stride[axis] } else { index - stride[axis] };
                            (slot, next)
                        } else {
                            // Across the brick's face, into the brick
                            // beside it, if any of that was lifted.
                            let mut beside = built[slot].coord;
                            beside.0[axis] += if up { 1 } else { -1 };
                            let Some(beside) = slot_of.get(&beside) else {
                                continue;
                            };
                            let across = (DIM - 1) * stride[axis];
                            (*beside, if up { index - across } else { index + across })
                        };
                        if built[next_slot].inside(next) && !kept[next_slot].get(next) {
                            kept[next_slot].set(next);
                            reached.push((next_slot as u32, next as u32));
                        }
                    }
                }
            }
        }
    }
    kept
}

/// What the open stroke has added to `volume`, or taken from it, as a body
/// of its own at the same voxel size and in the same place. See the module
/// documentation. Empty, with no brick in it, when the stroke raised
/// nothing by a voxel.
///
/// Every brick comes back marked dirty, as [`super::body`]'s does.
#[debug_requires(volume.is_recording(), "what a stroke added is read against the body as it was before the stroke, which is the open stroke's undo record")]
pub fn lifted(volume: &Volume, lift: Lift) -> Volume {
    let sign = lift.sign();
    let built: Vec<Built> = volume
        .stroke_bricks()
        .into_par_iter()
        .filter_map(|coord| lift_brick(volume, coord, sign))
        .collect();
    let slot_of: FxHashMap<BrickCoord, usize> =
        built.iter().enumerate().map(|(slot, built)| (built.coord, slot)).collect();
    let kept = keep_what_stands_proud(&built, &slot_of);
    // A brick is part of the body if it, or a brick beside it, holds a
    // voxel of a piece that is kept: the band round a piece is three
    // voxels, so it is in the piece's own bricks and the ones beside them.
    // What is left out is the band round the specks, which with no piece
    // kept is everything: an empty body has no brick in it.
    let holds: Vec<bool> = kept.iter().map(|kept| kept.0.iter().any(|word| *word != 0)).collect();
    let part_of_it = |coord: BrickCoord| {
        (0..27).any(|index| {
            let beside = IVec3::new(index % 3, index / 3 % 3, index / 9) - IVec3::ONE;
            slot_of.get(&BrickCoord(coord.0 + beside)).is_some_and(|slot| holds[*slot])
        })
    };
    let mut made = Volume::new(volume.voxel_size());
    for (built, kept) in built.into_iter().zip(&kept) {
        if !part_of_it(built.coord) {
            continue;
        }
        let Built { coord, mut brick, .. } = built;
        if let Brick::Dense(values) = &mut brick {
            for (index, value) in values.iter_mut().enumerate() {
                if *value < 0.0 && !kept.get(index) {
                    *value = OUTSIDE;
                }
            }
        }
        match brick.is_collapsible() {
            // All of one value: solid if it is inside and its piece is
            // kept, and otherwise nothing a body needs a brick for.
            Some(value) if value < 0.0 && kept.get(0) => {
                made.insert_brick(coord, Brick::Uniform(value));
            }
            Some(_) => {}
            None => made.insert_brick(coord, brick),
        }
    }
    made.mark_everything_dirty();
    made
}

#[cfg(test)]
mod tests;
