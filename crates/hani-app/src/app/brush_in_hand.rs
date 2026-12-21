// SPDX-License-Identifier: AGPL-3.0-only

//! A workspace has the brush it was left with, whole. Issues 296 and 298.
//!
//! # What was wrong
//!
//! Coming back to Sculpt did not bring back the brush that was in hand.
//! The rail's way back from the paint brush took up the palette's brush
//! that had last been lit on a way out of Sculpt, or Draw if none had been
//! (`rail_last_brush`, a place on the palette): what had been changed on
//! the brush was lost, and a brush that was no brush of the palette, a
//! stamp with another picture picked over it, came back as Draw with Stamp
//! off. Pull request 295 kept the picture and the tip across the visit and
//! nothing else of the brush (issue 296).
//!
//! And left with the mask up, Sculpt came back to the mask (`Rail::Mask`,
//! which never touches the brush) with Paint's brush still under it: the
//! mask put down left the paint brush in hand, and a drag laid paint
//! (issue 298).
//!
//! # What a bench keeps
//!
//! The maintainer, on 2026-12-10, asked whether Transform and Print should
//! share Sculpt's brush or each keep one of their own: "Share Sculpt's".
//! So there are two brushes, one a [`Bench`]: the one that shapes the model
//! (Sculpt, Transform, Print) and the one that paints it (Paint). The one
//! not open is kept in `StudioState::other` as a [`Held`]: everything a
//! brush file keeps of a brush (`Hani::preset_now`), and which kept brush
//! it was taken up as.
//!
//! - **Its kind, size, own strength and falloff**, with the mask up or not:
//!   under the mask the strength in hand is the mask's and the brush's waits
//!   in its slot (`Hani::own_strength`).
//! - **What it does and how its stroke goes:** the amounts of its own, the
//!   round cross-section and the plateau, building up, the dabs, the lead
//!   and the size from pressure. The lead, the size from pressure and the
//!   falloff were one setting in every workspace until this; a brush file
//!   keeps them, so they are the brush's now, and Paint's brush has its own.
//! - **Stamp, its height and its spacing, and the picture in hand and
//!   whether it is across the tip** ([`InHand`], the set pull request 295
//!   made, now part of this one).
//! - **Which kept brush it was taken up as** (`KeepingState::from`), so
//!   that a brush that comes back changed still says "Clay, changed", and
//!   Save, Save as new and Revert mean what they meant. A brush forgotten
//!   while away is a name no brush has; `Hani::taken_up_as` answers for one
//!   such as for any other.
//!
//! Paint's brush, the first time Paint is opened, is the shaping brush made
//! the paint brush, as `BrushKindChanged(Paint)` made it before there were
//! two: the shaping brush's size, falloff, lead, size from pressure and
//! stamp height and spacing, the paint brush's strength, and what is the
//! paint brush's alone put away ([`Held::paint_from`]). So a mesh taken in
//! before Paint is first opened sizes Paint's first brush too.
//!
//! Not the brush's, and kept as they were: the pattern multiplied into
//! every brush's weight; the strength each kind was last used at; and a
//! part in hand. A part is the workspace's: Transform keeps its own for
//! Place, and Sculpt now keeps its own, a shape baked in, the same way
//! (`workspace::Memory::insert`), taken up again on the way back over the
//! brush it is a brush of. A brush taken up from the palette in Transform
//! is the shaping bench's brush, and the part it has goes with it to
//! Sculpt ([`Hani::part_follows_the_brush`]).
//!
//! # A part over the brush
//!
//! A part taken up puts away what of the brush would shape round it (the
//! amounts of its own, the round, the plateau, the stamp and the rest:
//! `StudioState::put_away`). That was the brush lost: Sculpt, Transform,
//! Place, the gizmo, Sculpt, and Rivets came back as Draw with Stamp off.
//! So the brush in hand when a part is taken up is held under it
//! (`StudioState::under_part`), and the part is over the brush and does
//! not change it: put away, the brush comes back as it was
//! ([`Hani::give_back_the_brush_under`]), and the workspace left, it is
//! the brush under that is kept ([`Hani::brush_under`]). The size is the
//! hand's, shared with the part (a cable's thickness is the brush's size),
//! and so is the kept brush it says it is; what else is changed with a part
//! in hand goes with the part. The stamp taken up, or amounts of the
//! brush's own, put the part away first and are taken up on the brush
//! under it, so that a part and a stamp are never in hand at once.
//!
//! It is the one mechanism for both workspaces: it is in
//! `Hani::add_changed`, which every part taken up goes through, Transform's
//! Place and a shape of Sculpt's alike. A part put away by a tool of the
//! paint brush's kind, by a brush of the palette or by a swap of the two
//! brushes is put away there as it was, since the brush is changed then.
//!
//! None of it is kept in a file: a restart begins with the application's
//! brush in both.
//!
//! # A change of workspace
//!
//! `Hani::enter_workspace` reads the brush in hand before anything else of
//! the change, and keeps it for the bench being left. The bench entered has
//! its own taken back, and then the rail takes up the tool the workspace
//! was left with: **after the brush, so that the tool is taken up over the
//! brush it was left on.** Sculpt left with the mask up comes back to the
//! mask over Clay, not over the paint brush that Paint had in hand, and the
//! mask put down leaves Clay (298). And with the brush already Sculpt's,
//! the rail's Brush finds a brush of the palette in hand and takes nothing
//! up.
//!
//! The brush is taken back once more after the rail, because a tool taken
//! up on the way in may change it: Paint's painting takes up the paint
//! brush's kind and puts the amounts of its own away (`BrushKindChanged`),
//! which over the mask is how Paint comes back from it. The rail on the way
//! in is not a hand changing the brush.
//!
//! Sculpt left with no part in hand has none again. Its rail does not offer
//! the paint brush, which a message can put in hand there; left with it,
//! Sculpt falls back to Brush on the way in, which takes up the brush the
//! rail kept under it, and that brush's part with it. The property test
//! found this: the paint brush came back with a ball in hand under it.
//!
//! # The model changed size while a brush was kept
//!
//! A brush's size is in millimetres. A change of the working size scales
//! the brush in hand with the model (`app/working_size.rs`), and a mesh
//! taken in sets it to a twentieth of the mesh (`Hani::adopt_import`): the
//! brushes kept, the other bench's and the one the rail keeps under Move,
//! are scaled and set the same way ([`Hani::sizes_kept`]), or they would
//! come back the size they were against a model that is not. A file opened
//! sets the brush in hand from the file and leaves the kept ones, which
//! are held to what the file's lattice allows when taken back.
//!
//! A stroke open on the way out is ended there, as letting go would end it,
//! and the drag is let go: it does not go on in the workspace entered with
//! the other bench's brush (`Hani::end_an_open_stroke`).
//!
//! # The rail's Move and Brush
//!
//! Move is no brush of the palette. The rail keeps the brush that was in
//! hand when it went to Move, whole, with the part in hand if there was
//! one, and its Brush takes that brush up again (`app/rail.rs`): no longer
//! a place on the palette.

use std::sync::Arc;

use hani_core::{BrushKind, FalloffCurve};

use super::picture_in_hand::{Bench, InHand};
use super::{Hani, Insert, MIN_RADIUS_MM};
use crate::message::{AddMessage, Message, Workspace};

/// A brush, whole, as a bench keeps it while it is not in hand.
#[derive(Debug, Clone)]
pub(super) struct Held {
    pub kind: BrushKind,
    pub radius: f32,
    /// Its own strength, and not the mask's.
    pub strength: f32,
    pub falloff: FalloffCurve,
    pub custom: Option<hani_core::brush::compound::Actions>,
    pub round: bool,
    pub plateau: f32,
    pub build_up: bool,
    pub dabs: f32,
    pub lazy_px: f32,
    pub size_from_pressure: f32,
    pub stamp_on: bool,
    pub stamp_height: f32,
    pub stamp_along: f32,
    /// The picture in hand, and whether it is across the tip.
    pub picture: InHand,
    /// The kept brush it was taken up as. See `app/keeping.rs`.
    pub from: Option<String>,
}

impl Held {
    /// The paint brush the first time Paint is opened: the shaping brush
    /// as it is then, of the paint brush's kind and at the strength that
    /// kind was last used at, with its own amounts and its stamp put away
    /// and the picture the application starts with, as the paint brush
    /// taken up on `main` had it (`BrushKindChanged`). Its size is the
    /// shaping brush's, which is the model's.
    pub(super) fn paint_from(shaping: &Held, strength: f32) -> Self {
        Self {
            kind: BrushKind::Paint,
            strength,
            custom: None,
            round: false,
            plateau: 0.0,
            build_up: true,
            dabs: 0.0,
            stamp_on: false,
            picture: InHand::default(),
            from: None,
            ..shaping.clone()
        }
    }
}

impl Hani {
    /// The brush in hand, whole.
    pub(super) fn brush_held(&self) -> Held {
        let studio = &self.studio;
        Held {
            kind: self.brush.kind,
            radius: self.brush.radius,
            strength: self.own_strength(),
            falloff: self.brush.falloff,
            custom: studio.custom,
            round: studio.round,
            plateau: studio.plateau,
            build_up: studio.build_up,
            dabs: studio.dabs,
            lazy_px: studio.lazy_px,
            size_from_pressure: studio.size_from_pressure,
            stamp_on: studio.stamp_on,
            stamp_height: studio.stamp_height,
            stamp_along: studio.stamp_along,
            picture: studio.in_hand(),
            from: self.kept_as.from.clone(),
        }
    }

    /// Put a brush kept whole back in hand, as it was, whichever tool is
    /// up: under the mask its strength waits in its slot, as a brush's
    /// does. The size is held to what the document allows, which a file
    /// opened while it was kept may have made smaller.
    pub(super) fn take_back(&mut self, held: &Held) {
        self.swap_strength(|app| {
            app.brush.kind = held.kind;
            app.strengths[Self::strength_slot(held.kind)] = held.strength;
        });
        self.brush.radius = held.radius.clamp(MIN_RADIUS_MM, self.max_radius());
        self.brush.falloff = held.falloff;
        let studio = &mut self.studio;
        studio.custom = held.custom;
        studio.round = held.round;
        studio.plateau = held.plateau;
        studio.build_up = held.build_up;
        studio.dabs = held.dabs;
        studio.lazy_px = held.lazy_px;
        studio.size_from_pressure = held.size_from_pressure;
        studio.stamp_on = held.stamp_on;
        studio.stamp_height = held.stamp_height;
        studio.stamp_along = held.stamp_along;
        studio.alpha = Arc::clone(&held.picture.alpha);
        studio.alpha_name = held.picture.name.clone();
        studio.built_in = held.picture.built_in;
        studio.own_in_hand = held.picture.own;
        studio.tip_on = held.picture.tip_on;
        self.kept_as.from = held.from.clone();
        self.kept_as.took_up();
    }

    /// The brush of the bench that is open, whole: the one in hand, or the
    /// one under the part in hand if there is a part. The size and the kept
    /// brush it is in hand as are the hand's, the part's and the brush's
    /// under it alike: a cable is as thick as the brush.
    pub(super) fn brush_under(&self) -> Held {
        match &self.studio.under_part {
            Some(under) if self.inserting() => {
                Held { radius: self.brush.radius, from: self.kept_as.from.clone(), ..under.clone() }
            }
            _ => self.brush_held(),
        }
    }

    /// A part taken up with none in hand: the brush in hand is held under
    /// it, whole, for when the part is put away. Called by
    /// `AddMessage::Chosen` before it puts the brush's amounts away.
    pub(super) fn hold_the_brush_under(&mut self) {
        self.studio.under_part = Some(self.brush_held());
    }

    /// The part in hand put away: the brush under it comes back as it was
    /// taken up over, but for the size and the kept brush it is in hand
    /// as, which are the hand's ([`Hani::brush_under`]).
    pub(super) fn give_back_the_brush_under(&mut self) {
        if let Some(under) = self.studio.under_part.take() {
            let (radius, from) = (self.brush.radius, self.kept_as.from.clone());
            self.take_back(&under);
            self.brush.radius = radius;
            self.kept_as.from = from;
        }
    }

    /// Put a brush kept whole back, under the part in hand if there is
    /// one: a part is over the brush and does not change it.
    fn take_back_under(&mut self, held: &Held) {
        if self.inserting() {
            self.studio.under_part = Some(held.clone());
            self.brush.radius = held.radius.clamp(MIN_RADIUS_MM, self.max_radius());
            self.kept_as.from = held.from.clone();
            self.kept_as.took_up();
        } else {
            self.take_back(held);
        }
    }

    /// Take a brush kept whole up again with the part that was in hand
    /// over it, if one was: the brush first and the part over it, which
    /// holds the brush under it. A part the rail's way in has already
    /// taken up is over the brush too.
    pub(super) fn take_up_again(
        &mut self,
        held: &Held,
        part: Option<Insert>,
    ) -> iced::Task<Message> {
        self.take_back_under(held);
        match part {
            Some(part) => self.update(Message::Add(AddMessage::Chosen(Some(part)))),
            None => iced::Task::none(),
        }
    }

    /// The size of every brush kept and not in hand, the other bench's and
    /// the one the rail keeps under Move and Paint, made `size` of what it
    /// was and held to what the lattice allows: for a change to the model
    /// that changes the brush in hand's size too.
    pub(super) fn sizes_kept(&mut self, size: impl Fn(f32) -> f32) {
        let most = self.max_radius();
        let kept = self
            .studio
            .other
            .as_mut()
            .into_iter()
            .chain(self.rail_last_brush.as_mut().map(|(held, _)| held));
        for held in kept {
            held.radius = size(held.radius).clamp(MIN_RADIUS_MM, most);
        }
    }

    /// A brush taken up from the palette in Transform is the shaping
    /// bench's, Sculpt's too, and the part it has (or that it has none) is
    /// Sculpt's to take up on the way back. Called after `PresetChosen`.
    pub(super) fn part_follows_the_brush(&mut self) {
        if self.desk.now != Workspace::Sculpt && self.bench() == Bench::Shaping {
            self.desk.memory[Workspace::Sculpt as usize].insert = self.inserts.what;
        }
    }

    /// A stroke or a drag of the brush open when the workspace is changed
    /// is ended as letting go ends it, and the drag is let go: the moves
    /// after it would otherwise go on with the brush the other bench has
    /// in hand. A part being dragged out is put away with the rest of the
    /// part, and not laid.
    pub(super) fn end_an_open_stroke(&mut self) {
        let Some(drag) = &self.drag else {
            return;
        };
        match drag.kind {
            super::DragKind::Sculpt(_) | super::DragKind::Masking => {
                // A drag that adds sets nothing down without its release.
                if std::env::var("MEND_OUT").as_deref() != Ok("ws") { self.give_up_the_insert(); }
                self.finish_stroke();
                self.drag = None;
            }
            super::DragKind::Sizing => self.drag = None,
            // A line of the cut or of Part half drawn is dropped, not made:
            // nothing is cut, and the sketch goes from the screen (issue 270,
            // piece 3c; `app/sketching.rs`). A ring being dragged is dropped
            // with the ring (`Hani::drop_the_ring`).
            super::DragKind::Cutting(_) => {
                self.drop_the_sketch();
                self.drag = None;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
