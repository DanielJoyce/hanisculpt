// SPDX-License-Identifier: AGPL-3.0-only

//! Issue 270, piece 5: Preferences in five panels that fold, and Print's
//! Export tab with CHECK and SLICER AND PRINTER. Where a control is drawn
//! is read from the words and the tips on the screen ([`Screen::says`]), and
//! a number by its draft key ([`crate::ui::numbers_drawn_by`]).

use super::super::pressing::{Screen, stands_down};
use super::super::test_support::{Scratch, with_an_update};
use super::super::top_menu::SNIP_TIP;
use super::*;
use crate::app::{
    DockTab, OverhangMessage, PanelSection, PenButtonMessage, TopMenu, UpdateMessage, Workspace,
    WorkspaceMessage,
};
use crate::pen::buttons::PenButton;

fn app() -> Hani {
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    app.page = None;
    app
}

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
}

/// The draft keys of the numbers `draw` makes, in the order made.
fn keys_of<T>(draw: impl FnOnce() -> T) -> Vec<&'static str> {
    crate::ui::numbers_drawn_by(draw).into_iter().map(|drawn| drawn.key).collect()
}

fn count(tips: &[String], tip: &str) -> usize {
    tips.iter().filter(|said| *said == tip).count()
}

/// Every word and every tip `views` draw.
fn said_by<'a, V: Into<Element<'a, Message>>>(views: impl IntoIterator<Item = V>) -> Vec<String> {
    views.into_iter().flat_map(|view| Screen::of(view).says()).collect()
}

/// One control of each panel, by its label or its tip, and its panel.
const ONE_OF_EACH: [(PreferencesPanel, &str); 9] = [
    (PreferencesPanel::Pen, "The hardest press seen so far"),
    (PreferencesPanel::TabletButtons, "Lower button"),
    (PreferencesPanel::SpaceMouse, "Invert all"),
    (PreferencesPanel::Navigation, "Reverse orbit"),
    (PreferencesPanel::InterfaceSize, "Reset to auto"),
    (
        PreferencesPanel::ThisApplication,
        "How long the pointer has been still before an autosave begins",
    ),
    (PreferencesPanel::ThisApplication, "Check for updates"),
    (PreferencesPanel::ThisApplication, "Welcome screen on startup"),
    (
        PreferencesPanel::ThisApplication,
        "Time a stroke on each number of threads and choose the fastest",
    ),
];

/// SLICER AND PRINTER's five controls, by their labels.
const SLICER_AND_PRINTER: [&str; 5] =
    ["Host", "Port", "Presets", "Check the printer", "Open in OrcaSlicer"];

/// Every block of every tab of every workspace, each open.
fn every_tab_tips(app: &mut Hani) -> Vec<String> {
    app.expanded = [true; PanelSection::ALL.len()];
    let mut tips = Vec::new();
    for now in Workspace::ALL {
        update(app, Message::Workspace(WorkspaceMessage::Chosen(now)));
        app.expanded = [true; PanelSection::ALL.len()];
        for tab in DockTab::of(now) {
            tips.extend(said_by(app.dock_blocks(now, *tab)));
        }
    }
    tips
}

/// All of them start open; each heading folds its own panel and no other,
/// and a second press opens it again.
#[test]
fn all_start_open_and_each_folds_alone() {
    let mut app = app();
    for panel in PreferencesPanel::ALL {
        assert!(app.preference_folds.open(panel), "{panel:?} starts shut");
    }
    update(&mut app, Message::Preferences(PreferencesMessage::Opened));
    for panel in PreferencesPanel::ALL {
        update(&mut app, Message::Preferences(PreferencesMessage::Folded(panel)));
        for other in PreferencesPanel::ALL {
            assert_eq!(
                app.preference_folds.open(other),
                other != panel,
                "{panel:?} shut {other:?}"
            );
        }
        update(&mut app, Message::Preferences(PreferencesMessage::Folded(panel)));
        assert!(app.preference_folds.open(panel), "{panel:?} did not open again");
    }
}

/// What is open is held through closing the card and opening it again.
#[test]
fn a_panel_shut_stays_shut_when_the_card_is_closed_and_opened() {
    let mut app = app();
    update(&mut app, Message::Preferences(PreferencesMessage::Opened));
    update(
        &mut app,
        Message::Preferences(PreferencesMessage::Folded(PreferencesPanel::SpaceMouse)),
    );
    update(&mut app, Message::Preferences(PreferencesMessage::Closed));
    update(&mut app, Message::Preferences(PreferencesMessage::Opened));
    assert!(!app.preference_folds.open(PreferencesPanel::SpaceMouse));
}

/// The card draws each panel's controls once, every heading with them,
/// and none of the controls of a panel that is shut. On the desktop.
#[test]
fn the_card_draws_each_control_once_and_none_of_a_shut_panel() {
    if stands_down("the_card_draws_each_control_once_and_none_of_a_shut_panel") {
        return;
    }
    let mut app = app();
    update(&mut app, Message::Preferences(PreferencesMessage::Opened));
    let tips = said_by([app.preferences_card_in(false)]);
    for panel in PreferencesPanel::ALL {
        assert_eq!(count(&tips, panel.title()), 1, "{panel:?}'s heading: {tips:?}");
    }
    for (panel, tip) in ONE_OF_EACH {
        assert_eq!(count(&tips, tip), 1, "{tip:?} of {panel:?}: {tips:?}");
    }
    for panel in PreferencesPanel::ALL {
        update(&mut app, Message::Preferences(PreferencesMessage::Folded(panel)));
        let tips = said_by([app.preferences_card_in(false)]);
        assert_eq!(count(&tips, panel.title()), 1, "{panel:?}'s heading went with it");
        for (holder, tip) in ONE_OF_EACH {
            assert_eq!(count(&tips, tip), usize::from(holder != panel), "{tip:?}, {panel:?} shut");
        }
        update(&mut app, Message::Preferences(PreferencesMessage::Folded(panel)));
    }
}

/// The browser build's card is NAVIGATION, INTERFACE SIZE and, of THIS
/// APPLICATION, the welcome tick and the memory ceiling: nothing else in it
/// does anything there (`app/in_browser.rs`).
#[test]
fn the_browser_s_card_has_what_does_something_there() {
    if stands_down("the_browser_s_card_has_what_does_something_there") {
        return;
    }
    let mut app = app();
    update(&mut app, Message::Preferences(PreferencesMessage::Opened));
    app.settings.set(&crate::settings::UPDATE_SKIP, Some(42));
    let in_a_browser = [
        PreferencesPanel::Navigation,
        PreferencesPanel::InterfaceSize,
        PreferencesPanel::ThisApplication,
    ];
    let tips = said_by([app.preferences_card_in(true)]);
    for panel in PreferencesPanel::ALL {
        let wanted = usize::from(in_a_browser.contains(&panel));
        assert_eq!(count(&tips, panel.title()), wanted, "{panel:?}'s heading in the browser");
        assert_eq!(panel.listed(true), wanted == 1, "{panel:?}");
        assert!(panel.listed(false), "{panel:?} is not drawn on the desktop");
    }
    for (panel, tip) in ONE_OF_EACH {
        let wanted = if panel == PreferencesPanel::ThisApplication {
            tip == "Welcome screen on startup"
        } else {
            in_a_browser.contains(&panel)
        };
        assert_eq!(count(&tips, tip), usize::from(wanted), "{tip:?} in the browser");
    }
    use crate::settings::Described as _;
    let numbers = keys_of(|| app.this_application(true));
    assert_eq!(numbers, [crate::settings::MEMORY_CEILING.key()]);
    let offer = "Offer it again";
    assert_eq!(count(&tips, offer), 0, "Offer it again in the browser");
    assert_eq!(count(&said_by([app.preferences_card_in(false)]), offer), 1);
}

/// The printer and the slicer are on Print's Export tab, in SLICER AND
/// PRINTER, once, and nowhere else: not on the card, not on another tab
/// or in another workspace. In the browser they are nowhere.
#[test]
fn the_printer_and_the_slicer_are_on_the_export_tab_once() {
    if stands_down("the_printer_and_the_slicer_are_on_the_export_tab_once") {
        return;
    }
    let mut app = app();
    update(&mut app, Message::Preferences(PreferencesMessage::Opened));
    let card = said_by([app.preferences_card_in(false)]);
    let docked = every_tab_tips(&mut app);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Print)));
    app.expanded = [true; PanelSection::ALL.len()];
    let browser = said_by(app.export_panels_in(true));
    for tip in SLICER_AND_PRINTER {
        assert_eq!(count(&card, tip), 0, "{tip:?} is still in Preferences");
        assert_eq!(count(&docked, tip), 1, "{tip:?} in the dock");
        assert_eq!(count(&browser, tip), 0, "{tip:?} in the browser");
    }
    let order: Vec<PanelSection> =
        app.export_panels_in(false).iter().map(|panel| panel.which).collect();
    use PanelSection as S;
    assert_eq!(order, [S::Files, S::WithThePaint, S::Check, S::SlicerAndPrinter, S::Filament]);
    let order: Vec<PanelSection> =
        app.export_panels_in(true).iter().map(|panel| panel.which).collect();
    assert_eq!(order, [S::Files, S::WithThePaint, S::Check, S::Filament]);
    let sync = "Sync filaments from printer";
    assert_eq!(count(&said_by(app.export_panels_in(false)), sync), 1);
    assert_eq!(count(&browser, sync), 0, "Sync filaments from printer in the browser");
}

/// The two ticks off Preferences, the welcome screen's and the Help menu's,
/// and the File menu's slicer and printer, are drawn on the desktop and not
/// in the browser, where they do nothing (`app/in_browser.rs`). The welcome
/// screen's own is in both.
#[test]
fn the_welcome_screen_and_the_menus_draw_nothing_inert_in_the_browser() {
    if stands_down("the_welcome_screen_and_the_menus_draw_nothing_inert_in_the_browser") {
        return;
    }
    let folder = Scratch::new("browser-menus");
    let mut app = app();
    // A build on offer, which the menu shows under the tick.
    with_an_update(&mut app, &folder);
    let file = ["Open in OrcaSlicer", "Check the printer"];
    for (browser, wanted) in [(false, 1), (true, 0)] {
        let welcome = said_by([app.welcome_card_in(browser)]);
        assert_eq!(
            count(&welcome, "Show this screen on startup"),
            1,
            "welcome's own tick, browser {browser}"
        );
        assert_eq!(
            count(&welcome, UPDATES_TIP),
            wanted,
            "welcome's update tick, browser {browser}"
        );
        assert!(
            welcome.iter().any(|said| said == "Close"),
            "Close is on the welcome screen, browser {browser}"
        );
        let help = said_by([app.top_menu_panel_in(TopMenu::Help, browser)]);
        assert_eq!(count(&help, UPDATES_TIP), wanted, "Help's update tick, browser {browser}");
        assert_eq!(count(&help, SNIP_TIP), wanted, "Help's snip, browser {browser}");
        let offer = "Install the update and restart";
        assert_eq!(count(&help, offer), wanted, "Help's offer, browser {browser}");
        let keyed = app.shortcuts_in(browser).iter().filter(|(key, _)| key == "Ctrl ?").count();
        assert_eq!(keyed, wanted, "the snip's key on the shortcuts card, browser {browser}");
        assert_eq!(count(&help, "Keyboard shortcuts"), 1, "Help itself, browser {browser}");
        let menu = said_by([app.top_menu_panel_in(TopMenu::File, browser)]);
        for item in file {
            assert_eq!(count(&menu, item), wanted, "File's {item:?}, browser {browser}");
        }
        assert_eq!(count(&menu, "Save"), 1, "File's Save, browser {browser}");
    }
}

/// The line above *Check for updates* in the Help menu goes with it: in the
/// browser, where the tick is not drawn, one line is left, over *Welcome
/// screen*, and not two that meet.
#[test]
fn the_help_menu_s_line_goes_with_the_update_tick() {
    if stands_down("the Help menu's lines") {
        return;
    }
    let app = app();
    for (browser, wanted) in [(false, 2), (true, 1)] {
        let mut screen = Screen::of(app.top_menu_panel_in(TopMenu::Help, browser));
        // A line is an empty word a pixel high (`top_menu_panel_in`); an
        // entry with no key has an empty one as high as its letters.
        let words = screen.words();
        let lines = words.iter().filter(|(word, at)| word.is_empty() && at.height == 1.0);
        assert_eq!(lines.count(), wanted, "browser {browser}: {words:?}");
    }
}

/// The update tick's tip says when the check is made, in the same words
/// wherever the tick is drawn, on or off.
#[test]
fn the_update_tick_says_when_it_checks() {
    if stands_down("the_update_tick_says_when_it_checks") {
        return;
    }
    let mut app = app();
    for check in [true, false] {
        app.settings.set(&crate::settings::UPDATE_CHECK, check);
        update(&mut app, Message::Preferences(PreferencesMessage::Opened));
        for (place, tips) in [
            ("Preferences", said_by([app.preferences_card_in(false)])),
            ("the welcome screen", said_by([app.welcome_card_in(false)])),
            ("Help", said_by([app.top_menu_panel_in(TopMenu::Help, false)])),
        ] {
            assert_eq!(count(&tips, UPDATES_TIP), 1, "{check} in {place}");
        }
    }
}

/// Where a packager has turned the check off, their words stand where the tick
/// was, in all three places; a tick that comes anyway is not heard, and
/// what the user had chosen is left in their file.
#[test]
fn a_packagers_words_stand_in_place_of_the_update_tick() {
    if stands_down("a_packagers_words_stand_in_place_of_the_update_tick") {
        return;
    }
    let mut app = crate::app::test_support::app_of_its_own();
    update(&mut app, Message::Update(UpdateMessage::CheckSet(true)));
    let file = app.places.config_file("settings.conf").expect("a folder");
    let chosen = std::fs::read_to_string(&file).expect("the choice was kept");
    let words = "Use the package manager";
    app.updates_explained = Some(words.to_string());
    assert!(!app.update_settings().check, "the check is on");
    update(&mut app, Message::Preferences(PreferencesMessage::Opened));
    for (place, said) in [
        ("Preferences", said_by([app.preferences_card_in(false)])),
        ("the welcome screen", said_by([app.welcome_card_in(false)])),
        ("Help", said_by([app.top_menu_panel_in(TopMenu::Help, false)])),
    ] {
        assert_eq!(count(&said, words), 1, "{place} does not say them");
        assert_eq!(count(&said, UPDATES_TIP), 0, "{place} has the tick still");
    }
    update(&mut app, Message::Update(UpdateMessage::CheckSet(false)));
    drop(app.flush_settings());
    assert_eq!(std::fs::read_to_string(&file).expect("the file"), chosen);
}

/// CHECK holds the overhang view's setting and FILES does not: with FILES
/// shut it is drawn, and with CHECK shut it is not.
#[test]
fn the_overhangs_are_check_s_and_not_files() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Print)));
    update(&mut app, Message::Overhang(OverhangMessage::Shown(true)));
    let steepest = "overhang.steepest";
    let drawn = |app: &Hani| keys_of(|| app.export_panels_in(false));
    app.expanded = [true; PanelSection::ALL.len()];
    assert_eq!(drawn(&app).iter().filter(|key| **key == steepest).count(), 1);
    app.expanded[PanelSection::Files as usize] = false;
    assert!(drawn(&app).contains(&steepest), "CHECK does not draw it");
    app.expanded[PanelSection::Files as usize] = true;
    app.expanded[PanelSection::Check as usize] = false;
    assert!(!drawn(&app).contains(&steepest), "FILES still draws it");
}

/// CHECK and SLICER AND PRINTER start open in Print, and FILAMENTS shut.
#[test]
fn check_and_the_printer_start_open_and_the_filaments_shut() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Print)));
    let open: Vec<(PanelSection, bool)> =
        app.export_panels_in(false).iter().map(|panel| (panel.which, panel.open)).collect();
    for (which, open) in open {
        let wanted = !matches!(which, PanelSection::Filament);
        assert_eq!(open, wanted, "{which:?} in Print");
    }
    assert_eq!(PanelSection::Filament.title(), "FILAMENTS");
}

/// A host and a port typed and not entered are still in their fields
/// after a change of tab and of workspace, and are not written: Enter
/// writes them, as it did in Preferences. A write says so on the status
/// line ("printer set to ..."), which is what is read here: in a test
/// build the kept settings are not read back from the file.
#[test]
fn a_host_typed_and_not_entered_is_kept_through_tabs_and_workspaces() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Print)));
    update(&mut app, Message::Kept(crate::app::KeptMessage::Host("printer.local".into())));
    update(&mut app, Message::Kept(crate::app::KeptMessage::Port("7126".into())));
    assert!(!app.status.contains("printer"), "written unentered: {}", app.status);
    update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Model)));
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Print)));
    update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Pick)));
    assert_eq!((app.kept.host.as_str(), app.kept.port.as_str()), ("printer.local", "7126"));
    assert!(!app.status.contains("printer"), "written unentered: {}", app.status);
}

/// A button of the pen pressed with Preferences up and TABLET BUTTONS
/// shut lights its row and does nothing else, as with it open; only the
/// clock is not set for the row to go out until the panel is opened.
#[test]
fn a_pen_button_with_its_panel_shut_does_nothing_and_sets_no_clock() {
    let mut app = app();
    update(&mut app, Message::Preferences(PreferencesMessage::Opened));
    update(
        &mut app,
        Message::Preferences(PreferencesMessage::Folded(PreferencesPanel::TabletButtons)),
    );
    let status = app.status.clone();
    // Asked at an instant before the press, at which its row is lit
    // whenever the press came: no clock decides it.
    let now = web_time::Instant::now();
    update(
        &mut app,
        Message::PenButton(PenButtonMessage::Pressed(PenButton::Lower, crate::pen::PenPress::Down)),
    );
    assert!(app.pen_button_lit(PenButton::Lower), "the press lit nothing");
    assert_eq!(app.status, status, "the press did something");
    assert_eq!(app.next_pen_row_out(now), None, "a row not drawn set the clock");
    update(
        &mut app,
        Message::Preferences(PreferencesMessage::Folded(PreferencesPanel::TabletButtons)),
    );
    assert!(app.next_pen_row_out(now).is_some(), "the row drawn again is not set to go out");
    update(
        &mut app,
        Message::PenButton(PenButtonMessage::Pressed(PenButton::Lower, crate::pen::PenPress::Up)),
    );
}
