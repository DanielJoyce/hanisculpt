// SPDX-License-Identifier: AGPL-3.0-only

//! The settings store's rules, each stated once and for every setting the
//! registry has: a setting added to the table is walked by these with
//! nothing written for it. What the application does with the four ported
//! settings is tested beside each (`app/cores.rs`, `app/ui_scale.rs`,
//! `app/dock_width.rs`, `app/view_lens.rs`) and in
//! `app/settings_tests.rs`.
//!
//! And one rule of the whole application, kept here because the store is
//! what it is for: no file is written but through the one writer
//! (`no_file_is_written_but_through_the_one_writer`, with the table of the
//! writes that still stand and why).

use std::cell::Cell;
use std::rc::Rc;

use proptest::prelude::*;

use super::backend::Memory;
use super::registry::{ALL, SETTINGS};
use super::*;

/// A backend that counts its writes and can be told to refuse them.
#[derive(Default)]
struct Fickle {
    files: Memory,
    refuses: Cell<bool>,
    writes: Cell<usize>,
}

impl Backend for Fickle {
    fn read(&self, file: &File) -> Option<String> {
        self.files.read(file)
    }

    fn write(&self, file: &File, text: &str) -> Result<(), String> {
        self.writes.set(self.writes.get() + 1);
        if self.refuses.get() {
            return Err(format!("{}: no room", file.name));
        }
        self.files.write(file, text)
    }
}

/// A store over memory that holds `text` as the settings file.
fn over(text: &str) -> (Rc<Memory>, Settings) {
    let memory = Rc::new(Memory::default());
    memory.write(&SETTINGS, text).expect("memory refuses nothing");
    let settings = Settings::over(memory.clone());
    (memory, settings)
}

/// The settings file as `memory` has it.
fn file(memory: &Memory) -> String {
    memory.read(&SETTINGS).expect("no settings file was written")
}

/// Places of this test's own, on the disk, empty.
fn places(name: &str) -> crate::paths::Places {
    let root = crate::paths::test_root().join(format!("settings-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    crate::paths::Places::under(&root)
}

/// Texts that are no value of any type a setting can be.
const NOT_VALUES: [&str; 9] = ["", "garbage", "nan", "NaN", "inf", "-inf", "1e400", "12 34", "-"];

/// Each setting has a file and a key, and no two share a key in one file:
/// the store's map goes by them, and so does a line of the file.
#[test]
fn every_setting_has_a_key_of_its_own() {
    let mut ids = std::collections::BTreeSet::new();
    for setting in ALL {
        let (name, key) = (setting.file().name, setting.key());
        assert!(!name.is_empty() && !key.is_empty(), "{name} {key}");
        assert_ne!(key, FORMAT_KEY, "a setting has the key of the line that heads the file");
        assert!(!key.contains(['=', '#', ' ', '\n']), "{key:?} would not read back as a key");
        assert!(ids.insert((name, key)), "{key} is twice in {name}");
    }
    // A file's name is one file's alone, whatever its place.
    let files = super::registry::files();
    let names: std::collections::BTreeSet<_> = files.iter().map(|file| file.name).collect();
    assert_eq!(names.len(), files.len());
}

/// The default of every setting is a value of its type, within its range:
/// read as a file would have it, it is itself.
#[test]
fn every_default_is_a_value_within_its_range() {
    for setting in ALL {
        let default = setting.default_text();
        assert_eq!(setting.read(&default), default, "{}", setting.key());
    }
}

/// A value beyond either end of a setting's range is read as that end.
#[test]
fn a_value_beyond_either_end_is_held_to_it() {
    let mut walked = 0;
    for setting in ALL {
        let Some((least, most)) = setting.ends() else {
            continue;
        };
        walked += 1;
        let key = setting.key();
        assert!(least <= most, "{key}: {least} to {most}");
        let (at_least, at_most) =
            (setting.read(&least.to_string()), setting.read(&most.to_string()));
        assert_eq!(at_least.parse::<f32>().ok(), Some(least), "{key}: its least is no value of it");
        assert_eq!(at_most.parse::<f32>().ok(), Some(most), "{key}: its most is no value of it");
        assert_eq!(setting.read(&(least - 1.0).to_string()), at_least, "{key}: below its least");
        assert_eq!(setting.read(&(most + 1.0).to_string()), at_most, "{key}: above its most");
    }
    assert!(walked > 0, "no setting with a range was walked");
}

/// What is not a value is the default, for every setting: nothing, a word,
/// and a number that is not finite.
#[test]
fn what_is_not_a_value_is_the_default() {
    for setting in ALL {
        for text in NOT_VALUES {
            assert_eq!(setting.read(text), setting.default_text(), "{} = {text:?}", setting.key());
        }
    }
    // And through the store, from a file.
    let lines: String =
        ALL.iter().map(|setting| format!("{} = garbage\n", setting.key())).collect();
    let (_, read) = over(&format!("format = 1\n{lines}"));
    let (_, fresh) = over("");
    assert_eq!(read.values, fresh.values);
}

/// A key the registry does not know, and its value, stay in the file
/// where they are through a write of another key: a newer copy's setting,
/// or one of a copy this one runs beside. So do a comment and a line that
/// is no entry. The key that was set gets its line at the foot.
#[test]
fn a_key_nobody_knows_stays_where_it_is_through_a_write() {
    let found = "format = 1\nbrush.size = 12\ndock.width = 300\n# a note\nold.other = x\n";
    let (memory, mut settings) = over(found);
    assert_eq!(settings.get(&DOCK_WIDTH), 300.0);
    settings.set(&PERSPECTIVE, false);
    settings.keep().expect("kept");
    assert_eq!(file(&memory), format!("{found}view.perspective = false\n"));
    // And through a write of a key that has a line: only that line changes.
    settings.set(&DOCK_WIDTH, 412.0);
    settings.keep().expect("kept");
    assert_eq!(
        file(&memory),
        "format = 1\nbrush.size = 12\ndock.width = 412\n# a note\nold.other = x\n\
         view.perspective = false\n"
    );
}

/// A value beyond this machine's range is held where it is asked for and
/// never on its way back to the file: a thread count from a bigger machine
/// and a width from a wider screen are still there, as text, after a write
/// of another key.
#[test]
fn a_value_out_of_this_machines_range_survives_another_keys_write() {
    let found = "format = 1\ncores.threads = 9999\ndock.width = 9000\n";
    let (memory, mut settings) = over(found);
    assert_eq!(settings.get(&WORKER_THREADS), Some(crate::app::cores::available()));
    assert_eq!(settings.get(&DOCK_WIDTH), *DOCK_WIDTH.range().end());
    settings.set(&PERSPECTIVE, false);
    settings.keep().expect("kept");
    assert_eq!(file(&memory), format!("{found}view.perspective = false\n"));
    // What this run sets is held, and is the one line that changes.
    settings.set(&DOCK_WIDTH, 8000.0);
    settings.keep().expect("kept");
    assert_eq!(
        file(&memory),
        "format = 1\ncores.threads = 9999\ndock.width = 640\nview.perspective = false\n"
    );
}

/// A file of a newer format is not read, and is never written over: after
/// a set and a keep it is the bytes it was, the write is refused by name,
/// and what was set is still owed and still what this run has.
#[test]
fn a_file_of_a_newer_format_is_not_read_and_is_never_written_over() {
    for newer in [
        "format = 2\ndock.width = 400\nview.field_of_view = 60\nbrush.size = 12\n",
        "format=17\n",
        "# kept by a later build\n\nformat = 2\ndock.width = 400",
        "format = 99999999999999999999\ndock.width = 400\n",
    ] {
        let backend = Rc::new(Fickle::default());
        backend.files.write(&SETTINGS, newer).expect("memory refuses nothing");
        let mut settings = Settings::over(backend.clone());
        assert_eq!(settings.get(&DOCK_WIDTH), *DOCK_WIDTH.default(), "{newer:?} was read");
        settings.set(&PERSPECTIVE, false);
        let unkept = settings.keep().expect_err("a newer file was written over");
        assert_eq!(unkept, Unkept::Newer("settings.conf"), "after {newer:?}");
        assert_eq!(unkept.to_string(), "settings not kept: settings.conf is from a newer version");
        assert_eq!(backend.read(&SETTINGS).as_deref(), Some(newer));
        assert_eq!(backend.writes.get(), 0, "the backend was asked to write over {newer:?}");
        assert!(settings.owes(), "what was refused is no longer owed");
        assert!(!settings.get(&PERSPECTIVE), "the run lost what it could not keep");
        // And again at the next keep: still refused, still the same bytes.
        assert_eq!(settings.keep(), Err(Unkept::Newer("settings.conf")));
        assert_eq!(backend.read(&SETTINGS).as_deref(), Some(newer));
    }
}

/// A file that no `format` line heads, or that is of an older format, is
/// not read: the defaults stand. The next write replaces it whole, and
/// nothing of it is carried over.
#[test]
fn a_file_of_no_format_or_an_older_one_is_not_read_and_is_replaced_whole() {
    for old in [
        "dock.width = 300\n",
        "format = 0\ndock.width = 300\n",
        "dock.width = 300\nformat = 1\n",
        "format = one\ndock.width = 300\n",
        "format = -2\ndock.width = 300\n",
        "width = 300\n",
        "",
    ] {
        let (memory, mut settings) = over(old);
        assert_eq!(settings.get(&DOCK_WIDTH), *DOCK_WIDTH.default(), "{old:?} was read");
        settings.set(&FIELD_OF_VIEW, 50.0);
        settings.keep().expect("kept");
        assert_eq!(file(&memory), "format = 1\nview.field_of_view = 50\n", "after {old:?}");
    }
}

/// A file is begun with its `format` line and holds a line for each setting
/// that has been set, and no line for one that has not: several set at once
/// come in the registry's order, and a key that has a line keeps its place.
/// A key given twice is read as its last, so both its lines are changed.
#[test]
fn a_file_holds_a_line_for_what_was_set() {
    let memory = Rc::new(Memory::default());
    let mut settings = Settings::over(memory.clone());
    settings.set(&PERSPECTIVE, false);
    settings.set(&WORKER_THREADS, Some(1));
    settings.keep().expect("kept");
    assert_eq!(file(&memory), "format = 1\ncores.threads = 1\nview.perspective = false\n");
    settings.set(&DOCK_WIDTH, 300.0);
    settings.set(&WORKER_THREADS, None);
    settings.keep().expect("kept");
    assert_eq!(
        file(&memory),
        "format = 1\ncores.threads = auto\nview.perspective = false\ndock.width = 300\n"
    );
    // Line endings and a last line with none are kept as they are.
    let (memory, mut settings) =
        over("format = 1\r\ndock.width = 300\r\n\r\ndock.width=350\r\nbrush.size = 12");
    assert_eq!(settings.get(&DOCK_WIDTH), 350.0);
    settings.set(&DOCK_WIDTH, 400.0);
    settings.set(&PERSPECTIVE, false);
    settings.keep().expect("kept");
    assert_eq!(
        file(&memory),
        "format = 1\r\ndock.width = 400\r\n\r\ndock.width = 400\r\nbrush.size = 12\n\
         view.perspective = false\n"
    );
    assert_eq!(Settings::over(memory).get(&DOCK_WIDTH), 400.0);
}

/// What is kept reads back the same, whole: an angle between two degrees,
/// a size between two steps, a width between two pixels.
#[test]
fn what_is_kept_reads_back_the_same() {
    let memory = Rc::new(Memory::default());
    let mut settings = Settings::over(memory.clone());
    settings.set(&FIELD_OF_VIEW, 37.5);
    settings.set(&INTERFACE_SCALE, Some(1.3));
    settings.set(&DOCK_WIDTH, 300.4);
    settings.set(&WORKER_THREADS, Some(1));
    settings.set(&PERSPECTIVE, false);
    settings.keep().expect("kept");
    let read = Settings::over(memory.clone());
    assert_eq!(read.get(&FIELD_OF_VIEW), 37.5);
    assert_eq!(read.get(&INTERFACE_SCALE), Some(1.3));
    assert_eq!(read.get(&DOCK_WIDTH), 300.4);
    assert_eq!(read.get(&WORKER_THREADS), Some(1));
    assert!(!read.get(&PERSPECTIVE));
    assert_eq!(read.values, settings.values);

    // And back to what is left to the application.
    settings.set(&INTERFACE_SCALE, None);
    settings.set(&WORKER_THREADS, None);
    settings.keep().expect("kept");
    let read = Settings::over(memory);
    assert_eq!(read.get(&INTERFACE_SCALE), None);
    assert_eq!(read.get(&WORKER_THREADS), None);
}

/// A value set beyond its range is held to it as one read is: the setting's
/// one range, on change as on read.
#[test]
fn a_value_set_beyond_its_range_is_held_as_one_read_is() {
    let (_, mut settings) = over("");
    settings.set(&DOCK_WIDTH, 90_000.0);
    assert_eq!(settings.get(&DOCK_WIDTH), *DOCK_WIDTH.range().end());
    settings.set(&DOCK_WIDTH, 12.0);
    assert_eq!(settings.get(&DOCK_WIDTH), *DOCK_WIDTH.range().start());
    settings.set(&INTERFACE_SCALE, Some(9.0));
    assert_eq!(settings.get(&INTERFACE_SCALE), Some(*INTERFACE_SCALE.range().end()));
    settings.set(&FIELD_OF_VIEW, 5.0);
    assert_eq!(settings.get(&FIELD_OF_VIEW), *FIELD_OF_VIEW.range().start());
    settings.set(&WORKER_THREADS, Some(0));
    assert_eq!(settings.get(&WORKER_THREADS), Some(1));
    settings.set(&WORKER_THREADS, Some(usize::MAX));
    assert_eq!(settings.get(&WORKER_THREADS), Some(crate::app::cores::available()));
    // And what is no number is the default.
    settings.set(&FIELD_OF_VIEW, f32::NAN);
    assert_eq!(settings.get(&FIELD_OF_VIEW), *FIELD_OF_VIEW.default());
}

/// Nothing is written until it is asked for; then one write for the file,
/// however many of its settings changed; and with nothing owed, none.
#[test]
fn a_write_is_asked_for_and_is_one_for_the_file() {
    let backend = Rc::new(Fickle::default());
    let mut settings = Settings::over(backend.clone());
    assert!(!settings.owes());
    settings.keep().expect("nothing to keep");
    assert_eq!(backend.writes.get(), 0, "written with nothing owed");
    settings.set(&FIELD_OF_VIEW, 60.0);
    settings.set(&DOCK_WIDTH, 400.0);
    settings.set(&PERSPECTIVE, false);
    assert!(settings.owes());
    assert_eq!(backend.writes.get(), 0, "written when set");
    settings.keep().expect("kept");
    assert_eq!(backend.writes.get(), 1);
    assert!(!settings.owes());
    settings.keep().expect("nothing to keep");
    assert_eq!(backend.writes.get(), 1, "written again with nothing owed");
}

/// A write that fails is the one error with the one wording; what was owed
/// is still owed, and the next write keeps it.
#[test]
fn a_write_that_fails_says_so_once_and_is_still_owed() {
    let backend = Rc::new(Fickle::default());
    let mut settings = Settings::over(backend.clone());
    backend.refuses.set(true);
    settings.set(&DOCK_WIDTH, 400.0);
    let unkept = settings.keep().expect_err("a refused write was not said");
    assert_eq!(unkept.to_string(), "settings not kept: settings.conf: no room");
    assert!(settings.owes(), "a write that failed is no longer owed");
    assert_eq!(settings.get(&DOCK_WIDTH), 400.0, "the run lost what it could not keep");
    assert_eq!(backend.read(&SETTINGS), None);
    backend.refuses.set(false);
    settings.keep().expect("kept");
    assert!(!settings.owes());
    assert_eq!(Settings::over(backend).get(&DOCK_WIDTH), 400.0);
}

/// Two copies of the application over the same file: each writes the lines
/// of what it changed and no other, so neither puts back what the other had
/// changed. What both changed is the last to write's, and each goes on
/// showing its own until its next start.
#[test]
fn a_second_copy_does_not_put_back_what_the_first_changed() {
    let memory = Rc::new(Memory::default());
    let mut one = Settings::over(memory.clone());
    let mut other = Settings::over(memory.clone());
    one.set(&DOCK_WIDTH, 400.0);
    one.keep().expect("kept");
    other.set(&FIELD_OF_VIEW, 60.0);
    other.keep().expect("kept");
    let read = Settings::over(memory.clone());
    assert_eq!(read.get(&DOCK_WIDTH), 400.0, "the second copy put the first's width back");
    assert_eq!(read.get(&FIELD_OF_VIEW), 60.0);
    // What both changed is the last one's.
    one.set(&FIELD_OF_VIEW, 30.0);
    one.keep().expect("kept");
    assert_eq!(Settings::over(memory.clone()).get(&FIELD_OF_VIEW), 30.0);
    assert_eq!(other.get(&FIELD_OF_VIEW), 60.0, "a copy took a value it did not set");
    // And a write of another key by the one that lost does not put its own
    // back: it no longer owes it.
    other.set(&PERSPECTIVE, false);
    other.keep().expect("kept");
    assert_eq!(Settings::over(memory).get(&FIELD_OF_VIEW), 30.0);
}

/// On the disk: the file is written whole in the configuration folder of
/// the places given, nothing is left beside it, and it reads back.
#[test]
fn the_disk_keeps_the_file_in_the_places_given() {
    let places = places("disk");
    let path = places.config_file(SETTINGS.name).expect("a test's places have a folder");
    assert!(path.starts_with(crate::paths::test_root()), "{path:?} is not this run's own");
    let mut settings = Settings::load(&places);
    assert!(!path.exists(), "reading wrote a file");
    settings.set(&DOCK_WIDTH, 412.0);
    settings.set(&INTERFACE_SCALE, Some(1.25));
    settings.keep().expect("kept");
    assert_eq!(
        std::fs::read_to_string(&path).expect("the file reads"),
        "format = 1\ndock.width = 412\ninterface.scale = 1.25\n"
    );
    let beside: Vec<_> = std::fs::read_dir(path.parent().expect("a folder"))
        .expect("the folder reads")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert_eq!(beside, [std::ffi::OsString::from(SETTINGS.name)], "something was left beside it");
    let read = Settings::load(&places);
    assert_eq!(read.get(&DOCK_WIDTH), 412.0);
    assert_eq!(read.get(&INTERFACE_SCALE), Some(1.25));
}

/// On the disk, a file that cannot be replaced (a folder stands where it
/// goes) is the one error, naming the file, and is still owed.
#[test]
fn the_disk_says_a_write_that_failed() {
    let places = places("refused");
    let path = places.config_file(SETTINGS.name).expect("a test's places have a folder");
    std::fs::create_dir_all(&path).expect("a folder where the file goes");
    let mut settings = Settings::load(&places);
    settings.set(&DOCK_WIDTH, 412.0);
    let said = settings.keep().expect_err("a folder was replaced by a file").to_string();
    assert!(said.starts_with("settings not kept: settings.conf: "), "{said}");
    assert!(settings.owes());
    assert!(path.is_dir(), "the folder in the way was removed");
}

/// What is on the store does nothing else in a test than it does for a
/// person, and knows no platform: no `cfg!(test)` and no `target_arch` in
/// the store or in a module ported to it, outside the backend. So a test
/// reaches the write path. A module ported to the store is added here.
#[test]
fn the_store_and_what_is_ported_do_in_a_test_what_they_do_for_a_person() {
    let ported = ["app/cores.rs", "app/ui_scale.rs", "app/dock_width.rs", "app/view_lens.rs"];
    let code = crate::ui::tests::application_code();
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut read = 0;
    for (path, code) in &code {
        let name = path.strip_prefix(&source).expect("a source file is under src");
        let name = name.to_string_lossy().replace('\\', "/");
        let of_the_store = name == "settings.rs" || name.starts_with("settings/");
        if !(of_the_store || ported.contains(&name.as_str())) {
            continue;
        }
        read += 1;
        let banned: &[&str] = if name == "settings/backend.rs" {
            &["cfg!(test)"]
        } else {
            &["cfg!(test)", "target_arch", "std::fs", "config_file("]
        };
        for banned in banned {
            assert!(!code.contains(banned), "{name} has `{banned}`");
        }
    }
    assert_eq!(read, 4 + ported.len(), "a file of the store or a ported module was not read");
    let backend = code
        .iter()
        .find(|(path, _)| path.ends_with("settings/backend.rs"))
        .map(|(_, code)| code)
        .expect("the backend was read");
    assert!(
        backend.contains("files::write_replacing("),
        "the disk is not written by the one writer"
    );
}

/// A file written with no door: a file made or written whole by the
/// standard library's own calls, or one renamed.
const BARE_WRITES: [&str; 4] = ["fs::write", "File::create", "OpenOptions", "fs::rename"];

/// Why a bare write stands today.
#[derive(Debug, Clone, Copy)]
enum Stands {
    /// A settings file with a writer of its own, not yet on the store: the
    /// list of what issue 450 has still to port. A file ported loses its
    /// row here.
    NotYetOnTheStore,
    /// The updater puts a new build where the running one is, by a protocol
    /// of its own (the old set aside, the new moved in, the old put back if
    /// that fails), which `files::Replacement` says it does not do.
    TheUpdater,
    /// A log written a line at a time while the application runs, to a path
    /// a person names: a recording, the frame times.
    ALogWrittenAsItGoes,
    /// The report of a panic, written from the panic's own hook.
    TheCrashReport,
}

/// Every file of the application, outside `files` and the tests, that
/// writes a file with no door, with how many lines of it do and why they
/// stand. The rows of [`Stands::NotYetOnTheStore`] are stage two's list.
const BARE_WRITERS: [(&str, usize, Stands); 13] = [
    ("app/kept_settings.rs", 1, Stands::NotYetOnTheStore),
    ("app/keys.rs", 1, Stands::NotYetOnTheStore),
    ("app/lighting.rs", 1, Stands::NotYetOnTheStore),
    ("app/phases.rs", 1, Stands::ALogWrittenAsItGoes),
    ("app/pooling.rs", 1, Stands::NotYetOnTheStore),
    ("app/replay.rs", 1, Stands::ALogWrittenAsItGoes),
    ("app/sketching.rs", 1, Stands::NotYetOnTheStore),
    ("crash.rs", 1, Stands::TheCrashReport),
    ("devices/pen/buttons.rs", 1, Stands::NotYetOnTheStore),
    ("devices/spacemouse.rs", 1, Stands::NotYetOnTheStore),
    ("update.rs", 3, Stands::NotYetOnTheStore),
    ("update/apply.rs", 18, Stands::TheUpdater),
    ("welcome.rs", 1, Stands::NotYetOnTheStore),
];

/// The lines of `code` that write a file with no door.
fn bare_writes(code: &str) -> Vec<&str> {
    code.lines().filter(|line| BARE_WRITES.iter().any(|bare| line.contains(bare))).collect()
}

/// No file of the application writes a file but through the one writer
/// (`files`), except the lines [`BARE_WRITERS`] counts, each with its
/// reason. The whole crate is read, so nothing has to be remembered: a new
/// bare write anywhere fails here, and so does a row whose file has fewer
/// than it says, so that the list only shrinks.
///
/// What it cannot see: a call under another name (`use std::fs::write;`
/// then `write(..)`), and what `application_code` cannot.
#[test]
fn no_file_is_written_but_through_the_one_writer() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = std::collections::BTreeMap::new();
    for (path, code) in crate::ui::tests::application_code() {
        let name = path.strip_prefix(&source).expect("a source file is under src");
        let name = name.to_string_lossy().replace('\\', "/");
        if name == "files.rs" || name.starts_with("files/") {
            continue;
        }
        let lines: Vec<String> = bare_writes(&code).into_iter().map(str::to_string).collect();
        if !lines.is_empty() {
            found.insert(name, lines);
        }
    }
    let stands: std::collections::BTreeMap<&str, usize> =
        BARE_WRITERS.iter().map(|(name, lines, _)| (*name, *lines)).collect();
    assert_eq!(stands.len(), BARE_WRITERS.len(), "a file is twice in the list");
    for (name, lines) in &found {
        let allowed = stands.get(name.as_str()).copied().unwrap_or(0);
        assert!(
            lines.len() <= allowed,
            "{name} writes a file with no door on {} lines, and {allowed} stand:\n{}\n\
             write through `files::write_replacing`, or the store",
            lines.len(),
            lines.join("\n")
        );
    }
    for (name, allowed, why) in BARE_WRITERS {
        let lines = found.get(name).map_or(0, Vec::len);
        assert_eq!(lines, allowed, "{name} ({why:?}) has fewer bare writes: bring its row down");
    }
}

/// The scan finds what it is for: a file made in a module ported to the
/// store, by either spelling, and each of the other three; and it passes
/// over the one writer's own name.
#[test]
fn the_scan_finds_a_file_made_in_a_ported_module() {
    let planted =
        "use std::fs::File;\nfn keep(path: &Path) {\n    let file = File::create(path);\n}\n";
    assert_eq!(bare_writes(planted), ["    let file = File::create(path);"]);
    for line in [
        "std::fs::File::create(&path)?;",
        "let _ = std::fs::write(path, text);",
        "fs::write(path, text)",
        "std::fs::OpenOptions::new().append(true).open(path)",
        "std::fs::rename(&part, &path)",
    ] {
        assert_eq!(bare_writes(line), [line]);
    }
    for line in ["crate::files::write_replacing(&path, text.as_bytes())", "std::fs::read(path)"] {
        assert!(bare_writes(line).is_empty(), "{line}");
    }
}

/// A line a settings file may hold, with its ending.
fn a_line() -> impl Strategy<Value = String> {
    let keys: Vec<&str> = ALL.iter().map(|setting| setting.key()).collect();
    let key = prop_oneof![
        proptest::sample::select(keys).prop_map(str::to_string),
        Just("brush.size".to_string()),
        Just("format".to_string()),
        "[a-z._]{1,12}",
    ];
    let value = prop_oneof![
        any::<f32>().prop_map(|number| number.to_string()),
        any::<i32>().prop_map(|number| number.to_string()),
        any::<bool>().prop_map(|on| on.to_string()),
        Just("auto".to_string()),
        "[ -~]{0,12}",
    ];
    let line = prop_oneof![
        4 => (key, "[ \t]{0,2}", "[ \t]{0,2}", value)
            .prop_map(|(key, before, after, value)| format!("{key}{before}={after}{value}")),
        1 => "#[ -~]{0,16}",
        1 => "[ \t]{0,3}",
        1 => "[ -<>-~]{1,16}",
    ];
    (line, prop_oneof![3 => Just("\n"), 1 => Just("\r\n")])
        .prop_map(|(line, ending)| format!("{line}{ending}"))
}

proptest! {
    /// Whatever a file says of a setting, what is read is a value of it
    /// within its range: read again, as a file would then have it, it is
    /// the same. For every setting.
    #[test]
    fn whatever_is_read_is_settled(text in prop_oneof![
        any::<f32>().prop_map(|number| number.to_string()),
        any::<i64>().prop_map(|number| number.to_string()),
        (0.0f32..700.0).prop_map(|number| number.to_string()),
        any::<bool>().prop_map(|on| on.to_string()),
        Just("auto".to_string()),
        "\\PC{0,12}",
    ]) {
        for setting in ALL {
            let read = setting.read(&text);
            prop_assert_eq!(setting.read(&read), read.clone(), "{} = {:?}", setting.key(), text);
            if let (Some((least, most)), Ok(number)) = (setting.ends(), read.parse::<f32>()) {
                prop_assert!((least..=most).contains(&number), "{} = {}", setting.key(), read);
            }
        }
    }

    /// A number is written whole: read back, it is the very number.
    #[test]
    fn a_number_reads_back_as_it_was_written(number in any::<f32>()) {
        prop_assume!(number.is_finite());
        prop_assert_eq!(f32::parsed(&number.written()), Some(number));
        let chosen = Some(number);
        prop_assert_eq!(Option::<f32>::parsed(&chosen.written()), Some(chosen));
    }

    /// So are a count, a switch, and what is left to the application.
    #[test]
    fn a_count_and_a_switch_read_back_as_written(count in any::<usize>(), on in any::<bool>()) {
        prop_assert_eq!(usize::parsed(&count.written()), Some(count));
        prop_assert_eq!(bool::parsed(&on.written()), Some(on));
        prop_assert_eq!(Option::<usize>::parsed(&None::<usize>.written()), Some(None));
    }

    /// A write of one key leaves every other line of the file as it found
    /// it, byte for byte and in its place, whatever the file holds: a line
    /// of another setting (in range or not, a value or not), of a key
    /// nobody knows, a comment, a blank line, a line that is no entry, with
    /// either line ending. The line of the key set is the last of its
    /// lines' places, or the foot; and the file then reads as the value.
    #[test]
    fn a_write_of_one_key_leaves_every_other_line_as_it_was(
        lines in proptest::collection::vec(a_line(), 0..12),
        ended in any::<bool>(),
        width in 0.0f32..900.0,
    ) {
        let mut found = format!("format = 1\n{}", lines.concat());
        if !ended {
            found.truncate(found.trim_end_matches(['\n', '\r']).len());
        }
        let (memory, mut settings) = over(&found);
        settings.set(&DOCK_WIDTH, width);
        settings.keep().expect("memory refuses nothing");
        let written = file(&memory);
        let is_the_keys = |line: &&str| {
            crate::paths::entries(line).next().is_some_and(|(key, _)| key == DOCK_WIDTH.key())
        };
        let before: Vec<&str> = found.split_inclusive('\n').collect();
        let after: Vec<&str> = written.split_inclusive('\n').collect();
        let places = |lines: &[&str]| -> Vec<usize> {
            (0..lines.len()).filter(|at| is_the_keys(&lines[*at])).collect()
        };
        // Every other line, as it was. A last line that had no ending has
        // one where the key's line was put after it.
        let mut others: Vec<String> = before
            .iter()
            .filter(|line| !is_the_keys(line))
            .map(|line| line.to_string())
            .collect();
        if places(&before).is_empty()
            && let Some(last) = others.last_mut()
            && !last.ends_with('\n')
        {
            last.push('\n');
        }
        let others_after: Vec<String> = after
            .iter()
            .filter(|line| !is_the_keys(line))
            .map(|line| line.to_string())
            .collect();
        prop_assert_eq!(others_after, others, "{:?} became {:?}", found, written);
        // The key's own lines: as many as there were, or one, each in the
        // place of one that was there, or at the foot.
        if places(&before).is_empty() {
            prop_assert_eq!(places(&after), [after.len() - 1], "{:?}", written);
        } else {
            prop_assert_eq!(places(&after), places(&before), "{:?} became {:?}", found, written);
        }
        let held = width.held(DOCK_WIDTH.range());
        prop_assert_eq!(Settings::over(memory).get(&DOCK_WIDTH), held);
    }

    /// A number set, kept and read by another store is the number held to
    /// the setting's range, whatever it was.
    #[test]
    fn any_width_set_is_kept_as_it_is_held(width in any::<f32>()) {
        let memory = Rc::new(Memory::default());
        let mut settings = Settings::over(memory.clone());
        settings.set(&DOCK_WIDTH, width);
        settings.keep().expect("memory refuses nothing");
        let held = if width.is_finite() {
            width.held(DOCK_WIDTH.range())
        } else {
            *DOCK_WIDTH.default()
        };
        prop_assert_eq!(settings.get(&DOCK_WIDTH), held);
        prop_assert_eq!(Settings::over(memory).get(&DOCK_WIDTH), held);
    }
}

/// What one write of the settings costs: the file made beside itself,
/// synced and renamed into place (`files::write_replacing`), against the
/// plain write the four files had. In the folder `HANI_MEASURE_IN` names,
/// or the temporary directory, which on many machines is memory and syncs
/// for nothing: name a folder on the disk the settings are kept on.
///
/// `scripts/cargo-serial.sh test --release -p hani-app -- --ignored
/// --nocapture what_a_write_of_the_settings_costs`
#[test]
#[ignore = "a measurement, not a test"]
fn what_a_write_of_the_settings_costs() {
    let folder = std::env::var_os("HANI_MEASURE_IN")
        .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
        .join(format!("hani-settings-measured-{}", std::process::id()));
    let places = crate::paths::Places::under(&folder);
    let mut settings = Settings::load(&places);
    let millis = |mut times: Vec<f64>| {
        times.sort_by(f64::total_cmp);
        (times[0], times[times.len() / 2], times[times.len() - 1])
    };
    let writes = 200;
    let synced: Vec<f64> = (0..writes)
        .map(|step| {
            settings.set(&FIELD_OF_VIEW, 10.0 + (step % 81) as f32);
            let started = std::time::Instant::now();
            settings.keep().expect("kept");
            started.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    let path = places.config_file("plain.conf").expect("a folder");
    let plain: Vec<f64> = (0..writes)
        .map(|step| {
            let text = format!("field_of_view = {}\nperspective = true\n", 10 + step % 81);
            let started = std::time::Instant::now();
            std::fs::write(&path, text).expect("written");
            started.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    let started = std::time::Instant::now();
    for _ in 0..writes {
        std::hint::black_box(Settings::load(&places));
    }
    let read = started.elapsed().as_secs_f64() * 1000.0 / f64::from(writes);
    let (least, middle, most) = millis(synced);
    println!("in {}", folder.display());
    println!("a write through the store: {least:.3} ms least, {middle:.3} median, {most:.3} most");
    let (least, middle, most) = millis(plain);
    println!("a plain write, as before: {least:.3} ms least, {middle:.3} median, {most:.3} most");
    println!("a read of the settings:    {read:.3} ms mean of {writes}");
    let _ = std::fs::remove_dir_all(&folder);
}
