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
//! # The side
//!
//! The side is where the difference passes [`DIFFERS`]. At its thinnest the
//! body is that much over the surface and [`ROOT`] under it, two voxels, which
//! is more than a voxel is from corner to corner (arithmetic: the square root
//! of three), so that a sheet of it has voxels inside it whichever way it lies
//! across the grid. A wedge thinning to nothing has not: which voxels fall
//! inside it turns on how the surface lies, and its edge is a fringe of specks.
//!
//! It was a step, inside or three voxels clear, and a body whose side is a step
//! is no distance field there: a ray at it could go through (issue 284). Now a
//! voxel says how far it is from where the difference is [`DIFFERS`], by how
//! fast the difference changes there ([`side`]), which moves no voxel in or
//! out; and the bricks that hold a side are put right by the pass the brushes
//! have for that ([`put_right`]).
//!
//! # No speck
//!
//! A map with a grain to it raises a great many places by a fraction of a
//! voxel, each of which would be a crumb of its own. A piece, the voxels inside
//! that reach each other across faces, is kept only if somewhere it **stands
//! proud**: a point of it, or of the surface now beside it, has no point of the
//! body before within [`PROUD`] (`lifted/proud.rs`). A piece of one to three
//! voxels beside a larger one is a crumb of it, and is dropped. So a relief that
//! nowhere raises the surface by a voxel leaves nothing at all: a body with no
//! brick in it.
//!
//! That is a distance, and three rules before it were not. How deep a voxel
//! came to be turns on where the surface lies between two planes of voxels
//! (issue 278); by how much the two fields differ, at a voxel or at the surface,
//! is how far it moved only where both are distances, which under a stamp and on
//! a body already shaped they are not (issues 306, 312 and 316).
//!
//! A speck's voxels are emptied. The band round it, the voxels outside it
//! that say how near it was, is left where it is in a brick of a piece
//! that is kept or in a brick beside one, and dropped with its brick
//! everywhere else.
//!
//! # What is held, and by what
//!
//! The tests (`lifted/tests.rs`) hold each of these for the three maps
//! that come with the application, for a low plateau on a flat face along
//! the grid, and for maps drawn at random, both ways round:
//!
//! * no voxel inside the result is outside the body the stroke left;
//! * every voxel inside the result is one where the two bodies differ by
//!   more than [`DIFFERS`]: where the stroke did nothing there is nothing;
//! * the result has a mesh with no open edge, and no piece that does not
//!   stand proud;
//! * **the result united with the body before is the body the stroke
//!   left**: wherever the stroke raised the surface, no point of the surface
//!   it left is two voxels from that union, along 33 by 33 lines through each
//!   stamp's square. Half a voxel is the construction's own: the side of the
//!   body is where the two fields differ by [`DIFFERS`], so a skirt that rises
//!   by less is left off. On a grain of bumps 7 voxels across and under 2 high
//!   it was 1.06 to 1.19 (issue 286);
//! * a voxel within 2.25 voxels of the result's surface reads less than three
//!   quarters of a voxel further from it than it is. It can read up to about
//!   two more where two sides meet in one voxel, or in a brick no side comes
//!   within a voxel of: 163 voxels of 23 bodies, of 720 seated at random
//!   (measured).
//!
//! What is NOT in the result is a relief that nowhere rises by a voxel, and the
//! crumbs: there the union is the body before.
//!
//! For a map whose displacement is not nought at the edge of its square
//! the same hold. Its edge is a cliff the shape of the square in the body
//! the drag shows (`VectorMap::sample`), and the body of its own has that
//! cliff for a side.

use contracts::debug_requires;
use glam::IVec3;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::brick::{
    APRON_DIM, BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, INSIDE, NARROW_BAND, OUTSIDE,
};
use crate::cavity::DIRECTIONS;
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

/// How far from the body before, in voxels, some point of a piece is for the
/// piece to be kept: somewhere the stroke raised the surface by more than this,
/// or the piece is a speck. See the module documentation and `lifted/proud.rs`.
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

/// How many 64-bit words hold a bit for each voxel of a brick.
const WORDS: usize = BRICK_VOXELS / 64;

/// A bit for each voxel of a brick, or no storage while none is set.
#[derive(Default)]
struct Bits(Vec<u64>);

impl Bits {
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

/// One brick of what a stroke changed, lifted.
struct Built {
    coord: BrickCoord,
    brick: Brick,
    /// The lowest and the highest voxel beside a side of what was added, each
    /// way, if it has one.
    side: Option<(IVec3, IVec3)>,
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

/// The voxel at `index` of the brick at `coord`.
fn voxel_at(coord: BrickCoord, index: usize) -> IVec3 {
    const DIM: usize = BRICK_DIM;
    let local = [index % DIM, index / DIM % DIM, index / (DIM * DIM)];
    coord.origin() + IVec3::from_array(local.map(|at| at as i32))
}

/// How far a voxel is outside the side of what was added, in voxels: `rise` is
/// by how much the fields differ at it, and `steep` how much more or less that
/// is a voxel on, by the steeper way along each axis. Nought where they differ
/// by [`DIFFERS`] and nowhere else, so that what was inside by the step is
/// inside.
#[inline]
fn side(rise: f32, steep: f32) -> f32 {
    let short = DIFFERS - rise;
    if steep * OUTSIDE > short.abs() {
        short / steep
    } else if short >= 0.0 {
        OUTSIDE
    } else {
        INSIDE
    }
}

/// By how much the fields before and now differ, the way round that adds: at
/// each voxel of a brick and at those beside its faces. Laid as an apron is.
struct Rises(Vec<f32>);

/// The way from a sample of [`Rises`] to the next along each axis.
const STEPS: [usize; 3] = [1, APRON_DIM, APRON_DIM * APRON_DIM];

/// Where voxel `x`, `y`, `z` of a brick is in its [`Rises`], from -1 of each to
/// 32.
#[inline]
fn sample_at(at: IVec3) -> usize {
    let at = (at + IVec3::ONE).to_array().map(|at| at as usize);
    at[0] + at[1] * STEPS[1] + at[2] * STEPS[2]
}

impl Rises {
    fn new() -> Self {
        Self(vec![0.0; APRON_DIM * APRON_DIM * APRON_DIM])
    }

    /// Read the brick at `coord`, whose lines before and now are `was` and `is`,
    /// or say that nothing in it was raised by [`DIFFERS`].
    fn read(
        &mut self,
        volume: &Volume,
        coord: BrickCoord,
        was: Lines,
        is: Lines,
        sign: f32,
    ) -> bool {
        const DIM: usize = BRICK_DIM;
        let mut any = false;
        for line in 0..DIM * DIM {
            let from = sample_at(IVec3::new(0, (line % DIM) as i32, (line / DIM) as i32));
            let (was, is) = (was.line(line), is.line(line));
            let mut most = f32::MIN;
            for ((rise, was), is) in self.0[from..from + DIM].iter_mut().zip(was).zip(is) {
                *rise = sign * (was - is);
                most = most.max(*rise);
            }
            any |= most > DIFFERS;
        }
        if any {
            // Across the brick's faces, in whatever bricks are there.
            for face in DIRECTIONS {
                let beside = BrickCoord(coord.0 + face);
                let was = Lines(volume.brick_before_stroke(beside));
                let is = Lines(volume.brick(beside));
                let axis = (0..3).find(|axis| face[*axis] != 0).expect("a face looks along one");
                let (from, to) =
                    if face[axis] > 0 { (0, DIM as i32) } else { (DIM as i32 - 1, -1) };
                for index in 0..(DIM * DIM) as i32 {
                    let mut at = IVec3::ZERO;
                    at[(axis + 1) % 3] = index % DIM as i32;
                    at[(axis + 2) % 3] = index / DIM as i32;
                    at[axis] = from;
                    let (x, line) = (at.x as usize, at.y as usize + at.z as usize * DIM);
                    at[axis] = to;
                    self.0[sample_at(at)] = sign * (was.line(line)[x] - is.line(line)[x]);
                }
            }
        }
        any
    }
}

/// A brick read a line along X at a time, whatever it is held as.
#[derive(Clone, Copy)]
struct Lines<'a>(Option<&'a Brick>);

impl Lines<'_> {
    #[inline]
    fn line(&self, line: usize) -> [f32; BRICK_DIM] {
        match self.0 {
            None => [OUTSIDE; BRICK_DIM],
            Some(Brick::Uniform(value)) => [*value; BRICK_DIM],
            Some(Brick::Dense(values)) => values.as_chunks::<BRICK_DIM>().0[line],
        }
    }
}

/// One brick the stroke wrote, lifted, or nothing where none of it is part
/// of what the stroke added.
fn lift_brick(volume: &Volume, rises: &mut Rises, coord: BrickCoord, sign: f32) -> Option<Built> {
    const DIM: usize = BRICK_DIM;
    let (was, is) = (volume.brick_before_stroke(coord), volume.brick(coord));
    if let (Some(before), Some(now)) = (one_value(was), one_value(is)) {
        let (before, now) = (sign * before, sign * now);
        let value = now.max(-before - ROOT).clamp(INSIDE, OUTSIDE);
        return (before - now > DIFFERS && value < OUTSIDE).then_some(Built {
            coord,
            brick: Brick::Uniform(value),
            side: None,
        });
    }
    let (was, is) = (Lines(was), Lines(is));
    // Most bricks a stamp writes are of the body's own surface round about,
    // where it changed nothing, or less than is anything.
    if !rises.read(volume, coord, was, is, sign) {
        return None;
    }
    let rises = &rises.0;
    let mut brick = Brick::dense_filled(OUTSIDE);
    let mut beside: Option<(IVec3, IVec3)> = None;
    for (line, values) in brick.make_dense().as_chunks_mut::<DIM>().0.iter_mut().enumerate() {
        let from = sample_at(IVec3::new(0, (line % DIM) as i32, (line / DIM) as i32));
        let (was, is) = (was.line(line), is.line(line));
        let deep: [f32; DIM] = std::array::from_fn(|x| (sign * is[x]).max(-sign * was[x] - ROOT));
        let mut steep = [0.0_f32; DIM];
        for step in STEPS {
            let less = &rises[from - step..from - step + DIM];
            let here = &rises[from..from + DIM];
            let more = &rises[from + step..from + step + DIM];
            for x in 0..DIM {
                let along = (less[x] - here[x]).abs().max((more[x] - here[x]).abs());
                steep[x] += along * along;
            }
        }
        for x in 0..DIM {
            let side = side(rises[from + x], steep[x].sqrt());
            // Within a voxel of it, where it is the surface and not the top or
            // the root. Taken anywhere in the band, a map 240 voxels across was
            // up to twice as long over it, for 87 voxels of 240 bodies that read
            // too far in place of 99 (measured).
            if side.abs() <= 1.0 && deep[x] < 1.0 {
                let at = voxel_at(coord, line * DIM + x);
                let (lo, hi) = beside.unwrap_or((at, at));
                beside = Some((lo.min(at), hi.max(at)));
            }
            values[x] = deep[x].max(side).clamp(INSIDE, OUTSIDE);
        }
    }
    Some(Built { coord, brick, side: beside })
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
        .map_init(Rises::new, |rises, coord| lift_brick(volume, rises, coord, sign))
        .flatten_iter()
        .collect();
    let slot_of: FxHashMap<BrickCoord, usize> =
        built.iter().enumerate().map(|(slot, built)| (built.coord, slot)).collect();
    let kept = proud::kept(volume, &built, &slot_of, sign);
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
    let mut made = volume.made_into(volume.voxel_size());
    let mut sides = Vec::new();
    for (built, kept) in built.into_iter().zip(&kept) {
        if !part_of_it(built.coord) {
            continue;
        }
        let Built { coord, mut brick, side } = built;
        if matches!(brick, Brick::Dense(_)) {
            for (index, value) in brick.make_dense().iter_mut().enumerate() {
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
            None => {
                made.insert_brick(coord, brick);
                sides.extend(side);
            }
        }
    }
    put_right(&mut made, &sides);
    made.mark_everything_dirty();
    made
}

/// Make the bricks of `made` that the band round a side reaches tell distances
/// there, whether `made` holds them or not: `sides` are the boxes of voxels
/// beside one, a box a brick.
///
/// Those and no others: what is told from the top of what was added and from
/// its root was told by the body it was lifted off, and is as good as it was
/// there.
fn put_right(made: &mut Volume, sides: &[(IVec3, IVec3)]) {
    let band = IVec3::splat(NARROW_BAND as i32);
    let mut reached = Vec::new();
    for (lo, hi) in sides {
        let lo = BrickCoord::containing(*lo - band).0;
        let hi = BrickCoord::containing(*hi + band).0;
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                reached.extend((lo.x..=hi.x).map(|x| BrickCoord(IVec3::new(x, y, z))));
            }
        }
    }
    reached.sort_unstable();
    reached.dedup();
    reached.retain(|coord| match made.brick(*coord) {
        None => {
            made.insert_brick(*coord, Brick::dense_filled(OUTSIDE));
            true
        }
        Some(Brick::Dense(_)) => true,
        Some(Brick::Uniform(_)) => false,
    });
    made.redistance_bricks(&reached, true);
    for coord in reached {
        if made.brick(coord).and_then(Brick::is_collapsible) == Some(OUTSIDE) {
            made.take_brick(coord);
        }
    }
}

mod proud;

#[cfg(test)]
mod tests;
