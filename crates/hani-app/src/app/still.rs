// SPDX-License-Identifier: AGPL-3.0-only

//! When a setting is written: the one rule (issue 451).
//!
//! A change that is finished as it is made, a box ticked, a choice, a slider
//! let go, a number entered, is written then ([`Hani::keep_settings`]). One
//! that says no end is written once it has been still for [`STILL_FOR`]: a
//! slider stepped by the arrow keys or by Ctrl and the wheel, the window
//! moved, LIGHTING brought up or put away. And a close writes what is still
//! owed (`app/flush.rs`). So a crash loses half a second of settings at most.
//!
//! Nobody has to remember it: the store counts what is set in it, and that is
//! looked at as each message ends. The lights, which have a file of their
//! own, go by the same two times ([`Still`]).
//!
//! **A slider held still in the middle of a drag is written too.** That is
//! the value it is at, once, and it is not let go by it: what its release
//! owes (`Hani::owed`), an undo entry among it, waits for the release.
//!
//! **A write that failed is tried again** after [`AGAIN_AFTER`], and with the
//! next change. It is said once, by the start where that found a file no write
//! goes over and else as it fails, and again only by what a person sets with
//! a write of its own; those words go when a write is kept.

use std::time::Duration;

use web_time::Instant;

use super::Hani;
use super::status::Status;

/// How long a change is still before it is written.
const STILL_FOR: Duration = Duration::from_millis(500);

/// How long after a write that failed it is tried again.
const AGAIN_AFTER: Duration = Duration::from_secs(30);

/// When what has changed is to be written, if anything has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Still {
    due: Option<Instant>,
    /// The write it waits for was tried, and failed.
    failed: bool,
    /// That its writes fail has been said, and none has been kept since.
    said: bool,
}

impl Still {
    /// It changed at `now`.
    pub(super) fn changed(&mut self, now: Instant) {
        (self.due, self.failed) = (Some(now + STILL_FOR), false);
    }

    /// Its write was tried at `now`: nothing waits, or it waits for the next
    /// try.
    pub(super) fn tried(&mut self, now: Instant, kept: bool) {
        *self = if kept {
            Self::default()
        } else {
            Self { due: Some(now + AGAIN_AFTER), failed: true, said: true }
        };
    }

    pub(super) fn due(&self) -> Option<Instant> {
        self.due
    }

    pub(super) fn is_due(&self, now: Instant) -> bool {
        self.due.is_some_and(|due| due <= now)
    }

    pub(super) fn has_failed(&self) -> bool {
        self.failed
    }

    pub(super) fn is_said(&self) -> bool {
        self.said
    }
}

/// The settings store's.
#[derive(Debug, Default)]
pub(super) struct StoreStill {
    still: Still,
    /// How many times the store had been set when that was last looked at.
    seen: u64,
}

impl StoreStill {
    /// The start has said that a file was not read, which no write goes over.
    pub(super) fn said_at_start(&mut self) {
        self.still.said = true;
    }
}

impl Hani {
    /// The end of a message: whether it set anything that is not written.
    pub(super) fn note_what_was_set(&mut self, now: Instant) {
        self.keep_whether_lighting_is_shown();
        let times = self.settings.times_set();
        if times != self.store_still.seen {
            self.store_still.seen = times;
            if self.settings.owes() {
                self.store_still.still.changed(now);
            }
        }
    }

    /// The store was asked to write.
    pub(super) fn settings_tried(&mut self, kept: bool) {
        self.store_still.still.tried(Instant::now(), kept);
        self.store_still.seen = self.settings.times_set();
    }

    /// When the store is next to write, if it is owed anything.
    pub(super) fn settings_due(&self) -> Option<Instant> {
        self.store_still.still.due()
    }

    /// From the frame, or the timer when no frames come. Nobody asked for
    /// these writes, so what one that fails says goes after the line there
    /// is, which may be the start's offer of recovered work.
    pub(super) fn keep_what_is_still(&mut self, now: Instant) {
        let (before, unkept) = (self.status.clone(), self.said.unkept.clone());
        if self.store_still.still.is_due(now) {
            let said = self.store_still.still.is_said();
            if !self.keep_settings() {
                if said {
                    (self.status, self.said.unkept) = (before, unkept);
                } else {
                    self.status = Status::joined([before, self.status.clone()]);
                    self.said.unkept = Some(self.status.clone());
                }
            }
        }
        let before = self.status.clone();
        self.keep_lighting_when_still(now);
        if !self.status.is(&before) {
            self.status = Status::joined([before, self.status.clone()]);
        }
    }
}

#[cfg(test)]
#[path = "still_tests.rs"]
mod still_tests;
