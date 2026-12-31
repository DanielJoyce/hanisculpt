// SPDX-License-Identifier: AGPL-3.0-only

//! The welcome card: what to begin with, the files used last, and a few keys.
//!
//! Structure ported from SindriCAD's `src/ui/welcome.ts` -- a modal over a
//! scrim, the lockup at the head, local actions and the recent list down the
//! left, a second column beside them, and "show this on startup" along the
//! foot. **The content is ported and the code is not**, which is the standing
//! rule between these two applications: that one is a Tauri webview and this is
//! a Rust binary drawing through iced, and pretending otherwise is how a port
//! turns into a rewrite of the wrong half.
//!
//! # Two things deliberately did not come across
//!
//! **The remote pane.** SindriCAD's right column is a frame of a page on its
//! own website. This one carries a welcome, a link to the repository, and the
//! keys, which a first-time user cannot get anywhere else; it fetches nothing.
//!
//! **The account row.** SindriCAD offers a sign-in and shows an avatar. This
//! application has no sign-in at all, and that is a decision rather than an
//! omission: a bug report is an issue the user files on GitHub themselves
//! (`report.rs`), so the application never holds a credential.
//!
//! Whether it opens as the application starts is a setting
//! (`settings::WELCOME_SHOWN`).

use iced::widget::{button, checkbox, column, container, row, space, text};
use iced::{Alignment, Element, Length, Padding};

use super::Hani;
use super::cards::modal_layer;
use super::top_card::Page;
use crate::app::{DocumentMessage, LinkMessage};
use crate::message::Message;
use crate::theme;

/// The most characters of a recent file's folder the welcome screen's
/// column shows: roughly what fits it at `TEXT_SIZE_SMALL`. iced has no
/// ellipsis and a `Length::Fixed` column does not clip its children, so a
/// longer one ran straight through the keys listed beside it.
const RECENT_COLUMN: usize = 34;

/// And of its name, which is drawn larger, at `TEXT_SIZE`: more of it is
/// broken into two lines.
const RECENT_NAME: usize = 28;

/// The welcome screen, and whether it comes up at a start.
#[derive(Debug, Clone)]
pub enum WelcomeMessage {
    /// Show the welcome screen, from the Help menu.
    Opened,
    /// Dismiss it. Escape does this too.
    Closed,
    /// The "show this on startup" tick, which is written through immediately:
    /// a preference that only lands when the dialog is dismissed the right way
    /// is one that silently forgets.
    OnStartupSet(bool),
}

impl Hani {
    /// What a message of the welcome screen does.
    pub(super) fn welcome_changed(&mut self, message: WelcomeMessage) {
        match message {
            WelcomeMessage::Opened => self.open_page(Page::Welcome),
            // Nothing to do: `dismisses_the_welcome` already cleared the flag
            // before dispatch, which is what closes it for every other button
            // on the card too.
            WelcomeMessage::Closed => {}
            WelcomeMessage::OnStartupSet(show) => {
                self.settings.set(&crate::settings::WELCOME_SHOWN, show);
                self.keep_settings();
            }
        }
    }

    /// The welcome screen.
    ///
    /// Two columns: what to do down the left, the welcome and the keys down
    /// the right, "show this on startup" along the foot. Nothing on it leads
    /// off the machine but the update button. The keys are there because
    /// there is no manual yet; they are deliberately few, and everything here
    /// is also discoverable in the interface.
    pub(super) fn welcome_card(&self) -> Element<'_, Message> {
        self.welcome_card_in(super::in_browser::BROWSER)
    }

    /// A file of the recent list, for each of the two views of it: its tip,
    /// and what a press does. The tip is the whole path, which neither view
    /// has room for. One this build refused is greyed, and its tip says why
    /// (issue 526).
    pub(super) fn recent_row(&self, path: &std::path::Path) -> (String, Option<Message>) {
        let shown = path.display();
        match self.recent.refusal(path) {
            Some(why) => (format!("{shown}\n{why}"), None),
            None => (
                shown.to_string(),
                Some(Message::Document(DocumentMessage::OpenRecent(path.to_path_buf()))),
            ),
        }
    }

    /// [`Self::welcome_card`], in the browser build if `browser`: its two
    /// ticks are not drawn there, where nothing reads them
    /// (`app/in_browser.rs`), and Close keeps the right of the foot.
    pub(super) fn welcome_card_in(&self, browser: bool) -> Element<'_, Message> {
        use super::in_browser::{Control, drawn};
        // Haniko and the name, the picture the maintainer gave for this
        // screen. See `logo.rs`.
        let lockup = crate::logo::lockup(112.0);

        type ButtonStyle = fn(&iced::Theme, button::Status) -> button::Style;
        let action = |label: &'static str,
                      what: Option<&'static str>,
                      message: Message,
                      style: ButtonStyle| {
            crate::ui::tip_maybe(
                button(text(label).size(theme::TEXT_SIZE))
                    .width(Length::Fill)
                    .padding(Padding {
                        top: theme::S2,
                        bottom: theme::S2,
                        left: theme::S4,
                        right: theme::S4,
                    })
                    .style(style)
                    .on_press(message),
                what,
            )
        };

        let mut left = column![
            action(
                "New sculpt",
                Some("Start again from a ball"),
                Message::Document(DocumentMessage::NewSculpt),
                theme::tool_button_active
            ),
            action(
                "Open…",
                None,
                Message::Document(DocumentMessage::OpenRequested),
                theme::tool_button
            ),
            action(
                "Import mesh…",
                Some("As the whole sculpt"),
                Message::Document(DocumentMessage::ImportRequested),
                theme::tool_button
            ),
        ]
        .spacing(theme::S2)
        .width(Length::Fixed(220.0));
        // In a browser, the sculpts it keeps. See `app/shelf.rs`.
        #[cfg(target_arch = "wasm32")]
        {
            left = left.push(action(
                "Sculpts in this browser…",
                None,
                Message::Shelf(crate::app::ShelfMessage::Opened),
                theme::tool_button,
            ));
        }

        // The recent list, exactly as SindriCAD presents it: the file name
        // first and the directory under it, because the name is what anyone
        // scans for and the directory is only ever the tiebreak.
        let recent = self.recent.paths();
        if !recent.is_empty() {
            left = left.push(space::vertical().height(theme::S3));
            left = left.push(text("Recent").size(theme::TEXT_SIZE_SMALL).color(theme::TEXT_DIM));
            for path in recent.iter().take(6) {
                let name = crate::files::shown_within(
                    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy(),
                    RECENT_NAME,
                );
                let folder = path.parent().map_or_else(String::new, |folder| {
                    crate::files::shown_path_within(folder, RECENT_COLUMN)
                });
                let (tip, open) = self.recent_row(path);
                left = left.push(crate::ui::tip(
                    button(
                        column![
                            text(name).size(theme::TEXT_SIZE).color(if open.is_some() {
                                theme::TEXT
                            } else {
                                theme::TEXT_MUTE
                            }),
                            text(folder).size(theme::TEXT_SIZE_SMALL).color(theme::TEXT_DIM),
                        ]
                        .spacing(1),
                    )
                    .width(Length::Fill)
                    .padding(Padding {
                        top: theme::S2,
                        bottom: theme::S2,
                        left: theme::S3,
                        right: theme::S3,
                    })
                    .style(theme::tool_button)
                    .on_press_maybe(open),
                    tip,
                ));
            }
        }

        // **The right column is the welcome and the keys.** It carried
        // TinkerAtlas's articles, a sign-in and two buttons to that site until
        // 2026-11-26, when the maintainer asked for the links to the external
        // website to go. The keys moved up into the space: they are the one
        // thing a first-time user cannot get anywhere else.
        let heading = column![
            text("Welcome to HaniSculpt").size(theme::TITLE_SIZE).color(theme::TEXT),
            text("A sculpting tool for people who print what they make.")
                .size(theme::TEXT_SIZE)
                .color(theme::TEXT_DIM),
            // The repository, asked for on 2026-11-26. See `links.rs`.
            crate::ui::tip(
                button(
                    text(crate::links::REPOSITORY.trim_start_matches("https://"))
                        .size(theme::TEXT_SIZE_SMALL)
                        .color(theme::ACCENT)
                )
                .padding(0)
                .style(theme::section_heading)
                .on_press(Message::Link(LinkMessage::Opened(crate::links::REPOSITORY.to_string()))),
                "The source, the releases and the issues",
            ),
        ]
        .spacing(theme::S1);

        // **The wording comes from the offer, because the direction is not
        // always forward.** A rollback publishes a higher `seq` naming a LOWER
        // build, so the user can legitimately be offered an older ordinal and
        // calling that an upgrade would be a small lie told on every launch.
        // `headline` is the one place that decides; see `update::Offer`.
        // **A real button, not a coloured line of text.** This was
        // `.padding(0)` with `tool_button`, which drew no fill and gave the
        // pointer almost nothing to hit -- a Windows tester clicked it and
        // reported that nothing happened. Accent-filled and padded like every
        // other primary action in the application, so it reads as pressable and
        // has a target worth aiming at.
        let update: Element<'_, Message> = match self.update_button() {
            Some((label, action)) => {
                // **No `on_press` while busy**, which is what actually disables
                // an iced button -- and the swap can take a minute on Windows,
                // where it waits for antivirus to release the staged file.
                button(text(label).size(theme::TEXT_SIZE_SMALL))
                    .padding(Padding {
                        top: theme::S2,
                        bottom: theme::S2,
                        left: theme::S4,
                        right: theme::S4,
                    })
                    .style(theme::tool_button_active)
                    .on_press_maybe(action)
                    .into()
            }
            None => space::horizontal().into(),
        };

        // **The refusal goes here, next to the button that produced it**, and
        // not only in the status line: this card is drawn over a full-window
        // scrim and returns before every other card in `view`, so the status
        // line beneath it cannot be read while the card is up. An install
        // started from the button above therefore had exactly one place to
        // report a failure, and that place was behind this card. That is why
        // the Windows relaunch error has never been read by anyone.
        //
        // **Above the foot row and not inside it**, which is a layout decision
        // and not a preference. The row already holds two checkboxes, the
        // update button and Close, and iced lays a row out in index order,
        // giving each shrink-sized child the width still unspent and then
        // subtracting what it took (`iced_core`'s `layout::flex::resolve`). A
        // wrapped sentence placed before Close therefore reports the width of
        // its widest line and leaves Close with nothing -- and Close is the
        // button the refusal itself tells the user to press.
        //
        // The first draft of this wrapped the update BUTTON instead, which put
        // the sentence inside the row while this comment claimed it had not.
        let mut ticks = row![].spacing(theme::S3).align_y(Alignment::Center);
        if drawn(Control::WelcomeOnStartup, browser) {
            ticks = ticks.push(
                checkbox(self.settings.get(&crate::settings::WELCOME_SHOWN))
                    .label("Show this screen on startup")
                    .on_toggle(|value| Message::Welcome(WelcomeMessage::OnStartupSet(value)))
                    .text_size(theme::TEXT_SIZE_SMALL),
            );
        }
        // **Every outbound connection has exactly one visible switch**, and
        // this is the updater's. In a browser there is no outbound check to
        // switch (`update::check` is inert there), so no switch.
        if drawn(Control::CheckForUpdates, browser) {
            ticks = ticks.push(self.updates_tick(theme::TEXT_SIZE_SMALL));
        }
        // With neither tick, an empty row of no width: the spaces either
        // side of the update button still push Close to the right.
        let foot = row![
            ticks,
            space::horizontal(),
            update,
            space::horizontal(),
            crate::ui::tip(
                button(text("Close").size(theme::TEXT_SIZE))
                    .padding(Padding {
                        top: theme::S2,
                        bottom: theme::S2,
                        left: theme::S5,
                        right: theme::S5
                    })
                    .style(theme::tool_button)
                    .on_press(Message::Welcome(WelcomeMessage::Closed)),
                "Help, Welcome screen brings it back",
            ),
        ]
        .align_y(Alignment::Center)
        .spacing(theme::S3);

        // **The refusal goes above that row, full width**, and not only in the
        // status line: this card is drawn over a full-window scrim and returns
        // before every other card in `view`, so the status line beneath it
        // cannot be read while the card is up. An install started from the
        // button in the row above therefore had exactly one place to report a
        // failure, and that place was behind this card. That is why the Windows
        // relaunch error has never been read by anyone.
        let foot: Element<'_, Message> = match &self.update_failure {
            Some(why) => column![
                text(why.as_str())
                    .size(theme::CAPTION_SIZE)
                    .color(theme::ERROR)
                    .width(Length::Fill),
                foot,
            ]
            .spacing(theme::S2)
            .into(),
            None => foot.into(),
        };

        // **The keys stay**: what a first-time user needs before opening Help.
        let key = |keys: &'static str, what: &'static str| {
            row![
                container(text(keys).size(theme::CAPTION_SIZE).color(theme::ACCENT))
                    .width(Length::Fixed(72.0)),
                text(what).size(theme::CAPTION_SIZE).color(theme::TEXT_DIM),
            ]
            .spacing(theme::S2)
        };
        let keys = row![
            column![
                key("1 to 8", "pick from the palette"),
                key("shift", "smooth, while held"),
                key("ctrl / alt", "carve instead of add"),
                key("[ and ]", "brush size"),
                key("s / u drag", "size and strength"),
            ]
            .spacing(2)
            .width(Length::Fill),
            column![
                key("x y z", "mirror across a plane"),
                key("w", "move and turn, in Transform"),
                key("m", "mask, to protect what you have"),
                key("ctrl+Z", "undo, a whole stroke at a time"),
                key("space", "the current tool's settings"),
            ]
            .spacing(2)
            .width(Length::Fill),
        ]
        .spacing(theme::S4);

        let right = column![heading, keys].spacing(theme::S4).width(Length::Fill);
        let card = container(
            column![lockup, row![left, right].spacing(theme::S5), foot,].spacing(theme::S4),
        )
        .padding(theme::S5)
        .max_width(820.0)
        .style(theme::menu_card);

        modal_layer(card)
    }
}
