// SPDX-License-Identifier: AGPL-3.0-only

//! A save of the project, off the thread that draws (issue 518).
//!
//! The save used to be one call on the thread that draws: encoding, writing,
//! reading back, syncing and renaming, 222 ms for a file of 350 MB. What that
//! thread pays now is a copy of the document ([`Document::snapshot`]), which
//! shares every brick of the field, the mask and the paint until one is
//! written: 2 ms for that file, which is painted all over, and the disk no
//! longer counts (`docs/PERFORMANCE.md`). So the file is what the document was at the
//! press whatever is done to it afterwards; the rest is the writing thread's
//! (`app/writer.rs`).
//!
//! What follows a save follows its answer ([`Hani::save_answered`]) and not
//! the press:
//!
//! - **The unsaved marker** goes with the answer, if nothing has changed
//!   since the press. `Hani::unsaved` is lowered at the press, so that it
//!   says whether anything changed after it; what the save has taken counts
//!   as unsaved until the answer all the same
//!   ([`Hani::document_unsaved`]), and is put back by a save that fails.
//! - **The crash net** goes when the file is in its place, and not before.
//! - **What puts another document in this one's place, or closes the
//!   window,** waits for the answer: `Class::waits_for_a_save`, asked of
//!   every message in one place ([`Hani::held_for_a_save`]). What has waited
//!   long can be told to go on without it (`app/save_waits.rs`), and the save
//!   is then left to itself ([`Left`]).
//! - **A change** waits for nothing, but where the memory ceiling has no room
//!   for it beside a save's copy, and then only until that copy is let go
//!   ([`Hani::let_a_copy_go`]).
//!
//! Saves are written one after another in the order they were pressed. One
//! that has not begun when the same file is asked for again is left out for
//! the later one, which has everything it had.
//!
//! **A browser's save is one of these saves** (issue 660). What differs is
//! who writes it ([`What`]): the browser's own storage, handed the bytes of
//! the file, whose answer is a message of the shelf's
//! ([`Hani::stored_in_browser`]), since a page has no thread to wait on.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};

#[cfg(test)]
use hani_core::project::Outline;

use super::shelf::IfTaken;
#[cfg(test)]
use super::writer::reads_back_as;
use super::writer::{Copied, Unsaved, Writing, nobody_answered};
use super::*;
use crate::files::{Links, Replacement};
use crate::message::ShelfMessage;
use crate::web::{NotStored, Stamp};

/// Whether a message lets the document go or puts another in its place, and
/// so waits until the saves under way are answered.
pub(super) fn waits_for_a_save(message: &Message) -> bool {
    message.class().waits_for_a_save
}

/// Where a save goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SaveTo {
    File(PathBuf),
    /// A browser's own storage, under this name. See `app/shelf.rs`.
    Browser(String),
}

impl SaveTo {
    /// The file this is, if it is one.
    #[cfg(not(target_arch = "wasm32"))]
    fn path(&self) -> Option<PathBuf> {
        match self {
            SaveTo::File(path) => Some(path.clone()),
            SaveTo::Browser(_) => None,
        }
    }

    /// What the status line calls it.
    fn shown(&self) -> String {
        match self {
            SaveTo::File(path) => crate::files::shown_path(path),
            SaveTo::Browser(name) => crate::files::shown(name),
        }
    }

    fn saving_words(&self) -> String {
        format!("saving {}…", self.shown())
    }

    fn waiting_words(&self) -> String {
        format!("waiting for {} to be saved", self.shown())
    }

    fn saved_words(&self) -> String {
        match self {
            SaveTo::File(_) => format!("saved {}", self.shown()),
            SaveTo::Browser(_) => format!("saved {} in this browser", self.shown()),
        }
    }

    fn failed_words(&self, why: Unsaved) -> String {
        let shown = self.shown();
        match (self, why) {
            (SaveTo::Browser(_), Unsaved::Written(why)) => {
                format!("could not save {shown} in this browser: {why}")
            }
            (_, Unsaved::Replaced(why)) => format!("could not replace {shown}: {why}"),
            (_, Unsaved::Written(why)) => format!("could not write {shown}: {why}"),
            // Nothing gives a save up.
            (_, Unsaved::GivenUp) => format!("could not write {shown}"),
        }
    }
}

/// What a save writes, and who writes it.
enum What {
    /// A copy of the document, by the writing thread.
    File { path: PathBuf, writing: Writing },
    /// The bytes of a `.hani` file, by the browser.
    Browser { name: String, bytes: Vec<u8>, if_taken: IfTaken },
}

/// A save asked for and not begun.
struct Save {
    to: SaveTo,
    what: What,
    /// Whether the document had a change in it that no save had taken.
    was_unsaved: bool,
}

/// The save being written.
struct Running {
    to: SaveTo,
    was_unsaved: bool,
    answer: Answer,
}

/// Where the answer to a save comes from.
enum Answer {
    Thread {
        writing: Writing,
        answer: Receiver<Result<(), Unsaved>>,
        net: NetToRemove,
    },
    /// A message, which cannot be waited for ([`Hani::stored_in_browser`]).
    Browser,
}

/// The crash net that a save makes needless and takes away once it is down,
/// or none. Taken back from a save left to itself: the net may be another
/// document's by the time that one is down.
type NetToRemove = Arc<Mutex<Option<PathBuf>>>;

/// A save that somebody was told not to wait for (`app/save_waits.rs`). It is
/// still written, by a thread that nothing else is written by, and what it
/// comes to is still said.
struct Left {
    path: PathBuf,
    writing: Writing,
    answer: Receiver<Result<(), Unsaved>>,
    /// Which document it was of (`Hani::documents`).
    document: u64,
}

/// The saves under way, and what waits for them.
#[derive(Default)]
pub(super) struct Saves {
    running: Option<Running>,
    waiting: VecDeque<Save>,
    /// The unsaved-work prompt was answered with Save: what it asked about is
    /// done once the document is down.
    go_on: bool,
    /// What was asked for and waits for the document to be down, in order.
    held: Vec<Message>,
    /// The saves of this run that failed, and what the status line says of
    /// each. One saved to the same file since is taken out.
    failed: Vec<(SaveTo, String)>,
    /// The status line as it was left by a save that failed. While it still
    /// reads so, nobody has been told anything since.
    failure_said: Option<String>,
    /// How long what waits has waited. See `app/save_waits.rs`.
    pub(super) waits: super::save_waits::SaveWaits,
    /// The saves left to themselves.
    left: Vec<Left>,
    /// Up while what waited goes on without them, and so asks nothing about
    /// the work in them.
    told_to_go_on: bool,
    /// The word that is to come of a save begun by a change that waited for
    /// the one before it ([`Hani::let_a_copy_go`]), until there is a task to
    /// hand it back with.
    word: Option<Task<Message>>,
    /// What the next save's thread waits for with the file written and its
    /// answer not said, for a test of what waits for which.
    #[cfg(test)]
    pub(super) held_once_written: Option<Receiver<()>>,
    /// What the last store begun may write over, which the browser is told
    /// and nothing else shows, for a test to look at.
    #[cfg(test)]
    pub(super) over: Option<(String, crate::web::Over)>,
}

impl Saves {
    /// Whether a save has been asked for and not answered.
    pub(super) fn under_way(&self) -> bool {
        self.running.is_some()
    }

    /// Whether what waited for the saves is still to be done or dropped
    /// ([`Hani::after_the_saves`]): a change may have taken their answers since
    /// ([`Hani::let_a_copy_go`]).
    fn owe_an_end(&self) -> bool {
        self.go_on || !self.held.is_empty() || !self.failed.is_empty()
    }

    /// Whether the unsaved-work prompt waits for the document to be down.
    pub(super) fn go_on(&self) -> bool {
        self.go_on
    }

    /// What was asked for and waits for the document to be down, in order.
    pub(super) fn held(&self) -> &[Message] {
        &self.held
    }

    /// Where every save not answered goes, those left to themselves first, for
    /// a person to read.
    pub(super) fn not_written(&self) -> String {
        let left = self.left.iter().map(|save| crate::files::shown_path(&save.path));
        let running = self.running.as_ref().map(|save| save.to.shown());
        let waiting = self.waiting.iter().map(|save| save.to.shown());
        left.chain(running).chain(waiting).collect::<Vec<_>>().join(", ")
    }

    /// Whether there is a save under way, and every one is a thread's, which
    /// goes on by itself.
    pub(super) fn can_be_left(&self) -> bool {
        let to_a_file = |save: &Save| matches!(save.what, What::File { .. });
        matches!(&self.running, Some(Running { answer: Answer::Thread { .. }, .. }))
            && self.waiting.iter().all(to_a_file)
    }

    /// Whether a save left to itself has not been answered.
    pub(super) fn any_left(&self) -> bool {
        !self.left.is_empty()
    }

    /// Whether what waited for the saves goes on without them, just now.
    pub(super) fn told_to_go_on(&self) -> bool {
        self.told_to_go_on
    }

    /// Wait until every save left to itself has its answer to give.
    #[cfg(test)]
    pub(super) fn wait_for_those_left(&self) {
        self.left.iter().for_each(|save| save.writing.wait_until_over());
    }

    /// The writes left to themselves that go to the file at `path`, which a
    /// later one is not to come before.
    fn left_at(&self, path: &Path) -> Vec<Writing> {
        let there = self.left.iter().filter(|save| save.path == path);
        there.map(|save| save.writing.clone()).collect()
    }

    /// Whether a change is in a save not answered, and so in no file yet.
    pub(super) fn hold_a_change(&self) -> bool {
        self.running.as_ref().is_some_and(|save| save.was_unsaved)
            || self.waiting.iter().any(|save| save.was_unsaved)
    }

    /// Where the last save not answered goes.
    pub(super) fn last_to(&self) -> Option<&SaveTo> {
        let waiting = self.waiting.back().map(|save| &save.to);
        waiting.or(self.running.as_ref().map(|save| &save.to))
    }

    /// Whether the unsaved-work prompt was answered with a save to `to`,
    /// which is under way: a second press is the first again.
    pub(super) fn go_on_after(&self, to: &SaveTo) -> bool {
        self.go_on && self.last_to() == Some(to)
    }

    /// Whether a save not answered goes to `to`.
    pub(super) fn go_to(&self, to: &SaveTo) -> bool {
        self.running.as_ref().is_some_and(|save| save.to == *to)
            || self.waiting.iter().any(|save| save.to == *to)
    }

    /// What the copies of the saves not answered may come to hold of their
    /// own ([`Writing::copy_held`]), and those of the saves left to themselves,
    /// which nothing waits for. A browser's has the bytes of its file.
    pub(super) fn copies_held(&self) -> u64 {
        let running = self.running.as_ref().map_or(0, |save| match &save.answer {
            Answer::Thread { writing, .. } => writing.copy_held(),
            Answer::Browser => 0,
        });
        let waiting = self.waiting.iter().map(|save| match &save.what {
            What::File { writing, .. } => writing.copy_held(),
            What::Browser { .. } => 0,
        });
        let left = self.left.iter().map(|save| save.writing.copy_held());
        waiting.chain(left).fold(running, u64::saturating_add)
    }

    /// Whether `status` is the line that says that a save failed.
    pub(super) fn say_a_failure_in(&self, status: &str) -> bool {
        self.failure_said.as_deref() == Some(status)
    }

    /// How many saves have not begun, for a test to count.
    #[cfg(test)]
    pub(super) fn waiting(&self) -> usize {
        self.waiting.len()
    }
}

/// The part a save of the file at `path` is written to.
fn save_part(path: &Path) -> Result<Replacement, Unsaved> {
    Replacement::begin(path, Links::Follow).map_err(Unsaved::written)
}

impl Hani {
    /// The file a plain Save goes to: the one the last save under way is
    /// going to, or the one the document is in. A browser's Save goes by
    /// the sculpt's name (`Hani::sculpt_name`).
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn save_target(&self) -> Option<PathBuf> {
        self.saves.last_to().and_then(SaveTo::path).or_else(|| self.project_path.clone())
    }

    /// Save the document as it is now to `path`, and return at once with it
    /// being written. What it comes to is said when it is known
    /// ([`Hani::save_answered`]).
    ///
    /// An autosave under way is given up and not waited for here: the save's
    /// thread waits until it has stopped, and takes the net away once the
    /// save is down.
    ///
    /// Nor is the save waited for where the memory ceiling has no room for a
    /// second document: its copy shares every brick until one is changed, and
    /// what would change one makes room first (`Hani::make_room_to_change`).
    pub(super) fn begin_save(&mut self, path: PathBuf) -> Task<Message> {
        self.give_up_autosave();
        let writing = Writing::of(self.copied());
        self.queue_a_save(SaveTo::File(path.clone()), What::File { path, writing })
    }

    /// Have the browser keep `bytes`, which are the document as it is now,
    /// under `name`. With `go_on`, the unsaved-work prompt asked for it, and
    /// what it asked about is done when they are kept.
    pub(super) fn begin_store(
        &mut self,
        name: String,
        bytes: Vec<u8>,
        if_taken: IfTaken,
        go_on: bool,
    ) -> Task<Message> {
        self.saves.go_on |= go_on;
        let to = SaveTo::Browser(name.clone());
        let stored = self.queue_a_save(to, What::Browser { name, bytes, if_taken });
        self.note_what_waits(self.window_the_prompt_closes());
        stored
    }

    /// Put a save of the document as it is now after those under way.
    fn queue_a_save(&mut self, to: SaveTo, what: What) -> Task<Message> {
        let mut save = Save { to, what, was_unsaved: self.take_the_changes() };
        if let Some(at) = self.saves.waiting.iter().position(|waiting| waiting.to == save.to)
            && let Some(earlier) = self.saves.waiting.remove(at)
        {
            save.was_unsaved |= earlier.was_unsaved;
            // What was answered of the name was answered of the later one.
            if let What::Browser { if_taken: IfTaken::Replace, .. } = earlier.what
                && let What::Browser { if_taken, .. } = &mut save.what
            {
                *if_taken = IfTaken::Replace;
            }
        }
        self.status = save.to.saving_words();
        self.saves.waiting.push_back(save);
        self.start_the_next_save()
    }

    /// The document as it is now, for a file to be written from.
    pub(super) fn copied(&self) -> Copied {
        Copied { doc: self.doc.snapshot(), state: self.project_state(), ceiling: self.ceiling }
    }

    /// The unsaved-work prompt answered with Save: what it asked about is
    /// done when the document is down, and the prompt stays up until then. A
    /// second press is the first again.
    pub(super) fn save_and_go_on(&mut self, path: PathBuf) -> Task<Message> {
        if self.saves.go_on_after(&SaveTo::File(path.clone())) {
            self.note_what_waits(self.window_the_prompt_closes());
            return Task::none();
        }
        self.saves.go_on = true;
        let begun = self.begin_save(path);
        self.note_what_waits(self.window_the_prompt_closes());
        begun
    }

    /// Hand the next save waiting to whoever writes it, if none is written.
    fn start_the_next_save(&mut self) -> Task<Message> {
        if self.saves.under_way() {
            return Task::none();
        }
        let Some(save) = self.saves.waiting.pop_front() else {
            return Task::none();
        };
        let Save { to, what, was_unsaved } = save;
        let (path, writing) = match what {
            What::File { path, writing } => (path, writing),
            What::Browser { name, bytes, if_taken } => {
                // Asked now and not at the press: a save before this one may
                // have made the name the document's own.
                let over = self.shelf.over(&name, if_taken);
                #[cfg(test)]
                {
                    self.saves.over = Some((name.clone(), over));
                }
                self.saves.running = Some(Running { to, was_unsaved, answer: Answer::Browser });
                let kept = name.clone();
                return Task::perform(crate::web::store(name, bytes, over), move |result| {
                    Message::Shelf(ShelfMessage::Saved { name: kept.clone(), result })
                });
            }
        };
        // The net this session writes, and never one that stands, offered and
        // not dealt with (issue 558).
        let net = Arc::new(Mutex::new(self.net.written().map(Path::to_path_buf)));
        let (answer, nudge) = self.write_on_a_thread(path, &writing, Arc::clone(&net));
        let answer = Answer::Thread { writing, answer, net };
        self.saves.running = Some(Running { to, was_unsaved, answer });
        nudge
    }

    /// Hand `writing` to the thread that writes, for the file at `path`: where
    /// its answer comes, and the word that it is there. With no thread the
    /// answer's other end is gone, which is taken for a save that failed, by
    /// the same road.
    fn write_on_a_thread(
        &mut self,
        path: PathBuf,
        writing: &Writing,
        net: NetToRemove,
    ) -> (Receiver<Result<(), Unsaved>>, Task<Message>) {
        let (answer_out, answer) = channel();
        let before = self.saves.left_at(&path);
        let write = writing.on_a_thread();
        #[cfg(test)]
        let held = self.saves.held_once_written.take();
        let nudge = self.autosave.writer.start("save", move || {
            // An older one to the same file is not to land over this one.
            before.iter().for_each(Writing::wait_until_over);
            // The file is begun here too: a disk that does not answer holds
            // whoever makes a file on it (issue 747).
            let saved = write.write(save_part(&path));
            #[cfg(test)]
            if let Some(held) = held {
                // Not for ever, so that a test of who waits for this fails.
                let _ = held.recv_timeout(std::time::Duration::from_secs(20));
            }
            // The work is in a file the person chose, so the net has nothing
            // left to protect, and one left would only offer to bring back
            // something older. Here and not with the answer: no autosave
            // begins while a save is under way, one given up for this save is
            // over, and a large file is not removed at no cost.
            if saved.is_ok()
                && let Some(net) = net.lock().unwrap_or_else(PoisonError::into_inner).take()
            {
                std::fs::remove_file(net).ok();
            }
            let _ = answer_out.send(saved);
            // Over, for one to the same file, once all of this is.
            drop(write);
        });
        (answer, nudge)
    }

    /// Go on with what waits for the saves under way, and leave them to
    /// themselves: *Go on without waiting* (`app/save_waits.rs`).
    ///
    /// They are still written, one after another, by the thread that has them,
    /// and what each comes to is said ([`Hani::hear_those_left`]). What is
    /// saved after them is another thread's, so that it does not stand behind
    /// a disk that does not answer; an autosave given up for one of them, and
    /// stuck too, may then land beside the next, which writes over it.
    ///
    /// What they hold is in no file until they are down, so the document is
    /// marked for as long as it is here still, a chooser dismissed say. The
    /// mark outlasts them: saved once more is better than taken for saved.
    pub(super) fn leave_the_saves(&mut self) -> Task<Message> {
        log::warn!("gone on with {} not written", self.saves.not_written());
        *self.document_marker() |= self.saves.hold_a_change();
        let document = self.documents;
        let mut tasks = Vec::new();
        if let Some(Running { to: SaveTo::File(path), answer, .. }) = self.saves.running.take()
            && let Answer::Thread { writing, answer, net } = answer
        {
            *net.lock().unwrap_or_else(PoisonError::into_inner) = None;
            self.saves.left.push(Left { path, writing, answer, document });
        }
        for save in std::mem::take(&mut self.saves.waiting) {
            if let What::File { path, writing } = save.what {
                let net = NetToRemove::default();
                let (answer, nudge) = self.write_on_a_thread(path.clone(), &writing, net);
                tasks.push(nudge);
                self.saves.left.push(Left { path, writing, answer, document });
            }
        }
        self.autosave.writer = super::writer::Writer::default();
        self.saves.waits = super::save_waits::SaveWaits::Not;
        // Said as they failed, and what they held is in the ones just left.
        self.saves.failed.clear();
        let go_on = std::mem::take(&mut self.saves.go_on);
        let held = std::mem::take(&mut self.saves.held);
        self.saves.told_to_go_on = true;
        if go_on && let Some(action) = self.confirm.take() {
            tasks.push(self.run_pending(action));
        }
        for message in held {
            tasks.push(self.update_once(message));
        }
        self.saves.told_to_go_on = false;
        Task::batch(tasks)
    }

    /// Take the answers there are of the saves left to themselves, and say what
    /// each came to. One that failed stops a close that waited for it, once.
    fn hear_those_left(&mut self) {
        // Asked first: with the last of them taken, no close waits for one.
        let closing = self.window_waiting_to_close().is_some();
        for save in std::mem::take(&mut self.saves.left) {
            let saved = match save.answer.try_recv() {
                Err(TryRecvError::Empty) => {
                    self.saves.left.push(save);
                    continue;
                }
                Err(TryRecvError::Disconnected) => Err(nobody_answered()),
                Ok(saved) => saved,
            };
            let to = SaveTo::File(save.path.clone());
            match saved {
                Ok(()) => {
                    self.recent.record(&save.path);
                    if save.document == self.documents {
                        *self.document_file() = Some(save.path);
                    }
                    self.status = to.saved_words();
                }
                Err(why) => {
                    let why = to.failed_words(why);
                    log::error!("{why}");
                    self.status.clone_from(&why);
                    self.saves.failure_said = Some(why.clone());
                    if closing {
                        self.saves.failed.push((to, why));
                    }
                }
            }
        }
    }

    /// A save may have been answered: take the answer if there is one. If it
    /// was taken already, by a change that waited for it, what waited for the
    /// save is done now.
    pub(super) fn save_may_be_done(&mut self) -> Task<Message> {
        let word = self.saves.word.take().unwrap_or_else(Task::none);
        self.hear_those_left();
        let heard = self.hear_the_save();
        Task::batch([word, heard])
    }

    fn hear_the_save(&mut self) -> Task<Message> {
        let Some(running) = &self.saves.running else {
            return self.after_the_saves();
        };
        let Answer::Thread { answer, .. } = &running.answer else {
            return Task::none();
        };
        match answer.try_recv() {
            // Told of one whose answer was taken already, and another runs.
            Err(TryRecvError::Empty) => Task::none(),
            Err(TryRecvError::Disconnected) => self.take_the_answer(Err(nobody_answered())),
            Ok(saved) => self.take_the_answer(saved),
        }
    }

    /// The browser has kept what it was handed under `name`, or refused it.
    /// An answer to no store under way is nobody's.
    pub(super) fn stored_in_browser(
        &mut self,
        name: String,
        result: Result<Stamp, NotStored>,
    ) -> Task<Message> {
        let to = SaveTo::Browser(name.clone());
        let Some(running) = self.saves.running.as_mut().filter(|running| running.to == to) else {
            return Task::none();
        };
        let saved = match result {
            Ok(stamp) => {
                self.shelf.stored_as(name, stamp);
                Ok(())
            }
            Err(NotStored::Refused(why)) => Err(Unsaved::Written(why)),
            Err(NotStored::Taken) => {
                // Another save to the name would be told the same: the one
                // question is about both.
                self.saves.waiting.retain(|save| {
                    let same = save.to == to;
                    running.was_unsaved |= same && save.was_unsaved;
                    !same
                });
                self.shelf.ask_about(name);
                Err(Unsaved::Written("another sculpt has that name".to_string()))
            }
        };
        self.take_the_answer(saved)
    }

    /// The browser is asked to delete what it keeps as `name`. If that is
    /// what the document is in, or is being stored in, the document is in no
    /// store until one that outlasts the deletion has it: the one under way,
    /// if it is under another name, or the first that has not begun, which
    /// the browser takes up after the deletion. With neither it is unsaved.
    pub(super) fn deleting_in_browser(&mut self, name: &str) {
        let of_that_name = |to: &SaveTo| matches!(to, SaveTo::Browser(to) if to == name);
        let under_way = self.saves.running.as_mut();
        let stored_there = under_way.as_ref().is_some_and(|running| of_that_name(&running.to));
        if !stored_there && !self.shelf.is_kept_as(name) {
            return;
        }
        if let Some(running) = under_way.filter(|running| !of_that_name(&running.to)) {
            running.was_unsaved = true;
        } else if let Some(next) = self.saves.waiting.front_mut() {
            next.was_unsaved = true;
        } else {
            *self.document_marker() = true;
        }
    }

    fn take_the_answer(&mut self, saved: Result<(), Unsaved>) -> Task<Message> {
        if let Some(running) = self.saves.running.take() {
            self.save_answered(&running.to, running.was_unsaved, saved);
        }
        let next = self.start_the_next_save();
        Task::batch([next, self.after_the_saves()])
    }

    /// Wait on this thread until one more of the saves' copies is let go, and
    /// say whether one was: nothing, where the copies still held are of saves
    /// left to themselves, or there is none.
    ///
    /// The save being written lets its copy go once it is encoded, and is not
    /// waited for further: the disk's last word may be long in coming (issue
    /// 747). A copy of one that has not begun goes only after the save before
    /// it is down, so for that one the answer is taken, and the next is begun.
    /// What waited for the saves is not done here: it comes with the word of
    /// the first of their threads ([`Hani::save_may_be_done`]).
    pub(super) fn let_a_copy_go(&mut self) -> bool {
        let Some(Running { answer: Answer::Thread { writing, .. }, .. }) = &self.saves.running
        else {
            return false;
        };
        if writing.holds_a_copy() {
            #[cfg(test)]
            self.autosave.writer.is_waited_for();
            writing.wait_for_the_copy();
            return true;
        }
        let holds = |save: &Save| match &save.what {
            What::File { writing, .. } => writing.holds_a_copy(),
            What::Browser { .. } => false,
        };
        if !self.saves.waiting.iter().any(holds) {
            return false;
        }
        let next = self.wait_for_the_answer();
        let word = self.saves.word.take().unwrap_or_else(Task::none);
        self.saves.word = Some(Task::batch([word, next]));
        true
    }

    /// Wait for the save being written, take its answer and begin the next,
    /// whose word is given back. Nothing, for one a browser is keeping, which
    /// cannot be waited for.
    fn wait_for_the_answer(&mut self) -> Task<Message> {
        let threads = |running: &mut Running| matches!(running.answer, Answer::Thread { .. });
        let Some(Running { to, was_unsaved, answer: Answer::Thread { answer, .. } }) =
            self.saves.running.take_if(threads)
        else {
            return Task::none();
        };
        #[cfg(test)]
        self.autosave.writer.is_waited_for();
        let saved = answer.recv().unwrap_or_else(|_| Err(nobody_answered()));
        self.save_answered(&to, was_unsaved, saved);
        self.start_the_next_save()
    }

    /// Wait for every save under way, on this thread, and do what waited for
    /// them. One a browser is keeping stays under way. For a replay's end, and
    /// the tests.
    pub(super) fn settle_saves(&mut self) -> Task<Message> {
        if !self.saves.under_way() {
            return Task::none();
        }
        while matches!(&self.saves.running, Some(Running { answer: Answer::Thread { .. }, .. })) {
            // Its answer is waited for here, so nobody need be told of it.
            let _ = self.wait_for_the_answer();
        }
        self.after_the_saves()
    }

    /// The file the document is in, where the workbench has set it aside too.
    fn document_file(&mut self) -> &mut Option<PathBuf> {
        match &mut self.bench {
            Some(bench) => &mut bench.project_path,
            None => &mut self.project_path,
        }
    }

    /// What a save came to: the document's file, its marker, and what the
    /// status line says. On a failure the file that was there is untouched,
    /// and the words are "could not", which `panel.rs` colours red.
    fn save_answered(&mut self, to: &SaveTo, was_unsaved: bool, saved: Result<(), Unsaved>) {
        self.saves.failed.retain(|(failed, _)| failed != to);
        let mut said = Vec::new();
        if let Err(why) = saved {
            let why = to.failed_words(why);
            log::error!("{why}");
            // What it had of the person's work is in the next save, or in no
            // file.
            match self.saves.waiting.front_mut() {
                Some(next) => next.was_unsaved |= was_unsaved,
                None => *self.document_marker() |= was_unsaved,
            }
            self.saves.failed.push((to.clone(), why));
        } else {
            match to {
                SaveTo::File(path) => {
                    *self.document_file() = Some(path.clone());
                    self.recent.record(path);
                }
                // The recent list is of files; the shelf lists these, and
                // has noted it.
                SaveTo::Browser(_) => *self.document_file() = None,
            }
            self.autosave.next_failure_is_news();
            if self.saves.waiting.is_empty() {
                said.push(to.saved_words());
            }
        }
        if let Some(next) = self.saves.waiting.front() {
            let waits = !self.saves.held.is_empty();
            said.push(if waits { next.to.waiting_words() } else { next.to.saving_words() });
        }
        said.extend(self.saves.failed.iter().map(|(_, why)| why.clone()));
        self.status = said.join("; ");
        self.saves.failure_said = (!self.saves.failed.is_empty()).then(|| self.status.clone());
    }

    /// The save was given up: neither what the prompt asked about nor what
    /// was held is done, now or after another save that is still out. The end
    /// of an update is not dropped, for the reason [`Hani::after_the_saves`]
    /// gives; no browser has one.
    pub(super) fn drop_what_goes_on(&mut self) -> Task<Message> {
        self.saves.held.retain(|message| matches!(message, Message::UpdateInstalled(..)));
        if std::mem::take(&mut self.saves.go_on) {
            return self.answer_confirm(ConfirmChoice::Cancel);
        }
        Task::none()
    }

    /// With every save answered, and any question about its name, what waited
    /// for them. If one failed nothing goes on: the status line says why, and
    /// what was asked for is asked for again by whoever wants it with that
    /// known.
    pub(super) fn after_the_saves(&mut self) -> Task<Message> {
        // A close waits for the saves left to themselves too.
        if self.saves.under_way()
            || self.shelf.asks()
            || self.window_waiting_to_close().is_some() && self.saves.failed.is_empty()
        {
            return Task::none();
        }
        let go_on = std::mem::take(&mut self.saves.go_on);
        let held = std::mem::take(&mut self.saves.held);
        let failed = std::mem::take(&mut self.saves.failed);
        self.saves.waits = super::save_waits::SaveWaits::Not;
        if !failed.is_empty() {
            // A change that waited for the save may have said its own words
            // since, and nobody has read these.
            if !self.saves.say_a_failure_in(&self.status) {
                let whys: Vec<String> = failed.into_iter().map(|(_, why)| why).collect();
                self.status = whys.join("; ");
                self.saves.failure_said = Some(self.status.clone());
            }
            // All but the end of an update, which comes once: the new build is
            // in its place, and the restart asks about the work.
            let ends = held.into_iter().find_map(|message| match message {
                Message::UpdateInstalled(id, Ok(build)) => Some((id, build)),
                _ => None,
            });
            return match ends {
                Some((id, build)) => self.update_installed_unsaved(id, build),
                None => Task::none(),
            };
        }
        let mut tasks = Vec::new();
        if go_on
            && !self.document_unsaved()
            && let Some(action) = self.confirm.take()
        {
            tasks.push(self.run_pending(action));
        }
        let held = held
            .into_iter()
            .fold(Task::none(), |before: Task<Message>, message| before.chain(Task::done(message)));
        tasks.push(held);
        Task::batch(tasks)
    }

    /// Keep `message` until the saves under way are answered, if it is one
    /// that waits for them; it is given back otherwise.
    pub(super) fn held_for_a_save(&mut self, message: Message) -> Option<Message> {
        let closes = self.window_closed_by(&message);
        let waits = self.saves.under_way()
            || self.saves.owe_an_end()
            || self.shelf.asks()
            || closes.is_some() && self.saves.any_left();
        if waits && waits_for_a_save(&message) {
            // The save may take long, or never be answered.
            if let Some(to) = self.saves.last_to() {
                self.status = to.waiting_words();
            } else if let Some(left) = self.saves.left.last() {
                self.status = SaveTo::File(left.path.clone()).waiting_words();
            }
            self.saves.held.push(message);
            self.note_what_waits(closes);
            return None;
        }
        Some(message)
    }

    /// Read a file back far enough to know it is this document: the check a
    /// save makes of what it wrote, for a test to make of a file.
    #[cfg(test)]
    pub(super) fn verify_written(&self, path: &Path) -> Result<(), String> {
        let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
        reads_back_as(&mut std::io::BufReader::new(file), &Outline::of(&self.doc))
    }

    /// Save, and wait for it: what a test of anything but the waiting wants.
    #[cfg(test)]
    pub(super) fn save_project(&mut self, path: &Path) {
        let _ = self.begin_save(path.to_path_buf());
        let _ = self.settle_saves();
    }
}
