// SPDX-License-Identifier: AGPL-3.0-only

//! Taking in what the folders used before hold: `brush-pictures` and
//! `maps` of the data directory.
//!
//! Each was a folder of files named by what they were called, and a brush
//! file names a picture (`stamp:<name>`, `tip:<name>`) or a map
//! (`map:<name>`) by its file's name without the extension. So each file
//! is taken in under that name, and two files of the same bytes are one
//! item that both names find.
//!
//! **Nothing of the user's is moved or deleted.** The folders are left as
//! they are and only read. A note is kept, `taken-in.conf`, of each file
//! taken in: its size, when it was last changed, and the item it became.
//! A file the note has, unchanged, is not read again, so the next start
//! costs a look at each file's size and nothing more; a file that is new,
//! or changed, is taken in then, so a brush somebody was handed with its
//! picture, put in the old folder the old way, still finds it.
//!
//! **Which file a name meant** is decided as the stores decided it: of
//! `Brick.png` and `Brick.jpg`, the PNG, which is the one a brush naming
//! `Brick` was given; for a map, `<name>.exr` exactly. A file whose name no
//! brush could have found it by (`Rivet.png`, the name of a picture that
//! comes with the application; one beaten to its name) is passed over, and
//! the note says so with a `-`.
//!
//! **It is safe to run twice and to be interrupted.** Taking in what the
//! library has is nothing; the index is written once at the end, then the
//! note. Stopped half way, the files kept so far are found by their names
//! and kept as they are the next time, which takes in again whatever the
//! note does not say was taken.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::{Kind, Library, Source, refused};
use crate::app::MapName;
use crate::files::write_replacing;
use crate::sha256::{self, Hash};

/// The note's file, in the library's directory.
const NOTE: &str = "taken-in.conf";

/// The note's format.
const NOTE_FORMAT: u32 = 1;

/// A folder used before, and how its files were named.
#[derive(Debug, Clone)]
pub struct OldFolder {
    pub path: PathBuf,
    /// What it was called in the data directory: the note's key for it.
    pub key: &'static str,
    pub kind: Kind,
    /// What a file of it may be called after its name, in the order the
    /// store looked for one.
    pub extensions: &'static [&'static str],
    /// The biggest file the store would read, in bytes.
    pub most: u64,
}

impl OldFolder {
    /// The pictures, as `app/brush_pictures.rs` kept them before.
    pub fn pictures(path: PathBuf) -> Self {
        Self {
            path,
            key: "brush-pictures",
            kind: Kind::Height,
            extensions: &["png", "jpg", "jpeg"],
            most: 64 * 1024 * 1024,
        }
    }

    /// The maps, as `app/maps.rs` kept them before.
    pub fn maps(path: PathBuf) -> Self {
        Self {
            path,
            key: "maps",
            kind: Kind::Vector,
            extensions: &["exr"],
            most: 512 * 1024 * 1024,
        }
    }

    /// Both, where they were in the data directory.
    pub fn in_the_data_directory() -> Vec<Self> {
        let at = |name: &str| crate::paths::data_file(name);
        [at("brush-pictures").map(Self::pictures), at("maps").map(Self::maps)]
            .into_iter()
            .flatten()
            .collect()
    }

    /// The files in it that are of its kind, and what each would be
    /// called. Nothing when it is not there.
    fn files(&self) -> Vec<OldFile> {
        let Ok(entries) = std::fs::read_dir(&self.path) else {
            return Vec::new();
        };
        let mut files: Vec<OldFile> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                let file_name = entry.file_name().to_str()?.to_string();
                let extension = path.extension()?.to_str()?.to_ascii_lowercase();
                if !self.extensions.contains(&extension.as_str())
                    || file_name.contains(['\n', '\r'])
                {
                    return None;
                }
                let data = entry.metadata().ok().filter(std::fs::Metadata::is_file)?;
                let name = MapName::new(&path.file_stem()?.to_string_lossy());
                // The order the store looked for a name's file in, and
                // after them any other spelling of it.
                let rank = name
                    .and_then(|name| {
                        self.extensions
                            .iter()
                            .position(|known| file_name == format!("{}.{known}", name.as_str()))
                    })
                    .unwrap_or(self.extensions.len());
                Some(OldFile {
                    path,
                    file_name,
                    extension,
                    size: data.len(),
                    modified: modified(&data),
                    name,
                    rank,
                })
            })
            .collect();
        // In the order the picker listed them, so that of two files of
        // the same bytes the one listed first is the name it is listed
        // under now.
        files.sort_by_cached_key(|file| {
            let name = file.name.map(|name| name.as_str().to_lowercase());
            (name, file.rank, file.file_name.clone())
        });
        files
    }
}

/// When a file was last changed, in nanoseconds, or nought where the
/// system does not say.
fn modified(data: &std::fs::Metadata) -> u128 {
    data.modified()
        .ok()
        .and_then(|when| when.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos())
}

/// A file of a folder used before.
#[derive(Debug, Clone)]
struct OldFile {
    path: PathBuf,
    file_name: String,
    extension: String,
    size: u64,
    modified: u128,
    /// The name a brush found it by.
    name: Option<MapName>,
    /// Which of a name's files the store would have read first.
    rank: usize,
}

/// What the note says of one file.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    size: u64,
    modified: u128,
    /// The item it became; `None` for one passed over.
    hash: Option<Hash>,
}

/// The note of what has been taken in, by folder and file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Note {
    seen: HashMap<(String, String), Seen>,
}

impl Note {
    /// The note kept in the library's directory `root`, or an empty one.
    pub fn read_from(root: &Path) -> Self {
        std::fs::read_to_string(root.join(NOTE)).map(|text| Self::read(&text)).unwrap_or_default()
    }

    fn read(text: &str) -> Self {
        let mut seen = HashMap::new();
        for (key, value) in crate::paths::entries(text) {
            let mut fields = value.splitn(4, ' ');
            let (Some(size), Some(modified), Some(hash), Some(file)) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let (Ok(size), Ok(modified)) = (size.parse(), modified.parse()) else {
                continue;
            };
            let hash = Hash::from_hex(hash);
            seen.insert((key.to_string(), file.to_string()), Seen { size, modified, hash });
        }
        Self { seen }
    }

    fn text(&self) -> String {
        let mut text = String::from(
            "# What HaniSculpt took into its library from the folders it kept\n\
             # pictures and maps in before, which are left as they were: each\n\
             # file's size, when it was changed, the item it became (- for one\n\
             # passed over) and its name. One not here, or changed, is taken in\n\
             # at the next start.\n",
        );
        text.push_str(&format!("format = {NOTE_FORMAT}\n"));
        let mut lines: Vec<_> = self.seen.iter().collect();
        lines.sort_by(|a, b| a.0.cmp(b.0));
        for ((folder, file), seen) in lines {
            let hash = seen.hash.map_or_else(|| "-".to_string(), |hash| hash.hex());
            text.push_str(&format!("{folder} = {} {} {hash} {file}\n", seen.size, seen.modified));
        }
        text
    }
}

/// What a move did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Moved {
    /// Files taken in, new items or new names of ones the library had.
    pub taken: usize,
    /// Files the note had, unchanged since.
    pub as_before: usize,
    /// Files no brush could have found, passed over.
    pub passed_over: usize,
}

impl Library {
    /// Take in what is new in the folders used before. See the top of
    /// this module.
    pub fn take_in_old(&mut self) -> Moved {
        let mut moved = Moved::default();
        if self.old.is_empty() || self.frozen.is_some() {
            return moved;
        }
        let folders = std::mem::take(&mut self.old);
        let (mut changed, mut noted) = (false, false);
        let mut gone = Vec::new();
        for folder in &folders {
            let files = folder.files();
            // The file each name meant, of every file there now: a new
            // file does not take a name from one the store would have read
            // first.
            let mut meant: HashMap<MapName, (usize, &str)> = HashMap::new();
            for file in &files {
                if let Some(name) = file.name {
                    let this = (file.rank, file.file_name.as_str());
                    meant.entry(name).and_modify(|best| *best = (*best).min(this)).or_insert(this);
                }
            }
            for file in &files {
                let key = (folder.key.to_string(), file.file_name.clone());
                if self
                    .note
                    .seen
                    .get(&key)
                    .is_some_and(|seen| seen.size == file.size && seen.modified == file.modified)
                {
                    moved.as_before += 1;
                    continue;
                }
                let found = file.name.filter(|name| {
                    refused(folder.kind, name.as_str()).is_none()
                        && file.size <= folder.most
                        && meant.get(name).is_some_and(|(_, best)| *best == file.file_name)
                });
                let hash = match found {
                    None => {
                        moved.passed_over += 1;
                        None
                    }
                    Some(name) => match self.take_in_old_file(folder, file, name) {
                        Ok((hash, left)) => {
                            gone.extend(left);
                            changed = true;
                            moved.taken += 1;
                            Some(hash)
                        }
                        // As a crash would: nothing more written.
                        Err(_) if interrupted() => {
                            self.old = folders;
                            return moved;
                        }
                        // Not noted, so tried again the next time.
                        Err(why) => {
                            log::warn!("library: {} not taken in: {why}", file.path.display());
                            continue;
                        }
                    },
                };
                self.note.seen.insert(key, Seen { size: file.size, modified: file.modified, hash });
                noted = true;
            }
            let present: HashSet<&str> = files.iter().map(|file| file.file_name.as_str()).collect();
            let before = self.note.seen.len();
            self.note
                .seen
                .retain(|(key, file), _| key != folder.key || present.contains(file.as_str()));
            noted |= self.note.seen.len() != before;
        }
        self.old = folders;
        if changed && let Err(why) = self.save() {
            log::warn!("library: the index could not be written: {why}");
            return moved;
        }
        self.forget_files(gone);
        if noted && let Some(root) = &self.root {
            let file = root.join(NOTE);
            if let Err(why) = write_replacing(&file, self.note.text().as_bytes()) {
                log::warn!("library: {why}");
            }
        }
        moved
    }

    /// One file of a folder used before, taken in under `name`.
    fn take_in_old_file(
        &mut self,
        folder: &OldFolder,
        file: &OldFile,
        name: MapName,
    ) -> Result<(Hash, Vec<super::Item>), String> {
        let hash = sha256::of_file(&file.path).map_err(|why| why.to_string())?;
        let (taken, gone) =
            self.keep(folder.kind, name, hash, &file.extension, Source::File(&file.path))?;
        Ok((taken.hash, gone))
    }

    /// Name the folders used before, as `open_at_start` does with the
    /// real ones.
    #[cfg(test)]
    pub(super) fn with_old(mut self, old: Vec<OldFolder>) -> Self {
        self.old = old;
        self
    }
}

/// Copy `from` to `to`, hashing it on the way: the hash of what was
/// written, whatever the file was when it was hashed before.
pub(super) fn copy_hashing(from: &Path, to: &Path) -> Result<Hash, String> {
    use std::io::{Read, Write};
    let mut source = std::fs::File::open(from).map_err(|why| why.to_string())?;
    let mut target = std::fs::File::create(to).map_err(|why| why.to_string())?;
    let mut hashing = sha256::Hashing::new();
    let mut buffer = vec![0; 256 * 1024];
    loop {
        let read = match source.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(why) if why.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(why) => return Err(why.to_string()),
        };
        hashing.update(&buffer[..read]);
        target.write_all(&buffer[..read]).map_err(|why| why.to_string())?;
    }
    target.flush().map_err(|why| why.to_string())?;
    Ok(hashing.finish())
}

#[cfg(test)]
thread_local! {
    /// How many more items' files may be written on this thread before the
    /// write fails as a crash would stop it. `None`: as many as there are.
    static WRITES_LEFT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    static INTERRUPTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Stop the next write but `writes`, on this thread, as a crash would.
#[cfg(test)]
pub(super) fn interrupt_after(writes: Option<usize>) {
    WRITES_LEFT.set(writes);
    INTERRUPTED.set(false);
}

/// Before an item's file is written: whether the test has said to stop
/// here.
pub(super) fn interruption() -> Result<(), String> {
    #[cfg(test)]
    if let Some(left) = WRITES_LEFT.get() {
        if left == 0 {
            INTERRUPTED.set(true);
            return Err("interrupted".to_string());
        }
        WRITES_LEFT.set(Some(left - 1));
    }
    Ok(())
}

fn interrupted() -> bool {
    #[cfg(test)]
    let interrupted = INTERRUPTED.get();
    #[cfg(not(test))]
    let interrupted = false;
    interrupted
}
