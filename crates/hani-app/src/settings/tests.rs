// SPDX-License-Identifier: AGPL-3.0-only

//! The settings store's rules, each stated once and for every setting the
//! registry has: a setting added to the table is walked by these with
//! nothing written for it. What the application does with the four ported
//! settings is tested beside each (`app/cores.rs`, `app/ui_scale.rs`,
//! `app/dock_width.rs`, `app/view_lens.rs`) and in
//! `app/settings_tests.rs`.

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

/// Each setting has a file, a key and a control, and no two share a key in
/// one file, or a control: the store's map and issue 452's walk both go by
/// them.
#[test]
fn every_setting_has_a_key_and_a_control_of_its_own() {
    let mut ids = std::collections::BTreeSet::new();
    let mut controls = std::collections::BTreeSet::new();
    for setting in ALL {
        let (name, key, control) = (setting.file().name, setting.key(), setting.control());
        assert!(!name.is_empty() && !key.is_empty() && !control.0.is_empty(), "{name} {key}");
        assert_ne!(key, FORMAT_KEY, "a setting has the key of the line that heads the file");
        assert!(!key.contains(['=', '#', ' ', '\n']), "{key:?} would not read back as a key");
        assert!(ids.insert((name, key)), "{key} is twice in {name}");
        assert!(controls.insert(control), "{control:?} changes two settings");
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

/// A key the registry does not know is dropped at the next write, and the
/// file written holds the `format` line and each setting once, in the
/// registry's order.
#[test]
fn a_key_nobody_knows_is_dropped_at_the_next_write() {
    let (memory, mut settings) =
        over("format = 1\nold.key = 3\ndock.width = 300\n# a note\nold.other = x\n");
    assert_eq!(settings.get(&DOCK_WIDTH), 300.0);
    settings.set(&PERSPECTIVE, false);
    settings.keep().expect("kept");
    assert_eq!(
        file(&memory),
        "format = 1\ncores.threads = auto\ndock.width = 300\ninterface.scale = auto\n\
         view.field_of_view = 45\nview.perspective = false\n"
    );
    let keys: Vec<String> = ALL.iter().map(|setting| format!("{} = ", setting.key())).collect();
    let written = file(&memory);
    let lines: Vec<&str> = written.lines().skip(1).collect();
    assert_eq!(lines.len(), keys.len());
    for (line, key) in lines.iter().zip(&keys) {
        assert!(line.starts_with(key.as_str()), "{line:?} is not the line of {key:?}");
    }
}

/// A file that the `format` line does not head, or that is of another
/// format, is not read: the defaults stand. The next write replaces it
/// whole, and nothing of it is carried over.
#[test]
fn a_file_of_another_format_is_not_read_and_is_replaced_whole() {
    for old in [
        "dock.width = 300\n",
        "format = 2\ndock.width = 300\n",
        "format = 0\ndock.width = 300\n",
        "dock.width = 300\nformat = 1\n",
        "width = 300\n",
    ] {
        let (memory, mut settings) = over(old);
        assert_eq!(settings.get(&DOCK_WIDTH), *DOCK_WIDTH.default(), "{old:?} was read");
        settings.set(&FIELD_OF_VIEW, 50.0);
        settings.keep().expect("kept");
        assert_eq!(
            file(&memory),
            "format = 1\ncores.threads = auto\ndock.width = 276\ninterface.scale = auto\n\
             view.field_of_view = 50\nview.perspective = true\n",
            "after {old:?}"
        );
    }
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

/// Two copies of the application over the same file: each writes what it
/// changed and takes the rest from the file, so neither puts back what the
/// other had changed.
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
    assert_eq!(other.get(&DOCK_WIDTH), 400.0, "the second copy holds what it did not write");
    // What both changed is the last one's.
    one.set(&FIELD_OF_VIEW, 30.0);
    one.keep().expect("kept");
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
        "format = 1\ncores.threads = auto\ndock.width = 412\ninterface.scale = 1.25\n\
         view.field_of_view = 45\nview.perspective = true\n"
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

/// The store and the modules ported to it touch no file themselves and do
/// nothing else in a test than they do for a person: no `cfg!(test)`, and
/// no `std::fs` but the backend's, whose one write is the application's one
/// writer. So a test reaches the write path, and what it writes goes where
/// the places it was given say. A module ported to the store is added to
/// the list.
#[test]
fn the_store_and_what_is_ported_write_through_the_one_door() {
    let ported = [
        "settings.rs",
        "settings/registry.rs",
        "settings/value.rs",
        "app/cores.rs",
        "app/ui_scale.rs",
        "app/dock_width.rs",
        "app/view_lens.rs",
    ];
    let code = crate::ui::tests::application_code();
    let of = |name: &str| {
        let found: Vec<&String> = code
            .iter()
            .filter(|(path, _)| path.ends_with(std::path::Path::new("src").join(name)))
            .map(|(_, code)| code)
            .collect();
        assert_eq!(found.len(), 1, "{name} was found {} times", found.len());
        found[0]
    };
    for name in ported {
        let code = of(name);
        for banned in ["cfg!(test)", "std::fs", "fs::write", "paths::config_file", "target_arch"] {
            assert!(!code.contains(banned), "{name} has `{banned}`");
        }
    }
    let backend = of("settings/backend.rs");
    assert!(
        backend.contains("files::write_replacing("),
        "the disk is not written by the one writer"
    );
    for banned in ["cfg!(test)", "fs::write", "File::create", "OpenOptions", "fs::rename"] {
        assert!(!backend.contains(banned), "settings/backend.rs has `{banned}`");
    }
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
