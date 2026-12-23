// SPDX-License-Identifier: AGPL-3.0-only

//! A project written in the background: the one door the crash net
//! (`app/autosave.rs`) and a save (`app/saving.rs`) both go through
//! (issue 518).
//!
//! What the two share is here: one thread at a time that writes a project
//! ([`Writer`]), and what it does with the file ([`write_checked`]): a part
//! beside it by the one safe writer (`files/replacing.rs`), read back, synced
//! and renamed over it. Where they differ is only in where the bytes come
//! from. An autosave is handed pieces the drawing thread makes between two
//! frames, and is given up when the document is wanted. A save is of a copy,
//! and is never given up.

use std::fmt::Display;
use std::io::{BufReader, BufWriter, Read, Seek, Write};
use std::sync::Mutex;
use std::sync::mpsc::channel;
use std::thread::JoinHandle;

use hani_core::project::Outline;

use crate::files::Replacement;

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
    /// Two never run at one time, and the caller waits for neither.
    pub(super) fn start<Write: FnOnce() + Send + 'static>(
        &self,
        name: &str,
        write: Write,
    ) -> std::io::Result<()> {
        // What it is to do is handed over once there is a thread to do it, so
        // that one that cannot start leaves the write before it here, still
        // to be waited for.
        let (hand, handed) = channel::<(Option<JoinHandle<()>>, Write)>();
        let writer = std::thread::Builder::new().name(name.to_string()).spawn(move || {
            if let Ok((before, write)) = handed.recv() {
                wait_for(before);
                write();
            }
        })?;
        let before = self.last.lock().expect("the writer").replace(writer);
        let _ = hand.send((before, write));
        Ok(())
    }

    /// Wait until no thread is writing. For the moments a file is about to be
    /// read or removed, so that a write just ending does not land after.
    pub(super) fn settle(&self) {
        let last = self.last.lock().expect("the writer").take();
        wait_for(last);
    }
}

/// One that panicked is over too, and has removed its part.
fn wait_for(writer: Option<JoinHandle<()>>) {
    if let Some(writer) = writer {
        let _ = writer.join();
    }
}

/// Write a project to `part` with `write`, read it back against the outline
/// of the document it was meant to be, and put it in place of its file.
pub(super) fn write_checked(
    mut part: Replacement,
    meant: &Outline,
    write: impl FnOnce(&mut BufWriter<&mut Replacement>) -> Result<(), Unsaved>,
) -> Result<(), Unsaved> {
    let mut out = BufWriter::new(&mut part);
    write(&mut out)?;
    out.flush().map_err(Unsaved::written)?;
    drop(out);
    part.rewind().map_err(Unsaved::written)?;
    reads_back_as(&mut BufReader::new(&mut part), meant).map_err(Unsaved::Written)?;
    part.finish().map_err(Unsaved::Replaced)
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
    use std::sync::Arc;

    /// Writes are done in the order they were begun, each when the one before
    /// it is over, one that panicked too, and settling waits for them all.
    #[test]
    fn writes_go_one_at_a_time_in_the_order_they_were_begun() {
        let writer = Writer::default();
        let (let_go, held) = channel::<()>();
        let done = Arc::new(Mutex::new(Vec::new()));
        writer
            .start("held back", move || {
                let _ = held.recv();
            })
            .unwrap();
        for write in 0..5 {
            let done = Arc::clone(&done);
            let begun = writer.start("a write", move || {
                done.lock().unwrap().push(write);
                // Not under the lock, which would poison it.
                assert_ne!(write, 2, "one that panics is over too");
            });
            begun.unwrap();
        }
        assert!(done.lock().unwrap().is_empty(), "a write began beside the one before it");
        drop(let_go);
        writer.settle();
        assert_eq!(*done.lock().unwrap(), [0, 1, 2, 3, 4]);
    }
}
