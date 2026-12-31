// SPDX-License-Identifier: AGPL-3.0-only

//! When a setting is written: the one rule (issue 451).
//!
//! A change that is finished as it is made, a box ticked, a choice, a slider
//! let go, a number entered, is written then ([`Hani::keep_settings`]). One
//! that says no end is written once it has been still for [`STILL_FOR`]: a
//! slider stepped by the arrow keys or by Ctrl and the wheel, a brush sized
//! by `[` and `]`, a tool taken up, the window moved, LIGHTING brought up or
//! put away. And a close writes what is still owed (`app/flush.rs`). So a
//! crash loses what was changing in its last half second, and what no write
//! would take.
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
//! next change. That a file is not kept is a state, and the status bar shows
//! it as long as it is so ([`Hani::not_kept`]).

use std::time::Duration;

use iced::Element;
use iced::widget::{container, text};
use web_time::Instant;

use super::Hani;
use crate::message::Message;
use crate::theme;

/// How long a change is still before it is written.
const STILL_FOR: Duration = Duration::from_millis(500);

/// How long after a write that failed it is tried again.
const AGAIN_AFTER: Duration = Duration::from_secs(30);

/// The most of the status bar that what is not kept takes, in logical pixels:
/// one file and a reason of the system's.
const WIDEST: f32 = 420.0;

/// When what has changed is to be written, if anything has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Still {
    due: Option<Instant>,
    /// The write it waits for was tried, and failed.
    failed: bool,
}

impl Still {
    /// It changed at `now`.
    pub(super) fn changed(&mut self, now: Instant) {
        *self = Self { due: Some(now + STILL_FOR), failed: false };
    }

    /// Its write was tried at `now`: nothing waits, or it waits for the next
    /// try.
    pub(super) fn tried(&mut self, now: Instant, kept: bool) {
        *self = if kept {
            Self::default()
        } else {
            Self { due: Some(now + AGAIN_AFTER), failed: true }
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
}

/// The settings store's.
#[derive(Debug, Default)]
pub(super) struct StoreStill {
    still: Still,
    /// How many times the store had been set when that was last looked at.
    seen: u64,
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

    /// Whether what was set waits to be still, and not for another try of a
    /// write that failed.
    pub(super) fn settings_wait(&self) -> bool {
        self.store_still.still.due().is_some() && !self.store_still.still.has_failed()
    }

    /// When the store is next to write, if it is owed anything.
    pub(super) fn settings_due(&self) -> Option<Instant> {
        self.store_still.still.due()
    }

    /// From the frame, or the timer when no frames come.
    pub(super) fn keep_what_is_still(&mut self, now: Instant) {
        if self.store_still.still.is_due(now) {
            self.keep_settings();
        }
        self.keep_lighting_when_still(now);
    }

    /// What is not kept, if anything is not, a file after another with why:
    /// asked as the status bar is drawn, which has it beside the line or the
    /// prompt, and written nowhere. So it covers nothing, no action writes
    /// over it, and it is there as long as it is so and no longer.
    pub(super) fn not_kept(&self) -> Option<String> {
        let unkept: Vec<&str> = self.files_not_kept().collect();
        (!unkept.is_empty()).then(|| unkept.join("; "))
    }

    fn files_not_kept(&self) -> impl Iterator<Item = &str> {
        self.settings.unkept().chain(self.lighting_unkept())
    }

    /// [`Self::not_kept`] on the status bar: the first file and why, of how
    /// many, and all of them on hover. No wider than [`WIDEST`],
    /// since the line and its prompt are to be read beside it.
    pub(super) fn not_kept_on_the_bar(&self) -> Option<Element<'_, Message>> {
        let all = self.not_kept()?;
        let first = self.files_not_kept().next()?;
        let words = match self.files_not_kept().count() - 1 {
            0 => first.to_string(),
            more => format!("1 of {}: {first}", more + 1),
        };
        Some(bounded(words, all))
    }
}

/// `words` in one row no wider than [`WIDEST`], and `all` on hover.
fn bounded<'a>(words: String, all: String) -> Element<'a, Message> {
    let words =
        text(words).size(theme::CAPTION_SIZE).color(theme::ERROR).wrapping(text::Wrapping::None);
    crate::ui::tip(container(words).max_width(WIDEST).clip(true), all)
}

#[cfg(test)]
#[path = "still_tests.rs"]
mod still_tests;
