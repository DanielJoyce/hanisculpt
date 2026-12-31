// SPDX-License-Identifier: AGPL-3.0-only

//! The types a setting can be: how each is written, read back and held to
//! a range. See `settings.rs`.
//!
//! A number's range is a `RangeInclusive<f32>`, the very thing a number
//! field (`crate::ui::number`) and a slider are given, so a setting and its
//! control are held to one range and not to two that agree.

use std::ops::RangeInclusive;
use std::path::PathBuf;

/// A type a setting can be.
pub trait Value: Clone + PartialEq + std::fmt::Debug + 'static {
    /// What holds a value of this type to what its control can show.
    type Range: 'static;

    /// Whether a value of this type can have a `#` in it, as a path and a
    /// name can. Of one that cannot, what a line has from a `#` on is a
    /// comment; of one that can, the whole line is the value.
    const HAS_A_HASH: bool = false;

    /// `text` as a value, or none if it is not one. Not yet held to a
    /// range.
    fn parsed(text: &str) -> Option<Self>;

    /// This value as a file has it, whole: [`Value::parsed`] of it is this
    /// value again.
    fn written(&self) -> String;

    /// This value, held to `range`.
    fn held(self, range: &Self::Range) -> Self;

    /// The least and the most of `range` as numbers, where it has them:
    /// what the walk of the registry reads a value beyond each end against.
    #[cfg(test)]
    fn ends(range: &Self::Range) -> Option<(f32, f32)>;
}

/// A number: one that is finite. `nan` and `inf` parse as an `f32` and are
/// not values.
impl Value for f32 {
    type Range = RangeInclusive<f32>;

    fn parsed(text: &str) -> Option<Self> {
        text.parse().ok().filter(|number: &f32| number.is_finite())
    }

    fn written(&self) -> String {
        // The shortest text that parses back to this very number.
        format!("{self}")
    }

    fn held(self, range: &Self::Range) -> Self {
        self.clamp(*range.start(), *range.end())
    }

    #[cfg(test)]
    fn ends(range: &Self::Range) -> Option<(f32, f32)> {
        Some((*range.start(), *range.end()))
    }
}

/// The types that are read and written as the language does, and held to
/// nothing.
macro_rules! as_it_is_written {
    ($($(#[$about:meta])* $kind:ty;)*) => {$(
        $(#[$about])*
        impl Value for $kind {
            type Range = ();

            fn parsed(text: &str) -> Option<Self> {
                text.parse().ok()
            }

            fn written(&self) -> String {
                self.to_string()
            }

            fn held(self, (): &Self::Range) -> Self {
                self
            }

            #[cfg(test)]
            fn ends((): &Self::Range) -> Option<(f32, f32)> {
                None
            }
        }
    )*};
}

as_it_is_written! {
    /// A switch: `true` or `false`.
    bool;
    /// The number of a build.
    u64;
    /// A port of a machine: from 1 to 65535.
    std::num::NonZeroU16;
}

/// The types that are one of a list, each by its word: `ALL`, and `key`.
macro_rules! by_its_word {
    ($($kind:ty),*) => {$(
        impl $crate::settings::Value for $kind {
            type Range = ();

            fn parsed(text: &str) -> Option<Self> {
                Self::ALL.into_iter().find(|one| one.key() == text)
            }

            fn written(&self) -> String {
                self.key().to_string()
            }

            fn held(self, (): &Self::Range) -> Self {
                self
            }

            #[cfg(test)]
            fn ends((): &Self::Range) -> Option<(f32, f32)> {
                None
            }
        }
    )*};
}
pub(crate) use by_its_word;

/// A name a person gave: one line of text, without the spaces at its ends,
/// which a line of the file would not give back.
impl Value for String {
    type Range = ();

    const HAS_A_HASH: bool = true;

    fn parsed(text: &str) -> Option<Self> {
        (!text.contains(['\n', '\r'])).then(|| text.trim().to_string())
    }

    fn written(&self) -> String {
        self.clone()
    }

    fn held(self, (): &Self::Range) -> Self {
        self
    }

    #[cfg(test)]
    fn ends((): &Self::Range) -> Option<(f32, f32)> {
        None
    }
}

/// A letter no shortcut of the application's own has, for a key the user
/// chooses. No other can be made, so a key chosen never takes another's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreeLetter(char);

impl FreeLetter {
    pub(super) const O: Self = Self('o');

    /// Every one, in the order of the alphabet.
    pub fn all() -> Vec<Self> {
        let taken = |letter: &char| {
            crate::viewport::shortcut(&letter.to_string(), false, false, false).is_some()
        };
        ('a'..='z').filter(|letter| !taken(letter)).map(Self).collect()
    }

    /// Whether a key that spells `character` is this one's.
    pub fn is(self, character: &str) -> bool {
        character.eq_ignore_ascii_case(&self.written())
    }
}

/// As a key is named: a capital.
impl std::fmt::Display for FreeLetter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.to_ascii_uppercase())
    }
}

impl Value for FreeLetter {
    type Range = ();

    fn parsed(text: &str) -> Option<Self> {
        Self::all().into_iter().find(|letter| letter.is(text))
    }

    fn written(&self) -> String {
        self.0.to_string()
    }

    fn held(self, (): &Self::Range) -> Self {
        self
    }

    #[cfg(test)]
    fn ends((): &Self::Range) -> Option<(f32, f32)> {
        None
    }
}

/// From a least to what a function gives: the range of a count whose most
/// is known only on the machine, as the worker threads' is (from one) and
/// the memory ceiling's (from what a new ball needs, issue 557).
#[derive(Debug, Clone, Copy)]
pub struct Most {
    pub least: usize,
    pub most: fn() -> usize,
}

impl Most {
    /// Every count of the range: what a list of choices offers, and what a
    /// count is held to. A machine whose most is under the least has the
    /// least alone.
    pub fn counts(&self) -> RangeInclusive<usize> {
        self.least..=(self.most)().max(self.least)
    }
}

/// A count: a whole number, held to its least and its most.
impl Value for usize {
    type Range = Most;

    fn parsed(text: &str) -> Option<Self> {
        text.parse().ok()
    }

    fn written(&self) -> String {
        format!("{self}")
    }

    fn held(self, most: &Self::Range) -> Self {
        let counts = most.counts();
        self.clamp(*counts.start(), *counts.end())
    }

    #[cfg(test)]
    fn ends(most: &Self::Range) -> Option<(f32, f32)> {
        let counts = most.counts();
        Some((*counts.start() as f32, *counts.end() as f32))
    }
}

/// A folder, by its whole path. One that is not text, or that a line of the
/// file would not give back as it is, is not kept (`Hani::keep_the_folder`).
impl Value for PathBuf {
    type Range = ();

    const HAS_A_HASH: bool = true;

    fn parsed(text: &str) -> Option<Self> {
        let one_line = !text.contains(['\n', '\r']);
        Some(PathBuf::from(text)).filter(|path| one_line && path.is_absolute())
    }

    fn written(&self) -> String {
        self.display().to_string()
    }

    fn held(self, (): &Self::Range) -> Self {
        self
    }

    #[cfg(test)]
    fn ends((): &Self::Range) -> Option<(f32, f32)> {
        None
    }
}

/// A value of its own, or `auto`: left to the application.
impl<T: Value> Value for Option<T> {
    type Range = T::Range;

    const HAS_A_HASH: bool = T::HAS_A_HASH;

    fn parsed(text: &str) -> Option<Self> {
        if text == AUTO { Some(None) } else { T::parsed(text).map(Some) }
    }

    fn written(&self) -> String {
        self.as_ref().map_or_else(|| AUTO.to_string(), T::written)
    }

    fn held(self, range: &Self::Range) -> Self {
        self.map(|value| value.held(range))
    }

    #[cfg(test)]
    fn ends(range: &Self::Range) -> Option<(f32, f32)> {
        T::ends(range)
    }
}

/// How a setting left to the application is written. A word that no value
/// of an optional setting may be: a host called so is refused
/// (`printer::Host`).
pub const AUTO: &str = "auto";
