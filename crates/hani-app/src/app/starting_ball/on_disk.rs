// SPDX-License-Identifier: AGPL-3.0-only

//! The starting ball's meshes kept in a file beside the test binary, which
//! one process of a run makes and every other reads (issue 840).
//!
//! **Never stale.** The meshes are what the code in the binary makes of a
//! ball whose size is in that code too, so the file is stamped with the
//! binary ([`this_build`]): its path, its length and when it was written,
//! one look at its entry and no reading of it. A file with another stamp is
//! made again. Hashing the binary was measured and dropped: 1.0 s of
//! processor time for its 750 MB, where meshing the ball costs a test about
//! 0.045.
//!
//! **One process makes it.** A process reads under a share of a lock beside
//! the file ([`crate::files::Lock`]). One that finds the file missing or
//! stale lets its share go and waits for the whole lock, then looks again,
//! for another may have made it meanwhile; only then does it mesh, and it
//! writes the file whole and renames it into place
//! ([`crate::files::write_replacing`]) before it lets go. So the processes
//! that start beside it wait for it once, and none reads half a file.
//!
//! **Where it cannot be kept, it is made.** A folder that takes no locks or
//! no file, or a binary that cannot be found: the process meshes the ball
//! itself, as every process did before.

use std::ffi::OsString;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use hani_core::NodeId;
use hani_core::mesh::MeshedAhead;
use hani_core::testing::{meshes_read, meshes_written};

use crate::files::{Lock, write_replacing};

/// Where this binary's starting ball is kept, and what it is stamped with;
/// `None` if the binary cannot be found or looked at.
pub(super) fn this_build() -> Option<(PathBuf, Vec<u8>)> {
    let binary = std::env::current_exe().ok()?;
    let entry = std::fs::metadata(&binary).ok()?;
    let written = entry.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos();
    let mut stamp = binary.as_os_str().as_encoded_bytes().to_vec();
    stamp.push(0);
    stamp.extend_from_slice(&entry.len().to_le_bytes());
    stamp.extend_from_slice(&written.to_le_bytes());
    Some((beside(&binary, "starting-ball"), stamp))
}

/// The meshes kept at `path` for `stamp`, each for `body`; or, if there are
/// none, made by `mesh` in this process and kept there for the others.
pub(super) fn read_or_made(
    path: &Path,
    stamp: &[u8],
    body: NodeId,
    mesh: impl FnOnce() -> MeshedAhead,
) -> MeshedAhead {
    let lock = beside(path, "lock");
    let Ok(share) = Lock::wait_shared(&lock) else {
        return mesh();
    };
    if let Some(kept) = read(path, stamp, body) {
        return kept;
    }
    drop(share);
    let Ok(whole) = Lock::wait(&lock) else {
        return mesh();
    };
    if let Some(kept) = read(path, stamp, body) {
        return kept;
    }
    let made = mesh();
    let mut bytes = (stamp.len() as u64).to_le_bytes().to_vec();
    bytes.extend_from_slice(stamp);
    bytes.extend_from_slice(&meshes_written(&made));
    if let Err(why) = write_replacing(path, &bytes) {
        log::warn!("the starting ball's meshes were not kept: {why}");
    }
    drop(whole);
    made
}

/// The meshes at `path` if they were kept for `stamp`, each for `body`.
fn read(path: &Path, stamp: &[u8], body: NodeId) -> Option<MeshedAhead> {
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
    meshes_read(file, left, body)
}

/// `path` with `.{what}` after its whole name.
fn beside(path: &Path, what: &str) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(".");
    name.push(what);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use glam::Vec3;
    use hani_core::Volume;
    use hani_core::progress::Progress;

    use super::*;

    /// A small ball, meshed, as a start of a test would mesh its own.
    fn meshed() -> MeshedAhead {
        let mut ball = Volume::new(0.5);
        ball.seed_sphere(Vec3::ZERO, 6.0);
        ball.mark_everything_dirty();
        MeshedAhead::of(&mut [(NodeId(0), &mut ball)], false, Progress::default().whole())
            .expect("nobody stops it")
    }

    /// A file of its own for each test, which under `cargo test` share a
    /// process and its folder.
    fn path(test: &str) -> PathBuf {
        crate::paths::test_root().join("kept").join(test)
    }

    /// The meshes made, and how many times they were.
    struct Making(AtomicUsize);

    impl Making {
        fn new() -> Self {
            Self(AtomicUsize::new(0))
        }

        fn mesh(&self) -> MeshedAhead {
            self.0.fetch_add(1, Ordering::SeqCst);
            meshed()
        }

        fn times(&self) -> usize {
            self.0.load(Ordering::SeqCst)
        }
    }

    /// Made once, the meshes are read after, as they were made and for the
    /// body asked for; another build makes them again, and is then read.
    #[test]
    fn meshes_made_once_are_read_after_until_another_build() {
        let (path, making) = (path("builds"), Making::new());
        let made = read_or_made(&path, b"one", NodeId(0), || making.mesh());
        let read = read_or_made(&path, b"one", NodeId(4), || making.mesh());
        assert_eq!(making.times(), 1, "the meshes were made again for the same build");
        assert_eq!(meshes_written(&read), meshes_written(&made));
        assert!(read.meshes.iter().all(|(body, _, _)| *body == NodeId(4)));

        read_or_made(&path, b"two", NodeId(0), || making.mesh());
        assert_eq!(making.times(), 2, "another build's meshes were read");
        read_or_made(&path, b"two", NodeId(0), || making.mesh());
        assert_eq!(making.times(), 2, "the new build's were made again");
    }

    /// A file that is not wholly kept meshes is made again, and none of it is
    /// read.
    #[test]
    fn a_file_that_is_not_kept_meshes_is_made_again() {
        let (path, making) = (path("spoilt"), Making::new());
        read_or_made(&path, b"one", NodeId(0), || making.mesh());
        let whole = std::fs::read(&path).expect("nothing was kept");
        for spoilt in [&whole[..whole.len() - 1], &whole[..3], b"not meshes at all"] {
            std::fs::write(&path, spoilt).expect("the file cannot be spoilt");
            let before = making.times();
            read_or_made(&path, b"one", NodeId(0), || making.mesh());
            assert_eq!(making.times(), before + 1, "{} bytes were read as meshes", spoilt.len());
        }
    }

    /// Of several asking at once for meshes not yet kept, one makes them and
    /// the others wait for it and read them.
    #[test]
    fn of_several_asking_at_once_one_makes_the_meshes() {
        let (path, making) = (path("at-once"), Making::new());
        let slow = || {
            // Long enough that the others have all asked while it is made.
            std::thread::sleep(Duration::from_millis(300));
            making.mesh()
        };
        let kept: Vec<Vec<u8>> = std::thread::scope(|scope| {
            let asking: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| meshes_written(&read_or_made(&path, b"one", NodeId(0), slow)))
                })
                .collect();
            asking.into_iter().map(|one| one.join().expect("one asking panicked")).collect()
        });
        assert_eq!(making.times(), 1, "the meshes were made by more than one");
        assert!(kept.windows(2).all(|two| two[0] == two[1]), "they were not all handed the same");
    }

    /// This build's stamp is the same each time it is asked for, and its file
    /// is beside the binary.
    #[test]
    fn this_build_is_stamped_the_same_each_time() {
        let (path, stamp) = this_build().expect("the binary cannot be looked at");
        assert_eq!(this_build(), Some((path.clone(), stamp)));
        let binary = std::env::current_exe().expect("no binary");
        assert_eq!(path.parent(), binary.parent());
    }
}
