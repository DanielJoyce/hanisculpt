// SPDX-License-Identifier: AGPL-3.0-only

//! Every block of the dock folds, and each workspace remembers which are
//! open (issue 270).

use hani_core::combine::BoolOp;
use proptest::prelude::*;

use super::super::BooleanMessage;
use super::super::Insert;
use super::super::maps::MapName;
use super::super::studio::TILES_BUILT;
use super::{Block, Hani};
use crate::app::KeepMessage;
use crate::app::{
    AddMessage, DockTab, DocumentMessage, KeysMessage, LayersMessage, MapsMessage, ModelsMessage,
    OutlinerMessage, PanelSection, RackMessage, Rail, RevolveMessage, StudioMessage, Workspace,
    WorkspaceMessage,
};
use crate::message::{Message, PointerButton, PointerEvent};

fn app() -> Hani {
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    app.page = None;
    app
}

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
}

/// The tabs of the open workspace: four, or three in Print.
fn tabs(app: &Hani) -> &'static [DockTab] {
    DockTab::of(app.desk.now)
}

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
    tabs(app)
        .iter()
        .flat_map(|tab| drawn(app, *tab).0)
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
/// a brush of the user's kept and a body in the document, and in hand
/// Sculpt's first brush, which is on the field, Paint's brush, and in
/// Transform the brush kept, a shape of Simple shapes', whose PLACE and
/// MODELS are up (issue 270, piece 3b); with SOFT
/// JOINS first on the Model tab (Layers in Paint) while a folder's chip has
/// asked for them. What the Tool tab has with something else in hand is in
/// `every_thing_in_hand`.
fn expected(now: Workspace, tab: DockTab, joins: bool) -> Vec<PanelSection> {
    use PanelSection::*;
    let mut panels = match tab {
        DockTab::Pick => match now {
            Workspace::Sculpt => vec![SculptBrushes, LinesAndStamps, AddBakedIn, Yours],
            Workspace::Transform => vec![ShapesAndCables, Yours, BodyCopies, Maps, Revolve],
            // RACK and PAINT IN HAND until issue 270, piece 4, which took
            // PAINT IN HAND to the Tool tab: the Pick tab is the rack.
            Workspace::Paint => vec![Rack],
            // PARTING KEYS was between WITH THE PAINT and FILAMENT until
            // issue 270, piece 3c: it is PARTING KEY on Transform's Tool tab
            // while Part is in hand now (`every_thing_in_hand`). CHECK and
            // SLICER AND PRINTER are piece 5's; the tests are the desktop
            // build's, which draws the second (`app/in_browser.rs`).
            Workspace::Print => vec![Files, WithThePaint, Check, SlicerAndPrinter, Filament],
        },
        DockTab::Tool => match now {
            Workspace::Sculpt => {
                vec![Size, Falloff, Effect, Tip, Stroke, Symmetry, Pattern, Workbench]
            }
            Workspace::Transform => vec![Place, Models, Symmetry],
            // PAINT IN HAND and TOUCH first since issue 270, piece 4: the
            // paint brush is what is in hand here.
            Workspace::Paint => {
                vec![PaintInHand, Touch, Size, Falloff, Stroke, Symmetry, Pattern]
            }
            Workspace::Print => panic!("Print has no Tool tab"),
        },
        DockTab::Model => {
            let mut sections = joins.then_some(Joins).into_iter().collect::<Vec<_>>();
            sections.extend(match now {
                // STRUCTURE in Sculpt too since issue 345, shut there.
                Workspace::Sculpt | Workspace::Transform => {
                    vec![Structure, Combine, Reshape, HollowAndExtract, Resolution, SizeAndFacing]
                }
                // LAYERS and COATS until issue 270, piece 4, which made
                // FILM out of LAYERS and VARNISH out of COATS, each after
                // the one it came from.
                Workspace::Paint => vec![Layers, Film, Coats, Varnish],
                Workspace::Print => {
                    vec![Structure, Combine, HollowAndExtract, Resolution, SizeAndFacing]
                }
            });
            sections
        }
        DockTab::Scene => vec![Lighting, UnpaintedMaterial, References, Display],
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
    update(
        &mut app,
        Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
    );
    let first = app.doc.nodes()[0].id;
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(first)));
    update(&mut app, Message::Boolean(BooleanMessage::WithBelow(BoolOp::Cut)));
    let folder = app.doc.nodes()[0].id;
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    update(&mut app, Message::Keys(KeysMessage::Library(0)));
    keep_a_brush(&mut app);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    // A brush in hand, not the part kept, which Sculpt took up.
    update(&mut app, Message::Keys(KeysMessage::Library(0)));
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
/// the brushes on Sculpt's and Transform's Pick tab, and the head row (Save,
/// Save as new, Revert) over the panels on Sculpt's and Paint's Tool tab
/// with a brush in hand; each is drawn as it
/// starts in that workspace; no heading is drawn twice on one tab; the tab
/// is the one chosen, and Print refuses a Tool tab it has not got; and
/// every section there is is drawn somewhere.
#[test]
fn every_block_of_the_dock_folds_in_every_workspace_and_tab() {
    let (mut app, folder) = furnished();
    let mut seen = vec![false; PanelSection::ALL.len()];
    let mut walk = |app: &mut Hani, joins: bool| {
        for now in Workspace::ALL {
            update(app, Message::Workspace(WorkspaceMessage::Chosen(now)));
            assert_eq!(
                tabs(app).len(),
                if now == Workspace::Print { 3 } else { 4 },
                "{now:?}'s tabs"
            );
            for tab in DockTab::ALL {
                update(app, Message::Workspace(WorkspaceMessage::TabChosen(tab)));
                let forward = app.desk.memory[now as usize].tab;
                if !tabs(app).contains(&tab) {
                    assert_ne!(forward, tab, "{now:?} brought forward a {tab:?} tab it has not");
                    continue;
                }
                assert_eq!(forward, tab, "{now:?} did not bring {tab:?} forward");
                let (panels, controls) = drawn(app, tab);
                let sections: Vec<PanelSection> = panels.iter().map(|(which, _)| *which).collect();
                assert_eq!(sections, expected(now, tab, joins), "{now:?}, {tab:?}");
                let mut headings = std::collections::HashSet::new();
                for (which, open) in panels {
                    assert!(
                        headings.insert(which as usize),
                        "{which:?} twice on {now:?}'s {tab:?}"
                    );
                    assert_eq!(open, which.open_by_default(now), "{which:?} in {now:?} began so");
                    seen[which as usize] = true;
                }
                // "+ Add a brush" over the brushes, and forgetting the one
                // lit under them, there only; and the head row over the
                // brush's panels.
                let loose = match (now, tab) {
                    (Workspace::Sculpt | Workspace::Transform, DockTab::Pick) => 1..=2,
                    (Workspace::Sculpt | Workspace::Paint, DockTab::Tool) => 1..=1,
                    _ => 0..=0,
                };
                assert!(loose.contains(&controls), "{controls} loose controls in {now:?}, {tab:?}");
            }
        }
    };
    walk(&mut app, false);
    // The chip of the folder that combines brings SOFT JOINS up, first on
    // the Model tab (Layers in Paint) of whichever workspace is open.
    update(&mut app, Message::Boolean(BooleanMessage::Joins(folder)));
    walk(&mut app, true);
    // Sculpt with a shape to bake in in hand has its settings instead of
    // the brush's.
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    // The walk left Sculpt on its Scene tab, where the joins are out of
    // view: the chip brings the Model tab forward and leaves them up.
    update(&mut app, Message::Boolean(BooleanMessage::Joins(folder)));
    assert_eq!(app.joins_shown(), Some(folder));
    assert_eq!(app.desk.memory[Workspace::Sculpt as usize].tab, DockTab::Model);
    // In view, open: the chip puts them away.
    update(&mut app, Message::Boolean(BooleanMessage::Joins(folder)));
    assert_eq!(app.joins_shown(), None);
    let shapes = Workspace::Transform.palette_places().expect("the Add group").start;
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(shapes)));
    assert!(app.inserting(), "no shape in hand");
    let sections: Vec<PanelSection> =
        drawn(&app, DockTab::Tool).0.into_iter().map(|(which, _)| which).collect();
    assert_eq!(
        sections,
        [PanelSection::Place, PanelSection::Models, PanelSection::Workbench, PanelSection::Bodies]
    );
    // The Model tab is the same with a shape in hand: RESOLUTION, which was
    // beside ADD on the Inspector, is there.
    let model: Vec<PanelSection> =
        drawn(&app, DockTab::Model).0.into_iter().map(|(which, _)| which).collect();
    assert_eq!(model, expected(Workspace::Sculpt, DockTab::Model, false));
    for now in Workspace::ALL {
        assert!(!PanelSection::Coats.open_by_default(now), "COATS starts shut");
        // VARNISH, out of COATS, starts shut as it did (issue 270, piece 4).
        assert!(!PanelSection::Varnish.open_by_default(now), "VARNISH starts shut");
    }
    // MASK and CUT, drawn with the mask and the cut in hand.
    for (_, _, messages, _, _) in every_thing_in_hand() {
        let mut holding = self::app();
        for message in messages {
            update(&mut holding, message);
        }
        for (which, _) in drawn(&holding, DockTab::Tool).0 {
            seen[which as usize] = true;
        }
    }
    for which in PanelSection::ALL {
        assert!(seen[which as usize], "{which:?} is not drawn anywhere");
    }
}

/// Where a preset that came with the application stands on the palette.
fn palette_place(name: &str) -> usize {
    super::super::presets::core()
        .iter()
        .position(|preset| preset.name == name)
        .unwrap_or_else(|| panic!("no {name} came with the application"))
}

/// Each thing that can be in hand in Sculpt, Transform and Paint, how it is taken up
/// from a new window, and the Tool tab's panels with it in hand, in order,
/// BODIES last, and how many loose blocks are over them (the head row).
#[allow(clippy::type_complexity)]
fn every_thing_in_hand() -> Vec<(&'static str, Workspace, Vec<Message>, Vec<PanelSection>, usize)> {
    use PanelSection::*;
    let sculpt = |also: Vec<Message>| {
        let mut messages = vec![
            Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)),
            Message::Keys(KeysMessage::Library(0)),
        ];
        messages.extend(also);
        messages
    };
    let transform = |also: Vec<Message>| {
        let mut messages = vec![Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform))];
        messages.extend(also);
        messages
    };
    let chosen = |name: &str| Message::Studio(StudioMessage::PresetChosen(palette_place(name)));
    let shapes = Workspace::Transform.palette_places().expect("the Add group").start;
    // The body of a new window, which each row starts from.
    let body = app().doc.active();
    vec![
        (
            "a brush on the field",
            Workspace::Sculpt,
            sculpt(vec![]),
            vec![Size, Falloff, Effect, Tip, Stroke, Symmetry, Pattern, Workbench, Bodies],
            1,
        ),
        (
            "a line",
            Workspace::Sculpt,
            sculpt(vec![chosen("Long line")]),
            vec![Size, Falloff, Effect, Tip, Stroke, Symmetry, Pattern, Workbench, Bodies],
            1,
        ),
        (
            "a stamp",
            Workspace::Sculpt,
            sculpt(vec![chosen("Rivets")]),
            vec![Size, Falloff, Stroke, Symmetry, Pattern, Workbench, Bodies],
            1,
        ),
        (
            "the stamp switched on",
            Workspace::Sculpt,
            sculpt(vec![Message::Studio(StudioMessage::StampToggled(true))]),
            vec![Size, Falloff, Stroke, Symmetry, Pattern, Workbench, Bodies],
            1,
        ),
        (
            "Move",
            Workspace::Sculpt,
            sculpt(vec![Message::RailChosen(Rail::Move)]),
            vec![Size, Falloff, Stroke, Symmetry, Pattern, Workbench, Bodies],
            1,
        ),
        (
            "the mask",
            Workspace::Sculpt,
            sculpt(vec![Message::RailChosen(Rail::Mask)]),
            vec![Size, Falloff, Stroke, Symmetry, Pattern, Mask, Workbench, Bodies],
            0,
        ),
        // CUT was between PATTERN and WORKBENCH, with Ring or Line, until
        // issue 270, piece 3c: Sculpt's cut carves and has nothing left to
        // set, so it has no panel. The ring is Part's, in Transform.
        (
            "the cut",
            Workspace::Sculpt,
            sculpt(vec![Message::RailChosen(Rail::Cut)]),
            vec![Size, Falloff, Stroke, Symmetry, Pattern, Workbench, Bodies],
            1,
        ),
        // Simple shapes is an insert brush: its five shapes are MODELS's
        // row, as they were a row of ADD's (issue 270, piece 3b).
        (
            "a shape to bake in",
            Workspace::Sculpt,
            sculpt(vec![Message::Studio(StudioMessage::PresetChosen(shapes))]),
            vec![Place, Models, Workbench, Bodies],
            0,
        ),
        // One of the user's insert brushes, new and with no model yet: its
        // models are MODELS (issue 270, piece 3b).
        (
            "a brush of the user's own to bake in",
            Workspace::Sculpt,
            sculpt(vec![
                Message::Studio(StudioMessage::PresetNamed("Bake in, of the tab".to_string())),
                Message::Models(ModelsMessage::NewBrush),
            ]),
            vec![Place, Models, Workbench, Bodies],
            0,
        ),
        // The shape stays held, and the tab is the mask's or the cut's, as
        // the rail is: issue 270, piece 3a, the review's first finding.
        (
            "a shape held, then the mask",
            Workspace::Sculpt,
            sculpt(vec![
                Message::Studio(StudioMessage::PresetChosen(shapes)),
                Message::RailChosen(Rail::Mask),
            ]),
            vec![Size, Falloff, Stroke, Symmetry, Pattern, Mask, Workbench, Bodies],
            0,
        ),
        (
            "a shape held, then the cut",
            Workspace::Sculpt,
            sculpt(vec![
                Message::Studio(StudioMessage::PresetChosen(shapes)),
                Message::RailChosen(Rail::Cut),
            ]),
            // CUT was here too until piece 3c, as above.
            vec![Size, Falloff, Stroke, Symmetry, Pattern, Workbench, Bodies],
            1,
        ),
        (
            "the paint brush",
            Workspace::Paint,
            vec![Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint))],
            // PAINT IN HAND, from the Pick tab, and TOUCH, out of it, first
            // since issue 270, piece 4, under the head row (the one loose
            // block).
            vec![PaintInHand, Touch, Size, Falloff, Stroke, Symmetry, Pattern, Bodies],
            1,
        ),
        (
            "the mask in Paint",
            Workspace::Paint,
            vec![
                Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)),
                Message::RailChosen(Rail::Mask),
            ],
            // PAINT IN HAND, whose *Coat the body* honours the mask (the
            // review of pull request 354), and not TOUCH, which goes with
            // the paint brush as the head row does.
            vec![PaintInHand, Size, Falloff, Stroke, Symmetry, Pattern, Mask, Bodies],
            0,
        ),
        // Transform (issue 270, piece 3b): PLACE and MODELS while a part
        // is in hand, SYMMETRY last always, and nothing for the gizmo or
        // the revolve's axis, which keep no settings of their own.
        ("the gizmo", Workspace::Transform, transform(vec![]), vec![Symmetry, Bodies], 0),
        // Part (issue 270, piece 3c): PART and PARTING KEY before SYMMETRY,
        // and with a part in hand before it, Part puts the part down and
        // PLACE goes with it.
        (
            "Part",
            Workspace::Transform,
            transform(vec![Message::RailChosen(Rail::Part)]),
            vec![Part, PartingKey, Symmetry, Bodies],
            0,
        ),
        (
            "a cable, then Part",
            Workspace::Transform,
            transform(vec![chosen("Cable"), Message::RailChosen(Rail::Part)]),
            vec![Part, PartingKey, Symmetry, Bodies],
            0,
        ),
        (
            "the revolve's axis",
            Workspace::Transform,
            transform(vec![Message::Revolve(RevolveMessage::Armed(true))]),
            vec![Symmetry, Bodies],
            0,
        ),
        (
            "a shape in Transform",
            Workspace::Transform,
            transform(vec![Message::Studio(StudioMessage::PresetChosen(shapes))]),
            vec![Place, Models, Symmetry, Bodies],
            0,
        ),
        (
            "a cable",
            Workspace::Transform,
            transform(vec![chosen("Cable")]),
            vec![Place, Symmetry, Bodies],
            0,
        ),
        (
            "a hung cable",
            Workspace::Transform,
            transform(vec![chosen("Hung cable")]),
            vec![Place, Symmetry, Bodies],
            0,
        ),
        // A map has PLACE with the keeping row alone, as ADD had.
        (
            "a map",
            Workspace::Transform,
            transform(vec![chosen("Stud")]),
            vec![Place, Symmetry, Bodies],
            0,
        ),
        (
            "a copy of a body",
            Workspace::Transform,
            transform(vec![Message::Add(AddMessage::Chosen(Some(Insert::Body(body))))]),
            vec![Place, Symmetry, Bodies],
            0,
        ),
        (
            "a brush of the user's own",
            Workspace::Transform,
            transform(vec![
                Message::Studio(StudioMessage::PresetNamed("Set down, of the tab".to_string())),
                Message::Models(ModelsMessage::NewBrush),
            ]),
            vec![Place, Models, Symmetry, Bodies],
            0,
        ),
        // From a file and not by *Add body*: the library is the process's,
        // and the new window's ball kept by *Add body* would come back to
        // another test under the name it was kept by here. A gear of its
        // own size is bytes no other test keeps.
        (
            "a model taken in",
            Workspace::Transform,
            transform(vec![
                Message::Studio(StudioMessage::PresetNamed("Taken in, of the tab".to_string())),
                Message::Models(ModelsMessage::NewBrush),
                Message::Models(ModelsMessage::FileTaken(Some(Ok(super::super::models::keep(
                    "Gear of the tab's tests",
                    super::super::models::tests::gear_obj(19, 7.0, 11.0, 3.5).as_bytes(),
                    "obj",
                )
                .expect("the gear kept"))))),
            ]),
            vec![Place, Models, Symmetry, Bodies],
            0,
        ),
    ]
}

/// With each thing in hand, the Tool tab draws the panels it has, each as
/// it starts, and the head row exactly when the brush's panel drew it: for
/// any tool but the mask, and not while a part is the brush in hand, when
/// there was no brush's panel (issue 270, piece 3a). Transform has no head
/// row: with a part in hand the keeping row is PLACE's, first, as it was
/// ADD's (piece 3b).
#[test]
fn the_tool_tab_follows_what_is_in_hand() {
    for (what, now, messages, want, loose) in every_thing_in_hand() {
        let mut app = app();
        for message in messages {
            update(&mut app, message);
        }
        assert_eq!(app.desk.now, now, "{what}");
        update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Tool)));
        let (panels, controls) = drawn(&app, DockTab::Tool);
        let sections: Vec<PanelSection> = panels.iter().map(|(which, _)| *which).collect();
        assert_eq!(sections, want, "with {what} in hand");
        for (which, open) in panels {
            assert_eq!(open, which.open_by_default(now), "{which:?} with {what} began so");
        }
        assert_eq!(controls, loose, "loose blocks with {what} in hand");
        let headed = now != Workspace::Transform && !app.holding_a_part();
        assert_eq!(
            controls == 1,
            app.keeping_bar().is_some() && headed,
            "the head row with {what} in hand is not the keeping bar's"
        );
    }
}

/// The Tool tab's MASK lays out each of the Space card's controls but
/// *Show mask*, whose home in the dock is DISPLAY on the Scene tab; and
/// that switch is there.
#[test]
fn the_dock_s_mask_is_the_card_s_but_show_mask() {
    let mut app = app();
    update(&mut app, Message::RailChosen(Rail::Mask));
    let mask = app
        .tool_tab(app.desk.now)
        .into_iter()
        .find_map(|block| match block {
            Block::Panel(panel) if panel.which == PanelSection::Mask => Some(panel),
            _ => None,
        })
        .expect("MASK on the Tool tab with the mask in hand");
    assert!(mask.open, "MASK starts open");
    assert_eq!(mask.listed, Some(app.mask_controls(true).len() - 1), "MASK is not the card's");
    drop(mask);
    update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Scene)));
    assert!(drawn(&app, DockTab::Scene).0.contains(&(PanelSection::Display, false)));
}

/// What BRUSH was starts as it was: SIZE and FALLOFF open, as BRUSH was,
/// and EFFECT shut, as *What it does* was (issue 270, piece 3a, the lead's
/// second round). TIP starts open: before piece 3a *Picture across the
/// tip* sat in the open BRUSH, and TIP shut put it a press further away
/// (pull request 347's review, mended in piece 3b).
#[test]
fn what_brush_was_starts_as_it_was() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(&mut app, Message::Keys(KeysMessage::Library(0)));
    update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Tool)));
    let panels = drawn(&app, DockTab::Tool).0;
    for want in [
        (PanelSection::Size, true),
        (PanelSection::Falloff, true),
        (PanelSection::Effect, false),
        (PanelSection::Tip, true),
    ] {
        assert!(panels.contains(&want), "{want:?} in {panels:?}");
    }
}

/// MASK shut stays shut while another tool is taken up and the mask taken
/// up again: the panel is left as it was, not opened afresh (issue 270,
/// piece 3a). The walk below says it of any steps; this says it of these.
#[test]
fn mask_shut_stays_shut_over_another_tool() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(&mut app, Message::RailChosen(Rail::Mask));
    update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Tool)));
    assert!(open(&app, PanelSection::Mask), "MASK starts open");
    shut(&mut app, PanelSection::Mask);
    update(&mut app, Message::RailChosen(Rail::Brush));
    assert_eq!(app.tool, super::super::Tool::Sculpt);
    assert!(!drawn(&app, DockTab::Tool).0.iter().any(|(which, _)| *which == PanelSection::Mask));
    update(&mut app, Message::RailChosen(Rail::Mask));
    assert!(!open(&app, PanelSection::Mask), "MASK opened again");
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

/// One step a user takes in the dock: a workspace chosen, one of the four
/// tabs chosen (Print has three, and refuses the fourth), a heading
/// pressed, the `at`th of those drawn on the tab forward, or the `at`th
/// button of the workspace's rail pressed, which changes what is in hand
/// and so which panels the Tool tab has; or the `at`th of the library's
/// keys, which takes up a brush in Sculpt and a part in Transform (a
/// shape, a cable, a map), and so brings PLACE and MODELS up and down
/// (issue 270, piece 3b).
#[derive(Debug, Clone)]
enum Step {
    Workspace(usize),
    Tab(usize),
    Heading(usize),
    Rail(usize),
    Key(usize),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        (0..Workspace::ALL.len()).prop_map(Step::Workspace),
        (0..DockTab::ALL.len()).prop_map(Step::Tab),
        (0..64usize).prop_map(Step::Heading),
        (0..8usize).prop_map(Step::Rail),
        (0..crate::viewport::KEYED_BRUSHES).prop_map(Step::Key),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// Whatever headings are pressed, in whatever workspaces and on
    /// whichever tab, every workspace draws each of its panels open or
    /// shut as its own presses left it, from its own defaults, and as no
    /// other workspace's did; and each keeps its own tab forward, starting
    /// on its Pick tab.
    #[test]
    fn each_workspace_keeps_its_own_open_panels(steps in prop::collection::vec(step(), 1..40)) {
        let mut app = app();
        let mut model: [Vec<bool>; Workspace::ALL.len()] = std::array::from_fn(|at| {
            PanelSection::ALL.map(|which| which.open_by_default(Workspace::ALL[at])).to_vec()
        });
        let mut forward = [DockTab::Pick; Workspace::ALL.len()];
        for step in steps {
            match step {
                Step::Workspace(at) => {
                    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::ALL[at])));
                }
                Step::Tab(at) => {
                    let tab = DockTab::ALL[at];
                    update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(tab)));
                    if tabs(&app).contains(&tab) {
                        forward[app.desk.now as usize] = tab;
                    }
                }
                Step::Heading(at) => {
                    let panels = drawn(&app, forward[app.desk.now as usize]).0;
                    let (which, _) = panels[at % panels.len()];
                    update(&mut app, Message::SectionToggled(which));
                    let now = app.desk.now as usize;
                    model[now][which as usize] = !model[now][which as usize];
                }
                Step::Rail(at) => {
                    let rail = app.desk.now.rail();
                    update(&mut app, Message::RailChosen(rail[at % rail.len()]));
                }
                Step::Key(at) => update(&mut app, Message::Keys(KeysMessage::Library(at))),
            }
            let now = app.desk.now;
            prop_assert_eq!(app.desk.memory[now as usize].tab, forward[now as usize],
                "{:?}'s tab forward", now);
            for tab in tabs(&app) {
                for (which, open) in drawn(&app, *tab).0 {
                    prop_assert_eq!(open, model[now as usize][which as usize],
                        "{:?} in {:?}", which, now);
                }
            }
        }
        for now in Workspace::ALL {
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(now)));
            prop_assert_eq!(app.desk.memory[now as usize].tab, forward[now as usize],
                "{:?}'s tab forward, at the end", now);
            for tab in tabs(&app) {
                for (which, open) in drawn(&app, *tab).0 {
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
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    shut(&mut app, PanelSection::Bodies);
    let first = app.doc.nodes()[0].id;
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(first)));
    assert!(!open(&app, PanelSection::Bodies), "choosing a body opened BODIES");
    update(
        &mut app,
        Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
    );
    assert!(open(&app, PanelSection::Bodies), "a body added left BODIES shut");
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    assert!(!open(&app, PanelSection::Bodies), "BODIES opened in another workspace");
}

/// A layer added opens LAYERS, and leaves the tab as it was: from the
/// Paints tab, the Layers tab is not brought forward (issue 270, piece 2).
#[test]
fn a_layer_added_opens_layers() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    shut(&mut app, PanelSection::Layers);
    update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Pick)));
    let layers = app.doc.active_volume().layers().len();
    update(&mut app, Message::Layers(LayersMessage::Added));
    assert_eq!(app.doc.active_volume().layers().len(), layers + 1, "no layer was added");
    assert!(open(&app, PanelSection::Layers), "a layer added left LAYERS shut");
    assert_eq!(
        app.desk.memory[Workspace::Paint as usize].tab,
        DockTab::Pick,
        "a layer added changed the tab"
    );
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

    // Saved over one that came with the application, it stays in that
    // one's group, and YOURS has no row more.
    shut(&mut app, PanelSection::Yours);
    let came = super::super::presets::core()[0].name.clone();
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(0)));
    update(&mut app, Message::Studio(StudioMessage::LazyChanged(12.0)));
    update(&mut app, Message::Keep(KeepMessage::Save));
    assert!(
        app.studio.presets.list.iter().any(|kept| kept.name == came),
        "{came} was not kept: {}",
        app.status
    );
    assert!(!open(&app, PanelSection::Yours), "a brush kept as {came} opened YOURS");

    shut(&mut app, PanelSection::SculptBrushes);
    update(&mut app, Message::Keys(KeysMessage::Library(2)));
    assert_eq!(app.lit(), Some(2), "the key did not pick from a shut SCULPT");
    assert!(!open(&app, PanelSection::SculptBrushes), "picking a brush opened SCULPT");
}

/// A map taken in opens DISPLACEMENT MAPS.
#[test]
fn a_map_taken_in_opens_the_maps() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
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
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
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

/// Choosing another body, or another rack, with more rows than the one in
/// hand adds no row: LAYERS and RACK stay shut.
#[test]
fn choosing_a_longer_list_opens_nothing() {
    let mut app = app();
    let first = app.doc.active();
    update(
        &mut app,
        Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
    );
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    let second = app.doc.nodes().iter().map(|node| node.id).find(|id| *id != first).expect("two");
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(second)));
    update(&mut app, Message::Layers(LayersMessage::Added));
    update(&mut app, Message::Layers(LayersMessage::Added));
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(first)));
    let fewer = app.doc.active_volume().layers().len();
    shut(&mut app, PanelSection::Layers);
    update(&mut app, Message::Outliner(OutlinerMessage::Selected(second)));
    assert!(app.doc.active_volume().layers().len() > fewer, "the second body has no more layers");
    assert!(!open(&app, PanelSection::Layers), "choosing a body with more layers opened LAYERS");

    update(&mut app, Message::Rack(RackMessage::New));
    let one = app.painting.rack.in_hand;
    update(&mut app, Message::Rack(RackMessage::New));
    let other = app.painting.rack.in_hand;
    for at in 0..3 {
        update(&mut app, Message::Rack(RackMessage::Added(at)));
    }
    update(&mut app, Message::Rack(RackMessage::Chosen(one)));
    let fewer = app.painting.rack.rack().paints.len();
    shut(&mut app, PanelSection::Rack);
    update(&mut app, Message::Rack(RackMessage::Chosen(other)));
    assert_eq!(app.painting.rack.in_hand, other);
    assert!(app.painting.rack.rack().paints.len() > fewer, "the other rack has no more paints");
    assert!(!open(&app, PanelSection::Rack), "choosing a rack with more paints opened RACK");
}

/// A rack deleted leaves its place to the next, which may have more paints:
/// none was added, and RACK stays shut (issue 341). It opened.
#[test]
fn deleting_the_rack_in_hand_opens_nothing() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    update(&mut app, Message::Rack(RackMessage::New));
    let few = app.painting.rack.in_hand;
    update(&mut app, Message::Rack(RackMessage::New));
    for at in 0..3 {
        update(&mut app, Message::Rack(RackMessage::Added(at)));
    }
    update(&mut app, Message::Rack(RackMessage::Chosen(few)));
    shut(&mut app, PanelSection::Rack);
    update(&mut app, Message::Rack(RackMessage::Deleted));
    assert_eq!(app.painting.rack.in_hand, few, "the next rack is not in its place");
    assert_eq!(app.painting.rack.rack().paints.len(), 3);
    assert!(!open(&app, PanelSection::Rack), "deleting a rack opened RACK");
    update(&mut app, Message::Rack(RackMessage::Added(3)));
    assert!(open(&app, PanelSection::Rack), "a paint added did not open RACK");
}

/// A shut group of brushes builds no tile, and an open one its own: they were
/// all built and those of a shut one thrown away (issue 341).
#[test]
fn a_shut_group_of_brushes_builds_no_tile() {
    let tiles = |app: &Hani| {
        let before = TILES_BUILT.get();
        drop(app.dock_blocks(app.desk.now, DockTab::Pick));
        TILES_BUILT.get() - before
    };
    for space in [Workspace::Sculpt, Workspace::Transform] {
        let mut app = app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(space)));
        let groups = app.offered();
        assert!(!groups.is_empty(), "{space:?} offers none");
        for group in &groups {
            shut(&mut app, group.panel);
        }
        assert_eq!(tiles(&app), 0, "{space:?}");
        for group in &groups {
            update(&mut app, Message::SectionToggled(group.panel));
            assert_eq!(tiles(&app), group.places.len(), "{space:?}: {}", group.heading);
            update(&mut app, Message::SectionToggled(group.panel));
        }
    }
}

/// The pointer pressed at `from`, moved to `to` and let go, on a view of
/// 800 by 600.
fn drag(app: &mut Hani, from: (f32, f32), to: (f32, f32)) {
    let size = iced::Vector::new(800.0, 600.0);
    let mut send = |message: Message| {
        update(app, message);
        app.handle_moves();
    };
    send(Message::Pointer(PointerEvent::Pressed {
        button: PointerButton::Left,
        position: iced::Vector::new(from.0, from.1),
        size,
    }));
    for step in 1..=12 {
        let along = step as f32 / 12.0;
        let position =
            iced::Vector::new(from.0 + (to.0 - from.0) * along, from.1 + (to.1 - from.1) * along);
        send(Message::Pointer(PointerEvent::Moved { position, size }));
    }
    send(Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
}

/// A shape set down in Transform is a body of its own, a row added, and
/// opens BODIES. In Sculpt it is placed, a folder round the body with the
/// shape in it until it is joined, and opens nothing, the first shape or
/// the next, which joins the first as it goes down.
#[test]
fn a_shape_set_down_opens_bodies_in_transform_and_not_in_sculpt() {
    for (now, opens) in [(Workspace::Sculpt, false), (Workspace::Transform, true)] {
        let mut app = app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(now)));
        let shapes = Workspace::Transform.palette_places().expect("the Add group").start;
        update(&mut app, Message::Studio(StudioMessage::PresetChosen(shapes)));
        assert!(app.inserting(), "no shape in hand in {now:?}");
        for (from, to) in [((380.0, 290.0), (420.0, 310.0)), ((330.0, 280.0), (360.0, 300.0))] {
            shut(&mut app, PanelSection::Bodies);
            let (rows, placed) = (app.doc.node_count(), app.inserts.placed.len());
            drag(&mut app, from, to);
            match now {
                Workspace::Sculpt => assert!(
                    app.inserts.placed.len() == placed + 1,
                    "nothing was placed in Sculpt: {}",
                    app.status
                ),
                _ => assert!(app.doc.node_count() > rows, "nothing was set down: {}", app.status),
            }
            assert_eq!(open(&app, PanelSection::Bodies), opens, "a shape set down in {now:?}");
        }
    }
}

/// A document put in place of another opens and shuts nothing, whatever
/// it holds: here a file with more bodies than the document it replaces,
/// and whose body in hand has the same id as the one before and more
/// layers.
#[test]
fn a_document_put_in_place_of_another_opens_and_shuts_nothing() {
    let directory = hani_core::testing::Scratch::new("folds");
    let path = directory.join("three-bodies.hani");
    let mut saver = app();
    let first = saver.doc.active();
    for _ in 0..2 {
        update(
            &mut saver,
            Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
        );
    }
    update(&mut saver, Message::Outliner(OutlinerMessage::Selected(first)));
    update(&mut saver, Message::Layers(LayersMessage::Added));
    update(&mut saver, Message::Layers(LayersMessage::Added));
    saver.save_project(&path);
    assert!(saver.status.starts_with("saved"), "{}", saver.status);

    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    shut(&mut app, PanelSection::Bodies);
    shut(&mut app, PanelSection::Layers);
    let (rows, active, layers) =
        (app.doc.node_count(), app.doc.active(), app.doc.active_volume().layers().len());
    update(&mut app, Message::Document(DocumentMessage::OpenChosen(Some(path.clone()))));
    assert!(app.status.starts_with("opened"), "{}", app.status);
    assert!(app.doc.node_count() > rows, "the file has no more bodies");
    assert_eq!(app.doc.active(), active, "the body in hand is not the same id");
    assert!(app.doc.active_volume().layers().len() > layers, "the file has no more layers");
    assert_eq!(
        (open(&app, PanelSection::Bodies), open(&app, PanelSection::Layers)),
        (false, false),
        "BODIES and LAYERS after a file opened over a smaller document"
    );

    // And open, they stay open over a new sculpt with fewer.
    update(&mut app, Message::SectionToggled(PanelSection::Bodies));
    update(&mut app, Message::Document(DocumentMessage::ResetSphere));
    assert!(app.doc.node_count() < rows + 2, "{}", app.status);
    assert!(open(&app, PanelSection::Bodies), "a new sculpt shut BODIES");
}

/// The chip of a folder that combines brings its soft joins into view,
/// SOFT JOINS opened if it was left shut; pressed with them in view, open,
/// it puts them away.
#[test]
fn the_joins_chip_opens_a_shut_soft_joins() {
    let (mut app, folder) = furnished();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    let chip = |app: &mut Hani| update(app, Message::Boolean(BooleanMessage::Joins(folder)));
    update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Pick)));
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
