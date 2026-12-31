// SPDX-License-Identifier: AGPL-3.0-only

//! The one memory ceiling a project is read and written under, and what each
//! brick of it costs once loaded.
//!
//! **One total and one ceiling for the whole document**: the bodies' bricks,
//! their masks, the paint, each layer's paint and what a stack of layers is
//! put together into. The reader charges each brick to a [`Charge`] before it
//! is allocated, so the bricks a file makes the reader hold are at most the
//! ceiling, whatever its bytes claim (what else a read holds while it reads
//! is said at [`Charge::bricks`]). A packed brick is a
//! few dozen bytes in a file and 131,072 in memory: a ceiling on a section's length
//! bounds its bytes, not what they expand to, which is why this is counted
//! in memory and not in bytes read (issue 529).
//!
//! The writer charges the same bricks at the same rates before a byte goes
//! out ([`super::refuse_bytes`]), so a document that saves is one that opens.

use crate::brick::{BRICK_VOXELS, Brick, BrickCoord};
use crate::mask::MaskBrick;
use crate::paint::field::{PaintBrick, Rgba};
use crate::paint::layers::MAX_LAYERS;

/// The ceiling, as the integer the format counts against.
///
/// [`super::MAX_VOLUME_BYTES`] is an `f64` because every other consumer
/// multiplies it by a predicted growth factor. The reader adds whole bytes to
/// a running total and compares, so it wants the integer, derived from the
/// `f64` rather than written out again, because two spellings of one ceiling
/// is how they drift apart.
pub const MAX_DOCUMENT_BYTES: u64 = super::MAX_VOLUME_BYTES as u64;

/// Which kind of brick is charged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BrickOf {
    /// A body's distance field: an `f32` a voxel.
    Field,
    /// A body's mask: a byte a voxel.
    Mask,
    /// Paint, a layer's or the stack's put together: four bytes a voxel.
    Paint,
}

impl BrickOf {
    /// Memory one brick of this kind occupies once loaded: its map entry,
    /// and its array where it has one.
    ///
    /// **The entry is load-bearing rather than pedantic.** Without it a
    /// uniform brick would charge nothing, or four bytes, and a file claiming
    /// billions of them would pass the ceiling while asking for hundreds of
    /// gigabytes of hash map. A mask brick may exist where no field brick
    /// does, and paint may lie anywhere within reach, so nothing but this
    /// bounds their counts.
    pub(crate) const fn bytes(self, dense: bool) -> u64 {
        let (entry, array) = match self {
            BrickOf::Field => {
                (size_of::<BrickCoord>() + size_of::<Brick>(), size_of::<[f32; BRICK_VOXELS]>())
            }
            BrickOf::Mask => {
                (size_of::<BrickCoord>() + size_of::<MaskBrick>(), size_of::<[u8; BRICK_VOXELS]>())
            }
            BrickOf::Paint => (
                size_of::<BrickCoord>() + size_of::<PaintBrick>(),
                size_of::<[Rgba; BRICK_VOXELS]>(),
            ),
        };
        (entry + if dense { array } else { 0 }) as u64
    }
}

/// A total that passed its ceiling: what it came to, and the ceiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OverCeiling {
    pub(crate) bytes: u64,
    pub(crate) limit: u64,
}

/// Why a section's bytes went no further than they did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refused {
    /// They are not a section this build could have written.
    Unreadable,
    /// What they hold would pass the ceiling.
    Over(OverCeiling),
}

impl From<std::io::Error> for Refused {
    /// The section's bytes ended too soon. Where it was the file that did, or
    /// that failed, its piece keeps that ([`super::piece::Piece::failure`]).
    fn from(_: std::io::Error) -> Refused {
        Refused::Unreadable
    }
}

impl From<OverCeiling> for Refused {
    fn from(over: OverCeiling) -> Refused {
        Refused::Over(over)
    }
}

/// A document's running memory total, held to a ceiling.
///
/// `limit` is a field rather than [`MAX_DOCUMENT_BYTES`] read straight out of
/// the module because six gibibytes is unreachable from a test: a gate no
/// test can enter is a gate that can be deleted with the suite still green.
/// A reader's and a writer's are made under the ceiling their caller names
/// ([`super::read_under`], [`super::write_under`]), and [`Charge::document`]
/// where it names none.
///
/// **Not `Copy` and not `Clone`:** it is a running ledger, and one charged
/// on an accidental copy (`let mut c = *charge;`) loses what it was
/// charged. It is passed `&mut` everywhere.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Charge {
    total: u64,
    limit: u64,
}

impl Charge {
    /// Nothing charged yet, under the document's ceiling.
    pub(crate) const fn document() -> Charge {
        Charge::under(MAX_DOCUMENT_BYTES)
    }

    /// Nothing charged yet, under `limit`.
    pub(crate) const fn under(limit: u64) -> Charge {
        Charge { total: 0, limit }
    }

    /// What has been charged so far.
    pub(crate) fn total(&self) -> u64 {
        self.total
    }

    /// Charge `count` bricks of a kind, or refuse them, uncharged, where
    /// they would take the total past the ceiling: what was charged is then
    /// never past it. A total exactly at the ceiling is inside it.
    ///
    /// **What is charged is the bricks, not all a read asks the allocator
    /// for.** A map's spare buckets, the mark that has each brick meshed and
    /// what a grid keeps beside its bricks are not charged. They are nothing
    /// beside a dense brick, and the most of a uniform one: at its height a
    /// read of dense bricks takes what they are charged, and one of uniform
    /// bricks, where a map has just doubled, 5.7 times it for a body, 7.8 for
    /// a mask and 3.3 for paint, measured with a counting allocator
    /// (`tests/what_a_read_takes.rs`, which holds it to that). All but a little
    /// of that is what the document goes on holding. Nothing is held twice on
    /// the way: a map has its room taken once and a section is decoded as it is
    /// read (issue 557), where the same four took 2.3, 7.2, 9.4 and 6.8 times.
    /// A packed brick is read to one buffer that a whole grid uses again,
    /// never longer than a dense brick.
    ///
    /// The reader charges one brick at a time, before it allocates it; the
    /// writer charges a census row at a time. The total is the same either
    /// way, and so is where it passes the ceiling.
    pub(crate) fn bricks(
        &mut self,
        of: BrickOf,
        dense: bool,
        count: u64,
    ) -> Result<(), OverCeiling> {
        let total = self.total.saturating_add(count.saturating_mul(of.bytes(dense)));
        if total > self.limit {
            return Err(OverCeiling { bytes: total, limit: self.limit });
        }
        self.total = total;
        Ok(())
    }

    /// Whether `count` more bricks could fit at the least each can cost,
    /// without charging them: a count read from a file, refused before a
    /// brick of it is read. Each is charged at what it costs as it arrives.
    pub(crate) fn could_hold(&self, of: BrickOf, count: u64) -> Result<(), OverCeiling> {
        let floor = self.total.saturating_add(count.saturating_mul(of.bytes(false)));
        if floor > self.limit {
            return Err(OverCeiling { bytes: floor, limit: self.limit });
        }
        Ok(())
    }

    /// Whether a section of bricks `length` bytes long in the file could fit,
    /// without charging it: a length refused before a byte of it is read. A
    /// brick is never longer in the file than it is charged once read (its
    /// coordinate, its tag, and at most its array), so a section longer than
    /// what is left and [`BESIDE_BRICKS`] holds bricks that do not fit.
    pub(crate) fn could_hold_a_section(&self, length: u64) -> Result<(), OverCeiling> {
        let bytes = self.total.saturating_add(length);
        if bytes.saturating_sub(BESIDE_BRICKS) > self.limit {
            return Err(OverCeiling { bytes, limit: self.limit });
        }
        Ok(())
    }
}

/// The most a section of paint holds beside its bricks: for each layer of
/// each body a name and a record, whose counts and lengths are far under the
/// 64 bytes given them. About 67 MB, by arithmetic.
const BESIDE_BRICKS: u64 = (crate::body::MAX_BODIES * MAX_LAYERS * (u16::MAX as usize + 64)) as u64;

#[cfg(test)]
mod tests {
    use super::*;

    /// The rates the total is made of, pinned so that a change to either
    /// side of the format has to move both. A dense mask brick is a quarter
    /// of a dense field brick, the +25% every figure about masking is
    /// arithmetic over; a dense paint brick is as large as a field brick,
    /// four bytes a voxel.
    #[test]
    fn a_brick_costs_its_entry_and_its_array() {
        let entry = |of: BrickOf| of.bytes(false);
        for of in [BrickOf::Field, BrickOf::Mask, BrickOf::Paint] {
            assert!(entry(of) > 0, "{of:?}: a uniform brick charging nothing bounds nothing");
        }
        assert_eq!(BrickOf::Field.bytes(true) - entry(BrickOf::Field), 131_072);
        assert_eq!(BrickOf::Mask.bytes(true) - entry(BrickOf::Mask), 32_768);
        assert_eq!(BrickOf::Paint.bytes(true) - entry(BrickOf::Paint), 131_072);
    }

    /// What bounds a section's length by its charge: no brick is longer in
    /// the file, with its coordinate and its tag, than it is charged.
    #[test]
    fn a_paint_brick_is_no_longer_in_the_file_than_it_is_charged() {
        let (coordinate, tag) = (12, 1);
        for (dense, holds) in [(false, 4), (true, BRICK_VOXELS as u64 * 4)] {
            assert!(coordinate + tag + holds <= BrickOf::Paint.bytes(dense), "dense: {dense}");
        }
    }

    /// At the ceiling is inside it; one byte past is refused with the total
    /// it would reach, and not charged; and a floor is not charged.
    #[test]
    fn the_ceiling_is_inside_and_one_byte_past_it_is_not() {
        let each = BrickOf::Paint.bytes(true);
        let mut charge = Charge::under(3 * each);
        charge.bricks(BrickOf::Paint, true, 3).expect("exactly at the ceiling");
        assert_eq!(charge.total(), 3 * each);
        assert_eq!(
            charge.could_hold(BrickOf::Paint, 1),
            Err(OverCeiling { bytes: 3 * each + BrickOf::Paint.bytes(false), limit: 3 * each })
        );
        assert_eq!(charge.total(), 3 * each, "a floor was charged");
        assert_eq!(
            charge.bricks(BrickOf::Mask, false, 1),
            Err(OverCeiling { bytes: 3 * each + BrickOf::Mask.bytes(false), limit: 3 * each })
        );
        assert_eq!(charge.total(), 3 * each, "a refused brick was charged");
        for section in [0, BESIDE_BRICKS] {
            assert_eq!(
                charge.could_hold_a_section(section),
                Ok(()),
                "{section} bytes, at the ceiling"
            );
        }
        for section in [BESIDE_BRICKS + 1, u64::MAX] {
            let bytes = (3 * each).saturating_add(section);
            let past = Err(OverCeiling { bytes, limit: 3 * each });
            assert_eq!(charge.could_hold_a_section(section), past, "{section} bytes");
        }
        let mut huge = Charge::document();
        assert!(huge.bricks(BrickOf::Field, true, u64::MAX).is_err(), "a count that overflows");
    }
}
