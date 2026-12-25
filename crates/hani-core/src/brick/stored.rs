// SPDX-License-Identifier: AGPL-3.0-only

//! A brick as it is kept where nobody reads it: in undo history, in a
//! `.hani` file and in the autosave (issue 674).
//!
//! **One coding a kind of value, and one type that holds any of them.** The
//! field's distances pack by the line ([`super::lines`]), and a mask's bytes
//! and a paint's colours by runs of one value ([`super::runs`]); which it is
//! belongs to the value ([`Packs`]). [`Stored`] is the smallest of three
//! forms, one value, packed or whole, and says which by [`Kind`], whose
//! number is the tag in the file. The bytes history holds are the bytes the
//! file has, made by one packer and read by one reader.
//!
//! **To the bit, always.** Nothing here rounds, and nothing compares two
//! values but by their bits, so that a not-a-number and a minus nought come
//! back as they went in.
//!
//! A packed block says how long it is in its first [`HEADING`] bytes, and
//! one no smaller than the voxels themselves is never written. So a reader
//! refuses a length no writer gave before it sets anything aside, and holds
//! at most one whole block of bytes that are not yet a brick.
//!
//! Every number is little endian, and the voxels are taken as they lie in
//! memory, so a machine of the other order does not build this.

use std::io::Read;

use bytemuck::Zeroable;

use super::{BRICK_VOXELS, Brick, Voxels};
use crate::mask::MaskBrick;
use crate::paint::field::{PaintBrick, Rgba};
use crate::tally;

const _: () = assert!(cfg!(target_endian = "little"), "a packed block is cast as it lies");

/// Bytes at the front of a packed block, from which its length follows.
pub(super) const HEADING: usize = 4;

/// Bytes a block of these takes written whole.
pub(super) const fn whole<T>() -> usize {
    size_of::<[T; BRICK_VOXELS]>()
}

/// A packed block that does not make a block: no packer here wrote it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Malformed;

/// A voxel's value, and how a block of them packs.
pub(crate) trait Packs: bytemuck::Pod + PartialEq + Send + Sync {
    /// The block packed, or `None` where that is no smaller than the block.
    fn pack(block: &[Self; BRICK_VOXELS]) -> Option<Box<[u8]>>;

    /// How many bytes [`Packs::pack`] gives, or the block's own where it
    /// gives none. By the packer's own arithmetic, without packing.
    fn packed_bytes(block: &[Self; BRICK_VOXELS]) -> usize;

    /// How many bytes a packed block is, its heading among them, by that
    /// heading. Anything at all may be claimed.
    fn claimed(heading: [u8; HEADING]) -> u64;

    /// A packed block's voxels into `block`, or a refusal of bytes no packer
    /// wrote, with the block then part written. Each value that is in the
    /// bytes goes through `admit` once, wherever it is repeated to.
    fn unpack<E: From<Malformed>>(
        packed: &[u8],
        block: &mut [Self; BRICK_VOXELS],
        admit: impl Fn(Self) -> Result<Self, E>,
    ) -> Result<(), E>;
}

/// A brick of one grid, whichever: a tile of one value, or voxels.
pub(crate) trait Block: Sized {
    type Value: Packs;

    fn tile(value: Self::Value) -> Self;
    fn dense(voxels: Voxels<Self::Value>) -> Self;
    fn parts(&self) -> Parts<'_, Self::Value>;
}

/// What a [`Block`] is.
pub(crate) enum Parts<'a, T> {
    Tile(T),
    Dense(&'a Voxels<T>),
}

macro_rules! block {
    ($brick:ident, $value:ty) => {
        impl Block for $brick {
            type Value = $value;

            fn tile(value: $value) -> Self {
                $brick::Uniform(value)
            }

            fn dense(voxels: Voxels<$value>) -> Self {
                $brick::Dense(voxels)
            }

            fn parts(&self) -> Parts<'_, $value> {
                match self {
                    $brick::Uniform(value) => Parts::Tile(*value),
                    $brick::Dense(voxels) => Parts::Dense(voxels),
                }
            }
        }
    };
}

block!(Brick, f32);
block!(MaskBrick, u8);
block!(PaintBrick, Rgba);

/// Which form a brick is kept in: the tag of a brick's record in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Kind {
    /// One value.
    Uniform = 0,
    /// A packed block, which says its own length.
    Packed = 1,
    /// Every voxel's value.
    Whole = 2,
}

impl Kind {
    pub(crate) fn of(tag: u8) -> Option<Kind> {
        [Kind::Uniform, Kind::Packed, Kind::Whole].into_iter().find(|kind| *kind as u8 == tag)
    }
}

/// A brick kept: the smallest of the forms it can take, and never read
/// directly.
///
/// A narrow band field is a thin shell of distances between two constants,
/// and packs to between a fifth and a two hundredth of its voxels
/// (`docs/PERFORMANCE.md`, under issue 674).
///
/// **Never the live volume.** Sculpting needs any voxel at any time, which
/// a packed block cannot give. The cost is one pass over a brick when it is
/// put away and one when it is brought back.
#[derive(Debug, Clone)]
pub(crate) enum Stored<T = f32> {
    /// Every voxel holds this value; free, as it is live.
    Uniform(T),
    /// As [`Packs::pack`] made it.
    Packed(Box<[u8]>),
    /// Verbatim, and shared with whoever else holds those voxels: a brick that
    /// packing would make no smaller, or one nobody has packed yet.
    Whole(Voxels<T>),
}

impl<T: Packs> Stored<T> {
    /// A live brick, put away.
    pub(crate) fn of(brick: &impl Block<Value = T>) -> Self {
        let mut stored = Self::loose(brick);
        stored.tighten();
        stored
    }

    /// A live brick put away as it lies, its voxels shared, for whoever packs
    /// it later ([`Stored::tighten`]).
    pub(crate) fn loose(brick: &impl Block<Value = T>) -> Self {
        match brick.parts() {
            Parts::Tile(value) => Stored::Uniform(value),
            Parts::Dense(voxels) => Stored::Whole(voxels.clone()),
        }
    }

    /// Pack voxels held whole, where that is smaller, and say how many bytes
    /// smaller.
    pub(crate) fn tighten(&mut self) -> usize {
        let Stored::Whole(voxels) = self else {
            return 0;
        };
        let Some(packed) = T::pack(voxels) else {
            return 0;
        };
        tally::copied(|| packed.len());
        let saved = whole::<T>() - packed.len();
        *self = Stored::Packed(packed);
        saved
    }

    /// The live brick this was made of, bit for bit.
    pub(crate) fn brick<B: Block<Value = T>>(&self) -> B {
        match self {
            Stored::Uniform(value) => B::tile(*value),
            Stored::Whole(voxels) => B::dense(voxels.clone()),
            Stored::Packed(packed) => {
                tally::copied(whole::<T>);
                let mut voxels = Voxels::filled(T::zeroed());
                T::unpack::<Malformed>(packed, voxels.writable(), Ok)
                    .expect("a block this build packed");
                B::dense(voxels)
            }
        }
    }

    pub(crate) fn kind(&self) -> Kind {
        match self {
            Stored::Uniform(_) => Kind::Uniform,
            Stored::Packed(_) => Kind::Packed,
            Stored::Whole(_) => Kind::Whole,
        }
    }

    /// What this costs the budget that holds it. Voxels that are shared are
    /// counted in full, for the reason [`Brick::heap_bytes`] gives.
    pub(crate) fn heap_bytes(&self) -> usize {
        match self {
            Stored::Uniform(_) => 0,
            Stored::Packed(packed) => packed.len(),
            Stored::Whole(_) => whole::<T>(),
        }
    }

    /// What `brick` WOULD cost put away, without putting it away: for a
    /// planner that quotes a gesture's undo before running it, as a merge
    /// does of a whole body. The packer's own arithmetic and not a ratio,
    /// which would quote a brick that is all shell far too low.
    pub(crate) fn predicted_bytes(brick: &impl Block<Value = T>) -> usize {
        match brick.parts() {
            Parts::Tile(_) => 0,
            Parts::Dense(voxels) => T::packed_bytes(voxels),
        }
    }

    /// Its tag and its bytes, as [`read`] takes them back.
    pub(crate) fn write(&self, out: &mut Vec<u8>) {
        out.push(self.kind() as u8);
        match self {
            Stored::Uniform(value) => out.extend_from_slice(bytemuck::bytes_of(value)),
            Stored::Packed(packed) => out.extend_from_slice(packed),
            Stored::Whole(voxels) => out.extend_from_slice(bytemuck::cast_slice(&voxels[..])),
        }
    }
}

/// The brick of a record written by [`Stored::write`], after its tag, from
/// bytes that may say anything. **The caller has charged for the brick
/// already** ([`Kind::Uniform`] is a tile, and either of the others a dense
/// brick), since this allocates it.
///
/// Every value in the bytes goes through `admit`, which refuses what the
/// grid cannot hold or puts it as the grid holds it. `scratch` is where a
/// packed block is read to, at most a whole block's bytes, and is reused.
pub(crate) fn read<B: Block, E: From<Malformed> + From<std::io::Error>>(
    kind: Kind,
    input: &mut impl Read,
    scratch: &mut Vec<u8>,
    admit: impl Fn(B::Value) -> Result<B::Value, E>,
) -> Result<B, E> {
    match kind {
        Kind::Uniform => {
            let mut value = B::Value::zeroed();
            input.read_exact(bytemuck::bytes_of_mut(&mut value))?;
            Ok(B::tile(admit(value)?))
        }
        Kind::Packed => {
            let mut heading = [0; HEADING];
            input.read_exact(&mut heading)?;
            // A packer never writes a block that comes to as much as its
            // voxels, so one that claims to is not a packer's.
            let claimed = B::Value::claimed(heading);
            if claimed >= whole::<B::Value>() as u64 {
                return Err(Malformed.into());
            }
            scratch.clear();
            scratch.reserve_exact(claimed as usize);
            scratch.extend_from_slice(&heading);
            scratch.resize(claimed as usize, 0);
            input.read_exact(&mut scratch[HEADING..])?;
            let mut voxels = Voxels::filled(B::Value::zeroed());
            B::Value::unpack(scratch, voxels.writable(), admit)?;
            Ok(B::dense(voxels))
        }
        Kind::Whole => {
            let mut voxels = Voxels::filled(B::Value::zeroed());
            let values = voxels.writable();
            input.read_exact(bytemuck::cast_slice_mut(&mut values[..]))?;
            for value in values {
                *value = admit(*value)?;
            }
            Ok(B::dense(voxels))
        }
    }
}

#[cfg(test)]
#[path = "stored_tests.rs"]
mod tests;
