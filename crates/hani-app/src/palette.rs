// SPDX-License-Identifier: AGPL-3.0-only

//! The filament slots, and what is loaded in them.
//!
//! A sculpt stores colour, never a slot: which filament prints it is worked
//! out when it is exported for print, by the filament nearest the colour
//! painted on each body (`hani_core::paint::bake`). Which filament is in
//! which tool head belongs to the machine, not to the model, so this lives in
//! a config file beside `printer.conf` rather than inside a `.hani` document.
//!
//! SindriCAD wrote the same down in `nearestPaletteSlot`: "The palette is the
//! U1's filament list -- four physical slots -- not a display palette, so a
//! slot means 'print this in filament N'."
//!
//! # The file
//!
//! A flat `key = value` file, the shape `printer.conf`, `spacemouse.conf` and
//! `welcome.conf` already use, read with [`crate::paths::entries`]:
//!
//! ```text
//! slot1 = White, #E8E8E8, PLA
//! slot2 = Black, #202020, PETG
//! ```
//!
//! Name, colour, material -- and every field after the name is optional, so
//! `slot2 = Black` is a legal line. **A line this module cannot make sense of
//! leaves that slot at its default rather than failing the file**, the same
//! forgiveness `printer.rs` gives an unparseable port. The failure worth
//! avoiding is a hand-edited typo in slot 4 silently discarding slots 1 to 3.

use hani_core::export::threemf::{Filaments, MAX_SLOTS};

pub(crate) use field::{SlotColour, SlotText};

/// The file the palette lives in.
const FILE: &str = "filaments.conf";

/// What is loaded in one tool head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Slot {
    /// What to call it in the panel. Free text -- a filament's name is whatever
    /// the user calls it, or whatever the printer reports -- but only text its
    /// line in the file gives back unchanged: see [`SlotText`].
    pub name: SlotText,
    /// `#RRGGBB`, upper case, as a [`SlotColour`].
    pub colour: SlotColour,
    /// `PLA`, `PETG`, `ABS`, or whatever the printer says, as a [`SlotText`].
    pub material: SlotText,
}

impl Slot {
    /// The slot a file or a printer names past the ones there are: `Slot N`,
    /// white, PLA. The gap up to it is filled with these rather than with
    /// empty rows.
    fn numbered(position: usize) -> Self {
        Self {
            name: SlotText::numbered(position),
            colour: SlotColour::white(),
            material: SlotText::pla(),
        }
    }
}

/// The filament slots this machine has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Palette {
    pub slots: Vec<Slot>,
}

impl Palette {
    /// The colour of each slot.
    pub(crate) fn swatches(&self) -> Vec<[u8; 3]> {
        let bytes = |slot: &Slot| slot.colour.swatch().into_rgba8();
        self.slots.iter().map(bytes).map(|[red, green, blue, _]| [red, green, blue]).collect()
    }
}

impl Default for Palette {
    /// **Derived from [`Filaments::default`], not restated.**
    ///
    /// That table is baked into the byte-pinned `export-cube.3mf` golden. A
    /// second copy of it here is the shape that has already drifted once in
    /// this repository and gated a whole panel off; the names are generated
    /// rather than tabulated for the same reason.
    fn default() -> Self {
        let filaments = Filaments::default();
        let slots = filaments
            .colours
            .iter()
            .enumerate()
            .map(|(index, colour)| Slot {
                name: SlotText::numbered(index + 1),
                colour: SlotColour::read(colour).unwrap_or_else(SlotColour::white),
                material: filaments
                    .materials
                    .get(index)
                    .and_then(|material| SlotText::clean(material))
                    .unwrap_or_else(SlotText::pla),
            })
            .collect();
        Self { slots }
    }
}

/// A slot's name, colour or material, in a module of its own so that
/// nothing in this file either can make one but by [`SlotText::clean`]
/// (issue 429) and [`SlotColour::read`] (issue 500).
mod field {
    use contracts::debug_ensures;

    /// A slot's name or material: text that its line of `filaments.conf`
    /// gives back unchanged, and nothing else.
    ///
    /// **The file is one line per slot, comma separated** (`slotN = name,
    /// colour, material`), so a field holding a comma, or a line break,
    /// does not survive the round trip. These are not only this
    /// application's text: a printer's vendor of `"Polymaker, Inc."` made a
    /// name whose comma became a field boundary, and a name typed in the
    /// FILAMENTS panel as `Bone, white` did the same, so at the next start
    /// the colour was read as the material and the colour fell to its
    /// default (issue 429). A line break is worse: it ends the line, and
    /// what follows is read as another `slotN = ...` line.
    ///
    /// What the reader gives meaning to, and so what a field cannot hold:
    /// a comma (between fields), a line break or any other control
    /// character (between lines), white space at either end (trimmed off
    /// the line and off each field) and no text at all (an empty field
    /// leaves the slot at its default). An `=` and a `#` mean something
    /// only before a line's first `=` or at its start, where a field never
    /// is, so a field can hold them.
    ///
    /// A type and not a rule each caller remembers: every door into a slot
    /// (a field typed in the panel, the file read at startup, a printer's
    /// reply) goes through [`SlotText::clean`], so there is no door that
    /// keeps the raw text.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) struct SlotText(String);

    impl SlotText {
        /// `text` as a field can hold it, or `None` when nothing is left.
        ///
        /// Each separator becomes a space rather than being dropped, so
        /// `Bone, white` is `Bone white` and not a run-on word, and the runs
        /// of spaces that leaves are one.
        #[debug_ensures(
            ret.as_ref().is_none_or(|field| cleaned(field.as_str()) == field.as_str()),
            "a clean field is its own cleaned form"
        )]
        pub(crate) fn clean(text: &str) -> Option<Self> {
            let cleaned = cleaned(text);
            (!cleaned.is_empty()).then_some(Self(cleaned))
        }

        /// `Slot N`, a slot's name until it is given one.
        pub(crate) fn numbered(position: usize) -> Self {
            Self(format!("Slot {position}"))
        }

        /// `PLA`, a slot's material until it is given one.
        pub(crate) fn pla() -> Self {
            Self("PLA".to_string())
        }

        pub(crate) fn as_str(&self) -> &str {
            &self.0
        }
    }

    /// The rule of [`SlotText::clean`], which may leave nothing.
    fn cleaned(text: &str) -> String {
        let spaced: String = text
            .chars()
            .map(|character| match character {
                ',' => ' ',
                control if control.is_control() => ' ',
                other => other,
            })
            .collect();
        spaced.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// A slot's colour: `#RRGGBB` in upper case, and nothing else.
    ///
    /// **Upper case is not cosmetic.** The rest of this pipeline is upper
    /// case by literal -- `PAINT_CODE`, `Filaments::default` -- and
    /// lower-case hex has been reported as silently ignored by slicers in
    /// this lineage. Normalising on the way in means a hand-edited `#e8e8e8`
    /// and a printer that answers in lower case both land as the same bytes
    /// in the exported package.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) struct SlotColour(String);

    impl SlotColour {
        /// `text` as a colour, or `None` if it is not one. A space at
        /// either end is no part of it, as of a name or a material.
        ///
        /// A three-digit `#RGB` is refused rather than expanded: it is not a
        /// form anything in this pipeline produces, and quietly doubling
        /// nibbles would make a typo look like a deliberate colour.
        pub(crate) fn read(text: &str) -> Option<Self> {
            let body = text.trim().strip_prefix('#')?;
            if body.len() != 6 || !body.chars().all(|c| c.is_ascii_hexdigit()) {
                return None;
            }
            Some(Self(format!("#{}", body.to_ascii_uppercase())))
        }

        /// White, a slot's colour until it is given one.
        pub(crate) fn white() -> Self {
            Self("#FFFFFF".to_string())
        }

        pub(crate) fn as_str(&self) -> &str {
            &self.0
        }

        /// The colour as iced wants it, for a swatch.
        pub(crate) fn swatch(&self) -> iced::Color {
            let channel = |at: usize| u8::from_str_radix(&self.0[at..at + 2], 16).unwrap_or(0);
            iced::Color::from_rgb8(channel(1), channel(3), channel(5))
        }
    }
}

impl Palette {
    /// The palette kept in `places`, or the defaults when there is no file.
    pub fn load(places: &crate::paths::Places) -> Self {
        Self::load_from(places.config_file(FILE).as_deref())
    }

    /// Split out so the tests can point it at a temp file, the way
    /// `printer::configured` and `welcome::read_from` are.
    pub fn load_from(path: Option<&std::path::Path>) -> Self {
        let Some(text) = path.and_then(|path| std::fs::read_to_string(path).ok()) else {
            return Self::default();
        };
        Self::parse(&text)
    }

    /// Read a palette out of the config text.
    ///
    /// Starts from the defaults and overwrites what the file names, so a file
    /// that mentions only `slot2` keeps the other three rather than producing a
    /// one-slot palette. A `slotN` beyond [`MAX_SLOTS`] is dropped: the writer
    /// cannot encode it, and silently keeping it would produce a palette whose
    /// tail can never reach a triangle.
    pub fn parse(text: &str) -> Self {
        let mut palette = Self::default();
        let mut named = 0;
        for (key, value) in crate::paths::entries(text) {
            let Some(index) = key
                .strip_prefix("slot")
                .and_then(|digits| digits.parse::<usize>().ok())
                .filter(|number| (1..=MAX_SLOTS).contains(number))
                .map(|number| number - 1)
            else {
                continue;
            };
            // A file may name a slot past the four defaults; grow to reach it,
            // filling the gap with defaults rather than with empty rows.
            while palette.slots.len() <= index {
                palette.slots.push(Slot::numbered(palette.slots.len() + 1));
            }
            palette.slots[index].apply_line(value);
            named = named.max(index + 1);
        }
        // How many there are, where the file says: fewer than the defaults
        // is a choice too. A slot the file names is never cut, having been
        // added by hand under a count that was not changed.
        let count = crate::paths::entries(text)
            .find(|(key, _)| *key == "slots")
            .and_then(|(_, value)| value.parse::<usize>().ok())
            .filter(|count| (1..=MAX_SLOTS).contains(count));
        if let Some(count) = count {
            palette.slots.truncate(count.max(named));
        }
        palette
    }

    /// Whether one more slot can be printed with.
    pub fn takes_another(&self) -> bool {
        self.slots.len() < MAX_SLOTS
    }

    /// One more slot, at the end: the others keep their numbers.
    pub fn add(&mut self) {
        if self.takes_another() {
            self.slots.push(Slot::numbered(self.slots.len() + 1));
        }
    }

    /// The last slot gone. The first stays: what is not painted prints with
    /// it.
    pub fn remove_last(&mut self) {
        if self.slots.len() > 1 {
            self.slots.pop();
        }
    }

    /// The config text for this palette, ready to write back.
    pub fn to_config(&self) -> String {
        let mut text = String::from(
            "# HaniSculpt filament slots: name, colour, material.\n\
             # Written by \"Sync filaments from printer\", and safe to edit by hand.\n",
        );
        text.push_str(&format!("slots = {}\n", self.slots.len()));
        for (index, slot) in self.slots.iter().enumerate() {
            text.push_str(&format!(
                "slot{} = {}, {}, {}\n",
                index + 1,
                slot.name.as_str(),
                slot.colour.as_str(),
                slot.material.as_str()
            ));
        }
        text
    }

    /// Write the palette to the config file in `places`.
    ///
    /// The places are the application's, and a test's application has a
    /// folder of its own (issue 194), so a test that keeps the slots, or
    /// sends `PaletteSynced`, writes there and can read it back. On
    /// 2026-09-05 one wrote over the developer's own `filaments.conf`, when
    /// this asked for the user's folder by name.
    pub fn save(&self, places: &crate::paths::Places) -> Result<(), String> {
        let Some(path) = places.config_file(FILE) else {
            return Err("no config directory to write to".to_string());
        };
        crate::files::write_replacing(&path, self.to_config().as_bytes())
    }

    /// What the 3MF writer needs.
    ///
    /// `base` is slot 1: it is the slot an *unpainted* triangle prints with,
    /// and until there is a paint tool that is every triangle.
    pub fn as_filaments(&self) -> Filaments {
        Filaments {
            colours: self.slots.iter().map(|slot| slot.colour.as_str().to_string()).collect(),
            materials: self.slots.iter().map(|slot| slot.material.as_str().to_string()).collect(),
            base: 1,
        }
    }

    /// Take the filament the printer reports into the palette.
    ///
    /// **An empty tool head leaves its slot alone.** The machine reports a slot
    /// with nothing loaded as present-but-blank, and overwriting a filament the
    /// user named and coloured with a blank row would lose work in exchange for
    /// no information. Returns what was given and what was left untouched, so
    /// the caller can say so rather than reporting a silent partial sync.
    ///
    /// **A head that says nothing counts as empty even when it claims to be
    /// present.** `filament_exist` is optional and an absent entry is read as
    /// loaded, so a machine that pads its columns with blanks and omits that
    /// array would otherwise replace a named slot with `Slot N` and an empty
    /// material -- and an empty material silently becomes PLA on the next
    /// launch, then goes out in every subsequent export.
    pub fn sync_from_printer(&mut self, reported: &[crate::printer::Filament]) -> Synced {
        let (mut given, mut skipped) = (Vec::new(), Vec::new());
        for (index, filament) in reported.iter().take(MAX_SLOTS).enumerate() {
            let says_nothing = filament.vendor.trim().is_empty()
                && filament.material.trim().is_empty()
                && filament.colour.trim().is_empty();
            if !filament.present || says_nothing {
                skipped.push(index + 1);
                continue;
            }
            while self.slots.len() <= index {
                self.slots.push(Slot::numbered(self.slots.len() + 1));
            }
            let slot = &mut self.slots[index];
            // Each field only when the machine actually named it, which is the
            // same rule `apply_line` applies to a hand-edited file.
            let name = filament.name().as_deref().and_then(SlotText::clean);
            let material = SlotText::clean(&filament.material);
            let colour = SlotColour::read(&filament.colour);
            given.push(Given {
                slot: index,
                name: name.is_some(),
                material: material.is_some(),
                colour: colour.is_some(),
            });
            slot.name = name.unwrap_or_else(|| slot.name.clone());
            slot.material = material.unwrap_or_else(|| slot.material.clone());
            slot.colour = colour.unwrap_or_else(|| slot.colour.clone());
        }
        Synced { given, skipped, beyond: reported.len().saturating_sub(MAX_SLOTS) }
    }
}

/// What a sync from the printer did ([`Palette::sync_from_printer`]).
#[derive(Debug, PartialEq, Eq)]
pub struct Synced {
    pub given: Vec<Given>,
    /// The slots left alone, counted from 1.
    pub skipped: Vec<usize>,
    /// How many filaments it has past the last slot there can be.
    pub beyond: usize,
}

/// A slot the printer gave something of, counted from 0, and what.
#[derive(Debug, PartialEq, Eq)]
pub struct Given {
    pub slot: usize,
    pub name: bool,
    pub material: bool,
    pub colour: bool,
}

impl Slot {
    /// Overwrite this slot from one `name, colour, material` line.
    ///
    /// Each field is taken only if it is there and makes sense, so a line with
    /// a mistyped colour still sets the name. An empty name is ignored rather
    /// than stored: a nameless row in the panel is indistinguishable from a
    /// rendering bug.
    fn apply_line(&mut self, value: &str) {
        let mut fields = value.split(',').map(str::trim);
        if let Some(name) = fields.next().and_then(SlotText::clean) {
            self.name = name;
        }
        if let Some(colour) = fields.next().and_then(SlotColour::read) {
            self.colour = colour;
        }
        if let Some(material) = fields.next().and_then(SlotText::clean) {
            self.material = material;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// However many slots there are, that many are read back, fewer than
    /// the defaults too; none past what a 3MF can name, nor the first gone.
    #[test]
    fn as_many_slots_are_read_back_as_were_kept() {
        let mut palette = Palette::default();
        for _ in 0..MAX_SLOTS + 2 {
            palette.remove_last();
            assert_eq!(Palette::parse(&palette.to_config()), palette);
        }
        assert_eq!(palette.slots.len(), 1);
        for _ in 0..MAX_SLOTS + 2 {
            palette.add();
            assert_eq!(Palette::parse(&palette.to_config()), palette);
        }
        assert_eq!(palette.slots.len(), MAX_SLOTS);
        assert!(!palette.takes_another());
        // One added by hand under the count of the rest is one more.
        let text = format!("{}slot5 = Bone, #EEEEDD, PLA\n", Palette::default().to_config());
        assert_eq!(Palette::parse(&text).slots.len(), 5);
        for count in ["0", "-1", "999", "x"] {
            let text = format!("slots = {count}\n");
            assert_eq!(Palette::parse(&text), Palette::default(), "{count}");
        }
    }

    /// A field of a fixture, which is clean as written.
    fn text(written: &str) -> SlotText {
        SlotText::clean(written).expect("a fixture's field is clean")
    }

    #[test]
    fn the_default_palette_is_the_writers_own_slots() {
        let palette = Palette::default();
        let filaments = Filaments::default();
        assert_eq!(palette.slots.len(), filaments.colours.len());
        assert_eq!(
            palette.as_filaments().colours,
            filaments.colours,
            "the palette invented its own colours instead of taking the writer's"
        );
        assert_eq!(palette.slots[0].name.as_str(), "Slot 1");
    }

    #[test]
    fn a_written_down_palette_is_read_back() {
        let palette = Palette::parse(
            "# my filaments
slot1 = Bone White, #E8E8E8, PLA
slot2 = Black, #202020, PETG
",
        );
        assert_eq!(palette.slots[0].name.as_str(), "Bone White");
        assert_eq!(palette.slots[0].colour.as_str(), "#E8E8E8");
        assert_eq!(palette.slots[1].material.as_str(), "PETG");
        // Untouched slots keep their defaults rather than vanishing.
        assert_eq!(palette.slots.len(), 4);
        assert_eq!(palette.slots[3].name.as_str(), "Slot 4");
    }

    #[test]
    fn lower_case_hex_is_normalised_on_the_way_in() {
        // Slicers in this lineage have been reported to ignore lower-case hex,
        // and everything else in the pipeline is upper case by literal.
        let palette = Palette::parse("slot1 = Grey, #a0b1c2, PLA\n");
        assert_eq!(palette.slots[0].colour.as_str(), "#A0B1C2");
        assert_eq!(palette.as_filaments().colours[0], "#A0B1C2");
    }

    #[test]
    fn a_field_that_makes_no_sense_leaves_that_field_alone() {
        let before = Palette::default();
        let palette = Palette::parse(
            "slot1 = Named, not-a-colour, PLA
slot2 = , #112233,
",
        );
        // The name landed even though the colour did not.
        assert_eq!(palette.slots[0].name.as_str(), "Named");
        assert_eq!(palette.slots[0].colour, before.slots[0].colour);
        // An empty name is ignored; the colour after it still lands.
        assert_eq!(palette.slots[1].name, before.slots[1].name);
        assert_eq!(palette.slots[1].colour.as_str(), "#112233");
        // An empty material is ignored rather than stored.
        assert_eq!(palette.slots[1].material, before.slots[1].material);
    }

    #[test]
    fn a_typo_in_one_slot_does_not_discard_the_others() {
        // The failure this file's forgiveness exists to prevent.
        let palette = Palette::parse(
            "slot1 = Bone White, #E8E8E8, PLA
slotFOUR = Nonsense
nonsense
slot3 = Green, #00B050, PLA
",
        );
        assert_eq!(palette.slots[0].name.as_str(), "Bone White");
        assert_eq!(palette.slots[2].name.as_str(), "Green");
    }

    #[test]
    fn a_slot_the_writer_could_not_encode_is_refused() {
        // PAINT_CODE stops at 16 because the two slicer lineages disagree above
        // it. A 17th slot could never reach a triangle.
        let palette = Palette::parse("slot17 = Too Far, #FFFFFF, PLA\n");
        assert_eq!(palette.slots.len(), 4, "a slot past the ceiling was kept");
        let palette = Palette::parse("slot16 = Just Fits, #FFFFFF, PLA\n");
        assert_eq!(palette.slots.len(), 16);
        assert_eq!(palette.slots[15].name.as_str(), "Just Fits");
        // The gap between the defaults and slot 16 is filled, not left empty.
        assert_eq!(palette.slots[9].name.as_str(), "Slot 10");
    }

    #[test]
    fn a_palette_round_trips_through_the_file_text() {
        let mut palette = Palette::default();
        palette.slots[0].name = text("Bone White");
        palette.slots[2].material = text("PETG");
        assert_eq!(Palette::parse(&palette.to_config()), palette);
    }

    #[test]
    fn no_file_at_all_is_simply_the_defaults() {
        assert_eq!(Palette::load_from(None), Palette::default());
        assert_eq!(
            Palette::load_from(Some(std::path::Path::new("/nowhere/at/all"))),
            Palette::default()
        );
    }

    #[test]
    fn an_empty_tool_head_does_not_wipe_a_slot_the_user_named() {
        use crate::printer::Filament;
        let mut palette = Palette::default();
        palette.slots[1].name = text("My Own Black");
        let Synced { skipped, .. } = palette.sync_from_printer(&[
            Filament {
                vendor: "Snapmaker".into(),
                material: "PLA".into(),
                sub_type: "Basic".into(),
                colour: "#00ff00".into(),
                present: true,
            },
            Filament {
                vendor: String::new(),
                material: String::new(),
                sub_type: String::new(),
                colour: String::new(),
                present: false,
            },
        ]);
        assert_eq!(palette.slots[0].colour.as_str(), "#00FF00");
        assert_eq!(palette.slots[0].name.as_str(), "Snapmaker PLA");
        assert_eq!(
            palette.slots[1].name.as_str(),
            "My Own Black",
            "an empty head overwrote a named slot"
        );
        assert_eq!(skipped, vec![2], "the skipped slot was not reported");
    }

    /// A vendor with a comma in it used to eat the colour on the next launch.
    #[test]
    fn a_name_from_the_printer_survives_the_config_round_trip() {
        use crate::printer::Filament;
        let mut palette = Palette::default();
        palette.sync_from_printer(&[Filament {
            vendor: "Polymaker, Inc.".into(),
            material: "PLA".into(),
            sub_type: String::new(),
            colour: "#E8E8E8".into(),
            present: true,
        }]);
        assert_eq!(palette.slots[0].colour.as_str(), "#E8E8E8");

        let reloaded = Palette::parse(&palette.to_config());
        assert_eq!(
            reloaded.slots[0], palette.slots[0],
            "a comma in the vendor name shifted every field along by one"
        );
        assert_eq!(reloaded.slots[0].colour.as_str(), "#E8E8E8", "the synced colour was lost");
        assert_eq!(
            reloaded.slots[0].material.as_str(),
            "PLA",
            "the colour was read as the material"
        );
    }

    /// A printer answering with a newline used to write extra lines into the
    /// config file, which the next launch would read as more slots.
    #[test]
    fn a_reply_cannot_inject_lines_into_the_config_file() {
        use crate::printer::Filament;
        let mut palette = Palette::default();
        palette.sync_from_printer(&[Filament {
            vendor: "Acme\nslot2 = Pwned".into(),
            material: "PLA".into(),
            sub_type: String::new(),
            colour: "#111111".into(),
            present: true,
        }]);
        let config = palette.to_config();
        // One line says how many slots there are.
        let slot_lines =
            config.lines().filter(|line| line.trim_start().starts_with("slot")).count() - 1;
        assert_eq!(slot_lines, palette.slots.len(), "the reply added a line of its own");
        assert!(!palette.slots[0].name.as_str().contains('\n'));

        let reloaded = Palette::parse(&config);
        assert_eq!(
            reloaded.slots[1].name.as_str(),
            "Slot 2",
            "an injected line became a real slot"
        );
    }

    /// A head that claims to be present but says nothing is empty, and must not
    /// replace a row the user named.
    #[test]
    fn a_blank_head_that_forgot_to_say_so_still_does_not_wipe_a_slot() {
        use crate::printer::Filament;
        let blank = |present: bool| Filament {
            vendor: String::new(),
            material: String::new(),
            sub_type: String::new(),
            colour: String::new(),
            present,
        };
        let mut palette = Palette::default();
        palette.slots[1].name = text("My Own Black");
        palette.slots[1].material = text("PETG");

        // `filament_exist` is optional, and an absent entry reads as loaded --
        // so this is a machine that pads its columns and omits that array.
        let Synced { skipped, .. } = palette.sync_from_printer(&[
            Filament {
                vendor: "Snapmaker".into(),
                material: "PLA".into(),
                sub_type: String::new(),
                colour: "#00FF00".into(),
                present: true,
            },
            blank(true),
        ]);

        assert_eq!(
            palette.slots[1].name.as_str(),
            "My Own Black",
            "a blank head overwrote a named slot"
        );
        assert_eq!(
            palette.slots[1].material.as_str(),
            "PETG",
            "an empty material became the stored one"
        );
        assert_eq!(skipped, vec![2], "the blank head was not reported as skipped");
    }

    #[test]
    fn the_swatch_is_the_colour_and_what_is_no_colour_is_none() {
        let colour = SlotColour::read(" #ff8000 ").expect("a colour").swatch();
        assert!((colour.r - 1.0).abs() < 1.0e-6);
        assert!((colour.b - 0.0).abs() < 1.0e-6);
        for broken in ["nonsense", "FF8000", "#F80", "#FF80000", "#ÿÿÿ", ""] {
            assert_eq!(SlotColour::read(broken), None, "{broken:?}");
        }
    }

    /// A palette that cannot be written leaves the one kept whole, says it
    /// could not, and leaves nothing beside it (issue 477).
    #[test]
    fn a_palette_that_cannot_be_written_leaves_the_kept_one_whole() {
        let places = crate::paths::Places::under(&crate::paths::test_root().join("palette-fails"));
        let mut palette = Palette::default();
        palette.save(&places).expect("the first palette was not written");
        let path = places.config_file(FILE).unwrap();
        let kept = std::fs::read(&path).unwrap();

        palette.slots[0].name = text("Changed");
        let blocked = crate::files::InTheWay::of(&path);
        let refused = palette.save(&places).expect_err("a blocked write was let through");
        assert!(refused.starts_with("filaments.conf: "), "{refused}");
        assert_eq!(std::fs::read(&path).unwrap(), kept, "a failed write changed the palette kept");
        drop(blocked);
        assert_eq!(crate::files::parts_in(path.parent().unwrap()), Vec::<String>::new());
    }
}
