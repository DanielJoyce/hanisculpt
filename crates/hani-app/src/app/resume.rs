// SPDX-License-Identifier: AGPL-3.0-only

//! The sculpt that was open when an update was put in, opened again by the
//! new build as it starts (issue 823).
//!
//! The old window closes only once the new build has been started, so the two
//! run side by side for a moment, and the old one still holds the sculpt: a
//! large one may not find the memory it needs until the old one is gone. So
//! where there is no memory for it the refusal is said, and it is tried again
//! by the clock, once a second for [`TRIES`] seconds, and read again only once
//! there is more room than it was refused at. It is let be as soon as there
//! is anything of the person's to lose, the document in hand has been saved,
//! or another is in place.

use std::path::PathBuf;
use std::time::Duration;

use web_time::Instant;

use super::Hani;
use super::document_io::NotOpened;
use super::tool_own::Comes;

const TRIES: u32 = 10;
const APART: Duration = Duration::from_secs(1);

/// A sculpt that is to be opened again once there is memory for it.
#[derive(Debug)]
pub(super) struct Resume {
    path: PathBuf,
    /// The document that was in place when it was refused.
    document: u64,
    /// The file it was in, if any: one saved since is the person's.
    file: Option<PathBuf>,
    /// The bytes it was held to.
    limit: u64,
    tries: u32,
    due: Instant,
}

impl Hani {
    /// Open the sculpt at `path`, which was open when the update was put in.
    pub(super) fn resume(&mut self, path: PathBuf, now: Instant) {
        self.resume_with(path, TRIES, now);
    }

    fn resume_with(&mut self, path: PathBuf, tries: u32, now: Instant) {
        match self.read_project(&path) {
            Ok((doc, state)) => self.adopt_project(&path, doc, state, Comes::Opened(&path)),
            Err(NotOpened::NoRoom { limit }) => {
                self.resume = (tries > 0).then(|| Resume {
                    path,
                    document: self.documents,
                    file: self.project_path.clone(),
                    limit,
                    tries,
                    due: now + APART,
                });
            }
            Err(NotOpened::Unopenable | NotOpened::Unreadable) => {}
        }
    }

    /// When it is next tried.
    pub(super) fn resume_due(&self) -> Option<Instant> {
        self.resume.as_ref().map(|resume| resume.due)
    }

    /// Try again, if it is time.
    pub(super) fn go_on_with_the_resume(&mut self, now: Instant) {
        let Some(mut resume) = self.resume.take_if(|resume| resume.due <= now) else { return };
        if self.documents != resume.document
            || self.project_path != resume.file
            || self.document_unsaved()
            || self.has_a_body_in_hand()
            || self.on_the_bench()
        {
            return;
        }
        resume.tries -= 1;
        // The last time, any more room at all is worth the reading.
        let room = self.read_room();
        let more = if resume.tries == 0 {
            room.limit() > resume.limit
        } else {
            room.is_more_than(resume.limit)
        };
        if more {
            self.resume_with(resume.path, resume.tries, now);
        } else if resume.tries > 0 {
            resume.due = now + APART;
            self.resume = Some(resume);
        }
    }
}
