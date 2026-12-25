// SPDX-License-Identifier: AGPL-3.0-only

//! A block of distances by the line: how the field packs ([`super::stored`]).
//!
//! A narrow band field is a thin shell of distances between two constants,
//! [`INSIDE`] and [`OUTSIDE`]. A line of 32 voxels along X is then nearly
//! always one constant, a run of distances and the other constant, and most
//! lines away from the shell are the line before over again. So a block is a
//! head for each line that says where its distances are, and then those
//! distances raw, one after another.
//!
//! ```text
//! 0..2   bytes of heads       u16
//! 2..4   how many distances   u16
//! 4..    the heads, then the distances as f32
//! ```
//!
//! The heads are the block's 1,024 lines in order, along Y and then Z, as
//! groups of 1 to 64 lines: a byte with what the lines are in its two top
//! bits and one less than how many in the rest.
//!
//! * `0`: each is the line before it over again.
//! * `1`: each is the line 32 before it, its neighbour along Z.
//! * `2`: each has a head of its own, which follow. Two bytes: where its
//!   distances begin (bits 0 to 5), how many (6 to 11), and which constant is
//!   before them (12) and after them (13), 0 for inside and 1 for outside. Or
//!   bit 14 and nothing else, for a line that is not of that shape, and two
//!   u32 more: a bit for each voxel that has a distance, and one for each
//!   that is outside, the rest being inside.
//!
//! A "distance" here is any value whose bits are not one of the two
//! constants', and lines are compared by their bits, so that every value
//! there is comes back.

use contracts::debug_ensures;

use super::stored::{HEADING, Malformed, Packs, whole};
use super::{BRICK_DIM, BRICK_VOXELS, INSIDE, OUTSIDE};
use crate::volume::line_ends;

type Line = [f32; BRICK_DIM];

const LINES: usize = BRICK_DIM * BRICK_DIM;

/// Lines to the neighbour along Z.
const LAYER: usize = BRICK_DIM;

// A voxel of a line is a bit of a u32, and a count of distances a u16.
const _: () = assert!(BRICK_DIM == 32);

/// What a group of lines is, in the top two bits of its byte.
const AGAIN: u8 = 0;
const BACK: u8 = 1;
const OWN: u8 = 2;
/// One less than how many lines a group is.
const COUNT: u8 = (1 << 6) - 1;

/// A head that says its line in two sets of bits.
const GENERAL: u16 = 1 << 14;

/// The most bytes the heads can come to: a group a line, and each line a
/// general head.
const MOST_HEADS: usize = LINES * (1 + 2 + 4 + 4);
const _: () = assert!(MOST_HEADS <= u16::MAX as usize);

/// The lowest `count` bits.
fn low(count: u32) -> u32 {
    if count < 32 { (1 << count) - 1 } else { u32::MAX }
}

/// A block's heads, and which voxels of each line go out as distances.
struct Plan {
    heads: Vec<u8>,
    near: [u32; LINES],
    distances: usize,
}

impl Plan {
    fn of(block: &[f32; BRICK_VOXELS]) -> Plan {
        let lines = block.as_chunks::<BRICK_DIM>().0;
        let mut plan =
            Plan { heads: Vec::with_capacity(MOST_HEADS), near: [0; LINES], distances: 0 };
        let mut group = None;
        for (at, line) in lines.iter().enumerate() {
            let same = |back: usize| at >= back && bits(line) == bits(&lines[at - back]);
            let what = if same(1) {
                AGAIN
            } else if same(LAYER) {
                BACK
            } else {
                OWN
            };
            match group {
                Some(byte) if plan.heads[byte] >> 6 == what && plan.heads[byte] & COUNT < COUNT => {
                    plan.heads[byte] += 1;
                }
                _ => {
                    group = Some(plan.heads.len());
                    plan.heads.push(what << 6);
                }
            }
            if what == OWN {
                plan.near[at] = head(line, &mut plan.heads);
                plan.distances += plan.near[at].count_ones() as usize;
            }
        }
        plan
    }

    /// How many bytes the block packs to.
    fn bytes(&self) -> usize {
        HEADING + self.heads.len() + self.distances * size_of::<f32>()
    }
}

fn bits(line: &Line) -> &[u32; BRICK_DIM] {
    bytemuck::cast_ref(line)
}

/// One line's own head, onto `heads`; which of its voxels are distances.
fn head(line: &Line, heads: &mut Vec<u8>) -> u32 {
    let (inside, outside) = line_ends(line);
    let near = !(inside | outside);
    let start = if near == 0 {
        inside.trailing_ones().max(outside.trailing_ones())
    } else {
        near.trailing_zeros()
    };
    let length = near.checked_shr(start).unwrap_or(0).trailing_ones();
    // Which constant, where they are all one.
    let constant = |voxels: u32| {
        if inside & voxels == voxels {
            Some(0)
        } else if outside & voxels == voxels {
            Some(1)
        } else {
            None
        }
    };
    match (constant(low(start)), constant(!low(start + length))) {
        (Some(before), Some(after)) => {
            let head = start as u16 | (length as u16) << 6 | before << 12 | after << 13;
            heads.extend_from_slice(&head.to_le_bytes());
        }
        _ => {
            heads.extend_from_slice(&GENERAL.to_le_bytes());
            heads.extend_from_slice(&near.to_le_bytes());
            heads.extend_from_slice(&outside.to_le_bytes());
        }
    }
    near
}

/// Each run of voxels whose bit is set, as a range of the line.
fn runs(mut voxels: u32) -> impl Iterator<Item = std::ops::Range<usize>> {
    std::iter::from_fn(move || {
        if voxels == 0 {
            return None;
        }
        let from = voxels.trailing_zeros();
        let to = from + (voxels >> from).trailing_ones();
        voxels &= !low(to);
        Some(from as usize..to as usize)
    })
}

/// The next bytes of the heads, or a refusal where they have run out.
fn take<const N: usize>(heads: &mut &[u8]) -> Result<[u8; N], Malformed> {
    let (these, rest) = heads.split_first_chunk().ok_or(Malformed)?;
    *heads = rest;
    Ok(*these)
}

/// A line's two constants where its head puts them, and which of its voxels
/// are the distances still to be filled in.
fn open(heads: &mut &[u8], line: &mut Line) -> Result<u32, Malformed> {
    let head = u16::from_le_bytes(take(heads)?);
    if head == GENERAL {
        let near = u32::from_le_bytes(take(heads)?);
        let outside = u32::from_le_bytes(take(heads)?);
        if near & outside != 0 {
            return Err(Malformed);
        }
        line.fill(INSIDE);
        for run in runs(outside) {
            line[run].fill(OUTSIDE);
        }
        return Ok(near);
    }
    let (start, length) = (usize::from(head & 63), usize::from(head >> 6 & 63));
    if head >= GENERAL || start + length > BRICK_DIM {
        return Err(Malformed);
    }
    let end = |bit: u16| if head & bit == 0 { INSIDE } else { OUTSIDE };
    line[..start].fill(end(1 << 12));
    line[start + length..].fill(end(1 << 13));
    Ok(low((start + length) as u32) & !low(start as u32))
}

impl Packs for f32 {
    #[debug_ensures(
        ret.as_ref().map_or(whole::<f32>(), |packed| packed.len()) == Self::packed_bytes(block)
    )]
    fn pack(block: &[f32; BRICK_VOXELS]) -> Option<Box<[u8]>> {
        let plan = Plan::of(block);
        if plan.bytes() >= whole::<f32>() {
            return None;
        }
        let mut out = Vec::with_capacity(plan.bytes());
        // Both fit: `MOST_HEADS`, and fewer distances than a block has.
        out.extend_from_slice(&(plan.heads.len() as u16).to_le_bytes());
        out.extend_from_slice(&(plan.distances as u16).to_le_bytes());
        out.extend_from_slice(&plan.heads);
        for (line, near) in block.as_chunks::<BRICK_DIM>().0.iter().zip(plan.near) {
            for run in runs(near) {
                out.extend_from_slice(bytemuck::cast_slice(&line[run]));
            }
        }
        Some(out.into_boxed_slice())
    }

    fn packed_bytes(block: &[f32; BRICK_VOXELS]) -> usize {
        Plan::of(block).bytes().min(whole::<f32>())
    }

    fn claimed([h0, h1, d0, d1]: [u8; HEADING]) -> u64 {
        let heads = u64::from(u16::from_le_bytes([h0, h1]));
        let distances = u64::from(u16::from_le_bytes([d0, d1]));
        HEADING as u64 + heads + distances * size_of::<f32>() as u64
    }

    fn unpack<E: From<Malformed>>(
        packed: &[u8],
        block: &mut [f32; BRICK_VOXELS],
        admit: impl Fn(f32) -> Result<f32, E>,
    ) -> Result<(), E> {
        let (heading, rest) = packed.split_first_chunk().ok_or(Malformed)?;
        if packed.len() as u64 != Self::claimed(*heading) {
            return Err(Malformed.into());
        }
        let (mut heads, mut distances) =
            rest.split_at(usize::from(u16::from_le_bytes([heading[0], heading[1]])));
        let lines = block.as_chunks_mut::<BRICK_DIM>().0;
        let mut at = 0;
        while !heads.is_empty() {
            let [group] = take(&mut heads)?;
            let to = at + usize::from(group & COUNT) + 1;
            if to > LINES {
                return Err(Malformed.into());
            }
            match group >> 6 {
                AGAIN if at >= 1 => {
                    let line = lines[at - 1];
                    lines[at..to].fill(line);
                }
                BACK if at >= LAYER => {
                    for line in at..to {
                        lines[line] = lines[line - LAYER];
                    }
                }
                OWN => {
                    for line in &mut lines[at..to] {
                        for run in runs(open(&mut heads, line)?) {
                            let bytes = run.len() * size_of::<f32>();
                            let (these, after) =
                                distances.split_at_checked(bytes).ok_or(Malformed)?;
                            distances = after;
                            for (voxel, value) in line[run].iter_mut().zip(these.as_chunks::<4>().0)
                            {
                                *voxel = admit(f32::from_le_bytes(*value))?;
                            }
                        }
                    }
                }
                _ => return Err(Malformed.into()),
            }
            at = to;
        }
        if at == LINES && distances.is_empty() { Ok(()) } else { Err(Malformed.into()) }
    }
}
