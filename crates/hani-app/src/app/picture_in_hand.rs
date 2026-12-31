// SPDX-License-Identifier: AGPL-3.0-only

//! The picture in hand is a workspace's own, and Stamp is not Paint's.
//! Issues 275 and 265.
//!
//! The maintainer, on 2026-12-04: "a bitmap picked for a sculpt brush is
//! kept for a paint brush. They should be separate".
//!
//! # What was wrong
//!
//! There was one picture in hand for the whole application
//! (`StudioState::alpha`, with its name), one toggle for laying it across
//! the tip and one for Stamp, whichever workspace was open, and Paint's
//! STROKE block showed Stamp and, under it, the picker with Sculpt's
//! picture lit.
//!
//! And no paint tool has a use for any of it. Traced on `e3a8520`: every
//! touch of the paint brush (Loaded, Wash, Contrast, Drybrush, Sponge,
//! Fill, Airbrush, Decal) is reached through `Hani::sculpt_to`, which asked
//! whether Stamp was on before it asked which brush was in hand. So with
//! Stamp on in Paint a drag pressed the picture into the model and laid no
//! paint, under every one of the eight (issue 265, which had read it from
//! the code). None of them reads the picture or the tip toggle otherwise:
//! a decal's picture is its own (`app/decal.rs`).
//!
//! # What is whose
//!
//! - **The picture in hand, its name, and whether it is across the tip**
//!   ([`InHand`]) are held once for the brushes that shape the model and
//!   once for the brushes that paint it ([`Bench`]). Each starts as the
//!   application does: the rivet, and not across the tip. Sculpt,
//!   Transform and Print are the one bench, since Transform's palette is
//!   Sculpt's and Print shows none of this; Paint is the other.
//! - **A picture is picked for the bench that is open**, by the picker, by
//!   a brush kept with one (`stamp:<name>`, `tip:<name>`), or by a file
//!   taken in. A file is asked for through a dialog, and the window may
//!   have been taken to the other bench by the time it is read: it goes
//!   to the bench that asked.
//! - **Stamp is the shaping bench's.** In Paint it is not offered, a
//!   message for it is passed over, and a drag never asks about it
//!   ([`Hani::stamping`]), whatever it was left at in Sculpt. And Paint
//!   is held to its own tools, so that no brush of the palette is left in
//!   hand there (`Hani::keep_to_the_mode`).
//! - **The rest of the brush is a bench's own too**, since issue 296: its
//!   kind, size, strength and the rest (`app/brush_in_hand.rs`).
//!
//! Nothing here is kept in a file between runs, as none of it was: a
//! brush's own picture is in the brush's file, as before.
//!
//! # A change of workspace
//!
//! **A change of workspace changes no bench's picture and no bench's
//! tip.** They are part of the whole brush each bench keeps, and are kept
//! and taken back with it: see `app/brush_in_hand.rs`, which says in what
//! order and why. The first version of this module kept only these two,
//! and put them back after the rail had taken its tool up; the rest of the
//! brush came back as the rail made it (issue 296).
//!
//! A row of stamps with stamps still owed (`app/rows.rs`) reads the
//! picture when each is laid. A change of workspace is a message, and
//! `Hani::update` has everything owed laid before any message but the
//! frame and the pointer, so the whole row is laid from the picture it was
//! begun with.

use std::sync::Arc;

use hani_core::brush::alpha::{Alpha, BuiltIn};

use super::Hani;
use super::status::Status;
use super::studio::StudioState;
use crate::message::{LoadedStamp, StudioMessage, Workspace};

/// Whose brushes a workspace's are: the ones that shape the model, or the
/// ones that paint it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bench {
    Shaping,
    Painting,
}

impl Bench {
    /// Paint is the painting bench. Transform's palette is Sculpt's, and
    /// Print shows no brush at all: both follow Sculpt.
    pub(super) fn of(workspace: Workspace) -> Self {
        match workspace {
            Workspace::Paint => Bench::Painting,
            Workspace::Sculpt | Workspace::Transform | Workspace::Print => Bench::Shaping,
        }
    }
}

/// The picture in hand, for the stamp to press or to lay across a brush's
/// tip, and whether it is across the tip: what a bench has of its own.
#[derive(Debug, Clone)]
pub(super) struct InHand {
    pub alpha: Arc<Alpha>,
    pub name: String,
    /// The built-in the picture is, or `None` for one read from a file.
    pub built_in: Option<BuiltIn>,
    /// Which of the user's own it is, if it is one.
    pub own: Option<super::MapName>,
    pub tip_on: bool,
}

impl Default for InHand {
    /// As the application starts: the rivet, and not across the tip.
    fn default() -> Self {
        Self {
            alpha: Arc::new(Alpha::built_in(BuiltIn::Rivet)),
            name: BuiltIn::Rivet.label().to_string(),
            built_in: Some(BuiltIn::Rivet),
            own: None,
            tip_on: false,
        }
    }
}

impl InHand {
    /// Take a picture read from a file in hand.
    fn take(&mut self, loaded: LoadedStamp) {
        self.alpha = loaded.alpha;
        self.name = loaded.name;
        self.built_in = None;
        self.own = loaded.own;
    }
}

impl StudioState {
    /// What the open bench has in hand.
    pub(super) fn in_hand(&self) -> InHand {
        InHand {
            alpha: Arc::clone(&self.alpha),
            name: self.alpha_name.clone(),
            built_in: self.built_in,
            own: self.own_in_hand,
            tip_on: self.tip_on,
        }
    }

    /// A picture read from a file that the bench not open asked for: kept
    /// for that bench, and listed with the user's own if it is one of
    /// them, since the list is of the library and is every bench's. What
    /// the status line says of it.
    fn loaded_for_the_other(&mut self, loaded: LoadedStamp) -> String {
        let status = format!("stamp image: {}", loaded.name);
        if let Some(name) = loaded.own {
            self.list_own(name);
        }
        // The other bench has a brush: it asked, so it has been open.
        if let Some(other) = &mut self.other {
            other.picture.take(loaded);
        }
        status
    }
}

impl Hani {
    /// The bench the open workspace's brushes are of.
    pub(super) fn bench(&self) -> Bench {
        Bench::of(self.desk.now)
    }

    /// Whether Stamp is offered: where the brushes shape the model. A
    /// stamp presses a picture into the surface, which no paint brush does.
    pub(super) fn offers_stamp(&self) -> bool {
        self.bench() == Bench::Shaping
    }

    /// Whether a drag on the model is a stamp and not a stroke: with Stamp
    /// on, and never in Paint, whatever Stamp was left at in Sculpt. Nor
    /// with Move or the mask in hand (issue 443): Stamp is greyed for them,
    /// and kept, and a stroke stays the stroke the rail lights.
    pub(super) fn stamping(&self) -> bool {
        self.stamps() && self.tool == super::Tool::Sculpt
    }

    /// Whether the brush in hand is one that stamps, whichever tool is up
    /// over it.
    fn stamps(&self) -> bool {
        self.studio.stamp_on && self.offers_stamp() && self.brush.kind != hani_core::BrushKind::Move
    }

    /// Whether it is one that lays its stamps in a row.
    pub(super) fn stamps_in_a_row(&self) -> bool {
        self.stamps() && self.studio.stamp_along > 0.0
    }

    /// The part of a studio message that is a bench's own, taken here
    /// before the rest of `Hani::studio_changed`. Whether it was the whole
    /// of the message.
    ///
    /// - Stamp turned on or off in Paint: passed over.
    /// - A picture file asked for: which bench asked is kept.
    /// - A picture file read for the bench that is not open: kept for it.
    pub(super) fn bench_takes(&mut self, message: &StudioMessage) -> bool {
        match message {
            StudioMessage::StampToggled(_) => !self.offers_stamp(),
            StudioMessage::StampImageRequested => {
                self.studio.asked = Some(self.bench());
                false
            }
            StudioMessage::StampImageLoaded(read) => {
                let open = self.bench();
                let asked = self.studio.asked.take().unwrap_or(open);
                match read {
                    Some(Ok(loaded)) if asked != open => {
                        self.status =
                            Status::told(self.studio.loaded_for_the_other(loaded.clone()));
                        true
                    }
                    // For the open bench, or dismissed, or not a picture:
                    // `StudioState::set` has it, as it had.
                    _ => false,
                }
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests;
