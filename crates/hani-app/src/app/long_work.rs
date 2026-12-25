// SPDX-License-Identifier: AGPL-3.0-only

//! Work on the document that is longer than a frame, done beside the window
//! (issue 460, step 3 of issue 667).
//!
//! It is what the whole-body Smooth had of its own (`app/smooth_body.rs`),
//! taken out of it for whatever else holds the window. The rebuild at
//! another voxel size (`app/working_size.rs`) is its second user.
//!
//! # What a user of it does
//!
//! 1. Asks [`Hani::still_at_long_work`] before anything that costs: one such
//!    work is done at a time, and that says which.
//! 2. Copies what it works on, and hands [`Hani::begin_long_work`] its words,
//!    what the copy is of ([`Of`]), and the work as a closure over the copy.
//!    The closure says how far it is ([`Progress`]) and gives a [`Landing`]:
//!    what is to be done to the application with what it made. The landing is
//!    told how long the work took, which is without what it waited after.
//!
//! The rest is here. Each frame ([`Hani::long_work_frame`]) writes how far it
//! is on the status line, for as long as nothing else has been said there, and
//! when it is done runs the landing, on the window's thread, unless one of
//! these:
//!
//! - **What it was made from has changed** ([`Witness`]): it is thrown away
//!   and the status line says so. Never laid over what came after its press.
//! - **The worker stopped** without an answer, which a panic in it is: the
//!   status line says so, and the document is as it was.
//! - **What it made has to wait** ([`Hani::long_work_is_held`]), and is judged
//!   when that is over: while a body is in the hand
//!   ([`Hani::has_a_body_in_hand`]), so that no stroke is ended under the pen;
//!   while a card is up ([`Hani::modal_open`]), since some hold what they
//!   worked out from the document, as Split holds its parts; and while the
//!   workbench has the document aside (`app/workbench.rs`). A work on the
//!   piece on the bench is of what is there, and does not wait for it.
//!
//! Nothing else waits for it. A document may be opened, begun or saved while
//! it runs, and the window closed: a save writes the document as it is and
//! not the one being made, another document is a change and so throws the
//! work away at its end, and a close leaves the thread to the end of the
//! process. From the workbench each of them leaves the bench first, and is
//! then the same. A work that will be thrown away is not stopped: it runs to
//! its end, and another is refused until then.
//!
//! # A pool of its own
//!
//! What the work shares out among the cores goes to a pool made for it
//! (`cores::pool_beside_the_window`) and not to the one the window's own work
//! goes to, where a stroke's would be queued behind it.
//!
//! # In the browser
//!
//! There are no threads to start, so the work is done at once, in the press,
//! and the frame after it lands it as any other. That is
//! [`LongWork::threads`] and nothing else, so a test can ask for it here.
//!
//! # What is not for this
//!
//! A file dialog, a device's reader, the writer of files with its queue
//! (`app/writer.rs`), a download: none of them is of a document that may
//! change under it. Nor the measuring of the worker threads (`app/cores.rs`):
//! it has no document, says nothing of how far it is, and its answer is a
//! message of its own.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Weak};
use std::time::Duration;

use hani_core::paint::layers::LayerMeta;
use hani_core::progress::Progress;
use hani_core::{NodeId, Volume};
use web_time::Instant;

use super::in_browser::BROWSER;
use super::{Hani, cores};

/// What a finished work does to the application, on the window's thread, told
/// how long the work took. What it made is inside it.
pub(super) type Landing = Box<dyn FnOnce(&mut Hani, Duration) + Send>;

/// A work done, and not yet landed.
struct Done {
    landing: Landing,
    took: Duration,
}

impl Done {
    /// Do `work`, on whichever thread this is, and time it there: its answer
    /// may have to wait for as long as a person likes.
    fn of(work: impl FnOnce(&Progress) -> Landing, progress: &Progress) -> Self {
        let started = Instant::now();
        let landing = work(progress);
        Self { landing, took: started.elapsed() }
    }
}

/// What the status line says of a work, but for what its landing says.
pub(super) struct Words {
    /// What is being done: "smoothing Body 1".
    pub doing: String,
    /// What did not come of it, before the colon: "Body 1 not smoothed".
    pub not_done: String,
    /// Why, when the worker stopped without an answer.
    pub stopped: &'static str,
    /// Why, when what it was made from has changed.
    pub changed: &'static str,
}

/// What a work is made from, and so what may not change under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Of {
    /// One body, and the history, which its landing adds an entry to.
    Body(NodeId),
    /// Every body, and which there are. Not what the outline alone says of
    /// them: a name, an eye, a folder's way of combining.
    Document,
}

/// What a body was made of when a work on it began, by its counts: each goes
/// up when the thing it counts is written.
#[derive(Debug, PartialEq)]
struct Content {
    body: NodeId,
    field: u64,
    mask: u64,
    paint: Vec<(LayerMeta, u64)>,
}

impl Content {
    fn of(body: NodeId, volume: &Volume) -> Self {
        Self {
            body,
            field: volume.field_generation(),
            mask: volume.mask().revision(),
            paint: volume
                .layer_stack()
                .into_iter()
                .map(|(meta, paint)| (meta, paint.revision()))
                .collect(),
        }
    }
}

/// What the document was when a work began: another now is a change.
///
/// The bodies' own counts see what is written with no entry of the history (a
/// deformer's preview, a gizmo's bake, a mask's slider still held). The
/// history sees what the counts do not (`History::content_revision` says
/// what), and the voxel size what neither does. Another document needs no
/// count of its own: no two volumes made in a run share one of the field's.
#[derive(Debug, PartialEq)]
struct Witness {
    voxel_size: f32,
    history: u64,
    bodies: Vec<Content>,
}

impl Witness {
    fn of(app: &Hani, of: Of) -> Self {
        let (history, bodies) = match of {
            Of::Body(body) => (
                app.history.revision(),
                app.doc.volume(body).map(|volume| Content::of(body, volume)).into_iter().collect(),
            ),
            Of::Document => (
                app.history.content_revision(),
                app.doc.bodies().map(|(body, volume)| Content::of(body, volume)).collect(),
            ),
        };
        Self { voxel_size: app.doc.voxel_size(), history, bodies }
    }
}

/// Where a work's answer is.
enum Answer {
    /// Its thread has not sent it.
    Coming(Receiver<Done>),
    /// It is here, or its thread ended without one.
    Here(Option<Done>),
}

struct Running {
    words: Words,
    of: Of,
    began_with: Witness,
    /// Whether it is of the piece on the workbench, and not of the document.
    of_the_piece: bool,
    /// The last line it wrote on the status line, and the only one it writes
    /// over.
    said: String,
    progress: Arc<Progress>,
    answer: Answer,
    /// Held for as long as it runs. See [`Ticket`].
    ticket: Arc<()>,
}

/// A work begun, for whoever began it to ask whether it still runs.
#[derive(Debug)]
pub(super) struct Ticket(Weak<()>);

impl Ticket {
    pub(super) fn is_running(&self) -> bool {
        self.0.strong_count() > 0
    }
}

/// The one long work there may be.
pub(super) struct LongWork {
    running: Option<Running>,
    /// Whether it is handed to a thread: not in the browser, which has
    /// none, nor in a test that asks for that.
    pub(super) threads: bool,
    /// The next work is held until the test lets it go. See [`Hold`].
    #[cfg(test)]
    held: Option<Held>,
    /// As if the machine had no thread left to give.
    #[cfg(test)]
    none_left: bool,
}

impl Default for LongWork {
    fn default() -> Self {
        Self {
            running: None,
            threads: !BROWSER,
            #[cfg(test)]
            held: None,
            #[cfg(test)]
            none_left: false,
        }
    }
}

impl LongWork {
    /// Whether one runs, or is done and not landed: a reason for frames
    /// (`app/redraw.rs`).
    pub(super) fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// The pool for a work about to begin, if there are threads for one.
    fn pool(&self) -> Option<rayon::ThreadPool> {
        #[cfg(test)]
        if self.none_left {
            return None;
        }
        cores::pool_beside_the_window().ok()
    }
}

impl Hani {
    /// Whether there is a long work already, running or done and waiting, and
    /// if so says which on the status line: asked before what another would
    /// cost.
    pub(super) fn still_at_long_work(&mut self) -> bool {
        let Some(running) = &self.long_work.running else {
            return false;
        };
        let doing = &running.words.doing;
        self.status = match running.answer {
            Answer::Coming(_) => format!("still {doing}"),
            Answer::Here(_) => format!("{doing}: done, waiting for the model"),
        };
        true
    }

    /// Do `work` beside the window, on what is copied into it from `of` as it
    /// is now, and say so on the status line. `None` if its threads could not
    /// be started, which the status line says too.
    #[contracts::debug_requires(!self.long_work.is_running(), "one long work at a time")]
    pub(super) fn begin_long_work(
        &mut self,
        words: Words,
        of: Of,
        work: impl FnOnce(&Progress) -> Landing + Send + 'static,
    ) -> Option<Ticket> {
        let began_with = Witness::of(self, of);
        let progress = Arc::new(Progress::default());
        let answer = if self.long_work.threads {
            let telling = Arc::clone(&progress);
            let (send, answer) = mpsc::channel();
            #[cfg(test)]
            let held = self.long_work.held.take();
            let begun = self.long_work.pool().and_then(|pool| {
                let worker = move || {
                    #[cfg(test)]
                    let held = held.inspect(Held::wait);
                    let done = pool.install(|| Done::of(work, &telling));
                    #[cfg(test)]
                    if let Some(held) = held {
                        held.worked();
                    }
                    // The window may have closed; nothing then waits for it.
                    let _ = send.send(done);
                };
                std::thread::Builder::new().name("long work".to_string()).spawn(worker).ok()
            });
            if begun.is_none() {
                self.status = format!("{}: no thread could be started for it", words.not_done);
                return None;
            }
            Answer::Coming(answer)
        } else {
            Answer::Here(Some(Done::of(work, &progress)))
        };
        let said = words.doing.clone();
        self.status.clone_from(&said);
        let ticket = Arc::new(());
        let theirs = Ticket(Arc::downgrade(&ticket));
        self.long_work.running = Some(Running {
            words,
            of,
            began_with,
            of_the_piece: self.on_the_bench(),
            said,
            progress,
            answer,
            ticket,
        });
        Some(theirs)
    }

    /// Whether a work is done and has to wait before it is judged: see the
    /// module documentation. It asks for no frames meanwhile
    /// (`app/redraw.rs`), since what it waits for ends by a message. One that
    /// stopped without an answer has nothing to wait with, and is said at once.
    pub(super) fn long_work_is_held(&self) -> bool {
        let Some(running) = &self.long_work.running else {
            return false;
        };
        let aside = self.on_the_bench() && !running.of_the_piece;
        matches!(running.answer, Answer::Here(Some(_)))
            && (aside || self.modal_open() || self.has_a_body_in_hand())
    }

    /// Once a frame: say how far the work is, or put what it made in place.
    pub(super) fn long_work_frame(&mut self) {
        let Some(running) = &mut self.long_work.running else {
            return;
        };
        if let Answer::Coming(answer) = &running.answer {
            match answer.try_recv() {
                Ok(done) => running.answer = Answer::Here(Some(done)),
                Err(TryRecvError::Disconnected) => running.answer = Answer::Here(None),
                // The window asks for frames while it runs (`app/redraw.rs`).
                Err(TryRecvError::Empty) => {
                    // Only over its own last line: what anything else said
                    // since, that a save failed for one, stays.
                    if self.status == running.said {
                        let percent = running.progress.thousandths() / 10;
                        running.said = format!("{} {percent}%", running.words.doing);
                        self.status.clone_from(&running.said);
                    }
                    return;
                }
            }
        }
        if self.long_work_is_held() {
            return;
        }
        let Some(Running {
            words,
            of,
            began_with,
            of_the_piece,
            answer: Answer::Here(done),
            ticket,
            ..
        }) = self.long_work.running.take()
        else {
            return;
        };
        drop(ticket);
        // Work that is lost is said over a tool's prompt, as what an action
        // says is (`app/said.rs`): how far it was is not, and what a landing
        // says is the landing's own to decide.
        let Some(Done { landing, took }) = done else {
            self.say(format!("{}: {}", words.not_done, words.stopped));
            return;
        };
        if of_the_piece && !self.on_the_bench() {
            self.say(format!("{}: it was of the piece on the workbench", words.not_done));
            return;
        }
        if Witness::of(self, of) != began_with {
            self.say(format!("{}: {}", words.not_done, words.changed));
            return;
        }
        // It changes the document, on a frame no message warned of.
        self.give_up_a_crowded_autosave();
        landing(self, took);
    }
}

/// A test's hold of the next work's thread: it waits before it begins and
/// again when it is done, and goes on when this is dropped.
#[cfg(test)]
pub(super) struct Hold {
    go: mpsc::Sender<Go>,
    done: Receiver<()>,
}

/// The thread's end of a [`Hold`].
#[cfg(test)]
struct Held {
    go: Receiver<Go>,
    done: mpsc::Sender<()>,
}

#[cfg(test)]
enum Go {
    On,
    Die,
}

#[cfg(test)]
impl Hold {
    /// Let it do its work and keep the answer, and wait until it has.
    pub(super) fn let_it_work(&self) {
        self.go.send(Go::On).expect("the worker is held");
        self.done.recv().expect("the worker did its work");
    }

    /// Have it panic in place of its work.
    pub(super) fn have_it_die(self) {
        self.go.send(Go::Die).expect("the worker is held");
    }
}

#[cfg(test)]
impl Held {
    fn wait(&self) {
        if let Ok(Go::Die) = self.go.recv() {
            // As a panic ends it, without the words of one in a test's output.
            std::panic::resume_unwind(Box::new("asked for by a test"));
        }
    }

    fn worked(&self) {
        let _ = self.done.send(());
        self.wait();
    }
}

#[cfg(test)]
impl LongWork {
    /// Hold the next work begun.
    pub(super) fn hold_the_next(&mut self) -> Hold {
        let (go, held) = mpsc::channel();
        let (worked, done) = mpsc::channel();
        self.held = Some(Held { go: held, done: worked });
        Hold { go, done }
    }

    /// Wait until the work's thread has answered or ended, by its channel and
    /// not by a clock: the next frame then has its answer.
    pub(super) fn wait_for_the_answer(&mut self) {
        if let Some(running) = &mut self.running
            && let Answer::Coming(answer) = &running.answer
        {
            running.answer = Answer::Here(answer.recv().ok());
        }
    }
}

#[cfg(test)]
#[path = "long_work_tests.rs"]
mod long_work_tests;
