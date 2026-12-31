// SPDX-License-Identifier: AGPL-3.0-only

//! The recent files' rows, in the File menu and on the welcome screen (issue
//! 526): one of a file that is gone goes, and one of a file this build cannot
//! read is greyed and says why.

use super::test_support::*;
use super::*;
use crate::message::TopMenu;
use crate::ui::tips_drawn_by;

/// What the tips of both views of the list say that name `path`.
fn rows(app: &Hani, path: &std::path::Path) -> [Vec<String>; 2] {
    let shown = path.display().to_string();
    let named = |tips: Vec<String>| -> Vec<String> {
        tips.into_iter().filter(|tip| tip.starts_with(&shown)).collect()
    };
    let welcome = named(tips_drawn_by(|| drop(app.welcome_card_in(false))));
    let menu = named(tips_drawn_by(|| drop(app.top_menu_panel_in(TopMenu::File, false))));
    [welcome, menu]
}

fn listing(scratch: &Scratch, path: &std::path::Path) -> Hani {
    let mut app = app_over(scratch.places());
    app.page = None;
    app.recent.record(path);
    app
}

/// Gone, or a folder at its name: the row goes from both, and from the file
/// the list is kept in.
#[test]
fn a_row_of_a_file_that_is_gone_goes() {
    for a_folder in [false, true] {
        let scratch = Scratch::new("recent-gone");
        let path = scratch.join("gone.hani");
        if a_folder {
            std::fs::create_dir_all(&path).expect("a folder");
        }
        let mut app = listing(&scratch, &path);
        let shown = path.display().to_string();
        assert_eq!(rows(&app, &path), [[shown.clone()], [shown]], "the fixture's rows");
        update(&mut app, Message::Document(DocumentMessage::OpenRecent(path.clone())));
        assert!(app.status.starts_with("could not open "), "{}", app.status);
        assert_eq!(rows(&app, &path), [Vec::<String>::new(), Vec::new()], "a folder: {a_folder}");
        assert!(crate::recent::Recent::load(&scratch.places()).is_empty(), "it is kept still");
    }
}

/// Refused by this build: the row stands, does nothing, and its tip says what
/// the refusal said. It is a row again once the file is one this build wrote,
/// and at the next start, which may be another build's.
#[test]
fn a_row_of_a_file_this_build_refuses_is_greyed_and_says_why() {
    let scratch = Scratch::new("recent-refused");
    let path = scratch.join("older.hani");
    let mut writer = with_ball(6.0);
    writer.save_project(&path);
    let mut bytes = std::fs::read(&path).expect("the project");
    bytes[8..10].copy_from_slice(&1_u16.to_le_bytes());
    std::fs::write(&path, bytes).expect("an older build's file");

    let mut app = listing(&scratch, &path);
    update(&mut app, Message::Document(DocumentMessage::OpenRecent(path.clone())));
    let (_, why) = app.status.split_once(": ").expect("a refusal");
    assert!(why.contains("older"), "{why}");
    let refused = format!("{}\n{why}", path.display());
    assert_eq!(rows(&app, &path), [[refused.clone()], [refused]]);
    assert!(app.recent_row(&path).1.is_none(), "the row can be pressed");
    assert_eq!(app.recent.paths(), std::slice::from_ref(&path));

    let next = app_over(scratch.places());
    assert!(next.recent_row(&path).1.is_some(), "the next start greys it unread");

    app.save_project(&path);
    assert!(app.recent_row(&path).1.is_some(), "greyed still: {}", app.status);
}

/// One there is no memory for may open the next time, so its row is as it was.
#[test]
fn a_row_of_a_file_there_is_no_memory_for_can_be_pressed() {
    let scratch = Scratch::new("recent-no-room");
    let path = scratch.join("large.hani");
    std::fs::write(&path, hani_core::testing::project_that_comes_to(3 << 29)).expect("a file");
    let mut app = listing(&scratch, &path);
    with_spare(&mut app, || Some(1));
    update(&mut app, Message::Document(DocumentMessage::OpenRecent(path.clone())));
    assert!(app.status.contains("of memory to spare"), "{}", app.status);
    assert!(app.recent_row(&path).1.is_some(), "it was greyed");
}
