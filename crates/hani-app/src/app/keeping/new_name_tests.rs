// SPDX-License-Identifier: AGPL-3.0-only

//! A brush kept as a new one never writes over one there is: by the
//! application's messages, on the palette and on the disk. Issue 326.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::super::presets::{LONGEST_NAME, MAX_PRESETS, Preset, Presets};
use super::super::test_support::{app_of_its_own, app_over};
use super::*;
use crate::app::{ModelsMessage, Rail, WorkspaceMessage};

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
}

fn choose(app: &mut Hani, name: &str) {
    let at = app
        .studio
        .presets
        .palette()
        .iter()
        .position(|(preset, _)| preset.name == name)
        .unwrap_or_else(|| panic!("no brush called {name}"));
    update(app, Message::Studio(StudioMessage::PresetChosen(at)));
}

/// Where the brushes of this application are kept.
fn directory(app: &Hani) -> PathBuf {
    app.places.data_file("brushes").expect("a data directory")
}

/// Every file of the brushes' directory, and what is in it.
fn files(app: &Hani) -> BTreeMap<PathBuf, String> {
    let Ok(read) = std::fs::read_dir(directory(app)) else {
        return BTreeMap::new();
    };
    read.map(|entry| entry.expect("an entry").path())
        .map(|path| (path.clone(), std::fs::read_to_string(path).expect("a brush file")))
        .collect()
}

/// The roads that keep a new brush.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Road {
    /// *Save as new*, in the bar.
    Bar,
    /// *Keep*, in the block that adds a brush.
    Block,
    /// *New insert brush*, in the same block.
    Insert,
}

const ROADS: [Road; 3] = [Road::Bar, Road::Block, Road::Insert];

impl Road {
    /// Open the field, type `name`, and keep.
    fn keep(self, app: &mut Hani, name: &str) {
        let name = name.to_string();
        if self == Road::Bar {
            update(app, Message::Keep(KeepMessage::SaveAsOpened));
            update(app, Message::Keep(KeepMessage::SaveAsNamed(name)));
            update(app, Message::Keep(KeepMessage::SaveAsKept));
            return;
        }
        if !app.studio.adding {
            update(app, Message::Studio(StudioMessage::AddToggled));
        }
        update(app, Message::Studio(StudioMessage::PresetNamed(name)));
        update(
            app,
            if self == Road::Block {
                Message::Studio(StudioMessage::PresetSaved)
            } else {
                Message::Models(ModelsMessage::NewBrush)
            },
        );
    }

    /// What is typed in the field, while it is open.
    fn typed(self, app: &Hani) -> Option<String> {
        match self {
            Road::Bar => app.kept_as.naming.clone(),
            Road::Block | Road::Insert => app.studio.adding.then(|| app.studio.preset_name.clone()),
        }
    }
}

/// `typed` is refused by `road` for the brush called `held`: nothing is
/// kept, on the palette or the disk, the brush in hand is the one it was,
/// and the name stays in its field, which stays open.
fn refused(app: &mut Hani, road: Road, typed: &str, held: &str) {
    let (presets, disk) = (app.studio.presets.clone(), files(app));
    let (from, hand) = (app.kept_as.from.clone(), app.preset_now(String::new()));
    road.keep(app, typed);
    assert_eq!(app.status, format!("there is a brush called {held} already"), "{road:?} {typed:?}");
    assert_eq!(app.studio.presets, presets, "{road:?} {typed:?}: the palette");
    assert_eq!(files(app), disk, "{road:?} {typed:?}: the disk");
    assert_eq!(app.kept_as.from, from, "{road:?} {typed:?}: another brush in hand");
    assert_eq!(app.preset_now(String::new()), hand, "{road:?} {typed:?}: another brush in hand");
    assert_eq!(road.typed(app).as_deref(), Some(typed), "{road:?}: the field");
    // Away, for the next.
    update(app, Message::Keep(KeepMessage::SaveAsClosed));
}

/// The ticket's first road: Transform, Place, and "Draw" typed. On `main`
/// the palette's Draw became a ball. By every road, and with the name as
/// it might be typed.
#[test]
fn a_part_is_not_kept_over_draw_by_any_road() {
    for road in ROADS {
        for typed in ["Draw", "draw", "DRAW", "  Draw ", "Dr=aw#", "Draw\t"] {
            let mut app = app_of_its_own();
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
            update(&mut app, Message::RailChosen(Rail::Place));
            assert!(app.inserting(), "Place took nothing up");
            refused(&mut app, road, typed, "Draw");
        }
    }
}

/// A brush of the user's own is not kept over either, and nor is the brush
/// in hand over itself, changed or not: that is Save's.
#[test]
fn a_brush_is_not_kept_over_the_users_own_or_itself() {
    let mut app = app_of_its_own();
    choose(&mut app, "Clay");
    update(&mut app, Message::Studio(StudioMessage::LazyChanged(10.0)));
    Road::Bar.keep(&mut app, "Écaille");
    assert_eq!(app.status, "brush kept: Écaille");
    assert_eq!(files(&app).len(), 1, "kept, and not on the disk");
    for road in ROADS {
        for typed in ["Écaille", " éCAILLE "] {
            refused(&mut app, road, typed, "Écaille");
        }
    }
    update(&mut app, Message::Studio(StudioMessage::LazyChanged(20.0)));
    for road in ROADS {
        refused(&mut app, road, "Écaille", "Écaille");
    }

    // Save changes it in place, on the palette and on the disk.
    let before = files(&app);
    update(&mut app, Message::Keep(KeepMessage::Save));
    assert_eq!(app.status, "brush saved: Écaille");
    assert_eq!(app.studio.presets.list.len(), 1);
    assert_eq!(app.studio.presets.list[0].setup.lazy_px, 20.0);
    let after = files(&app);
    assert_eq!(after.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>());
    assert_ne!(after, before, "Save wrote nothing");
    assert_eq!(Presets::load(&app.places), app.studio.presets);
}

/// A name is asked for as it will be kept, cut to its length: one that is
/// a brush's only once it is cut is taken.
#[test]
fn a_name_is_asked_for_as_it_will_be_kept() {
    let held = "ß".repeat(LONGEST_NAME);
    let mut app = app_of_its_own();
    choose(&mut app, "Clay");
    Road::Bar.keep(&mut app, &held);
    assert_eq!(app.status, format!("brush kept: {held}"));
    for road in ROADS {
        refused(&mut app, road, &format!("{held} and more"), &held);
    }
}

/// The ticket's second road: the name suggested for a brush of 23 or 24
/// letters lost its number to the cut, and Keep pressed on it wrote over
/// the brush. Pressed again and again, each is a brush of its own.
#[test]
fn what_save_as_new_suggests_writes_nothing_over() {
    let names = [
        "abcdefghijklmnopqrstuv",
        "abcdefghijklmnopqrstuvw",
        "abcdefghijklmnopqrstuvwx",
        "ééééééééééééééééééééééé",
        "字字字字字字字字字字字字字字字字字字字字字字字字",
        "a brush with a space at x",
    ];
    for name in names {
        let mut app = app_of_its_own();
        choose(&mut app, "Clay");
        update(&mut app, Message::Studio(StudioMessage::LazyChanged(10.0)));
        Road::Bar.keep(&mut app, name);
        let first = app.studio.presets.list[0].clone();
        for kept in 2..=11 {
            update(&mut app, Message::Studio(StudioMessage::LazyChanged(10.0 + kept as f32)));
            update(&mut app, Message::Keep(KeepMessage::SaveAsOpened));
            let suggested = app.kept_as.naming.clone().expect("the field is open");
            assert!(
                suggested.chars().count() <= LONGEST_NAME,
                "{suggested} is cut when it is kept"
            );
            update(&mut app, Message::Keep(KeepMessage::SaveAsKept));
            assert_eq!(app.status, format!("brush kept: {suggested}"));
            assert_eq!(app.kept_as.naming, None, "the field stayed open");
            assert_eq!(app.studio.presets.list.len(), kept, "{suggested} wrote over a brush");
            assert_eq!(files(&app).len(), kept, "{suggested} wrote over a file");
        }
        assert!(app.studio.presets.list.contains(&first), "{name} is not what it was");
    }
}

/// A brush a second copy of the application has kept since this one read
/// its brushes is on the disk and not on this palette. It is not written
/// over, nor is its name suggested.
#[test]
fn a_brush_only_on_the_disk_is_not_written_over() {
    let mut here = app_of_its_own();
    let mut there = app_over(here.places.clone());
    choose(&mut there, "Crease");
    Road::Bar.keep(&mut there, "Clay 2");
    assert_eq!(files(&here).len(), 1);
    assert!(here.studio.presets.list.is_empty());

    choose(&mut here, "Clay");
    for road in ROADS {
        refused(&mut here, road, "clay 2", "Clay 2");
    }
    update(&mut here, Message::Keep(KeepMessage::SaveAsOpened));
    assert_eq!(here.kept_as.naming.as_deref(), Some("Clay 3"));
    update(&mut here, Message::Keep(KeepMessage::SaveAsKept));
    assert_eq!(here.status, "brush kept: Clay 3");
    let again = Presets::load(&here.places);
    assert!(again.list.iter().any(|preset| there.studio.presets.list.contains(preset)));
    assert_eq!(again.list.len(), 2);
}

/// Two names whose files would be called the same are two brushes in two
/// files, and are not refused.
#[test]
fn two_names_of_one_file_name_are_two_brushes() {
    let mut app = app_of_its_own();
    choose(&mut app, "Clay");
    for name in ["Wet clay", "Wet-clay", "★", "♥"] {
        Road::Block.keep(&mut app, name);
        assert_eq!(app.status, format!("brush kept: {name}"));
        assert!(!app.studio.adding, "the block stayed open");
    }
    assert_eq!(files(&app).len(), 4);
    let again = Presets::load(&app.places);
    assert_eq!(again.list.len(), 4);
    assert_eq!(again, app.studio.presets);
}

/// With no room for another, the name stays in its field too.
#[test]
fn a_brush_there_is_no_room_for_leaves_its_name_typed() {
    let mut app = app_of_its_own();
    for index in 0..MAX_PRESETS {
        assert!(app.studio.presets.put(Preset::plain(&format!("p{index}"))));
    }
    for road in ROADS {
        road.keep(&mut app, "One more");
        assert_eq!(app.status, "no room for another brush: forget one first", "{road:?}");
        assert_eq!(road.typed(&app).as_deref(), Some("One more"), "{road:?}");
        assert!(files(&app).is_empty(), "{road:?}: on the disk, and not on the palette");
    }
}
