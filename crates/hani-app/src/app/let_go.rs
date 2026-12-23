// SPDX-License-Identifier: AGPL-3.0-only

//! The answer that the document may be replaced, kept until there is
//! something to put in its place (issue 518, the review of pull request 656).
//!
//! Open and Import ask about unsaved work before the file chooser is up, and
//! replace the document when a file has been chosen, and for an import read.
//! The window goes on working in between, and so does a save the choice waits
//! for. What was done then was in no answer, and went unasked.
//!
//! So what a chosen file replaces is asked about when it replaces it, through
//! [`Hani::guard`] as Open Recent is ([`Hani::replace_now`]). And nobody is
//! asked twice about the same work: the answer stands if nothing has changed
//! since. `Hani::unsaved` says so. It is raised by every change, and lowered
//! here at the answer, as a save lowers it at the press (`app/saving.rs`).
//! What the answer let go is still in no file, so it counts as unsaved until
//! then ([`Hani::document_unsaved`]), and is put back when the way ends with
//! the document still here: a chooser dismissed, a file that cannot be read.

use super::*;

/// The document may be replaced: it was answered so, or there was nothing in
/// it to lose.
#[derive(Debug)]
pub(super) struct LetGo {
    /// Whether it had work in no file at the answer.
    had_a_change: bool,
}

impl Hani {
    /// The document's own unsaved marker, where the workbench has set it
    /// aside too.
    pub(super) fn document_marker(&mut self) -> &mut bool {
        match &mut self.bench {
            Some(bench) => &mut bench.unsaved,
            None => &mut self.unsaved,
        }
    }

    /// Whether the document was let go with work in no file, which is there
    /// still.
    pub(super) fn let_go_of_a_change(&self) -> bool {
        self.let_go.as_ref().is_some_and(|let_go| let_go.had_a_change)
    }

    /// Lower the marker, and say whether the document had work in no file:
    /// for a save, which now has it, and for an answer that lets it go.
    pub(super) fn take_the_changes(&mut self) -> bool {
        let since = std::mem::take(self.document_marker());
        // The caller has it now, and it is not to be counted twice.
        let before =
            self.let_go.as_mut().is_some_and(|let_go| std::mem::take(&mut let_go.had_a_change));
        if since {
            // The answer was not about this.
            self.let_go = None;
        }
        since || before
    }

    /// The document may be replaced by what is about to be chosen.
    pub(super) fn let_the_document_go(&mut self) {
        let had_a_change = self.take_the_changes();
        self.let_go = Some(LetGo { had_a_change });
    }

    /// End the letting go, and say whether its answer still covers what is in
    /// the document: whether nothing has changed since.
    pub(super) fn the_answer_stands(&mut self) -> bool {
        let Some(let_go) = self.let_go.take() else {
            return false;
        };
        let marker = self.document_marker();
        let stands = !*marker;
        *marker |= let_go.had_a_change;
        stands
    }

    /// What was to be put in the document's place is here: do `action`, and
    /// ask first if there is work the answer before it was not about. Or
    /// nothing is (`None`), and the document stays.
    pub(super) fn replace_now(&mut self, action: Option<PendingAction>) -> Task<Message> {
        let stands = self.the_answer_stands();
        match action {
            Some(action) if stands => self.run_pending(action),
            Some(action) => self.guard(action),
            None => Task::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::{Scratch, app, app_with_unsaved_work, digest, update};
    use crate::message::ImportPayload;
    use hani_core::PrimitiveKind;

    /// The two ways from an answer to a document in the place of this one.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Road {
        Open,
        Import,
    }

    const ROADS: [Road; 2] = [Road::Open, Road::Import];

    impl Road {
        /// The menu item: the chooser is up after it, or the question is.
        fn ask(self, app: &mut Hani) {
            update(
                app,
                match self {
                    Road::Open => Message::OpenRequested,
                    Road::Import => Message::ImportRequested,
                },
            );
        }

        /// A file chosen, and read.
        fn choose(self, app: &mut Hani, folder: &Scratch) {
            match self {
                Road::Open => {
                    let path = folder.join("chosen.hani");
                    crate::app::test_support::with_ball(6.0).save_project(&path);
                    update(app, Message::OpenChosen(Some(path)));
                }
                Road::Import => {
                    update(app, Message::ImportChosen(Some(folder.join("chosen.stl"))));
                    update(app, Message::ImportLoaded(a_mesh_read()));
                }
            }
        }

        /// The chooser dismissed.
        fn dismiss(self, app: &mut Hani) {
            update(
                app,
                match self {
                    Road::Open => Message::OpenChosen(None),
                    Road::Import => Message::ImportChosen(None),
                },
            );
        }
    }

    fn a_mesh_read() -> ImportPayload {
        ImportPayload::new(Ok(crate::app::test_support::imported_with(None)))
    }

    fn change(app: &mut Hani) {
        update(app, Message::PrimitiveAdded(PrimitiveKind::Cube));
    }

    fn discard(app: &mut Hani) {
        assert!(app.confirm.is_some(), "nothing was asked");
        update(app, Message::ConfirmAnswered(ConfirmChoice::Discard));
    }

    /// Work done while the chooser is up is asked about when the file is
    /// there, whether the first question was answered or never asked, and is
    /// kept until it is answered.
    #[test]
    fn work_done_while_the_chooser_is_up_is_asked_about() {
        for road in ROADS {
            for unsaved_at_first in [false, true] {
                let folder = Scratch::new("let-go-asks");
                let mut app = if unsaved_at_first { app_with_unsaved_work() } else { app() };
                road.ask(&mut app);
                if unsaved_at_first {
                    discard(&mut app);
                }
                assert!(app.confirm.is_none(), "{road:?}: the chooser is not up");
                change(&mut app);
                let (documents, work) = (app.documents, digest(&app));

                road.choose(&mut app, &folder);
                assert!(app.confirm.is_some(), "{road:?}: the work was replaced unasked");
                assert_eq!((app.documents, digest(&app)), (documents, work), "{road:?}");
                assert!(app.document_unsaved(), "{road:?}");

                update(&mut app, Message::ConfirmAnswered(ConfirmChoice::Cancel));
                assert_eq!((app.documents, digest(&app)), (documents, work), "{road:?}");
                assert!(app.unsaved, "{road:?}: the work is marked saved");
                assert!(!app.status.starts_with("importing"), "{road:?}: {}", app.status);

                road.ask(&mut app);
                discard(&mut app);
                change(&mut app);
                road.choose(&mut app, &folder);
                discard(&mut app);
                assert_ne!(app.documents, documents, "{road:?}: Discard did not go on");
            }
        }
    }

    /// Nothing changed since the answer, so there is no second question: not
    /// about work let go, nor about an import's bodies, nor where there was
    /// nothing to ask.
    #[test]
    fn nobody_is_asked_twice_about_the_same_work() {
        for road in ROADS {
            for unsaved in [false, true] {
                for bodies in [1, 2] {
                    let folder = Scratch::new("let-go-once");
                    let mut app = app();
                    if bodies == 2 {
                        change(&mut app);
                    }
                    app.unsaved = unsaved;
                    let documents = app.documents;
                    road.ask(&mut app);
                    let asks = unsaved || (road == Road::Import && bodies == 2);
                    assert_eq!(app.confirm.is_some(), asks, "{road:?}, {unsaved}, {bodies}");
                    if asks {
                        discard(&mut app);
                    }
                    road.choose(&mut app, &folder);
                    assert!(app.confirm.is_none(), "{road:?}, {unsaved}, {bodies}: asked again");
                    assert_ne!(app.documents, documents, "{road:?}, {unsaved}, {bodies}");
                }
            }
        }
    }

    /// Discard and then a chooser dismissed, or a file that cannot be read:
    /// the work is still here, in no file, and is marked and asked about as
    /// it was. While the chooser is up as well.
    #[test]
    fn work_let_go_and_not_replaced_is_unsaved_still() {
        for road in ROADS {
            for dismissed in [true, false] {
                let folder = Scratch::new("let-go-stays");
                let mut app = app_with_unsaved_work();
                let work = digest(&app);
                road.ask(&mut app);
                discard(&mut app);
                assert!(app.marked_unsaved(), "{road:?}: marked saved while the chooser is up");
                assert!(app.autosave_due().is_some(), "{road:?}: no autosave with the chooser up");
                if dismissed {
                    road.dismiss(&mut app);
                } else {
                    let missing = folder.join("missing");
                    match road {
                        Road::Open => update(&mut app, Message::OpenChosen(Some(missing))),
                        Road::Import => {
                            let failed =
                                hani_core::import::read_path(&missing).map(|_| unreachable!());
                            update(&mut app, Message::ImportLoaded(ImportPayload::new(failed)));
                        }
                    }
                    assert!(app.status.starts_with("could not "), "{}", app.status);
                }
                assert!(app.confirm.is_none(), "{road:?}: asked with nothing to put there");
                assert_eq!(digest(&app), work);
                assert!(app.unsaved && app.let_go.is_none(), "{road:?}: marked saved");
                update(&mut app, Message::NewSculpt);
                assert_eq!(app.confirm, Some(PendingAction::NewSculpt), "{road:?}");
            }
        }
    }

    /// A save while the chooser is up takes the work that was let go, and
    /// what was done since, into its file: nothing is left to ask about, but
    /// for an import, of a body that was not there at the answer.
    #[test]
    fn a_save_while_the_chooser_is_up_leaves_nothing_to_ask() {
        for (road, changed) in
            [(Road::Open, false), (Road::Open, true), (Road::Import, false), (Road::Import, true)]
        {
            let folder = Scratch::new("let-go-saved");
            let mut app = app_with_unsaved_work();
            road.ask(&mut app);
            discard(&mut app);
            if changed {
                change(&mut app);
            }
            let documents = app.documents;
            app.save_project(&folder.join("saved.hani"));
            assert!(!app.document_unsaved(), "{road:?}, {changed}: {}", app.status);
            road.choose(&mut app, &folder);
            let another_body = road == Road::Import && changed;
            assert_eq!(app.confirm.is_some(), another_body, "{road:?}, {changed}");
            assert_eq!(app.documents == documents, another_body, "{road:?}, {changed}");
        }
    }

    /// The answer was about the document in place then. Another one put there
    /// while the chooser is up has had no question.
    #[test]
    fn an_answer_does_not_pass_to_the_next_document() {
        let folder = Scratch::new("let-go-next");
        let mut app = app_with_unsaved_work();
        Road::Import.ask(&mut app);
        discard(&mut app);
        update(&mut app, Message::NewSculpt);
        discard(&mut app);
        assert!(app.let_go.is_none(), "the answer outlived its document");
        change(&mut app);
        app.unsaved = false;
        let documents = app.documents;
        Road::Import.choose(&mut app, &folder);
        assert!(app.confirm.is_some(), "two bodies were replaced on another's answer");
        assert_eq!(app.documents, documents);
    }

    /// A sculpt kept in the browser is fetched after the answer, and what is
    /// done until it comes is asked about too.
    #[test]
    fn a_sculpt_fetched_from_the_browser_asks_the_same() {
        use crate::message::{AfterFetch, ShelfMessage};
        let bytes = std::sync::Arc::new(app().project_bytes().unwrap());
        for changed in [false, true] {
            let mut app = app_with_unsaved_work();
            let documents = app.documents;
            update(&mut app, Message::Shelf(ShelfMessage::Open("Kept".into())));
            discard(&mut app);
            if changed {
                change(&mut app);
            }
            update(
                &mut app,
                Message::Shelf(ShelfMessage::Fetched {
                    name: "Kept".into(),
                    result: Ok(Some(std::sync::Arc::clone(&bytes))),
                    then: AfterFetch::Open,
                }),
            );
            assert_eq!(app.confirm.is_some(), changed);
            assert_eq!(app.documents == documents, changed);
        }
    }
}
