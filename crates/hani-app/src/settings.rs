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
//!   its key, its type, its default and its range ([`Setting`]). The
//!   reader, the writer, the clamp and the control all ask that
//!   description. The registry can be walked (`registry::every`), which is
//!   how the rules below are tested for every setting at once.
//! - A type that can be kept says how it is written, how it is read back
//!   and how it is held to a range ([`Value`], `settings/value.rs`).
//! - The store ([`Settings`]) holds every registered setting as this run
//!   has it. [`Settings::get`] and [`Settings::set`] are typed by the
//!   setting asked for; [`Settings::keep`] writes what is owed.
//! - Where the files are is behind one seam ([`Backend`],
//!   `settings/backend.rs`): the disk, through `files::write_replacing`,
//!   and memory, for a test and, until issue 453 gives it a backend of its
//!   own, for the browser. The store knows no platform:
//!   [`backend::of`] is the one place that does.
//!
//! **The one rule for a write: it changes the lines of the keys this run
//! set, and keeps every other line of the file as the text it found.**
//! Before a file is written it is read again, and what is written is that
//! text with the line of each key this run has set since its last write
//! made `key = value` (a key with no line gets one at the foot). Every
//! other line goes back byte for byte: a key the registry does not know, a
//! value beyond this machine's range, a comment, a blank line, a line that
//! is no entry at all. The file is shared: two copies of the application
//! running side by side write it, and so may an installed copy beside a
//! newer one, whose keys this one does not know. A copy that wrote back
//! its own reading of the file would undo the other's changes, lower a
//! thread count kept on a bigger machine to what this one has, and delete
//! every key it had not heard of. What the rule costs: a line nobody reads
//! any more stays in the file until a change of format removes it.
//!
//! **The other rules, one each.**
//!
//! - *A value out of range* is held to the range where it is asked for and
//!   where it is set ([`Settings::get`], [`Settings::set`]): both go
//!   through [`Value::held`] with the setting's one range, which is the
//!   range its control is given. It is never held on its way back to the
//!   file: the line of a key this run did not set is not touched.
//! - *A value that is not one* (it does not parse, or it is a number that
//!   is not finite) is the default.
//! - *A `format` line heads every file the store begins,* and says which
//!   build can read it (a byte-order mark before it, or a comment after
//!   its number, changes nothing). The first `format` entry of a file
//!   decides, wherever it stands among the others. A file of this format
//!   is read. One of a format this build cannot place, a later number or
//!   what is no whole number, is taken for a newer build's. It is not
//!   read, so the defaults stand, and is never written over: a write to it
//!   is refused ([`Unkept::Newer`]) and what was set stays owed. A file
//!   with no `format` line at all, or of an older format, is not read
//!   either, and the next write replaces it whole. Nothing older is read
//!   or moved over.
//! - *A file that is there and was not read is never written over.* The
//!   backend says which of three it found ([`Found`]): nothing, which alone
//!   may begin a file new; the text; or something it could not read as
//!   text (a file that is not UTF-8, one this user may not read, a folder
//!   at the name). The last is not read, so the defaults stand, and a write
//!   to it is refused ([`Unkept::Unread`]) and stays owed. So the one rule
//!   for a write holds of bytes: the store writes only over text it read,
//!   and a file with one byte that is no text is left every byte it has.
//! - *What is written reads back the same.* A value is written whole, by
//!   [`Value::written`], and never rounded for the file.
//! - *A write that fails* is one error, [`Unkept`], with one wording. The
//!   application shows it on the status line (`Hani::keep_settings`), and
//!   takes it off when a later write is kept. What
//!   was owed stays owed, and the next write tries it again.
//! - *A value can be offered* ([`Settings::offer`]) where what is to be
//!   written hangs on what the file has by then: what is made of the lines
//!   found is written like one set, or nothing is. A file that is offered
//!   nothing it takes is not written.
//! - *Two copies that set the same key:* the last to write wins, and the
//!   other goes on showing its own value until its next start, since a
//!   store reads its files once. Nothing locks the file between the read
//!   and the rename of a write, so two copies that write in the same
//!   instant can lose one's change.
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

pub use backend::{Backend, File, Found};
#[cfg(test)]
pub use registry::every;
pub use registry::{
    AUTOSAVE_EVERY, AUTOSAVE_PAUSE, DOCK_WIDTH, DYNAMIC_RADIUS, Described, FIELD_OF_VIEW,
    INTERFACE_SCALE, LAST_FOLDER, LIGHTING_SHOWN, MASK_FEATHER, MASK_THROUGH, MEMORY_CEILING,
    ORBIT_REVERSED, ORBIT_SPEED, PAD_BUTTONS, PEN_CURVE, PEN_LOWER, PEN_PRESSURE, PEN_THIRD,
    PEN_TILT, PEN_UPPER, PERSPECTIVE, PERSPECTIVE_KEY, Setting, TOOL_SIZES, ToolRows, WINDOW,
    WORKER_THREADS, ZOOM_REVERSED, ZOOM_SPEED, tool_rows,
};
pub use value::FreeLetter;
#[cfg(test)]
pub use value::Most;
pub use value::Value;

/// The layout of a file the store writes: a `format` line, then a
/// `key = value` line for each setting that has been set. A key whose
/// meaning changes takes a new name; this number changes only when the
/// layout does, and a build reads only its own.
const FORMAT: u32 = 1;

/// The key of the line that heads every file the store begins.
const FORMAT_KEY: &str = "format";

/// A setting's name in the store: its file's name and its key.
type Id = (&'static str, &'static str);

/// A write of the settings that did not happen: the one error, with the
/// one wording, for a status line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unkept {
    /// The backend could not write the file: its own words, which name it.
    Refused(String),
    /// The file of this name has a `format` line that is not this build's
    /// or an older one's, and was left as it is.
    Newer(&'static str),
    /// Something is at the file's name that the backend could not read as
    /// text, and it was left as it is: the backend's own words, which name
    /// it ([`Found::Unread`]).
    Unread(String),
}

impl std::fmt::Display for Unkept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Unkept::Refused(why) | Unkept::Unread(why) => {
                f.write_str(&crate::files::not_kept("settings", why))
            }
            Unkept::Newer(name) => {
                let why = format!("{name} is from a newer version");
                f.write_str(&crate::files::not_kept("settings", why))
            }
        }
    }
}

/// The lines of a file, as a write finds it: none where it is not one of
/// this build's.
pub struct Lines<'a>(BTreeMap<&'a str, &'a str>);

impl<'a> Lines<'a> {
    fn of(found: &'a Found) -> Self {
        Self(match found {
            Found::Text(text) if standing(text) == Standing::Ours => {
                crate::paths::entries(text).collect()
            }
            // Not ours, not there or not read.
            Found::Text(_) | Found::Nothing | Found::Unread(_) => BTreeMap::new(),
        })
    }

    /// Whether `setting`, of this file, has one, whatever this build makes of
    /// it.
    pub fn has(&self, setting: &dyn Described) -> bool {
        self.0.contains_key(setting.key())
    }

    /// What `setting`, of this file, is by its line: its default with none.
    pub fn get<T: Value>(&self, setting: &Setting<T>) -> T {
        let read = self.0.get(setting.key()).and_then(|text| T::parsed(text));
        read.unwrap_or_else(|| setting.default().clone()).held(setting.range())
    }
}

/// What a value offered is by the lines its file has, as it is written.
type Offer = Rc<dyn Fn(&Lines<'_>) -> Option<String>>;

/// Every registered setting, as this run has it.
#[derive(Clone)]
pub struct Settings {
    backend: Rc<dyn Backend>,
    /// Each setting as it is written: what its file had when it was read,
    /// or what has been set since. Always a value of its type, within its
    /// range, for every setting of the registry.
    values: BTreeMap<Id, String>,
    /// What has been set since its file was last written: what a write
    /// owes. Issue 451's policy asks this.
    owed: BTreeSet<Id>,
    /// What has been offered, which a write owes too. What is set as well is
    /// written as it was set.
    offered: BTreeMap<Id, Offer>,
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
            let found = backend.read(&file);
            let kept = Lines::of(&found);
            for setting in registry::of(file) {
                let value = match kept.0.get(setting.key()) {
                    Some(text) => setting.read(text),
                    None => setting.default_text(),
                };
                values.insert(id(setting), value);
            }
        }
        Self { backend, values, owed: BTreeSet::new(), offered: BTreeMap::new() }
    }

    /// What `setting` is: a value within its range, since what is read and
    /// what is set are both held to it ([`Described::read`]).
    pub fn get<T: Value>(&self, setting: &Setting<T>) -> T {
        self.values
            .get(&id(setting))
            .and_then(|text| T::parsed(text))
            .unwrap_or_else(|| setting.default().clone().held(setting.range()))
    }

    /// Make `setting` this `value`, held to its range, and owe its file a
    /// write. Nothing is written until [`Settings::keep`].
    #[contracts::debug_ensures(self.owes())]
    pub fn set<T: Value>(&mut self, setting: &Setting<T>, value: T) {
        let text = setting.read(&value.written());
        self.values.insert(id(setting), text);
        self.owed.insert(id(setting));
    }

    /// Have `setting` be what `value` makes of the lines its file has when it
    /// is written, or left as it is there for none: for a value that is to be
    /// kept only where the file has none, whoever wrote it.
    #[contracts::debug_requires(!self.is_owed(setting), "what was set is written whatever is there")]
    #[contracts::debug_ensures(self.owes())]
    pub fn offer<T: Value>(
        &mut self,
        setting: &Setting<T>,
        value: impl Fn(&Lines<'_>) -> Option<T> + 'static,
    ) {
        let offer = move |lines: &Lines<'_>| Some(value(lines)?.written());
        self.offered.insert(id(setting), Rc::new(offer));
    }

    /// Whether `setting` was set and is not written yet.
    pub fn is_owed(&self, setting: &dyn Described) -> bool {
        self.owed.contains(&id(setting))
    }

    /// [`Settings::set`], unless `setting` is this `value` already: for what
    /// is asked again and again whether it has changed, and is to owe a write
    /// only when it has. True where it had.
    pub fn set_if_other<T: Value>(&mut self, setting: &Setting<T>, value: T) -> bool {
        let other = setting.read(&value.written()) != self.values[&id(setting)];
        if other {
            self.set(setting, value);
        }
        other
    }

    /// Whether anything set or offered has not been written yet.
    pub fn owes(&self) -> bool {
        !(self.owed.is_empty() && self.offered.is_empty())
    }

    /// Write every file that is owed a write. One that fails is still owed;
    /// the others are written all the same, and the first failure is what
    /// is said.
    #[contracts::debug_ensures(ret.is_ok() -> !self.owes())]
    pub fn keep(&mut self) -> Result<(), Unkept> {
        let mut failed = None;
        for file in registry::files() {
            if self.owed.iter().chain(self.offered.keys()).any(|(name, _)| *name == file.name)
                && let Err(unkept) = self.write(file)
            {
                failed.get_or_insert(unkept);
            }
        }
        failed.map_or(Ok(()), Err)
    }

    /// Write what this run owes `file`, by the one rule for a write: the
    /// file as it now is, with the lines of the keys owed changed and no
    /// other. A file that was not read, or that has a `format` line not
    /// ours or older, is left as it is. Only where nothing is there, or the
    /// file has no `format` line or an older one, is it begun again from
    /// its `format` line. What was offered and not taken is no line of it.
    fn write(&mut self, file: File) -> Result<(), Unkept> {
        let found = self.backend.read(&file);
        let lines = Lines::of(&found);
        let owed: Vec<(Id, String)> = registry::of(file)
            .filter_map(|setting| {
                let id = id(setting);
                let set = self.owed.contains(&id).then(|| self.values[&id].clone());
                let taken = || Some(setting.read(&self.offered.get(&id)?(&lines)?));
                Some((id, set.or_else(taken)?))
            })
            .collect();
        let owed_lines: Vec<(&str, &str)> =
            owed.iter().map(|((_, key), value)| (*key, value.as_str())).collect();
        let begun = format!("{FORMAT_KEY} = {FORMAT}\n");
        let text = match &found {
            Found::Unread(why) => return Err(Unkept::Unread(why.clone())),
            Found::Nothing => with(&begun, &owed_lines),
            Found::Text(found) => match standing(found) {
                Standing::Newer => return Err(Unkept::Newer(file.name)),
                Standing::Ours => with(found, &owed_lines),
                Standing::Other => with(&begun, &owed_lines),
            },
        };
        if !owed.is_empty() {
            self.backend.write(&file, &text).map_err(Unkept::Refused)?;
        }
        self.values.extend(owed);
        self.owed.retain(|(name, _)| *name != file.name);
        self.offered.retain(|(name, _), _| *name != file.name);
        Ok(())
    }
}

/// A setting's name in the store.
fn id(setting: &dyn Described) -> Id {
    (setting.file().name, setting.key())
}

/// How a file stands to this build, by its `format` line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    /// Of this build's format: read, and written line by line.
    Ours,
    /// With a `format` line that is not this build's or an older one's,
    /// which is taken for a later build's: not read, and never written
    /// over.
    Newer,
    /// With no `format` line at all, or of an older format: not read, and
    /// replaced whole at the next write.
    Other,
}

/// How `text` stands, by the first `format` entry it has, wherever that
/// stands among the others: a later one that disagrees decides nothing. A
/// format is a whole number, which a comment may follow. Whatever else the
/// entry says, the file is not ours to replace.
fn standing(text: &str) -> Standing {
    let Some((_, format)) = crate::paths::entries(text).find(|(key, _)| *key == FORMAT_KEY) else {
        return Standing::Other;
    };
    let format = format.split('#').next().unwrap_or_default().trim_end();
    match format.parse::<u32>() {
        Ok(FORMAT) => Standing::Ours,
        Ok(older) if older < FORMAT => Standing::Other,
        _ => Standing::Newer,
    }
}

/// `found` with every line of each key of `owed` made `key = value`, and
/// every other line as it is, byte for byte. A key with no line gets one at
/// the foot, in the order given, ended as the file's first line is; so is
/// a last line that had no ending. What a line's key is, is asked of
/// `paths::entry`, which is what reads it, and a byte-order mark at the
/// head stays there.
fn with(found: &str, owed: &[(&str, &str)]) -> String {
    let (mark, found) = crate::paths::marked(found);
    let mut text = String::with_capacity(mark.len() + found.len() + 32 * owed.len());
    text.push_str(mark);
    let ends = if found.split_inclusive('\n').next().is_some_and(|first| first.ends_with("\r\n")) {
        "\r\n"
    } else {
        "\n"
    };
    let mut met = BTreeSet::new();
    for line in found.split_inclusive('\n') {
        let key = crate::paths::entry(line).map(|(key, _)| key);
        match owed.iter().find(|(owed, _)| Some(*owed) == key) {
            Some((key, value)) => {
                met.insert(*key);
                let ending = &line[line.trim_end_matches(['\n', '\r']).len()..];
                text.push_str(&format!("{key} = {value}{ending}"));
            }
            None => text.push_str(line),
        }
    }
    for (key, value) in owed.iter().filter(|(key, _)| !met.contains(key)) {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push_str(ends);
        }
        text.push_str(&format!("{key} = {value}{ends}"));
    }
    text
}
