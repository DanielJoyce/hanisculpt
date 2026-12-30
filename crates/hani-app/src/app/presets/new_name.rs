// SPDX-License-Identifier: AGPL-3.0-only

//! The name of a new brush: one no brush has. Issue 326.
//!
//! *Save* changes a brush in place. Whatever keeps a new one (*Save as
//! new*, *Keep* and *New insert brush*) asks [`Presets::new_name`] first,
//! and is refused a name that is taken.
//!
//! **Taken is taken on the palette or on the disk.** A brush on the disk
//! and not on the palette was put there since the palette was read, by a
//! second copy of the application or by hand, and [`super::write_in`]
//! writes over the file that holds a brush of the name it is given.
//!
//! **Case does not tell two brushes apart.** The panel's heading shows a
//! brush's name in capitals, so "draw" kept beside Draw would be two
//! brushes called DRAW, and "Straße" beside "STRASSE" two called STRASSE
//! ([`heading`], issue 820).
//!
//! **A number at the end of a name is counted on from.** "Clay 2" taken
//! suggests "Clay 3" and not "Clay 2 2".
//!
//! **A brush taken in from a file is never kept over one there is**
//! (issue 817): [`Taken::arriving`] says whether it is one there is, and
//! otherwise which name is free for it.
//!
//! Names that differ in anything else are two brushes, also when their
//! files would be called the same ("Wet clay" and "wet-clay", or two names
//! of nothing but signs): the second's file is given a number
//! ([`super::write_in`]), so neither is written over.

use std::fmt;
use std::path::Path;

use contracts::debug_ensures;

use super::{LONGEST_NAME, Preset, Presets, files_in, lines_of, named};

/// Why a new brush was not given the name typed for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::app) enum Refused {
    /// Nothing is left of it once it is a name a file can hold.
    Nameless,
    /// A brush has it: this one.
    Taken(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Nameless => write!(out, "give the brush a name first"),
            Refused::Taken(name) => write!(out, "there is a brush called {name} already"),
        }
    }
}

/// A name as the panel's heading shows it, in capitals, made one text for
/// every name that reads the same there. Capitals alone would leave "ẞ"
/// apart from "SS" and from "ß", so it is put in capitals, in small letters
/// and in capitals again.
fn heading(name: &str) -> String {
    name.to_uppercase().to_lowercase().to_uppercase()
}

/// `name` without the number at its end, and that number: what a space
/// parts from the rest, written as a number is ("7", and not "07").
fn counted(name: &str) -> Option<(&str, u32)> {
    let (stem, digits) = name.rsplit_once(' ')?;
    let number: u32 = digits.parse().ok()?;
    (!stem.is_empty() && number.to_string() == digits).then_some((stem, number))
}

/// What becomes of a brush taken in from a file.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::app) enum Arriving {
    /// It is this brush, the same in every setting.
    There(String),
    /// It is a new one under this name.
    New(String),
}

/// A brush whose name a new one may not have.
#[derive(Debug)]
struct Held {
    name: String,
    /// Its name as names are compared: [`heading`].
    heading: String,
    /// What it is: [`Preset::key`].
    key: String,
}

/// The names a new brush may not have, and what the brush of each is.
#[derive(Debug)]
pub(in crate::app) struct Taken(Vec<Held>);

impl Taken {
    /// Those of the brushes on this palette, and of those in the files of
    /// this directory, if there is one.
    pub fn of(presets: &Presets, directory: Option<&Path>) -> Self {
        let mut taken = Self(Vec::new());
        for (preset, _) in presets.palette() {
            taken.add(preset);
        }
        // Every name in the files, and not `Presets::load_from`, which
        // stops at as many brushes as the palette holds.
        for file in directory.map(files_in).unwrap_or_default() {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            for preset in lines_of(&text) {
                taken.add(&preset);
            }
        }
        taken
    }

    /// `preset` is kept: its name is taken from now on.
    pub fn add(&mut self, preset: &Preset) {
        self.0.push(Held {
            name: preset.name.clone(),
            heading: heading(&preset.name),
            key: preset.key(),
        });
    }

    /// What becomes of `preset`, read from a file. One whose name is free
    /// is new. One whose name is taken is there already if the brush of
    /// that name, or one of the names counted on from it, is the same in
    /// every setting: so a pack taken in twice brings nothing the second
    /// time, also where the first gave a brush of it a number.
    pub fn arriving(&self, preset: &Preset) -> Arriving {
        if self.by(&preset.name).is_none() {
            return Arriving::New(preset.name.clone());
        }
        let key = preset.key();
        let same: Vec<&Held> = self.0.iter().filter(|held| held.key == key).collect();
        if !same.is_empty() {
            let names = std::iter::once(preset.name.clone()).chain(counting_on(&preset.name));
            for name in names.take(self.0.len() + 1) {
                let name = heading(&name);
                if let Some(held) = same.iter().find(|held| held.heading == name) {
                    return Arriving::There(held.name.clone());
                }
            }
        }
        Arriving::New(self.numbered(&preset.name))
    }

    /// The brush that has this name, if one does.
    pub fn by(&self, name: &str) -> Option<&str> {
        let name = heading(name);
        self.0.iter().find(|held| held.heading == name).map(|held| held.name.as_str())
    }

    /// `name` with the first number that makes it no brush's: from 2, or
    /// on from the number it ends in. Empty when nothing is left of `name`.
    #[debug_ensures(self.by(&ret).is_none(), "the name is no brush's")]
    #[debug_ensures(ret.is_empty() || named(&ret).as_ref() == Some(&ret), "it is kept as it is")]
    pub fn numbered(&self, name: &str) -> String {
        let Some(name) = named(name) else {
            return String::new();
        };
        // One of these is free: there are more of them than names taken.
        counting_on(&name)
            .take(self.0.len() + 1)
            .find(|candidate| self.by(candidate).is_none())
            .unwrap_or_default()
    }
}

/// The names counted on from `name`: "Clay" by "Clay 2", and "Clay 2" by
/// "Clay 3", each shortened to leave room for its number.
fn counting_on(name: &str) -> impl Iterator<Item = String> + use<> {
    let (stem, last) = counted(name).unwrap_or((name, 1));
    let stem = stem.to_string();
    (u64::from(last) + 1..).map(move |number| {
        let number = format!(" {number}");
        let room = LONGEST_NAME - number.chars().count();
        let stem: String = stem.chars().take(room).collect();
        format!("{}{number}", stem.trim_end())
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::super::Preset;
    use super::*;

    fn holding(names: &[&str]) -> Presets {
        let mut presets = Presets::default();
        for name in names {
            assert!(presets.put(Preset::plain(name)));
        }
        presets
    }

    /// A name is taken whatever its case, and by a brush that came with the
    /// application as by one of the user's; one that differs in a letter or
    /// a sign is not.
    #[test]
    fn a_name_is_taken_whatever_its_case() {
        let taken = Taken::of(&holding(&["Wet clay", "Écaille"]), None);
        for (typed, held) in [
            ("Draw", Some("Draw")),
            ("dRAW", Some("Draw")),
            ("wet CLAY", Some("Wet clay")),
            ("ÉCAILLE", Some("Écaille")),
            ("Wet-clay", None),
            ("Wet clay 2", None),
            ("Ecaille", None),
        ] {
            assert_eq!(taken.by(typed), held, "{typed}");
        }
    }

    /// Two names the heading shows the same are one name, the ticket's
    /// (issue 820) and others whose capitals or small letters are not a
    /// letter for a letter.
    #[test]
    fn a_name_is_taken_that_reads_the_same_in_capitals() {
        for (held, typed) in [
            ("Straße", "STRASSE"),
            ("STRASSE", "straße"),
            ("STRAẞE", "Strasse"),
            ("ΟΔΟΣ", "οδοσ"),
            ("οδος", "οδοσ"),
            ("ﬁne", "Fine"),
            ("ı", "i"),
        ] {
            let taken = Taken::of(&holding(&[held]), None);
            assert_eq!(taken.by(typed), Some(held), "{typed}");
        }
    }

    /// A number a space parts from the name is counted on from, to the
    /// first that is free; what is no number written as one is a name.
    #[test]
    fn a_number_at_the_end_is_counted_on_from() {
        let taken = Taken::of(&holding(&["Clay 2", "Clay 4", "Knob 9"]), None);
        for (name, next) in [
            ("Clay", "Clay 3"),
            ("Clay 2", "Clay 3"),
            ("Clay 3", "Clay 5"),
            ("Knob 9", "Knob 10"),
            ("Knob", "Knob 2"),
            ("Knob 0.5", "Knob 0.5 2"),
            ("Knob 07", "Knob 07 2"),
            ("Knob2", "Knob2 2"),
            ("7", "7 2"),
            ("Knob 4294967295", "Knob 4294967296"),
            ("Knob 4294967296", "Knob 4294967296 2"),
        ] {
            assert_eq!(taken.numbered(name), next, "{name}");
        }
    }

    /// What becomes of a brush from a file: new, there already under its
    /// name or a number given to it, or new under the next.
    #[test]
    fn a_brush_from_a_file_is_new_or_there_already() {
        let brush = |line: &str| lines_of(line).next().expect("a brush");
        let mut presets = holding(&["Mine"]);
        presets.put(brush("Mine 2 = lazy:20"));
        presets.put(brush("Mine 4 = lazy:40"));
        let taken = Taken::of(&presets, None);
        for (line, becomes) in [
            ("Mine = brush:Draw", Arriving::There("Mine".into())),
            ("MINE = brush:Draw", Arriving::There("Mine".into())),
            ("mine = lazy:20", Arriving::There("Mine 2".into())),
            ("Mine = lazy:40", Arriving::There("Mine 4".into())),
            ("Mine = lazy:50", Arriving::New("Mine 3".into())),
            ("Mine 2 = lazy:40", Arriving::There("Mine 4".into())),
            ("Mine 2 = brush:Draw", Arriving::New("Mine 3".into())),
            // Of another name, the same settings are another brush.
            ("Yours = lazy:20", Arriving::New("Yours".into())),
            ("Clay = brush:Clay", Arriving::There("Clay".into())),
        ] {
            assert_eq!(taken.arriving(&brush(line)), becomes, "{line}");
        }
    }

    /// The number goes on the end of a name of any length, in characters:
    /// a name of 24 letters of two bytes each is cut to 22 of them.
    #[test]
    fn a_long_name_is_shortened_to_leave_room_for_its_number() {
        let wide = "é".repeat(LONGEST_NAME);
        let taken = Taken::of(&holding(&[&wide, "abcdefghijklmnopqrstuvw"]), None);
        assert_eq!(taken.numbered(&wide), format!("{} 2", "é".repeat(22)));
        assert_eq!(taken.numbered("abcdefghijklmnopqrstuvw"), "abcdefghijklmnopqrstuv 2");
        // No two spaces where the cut falls on one.
        assert_eq!(taken.numbered("abcdefghijklmnopqrstu wx"), "abcdefghijklmnopqrstu 2");
        assert_eq!(taken.numbered(" = # "), "");
    }

    proptest! {
        /// Two names that read the same in capitals are one name, and so
        /// are two that do in small letters.
        #[test]
        fn names_that_read_the_same_are_one(name in "[a-zß-ÿΑ-ωİıſẞﬁ]{1,8}") {
            prop_assert_eq!(heading(&name.to_uppercase()), heading(&name));
            prop_assert_eq!(heading(&heading(&name)), heading(&name));
        }

        /// Whatever a brush is called and however many of its numbers are
        /// taken, what is suggested is free, and is a name kept as it is.
        #[test]
        fn a_numbered_name_is_free_as_it_will_be_kept(
            name in "[a-cÉß字😀 =#]{0,30}( [0-9]{1,3})?",
            already in 0usize..15,
        ) {
            let mut presets = Presets::default();
            if let Some(name) = named(&name) {
                presets.put(Preset::plain(&name));
            }
            for _ in 0..already {
                let next = Taken::of(&presets, None).numbered(&name);
                prop_assume!(!next.is_empty());
                let before = presets.list.len();
                presets.put(Preset::plain(&next));
                prop_assert_eq!(presets.list.len(), before + 1, "{} wrote over a brush", next);
            }
            let taken = Taken::of(&presets, None);
            let next = taken.numbered(&name);
            prop_assert_eq!(next.is_empty(), named(&name).is_none());
            if !next.is_empty() {
                prop_assert_eq!(named(&next), Some(next.clone()));
                prop_assert_eq!(taken.by(&next), None);
            }
        }
    }
}
