// SPDX-License-Identifier: AGPL-3.0-only

//! The menus of the title bar, dropped from their names: File, Edit, View and
//! Help. The bar itself is `Hani::header`, in `app/panel.rs`.

use iced::widget::{button, checkbox, column, container, row, space, text};
use iced::{Alignment, Element, Length, Padding};

use super::Hani;
use crate::app::{
    BugReportMessage, LinkMessage, PreferencesMessage, PrintMessage, ShortcutsMessage,
    UpdateMessage, ViewMessage, WelcomeMessage,
};
use crate::app::{
    DocumentMessage, ExportFormat, ExportMessage, MaskMessage, OutlinerMessage, SaveMessage,
};
use crate::icon;
use crate::message::Message;
use crate::theme;

/// The Help menu's *Snip and report...*, on hover.
pub(super) const SNIP_TIP: &str =
    "A picture of part of the window, marked up, as an issue on GitHub";

/// A menu on the bar along the top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopMenu {
    File,
    Edit,
    View,
    Help,
}

impl TopMenu {
    pub const ALL: [TopMenu; 4] = [TopMenu::File, TopMenu::Edit, TopMenu::View, TopMenu::Help];

    pub fn label(self) -> &'static str {
        match self {
            TopMenu::File => "File",
            TopMenu::Edit => "Edit",
            TopMenu::View => "View",
            TopMenu::Help => "Help",
        }
    }
}

impl Hani {
    /// The panel that drops from an open top bar menu.
    ///
    /// Positioned with the same padding trick the tool menu uses, since
    /// the widget tree is already a `stack!` over the viewport and iced 0.14 has
    /// no popup of its own. That is also why `iced_aw` is not here: it lags iced
    /// releases, and this codebase is pinned to iced 0.14 and wgpu 27 for
    /// reasons that have already cost a session.
    pub(super) fn top_menu_panel(&self, which: TopMenu) -> Element<'_, Message> {
        self.top_menu_panel_in(which, super::in_browser::BROWSER)
    }

    /// [`Self::top_menu_panel`], in the browser build if `browser`: the File
    /// menu's *Open in OrcaSlicer* and *Check the printer*, and the Help
    /// menu's *Snip and report...*, *Check for updates* and the offer under
    /// it, are not drawn there (`app/in_browser.rs`).
    /// The browser's own File items (the sculpts kept in the browser) are
    /// still by `cfg`, as they need what only the browser build has.
    pub(super) fn top_menu_panel_in(&self, which: TopMenu, browser: bool) -> Element<'_, Message> {
        use super::in_browser::{Control, drawn};
        // Each entry says more of what it does on hover.
        let entry = |label: &'static str, what: Option<&'static str>, message: Message| {
            crate::ui::side_tip_maybe(
                button(text(label).size(theme::TEXT_SIZE_SMALL))
                    .width(Length::Fill)
                    .padding(theme::PAD_MENU_ITEM)
                    .style(theme::section_heading)
                    .on_press(message),
                what,
            )
        };
        // An entry with its key at the right, the way every menu bar shows
        // one. Greyed when there is nothing for it to do.
        let keyed = |label: &'static str,
                     key: &'static str,
                     what: Option<&'static str>,
                     message: Option<Message>| {
            crate::ui::side_tip_maybe(
                button(
                    row![
                        text(label).size(theme::TEXT_SIZE_SMALL).width(Length::Fill),
                        text(key).size(theme::CAPTION_SIZE).color(theme::TEXT_MUTE),
                    ]
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding(theme::PAD_MENU_ITEM)
                .style(theme::section_heading)
                .on_press_maybe(message),
                what,
            )
        };
        // A view setting: a tick and its name.
        let switch = |label: &'static str, on: bool, message: Message| {
            container(
                checkbox(on)
                    .label(label)
                    .on_toggle(move |_| message.clone())
                    .text_size(theme::TEXT_SIZE_SMALL),
            )
            .padding(theme::PAD_MENU_ITEM)
        };
        let separator = || {
            container(text("").size(1))
                .width(Length::Fill)
                .height(Length::Fixed(1.0))
                .style(theme::panel)
        };

        let body = match which {
            TopMenu::File => {
                let exports = ExportFormat::ALL.into_iter().fold(
                    column![].spacing(1),
                    |assembled, format| {
                        assembled.push(entry(
                            match format {
                                ExportFormat::Stl => "Export STL…",
                                ExportFormat::Obj => "Export OBJ…",
                                ExportFormat::ThreeMf => "Export 3MF…",
                                ExportFormat::Ply => "Export PLY, in colour…",
                                ExportFormat::Textured => "Export OBJ with a texture…",
                                ExportFormat::Glb => "Export GLB, texture inside…",
                            },
                            Some(super::tips::export(format)),
                            Message::Export(ExportMessage::Requested(format)),
                        ))
                    },
                );
                // Recent files, if there are any. Shown by file name, since the
                // full path is usually far wider than the menu -- but a name on
                // its own is ambiguous across directories, so the path goes in
                // the status line when one is chosen.
                let recent =
                    self.recent.paths().iter().fold(column![].spacing(1), |assembled, path| {
                        let label = crate::files::shown(
                            path.file_name().unwrap_or(path.as_os_str()).to_string_lossy(),
                        );
                        let (tip, open) = self.recent_row(path);
                        assembled.push(
                            row![
                                container(crate::ui::side_tip(
                                    button(text(label).size(theme::TEXT_SIZE_SMALL))
                                        .width(Length::Fill)
                                        .padding(theme::PAD_MENU_ITEM)
                                        .style(theme::section_heading)
                                        .on_press_maybe(open),
                                    tip,
                                ))
                                .width(Length::Fill),
                                crate::ui::icon_button(icon::IconName::Close, "Forget this file")
                                    .drawing(crate::ui::Drawing::Inline)
                                    .fitted(theme::PAD_CHOICE)
                                    .quiet()
                                    .on_press(Message::Document(DocumentMessage::RecentForgotten(
                                        path.clone()
                                    ))),
                            ]
                            .align_y(iced::Alignment::Center),
                        )
                    });

                let mut items = column![
                    entry(
                        "New",
                        Some("Start again from a ball"),
                        Message::Document(DocumentMessage::NewSculpt)
                    ),
                    entry("Open…", None, Message::Document(DocumentMessage::OpenRequested)),
                    // "and replace" because that is what it does: the mesh
                    // becomes the whole document, and every body already in it
                    // goes. Named "Import mesh…" it read as an add, which is
                    // the one thing it is not -- and the day importing a mesh
                    // AS a new body ships, both entries can sit here and say
                    // which is which.
                    entry(
                        "Import and replace…",
                        Some("In place of every body"),
                        Message::Document(DocumentMessage::ImportRequested)
                    ),
                ]
                .spacing(1);
                // Only when there is one to recover. A permanently greyed item
                // would say "this application crashes" every time the menu is
                // opened. Discard with it: once none is offered, none is
                // offered again until the next start (issue 558).
                if self.offers_a_net() {
                    items = items
                        .push(entry(
                            "Recover autosave",
                            Some("What was kept when the application last stopped"),
                            Message::Document(DocumentMessage::RecoverAutosave),
                        ))
                        .push(entry(
                            "Discard autosave",
                            Some("What was kept when the application last stopped, unopened"),
                            Message::Document(DocumentMessage::DiscardAutosave),
                        ));
                }
                if !self.recent.is_empty() {
                    items = items.push(separator()).push(
                        text("RECENT")
                            .size(theme::CAPTION_SIZE)
                            .color(theme::TEXT_MUTE)
                            .width(Length::Fill),
                    );
                    items = items.push(recent);
                    // The list is kept in a file, so it is the user's to clear
                    // (`app/kept_settings.rs`).
                    items = items.push(entry(
                        "Clear recent files",
                        None,
                        Message::Document(DocumentMessage::RecentCleared),
                    ));
                    items = items.push(separator());
                }
                let items = items
                    .push(entry("Save", None, Message::Save(SaveMessage::Requested)))
                    .push(entry("Save As…", None, Message::Save(SaveMessage::AsRequested)));
                // In a browser, Save keeps the sculpt there; these list what
                // it keeps and download one. See `app/shelf.rs`.
                #[cfg(target_arch = "wasm32")]
                let items = items
                    .push(entry(
                        "Sculpts in this browser…",
                        None,
                        Message::Shelf(crate::app::ShelfMessage::Opened),
                    ))
                    .push(entry(
                        "Save to computer",
                        None,
                        Message::Shelf(crate::app::ShelfMessage::ToComputer),
                    ));
                let items = items.push(separator()).push(exports);
                // Below the exports, because it IS an export -- of a file
                // the user does not have to name or find afterwards. Not in a
                // browser, which can start no slicer and reach no printer
                // (`app/in_browser.rs`, as SLICER AND PRINTER).
                if drawn(Control::SlicerAndPrinter, browser) {
                    items
                        .push(entry(
                            "Open in OrcaSlicer",
                            None,
                            Message::Print(PrintMessage::SlicerOpened),
                        ))
                        .push(entry(
                            "Check the printer",
                            Some("The one set in Print's SLICER AND PRINTER"),
                            Message::Print(PrintMessage::Checked),
                        ))
                } else {
                    items
                }
            }
            TopMenu::Edit => column![
                keyed("Undo", "Ctrl Z", None, self.can_undo().then_some(Message::Undo)),
                keyed(
                    "Redo",
                    "Ctrl Shift Z",
                    None,
                    self.history.can_redo().then_some(Message::Redo)
                ),
                separator(),
                keyed("Invert the mask", "", None, Some(Message::Mask(MaskMessage::Inverted))),
                keyed("Clear the mask", "", None, Some(Message::Mask(MaskMessage::Cleared))),
                separator(),
                // The settings of the application rather than of the
                // document: the pen, the SpaceMouse, the update check. They
                // left the panel for this card, where they are set once and
                // not every stroke.
                keyed(
                    "Preferences\u{2026}",
                    "",
                    None,
                    Some(Message::Preferences(PreferencesMessage::Opened))
                ),
            ]
            .spacing(1),
            TopMenu::View => column![
                switch("Paint", self.show_paint, Message::View(ViewMessage::PaintToggled)),
                switch("Creases", self.show_cavity, Message::View(ViewMessage::CavityToggled)),
                switch(
                    "Overhangs",
                    self.overhang.shown,
                    Message::Overhang(crate::app::OverhangMessage::Shown(!self.overhang.shown))
                ),
                switch("Mask", self.show_mask, Message::Mask(MaskMessage::ShownToggled)),
                // See `app/lighting.rs`.
                switch(
                    "Lighting",
                    self.lighting_shown(),
                    Message::Lighting(super::LightingMessage::Shown(!self.lighting_shown()))
                ),
                separator(),
                switch(
                    "Pictures in the bodies list",
                    self.thumbnails,
                    Message::Outliner(OutlinerMessage::ThumbnailsToggled)
                ),
                switch("Frame stats", self.stats_open, Message::View(ViewMessage::StatsToggled)),
                separator(),
                // See `app/view_lens.rs`.
                container(self.lens_controls()).padding(theme::PAD_MENU_ITEM),
                separator(),
                keyed(
                    "Frame the body",
                    "F",
                    None,
                    Some(Message::View(ViewMessage::FramedOnActive))
                ),
            ]
            .spacing(1),
            TopMenu::Help => column![
                // See `app/help.rs`.
                keyed("Help", "?", None, Some(Message::Help(crate::app::HelpMessage::Opened))),
                keyed(
                    "Keyboard shortcuts",
                    "",
                    None,
                    Some(Message::Shortcuts(ShortcutsMessage::Opened))
                ),
                // See `app/snip.rs`. An empty line of no height where it is
                // not drawn, as below.
                if drawn(Control::Snip, browser) {
                    Element::from(keyed(
                        "Snip and report\u{2026}",
                        "Ctrl ?",
                        Some(SNIP_TIP),
                        Some(Message::Snip(crate::app::SnipMessage::Started)),
                    ))
                } else {
                    space::vertical().height(0).into()
                },
                // The version, the build (its ordinal and its commit), the
                // licence and how fresh the update channel is were lines
                // here; they are on the About card now, with the platform
                // and what it was compiled with. See `app/about.rs`.
                keyed("About HaniSculpt", "", None, Some(Message::About(true))),
                // With the tick not drawn, its group's line above is not
                // either, so that two lines do not meet under About.
                if drawn(Control::CheckForUpdates, browser) {
                    separator().into()
                } else {
                    Element::from(space::vertical().height(0))
                },
                // **The update tick's second home.** The default is `always`,
                // so the switch has to be reachable without the welcome screen
                // -- a control only on a screen the user turned off is not a
                // control. Both surfaces write the same file through the same
                // message, so they cannot drift. Not in a browser, where
                // there is no check to switch (`app/in_browser.rs`); nor is
                // the offer under it, as none is made there.
                if drawn(Control::CheckForUpdates, browser) {
                    self.updates_tick(theme::TEXT_SIZE_SMALL)
                } else {
                    Element::from(space::vertical().height(0))
                },
                // **The offer's second home, for the same reason as the tick.**
                // The `always` default is justified by the user who turned the
                // welcome screen off -- and until this existed, that user was
                // told a build was out and given nowhere to act on it. A status
                // line and a URL is not an answer when the application already
                // has the verified bytes on disk.
                //
                // A fixed phrase per state rather than the ordinal, because
                // `entry` borrows its label and a formatted one cannot outlive
                // the call; the numbers are in the status line and on the card.
                {
                    let offer: Element<'_, Message> = if !drawn(Control::CheckForUpdates, browser) {
                        space::vertical().height(0).into()
                    } else if self.update_in_place().is_some() {
                        entry(
                            "Restart into the update",
                            None,
                            Message::Update(UpdateMessage::InstallPressed),
                        )
                    } else if self.downloaded_update.is_some() {
                        entry(
                            "Install the update and restart",
                            None,
                            Message::Update(UpdateMessage::InstallPressed),
                        )
                    } else if self
                        .offer
                        .as_ref()
                        .is_some_and(|o| o.payload.is_some() && !o.requires_reinstall)
                    {
                        entry(
                            "Download the update",
                            None,
                            Message::Update(UpdateMessage::DownloadRequested),
                        )
                    } else {
                        space::vertical().height(0).into()
                    };
                    offer
                },
                separator(),
                // Only when there is something to go back TO: a pending crash
                // report, a running ordinal matching what we installed, and a
                // kept copy still on disk with a matching digest.
                {
                    // A fixed phrase, for the same reason `PendingAction::describe`
                    // returns `&'static str`: `entry` borrows its label, so a
                    // formatted one cannot outlive the call. The ordinal goes to
                    // the status line, where the outcome is already reported.
                    let revert: Element<'_, Message> = match self.crash_revert {
                        Some(_) => keyed(
                            "Go back to the previous build",
                            "",
                            Some("The one that ran before the last update"),
                            self.can_go_back()
                                .then_some(Message::Update(UpdateMessage::RevertRequested)),
                        ),
                        None => space::vertical().height(0).into(),
                    };
                    revert
                },
                entry("Welcome screen", None, Message::Welcome(WelcomeMessage::Opened)),
                entry(
                    "Copy diagnostics",
                    Some("The build, the platform and the settings, for a report"),
                    Message::BugReport(BugReportMessage::DiagnosticsCopied)
                ),
                entry(
                    "Report a bug…",
                    Some("As an issue on GitHub"),
                    Message::BugReport(BugReportMessage::Opened)
                ),
                entry(
                    "Open the issue tracker",
                    Some("In the browser"),
                    Message::Link(LinkMessage::Issues)
                ),
            ]
            .spacing(theme::S1),
        };

        // Under whichever button opened it, roughly. The bar is laid out by
        // iced so the exact x is not knowable here; left aligned under the
        // menus is close enough and cannot fall off the edge.
        // Measured on the screen: each word of the bar is about as wide as
        // the next, so each menu sits one step to the right of the last.
        let left = 96.0
            + 52.0 * TopMenu::ALL.iter().position(|menu| *menu == which).unwrap_or_default() as f32;

        container(
            container(body).padding(theme::S2).width(Length::Fixed(210.0)).style(theme::menu_card),
        )
        .padding(Padding { left, top: 0.0, ..Padding::ZERO })
        .into()
    }
}
