// SPDX-License-Identifier: AGPL-3.0-only

//! A field rebuilt on another lattice, and only where it has surface in it
//! (issue 667).
//!
//! [`Volume::resampled`] and [`Volume::warped`] are one operation with a
//! different map in the middle: walk the bricks of the new lattice, ask the
//! old field what it holds where each one came from, and read the ones that
//! came from a surface voxel by voxel, each a blend of the eight old voxels
//! round it. What differs is where a voxel came from and what a value
//! becomes, which is [`Placed`]. The rest is here, once.
//!
//! Two more ask the same question and have a walk of their own.
//! [`Volume::deformed`] bends, so no box of its own says where a brick came
//! from: it reads by [`by_places`]. [`Volume::shifted`] copies voxels and
//! blends none, so it asks [`Volume::one_end_in`] and copies the rest a row at
//! a time.
//!
//! # What is not read
//!
//! A brick that came from nothing but absent bricks, or nothing but solid
//! ones, has always been answered from the old field's bricks
//! ([`Volume::coverage`]). That stopped at the brick: one corner of a brick
//! with detail in it sent all 32,768 voxels to be worked out. Refining to
//! half the voxel, 66 bricks in a hundred that were worked out came to one
//! value, and of the voxels in the rest 88 in a hundred were at an end of the
//! band (counted on the opening ball, `docs/PERFORMANCE.md`).
//!
//! So the same question is asked again of the old field's voxels: whether
//! every one of those a box is read from holds the same end of the band. A
//! blend of eight values that are all one end is that end exactly (`a + (a -
//! a) * t` is `a`), so such a box is filled with what the end becomes and
//! nothing in it is read. It is asked of the whole brick, before anything is
//! copied or allocated ([`Volume::one_end_in`]), and by [`by_blocks`] of
//! smaller and smaller boxes of it.
//!
//! What an end *becomes* is the map's to say. Coarsening, a resample
//! rescales it to less than an end, and nothing would take that for solid or
//! for empty. So it is put back at the end wherever nothing drawn reads it,
//! once all the bricks are made ([`ends`]).
//!
//! # What is read, a row at a time
//!
//! Where the map takes each axis to itself, as a change of voxel size does,
//! the blend along X of a row of old voxels is the same for every new voxel
//! that lies between the same rows, and so is the blend of two such rows for
//! every one between the same planes. [`by_rows`] makes each once.
//!
//! # To the bit
//!
//! What is stored, brick for brick and bit for bit, is what reading every
//! voxel of every brick stores, the ends put back. The tests hold it to that
//! loop, written out.

use glam::{IVec3, Vec3};
use rayon::prelude::*;

use crate::brick::{
    BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, INSIDE, NARROW_BAND, OUTSIDE, brick_index,
};
use crate::progress::{Shared, Steps};
use crate::region::{FieldRegion, lerp};
use crate::shell::{settled, voxel_of};
use crate::tally::{self, Grid};
use crate::volume::Volume;

// The mask and the paint, which are not blended. See `rebuild/sides.rs`.
pub(crate) mod sides;
// Where coarsening leaves the ends of the band. See `rebuild/ends.rs`.
mod ends;

/// Samples above which a new brick reads through the volume rather than
/// gathering the old field first.
///
/// Four million is 16 MB of `f32` per worker, which is a sensible ceiling for
/// something every core holds at once.
pub(crate) const MAX_GATHERED_SAMPLES: i64 = 4 << 20;

/// The side of the smallest box [`by_blocks`] asks about before it reads.
const LEAST_BLOCK: usize = 4;

const PLANE: usize = BRICK_DIM * BRICK_DIM;

/// Where the voxels of a new lattice lie in an old field, and what a value
/// read there becomes.
pub(crate) trait Placed: Sync {
    /// Where in the old field, in world units, a new voxel is read.
    fn from(&self, voxel: IVec3) -> Vec3;

    /// The world box of the old field that holds [`Placed::from`] of every
    /// new voxel from `lo` to `hi`, but for what the last bits of the
    /// arithmetic can put outside it.
    fn bounds(&self, lo: IVec3, hi: IVec3) -> (Vec3, Vec3);

    /// Every old voxel that a read of the new voxels from `lo` to `hi` is a
    /// blend of: the low and the high corner of a box of them, with nothing
    /// left out for rounding.
    fn reads(&self, lo: IVec3, hi: IVec3) -> (IVec3, IVec3);

    /// What a value read there is on the new lattice, before it is held to
    /// the band.
    fn becomes(&self, read: f32) -> f32;

    /// Work out the brick at `origin` from the old field gathered over it.
    fn fill(&self, origin: IVec3, old: &Gathered<'_>, data: &mut [f32; BRICK_VOXELS]);
}

/// The old field over what one new brick is read from.
pub(crate) struct Gathered<'a> {
    pub region: &'a FieldRegion,
    pub voxel_size: f32,
}

/// What the old volume holds over some region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Coverage {
    /// Nothing but empty space, so the new brick can stay absent.
    Empty,
    /// Nothing but the inside of a solid, so the new brick is a tile.
    Solid,
    /// Contains a surface, or a mixture, so it has to be worked out.
    Surface,
}

impl Volume {
    /// What this volume holds over an inclusive world space box, answered from
    /// the brick structure without sampling.
    pub(crate) fn coverage(&self, minimum: Vec3, maximum: Vec3) -> Coverage {
        let (v_min, v_max) = self.voxel_bounds(minimum, maximum);
        let b_min = BrickCoord::containing(v_min).0;
        let b_max = BrickCoord::containing(v_max).0;

        let mut any_empty = false;
        let mut any_solid = false;
        for bz in b_min.z..=b_max.z {
            for by in b_min.y..=b_max.y {
                for bx in b_min.x..=b_max.x {
                    match self.brick(BrickCoord::new(bx, by, bz)) {
                        None => any_empty = true,
                        Some(Brick::Uniform(value)) if *value <= INSIDE => any_solid = true,
                        // A tile of anything other than fully inside, or a brick
                        // with real values, means there could be a surface here.
                        Some(_) => return Coverage::Surface,
                    }
                    if any_empty && any_solid {
                        return Coverage::Surface;
                    }
                }
            }
        }

        match (any_empty, any_solid) {
            (_, true) => Coverage::Solid,
            _ => Coverage::Empty,
        }
    }

    /// Fill `new` with this field as `placed` puts it there. `low` and `high`
    /// are the world box of the new lattice the field comes to lie in.
    ///
    /// Cost is proportional to the surface, not to the box, and the work runs
    /// across every core. `told` is who is told how far it is, and how many
    /// steps of theirs it is: a share for every brick of the box, so that all
    /// are told whatever the bricks hold.
    pub(crate) fn rebuild_into(
        &self,
        new: &mut Volume,
        (low, high): (Vec3, Vec3),
        placed: &impl Placed,
        told: Option<(&Steps, usize)>,
    ) {
        let voxel_size = new.voxel_size();
        // A margin so the new surface's narrow band has room either side.
        let margin = Vec3::splat(NARROW_BAND * voxel_size * 2.0);
        let first = BrickCoord::containing(((low - margin) / voxel_size).floor().as_ivec3()).0;
        let last = BrickCoord::containing(((high + margin) / voxel_size).ceil().as_ivec3()).0;

        let mut coords = Vec::new();
        for z in first.z..=last.z {
            for y in first.y..=last.y {
                for x in first.x..=last.x {
                    coords.push(BrickCoord::new(x, y, z));
                }
            }
        }

        let shared = told.map(|(steps, of)| Shared::new(steps, of, coords.len()));
        let mut built: Vec<(BrickCoord, Brick)> = coords
            .par_iter()
            // As in `rebuild/sides.rs`: a stopped one does no more.
            .filter(|_| shared.as_ref().is_none_or(Shared::goes_on))
            .map_init(FieldRegion::new, |region, coord| {
                self.rebuilt_brick(*coord, placed, region).map(|brick| (*coord, brick))
            })
            // One passed over is done as well.
            .inspect(|_| shared.iter().for_each(Shared::piece_done))
            .flatten()
            .collect();
        let short = (held(placed, INSIDE), held(placed, OUTSIDE));
        if short != (INSIDE, OUTSIDE) {
            ends::put_back(&mut built, short, || shared.as_ref().is_none_or(Shared::goes_on));
        }
        for (coord, brick) in built {
            new.insert_brick(coord, brick);
        }
        new.mark_everything_dirty();
    }

    /// One brick of the new lattice, or `None` where it is all outside.
    fn rebuilt_brick(
        &self,
        coord: BrickCoord,
        placed: &impl Placed,
        region: &mut FieldRegion,
    ) -> Option<Brick> {
        let (origin, end) = (coord.origin(), coord.max_voxel());

        // Answer the cheap cases from structure alone.
        let (low, high) = placed.bounds(origin, end);
        match self.coverage(low, high) {
            Coverage::Empty => return None,
            Coverage::Solid => return Some(Brick::Uniform(INSIDE)),
            Coverage::Surface => {}
        }

        // Gather the old field over this brick's extent once, then read it
        // from a flat array rather than through the brick map.
        //
        // The region covering one new brick grows with the ratio of the two
        // voxel sizes, though. Refining keeps it small, which is the case that
        // matters, but coarsening by a large factor would ask for a box of
        // billions of samples. Past a limit, read through the volume instead:
        // slower per sample, but a coarsening step has far fewer bricks to
        // fill. Nor is a box that size asked whether it is all one end, which
        // would read more voxels than it could spare.
        let (old_lo, old_hi) = self.voxel_bounds(low, high);
        let gathered = FieldRegion::samples(old_lo, old_hi)
            .is_some_and(|samples| samples <= MAX_GATHERED_SAMPLES);
        if !gathered {
            let mut brick = Brick::dense_filled(OUTSIDE);
            let data = brick.make_dense();
            for z in 0..BRICK_DIM {
                for y in 0..BRICK_DIM {
                    for x in 0..BRICK_DIM {
                        let read = self.sample_world(placed.from(voxel_of(origin, x, y, z)));
                        data[brick_index(x, y, z)] = held(placed, read);
                    }
                }
            }
            return settled(brick);
        }

        let (lo, hi) = placed.reads(origin, end);
        if let Some(value) = self.one_end_in(lo, hi) {
            let becomes = held(placed, value);
            // An end that falls short is an end again where all round the
            // brick is at it too. `ends` would find the same of its voxels:
            // it is asked here to spare most of the inside that, where it
            // does.
            let clear = IVec3::splat(ends::CLEAR);
            let spares = becomes.abs() > ends::WORTH_ASKING;
            let is_end = becomes == value
                || spares && {
                    let (lo, hi) = placed.reads(origin - clear, end + clear);
                    self.one_end_in(lo, hi) == Some(value)
                };
            return match is_end {
                true if value == OUTSIDE => None,
                true => Some(Brick::Uniform(INSIDE)),
                false => Some(Brick::dense_filled(becomes)),
            };
        }

        self.snapshot(old_lo, old_hi, region);
        let mut brick = Brick::dense_filled(OUTSIDE);
        placed.fill(origin, &Gathered { region, voxel_size: self.voxel_size() }, brick.open());
        settled(brick)
    }
}

/// What a value read from the old field is stored as.
#[inline(always)]
fn held(placed: &(impl Placed + ?Sized), read: f32) -> f32 {
    placed.becomes(read).clamp(INSIDE, OUTSIDE)
}

/// [`Placed::fill`] for a map that may turn: [`blocks`] of what was gathered
/// of the old field, a box read from one end of the band alone filled.
pub(crate) fn by_blocks(
    placed: &impl Placed,
    origin: IVec3,
    old: &Gathered<'_>,
    data: &mut [f32; BRICK_VOXELS],
) {
    let one = |lo: IVec3, hi: IVec3| {
        let (from, to) = placed.reads(lo, hi);
        old.region.one_end(from, to).map(|end| held(placed, end))
    };
    let mut read =
        |voxel: IVec3| held(placed, old.region.sample(placed.from(voxel) / old.voxel_size));
    blocks(Grid::Field, origin, data, &one, &mut read);
}

/// A new brick at `origin` halved along each axis into boxes, and those again,
/// down to [`LEAST_BLOCK`] a side. A box of new voxels that are all `one`
/// value is filled with it, and what is left at the last is `read` voxel by
/// voxel. For the field and for the grids beside it ([`sides`]).
pub(crate) fn blocks<T: Copy>(
    grid: Grid,
    origin: IVec3,
    data: &mut [T; BRICK_VOXELS],
    one: &impl Fn(IVec3, IVec3) -> Option<T>,
    read: &mut impl FnMut(IVec3) -> T,
) {
    halved(grid, origin, data, one, read, [0; 3], BRICK_DIM);
}

fn halved<T: Copy>(
    grid: Grid,
    origin: IVec3,
    data: &mut [T; BRICK_VOXELS],
    one: &impl Fn(IVec3, IVec3) -> Option<T>,
    read: &mut impl FnMut(IVec3) -> T,
    corner: [usize; 3],
    side: usize,
) {
    let half = side / 2;
    for eighth in 0..8 {
        let [x, y, z] = std::array::from_fn(|axis| corner[axis] + (eighth >> axis & 1) * half);
        let lo = voxel_of(origin, x, y, z);
        if let Some(value) = one(lo, lo + IVec3::splat(half as i32 - 1)) {
            for z in z..z + half {
                for y in y..y + half {
                    let row = brick_index(x, y, z);
                    data[row..row + half].fill(value);
                }
            }
        } else if half > LEAST_BLOCK {
            halved(grid, origin, data, one, read, [x, y, z], half);
        } else {
            tally::visited(grid, || half * half * half);
            for z in z..z + half {
                for y in y..y + half {
                    for x in x..x + half {
                        data[brick_index(x, y, z)] = read(voxel_of(origin, x, y, z));
                    }
                }
            }
        }
    }
}

/// The side of the boxes [`by_places`] asks about.
const PLACED_BLOCK: usize = 8;

/// A brick worked out for a map that bends: what [`by_blocks`] is to one that
/// does not. A box's corners say nothing sure of where its middle came from,
/// so where in the world each voxel of a small box is read is worked out first
/// (`from`), and the box asked about is the one round those places.
pub(crate) fn by_places(
    old: &Volume,
    origin: IVec3,
    from: impl Fn(IVec3) -> Vec3,
    data: &mut [f32; BRICK_VOXELS],
) {
    const SIDE: usize = PLACED_BLOCK;
    let voxel = |place: Vec3| (place / old.voxel_size()).floor().as_ivec3();
    let mut sampler = old.sampler();
    let mut places = [[Vec3::ZERO; SIDE]; SIDE * SIDE];
    for block in 0..(BRICK_DIM / SIDE).pow(3) {
        let blocks = BRICK_DIM / SIDE;
        let [x, y, z] = [block % blocks, block / blocks % blocks, block / (blocks * blocks)]
            .map(|at| at * SIDE);
        let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        let mut finite = true;
        for (line, row) in places.iter_mut().enumerate() {
            for (step, place) in row.iter_mut().enumerate() {
                *place = from(voxel_of(origin, x + step, y + line % SIDE, z + line / SIDE));
                finite &= place.is_finite();
                (low, high) = (low.min(*place), high.max(*place));
            }
        }
        let end = finite.then(|| old.one_end_in(voxel(low), voxel(high) + IVec3::ONE)).flatten();
        if end.is_none() {
            tally::visited(Grid::Field, || SIDE * SIDE * SIDE);
        }
        for (line, row) in places.iter().enumerate() {
            let start = brick_index(x, y + line % SIDE, z + line / SIDE);
            let out = &mut data[start..start + SIDE];
            match end {
                Some(end) => out.fill(end),
                None => out
                    .iter_mut()
                    .zip(row)
                    .for_each(|(out, place)| *out = sampler.sample(*place).clamp(INSIDE, OUTSIDE)),
            }
        }
    }
}

/// For each of a brick's voxels along one axis, the lower of the two old
/// voxels it lies between and how far it is from that one to the next.
pub(crate) type Along = [(i32, f32); BRICK_DIM];

/// [`Placed::fill`] for a map that takes each axis to itself, given what it
/// does along each: the blend [`FieldRegion::sample`] makes, along X, then Y,
/// then Z, each row and each plane of it made once for all that lie between
/// the same two.
pub(crate) fn by_rows(
    placed: &impl Placed,
    [across, up, deep]: &[Along; 3],
    region: &FieldRegion,
    data: &mut [f32; BRICK_VOXELS],
) {
    tally::visited(Grid::Field, || BRICK_VOXELS);
    let (lo, hi) = region.bounds();
    let mut planes = Two::<PLANE>::new();
    for (out, (z, t)) in data.as_chunks_mut::<PLANE>().0.iter_mut().zip(deep) {
        let (below, above) = planes.at(*z, |z, plane| {
            let mut rows = Two::<BRICK_DIM>::new();
            for (out, (y, t)) in plane.as_chunks_mut::<BRICK_DIM>().0.iter_mut().zip(up) {
                let (below, above) = rows.at(*y, |y, row| {
                    let old = region.row(lo.x, hi.x, y, z);
                    for (out, (x, t)) in row.iter_mut().zip(across) {
                        let x = (x - lo.x) as usize;
                        *out = lerp(old[x], old[x + 1], *t);
                    }
                });
                for ((out, a), b) in out.iter_mut().zip(below).zip(above) {
                    *out = lerp(*a, *b, *t);
                }
            }
        });
        for ((out, a), b) in out.iter_mut().zip(below).zip(above) {
            *out = held(placed, lerp(*a, *b, *t));
        }
    }
}

/// Two lines of values next to each other, kept while the next to be read
/// lies between the same two or one further on.
struct Two<const N: usize> {
    low: Option<i32>,
    lines: [[f32; N]; 2],
}

impl<const N: usize> Two<N> {
    fn new() -> Self {
        Two { low: None, lines: [[0.0; N]; 2] }
    }

    /// The lines at `low` and one above it, `make` making those not kept.
    fn at(&mut self, low: i32, mut make: impl FnMut(i32, &mut [f32; N])) -> (&[f32; N], &[f32; N]) {
        let [below, above] = &mut self.lines;
        if self.low != Some(low) {
            if self.low == Some(low - 1) {
                std::mem::swap(below, above);
            } else {
                make(low, below);
            }
            make(low + 1, above);
            self.low = Some(low);
        }
        (below, above)
    }
}

#[cfg(test)]
mod tests;
