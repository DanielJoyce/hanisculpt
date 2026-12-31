// SPDX-License-Identifier: AGPL-3.0-only

//! Print's library: the files a sculpt is written to, and the filaments. The
//! writing is `app/exporting.rs`.

use iced::widget::{button, column, container, pick_list, row, text, text_input};
use iced::{Element, Length};

use super::Hani;
use crate::app::{ExportDetail, ExportFormat, ExportMessage, PanelSection, PrintMessage};
use crate::message::Message;
use crate::theme;

impl Hani {
    /// The filament loaded in each slot, and a way to ask the printer.
    ///
    /// **This is what a 3MF's painted colours are printed in**, the nearest
    /// filament to each, which is why it is on Print's Export tab, last: it
    /// is read at the moment somebody sends a model to a printer, not while
    /// they sculpt.
    ///
    /// Each slot's name, colour and material are fields, Enter keeping them
    /// in `filaments.conf` (`app/kept_settings.rs`), as the settings rule of
    /// 2026-11-28 asks; the button still takes them from the machine.
    ///
    /// The button is not drawn in the browser, which reaches no printer
    /// (`app/in_browser.rs`).
    pub(super) fn filament_panel(&self, browser: bool) -> Element<'_, Message> {
        let rows = self.palette.slots.iter().enumerate().fold(
            column![].spacing(theme::S1),
            |assembled, (index, slot)| {
                let [name, colour, material] = self.kept.slot_shown(index, slot);
                assembled.push(
                    row![
                        // A fixed square rather than a Fill: this sits inside a
                        // column that is already sized by the panel, and a Fill
                        // swatch would take the whole row and push the label off.
                        container(text(""))
                            .width(14)
                            .height(14)
                            .style(theme::swatch(self.kept.slot_swatch(index, slot))),
                        // Each field edits the slot and Enter keeps them all:
                        // `app/kept_settings.rs`.
                        text(format!("{}.", index + 1)).size(theme::LABEL_SIZE).color(theme::TEXT),
                        crate::ui::tip(
                            text_input("name", name)
                                .on_input(move |typed| Message::Kept(
                                    crate::app::KeptMessage::SlotName(index, typed)
                                ))
                                .on_submit(Message::Kept(crate::app::KeptMessage::SlotsKept))
                                .size(theme::LABEL_SIZE)
                                .padding(theme::PAD_FIELD),
                            "What to call this filament; Enter keeps the slots",
                        ),
                        crate::ui::tip(
                            text_input("#RRGGBB", colour)
                                .on_input(move |typed| Message::Kept(
                                    crate::app::KeptMessage::SlotColour(index, typed)
                                ))
                                .on_submit(Message::Kept(crate::app::KeptMessage::SlotsKept))
                                .size(theme::LABEL_SIZE)
                                .padding(theme::PAD_FIELD)
                                .width(Length::Fixed(76.0)),
                            "Its colour, #RRGGBB; Enter keeps the slots",
                        ),
                        crate::ui::tip(
                            text_input("PLA", material)
                                .on_input(move |typed| Message::Kept(
                                    crate::app::KeptMessage::SlotMaterial(index, typed)
                                ))
                                .on_submit(Message::Kept(crate::app::KeptMessage::SlotsKept))
                                .size(theme::LABEL_SIZE)
                                .padding(theme::PAD_FIELD)
                                .width(Length::Fixed(56.0)),
                            "Its material; Enter keeps the slots",
                        ),
                    ]
                    .spacing(theme::S2)
                    .align_y(iced::Alignment::Center),
                )
            },
        );

        use crate::app::KeptMessage;
        let (more, fewer) = (self.palette.takes_another(), self.palette.slots.len() > 1);
        let count = row![
            crate::ui::tip_if_greyed(
                crate::ui::button_secondary(
                    "Add slot",
                    more.then_some(Message::Kept(KeptMessage::SlotAdded)),
                ),
                "Add slot",
                (!more).then_some("A 3MF can name no more"),
            ),
            crate::ui::tip_if_greyed(
                crate::ui::button_secondary(
                    "Remove last",
                    fewer.then_some(Message::Kept(KeptMessage::SlotRemoved)),
                ),
                "Remove last",
                (!fewer).then_some("What is not painted prints with the first"),
            ),
        ]
        .spacing(theme::S1);
        let mut panel = column![rows, count].spacing(theme::S2);
        if super::in_browser::drawn(super::in_browser::Control::SyncFilaments, browser) {
            panel = panel.push(
                button(text("Sync filaments from printer").size(theme::LABEL_SIZE))
                    .style(theme::tool_button)
                    .on_press(Message::Print(PrintMessage::PaletteSyncRequested)),
            );
        }
        // Show paint and show creases were here, and are in the View menu
        // now with the other view settings.
        panel.into()
    }

    /// Print's library: the files, the files with the paint in them, the
    /// check of the overhangs, the printer and the slicer, and the filament
    /// in each slot, last, each a block that folds (issue 270). The keys a
    /// parting uses were here, as PARTING KEYS, and are PARTING KEY on
    /// Transform's Tool tab, beside Part (piece 3c, `app/part_tool.rs`).
    /// CHECK and SLICER AND PRINTER are piece 5's: the overhangs out of
    /// FILES, the printer and the slicer out of Preferences.
    pub(super) fn export_panels(&self) -> Vec<super::folds::Panel<'_>> {
        self.export_panels_in(super::in_browser::BROWSER)
    }

    /// [`Self::export_panels`], in the browser build if `browser`: SLICER
    /// AND PRINTER is not drawn there, nor FILAMENTS' button
    /// (`app/in_browser.rs`).
    pub(super) fn export_panels_in(&self, browser: bool) -> Vec<super::folds::Panel<'_>> {
        use super::in_browser::{Control, drawn};
        let mut panels = vec![
            self.section(PanelSection::Files, || self.export_files()),
            self.section(PanelSection::WithThePaint, || self.textured_exports()),
            self.section(PanelSection::Check, || self.overhang_panel()),
        ];
        if drawn(Control::SlicerAndPrinter, browser) {
            panels.push(self.section(PanelSection::SlicerAndPrinter, || self.slicer_and_printer()));
        }
        // The slots are drawn everywhere, so FILAMENTS is never empty; asked
        // all the same, as an empty panel is not drawn.
        if drawn(Control::FilamentSlots, browser) || drawn(Control::SyncFilaments, browser) {
            panels.push(self.section(PanelSection::Filament, || self.filament_panel(browser)));
        }
        panels
    }

    /// The detail a file is meshed at, and a button a format. The
    /// overhangs shown were here, and are CHECK's.
    fn export_files(&self) -> Element<'_, Message> {
        // The formats with a picture in them are a row of their own, under
        // the size of that picture: see `textured_exports`.
        let buttons = ExportFormat::ALL.into_iter().filter(|format| !format.has_texture()).fold(
            row![].spacing(theme::S2),
            |assembled, format| {
                assembled.push(crate::ui::tip(
                    button(text(format.label()).size(theme::LABEL_SIZE))
                        .style(theme::tool_button)
                        .on_press(Message::Export(ExportMessage::Pressed(format))),
                    super::tips::export(format),
                ))
            },
        );

        // How finely to mesh it, above the buttons it governs. In
        // millimetres, because that is what a print is measured in.
        let detail = row![
            text("Detail").size(theme::LABEL_SIZE).color(theme::TEXT_DIM),
            pick_list(ExportDetail::ALL, Some(self.export_detail), |detail| Message::Export(
                ExportMessage::DetailChanged(detail)
            ))
            .text_size(theme::LABEL_SIZE)
            .width(Length::Fill),
        ]
        .spacing(theme::S2)
        .align_y(iced::Alignment::Center);

        column![detail, buttons].spacing(theme::S2).into()
    }
}
