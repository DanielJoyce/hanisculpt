// SPDX-License-Identifier: AGPL-3.0-only

//! What the brush grid offers, workspace by workspace. Issue 267: the
//! user's own brushes were not offered in Transform, one made there
//! included.

use proptest::prelude::*;

use super::*;
use crate::app::Hani;
use crate::app::presets::Presets;
use crate::app::studio::{POPUP_GROUP, POPUP_ROW};
use crate::message::{KeepMessage, Message, ModelsMessage, Rail, StudioMessage};

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
}

fn app() -> Hani {
    Hani::with_tablet(crate::tablet::Tablet::inert())
}

fn at(app: &Hani, name: &str) -> usize {
    app.studio
        .presets
        .palette()
        .iter()
        .position(|(preset, _)| preset.name == name)
        .unwrap_or_else(|| panic!("{name} is not on the palette"))
}

/// The palette's brush in hand, by name, as the grid lights it.
fn lit(app: &Hani) -> Option<String> {
    let palette = app.studio.presets.palette();
    Hani::lit(&palette, &app.preset_now(String::new())).map(|at| palette[at].0.name.clone())
}

/// The places under "Yours" in the open workspace, if it is drawn.
fn yours(app: &Hani) -> Option<Vec<usize>> {
    app.offered().into_iter().find(|group| group.heading == YOURS).map(|group| group.places)
}

/// A sculpting brush and an insert brush of the user's own, kept as a
/// user keeps them: in the order of their names.
fn with_own(app: &mut Hani, sculpting: &[&str], adding: &[&str]) {
    for name in sculpting {
        assert!(app.studio.presets.put(Preset::plain(name)));
    }
    for name in adding {
        assert!(app.studio.presets.put(Preset::insert_brush(name)));
    }
}

/// The ticket's own road: in Transform, Place, Save as new, Keep, and the
/// new brush is offered in Transform without leaving it, under "Yours",
/// and a press on it takes it up.
#[test]
fn a_part_kept_in_transform_is_offered_there() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    update(&mut app, Message::RailChosen(Rail::Place));
    assert_eq!(yours(&app), None, "a heading over nothing");
    update(&mut app, Message::Keep(KeepMessage::SaveAsOpened));
    assert_eq!(app.kept_as.naming.as_deref(), Some("Ball 2"));
    update(&mut app, Message::Keep(KeepMessage::SaveAsKept));
    assert_eq!(app.status, "brush kept: Ball 2");
    assert_eq!(app.desk.now, Workspace::Transform);
    let ball = at(&app, "Ball 2");
    assert_eq!(yours(&app), Some(vec![ball]), "Ball 2 is not offered in Transform");

    // Something else in hand, and then a press on its tile.
    let cable = at(&app, "Cable");
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(cable)));
    assert_eq!(lit(&app).as_deref(), Some("Cable"));
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(ball)));
    assert_eq!(lit(&app).as_deref(), Some("Ball 2"));
    assert_eq!(app.desk.now, Workspace::Transform);
}

/// The other two roads to a brush of the user's own in Transform: *+ Add
/// a brush* and *Keep*, and *New insert brush*.
#[test]
fn a_brush_kept_or_made_in_transform_is_offered_there() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    update(&mut app, Message::RailChosen(Rail::Place));
    update(&mut app, Message::Studio(StudioMessage::AddToggled));
    update(&mut app, Message::Studio(StudioMessage::PresetNamed("Knob".into())));
    update(&mut app, Message::Studio(StudioMessage::PresetSaved));
    assert_eq!(app.status, "brush kept: Knob");
    assert_eq!(yours(&app), Some(vec![at(&app, "Knob")]));

    update(&mut app, Message::Studio(StudioMessage::AddToggled));
    update(&mut app, Message::Studio(StudioMessage::PresetNamed("Gears".into())));
    update(&mut app, Message::Models(ModelsMessage::NewBrush));
    assert_eq!(app.status, "insert brush made: Gears");
    assert_eq!(yours(&app), Some(vec![at(&app, "Gears"), at(&app, "Knob")]));
    assert_eq!(lit(&app).as_deref(), Some("Gears"));
}

/// A sculpting brush of the user's own is not offered in Transform, and
/// with no other brush of the user's there is no heading over nothing. In
/// Sculpt every brush of the user's is offered, as before.
#[test]
fn a_sculpting_brush_of_your_own_stays_in_sculpt() {
    let mut app = app();
    with_own(&mut app, &["Gouge"], &[]);
    let gouge = at(&app, "Gouge");
    assert_eq!(yours(&app), Some(vec![gouge]), "in Sculpt");
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    assert_eq!(yours(&app), None, "Gouge, or a heading over nothing, in Transform");

    with_own(&mut app, &[], &["Bolts"]);
    assert_eq!(yours(&app), Some(vec![at(&app, "Bolts")]));
    update(&mut app, Message::WorkspaceChosen(Workspace::Sculpt));
    assert_eq!(yours(&app), Some(vec![at(&app, "Bolts"), at(&app, "Gouge")]));
}

/// A press on a tile carries the brush's place on the whole palette, not
/// its place under its heading: here the user's sculpting brush stands
/// first among theirs and is left out, so the insert brush's place in
/// "Yours" is 0 and on the palette one past the first of theirs.
#[test]
fn a_press_on_a_tile_takes_the_brush_it_shows() {
    let mut app = app();
    with_own(&mut app, &["Aardvark"], &["Bolts"]);
    let came = super::super::presets::core().len();
    assert_eq!((at(&app, "Aardvark"), at(&app, "Bolts")), (came, came + 1));
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    let places = yours(&app).expect("Bolts is offered");
    assert_eq!(places, vec![came + 1]);
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(places[0])));
    assert_eq!(lit(&app).as_deref(), Some("Bolts"));
    assert!(app.inserting(), "a sculpting brush in hand from a press on an insert brush");
}

/// The palette at the pointer's height counts the rows and headings that
/// are drawn: worked from the groups' sizes, eighteen, six and seven
/// brushes five to a row, so 4, 2 and 2 rows in Sculpt and the Add group's
/// 2 alone in Transform; each five of the user's a row more.
#[test]
fn the_popup_is_as_tall_as_what_is_drawn() {
    let sizes: Vec<usize> = super::super::presets::groups().map(|(_, at)| at.len()).collect();
    assert_eq!(sizes, [18, 6, 7], "the groups changed: work the rows below out again");
    let mut app = app();
    assert_eq!(app.popup_rows(), (8, 3), "Sculpt, nothing of the user's");
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    assert_eq!(app.popup_rows(), (2, 1), "Transform, nothing of the user's");

    // A sculpting brush of the user's: nothing more in Transform.
    with_own(&mut app, &["Gouge"], &[]);
    assert_eq!(app.popup_rows(), (2, 1), "Transform, a sculpting brush of the user's");
    let before = app.popup_height();
    // One that adds: a heading and a row.
    with_own(&mut app, &[], &["Bolts 1"]);
    assert_eq!(app.popup_rows(), (3, 2), "Transform, one insert brush of the user's");
    let grew = app.popup_height() - before;
    assert!((grew - (POPUP_ROW + POPUP_GROUP)).abs() < 1e-3, "grew by {grew}");
    // Five fill the row, the sixth starts another.
    with_own(&mut app, &[], &["Bolts 2", "Bolts 3", "Bolts 4", "Bolts 5"]);
    assert_eq!(app.popup_rows(), (3, 2), "Transform, five insert brushes");
    with_own(&mut app, &[], &["Bolts 6"]);
    assert_eq!(app.popup_rows(), (4, 2), "Transform, six insert brushes");

    // Sculpt counts all seven of the user's.
    update(&mut app, Message::WorkspaceChosen(Workspace::Sculpt));
    assert_eq!(app.popup_rows(), (10, 4), "Sculpt, seven of the user's");
}

/// A palette of the user's own brushes, each a sculpting brush or one that
/// adds, under names no brush that came with the application has.
fn palettes() -> impl Strategy<Value = Presets> {
    prop::collection::vec(("[a-z]{1,6}", any::<bool>()), 0..14).prop_map(|own| {
        let mut presets = Presets::default();
        for (name, adds) in own {
            let name = format!("mine {name}");
            let preset = if adds { Preset::insert_brush(&name) } else { Preset::plain(&name) };
            presets.put(preset);
        }
        presets
    })
}

fn workspaces() -> impl Strategy<Value = Workspace> {
    prop::sample::select(Workspace::ALL.to_vec())
}

proptest! {
    /// Whatever the user has kept and whichever workspace is open: no
    /// heading over nothing; every place offered once and on the palette;
    /// in Transform the Add group and exactly the user's own that add, in
    /// the palette's order; elsewhere every brush of the palette.
    #[test]
    fn what_is_offered_is_what_belongs(presets in palettes(), workspace in workspaces()) {
        let palette = presets.palette();
        let groups = offered(&palette, workspace);
        let places: Vec<usize> = groups.iter().flat_map(|group| group.places.clone()).collect();
        for group in &groups {
            prop_assert!(!group.places.is_empty(), "{} over nothing", group.heading);
            prop_assert!(group.places.windows(2).all(|two| two[0] < two[1]));
            prop_assert_eq!(group.own, group.heading == YOURS);
        }
        prop_assert!(places.iter().all(|at| *at < palette.len()));
        let mut once = places.clone();
        once.dedup();
        prop_assert_eq!(once.len(), places.len(), "a brush offered twice");

        let came = super::super::presets::core().len();
        let own = |adds: bool| -> Vec<usize> {
            (came..palette.len())
                .filter(|at| !adds || palette[*at].0.add.is_some())
                .collect()
        };
        let yours = groups.iter().find(|group| group.own).map(|group| group.places.clone());
        if workspace == Workspace::Transform {
            let add = super::super::presets::groups()
                .find(|(group, _)| *group == "Add")
                .map(|(_, at)| at.collect::<Vec<usize>>());
            prop_assert_eq!(groups.first().map(|group| group.places.clone()), add);
            prop_assert_eq!(yours.unwrap_or_default(), own(true));
            prop_assert!(places.iter().all(|at| palette[*at].0.add.is_some()));
        } else {
            prop_assert_eq!(yours.unwrap_or_default(), own(false));
            prop_assert_eq!(places, (0..palette.len()).collect::<Vec<usize>>());
        }
    }
}
