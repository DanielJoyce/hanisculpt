// SPDX-License-Identifier: AGPL-3.0-only

//! The voxels of a brick that matter to an edit, as bits (issue 667).
//!
//! [`super::settled`] reads a brick into rows of bits to say which voxels a
//! brush can pass over. The same rows say which voxels an edit of the paint
//! has any business with, and there they are few: paint lies in the narrow
//! band, six voxels of a brick's thirty-two, and what a stroke has just
//! brought into the band is a skin of it. Two edits used to ask it of a voxel
//! at a time, each voxel finding its brick in the volume's map and a merge
//! asking twenty-seven of them:
//!
//! - what of another body's paint lies on that body's surface, which a merge
//!   brings ([`Volume::material_in`]);
//! - what has come into the band since the open stroke began, which paint is
//!   carried onto ([`Volume::new_in_band`]).
//!
//! Here each brick is found once ([`Near`]) and read a row at a time. The
//! bits are worked out where they are asked for and none are kept: a brush
//! that asks for neither pays for neither.

use glam::IVec3;

use super::settled::{Bits, DIM, NO_BITS, below_nought, in_band, worn};
use super::{Held, Volume};
use crate::brick::{Brick, BrickCoord};
use crate::paint::field::PaintField;

/// Something of a brick and of each of the 26 round it, looked up once.
pub(crate) struct Near<T> {
    /// The low corner of the first of them.
    low: IVec3,
    /// `(dx + 1) + (dy + 1) * 3 + (dz + 1) * 9`, as `settled::Around` is.
    around: [T; 27],
}

impl<T: Copy> Near<T> {
    pub(crate) fn round(coord: BrickCoord, mut find: impl FnMut(BrickCoord) -> T) -> Self {
        Near {
            low: coord.origin() - IVec3::splat(DIM as i32),
            around: std::array::from_fn(|index| {
                let index = index as i32;
                let step = IVec3::new(index % 3, index / 3 % 3, index / 9) - IVec3::ONE;
                find(BrickCoord(coord.0 + step))
            }),
        }
    }

    pub(crate) fn any(&self, test: impl Fn(T) -> bool) -> bool {
        self.around.iter().any(|one| test(*one))
    }

    /// What the brick `voxel` is in was found to have, and where in that
    /// brick the voxel is. The voxel is no more than a brick from the one in
    /// the middle.
    #[inline]
    pub(crate) fn of(&self, voxel: IVec3) -> (T, usize) {
        let at = voxel - self.low;
        debug_assert!(at.cmpge(IVec3::ZERO).all() && at.cmplt(IVec3::splat(3 * DIM as i32)).all());
        let (x, y, z) = (at.x as usize, at.y as usize, at.z as usize);
        (
            self.around[x / DIM + y / DIM * 3 + z / DIM * 9],
            x % DIM + (y % DIM) * DIM + (z % DIM) * DIM * DIM,
        )
    }
}

impl Near<Held<'_>> {
    /// The field at a voxel.
    #[inline]
    pub(crate) fn distance(&self, voxel: IVec3) -> f32 {
        match self.of(voxel) {
            (Held::Uniform(value), _) => value,
            (Held::Dense(values), index) => values[index],
        }
    }
}

/// The index in a brick of each voxel whose bit is set, in order.
pub(crate) fn voxels(bits: &Bits) -> impl Iterator<Item = usize> {
    bits.iter().enumerate().flat_map(|(line, bits)| {
        let mut left = *bits;
        std::iter::from_fn(move || {
            let x = (left != 0).then(|| left.trailing_zeros() as usize)?;
            left &= left - 1;
            Some(line * DIM + x)
        })
    })
}

/// A row of a brick as bits: `row` of its values, or the same bit throughout
/// for a brick of one value, which `one` says of that value.
#[inline]
fn row_of(held: Held<'_>, line: usize, row: impl Fn(&[f32; DIM]) -> u32, one: bool) -> u32 {
    match held {
        Held::Uniform(_) => {
            if one {
                u32::MAX
            } else {
                0
            }
        }
        Held::Dense(values) => row(&values.as_chunks::<DIM>().0[line]),
    }
}

/// What [`row_of`] is told of a brick of one value.
fn of_one(held: Held<'_>, test: impl Fn(f32) -> bool) -> bool {
    matches!(held, Held::Uniform(value) if test(value))
}

impl Volume {
    /// The field of a brick and the bricks round it.
    pub(crate) fn field_near(&self, coord: BrickCoord) -> Near<Held<'_>> {
        Near::round(coord, |coord| Held::of(self.bricks.get(&coord)))
    }

    /// The voxels of a brick that paint can lie on this body's surface at:
    /// [`Volume::has_material_at`] asked of the whole brick. `None` where
    /// there are none.
    pub(crate) fn material_in(&self, coord: BrickCoord) -> Option<Bits> {
        let own = Held::of(self.bricks.get(&coord));
        let one = of_one(own, PaintField::paintable);
        let mut found = NO_BITS;
        for (line, bits) in found.iter_mut().enumerate() {
            *bits = row_of(own, line, in_band, one);
        }
        if found.iter().all(|bits| *bits == 0) {
            return None;
        }
        // Solid within a voxel is not (clear and so is all within a voxel).
        let near = self.field_near(coord);
        let solid = near.around.map(|held| of_one(held, |value| value < 0.0));
        let mut clear = NO_BITS;
        worn(1, &mut clear, |brick, line| {
            // Of the bricks to either side along the row only the voxel at
            // the shared face is within reach, and only it is read.
            let end = |x: usize| match near.around[brick] {
                Held::Uniform(_) => u32::from(solid[brick]) << x,
                Held::Dense(values) => u32::from(values[line * DIM + x] < 0.0) << x,
            };
            !match brick % 3 {
                0 => end(DIM - 1),
                2 => end(0),
                _ => row_of(near.around[brick], line, below_nought, solid[brick]),
            }
        });
        let mut any = 0;
        for (bits, clear) in found.iter_mut().zip(&clear) {
            *bits &= !clear;
            any |= *bits;
        }
        (any != 0).then_some(found)
    }

    /// Whether the open stroke has changed the field of a brick. In one that
    /// it has not, nothing is new.
    pub(crate) fn changed_by_stroke(&self, coord: BrickCoord) -> bool {
        self.recorder.as_ref().is_some_and(|recorder| recorder.contains_key(&coord))
    }

    /// The voxels of a brick, in the box `lo..=hi`, that are in the band and
    /// were not when the open stroke began. `None` where there are none, as
    /// in a brick that holds one value now.
    pub(crate) fn new_in_band(&self, coord: BrickCoord, lo: IVec3, hi: IVec3) -> Option<Bits> {
        if !self.changed_by_stroke(coord) {
            return None;
        }
        let now @ Some(Brick::Dense(_)) = self.bricks.get(&coord) else {
            return None;
        };
        let (now, was) = (Held::of(now), Held::of(self.brick_before(coord)));
        let was_one = of_one(was, PaintField::paintable);
        let from = (lo - coord.origin()).max(IVec3::ZERO).as_usizevec3();
        let to = hi.min(coord.max_voxel()) - coord.origin();
        if to.cmplt(from.as_ivec3()).any() {
            return None;
        }
        let to = to.as_usizevec3();
        let along = u32::MAX << from.x & u32::MAX >> (DIM - 1 - to.x);
        let mut found = NO_BITS;
        let mut any = 0;
        for z in from.z..=to.z {
            for y in from.y..=to.y {
                let line = y + z * DIM;
                let bits = row_of(now, line, in_band, false) & along;
                if bits != 0 {
                    found[line] = bits & !row_of(was, line, in_band, was_one);
                    any |= found[line];
                }
            }
        }
        (any != 0).then_some(found)
    }
}

#[cfg(test)]
mod tests;
