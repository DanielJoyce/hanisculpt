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
//!   ([`Hani::let_a_copy_go`]). A save whose turn has not come is encoded
//!   ahead of it for that, and its bytes, which wait for the disk, count
//!   against the ceiling in the copy's place.
//!
//! Saves are written one after another in the order they were pressed. One
//! that has not begun when the same file is asked for again is left out for
//! the later one, which has everything it had.
//!
//! What a save that is down may say of the document is one rule, for one left
//! to itself as for any other ([`Hani::a_save_is_down`]). It asks which save of
//! the document is the latest, and not which came down last.
//!
//! **A browser's save is one of these saves** (issue 660). What differs is
//! who writes it ([`What`]): the browser's own storage, handed the bytes of
//! the file, whose answer is a message of the shelf's
//! ([`Hani::stored_in_browser`]), since a page has no thread to wait on.

use std::collections::VecDeque;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

#[cfg(test)]
use hani_core::project::Outline;

use super::shelf::IfTaken;
#[cfg(test)]
use super::writer::reads_back_as;
use super::writer::{Copied, Unsaved, Writing, nobody_answered};
use super::*;
use crate::app::ShelfMessage;
use crate::files::{Links, Place, PutDown, Replacement, Turn};
use crate::web::{NotStored, Stamp};

/// Whether a message lets the document go or puts another in its place, and
/// so waits until the saves under way are answered.
pub(super) fn waits_for_a_save(message: &Message) -> bool {
    message.class().waits_for_a_save()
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
            // Nothing gives a save up, and only one left to itself is late:
            // nothing is said of that ([`Hani::hear_those_left`]).
            (_, Unsaved::GivenUp | Unsaved::Overtaken) => format!("could not write {shown}"),
        }
    }
}

/// What a save writes, and who writes it.
enum What {
    /// A copy of the document, by the writing thread.
    File { place: Arc<Place>, writing: Writing },
    /// The bytes of a `.hani` file, by the browser.
    Browser { name: String, bytes: Vec<u8>, if_taken: IfTaken },
}

impl What {
    fn writing(&self) -> Option<&Writing> {
        match self {
            Self::File { writing, .. } => Some(writing),
            Self::Browser { .. } => None,
        }
    }
}

/// Which save this is: of which document (`Hani::document`), and the how
/// many-th asked for. Of two saves of one document, the later has all that the
/// earlier has.
#[derive(Debug, Clone, Copy)]
struct Asked {
    document: u64,
    number: u64,
}

impl Asked {
    /// Whether this is a later save of the document that `other` is of.
    fn is_later_than(self, other: Self) -> bool {
        self.document == other.document && self.number > other.number
    }
}

/// A save asked for and not begun.
struct Save {
    asked: Asked,
    to: SaveTo,
    what: What,
    /// Whether the document had a change in it that no save had taken.
    was_unsaved: bool,
}

/// The save being written.
struct Running {
    asked: Asked,
    to: SaveTo,
    was_unsaved: bool,
    answer: Answer,
}

/// Where the answer to a save comes from.
enum Answer {
    Thread {
        place: Arc<Place>,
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
    asked: Asked,
    place: Arc<Place>,
    writing: Writing,
    answer: Receiver<Result<(), Unsaved>>,
}

/// What an Open holds the window for no longer than this to know which file on
/// the disk it is to read, while a save may be on its way there. Where the disk
/// takes longer it is held as if it were that file, until a thread has told
/// the two apart ([`Hani::tell_what_is_read_apart`]).
const TO_FIND_A_FILE: Duration = Duration::from_millis(200);

/// What an Open waits for ([`Saves::file_waited_for`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WaitedFor<'a> {
    /// A save that is to reach its file, which that save calls so.
    ASave(&'a Path),
    /// The disk of the file itself, to say which file it is.
    ItsDisk(&'a Path),
}

impl WaitedFor<'_> {
    fn words(self) -> String {
        match self {
            Self::ASave(path) => SaveTo::File(path.to_path_buf()).waiting_words(),
            Self::ItsDisk(path) => {
                format!("waiting for the disk of {} to answer", crate::files::shown_path(path))
            }
        }
    }
}

/// The saves under way, and what waits for them.
#[derive(Default)]
pub(super) struct Saves {
    running: Option<Running>,
    waiting: VecDeque<Save>,
    /// How many saves were asked for.
    asked: u64,
    /// The save whose file the document has ([`Hani::a_save_is_down`]).
    filed: Option<Asked>,
    /// The unsaved-work prompt was answered with Save: what it asked about is
    /// done once the document is down.
    go_on: bool,
    /// What was asked for and waits for the document to be down, in order.
    held: Vec<Message>,
    /// The file that the last of what was asked for is to read, if a save not
    /// answered had still to reach it.
    reads: Option<Arc<Place>>,
    /// What was asked of the disk of the file that is asked for again now, so
    /// that it is not asked anew.
    known: Option<Arc<Place>>,
    /// The file an Open waited for and what is to be said of it beside
    /// "opened": the save that was to reach it failed.
    not_reached: Option<(PathBuf, String)>,
    /// The saves of this run that failed, and what the status line says of
    /// each. One saved to the same file since is taken out.
    failed: Vec<(SaveTo, String)>,
    /// The status line as it was left by a save that failed. While it still
    /// reads so, nobody has been told anything since.
    pub(super) failure_said: Option<Status>,
    /// How long what waits has waited. See `app/save_waits.rs`.
    pub(super) waits: super::save_waits::SaveWaits,
    /// The saves left to themselves.
    left: Vec<Left>,
    /// The files that the saves of this run have put down, for one left to
    /// itself that comes after a later one to find there.
    down: PutDown,
    /// The status line that says that something waits for a save, and the line
    /// without that, for it to be taken back when it waits no longer
    /// ([`Hani::take_what_waits`]).
    waits_said: Option<(Status, Status)>,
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

    /// What waited for the saves, to be done or dropped: whether the prompt
    /// did, and what was asked for. The file that is to be read is known when
    /// it is asked for again.
    fn take_what_waits(&mut self) -> (bool, Vec<Message>) {
        self.waits = super::save_waits::SaveWaits::Not;
        let held = std::mem::take(&mut self.held);
        let again = |reads: &Arc<Place>| held.iter().any(|it| read_by(it) == Some(reads.asked()));
        self.known = self.reads.take().filter(again);
        (std::mem::take(&mut self.go_on), held)
    }

    /// Whether the unsaved-work prompt waits for the document to be down.
    pub(super) fn go_on(&self) -> bool {
        self.go_on
    }

    /// What was asked for and waits for the document to be down, in order.
    pub(super) fn held(&self) -> &[Message] {
        &self.held
    }

    /// The files on the disk that a save not answered is still to reach, those
    /// of the saves left to themselves first.
    fn on_their_way(&self) -> impl Iterator<Item = &Arc<Place>> {
        let left = self.left.iter().map(|save| &save.place);
        let running = self.running.iter().filter_map(|save| match &save.answer {
            Answer::Thread { place, .. } => Some(place),
            Answer::Browser => None,
        });
        let waiting = self.waiting.iter().filter_map(|save| match &save.what {
            What::File { place, .. } => Some(place),
            What::Browser { .. } => None,
        });
        left.chain(running).chain(waiting)
    }

    /// What the last thing asked for waits for, if it is to read a file that a
    /// save may have still to reach. Read now it is what was there before the
    /// save, so this is waited for, whatever else is gone on with.
    pub(super) fn file_waited_for(&self) -> Option<WaitedFor<'_>> {
        let reads = self.reads.as_ref()?;
        // Until its own disk has said which file it is it may be any of them,
        // and is known for one only by its spelling.
        let answered = reads.is_answered();
        let goes_there = |place: &&Arc<Place>| {
            if answered { place.may_be(reads) } else { place.asked() == reads.asked() }
        };
        if let Some(place) = self.on_their_way().find(goes_there) {
            return Some(WaitedFor::ASave(place.asked()));
        }
        let any = self.on_their_way().next().is_some();
        (any && !answered).then(|| WaitedFor::ItsDisk(reads.asked()))
    }

    /// Whether a save not answered is a later one than `asked`, of the same
    /// document.
    fn have_a_later_one(&self, asked: Asked) -> bool {
        let left = self.left.iter().map(|save| save.asked);
        let running = self.running.iter().map(|save| save.asked);
        let waiting = self.waiting.iter().map(|save| save.asked);
        left.chain(running).chain(waiting).any(|save| save.is_later_than(asked))
    }

    /// Where every save not answered goes, those left to themselves first, for
    /// a person to read.
    pub(super) fn not_written(&self) -> String {
        let left = self.left.iter().map(|save| crate::files::shown_path(save.place.asked()));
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
        self.wait_for_those_left_of(u64::MAX);
    }

    /// The same of those among the first `asked` saves ([`Self::asked`]).
    #[cfg(test)]
    pub(super) fn wait_for_those_left_of(&self, asked: u64) {
        let left = self.left.iter().filter(|save| save.asked.number <= asked);
        left.for_each(|save| save.writing.wait_until_over());
    }

    /// Wait until no save holds a copy.
    #[cfg(test)]
    pub(super) fn wait_for_the_copies(&self) {
        self.writings().for_each(Writing::wait_for_the_copy);
    }

    /// How many saves were asked for.
    #[cfg(test)]
    pub(super) fn asked(&self) -> u64 {
        self.asked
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
        self.writings().map(Writing::copy_held).fold(0, u64::saturating_add)
    }

    /// The files that the saves not answered are written to.
    fn writings(&self) -> impl Iterator<Item = &Writing> {
        let running = self.running.iter().filter_map(|save| match &save.answer {
            Answer::Thread { writing, .. } => Some(writing),
            Answer::Browser => None,
        });
        let waiting = self.waiting.iter().filter_map(|save| save.what.writing());
        running.chain(waiting).chain(self.left.iter().map(|save| &save.writing))
    }

    /// Whether `status` is the line that says that a save failed.
    pub(super) fn say_a_failure_in(&self, status: &Status) -> bool {
        self.failure_said.as_ref().is_some_and(|said| said.is(status))
    }

    /// How many saves have not begun, for a test to count.
    #[cfg(test)]
    pub(super) fn waiting(&self) -> usize {
        self.waiting.len()
    }
}

/// The project file that `message` reads, if it reads one. A crash net is none
/// ([`DocumentMessage::RecoverAutosave`]): no save goes to it.
fn read_by(message: &Message) -> Option<&Path> {
    match message {
        Message::Document(DocumentMessage::OpenRecent(path))
        | Message::Document(DocumentMessage::OpenChosen(Some(path))) => Some(path),
        _ => None,
    }
}

/// The part a save of the file at `path` is written to.
fn save_part(path: &Path, turn: Turn) -> Result<Replacement, Unsaved> {
    let part = Replacement::begin(path, Links::Follow).map_err(Unsaved::written)?;
    Ok(part.in_turn(turn))
}

/// A save asked for, its answers, and what the cards about one are answered with.
#[derive(Debug, Clone)]
pub enum SaveMessage {
    /// Save. Over the current file if there is one, otherwise as a new one.
    Requested,
    AsRequested,
    Chosen(Option<std::path::PathBuf>),
    /// The thread that writes projects is done with a save or an autosave:
    /// what it came to is waiting. See `app/writer.rs`.
    Answered,
    /// An answer to the unsaved-work prompt.
    ConfirmAnswered(ConfirmChoice),
    /// The answer to the card of something that waits long for a save.
    WaitAnswered(WaitChoice),
    /// A path chosen by the Save button *inside* the prompt. Separate from
    /// `Chosen` because this one continues to the pending action after a
    /// successful write, and must not after a failed one.
    ThenContinue(Option<std::path::PathBuf>),
}

impl Hani {
    /// What a message of a save does.
    pub(super) fn save_changed(&mut self, message: SaveMessage) -> Task<Message> {
        match message {
            SaveMessage::ConfirmAnswered(choice) => return self.answer_confirm(choice),
            SaveMessage::WaitAnswered(choice) => return self.wait_answered(choice),
            SaveMessage::ThenContinue(path) => {
                let Some(path) = path else {
                    // The save dialog was dismissed. That is not an answer to
                    // the prompt, so the prompt stays up.
                    return Task::none();
                };
                return self.save_and_go_on(path);
            }
            // In a browser, kept there. See `app/shelf.rs`.
            #[cfg(target_arch = "wasm32")]
            SaveMessage::Requested => {
                return self.shelf_save();
            }
            #[cfg(target_arch = "wasm32")]
            SaveMessage::AsRequested => {
                return self.shelf_changed(crate::app::ShelfMessage::Opened);
            }
            #[cfg(not(target_arch = "wasm32"))]
            SaveMessage::Requested => match self.save_target() {
                // Save over the file it came from; with no file yet this is a
                // Save As, which is what a first Save should do.
                Some(path) => return self.begin_save(path),
                None => {
                    return Task::perform(pick_project_to_save(self.last_folder.clone()), |path| {
                        Message::Save(SaveMessage::Chosen(path))
                    });
                }
            },
            #[cfg(not(target_arch = "wasm32"))]
            SaveMessage::AsRequested => {
                return Task::perform(pick_project_to_save(self.last_folder.clone()), |path| {
                    Message::Save(SaveMessage::Chosen(path))
                });
            }
            SaveMessage::Chosen(path) => {
                if let Some(path) = path {
                    return self.begin_save(path);
                }
            }
            SaveMessage::Answered => {
                self.hear_the_autosave();
                return self.save_may_be_done();
            }
        }
        Task::none()
    }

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
        let place = Place::of(&path);
        let begun = self.queue_a_save(SaveTo::File(path), What::File { place, writing });
        // An Open that waits already may be of this file too.
        Task::batch([begun, self.tell_what_is_read_apart()])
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
        self.saves.asked += 1;
        let asked = Asked { document: self.which_document(), number: self.saves.asked };
        let mut save = Save { asked, to, what, was_unsaved: self.take_the_changes() };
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
        self.status = Status::told(save.to.saving_words());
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
        if let Some(PendingAction::OpenRecent(opened)) = &self.confirm {
            self.saves.reads = Some(Place::of(opened));
        }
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
        let Save { asked, to, what, was_unsaved } = save;
        let (place, writing) = match what {
            What::File { place, writing } => (place, writing),
            What::Browser { name, bytes, if_taken } => {
                // Asked now and not at the press: a save before this one may
                // have made the name the document's own.
                let over = self.shelf.over(&name, if_taken);
                #[cfg(test)]
                {
                    self.saves.over = Some((name.clone(), over));
                }
                let answer = Answer::Browser;
                self.saves.running = Some(Running { asked, to, was_unsaved, answer });
                let kept = name.clone();
                return Task::perform(crate::web::store(name, bytes, over), move |result| {
                    Message::Shelf(ShelfMessage::Saved { name: kept.clone(), result })
                });
            }
        };
        // The net this session writes, and never one that stands, offered and
        // not dealt with (issue 558).
        let net = Arc::new(Mutex::new(self.net.written().map(Path::to_path_buf)));
        let (answer, nudge) = self.write_on_a_thread(asked, &place, &writing, Arc::clone(&net));
        let answer = Answer::Thread { place, writing, answer, net };
        self.saves.running = Some(Running { asked, to, was_unsaved, answer });
        nudge
    }

    /// Hand `writing` to the thread that writes, for the file at `place`: where
    /// its answer comes, and the word that it is there. With no thread the
    /// answer's other end is gone, which is taken for a save that failed, by
    /// the same road.
    fn write_on_a_thread(
        &mut self,
        asked: Asked,
        place: &Arc<Place>,
        writing: &Writing,
        net: NetToRemove,
    ) -> (Receiver<Result<(), Unsaved>>, Task<Message>) {
        let (answer_out, answer) = channel();
        let left = self.saves.left.iter();
        let (left, writings): (Vec<_>, Vec<_>) =
            left.map(|save| (Arc::clone(&save.place), save.writing.clone())).unzip();
        if left.is_empty() {
            // Nothing asked for before this one is still to land.
            self.saves.down.forget();
        }
        let turn = self.saves.down.turn(asked.number);
        let place = Arc::clone(place);
        let write = writing.on_a_thread();
        #[cfg(test)]
        let held = self.saves.held_once_written.take();
        let nudge = self.autosave.writer.start("save", move || {
            // An older one to the same file is not to land over this one. Which
            // file it is, and the file begun, are asked of the disk here: one
            // that does not answer holds whoever asks (issue 747). A file whose
            // own folder answers is not on the disk that does not, so an older
            // one on such a disk holds this no longer than a moment, by the
            // same path too: the disk may be mounted anew. Where the two are
            // one file after all, the older one gives way to this.
            place.tell_from(&left);
            for (left, writing) in left.iter().zip(&writings) {
                if left.is(&place) {
                    writing.wait_until_over();
                }
            }
            let saved = write.write(save_part(place.asked(), turn));
            #[cfg(test)]
            if let Some(held) = held {
                // Not for ever, so that a test of who waits for this fails.
                let _ = held.recv_timeout(Duration::from_secs(20));
            }
            // The work is in a file the person chose, so the net has nothing
            // left to protect, and one left would only offer to bring back
            // something older. Here and not with the answer: no autosave
            // begins while a save is under way, one given up for this save is
            // over, and a large file is not removed at no cost.
            if saved.is_ok() {
                // Out of its lock first: the thread that draws takes that to go
                // on without this save, and is not to wait for the net's disk.
                let net = net.lock().unwrap_or_else(PoisonError::into_inner).take();
                if let Some(net) = net {
                    std::fs::remove_file(net).ok();
                }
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
        let mut tasks = Vec::new();
        if let Some(Running { asked, answer, .. }) = self.saves.running.take()
            && let Answer::Thread { place, writing, answer, net } = answer
        {
            *net.lock().unwrap_or_else(PoisonError::into_inner) = None;
            self.saves.left.push(Left { asked, place, writing, answer });
        }
        for save in std::mem::take(&mut self.saves.waiting) {
            if let What::File { place, writing } = save.what {
                let net = NetToRemove::default();
                let (answer, nudge) = self.write_on_a_thread(save.asked, &place, &writing, net);
                tasks.push(nudge);
                self.saves.left.push(Left { asked: save.asked, place, writing, answer });
            }
        }
        // One that stands behind another's disk may be on one that answers.
        for left in &self.saves.left {
            left.place.find_within(Duration::ZERO);
        }
        self.autosave.writer = super::writer::Writer::default();
        // Said as they failed, and what they held is in the ones just left.
        self.saves.failed.clear();
        let (go_on, mut held) = self.take_what_waits();
        self.saves.told_to_go_on = true;
        match self.confirm.take_if(|_| go_on) {
            // Asked for as at first: one of the saves just left may have still
            // to reach that file.
            Some(PendingAction::OpenRecent(path)) => {
                held.insert(0, Message::Document(DocumentMessage::OpenRecent(path)))
            }
            Some(action) => tasks.push(self.run_pending(action)),
            None => {}
        }
        for message in held {
            tasks.push(self.update_once(message));
        }
        self.saves.told_to_go_on = false;
        Task::batch(tasks)
    }

    /// Take the answers there are of the saves left to themselves, and say what
    /// each came to. One that failed stops a close that waited for it, once. One
    /// that found a later save in its file is over, and nothing is said of it:
    /// the file, the document and the words are the later one's.
    fn hear_those_left(&mut self) {
        // Asked first: with the last of them taken, no close waits for one.
        let closing = self.window_waiting_to_close().is_some();
        let mut heard = Vec::new();
        for save in std::mem::take(&mut self.saves.left) {
            match save.answer.try_recv() {
                Err(TryRecvError::Empty) => self.saves.left.push(save),
                Err(TryRecvError::Disconnected) => heard.push((save, Err(nobody_answered()))),
                Ok(saved) => heard.push((save, saved)),
            }
        }
        for (save, saved) in heard {
            let to = SaveTo::File(save.place.asked().to_path_buf());
            if let Err(Unsaved::Overtaken) = saved {
                log::info!("{} has a later save, and keeps it", to.shown());
            } else if let Err(why) = saved {
                let why = to.failed_words(why);
                log::error!("{why}");
                self.status = Status::refused(why.clone());
                self.saves.failure_said = Some(self.status.clone());
                if closing {
                    self.saves.failed.push((to, why));
                } else if let Some(reads) = &self.saves.reads
                    && reads.waits_for(&save.place)
                {
                    // What waited for it goes on, and says this too.
                    self.saves.not_reached = Some((reads.asked().to_path_buf(), why));
                }
            } else if let Some(saved) = self.a_save_is_down(save.asked, &to) {
                self.status = Status::told(saved);
            }
        }
    }

    /// The save `asked` for is down in `to`: what it may say of the document,
    /// for one waited for and one left to itself alike. The words for the
    /// status line are given back, if there are any to say.
    ///
    /// Saves may come down in another order than they were asked for, once
    /// some were left to themselves. So the document is in this file only if it
    /// is this save's still, and in no file of a later one; and it is "saved"
    /// only if no later one is down or still to come. A later one that failed
    /// is neither: the work before it is in this file, and in no other.
    fn a_save_is_down(&mut self, asked: Asked, to: &SaveTo) -> Option<String> {
        let later_is_down = self.saves.filed.is_some_and(|filed| filed.is_later_than(asked));
        if asked.document == self.which_document() && !later_is_down {
            self.saves.filed = Some(asked);
            // None for a browser's: the shelf has noted that one.
            *self.document_file() = to.path();
        }
        // The recent list is of files; the shelf lists a browser's.
        if let SaveTo::File(path) = to {
            self.recent.record(path);
            self.last_folder.used(path);
            self.saves.not_reached.take_if(|(reached, _)| reached == path);
        }
        self.autosave.next_failure_is_news();
        let last = !later_is_down && !self.saves.have_a_later_one(asked);
        last.then(|| to.saved_words())
    }

    /// The project at `path` was opened or refused, and the status line says
    /// which. If it was waited for and the save that was to reach it failed,
    /// that is said beside it: what is there is what was there before.
    pub(super) fn say_what_did_not_reach(&mut self, path: &Path) {
        if let Some((_, why)) = self.saves.not_reached.take_if(|(opened, _)| opened == path) {
            self.status = Status::joined([self.status.clone(), Status::refused(why)]);
            self.saves.failure_said = Some(self.status.clone());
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
            self.save_answered(running.asked, &running.to, running.was_unsaved, saved);
        }
        let next = self.start_the_next_save();
        Task::batch([next, self.after_the_saves()])
    }

    /// Have one more of the saves' copies let go, on this thread, for a change
    /// that adds `growth` bytes, and say whether one was: nothing, where the
    /// copies still held are of saves left to themselves and have no room for
    /// their bytes, or there is none.
    ///
    /// The save being written lets its copy go once it is encoded, and is not
    /// waited for further: the disk's last word may be long in coming (issue
    /// 747). One whose turn at the disk has not come is encoded here, where the
    /// ceiling has room for its bytes ([`Writing::encode_ahead`]), and still
    /// goes to the disk in its turn. Where it has not, or the bytes themselves
    /// are too many, the save being written is waited for to its end, its
    /// answer taken and the next begun. What waited
    /// for the saves is not done here: it comes with the word of the first of
    /// their threads ([`Hani::save_may_be_done`]).
    pub(super) fn let_a_copy_go(&mut self, growth: u64) -> bool {
        let writings = || self.saves.writings();
        let ahead = writings().filter(|save| !save.holds_a_copy()).map(Writing::copy_held).sum();
        let document = self.charged().saturating_add(growth);
        let room = self.ceiling.saturating_sub(document).saturating_sub(ahead);
        if let Some(Running { answer: Answer::Thread { writing, .. }, .. }) = &self.saves.running
            && writing.holds_a_copy()
        {
            #[cfg(test)]
            self.autosave.writer.is_waited_for();
            // Its thread may be waiting for the disk to say where the file is,
            // or for a save left to itself, and is not at the copy yet.
            if !writing.encode_ahead(room) {
                writing.wait_for_the_copy();
            }
            return true;
        }
        if writings().any(|save| save.holds_a_copy() && save.encode_ahead(room)) {
            return true;
        }
        let left: u64 = self.saves.left.iter().map(|save| save.writing.copy_held()).sum();
        if self.saves.copies_held() == left {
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
        let Some(Running { asked, to, was_unsaved, answer: Answer::Thread { answer, .. } }) =
            self.saves.running.take_if(threads)
        else {
            return Task::none();
        };
        #[cfg(test)]
        self.autosave.writer.is_waited_for();
        let saved = answer.recv().unwrap_or_else(|_| Err(nobody_answered()));
        self.save_answered(asked, &to, was_unsaved, saved);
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

    /// Which document is the open one, where the workbench has set it aside too.
    fn which_document(&self) -> u64 {
        self.bench.as_ref().map_or(self.document, |bench| bench.document)
    }

    /// The file the document is in, where the workbench has set it aside too.
    pub(super) fn document_path(&self) -> Option<&Path> {
        self.bench.as_ref().map_or(&self.project_path, |bench| &bench.project_path).as_deref()
    }

    /// The same, to be changed.
    fn document_file(&mut self) -> &mut Option<PathBuf> {
        match &mut self.bench {
            Some(bench) => &mut bench.project_path,
            None => &mut self.project_path,
        }
    }

    /// What a save came to: the document's file, its marker, and what the
    /// status line says. On a failure the file that was there is untouched,
    /// and what is said is a refusal.
    fn save_answered(
        &mut self,
        asked: Asked,
        to: &SaveTo,
        was_unsaved: bool,
        saved: Result<(), Unsaved>,
    ) {
        self.saves.failed.retain(|(failed, _)| failed != to);
        let mut said = Vec::new();
        let mut waits = None;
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
            said.extend(self.a_save_is_down(asked, to).map(Status::told));
        }
        if let Some(next) = self.saves.waiting.front() {
            if self.saves.held.is_empty() {
                said.push(Status::told(next.to.saving_words()));
            } else {
                waits = Some(next.to.waiting_words());
            }
        }
        said.extend(self.saves.failed.iter().map(|(_, why)| Status::refused(why.as_str())));
        self.status = Status::joined(said);
        self.saves.waits_said = None;
        if let Some(waits) = waits {
            self.say_that_it_waits(&waits);
        }
        self.saves.failure_said = (!self.saves.failed.is_empty()).then(|| self.status.clone());
    }

    /// The save was given up: neither what the prompt asked about nor what
    /// was held is done, now or after another save that is still out. The end
    /// of an update is not dropped, for the reason [`Hani::after_the_saves`]
    /// gives; no browser has one.
    pub(super) fn drop_what_goes_on(&mut self) -> Task<Message> {
        self.saves
            .held
            .retain(|message| matches!(message, Message::Update(UpdateMessage::Installed(..))));
        self.saves.reads = None;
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
        // A close waits for the saves left to themselves too, and for an export.
        if self.saves.under_way()
            || self.shelf.asks()
            || self.window_waiting_to_close().is_some() && self.saves.failed.is_empty()
        {
            return Task::none();
        }
        // The file that is to be opened is not written: a save left to itself
        // has still to reach it.
        if self.saves.failed.is_empty()
            && let Some(waits) = self.saves.file_waited_for().map(WaitedFor::words)
        {
            // It may have waited for its disk before, and now for a save.
            self.take_back_that_it_waits();
            self.say_that_it_waits(&waits);
            return Task::none();
        }
        let (go_on, held) = self.take_what_waits();
        let failed = std::mem::take(&mut self.saves.failed);
        if !failed.is_empty() {
            self.saves.known = None;
            // A change that waited for the save may have said its own words
            // since, and nobody has read these.
            if !self.saves.say_a_failure_in(&self.status) {
                let whys = failed.into_iter().map(|(_, why)| Status::refused(why));
                self.status = Status::joined(whys);
                self.saves.failure_said = Some(self.status.clone());
            }
            // All but the end of an update, which comes once: the new build is
            // in its place, and the restart asks about the work.
            let ends = held.into_iter().find_map(|message| match message {
                Message::Update(UpdateMessage::Installed(id, Ok(build))) => Some((id, build)),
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

    /// An export is over, or was stopped. What closes the window and waited for
    /// it goes on once the saves are answered too; not if it `failed`, to the
    /// file and with the words given, as after a save that fails.
    pub(super) fn after_an_export_waited_for(
        &mut self,
        failed: Option<(PathBuf, String)>,
    ) -> Task<Message> {
        self.saves.failed.extend(failed.map(|(path, why)| (SaveTo::File(path), why)));
        if self.saves.owe_an_end() { self.after_the_saves() } else { Task::none() }
    }

    /// What waited for the saves ([`Saves::take_what_waits`]), of which the
    /// status line says no longer that it waits.
    fn take_what_waits(&mut self) -> (bool, Vec<Message>) {
        self.take_back_that_it_waits();
        self.saves.take_what_waits()
    }

    /// Say `waits` after what the status line says, to be taken back by itself.
    pub(super) fn say_that_it_waits(&mut self, waits: &str) {
        let before = std::mem::take(&mut self.status);
        self.status = Status::joined([before.clone(), Status::told(waits)]);
        self.saves.waits_said = Some((self.status.clone(), before));
    }

    /// Take the words that something waits off the status line, if they are the
    /// last of it still.
    pub(super) fn take_back_that_it_waits(&mut self) {
        if let Some(waits) = self.saves.waits_said.take()
            && waits.0.is(&self.status)
        {
            // What is left may be the failure it was said after.
            if self.saves.failure_said.as_ref().is_some_and(|said| said.is(&waits.0)) {
                self.saves.failure_said = Some(waits.1.clone());
            }
            self.status = waits.1;
        }
    }

    /// Keep `message` until the saves under way are answered, if it is one
    /// that waits for them; it is given back otherwise.
    ///
    /// Saves left to themselves are waited for by a close, and by an Open of a
    /// file that one of them has still to reach: read before that it would be
    /// what was there before, and a Save of it would then write over the work.
    /// Asking for another document instead puts such an Open aside.
    ///
    /// The task is the word that the file such an Open reads was told from those
    /// that are still to be reached, which may be all it waits for.
    pub(super) fn held_for_a_save(
        &mut self,
        message: Message,
    ) -> ControlFlow<Task<Message>, Message> {
        if !waits_for_a_save(&message) {
            return ControlFlow::Continue(message);
        }
        let closes = self.window_closed_by(&message);
        // Work in no file is asked about before an export is waited for.
        let asks_first = self.document_unsaved()
            && matches!(
                message,
                Message::TitleBar(TitleBarMessage::CloseRequested(_))
                    | Message::Update(UpdateMessage::InstallRequested(_))
            );
        let exporting = self
            .exports
            .on_its_way()
            .filter(|_| closes.is_some() && !asks_first)
            .map(|to| format!("waiting for {} to be exported", crate::files::shown_path(to)));
        let asks_for_a_document = !matches!(
            message,
            Message::Document(DocumentMessage::DiscardAutosave)
                | Message::Document(DocumentMessage::OpenChosen(None))
        );
        let reads = self.still_to_be_written(&message);
        if reads.is_none() && closes.is_none() && self.only_an_open_waits() {
            if !asks_for_a_document {
                return ControlFlow::Continue(message);
            }
            self.put_the_open_aside();
        }
        let waits = self.saves.under_way()
            || self.saves.owe_an_end()
            || self.shelf.asks()
            || reads.is_some()
            || closes.is_some() && self.saves.any_left()
            || exporting.is_some();
        if !waits {
            return ControlFlow::Continue(message);
        }
        let mut word = Task::none();
        if asks_for_a_document {
            if reads.is_some() {
                // The later of two is the one wanted, and one file is not to be
                // read twice.
                self.saves.held.retain(|held| read_by(held).is_none());
            }
            self.saves.reads = reads;
            word = self.tell_what_is_read_apart();
        }
        // The save may take long, or never be answered.
        let its_file = self.saves.file_waited_for().map(WaitedFor::words);
        let last = || self.saves.last_to().map(SaveTo::waiting_words);
        let last_left =
            || self.saves.left.last().map(|save| WaitedFor::ASave(save.place.asked()).words());
        if let Some(words) = its_file.or_else(last).or_else(last_left).or(exporting) {
            self.status = Status::default();
            self.say_that_it_waits(&words);
        }
        self.saves.held.push(message);
        self.note_what_waits(closes);
        ControlFlow::Break(word)
    }

    /// The file that `message` reads, if a save not answered may have still to
    /// reach it. The disk is asked which file that is only while a save is out,
    /// and not for long: it may be the one that does not answer. Until it does
    /// the file may be any of them, whatever its name, by a link.
    fn still_to_be_written(&mut self, message: &Message) -> Option<Arc<Place>> {
        let known = self.saves.known.take();
        let path = read_by(message)?;
        self.saves.on_their_way().next()?;
        // Before the other, or nothing is told by its silence.
        self.saves.on_their_way().for_each(|save| save.find_within(Duration::ZERO));
        let place = known.filter(|place| place.asked() == path).unwrap_or_else(|| Place::of(path));
        place.find_within(TO_FIND_A_FILE);
        self.saves.on_their_way().any(|save| place.waits_for(save)).then_some(place)
    }

    /// Have the file that is to be read told from those that the saves not
    /// answered are still to reach ([`Place::tell_from`]), on a thread of its
    /// own, for as long as its disk takes. The word is that of a save, and what
    /// waits is looked at again with it ([`Hani::after_the_saves`]).
    fn tell_what_is_read_apart(&self) -> Task<Message> {
        let Some(reads) = self.saves.reads.clone() else {
            return Task::none();
        };
        let others: Vec<_> = self.saves.on_their_way().cloned().collect();
        super::writer::Writer::default().start("which file", move || reads.tell_from(&others))
    }

    /// Whether all that waits is an Open of a file that a save left to itself
    /// has still to reach, with what was asked for before it.
    fn only_an_open_waits(&self) -> bool {
        !self.saves.under_way()
            && !self.saves.go_on
            && self.saves.failed.is_empty()
            && self.saves.reads.is_some()
            && self.window_waiting_to_close().is_none()
    }

    /// Something else was asked for than the file that is waited for.
    fn put_the_open_aside(&mut self) {
        let (_, held) = self.take_what_waits();
        self.saves.known = None;
        if held
            .iter()
            .any(|message| matches!(message, Message::Document(DocumentMessage::OpenChosen(_))))
        {
            // The answer that let the document go was for that file.
            self.the_answer_stands(LetGoFor::AFile);
        }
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
