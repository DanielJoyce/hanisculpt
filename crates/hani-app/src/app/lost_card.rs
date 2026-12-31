// SPDX-License-Identifier: AGPL-3.0-only

//! What is done when the graphics card stops answering (issue 739).
//!
//! Where the loss is found decides what can be done. Read in iced 0.14 and
//! `wgpu` 27.0.1, and seen with a device destroyed on purpose:
//!
//! - **Between two frames**, nothing panics and nothing says so: the window
//!   is never drawn again. That is mended in place ([`Hani::card_lost`]).
//!   iced lets its device go with its last window and makes another for the
//!   next, so the window is closed and opened again, and everything drawn is
//!   sent anew ([`Hani::card_back`]). The document, undo and the tools never
//!   knew.
//! - **Within a frame**, the process cannot be kept: iced presents the frame,
//!   `wgpu` panics at that, and a destructor of `wgpu`'s panics again while
//!   the first panic unwinds, which aborts. So the panic hook is the last of
//!   ours to run (`crash.rs`), and [`rescue`] is what it does: the crash net
//!   is written, and HaniSculpt started again to offer it.
//!
//! **Why this hook may save, when `crash.rs` says that a hook must not.** That
//! rule is for a panic that may be there *because* the document is
//! inconsistent. Here the cause is known, and it is not the document, which is
//! only read while a frame is drawn. It reaches the hook by being lent
//! ([`Lendable`]) at the end of each update.
//!
//! **Neither tries for ever.** A card lost again within [`SOON`] is not asked
//! a third time: the work is kept and the application ends. That is a limit
//! on how often and not on how many: a card lost each time a little over a
//! minute after the start starts HaniSculpt again each time.
//!
//! A value held on a slider and not let go is not looked for: with everything
//! else saved, it is in no net after a loss within a frame, and the file is
//! whole.

use std::cell::RefCell;
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use hani_core::{Document, ProjectState};
use iced::{Task, window};
use web_time::Instant;

use super::Hani;
use super::autosave::net_part;
use super::save_waits::PATIENCE;
use super::status::Status;
use super::writer::{Copied, Unsaved, Writing};
use crate::files::Lock;
use crate::message::Message;

/// Lost again sooner than this after the last time, or after the start, and
/// starting again is not what helps.
const SOON: Duration = Duration::from_secs(60);

/// The document, which may be lent for as long as nobody changes it.
///
/// Reading it is reading the document. The first change after a loan ends the
/// loan, so a change never waits, never copies, and is never seen by whoever
/// had the loan.
pub(super) struct Lendable(Arc<Document>);

impl From<Document> for Lendable {
    fn from(document: Document) -> Self {
        Self(Arc::new(document))
    }
}

impl Deref for Lendable {
    type Target = Document;

    fn deref(&self) -> &Document {
        &self.0
    }
}

impl DerefMut for Lendable {
    fn deref_mut(&mut self) -> &mut Document {
        if Arc::strong_count(&self.0) > 1 {
            LENT.take();
        }
        Arc::get_mut(&mut self.0).expect("the document is lent to the panic hook and nobody else")
    }
}

/// The work that is in no file, on loan.
struct Work {
    document: Arc<Document>,
    state: ProjectState,
    ceiling: u64,
    /// The crash net's file, if there is anywhere to write one.
    net: Option<PathBuf>,
    /// An autosave under way, which is of the document as it was before.
    older: Option<Writing>,
}

impl Work {
    /// Write the crash net, and return when it is on the disk.
    fn keep(self) -> Result<(), Unsaved> {
        // Or it could be put in place after this one, over it.
        if let Some(older) = self.older {
            older.give_up();
        }
        let net = self.net.ok_or_else(|| Unsaved::written("there is nowhere to write it"))?;
        // Not there before the first autosave of all.
        if let Some(folder) = net.parent() {
            std::fs::create_dir_all(folder).map_err(Unsaved::written)?;
        }
        let copied =
            Copied { doc: self.document.snapshot(), state: self.state, ceiling: self.ceiling };
        Writing::of(copied).write(net_part(&net).map_err(Unsaved::written))
    }
}

/// What the panic hook is lent.
struct Lent {
    /// What is in no file, or `None` with everything saved.
    work: Option<Work>,
    /// The claim on the crash net's name, which the copy started again is to
    /// find let go, or it would not offer the net (`app/net.rs`).
    claim: Option<Arc<Lock>>,
    /// When the application started.
    since: Instant,
    /// The executable, as it was found at the start. By now an update may
    /// have been put in its place, and what the system then says this process
    /// runs is a file that has moved (`update/apply.rs`, `Target`).
    exe: Option<PathBuf>,
    /// Whether the window is about to go: nothing is kept then, nor started.
    leaving: bool,
}

thread_local! {
    /// Of the thread that updates and draws, which are one.
    static LENT: RefCell<Option<Lent>> = const { RefCell::new(None) };
}

/// Say why the work was not kept, as a report says it.
fn why(unsaved: &Unsaved) -> String {
    match unsaved {
        Unsaved::Written(why) => why.clone(),
        Unsaved::Replaced(error) => error.to_string(),
        Unsaved::GivenUp | Unsaved::Overtaken => "it was given up".to_string(),
    }
}

/// For the panic hook, on the thread that panicked, with the card lost: keep
/// the work, and leave the report that `reported` makes of how that went.
/// What to start again, if anything, or `None` where nothing was lent and this
/// is a panic like any other. With the window on its way out there is nothing
/// to keep, to report or to start: the person closed it, or a new build runs
/// already, which a second one would take for dead (`app/restart.rs`).
pub(crate) fn rescue(reported: impl FnOnce(Result<(), String>)) -> Option<Option<PathBuf>> {
    let Lent { work, claim, since, exe, leaving } =
        LENT.try_with(|lent| lent.try_borrow_mut().ok()?.take()).ok()??;
    if leaving {
        return Some(None);
    }
    let kept = match work {
        None => Ok(()),
        // On a thread of its own, so that a second panic is an answer and not
        // an abort.
        Some(work) => std::thread::spawn(move || work.keep().map_err(|unsaved| why(&unsaved)))
            .join()
            .unwrap_or_else(|_| Err("the thread that writes it stopped".to_string())),
    };
    if let Some(claim) = claim {
        claim.let_go();
    }
    reported(kept);
    Some(exe.filter(|_| since.elapsed() >= SOON))
}

/// What this module keeps between messages.
#[derive(Default)]
pub(super) struct LostCard {
    /// When the application started, if it lends its document: not in a test,
    /// nor in a browser, where no hook asks for it.
    lends_since: Option<Instant>,
    /// When the card was last lost.
    last: Option<Instant>,
    /// The report the last session left says that it ended with the card.
    pub(super) ended_the_last_session: bool,
}

impl Hani {
    /// Lend the document from here on. For the running application.
    pub(super) fn begin_lending(&mut self) {
        if !cfg!(target_arch = "wasm32") {
            self.lost_card.lends_since = Some(Instant::now());
        }
    }

    /// The update is over, and what comes next only reads the document: lend
    /// it until the next change.
    pub(super) fn lend_the_document(&self) {
        if let Some(since) = self.lost_card.lends_since {
            let leaving = self.is_leaving();
            LENT.set(Some(Lent {
                work: if leaving { None } else { self.unsaved_work() },
                claim: self.net.lock(),
                since,
                exe: self.exe.as_ref().map(|target| target.path.clone()),
                leaving,
            }));
        }
    }

    /// The document with what a crash net of it needs, if it is in no file. A
    /// stroke still held counts, half laid as it is: it marks nothing unsaved
    /// until it ends. With the workbench up it is the document set aside,
    /// since the piece on the bench is never kept.
    fn unsaved_work(&self) -> Option<Work> {
        let document = self.bench.as_ref().map_or(&self.doc, |bench| &bench.doc);
        let in_hand = self.bench.is_none() && self.has_a_body_in_hand();
        (self.document_unsaved() || in_hand).then(|| Work {
            document: Arc::clone(&document.0),
            state: self.project_state(),
            ceiling: self.ceiling,
            net: self.net.written().map(Into::into),
            older: self.autosave.writing(),
        })
    }

    /// The device went between two frames. The work is kept first, since the
    /// next steps are iced's and may end the application; then the window is
    /// opened again, on a new device.
    pub(super) fn card_lost(&mut self) -> Task<Message> {
        crate::card::seen_to();
        // The window is on its way out, and what was in it is answered for.
        if self.is_leaving() {
            return self.leave();
        }
        // The button's release would go to a window that is not there.
        let paid = self.end_gestures();
        // Nothing else writes the net after this. A save under way is let
        // finish, unless its disk does not answer.
        self.autosave.stop_within(PATIENCE);
        let kept = self.unsaved_work().map_or(Ok(()), Work::keep).map_err(|unsaved| why(&unsaved));
        if let Err(why) = &kept {
            log::error!("the work could not be kept before the window is opened again: {why}");
        }
        let again = self.lost_card.last.replace(Instant::now());
        if again.is_some_and(|last| last.elapsed() < SOON) {
            crate::crash::report_a_lost_card(&self.places, "it was lost again at once", kept);
            return paid.chain(self.leave());
        }
        paid.chain(window::latest().and_then(open_again))
    }

    /// The window is open again: whatever the card had is sent anew, and what
    /// was asked of the old window is asked of this one.
    pub(super) fn card_back(&mut self) -> Task<Message> {
        self.rebuild_view();
        self.send_the_references();
        self.status = Status::told("the graphics card stopped and was started again");
        self.ask_for_the_pen_again()
    }
}

/// Close the window, which lets its device go, and open one like it.
fn open_again(id: window::Id) -> Task<Message> {
    window::size(id).then(move |size| {
        window::is_maximized(id).then(move |maximized| {
            window::position(id).then(move |position| {
                let mut settings = crate::window_settings();
                settings.size = size;
                settings.maximized = maximized;
                if let Some(position) = position {
                    settings.position = window::Position::Specific(position);
                }
                let (_, opened) = window::open(settings);
                // Closed first, or the new window would be given the old
                // window's device. One after the other in one task: iced ends
                // the application when it hears of the last window gone with
                // none on its way.
                window::close(id).chain(opened.map(|_| Message::CardBack))
            })
        })
    })
}

#[cfg(test)]
#[path = "lost_card_tests.rs"]
mod lost_card_tests;
