// SPDX-License-Identifier: AGPL-3.0-only

//! The racks' files, by the application's messages, in a folder of each
//! test's own (`Places::of_this_test`). Issue 423: saving the racks took
//! away every rack file it had not read, a file that did not read among
//! them, and wrote every rack at every change.

use std::path::PathBuf;

use super::*;
use crate::paths::Places;

fn rack(app: &mut Hani, message: RackMessage) {
    drop(app.update(Message::Rack(message)));
}

/// This test's racks folder, made.
fn folder() -> PathBuf {
    let folder = Places::of_this_test().data_file(DIRECTORY).expect("a data folder");
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Put a file in the racks folder, as another window or the user's hand
/// would.
fn plant(file: &str, text: &str) {
    std::fs::write(folder().join(file), text).unwrap();
}

/// What a file in the racks folder holds, if it is there.
fn read(file: &str) -> Option<String> {
    std::fs::read_to_string(folder().join(file)).ok()
}

/// The rack files in the folder, by name.
fn files() -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(folder())
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .collect();
    files.sort();
    files
}

/// An empty rack's text.
fn empty(name: &str) -> String {
    Rack { name: name.to_string(), paints: Vec::new(), file: None, owes: None }.to_text()
}

/// The names of the racks, as listed.
fn names(app: &Hani) -> Vec<String> {
    app.painting.rack.racks.iter().map(|rack| rack.name.clone()).collect()
}

/// A paint of the index to put on a rack.
fn black() -> usize {
    paint_index::index()
        .iter()
        .position(|paint| paint.brand == "Vallejo" && paint.name == "Black")
        .expect("in the index")
}

/// Folders where `files::write_replacing` on this thread would write
/// `file` first, so that its write fails; taken away when dropped.
fn in_the_way(file: &str) -> crate::files::InTheWay {
    crate::files::InTheWay::of(&folder().join(file))
}

/// A rack file that does not read as a rack is left as it is, whatever is
/// done to the others, and is said once on the status line, by its name.
/// One cut short reads as what it holds, and is not written unless it is
/// changed.
#[test]
fn a_rack_file_that_does_not_read_is_left_and_said() {
    let broken = "paint = base\t000000\tX\tY\n";
    let short = "name = Half\npaint = paint\t80";
    plant("Broken.rack", broken);
    plant("Half.rack", short);
    plant("Mine.rack", &empty("Mine"));
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    assert_eq!(app.status, "the rack file Broken.rack could not be read");
    assert_eq!(names(&app), ["Half", "Mine"]);
    rack(&mut app, RackMessage::Chosen(1));
    rack(&mut app, RackMessage::Added(black()));
    assert_ne!(app.status, "the rack file Broken.rack could not be read");
    rack(&mut app, RackMessage::Renamed("Mine too".to_string()));
    rack(&mut app, RackMessage::New);
    rack(&mut app, RackMessage::Deleted);
    assert_eq!(read("Broken.rack").as_deref(), Some(broken), "a file that did not read changed");
    assert_eq!(read("Half.rack").as_deref(), Some(short), "a rack not changed was written");
    assert_eq!(files(), ["Broken.rack", "Half.rack", "Mine too.rack"]);
}

/// Two files that do not read are counted, not named.
#[test]
fn files_that_do_not_read_are_counted() {
    plant("One.rack", "");
    plant("Two.rack", "# nothing\n");
    let app = Hani::with_tablet(crate::tablet::Tablet::inert());
    assert_eq!(app.status, "2 rack files could not be read");
}

/// A rack another window made after this one read the folder is still
/// there after this one changes, makes, renames and deletes its own; and
/// a rack made here does not take its file or its name.
#[test]
fn a_rack_made_by_another_window_survives() {
    plant("Mine.rack", &empty("Mine"));
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    plant("Other.rack", &empty("Other"));
    plant("Rack.rack", &empty("Rack"));
    rack(&mut app, RackMessage::Added(black()));
    rack(&mut app, RackMessage::New);
    assert_eq!(app.painting.rack.rack().name, "Rack 2", "a new rack took the other's name");
    rack(&mut app, RackMessage::Renamed("Other".to_string()));
    rack(&mut app, RackMessage::Duplicated);
    rack(&mut app, RackMessage::Deleted);
    assert_eq!(read("Other.rack"), Some(empty("Other")), "another window's rack was written");
    assert_eq!(read("Rack.rack"), Some(empty("Rack")), "another window's rack was written");
    assert_eq!(files(), ["Mine.rack", "Other 2.rack", "Other.rack", "Rack.rack"]);
}

/// A rack deleted takes away the file it owns, not the one its name
/// gives: renamed to the name of another window's rack, it is kept in a
/// file of its own, and deleting it leaves the other's.
#[test]
fn a_rack_deleted_takes_away_its_own_file_and_not_its_names() {
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    plant("Other.rack", &empty("Other"));
    rack(&mut app, RackMessage::New);
    rack(&mut app, RackMessage::Renamed("Other".to_string()));
    assert_eq!(files(), ["Other 2.rack", "Other.rack"]);
    rack(&mut app, RackMessage::Deleted);
    // The starter, in hand after it, is kept in its place.
    assert_eq!(files(), ["Other.rack", "Starter.rack"], "deleted by its name and not its file");
    assert_eq!(read("Other.rack"), Some(empty("Other")));
}

/// A rename onto a name another rack has is refused, and the rack is left
/// as it was, in memory as on disk: the next change writes it under its
/// own name, and the next session has it, and has it in hand. The field
/// shows what was typed until it is a name; a blank is refused the same.
#[test]
fn a_rename_onto_another_racks_name_leaves_the_rack_as_it_was() {
    plant("Ink.rack", &empty("Ink"));
    plant("Inks.rack", &empty("Inks"));
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    rack(&mut app, RackMessage::Chosen(1));
    rack(&mut app, RackMessage::Renamed("Ink".to_string()));
    assert_eq!(app.status, "another rack is called Ink");
    assert_eq!(names(&app), ["Ink", "Inks"], "a refused name was taken");
    assert_eq!(app.painting.rack.name_field(), "Ink");
    rack(&mut app, RackMessage::Added(black()));
    assert!(read("Inks.rack").is_some_and(|text| text.contains("\nname = Inks\n")));
    assert_eq!(read("Ink.rack"), Some(empty("Ink")));
    let again = Hani::with_tablet(crate::tablet::Tablet::inert());
    assert_eq!(names(&again), ["Ink", "Inks"]);
    assert_eq!(again.painting.rack.rack().name, "Inks");
    assert_eq!(again.painting.rack.rack().paints.len(), 1);

    rack(&mut app, RackMessage::Renamed(String::new()));
    assert_eq!(names(&app), ["Ink", "Inks"], "a blank name was taken");
    assert_eq!(app.painting.rack.name_field(), "");
    rack(&mut app, RackMessage::Renamed("Inkwell".to_string()));
    assert_eq!(names(&app), ["Ink", "Inkwell"]);
    assert_eq!(app.painting.rack.name_field(), "Inkwell");
    rack(&mut app, RackMessage::Renamed(String::new()));
    rack(&mut app, RackMessage::Chosen(0));
    assert_eq!(app.painting.rack.name_field(), "Ink", "what was typed outlived the rack");
    assert_eq!(files(), ["Ink.rack", "Inkwell.rack"]);
}

/// Two names that come to one file name are two files, and both come
/// back.
#[test]
fn two_names_that_come_to_one_file_name_are_two_files() {
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    for name in ["a/b", "a_b"] {
        rack(&mut app, RackMessage::New);
        rack(&mut app, RackMessage::Renamed(name.to_string()));
        rack(&mut app, RackMessage::Added(black()));
    }
    assert_eq!(files(), ["a_b 2.rack", "a_b.rack"]);
    let again = Hani::with_tablet(crate::tablet::Tablet::inert());
    assert_eq!(names(&again), ["a/b", "a_b"]);
    // And two in another case, which macOS and Windows take for one file.
    let mut app = again;
    rack(&mut app, RackMessage::New);
    rack(&mut app, RackMessage::Renamed("A_B".to_string()));
    assert_eq!(files(), ["A_B 3.rack", "a_b 2.rack", "a_b.rack"]);
}

/// Two files that hold racks of one name are both listed, the second
/// under a free name, and each is written to its own file.
#[test]
fn two_files_of_one_name_are_two_racks() {
    plant("Inks.rack", &empty("Inks"));
    plant("Inks again.rack", &empty("Inks"));
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    assert_eq!(names(&app), ["Inks", "Inks 2"]);
    rack(&mut app, RackMessage::Chosen(1));
    rack(&mut app, RackMessage::Added(black()));
    // The one whose file its name gives keeps the name.
    assert_eq!(read("Inks.rack"), Some(empty("Inks")));
    assert!(read("Inks again.rack").is_some_and(|text| text.contains("name = Inks 2\n")));
}

/// Choosing a rack writes which is in hand, and no rack's file; the next
/// session has it in hand.
#[test]
fn choosing_a_rack_writes_only_which_is_in_hand() {
    let by_hand = "# kept by hand\nname = Bones\n\n\n";
    plant("Bones.rack", by_hand);
    plant("Skin.rack", &empty("Skin"));
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    rack(&mut app, RackMessage::Chosen(1));
    rack(&mut app, RackMessage::Chosen(0));
    rack(&mut app, RackMessage::Chosen(1));
    assert_eq!(read("Bones.rack").as_deref(), Some(by_hand), "choosing wrote a rack");
    assert_eq!(read("Skin.rack"), Some(empty("Skin")));
    let again = Hani::with_tablet(crate::tablet::Tablet::inert());
    assert_eq!(again.painting.rack.rack().name, "Skin");
}

/// A rename writes the rack's new file before it takes the old one away:
/// when the new one cannot be written, the old one is there, whole, and
/// the status line says so. Once it can, there is one file, the new one.
#[test]
fn a_rename_writes_the_new_file_before_it_takes_the_old_away() {
    plant("Inks.rack", &empty("Inks"));
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    let blocked = in_the_way("Skin.rack");
    rack(&mut app, RackMessage::Renamed("Skin".to_string()));
    assert!(app.status.starts_with("the racks not kept: Skin.rack: "), "said {:?}", app.status);
    assert_eq!(read("Inks.rack"), Some(empty("Inks")), "the old file went first");
    drop(blocked);
    rack(&mut app, RackMessage::Renamed("Skin".to_string()));
    assert_eq!(files(), ["Skin.rack"]);
    assert_eq!(read("Skin.rack"), Some(empty("Skin")));
}

/// The rack in hand is the one in hand at the next start by the name it was
/// given last, and one in hand that is gone is the first.
#[test]
fn a_rack_renamed_is_still_in_hand_at_the_next_start() {
    plant("Bones.rack", &empty("Bones"));
    plant("Skin.rack", &empty("Skin"));
    let next_start = || Hani::with_tablet(crate::tablet::Tablet::inert());
    let mut app = next_start();
    rack(&mut app, RackMessage::Chosen(1));
    for typed in ["Ski", "Skin #", "Skin #2"] {
        rack(&mut app, RackMessage::Renamed(typed.to_string()));
        // Not written at each letter: once the name has been still.
        assert!(app.settings.owes(), "{typed} was written as it was typed");
    }
    drop(app.flush_settings());
    assert_eq!(next_start().painting.rack.rack().name, "Skin #2");
    let its_file = app.painting.rack.rack().file.clone().expect("it has a file");
    std::fs::remove_file(folder().join(its_file)).unwrap();
    assert_eq!(next_start().painting.rack.rack().name, "Bones");
}

/// A change whose write fails leaves the rack's file as it was.
#[test]
fn a_rack_whose_write_fails_is_whole() {
    plant("Inks.rack", &empty("Inks"));
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    let _blocked = in_the_way("Inks.rack");
    rack(&mut app, RackMessage::Added(black()));
    assert!(app.status.starts_with("the racks not kept: Inks.rack: "), "{}", app.status);
    assert_eq!(read("Inks.rack"), Some(empty("Inks")));
}

/// A copy deleted takes its own file away, not the rack it was copied
/// from; the last rack deleted leaves an empty one, kept.
#[test]
fn a_copy_deleted_leaves_the_rack_it_was_copied_from() {
    plant("Inks.rack", &empty("Inks"));
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    rack(&mut app, RackMessage::Duplicated);
    assert_eq!(files(), ["Inks copy.rack", "Inks.rack"]);
    rack(&mut app, RackMessage::Deleted);
    assert_eq!(files(), ["Inks.rack"]);
    rack(&mut app, RackMessage::Deleted);
    assert_eq!(files(), ["Rack.rack"]);
    assert_eq!(names(&Hani::with_tablet(crate::tablet::Tablet::inert())), ["Rack"]);
}

/// What a failed write leaves unsaved is written with the next that does
/// not fail, whatever that one is of, and only then are the words that the
/// racks were not saved taken off the status line (issue 478).
#[test]
fn the_racks_not_saved_are_saved_with_the_next_and_the_words_go() {
    plant("Inks.rack", &empty("Inks"));
    plant("Skin.rack", &empty("Skin"));
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    let blocked = in_the_way("Inks.rack");
    rack(&mut app, RackMessage::Added(black()));
    let said = "the racks not kept: Inks.rack: ";
    assert!(app.status.starts_with(said), "{}", app.status);
    // Which is in hand is written, and the rack is not saved for that.
    rack(&mut app, RackMessage::Chosen(1));
    assert!(app.status.starts_with(said), "{}", app.status);
    rack(&mut app, RackMessage::Searching);
    assert!(app.status.starts_with(said), "nothing was written: {}", app.status);
    drop(blocked);
    rack(&mut app, RackMessage::Chosen(0));
    assert_eq!(app.status, "");
    assert!(read("Inks.rack").is_some_and(|text| text.contains("Black")), "it is lost");

    // And a rename, whose old file goes with it.
    let blocked = in_the_way("Bones.rack");
    rack(&mut app, RackMessage::Renamed("Bones".to_string()));
    assert_eq!(files().iter().filter(|file| is_rack_file(file)).count(), 2);
    drop(blocked);
    rack(&mut app, RackMessage::Chosen(1));
    assert_eq!((app.status.words(), files()), ("", vec!["Bones.rack".into(), "Skin.rack".into()]));

    // Another's words are not taken away.
    let blocked = in_the_way("Skin.rack");
    rack(&mut app, RackMessage::Added(black()));
    drop(blocked);
    app.status = Status::told("saved");
    rack(&mut app, RackMessage::Chosen(0));
    assert_eq!(app.status, "saved");
}

/// A rack that could not be saved is tried once more at a close, which asks
/// for no change to a rack first; and one that still cannot be is said.
#[test]
fn a_close_saves_the_racks_an_earlier_write_could_not() {
    plant("Inks.rack", &empty("Inks"));
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    let blocked = in_the_way("Inks.rack");
    rack(&mut app, RackMessage::Added(black()));
    app.status = Status::told("diagnostics copied");
    drop(app.flush_settings());
    assert!(app.status.starts_with("the racks not kept: Inks.rack"), "{}", app.status);
    drop(blocked);
    drop(app.flush_settings());
    assert!(read("Inks.rack").is_some_and(|text| text.contains("Black")), "it is lost");
    assert_eq!(app.status, "");
    // With nothing owed, nothing is written.
    plant("Inks.rack", "another's");
    drop(app.flush_settings());
    assert_eq!(read("Inks.rack").as_deref(), Some("another's"));
}
