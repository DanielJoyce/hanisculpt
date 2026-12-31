// SPDX-License-Identifier: AGPL-3.0-only

//! Stamp the build with the commit it was built from.
//!
//! `build_commit()` reads `HANI_COMMIT`, which this sets. Without it every
//! build names its commit as `unknown`, at the foot of an issue among other
//! places, and a report filed after a fault was mended cannot be told from
//! one filed before.
//!
//! No dependency: `git` is asked directly, and if it is not there (a source
//! tarball, a sandboxed builder) the variable is simply not set and
//! `build_commit()` falls back exactly as it did before. A build must not fail
//! because it happened outside a checkout.

use std::path::Path;
use std::process::Command;

/// What the application is compiled from, from this crate's folder. An edit to
/// one of these is what the stamp calls `-dirty`, and is what it is asked again
/// after: one list for both, or a stamp is kept that is no longer so (issue
/// 626). `scripts/gate_reach_test.py` fails for a file that a source compiles
/// in and that is under none of them, and for one of them with nothing in it
/// that is compiled in. A `src` is whole, with its tests; what only a test
/// includes from elsewhere is not here.
pub const COMPILED_IN: [&str; 15] = [
    "build.rs",
    "Cargo.toml",
    "src",
    "../hani-core/Cargo.toml",
    "../hani-core/src",
    "../hani-gpu/Cargo.toml",
    "../hani-gpu/src",
    "../../Cargo.toml",
    "../../Cargo.lock",
    "../../rust-toolchain.toml",
    "../../assets/brand",
    "../../assets/fonts",
    "../../assets/paints",
    "../../docs/help",
    "../../LICENSE",
];

/// And on Linux, the one system that `hani-evdev` is built for.
pub const COMPILED_IN_ON_LINUX: [&str; 2] = ["../hani-evdev/Cargo.toml", "../hani-evdev/src"];

fn main() {
    let here = Path::new(".");
    let linux = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "linux");
    for path in checked_out(here) {
        println!("cargo:rerun-if-changed={path}");
    }
    // A path that is not there makes cargo build the crate again at every run
    // (issue 622).
    for path in sources(linux).into_iter().filter(|path| here.join(path).exists()) {
        println!("cargo:rerun-if-changed={path}");
    }
    println!("cargo:rerun-if-env-changed=HANI_COMMIT");

    // **The build ordinal, and it MUST be emitted before the early return
    // below.** A git SHA has no order, so `HANI_COMMIT` can answer "is the
    // published build different from mine" and never "is it newer". The release
    // workflow sets this to `1000 + github.run_number`; nothing sets it locally,
    // and `None` is what makes the updater structurally inert on a developer's
    // machine rather than one keystroke away from overwriting their own binary.
    //
    // The ordering is not stylistic. A workflow may set `HANI_COMMIT`, and an emission
    // placed after that guard would then never run in exactly the case that needs
    // it, and `Swatinem/rust-cache` would then serve a warm build-script output
    // and publish a binary reporting the PREVIOUS run's ordinal -- silently,
    // and self-perpetuating from then on. `release.yml` reads the ordinal back
    // out of the built binary for the same reason: this comment is a request,
    // and that check is the enforcement.
    println!("cargo:rerun-if-env-changed=HANI_BUILD");
    if let Some(build) = std::env::var_os("HANI_BUILD") {
        // Passed through as text and parsed at the far end. A build script
        // cannot fail usefully here -- `panic!` would break `cargo build` for a
        // typo in an environment variable -- and `build_number` refusing to
        // parse it has the same effect as never setting it: an inert updater.
        println!("cargo:rustc-env=HANI_BUILD={}", build.to_string_lossy());
    }

    // An explicit value wins, so a release pipeline that knows better than git
    // -- a tag, a build number -- can say so.
    if std::env::var_os("HANI_COMMIT").is_some() {
        return;
    }

    if let Some(commit) = commit(here, linux) {
        println!("cargo:rustc-env=HANI_COMMIT={commit}");
    }
}

/// The lists above, for one system.
pub fn sources(linux: bool) -> Vec<&'static str> {
    let on_linux: &[_] = if linux { &COMPILED_IN_ON_LINUX } else { &[] };
    [&COMPILED_IN, on_linux].concat()
}

/// The files that change when another commit is checked out. Git says where
/// they are: in a worktree `.git` is a file. `HEAD` changes with the branch, and
/// its log with every commit made on it. The branch's own file does too, and is
/// there where the logs are turned off (`core.logAllRefUpdates`); only a branch
/// packed away (`git pack-refs`) in a checkout without logs has neither. With
/// none, outside a checkout, the sources and the variables are what is watched.
pub fn checked_out(here: &Path) -> Vec<String> {
    let branch = git(here, &["symbolic-ref", "-q", "HEAD"]);
    let names = ["HEAD", "logs/HEAD"].into_iter().chain(branch.as_deref());
    names
        .filter_map(|name| git(here, &["rev-parse", "--git-path", name]))
        .filter(|path| here.join(path).is_file())
        .collect()
}

/// The commit that is checked out, with `-dirty` if one of the [`sources`] is
/// not as it is there: such a tree is not the commit it names, and a report
/// that says it is sends someone reading it to code that never ran. `here` is
/// this crate's folder.
pub fn commit(here: &Path, linux: bool) -> Option<String> {
    let commit = git(here, &["rev-parse", "--short", "HEAD"])?;
    let mut asked = vec!["status", "--porcelain", "--untracked-files=no", "--"];
    asked.extend(sources(linux));
    let dirty = git(here, &asked).is_some();
    Some(if dirty { commit + "-dirty" } else { commit })
}

/// What git tells the programs that its hooks run of the repository the hook is
/// for. Each is believed before the folder git is asked in: in a linked
/// worktree `GIT_DIR` alone makes that folder the top of the tree, where the
/// lists above lead out of the repository and nothing is found to be dirty.
pub const OF_A_HOOK: [&str; 3] = ["GIT_DIR", "GIT_INDEX_FILE", "GIT_WORK_TREE"];

/// What git answers in a folder, if it does and it is not nothing.
fn git(here: &Path, asked: &[&str]) -> Option<String> {
    let mut command = Command::new("git");
    for name in OF_A_HOOK {
        command.env_remove(name);
    }
    let output = command.current_dir(here).args(asked).output().ok()?;
    let answer = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (output.status.success() && !answer.is_empty()).then_some(answer)
}
