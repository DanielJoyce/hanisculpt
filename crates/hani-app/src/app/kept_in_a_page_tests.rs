// SPDX-License-Identifier: AGPL-3.0-only

//! What a browser keeps beside the settings (issue 453): the application over
//! a page's storage, closed and opened again, by the messages a person's
//! clicks send. The storage is `files/kept/stand_in.rs`.

use super::decal::DecalMessage;
use super::kept_settings::KeptMessage;
use super::keys::KeysMessage;
use super::lighting::{LightingMessage, Preset as Lights};
use super::rack::RackMessage;
use super::test_support::{app_over, update};
use super::{Hani, KeepMessage};
use crate::files::kept::{NotInPage, stand_in};
use crate::message::Message;
use crate::paths::Places;

/// A visit to the page, read as `Hani::new` reads it.
fn visit() -> Hani {
    let mut app = app_over(Places::of_a_page());
    app.page = None;
    app.keys = super::keys::Keys::load(&app.places);
    app.palette = crate::palette::Palette::load(&app.places);
    app.tools_at_start(|_| None);
    app
}

fn keep_as(app: &mut Hani, name: &str) {
    for message in [
        KeepMessage::SaveAsOpened,
        KeepMessage::SaveAsNamed(name.to_string()),
        KeepMessage::SaveAsKept,
    ] {
        update(app, Message::Keep(message));
    }
}

fn place_of(app: &Hani, name: &str) -> Option<usize> {
    app.studio.presets.palette().iter().position(|(brush, _)| brush.name == name)
}

fn put_on_the_first_key(app: &mut Hani, name: &str) {
    let at = place_of(app, name).expect("the brush");
    update(app, Message::Keys(KeysMessage::MenuOpened(at)));
    update(app, Message::Keys(KeysMessage::Put(0)));
}

/// Everything that has a file of its own is there at the next visit: a brush
/// and the key it is on, a rack, a filament, the lights, a decal's slots.
#[test]
fn a_page_opened_again_has_what_was_kept() {
    let mut app = visit();
    keep_as(&mut app, "Haniko's own");
    assert!(app.status.starts_with("brush"), "{}", app.status);
    put_on_the_first_key(&mut app, "Haniko's own");
    update(&mut app, Message::Rack(RackMessage::New));
    update(&mut app, Message::Rack(RackMessage::Renamed("Skin".into())));
    update(&mut app, Message::Decal(DecalMessage::SlotGiven(0)));
    update(&mut app, Message::Lighting(LightingMessage::Preset(Lights::ALL[1])));
    update(&mut app, Message::Kept(KeptMessage::SlotAdded));
    let slots = app.palette.to_config();
    let lights = app.lighting.setting.clone();
    let decal = app.painting.decal.held().paints.clone();
    update(&mut app, Message::PageHidden);
    drop(app);

    let mut app = visit();
    let brush = place_of(&app, "Haniko's own").expect("the brush is gone");
    assert_eq!(app.key_of_place(brush), Some(0), "its key");
    assert_eq!(app.painting.rack.rack().name, "Skin", "the rack in hand");
    assert_eq!(app.palette.to_config(), slots, "the filaments");
    assert_eq!(app.lighting.setting, lights, "the lights");
    assert_eq!(app.painting.decal.held().paints, decal, "the decal's slots");
    let names = stand_in::of_this_test();
    let names: Vec<String> = names.texts.borrow().keys().cloned().collect();
    for name in [
        "brushes/haniko-s-own.brush",
        "racks/Skin.rack",
        "keys.conf",
        "filaments.conf",
        "lighting.conf",
        "decal-slots.conf",
    ] {
        assert!(names.iter().any(|there| there == name), "{name} is not among {names:?}");
    }

    // And what is deleted is gone.
    update(&mut app, Message::Rack(RackMessage::Deleted));
    drop(app);
    let app = visit();
    assert_ne!(app.painting.rack.rack().name, "Skin");
    let page = stand_in::of_this_test();
    assert!(!page.texts.borrow().contains_key("racks/Skin.rack"), "its file is left");
}

/// Two names that come to one file name are two files, and a brush forgotten
/// takes its own away and no other.
#[test]
fn a_page_has_a_file_a_brush() {
    let mut app = visit();
    keep_as(&mut app, "Wet clay");
    keep_as(&mut app, "wet-clay");
    let mut app = visit();
    assert!(place_of(&app, "Wet clay").is_some() && place_of(&app, "wet-clay").is_some());
    super::presets::Presets::erase(&app.places, "Wet clay").expect("taken away");
    app = visit();
    assert!(place_of(&app, "Wet clay").is_none() && place_of(&app, "wet-clay").is_some());
}

/// A brush whose text the page will not give is told of, and its file is not
/// another brush's to take.
#[test]
fn a_brush_that_cannot_be_read_is_not_written_over() {
    let mut app = visit();
    keep_as(&mut app, "Wet clay");
    let page = stand_in::of_this_test();
    *page.withholds.borrow_mut() = Some("brushes/wet-clay.brush".into());
    let had = page.has("brushes/wet-clay.brush").expect("the file");
    let mut app = visit();
    assert_eq!(app.studio.presets.unread.len(), 1, "{:?}", app.studio.presets.unread);
    keep_as(&mut app, "wet-clay");
    assert_eq!(page.has("brushes/wet-clay.brush"), Some(had), "written over");
    assert!(page.has("brushes/wet-clay-2.brush").is_some(), "{}", app.status);
}

/// The pictures taken in have no folder there: the page's storage is too small.
#[test]
fn a_page_has_no_folder_of_pictures() {
    assert_eq!(visit().painting.decal.directory, None);
}

/// Two tabs each keep a brush: neither takes the other's away.
#[test]
fn two_tabs_keep_their_own_brushes() {
    let (mut one, mut other) = (visit(), visit());
    keep_as(&mut one, "One");
    keep_as(&mut other, "Other");
    let app = visit();
    assert!(place_of(&app, "One").is_some() && place_of(&app, "Other").is_some());
    // And a name the other tab has taken is not written over.
    keep_as(&mut other, "One");
    assert!(other.status.contains("already"), "{}", other.status);
}

/// A browser that will not take them is told of in the desktop's words.
#[test]
fn what_a_page_refuses_is_said() {
    let mut app = visit();
    *stand_in::of_this_test().says.borrow_mut() = Some(NotInPage::ShutOff);
    let why = "the browser lets this page keep nothing";
    keep_as(&mut app, "Mine");
    assert!(app.status.ends_with(why), "{}", app.status);
    put_on_the_first_key(&mut app, "Clay");
    assert!(app.status.ends_with(why), "{}", app.status);
    update(&mut app, Message::Rack(RackMessage::New));
    assert!(app.status.ends_with(why), "{}", app.status);
    update(&mut app, Message::Decal(DecalMessage::SlotGiven(0)));
    assert!(app.status.ends_with(why), "{}", app.status);
    update(&mut app, Message::Lighting(LightingMessage::Preset(Lights::ALL[1])));
    update(&mut app, Message::PageHidden);
    let unkept = format!("the lighting not kept: lighting.conf: {why}");
    assert_eq!(app.lighting_unkept(), Some(unkept.as_str()));
}
