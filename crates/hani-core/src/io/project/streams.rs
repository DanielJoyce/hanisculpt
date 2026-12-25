// SPDX-License-Identifier: AGPL-3.0-only

//! The bodies' streams on their way out: each body's bricks and then its
//! mask, in the order of the node table.
//!
//! A dense brick goes out as one copy of its bytes where the machine is
//! little endian, which is what the format is.
//!
//! What is written goes out in chunks of about [`CHUNK`], and before each
//! one the writer asks whether the file is still wanted ([`Wanted`]): the
//! application's autosave is written from a snapshot on a thread of its own,
//! and is given up when a save is asked for, which must not wait for it.

use std::io::Write;

use super::{
    BrickCoord, Document, MASK_FLAG_INVERTED, MaskBrick, ProjectError, Result, TAG_DENSE,
    TAG_MASK_DENSE, TAG_MASK_UNIFORM, TAG_UNIFORM, Volume,
};
use crate::brick::Brick;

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

/// One record: where the brick is, what kind it is, and its values.
fn record(out: &mut Vec<u8>, volume: &Volume, stream: Stream, coord: BrickCoord) {
    for component in coord.0.to_array() {
        out.extend_from_slice(&component.to_le_bytes());
    }
    match stream {
        Stream::Bricks => match volume.brick(coord) {
            Some(Brick::Dense(values)) => {
                out.push(TAG_DENSE);
                distances(out, values.as_slice());
            }
            Some(Brick::Uniform(value)) => {
                out.push(TAG_UNIFORM);
                out.extend_from_slice(&value.to_le_bytes());
            }
            // The coordinates are the map's own keys, so none is absent. What
            // an absent brick reads as, so that the count would still hold.
            None => {
                out.push(TAG_UNIFORM);
                out.extend_from_slice(&crate::brick::OUTSIDE.to_le_bytes());
            }
        },
        Stream::Mask => match volume.mask().brick(coord) {
            // One byte a voxel, so there is no byte order to be careful of.
            Some(MaskBrick::Dense(values)) => {
                out.push(TAG_MASK_DENSE);
                out.extend_from_slice(values.as_slice());
            }
            Some(MaskBrick::Uniform(value)) => out.extend_from_slice(&[TAG_MASK_UNIFORM, *value]),
            None => out.extend_from_slice(&[TAG_MASK_UNIFORM, 0]),
        },
    }
}

/// A dense brick's values, little endian: the file's order whatever the
/// machine's.
fn distances(out: &mut Vec<u8>, values: &[f32]) {
    if cfg!(target_endian = "little") {
        out.extend_from_slice(bytemuck::cast_slice(values));
    } else {
        out.reserve(values.len() * 4);
        for value in values {
            out.extend_from_slice(&value.to_le_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        MAX_DOCUMENT_BYTES, MaskField, ProjectState, read, sections, write, write_f32, write_head,
        write_u64, write_while,
    };
    use super::*;
    use crate::brick::BRICK_DIM;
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

    /// The whole file by the encoder there was before this one: a body's
    /// streams one after another, and a dense brick a value at a time. Kept
    /// here as what [`write`] is held to.
    fn whole(doc: &Document, state: &ProjectState) -> Vec<u8> {
        let mut out = Vec::new();
        write_head(&mut out, doc, state).unwrap();
        for (_, volume) in doc.bodies() {
            bricks_by_value(&mut out, volume).unwrap();
            mask_whole(&mut out, volume.mask()).unwrap();
        }
        sections::write(&mut out, doc, state, Wanted::ALWAYS).unwrap();
        out
    }

    fn bricks_by_value(out: &mut impl Write, volume: &Volume) -> Result<()> {
        let mut coords: Vec<BrickCoord> = volume.brick_coords().collect();
        coords.sort_unstable();
        let pairs: Vec<(BrickCoord, &Brick)> = coords
            .into_iter()
            .filter_map(|coord| volume.brick(coord).map(|brick| (coord, brick)))
            .collect();

        write_u64(out, pairs.len() as u64)?;
        for (coord, brick) in pairs {
            for component in coord.0.to_array() {
                out.write_all(&component.to_le_bytes())?;
            }
            match brick {
                Brick::Uniform(value) => {
                    out.write_all(&[TAG_UNIFORM])?;
                    write_f32(out, *value)?;
                }
                Brick::Dense(values) => {
                    out.write_all(&[TAG_DENSE])?;
                    // One value at a time rather than a cast of the whole array:
                    // little endian has to be explicit, or a file written on one
                    // architecture is silently wrong on another.
                    for value in values.iter() {
                        write_f32(out, *value)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn mask_whole(out: &mut impl Write, mask: &MaskField) -> Result<()> {
        let mut flags = 0u8;
        if mask.inverted() {
            flags |= MASK_FLAG_INVERTED;
        }
        out.write_all(&[flags])?;

        let mut coords: Vec<BrickCoord> = mask.brick_coords().collect();
        coords.sort_unstable();
        let pairs: Vec<(BrickCoord, &MaskBrick)> = coords
            .into_iter()
            .filter_map(|coord| mask.brick(coord).map(|brick| (coord, brick)))
            .collect();

        write_u64(out, pairs.len() as u64)?;
        for (coord, brick) in pairs {
            for component in coord.0.to_array() {
                out.write_all(&component.to_le_bytes())?;
            }
            match brick {
                MaskBrick::Uniform(value) => out.write_all(&[TAG_MASK_UNIFORM, *value])?,
                MaskBrick::Dense(values) => {
                    // One byte per voxel, so unlike the field there is no
                    // endianness to be explicit about and the array goes out whole.
                    out.write_all(&[TAG_MASK_DENSE])?;
                    out.write_all(values.as_slice())?;
                }
            }
        }
        Ok(())
    }

    /// A dense brick's values are in the file little endian, value by value,
    /// which is what the reader takes them as.
    #[test]
    fn a_dense_brick_goes_out_value_by_value_little_endian() {
        let values = [1.5f32, -3.0, 0.25, f32::MIN_POSITIVE];
        let mut out = Vec::new();
        distances(&mut out, &values);
        let by_value: Vec<u8> = values.iter().flat_map(|value| value.to_le_bytes()).collect();
        assert_eq!(out, by_value);
    }

    /// Every set of the sections: what is written is the bytes the old
    /// encoder wrote, and those read back to the bit: what is read is written
    /// again as the same file.
    #[test]
    fn every_set_of_sections_is_the_whole_and_reads_back_to_the_bit() {
        for sections in 0u8..32 {
            let (doc, state) = document_with(sections);
            let bytes = whole(&doc, &state);
            let mut written = Vec::new();
            write(&mut written, &doc, &state).expect("a document that can be written");
            assert!(written == bytes, "sections {sections:#07b}: not the bytes it was");

            let (back, back_state) = read(&mut bytes.as_slice()).expect("a file just written");
            assert_eq!(back_state, state, "sections {sections:#07b}: the state read back differs");
            for ((_, written), (_, read)) in doc.bodies().zip(back.bodies()) {
                crate::testing::assert_same_bits(written, read, "a body read back");
            }
            let masked = back.bodies().nth(1).expect("the second body").1.mask();
            assert_eq!(masked.brick_coords().count(), 2, "the mask's two bricks came back");
            let mut again = Vec::new();
            write(&mut again, &back, &back_state).expect("a document just read");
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
        // before all of either would be a look a chunk.
        let mut larger = Volume::new(0.5);
        larger.seed_sphere(Vec3::splat(8.0), 14.0);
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
        let record = 13 + 4 * crate::brick::BRICK_VOXELS;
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

            let mut written = Vec::new();
            write(&mut written, &snapshot, &state).expect("a snapshot that can be written");
            assert!(
                written == bytes,
                "sections {sections:#07b}: the snapshot is not the document it was taken of"
            );
        }
    }
}
