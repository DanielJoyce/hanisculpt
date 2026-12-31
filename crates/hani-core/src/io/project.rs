// SPDX-License-Identifier: AGPL-3.0-only

//! The `.hani` project format: saving and loading a sculpt.
//!
//! Until this existed nothing made in HaniSculpt survived quitting, which is
//! a strange thing to say about a tool meant for work that takes hours.
//!
//! # Why it lives in `hani-core`
//!
//! [`Volume::brick`] and [`Volume::insert_brick`] are `pub(crate)`. Widening
//! them so the shell could write this would leak the storage representation out
//! of the engine, which is precisely what keeps the Iced choice reversible. So
//! the format lives beside the thing it serialises.
//!
//! # Why it is a flat file and not a ZIP
//!
//! SindriCAD's `.sindri` is a ZIP because it carries many separately addressed
//! blobs plus JSON across a language boundary. A `.hani` file carries a header
//! and one stream of bricks per body. Copying the ZIP shape would mean either a
//! new dependency or a hand rolled ZIP reader, both of which cost more than this
//! format is worth. What *is* worth copying from `container.rs` is its
//! discipline, and that is all below: two independent version numbers, a size
//! cap checked before anything is read, and never trusting a number from inside
//! the file without bounding it first.
//!
//! # The exact layout, at container version 5
//!
//! Every number is little-endian. The same layout, record by record, is in
//! `docs/guidelines/formats.md`.
//!
//! ```text
//!  0..8    MAGIC        b"HANISC\x00\x01"
//!  8..10   container    u16 = 5        exactly: lower is OlderFile, higher NewerFile
//! 10..12   field        u16 = 3        exactly, and refused in the same two ways
//! 12..16   BRICK_DIM    u32 = 32       refused on mismatch
//! 16..20   NARROW_BAND  f32 = 3.0      refused on mismatch
//! 20..24   voxel_size   f32            a normal float above 0; every body shares it
//! 24..60   View, 36 bytes: camera target 3 x f32, then distance, yaw, pitch,
//!          roll, brush radius and brush strength as f32
//! 60..64   node_count   u32            1 ..= MAX_NODES
//! 64..68   active_index u32            an index into the table; must name a body
//! 68..     node_count records of NODE_RECORD_BYTES (40), in PREORDER:
//!          id u32, flags u16, kind u8, depth u8, name [u8; 32]
//! --- then, IN TABLE ORDER, for each body record and none for a folder:
//!          brick_count u64, then that many brick records
//!          mask_flags u8, mask_count u64, then that many mask records
//! --- then the sections: tag [u8; 8], length u64, that many bytes, in the
//!          order of the table in `project/sections.rs`, each at most once and
//!          only where the document has some. The file ends after the last.
//! ```
//!
//! A brick record is its coordinate (3 x i32), a tag, and the brick in the
//! smallest of three forms: tag 0 and one f32, tag 1 and a block packed by the
//! line (`brick/lines.rs`), or tag 2 and `BRICK_VOXELS` f32. A mask record is
//! the same of bytes, its tag 1 a block packed as runs (`brick/runs.rs`).
//! Undo history holds the same three forms (`brick/stored.rs`).
//!
//! **Exactly one pair of versions is read: this one.** Nothing converts an
//! older layout, and nothing steps over what an older build wrote (issue 436).
//! A change to what is written bumps one of the two numbers.
//!
//! **The per-body streams are CONSECUTIVE, and the reader is `&mut impl Read`
//! that never seeks.** There is no length prefix in front of a body's stream:
//! `read(&mut bytes.as_slice())` throughout the tests and `BufReader<File>` in
//! the shell both depend on the reader being a forward stream. So a new stream
//! per body is a [`FIELD_VERSION`] change, and a new section after the bodies
//! is a row of the sections table and a [`CONTAINER_VERSION`] change.
//!
//! # Why the node table precedes the geometry
//!
//! The reader never seeks, and the table is what says how many brick streams
//! follow, so it comes before them.
//!
//! # The lattice constants are the whole risk
//!
//! [`BRICK_DIM`] and [`NARROW_BAND`] are compile time constants, and `brick.rs`
//! calls the first of them "a tuning knob, not a magic number". Changing either
//! reshapes every brick in memory **without reshaping the file**. A file written
//! at one setting and read at another is not a load error: it is a plausible
//! looking sculpt made of misinterpreted numbers. So both are written into the
//! header and both are checked on load, and a mismatch is refused.
//!
//! # What is deliberately not saved
//!
//! Undo history. It is bounded by a memory budget rather than by meaning, it can
//! be larger than the model, and a reopened file starting with an empty history
//! is what a user expects. The dirty set is not saved either: it is rebuilt by
//! `mark_everything_dirty` on load, which its own documentation already
//! describes as a load time operation.

use std::cmp::Ordering;
use std::io::{Read, Write};

use glam::{IVec3, Vec3};
use rustc_hash::{FxBuildHasher, FxHashMap};

use crate::body::{Document, MAX_BODIES, MAX_DEPTH, MAX_NODES, Node, NodeId, NodeMeta};
use crate::brick::{
    BRICK_DIM, Brick, BrickCoord, INSIDE, Kind, Malformed, NARROW_BAND, OUTSIDE, read_stored,
};
use crate::mask::{MaskBrick, MaskField};
use crate::volume::{Volume, VolumeStats};

pub(crate) mod charge;
#[cfg(test)]
mod charge_tests;
pub(crate) mod piece;
mod sections;
pub(crate) mod streams;
pub use charge::MAX_DOCUMENT_BYTES;
use charge::{BrickOf, Charge, OverCeiling};
pub use sections::Section;
use streams::Wanted;

/// Magic bytes. Long enough that a truncated or mistyped file is rejected
/// immediately rather than part way through a brick.
const MAGIC: &[u8; 8] = b"HANISC\x00\x01";

/// Version of the file's *layout*: the header, the node table, the order of
/// the streams and the sections after them.
///
/// **Exactly this one is read** ([`this_version`]). A file with a lower
/// number was made by an older build and is refused as one
/// ([`ProjectError::OlderFile`]), and one with a higher number by a newer
/// build ([`ProjectError::NewerFile`]). The
/// maintainer, 2026-12-15: "we have no users, no customers" (issue 436), so
/// nothing converts an older layout. 5 is the first whose sections are read
/// and written by one table (`project/sections.rs`).
///
/// It stayed 5 for a layer's decal flag (`paint/layer_file.rs`) and for the
/// spare bytes of a varnish (`paint/varnish.rs`), which 0.2.0 did not write:
/// its files read as they did, but for a Varnish layer that a fault of its
/// own had put colours on, whose voxels are a finish or none by chance.
const CONTAINER_VERSION: u16 = 5;

/// Version of how each body's streams are *encoded*: its bricks, then its
/// mask. Kept apart from the container version because the two change for
/// different reasons: a new header field is not a new encoding, and a new
/// encoding is not a new layout. Exactly this one is read, as with the
/// container's. 3 is the first whose dense bricks are packed (issue 674).
const FIELD_VERSION: u16 = 3;

/// How much system memory the whole DOCUMENT may occupy in voxel data.
///
/// The mesh pool grows itself buffers now, so it is no longer the first thing
/// a fine resample runs out of: the dragon at 0.0565 mm sits at 48% of the
/// pool and 4.15 GB of RAM. Without this the detail buttons would walk a
/// machine into swap.
///
/// Matches [`crate::voxelise`]'s own import ceiling. It is the ceiling a
/// build ships with, and asks the machine nothing: the application has it as
/// a Preference, and holds what it reads to what the machine can spare as
/// well (`hani-app`'s `app/read_room.rs`, issue 757).
///
/// **It lives here rather than in `hani-app`**, because `hani-core` is where
/// the things that have to agree with it are: [`Document::growth_guard`],
/// which refuses a body the document has no room for, the import, and the
/// project file's [`MAX_DOCUMENT_BYTES`]. CI fails the build if the
/// dependency ever runs the other way, so a constant the engine needs cannot
/// live in the shell.
///
/// An `f64` rather than a `u64` because every consumer multiplies it by a
/// predicted growth factor; see [`crate::voxelise`]'s `MAX_IMPORT_BYTES`,
/// which is the same number in the same shape for the same reason.
pub const MAX_VOLUME_BYTES: f64 = 6.0 * 1024.0 * 1024.0 * 1024.0;

/// Bytes in one node record, and it is FIXED at forty.
///
/// Load-bearing rather than tidy. The tests find the start of the brick stream
/// by *measuring* the length of an empty write, so a fixed record grows the
/// empty header by a constant and every offset self-adjusts. A record whose
/// length depended on the name would be right for the default document and
/// wrong for every renamed one, which is the shape of failure that passes the
/// suite and corrupts a user's file.
const NODE_RECORD_BYTES: usize = 40;

/// Bytes a node's name occupies in its record: fixed, UTF-8, NUL padded.
///
/// **The name is the bytes up to the first NUL, or all thirty-two of them if
/// there is none.** Stated that way because a full thirty-two byte name has no
/// terminator and must still round-trip -- the rename field in the interface
/// enforces exactly this length, so the application actively encourages
/// producing the one name a "must be NUL terminated" rule would destroy.
///
/// Public because the rename field is what has to enforce it. A field that let
/// the user type a thirty-third byte and then quietly dropped it at save time
/// would be the same silent loss the char-boundary rule below exists to
/// prevent, one layer up: what is on screen has to be what reaches the file.
pub const MAX_NAME_BYTES: usize = 32;

/// `kind` for a row that holds a field.
const KIND_BODY: u8 = 0;

/// `kind` for a folder row, which carries no brick stream at all.
const KIND_FOLDER: u8 = 1;

/// This row's own eye.
const FLAG_VISIBLE: u16 = 1 << 0;

/// Folders only, and repaired to false on a body row.
const FLAG_COLLAPSED: u16 = 1 << 1;

/// The fourteen flag bits that must be zero.
///
/// Refused rather than ignored, which reserves them at no cost on disk: one
/// comes into use only with a bump of [`CONTAINER_VERSION`].
const RESERVED_FLAGS: u16 = !(FLAG_VISIBLE | FLAG_COLLAPSED);

/// The record's own arithmetic, checked at build time rather than trusted: four
/// bytes of id, two of flags, one of kind, one of depth, then the name field.
/// Widening the name without widening the record would move every brick stream
/// in the file while leaving the tests that *measure* the header perfectly
/// happy, because they measure the same wrong thing.
const _: () = assert!(NODE_RECORD_BYTES == 4 + 2 + 1 + 1 + MAX_NAME_BYTES);

/// Refuse a distance that no writer in this build could have produced.
///
/// Every value reaching a brick has been clamped to the narrow band --
/// `write_voxels` does it on every edit, and the seeding, voxelising, clipping
/// and resampling paths all go through it -- so a value outside the band did
/// not come from here. Accepting one is not harmless: the band is what the
/// brushes' skipping reasons about and what the mesher's classification
/// assumes, so an out of band value is a sculpt that behaves differently from
/// every other sculpt in ways nothing reports.
///
/// Refused rather than clamped, deliberately. Clamping would load a file that
/// is provably corrupt while showing something plausible, which is the failure
/// mode the lattice constants in the header exist to prevent.
fn checked_distance(value: f32) -> Result<f32> {
    if !value.is_finite() {
        return Err(ProjectError::NonFiniteValue);
    }
    if !(INSIDE..=OUTSIDE).contains(&value) {
        return Err(ProjectError::OutsideTheBand { found: value });
    }
    Ok(value)
}

/// `mask_flags` bit 0: this body's mask is read inverted.
///
/// The polarity is per-body state that is not per-voxel, so it rides with the
/// mask's stream rather than costing one of the fourteen reserved node flags.
const MASK_FLAG_INVERTED: u8 = 1 << 0;

/// The seven `mask_flags` bits that must be zero, refused rather than ignored
/// for the same reason [`RESERVED_FLAGS`] is.
const RESERVED_MASK_FLAGS: u8 = !MASK_FLAG_INVERTED;

/// Where the camera was and what the brush was set to.
///
/// Deliberately small. These are conveniences, and a file whose header is
/// readable but whose settings are nonsense should still load its geometry, so
/// every one of these is clamped on read rather than trusted.
///
/// # Solo does not belong here, and this is where a careful reader will put it
///
/// Solo looks like a view setting, and it is a view MODE -- which is not the
/// same thing. Reopening a file would bring back a mode the user left an hour
/// ago. Solo lives on `Hani` and reaches
/// [`crate::resolve_visibility`] as a parameter; [`write()`] takes a `&Document`
/// and a `&ProjectState` and solo is a field of neither, so there is no
/// expression that can hand it to the writer. That is not discipline -- the
/// call does not typecheck.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub camera_target: Vec3,
    pub camera_distance: f32,
    pub camera_yaw: f32,
    pub camera_pitch: f32,
    pub camera_roll: f32,
    pub brush_radius: f32,
    /// The strength of the tool in hand when it was saved. The application
    /// gives it to no tool on opening. It is here because files of 0.2.0 have
    /// it in their layout, and goes with the next change of the container's
    /// version.
    pub brush_strength: f32,
}

impl Default for View {
    fn default() -> Self {
        Self {
            camera_target: Vec3::ZERO,
            camera_distance: 100.0,
            camera_yaw: 0.6,
            camera_pitch: 0.35,
            camera_roll: 0.0,
            brush_radius: 3.0,
            brush_strength: 0.15,
        }
    }
}

/// Everything about a session that is worth reopening into, beyond the field
/// itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectState {
    /// Where things were when the file was saved.
    pub view: View,
    /// The reference pictures and the floor. See [`crate::reference`].
    pub references: crate::reference::References,
}

/// How far a read got before it returned.
///
/// The reader answers with one `Result`, and the error variant is not enough to
/// say *where* it gave up. [`ProjectError::NonFiniteValue`] is raised for a
/// `voxel_size` that is not a positive finite number (read at byte 20, in the
/// header) and again for a distance inside a brick, forty-three bytes and a
/// whole section later. Anything that wants to distinguish "this file's header
/// is wrong" from "this file's geometry is corrupt" has to be told, not left to
/// infer it from the variant.
///
/// That inference is not hypothetical. The fuzz control below inferred it from
/// a closed four-variant match for two versions of this file and counted every
/// header refusal as having reached the geometry; against a 4 MB corpus that
/// was four bytes' worth of noise, but the corpus is going to get much smaller.
/// So the reader reports its own reach and the control counts it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    /// Nodes read from the node table.
    ///
    /// A file that refuses part way through its table leaves this holding the
    /// rows that parsed, which is the reach this type exists to report.
    pub nodes: u32,
    /// Bricks the reader has *started*, which is not the same as bricks it
    /// finished.
    ///
    /// **Field bricks only.** A mask brick is not counted here and must not
    /// be: the count is compared against `Volume::brick_coords().count()` by
    /// the test that opens the real projects, and a mask brick can exist where
    /// no field brick does, so folding the two together would make that
    /// comparison wrong for every masked document.
    ///
    /// Counted at the top of each iteration, so after a successful read it is
    /// the count the header claimed, and after a failure inside the loop it is
    /// the one-based index of the brick that failed. Both readings are wanted:
    /// the first is a progress figure and the second is the reach this type
    /// exists to report. Counting *completed* bricks instead would report a
    /// file whose very first brick is corrupt as never having reached the
    /// geometry at all, which is the miscount in the other direction.
    pub bricks: u64,
    /// Values the reader repaired rather than refused.
    ///
    /// The node table's repairs, and only those: a name that was not UTF-8 or
    /// was empty, a `collapsed` bit set on a body row, a `depth` the tree fold
    /// clamped, and an `active_index` that named nothing or named a folder. The
    /// camera and key repairs in [`read_view`] are deliberately *not* counted
    /// here: they happen on every ordinary file that was saved with a NaN
    /// camera, so folding them in would give the field a second meaning that
    /// the first caller to use it would have to subtract back out.
    ///
    /// One per repaired ROW and never one per clamp term: a depth clamped by
    /// two of the three terms at once is still one row the file did not
    /// describe correctly.
    pub repairs: u32,
}

/// Why a `.hani` file could not be read.
///
/// Every variant says what was expected as well as what was found, because the
/// realistic causes (a file from a different build, a partial download, a
/// truncated write) are indistinguishable from each other without it.
#[derive(Debug)]
pub enum ProjectError {
    Io(std::io::Error),
    /// Not a `.hani` file at all.
    NotAHaniFile,
    /// Made by an older build, whose layout, or whose encoding of a body's
    /// bricks, this build does not read.
    OlderFile {
        found: u16,
        wanted: u16,
    },
    /// Made by a newer build, whose layout or encoding this build does not
    /// know.
    NewerFile {
        found: u16,
        wanted: u16,
    },
    /// Written by a build whose voxel lattice was shaped differently. Loading it
    /// would produce a plausible looking sculpt made of misread numbers.
    LatticeMismatch {
        field: &'static str,
        found: f64,
        expected: f64,
    },
    /// The document's bricks pass the memory ceiling: its bodies and masks,
    /// then its paint, then its layers' paint and what they are put together
    /// into, counted up in that order to `bytes`, and `at` the part where the
    /// total passed `limit`. See `project/charge.rs`.
    ///
    /// The one bound on how much a file may hold (issue 666). Each brick is
    /// charged before it is allocated, and a count a file claims, or the
    /// length of a section of paint, is held to it before a byte of what it
    /// counts is read.
    TooMuchData {
        at: Charged,
        bytes: u64,
        limit: u64,
    },
    /// A node table with no rows, or with more than [`MAX_NODES`].
    NodeCount {
        found: u32,
        limit: u32,
    },
    /// More body rows than [`MAX_BODIES`].
    TooManyBodies {
        found: usize,
        limit: usize,
    },
    /// A node id of 0, which is reserved for "no node", or of `u32::MAX`, which
    /// is refused because the next id is reconstituted as `max(id) + 1` and
    /// would overflow.
    ReservedNodeId {
        found: u32,
    },
    /// Two rows sharing one id, which aliases both the renderer's mesh pool key
    /// and the routing of an undo entry.
    DuplicateNodeId {
        found: u32,
    },
    /// A node record with one of the fourteen reserved flag bits set.
    ReservedFlags {
        found: u16,
    },
    /// A node `kind` outside the legal set, which is `{0, 1}`. It decides
    /// whether a brick stream follows, so it sits on the geometry side of the
    /// refuse/repair line for the same reason [`ProjectError::UnknownBrickTag`]
    /// does: repairing it would misalign every stream after it.
    ///
    /// **`depth` deliberately has no variant beside it.** It is repaired by a
    /// clamp that is closed over the tree invariant, so the whole folder
    /// feature adds exactly this one refusal in front of the brick stream.
    UnknownNodeKind(u8),
    /// A node table holding no body rows at all. Nothing would then answer
    /// "which body is active", and the first thing to touch the active body
    /// would panic on a file that had otherwise loaded cleanly.
    NoBodies,
    /// A brick tag that names none of the forms a brick is kept in.
    UnknownBrickTag(u8),
    /// The same of a mask brick's tag. On the geometry side
    /// of the refuse/repair line for the same reason
    /// [`ProjectError::UnknownBrickTag`] is: the tag decides how many bytes to
    /// consume, so repairing it misaligns every stream after it -- and a mask
    /// stream sits between two bodies' bricks, so "after it" is the rest of the
    /// document.
    UnknownMaskTag(u8),
    /// A mask stream with one of the seven reserved flag bits set.
    ReservedMaskFlags {
        found: u8,
    },
    /// A packed brick, of a field or a mask, whose bytes do not make a brick.
    MalformedBrick,
    /// A distance value that is not a finite number.
    NonFiniteValue,
    /// A distance value outside the narrow band, which every writer in this
    /// build clamps into it.
    OutsideTheBand {
        found: f32,
    },
    /// A brick coordinate so far out that its own voxel origin does not fit in
    /// the lattice.
    BrickOutOfRange {
        found: [i32; 3],
        limit: i32,
    },
    /// After the bodies, a tag that names no section of this build.
    UnknownSection {
        tag: [u8; 8],
    },
    /// A section that comes twice.
    SectionTwice(Section),
    /// A section that comes after one the table puts after it.
    SectionOutOfOrder(Section),
    /// A section longer than its cap: refused by the reader before a byte of
    /// it is read, and by the writer in place of writing it.
    SectionTooLong {
        section: Section,
        length: u64,
        cap: u64,
    },
    /// A section whose bytes are not what this build writes there.
    UnreadableSection(Section),
    /// The file ended in the middle of something.
    Truncated,
    /// Nobody wants the file being written any more ([`write_while`]).
    GivenUp,
}

/// Where in a document its running memory total passed the ceiling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Charged {
    /// The bodies' bricks and their masks.
    Bodies,
    /// A section, after the bodies: the paint, or the layers.
    Section(Section),
}

impl OverCeiling {
    /// The refusal of a document whose total passed the ceiling `at` here.
    fn at(self, at: Charged) -> ProjectError {
        ProjectError::TooMuchData { at, bytes: self.bytes, limit: self.limit }
    }
}

impl From<std::io::Error> for ProjectError {
    fn from(error: std::io::Error) -> Self {
        // An unexpected end of file is a truncated project, which is worth
        // saying plainly rather than passing through as an io error.
        if error.kind() == std::io::ErrorKind::UnexpectedEof {
            ProjectError::Truncated
        } else {
            ProjectError::Io(error)
        }
    }
}

impl From<Malformed> for ProjectError {
    fn from(Malformed: Malformed) -> Self {
        ProjectError::MalformedBrick
    }
}

type Result<T> = std::result::Result<T, ProjectError>;

fn write_u16(out: &mut impl Write, value: u16) -> Result<()> {
    out.write_all(&value.to_le_bytes())?;
    Ok(())
}

fn write_u32(out: &mut impl Write, value: u32) -> Result<()> {
    out.write_all(&value.to_le_bytes())?;
    Ok(())
}

fn write_u64(out: &mut impl Write, value: u64) -> Result<()> {
    out.write_all(&value.to_le_bytes())?;
    Ok(())
}

fn write_f32(out: &mut impl Write, value: f32) -> Result<()> {
    out.write_all(&value.to_le_bytes())?;
    Ok(())
}

fn write_vec3(out: &mut impl Write, value: Vec3) -> Result<()> {
    for component in value.to_array() {
        write_f32(out, component)?;
    }
    Ok(())
}

fn read_exact<const N: usize>(input: &mut impl Read) -> Result<[u8; N]> {
    let mut bytes = [0u8; N];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn read_u16(input: &mut impl Read) -> Result<u16> {
    Ok(u16::from_le_bytes(read_exact::<2>(input)?))
}

fn read_u32(input: &mut impl Read) -> Result<u32> {
    Ok(u32::from_le_bytes(read_exact::<4>(input)?))
}

fn read_u64(input: &mut impl Read) -> Result<u64> {
    Ok(u64::from_le_bytes(read_exact::<8>(input)?))
}

fn read_f32(input: &mut impl Read) -> Result<f32> {
    Ok(f32::from_le_bytes(read_exact::<4>(input)?))
}

fn read_vec3(input: &mut impl Read) -> Result<Vec3> {
    Ok(Vec3::new(read_f32(input)?, read_f32(input)?, read_f32(input)?))
}

/// Write the camera and brush settings.
fn write_view(out: &mut impl Write, view: &View) -> Result<()> {
    write_vec3(out, view.camera_target)?;
    write_f32(out, view.camera_distance)?;
    write_f32(out, view.camera_yaw)?;
    write_f32(out, view.camera_pitch)?;
    write_f32(out, view.camera_roll)?;
    write_f32(out, view.brush_radius)?;
    write_f32(out, view.brush_strength)?;
    Ok(())
}

/// Read the camera and brush settings, repaired rather than refused.
///
/// The field itself gets no such latitude -- see `checked_distance` -- but
/// these are conveniences. A file whose geometry is intact and whose camera is
/// a NaN should open, show the sculpt, and put the camera somewhere sensible;
/// refusing it would lose the model to protect a number nobody would miss.
fn read_view(input: &mut impl Read) -> Result<View> {
    let mut view = View {
        camera_target: read_vec3(input)?,
        camera_distance: read_f32(input)?,
        camera_yaw: read_f32(input)?,
        camera_pitch: read_f32(input)?,
        camera_roll: read_f32(input)?,
        brush_radius: read_f32(input)?,
        brush_strength: read_f32(input)?,
    };

    if !view.camera_target.is_finite() {
        view.camera_target = Vec3::ZERO;
    }
    for value in [
        &mut view.camera_distance,
        &mut view.camera_yaw,
        &mut view.camera_pitch,
        &mut view.camera_roll,
        &mut view.brush_radius,
        &mut view.brush_strength,
    ] {
        if !value.is_finite() {
            *value = 0.0;
        }
    }
    Ok(view)
}

/// Write a document.
///
/// Bricks go out in a deterministic order and the body list is a `Vec` rather
/// than a map, so saving the same document twice produces byte identical files.
/// That is worth having for its own sake and it makes a round trip test able to
/// compare bytes rather than semantics.
///
/// **Takes the whole [`Document`] and never one [`Volume`].** During the move
/// to N bodies a signature taking the active volume went on compiling at every
/// call site while silently saving one body of many, which is a whole document
/// lost with "saved" in the status line.
pub fn write(out: &mut impl Write, doc: &Document, state: &ProjectState) -> Result<()> {
    write_under(out, doc, state, MAX_DOCUMENT_BYTES)
}

/// [`write()`] under a memory ceiling of `ceiling` bytes in place of
/// [`MAX_DOCUMENT_BYTES`]: refused, before a byte goes out, where the
/// document would cost more than that once read back. The application passes
/// the one set in Preferences.
pub fn write_under(
    out: &mut impl Write,
    doc: &Document,
    state: &ProjectState,
    ceiling: u64,
) -> Result<()> {
    write_while(out, doc, state, ceiling, &|| true)
}

/// [`write_under`] for as long as `wanted` says the file is wanted, which it
/// is asked about every megabyte that goes out and every painted brick.
/// Once it says no the write ends with [`ProjectError::GivenUp`], and what
/// went out is no file.
pub fn write_while(
    out: &mut impl Write,
    doc: &Document,
    state: &ProjectState,
    ceiling: u64,
    wanted: &dyn Fn() -> bool,
) -> Result<()> {
    let wanted = Wanted(wanted);
    refuse_what_could_not_be_read_back(doc, ceiling)?;
    write_head(out, doc, state)?;
    streams::write(out, doc, wanted)?;
    sections::write(out, doc, state, wanted)?;
    out.flush()?;
    Ok(())
}

/// Everything before the first body's bricks: the versions, the lattice, the
/// view and the table of nodes.
///
/// After it, one brick stream per body, in TABLE ORDER, with nothing between
/// them. `Document::bodies` yields the rows in display order, which is table
/// order, which is the order the reader consumes them in. Each body's mask
/// stream follows its bricks immediately, so the two are one
/// section per body rather than two sections over the document. That is what
/// lets the reader take them in one forward pass, and it is why the mask
/// could never have been a trailer. See `project/streams.rs` for the streams.
fn write_head(out: &mut impl Write, doc: &Document, state: &ProjectState) -> Result<()> {
    out.write_all(MAGIC)?;
    write_u16(out, CONTAINER_VERSION)?;
    write_u16(out, FIELD_VERSION)?;

    // The lattice. Written as the values themselves rather than as a hash, so a
    // mismatch can say what it found.
    write_u32(out, BRICK_DIM as u32)?;
    write_f32(out, NARROW_BAND)?;

    // One voxel size for the whole document, because bodies share the lattice.
    write_f32(out, doc.voxel_size())?;

    write_view(out, &state.view)?;

    write_u32(out, doc.node_count() as u32)?;
    write_u32(out, active_index(doc) as u32)?;
    for node in doc.nodes() {
        write_node_record(out, node)?;
    }
    Ok(())
}

/// Refuse to write a file this build's own reader would refuse.
///
/// **Every one of these was a read-side check only, and that asymmetry is the
/// bug.** Add bodies over an afternoon, cross a cap, press ctrl+S: the
/// write succeeds, the status says "saved", the asterisk clears and the crash
/// net is deleted -- and reopening the file refuses it. The work is then in a
/// file nothing will open, with every safety net cleared on the writer's word.
/// So the caps are checked on both sides of the format and a symmetry test
/// pins them together.
///
/// Checked before a single byte goes out, so a refusal leaves the output
/// untouched rather than half written.
fn refuse_what_could_not_be_read_back(doc: &Document, ceiling: u64) -> Result<()> {
    let nodes = doc.node_count();
    if nodes == 0 || nodes > MAX_NODES {
        return Err(ProjectError::NodeCount { found: nodes as u32, limit: MAX_NODES as u32 });
    }
    let bodies = doc.body_count();
    if bodies == 0 {
        return Err(ProjectError::NoBodies);
    }
    if bodies > MAX_BODIES {
        return Err(ProjectError::TooManyBodies { found: bodies, limit: MAX_BODIES });
    }
    // And the running total of memory, exactly as the reader accumulates it.
    // Nothing else bounds how much a document holds: what is in memory under
    // the ceiling can be saved (issue 666).
    refuse_bytes(doc, ceiling)?;
    Ok(())
}

/// What the document will cost once read back, refused past `limit`, or
/// that cost.
///
/// Summed from the census rather than from a second walk of the maps, and
/// charged at exactly the rates [`Charge`] applies on the way back in and in
/// the order the reader meets them: every body's bricks and mask, then the
/// paint of each body whose one layer was never changed ([`Section::Paint`]),
/// then each stack's layers and the most they can be put together into
/// ([`Section::Layers`]). A writer that counted this any other way would let
/// a document out that the reader then refuses.
///
/// **`limit` is a parameter because the real ceiling is unreachable from a
/// test.** Six gibibytes of resident bricks is six gibibytes of real
/// allocation, and [`Document`]'s own growth guard refuses long before a test
/// could build one -- so a gate hard-wired to [`MAX_DOCUMENT_BYTES`] is a gate
/// no test can enter, which is a gate that can be deleted outright with the
/// suite still green. That is the exact shape of the save gate this file's
/// history is about. `GrowthGuard::of` in `body.rs` is a `#[cfg(test)]`
/// constructor for the same reason and says so. The application's tests
/// reach it by [`write_under`] with a ceiling of their own, as a person does
/// with the one in Preferences.
fn refuse_bytes(doc: &Document, limit: u64) -> Result<u64> {
    let mut charge = Charge::under(limit);
    let censuses: Vec<(&Volume, VolumeStats)> =
        doc.bodies().map(|(_, volume)| (volume, volume.stats())).collect();
    for (_, stats) in &censuses {
        for (of, dense, count) in shape_rows(stats) {
            charge.bricks(of, dense, count).map_err(|over| over.at(Charged::Bodies))?;
        }
    }
    let sections = [(true, Section::Paint), (false, Section::Layers)];
    for (implicit, section) in sections {
        let of_it = censuses.iter().filter(|(volume, _)| volume.layers().is_implicit() == implicit);
        for (volume, stats) in of_it {
            for (dense, count) in paint_rows(volume, stats) {
                charge
                    .bricks(BrickOf::Paint, dense, count)
                    .map_err(|over| over.at(Charged::Section(section)))?;
            }
        }
    }
    Ok(charge.total())
}

/// The bricks of a body's field and mask, by what each is charged: the kind,
/// whether it has an array, and how many there are.
fn shape_rows(stats: &VolumeStats) -> [(BrickOf, bool, u64); 4] {
    // `mask_bricks` counts EVERY mask brick and `mask_dense_bricks` the
    // subset carrying an array, so the uniform ones are the difference.
    // Charging `mask_bricks` at the uniform rate on top of the dense rate
    // would bill every dense mask brick twice. The paint likewise.
    let uniform_masks = stats.mask_bricks.saturating_sub(stats.mask_dense_bricks);
    [
        (BrickOf::Field, true, stats.dense_bricks as u64),
        (BrickOf::Field, false, stats.uniform_bricks as u64),
        (BrickOf::Mask, true, stats.mask_dense_bricks as u64),
        (BrickOf::Mask, false, uniform_masks as u64),
    ]
}

/// The bricks of a body's paint, its layers' among them, and the most a
/// stack of layers is put together into: none for one plain layer.
fn paint_rows(volume: &Volume, stats: &VolumeStats) -> [(bool, u64); 3] {
    let uniform = stats.paint_bricks.saturating_sub(stats.paint_dense_bricks);
    [
        (true, stats.paint_dense_bricks as u64),
        (false, uniform as u64),
        (true, volume.most_composed()),
    ]
}

/// What one body is charged, by what it holds: [`charged_body`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BodyCharge {
    /// Its distance field.
    pub field: u64,
    pub mask: u64,
    /// Its paint, every layer's, and the most they can be put together into.
    pub paint: u64,
}

impl BodyCharge {
    /// What the body adds to the document's charge.
    pub fn total(self) -> u64 {
        self.field.saturating_add(self.mask).saturating_add(self.paint)
    }

    /// The body without its mask, which grows with the space it covers where
    /// the rest grows with the surface.
    pub fn without_its_mask(self) -> u64 {
        self.field.saturating_add(self.paint)
    }
}

/// Several bodies' charges together, a folder's say.
impl std::ops::AddAssign for BodyCharge {
    fn add_assign(&mut self, other: Self) {
        self.field = self.field.saturating_add(other.field);
        self.mask = self.mask.saturating_add(other.mask);
        self.paint = self.paint.saturating_add(other.paint);
    }
}

/// What a body adds to what a document is charged ([`charged`]): the measure
/// for whatever is about to make one, scale one or put one in (issue 607). A
/// document is charged the sum of its bodies and nothing beside.
pub fn charged_body(volume: &Volume) -> BodyCharge {
    let stats = volume.stats();
    let mut charge = BodyCharge::default();
    for (of, dense, count) in shape_rows(&stats) {
        let part = if of == BrickOf::Mask { &mut charge.mask } else { &mut charge.field };
        *part = part.saturating_add(count.saturating_mul(of.bytes(dense)));
    }
    for (dense, count) in paint_rows(volume, &stats) {
        charge.paint =
            charge.paint.saturating_add(count.saturating_mul(BrickOf::Paint.bytes(dense)));
    }
    charge
}

/// What a mask adds to that, on its own: one made and not yet put on a body.
pub fn charged_mask(mask: &MaskField) -> u64 {
    let mut stats = VolumeStats::default();
    mask.add_to_stats(&mut stats);
    shape_rows(&stats).iter().map(|&(of, dense, count)| count.saturating_mul(of.bytes(dense))).sum()
}

/// What the document is charged, as the writer charges it, with no ceiling.
///
/// The one measure the memory ceiling is held to (issue 557): the growth
/// guard ([`Document::growth_guard`]) starts from it, so a stroke, a layer
/// or a body the guard admits is one [`write_under`] writes under the same
/// ceiling. The arithmetic saturates, so there is no limit to pass. One
/// body's part of it is [`charged_body`].
pub fn charged(doc: &Document) -> u64 {
    refuse_bytes(doc, u64::MAX).unwrap_or(u64::MAX)
}

/// Where the active body sits in the node table.
///
/// The search can fail, which is why this is not an `expect`: deleting a folder
/// that transitively contains the active body removes it, and a stale `active`
/// would then kill the session inside a save, on the UI thread, with the user's
/// file already open for writing. A release build writes a repairable file --
/// the reader moves `active_index` to the first body row -- and a debug build
/// fails loudly in whatever test produced the stale id.
fn active_index(doc: &Document) -> usize {
    let found = doc.index_of(doc.active());
    debug_assert!(found.is_some(), "the document's active id is not in its own node list");
    found.unwrap_or(0)
}

/// One forty-byte node record.
///
/// The field order at offset +4 is `flags u16`, then `kind u8`, then
/// `depth u8`, as `docs/guidelines/formats.md` writes it out. Reordering them
/// changes the format, and bumps [`CONTAINER_VERSION`] with it.
fn write_node_record(out: &mut impl Write, node: &Node) -> Result<()> {
    write_u32(out, node.id.0)?;

    let mut flags = 0u16;
    if node.visible {
        flags |= FLAG_VISIBLE;
    }
    // `collapsed` belongs to a folder row, and the reader repairs it away on a
    // body. Writing it on a body would make write -> read -> write differ by
    // one bit, which is the property the save path's own verification rests on.
    if node.collapsed && !node.is_body() {
        flags |= FLAG_COLLAPSED;
    }
    write_u16(out, flags)?;

    // `kind` decides whether a brick stream follows this record, and `depth` is
    // this row's place in the tree. Both are written from the node rather than
    // as literals now that a folder row can exist -- and the reader's legal set
    // for `kind` is exactly {0, 1}, so the two ends move together.
    let kind = if node.is_body() { KIND_BODY } else { KIND_FOLDER };
    out.write_all(&[kind, node.depth()])?;

    out.write_all(&name_bytes(&node.name))?;
    Ok(())
}

/// A name in its fixed field: at most [`MAX_NAME_BYTES`] of UTF-8, NUL padded.
///
/// The cut itself is [`name_that_fits`], which is the same rule the rename
/// field applies as the user types. One function and not two: a field that
/// clamped at a different point from the writer would show a name the file
/// cannot hold, and the disagreement would only surface on the next open.
fn name_bytes(name: &str) -> [u8; MAX_NAME_BYTES] {
    let fits = name_that_fits(name);
    let mut out = [0u8; MAX_NAME_BYTES];
    out[..fits.len()].copy_from_slice(fits.as_bytes());
    out
}

/// The longest prefix of `name` the fixed field can hold.
///
/// **Cut on a CHAR BOUNDARY.** Slicing at byte 32 through the middle of a
/// multi-byte sequence writes bytes that are not UTF-8; the reader then
/// correctly repairs the name to `Body {n}`, and the user silently loses a name
/// this build wrote itself -- a name of eleven three-byte characters would come
/// back as "Body 1" rather than as ten of them. `is_char_boundary(0)` is true,
/// so the walk back always terminates.
///
/// Borrowing rather than returning a `String`, because the common case by far
/// is a name that already fits and allocating for it would be a copy per
/// keystroke of a field that is edited one keystroke at a time.
pub fn name_that_fits(name: &str) -> &str {
    let mut end = name.len().min(MAX_NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name[..end]
}

/// Read a sculpt.
///
/// A thin wrapper over [`read_reporting`] for the callers that only want the
/// sculpt. Keeping the reach reporting out of the public signature is
/// deliberate: the shell opens a file and either gets a model or gets an error
/// it can show, and threading an out-parameter through `File > Open` to be
/// dropped at the other end would be ceremony.
pub fn read(input: &mut impl Read) -> Result<(Document, ProjectState)> {
    read_reporting(input, &mut Progress::default())
}

/// [`read`] under a memory ceiling of `ceiling` bytes in place of
/// [`MAX_DOCUMENT_BYTES`], for the application that holds its ceiling as a
/// value (see [`write_under`]).
///
/// `length` is how many bytes `input` has, where that is known. A count that
/// needs more of them than are left is then damage
/// ([`ProjectError::Truncated`]) and said so before anything is read of what
/// it counts: without the length it could be taken for a sculpt too large for
/// the ceiling, whose file is whole.
pub fn read_under(
    input: &mut impl Read,
    length: Option<u64>,
    ceiling: u64,
) -> Result<(Document, ProjectState)> {
    let mut input = Source { input, left: length };
    read_within(&mut input, &mut Progress::default(), &mut Charge::under(ceiling))
}

/// What a file says it holds, from its header and node table alone.
///
/// A few hundred bytes rather than gigabytes: the whole point is that this can
/// be read back straight after a save, by the thread that wrote it, to check
/// that what landed on disk is the document it was written from
/// ([`Outline::of`]). The application's `Writer` does, and a save does not
/// delete the crash net until the two agree.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outline {
    pub voxel_size: f32,
    /// Rows in the node table, bodies and folders together.
    pub nodes: usize,
    /// Rows that carry a field.
    pub bodies: usize,
}

impl Outline {
    /// What a file of `doc` says it holds.
    pub fn of(doc: &Document) -> Outline {
        Outline {
            voxel_size: doc.voxel_size(),
            nodes: doc.node_count(),
            bodies: doc.bodies().count(),
        }
    }
}

/// Read a file's header and node table, and stop before the geometry.
///
/// Every refusal the full reader makes about the header and the table is made
/// here too, because it is the same code. What it does NOT do is validate one
/// brick, so a file that passes this can still be refused by [`read`].
pub fn read_outline(input: &mut impl Read) -> Result<Outline> {
    let header = read_header(input)?;
    let mut progress = Progress::default();
    let (rows, _) = read_node_table(input, &mut progress)?;
    Ok(Outline {
        voxel_size: header.voxel_size,
        nodes: rows.len(),
        bodies: rows.iter().filter(|row| row.is_body).count(),
    })
}

/// One row of a file's node table: everything about it except the field it
/// may own.
struct Row {
    meta: NodeMeta,
    is_body: bool,
}

/// Everything the fixed header carries, once it has been checked.
struct Header {
    voxel_size: f32,
    view: View,
}

/// The fewest bytes a brick of a body can take in a file: its coordinate, its
/// tag, and the one distance of a uniform brick.
const LEAST_FIELD_BRICK: u64 = BRICK_HEAD + size_of::<f32>() as u64;

/// The fewest bytes a brick of a mask can take in a file: as a body's, with one
/// value of a byte.
const LEAST_MASK_BRICK: u64 = BRICK_HEAD + 1;

/// What every brick has in a file before what it holds: its coordinate and
/// its tag.
pub(crate) const BRICK_HEAD: u64 = 12 + 1;

/// A file being read, and how many bytes of it are left, where its length is
/// known.
struct Source<'a, R> {
    input: &'a mut R,
    left: Option<u64>,
}

impl<R: Read> Read for Source<'_, R> {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        let read = self.input.read(into)?;
        if let Some(left) = &mut self.left {
            *left = left.saturating_sub(read as u64);
        }
        Ok(read)
    }
}

impl<R> Source<'_, R> {
    /// Room for `count` bricks to make at once, once [`Source::could_hold`]
    /// has let them by: none where the length is not known, since only the
    /// bytes themselves would then show the count a lie.
    fn room_for(&self, count: u64) -> usize {
        self.left.map_or(0, |_| usize::try_from(count).unwrap_or(0))
    }

    /// Refuse, as a file cut short, a claim of `count` things of at least
    /// `each` bytes that the rest of the file cannot hold.
    fn could_hold(&self, count: u64, each: u64) -> Result<()> {
        match self.left {
            Some(left) if count.saturating_mul(each) > left => Err(ProjectError::Truncated),
            _ => Ok(()),
        }
    }
}

/// One of the file's two version numbers, refused unless it is this build's.
fn this_version(found: u16, wanted: u16) -> Result<()> {
    match found.cmp(&wanted) {
        Ordering::Less => Err(ProjectError::OlderFile { found, wanted }),
        Ordering::Equal => Ok(()),
        Ordering::Greater => Err(ProjectError::NewerFile { found, wanted }),
    }
}

/// The first sixty bytes: everything before the node table.
fn read_header(input: &mut impl Read) -> Result<Header> {
    let magic: [u8; 8] = read_exact(input)?;
    if &magic != MAGIC {
        return Err(ProjectError::NotAHaniFile);
    }

    this_version(read_u16(input)?, CONTAINER_VERSION)?;
    this_version(read_u16(input)?, FIELD_VERSION)?;

    // The check this format exists to make. See the module documentation: a
    // mismatch here is not a load error, it is a sculpt made of misread numbers.
    let brick_dim = read_u32(input)?;
    if brick_dim as usize != BRICK_DIM {
        return Err(ProjectError::LatticeMismatch {
            field: "brick size",
            found: brick_dim as f64,
            expected: BRICK_DIM as f64,
        });
    }
    let narrow_band = read_f32(input)?;
    if narrow_band != NARROW_BAND {
        return Err(ProjectError::LatticeMismatch {
            field: "narrow band",
            found: narrow_band as f64,
            expected: NARROW_BAND as f64,
        });
    }

    // A size of nothing, below nothing, or too small to be a normal float
    // (every place in the lattice divides by it).
    let voxel_size = read_f32(input)?;
    if !voxel_size.is_normal() || voxel_size < 0.0 {
        return Err(ProjectError::NonFiniteValue);
    }

    Ok(Header { voxel_size, view: read_view(input)? })
}

/// Read the flat preorder node table, and the index of the active row.
///
/// **Cycles are unrepresentable here rather than merely detected**, and that is
/// the whole reason for this encoding. A row's position in the tree is
/// `(preorder index, depth)` and nothing else: there is no parent pointer to
/// point at a descendant, no traversal, no `visited` set and no recursion, so a
/// crafted file has no lever that could make this loop run twice over one row.
/// Whatever the depth column holds, the result is a forest. That is what keeps
/// the mutation fuzz below meaningful without a recursive parser for it to
/// overflow.
///
/// Validating the tree is therefore a fold over one `u8`. The whole of it is
/// the clamp
/// `depth[i] = min(depth[i], depth[i - 1] + 1, depth[i - 1] if i-1 is a body,
/// MAX_DEPTH - 1)`, which is **closed over the invariant** -- a clamped depth
/// column is still a valid forest -- so the tree needs no error variant at all
/// and the whole folder feature adds exactly ONE refusal (`kind`) in front of
/// the brick stream. `[0, 1, 7, 8, 9]` over folder, folder, body, body, body
/// repairs to `[0, 1, 2, 2, 2]`; the all-folder version of the same file
/// repairs to `[0, 1, 2, 3, 4]`.
///
/// A crafted file's only levers are `node_count`, bounded before the allocation
/// it decides; `kind`, a set membership test; and `depth`, above.
fn read_node_table(input: &mut impl Read, progress: &mut Progress) -> Result<(Vec<Row>, usize)> {
    let node_count = read_u32(input)?;
    if node_count == 0 || node_count as usize > MAX_NODES {
        return Err(ProjectError::NodeCount { found: node_count, limit: MAX_NODES as u32 });
    }
    let active_index = read_u32(input)?;

    // Bounded above, so this allocation is at most MAX_NODES records however
    // hostile the file: the table is read and validated whole before one brick
    // is allocated.
    let mut rows: Vec<Row> = Vec::with_capacity(node_count as usize);
    let mut bodies = 0usize;
    for index in 0..node_count as usize {
        let id = read_u32(input)?;
        // Zero is "no node" and `u32::MAX` would overflow the `max(id) + 1`
        // that reconstitutes the next id; a duplicate aliases both the mesh
        // pool's key and the routing of an undo entry.
        if id == 0 || id == u32::MAX {
            return Err(ProjectError::ReservedNodeId { found: id });
        }
        if rows.iter().any(|row| row.meta.id.0 == id) {
            return Err(ProjectError::DuplicateNodeId { found: id });
        }

        let flags = read_u16(input)?;
        if flags & RESERVED_FLAGS != 0 {
            return Err(ProjectError::ReservedFlags { found: flags });
        }

        let kind = read_exact::<1>(input)?[0];
        if kind != KIND_BODY && kind != KIND_FOLDER {
            return Err(ProjectError::UnknownNodeKind(kind));
        }
        let is_body = kind == KIND_BODY;

        // The fold. Repaired rather than refused, because a clamped depth is
        // still a valid forest and a row drawn at the wrong indent is not a
        // reason to lose the sculpt beside it.
        let found = read_exact::<1>(input)?[0];
        let ceiling = match rows.last() {
            None => 0,
            // A body is never a parent, so a row below one can be its sibling
            // at most.
            Some(above) if above.is_body => above.meta.depth,
            Some(above) => (above.meta.depth + 1).min(MAX_DEPTH - 1),
        };
        let depth = found.min(ceiling);
        if depth != found {
            progress.repairs += 1;
        }

        let name = read_name(input, index, progress)?;

        // The count is kept rather than derived, so that the two checks that
        // need it -- the body cap and the "no bodies at all" refusal -- read
        // the same way.
        if is_body {
            bodies += 1;
            if bodies > MAX_BODIES {
                return Err(ProjectError::TooManyBodies { found: bodies, limit: MAX_BODIES });
            }
        }

        let mut collapsed = flags & FLAG_COLLAPSED != 0;
        if collapsed && is_body {
            // Repaired, not refused: it decides only whether a triangle is
            // drawn beside a row.
            collapsed = false;
            progress.repairs += 1;
        }

        rows.push(Row {
            meta: NodeMeta {
                id: NodeId(id),
                depth,
                name,
                visible: flags & FLAG_VISIBLE != 0,
                collapsed,
            },
            is_body,
        });
        progress.nodes += 1;
    }

    // A table of folders and nothing else parses perfectly, consumes exactly
    // the right number of bytes, and leaves a document with no body for
    // `active` to name -- so the first thing that touches the active body
    // panics on a file that loaded without complaint. The mutation fuzz cannot
    // catch it either: its band assertion loops over zero bodies and passes.
    if bodies == 0 {
        return Err(ProjectError::NoBodies);
    }

    // Moved to the first BODY row rather than to row 0, because row 0 may be a
    // folder once folders exist.
    let active = match rows.get(active_index as usize) {
        Some(row) if row.is_body => active_index as usize,
        _ => {
            progress.repairs += 1;
            rows.iter().position(|row| row.is_body).expect("a table with no bodies was refused")
        }
    };
    Ok((rows, active))
}

/// One name field, repaired rather than refused.
///
/// A name decides only what a row is called, so a file whose geometry is intact
/// and whose name field is rubbish should open and show the sculpt under a
/// default name -- exactly as a NaN camera does.
fn read_name(input: &mut impl Read, index: usize, progress: &mut Progress) -> Result<String> {
    let field: [u8; MAX_NAME_BYTES] = read_exact(input)?;
    // Up to the first NUL, or the whole field when there is none. A full
    // thirty-two byte name has no terminator and has to round-trip.
    let end = field.iter().position(|byte| *byte == 0).unwrap_or(MAX_NAME_BYTES);
    match std::str::from_utf8(&field[..end]) {
        Ok(name) if !name.is_empty() => Ok(name.to_string()),
        _ => {
            progress.repairs += 1;
            Ok(format!("Body {}", index + 1))
        }
    }
}

/// Read a sculpt, recording how far the read got in `progress`.
///
/// `progress` is written as the read proceeds and is left holding whatever was
/// reached when this returns, error or not: that is the whole point of it, so
/// it must not be reset or rolled back on the way out.
pub(crate) fn read_reporting(
    input: &mut impl Read,
    progress: &mut Progress,
) -> Result<(Document, ProjectState)> {
    read_within(&mut Source { input, left: None }, progress, &mut Charge::document())
}

/// [`read_reporting`] under the ceiling `charge` holds, which a test sets
/// lower than six gibibytes for the reason [`refuse_bytes`] takes a limit,
/// and leaves holding what was charged, which a test compares with what the
/// writer charged.
fn read_within(
    input: &mut Source<'_, impl Read>,
    progress: &mut Progress,
    charge: &mut Charge,
) -> Result<(Document, ProjectState)> {
    let header = read_header(input)?;
    let mut state = ProjectState { view: header.view, ..ProjectState::default() };

    let (rows, active) = read_node_table(input, progress)?;

    // The brick streams, one per BODY row, consecutive and in table order. A
    // folder declares no stream at all, which is what `kind` is for and why it
    // is refused rather than repaired: a wrong `kind` would misalign every
    // stream after it.
    //
    // `charge` is the running total of memory, which the masks and the
    // sections after the bodies ride in, and the one bound there is on what
    // the file holds.
    let mut loaded: Vec<(NodeMeta, Option<Volume>)> = Vec::with_capacity(rows.len());
    for row in rows {
        if !row.is_body {
            loaded.push((row.meta, None));
            continue;
        }
        let count = read_u64(input)?;
        // The claim, at the least so many bricks can cost, against what the
        // DOCUMENT has left, before this body's bricks are touched. A
        // per-body check would let sixty-four bodies ask for sixty-four
        // times the ceiling.
        //
        // It cannot be a *sum of every count up front*: the counts are
        // interleaved with the streams they describe and the reader never
        // seeks, so a file whose first body alone is legal necessarily gets
        // that body read before the second count is even visible. The claim
        // allocates nothing by itself, and each brick is charged what it
        // costs as it arrives.
        input.could_hold(count, LEAST_FIELD_BRICK)?;
        charge.could_hold(BrickOf::Field, count).map_err(|over| over.at(Charged::Bodies))?;
        let mut volume = read_bricks(input, count, header.voxel_size, charge, progress)?;
        // This body's mask, immediately after its bricks and before the next
        // body's count.
        let mut mask = MaskField::default();
        read_mask(input, &mut mask, charge)?;
        volume.replace_mask(mask);
        loaded.push((row.meta, Some(volume)));
    }

    let mut doc = Document::from_table(header.voxel_size, loaded, active);
    // The sections, by the one table there is. See `project/sections.rs`.
    // They carry on the same charge: a packed paint brick may be 23 bytes
    // here and 131,072 in memory (issue 529).
    sections::read(input, &mut doc, &mut state, charge)?;
    // Nothing has been meshed yet, and the renderer holds whatever the previous
    // model left. Marking everything dirty is what makes the load visible.
    doc.mark_everything_dirty();
    Ok((doc, state))
}

/// One body's brick stream, into a volume of its own.
fn read_bricks(
    input: &mut Source<'_, impl Read>,
    count: u64,
    voxel_size: f32,
    charge: &mut Charge,
    progress: &mut Progress,
) -> Result<Volume> {
    let mut volume = Volume::new(voxel_size);
    volume.expect_bricks(input.room_for(count));
    let mut scratch = Vec::new();
    for _ in 0..count {
        // Counted here rather than after the insert, so that a file whose very
        // first brick is corrupt still reports the geometry as reached. See
        // `Progress::bricks`.
        progress.bricks += 1;
        let coord = read_brick_coord(input)?;

        let [tag] = read_exact(input)?;
        let kind = Kind::of(tag).ok_or(ProjectError::UnknownBrickTag(tag))?;
        // Charged before the array is allocated rather than after it is
        // inserted, so the ceiling bounds what this build asks the allocator
        // for and not merely what it ends up holding.
        charge
            .bricks(BrickOf::Field, kind != Kind::Uniform, 1)
            .map_err(|over| over.at(Charged::Bodies))?;
        let brick: Brick = read_stored(kind, input, &mut scratch, checked_distance)?;
        volume.insert_brick(coord, brick);
    }
    Ok(volume)
}

/// Twelve bytes of little-endian coordinate, bounded to what the lattice can
/// represent.
///
/// Shared by the field and mask streams rather than written twice, because the
/// bound is a property of [`BrickCoord::origin`]'s arithmetic and not of what
/// the brick holds: a mask brick past it overflows the same multiply into the
/// same wrapped coordinate.
fn read_brick_coord(input: &mut impl Read) -> Result<BrickCoord> {
    let coord = BrickCoord(IVec3::new(
        i32::from_le_bytes(read_exact::<4>(input)?),
        i32::from_le_bytes(read_exact::<4>(input)?),
        i32::from_le_bytes(read_exact::<4>(input)?),
    ));
    if !coord.within_reach() {
        return Err(ProjectError::BrickOutOfRange {
            found: coord.0.to_array(),
            limit: BrickCoord::REACH,
        });
    }
    Ok(coord)
}

/// One body's mask stream, into the mask of the volume that was just read.
///
/// **`mask_count` is not bounded by the body's own brick count**, and a
/// previous revision of the design said it was -- which would have made this
/// build write files it then refuses. A mask value in empty space is exactly
/// what stops Draw growing material there, and masking the gap between two
/// fingers is a supported thing to do, so a real document can hold more mask
/// bricks than field bricks. What bounds it instead is the running document
/// byte total, charged here at the *cheapest* a record can be -- a uniform
/// brick, no array -- before one allocation is made, and then at what each
/// record actually costs as it arrives.
fn read_mask(
    input: &mut Source<'_, impl Read>,
    mask: &mut MaskField,
    charge: &mut Charge,
) -> Result<()> {
    let flags = read_exact::<1>(input)?[0];
    if flags & RESERVED_MASK_FLAGS != 0 {
        return Err(ProjectError::ReservedMaskFlags { found: flags });
    }
    mask.set_inverted(flags & MASK_FLAG_INVERTED != 0);

    let count = read_u64(input)?;
    // The claim, at its floor, before anything is read from it: a count of a
    // billion is refused here rather than after a billion map insertions.
    // Not charged, because the floor is a prediction about records that have
    // not arrived and each one is charged what it really costs below.
    input.could_hold(count, LEAST_MASK_BRICK)?;
    charge.could_hold(BrickOf::Mask, count).map_err(|over| over.at(Charged::Bodies))?;
    let mut scratch = Vec::new();
    let mut bricks = FxHashMap::with_capacity_and_hasher(input.room_for(count), FxBuildHasher);

    for _ in 0..count {
        let coord = read_brick_coord(input)?;
        let [tag] = read_exact(input)?;
        let kind = Kind::of(tag).ok_or(ProjectError::UnknownMaskTag(tag))?;
        charge
            .bricks(BrickOf::Mask, kind != Kind::Uniform, 1)
            .map_err(|over| over.at(Charged::Bodies))?;
        // Every byte in 0..=255 is a legal protection value, so unlike a
        // distance there is nothing here to refuse or repair.
        let brick: MaskBrick = read_stored(kind, input, &mut scratch, Result::Ok)?;
        bricks.insert(coord, brick);
    }
    // Made whole of its map, as a grid made elsewhere is: put in one at a time
    // each brick would be noted as written too.
    *mask = mask.successor(bricks);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::NodeId;
    use crate::brick::{BRICK_VOXELS, Packs, Stored};
    use crate::brush::{Brush, BrushDirection, BrushKind, BrushScratch, Stamp};
    use crate::testing::{Noise, assert_same_bytes, solid_bricks};

    /// Bytes a dense brick occupies in memory, and the most it does in the file.
    const BRICK_BYTES: usize = BRICK_VOXELS * 4;

    /// The bricks' refusal for a claim of `count` of them over `charged` bytes
    /// charged already: at the bodies, at the least they can cost.
    #[track_caller]
    fn assert_claim_refused(read: Result<(Document, ProjectState)>, charged: u64, count: u64) {
        match read {
            Err(ProjectError::TooMuchData { at: Charged::Bodies, bytes, limit }) => {
                let least = count.saturating_mul(BrickOf::Field.bytes(false));
                assert_eq!(bytes, charged.saturating_add(least));
                assert_eq!(limit, MAX_DOCUMENT_BYTES);
            }
            Ok(_) => panic!("a claim of {count} bricks was accepted"),
            Err(other) => panic!("expected the ceiling's refusal, got {other:?}"),
        }
    }

    fn sculpted() -> Volume {
        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::ZERO, 20.0);
        let mut scratch = BrushScratch::new();
        let brush = Brush { kind: BrushKind::Draw, radius: 6.0, strength: 0.7, ..Brush::default() };
        for at in [Vec3::new(20.0, 0.0, 0.0), Vec3::new(0.0, 20.0, 0.0), Vec3::new(0.0, 0.0, -20.0)]
        {
            let normal = volume.gradient_world(at);
            brush.apply(&mut volume, &Stamp::new(at, normal, BrushDirection::Add), &mut scratch);
        }
        volume
    }

    /// The sculpt every test below saves, as the one-body document the format
    /// actually takes.
    fn sculpted_doc() -> Document {
        Document::from_volume(sculpted())
    }

    /// A ball as a one-body document, for the tests that only need some bricks
    /// to corrupt.
    fn ball(voxel_size: f32, radius: f32) -> Document {
        let mut volume = Volume::new(voxel_size);
        volume.seed_sphere(Vec3::ZERO, radius);
        Document::from_volume(volume)
    }

    /// Bytes an unmasked body's mask stream takes: its flags and a count of
    /// none.
    const EMPTY_MASK_BYTES: usize = 1 + 8;

    /// Where the final brick's last distance value starts.
    ///
    /// **Single body, unmasked, folder free and with no section**, like
    /// [`first_brick_at`]: it assumes the file ends with one body's last brick
    /// and that body's empty mask stream. Add a second body to a fixture that
    /// uses this and it aims into that body rather than the first, silently.
    fn last_distance_at(bytes: &[u8]) -> usize {
        bytes.len() - EMPTY_MASK_BYTES - 4
    }

    /// Where the first brick's coordinate starts, found by measuring an empty
    /// document rather than by counting field widths.
    ///
    /// **This is why the node record is a fixed forty bytes.** The measurement
    /// self-adjusts for anything that grows the header *before* the brick
    /// stream -- the node table did, and not one offset here had to move -- but
    /// it cannot adjust for a record whose length depends on a name.
    ///
    /// **Single body and folder free.** It measures a one-body document, so the
    /// answer is where the FIRST body's stream begins. A future test that adds
    /// a folder or a second body to the shared fixture gets a silently wrong
    /// offset and a passing assertion, not a failure. What follows the bricks
    /// of an empty document is its empty mask stream and no section, which is
    /// taken off.
    fn first_brick_at() -> usize {
        let mut empty = Vec::new();
        write(&mut empty, &Document::new(0.5), &ProjectState::default()).expect("write failed");
        empty.len() - EMPTY_MASK_BYTES
    }

    /// Where the node table begins: the whole of the header before it.
    ///
    /// Asserted against the writer in
    /// [`the_header_is_sixty_bytes_and_the_node_table_follows_it`].
    const NODE_TABLE_AT: usize = 60;

    /// Where one node record begins.
    fn record_at(index: usize) -> usize {
        NODE_TABLE_AT + 4 + 4 + index * NODE_RECORD_BYTES
    }

    /// Returns a whole [`Document`], because that is what the reader answers
    /// with.
    fn round_trip(doc: &Document, state: &ProjectState) -> (Document, ProjectState) {
        let mut bytes = Vec::new();
        write(&mut bytes, doc, state).expect("write failed");
        read(&mut bytes.as_slice()).expect("read failed")
    }

    /// The property that matters: what comes back is the same sculpt, not
    /// something that merely looks like it.
    #[test]
    fn a_sculpted_model_survives_a_round_trip_value_for_value() {
        let doc = sculpted_doc();
        let volume = doc.active_volume();
        let (loaded, _) = round_trip(&doc, &ProjectState::default());

        assert_eq!(loaded.voxel_size(), volume.voxel_size());

        let loaded = loaded.active_volume();
        let mut original: Vec<BrickCoord> = volume.brick_coords().collect();
        let mut returned: Vec<BrickCoord> = loaded.brick_coords().collect();
        original.sort_unstable();
        returned.sort_unstable();
        assert_eq!(original, returned, "the set of bricks changed");
        assert!(!original.is_empty());

        for coord in original {
            let before = volume.brick(coord).expect("listed");
            let after = loaded.brick(coord).expect("listed");
            match (before, after) {
                (Brick::Uniform(a), Brick::Uniform(b)) => assert_eq!(a, b, "at {coord:?}"),
                (Brick::Dense(a), Brick::Dense(b)) => {
                    assert_eq!(a.as_slice(), b.as_slice(), "at {coord:?}")
                }
                _ => panic!("brick at {coord:?} changed kind across the round trip"),
            }
        }
    }

    /// Writing twice must give the same bytes, or a round trip test can only
    /// compare semantics and a file diff means nothing.
    #[test]
    fn writing_the_same_volume_twice_gives_identical_bytes() {
        let doc = sculpted_doc();
        let state = ProjectState::default();
        let mut first = Vec::new();
        let mut second = Vec::new();
        write(&mut first, &doc, &state).unwrap();
        write(&mut second, &doc, &state).unwrap();
        assert_same_bytes(&first, &second, "two writes of one volume");
    }

    #[test]
    fn the_session_settings_come_back_too() {
        let state = ProjectState {
            view: View {
                camera_target: Vec3::new(1.0, -2.0, 3.5),
                camera_distance: 42.0,
                camera_yaw: 0.75,
                camera_pitch: -0.25,
                camera_roll: 0.1,
                brush_radius: 4.25,
                brush_strength: 0.33,
            },
            ..ProjectState::default()
        };
        let (_, loaded) = round_trip(&sculpted_doc(), &state);
        assert_eq!(loaded, state);
    }

    /// A reloaded model has to be ready to mesh, or it loads into an empty
    /// screen and looks like a failure.
    #[test]
    fn everything_is_marked_dirty_so_the_load_is_visible() {
        let (mut loaded, _) = round_trip(&sculpted_doc(), &ProjectState::default());
        let mut dirty: Vec<(NodeId, BrickCoord)> = Vec::new();
        loaded.take_dirty(&mut dirty);
        assert!(!dirty.is_empty(), "a freshly loaded model had nothing to mesh");
    }

    /// The check this whole format exists to make. A file written at a
    /// different lattice is not a load error, it is a plausible looking sculpt
    /// made of misread numbers, so it must be refused rather than accepted.
    #[test]
    fn a_file_written_at_a_different_lattice_is_refused() {
        let mut bytes = Vec::new();
        write(&mut bytes, &sculpted_doc(), &ProjectState::default()).unwrap();

        // The brick size sits after the magic and the two versions.
        let offset = MAGIC.len() + 2 + 2;
        let mut tampered = bytes.clone();
        tampered[offset..offset + 4].copy_from_slice(&(BRICK_DIM as u32 + 1).to_le_bytes());
        assert!(
            matches!(
                read(&mut tampered.as_slice()),
                Err(ProjectError::LatticeMismatch { field: "brick size", .. })
            ),
            "a different brick size was accepted"
        );

        let mut tampered = bytes.clone();
        let band = offset + 4;
        tampered[band..band + 4].copy_from_slice(&(NARROW_BAND + 1.0).to_le_bytes());
        assert!(
            matches!(
                read(&mut tampered.as_slice()),
                Err(ProjectError::LatticeMismatch { field: "narrow band", .. })
            ),
            "a different narrow band was accepted"
        );
    }

    #[test]
    fn something_that_is_not_a_project_is_refused_immediately() {
        assert!(matches!(
            read(&mut b"not a sculpt at all".as_slice()),
            Err(ProjectError::NotAHaniFile)
        ));
        // An STL, which is the file most likely to be opened here by mistake.
        let mut stl = vec![0u8; 84];
        stl[0..5].copy_from_slice(b"solid");
        assert!(matches!(read(&mut stl.as_slice()), Err(ProjectError::NotAHaniFile)));
    }

    /// Exactly one container version and one field version are read. A file
    /// made by an older build is refused by its number, before anything after
    /// the number is read, and so is one made by a newer build; a field
    /// encoding other than this build's is refused with both numbers named.
    #[test]
    fn a_file_of_any_other_version_is_refused_by_its_number() {
        let mut bytes = Vec::new();
        write(&mut bytes, &sculpted_doc(), &ProjectState::default()).unwrap();
        let at = MAGIC.len();
        assert_eq!(u16::from_le_bytes([bytes[at], bytes[at + 1]]), CONTAINER_VERSION);
        assert_eq!(u16::from_le_bytes([bytes[at + 2], bytes[at + 3]]), FIELD_VERSION);

        for found in [0, 1, CONTAINER_VERSION - 1] {
            let mut older = bytes.clone();
            older[at..at + 2].copy_from_slice(&found.to_le_bytes());
            match read(&mut older.as_slice()) {
                Err(ProjectError::OlderFile { found: got, wanted }) => {
                    assert_eq!((got, wanted), (found, CONTAINER_VERSION));
                }
                Ok(_) => panic!("a container {found} file was read"),
                Err(other) => panic!("container {found}: expected an older file, got {other:?}"),
            }
            // Refused by the number alone: nothing after it is needed.
            let cut = &older[..at + 2];
            assert!(
                matches!(read(&mut &cut[..]), Err(ProjectError::OlderFile { .. })),
                "container {found}: refused for something after the number"
            );
        }

        for found in [CONTAINER_VERSION + 1, u16::MAX] {
            let mut newer = bytes.clone();
            newer[at..at + 2].copy_from_slice(&found.to_le_bytes());
            match read(&mut newer.as_slice()) {
                Err(ProjectError::NewerFile { found: got, wanted }) => {
                    assert_eq!((got, wanted), (found, CONTAINER_VERSION));
                }
                Ok(_) => panic!("a container {found} file was read"),
                Err(other) => panic!("container {found}: expected a newer file, got {other:?}"),
            }
        }

        for found in [0, FIELD_VERSION - 1, FIELD_VERSION + 1] {
            let mut other_field = bytes.clone();
            other_field[at + 2..at + 4].copy_from_slice(&found.to_le_bytes());
            match read(&mut other_field.as_slice()) {
                Err(ProjectError::OlderFile { found: got, wanted }) if found < wanted => {
                    assert_eq!((got, wanted), (found, FIELD_VERSION));
                }
                Err(ProjectError::NewerFile { found: got, wanted }) if found > wanted => {
                    assert_eq!((got, wanted), (found, FIELD_VERSION));
                }
                Ok(_) => panic!("a field {found} file was read"),
                Err(other) => panic!("field {found}: expected a refusal by age, got {other:?}"),
            }
        }
    }

    /// A partial write or a partial download must not load as a smaller sculpt.
    #[test]
    fn a_truncated_file_is_refused_rather_than_loaded_short() {
        let mut bytes = Vec::new();
        write(&mut bytes, &sculpted_doc(), &ProjectState::default()).unwrap();

        for fraction in [0.2, 0.5, 0.9, 0.999] {
            let cut = (bytes.len() as f64 * fraction) as usize;
            let result = read(&mut bytes[..cut].as_ref());
            assert!(result.is_err(), "a file cut to {fraction} of its length loaded anyway");
        }
    }

    /// The header is the only thing standing between a corrupt count and an
    /// allocation the machine cannot serve.
    #[test]
    fn an_absurd_brick_count_is_refused_before_anything_is_read() {
        let mut bytes = Vec::new();
        write(&mut bytes, &sculpted_doc(), &ProjectState::default()).unwrap();

        let count_at = first_brick_at() - 8;

        let mut absurd = bytes.clone();
        absurd[count_at..count_at + 8].copy_from_slice(&u64::MAX.to_le_bytes());
        assert_claim_refused(read(&mut absurd.as_slice()), 0, u64::MAX);
    }

    #[test]
    fn a_non_finite_distance_is_refused() {
        let mut bytes = Vec::new();
        write(&mut bytes, &ball(0.5, 10.0), &ProjectState::default()).unwrap();

        // Poison the final brick's last value, which sits just before the
        // body's mask stream rather than at the end of the file.
        let at = last_distance_at(&bytes);
        bytes[at..at + 4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(matches!(read(&mut bytes.as_slice()), Err(ProjectError::NonFiniteValue)));
    }

    /// A voxel size that is no size is refused in the header: none, below
    /// none, too small to be a normal float, or not a number at all.
    #[test]
    fn a_voxel_size_that_is_no_size_is_refused() {
        let mut valid = Vec::new();
        write(&mut valid, &ball(0.5, 10.0), &ProjectState::default()).unwrap();
        for size in [0.0, -0.0, -1.0, f32::from_bits(1), f32::MIN_POSITIVE / 2.0, f32::NAN] {
            let mut bytes = valid.clone();
            bytes[20..24].copy_from_slice(&size.to_le_bytes());
            assert!(
                matches!(read(&mut bytes.as_slice()), Err(ProjectError::NonFiniteValue)),
                "a voxel size of {size:e} was not refused"
            );
        }
        // And the smallest that is one is read.
        let mut bytes = valid;
        bytes[20..24].copy_from_slice(&f32::MIN_POSITIVE.to_le_bytes());
        assert!(read(&mut bytes.as_slice()).is_ok(), "the smallest normal voxel size was refused");
    }

    #[test]
    fn an_unknown_brick_kind_is_refused() {
        let mut bytes = Vec::new();
        write(&mut bytes, &ball(0.5, 10.0), &ProjectState::default()).unwrap();

        // First brick's tag: past the header, past the count, past the coord.
        let tag_at = first_brick_at() + 12;
        bytes[tag_at] = 99;
        assert!(matches!(read(&mut bytes.as_slice()), Err(ProjectError::UnknownBrickTag(99))));
    }

    /// Empty and solid space cost one value per brick in memory, and the file
    /// must not undo that by writing them out in full; and a dense brick costs
    /// what undo history would pay for it, which is less than its voxels.
    ///
    /// Asserted as the exact size the encoding implies rather than as a ratio.
    /// A ratio depends on how much of the model happens to straddle the surface
    /// -- the first version of this test used one and failed on a sphere whose
    /// bricks were nearly all boundary bricks, which said nothing about the
    /// encoding at all.
    #[test]
    fn a_uniform_brick_costs_seventeen_bytes_and_a_dense_one_what_undo_holds() {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::ZERO, 60.0);
        let stats = volume.stats();
        assert!(stats.uniform_bricks > 0, "this model has no uniform bricks to test with");
        assert!(stats.dense_bricks > 0, "this model has no dense bricks to test with");

        let mut bytes = Vec::new();
        let doc = Document::from_volume(volume);
        write(&mut bytes, &doc, &ProjectState::default()).unwrap();

        // An empty volume is exactly the header plus the brick count, which is
        // how the fixed part is measured rather than counted by hand.
        let mut empty = Vec::new();
        write(&mut empty, &Document::new(1.0), &ProjectState::default()).unwrap();

        // Per brick: twelve bytes of coordinate, one tag byte, then either one
        // value or the brick packed.
        const PER_BRICK: usize = 12 + 1;
        let volume = doc.active_volume();
        let packed: usize = volume
            .brick_coords()
            .filter_map(|coord| volume.brick(coord))
            .map(|brick| Stored::of(brick).heap_bytes())
            .sum();
        let expected = empty.len()
            + stats.uniform_bricks * (PER_BRICK + 4)
            + stats.dense_bricks * PER_BRICK
            + packed;
        assert_eq!(
            bytes.len(),
            expected,
            "{} uniform and {} dense bricks should come to exactly {expected} bytes",
            stats.uniform_bricks,
            stats.dense_bricks
        );

        // And the saving is real: a ball's shell packs to well under a third.
        assert!(packed * 3 < stats.dense_bricks * BRICK_BYTES, "{packed} bytes packed");
    }

    #[test]
    fn an_empty_volume_round_trips_as_an_empty_volume() {
        let (loaded, _) = round_trip(&Document::new(0.25), &ProjectState::default());
        assert_eq!(loaded.voxel_size(), 0.25);
        assert_eq!(loaded.active_volume().brick_coords().count(), 0);
    }

    /// What one fuzz run reached, counted rather than inferred from which error
    /// came back.
    ///
    /// **Counted is the whole point.** The control used to match four error
    /// variants said to be raisable "only from inside the brick loop", and one
    /// of them was not: `NonFiniteValue` is also how a corrupt `voxel_size` at
    /// byte 20 is refused, forty-three bytes before the brick count, so mutants
    /// stopped at the header were counted as having reached the geometry.
    #[derive(Debug, Default)]
    struct FuzzReach {
        tried: usize,
        /// Mutants that got at least one node record out of the table.
        table: usize,
        /// Mutants that started at least one brick.
        bricks: usize,
        /// Mutants that loaded whole.
        loaded: usize,
    }

    /// Mutate one corpus 1800 ways and demand an answer for every one of them.
    ///
    /// Three strategies, 600 runs each, seeded from the strategy and the run so
    /// that a failure names a reproducible file. The property is that every
    /// input gets an answer and that whatever loads is a volume the rest of the
    /// application can use -- finite everywhere and inside the narrow band,
    /// because a value outside it means a brick that meshes into nothing or
    /// into a surface where there is none.
    ///
    /// **This is shared between two corpora and the sharing is the point.** The
    /// four-megabyte sculpt cannot reach the node table in any meaningful
    /// fraction of its mutants -- the table is 4.8e-5 of it -- so "the fuzz
    /// still passes" would say nothing at all about the folder reader. The
    /// small tree corpus is the one that aims there. Same strategies, same
    /// `Noise`, same assertions; only the file differs.
    fn fuzz_the_reader(valid: &[u8]) -> FuzzReach {
        let mut reach = FuzzReach::default();

        for strategy in 0..3 {
            for run in 0..600u64 {
                let seed = (strategy as u64) << 32 | run | 1;
                let mut noise = Noise::seeded(seed);
                let mut bytes = valid.to_vec();

                match strategy {
                    // Flipped bits anywhere, header included.
                    0 => {
                        for _ in 0..1 + noise.below(8) {
                            let at = noise.below(bytes.len());
                            bytes[at] ^= 1 << noise.below(8);
                        }
                    }
                    // Cut short at an arbitrary point rather than at one of
                    // the four fractions the targeted test uses. This is what
                    // a save interrupted by a crash leaves behind.
                    1 => {
                        let keep = noise.below(bytes.len());
                        bytes.truncate(keep);
                    }
                    // A run of the body replaced wholesale, which is what a
                    // partial sync or a bad sector looks like.
                    _ => {
                        let at = noise.below(bytes.len());
                        let run = noise.below(256).min(bytes.len() - at);
                        for slot in &mut bytes[at..at + run] {
                            *slot = noise.byte();
                        }
                    }
                }

                reach.tried += 1;
                let mut progress = Progress::default();
                let outcome = read_reporting(&mut bytes.as_slice(), &mut progress);
                if progress.nodes > 0 {
                    reach.table += 1;
                }
                if progress.bricks > 0 {
                    reach.bricks += 1;
                }
                let Ok((doc, _)) = outcome else {
                    continue;
                };
                reach.loaded += 1;

                // Every body, not only the active one: a folder-bearing corpus
                // has bodies the active row is not, and a corrupt brick in one
                // of those is exactly what this is looking for.
                for (id, volume) in doc.bodies() {
                    assert!(
                        volume.voxel_size() > 0.0,
                        "seed {seed}: a non positive voxel size loaded"
                    );
                    // Every byte of a mask record is a legal protection value,
                    // so there is no band to check there -- but the COORDINATE
                    // is exactly as dangerous as a field brick's. `origin`
                    // multiplies by BRICK_DIM, so one the reader let through
                    // wraps: a panic in this build, and in a release one a
                    // mask that lands somewhere else in the model.
                    for coord in volume.mask().brick_coords() {
                        let _ = coord.origin();
                    }
                    for coord in volume.brick_coords().collect::<Vec<_>>() {
                        let origin = coord.origin();
                        for offset in [IVec3::ZERO, IVec3::splat(BRICK_DIM as i32 - 1)] {
                            let value = volume.sample_voxel(origin + offset);
                            assert!(
                                value.is_finite() && (INSIDE..=OUTSIDE).contains(&value),
                                "seed {seed}: {id:?} brick {coord:?} loaded {value}, which is \
                                 outside the band"
                            );
                        }
                    }
                }
            }
        }
        reach
    }

    /// Three bodies of four uniform bricks each inside two nested folders, one
    /// of them carrying a mask.
    ///
    /// **The corpus that can actually reach the node table.** The bodies are
    /// `Uniform(INSIDE)` bricks rather than a sphere because the point is the
    /// table, and seventeen bytes a brick is what keeps the table's share of
    /// the file high enough for the mutants to land in it.
    ///
    /// **The mask here is uniform tiles only, and deliberately.** One dense
    /// mask brick is 32,768 bytes, which would take this corpus from hundreds
    /// of bytes to tens of kilobytes and stop it aiming at the table at all --
    /// which is the whole reason it exists. The dense mask tag is fuzzed by
    /// the four-megabyte sculpt below, where 32 KB is nothing.
    fn a_small_tree() -> Document {
        let mut doc = Document::from_volume(uniform_bricks(0));
        let first = doc.active();
        let second = doc.add_body("Body 2", uniform_bricks(8));
        let third = doc.add_body("Body 3", uniform_bricks(16));

        // A tile per brick on one body, and an inverted polarity on another, so
        // that both halves of `mask_flags` and the uniform record are in front
        // of the mutants.
        let mask = doc.volume_mut(second).expect("a body has a volume").mask_mut_unrecorded();
        for step in 0..4 {
            let origin = BrickCoord::new(8 + step, 0, 0).origin();
            for x in 0..BRICK_DIM as i32 {
                for y in 0..BRICK_DIM as i32 {
                    for z in 0..BRICK_DIM as i32 {
                        mask.write(origin + IVec3::new(x, y, z), 160);
                    }
                }
            }
        }
        mask.collapse();
        doc.volume_mut(third)
            .expect("a body has a volume")
            .mask_mut_unrecorded()
            .set_inverted(true);

        let (inner, _) = doc.group(first, "Inner").expect("the inner group");
        doc.move_to_folder(second, Some(inner)).expect("the second body in");
        let (outer, _) = doc.group(inner, "Outer").expect("the outer group");
        doc.move_to_folder(third, Some(outer)).expect("the third body in");
        doc.set_collapsed(inner, true).expect("the collapse");
        doc
    }

    /// Four solid bricks in a row, starting at `from` along X.
    fn uniform_bricks(from: i32) -> Volume {
        let mut volume = Volume::new(0.5);
        for step in 0..4 {
            volume.insert_brick(BrickCoord::new(from + step, 0, 0), Brick::Uniform(INSIDE));
        }
        volume
    }

    /// **The corpus that aims at the node table**, which the large
    /// sculpt below structurally cannot.
    ///
    /// Measured on this build, from the counters and not from the error
    /// variants: of 1800 mutants, **1506** get at least one record out of the
    /// table, **1058** reach the brick loop and **162** load whole. The 294 that
    /// never reach a record are the header refusals -- the header is a tenth of
    /// the file's 579 bytes. The 448 that read a record and never reach a brick
    /// are the folder reader doing its job: a `kind` outside `{0, 1}`, a
    /// reserved flag bit, a duplicate id or a truncation inside the table, on a
    /// file where the table is 208 bytes of them.
    ///
    /// Both floors are the same ones the sculpt corpus is held to, deliberately
    /// unnudged: over a quarter reaching the geometry, and at least one loading.
    #[test]
    fn a_corrupted_folder_tree_is_answered_rather_than_survived() {
        let mut valid = Vec::new();
        write(&mut valid, &a_small_tree(), &ProjectState::default()).expect("write failed");
        // Pinned, because the whole argument for this corpus is its SIZE: the
        // day it grows to four megabytes it stops aiming at the table and
        // nothing else would say so.
        assert!(
            (400..700).contains(&valid.len()),
            "the small corpus is {} bytes, which is no longer small",
            valid.len()
        );

        let reach = fuzz_the_reader(&valid);
        eprintln!(
            "small tree, {} bytes: {} of {} mutants read a node record, {} reached the brick \
             loop, {} loaded whole",
            valid.len(),
            reach.table,
            reach.tried,
            reach.bricks,
            reach.loaded
        );
        assert!(
            reach.table > reach.tried / 4,
            "only {} of {} mutants got a record out of the table, so this is measuring the \
             header check and not the folder reader",
            reach.table,
            reach.tried
        );
        assert!(
            reach.bricks > reach.tried / 4,
            "only {} of {} corrupted trees got as far as the brick loop",
            reach.bricks,
            reach.tried
        );
        assert!(reach.loaded > 0, "not one corrupted tree loaded, so nothing was checked on load");
    }

    #[test]
    fn a_corrupted_project_is_answered_rather_than_survived() {
        // The targeted corruptions above each aim at one field. This aims at
        // nothing in particular, which is what an interrupted autosave, a
        // half synced file or a failing disk actually produce.
        //
        // The property is that every input gets an answer. A panic here is
        // worse than in the mesh readers: this runs on File > Open and on
        // File > Recover, so the file most likely to be corrupt is the crash
        // net a user is reaching for precisely because something already went
        // wrong.
        //
        // **Masked, since the mask stream ships.** The handoff's rule is that
        // anything parsing bytes from disk gets a mutation fuzz, and a corpus
        // with no mask stream in it would leave the two new refusals -- the
        // reserved flag bits and the unknown tag -- covered only by the
        // targeted tests. This is also the corpus that carries the dense
        // bricks, packed and whole, which would wreck the small tree.
        let mut valid = Vec::new();
        write(&mut valid, &masked_doc(), &ProjectState::default()).expect("write failed");

        let reach = fuzz_the_reader(&valid);

        // The control: without it a reader that refused everything at the
        // magic bytes would pass this file having parsed nothing.
        //
        // It counts mutants that reached the brick loop, not mutants that
        // loaded, and the difference is the point. The band check refuses
        // almost every corrupted brick -- one flipped exponent bit is enough
        // -- so counting only what loads measures how strict the validation
        // is rather than how far the reader got.
        //
        // Measured on this build, from the counters rather than from the error
        // variants: **1800 of 1800** mutants reach the brick loop, of which
        // **398** load whole. All 1800 is not a surprise once counted: the
        // header and the table are about a hundred of 739,672 bytes, so nearly
        // every mutation lands in the geometry. What loads is mostly what
        // landed in the mask, where every byte is a legal value and only a
        // run's length can be wrong, or changed a distance for another that
        // is in the band: a packed block's heads are a small part of it.
        //
        // **That is also exactly why this corpus says nothing about the node
        // table**, and why `a_corrupted_folder_tree_is_answered_rather_than_survived`
        // exists beside it.
        eprintln!(
            "sculpt, {} bytes: {} of {} corrupted projects read a node record, {} reached the \
             brick loop, {} loaded whole",
            valid.len(),
            reach.table,
            reach.tried,
            reach.bricks,
            reach.loaded
        );
        assert!(
            reach.bricks > reach.tried / 4,
            "only {} of {} corrupted projects got as far as the brick loop, so this is \
             measuring the header check and not the reader",
            reach.bricks,
            reach.tried
        );
        assert!(
            reach.loaded > 0,
            "not one corrupted project loaded, so nothing was checked on load"
        );
    }

    /// The overflow the fuzz above found, pinned as its own case so that a
    /// future change to the bound fails here with a clear name rather than
    /// somewhere inside two thousand random mutants.
    #[test]
    fn a_brick_placed_past_the_lattice_is_refused_rather_than_overflowing() {
        // `BrickCoord::origin` multiplies by BRICK_DIM, so a coordinate near
        // i32::MAX overflows: a panic in a debug build, and in a release one a
        // wrapped coordinate that puts the brick somewhere else in the model
        // with nothing reported. Nothing here writes such a file; a corrupt
        // one is what carries it.
        let mut bytes = Vec::new();
        write(&mut bytes, &sculpted_doc(), &ProjectState::default()).expect("write failed");

        let coord_at = first_brick_at();

        for offending in [i32::MAX, i32::MIN, BrickCoord::REACH + 1, -(BrickCoord::REACH + 1)] {
            let mut broken = bytes.clone();
            broken[coord_at..coord_at + 4].copy_from_slice(&offending.to_le_bytes());
            match read(&mut broken.as_slice()) {
                Err(ProjectError::BrickOutOfRange { found, limit }) => {
                    assert_eq!(found[0], offending);
                    assert_eq!(limit, BrickCoord::REACH);
                }
                Ok(_) => panic!("a brick at {offending} was accepted"),
                Err(other) => panic!("expected a range refusal for {offending}, got {other:?}"),
            }
        }

        // And the bound is not so tight that it refuses the edge it allows.
        let mut fine = bytes.clone();
        fine[coord_at..coord_at + 4].copy_from_slice(&BrickCoord::REACH.to_le_bytes());
        let (doc, _) = read(&mut fine.as_slice()).expect("the largest legal brick was refused");
        let coord = doc
            .active_volume()
            .brick_coords()
            .find(|coord| coord.0.x == BrickCoord::REACH)
            .expect("the brick did not survive the load");
        // The thing the bound is for: this is what overflowed.
        let _ = coord.max_voxel();
    }

    #[test]
    fn a_distance_outside_the_narrow_band_is_refused() {
        // Every writer here clamps into the band, so a value outside it did
        // not come from this build. It is refused rather than clamped: a file
        // that is provably corrupt should say so, not show something
        // plausible.
        let mut bytes = Vec::new();
        write(&mut bytes, &ball(0.5, 10.0), &ProjectState::default()).expect("write failed");

        for offending in [OUTSIDE * 2.0, INSIDE * 2.0, 1e30, -1e30] {
            let mut broken = bytes.clone();
            let at = last_distance_at(&broken);
            broken[at..at + 4].copy_from_slice(&offending.to_le_bytes());
            match read(&mut broken.as_slice()) {
                Err(ProjectError::OutsideTheBand { found }) => assert_eq!(found, offending),
                Ok(_) => panic!("a distance of {offending} was accepted"),
                Err(other) => panic!("expected a band refusal for {offending}, got {other:?}"),
            }
        }
    }

    /// Reference pictures and the floor come back with the sculpt, after the
    /// body's paint, and a document without them gains no bytes.
    #[test]
    fn references_and_the_floor_survive_a_round_trip_beside_paint() {
        use crate::reference::{Plane, Reference, References};
        let mut references = References { floor: true, ..References::default() };
        let mut side = Reference::new(
            "side.jpg".to_string(),
            std::sync::Arc::from(vec![0xff, 0xd8, 0xff, 1, 2, 3]),
            -30.0,
            80.0,
        );
        side.flipped = true;
        references.planes[Plane::Side.index()] = Some(side);
        let state = ProjectState { references, ..ProjectState::default() };
        let doc = painted_doc();
        let (read_doc, loaded) = round_trip(&doc, &state);
        assert_eq!(loaded, state);
        assert_same_paint(&doc, &read_doc, "beside references");

        let mut plain = Vec::new();
        write(&mut plain, &sculpted_doc(), &ProjectState::default()).expect("write failed");
        assert!(
            !plain.windows(8).any(|window| window == Section::References.tag()),
            "a document with no references wrote their section"
        );
    }

    /// A document with nothing for any section writes none: the file ends
    /// with its last body's mask stream, and reads back to the same bytes.
    #[test]
    fn a_document_with_nothing_for_any_section_ends_with_its_last_mask_stream() {
        let mut bytes = Vec::new();
        write(&mut bytes, &sculpted_doc(), &ProjectState::default()).expect("write failed");
        let (doc, state) = read(&mut bytes.as_slice()).expect("this build refused its own file");
        let mut again = Vec::new();
        write(&mut again, &doc, &state).expect("write failed");
        assert_same_bytes(&bytes, &again, "read and written again");
        assert_eq!(
            mask_stream_at(&bytes, 1) + EMPTY_MASK_BYTES,
            bytes.len(),
            "something follows the last mask stream of a document with no section"
        );
    }

    /// The reach the error variant cannot express, pinned as its own case.
    ///
    /// Both halves of this return `NonFiniteValue`. One is refused at byte 20
    /// of the header, before a single brick has been looked at; the other is
    /// refused in the last brick of the file. Anything that tries to tell them
    /// apart by matching on the variant gets the same answer for both, which
    /// is exactly the bug this test keeps out of the fuzz control.
    #[test]
    fn the_reader_says_how_far_it_got_because_the_error_variant_cannot() {
        let doc = sculpted_doc();
        let bricks = doc.active_volume().brick_coords().count() as u64;
        let mut valid = Vec::new();
        write(&mut valid, &doc, &ProjectState::default()).expect("write failed");

        // `voxel_size` sits after the magic, the two versions and the lattice
        // pair -- byte 20, forty bytes before the node table at 60.
        let voxel_size_at = MAGIC.len() + 2 + 2 + 4 + 4;
        assert_eq!(voxel_size_at, 20);
        let mut header_broken = valid.clone();
        header_broken[voxel_size_at..voxel_size_at + 4].copy_from_slice(&f32::NAN.to_le_bytes());
        let mut progress = Progress::default();
        assert!(matches!(
            read_reporting(&mut header_broken.as_slice(), &mut progress),
            Err(ProjectError::NonFiniteValue)
        ));
        assert_eq!(progress.bricks, 0, "a header refusal reported reaching the geometry");
        assert_eq!(progress.nodes, 0, "a header refusal reported reading a node table");

        let mut brick_broken = valid.clone();
        let at = last_distance_at(&brick_broken);
        brick_broken[at..at + 4].copy_from_slice(&f32::NAN.to_le_bytes());
        let mut progress = Progress::default();
        assert!(matches!(
            read_reporting(&mut brick_broken.as_slice(), &mut progress),
            Err(ProjectError::NonFiniteValue)
        ));
        assert_eq!(
            progress.bricks, bricks,
            "a refusal in the last brick did not report the whole geometry as reached"
        );
        assert_eq!(
            progress.nodes, 1,
            "the table was read whole before the geometry, so its rows are reached even when the \
             geometry is not"
        );

        // And a whole file reports every brick it was given.
        let mut progress = Progress::default();
        read_reporting(&mut valid.as_slice(), &mut progress).expect("the valid file was refused");
        assert_eq!(progress.bricks, bricks);
        // The other two counters, now that the format carries a node table for
        // them to count. One row, and nothing repaired: this build's writer
        // must not produce anything this build's reader has to fix.
        assert_eq!((progress.nodes, progress.repairs), (1, 0));
    }

    // ---------------------------------------------------------------------
    // The node table.
    // ---------------------------------------------------------------------

    /// One node record's forty bytes, built field by field so that a test can
    /// put anything at all in any of them. The writer above cannot produce most
    /// of what these tests need -- that is the point of them.
    struct Record {
        id: u32,
        flags: u16,
        kind: u8,
        depth: u8,
        name: &'static str,
    }

    impl Record {
        /// A visible body, which is every legal record this build can write.
        fn body(id: u32, name: &'static str) -> Self {
            Self { id, flags: FLAG_VISIBLE, kind: KIND_BODY, depth: 0, name }
        }

        fn bytes(&self) -> Vec<u8> {
            let mut out = Vec::with_capacity(NODE_RECORD_BYTES);
            out.extend_from_slice(&self.id.to_le_bytes());
            out.extend_from_slice(&self.flags.to_le_bytes());
            out.push(self.kind);
            out.push(self.depth);
            out.extend_from_slice(&name_bytes(self.name));
            assert_eq!(out.len(), NODE_RECORD_BYTES);
            out
        }
    }

    /// A file of this build with a node table of the caller's choosing and one
    /// empty brick stream per body row.
    ///
    /// The header comes from this build's own writer, so a test built on this
    /// is aiming at the table and at nothing else.
    fn crafted(active: u32, records: &[Record]) -> Vec<u8> {
        let mut bytes = Vec::new();
        write(&mut bytes, &Document::new(0.5), &ProjectState::default()).expect("write failed");
        bytes.truncate(NODE_TABLE_AT);
        bytes.extend_from_slice(&(records.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&active.to_le_bytes());
        for record in records {
            bytes.extend_from_slice(&record.bytes());
        }
        for _ in records.iter().filter(|record| record.kind == KIND_BODY) {
            bytes.extend_from_slice(&0u64.to_le_bytes());
            bytes.push(0);
            bytes.extend_from_slice(&0u64.to_le_bytes());
        }
        bytes
    }

    /// A volume holding exactly one uniform brick, for the tests that care
    /// about where a stream starts and ends rather than what is in it.
    fn one_brick(at: BrickCoord, value: f32) -> Volume {
        let mut volume = Volume::new(0.5);
        volume.insert_brick(at, Brick::Uniform(value));
        volume
    }

    /// Three bodies, each with its own bricks, none of them empty.
    fn three_bodies() -> Document {
        let mut doc = Document::from_volume(one_brick(BrickCoord::new(0, 0, 0), INSIDE));
        doc.add_body("Left arm", one_brick(BrickCoord::new(-4, 1, 2), -0.5));
        let third = doc.add_body("Right arm", one_brick(BrickCoord::new(7, -1, 3), 1.25));
        doc.set_active(third);
        doc
    }

    /// The header is sixty bytes and the node table follows it, which every
    /// offset in these tests is keyed off.
    #[test]
    fn the_header_is_sixty_bytes_and_the_node_table_follows_it() {
        let mut empty = Vec::new();
        write(&mut empty, &Document::new(0.5), &ProjectState::default()).expect("write failed");

        assert_eq!(u16::from_le_bytes([empty[8], empty[9]]), CONTAINER_VERSION);
        assert_eq!(u16::from_le_bytes([empty[10], empty[11]]), FIELD_VERSION);
        assert_eq!(
            NODE_TABLE_AT, 60,
            "the node table moved, so every offset keyed off it is now wrong"
        );
        // Four of `node_count`, four of `active_index`, one record, then the
        // u64 brick count.
        assert_eq!(first_brick_at(), NODE_TABLE_AT + 4 + 4 + NODE_RECORD_BYTES + 8);
        // The whole of an empty single-body file, to the byte: the bricks'
        // count of none, then the mask's flags and its count of none.
        assert_eq!(empty.len(), 116 + EMPTY_MASK_BYTES);

        assert_eq!(u32::from_le_bytes(empty[60..64].try_into().unwrap()), 1, "one row");
        assert_eq!(u32::from_le_bytes(empty[64..68].try_into().unwrap()), 0, "the first row");
        assert_eq!(u32::from_le_bytes(empty[68..72].try_into().unwrap()), 1, "id 1");
        assert_eq!(u16::from_le_bytes([empty[72], empty[73]]), FLAG_VISIBLE);
        assert_eq!((empty[74], empty[75]), (KIND_BODY, 0), "a body, at the top");
        assert_eq!(&empty[76..76 + Document::FIRST_BODY_NAME.len()], b"Body 1");
    }

    /// N bodies come back as N bodies, in order, each with its own field.
    #[test]
    fn a_three_body_document_comes_back_with_its_names_order_and_geometry() {
        let doc = three_bodies();
        let (loaded, _) = round_trip(&doc, &ProjectState::default());

        assert_eq!(loaded.body_count(), 3);
        let names: Vec<&str> = loaded.nodes().iter().map(|node| node.name.as_str()).collect();
        assert_eq!(names, vec!["Body 1", "Left arm", "Right arm"]);
        let ids: Vec<NodeId> = loaded.nodes().iter().map(|node| node.id).collect();
        assert_eq!(ids, doc.nodes().iter().map(|node| node.id).collect::<Vec<_>>());

        // Each body's own bricks, which is what the consecutive streams have to
        // keep apart. Meshing one body's brick against another body's field is
        // the failure this catches.
        for ((_, before), (_, after)) in doc.bodies().zip(loaded.bodies()) {
            assert_same_bricks(before, after);
        }

        assert_eq!(
            loaded.active(),
            doc.active(),
            "the body the user had selected did not come back selected"
        );
    }

    /// **Write, read, write, and compare the two files byte for byte.**
    ///
    /// The test that did not exist and that the repair rules make necessary.
    /// `writing_the_same_volume_twice_gives_identical_bytes` writes the same
    /// in-memory value twice and never runs the reader; the round trip above
    /// compares semantics rather than bytes. So "this build's reader repairs
    /// nothing this build's writer produced" was asserted by nothing at all --
    /// and a reader that quietly renamed a body, dropped a flag or reordered
    /// the list would pass both of them.
    #[test]
    fn a_three_body_document_survives_write_read_write_byte_for_byte() {
        let doc = three_bodies();
        let state = ProjectState {
            view: View { camera_distance: 12.0, ..View::default() },
            ..ProjectState::default()
        };

        let mut first = Vec::new();
        write(&mut first, &doc, &state).expect("write failed");

        // And twice from the same document, because a hash order in the body
        // list would break this nondeterministically -- passing locally and
        // failing on CI. `Document::nodes` is a `Vec` for exactly this reason.
        let mut again = Vec::new();
        write(&mut again, &doc, &state).expect("write failed");
        assert_same_bytes(&first, &again, "two writes of one document");

        let mut progress = Progress::default();
        let (reread, reread_state) = read_reporting(&mut first.as_slice(), &mut progress)
            .expect("this build refused its own file");
        assert_eq!(progress.nodes, 3);
        assert_eq!(progress.repairs, 0, "the reader repaired something this build wrote");

        let mut second = Vec::new();
        write(&mut second, &reread, &reread_state).expect("write failed");
        assert_eq!(first.len(), second.len(), "the rewrite is a different length");
        let differs = first.iter().zip(&second).position(|(one, other)| one != other);
        assert_eq!(differs, None, "the rewrite differs at byte {differs:?}");
    }

    /// A body with no bricks at all still frames its stream, or every body
    /// after it is misparsed.
    #[test]
    fn an_empty_body_writes_an_empty_stream_and_the_bodies_after_it_survive() {
        let mut doc = Document::from_volume(one_brick(BrickCoord::new(0, 0, 0), INSIDE));
        doc.add_body("Nothing yet", Volume::new(0.5));
        doc.add_body("Something", one_brick(BrickCoord::new(3, 3, 3), -1.0));

        let (loaded, _) = round_trip(&doc, &ProjectState::default());
        assert_eq!(loaded.body_count(), 3);
        assert_eq!(loaded.nodes()[1].volume().expect("a body").brick_count(), 0);
        assert_eq!(loaded.nodes()[2].volume().expect("a body").brick_count(), 1);
        assert_same_bricks(
            doc.nodes()[2].volume().expect("a body"),
            loaded.nodes()[2].volume().expect("a body"),
        );
    }

    /// The id policy, which nothing in the file carries and everything
    /// downstream depends on.
    ///
    /// Ids never reuse, so a saved file routinely holds a sparse set. Deriving
    /// the next one from the row count would mint an id that is already in the
    /// document: two rows under one id, one body's mesh slots overwriting the
    /// other's, undo entries routed to the wrong body -- and the next save
    /// writing a file this build refuses for duplicate ids.
    #[test]
    fn a_body_added_to_a_sparse_id_file_gets_the_highest_id_plus_one() {
        let records =
            [Record::body(1, "Body 1"), Record::body(5, "Body 5"), Record::body(9, "Body 9")];
        let bytes = crafted(0, &records);
        let (mut doc, _) = read(&mut bytes.as_slice()).expect("a sparse id file was refused");
        assert_eq!(
            doc.nodes().iter().map(|node| node.id.0).collect::<Vec<_>>(),
            vec![1, 5, 9],
            "the ids in the file were not the ids in the document"
        );

        let fresh = doc.add_body("Body 10", Volume::new(0.5));
        assert_eq!(fresh, NodeId(10), "the next id must clear the highest one in the file");
    }

    /// Every refusal that decides how the rest of the file is parsed, in one
    /// place. Each of these aliases a key, misaligns a stream or leaves the
    /// document without an active body.
    #[test]
    fn a_node_table_that_could_not_be_this_builds_own_is_refused() {
        let good = Record::body(1, "Body 1");
        assert!(read(&mut crafted(0, &[good]).as_slice()).is_ok(), "the control file was refused");

        // Zero is "no node"; `u32::MAX` would overflow `max(id) + 1`.
        for offending in [0, u32::MAX] {
            let bytes = crafted(0, &[Record::body(offending, "Body 1")]);
            match read(&mut bytes.as_slice()) {
                Err(ProjectError::ReservedNodeId { found }) => assert_eq!(found, offending),
                Ok(_) => panic!("the reserved id {offending} was accepted"),
                Err(other) => panic!("expected an id refusal for {offending}, got {other:?}"),
            }
        }

        let bytes = crafted(0, &[Record::body(3, "One"), Record::body(3, "Two")]);
        assert!(
            matches!(read(&mut bytes.as_slice()), Err(ProjectError::DuplicateNodeId { found: 3 })),
            "two rows shared an id, which aliases the mesh pool key and the undo routing"
        );

        // A reserved flag bit. Bit 5 is one of the fourteen held at zero, and
        // holding them there is what stops a future build from spending one and
        // making its files unreadable by every build that reads this container.
        let bytes =
            crafted(0, &[Record { flags: FLAG_VISIBLE | 1 << 5, ..Record::body(1, "Body 1") }]);
        assert!(matches!(read(&mut bytes.as_slice()), Err(ProjectError::ReservedFlags { .. })));

        // `kind` decides whether a brick stream follows, so it is refused
        // rather than repaired: repairing it would misalign every stream after
        // it, exactly as an unknown brick tag would. The legal set is {0, 1}
        // now that a folder row exists, so 2 is the first illegal value.
        let bytes = crafted(0, &[Record { kind: 2, ..Record::body(1, "Body 1") }]);
        assert!(matches!(read(&mut bytes.as_slice()), Err(ProjectError::UnknownNodeKind(2))));
    }

    /// A count read out of a file decides an allocation, so it is bounded
    /// before the allocation happens.
    #[test]
    fn a_row_count_of_zero_or_past_the_cap_is_refused() {
        for offending in [0u32, MAX_NODES as u32 + 1, u32::MAX] {
            let mut bytes = crafted(0, &[Record::body(1, "Body 1")]);
            bytes[NODE_TABLE_AT..NODE_TABLE_AT + 4].copy_from_slice(&offending.to_le_bytes());
            match read(&mut bytes.as_slice()) {
                Err(ProjectError::NodeCount { found, limit }) => {
                    assert_eq!(found, offending);
                    assert_eq!(limit, MAX_NODES as u32);
                }
                Ok(_) => panic!("a row count of {offending} was accepted"),
                Err(other) => panic!("expected a row count refusal for {offending}, got {other:?}"),
            }
        }
    }

    /// One more body than the cap allows, refused while reading the table and
    /// before one brick stream is touched.
    #[test]
    fn a_sixty_fifth_body_is_refused() {
        let records: Vec<Record> =
            (1..=MAX_BODIES as u32 + 1).map(|id| Record::body(id, "Body")).collect();
        let bytes = crafted(0, &records);
        let mut progress = Progress::default();
        match read_reporting(&mut bytes.as_slice(), &mut progress) {
            Err(ProjectError::TooManyBodies { found, limit }) => {
                assert_eq!((found, limit), (MAX_BODIES + 1, MAX_BODIES));
            }
            Ok(_) => panic!("a 65 body file was accepted"),
            Err(other) => panic!("expected a body count refusal, got {other:?}"),
        }
        assert_eq!(progress.bricks, 0, "the table was refused after a brick had been read");

        // And the cap itself is not so tight that it refuses what it allows.
        let records: Vec<Record> =
            (1..=MAX_BODIES as u32).map(|id| Record::body(id, "Body")).collect();
        let (doc, _) = read(&mut crafted(0, &records).as_slice()).expect("64 bodies were refused");
        assert_eq!(doc.body_count(), MAX_BODIES);
    }

    /// The hole every source design left open, and where it is actually
    /// plugged.
    ///
    /// A table whose rows are all folders parses perfectly, declares no brick
    /// stream and consumes exactly the right number of bytes -- and leaves a
    /// document with no body for `active` to name, so the first thing to touch
    /// the active body panics on a file that loaded without complaint. The
    /// mutation fuzz cannot catch it either: its band assertion loops over zero
    /// bodies and passes.
    ///
    /// **This became reachable the moment `kind = 1` became legal.** Until then
    /// the row was refused one check earlier, at the kind; now
    /// [`ProjectError::NoBodies`] is the only thing standing between a
    /// 108-byte file and a panic on open.
    #[test]
    fn a_table_whose_only_row_is_a_folder_is_refused_for_holding_no_bodies() {
        let bytes = crafted(0, &[Record { kind: KIND_FOLDER, ..Record::body(1, "Folder") }]);
        // 60 of header, 8 of counts, 40 of record: no brick stream at all, and
        // every length in the file agrees with every other.
        assert_eq!(bytes.len(), NODE_TABLE_AT + 8 + NODE_RECORD_BYTES);
        assert!(matches!(read(&mut bytes.as_slice()), Err(ProjectError::NoBodies)));
    }

    /// A folder row's `collapsed` bit is its own, and a body's is repaired
    /// away.
    ///
    /// Both halves matter. The bit surviving on a folder is what makes a
    /// collapsed tree still collapsed on the next open; the bit being cleared
    /// on a body is what keeps write -> read -> write from differing by one
    /// bit, which is the property the atomic save's own verification rests on.
    #[test]
    fn collapse_is_kept_on_a_folder_and_repaired_away_on_a_body() {
        let bytes = crafted(
            1,
            &[
                Record {
                    kind: KIND_FOLDER,
                    flags: FLAG_VISIBLE | FLAG_COLLAPSED,
                    ..Record::body(1, "Folder")
                },
                Record {
                    depth: 1,
                    flags: FLAG_VISIBLE | FLAG_COLLAPSED,
                    ..Record::body(2, "Body 1")
                },
            ],
        );
        let mut progress = Progress::default();
        let (doc, _) =
            read_reporting(&mut bytes.as_slice(), &mut progress).expect("a folder was refused");
        assert!(doc.nodes()[0].collapsed, "the folder's own collapse was thrown away");
        assert!(!doc.nodes()[1].collapsed, "a body row kept a bit it cannot mean");
        assert_eq!(progress.repairs, 1, "the body's collapse repair was not counted");
    }

    // ---------------------------------------------------------------------
    // Folders.
    // ---------------------------------------------------------------------

    /// The deepest tree a legal file can carry: seven folders wrapping one
    /// body, which puts that body at depth 7, plus a sibling outside them all.
    ///
    /// `MAX_DEPTH` is 8 and legal depths are `0 ..= 7`, so this is the case
    /// that would fall off the end of `resolve_visibility`'s fixed ancestor
    /// array if either clamp were missing.
    fn nested_seven_deep() -> Document {
        let mut doc = Document::from_volume(one_brick(BrickCoord::new(0, 0, 0), INSIDE));
        let body = doc.active();
        for level in (0..MAX_DEPTH - 1).rev() {
            doc.group(body, format!("Group {level}")).expect("a legal group");
        }
        assert_eq!(doc.node(body).expect("the body").depth(), MAX_DEPTH - 1);
        // A row outside the chain, so the file is a forest and not one line,
        // and a collapsed folder, so the bit has something to survive on.
        doc.add_body("Outside", one_brick(BrickCoord::new(9, 0, 0), -0.25));
        let innermost = doc.parent_of(body).expect("the innermost folder");
        doc.set_collapsed(innermost, true).expect("the collapse");
        doc
    }

    /// A depth-seven tree round-trips byte-identically twice, and survives
    /// write -> read -> write.
    ///
    /// **Byte-identity is the assertion and not "the same sculpt"**, because
    /// the save path verifies its own output and the autosave runs unwatched
    /// every two minutes: a writer that emitted a different file each time
    /// would make that verification meaningless and every diff of a project
    /// file noise.
    #[test]
    fn a_depth_seven_tree_round_trips_byte_identically_twice() {
        let doc = nested_seven_deep();
        let state = ProjectState::default();

        let mut once = Vec::new();
        write(&mut once, &doc, &state).expect("the deepest legal tree was refused by the writer");
        let mut twice = Vec::new();
        write(&mut twice, &doc, &state).expect("write failed");
        assert_eq!(once, twice, "the same document wrote two different files");

        let mut progress = Progress::default();
        let (loaded, _) = read_reporting(&mut once.as_slice(), &mut progress)
            .expect("this build refused a file it had just written itself");
        assert_eq!(progress.repairs, 0, "the reader repaired a tree this build wrote");
        assert_eq!(progress.nodes, doc.node_count() as u32);
        assert_same_document(&doc, &loaded);

        let mut again = Vec::new();
        write(&mut again, &loaded, &state).expect("write failed");
        assert_eq!(once, again, "write -> read -> write is not the identity for a folder tree");
    }

    /// **The depth column is repaired by a clamp and never refused**, because a
    /// clamped column is still a valid forest -- which is why the whole folder
    /// feature adds exactly one refusal (`kind`) in front of the brick stream.
    ///
    /// Both clamps, and the numbers are the plan's own worked examples. Over
    /// folder, folder, body, body, body the third one fires because **a body
    /// cannot be a parent**; over a chain of folders the +1 one fires instead,
    /// which is a different line.
    #[test]
    fn a_depth_column_past_the_tree_is_clamped_and_every_clamp_is_counted() {
        let folder = |id: u32, name: &'static str, depth: u8| Record {
            kind: KIND_FOLDER,
            depth,
            ..Record::body(id, name)
        };
        let body =
            |id: u32, name: &'static str, depth: u8| Record { depth, ..Record::body(id, name) };

        // Two folders and three bodies at [0, 1, 7, 8, 9]. Rows 2 and 3 are
        // clamped to their parent's depth plus one; row 4 is clamped to row 3's
        // OWN depth, because row 3 is a body and a body is never a parent.
        let bytes = crafted(
            2,
            &[
                folder(1, "A", 0),
                folder(2, "B", 1),
                body(3, "One", 7),
                body(4, "Two", 8),
                body(5, "Three", 9),
            ],
        );
        let mut progress = Progress::default();
        let (doc, _) =
            read_reporting(&mut bytes.as_slice(), &mut progress).expect("a clamped tree refused");
        assert_eq!(
            doc.nodes().iter().map(Node::depth).collect::<Vec<_>>(),
            vec![0, 1, 2, 2, 2],
            "the clamp did not produce the forest the plan works through"
        );
        assert_eq!(progress.repairs, 3, "one clamp per repaired row, and no more");

        // The same depths over folders, where every row CAN be a parent, so
        // the other clamp is the only one that fires and the column steps down
        // one level at a time instead.
        let bytes = crafted(
            4,
            &[
                folder(1, "A", 0),
                folder(2, "B", 1),
                folder(3, "C", 7),
                folder(4, "D", 8),
                body(5, "Inside", 9),
            ],
        );
        let mut progress = Progress::default();
        let (doc, _) =
            read_reporting(&mut bytes.as_slice(), &mut progress).expect("a clamped tree refused");
        assert_eq!(
            doc.nodes().iter().map(Node::depth).collect::<Vec<_>>(),
            vec![0, 1, 2, 3, 4],
            "the other clamp did not step the column down one level at a time"
        );
        assert_eq!(progress.repairs, 3);
    }

    /// The panel's cap is the third term of the clamp, and it is the one that
    /// keeps `resolve_visibility`'s fixed ancestor array in bounds.
    ///
    /// A well-formed chain of nine folders steps 0, 1, ... 7 legally and then
    /// asks for 8, which is past the end of a `[bool; MAX_DEPTH]`. Clamped,
    /// not refused, and the result is still a forest.
    #[test]
    fn a_chain_deeper_than_the_panel_allows_is_clamped_to_the_deepest_legal_level() {
        let records: Vec<Record> = (0..=u32::from(MAX_DEPTH))
            .map(|level| Record {
                kind: if level == u32::from(MAX_DEPTH) { KIND_BODY } else { KIND_FOLDER },
                depth: level as u8,
                ..Record::body(level + 1, "Row")
            })
            .collect();

        let mut progress = Progress::default();
        // The last row, which is the only body: naming a folder would spend a
        // repair on the active index and muddy the count this test is making.
        let active = records.len() as u32 - 1;
        let (doc, _) = read_reporting(&mut crafted(active, &records).as_slice(), &mut progress)
            .expect("a chain past the cap was refused instead of clamped");
        let depths: Vec<u8> = doc.nodes().iter().map(Node::depth).collect();
        assert_eq!(depths, vec![0, 1, 2, 3, 4, 5, 6, 7, 7], "the cap did not hold the last row");
        assert_eq!(progress.repairs, 1, "only the row past the cap should have been repaired");

        // And the thing the cap exists for: the resolver walks it without
        // indexing past the end of its ancestor array.
        let mut shown = Vec::new();
        doc.saved_visibility(&mut shown);
        assert_eq!(shown.len(), depths.len());
    }

    /// **A folder's eye hides its children on screen and writes nothing into
    /// their own bits**, which is the composition rule Maxon and Photoshop
    /// state in the same words -- and the file is where it is proved, because
    /// the file is the only place a descendant's own bit is visible after the
    /// fact.
    #[test]
    fn a_hidden_folder_leaves_its_childrens_own_eyes_untouched_in_the_file() {
        let mut doc = Document::from_volume(one_brick(BrickCoord::new(0, 0, 0), INSIDE));
        let body = doc.active();
        let (folder, _) = doc.group(body, "Group 1").expect("the group");
        doc.add_body("Outside", one_brick(BrickCoord::new(9, 0, 0), -0.25));

        let meta = doc.meta(folder).expect("the folder");
        doc.set_meta(&NodeMeta { visible: false, ..meta });

        let mut shown = Vec::new();
        doc.saved_visibility(&mut shown);
        assert_eq!(shown, vec![false, false, true], "the folder's eye did not reach its child");

        let (loaded, _) = round_trip(&doc, &ProjectState::default());
        assert!(!loaded.node(folder).expect("the folder").visible, "the folder's eye was lost");
        assert!(
            loaded.node(body).expect("the body").visible,
            "the ancestor's eye was written into the child's own bit"
        );
    }

    /// A name decides only what a row is called, so it is repaired rather than
    /// refused -- exactly as a NaN camera is.
    #[test]
    fn a_name_that_is_empty_or_not_utf8_is_repaired_to_a_default() {
        let mut bytes = crafted(0, &[Record::body(1, "One"), Record::body(2, "Two")]);

        // The second row's name field, filled with a byte no UTF-8 sequence
        // may start with.
        let at = record_at(1) + 8;
        bytes[at..at + MAX_NAME_BYTES].fill(0xff);
        // And the first row's, emptied.
        let at = record_at(0) + 8;
        bytes[at..at + MAX_NAME_BYTES].fill(0);

        let mut progress = Progress::default();
        let (doc, _) = read_reporting(&mut bytes.as_slice(), &mut progress)
            .expect("a rubbish name lost the sculpt");
        assert_eq!(doc.nodes()[0].name, "Body 1", "an empty name was not repaired");
        assert_eq!(doc.nodes()[1].name, "Body 2", "a name that is not UTF-8 was not repaired");
        assert_eq!(progress.repairs, 2, "the repairs were not counted");
    }

    /// A full thirty-two byte name has no terminator, and the rename field in
    /// the interface enforces exactly that length -- so the application
    /// actively encourages producing the one name a "must be NUL terminated"
    /// rule would destroy.
    #[test]
    fn a_full_thirty_two_byte_name_round_trips_unchanged() {
        let name = "0123456789abcdef0123456789abcdef";
        assert_eq!(name.len(), MAX_NAME_BYTES);
        let doc = named(name);

        let mut bytes = Vec::new();
        write(&mut bytes, &doc, &ProjectState::default()).expect("write failed");
        let mut progress = Progress::default();
        let (loaded, _) =
            read_reporting(&mut bytes.as_slice(), &mut progress).expect("read failed");
        assert_eq!(loaded.nodes()[0].name, name);
        assert_eq!(progress.repairs, 0, "a full length name was repaired away");
    }

    /// A name too long for the field is cut on a CHAR BOUNDARY.
    ///
    /// Slicing at byte 32 through the middle of a multi-byte sequence writes
    /// bytes that are not UTF-8; the reader then correctly repairs the name to
    /// a default, and the user silently loses a name this build wrote itself.
    #[test]
    fn a_name_too_long_for_the_field_is_cut_on_a_char_boundary() {
        // Eleven three-byte characters is thirty-three bytes, so the eleventh
        // straddles byte thirty-two: a naive slice would leave one byte of it
        // behind and make the whole field invalid UTF-8.
        let name = "。。。。。。。。。。。";
        assert_eq!(name.len(), 33);
        let doc = named(name);

        let mut bytes = Vec::new();
        write(&mut bytes, &doc, &ProjectState::default()).expect("write failed");
        let mut progress = Progress::default();
        let (loaded, _) =
            read_reporting(&mut bytes.as_slice(), &mut progress).expect("read failed");

        assert_eq!(
            loaded.nodes()[0].name,
            "。。。。。。。。。。",
            "the name was cut mid character"
        );
        assert_eq!(progress.repairs, 0, "a truncated name came back as rubbish and was repaired");
    }

    /// A one-body document whose body carries the given name.
    fn named(name: &str) -> Document {
        let mut doc = Document::new(0.5);
        let meta = doc.meta(doc.active()).expect("the active row is in the document");
        doc.set_meta(&NodeMeta { name: name.to_string(), ..meta });
        doc
    }

    /// An `active_index` that names nothing is moved to the first BODY row,
    /// which is what keeps `Option<NodeId>` out of every signature downstream.
    #[test]
    fn an_active_index_past_the_end_is_moved_to_a_body_rather_than_refused() {
        for offending in [2u32, 99, u32::MAX] {
            let bytes = crafted(offending, &[Record::body(4, "One"), Record::body(6, "Two")]);
            let mut progress = Progress::default();
            let (doc, _) = read_reporting(&mut bytes.as_slice(), &mut progress)
                .expect("an active index off the end lost the sculpt");
            assert_eq!(doc.active(), NodeId(4), "the selection did not move to the first body");
            assert_eq!(progress.repairs, 1, "the repair was not counted");
        }

        // And an index that names a real body is left exactly where it is.
        let bytes = crafted(1, &[Record::body(4, "One"), Record::body(6, "Two")]);
        let mut progress = Progress::default();
        let (doc, _) = read_reporting(&mut bytes.as_slice(), &mut progress).expect("read failed");
        assert_eq!(doc.active(), NodeId(6));
        assert_eq!(progress.repairs, 0);
    }

    /// A claim is held to what the DOCUMENT has left. Checked per body it
    /// would let a file claiming sixty-four bodies ask for sixty-four times
    /// the ceiling.
    #[test]
    fn a_claimed_count_is_held_to_what_the_document_has_left() {
        let mut doc = Document::from_volume(one_brick(BrickCoord::new(0, 0, 0), INSIDE));
        doc.add_body("Body 2", one_brick(BrickCoord::new(1, 1, 1), OUTSIDE));
        let mut bytes = Vec::new();
        write(&mut bytes, &doc, &ProjectState::default()).expect("write failed");

        // The second body's count sits after the first body's streams: its
        // own u64, then twelve of coordinate, one tag byte and one value, then
        // its empty mask.
        let second_count_at = record_at(2) + 8 + 12 + 1 + 4 + EMPTY_MASK_BYTES;
        assert_eq!(
            u64::from_le_bytes(bytes[second_count_at..second_count_at + 8].try_into().unwrap()),
            1,
            "the second body's brick count is not where this test thinks it is"
        );
        // A count that is legal on its own, the most the ceiling could hold,
        // and past it with the first body's one brick.
        let each = BrickOf::Field.bytes(false);
        let most = MAX_DOCUMENT_BYTES / each;
        bytes[second_count_at..second_count_at + 8].copy_from_slice(&most.to_le_bytes());
        assert!(Charge::document().could_hold(BrickOf::Field, most).is_ok());

        let mut progress = Progress::default();
        let read = read_reporting(&mut bytes.as_slice(), &mut progress);
        assert_claim_refused(read, each, most);
        assert_eq!(
            progress.bricks, 1,
            "the refusal came after the second body's bricks had been read, not before"
        );
    }

    /// A hostile file's claim is bounded before it decides an allocation.
    ///
    /// Sixty-four ceilings' worth of bricks, claimed in eight bytes. Note what the reader can and cannot do about
    /// it: the counts are interleaved with the streams they describe and it
    /// never seeks, so it cannot sum them up front. What it can do -- and does
    /// -- is refuse a claim the moment it is past what is left, before the
    /// body that makes it is allocated at all.
    #[test]
    fn a_hostile_brick_claim_is_refused_before_any_allocation() {
        let records: Vec<Record> =
            (1..=MAX_BODIES as u32).map(|id| Record::body(id, "Body")).collect();
        let mut bytes = crafted(0, &records);
        let claim = MAX_BODIES as u64 * (MAX_DOCUMENT_BYTES / BrickOf::Field.bytes(false));
        let at = record_at(records.len());
        bytes[at..at + 8].copy_from_slice(&claim.to_le_bytes());

        let mut progress = Progress::default();
        assert_claim_refused(read_reporting(&mut bytes.as_slice(), &mut progress), 0, claim);
        assert_eq!(progress.bricks, 0, "a brick was read before the claim was refused");
        assert_eq!(progress.nodes, MAX_BODIES as u32, "the table itself parsed");
    }

    /// Issue 666: how many bricks a document has is nothing to refuse it by.
    /// More of them than the count that was refused before (65,536), over two
    /// bodies, each a map entry and no more, are written and read back.
    #[test]
    fn a_document_of_very_many_bricks_is_written_and_read_back() {
        let mut doc = Document::from_volume(solid_bricks(0.5, 41));
        doc.add_body("Body 2", solid_bricks(0.5, 12));

        let mut bytes = Vec::new();
        write(&mut bytes, &doc, &ProjectState::default()).expect("far under the ceiling");
        let (back, _) = read(&mut bytes.as_slice()).expect("what was written is read");
        assert_eq!(back.body_count(), 2);
        for ((_, wrote), (_, read)) in doc.bodies().zip(back.bodies()) {
            assert_same_bricks(wrote, read);
        }
    }

    // ------------------------------------------------------- the mask stream

    /// A sculpt carrying a mask with one of each kind of brick.
    ///
    /// A feathered patch that varies inside its bricks, so they stay dense and
    /// the byte array is exercised; a whole brick at one value, collapsed to a
    /// tile so the uniform tag is exercised too; and both of those sit at
    /// coordinates the sculpt itself does not reach, which is the case section
    /// 2 requires -- protection over empty space is what stops Draw growing
    /// material there, and it is why `mask_count` cannot be bounded by the
    /// body's own brick count.
    fn masked(mut volume: Volume) -> Volume {
        let mask = volume.mask_mut_unrecorded();
        for x in 0..48 {
            for y in 0..48 {
                for z in 0..48 {
                    // Varying, so the bricks cannot collapse, and feathered
                    // rather than a step because every writer of a mask is
                    // held to that.
                    let value = ((x * 5 + y * 3 + z) % 256) as u8;
                    mask.write(IVec3::new(x, y, z), value);
                }
            }
        }
        let tile = BrickCoord::new(9, -4, 7);
        let origin = tile.origin();
        for x in 0..BRICK_DIM as i32 {
            for y in 0..BRICK_DIM as i32 {
                for z in 0..BRICK_DIM as i32 {
                    mask.write(origin + IVec3::new(x, y, z), 200);
                }
            }
        }
        mask.collapse();
        assert!(
            matches!(mask.brick(tile), Some(MaskBrick::Uniform(200))),
            "the fixture stopped covering the uniform mask tag"
        );
        assert!(
            mask.brick_coords().any(|coord| matches!(mask.brick(coord), Some(MaskBrick::Dense(_)))),
            "the fixture stopped covering the dense mask tag"
        );
        volume
    }

    /// The sculpt above, as the one-body document the format takes.
    fn masked_doc() -> Document {
        Document::from_volume(masked(sculpted()))
    }

    /// Where the FIRST body's mask stream begins in a file whose table holds
    /// `nodes` rows, by walking that body's brick records.
    ///
    /// Walked rather than measured the way [`first_brick_at`] is, because the
    /// mask sits *after* the geometry and the empty-document trick only
    /// self-adjusts for growth before it. `nodes` is a parameter for the same
    /// reason [`record_at`] takes an index: the table's length is what moves
    /// when a test adds a second body, and getting it wrong walks the brick
    /// records from the wrong place and reads a coordinate as a count.
    fn mask_stream_at(bytes: &[u8], nodes: usize) -> usize {
        let count_at = record_at(nodes);
        debug_assert_eq!(
            record_at(1),
            first_brick_at() - 8,
            "the two ways of finding a single body's brick count disagree"
        );
        let count = u64::from_le_bytes(bytes[count_at..count_at + 8].try_into().unwrap());
        let mut at = count_at + 8;
        for _ in 0..count {
            at += 12;
            let payload = match Kind::of(bytes[at]).expect("a form this build writes") {
                Kind::Uniform => 4,
                Kind::Packed => f32::claimed(bytes[at + 1..at + 5].try_into().unwrap()) as usize,
                Kind::Whole => BRICK_BYTES,
            };
            at += 1 + payload;
        }
        at
    }

    /// A masked document comes back with the same protection, brick for brick,
    /// tag for tag, and with its polarity.
    #[test]
    fn a_mask_survives_a_round_trip_byte_for_byte_and_keeps_its_polarity() {
        let mut volume = masked(sculpted());
        volume.mask_mut_unrecorded().set_inverted(true);
        let doc = Document::from_volume(volume);

        let (loaded, _) = round_trip(&doc, &ProjectState::default());
        assert_same_bricks(doc.active_volume(), loaded.active_volume());
        assert!(
            loaded.active_volume().mask().inverted(),
            "the polarity was dropped, so the whole model came back unprotected"
        );
    }

    /// **Byte identical twice, and unchanged through a write, a read and a
    /// second write.**
    ///
    /// Two different claims and neither implies the other. The first says the
    /// writer is deterministic -- hash order does not leak into the file, which
    /// is what makes a diff of two saves meaningful. The second says the READER
    /// gives back exactly what the writer put in, and it is the one that would
    /// have caught a mask stream read in a different order from the one it was
    /// written in: the existing round trip test never runs the reader against
    /// the bytes, and the existing byte test never runs the reader at all.
    #[test]
    fn a_masked_document_writes_the_same_bytes_twice_and_again_after_a_round_trip() {
        let doc = masked_doc();
        let state = ProjectState::default();

        let mut first = Vec::new();
        let mut second = Vec::new();
        write(&mut first, &doc, &state).expect("write failed");
        write(&mut second, &doc, &state).expect("write failed");
        assert_same_bytes(&first, &second, "two saves of one masked document");

        let (reread, reread_state) = read(&mut first.as_slice()).expect("read failed");
        let mut third = Vec::new();
        write(&mut third, &reread, &reread_state).expect("write failed");
        assert_eq!(
            first.len(),
            third.len(),
            "the file changed length across write, read and write again"
        );
        let differs = first.iter().zip(&third).position(|(a, b)| a != b);
        assert_eq!(differs, None, "write, read and write again differ at byte {differs:?}");
    }

    /// A one-body document painted in colour: a coat over half the ball.
    fn painted_doc() -> Document {
        let mut volume = sculpted();
        volume.edit_paint(IVec3::splat(-60), IVec3::splat(60), |_, at, _, _| {
            if at.x > 2.0 { [200, 30, 20, 255] } else { crate::paint::field::BARE }
        });
        assert!(!volume.paint().is_empty(), "the fixture took no paint");
        Document::from_volume(volume)
    }

    /// Whether `found` has the colour paint `expected` has, body for body,
    /// by the bytes this build writes for it.
    fn assert_same_paint(expected: &Document, found: &Document, what: &str) {
        for ((_, before), (_, after)) in expected.bodies().zip(found.bodies()) {
            let encoded =
                |volume: &Volume| crate::paint::file::encode(std::iter::once(volume.paint()));
            assert!(encoded(before) == encoded(after), "{what}: the paint did not come back");
            assert!(!after.paint().is_empty(), "{what}: the paint came back empty");
        }
    }

    /// A body nobody masked still writes its mask stream: the flags and a
    /// count of none, nine bytes, so the reader needs no condition to find it.
    #[test]
    fn an_unmasked_body_writes_nine_bytes_of_mask_and_nothing_more() {
        let doc = sculpted_doc();
        assert!(doc.active_volume().mask().is_free(), "the fixture arrived masked");

        let mut bytes = Vec::new();
        write(&mut bytes, &doc, &ProjectState::default()).expect("write failed");
        let at = mask_stream_at(&bytes, 1);
        assert_eq!(bytes[at], 0, "an unmasked body wrote a flag bit");
        assert_eq!(u64::from_le_bytes(bytes[at + 1..at + 9].try_into().unwrap()), 0);
        assert_eq!(at + EMPTY_MASK_BYTES, bytes.len(), "there are bytes after the mask stream");

        // And the empty document's bricks still start where every offset in
        // this module is measured from.
        assert_eq!(first_brick_at(), 116);
    }

    /// A masked body's stream is the nine bytes plus its records.
    #[test]
    fn a_masked_document_writes_one_stream_per_body() {
        let mut bytes = Vec::new();
        write(&mut bytes, &masked_doc(), &ProjectState::default()).expect("write failed");

        let at = mask_stream_at(&bytes, 1);
        assert_eq!(bytes[at], 0, "an uninverted mask wrote a flag bit");
        let count = u64::from_le_bytes(bytes[at + 1..at + 9].try_into().unwrap());
        assert!(count > 0, "a masked body wrote no mask records");

        // An unmasked body inside a masked document still writes its nine
        // bytes, so the reader needs no per-body condition.
        let mut two = Document::from_volume(masked(sculpted()));
        two.add_body("Body 2", Volume::new(0.5));
        let mut pair = Vec::new();
        write(&mut pair, &two, &ProjectState::default()).expect("write failed");
        let (loaded, _) = read(&mut pair.as_slice()).expect("read failed");
        let second = loaded.bodies().nth(1).expect("a second body").1;
        assert!(second.mask().is_free(), "an unmasked body came back masked");
    }

    /// Mask All is an empty map under inversion, and dropping the polarity
    /// would reopen the file with the whole model unprotected.
    #[test]
    fn an_inverted_mask_with_no_bricks_at_all_keeps_its_polarity() {
        let mut volume = sculpted();
        volume.mask_mut_unrecorded().set_inverted(true);
        assert_eq!(volume.mask().brick_coords().count(), 0);
        let doc = Document::from_volume(volume);

        let mut bytes = Vec::new();
        write(&mut bytes, &doc, &ProjectState::default()).expect("write failed");
        assert_eq!(bytes[mask_stream_at(&bytes, 1)], MASK_FLAG_INVERTED, "no inverted flag");

        let (loaded, _) = read(&mut bytes.as_slice()).expect("read failed");
        assert!(loaded.active_volume().mask().inverted(), "Mask All came back as no mask at all");
    }

    /// Protection where there is no geometry survives, which is the case that
    /// makes `mask_count` unboundable by the body's own brick count.
    #[test]
    fn a_mask_over_empty_space_survives_a_save_and_outnumbers_the_bricks() {
        let mut volume = Volume::new(0.5);
        let mask = volume.mask_mut_unrecorded();
        for brick in 0..40 {
            let origin = BrickCoord::new(brick, 0, 0).origin();
            mask.write(origin, 128);
        }
        let doc = Document::from_volume(volume);
        assert!(
            doc.active_volume().mask().brick_coords().count() > doc.active_volume().brick_count(),
            "the fixture no longer has more mask bricks than field bricks"
        );

        let (loaded, _) = round_trip(&doc, &ProjectState::default());
        assert_eq!(loaded.active_volume().brick_count(), 0, "empty space grew geometry");
        assert_same_masks(doc.active_volume().mask(), loaded.active_volume().mask());
    }

    /// The seven reserved `mask_flags` bits are refused rather than ignored,
    /// which is what reserves them at no cost on disk.
    #[test]
    fn a_mask_flag_this_build_does_not_know_is_refused() {
        let mut bytes = Vec::new();
        write(&mut bytes, &masked_doc(), &ProjectState::default()).expect("write failed");
        let at = mask_stream_at(&bytes, 1);

        bytes[at] |= 1 << 3;
        match read(&mut bytes.as_slice()) {
            Err(ProjectError::ReservedMaskFlags { found }) => assert_eq!(found, 1 << 3),
            Ok(_) => panic!("a mask flag from a future encoding was ignored"),
            Err(other) => panic!("expected a reserved flag refusal, got {other:?}"),
        }
    }

    /// An unknown mask tag is refused, not repaired: it decides how many bytes
    /// to consume, so repairing it misaligns everything after it -- and what
    /// comes after a mask stream is the next body.
    #[test]
    fn an_unknown_mask_brick_kind_is_refused() {
        let mut bytes = Vec::new();
        write(&mut bytes, &masked_doc(), &ProjectState::default()).expect("write failed");
        // Past the flags byte, the count and the first record's coordinate.
        let tag_at = mask_stream_at(&bytes, 1) + 1 + 8 + 12;
        bytes[tag_at] = 7;
        match read(&mut bytes.as_slice()) {
            Err(ProjectError::UnknownMaskTag(tag)) => assert_eq!(tag, 7),
            Ok(_) => panic!("an unknown mask kind was accepted"),
            Err(other) => panic!("expected an unknown mask tag, got {other:?}"),
        }
    }

    /// `mask_count` decides an allocation, and it is bounded by the running
    /// document byte total before one brick of it is read.
    ///
    /// Bounded by BYTES and not by the body's brick count, because a mask brick
    /// may exist where no field brick does -- the previous revision's rule that
    /// the brick count bounds it would have made this build refuse files it
    /// writes itself.
    #[test]
    fn an_absurd_mask_count_is_refused_before_anything_is_allocated() {
        let mut bytes = Vec::new();
        write(&mut bytes, &masked_doc(), &ProjectState::default()).expect("write failed");
        let count_at = mask_stream_at(&bytes, 1) + 1;
        bytes[count_at..count_at + 8].copy_from_slice(&u64::MAX.to_le_bytes());

        match read(&mut bytes.as_slice()) {
            Err(ProjectError::TooMuchData { at: Charged::Bodies, bytes, limit }) => {
                assert_eq!(limit, MAX_DOCUMENT_BYTES);
                assert!(bytes > limit, "the refusal reported a total inside the ceiling");
            }
            Ok(_) => panic!("a mask count of u64::MAX was accepted"),
            Err(other) => panic!("expected a byte total refusal, got {other:?}"),
        }
    }

    /// A short `mask_count` must not quietly turn into the next body.
    ///
    /// The streams are consecutive and the reader never seeks, so a body that
    /// declares fewer mask records than it wrote leaves the reader taking the
    /// rest of them as the next body's brick count and coordinates. That has to
    /// come back as an error rather than as a second body full of
    /// plausible-looking rubbish.
    #[test]
    fn a_short_mask_count_does_not_misparse_the_body_after_it() {
        let mut doc = Document::from_volume(masked(sculpted()));
        doc.add_body("Body 2", one_brick(BrickCoord::new(40, 0, 0), INSIDE));

        let mut bytes = Vec::new();
        write(&mut bytes, &doc, &ProjectState::default()).expect("write failed");
        let count_at = mask_stream_at(&bytes, 2) + 1;
        let count = u64::from_le_bytes(bytes[count_at..count_at + 8].try_into().unwrap());
        assert!(count > 1, "the fixture wrote too few mask records to shorten one");
        bytes[count_at..count_at + 8].copy_from_slice(&(count - 1).to_le_bytes());

        if let Ok((loaded, _)) = read(&mut bytes.as_slice()) {
            panic!(
                "a short mask count loaded as a {}-body document instead of failing",
                loaded.body_count()
            );
        }
    }

    /// The write side of the byte ceiling, entered at a limit a test can reach.
    ///
    /// **The point of this test is that the gate is deletable without it.** The
    /// real ceiling is six gibibytes of resident bricks, which no test can
    /// build, so before the limit became a parameter the whole census in
    /// [`refuse_bytes`] could be replaced with `Ok(())` and the suite stayed
    /// green -- the same shape of never-entered save gate this file's history
    /// is about. Handing it a small limit runs the arithmetic for real.
    ///
    /// The document is chosen so that all four census rows are non-empty: a
    /// mutation that bills `mask_bricks` at the uniform rate on top of the
    /// dense one, or that drops the two mask rows while keeping the field ones,
    /// moves the total and fails here.
    #[test]
    fn the_writer_refuses_a_document_whose_bytes_would_not_fit() {
        let mut doc = masked_doc();
        // A second body purely to put a uniform FIELD brick in the census; the
        // sculpt is all dense ones.
        doc.add_body("Body 2", one_brick(BrickCoord::new(40, 0, 0), INSIDE));

        // Counted here from the census, so the expected number is arrived at
        // by a different route than the one under test only in its shape --
        // what it pins is the SET of rows and the rate each is billed at.
        let mut dense = 0u64;
        let mut uniform = 0u64;
        let mut dense_masks = 0u64;
        let mut uniform_masks = 0u64;
        for (_, volume) in doc.bodies() {
            let stats = volume.stats();
            dense += stats.dense_bricks as u64;
            uniform += stats.uniform_bricks as u64;
            dense_masks += stats.mask_dense_bricks as u64;
            uniform_masks += (stats.mask_bricks - stats.mask_dense_bricks) as u64;
        }
        for (count, what) in [
            (dense, "dense field bricks"),
            (uniform, "uniform field bricks"),
            (dense_masks, "dense mask bricks"),
            (uniform_masks, "uniform mask bricks"),
        ] {
            assert!(count > 0, "the fixture has no {what}, so this test cannot pin their row");
        }
        let expected = dense * BrickOf::Field.bytes(true)
            + uniform * BrickOf::Field.bytes(false)
            + dense_masks * BrickOf::Mask.bytes(true)
            + uniform_masks * BrickOf::Mask.bytes(false);

        // A document that fits its ceiling exactly is accepted: the refusal is
        // past the limit, not at it.
        assert_eq!(
            refuse_bytes(&doc, expected).expect("a document at exactly the limit was refused"),
            expected
        );

        // One byte under, and the total is monotone, so the first charge that
        // crosses is the last one -- the reported total is the whole document.
        match refuse_bytes(&doc, expected - 1) {
            Err(ProjectError::TooMuchData { at: Charged::Bodies, bytes, limit }) => {
                assert_eq!(limit, expected - 1);
                assert_eq!(
                    bytes, expected,
                    "the refusal reported a total the census disagrees with"
                );
            }
            Ok(_) => panic!("a document over the limit was accepted by the writer"),
            Err(other) => panic!("expected a byte total refusal, got {other:?}"),
        }

        // And the real ceiling still lets this one out, so the test above is
        // measuring the gate production runs and not a second one.
        let mut bytes = Vec::new();
        write(&mut bytes, &doc, &ProjectState::default()).expect("write failed");
    }

    /// Compare two masks brick for brick, so a failure names the brick rather
    /// than saying only that protection changed.
    fn assert_same_masks(expected: &MaskField, found: &MaskField) {
        assert_eq!(found.inverted(), expected.inverted(), "the mask's polarity changed");
        let mut wanted: Vec<BrickCoord> = expected.brick_coords().collect();
        let mut got: Vec<BrickCoord> = found.brick_coords().collect();
        wanted.sort_unstable();
        got.sort_unstable();
        assert_eq!(wanted, got, "the set of mask bricks changed");
        for coord in wanted {
            match (expected.brick(coord).expect("listed"), found.brick(coord).expect("listed")) {
                (MaskBrick::Uniform(a), MaskBrick::Uniform(b)) => {
                    assert_eq!(a, b, "the mask tile at {coord:?} changed")
                }
                (MaskBrick::Dense(a), MaskBrick::Dense(b)) => {
                    assert_eq!(a.as_slice(), b.as_slice(), "the mask at {coord:?} changed")
                }
                _ => panic!("the mask brick at {coord:?} changed kind"),
            }
        }
    }

    /// The outline is what a save reads back to check that what landed on disk
    /// is the document that was meant to go into it.
    #[test]
    fn the_outline_reports_the_rows_without_reading_the_geometry() {
        let doc = three_bodies();
        let mut bytes = Vec::new();
        write(&mut bytes, &doc, &ProjectState::default()).expect("write failed");

        let outline = read_outline(&mut bytes.as_slice()).expect("the outline was refused");
        assert_eq!(outline.nodes, 3);
        assert_eq!(outline.bodies, 3);
        assert_eq!(outline.voxel_size, doc.voxel_size());

        // The geometry is deliberately not read, so a file that stops right
        // after its table still has a readable outline.
        let table_ends = record_at(3);
        let outline = read_outline(&mut bytes[..table_ends].as_ref())
            .expect("the outline needed bytes past the table");
        assert_eq!(outline.bodies, 3);

        // And an older file is refused by its number here too.
        let mut older = bytes.clone();
        older[MAGIC.len()..MAGIC.len() + 2].copy_from_slice(&(CONTAINER_VERSION - 1).to_le_bytes());
        assert!(matches!(read_outline(&mut older.as_slice()), Err(ProjectError::OlderFile { .. })));
    }

    // ---------------------------------------------------------------------
    // The sections, read and written by the table in `project/sections.rs`.
    // Every set of the five round trips to the bit in the tests of
    // `project/streams.rs`; these are the files no writer makes.
    // ---------------------------------------------------------------------

    /// `bytes` with one more section on the end: its tag, the length given,
    /// and then `body`, which need not be as long as the length says.
    fn with_section(mut bytes: Vec<u8>, tag: [u8; 8], length: u64, body: &[u8]) -> Vec<u8> {
        bytes.extend_from_slice(&tag);
        bytes.extend_from_slice(&length.to_le_bytes());
        bytes.extend_from_slice(body);
        bytes
    }

    /// Files of the sculpt for the tests of the sections.
    pub(super) struct Sectioned {
        /// The sculpt with no section.
        pub(super) plain: Vec<u8>,
        /// The sculpt painted, in two layers, in a folder that combines, with
        /// a symmetry and with references: every section, in the table's
        /// order.
        pub(super) bytes: Vec<u8>,
        /// Where the sections of `bytes` begin.
        pub(super) at: usize,
    }

    pub(super) fn sectioned() -> Sectioned {
        use crate::brush::Symmetry;
        use crate::combine::{BoolOp, BoolState};
        use crate::reference::References;
        // Two bodies, each a small ball: every byte of the sections is a
        // file to read, bodies and all (issue 195). The first is across the
        // plane between two bricks, one of them at a negative coordinate, so
        // that every list of bricks has two in it (issue 629).
        let mut first = Volume::new(0.5);
        first.seed_sphere(Vec3::new(0.0, 8.0, 8.0), 4.0);
        let mut doc = Document::from_volume(first);
        let body = doc.active();
        // A second body, whose paint stays one plain
        // layer: the paint of a body with a stack is in the layers' section,
        // so the paint's own section needs a body without one.
        let mut second = Volume::new(0.5);
        second.seed_sphere(Vec3::splat(8.0), 4.0);
        let second = doc.add_body("Second", second);
        let mut plain = Vec::new();
        write(&mut plain, &doc, &ProjectState::default()).expect("write failed");

        let (folder, _) = doc.group(body, "Group").expect("room for a folder");
        // The same rows with nothing in any section, which is where the
        // sections of the file below begin.
        let mut bare = Vec::new();
        write(&mut bare, &doc, &ProjectState::default()).expect("write failed");

        doc.set_bool_state(folder, BoolState { combines: true, op: BoolOp::Add, blend: 2 });
        doc.put_symmetry(body, Symmetry::X);
        // A patch of paint on the surface where the ball meets -y, half of
        // it in each brick, and a second layer over it, so that the paint and
        // its layers have sections too: small ones, so that a test can cut
        // every byte.
        let volume = doc.volume_mut(body).expect("the body");
        let (low, high) = (IVec3::new(-3, 4, 13), IVec3::new(3, 12, 19));
        volume.edit_paint(low, high, |_, _, _, _| [200, 40, 40, 255]);
        volume.add_layer("Wash", crate::paint::layers::Blend::Wash).expect("room for a layer");
        volume.edit_paint(low, high, |_, _, _, _| [20, 20, 80, 128]);
        let second = doc.volume_mut(second).expect("the second body");
        second.edit_paint(IVec3::ZERO, IVec3::splat(31), |_, _, _, _| [40, 200, 40, 255]);
        let state = ProjectState {
            references: References { floor: true, ..References::default() },
            ..ProjectState::default()
        };
        let mut bytes = Vec::new();
        write(&mut bytes, &doc, &state).expect("write failed");
        Sectioned { plain, bytes, at: bare.len() }
    }

    /// Where each section of `bytes` begins and ends, walked from `from` by
    /// the lengths the file gives.
    fn sections_from(bytes: &[u8], mut from: usize) -> Vec<(Section, std::ops::Range<usize>)> {
        let mut found = Vec::new();
        while from < bytes.len() {
            let tag: [u8; 8] = bytes[from..from + 8].try_into().unwrap();
            let length = u64::from_le_bytes(bytes[from + 8..from + 16].try_into().unwrap());
            let end = from + 16 + length as usize;
            let section = sections::every()
                .find(|section| section.tag() == tag)
                .expect("this build wrote a tag of its own");
            found.push((section, from..end));
            from = end;
        }
        found
    }

    #[test]
    fn the_sections_are_written_in_the_order_of_the_table() {
        let file = sectioned();
        let found: Vec<Section> =
            sections_from(&file.bytes, file.at).into_iter().map(|(section, _)| section).collect();
        // The fixture has every section, so this is the table's order.
        let order: Vec<Section> = sections::every().collect();
        assert_eq!(found, order, "the sections were not written in the table's order");
    }

    /// A tag that names no row of the table is refused, and the refusal names
    /// it, where an older build skipped what it did not know.
    #[test]
    fn a_tag_that_is_no_section_is_refused_by_name() {
        let plain = sectioned().plain;
        let tag = *b"HANIWHAT";
        match read(&mut with_section(plain.clone(), tag, 0, &[]).as_slice()) {
            Err(ProjectError::UnknownSection { tag: found }) => assert_eq!(found, tag),
            Ok(_) => panic!("a section this build does not know was read past"),
            Err(other) => panic!("expected an unknown section, got {other:?}"),
        }
        // Bytes that are no tag at all, at the end of a file, are the same.
        match read(&mut with_section(plain, [0; 8], 0, &[]).as_slice()) {
            Err(ProjectError::UnknownSection { tag }) => assert_eq!(tag, [0; 8]),
            other => panic!("expected an unknown section, got {:?}", other.map(|_| ())),
        }
    }

    #[test]
    fn a_section_that_comes_twice_is_refused() {
        let file = sectioned();
        let found = sections_from(&file.bytes, file.at);
        let (section, last) = found.last().cloned().expect("sections");
        let mut twice = file.bytes.clone();
        twice.extend_from_slice(&file.bytes[last]);
        match read(&mut twice.as_slice()) {
            Err(ProjectError::SectionTwice(found)) => assert_eq!(found, section),
            Ok(_) => panic!("a section read twice"),
            Err(other) => panic!("expected a section twice, got {other:?}"),
        }
    }

    #[test]
    fn sections_out_of_the_tables_order_are_refused() {
        let Sectioned { bytes: sectioned, at, .. } = sectioned();
        let found = sections_from(&sectioned, at);
        // The last first, then the rest: the first of the rest comes before
        // the last in the table.
        let mut swapped = sectioned[..at].to_vec();
        let (_, last) = found.last().cloned().unwrap();
        swapped.extend_from_slice(&sectioned[last]);
        for (_, range) in &found[..found.len() - 1] {
            swapped.extend_from_slice(&sectioned[range.clone()]);
        }
        assert_eq!(swapped.len(), sectioned.len());
        match read(&mut swapped.as_slice()) {
            Err(ProjectError::SectionOutOfOrder(section)) => assert_eq!(section, found[0].0),
            Ok(_) => panic!("sections out of order were read"),
            Err(other) => panic!("expected a section out of order, got {other:?}"),
        }
    }

    /// A length past the row's cap is refused before a byte of it is read,
    /// up to a length of `u64::MAX`, which no reader may add to an offset.
    #[test]
    fn a_length_past_its_cap_is_refused_before_it_is_read() {
        let plain = sectioned().plain;
        for section in sections::every() {
            let cap = section.cap();
            // Nothing but the ceiling bounds the paint: past it, the least
            // that is refused is `charge_tests.rs`'s.
            let past = cap.unwrap_or(2 * MAX_DOCUMENT_BYTES) + 1;
            for length in [past, u64::MAX] {
                let bytes = with_section(plain.clone(), section.tag(), length, &[]);
                match read(&mut bytes.as_slice()) {
                    Err(ProjectError::SectionTooLong {
                        section: got,
                        length: claimed,
                        cap: said,
                    }) => {
                        assert_eq!((got, claimed, Some(said)), (section, length, cap));
                    }
                    Err(ProjectError::TooMuchData { at, limit, .. }) if cap.is_none() => {
                        assert_eq!((at, limit), (Charged::Section(section), MAX_DOCUMENT_BYTES));
                    }
                    Ok(_) => panic!("{section:?}: a length of {length} was read"),
                    Err(other) => panic!("{section:?}, {length}: got {other:?}"),
                }
            }
        }
    }

    /// A file cut anywhere in its sections is refused as cut short: in a tag,
    /// in a length, or in the bytes a length claims.
    #[test]
    fn a_file_cut_anywhere_in_its_sections_is_refused_as_cut_short() {
        let Sectioned { plain, bytes: sectioned, at } = sectioned();
        let sections = sections_from(&sectioned, at);
        for end in at + 1..sectioned.len() {
            let boundary = sections.iter().any(|(_, range)| range.end == end);
            let result = read(&mut &sectioned[..end]);
            if boundary {
                result.unwrap_or_else(|error| panic!("cut after a whole section: {error:?}"));
            } else {
                match result {
                    Err(ProjectError::Truncated) => {}
                    Ok(_) => panic!("a file cut at byte {end} of {} loaded", sectioned.len()),
                    Err(other) => panic!("cut at {end}: expected cut short, got {other:?}"),
                }
            }
        }
        // And a length that claims more than the file holds, at its cap.
        let section = Section::References;
        let bytes = with_section(plain, section.tag(), section.cap().expect("a cap"), &[1, 2, 3]);
        assert!(matches!(read(&mut bytes.as_slice()), Err(ProjectError::Truncated)));
    }

    /// Bytes that are not what this build writes for a section refuse the
    /// file, section by section, where an older build dropped the section and
    /// opened the rest.
    #[test]
    fn a_section_whose_bytes_do_not_decode_is_refused() {
        let plain = sectioned().plain;
        for section in sections::every() {
            let body = [0xff; 5];
            let bytes = with_section(plain.clone(), section.tag(), body.len() as u64, &body);
            match read(&mut bytes.as_slice()) {
                Err(ProjectError::UnreadableSection(found)) => assert_eq!(found, section),
                Ok(_) => panic!("{section:?}: five bytes of 0xff were read as a section"),
                Err(other) => panic!("{section:?}: expected an unreadable section, got {other:?}"),
            }
        }
    }

    /// Compare two volumes brick for brick, so a fixture failure names the
    /// brick rather than saying only that something changed.
    ///
    /// **The mask is compared here rather than in a separate helper beside
    /// every call**, so that every existing round trip check gained the mask
    /// the moment the mask could be saved.
    fn assert_same_bricks(expected: &Volume, found: &Volume) {
        assert_eq!(found.voxel_size(), expected.voxel_size(), "the voxel size changed");
        let mut wanted: Vec<BrickCoord> = expected.brick_coords().collect();
        let mut got: Vec<BrickCoord> = found.brick_coords().collect();
        wanted.sort_unstable();
        got.sort_unstable();
        assert_eq!(wanted, got, "the set of bricks changed");
        for coord in wanted {
            match (expected.brick(coord).expect("listed"), found.brick(coord).expect("listed")) {
                (Brick::Uniform(a), Brick::Uniform(b)) => assert_eq!(a, b, "at {coord:?}"),
                (Brick::Dense(a), Brick::Dense(b)) => {
                    assert_eq!(a.as_slice(), b.as_slice(), "at {coord:?}")
                }
                _ => panic!("the brick at {coord:?} changed kind"),
            }
        }
        assert_same_masks(expected.mask(), found.mask());
    }

    /// Compare two documents body for body, so a failure names the body and
    /// the brick rather than saying only that something changed.
    fn assert_same_document(expected: &Document, found: &Document) {
        assert_eq!(found.voxel_size(), expected.voxel_size(), "the document's lattice changed");
        assert_eq!(found.body_count(), expected.body_count(), "the number of bodies changed");
        assert_eq!(found.node_count(), expected.node_count(), "the number of rows changed");
        assert_eq!(found.active(), expected.active(), "the selection moved");
        assert_eq!(
            found.outline(),
            expected.outline(),
            "the node table came back with a different shape: name, eye, collapse or DEPTH"
        );
        for (before, after) in expected.nodes().iter().zip(found.nodes()) {
            assert_eq!(after.id, before.id, "the ids came back in a different order");
            assert_eq!(after.name, before.name, "{:?} came back renamed", before.id);
            assert_eq!(after.visible, before.visible, "{:?} came back with another eye", before.id);
            match (before.volume(), after.volume()) {
                (Some(before), Some(after)) => assert_same_bricks(before, after),
                (None, None) => {}
                _ => panic!("a row changed between a body and a folder"),
            }
        }
    }

    /// Paint protection over part of a real model, for the round trip that has
    /// to carry it.
    ///
    /// **Anchored on the model's own lowest brick coordinate rather than on the
    /// world origin**, so the patch lands ON geometry whatever bounds the file
    /// happens to have -- a mask over nothing would round trip perfectly while
    /// saying nothing about a mask over a body. The 128-voxel cube is 64 dense
    /// mask bricks, 2 MB, which is a real mask and a bounded cost against a
    /// document of tens of thousands of bricks.
    fn paint_a_mask_over(volume: &mut Volume) {
        let anchor = volume.brick_coords().min().unwrap_or(BrickCoord::new(0, 0, 0)).origin();
        let mask = volume.mask_mut_unrecorded();
        for x in 0..128 {
            for y in 0..128 {
                for z in 0..128 {
                    // Feathered, never a step: every writer of a mask is held
                    // to that, this one included.
                    let value = ((x + y + z) % 256) as u8;
                    mask.write(anchor + IVec3::new(x, y, z), value);
                }
            }
        }
        mask.collapse();
        assert!(!mask.is_free(), "the patch left nothing to save");
    }

    /// What a save and an open of a large document cost, to and from memory.
    /// Printed, not asserted: the instrument for a change on that path.
    ///
    /// ```text
    /// cargo test --release -p hani-core -- --ignored --nocapture what_a_save_and_an_open_cost
    /// ```
    #[test]
    #[ignore = "a measurement, not a test"]
    fn what_a_save_and_an_open_cost() {
        // A ball of 39 mm at 0.1 mm, masked over a corner and painted in two
        // layers over the same, so that every stream and the tail are timed.
        let mut volume = Volume::new(0.1);
        volume.seed_sphere(Vec3::ZERO, 39.0);
        paint_a_mask_over(&mut volume);
        let low = IVec3::splat(-400);
        let high = IVec3::new(0, 400, 400);
        volume.edit_paint(low, high, |_, _, _, _| [200, 40, 40, 255]);
        volume.add_layer("Wash", crate::paint::layers::Blend::Wash).expect("room");
        volume.edit_paint(low, high, |_, _, _, _| [20, 20, 80, 128]);
        let doc = Document::from_volume(volume);
        let state = ProjectState::default();
        let mut bytes = Vec::new();
        write(&mut bytes, &doc, &state).expect("it writes");
        let megabytes = bytes.len() as f64 / (1024.0 * 1024.0);

        let rounds = 5;
        let (mut saves, mut opens) = (Vec::new(), Vec::new());
        for _ in 0..rounds {
            let mut out = Vec::with_capacity(bytes.len());
            let began = web_time::Instant::now();
            write(&mut out, &doc, &state).expect("it writes");
            saves.push(began.elapsed().as_secs_f64() * 1000.0);
            assert!(out == bytes);
            let began = web_time::Instant::now();
            let read = read(&mut out.as_slice()).expect("it reads");
            opens.push(began.elapsed().as_secs_f64() * 1000.0);
            drop(read);
        }
        saves.sort_by(f64::total_cmp);
        opens.sort_by(f64::total_cmp);
        println!(
            "{megabytes:.0} MB, {} bricks: save {:.0} ms median ({:.0} to {:.0}), open {:.0} ms \
             median ({:.0} to {:.0}), {rounds} rounds",
            doc.active_volume().brick_coords().count(),
            saves[rounds / 2],
            saves[0],
            saves[rounds - 1],
            opens[rounds / 2],
            opens[0],
            opens[rounds - 1],
        );
    }
}
