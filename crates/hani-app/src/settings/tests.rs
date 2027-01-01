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
use super::registry::{SETTINGS, every};
use super::*;

pub(crate) mod in_page;

/// A backend that counts its writes, and can be told to refuse them or to
/// find its files unreadable.
#[derive(Default)]
struct Fickle {
    files: Memory,
    refuses: Cell<bool>,
    unread: Cell<bool>,
    writes: Cell<usize>,
}

impl Backend for Fickle {
    fn read(&self, file: &File) -> Found {
        if self.unread.get() {
            return Found::Unread(format!("{} could not be read: a fault", file.name));
        }
        self.files.read(file)
    }

    fn write(&self, file: &File, text: &str) -> Result<(), String> {
        self.writes.set(self.writes.get() + 1);
        if self.refuses.get() {
            return Err(format!("{}: no room", file.name));
        }
        self.files.write(file, text)
    }

    fn set_aside(&self, file: &File) -> Result<String, String> {
        if self.refuses.get() {
            return Err(format!("{} could not be set aside", file.name));
        }
        self.files.set_aside(file)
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
    match memory.read(&SETTINGS) {
        Found::Text(text) => text,
        found => panic!("no settings file was written: {found:?}"),
    }
}

/// Places of this test's own on the disk, holding `bytes` as the settings
/// file, and where that file is.
fn disk(name: &str, bytes: &[u8]) -> (crate::paths::Places, std::path::PathBuf) {
    let places = places(name);
    let path = places.config_file(SETTINGS.name).expect("a test's places have a folder");
    std::fs::create_dir_all(path.parent().expect("a file is in a folder")).expect("its folder");
    std::fs::write(&path, bytes).expect("the file as a person left it");
    (places, path)
}

/// Places of this test's own, on the disk, empty.
fn places(name: &str) -> crate::paths::Places {
    crate::paths::Places::of_its_own(&format!("settings-{name}"))
}

/// Texts that are no value of any type a setting can be.
const NOT_VALUES: [&str; 9] = ["", "garbage", "nan", "NaN", "inf", "-inf", "1e400", "12 34", "-"];

/// Each setting has a file and a key, and no two share a key in one file:
/// the store's map goes by them, and so does a line of the file.
#[test]
fn every_setting_has_a_key_of_its_own() {
    let mut ids = std::collections::BTreeSet::new();
    for setting in every() {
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
    for setting in every() {
        let default = setting.default_text();
        assert_eq!(setting.read(&default), default, "{}", setting.key());
    }
}

/// A value beyond either end of a setting's range is read as that end.
#[test]
fn a_value_beyond_either_end_is_held_to_it() {
    let mut walked = 0;
    for setting in every() {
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

/// The settings that are a name, of which nearly any text is one: the host's
/// own rule is tested in `printer.rs`.
const NAMES: [&str; 2] = ["printer.host", "rack.in_hand"];

/// What is not a value is the default, for every setting but a name: nothing,
/// a word, and a number that is not finite.
#[test]
fn what_is_not_a_value_is_the_default() {
    let measured = || every().filter(|setting| !NAMES.contains(&setting.key()));
    for setting in measured() {
        for text in NOT_VALUES {
            assert_eq!(setting.read(text), setting.default_text(), "{} = {text:?}", setting.key());
        }
    }
    // And through the store, from a file.
    let lines: String =
        measured().map(|setting| format!("{} = garbage\n", setting.key())).collect();
    let (_, read) = over(&format!("format = 1\n{lines}"));
    let (_, fresh) = over("");
    assert_eq!(read.values, fresh.values);
}

/// A comment after a value is no part of it, for every setting that can have
/// no `#` in it; of a path and a name the whole line is the value, which one
/// that has a `#` in it reads back by.
#[test]
fn a_comment_after_a_value_is_no_part_of_it() {
    let hashed: Vec<_> =
        every().filter(|setting| setting.has_a_hash()).map(|setting| setting.key()).collect();
    let mut wanted =
        [LAST_FOLDER.key(), SLICER_PRESETS.key(), RACK_IN_HAND.key(), TOOL_SIZES.key()];
    wanted.sort_by_key(|key| hashed.iter().position(|one| one == key));
    assert_eq!(hashed, wanted, "whose whole line is the value");
    let mut read = 0;
    for setting in every().filter(|setting| !setting.has_a_hash()) {
        // Another than the default, where one is known for its type.
        let value = match setting.ends() {
            Some((_, most)) => setting.read(&most.to_string()),
            None => setting.read("false"),
        };
        for comment in [" # wide", "# wide", "\t#"] {
            read += 1;
            assert_eq!(setting.read(&format!("{value}{comment}")), value, "{}", setting.key());
        }
    }
    assert!(read > 0);

    let (memory, mut settings) =
        over("format = 1\ndock.width = 300 # wide\nview.perspective = false #\n");
    assert_eq!((settings.get(&DOCK_WIDTH), settings.get(&PERSPECTIVE)), (300.0, false));
    let folder = crate::paths::absolute("scans #2");
    settings.set(&LAST_FOLDER, Some(folder.clone()));
    settings.set(&RACK_IN_HAND, " Flesh # tones ".to_string());
    settings.keep().expect("kept");
    let again = Settings::over(memory);
    assert_eq!(again.get(&LAST_FOLDER), Some(folder));
    assert_eq!(again.get(&RACK_IN_HAND), "Flesh # tones", "but for the spaces at its ends");
    assert_eq!(again.get(&DOCK_WIDTH), 300.0);
}

/// A name or a path of two lines is none: written, its second would be a line
/// of the file.
#[test]
fn a_text_of_two_lines_is_not_written() {
    let (memory, mut settings) = over("");
    settings.set(&RACK_IN_HAND, "Bones\ndock.width = 600".to_string());
    settings.keep().expect("kept");
    assert_eq!(file(&memory), "format = 1\nrack.in_hand = \n");
    let folder = crate::paths::absolute("scans\ndock.width = 600");
    settings.set(&SLICER_PRESETS, Some(folder));
    settings.keep().expect("kept");
    assert_eq!(file(&memory), "format = 1\nrack.in_hand = \nslicer.presets = auto\n");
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
/// and what was set is still owed and still what this run has. A format
/// this build cannot place is taken for a newer build's: a later number,
/// with a comment after it or a mark before it, and what is no whole
/// number. The first `format` entry decides, wherever it stands, so one of
/// this build's below it changes nothing.
#[test]
fn a_file_of_a_newer_format_is_not_read_and_is_never_written_over() {
    for newer in [
        "format = 2\ndock.width = 400\nview.field_of_view = 60\nbrush.size = 12\n",
        "format=17\n",
        "# kept by a later build\n\nformat = 2\ndock.width = 400",
        "format = 99999999999999999999\ndock.width = 400\n",
        "format = 2 # c\ndock.width = 400\n",
        "format = 2#c\ndock.width = 400\n",
        "\u{feff}format = 2\ndock.width = 400\n",
        "format = one\ndock.width = 400\n",
        "format = -2\ndock.width = 400\n",
        "format = 1.0\ndock.width = 400\n",
        "format = 1 2\ndock.width = 400\n",
        "format =\ndock.width = 400\n",
        "format = # 1\ndock.width = 400\n",
        "dock.width = 400\nformat = 2\n",
        "dock.width = 400\nformat = one\n",
        "dock.width = 400\nformat = 2\nformat = 1\n",
    ] {
        let backend = Rc::new(Fickle::default());
        backend.files.write(&SETTINGS, newer).expect("memory refuses nothing");
        let mut settings = Settings::over(backend.clone());
        assert_eq!(settings.get(&DOCK_WIDTH), *DOCK_WIDTH.default(), "{newer:?} was read");
        settings.set(&PERSPECTIVE, false);
        let unkept = settings.keep().expect_err("a newer file was written over");
        assert_eq!(unkept, Unkept::Unplaced("settings.conf"), "after {newer:?}");
        assert_eq!(
            unkept.to_string(),
            "settings not kept: settings.conf is in a format this version does not know"
        );
        assert_eq!(backend.read(&SETTINGS), Found::Text(newer.to_string()));
        assert_eq!(backend.writes.get(), 0, "the backend was asked to write over {newer:?}");
        assert!(settings.owes(), "what was refused is no longer owed");
        assert!(!settings.get(&PERSPECTIVE), "the run lost what it could not keep");
        // And again at the next keep: still refused, still the same bytes.
        assert_eq!(settings.keep(), Err(Unkept::Unplaced("settings.conf")));
        assert_eq!(backend.read(&SETTINGS), Found::Text(newer.to_string()));
    }
}

/// The format is a number and not its spelling: 1 with a nought before it, a
/// comment after it or a byte-order mark before the file is this build's, and
/// the line is left as it was found.
#[test]
fn a_format_of_ours_is_read_however_it_is_spelled() {
    for line in ["format = 01", "format=1", "format = 1 # ours", "\u{feff}format = 1"] {
        let (memory, mut settings) = over(&format!("{line}\ndock.width = 300\n"));
        assert_eq!(settings.get(&DOCK_WIDTH), 300.0, "{line:?} was not read");
        settings.set(&DOCK_WIDTH, 400.0);
        settings.keep().expect("kept");
        assert_eq!(file(&memory), format!("{line}\ndock.width = 400\n"));
    }
}

/// A file of an older format, or with nothing in it, is not read: the defaults
/// stand. The next write replaces it whole, nothing of it is carried over, and
/// nothing is said. The first `format` entry decides, wherever it stands.
#[test]
fn a_file_of_an_older_format_is_not_read_and_is_replaced_whole() {
    for old in [
        "format = 0\ndock.width = 300\n",
        "format = 0 # the first\ndock.width = 300\n",
        "dock.width = 300\nformat = 0\n",
        "dock.width = 300\nformat = 0\nformat = 1\n",
        "",
        "\n \n",
    ] {
        let (memory, mut settings) = over(old);
        assert_eq!(settings.said_at_start(), Vec::<String>::new(), "{old:?}");
        assert_eq!(settings.get(&DOCK_WIDTH), *DOCK_WIDTH.default(), "{old:?} was read");
        settings.set(&FIELD_OF_VIEW, 50.0);
        settings.keep().expect("kept");
        assert_eq!(settings.take_said(), Vec::<String>::new(), "{old:?}");
        assert_eq!(file(&memory), "format = 1\nview.field_of_view = 50\n", "after {old:?}");
    }
}

/// A file with no `format` line at all is not read. It is set aside, every
/// byte of it, before one is begun in its place, and that is said once: at the
/// start, or at the write if it came there since. (A key that only ends in
/// `format`, and the word in a comment, are no `format` line.)
#[test]
fn a_file_with_no_format_line_is_set_aside_and_said() {
    for (number, bare) in [
        "dock.width = 300\n",
        "width = 300\n",
        "export.format = 2\ndock.width = 300\n",
        "# format = 2\ndock.width = 300\n",
    ]
    .into_iter()
    .enumerate()
    {
        for at_start in [true, false] {
            let name = format!("bare-{number}-{at_start}");
            let (places, path) = disk(&name, bare.as_bytes());
            let aside = path.with_file_name("settings-unreadable-1.conf");
            let said = "settings.conf had no format line and is kept as settings-unreadable-1.conf";
            let mut settings = Settings::load(&places);
            assert_eq!(settings.get(&DOCK_WIDTH), *DOCK_WIDTH.default(), "{bare:?} was read");
            if at_start {
                assert_eq!(settings.said_at_start(), [said]);
                assert!(!path.exists(), "{bare:?} is at its name still");
            }
            settings.set(&FIELD_OF_VIEW, 50.0);
            settings.keep().expect("kept");
            assert_eq!(settings.take_said(), if at_start { vec![] } else { vec![said] });
            assert_eq!(std::fs::read_to_string(&aside).expect("set aside"), bare);
            let begun = std::fs::read_to_string(&path).expect("begun");
            assert_eq!(begun, "format = 1\nview.field_of_view = 50\n", "after {bare:?}");
        }
    }
}

/// One that cannot be set aside is not written over: the write is refused, and
/// what was set is still owed.
#[test]
fn a_file_that_cannot_be_set_aside_is_left_as_it_is() {
    let backend = Rc::new(Fickle::default());
    let bare = "dock.width = 300\n";
    backend.files.write(&SETTINGS, bare).expect("memory refuses nothing");
    backend.refuses.set(true);
    let mut settings = Settings::over(backend.clone());
    assert_eq!(
        settings.said_at_start(),
        ["settings not read: settings.conf could not be set aside"]
    );
    settings.set(&PERSPECTIVE, false);
    let unkept = settings.keep().expect_err("it was written over");
    assert_eq!(unkept.to_string(), "settings not kept: settings.conf could not be set aside");
    assert_eq!(backend.writes.get(), 0, "the backend was asked to write over it");
    assert!(settings.owes());
    assert_eq!(file(&backend.files), bare);
}

/// The start says which file was not read, and why, and says nothing of one
/// that was, or of none.
#[test]
fn the_start_says_what_was_not_read() {
    let not_known = "settings not read: settings.conf is in a format this version does not know";
    let not_text = "settings not read: settings.conf is not a text file";
    let cases: [(&str, &[u8], &[&str]); 4] = [
        ("ours", b"format = 1\ndock.width = 400\n", &[]),
        ("newer", b"format = 2\ndock.width = 400\n", &[not_known]),
        ("word", b"format = one\ndock.width = 400\n", &[not_known]),
        ("bytes", b"format = 1\n# caf\xe9\n", &[not_text]),
    ];
    for (name, bytes, said) in cases {
        let (places, path) = disk(&format!("start-{name}"), bytes);
        let mut settings = Settings::load(&places);
        assert_eq!(settings.said_at_start(), said, "{name}");
        assert_eq!(settings.said_at_start(), Vec::<String>::new(), "{name}: said twice");
        assert_eq!(std::fs::read(&path).expect("the file"), bytes, "{name}: it was touched");
    }
    let mut settings = Settings::load(&places("start-nothing"));
    assert_eq!(settings.said_at_start(), Vec::<String>::new());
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
    // Line endings are kept as they are, and a line put at the foot ends as
    // the file's first line does, with the last line ended the same way
    // where it had no ending.
    let (memory, mut settings) =
        over("format = 1\r\ndock.width = 300\r\n\r\ndock.width=350\r\nbrush.size = 12");
    assert_eq!(settings.get(&DOCK_WIDTH), 350.0);
    settings.set(&DOCK_WIDTH, 400.0);
    settings.set(&PERSPECTIVE, false);
    settings.keep().expect("kept");
    assert_eq!(
        file(&memory),
        "format = 1\r\ndock.width = 400\r\n\r\ndock.width = 400\r\nbrush.size = 12\r\n\
         view.perspective = false\r\n"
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
    assert_eq!(backend.read(&SETTINGS), Found::Nothing);
    backend.refuses.set(false);
    settings.keep().expect("kept");
    assert!(!settings.owes());
    assert_eq!(Settings::over(backend).get(&DOCK_WIDTH), 400.0);
}

/// A value offered is written where the lines the file has by then ask for
/// it, and is what the setting is from there on; where they do not, nothing is
/// written at all and nothing is owed. One set after it goes before it, and a
/// write that fails owes it still.
#[test]
fn a_value_offered_is_written_by_what_the_file_has_then() {
    let backend = Rc::new(Fickle::default());
    let offered = |settings: &mut Settings, width: f32| {
        let here = |lines: &Lines<'_>| lines.has(&DOCK_WIDTH);
        settings.offer(&DOCK_WIDTH, move |lines| (!here(lines)).then_some(width));
    };
    let mut one = Settings::over(backend.clone());
    let mut two = Settings::over(backend.clone());
    offered(&mut one, 400.0);
    offered(&mut two, 500.0);
    assert!(one.owes() && !one.is_owed(&DOCK_WIDTH));
    assert_eq!(one.get(&DOCK_WIDTH), *DOCK_WIDTH.default(), "before it is taken");
    backend.refuses.set(true);
    one.keep().expect_err("a refused write was not said");
    assert!(one.owes(), "a write that failed is no longer owed");
    backend.refuses.set(false);
    one.keep().expect("kept");
    assert_eq!(one.get(&DOCK_WIDTH), 400.0);
    let writes = backend.writes.get();
    two.keep().expect("nothing to keep");
    assert!(!two.owes());
    assert_eq!(backend.writes.get(), writes, "written with nothing taken");
    assert_eq!(Settings::over(backend.clone()).get(&DOCK_WIDTH), 400.0);
    // With another of the file owed, that one alone is written.
    offered(&mut two, 500.0);
    two.set(&PERSPECTIVE, false);
    two.keep().expect("kept");
    let read = Settings::over(backend.clone());
    assert_eq!((read.get(&DOCK_WIDTH), read.get(&PERSPECTIVE)), (400.0, false));
    // What is set is written whatever is there.
    offered(&mut two, 500.0);
    two.set(&DOCK_WIDTH, 450.0);
    two.keep().expect("kept");
    assert_eq!(Settings::over(backend).get(&DOCK_WIDTH), 450.0);
}

/// A file with no `format` line is set aside for a line there is to write, and
/// not for an offer that comes to none.
#[test]
fn an_offer_that_comes_to_nothing_sets_no_file_aside() {
    let found = "dock.width = 400\n";
    let (memory, mut settings) = over(found);
    settings.offer(&DOCK_WIDTH, |_| None);
    settings.keep().expect("nothing to keep");
    assert_eq!(file(&memory), found);
    assert_eq!(settings.take_said(), Vec::<String>::new());
    settings.offer(&DOCK_WIDTH, |_| Some(500.0));
    settings.keep().expect("kept");
    assert_eq!(settings.take_said().len(), 1);
    assert_ne!(file(&memory), found);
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

/// On the disk, a file that is read and cannot be replaced (a person marked
/// it read-only) is the one error, naming the file, and is still owed; the
/// file is as it was.
#[test]
fn the_disk_says_a_write_that_failed() {
    let ours = b"format = 1\ndock.width = 300\n";
    let (places, path) = disk("refused", ours);
    if !crate::files::mark_read_only(&path) {
        // Root writes what is marked read-only: nothing to ask.
        return;
    }
    let mut settings = Settings::load(&places);
    assert_eq!(settings.get(&DOCK_WIDTH), 300.0, "a file marked read-only was not read");
    settings.set(&DOCK_WIDTH, 412.0);
    let unkept = settings.keep().expect_err("a file marked read-only was written");
    assert!(matches!(unkept, Unkept::Refused(_)), "{unkept:?}");
    let said = unkept.to_string();
    assert!(said.starts_with("settings not kept: settings.conf: "), "{said}");
    assert!(settings.owes());
    assert_eq!(std::fs::read(&path).expect("the file reads"), ours);
}

/// On the disk, a folder where the file goes is something there that was
/// not read: the defaults stand, the write is refused in words that name
/// the file, it is still owed, and the folder is still there.
#[test]
fn a_folder_at_the_files_name_is_not_read_and_is_left_where_it_is() {
    let places = places("folder");
    let path = places.config_file(SETTINGS.name).expect("a test's places have a folder");
    std::fs::create_dir_all(&path).expect("a folder where the file goes");
    assert!(matches!(backend::of(&places).read(&SETTINGS), Found::Unread(_)));
    let mut settings = Settings::load(&places);
    settings.set(&DOCK_WIDTH, 412.0);
    let unkept = settings.keep().expect_err("a folder was replaced by a file");
    assert!(matches!(unkept, Unkept::Unread(_)), "{unkept:?}");
    let said = unkept.to_string();
    assert!(said.starts_with("settings not kept: settings.conf could not be read: "), "{said}");
    assert!(settings.owes());
    assert!(path.is_dir(), "the folder in the way was removed");
}

/// On the disk, no file of the name, with or without a folder to hold it,
/// is nothing found: the one case that begins a file new.
#[test]
fn nothing_at_the_files_name_is_nothing_found_and_begins_a_file() {
    let places = places("nothing");
    let backend = backend::of(&places);
    assert_eq!(backend.read(&SETTINGS), Found::Nothing, "with no folder");
    let path = places.config_file(SETTINGS.name).expect("a test's places have a folder");
    std::fs::create_dir_all(path.parent().expect("a file is in a folder")).expect("its folder");
    assert_eq!(backend.read(&SETTINGS), Found::Nothing, "with a folder and no file");
    let mut settings = Settings::load(&places);
    settings.set(&DOCK_WIDTH, 412.0);
    settings.keep().expect("kept");
    assert_eq!(std::fs::read(&path).expect("the file reads"), b"format = 1\ndock.width = 412\n");
}

/// A file with one byte that is no text is there and was not read. It is
/// never written over, whatever its `format` line says: after a set and a
/// keep, and another, it is every byte it was; the refusal says the file
/// could not be read; what was set is still owed and still what this run
/// has. The defaults stand at the start, for nothing of it was read.
#[test]
fn a_file_that_is_not_text_is_not_read_and_is_never_written_over() {
    let cases: [(&str, &[u8]); 5] = [
        ("ours", b"format = 1\ndock.width = 400\n# caf\xe9\nview.field_of_view = 60\n"),
        ("newer", b"format = 2\ndock.width = 400\n# caf\xe9\n"),
        ("none", b"dock.width = 400\n\xff\n"),
        ("head", b"\xfe\xfff\0o\0r\0m\0a\0t\0"),
        ("value", b"format = 1\ndock.width = 4\x800\n"),
    ];
    for (name, bytes) in cases {
        let (places, path) = disk(&format!("not-text-{name}"), bytes);
        let mut settings = Settings::load(&places);
        assert_eq!(settings.get(&DOCK_WIDTH), *DOCK_WIDTH.default(), "{name} was read");
        settings.set(&PERSPECTIVE, false);
        for _ in 0..2 {
            let unkept = settings.keep().expect_err("a file that was not read was written over");
            assert!(matches!(unkept, Unkept::Unread(_)), "{name}: {unkept:?}");
            let said = unkept.to_string();
            assert_eq!(said, "settings not kept: settings.conf is not a text file", "{name}");
            assert_eq!(std::fs::read(&path).expect("the file reads"), bytes, "{name}");
            assert!(settings.owes(), "{name}: what was refused is no longer owed");
            assert!(!settings.get(&PERSPECTIVE), "{name}: the run lost what it could not keep");
        }
        assert_eq!(crate::files::parts_in(path.parent().expect("a folder")), Vec::<String>::new());
        // Mended by its owner, the file takes what is still owed.
        std::fs::write(&path, "format = 1\ndock.width = 400\n").expect("the file, mended");
        settings.keep().expect("kept");
        assert_eq!(
            std::fs::read_to_string(&path).expect("the file reads"),
            "format = 1\ndock.width = 400\nview.perspective = false\n",
            "{name}"
        );
    }
}

/// A file of ours that this user may no longer read when the write comes
/// is not written over either: it was read at the start, and is not at the
/// write, which is when the store asks what is there.
#[cfg(unix)]
#[test]
fn a_file_that_may_not_be_read_at_the_write_is_not_written_over() {
    use std::os::unix::fs::PermissionsExt;
    let ours = b"format = 1\ndock.width = 400\nbrush.size = 9\n";
    let (places, path) = disk("may-not", ours);
    let mut settings = Settings::load(&places);
    assert_eq!(settings.get(&DOCK_WIDTH), 400.0);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).expect("marked");
    if std::fs::read(&path).is_ok() {
        // Root reads what nobody may: nothing to ask.
        return;
    }
    settings.set(&PERSPECTIVE, false);
    let unkept = settings.keep().expect_err("a file that was not read was written over");
    assert!(matches!(unkept, Unkept::Unread(_)), "{unkept:?}");
    assert!(settings.owes());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).expect("marked");
    assert_eq!(std::fs::read(&path).expect("the file reads"), ours);
}

/// A backend that finds its file unreadable is never asked to write it,
/// and one that refuses a write says so.
#[test]
fn what_was_not_read_is_never_written_and_a_refused_write_is_said() {
    let backend = Rc::new(Fickle::default());
    let ours = "format = 1\ndock.width = 400\n";
    backend.files.write(&SETTINGS, ours).expect("memory refuses nothing");
    backend.unread.set(true);
    let mut settings = Settings::over(backend.clone());
    assert_eq!(settings.get(&DOCK_WIDTH), *DOCK_WIDTH.default(), "what was not read was read");
    settings.set(&PERSPECTIVE, false);
    let unread = Unkept::Unread("settings.conf could not be read: a fault".to_string());
    assert_eq!(settings.keep(), Err(unread.clone()));
    assert_eq!(unread.to_string(), "settings not kept: settings.conf could not be read: a fault");
    assert_eq!(backend.writes.get(), 0, "the backend was asked to write over what it did not read");
    backend.unread.set(false);
    settings.keep().expect("kept");
    assert_eq!(
        file(&backend.files),
        "format = 1\ndock.width = 400\nview.perspective = false\n",
        "what the file held went with the write"
    );
    backend.refuses.set(true);
    settings.set(&PERSPECTIVE, true);
    settings.keep().expect_err("a refused write was not said");
}

/// A file that begins with a byte-order mark is ours all the same: it is
/// read, and a write keeps the mark and every line it did not set. A
/// comment after the format's number changes nothing either.
#[test]
fn a_mark_before_the_format_line_or_a_comment_after_it_is_still_ours() {
    for (ours, written) in [
        (
            "\u{feff}format = 1\ndock.width = 400\n# mine\n",
            "\u{feff}format = 1\ndock.width = 400\n# mine\nview.perspective = false\n",
        ),
        (
            "format = 1 # c\ndock.width = 400\n",
            "format = 1 # c\ndock.width = 400\nview.perspective = false\n",
        ),
        (
            "\u{feff}# by hand\r\nformat=1#c\r\ndock.width = 400\r\n",
            "\u{feff}# by hand\r\nformat=1#c\r\ndock.width = 400\r\nview.perspective = false\r\n",
        ),
    ] {
        let (places, path) = disk("marked", ours.as_bytes());
        let mut settings = Settings::load(&places);
        assert_eq!(settings.get(&DOCK_WIDTH), 400.0, "{ours:?} was not read");
        settings.set(&PERSPECTIVE, false);
        settings.keep().expect("kept");
        assert_eq!(std::fs::read(&path).expect("the file reads"), written.as_bytes(), "{ours:?}");
        assert_eq!(Settings::load(&places).get(&DOCK_WIDTH), 400.0);
    }
}

/// A file of this build's format is ours wherever its `format` line stands
/// among its entries: with a setting above it, it is read, and a write of
/// another key keeps that setting's line and every other where it was. The
/// first `format` entry decides, so a later one that disagrees changes
/// nothing.
#[test]
fn a_file_of_ours_with_a_setting_above_its_format_line_is_read_and_written_by_line() {
    for (ours, written) in [
        (
            "dock.width = 400\nformat = 1\n",
            "dock.width = 400\nformat = 1\nview.perspective = false\n",
        ),
        (
            "# mine\ndock.width = 400\nbrush.size = 12\n\nformat = 1 # c\ncores.threads = 1\n",
            "# mine\ndock.width = 400\nbrush.size = 12\n\nformat = 1 # c\ncores.threads = 1\n\
             view.perspective = false\n",
        ),
        (
            "dock.width = 400\nformat = 1\nformat = 2\n",
            "dock.width = 400\nformat = 1\nformat = 2\nview.perspective = false\n",
        ),
    ] {
        let (memory, mut settings) = over(ours);
        assert_eq!(settings.get(&DOCK_WIDTH), 400.0, "{ours:?} was not read");
        settings.set(&PERSPECTIVE, false);
        settings.keep().expect("a file of ours was refused");
        assert_eq!(file(&memory), written, "after {ours:?}");
        assert_eq!(Settings::over(memory).get(&DOCK_WIDTH), 400.0, "{ours:?} lost a line");
    }
}

/// What is on the store does nothing else in a test than it does for a
/// person, and knows no platform: no `cfg!(test)` and no `target_arch` in
/// the store or in a module ported to it, outside the backend. So a test
/// reaches the write path. A module ported to the store is added here, but for
/// `app/sketching.rs`, whose clock a test sets.
#[test]
fn the_store_and_what_is_ported_do_in_a_test_what_they_do_for_a_person() {
    let ported = [
        "app/cores.rs",
        "app/ui_scale.rs",
        "app/dock_width.rs",
        "app/view_lens.rs",
        "app/pen_buttons.rs",
        "app/pen_settings.rs",
        "devices/pen/buttons.rs",
        "app/pooling.rs",
    ];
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
/// standard library's own calls, or one renamed, copied or linked into
/// place.
const BARE_WRITES: [&str; 7] = [
    "fs::write",
    "File::create",
    "File::options",
    "OpenOptions",
    "fs::rename",
    "fs::copy",
    "fs::hard_link",
];

/// The functions among those, which a braced import (`use std::fs::{self,
/// write};`) brings in under a name with no `fs::` before it.
const BARE_NAMES: [&str; 4] = ["write", "rename", "copy", "hard_link"];

/// Why a bare write stands today.
#[derive(Debug, Clone, Copy)]
enum Stands {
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
/// stand. No settings file does: those off
/// the store are in `docs/guidelines/settings.md`, and are written through
/// `files::keep` or `files::write_replacing`.
const BARE_WRITERS: [(&str, usize, Stands); 4] = [
    ("app/phases.rs", 1, Stands::ALogWrittenAsItGoes),
    ("app/replay.rs", 1, Stands::ALogWrittenAsItGoes),
    ("crash.rs", 1, Stands::TheCrashReport),
    ("update/apply.rs", 16, Stands::TheUpdater),
];

/// The lines of `code` that write a file with no door, or bring a function
/// that does in under a bare name.
fn bare_writes(code: &str) -> Vec<&str> {
    let imports_a_writer = |line: &str| {
        line.split_once("fs::{").is_some_and(|(_, names)| {
            names
                .split(|letter: char| !(letter.is_alphanumeric() || letter == '_'))
                .any(|name| BARE_NAMES.contains(&name))
        })
    };
    code.lines()
        .filter(|line| BARE_WRITES.iter().any(|bare| line.contains(bare)) || imports_a_writer(line))
        .collect()
}

/// No file of the application writes a file but through the one writer
/// (`files`), except the lines [`BARE_WRITERS`] counts, each with its
/// reason. The whole crate is read, so nothing has to be remembered: a new
/// bare write anywhere fails here, and so does a row whose file has fewer
/// than it says, so that the list only shrinks.
///
/// What it sees is a line that names a writer of the standard library:
/// the call, or the import that brings it in (`use std::fs::write;`, and
/// `use std::fs::{self, write};` on one line). What it cannot see: a
/// braced import broken over several lines, the module under another name
/// (`use std::fs as disk;`), a file written by another crate's call (a
/// picture's `save`), and what `application_code` cannot.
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
/// store, by either spelling, each of the other writers, and the import
/// that brings one in under a bare name; and it passes over the one
/// writer's own name, a read, and an import that brings in no writer.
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
        "std::fs::File::options().write(true).open(path)",
        "std::fs::rename(&part, &path)",
        "std::fs::copy(&part, &path)",
        "std::fs::hard_link(&part, &path)",
        "use std::fs::write;",
        "use std::fs::{self, write};",
        "use std::fs::{write};",
        "use std::{fs::{read, rename}, path::Path};",
        "use std::fs::{copy, hard_link};",
    ] {
        assert_eq!(bare_writes(line), [line]);
    }
    for line in [
        "crate::files::write_replacing(&path, text.as_bytes())",
        "std::fs::read(path)",
        "use std::fs::{self, read_to_string};",
        "use std::fs::{Metadata, read};",
        "write!(out, \"{text}\")",
    ] {
        assert!(bare_writes(line).is_empty(), "{line}");
    }
}

/// A line a settings file may hold, with its ending.
fn a_line() -> impl Strategy<Value = String> {
    let keys: Vec<&str> = every().map(|setting| setting.key()).collect();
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
        for setting in every() {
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
        // With and without a byte-order mark at the head, which is kept: it
        // is in the first line of each side of the comparison below.
        for mark in ["", "\u{feff}"] {
            let mut found = format!("{mark}format = 1\n{}", lines.concat());
            if !ended {
                found.truncate(found.trim_end_matches(['\n', '\r']).len());
            }
            let (memory, mut settings) = over(&found);
            settings.set(&DOCK_WIDTH, width);
            settings.keep().expect("memory refuses nothing");
            let written = file(&memory);
            let is_the_keys = |line: &&str| {
                crate::paths::entry(line).is_some_and(|(key, _)| key == DOCK_WIDTH.key())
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
                let (was, is) = (places(&before), places(&after));
                prop_assert_eq!(is, was, "{:?} became {:?}", found, written);
            }
            let held = width.held(DOCK_WIDTH.range());
            prop_assert_eq!(Settings::over(memory).get(&DOCK_WIDTH), held);
        }
    }

    /// A file with one byte that is no text, anywhere in it, is every byte
    /// it was after a set and a keep, whatever else it holds and whatever
    /// heads it; nothing of it was read, and the keep says so. (The lines
    /// are of the letters `a_line` makes, which are one byte each, so one
    /// byte above them is never text.)
    #[test]
    fn a_file_with_a_byte_that_is_no_text_is_left_every_byte_it_has(
        head in prop_oneof![Just("format = 1\n"), Just("format = 2\n"), Just("")],
        lines in proptest::collection::vec(a_line(), 0..8),
        stray in 0x80u8..=0xff,
        at in any::<proptest::sample::Index>(),
    ) {
        let mut bytes = format!("{head}{}", lines.concat()).into_bytes();
        bytes.insert(at.index(bytes.len() + 1), stray);
        let (places, path) = disk("stray", &bytes);
        let mut settings = Settings::load(&places);
        prop_assert_eq!(settings.get(&DOCK_WIDTH), *DOCK_WIDTH.default());
        settings.set(&DOCK_WIDTH, 412.0);
        let kept = settings.keep();
        prop_assert!(matches!(kept, Err(Unkept::Unread(_))), "{:?}", kept);
        prop_assert!(settings.owes());
        prop_assert_eq!(std::fs::read(&path).expect("the file reads"), bytes);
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
    let folder = match std::env::var_os("HANI_MEASURE_IN") {
        Some(parent) => {
            hani_core::testing::Scratch::under(std::path::Path::new(&parent), "settings-measured")
        }
        None => hani_core::testing::Scratch::new("settings-measured"),
    };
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
}
