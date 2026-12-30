// SPDX-License-Identifier: AGPL-3.0-only

//! The bricks to be meshed again, and of each the voxels whose paint is put
//! together again first (issue 238).
//!
//! A mesh reads further than the paint does: a change to the field marks
//! every brick whose creases read it ([`crate::mesh::MESH_REACH`]), and of
//! those bricks only the voxels at the change have other paint than they had.
//! Until this was kept, every marked brick had its whole stack of layers put
//! together again, and a frame of a stroke on a body with washes over it took
//! 70 ms, measured.

use glam::IVec3;
use rustc_hash::FxHashMap;

use super::Altered;
use crate::brick::BrickCoord;
use crate::mesh::bricks_reached;
use crate::surface::FOOT_REACH;

/// Each brick to be meshed again, with the box round its voxels whose paint
/// is to be put together again: [`Altered::NONE`] where it is only meshed.
#[derive(Debug, Default)]
pub(crate) struct Dirty {
    bricks: FxHashMap<BrickCoord, Altered>,
    /// The lowest and the highest brick marked by a change since the body's
    /// box was measured or grown, each way: what a pick made before the next
    /// remesh is let past that box by.
    over: Option<(IVec3, IVec3)>,
}

impl Dirty {
    /// The field or the paint changed in the voxels `lo..=hi`: every brick
    /// whose mesh reads them is meshed again, and the paint of every voxel
    /// whose place on the surface is read from them put together again.
    pub(crate) fn changed(&mut self, lo: IVec3, hi: IVec3) {
        let reach = IVec3::splat(FOOT_REACH);
        let (from, to) = (lo.saturating_sub(reach), hi.saturating_add(reach));
        for coord in bricks_reached(lo, hi) {
            self.add(coord, Altered::whole(coord).within(from, to));
        }
    }

    /// Room for `count` bricks to be marked, taken at once.
    pub(crate) fn expect(&mut self, count: usize) {
        self.bricks.reserve(count.saturating_sub(self.bricks.len()));
    }

    /// As [`Dirty::changed`], where nothing was written: what is there is only
    /// to be meshed again.
    pub(crate) fn unwritten(&mut self, lo: IVec3, hi: IVec3) {
        let over = self.over;
        self.changed(lo, hi);
        self.over = over;
    }

    /// Something that is no part of the paint changed in the voxels
    /// `lo..=hi`: every brick whose mesh reads them is meshed again.
    pub(crate) fn mesh_alone(&mut self, lo: IVec3, hi: IVec3) {
        for coord in bricks_reached(lo, hi) {
            self.add(coord, Altered::NONE);
        }
    }

    /// Brick `coord` is meshed again, all its paint put together again, and
    /// none round it marked.
    pub(crate) fn brick_alone(&mut self, coord: BrickCoord) {
        self.add(coord, Altered::whole(coord));
    }

    /// The lowest and the highest brick marked, each way.
    pub(crate) fn over(&self) -> Option<(BrickCoord, BrickCoord)> {
        self.over.map(|(low, high)| (BrickCoord(low), BrickCoord(high)))
    }

    /// The bricks marked so far are in the box they would be let past.
    pub(crate) fn forget_over(&mut self) {
        self.over = None;
    }

    fn add(&mut self, coord: BrickCoord, paint: Altered) {
        self.reach_over(coord.0, coord.0);
        self.bricks.entry(coord).or_insert(Altered::NONE).take_in(paint);
    }

    fn reach_over(&mut self, from: IVec3, to: IVec3) {
        let (low, high) = self.over.unwrap_or((from, to));
        self.over = Some((low.min(from), high.max(to)));
    }

    /// Take over the marks of `other`, which is left with none.
    pub(crate) fn take_over(&mut self, other: &mut Dirty) {
        if let Some((low, high)) = other.over.take() {
            self.reach_over(low, high);
        }
        for (coord, paint) in other.bricks.drain() {
            self.bricks.entry(coord).or_insert(Altered::NONE).take_in(paint);
        }
    }

    /// The bricks with paint to be put together again, and where in each.
    pub(crate) fn paint(&self) -> impl Iterator<Item = (BrickCoord, Altered)> + '_ {
        self.bricks
            .iter()
            .filter(|(_, paint)| !paint.is_none())
            .map(|(coord, paint)| (*coord, *paint))
    }

    /// The marks of the paint that is still to be put together, for a copy that
    /// was put together as far as the body it is of.
    pub(crate) fn to_put_together(&self) -> Dirty {
        Dirty { bricks: self.paint().collect(), over: None }
    }

    pub(crate) fn len(&self) -> usize {
        self.bricks.len()
    }

    /// Every brick marked, the allocation kept.
    pub(crate) fn drain(&mut self) -> impl Iterator<Item = BrickCoord> + '_ {
        self.over = None;
        self.bricks.drain().map(|(coord, _)| coord)
    }

    #[cfg(test)]
    pub(crate) fn coords(&self) -> impl Iterator<Item = BrickCoord> + '_ {
        self.bricks.keys().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brick::BRICK_DIM;

    /// A change marks the bricks a mesh reads it from, and the paint only of
    /// the voxels round it: a brick reached by the mesh alone has none, and
    /// two changes to one brick are one box round both.
    #[test]
    fn a_change_marks_the_paint_at_it_and_no_more() {
        let last = BRICK_DIM as i32 - 1;
        let paint = |dirty: &Dirty, coord: BrickCoord| {
            dirty.paint().find(|(at, _)| *at == coord).and_then(|(_, paint)| paint.span())
        };
        let (here, next) = (BrickCoord::new(0, 0, 0), BrickCoord::new(1, 0, 0));

        // One voxel short of the face: the mesh of the next brick reads it,
        // and the paint there does not.
        let mut dirty = Dirty::default();
        let at = IVec3::new(last - 1, 9, 9);
        dirty.changed(at, at);
        assert_eq!(dirty.len(), 2);
        assert_eq!(paint(&dirty, here), Some((at - IVec3::ONE, at + IVec3::ONE)));
        assert_eq!(paint(&dirty, next), None);

        // On the face: the first voxels of the next brick read it.
        let at = IVec3::new(last, 9, 9);
        dirty.changed(at, at);
        assert_eq!(
            paint(&dirty, here),
            Some((IVec3::new(last - 2, 8, 8), IVec3::new(last, 10, 10)))
        );
        assert_eq!(
            paint(&dirty, next),
            Some((IVec3::new(last + 1, 8, 8), IVec3::new(last + 1, 10, 10)))
        );

        // The mask is no part of the paint, and takes none of the marks off.
        let mut masked = Dirty::default();
        masked.mesh_alone(at, at);
        assert_eq!((masked.len(), masked.paint().count()), (2, 0));
        dirty.mesh_alone(at, at);
        assert_eq!((dirty.len(), dirty.paint().count()), (2, 2));
        assert_eq!(dirty.over(), Some((here, next)));

        // Every mark is taken over, and none left behind.
        masked.take_over(&mut dirty);
        assert_eq!((masked.len(), masked.paint().count(), dirty.len()), (2, 2, 0));
        assert_eq!((masked.over(), dirty.over()), (Some((here, next)), None));
        assert_eq!(masked.drain().count(), 2);
        assert_eq!(masked.over(), None);

        // What is only meshed again is marked and is not a change, here or
        // taken over; and measuring the box takes no mark off.
        dirty.unwritten(at, at);
        masked.take_over(&mut dirty);
        assert_eq!((masked.len(), masked.over()), (2, None));
        masked.changed(at, at);
        masked.forget_over();
        assert_eq!((masked.len(), masked.over()), (2, None));
    }
}
