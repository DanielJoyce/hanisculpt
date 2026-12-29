// SPDX-License-Identifier: AGPL-3.0-only

//! What opening is held to, by the roads a person takes (issue 757). What
//! the machine can spare is a number each test names; none reads the machine
//! it runs on. The files are small ones that would come to gigabytes
//! (`hani_core::testing::project_that_comes_to`), and are refused before a
//! gigabyte is asked for.

use super::*;
use crate::app::models::{self, Fineness};
use crate::app::net::Net;
use crate::app::test_support::*;
use crate::message::{ConfirmChoice, Message};
use crate::paths::Places;
use hani_core::testing::{Scratch, assert_file_holds, project_that_comes_to};
use std::path::{Path, PathBuf};

const GIB: u64 = 1 << 30;

/// A file that comes to a little over 1.5 GiB, said as 1.6 GB, under the 6 GiB
/// a ceiling starts at.
fn a_large_project() -> Vec<u8> {
    project_that_comes_to(GIB + GIB / 2)
}

/// `bytes` as a file a person chose, in `folder`.
fn chosen(folder: &Path, bytes: &[u8]) -> PathBuf {
    let path = folder.join("large.hani");
    std::fs::write(&path, bytes).expect("write failed");
    path
}

/// The limit is the ceiling, or what can be spared where that is less, and
/// never under 1 GiB. Nothing said, and nought, are not known. A limit that
/// is what can be spared keeps the machine's own number for the words.
#[test]
fn a_read_is_held_to_the_ceiling_and_to_what_can_be_spared() {
    let now = |ceiling, spare| ReadRoom { ceiling, spare }.now();
    assert_eq!(now(6 * GIB, || None), (6 * GIB, None));
    assert_eq!(now(6 * GIB, || Some(0)), (6 * GIB, None));
    assert_eq!(now(6 * GIB, || Some(2 * GIB)), (2 * GIB, Some(2 * GIB)));
    assert_eq!(now(6 * GIB, || Some(1)), (GIB, Some(1)));
    assert_eq!(now(6 * GIB, || Some(6 * GIB)), (6 * GIB, None));
    assert_eq!(now(6 * GIB, || Some(u64::MAX)), (6 * GIB, None));
    // At the least ceiling there is nothing for the machine's answer to
    // lower.
    assert_eq!(now(GIB, || Some(1)), (GIB, None));
}

/// A file past what the machine can spare and under the ceiling is refused
/// by Open with both numbers and no word of the ceiling, and the sculpt in
/// hand, its name and its unsaved mark are as they were.
#[test]
fn a_file_the_machine_cannot_spare_the_memory_for_is_refused_by_open() {
    let folder = Scratch::new("spare-open");
    let path = chosen(&folder, &a_large_project());
    let mut app = app_with_unsaved_work();
    let work = digest(&app);
    with_spare(&mut app, || Some(GIB + GIB / 4));

    update(&mut app, Message::OpenRequested);
    update(&mut app, Message::ConfirmAnswered(ConfirmChoice::Discard));
    update(&mut app, Message::OpenChosen(Some(path.clone())));
    assert_eq!(
        app.status,
        format!(
            "could not read {}: with its paint layers it comes to 1.6 GB or more, and this \
             computer has 1.2 GB of memory to spare; close other programs and open it again",
            crate::files::shown_path(&path)
        )
    );
    assert!(!app.status.contains("ceiling"), "{}", app.status);
    assert_eq!(digest(&app), work, "the sculpt in hand was let go");
    assert!(app.project_path.is_none() && app.marked_unsaved(), "the work was marked saved");
}

/// The other bound: where the ceiling is the less, a file past it is refused
/// in the ceiling's words, whatever can be spared. So is a file saved under
/// a ceiling since lowered, which is what a file written on another machine
/// is.
#[test]
fn a_file_past_the_ceiling_is_refused_in_the_ceilings_words() {
    let folder = Scratch::new("spare-ceiling");
    let path = chosen(&folder, &a_large_project());
    let says: [Spare; 4] = [|| None, || Some(0), || Some(GIB), || Some(64 * GIB)];
    for spare in says {
        let mut app = app();
        with_ceiling(&mut app, GIB);
        with_spare(&mut app, spare);
        update(&mut app, Message::OpenChosen(Some(path.clone())));
        assert!(
            app.status.starts_with("could not read ")
                && app.status.ends_with("or raise the memory ceiling in Preferences"),
            "with {:?} to spare: {}",
            spare(),
            app.status
        );
    }
}

/// A sculpt under 1 GiB opens on a machine that can spare next to nothing.
#[test]
fn an_everyday_sculpt_opens_whatever_the_machine_can_spare() {
    let folder = Scratch::new("spare-small");
    let path = folder.join("small.hani");
    let mut writer = with_ball(10.0);
    update(&mut writer, Message::SaveChosen(Some(path.clone())));
    let _ = writer.settle_saves();

    let mut app = app();
    with_spare(&mut app, || Some(1));
    update(&mut app, Message::OpenChosen(Some(path.clone())));
    assert_eq!(app.project_path.as_ref(), Some(&path), "the open said: {}", app.status);
    assert_eq!(digest(&app), digest(&writer));
}

/// The names in a state folder that hold a crash net or one set aside.
fn nets_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("the state folder")
        .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("autosave") && name.ends_with(".hani"))
        .collect();
    names.sort();
    names
}

/// Issue 757, point 10. A crash net there is no memory for, by either bound,
/// is not a damaged one: Recover leaves it at its name with its bytes, sets
/// nothing aside, and says that it is offered still. The work in hand is
/// kept, and its autosave goes elsewhere. And the next start offers the net
/// again, which opens it once there is room.
#[test]
fn a_crash_net_there_is_no_memory_for_is_kept_and_offered_again() {
    let bounds: [(u64, Spare, &str); 2] = [
        (6 * GIB, || Some(1), "of memory to spare; close other programs and open it again"),
        (GIB, || None, "or raise the memory ceiling in Preferences"),
    ];
    for (ceiling, spare, words) in bounds {
        let scratch = Scratch::new("spare-net");
        let places = Places::under(&scratch);
        let net = places.state_file("autosave.hani").expect("a state folder");
        let state = net.parent().expect("a folder").to_path_buf();
        std::fs::create_dir_all(&state).expect("the state folder");
        let bytes = a_large_project();
        std::fs::write(&net, &bytes).expect("write failed");

        let mut app = app_over(places.clone());
        with_ceiling(&mut app, ceiling);
        with_spare(&mut app, spare);
        press(&mut app, centre_of_viewport());
        release(&mut app);
        assert!(app.unsaved, "the stroke made nothing to lose");
        let work = digest(&app);

        // Twice: a refusal does not use the offer up.
        for time in 1..=2 {
            update(&mut app, Message::RecoverAutosave);
            if app.confirm.is_some() {
                update(&mut app, Message::ConfirmAnswered(ConfirmChoice::Discard));
            }
            assert!(
                app.status.starts_with("could not read ")
                    && app.status.contains(words)
                    && app
                        .status
                        .ends_with("; an autosave from a previous session is in File > Recover"),
                "time {time}: the refusal said: {}",
                app.status
            );
            assert_file_holds(&net, &bytes, "the net was changed");
            assert_eq!(nets_in(&state), ["autosave.hani"], "the net was set aside");
            assert_eq!(app.net.read(), Some(net.as_path()), "the net is not offered any more");
            assert_eq!(digest(&app), work, "the work in hand was let go");
            assert!(app.marked_unsaved(), "the work in hand was marked saved");
        }

        app.write_autosave();
        assert_file_holds(&net, &bytes, "the autosave was written over the net");
        assert!(state.join("autosave-2.hani").exists(), "the autosave went nowhere");

        let again = app_over(places);
        assert!(again.net.read().is_some(), "the next start offered nothing");
        assert_file_holds(&net, &bytes, "the next start changed the net");
    }
}

/// The end of the same story: the net refused under a ceiling too low for it
/// is recovered, whole, by the same session once there is room.
#[test]
fn a_crash_net_refused_for_memory_is_recovered_when_there_is_room() {
    let scratch = Scratch::new("spare-net-later");
    let places = Places::under(&scratch);
    let net = places.state_file("autosave.hani").expect("a state folder");
    let mut saver = app_with_unsaved_work();
    saver.net = Net::at(net);
    saver.write_autosave();
    assert!(wrote_a_net(&saver), "the crash net was not written");
    let (work, charge) = (digest(&saver), charged(&saver));
    // A copy that runs still has its net to itself (issue 569).
    drop(saver);

    let mut app = app_over(places);
    let enough = app.ceiling;
    with_ceiling(&mut app, charge - 1);
    update(&mut app, Message::RecoverAutosave);
    assert!(
        app.status.starts_with("could not read "),
        "read under too low a ceiling: {}",
        app.status
    );
    assert_ne!(digest(&app), work);

    with_ceiling(&mut app, enough);
    update(&mut app, Message::RecoverAutosave);
    assert_eq!(digest(&app), work, "not recovered: {}", app.status);
    assert!(app.marked_unsaved(), "recovered work is in no file");
}

/// A model of the library kept as a project is held to the same: taken in
/// from a file, it is refused with the machine's number and nothing is kept.
#[test]
fn a_model_the_machine_cannot_spare_the_memory_for_is_refused() {
    let room = ReadRoom { ceiling: 6 * GIB, spare: || Some(GIB + GIB / 4) };
    let why = models::keep_file("Large thing.hani", &a_large_project(), room)
        .expect_err("a model past what can be spared was read");
    assert!(why.starts_with("Large thing.hani: with its paint layers it comes to 1.6 GB"), "{why}");
    assert!(why.contains("this computer has 1.2 GB of memory to spare"), "{why}");
    let name = crate::app::maps::MapName::new("Large thing").expect("a name");
    assert!(models::ready(name, Fineness::Preview, ROOMY).is_err(), "it was kept");
}
