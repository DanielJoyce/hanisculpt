// SPDX-License-Identifier: AGPL-3.0-only

//! A stand-in of the browser's storage, for the tests: one that several tabs
//! have, and that can be shut off or full.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use super::{NotInPage, PageStorage};

/// What the tabs of one page share.
#[derive(Default)]
pub(crate) struct Page {
    pub(crate) texts: RefCell<BTreeMap<String, String>>,
    /// What it answers whatever it is asked.
    pub(crate) says: RefCell<Option<NotInPage>>,
    /// A name whose text it will not give.
    pub(crate) withholds: RefCell<Option<String>>,
    /// How many bytes it takes, names and texts together, if it is not
    /// without end.
    pub(crate) holds: Cell<Option<usize>>,
}

impl Page {
    fn answers(&self) -> Result<(), NotInPage> {
        self.says.borrow().clone().map_or(Ok(()), Err)
    }

    pub(crate) fn has(&self, name: &str) -> Option<String> {
        self.texts.borrow().get(name).cloned()
    }

    pub(crate) fn holding(name: &str, text: &str) -> Rc<Self> {
        let page = Self::default();
        page.texts.borrow_mut().insert(name.into(), text.into());
        Rc::new(page)
    }
}

impl PageStorage for Rc<Page> {
    fn text(&self, name: &str) -> Result<Option<String>, NotInPage> {
        self.answers()?;
        if self.withholds.borrow().as_deref() == Some(name) {
            return Err(NotInPage::Other("no text".into()));
        }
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

    fn names(&self) -> Result<Vec<String>, NotInPage> {
        self.answers()?;
        Ok(self.texts.borrow().keys().cloned().collect())
    }
}

/// The page whose storage the paths under [`super::PAGE`] are in, on this
/// thread: one for a test, whatever it opens.
pub(crate) fn of_this_test() -> Rc<Page> {
    thread_local! {
        static PAGE: Rc<Page> = Rc::default();
    }
    PAGE.with(Rc::clone)
}
