// SPDX-License-Identifier: AGPL-3.0-only

//! A whole body read a brick at a time: its field, its mask and its paint,
//! for the tests that hold two bodies to each other, or one body to a
//! number written down.
//!
//! A test that asks a [`Volume`] for a voxel pays one hash lookup for it,
//! and the starting ball of the application has tens of millions of them:
//! two thirds of the slowest test of the application was that (issue 195).
//! Everything here is one lookup a brick, and answers to the bit what
//! asking voxel by voxel answers.

use glam::{IVec3, Vec3};

use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, OUTSIDE};
use crate::brush::{BrushDirection, Stamp};
use crate::mask::{MaskBrick, MaskField, MaskSlab};
use crate::paint::field::{BARE, PaintField, PaintSlab, Rgba};
use crate::volume::Volume;

/// A body, or part of one, as bytes: what two are compared by, to the bit.
///
/// Printed, it is its length and its digest and never the bytes, so that an
/// `assert_eq!` of two, or of a struct that holds one, that fails says so
/// in a line and not in a hundred megabytes (issue 616).
#[derive(Clone, PartialEq, Eq)]
pub struct Bytes(pub Vec<u8>);

impl std::ops::Deref for Bytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl std::fmt::Debug for Bytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} bytes of digest {:016x}", self.0.len(), digest_of(&self.0))
    }
}

/// How many bytes either side of the first difference
/// [`assert_same_bytes`] prints.
const ROUND_IT: usize = 8;

/// Assert two byte strings are the same, and on failure say how long each
/// is, in how many places they differ, and the first of them with a few
/// bytes round it: for a whole file, or a whole body's mask, which
/// `assert_eq!` prints in full (issue 616).
#[track_caller]
pub fn assert_same_bytes(a: &[u8], b: &[u8], what: &str) {
    if a == b {
        return;
    }
    let differ = a.iter().zip(b).filter(|(a, b)| a != b).count() + a.len().abs_diff(b.len());
    let first = a.iter().zip(b).position(|(a, b)| a != b).unwrap_or(a.len().min(b.len()));
    let near = |bytes: &[u8]| {
        let from = first.saturating_sub(ROUND_IT).min(bytes.len());
        bytes[from..(first + ROUND_IT).min(bytes.len())].to_vec()
    };
    panic!(
        "{what}: {} bytes against {}, {differ} differ, the first at {first}: {:?} against {:?}",
        a.len(),
        b.len(),
        near(a),
        near(b)
    );
}

/// Assert the file at `path` holds `bytes` and no others, by
/// [`assert_same_bytes`].
#[track_caller]
pub fn assert_file_holds(path: &std::path::Path, bytes: &[u8], what: &str) {
    match std::fs::read(path) {
        Ok(found) => assert_same_bytes(&found, bytes, what),
        Err(why) => panic!("{what}: {} was not read: {why}", path.display()),
    }
}

/// A digest made eight bytes at a time. A byte at a time, as it was (FNV-1a),
/// it was most of what the application's dearest test took.
///
/// Each step can be undone, so two runs of words that differ in one word have
/// two digests. The shift brings the high bits down: a product only carries
/// upward, and without it the signs of two voxels, both turned, would cancel.
struct Digest(u64);

impl Digest {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn take(&mut self, word: u64) {
        let product = (self.0 ^ word).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = product ^ (product >> 32);
    }
}

/// The digest of `bytes`, and of how many there are.
pub fn digest_of(bytes: &[u8]) -> u64 {
    let mut hash = Digest::new();
    hash.take(bytes.len() as u64);
    let (words, rest) = bytes.as_chunks::<8>();
    words.iter().for_each(|word| hash.take(u64::from_le_bytes(*word)));
    let mut last = [0; 8];
    last[..rest.len()].copy_from_slice(rest);
    hash.take(u64::from_le_bytes(last));
    hash.0
}

/// Two voxels in the word a digest takes of them.
fn both_bits(first: f32, second: f32) -> u64 {
    u64::from(first.to_bits()) | u64::from(second.to_bits()) << 32
}

/// The bricks `volume` stores, in their order: by z, then y, then x.
fn in_order(volume: &Volume) -> Vec<BrickCoord> {
    let mut coords: Vec<BrickCoord> = volume.brick_coords().collect();
    coords.sort_unstable();
    coords
}

/// Every bit of `volume`'s field in one number: each brick it stores, in
/// order, by its place and then by each voxel of it, x fastest.
///
/// The place is taken in too, so a brick of [`OUTSIDE`] stored where
/// another volume stores none is another number, though it reads the same;
/// how a brick is kept, a tile or dense, is not. The numbers in tickets of
/// before 2026-12-30 are of another hash, and are not to be held to these.
pub fn field_digest(volume: &Volume) -> u64 {
    let mut hash = Digest::new();
    for coord in in_order(volume) {
        for part in coord.0.to_array() {
            hash.take(u64::from(part as u32));
        }
        match volume.brick(coord) {
            Some(Brick::Dense(values)) => {
                let (pairs, _) = values.as_chunks::<2>();
                pairs.iter().for_each(|&[a, b]| hash.take(both_bits(a, b)));
            }
            Some(Brick::Uniform(value)) => {
                (0..BRICK_VOXELS / 2).for_each(|_| hash.take(both_bits(*value, *value)));
            }
            None => unreachable!("a brick the volume stores"),
        }
    }
    hash.0
}

/// Whether two volumes store the same bricks and hold the same field in
/// them to the bit: whether [`field_digest`] is one number for both, asked
/// without making it, which is a comparison of memory in place of a hash.
pub fn same_bricks_and_field(a: &Volume, b: &Volume) -> bool {
    in_order(a) == in_order(b) && super::same_field(a, b)
}

/// Whether two bodies are the same in all three grids, to the bit and to the
/// brick: the field, the mask as it is stored and which way up, and the paint
/// of every layer. A brick dense in one and of one value in the other is a
/// difference, though every voxel of it reads the same: an edit that changes
/// nothing in a brick leaves it as it was. `Err` says which grid.
pub fn same_grids(a: &Volume, b: &Volume) -> Result<(), String> {
    if !same_bricks_and_field(a, b) {
        return Err("the field differs".into());
    }
    same_mask(a.mask(), b.mask())?;
    if !a.drift.same_as(&b.drift) {
        return Err("the drift of the paint differs".into());
    }
    let (one, other) = (a.layer_fields(), b.layer_fields());
    if one.len() != other.len() {
        return Err("one has more layers".into());
    }
    match one.iter().zip(&other).position(|(x, y)| x.bricks() != y.bricks()) {
        Some(layer) => Err(format!("the paint of layer {layer} differs")),
        None => Ok(()),
    }
}

/// The mask's part of [`same_grids`].
pub(crate) fn same_mask(one: &MaskField, other: &MaskField) -> Result<(), String> {
    if one.inverted() != other.inverted() {
        return Err("the mask is the other way up".into());
    }
    let only_in_other = other.brick_coords().filter(|&coord| one.brick(coord).is_none());
    for coord in one.brick_coords().chain(only_in_other) {
        let same = match (one.brick(coord), other.brick(coord)) {
            (Some(MaskBrick::Uniform(x)), Some(MaskBrick::Uniform(y))) => x == y,
            (Some(MaskBrick::Dense(x)), Some(MaskBrick::Dense(y))) => x == y,
            _ => false,
        };
        if !same {
            return Err(format!("the mask differs in {coord:?}"));
        }
    }
    Ok(())
}

/// How many voxels are inside `volume`: read below nought.
pub fn solid_voxels(volume: &Volume) -> usize {
    volume
        .brick_coords()
        .map(|coord| match volume.brick(coord) {
            Some(Brick::Dense(values)) => values.iter().filter(|value| **value < 0.0).count(),
            Some(Brick::Uniform(value)) if *value < 0.0 => BRICK_VOXELS,
            _ => 0,
        })
        .sum()
}

/// How many voxels do not read the same, to the bit, in `a` and in `b`, and
/// by how much the one furthest off is.
pub fn voxels_that_differ(a: &Volume, b: &Volume) -> (usize, f32) {
    let value = |brick: Option<&Brick>, index: usize| match brick {
        None => OUTSIDE,
        Some(Brick::Uniform(value)) => *value,
        Some(Brick::Dense(values)) => values[index],
    };
    let only_in_b = b.brick_coords().filter(|&coord| a.brick(coord).is_none());
    let (mut differ, mut most) = (0, 0.0_f32);
    for coord in a.brick_coords().chain(only_in_b) {
        let (x, y) = (a.brick(coord), b.brick(coord));
        if super::same_brick(x, y) {
            continue;
        }
        for index in 0..BRICK_VOXELS {
            let (x, y) = (value(x, index), value(y, index));
            if x.to_bits() != y.to_bits() {
                differ += 1;
                most = most.max((x - y).abs());
            }
        }
    }
    (differ, most)
}

/// The bytes of `mask` over the brick at `coord`, as a voxel read answers
/// them: the polarity resolved.
fn push_mask(mask: &MaskField, coord: BrickCoord, out: &mut Vec<u8>) {
    let slab = mask.slab(coord);
    match (slab.fill(), slab) {
        (None, MaskSlab::Dense(bytes)) => out.extend(bytes.iter().map(|byte| mask.resolve(*byte))),
        (fill, _) => {
            let byte = mask.resolve(fill.unwrap_or_default());
            out.resize(out.len() + BRICK_VOXELS, byte);
        }
    }
}

/// Every byte of `volume`'s mask over every brick its *field* stores, in
/// order, the polarity resolved: a mask turned over is other bytes.
pub fn mask_bytes(volume: &Volume) -> Bytes {
    let coords = in_order(volume);
    let mut bytes = Vec::with_capacity(coords.len() * BRICK_VOXELS);
    for coord in coords {
        push_mask(volume.mask(), coord, &mut bytes);
    }
    Bytes(bytes)
}

/// Every brick `volume`'s *mask* stores, in order, and the bytes in it, the
/// polarity resolved: [`mask_bytes`] asked of the map and not of the body,
/// so that a brick the mask keeps and need not is seen.
pub fn stored_mask(volume: &Volume) -> Vec<(BrickCoord, Bytes)> {
    let mut coords: Vec<BrickCoord> = volume.mask().brick_coords().collect();
    coords.sort_unstable();
    coords
        .into_iter()
        .map(|coord| {
            let mut bytes = Vec::with_capacity(BRICK_VOXELS);
            push_mask(volume.mask(), coord, &mut bytes);
            (coord, Bytes(bytes))
        })
        .collect()
}

/// Every voxel of `volume`'s bricks that `paint` is not [`BARE`] at, and
/// what is there, the bricks in order and x fastest within one. `paint` is
/// any of the body's fields: the active layer's, another layer's, or what
/// is seen.
pub fn painted_cells(volume: &Volume, paint: &PaintField) -> Vec<(IVec3, Rgba)> {
    let mut cells = Vec::new();
    for coord in in_order(volume) {
        let slab = paint.slab(coord);
        if matches!(slab, PaintSlab::Bare | PaintSlab::Uniform(BARE)) {
            continue;
        }
        let origin = coord.origin();
        let dim = BRICK_DIM as i32;
        let cells_in = (0..dim)
            .flat_map(|z| (0..dim).flat_map(move |y| (0..dim).map(move |x| IVec3::new(x, y, z))));
        for (index, local) in cells_in.enumerate() {
            let rgba = slab.rgba_at(index);
            if rgba != BARE {
                cells.push((origin + local, rgba));
            }
        }
    }
    cells
}

/// The two ways the side of `volume` that a brush of `radius` is on faces, set
/// down at `at`, of which a surface has to face one: what a stamp of paint
/// asks by (issue 648, `brush/facing.rs`).
pub fn side_under(volume: &Volume, at: Vec3, radius: f32) -> [Vec3; 2] {
    let stamp = Stamp::new(at, volume.gradient_world(at), BrushDirection::Add);
    crate::brush::facing::on_its_side(volume, &stamp, radius).surface.ways()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mask::UNMASKED;
    use crate::testing::Scratch;
    use crate::testing::tests::{Kept, kept, pair, volume};
    use proptest::prelude::*;

    /// [`field_digest`], a voxel at a time.
    fn digest_by_voxel(volume: &Volume) -> u64 {
        let mut coords: Vec<_> = volume.brick_coords().collect();
        coords.sort_by_key(|coord| (coord.0.z, coord.0.y, coord.0.x));
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        let mut take = |word: u64| {
            hash = (hash ^ word).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            hash ^= hash >> 32;
        };
        for coord in coords {
            for part in coord.0.to_array() {
                take(u64::from(part as u32));
            }
            let mut cells = cells_of(coord).map(|at| u64::from(volume.sample_voxel(at).to_bits()));
            while let (Some(first), Some(second)) = (cells.next(), cells.next()) {
                take(first | second << 32);
            }
        }
        hash
    }

    /// The voxels of a brick, x fastest.
    fn cells_of(coord: BrickCoord) -> impl Iterator<Item = IVec3> {
        let origin = coord.origin();
        (0..32).flat_map(move |z| {
            (0..32).flat_map(move |y| (0..32).map(move |x| origin + IVec3::new(x, y, z)))
        })
    }

    /// One edit of the mask: a box of the four bricks of [`volume`] and
    /// the byte it is set to; and one of the paint, likewise.
    fn boxes<T: std::fmt::Debug + Clone + 'static>(
        value: impl Strategy<Value = T> + 'static,
    ) -> impl Strategy<Value = Vec<(IVec3, IVec3, T)>> {
        // By brick faces and by voxels, so that whole bricks of one value
        // come up beside bricks with detail.
        let corner = prop_oneof![
            (0..2_i32, 0..2_i32).prop_map(|(x, y)| IVec3::new(x * 32, y * 32, 0)),
            (0..64_i32, 0..64_i32, 0..32_i32).prop_map(|(x, y, z)| IVec3::new(x, y, z)),
        ];
        let size = prop_oneof![Just(IVec3::splat(32)), Just(IVec3::new(5, 3, 40))];
        let edit = (corner, size, value)
            .prop_map(|(low, size, value)| (low, low + size - IVec3::ONE, value));
        proptest::collection::vec(edit, 0..3)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(48))]

        /// The digest is the number it was, a voxel at a time, whatever each
        /// brick is kept as.
        #[test]
        fn the_digest_is_the_one_made_voxel_by_voxel(
            bricks in proptest::collection::vec(kept(), 4),
        ) {
            let volume = volume(&bricks);
            prop_assert_eq!(field_digest(&volume), digest_by_voxel(&volume));
        }

        /// Two volumes are the same bricks and field where their digests
        /// are one, and the voxels that differ, and those inside, are
        /// those a voxel read counts.
        #[test]
        fn what_differs_is_what_differs_voxel_by_voxel((a, b) in pair()) {
            let (a, b) = (volume(&a), volume(&b));
            prop_assert_eq!(
                same_bricks_and_field(&a, &b),
                digest_by_voxel(&a) == digest_by_voxel(&b)
            );
            let every: Vec<IVec3> = volume_box().flat_map(cells_of).collect();
            let read = |volume: &Volume, at: &IVec3| volume.sample_voxel(*at);
            let differ =
                every.iter().filter(|at| read(&a, at).to_bits() != read(&b, at).to_bits());
            let off = every.iter().map(|at| (read(&a, at) - read(&b, at)).abs());
            prop_assert_eq!(
                voxels_that_differ(&a, &b),
                (differ.count(), off.fold(0.0, f32::max))
            );
            let solid = every.iter().filter(|at| read(&a, at) < 0.0).count();
            prop_assert_eq!(solid_voxels(&a), solid);
        }

        /// The mask's bytes are what a voxel read answers, over the bricks
        /// of the body and over the mask's own, with the mask one way up
        /// and the other.
        #[test]
        fn the_masks_bytes_are_those_read_voxel_by_voxel(
            bricks in proptest::collection::vec(kept(), 4),
            edits in boxes(prop_oneof![Just(UNMASKED), Just(255_u8), Just(100_u8)]),
            inverted in any::<bool>(),
        ) {
            let mut volume = volume(&bricks);
            for (low, high, byte) in edits {
                volume.edit_mask(low, high, |_, _, _| byte);
            }
            if inverted {
                volume.mask_mut_unrecorded().set_inverted(true);
            }
            let read = |coords: Vec<BrickCoord>| -> Vec<u8> {
                coords.into_iter().flat_map(cells_of).map(|at| volume.mask().at(at)).collect()
            };
            prop_assert_eq!(mask_bytes(&volume), Bytes(read(in_order(&volume))));
            let mut own: Vec<BrickCoord> = volume.mask().brick_coords().collect();
            own.sort();
            let stored = stored_mask(&volume);
            prop_assert_eq!(stored.iter().map(|(coord, _)| *coord).collect::<Vec<_>>(), own);
            for (coord, bytes) in stored {
                prop_assert_eq!(bytes, Bytes(read(vec![coord])));
            }
        }

        /// The painted cells are those a voxel read finds paint at, over the
        /// bricks of the body, and what it finds.
        #[test]
        fn the_painted_cells_are_those_read_voxel_by_voxel(
            bricks in proptest::collection::vec(kept(), 4),
            edits in boxes(prop_oneof![Just(BARE), Just([200, 10, 5, 255]), Just([9, 9, 9, 40])]),
        ) {
            let volume = volume(&bricks);
            let mut paint = PaintField::default();
            for (low, high, rgba) in edits {
                for z in low.z..=high.z {
                    for y in low.y..=high.y {
                        for x in low.x..=high.x {
                            paint.write(IVec3::new(x, y, z), rgba);
                        }
                    }
                }
            }
            paint.collapse();
            let read: Vec<(IVec3, Rgba)> = in_order(&volume)
                .into_iter()
                .flat_map(cells_of)
                .map(|at| (at, paint.at(at)))
                .filter(|(_, rgba)| *rgba != BARE)
                .collect();
            prop_assert!(painted_cells(&volume, &paint) == read);
        }
    }

    /// The four bricks [`volume`] may store.
    fn volume_box() -> impl Iterator<Item = BrickCoord> {
        (0..4).map(|at| BrickCoord::new(at % 2, at / 2, 0))
    }

    /// The digest of a small field, as a script apart from this code
    /// made it: a number written down is held to by its own value and not
    /// by the code beside it.
    #[test]
    fn a_digest_written_down_is_the_digest() {
        assert_eq!(field_digest(&volume(&[])), 0xcbf2_9ce4_8422_2325);
        let mixed = [Kept::Tile(-1.0), Kept::Absent, Kept::Dense(0.25, vec![(77, -0.5)])];
        assert_eq!(field_digest(&volume(&mixed)), 0xffeb_5180_6bd1_ea7a);
    }

    /// The edge cases of the digest by name: a stored brick of the
    /// background is not no brick, a brick in another place is not the
    /// same, a nought is not a minus nought, and a tile is the dense brick
    /// of its value.
    #[test]
    fn a_digest_tells_a_stored_brick_from_none() {
        let of = |bricks: &[Kept]| volume(bricks);
        let differ = |a: &[Kept], b: &[Kept]| {
            let (a, b) = (of(a), of(b));
            assert_ne!(field_digest(&a), field_digest(&b));
            assert!(!same_bricks_and_field(&a, &b) && !same_bricks_and_field(&b, &a));
        };
        differ(&[], &[Kept::Tile(OUTSIDE)]);
        differ(&[], &[Kept::Dense(OUTSIDE, Vec::new())]);
        differ(&[Kept::Tile(-1.0)], &[Kept::Absent, Kept::Tile(-1.0)]);
        differ(&[Kept::Tile(0.0)], &[Kept::Tile(-0.0)]);
        // Two signs turned, which a hash that only carries upward loses.
        let turned = Kept::Dense(0.0, vec![(1, -0.0), (77, -0.0)]);
        differ(&[Kept::Dense(0.0, Vec::new())], &[turned]);
        let (tile, dense) = (of(&[Kept::Tile(-1.0)]), of(&[Kept::Dense(-1.0, Vec::new())]));
        assert_eq!(field_digest(&tile), field_digest(&dense));
        assert!(same_bricks_and_field(&tile, &dense));
    }

    /// What a comparison that fails prints of two long strings is short,
    /// and names the first place they differ (issue 616).
    #[test]
    fn two_long_strings_that_differ_are_told_apart_in_a_line() {
        let long = vec![7_u8; 1 << 20];
        let mut other = long.clone();
        (other[70_000], other[90_000]) = (8, 9);
        assert_same_bytes(&long, &long.clone(), "the same");
        let said = |a: &[u8], b: &[u8]| {
            let (a, b) = (a.to_vec(), b.to_vec());
            let failed = std::panic::catch_unwind(move || assert_same_bytes(&a, &b, "a mask"));
            *failed.expect_err("two strings that differ passed").downcast::<String>().unwrap()
        };
        let one = said(&long, &other);
        assert!(one.starts_with("a mask: 1048576 bytes against 1048576, 2 differ"), "{one}");
        assert!(one.contains("the first at 70000:") && one.len() < 300, "{one}");
        // One the start of the other: the first difference is its end.
        let short = said(&long, &long[..5]);
        assert!(short.contains("against 5, 1048571 differ, the first at 5:"), "{short}");
        // And of a file, that is not what it should be or is not there.
        let folder = Scratch::new("bytes");
        let path = folder.join("held");
        std::fs::write(&path, &long).expect("a file");
        assert_file_holds(&path, &long, "the same");
        let of_file = || {
            let (path, other) = (path.clone(), other.clone());
            let failed =
                std::panic::catch_unwind(move || assert_file_holds(&path, &other, "a file"));
            *failed.expect_err("a file that differs passed").downcast::<String>().unwrap()
        };
        let there = of_file();
        std::fs::remove_file(&path).expect("the file");
        assert!(there.contains("the first at 70000:") && there.len() < 300, "{there}");
        assert!(of_file().contains("was not read"));
        let shown = format!("{:?}", Bytes(long));
        assert!(shown.starts_with("1048576 bytes of digest ") && shown.len() < 60, "{shown}");
    }
}
