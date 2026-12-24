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
//! ([`Writing::give_up`]); a save never is.

use std::fmt::Display;
use std::io::{BufReader, BufWriter, Read, Seek, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, PoisonError, TryLockError};
use std::thread::JoinHandle;

use hani_core::project::{Outline, ProjectError};
use hani_core::{Document, ProjectState};
use iced::Task;

use crate::files::Replacement;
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
    last: Mutex<Option<JoinHandle<()>>>,
}

impl Writer {
    /// Do `write` on a thread of its own, once the write before it is over.
    /// Two never run at one time, and the caller waits for neither. The task
    /// handed back is the word that it is over, which comes however it ends,
    /// with no thread to do it too: [`Message::SaveAnswered`].
    pub(super) fn start<Write: FnOnce() + Send + 'static>(
        &self,
        name: &str,
        write: Write,
    ) -> Task<Message> {
        let (nudge, nudged) = iced::futures::channel::oneshot::channel::<()>();
        // What it is to do is handed over once there is a thread to do it, so
        // that one that cannot start leaves the write before it here, still
        // to be waited for.
        let (hand, handed) = channel::<(Option<JoinHandle<()>>, Write)>();
        let started = std::thread::Builder::new().name(name.to_string()).spawn(move || {
            // Let go when this ends, a write that panics too, which is the word.
            let _nudge = nudge;
            if let Ok((before, write)) = handed.recv() {
                wait_for(before);
                write();
            }
        });
        match started {
            Ok(writer) => {
                let before = self.last.lock().expect("the writer").replace(writer);
                let _ = hand.send((before, write));
            }
            // `write` goes unsaid, and whoever waits for its answer finds
            // nobody to give it ([`nobody_answered`]).
            Err(error) => log::error!("could not start the thread for {name}: {error}"),
        }
        Task::perform(nudged, |_| Message::SaveAnswered)
    }

    /// Wait until no thread is writing. For the moments a file is about to be
    /// read or removed, so that a write just ending does not land after.
    pub(super) fn settle(&self) {
        wait_for(self.take_the_last());
    }

    /// [`Self::settle`] for a test, which fails if the thread never ends.
    #[cfg(test)]
    pub(super) fn settle_or_fail(&self) {
        let last = self.take_the_last();
        super::test_support::waited_for("the thread that writes", move || wait_for(last));
    }

    fn take_the_last(&self) -> Option<JoinHandle<()>> {
        self.last.lock().expect("the writer").take()
    }
}

/// One that panicked is over too, and has removed its part.
fn wait_for(writer: Option<JoinHandle<()>>) {
    if let Some(writer) = writer {
        let _ = writer.join();
    }
}

/// What a file is written from: the document as it was when the file was
/// asked for, and what is written with it.
pub(super) struct Copied {
    pub(super) doc: Document,
    pub(super) state: ProjectState,
    pub(super) ceiling: u64,
}

/// A copy of the document on its way to a file, held by the thread that
/// writes it and by whoever may give it up.
#[derive(Clone)]
pub(super) struct Writing(Arc<OnItsWay>);

struct OnItsWay {
    /// The copy, until it is encoded or given up. Locked for as long as the
    /// thread that writes reads it.
    copy: Mutex<Option<Copied>>,
    given_up: AtomicBool,
}

impl Writing {
    pub(super) fn of(copied: Copied) -> Self {
        let copy = Mutex::new(Some(copied));
        Self(Arc::new(OnItsWay { copy, given_up: AtomicBool::new(false) }))
    }

    /// Nobody wants the file any more. The thread that writes it looks at
    /// this every megabyte and every painted brick, and once more before the
    /// file is put in its place; it lets the copy go and takes its part away.
    /// This waits for none of it.
    pub(super) fn give_up(&self) {
        self.0.given_up.store(true, Ordering::Release);
    }

    pub(super) fn given_up(&self) -> bool {
        self.0.given_up.load(Ordering::Acquire)
    }

    /// Let the copy go, waiting until the thread that writes has left it:
    /// after this nothing shares the document's bricks on this write's
    /// account. For one given up, or the wait is for all of the encoding.
    pub(super) fn let_go(&self) {
        debug_assert!(self.given_up(), "waiting for a write nobody gave up");
        drop(self.0.copy.lock().unwrap_or_else(PoisonError::into_inner).take());
    }

    /// Whether the copy still shares the document's bricks: it waits for the
    /// thread that writes, or that thread reads it. Waits for neither, and
    /// once it is false it stays so.
    pub(super) fn holds_a_copy(&self) -> bool {
        match self.0.copy.try_lock() {
            Ok(copy) => copy.is_some(),
            Err(TryLockError::WouldBlock) => true,
            Err(TryLockError::Poisoned(copy)) => copy.into_inner().is_some(),
        }
    }

    /// Write the document to `part`, read it back against the outline of what
    /// it was meant to be, and put it in place of its file: whole or not at
    /// all. The copy is let go as soon as it is encoded, before the disk is
    /// waited for.
    pub(super) fn write(&self, part: Result<Replacement, Unsaved>) -> Result<(), Unsaved> {
        self.write_checked(part?, |out| self.encode(out))
    }

    /// [`Self::write`] with the encoding for a parameter, so that a test can
    /// give it one that goes wrong.
    pub(super) fn write_checked(
        &self,
        mut part: Replacement,
        encode: impl FnOnce(&mut dyn Write) -> Result<Outline, Unsaved>,
    ) -> Result<(), Unsaved> {
        let mut out = BufWriter::new(SyncedAsItGoes { part: &mut part, unsynced: 0 });
        let meant = encode(&mut out)?;
        out.flush().map_err(Unsaved::written)?;
        drop(out);
        part.rewind().map_err(Unsaved::written)?;
        reads_back_as(&mut BufReader::new(&mut part), &meant).map_err(Unsaved::Written)?;
        if self.given_up() {
            return Err(Unsaved::GivenUp);
        }
        part.finish().map_err(Unsaved::Replaced)
    }

    pub(super) fn encode(&self, mut out: &mut dyn Write) -> Result<Outline, Unsaved> {
        let mut held = self.0.copy.lock().unwrap_or_else(PoisonError::into_inner);
        // Dropped before the lock, so that who takes the lock finds it gone.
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
struct SyncedAsItGoes<'a> {
    part: &'a mut Replacement,
    unsynced: usize,
}

impl Write for SyncedAsItGoes<'_> {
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
    use crate::app::test_support::waited_for;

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

    /// Letting a copy go waits until the thread that encodes it has left it,
    /// and one taken before that thread began is not written.
    #[test]
    fn letting_the_copy_go_waits_for_the_thread_that_reads_it() {
        /// Says that it was come to, and goes on once `writing` is given up
        /// and some time after, which is when it is last seen reading.
        struct Slow {
            writing: Writing,
            come_to: std::sync::mpsc::Sender<()>,
            left: Arc<AtomicBool>,
        }
        impl Write for Slow {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                let _ = self.come_to.send(());
                while !self.writing.given_up() {
                    std::thread::yield_now();
                }
                // Long enough that one that did not wait would be seen.
                std::thread::sleep(std::time::Duration::from_millis(20));
                self.left.store(true, Ordering::Release);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        let writing = Writing::of(copied());
        let left = Arc::new(AtomicBool::new(false));
        let (come_to, came) = channel();
        let mut slow = Slow { writing: writing.clone(), come_to, left: Arc::clone(&left) };
        let encoding = writing.clone();
        let thread = std::thread::spawn(move || encoding.encode(&mut slow).map(|_| ()));
        waited_for("the first bytes", move || came.recv()).unwrap();
        assert!(writing.holds_a_copy(), "it is being read, and counts as let go");
        writing.give_up();
        writing.let_go();
        assert!(left.load(Ordering::Acquire), "the copy was still being read");
        assert!(matches!(thread.join().unwrap(), Err(Unsaved::GivenUp)));

        let early = Writing::of(copied());
        early.give_up();
        early.let_go();
        assert!(!early.holds_a_copy(), "nobody had begun with it, and it was kept");
    }
}
