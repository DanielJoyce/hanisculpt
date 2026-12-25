// SPDX-License-Identifier: AGPL-3.0-only

//! A block as runs of one value: how a mask's bytes and a paint's colours
//! pack ([`super::stored`]).
//!
//! A mask is mostly one byte and a coat mostly one colour, with neither the
//! two known constants nor the thin shell that the field's lines are made
//! for ([`super::lines`]).
//!
//! ```text
//! 0..4   how many runs   u32
//! 4..    the runs: a length u16, never 0, and the value's bytes
//! ```
//!
//! The lengths come to [`BRICK_VOXELS`], along X, then Y, then Z.

use contracts::debug_ensures;

use super::BRICK_VOXELS;
use super::stored::{HEADING, Malformed, Packs, whole};
use crate::paint::field::Rgba;

/// Bytes a run takes: its length and its value.
const fn run<T>() -> usize {
    size_of::<u16>() + size_of::<T>()
}

/// How many bytes the block packs to.
fn bytes_of<T: Packs>(block: &[T; BRICK_VOXELS]) -> usize {
    let runs = 1 + block.windows(2).filter(|pair| pair[0] != pair[1]).count();
    HEADING + runs * run::<T>()
}

#[debug_ensures(ret.as_ref().map_or(whole::<T>(), |packed| packed.len()) == packed_bytes(block))]
fn pack<T: Packs>(block: &[T; BRICK_VOXELS]) -> Option<Box<[u8]>> {
    let bytes = bytes_of(block);
    if bytes >= whole::<T>() {
        return None;
    }
    let mut out = Vec::with_capacity(bytes);
    out.extend_from_slice(&(((bytes - HEADING) / run::<T>()) as u32).to_le_bytes());
    // A run cannot outgrow its length, which counts to 65,535.
    for same in block.chunk_by(|one, next| one == next) {
        out.extend_from_slice(&(same.len() as u16).to_le_bytes());
        out.extend_from_slice(bytemuck::bytes_of(&same[0]));
    }
    Some(out.into_boxed_slice())
}

fn packed_bytes<T: Packs>(block: &[T; BRICK_VOXELS]) -> usize {
    bytes_of(block).min(whole::<T>())
}

fn unpack<T: Packs, E: From<Malformed>>(
    packed: &[u8],
    block: &mut [T; BRICK_VOXELS],
    admit: impl Fn(T) -> Result<T, E>,
) -> Result<(), E> {
    let (heading, runs) = packed.split_first_chunk().ok_or(Malformed)?;
    if packed.len() as u64 != claimed::<T>(*heading) {
        return Err(Malformed.into());
    }
    let mut rest = &mut block[..];
    #[expect(clippy::chunks_exact_to_as_chunks, reason = "the size is a generic's, not a constant")]
    for one in runs.chunks_exact(run::<T>()) {
        let length = usize::from(u16::from_le_bytes([one[0], one[1]]));
        if length == 0 || length > rest.len() {
            return Err(Malformed.into());
        }
        let (these, after) = rest.split_at_mut(length);
        these.fill(admit(bytemuck::pod_read_unaligned(&one[2..]))?);
        rest = after;
    }
    if rest.is_empty() { Ok(()) } else { Err(Malformed.into()) }
}

fn claimed<T>(heading: [u8; HEADING]) -> u64 {
    HEADING as u64 + u64::from(u32::from_le_bytes(heading)) * run::<T>() as u64
}

macro_rules! packs_by_runs {
    ($value:ty) => {
        impl Packs for $value {
            fn pack(block: &[Self; BRICK_VOXELS]) -> Option<Box<[u8]>> {
                pack(block)
            }

            fn packed_bytes(block: &[Self; BRICK_VOXELS]) -> usize {
                packed_bytes(block)
            }

            fn claimed(heading: [u8; HEADING]) -> u64 {
                claimed::<Self>(heading)
            }

            fn unpack<E: From<Malformed>>(
                packed: &[u8],
                block: &mut [Self; BRICK_VOXELS],
                admit: impl Fn(Self) -> Result<Self, E>,
            ) -> Result<(), E> {
                unpack(packed, block, admit)
            }
        }
    };
}

packs_by_runs!(u8);
packs_by_runs!(Rgba);
