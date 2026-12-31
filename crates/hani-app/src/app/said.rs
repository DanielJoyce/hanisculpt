// SPDX-License-Identifier: AGPL-3.0-only

//! What the status bar shows: what an action said, or the prompt of the
//! tool in hand. Issue 283.
//!
//! Three tools put a prompt in the status bar while they are in hand,
//! saying what a press does: measuring (`app/measure.rs`), an insert
//! (`app/adding.rs`) and a stamp (`app/studio.rs`). The bar showed the
//! prompt whenever there was one, and the status line only when there was
//! none, so what a release of an insert said ("nothing was set down") was
//! never seen: a small map released in Transform left nothing and simply
//! vanished.
//!
//! **What an action said wins over the prompt until the next press.** The
//! lead's decision, 2026-12-10: one status line, not the two side by side,
//! and one rule for the three prompts. The prompt comes back on:
//!
//! - a press on the model or the view that begins something (not one an
//!   open menu swallows): a press of the left button, off the navigation
//!   cube ([`Hani::unsay_at_a_press`], from `on_pointer`). A press of the
//!   right or the middle button turns or slides the view, or opens the
//!   cube's menu, and begins nothing;
//! - a change of what is in hand: the workspace, the tool, the brush (its
//!   kind, or another brush taken up from the palette, of the same kind or
//!   not), the part to add, measuring armed or not, a stamp or not, one or
//!   a row of them, the Stroke strip's shape ([`InHand`]);
//! - undo and redo, after which what was said is no longer so;
//! - anything else written to the status line after it, which is then
//!   no longer what the action said.
//!
//! Moving the pointer does not bring it back. A drag held at its largest
//! ("At its largest: drag back in to make it smaller") is shown over what
//! the press that began it said, for as long as it is held.
//!
//! **Only what an action said, at the moment it said it.** Kept as the
//! words and what was in hand when they were said:
//!
//! - A press or a release on the view: whatever it wrote, whatever it did
//!   to what is in hand (a measurement taken puts measuring away).
//! - Any other message that is an action ([`is_an_action`]): what it
//!   wrote, if it left the same thing in hand. One that changes the tool,
//!   the part or the workspace brings the prompt back instead, which is
//!   what the prompt is for. The reply to something a person asked for
//!   is an action too: a file dialog's answer, a download, a printer's
//!   answer, a picture read in. What it writes wins over the prompt as
//!   its asking's would, and one that writes nothing and leaves what is in
//!   hand changes nothing, so a job that ends while the person does
//!   something else leaves their last line where it is (issue 488).
//! - What long work said as it ended, on the frame and not as an action
//!   ([`Hani::say`]).
//!
//! Never the frame, a wake of the clock, the pointer moving, a pen's
//! sample, the wheel, or an answer that came back by itself (an update
//! offered, the graphics adapter named): "smoothing N%", written each
//! frame by `app/smooth_body.rs`, does not win over a prompt.

use super::status::Status;
use super::{Hani, Insert, Tool};
use crate::message::{Message, Workspace};
use hani_core::BrushKind;

/// What decides the prompt: while all of it is as it was when an action
/// spoke, its words win over the prompt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct InHand {
    workspace: Workspace,
    tool: Tool,
    kind: BrushKind,
    /// Which brush, by how many have been taken up: Rivets and Rivet row
    /// are both Draw, and have prompts of their own. Not the name, which
    /// Save as new changes with the same brush in hand ("brush kept: ..."
    /// is what that action said).
    brush: u32,
    part: Option<Insert>,
    measuring: bool,
    stamping: bool,
    /// Whether a stamp is laid in a row, whose prompt is another.
    row: bool,
    /// The Stroke strip's shape: a press draws a line, or lays the brush
    /// (issue 591).
    stroke: Option<crate::sketch::Shape>,
}

/// What an action said, and what was in hand when it said it.
#[derive(Debug, Default)]
pub(super) struct Said {
    words: Option<(Status, InHand)>,
    /// The status line a press under a prompt took off the bar, kept until
    /// the gesture it began is over: put back if nothing said anything in
    /// its place, so that a press is never what erases it (the bug
    /// report's last message reads it). Taken off, and not left, so that
    /// the same words said again by the press or its release are seen as
    /// said again.
    covered: Option<Status>,
    /// The line that said to a person that what they set could not be kept.
    unkept: Option<Unkept>,
    /// What is said beside the line ([`Beside`]).
    beside: std::collections::BTreeMap<String, Beside>,
    /// How deep in `update` this is: a message one sends itself is part of
    /// the one that sent it, and only the outermost is judged.
    depth: u32,
}

/// A line that says that settings could not be kept, for the writes that are
/// kept to take it off.
#[derive(Debug)]
struct Unkept {
    line: Status,
    /// What it says of each file.
    of: std::collections::BTreeMap<&'static str, String>,
}

impl Unkept {
    fn line_of(of: &std::collections::BTreeMap<&'static str, String>) -> Status {
        Status::joined(of.values().cloned().map(Status::refused))
    }
}

/// Something that nobody asked for and that has gone wrong, a write of the
/// settings by the timer (`app/still.rs`): said beside the status line or the
/// prompt, whatever they say, and never in it. So it covers nothing, and
/// nothing has to be put back once it is no longer so. It is there until that,
/// or until an action that comes after it says something.
#[derive(Debug)]
struct Beside {
    words: String,
    /// Whether an action has begun since.
    aged: bool,
}

/// Whether a message is somebody's action, whose status line may win over
/// a prompt. What is not: the frame and what it does (the moves taken,
/// autosave, a smoothing's progress), a wake of the clock, a pen's sample,
/// the pointer moving or turning the wheel, the modifier keys, and answers
/// that come back by themselves.
pub(super) fn is_an_action(message: &Message) -> bool {
    message.class().is_an_action()
}

/// A press or a release on the view, of the mouse or a finger: what it
/// says wins even where it changed what is in hand.
pub(super) fn is_a_press_or_release(message: &Message) -> bool {
    message.class().is_a_press_or_release()
}

/// A prompt that says the drag going on is held at its largest. It is the
/// drag's own state, said for as long as it is so, and wins over what the
/// press that began the drag said ("baked Body 1 into one body", from a
/// shape placed before): issue 277 is what it costs to hide it.
fn is_held(prompt: &str) -> bool {
    prompt == super::adding::AT_ITS_LARGEST || prompt == super::rows::ROW_AT_ITS_LARGEST
}

/// What `update` keeps of the moment before an action, to judge it after.
pub(super) struct Before {
    status: Status,
    hand: InHand,
    press: bool,
}

impl Hani {
    fn in_hand(&self) -> InHand {
        InHand {
            workspace: self.desk.now,
            tool: self.tool,
            kind: self.brush.kind,
            brush: self.kept_as.taken,
            part: self.inserts.what,
            measuring: self.measure.armed,
            stamping: self.stamping(),
            row: self.studio.stamp_along > 0.0,
            stroke: self.sketch.stroke_shape,
        }
    }

    /// The prompt of the tool in hand, if it has one.
    pub(super) fn prompt(&self) -> Option<&'static str> {
        self.measure_prompt().or_else(|| self.insert_prompt()).or_else(|| self.stamp_prompt())
    }

    /// Whether the status line is what an action said, with the same in
    /// hand as when it was said.
    fn said_still(&self) -> bool {
        self.said
            .words
            .as_ref()
            .is_some_and(|(words, hand)| words.is(&self.status) && *hand == self.in_hand())
    }

    /// What the status bar shows, and whether it is the status line (and
    /// not a prompt). While a sketched line's stroke is laid, that it is
    /// (`app/rows.rs`): asked of what is owed and not written anywhere, so
    /// that it goes with the last of it and covers nothing said meanwhile.
    pub(super) fn status_shown(&self) -> (&str, bool) {
        if self.laying_a_line() {
            return (super::rows::LAYING, false);
        }
        match self.prompt() {
            Some(prompt) if is_held(prompt) || !self.said_still() => (prompt, false),
            _ => (self.status.words(), true),
        }
    }

    /// Write the status line as what an action said, from where the action
    /// is not a message of its own: long work that ends on the frame.
    pub(super) fn say(&mut self, words: Status) {
        self.said.words = Some((words.clone(), self.in_hand()));
        self.status = words;
    }

    /// Say to somebody who has just set something what could not be kept, of
    /// each file.
    pub(super) fn say_unkept(&mut self, failed: Vec<crate::settings::Failed>) {
        let of: std::collections::BTreeMap<_, _> =
            failed.into_iter().map(|failed| (failed.file, failed.words)).collect();
        for file in of.keys() {
            self.said.beside.remove(*file);
        }
        self.status = Unkept::line_of(&of);
        self.said.unkept = Some(Unkept { line: self.status.clone(), of });
    }

    /// `file` is kept: what said that it was not is no longer so.
    pub(super) fn unsay_unkept(&mut self, file: &str) {
        self.said.beside.remove(file);
        let Some(mut unkept) = self.said.unkept.take() else { return };
        let before = unkept.line.clone();
        if unkept.of.remove(file).is_some() {
            unkept.line = Unkept::line_of(&unkept.of);
            if self.said.covered.as_ref().is_some_and(|covered| covered.is(&before)) {
                self.said.covered = Some(unkept.line.clone());
            } else if before.is(&self.status) {
                if self.said_still() {
                    self.say(unkept.line.clone());
                } else {
                    self.status = unkept.line.clone();
                }
            }
        }
        if !unkept.of.is_empty() {
            self.said.unkept = Some(unkept);
        }
    }

    /// Say `words` beside the line, of `what`: a settings file's name, for
    /// [`Self::unsay_unkept`] to take them off by.
    pub(super) fn say_beside(&mut self, what: &str, words: String) {
        // The trail of a bug report notes the line's changes, and not these.
        self.breadcrumbs.crumb(&words);
        self.said.beside.insert(what.to_string(), Beside { words, aged: false });
    }

    /// What is said beside the line, if anything is.
    pub(super) fn said_beside(&self) -> Option<String> {
        let words: Vec<&str> = self.said.beside.values().map(|said| &*said.words).collect();
        (!words.is_empty()).then(|| words.join("; "))
    }

    /// An action begins: what it says takes the place of what is beside the
    /// line now, and not of what comes there while it is done.
    fn age_what_is_beside(&mut self) {
        for said in self.said.beside.values_mut() {
            said.aged = true;
        }
    }

    /// A press on the model or the view that begins something: the prompt
    /// comes back. Under a prompt, the status line is taken off the bar
    /// until the gesture is over (`Said::covered`).
    pub(super) fn unsay_at_a_press(&mut self) {
        self.said.words = None;
        if self.prompt().is_some() && self.said.covered.is_none() {
            self.said.covered = Some(std::mem::take(&mut self.status));
        }
    }

    /// Something is taken up whose prompt says what a press does, a part or
    /// the measure: the status line is the prompt's until something is said.
    /// The instruction was written in it as well, and was left there once the
    /// thing was put away (issue 336).
    pub(super) fn leave_it_to_the_prompt(&mut self) {
        self.unsay();
        self.said.covered = None;
        self.status = Status::default();
    }

    /// Undo or redo: what was said of what is undone is no longer so.
    pub(super) fn unsay(&mut self) {
        self.said.words = None;
    }

    /// Before a message: what is kept to judge it by, if it is the
    /// outermost and an action.
    pub(super) fn before_a_message(&mut self, message: &Message) -> Option<Before> {
        self.said.depth += 1;
        if self.said.depth != 1 || !is_an_action(message) {
            return None;
        }
        self.age_what_is_beside();
        Some(Before {
            status: self.status.clone(),
            hand: self.in_hand(),
            press: is_a_press_or_release(message),
        })
    }

    /// After a message: what it wrote is what an action said, if it wrote
    /// something and is one.
    pub(super) fn after_a_message(&mut self, before: Option<Before>) {
        self.said.depth -= 1;
        if let Some(before) = before {
            self.judge(before);
        }
        if self.said.depth == 0 {
            self.put_back_what_was_covered();
        }
    }

    /// Whether what a message wrote is what an action said.
    fn judge(&mut self, before: Before) {
        let hand = self.in_hand();
        let written = !self.status.is_none() && !self.status.is(&before.status);
        if written {
            self.said.beside.retain(|_, said| !said.aged);
        }
        if written && (before.press || hand == before.hand) {
            self.said.words = Some((self.status.clone(), hand));
        } else if hand != before.hand {
            // Let go, and not only covered: a tool taken up and put down
            // again leaves the same in hand as before, and the prompt is
            // what comes back.
            self.said.words = None;
        }
    }

    /// The gesture a press began is over: what it took off the bar goes
    /// back in the status line, under the prompt, if nothing was said in
    /// its place.
    fn put_back_what_was_covered(&mut self) {
        if !self.status.is_none() {
            self.said.covered = None;
        } else if self.drag.is_none()
            && let Some(covered) = self.said.covered.take()
        {
            self.status = covered;
        }
    }

    /// Run what a button of the puck does, which comes on the frame and not
    /// as a message, as the action it is.
    pub(super) fn as_an_action(&mut self, act: impl FnOnce(&mut Self)) {
        let before = Before { status: self.status.clone(), hand: self.in_hand(), press: false };
        self.age_what_is_beside();
        self.said.depth += 1;
        act(self);
        self.after_a_message(Some(before));
    }
}

#[cfg(test)]
mod tests;
