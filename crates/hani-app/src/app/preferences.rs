// SPDX-License-Identifier: AGPL-3.0-only

//! Edit, Preferences: five panels that fold (issue 270, piece 5).
//!
//! PEN, TABLET BUTTONS, SPACEMOUSE, INTERFACE SIZE and THIS APPLICATION.
//! TABLET BUTTONS is the pen's buttons block, out of PEN. PRINTER and
//! SLICER were here, and are Print's SLICER AND PRINTER on the Export tab
//! (`app/kept_settings.rs`); the paint's three numbers were here, and are
//! FILM's on Paint's Layers tab (piece 4, `app/pooling.rs`).
//!
//! The folds are this card's own and not blocks of the dock
//! ([`PanelSection`](crate::message::PanelSection)): the card is the same
//! in every workspace, and what is open is held for the session, in
//! memory, and kept in no file, as the dock's is. All five start open.
//! The heading is the dock's, `crate::ui::heading`.
//!
//! In the browser build a panel with nothing that works there is not drawn
//! (`app/in_browser.rs`): of the five, INTERFACE SIZE alone is.

use iced::widget::{Column, checkbox, column, container, row, scrollable, space, text};
use iced::{Alignment, Element, Length};

use super::Hani;
use super::in_browser::{BROWSER, Control, drawn};
use crate::message::Message;
use crate::theme;

/// The update tick's tip, wherever it is drawn: here, the welcome screen
/// and the Help menu, which are one setting.
pub(super) const fn updates_tip(when: crate::update::When) -> &'static str {
    use crate::update::When;
    match when {
        // What the switch does when it is thrown (`Message::UpdateCheckSet`).
        When::Never | When::Always => {
            "Ask whether there is a newer build each time the application starts"
        }
        // Set in `update.conf` by hand.
        When::Welcome => {
            "Ask whether there is a newer build when the application starts with its welcome screen"
        }
    }
}

/// The welcome tick's tip, here and on the welcome screen.
pub(super) const WELCOME_TIP: &str = "Show the welcome screen each time the application starts";

/// One of Preferences' panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreferencesPanel {
    Pen,
    TabletButtons,
    SpaceMouse,
    InterfaceSize,
    ThisApplication,
}

impl PreferencesPanel {
    /// Every one, in the order the card reads, down the first column and
    /// then the second. Each one's place here is its index into what is
    /// open.
    pub const ALL: [PreferencesPanel; 5] = [
        PreferencesPanel::Pen,
        PreferencesPanel::TabletButtons,
        PreferencesPanel::SpaceMouse,
        PreferencesPanel::InterfaceSize,
        PreferencesPanel::ThisApplication,
    ];

    pub fn title(self) -> &'static str {
        match self {
            PreferencesPanel::Pen => "PEN",
            PreferencesPanel::TabletButtons => "TABLET BUTTONS",
            PreferencesPanel::SpaceMouse => "SPACEMOUSE",
            PreferencesPanel::InterfaceSize => "INTERFACE SIZE",
            PreferencesPanel::ThisApplication => "THIS APPLICATION",
        }
    }

    /// What its heading says on hover.
    fn tip(self) -> &'static str {
        match self {
            PreferencesPanel::Pen => "Whether the pen is seen, and what its pressure and tilt do",
            PreferencesPanel::TabletButtons => {
                "What each button on the pen and the tablet does; pressed here, its row lights"
            }
            PreferencesPanel::SpaceMouse => {
                "How the SpaceMouse moves the view, and what its buttons do"
            }
            PreferencesPanel::InterfaceSize => "How big the whole interface is drawn",
            PreferencesPanel::ThisApplication => {
                "Updates, the welcome screen, the worker threads and the memory ceiling"
            }
        }
    }

    /// The controls in it, as `app/in_browser.rs` names them.
    fn controls(self) -> &'static [Control] {
        match self {
            PreferencesPanel::Pen => &[Control::Pen],
            PreferencesPanel::TabletButtons => &[Control::TabletButtons],
            PreferencesPanel::SpaceMouse => &[Control::SpaceMouse],
            PreferencesPanel::InterfaceSize => &[Control::InterfaceSize],
            PreferencesPanel::ThisApplication => &[
                Control::CheckForUpdates,
                Control::WelcomeOnStartup,
                Control::WorkerThreads,
                Control::MemoryCeiling,
            ],
        }
    }

    /// Whether it is drawn at all, in the browser build if `browser`: only
    /// if something in it is.
    pub(super) fn listed(self, browser: bool) -> bool {
        self.controls().iter().any(|control| drawn(*control, browser))
    }
}

/// Which of Preferences' panels are open: all of them, at first. For the
/// session; not kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PreferenceFolds([bool; PreferencesPanel::ALL.len()]);

impl Default for PreferenceFolds {
    fn default() -> Self {
        Self([true; PreferencesPanel::ALL.len()])
    }
}

impl PreferenceFolds {
    pub(super) fn open(&self, panel: PreferencesPanel) -> bool {
        self.0[panel as usize]
    }

    pub(super) fn toggle(&mut self, panel: PreferencesPanel) {
        self.0[panel as usize] = !self.0[panel as usize];
    }
}

impl Hani {
    /// Whether what is in `panel` is on the screen: Preferences up, and the
    /// panel drawn in this build and open. The pen's readout and the lit
    /// rows ask for frames only while it is (`app/redraw.rs`).
    pub(super) fn preference_shown(&self, panel: PreferencesPanel) -> bool {
        self.preferences && panel.listed(BROWSER) && self.preference_folds.open(panel)
    }

    /// Edit, Preferences.
    pub(super) fn preferences_card(&self) -> Element<'_, Message> {
        self.preferences_card_in(BROWSER)
    }

    /// [`Self::preferences_card`], as the browser build draws it if
    /// `browser`.
    pub(super) fn preferences_card_in(&self, browser: bool) -> Element<'_, Message> {
        use PreferencesPanel as P;
        let stack = |panels: &[PreferencesPanel]| -> Option<Element<'_, Message>> {
            let drawn: Vec<Element<'_, Message>> = panels
                .iter()
                .filter(|panel| panel.listed(browser))
                .map(|panel| self.preference_panel(*panel, browser))
                .collect();
            (!drawn.is_empty())
                .then(|| Column::with_children(drawn).spacing(theme::S3).width(Length::Fill).into())
        };
        let columns = [
            stack(&[P::Pen, P::TabletButtons]),
            stack(&[P::SpaceMouse, P::InterfaceSize, P::ThisApplication]),
        ];
        let body = iced::widget::Row::with_children(columns.into_iter().flatten())
            .spacing(theme::S5)
            .padding(iced::Padding { right: theme::S4, ..iced::Padding::ZERO });
        let card = container(
            column![
                row![
                    text("Preferences").size(theme::TITLE_SIZE).color(theme::TEXT),
                    space().width(Length::Fill),
                    crate::ui::close_button(Message::PreferencesClosed),
                ]
                .align_y(Alignment::Center),
                scrollable(body).height(Length::Shrink),
            ]
            .spacing(theme::S4),
        )
        .padding(theme::S5)
        .max_width(620.0)
        .max_height(640.0)
        .style(theme::menu_card);
        super::panel::modal_layer(card)
    }

    /// One panel: its heading, which folds it, and under it, while it is
    /// open, what is in it.
    fn preference_panel(&self, panel: PreferencesPanel, browser: bool) -> Element<'_, Message> {
        let open = self.preference_folds.open(panel);
        let heading = crate::ui::tip(
            crate::ui::heading(panel.title(), open, Message::PreferencesFolded(panel), None),
            panel.tip(),
        );
        if !open {
            return heading;
        }
        let body = match panel {
            PreferencesPanel::Pen => self.pen_panel(),
            // See `app/pen_buttons.rs`.
            PreferencesPanel::TabletButtons => self.pen_buttons_block(),
            PreferencesPanel::SpaceMouse => self.spacemouse_panel(),
            // See `app/ui_scale.rs`.
            PreferencesPanel::InterfaceSize => self.scale_block(),
            PreferencesPanel::ThisApplication => self.this_application(browser),
        };
        column![heading, body].spacing(theme::S2).into()
    }

    /// THIS APPLICATION: the update check, and a build skipped; the welcome
    /// screen; the worker threads. Each only where it does something
    /// (`app/in_browser.rs`).
    ///
    /// While none of the three is drawn in a browser, [`PreferencesPanel::listed`]
    /// leaves the whole panel out there and the checks below decide nothing.
    /// They are kept so that the day one of the three works in a browser
    /// (the worker threads, say), the panel is listed for it and the other
    /// two still stay out.
    fn this_application(&self, browser: bool) -> Element<'_, Message> {
        let mut block = column![].spacing(theme::S2);
        if drawn(Control::CheckForUpdates, browser) {
            block = block.push(crate::ui::tip(
                checkbox(self.update_settings.when != crate::update::When::Never)
                    .label("Check for updates")
                    .on_toggle(Message::UpdateCheckSet)
                    .text_size(theme::LABEL_SIZE),
                updates_tip(self.update_settings.when),
            ));
            // See `app/kept_settings.rs`.
            if let Some(skipped) = self.skipped_build_row() {
                block = block.push(skipped);
            }
        }
        if drawn(Control::WelcomeOnStartup, browser) {
            block = block.push(crate::ui::tip(
                checkbox(self.welcome_on_startup)
                    .label("Welcome screen on startup")
                    .on_toggle(Message::WelcomeOnStartupSet)
                    .text_size(theme::LABEL_SIZE),
                WELCOME_TIP,
            ));
        }
        if drawn(Control::WorkerThreads, browser) {
            // See `app/cores.rs`.
            block = block.push(self.cores_row());
        }
        if drawn(Control::MemoryCeiling, browser) {
            // See `app/ceiling.rs`.
            block = block.push(self.ceiling_row());
        }
        block.into()
    }
}

#[cfg(test)]
mod tests;
