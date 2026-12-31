// SPDX-License-Identifier: AGPL-3.0-only

//! A close that waits for a disk that does not answer
//! (`app/save_waits.rs`, issue 747). The disk is the writing thread held
//! back; the wait is put in the past, and only the one test that is about
//! giving up on a disk waits for it.

use super::*;
use crate::app::pressing::{Screen, Window, stands_down};
use crate::app::save_waits::{PATIENCE, READING, SaveWaits};

/// The timer rings as long after the close was asked for as it waits, and
/// again once the card can have been read.
pub(super) fn a_long_wait(it: &mut Running) {
    until_the_card(it);
    until_it_is_read(it);
}

/// The timer rings, and the card comes up.
pub(super) fn until_the_card(it: &mut Running) {
    // A picture of a row waits for the hand to be still, by the same timer.
    it.app.thumbnails = false;
    let SaveWaits::Since(since) = it.app.saves.waits else {
        panic!("nothing waits: {:?}", it.app.saves.waits);
    };
    assert_eq!(it.app.next_due(), Some(since + PATIENCE), "nothing wakes the window for it");
    update(&mut it.app, Message::Wake);
    assert!(!it.app.offers_to_go_on(), "offered at once");
    it.app.saves.waits = SaveWaits::Since(hani_core::testing::ago(PATIENCE));
    update(&mut it.app, Message::Wake);
    assert!(it.app.offers_to_go_on() && it.app.modal_open(), "nothing was offered");
}

/// The timer rings, and the card can be told to go on.
fn until_it_is_read(it: &mut Running) {
    let SaveWaits::Offered(up) = it.app.saves.waits else {
        panic!("the card is not just up: {:?}", it.app.saves.waits);
    };
    assert_eq!(it.app.next_due(), Some(up + READING), "nothing draws the button live");
    update(&mut it.app, Message::Wake);
    assert_eq!(it.app.saves.waits, SaveWaits::Offered(up), "live at once");
    it.app.saves.waits = SaveWaits::Offered(hani_core::testing::ago(READING));
    update(&mut it.app, Message::Wake);
    assert_eq!(it.app.saves.waits, SaveWaits::Answerable);
    assert!(it.app.offers_to_go_on());
    assert_eq!(it.app.next_due(), None, "it wakes the window again");
}

/// Whether what was done ends by closing the window.
fn closes(task: iced::Task<Message>) -> bool {
    answers_of(task)
        .iter()
        .any(|action| matches!(action, Action::Window(iced_runtime::window::Action::Close(_))))
}

/// Answer the card, and whether that closes the window.
fn answered(it: &mut Running, choice: WaitChoice) -> bool {
    closes(it.app.update(Message::Save(SaveMessage::WaitAnswered(choice))))
}

/// What the window left to be written is written, before its folder goes.
fn the_disk_is_back(it: &Running, held: HeldBack) {
    drop(held);
    it.app.autosave.writer.settle_or_fail();
}

/// Every road by which the window closes once a save is down offers, after a
/// while, to close with it not down, and then does, leaving the net.
#[test]
fn a_close_that_waits_long_can_go_ahead() {
    let id = iced::window::Id::unique();
    let save = Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Save));
    let discard = Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard));
    let roads: [(&str, Vec<Message>); 5] = [
        ("a close", vec![Message::TitleBar(TitleBarMessage::CloseRequested(id))]),
        ("an update to put in place", vec![Message::Update(UpdateMessage::InstallRequested(id))]),
        ("an update in place", vec![Message::Update(UpdateMessage::Installed(id, Ok(2)))]),
        ("the prompt, Save", vec![save]),
        ("the prompt, Discard", vec![discard]),
    ];
    for (road, messages) in roads {
        let mut it = Running::new("close-anyway");
        let path = it.path.clone();
        it.app.write_autosave();
        let net = it.app.net.written().expect("an autosave file").to_path_buf();
        let held = HeldBack::of(&it.app);
        if road.starts_with("the prompt") {
            it.app.project_path = Some(path.clone());
            it.send(Message::TitleBar(TitleBarMessage::CloseRequested(id)));
            assert!(it.app.confirm.is_some(), "{road}: the fixture needs the prompt");
        }
        if road != "the prompt, Save" {
            it.save_to(&path);
        }
        for message in messages {
            it.send(message);
        }
        a_long_wait(&mut it);
        assert!(answered(&mut it, WaitChoice::GoOn), "{road}: the window did not close");
        assert!(!path.exists(), "{road}: the disk came back by itself");
        assert!(net.is_file(), "{road}: the net went, with the save not down");
        the_disk_is_back(&it, held);
    }
}

/// The thread that draws makes no file for a save, not its part: on a disk that
/// does not answer that alone would hold the window, with no card to come.
/// Seen on a frozen disk.
#[test]
fn a_press_of_save_asks_nothing_of_the_disk() {
    let mut it = Running::new("close-no-part");
    let path = it.path.clone();
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    assert!(crate::files::parts_in(&it.folder).is_empty(), "the part was made at the press");
    drop(held);
    it.run();
    assert!(path.is_file(), "{}", it.app.status);
}

/// The card names every file not written, and its buttons send its answers.
#[test]
fn the_card_says_what_is_not_written() {
    if stands_down("the card of a close that waits") {
        return;
    }
    let mut it = Running::new("close-card");
    let (path, second) = (it.path.clone(), it.folder.join("second.hani"));
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.save_to(&second);
    it.send(Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())));
    assert!(it.app.wait_card().is_none());
    a_long_wait(&mut it);
    let not_written = it.app.saves.not_written();
    assert!(not_written.contains("sculpt.hani") && not_written.contains("second.hani"));
    let mut screen = Screen::of(it.app.view());
    let said = format!("Not written yet: {not_written}. Closing now may lose that work.");
    assert!(screen.shows(&said), "{:?}", screen.words());
    for (label, choice) in
        [("Keep waiting", WaitChoice::Wait), ("Close without waiting", WaitChoice::GoOn)]
    {
        let sent = screen.press(label);
        assert!(
            matches!(sent[..], [Message::Save(SaveMessage::WaitAnswered(sent))] if sent == choice),
            "{sent:?}"
        );
    }
    drop(screen);
    the_disk_is_back(&it, held);
}

/// A press beside the card, by the mouse or a finger, is no answer to it: the
/// card stays and the close still waits. A menu that was open under it goes, as
/// at any press elsewhere (`ui/presses.rs`).
#[test]
fn a_press_beside_the_card_leaves_it_up() {
    if stands_down("a press beside the card of a close that waits") {
        return;
    }
    for finger in [false, true] {
        let mut it = Running::new("close-beside");
        let path = it.path.clone();
        let held = HeldBack::of(&it.app);
        it.save_to(&path);
        it.send(Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())));
        a_long_wait(&mut it);
        for menu in [None, Some(crate::app::TopMenu::File)] {
            it.app.menu = menu.map(OpenMenu::Title);
            let mut window = Window::new(iced::Size::new(1280.0, 800.0));
            let update = |app: &mut Hani, message: Message| drop(app.update(message));
            // The foot of the rail.
            let at = iced::Point::new(40.0, 700.0);
            let sent = if finger {
                window.touch_at(&mut it.app, Hani::view, update, at)
            } else {
                window.press_at(&mut it.app, Hani::view, update, at)
            };
            assert!(
                !sent
                    .iter()
                    .any(|sent| matches!(sent, Message::Save(SaveMessage::WaitAnswered(_)))),
                "{sent:?}"
            );
            assert!(it.app.offers_to_go_on(), "finger: {finger}, {menu:?}: the card is gone");
            assert!(it.app.saves.under_way() && it.app.saves.held().len() == 1);
            assert_eq!(it.app.menu, None, "finger: {finger}");
        }
        the_disk_is_back(&it, held);
    }
}

/// *Save* pressed over and over at the prompt, on a disk that is slow, does
/// not close the window as the card comes up under the pointer: the button
/// there is greyed at first. Once it is live, the same press closes it.
#[test]
fn save_pressed_again_is_not_a_close_as_the_card_comes_up() {
    if stands_down("Save pressed as the card comes up") {
        return;
    }
    let mut it = Running::new("close-pressed-again");
    // The card is as wide as its words, and with these its button is where
    // the prompt's was. The folder is not there, so nothing is written.
    it.app.project_path = Some("/home/anna/Documents/cup.hani".into());
    let held = HeldBack::of(&it.app);
    it.send(Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())));
    let size = iced::Size::new(1600.0, 1000.0);
    let spot = {
        let mut screen = Screen::sized(it.app.view(), size);
        let words = screen.words();
        words.iter().find(|(word, _)| word == "Save").expect("no Save at the prompt").1.center()
    };
    let mut window = Window::new(size);
    let mut press = |it: &mut Running| {
        let mut closed = false;
        let update = |app: &mut Hani, message: Message| {
            // The task of a save under way ends with the disk.
            let answers = matches!(message, Message::Save(SaveMessage::WaitAnswered(_)));
            let task = app.update(message);
            closed |= answers && closes(task);
        };
        let sent = window.press_at(&mut it.app, Hani::view, update, spot);
        (sent, closed)
    };
    for _ in 0..2 {
        let (sent, closed) = press(&mut it);
        assert!(
            matches!(sent[..], [Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Save))]),
            "{sent:?}"
        );
        assert!(!closed);
    }
    until_the_card(&mut it);
    let (sent, closed) = press(&mut it);
    let answers = |sent: &Message| {
        matches!(
            sent,
            Message::Save(SaveMessage::WaitAnswered(_))
                | Message::Save(SaveMessage::ConfirmAnswered(_))
        )
    };
    assert!(!sent.iter().any(answers) && !closed && it.app.offers_to_go_on(), "{sent:?}");
    until_it_is_read(&mut it);
    let (sent, closed) = press(&mut it);
    assert!(
        matches!(sent[..], [Message::Save(SaveMessage::WaitAnswered(WaitChoice::GoOn))]),
        "{sent:?}"
    );
    assert!(closed, "the window did not close");
    the_disk_is_back(&it, held);
}

/// Work done after the press of *Save* is in no file, and the card says so.
#[test]
fn the_card_tells_of_work_done_since_the_save() {
    if stands_down("the card, with work done since") {
        return;
    }
    let mut it = Running::new("close-work-since");
    let path = it.path.clone();
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.send(Message::Outliner(OutlinerMessage::Duplicated));
    it.send(Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())));
    until_the_card(&mut it);
    let words = Screen::of(it.app.view()).words();
    let told = |(word, _): &(String, _)| word.ends_with("Changes made since are not saved.");
    assert!(words.iter().any(told), "{words:?}");
    the_disk_is_back(&it, held);
}

/// Told to keep waiting, by the button or by Escape, the card is gone until
/// the window is asked to close again; and the close is not forgotten.
#[test]
fn a_close_told_to_wait_closes_once_the_save_is_down() {
    for escape in [false, true] {
        let mut it = Running::new("close-waits-on");
        let path = it.path.clone();
        let held = HeldBack::of(&it.app);
        it.save_to(&path);
        let id = iced::window::Id::unique();
        it.send(Message::TitleBar(TitleBarMessage::CloseRequested(id)));
        a_long_wait(&mut it);
        if escape {
            let key = iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape);
            let _ = it.app.on_key(key, iced::keyboard::Modifiers::empty());
        } else {
            assert!(!answered(&mut it, WaitChoice::Wait), "it closed");
        }
        assert!(!it.app.offers_to_go_on(), "escape {escape}: the card stayed");
        update(&mut it.app, Message::Wake);
        assert!(!it.app.offers_to_go_on(), "escape {escape}: it came back unasked");
        it.send(Message::Document(DocumentMessage::NewSculpt));
        assert!(!it.app.offers_to_go_on(), "escape {escape}: New closes nothing");
        it.send(Message::TitleBar(TitleBarMessage::CloseRequested(id)));
        assert!(it.app.offers_to_go_on(), "escape {escape}: asked again, it was not offered");
        drop(held);
        it.run();
        assert!(it.closed && path.is_file(), "escape {escape}: {}", it.app.status);
        assert_eq!(it.app.saves.waits, SaveWaits::Not);
    }
}

/// The prompt is under the card, and there again once it is told to wait:
/// *Save* pressed again asks again, and *Cancel* leaves no close to offer.
#[test]
fn the_prompt_is_there_again_once_told_to_wait() {
    let mut it = Running::new("close-prompt-again");
    it.app.project_path = Some(it.path.clone());
    let held = HeldBack::of(&it.app);
    it.send(Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())));
    it.send(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Save)));
    a_long_wait(&mut it);
    assert!(!answered(&mut it, WaitChoice::Wait) && it.app.confirm.is_some());
    it.send(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Save)));
    assert!(it.app.offers_to_go_on(), "asked again, it was not offered");
    assert!(!answered(&mut it, WaitChoice::Wait));
    it.send(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Cancel)));
    assert!(!answered(&mut it, WaitChoice::GoOn), "a close called off went ahead");
    the_disk_is_back(&it, held);
}

/// The save's answer takes the card away, a failure too, which stops the
/// close. The wait is counted from the first that was asked for.
#[test]
fn the_answer_takes_the_card_away() {
    let mut it = Running::new("close-save-fails");
    let path = it.path.clone();
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.send(Message::Document(DocumentMessage::NewSculpt));
    let since = it.app.saves.waits;
    assert_ne!(since, SaveWaits::Not);
    it.send(Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())));
    assert_eq!(it.app.saves.waits, since);
    a_long_wait(&mut it);
    block_the_rename(&path);
    drop(held);
    it.run();
    assert!(!it.closed && !it.app.offers_to_go_on(), "{}", it.app.status);
    assert!(it.app.status.starts_with("could not replace "), "{}", it.app.status);
    assert!(!answered(&mut it, WaitChoice::GoOn), "an old card closed the window");
}

/// With a document that has outgrown the room beside its save's copy, a
/// change waits for the disk; asking to close, and the card's answer, do not.
#[test]
fn a_close_makes_no_room_beside_a_save() {
    let mut it = Running::new("close-no-room");
    let path = it.path.clone();
    let over = busy_until_waited_for(&it.app);
    it.save_to(&path);
    let no_room = charged(&it.app);
    with_ceiling(&mut it.app, no_room);
    // Not run: it asks the window which it is.
    update(&mut it.app, Message::TitleBar(TitleBarMessage::Close));
    it.send(Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())));
    a_long_wait(&mut it);
    assert!(answered(&mut it, WaitChoice::GoOn));
    assert!(!over.load(Ordering::Acquire), "the disk was waited for");
    it.app.autosave.writer.settle_or_fail();
}

/// A restart on which the work is let go closes the window once the autosave
/// of it that is being written is down, and not before.
#[test]
fn an_update_in_place_waits_for_the_autosave_of_unsaved_work() {
    let mut it = Running::new("close-update-net");
    let held = HeldBack::of(&it.app);
    let _ = it.app.begin_autosave();
    assert!(it.app.document_unsaved() && it.app.autosave.in_flight() && !wrote_a_net(&it.app));
    let disk = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(500));
        drop(held);
    });
    update(
        &mut it.app,
        Message::Update(UpdateMessage::Installed(iced::window::Id::unique(), Ok(2))),
    );
    assert!(it.app.confirm.is_some(), "it did not ask");
    let net = it.app.net.written().expect("an autosave file").to_path_buf();
    let task = it.app.update(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
    assert!(net.is_file(), "it closed without the autosave");
    assert!(closes(task), "the window did not close");
    disk.join().unwrap();
}

/// An autosave that ends by failing is told of as one that is slow is: the
/// window closes without either.
#[test]
fn a_net_that_fails_as_an_update_closes_is_told_of() {
    let mut it = Running::new("close-update-net-fails");
    let held = HeldBack::of(&it.app);
    let _ = it.app.begin_autosave();
    let net = it.app.net.written().expect("an autosave file").to_path_buf();
    block_the_rename(&net);
    drop(held);
    assert!(it.app.wait_for_the_net().is_err(), "the failure was not heard");
    assert_eq!(it.app.wait_for_the_net(), Ok(()), "told of twice");
}

/// An autosave that nobody wants any more, on a disk that does not answer,
/// holds the close for a few seconds and no longer.
#[test]
fn a_close_gives_up_on_an_autosave_that_is_stuck() {
    let mut it = Running::new("close-autosave-stuck");
    it.app.write_autosave();
    let net = it.app.net.written().expect("an autosave file").to_path_buf();
    let held = HeldBack::of(&it.app);
    // So that a close that waits for it fails below, and does not hang.
    std::thread::spawn(move || {
        std::thread::sleep(PATIENCE * 4);
        drop(held);
    });
    let _ = it.app.begin_autosave();
    it.send(Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())));
    let task = it.app.update(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
    assert!(net.is_file(), "the disk was waited for to its end");
    assert_eq!(answers_of(task).len(), 1, "the window did not close");
}
