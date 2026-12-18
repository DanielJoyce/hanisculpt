// SPDX-License-Identifier: AGPL-3.0-only

//! A crash net that is offered stands until the person deals with it
//! (issue 558): the session writes beside it, a save of other work leaves
//! it, Recover or Discard puts it away, and two of them are offered one
//! after the other.

use super::net::{Found, NET_NAMES, Net, Why, net_name, settle};
use super::test_support::*;
use super::*;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A net that reads, left at `name` in `places`'s state folder by a session
/// that did not save, with its bytes.
fn a_net_left_at(places: &crate::paths::Places, name: &str) -> (PathBuf, Vec<u8>) {
    let net = places.state_file(name).expect("a test's places have a state folder");
    std::fs::create_dir_all(net.parent().expect("a folder")).expect("the state folder");
    // Two strokes, so that its bytes are not those of a session's net
    // after one.
    let mut saver = app_with_unsaved_work();
    press(&mut saver, centre_of_viewport());
    release(&mut saver);
    saver.net = Net::at(net.clone());
    saver.write_autosave();
    let bytes = std::fs::read(&net).expect("the net was not written");
    (net, bytes)
}

/// A stroke, and the autosave it makes due.
fn stroke_and_autosave(app: &mut Hani) {
    press(app, centre_of_viewport());
    release(app);
    assert!(app.unsaved, "the stroke made nothing to autosave");
    app.write_autosave();
}

fn reads(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|bytes| hani_core::project::read(&mut bytes.as_slice()).is_ok())
}

/// Say that the file at `path` was last written `seconds` after the epoch:
/// a time of the test's own, so that which is newer is not left to the
/// clock.
fn written_at(path: &Path, seconds: u64) {
    std::fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)))
        .expect("the time a file was written");
}

/// The road the ticket was opened on: a net offered at start, three
/// intervals of work without Recover, and the net is as it was, with this
/// session's beside it.
#[test]
fn an_offered_net_is_not_written_over_by_the_sessions_autosave() {
    let scratch = Scratch::new("offered-stands");
    let places = scratch.places();
    let (net, bytes) = a_net_left_at(&places, "autosave.hani");

    let mut app = app_over(places);
    assert_eq!(app.status, "an autosave from a previous session is in File > Recover");
    assert!(app.has_autosave(), "the net was not offered");
    for _ in 0..3 {
        stroke_and_autosave(&mut app);
    }

    assert!(std::fs::read(&net).ok() == Some(bytes), "the offered net was written over");
    let own = net.with_file_name("autosave-2.hani");
    assert_eq!(app.net.written(), Some(own.as_path()));
    assert!(reads(&own), "this session's net was not written beside it");
    assert_eq!(app.net.read(), Some(net.as_path()), "the net is no longer offered");
}

/// A save of other work takes away this session's net and leaves the one
/// offered, which the next start offers again.
#[test]
fn a_save_of_other_work_leaves_the_offered_net_for_the_next_start() {
    let scratch = Scratch::new("offered-save");
    let places = scratch.places();
    let (net, bytes) = a_net_left_at(&places, "autosave.hani");

    let mut app = app_over(places.clone());
    stroke_and_autosave(&mut app);
    let own = app.net.written().expect("the session writes").to_path_buf();
    app.save_project(&scratch.join("mine.hani"));
    assert!(!app.unsaved, "the save failed: {}", app.status);

    assert!(std::fs::read(&net).ok() == Some(bytes.clone()), "the save took the offered net");
    assert!(!own.exists(), "the save left this session's net");
    drop(app);
    let next = app_over(places);
    assert_eq!(next.status, "an autosave from a previous session is in File > Recover");
    assert_eq!(next.net.read(), Some(net.as_path()));
    assert!(std::fs::read(&net).ok() == Some(bytes), "{} changed", net.display());
}

/// Recover makes the net this session's: the autosave writes there, what
/// the session wrote before is taken away, and the save that follows
/// takes the net away, so the next start offers nothing.
#[test]
fn a_net_recovered_and_saved_is_taken_away() {
    let scratch = Scratch::new("offered-recover");
    let places = scratch.places();
    let (net, _) = a_net_left_at(&places, "autosave.hani");

    let mut app = app_over(places.clone());
    stroke_and_autosave(&mut app);
    let own = app.net.written().expect("the session writes").to_path_buf();
    app.unsaved = false;
    update(&mut app, Message::RecoverAutosave);
    assert_eq!(app.status, "recovered the autosave; save it somewhere");
    assert_eq!(app.net.written(), Some(net.as_path()), "the recovered net is not this session's");
    assert!(!own.exists(), "what this session wrote before the recovery was left to be offered");
    assert!(!app.has_autosave(), "the net recovered is offered still");

    app.save_project(&scratch.join("mine.hani"));
    assert!(!app.unsaved, "the save failed: {}", app.status);
    assert!(!net.exists(), "the save left the net recovered");
    drop(app);
    let next = app_over(places);
    assert!(!next.has_autosave(), "the next start offered a net: {}", next.status);
}

/// Discard takes the net away unopened, and this session's net, at the
/// name after it, takes its name: the next autosave writes at the first
/// name again.
#[test]
fn a_net_discarded_is_taken_away_and_the_session_takes_its_name() {
    let scratch = Scratch::new("offered-discard");
    let places = scratch.places();
    let (net, bytes) = a_net_left_at(&places, "autosave.hani");

    let mut app = app_over(places.clone());
    stroke_and_autosave(&mut app);
    let own = net.with_file_name("autosave-2.hani");
    let mine = std::fs::read(&own).expect("this session's net");
    update(&mut app, Message::DiscardAutosave);

    assert_eq!(app.status, "discarded the autosave");
    assert!(!app.has_autosave(), "the net discarded is offered still");
    assert!(app.unsaved, "the discard took this session's work for saved");
    assert_eq!(app.net.written(), Some(net.as_path()), "the session did not take the first name");
    assert!(!own.exists(), "this session's net was left at the second name");
    let now = std::fs::read(&net).expect("this session's net at the first name");
    assert!(now != bytes, "the net discarded is still there");
    assert!(now == mine, "this session's net was not moved to the first name");
    stroke_and_autosave(&mut app);
    assert!(reads(&net), "the next autosave did not write at the first name");
    assert!(!own.exists(), "the next autosave wrote at the second name");
}

/// Two sessions that stopped without saving, the second while the first's
/// net was offered: both nets stand, the newest is offered first, by the
/// time it was written and not by its name, and the other once that one is
/// dealt with.
#[test]
fn two_nets_stand_and_the_newest_is_offered_first() {
    let scratch = Scratch::new("offered-two");
    let places = scratch.places();
    let (first, first_bytes) = a_net_left_at(&places, "autosave.hani");
    let mut second_session = app_over(places.clone());
    stroke_and_autosave(&mut second_session);
    let second = first.with_file_name("autosave-2.hani");
    assert_eq!(second_session.net.written(), Some(second.as_path()));
    drop(second_session);
    let second_bytes = std::fs::read(&second).expect("the second net");

    for (older, newer) in [(&first, &second), (&second, &first)] {
        written_at(older, 1_000);
        written_at(newer, 2_000);
        let mut app = app_over(places.clone());
        assert_eq!(app.status, "an autosave from a previous session is in File > Recover");
        assert_eq!(app.net.read(), Some(newer.as_path()), "the newest was not offered first");
        assert_eq!(app.net.written(), Some(first.with_file_name("autosave-3.hani").as_path()));
        stroke_and_autosave(&mut app);
        assert!(
            std::fs::read(&first).ok() == Some(first_bytes.clone()),
            "{} changed",
            first.display()
        );
        assert!(
            std::fs::read(&second).ok() == Some(second_bytes.clone()),
            "{} changed",
            second.display()
        );
        let _ = std::fs::remove_file(first.with_file_name("autosave-3.hani"));
    }

    // The first is the newer now. Discarding it offers the second.
    let mut app = app_over(places.clone());
    update(&mut app, Message::DiscardAutosave);
    assert_eq!(
        app.status,
        "discarded the autosave; an autosave from a previous session is in File > Recover"
    );
    assert_eq!(app.net.read(), Some(second.as_path()), "the other was not offered next");
    assert_eq!(app.net.written(), Some(first.as_path()));
}

/// Every name holds a net that reads: none is written over, the autosave
/// is off, and the start says so.
#[test]
fn when_every_name_holds_a_net_the_autosave_is_off_and_says_so() {
    let scratch = Scratch::new("offered-full");
    let places = scratch.places();
    let (first, bytes) = a_net_left_at(&places, "autosave.hani");
    for number in 2..=NET_NAMES {
        std::fs::write(first.with_file_name(net_name(number)), &bytes).expect("write failed");
    }

    let mut app = app_over(places);
    assert_eq!(
        app.status,
        "autosave is off; an autosave from a previous session is in File > Recover"
    );
    assert_eq!(app.net.written(), None);
    stroke_and_autosave(&mut app);
    for number in 1..=NET_NAMES {
        let name = first.with_file_name(net_name(number));
        assert!(std::fs::read(&name).ok() == Some(bytes.clone()), "{} was written", name.display());
    }
}

/// What each name can hold, for the table of what a start settles.
#[derive(Clone, Copy, Debug)]
enum Holds {
    Reads,
    Free,
    /// A refused net that cannot be set aside.
    Held,
}

/// A row of the table below: what the first two names hold, and then
/// where the autosave writes, what is offered in order, and whether
/// "autosaving to" is said.
type Row = ((Holds, Holds), (Option<u32>, &'static [u32], bool));

/// The table of what a start settles, the first two names by what each
/// holds, every other name free: where the autosave writes, what stands in
/// the order it is offered, and whether the start says where the autosave
/// goes. It extends the table of issue 535 by the nets that stand: a net
/// that reads is never written at, and both of two that read are offered.
#[test]
fn what_a_start_settles_by_what_the_first_two_names_hold() {
    use Holds::{Free, Held, Reads};
    let scratch = Scratch::new("offered-table");
    let folder = scratch.join("state");
    std::fs::create_dir_all(&folder).expect("the state folder");
    let name = |number: u32| folder.join(net_name(number));
    let table: [Row; 9] = [
        ((Reads, Reads), (Some(3), &[1, 2], false)),
        ((Reads, Free), (Some(2), &[1], false)),
        ((Reads, Held), (Some(3), &[1], true)),
        ((Free, Reads), (Some(1), &[2], false)),
        ((Free, Free), (Some(1), &[], false)),
        ((Free, Held), (Some(1), &[], false)),
        ((Held, Reads), (Some(3), &[2], true)),
        ((Held, Free), (Some(2), &[], true)),
        ((Held, Held), (Some(3), &[], true)),
    ];
    for ((first, second), (written, offered, said_where)) in table {
        let holds = |path: &Path| {
            let at = if path == name(1) {
                first
            } else if path == name(2) {
                second
            } else {
                Free
            };
            match at {
                Reads => Found::Reads,
                Free => Found::Nothing,
                Held => Found::Refused(Why::WillNotRead),
            }
        };
        let settled = settle(&folder, None, holds, |_, _| Err(std::io::Error::other("refused")));
        let case = format!("{first:?}, {second:?}");
        assert_eq!(settled.net.written(), written.map(name).as_deref(), "{case}");
        let standing: Vec<PathBuf> = offered.iter().copied().map(name).collect();
        assert_eq!(settled.net.standing(), standing.as_slice(), "{case}");
        let said = settled.said_at_start().unwrap_or_default();
        assert_eq!(said.contains("autosaving to"), said_where, "{case}: {said}");
        assert_eq!(said.contains("File > Recover"), !offered.is_empty(), "{case}: {said}");
    }

    // And every name held or read: written nowhere, and said to be off.
    for every in [Found::Reads, Found::Refused(Why::WillNotRead)] {
        let settled =
            settle(&folder, None, |_| every, |_, _| Err(std::io::Error::other("refused")));
        assert_eq!(settled.net.written(), None, "{every:?}");
        let said = settled.said_at_start().expect("something is said");
        assert!(said.contains("autosave is off"), "{every:?}: {said}");
    }
}

/// A copy of a refused net kept at a later aside name is found though a
/// sooner one is free, and no second copy is made there.
#[test]
fn a_copy_kept_at_a_later_name_is_found_before_a_sooner_free_one_is_used() {
    let scratch = Scratch::new("offered-copy-later");
    let places = scratch.places();
    let net = places.state_file("autosave.hani").expect("a state folder");
    std::fs::create_dir_all(net.parent().expect("a folder")).expect("the state folder");
    std::fs::write(&net, b"not a project").expect("write failed");
    let aside = |number: u32| net.with_file_name(format!("autosave-unreadable-{number}.hani"));
    std::fs::write(aside(1), b"kept before").expect("write failed");
    std::fs::hard_link(&net, aside(3)).expect("a link");

    let app = app_over(places);
    assert!(
        app.status.contains(&format!("kept as {}", crate::files::shown_path(&aside(3)))),
        "{}",
        app.status
    );
    assert!(!aside(2).exists(), "a second copy was made at a sooner name");
}

/// A folder at a net's name was not made by this code: it is refused where
/// it is, not moved, and the autosave writes at the next name.
#[test]
fn a_folder_at_a_nets_name_is_left_where_it_is() {
    let scratch = Scratch::new("offered-folder");
    let places = scratch.places();
    let net = places.state_file("autosave.hani").expect("a state folder");
    std::fs::create_dir_all(&net).expect("a folder at the net's name");
    std::fs::write(net.join("theirs"), b"theirs").expect("write failed");

    let mut app = app_over(places);
    let own = net.with_file_name("autosave-2.hani");
    assert_eq!(
        app.status,
        format!(
            "an autosave from a previous session is a folder; left as {}; autosaving to {}",
            crate::files::shown_path(&net),
            crate::files::shown_path(&own)
        )
    );
    assert_eq!(std::fs::read(net.join("theirs")).ok(), Some(b"theirs".to_vec()));
    assert!(!net.with_file_name("autosave-unreadable-1.hani").exists(), "the folder was moved");
    stroke_and_autosave(&mut app);
    assert!(reads(&own), "the autosave was not written at the next name");
}

/// The net's own writer refuses a link at its name, whoever put it there
/// after the timer looked: the file it names is not written.
#[test]
fn the_nets_writer_refuses_a_link_at_its_name() {
    let scratch = Scratch::new("offered-writer-link");
    let theirs = scratch.join("theirs.hani");
    std::fs::write(&theirs, b"theirs").expect("write failed");
    let net = scratch.join("autosave.hani");
    std::os::unix::fs::symlink(&theirs, &net).expect("a link");

    assert!(super::autosave::net_part(&net).is_err(), "the writer took a link");
    assert!(
        std::fs::read(&theirs).ok() == Some(b"theirs".to_vec()),
        "{} changed",
        theirs.display()
    );
}
