// SPDX-License-Identifier: AGPL-3.0-only

//! Reading the field between its voxels with the brick it is in held, so
//! that a run of reads near each other finds it once (issue 54).
//!
//! A read is of the eight voxels round a point, and a gradient is six
//! reads. With the brick of each voxel found in the volume's map, that is
//! eight lookups and forty-eight, each a division on three axes and a hash.
//! Most of them find the same brick: the eight voxels round a point are all
//! in one brick for 31 of every 32 places along each axis, which is 91
//! reads in a hundred (arithmetic: `(31/32)^3`), and the work that reads
//! the field most (the pick's march, the ring's walk, a lent body's or a
//! stamp's shape read voxel by voxel) reads one place and then the next one
//! over.
//!
//! A [`Sampler`] keeps the brick it last found. Where the eight voxels are
//! all in it, it reads them with no lookup; where they are all in one
//! other brick, it looks that one up and keeps it; where they straddle a
//! face, it reads the ones in the brick it keeps and looks the others up,
//! a brick once. What it answers is to the bit what eight
//! [`Volume::sample_voxel`] blended in x, then y, then z answer, which its
//! tests hold it to: the floor is [`crate::region`]'s, which is `floor` to
//! the bit. One exception, which no caller can see: at a point that is not
//! a number both answer something that is not a number, and not always the
//! same one.
//!
//! [`Volume::sample_world`], [`Volume::gradient_world`] and the two of the
//! field before the stroke make a sampler for the one call (issue 650), so
//! that a read is one lookup where its voxels are in one brick.
//!
//! It borrows the volume, so the borrow checker sees that no edit comes
//! between two reads. It is not shared between threads: work on many
//! threads takes one a thread, or one a read where the thread cannot keep
//! it (a [`crate::solid::Solid`] is asked from a closure every thread
//! shares), which is what the volume's own reads do.

use glam::{IVec3, Vec3};

use super::altered::{Row, row_at};
use super::{Volume, lerp};
use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, OUTSIDE, brick_index};
use crate::region::floor_parts;

/// What a brick holds, as a read sees it: one value for every voxel (an
/// absent brick, which reads as [`OUTSIDE`], or a uniform one), or an
/// array. Of the field if nothing else is said, and the same of a brick of
/// mask or of paint (`GridBrick::held`).
#[derive(Clone, Copy)]
pub enum Held<'a, T = f32> {
    Uniform(T),
    Dense(&'a [T; BRICK_VOXELS]),
}

impl<'a> Held<'a> {
    /// What `brick` holds, one that is not there among them.
    #[inline]
    pub(crate) fn of(brick: Option<&'a Brick>) -> Self {
        match brick {
            None => Held::Uniform(OUTSIDE),
            Some(Brick::Uniform(value)) => Held::Uniform(*value),
            Some(Brick::Dense(values)) => Held::Dense(values),
        }
    }
}

impl<T: Copy> Held<'_, T> {
    /// The row that begins at `index` of the brick's voxels.
    #[inline]
    pub(super) fn row(self, index: usize) -> Row<T> {
        match self {
            Held::Uniform(value) => [value; BRICK_DIM],
            Held::Dense(values) => *row_at(values, index),
        }
    }

    /// The value at a voxel local to the brick.
    #[inline(always)]
    pub fn at(self, local: IVec3) -> T {
        match self {
            Held::Uniform(value) => value,
            Held::Dense(values) => {
                values[brick_index(local.x as usize, local.y as usize, local.z as usize)]
            }
        }
    }
}

/// Where in a brick the low corner of the eight voxels round a point may be
/// for all eight to be in it: 0 to `BRICK_DIM - 2` on every axis.
const LAST_LOW: u32 = BRICK_DIM as u32 - 1;

/// Steps through a brick's array to the other seven voxels of a cell.
const STEP_Y: usize = BRICK_DIM;
const STEP_Z: usize = BRICK_DIM * BRICK_DIM;

/// A reader of a volume's field between its voxels that keeps the brick it
/// last found. See the module documentation.
pub struct Sampler<'a> {
    volume: &'a Volume,
    /// Reads the field as it was before the open stroke
    /// ([`Volume::sample_world_before`]) and not as it is.
    before: bool,
    /// The origin of the brick kept, and what it holds; `None` before the
    /// first read.
    held: Option<(IVec3, Held<'a>)>,
}

impl Volume {
    /// A [`Sampler`] of this volume's field as it is, for a run of what
    /// [`Volume::sample_world`] and [`Volume::gradient_world`] answer once.
    pub fn sampler(&self) -> Sampler<'_> {
        Sampler { volume: self, before: false, held: None }
    }

    /// A [`Sampler`] of this volume's field as it was before the open
    /// stroke, for a run of what [`Volume::sample_world_before`] and
    /// [`Volume::gradient_world_before`] answer once.
    pub fn sampler_before(&self) -> Sampler<'_> {
        Sampler { volume: self, before: true, held: None }
    }
}

impl<'a> Sampler<'a> {
    /// The volume read.
    #[inline]
    pub fn volume(&self) -> &'a Volume {
        self.volume
    }

    /// What the brick at `coord` holds, looked up.
    #[inline]
    fn find(&self, coord: BrickCoord) -> Held<'a> {
        #[cfg(test)]
        tests::LOOKUPS.with(|lookups| lookups.set(lookups.get() + 1));
        let brick = if self.before {
            self.volume.brick_before(coord)
        } else {
            self.volume.bricks.get(&coord)
        };
        Held::of(brick)
    }

    /// The brick at `coord`, kept from here on.
    #[inline]
    fn hold(&mut self, coord: BrickCoord) -> Held<'a> {
        let found = self.find(coord);
        self.held = Some((coord.origin(), found));
        found
    }

    /// Whether the brick at `coord` holds one value at every voxel, and
    /// which, in the field the sampler reads, with the brick kept: for a
    /// sampler of the field as it is, [`Volume::brick_fill`].
    #[inline]
    pub(crate) fn fill(&mut self, coord: BrickCoord) -> Option<f32> {
        let held = match self.held {
            Some((origin, held)) if origin == coord.origin() => held,
            _ => self.hold(coord),
        };
        match held {
            Held::Uniform(value) => Some(value),
            Held::Dense(_) => None,
        }
    }

    /// The eight voxels round the cell whose low corner is `low`, in the
    /// order [`Sampler::sample`] blends them: x fastest, then y, then z.
    #[inline(always)]
    fn corners(&mut self, low: IVec3) -> [f32; 8] {
        let (origin, held) = match self.held {
            Some((origin, held)) if Self::inside(low.wrapping_sub(origin)) => (origin, held),
            _ => {
                let coord = BrickCoord::containing(low);
                if !Self::inside(low - coord.origin()) {
                    return self.straddling(low);
                }
                (coord.origin(), self.hold(coord))
            }
        };
        let local = low - origin;
        match held {
            Held::Uniform(value) => [value; 8],
            Held::Dense(values) => {
                let at = brick_index(local.x as usize, local.y as usize, local.z as usize);
                [
                    values[at],
                    values[at + 1],
                    values[at + STEP_Y],
                    values[at + STEP_Y + 1],
                    values[at + STEP_Z],
                    values[at + STEP_Z + 1],
                    values[at + STEP_Z + STEP_Y],
                    values[at + STEP_Z + STEP_Y + 1],
                ]
            }
        }
    }

    /// Whether a cell whose low corner is `local` to a brick is all in it.
    #[inline(always)]
    fn inside(local: IVec3) -> bool {
        (local.x as u32) < LAST_LOW && (local.y as u32) < LAST_LOW && (local.z as u32) < LAST_LOW
    }

    /// [`Sampler::corners`] of a cell across a face, an edge or a corner of
    /// a brick: each voxel from the brick kept where it is in it, and the
    /// others looked up, each brick once. The brick kept stays kept.
    #[cold]
    fn straddling(&mut self, low: IVec3) -> [f32; 8] {
        // A cell is in at most eight bricks, and the brick kept may be none
        // of them.
        let mut found: [(IVec3, Held<'a>); 9] = [(IVec3::ZERO, Held::Uniform(OUTSIDE)); 9];
        let mut count = 0;
        if let Some(held) = self.held {
            found[0] = held;
            count = 1;
        }
        let mut corners = [0.0; 8];
        for (index, corner) in corners.iter_mut().enumerate() {
            let offset = IVec3::new(index as i32 & 1, (index as i32 >> 1) & 1, index as i32 >> 2);
            // As `sample_voxel` adds it, so that past the end of an `i32`
            // this does what that does.
            let voxel = low + offset;
            let coord = BrickCoord::containing(voxel);
            let origin = coord.origin();
            let held = match found[..count].iter().find(|(at, _)| *at == origin) {
                Some((_, held)) => *held,
                None => {
                    let held = self.find(coord);
                    found[count] = (origin, held);
                    count += 1;
                    held
                }
            };
            *corner = held.at(voxel - origin);
        }
        if self.held.is_none() {
            // The brick of the first voxel, which is the first found.
            self.held = Some(found[0]);
        }
        corners
    }

    /// The field at a world space point, interpolated between its voxels:
    /// what [`Volume::sample_world`] answers, or
    /// [`Volume::sample_world_before`] for a sampler of the field as it was.
    #[inline]
    pub fn sample(&mut self, point: Vec3) -> f32 {
        let grid = point / self.volume.voxel_size;
        let (x, fx) = floor_parts(grid.x);
        let (y, fy) = floor_parts(grid.y);
        let (z, fz) = floor_parts(grid.z);
        let frac = grid - Vec3::new(fx, fy, fz);
        let [c000, c100, c010, c110, c001, c101, c011, c111] = self.corners(IVec3::new(x, y, z));

        let x00 = lerp(c000, c100, frac.x);
        let x10 = lerp(c010, c110, frac.x);
        let x01 = lerp(c001, c101, frac.x);
        let x11 = lerp(c011, c111, frac.x);

        let y0 = lerp(x00, x10, frac.y);
        let y1 = lerp(x01, x11, frac.y);
        lerp(y0, y1, frac.z)
    }

    /// The surface's normal at a world space point, from central
    /// differences: what [`Volume::gradient_world`] answers, or
    /// [`Volume::gradient_world_before`] for a sampler of the field as it
    /// was. `Vec3::Y` where the field is flat.
    #[inline]
    pub fn gradient(&mut self, point: Vec3) -> Vec3 {
        let h = self.volume.voxel_size;
        let gradient = Vec3::new(
            self.sample(point + Vec3::X * h) - self.sample(point - Vec3::X * h),
            self.sample(point + Vec3::Y * h) - self.sample(point - Vec3::Y * h),
            self.sample(point + Vec3::Z * h) - self.sample(point - Vec3::Z * h),
        );
        gradient.try_normalize().unwrap_or(Vec3::Y)
    }
}

#[cfg(test)]
#[path = "sampler_tests.rs"]
mod tests;
