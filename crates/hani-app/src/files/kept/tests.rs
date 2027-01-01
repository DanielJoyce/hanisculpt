// SPDX-License-Identifier: AGPL-3.0-only

//! The two places the small texts are in, side by side: what one does, the
//! other does.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use hani_core::testing::Scratch;

use super::*;
use crate::files::write_replacing;
use crate::paths::Places;

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = entries_in(folder)
        .unwrap_or_default()
        .iter()
        .map(|path| path.file_name().expect("a name").to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// A text written is read, listed in its own folder alone, replaced whole and
/// taken away, on the disk and in a page by the same calls.
#[test]
fn a_page_does_with_a_text_what_the_disk_does() {
    let scratch = Scratch::new("453-kept");
    for root in [scratch.to_path_buf(), PathBuf::from(PAGE)] {
        let folder = root.join("brushes");
        let file = folder.join("caf\u{e9}.brush");
        assert_eq!(names(&folder), Vec::<String>::new());
        assert_eq!(read(&file).expect_err("nothing").kind(), ErrorKind::NotFound);
        assert_eq!(remove(&file).expect_err("nothing").kind(), ErrorKind::NotFound);
        assert!(!is_there(&file));

        write_replacing(&file, b"one").expect("written");
        write_replacing(&file, b"two").expect("written over");
        write_replacing(&root.join("brushes-other/a.brush"), b"").expect("written");
        write_replacing(&root.join("keys.conf"), b"").expect("written");
        assert_eq!(read(&file).expect("read"), "two");
        assert_eq!(names(&folder), ["caf\u{e9}.brush"]);
        assert!(
            is_there(&file) && entries_in(&folder).expect("listed").iter().all(|it| is_file(it))
        );

        remove(&file).expect("taken away");
        assert_eq!(names(&folder), Vec::<String>::new());
    }
}

/// A page that refuses says which file and why, and has what it had.
#[test]
fn a_page_that_refuses_says_which_file_and_why() {
    let page = stand_in::of_this_test();
    let file = Path::new(PAGE).join("racks/Inks.rack");
    write_replacing(&file, b"had").expect("written");
    page.holds.set(Some(20));
    assert_eq!(
        write_replacing(&file, &[b'a'; 30]),
        Err("Inks.rack: the browser has no room for it".to_string())
    );
    assert_eq!(read(&file).expect("read"), "had");
    *page.says.borrow_mut() = Some(NotInPage::ShutOff);
    let why = "the browser lets this page keep nothing";
    assert_eq!(write_replacing(&file, b"a"), Err(format!("Inks.rack: {why}")));
    assert_eq!(read(&file).expect_err("refused").to_string(), why);
    assert_eq!(remove(&file).expect_err("refused").to_string(), why);
    assert!(entries_in(Path::new(PAGE)).is_err());
}

/// What a page cannot have asks [`Places::on_disk`], and there is none.
#[test]
fn a_page_is_no_disk() {
    let page = Places::of_a_page();
    assert!(page.on_disk().is_none() && page.state_file("autosave").is_none());
    assert_eq!(crate::recent::Recent::path(&page), None);
    assert!(Places::of_its_own("453-disk").on_disk().is_some());
}
