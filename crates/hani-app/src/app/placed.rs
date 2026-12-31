// SPDX-License-Identifier: AGPL-3.0-only

//! A shape set down in Sculpt is placed, and joined when done.
//!
//! Asked for by the maintainer on 2026-11-28: "when using the insert brush
//! why not treat it like the transform insert brush but the only difference
//! is that it is unioned (or subtracted) with the target when done."
//!
//! In Transform a shape dragged out is a body of its own. In Sculpt it was
//! joined into the body in hand on the release, where it could no longer be
//! moved. Now, on the release, the shape is a body of its own as in
//! Transform, put with the body it was set down on into a folder that
//! combines them (`app/booleans.rs`): the body the base, the shape added
//! with the brush's soft join. The result is drawn at once. It was to be
//! moved, turned and scaled with the Transform tool, which Sculpt's rail
//! has not offered since the workspaces came (issue 269). It is **joined
//! when done**: the next shape set down, or the insert put away for another
//! brush, bakes the folder into the body (one undo puts the folder back),
//! as does Bake under the list.
//!
//! # What an undo leaves waiting
//!
//! Every folder the insert in hand placed is remembered, past its join too
//! (`AddState::placed`), and one waits while it is there and combines
//! ([`Hani::waiting_shape`]). The history needs no part in it, since no row
//! of a document is ever given another's number: an undo that takes back a
//! join, made by the next press or by Bake, has the shape waiting as it was
//! before (issue 584); one that takes back the shape itself leaves nothing
//! waiting, and the redo that brings it back has it wait again. Forgetting
//! the folder at that undo was tried, and left what the redo brought back in
//! its folder for good, against what Help says of it.
//!
//! An insert put away is done with what it placed, but for a shape that could
//! not be joined, a row of its folder being hidden: that one waits for the
//! next insert taken up **in Sculpt**. In Transform it is neither offered nor
//! joined ([`Hani::joins_here`]): a part set down there is a body of its own,
//! and Place taken up and put down again for the gizmo joined the rows the
//! user was moving into one.
//!
//! **A folder that is no longer as this code left it is the user's own**: a
//! row of it duplicated, one moved in, one taken out or deleted. It does not
//! wait ([`Hani::is_as_placed`]), and is forgotten when the insert is put
//! away. That is read from the rows and not kept as a flag, so that a
//! duplicate undone with the insert still in hand has the shape wait again.
//!
//! The document replaced lets them all go, for their numbers are rows of the
//! next one's (issue 360). Before the workbench comes up, what the insert in
//! hand placed is joined, and what could not be goes aside with the document
//! and comes back with it (`app/workbench.rs`).
//!
//! **A cut, where Ctrl or Alt was held, is not placed: it is made at
//! once**, through the same folder and the same bake, as one undo step. It
//! was placed too at first, its shape drawn see-through over the hole until
//! it was joined, and the maintainer found the ghost in the way the same
//! day ([`Hani::place`]).
//!
//! # The largest shape
//!
//! A drag toward the horizon of a surface goes on for ever, and a shape
//! that size once ran the application out of memory. It was held to 160
//! voxels from its middle. It cannot simply go: building the shape as a
//! body costs memory as its surface grows, and time as its box does. The
//! bound now comes from the memory there is: the largest box whose shell of
//! dense bricks, counted twice over for the band crossing brick faces, fits
//! in a sixteenth of the room left under the volume ceiling. Arithmetic,
//! not measured: a box of half size `h` has `24 h^2` of surface, a dense
//! brick 128 KiB and `s` across, so the shell is `2 * 24 h^2 / s^2 * 128
//! KiB` and `h = s * sqrt(room / (48 * 128 KiB))`. With the whole 6 GiB
//! ceiling free at a 0.25 mm voxel that is 63 mm, 253 voxels, against the
//! 160 it was. Half of the room was tried first: 724 voxels, whose box the
//! tests' drags past the horizon built several at a time until this
//! machine's kernel killed one for memory.

use hani_core::combine::{BoolOp, BoolState, MOST_BLEND_HALVES};
use hani_core::{Change, Entry, NodeId, Volume};

use super::set_down::Goes;
use super::status::Status;
use super::{BodyInHand, Hani};
use crate::message::Workspace;

/// A shape placed: the three rows it was left as, the body and the shape in
/// the folder that combines them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Placed {
    folder: NodeId,
    body: NodeId,
    shape: NodeId,
}

impl Placed {
    /// One made by hand, for a test of what comes after.
    #[cfg(test)]
    pub(super) fn of(folder: NodeId, body: NodeId, shape: NodeId) -> Self {
        Self { folder, body, shape }
    }

    fn rows(self) -> [NodeId; 3] {
        [self.folder, self.body, self.shape]
    }
}

/// The bytes of one dense brick of distances.
const DENSE_BRICK_BYTES: f64 = hani_core::BRICK_DIM.pow(3) as f64 * 4.0;

impl Hani {
    /// The furthest from its middle a shape set down by a drag may reach,
    /// in millimetres: see the module's documentation.
    pub(super) fn largest_insert_mm(&self) -> f32 {
        let room = self.ceiling.saturating_sub(self.charged()) as f64 / 16.0;
        let across = hani_core::BRICK_DIM as f64 * f64::from(self.doc.voxel_size());
        let half = across * (room / (48.0 * DENSE_BRICK_BYTES)).sqrt();
        // Never less than a brush: a shape the size of the largest brush
        // always fits.
        (half as f32).max(super::MAX_RADIUS_VOXELS * self.doc.voxel_size())
    }

    /// Place `made` with the body it was set down on in a folder that combines
    /// them, added or cut; one undo entry. That body is in the document.
    pub(super) fn place(&mut self, made: Volume, goes: Goes) {
        let Goes { name, on: target, cut, blend, .. } = goes;
        let active = self.doc.active();
        // A model's insert may have been put away while it was made
        // (`app/set_down.rs`).
        let no_next_press = self.placing_in().is_none();
        if self.doc.node_count() + 2 > hani_core::MAX_NODES {
            self.status =
                Status::refused("could not place it: the document holds as many rows as it can");
            return;
        }
        // The folder takes the body's own name, which the bake gives the
        // result: the body is called what it was once the shape is joined.
        // Seen on a screen with "Group 1", which renamed Body 1.
        let folder_name =
            self.doc.node(target).map_or_else(|| self.next_group_name(), |node| node.name.clone());
        let Some((folder, mut changes)) = self.doc.group(target, folder_name) else {
            self.status = Status::refused(format!(
                "could not place it: {} folders deep is as far as the panel goes",
                hani_core::MAX_DEPTH
            ));
            return;
        };
        let (Some(at), Some(depth)) =
            (self.doc.index_of(target), self.doc.node(target).map(hani_core::Node::depth))
        else {
            return;
        };
        self.make_room_to_change(hani_core::project::charged_body(&made).total());
        let id = self.doc.insert_body(at + 1, depth, name.clone(), made);
        changes.push(Change::NodeAdded { at: at + 1, id });
        changes.extend(
            self.doc
                .set_bool_state(folder, BoolState { combines: true, op: BoolOp::Add, blend: 0 }),
        );
        let op = if cut { BoolOp::Cut } else { BoolOp::Add };
        let blend = (blend * 2.0).round().clamp(0.0, f32::from(MOST_BLEND_HALVES)) as u8;
        changes.extend(self.doc.set_bool_state(id, BoolState { combines: false, op, blend }));
        // **A cut is made at once.** Placed, a cutter is drawn see-through
        // over the hole it makes until the next press or another brush
        // joins it, and the maintainer, cutting with Alt held, found that
        // in the way on 2026-11-28: "it shows the ghost mesh being
        // subtracted, it should just avoid that as it takes a click to
        // dismiss". So the folder is made and baked in the one step, and
        // one undo takes the cut back. A shape that is added is still
        // placed, to be moved before it is joined.
        //
        // So is one with no next press to join it. Where the bake is refused,
        // the body it was set down on having been hidden since, it waits as any
        // shape that could not be joined, and what is said is why.
        let baked = if cut || no_next_press { self.bake_folder(folder) } else { Vec::new() };
        let joined = !baked.is_empty();
        changes.extend(baked);
        let refused = (cut || no_next_press) && !joined;
        let from = self.body_name(target);
        let (done, says) = match (joined, cut) {
            (false, _) => {
                self.inserts.placed.push(Placed { folder, body: target, shape: id });
                // Sculpt's rail has no Transform tool to move it with (issue 269).
                (format!("placed {name}"), format!("{name} placed, adding: joined when done"))
            }
            (true, true) => {
                (format!("cut {name} from {from}"), format!("{name} cut from the body"))
            }
            (true, false) => {
                (format!("joined {name} to {from}"), format!("{name} joined to the body"))
            }
        };
        let why = refused.then(|| self.status.clone());
        self.commit(Entry::new(changes), BodyInHand::Was(active), done);
        self.status = why.unwrap_or_else(|| Status::told(says));
        self.remesh_dirty();
        // The rows changed: see `finish_placed`.
        self.publish_visibility();
        self.refresh_overlay();
    }

    /// Whether a shape that waits is joined in the workspace that is open:
    /// in all but Transform, where a part set down is a body of its own.
    fn joins_here(&self) -> bool {
        self.desk.now != Workspace::Transform
    }

    /// The document the insert in hand places its shapes in and joins them
    /// to, by its place in [`Hani::documents`]; `None` with nothing in hand
    /// to add, or in Transform.
    pub(super) fn placing_in(&self) -> Option<u64> {
        (self.inserting() && self.joins_here()).then_some(self.documents)
    }

    /// Whether a shape's folder is there as [`Hani::place`] left it: it
    /// combines, and its rows are the three of the shape and those of the
    /// shapes placed over it, each as it was left too, and no others.
    fn is_as_placed(&self, placed: Placed) -> bool {
        let Some(range) = self.doc.subtree_of(placed.folder) else {
            return false;
        };
        let rows = &self.doc.nodes()[range];
        let holds = |id: NodeId| rows.iter().any(|row| row.id == id);
        let mut left = placed.rows().to_vec();
        for over in &self.inserts.placed {
            if over.folder != placed.folder && holds(over.folder) {
                if !self.is_as_placed(*over) {
                    return false;
                }
                left.extend(over.rows());
            }
        }
        left.sort_unstable();
        left.dedup();
        self.doc.combines(placed.folder) && left.len() == rows.len() && left.into_iter().all(holds)
    }

    /// The folder of the shape last placed of those that wait to be joined.
    pub(super) fn waiting_shape(&self) -> Option<NodeId> {
        let waits = |placed: &&Placed| self.joins_here() && self.is_as_placed(**placed);
        self.inserts.placed.iter().rev().find(waits).map(|placed| placed.folder)
    }

    /// How many rows of the document are shapes on their way into a body: of
    /// each shape placed, its folder and itself. One set down while another
    /// could not be joined is placed over it, and each counts.
    pub(super) fn rows_placed(&self) -> usize {
        let on_the_way =
            self.inserts.placed.iter().flat_map(|placed| [placed.folder, placed.shape]);
        on_the_way.filter(|id| self.doc.node(*id).is_some()).count()
    }

    /// Join the shape that waits: the next shape set down, the insert put
    /// away, or the workbench, is what "done" is. More than one waits where
    /// one could not be joined before, and they are joined together, as one
    /// undo entry, the last first: it is in the folder of the one before it,
    /// which is as it was placed once this one is joined.
    pub(super) fn finish_placed(&mut self) {
        if !self.joins_here() {
            return;
        }
        // A shape may have been taken in hand to be moved, and it goes.
        let in_hand = self.doc.active();
        let mut changes = Vec::new();
        let mut name = String::new();
        for placed in self.inserts.placed.clone().into_iter().rev() {
            if self.is_as_placed(placed) {
                // As Bake calls it: the outermost, joined last, is the
                // one that is left.
                name = format!("baked {}", self.body_name(placed.folder));
                changes.extend(self.bake_folder(placed.folder));
            }
        }
        if changes.is_empty() {
            return;
        }
        self.commit(Entry::new(changes), BodyInHand::Was(in_hand), name);
        self.remesh_dirty();
        // **The bake changes the rows**: the folder and the shape go, the
        // body stays. What is drawn, and the mask a pick reads, are indexed
        // by row and brought up to date after every message. Every call of
        // this in the application is inside a message, and no pick was found
        // after it in the same one; but a caller between two messages read
        // them out of step, which `Document::pick`'s debug check caught in a
        // test (issue 218). A release build reads `visible.get(index)` there:
        // no panic, and rows hidden or picked by the mask of the rows as
        // they were. So they are put in step here, before it returns.
        self.publish_visibility();
    }

    /// After every message: an insert put away for another brush is done.
    /// `before` is [`Hani::placing_in`] as it was before the message. A
    /// document put in the place of the one it placed in has nothing of it.
    pub(super) fn finish_placed_when_put_away(&mut self, before: Option<u64>) {
        if before == Some(self.documents) && self.placing_in().is_none() {
            self.done_placing();
        }
    }

    /// The insert in hand is done with what it placed: what waits is joined,
    /// and the rest forgotten. A shape that could not be joined still waits,
    /// and is asked about once and not after every message.
    pub(super) fn done_placing(&mut self) {
        self.finish_placed();
        self.forget_what_does_not_wait();
    }

    /// Forget each shape whose folder is gone, or is the user's own by now.
    pub(super) fn forget_what_does_not_wait(&mut self) {
        let mut kept = self.inserts.placed.clone();
        kept.retain(|placed| self.is_as_placed(*placed));
        self.inserts.placed = kept;
    }
}
