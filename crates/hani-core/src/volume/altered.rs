// SPDX-License-Identifier: AGPL-3.0-only

//! What a write changed of one brick, which is what is marked for the
//! remesh (issue 508).
//!
//! A write covers a box, a brush's or a whole brick, and changes some of it.
//! A mesh reads [`crate::mesh::MESH_REACH`] voxels past its own brick, so
//! where in a brick the change is decides how many of the twenty-six round
//! it are meshed again: none for a change in the middle. A writer of the
//! field, the mask or the paint marks by an [`Altered`] and not by the box
//! it was given.
//!
//! The box round what changed, and not a list of it. Two changes at two
//! edges of a brick mark the brick at the corner between them, which may be
//! drawn as it was.

use glam::IVec3;

use super::side_write::GridBrick;
use super::{Held, Volume};
use crate::brick::{BRICK_DIM, Brick, BrickCoord, brick_index};

/// The box round the voxels of one brick that a write changed, inclusive and
/// in the world's voxels, or [`Altered::NONE`].
///
/// Changed means changed to the bit: a nought of the other sign is a change,
/// since it is one that undo puts back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Altered {
    lo: IVec3,
    hi: IVec3,
}

/// A row of a brick along X.
pub(crate) type Row<T> = [T; BRICK_DIM];

impl Altered {
    /// The write left every voxel as it was.
    pub(crate) const NONE: Altered = Altered { lo: IVec3::MAX, hi: IVec3::MIN };

    #[inline]
    pub(crate) fn is_none(&self) -> bool {
        self.lo.x > self.hi.x
    }

    /// The box, first voxel and last; `None` for [`Altered::NONE`].
    #[inline]
    pub(crate) fn span(&self) -> Option<(IVec3, IVec3)> {
        (!self.is_none()).then_some((self.lo, self.hi))
    }

    /// Every voxel of the brick at `coord`.
    pub(crate) fn whole(coord: BrickCoord) -> Altered {
        Altered { lo: coord.origin(), hi: coord.max_voxel() }
    }

    /// What of this box is in the inclusive box `lo..=hi`.
    pub(crate) fn within(&self, lo: IVec3, hi: IVec3) -> Altered {
        let (lo, hi) = (self.lo.max(lo), self.hi.min(hi));
        if lo.cmple(hi).all() { Altered { lo, hi } } else { Altered::NONE }
    }

    /// Grow this box to hold `other` as well.
    pub(crate) fn take_in(&mut self, other: Altered) {
        self.lo = self.lo.min(other.lo);
        self.hi = self.hi.max(other.hi);
    }

    /// Whether the inclusive box `lo..=hi` is in this one already, so that
    /// what a write changes there need not be looked for.
    #[inline]
    pub(crate) fn holds(&self, lo: IVec3, hi: IVec3) -> bool {
        self.lo.cmple(lo).all() && self.hi.cmpge(hi).all()
    }

    /// Take in what a write changed of one row: `was` and `is` are all of it
    /// before and after, and `start` is its first voxel.
    #[inline]
    pub(crate) fn row<T: bytemuck::NoUninit>(&mut self, start: IVec3, was: &Row<T>, is: &Row<T>) {
        if let Some(first) = (0..BRICK_DIM).find(|&x| differ(&was[x], &is[x])) {
            let last = (first..BRICK_DIM).rev().find(|&x| differ(&was[x], &is[x]));
            self.lo = self.lo.min(start + IVec3::X * first as i32);
            self.hi = self.hi.max(start + IVec3::X * last.unwrap_or(first) as i32);
        }
    }

    /// What is not the same in `was` and `is`, the brick at `coord` before a
    /// write and after it. Voxels that two bodies share are not read.
    ///
    /// Looked for from each face of the brick inward and no further than the
    /// first change, so that a brick changed all over, as most are that a cut
    /// drops or a merge brings, is told from a few of its rows. A walk over
    /// every voxel took longer than the remesh it saved (issue 508).
    pub(crate) fn between<T: bytemuck::NoUninit>(
        coord: BrickCoord,
        was: Held<'_, T>,
        is: Held<'_, T>,
    ) -> Altered {
        match (&was, &is) {
            (Held::Uniform(was), Held::Uniform(is)) if !differ(was, is) => return Altered::NONE,
            (Held::Uniform(_), Held::Uniform(_)) => {
                return Altered::whole(coord);
            }
            (Held::Dense(was), Held::Dense(is)) if std::ptr::eq(*was, *is) => {
                return Altered::NONE;
            }
            _ => {}
        }
        let (was, is) = (Rows::of(was), Rows::of(is));
        let row = |y: usize, z: usize| any_differ(was.at(y, z), is.at(y, z));
        let layer = |z: &usize| (0..BRICK_DIM).any(|y| row(y, *z));
        let Some(front) = (0..BRICK_DIM).find(layer) else {
            return Altered::NONE;
        };
        let back = (front..BRICK_DIM).rev().find(layer).unwrap_or(front);
        let line = |y: &usize| (front..=back).any(|z| row(*y, z));
        let low = (0..BRICK_DIM).find(line).unwrap_or(0);
        let high = (low..BRICK_DIM).rev().find(line).unwrap_or(low);
        // Across: the first voxel changed, and one past the last.
        let (mut first, mut past) = (BRICK_DIM, 0);
        for (z, y) in (front..=back).flat_map(|z| (low..=high).map(move |y| (z, y))) {
            if first == 0 && past == BRICK_DIM {
                break;
            }
            let (was, is) = (was.at(y, z), is.at(y, z));
            // What is outside the box so far is asked for whole: most rows
            // have no change there.
            if any_differ(&was[..first], &is[..first]) {
                first = (0..first).find(|&x| differ(&was[x], &is[x])).unwrap_or(first);
            }
            if any_differ(&was[past..], &is[past..]) {
                past = (past..BRICK_DIM)
                    .rev()
                    .find(|&x| differ(&was[x], &is[x]))
                    .map_or(past, |x| x + 1);
            }
        }
        let at = |x: usize, y: usize, z: usize| {
            coord.origin() + IVec3::new(x as i32, y as i32, z as i32)
        };
        Altered { lo: at(first, low, front), hi: at(past - 1, high, back) }
    }

    /// [`Altered::between`] of a brick of the field, `None` for one that is
    /// not there.
    pub(crate) fn of_field(coord: BrickCoord, was: Option<&Brick>, is: Option<&Brick>) -> Altered {
        Altered::between(coord, Held::of(was), Held::of(is))
    }

    /// The same of a brick of the mask or of the paint.
    pub(crate) fn of_side<B: GridBrick>(
        coord: BrickCoord,
        was: Option<&B>,
        is: Option<&B>,
    ) -> Altered {
        let absent = Held::Uniform(B::ABSENT);
        Altered::between(coord, was.map_or(absent, B::held), is.map_or(absent, B::held))
    }
}

/// Whether a write changed a voxel, to the bit.
#[inline]
fn differ<T: bytemuck::NoUninit>(was: &T, is: &T) -> bool {
    bytemuck::bytes_of(was) != bytemuck::bytes_of(is)
}

/// The same of voxels that lie together, as one compare of memory.
#[inline]
fn any_differ<T: bytemuck::NoUninit>(was: &[T], is: &[T]) -> bool {
    bytemuck::cast_slice::<T, u8>(was) != bytemuck::cast_slice::<T, u8>(is)
}

/// A brick read a row at a time.
enum Rows<'a, T> {
    /// A tile: every row is this one.
    Same(Row<T>),
    Each(&'a [T]),
}

impl<'a, T: Copy> Rows<'a, T> {
    fn of(held: Held<'a, T>) -> Self {
        match held {
            Held::Uniform(value) => Rows::Same([value; BRICK_DIM]),
            Held::Dense(values) => Rows::Each(values),
        }
    }

    #[inline]
    fn at(&self, y: usize, z: usize) -> &Row<T> {
        match self {
            Rows::Same(row) => row,
            Rows::Each(values) => row_at(values, brick_index(0, y, z)),
        }
    }
}

/// The row that begins at `index` of a brick's voxels.
#[inline]
pub(crate) fn row_at<T>(values: &[T], index: usize) -> &Row<T> {
    values[index..].first_chunk().expect("a row is whole in its brick")
}

/// The same row, to write.
#[inline]
pub(super) fn row_to_write<T>(values: &mut [T], index: usize) -> &mut Row<T> {
    values[index..].first_chunk_mut().expect("a row is whole in its brick")
}

impl Volume {
    /// Mark for the remesh every brick whose mesh reads what a write changed
    /// of the mask, which is no part of the paint: none of that is put
    /// together again.
    #[inline]
    pub(crate) fn mask_altered(&mut self, altered: Altered) {
        if let Some((lo, hi)) = altered.span() {
            self.dirty.mesh_alone(lo, hi);
        }
    }

    /// The same of what a write changed of the paint, which is put together
    /// again there.
    #[inline]
    pub(crate) fn paint_altered(&mut self, altered: Altered) {
        if let Some((lo, hi)) = altered.span() {
            self.mark_dirty_voxel_range(lo, hi);
        }
    }

    /// [`Volume::paint_altered`] for a write of the field's brick at `coord`,
    /// which the relief is told of as well.
    #[inline]
    pub(crate) fn field_altered(&mut self, coord: BrickCoord, altered: Altered) {
        if let Some((lo, hi)) = altered.span() {
            self.mark_dirty_voxel_range(lo, hi);
            self.field_written_in(coord, lo, hi);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brick::BRICK_VOXELS;
    use crate::paint::field::local_of;
    use crate::testing::Noise;

    const LAST: usize = BRICK_DIM - 1;

    /// Changes at each corner and at each two, of a few voxels anywhere and
    /// of none, found from a brick before and after, against the box worked
    /// out a voxel at a time.
    #[test]
    fn the_box_is_round_what_changed_and_no_wider() {
        let at = BrickCoord(IVec3::new(-2, 0, 3));
        let was = Box::new([0.5f32; BRICK_VOXELS]);
        let end = |corner: usize, bit: usize| if corner >> bit & 1 == 1 { LAST } else { 0 };
        let corner = |c: usize| brick_index(end(c, 0), end(c, 1), end(c, 2));
        let corners = (0..8).flat_map(|a| (a..8).map(move |b| (a, b)));
        let corners = corners.map(|(a, b)| vec![corner(a), corner(b)]);
        let mut noise = Noise::seeded(508);
        let some = (0..16).map(|n| (0..n % 4).map(|_| noise.below(BRICK_VOXELS)).collect());
        let changes: Vec<Vec<usize>> = corners.chain(some).collect();
        for changed in changes {
            let mut is = was.clone();
            let mut plain = Altered::NONE;
            for index in &changed {
                is[*index] = -0.5;
                let voxel = at.origin() + local_of(*index);
                plain = Altered { lo: plain.lo.min(voxel), hi: plain.hi.max(voxel) };
            }
            let dense = Altered::between(at, Held::Dense(&was), Held::Dense(&is));
            assert_eq!(dense, plain, "of two bricks, {changed:?}");
            let tile = Altered::between(at, Held::Uniform(0.5), Held::Dense(&is));
            assert_eq!(tile, plain, "of a tile and a brick, {changed:?}");
            let mut rows = Altered::NONE;
            for start in (0..BRICK_VOXELS).step_by(BRICK_DIM) {
                let at = at.origin() + local_of(start);
                rows.row(at, row_at(&was[..], start), row_at(&is[..], start));
            }
            assert_eq!(rows, plain, "a row at a time, {changed:?}");
        }
        let whole = Altered::whole(at);
        assert_eq!(Altered::between(at, Held::Uniform(0u8), Held::Uniform(1)), whole);
        assert_eq!(Altered::between(at, Held::Uniform(1u8), Held::Uniform(1)), Altered::NONE);
        // Undo puts back a nought of the other sign.
        assert_eq!(Altered::between(at, Held::Uniform(0.0f32), Held::Uniform(-0.0)), whole);
    }
}
