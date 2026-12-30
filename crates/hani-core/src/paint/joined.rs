// SPDX-License-Identifier: AGPL-3.0-only

//! The paint of a body merged into another: what the incoming body looks
//! like, metal, chrome and varnish and all, on the layers of the one it goes
//! into.
//!
//! # What it was
//!
//! The incoming stack was put together into one field of colour and laid
//! into whichever layer was active. A layer's metal is a flag on it and a
//! varnish's finish is in no colour, so both were lost (issue 243); and
//! what the active layer was had a say in what the paint became: hidden, it
//! was not seen, and on a Varnish layer it was read as finishes.
//!
//! # What it is
//!
//! The incoming stack is flattened as a flatten of layers is
//! ([`super::flatten`]), into as few kinds as it is made of ([`Kind`]), and
//! each kind goes on a layer of this body that is of that kind, shown whole
//! and unlocked, or on a new one where there is none. Plain paint goes on
//! the active layer where that is such a layer, as it always did.
//!
//! **A voxel is of one body.** Where the incoming body has material and is
//! painted, its look is the look: every shown layer here is wiped at that
//! voxel, and then holds what came for it. So no layer above covers what came
//! in and none below shines through it, whatever the two stacks are, and it
//! does not matter where among the layers a new one is put; they keep the
//! order they had of each other. Where the incoming body is bare this one's
//! paint stays. A hidden layer here is left as it is, and one hidden there
//! does not come, as it does not in a flatten.

use std::borrow::Cow;

use contracts::debug_ensures;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use super::field::{BARE, PaintBrick, PaintField};
use super::flatten::{TooManyLayers, holds_a_metal_code, put_together};
use super::layers::{Blend, Holds, LayerId, LayerMeta, MAX_LAYERS};
use crate::brick::{BRICK_DIM, BrickCoord};
use crate::progress::{Shared, Told};
use crate::tally::{self, Grid, Part};
use crate::undo::Change;
use crate::volume::{Bits, Volume, voxels};

/// What a layer is of, among those a flatten makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Paint,
    Metal,
    Chrome,
    Varnish,
}

impl Kind {
    /// What a flatten makes, bottom to top, in the order it gives them.
    pub(super) const FLAT: [Kind; 5] =
        [Kind::Paint, Kind::Metal, Kind::Chrome, Kind::Varnish, Kind::Varnish];

    /// Whether paint of this kind laid on a layer looks the same as on a new
    /// layer of it.
    pub(super) fn takes(self, meta: &LayerMeta) -> bool {
        let whole = meta.visible && !meta.locked && meta.opacity >= 1.0;
        whole
            && match self {
                Kind::Varnish => meta.holds() == Holds::Finish,
                _ => {
                    let new = self.layer(0);
                    meta.blend == new.blend
                        && meta.metal == new.metal
                        && (meta.metal && meta.chrome) == new.chrome
                }
            }
    }

    /// A new layer of it.
    pub(super) fn layer(self, id: LayerId) -> LayerMeta {
        let named = |name: &str| LayerMeta::plain(id, name);
        match self {
            Kind::Paint => named("Paint"),
            Kind::Metal => LayerMeta { metal: true, ..named("Metal") },
            Kind::Chrome => LayerMeta { metal: true, chrome: true, ..named("Chrome") },
            Kind::Varnish => LayerMeta { blend: Blend::Varnish, ..named("Varnish") },
        }
    }
}

/// Where each of `kinds`, bottom to top, goes in the stack `metas`: a place
/// in the stack as it is then, and whether a layer is to be put in there
/// first.
///
/// Each goes over the one before it, so that they lie as they did: on the
/// layer `active` where that takes it, or on the lowest that does. Where the
/// one in hand lies over layers that would take the rest, so that using it
/// would add more of them, it is not preferred.
#[debug_ensures(ret.len() == kinds.len())]
#[debug_ensures(ret.windows(2).all(|pair| pair[0].0 < pair[1].0), "over one another")]
pub(super) fn places(metas: &[LayerMeta], active: LayerId, kinds: &[Kind]) -> Vec<(usize, bool)> {
    let new = |places: &[(usize, bool)]| places.iter().filter(|(_, new)| *new).count();
    let first = places_from(metas, Some(active), kinds);
    let lowest = places_from(metas, None, kinds);
    if new(&lowest) < new(&first) { lowest } else { first }
}

/// [`places`], `first` going before the lowest where it takes a kind.
fn places_from(metas: &[LayerMeta], first: Option<LayerId>, kinds: &[Kind]) -> Vec<(usize, bool)> {
    let mut metas = metas.to_vec();
    let mut from = 0;
    let mut out = Vec::with_capacity(kinds.len());
    for kind in kinds {
        let takes = |at: &usize| kind.takes(&metas[*at]);
        let in_hand = metas.iter().position(|meta| Some(meta.id) == first).filter(|at| *at >= from);
        let found = in_hand.filter(takes).or_else(|| (from..metas.len()).find(takes));
        let at = found.unwrap_or(from);
        if found.is_none() {
            // Of no layer's id: only its kind is asked of it here.
            metas.insert(at, kind.layer(LayerId::MAX));
        }
        out.push((at, found.is_none()));
        from = at + 1;
    }
    out
}

/// Which kinds a body may bring, asked of its layers: all it does bring are
/// among them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Brings {
    paint: bool,
    metal: bool,
    chrome: bool,
    varnish: bool,
}

impl Brings {
    fn kinds(self) -> Vec<Kind> {
        let brings = |kind: &Kind| match kind {
            Kind::Paint => self.paint,
            Kind::Metal => self.metal,
            Kind::Chrome => self.chrome,
            Kind::Varnish => self.varnish,
        };
        Kind::FLAT.into_iter().filter(brings).collect()
    }

    /// Of two bodies made one.
    pub(crate) fn and(self, other: Self) -> Self {
        Self {
            paint: self.paint || other.paint,
            metal: self.metal || other.metal,
            chrome: self.chrome || other.chrome,
            varnish: self.varnish || other.varnish,
        }
    }

    /// `metas`, `active` in hand, once this has been merged into it: the
    /// most layers it can come to. Refused where that is more than a body
    /// holds: asked before anything is written.
    pub(crate) fn into_stack(
        self,
        metas: &[LayerMeta],
        active: LayerId,
    ) -> Result<Vec<LayerMeta>, TooManyLayers> {
        let kinds = self.kinds();
        let mut out = metas.to_vec();
        for (kind, (at, new)) in kinds.iter().zip(places(metas, active, &kinds)) {
            if new {
                out.insert(at, kind.layer(LayerId::MAX));
            }
        }
        if out.len() > MAX_LAYERS { Err(TooManyLayers(out.len())) } else { Ok(out) }
    }
}

/// The layers a union added to a body, for its undo entry: `None` where it
/// added none.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Added {
    ids: Vec<LayerId>,
    active: LayerId,
}

impl Added {
    /// The change to put in the entry before the stroke's own, so that
    /// undoing puts the paint back first and then takes the layers out.
    pub(crate) fn change(self, body: crate::body::NodeId) -> Change {
        Change::LayersAdded { body, ids: self.ids, active: self.active }
    }

    /// What two unions of one stroke added between them.
    pub(crate) fn and(one: Option<Self>, other: Option<Self>) -> Option<Self> {
        match (one, other) {
            (Some(mut one), Some(other)) => {
                one.ids.extend(other.ids);
                Some(one)
            }
            (one, other) => one.or(other),
        }
    }
}

impl Volume {
    /// What merging this body into another may bring there.
    pub(crate) fn brings(&self) -> Brings {
        let mut out = Brings::default();
        for (meta, field) in self.layer_stack() {
            if !meta.visible || meta.opacity <= 0.0 || field.is_empty() {
                continue;
            }
            let varnish = meta.holds() == Holds::Finish;
            // No tool lays a metal's code on a varnish and a file can hold
            // one: a flatten makes either metal of it.
            let coded = varnish && field.bricks().values().any(holds_a_metal_code);
            out = out.and(Brings {
                paint: !varnish,
                metal: coded || !varnish && meta.metal && !meta.chrome,
                chrome: coded || !varnish && meta.metal && meta.chrome,
                varnish,
            });
        }
        out
    }

    /// What this body looks like, as a flatten of its layers: each kind it is
    /// made of and the paint of it, bottom to top. A body of one plain layer
    /// is that layer, and is not copied. Nothing where it was stopped.
    fn worn(&self, told: Told<'_>) -> Vec<(Kind, Cow<'_, PaintField>)> {
        if self.layers().is_plain() {
            return vec![(Kind::Paint, Cow::Borrowed(self.paint()))];
        }
        let stack = self.layer_stack();
        let metas: Vec<LayerMeta> = stack.iter().map(|(meta, _)| meta.clone()).collect();
        let fields: Vec<&PaintField> = stack.iter().map(|(_, field)| *field).collect();
        let fields = put_together(&metas, &fields, true, self.bare(), told).unwrap_or_default();
        Kind::FLAT
            .into_iter()
            .zip(fields)
            .filter(|(_, field)| !field.is_empty())
            .map(|(kind, field)| (kind, Cow::Owned(field)))
            .collect()
    }

    /// Take `other`'s look wherever it has surface and is painted: what a
    /// merge does with the paint of the body merged in. The layers it had to
    /// add. See the module's notes. Stopped, it changes nothing.
    pub(crate) fn union_paint_from(&mut self, other: &Volume, told: Told<'_>) -> Option<Added> {
        let _visiting = tally::during(Part::Visiting(Grid::Paint));
        // Of the steps the most are the putting together, where there is any:
        // it reads every layer of a brick, and what follows the one field.
        let (first, then) = match told {
            Some((steps, of)) if !other.layers().is_plain() => {
                (Some((steps, of * 3 / 4)), Some((steps, of - of * 3 / 4)))
            }
            told => (None, told),
        };
        let worn = other.worn(first);
        let of = covered(other, &worn, then)?;
        if of.is_empty() {
            return None;
        }

        let kinds: Vec<Kind> = worn.iter().map(|(kind, _)| *kind).collect();
        let active = self.layers().active_id();
        let places = places(&self.layers().metas(), active, &kinds);
        let mut ids = Vec::new();
        for (kind, (at, new)) in kinds.iter().zip(&places) {
            if *new {
                ids.push(self.insert_layer(*at, |id| kind.layer(id)));
            }
        }
        let shown: Vec<bool> = self.layers().metas().iter().map(|meta| meta.visible).collect();
        self.edit_each_layer(|volume, at| {
            let coming = places.iter().position(|(place, _)| *place == at);
            if shown[at] {
                volume.take_over_paint(coming.map(|index| worn[index].1.as_ref()), &of);
            }
        });
        (!ids.is_empty()).then_some(Added { ids, active })
    }

    /// Give the layer in hand `theirs` at the voxels `of`, bare where that is
    /// bare or there is none of it.
    fn take_over_paint(&mut self, theirs: Option<&PaintField>, of: &FxHashMap<BrickCoord, Bits>) {
        let parts = self.paint_parts();
        let recorder = parts.recorder;
        let changed = parts.paint.take_over(theirs, of, |coord, prior| {
            if let Some(recorder) = recorder.as_mut() {
                recorder.entry(coord).or_insert(prior);
            }
        });
        for altered in changed {
            self.paint_altered(altered);
        }
    }
}

/// The voxels where `other` has material and any of `worn` is there, by
/// brick. `None` where it was stopped.
fn covered(
    other: &Volume,
    worn: &[(Kind, Cow<'_, PaintField>)],
    told: Told<'_>,
) -> Option<FxHashMap<BrickCoord, Bits>> {
    let mut coords: Vec<BrickCoord> =
        worn.iter().flat_map(|(_, field)| field.bricks().keys().copied()).collect();
    coords.sort_unstable_by_key(|coord| (coord.0.x, coord.0.y, coord.0.z));
    coords.dedup();
    let shared = Shared::of(told, coords.len());
    let found = coords
        .par_iter()
        .filter(|_| Shared::takes_the_next(&shared))
        .filter_map(|coord| {
            let held: Vec<&PaintBrick> =
                worn.iter().filter_map(|(_, field)| field.brick(*coord)).collect();
            let mut at = other.material_in(*coord)?;
            let bare = |index: usize| held.iter().all(|brick| brick.rgba_at(index) == BARE);
            let whole =
                |brick: &&PaintBrick| matches!(brick, PaintBrick::Uniform(rgba) if *rgba != BARE);
            if !held.iter().any(whole) {
                for index in voxels(&at.clone()).filter(|index| bare(*index)) {
                    at[index / BRICK_DIM] &= !(1 << (index % BRICK_DIM));
                }
            }
            at.iter().any(|bits| *bits != 0).then_some((*coord, at))
        })
        .collect();
    shared.is_none_or(|shared| shared.goes_on()).then_some(found)
}
