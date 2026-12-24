// SPDX-License-Identifier: AGPL-3.0-only

//! A project written a piece at a time.
//!
//! [`super::write`] used to be one call that did not return until the whole
//! document was out, and the application called it from the thread that
//! draws: its own figure for an autosave of a large scan was 430 ms, which is
//! twenty six frames gone every two minutes. A document cannot be handed to
//! another thread to write while this one goes on changing it. A copy can
//! ([`Document::snapshot`]), and a save somebody asked for makes one; an
//! autosave nobody asked for does not stop the drawing even for that (whether
//! it should, now that a copy shares every brick, is issue 661).
//!
//! So the write is cut up. [`Pieces`] puts out the same bytes [`super::write`]
//! does, a few megabytes a call, into a buffer. The thread that draws makes a
//! piece between two frames and hands the buffer to a thread that writes, and
//! no frame waits for more than the copying of one piece.
//!
//! **The document must not change between the first piece and the last.**
//! Nothing here can check that: the caller abandons the write if it does.
//! [`super::write`] is this, run to its end in one call, so there is one
//! encoder and the two cannot come to disagree.
//!
//! A dense brick goes out as one copy of its bytes where the machine is
//! little endian, which is what the format is. It used to go out a value at a
//! time through a buffered writer whatever the machine.

use super::{
    BrickCoord, Document, MASK_FLAG_INVERTED, MaskBrick, ProjectState, Result, TAG_DENSE,
    TAG_MASK_DENSE, TAG_MASK_UNIFORM, TAG_UNIFORM, Volume,
};
use crate::brick::Brick;

/// About how many bytes [`super::write`] makes at a time.
pub(super) const WHOLE_PIECE: usize = 4 << 20;

/// Which of a body's two streams is going out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stream {
    Bricks,
    Mask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Head,
    /// A stream of the body at `Pieces::body`. `opened` once its count is
    /// out and its coordinates are sorted.
    Body {
        stream: Stream,
        opened: bool,
    },
    Tail,
    Done,
}

/// A write in progress.
#[derive(Debug)]
pub struct Pieces {
    stage: Stage,
    /// Which body, counted along [`Document::bodies`].
    body: usize,
    /// The coordinates of the stream going out, sorted, and how many of them
    /// are out.
    coords: Vec<BrickCoord>,
    at: usize,
}

impl Pieces {
    /// Begin a write of `doc`. Refuses, before a byte is made, a document the
    /// reader would refuse, with its memory held to `ceiling` bytes
    /// ([`super::MAX_DOCUMENT_BYTES`] outside a test; see
    /// [`super::write_under`]).
    pub fn begin(doc: &Document, ceiling: u64) -> Result<Pieces> {
        super::refuse_what_could_not_be_read_back(doc, ceiling)?;
        Ok(Pieces { stage: Stage::Head, body: 0, coords: Vec::new(), at: 0 })
    }

    /// Whether every byte has been made.
    pub fn done(&self) -> bool {
        self.stage == Stage::Done
    }

    /// Add the next piece to `out`: whole records until `out` holds at least
    /// `budget` bytes, or the end. Returns whether that was the end.
    ///
    /// `doc` and `state` must be the ones every earlier piece was made from,
    /// unchanged.
    pub fn next(
        &mut self,
        out: &mut Vec<u8>,
        doc: &Document,
        state: &ProjectState,
        budget: usize,
    ) -> Result<bool> {
        while out.len() < budget.max(1) {
            match self.stage {
                Stage::Head => {
                    super::write_head(out, doc, state)?;
                    self.stage = Stage::Body { stream: Stream::Bricks, opened: false };
                }
                Stage::Body { stream, opened } => {
                    let Some((_, volume)) = doc.bodies().nth(self.body) else {
                        self.stage = Stage::Tail;
                        continue;
                    };
                    if !opened {
                        self.open(out, volume, stream)?;
                        self.stage = Stage::Body { stream, opened: true };
                        continue;
                    }
                    let Some(coord) = self.coords.get(self.at).copied() else {
                        self.after(stream);
                        continue;
                    };
                    self.at += 1;
                    record(out, volume, stream, coord);
                }
                Stage::Tail => {
                    super::sections::write(out, doc, state)?;
                    self.stage = Stage::Done;
                }
                Stage::Done => break,
            }
        }
        Ok(self.done())
    }

    /// What follows a stream: the body's next, or the next body's first.
    fn after(&mut self, stream: Stream) {
        self.coords.clear();
        self.at = 0;
        let next = match stream {
            Stream::Bricks => Stream::Mask,
            Stream::Mask => {
                self.body += 1;
                Stream::Bricks
            }
        };
        self.stage = Stage::Body { stream: next, opened: false };
    }

    /// A stream's heading: its flags where it has any, and how many records
    /// follow. The records' coordinates are sorted here, because the order a
    /// hash map gives them in is not the same twice and the bytes have to be.
    fn open(&mut self, out: &mut Vec<u8>, volume: &Volume, stream: Stream) -> Result<()> {
        self.coords.clear();
        self.at = 0;
        match stream {
            Stream::Bricks => self.coords.extend(volume.brick_coords()),
            Stream::Mask => {
                let mask = volume.mask();
                out.push(if mask.inverted() { MASK_FLAG_INVERTED } else { 0 });
                self.coords.extend(mask.brick_coords());
            }
        }
        self.coords.sort_unstable();
        // The count is of the coordinates just taken, every one of which is a
        // key of the map it came from: a count that ran ahead of its records
        // would misparse the stream after this one.
        super::write_u64(out, self.coords.len() as u64)
    }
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
            // Counted and then gone: only a document changed under the write
            // can do it, which the caller has promised not to. What an
            // absent brick reads as, so that the count still holds.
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
    use super::super::{MaskField, read, sections, write, write_f32, write_head, write_u64};
    use super::*;
    use crate::brick::BRICK_DIM;
    use crate::brush::{MirrorAxis, Symmetry};
    use crate::combine::{BoolOp, BoolState};
    use crate::paint::layers::Blend;
    use crate::reference::{Reference, References};
    use glam::{IVec3, Vec3};
    use proptest::prelude::*;
    use std::io::Write;
    use std::sync::Arc;

    /// Two bodies, one of them masked in part, so that the file has more
    /// than one stream with records in it.
    fn document() -> Document {
        document_with(0).0
    }

    /// The same two bodies with each section of the file that `sections`
    /// asks for, a bit for each row of the table in its order: paint on the
    /// first body, a stack of layers on the second, a reference picture and
    /// the floor, a combining folder over the first, and the second's own
    /// symmetry.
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
    /// here as what the pieces are held to, since [`write`] is now made of
    /// them and comparing the two would compare a thing with itself.
    fn whole(doc: &Document, state: &ProjectState) -> Vec<u8> {
        let mut out = Vec::new();
        write_head(&mut out, doc, state).unwrap();
        for (_, volume) in doc.bodies() {
            bricks_by_value(&mut out, volume).unwrap();
            mask_whole(&mut out, volume.mask()).unwrap();
        }
        sections::write(&mut out, doc, state).unwrap();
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

    /// And [`write`] is those bytes too.
    #[test]
    fn the_whole_write_is_what_it_was() {
        let doc = document();
        let state = ProjectState::default();
        let mut bytes = Vec::new();
        write(&mut bytes, &doc, &state).expect("a document that can be written");
        assert!(bytes == whole(&doc, &state), "the write in one call changed its bytes");
    }

    fn in_pieces(doc: &Document, state: &ProjectState, budget: usize) -> (Vec<u8>, usize) {
        let mut pieces = Pieces::begin(doc, super::super::MAX_DOCUMENT_BYTES)
            .expect("a document that can be written");
        let mut bytes = Vec::new();
        let mut piece = Vec::new();
        let mut count = 0;
        loop {
            piece.clear();
            let done = pieces.next(&mut piece, doc, state, budget).expect("a piece");
            bytes.extend_from_slice(&piece);
            count += 1;
            if done {
                assert!(pieces.done());
                break;
            }
            assert!(piece.len() >= budget.max(1), "a piece short of its budget before the end");
        }
        (bytes, count)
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

    #[test]
    fn what_is_written_in_pieces_reads_back() {
        let doc = document();
        let state = ProjectState::default();
        let (bytes, count) = in_pieces(&doc, &state, 64 * 1024);
        assert!(count > 8, "a document of megabytes went out in {count} pieces");
        let (read, _) = super::super::read(&mut bytes.as_slice()).expect("it reads back");
        assert_eq!(read.node_count(), doc.node_count());
        for ((_, written), (_, back)) in doc.bodies().zip(read.bodies()) {
            crate::testing::assert_same_field(written, back, "a body written in pieces");
            assert_eq!(written.mask().brick_coords().count(), back.mask().brick_coords().count());
        }
        let masked = read.bodies().nth(1).expect("the second body").1.mask();
        assert_eq!(masked.brick_coords().count(), 2, "the mask's two bricks came back");
    }

    /// A write in pieces of each of `budgets` bytes is the bytes of the
    /// write in one go, and those bytes read back to the bit: what is read
    /// is written again as the same file.
    fn pieces_are_the_whole_and_read_back_to_the_bit(sections: u8, budgets: &[usize]) {
        let (doc, state) = document_with(sections);
        let bytes = whole(&doc, &state);
        for &budget in budgets {
            let (pieces, _) = in_pieces(&doc, &state, budget);
            assert!(
                pieces == bytes,
                "sections {sections:#07b}: pieces of {budget} are not the whole"
            );
        }

        let (back, back_state) = read(&mut bytes.as_slice()).expect("a file just written");
        assert_eq!(back_state, state, "sections {sections:#07b}: the state read back differs");
        for ((_, written), (_, read)) in doc.bodies().zip(back.bodies()) {
            crate::testing::assert_same_bits(written, read, "a body read back");
        }
        let mut again = Vec::new();
        write(&mut again, &back, &back_state).expect("a document just read");
        assert!(again == bytes, "sections {sections:#07b} did not read back to the bit");
    }

    /// Every set of the sections, each one every run: thirty-two of them,
    /// where a draw of 24 missed about half (arithmetic: each set is missed
    /// with chance (31/32)^24, about 0.47). Each in pieces of nothing and in
    /// pieces of a size of its own, from 7 bytes to 567,648.
    #[test]
    fn every_set_of_sections_is_the_whole_and_reads_back_to_the_bit() {
        for sections in 0u8..32 {
            let budgets = [0, 7 + usize::from(sections) * 18_311];
            pieces_are_the_whole_and_read_back_to_the_bit(sections, &budgets);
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

            assert!(
                whole(&snapshot, &state) == bytes,
                "sections {sections:#07b}: the snapshot is not the document it was taken of"
            );
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]

        /// However it is cut, a write in pieces with every section is the
        /// bytes of the write in one go, and reads back to the bit.
        #[test]
        fn pieces_of_any_size_are_the_whole_and_read_back_to_the_bit(budget in 0usize..600_000) {
            pieces_are_the_whole_and_read_back_to_the_bit(31, &[budget]);
        }
    }
}
