// SPDX-License-Identifier: AGPL-3.0-only

//! Every key kept in a settings file has a control that changes it (issue
//! 452). The maintainer, 2026-11-28: "every setting in a file needs to be
//! editable in the ui".
//!
//! [`CONTROLS`] says of each key of each file where its control is drawn and
//! what it says. The test puts that place on a screen, works the control
//! (`app/pressing.rs`) and reads the key back out of the file: it has to be
//! another than it was. So a control that is not drawn, is greyed, or sends
//! what does not reach the file is found, and not only a missing word. And
//! whatever key is in a file after all that and is in no row, nor among
//! [`KEPT_FOR_ITSELF`], is a key somebody added with no control.
//!
//! The files are those of the configuration folder. What a person makes (a
//! brush, a rack, a decal, the library) is in the data folder and is not a
//! setting; what the application keeps for itself (the updater's state, the
//! autosave) is in the state folder. See `paths.rs`.

use std::collections::{BTreeMap, BTreeSet};

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::{Element, Point};

use super::lighting::LightingMessage;
use super::preferences::PreferencesPanel;
use super::pressing::{Screen, stands_down};
use super::test_support::*;
use super::*;
use crate::message::{DockWidthMessage, PaintTouch, Rail, SketchMessage, TopMenu, Workspace};

/// Keys with no control, which the application keeps for itself: the file,
/// the key, and why.
const KEPT_FOR_ITSELF: [(&str, &str, &str); 2] = [
    ("settings.conf", "format", "which layout the file is in"),
    ("pen.conf", "format", "the same"),
];

/// A place on the screen: how it is put up, and what draws it.
#[derive(Clone, Copy)]
struct Place {
    put_up: fn(&mut Hani),
    view: for<'a> fn(&'a Hani) -> Element<'a, Message>,
}

/// One key and its control.
struct Row {
    file: &'static str,
    /// The key as [`the_same`] writes it.
    key: &'static str,
    place: Place,
    /// The words or the tip each control to be worked is found by, in turn:
    /// one, or the one that chooses and the one that applies.
    says: &'static [&'static str],
}

const fn row(
    file: &'static str,
    key: &'static str,
    place: Place,
    says: &'static [&'static str],
) -> Row {
    Row { file, key, place, says }
}

const PREFERENCES: Place =
    Place { put_up: |app| update(app, Message::PreferencesOpened), view: every_preference };
/// Preferences, with a build skipped.
const SKIPPED: Place = Place {
    put_up: |app| {
        app.update_settings.skip_build = Some(42);
        app.keep_update_settings();
        update(app, Message::PreferencesOpened);
    },
    view: every_preference,
};
/// Preferences, once a pen's third button and a tablet's first are heard of.
const PADS: Place = Place {
    put_up: |app| {
        for button in [crate::pen::PenButton::Third, crate::pen::PenButton::Pad(0)] {
            update(app, Message::PenButton(button, crate::pen::PenPress::of(true)));
            update(app, Message::PenButton(button, crate::pen::PenPress::of(false)));
        }
        update(app, Message::PreferencesOpened);
    },
    view: every_preference,
};
const VIEW_MENU: Place =
    Place { put_up: |_| {}, view: |app| app.top_menu_panel_in(TopMenu::View, false) };
/// The File menu, with a file on the recent list.
const FILE_MENU: Place = Place {
    put_up: |app| {
        let file = app.places.data_file("figure.hani").expect("a data folder");
        app.recent.record(&file);
    },
    view: |app| app.top_menu_panel_in(TopMenu::File, false),
};
/// The handle on the dock's edge.
const DOCK_EDGE: Place = Place { put_up: |_| {}, view: Hani::dock_handle };
/// The lights, with a light's shape shown.
const LIGHTS: Place = Place {
    put_up: |app| update(app, Message::Lighting(LightingMessage::Shaped(true))),
    view: Hani::lighting_block,
};
const POLYSTYRENE: Place = Place {
    put_up: |app| {
        let polystyrene = super::lighting::Unpainted::Polystyrene;
        update(app, Message::Lighting(LightingMessage::Material(polystyrene)));
    },
    view: unpainted,
};
const RESIN: Place = Place {
    put_up: |app| {
        let resin = super::lighting::Unpainted::Resin;
        update(app, Message::Lighting(LightingMessage::Material(resin)));
    },
    view: unpainted,
};
/// The brushes, with the row that puts one on a key open.
const KEYS_OF_SCULPT: Place = Place {
    put_up: |app| {
        update(app, Message::WorkspaceChosen(Workspace::Sculpt));
        update(app, Message::KeyMenuOpened(0));
    },
    view: Hani::dock,
};
const KEYS_OF_TRANSFORM: Place = Place {
    put_up: |app| {
        update(app, Message::WorkspaceChosen(Workspace::Transform));
        let palette = app.studio.presets.palette();
        let place = palette.iter().position(|(preset, _)| preset.add.is_some()).expect("a part");
        update(app, Message::KeyMenuOpened(place));
    },
    view: Hani::dock,
};
const PAINT_FILM: Place = Place {
    put_up: |app| update(app, Message::WorkspaceChosen(Workspace::Paint)),
    view: |app| app.film_block().into(),
};
const RACK: Place = Place {
    put_up: |app| update(app, Message::WorkspaceChosen(Workspace::Paint)),
    view: Hani::rack_panel,
};
const DECAL: Place = Place {
    put_up: |app| {
        update(app, Message::WorkspaceChosen(Workspace::Paint));
        update(app, Message::PaintTouchChosen(PaintTouch::Decal));
    },
    view: Hani::decal_settings,
};
const EXPORT: Place = Place { put_up: |_| {}, view: Hani::slicer_and_printer };
/// The same, with the most of a whole path typed: a folder is one or is
/// refused.
const SLICER: Place = Place {
    put_up: |app| {
        let folder = app.places.data_file("presets-1").expect("a data folder");
        app.kept.datadir = folder.to_string_lossy().into_owned();
    },
    view: Hani::slicer_and_printer,
};
const FILAMENTS: Place = Place { put_up: |_| {}, view: |app| app.filament_panel(false) };
const CUT: Place =
    Place { put_up: |app| update(app, Message::RailChosen(Rail::Cut)), view: Hani::context_bar };
const PART: Place = Place {
    put_up: |app| {
        update(app, Message::WorkspaceChosen(Workspace::Transform));
        update(app, Message::RailChosen(Rail::Part));
        update(app, Message::Ring(crate::message::RingMessage::Way(CutWay::Line)));
    },
    view: Hani::context_bar,
};
const MASK: Place =
    Place { put_up: |app| update(app, Message::RailChosen(Rail::Mask)), view: Hani::context_bar };
/// The mask, with a shape to draw it by.
const MASK_SHAPE: Place = Place {
    put_up: |app| {
        update(app, Message::RailChosen(Rail::Mask));
        // A closed one, over which Through is live.
        update(
            app,
            Message::Sketch(SketchMessage::MaskShape(Some(crate::sketch::Shape::Freehand))),
        );
    },
    view: Hani::context_bar,
};
const CUT_SHAPE: Place = Place {
    put_up: |app| {
        update(app, Message::RailChosen(Rail::Cut));
        update(app, Message::Sketch(SketchMessage::Shape(crate::sketch::Shape::Freehand)));
    },
    view: Hani::context_bar,
};
const REVOLVE: Place = Place {
    put_up: |app| {
        update(app, Message::WorkspaceChosen(Workspace::Transform));
        update(app, Message::Revolve(crate::message::RevolveMessage::Armed(true)));
    },
    view: Hani::context_bar,
};
/// The brush, laid along a line.
const STROKE: Place = Place {
    put_up: |app| {
        update(app, Message::Sketch(SketchMessage::StrokeShape(Some(crate::sketch::Shape::Line))));
    },
    view: Hani::context_bar,
};

/// Every panel Preferences lists on the desktop, one under another: the card
/// scrolls, and what is scrolled out of it no press reaches.
fn every_preference(app: &Hani) -> Element<'_, Message> {
    let listed = PreferencesPanel::ALL.into_iter().filter(|panel| panel.listed(false));
    iced::widget::Column::with_children(listed.map(|panel| app.preference_panel(panel, false)))
        .width(600.0)
        .into()
}

fn unpainted(app: &Hani) -> Element<'_, Message> {
    // As wide as the dock, or its fields are far from their labels.
    iced::widget::container(app.unpainted_material_section()).width(app.dock_width()).into()
}

/// Every key there is, and its control.
#[rustfmt::skip]
const CONTROLS: &[Row] = &[
    row("settings.conf", "cores.threads", PREFERENCES, &["Worker threads"]),
    row("settings.conf", "memory.ceiling", PREFERENCES, &["Memory ceiling"]),
    row("settings.conf", "interface.scale", PREFERENCES, &["Size", "Apply"]),
    row("settings.conf", "dock.width", DOCK_EDGE, &[]),
    row("settings.conf", "view.field_of_view", VIEW_MENU, &["Field of view"]),
    row("settings.conf", "view.perspective", VIEW_MENU, &["Perspective"]),
    row("settings.conf", "view.perspective_key", VIEW_MENU, &["Perspective key"]),
    row("settings.conf", "mask.through", MASK, &["Through"]),
    row("settings.conf", "mask.feather", MASK_SHAPE, &["Feather"]),
    row("welcome.conf", "show_on_startup", PREFERENCES, &["Welcome screen on startup"]),
    row("update.conf", "check_for_updates", PREFERENCES, &["Check for updates"]),
    row("update.conf", "skip_build", SKIPPED, &["Offer it again"]),
    row("recent", "a file", FILE_MENU, &["Forget this file"]),
    row("printer.conf", "host", EXPORT, &["Host"]),
    row("printer.conf", "port", EXPORT, &["Port"]),
    row("slicer.conf", "datadir", SLICER, &["Presets"]),
    row("filaments.conf", "slots", FILAMENTS, &["Add slot"]),
    row("filaments.conf", "slotN", FILAMENTS, &["What to call this filament; Enter keeps the slots"]),
    row("paint.conf", "pooling", PAINT_FILM, &["Pooling"]),
    row("paint.conf", "reach", PAINT_FILM, &["Pooling reach"]),
    row("paint.conf", "sparkle", PAINT_FILM, &["Sparkle"]),
    row("rack.conf", "in_hand", RACK, &["New rack"]),
    row("decal-slots.conf", "*.N", DECAL, &["Slot 1: give it the paint in hand"]),
    row("keys.conf", "sculpt.N", KEYS_OF_SCULPT, &["Pick it with the 8 key"]),
    row("keys.conf", "transform.N", KEYS_OF_TRANSFORM, &["Pick it with the 8 key"]),
    row("pen.conf", "pressure.on", PREFERENCES, &["Pressure"]),
    row("pen.conf", "pressure.curve", PREFERENCES, &["Curve"]),
    row("pen.conf", "tilt.on", PREFERENCES, &["Tilt steers stroke"]),
    row("pen.conf", "button.lower", PREFERENCES, &["Lower button"]),
    row("pen.conf", "button.upper", PREFERENCES, &["Upper button"]),
    row("pen.conf", "button.third", PADS, &["Third button"]),
    row("pen.conf", "buttons.tablet", PADS, &["Tablet button 1"]),
    row("spacemouse.conf", "mode", PREFERENCES, &["Mode"]),
    row("spacemouse.conf", "deadzone", PREFERENCES, &["Deadzone"]),
    row("spacemouse.conf", "stale_ms", PREFERENCES, &["Still after"]),
    row("spacemouse.conf", "pan_sens", PREFERENCES, &["Pan"]),
    row("spacemouse.conf", "zoom_sens", PREFERENCES, &["Zoom"]),
    row("spacemouse.conf", "orbit_sens", PREFERENCES, &["Rotate"]),
    row("spacemouse.conf", "pan_x", PREFERENCES, &["Pan ←→"]),
    row("spacemouse.conf", "pan_y", PREFERENCES, &["Pan ↑↓"]),
    row("spacemouse.conf", "zoom", PREFERENCES, &["Zoom"]),
    row("spacemouse.conf", "orbit_az", PREFERENCES, &["Rotate ←→"]),
    row("spacemouse.conf", "orbit_polar", PREFERENCES, &["Rotate ↑↓"]),
    row("spacemouse.conf", "roll", PREFERENCES, &["Roll"]),
    row("spacemouse.conf", "button_N", PREFERENCES, &["Button 1"]),
    row("sketch.conf", "cut_shape", CUT, &["Freehand"]),
    row("sketch.conf", "cut_edit", CUT, &["Edit"]),
    row("sketch.conf", "cut_through", CUT_SHAPE, &["Through"]),
    row("sketch.conf", "part_edit", PART, &["Edit"]),
    row("sketch.conf", "mask_shape", MASK, &["Freehand"]),
    row("sketch.conf", "mask_edit", MASK_SHAPE, &["Edit"]),
    row("sketch.conf", "mask_through", MASK_SHAPE, &["Through"]),
    row("sketch.conf", "revolve_shape", REVOLVE, &["Line"]),
    row("sketch.conf", "revolve_edit", REVOLVE, &["Edit"]),
    row("sketch.conf", "stroke_edit", STROKE, &["Edit"]),
    row("lighting.conf", "preset", LIGHTS, &["Overhead"]),
    row("lighting.conf", "material", POLYSTYRENE, &["Material"]),
    row("lighting.conf", "polystyrene", POLYSTYRENE, &["Colour"]),
    row("lighting.conf", "resin", RESIN, &["Colour"]),
    row("lighting.conf", "*.global", LIGHTS, &["Strength"]),
    row("lighting.conf", "*.sky", LIGHTS, &["Sky"]),
    row("lighting.conf", "*.ground", LIGHTS, &["Ground"]),
    row("lighting.conf", "*.lights", LIGHTS, &["Add"]),
    row("lighting.conf", "*.lightN.on", LIGHTS, &["On"]),
    row("lighting.conf", "*.lightN.camera", LIGHTS, &["With the camera"]),
    row("lighting.conf", "*.lightN.round", LIGHTS, &["Round"]),
    row("lighting.conf", "*.lightN.up", LIGHTS, &["Up"]),
    row("lighting.conf", "*.lightN.strength", LIGHTS, &["Strength"]),
    row("lighting.conf", "*.lightN.wrap", LIGHTS, &["Wrap"]),
    row("lighting.conf", "*.lightN.falloff", LIGHTS, &["Falloff"]),
    row("lighting.conf", "*.lightN.highlight", LIGHTS, &["Highlight"]),
    row("lighting.conf", "*.lightN.colour", LIGHTS, &["Colour"]),
];

/// The key a line's is one of: the second light's as the first's, one
/// preset's or picture's as another's.
fn the_same(file: &str, key: &str) -> String {
    let own = match (file, key.split_once('.')) {
        ("lighting.conf" | "decal-slots.conf", Some((_, own))) => format!("*.{own}"),
        _ => key.to_string(),
    };
    let mut same = String::new();
    for character in own.chars() {
        match character {
            '0'..='9' if same.ends_with('N') => {}
            '0'..='9' => same.push('N'),
            other => same.push(other),
        }
    }
    same
}

/// Every key in the settings files of `app`, and all that is kept under it.
fn kept(app: &Hani) -> BTreeMap<(String, String), Vec<String>> {
    let folder = app.places.config_file("").expect("a test's places have a settings folder");
    let mut kept: BTreeMap<_, Vec<String>> = BTreeMap::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(entry.path()).expect("a settings file is text");
        if file == "recent" {
            for line in text.lines() {
                kept.entry((file.clone(), "a file".into())).or_default().push(line.into());
            }
            continue;
        }
        for (key, value) in crate::paths::entries(&text) {
            kept.entry((file.clone(), the_same(&file, key)))
                .or_default()
                .push(format!("{key} = {value}"));
        }
    }
    kept
}

/// Give what a screen sent to the application, and write what is owed, as a
/// close does.
fn heard(app: &mut Hani, sent: Vec<Message>) {
    for message in sent {
        update(app, message);
    }
    drop(app.flush_settings());
}

/// What a press at `at` sends, but for what the view hears of every press.
fn pressed(screen: &mut Screen, at: Point) -> Vec<Message> {
    let mut sent = screen.press_at(at);
    sent.retain(|message| !matches!(message, Message::Pointer(_) | Message::PressedElsewhere));
    sent
}

/// What the control at `at` sends when it is pressed; when that opens a list,
/// when one further down it is chosen; and when it is a field, when a digit
/// is typed over its last character and entered.
fn worked_at(app: &Hani, place: Place, at: Point) -> Vec<Message> {
    let sent = pressed(&mut Screen::of((place.view)(app)), at);
    if !sent.is_empty() {
        return sent;
    }
    for below in [28.0, 52.0] {
        let below = Point::new(at.x, at.y + below);
        // What is there with no list open is another control.
        let another = pressed(&mut Screen::of((place.view)(app)), below);
        let mut screen = Screen::of((place.view)(app));
        pressed(&mut screen, at);
        let chosen = pressed(&mut screen, below);
        if !chosen.is_empty() && format!("{chosen:?}") != format!("{another:?}") {
            return chosen;
        }
    }
    let mut screen = Screen::of((place.view)(app));
    pressed(&mut screen, at);
    let digit = Key::Character("7".into());
    let keys =
        [Key::Named(Named::End), Key::Named(Named::Backspace), digit, Key::Named(Named::Enter)];
    screen.type_keys(&keys, Modifiers::empty())
}

/// Work the control that says `says` until `done`: at the words, along their
/// line to the right, and along the line under them.
fn work(
    app: &mut Hani,
    place: Place,
    says: &str,
    mut done: impl FnMut(&Hani, bool) -> bool,
) -> bool {
    let mut screen = Screen::of((place.view)(app));
    let found: Vec<_> = screen.words().into_iter().chain(screen.tips()).collect();
    drop(screen);
    for (_, there) in found.into_iter().filter(|(said, at)| said == says && at.width > 0.0) {
        for down in [0.0, 22.0] {
            for right in 0..12 {
                let at = Point::new(there.x + 6.0 + 24.0 * right as f32, there.center_y() + down);
                let sent = worked_at(app, place, at);
                let sends = !sent.is_empty();
                heard(app, sent);
                if done(app, sends) {
                    return true;
                }
            }
        }
    }
    false
}

/// Drag the dock's edge: a press on it, and the pointer moved while it is
/// held, which are not one press on one screen.
fn drag_the_dock(app: &mut Hani) {
    let sent = Screen::of(app.dock_handle()).press_at(Point::new(4.0, 40.0));
    assert!(
        sent.iter().any(|sent| matches!(sent, Message::DockWidth(DockWidthMessage::Grabbed))),
        "a press on the dock's edge sent {sent:?}"
    );
    heard_in_the_drag(app, sent);
    for across in [900.0, 850.0] {
        let layer = app.dock_drag_layer().expect("the drag's own layer");
        let sent = Screen::of(layer).press_at(Point::new(across, 40.0));
        // Its release ends the drag: only the last one's is heard.
        let moved =
            |sent: &Message| matches!(sent, Message::DockWidth(DockWidthMessage::Dragged(_)));
        heard_in_the_drag(
            app,
            sent.into_iter().filter(|sent| across < 900.0 || moved(sent)).collect(),
        );
    }
}

fn heard_in_the_drag(app: &mut Hani, sent: Vec<Message>) {
    for message in sent {
        update(app, message);
    }
}

/// Each key of each settings file is changed by its control, and there is
/// none but those.
#[test]
fn every_kept_key_has_a_control_that_changes_it() {
    if stands_down("the kept settings' controls") {
        return;
    }
    let named: BTreeSet<(String, String)> = CONTROLS
        .iter()
        .map(|row| (row.file, row.key))
        .chain(KEPT_FOR_ITSELF.map(|(file, key, _)| (file, key)))
        .map(|(file, key)| (file.to_string(), key.to_string()))
        .collect();
    let mut dead = Vec::new();
    // One of the store that no control here changes is in no file.
    let mut unnamed: BTreeSet<(String, String)> = crate::settings::ALL
        .iter()
        .map(|setting| (setting.file().name.to_string(), setting.key().to_string()))
        .filter(|key| !named.contains(key))
        .collect();
    for row in CONTROLS {
        let mut app = app_of_its_own_over(6.0);
        app.page = None;
        app.expanded = [true; PanelSection::ALL.len()];
        (row.place.put_up)(&mut app);
        heard(&mut app, Vec::new());
        let key = (row.file.to_string(), row.key.to_string());
        let before = kept(&app).get(&key).cloned();
        let changed = |app: &Hani| kept(app).get(&key).cloned() != before;
        let worked = match row.says {
            [] => {
                drag_the_dock(&mut app);
                changed(&app)
            }
            [first @ .., last] => {
                first.iter().all(|says| work(&mut app, row.place, says, |_, sends| sends))
                    && work(&mut app, row.place, last, |app, _| changed(app))
            }
        };
        if !worked {
            dead.push(format!("{}: {} by {:?}", row.file, row.key, row.says));
        }
        unnamed.extend(kept(&app).into_keys().filter(|key| !named.contains(key)));
    }
    assert!(
        dead.is_empty() && unnamed.is_empty(),
        "keys their control does not change:\n{}\nkeys with no control:\n{unnamed:?}",
        dead.join("\n")
    );
}

/// Files called as a settings file is that are not one of the settings
/// folder: the file, and what it is.
const NOT_SETTINGS: [(&str, &str); 4] = [
    ("index.conf", "the library's own list, in the data folder"),
    ("taken-in.conf", "what the library has taken in, in the data folder"),
    ("latest.conf", "the updater's, read off the network"),
    ("{name}.conf", "a slicer's own"),
];

/// Every settings file the code names has rows in [`CONTROLS`], so a new one
/// is not kept unseen.
#[test]
fn every_settings_file_has_its_keys_told() {
    let mut files = BTreeSet::new();
    for (_, code) in crate::ui::tests::application_code() {
        let strings = crate::ui::tests::strings_in(&code);
        files.extend(strings.iter().filter(|s| s.ends_with(".conf")).map(|s| s.to_string()));
        // And one with another ending, where it is asked for by name.
        let asked = code.split("config_file(\"").skip(1).filter_map(|rest| rest.split('"').next());
        files.extend(asked.map(String::from));
    }
    let told: BTreeSet<String> = (CONTROLS.iter().map(|row| row.file))
        .chain(NOT_SETTINGS.map(|(file, _)| file))
        .map(String::from)
        .collect();
    assert_eq!(files, told);
}
