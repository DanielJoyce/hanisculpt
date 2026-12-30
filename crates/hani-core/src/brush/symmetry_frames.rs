// SPDX-License-Identifier: AGPL-3.0-only

//! Symmetry that belongs to a body: which mirror planes are on, how many
//! radial copies round which axis, and the frame the planes and the axis
//! are in, carried with the body when the gizmo moves it.
//!
//! The types are here: [`Symmetry`], its [`SymmetryFrame`], the
//! [`MirrorAxis`] planes and the [`Flip`] that carries a stamp to a twin.
//!
//! Asked for by the maintainer on 2026-11-28: "when you transform a node
//! with the gizmo the symmetry transforms with it (ie symmetry is local to
//! the object not global)", and then, of the settings, which were still one
//! for the session: "Each body should have its own settings. Yes. Just like
//! zbrush". A body starts with its symmetry off and the room's frame; a
//! body made from another takes that one's whole symmetry.
//!
//! A change to the settings is an undo step, [`Change::Symmetry`], asked
//! for by the maintainer: "Make symmetry setting changes undoable too"; so
//! is a move of the frame, [`Change::SymmetryFrame`], which goes with the
//! body's field. Only bodies whose symmetry is not off in the
//! room's frame are held, so a document that never used it holds none and
//! saves no byte for it.
//!
//! The file keeps every body's symmetry in a section of its own,
//! [`crate::project::Section::Symmetry`]: a row for each body whose symmetry
//! is not off in the room's frame.
//!
//! What `body.rs` holds for this: one field on [`Document`] and its value in
//! the two constructors. `undo.rs` has two changes, [`Change::SymmetryFrame`]
//! and [`Change::Symmetry`], and the project's table of sections
//! (`io/project/sections.rs`) writes and reads the section.

use contracts::debug_requires;
use glam::{Quat, Vec3};
use rustc_hash::FxHashMap;

use crate::body::{Document, NodeId};
use crate::brush::Stamp;
use crate::undo::Change;

/// One of the three world planes a stamp can be mirrored across.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MirrorAxis {
    /// Mirror across the plane x = 0.
    X,
    /// Mirror across the plane y = 0.
    Y,
    /// Mirror across the plane z = 0.
    Z,
}

impl MirrorAxis {
    pub const ALL: [MirrorAxis; 3] = [MirrorAxis::X, MirrorAxis::Y, MirrorAxis::Z];

    pub fn label(self) -> &'static str {
        match self {
            MirrorAxis::X => "X",
            MirrorAxis::Y => "Y",
            MirrorAxis::Z => "Z",
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// Which planes every stamp is mirrored across.
///
/// A set rather than a single choice, because the combinations are what make
/// it useful: x and y together give the four way symmetry a face or a wheel
/// wants, and all three give eight way.
///
/// # The centre is a parameter and not a field, and that is deliberate
///
/// [`Symmetry::twins`] takes a `centre: Vec3`
/// rather than reading one from here, so the mirror plane is a property of the
/// call and not of the switch. **The value passed today is always the lattice
/// origin**, which is what this type meant before the parameter existed and
/// what the interface has always drawn.
///
/// The reason it is not a field is that the axis and the centre must have the
/// same scope. This set is global -- one switch for the whole document -- and a
/// global switch whose plane came from the selection would make "X on" a
/// different physical plane depending on which row is highlighted, with the
/// only evidence on screen a translucent patch. The day the axis becomes
/// per-body, the centre moves with it, and the parameter is what makes that a
/// change to the callers rather than to every mirroring formula.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Symmetry {
    enabled: [bool; 3],
    /// How many copies go round the radial axis, the stamp's own among
    /// them: nought or one is no radial symmetry. Up to [`Symmetry::MAX_RADIAL`].
    /// Asked for by the maintainer on 2026-11-28: "radial symmetry with a
    /// configurable number".
    radial: u8,
    /// The axis the radial copies turn about, through the frame's origin.
    radial_axis: MirrorAxis,
    /// Where the planes and the axis are: the body's own frame, so that they
    /// move and turn with it. See [`SymmetryFrame`].
    frame: SymmetryFrame,
}

impl Default for Symmetry {
    fn default() -> Self {
        Self::OFF
    }
}

/// Where a body's symmetry is: an origin and a turn, the planes and the
/// radial axis being the frame's own X, Y and Z through its origin.
///
/// The identity is the world's planes through the lattice origin, which is
/// what every body has until the gizmo moves it; the gizmo then carries the
/// frame with the body (`app/symmetry_frame.rs`), so that a body turned on
/// its side is still mirrored across its own middle. Asked for by the
/// maintainer on 2026-11-28: "when you transform a node with the gizmo the
/// symmetry transforms with it (ie symmetry is local to the object not
/// global)".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SymmetryFrame {
    pub origin: Vec3,
    pub rotation: glam::Quat,
}

impl SymmetryFrame {
    pub const IDENTITY: SymmetryFrame =
        SymmetryFrame { origin: Vec3::ZERO, rotation: glam::Quat::IDENTITY };

    /// A world point in the frame's own coordinates.
    pub fn to_local(self, at: Vec3) -> Vec3 {
        self.rotation.inverse() * (at - self.origin)
    }

    /// The frame after a similarity: the origin carried, the turn added.
    /// Scale has no place in a frame and is left out.
    pub fn moved(self, placement: crate::similarity::Similarity) -> Self {
        Self {
            origin: placement.transform_point(self.origin),
            rotation: (placement.rotation * self.rotation).normalize(),
        }
    }

    /// The frame in a document made `factor` times its size.
    pub(crate) fn rescaled(self, factor: f32) -> Self {
        Self { origin: self.origin * factor, ..self }
    }
}

impl Default for SymmetryFrame {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// How far from 0 or from 1 an entry of a copy's map may be and still be
/// that, a rounding away: eight times what f32 rounds 1 by. A quarter turn's
/// cosine is -4.4e-8 there, and a body's own frame, turned through and back,
/// adds a few of those. The nearest any count of copies up to
/// [`Symmetry::MAX_RADIAL`] comes to it is a sine of 0.1, so nothing that is a
/// turn of its own is taken for an axis; and an axis as far off as this ends
/// half a micron out at half a metre (arithmetic). A quarter made of many
/// free turns can be further off, 1.9e-6 as found in review, and stays as it
/// is: a pattern is right there all the same, being read voxel for voxel
/// (`Back::point`, `brush/pattern.rs`), as long as the copy lands within a
/// thousandth of a voxel of one.
const OFF_AN_AXIS: f32 = 8.0 * f32::EPSILON;

/// `linear` with what is an axis but for rounding made one, exactly: a
/// quarter turn then takes voxels to voxels to the bit, and the edge of a
/// pattern's cell that falls on a voxel falls on its image (issue 605). Any
/// other entry is as it was, to the bit.
fn exact(mut linear: glam::Mat3) -> glam::Mat3 {
    for column in 0..3 {
        let along = linear.col_mut(column);
        for entry in 0..3 {
            // A nought keeps the sign it has.
            if along[entry] != 0.0 && along[entry].abs() < OFF_AN_AXIS {
                along[entry] = 0.0;
            }
        }
        for entry in 0..3 {
            let others = along[(entry + 1) % 3] == 0.0 && along[(entry + 2) % 3] == 0.0;
            if others && (along[entry].abs() - 1.0).abs() < OFF_AN_AXIS {
                along[entry] = along[entry].signum();
            }
        }
    }
    linear
}

/// One copy of a stamp: an isometry, a reflection, a turn, or both, about the
/// symmetry's frame.
///
/// A position takes the whole map, `linear * at + offset`, and a direction (a
/// surface normal, a stroke tangent, a Move drag vector) takes the linear
/// part alone. Splitting it that way is the whole reason this is a type: a
/// direction mapped through [`Flip::point`] would be silently right while the
/// frame is at the lattice origin and wrong the day it is not.
///
/// It was a sign per axis and an offset while the only copies were mirrors
/// across the world's planes; a radial copy is a turn, and a body's frame can
/// be turned, so it is a matrix now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flip {
    /// Orthonormal: a turn, a reflection, or one of each.
    pub linear: glam::Mat3,
    /// What a mapped position picks up from the frame's origin.
    pub offset: Vec3,
}

impl Flip {
    /// The copy that is not a copy: the stamp's own place, first of every
    /// [`Twins`].
    pub const IDENTITY: Flip = Flip { linear: glam::Mat3::IDENTITY, offset: Vec3::ZERO };

    /// A reflection across the planes through `about` that `sign` turns
    /// over: -1 on each mirrored axis, 1 on the rest.
    pub fn mirror(sign: Vec3, about: Vec3) -> Self {
        let linear = glam::Mat3::from_diagonal(sign);
        Flip { linear, offset: about - linear * about }
    }

    /// Where a world position lands.
    #[inline]
    pub fn point(self, at: Vec3) -> Vec3 {
        self.linear * at + self.offset
    }

    /// Where a direction turns. No offset: a direction has no position.
    #[inline]
    pub fn direction(self, along: Vec3) -> Vec3 {
        self.linear * along
    }

    /// The copy that undoes this one: `self.inverse().point(self.point(p))`
    /// is `p`, to within rounding. An orthonormal map's inverse is its
    /// transpose.
    pub fn inverse(self) -> Flip {
        let linear = self.linear.transpose();
        Flip { linear, offset: -(linear * self.offset) }
    }

    /// `self` after `first`: where `first` takes a point, and then `self`.
    pub fn after(self, first: Flip) -> Flip {
        Flip { linear: self.linear * first.linear, offset: self.point(first.offset) }
    }

    /// A stamp carried to this copy's place. Its surface normal and the
    /// direction the stroke is travelling turn with it: a twin that kept the
    /// original tangent would comb its pattern, and drag its material, the
    /// wrong way round. It keeps the copy it was carried by, through which
    /// its pattern is read (issue 432).
    #[inline]
    pub fn carry(self, stamp: &Stamp) -> Stamp {
        Stamp {
            centre: self.point(stamp.centre),
            normal: self.direction(stamp.normal),
            surface: stamp.surface.turned(self),
            tangent: self.direction(stamp.tangent),
            twin: self.after(stamp.twin),
            ..*stamp
        }
    }
}

/// Every place a stamp goes under a [`Symmetry`], each once, the stamp's
/// own first: what [`Symmetry::twins`] gives. A slice of [`Flip`]s.
#[derive(Debug, Clone, Copy)]
pub struct Twins {
    flips: [Flip; Symmetry::MAX_TWINS],
    len: usize,
}

impl std::ops::Deref for Twins {
    type Target = [Flip];

    fn deref(&self) -> &[Flip] {
        &self.flips[..self.len]
    }
}

impl Twins {
    /// The copies alone, the stamp's own place left out: for what is laid
    /// beside an original the caller already has, a cutter or a sketch line.
    pub fn copies(&self) -> &[Flip] {
        &self[1..]
    }

    /// `stamp` carried to each place, each knowing the copy that carried it
    /// ([`Stamp::twin`]). The first is `stamp` itself, untouched, and not the
    /// identity applied to it, which could turn a -0.0 to a 0.0.
    pub fn stamps<'a>(&'a self, stamp: &'a Stamp) -> impl Iterator<Item = Stamp> + 'a {
        std::iter::once(*stamp).chain(self.copies().iter().map(|flip| flip.carry(stamp)))
    }
}

impl Symmetry {
    /// No mirroring at all.
    pub const OFF: Symmetry = Symmetry {
        enabled: [false; 3],
        radial: 0,
        radial_axis: MirrorAxis::Y,
        frame: SymmetryFrame::IDENTITY,
    };

    /// Mirroring across x = 0 only, which is the common case and the one the
    /// application starts every other feature's tests from.
    pub const X: Symmetry = Symmetry { enabled: [true, false, false], ..Self::OFF };

    /// The most radial copies, the stamp's own among them.
    pub const MAX_RADIAL: u8 = 16;

    /// The most places a stamp can go, its own among them: fifteen turns of
    /// all three planes (arithmetic, by the table at [`Symmetry::twins`]: an
    /// odd count keeps every turn, so 15 x 8 = 120; an even count with all
    /// three planes keeps half its turns, so at most 16 x 8 / 2 = 64).
    pub const MAX_TWINS: usize = 120;

    pub fn is_off(self) -> bool {
        self.enabled.iter().all(|on| !on) && self.radial <= 1
    }

    /// Whether any plane is on, whatever the radial copies.
    pub fn mirrors_any(self) -> bool {
        self.enabled.iter().any(|on| *on)
    }

    pub fn axis(self, axis: MirrorAxis) -> bool {
        self.enabled[axis.index()]
    }

    pub fn with_axis(mut self, axis: MirrorAxis, on: bool) -> Self {
        self.enabled[axis.index()] = on;
        self
    }

    pub fn toggled(self, axis: MirrorAxis) -> Self {
        self.with_axis(axis, !self.axis(axis))
    }

    /// How many radial copies, the stamp's own among them: one when off.
    pub fn radial(self) -> u8 {
        self.radial.max(1)
    }

    /// The axis the radial copies turn about.
    pub fn radial_axis(self) -> MirrorAxis {
        self.radial_axis
    }

    /// With `copies` radial copies about `axis`, held to [`Self::MAX_RADIAL`].
    pub fn with_radial(mut self, copies: u8, axis: MirrorAxis) -> Self {
        self.radial = copies.clamp(1, Self::MAX_RADIAL);
        self.radial_axis = axis;
        self
    }

    /// The frame the planes and the axis are in.
    pub fn frame(self) -> SymmetryFrame {
        self.frame
    }

    /// The same symmetry in another frame: a body's own.
    pub fn in_frame(mut self, frame: SymmetryFrame) -> Self {
        self.frame = frame;
        self
    }

    /// The same in a document made `factor` times its size.
    pub(crate) fn rescaled(self, factor: f32) -> Self {
        self.in_frame(self.frame.rescaled(factor))
    }

    /// Every place a stamp goes, each once: the stamp's own first, as
    /// [`Flip::IDENTITY`] to the bit, then each copy, in the frame, its
    /// origin moved by `centre`: `frame * turn_k * mirror_c * frame^-1`, what
    /// is an axis but for rounding made one ([`exact`]), for
    /// the turns k of the radial count n and each set c of the enabled
    /// planes, k outermost. Every loop over a symmetry's copies walks this,
    /// in the engine and in the application (issue 438).
    ///
    /// **Each place once (issue 287).** The copies are a group, and two of
    /// its words name one map when `mirror_c' * mirror_c = turn_(k'-k)`. A
    /// set of mirrors is a turn about the radial axis only when it is the
    /// two planes the axis lies in, which is half a turn, and half a turn
    /// is one of the n only when n is even. So the copies repeat exactly
    /// when n is even and both planes through the axis are on, and then
    /// `(k + n/2, c xor through)` is `(k, c)` again: the turns from n/2 on
    /// are not walked. Decided by that arithmetic and not by comparing
    /// matrices, whose rounding makes the repeat differ in the last bits.
    /// What is kept is computed as it always was, in the order it always
    /// was. The count is the order of the group:
    ///
    /// | Radial n | Planes through the axis | Places, with p planes on |
    /// |---|---|---|
    /// | any | not both on | n x 2^p |
    /// | odd | both on | n x 2^p |
    /// | even | both on | n x 2^p / 2 |
    ///
    /// So 16 round Y with X, Y and Z is 64 places, which were 128 with each
    /// twice; 15 with all three is the most, [`Self::MAX_TWINS`].
    ///
    /// A stamp landing on a mirror plane is still applied twice at nearly
    /// the same place, by two different copies. That is deliberate: the two
    /// falloffs overlap smoothly, whereas suppressing the twin near the
    /// plane would put a visible step in the stroke strength exactly where
    /// the user is trying to work.
    ///
    /// A fixed array and not a `Vec`: this runs once a stamp, and a stroke
    /// lays down thousands.
    #[debug_requires(centre.is_finite(), "a symmetry about a centre that is not a place")]
    #[contracts::debug_ensures(ret[0] == Flip::IDENTITY, "the stamp's own place is not first")]
    pub fn twins(self, centre: Vec3) -> Twins {
        let origin = self.frame.origin + centre;
        let turn = glam::Mat3::from_quat(self.frame.rotation);
        let back = turn.transpose();
        let axis = match self.radial_axis {
            MirrorAxis::X => Vec3::X,
            MirrorAxis::Y => Vec3::Y,
            MirrorAxis::Z => Vec3::Z,
        };
        let copies = self.radial();
        let along = self.radial_axis.index();
        let half_turn_is_mirrored =
            copies.is_multiple_of(2) && (0..3).all(|index| index == along || self.enabled[index]);
        let turns = if half_turn_is_mirrored { copies / 2 } else { copies };
        let mut twins = Twins { flips: [Flip::IDENTITY; Self::MAX_TWINS], len: 1 };
        for k in 0..turns {
            let spin = glam::Mat3::from_axis_angle(
                axis,
                std::f32::consts::TAU * f32::from(k) / f32::from(copies),
            );
            // Each combination is a bit per axis; 0 with no turn is the
            // stamp's own, which is first already.
            for combination in 0..8usize {
                if k == 0 && combination == 0 {
                    continue;
                }
                let flips = |index: usize| combination & (1 << index) != 0;
                if (0..3).any(|index| flips(index) && !self.enabled[index]) {
                    continue;
                }
                let mut sign = Vec3::ONE;
                for index in 0..3 {
                    if flips(index) {
                        sign[index] = -1.0;
                    }
                }
                let local = spin * glam::Mat3::from_diagonal(sign);
                let linear = exact(turn * local * back);
                twins.flips[twins.len] = Flip { linear, offset: origin - linear * origin };
                twins.len += 1;
            }
        }
        twins
    }

    /// The enabled planes as "Off", "X", or "XZ", and the radial copies.
    pub fn label(self) -> String {
        let planes: String = MirrorAxis::ALL
            .into_iter()
            .filter(|axis| self.axis(*axis))
            .map(|axis| axis.label())
            .collect();
        match (planes.is_empty(), self.radial()) {
            (true, 1) => "Off".to_string(),
            (false, 1) => planes,
            (true, copies) => format!("{copies} round {}", self.radial_axis.label()),
            (false, copies) => format!("{planes}, {copies} round {}", self.radial_axis.label()),
        }
    }
}

/// A row of the section: its place in the table (u32 LE), the planes (a bit
/// each, X first), the radial copies, the radial axis, and the frame as seven
/// f32 LE.
const ROW_BYTES: usize = 4 + 3 + 7 * 4;

/// The most the section can hold: a count and a row for every node.
pub const MOST_SECTION_BYTES: u64 = 4 + ROW_BYTES as u64 * crate::body::MAX_NODES as u64;

/// Each body's symmetry, where it is not off in the room's frame.
#[derive(Debug, Clone, Default)]
pub struct Frames {
    frames: FxHashMap<NodeId, Symmetry>,
}

impl Frames {
    /// Every frame in a document made `factor` times its size.
    pub(crate) fn rescale(&mut self, factor: f32) {
        for symmetry in self.frames.values_mut() {
            *symmetry = symmetry.rescaled(factor);
        }
    }
}

/// Whether a symmetry is the one a body starts with. The radial axis
/// counts though the copies are off: it is the choice the next copies take.
fn is_default(symmetry: &Symmetry) -> bool {
    symmetry.is_off()
        && symmetry.frame() == SymmetryFrame::IDENTITY
        && symmetry.radial_axis() == Symmetry::OFF.radial_axis()
}

impl Document {
    /// A body's symmetry: off, in the room's frame, until it is set.
    pub fn symmetry(&self, id: NodeId) -> Symmetry {
        self.frames.frames.get(&id).copied().unwrap_or(Symmetry::OFF)
    }

    /// A body's frame: the room's until the gizmo has moved it.
    pub fn symmetry_frame(&self, id: NodeId) -> SymmetryFrame {
        self.symmetry(id).frame()
    }

    /// Set a body's planes and radial copies from `settings`, keeping its
    /// frame, and answer the change that puts them back: `None` when nothing
    /// changes or the row is not a body here. A caller that keeps the change
    /// makes it an undo step; one that drops it (a plane turned off because
    /// the body no longer reaches it) does not.
    pub fn set_symmetry_settings(&mut self, id: NodeId, settings: Symmetry) -> Option<Change> {
        if !self.node(id).is_some_and(|node| node.is_body()) {
            return None;
        }
        let before = self.symmetry(id);
        let after = settings.in_frame(before.frame());
        if before == after {
            return None;
        }
        self.put_symmetry(id, after);
        Some(Change::Symmetry { id, symmetry: before })
    }

    /// A body's whole symmetry, frame and all, as it comes from a file or
    /// from the body a new one was made from. Not an undo step.
    pub fn put_symmetry(&mut self, id: NodeId, symmetry: Symmetry) {
        if is_default(&symmetry) {
            self.frames.frames.remove(&id);
        } else {
            self.frames.frames.insert(id, symmetry);
        }
    }

    /// Set a body's frame, and the change that puts it back; `None` when
    /// nothing changes or the row is not a body here.
    pub fn set_symmetry_frame(&mut self, id: NodeId, frame: SymmetryFrame) -> Option<Change> {
        if !self.node(id)?.is_body() {
            return None;
        }
        let before = self.symmetry_frame(id);
        if before == frame {
            return None;
        }
        self.put_symmetry_frame(id, frame);
        Some(Change::SymmetryFrame { id, frame: before })
    }

    /// Put a frame on a row and answer the one it had. The room's frame is
    /// held as no entry at all.
    pub(crate) fn put_symmetry_frame(&mut self, id: NodeId, frame: SymmetryFrame) -> SymmetryFrame {
        let before = self.symmetry(id);
        self.put_symmetry(id, before.in_frame(frame));
        before.frame()
    }
}

/// The section for a document: for each body whose symmetry is not off in
/// the room's frame, its place in the table and its symmetry. `None` where
/// there is none, so that such a document gains no byte.
pub(crate) fn encode(doc: &Document) -> Option<Vec<u8>> {
    let rows: Vec<(u32, Symmetry)> = doc
        .nodes()
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            let symmetry = doc.symmetry(node.id);
            (!is_default(&symmetry)).then_some((index as u32, symmetry))
        })
        .collect();
    if rows.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(4 + rows.len() * ROW_BYTES);
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    for (index, symmetry) in rows {
        out.extend_from_slice(&index.to_le_bytes());
        let planes = MirrorAxis::ALL
            .into_iter()
            .enumerate()
            .fold(0u8, |bits, (bit, axis)| bits | (u8::from(symmetry.axis(axis)) << bit));
        out.push(planes);
        out.push(symmetry.radial());
        out.push(axis_code(symmetry.radial_axis()));
        let frame = symmetry.frame();
        let numbers = [
            frame.origin.x,
            frame.origin.y,
            frame.origin.z,
            frame.rotation.x,
            frame.rotation.y,
            frame.rotation.z,
            frame.rotation.w,
        ];
        for number in numbers {
            out.extend_from_slice(&number.to_le_bytes());
        }
    }
    Some(out)
}

/// Every body's symmetry the section holds, by its place in the table, or
/// `None` where the bytes are not a section this build writes: cut short,
/// longer than their rows, a row past the table, two rows for one place, or
/// more rows than there can be nodes. A frame that cannot be one (a number
/// that is not finite, a turn that is not near a unit quaternion) is left
/// the room's and the settings beside it kept: a frame is where the planes
/// are, not the sculpt, and the switches are only switches.
pub(crate) fn decode(bytes: &[u8], rows: usize) -> Option<Vec<(usize, Symmetry)>> {
    let (count, mut rest) = bytes.split_first_chunk::<4>()?;
    let count = u32::from_le_bytes(*count) as usize;
    if count > crate::body::MAX_NODES.min(rows) || rest.len() != count * ROW_BYTES {
        return None;
    }
    let mut out: Vec<(usize, Symmetry)> = Vec::with_capacity(count);
    for _ in 0..count {
        let (row, after) = rest.split_first_chunk::<ROW_BYTES>()?;
        rest = after;
        let index = u32::from_le_bytes([row[0], row[1], row[2], row[3]]) as usize;
        if index >= rows || out.iter().any(|(seen, _)| *seen == index) {
            return None;
        }
        let (planes, copies, axis) = (row[4], row[5], row[6]);
        let number = |at: usize| {
            let at = 7 + at * 4;
            f32::from_le_bytes([row[at], row[at + 1], row[at + 2], row[at + 3]])
        };
        let origin = Vec3::new(number(0), number(1), number(2));
        let rotation = Quat::from_xyzw(number(3), number(4), number(5), number(6));
        let unit = (rotation.length() - 1.0).abs() < 1.0e-3;
        let frame = if origin.is_finite() && rotation.is_finite() && unit {
            SymmetryFrame { origin, rotation: rotation.normalize() }
        } else {
            SymmetryFrame::IDENTITY
        };
        let axis = MirrorAxis::ALL.get(usize::from(axis)).copied().unwrap_or(MirrorAxis::Y);
        let symmetry = MirrorAxis::ALL
            .into_iter()
            .enumerate()
            .fold(Symmetry::OFF, |set, (bit, plane)| set.with_axis(plane, planes & (1 << bit) != 0))
            .with_radial(copies, axis)
            .in_frame(frame);
        out.push((index, symmetry));
    }
    Some(out)
}

/// An axis as the file keeps it: 0, 1 or 2 for X, Y or Z.
fn axis_code(axis: MirrorAxis) -> u8 {
    MirrorAxis::ALL.iter().position(|each| *each == axis).unwrap_or(1) as u8
}

#[cfg(test)]
#[path = "symmetry_tests.rs"]
pub(crate) mod symmetry_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::similarity::Similarity;

    fn turned() -> SymmetryFrame {
        SymmetryFrame {
            origin: Vec3::new(4.0, -2.0, 7.5),
            rotation: Quat::from_rotation_y(0.7) * Quat::from_rotation_x(-0.3),
        }
    }

    /// A body starts in the room's frame, a frame set is held and undone,
    /// and the room's frame set again holds nothing.
    #[test]
    fn a_frame_is_set_undone_and_the_rooms_holds_nothing() {
        let mut doc = Document::new(0.5);
        let body = doc.active();
        assert_eq!(doc.symmetry_frame(body), SymmetryFrame::IDENTITY);
        let mut history = crate::undo::History::new(crate::DEFAULT_HISTORY_BUDGET);
        let change = doc.set_symmetry_frame(body, turned()).expect("a change");
        history.push(crate::undo::Entry::new(vec![change]));
        assert_eq!(doc.symmetry_frame(body), turned());
        assert!(doc.set_symmetry_frame(body, turned()).is_none(), "nothing changed");
        let visible = vec![true; doc.node_count()];
        let _ = history.undo(&mut doc, &visible);
        assert_eq!(doc.symmetry_frame(body), SymmetryFrame::IDENTITY);
        assert!(doc.frames.frames.is_empty(), "the room's frame is held as nothing");
        let _ = history.redo(&mut doc, &visible);
        assert_eq!(doc.symmetry_frame(body), turned());
    }

    /// A frame moved by a placement carries its origin as a point does and
    /// adds the turn; the scale has no say.
    #[test]
    fn a_frame_moves_with_its_placement() {
        let placement = Similarity {
            rotation: Quat::from_rotation_z(0.4),
            scale: Vec3::splat(2.0),
            translation: Vec3::new(1.0, 2.0, 3.0),
        };
        let moved = turned().moved(placement);
        assert!(moved.origin.distance(placement.transform_point(turned().origin)) < 1.0e-5);
        let expected = placement.rotation * turned().rotation;
        assert!(moved.rotation.angle_between(expected) < 1.0e-5);
        // A plane through the frame still passes through the moved body's
        // point that was on it.
        let on_plane = turned().origin + turned().rotation * Vec3::new(0.0, 3.0, -1.0);
        let local = moved.to_local(placement.transform_point(on_plane));
        assert!(local.x.abs() < 1.0e-4, "the point left the X plane: {local}");
    }

    /// A whole file keeps each body's own symmetry, settings and frame, and
    /// a file whose bodies have none has no section for it.
    #[test]
    fn a_file_keeps_each_bodys_symmetry() {
        let mut doc = Document::new(0.5);
        let first = doc.active();
        let second = doc.add_body("Second", crate::Volume::new(0.5));
        let mirrored = Symmetry::X.with_axis(MirrorAxis::Z, true).in_frame(turned());
        let radial = Symmetry::OFF.with_radial(6, MirrorAxis::Z);
        doc.put_symmetry(first, mirrored);
        doc.put_symmetry(second, radial);
        let mut bytes = Vec::new();
        crate::project::write(&mut bytes, &doc, &Default::default()).expect("written");
        let (back, _) = crate::project::read(&mut bytes.as_slice()).expect("read");
        let ids: Vec<NodeId> = back.nodes().iter().map(|node| node.id).collect();
        let read = back.symmetry(ids[0]);
        assert!(read.axis(MirrorAxis::X) && read.axis(MirrorAxis::Z) && !read.axis(MirrorAxis::Y));
        assert_eq!(read.radial(), 1);
        assert!(read.frame().origin.distance(turned().origin) < 1.0e-6, "{read:?}");
        assert!(read.frame().rotation.angle_between(turned().rotation) < 1.0e-5);
        let read = back.symmetry(ids[1]);
        assert_eq!((read.radial(), read.radial_axis()), (6, MirrorAxis::Z));
        assert!(!read.mirrors_any());

        let plain = Document::new(0.5);
        let mut bytes = Vec::new();
        crate::project::write(&mut bytes, &plain, &Default::default()).expect("written");
        let tag = crate::project::Section::Symmetry.tag();
        assert!(!bytes.windows(tag.len()).any(|window| window == tag), "a section for nothing");
        let (back, _) = crate::project::read(&mut bytes.as_slice()).expect("read");
        assert!(back.symmetry(back.active()).is_off());
    }

    /// Settings set on a body keep its frame, are undone and redone without
    /// moving it, are refused on a folder, and a body set back to off in the
    /// room's frame holds nothing.
    #[test]
    fn settings_keep_the_frame_and_off_holds_nothing() {
        let mut doc = Document::new(0.5);
        let body = doc.active();
        doc.set_symmetry_frame(body, turned());
        let mut history = crate::undo::History::new(crate::DEFAULT_HISTORY_BUDGET);
        let change = doc.set_symmetry_settings(body, Symmetry::X).expect("a change");
        history.push(crate::undo::Entry::new(vec![change]));
        assert!(doc.symmetry(body).axis(MirrorAxis::X));
        assert_eq!(doc.symmetry_frame(body), turned(), "the settings moved the frame");
        assert!(doc.set_symmetry_settings(body, Symmetry::X).is_none(), "nothing changed");
        let visible = vec![true; doc.node_count()];
        let _ = history.undo(&mut doc, &visible);
        assert!(doc.symmetry(body).is_off(), "the undo left the plane on");
        assert_eq!(doc.symmetry_frame(body), turned(), "the undo moved the frame");
        let _ = history.redo(&mut doc, &visible);
        assert!(doc.symmetry(body).axis(MirrorAxis::X), "the redo did not put it back");
        let (folder, _) = doc.group(body, "Folder").expect("room for a folder");
        assert!(doc.set_symmetry_settings(folder, Symmetry::X).is_none(), "a folder took settings");
        doc.set_symmetry_settings(body, Symmetry::OFF);
        doc.set_symmetry_frame(body, SymmetryFrame::IDENTITY);
        assert!(doc.frames.frames.is_empty());
    }

    /// The section round trips each body's symmetry, says nothing for a
    /// document with none, leaves a frame that cannot be one the room's, and
    /// refuses bytes that are not a section this build writes.
    #[test]
    fn the_section_round_trips_and_refuses_what_it_did_not_write() {
        let mut doc = Document::new(0.5);
        let body = doc.active();
        assert!(encode(&doc).is_none());
        doc.put_symmetry(body, Symmetry::X.with_radial(6, MirrorAxis::Z).in_frame(turned()));
        let bytes = encode(&doc).expect("a symmetry is set");
        let rows = decode(&bytes, 1).expect("what was written");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].0, 0);
        assert_eq!((rows[0].1.radial(), rows[0].1.radial_axis()), (6, MirrorAxis::Z));
        assert!(rows[0].1.frame().origin.distance(turned().origin) < 1.0e-6);
        // Not a unit turn: the frame is the room's and the switches kept.
        let mut broken = bytes.clone();
        let w = 4 + 7 + 6 * 4;
        broken[w..w + 4].copy_from_slice(&3.0f32.to_le_bytes());
        let rows = decode(&broken, 1).expect("a frame is repaired, not refused");
        assert_eq!(rows[0].1.frame(), SymmetryFrame::IDENTITY);
        assert!(rows[0].1.axis(MirrorAxis::X));
        // Out of the table, cut short, longer than its rows, a count past
        // the table, and nothing at all: each refused.
        assert!(decode(&bytes, 0).is_none(), "a row past the table");
        assert!(decode(&bytes[..bytes.len() - 1], 1).is_none(), "cut short");
        let mut long = bytes.clone();
        long.push(0);
        assert!(decode(&long, 1).is_none(), "a byte past the rows");
        let mut many = bytes.clone();
        many[..4].copy_from_slice(&2u32.to_le_bytes());
        assert!(decode(&many, 1).is_none(), "more rows than the table");
        assert!(decode(&[], 1).is_none());
        // The same place twice.
        let mut twice = 2u32.to_le_bytes().to_vec();
        twice.extend_from_slice(&bytes[4..]);
        twice.extend_from_slice(&bytes[4..]);
        assert!(decode(&twice, 2).is_none(), "two rows for one place");
    }
}
