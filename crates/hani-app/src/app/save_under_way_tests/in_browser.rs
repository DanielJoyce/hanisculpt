// SPDX-License-Identifier: AGPL-3.0-only

//! What may be done while a browser is keeping a sculpt (`app/shelf.rs`,
//! issue 660). The same code runs on the desktop, so it is driven here. The
//! task that asks the browser is dropped, and the test is the browser: it
//! answers with [`Browser::answer`], when it likes. The store itself is tested
//! in a browser, by `scripts/web_store_test.py`.

use std::collections::HashMap;
use std::sync::Arc;

use super::*;
use crate::app::pressing::{Screen, stands_down};
use crate::app::workbench::Piece;
use crate::web::{Found, NotStored, Over, Stamp};

const OVER_QUOTA: &str = "over quota";

/// The sculpt [`fetched`] brings.
const KEPT: Stamp = Stamp(1);

/// An application with a stroke in its document, in a browser.
struct Browser {
    it: Running,
    /// What the browser keeps, "Kept" from the start.
    keeps: HashMap<String, Stamp>,
    last: u64,
}

impl Browser {
    fn new(name: &str) -> Self {
        let keeps = HashMap::from([("Kept".to_string(), KEPT)]);
        Self { it: Running::new(name), keeps, last: KEPT.0 }
    }

    /// A sculpt is kept as `name`: this one, or another tab's.
    fn keep(&mut self, name: &str) -> Stamp {
        self.last += 1;
        self.keeps.insert(name.into(), Stamp(self.last));
        Stamp(self.last)
    }

    /// The message that a store was kept or refused.
    fn saved(&mut self, name: &str, result: Result<(), &str>) -> Message {
        let result = match result {
            Ok(()) => Ok(self.keep(name)),
            Err(why) => Err(NotStored::Refused(why.into())),
        };
        Message::Shelf(ShelfMessage::Saved { name: name.into(), result })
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
        let saved = self.saved(name, result);
        self.tell(saved);
    }

    /// The browser's last answer, and what waited for it.
    fn answer_and_run(&mut self, name: &str, result: Result<(), &str>) {
        let saved = self.saved(name, result);
        self.it.send(saved);
        self.it.run();
    }

    /// *Delete* and then *Delete it* on the sculpt kept as `name`. The
    /// browser has not answered.
    fn press_delete(&mut self, name: &str) {
        self.tell(Message::Shelf(ShelfMessage::Delete(name.into())));
        self.tell(Message::Shelf(ShelfMessage::Delete(name.into())));
    }

    /// The browser's answer to that.
    fn deleted(&mut self, name: &str) {
        self.keeps.remove(name);
        self.tell(Message::Shelf(ShelfMessage::Deleted { name: name.into(), result: Ok(()) }));
    }

    /// Whether *New* asks before it takes the sculpt.
    fn new_asks(&mut self) -> bool {
        self.it.send(Message::Document(DocumentMessage::NewSculpt));
        self.it.run();
        self.it.app.confirm.is_some()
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

    /// What the document is kept as.
    fn name(&self) -> Option<&str> {
        self.it.app.shelf.kept.as_ref().map(|kept| kept.name.as_str())
    }

    /// The name the question is up about.
    fn asked(&self) -> Option<&str> {
        self.it.app.shelf.taken.front().map(String::as_str)
    }

    /// The browser finds another sculpt under `name`.
    fn taken(&mut self, name: &str) {
        self.it.send(is_taken(name));
        self.it.run();
        assert_eq!(self.asked(), Some(name), "{}", self.status());
    }

    /// Whether the last store begun may write over what has its name.
    fn writes_over(&self) -> bool {
        let (name, over) = self.it.app.saves.over.as_ref().expect("no store was begun");
        match over {
            Over::Nothing => false,
            Over::Only(own) => self.keeps.get(name).is_none_or(|has| has == own),
            Over::Anything => true,
        }
    }
}

fn is_taken(name: &str) -> Message {
    let result = Err(NotStored::Taken);
    Message::Shelf(ShelfMessage::Saved { name: name.into(), result })
}

/// A sculpt the browser kept, there to be opened.
fn fetched() -> Message {
    arrives("Kept", KEPT, 0)
}

/// The sculpt kept as `name`, read when that had changed `changes` times.
fn arrives(name: &str, stamp: Stamp, changes: u64) -> Message {
    let bytes = Arc::new(with_ball(6.0).project_bytes().expect("a sculpt's bytes"));
    Message::Shelf(ShelfMessage::Fetched {
        name: name.into(),
        result: Ok(Some(Found { bytes, stamp })),
        then: AfterFetch::Open { changes },
    })
}

/// What puts another document in this one's place without a chooser.
fn replacers(folder: &Scratch) -> Vec<Message> {
    let other = folder.join("other.hani");
    with_ball(6.0).save_project(&other);
    vec![
        Message::Document(DocumentMessage::NewSculpt),
        Message::Document(DocumentMessage::ResetSphere),
        Message::Document(DocumentMessage::OpenRecent(other.clone())),
        Message::Document(DocumentMessage::OpenChosen(Some(other))),
        Message::Document(DocumentMessage::ImportLoaded(crate::app::ImportPayload::new(Ok(
            imported_with(None),
        )))),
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
            browser.tell(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
        }
        assert_eq!(browser.name(), Some("Kept"), "{}", browser.status());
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
                browser.tell(Message::Document(DocumentMessage::NewSculpt));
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
        browser.tell(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Cancel)));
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
        browser.tell(Message::Document(DocumentMessage::NewSculpt));
        drop(browser.it.app.shelf_save_and_go_on());
        drop(browser.it.app.shelf_save_and_go_on());
        assert_eq!(browser.it.app.saves.waiting(), 0, "the second press asked for another");
        assert!(browser.it.app.confirm.is_some(), "it went on before the browser answered");
        match meanwhile {
            // As work begun before the prompt and landing under it leaves it.
            Meanwhile::Changed => browser.it.app.unsaved = true,
            Meanwhile::Cancelled => {
                browser.tell(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Cancel)))
            }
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
    browser.tell(Message::Document(DocumentMessage::NewSculpt));
    drop(browser.it.app.shelf_save_and_go_on());
    browser.it.send(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
    assert_eq!(browser.work(), work, "it went before the browser answered");
    browser.answer_and_run("Sculpt", Err(OVER_QUOTA));
    assert_eq!(browser.work(), work);
    assert!(browser.unsaved() && browser.it.app.confirm.is_some(), "{}", browser.status());
    browser.tell(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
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
        // The answer is a message, so waiting for it here would never end, and
        // does not lose it.
        drop(browser.it.app.settle_saves());
        assert!(browser.it.app.saves.under_way(), "{case}: a store was dropped for the wait");
        browser.it.send(Message::Document(DocumentMessage::NewSculpt));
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
            let named = if second.is_ok() { "Two" } else { "One" };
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
        assert_eq!(browser.name(), result.is_ok().then_some("Mine"));
    }
}

/// A sculpt deleted from the browser while it is the one on the screen is in
/// no store any more, and is asked about from the press on, whatever its name
/// is made of. Another's deletion is nothing to it.
#[test]
fn the_sculpt_on_the_screen_is_unsaved_once_it_is_deleted() {
    for kept in ["Mine", "1/2", "a/", "/", "a.b", ".."] {
        for (deleted, on_the_bench, answered) in
            [(kept, false, false), (kept, false, true), (kept, true, true), ("2", false, true)]
        {
            let case = format!("{kept}, {deleted}, bench {on_the_bench}, answered {answered}");
            let mut browser = Browser::new("store-then-delete");
            browser.store(kept);
            browser.answer(kept, Ok(()));
            assert!(!browser.unsaved(), "{case}");
            if on_the_bench {
                browser.tell(Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
            }
            browser.press_delete(deleted);
            if answered {
                browser.deleted(deleted);
            }
            assert_eq!(browser.new_asks(), deleted == kept, "{case}");
        }
    }
}

/// The sculpt's copy is deleted while a store of it under another name is
/// out: that store is all that has it. Refused, the sculpt is unsaved; kept,
/// it is saved.
#[test]
fn a_copy_deleted_while_another_is_stored_leaves_the_sculpt_to_that_one() {
    for result in [Ok(()), Err(OVER_QUOTA)] {
        for answered_first in [false, true] {
            let case = format!("{result:?}, answered first {answered_first}");
            let mut browser = Browser::new("delete-while-storing");
            browser.store("Mine");
            browser.answer("Mine", Ok(()));
            browser.store("Other");
            assert!(!browser.unsaved(), "{case}: the sculpt is in the store as Mine");
            browser.press_delete("Mine");
            browser.tell(Message::Frame);
            assert!(browser.it.starred() && browser.it.app.shelf.warning, "{case}");
            if answered_first {
                browser.deleted("Mine");
            }
            browser.answer("Other", result);
            if !answered_first {
                browser.deleted("Mine");
            }
            assert_eq!(browser.unsaved(), result.is_err(), "{case}: {}", browser.status());
            assert_eq!(browser.new_asks(), result.is_err(), "{case}");
        }
    }
}

/// A store under way to the very name that is deleted does not outlast the
/// deletion, though the browser says it was kept. One that waits behind it
/// is begun after, and does.
#[test]
fn a_store_to_the_deleted_name_does_not_outlast_the_deletion() {
    for behind in [None, Some(Ok(())), Some(Err(OVER_QUOTA))] {
        let mut browser = Browser::new("delete-what-is-stored");
        browser.store("Mine");
        if behind.is_some() {
            browser.store("Other");
        }
        browser.press_delete("Mine");
        browser.answer("Mine", Ok(()));
        assert!(browser.unsaved(), "{behind:?}: marked saved until the deletion is answered");
        browser.deleted("Mine");
        assert!(browser.unsaved(), "{behind:?}: it is in no store");
        if let Some(result) = behind {
            browser.answer("Other", result);
        }
        assert_eq!(browser.new_asks(), behind != Some(Ok(())), "{behind:?}: {}", browser.status());
    }
}

/// A save to the name asked for after its deletion is kept, and the answer to
/// the deletion, which comes first, is nothing to it.
#[test]
fn a_save_after_the_deletion_is_saved() {
    let mut browser = Browser::new("delete-then-store");
    browser.store("Mine");
    browser.answer("Mine", Ok(()));
    browser.press_delete("Mine");
    browser.store("Mine");
    browser.deleted("Mine");
    browser.answer("Mine", Ok(()));
    assert!(!browser.unsaved() && !browser.new_asks(), "{}", browser.status());
}

/// A sculpt on its way out of the store as it is deleted there arrives, and
/// is in no store.
#[test]
fn a_sculpt_that_arrives_after_its_deletion_was_asked_for_is_unsaved() {
    let mut browser = Browser::new("open-then-delete");
    browser.it.app.unsaved = false;
    browser.press_delete("Kept");
    assert!(!browser.unsaved(), "another sculpt's deletion marked this one");
    browser.tell(fetched());
    browser.deleted("Kept");
    assert!(browser.new_asks(), "{}", browser.status());
}

/// A name with a slash in it is the same from the store, in the title, in the
/// card and at the next save.
#[test]
fn a_name_with_a_slash_comes_back_as_it_was() {
    let mut browser = Browser::new("store-slash");
    browser.store("a/b");
    browser.answer("a/b", Ok(()));
    assert_eq!(browser.it.app.document_name(), "a/b.hani");
    browser.tell(Message::Shelf(ShelfMessage::Opened));
    assert_eq!(browser.it.app.shelf.name, "a/b");
    drop(browser.it.app.shelf_save());
    assert!(browser.writes_over(), "it is saved as another");
    assert_eq!(browser.status(), "saving a/b…");
    browser.answer("a/b", Ok(()));

    browser.tell(arrives("c/d", KEPT, 0));
    assert_eq!(browser.name(), Some("c/d"), "{}", browser.status());
    let shown = crate::files::shown_path(std::path::Path::new("c/d.hani"));
    assert_eq!(browser.status(), format!("opened {shown}"));
    // What takes its place is kept as nothing yet.
    assert!(!browser.new_asks());
    assert_eq!(browser.name(), None);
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

/// *Save* goes unasked only over the sculpt the document was opened from or
/// last kept as. Any other name is written only if it is free: a file from
/// the computer's, one kept as before, one deleted since, and a new sculpt's.
#[test]
fn a_save_writes_unasked_only_over_what_the_document_is_kept_as() {
    let folder = Scratch::new("store-over");
    let file = folder.join("Mine.hani");
    with_ball(6.0).save_project(&file);

    let mut browser = Browser::new("store-over-own");
    browser.store("Mine");
    assert!(!browser.writes_over(), "a first save may write over another");
    browser.answer("Mine", Ok(()));
    drop(browser.it.app.shelf_save());
    assert!(browser.writes_over(), "its own sculpt is asked about");
    browser.answer("Mine", Ok(()));
    browser.store(" Mine.hani ");
    assert!(browser.writes_over(), "its own name typed otherwise is asked about");
    browser.answer("Mine", Ok(()));

    // Another name, in another case too, and then the first again.
    for name in ["mine", "Other", "Mine"] {
        browser.store(name);
        assert!(!browser.writes_over(), "{name}");
        browser.answer(name, Ok(()));
        assert_eq!(browser.name(), Some(name));
    }

    // A deletion the browser refuses changes nothing; one asked for is
    // enough, since a save after it is taken up after it.
    browser.press_delete("Mine");
    let kept = ShelfMessage::Deleted { name: "Mine".into(), result: Err("locked".into()) };
    browser.tell(Message::Shelf(kept));
    drop(browser.it.app.shelf_save());
    assert!(browser.writes_over(), "its own sculpt, not deleted, is asked about");
    browser.answer("Mine", Ok(()));
    browser.press_delete("Mine");
    drop(browser.it.app.shelf_save());
    browser.deleted("Mine");
    assert!(browser.writes_over(), "the name is free");
    browser.keep("Mine");
    assert!(!browser.writes_over(), "deleted, and what has the name now is another's");
    browser.answer("Mine", Ok(()));

    browser.tell(Message::Document(DocumentMessage::OpenRecent(file)));
    assert_eq!(browser.name(), None, "a file from the computer is kept here");
    drop(browser.it.app.shelf_save());
    assert!(!browser.writes_over(), "a file from the computer may write over a sculpt");
    browser.answer("Mine", Ok(()));

    browser.tell(fetched());
    drop(browser.it.app.shelf_save());
    assert!(browser.writes_over(), "a sculpt off the shelf is asked about");
    browser.answer("Kept", Ok(()));
    browser.tell(Message::Document(DocumentMessage::NewSculpt));
    browser.store("Kept");
    assert!(!browser.writes_over(), "the last document's name passed to the next");
}

/// A name another sculpt has is asked about, whichever road the save came by,
/// and nothing is written or marked meanwhile. *Replace* writes the sculpt
/// as it is then, over the other; *Cancel* and Escape go back to the name.
#[test]
fn a_name_that_is_taken_is_asked_about() {
    for from_the_card in [true, false] {
        for reply in ["replace", "cancel", "escape"] {
            let case = format!("card {from_the_card}, {reply}");
            let mut browser = Browser::new("store-taken");
            let work = browser.work();
            let typed = " Mine.hani";
            if from_the_card {
                browser.tell(Message::Shelf(ShelfMessage::Opened));
                browser.store(typed);
            } else {
                browser.it.app.project_path = Some(PathBuf::from("Mine.hani"));
                drop(browser.it.app.shelf_save());
            }
            browser.taken("Mine");
            assert!(browser.it.app.modal_open() && browser.it.app.taken_card().is_some());
            assert!(browser.unsaved() && browser.name().is_none(), "{case}");
            assert!(browser.status().starts_with("could not save Mine"), "{}", browser.status());

            match reply {
                "replace" => browser.tell(Message::Shelf(ShelfMessage::ReplaceTaken)),
                "cancel" => browser.tell(Message::Shelf(ShelfMessage::NameAgain)),
                _ => browser.tell(escape_key()),
            }
            assert_eq!(browser.asked(), None, "{case}");
            if reply == "replace" {
                assert!(browser.writes_over(), "{case}");
                browser.answer_and_run("Mine", Ok(()));
                assert_eq!(browser.name(), Some("Mine"), "{case}");
                assert!(!browser.unsaved() && browser.it.app.page.is_none(), "{case}");
            } else {
                assert!(!browser.it.app.saves.under_way(), "{case}: it was written");
                assert_eq!(browser.it.app.page, Some(Page::Shelf), "{case}: not back at the name");
                let name = if from_the_card { typed } else { "Mine" };
                assert_eq!(browser.it.app.shelf.name, name, "{case}");
                assert!(browser.unsaved(), "{case}");
            }
            assert_eq!(browser.work(), work, "{case}");
        }
    }
}

/// What the unsaved-work prompt asked about waits under the question too:
/// *Replace* goes on to it once the sculpt is kept, a refusal then leaves the
/// prompt up, and *Cancel* drops it.
#[test]
fn what_waited_for_the_save_waits_for_the_question() {
    for reply in ["replace", "refused", "cancel"] {
        let mut browser = Browser::new("store-taken-and-go-on");
        browser.it.app.project_path = Some(PathBuf::from("Mine.hani"));
        let work = browser.work();
        browser.tell(Message::Document(DocumentMessage::NewSculpt));
        drop(browser.it.app.shelf_save_and_go_on());
        browser.taken("Mine");
        assert_eq!(browser.it.app.confirm, Some(PendingAction::NewSculpt), "{reply}");
        assert_eq!(browser.work(), work, "{reply}");

        if reply == "cancel" {
            browser.tell(Message::Shelf(ShelfMessage::NameAgain));
            assert!(browser.it.app.confirm.is_none(), "it still waits");
            browser.store("Mine too");
            browser.answer_and_run("Mine too", Ok(()));
            assert_eq!(browser.work(), work, "what was dropped went on");
            continue;
        }
        browser.tell(Message::Shelf(ShelfMessage::ReplaceTaken));
        assert_eq!(browser.work(), work, "{reply}: it went before the sculpt was kept");
        let refused = reply == "refused";
        browser.answer_and_run("Mine", if refused { Err(OVER_QUOTA) } else { Ok(()) });
        assert_eq!(browser.work() == work, refused, "{reply}: {}", browser.status());
        assert_eq!(browser.it.app.confirm.is_some(), refused, "{reply}");
        assert_eq!(browser.name(), None, "{reply}");
        if refused {
            // The answer was for that save. The next asks again.
            assert!(browser.unsaved(), "{reply}");
            drop(browser.it.app.shelf_save_and_go_on());
            assert!(!browser.writes_over(), "one answer was kept for the next save");
        }
    }
}

/// Two saves to one name: found taken, there is one question about both;
/// kept, the second goes over the first.
#[test]
fn two_stores_to_one_name_ask_once() {
    for taken in [true, false] {
        let mut browser = Browser::new("two-stores-one-name");
        // So that only the second save has work of its own.
        browser.it.app.unsaved = false;
        browser.store("Mine");
        browser.it.change();
        browser.store("Mine");
        assert_eq!(browser.it.app.saves.waiting(), 1, "the fixture needs one waiting");
        if taken {
            // Not `taken`, which would let a second store go by.
            browser.tell(is_taken("Mine"));
            assert_eq!(browser.asked(), Some("Mine"));
            assert!(!browser.it.app.saves.under_way(), "the second would ask again");
            assert!(browser.unsaved(), "the work of both is marked saved");
        } else {
            browser.answer("Mine", Ok(()));
            assert!(browser.writes_over(), "the second asks about the first");
            browser.answer("Mine", Ok(()));
            assert!(!browser.unsaved() && browser.asked().is_none());
        }
    }
}

/// A save that takes the place of one waiting for the same name is no answer
/// to the question, which nobody was asked. And a name that is taken is
/// nothing to a save that waits for another name.
#[test]
fn a_save_that_waits_is_asked_about_for_itself() {
    let mut browser = Browser::new("overtaken-is-no-answer");
    browser.store("One");
    browser.store("Two");
    browser.store("Two");
    browser.answer("One", Ok(()));
    assert!(!browser.writes_over(), "overtaking was taken for Replace");
    browser.answer("Two", Ok(()));

    browser.store("Three");
    browser.store("Four");
    browser.store("Three");
    browser.tell(is_taken("Three"));
    assert_eq!(browser.asked(), Some("Three"));
    assert!(browser.it.app.saves.under_way(), "the save to Four was dropped");
    browser.answer("Four", Ok(()));
    assert_eq!(browser.name(), Some("Four"));
}

/// The question up over Preferences, opened since the sculpt was kept.
fn asked_over_preferences(name: &str) -> Browser {
    let mut browser = Browser::new(name);
    browser.tell(Message::Shelf(ShelfMessage::Opened));
    browser.store("Mine");
    browser.tell(Message::Preferences(PreferencesMessage::Opened));
    browser.taken("Mine");
    assert_eq!(browser.it.app.page, Some(Page::Preferences));
    browser
}

/// A close asked for while the question is up waits for the store that
/// *Replace* begins, and offers the way out if that is never answered.
#[test]
fn a_close_held_at_the_question_waits_for_the_store_after_it() {
    let mut browser = Browser::new("store-taken-and-close");
    browser.it.app.thumbnails = false;
    browser.tell(Message::Shelf(ShelfMessage::Opened));
    browser.store("Mine");
    browser.taken("Mine");
    browser.tell(Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())));
    assert_eq!(browser.it.app.offer_due_at(), None, "nothing is written yet");
    browser.tell(Message::Shelf(ShelfMessage::ReplaceTaken));
    assert!(browser.it.app.saves.under_way(), "{}", browser.status());
    assert!(browser.it.app.offer_due_at().is_some(), "no way out will be offered");
}

/// The question is what is drawn, names the sculpt, and its buttons send what
/// they say.
#[test]
fn the_question_is_on_top_and_its_buttons_do_what_they_say() {
    if stands_down("the buttons of the question about a taken name") {
        return;
    }
    let browser = asked_over_preferences("question-on-screen");
    let mut screen = Screen::of(browser.it.app.view());
    assert!(screen.shows("Name taken"));
    assert!(screen.shows("Saving will replace the sculpt kept as Mine."));
    let replace = screen.press("Replace");
    assert!(matches!(replace[..], [Message::Shelf(ShelfMessage::ReplaceTaken)]), "{replace:?}");
    let cancel = screen.press("Cancel");
    assert!(matches!(cancel[..], [Message::Shelf(ShelfMessage::NameAgain)]), "{cancel:?}");
}

/// Escape answers the card that is drawn, and then the one under it.
#[test]
fn escape_answers_the_question_before_the_cards_under_it() {
    let mut browser = asked_over_preferences("escape-at-the-question");
    let mut escape = || {
        browser.tell(escape_key());
        let app = &browser.it.app;
        (app.shelf.asks(), app.page)
    };
    assert_eq!(escape(), (false, Some(Page::Shelf)), "it is not back at the name");
    assert_eq!(escape(), (false, None));
}

/// *Replace* pressed with another save still under way, and *Save* again
/// before its turn: the later save has the answer too.
#[test]
fn a_replace_overtaken_is_still_a_replace() {
    let mut browser = Browser::new("replace-overtaken");
    browser.store("One");
    browser.it.app.shelf.ask_about("Two".into());
    browser.tell(Message::Shelf(ShelfMessage::ReplaceTaken));
    browser.store("Two");
    assert_eq!(browser.it.app.saves.waiting(), 1, "the fixture needs one overtaken");
    browser.answer("One", Ok(()));
    assert!(browser.writes_over(), "it asks what was answered");
}

/// The question is about the document in place, so what would put another
/// there waits for the answer, whether it was asked for before the question
/// or arrives under it: *Replace* goes on to it, and *Cancel* drops it.
#[test]
fn what_replaces_the_document_waits_for_the_question() {
    for before in [true, false] {
        for replace in [true, false] {
            let case = format!("before {before}, replace {replace}");
            let mut browser = Browser::new("taken-then-another");
            let work = browser.work();
            browser.store("Mine");
            if before {
                browser.it.send(fetched());
            }
            browser.taken("Mine");
            if !before {
                browser.it.app.unsaved = false;
                browser.it.send(fetched());
            }
            assert_eq!(browser.work(), work, "{case}: it went under the question");
            assert_eq!(browser.asked(), Some("Mine"), "{case}");
            if replace {
                browser.tell(Message::Shelf(ShelfMessage::ReplaceTaken));
                assert_eq!(browser.work(), work, "{case}: it went before the sculpt was kept");
                browser.answer_and_run("Mine", Ok(()));
                assert_eq!(browser.name(), Some("Kept"), "{case}: {}", browser.status());
            } else {
                browser.tell(Message::Shelf(ShelfMessage::NameAgain));
                // The same name, which another tab has freed.
                browser.store("Mine");
                browser.answer_and_run("Mine", Ok(()));
                assert_eq!(browser.work(), work, "{case}: what was dropped went on");
            }
        }
    }
}

/// A *Replace* that cannot begin, the sculpt being over the memory ceiling by
/// then, is a save that failed: what waited is dropped, and does not go ahead
/// of its own after a later one.
#[test]
fn a_replace_that_cannot_begin_drops_what_waited() {
    let mut browser = Browser::new("replace-not-begun");
    let work = browser.work();
    browser.store("Mine");
    browser.it.send(Message::Document(DocumentMessage::NewSculpt));
    browser.taken("Mine");
    let ceiling = std::mem::replace(&mut browser.it.app.ceiling, 1);
    browser.tell(Message::Shelf(ShelfMessage::ReplaceTaken));
    assert!(!browser.it.app.saves.under_way(), "the fixture needs a save refused");
    assert!(browser.status().starts_with("could not save Mine"), "{}", browser.status());
    browser.it.app.ceiling = ceiling;
    browser.store("Mine");
    browser.answer_and_run("Mine", Ok(()));
    assert_eq!(browser.work(), work, "what was dropped went on");
}

/// *Cancel* drops what waited there and then, with another save still out: it
/// does not go ahead once the name that was taken is saved to after all.
#[test]
fn cancel_drops_what_waited_with_another_save_still_out() {
    let mut browser = Browser::new("cancel-with-one-out");
    let work = browser.work();
    browser.store("One");
    browser.store("Two");
    browser.it.send(Message::Document(DocumentMessage::NewSculpt));
    // Not `taken`, which would let the second store go by.
    browser.tell(is_taken("One"));
    browser.tell(Message::Shelf(ShelfMessage::NameAgain));
    // Another tab has freed the name.
    browser.store("One");
    // Not run: the next store is begun by it, and there is no browser here.
    browser.answer("Two", Ok(()));
    browser.answer_and_run("One", Ok(()));
    assert_eq!(browser.name(), Some("One"), "{}", browser.status());
    assert_eq!(browser.work(), work, "what was dropped went on");
}

/// Two saves whose names are both taken are both asked about, one after the
/// other, and what waits waits for both.
#[test]
fn two_names_that_are_taken_are_both_asked_about() {
    let mut browser = Browser::new("two-taken");
    let work = browser.work();
    browser.store("One");
    browser.store("Two");
    browser.it.send(Message::Document(DocumentMessage::NewSculpt));
    // Not `taken`, which would let the second store go by.
    browser.tell(is_taken("One"));
    browser.tell(is_taken("Two"));
    assert_eq!(browser.asked(), Some("One"), "the second took the first's place");
    browser.tell(Message::Shelf(ShelfMessage::ReplaceTaken));
    assert_eq!(browser.asked(), Some("Two"));
    browser.answer_and_run("One", Ok(()));
    assert_eq!(browser.work(), work, "it went with a question up");
    browser.tell(Message::Shelf(ShelfMessage::ReplaceTaken));
    browser.answer_and_run("Two", Ok(()));
    assert!(browser.asked().is_none() && browser.work() != work, "{}", browser.status());
}

/// Another tab has kept a sculpt under this one's name since: over this one's
/// own, after deleting it, or after this tab did. The name is the same and
/// the sculpt is not, so it is asked about, and a deletion of it that is
/// refused does not make it this one's.
#[test]
fn a_sculpt_another_tab_has_kept_is_not_written_over() {
    for deleted_here in [false, true] {
        for not_deleted in [false, true] {
            let mut browser = Browser::new("two-tabs");
            browser.store("Mine");
            browser.answer("Mine", Ok(()));
            if deleted_here {
                browser.press_delete("Mine");
                browser.deleted("Mine");
            }
            browser.keep("Mine");
            if not_deleted {
                browser.press_delete("Mine");
                let result = Err("locked".into());
                browser.tell(Message::Shelf(ShelfMessage::Deleted { name: "Mine".into(), result }));
            }
            drop(browser.it.app.shelf_save());
            assert!(!browser.writes_over(), "deleted here {deleted_here}, refused {not_deleted}");
        }
    }
}

/// On the workbench the question is about the model: *Replace* keeps that,
/// and not the piece.
#[test]
fn replace_on_the_workbench_keeps_the_model() {
    let mut browser = Browser::new("taken-on-the-bench");
    let model = digest(&browser.it.app);
    browser.store("Mine");
    browser.tell(Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
    browser.taken("Mine");
    browser.tell(Message::Shelf(ShelfMessage::ReplaceTaken));
    assert!(!browser.it.app.on_the_bench(), "the piece was kept in the model's place");
    assert_eq!(digest(&browser.it.app), model);
}

/// A copy that was read before the store had another under its name, or none,
/// is in no store when it opens (issue 710): it is unsaved, and the next save
/// does not write over what has the name. One the store has still is saved.
#[test]
fn a_copy_the_store_no_longer_has_opens_unsaved() {
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Meanwhile {
        Nothing,
        Refused,
        AnotherStored,
        Stored,
        StoredAndHeldBack,
        Deleted,
        DeletedAndHeldBack,
        DeletedUnderTheQuestion,
        StoredAndNotDeleted,
    }
    use Meanwhile::*;
    for meanwhile in [
        Nothing,
        Refused,
        AnotherStored,
        Stored,
        StoredAndHeldBack,
        Deleted,
        DeletedAndHeldBack,
        DeletedUnderTheQuestion,
        StoredAndNotDeleted,
    ] {
        let mut browser = Browser::new("copy-overtaken");
        browser.it.app.unsaved = false;
        // One stored before the copy is read is what is read.
        browser.store("Kept");
        browser.answer("Kept", Ok(()));
        browser.tell(Message::Shelf(ShelfMessage::Open("Kept".into())));
        let (stamp, changes) = (browser.keeps["Kept"], browser.it.app.shelf.changes("Kept"));
        let arrival = move || arrives("Kept", stamp, changes);
        match meanwhile {
            Nothing => browser.tell(arrival()),
            Refused | AnotherStored | Stored | StoredAndNotDeleted => {
                let name = if meanwhile == AnotherStored { "Other" } else { "Kept" };
                browser.store(name);
                browser.answer(name, if meanwhile == Refused { Err(OVER_QUOTA) } else { Ok(()) });
                browser.tell(arrival());
                if meanwhile == StoredAndNotDeleted {
                    let result = Err("locked".into());
                    let name = "Kept".to_string();
                    browser.press_delete(&name);
                    browser.tell(Message::Shelf(ShelfMessage::Deleted { name, result }));
                }
            }
            StoredAndHeldBack => {
                browser.store("Kept");
                browser.it.send(arrival());
                browser.answer_and_run("Kept", Ok(()));
            }
            Deleted => {
                browser.press_delete("Kept");
                browser.deleted("Kept");
                browser.it.app.unsaved = false;
                browser.tell(arrival());
            }
            // Behind a save of this document's to another name.
            DeletedAndHeldBack => {
                browser.store("Other");
                browser.it.send(arrival());
                browser.press_delete("Kept");
                browser.deleted("Kept");
                browser.answer_and_run("Other", Ok(()));
            }
            DeletedUnderTheQuestion => {
                browser.it.change();
                browser.press_delete("Kept");
                browser.tell(arrival());
                assert!(browser.it.app.confirm.is_some(), "the fixture needs a question");
                browser.deleted("Kept");
                browser.tell(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
            }
        }
        if browser.it.app.confirm.is_some() {
            browser.tell(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
        }
        let has_it = matches!(meanwhile, Nothing | Refused | AnotherStored);
        assert_eq!(browser.it.app.document_name(), "Kept.hani", "{meanwhile:?}");
        assert_eq!(browser.unsaved(), !has_it, "{meanwhile:?}: {}", browser.status());
        drop(browser.it.app.shelf_save());
        let free = matches!(meanwhile, Deleted | DeletedAndHeldBack | DeletedUnderTheQuestion);
        assert_eq!(browser.writes_over(), has_it || free, "{meanwhile:?}");
    }
}

/// What waits for a save says so when it is pressed, and goes on saying it
/// as the saves are answered: one may never be (issue 710).
#[test]
fn what_waits_for_a_save_says_that_it_waits() {
    let mut browser = Browser::new("says-it-waits");
    browser.store("One");
    browser.it.send(Message::Document(DocumentMessage::NewSculpt));
    assert_eq!(browser.status(), "waiting for One to be saved");
    browser.store("Two");
    browser.answer("One", Ok(()));
    assert_eq!(browser.status(), "waiting for Two to be saved");
    browser.answer("Two", Ok(()));
    assert_eq!(browser.status(), "saved Two in this browser");
}
