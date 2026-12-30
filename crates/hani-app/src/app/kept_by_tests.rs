// SPDX-License-Identifier: AGPL-3.0-only

//! What the tests make once and keep in a file beside their binary: one
//! process of a run makes it and every other reads it, each test being a
//! process of its own. The starting ball's meshes (`starting_ball.rs`, issue
//! 840) and what the brushes that come with the application leave of the slabs
//! in their pictures (`swatch.rs`).
//!
//! **Never stale.** What is kept is what the code in the binary makes of
//! what is in that code too, so the file is stamped with the binary
//! ([`this_build`]): its path, its length and when it was written, one look
//! at its entry and no reading of it. A file with another stamp is made
//! again. Hashing the binary was measured and dropped: 1.0 s of processor
//! time for its 750 MB, where meshing the ball costs a test about 0.045.
//!
//! **One process makes it.** A process reads under a share of a lock beside
//! the file ([`crate::files::Lock`]). One that finds the file missing or
//! stale lets its share go and waits for the whole lock, then looks again,
//! for another may have made it meanwhile; only then does it make it, and it
//! writes the file whole and renames it into place
//! ([`crate::files::write_replacing`]) before it lets go. So the processes
//! that start beside it wait for it once, and none reads half a file.
//!
//! **Where it cannot be kept, it is made.** A folder that takes no locks or
//! no file, or a binary that cannot be found: each process makes its own.

use std::ffi::OsString;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::files::{Lock, write_replacing};

/// How a thing is kept: read from a file with so many bytes left in it,
/// `None` if they are not one, and written as the bytes that are.
pub(super) struct Keeping<R, W> {
    pub read: R,
    pub written: W,
}

impl<R, W> Keeping<R, W> {
    /// This build's `what`: read, or if there is none, made by `make` in this
    /// process and kept there for the others.
    pub fn of_this_build<T>(&self, what: &str, make: impl FnOnce() -> T) -> T
    where
        R: Fn(BufReader<File>, u64) -> Option<T>,
        W: Fn(&T) -> Vec<u8>,
    {
        match this_build(what) {
            Some((path, stamp)) => self.read_or_made(&path, &stamp, make),
            None => make(),
        }
    }

    /// What is kept at `path` for `stamp`, or made and kept there.
    fn read_or_made<T>(&self, path: &Path, stamp: &[u8], make: impl FnOnce() -> T) -> T
    where
        R: Fn(BufReader<File>, u64) -> Option<T>,
        W: Fn(&T) -> Vec<u8>,
    {
        let lock = beside(path, "lock");
        let kept = || {
            let (file, left) = kept_for(path, stamp)?;
            (self.read)(file, left)
        };
        let Ok(share) = Lock::wait_shared(&lock) else {
            return make();
        };
        if let Some(kept) = kept() {
            return kept;
        }
        drop(share);
        let Ok(whole) = Lock::wait(&lock) else {
            return make();
        };
        if let Some(kept) = kept() {
            return kept;
        }
        let made = make();
        let mut bytes = (stamp.len() as u64).to_le_bytes().to_vec();
        bytes.extend_from_slice(stamp);
        bytes.extend_from_slice(&(self.written)(&made));
        if let Err(why) = write_replacing(path, &bytes) {
            log::warn!("{} was not kept for the other tests: {why}", path.display());
        }
        drop(whole);
        made
    }
}

/// Where this binary's `what` is kept, and what it is stamped with; `None`
/// if the binary cannot be found or looked at.
fn this_build(what: &str) -> Option<(PathBuf, Vec<u8>)> {
    let binary = std::env::current_exe().ok()?;
    let entry = std::fs::metadata(&binary).ok()?;
    let written = entry.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos();
    let mut stamp = binary.as_os_str().as_encoded_bytes().to_vec();
    stamp.push(0);
    stamp.extend_from_slice(&entry.len().to_le_bytes());
    stamp.extend_from_slice(&written.to_le_bytes());
    Some((beside(&binary, what), stamp))
}

/// The file at `path` past its stamp and how many bytes are left in it, if
/// it was kept for `stamp`.
fn kept_for(path: &Path, stamp: &[u8]) -> Option<(BufReader<File>, u64)> {
    let mut file = BufReader::new(File::open(path).ok()?);
    let length = file.get_ref().metadata().ok()?.len();
    let mut held = [0; 8];
    file.read_exact(&mut held).ok()?;
    if u64::from_le_bytes(held) != stamp.len() as u64 {
        return None;
    }
    let mut kept_for = vec![0; stamp.len()];
    file.read_exact(&mut kept_for).ok()?;
    if kept_for != stamp {
        return None;
    }
    let left = length.checked_sub((held.len() + stamp.len()) as u64)?;
    Some((file, left))
}

/// `path` with `.{what}` after its whole name.
fn beside(path: &Path, what: &str) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(".");
    name.push(what);
    PathBuf::from(name)
}

mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;

    const THING: &[u8] = b"a thing kept";

    /// A file of its own for each test, which under `cargo test` share a
    /// process and its folder.
    fn path(test: &str) -> PathBuf {
        crate::paths::test_root().join("kept").join(test)
    }

    /// [`THING`] made for one of the tests, and how many times it was.
    struct Making(AtomicUsize);

    impl Making {
        fn new() -> Self {
            Self(AtomicUsize::new(0))
        }

        fn make(&self) -> Vec<u8> {
            self.0.fetch_add(1, Ordering::SeqCst);
            THING.to_vec()
        }

        fn times(&self) -> usize {
            self.0.load(Ordering::SeqCst)
        }
    }

    /// What `make` makes, kept at `path` for `stamp` and read if it is whole.
    fn asked(path: &Path, stamp: &[u8], make: impl FnOnce() -> Vec<u8>) -> Vec<u8> {
        let read = |mut file: BufReader<File>, left: u64| {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).ok()?;
            assert_eq!(bytes.len() as u64, left, "what is left was said wrong");
            (bytes == THING).then_some(bytes)
        };
        Keeping { read, written: Vec::clone }.read_or_made(path, stamp, make)
    }

    /// Made once, a thing is read after, as it was made; another build makes
    /// it again, and that is then read.
    #[test]
    fn a_thing_made_once_is_read_after_until_another_build() {
        let (path, making) = (path("builds"), Making::new());
        for (stamp, times) in [(b"one", 1), (b"one", 1), (b"two", 2), (b"two", 2), (b"one", 3)] {
            assert_eq!(asked(&path, stamp, || making.make()), THING);
            assert_eq!(making.times(), times, "asked for {stamp:?}");
        }
    }

    /// A file that is not wholly a thing kept is made again, and none of it
    /// is read.
    #[test]
    fn a_file_that_is_not_a_thing_kept_is_made_again() {
        let (path, making) = (path("spoilt"), Making::new());
        asked(&path, b"one", || making.make());
        let whole = std::fs::read(&path).expect("nothing was kept");
        for spoilt in [&whole[..whole.len() - 1], &whole[..3], b"not a thing kept at all"] {
            std::fs::write(&path, spoilt).expect("the file cannot be spoilt");
            let before = making.times();
            asked(&path, b"one", || making.make());
            assert_eq!(making.times(), before + 1, "{} bytes were read", spoilt.len());
        }
    }

    /// Of several asking at once for a thing not yet kept, one makes it and
    /// the others wait for it and read it.
    #[test]
    fn of_several_asking_at_once_one_makes_it() {
        let (path, making) = (path("at-once"), Making::new());
        let slow = || {
            // Long enough that the others have all asked while it is made.
            std::thread::sleep(Duration::from_millis(300));
            making.make()
        };
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| assert_eq!(asked(&path, b"one", slow), THING));
            }
        });
        assert_eq!(making.times(), 1, "it was made by more than one");
    }

    /// This build's stamp is the same each time it is asked for, and its
    /// files are beside the binary, one for each thing.
    #[test]
    fn this_build_is_stamped_the_same_each_time() {
        let (path, stamp) = this_build("one").expect("the binary cannot be looked at");
        assert_eq!(this_build("one"), Some((path.clone(), stamp)));
        assert_ne!(this_build("other").expect("as before").0, path);
        let binary = std::env::current_exe().expect("no binary");
        assert_eq!(path.parent(), binary.parent());
    }
}
