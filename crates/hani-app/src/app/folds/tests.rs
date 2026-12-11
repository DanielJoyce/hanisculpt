// SPDX-License-Identifier: AGPL-3.0-only

//! Every block of the dock folds, and each workspace remembers which are
//! open (issue 270).

use hani_core::combine::BoolOp;
use proptest::prelude::*;

use super::super::BooleanMessage;
use super::super::maps::MapName;
use super::{Block, Hani};
use crate::message::{
    DockTab, LayersMessage, MapsMessage, Message, PanelSection, RackMessage, StudioMessage,
    Workspace,
};

fn app() -> Hani {
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    app.welcome = false;
    app
}

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
}

const TABS: [DockTab; 2] = [DockTab::Library, DockTab::Inspector];

/// What the dock draws on `tab` in the open workspace, as it is drawn: each
/// panel's section and whether it is open, BODIES under them last, and how
/// many blocks are controls no panel holds.
fn drawn(app: &Hani, tab: DockTab) -> (Vec<(PanelSection, bool)>, usize) {
    let mut panels = Vec::new();
    let mut controls = 0;
    for block in app.dock_blocks(app.desk.now, tab) {
        match block {
            Block::Panel(panel) => panels.push((panel.which, panel.open)),
            Block::Control(_) => controls += 1,
        }
    }
    let bodies = app.bodies_block();
    panels.push((bodies.which, bodies.open));
    (panels, controls)
}

/// Whether `which` is drawn open on whichever tab of the open workspace
/// has it.
fn open(app: &Hani, which: PanelSection) -> bool {
    TABS.into_iter()
        .flat_map(|tab| drawn(app, tab).0)
        .find(|(drawn, _)| *drawn == which)
        .unwrap_or_else(|| panic!("{which:?} is not drawn in {:?}", app.desk.now))
        .1
}

fn shut(app: &mut Hani, which: PanelSection) {
    if app.expanded[which as usize] {
        update(app, Message::SectionToggled(which));
    }
    assert!(!app.expanded[which as usize]);
}

/// A name for a brush or a map that is not taken yet, whatever earlier
/// tests left in the state folder.
fn fresh(stem: &str, taken: impl Fn(&str) -> bool) -> String {
    (0..).map(|n| format!("{stem} {n}")).find(|name| !taken(name)).expect("a free name")
}

/// Keep the brush in hand under a new name, as the Keep button does.
fn keep_a_brush(app: &mut Hani) {
    let name = fresh("Folds", |name| app.studio.presets.list.iter().any(|kept| kept.name == name));
    update(app, Message::Studio(StudioMessage::PresetNamed(name)));
    update(app, Message::Studio(StudioMessage::PresetSaved));
}

/// The panels each tab of each workspace has, in order, BODIES last, with
/// a brush of the user's kept and a body in the document; with SOFT JOINS
/// first in the Inspector while a folder's chip has asked for them.
fn expected(now: Workspace, tab: DockTab, joins: bool) -> Vec<PanelSection> {
    use PanelSection::*;
    let mut panels = match tab {
        DockTab::Library => match now {
            Workspace::Sculpt => vec![SculptBrushes, LinesAndStamps, AddBakedIn, Yours],
            Workspace::Transform => vec![ShapesAndCables, Yours, BodyCopies, Maps],
            Workspace::Paint => vec![Rack, PaintInHand],
            Workspace::Print => vec![Files, WithThePaint, PartingKeys],
        },
        DockTab::Inspector => {
            let mut sections = joins.then_some(Joins).into_iter().collect::<Vec<_>>();
            sections.push(Lighting);
            sections.extend(match now {
                Workspace::Sculpt => vec![
                    Brush, Stroke, Symmetry, Pattern, Form, Extract, Workbench, References, Detail,
                ],
                Workspace::Transform => vec![Add, Deform, Revolve, References, Detail],
                Workspace::Paint => vec![Layers, Coats, Brush, Stroke, Symmetry],
                Workspace::Print => vec![Detail, Filament],
            });
            sections
        }
    };
    panels.push(Bodies);
    panels
}

/// An application with a body cut from the one below it, so that a
/// folder's soft joins can be asked for, and a brush of the user's kept
/// that adds a shape, which is in both Sculpt's YOURS and Transform's.
/// Returns the folder, with Sculpt open.
fn furnished() -> (Hani, hani_core::NodeId) {
    let mut app = app();
    update(&mut app, Message::PrimitiveAdded(hani_core::PrimitiveKind::Cube));
    let first = app.doc.nodes()[0].id;
    update(&mut app, Message::BodySelected(first));
    update(&mut app, Message::Boolean(BooleanMessage::WithBelow(BoolOp::Cut)));
    let folder = app.doc.nodes()[0].id;
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    update(&mut app, Message::LibraryKey(0));
    keep_a_brush(&mut app);
    update(&mut app, Message::WorkspaceChosen(Workspace::Sculpt));
    // A brush in hand, not the part kept, which Sculpt took up.
    update(&mut app, Message::LibraryKey(0));
    (app, folder)
}

/// `PanelSection` indexes `Hani::expanded` and each workspace's memory of
/// it by `as usize`, so `ALL` must be in the order the variants are
/// declared; and no two have the same heading.
#[test]
fn every_section_is_its_own_place_and_heading() {
    for (at, which) in PanelSection::ALL.into_iter().enumerate() {
        assert_eq!(which as usize, at, "{which:?} is out of its place in ALL");
    }
    let mut titles = std::collections::HashSet::new();
    for which in PanelSection::ALL {
        assert!(titles.insert(which.title()), "two sections are headed {}", which.title());
    }
}

/// Walking every tab of every workspace: every block of the dock is a
/// panel with a heading that folds, but for the controls over and under
/// the brushes on Sculpt's and Transform's Library; each is drawn as it
/// starts, open but for the long ones and COATS; no heading is drawn
/// twice on one tab; and every section there is is drawn somewhere.
#[test]
fn every_block_of_the_dock_folds_in_every_workspace_and_tab() {
    let (mut app, folder) = furnished();
    let mut seen = vec![false; PanelSection::ALL.len()];
    let mut walk = |app: &mut Hani, joins: bool| {
        for now in Workspace::ALL {
            update(app, Message::WorkspaceChosen(now));
            for tab in TABS {
                update(app, Message::DockTabChosen(tab));
                let (panels, controls) = drawn(app, tab);
                let sections: Vec<PanelSection> = panels.iter().map(|(which, _)| *which).collect();
                assert_eq!(sections, expected(now, tab, joins), "{now:?}, {tab:?}");
                for (which, open) in panels {
                    assert_eq!(open, which.open_by_default(), "{which:?} in {now:?} began so");
                    seen[which as usize] = true;
                }
                // "+ Add a brush" over the brushes, and forgetting the one
                // lit under them, there only.
                let loose = match (now, tab) {
                    (Workspace::Sculpt | Workspace::Transform, DockTab::Library) => 1..=2,
                    _ => 0..=0,
                };
                assert!(loose.contains(&controls), "{controls} loose controls in {now:?}, {tab:?}");
            }
        }
    };
    walk(&mut app, false);
    // The chip of the folder that combines brings SOFT JOINS up, first in
    // the Inspector of whichever workspace is open.
    update(&mut app, Message::Boolean(BooleanMessage::Joins(folder)));
    walk(&mut app, true);
    // Sculpt with a shape to bake in in hand has its settings instead of
    // the brush's.
    update(&mut app, Message::WorkspaceChosen(Workspace::Sculpt));
    // In view, open: the chip puts them away.
    update(&mut app, Message::Boolean(BooleanMessage::Joins(folder)));
    assert_eq!(app.joins_shown(), None);
    let shapes = Workspace::Transform.palette_places().expect("the Add group").start;
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(shapes)));
    assert!(app.inserting(), "no shape in hand");
    let sections: Vec<PanelSection> =
        drawn(&app, DockTab::Inspector).0.into_iter().map(|(which, _)| which).collect();
    assert_eq!(
        sections,
        [PanelSection::Lighting, PanelSection::Add, PanelSection::Detail, PanelSection::Bodies]
    );
    assert!(!PanelSection::Coats.open_by_default(), "COATS starts shut");
    for which in PanelSection::ALL {
        assert!(seen[which as usize], "{which:?} is not drawn anywhere");
    }
}

/// A shut panel's heading is drawn alone: what it holds is not built.
/// Open, it is.
#[test]
fn a_shut_panel_draws_its_heading_alone() {
    let mut app = app();
    for which in PanelSection::ALL {
        shut(&mut app, which);
        assert!(!app.section(which, || panic!("{which:?} built what it holds, shut")).open);
        update(&mut app, Message::SectionToggled(which));
        let built = std::cell::Cell::new(false);
        let panel = app.section(which, || {
            built.set(true);
            iced::widget::Space::new().into()
        });
        assert!(panel.open && built.get(), "{which:?} open did not build what it holds");
    }
}

/// One step a user takes in the dock: a workspace chosen, a tab chosen,
/// or a heading pressed, the `at`th of those drawn on the tab forward.
#[derive(Debug, Clone)]
enum Step {
    Workspace(usize),
    Tab(bool),
    Heading(usize),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        (0..Workspace::ALL.len()).prop_map(Step::Workspace),
        any::<bool>().prop_map(Step::Tab),
        (0..64usize).prop_map(Step::Heading),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// Whatever headings are pressed, in whatever workspaces and on
    /// whichever tab, every workspace draws each of its panels open or
    /// shut as its own presses left it, and as no other workspace's did.
    #[test]
    fn each_workspace_keeps_its_own_open_panels(steps in prop::collection::vec(step(), 1..40)) {
        let mut app = app();
        let mut model: [Vec<bool>; Workspace::ALL.len()] =
            std::array::from_fn(|_| PanelSection::ALL.map(PanelSection::open_by_default).to_vec());
        let mut tab = DockTab::Library;
        for step in steps {
            match step {
                Step::Workspace(at) => {
                    update(&mut app, Message::WorkspaceChosen(Workspace::ALL[at]));
                }
                Step::Tab(library) => {
                    tab = if library { DockTab::Library } else { DockTab::Inspector };
                    update(&mut app, Message::DockTabChosen(tab));
                }
                Step::Heading(at) => {
                    let panels = drawn(&app, tab).0;
                    let (which, _) = panels[at % panels.len()];
                    update(&mut app, Message::SectionToggled(which));
                    let now = app.desk.now as usize;
                    model[now][which as usize] = !model[now][which as usize];
                }
            }
            let now = app.desk.now;
            for tab in TABS {
                for (which, open) in drawn(&app, tab).0 {
                    prop_assert_eq!(open, model[now as usize][which as usize],
                        "{:?} in {:?}", which, now);
                }
            }
        }
        for now in Workspace::ALL {
            update(&mut app, Message::WorkspaceChosen(now));
            for tab in TABS {
                for (which, open) in drawn(&app, tab).0 {
                    prop_assert_eq!(open, model[now as usize][which as usize],
                        "{:?} in {:?}, at the end", which, now);
                }
            }
        }
    }
}

/// A body added opens BODIES in the workspace it was added in, and only
/// there; choosing a body opens nothing.
#[test]
fn a_body_added_opens_bodies_where_it_was_added() {
    let mut app = app();
    shut(&mut app, PanelSection::Bodies);
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    shut(&mut app, PanelSection::Bodies);
    let first = app.doc.nodes()[0].id;
    update(&mut app, Message::BodySelected(first));
    assert!(!open(&app, PanelSection::Bodies), "choosing a body opened BODIES");
    update(&mut app, Message::PrimitiveAdded(hani_core::PrimitiveKind::Cube));
    assert!(open(&app, PanelSection::Bodies), "a body added left BODIES shut");
    update(&mut app, Message::WorkspaceChosen(Workspace::Sculpt));
    assert!(!open(&app, PanelSection::Bodies), "BODIES opened in another workspace");
}

/// A layer added opens LAYERS.
#[test]
fn a_layer_added_opens_layers() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    shut(&mut app, PanelSection::Layers);
    let layers = app.doc.active_volume().layers().len();
    update(&mut app, Message::Layers(LayersMessage::Added));
    assert_eq!(app.doc.active_volume().layers().len(), layers + 1, "no layer was added");
    assert!(open(&app, PanelSection::Layers), "a layer added left LAYERS shut");
}

/// A brush kept opens YOURS; a brush picked by its key from a shut group
/// is in hand, and the group stays shut.
#[test]
fn a_brush_kept_opens_yours_and_a_key_picks_from_a_shut_group() {
    let mut app = app();
    keep_a_brush(&mut app);
    shut(&mut app, PanelSection::Yours);
    keep_a_brush(&mut app);
    assert!(open(&app, PanelSection::Yours), "a brush kept left YOURS shut");

    shut(&mut app, PanelSection::SculptBrushes);
    update(&mut app, Message::LibraryKey(2));
    let now = app.preset_now(String::new());
    let palette = app.studio.presets.palette();
    assert_eq!(Hani::lit(&palette, &now), Some(2), "the key did not pick from a shut SCULPT");
    assert!(!open(&app, PanelSection::SculptBrushes), "picking a brush opened SCULPT");
}

/// A map taken in opens DISPLACEMENT MAPS.
#[test]
fn a_map_taken_in_opens_the_maps() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    shut(&mut app, PanelSection::Maps);
    let name = fresh("Folds", |name| app.inserts.maps.iter().any(|map| map.as_str() == name));
    let name = MapName::new(&name).expect("a name");
    update(&mut app, Message::Maps(MapsMessage::Taken(Some(Ok(name)))));
    assert!(app.inserts.maps.contains(&name), "the map was not taken in");
    assert!(open(&app, PanelSection::Maps), "a map taken in left DISPLACEMENT MAPS shut");
}

/// A paint put on the rack opens RACK; one that was on it already, which
/// adds no row, does not.
#[test]
fn a_paint_put_on_the_rack_opens_the_rack() {
    let mut app = app();
    update(&mut app, Message::WorkspaceChosen(Workspace::Paint));
    shut(&mut app, PanelSection::Rack);
    let paints = app.painting.rack.rack().paints.len();
    for at in 0.. {
        update(&mut app, Message::Rack(RackMessage::Added(at)));
        if app.painting.rack.rack().paints.len() > paints {
            break;
        }
        assert!(!open(&app, PanelSection::Rack), "a paint already on the rack opened RACK");
    }
    assert!(open(&app, PanelSection::Rack), "a paint put on the rack left RACK shut");
}

/// The chip of a folder that combines brings its soft joins into view,
/// SOFT JOINS opened if it was left shut; pressed with them in view, open,
/// it puts them away.
#[test]
fn the_joins_chip_opens_a_shut_soft_joins() {
    let (mut app, folder) = furnished();
    update(&mut app, Message::WorkspaceChosen(Workspace::Transform));
    let chip = |app: &mut Hani| update(app, Message::Boolean(BooleanMessage::Joins(folder)));
    update(&mut app, Message::DockTabChosen(DockTab::Library));
    shut(&mut app, PanelSection::Joins);
    chip(&mut app);
    assert_eq!(app.joins_shown(), Some(folder));
    assert!(open(&app, PanelSection::Joins), "the chip left SOFT JOINS shut");
    // In view and open: put away.
    chip(&mut app);
    assert_eq!(app.joins_shown(), None);
    // Up, then shut by its heading: the chip opens it, not puts it away.
    chip(&mut app);
    shut(&mut app, PanelSection::Joins);
    chip(&mut app);
    assert_eq!(app.joins_shown(), Some(folder), "the chip put away a shut SOFT JOINS");
    assert!(open(&app, PanelSection::Joins));
}
