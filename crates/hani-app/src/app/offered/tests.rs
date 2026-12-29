// SPDX-License-Identifier: AGPL-3.0-only

//! What the brush grid offers, workspace by workspace. Issue 267: the
//! user's own brushes were not offered in Transform, one made there
//! included.

use proptest::prelude::*;

use super::*;
use crate::app::Hani;
use crate::app::presets::{GROUPS, Presets, core};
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
    app.lit().map(|at| palette[at].0.name.clone())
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
    let came = core().len();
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

/// The ticket names parts of every kind, and the Add group holds cables,
/// a hung cable and maps besides shapes. Each is kept in Transform under a
/// name of its own, as the ticket's road keeps Ball 2: Save as new, Keep.
/// All three are offered under "Yours", by name, and a press on each
/// leaves a part in hand in Transform.
#[test]
fn a_cable_and_a_map_of_your_own_are_offered_in_transform() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    for (came, kept) in [("Cable", "Cable 2"), ("Hung cable", "Hung cable 2"), ("Stud", "Stud 2")] {
        let place = at(&app, came);
        update(&mut app, Message::Studio(StudioMessage::PresetChosen(place)));
        update(&mut app, Message::Keep(KeepMessage::SaveAsOpened));
        assert_eq!(app.kept_as.naming.as_deref(), Some(kept));
        update(&mut app, Message::Keep(KeepMessage::SaveAsKept));
        assert_eq!(app.status, format!("brush kept: {kept}"));
    }
    let palette = app.studio.presets.palette();
    let shown: Vec<String> = yours(&app)
        .unwrap_or_default()
        .into_iter()
        .map(|place| palette[place].0.name.clone())
        .collect();
    assert_eq!(shown, ["Cable 2", "Hung cable 2", "Stud 2"]);
    for kept in &shown {
        let place = at(&app, kept);
        update(&mut app, Message::Studio(StudioMessage::PresetChosen(place)));
        assert_eq!(app.desk.now, Workspace::Transform, "a press on {kept}");
        assert!(app.inserting(), "no part in hand after a press on {kept}");
    }
}

/// A palette of the user's own brushes, of every kind: a sculpting brush
/// (`Preset::plain`), an empty insert brush, or a copy of any brush that
/// came with the application (a sculpting brush, a stamp, Simple shapes, a
/// cable, a hung cable, a map), kept under a name of its own or under the
/// name of one that came (saved over it). Lifted from the review of pull
/// request 328. Beside the palette, by name, whether the user's brush
/// adds, worked out from how it was drawn and not from its settings: an
/// insert brush adds, and a copy adds when what it copies is in the Add
/// group.
fn palettes() -> impl Strategy<Value = (Presets, Vec<(String, bool)>)> {
    let came = core();
    let brush = (0usize..4, 0..came.len(), 0..came.len(), "[a-zA-Z0-9 ]{1,8}");
    prop::collection::vec(brush, 0..20).prop_map(move |drawn| {
        let mut presets = Presets::default();
        let mut adds: Vec<(String, bool)> = Vec::new();
        for (how, of, over, name) in drawn {
            let name = format!("Z{name}");
            let (preset, add) = match how {
                0 => (Preset::plain(&name), false),
                1 => (Preset::insert_brush(&name), true),
                2 => (Preset { name, ..came[of].clone() }, in_add(&came[of].name)),
                _ => {
                    let name = came[over].name.clone();
                    (Preset { name, ..came[of].clone() }, in_add(&came[of].name))
                }
            };
            adds.retain(|(held, _)| *held != preset.name);
            adds.push((preset.name.clone(), add));
            presets.put(preset);
        }
        (presets, adds)
    })
}

/// The names of a group that came with the application.
fn names_in(heading: &str) -> Vec<String> {
    let (_, names) = GROUPS.iter().find(|(group, _)| *group == heading).expect("a group");
    names.iter().map(|name| (*name).to_string()).collect()
}

fn in_add(name: &str) -> bool {
    names_in("Add").iter().any(|held| held == name)
}

fn workspaces() -> impl Strategy<Value = Workspace> {
    prop::sample::select(Workspace::ALL.to_vec())
}

/// What the property test's oracle rests on: the brushes that came with
/// the application and add are the Add group's, all of it.
#[test]
fn the_brushes_that_came_and_add_are_the_add_group() {
    let adding: Vec<String> = core()
        .iter()
        .filter(|preset| preset.add.is_some())
        .map(|preset| preset.name.clone())
        .collect();
    assert_eq!(adding, names_in("Add"));
}

proptest! {
    /// Whatever the user has kept and whichever workspace is open, read
    /// back by name: in Transform the Add group, and under "Yours" exactly
    /// the user's own that add (a brush saved over one that came stays in
    /// its group), in the order of their names; elsewhere every group and
    /// every brush of the user's. No heading over nothing, and no place
    /// offered twice.
    #[test]
    fn what_is_offered_is_what_belongs(
        (presets, adds) in palettes(),
        workspace in workspaces(),
    ) {
        let palette = presets.palette();
        let groups = offered(&palette, workspace);
        let mut places: Vec<usize> = groups.iter().flat_map(|group| group.places.clone()).collect();
        prop_assert!(places.iter().all(|at| *at < palette.len()));
        let count = places.len();
        places.sort_unstable();
        places.dedup();
        prop_assert_eq!(places.len(), count, "a brush offered twice");
        for group in &groups {
            prop_assert!(!group.places.is_empty(), "{} over nothing", group.heading);
            prop_assert_eq!(group.own, group.heading == YOURS);
        }
        let got: Vec<(bool, Vec<String>)> = groups
            .iter()
            .map(|group| {
                let names = group.places.iter().map(|at| palette[*at].0.name.clone()).collect();
                (group.own, names)
            })
            .collect();

        let came: Vec<&str> = GROUPS.iter().flat_map(|(_, names)| names.iter().copied()).collect();
        let parts = workspace == Workspace::Transform;
        let adding = |name: &str| adds.iter().any(|(held, add)| held == name && *add);
        let own: Vec<String> = presets
            .list
            .iter()
            .map(|preset| preset.name.clone())
            .filter(|name| !came.contains(&name.as_str()))
            .filter(|name| !parts || adding(name))
            .collect();
        let mut want: Vec<(bool, Vec<String>)> = if parts {
            vec![(false, names_in("Add"))]
        } else {
            GROUPS.iter().map(|(heading, _)| (false, names_in(heading))).collect()
        };
        if !own.is_empty() {
            want.push((true, own));
        }
        prop_assert_eq!(got, want);
    }
}

/// Issue 329: a sculpting brush is not kept in Transform, which would not
/// show it, by any road, and the name typed stays; with a part in hand it
/// is. In Sculpt it is kept, and in Transform it is not offered to be
/// forgotten, since no tile there is it.
#[test]
fn a_sculpting_brush_is_not_kept_or_forgotten_in_transform() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    assert!(!app.keeps_here() && !app.inserting());
    update(&mut app, Message::Studio(StudioMessage::PresetNamed("Mine".into())));
    update(&mut app, Message::Studio(StudioMessage::PresetSaved));
    assert_eq!(app.status, "a brush kept in Transform is one that adds");
    assert_eq!(app.studio.preset_name, "Mine");
    update(&mut app, Message::Keep(KeepMessage::SaveAsOpened));
    update(&mut app, Message::Keep(KeepMessage::SaveAsKept));
    assert_eq!(app.status, "a brush kept in Transform is one that adds");
    update(&mut app, Message::Keep(KeepMessage::SaveAsClosed));
    assert!(app.studio.presets.list.is_empty());
    drop(app.palette_blocks());

    update(&mut app, Message::RailChosen(Rail::Place));
    assert!(app.keeps_here());
    update(&mut app, Message::Studio(StudioMessage::PresetSaved));
    assert_eq!(app.status, "brush kept: Mine");
    assert_eq!(app.forgettable(), Some(at(&app, "Mine")));

    update(&mut app, Message::WorkspaceChosen(Workspace::Sculpt));
    let draw = at(&app, "Draw");
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(draw)));
    assert_eq!(app.forgettable(), None);
    update(&mut app, Message::Studio(StudioMessage::PresetNamed("Gouge".into())));
    update(&mut app, Message::Studio(StudioMessage::PresetSaved));
    assert_eq!(app.forgettable(), Some(at(&app, "Gouge")));
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    assert_eq!(app.lit(), Some(at(&app, "Gouge")), "Gouge is not in hand in Transform");
    assert_eq!(app.forgettable(), None);
}
