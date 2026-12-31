// SPDX-License-Identifier: AGPL-3.0-only

//! The sections after the last body's streams: one table, read by one loop
//! and written by one loop.
//!
//! Each row of [`TABLE`] is one section: what it is ([`Section`]), the eight
//! bytes that mark it, what bounds its length, and how it is encoded and
//! decoded. On disk a section is its tag, a `u64` LE length, then that many
//! bytes. A new section is a new row, and nothing else here changes.
//!
//! **The order is fixed, and it is the table's.** The writer goes down the
//! table; the reader refuses a section that comes before one it has already
//! read ([`ProjectError::SectionOutOfOrder`]) and one that comes twice
//! ([`ProjectError::SectionTwice`]).
//!
//! **Every section may be absent, and none must be there.** Each holds
//! something a document starts without (paint, layers, pictures, boolean
//! groups, symmetry), and a section that is absent means exactly that
//! nothing. So a document that has none of it is written with none of it,
//! and the table has no column that says a row is required: it would say no
//! in every row.
//!
//! **Nothing here is skipped.** A tag that is no row of the table is refused
//! with the tag named ([`ProjectError::UnknownSection`]), a length past its
//! row's bound ([`Most`]) is refused before a byte of it is read, a section
//! the file does not hold to its length is [`ProjectError::Truncated`], and
//! one whose bytes do not decode is [`ProjectError::UnreadableSection`]. The
//! same bounds hold on the way out, so this build never writes a section its
//! reader refuses.
//!
//! **What a section expands to is charged before it is made** (issue 529).
//! The bodies' running total goes on through every decoder, which charges a
//! brick of paint, and what a stack is put together into, at what it takes
//! in memory and not what it took on disk: one past the document's ceiling
//! is [`ProjectError::TooMuchData`], at the section's name. The writer
//! charges the same at the same rates, in [`super::refuse_bytes`]. A section
//! is decoded as it is read ([`Piece`]), so that its bytes are not held beside
//! what they expand to.

use std::io::{Read, Write};

use super::charge::{Charge, Refused};
use super::piece::Piece;
use super::streams::Wanted;
use super::{Charged, ProjectError, ProjectState, Result, Source, read_u64, write_u64};
use crate::body::{Document, Node, NodeId};

/// Which section a row of the table is.
///
/// Its order is the table's, and so the file's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    /// Each body's paint, for the bodies whose one layer was never changed.
    /// See `paint/file.rs`.
    Paint,
    /// Each body's stack of layers, for the other bodies. See `paint/layer_file.rs`.
    Layers,
    /// The reference pictures and the floor. See `reference.rs`.
    References,
    /// Which folders combine and how each row joins. See `combine.rs`.
    Combine,
    /// Each body's symmetry. See `brush/symmetry_frames.rs`.
    Symmetry,
}

impl Section {
    /// The eight bytes that mark the section in a file.
    pub fn tag(self) -> [u8; 8] {
        row(self).tag
    }

    /// The most bytes the section may hold whatever the ceiling is, where
    /// it has such a bound.
    #[cfg(test)]
    pub(super) fn cap(self) -> Option<u64> {
        match row(self).most {
            Most::Bytes(cap) => Some(cap),
            Most::WhatIsLeft => None,
        }
    }
}

/// What bounds the length a section claims, before a byte of it is read.
#[derive(Debug, Clone, Copy)]
enum Most {
    /// So many bytes: the section holds in memory what its bytes hold.
    Bytes(u64),
    /// What the document's memory ceiling has left: the section is bricks,
    /// each no longer in the file than it is charged once read
    /// ([`Charge::could_hold_a_section`]). A number here would be a second
    /// ceiling, which one set higher in Preferences would not move (issue
    /// 666). On the way out the bricks have been charged already, so there
    /// is nothing left to ask.
    WhatIsLeft,
}

/// One row of the table.
struct Row {
    section: Section,
    tag: [u8; 8],
    most: Most,
    /// The section, as bytes. One that can be long in the making (the paint,
    /// the layers) looks at whether it is still wanted as it goes.
    encode: fn(&Document, &ProjectState, Wanted) -> Encoded,
    /// The section's bytes into the document and the state, what they hold
    /// in memory charged to the document's total as they are read (the paint
    /// and the layers; the rest hold what their bytes hold, under their cap).
    decode: fn(&mut Piece<'_>, &mut Document, &mut ProjectState, &mut Charge) -> Decoded,
}

/// A section's bytes, or `None` where the document has nothing for it.
type Encoded = Result<Option<Vec<u8>>>;

/// What a row's decoder made of its bytes.
type Decoded = std::result::Result<(), Refused>;

/// A decoder's `true` or `false` as what a row returns.
fn readable(read: bool) -> Decoded {
    if read { Ok(()) } else { Err(Refused::Unreadable) }
}

/// Every section, in the order of the file.
const TABLE: [Row; 5] = [
    Row {
        section: Section::Paint,
        tag: *b"HANIPAIN",
        most: Most::WhatIsLeft,
        encode: encode_paint,
        decode: decode_paint,
    },
    Row {
        section: Section::Layers,
        tag: *b"HANILAYR",
        most: Most::WhatIsLeft,
        encode: encode_layers,
        decode: decode_layers,
    },
    Row {
        section: Section::References,
        tag: *b"HANIREFS",
        most: Most::Bytes(crate::reference::MOST_SECTION_BYTES),
        encode: |_, state, _| Ok(state.references.encode()),
        decode: decode_references,
    },
    Row {
        section: Section::Combine,
        tag: *b"HANIBOOL",
        most: Most::Bytes(crate::combine::MOST_SECTION_BYTES),
        encode: |doc, _, _| Ok(crate::combine::encode(doc)),
        decode: decode_combine,
    },
    Row {
        section: Section::Symmetry,
        tag: *b"HANISYMM",
        most: Most::Bytes(crate::symmetry_frames::MOST_SECTION_BYTES),
        encode: |doc, _, _| Ok(crate::symmetry_frames::encode(doc)),
        decode: decode_symmetry,
    },
];

/// Every section, in the table's order.
#[cfg(test)]
pub(super) fn every() -> impl Iterator<Item = Section> {
    TABLE.iter().map(|row| row.section)
}

fn row(section: Section) -> &'static Row {
    TABLE.iter().find(|row| row.section == section).expect("every section is a row of the table")
}

/// Every section the document has something for, down the table.
pub(super) fn write(
    out: &mut impl Write,
    doc: &Document,
    state: &ProjectState,
    wanted: Wanted,
) -> Result<()> {
    for row in &TABLE {
        let Some(bytes) = (row.encode)(doc, state, wanted)? else {
            continue;
        };
        let length = bytes.len() as u64;
        if let Most::Bytes(cap) = row.most
            && length > cap
        {
            return Err(ProjectError::SectionTooLong { section: row.section, length, cap });
        }
        out.write_all(&row.tag)?;
        write_u64(out, length)?;
        super::streams::write_made(out, &bytes, wanted)?;
    }
    Ok(())
}

/// Every section to the end of the file, into the document just read and
/// its state.
pub(super) fn read(
    input: &mut Source<'_, impl Read>,
    doc: &mut Document,
    state: &mut ProjectState,
    charge: &mut Charge,
) -> Result<()> {
    // Where in the table the next section may be: past the last one read.
    let mut next = 0;
    while let Some(tag) = read_tag(input)? {
        let Some(at) = TABLE.iter().position(|row| row.tag == tag) else {
            return Err(ProjectError::UnknownSection { tag });
        };
        let row = &TABLE[at];
        if at + 1 == next {
            return Err(ProjectError::SectionTwice(row.section));
        }
        if at < next {
            return Err(ProjectError::SectionOutOfOrder(row.section));
        }
        next = at + 1;
        let length = read_u64(input)?;
        // Past the end of the file is damage, whatever the length would come
        // to under the ceiling.
        input.could_hold(length, 1)?;
        match row.most {
            Most::Bytes(cap) if length > cap => {
                return Err(ProjectError::SectionTooLong { section: row.section, length, cap });
            }
            Most::Bytes(_) => {}
            Most::WhatIsLeft => charge
                .could_hold_a_section(length)
                .map_err(|over| over.at(Charged::Section(row.section)))?,
        }
        let whole = input.left.is_some();
        let mut piece = Piece::new(input, length, whole);
        match (row.decode)(&mut piece, doc, state, charge) {
            Ok(()) if piece.left() == 0 => {}
            // A file that ends in the section is cut short, and says so
            // whatever its last bytes came to.
            Ok(()) | Err(Refused::Unreadable) => {
                return Err(piece
                    .failure()
                    .map_or(ProjectError::UnreadableSection(row.section), ProjectError::from));
            }
            Err(Refused::Over(over)) => return Err(over.at(Charged::Section(row.section))),
        }
    }
    Ok(())
}

/// The next tag, or `None` where the file ends cleanly before it. A file
/// that ends part way through a tag is cut short.
fn read_tag(input: &mut impl Read) -> Result<Option<[u8; 8]>> {
    let mut tag = [0u8; 8];
    let mut filled = 0;
    while filled < tag.len() {
        match input.read(&mut tag[filled..]) {
            Ok(0) => break,
            Ok(count) => filled += count,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
    match filled {
        0 => Ok(None),
        8 => Ok(Some(tag)),
        _ => Err(ProjectError::Truncated),
    }
}

/// Each body's paint where its one layer is the implicit one, and nothing for
/// a body with a stack, whose paint is all in [`Section::Layers`].
fn encode_paint(doc: &Document, _: &ProjectState, wanted: Wanted) -> Encoded {
    let empty = crate::paint::field::PaintField::default();
    let fields: Vec<&crate::paint::field::PaintField> = doc
        .bodies()
        .map(|(_, volume)| if volume.layers().is_implicit() { volume.paint() } else { &empty })
        .collect();
    crate::paint::file::encode_while(fields.iter().copied(), wanted)
}

fn decode_paint(
    piece: &mut Piece<'_>,
    doc: &mut Document,
    _: &mut ProjectState,
    charge: &mut Charge,
) -> Decoded {
    let fields = crate::paint::file::decode(piece, doc.body_count(), charge)?;
    for ((_, volume), field) in doc.bodies_mut().zip(fields) {
        *volume.paint_mut() = field;
    }
    Ok(())
}

/// Each body's stack, or nothing for a body whose one layer is the implicit
/// one.
fn encode_layers(doc: &Document, _: &ProjectState, wanted: Wanted) -> Encoded {
    let stacks: Vec<_> = doc
        .bodies()
        .map(|(_, volume)| (!volume.layers().is_implicit()).then(|| volume.layer_state()))
        .collect();
    crate::paint::layer_file::encode_while(&stacks, wanted)
}

fn decode_layers(
    piece: &mut Piece<'_>,
    doc: &mut Document,
    _: &mut ProjectState,
    charge: &mut Charge,
) -> Decoded {
    let stacks = crate::paint::layer_file::decode(piece, doc.body_count(), charge)?;
    for ((_, volume), stack) in doc.bodies_mut().zip(stacks) {
        if let Some(stack) = stack {
            volume.restore_layers(stack);
        }
    }
    Ok(())
}

fn decode_references(
    piece: &mut Piece<'_>,
    _: &mut Document,
    state: &mut ProjectState,
    _: &mut Charge,
) -> Decoded {
    let references =
        crate::reference::References::decode(&piece.rest()?).ok_or(Refused::Unreadable)?;
    state.references = references;
    Ok(())
}

/// The ids of the node table, in its order, which is what a section's rows
/// count along.
fn ids(doc: &Document) -> Vec<NodeId> {
    doc.nodes().iter().map(|node| node.id).collect()
}

fn decode_combine(
    piece: &mut Piece<'_>,
    doc: &mut Document,
    _: &mut ProjectState,
    _: &mut Charge,
) -> Decoded {
    let rows =
        crate::combine::decode(&piece.rest()?, doc.node_count()).ok_or(Refused::Unreadable)?;
    let ids = ids(doc);
    for (index, state) in rows {
        doc.set_bool_state(ids[index], state);
    }
    Ok(())
}

fn decode_symmetry(
    piece: &mut Piece<'_>,
    doc: &mut Document,
    _: &mut ProjectState,
    _: &mut Charge,
) -> Decoded {
    let rows = crate::symmetry_frames::decode(&piece.rest()?, doc.node_count())
        .ok_or(Refused::Unreadable)?;
    let ids = ids(doc);
    for (index, symmetry) in rows {
        let id = ids[index];
        readable(doc.node(id).is_some_and(Node::is_body))?;
        doc.put_symmetry(id, symmetry);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every tag is eight bytes that begin with the format's own name, and
    /// no two rows share one, so a tag names one section and one only.
    #[test]
    fn every_row_has_a_tag_of_its_own() {
        for (at, row) in TABLE.iter().enumerate() {
            assert!(row.tag.starts_with(b"HANI"), "{:?}", row.section);
            for other in &TABLE[at + 1..] {
                assert_ne!(row.tag, other.tag, "{:?} and {:?}", row.section, other.section);
                assert_ne!(row.section, other.section);
            }
        }
    }
}
