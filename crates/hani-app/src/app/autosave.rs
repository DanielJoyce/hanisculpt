// SPDX-License-Identifier: AGPL-3.0-only

//! The crash net, written without stopping the drawing.
//!
//! The autosave used to be one call on the thread that draws, and its own
//! comment had the figure: 1.55 GB/s, so 100 ms for a 159 MB model and about
//! 430 ms for the 671 MB one seen from a real scan. Twenty six frames, every
//! two minutes. Waiting for the pointer to rest hid it and did not shorten
//! it, and the comment named the next step.
//!
//! This is that step, taken a little differently from how it was named. A
//! document cannot be handed to another thread while this one goes on
//! changing it, and encoding all of it to a buffer first would still be the
//! whole of it copied in one frame. (A save is written from a copy,
//! `app/saving.rs`, which shares the field's bricks and has the mask and the
//! paint copied whole. Whether this should be too is issue 661.) So the
//! encoding is cut up
//! ([`hani_core::project::Pieces`]): between two frames this thread makes
//! one piece of a few megabytes, which is a copy and takes about a
//! millisecond, and hands it to a thread that does the writing. The file is
//! the same bytes.
//!
//! **The document must not change while a write is in pieces**, and the
//! application sees to it in two places. Any message but the frame tick
//! abandons a write in flight ([`Hani::update`]), and so does a remesh
//! that finds anything dirty. An abandoned write removes its part and
//! leaves the autosave before it alone, and the next one starts when the
//! application is next idle. So a write only ever finishes across a run of
//! frames in which nothing was asked of the document.
//!
//! The file is written as a save's is, by the same thread and the same door
//! (`app/writer.rs`): a part beside the autosave, begun here, and read back,
//! synced and renamed over it on the writing thread, so that a crash during
//! the write cannot destroy the autosave before it.

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{
    Receiver, Sender, SyncSender, TryRecvError, TrySendError, channel, sync_channel,
};
use web_time::Instant;

use crate::files::{Links, Replacement};
use contracts::debug_requires;
use hani_core::ProjectState;
use hani_core::project::{Outline, Pieces};

use super::Hani;
use super::writer::{Unsaved, Writer, nobody_answered, write_checked};

/// About how many bytes are encoded between two frames.
///
/// A piece of this size took 0.87 ms to make, and 2.45 ms at the worst, on
/// the machine `docs/PERFORMANCE.md` describes (`what_an_autosave_costs`, 83
/// pieces of a 327 MB document). At sixty frames a second it is 240 MB a
/// second by arithmetic, so the 671 MB document seen from a real scan is
/// encoded in about three seconds of the pointer resting.
const PIECE_BYTES: usize = 4 << 20;

/// Pieces that may wait for the disk. Past this the encoder makes no more
/// until one is written, so a slow disk costs time and not memory: at most
/// this many pieces, 32 MB, are ever held.
const WAITING_PIECES: usize = 8;

/// A write in flight.
#[derive(Debug)]
struct Job {
    pieces: Pieces,
    state: ProjectState,
    /// Dropped to tell the writer there is no more.
    pieces_out: SyncSender<Vec<u8>>,
    /// Buffers the writer has finished with, to be filled again: a fresh
    /// four megabytes a frame is a thousand page faults a frame.
    spare: Receiver<Vec<u8>>,
    /// A piece made and not yet taken: the disk is behind.
    held: Option<Vec<u8>>,
    /// Set before `pieces_out` is dropped when every piece went out. Unset,
    /// the writer throws its file away.
    whole: Arc<AtomicBool>,
    began: Instant,
    bytes: u64,
    frames: u32,
}

/// The autosave's state between frames.
#[derive(Debug, Default)]
pub(super) struct Autosave {
    job: Option<Job>,
    /// The thread that writes, a save's as well as the net's, so that the
    /// two are never written at one time.
    pub(super) writer: Writer,
    /// Where the writing thread says what the autosave last begun came to,
    /// until it has been heard ([`Hani::hear_the_autosave`]).
    answer: Option<Receiver<Result<(), Unsaved>>>,
    /// Whether the status line has said that the autosave fails, since the
    /// document was last known to be in a file or was put in place
    /// ([`Autosave::next_failure_is_news`]).
    failure_said: bool,
}

impl Autosave {
    /// The document in place went into a file, or is another document: the
    /// next failure is said anew, and one not heard yet is of no interest.
    /// The one place the flag is cleared, asked by the three doors that know
    /// it: an autosave that is down ([`Hani::hear_the_autosave`]), a save that
    /// went through (`app/saving.rs`), and a document put in place of another
    /// ([`Hani::replace_document`]: New, Open, Recover, an import, the
    /// workbench).
    pub(super) fn next_failure_is_news(&mut self) {
        self.failure_said = false;
        self.answer = None;
    }

    pub(super) fn in_flight(&self) -> bool {
        self.job.is_some()
    }

    /// Whether an autosave has yet to say what it came to. Its pieces may all
    /// be made by then, or it may have been given up.
    pub(super) fn awaited(&self) -> bool {
        self.answer.is_some()
    }

    /// How many bytes the write in flight has encoded.
    #[cfg(test)]
    fn encoded(&self) -> u64 {
        self.job.as_ref().map_or(0, |job| job.bytes)
    }

    /// Give a write in flight up. Its part is removed by its writer, and the autosave before it stays.
    pub(super) fn abandon(&mut self) {
        if let Some(job) = self.job.take() {
            log::debug!(
                "an autosave was given up after {} MB: the document was wanted",
                job.bytes / (1024 * 1024)
            );
        }
    }

    /// Wait until no thread is writing. For the moments a file is about to
    /// be read or removed, so that a write just ending does not land after.
    pub(super) fn settle(&self) {
        self.writer.settle();
    }
}

/// The part the net is written to. The net is the application's own file:
/// a link at its name is refused, not written through to a file of
/// somebody's.
pub(super) fn net_part(path: &std::path::Path) -> std::io::Result<Replacement> {
    Replacement::begin(path, Links::Refuse)
}

/// What the writing thread does: every piece into the part, then the part
/// put in place of the autosave if the pieces were the whole document, and
/// given up (which removes it) if they were not.
fn write_pieces(
    pieces: Receiver<Vec<u8>>,
    spare: Sender<Vec<u8>>,
    part: Replacement,
    meant: &Outline,
    whole: Arc<AtomicBool>,
) -> Result<(), Unsaved> {
    write_checked(part, meant, |out| {
        for piece in pieces {
            out.write_all(&piece).map_err(Unsaved::written)?;
            // Back to be filled again. Nobody may be there to take it.
            let _ = spare.send(piece);
        }
        if whole.load(Ordering::Acquire) { Ok(()) } else { Err(Unsaved::GivenUp) }
    })
}

impl Hani {
    /// Begin writing the crash net.
    ///
    /// Deliberately does NOT clear `unsaved` and does NOT touch
    /// `project_path`: this is not a save, it is something to recover from,
    /// and treating it as a save would suppress the very prompt that protects
    /// the real file. It also never writes over the user's own file.
    ///
    /// One that cannot be begun has failed ([`Hani::autosave_failed`]), like
    /// one that ends badly on the writing thread.
    ///
    /// Returns whether a write is now in flight. None is begun while a save
    /// is written ([`Hani::autosave_due`]): this would wait for it below.
    #[debug_requires(!self.saves.under_way())]
    pub(super) fn begin_autosave(&mut self) -> bool {
        let Some(path) = self.net.written().map(std::path::Path::to_path_buf) else {
            return false;
        };
        self.autosave.abandon();
        // One writer at a time, so that two autosaves never race to the one
        // file.
        self.autosave.settle();
        self.hear_the_autosave();
        // Nor over a net this build refuses, whoever put it there since the
        // start settled it (issue 535): it is settled again, and the write
        // goes where that says an interval later (`AUTOSAVE_INTERVAL`).
        if let super::net::Found::Refused(_) = super::net::look(&path) {
            if let Some(folder) = path.parent() {
                let settled = super::net::settle(
                    folder,
                    Some(&path),
                    super::net::look,
                    crate::files::set_aside,
                );
                log::warn!(
                    "the autosave found a net it refuses at {}{}",
                    path.display(),
                    settled.said_after_refusal()
                );
                self.net = settled.net;
            }
            return false;
        }
        if let Some(parent) = path.parent()
            && let Err(error) = std::fs::create_dir_all(parent)
        {
            self.autosave_failed(&error);
            return false;
        }
        let pieces = match Pieces::begin(&self.doc, self.ceiling) {
            Ok(pieces) => pieces,
            Err(error) => {
                self.autosave_failed(&super::refused_project::words(&error));
                return false;
            }
        };
        let part = match net_part(&path) {
            Ok(part) => part,
            Err(error) => {
                self.autosave_failed(&error);
                return false;
            }
        };
        let (pieces_out, pieces_in) = sync_channel(WAITING_PIECES);
        let (spare_out, spare) = channel();
        let (answer_out, answer) = channel();
        let whole = Arc::new(AtomicBool::new(false));
        let for_writer = Arc::clone(&whole);
        let meant = Outline::of(&self.doc);
        let started = self.autosave.writer.start("autosave", move || {
            let written = write_pieces(pieces_in, spare_out, part, &meant, for_writer);
            if written.is_ok() {
                log::info!("autosaved to {}", path.display());
            }
            let _ = answer_out.send(written);
        });
        if let Err(error) = started {
            self.autosave_failed(&error);
            return false;
        }
        self.autosave.answer = Some(answer);
        self.autosave.job = Some(Job {
            pieces,
            state: self.project_state(),
            pieces_out,
            spare,
            held: None,
            whole,
            began: Instant::now(),
            bytes: 0,
            frames: 0,
        });
        true
    }

    /// Take what the autosave last begun came to, if it has been said.
    pub(super) fn hear_the_autosave(&mut self) {
        let Some(answer) = &self.autosave.answer else {
            return;
        };
        let written = match answer.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(nobody_answered()),
            Ok(written) => written,
        };
        self.autosave.answer = None;
        match written {
            Ok(()) => self.autosave.next_failure_is_news(),
            // Not a failure, and nothing to say. The next begins at the next
            // pause.
            Err(Unsaved::GivenUp) => {}
            Err(Unsaved::Written(why)) => self.autosave_failed(&why),
            Err(Unsaved::Replaced(why)) => self.autosave_failed(&why),
        }
    }

    /// An autosave failed: refused before a byte, as a document no file can
    /// hold (past the memory ceiling, most likely by its paint), or in the
    /// writing, as on a full disk. **The one end of every failure,** wherever
    /// it is found.
    ///
    /// It is tried again an interval from now and not before: a disk that is
    /// full now is full on the next frame. And it is **said on the status
    /// line once.** `status` is the line a person reads for what they asked
    /// for, and an autosave is not that, but one that fails goes on failing,
    /// so the net goes stale while they work and nothing else they can see
    /// says so. It is said again only once the document has been in a file
    /// since ([`Autosave::next_failure_is_news`]); between, the log has it.
    fn autosave_failed(&mut self, why: &dyn std::fmt::Display) {
        let net = self.net.written().unwrap_or(std::path::Path::new("nowhere"));
        log::warn!("could not autosave to {}: {why}", net.display());
        self.autosave.job = None;
        self.last_autosave = Instant::now();
        if !self.autosave.failure_said {
            self.autosave.failure_said = true;
            self.status = format!("could not autosave: {why}");
        }
    }

    /// Give a write in flight up, because the document is wanted. The pause
    /// the next one waits for is counted from now.
    pub(super) fn give_up_autosave(&mut self) {
        if self.autosave.in_flight() {
            self.autosave.abandon();
            self.last_activity = Instant::now();
        }
    }

    /// Make the next piece of a write in flight and hand it over.
    pub(super) fn advance_autosave(&mut self) {
        let Some(job) = &mut self.autosave.job else {
            return;
        };
        job.frames += 1;
        // The piece the disk was not ready for goes first.
        let piece = match job.held.take() {
            Some(piece) => piece,
            None if job.pieces.done() => Vec::new(),
            None => {
                let mut piece = job
                    .spare
                    .try_recv()
                    .unwrap_or_else(|_| Vec::with_capacity(PIECE_BYTES + (1 << 18)));
                piece.clear();
                if let Err(error) = job.pieces.next(&mut piece, &self.doc, &job.state, PIECE_BYTES)
                {
                    self.autosave_failed(&super::refused_project::words(&error));
                    return;
                }
                job.bytes += piece.len() as u64;
                piece
            }
        };
        if !piece.is_empty() {
            match job.pieces_out.try_send(piece) {
                Ok(()) => {}
                Err(TrySendError::Full(piece)) => {
                    job.held = Some(piece);
                    return;
                }
                // The writer has gone, which it does only on an error. It
                // is on its way here (`Hani::hear_the_autosave`), and no
                // other autosave begins before it is heard.
                Err(TrySendError::Disconnected(_)) => {
                    self.autosave.job = None;
                    return;
                }
            }
        }
        if !job.pieces.done() {
            return;
        }
        // Every piece is with the writer: it may keep the file.
        job.whole.store(true, Ordering::Release);
        let taken = job.began.elapsed().as_secs_f64();
        log::info!(
            "an autosave of {:.0} MB was encoded over {} frames in {taken:.2} s",
            job.bytes as f64 / (1024.0 * 1024.0),
            job.frames
        );
        self.autosave.job = None;
        self.last_autosave = Instant::now();
    }

    /// Write the crash net and do not return until it is on the disk. What a
    /// test wants, and nothing in the running application does.
    #[cfg(test)]
    pub(super) fn write_autosave(&mut self) {
        let _ = self.begin_autosave();
        while self.autosave.in_flight() {
            self.advance_autosave();
        }
        self.autosave.settle();
    }

    /// Throw the crash net away, once its work is safely somewhere else.
    pub(super) fn clear_autosave(&mut self) {
        // A write in flight is of a document that is saved or let go, and
        // one just ending must not land after the removal below.
        self.autosave.abandon();
        self.autosave.settle();
        // Only where this session writes: never a net that stands, offered
        // and not dealt with (issue 558), nor a refused net left at its name.
        if let Some(path) = self.net.written() {
            std::fs::remove_file(path).ok();
        }
    }

    /// Whether a part is left in the autosave's folder, for a test to look
    /// for.
    #[cfg(test)]
    pub(super) fn autosave_left_a_part(&self) -> bool {
        let path = self.net.written().expect("an autosave file");
        !crate::files::parts_in(path.parent().expect("a folder")).is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::{Scratch, wrote_a_net};
    use crate::message::{Message, PointerButton, PointerEvent};
    use crate::tablet::Tablet;
    use iced::Vector;
    use std::time::Duration;

    const SIZE: Vector = Vector { x: 800.0, y: 600.0 };

    /// An application with something unsaved in it and somewhere of its own
    /// to autosave to.
    fn app(name: &str) -> (Hani, Scratch) {
        let directory = Scratch::new(&format!("autosave-{name}"));
        let mut app = Hani::with_tablet(Tablet::inert());
        app.net = crate::app::net::Net::at(directory.join("autosave.hani"));
        carve(&mut app);
        (app, directory)
    }

    fn carve(app: &mut Hani) {
        let at = Vector::new(SIZE.x / 2.0, SIZE.y / 2.0);
        app.on_pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: at,
            size: SIZE,
        });
        app.on_pointer(PointerEvent::Released { button: PointerButton::Left });
        assert!(app.unsaved, "the press carved nothing");
    }

    /// Long enough ago that the interval and the pause have both passed.
    fn overdue(app: &mut Hani) {
        let long_ago = Instant::now() - Duration::from_secs(600);
        app.last_autosave = long_ago;
        app.last_activity = long_ago;
    }

    fn frame(app: &mut Hani) {
        drop(app.update(Message::Frame));
    }

    fn bytes_of(app: &Hani) -> Vec<u8> {
        let mut bytes = Vec::new();
        hani_core::project::write(&mut bytes, &app.doc, &app.project_state()).unwrap();
        bytes
    }

    /// The ball is tens of megabytes, so its crash net is several pieces: it
    /// is not there after the frame that begins it, it is there some frames
    /// later, and it is the bytes a save would have written.
    #[test]
    fn the_crash_net_is_written_over_several_frames() {
        let (mut app, _directory) = app("frames");
        overdue(&mut app);
        frame(&mut app);
        assert!(app.autosave.in_flight(), "an overdue autosave did not begin");
        assert!(!wrote_a_net(&app), "the file was there after one frame's piece");

        let mut frames = 1;
        while app.autosave.in_flight() {
            frame(&mut app);
            frames += 1;
            // A frame is some milliseconds apart from the next where this
            // runs for a user, and the disk takes a piece in that time. Run
            // with nothing between them, ten thousand frames went by before
            // the Windows runner's disk had taken one (main at #175, and
            // #177): a frame that finds the writer still busy waits for it
            // here as a frame's interval would have.
            std::thread::sleep(Duration::from_millis(1));
            assert!(frames < 10_000, "the autosave never ended");
        }
        app.autosave.settle();
        assert!(frames >= 4, "a document of tens of megabytes went out in {frames} frames");
        let path = app.net.written().expect("the tests\' crash net").to_path_buf();
        assert!(
            std::fs::read(&path).unwrap() == bytes_of(&app),
            "the crash net is not the document"
        );
        assert!(!app.autosave_left_a_part(), "the part was left");
        assert!(app.unsaved, "an autosave is not a save");
        // And it is not begun again on the next frame.
        frame(&mut app);
        assert!(!app.autosave.in_flight(), "it began again at once");
    }

    /// A stroke begun while the crash net is part written: the write is
    /// given up, the crash net from before is still whole, nothing is left
    /// beside it, and the next pause writes the document as it then is.
    #[test]
    fn a_write_is_given_up_when_the_document_is_wanted() {
        let (mut app, _directory) = app("given-up");
        app.write_autosave();
        let path = app.net.written().expect("the tests\' crash net").to_path_buf();
        let before = std::fs::read(&path).unwrap();
        assert!(before == bytes_of(&app));

        overdue(&mut app);
        frame(&mut app);
        frame(&mut app);
        assert!(app.autosave.in_flight());
        let at = Vector::new(SIZE.x / 2.0 + 30.0, SIZE.y / 2.0);
        drop(app.update(Message::Pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: at,
            size: SIZE,
        })));
        assert!(!app.autosave.in_flight(), "a press did not give the write up");
        drop(app.update(Message::Pointer(PointerEvent::Released { button: PointerButton::Left })));
        app.autosave.settle();
        assert!(std::fs::read(&path).unwrap() == before, "the crash net from before was touched");
        assert!(!app.autosave_left_a_part(), "the part written was left behind");
        assert!(before != bytes_of(&app), "the press carved nothing, so the test shows nothing");

        // Not at once: the pause is counted from the press.
        frame(&mut app);
        assert!(!app.autosave.in_flight(), "it began again with the hand still on the model");
        app.last_activity = Instant::now() - Duration::from_secs(60);
        frame(&mut app);
        assert!(app.autosave.in_flight(), "the next pause did not begin it again");
        while app.autosave.in_flight() {
            frame(&mut app);
        }
        app.autosave.settle();
        assert!(std::fs::read(&path).unwrap() == bytes_of(&app));
    }

    /// Bricks changed by something that is not a message (the frame tick
    /// settles a mask, a task lands): the remesh that follows gives the
    /// write up.
    #[test]
    fn a_remesh_gives_a_write_up() {
        let (mut app, _directory) = app("remesh");
        overdue(&mut app);
        frame(&mut app);
        assert!(app.autosave.in_flight());
        app.doc.mark_everything_dirty();
        app.remesh_dirty();
        assert!(!app.autosave.in_flight(), "the document was remeshed under a write");
        app.autosave.settle();
        assert!(!wrote_a_net(&app));
        assert!(!app.autosave_left_a_part());
    }

    /// A save clears the crash net, and a write in flight does not put one
    /// back after it.
    #[test]
    fn clearing_the_crash_net_ends_a_write_in_flight() {
        let (mut app, _directory) = app("cleared");
        app.write_autosave();
        assert!(wrote_a_net(&app));
        overdue(&mut app);
        frame(&mut app);
        assert!(app.autosave.in_flight());
        app.clear_autosave();
        assert!(!app.autosave.in_flight());
        assert!(!wrote_a_net(&app), "the crash net is still there after it was cleared");
        assert!(!app.autosave_left_a_part());
    }

    /// An autosave begun by a frame.
    fn begun(app: &mut Hani) {
        overdue(app);
        frame(app);
        assert!(app.autosave.in_flight(), "an overdue autosave did not begin");
    }

    /// Put a writer in place of the one at work that has gone, as one does on
    /// a full disk, and hand back where it says why.
    fn the_writer_goes(app: &mut Hani) -> Sender<Result<(), Unsaved>> {
        let (gone, _) = sync_channel(1);
        app.autosave.job.as_mut().expect("an autosave under way").pieces_out = gone;
        let (tell, answer) = channel();
        app.autosave.answer = Some(answer);
        tell
    }

    /// It failed: none is begun by the frames after it, though the hand is
    /// long off the model, and the next is due an interval from the failure.
    fn waits_for_the_interval(app: &mut Hani, how: &str) {
        let long_ago = Instant::now() - Duration::from_secs(600);
        app.last_activity = long_ago;
        for _ in 0..3 {
            frame(app);
            assert!(!app.autosave.in_flight(), "{how}: it began again at once");
        }
        assert!(!app.autosave.awaited(), "{how}: nothing was heard");
        assert!(app.last_autosave > long_ago, "{how}: the failure was not noted");
        assert_eq!(app.autosave_due(), Some(app.last_autosave + Hani::AUTOSAVE_INTERVAL), "{how}");
    }

    /// A disk that fills while the crash net is written: it is tried again at
    /// the next interval and not on the next frame, and the status line says
    /// it once, until one has gone through.
    #[test]
    fn a_failed_autosave_waits_for_the_next_interval_and_is_said_once() {
        let (mut app, _directory) = app("failed");
        for said in [true, false] {
            begun(&mut app);
            app.status = "quiet".to_string();
            let tell = the_writer_goes(&mut app);
            frame(&mut app);
            assert!(!app.autosave.in_flight(), "pieces are made for nobody");
            assert_eq!(app.why_frames(), Some(super::super::redraw::Why::Autosave));
            app.last_activity = Instant::now() - Duration::from_secs(600);
            frame(&mut app);
            assert!(!app.autosave.in_flight(), "it began again before it was heard");
            tell.send(Err(Unsaved::written("the disk is full"))).unwrap();
            waits_for_the_interval(&mut app, "in the writing");
            let expected = if said { "could not autosave: the disk is full" } else { "quiet" };
            assert_eq!(app.status, expected);
        }

        overdue(&mut app);
        app.write_autosave();
        assert!(wrote_a_net(&app), "{}", app.status);
        begun(&mut app);
        drop(the_writer_goes(&mut app));
        waits_for_the_interval(&mut app, "a writer that stopped");
        assert_eq!(app.status, "could not autosave: the thread that writes it stopped");
    }

    /// The same of one whose pieces cannot be made, and of one written whole
    /// that cannot be put in its place.
    #[test]
    fn an_autosave_that_fails_at_its_end_waits_for_the_next_interval() {
        // More pictures than a file holds, which is found when they are come
        // to and not at the beginning.
        let too_much = hani_core::reference::MOST_SECTION_BYTES as usize;
        let picture = hani_core::reference::Reference::new(
            "too much".into(),
            vec![0; too_much].into(),
            0.0,
            1.0,
        );
        for pictures in [Some(picture), None] {
            let (mut app, directory) = app("failed-at-its-end");
            app.reset_sculpt_to(6.0);
            carve(&mut app);
            overdue(&mut app);
            assert!(app.begin_autosave());
            let how = if pictures.is_some() { "in the making" } else { "in the replacing" };
            if pictures.is_some() {
                app.autosave.job.as_mut().unwrap().state.references.planes[0] = pictures;
            } else {
                // A folder with something in it, where the net goes.
                std::fs::create_dir_all(directory.join("autosave.hani/in the way")).unwrap();
            }
            while app.autosave.in_flight() {
                frame(&mut app);
                std::thread::sleep(Duration::from_millis(1));
            }
            app.autosave.settle();
            waits_for_the_interval(&mut app, how);
            assert!(app.status.starts_with("could not autosave: "), "{how}: {}", app.status);
            assert!(!app.autosave_left_a_part(), "{how}: the part was left");
        }
    }

    /// What the two ways of writing cost. Printed, not asserted.
    ///
    /// ```text
    /// cargo test --release -p hani-app -- --ignored --nocapture what_an_autosave_costs
    /// ```
    #[test]
    #[ignore = "a measurement, not a test"]
    fn what_an_autosave_costs() {
        let (mut app, directory) = app("cost");
        crate::app::test_support::resampled_to(&mut app, super::super::VOXEL_SIZE_MM / 3.0);
        let megabytes = bytes_of(&app).len() as f64 / (1024.0 * 1024.0);

        // The whole write in one call, as the thread that draws used to make
        // it, to a file.
        let path = directory.join("whole.hani");
        let began = Instant::now();
        let mut writer = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
        hani_core::project::write(&mut writer, &app.doc, &app.project_state()).unwrap();
        drop(writer);
        let whole = began.elapsed().as_secs_f64() * 1000.0;

        // In pieces: what each frame's piece cost this thread. A call that
        // made no piece, because the disk was behind, is not a frame's work
        // and is waited out.
        let mut worst = 0.0f64;
        let mut sum = 0.0f64;
        let mut pieces = 0;
        let began = Instant::now();
        assert!(app.begin_autosave());
        while app.autosave.in_flight() {
            let before = app.autosave.encoded();
            let piece = Instant::now();
            app.advance_autosave();
            let taken = piece.elapsed().as_secs_f64() * 1000.0;
            if !app.autosave.in_flight() || app.autosave.encoded() > before {
                worst = worst.max(taken);
                sum += taken;
                pieces += 1;
            } else {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        app.autosave.settle();
        let all = began.elapsed().as_secs_f64() * 1000.0;
        println!(
            "{megabytes:.0} MB: in one call {whole:.0} ms ({:.2} GB/s). In {pieces} pieces: \
             {:.2} ms each on the thread that draws, {worst:.2} ms the worst, {sum:.0} ms in \
             all, and {all:.0} ms until it was on the disk with no frames between",
            megabytes / 1024.0 / (whole / 1000.0),
            sum / pieces as f64
        );
    }
}
