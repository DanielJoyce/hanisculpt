// SPDX-License-Identifier: AGPL-3.0-only

//! The window's frame, beyond the panels: the status bar at its foot, and
//! the card of Help, Keyboard shortcuts.
//!
//! `docs/WORKSPACES.md` is the design (stage U2). What a panel says is a
//! label, a placeholder and a status line after an action; the status line
//! is here, once, where it was in the title bar, in the export block and
//! beside the Measure button at the same time. What a key does was grey
//! text in the panel; it is on the shortcuts card, and on the tooltips of
//! the controls it sets. The pen and the SpaceMouse are set once and not
//! every stroke, so they left the panel for Preferences, whose card is
//! `app/preferences.rs` since issue 270, piece 5.

use iced::widget::{column, container, row, space, text};
use iced::{Alignment, Element, Length};

use super::Hani;
use crate::message::Message;
use crate::theme;

/// In place of the letter of the key that switches the projection, which is
/// chosen (`app/view_lens.rs`).
const LENS_KEY: &str = "";

/// The snip's key, which a browser has no use for (`app/in_browser.rs`).
const SNIP_KEY: &str = "Ctrl ?";

/// Every key and held modifier, as the shortcuts card lists them: the key,
/// and what it does. In the order a user meets them.
const SHORTCUTS: [(&str, &str); 28] = [
    ("Left drag", "Sculpt, paint or mask with the tool in hand"),
    ("Ctrl or Alt, held", "Carve instead of add; erase paint; unmask"),
    ("Shift, held", "Smooth while held"),
    ("Middle or right drag", "Orbit"),
    ("Shift, middle or right drag", "Pan"),
    ("Wheel", "Zoom about the surface under the pointer"),
    ("Space", "The tool's settings at the pointer; again, or Escape, puts it away"),
    ("1 to 8", "A brush in Sculpt, a shape to add in Transform, a rack's paint in Paint"),
    ("Right click, in the palette", "Put a brush on one of those keys"),
    ("P", "The mode's palette, at the pointer"),
    ("S, held and dragged", "Brush size"),
    ("U, held and dragged", "Brush strength"),
    ("[ and ]", "Brush size, a step at a time"),
    ("X, Y, Z", "Mirror across a plane"),
    ("M", "Mask, in Sculpt and Paint"),
    ("H, held", "Show the mask"),
    ("Ctrl, cut drag or loop", "Mask by the cut"),
    ("C", "Cut in Sculpt; Part in Transform"),
    ("W", "Move, turn and scale a body, in Transform"),
    ("F", "Frame the body"),
    (LENS_KEY, "Perspective or orthographic view"),
    ("Ctrl Z, Ctrl Shift Z", "Undo, redo"),
    ("Ctrl G, Ctrl Shift G", "Group bodies, ungroup them, in Transform"),
    ("Ctrl 1 to 4", "Sculpt, Transform, Paint, Print"),
    ("Tab", "Back to the mode before"),
    ("Ctrl comma", "Hide the body; with Alt, show every body"),
    ("?", "Help"),
    (SNIP_KEY, "Snip a part of the window to report"),
];

impl Hani {
    /// What the status bar's line says, and whether it says that something
    /// failed: what [`Hani::status_bar`] draws.
    pub(super) fn status_line(&self) -> (&str, bool) {
        let (shown, status) = self.status_shown();
        (shown, status && (shown.contains("not exported") || shown.contains("could not")))
    }

    /// The foot of the window: what the last action did, and three readings.
    pub(super) fn status_bar(&self) -> Element<'_, Message> {
        // What the last action said, until the next press, and otherwise a
        // prompt while a gesture waits for its clicks. See `app/said.rs`.
        let (shown, failed) = self.status_line();
        let reading = |words: String| text(words).size(theme::CAPTION_SIZE).color(theme::TEXT_MUTE);
        let bodies = self.doc.body_count();
        let stop = self.long_work.may_be_stopped().map(|doing| {
            crate::ui::tip(
                crate::ui::button_in_a_caption("Stop", Message::LongWorkStopped),
                format!("Stop {doing}"),
            )
        });
        container(
            row![
                text(shown)
                    .size(theme::CAPTION_SIZE)
                    .color(if failed { theme::ERROR } else { theme::TEXT_DIM })
                    .width(Length::Fill),
                stop,
                reading(format!("voxel {:.2} mm", self.doc.voxel_size())),
                reading(format!("{} triangles", self.shared.stats().triangles)),
                reading(format!("{bodies} {}", if bodies == 1 { "body" } else { "bodies" })),
            ]
            .spacing(theme::S4)
            .align_y(Alignment::Center),
        )
        .padding(iced::Padding { top: 3.0, bottom: 3.0, left: theme::S4, right: theme::S4 })
        .width(Length::Fill)
        .style(theme::panel)
        .into()
    }

    /// Every line of the shortcuts card, [`LENS_KEY`] the letter it is, in
    /// the browser build if `browser`, where there is no snip.
    pub(super) fn shortcuts_in(&self, browser: bool) -> Vec<(String, &'static str)> {
        use super::in_browser::{Control, drawn};
        let lens = self.settings.get(&crate::settings::PERSPECTIVE_KEY);
        SHORTCUTS
            .into_iter()
            .filter(|(key, _)| *key != SNIP_KEY || drawn(Control::Snip, browser))
            .map(|(key, what)| {
                (if key == LENS_KEY { lens.to_string() } else { key.to_string() }, what)
            })
            .collect()
    }

    /// Help, Keyboard shortcuts.
    pub(super) fn shortcuts_card(&self) -> Element<'_, Message> {
        let line = |(key, what): &(String, &'static str)| {
            row![
                container(text(key.clone()).size(theme::LABEL_SIZE).color(theme::ACCENT))
                    .width(Length::Fixed(170.0)),
                text(*what).size(theme::LABEL_SIZE).color(theme::TEXT_DIM).width(Length::Fill),
            ]
            .spacing(theme::S3)
        };
        let lines = self.shortcuts_in(super::in_browser::BROWSER);
        let half = lines.len().div_ceil(2);
        let card = container(
            column![
                row![
                    text("Keyboard shortcuts").size(theme::TITLE_SIZE).color(theme::TEXT),
                    space().width(Length::Fill),
                    crate::ui::close_button(Message::ShortcutsClosed),
                ]
                .align_y(Alignment::Center),
                row![
                    column(lines[..half].iter().map(line).map(Element::from))
                        .spacing(theme::S2)
                        .width(Length::Fill),
                    column(lines[half..].iter().map(line).map(Element::from))
                        .spacing(theme::S2)
                        .width(Length::Fill),
                ]
                .spacing(theme::S5),
            ]
            .spacing(theme::S4),
        )
        .padding(theme::S5)
        .max_width(900.0)
        .style(theme::menu_card);
        super::panel::modal_layer(card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{PanelSection, TopMenu};

    fn app() -> Hani {
        Hani::with_tablet(crate::tablet::Tablet::inert())
    }

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn escape(app: &mut Hani) {
        update(
            app,
            Message::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                modifiers: iced::keyboard::Modifiers::default(),
            },
        );
    }

    /// Each card of the menus is a modal: it takes its menu away, holds the
    /// keys while it is up, and goes on Escape or on its own Close.
    #[test]
    fn the_cards_of_the_menus_open_hold_the_keys_and_close() {
        let mut app = app();
        app.welcome = false;
        for (open, close) in [
            (Message::PreferencesOpened, Message::PreferencesClosed),
            (Message::ShortcutsOpened, Message::ShortcutsClosed),
        ] {
            update(&mut app, Message::TopMenuToggled(TopMenu::Edit));
            update(&mut app, open.clone());
            assert!(app.top_menu.is_none(), "the menu stayed open under {open:?}");
            assert!(app.modal_open(), "{open:?} is not modal");
            // A key behind the card does nothing: here, X would mirror.
            let mirrored = app.symmetry_settings();
            update(
                &mut app,
                Message::KeyPressed {
                    key: iced::keyboard::Key::Character("x".into()),
                    modifiers: iced::keyboard::Modifiers::default(),
                },
            );
            assert_eq!(app.symmetry_settings(), mirrored, "a key went past {open:?}");
            escape(&mut app);
            assert!(!app.modal_open(), "Escape left {open:?} up");
            update(&mut app, open.clone());
            update(&mut app, close);
            assert!(!app.modal_open(), "Close left {open:?} up");
        }
    }

    /// "?" does what the button of that name does, and Ctrl and comma still
    /// hides a body, which is why Preferences has no key of its own.
    #[test]
    fn question_mark_is_help() {
        assert!(matches!(
            crate::viewport::shortcut("?", false, true, false),
            Some(Message::Help(crate::message::HelpMessage::Opened))
        ));
        assert!(matches!(
            crate::viewport::shortcut(",", true, false, false),
            Some(Message::ActiveBodyVisibilityToggled)
        ));
    }

    /// Every key the shortcuts card names is a key the application has: the
    /// letters on the card each decode to something.
    #[test]
    fn every_letter_on_the_card_is_a_key() {
        for (key, _) in SHORTCUTS {
            // A line that names Ctrl is a chord, and its letters are decoded
            // with Ctrl held: "Ctrl G" is no bare G.
            let command = key.contains("Ctrl");
            for word in key.split([',', ' ']) {
                if word.len() == 1 && word.chars().all(|c| c.is_ascii_alphabetic()) {
                    assert!(
                        crate::viewport::shortcut(&word.to_lowercase(), command, false, false)
                            .is_some(),
                        "the card names {word}, which is no key"
                    );
                }
            }
        }
    }

    /// The card's line for the number keys names the workspaces where a
    /// number key takes something up, and only those: it said "Pick a
    /// brush" in all four (issue 269, item 4).
    #[test]
    fn the_number_keys_line_names_where_they_take_something_up() {
        use crate::message::Workspace;
        let (_, says) = SHORTCUTS.iter().find(|(key, _)| *key == "1 to 8").expect("the line");
        for workspace in Workspace::ALL {
            let mut app = app();
            app.welcome = false;
            update(&mut app, Message::WorkspaceChosen(workspace));
            let in_hand = |app: &Hani| (app.lit(), app.painting.colour);
            let before = in_hand(&app);
            update(&mut app, Message::LibraryKey(2));
            let took = in_hand(&app) != before;
            assert_eq!(
                says.contains(workspace.label()),
                took,
                "{workspace:?}: the card says {says:?}, and the key took something up: {took}"
            );
        }
    }

    /// The pen and the SpaceMouse are on the Preferences card and in no
    /// block of the panel; since issue 270, piece 5, nor are the tablet's
    /// buttons, the interface's size or THIS APPLICATION, each a panel of
    /// the card's own.
    #[test]
    fn the_devices_are_not_in_the_panel() {
        let card = super::super::preferences::PreferencesPanel::ALL.map(|panel| panel.title());
        assert!(card.contains(&"PEN") && card.contains(&"SPACEMOUSE"), "{card:?}");
        for section in PanelSection::ALL {
            assert!(!card.contains(&section.title()), "{section:?} is still in the panel");
        }
    }
}
