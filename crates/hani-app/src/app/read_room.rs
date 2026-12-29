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
//! a file (`app/models.rs`).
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

use hani_core::{Charged, Document, Gigabytes, ProjectError, ProjectState};

use super::Hani;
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

/// What a project read now is held to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ReadRoom {
    ceiling: u64,
    spare: Spare,
}

impl ReadRoom {
    /// Room under a ceiling of `ceiling` bytes on a machine that does not say
    /// what it can spare.
    #[cfg(test)]
    pub(crate) const fn under(ceiling: u64) -> Self {
        Self { ceiling, spare: || None }
    }

    /// The memory ceiling, in bytes.
    pub(crate) fn ceiling(self) -> u64 {
        self.ceiling
    }

    /// The bytes a project may come to now, and what the machine said it can
    /// spare where that is what holds it.
    fn now(self) -> (u64, Option<u64>) {
        match (self.spare)().filter(|spare| *spare > 0) {
            Some(spare) if spare.max(LEAST) < self.ceiling => (spare.max(LEAST), Some(spare)),
            _ => (self.ceiling, None),
        }
    }

    /// Read a project whole, held to the ceiling and to what the machine can
    /// spare now.
    pub(crate) fn read(self, input: &mut impl Read) -> Result<(Document, ProjectState), Refusal> {
        let (limit, spare) = self.now();
        hani_core::project::read_under(input, limit).map_err(|error| Refusal { error, spare })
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
    /// What the machine said it can spare, where the read was held to that
    /// and not to the ceiling.
    spare: Option<u64>,
}

impl Refusal {
    /// Whether the file was refused for want of memory, by the ceiling or by
    /// what the machine can spare, and not for anything wrong with it.
    pub(crate) fn for_want_of_memory(&self) -> bool {
        matches!(self.error, ProjectError::TooMuchData { .. })
    }

    /// The words, after "could not read <file>: ". Held to the ceiling they
    /// are [`words`]'s; held to what the machine can spare they say that, and
    /// not that the ceiling should be raised, which would open nothing.
    pub(crate) fn words(&self) -> String {
        let (Some(spare), ProjectError::TooMuchData { at, bytes, .. }) = (self.spare, &self.error)
        else {
            return words(&self.error);
        };
        let what = match at {
            Charged::Bodies => "its bodies and masks come".to_string(),
            Charged::Section(section) => format!("with its {} it comes", section_words(*section)),
        };
        // The total where it passed, since the read goes no further.
        let bytes = Gigabytes::rounded_up(*bytes as f64);
        let spare = Gigabytes::rounded_down(spare as f64);
        let (who, lever) = if BROWSER {
            ("this page", "")
        } else {
            ("this computer", "; close other programs and open it again")
        };
        format!("{what} to {bytes} or more, and {who} has {spare} of memory to spare{lever}")
    }
}

impl Hani {
    /// What a project read now is held to.
    pub(super) fn read_room(&self) -> ReadRoom {
        ReadRoom { ceiling: self.ceiling, spare: self.spare }
    }
}

#[cfg(test)]
mod tests;
