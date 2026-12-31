// SPDX-License-Identifier: AGPL-3.0-only

//! How the tools' own numbers are written in the settings store
//! (`settings.rs`, issue 588): the name each tool has there, which rows it
//! has, and the sizes of them all with the sculpt they were set on
//! ([`Sizes`]). The rows are the registry's (`settings/registry.rs`); what is
//! read into the tools, and when it is kept, is
//! `app/tool_own/between_runs.rs`.
//!
//! **The sizes are one row, and a share is a row a value.** A size is in
//! millimetres and is right for the sculpt it was set on alone, so the sizes
//! and that sculpt are one value: written a row each, another copy of the
//! application, which writes the lines of the rows it set, could leave the
//! sizes of one sculpt with the name of the other. A share goes with its
//! tool wherever it is. A row of its own is what the store leaves alone where
//! this run did not change it, for another copy that did, and for a build that
//! knows a falloff or a tool this one does not.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::LazyLock;

use hani_core::BrushKind;
use hani_core::brush::compound::Shape;

use super::{Bench, Owner};
use crate::app::{MAX_MASK_STRENGTH, MIN_STRENGTH, PaintTouch, most_strength};
use crate::settings::Value;
use crate::ui::Spec;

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

    /// Whether a control sets its falloff: where it reads one
    /// (`ToolInHand::reads`).
    pub(crate) fn has_a_falloff(self) -> bool {
        match self {
            Self::Brush(_) | Self::Mask => true,
            Self::Paint(_, touch) => match touch {
                PaintTouch::Loaded
                | PaintTouch::Drybrush
                | PaintTouch::Sponge
                | PaintTouch::Wash
                | PaintTouch::Contrast
                | PaintTouch::Smooth => true,
                PaintTouch::Fill | PaintTouch::Airbrush | PaintTouch::Decal => false,
            },
            Self::StampRow | Self::Cable => false,
        }
    }

    /// Whether a control sets its flat middle.
    pub(crate) fn has_a_flat_middle(self) -> bool {
        self.takes_a_profile()
    }

    /// Whether a control sets its strength. What a paint tool lays by is the
    /// opacity, which is the paint's (`Hani::weighs_opacity`).
    pub(crate) fn has_a_strength(self) -> bool {
        matches!(self, Self::Brush(_) | Self::Mask | Self::Paint(_, PaintTouch::Smooth))
    }

    /// What its strength can be: by its control, and as read from a file.
    pub(crate) fn strength_spec(self) -> Spec {
        let most = match self {
            Self::Mask => MAX_MASK_STRENGTH,
            Self::Brush(kind) => most_strength(kind),
            Self::Paint(..) | Self::StampRow | Self::Cable => most_strength(BrushKind::Paint),
        };
        Spec::share(MIN_STRENGTH..=most)
    }

    /// What its flat middle can be: by its control, and as read from a file.
    pub(crate) fn plateau_spec(self) -> Spec {
        crate::app::studio::PLATEAU_SPEC
    }
}

/// Where a sculpt is kept, by which it is known again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Home {
    File(PathBuf),
    /// Under this name in the browser (`app/shelf.rs`).
    Shelf(String),
}

/// The size of each tool that has one, by its name, in millimetres, and the
/// sculpt they were set on, by its home.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sizes {
    of: BTreeMap<String, f32>,
    sculpt: Option<Home>,
}

impl Sizes {
    /// No tool has one.
    pub(crate) const NONE: Self = Self { of: BTreeMap::new(), sculpt: None };

    /// These sizes, set on the `sculpt`, or on one kept nowhere. A path or a
    /// name the settings file would not give back as it is counts for none:
    /// opened again, that sculpt starts the sizes afresh.
    pub(super) fn on(sculpt: Option<Home>, of: BTreeMap<String, f32>) -> Self {
        let kept = |sculpt: &Home| {
            let text = match sculpt {
                Home::File(path) => path.to_str(),
                Home::Shelf(name) => Some(name.as_str()),
            };
            text.is_some_and(|text| {
                !text.is_empty() && text.trim() == text && !text.contains(char::is_control)
            })
        };
        Self { of, sculpt: sculpt.filter(kept) }
    }

    pub(super) fn sculpt(&self) -> Option<&Home> {
        self.sculpt.as_ref()
    }

    /// `owner`'s, if it has one.
    pub(super) fn get(&self, owner: Owner) -> Option<f32> {
        self.of.get(owner.name()).copied()
    }

    /// These, and the size of each tool of `others` that has none here. None
    /// where the two are not of one sculpt, or there is no such tool.
    pub(super) fn and_the_places_of(mut self, others: &Self) -> Option<Self> {
        let had = self.of.len();
        for (name, size) in &others.of {
            self.of.entry(name.clone()).or_insert(*size);
        }
        (self.sculpt == others.sculpt && self.of.len() > had).then_some(self)
    }

    /// Those of tools this build does not know.
    pub(super) fn strangers(&self) -> BTreeMap<String, f32> {
        let known = |name: &String| NAMED.iter().any(|(_, known)| known == name);
        let of = self.of.iter().filter(|(name, _)| !known(name));
        of.map(|(name, size)| (name.clone(), *size)).collect()
    }
}

/// As `brush.draw:2.5 mask:4 on /a/sculpt.hani`, or `... kept as A sculpt` of
/// one in the browser: whichever comes first, since the rest is the path or
/// the name. An entry that is no name with
/// a finite number is left out, and the others are read.
impl Value for Sizes {
    type Range = Spec;

    /// The file of the sculpt can have one.
    const HAS_A_HASH: bool = true;

    fn parsed(text: &str) -> Option<Self> {
        let on = text.split_once(ON).map(|(sizes, path)| (sizes, Home::File(path.into())));
        let kept_as =
            text.split_once(KEPT_AS).map(|(sizes, name)| (sizes, Home::Shelf(name.into())));
        let first = on.into_iter().chain(kept_as).min_by_key(|(sizes, _)| sizes.len());
        let (sizes, sculpt) = first.map_or((text, None), |(sizes, home)| (sizes, Some(home)));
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
        match &self.sculpt {
            Some(Home::File(path)) => {
                text.push_str(ON);
                text.push_str(&path.to_string_lossy());
            }
            Some(Home::Shelf(name)) => {
                text.push_str(KEPT_AS);
                text.push_str(name);
            }
            None => {}
        }
        text
    }

    fn held(mut self, range: &Self::Range) -> Self {
        for size in self.of.values_mut() {
            *size = range.held(*size);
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

/// And between them and the name it has in the browser.
const KEPT_AS: &str = " kept as ";

/// The shape of a falloff, by the word a kept brush's file has for it
/// (`app/presets.rs`).
impl Value for Shape {
    type Range = ();

    fn parsed(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|shape| shape.label().eq_ignore_ascii_case(text))
    }

    fn written(&self) -> String {
        self.label().to_string()
    }

    fn held(self, (): &Self::Range) -> Self {
        self
    }

    #[cfg(test)]
    fn ends((): &Self::Range) -> Option<(f32, f32)> {
        None
    }
}
