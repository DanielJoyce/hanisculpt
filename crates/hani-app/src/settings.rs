// SPDX-License-Identifier: AGPL-3.0-only

//! The settings store: what the application keeps between runs, read once
//! and written through one door (issue 450).
//!
//! There were eighteen settings files, each with a reader, a writer, a
//! range and a wording for a failure of its own. This is the one store
//! they are being moved to. What is on it is in the registry
//! (`settings/registry.rs`); a file that is not there yet still has its own
//! reader, and issue 450 is the ticket that makes the two roads one.
//!
//! **The shape.**
//!
//! - A setting is described once, in the registry: the file it is kept in,
//!   its key, its type, its default, its range and the id of the control
//!   that changes it ([`Setting`]). The reader, the writer, the clamp and
//!   the control all ask that description. The registry can be walked
//!   ([`ALL`]), which is how the rules below are tested for every setting
//!   at once, and how issue 452 will ask that each has its control.
//! - A type that can be kept says how it is written, how it is read back
//!   and how it is held to a range ([`Value`], `settings/value.rs`).
//! - The store ([`Settings`]) holds every registered setting as its file
//!   has it. [`Settings::get`] and [`Settings::set`] are typed by the
//!   setting asked for; [`Settings::keep`] writes what is owed.
//! - Where the files are is behind one seam ([`Backend`],
//!   `settings/backend.rs`): the disk, through `files::write_replacing`,
//!   and memory, for a test and, until issue 453 gives it a backend of its
//!   own, for the browser. The store knows no platform:
//!   [`backend::of`] is the one place that does.
//!
//! **The rules, one each.**
//!
//! - *A value out of range* is held to the range on read, as it is on
//!   change: both go through [`Value::held`] with the setting's one range,
//!   which is the range its control is given.
//! - *A value that is not one* (it does not parse, or it is a number that
//!   is not finite) is the default.
//! - *A key the registry does not know* is dropped at the next write, on
//!   purpose: a file holds what the registry says and nothing else.
//! - *A `format` line heads every file.* A file without it, or with
//!   another format, is not read: the defaults stand, and the next write
//!   replaces it whole. Nothing older is read or moved over.
//! - *What is written reads back the same.* A value is written whole, by
//!   [`Value::written`], and never rounded for the file.
//! - *A write that fails* is one error, [`Unkept`], with one wording. The
//!   application shows it on the status line (`Hani::keep_settings`). What
//!   was owed stays owed, and the next write tries it again.
//!
//! **A write owes only what this run changed.** Before a file is written
//! it is read again, and every setting this run has not changed since its
//! last write is taken from the file as it now is. Two copies of the
//! application running side by side share the one file, and without this
//! each would put back its own start-up value of everything the other had
//! changed.
//!
//! **When a setting is written is not decided here** (issue 451).
//! [`Settings::set`] marks a setting as owed and [`Settings::keep`] writes
//! what is owed; today each feature asks for the write at the moment it
//! always did, through `Hani::keep_settings`. One rule for when (a
//! debounce, the flush at close) belongs in that one function and in what
//! calls it, and it needs nothing more of the store than the set of what
//! is owed.

pub mod backend;
mod registry;
mod value;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub use backend::Backend;
pub use registry::{
    DOCK_WIDTH, Described, FIELD_OF_VIEW, File, INTERFACE_SCALE, PERSPECTIVE, Setting,
    WORKER_THREADS,
};
pub use value::Value;

/// The layout of a file the store writes: a `format` line, then one
/// `key = value` line for each setting the registry has in that file. A
/// file of another format is not read. A key whose meaning changes takes a
/// new name; this number changes only when the layout does.
const FORMAT: &str = "1";

/// The key of the line that heads every file.
const FORMAT_KEY: &str = "format";

/// A setting's name in the store: its file's name and its key.
type Id = (&'static str, &'static str);

/// A write of the settings that failed: the one error, with the one
/// wording, for a status line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unkept {
    /// The backend's own words, which name the file.
    why: String,
}

impl std::fmt::Display for Unkept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "settings not kept: {}", self.why)
    }
}

/// Every registered setting, as its file has it or will.
#[derive(Clone)]
pub struct Settings {
    backend: Rc<dyn Backend>,
    /// Each setting as it is written: always a value of its type, within
    /// its range, for every setting of the registry.
    values: BTreeMap<Id, String>,
    /// What has been set since its file was last written: what a write
    /// owes. Issue 451's policy asks this.
    owed: BTreeSet<Id>,
}

impl Settings {
    /// The settings kept in `places`, read once.
    pub fn load(places: &crate::paths::Places) -> Self {
        Self::over(backend::of(places))
    }

    /// The settings `backend` keeps, read once: every file of the registry,
    /// each setting by the rules at the top of this module.
    pub fn over(backend: Rc<dyn Backend>) -> Self {
        let mut values = BTreeMap::new();
        for file in registry::files() {
            let text = backend.read(&file);
            let kept = text.as_deref().and_then(entries);
            for setting in registry::of(file) {
                let value = match kept.as_ref().and_then(|kept| kept.get(setting.key())) {
                    Some(text) => setting.read(text),
                    None => setting.default_text(),
                };
                values.insert(id(setting), value);
            }
        }
        Self { backend, values, owed: BTreeSet::new() }
    }

    /// What `setting` is: a value within its range, since what is read and
    /// what is set are both held to it ([`Described::read`]).
    pub fn get<T: Value>(&self, setting: &Setting<T>) -> T {
        self.values
            .get(&id(setting))
            .and_then(|text| T::parsed(text))
            .unwrap_or_else(|| setting.default().clone())
    }

    /// Make `setting` this `value`, held to its range, and owe its file a
    /// write. Nothing is written until [`Settings::keep`].
    #[contracts::debug_ensures(self.owes())]
    pub fn set<T: Value>(&mut self, setting: &Setting<T>, value: T) {
        let text = setting.read(&value.written());
        self.values.insert(id(setting), text);
        self.owed.insert(id(setting));
    }

    /// Whether anything set has not been written yet.
    pub fn owes(&self) -> bool {
        !self.owed.is_empty()
    }

    /// Write every file that is owed a write. One that fails is still owed;
    /// the others are written all the same, and the first failure is what
    /// is said.
    #[contracts::debug_ensures(ret.is_ok() -> !self.owes())]
    pub fn keep(&mut self) -> Result<(), Unkept> {
        let mut failed = None;
        for file in registry::files() {
            if self.owed.iter().any(|(name, _)| *name == file.name)
                && let Err(unkept) = self.write(file)
            {
                failed.get_or_insert(unkept);
            }
        }
        failed.map_or(Ok(()), Err)
    }

    /// Write `file` whole: its `format` line and every setting the registry
    /// has in it, what this run owes from the store and the rest from the
    /// file as it now is.
    fn write(&mut self, file: File) -> Result<(), Unkept> {
        let now = self.backend.read(&file);
        let theirs = now.as_deref().and_then(entries);
        let mut text = format!("{FORMAT_KEY} = {FORMAT}\n");
        let mut written = Vec::new();
        for setting in registry::of(file) {
            let id = id(setting);
            let value = match theirs.as_ref().and_then(|theirs| theirs.get(setting.key())) {
                Some(theirs) if !self.owed.contains(&id) => setting.read(theirs),
                _ => self.values[&id].clone(),
            };
            text.push_str(&format!("{} = {value}\n", setting.key()));
            written.push((id, value));
        }
        self.backend.write(&file, &text).map_err(|why| Unkept { why })?;
        self.values.extend(written);
        self.owed.retain(|(name, _)| *name != file.name);
        Ok(())
    }
}

/// A setting's name in the store.
fn id(setting: &dyn Described) -> Id {
    (setting.file().name, setting.key())
}

/// The entries of a file of this format, by key, or none if `text` is not
/// one: its first entry must be the `format` line.
fn entries(text: &str) -> Option<BTreeMap<&str, &str>> {
    let mut entries = crate::paths::entries(text);
    (entries.next() == Some((FORMAT_KEY, FORMAT))).then(|| entries.collect())
}
