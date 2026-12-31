// SPDX-License-Identifier: AGPL-3.0-only

//! The tools' own numbers kept between runs (issue 588), and what another
//! document does to them.
//!
//! The maintainer, on 2026-12-31: *"keep the tool settings between runs"*.
//! They are on the settings store, in `tools.conf`: a row for the sizes, and
//! for each tool a row for each of its falloff, its flat middle and its
//! strength that a control of it sets (`app/tool_own/written.rs`).
//!
//! # At a start
//!
//! Every tool has the numbers it was left at
//! ([`Hani::tools_as_they_were_left`]), after the palette has been read: the
//! tool in hand, which is Draw, is at what Draw was left at and not at what
//! its kept brush says, and is shown as changed where that brush says another
//! number, as it was when the application was closed. One that says none is at
//! its own and not changed. A kept brush of Draw's kind left in hand has its
//! numbers in its own file, and leaves none to Draw
//! (`app/tool_own/plain.rs`).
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
//!   start: they are as they were left. What was set meanwhile was set on the
//!   ball the application starts with. A sculpt opened again after an update
//!   is one of these;
//! - **anything else** (another file, a new sculpt, a mesh, a sculpt of the
//!   browser's shelf, which is in no file, and a crash net, which does not say
//!   what it is a net of): they start afresh, as they have since issue 579.
//!
//! Where the tool in hand has a size of its own by that, it is the one in
//! hand; and where not, the one the file keeps with its view is
//! ([`Hani::size_of_the_view`]). The workbench is no other document.
//!
//! Until something is opened or begun, the sizes go on being the ones of the
//! sculpt they were kept with, as long as none is changed: the application
//! started and closed again leaves them as they were. One set on the ball
//! makes them all the ball's.
//!
//! # When they are written
//!
//! At the end of a message that finishes a change ([`finishes_a_change`]), and
//! at a close, where one of them is other than what the file was given last,
//! and that value alone (`app/tool_own/plain.rs`). A slider owes its release
//! while it is dragged, a drag of the size (S) or the strength (U) is moves of
//! the pointer until its key is up, and the bracket keys repeat while they are
//! held: none is written at each step, and what the brackets set is written at
//! the next thing done.
//!
//! The sizes are written too as another document is put in place, so that the
//! file never has one sculpt's name with another's sizes, whatever becomes of
//! the run.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::plain::Plain;
use super::{Hani, Own, Owner, Sizes};
use crate::message::Message;
use crate::settings::{TOOL_SIZES, tool_rows};

/// How the sizes stand to what was kept of them.
#[derive(Debug, Clone)]
pub(super) enum BetweenRuns {
    /// Nothing was read, and nothing is written: a replay, which is laid with
    /// its own numbers.
    NotRead,
    /// The last run's, and nothing opened or begun since.
    AsLeft(Sizes),
    /// Of the document in place.
    Here {
        /// What the file has for tools this build does not know, set on this
        /// document too.
        strangers: BTreeMap<String, f32>,
        /// The document has just been put there, and the file has the sizes of
        /// the one before.
        to_write: bool,
    },
}

/// What is put in place of the document, as the sizes ask it.
#[derive(Debug, Clone, Copy)]
pub(in crate::app) enum Comes<'a> {
    /// The sculpt in this file.
    Opened(&'a Path),
    /// A sculpt in no file: a new one, a mesh, one the browser keeps, a crash
    /// net.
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

/// Whether the two are one file, under whatever name and through whatever
/// link: in a browser, or where one is not there to be asked, by the name
/// alone.
fn one_file(a: &Path, b: &Path) -> bool {
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| whole(path));
    whole(a) == whole(b) || crate::files::same_file(&real(a), &real(b))
}

impl Hani {
    /// The palette, and each tool as the last run left it: after the palette,
    /// whose Draw is in hand by then. By `asked` of the environment, a replay
    /// is laid with its own numbers on every machine, and a recording made
    /// with the ones its replay will have: neither reads any, nor leaves any.
    pub(in crate::app) fn tools_at_start(&mut self, asked: impl Fn(&str) -> Option<OsString>) {
        self.palette_at_start();
        if !crate::app::replay::is_asked_for(asked) {
            self.tools_as_they_were_left();
        }
    }

    /// Bring back the numbers the last run left. See the module's heading.
    pub(in crate::app) fn tools_as_they_were_left(&mut self) {
        self.settle_own();
        let sizes = self.settings.get(&TOOL_SIZES);
        let mut read = Vec::new();
        for rows in tool_rows() {
            let owner = rows.owner;
            // A shape that is not this tool's, by a hand in the file, is none.
            let falloff = rows.falloff.as_ref().and_then(|row| self.settings.get(row));
            let falloff =
                falloff.filter(|shape| owner.takes_a_profile() || shape.curve().is_some());
            let plateau = rows.plateau.as_ref().and_then(|row| self.settings.get(row));
            let strength = rows.strength.as_ref().and_then(|row| self.settings.get(row));
            let size = sizes.get(owner);
            // A line this build can make nothing of is one all the same, and
            // is left as it is.
            let is_new = !rows.every().any(|row| self.settings.had_a_line(row));
            if is_new && size.is_none() {
                continue;
            }
            read.push((owner, is_new));
            self.set_own(owner, |own| {
                if let Some(shape) = falloff {
                    own.take_the_shape(shape);
                }
                own.plateau = plateau.unwrap_or(own.plateau);
                own.strength = strength.unwrap_or(own.strength);
                own.radius = size.unwrap_or(own.radius);
            });
        }
        for kept in &mut self.owned.kept {
            kept.size_is_gone = sizes.get(kept.owner).is_none();
        }
        self.brush.radius = self.fitted(self.brush.radius);
        self.numbers_taken_up();
        let live = self.owned.of.falloff;
        if read.iter().all(|(owner, _)| *owner != live) {
            read.push((live, true));
        }
        for (owner, is_new) in read {
            self.plain_as_read(owner, is_new);
        }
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
            Comes::Opened(path) => path,
            Comes::Another => return SizesFor::Afresh,
        };
        if self.sizes_are_of().is_some_and(|open| one_file(&open, opened)) {
            return SizesFor::Same;
        }
        match &self.owned.between {
            BetweenRuns::AsLeft(left)
                if left.sculpt().is_some_and(|sculpt| one_file(sculpt, opened)) =>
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
        for plain in &mut self.owned.plain {
            plain.sized = false;
        }
        for owner in Owner::every() {
            if let Some(size) = left.get(owner) {
                self.set_own(owner, |own| own.radius = size);
                // Each was read at the start, and has been here since.
                let plain = self.owned.plain.iter_mut().find(|plain| plain.owner == owner);
                if let Some(plain) = plain {
                    plain.is_sized_at(size);
                }
            }
        }
        if !matches!(self.owned.between, BetweenRuns::NotRead) {
            // The sculpt they were kept with is what the file has already,
            // unless a size was set on the ball before it was opened.
            let to_write = left == Sizes::NONE || self.settings.get(&TOOL_SIZES) != left;
            self.owned.between = BetweenRuns::Here { strangers: left.strangers(), to_write };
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

    /// Write the tools' numbers, where one is other than the file was last
    /// given. See the module's heading for when.
    pub(in crate::app) fn keep_tools(&mut self) {
        if self.set_what_tools_have() {
            self.keep_settings();
        }
    }

    /// Set each of the store's rows whose value is other than it was given
    /// last, and say whether one was.
    pub(in crate::app) fn set_what_tools_have(&mut self) -> bool {
        if matches!(self.owned.between, BetweenRuns::NotRead) {
            return false;
        }
        self.note_the_plain();
        let spec = self.radius_spec();
        let mut other = false;
        for rows in tool_rows() {
            let of = |plain: &&mut Plain| plain.owner == rows.owner;
            let Some(plain) = self.owned.plain.iter_mut().find(of) else {
                continue;
            };
            let [given, has] = [plain.given, plain.has].map(|own| rows.owner.profile(own));
            let shape = rows.falloff.as_ref().map(|row| (row, given.shape != has.shape));
            let plateau = rows.plateau.as_ref().map(|row| (row, given.plateau != has.plateau));
            let strength = rows.strength.as_ref();
            let strength = strength.map(|row| (row, plain.given.strength != plain.has.strength));
            let is_set = plain.size_is_set(spec)
                || shape.is_some_and(|(_, set)| set)
                || plateau.is_some_and(|(_, set)| set)
                || strength.is_some_and(|(_, set)| set);
            let all = plain.is_new && is_set;
            if let Some((row, _)) = shape.filter(|(_, set)| all || *set) {
                other |= self.settings.set_if_other(row, Some(has.shape));
            }
            if let Some((row, _)) = plateau.filter(|(_, set)| all || *set) {
                other |= self.settings.set_if_other(row, Some(has.plateau));
            }
            if let Some((row, _)) = strength.filter(|(_, set)| all || *set) {
                other |= self.settings.set_if_other(row, Some(plain.has.strength));
            }
            plain.is_new &= !is_set;
            plain.given = Own { radius: plain.given.radius, ..plain.has };
        }
        // After them, which ask whether a size was set.
        self.set_the_sizes() || other
    }

    /// The same of the one row of the sizes: set where a tool's is other than
    /// it was, where the document has just been put in place, and where it is
    /// in another file than the row says, saved there since.
    fn set_the_sizes(&mut self) -> bool {
        let here = self.sizes_are_of();
        let spec = self.radius_spec();
        let mut plain: Vec<&mut Plain> =
            self.owned.plain.iter_mut().filter(|plain| plain.sized).collect();
        let (strangers, to_write) = match &self.owned.between {
            BetweenRuns::NotRead => return false,
            BetweenRuns::AsLeft(left) => (left.strangers(), false),
            BetweenRuns::Here { strangers, to_write } => (strangers.clone(), *to_write),
        };
        let elsewhere =
            here.is_some() && here.as_deref() != self.settings.get(&TOOL_SIZES).sculpt();
        if !(to_write || elsewhere || plain.iter().any(|plain| plain.size_is_set(spec))) {
            return false;
        }
        let mut of = strangers;
        for plain in &mut plain {
            if plain.size_is_set(spec) {
                plain.given.radius = plain.has.radius;
            }
            of.insert(plain.owner.name().to_string(), plain.given.radius);
        }
        if let BetweenRuns::Here { to_write, .. } = &mut self.owned.between {
            *to_write = false;
        }
        self.settings.set_if_other(&TOOL_SIZES, Sizes::on(here.as_deref(), of))
    }

    /// At the end of a message, with what the tools have noted:
    /// [`Hani::keep_tools`] where it `finishes` a change or has put another
    /// document in place, unless a drag of a slider is still under way.
    pub(in crate::app) fn keep_tools_after(&mut self, finishes: bool) {
        if matches!(self.owned.between, BetweenRuns::NotRead) {
            return;
        }
        self.note_the_plain();
        let another = matches!(self.owned.between, BetweenRuns::Here { to_write: true, .. });
        if (finishes || another) && self.owed.is_empty() {
            self.keep_tools();
        }
    }
}

impl Own {
    /// This cross-section, which may be from a file, in place of the one it
    /// has: its flat middle is held to its range here.
    pub(super) fn take(&mut self, profile: super::Profile) {
        self.take_the_shape(profile.shape);
        self.plateau = crate::app::studio::plateau_within(profile.plateau);
    }

    /// The curve under a Round one is left as it is.
    fn take_the_shape(&mut self, shape: super::Shape) {
        if let Some(curve) = shape.curve() {
            self.falloff = curve;
        }
        self.round = shape == super::Shape::Round;
    }
}

#[cfg(test)]
#[path = "between_runs_tests.rs"]
mod between_runs_tests;
