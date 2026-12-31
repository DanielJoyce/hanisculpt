// SPDX-License-Identifier: AGPL-3.0-only

//! The cards at the pointer and the title bar's menus: what puts one away
//! (issue 323), and where the palette is (issue 330).

use iced::{Point, Rectangle, Size};

use super::pressing::{Screen, press_in_passes, stands_down};
use super::test_support::{app, update};
use super::*;
use crate::message::{DockTab, TopMenu, Workspace};

const WINDOW: Size = Size::new(1280.0, 800.0);

/// Each thing that may be up over the interface.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Up {
    ToolCard,
    Palette,
    CubeMenu,
    FileMenu,
}

const ALL: [Up; 4] = [Up::ToolCard, Up::Palette, Up::CubeMenu, Up::FileMenu];

fn with(up: Up) -> Hani {
    let mut app = app();
    app.page = None;
    app.viewport_size = Vec2::new(800.0, 600.0);
    let at = Vec2::new(300.0, 200.0);
    match up {
        Up::ToolCard => app.menu = Some(OpenMenu::Tool(at)),
        Up::Palette => app.menu = Some(OpenMenu::Palette(at)),
        Up::CubeMenu => {
            app.menu = Some(OpenMenu::Cube(CubeMenu { at, facing: hani_core::Facing::Front }));
        }
        Up::FileMenu => app.menu = Some(OpenMenu::Title(TopMenu::File)),
    }
    app
}

fn tab_of(app: &Hani) -> DockTab {
    app.desk.memory[app.desk.now as usize].tab
}

fn press(app: &mut Hani, label: &str) {
    press_in_passes(app, |app| app.view(), update, WINDOW, label);
}

/// A control of the dock, the rail or a bar pressed with a card up acts, and
/// the card goes. It stayed over the view.
#[test]
fn a_press_elsewhere_puts_a_card_away_and_acts() {
    if stands_down("a press elsewhere") {
        return;
    }
    for up in ALL {
        let mut app = with(up);
        assert_ne!(tab_of(&app), DockTab::Model);
        press(&mut app, "Model");
        assert!(app.menu.is_none(), "{up:?} is up after a press on the dock");
        assert_eq!(tab_of(&app), DockTab::Model, "{up:?}: the tab pressed did nothing");

        let mut app = with(up);
        press(&mut app, "Transform");
        assert!(app.menu.is_none(), "{up:?} is up after a press on the title bar");
        assert_eq!(app.desk.now, Workspace::Transform, "{up:?}: the workspace did not change");
    }
}

/// A press on nothing, beside a control, puts a card away as well, and so
/// does a finger's.
#[test]
fn a_press_on_nothing_puts_a_card_away() {
    if stands_down("a press on nothing") {
        return;
    }
    for up in ALL {
        let mut app = with(up);
        // The foot of the rail, under its last tool.
        let at = Point::new(40.0, 700.0);
        super::pressing::Window::new(WINDOW).press_at(&mut app, |app| app.view(), update, at);
        assert!(app.menu.is_none(), "{up:?}");
        let mut app = with(up);
        super::pressing::Window::new(WINDOW).touch_at(&mut app, |app| app.view(), update, at);
        assert!(app.menu.is_none(), "{up:?} is up after a finger's press");
    }
}

/// A press on the model under a card shuts the card and does no more, by the
/// mouse and by a finger. A finger's is a press only as it lifts, or once it
/// has moved or been held: with the card shut as it went down, it sculpted
/// (the second review of pull request 854).
#[test]
fn a_press_on_the_model_under_a_card_only_shuts_it() {
    if stands_down("a press on the model") {
        return;
    }
    let on_the_model = Point::new(640.0, 420.0);
    let gestures = [Gesture::Mouse, Gesture::Tap, Gesture::Drag];
    // The point is on the model: with no card up each of them sculpts.
    for (up, by) in
        std::iter::once(None).chain(ALL.map(Some)).flat_map(|up| gestures.map(|by| (up, by)))
    {
        let mut app = with(up.unwrap_or(Up::Palette));
        if up.is_none() {
            app.menu = None;
        }
        let mut window = super::pressing::Window::new(WINDOW);
        match by {
            Gesture::Mouse => {
                window.press_at(&mut app, |app| app.view(), update, on_the_model);
            }
            Gesture::Tap => {
                window.touch_at(&mut app, |app| app.view(), update, on_the_model);
            }
            Gesture::Drag => {
                let to = on_the_model + iced::Vector::new(40.0, 0.0);
                window.drag_a_finger(&mut app, |app| app.view(), update, on_the_model, to);
            }
        }
        for _ in 0..4 {
            update(&mut app, Message::Frame);
        }
        assert!(app.menu.is_none(), "{up:?} is up after {by:?}");
        assert_eq!(app.history.can_undo(), up.is_none(), "{up:?}, {by:?}: whether it sculpted");
    }
}

/// How a press is made.
#[derive(Debug, Clone, Copy)]
enum Gesture {
    Mouse,
    Tap,
    Drag,
}

/// The card's own words pressed leave it up, and a menu's button shuts its
/// own menu and opens another's in its place: shut by the press, it was
/// opened again by the button.
#[test]
fn a_card_and_the_menu_buttons_keep_their_presses() {
    if stands_down("a press on a card") {
        return;
    }
    let mut app = with(Up::Palette);
    press(&mut app, "BRUSHES");
    assert!(app.menu.is_some(), "a press on the palette's heading put it away");
    let mut app = with(Up::CubeMenu);
    press(&mut app, "FRONT FACE");
    assert!(app.menu.is_some(), "a press on the cube's menu put it away");

    let mut app = with(Up::FileMenu);
    press(&mut app, "File");
    assert_eq!(app.menu, None);
    let mut app = with(Up::FileMenu);
    press(&mut app, "Edit");
    assert_eq!(app.menu, Some(OpenMenu::Title(TopMenu::Edit)));
    for up in [Up::ToolCard, Up::Palette, Up::CubeMenu] {
        let mut app = with(up);
        press(&mut app, "Edit");
        assert_eq!(app.menu, Some(OpenMenu::Title(TopMenu::Edit)), "{up:?}");
        app.menu = None;
        assert!(app.menu.is_none(), "{up:?} is up under the menu");
    }
}

/// The palette, wherever it is asked for and in each workspace that has one,
/// is whole inside the view, and its middle is at the pointer where there is
/// room. In Paint it was placed by the height of the brush grid, which it
/// does not draw (issue 330).
#[test]
fn the_palette_is_placed_by_the_size_it_is() {
    if stands_down("the palette's place") {
        return;
    }
    let view = Size::new(1000.0, 900.0);
    let edges = [0.0, 0.5, 1.0];
    for space in [Workspace::Sculpt, Workspace::Transform, Workspace::Paint] {
        let mut app = app();
        update(&mut app, Message::WorkspaceChosen(space));
        for (across, down) in edges.iter().flat_map(|x| edges.iter().map(move |y| (*x, *y))) {
            let at = Point::new(view.width * across, view.height * down);
            app.menu = Some(OpenMenu::Palette(Vec2::new(at.x, at.y)));
            let mut screen = Screen::sized(app.palette_popup().expect("a palette"), view);
            let words = screen.words();
            let all = words.iter().map(|(_, bounds)| *bounds);
            let all = all.reduce(|all, one| all.union(&one)).expect("words");
            let inside = Rectangle::with_size(view);
            assert!(all.is_within(&inside), "{space:?} at {at:?}: {all:?}");
            if (across, down) == (0.5, 0.5) {
                let middle = all.center();
                assert!((middle.y - at.y).abs() < 12.0, "{space:?}: {middle:?} for {at:?}");
            }
        }
    }
}

/// The palette draws the brushes the open workspace offers and no other: a
/// second reckoning of them in the grid was caught by nothing (issue 330).
#[test]
fn the_palette_draws_what_is_offered() {
    if stands_down("the palette's tiles") {
        return;
    }
    for space in [Workspace::Sculpt, Workspace::Transform] {
        let mut app = app();
        update(&mut app, Message::WorkspaceChosen(space));
        app.menu = Some(OpenMenu::Palette(Vec2::new(400.0, 300.0)));
        let palette = app.studio.presets.palette();
        let offered: Vec<usize> =
            app.offered().iter().flat_map(|group| group.places.clone()).collect();
        let mut screen = Screen::of(app.palette_popup().expect("a palette"));
        let words = screen.words();
        for (place, (preset, _)) in palette.iter().enumerate() {
            let drawn = words.iter().any(|(word, _)| *word == preset.name);
            assert_eq!(drawn, offered.contains(&place), "{space:?}: {}", preset.name);
        }
    }
}
