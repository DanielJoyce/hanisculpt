// SPDX-License-Identifier: AGPL-3.0-only

//! A body as it was when a drag of Move locked it: the bricks that the drag
//! reads, of the field, the mask, each layer of the paint and its drift.
//!
//! The bricks themselves and not a box of voxels copied out. A brick is shared
//! until it is written (`brick::Voxels`), so keeping one costs no copy but of
//! those the drag writes. And they are taken as the brush comes to them
//! ([`Store::load`]), so that a drag keeps what lies along its way and not
//! what lies in a box round the whole of it.
//!
//! Of each block of four voxels a side it knows the least and the most, so
//! that a box is asked for the one value it holds, or for how far its mask
//! goes, without its voxels being read.

use glam::{IVec3, Vec3};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::brick::{BRICK_DIM, Brick, BrickCoord, brick_index};
use crate::mask::{MaskBrick, resolved};
use crate::paint::drift;
use crate::paint::field::{PaintBrick, bricks_between};
use crate::surface::trilinear_of;
use crate::volume::side_write::GridBrick;
use crate::volume::{Held, Volume};

/// Voxels a side of the blocks a brick is known by.
pub(super) const BLOCK: i32 = 4;
/// Blocks a side of a brick.
const BLOCKS: i32 = BRICK_DIM as i32 / BLOCK;
/// Blocks in a brick.
pub(super) const BLOCKS_A_BRICK: usize = (BLOCKS * BLOCKS * BLOCKS) as usize;

/// Which block of its brick a voxel is in.
#[inline]
pub(super) fn block_index(voxel: IVec3) -> usize {
    let at = (voxel & (BRICK_DIM as i32 - 1)) / BLOCK;
    (at.x + (at.y + at.z * BLOCKS) * BLOCKS) as usize
}

/// The least of some values and the most. Of paint, which has no order that
/// says anything, only whether the two are one is of use, and any order says
/// that.
type Range<V> = (V, V);

#[inline]
fn wider<V: PartialOrd + Copy>(one: Range<V>, other: Range<V>) -> Range<V> {
    let least = if other.0 < one.0 { other.0 } else { one.0 };
    let most = if other.1 > one.1 { other.1 } else { one.1 };
    (least, most)
}

/// One brick as it was.
struct Kept<B: GridBrick> {
    /// `None` for one that was not there.
    brick: Option<B>,
    whole: Range<B::Value>,
    /// Of a brick with more than one value, the same of each block.
    blocks: Option<Box<[Range<B::Value>; BLOCKS_A_BRICK]>>,
}

/// The eight corners of a cell from the voxel at the bottom of it, x first.
#[inline]
fn corner(index: i32) -> IVec3 {
    IVec3::new(index & 1, index >> 1 & 1, index >> 2)
}

impl<B: GridBrick> Kept<B>
where
    B::Value: PartialOrd + Copy,
{
    fn of(brick: Option<&B>) -> Self {
        let held = brick.map_or(Held::Uniform(B::ABSENT), GridBrick::held);
        let data = match held {
            Held::Uniform(value) => {
                return Kept { brick: brick.cloned(), whole: (value, value), blocks: None };
            }
            Held::Dense(data) => data,
        };
        let mut blocks = Box::new([(data[0], data[0]); BLOCKS_A_BRICK]);
        for (index, range) in blocks.iter_mut().enumerate() {
            let index = index as i32;
            let low = IVec3::new(index, index / BLOCKS, index / BLOCKS / BLOCKS) % BLOCKS * BLOCK;
            let first = data[brick_index(low.x as usize, low.y as usize, low.z as usize)];
            *range = (first, first);
            for row in 0..BLOCK * BLOCK {
                let from = low + IVec3::new(0, row % BLOCK, row / BLOCK);
                let from = brick_index(from.x as usize, from.y as usize, from.z as usize);
                for &value in &data[from..from + BLOCK as usize] {
                    *range = wider(*range, (value, value));
                }
            }
        }
        let whole = blocks.iter().copied().fold(blocks[0], wider);
        Kept { brick: brick.cloned(), whole, blocks: Some(blocks) }
    }

    #[inline]
    fn held(&self) -> Held<'_, B::Value> {
        self.brick.as_ref().map_or(Held::Uniform(B::ABSENT), GridBrick::held)
    }
}

/// One grid as it was, as far as the drag has come.
pub(super) struct Locked<B: GridBrick> {
    bricks: FxHashMap<BrickCoord, Kept<B>>,
}

impl<B: GridBrick> Default for Locked<B> {
    fn default() -> Self {
        Self { bricks: FxHashMap::default() }
    }
}

impl<B: GridBrick> Locked<B>
where
    B::Value: PartialOrd + Copy + Send + Sync,
{
    /// Keep the bricks at `coords` that are not kept yet.
    fn load<'a>(
        &mut self,
        coords: &[BrickCoord],
        brick: impl Fn(BrickCoord) -> Option<&'a B> + Sync,
    ) where
        B: 'a,
    {
        let kept: Vec<_> = coords
            .par_iter()
            .filter(|coord| !self.bricks.contains_key(coord))
            .map(|&coord| (coord, Kept::of(brick(coord))))
            .collect();
        self.bricks.extend(kept);
    }

    #[inline]
    fn held(&self, coord: BrickCoord) -> Held<'_, B::Value> {
        let kept = self.bricks.get(&coord);
        debug_assert!(kept.is_some(), "a drag reads a brick it has not locked: {coord:?}");
        kept.map_or(Held::Uniform(B::ABSENT), Kept::held)
    }

    /// What `voxel` held at the lock.
    #[inline]
    pub fn at(&self, voxel: IVec3) -> B::Value {
        let coord = BrickCoord::containing(voxel);
        self.held(coord).at(voxel - coord.origin())
    }

    /// The value at `at` between the eight voxels round it, each read as
    /// `read` has it.
    #[inline]
    pub fn sample(&self, at: Vec3, read: impl Fn(B::Value) -> f32) -> f32 {
        let low = at.floor();
        let part = at - low;
        let low = low.as_ivec3();
        let coord = BrickCoord::containing(low);
        let local = low - coord.origin();
        let corners = if local.max_element() < BRICK_DIM as i32 - 1 {
            match self.held(coord) {
                Held::Uniform(value) => return read(value),
                held => std::array::from_fn(|index| read(held.at(local + corner(index as i32)))),
            }
        } else {
            std::array::from_fn(|index| read(self.at(low + corner(index as i32))))
        };
        trilinear_of(corners, part)
    }

    /// The least and the most in the inclusive voxel box `lo..=hi`, by whole
    /// blocks, for as long as `on` wants to hear of more; `None` where the
    /// drag has not come yet.
    fn range_while(
        &self,
        lo: IVec3,
        hi: IVec3,
        on: impl Fn(Range<B::Value>) -> bool,
    ) -> Option<Range<B::Value>> {
        let mut found: Option<Range<B::Value>> = None;
        let mut widen = |range| {
            let now = found.map_or(range, |found| wider(found, range));
            found = Some(now);
            on(now)
        };
        for coord in bricks_between(BrickCoord::containing(lo).0, BrickCoord::containing(hi).0) {
            let kept = self.bricks.get(&coord)?;
            let Some(blocks) = &kept.blocks else {
                if !widen(kept.whole) {
                    return found;
                }
                continue;
            };
            let from = (lo.max(coord.origin()) - coord.origin()) / BLOCK;
            let to = (hi.min(coord.max_voxel()) - coord.origin()) / BLOCK;
            if from == IVec3::ZERO && to == IVec3::splat(BLOCKS - 1) {
                if !widen(kept.whole) {
                    return found;
                }
                continue;
            }
            for z in from.z..=to.z {
                for y in from.y..=to.y {
                    let row = (y + z * BLOCKS) * BLOCKS;
                    for range in &blocks[(row + from.x) as usize..=(row + to.x) as usize] {
                        if !widen(*range) {
                            return found;
                        }
                    }
                }
            }
        }
        found
    }

    /// The one value of the box, if it is known to hold no other.
    pub fn one_value(&self, lo: IVec3, hi: IVec3) -> Option<B::Value> {
        let (least, most) = self.range_while(lo, hi, |(least, most)| least == most)?;
        (least == most).then_some(least)
    }

    /// The least and the most of the box.
    fn range(&self, lo: IVec3, hi: IVec3) -> Option<Range<B::Value>> {
        self.range_while(lo, hi, |_| true)
    }
}

/// The mask at the lock.
#[derive(Default)]
struct Mask {
    bytes: Locked<MaskBrick>,
    /// Whether it stores the other end of what it reads as, which it does for
    /// the whole of a drag or not at all.
    inverted: bool,
}

/// The paint at the lock.
#[derive(Default)]
pub(super) struct Paint {
    /// The layers that hold any, by their place in the stack.
    pub layers: Vec<(usize, Locked<PaintBrick>)>,
    /// How far it was from its material: `paint/drift.rs`. `None` where all
    /// of it is where it belongs.
    drift: Option<Locked<PaintBrick>>,
}

impl Paint {
    /// How much further than the place it belongs at a paint is looked for.
    pub fn stray(&self) -> i32 {
        if self.drift.is_some() { drift::STRAY } else { 0 }
    }

    /// The voxel that holds the paint which belongs at `from`, and how far
    /// from there it belongs itself.
    #[inline]
    pub fn source(&self, from: Vec3) -> (IVec3, Vec3) {
        match &self.drift {
            None => drift::nearest(from),
            Some(drifts) => drift::source(from, |voxel| drift::read(drifts.at(voxel))),
        }
    }
}

/// A body as it was at the lock, as far as the drag has come.
#[derive(Default)]
pub(super) struct Store {
    pub field: Locked<Brick>,
    /// `None` for a body with none, or with one that holds nothing.
    mask: Option<Mask>,
    /// `None` for a body with none.
    pub paint: Option<Paint>,
}

impl Store {
    /// Of a body about to be dragged, with no brick kept yet.
    pub fn of(volume: &Volume) -> Self {
        let mask = volume.mask();
        let layers: Vec<_> = volume
            .layer_fields()
            .iter()
            .enumerate()
            .filter(|(_, layer)| !layer.is_empty())
            .map(|(index, _)| (index, Locked::default()))
            .collect();
        Store {
            field: Locked::default(),
            mask: (!mask.is_free())
                .then(|| Mask { bytes: Locked::default(), inverted: mask.inverted() }),
            paint: (!layers.is_empty())
                .then(|| Paint { layers, drift: volume.drift.any().then(Locked::default) }),
        }
    }

    pub fn is_masked(&self) -> bool {
        self.mask.is_some()
    }

    /// Keep what is not kept yet of the bricks at `coords`. Before any of
    /// them is written.
    pub fn load(&mut self, volume: &Volume, coords: &[BrickCoord]) {
        self.field.load(coords, |coord| volume.brick(coord));
        if let Some(mask) = &mut self.mask {
            mask.bytes.load(coords, |coord| volume.mask().brick(coord));
        }
        if let Some(paint) = &mut self.paint {
            let fields = volume.layer_fields();
            for (index, layer) in &mut paint.layers {
                layer.load(coords, |coord| fields[*index].brick(coord));
            }
            if let Some(drift) = &mut paint.drift {
                drift.load(coords, |coord| volume.drift.brick(coord));
            }
        }
    }

    /// The share that the mask left what was at `at`.
    #[inline]
    pub fn free(&self, at: Vec3) -> f32 {
        self.mask.as_ref().map_or(1.0, |mask| {
            mask.bytes.sample(at, |byte| crate::mask::free(resolved(byte, mask.inverted)))
        })
    }

    /// How well protected `at` was, 0 to 255.
    #[inline]
    pub fn protection(&self, at: Vec3) -> f32 {
        self.mask.as_ref().map_or(0.0, |mask| {
            mask.bytes.sample(at, |byte| f32::from(resolved(byte, mask.inverted)))
        })
    }

    /// The one byte of mask, as it is stored, of a box.
    pub fn one_byte(&self, lo: IVec3, hi: IVec3) -> Option<u8> {
        self.mask.as_ref()?.bytes.one_value(lo, hi)
    }

    /// The least and the most that the mask left anything between the voxels
    /// of the box `lo..=hi`.
    #[inline]
    pub fn free_in(&self, lo: Vec3, hi: Vec3) -> (f32, f32) {
        let Some(mask) = &self.mask else { return (1.0, 1.0) };
        let (lo, hi) = cells(lo, hi);
        let Some((least, most)) = mask.bytes.range(lo, hi) else { return (0.0, 1.0) };
        let free = |byte| crate::mask::free(resolved(byte, mask.inverted));
        let (one, other) = (free(least), free(most));
        (one.min(other), one.max(other))
    }
}

/// The voxels that reads between the voxels of `lo..=hi` are blended from.
#[inline]
pub(super) fn cells(lo: Vec3, hi: Vec3) -> (IVec3, IVec3) {
    (lo.floor().as_ivec3(), hi.floor().as_ivec3() + 1)
}
