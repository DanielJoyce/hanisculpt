// SPDX-License-Identifier: AGPL-3.0-only

//! Work on the document that is longer than a frame, done beside the window
//! (issue 460, step 3 of issue 667).
//!
//! It is what the whole-body Smooth had of its own (`app/smooth_body.rs`),
//! taken out of it for whatever else holds the window: the rebuild at another
//! voxel size (`app/working_size.rs`), the merge (`app/outliner.rs`), the cuts
//! (`app/cutting.rs`), the revolve (`app/revolve.rs`), what takes a body
//! apart (`app/apart.rs`) and the coat that reads the shape (`app/coats.rs`).
//!
//! # What a user of it does
//!
//! 1. Asks [`Hani::still_at_long_work`] before anything that costs: one such
//!    work is done at a time, and that says which.
//! 2. Copies what it works on, and hands [`Hani::begin_long_work`] its words,
//!    what the copy is of ([`Of`]), and the work as a closure over the copy.
//!    The closure says how far it is ([`Progress`]) and gives a [`Landing`]:
//!    what is to be done to the application with what it made, or `None` if it
//!    was stopped. The landing is told how long the work took, which is
//!    without what it waited after. Whatever of it can be done in the closure
//!    is: the bodies are meshed there ([`Hani::meshing_ahead`]), so that the
//!    window only hands the meshes on, all in the one frame, and no picture is
//!    half of the old body and half of the new.
//!
//! The rest is here. Each frame ([`Hani::long_work_frame`]) writes how far it
//! is on the status line, for as long as nothing else has been said there, and
//! when it is done runs the landing, on the window's thread, unless one of
//! these:
//!
//! - **What it was made from has changed** ([`Witness`]): it is ended and the
//!   status line says so, in the first frame after the change and not when it
//!   would have been done. Never laid over what came after its press.
//! - **A person stopped it** ([`Hani::stop_long_work`]).
//! - **The worker died** without an answer, which a panic in it is: the
//!   status line says so, and the document is as it was.
//! - **A body it changed is hidden** ([`Hani::the_hidden_of`]): an entry of a
//!   hidden body cannot be undone, and showing it is an entry on top, whose
//!   undo hides it again, so none before it could be either. It is asked when
//!   the work is done, as it may be shown again before then, and for one body
//!   ([`Of::Body`]) at the press too. A cut asks it of those it cut.
//! - **What it made has to wait** ([`Hani::long_work_is_held`]), and is judged
//!   when that is over: while a body is in the hand
//!   ([`Hani::has_a_body_in_hand`]), so that no stroke is ended under the pen;
//!   while a card is up ([`Hani::modal_open`]), since some hold what they
//!   worked out from the document, as Split holds its parts; and while the
//!   workbench has the document aside (`app/workbench.rs`). A work on the
//!   piece on the bench is of what is there, and does not wait for it.
//!
//! **One that writes files** ([`Of::Files`], `app/exporting.rs`) is of a copy
//! alone and changes nothing of the document. So nothing is a change under it
//! and it waits for nothing: it goes on over another document and beside the
//! workbench, and lands with a body in hand. Once it puts its files in place it
//! can no longer be stopped ([`Progress::commit`]).
//!
//! One that is ended is told so by its [`Progress`], which it asks between one
//! piece and the next, and nothing waits for it to have heard: the next may be
//! begun at once.
//!
//! **One waits for the workbench out of the way** ([`LongWork::put_by`]), so
//! that a work on the piece may be begun meanwhile. There is no second to put
//! by, as every work begun on the bench is of the piece; and until the one put
//! by has landed or been judged, none is begun on the document, which would
//! change it under it.
//!
//! Nothing else waits for it. A document may be opened, begun or saved while
//! it runs, and the window closed: a save writes the document as it is and
//! not the one being made, another document is a change and so ends the work,
//! and a close leaves the thread to the end of the process, but waits for one
//! that writes files. From the workbench
//! each of them leaves the bench first, and is then the same.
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
//! and the frame after it lands it as any other, or the next message if one
//! comes first ([`Hani::land_what_was_done_at_once`]). That is
//! [`LongWork::threads`] and nothing else, so a test can ask for it here.
//!
//! # What is not for this
//!
//! A file dialog, a device's reader, the writer of files with its queue
//! (`app/writer.rs`), a download: none of them is of a document that may
//! change under it. Nor the measuring of the worker threads (`app/cores.rs`):
//! it has no document, says nothing of how far it is, and its answer is a
//! message of its own.

use std::ops::Range;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Weak};
use std::time::Duration;

use hani_core::paint::layers::LayerMeta;
use hani_core::progress::Progress;
use hani_core::{NodeId, Taken, Volume};
use web_time::Instant;

use super::in_browser::BROWSER;
use super::status::Status;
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
    /// may have to wait for as long as a person likes. `None` if it was
    /// stopped.
    fn of(work: impl FnOnce(&Progress) -> Option<Landing>, progress: &Progress) -> Option<Self> {
        let started = Instant::now();
        let landing = work(progress)?;
        Some(Self { landing, took: started.elapsed() })
    }
}

/// What the status line says of a work, but for what its landing says.
pub(super) struct Words {
    /// What is being done: "smoothing Body 1".
    pub doing: String,
    /// What did not come of it, before the colon: "Body 1 not smoothed".
    pub not_done: String,
    /// Why, when the worker died without an answer.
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
    /// None: what it makes is a body more, on this document's lattice and
    /// where its bodies are now. What is done to them meanwhile is not lost.
    NewBody,
    /// None: it writes files from a copy, and has nothing to put in the
    /// document. See the module documentation.
    Files,
}

/// How a work's thousandths go to what it makes of the bodies, `making` of
/// them, and to the meshes after it: all to the first, where the bodies are
/// not `meshed` ahead ([`Hani::meshing_ahead`]).
pub(super) fn made_then_meshed(meshed: Option<bool>, making: u32) -> (Range<u32>, Range<u32>) {
    let made = if meshed.is_some() { making } else { 1000 };
    (0..made, made..1000)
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

/// What the document was when a work began, or when a card was raised that
/// holds what was worked out from it: another now is a change.
///
/// The bodies' own counts see what is written with no entry of the history (a
/// deformer's preview, a gizmo's bake, a mask's slider still held). The
/// history sees what the counts do not (`History::content_revision` says
/// what), and the voxel size what neither does. Another document needs no
/// count of its own: no two volumes made in a run share one of the field's.
#[derive(Debug, PartialEq)]
pub(super) struct Witness {
    voxel_size: f32,
    history: u64,
    bodies: Vec<Content>,
}

impl Witness {
    pub(super) fn of(app: &Hani, of: Of) -> Self {
        let (history, bodies) = match of {
            Of::Body(body) => (
                app.history.content_revision(),
                app.doc.volume(body).map(|volume| Content::of(body, volume)).into_iter().collect(),
            ),
            Of::Document => (
                app.history.content_revision(),
                app.doc.bodies().map(|(body, volume)| Content::of(body, volume)).collect(),
            ),
            Of::NewBody => (app.history.times_cleared(), Vec::new()),
            // Not asked for.
            Of::Files => (0, Vec::new()),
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
    said: Status,
    /// How far that line says it is, if it does.
    percent: Option<u32>,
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
    /// One of the document that is done while the workbench has the document
    /// aside. See the module documentation.
    put_by: Option<Running>,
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
            put_by: None,
            threads: !BROWSER,
            #[cfg(test)]
            held: None,
            #[cfg(test)]
            none_left: false,
        }
    }
}

impl LongWork {
    /// Whether one runs, or is done and neither landed nor put by.
    pub(super) fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// What is being done, while it is not done: what may be stopped.
    pub(super) fn may_be_stopped(&self) -> Option<&str> {
        let running = self.running.as_ref()?;
        let going = matches!(running.answer, Answer::Coming(_)) && !running.progress.is_committed();
        going.then_some(running.words.doing.as_str())
    }

    /// Have the thread of the one that runs end, as the application does.
    /// Whether it will: not where it is past stopping.
    pub(super) fn stop_at_the_close(&self) -> bool {
        self.running.as_ref().is_none_or(|running| running.progress.stop())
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

/// Start `worker` on a thread of its own, named so that a panic of it is
/// reported as what it is (`crash.rs`). Whether it could be.
pub(super) fn start(worker: impl FnOnce() + Send + 'static) -> bool {
    std::thread::Builder::new().name(crate::crash::OUTLIVED.to_string()).spawn(worker).is_ok()
}

/// Do `work` on a thread and a pool of its own, as a long work is, but that
/// nothing waits its turn for it: for what has no document that may change
/// under it (`app/making.rs`, `maps::take_up`). Whether it was begun.
pub(super) fn beside_the_window(work: impl FnOnce() + Send + 'static) -> bool {
    cores::pool_beside_the_window().is_ok_and(|pool| start(move || pool.install(work)))
}

impl Hani {
    /// Whether there is a long work already, running or done and waiting, and
    /// if so says which on the status line: asked before what another would
    /// cost.
    pub(super) fn still_at_long_work(&mut self) -> bool {
        // As the next frame would, so that a press before it is not refused
        // for a work that is over.
        self.hear_from_long_work();
        let put_by = self.long_work.put_by.as_ref().filter(|_| !self.on_the_bench());
        let Some(running) = self.long_work.running.as_ref().or(put_by) else {
            return false;
        };
        let doing = &running.words.doing;
        self.status = Status::told(match running.answer {
            Answer::Coming(_) => format!("still {doing}"),
            Answer::Here(_) => format!("{doing}: done, waiting for the model"),
        });
        true
    }

    /// Whether a work's bodies are to be meshed by the work, and if so whether
    /// with creases: what [`Hani::publish_meshed`] takes. Not in a document
    /// with a combining folder, whose result is meshed from what the outline
    /// says when they land.
    pub(super) fn meshing_ahead(&self) -> Option<bool> {
        (!self.doc.has_booleans()).then_some(self.show_cavity)
    }

    /// Why nothing is put in place of `bodies`, if one of them is hidden, by its
    /// own eye or a folder's: which undo refuses to change (solo it does not).
    /// See the module.
    pub(super) fn the_hidden_of(&self, bodies: impl IntoIterator<Item = NodeId>) -> Option<String> {
        let shown = self.saved_nodes();
        let is_hidden = |body: &NodeId| {
            self.doc.index_of(*body).and_then(|at| shown.get(at)).is_some_and(|shown| !shown)
        };
        let hidden = bodies.into_iter().find(is_hidden)?;
        Some(format!("{} is hidden", self.body_name(hidden)))
    }

    /// See to what was taken into the document in place of bodies of it: hand
    /// their meshes on, and let those they replace go beside the window. The
    /// remesh after it is the caller's, as after any edit.
    pub(super) fn show_what_was_taken(&mut self, taken: Taken) {
        cores::drop_beside(taken.replaced);
        if let Some(drawn) = taken.drawn {
            self.publish_meshed(drawn);
        }
    }

    /// Do `work` beside the window, on what is copied into it from `of` as it
    /// is now, and say so on the status line. `None` if its threads could not
    /// be started or its one body is hidden, which the status line says too.
    #[contracts::debug_requires(!self.long_work.is_running(), "one long work at a time")]
    pub(super) fn begin_long_work(
        &mut self,
        words: Words,
        of: Of,
        work: impl FnOnce(&Progress) -> Option<Landing> + Send + 'static,
    ) -> Option<Ticket> {
        if let Of::Body(body) = of
            && let Some(why) = self.the_hidden_of([body])
        {
            self.status = Status::refused(format!("{}: {why}", words.not_done));
            return None;
        }
        let began_with = Witness::of(self, of);
        let progress = Arc::new(Progress::default());
        let answer = if self.long_work.threads {
            let telling = Arc::clone(&progress);
            let (send, answer) = mpsc::channel();
            #[cfg(test)]
            let held = self.long_work.held.take();
            let begun = self.long_work.pool().is_some_and(|pool| {
                start(move || {
                    #[cfg(test)]
                    let held = held.inspect(Held::wait);
                    let done = pool.install(|| Done::of(work, &telling));
                    #[cfg(test)]
                    if let Some(held) = held {
                        held.worked();
                    }
                    // The window may have closed, or ended the work: nothing
                    // then waits for it, and it is dropped here.
                    if let Some(done) = done {
                        let _ = send.send(done);
                    }
                })
            });
            if !begun {
                self.status = Status::refused(format!(
                    "{}: no thread could be started for it",
                    words.not_done
                ));
                return None;
            }
            Answer::Coming(answer)
        } else {
            Answer::Here(Done::of(work, &progress))
        };
        let said = Status::told(words.doing.clone());
        self.status = said.clone();
        let ticket = Arc::new(());
        let theirs = Ticket(Arc::downgrade(&ticket));
        self.long_work.running = Some(Running {
            words,
            of,
            began_with,
            of_the_piece: self.on_the_bench(),
            said,
            percent: None,
            progress,
            answer,
            ticket,
        });
        Some(theirs)
    }

    /// Whether a work is done and has to wait before it is judged: see the
    /// module documentation. It asks for no frames meanwhile
    /// (`app/redraw.rs`), since what it waits for ends by a message. One that
    /// died without an answer has nothing to wait with, and is said at once.
    fn long_work_is_held(&self) -> bool {
        let Some(running) = &self.long_work.running else {
            return self.on_the_bench() || self.modal_open() || self.has_a_body_in_hand();
        };
        matches!(running.answer, Answer::Here(Some(_)))
            && running.of != Of::Files
            && (self.is_aside(running) || self.modal_open() || self.has_a_body_in_hand())
    }

    /// Whether the document a work is of is behind the workbench.
    fn is_aside(&self, running: &Running) -> bool {
        self.on_the_bench() && !running.of_the_piece && running.of != Of::Files
    }

    /// Whether a frame has something to do for a long work: a reason for
    /// frames (`app/redraw.rs`).
    pub(super) fn long_work_wants_frames(&self) -> bool {
        (self.long_work.running.is_some() || self.long_work.put_by.is_some())
            && !self.long_work_is_held()
    }

    /// Why a work can never land, if it cannot.
    fn why_it_is_lost(&self, running: &Running) -> Option<&'static str> {
        if running.of == Of::Files {
            return None;
        }
        if running.of_the_piece && !self.on_the_bench() {
            return Some("it was of the piece on the workbench");
        }
        if self.is_aside(running) {
            return None;
        }
        // Escape puts back the very bodies a gizmo took up: not judged while
        // there is anything to wait for yet.
        let may_come_back = self.gizmo_base.is_some() || self.group_gizmo.holds_bodies();
        let waits = matches!(running.answer, Answer::Coming(_))
            || self.modal_open()
            || self.has_a_body_in_hand();
        if may_come_back && waits {
            return None;
        }
        (Witness::of(self, running.of) != running.began_with).then_some(running.words.changed)
    }

    /// Take the answer if it has come, end the work if it can never land, and
    /// put it by if it is done and the document is aside.
    fn hear_from_long_work(&mut self) {
        if let Some(running) = &mut self.long_work.running
            && let Answer::Coming(answer) = &running.answer
        {
            match answer.try_recv() {
                Ok(done) => running.answer = Answer::Here(Some(done)),
                Err(TryRecvError::Disconnected) => running.answer = Answer::Here(None),
                Err(TryRecvError::Empty) => {}
            }
        }
        let Some(running) = self.long_work.running.take() else {
            return;
        };
        if matches!(running.answer, Answer::Here(None)) {
            let why = format!("{}: {}", running.words.not_done, running.words.stopped);
            self.end_long_work(running, Status::refused(why));
        } else if let Some(why) = self.why_it_is_lost(&running) {
            let why = format!("{}: {why}", running.words.not_done);
            self.end_long_work(running, Status::refused(why));
        } else if self.is_aside(&running) && matches!(running.answer, Answer::Here(_)) {
            debug_assert!(self.long_work.put_by.is_none(), "two works of the document");
            self.long_work.put_by = Some(running);
        } else {
            self.long_work.running = Some(running);
        }
    }

    /// Stop the work under way, asked for by a person. Nothing if it was done
    /// first, or its files are being put in place.
    pub(super) fn stop_long_work(&mut self) {
        let stops = |running: &mut Running| running.progress.stop();
        if self.long_work.may_be_stopped().is_some()
            && let Some(running) = self.long_work.running.take_if(stops)
        {
            // By the person, so it is no refusal.
            let ended = Status::told(format!("{}: stopped", running.words.not_done));
            self.end_long_work(running, ended);
        }
    }

    /// Have a work that will not land end, and say why.
    ///
    /// Work that is lost is said over a tool's prompt, as what an action says
    /// is (`app/said.rs`): how far it was is not. What the action that ended it
    /// has just said stays, before it.
    fn end_long_work(&mut self, mut running: Running, ended: Status) {
        running.progress.stop();
        // Now, and not when the rest is let go of: whoever began it may ask at
        // once whether it still runs.
        drop(std::mem::take(&mut running.ticket));
        if self.status.is(&running.said) {
            self.status = Status::default();
        }
        self.say(Status::joined([self.status.clone(), ended]));
        // What it made may have come a moment ago.
        cores::drop_beside(running);
    }

    /// Before any message is acted on: a work done with no thread, in the
    /// browser, is put in place first. A click made while its press held the
    /// page is delivered before the frame that would land it, and a stroke of
    /// it, a change to what the work was made from, threw it away (issue 679).
    pub(super) fn land_what_was_done_at_once(&mut self) {
        if !self.long_work.threads && self.long_work.is_running() {
            self.long_work_frame();
        }
    }

    /// Once a frame: say how far the work is, or put what it made in place.
    pub(super) fn long_work_frame(&mut self) {
        self.hear_from_long_work();
        if self.long_work.running.is_none() && !self.on_the_bench() {
            self.long_work.running = self.long_work.put_by.take();
            // Judged by the document that is back, whatever it waits for yet.
            self.hear_from_long_work();
        }
        if self.long_work_is_held() {
            return;
        }
        let Some(running) = &mut self.long_work.running else {
            return;
        };
        if let Answer::Coming(_) = running.answer {
            // The window asks for frames while it runs (`app/redraw.rs`).
            // Only over its own last line: what anything else said since, that
            // a save failed for one, stays.
            if self.status.is(&running.said) {
                let percent = running.progress.thousandths() / 10;
                if running.percent != Some(percent) {
                    running.percent = Some(percent);
                    running.said = Status::told(format!("{} {percent}%", running.words.doing));
                    self.status = running.said.clone();
                }
            }
            return;
        }
        if let Of::Body(body) = running.of
            && let Some(why) = self.the_hidden_of([body])
            && let Some(running) = self.long_work.running.take()
        {
            let why = format!("{}: {why}", running.words.not_done);
            self.end_long_work(running, Status::refused(why));
            return;
        }
        let Some(Running { answer: Answer::Here(Some(done)), ticket, of, .. }) =
            self.long_work.running.take()
        else {
            return;
        };
        drop(ticket);
        if of != Of::Files {
            // It changes the document, on a frame no message warned of.
            self.make_room_to_change(0);
            // And a gizmo armed since holds a handle on a body that may go: put
            // down, and armed again after this frame on what is in hand then.
            self.disarm_gizmo(true);
        }
        (done.landing)(self, done.took);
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

    /// How far the work is, held by its worker too until that has ended.
    pub(super) fn watched(&self) -> Option<Arc<Progress>> {
        self.running.as_ref().map(|running| Arc::clone(&running.progress))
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

#[cfg(test)]
#[path = "long_work_edits_tests.rs"]
mod long_work_edits_tests;
