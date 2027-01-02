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
//! A third is asked of a box and not of a brick, by a field being rebuilt on
//! another lattice (`crate::rebuild`): whether all a new brick would be read
//! from is the same end of the band ([`Volume::one_end_in`], and
//! [`FieldRegion::one_end`] of a copy).
//!
//! Here each brick is found once ([`Near`]) and read a row at a time. The
//! bits are worked out where they are asked for and none are kept: a brush
//! that asks for neither pays for neither.

use glam::{IVec3, Vec4};

use super::settled::{Bits, DIM, NO_BITS, all_at, below_nought, ends, in_band, worn};
use super::{Held, Volume};
use crate::brick::{Brick, BrickCoord, INSIDE, OUTSIDE};
use crate::paint::field::PaintField;
use crate::region::FieldRegion;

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

    /// All twenty-seven, in the order `settled::settled_lines` takes them.
    pub(crate) fn all(&self) -> &[T; 27] {
        &self.around
    }

    pub(crate) fn any(&self, test: impl Fn(T) -> bool) -> bool {
        self.around.iter().any(|one| test(*one))
    }

    /// What the brick `voxel` is in was found to have, and where in that
    /// brick the voxel is. The voxel is no more than a brick from the one in
    /// the middle.
    #[inline]
    pub(crate) fn of(&self, voxel: IVec3) -> (T, usize) {
        self.at(self.place(voxel))
    }

    /// Where such a voxel is, for one that is asked of several things found
    /// round the same brick.
    #[inline]
    pub(crate) fn place(&self, voxel: IVec3) -> Place {
        let at = voxel - self.low;
        debug_assert!(at.cmpge(IVec3::ZERO).all() && at.cmplt(IVec3::splat(3 * DIM as i32)).all());
        let (x, y, z) = (at.x as usize, at.y as usize, at.z as usize);
        Place {
            brick: x / DIM + y / DIM * 3 + z / DIM * 9,
            index: x % DIM + (y % DIM) * DIM + (z % DIM) * DIM * DIM,
        }
    }

    /// [`Near::of`] the voxel at a place.
    #[inline]
    pub(crate) fn at(&self, place: Place) -> (T, usize) {
        (self.around[place.brick], place.index)
    }
}

/// Where a voxel is in the bricks a [`Near`] is of.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    brick: usize,
    index: usize,
}

/// Which of the twenty-seven is the brick in the middle.
pub(crate) const MIDDLE: usize = 13;

impl<T: Copy> Near<Held<'_, T>> {
    /// What the voxel at a place holds.
    #[inline]
    pub(crate) fn held(&self, place: Place) -> T {
        match self.at(place) {
            (Held::Uniform(value), _) => value,
            (Held::Dense(values), index) => values[index],
        }
    }
}

impl Near<Held<'_>> {
    /// The field at a voxel.
    #[inline]
    pub(crate) fn distance(&self, voxel: IVec3) -> f32 {
        self.held(self.place(voxel))
    }

    /// The field at four voxels in a row along X, the first at `voxel`.
    #[inline]
    pub(crate) fn four(&self, voxel: IVec3) -> Vec4 {
        let (held, index) = self.of(voxel);
        if index % DIM > DIM - 4 {
            // The row goes on into the brick beside.
            let at = |x| self.distance(voxel + IVec3::X * x);
            return Vec4::new(at(0), at(1), at(2), at(3));
        }
        match held {
            Held::Uniform(value) => Vec4::splat(value),
            Held::Dense(values) => Vec4::from_slice(&values[index..index + 4]),
        }
    }
}

/// `value`, if it is an end of the band.
fn an_end(value: f32) -> Option<f32> {
    (value == INSIDE || value == OUTSIDE).then_some(value)
}

/// The bits of a row of a brick from voxel `from` to voxel `to`.
#[inline]
fn along(from: usize, to: usize) -> u32 {
    u32::MAX << from & u32::MAX >> (DIM - 1 - to)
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
pub(crate) fn row_of<T>(
    held: Held<'_, T>,
    line: usize,
    row: impl Fn(&[T; DIM]) -> u32,
    one: bool,
) -> u32 {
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
        let mut found = self.band_of(coord, lo, hi)?;
        let was = Held::of(self.brick_before(coord));
        let was_one = of_one(was, PaintField::paintable);
        let mut any = 0;
        for (line, bits) in found.iter_mut().enumerate() {
            if *bits != 0 {
                *bits &= !row_of(was, line, in_band, was_one);
                any |= *bits;
            }
        }
        (any != 0).then_some(found)
    }

    /// The voxels of a brick, in the box `lo..=hi`, that are in the band.
    /// `None` where there are none, as in a brick that holds one value.
    pub(crate) fn band_of(&self, coord: BrickCoord, lo: IVec3, hi: IVec3) -> Option<Bits> {
        let now @ Some(Brick::Dense(_)) = self.bricks.get(&coord) else {
            return None;
        };
        let now = Held::of(now);
        let from = (lo - coord.origin()).max(IVec3::ZERO).as_usizevec3();
        let to = hi.min(coord.max_voxel()) - coord.origin();
        if to.cmplt(from.as_ivec3()).any() {
            return None;
        }
        let to = to.as_usizevec3();
        let along = along(from.x, to.x);
        let mut found = NO_BITS;
        let mut any = 0;
        for z in from.z..=to.z {
            for y in from.y..=to.y {
                let line = y + z * DIM;
                found[line] = row_of(now, line, in_band, false) & along;
                any |= found[line];
            }
        }
        (any != 0).then_some(found)
    }
}

impl Volume {
    /// The end of the band that every voxel from `lo` to `hi` holds, both
    /// included, or `None` where they do not all hold the one. A brick that is
    /// not there holds [`OUTSIDE`]. Anything past an end, or not a number, is
    /// no end.
    ///
    /// It stops at the first row that says no, so a box with surface in it
    /// costs a part of a look and a box without costs a row's bits for each
    /// row of the detailed bricks it reaches into.
    pub(crate) fn one_end_in(&self, lo: IVec3, hi: IVec3) -> Option<f32> {
        debug_assert!(lo.cmple(hi).all(), "a box from {lo} to {hi} is no box");
        let held = |coord| Held::of(self.bricks.get(&coord));
        let first = BrickCoord::containing(lo);
        let end = an_end(match held(first) {
            Held::Uniform(value) => value,
            Held::Dense(values) => {
                let at = (lo - first.origin()).as_usizevec3();
                values[at.x + at.y * DIM + at.z * DIM * DIM]
            }
        })?;
        let last = BrickCoord::containing(hi);
        for z in first.0.z..=last.0.z {
            for y in first.0.y..=last.0.y {
                for x in first.0.x..=last.0.x {
                    let coord = BrickCoord::new(x, y, z);
                    let values = match held(coord) {
                        Held::Uniform(value) if value == end => continue,
                        Held::Uniform(_) => return None,
                        Held::Dense(values) => values.as_chunks::<DIM>().0,
                    };
                    let origin = coord.origin();
                    let from = (lo.max(origin) - origin).as_usizevec3();
                    let to = (hi.min(coord.max_voxel()) - origin).as_usizevec3();
                    let along = along(from.x, to.x);
                    for z in from.z..=to.z {
                        for row in &values[z * DIM + from.y..=z * DIM + to.y] {
                            let (inside, outside) = ends(row);
                            let at_end = if end == INSIDE { inside } else { outside };
                            if at_end & along != along {
                                return None;
                            }
                        }
                    }
                }
            }
        }
        Some(end)
    }
}

impl FieldRegion {
    /// [`Volume::one_end_in`] asked of a copy. What lies past the copy reads
    /// as its edge, as it does to [`FieldRegion::get`].
    pub(crate) fn one_end(&self, lo: IVec3, hi: IVec3) -> Option<f32> {
        let (least, most) = self.bounds();
        let (lo, hi) = (lo.clamp(least, most), hi.clamp(least, most));
        let end = an_end(self.get(lo))?;
        let one =
            (lo.z..=hi.z).all(|z| (lo.y..=hi.y).all(|y| all_at(self.row(lo.x, hi.x, y, z), end)));
        one.then_some(end)
    }
}

#[cfg(test)]
mod tests;
