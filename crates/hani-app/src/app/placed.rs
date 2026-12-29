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
//! next insert taken up. The document replaced lets them all go, for their
//! numbers are rows of the next one's (issue 360); before the workbench comes
//! up they are joined.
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

use super::Hani;

/// The bytes of one dense brick of distances.
const DENSE_BRICK_BYTES: f64 = hani_core::BRICK_DIM.pow(3) as f64 * 4.0;

impl Hani {
    /// The furthest from its middle a shape set down by a drag may reach,
    /// in millimetres: see the module's documentation.
    pub(super) fn largest_insert_mm(&self) -> f32 {
        let room = (self.ceiling as f64 - self.doc_stats.resident_bytes as f64).max(0.0) / 16.0;
        let across = hani_core::BRICK_DIM as f64 * f64::from(self.doc.voxel_size());
        let half = across * (room / (48.0 * DENSE_BRICK_BYTES)).sqrt();
        // Never less than a brush: a shape the size of the largest brush
        // always fits.
        (half as f32).max(super::MAX_RADIUS_VOXELS * self.doc.voxel_size())
    }

    /// Place `made` with the body in hand in a folder that combines them,
    /// added or cut; one undo entry.
    pub(super) fn place(&mut self, made: Volume, name: String, cut: bool) {
        let target = self.doc.active();
        if self.doc.node_count() + 2 > hani_core::MAX_NODES {
            self.status =
                "could not place it: the document holds as many rows as it can".to_string();
            return;
        }
        // The folder takes the body's own name, which the bake gives the
        // result: the body is called what it was once the shape is joined.
        // Seen on a screen with "Group 1", which renamed Body 1.
        let folder_name =
            self.doc.node(target).map_or_else(|| self.next_group_name(), |node| node.name.clone());
        let Some((folder, mut changes)) = self.doc.group(target, folder_name) else {
            self.status = format!(
                "could not place it: {} folders deep is as far as the panel goes",
                hani_core::MAX_DEPTH
            );
            return;
        };
        let (Some(at), Some(depth)) =
            (self.doc.index_of(target), self.doc.node(target).map(hani_core::Node::depth))
        else {
            return;
        };
        self.make_room_to_change(made.stats().resident_bytes as u64);
        let id = self.doc.insert_body(at + 1, depth, name.clone(), made);
        changes.push(Change::NodeAdded { at: at + 1, id });
        changes.extend(
            self.doc
                .set_bool_state(folder, BoolState { combines: true, op: BoolOp::Add, blend: 0 }),
        );
        let op = if cut { BoolOp::Cut } else { BoolOp::Add };
        let blend =
            (self.inserts.blend * 2.0).round().clamp(0.0, f32::from(MOST_BLEND_HALVES)) as u8;
        changes.extend(self.doc.set_bool_state(id, BoolState { combines: false, op, blend }));
        // **A cut is made at once.** Placed, a cutter is drawn see-through
        // over the hole it makes until the next press or another brush
        // joins it, and the maintainer, cutting with Alt held, found that
        // in the way on 2026-11-28: "it shows the ghost mesh being
        // subtracted, it should just avoid that as it takes a click to
        // dismiss". So the folder is made and baked in the one step, and
        // one undo takes the cut back. A shape that is added is still
        // placed, to be moved before it is joined.
        if cut {
            changes.extend(self.bake_folder(folder));
            let before = self.history.stats();
            self.history.push(Entry::new(changes));
            self.record_history(before);
            self.unsaved = true;
            self.status = format!("{name} cut from the body");
            self.remesh_dirty();
            // The rows changed: see `finish_placed`.
            self.publish_visibility();
            self.refresh_overlay();
            return;
        }
        let before = self.history.stats();
        self.history.push(Entry::new(changes));
        self.record_history(before);
        self.unsaved = true;
        self.inserts.placed.push(folder);
        // Sculpt's rail has no Transform tool to move it with (issue 269).
        self.status = format!("{name} placed, adding: joined when done");
        self.remesh_dirty();
        // The rows changed: see `finish_placed`.
        self.publish_visibility();
        self.refresh_overlay();
    }

    /// The folder of the shape last placed of those that wait to be joined.
    pub(super) fn waiting_shape(&self) -> Option<NodeId> {
        self.inserts.placed.iter().rev().copied().find(|folder| self.doc.combines(*folder))
    }

    /// Join the shape that waits: the next shape set down, the insert put
    /// away, or the workbench, is what "done" is. More than one waits where
    /// one could not be joined before, and they are joined together, as one
    /// undo entry, the last first: it is in the folder of the one before it.
    pub(super) fn finish_placed(&mut self) {
        let mut changes = Vec::new();
        for folder in self.inserts.placed.clone().into_iter().rev() {
            if self.doc.combines(folder) {
                changes.extend(self.bake_folder(folder));
            }
        }
        if changes.is_empty() {
            return;
        }
        let before = self.history.stats();
        self.history.push(Entry::new(changes));
        self.record_history(before);
        self.unsaved = true;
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
    /// `was_in_hand` is whether one was in hand before it. A shape that could
    /// not be joined still waits, and is asked about once and not after every
    /// message.
    pub(super) fn finish_placed_when_put_away(&mut self, was_in_hand: bool) {
        if was_in_hand && !self.inserting() {
            self.finish_placed();
            let doc = &self.doc;
            self.inserts.placed.retain(|folder| doc.combines(*folder));
        }
    }
}
