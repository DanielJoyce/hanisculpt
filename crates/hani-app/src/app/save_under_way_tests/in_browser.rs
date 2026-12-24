// SPDX-License-Identifier: AGPL-3.0-only

//! What may be done while a browser is keeping a sculpt (`app/shelf.rs`,
//! issue 660). The same code runs on the desktop, so it is driven here. The
//! task that asks the browser is dropped, and the test is the browser: it
//! answers with [`Browser::answer`], when it likes.

use std::sync::Arc;

use super::*;
use crate::app::workbench::Piece;
use crate::message::{AfterFetch, ShelfMessage, WorkbenchMessage};

const OVER_QUOTA: &str = "over quota";

/// An application with a stroke in its document, in a browser.
struct Browser {
    it: Running,
}

impl Browser {
    fn new(name: &str) -> Self {
        Self { it: Running::new(name) }
    }

    /// *Save* in the shelf's card, under `name`. The browser has not
    /// answered.
    fn store(&mut self, name: &str) {
        self.tell(Message::Shelf(ShelfMessage::NameTyped(name.into())));
        self.tell(Message::Shelf(ShelfMessage::SaveHere));
        assert!(self.it.app.saves.under_way(), "{}", self.it.app.status);
    }

    /// Send a message whose task asks the browser for something.
    fn tell(&mut self, message: Message) {
        update(&mut self.it.app, message);
    }

    /// The browser's answer to the store under way, with nothing after it.
    fn answer(&mut self, name: &str, result: Result<(), &str>) {
        self.tell(saved(name, result));
    }

    /// The browser's last answer, and what waited for it.
    fn answer_and_run(&mut self, name: &str, result: Result<(), &str>) {
        self.it.send(saved(name, result));
        self.it.run();
    }

    fn work(&self) -> (u64, u64) {
        (self.it.app.documents, digest(&self.it.app))
    }

    fn unsaved(&self) -> bool {
        self.it.app.document_unsaved()
    }

    fn status(&self) -> &str {
        &self.it.app.status
    }

    fn name(&self) -> Option<&str> {
        self.it.app.project_path.as_deref().and_then(Path::to_str)
    }
}

fn saved(name: &str, result: Result<(), &str>) -> Message {
    let result = result.map_err(str::to_string);
    Message::Shelf(ShelfMessage::Saved { name: name.into(), result })
}

/// A sculpt the browser kept, there to be opened.
fn fetched() -> Message {
    let bytes = with_ball(6.0).project_bytes().expect("a sculpt's bytes");
    Message::Shelf(ShelfMessage::Fetched {
        name: "Kept".into(),
        result: Ok(Some(Arc::new(bytes))),
        then: AfterFetch::Open,
    })
}

/// What puts another document in this one's place without a chooser.
fn replacers(folder: &Scratch) -> Vec<Message> {
    let other = folder.join("other.hani");
    with_ball(6.0).save_project(&other);
    vec![
        Message::NewSculpt,
        Message::ResetSphere,
        Message::OpenRecent(other.clone()),
        Message::OpenChosen(Some(other)),
        Message::ImportLoaded(crate::message::ImportPayload::new(Ok(imported_with(None)))),
        fetched(),
    ]
}

/// A kept sculpt that arrives with the workbench up goes in the model's
/// place and not the piece's, as a file chosen there does, and asks about
/// the model's work first.
#[test]
fn a_kept_sculpt_that_arrives_on_the_workbench_goes_in_the_models_place() {
    for changed in [false, true] {
        let mut browser = Browser::new("fetched-on-the-bench");
        browser.it.app.unsaved = changed;
        browser.tell(Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        browser.tell(fetched());

        let app = &browser.it.app;
        assert!(!app.on_the_bench(), "it opened in the piece's place");
        assert_eq!(app.confirm.is_some(), changed, "{}", app.status);
        if changed {
            assert!(app.unsaved && app.project_path.is_none(), "the model was replaced unasked");
            browser.tell(Message::ConfirmAnswered(ConfirmChoice::Discard));
        }
        assert_eq!(browser.name(), Some("Kept.hani"), "{}", browser.status());
    }
}

/// A sculpt being kept is in no store until the browser says so: it is
/// marked, the page warns, and nothing takes its place. Kept, what waited
/// goes ahead unasked; refused, nothing does, the sculpt is unsaved, the
/// status line says why, and it is asked about.
#[test]
fn nothing_replaces_a_sculpt_the_browser_has_not_kept_yet() {
    let folder = Scratch::new("store-then-replace-other");
    for refused in [false, true] {
        for message in replacers(&folder) {
            let mut browser = Browser::new("store-then-replace");
            let work = browser.work();
            browser.store("Mine");
            assert!(browser.unsaved() && browser.it.starred(), "marked saved at the press");
            browser.it.send(message.clone());
            browser.it.app.warn_if_unsaved();

            assert!(browser.it.app.shelf.warning, "{message:?}: the page can be left unasked");
            assert_eq!(browser.work(), work, "{message:?} went ahead of the browser");
            assert!(browser.it.app.confirm.is_none(), "{message:?}");

            let result = if refused { Err(OVER_QUOTA) } else { Ok(()) };
            browser.answer_and_run("Mine", result);
            assert!(browser.it.app.confirm.is_none(), "{message:?} asked, refused {refused}");
            assert_eq!(browser.work() == work, refused, "{message:?}: {}", browser.status());
            if refused {
                assert!(browser.unsaved() && browser.it.starred(), "{message:?}");
                assert_eq!(browser.status(), "could not save Mine in this browser: over quota");
                assert_eq!(browser.name(), None, "a refused store named the sculpt");
                browser.tell(Message::NewSculpt);
                assert_eq!(browser.it.app.confirm, Some(PendingAction::NewSculpt));
            }
        }
    }
}

/// What is done while the browser keeps the sculpt is in no store, and is
/// asked about by what waited.
#[test]
fn what_is_done_while_the_browser_keeps_a_sculpt_is_asked_about() {
    let folder = Scratch::new("store-change-replace-other");
    for message in replacers(&folder) {
        let mut browser = Browser::new("store-change-replace");
        browser.store("Mine");
        browser.it.send(message.clone());
        browser.it.change();
        let work = browser.work();
        browser.answer_and_run("Mine", Ok(()));
        assert_eq!(browser.work(), work, "{message:?} took the later stroke");
        assert!(browser.it.app.confirm.is_some(), "{message:?} did not ask");
        browser.tell(Message::ConfirmAnswered(ConfirmChoice::Cancel));
        assert!(browser.unsaved(), "{message:?}: Cancel marked it saved");
        assert_eq!(browser.work(), work, "{message:?}");
    }
}

/// The prompt answered with Save goes on once the browser has the sculpt,
/// asks again about what came after the press, stays up at a refusal, and is
/// taken back by Cancel. A second press is the first again.
#[test]
fn the_prompts_save_looks_again_at_what_changed() {
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Meanwhile {
        Nothing,
        Changed,
        Refused,
        Cancelled,
    }
    for meanwhile in
        [Meanwhile::Nothing, Meanwhile::Changed, Meanwhile::Refused, Meanwhile::Cancelled]
    {
        let mut browser = Browser::new("store-and-go-on");
        let work = browser.work();
        browser.tell(Message::NewSculpt);
        drop(browser.it.app.shelf_save_and_go_on());
        drop(browser.it.app.shelf_save_and_go_on());
        assert_eq!(browser.it.app.saves.waiting(), 0, "the second press asked for another");
        assert!(browser.it.app.confirm.is_some(), "it went on before the browser answered");
        match meanwhile {
            // As work begun before the prompt and landing under it leaves it.
            Meanwhile::Changed => browser.it.app.unsaved = true,
            Meanwhile::Cancelled => browser.tell(Message::ConfirmAnswered(ConfirmChoice::Cancel)),
            Meanwhile::Nothing | Meanwhile::Refused => {}
        }
        let refused = meanwhile == Meanwhile::Refused;
        browser.answer_and_run("Sculpt", if refused { Err(OVER_QUOTA) } else { Ok(()) });

        let went_on = meanwhile == Meanwhile::Nothing;
        let asks = matches!(meanwhile, Meanwhile::Changed | Meanwhile::Refused);
        assert_eq!(browser.work() != work, went_on, "{meanwhile:?}");
        assert_eq!(browser.it.app.confirm.is_some(), asks, "{meanwhile:?}");
        assert_eq!(browser.unsaved(), asks, "{meanwhile:?}");
    }
}

/// Discard while the browser keeps the sculpt waits to hear of it: refused,
/// the sculpt is still here and still asked about.
#[test]
fn discard_waits_for_the_browser() {
    let mut browser = Browser::new("store-then-discard");
    let work = browser.work();
    browser.tell(Message::NewSculpt);
    drop(browser.it.app.shelf_save_and_go_on());
    browser.it.send(Message::ConfirmAnswered(ConfirmChoice::Discard));
    assert_eq!(browser.work(), work, "it went before the browser answered");
    browser.answer_and_run("Sculpt", Err(OVER_QUOTA));
    assert_eq!(browser.work(), work);
    assert!(browser.unsaved() && browser.it.app.confirm.is_some(), "{}", browser.status());
    browser.tell(Message::ConfirmAnswered(ConfirmChoice::Discard));
    assert_ne!(browser.work(), work, "Discard did not go on");
}

/// Two sculpts to keep are kept one after the other, and what waits waits for
/// both. Work the first was refused is the second's to keep, and a failure is
/// said at the end.
#[test]
fn two_stores_are_one_after_the_other() {
    for (first, second) in [(Ok(()), Ok(())), (Err(OVER_QUOTA), Ok(())), (Ok(()), Err(OVER_QUOTA))]
    {
        let case = format!("{first:?}, {second:?}");
        let mut browser = Browser::new("two-stores");
        browser.store("One");
        browser.it.change();
        let work = browser.work();
        browser.store("Two");
        assert_eq!(browser.it.app.saves.waiting(), 1, "both were handed over at once");
        browser.it.send(Message::NewSculpt);
        // Not its turn, so nobody's answer.
        browser.answer("Two", Ok(()));
        assert!(browser.unsaved(), "{case}: an answer out of turn was taken");
        browser.answer("One", first);
        assert_eq!(browser.work(), work, "{case}: it went with a store still to answer");
        assert!(browser.unsaved(), "{case}");

        browser.answer_and_run("Two", second);
        let kept = first.is_ok() && second.is_ok();
        assert_eq!(browser.work() != work, kept, "{case}: {}", browser.status());
        assert_eq!(browser.unsaved(), second.is_err(), "{case}: {}", browser.status());
        if !kept {
            assert!(browser.status().contains(OVER_QUOTA), "{case}: {}", browser.status());
            let named = if second.is_ok() { "Two.hani" } else { "One.hani" };
            assert_eq!(browser.name(), Some(named), "{case}");
        }
    }
}

/// The answer to a store reaches the model though the workbench was entered
/// meanwhile and has the test piece in its place.
#[test]
fn the_browsers_answer_reaches_a_model_put_aside_by_the_workbench() {
    for result in [Ok(()), Err(OVER_QUOTA)] {
        let mut browser = Browser::new("store-then-workbench");
        browser.store("Mine");
        browser.tell(Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        browser.answer_and_run("Mine", result);
        assert!(browser.it.app.on_the_bench(), "the answer left the workbench");
        browser.tell(Message::Workbench(WorkbenchMessage::Left));
        assert_eq!(browser.it.app.unsaved, result.is_err());
        assert_eq!(browser.name(), result.is_ok().then_some("Mine.hani"));
    }
}

/// A sculpt deleted from the browser while it is the one on the screen is in
/// no store any more, and is asked about. Another's deletion is nothing to it.
#[test]
fn the_sculpt_on_the_screen_is_unsaved_once_it_is_deleted() {
    for (deleted, on_the_bench) in [("Mine", false), ("Mine", true), ("Other", false)] {
        let mut browser = Browser::new("store-then-delete");
        browser.store("Mine");
        browser.answer("Mine", Ok(()));
        if on_the_bench {
            browser.tell(Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        }
        let gone = ShelfMessage::Deleted { name: deleted.into(), result: Ok(()) };
        browser.tell(Message::Shelf(gone));
        browser.tell(Message::NewSculpt);
        let asked = browser.it.app.confirm.is_some();
        assert_eq!(asked, deleted == "Mine", "{deleted}, bench {on_the_bench}");
    }
}

/// The host is told to close with the page's warning down. A page that stays
/// has the sculpt still, unsaved, and what is done or stored after that is
/// warned about again.
#[test]
fn a_page_that_stays_open_warns_about_what_is_done_after_the_close() {
    for stored in [false, true] {
        let mut browser = Browser::new("leave-and-stay");
        browser.tell(Message::Frame);
        assert!(browser.it.app.shelf.warning, "the fixture needs a warning up");
        browser.it.app.leave_to_the_host();
        browser.tell(Message::Frame);
        assert!(!browser.it.app.shelf.warning, "the host's close is asked about");
        assert!(browser.unsaved(), "what was let go is marked saved");
        if stored {
            browser.store("Mine");
        } else {
            browser.it.change();
        }
        browser.tell(Message::Frame);
        assert!(browser.it.app.shelf.warning, "stored {stored}: the page can be left unasked");
    }
}
