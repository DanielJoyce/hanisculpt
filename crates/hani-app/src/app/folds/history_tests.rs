// SPDX-License-Identifier: AGPL-3.0-only

//! An undo or a redo opens no panel and shuts none, whatever rows it
//! brings back or takes away, by whatever road it comes (issue 343).
//!
//! Every test here that is about the mend shuts the panel by hand after
//! the user's own add has opened it, and asserts that the undo or the redo
//! did change the rows, so that it cannot pass on a panel that was open
//! already or a step that brought back nothing.

use glam::Vec2;
use proptest::prelude::*;

use super::super::BooleanMessage;
use super::Hani;
use crate::app::SpaceMouseSetting;
use crate::app::{
    BrushMessage, CoatsMessage, LayersMessage, OutlinerMessage, PanelSection, PenButtonMessage,
    StudioMessage, TopMenu, Workspace, WorkspaceMessage,
};
use crate::message::{Message, PointerButton, PointerEvent};
use crate::pen::{PenAction, PenButton};
use crate::spacemouse::ButtonAction;

fn app() -> Hani {
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    app.page = None;
    app
}

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
    app.handle_moves();
}

fn is_open(app: &Hani, which: PanelSection) -> bool {
    app.expanded[which as usize]
}

fn shut(app: &mut Hani, which: PanelSection) {
    if is_open(app, which) {
        update(app, Message::SectionToggled(which));
    }
    assert!(!is_open(app, which));
}

fn open(app: &mut Hani, which: PanelSection) {
    if !is_open(app, which) {
        update(app, Message::SectionToggled(which));
    }
    assert!(is_open(app, which));
}

/// Which panels are open in every workspace: the open one's as they are,
/// the others' as each was left.
fn every_workspace(app: &Hani) -> Vec<Vec<bool>> {
    Workspace::ALL
        .iter()
        .map(|now| {
            if *now == app.desk.now {
                app.expanded.to_vec()
            } else {
                app.desk.memory[*now as usize].expanded.to_vec()
            }
        })
        .collect()
}

fn layers(app: &Hani) -> usize {
    app.doc.active_volume().layers().len()
}

/// A road by which the user steps the history.
#[derive(Debug, Clone, Copy)]
enum Road {
    /// The message the Edit menu's entries send, with the menu open first.
    Menu,
    /// Ctrl Z and Ctrl Shift Z, as the keyboard's subscription sends them.
    Key,
    /// A button of the pen set to Undo or Redo.
    Pen,
    /// A button of the SpaceMouse set to Undo or Redo, taken at a frame.
    Puck,
}

const ROADS: [Road; 4] = [Road::Menu, Road::Key, Road::Pen, Road::Puck];

/// The modifier `command()` reads on this platform (`prompt_tests.rs` says
/// why it is not a bare Ctrl).
fn command() -> iced::keyboard::Modifiers {
    if cfg!(target_os = "macos") {
        iced::keyboard::Modifiers::LOGO
    } else {
        iced::keyboard::Modifiers::CTRL
    }
}

/// Undo, or with `again` redo, by `road`.
fn step(app: &mut Hani, road: Road, again: bool) {
    match road {
        Road::Menu => {
            update(app, Message::TopMenuToggled(TopMenu::Edit));
            update(app, if again { Message::Redo } else { Message::Undo });
            if app.menu.is_some() {
                update(app, Message::TopMenuToggled(TopMenu::Edit));
            }
        }
        Road::Key => {
            let modifiers =
                if again { command() | iced::keyboard::Modifiers::SHIFT } else { command() };
            let key = iced::keyboard::Key::Character(if again { "Z" } else { "z" }.into());
            update(app, Message::KeyPressed { key, modifiers });
        }
        Road::Pen => {
            let action = if again { ButtonAction::Redo } else { ButtonAction::Undo };
            update(
                app,
                Message::PenButton(PenButtonMessage::Set(PenButton::Lower, PenAction::Run(action))),
            );
            update(
                app,
                Message::PenButton(PenButtonMessage::Pressed(
                    PenButton::Lower,
                    crate::pen::PenPress::Down,
                )),
            );
            update(
                app,
                Message::PenButton(PenButtonMessage::Pressed(
                    PenButton::Lower,
                    crate::pen::PenPress::Up,
                )),
            );
        }
        Road::Puck => {
            let action = if again { ButtonAction::Redo } else { ButtonAction::Undo };
            update(app, Message::SpaceMouse(SpaceMouseSetting::Button(0, action)));
            app.spacemouse.simulate_press(0);
            update(app, Message::Frame);
        }
    }
}

fn undo(app: &mut Hani, road: Road) {
    step(app, road, false);
}

fn redo(app: &mut Hani, road: Road) {
    step(app, road, true);
}

const SIZE: iced::Vector = iced::Vector { x: 800.0, y: 600.0 };

fn drag(app: &mut Hani, from: Vec2, to: Vec2) {
    let at = |point: Vec2| iced::Vector::new(point.x, point.y);
    update(
        app,
        Message::Pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: at(from),
            size: SIZE,
        }),
    );
    for step in 1..=12 {
        let position = at(from.lerp(to, step as f32 / 12.0));
        update(app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
    }
    update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
}

/// The case the review of pull request 340 found (`r2_placed_roads`, case
/// 2): two shapes set down in Sculpt with BODIES shut, the second baking
/// the first, then two undos. The first takes the second shape away with
/// its folder; the second takes the bake back and brings the first
/// shape's folder back, which `inserts.placed` did not name then, so the
/// count round it grew and it opened BODIES. Redone, and undone again, by
/// every road, BODIES stays shut.
#[test]
fn undoing_a_bake_in_sculpt_opens_nothing() {
    for road in ROADS {
        let mut app = app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        let shapes = Workspace::Transform.palette_places().expect("the Add group").start;
        update(&mut app, Message::Studio(StudioMessage::PresetChosen(shapes)));
        assert!(app.inserting(), "no shape in hand");
        shut(&mut app, PanelSection::Bodies);
        drag(&mut app, Vec2::new(380.0, 290.0), Vec2::new(420.0, 310.0));
        assert!(app.waiting_shape().is_some(), "the first shape was not placed: {}", app.status);
        drag(&mut app, Vec2::new(330.0, 280.0), Vec2::new(360.0, 300.0));
        assert!(!is_open(&app, PanelSection::Bodies), "a shape set down opened BODIES");
        let second = app.doc.node_count();
        undo(&mut app, road);
        let baked = app.doc.node_count();
        assert!(baked < second, "{road:?}: the first undo took nothing: {}", app.status);
        assert!(!is_open(&app, PanelSection::Bodies), "{road:?}: undoing the second shape");
        undo(&mut app, road);
        assert!(
            app.doc.node_count() > baked,
            "{road:?}: the second undo did not bring the folder back: {}",
            app.status
        );
        assert!(!is_open(&app, PanelSection::Bodies), "{road:?}: undoing the bake opened BODIES");
        redo(&mut app, road);
        assert_eq!(app.doc.node_count(), baked, "{road:?}: the redo did not bake again");
        redo(&mut app, road);
        assert_eq!(app.doc.node_count(), second, "{road:?}: the redo did not set B down");
        assert!(!is_open(&app, PanelSection::Bodies), "{road:?}: the redos opened BODIES");
        undo(&mut app, road);
        undo(&mut app, road);
        assert!(app.doc.node_count() > baked, "{road:?}: the bake was not undone again");
        assert!(!is_open(&app, PanelSection::Bodies), "{road:?}: the bake undone again");
    }
}

/// A body added by the user opens BODIES; shut again by hand, the undo
/// that takes it away and the redo that adds it again leave it shut, by
/// every road and in every workspace. A body deleted and brought back by
/// an undo opens nothing either.
#[test]
fn a_body_undone_and_redone_opens_nothing() {
    for road in ROADS {
        for now in Workspace::ALL {
            let mut app = app();
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(now)));
            shut(&mut app, PanelSection::Bodies);
            let rows = app.doc.node_count();
            update(
                &mut app,
                Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
            );
            assert_eq!(app.doc.node_count(), rows + 1, "{now:?}: no body was added");
            assert!(is_open(&app, PanelSection::Bodies), "{now:?}: the user's add left it shut");
            shut(&mut app, PanelSection::Bodies);
            undo(&mut app, road);
            assert_eq!(app.doc.node_count(), rows, "{road:?} in {now:?}: the undo took nothing");
            assert!(!is_open(&app, PanelSection::Bodies), "{road:?} in {now:?}: the undo");
            redo(&mut app, road);
            assert_eq!(app.doc.node_count(), rows + 1, "{road:?} in {now:?}: the redo");
            assert!(!is_open(&app, PanelSection::Bodies), "{road:?} in {now:?}: the redo");

            // Deleted, which opens nothing, and brought back by an undo.
            update(&mut app, Message::Outliner(OutlinerMessage::Deleted));
            assert_eq!(app.doc.node_count(), rows, "{now:?}: the delete: {}", app.status);
            undo(&mut app, road);
            assert_eq!(app.doc.node_count(), rows + 1, "{road:?} in {now:?}: no body came back");
            assert!(!is_open(&app, PanelSection::Bodies), "{road:?} in {now:?}: a delete undone");
        }
    }
}

/// A row added in one workspace and undone and redone in another opens
/// BODIES in neither.
#[test]
fn an_undo_in_another_workspace_opens_nothing_in_either() {
    for road in ROADS {
        let mut app = app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        shut(&mut app, PanelSection::Bodies);
        update(
            &mut app,
            Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
        );
        assert!(is_open(&app, PanelSection::Bodies), "the add left Transform's BODIES shut");
        shut(&mut app, PanelSection::Bodies);
        let rows = app.doc.node_count();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        shut(&mut app, PanelSection::Bodies);
        let before = every_workspace(&app);
        undo(&mut app, road);
        assert_eq!(app.doc.node_count(), rows - 1, "{road:?}: the undo took nothing");
        assert_eq!(every_workspace(&app), before, "{road:?}: the undo in Sculpt");
        redo(&mut app, road);
        assert_eq!(app.doc.node_count(), rows, "{road:?}: the redo added nothing");
        assert_eq!(every_workspace(&app), before, "{road:?}: the redo in Sculpt");
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        assert!(!is_open(&app, PanelSection::Bodies), "{road:?}: Transform's BODIES on return");
    }
}

/// A layer added, and a coat, which is its layers, open LAYERS; shut by
/// hand, their undo and redo leave it shut, and COATS as it was.
#[test]
fn a_layer_or_a_coat_undone_and_redone_opens_nothing() {
    for road in ROADS {
        for coat in [false, true] {
            let mut app = app();
            update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Paint)));
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
            shut(&mut app, PanelSection::Layers);
            shut(&mut app, PanelSection::Coats);
            let was = layers(&app);
            if coat {
                update(&mut app, Message::Coats(CoatsMessage::BaseCoat));
            } else {
                update(&mut app, Message::Layers(LayersMessage::Added));
            }
            let grown = layers(&app);
            assert!(grown > was, "coat {coat}: no layer was added: {}", app.status);
            assert!(is_open(&app, PanelSection::Layers), "coat {coat}: the add left it shut");
            shut(&mut app, PanelSection::Layers);
            let before = every_workspace(&app);
            undo(&mut app, road);
            assert_eq!(layers(&app), was, "{road:?}, coat {coat}: the undo took no layer");
            assert_eq!(every_workspace(&app), before, "{road:?}, coat {coat}: the undo");
            redo(&mut app, road);
            assert_eq!(layers(&app), grown, "{road:?}, coat {coat}: the redo added no layer");
            assert_eq!(every_workspace(&app), before, "{road:?}, coat {coat}: the redo");
        }
    }
}

/// An undo that takes a panel's rows away leaves it open: BODIES, LAYERS
/// and SOFT JOINS each open, the body, the layer and the folder taken
/// back. No road to `Hani::expanded` that an undo reaches shuts anything;
/// this pins it.
#[test]
fn an_undo_that_takes_rows_away_shuts_nothing() {
    for road in ROADS {
        let mut app = app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        update(
            &mut app,
            Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
        );
        let first = app.doc.nodes()[0].id;
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(first)));
        update(
            &mut app,
            Message::Boolean(BooleanMessage::WithBelow(hani_core::combine::BoolOp::Cut)),
        );
        let folder = app.doc.nodes()[0].id;
        assert!(app.doc.combines(folder), "no folder to join in: {}", app.status);
        update(&mut app, Message::Boolean(BooleanMessage::Joins(folder)));
        update(&mut app, Message::Layers(LayersMessage::Added));
        for which in [PanelSection::Bodies, PanelSection::Layers, PanelSection::Joins] {
            open(&mut app, which);
        }
        let before = every_workspace(&app);
        let rows = (app.doc.node_count(), layers(&app));
        undo(&mut app, road);
        undo(&mut app, road);
        undo(&mut app, road);
        assert!(
            app.doc.node_count() < rows.0,
            "{road:?}: the undos took no row: {:?} then {}",
            rows,
            app.doc.node_count()
        );
        assert!(layers(&app) < rows.1, "{road:?}: the undos took no layer of {}", rows.1);
        assert_eq!(every_workspace(&app), before, "{road:?}: an undo shut a panel");
    }
}

/// YOURS, DISPLACEMENT MAPS and RACK have no road from an undo: a brush
/// kept, a map taken in and a paint put on the rack are not in the
/// history, and an undo after them takes none of them back. If that
/// changes, the tests above want a case for each.
#[test]
fn the_history_holds_no_brush_map_or_paint() {
    let mut app = app();
    update(
        &mut app,
        Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
    );
    let held = |app: &Hani| {
        let paints = app.painting.rack.rack().paints.len();
        (app.studio.presets.list.len(), app.inserts.maps.len(), paints)
    };
    let before = held(&app);
    let name = (0..)
        .map(|n| format!("Undo folds {n}"))
        .find(|name| !app.studio.presets.list.iter().any(|kept| kept.name == *name))
        .expect("a free name");
    update(&mut app, Message::Studio(StudioMessage::PresetNamed(name)));
    update(&mut app, Message::Studio(StudioMessage::PresetSaved));
    let map = (0..)
        .map(|n| format!("Undo folds {n}"))
        .find(|name| !app.inserts.maps.iter().any(|map| map.as_str() == name))
        .and_then(|name| super::super::maps::MapName::new(&name))
        .expect("a map name");
    update(&mut app, Message::Maps(crate::app::MapsMessage::Taken(Some(Ok(map)))));
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    // The first paint of the box that is not on the rack yet goes on it.
    for at in 0..=before.2 {
        update(&mut app, Message::Rack(crate::app::RackMessage::Added(at)));
        if held(&app).2 > before.2 {
            break;
        }
    }
    let kept = held(&app);
    assert_eq!(kept, (before.0 + 1, before.1 + 1, before.2 + 1), "one of each was not added");
    let rows = app.doc.node_count();
    update(&mut app, Message::Undo);
    assert_eq!(app.doc.node_count(), rows - 1, "the undo took nothing back");
    assert_eq!(held(&app), kept, "an undo took back a brush, a map or a paint");
}

/// A message of the user's that adds a row.
#[derive(Debug, Clone, Copy)]
enum Add {
    Body(Workspace),
    Copy(Workspace),
    Group(Workspace),
    Layer,
    Coat,
    Cut,
}

fn add() -> impl Strategy<Value = Add> {
    let workspace = (0..Workspace::ALL.len()).prop_map(|at| Workspace::ALL[at]);
    prop_oneof![
        workspace.clone().prop_map(Add::Body),
        workspace.clone().prop_map(Add::Copy),
        workspace.prop_map(Add::Group),
        Just(Add::Layer),
        Just(Add::Coat),
        Just(Add::Cut),
    ]
}

/// A step of the history, by one of its roads, or the workspace changed
/// between them.
#[derive(Debug, Clone, Copy)]
enum Later {
    Undo(usize),
    Redo(usize),
    Workspace(usize),
}

fn later() -> impl Strategy<Value = Later> {
    prop_oneof![
        3 => (0..ROADS.len()).prop_map(Later::Undo),
        2 => (0..ROADS.len()).prop_map(Later::Redo),
        1 => (0..Workspace::ALL.len()).prop_map(Later::Workspace),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// For any run of the user's adds, then any panels shut, then any run
    /// of undos and redos by any road in any workspace, every workspace's
    /// panels are as they were before the undos and redos.
    #[test]
    fn undos_and_redos_leave_every_panel_as_it_was(
        adds in prop::collection::vec(add(), 1..8),
        shuts in prop::collection::vec(any::<bool>(), Workspace::ALL.len() * 3),
        laters in prop::collection::vec(later(), 1..16),
    ) {
        // What the panels do hangs on no size: a tenth of the bricks.
        let mut app = super::super::test_support::with_ball(10.0);
        app.page = None;
        for add in adds {
            match add {
                Add::Body(now) => {
                    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(now)));
                    update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)));
                }
                Add::Copy(now) => {
                    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(now)));
                    update(&mut app, Message::Outliner(OutlinerMessage::Duplicated));
                }
                Add::Group(now) => {
                    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(now)));
                    update(&mut app, Message::Outliner(OutlinerMessage::Grouped));
                }
                Add::Layer => {
                    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
                    update(&mut app, Message::Layers(LayersMessage::Added));
                }
                Add::Coat => {
                    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
                    update(&mut app, Message::Coats(CoatsMessage::BaseCoat));
                }
                Add::Cut => {
                    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
                    update(&mut app, Message::Boolean(BooleanMessage::WithBelow(
                        hani_core::combine::BoolOp::Cut,
                    )));
                }
            }
        }
        // BODIES, LAYERS and SOFT JOINS shut in some workspaces and left
        // as the adds left them in the others.
        for (at, now) in Workspace::ALL.into_iter().enumerate() {
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(now)));
            for (of, which) in
                [PanelSection::Bodies, PanelSection::Layers, PanelSection::Joins].into_iter().enumerate()
            {
                if shuts[at * 3 + of] && is_open(&app, which) {
                    update(&mut app, Message::SectionToggled(which));
                }
            }
        }
        let before = every_workspace(&app);
        let mut stepped = Vec::new();
        for later in laters {
            let was = (app.doc.node_count(), layers(&app));
            match later {
                Later::Undo(road) => undo(&mut app, ROADS[road]),
                Later::Redo(road) => redo(&mut app, ROADS[road]),
                Later::Workspace(at) => update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::ALL[at]))),
            }
            stepped.push((later, was, (app.doc.node_count(), layers(&app))));
            prop_assert_eq!(every_workspace(&app), before.clone(), "after {:?}", stepped);
        }
    }
}
