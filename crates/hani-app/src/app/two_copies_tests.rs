// SPDX-License-Identifier: AGPL-3.0-only

//! Two copies of the application over one state folder leave each other's
//! crash nets alone (issue 569). Two applications in one test are two copies:
//! a lock is held by the handle, and each opens its own.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};

use super::net::{ANOTHERS, NET, Net, look, settle, settle_pausing};
use super::test_support::*;
use super::*;
use hani_core::testing::assert_file_holds;

/// A copy that is running, with a stroke in its net, and the net's bytes.
fn a_copy_at_work(places: &crate::paths::Places) -> (Hani, PathBuf, Vec<u8>) {
    let mut app = app_over(places.clone());
    stroke_and_autosave(&mut app);
    let net = app.net.written().expect("the copy writes").to_path_buf();
    let bytes = std::fs::read(&net).expect("the copy wrote no net");
    (app, net, bytes)
}

fn stroke_and_autosave(app: &mut Hani) {
    press(app, centre_of_viewport());
    release(app);
    app.write_autosave();
    assert!(wrote_a_net(app), "no net was written: {}", app.status);
}

/// Whatever the second copy does, the first's net is as it was, and the second
/// writes at a name of its own.
#[test]
fn a_second_copy_leaves_the_firsts_net_whole() {
    type Does = fn(&mut Hani, &Scratch);
    let roads: [(&str, Does); 4] = [
        ("Discard", |app, _| {
            update(app, Message::Document(DocumentMessage::DiscardAutosave));
        }),
        ("Recover, then Save", |app, scratch| {
            update(app, Message::Document(DocumentMessage::RecoverAutosave));
            app.save_project(&scratch.join("mine.hani"));
        }),
        ("quit", |app, _| {
            update(
                app,
                Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())),
            );
            update(app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
        }),
        ("an autosave", |_, _| {}),
    ];
    for (road, does) in roads {
        let scratch = Scratch::new("two-copies");
        let places = scratch.places();
        let (first, net, bytes) = a_copy_at_work(&places);

        let mut second = app_over(places);
        assert_eq!(second.net.read(), None, "{road}: the first's net is offered");
        assert_ne!(second.net.written(), Some(net.as_path()), "{road}: one name for two");
        stroke_and_autosave(&mut second);
        stroke_and_autosave(&mut second);
        does(&mut second, &scratch);
        assert_file_holds(&net, &bytes, road);
        drop(first);
    }
}

/// A net both copies were offered is the one's that recovers it, and the
/// other's Recover and Discard then leave it alone and say why.
#[test]
fn a_net_another_copy_came_to_since_the_look_is_left_alone() {
    for press in [
        Message::Document(DocumentMessage::RecoverAutosave),
        Message::Document(DocumentMessage::DiscardAutosave),
    ] {
        let scratch = Scratch::new("two-copies-since");
        let places = scratch.places();
        let (died, net, bytes) = a_copy_at_work(&places);
        drop(died);
        let mut second = app_over(places.clone());
        let mut first = app_over(places);
        assert_eq!(second.net.read(), Some(net.as_path()), "the fixture needs it offered");
        update(&mut first, Message::Document(DocumentMessage::RecoverAutosave));
        assert_eq!(first.net.written(), Some(net.as_path()), "{}", first.status);

        let before = digest(&second);
        update(&mut second, press.clone());
        assert_eq!(second.status, ANOTHERS, "{press:?}");
        assert_eq!(digest(&second), before, "{press:?} took the other's work");
        assert!(!second.offers_a_net(), "{press:?}: it is offered still");
        assert_file_holds(&net, &bytes, "the net");
    }
}

/// The claim goes where the net goes: after Recover, after a Discard that
/// moves the net to the sooner name, and where the autosave comes on late,
/// a copy started then neither offers nor writes at the name.
#[test]
fn the_claim_follows_the_net() {
    for (press, off) in [
        (Message::Document(DocumentMessage::RecoverAutosave), false),
        (Message::Document(DocumentMessage::DiscardAutosave), false),
        (Message::Document(DocumentMessage::RecoverAutosave), true),
        (Message::Document(DocumentMessage::DiscardAutosave), true),
    ] {
        let case = format!("{press:?}, the autosave off: {off}");
        let scratch = Scratch::new("two-copies-follows");
        let places = scratch.places();
        let (died, net, _) = a_copy_at_work(&places);
        drop(died);
        let mut first = app_over(places.clone());
        if off {
            first.net = Net::offering(net.clone());
        }
        update(&mut first, press);
        assert_eq!(first.net.written(), Some(net.as_path()), "{case}: {}", first.status);
        stroke_and_autosave(&mut first);

        let second = app_over(places);
        assert_eq!(second.net.read(), None, "{case}: a net in use is offered");
        assert!(second.net.written().is_some_and(|at| at != net), "{case}: one name for two");
    }
}

/// A copy that died leaves its lock's file and no lock: its net is offered,
/// and Discard takes it away.
#[test]
fn a_copy_that_died_leaves_a_net_that_is_offered() {
    let scratch = Scratch::new("two-copies-died");
    let places = scratch.places();
    let (died, net, _) = a_copy_at_work(&places);
    drop(died);
    assert!(net.with_extension("lock").is_file(), "the fixture needs the lock's file");
    let mut next = app_over(places);
    assert_eq!(next.net.read(), Some(net.as_path()));
    update(&mut next, Message::Document(DocumentMessage::DiscardAutosave));
    assert!(!net.exists() && next.net.read().is_none(), "{}", next.status);
}

/// Copies that start at one moment write at names of their own.
#[test]
fn copies_that_start_at_one_moment_write_at_names_of_their_own() {
    const COPIES: usize = 6;
    let scratch = Scratch::new("two-copies-at-once");
    let folder = scratch.join("state");
    let together = Arc::new(Barrier::new(COPIES));
    let copies: Vec<_> = (0..COPIES)
        .map(|_| {
            let (folder, together) = (folder.clone(), Arc::clone(&together));
            std::thread::spawn(move || {
                together.wait();
                settle(&folder, Net::off(), look, crate::files::set_aside).net
            })
        })
        .collect();
    let nets: Vec<Net> = copies.into_iter().map(|copy| copy.join().expect("a copy")).collect();
    let mut names: Vec<&Path> = nets.iter().filter_map(Net::written).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), COPIES, "{names:?}");
}

/// A folder that takes no lock goes on as before there were any: the net
/// left is offered, and the session writes beside it.
#[test]
fn a_folder_that_takes_no_lock_goes_on_without() {
    let scratch = Scratch::new("two-copies-no-lock");
    let places = scratch.places();
    let net = places.state_file(NET).expect("a state folder");
    for number in 1..=net::NET_NAMES {
        let lock = net.with_file_name(net::net_name(number)).with_extension("lock");
        std::fs::create_dir_all(lock).expect("a folder in the lock's place");
    }
    let (died, net, _) = a_copy_at_work(&places);
    drop(died);
    let mut next = app_over(places);
    assert_eq!(next.net.read(), Some(net.as_path()), "the net is not offered");
    stroke_and_autosave(&mut next);
    update(&mut next, Message::Document(DocumentMessage::DiscardAutosave));
    assert!(next.net.written() == Some(net.as_path()) && net.is_file(), "{}", next.status);
}

/// A folder that took no lock at the start and takes one later: the copy has
/// one from its next autosave on, and another leaves its net alone (issue
/// 823).
#[test]
fn a_folder_that_takes_a_lock_later_is_asked_again() {
    for settles in [false, true] {
        let scratch = Scratch::new("two-copies-lock-later");
        let places = scratch.places();
        let net = places.state_file(NET).expect("a state folder");
        let lock = net.with_extension("lock");
        std::fs::create_dir_all(&lock).expect("a folder in the lock's place");
        let (mut first, _, _) = a_copy_at_work(&places);
        assert_eq!(first.net.written(), Some(net.as_path()));
        std::fs::remove_dir(&lock).expect("the lock's place");
        if settles {
            let folder = net.parent().expect("a folder").to_path_buf();
            assert_eq!(first.settle_the_nets(&folder, look), "");
        } else {
            stroke_and_autosave(&mut first);
        }
        let bytes = std::fs::read(&net).expect("the net");
        let mut second = app_over(places);
        assert_eq!(second.net.read(), None, "settled {settles}: a net in use is offered");
        stroke_and_autosave(&mut second);
        assert_file_holds(&net, &bytes, "the first's net");
    }
}

/// A net that another copy is only looking at is waited for, and one that a
/// copy writes is not waited for longer than the looks there are (issue 823).
#[test]
fn a_net_another_copy_is_looking_at_is_offered_by_this_one_too() {
    let scratch = Scratch::new("two-copies-looking");
    let places = scratch.places();
    let (died, net, _) = a_copy_at_work(&places);
    drop(died);
    let folder = net.parent().expect("a folder");
    let lock = net.with_extension("lock");
    let mut looking = Some(crate::files::Lock::take(&lock).expect("the other's look"));
    let mut pauses = 0;
    let settled = settle_pausing(folder, Net::off(), look, crate::files::set_aside, || {
        pauses += 1;
        if pauses == 2 {
            looking = None;
        }
    });
    assert_eq!(settled.net.read(), Some(net.as_path()), "the net was passed over");
    assert_eq!(pauses, 2);
    drop(settled);

    let _writes = crate::files::Lock::take(&lock).expect("the other's net");
    let mut pauses = 0;
    let settled = settle_pausing(folder, Net::off(), look, crate::files::set_aside, || pauses += 1);
    assert_eq!((settled.net.read(), pauses), (None, 5), "a net in use");
}
