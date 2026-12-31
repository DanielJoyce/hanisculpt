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
use crate::app::{ConfirmChoice, DocumentMessage, SaveMessage};
use crate::message::Message;
use crate::paths::Places;
use hani_core::testing::{Scratch, assert_file_holds, project_that_comes_to};
use std::path::{Path, PathBuf};

const GIB: u64 = 1 << 30;

/// A file that comes to a little over 1.5 GiB, said as 1.6 GB, under the 6 GiB
/// a ceiling starts at.
fn a_large_project() -> Vec<u8> {
    project_that_comes_to(GIB + GIB / 2)
}

/// Room under `ceiling` on a machine that says what it can spare and not what
/// it has in all.
fn room(ceiling: u64, spare: Spare) -> ReadRoom {
    ReadRoom { ceiling, machine: Machine { spare, ..Machine::SILENT }, at_least: 0 }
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
    let now = |ceiling, spare| room(ceiling, spare).now();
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

/// What is known to be free counts where the machine says less, or nothing, and
/// where it says more that does. The ceiling holds over either.
#[test]
fn a_read_is_held_to_no_less_than_what_is_known_to_be_free() {
    let now = |spare, at_least| room(6 * GIB, spare).with_at_least(at_least).now();
    assert_eq!(now(|| Some(2 * GIB), 3 * GIB), (3 * GIB, Some(3 * GIB)));
    assert_eq!(now(|| Some(4 * GIB), 3 * GIB), (4 * GIB, Some(4 * GIB)));
    assert_eq!(now(|| None, 3 * GIB), (3 * GIB, Some(3 * GIB)));
    assert_eq!(now(|| Some(2 * GIB), u64::MAX), (6 * GIB, None));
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

    update(&mut app, Message::Document(DocumentMessage::OpenRequested));
    update(&mut app, Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)));
    update(&mut app, Message::Document(DocumentMessage::OpenChosen(Some(path.clone()))));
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

/// Before Open refuses a file for what the machine has left, what is kept only
/// to save its making is let go and the machine asked again: here it has more
/// then, though not enough, and the words say what it had the second time. A
/// file past the ceiling is refused at once, and nothing is let go for it.
#[test]
fn what_is_kept_is_let_go_before_a_file_is_refused_for_want_of_memory() {
    use crate::app::maps;
    let folder = Scratch::new("spare-kept");
    let path = chosen(&folder, &a_large_project());
    let kept = || maps::most_weight_and_made().1;
    let horn = maps::MapOf::BuiltIn(hani_core::solid::BuiltInMap::Horn);
    maps::relief(horn).expect("a shape");
    let mut app = app();

    with_ceiling(&mut app, GIB);
    update(&mut app, Message::Document(DocumentMessage::OpenChosen(Some(path.clone()))));
    assert!(app.status.ends_with("the memory ceiling in Preferences"), "{}", app.status);
    assert!(kept() > 0, "let go for a file that would not open for it");

    with_ceiling(&mut app, 6 * GIB);
    with_spare(&mut app, || {
        let kept = maps::most_weight_and_made().1;
        Some(if kept > 0 { GIB + GIB / 4 } else { GIB + GIB * 3 / 8 })
    });
    update(&mut app, Message::Document(DocumentMessage::OpenChosen(Some(path))));
    assert!(app.status.contains("has 1.3 GB of memory to spare"), "{}", app.status);
    assert_eq!(kept(), 0);
}

/// In a browser a page's memory never shrinks, so the machine says the same
/// after as before, and what came free is counted with what there was: here
/// 1.29 GiB, and 1.3 with the shape of a map. While the map is in hand it did
/// not come free, and is not.
#[test]
fn what_came_free_counts_where_the_machines_answer_does_not_move() {
    use crate::app::maps;
    let folder = Scratch::new("spare-constant");
    let path = chosen(&folder, &a_large_project());
    let mut app = app();
    with_ceiling(&mut app, 6 * GIB);
    with_spare(&mut app, || Some(GIB + GIB * 3 / 10 - (1 << 16)));
    let horn = || maps::relief(maps::MapOf::BuiltIn(hani_core::solid::BuiltInMap::Horn));
    let in_hand = horn().expect("a shape");
    assert!(in_hand.held_bytes() > 1 << 16);
    update(&mut app, Message::Document(DocumentMessage::OpenChosen(Some(path.clone()))));
    assert!(app.status.contains("has 1.2 GB of memory to spare"), "{}", app.status);
    drop(in_hand);
    drop(horn().expect("a shape"));
    update(&mut app, Message::Document(DocumentMessage::OpenChosen(Some(path))));
    assert!(app.status.contains("has 1.3 GB of memory to spare"), "{}", app.status);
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
        update(&mut app, Message::Document(DocumentMessage::OpenChosen(Some(path.clone()))));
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
    update(&mut writer, Message::Save(SaveMessage::Chosen(Some(path.clone()))));
    let _ = writer.settle_saves();

    let mut app = app();
    with_spare(&mut app, || Some(1));
    update(&mut app, Message::Document(DocumentMessage::OpenChosen(Some(path.clone()))));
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
            update(&mut app, Message::Document(DocumentMessage::RecoverAutosave));
            if app.confirm.is_some() {
                update(
                    &mut app,
                    Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)),
                );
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
    update(&mut app, Message::Document(DocumentMessage::RecoverAutosave));
    assert!(
        app.status.starts_with("could not read "),
        "read under too low a ceiling: {}",
        app.status
    );
    assert_ne!(digest(&app), work);

    with_ceiling(&mut app, enough);
    update(&mut app, Message::Document(DocumentMessage::RecoverAutosave));
    assert_eq!(digest(&app), work, "not recovered: {}", app.status);
    assert!(app.marked_unsaved(), "recovered work is in no file");
}

/// A model of the library kept as a project is held to the same: taken in
/// from a file, it is refused with the machine's number and nothing is kept.
#[test]
fn a_model_the_machine_cannot_spare_the_memory_for_is_refused() {
    let room = room(6 * GIB, || Some(GIB + GIB / 4));
    let why = models::keep_file("Large thing.hani", &a_large_project(), room)
        .expect_err("a model past what can be spared was read");
    assert!(why.starts_with("Large thing.hani: with its paint layers it comes to 1.6 GB"), "{why}");
    assert!(why.contains("this computer has 1.2 GB of memory to spare"), "{why}");
    let name = crate::app::maps::MapName::new("Large thing").expect("a name");
    assert!(models::ready(name, Fineness::Preview, ROOMY).is_err(), "it was kept");
}

/// What the words say to do is what would help (issue 824): nothing for a file
/// of more than the whole machine has, by what was read of it or by the size
/// of the file itself; and to put the sculpt in hand away where that holds
/// half of what is taken or more.
#[test]
fn the_words_say_what_would_help() {
    let bytes = a_large_project();
    let refused = |total: Spare, length: u64| {
        let machine = Machine { spare: || Some(GIB + GIB / 4), total };
        let room = ReadRoom { ceiling: 6 * GIB, machine, at_least: 0 };
        let refused = room.read(&mut &bytes[..], Some(length)).err().expect("it was read");
        assert!(refused.for_want_of_memory());
        refused
    };
    let length = bytes.len() as u64;
    let others = "this computer has 1.2 GB of memory to spare; close other programs and open it \
                  again";
    let sculpt = "this computer has 1.2 GB of memory to spare; save the sculpt in hand, start a \
                  new one and open it again";
    let in_all = "with its paint layers it comes to 1.6 GB or more, and this computer has 1.5 GB of \
                  memory in all";
    // Three quarters of a gibibyte is taken of two.
    let two: Spare = || Some(2 * GIB);
    for (total, in_hand, words) in [
        (two, 0, others),
        (two, GIB / 4, others),
        (two, GIB / 2, sculpt),
        (|| None, GIB, others),
        (|| Some(GIB + GIB / 2), GIB, in_all),
    ] {
        let said = refused(total, length).words_beside(in_hand);
        assert!(said.ends_with(words), "{:?} in all, {in_hand} in hand: {said}", total());
    }
    let said = refused(two, 3 * GIB).words();
    assert_eq!(said, "it comes to 3.0 GB or more, and this computer has 2.0 GB of memory in all");
}

/// Open says so of the sculpt in hand.
#[test]
fn open_says_when_the_sculpt_in_hand_has_the_memory() {
    const IN_ALL: u64 = GIB + GIB / 2 + (16 << 20);
    let folder = Scratch::new("spare-in-hand");
    let path = chosen(&folder, &a_large_project());
    let mut app = app();
    assert!(charged(&app) > 8 << 20, "the fixture needs a sculpt of half of what is taken");
    app.machine = Machine { spare: || Some(GIB + GIB / 2), total: || Some(IN_ALL) };
    update(&mut app, Message::Document(DocumentMessage::OpenChosen(Some(path))));
    let sculpt = "; save the sculpt in hand, start a new one and open it again";
    assert!(app.status.ends_with(sculpt), "{}", app.status);
}

/// Recover passes over a net there is no memory for and comes to the next,
/// and neither is changed or taken from its name (issue 824).
#[test]
fn recover_passes_over_a_net_that_is_too_large_to_the_next() {
    let scratch = Scratch::new("spare-net-next");
    let places = Places::under(&scratch);
    let large = places.state_file("autosave.hani").expect("a state folder");
    let small = large.with_file_name("autosave-2.hani");
    let mut saver = app_with_unsaved_work();
    saver.net = Net::at(small.clone());
    saver.write_autosave();
    let work = digest(&saver);
    drop(saver);
    let bytes = a_large_project();
    std::fs::write(&large, &bytes).expect("write failed");
    // The large one is offered first.
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000);
    std::fs::File::options().write(true).open(&small).unwrap().set_modified(at).unwrap();
    let kept = std::fs::read(&small).expect("the small net");

    let mut app = app_over(places);
    with_spare(&mut app, || Some(1));
    assert_eq!(app.net.standing(), [large.clone(), small.clone()]);
    update(&mut app, Message::Document(DocumentMessage::RecoverAutosave));
    let next = format!("; {} is next in File > Recover", crate::files::shown_path(&small));
    assert!(app.status.starts_with("could not read "), "{}", app.status);
    assert!(app.status.ends_with(&next), "{}", app.status);
    assert_eq!(app.net.standing(), [small.clone(), large.clone()]);
    assert_file_holds(&small, &kept, "the next net");

    update(&mut app, Message::Document(DocumentMessage::RecoverAutosave));
    assert_eq!(digest(&app), work, "the next was not recovered: {}", app.status);
    assert_eq!(
        app.net.standing(),
        std::slice::from_ref(&large),
        "the large one is not offered still"
    );
    assert_file_holds(&large, &bytes, "the large net");
}

/// A picture made without its model for want of memory has it once there is
/// room, and until then the file is not read at every drawing (issue 824).
#[test]
fn a_picture_made_without_its_model_is_made_again_once_there_is_room() {
    let mut bytes = Vec::new();
    let mut volume = hani_core::Volume::new(0.5);
    volume.seed_sphere(glam::Vec3::ZERO, 9.0);
    let doc = Document::from_volume(volume);
    hani_core::project::write(&mut bytes, &doc, &ProjectState::default()).expect("a project");
    let name = models::keep_file("Pictured late.hani", &bytes, ROOMY).expect("a model");
    models::forget_made();
    let mut preset = crate::app::presets::core()
        .iter()
        .find(|preset| preset.add.is_some())
        .expect("a brush that sets something down")
        .clone();
    preset.name = "Pictured late".to_string();
    preset.models = vec![models::Model::Kept(name)];
    let setup = preset.add.as_mut().expect("just found");
    setup.what = crate::app::adding::Kind::Model(name);

    let charge = hani_core::project::charged(&doc);
    let tiles = crate::app::swatch::Tiles::default();
    let picture = |ceiling| tiles.shown(&preset, &ReadRoom::under(ceiling).into(), 24).handle.id();
    let without = picture(charge / 2);
    assert_eq!(picture(charge / 2), without, "a picture was made again with no more room");
    assert_eq!(picture(charge / 2 + charge / 20), without, "a little more room is not a reason");
    // Nor for another brush that sets the same model down.
    let again = models::ready_to_picture(name, &ReadRoom::under(charge / 2 + charge / 20).into());
    assert_eq!(again.err(), Some(models::Without::Room(charge / 2)), "the file was read again");
    let with = picture(charge * 2);
    assert_ne!(with, without, "the picture is without its model still");
    assert_eq!(picture(charge * 2), with, "a whole picture was made again");
    assert_eq!(picture(charge / 2), with, "a whole picture was let go");
}

/// The sculpt a restart opens again, refused while the old window still has
/// the memory, comes back once there is room; it is not read again before
/// that, is given up in the end, and is let be once there is work to lose or
/// another document (issue 823).
#[test]
fn a_sculpt_opened_again_waits_for_the_memory() {
    use std::time::Duration;
    let folder = Scratch::new("spare-resume");
    let path = chosen(&folder, &a_large_project());
    let begun = web_time::Instant::now();
    let at = |seconds| begun + Duration::from_secs(seconds);
    let refused = || {
        let mut app = app();
        // Its pictures have a deadline of their own.
        app.thumbnails = false;
        with_spare(&mut app, || Some(GIB + GIB / 4));
        app.resume(path.clone(), begun);
        assert_eq!(app.resume_due(), Some(at(1)), "not to be tried again: {}", app.status);
        assert_eq!(app.next_due_at(begun), Some(at(1)), "nothing wakes the window for it");
        app
    };

    let mut app = refused();
    app.status = crate::app::status::Status::told("untouched");
    app.go_on_with_the_resume(begun + Duration::from_millis(500));
    assert_eq!(app.resume_due(), Some(at(1)), "tried before its time");
    app.go_on_with_the_resume(at(1));
    assert_eq!((app.status.words(), app.resume_due()), ("untouched", Some(at(2))));
    with_spare(&mut app, || Some(64 * GIB));
    app.go_on_with_the_resume(at(2));
    assert_eq!(app.project_path.as_ref(), Some(&path), "it did not open: {}", app.status);
    assert_eq!(app.resume_due(), None);

    // Given up after the last try.
    let mut app = refused();
    let mut tries = 0;
    while let Some(due) = app.resume_due() {
        app.go_on_with_the_resume(due);
        tries += 1;
    }
    assert_eq!((tries, app.project_path.is_none()), (10, true));

    // Let be: work saved in a file of its own, a stroke, and another document.
    let mut app = refused();
    let mine = folder.join("mine.hani");
    press(&mut app, centre_of_viewport());
    release(&mut app);
    update(&mut app, Message::Save(SaveMessage::Chosen(Some(mine.clone()))));
    let _ = app.settle_saves();
    assert!(!app.document_unsaved(), "the fixture did not save: {}", app.status);
    with_spare(&mut app, || Some(64 * GIB));
    app.go_on_with_the_resume(at(1));
    assert_eq!(app.project_path, Some(mine), "a sculpt just saved was taken away");
    assert_eq!(app.resume_due(), None);
    let mut app = refused();
    press(&mut app, centre_of_viewport());
    release(&mut app);
    let work = digest(&app);
    with_spare(&mut app, || Some(64 * GIB));
    app.go_on_with_the_resume(at(1));
    assert_eq!((digest(&app), app.resume_due()), (work, None), "work was taken away");
    let mut app = refused();
    update(&mut app, Message::Document(DocumentMessage::NewSculpt));
    with_spare(&mut app, || Some(64 * GIB));
    app.go_on_with_the_resume(at(1));
    assert!(app.project_path.is_none() && app.resume_due().is_none(), "New was undone");
}
