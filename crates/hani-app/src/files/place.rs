// SPDX-License-Identifier: AGPL-3.0-only

//! Which file on the disk a path is, for whoever must know whether two paths
//! are the same one: a save that is not to land over a later one, and a file
//! opened that a save has still to reach (`app/saving.rs`, issue 747).
//!
//! `/home` and `/var/home` are one folder on some systems, and a person's own
//! links make others. So a path is taken to its folder's one true name
//! ([`Place::find`]): the links at the path itself followed, as
//! [`super::Replacement`] follows them, and then its folder canonical. The
//! file itself need not be there.
//!
//! Finding that out asks the disk, and a disk that does not answer holds
//! whoever asks. So a place is found once, by a thread that may be held, and
//! until it is, or where it cannot be, two paths may be the same file if their
//! names are ([`Place::may_be`]). The answer is for waiting on, which is the
//! safe side to be wrong on.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// A path as it was asked for, and once it is found the file it is.
#[derive(Debug)]
pub struct Place {
    asked: PathBuf,
    /// The folder's own name and the file's in it, or nothing where the disk
    /// would not say.
    found: OnceLock<Option<PathBuf>>,
}

impl Place {
    pub fn of(path: &Path) -> Arc<Self> {
        Arc::new(Self { asked: path.to_path_buf(), found: OnceLock::new() })
    }

    /// The path as it was asked for.
    pub fn asked(&self) -> &Path {
        &self.asked
    }

    /// Find the file, for as long as the disk takes.
    pub fn find(&self) {
        self.found.get_or_init(|| whole(&self.asked));
    }

    /// Have the file found, and wait for that no longer than `most`: for the
    /// thread that draws. It is still found if the disk answers later.
    pub fn find_within(self: &Arc<Self>, most: Duration) {
        if self.found.get().is_some() {
            return;
        }
        let place = Arc::clone(self);
        let (say, said) = channel();
        let finds = std::thread::Builder::new().name("place".to_string()).spawn(move || {
            place.find();
            let _ = say.send(());
        });
        match finds {
            // Out of time is no error: the names decide.
            Ok(_) => drop(said.recv_timeout(most)),
            Err(error) => log::warn!("could not start a thread to find a file: {error}"),
        }
    }

    /// Whether the two may be one file. They are where both are found and are
    /// the same. Where either is not found they may be, if they have a name in
    /// common. Case does not count: on macOS and Windows it makes no other
    /// file.
    pub fn may_be(&self, other: &Self) -> bool {
        let same = |a: Option<&OsStr>, b: Option<&OsStr>| match (a, b) {
            (Some(a), Some(b)) => {
                a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
            }
            _ => false,
        };
        let found = |place: &'_ Self| place.found.get().cloned().flatten();
        let (here, there) = (found(self), found(other));
        if let (Some(here), Some(there)) = (&here, &there) {
            return here.parent() == there.parent() && same(here.file_name(), there.file_name());
        }
        let names = |place: &Self, found: Option<PathBuf>| {
            [Some(place.asked.clone()), found].map(|path| path?.file_name().map(OsStr::to_owned))
        };
        let there = names(other, there);
        names(self, here)
            .iter()
            .any(|name| there.iter().any(|other| same(name.as_deref(), other.as_deref())))
    }
}

/// `path` with its own links followed, in the canonical name of its folder.
#[cfg(not(target_arch = "wasm32"))]
fn whole(path: &Path) -> Option<PathBuf> {
    let file = super::replacing::followed(path).ok()?;
    let folder = match file.parent()? {
        here if here.as_os_str().is_empty() => Path::new("."),
        folder => folder,
    };
    Some(folder.canonicalize().ok()?.join(file.file_name()?))
}

/// A browser has files by name alone.
#[cfg(target_arch = "wasm32")]
fn whole(path: &Path) -> Option<PathBuf> {
    Some(path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hani_core::testing::Scratch;

    fn found(path: &Path) -> Arc<Place> {
        let place = Place::of(path);
        place.find();
        place
    }

    /// Found, a file is the same by any spelling and by any link, and another
    /// of its name elsewhere is not it. None of them need be there.
    #[cfg(unix)]
    #[test]
    fn a_file_is_the_same_by_every_road_to_it() {
        use std::os::unix::fs::symlink;
        let folder = Scratch::new("place-roads");
        let (real, elsewhere) = (folder.join("real"), folder.join("elsewhere"));
        std::fs::create_dir_all(&real).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        symlink(&real, folder.join("link")).unwrap();
        symlink(real.join("s.hani"), elsewhere.join("other-name.hani")).unwrap();
        let file = found(&real.join("s.hani"));
        for same in ["link/s.hani", "elsewhere/../real/s.hani", "elsewhere/other-name.hani"] {
            assert!(file.may_be(&found(&folder.join(same))), "{same}");
            assert!(found(&folder.join(same)).may_be(&file), "{same}");
        }
        for other in ["elsewhere/s.hani", "real/t.hani"] {
            assert!(!file.may_be(&found(&folder.join(other))), "{other}");
        }
    }

    /// Not found, for a disk that has not answered or a folder that is not
    /// there, a file may be any of its name, and is none of another.
    #[test]
    fn a_file_not_found_may_be_any_of_its_name() {
        let folder = Scratch::new("place-not-found");
        let file = found(&folder.join("s.hani"));
        for unfound in [Place::of(Path::new("/there/S.hani")), found(&folder.join("no/s.hani"))] {
            assert!(file.may_be(&unfound) && unfound.may_be(&file), "{unfound:?}");
            assert!(!found(&folder.join("t.hani")).may_be(&unfound), "{unfound:?}");
        }
    }
}
