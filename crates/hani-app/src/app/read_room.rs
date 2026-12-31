// SPDX-License-Identifier: AGPL-3.0-only

//! What a project may come to as it is opened: the memory ceiling, and what
//! the machine can spare at that moment (issue 757).
//!
//! The ceiling is what a person allows a document (`app/ceiling.rs`). It
//! says nothing of what the machine has left with everything else that runs
//! on it, so a file under it could still take the machine into its swap.
//! Every road that reads a project whole asks here, by [`ReadRoom::read`]:
//! Open and a recent file, the file opened again after an update, Recover
//! and the browser's store (`Hani::read_project`), and a model of the
//! library kept as a project, set down, taken up, pictured or taken in from
//! a file (`app/models.rs`). A mesh imported is made as fine as the same
//! room takes ([`ReadRoom::for_a_body_beside`], `app/document_io.rs`).
//!
//! What can be spared is asked afresh at each read (`web::spare_memory`).
//! What this application holds already, the document in hand with it, is out
//! of the machine's answer and is not counted again. Under [`LEAST`] the
//! answer is not held to, so that a busy machine does not refuse an everyday
//! sculpt; and a machine that says nothing, or nought, is one whose answer
//! is not known, and the ceiling alone holds.
//!
//! A refusal for want of memory says nothing about the file
//! ([`Refusal::for_want_of_memory`]): the same file opens when there is
//! room, so nothing is set aside or thrown away for one.

use std::io::Read;

use hani_core::{Charged, Document, ProjectError, ProjectState};

use super::Hani;
use super::gigabytes::Gigabytes;
use super::in_browser::BROWSER;
use super::refused_project::{section_words, words};

/// What a file may come to however little the machine can spare: the least
/// the ceiling itself can be set to.
const LEAST: u64 = super::ceiling::bytes(super::ceiling::FLOOR);

/// Who says what the machine can spare: `web::spare_memory` in the
/// application, and in a test a number the test names, so that no test reads
/// the machine it runs on. A plain function, so that it goes with a file to
/// the task that reads it.
pub(crate) type Spare = fn() -> Option<u64>;

/// Who is asked about the machine's memory.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Machine {
    /// What it can spare now.
    pub(super) spare: Spare,
    /// What it has in all: `web::memory`, which reads it once.
    pub(super) total: Spare,
}

impl Machine {
    /// The one this runs on.
    pub(super) const THIS: Self =
        Self { spare: crate::web::spare_memory, total: crate::web::memory };
    /// One that says nothing.
    pub(super) const SILENT: Self = Self { spare: || None, total: || None };
}

/// What a project read now is held to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ReadRoom {
    ceiling: u64,
    machine: Machine,
    /// What is known to be free whatever the machine says: see
    /// [`ReadRoom::with_at_least`].
    at_least: u64,
}

impl ReadRoom {
    /// Room under a ceiling of `ceiling` bytes on a machine that does not say
    /// what it can spare.
    #[cfg(test)]
    pub(crate) const fn under(ceiling: u64) -> Self {
        Self { ceiling, machine: Machine::SILENT, at_least: 0 }
    }

    /// The same, where `spare` bytes are known to be free though the machine
    /// may say less: what it said before this application let some of its own
    /// go, and that. A page's memory never shrinks, so in a browser the answer
    /// does not move for what was let go, and elsewhere what was let go is not
    /// all given back.
    pub(super) fn with_at_least(self, spare: u64) -> Self {
        Self { at_least: spare, ..self }
    }

    /// The memory ceiling, in bytes.
    pub(crate) fn ceiling(self) -> u64 {
        self.ceiling
    }

    /// The bytes a project may come to now, and what the machine can spare
    /// where that is what holds it.
    fn now(self) -> (u64, Option<u64>) {
        let said = (self.machine.spare)().unwrap_or(0);
        match Some(said.max(self.at_least)).filter(|spare| *spare > 0) {
            Some(spare) if spare.max(LEAST) < self.ceiling => (spare.max(LEAST), Some(spare)),
            _ => (self.ceiling, None),
        }
    }

    /// The bytes a project may come to now.
    pub(super) fn limit(self) -> u64 {
        self.now().0
    }

    /// Whether there is room enough more than the `limit` a read was refused
    /// at for it to be worth another try: an eighth of it. For what is drawn
    /// again and again, which would else read the file at every drawing.
    pub(super) fn is_more_than(self, limit: u64) -> bool {
        self.now().0.saturating_sub(limit) >= limit / 8
    }

    /// The bytes a body made of a mesh may come to now, in a document that
    /// holds `pictures` bytes of reference pictures besides: under the ceiling
    /// with them, and within what the machine can spare, which they are out
    /// of already.
    pub(super) fn for_a_body_beside(self, pictures: u64) -> u64 {
        self.limit().min(self.ceiling.saturating_sub(pictures))
    }

    /// Read a project whole, held to the ceiling and to what the machine can
    /// spare now. `length` is how many bytes `input` has, where that is
    /// known: a claim of more than those is damage, and not a want of memory.
    pub(crate) fn read(
        self,
        input: &mut impl Read,
        length: Option<u64>,
    ) -> Result<(Document, ProjectState), Refusal> {
        let (limit, spare) = self.now();
        hani_core::project::read_under(input, length, limit).map_err(|error| Refusal {
            error,
            limit,
            length: length.unwrap_or(0),
            spare,
            total: (self.machine.total)(),
        })
    }
}

/// Room under the ceiling a build ships with, for the tests that are not
/// about room.
#[cfg(test)]
pub(crate) const ROOMY: ReadRoom = ReadRoom::under(hani_core::project::MAX_DOCUMENT_BYTES);

/// Why a project was not read.
#[derive(Debug)]
pub(crate) struct Refusal {
    error: ProjectError,
    /// The bytes it was held to.
    limit: u64,
    /// How many bytes the file has, or nought where that is not known.
    length: u64,
    /// What the machine can spare, where the read was held to that and not to
    /// the ceiling.
    spare: Option<u64>,
    /// What the machine has in all, where it says.
    total: Option<u64>,
}

impl Refusal {
    /// Whether the file was refused for want of memory, by the ceiling or by
    /// what the machine can spare, and not for anything wrong with it.
    pub(crate) fn for_want_of_memory(&self) -> bool {
        matches!(self.error, ProjectError::TooMuchData { .. })
    }

    /// The bytes it was held to, where it was refused for want of memory.
    pub(super) fn limit(&self) -> Option<u64> {
        self.for_want_of_memory().then_some(self.limit)
    }

    /// What the machine had to spare, where it was refused for that and not by
    /// the ceiling: with more to spare the same file opens.
    pub(super) fn held_by_the_machine(&self) -> Option<u64> {
        self.spare.filter(|_| self.for_want_of_memory())
    }

    /// The words, after `could not read <file>: `. Held to the ceiling they
    /// are [`words`]'s; held to what the machine can spare they say that, and
    /// not that the ceiling should be raised, which would open nothing.
    pub(crate) fn words(&self) -> String {
        self.words_beside(0)
    }

    /// [`Refusal::words`], with a document of `in_hand` bytes held as the file
    /// was read. What they say to do is what would help (issue 824): nothing,
    /// for a file of more than the whole machine has; to put the sculpt in
    /// hand away, where it holds half or more of the memory that is taken; and
    /// if neither, to close other programs.
    pub(super) fn words_beside(&self, in_hand: u64) -> String {
        let (Some(spare), ProjectError::TooMuchData { at, bytes, .. }) = (self.spare, &self.error)
        else {
            return words(&self.error);
        };
        // As far as it was read, and no less than there is of the file.
        let needs = (*bytes).max(self.length);
        let what = match at {
            _ if self.length > *bytes => "it comes".to_string(),
            Charged::Bodies => "its bodies and masks come".to_string(),
            Charged::Section(section) => format!("with its {} it comes", section_words(*section)),
        };
        // The total where it passed, since the read goes no further.
        let bytes = Gigabytes::rounded_up(needs as f64);
        let who = if BROWSER { "this page" } else { "this computer" };
        if let Some(total) = self.total.filter(|total| needs >= *total) {
            let total = Gigabytes::rounded_down(total as f64);
            return format!("{what} to {bytes} or more, and {who} has {total} of memory in all");
        }
        let taken = self.total.map(|total| total.saturating_sub(spare));
        let lever = if in_hand > 0 && taken.is_some_and(|taken| in_hand >= taken / 2) {
            "; save the sculpt in hand, start a new one and open it again"
        } else if BROWSER {
            ""
        } else {
            "; close other programs and open it again"
        };
        let spare = Gigabytes::rounded_down(spare as f64);
        format!("{what} to {bytes} or more, and {who} has {spare} of memory to spare{lever}")
    }
}

/// Let go, for the memory, of what is kept only so as not to be made again: the
/// models made ready, the shapes of maps and the brush pictures, each made
/// again when it is next wanted. The panels' own pictures are not of a size to
/// matter, and would be drawn again at once. How many bytes came free: what the
/// hand or a thread holds still is not among them.
pub(super) fn let_what_is_kept_go() -> u64 {
    let gone = [super::models::let_go(), super::maps::let_go(), super::brush_pictures::let_go()];
    gone.iter().sum::<usize>() as u64
}

impl Hani {
    /// What a project read now is held to.
    pub(super) fn read_room(&self) -> ReadRoom {
        ReadRoom { ceiling: self.ceiling, machine: self.machine, at_least: 0 }
    }
}

#[cfg(test)]
mod tests;
