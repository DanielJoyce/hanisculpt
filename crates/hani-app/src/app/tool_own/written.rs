// SPDX-License-Identifier: AGPL-3.0-only

//! How the tools' own numbers are written in the settings store
//! (`settings.rs`, issue 588): the name each tool has there, the sizes of
//! them all with the sculpt they were set on ([`Sizes`]), and one tool's
//! cross-section and strength ([`Shares`]). The rows are the registry's
//! (`settings/registry.rs`); what is read into the tools, and when it is
//! kept, is `app/tool_own/between_runs.rs`.
//!
//! **The sizes are one row and the shares a row a tool.** A size is in
//! millimetres and is right for the sculpt it was set on alone, so the sizes
//! and that sculpt are one value: written a row each, another copy of the
//! application, which writes the lines of the rows it set, could leave the
//! sizes of one sculpt with the name of the other. A share goes with its
//! tool wherever it is, and a row of its own is what the store keeps for a
//! tool this build does not know.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use hani_core::BrushKind;
use hani_core::brush::compound::{Profile, Shape};

use super::{Bench, Owner};
use crate::app::studio::plateau_within;
use crate::app::{MAX_MASK_STRENGTH, MIN_STRENGTH, most_strength};
use crate::message::PaintTouch;
use crate::settings::Value;

/// Every tool that has numbers of its own, and what it is called in a file.
static NAMED: LazyLock<Vec<(Owner, String)>> = LazyLock::new(|| {
    let brushes = BrushKind::ALL
        .into_iter()
        .filter(|kind| *kind != BrushKind::Paint)
        .map(|kind| (Owner::Brush(kind), format!("brush.{}", kind.label())));
    let paint = [(Bench::Painting, "paint"), (Bench::Shaping, "sculpt.paint")]
        .into_iter()
        .flat_map(|(bench, of)| {
            PaintTouch::ALL
                .into_iter()
                .map(move |touch| (Owner::Paint(bench, touch), format!("{of}.{}", touch.label())))
        });
    let one = |owner, name: &str| (owner, name.to_string());
    brushes
        .chain([one(Owner::Mask, "mask")])
        .chain(paint)
        .chain([one(Owner::StampRow, "row"), one(Owner::Cable, "cable")])
        .map(|(owner, name)| (owner, name.to_ascii_lowercase().replace(' ', "_")))
        .collect()
});

impl Owner {
    /// Every tool that has numbers of its own.
    pub(crate) fn every() -> impl Iterator<Item = Self> {
        NAMED.iter().map(|(owner, _)| *owner)
    }

    /// What it is called in a file.
    pub(crate) fn name(self) -> &'static str {
        let named = NAMED.iter().find(|(owner, _)| *owner == self);
        named.map_or("", |(_, name)| name.as_str())
    }

    /// Whether it reads a falloff and a strength: every tool but the two that
    /// are a size alone.
    pub(crate) fn has_shares(self) -> bool {
        !matches!(self, Self::StampRow | Self::Cable)
    }

    /// The strengths it may have: what its control offers, and what one read
    /// from a file is held to.
    pub(crate) fn strengths(self) -> RangeInclusive<f32> {
        let most = match self {
            Self::Mask => MAX_MASK_STRENGTH,
            Self::Brush(kind) => most_strength(kind),
            Self::Paint(..) | Self::StampRow | Self::Cable => most_strength(BrushKind::Paint),
        };
        MIN_STRENGTH..=most
    }
}

/// The size of each tool that has one, by its name, in millimetres, and the
/// file of the sculpt they were set on.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sizes {
    of: BTreeMap<String, f32>,
    sculpt: Option<PathBuf>,
}

impl Sizes {
    /// No tool has one.
    pub(crate) const NONE: Self = Self { of: BTreeMap::new(), sculpt: None };

    /// These sizes, set on the sculpt in the file `sculpt`, or on one in none.
    /// A path the file would not give back as it is counts for none: opened
    /// again, that sculpt starts the sizes afresh.
    pub(super) fn on(sculpt: Option<&Path>, of: BTreeMap<String, f32>) -> Self {
        let kept = |path: &&Path| {
            path.to_str().is_some_and(|path| {
                !path.is_empty() && path.trim() == path && !path.contains(char::is_control)
            })
        };
        Self { of, sculpt: sculpt.filter(kept).map(Path::to_path_buf) }
    }

    pub(super) fn sculpt(&self) -> Option<&Path> {
        self.sculpt.as_deref()
    }

    /// `owner`'s, if it has one.
    pub(super) fn get(&self, owner: Owner) -> Option<f32> {
        self.of.get(owner.name()).copied()
    }

    /// These, and for a tool that has none here the one it has in `of`.
    pub(super) fn with(&self, mut of: BTreeMap<String, f32>) -> Self {
        of.extend(self.of.iter().map(|(name, size)| (name.clone(), *size)));
        Self { of, sculpt: self.sculpt.clone() }
    }

    /// Those of tools this build does not know.
    pub(super) fn strangers(&self) -> BTreeMap<String, f32> {
        let known = |name: &String| NAMED.iter().any(|(_, known)| known == name);
        let of = self.of.iter().filter(|(name, _)| !known(name));
        of.map(|(name, size)| (name.clone(), *size)).collect()
    }
}

/// As `brush.draw:2.5 mask:4 on /a/sculpt.hani`. An entry that is no name with
/// a finite number is left out, and the others are read.
impl Value for Sizes {
    type Range = RangeInclusive<f32>;

    fn parsed(text: &str) -> Option<Self> {
        let (sizes, sculpt) = match text.split_once(ON) {
            Some((sizes, sculpt)) => (sizes, Some(Path::new(sculpt))),
            None => (text, None),
        };
        let size = |entry: &str| {
            let (name, size) = entry.split_once(':')?;
            Some((name.to_string(), f32::parsed(size)?))
        };
        Some(Self::on(sculpt, sizes.split_whitespace().filter_map(size).collect()))
    }

    fn written(&self) -> String {
        let of = self.of.iter().map(|(name, size)| format!("{name}:{}", size.written()));
        let mut text = of.collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            text.push_str("none");
        }
        if let Some(sculpt) = &self.sculpt {
            text.push_str(ON);
            text.push_str(&sculpt.to_string_lossy());
        }
        text
    }

    fn held(mut self, range: &Self::Range) -> Self {
        for size in self.of.values_mut() {
            *size = size.held(range);
        }
        self
    }

    /// Not a number: the walk of the registry has nothing to go beyond.
    #[cfg(test)]
    fn ends(_: &Self::Range) -> Option<(f32, f32)> {
        None
    }
}

/// What stands between the sizes and the file of their sculpt.
const ON: &str = " on ";

/// A tool's cross-section and strength: each a share, and so right for any
/// sculpt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Shares {
    pub(super) profile: Profile,
    pub(super) strength: f32,
}

/// As `falloff:Smooth plateau:0 strength:0.4`, in the words of a kept brush's
/// file (`app/presets.rs`). All three, or it is not one.
impl Value for Shares {
    /// Of the strength.
    type Range = RangeInclusive<f32>;

    fn parsed(text: &str) -> Option<Self> {
        let word = |key: &str| {
            text.split_whitespace()
                .filter_map(|word| word.split_once(':'))
                .find_map(|(of, value)| (of == key).then_some(value))
        };
        let falloff = word("falloff")?;
        let shape =
            Shape::ALL.into_iter().find(|shape| shape.label().eq_ignore_ascii_case(falloff))?;
        let plateau = f32::parsed(word("plateau")?)?;
        Some(Self {
            profile: Profile { shape, plateau },
            strength: f32::parsed(word("strength")?)?,
        })
    }

    fn written(&self) -> String {
        let Self { profile: Profile { shape, plateau }, strength } = self;
        format!(
            "falloff:{} plateau:{} strength:{}",
            shape.label(),
            plateau.written(),
            strength.written()
        )
    }

    fn held(mut self, range: &Self::Range) -> Self {
        self.profile.plateau = plateau_within(self.profile.plateau);
        self.strength = self.strength.held(range);
        self
    }

    /// Not a number: the walk of the registry has nothing to go beyond.
    #[cfg(test)]
    fn ends(_: &Self::Range) -> Option<(f32, f32)> {
        None
    }
}
