// SPDX-License-Identifier: AGPL-3.0-only

//! Help's *Open the issue tracker* (issue 433): it asks the opener for the
//! one address, and where nothing opens it the status line gives the
//! address instead. The opener under test opens nothing (`links.rs`).

use super::test_support::*;
use super::*;

/// The issue message hands the opener the tracker's address, once, and
/// closes the menu.
#[test]
fn the_issue_tracker_is_handed_to_the_opener() {
    let mut app = app();
    drop(crate::links::opened());
    update(&mut app, Message::TopMenuToggled(TopMenu::Help));
    update(&mut app, Message::IssueOpened);
    assert_eq!(crate::links::opened(), [crate::links::ISSUES]);
    assert_eq!(app.status, "opened the issue tracker");
    assert_eq!(app.top_menu, None);
}

/// Where nothing opens links, the status line says so, and gives the
/// address to be typed.
#[test]
fn where_nothing_opens_it_the_address_is_said() {
    let mut app = app();
    crate::links::fail_opening(Some("nothing would open the link (no handler)"));
    update(&mut app, Message::IssueOpened);
    crate::links::fail_opening(None);
    assert_eq!(crate::links::opened(), [crate::links::ISSUES]);
    assert_eq!(
        app.status,
        format!(
            "could not open the issue tracker: nothing would open the link (no handler); it is \
             at {}",
            crate::links::ISSUES
        )
    );
}
