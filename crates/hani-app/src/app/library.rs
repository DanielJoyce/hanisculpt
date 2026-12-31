// SPDX-License-Identifier: AGPL-3.0-only

//! One library of the things brushes take: pictures, maps, and later
//! colour pictures and shapes. Issue 215, stage 1.
//!
//! Asked for by the maintainer on 2026-11-28: "We need a bitmap/vector
//! displacement/insert brush librar(ies) that is shared by all sorts of
//! brushes ( where it makes sense ). The current bitmaps become part of the
//! library. We could store hashes for easy de-duping."
//!
//! Before this each kind had a folder of its own (`brush-pictures`,
//! `maps`), each naming a thing by its file's name: the same picture taken
//! in twice was two files, and a name was a file.
//!
//! * **An item is its bytes.** Each is one file in `items`, called by the
//!   SHA-256 of its bytes ([`hash`]). Bytes the library already has, taken
//!   in again under any name, are the item they were: nothing more is
//!   kept but the name, and what was taken in says which item it is.
//! * **The index** says what each is called, and what kind of thing it
//!   is, as `key = value` lines a person can read and mend
//!   ([`index`]). The name is a label and can change; every name an item
//!   has had still finds it, so a brush that named it still does.
//! * **What comes with the application** (the six pictures, the three
//!   maps) is in the library too, under names that cannot be taken in,
//!   given, or taken away ([`built_in`]). It is worked out, not kept.
//! * **The folders used before** are taken in at the start, and left as
//!   they are ([`moving`]).
//! * **In a browser** there is no directory, and the library is held for
//!   the session: the bytes of what is taken in are held, as the two
//!   stores held what they read. The tests use one of those too, so that
//!   none of them reads or writes the user's own data directory: only
//!   [`open_at_start`], which `Hani::new` calls, opens the real one.
//!
//! On disk, under the data directory:
//!
//! ```text
//! library/
//!   index.conf         what each item is called and its kind
//!   taken-in.conf      which files of the folders used before were taken in
//!   items/
//!     9f86d081...0a08.png
//!     5ba93c9d...ae03.exr
//! ```
//!
//! A change re-reads the index before it writes it, so two windows of the
//! application open at once lose nothing of each other's but what they did
//! in the same moment. A file is written beside where it goes and renamed
//! into place, and an item's file is written before the index names it and
//! taken away after the index has stopped naming it: an interruption
//! leaves at most a file nothing names, which [`Library::open`] sweeps away
//! once it is an hour old.

mod doubts;
mod index;
mod moving;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use contracts::debug_ensures;
use hani_core::brush::alpha::BuiltIn;
use hani_core::solid::{BuiltInMap, Form};

pub use index::{Item, Kind};

use crate::app::MapName;
use crate::sha256::Hash;
use doubts::Doubts;
use index::Index;

/// The library's directory, under the data directory.
const DIRECTORY: &str = "library";

/// The index's file, in the library's directory.
const INDEX: &str = "index.conf";

/// The directory the items' files are in.
const ITEMS: &str = "items";

/// How old a file nothing names must be before it is swept away: long
/// enough that it is not one another window is half way through keeping.
/// The one writer's, so that a part and an item's file wait alike.
const STALE: std::time::Duration = crate::files::STALE;

/// What comes with the application, by kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltInItem {
    Picture(BuiltIn),
    Map(BuiltInMap),
    /// One of the five shapes an insert brush sets down. See
    /// `app/models.rs`.
    Shape(Form),
}

/// The item of `kind` that comes with the application called `name`, the
/// way a brush file says it: whatever its capitals.
pub fn built_in(kind: Kind, name: &str) -> Option<BuiltInItem> {
    let name = name.trim();
    match kind {
        Kind::Height => BuiltIn::ALL
            .into_iter()
            .find(|kind| kind.label().eq_ignore_ascii_case(name))
            .map(BuiltInItem::Picture),
        Kind::Vector => BuiltInMap::ALL
            .into_iter()
            .find(|kind| kind.label().eq_ignore_ascii_case(name))
            .map(BuiltInItem::Map),
        Kind::Shape => Form::ALL
            .into_iter()
            .find(|form| form.label().eq_ignore_ascii_case(name))
            .map(BuiltInItem::Shape),
        Kind::Colour => None,
    }
}

/// Why `name` may not be an item of `kind`'s, if it may not: it is the
/// name of one that comes with the application, or one a brush file means
/// something else by.
pub fn refused(kind: Kind, name: &str) -> Option<String> {
    let what = match kind {
        Kind::Height => "picture",
        Kind::Vector => "map",
        Kind::Colour => "colour picture",
        Kind::Shape => "shape",
    };
    let in_hand =
        kind == Kind::Height && name.trim().eq_ignore_ascii_case(super::brush_pictures::IN_HAND);
    (in_hand || built_in(kind, name).is_some())
        .then(|| format!("{} is the name of a {what} that comes with the application", name.trim()))
}

/// What was taken in: the item, and whether it is new.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taken {
    pub hash: Hash,
    /// The name it is listed under: the name it was taken in under, or,
    /// for bytes the library had already, the name it had.
    pub label: MapName,
    pub new: bool,
}

/// Where an item's bytes are.
#[derive(Debug, Clone)]
pub enum Where {
    File(PathBuf),
    Held(Arc<[u8]>),
}

impl Where {
    /// The bytes, read if they are in a file, whatever they are now: an item's
    /// are read by [`Located::bytes`].
    fn bytes(&self) -> Result<Arc<[u8]>, String> {
        match self {
            Where::Held(bytes) => Ok(bytes.clone()),
            Where::File(path) => std::fs::read(path)
                .map(Arc::from)
                .map_err(|why| format!("{}: {why}", path.display())),
        }
    }
}

/// An item found by a name: what it is, what it is listed under, and
/// where its bytes are.
#[derive(Debug, Clone)]
pub struct Located {
    pub hash: Hash,
    pub label: MapName,
    at: Where,
    doubts: Arc<Doubts>,
}

/// What an item is read for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    /// To be taken in hand: its file is hashed as it is read.
    InHand,
    /// For a picture of it: its file is hashed after, beside the window
    /// (`app/library/doubts.rs`).
    ByAView,
}

impl Located {
    /// Its bytes. A file that is not what was taken in, changed on the disk
    /// since, is refused as a missing one is: what is made of an item is kept
    /// under its hash, and would be another's.
    #[debug_ensures(ret.as_ref().is_err() || Hash::of(ret.as_ref().unwrap()) == self.hash)]
    pub fn bytes(&self) -> Result<Arc<[u8]>, String> {
        let bytes = self.at.bytes().and_then(|bytes| match &self.at {
            Where::File(path) if Hash::of(&bytes) != self.hash => {
                Err(format!("{}: changed on the disk since it was taken in", path.display()))
            }
            _ => Ok(bytes),
        });
        match &bytes {
            Ok(_) => self.doubts.settle(self.hash),
            Err(_) => self.refuse(),
        }
        bytes
    }

    /// Its bytes for what they are `wanted`. For a view they are those of the
    /// file as it is, unless it was refused.
    pub fn bytes_for(&self, wanted: Wanted) -> Result<Arc<[u8]>, String> {
        if wanted == Wanted::InHand {
            return self.bytes();
        }
        if self.doubts.is_refused(self.hash) {
            return Err(format!("{} was refused", self.label.as_str()));
        }
        let bytes = self.at.bytes().inspect_err(|_| self.refuse())?;
        if matches!(self.at, Where::File(_)) {
            self.doubts.hash_beside(self.hash, bytes.clone());
        }
        Ok(bytes)
    }

    /// Whether what is kept of it is not to be used for what it is `wanted`: it
    /// may be of a file that was changed.
    pub fn is_in_doubt(&self, wanted: Wanted) -> bool {
        match wanted {
            Wanted::InHand => self.doubts.is_any(self.hash),
            Wanted::ByAView => self.doubts.is_refused(self.hash),
        }
    }

    /// Its file cannot be used, and no view is to try it again.
    pub fn refuse(&self) {
        self.doubts.refuse(self.hash);
    }
}

/// Where an item's bytes come from as it is taken in.
#[derive(Debug, Clone, Copy)]
enum Source<'a> {
    Bytes(&'a [u8]),
    File(&'a Path),
}

/// The library: what is kept, where, and under which names.
pub struct Library {
    /// The directory it is kept in. `None`: held for the session.
    root: Option<PathBuf>,
    index: Index,
    /// The bytes of each item, in a library held for the session.
    held: HashMap<Hash, Arc<[u8]>>,
    /// Why nothing may be written, when something forbids it: an index
    /// that could not be read, or one a later build wrote.
    frozen: Option<String>,
    /// What has been taken in from the folders used before.
    note: moving::Note,
    /// The folders used before, taken in at the start and when brushes
    /// are read again. Only [`open_at_start`] names any.
    old: Vec<moving::OldFolder>,
    /// The items whose files may have been changed.
    doubts: Arc<Doubts>,
}

impl Library {
    /// A library held for the session, as in a browser.
    pub fn session() -> Self {
        Self {
            root: None,
            index: Index::default(),
            held: HashMap::new(),
            frozen: None,
            note: moving::Note::default(),
            old: Vec::new(),
            doubts: Arc::default(),
        }
    }

    /// The library kept in `root`, read, and swept of files nothing names.
    pub fn open(root: PathBuf) -> Self {
        let note = moving::Note::read_from(&root);
        let mut library = Self { root: Some(root), note, ..Self::session() };
        library.reload();
        library.sweep();
        library
    }

    fn items_directory(&self) -> Option<PathBuf> {
        Some(self.root.as_ref()?.join(ITEMS))
    }

    /// Read the index again from its file, as another window may have
    /// changed it.
    fn reload(&mut self) {
        let Some(root) = &self.root else {
            return;
        };
        let file = root.join(INDEX);
        self.frozen = None;
        self.index = match std::fs::read_to_string(&file) {
            Ok(text) => Index::read(&text),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => Index::default(),
            Err(why) => {
                log::warn!("the library's index could not be read: {}: {why}", file.display());
                self.frozen = Some(format!("the library's index could not be read: {why}"));
                Index::default()
            }
        };
        if self.index.format > index::FORMAT {
            self.frozen = Some(
                "the library was written by a later HaniSculpt; it is read, not changed".into(),
            );
        }
    }

    /// Write the index, beside its file and then over it.
    fn save(&self) -> Result<(), String> {
        let Some(root) = &self.root else {
            return Ok(());
        };
        crate::files::write_replacing(&root.join(INDEX), self.index.text().as_bytes())
    }

    fn writable(&self) -> Result<(), String> {
        self.frozen.clone().map_or(Ok(()), Err)
    }

    /// Take `bytes` in as an item of `kind` called `name`, its file to end
    /// in `extension`. Bytes the library already has are the item they
    /// were, and `name` finds it too. A name another item of the kind had
    /// is this one's now, as a file of that name replaced was.
    #[debug_ensures(
        ret.as_ref().is_err() || self.find(kind, name).map(|item| item.hash) == ret.as_ref().ok().map(|taken| taken.hash),
        "the name taken in under finds what was taken in"
    )]
    #[debug_ensures(ret.as_ref().is_err() || self.index.is_consistent())]
    pub fn take_in(
        &mut self,
        kind: Kind,
        name: MapName,
        bytes: &[u8],
        extension: &str,
    ) -> Result<Taken, String> {
        if let Some(why) = refused(kind, name.as_str()) {
            return Err(why);
        }
        let most = crate::sha256::MOST_IN_A_BROWSER;
        crate::files::within(name.as_str(), bytes.len() as u64, most, "a file of the library")
            .map_err(|refused| refused.to_string())?;
        self.reload();
        self.writable()?;
        let (taken, gone) =
            self.keep(kind, name, Hash::of(bytes), extension, Source::Bytes(bytes))?;
        self.save()?;
        self.forget_files(gone);
        Ok(taken)
    }

    /// The change [`take_in`](Self::take_in) makes, for bytes already
    /// hashed, with the item's file written but the index not: what was
    /// left with no name is handed back, for its file to go once the index
    /// no longer names it.
    fn keep(
        &mut self,
        kind: Kind,
        name: MapName,
        hash: Hash,
        extension: &str,
        source: Source<'_>,
    ) -> Result<(Taken, Vec<Item>), String> {
        let extension = extension.to_ascii_lowercase();
        if !index::is_extension(&extension) {
            return Err(format!("{extension} is not what a file the library keeps can end in"));
        }
        let (at, new) = match self.index.by_hash(hash) {
            Some(at) => {
                let item = &self.index.items[at];
                if item.kind != kind {
                    return Err(format!(
                        "those bytes are already in the library as a {}",
                        item.kind.label()
                    ));
                }
                // The index may name a file somebody took away.
                let file = item.file_name();
                self.write_file(hash, &file, source)?;
                (at, false)
            }
            None => {
                self.write_file(hash, &index::file_name(hash, &extension), source)?;
                self.index.items.push(Item {
                    hash,
                    kind,
                    names: Vec::new(),
                    extension,
                    unknown: Vec::new(),
                });
                (self.index.items.len() - 1, true)
            }
        };
        self.doubts.settle(hash);
        let gone = self.index.give(name, at, hash);
        let label =
            self.index.items[self.index.by_hash(hash).unwrap_or(at)].label().unwrap_or(name);
        Ok((Taken { hash, label, new }, gone))
    }

    /// Keep an item's bytes: its file written by the one writer
    /// (`files/replacing.rs`), unless it is there;
    /// or, held for the session, held.
    fn write_file(
        &mut self,
        hash: Hash,
        file_name: &str,
        source: Source<'_>,
    ) -> Result<(), String> {
        let Some(items) = self.items_directory() else {
            if let std::collections::hash_map::Entry::Vacant(slot) = self.held.entry(hash) {
                slot.insert(match source {
                    Source::Bytes(bytes) => Arc::from(bytes),
                    Source::File(path) => {
                        let bytes = Where::File(path.to_path_buf()).bytes()?;
                        if Hash::of(&bytes) != hash {
                            let path = path.display();
                            return Err(format!("{path} changed while it was being read"));
                        }
                        bytes
                    }
                });
            }
            return Ok(());
        };
        let path = items.join(file_name);
        let length = match source {
            Source::Bytes(bytes) => bytes.len() as u64,
            Source::File(from) => {
                std::fs::metadata(from).map_err(|why| format!("{}: {why}", from.display()))?.len()
            }
        };
        if std::fs::metadata(&path).is_ok_and(|kept| kept.is_file() && kept.len() == length) {
            // Changed on the disk to as many bytes, it is written again.
            let same = std::fs::read(&path).is_ok_and(|kept| match source {
                Source::Bytes(bytes) => kept == bytes,
                Source::File(_) => Hash::of(&kept) == hash,
            });
            if same {
                return Ok(());
            }
        }
        moving::interruption()?;
        std::fs::create_dir_all(&items).map_err(|why| format!("{}: {why}", items.display()))?;
        let written = (|| {
            use std::io::Write;
            let mut part = crate::files::Replacement::begin(&path, crate::files::Links::Follow)
                .map_err(|why| why.to_string())?;
            match source {
                Source::Bytes(bytes) => part.write_all(bytes).map_err(|why| why.to_string())?,
                Source::File(from) => {
                    let copied = moving::copy_hashing(from, &mut part)?;
                    if copied != hash {
                        return Err(format!("{} changed while it was being read", from.display()));
                    }
                }
            }
            // Given up on any error above, the part is removed as it drops.
            part.finish().map_err(|why| why.to_string())
        })();
        written.map_err(|why| format!("{}: {why}", path.display()))
    }

    /// Let the bytes of items the index has stopped naming go.
    fn forget_files(&mut self, gone: Vec<Item>) {
        for item in gone {
            if self.index.owns(item.hash) {
                continue;
            }
            self.held.remove(&item.hash);
            if let Some(items) = self.items_directory() {
                let file = items.join(item.file_name());
                if let Err(why) = std::fs::remove_file(&file)
                    && why.kind() != std::io::ErrorKind::NotFound
                {
                    log::warn!("{}: {why}", file.display());
                }
            }
        }
    }

    /// Call the item `from` finds `to`. `from` goes on finding it, so a
    /// brush that named it still does; `to` may not be another item's.
    #[debug_ensures(ret.is_err() || (self.find(kind, to).is_some() && self.find(kind, to).map(|item| item.hash) == self.find(kind, from).map(|item| item.hash)))]
    // Reached from the interface for a model (`app/models.rs`), and for the
    // rest when the one picker (issue 215, stage 3) renames.
    pub fn rename(&mut self, kind: Kind, from: MapName, to: MapName) -> Result<(), String> {
        if let Some(why) = refused(kind, from.as_str()).or_else(|| refused(kind, to.as_str())) {
            return Err(why);
        }
        self.reload();
        self.writable()?;
        let at = self
            .index
            .find(kind, from)
            .ok_or_else(|| format!("there is no {} called {}", kind.label(), from.as_str()))?;
        if self.index.find(kind, to).is_some_and(|other| other != at) {
            return Err(format!("{} is another {}'s name", to.as_str(), kind.label()));
        }
        let names = &mut self.index.items[at].names;
        names.retain(|name| *name != to);
        names.insert(0, to);
        self.save()
    }

    /// Take the item `name` finds out of the library, every name of it and
    /// its file.
    #[debug_ensures(ret.is_err() || self.find(kind, name).is_none())]
    // Not reached from the interface until the one picker (issue 215,
    // stage 3) removes.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn remove(&mut self, kind: Kind, name: MapName) -> Result<(), String> {
        if let Some(why) = refused(kind, name.as_str()) {
            return Err(why);
        }
        self.reload();
        self.writable()?;
        let at = self
            .index
            .find(kind, name)
            .ok_or_else(|| format!("there is no {} called {}", kind.label(), name.as_str()))?;
        let gone = self.index.items.remove(at);
        self.save()?;
        self.forget_files(vec![gone]);
        Ok(())
    }

    /// The item of `kind` that `name` finds, whichever of its names it is.
    pub fn find(&self, kind: Kind, name: MapName) -> Option<&Item> {
        self.index.find(kind, name).map(|at| &self.index.items[at])
    }

    /// The items of `kind`, one name each, in the order of their names.
    pub fn labels(&self, kind: Kind) -> Vec<MapName> {
        let mut labels: Vec<MapName> = self
            .index
            .items
            .iter()
            .filter(|item| item.kind == kind)
            .filter_map(Item::label)
            .collect();
        labels.sort_by_key(|name| name.as_str().to_lowercase());
        labels
    }

    /// The item of `kind` that `name` finds, and where its bytes are.
    pub fn locate(&self, kind: Kind, name: MapName) -> Option<Located> {
        let item = self.find(kind, name)?;
        let at = match self.items_directory() {
            Some(items) => Where::File(items.join(item.file_name())),
            None => Where::Held(self.held.get(&item.hash)?.clone()),
        };
        let (label, doubts) = (item.label().unwrap_or(name), self.doubts.clone());
        Some(Located { hash: item.hash, label, at, doubts })
    }

    /// Which item of `kind` a picture of `name` is of: none if there is none,
    /// or its file was refused.
    pub fn to_show(&self, kind: Kind, name: MapName) -> Option<Hash> {
        let hash = self.find(kind, name)?.hash;
        (!self.doubts.is_refused(hash)).then_some(hash)
    }

    /// Wait until what the views read is hashed.
    #[cfg(test)]
    pub fn wait_until_hashed(&self) {
        self.doubts.wait();
    }

    /// As if the thread that hashes never came to what the views read.
    #[cfg(test)]
    pub fn hash_nothing_beside(&self) {
        self.doubts.hash_nothing();
    }

    /// Sweep away what an interruption left in `items`: a file nothing
    /// names, an hour old. Nothing that is not the library's own spelling
    /// of a file is touched. One half written is a part of the one writer's,
    /// and swept with every other at start-up (`files::sweep_under`).
    fn sweep(&self) {
        let Some(items) = self.items_directory() else {
            return;
        };
        if self.frozen.is_some() {
            return;
        }
        let Ok(entries) = std::fs::read_dir(&items) else {
            return;
        };
        let owned = self.owned();
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !is_litter(&name, &owned) {
                continue;
            }
            let old = entry
                .metadata()
                .and_then(|data| data.modified())
                .ok()
                .and_then(|modified| modified.elapsed().ok())
                .is_some_and(|age| age >= STALE);
            if old && let Err(why) = std::fs::remove_file(entry.path()) {
                log::warn!("{}: {why}", entry.path().display());
            }
        }
    }

    /// The hashes whose files the index names.
    fn owned(&self) -> std::collections::HashSet<Hash> {
        let items = self.index.items.iter().map(|item| item.hash);
        items.chain(self.index.foreign.iter().filter_map(|foreign| foreign.hash)).collect()
    }

    /// Whether the index and the files agree: every item has its file (or,
    /// held for the session, its bytes), and every file of the library's
    /// spelling is an item's.
    #[cfg(test)]
    fn agrees(&self) -> Result<(), String> {
        if !self.index.is_consistent() {
            return Err("the index is not consistent".to_string());
        }
        let Some(items) = self.items_directory() else {
            let named: std::collections::HashSet<Hash> =
                self.index.items.iter().map(|item| item.hash).collect();
            let held: std::collections::HashSet<Hash> = self.held.keys().copied().collect();
            return (named == held).then_some(()).ok_or_else(|| "held is not named".to_string());
        };
        for item in &self.index.items {
            let file = items.join(item.file_name());
            let bytes = std::fs::read(&file).map_err(|why| format!("{}: {why}", file.display()))?;
            if Hash::of(&bytes) != item.hash {
                return Err(format!("{} is not its hash's bytes", file.display()));
            }
        }
        let owned = self.owned();
        for entry in std::fs::read_dir(&items).into_iter().flatten().filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if is_litter(&name, &owned) {
                return Err(format!("{name} is not an item's"));
            }
            if crate::files::is_part(&name) {
                return Err(format!("{name} was left half written"));
            }
        }
        Ok(())
    }
}

/// Whether a file of `items` called `name` is one the library wrote and
/// nothing names: one of a hash not `owned`.
fn is_litter(name: &str, owned: &std::collections::HashSet<Hash>) -> bool {
    let Some((hex, extension)) = name.split_once('.') else {
        return false;
    };
    match Hash::from_hex(hex) {
        Some(hash) => hash.hex() == hex && index::is_extension(extension) && !owned.contains(&hash),
        None => false,
    }
}

/// The application's library: held for the session until
/// [`open_at_start`] opens the one in the data directory.
pub(super) fn library() -> MutexGuard<'static, Library> {
    static LIBRARY: LazyLock<Mutex<Library>> = LazyLock::new(|| Mutex::new(Library::session()));
    LIBRARY.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Open the library in the data directory, and take in what is new in the
/// folders used before. Called by `Hani::new` and by nothing the tests
/// build through, so that no test reads or writes the user's own files.
/// With no data directory, as in a browser, the library stays held for
/// the session.
pub(super) fn open_at_start() {
    let Some(root) = crate::paths::data_file(DIRECTORY) else {
        return;
    };
    let started = web_time::Instant::now();
    let mut opened = Library::open(root);
    opened.old = moving::OldFolder::in_the_data_directory();
    let moved = opened.take_in_old();
    log::info!(
        "library: {} items, {} taken in from the folders used before, {} files there as before, in {:.1} ms",
        opened.index.items.len(),
        moved.taken,
        moved.as_before,
        started.elapsed().as_secs_f64() * 1000.0,
    );
    *library() = opened;
}

/// Read the library again, as brushes are read again: its index may have
/// been mended by hand, and a file put in a folder used before.
pub(super) fn read_again() {
    let mut library = library();
    library.reload();
    library.doubts = Arc::default();
    library.take_in_old();
}

/// Take in what these folders hold, as the folders used before, into the
/// application's library: what a start does with the real ones, for a
/// test that drives the application.
#[cfg(test)]
pub(super) fn take_in_from_folders(pictures: &Path, maps: &Path) -> moving::Moved {
    let mut library = library();
    let old = std::mem::replace(
        &mut library.old,
        vec![
            moving::OldFolder::pictures(pictures.to_path_buf()),
            moving::OldFolder::maps(maps.to_path_buf()),
        ],
    );
    let moved = library.take_in_old();
    library.old = old;
    moved
}

#[cfg(test)]
mod tests;
