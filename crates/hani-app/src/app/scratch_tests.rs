// SPDX-License-Identifier: AGPL-3.0-only

//! Every test's folder in the temporary directory is a
//! `hani_core::testing::Scratch`, which removes it whether the test passes,
//! fails or panics (issue 528). A gate used to leave about 190 MB there.

use std::path::{Path, PathBuf};

/// Every `.rs` file under `dir`, but in a build folder.
fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.expect("an entry reads").path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name != "target") {
                rust_files(&path, found);
            }
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
}

/// The lines of every crate's code, tests, benches and examples, comments
/// left out, that name the temporary directory; but for the one helper that
/// may.
fn who_names_the_temporary_directory(crates: &Path) -> Vec<String> {
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    let mut found = Vec::new();
    for path in files {
        let shown = path.strip_prefix(crates).unwrap_or(&path).to_string_lossy().replace('\\', "/");
        if shown == "hani-core/src/testing/scratch.rs" {
            continue;
        }
        let source =
            std::fs::read_to_string(&path).expect("a source file reads").replace("\r\n", "\n");
        let code = crate::ui::tests::without_comments(&source);
        for (number, line) in code.lines().enumerate() {
            if line.contains(["temp", "_dir"].concat().as_str()) {
                found.push(format!("{shown}:{}: {}", number + 1, line.trim()));
            }
        }
    }
    found
}

#[test]
fn no_test_makes_its_folder_in_the_temporary_directory_by_hand() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the crates folder");
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    assert!(
        files.len() > 300,
        "the scan found only {} files under {}",
        files.len(),
        crates.display()
    );
    let found = who_names_the_temporary_directory(crates);
    assert!(
        found.is_empty(),
        "use hani_core::testing::Scratch (test_support has it), which removes its folder \
         however the test ends:\n{}",
        found.join("\n")
    );
}

/// The scan sees a maker where one is planted, and not one in a comment.
#[test]
fn the_scan_sees_a_folder_made_by_hand() {
    let crates = super::test_support::Scratch::new("scan");
    let tests = crates.join("hani-core").join("tests");
    std::fs::create_dir_all(&tests).unwrap();
    // Spelt in two, so that this file is not found by its own scan.
    let maker = ["std::env::temp", "_dir()"].concat();
    std::fs::write(tests.join("quiet.rs"), format!("// {maker} in a comment\n")).unwrap();
    std::fs::write(
        tests.join("loud.rs"),
        format!("#[test]\nfn t() {{\n    let d = {maker}.join(\"x\");\n}}\n"),
    )
    .unwrap();
    let found = who_names_the_temporary_directory(&crates);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("hani-core/tests/loud.rs:3:"), "{found:?}");
}
