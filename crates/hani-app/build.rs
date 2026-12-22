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

use std::process::Command;

fn main() {
    // Only rerun when the checked-out commit actually moves. Git says where the
    // files are: in a worktree `.git` is a file, and a path under it that is not
    // there makes cargo build the crate again at every run (issue 622). `HEAD`
    // changes with the branch and its log with every commit made on it. With
    // neither, outside a checkout, the variables below are what is watched.
    for name in ["HEAD", "logs/HEAD"] {
        if let Some(path) = git_path(name) {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    // An edit makes the stamp say `-dirty`, so it is asked again after one.
    // Each of these compiles the application again anyway.
    for sources in ["src", "../hani-core/src", "../hani-gpu/src", "../hani-evdev/src"] {
        println!("cargo:rerun-if-changed={sources}");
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

    let Ok(output) = Command::new("git").args(["rev-parse", "--short", "HEAD"]).output() else {
        return;
    };
    if !output.status.success() {
        return;
    }
    let Ok(commit) = String::from_utf8(output.stdout) else {
        return;
    };
    let commit = commit.trim();
    if commit.is_empty() {
        return;
    }

    // A tree with uncommitted changes is not the commit it names, and a report
    // that says it is sends someone reading it to code that never ran.
    let dirty = Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=no"])
        .output()
        .is_ok_and(|out| out.status.success() && !out.stdout.is_empty());

    println!("cargo:rustc-env=HANI_COMMIT={commit}{}", if dirty { "-dirty" } else { "" });
}

/// Where git keeps `name` for this checkout, if the file is there.
fn git_path(name: &str) -> Option<String> {
    let output = Command::new("git").args(["rev-parse", "--git-path", name]).output().ok()?;
    let path = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (output.status.success() && std::path::Path::new(&path).is_file()).then_some(path)
}
