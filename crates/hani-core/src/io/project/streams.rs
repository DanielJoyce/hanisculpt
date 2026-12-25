// SPDX-License-Identifier: AGPL-3.0-only

//! The bodies' streams on their way out: each body's bricks and then its
//! mask, in the order of the node table.
//!
//! A brick goes out in the smallest of the forms it can be kept in
//! ([`Stored`]), which is how undo history holds it too.
//!
//! What is written goes out in chunks of about [`CHUNK`], and before each
//! one the writer asks whether the file is still wanted ([`Wanted`]): the
//! application's autosave is written from a snapshot on a thread of its own,
//! and is given up when a save is asked for, which must not wait for it.

use std::io::Write;

use super::{BrickCoord, Document, MASK_FLAG_INVERTED, ProjectError, Result, Volume};
use crate::brick::{OUTSIDE, Stored};
use crate::mask::UNMASKED;

/// About how many bytes go out between two looks at whether they are still
/// wanted. A disk of 100 MB a second takes 10 ms for as much (arithmetic).
pub(super) const CHUNK: usize = 1 << 20;

/// Whether the file being written is still wanted. Once it is not, it stays
/// not wanted.
#[derive(Clone, Copy)]
pub(crate) struct Wanted<'a>(pub(crate) &'a dyn Fn() -> bool);

impl Wanted<'_> {
    /// A file nobody can give up.
    #[cfg(test)]
    pub(crate) const ALWAYS: Wanted<'static> = Wanted(&|| true);

    /// [`ProjectError::GivenUp`] once the file is not wanted any more.
    pub(crate) fn still(self) -> Result<()> {
        if (self.0)() { Ok(()) } else { Err(ProjectError::GivenUp) }
    }
}

/// Which of a body's two streams is going out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stream {
    Bricks,
    Mask,
}

/// Every body's two streams.
pub(super) fn write(out: &mut impl Write, doc: &Document, wanted: Wanted) -> Result<()> {
    let mut chunk = Vec::new();
    for (_, volume) in doc.bodies() {
        for stream in [Stream::Bricks, Stream::Mask] {
            for coord in open(&mut chunk, volume, stream)? {
                record(&mut chunk, volume, stream, coord);
                if chunk.len() >= CHUNK {
                    wanted.still()?;
                    out.write_all(&chunk)?;
                    chunk.clear();
                }
            }
        }
    }
    wanted.still()?;
    out.write_all(&chunk)?;
    Ok(())
}

/// Bytes made already, a [`CHUNK`] at a time.
pub(super) fn write_made(out: &mut impl Write, bytes: &[u8], wanted: Wanted) -> Result<()> {
    for chunk in bytes.chunks(CHUNK) {
        wanted.still()?;
        out.write_all(chunk)?;
    }
    Ok(())
}

/// A stream's heading: its flags where it has any, and how many records
/// follow. The records' coordinates come back sorted, because the order a
/// hash map gives them in is not the same twice and the bytes have to be.
fn open(out: &mut Vec<u8>, volume: &Volume, stream: Stream) -> Result<Vec<BrickCoord>> {
    let mut coords: Vec<BrickCoord> = match stream {
        Stream::Bricks => volume.brick_coords().collect(),
        Stream::Mask => {
            let mask = volume.mask();
            out.push(if mask.inverted() { MASK_FLAG_INVERTED } else { 0 });
            mask.brick_coords().collect()
        }
    };
    coords.sort_unstable();
    super::write_u64(out, coords.len() as u64)?;
    Ok(coords)
}

/// One record: where the brick is, which form it is in, and its values.
fn record(out: &mut Vec<u8>, volume: &Volume, stream: Stream, coord: BrickCoord) {
    out.extend_from_slice(bytemuck::bytes_of(&coord.0.to_array()));
    // The coordinates are the map's own keys, so none is absent. What an
    // absent brick reads as, so that the count would still hold.
    match stream {
        Stream::Bricks => {
            volume.brick(coord).map_or(Stored::Uniform(OUTSIDE), Stored::of).write(out);
        }
        Stream::Mask => {
            volume.mask().brick(coord).map_or(Stored::Uniform(UNMASKED), Stored::of).write(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{MAX_DOCUMENT_BYTES, ProjectState, read, write, write_while};
    use super::*;
    use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick};
    use crate::brush::{MirrorAxis, Symmetry};
    use crate::combine::{BoolOp, BoolState};
    use crate::paint::layers::Blend;
    use crate::reference::{Reference, References};
    use glam::{IVec3, Vec3};
    use std::cell::RefCell;
    use std::sync::Arc;

    /// Two bodies, one of them masked in part, so that the file has more than
    /// one stream with records in it, with each section of the file that
    /// `sections` asks for, a bit for each row of the table in its order:
    /// paint on the first body, a stack of layers on the second, a reference
    /// picture and the floor, a combining folder over the first, and the
    /// second's own symmetry.
    fn document_with(sections: u8) -> (Document, ProjectState) {
        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::ZERO, 14.0);
        if sections & 1 != 0 {
            volume.edit_paint(IVec3::splat(-40), IVec3::new(0, 40, 40), |_, _, _, _| {
                [200, 40, 10, 255]
            });
        }
        let mut doc = Document::from_volume(volume);
        let first = doc.active();
        let mut other = Volume::new(0.5);
        other.seed_sphere(Vec3::new(30.0, 4.0, -3.0), 9.0);
        let mask = other.mask_mut_unrecorded();
        // A brick masked whole, which is kept as one value, and half of the
        // next, which is not.
        let origin = BrickCoord::new(1, 0, 0).origin();
        let side = BRICK_DIM as i32;
        for index in 0..side * side * side {
            let cell = IVec3::new(index % side, index / side % side, index / (side * side));
            mask.write(origin + cell, 160);
            if cell.x < side / 2 {
                mask.write(origin + IVec3::new(side, 0, 0) + cell, 90);
            }
        }
        mask.collapse();
        if sections & 2 != 0 {
            other.add_layer("Wash", Blend::Wash).expect("room for a layer");
            other.edit_paint(IVec3::new(40, -40, -40), IVec3::splat(80), |_, _, _, _| {
                [20, 40, 210, 128]
            });
        }
        let second = doc.add_body("another", other);
        let mut state = ProjectState::default();
        if sections & 4 != 0 {
            let picture = Reference {
                name: "front.png".to_string(),
                picture: Arc::from(vec![7u8; 53]),
                centre: [1.5, -2.25],
                depth: -40.0,
                width: 120.0,
                opacity: 0.35,
                shown: true,
                flipped: false,
            };
            state.references = References { planes: [None, Some(picture), None], floor: true };
        }
        if sections & 8 != 0 {
            let (folder, _) = doc.group(first, "Group").expect("room for a folder");
            doc.set_bool_state(folder, BoolState { combines: true, op: BoolOp::Add, blend: 2 });
        }
        if sections & 16 != 0 {
            doc.put_symmetry(second, Symmetry::X.with_radial(4, MirrorAxis::Y));
        }
        (doc, state)
    }

    /// The whole file.
    fn whole(doc: &Document, state: &ProjectState) -> Vec<u8> {
        let mut out = Vec::new();
        write(&mut out, doc, state).expect("a document that can be written");
        out
    }

    /// A record of each form, by hand: where the brick is, its tag, and one
    /// value, the block packed or every value, all little endian; and a
    /// stream's heading before them.
    #[test]
    fn a_record_is_where_the_brick_is_its_tag_and_its_values() {
        let mut volume = Volume::new(0.5);
        let values = |of: fn(usize) -> f32| {
            let mut brick = Brick::dense_filled(0.0);
            for (at, value) in brick.make_dense().iter_mut().enumerate() {
                *value = of(at);
            }
            brick
        };
        volume.insert_brick(BrickCoord::new(2, 0, -1), Brick::Uniform(-3.0));
        // Outside but for one voxel of the first line.
        volume.insert_brick(BrickCoord::new(0, 0, 0), values(|at| if at == 4 { 1.5 } else { 3.0 }));
        volume.insert_brick(BrickCoord::new(0, 1, 0), values(|at| at as f32 / 65536.0));
        let mut wanted = Vec::new();
        for (coord, tag) in [([2i32, 0, -1], 0u8), ([0, 0, 0], 1), ([0, 1, 0], 2)] {
            coord.iter().for_each(|at| wanted.extend(at.to_le_bytes()));
            wanted.push(tag);
            match tag {
                0 => wanted.extend((-3.0f32).to_le_bytes()),
                1 => {
                    // Two lines with heads of their own, then 1,022 again of
                    // the second, 15 groups of 64 and 62: 21 bytes of heads, one
                    // distance.
                    wanted.extend([21, 0, 1, 0]);
                    let head = |start: u16, length: u16| start | length << 6 | 3 << 12;
                    wanted.push(2 << 6 | 1);
                    wanted.extend(head(4, 1).to_le_bytes());
                    wanted.extend((32u16 | 1 << 12).to_le_bytes());
                    wanted.extend([63; 15]);
                    wanted.push(61);
                    wanted.extend(1.5f32.to_le_bytes());
                }
                _ => (0..BRICK_VOXELS as u32)
                    .for_each(|at| wanted.extend((at as f32 / 65536.0).to_le_bytes())),
            }
        }
        let mut out = Vec::new();
        let coords = open(&mut out, &volume, Stream::Bricks).expect("writing to memory");
        assert_eq!(out, 3u64.to_le_bytes(), "a count of the records");
        out.clear();
        coords.into_iter().for_each(|coord| record(&mut out, &volume, Stream::Bricks, coord));
        assert_eq!(out.len(), wanted.len());
        let apart = out.iter().zip(&wanted).position(|(is, was)| is != was);
        assert_eq!(apart, None, "the first byte that is not as worked out by hand");
    }

    /// Every set of the sections reads back to the bit, and what is read is
    /// written again as the same file.
    #[test]
    fn every_set_of_sections_reads_back_to_the_bit() {
        for sections in 0u8..32 {
            let (doc, state) = document_with(sections);
            let bytes = whole(&doc, &state);
            let (back, back_state) = read(&mut bytes.as_slice()).expect("a file just written");
            assert_eq!(back_state, state, "sections {sections:#07b}: the state read back differs");
            for ((_, written), (_, read)) in doc.bodies().zip(back.bodies()) {
                crate::testing::assert_same_bits(written, read, "a body read back");
            }
            let masked = back.bodies().nth(1).expect("the second body").1.mask();
            assert_eq!(masked.brick_coords().count(), 2, "the mask's two bricks came back");
            let again = whole(&back, &back_state);
            assert!(again == bytes, "sections {sections:#07b} did not read back to the bit");
        }
    }

    /// Given up at any look, a write ends there, with no byte after the look
    /// and with the reason. There is a look at least every chunk, within a
    /// record, of what goes out, and one for each painted brick while a
    /// section is made, when nothing goes out.
    #[test]
    fn a_write_given_up_ends_at_the_next_look() {
        let (mut doc, mut state) = document_with(31);
        // A body and a picture of more than two chunks each, or one look
        // before all of either would be a look a chunk. The body is of
        // bricks that do not pack: every value is near and its own.
        let mut larger = Volume::new(0.5);
        for index in 0..20 {
            let mut brick = Brick::dense_filled(0.0);
            for (at, value) in brick.make_dense().iter_mut().enumerate() {
                *value = at as f32 / 65536.0;
            }
            assert_eq!(Stored::of(&brick).heap_bytes(), 4 * BRICK_VOXELS, "it packs");
            larger.insert_brick(BrickCoord::new(index, 0, 0), brick);
        }
        doc.add_body("a larger one", larger);
        let picture = vec![7u8; 5 * CHUNK / 2];
        state.references.planes[0] =
            Some(Reference::new("large.png".to_string(), picture.into(), 0.0, 1.0));
        // How many bytes were out at each look, given up at look `last`.
        let looks = |last: usize| {
            let out = RefCell::new(Vec::new());
            let looks = RefCell::new(Vec::new());
            let ended = write_while(&mut Shared(&out), &doc, &state, MAX_DOCUMENT_BYTES, &|| {
                looks.borrow_mut().push(out.borrow().len());
                looks.borrow().len() < last
            });
            let written = out.borrow().len();
            (ended, looks.into_inner(), written)
        };
        let (ended, all, written) = looks(usize::MAX);
        ended.expect("nobody gave it up");
        let record = 13 + 4 * BRICK_VOXELS;
        // From nothing written, or what goes out before the first look of all
        // would not be counted.
        let outs = [&[0], &all[..], &[written]].concat();
        for pair in outs.windows(2) {
            let unseen = pair[1] - pair[0];
            assert!(unseen <= CHUNK + record, "{unseen} bytes went out with no look");
        }
        // The first look of each of the two painted sections follows bytes;
        // the rest find as many out as the look before.
        let painted: usize = doc.bodies().map(|(_, volume)| volume.stats().paint_bricks).sum();
        let waiting = 2 + all.windows(2).filter(|pair| pair[0] == pair[1]).count();
        assert!(painted > 2 && waiting >= painted, "{waiting} looks, {painted} painted bricks");

        for last in 1..=all.len() {
            let (ended, seen, written) = looks(last);
            assert!(matches!(ended, Err(ProjectError::GivenUp)), "look {last}: {ended:?}");
            assert_eq!(seen, all[..last], "it went on past look {last}");
            assert_eq!(written, all[last - 1], "look {last}: bytes went out after it");
        }
    }

    /// Bytes a look can count while they are being written.
    struct Shared<'a>(&'a RefCell<Vec<u8>>);

    impl Write for Shared<'_> {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.borrow_mut().write(bytes)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// A snapshot's file is the document's own, with none of the sections and
    /// with each of them, an inverted mask among it, and stays so when the
    /// document it was taken of is changed.
    #[test]
    fn a_snapshot_is_written_as_the_document_was_when_it_was_taken() {
        for sections in [0u8, 1, 2, 4, 8, 16, 31] {
            let (mut doc, state) = document_with(sections);
            doc.active_volume_mut().mask_mut_unrecorded().set_inverted(true);
            let bytes = whole(&doc, &state);

            let snapshot = doc.snapshot();
            doc.active_volume_mut().seed_sphere(Vec3::ZERO, 3.0);
            doc.add_body("a later one", Volume::new(0.5));
            assert!(whole(&doc, &state) != bytes, "the change is in the document's file");

            let written = whole(&snapshot, &state);
            assert!(
                written == bytes,
                "sections {sections:#07b}: the snapshot is not the document it was taken of"
            );
        }
    }
}
