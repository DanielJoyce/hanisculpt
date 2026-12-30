// SPDX-License-Identifier: AGPL-3.0-only

//! Two rules of the house that no compiler or lint holds, read from every
//! crate's source outside its tests.

use std::path::Path;

use crate::ui::tests::{code_under, strings_in};

/// The crates below the application.
const BELOW: [&str; 3] = ["hani-core", "hani-gpu", "hani-evdev"];

/// The code of `crates`' `named` ones: each file's path and what it holds.
fn code_of(crates: &Path, named: &[&str]) -> Vec<(String, String)> {
    let of = |name: &&str| code_under(&crates.join(name).join("src"));
    let shown = |path: &Path| path.strip_prefix(crates).unwrap_or(path).display().to_string();
    named.iter().flat_map(of).map(|(path, code)| (shown(&path), code)).collect()
}

fn crates() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the crates folder")
}

/// The strings that hold two hyphens for a dash: between two spaces, or at
/// an end of the string or of a line of it. An option of a command has a
/// letter after it.
fn dashes(code: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (path, code) in code {
        for string in strings_in(code) {
            let at_an_end = string.starts_with("-- ") || string.ends_with(" --");
            if string.contains(" -- ")
                || string.contains(" --\\")
                || string.contains("}--")
                || at_an_end
            {
                found.push(format!("{path}: {string}"));
            }
        }
    }
    found
}

/// The house writes no dashes, and two hyphens are one by another spelling
/// (issue 547). In what the application says; comments are left to the
/// guide's sentence, where a shell's `--` and a table's rule are not told
/// from a dash without a list.
#[test]
fn no_string_has_two_hyphens_for_a_dash() {
    let named = [&BELOW[..], &["hani-app"]].concat();
    let code = code_of(crates(), &named);
    assert!(code.len() > 200, "only {} files were read", code.len());
    let found = dashes(&code);
    assert!(found.is_empty(), "a colon, brackets or a full stop:\n{}", found.join("\n"));
}

/// The lines that read the environment while the application runs; `env!`
/// is the compiler's.
fn readers(code: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (path, code) in code {
        for line in code.lines().filter(|line| line.contains("env::") || line.contains("env as ")) {
            found.push(format!("{path}: {}", line.trim()));
        }
    }
    found
}

/// The engine, the renderer and the tablet's crate are told what they need
/// and read no environment (issue 542): principle 8. A lint would ask every
/// test that reads one, in every crate, for an exception.
#[test]
fn nothing_below_the_application_reads_the_environment() {
    let found = readers(&code_of(crates(), &BELOW));
    assert!(found.is_empty(), "hand it in from the application:\n{}", found.join("\n"));
}

/// Both scans see what is planted in a crate's code, and nothing in a
/// comment, a test, an option of a command or a compiler's `env!`.
#[test]
fn the_scans_see_what_is_planted() {
    let folder = super::test_support::Scratch::new("source-scan");
    let src = folder.join("hani-core").join("src");
    std::fs::create_dir_all(&src).unwrap();
    let hyphens = "-".repeat(2);
    let planted = |source: &str| {
        std::fs::write(src.join("lib.rs"), source.replace("DASH", &hyphens)).unwrap();
        let code = code_of(&folder, &["hani-core"]);
        (dashes(&code).len(), readers(&code).len())
    };
    assert_eq!(planted("fn f() { say(\"it stopped DASH try again\") }"), (1, 0));
    assert_eq!(planted("fn f() { say(\"it stopped DASH\\\n  try again\") }"), (1, 0));
    assert_eq!(planted("fn f() { say(format!(\"{why} DASH\")) }"), (1, 0));
    assert_eq!(planted("fn f() { say(\"DASH try again\") }"), (1, 0));
    assert_eq!(planted("fn f() { say(format!(\"a{n}DASHb\")) }"), (1, 0));
    assert_eq!(planted("use std::{env as e, fs};\nfn f() { e::var(\"A\"); }"), (0, 1));
    assert_eq!(planted("fn f() { std::env::var(\"A\"); }"), (0, 1));
    assert_eq!(planted("use std::env::var_os;\nfn f() { var_os(\"A\"); }"), (0, 1));
    let quiet = "// a DASH b, std::env::var\nfn f() { run(\"DASHversion\"); env!(\"A\"); }\n\
                 #[cfg(test)]\nmod tests { fn t() { std::env::var(\"a DASH b\"); } }";
    assert_eq!(planted(quiet), (0, 0));
}
