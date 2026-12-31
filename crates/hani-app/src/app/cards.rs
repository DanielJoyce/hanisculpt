// SPDX-License-Identifier: AGPL-3.0-only

//! The status bar at the window's foot; the card of Help, Keyboard shortcuts;
//! and what every card over the window is made of ([`modal_layer`],
//! [`question_card`]), with the one that asks about unsaved work.
//!
//! `docs/WORKSPACES.md` is the design (stage U2). What a panel says is a
//! label, a placeholder and a status line after an action; the status line
//! is here, once, where it was in the title bar, in the export block and
//! beside the Measure button at the same time. What a key does was grey
//! text in the panel; it is on the shortcuts card, and on the tooltips of
//! the controls it sets. The pen and the SpaceMouse are set once and not
//! every stroke, so they left the panel for Preferences, whose card is
//! `app/preferences.rs` since issue 270, piece 5.
use iced::widget::{button, column, container, opaque, row, space, text};
use iced::{Alignment, Element, Length, Padding};

use super::Hani;
use super::top_card::Page;
use crate::app::{ConfirmChoice, SaveMessage};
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

/// The page of every key and held modifier, opened and shut.
#[derive(Debug, Clone)]
pub enum ShortcutsMessage {
    /// Help, Keyboard shortcuts: every key and held modifier, on a card.
    Opened,
    Closed,
}

impl Hani {
    /// What a message of the page of keys does.
    pub(super) fn shortcuts_changed(&mut self, message: ShortcutsMessage) {
        match message {
            ShortcutsMessage::Opened => self.open_page(Page::Shortcuts),
            ShortcutsMessage::Closed => self.close_page(Page::Shortcuts),
        }
    }

    /// What the status bar's line says, and whether it is a refusal: what
    /// [`Hani::status_bar`] draws.
    pub(super) fn status_line(&self) -> (&str, bool) {
        let (shown, status) = self.status_shown();
        (shown, status && self.status.is_a_refusal())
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
                self.not_kept_on_the_bar(),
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
                    crate::ui::close_button(Message::Shortcuts(ShortcutsMessage::Closed)),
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
        modal_layer(card)
    }
}

/// One answer to a [`question_card`]: its button, and what it sends.
pub(super) struct Reply {
    pub(super) label: &'static str,
    /// What it says on hover, if its label and the question do not.
    pub(super) what: Option<&'static str>,
    /// Nothing while it is greyed.
    pub(super) sends: Option<Message>,
    pub(super) style: fn(&iced::Theme, button::Status) -> button::Style,
}

impl Hani {
    /// The modal prompt shown when an action would discard unsaved work.
    ///
    /// Two layers, and both are load bearing. `modal_layer` is full size and
    /// swallows presses, because iced 0.14 has no modal and a bare `stack!`
    /// layer lets clicks through to the sliders and the Reset button
    /// underneath. The card sits on it, centred, using `menu_card` rather than
    /// `overlay_card`: at 0.82 alpha over the translucent debug overlay neither
    /// was readable.
    pub(super) fn confirm_card(&self, pending: &super::PendingAction) -> Element<'_, Message> {
        question_card(
            "Unsaved changes",
            // Names the document and the action, because "are you sure?" on
            // its own does not say what is about to be lost.
            format!("{} will discard the changes to {}.", pending.describe(), self.document_name()),
            [
                Reply {
                    label: "Save",
                    what: None,
                    sends: Some(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Save))),
                    style: theme::tool_button_active,
                },
                Reply {
                    label: "Discard",
                    what: None,
                    sends: Some(Message::Save(SaveMessage::ConfirmAnswered(
                        ConfirmChoice::Discard,
                    ))),
                    style: theme::danger_button,
                },
                Reply {
                    label: "Cancel",
                    what: None,
                    sends: Some(Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Cancel))),
                    style: theme::tool_button,
                },
            ],
        )
    }
}

/// A button of a card that asks something: an answer to it.
pub(super) fn answer_button<'a>(
    label: &'static str,
    sends: Option<Message>,
    style: fn(&iced::Theme, button::Status) -> button::Style,
) -> iced::widget::Button<'a, Message> {
    button(text(label).size(theme::TEXT_SIZE))
        .padding(Padding { top: theme::S2, bottom: theme::S2, left: theme::S5, right: theme::S5 })
        .style(style)
        .on_press_maybe(sends)
}

/// A question about work that would be lost, over everything: the
/// unsaved-work prompt, and a name another kept sculpt has.
pub(super) fn question_card<'a, const REPLIES: usize>(
    heading: &'static str,
    asks: String,
    replies: [Reply; REPLIES],
) -> Element<'a, Message> {
    let replies = replies.into_iter().map(|reply| {
        crate::ui::tip_maybe(answer_button(reply.label, reply.sends, reply.style), reply.what)
    });
    let card = container(
        column![
            text(heading).size(theme::TEXT_SIZE).color(theme::TEXT),
            // A name with no space in it can be wider than the window.
            text(asks)
                .size(theme::TEXT_SIZE_SMALL)
                .color(theme::TEXT_DIM)
                .wrapping(text::Wrapping::WordOrGlyph),
            iced::widget::Row::with_children(replies).spacing(theme::S3),
        ]
        .spacing(theme::S4),
    )
    .padding(theme::S5)
    .style(theme::menu_card);
    modal_layer(card)
}

/// Centre a modal card on a layer that dims the application and swallows the
/// presses that would otherwise reach it.
///
/// # The dimming was never the part that made it modal
///
/// Every one of the three cards used to build this shape itself, with a
/// comment saying the scrim "swallows presses". It did not. `theme::scrim` is
/// a `container` *style*, and `container::update`
/// (`iced_widget-0.14.2/src/container.rs:298`) forwards the event to its child
/// and returns: it never calls `shell.capture_event`, so a press over the
/// dimmed area travelled straight on to the shader widget underneath and
/// sculpted the model the card was asking about. `iced::widget::opaque` is the
/// piece that was missing: it captures mouse presses inside its bounds
/// (`helpers.rs:577`), and `Stack::update` walks its children topmost-first and
/// stops at the first capture (`stack.rs:249-264`), so the layers below never
/// see it.
///
/// This is a legal capture under the rule the viewport is written to: **only
/// bounds-checked events may capture**. `opaque` captures presses only, only
/// when the cursor is over it, never a move and never a release, so a drag
/// that started before the card appeared still ends properly.
///
/// The window's resize strips are stacked *above* the card in `view`, so they
/// keep working: reverse traversal reaches them first.
pub(super) fn modal_layer<'a>(card: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    opaque(
        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(theme::scrim),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::PreferencesMessage;
    use crate::app::test_support::escape;
    use crate::app::{
        KeysMessage, OutlinerMessage, PanelSection, TopMenu, Workspace, WorkspaceMessage,
    };

    fn app() -> Hani {
        Hani::with_tablet(crate::tablet::Tablet::inert())
    }

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    /// Each card of the menus is a modal: it takes its menu away, holds the
    /// keys while it is up, and goes on Escape or on its own Close.
    #[test]
    fn the_cards_of_the_menus_open_hold_the_keys_and_close() {
        let mut app = app();
        app.page = None;
        for (open, close) in [
            (
                Message::Preferences(PreferencesMessage::Opened),
                Message::Preferences(PreferencesMessage::Closed),
            ),
            (
                Message::Shortcuts(ShortcutsMessage::Opened),
                Message::Shortcuts(ShortcutsMessage::Closed),
            ),
        ] {
            update(&mut app, Message::TopMenuToggled(TopMenu::Edit));
            update(&mut app, open.clone());
            assert!(app.menu.is_none(), "the menu stayed open under {open:?}");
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
            Some(Message::Help(crate::app::HelpMessage::Opened))
        ));
        assert!(matches!(
            crate::viewport::shortcut(",", true, false, false),
            Some(Message::Outliner(OutlinerMessage::ActiveVisibilityToggled))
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
        let (_, says) = SHORTCUTS.iter().find(|(key, _)| *key == "1 to 8").expect("the line");
        for workspace in Workspace::ALL {
            let mut app = app();
            app.page = None;
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
            let in_hand = |app: &Hani| (app.lit(), app.painting.colour);
            let before = in_hand(&app);
            update(&mut app, Message::Keys(KeysMessage::Library(2)));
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
