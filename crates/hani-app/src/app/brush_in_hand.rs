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
//! - **Its kind**, and with it its size, strength and falloff, the round
//!   cross-section and the flat middle among it, which are its kind's own
//!   and are taken back with it
//!   (`app/tool_own.rs`, issue 446): with the mask up or not, since under
//!   the mask the numbers in hand are the mask's and the brush's wait
//!   with it.
//! - **What it does and how its stroke goes** ([`BrushSetup`], which a kept
//!   brush has too): the amounts of its own, the pattern, building up, the
//!   dabs, the lead and the size from pressure.
//!   The lead and the size from pressure were one setting in every
//!   workspace until this; a brush file keeps them, so they are the
//!   brush's now, and Paint's brush has its own.
//! - **Stamp, its height and its spacing, and the picture in hand and
//!   whether it is across the tip** ([`InHand`], the set pull request 295
//!   made, now part of this one).
//! - **Which kept brush it was taken up as** (`KeepingState::from`), so
//!   that a brush that comes back changed still says "Clay, changed", and
//!   Save, Save as new and Revert mean what they meant. A brush forgotten
//!   while away is a name no brush has; `Hani::in_hand_as_at` answers for one
//!   such as for any other.
//!
//! Paint's brush, the first time Paint is opened, is the shaping brush made
//! the paint brush, as `BrushKindChanged(Paint)` made it before there were
//! two: the shaping brush's lead, size from pressure and stamp height and
//! spacing, with no pattern, and what is the paint brush's alone put away
//! ([`Held::paint_from`]). Its size and falloff are a paint tool's own, and
//! the first time one is in hand they are the ones in hand, the shaping
//! brush's (`app/tool_own.rs`). So a mesh taken in before Paint is first
//! opened sizes Paint's first brush too.
//!
//! The pattern was every brush's until issue 445, and is the brush's now: one
//! taken up has its own, or none.
//!
//! Not the brush's, and kept as they were: the numbers each tool was last
//! used at; and a part in hand. A part is the workspace's: Transform keeps its own for
//! Place, and Sculpt now keeps its own, a shape baked in, the same way
//! (`workspace::Memory::insert`), taken up again on the way back over the
//! brush it is a brush of. A brush taken up from the palette in Transform
//! is the shaping bench's brush, and the part it has goes with it to
//! Sculpt ([`Hani::part_follows_the_brush`]).
//!
//! # A part over the brush
//!
//! A part taken up puts away what of the brush would shape round it (the
//! amounts of its own, the stamp and the rest:
//! `StudioState::put_away`). That was the brush lost: Sculpt, Transform,
//! Place, the gizmo, Sculpt, and Rivets came back as Draw with Stamp off.
//! So the brush in hand when a part is taken up is held under it
//! (`StudioState::under_part`), and the part is over the brush and does
//! not change it: put away, the brush comes back as it was
//! ([`Hani::put_the_part_away`]), and the workspace left, it is
//! the brush under that is kept ([`Hani::brush_under`]). A shape shares the
//! brush's size; a cable has a thickness of its own (issue 446). Each is in
//! hand as a kept brush of its own, which differ once a part is kept over a
//! brush; what is changed with a part in hand goes with the part. The stamp
//! taken up, or amounts of the brush's own, put the part away first and are
//! taken up on the brush under it, so that a part and a stamp are never in
//! hand at once.
//!
//! It is the one mechanism for both workspaces: it is in
//! `Hani::add_changed`, which every part taken up goes through, Transform's
//! Place and a shape of Sculpt's alike. A part put away by a tool of the
//! paint brush's kind, by a brush of the palette or by a swap of the two
//! brushes is put away there as it was, since the brush is changed then.
//!
//! None of it is kept in a file: a restart begins with the application's
//! brush in both, Draw as it was last saved ([`Hani::palette_at_start`]).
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
//! the brush in hand with the model (`app/working_size.rs`), and the size of
//! every other tool the same way ([`Hani::sizes_kept`]), or it would come
//! back the size it was against a model that is not. Another document,
//! opened, begun or taken in, starts every tool but the one in hand afresh
//! ([`Hani::tools_start_afresh`], issue 579): the brush kept comes back with
//! what it does, and with its size as a brush first taken up has it. Where it
//! is in hand as a brush of the palette ([`Hani::owners_of_kept_brushes`]) its
//! falloff is the one it had and its strength the one it was kept with, and
//! both start afresh where not.
//!
//! A stroke open on the way out is ended there, as letting go would end it,
//! and the drag is let go: it does not go on in the workspace entered with
//! the other bench's brush (`app/dropped_drag.rs`).
//!
//! # The rail's Move and Brush
//!
//! Move is no brush of the palette. The rail keeps the brush that was in
//! hand when it went to Move, whole, with the part in hand if there was
//! one, and its Brush takes that brush up again (`app/rail.rs`): no longer
//! a place on the palette.

use std::sync::Arc;

use hani_core::BrushKind;

use super::brush_setup::BrushSetup;
use super::picture_in_hand::{Bench, InHand};
use super::tool_own::Owner;
use super::{Hani, Insert};
use crate::message::{AddMessage, Message, Workspace};

/// A brush, whole, as a bench keeps it while it is not in hand.
#[derive(Debug, Clone)]
pub(super) struct Held {
    /// And with it its size, strength and falloff, which are its kind's
    /// own (`app/tool_own.rs`).
    pub kind: BrushKind,
    pub setup: BrushSetup,
    pub stamp_on: bool,
    pub stamp_height: f32,
    pub stamp_along: f32,
    /// The picture in hand, and whether it is across the tip.
    pub picture: InHand,
    /// The kept brush it was taken up as. See `app/keeping.rs`.
    pub from: Option<String>,
    /// The part that was over it, where it was left with one, and the kept
    /// brush that part was in hand as: the same, but for a part kept as a
    /// brush of its own. No other part is in hand as it, and the one it was
    /// may go with its document (`app/flush.rs`).
    pub part_from: Option<(Insert, String)>,
}

impl Held {
    /// The paint brush the first time Paint is opened: the shaping brush
    /// as it is then, of the paint brush's kind, with its own amounts and
    /// its stamp put away and the picture the application starts with, as
    /// the paint brush taken up on `main` had it (`BrushKindChanged`). Its
    /// numbers are the paint tool's own, the shaping brush's the first
    /// time (`app/tool_own.rs`).
    pub(super) fn paint_from(shaping: &Held) -> Self {
        Self {
            kind: BrushKind::Paint,
            setup: BrushSetup {
                lazy_px: shaping.setup.lazy_px,
                size_from_pressure: shaping.setup.size_from_pressure,
                ..BrushSetup::default()
            },
            stamp_on: false,
            picture: InHand::default(),
            from: None,
            part_from: None,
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
            setup: self.setup_in_hand(),
            stamp_on: studio.stamp_on,
            stamp_height: studio.stamp_height,
            stamp_along: studio.stamp_along,
            picture: studio.in_hand(),
            from: self.kept_as.from.clone(),
            part_from: None,
        }
    }

    /// Put a brush kept whole back in hand, as it was, whichever tool is
    /// up: its kind's own numbers come out with it, and under the mask
    /// they wait with it, as the brush's do (`app/tool_own.rs`).
    pub(super) fn take_back(&mut self, held: &Held) {
        self.retool(|app| app.brush.kind = held.kind);
        self.set_up_as(held.setup);
        let studio = &mut self.studio;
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
    /// one under the part in hand if there is a part.
    pub(super) fn brush_under(&self) -> Held {
        match &self.studio.under_part {
            Some(under) if self.inserting() => {
                let part_from = self.inserts.what.zip(self.kept_as.from.clone());
                Held { part_from, ..under.clone() }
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

    /// The palette brush `name` is what is in hand, and the brush under its
    /// part, if it has one, is its own.
    pub(super) fn in_hand_as(&mut self, name: &str) {
        self.kept_as.from = Some(name.to_string());
        if self.inserting()
            && let Some(under) = &mut self.studio.under_part
        {
            under.from = Some(name.to_string());
        }
    }

    /// Whether the part in hand is over a brush held under it.
    pub(super) fn part_over_a_brush(&self) -> bool {
        self.inserting() && self.studio.under_part.is_some()
    }

    /// The palette as it is kept, read when the application starts, and the
    /// brush it starts with taken up as that one is kept: Draw saved at a
    /// size is in hand at that size.
    pub(super) fn palette_at_start(&mut self) {
        self.studio.presets = super::presets::Presets::load(&self.places);
        if let Some(at) = self.start_brush_kept_otherwise() {
            let status = std::mem::take(&mut self.status);
            drop(self.studio_changed(crate::message::StudioMessage::PresetChosen(at)));
            self.status = status;
        }
        if let Some(unread) = self.studio.presets.unread_said() {
            // Beside what the start says already, which is said once: a crash,
            // a body to recover, a rack that was not read.
            if !self.status.is_empty() {
                self.status += "; ";
            }
            self.status += &unread;
        }
    }

    /// The part in hand, if there is one, put away: the brush under it comes
    /// back as it was taken up over, with its own size and as the kept brush
    /// it was. By a person's hand, by a swap of the document
    /// (`app/flush.rs`), by the workbench and for another of Transform's
    /// tools (`Hani::put_the_part_down_for_a_tool`) alike.
    pub(super) fn put_the_part_away(&mut self) {
        if !self.inserting() {
            return;
        }
        self.inserts.put_away();
        if let Some(under) = self.studio.under_part.take() {
            self.take_back(&under);
        }
    }

    /// Put a brush kept whole back, under the part in hand if there is
    /// one: a part is over the brush and does not change it.
    fn take_back_under(&mut self, held: &Held) {
        if self.inserting() {
            self.studio.under_part = Some(held.clone());
            self.kept_as.from = self.part_in_hand_as(held).or_else(|| held.from.clone());
            self.kept_as.took_up();
        } else {
            self.take_back(held);
        }
    }

    /// The kept brush the part in hand was in hand as over `held`, if it is
    /// the part that was.
    fn part_in_hand_as(&self, held: &Held) -> Option<String> {
        let (part, from) = held.part_from.as_ref()?;
        (self.inserts.what == Some(*part)).then(|| from.clone())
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
            Some(part) => {
                let task = self.update(Message::Add(AddMessage::Chosen(Some(part))));
                if let Some(from) = self.part_in_hand_as(held) {
                    self.kept_as.from = Some(from);
                }
                task
            }
            None => iced::Task::none(),
        }
    }

    /// A kept brush is gone from the palette: no brush in hand or put by was
    /// taken up as it any more, so that another given its name later is not
    /// taken for it, and written over by *Save*.
    pub(super) fn forget_the_gone(&mut self) {
        let palette = self.studio.presets.palette();
        let gone = |name: &String| palette.iter().all(|(held, _)| held.name != *name);
        let put_by =
            [&mut self.studio.other, &mut self.studio.under_part, &mut self.rail_last_brush.0];
        for held in put_by.into_iter().flatten() {
            held.from.take_if(|name| gone(name));
            held.part_from.take_if(|(_, name)| gone(name));
        }
        self.kept_as.from.take_if(|name| gone(name));
    }

    /// The tools that the brushes in hand and put by are, of those that
    /// *Save* would write over a kept brush, or the part over them: the one
    /// in hand or under its part, the other bench's, and the one the rail's
    /// Brush would take up again; each with the strength its kept brush
    /// says, if it says one. The rail's is asked of only where Move or
    /// the paint brush has its place, for the rail keeps it after it is
    /// taken up.
    pub(super) fn owners_of_kept_brushes(&self) -> Vec<(Owner, Option<f32>)> {
        let (bench, here) = (self.bench(), self.brush_under());
        let away = match bench {
            Bench::Shaping => Bench::Painting,
            Bench::Painting => Bench::Shaping,
        };
        let mut brushes = vec![(bench, Some(&here)), (away, self.studio.other.as_ref())];
        let aside = |(on, held): &(Bench, Option<&Held>)| {
            let kind = held.map(|held| held.kind);
            *on == Bench::Shaping && matches!(kind, Some(BrushKind::Move | BrushKind::Paint))
        };
        if brushes.iter().any(aside) {
            brushes.push((Bench::Shaping, self.rail_last_brush.0.as_ref()));
        }
        brushes
            .into_iter()
            .filter_map(|(bench, held)| held.map(|held| (bench, held)))
            .filter_map(|(bench, held)| {
                let kept = self.in_hand_as_at(held.from.as_deref(), held.kind);
                let says = kept.and_then(|at| self.studio.presets.palette()[at].0.strength);
                (kept.is_some() || held.part_from.is_some())
                    .then(|| (Owner::of_brush(bench, held.kind, self.catch.kind), says))
            })
            .collect()
    }

    /// A brush taken up from the palette in Transform is the shaping
    /// bench's, Sculpt's too, and the part it has (or that it has none) is
    /// Sculpt's to take up on the way back. Called after `PresetChosen`.
    pub(super) fn part_follows_the_brush(&mut self) {
        if self.desk.now != Workspace::Sculpt && self.bench() == Bench::Shaping {
            let sculpts = &mut self.desk.memory[Workspace::Sculpt as usize];
            sculpts.insert = self.inserts.what;
            // With no part, Transform's setup is its own still.
            if self.inserts.what.is_some() {
                sculpts.setup = self.inserts.part_setup();
            }
        }
    }
}

#[cfg(test)]
mod tests;
