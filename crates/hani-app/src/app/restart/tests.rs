// SPDX-License-Identifier: AGPL-3.0-only

//! The restart into an update asks about what was done while it was put in
//! place, and leaves the net to the build it starts (issues 568, 569). The
//! install itself is never run here, and what is started is a closure.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use super::*;
use crate::app::test_support::*;
use hani_core::testing::assert_file_holds;
use iced::window::Id;
use iced_runtime::Action;

/// An application over places of its own with a build being put in place, and
/// how many times the new build was started.
fn installing(scratch: &Scratch) -> (Hani, Rc<Cell<u32>>) {
    let mut app = app_over(scratch.places());
    with_an_update(&mut app, scratch);
    let started = Rc::new(Cell::new(0));
    let count = Rc::clone(&started);
    app.restart.start = Box::new(move |_| {
        count.set(count.get() + 1);
        Ok(())
    });
    update(&mut app, Message::Update(UpdateMessage::InstallRequested(Id::unique())));
    assert!(matches!(app.restart.install, Install::UnderWay { .. }), "{}", app.status);
    (app, started)
}

/// A stroke, and the net of it.
fn work(app: &mut Hani) -> PathBuf {
    press(app, centre_of_viewport());
    release(app);
    app.write_autosave();
    assert!(app.unsaved && wrote_a_net(app), "no net of the stroke: {}", app.status);
    app.net.written().expect("the session writes").to_path_buf()
}

/// Send `message`, and what its tasks answer with, and whether the window is
/// closed by the end of it.
fn closes(app: &mut Hani, message: Message) -> bool {
    let task = app.update(message);
    run_all(app, [task])
}

/// Run `tasks` in their order, and what comes of them, and say whether the
/// window is closed by the end of it.
fn run_all<const N: usize>(app: &mut Hani, tasks: [Task<Message>; N]) -> bool {
    let mut tasks = VecDeque::from(tasks);
    let mut closed = false;
    while let Some(task) = tasks.pop_front() {
        for action in answers_of(task) {
            match action {
                Action::Output(message) => tasks.push_back(app.update(message)),
                Action::Window(iced_runtime::window::Action::Close(_)) => closed = true,
                _ => {}
            }
        }
    }
    closed
}

fn ends(app: &mut Hani) -> bool {
    closes(app, Message::Update(UpdateMessage::Installed(Id::unique(), Ok(2))))
}

fn asks(app: &Hani) -> bool {
    matches!(app.confirm, Some(PendingAction::Restart(_)))
}

/// Cancel stays, with the work and its net, and says what is in place. The
/// button is then a restart, which asks again and installs nothing.
#[test]
fn work_done_while_an_update_installs_is_asked_about_and_cancel_stays() {
    let scratch = Scratch::new("restart-cancel");
    let (mut app, started) = installing(&scratch);
    let net = work(&mut app);
    let before = digest(&app);

    assert!(!ends(&mut app), "the window closed on work in no file");
    assert!(asks(&app), "it did not ask");
    assert_eq!(started.get(), 0, "the new build was started before the answer");
    assert!(!closes(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Cancel))));
    assert!(app.confirm.is_none() && app.document_unsaved() && net.is_file());
    assert_eq!(digest(&app), before, "Cancel changed the document");
    assert_eq!(started.get(), 0, "Cancel started the new build");
    assert_eq!(app.status, "build 2 is in place, and the next start uses it");

    let (label, action) = app.update_button().expect("a button");
    assert_eq!(label, "Restart into build 2");
    assert!(
        matches!(action, Some(Message::Update(UpdateMessage::InstallPressed))),
        "a dead button"
    );
    assert!(!closes(&mut app, Message::Update(UpdateMessage::InstallRequested(Id::unique()))));
    assert!(asks(&app), "the second press did not ask");
    assert_eq!(app.update_in_place(), Some("build 2"), "it installs a second time");
    assert!(closes(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard))));
    assert_eq!(started.get(), 1);
}

/// An export that fails while the build is put in place keeps its words on the
/// screen: with nothing to ask about, the restart does not take them away.
#[test]
fn a_restart_does_not_take_away_the_words_of_an_export_that_failed() {
    let scratch = Scratch::new("restart-export-failed");
    let (mut app, started) = installing(&scratch);
    assert!(!app.document_unsaved());
    let gone = scratch.join("gone");
    std::fs::create_dir(&gone).expect("a folder");
    let hold = app.long_work.hold_the_next();
    let chosen =
        Message::Export(ExportMessage::Chosen(ExportFormat::Stl, Some(gone.join("model.stl"))));
    update(&mut app, chosen);
    std::fs::remove_dir(&gone).expect("the folder goes");
    assert!(!ends(&mut app) && started.get() == 0, "it did not wait for the export");
    drop(hold);
    app.long_work.wait_for_the_answer();
    // A first frame asks the window for what no test's window answers.
    let _ = (app.ask_the_monitor(), app.ask_for_the_pen());

    assert!(!closes(&mut app, Message::Frame), "the window went with the words");
    assert!(app.status.starts_with("could not write"), "{}", app.status);
    assert!(app.confirm.is_none() && started.get() == 0);
    assert_eq!(app.update_in_place(), Some("build 2"));
    // Asked again, it goes.
    assert!(closes(&mut app, Message::Update(UpdateMessage::InstallRequested(Id::unique()))));
    assert_eq!(started.get(), 1);
}

/// Discard starts the new build once, with this window still there, and it
/// offers the net this session wrote.
#[test]
fn the_new_build_offers_the_net_a_restart_leaves() {
    let scratch = Scratch::new("restart-discard");
    let (mut app, _) = installing(&scratch);
    let net = work(&mut app);
    let bytes = std::fs::read(&net).expect("the net");
    let offered = Rc::new(RefCell::new(Vec::new()));
    let (sees, places) = (Rc::clone(&offered), scratch.places());
    app.restart.start = Box::new(move |_| {
        sees.borrow_mut().push(app_over(places.clone()).net.read().map(Path::to_path_buf));
        Ok(())
    });

    assert!(!ends(&mut app) && asks(&app), "it did not ask");
    assert!(closes(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard))));
    assert_eq!(*offered.borrow(), [Some(net.clone())], "the new build does not offer the net");
    assert_file_holds(&net, &bytes, "the net");
}

/// Save writes the work to its file, and then the new build is started, with
/// no net left.
#[test]
fn save_at_the_restarts_prompt_saves_and_then_starts_the_new_build() {
    let scratch = Scratch::new("restart-save");
    let (mut app, started) = installing(&scratch);
    let path = scratch.join("sculpt.hani");
    app.project_path = Some(path.clone());
    let net = work(&mut app);
    let work = digest(&app);

    assert!(!ends(&mut app) && asks(&app), "it did not ask");
    let closed = closes(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Save)));

    assert!(closed, "the window stays: {}", app.status);
    assert_eq!(started.get(), 1, "the new build was not started: {}", app.status);
    assert!(!net.exists(), "the net outlived the save");
    let mut opened = crate::app::test_support::app();
    opened.open_project(&path);
    assert_eq!(digest(&opened), work, "the file has not the work");
}

/// With nothing in no file it goes straight on, and so it does with what was
/// let go at the first question and not touched since.
#[test]
fn a_restart_with_nothing_new_to_ask_about_goes_straight_on() {
    let scratch = Scratch::new("restart-straight");
    let (mut app, started) = installing(&scratch);
    assert!(ends(&mut app), "the window did not close: {}", app.status);
    assert_eq!(started.get(), 1);
    drop(app);

    let mut app = app_over(scratch.places());
    with_an_update(&mut app, &scratch);
    let net = work(&mut app);
    update(&mut app, Message::Update(UpdateMessage::InstallRequested(Id::unique())));
    assert!(asks(&app), "the first press did not ask");
    update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
    assert!(ends(&mut app), "it asked again about what was let go");
    assert!(net.is_file(), "the net of the work went");
}

/// A build that will not start leaves the window, the work and the net, which
/// is claimed again: another copy neither offers nor writes it.
#[test]
fn a_new_build_that_will_not_start_leaves_the_window_and_its_claim() {
    let scratch = Scratch::new("restart-refused");
    let (mut app, _) = installing(&scratch);
    let net = work(&mut app);
    app.restart.start =
        Box::new(|_| Err(Refused { error: std::io::ErrorKind::PermissionDenied.into(), tries: 3 }));
    ends(&mut app);

    assert!(!closes(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard))));
    let said = "build 2 is installed, but starting it failed after 3 tries (permission denied). \
                This window is still the old build; close it and start HaniSculpt again";
    assert_eq!(app.status, said);
    assert_eq!(app.update_failure.as_deref(), Some(said), "the card does not say so");
    assert!(app.document_unsaved(), "the refusal marked the work saved");
    let other = app_over(scratch.places());
    assert_eq!(other.net.read(), None, "another copy offers a net that is in use");
    assert_ne!(other.net.written(), Some(net.as_path()), "two copies write at one name");
    drop(other);
    // And it is there to try again.
    app.restart.start = Box::new(|_| Ok(()));
    update(&mut app, Message::Update(UpdateMessage::InstallRequested(Id::unique())));
    assert!(closes(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard))));
}

/// An install that is refused installs nothing and asks nothing, and the
/// button is an install again.
#[test]
fn a_refused_install_asks_nothing_and_can_be_pressed_again() {
    let scratch = Scratch::new("restart-install-refused");
    let (mut app, started) = installing(&scratch);
    work(&mut app);
    let refused = Message::Update(UpdateMessage::Installed(Id::unique(), Err("no".to_string())));
    assert!(!closes(&mut app, refused));
    assert!(app.confirm.is_none() && app.document_unsaved());
    assert_eq!((app.status.words(), started.get()), ("no", 0));
    let (label, _) = app.update_button().expect("a button");
    assert_eq!(label, "Install build 2 and restart");
}

/// The welcome screen has the button on it, and would lie over the question.
#[test]
fn the_question_is_not_under_the_welcome_screen() {
    let scratch = Scratch::new("restart-welcome");
    let (mut app, _) = installing(&scratch);
    work(&mut app);
    app.page = Some(Page::Welcome);
    ends(&mut app);
    assert!(asks(&app) && app.page.is_none(), "the question is under the welcome screen");
}

/// A question that is up is not changed under the pointer: its Discard is of
/// what it asked, and the build stays in place.
#[test]
fn a_question_that_is_up_when_the_install_ends_stands() {
    let scratch = Scratch::new("restart-question-up");
    let (mut app, started) = installing(&scratch);
    work(&mut app);
    update(&mut app, Message::Document(DocumentMessage::NewSculpt));
    assert_eq!(app.confirm, Some(PendingAction::NewSculpt));
    assert!(!ends(&mut app));
    assert_eq!(app.confirm, Some(PendingAction::NewSculpt), "the question was changed");
    assert!(!closes(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard))));
    assert_eq!((started.get(), app.update_in_place()), (0, Some("build 2")));
}

/// The document to open again goes into the marker of this build only while
/// nobody has launched it: a marker that was launched, of another build, or
/// taken away is left as it is.
#[test]
fn the_document_to_open_again_goes_only_into_a_marker_never_launched() {
    let scratch = Scratch::new("restart-marker");
    let target = Target { path: scratch.join("hanisculpt"), directory: scratch.join("") };
    let marker = apply::marker_path(&target).expect("a test's state folder");
    let resume = Some(scratch.join("sculpt.hani"));
    let read = || apply::marker_from(&std::fs::read_to_string(&marker).expect("the marker"));

    open_again(&target, 2, resume.clone());
    assert!(!marker.exists(), "a marker that was taken away came back");
    for (build, attempt, takes) in [(2, 0, true), (2, 1, false), (3, 0, false)] {
        let pending = Pending { build, attempt, resume: None, path: target.path.clone() };
        apply::write_marker(&marker, &pending).expect("the marker");
        open_again(&target, 2, resume.clone());
        let resume = if takes { resume.clone() } else { None };
        assert_eq!(read(), Some(Pending { resume, ..pending }), "build {build}, {attempt}");
    }
    let _ = std::fs::remove_file(&marker);
}

/// Two presses that wait for one save start the new build once, and nothing
/// that comes after starts it again: a second one takes the first for dead,
/// and puts the old build back.
#[test]
fn a_new_build_that_was_started_is_not_started_again() {
    let scratch = Scratch::new("restart-once");
    let (mut app, started) = installing(&scratch);
    app.project_path = Some(scratch.join("a.hani"));
    work(&mut app);
    assert!(!ends(&mut app) && asks(&app), "it did not ask");
    update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Cancel)));
    let save = app.update(Message::Save(SaveMessage::Requested));
    let first = app.update(Message::Update(UpdateMessage::InstallRequested(Id::unique())));
    let second = app.update(Message::Update(UpdateMessage::InstallRequested(Id::unique())));
    assert_eq!((app.saves.held().len(), started.get()), (2, 0), "the presses did not wait");

    assert!(run_all(&mut app, [save, first, second]), "the window stays: {}", app.status);
    assert_eq!(started.get(), 1, "after two presses held for one save");

    app.crash_revert = Some(1);
    for (late, message) in [
        ("a press", Message::Update(UpdateMessage::InstallRequested(Id::unique()))),
        ("an install's end", Message::Update(UpdateMessage::Installed(Id::unique(), Ok(2)))),
        (
            "a refusal",
            Message::Update(UpdateMessage::Installed(Id::unique(), Err("no".to_string()))),
        ),
        ("Go back", Message::Update(UpdateMessage::RevertRequested)),
        ("a press after them", Message::Update(UpdateMessage::InstallRequested(Id::unique()))),
    ] {
        closes(&mut app, message);
        assert_eq!(started.get(), 1, "{late} started it again");
        assert_eq!(app.restart.install, Install::Leaving, "{late}");
    }
    let (label, action) = app.update_button().expect("a button");
    assert!(action.is_none(), "{label} can be pressed");
}

/// Where other copies took names of the autosave while the new build was
/// tried, the failure says where this session's went, or that it is off.
#[test]
fn a_restart_that_fails_says_where_the_autosave_went() {
    for (copies, said) in [(0, None), (1, Some("; autosaving to ")), (9, Some("; autosave is off"))]
    {
        let scratch = Scratch::new("restart-net-moved");
        let (mut app, _) = installing(&scratch);
        // Nothing is in no file, so no net stands at the name, and a copy
        // that comes writes there.
        let net = app.net.written().expect("the session writes").to_path_buf();
        let (others, places) = (Rc::new(RefCell::new(Vec::new())), scratch.places());
        let opened = Rc::clone(&others);
        app.restart.start = Box::new(move |_| {
            opened.borrow_mut().extend((0..copies).map(|_| app_over(places.clone())));
            Err(Refused { error: std::io::ErrorKind::PermissionDenied.into(), tries: 3 })
        });
        assert!(!ends(&mut app), "the window closed with nothing started");

        let failed = "close it and start HaniSculpt again";
        let (_, after) = app.status.split_once(failed).expect("the failure is not said");
        match said {
            None => assert_eq!(after, "", "said of an autosave that is where it was"),
            Some(said) => assert!(after.starts_with(said), "{copies}: {}", app.status),
        }
        assert_eq!(app.net.written() == Some(net.as_path()), copies == 0, "{copies} copies");
        assert_eq!(app.net.written().is_none(), copies == 9, "{copies} copies");
    }
}

/// Discard at Open's question is for the file about to be chosen. A restart
/// that comes while the chooser is up asks for itself, and staying then
/// leaves Open's answer to Open.
#[test]
fn an_answer_to_open_is_not_an_answer_to_the_restart() {
    let scratch = Scratch::new("restart-open-first");
    let (mut app, started) = installing(&scratch);
    work(&mut app);
    // The chooser's own task is let fall: it is still up.
    drop(app.update(Message::Document(DocumentMessage::OpenRequested)));
    assert_eq!(app.confirm, Some(PendingAction::Open));
    drop(app.update(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard))));

    assert!(!ends(&mut app), "the window closed on Open's answer");
    assert!(asks(&app), "it did not ask");
    assert_eq!(started.get(), 0);
    assert!(!closes(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Cancel))));
    assert!(app.the_answer_stands(LetGoFor::AFile), "Open's answer was taken");
}

/// The other way about: an answer to the restart is none to a file.
#[test]
fn an_answer_to_the_restart_is_not_an_answer_to_open() {
    let scratch = Scratch::new("restart-then-open");
    let mut app = app_over(scratch.places());
    with_an_update(&mut app, &scratch);
    work(&mut app);
    update(&mut app, Message::Update(UpdateMessage::InstallRequested(Id::unique())));
    update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
    assert!(matches!(app.restart.install, Install::UnderWay { .. }), "{}", app.status);
    let before = digest(&app);

    let file = PendingAction::OpenRecent(scratch.join("other.hani"));
    drop(app.replace_now(LetGoFor::AFile, Some(file.clone())));
    assert_eq!(app.confirm, Some(file), "the file came in on the restart's answer");
    assert_eq!(digest(&app), before);
}

/// Going back takes out what is at the target: the build in place if one is,
/// and this window's own if not. That is the one it names and skips. While a
/// build is being put there, and once it was started, it does nothing.
#[test]
fn going_back_names_and_skips_the_build_it_takes_out() {
    let in_place = Install::InPlace { build: 2, name: "build 2".to_string() };
    let under_way = Install::UnderWay { name: "build 2".to_string() };
    for (install, out) in [
        (in_place, Some((2, "went back from build 2, and the next start uses this build"))),
        (Install::None, Some((1, "went back from build 1: restart HaniSculpt to use it"))),
        (under_way, None),
        (Install::Leaving, None),
    ] {
        let scratch = Scratch::new("restart-go-back");
        let mut app = app_over(scratch.places());
        with_an_update(&mut app, &scratch);
        let target = app.exe.clone().expect("a target");
        std::fs::write(&target.path, b"new").expect("the build at the target");
        std::fs::write(target.old(), b"old").expect("the kept copy");
        let kept = apply::sha256_of(&target.old()).expect("its hash");
        let marker = apply::marker_path(&target).expect("a test's state folder");
        let pending = Pending { build: 2, attempt: 0, resume: None, path: target.path.clone() };
        apply::write_marker(&marker, &pending).expect("the marker");
        app.crash_revert = Some(1);
        app.settings.set(&crate::settings::UPDATE_SKIP, None);
        app.restart.install = install.clone();

        assert_eq!(app.can_go_back(), out.is_some(), "{install:?}: Help's entry");
        app.go_back(Some(kept));

        let skipped = app.settings.get(&crate::settings::UPDATE_SKIP);
        assert_eq!(skipped, out.map(|(build, _)| build), "{install:?}");
        match out {
            Some((_, said)) => {
                assert_eq!(app.status, said);
                assert_file_holds(&target.path, b"old", "the target");
                assert!(!marker.exists(), "{install:?}: the marker is left");
                assert_eq!(app.restart.install, Install::None);
                // Build 2 is on offer: gone with the build that is skipped.
                let offers = out.is_some_and(|(build, _)| build != 2);
                assert_eq!(app.offer.is_some(), offers, "{install:?}: the offer");
                assert_eq!(app.downloaded_update.is_some(), offers, "{install:?}: the download");
            }
            None => {
                assert_file_holds(&target.path, b"new", "the target");
                assert!(marker.exists() && target.old().exists(), "{install:?}");
                assert_eq!(app.restart.install, install);
                let _ = std::fs::remove_file(&marker);
            }
        }
    }
}

/// A copy whose offer is from before another copy installed a newer build is
/// refused as it installs, and the newer one stays.
#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn an_offer_older_than_what_another_copy_installed_is_refused() {
    let scratch = Scratch::new("restart-older");
    let target = Target { path: scratch.join("hanisculpt"), directory: scratch.to_path_buf() };
    std::fs::write(&target.path, b"build 1017").expect("the target");
    let install = |build: u64, seq: u64| {
        let bytes = format!("build {build}");
        let staged = scratch.join("staged");
        std::fs::write(&staged, &bytes).expect("the staged file");
        let offer = crate::update::Offer {
            build,
            version: None,
            running: 1017,
            known_bad: false,
            requires_reinstall: false,
            payload: Some(crate::update::Payload {
                name: "hanisculpt".to_string(),
                size: bytes.len() as u64,
                sha256: crate::sha256::Hash::of(bytes.as_bytes()),
            }),
            seq,
            key_epoch: 0,
        };
        let swap = Swap { staged, offer, target: target.clone() };
        put_in_place_of(swap, Some(1017), "abcdef0")
    };
    assert_eq!(install(1019, 7), Ok(1019));
    let refused = install(1018, 6).expect_err("an older build was put over a newer one");
    assert!(refused.contains("already accepted 7"), "{refused}");
    assert_file_holds(&target.path, b"build 1019", "the target");
    assert_eq!(crate::update::installed_build(), Some(1019));
}

/// After an install that failed, Install is offered again only while the file
/// is there to install; else the card offers the download.
#[test]
fn a_failed_install_offers_again_only_what_is_still_there() {
    let scratch = Scratch::new("restart-consumed");
    for there in [true, false] {
        let (mut app, _) = installing(&scratch);
        let staged = scratch.join("staged");
        if there {
            std::fs::write(&staged, b"new").expect("the staged file");
        } else {
            let _ = std::fs::remove_file(&staged);
        }
        update(
            &mut app,
            Message::Update(UpdateMessage::Installed(Id::unique(), Err("refused".to_string()))),
        );
        let (label, _) = app.update_button().expect("a button");
        assert_eq!(label.starts_with("Install"), there, "{label}");
    }
}

/// And an update another copy has installed meanwhile is not offered again.
#[test]
fn an_offer_refused_as_too_old_is_not_offered_again() {
    let scratch = Scratch::new("restart-withdrawn");
    let (mut app, _) = installing(&scratch);
    let offer = app.offer.clone().expect("an offer");
    crate::update::record_applied(offer.seq, offer.key_epoch, offer.build);
    update(
        &mut app,
        Message::Update(UpdateMessage::Installed(Id::unique(), Err("too old".to_string()))),
    );
    assert!(app.update_button().is_none() && app.downloaded_update.is_none());
    assert_eq!(app.update_failure.as_deref(), Some("too old"));
}

/// Where what is installed cannot be read as an install fails, nothing says
/// that the update is too old: it stays on offer, and so does its download.
#[test]
fn an_offer_stays_where_the_floor_cannot_be_read() {
    let scratch = Scratch::new("restart-floor-unread");
    let state = crate::paths::state_file("update.state").expect("a test's state folder");
    std::fs::create_dir_all(state.parent().expect("a folder")).expect("the state folder");
    for damaged in [false, true] {
        let (mut app, _) = installing(&scratch);
        let refusal = if damaged {
            std::fs::write(&state, "garbage").expect("the state file");
            crate::update::Refusal::FloorUnreadable
        } else {
            // A folder of its name is there and cannot be read as a file.
            std::fs::create_dir(&state).expect("a folder in its place");
            crate::update::Refusal::FloorNotRead(String::new())
        };
        let floor = crate::update::floor().expect_err("the floor was read");
        assert_eq!(std::mem::discriminant(&floor), std::mem::discriminant(&refusal));
        update(
            &mut app,
            Message::Update(UpdateMessage::Installed(Id::unique(), Err("held".to_string()))),
        );
        assert!(app.offer.is_some() && app.downloaded_update.is_some(), "{floor}");
        let _ = std::fs::remove_dir(&state).or_else(|_| std::fs::remove_file(&state));
    }
}

/// A damaged record of what was installed is said on the welcome card as well
/// as on the status line, which the card is over at a start.
#[test]
fn a_damaged_floor_is_said_on_the_card() {
    let mut app = app();
    let floor = crate::update::Floor { epoch: 0, seq: 7 };
    assert_eq!(app.floor_or_said(Ok(floor)), Some(floor));
    assert_eq!(app.update_failure, None);
    let damaged = crate::update::Refusal::FloorUnreadable;
    assert_eq!(app.floor_or_said(Err(damaged.clone())), None);
    assert_eq!(app.update_failure, Some(damaged.to_string()));
}

/// A quit while an update installs does what was asked and no more, however it
/// is answered: it closes once, starts nothing, and writes no net afterwards
/// (issues 823, 580).
#[test]
fn a_quit_while_an_update_installs_starts_nothing() {
    for choice in [ConfirmChoice::Save, ConfirmChoice::Discard] {
        // The install ends after the quit, or while its question is up.
        for early in [false, true] {
            let scratch = Scratch::new("restart-quit");
            let (mut app, started) = installing(&scratch);
            app.project_path = Some(scratch.join("sculpt.hani"));
            work(&mut app);
            let case = format!("{choice:?}, the install over early: {early}");
            assert!(
                !closes(&mut app, Message::TitleBar(TitleBarMessage::CloseRequested(Id::unique()))),
                "{case}"
            );
            if early {
                assert!(!ends(&mut app), "{case}: the install's end closed the window");
            }
            assert!(matches!(app.confirm, Some(PendingAction::Quit(_))), "{case}");
            assert!(
                closes(&mut app, Message::Save(SaveMessage::ConfirmAnswered(choice))),
                "{case}: {}",
                app.status
            );
            if !early {
                assert!(!ends(&mut app), "{case}: closed twice");
            }
            closes(&mut app, Message::Update(UpdateMessage::InstallRequested(Id::unique())));
            assert_eq!(started.get(), 0, "{case}: the new build was started");
            assert!(app.net.written().is_none(), "{case}: a net may still be written");
            assert_eq!(scratch.join("sculpt.hani").is_file(), choice == ConfirmChoice::Save);
        }
    }
}

/// The process waits for an install that is under way, whether its task ends
/// or is let fall with the window, and no longer than it is told.
#[test]
fn the_end_of_the_process_waits_for_an_install() {
    for runs in [true, false] {
        let scratch = Scratch::new("restart-waits");
        let mut app = app_over(scratch.places());
        with_an_update(&mut app, &scratch);
        let installs: &'static Installs = Box::leak(Box::default());
        app.restart.installs = installs;
        assert!(installs.wait(Duration::ZERO), "it waits for nothing");
        let install = app.update(Message::Update(UpdateMessage::InstallRequested(Id::unique())));
        assert!(!installs.wait(Duration::ZERO), "an install under way is not waited for");
        std::thread::scope(|threads| {
            let waits = threads.spawn(|| installs.wait(AT_THE_END));
            if runs {
                run_all(&mut app, [install]);
            } else {
                drop(install);
            }
            assert!(waits.join().expect("the wait"), "it is waited for after its end");
        });
    }
}

/// The document is taken out of the marker of a build that did not start, so
/// that a start of it by hand, some time later, does not open it.
#[test]
fn a_new_build_that_will_not_start_is_told_of_no_document() {
    let scratch = Scratch::new("restart-no-resume");
    let (mut app, _) = installing(&scratch);
    app.project_path = Some(scratch.join("sculpt.hani"));
    let target = app.exe.clone().expect("a target");
    let marker = apply::marker_path(&target).expect("a test's state folder");
    let pending = Pending { build: 2, attempt: 0, resume: None, path: target.path.clone() };
    apply::write_marker(&marker, &pending).expect("the marker");
    let read = |marker: &Path| {
        apply::marker_from(&std::fs::read_to_string(marker).expect("the marker")).expect("whole")
    };
    let seen = Rc::new(RefCell::new(None));
    let (sees, at) = (Rc::clone(&seen), marker.clone());
    app.restart.start = Box::new(move |_| {
        *sees.borrow_mut() = read(&at).resume;
        Err(Refused { error: std::io::ErrorKind::PermissionDenied.into(), tries: 3 })
    });
    assert!(!ends(&mut app), "the window closed with nothing started");
    assert_eq!(*seen.borrow(), app.project_path, "the build tried was not told");
    assert_eq!(read(&marker), pending, "the marker still names the document");
    let _ = std::fs::remove_file(&marker);
}
