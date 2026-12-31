// SPDX-License-Identifier: AGPL-3.0-only

//! Where a test's application keeps its files (issue 194).
//!
//! An application built by a test once took the user's crash report, set
//! aside the user's autosave when it could not read it, and read the user's
//! recent list, all before the test could point it anywhere else. Now it is
//! handed its places when it is built: the user's in `Hani::new`, a folder
//! of the test's own in `with_tablet`.

use super::test_support::*;
use super::*;
use crate::message::StudioMessage;
use crate::paths::Places;
use std::path::{Path, PathBuf};

/// What a crash report looks like to `with_devices`, which reads the line
/// after `message:`.
const CRASH: &str = "message:\n  a canary, not a crash\n";
/// Not a `.hani`, so an application that looks at it sets it aside.
const UNREADABLE: &[u8] = b"a canary, not an autosave";
/// The one file the planted recent list names: absolute, as the list
/// keeps only absolute paths, on whatever platform runs the tests, and
/// never made.
///
/// The same path in every process. Under `test_root()`, which is each
/// process's own, a child that wrote a list over the parent's would have
/// left other bytes there though the application did nothing (issue 320).
fn recent_canary() -> PathBuf {
    crate::paths::absolute("a-canary-sculpt.hani")
}

/// Put a crash report, an unreadable autosave and a recent list where
/// `places` keeps them.
fn plant(places: &Places) {
    let recent = format!("{}\n", recent_canary().display());
    for (path, bytes) in [
        (crate::crash::report_path(places), CRASH.as_bytes()),
        (Hani::default_autosave_path(places), UNREADABLE),
        (crate::recent::Recent::path(places), recent.as_bytes()),
    ] {
        let path = path.expect("a test's places are never none");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
    }
}

/// Every file under `root`, with what is in it, so that a file taken,
/// moved, rewritten or added shows as a difference.
fn everything_under(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                found.push((path.clone(), std::fs::read(&path).unwrap_or_default()));
            }
        }
    }
    found.sort();
    found
}

/// Every file in the folders the application keeps under the three bases.
/// Only these: what a library or the system writes elsewhere under a home
/// (a font cache, a shader cache) is not the application's.
fn users_files(bases: [&Path; 3]) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found: Vec<_> = bases
        .iter()
        .map(|base| base.join("hanisculpt"))
        .flat_map(|folder| everything_under(&folder))
        .collect();
    found.sort();
    found
}

/// The files that are in one of `before` and `after` and not the same in
/// the other: taken, moved, rewritten or added.
fn differences(before: &[(PathBuf, Vec<u8>)], after: &[(PathBuf, Vec<u8>)]) -> Vec<String> {
    before
        .iter()
        .chain(after)
        .filter(|file| !(before.contains(file) && after.contains(file)))
        .map(|(path, _)| path.display().to_string())
        .collect()
}

/// The guard on [`built_by_a_test_in_a_process_of_its_own`]: set only by
/// the test that starts it, to the temporary directory it gives it.
const CHILD: &str = "HANI_TEST_PLACES_CHILD";

/// **The user's crash report, autosave and recent list are not touched by a
/// test that builds the application**, whatever the environment says the
/// user's folders are.
///
/// The environment is the whole process's, and the tests share a process,
/// so this one starts the test binary again with an environment of its own,
/// twice: once with `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_STATE_HOME`
/// set, as `scripts/cargo-serial.sh` sets them, and once with them unset
/// and `HOME` pointing at the scratch folder, as a plain `cargo test` on a
/// desktop has them. In each, the user's folders hold a crash report, an
/// autosave this build cannot read and a recent list.
#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_test_build_leaves_the_users_files_alone() {
    let child = format!(
        "{}::built_by_a_test_in_a_process_of_its_own",
        module_path!().split_once("::").map_or(module_path!(), |(_, rest)| rest)
    );
    // `HOME` alone says where the folders are on Linux only; elsewhere the
    // platform is asked, and the variables are what a test can move.
    let environments: &[bool] = if cfg!(target_os = "linux") { &[true, false] } else { &[true] };
    for &with_xdg in environments {
        let root = Scratch::new(&format!("places-user-{with_xdg}"));
        let home = root.join("home");
        let xdg = |kind: &str| root.join("xdg").join(kind);
        let (config, data, state) = if with_xdg {
            (xdg("config"), xdg("data"), xdg("state"))
        } else {
            (home.join(".config"), home.join(".local/share"), home.join(".local/state"))
        };
        let users = Places::in_bases(&config, &data, &state);
        plant(&users);
        let bases = [config.as_path(), data.as_path(), state.as_path()];
        let before = users_files(bases);
        assert_eq!(before.len(), 3, "the canaries were not all planted");
        // The child's temporary directory, and so its own test folder and
        // the sculpt it saves there, inside `root`, which goes with it.
        let tmp = root.join("tmp");
        std::fs::create_dir_all(&tmp).unwrap();

        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .args([child.as_str(), "--exact", "--ignored", "--test-threads=1"])
            .env(CHILD, &tmp)
            .env("HOME", &home)
            .env("TMPDIR", &tmp)
            .env("TMP", &tmp)
            .env("TEMP", &tmp);
        if with_xdg {
            command
                .env("XDG_CONFIG_HOME", &config)
                .env("XDG_DATA_HOME", &data)
                .env("XDG_STATE_HOME", &state);
        } else {
            command
                .env_remove("XDG_CONFIG_HOME")
                .env_remove("XDG_DATA_HOME")
                .env_remove("XDG_STATE_HOME");
        }
        let output = command.output().expect("the test binary should start again");
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && said.contains("1 passed"),
            "the child did not run and pass (XDG set: {with_xdg}):\n{said}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );

        let changed = differences(&before, &users_files(bases));
        assert!(
            changed.is_empty(),
            "a test build took, moved, rewrote or added these in the user's folders \
             (XDG set: {with_xdg}): {changed:#?}"
        );
    }
}

/// The half of [`a_test_build_leaves_the_users_files_alone`] that runs in a
/// process of its own. Ignored, and does nothing unless that test started
/// it: in the shared process the environment it is given is not its own.
///
/// It builds the application as every test does, keeps a brush, saves one
/// that came and takes one in from a file, saves, and clears a
/// skipped build, which writes `update.conf` through the free functions of
/// `crate::paths`. And it checks the folder those give a test build, with
/// the same canaries in it, so that the fence on them is not all that
/// stands between the constructor and the user's files.
#[test]
#[ignore = "started by a_test_build_leaves_the_users_files_alone"]
fn built_by_a_test_in_a_process_of_its_own() {
    let Some(tmp) = std::env::var_os(CHILD) else {
        return;
    };
    // Else its folder is beside every other test's, and stays there if this
    // process is killed (issue 320).
    let own = crate::paths::test_root();
    assert!(own.starts_with(&tmp), "{} is outside the folder this was given", own.display());
    let fenced = Places::of_user();
    plant(&fenced);
    let before = everything_under(crate::paths::test_root());

    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    assert!(!app.crashed_last_session, "the build took a crash report that was not its own");
    let saved = crate::paths::test_root().join("elsewhere").join("sculpt.hani");
    std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
    app.save_project(&saved);
    update(&mut app, Message::Kept(KeptMessage::SkipCleared));
    // Brushes by the three roads that write one: they are under the test's
    // own folder, so they were written, and not in the user's.
    update(&mut app, Message::Studio(StudioMessage::PresetNamed("Canary".into())));
    update(&mut app, Message::Studio(StudioMessage::PresetSaved));
    update(&mut app, Message::Studio(StudioMessage::LazyChanged(12.0)));
    update(&mut app, Message::Keep(crate::message::KeepMessage::Save));
    assert_eq!(app.status, "brush saved: Canary");
    let file = ("finch.brush".to_string(), "format = 1\nFinch = brush:Clay\n".to_string());
    update(&mut app, Message::Studio(StudioMessage::BrushImported(Some(vec![Ok(file)]))));
    let brushes = app.places.data_file("brushes").expect("a test's places are never none");
    assert!(brushes.starts_with(crate::paths::test_root()), "{}", brushes.display());
    let kept: Vec<_> = everything_under(&brushes)
        .into_iter()
        .filter_map(|(path, _)| Some(path.file_name()?.to_str()?.to_string()))
        .collect();
    assert_eq!(kept.len(), 2, "{kept:?}");

    // Only what was planted: the save and the cleared skip write files of
    // their own under the same root, which is what it is for.
    let planted: Vec<_> = everything_under(crate::paths::test_root())
        .into_iter()
        .filter(|(path, _)| before.iter().any(|(was, _)| was == path))
        .collect();
    let changed = differences(&before, &planted);
    assert!(
        changed.is_empty(),
        "a test build took, moved or rewrote these in the folder the free functions \
         give a test: {changed:#?}"
    );
}

/// **A test build reads its own folder**, as `Hani::new` reads the user's:
/// a crash report there is taken and said, an autosave there that this
/// build cannot read is set aside before the timer can overwrite it, and
/// the recent list there is the one offered.
///
/// So the constructor still reads everything it read, and at the same
/// moment; only where from has changed. And `with_tablet` leaves the status
/// line as the constructor left it.
#[test]
fn a_test_build_reads_its_own_folder_as_a_launch_reads_the_users() {
    let own = Places::of_this_test();
    plant(&own);

    let app = Hani::with_tablet(crate::tablet::Tablet::inert());

    assert!(app.crashed_last_session, "the crash report was not taken");
    assert!(app.status.contains("crashed"), "the status said: {}", app.status);
    let report = crate::crash::report_path(&own).unwrap();
    assert!(!report.exists(), "the crash report was read rather than taken");

    let autosave = Hani::default_autosave_path(&own).unwrap();
    assert!(!autosave.exists(), "the unreadable autosave was left for the timer");
    let aside = autosave.with_file_name("autosave-unreadable-1.hani");
    assert_eq!(std::fs::read(&aside).ok().as_deref(), Some(UNREADABLE));

    assert_eq!(app.recent.paths(), [recent_canary()]);
}
