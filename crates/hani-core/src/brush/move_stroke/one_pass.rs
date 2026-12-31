// SPDX-License-Identifier: AGPL-3.0-only

//! What an event of a Move brings to each grid of the body: the field, the
//! mask and every layer of the paint, all from the one place that a voxel's
//! material comes from, for the write that asks for that place once
//! (`volume/together.rs`).

use glam::{IVec3, Vec3};

use super::super::Skipping;
use super::super::locked_fills::{BLOCK, BLOCKS};
use super::{Locked, Warp};
use crate::brick::{Brick, BrickCoord};
use crate::mask::{MaskBrick, PROTECTED, resolved};
use crate::paint::drift::STRAY;
use crate::paint::field::{PaintBrick, Rgba};
use crate::volume::together::{Brings, Warps};
use crate::volume::{Bits, BrickPreview, BrickVerdict, Held};

/// One event of a Move over the box of one anchor.
///
/// **The mask travels with the material.** Reported as a mask that hangs in
/// the air: drag an unmasked finger towards a masked ring and the finger
/// arrives masked, because the warp moved the field and left protection nailed
/// to the lattice. Every other warp in the workspace carries the mask
/// (`shifted`, `rotated`, `resampled` and `warped` all do, each with a test),
/// and this was the one that did not.
///
/// **The paint travels with the material too**, a layer at a time from each
/// one's own lock. From the voxel whose paint belongs there, by the drift,
/// which is not always the nearest. What it is still out by is written once, as
/// the lock is let go: `MoveStroke::end`.
///
/// All of them by the same displacement and the same share left free, which is
/// one [`Warps::source`], so that they cannot come apart. And all through the
/// door that records: the mask and the paint are the document as the field is,
/// and a bare write is a carry that undo cannot put back (issue 424). It
/// records each brick once, before the first write, so the mirrors of one
/// gesture share one snapshot of a brick they both reach.
pub(super) struct Carried<'a> {
    pub(super) warp: Warp,
    pub(super) locked: &'a Locked,
    pub(super) skipping: Skipping,
}

/// Where the material of a voxel comes from, in voxels.
#[derive(Clone, Copy)]
pub(super) struct From {
    place: Vec3,
    /// It is the voxel's own place, to the bit.
    still: bool,
}

/// Where each block of a brick comes from ([`Warp::comes_from`]), X fastest:
/// worked out for the first of the grids that asks, and the same for the rest.
type Blocks = Vec<Option<(IVec3, IVec3)>>;

impl Carried<'_> {
    /// How much further than the warp the paint is read from.
    fn stray(&self) -> i32 {
        if self.locked.drift.any() { STRAY } else { 0 }
    }

    /// Where a block of the brick at `coord` comes from, by its low corner.
    fn blocks<'b>(
        &self,
        blocks: &'b mut Blocks,
        coord: BrickCoord,
    ) -> impl Fn(IVec3, IVec3) -> Option<(IVec3, IVec3)> + 'b {
        let (origin, side, across) = (coord.origin(), BLOCK as i32, BLOCKS as i32);
        if blocks.is_empty() {
            blocks.extend((0..across.pow(3)).map(|index| {
                let block = IVec3::new(index, index / across, index / across.pow(2)) % across;
                let lo = origin + block * side;
                self.warp.comes_from(self.locked, lo, lo + side - 1)
            }));
        }
        let blocks = &*blocks;
        move |lo, _| {
            let block = (lo - origin) / side;
            blocks[(block.x + across * (block.y + across * block.z)) as usize]
        }
    }
}

impl Warps for Carried<'_> {
    type Source = From;
    type Brick = Blocks;

    /// What is protected is read from the LOCKED mask and not the live one,
    /// here and in `Warp::verdict`: the event moves the mask, and a live read
    /// would feed the next event a mask this event had just moved, so the drag
    /// would creep while the pointer stood still. That is the accumulation
    /// [`super::MoveStroke`] warns about.
    #[inline]
    fn source(&self, voxel: IVec3, position: Vec3) -> Option<From> {
        let free = self.locked.free(voxel);
        // Explicitly, and not by way of a zero displacement. A zero
        // displacement makes the warp resample the LOCKED COPY at the voxel,
        // which is the value at lock time rather than the value now; within a
        // gesture those coincide by induction, but this is a different
        // expression and it is exactly the class of difference the On against
        // Off equivalence test exists to catch. And a saturated byte of the
        // mask could be rounded down off PROTECTED by it.
        if free <= 0.0 {
            return None;
        }
        // `None` is outside every falloff, so no drag this gesture could have
        // would move the voxel and it still holds its locked value. Resampling
        // would be eight reads and seven interpolations to arrive back at
        // itself, over the near half of the box that a ball does not fill.
        //
        // The test is the falloff and NOT the displacement: a displacement of
        // zero is what a drag that has come back to where it started produces,
        // and those voxels are exactly the ones that have to be written to put
        // the form back.
        let displacement = self.warp.displacement(position)?;
        // Inside, this reads from behind along the drag, which is also what
        // puts the body back where a previous, longer drag had moved it from:
        // nothing here accumulates.
        //
        // The mask scales the DISPLACEMENT rather than blending the warped
        // value against the old one. A partly applied domain warp is still a
        // domain warp and still cannot invent detail; a blend between two
        // resamples is a comb filter, and across the thirty overlapping stamps
        // of a real stroke that is a visible ghost.
        let shift = displacement * free;
        let place = (position - shift) / self.warp.voxel_size;
        Some(From { place, still: shift == Vec3::ZERO })
    }
}

impl Brings<Brick> for Carried<'_> {
    fn verdict(&self, _: usize, preview: &BrickPreview) -> BrickVerdict {
        self.warp.verdict(self.skipping, self.locked, &self.locked.fills, 0, preview)
    }

    fn leave(
        &self,
        _: usize,
        blocks: &mut Blocks,
        coord: BrickCoord,
        held: Held<'_>,
        lines: &mut Bits,
    ) {
        if self.skipping == Skipping::On {
            let from = self.blocks(blocks, coord);
            self.locked.fills.leave_blocks(coord, held, |value| value, lines, from);
        }
    }

    #[inline]
    fn brought(&self, _: usize, _: IVec3, from: From) -> f32 {
        self.locked.field.sample(from.place)
    }
}

/// Protection is resolved on both sides, as the lock is.
impl Brings<MaskBrick> for Carried<'_> {
    fn verdict(&self, _: usize, preview: &BrickPreview<u8>) -> BrickVerdict {
        self.warp.verdict(self.skipping, self.locked, &self.locked.mask_fills, 0, preview)
    }

    fn leave(
        &self,
        _: usize,
        blocks: &mut Blocks,
        coord: BrickCoord,
        held: Held<'_, u8>,
        lines: &mut Bits,
    ) {
        if self.skipping == Skipping::On {
            let from = self.blocks(blocks, coord);
            let stored = |byte| resolved(byte, self.locked.inverted);
            self.locked.mask_fills.leave_blocks(coord, held, stored, lines, from);
        }
    }

    #[inline]
    fn brought(&self, _: usize, _: IVec3, from: From) -> u8 {
        self.locked.mask.sample(from.place).clamp(0.0, PROTECTED as f32).round() as u8
    }
}

impl Brings<PaintBrick> for Carried<'_> {
    fn verdict(&self, layer: usize, preview: &BrickPreview<Rgba>) -> BrickVerdict {
        let fills = &self.locked.rgba_fills[layer];
        self.warp.verdict(self.skipping, self.locked, fills, self.stray(), preview)
    }

    fn leave(
        &self,
        layer: usize,
        blocks: &mut Blocks,
        coord: BrickCoord,
        held: Held<'_, Rgba>,
        lines: &mut Bits,
    ) {
        if self.skipping == Skipping::On {
            let (from, stray) = (self.blocks(blocks, coord), self.stray());
            let from = |lo, hi| from(lo, hi).map(|(lo, hi)| (lo - stray, hi + stray));
            self.locked.rgba_fills[layer].leave_blocks(coord, held, |rgba| rgba, lines, from);
        }
    }

    #[inline]
    fn brought(&self, layer: usize, voxel: IVec3, from: From) -> Rgba {
        let locked = &self.locked.rgba[layer];
        if from.still {
            return locked.get(voxel);
        }
        locked.get(self.locked.drift.source(from.place).0)
    }
}
