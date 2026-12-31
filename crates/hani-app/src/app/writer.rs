// SPDX-License-Identifier: AGPL-3.0-only

//! A project written in the background: the one door the crash net
//! (`app/autosave.rs`) and a save (`app/saving.rs`) both go through
//! (issue 518).
//!
//! Both are written from a copy of the document ([`Document::snapshot`]),
//! which shares its bricks until one is changed, by one thread at a time
//! ([`Writer`]), and by one road ([`Writing::write`]): a part beside the file
//! by the one safe writer (`files/replacing.rs`), read back, synced and
//! renamed over it. Where they differ is only in who waits for whom. An
//! autosave is given up when a save is asked for, or the document let go
//! ([`Writing::give_up`]); a save never is, but one on a disk that does not
//! answer can be left to itself (`app/save_waits.rs`), and the next is then
//! written by another [`Writer`].
//!
//! Only what reaches the disk is in order: a write whose turn has not come can
//! have its bytes made before it ([`Writing::encode_ahead`]), so that a change
//! need not wait for the disk to be rid of its copy.

use std::fmt::Display;
use std::io::{BufReader, BufWriter, IntoInnerError, Read, Seek, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Condvar, Mutex, PoisonError, TryLockError};
use std::thread::JoinHandle;
use std::time::Duration;

use hani_core::project::{Outline, ProjectError};
use hani_core::{Document, ProjectState};
use iced::Task;

use crate::app::SaveMessage;
use crate::files::{Finished, Replacement};
use crate::message::Message;

/// Why a project is not in its file. In each case the file that was there is
/// as it was, and no part is left beside it.
#[derive(Debug)]
pub(super) enum Unsaved {
    /// It could not be written, or did not read back as what was meant.
    Written(String),
    /// It was written and checked, and could not be put in place of the old
    /// file.
    Replaced(std::io::Error),
    /// It was given up part way, which is no failure.
    GivenUp,
    /// A save asked for later is in the file it was to go to, which is no
    /// failure either ([`Replacement::finish_in_turn`]).
    Overtaken,
}

impl Unsaved {
    pub(super) fn written(why: impl Display) -> Self {
        Unsaved::Written(why.to_string())
    }
}

/// What came of a write whose thread stopped and said nothing.
pub(super) fn nobody_answered() -> Unsaved {
    Unsaved::written("the thread that writes it stopped")
}

/// The thread that writes projects, one write after another.
#[derive(Debug, Default)]
pub(super) struct Writer {
    /// The write that last began, which waits for the one before it.
    last: Mutex<Option<LastWrite>>,
    /// Set, and let go, when somebody begins to wait for the thread
    /// (`test_support::busy_until_waited_for`).
    #[cfg(test)]
    pub(super) until_waited_for: Mutex<Vec<UntilWaitedFor>>,
}

/// Whether anybody has waited, and what the busy thread is held by.
#[cfg(test)]
pub(super) type UntilWaitedFor = (Arc<AtomicBool>, std::sync::mpsc::Sender<()>);

#[derive(Debug)]
struct LastWrite {
    thread: JoinHandle<()>,
    /// Says nothing, and is let go of when the write ends, however it does.
    over: Receiver<()>,
}

impl Writer {
    /// Do `write` on a thread of its own, once the write before it is over.
    /// Two never run at one time, and the caller waits for neither. The task
    /// handed back is the word that it is over, which comes however it ends,
    /// with no thread to do it too: [`SaveMessage::Answered`].
    pub(super) fn start<Write: FnOnce() + Send + 'static>(
        &self,
        name: &str,
        write: Write,
    ) -> Task<Message> {
        let (nudge, nudged) = iced::futures::channel::oneshot::channel::<()>();
        // What it is to do is handed over once there is a thread to do it, so
        // that one that cannot start leaves the write before it here, still
        // to be waited for.
        let (hand, handed) = channel::<(Option<LastWrite>, Write)>();
        let (not_over, over) = channel::<()>();
        let started = std::thread::Builder::new().name(name.to_string()).spawn(move || {
            // Let go when this ends, a write that panics too, which is the word.
            let (_nudge, _not_over) = (nudge, not_over);
            if let Ok((before, write)) = handed.recv() {
                wait_for(before);
                write();
            }
        });
        match started {
            Ok(thread) => {
                let last = LastWrite { thread, over };
                let before = self.last.lock().expect("the writer").replace(last);
                let _ = hand.send((before, write));
            }
            // `write` goes unsaid, and whoever waits for its answer finds
            // nobody to give it ([`nobody_answered`]).
            Err(error) => log::error!("could not start the thread for {name}: {error}"),
        }
        Task::perform(nudged, |_| Message::Save(SaveMessage::Answered))
    }

    /// Wait until no thread is writing. For the moments a file is about to be
    /// read or removed, so that a write just ending does not land after.
    pub(super) fn settle(&self) {
        wait_for(self.take_the_last());
    }

    /// [`Self::settle`] for no longer than `most`: whether no thread is
    /// writing. One that still does is waited for by the next write all the
    /// same.
    pub(super) fn settle_within(&self, most: Duration) -> bool {
        #[cfg(test)]
        self.is_waited_for();
        let mut last = self.last.lock().expect("the writer");
        let still =
            |last: &LastWrite| last.over.recv_timeout(most) == Err(RecvTimeoutError::Timeout);
        if last.as_ref().is_some_and(still) {
            return false;
        }
        *last = None;
        true
    }

    /// [`Self::settle`] for a test, which fails if the thread never ends.
    #[cfg(test)]
    pub(super) fn settle_or_fail(&self) {
        let last = self.take_the_last();
        super::test_support::waited_for("the thread that writes", move || wait_for(last));
    }

    /// Somebody begins to wait for the thread, here or for its answer
    /// (`Hani::let_a_copy_go`, `Hani::settle_saves`).
    #[cfg(test)]
    pub(super) fn is_waited_for(&self) {
        // Said here and not by the thread let go: a change that encodes the
        // copy itself (`Writing::encode_ahead`) goes on without that thread.
        for (waited_for, _let_go) in self.until_waited_for.lock().expect("the writer").drain(..) {
            waited_for.store(true, Ordering::Release);
        }
    }

    fn take_the_last(&self) -> Option<LastWrite> {
        #[cfg(test)]
        self.is_waited_for();
        self.last.lock().expect("the writer").take()
    }
}

/// One that panicked is over too, and has removed its part.
fn wait_for(last: Option<LastWrite>) {
    if let Some(last) = last {
        let _ = last.thread.join();
    }
}

/// What a file is written from: the document as it was when the file was
/// asked for, and what is written with it.
pub(super) struct Copied {
    pub(super) doc: Document,
    pub(super) state: ProjectState,
    pub(super) ceiling: u64,
}

/// Something said once, and heard by whoever waits for it, then or later.
#[derive(Default)]
struct Said {
    said: Mutex<bool>,
    heard: Condvar,
}

impl Said {
    fn say(&self) {
        *self.said.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.heard.notify_all();
    }

    fn is_said(&self) -> bool {
        *self.said.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait(&self) {
        let said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        drop(self.heard.wait_while(said, |said| !*said).unwrap_or_else(PoisonError::into_inner));
    }
}

/// A copy of the document on its way to a file, held by the thread that
/// writes it and by whoever may give it up.
#[derive(Clone)]
pub(super) struct Writing(Arc<OnItsWay>);

struct OnItsWay {
    /// What the document copied is charged against the memory ceiling.
    charged: u64,
    /// The copy, until it is encoded or given up. Locked for as long as the
    /// thread that writes reads it.
    copy: Mutex<Option<Copied>>,
    /// Set once the copy is let go. Not read off the lock: the thread takes
    /// it for a moment to find a copy given up before it came (issue 797).
    let_go: Said,
    /// The file's bytes, where they were made before the write's turn came
    /// ([`Writing::encode_ahead`]), until that write takes them.
    ahead: Mutex<Option<Ahead>>,
    /// How many those bytes are, until the last of them is at the disk.
    ahead_bytes: AtomicU64,
    given_up: AtomicBool,
    /// Said once nothing more is done to the file, for a save
    /// ([`OnAThread`]).
    over: Said,
}

/// A file's bytes, waiting for the disk.
struct Ahead {
    chunks: Vec<Vec<u8>>,
    meant: Outline,
}

/// Bytes kept a megabyte at a time, so that they are never there twice as they
/// grow, and refused past `room`.
struct Kept {
    chunks: Vec<Vec<u8>>,
    room: u64,
}

const CHUNK: usize = 1 << 20;

impl Write for Kept {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let full = self.chunks.last().is_none_or(|chunk| chunk.len() == CHUNK);
        if full {
            if self.room < CHUNK as u64 {
                return Err(std::io::ErrorKind::OutOfMemory.into());
            }
            self.room -= CHUNK as u64;
            self.chunks.push(Vec::with_capacity(CHUNK));
        }
        let chunk = self.chunks.last_mut().expect("one was just put there");
        let taken = bytes.len().min(CHUNK - chunk.len());
        chunk.extend_from_slice(&bytes[..taken]);
        Ok(taken)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Says that the copy is let go when it is dropped, so that a write that
/// panics says it too.
struct LetsGo<'a>(&'a Said);

impl Drop for LetsGo<'_> {
    fn drop(&mut self) {
        self.0.say();
    }
}

/// A write handed to a thread, for as long as that thread is at it. However
/// it ends, by a panic, before the document was looked at or with no thread to
/// begin it, the copy is let go then and the write is over, and whoever waits
/// for either goes on.
pub(super) struct OnAThread(Writing);

impl OnAThread {
    /// [`Writing::write`].
    pub(super) fn write(&self, part: Result<Replacement, Unsaved>) -> Result<(), Unsaved> {
        self.0.write(part)
    }
}

impl Drop for OnAThread {
    fn drop(&mut self) {
        self.0.let_the_copy_go();
        self.0.0.over.say();
    }
}

impl Writing {
    pub(super) fn of(copied: Copied) -> Self {
        let charged = hani_core::project::charged(&copied.doc);
        let copy = Mutex::new(Some(copied));
        Self(Arc::new(OnItsWay {
            charged,
            copy,
            let_go: Said::default(),
            ahead: Mutex::default(),
            ahead_bytes: AtomicU64::new(0),
            given_up: AtomicBool::new(false),
            over: Said::default(),
        }))
    }

    /// The same write, for the thread it is handed to.
    pub(super) fn on_a_thread(&self) -> OnAThread {
        OnAThread(self.clone())
    }

    /// Nobody wants the file any more. The thread that writes it looks at
    /// this every megabyte and every painted brick, and once more before the
    /// file is put in its place; it lets the copy go and takes its part away.
    /// This waits for none of it, nor for the disk the thread may be waiting
    /// for. A copy the thread has not come to is let go here.
    pub(super) fn give_up(&self) {
        self.0.given_up.store(true, Ordering::Release);
        let mut copy = match self.0.copy.try_lock() {
            Ok(copy) => copy,
            Err(TryLockError::Poisoned(copy)) => copy.into_inner(),
            // The thread is at it, and looks at the word above.
            Err(TryLockError::WouldBlock) => return,
        };
        let _lets_go = LetsGo(&self.0.let_go);
        drop(copy.take());
    }

    pub(super) fn given_up(&self) -> bool {
        self.0.given_up.load(Ordering::Acquire)
    }

    /// Whether the copy still shares the document's bricks: it waits for the
    /// thread that writes, or that thread reads it. Waits for neither, and
    /// once it is false it stays so.
    pub(super) fn holds_a_copy(&self) -> bool {
        !self.0.let_go.is_said()
    }

    /// Wait until the copy is let go: for the encoding, and not for the disk
    /// after it.
    pub(super) fn wait_for_the_copy(&self) {
        self.0.let_go.wait();
    }

    /// Wait until nothing more is done to the file.
    pub(super) fn wait_until_over(&self) {
        self.0.over.wait();
    }

    fn let_the_copy_go(&self) {
        let mut copy = self.0.copy.lock().unwrap_or_else(PoisonError::into_inner);
        let _lets_go = LetsGo(&self.0.let_go);
        drop(copy.take());
        drop(self.0.ahead.lock().unwrap_or_else(PoisonError::into_inner).take());
        self.0.ahead_bytes.store(0, Ordering::Release);
    }

    /// Make the file's bytes now, on this thread, and let the copy go: for a
    /// write that waits for its turn, or for the disk, while a change waits
    /// for its copy. They wait in its place and are far fewer. Whether that
    /// was done: not if they come to more than `most`, nor if the thread that
    /// writes is at the copy already, and then all is as it was.
    pub(super) fn encode_ahead(&self, most: u64) -> bool {
        let mut held = match self.0.copy.try_lock() {
            Ok(held) => held,
            Err(TryLockError::Poisoned(held)) => held.into_inner(),
            Err(TryLockError::WouldBlock) => return false,
        };
        let Some(Copied { doc, state, ceiling }) = &*held else {
            return false;
        };
        let mut out = Kept { chunks: Vec::new(), room: most };
        let done = hani_core::project::write_while(&mut out, doc, state, *ceiling, &|| true);
        if done.is_err() {
            // Whatever it was, the write itself comes to it and says so.
            return false;
        }
        let ahead = Ahead { chunks: out.chunks, meant: Outline::of(doc) };
        let bytes = ahead.chunks.len() * CHUNK;
        self.0.ahead_bytes.store(bytes as u64, Ordering::Release);
        *self.0.ahead.lock().unwrap_or_else(PoisonError::into_inner) = Some(ahead);
        let _lets_go = LetsGo(&self.0.let_go);
        drop(held.take());
        true
    }

    /// What is held for the file besides the document: what the copy may come
    /// to hold of its own, as every brick it shares is changed, which is what
    /// it is charged; or once it is let go, the bytes that wait for the disk.
    pub(super) fn copy_held(&self) -> u64 {
        if self.holds_a_copy() {
            self.0.charged
        } else {
            self.0.ahead_bytes.load(Ordering::Acquire)
        }
    }

    /// Write the document to `part`, read it back against the outline of what
    /// it was meant to be, and put it in place of its file: whole or not at
    /// all. The copy is let go as soon as it is encoded, before the last of
    /// the disk is waited for.
    pub(super) fn write(&self, part: Result<Replacement, Unsaved>) -> Result<(), Unsaved> {
        self.write_checked(part?, |out| self.encode(out))
    }

    /// [`Self::write`] with the encoding for a parameter, so that a test can
    /// give it one that goes wrong.
    pub(super) fn write_checked(
        &self,
        part: Replacement,
        encode: impl FnOnce(&mut dyn Write) -> Result<Outline, Unsaved>,
    ) -> Result<(), Unsaved> {
        let mut out = BufWriter::new(SyncedAsItGoes::over(part));
        let meant = encode(&mut out)?;
        let written = out.into_inner().map_err(IntoInnerError::into_error);
        let mut part = written.map_err(Unsaved::written)?.into_part();
        part.rewind().map_err(Unsaved::written)?;
        reads_back_as(&mut BufReader::new(&mut part), &meant).map_err(Unsaved::Written)?;
        if self.given_up() {
            return Err(Unsaved::GivenUp);
        }
        match part.finish_in_turn().map_err(Unsaved::Replaced)? {
            Finished::InPlace => Ok(()),
            Finished::Overtaken => Err(Unsaved::Overtaken),
        }
    }

    pub(super) fn encode(&self, mut out: &mut dyn Write) -> Result<Outline, Unsaved> {
        let mut held = self.0.copy.lock().unwrap_or_else(PoisonError::into_inner);
        let ahead = self.0.ahead.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(Ahead { chunks, meant }) = ahead {
            drop(held);
            let written = chunks.into_iter().try_for_each(|chunk| {
                if self.given_up() {
                    return Err(Unsaved::GivenUp);
                }
                out.write_all(&chunk).map_err(Unsaved::written)
            });
            self.0.ahead_bytes.store(0, Ordering::Release);
            return written.map(|()| meant);
        }
        // The copy is dropped first, then this says so, then the lock goes.
        let _lets_go = LetsGo(&self.0.let_go);
        let Some(Copied { doc, state, ceiling }) = held.take() else {
            return Err(Unsaved::GivenUp);
        };
        hani_core::project::write_while(&mut out, &doc, &state, ceiling, &|| !self.given_up())
            .map_err(|error| match error {
                ProjectError::GivenUp => Unsaved::GivenUp,
                error => Unsaved::Written(super::refused_project::words(&error)),
            })?;
        Ok(Outline::of(&doc))
    }
}

/// How much of a file may be written and not yet on the disk. The sync at a
/// file's end cannot be given up, and what waits for the writer
/// ([`Writer::settle`]) would wait for the whole file's.
const UNSYNCED: usize = 16 << 20;

/// A part whose bytes are put on the disk every [`UNSYNCED`] of them.
pub(super) struct SyncedAsItGoes {
    part: Replacement,
    unsynced: usize,
}

impl SyncedAsItGoes {
    pub(super) fn over(part: Replacement) -> Self {
        Self { part, unsynced: 0 }
    }

    pub(super) fn into_part(self) -> Replacement {
        self.part
    }
}

impl Write for SyncedAsItGoes {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let written = self.part.write(bytes)?;
        self.unsynced += written;
        if self.unsynced >= UNSYNCED {
            self.unsynced = 0;
            // A browser's part is in memory.
            #[cfg(not(target_arch = "wasm32"))]
            self.part.file().sync_data()?;
        }
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.part.flush()
    }
}

/// Whether bytes read back are the document they were written from, by their
/// header and node table: a few hundred bytes whatever the sculpt weighs. The
/// geometry is not read again, which would double what a save reads and
/// writes. What this catches is a write that reported success and made a file
/// this build will not open, or opens as another document. In a browser the
/// bytes are checked in memory (`app/shelf.rs`).
pub(super) fn reads_back_as(reader: &mut impl Read, meant: &Outline) -> Result<(), String> {
    let came = hani_core::project::read_outline(reader)
        .map_err(|error| super::refused_project::words(&error))?;
    if came.nodes != meant.nodes || came.bodies != meant.bodies {
        return Err(format!(
            "the file came back with {} rows and {} bodies, and the document has {} and {}",
            came.nodes, came.bodies, meant.nodes, meant.bodies
        ));
    }
    if came.voxel_size != meant.voxel_size {
        return Err(format!(
            "the file came back at a {} mm voxel, and the document is at {} mm",
            came.voxel_size, meant.voxel_size
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::{StuckDisk, waited_for};

    /// Writes are done in the order they were begun, each when the one before
    /// it is over, one that panicked too, and settling waits for them all.
    #[test]
    fn writes_go_one_at_a_time_in_the_order_they_were_begun() {
        let writer = Writer::default();
        let (let_go, held) = channel::<()>();
        let done = Arc::new(Mutex::new(Vec::new()));
        let _ = writer.start("held back", move || {
            let _ = held.recv();
        });
        for write in 0..5 {
            let done = Arc::clone(&done);
            let _ = writer.start("a write", move || {
                done.lock().unwrap().push(write);
                // Not under the lock, which would poison it.
                assert_ne!(write, 2, "one that panics is over too");
            });
        }
        assert!(done.lock().unwrap().is_empty(), "a write began beside the one before it");
        drop(let_go);
        writer.settle_or_fail();
        assert_eq!(*done.lock().unwrap(), [0, 1, 2, 3, 4]);
    }

    /// Waited for a while, a write that is not over says so, and is still
    /// the one that the next waits for; one that is over, by a panic too, is
    /// done with.
    #[test]
    fn a_write_that_does_not_end_is_waited_for_only_so_long() {
        let writer = Writer::default();
        assert!(writer.settle_within(Duration::ZERO), "nothing was written");
        let (let_go, held) = channel::<()>();
        let _ = writer.start("held back", move || {
            let _ = held.recv();
            panic!("one that panics is over too");
        });
        assert!(!writer.settle_within(Duration::ZERO), "it is not over");
        let (say, said) = channel::<()>();
        let _ = writer.start("the next", move || drop(say));
        assert_eq!(said.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty), "beside it");
        drop(let_go);
        assert!(writer.settle_within(Duration::from_secs(60)), "it never ended");
        assert_eq!(said.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected));
    }

    /// Whoever waits for the copy, or for the end of the write, goes on
    /// however the thread leaves it: with no file to write to, with a panic,
    /// and with no thread to begin it.
    #[test]
    fn a_write_that_never_comes_to_its_copy_holds_nobody() {
        type End = fn(OnAThread);
        let ends: [(&str, End); 3] = [
            ("no file", |write| {
                let no_part = Err(Unsaved::written("there is no such folder"));
                assert!(write.write(no_part).is_err());
            }),
            ("a panic", |_write| panic!("as the test asks")),
            ("no thread", drop),
        ];
        for (what, end) in ends {
            let writing = Writing::of(copied());
            let on_a_thread = writing.on_a_thread();
            assert!(writing.holds_a_copy());
            let _ = std::thread::spawn(move || end(on_a_thread)).join();
            let waits = writing.clone();
            waited_for(what, move || {
                waits.wait_for_the_copy();
                waits.wait_until_over();
            });
            assert!(!writing.holds_a_copy(), "{what}: the copy was kept");
        }
    }

    fn copied() -> Copied {
        let mut ball = hani_core::Volume::new(1.0);
        ball.seed_sphere(glam::Vec3::ZERO, 10.0);
        let doc = Document::from_volume(ball);
        Copied { doc, state: ProjectState::default(), ceiling: u64::MAX }
    }

    /// Given up at any time before its file is put in place, a write says so,
    /// leaves the file that was there and takes its part away: before it is
    /// begun, at the first bytes, and with all of them written.
    #[test]
    fn a_write_given_up_leaves_the_file_before_it() {
        /// A write that gives `0` up at the first bytes it is handed.
        struct GivesUp<'a>(&'a Writing, &'a mut dyn Write);
        impl Write for GivesUp<'_> {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.give_up();
                self.1.write(bytes)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                self.1.flush()
            }
        }

        let folder = crate::app::test_support::Scratch::new("write-given-up");
        let path = folder.join("sculpt.hani");
        std::fs::write(&path, b"before").unwrap();
        for when in ["before", "at the first bytes", "with all written", "never"] {
            let writing = Writing::of(copied());
            let part = Replacement::begin(&path, crate::files::Links::Refuse).unwrap();
            let written = writing.write_checked(part, |out| {
                if when == "before" {
                    writing.give_up();
                }
                let encoded = if when == "at the first bytes" {
                    writing.encode(&mut GivesUp(&writing, out))
                } else {
                    writing.encode(out)
                };
                assert_eq!(encoded.is_ok(), when == "with all written" || when == "never");
                if when == "with all written" {
                    writing.give_up();
                }
                encoded
            });
            assert!(!writing.holds_a_copy(), "{when}: the copy was kept");
            assert!(crate::files::parts_in(&folder).is_empty(), "{when}: the part was left");
            if when == "never" {
                written.expect("a write nobody gave up");
                assert_ne!(std::fs::read(&path).unwrap(), b"before");
            } else {
                assert!(matches!(written, Err(Unsaved::GivenUp)), "{when}: {written:?}");
                assert_eq!(std::fs::read(&path).unwrap(), b"before", "{when}");
            }
        }
    }

    /// Giving a write up waits for nobody: a copy its thread is reading goes
    /// when the thread leaves it, and one it has not come to goes at once.
    #[test]
    fn a_write_given_up_is_not_waited_for() {
        let writing = Writing::of(copied());
        let (mut slow, stuck) = StuckDisk::new();
        let encoding = writing.clone();
        let thread = std::thread::spawn(move || encoding.encode(&mut slow).map(|_| ()));
        let stuck = stuck.reached();
        let giving_up = writing.clone();
        waited_for("giving it up", move || giving_up.give_up());
        assert!(writing.holds_a_copy(), "it is being read, and counts as let go");
        drop(stuck);
        assert!(matches!(thread.join().unwrap(), Err(Unsaved::GivenUp)));
        assert!(!writing.holds_a_copy(), "its thread kept the copy");
        assert_eq!(writing.copy_held(), 0);

        let early = Writing::of(copied());
        assert_eq!(early.copy_held(), hani_core::project::charged(&copied().doc));
        early.give_up();
        assert!(!early.holds_a_copy(), "nobody had begun with it, and it was kept");
        let _its_thread_looks = early.0.copy.lock().unwrap();
        assert!(!early.holds_a_copy(), "it was let go, and is held again");
    }

    /// One given up whose thread panics lets its copy go too: no autosave is
    /// begun while the one given up holds its own.
    #[test]
    fn a_write_that_panics_lets_its_copy_go() {
        struct Panics(Writing);
        impl Write for Panics {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                self.0.give_up();
                assert!(self.0.holds_a_copy(), "it is being read, and counts as let go");
                panic!("the encoding went wrong, as the test asks");
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        let writing = Writing::of(copied());
        let encoding = writing.clone();
        let thread =
            std::thread::spawn(move || encoding.encode(&mut Panics(encoding.clone())).map(|_| ()));
        let said = thread.join().expect_err("the encoding did not panic");
        let said = said.downcast_ref::<&str>().copied();
        assert_eq!(said, Some("the encoding went wrong, as the test asks"));
        assert!(!writing.holds_a_copy(), "the copy is held for ever");
    }
}
