// SPDX-License-Identifier: AGPL-3.0-only

//! The settings that were kept in a file and had no control: the printer's
//! address, the slicer's preset folder, a build the update offer was told
//! to skip, and the filament slots.
//!
//! Said by the maintainer on 2026-11-28: "every setting in a file needs to
//! be editable in the ui". These four were written down by hand, or by one
//! action only (Sync filaments from printer, Not now on an update), and
//! there was no way back from inside the application. Each is a control
//! now. The slots are a list with a file of its own (`palette.rs`), and the
//! rest is on the settings store.
//!
//! Where each is since issue 270, piece 5: the printer and the slicer in
//! SLICER AND PRINTER, on Print's Export tab; the build skipped under
//! *Check for updates* in Preferences' THIS APPLICATION; the slots in
//! FILAMENTS, on the Export tab (`app/export_panels.rs`).

use std::path::PathBuf;

use iced::widget::{column, row, text, text_input};
use iced::{Alignment, Element, Length};

use super::Hani;
use super::status::Status;
use crate::app::{PrintMessage, UpdateMessage};
use crate::message::Message;
use crate::palette::{Slot, SlotColour, SlotText};
use crate::printer::{Host, Printer};
use crate::settings::{
    PRINTER_HOST, PRINTER_PORT, SLICER_PRESETS, Settings, UPDATE_CHECK, UPDATE_SKIP, Value,
};
use crate::theme;

/// What *Check the printer* and *Sync filaments from printer* say with no
/// printer kept: where it is set.
pub(super) const NO_PRINTER: &str = "no printer set: its Host is in Print's SLICER AND PRINTER";

/// A change to one of these settings.
#[derive(Debug, Clone, PartialEq)]
pub enum KeptMessage {
    /// The printer's host, as typed.
    Host(String),
    /// Its port, as typed.
    Port(String),
    /// Enter in either: keep both.
    PrinterKept,
    /// The slicer's preset folder, as typed. Empty is "find it".
    Datadir(String),
    /// Enter in it: keep it.
    DatadirKept,
    /// Offer the build the update offer was told to skip again.
    SkipCleared,
    /// A filament slot's name, colour (`#RRGGBB`) or material, as typed.
    SlotName(usize, String),
    SlotColour(usize, String),
    SlotMaterial(usize, String),
    /// Enter in any of a slot's fields: write `filaments.conf`.
    SlotsKept,
    /// One more slot, after the last.
    SlotAdded,
    /// The last slot gone.
    SlotRemoved,
}

/// What is typed in the fields, before it is kept.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct KeptSettings {
    pub host: String,
    pub port: String,
    pub datadir: String,
    /// What is typed in each filament slot's fields and not yet kept, by
    /// slot. A slot holds only what its line in the file gives back
    /// ([`SlotText`]), so what is typed waits here until Enter cleans it
    /// into the slot (issue 429).
    pub slots: Vec<SlotDraft>,
}

/// One slot's fields as typed. A field with nothing typed shows what the
/// slot holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct SlotDraft {
    pub name: Option<String>,
    pub colour: Option<String>,
    pub material: Option<String>,
}

/// The slots as Enter keeps them: each field typed, cleaned into what its
/// line in the file gives back, and each not typed as it was. Or the first
/// field that cannot be kept, by slot, for the status line.
///
/// A name or a material that cleans to nothing is refused, as a colour that
/// is not `#RRGGBB` is: the reader leaves a slot with an empty field at its
/// default, so the field would show one thing and the next start another.
pub(super) fn slots_kept(slots: &[Slot], drafts: &[SlotDraft]) -> Result<Vec<Slot>, String> {
    slots
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let draft = drafts.get(index).cloned().unwrap_or_default();
            let refused = |what: &str| format!("slot {}: {what}", index + 1);
            let text = |typed: Option<String>, held: &SlotText, what: &str| match typed {
                Some(typed) => SlotText::clean(&typed).ok_or_else(|| refused(what)),
                None => Ok(held.clone()),
            };
            Ok(Slot {
                name: text(draft.name, &slot.name, "a name is needed")?,
                colour: match draft.colour {
                    Some(typed) => {
                        SlotColour::read(&typed).ok_or_else(|| refused("a colour is #RRGGBB"))?
                    }
                    None => slot.colour.clone(),
                },
                material: text(draft.material, &slot.material, "a material is needed")?,
            })
        })
        .collect()
}

impl KeptSettings {
    /// What `settings` have.
    pub(super) fn of(settings: &Settings) -> Self {
        let written = |text: Option<String>| text.unwrap_or_default();
        Self {
            host: written(settings.get(&PRINTER_HOST).map(|host| host.written())),
            port: settings.get(&PRINTER_PORT).written(),
            datadir: written(settings.get(&SLICER_PRESETS).map(|folder| folder.written())),
            slots: Vec::new(),
        }
    }

    /// Let go of what was typed in the fields the printer gave, which show
    /// what the slot holds from here on.
    pub(super) fn let_go_of(&mut self, given: &crate::palette::Given) {
        if let Some(draft) = self.slots.get_mut(given.slot) {
            draft.name = draft.name.take().filter(|_| !given.name);
            draft.colour = draft.colour.take().filter(|_| !given.colour);
            draft.material = draft.material.take().filter(|_| !given.material);
        }
    }

    /// Slot `index`'s draft, made when its first field is typed in.
    fn slot_draft(&mut self, index: usize) -> &mut SlotDraft {
        if self.slots.len() <= index {
            self.slots.resize_with(index + 1, SlotDraft::default);
        }
        &mut self.slots[index]
    }

    /// What slot `index`'s name, colour and material fields show: what is
    /// typed in each, or what the slot holds.
    pub(super) fn slot_shown<'a>(&'a self, index: usize, slot: &'a Slot) -> [&'a str; 3] {
        let draft = self.slots.get(index);
        let shown = |typed: Option<&'a Option<String>>, held: &'a str| {
            typed.and_then(Option::as_deref).unwrap_or(held)
        };
        [
            shown(draft.map(|draft| &draft.name), slot.name.as_str()),
            shown(draft.map(|draft| &draft.colour), slot.colour.as_str()),
            shown(draft.map(|draft| &draft.material), slot.material.as_str()),
        ]
    }

    /// The colour slot `index`'s swatch shows: what is typed in its colour
    /// field once that is a whole `#RRGGBB`, or the colour the slot holds.
    /// The swatch is the one reader of a draft besides the fields; the
    /// sculpt, a sync and an export read only what was kept.
    pub(super) fn slot_swatch(&self, index: usize, slot: &Slot) -> iced::Color {
        let typed = self.slots.get(index).and_then(|draft| draft.colour.as_deref());
        typed.and_then(SlotColour::read).as_ref().unwrap_or(&slot.colour).swatch()
    }
}

/// What is typed in a field that may be left empty, or that it is no value, in
/// the words `is_not` has for one.
fn typed<T: Value>(text: &str, is_not: &str) -> Result<Option<T>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    T::parsed(text).map(Some).ok_or_else(|| format!("{text} is not {is_not}"))
}

impl Hani {
    /// What the updater goes by. A packager's word stands over what is kept.
    pub(super) fn update_settings(&self) -> crate::update::Settings {
        crate::update::settings(&self.settings, self.updates_explained.as_deref())
    }

    /// Keep that `build` is not to be offered again, or that none is skipped.
    pub(super) fn skip_build(&mut self, build: Option<u64>) {
        self.settings.set(&UPDATE_SKIP, build);
        self.keep_settings();
    }

    /// The printer that is kept; with none, where it is set is said.
    pub(super) fn printer_or_said(&mut self) -> Option<Printer> {
        let printer = crate::printer::configured(&self.settings);
        if printer.is_none() {
            self.status = Status::refused(NO_PRINTER);
        }
        printer
    }

    /// Keep what is typed in the printer's two fields, or say which is none.
    fn keep_the_printer(&mut self) -> Result<String, String> {
        let host = typed::<Host>(&self.kept.host, "a host name or an address")?;
        let port = typed(&self.kept.port, "a port")?.unwrap_or(*PRINTER_PORT.default());
        let said = match &host {
            Some(host) => format!("printer set to {}", host.as_str()),
            None => "no printer set".to_string(),
        };
        self.settings.set(&PRINTER_HOST, host);
        self.settings.set(&PRINTER_PORT, port);
        self.keep_settings();
        Ok(said)
    }

    /// Keep what is typed in the slicer's field, or say that it is no folder.
    fn keep_the_presets(&mut self) -> Result<String, String> {
        let folder = typed::<PathBuf>(&self.kept.datadir, "a whole path")?;
        let said = match &folder {
            Some(folder) => format!("the slicer's presets are in {}", folder.display()),
            None => "the slicer's presets will be looked for".to_string(),
        };
        self.settings.set(&SLICER_PRESETS, folder);
        self.keep_settings();
        Ok(said)
    }

    /// Keep the filament slots, and say `said` if they were.
    fn keep_slots(&mut self, said: String) {
        self.status = match self.palette.save(&self.places) {
            Ok(()) => Status::told(said),
            Err(why) => Status::refused(crate::files::not_kept("the filaments", why)),
        };
    }

    pub(super) fn kept_changed(&mut self, message: KeptMessage) {
        match message {
            KeptMessage::Host(host) => self.kept.host = host,
            KeptMessage::Port(port) => self.kept.port = port,
            KeptMessage::PrinterKept => {
                self.status = self.keep_the_printer().map_or_else(Status::refused, Status::told);
            }
            KeptMessage::Datadir(datadir) => self.kept.datadir = datadir,
            KeptMessage::DatadirKept => {
                self.status = self.keep_the_presets().map_or_else(Status::refused, Status::told);
            }
            KeptMessage::SkipCleared => {
                self.status = Status::told("a skipped build will be offered again");
                self.skip_build(None);
            }
            KeptMessage::SlotName(index, name) if index < self.palette.slots.len() => {
                self.kept.slot_draft(index).name = Some(name);
            }
            KeptMessage::SlotColour(index, colour) if index < self.palette.slots.len() => {
                self.kept.slot_draft(index).colour = Some(colour);
            }
            KeptMessage::SlotMaterial(index, material) if index < self.palette.slots.len() => {
                self.kept.slot_draft(index).material = Some(material);
            }
            KeptMessage::SlotName(..)
            | KeptMessage::SlotColour(..)
            | KeptMessage::SlotMaterial(..) => {}
            KeptMessage::SlotAdded => {
                self.palette.add();
                let count = self.palette.slots.len();
                self.keep_slots(format!("{count} filament slots"));
            }
            KeptMessage::SlotRemoved => {
                self.palette.remove_last();
                let count = self.palette.slots.len();
                self.kept.slots.truncate(count);
                self.keep_slots(match count {
                    1 => "1 filament slot".to_string(),
                    count => format!("{count} filament slots"),
                });
            }
            KeptMessage::SlotsKept => match slots_kept(&self.palette.slots, &self.kept.slots) {
                Err(why) => self.status = Status::refused(why),
                Ok(slots) => {
                    // The fields show what was kept, cleaned, from here on.
                    self.palette.slots = slots;
                    self.kept.slots.clear();
                    self.keep_slots("filaments kept".to_string());
                }
            },
        }
    }

    /// SLICER AND PRINTER, on Print's Export tab (issue 270, piece 5): the
    /// printer's address and the slicer's folder, which were PRINTER and
    /// SLICER in Preferences, and the File menu's two items beside them as
    /// buttons, sending what the menu sends. Not drawn in the browser
    /// (`app/in_browser.rs`).
    ///
    /// What is typed in a field is the draft in `self.kept` until Enter
    /// writes it, through a change of tab or workspace as through closing
    /// Preferences did. *Check the printer* asks the printer that is kept,
    /// not one typed and not entered, as the menu's item does.
    pub(super) fn slicer_and_printer(&self) -> Element<'_, Message> {
        let send = |message: KeptMessage| Message::Kept(message);
        let label = |words: &'static str| {
            text(words).size(theme::LABEL_SIZE).color(theme::TEXT_DIM).width(Length::Fixed(70.0))
        };
        let field = |placeholder: &'static str, value: &str| {
            text_input(placeholder, value).size(theme::LABEL_SIZE).padding(theme::PAD_FIELD)
        };
        column![
            crate::ui::tip(
                row![
                    label("Host"),
                    field("address", &self.kept.host)
                        .on_input(move |typed| send(KeptMessage::Host(typed)))
                        .on_submit(send(KeptMessage::PrinterKept)),
                ]
                .spacing(theme::S2)
                .align_y(Alignment::Center),
                "The printer's Moonraker address; Enter keeps it",
            ),
            crate::ui::tip(
                row![
                    label("Port"),
                    field("7125", &self.kept.port)
                        .on_input(move |typed| send(KeptMessage::Port(typed)))
                        .on_submit(send(KeptMessage::PrinterKept)),
                ]
                .spacing(theme::S2)
                .align_y(Alignment::Center),
                "Moonraker's port, 7125 unless it was changed; Enter keeps it",
            ),
            crate::ui::tip(
                row![
                    label("Presets"),
                    field("found by itself", &self.kept.datadir)
                        .on_input(move |typed| send(KeptMessage::Datadir(typed)))
                        .on_submit(send(KeptMessage::DatadirKept)),
                ]
                .spacing(theme::S2)
                .align_y(Alignment::Center),
                "The slicer's settings folder, when it is not found by itself; Enter keeps it",
            ),
            row![
                crate::ui::button_secondary(
                    "Check the printer",
                    Some(Message::Print(PrintMessage::Checked))
                ),
                crate::ui::button_secondary(
                    "Open in OrcaSlicer",
                    Some(Message::Print(PrintMessage::SlicerOpened))
                ),
            ]
            .spacing(theme::S2),
        ]
        .spacing(theme::S2)
        .into()
    }

    /// *Check for updates*, in letters of `size`: the same tick wherever it is
    /// drawn. Where a packager has turned the check off, their words are there
    /// and no tick.
    pub(super) fn updates_tick(&self, size: f32) -> Element<'_, Message> {
        if let Some(explained) = &self.updates_explained {
            return text(explained).size(size).color(theme::TEXT_DIM).into();
        }
        crate::ui::tip(
            iced::widget::checkbox(self.settings.get(&UPDATE_CHECK))
                .label("Check for updates")
                .on_toggle(|value| Message::Update(UpdateMessage::CheckSet(value)))
                .text_size(size),
            super::preferences::UPDATES_TIP,
        )
    }

    /// While a build is skipped, a row that says which, with *Offer it
    /// again*: under *Check for updates* in Preferences' THIS APPLICATION.
    pub(super) fn skipped_build_row(&self) -> Option<Element<'_, Message>> {
        let build = self.update_settings().skip_build?;
        Some(
            row![
                text(format!("Skipping build {build}"))
                    .size(theme::LABEL_SIZE)
                    .color(theme::TEXT_DIM)
                    .width(Length::Fill),
                crate::ui::tip(
                    crate::ui::button_secondary(
                        "Offer it again",
                        Some(Message::Kept(KeptMessage::SkipCleared))
                    ),
                    "Stops skipping this build",
                ),
            ]
            .spacing(theme::S2)
            .align_y(Alignment::Center)
            .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::{Scratch, app, app_of_its_own, update};
    use crate::app::{DocumentMessage, PrintMessage};
    use crate::palette::Palette;
    use proptest::prelude::*;
    use proptest::strategy::ValueTree;

    /// Type `name`, `colour` and `material` in slot `index`'s fields.
    fn type_slot(app: &mut Hani, index: usize, name: &str, colour: &str, material: &str) {
        update(app, Message::Kept(KeptMessage::SlotName(index, name.into())));
        update(app, Message::Kept(KeptMessage::SlotColour(index, colour.into())));
        update(app, Message::Kept(KeptMessage::SlotMaterial(index, material.into())));
    }

    /// What the next start reads: the file in the application's places.
    fn read_back(app: &Hani) -> Palette {
        Palette::load(&app.places)
    }

    /// What slot `index`'s three fields show.
    fn shown(app: &Hani, index: usize) -> [String; 3] {
        app.kept.slot_shown(index, &app.palette.slots[index]).map(str::to_string)
    }

    /// Issue 429: a comma typed in a slot's name or material became a field
    /// boundary in `filaments.conf`, so at the next start "Bone, white"
    /// came back as the name "Bone", the colour fell to its default and the
    /// material was the hex digits. A comma is kept as a space: the name is
    /// still legible, and is what the next start reads. The fields show what
    /// was kept from Enter on.
    #[test]
    fn a_comma_in_a_slot_is_kept_as_a_space_and_read_back() {
        let mut app = app();
        type_slot(&mut app, 0, "Bone, white", "#e8e0d0", "PLA, matte");
        update(&mut app, Message::Kept(KeptMessage::SlotsKept));
        assert_eq!(app.status, "filaments kept");
        let read = read_back(&app);
        let slot = &read.slots[0];
        assert_eq!(
            (slot.name.as_str(), slot.colour.as_str(), slot.material.as_str()),
            ("Bone white", "#E8E0D0", "PLA matte"),
            "the slot read back is not the slot typed"
        );
        assert_eq!(read, app.palette, "the file holds other slots than the panel");
        assert_eq!(shown(&app, 0), ["Bone white", "#E8E0D0", "PLA matte"]);
    }

    /// Each character the file's reader gives meaning to, typed in a name
    /// and a material, is kept as a space, or trimmed off at an end, or as
    /// it is where the reader takes it as it is, and read back as kept, with
    /// the colour untouched and no other slot changed. The reader: lines
    /// split at `\n` (a `\r` before one is dropped), each line trimmed, `#`
    /// at its start a comment, the key before its first `=`, the fields split
    /// at `,` and each trimmed, an empty field left at its default.
    #[test]
    fn every_character_the_reader_gives_meaning_to_is_kept_as_read() {
        let cases = [
            ("Bone\nwhite", "Bone white"),
            ("Bone\r\nwhite", "Bone white"),
            ("Bone\rwhite", "Bone white"),
            ("Bone\u{85}white", "Bone white"),
            ("Bone\u{2028}white", "Bone white"),
            ("#1 Bone", "#1 Bone"),
            ("Bone = white", "Bone = white"),
            ("=Bone", "=Bone"),
            ("  Bone\twhite  ", "Bone white"),
            ("Bone,,, white", "Bone white"),
            ("Acme\nslot2 = Pwned, #000000, ABS", "Acme slot2 = Pwned #000000 ABS"),
        ];
        for (typed, kept) in cases {
            let mut app = app();
            let before = read_back(&app);
            type_slot(&mut app, 0, typed, "#123456", typed);
            update(&mut app, Message::Kept(KeptMessage::SlotsKept));
            assert_eq!(app.status, "filaments kept", "{typed:?}");
            let read = read_back(&app);
            let slot = &read.slots[0];
            assert_eq!(
                (slot.name.as_str(), slot.colour.as_str(), slot.material.as_str()),
                (kept, "#123456", kept),
                "{typed:?}"
            );
            assert_eq!(read.slots[1..], before.slots[1..], "{typed:?} changed another slot");
            assert_eq!(read, app.palette, "{typed:?}: the file and the panel differ");
            assert_eq!(shown(&app, 0), [kept, "#123456", kept], "{typed:?}");
        }
    }

    /// A name or a material that is nothing once it is cleaned is refused,
    /// as a colour that is not one is, and nothing is written: the reader
    /// would leave the slot at its default, so the field would show one
    /// thing and the next start another. What was typed stays in the field.
    #[test]
    fn a_field_that_is_nothing_once_cleaned_is_refused() {
        for (name, material, said) in [
            (" ,, ", "PETG", "slot 2: a name is needed"),
            ("Bone", "\n, ", "slot 2: a material is needed"),
        ] {
            let mut app = app();
            let before = read_back(&app);
            type_slot(&mut app, 1, name, "#123456", material);
            update(&mut app, Message::Kept(KeptMessage::SlotsKept));
            assert_eq!(app.status, said);
            assert_eq!(read_back(&app), before, "a refused slot was written");
            assert_eq!(shown(&app, 1), [name, "#123456", material]);
        }
    }

    /// Sync filaments from printer replaces what the slots hold, and the
    /// fields show what it gave, not what was typed in them and not kept.
    #[test]
    fn a_sync_shows_what_the_printer_gave_and_not_what_was_typed() {
        let mut app = app();
        type_slot(&mut app, 0, "Bone, white", "#e8e0d0", "PLA");
        let reported = vec![crate::printer::Filament {
            vendor: "Polymaker, Inc.".to_string(),
            material: "PETG".to_string(),
            sub_type: String::new(),
            colour: "#123456".to_string(),
            present: true,
        }];
        update(&mut app, Message::Print(PrintMessage::PaletteSynced(Ok(Some(reported)))));
        assert_eq!(shown(&app, 0), ["Polymaker Inc. PETG", "#123456", "PETG"]);
        assert_eq!(read_back(&app), app.palette, "the synced slots were not what was written");
    }

    /// A colour typed and not kept waits as the name and material do: a
    /// sync, which saves, writes the colour the printer gave or the one
    /// kept, never the one typed. The fields of a slot the printer named
    /// then show what was written, and those of one it left alone what was
    /// typed (issue 500). The colour once went into the palette as it was
    /// typed, so a sync wrote it beside a name and material it had dropped.
    #[test]
    fn a_colour_typed_and_not_kept_is_not_written_by_a_sync() {
        let mut app = app();
        let kept = app.palette.slots[1].colour.as_str().to_string();
        assert_ne!(kept, "#ABCDEF", "the fixture needs a colour other than the typed one");
        type_slot(&mut app, 0, "Bone", "#abcdef", "PLA");
        type_slot(&mut app, 1, "Ink", "#abcdef", "PETG");
        assert_eq!(
            app.palette.slots[1].colour.as_str(),
            kept,
            "a typed colour reached the palette"
        );
        let filament = |colour: &str, present| crate::printer::Filament {
            vendor: "Polymaker".to_string(),
            material: "PETG".to_string(),
            sub_type: String::new(),
            colour: colour.to_string(),
            present,
        };
        let reported = vec![filament("#123456", true), filament("", false)];
        update(&mut app, Message::Print(PrintMessage::PaletteSynced(Ok(Some(reported)))));
        let read = read_back(&app);
        assert_eq!(read, app.palette, "the file and the palette differ");
        assert_eq!(read.slots[0].colour.as_str(), "#123456");
        assert_eq!(read.slots[1].colour.as_str(), kept, "a colour typed and not kept was written");
        assert_eq!(shown(&app, 0), ["Polymaker PETG", "#123456", "PETG"]);
        assert_eq!(shown(&app, 1), ["Ink", "#abcdef", "PETG"], "what was typed is gone");
        // A slot it named and gave no colour for keeps the colour typed.
        update(
            &mut app,
            Message::Print(PrintMessage::PaletteSynced(Ok(Some(vec![filament("", true); 20])))),
        );
        assert_eq!(shown(&app, 1), ["Polymaker PETG", "#abcdef", "PETG"]);
        let slots = hani_core::export::threemf::MAX_SLOTS;
        let said = format!("synced {slots} filaments. {} more than there are slots", 20 - slots);
        assert_eq!(app.status, said);
        // And one it gave a colour alone keeps the name, typed or kept.
        type_slot(&mut app, 1, "Ink", "#abcdef", "PETG");
        let coloured = crate::printer::Filament {
            vendor: String::new(),
            material: String::new(),
            ..filament("#123456", true)
        };
        update(&mut app, Message::Print(PrintMessage::PaletteSynced(Ok(Some(vec![coloured; 2])))));
        assert_eq!(app.palette.slots[0].name.as_str(), "Polymaker PETG");
        assert_eq!(shown(&app, 1), ["Ink", "#123456", "PETG"]);
    }

    /// A keep refused for one field of a slot leaves its kept colour in the
    /// palette, in what an export takes and in the file alike, while the
    /// field and the swatch still show what was typed for it to be put
    /// right.
    #[test]
    fn a_refused_keep_leaves_the_kept_colour_everywhere() {
        let mut app = app();
        type_slot(&mut app, 0, "Bone", "#102030", "PLA");
        update(&mut app, Message::Kept(KeptMessage::SlotsKept));
        assert_eq!(app.status, "filaments kept");
        type_slot(&mut app, 0, "", "#abcdef", "PLA");
        update(&mut app, Message::Kept(KeptMessage::SlotsKept));
        assert!(app.status.starts_with("slot 1: a name"), "{}", app.status);
        assert_eq!(app.palette.slots[0].colour.as_str(), "#102030");
        assert_eq!(app.palette.as_filaments().colours[0], "#102030");
        assert_eq!(read_back(&app).slots[0].colour.as_str(), "#102030");
        assert_eq!(shown(&app, 0)[1], "#abcdef");
        let swatch = app.kept.slot_swatch(0, &app.palette.slots[0]);
        assert_eq!(swatch, iced::Color::from_rgb8(0xAB, 0xCD, 0xEF));
    }

    /// Enter keeps every slot's drafts together, in whichever field it is
    /// pressed: a colour typed in slot 2 is kept by an Enter in slot 4.
    #[test]
    fn a_colour_typed_in_one_slot_is_kept_by_enter_in_another() {
        let mut app = app();
        update(&mut app, Message::Kept(KeptMessage::SlotColour(1, "#abcdef".into())));
        update(&mut app, Message::Kept(KeptMessage::SlotName(3, "Ink".into())));
        update(&mut app, Message::Kept(KeptMessage::SlotsKept));
        assert_eq!(app.status, "filaments kept");
        let read = read_back(&app);
        assert_eq!(read, app.palette, "the file and the palette differ");
        assert_eq!(read.slots[1].colour.as_str(), "#ABCDEF");
        assert_eq!(read.slots[3].name.as_str(), "Ink");
        assert_eq!(shown(&app, 1)[1], "#ABCDEF");
    }

    /// Text with each character the reader gives meaning to among others,
    /// often enough that most cases hold one.
    fn typed() -> impl Strategy<Value = String> {
        let character = prop_oneof![
            4 => prop::char::range('a', 'z'),
            1 => Just(','),
            1 => Just('\n'),
            1 => Just('\r'),
            1 => Just('='),
            1 => Just('#'),
            1 => Just(' '),
            1 => Just('\t'),
            1 => Just('\u{85}'),
            1 => Just('\u{a0}'),
            1 => Just('\u{2028}'),
            2 => any::<char>(),
        ];
        prop::collection::vec(character, 0..16).prop_map(String::from_iter)
    }

    /// The generator of the property below does make commas and line
    /// breaks, and does make text that cleans to nothing: a property over
    /// text that never held one would pass with the mend taken out.
    #[test]
    fn the_typed_text_holds_what_the_reader_gives_meaning_to() {
        let mut runner = proptest::test_runner::TestRunner::deterministic();
        let samples: Vec<String> =
            (0..256).map(|_| typed().new_tree(&mut runner).unwrap().current()).collect();
        let share = |held: &dyn Fn(&String) -> bool| samples.iter().filter(|s| held(s)).count();
        assert!(share(&|s| s.contains(',')) > 64, "too few commas");
        assert!(share(&|s| s.contains('\n')) > 64, "too few line breaks");
        assert!(share(&|s| SlotText::clean(s).is_none()) > 4, "nothing that cleans to nothing");
    }

    thread_local! {
        /// One application for every case of the property below: building
        /// one is most of what a case would cost.
        static KEPT: std::cell::RefCell<Hani> = std::cell::RefCell::new(app());
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

        /// Any name and material typed in a slot, kept and read back at the
        /// next start, are their cleaned forms, the colour is untouched, the
        /// other slots are as they were, and the fields show what was read.
        /// What cleans to nothing is refused and changes nothing. After
        /// every case the palette is the file, colour and all.
        #[test]
        fn any_slot_kept_is_read_back_as_its_cleaned_form(
            index in 0usize..4,
            name in typed(),
            material in typed(),
            colour in " ?#[0-9a-fA-F]{6} ?",
        ) {
            KEPT.with_borrow_mut(|app| -> Result<(), TestCaseError> {
                let before = read_back(app);
                // Nothing typed is left from the case before, though it failed.
                app.kept.slots.clear();
                type_slot(app, index, &name, &colour, &material);
                update(app, Message::Kept(KeptMessage::SlotsKept));
                let read = read_back(app);
                let (Some(kept_name), Some(kept_material)) =
                    (SlotText::clean(&name), SlotText::clean(&material))
                else {
                    let refused = format!("slot {}: a ", index + 1);
                    prop_assert!(app.status.starts_with(&refused), "{:?}", app.status);
                    prop_assert_eq!(&read, &before, "a refused slot was written");
                    prop_assert_eq!(&read, &app.palette, "the file and the palette differ");
                    return Ok(());
                };
                prop_assert_eq!(&app.status, "filaments kept");
                let slot = &read.slots[index];
                prop_assert_eq!(slot.name.as_str(), kept_name.as_str());
                prop_assert_eq!(slot.material.as_str(), kept_material.as_str());
                prop_assert_eq!(slot.colour.as_str(), colour.trim().to_ascii_uppercase());
                for field in [slot.name.as_str(), slot.material.as_str()] {
                    prop_assert!(!field.contains([',', '\n', '\r']), "{field:?}");
                    prop_assert_eq!(field, field.trim());
                }
                for (at, (now, was)) in read.slots.iter().zip(&before.slots).enumerate() {
                    prop_assert!(at == index || now == was, "slot {} changed", at + 1);
                }
                prop_assert_eq!(&read, &app.palette, "the file and the panel differ");
                let fields = shown(app, index);
                prop_assert_eq!(
                    fields,
                    [slot.name.as_str(), slot.colour.as_str(), slot.material.as_str()]
                        .map(str::to_string)
                );
                Ok(())
            })?;
        }
    }

    /// What is typed in the printer's and the slicer's fields is what they
    /// are asked by, and is there at the next start; what is no value is
    /// refused in words, and what was kept stands; and an empty field is no
    /// printer, and the presets looked for.
    #[test]
    fn the_printer_and_the_presets_are_what_was_typed() {
        let mut app = app_of_its_own();
        let folder = crate::paths::absolute("presets #1/OrcaSlicer");
        let enter = |app: &mut Hani, [host, port, presets]: [&str; 3]| -> [String; 2] {
            update(app, Message::Kept(KeptMessage::Host(host.into())));
            update(app, Message::Kept(KeptMessage::Port(port.into())));
            update(app, Message::Kept(KeptMessage::Datadir(presets.into())));
            [KeptMessage::PrinterKept, KeptMessage::DatadirKept].map(|kept| {
                update(app, Message::Kept(kept));
                app.status.to_string()
            })
        };
        let now = |app: &Hani| {
            let again = Settings::load(&app.places);
            assert_eq!(again.get(&PRINTER_HOST), app.settings.get(&PRINTER_HOST));
            let printer = crate::printer::configured(&again);
            (printer.map(|printer| (printer.host, printer.port)), again.get(&SLICER_PRESETS))
        };
        let shown = folder.to_str().expect("text");
        let said = enter(&mut app, [" printer.local ", "80", &format!(" {shown} ")]);
        let presets = format!("the slicer's presets are in {shown}");
        assert_eq!(said, ["printer set to printer.local".to_string(), presets]);
        let set = (Some(("printer.local".to_string(), 80)), Some(folder.clone()));
        assert_eq!(now(&app), set);
        let fields = KeptSettings::of(&Settings::load(&app.places));
        assert_eq!(
            [fields.host.as_str(), &fields.port, &fields.datadir],
            ["printer.local", "80", shown]
        );

        for (host, port, why) in [
            ("not a host!", "80", "not a host! is not a host name or an address"),
            // What the file says of no printer.
            ("auto", "80", "auto is not a host name or an address"),
            ("elsewhere", "port", "port is not a port"),
            ("elsewhere", "0", "0 is not a port"),
        ] {
            let said = enter(&mut app, [host, port, "relative/path"]);
            assert_eq!(said, [why, "relative/path is not a whole path"]);
            assert_eq!(now(&app), set, "{host} {port}");
        }
        let said = enter(&mut app, ["", "", ""]);
        assert_eq!(said, ["no printer set", "the slicer's presets will be looked for"]);
        assert_eq!(now(&app), (None, None));
    }

    /// With no printer kept, *Check the printer* and *Sync filaments from
    /// printer* each say on the status line where it is set: the panel, by
    /// its title, and no file. They named `printer.conf` while the setting
    /// had no control.
    #[test]
    fn no_printer_says_where_it_is_set() {
        assert!(NO_PRINTER.contains(crate::app::PanelSection::SlicerAndPrinter.title()));
        assert!(NO_PRINTER.contains("Print"));
        assert!(!NO_PRINTER.contains(".conf"));
        let mut app = app_of_its_own();
        for asked in [
            Message::Print(PrintMessage::Checked),
            Message::Print(PrintMessage::PaletteSyncRequested),
        ] {
            app.status = Status::default();
            update(&mut app, asked.clone());
            assert_eq!(app.status, NO_PRINTER, "{asked:?}");
        }
    }

    /// A slot's fields change the palette when Enter keeps them; a colour
    /// that is not #RRGGBB is refused, and one in lower case is kept in
    /// upper.
    #[test]
    fn a_filament_slot_is_edited_in_its_fields() {
        let mut app = app();
        update(&mut app, Message::Kept(KeptMessage::SlotName(0, "Bone".into())));
        update(&mut app, Message::Kept(KeptMessage::SlotMaterial(0, "PETG".into())));
        update(&mut app, Message::Kept(KeptMessage::SlotColour(0, "#e0d8c0".into())));
        update(&mut app, Message::Kept(KeptMessage::SlotsKept));
        let slot = &app.palette.slots[0];
        assert_eq!((slot.name.as_str(), slot.material.as_str()), ("Bone", "PETG"));
        assert_eq!(slot.colour.as_str(), "#E0D8C0");
        assert_eq!(app.status, "filaments kept");
        update(&mut app, Message::Kept(KeptMessage::SlotColour(1, "beige".into())));
        update(&mut app, Message::Kept(KeptMessage::SlotsKept));
        assert!(app.status.starts_with("slot 2"), "{}", app.status);
    }

    /// A slot is added after the last and the last removed, kept at once,
    /// and what was typed in one gone is not in the next of its number.
    #[test]
    fn a_filament_slot_is_added_and_removed() {
        let mut app = app();
        let kept = |app: &Hani| crate::palette::Palette::load(&app.places);
        let usual = app.palette.slots.len();
        update(&mut app, Message::Kept(KeptMessage::SlotAdded));
        assert_eq!(app.palette.slots.len(), usual + 1);
        assert_eq!(kept(&app), app.palette, "{}", app.status);
        update(&mut app, Message::Kept(KeptMessage::SlotName(usual, "Bone".into())));
        for left in (1..=usual).rev() {
            update(&mut app, Message::Kept(KeptMessage::SlotRemoved));
            assert_eq!(app.palette.slots.len(), left);
            assert_eq!(kept(&app), app.palette);
        }
        update(&mut app, Message::Kept(KeptMessage::SlotRemoved));
        assert_eq!(app.palette.slots.len(), 1, "the first slot went");
        for _ in 0..usual {
            update(&mut app, Message::Kept(KeptMessage::SlotAdded));
        }
        update(&mut app, Message::Kept(KeptMessage::SlotsKept));
        assert!(app.palette.slots.iter().all(|slot| slot.name.as_str() != "Bone"));
    }

    /// The recent files are cleared from the File menu.
    #[test]
    fn the_recent_files_can_be_cleared() {
        let mut app = app();
        let scratch = Scratch::new("kept-recent");
        app.recent = crate::recent::Recent::load_from(Some(scratch.join("recent")));
        app.recent.record(&scratch.join("one.hani"));
        assert!(!app.recent.is_empty());
        let two = scratch.join("two.hani");
        app.recent.record(&two);
        update(&mut app, Message::Document(DocumentMessage::RecentForgotten(two)));
        assert_eq!(app.recent.paths(), [scratch.join("one.hani")]);
        for asked in [
            Message::Document(DocumentMessage::RecentForgotten(scratch.join("one.hani"))),
            Message::Document(DocumentMessage::RecentCleared),
        ] {
            let blocked = crate::files::InTheWay::of(&scratch.join("recent"));
            update(&mut app, asked);
            assert!(app.status.starts_with("the recent files not kept: "), "{}", app.status);
            drop(blocked);
        }
        app.recent.record(&scratch.join("one.hani"));
        update(&mut app, Message::Document(DocumentMessage::RecentCleared));
        assert!(app.recent.is_empty());
        assert_eq!(app.status, "recent files cleared");
    }

    /// A skipped build is offered again from Preferences, and its row is
    /// there only while one is skipped.
    #[test]
    fn a_skipped_build_can_be_offered_again() {
        let mut app = app();
        assert!(app.skipped_build_row().is_none(), "a row with no build skipped");
        app.settings.set(&UPDATE_SKIP, Some(42));
        assert!(app.skipped_build_row().is_some(), "no row with a build skipped");
        update(&mut app, Message::Kept(KeptMessage::SkipCleared));
        assert_eq!(app.settings.get(&UPDATE_SKIP), None);
        assert!(app.skipped_build_row().is_none());
    }
}
