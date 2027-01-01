// SPDX-License-Identifier: AGPL-3.0-only

//! The settings in the storage of a page (issue 453), over a stand-in of the
//! browser's: one that several tabs have, and that can be shut off or full.
//! `web.js`'s side of it is tested in a browser (`scripts/web_store_test.js`).

use std::cell::RefCell;
use std::collections::BTreeMap;

use super::super::backend::{InPage, NotInPage, PageStorage};
use super::*;

/// What the tabs of one page share.
#[derive(Default)]
pub(crate) struct Page {
    texts: RefCell<BTreeMap<String, String>>,
    /// What it answers whatever it is asked.
    pub(crate) says: RefCell<Option<NotInPage>>,
    /// How many bytes it takes, names and texts together, if it is not
    /// without end.
    holds: Cell<Option<usize>>,
}

impl Page {
    fn answers(&self) -> Result<(), NotInPage> {
        self.says.borrow().clone().map_or(Ok(()), Err)
    }

    fn has(&self, name: &str) -> Option<String> {
        self.texts.borrow().get(name).cloned()
    }

    fn holding(name: &str, text: &str) -> Rc<Self> {
        let page = Self::default();
        page.texts.borrow_mut().insert(name.into(), text.into());
        Rc::new(page)
    }
}

impl PageStorage for Rc<Page> {
    fn text(&self, name: &str) -> Result<Option<String>, NotInPage> {
        self.answers()?;
        Ok(self.has(name))
    }

    fn put(&self, name: &str, text: &str) -> Result<(), NotInPage> {
        self.answers()?;
        let mut texts = self.texts.borrow().clone();
        texts.insert(name.into(), text.into());
        let bytes = texts.iter().map(|(name, text)| name.len() + text.len()).sum::<usize>();
        if self.holds.get().is_some_and(|holds| bytes > holds) {
            return Err(NotInPage::NoRoom);
        }
        *self.texts.borrow_mut() = texts;
        Ok(())
    }

    fn remove(&self, name: &str) -> Result<(), NotInPage> {
        self.answers()?;
        self.texts.borrow_mut().remove(name);
        Ok(())
    }
}

/// A tab opened on `page`: what it reads as it starts.
pub(crate) fn tab(page: &Rc<Page>) -> Settings {
    Settings::over(Rc::new(InPage(page.clone())))
}

/// What is set in one visit is there in the next.
#[test]
fn a_page_opened_again_has_what_was_set() {
    let page = Rc::new(Page::default());
    let mut visit = tab(&page);
    assert_eq!(visit.said_at_start(), Vec::<String>::new(), "a first visit is told something");
    visit.set(&WELCOME_SHOWN, false);
    visit.set(&DOCK_WIDTH, 400.0);
    visit.keep().expect("kept");
    let next = tab(&page);
    assert!(!next.get(&WELCOME_SHOWN));
    assert_eq!(next.get(&DOCK_WIDTH), 400.0);
    assert_eq!(
        page.has("settings.conf").as_deref(),
        Some("format = 1\ndock.width = 400\nwelcome.show = false\n")
    );
}

/// Two tabs are two copies: each writes its own lines alone.
#[test]
fn a_tab_does_not_put_back_what_another_changed() {
    let page = Rc::new(Page::default());
    let (mut one, mut other) = (tab(&page), tab(&page));
    one.set(&DOCK_WIDTH, 400.0);
    one.keep().expect("kept");
    other.set(&PERSPECTIVE, false);
    other.keep().expect("kept");
    let next = tab(&page);
    assert_eq!(next.get(&DOCK_WIDTH), 400.0, "the second tab put the first's width back");
    assert!(!next.get(&PERSPECTIVE));
}

/// Storage that is shut off is said once as the page starts and once of the
/// writes, for all the files there are; what was set is owed, and is kept
/// beside what is there once the storage is back.
#[test]
fn storage_shut_off_is_said_once_and_loses_nothing() {
    let page = Page::holding("settings.conf", "format = 1\ndock.width = 400\n");
    *page.says.borrow_mut() = Some(NotInPage::ShutOff);
    let mut settings = tab(&page);
    let why = "the browser lets this page keep nothing";
    assert_eq!(settings.said_at_start(), [format!("settings not read: {why}")]);
    settings.set(&PERSPECTIVE, false);
    settings.set(&PEN_TILT, !settings.get(&PEN_TILT));
    settings.keep().expect_err("kept nowhere");
    let not_kept = format!("settings not kept: {why}");
    assert_eq!(settings.unkept().collect::<Vec<_>>(), [not_kept.as_str()]);
    *page.says.borrow_mut() = None;
    settings.keep().expect("kept");
    assert_eq!(settings.unkept().count(), 0);
    let next = tab(&page);
    assert!(!next.get(&PERSPECTIVE));
    assert_eq!(next.get(&DOCK_WIDTH), 400.0, "what it could not read, it wrote over");
}

/// Full storage refuses with words that name the file, and has what it had.
#[test]
fn full_storage_is_said_and_keeps_what_it_had() {
    let had = "format = 1\ndock.width = 400\n";
    let page = Page::holding("settings.conf", had);
    page.holds.set(Some("settings.conf".len() + had.len()));
    let mut settings = tab(&page);
    settings.set(&PERSPECTIVE, false);
    let unkept = settings.keep().expect_err("there is no room");
    assert_eq!(
        unkept.to_string(),
        "settings not kept: settings.conf: the browser has no room for it"
    );
    assert_eq!(page.has("settings.conf").as_deref(), Some(had));
    page.holds.set(None);
    settings.keep().expect("kept");
    assert!(!tab(&page).get(&PERSPECTIVE));
}

/// What the browser says for itself is passed on, and what it could not read
/// is not written over.
#[test]
fn what_the_browser_says_is_said_with_the_file() {
    let page = Page::holding("settings.conf", "format = 1\n");
    *page.says.borrow_mut() = Some(NotInPage::Other("it is not text".into()));
    let mut settings = tab(&page);
    assert!(
        settings
            .said_at_start()
            .contains(&"settings not read: settings.conf: it is not text".to_string())
    );
    settings.set(&PERSPECTIVE, false);
    let unkept = settings.keep().expect_err("it was written over");
    assert_eq!(unkept.to_string(), "settings not kept: settings.conf: it is not text");
}

/// One with no `format` line is set aside under the disk's names: past one
/// another text has, and under the one an earlier try left. With no room for
/// the copy it stays where it is.
#[test]
fn a_text_with_no_format_line_is_set_aside_in_the_page() {
    let bare = "dock.width = 300\n";
    let said = "settings.conf had no format line and is kept as settings-unreadable-2.conf";
    for second in [None, Some(bare)] {
        let page = Page::holding("settings.conf", bare);
        page.texts.borrow_mut().insert("settings-unreadable-1.conf".into(), "other".into());
        if let Some(text) = second {
            page.texts.borrow_mut().insert("settings-unreadable-2.conf".into(), text.into());
        }
        assert_eq!(tab(&page).said_at_start(), [said], "{second:?}");
        assert_eq!(page.has("settings.conf"), None);
        assert_eq!(page.has("settings-unreadable-1.conf").as_deref(), Some("other"));
        assert_eq!(page.has("settings-unreadable-2.conf").as_deref(), Some(bare));
        assert_eq!(page.texts.borrow().len(), 2);
    }
    let page = Page::holding("settings.conf", bare);
    page.holds.set(Some("settings.conf".len() + bare.len()));
    assert_eq!(
        tab(&page).said_at_start(),
        ["settings not read: settings.conf could not be set aside: the browser has no room for it"]
    );
    assert_eq!(page.has("settings.conf").as_deref(), Some(bare));
}

/// The names are those the disk sets a file aside by.
#[test]
fn a_page_sets_aside_by_the_names_the_disk_does() {
    let bare = "dock.width = 300\n";
    let (places, _) = disk("page-names", bare.as_bytes());
    let page = Page::holding("settings.conf", bare);
    assert_eq!(tab(&page).said_at_start(), Settings::load(&places).said_at_start());
}
