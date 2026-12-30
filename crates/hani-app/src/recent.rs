// SPDX-License-Identifier: AGPL-3.0-only

//! The list of recently opened sculpts.
//!
//! Deliberately the same shape as [`crate::spacemouse::Config`]: a flat text
//! file in [`crate::paths::config_file`]'s directory, hand parsed, where
//! anything missing or unreadable falls back to a working default rather than
//! being an error. A recent files list is a convenience, and no convenience may
//! stop the application starting or interrupt what the user was doing.

use std::path::{Path, PathBuf};

/// How many entries to keep.
///
/// Long enough to span a few sessions, short enough that the File menu does not
/// become a scrolling list of its own.
const CAPACITY: usize = 10;

/// Sculpts opened or saved recently, most recent first.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Recent {
    paths: Vec<PathBuf>,
    /// The file this was read from and will be written back to.
    ///
    /// Carried rather than recomputed so a test can point an instance at a
    /// temporary directory. Without it every test run would rewrite the real
    /// `~/.config/hanisculpt/recent`, which is someone's actual list.
    file: Option<PathBuf>,
    /// The files among them that this build refused to read since it was
    /// started, and why. Not kept: the next build may read them.
    refused: Vec<(PathBuf, String)>,
}

impl Recent {
    /// Where the list lives in `places`, beside the puck's settings.
    pub fn path(places: &crate::paths::Places) -> Option<PathBuf> {
        places.config_file("recent")
    }

    /// Read the list from where it lives in `places`. A missing or
    /// unreadable file is an empty list, never an error.
    pub fn load(places: &crate::paths::Places) -> Recent {
        Recent::load_from(Self::path(places))
    }

    /// Read the list from a given file, for tests and for anything that must
    /// not touch the user's own.
    pub fn load_from(file: Option<PathBuf>) -> Recent {
        let Some(file) = file else {
            return Recent::default();
        };
        let Ok(text) = std::fs::read_to_string(&file) else {
            return Recent { file: Some(file), ..Recent::default() };
        };
        let mut recent = Recent::parse(&text);
        recent.file = Some(file);
        recent
    }

    /// One path per line. Blank lines and anything that is not an absolute path
    /// are dropped rather than rejected, so a hand edited or truncated file
    /// still yields whatever of it was good.
    fn parse(text: &str) -> Recent {
        let mut paths: Vec<PathBuf> = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let candidate = PathBuf::from(line);
            if candidate.is_absolute() && !paths.contains(&candidate) {
                paths.push(candidate);
            }
        }
        paths.truncate(CAPACITY);
        Recent { paths, ..Recent::default() }
    }

    /// Write the list out, complaining to the log and nowhere else if it fails.
    ///
    /// Never touches `status`: the user is reading that line for the save or
    /// open they just asked for, and a bookkeeping failure has no business
    /// taking it over.
    pub fn save(&self) {
        if let Err(error) = self.written() {
            log::warn!("could not write {error}");
        }
    }

    fn written(&self) -> Result<(), String> {
        let Some(path) = self.file.as_ref() else {
            return Ok(());
        };
        let body: String = self.paths.iter().map(|path| format!("{}\n", path.display())).collect();
        crate::files::write_replacing(path, body.as_bytes())
    }

    /// Put `path` at the front, and persist.
    ///
    /// Absolute paths only: a relative one would resolve against whatever
    /// directory the application happened to be started from, which is not
    /// stable across sessions and is exactly when a recent list is read.
    pub fn record(&mut self, path: &Path) {
        let Ok(absolute) = std::path::absolute(path) else {
            return;
        };
        self.refused.retain(|(refused, _)| *refused != absolute);
        self.paths.retain(|existing| existing != &absolute);
        self.paths.insert(0, absolute);
        self.paths.truncate(CAPACITY);
        self.save();
    }

    /// Drop one entry, for a file that has since gone away.
    pub fn forget(&mut self, path: &Path) {
        if let Err(error) = self.take_off(path) {
            log::warn!("could not write {error}");
        }
    }

    /// [`Recent::forget`], asked for by the user, who is told if it is not
    /// kept.
    pub fn take_off(&mut self, path: &Path) -> Result<(), String> {
        self.paths.retain(|existing| existing != path);
        self.refused.retain(|(refused, _)| refused != path);
        self.written()
    }

    /// This build cannot read the file at `path`, for the reason `why`. Its
    /// entry stands, since the file does and another build may read it.
    pub fn refused(&mut self, path: &Path, why: String) {
        self.refused.retain(|(refused, _)| refused != path);
        self.refused.push((path.to_path_buf(), why));
    }

    /// Why the file at `path` cannot be opened, if this build refused it.
    pub fn refusal(&self, path: &Path) -> Option<&str> {
        self.refused.iter().find(|(refused, _)| refused == path).map(|(_, why)| why.as_str())
    }

    /// Forget every entry, and persist; why not, if it is not kept.
    pub fn clear(&mut self) -> Result<(), String> {
        self.paths.clear();
        self.refused.clear();
        self.written()
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // A recorded path must be absolute or the list drops it, and what counts as
    // absolute differs per platform -- see `paths::absolute`.
    use crate::paths::absolute;

    #[test]
    fn recording_puts_the_newest_first_and_removes_the_duplicate() {
        let mut recent = Recent::load_from(None);
        recent.record(&absolute("a.hani"));
        recent.record(&absolute("b.hani"));
        recent.record(&absolute("a.hani"));

        assert_eq!(
            recent.paths(),
            [absolute("a.hani"), absolute("b.hani")],
            "reopening a file should move it to the top rather than list it twice"
        );
    }

    #[test]
    fn a_recorded_file_can_be_forgotten_when_it_goes_away() {
        let mut recent = Recent::load_from(None);
        recent.record(&absolute("gone.hani"));
        recent.forget(&absolute("gone.hani"));
        assert!(recent.is_empty());
    }

    #[test]
    fn the_list_is_capped() {
        let text: String = (0..40)
            .map(|index| format!("{}\n", absolute(&format!("sculpt{index}.hani")).display()))
            .collect();
        let recent = Recent::parse(&text);
        assert_eq!(recent.paths().len(), CAPACITY);
        assert_eq!(recent.paths()[0], absolute("sculpt0.hani"));
    }

    #[test]
    fn garbage_parses_to_whatever_of_it_was_good() {
        let good = absolute("good.hani");
        let text = format!("\n\nnot/absolute\n{0}\n   \n{0}\n", good.display());
        let recent = Recent::parse(&text);
        assert_eq!(
            recent.paths(),
            [good],
            "a relative path, a blank line and a duplicate should all be dropped"
        );
    }

    #[test]
    fn an_empty_file_is_an_empty_list_rather_than_an_error() {
        assert!(Recent::parse("").is_empty());
    }

    #[test]
    fn a_round_trip_through_a_real_file_survives() {
        let directory = hani_core::testing::Scratch::new("recent");
        let file = directory.join("recent");

        let mut written = Recent::load_from(Some(file.clone()));
        assert!(written.is_empty(), "a file that does not exist yet is an empty list");
        written.record(&absolute("one.hani"));
        written.record(&absolute("two.hani"));

        let read = Recent::load_from(Some(file.clone()));
        assert_eq!(
            read.paths(),
            [absolute("two.hani"), absolute("one.hani")],
            "the most recently recorded should come back first"
        );

        // And recording one it already has moves it up rather than repeating it.
        let mut again = read;
        again.record(&absolute("one.hani"));
        assert_eq!(
            Recent::load_from(Some(file)).paths(),
            [absolute("one.hani"), absolute("two.hani")]
        );
    }

    /// A list that cannot be written leaves the one kept whole, and nothing
    /// beside it (issue 477).
    #[test]
    fn a_list_that_cannot_be_written_leaves_the_kept_one_whole() {
        let directory = crate::paths::test_root().join("recent-fails");
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join("recent");
        let mut recent = Recent::load_from(Some(file.clone()));
        recent.record(&absolute("one.hani"));
        let kept = std::fs::read(&file).unwrap();

        let blocked = crate::files::InTheWay::of(&file);
        recent.record(&absolute("two.hani"));
        assert_eq!(std::fs::read(&file).unwrap(), kept, "a failed write changed the list kept");
        drop(blocked);
        assert_eq!(crate::files::parts_in(&directory), Vec::<String>::new());
        std::fs::remove_dir_all(&directory).ok();
    }

    /// A list with nowhere to write must not panic or invent a location. This
    /// is what stops a test run touching the real file.
    #[test]
    fn a_list_with_no_file_silently_does_not_persist() {
        let mut orphan = Recent::load_from(None);
        orphan.record(&absolute("somewhere.hani"));
        assert_eq!(orphan.paths(), [absolute("somewhere.hani")], "it still tracks in memory");
        orphan.save();
    }

    /// A refusal goes with its row: a file opened, forgotten, or cleared away
    /// with the rest is not greyed if it comes back.
    #[test]
    fn a_refusal_goes_with_its_row() {
        let (gone, other) = (&absolute("gone.hani"), &absolute("other.hani"));
        for (how, go) in [
            ("record", (|recent: &mut Recent, path| recent.record(path)) as fn(&mut Recent, &Path)),
            ("forget", |recent, path| recent.forget(path)),
        ] {
            let mut recent = Recent::default();
            for path in [gone, other] {
                recent.record(path);
                recent.refused(path, "damaged".to_string());
            }
            go(&mut recent, gone);
            assert_eq!(recent.refusal(gone), None, "{how}");
            assert_eq!(recent.refusal(other), Some("damaged"), "{how} took another's");
            let _ = recent.clear();
            assert_eq!(recent.refusal(other), None, "clear after {how}");
        }
    }
}
