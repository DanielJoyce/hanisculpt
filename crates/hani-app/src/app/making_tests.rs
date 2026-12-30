// SPDX-License-Identifier: AGPL-3.0-only

//! Models made ready beside the window (issue 230). A test hears of a making
//! when it hands the task on, and not before.

use super::super::library;
use super::super::models::{Model, Without};
use super::super::test_support::{
    answers_of, app_of_its_own, centre_of_viewport, press, release, update,
};
use super::*;
use crate::message::StudioMessage;

/// A gear of its own number of teeth: the library keeps the same bytes once.
fn kept(name: &str, teeth: usize) -> MapName {
    let gear = models::tests::gear_obj(teeth, 9.0, 12.0, 4.0);
    let kept = models::keep(name, gear.as_bytes(), "obj").expect("kept");
    models::forget_made();
    kept
}

/// A window that makes its models beside it, with a new insert brush of these.
fn beside(brush: &str, models: &[MapName]) -> Hani {
    let mut app = app_of_its_own();
    app.welcome = false;
    update(&mut app, Message::Studio(StudioMessage::PresetNamed(brush.to_string())));
    update(&mut app, Message::Models(ModelsMessage::NewBrush));
    for model in models {
        update(&mut app, Message::Models(ModelsMessage::FileTaken(Some(Ok(*model)))));
    }
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    models::forget_made();
    app.makings.beside = true;
    app
}

fn chosen(app: &mut Hani, name: MapName) -> Task<Message> {
    app.update(Message::Add(AddMessage::Chosen(Some(Insert::Model(name)))))
}

/// The answers of `task` handed to the window, and those of what they began.
fn heard(app: &mut Hani, task: Task<Message>) {
    let mut tasks = vec![task];
    while let Some(task) = tasks.pop() {
        for answer in answers_of(task) {
            if let iced_runtime::Action::Output(message) = answer {
                tasks.push(app.update(message));
            }
        }
    }
}

fn under_way(app: &Hani) -> Option<MapName> {
    app.makings.under_way.as_ref().map(|under_way| under_way.name)
}

/// In hand at once; a press before it is ready sets nothing down and says why;
/// once it is, a press drags it out.
#[test]
fn a_press_before_the_model_is_ready_sets_nothing_down() {
    let gear = kept("Gear pressed early", 8);
    let mut app = beside("Pressed early", &[gear]);
    let task = chosen(&mut app, gear);
    assert_eq!(app.inserts.waits_for(), Some(gear));
    assert_eq!(app.status_shown().0, super::super::adding::MAKING_READY);
    let before = (app.history.revision(), app.doc.node_count());
    press(&mut app, centre_of_viewport());
    assert!(app.inserts.press.is_none());
    release(&mut app);
    assert_eq!((app.history.revision(), app.doc.node_count()), before);
    assert_eq!(app.status_shown().0, super::super::adding::MAKING_READY);
    heard(&mut app, task);
    assert!(app.inserts.lent.is_some() && under_way(&app).is_none());
    assert!(!app.status_shown().0.contains("made ready"), "it is said still");
    press(&mut app, centre_of_viewport());
    assert!(app.inserts.press.is_some(), "{}", app.status);
}

/// Another model taken in hand ends the making of the one before, whose answer
/// is not taken for it; put away, the making ends and nothing is begun.
#[test]
fn a_making_of_no_more_use_ends() {
    let (one, other) = (kept("Gear first in hand", 9), kept("Gear second in hand", 10));
    let mut app = beside("Two in turn", &[one, other]);
    let first = chosen(&mut app, one);
    let began = Arc::clone(&app.makings.under_way.as_ref().expect("begun").progress);
    let second = chosen(&mut app, other);
    assert!(began.is_stopped(), "the first is made still");
    assert_eq!(under_way(&app), Some(other));
    heard(&mut app, first);
    assert_eq!((under_way(&app), app.inserts.waits_for()), (Some(other), Some(other)));
    let began = Arc::clone(&app.makings.under_way.as_ref().expect("begun").progress);
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert!(began.is_stopped() && under_way(&app).is_none());
    heard(&mut app, second);
    assert!(app.inserts.what.is_none() && app.inserts.lent.is_none());
}

/// One that cannot be made ready is put away, with the reason, and what was in
/// hand before it is in hand again.
#[test]
fn a_model_that_cannot_be_made_ready_is_put_away() {
    let gear = kept("Gear before a flat one", 11);
    let flat = b"v 0 0 0\nv 9 0 0\nv 0 9 0\nf 1 2 3\n";
    let flat = models::keep("Flat thing", flat, "obj").expect("kept");
    let mut app = beside("One of them flat", &[gear]);
    app.inserts.group.as_mut().expect("in hand").models.push(Model::Kept(flat));
    for before in [Some(gear), None] {
        if let Some(gear) = before {
            let task = chosen(&mut app, gear);
            heard(&mut app, task);
        } else {
            update(&mut app, Message::Add(AddMessage::Chosen(None)));
        }
        let task = chosen(&mut app, flat);
        heard(&mut app, task);
        assert_eq!(app.inserts.what, before.map(Insert::Model));
        assert_eq!(app.inserts.lent.is_some(), before.is_some());
        assert!(app.status.starts_with("Flat thing: "), "{}", app.status);
    }
    // Its picture is not asked for again.
    assert!(!models::is_yet_to_be_made(flat, &app.asking()));
}

/// Where nothing is made beside the window, one that cannot be made is not
/// taken in hand, and the one that is in hand can still be set down.
#[test]
fn a_choice_refused_in_a_browser_leaves_what_is_in_hand() {
    let gear = kept("Gear kept in hand", 15);
    let flat = b"v 0 0 0\nv 8 0 0\nv 0 8 0\nf 1 2 3\n";
    let flat = models::keep("Flat in a browser", flat, "obj").expect("kept");
    let mut app = beside("In a browser", &[gear]);
    app.inserts.group.as_mut().expect("in hand").models.push(Model::Kept(flat));
    app.makings.beside = false;
    drop(chosen(&mut app, gear));
    drop(chosen(&mut app, flat));
    assert!(app.status.starts_with("Flat in a browser: "), "{}", app.status);
    assert_eq!(app.inserts.what, Some(Insert::Model(gear)));
    assert_eq!(app.inserts.waits_for(), None);
    press(&mut app, centre_of_viewport());
    assert!(app.inserts.press.is_some(), "{}", app.status);
}

/// The brushes read again, the name of the model in hand may find another file:
/// that one is taken up in its place, so that the drag shows what is set down.
/// One that is what it was stays in hand, and is not made again.
#[test]
fn the_model_in_hand_is_taken_up_again_when_the_brushes_are_read_again() {
    for (beside_it, teeth) in [(true, [16, 17]), (false, [18, 19])] {
        let name = format!("Gear read again {beside_it}");
        let gear = kept(&name, teeth[0]);
        let mut app = beside(&format!("Read again {beside_it}"), &[gear]);
        app.makings.beside = beside_it;
        let task = chosen(&mut app, gear);
        heard(&mut app, task);
        let first = app.inserts.lent.clone().expect("in hand");
        let task = app.update(Message::Studio(StudioMessage::BrushesReloaded));
        heard(&mut app, task);
        let same = app.inserts.lent.as_ref().expect("in hand still");
        assert!(Arc::ptr_eq(&first, same), "it was made again");

        library::library().remove(library::Kind::Shape, gear).expect("it was there");
        assert_eq!(kept(&name, teeth[1]), gear);
        let task = app.update(Message::Studio(StudioMessage::BrushesReloaded));
        assert!(app.inserts.lent.is_none() || !beside_it, "the old file's is in hand");
        heard(&mut app, task);
        assert_eq!(app.inserts.what, Some(Insert::Model(gear)));
        let ceiling = app.read_room().ceiling();
        let after = app.inserts.lent.as_ref().expect("in hand again");
        assert!(after.is_still(gear, ceiling), "the old file's is in hand");
        assert!(app.status.starts_with("brushes read again: "), "{}", app.status);
    }
}

/// A making of the old file, under way as the brushes are read again, is ended,
/// and that of the new one begun with nothing to wait for.
#[test]
fn a_making_of_the_old_file_is_ended_when_the_brushes_are_read_again() {
    let gear = kept("Gear under way", 24);
    let mut app = beside("Under way read again", &[gear]);
    let of_the_old = chosen(&mut app, gear);
    library::library().remove(library::Kind::Shape, gear).expect("it was there");
    assert_eq!(kept("Gear under way", 25), gear);
    let of_the_new = app.update(Message::Studio(StudioMessage::BrushesReloaded));
    heard(&mut app, of_the_new);
    let new = app.inserts.lent.clone().expect("in hand");
    assert!(new.is_still(gear, app.read_room().ceiling()));
    heard(&mut app, of_the_old);
    let after = app.inserts.lent.as_ref().expect("in hand still");
    assert!(Arc::ptr_eq(&new, after), "the old file's was taken for it");
}

/// One whose name finds nothing any more is put away and the reason said, made
/// beside the window or not, though it was what was in hand before itself.
#[test]
fn a_model_in_hand_that_is_gone_is_put_away_when_the_brushes_are_read_again() {
    for (beside_it, teeth) in [(true, 20), (false, 21)] {
        let name = format!("Gear gone {beside_it}");
        let gear = kept(&name, teeth);
        let mut app = beside(&format!("Gone {beside_it}"), &[gear]);
        app.makings.beside = beside_it;
        for _ in 0..2 {
            let task = chosen(&mut app, gear);
            heard(&mut app, task);
        }
        assert!(app.inserts.lent.is_some());
        library::library().remove(library::Kind::Shape, gear).expect("it was there");
        let task = app.update(Message::Studio(StudioMessage::BrushesReloaded));
        heard(&mut app, task);
        assert!(app.inserts.lent.is_none());
        assert_eq!(app.inserts.what, None, "{}", app.status);
        assert!(app.status.starts_with(&name), "{}", app.status);
        assert!(under_way(&app).is_none());
    }
}

/// A model whose file was changed on the disk is not made ready, and its
/// picture does not read the file again at every drawing; taken in again, it is
/// put right.
#[test]
fn a_model_changed_on_the_disk_is_refused_until_it_is_taken_in_again() {
    let scratch = hani_core::testing::Scratch::new("model-changed");
    *library::library() = library::Library::open(scratch.join("library"));
    let gear = kept("Gear changed", 22);
    let items = std::fs::read_dir(scratch.join("library").join("items")).expect("items");
    let file = items.map(|entry| entry.expect("an item").path()).next().expect("the gear");
    let other = models::tests::gear_obj(22, 8.0, 12.0, 4.0);
    std::fs::write(&file, &other).expect("written");
    let mut asking = Asking::from(super::super::read_room::ROOMY);
    assert!(models::ready_to_picture(gear, &asking).is_err());
    asking.beside = true;
    assert!(!models::is_yet_to_be_made(gear, &asking), "it is read at every drawing");
    let Err(why) = models::ready(gear, Fineness::Preview, asking.room) else {
        panic!("the changed file was made ready");
    };
    assert!(why.ends_with("changed on the disk since it was taken in"), "{why}");
    assert_eq!(kept("Gear changed", 22), gear);
    models::ready(gear, Fineness::Preview, asking.room).expect("it was put right");
}

/// Pictures are made one after another as they are asked for; one gives way to
/// the model taken in hand, and is begun again after it.
#[test]
fn a_picture_gives_way_to_the_model_in_hand() {
    let names = [
        kept("Gear to be drawn", 12),
        kept("Gear drawn after", 13),
        kept("Gear in hand first", 14),
    ];
    let [one, two, in_hand] = names;
    let mut app = beside("Three to draw", &names);
    models::forget_made();
    for name in names {
        assert_eq!(
            models::ready_to_picture(name, &app.asking()).err(),
            Some(Without::NotYet(name)),
            "it was made as it was drawn"
        );
    }
    let wanted = |name| Message::Models(ModelsMessage::PictureWanted(name));
    let first = app.update(wanted(one));
    drop(app.update(wanted(two)));
    drop(app.update(wanted(one)));
    assert_eq!(under_way(&app), Some(one));
    let task = chosen(&mut app, in_hand);
    assert_eq!(under_way(&app), Some(in_hand));
    heard(&mut app, first);
    heard(&mut app, task);
    assert!(app.inserts.lent.is_some());
    let kept = app.read_room().into();
    assert!(names.iter().all(|name| models::held(*name, &kept).is_some()), "one was not made");
    assert!(under_way(&app).is_none() && app.makings.wanted.is_empty());
}

/// A brush's tile drawn before its model is ready is drawn again once it is.
#[test]
fn a_tile_is_drawn_again_with_its_model() {
    let gear = kept("Gear on a tile", 15);
    let mut app = beside("Tile of a gear", &[gear]);
    let preset = app.studio.presets.list.iter().find(|preset| preset.name == "Tile of a gear");
    let mut preset = preset.expect("kept").clone();
    preset.add.as_mut().expect("an insert").what = super::super::adding::Kind::Model(gear);
    models::forget_made();
    let bare = app.tile_picture(&preset).handle.id();
    assert_eq!(app.tile_picture(&preset).handle.id(), bare, "drawn again for nothing");
    assert!(app.tile_picture(&preset).waits, "its model is not asked for");
    let task = app.update(Message::Models(ModelsMessage::PictureWanted(gear)));
    heard(&mut app, task);
    let whole = app.tile_picture(&preset);
    assert_ne!(whole.handle.id(), bare, "it is without its model still");
    // With its model in it, the tile does not ask for it, though the model has
    // been let go since: each view of the palette had it made again.
    models::forget_made();
    let again = app.tile_picture(&preset);
    assert_eq!((again.handle.id(), again.waits), (whole.handle.id(), false));
}

/// A model too large to be kept among those made (`app/cache.rs`; here the lot
/// is let go before the window hears of it) is handed to what waits for it, and
/// once: the brush in hand has it, and a tile is drawn with it. Read from what
/// is kept, it was made again for as long as its brush was in view.
#[test]
fn a_model_that_is_not_kept_is_handed_to_what_waits_for_it() {
    let gear = kept("Gear not kept", 16);
    let mut app = beside("Tile of a gear not kept", &[gear]);
    let place =
        app.studio.presets.list.iter().position(|preset| preset.name == "Tile of a gear not kept");
    let place = place.expect("kept");
    let add = app.studio.presets.list[place].add.as_mut().expect("an insert");
    add.what = super::super::adding::Kind::Model(gear);
    let preset = app.studio.presets.list[place].clone();
    let heard_with_nothing_kept = |app: &mut Hani, task: Task<Message>| {
        let answers = answers_of(task);
        models::forget_made();
        for answer in answers {
            if let iced_runtime::Action::Output(message) = answer {
                drop(app.update(message));
            }
        }
    };
    assert!(app.tile_picture(&preset).waits);
    let task = app.update(Message::Models(ModelsMessage::PictureWanted(gear)));
    heard_with_nothing_kept(&mut app, task);
    assert!(!app.tile_picture(&preset).waits, "its tile is without it still");
    assert!(app.model_picture(Model::Kept(gear)).is_some(), "its picture is without it still");
    assert!(under_way(&app).is_none() && app.makings.wanted.is_empty(), "it is made again");

    let task = chosen(&mut app, gear);
    heard_with_nothing_kept(&mut app, task);
    assert!(app.inserts.lent.is_some(), "it is not in hand: {}", app.status);
    assert!(under_way(&app).is_none(), "it is made again");
    let centre = centre_of_viewport();
    press(&mut app, centre);
    assert!(app.inserts.press.is_some(), "{}", app.status);
}

/// With none to be made ready there is nothing to do after a message; and in a
/// browser a model is made where it is wanted.
#[test]
fn with_no_threads_a_model_is_made_where_it_is_wanted() {
    let gear = kept("Gear made at once", 16);
    let mut app = beside("Made at once", &[gear]);
    assert!(app.go_on_making().is_none());
    app.makings.beside = false;
    models::forget_made();
    let _ = chosen(&mut app, gear);
    assert!(app.inserts.lent.is_some() && under_way(&app).is_none());
    assert!(models::ready_to_picture(gear, &app.asking()).is_ok());
}
