// SPDX-License-Identifier: AGPL-3.0-only

//! The tools' own numbers kept between runs (issue 588), and what another
//! document does to them.
//!
//! The maintainer, on 2026-12-31: *"keep the tool settings between runs"*.
//! They are on the settings store, in `tools.conf`: a row for the sizes and a
//! row for each tool's cross-section and strength
//! (`app/tool_own/written.rs`).
//!
//! # At a start
//!
//! Every tool has the numbers it was left at
//! ([`Hani::tools_as_they_were_left`]), after the palette has been read: the
//! tool in hand, which is Draw, is at what Draw was left at and not at what
//! its kept brush says, and is shown as changed where that brush says another
//! number, as it was when the application was closed. One that says none is at
//! its own and not changed. A tool is a kind of brush here as it is in a run,
//! so a kept brush of Draw's kind left in hand leaves its numbers to Draw.
//!
//! # Another document
//!
//! A falloff and a strength are shares and stay whatever comes. A size is in
//! millimetres and right for the sculpt it was set on, so the sizes are kept
//! with that sculpt's file, and what is put in place of the document
//! ([`Comes`]) decides ([`Hani::sizes_for`]):
//!
//! - **the sculpt that is open**, opened again: they stay as they are;
//! - **the sculpt they were kept with**, as the first thing opened since the
//!   start, or a crash net recovered then: they are as they were left. What
//!   was set meanwhile was set on the ball the application starts with. A
//!   sculpt opened again after an update is one of these;
//! - **anything else** (another file, a new sculpt, a mesh, a sculpt of the
//!   browser's shelf, which is in no file): they start afresh, as they have
//!   since issue 579.
//!
//! Where the tool in hand has a size of its own by that, it is the one in
//! hand; and where not, the one the file keeps with its view is
//! ([`Hani::size_of_the_view`]). The workbench is no other document.
//!
//! Until something is opened or begun, the sizes go on being the ones of the
//! sculpt they were kept with, as long as none of them is changed: the
//! application started and closed again leaves them as they were.
//!
//! # When they are written
//!
//! At the end of a message that finishes a change ([`finishes_a_change`]),
//! where one of them is other than what the file was given last, and at a
//! close. A slider owes its release while it is dragged, a drag of the size
//! (S) or the strength (U) is moves of the pointer until its key is up, and
//! the bracket keys repeat while they are held: none is written at each step,
//! and what the brackets set is written at the next thing done.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{Hani, Own, Owner, Shares, Sizes};
use crate::message::Message;
use crate::settings::{TOOL_SIZES, shares_of};

/// How the sizes stand to what was kept of them.
#[derive(Debug, Clone)]
pub(super) enum BetweenRuns {
    /// Nothing was read, and nothing is written: a replay, which is laid with
    /// its own numbers.
    NotRead,
    /// The last run's, and nothing opened or begun since.
    AsLeft(Sizes),
    /// Of the document in place. With what the file has for tools this build
    /// does not know, set on this document too.
    Here(BTreeMap<String, f32>),
}

/// What is put in place of the document, as the sizes ask it.
#[derive(Debug, Clone, Copy)]
pub(in crate::app) enum Comes<'a> {
    /// The sculpt in this file.
    Opened(&'a Path),
    /// A crash net.
    Recovered,
    /// A sculpt in no file: a new one, a mesh, one the browser keeps.
    Another,
}

/// What becomes of the sizes over the document that comes.
#[derive(Debug)]
pub(in crate::app) enum SizesFor {
    /// It is the one they are of.
    Same,
    /// They are these, of the last run.
    AsLeft(Sizes),
    Afresh,
}

/// Whether what `message` changed of a tool's numbers may be written once it
/// is done. Not a press, a release of the pointer or a letter: the first would
/// have a stroke wait for the disk, and the others change none of them. Nor a
/// step of the bracket keys, which a key held repeats.
pub(in crate::app) fn finishes_a_change(message: &Message) -> bool {
    message.class().keeps_the_tools() && !matches!(message, Message::BrushRadiusScaled(_))
}

/// `path` as one name whatever folder it was given from.
fn whole(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

impl Hani {
    /// Bring back the numbers the last run left. See the module's heading.
    pub(in crate::app) fn tools_as_they_were_left(&mut self) {
        self.settle_own();
        let sizes = self.settings.get(&TOOL_SIZES);
        for owner in Owner::every() {
            let shares = shares_of(owner).and_then(|setting| self.settings.get(setting));
            let size = sizes.get(owner);
            if shares.is_none() && size.is_none() {
                continue;
            }
            self.set_own(owner, |own| {
                if let Some(Shares { profile, strength }) = shares {
                    own.take(profile);
                    own.strength = strength;
                }
                if let Some(size) = size {
                    own.radius = size;
                }
            });
        }
        for kept in &mut self.owned.kept {
            kept.size_is_gone = sizes.get(kept.owner).is_none();
        }
        self.brush.radius = self.fitted(self.brush.radius);
        self.numbers_taken_up();
        self.owned.between = BetweenRuns::AsLeft(sizes);
    }

    /// The file of the document the sizes are of, where the workbench has set
    /// it aside too.
    fn sizes_are_of(&self) -> Option<PathBuf> {
        self.document_path().map(whole)
    }

    /// What the sizes will be over what `comes`: asked before the document in
    /// place is let go.
    pub(in crate::app) fn sizes_for(&self, comes: Comes<'_>) -> SizesFor {
        let opened = match comes {
            Comes::Opened(path) => Some(whole(path)),
            Comes::Recovered | Comes::Another => None,
        };
        if opened.is_some() && opened == self.sizes_are_of() {
            return SizesFor::Same;
        }
        match &self.owned.between {
            BetweenRuns::AsLeft(left)
                if matches!(comes, Comes::Recovered)
                    || (opened.is_some() && opened.as_deref() == left.sculpt()) =>
            {
                SizesFor::AsLeft(left.clone())
            }
            _ => SizesFor::Afresh,
        }
    }

    /// Another document is in place: the size of each tool is what `sizes`
    /// says. The falloff and the strength of each stay. Whether the tool in
    /// hand has its own by that, in place of whatever was in hand.
    ///
    /// The kept brush a tool was in hand as is not changed by it, nor by a
    /// change of its size made over the document that went
    /// (`app/tool_own/since_taken.rs`).
    pub(in crate::app) fn tools_go_on(&mut self, sizes: SizesFor) -> bool {
        let in_hand = self.owned.of.radius;
        let left = match sizes {
            SizesFor::Same => {
                self.brush.radius = self.fitted(self.brush.radius);
                self.first_is_fitted(in_hand);
                return true;
            }
            SizesFor::AsLeft(left) => left,
            SizesFor::Afresh => Sizes::NONE,
        };
        for kept in &mut self.owned.kept {
            kept.size_is_gone = true;
        }
        for first in &mut self.owned.first {
            first.radius.take_if(|_| first.owner != in_hand);
        }
        for owner in Owner::every() {
            if let Some(size) = left.get(owner) {
                self.set_own(owner, |own| own.radius = size);
            }
        }
        if !matches!(self.owned.between, BetweenRuns::NotRead) {
            self.owned.between = BetweenRuns::Here(left.strangers());
        }
        let own = left.get(in_hand).is_some();
        if own {
            self.size_is_a_files(self.brush.radius);
        }
        own
    }

    /// The size a sculpt keeps with its view, which is the tool in hand's.
    pub(in crate::app) fn size_of_the_view(&mut self, view: &hani_core::View) {
        self.size_is_a_files(view.brush_radius);
    }

    fn size_is_a_files(&mut self, radius: f32) {
        self.brush.radius = self.fitted(radius);
        self.size_set_by_a_file();
    }

    /// The sizes as they are to be written.
    fn sizes_to_keep(&self) -> Option<Sizes> {
        let live = self.owned.of.radius;
        let mut of: BTreeMap<String, f32> = Owner::every()
            .filter(|owner| *owner == live || self.owned.has_kept(*owner))
            .map(|owner| (owner.name().to_string(), self.own(owner).radius))
            .collect();
        let here = self.sizes_are_of();
        match &self.owned.between {
            BetweenRuns::NotRead => return None,
            BetweenRuns::AsLeft(left) if here.is_none() && self.are_as_left(left) => {
                return Some(left.with(of));
            }
            BetweenRuns::AsLeft(left) => of.extend(left.strangers()),
            BetweenRuns::Here(strangers) => of.extend(strangers.clone()),
        }
        Some(Sizes::on(here.as_deref(), of))
    }

    /// Whether every size of `left` is as it was left, but for one that the
    /// document in place holds down.
    fn are_as_left(&self, left: &Sizes) -> bool {
        Owner::every().all(|owner| {
            let is = |size: f32| self.fitted(size) == self.fitted(self.own(owner).radius);
            left.get(owner).is_none_or(is)
        })
    }

    /// Write the tools' numbers, where one is other than the file was last
    /// given. See the module's heading for when.
    pub(in crate::app) fn keep_tools(&mut self) {
        if self.set_what_tools_have() {
            self.keep_settings();
        }
    }

    /// Set the store's rows to what the tools have, and say whether one was
    /// other.
    pub(in crate::app) fn set_what_tools_have(&mut self) -> bool {
        let Some(sizes) = self.sizes_to_keep() else {
            return false;
        };
        let mut other = self.settings.set_if_other(&TOOL_SIZES, sizes);
        let of = self.owned.of;
        for owner in Owner::every() {
            let has_been_in_hand = [of.falloff, of.strength].contains(&owner)
                || self.owned.kept.iter().any(|kept| kept.owner == owner);
            if let Some(setting) = shares_of(owner).filter(|_| has_been_in_hand) {
                let own = self.own(owner);
                let shares = Shares { profile: owner.profile(own), strength: own.strength };
                other |= self.settings.set_if_other(setting, Some(shares));
            }
        }
        other
    }

    /// [`Hani::keep_tools`] at the end of a message that `finishes` a change,
    /// unless a drag of a slider is still under way.
    pub(in crate::app) fn keep_tools_after(&mut self, finishes: bool) {
        if finishes && self.owed.is_empty() {
            self.keep_tools();
        }
    }
}

impl Own {
    /// This cross-section, which may be from a file, in place of the one it
    /// has: its flat middle is held to its range here. The curve under a Round
    /// one is left as it is.
    pub(super) fn take(&mut self, profile: super::Profile) {
        if let Some(curve) = profile.shape.curve() {
            self.falloff = curve;
        }
        self.round = profile.shape == super::Shape::Round;
        self.plateau = crate::app::studio::plateau_within(profile.plateau);
    }
}

#[cfg(test)]
#[path = "between_runs_tests.rs"]
mod between_runs_tests;
