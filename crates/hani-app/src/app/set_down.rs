// SPDX-License-Identifier: AGPL-3.0-only

//! What a drag of an insert has made, put in the document: placed in Sculpt
//! (`app/placed.rs`), or as a body of its own; and a model, which is made for
//! that beside the window. Issue 230.
//!
//! A model made from a mesh is made again from its exemplar at the size it was
//! dragged to, which for one of 300,000 triangles is seconds. It was done at
//! the release, on the thread that draws. It is a long work now
//! (`app/long_work.rs`): the shape stays drawn as the drag had it, the status
//! line says how far it is, and it is put in the document whole when it is
//! made. To put the coarse making in at once and the fine one in its place
//! later was the other way, and would have needed a second writer of the undo
//! entry, and an answer for each thing done to the shape meanwhile.
//!
//! So what is done meanwhile is done to the document without it, and is kept:
//! the body it was dragged out on may be sculpted, painted, or undone a step,
//! and the shape comes to it where the drag had it, as an undo entry after
//! those. That body gone, nothing is placed and the status line says so. The
//! insert put away meanwhile, or Transform open, there is no next press to
//! join it, and it is joined as it lands.

use std::sync::Arc;

use glam::Vec3;
use hani_core::{Change, Entry, NodeId, Volume, solid};

use super::adding::{Piece, with_solids};
use super::long_work::{Of, Ticket, Words, made_then_meshed};
use super::maps::MapName;
use super::models::{self, Ready};
use super::{BodyInHand, Hani};
use hani_core::mesh::MeshedAhead;

/// How a model's thousandths go: to its field, to the body made of that and
/// its mirrors, and the rest to the meshes.
const TO_THE_FIELD: u32 = 600;
const TO_THE_BODY: u32 = 850;

/// Where what a drag made goes, as things were at the release.
pub(super) struct Goes {
    pub name: String,
    /// The body it was dragged out on.
    pub on: NodeId,
    /// As a body of its own, and not placed.
    pub separate: bool,
    pub cut: bool,
    /// The soft join, in voxels.
    pub blend: f32,
}

/// A model on its way into the document, drawn meanwhile as the drag had it.
pub(super) struct OnItsWay {
    ticket: Ticket,
    shown: Vec<[Vec3; 3]>,
    cut: bool,
    of_the_piece: bool,
}

impl Hani {
    /// Make the model `name` for the `pieces` of a drag, beside the window, and
    /// put it in the document when it is made.
    pub(super) fn set_down_beside(
        &mut self,
        name: MapName,
        pieces: Vec<Piece>,
        shown: Vec<[Vec3; 3]>,
        goes: Goes,
    ) {
        let Some(lent) = self.inserts.lent.clone() else {
            return;
        };
        // Refused at the press, and no work begins under a drag.
        if self.still_at_long_work() {
            return;
        }
        let twins = self.framed_symmetry().twins(super::MIRROR_CENTRE);
        let voxel_size = self.doc.voxel_size();
        let room = self.read_room();
        let held = self.inserts.held;
        let cut = goes.cut;
        // Placed, it is in a folder that combines, whose result is meshed as it
        // lands.
        let ahead = self.meshing_ahead().filter(|_| goes.separate);
        let words = Words {
            doing: format!("setting down {}", goes.name),
            not_done: format!("{} not set down", goes.name),
            stopped: "its making stopped",
            changed: "the whole model was replaced, turned or scaled",
        };
        let begun = self.begin_long_work(words, Of::NewBody, move |progress| {
            let (making, meshing) = made_then_meshed(ahead, TO_THE_BODY);
            // One of the model's voxels to one of the document's.
            let half = pieces.iter().find_map(|piece| match piece {
                Piece::Lent(seat) => Some(seat.half),
                _ => None,
            });
            let half = half.filter(|half| lent.meshed && *half > 0.0);
            let source: Arc<Ready> = match half {
                Some(half) => {
                    let fineness = lent.fineness_for(half, voxel_size);
                    let telling = progress.stretch(0..TO_THE_FIELD);
                    match models::made_ready(name, fineness, room, telling) {
                        Ok(made) => made?,
                        Err(refused) => {
                            let why = format!("{}: {}", name.as_str(), refused.why);
                            return Some(Box::new(move |app: &mut Hani, _| app.say(why)));
                        }
                    }
                }
                None => lent,
            };
            let telling = progress.stretch(TO_THE_FIELD..making.end);
            let mut made = with_solids(&pieces, Some(&source), twins.copies(), |solids| {
                solid::body_telling(voxel_size, solids, telling)
            })?;
            if made.world_bounds().is_none() {
                let why = super::adding::too_small(held);
                return Some(Box::new(move |app: &mut Hani, _| app.say(why.to_string())));
            }
            let drawn = match ahead {
                Some(cavity) => {
                    let telling = progress.stretch(meshing);
                    Some(MeshedAhead::of_unnamed(&mut [&mut made], cavity, telling)?)
                }
                None => None,
            };
            Some(Box::new(move |app: &mut Hani, _| app.put_down(goes, made, drawn)))
        });
        self.inserts.on_its_way =
            begun.map(|ticket| OnItsWay { ticket, shown, cut, of_the_piece: self.on_the_bench() });
        self.refresh_overlay();
    }

    /// The model on its way, as it is drawn, and whether it takes away.
    pub(super) fn on_its_way(&self) -> Option<(&[[Vec3; 3]], bool)> {
        let on_its_way = self.inserts.on_its_way.as_ref()?;
        let here = on_its_way.ticket.is_running() && on_its_way.of_the_piece == self.on_the_bench();
        here.then_some((&on_its_way.shown, on_its_way.cut))
    }

    /// After every message: one that has landed, or was stopped, is no longer
    /// drawn.
    pub(super) fn forget_what_came(&mut self) {
        if self.inserts.on_its_way.take_if(|it| !it.ticket.is_running()).is_some() {
            self.refresh_overlay();
        }
    }

    /// Put `made` where it `goes`, as one undo entry; its meshes `drawn`
    /// already, if they are.
    pub(super) fn put_down(&mut self, goes: Goes, made: Volume, drawn: Option<MeshedAhead>) {
        let Goes { name, on, separate, .. } = &goes;
        let below = self.doc.index_of(*on).zip(self.doc.node(*on).map(hani_core::Node::depth));
        if !separate && below.is_none() {
            self.say(format!("{name} not placed: the body it was set down on is gone"));
            return;
        }
        // How far a drag may go is held to the room there is by one copy of
        // what it sets down, and is never less than a brush
        // (`Hani::largest_insert_mm`): what the mirrors and the copies round
        // an axis come to together is known here (issue 277), and so is what
        // was done to the document while a model was made. A cut takes away,
        // and is not asked. One joined into a body is charged as a whole
        // body beside it, though the join shares bricks with the body: the safe
        // side, and near the ceiling one may be refused that would have fitted.
        let growth = hani_core::project::charged_body(&made).total();
        let takes_away = goes.cut && !separate;
        if !takes_away && let Some(past) = self.room().past_the_ceiling(growth) {
            self.say(super::ceiling::past_words(name, past));
            return;
        }
        if !separate {
            self.place(made, goes);
            return;
        }
        if self.has_no_room_for(name) {
            return;
        }
        let name = name.clone();
        // Directly below the body it was set down on, at its depth.
        let (at, depth) = below.map_or((self.doc.node_count(), 0), |(at, depth)| (at + 1, depth));
        self.make_room_to_change(growth);
        let active = self.doc.active();
        let id = self.doc.insert_body(at, depth, name.clone(), made);
        // Its planes through its own middle. See `app/symmetry_frame.rs`.
        self.frame_at_middle(id);
        let done = format!("added {name}");
        // A folder in hand is put down, as by any body added (issue 364). The
        // body in hand stays in hand, for the next drag on it.
        self.body_picked();
        let in_hand = BodyInHand::Was(active);
        self.commit(Entry::new(vec![Change::NodeAdded { at, id }]), in_hand, done);
        self.status = format!("{name} added as a body of its own");
        if let Some(drawn) = drawn {
            self.publish_meshed(drawn.named(&[id]));
        }
        self.remesh_dirty();
        self.refresh_overlay();
    }
}

#[cfg(test)]
#[path = "set_down_tests.rs"]
mod set_down_tests;
