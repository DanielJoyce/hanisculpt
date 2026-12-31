// SPDX-License-Identifier: AGPL-3.0-only

//! A crash net that is offered stands until the person deals with it
//! (issue 558): the session writes beside it, a save of other work leaves
//! it, Recover or Discard puts it away, and two of them are offered one
//! after the other.

use super::net::{DISCARDED, Found, NET, NET_NAMES, Net, Why, net_name, settle};
use super::test_support::*;
use super::*;
use hani_core::testing::assert_file_holds;
use std::collections::BTreeMap;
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
    assert!(app.offers_a_net(), "the net was not offered");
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
    update(&mut app, Message::Document(DocumentMessage::RecoverAutosave));
    assert_eq!(app.status, "recovered the autosave; save it somewhere");
    assert_eq!(app.net.written(), Some(net.as_path()), "the recovered net is not this session's");
    assert!(!own.exists(), "what this session wrote before the recovery was left to be offered");
    assert!(!app.offers_a_net(), "the net recovered is offered still");

    app.save_project(&scratch.join("mine.hani"));
    assert!(!app.unsaved, "the save failed: {}", app.status);
    assert!(!net.exists(), "the save left the net recovered");
    drop(app);
    let next = app_over(places);
    assert!(!next.offers_a_net(), "the next start offered a net: {}", next.status);
}

/// Discard puts the net away unopened, and this session's net, at the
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
    update(&mut app, Message::Document(DocumentMessage::DiscardAutosave));

    assert_eq!(app.status, "discarded the autosave");
    assert!(!app.offers_a_net(), "the net discarded is offered still");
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
    update(&mut app, Message::Document(DocumentMessage::DiscardAutosave));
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
        let settled =
            settle(&folder, Net::off(), holds, |_, _| Err(std::io::Error::other("refused")));
        let case = format!("{first:?}, {second:?}");
        assert_eq!(settled.net.written(), written.map(name).as_deref(), "{case}");
        let standing: Vec<PathBuf> = offered.iter().copied().map(name).collect();
        assert_eq!(settled.net.standing(), standing.as_slice(), "{case}");
        let said = settled.said_at_start();
        assert_eq!(said.contains("autosaving to"), said_where, "{case}: {said}");
        assert_eq!(said.contains("File > Recover"), !offered.is_empty(), "{case}: {said}");
    }

    // And every name held or read: written nowhere, and said to be off.
    for every in [Found::Reads, Found::Refused(Why::WillNotRead)] {
        let settled =
            settle(&folder, Net::off(), |_| every, |_, _| Err(std::io::Error::other("refused")));
        assert_eq!(settled.net.written(), None, "{every:?}");
        let said = settled.said_at_start();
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
#[cfg(unix)]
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

/// Every file in the state folder of `places`, by name, with its bytes. Not
/// the locks on the nets' names, which are made once and hold nothing.
fn the_state_folder(places: &crate::paths::Places) -> BTreeMap<String, Vec<u8>> {
    let net = places.state_file(NET).expect("a state folder");
    let Ok(entries) = std::fs::read_dir(net.parent().expect("a folder")) else {
        return BTreeMap::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.path().extension().is_none_or(|kind| kind != "lock" && kind != "own"))
        .filter_map(|entry| {
            let bytes = std::fs::read(entry.path()).ok()?;
            Some((entry.file_name().to_string_lossy().into_owned(), bytes))
        })
        .collect()
}

/// The net names in the state folder of `places` that hold a file.
fn nets_on_disk(places: &crate::paths::Places) -> Vec<String> {
    let names: Vec<String> = (1..=NET_NAMES).map(net_name).collect();
    the_state_folder(places).into_keys().filter(|name| names.contains(name)).collect()
}

/// Close the window as the person does, and answer Discard if asked.
fn quit_letting_the_work_go(app: &mut Hani) {
    update(app, Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())));
    if app.confirm.is_some() {
        update(app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
    }
}

/// Nine sessions that stop as a crash or a kill does: each leaves its net.
fn nine_sessions_killed(places: &crate::paths::Places) {
    for _ in 0..NET_NAMES {
        let mut app = app_over(places.clone());
        stroke_and_autosave(&mut app);
        assert!(wrote_a_net(&app), "a session wrote no net: {}", app.status);
    }
    assert_eq!(nets_on_disk(places).len(), NET_NAMES as usize, "a kill took a net away");
}

/// A quit on which the person lets the work go takes the session's own net
/// with it: nine of them leave no net at all, and the tenth start writes at
/// the first name.
#[test]
fn nine_quits_that_let_the_work_go_leave_no_net() {
    let scratch = Scratch::new("offered-nine-quits");
    let places = scratch.places();
    for session in 1..=NET_NAMES {
        let mut app = app_over(places.clone());
        stroke_and_autosave(&mut app);
        assert!(wrote_a_net(&app), "session {session} wrote no net: {}", app.status);
        quit_letting_the_work_go(&mut app);
        assert_eq!(nets_on_disk(&places), Vec::<String>::new(), "session {session} left a net");
    }
    let tenth = app_over(places.clone());
    assert!(!tenth.offers_a_net(), "the tenth start offered a net: {}", tenth.status);
    assert_eq!(tenth.net.written(), places.state_file(NET).as_deref());
}

/// Ask for the restart into a downloaded update as the person does, and
/// answer Discard if the prompt asks about unsaved work: the install
/// begins, and its task, which would swap the binary, is dropped unrun.
/// Returns the window's id, for the install's answer.
fn restart(app: &mut Hani, scratch: &Scratch) -> iced::window::Id {
    let id = iced::window::Id::unique();
    with_an_update(app, scratch);
    update(app, Message::Update(UpdateMessage::InstallRequested(id)));
    if app.confirm.is_some() {
        update(app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
    }
    assert!(
        matches!(app.restart.install, super::restart::Install::UnderWay { .. }),
        "the install did not begin: {}",
        app.status
    );
    id
}

/// A restart on which the work was let go keeps the last autosave of it:
/// the net stands after the install, and the next start offers it, with
/// its Recover and its Discard. One still being written as the install ends
/// is waited for, or the process would end before it. What was done while it
/// ran is asked about first (issue 568).
#[test]
fn a_restart_that_let_the_work_go_leaves_the_net_for_the_next_start() {
    let scratch = Scratch::new("offered-restart");
    let places = scratch.places();
    let mut app = app_over(places.clone());
    stroke_and_autosave(&mut app);
    let net = app.net.written().expect("the session writes").to_path_buf();
    let id = restart(&mut app, &scratch);
    press(&mut app, centre_of_viewport());
    release(&mut app);
    let mut bytes = Vec::new();
    hani_core::project::write(&mut bytes, &app.doc, &app.project_state()).unwrap();
    busy_until_waited_for(&app);
    interval_and_pause_gone_by(&mut app);
    update(&mut app, Message::Wake);
    assert!(app.autosave.in_flight(), "no autosave was begun: {}", app.status);
    update(&mut app, Message::Update(UpdateMessage::Installed(id, Ok(2))));
    assert_eq!(app.confirm, Some(PendingAction::Restart(id)), "it did not ask");
    update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));

    assert_file_holds(&net, &bytes, "the restart took the net away");
    drop(app);
    let next = app_over(places);
    assert_eq!(next.status, "an autosave from a previous session is in File > Recover");
    assert_eq!(next.net.read(), Some(net.as_path()), "the next start does not offer it");
}

/// The install can end with the workbench up, where `unsaved` is the
/// piece's and the model's is set aside. A stroke on the model, written by
/// an interval, and the workbench opened before the install's end: the net
/// stands, and holds the stroke.
#[test]
fn an_install_that_ends_on_the_workbench_leaves_the_models_net() {
    let scratch = Scratch::new("offered-restart-bench");
    let places = scratch.places();
    let mut app = app_over(places.clone());
    let id = restart(&mut app, &scratch);
    assert!(app.confirm.is_none(), "the restart asked with nothing unsaved");

    press(&mut app, centre_of_viewport());
    release(&mut app);
    wait_out_the_interval(&mut app);
    let net = app.net.written().expect("the session writes").to_path_buf();
    let written = std::fs::read(&net).expect("the interval wrote no net of the stroke");
    update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
    assert!(app.on_the_bench() && !app.unsaved, "the piece is not what is in hand");
    update(&mut app, Message::Update(UpdateMessage::Installed(id, Ok(2))));
    assert_eq!(app.confirm, Some(PendingAction::Restart(id)), "it did not ask about the model");
    update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));

    assert_file_holds(&net, &written, "the restart took the stroke's net away");
}

/// With nothing unsaved in the document, the restart closes as a quit
/// does, and takes the session's own net with it: here one of a sculpt that
/// was let go for a new one.
#[test]
fn a_restart_with_nothing_unsaved_takes_the_sessions_net_away() {
    let scratch = Scratch::new("offered-restart-clean");
    let places = scratch.places();
    let mut app = app_over(places.clone());
    press(&mut app, centre_of_viewport());
    release(&mut app);
    interval_and_pause_gone_by(&mut app);
    update(&mut app, Message::Wake);
    app.autosave.writer.settle_or_fail();
    app.hear_the_autosave();
    assert!(wrote_a_net(&app), "the session wrote no net: {}", app.status);
    update(&mut app, Message::Document(DocumentMessage::NewSculpt));
    update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
    assert!(!app.document_unsaved(), "the new sculpt is unsaved: {}", app.status);
    let id = restart(&mut app, &scratch);
    assert!(app.confirm.is_none(), "the restart asked with nothing unsaved");
    update(&mut app, Message::Update(UpdateMessage::Installed(id, Ok(2))));
    assert_eq!(nets_on_disk(&places), Vec::<String>::new(), "the restart left the net");
}

/// An install that refuses changes nothing of what is unsaved: off the
/// workbench, after the work let go, and after a save while it ran.
#[test]
fn an_install_that_refuses_changes_nothing_unsaved() {
    let scratch = Scratch::new("offered-restart-refused");
    let mut app = app_over(scratch.places());
    stroke_and_autosave(&mut app);
    let id = restart(&mut app, &scratch);
    assert!(app.document_unsaved(), "Discard marked the work saved");
    update(&mut app, Message::Update(UpdateMessage::Installed(id, Err("refused".to_string()))));
    assert!(app.unsaved, "the refusal marked the work saved");

    let id = restart(&mut app, &scratch);
    app.save_project(&scratch.join("mine.hani"));
    assert!(!app.unsaved, "the save failed: {}", app.status);
    update(&mut app, Message::Update(UpdateMessage::Installed(id, Err("refused".to_string()))));
    assert!(!app.unsaved, "the refusal marked a saved document unsaved");
}

/// The same on the workbench: the refusal leaves the person on it, the
/// piece clean, and the model's work unsaved, so leaving and quitting
/// asks.
#[test]
fn an_install_that_refuses_on_the_workbench_changes_nothing_unsaved() {
    let scratch = Scratch::new("offered-restart-refused-bench");
    let mut app = app_over(scratch.places());
    stroke_and_autosave(&mut app);
    let id = restart(&mut app, &scratch);
    update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
    update(&mut app, Message::Update(UpdateMessage::Installed(id, Err("refused".to_string()))));

    assert!(app.on_the_bench(), "the refusal threw the person off the workbench");
    assert!(!app.unsaved, "the refusal marked the piece unsaved");
    assert!(app.document_unsaved(), "the refusal marked the model's work saved");
    update(&mut app, Message::TitleBar(TitleBarMessage::CloseRequested(id)));
    assert!(app.confirm.is_some(), "a quit after the refusal did not ask");
}

/// Nine kills turn the autosave off at the tenth start, which says so. A
/// Discard frees a name, the autosave comes on there and says so, and the
/// next interval writes the session's net at it.
#[test]
fn after_nine_kills_a_discard_turns_the_autosave_on() {
    let scratch = Scratch::new("offered-nine-discard");
    let places = scratch.places();
    nine_sessions_killed(&places);

    let mut app = app_over(places.clone());
    assert_eq!(
        app.status,
        "autosave is off; an autosave from a previous session is in File > Recover"
    );
    assert_eq!(app.net.written(), None);
    let offered = app.net.read().expect("a net is offered").to_path_buf();
    let bytes = std::fs::read(&offered).expect("the net offered");
    update(&mut app, Message::Document(DocumentMessage::DiscardAutosave));

    assert_eq!(
        app.status,
        "discarded the autosave; autosave is on; an autosave from a previous session is in \
         File > Recover"
    );
    assert_eq!(app.net.written(), Some(offered.as_path()), "the autosave is not on at the name");
    assert!(
        std::fs::read(offered.with_file_name(DISCARDED)).ok() == Some(bytes),
        "the net discarded was not kept"
    );
    stroke_and_autosave(&mut app);
    assert!(reads(&offered), "the next interval wrote no net at the name freed");
}

/// The same by Recover: the autosave comes on at the recovered net's name,
/// which is the session's from then on, and the save that follows takes it
/// away; the next start writes there.
#[test]
fn after_nine_kills_a_recover_turns_the_autosave_on_and_the_save_takes_it_away() {
    let scratch = Scratch::new("offered-nine-recover");
    let places = scratch.places();
    nine_sessions_killed(&places);

    let mut app = app_over(places.clone());
    assert_eq!(app.net.written(), None);
    let recovered = app.net.read().expect("a net is offered").to_path_buf();
    update(&mut app, Message::Document(DocumentMessage::RecoverAutosave));
    assert_eq!(
        app.status,
        "recovered the autosave; save it somewhere; autosave is on; an autosave from a previous \
         session is in File > Recover"
    );
    assert_eq!(app.net.written(), Some(recovered.as_path()), "the net is not the session's");
    stroke_and_autosave(&mut app);
    assert!(reads(&recovered), "the next interval wrote no net at the recovered net's name");

    app.save_project(&scratch.join("mine.hani"));
    assert!(!app.unsaved, "the save failed: {}", app.status);
    assert!(!recovered.exists(), "the save left the net recovered");
    assert_eq!(nets_on_disk(&places).len(), NET_NAMES as usize - 1);
    drop(app);
    let next = app_over(places);
    assert_eq!(next.net.written(), Some(recovered.as_path()), "the next start is off");
}

/// Discard keeps the net under one name beside the nets, in place of the
/// one discarded before it: after two, the bytes of the one discarded
/// second are there, the first's are gone, and nothing else in the folder
/// changed.
#[test]
fn a_second_discard_replaces_the_first_and_changes_nothing_else() {
    let scratch = Scratch::new("offered-discard-twice");
    let places = scratch.places();
    let (older, older_bytes) = a_net_left_at(&places, NET);
    // One stroke, so that its bytes are not the older net's.
    let newer = older.with_file_name(net_name(2));
    let mut saver = app_with_unsaved_work();
    saver.net = Net::at(newer.clone());
    saver.write_autosave();
    drop(saver);
    assert!(std::fs::read(&newer).ok() != Some(older_bytes.clone()), "the two nets are one");
    written_at(&older, 1_000);
    written_at(&newer, 2_000);
    let mut expected = the_state_folder(&places);

    let mut app = app_over(places.clone());
    update(&mut app, Message::Document(DocumentMessage::DiscardAutosave));
    assert_eq!(
        app.status,
        "discarded the autosave; an autosave from a previous session is in File > Recover"
    );
    update(&mut app, Message::Document(DocumentMessage::DiscardAutosave));
    assert_eq!(app.status, "discarded the autosave");

    expected.remove(&net_name(2));
    let discarded_second = expected.remove(NET).expect("the older net");
    expected.insert(DISCARDED.to_string(), discarded_second);
    assert!(the_state_folder(&places) == expected, "the folder is not as two Discards leave it");
}

/// A file at the discarded net's name that is not known for one, as an
/// earlier build leaves it or a person, is left as it is, and Discard goes
/// through all the same, under one other name however often (issue 580).
#[test]
fn a_file_in_the_discarded_nets_way_is_left_and_discard_goes_through() {
    let scratch = Scratch::new("offered-discard-in-the-way");
    let places = scratch.places();
    let mut kept = Vec::new();
    for _ in 0..2 {
        let (net, bytes) = a_net_left_at(&places, NET);
        std::fs::write(net.with_file_name(DISCARDED), b"theirs").expect("write failed");
        let mut app = app_over(places.clone());
        update(&mut app, Message::Document(DocumentMessage::DiscardAutosave));
        assert_eq!(app.status, "discarded the autosave");
        assert!(!app.offers_a_net(), "it is offered still");
        kept = bytes;
    }
    let expected = [
        (DISCARDED.to_string(), b"theirs".to_vec()),
        ("autosave-discarded-2.hani".to_string(), kept),
    ];
    assert!(the_state_folder(&places) == expected.into(), "the folder is not as it should be");
}

/// The look again before Discard: a net that stopped reading since the
/// start is not the net that was offered, and is set aside as one refused,
/// not kept where the next Discard would replace it.
#[test]
fn a_net_that_stopped_reading_since_the_start_is_set_aside_by_discard() {
    let scratch = Scratch::new("offered-discard-look");
    let places = scratch.places();
    let (net, _) = a_net_left_at(&places, NET);
    let mut app = app_over(places.clone());
    assert_eq!(app.net.read(), Some(net.as_path()));
    std::fs::write(&net, b"not a project").expect("write failed");

    update(&mut app, Message::Document(DocumentMessage::DiscardAutosave));
    let aside = net.with_file_name("autosave-unreadable-1.hani");
    assert!(
        app.status.contains(&format!("kept as {}", crate::files::shown_path(&aside))),
        "{}",
        app.status
    );
    assert_eq!(std::fs::read(&aside).ok(), Some(b"not a project".to_vec()));
    assert!(!net.with_file_name(DISCARDED).exists(), "the refused net was kept as discarded");
}

/// A Recover that refuses settles again with this session's net as its
/// own: it is written there still and is never offered, though it reads.
#[test]
fn the_sessions_own_net_is_never_offered_when_settled_again() {
    let scratch = Scratch::new("offered-own");
    let folder = scratch.join("state");
    let name = |number: u32| folder.join(net_name(number));
    let reads_at = |path: &Path| {
        if path == name(1) || path == name(2) { Found::Reads } else { Found::Nothing }
    };
    let own = name(2);
    let settled = settle(&folder, Net::at(own.clone()), reads_at, |_, _| {
        Err(std::io::Error::other("refused"))
    });
    assert_eq!(settled.net.written(), Some(own.as_path()));
    assert_eq!(settled.net.standing(), &[name(1)], "the session's own net is offered");
}

/// Two nets that read, written at one time: the sooner name is offered
/// first.
#[test]
fn of_two_nets_written_at_one_time_the_sooner_name_is_offered_first() {
    let scratch = Scratch::new("offered-tie");
    let places = scratch.places();
    let (first, bytes) = a_net_left_at(&places, NET);
    let second = first.with_file_name(net_name(2));
    std::fs::write(&second, &bytes).expect("write failed");
    written_at(&first, 1_000);
    written_at(&second, 1_000);
    let app = app_over(places);
    assert_eq!(app.net.standing(), &[first, second]);
}
