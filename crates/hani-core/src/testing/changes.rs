// SPDX-License-Identifier: AGPL-3.0-only

//! Which voxels of a body an operation changed, found by reading the body
//! before and after and never by asking the code that wrote it: what the
//! voxels visited (`crate::tally`) are held against, and the bricks marked
//! for the remesh. A voxel changed that no door counted as visited was
//! written past the doors.

use std::collections::{BTreeMap, BTreeSet};

use glam::IVec3;
use rayon::prelude::*;

use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, OUTSIDE};
use crate::mask::{MaskSlab, UNMASKED};
use crate::mesh::bricks_reached;
use crate::paint::field::{BARE, PaintSlab, Rgba, local_of};
use crate::volume::Volume;

/// One brick of one grid, its values copied out.
#[derive(Clone)]
enum Held<T> {
    Whole(T),
    Each(Box<[T]>),
}

/// The same, still in the body.
enum Read<'a, T> {
    Whole(T),
    Each(&'a [T]),
}

type Grid<T> = BTreeMap<BrickCoord, Held<T>>;

/// What [`Kept::changes`] found.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Changed {
    /// Voxels of the field, the mask and the paint, in that order, that do
    /// not read as they did, in bricks kept voxel by voxel before or after.
    pub voxels: [u64; 3],
    /// Bricks that were one value throughout and are another throughout: no
    /// voxel of them is written.
    pub whole: u64,
    /// Bricks of any of the three with a change in them, whole ones too.
    pub bricks: u64,
}

impl Changed {
    pub fn all_voxels(&self) -> u64 {
        self.voxels.iter().sum()
    }

    pub fn add(&mut self, other: Changed) {
        for (mine, theirs) in self.voxels.iter_mut().zip(other.voxels) {
            *mine += theirs;
        }
        self.whole += other.whole;
        self.bricks += other.bricks;
    }

    /// The bytes the changed voxels take: arithmetic, not a count.
    pub fn bytes(&self) -> u64 {
        let [field, mask, paint] = self.voxels;
        field * size_of::<f32>() as u64 + mask + paint * size_of::<Rgba>() as u64
    }
}

/// A body as it was: its field, its mask and the paint of its active layer.
///
/// **The values are copied out, and nothing of the body is shared**: a
/// `Volume` cloned to compare with later shares its bricks, and the next edit
/// would copy every one it writes, which is a cost the comparison made.
#[derive(Default)]
pub struct Kept {
    voxel_size: f32,
    field: Grid<u32>,
    mask: Grid<u8>,
    paint: Grid<Rgba>,
}

impl Kept {
    /// Nothing at all: what a body just made is compared with.
    pub fn nothing(voxel_size: f32) -> Self {
        Kept { voxel_size, ..Kept::default() }
    }

    pub fn of(volume: &Volume) -> Self {
        let mut kept = Kept::nothing(volume.voxel_size());
        kept.changes(volume);
        kept
    }

    /// What `volume` reads differently from what is kept, and keep it as it
    /// is now.
    ///
    /// On a lattice of another size no voxel is one that was there before:
    /// the body is compared with nothing.
    pub fn changes(&mut self, volume: &Volume) -> Changed {
        if volume.voxel_size() != self.voxel_size {
            *self = Kept::nothing(volume.voxel_size());
        }
        let mut changed = Changed::default();
        let whole = &mut (0, 0);
        changed.voxels = [
            compare(&mut self.field, field_there(volume), OUTSIDE.to_bits(), whole, |coord| {
                field_of(volume, coord)
            }),
            compare(&mut self.mask, mask_there(volume), UNMASKED, whole, |coord| {
                mask_of(volume, coord)
            }),
            compare(&mut self.paint, paint_there(volume), BARE, whole, |coord| {
                paint_of(volume, coord)
            }),
        ];
        (changed.whole, changed.bricks) = *whole;
        changed
    }

    /// Where `volume` is not what is kept: the box round the voxels changed
    /// in each brick of each grid.
    pub fn boxes(&self, volume: &Volume) -> Boxes {
        let mut boxes = Boxes::default();
        let field = field_there(volume);
        boxes.add(0, &self.field, field, OUTSIDE.to_bits(), |coord| field_of(volume, coord));
        boxes.add(1, &self.mask, mask_there(volume), UNMASKED, |coord| mask_of(volume, coord));
        boxes.add(2, &self.paint, paint_there(volume), BARE, |coord| paint_of(volume, coord));
        boxes
    }
}

/// The box round the voxels changed in each brick of each grid, by the grid
/// and the brick ([`Kept::boxes`]).
#[derive(Default)]
pub struct Boxes(BTreeMap<(usize, BrickCoord), (IVec3, IVec3)>);

impl Boxes {
    /// The most bricks that may be marked for the remesh by an edit that
    /// changed these: those whose mesh reads into one of the boxes.
    pub fn reached(&self) -> BTreeSet<BrickCoord> {
        self.0.values().flat_map(|&(lo, hi)| bricks_reached(lo, hi)).collect()
    }

    /// These and `other`'s, one box round both in a brick that has both:
    /// what an edit may change that takes one away and lays the other.
    pub fn with(mut self, other: Boxes) -> Self {
        for (place, (lo, hi)) in other.0 {
            let held = self.0.entry(place).or_insert((lo, hi));
            *held = (held.0.min(lo), held.1.max(hi));
        }
        self
    }

    /// Add grid `grid`: where `read` answers otherwise than `kept` holds.
    fn add<'a, T: Copy + PartialEq + 'a>(
        &mut self,
        grid: usize,
        kept: &Grid<T>,
        there: BTreeSet<BrickCoord>,
        none: T,
        read: impl Fn(BrickCoord) -> Read<'a, T>,
    ) {
        let whole = Held::Whole(none);
        let coords: BTreeSet<&BrickCoord> = there.iter().chain(kept.keys()).collect();
        for coord in coords {
            let (was, is) = (kept.get(coord).unwrap_or(&whole), read(*coord));
            match (was, &is) {
                (Held::Whole(was), Read::Whole(is)) if was == is => continue,
                (Held::Each(was), Read::Each(is)) if was[..] == **is => continue,
                _ => {}
            }
            let differs = |index: &usize| {
                let was = match was {
                    Held::Whole(value) => *value,
                    Held::Each(cells) => cells[*index],
                };
                let is = match &is {
                    Read::Whole(value) => *value,
                    Read::Each(cells) => cells[*index],
                };
                was != is
            };
            let (mut lo, mut hi) = (IVec3::splat(BRICK_DIM as i32), IVec3::NEG_ONE);
            for index in (0..BRICK_VOXELS).filter(differs) {
                lo = lo.min(local_of(index));
                hi = hi.max(local_of(index));
            }
            if lo.x <= hi.x {
                self.0.insert((grid, *coord), (coord.origin() + lo, coord.origin() + hi));
            }
        }
    }
}

fn field_there(volume: &Volume) -> BTreeSet<BrickCoord> {
    volume.brick_coords().collect()
}

fn field_of(volume: &Volume, coord: BrickCoord) -> Read<'_, u32> {
    match volume.brick(coord) {
        None => Read::Whole(OUTSIDE.to_bits()),
        Some(Brick::Uniform(value)) => Read::Whole(value.to_bits()),
        Some(Brick::Dense(values)) => Read::Each(bytemuck::cast_slice(&values[..])),
    }
}

fn mask_there(volume: &Volume) -> BTreeSet<BrickCoord> {
    volume.mask().brick_coords().collect()
}

fn mask_of(volume: &Volume, coord: BrickCoord) -> Read<'_, u8> {
    match volume.mask().slab(coord) {
        MaskSlab::Free => Read::Whole(UNMASKED),
        MaskSlab::Uniform(byte) => Read::Whole(byte),
        MaskSlab::Dense(bytes) => Read::Each(bytes),
    }
}

fn paint_there(volume: &Volume) -> BTreeSet<BrickCoord> {
    volume.brick_coords().chain(volume.paint().bricks().keys().copied()).collect()
}

fn paint_of(volume: &Volume, coord: BrickCoord) -> Read<'_, Rgba> {
    match volume.paint().slab(coord) {
        PaintSlab::Bare => Read::Whole(BARE),
        PaintSlab::Uniform(rgba) => Read::Whole(rgba),
        PaintSlab::Dense(cells) => Read::Each(cells),
    }
}

/// The voxels of one grid that `read` answers otherwise than `kept` holds,
/// which then holds what was read. `there` is where the body has bricks now,
/// and `none` what a brick that is not kept reads as. `whole` counts the bricks
/// that went from one value to another, and all that changed.
fn compare<'a, T: Copy + PartialEq + Send + Sync + 'a>(
    kept: &mut Grid<T>,
    there: BTreeSet<BrickCoord>,
    none: T,
    whole: &mut (u64, u64),
    read: impl Fn(BrickCoord) -> Read<'a, T> + Sync,
) -> u64 {
    let gone = kept.keys().filter(|at| !there.contains(at));
    let coords: Vec<BrickCoord> = there.iter().chain(gone).copied().collect();
    // The voxels that differ in a brick, or `None` where it reads as it did.
    let differ = |coord: &BrickCoord| {
        let count = |cells: &[T], value: T| cells.iter().filter(|cell| **cell != value).count();
        match (kept.get(coord).unwrap_or(&Held::Whole(none)), read(*coord)) {
            (Held::Whole(was), Read::Whole(is)) => (*was != is).then_some((0, 1)),
            (Held::Whole(was), Read::Each(cells)) => Some((count(cells, *was), 0)),
            (Held::Each(cells), Read::Whole(is)) => Some((count(cells, is), 0)),
            (Held::Each(was), Read::Each(is)) if was[..] == *is => None,
            (Held::Each(was), Read::Each(is)) => {
                Some((was.iter().zip(is).filter(|(was, is)| was != is).count(), 0))
            }
        }
    };
    let found: Vec<_> =
        coords.par_iter().filter_map(|at| differ(at).map(|differ| (*at, differ))).collect();
    let mut changed = 0;
    for (coord, (voxels, bricks)) in found {
        debug_assert!(voxels <= BRICK_VOXELS);
        changed += voxels as u64;
        whole.0 += bricks;
        whole.1 += u64::from(voxels > 0 || bricks > 0);
        match read(coord) {
            Read::Whole(value) if value == none => {
                kept.remove(&coord);
            }
            Read::Whole(value) => {
                kept.insert(coord, Held::Whole(value));
            }
            Read::Each(cells) => match kept.get_mut(&coord) {
                Some(Held::Each(held)) => held.copy_from_slice(cells),
                _ => {
                    kept.insert(coord, Held::Each(cells.into()));
                }
            },
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIM: i32 = BRICK_DIM as i32;

    /// A volume whose first brick is dense and just inside.
    fn volume() -> Volume {
        let mut volume = Volume::new(1.0);
        volume.edit_voxels(IVec3::ZERO, IVec3::splat(DIM - 1), |cell, _, _| {
            if cell == IVec3::ZERO { -0.5 } else { -1.0 }
        });
        volume
    }

    /// Two cells of the field, three of the mask and five of the paint are
    /// changed by hand, and those are the numbers; asked again, nothing is.
    #[test]
    fn the_voxels_changed_are_the_ones_changed() {
        let mut volume = volume();
        let mut kept = Kept::of(&volume);
        assert_eq!(kept.changes(&volume), Changed::default(), "nothing was done");

        volume.edit_voxels(IVec3::ONE, IVec3::new(2, 1, 1), |_, _, _| -0.25);
        volume.edit_mask(IVec3::ONE, IVec3::new(3, 1, 1), |_, _, _| 90);
        for x in 0..5 {
            volume.paint_mut().write(IVec3::new(x, 3, 3), [1, 2, 3, 255]);
        }
        let changed = kept.changes(&volume);
        assert_eq!(changed, Changed { voxels: [2, 3, 5], whole: 0, bricks: 3 });
        assert_eq!(changed.bytes(), 2 * 4 + 3 + 5 * 4);
        assert_eq!(kept.changes(&volume), Changed::default(), "it was kept as it is now");
    }

    /// Set to one value throughout, a brick's changed voxels are those that
    /// held another; one uniform brick set to another value is one whole
    /// brick and no voxel.
    #[test]
    fn a_brick_that_is_one_value_before_and_after_is_whole() {
        let mut volume = volume();
        let mut kept = Kept::of(&volume);
        volume.insert_brick(BrickCoord::new(0, 0, 0), Brick::Uniform(-1.0));
        assert_eq!(kept.changes(&volume), Changed { voxels: [1, 0, 0], whole: 0, bricks: 1 });
        volume.insert_brick(BrickCoord::new(0, 0, 0), Brick::Uniform(1.0));
        assert_eq!(kept.changes(&volume), Changed { voxels: [0, 0, 0], whole: 1, bricks: 1 });
    }

    /// One voxel changed in the middle of a brick is read by that brick's
    /// mesh, one beside its face by the next as well, and one in the corner
    /// by the eight that meet there; a brick that goes, by the twenty-seven.
    #[test]
    fn a_change_is_reached_from_the_bricks_that_read_it() {
        for (at, bricks) in [(IVec3::splat(16), 1), (IVec3::new(31, 16, 16), 2), (IVec3::ZERO, 8)] {
            let mut volume = volume();
            let kept = Kept::of(&volume);
            assert!(kept.boxes(&volume).reached().is_empty(), "nothing was done");
            volume.edit_voxels(at, at, |_, _, _| 0.25);
            assert_eq!(kept.boxes(&volume).reached().len(), bricks, "{at}");
            volume.take_brick(BrickCoord::new(0, 0, 0));
            assert_eq!(kept.boxes(&volume).reached().len(), 27, "gone");
        }
    }

    /// The field's count is the one `voxels_that_differ` gives of the two
    /// bodies side by side.
    #[test]
    fn the_field_agrees_with_the_two_bodies_side_by_side() {
        let mut volume = volume();
        let before = volume.duplicated(IVec3::ZERO);
        let mut kept = Kept::of(&volume);
        volume.edit_voxels(IVec3::splat(-3), IVec3::splat(4), |cell, _, value| {
            if cell.x % 2 == 0 { value } else { value * 0.5 }
        });
        let (differ, _) = super::super::voxels_that_differ(&before, &volume);
        assert!(differ > 0, "nothing was changed");
        assert_eq!(kept.changes(&volume).voxels, [differ as u64, 0, 0]);
    }

    /// On another lattice every voxel is new.
    #[test]
    fn a_body_on_another_lattice_is_new_throughout() {
        let mut kept = Kept::of(&volume());
        let mut finer = Volume::new(0.5);
        finer.edit_voxels(IVec3::ZERO, IVec3::ZERO, |_, _, _| -0.5);
        assert_eq!(kept.changes(&finer).voxels, [1, 0, 0]);
    }
}
