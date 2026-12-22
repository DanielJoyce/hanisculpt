// SPDX-License-Identifier: AGPL-3.0-only

//! Every test's folder in the temporary directory is a
//! `hani_core::testing::Scratch`, which removes it whether the test passes,
//! fails or panics (issue 528). A gate used to leave about 190 MB there.

use std::path::Path;

/// What names the temporary directory: the call, and a string that spells
/// its path or the variable that moves it.
const WORDS: [&str; 3] = ["temp_dir", "\"/tmp", "\"TMPDIR"];

/// The files that may name it: the helper itself, and this scan, which
/// spells the words above.
const SKIPPED: [&str; 2] =
    ["hani-core/src/testing/scratch.rs", "hani-app/src/app/scratch_tests.rs"];

/// Strings that name a path in the temporary directory and make nothing
/// there, by file: a title, the slicer's guard handing a path to `echo`,
/// the program path a desktop entry is written with, a bundle check, an
/// update never installed; and the child of `places_tests` whose `TMPDIR`
/// is a folder inside a `Scratch`.
const ONLY_STRINGS: [(&str, &str); 10] = [
    ("hani-app/src/app/saving_tests.rs", "\"/tmp/dragon.hani\""),
    ("hani-app/src/app/prompt_tests.rs", "\"/tmp/does-not-matter\""),
    ("hani-app/src/slicer.rs", "\"/tmp/x.hani\""),
    ("hani-app/src/slicer.rs", "\"/tmp/x\""),
    ("hani-app/src/slicer.rs", "\"/tmp/x.sh\""),
    ("hani-app/src/slicer.rs", "\"/tmp/x.stl\""),
    ("hani-app/src/slicer.rs", "\"/tmp/x.3MF\""),
    ("hani-app/src/desktop_entry.rs", "\"/tmp/hanisculpt\""),
    ("hani-app/src/update/apply.rs", "\"/tmp/x/Some Thing.app/Contents/MacOS/exe\""),
    ("hani-app/src/app/places_tests.rs", "\"TMPDIR\""),
];

/// The lines of every crate's code, tests, benches and examples, comments
/// left out, that name the temporary directory, but for what may.
fn who_names_the_temporary_directory(crates: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for path in crate::ui::tests::rust_files(crates) {
        let shown = path.strip_prefix(crates).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        if SKIPPED.contains(&shown.as_str()) {
            continue;
        }
        let source =
            std::fs::read_to_string(&path).expect("a source file reads").replace("\r\n", "\n");
        let code = crate::ui::tests::without_comments(&source);
        for (number, line) in code.lines().enumerate() {
            let rest = ONLY_STRINGS
                .iter()
                .filter(|(file, _)| *file == shown)
                .fold(line.to_string(), |rest, (_, string)| rest.replace(string, ""));
            if WORDS.iter().any(|word| rest.contains(word)) {
                found.push(format!("{shown}:{}: {}", number + 1, line.trim()));
            }
        }
    }
    found
}

#[test]
fn no_test_makes_its_folder_in_the_temporary_directory_by_hand() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the crates folder");
    let files = crate::ui::tests::rust_files(crates).len();
    assert!(files > 300, "the scan found only {files} files under {}", crates.display());
    let found = who_names_the_temporary_directory(crates);
    assert!(
        found.is_empty(),
        "use hani_core::testing::Scratch (test_support has it), which removes its folder \
         however the test ends:\n{}",
        found.join("\n")
    );
}

/// The scan sees each word where one is planted, and not in a comment, not
/// in a string allowed in its own file, and not in a string allowed only
/// in another.
#[test]
fn the_scan_sees_a_folder_made_by_hand() {
    let crates = super::test_support::Scratch::new("scan");
    let tests = crates.join("hani-core").join("tests");
    std::fs::create_dir_all(&tests).unwrap();
    let slicer = crates.join("hani-app").join("src");
    std::fs::create_dir_all(&slicer).unwrap();
    // Each word as a test would write it.
    let makers = [
        "std::env::temp_dir().join(\"x\")",
        "std::path::Path::new(\"/tmp/made-by-hand\")",
        "std::env::var(\"TMPDIR\").unwrap()",
    ];
    for (word, maker) in WORDS.into_iter().zip(makers) {
        assert!(maker.contains(word), "{maker} has no {word}");
        std::fs::write(tests.join("quiet.rs"), format!("// {maker} in a comment\n")).unwrap();
        std::fs::write(
            tests.join("loud.rs"),
            format!("#[test]\nfn t() {{\n    let d = {maker};\n}}\n"),
        )
        .unwrap();
        let found = who_names_the_temporary_directory(&crates);
        assert_eq!(found.len(), 1, "{word}: {found:?}");
        assert!(found[0].starts_with("hani-core/tests/loud.rs:3:"), "{word}: {found:?}");
    }
    // A string allowed in the slicer is allowed there and nowhere else.
    std::fs::remove_file(tests.join("loud.rs")).unwrap();
    let allowed = "    open(&slicer, Path::new(\"/tmp/x.stl\"));\n";
    std::fs::write(slicer.join("slicer.rs"), allowed).unwrap();
    std::fs::write(tests.join("loud.rs"), allowed).unwrap();
    let found = who_names_the_temporary_directory(&crates);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("hani-core/tests/loud.rs:1:"), "{found:?}");
}
