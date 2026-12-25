// SPDX-License-Identifier: AGPL-3.0-only

//! A close that waits for a disk that does not answer
//! (`app/close_waits.rs`, issue 747). The disk is the writing thread held
//! back; the wait is put in the past, and only the one test that is about
//! giving up on a disk waits for it.

use super::*;
use crate::app::close_waits::{CloseWaits, PATIENCE};
use crate::app::pressing::{Screen, stands_down};
use crate::message::CloseChoice;

/// The timer rings, as long after the close was asked for as it waits.
fn a_long_wait(it: &mut Running) {
    // A picture of a row waits for the hand to be still, by the same timer.
    it.app.thumbnails = false;
    let CloseWaits::Since(since) = it.app.saves.close else {
        panic!("no close waits: {:?}", it.app.saves.close);
    };
    assert_eq!(it.app.next_due(), Some(since + PATIENCE), "nothing wakes the window for it");
    update(&mut it.app, Message::Wake);
    assert!(!it.app.offers_to_close(), "offered at once");
    it.app.saves.close = CloseWaits::Since(since - PATIENCE);
    update(&mut it.app, Message::Wake);
    assert!(it.app.offers_to_close() && it.app.modal_open(), "nothing was offered");
    assert_eq!(it.app.next_due(), None, "it wakes the window again");
}

/// Answer the card, and whether that closes the window.
fn answered(it: &mut Running, choice: CloseChoice) -> bool {
    let task = it.app.update(Message::CloseAnswered(choice));
    answers_of(task)
        .iter()
        .any(|action| matches!(action, Action::Window(iced_runtime::window::Action::Close(_))))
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
    let save = Message::ConfirmAnswered(ConfirmChoice::Save);
    let discard = Message::ConfirmAnswered(ConfirmChoice::Discard);
    let roads: [(&str, Vec<Message>); 5] = [
        ("a close", vec![Message::CloseRequested(id)]),
        ("an update to put in place", vec![Message::UpdateInstallRequested(id)]),
        ("an update in place", vec![Message::UpdateInstalled(id, Ok(2))]),
        ("the prompt, Save", vec![save]),
        ("the prompt, Discard", vec![discard]),
    ];
    for (road, messages) in roads {
        let mut it = Running::new("close-anyway");
        let path = it.path.clone();
        it.app.write_autosave();
        let held = HeldBack::of(&it.app);
        if road.starts_with("the prompt") {
            it.app.project_path = Some(path.clone());
            it.send(Message::CloseRequested(id));
            assert!(it.app.confirm.is_some(), "{road}: the fixture needs the prompt");
        }
        if road != "the prompt, Save" {
            it.save_to(&path);
        }
        for message in messages {
            it.send(message);
        }
        a_long_wait(&mut it);
        assert!(answered(&mut it, CloseChoice::Close), "{road}: the window did not close");
        assert!(!path.exists(), "{road}: the disk came back by itself");
        assert!(wrote_a_net(&it.app), "{road}: the net went, with the save not down");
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
    it.send(Message::CloseRequested(iced::window::Id::unique()));
    assert!(it.app.close_offer_card().is_none());
    a_long_wait(&mut it);
    let not_written = it.app.saves.not_written();
    assert!(not_written.contains("sculpt.hani") && not_written.contains("second.hani"));
    let mut screen = Screen::of(it.app.view());
    let said = format!("Not written yet: {not_written}. Closing now may lose that work.");
    assert!(screen.shows(&said), "{:?}", screen.words());
    for (label, choice) in
        [("Keep waiting", CloseChoice::Wait), ("Close without waiting", CloseChoice::Close)]
    {
        let sent = screen.press(label);
        assert!(matches!(sent[..], [Message::CloseAnswered(sent)] if sent == choice), "{sent:?}");
    }
    drop(screen);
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
        it.send(Message::CloseRequested(id));
        a_long_wait(&mut it);
        if escape {
            let key = iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape);
            let _ = it.app.on_key(key, iced::keyboard::Modifiers::empty());
        } else {
            assert!(!answered(&mut it, CloseChoice::Wait), "it closed");
        }
        assert!(!it.app.offers_to_close(), "escape {escape}: the card stayed");
        update(&mut it.app, Message::Wake);
        assert!(!it.app.offers_to_close(), "escape {escape}: it came back unasked");
        it.send(Message::CloseRequested(id));
        assert!(it.app.offers_to_close(), "escape {escape}: asked again, it was not offered");
        drop(held);
        it.run();
        assert!(it.closed && path.is_file(), "escape {escape}: {}", it.app.status);
        assert_eq!(it.app.saves.close, CloseWaits::Not);
    }
}

/// The prompt is under the card, and there again once it is told to wait:
/// *Save* pressed again asks again, and *Cancel* leaves no close to offer.
#[test]
fn the_prompt_is_there_again_once_told_to_wait() {
    let mut it = Running::new("close-prompt-again");
    it.app.project_path = Some(it.path.clone());
    let held = HeldBack::of(&it.app);
    it.send(Message::CloseRequested(iced::window::Id::unique()));
    it.send(Message::ConfirmAnswered(ConfirmChoice::Save));
    a_long_wait(&mut it);
    assert!(!answered(&mut it, CloseChoice::Wait) && it.app.confirm.is_some());
    it.send(Message::ConfirmAnswered(ConfirmChoice::Save));
    assert!(it.app.offers_to_close(), "asked again, it was not offered");
    assert!(!answered(&mut it, CloseChoice::Wait));
    it.send(Message::ConfirmAnswered(ConfirmChoice::Cancel));
    assert!(!answered(&mut it, CloseChoice::Close), "a close called off went ahead");
    the_disk_is_back(&it, held);
}

/// The save's answer takes the card away, a failure too, which stops the
/// close; and what puts another document in place raises none.
#[test]
fn the_answer_takes_the_card_away() {
    let mut it = Running::new("close-save-fails");
    let path = it.path.clone();
    let held = HeldBack::of(&it.app);
    it.save_to(&path);
    it.send(Message::NewSculpt);
    assert_eq!(it.app.saves.close, CloseWaits::Not, "New closes nothing");
    it.send(Message::CloseRequested(iced::window::Id::unique()));
    a_long_wait(&mut it);
    block_the_rename(&path);
    drop(held);
    it.run();
    assert!(!it.closed && !it.app.offers_to_close(), "{}", it.app.status);
    assert!(it.app.status.starts_with("could not replace "), "{}", it.app.status);
    assert!(!answered(&mut it, CloseChoice::Close), "an old card closed the window");
}

/// With a document that has outgrown the room beside its save's copy, a
/// change waits for the disk; asking to close, and the card's answer, do not.
#[test]
fn a_close_makes_no_room_beside_a_save() {
    let mut it = Running::new("close-no-room");
    let path = it.path.clone();
    let over = a_moment_at_the_writer(&it.app);
    it.save_to(&path);
    let no_room = charged(&it.app);
    with_ceiling(&mut it.app, no_room);
    // Not run: it asks the window which it is.
    update(&mut it.app, Message::WindowClose);
    it.send(Message::CloseRequested(iced::window::Id::unique()));
    a_long_wait(&mut it);
    assert!(answered(&mut it, CloseChoice::Close));
    assert!(!over.load(Ordering::Acquire), "the disk was waited for");
    it.app.autosave.writer.settle_or_fail();
}

/// An autosave that nobody wants any more, on a disk that does not answer,
/// holds the close for a few seconds and no longer.
#[test]
fn a_close_gives_up_on_an_autosave_that_is_stuck() {
    let mut it = Running::new("close-autosave-stuck");
    it.app.write_autosave();
    let held = HeldBack::of(&it.app);
    // So that a close that waits for it fails below, and does not hang.
    std::thread::spawn(move || {
        std::thread::sleep(PATIENCE * 4);
        drop(held);
    });
    let _ = it.app.begin_autosave();
    it.send(Message::CloseRequested(iced::window::Id::unique()));
    let task = it.app.update(Message::ConfirmAnswered(ConfirmChoice::Discard));
    assert!(wrote_a_net(&it.app), "the disk was waited for to its end");
    assert_eq!(answers_of(task).len(), 1, "the window did not close");
}
