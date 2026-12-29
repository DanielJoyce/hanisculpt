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
//! brushes called DRAW.
//!
//! Names that differ in anything else are two brushes, also when their
//! files would be called the same ("Wet clay" and "wet-clay", or two names
//! of nothing but signs): the second's file is given a number
//! ([`super::write_in`]), so neither is written over.

use std::fmt;
use std::path::Path;

use contracts::debug_ensures;

use super::{LONGEST_NAME, Presets, files_in, named};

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

/// The names a new brush may not have.
#[derive(Debug)]
pub(super) struct Taken(Vec<String>);

impl Taken {
    /// Those of the brushes on this palette, and of those in the files of
    /// this directory, if there is one.
    pub fn of(presets: &Presets, directory: Option<&Path>) -> Self {
        let mut names: Vec<String> =
            presets.palette().iter().map(|(preset, _)| preset.name.clone()).collect();
        // Every name in the files, and not `Presets::load_from`, which
        // stops at as many brushes as the palette holds.
        for file in directory.map(files_in).unwrap_or_default() {
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            names.extend(crate::paths::entries(&text).filter_map(|(key, _)| named(key)));
        }
        Self(names)
    }

    /// The brush that has this name, if one does.
    pub fn by(&self, name: &str) -> Option<&str> {
        let name = name.to_lowercase();
        self.0.iter().map(String::as_str).find(|held| held.to_lowercase() == name)
    }

    /// `name` with the first number from 2 that makes it no brush's,
    /// shortened to leave room for the number. Empty when nothing is left
    /// of `name`.
    #[debug_ensures(self.by(&ret).is_none(), "the name is no brush's")]
    #[debug_ensures(ret.is_empty() || named(&ret).as_ref() == Some(&ret), "it is kept as it is")]
    pub fn numbered(&self, name: &str) -> String {
        let Some(name) = named(name) else {
            return String::new();
        };
        // One of these is free: there are more of them than names taken.
        (2..self.0.len() + 3)
            .map(|number| {
                let number = format!(" {number}");
                let room = LONGEST_NAME - number.chars().count();
                let stem: String = name.chars().take(room).collect();
                format!("{}{number}", stem.trim_end())
            })
            .find(|candidate| self.by(candidate).is_none())
            .unwrap_or_default()
    }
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
        /// Whatever a brush is called and however many of its numbers are
        /// taken, what is suggested is free, and is a name kept as it is.
        #[test]
        fn a_numbered_name_is_free_as_it_will_be_kept(
            name in "[a-cÉß字😀 =#]{0,30}",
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
