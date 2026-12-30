// SPDX-License-Identifier: AGPL-3.0-only

//! What `build.rs` stamps a build with and what it watches, asked of its own
//! functions in a small repository (issue 626). That its list has every file
//! that is compiled in, and none that is gone, is
//! `scripts/gate_reach_test.py`'s to say.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::app::test_support::Scratch;

#[path = "../../../build.rs"]
#[allow(dead_code, reason = "its `main` is cargo's to run")]
mod script;

/// Git in a folder, with nobody's settings, and of the repository that folder
/// is in though a hook of another runs the tests.
fn git(folder: &Path, asked: &[&str]) {
    let mut command = Command::new("git");
    for name in script::OF_A_HOOK {
        command.env_remove(name);
    }
    let done = command
        .current_dir(folder)
        .envs([("GIT_CONFIG_GLOBAL", "/dev/null"), ("GIT_CONFIG_NOSYSTEM", "1")])
        .args(["-c", "user.name=a", "-c", "user.email=a@example.invalid"])
        .args(asked)
        .output()
        .expect("git is there");
    assert!(done.status.success(), "git {asked:?}: {}", String::from_utf8_lossy(&done.stderr));
}

/// A repository with one commit of a little of what the application is made
/// of.
fn repository(scratch: &Scratch) -> PathBuf {
    let root = scratch.join("tree");
    for file in FILES {
        let file = root.join(file);
        std::fs::create_dir_all(file.parent().expect("a folder")).expect("made");
        std::fs::write(file, "as committed\n").expect("written");
    }
    git(&root, &["init", "-q", "-b", "main"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "one"]);
    root
}

/// The application's folder in a repository.
const APP: &str = "crates/hani-app";

const FILES: [&str; 8] = [
    "README.md",
    "Cargo.lock",
    "assets/fonts/a.otf",
    "crates/hani-app/src/main.rs",
    "crates/hani-core/src/lib.rs",
    "crates/hani-evdev/src/lib.rs",
    "docs/help/paints.md",
    "scripts/paint_overrides.tsv",
];

fn stamp(here: &Path, linux: bool) -> String {
    script::commit(here, linux).expect("a commit is checked out")
}

#[test]
fn a_build_is_dirty_for_what_is_compiled_in_and_for_nothing_else() {
    let scratch = Scratch::new("build-stamp-dirty");
    let root = repository(&scratch);
    let here = root.join(APP);
    let clean = stamp(&here, true);
    assert!(clean.chars().all(|letter| letter.is_ascii_hexdigit()), "{clean}");
    for file in FILES {
        let path = root.join(file);
        std::fs::write(&path, "edited\n").expect("written");
        for linux in [true, false] {
            let compiled_in = match file {
                "README.md" | "scripts/paint_overrides.tsv" => false,
                "crates/hani-evdev/src/lib.rs" => linux,
                _ => true,
            };
            let expected = if compiled_in { format!("{clean}-dirty") } else { clean.clone() };
            assert_eq!(stamp(&here, linux), expected, "{file}, on Linux: {linux}");
        }
        std::fs::write(&path, "as committed\n").expect("written");
        assert_eq!(stamp(&here, true), clean, "{file} put back");
    }
    std::fs::remove_dir_all(root.join("docs/help")).expect("removed");
    assert_eq!(stamp(&here, true), format!("{clean}-dirty"), "a whole folder gone");
    // As a release is built: from a checkout with a build folder beside it.
    let fresh = scratch.join("fresh");
    git(&root, &["clone", "-q", ".", fresh.to_str().expect("a plain path")]);
    std::fs::create_dir(fresh.join("target")).expect("made");
    assert_eq!(stamp(&fresh.join(APP), true), clean);
}

#[test]
fn a_commit_changes_a_file_that_is_watched_with_the_logs_on_or_off() {
    for logs in ["true", "false"] {
        let scratch = Scratch::new("build-stamp-watched");
        let first = repository(&scratch);
        git(&first, &["config", "core.logAllRefUpdates", logs]);
        std::fs::remove_dir_all(first.join(".git/logs")).expect("the log of the first commit");
        let tree = scratch.join("worktree");
        git(
            &first,
            &["worktree", "add", "-q", "-b", "a/branch", tree.to_str().expect("a plain path")],
        );
        for here in [first.join(APP), tree.join(APP)] {
            let read = || -> Vec<(String, Vec<u8>)> {
                let watched = script::checked_out(&here);
                let bytes = |path: &String| std::fs::read(here.join(path)).expect("is there");
                watched.iter().map(|path| (path.clone(), bytes(path))).collect()
            };
            let before = read();
            git(&here, &["commit", "-q", "--allow-empty", "-m", "two"]);
            assert!(
                before
                    .iter()
                    .any(|(path, was)| std::fs::read(here.join(path)).ok().as_ref() != Some(was)),
                "logs {logs}: none of {:?} changed",
                before.iter().map(|(path, _)| path).collect::<Vec<_>>()
            );
        }
    }
}

/// The two tests above, run again as a hook of some other repository runs them:
/// they pass, so the stamp is of the folder it is asked in, and that repository
/// is as it was.
#[test]
fn the_repository_of_a_hook_is_neither_asked_nor_written_to() {
    let scratch = Scratch::new("build-stamp-hook");
    let hooked = repository(&scratch);
    let kept = || {
        ["HEAD", "refs/heads/main", "logs/HEAD", "config", "index"]
            .map(|name| std::fs::read(hooked.join(".git").join(name)).expect("is there"))
    };
    let before = kept();
    let here = module_path!().split_once("::").map_or(module_path!(), |(_, rest)| rest);
    let done = Command::new(std::env::current_exe().expect("the test binary"))
        .arg(format!("{here}::a_build_is_dirty_for_what_is_compiled_in_and_for_nothing_else"))
        .arg(format!("{here}::a_commit_changes_a_file_that_is_watched_with_the_logs_on_or_off"))
        .args(["--exact", "--test-threads=1"])
        .env("GIT_DIR", hooked.join(".git"))
        .env("GIT_INDEX_FILE", hooked.join(".git/index"))
        .env("GIT_WORK_TREE", &hooked)
        .output()
        .expect("the test binary starts again");
    let said = String::from_utf8_lossy(&done.stdout);
    assert!(done.status.success() && said.contains("2 passed"), "{said}");
    assert!(kept() == before, "the repository of the hook was written to");
}
