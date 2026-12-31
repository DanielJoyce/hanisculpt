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
//!
//! A restart into an update is asked the same way: at the press, and again
//! when the new build is in place, of what was done while it was being put
//! there (`app/restart.rs`, issue 568).
//!
//! An answer is for what it was asked for ([`LetGoFor`]): Discard at *Open*
//! gives the work up for the file about to be chosen, and says nothing of a
//! restart that comes while the chooser is up. There is one answer at a time,
//! the last; what was let go at the one before is asked about again.

use super::*;

/// What the document was let go for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LetGoFor {
    /// A file being chosen, fetched or read, to go in its place.
    AFile,
    /// The restart into an update.
    ARestart,
    /// The end of the page, in a browser.
    TheHost,
}

/// The document may be replaced: it was answered so, or there was nothing in
/// it to lose.
#[derive(Debug)]
pub(super) struct LetGo {
    asked_for: LetGoFor,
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

    /// What that marker says.
    pub(super) fn document_marked(&self) -> bool {
        self.bench.as_ref().map_or(self.unsaved, |bench| bench.unsaved)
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

    /// The document may be replaced by what is about to come of `asked_for`.
    pub(super) fn let_the_document_go(&mut self, asked_for: LetGoFor) {
        let had_a_change = self.take_the_changes();
        self.let_go = Some(LetGo { asked_for, had_a_change });
    }

    /// End the letting go for `asked_for`, and say whether its answer still
    /// covers what is in the document: whether nothing has changed since. An
    /// answer for anything else is no answer to this, and is left as it is.
    pub(super) fn the_answer_stands(&mut self, asked_for: LetGoFor) -> bool {
        let Some(let_go) = self.let_go.take_if(|let_go| let_go.asked_for == asked_for) else {
            return false;
        };
        let marker = self.document_marker();
        let stands = !*marker;
        *marker |= let_go.had_a_change;
        stands
    }

    /// What was to be put in the document's place is here: do `action`, and
    /// ask first if there is work the answer `asked_for` it was not about. Or
    /// nothing is (`None`), and the document stays.
    ///
    /// A gesture in hand is ended before the marker is looked at: some mark
    /// the document only at their release, which may be owed still.
    pub(super) fn replace_now(
        &mut self,
        asked_for: LetGoFor,
        action: Option<PendingAction>,
    ) -> Task<Message> {
        let Some(action) = action else {
            self.the_answer_stands(asked_for);
            return Task::none();
        };
        let ended = self.end_gestures();
        let replaced = if self.the_answer_stands(asked_for) {
            self.run_pending(action)
        } else {
            self.guard(action)
        };
        Task::batch([ended, replaced])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::{
        Scratch, amount_step, app, app_with_unsaved_work, centre_of_viewport, digest, press,
        release, update, with_ball,
    };
    use crate::message::{AfterFetch, ShelfMessage};
    use hani_core::PrimitiveKind;

    /// The ways from an answer to a document in the place of this one.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Road {
        Open,
        Import,
        /// A sculpt kept in the browser, fetched after the answer. The same
        /// code runs on the desktop, so it is driven here.
        Shelf,
    }

    const ROADS: [Road; 3] = [Road::Open, Road::Import, Road::Shelf];

    impl Road {
        /// The menu item: the chooser is up after it, or the sculpt being
        /// fetched, or the question is up.
        fn ask(self, app: &mut Hani) {
            update(
                app,
                match self {
                    Road::Open => Message::Document(DocumentMessage::OpenRequested),
                    Road::Import => Message::Document(DocumentMessage::ImportRequested),
                    Road::Shelf => Message::Shelf(ShelfMessage::Open("Kept".into())),
                },
            );
        }

        /// A file chosen, and read.
        fn choose(self, app: &mut Hani, folder: &Scratch) {
            match self {
                Road::Open => {
                    let path = folder.join("chosen.hani");
                    with_ball(6.0).save_project(&path);
                    update(app, Message::Document(DocumentMessage::OpenChosen(Some(path))));
                }
                Road::Import => {
                    update(
                        app,
                        Message::Document(DocumentMessage::ImportChosen(Some(
                            folder.join("chosen.stl"),
                        ))),
                    );
                    update(app, Message::Document(DocumentMessage::ImportLoaded(a_mesh_read())));
                }
                Road::Shelf => {
                    let bytes = with_ball(6.0).project_bytes().unwrap();
                    update(app, fetched(Ok(Some(std::sync::Arc::new(bytes)))));
                }
            }
        }

        /// The chooser dismissed, or the sculpt not there any more.
        fn dismiss(self, app: &mut Hani) {
            update(
                app,
                match self {
                    Road::Open => Message::Document(DocumentMessage::OpenChosen(None)),
                    Road::Import => Message::Document(DocumentMessage::ImportChosen(None)),
                    Road::Shelf => fetched(Ok(None)),
                },
            );
        }
    }

    fn fetched(result: Result<Option<std::sync::Arc<Vec<u8>>>, String>) -> Message {
        let name = "Kept".into();
        let stamp = crate::web::Stamp(1);
        let result = result.map(|bytes| bytes.map(|bytes| crate::web::Found { bytes, stamp }));
        Message::Shelf(ShelfMessage::Fetched {
            name,
            result,
            then: AfterFetch::Open { changes: 0 },
        })
    }

    fn a_mesh_read() -> ImportPayload {
        ImportPayload::new(Ok(crate::app::test_support::imported_with(None)))
    }

    fn change(app: &mut Hani) {
        update(app, Message::Outliner(OutlinerMessage::PrimitiveAdded(PrimitiveKind::Cube)));
    }

    fn discard(app: &mut Hani) {
        assert!(app.confirm.is_some(), "nothing was asked");
        update(app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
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

                update(
                    &mut app,
                    Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Cancel)),
                );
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

    /// A gesture still in hand when the file is there is work as well: a
    /// stroke held, and a step of the mask's Amount, which marks the document
    /// at a release still owed. It is ended, as one entry, and asked about.
    #[test]
    fn a_gesture_in_hand_when_the_file_is_there_is_asked_about() {
        for road in ROADS {
            for stroke in [true, false] {
                let folder = Scratch::new("let-go-in-hand");
                let mut app = app();
                if !stroke {
                    update(&mut app, Message::ToolChanged(Tool::Mask));
                    press(&mut app, centre_of_viewport());
                    release(&mut app);
                }
                app.unsaved = false;
                road.ask(&mut app);
                let (documents, entries) = (app.documents, app.history.stats().undo_entries);
                if stroke {
                    press(&mut app, centre_of_viewport());
                } else {
                    update(&mut app, amount_step(0.6));
                }
                assert_eq!(app.history.stats().undo_entries, entries, "nothing is in hand");

                road.choose(&mut app, &folder);
                assert!(app.confirm.is_some(), "{road:?}, stroke {stroke}: replaced unasked");
                assert_eq!(app.documents, documents, "{road:?}, stroke {stroke}");
                assert_eq!(app.history.stats().undo_entries, entries + 1, "{road:?}, {stroke}");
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
                        Road::Open => update(
                            &mut app,
                            Message::Document(DocumentMessage::OpenChosen(Some(missing))),
                        ),
                        Road::Import => {
                            let failed =
                                hani_core::import::read_path(&missing).map(|_| unreachable!());
                            update(
                                &mut app,
                                Message::Document(DocumentMessage::ImportLoaded(
                                    ImportPayload::new(failed),
                                )),
                            );
                        }
                        Road::Shelf => update(&mut app, fetched(Err("no store".into()))),
                    }
                    assert!(app.status.starts_with("could not "), "{}", app.status);
                }
                assert!(app.confirm.is_none(), "{road:?}: asked with nothing to put there");
                assert_eq!(digest(&app), work);
                assert!(app.unsaved && app.let_go.is_none(), "{road:?}: marked saved");
                update(&mut app, Message::Document(DocumentMessage::NewSculpt));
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
        update(&mut app, Message::Document(DocumentMessage::NewSculpt));
        discard(&mut app);
        assert!(app.let_go.is_none(), "the answer outlived its document");
        change(&mut app);
        app.unsaved = false;
        let documents = app.documents;
        Road::Import.choose(&mut app, &folder);
        assert!(app.confirm.is_some(), "two bodies were replaced on another's answer");
        assert_eq!(app.documents, documents);
    }
}
