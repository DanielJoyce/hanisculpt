// SPDX-License-Identifier: AGPL-3.0-only

//! Undo and redo.
//!
//! One gesture is one entry. While a stroke is in progress the volume snapshots
//! each brick's prior contents the first time that stroke touches it, so a
//! stroke that passes over the same brick fifty times still costs one copy of
//! it.
//!
//! History is capped by a memory budget rather than a number of entries,
//! because entries vary by three orders of magnitude: a dab on one brick costs
//! some 20 KB and a long sweep across a model can cost tens of megabytes. A
//! count based cap would either throw away useful history or blow the memory
//! ceiling, depending on how the user happened to be working.
//!
//! # One gesture, N bodies, one entry
//!
//! An [`Entry`] is a list of [`Change`]s. That is what lets one gesture span
//! bodies: a plane cut drawn across everything on screen is N `Change::Bricks`
//! in ONE entry, and a split is a `NodeRemoved` and two `NodeAdded`s in one
//! entry. Undoing has to put all of it back or none of it, because half a split
//! is not a document state anything downstream is written against.
//!
//! **A `Change` is written from the point of view of undoing.** Applying one
//! moves the document to the EARLIER state and returns the change that would
//! move it back, so `Change::NodeAdded` means "a node was added; applying this
//! removes it again" and carries only the id, while `Change::NodeRemoved`
//! carries the whole node because putting it back is what applying it does.
//!
//! **An entry's changes are applied in REVERSE order, and each inverse is
//! collected in the order it was produced.** Worked, because getting it wrong
//! is silent: a split records `[NodeRemoved(X), NodeAdded(A), NodeAdded(B)]` in
//! the order the split performed them, so undoing runs B, A, X -- remove B,
//! remove A, put X back. Applying in the recorded order would put X back into a
//! list that still holds A and B and then remove the wrong indices. The
//! inverses come out as `[inv(B), inv(A), inv(X)]`, which is the same rule read
//! backwards: applying THAT in reverse replays the original gesture in its
//! original order. Two consequences worth having: the rule is one line of code
//! with no special cases, and the inverse of the inverse is the entry you
//! started with, index for index. `undoing_and_redoing_a_split_shaped_entry_...`
//! is what holds it.
//!
//! # The invariant that deletes sixty lines of machinery
//!
//! **A body leaves the document ONLY through a [`Change::NodeRemoved`], or
//! through a whole-document replacement that clears the history.** The stack is
//! chronological and [`History::trim`] evicts from the two FAR ENDS of it --
//! the oldest undo, then the furthest-future redo -- so a removal always sits
//! ABOVE every brick edit to the body it removed, and a `Change::Bricks`
//! is therefore always applicable. That is why there is no liveness check here,
//! no `forget_body`, and no pruning in the middle of the stack. It also
//! constrains the byte policy: **eviction must stay a prefix or a suffix drop.**
//!
//! A resample and a turn of the whole model clear it. A new working size does
//! not: no voxel changes, and what is held is resized with the document
//! ([`Document::rescale`]).
//!
//! # Two counters, one deque
//!
//! A stroke and a deleted body are both bytes, and one number cannot answer
//! both of the questions they raise. [`Entry::stroke_bytes`] is *how much
//! history am I holding* -- brick snapshots, which accumulate one gesture at a
//! time and are what [`DEFAULT_HISTORY_BUDGET`] was measured against.
//! [`Entry::reclaim_bytes`] is *what would this operation cost to keep* -- whole
//! volumes moved out of the document, where the entry IS the only copy and its
//! size is known before the operation runs, which is what lets a delete predict
//! its own prompt from the same number the allowance uses. Charging a 765 MB
//! body to the stroke budget would evict every stroke behind it; charging it to
//! nothing would let forty modest bodies sit in history unbounded.
//!
//! **So history holds up to 1.25 GB**, the two allowances together, and one
//! stroke past its own on top of that while it is one of the newest
//! ([`History::trim`]). History is invisible to the volume guard, so 1.25 GB
//! of it over a 5 GiB document is over the 6 GiB ceiling with nothing
//! predicting it.

use std::collections::VecDeque;

use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::body::{Document, Node, NodeId, NodeMeta};
use crate::brick::{Block, Brick, BrickCoord, Packs, Stored};
use crate::mask::{MaskBrick, MaskField};
use crate::paint::field::Rgba;
use crate::paint::layers::LayerId;
use crate::volume::Volume;

#[cfg(test)]
mod hand_tests;
#[cfg(test)]
mod hidden_tests;
mod packing;

use packing::{Away, Sides};

/// Bricks below which packing a stroke's priors stays on one thread.
///
/// A dab touches a handful of bricks and packing them is microseconds, where
/// spinning up a fan-out for them costs more than it saves. Lower than
/// `PARALLEL_MESH_THRESHOLD` because packing one is a much bigger unit of work
/// than a mesh, so the crossover comes sooner.
const PARALLEL_PACK_THRESHOLD: usize = 8;

/// Default ceiling on the brick snapshots undo history holds.
///
/// The whole point of the volume design is to stay well under the roughly 3 GB
/// where comparable tools fall over, so history gets a bounded slice of that
/// rather than an open ended one.
pub const DEFAULT_HISTORY_BUDGET: usize = 256 * 1024 * 1024;

/// Default ceiling on the volumes undo history is holding on BEHALF of deleted
/// bodies, separate from [`DEFAULT_HISTORY_BUDGET`].
///
/// **Also the threshold at which deleting a body prompts with its size, and
/// that is one number rather than two that happen to coincide**: a delete which
/// would be evicted before it could be undone is exactly the delete that has to
/// warn first. Forty modest 20 MB bodies is 800 MB against this allowance with
/// no single body anywhere near it, which is why the eviction itself also has
/// to say something -- see [`HistoryStats::dropped_bodies`].
///
/// **A gigabyte, raised from half of one.** The number was set when an import
/// took the document's own voxel size; once an import chose its own, a
/// 3,100,109 triangle model came in at 0.168 mm and 537 MB -- five percent over
/// the old allowance, so the gizmo refused to arm and the model could not be
/// moved at all. Half a gigabyte stopped being "larger than any body a session
/// will hold" the moment imports started resolving what the file contains.
///
/// This raises the combined history ceiling to 1.25 GB, which the module doc
/// above discusses and which the volume guard still cannot see. It buys room
/// rather than fixing the cost: a move's entry is a copy of the WHOLE field
/// because a transform rewrites every voxel, and the entry that would not be a
/// copy -- an exactly invertible move recorded as its inverse -- is the real
/// answer and is tracked separately.
pub const DEFAULT_RECLAIM_BUDGET: usize = 1024 * 1024 * 1024;

/// The prior contents of every brick one stroke changed.
///
/// A `None` brick means it did not exist before the stroke, which undo has to
/// restore just as faithfully as any content: leaving an empty brick behind
/// would leave its triangles on screen.
///
/// # Four lists, not one, and the mask's is usually the empty one
///
/// A gesture can change the field, the mask, the paint, or the mask's
/// polarity, and one entry has to put back whatever it changed. Each brick of
/// each is kept as a file has it ([`Stored`]), all but the field's once the
/// history has got to them ([`packing`]). They are kept apart rather
/// than folded into a single "brick" list because their values are not of one
/// type, and **a sculpt stroke through a mask records ZERO mask bytes** -- the mask is
/// read-only for the whole of one, so there is nothing of it to put back. That
/// is the property the storage decision in [`crate::mask`] was made for, and
/// `a_sculpt_stroke_through_a_mask_records_no_mask_bytes` is what holds it.
///
/// `polarity` is the value the mask's Invert bit held BEFORE the gesture, and
/// `None` means the gesture did not touch it. One bool rather than a rewritten
/// map is the whole reason Mask All and Invert are O(1) in undo as well as in
/// time and memory.
///
/// The paint is kept apart for the same reason the mask is: a paint stroke
/// touches no field brick and a field stroke touches no paint brick, so each
/// records only its own kind and pays only its own weight. The two
/// exceptions record both halves: a Move carries the paint with the
/// material, and a merge takes the incoming body's paint. How far the paint
/// has drifted from its material goes with the paint, in a list of its own.
#[derive(Debug, Default)]
pub struct StrokeEdit {
    bricks: PriorBricks,
    /// The mask's, the paint's and the paint's drift, which are packed later
    /// than the field's.
    sides: Sides,
    polarity: Option<bool>,
    /// What the field's bricks weigh. The sides know their own.
    field_bytes: usize,
}

/// The prior paint of a set of bricks, each with the layer it is of. See
/// [`crate::paint::layers`].
type PriorPaints = Vec<((LayerId, BrickCoord), Option<Stored<Rgba>>)>;

/// The prior drift of a set of bricks, which is kept as a paint is. See
/// [`crate::paint::drift`].
type PriorDrifts = Vec<(BrickCoord, Option<Stored<Rgba>>)>;

/// The prior contents of a set of field bricks. `None` is a brick that did
/// not exist, which undo puts back by removing it again.
type PriorBricks = Vec<(BrickCoord, Option<Stored>)>;

/// The same for mask bricks.
type PriorMasks = Vec<(BrickCoord, Option<Stored<u8>>)>;

/// `work` done to each brick of a list, in the order they came: packed for
/// history, or unpacked from it.
///
/// Across every core from [`PARALLEL_PACK_THRESHOLD`], since a wide cut
/// records hundreds and each packs from itself alone.
fn each<At: Send, From: Send, To: Send>(
    bricks: impl IntoIterator<Item = (At, Option<From>)>,
    work: impl Fn(From) -> To + Sync,
) -> Vec<(At, Option<To>)> {
    let work = |(at, brick): (At, Option<From>)| (at, brick.map(&work));
    let bricks: Vec<(At, Option<From>)> = bricks.into_iter().collect();
    if bricks.len() < PARALLEL_PACK_THRESHOLD {
        bricks.into_iter().map(work).collect()
    } else {
        bricks.into_par_iter().map(work).collect()
    }
}

/// Bricks as a stroke's record has them, each with where it is, their voxels
/// shared: what a mask or a paint enters history as.
pub(crate) fn loose<At, B: Block>(
    recorded: impl IntoIterator<Item = (At, Option<B>)>,
) -> Vec<(At, Option<Stored<B::Value>>)> {
    recorded.into_iter().map(|(at, brick)| (at, brick.as_ref().map(Stored::loose))).collect()
}

/// The live bricks of a list out of history.
pub(crate) fn unpacked<At: Send, B: Block + Send>(
    kept: Vec<(At, Option<Stored<B::Value>>)>,
) -> Vec<(At, Option<B>)> {
    each(kept, |brick| brick.brick())
}

impl StrokeEdit {
    pub(crate) fn from_recording(
        bricks: FxHashMap<BrickCoord, Option<Brick>>,
        masks: FxHashMap<BrickCoord, Option<MaskBrick>>,
        polarity: Option<bool>,
    ) -> Option<Self> {
        if bricks.is_empty() && masks.is_empty() && polarity.is_none() {
            return None;
        }
        // The field packed here, at the one place a stroke's priors enter
        // history, so no caller has to remember to.
        let bricks = each(bricks, |brick| Stored::of(&brick));
        Some(Self::from_parts(bricks, loose(masks), polarity))
    }

    /// An entry that puts back field bricks and nothing else.
    ///
    /// `#[cfg(test)]` because nothing in the shipping paths builds one any more:
    /// `end_stroke` and `apply_edit` both go through [`StrokeEdit::from_parts`]
    /// with both lists, and a constructor that quietly drops the mask half
    /// is exactly the shape a future caller should not reach for.
    #[cfg(test)]
    pub(crate) fn from_bricks(bricks: PriorBricks) -> Self {
        Self::from_parts(bricks, Vec::new(), None)
    }

    pub(crate) fn from_parts(
        bricks: PriorBricks,
        masks: PriorMasks,
        polarity: Option<bool>,
    ) -> Self {
        let field_bytes = bricks.iter().map(prior_bytes).sum();
        Self { bricks, sides: Sides::new(masks, Vec::new(), Vec::new()), polarity, field_bytes }
    }

    /// This edit, holding the prior paint of the bricks whose paint changed
    /// as well.
    ///
    /// A method to chain and not a fourth argument to
    /// [`StrokeEdit::from_parts`], so that the code that has nothing to do
    /// with paint is left as it was.
    pub(crate) fn with_paints(mut self, paints: PriorPaints) -> Self {
        let Sides { masks, drifts, .. } = self.sides;
        self.sides = Sides::new(masks, paints, drifts);
        self
    }

    /// This edit, holding the prior drift of the paint as well.
    pub(crate) fn with_drifts(mut self, drifts: PriorDrifts) -> Self {
        let Sides { masks, paints, .. } = self.sides;
        self.sides = Sides::new(masks, paints, drifts);
        self
    }

    /// How many bricks' paint this edit holds.
    #[cfg(test)]
    pub(crate) fn paint_len(&self) -> usize {
        self.sides.paints.len()
    }

    pub(crate) fn into_parts(
        self,
    ) -> (PriorBricks, PriorMasks, PriorPaints, PriorDrifts, Option<bool>) {
        let Sides { masks, paints, drifts, .. } = self.sides;
        (self.bricks, masks, paints, drifts, self.polarity)
    }

    /// Bricks this entry restores.
    #[inline]
    pub fn len(&self) -> usize {
        self.bricks.len()
    }

    /// Mask bricks this entry restores.
    #[inline]
    pub fn mask_len(&self) -> usize {
        self.sides.masks.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.bricks.is_empty()
            && self.sides.masks.is_empty()
            && self.sides.paints.is_empty()
            && self.polarity.is_none()
    }

    /// Memory this entry holds, which is what the budget counts. Less once
    /// the history has packed it ([`History::go_on_packing`]).
    #[inline]
    pub fn bytes(&self) -> usize {
        self.field_bytes + self.sides.bytes
    }
}

/// What one brick's prior contents cost the stroke budget.
///
/// `None` is a brick that did not exist, which costs the map entry and nothing
/// else -- and that is the whole reason a disjoint merge is nearly free where an
/// overlapping one is measured in gigabytes.
///
/// A free function rather than arithmetic written out at each site, because
/// [`crate::body::Document::merge_plan`] predicts a stroke's size from bricks it
/// has not recorded yet and the prediction is only worth having while it is
/// exact. Two copies of this formula would drift and nothing would say so.
#[inline]
pub(crate) fn predicted_prior_bytes(prior: Option<&Brick>) -> usize {
    size_of::<(BrickCoord, Option<Stored>)>() + prior.map_or(0, Stored::predicted_bytes)
}

/// The same of a brick already in the entry, of any of its lists.
pub(crate) fn prior_bytes<At, T: Packs>(prior: &(At, Option<Stored<T>>)) -> usize {
    size_of_val(prior) + prior.1.as_ref().map_or(0, Stored::heap_bytes)
}

/// What removing one node costs the reclaim allowance.
///
/// [`crate::Volume::stats`] and not `Brick::heap_bytes`: a brick knows nothing
/// about whole volumes, and summing it over an entry that holds one counts a
/// gigabyte as roughly zero -- which is the failure that lets a deleted dragon
/// sit in history reporting nothing. Shared with `merge_plan` for the reason
/// [`prior_bytes`] gives.
pub(crate) fn removed_node_bytes(node: &Node) -> usize {
    size_of::<Node>()
        + node.name.capacity()
        + node.volume().map_or(0, |volume| volume.stats().resident_bytes)
}

/// One thing an entry puts back.
///
/// Read every variant as the event it undoes, because that is what applying it
/// does; see the module doc. The payloads follow from that and not the other
/// way round -- `NodeRemoved` is the only one carrying a whole node, because
/// restoring one is the only thing that needs it.
pub enum Change {
    /// The prior contents of the bricks one gesture changed, in one body.
    Bricks { body: NodeId, edit: StrokeEdit },
    /// A node was added at this position. Applying removes it again.
    NodeAdded { at: usize, id: NodeId },
    /// A node was removed from this position. Applying puts it back.
    ///
    /// The node is MOVED in and never cloned: [`crate::Volume`] does not
    /// implement `Clone` at all, so a delete costs no allocation and peak
    /// memory does not rise -- it merely does not fall.
    NodeRemoved { at: usize, node: Box<Node> },
    /// A body's WHOLE mask was replaced. Applying puts the previous one back.
    ///
    /// Clear, Mask All and every absolute filter, and one variant for all of
    /// them because the thing they have in common is the thing that matters:
    /// the mask that came off is the ONLY copy of itself. It is MOVED in and
    /// never cloned, exactly as [`Change::NodeRemoved`] moves a node, so Clear
    /// allocates nothing however large the mask was.
    ///
    /// **Its bytes are charged to the reclaim allowance and never to the
    /// stroke budget**, for the reason the module doc gives about deleted
    /// bodies: this entry IS the storage, its size is known before the
    /// operation runs, and putting a gigabyte of protection against the 256 MB
    /// stroke budget would evict every stroke behind it.
    ///
    /// Polarity rides inside the field rather than beside it, which is what
    /// makes Mask All one change and not two.
    WholeMask { body: NodeId, mask: Box<MaskField> },
    /// A body's WHOLE field was replaced. Applying puts the previous one back.
    ///
    /// The transform gizmo's entry, and the shape follows [`Change::WholeMask`]
    /// exactly rather than by analogy: the field that came off IS the only copy
    /// of itself, [`crate::Volume`] does not implement `Clone` at all, so it is
    /// MOVED in and a bake allocates nothing to record itself.
    ///
    /// **Its bytes are charged to the reclaim allowance and never to the stroke
    /// budget.** A 765 MB field against the 256 MB stroke budget would evict
    /// every stroke behind it -- and the operation would then have destroyed
    /// the history it was trying to join. The reclaim allowance is the one that
    /// exists for "the entry is the storage, and its size is known before the
    /// operation runs", which is exactly this.
    ///
    /// **This is also what stops a transform clearing the history.**
    /// [`Document::rotate`] and [`Document::resample`] both make every older
    /// entry's brick coordinates meaningless, so their caller drops the whole
    /// stack; with the original field on the stack instead, undoing the bake
    /// makes those coordinates valid again and older strokes stay applicable.
    /// The invariant in the module doc holds unchanged: eviction is still a
    /// prefix or a suffix drop, and a body still only leaves through a
    /// `NodeRemoved`.
    WholeVolume { body: NodeId, volume: Box<Volume> },
    /// A row's name, eye, collapse or depth changed. Applying writes `before`.
    ///
    /// **The whole outline, both sides, over a FIXED id set.** That is what
    /// lets one variant cover rename, the eye, collapse, reorder, group and
    /// ungroup: a reparent is a permutation *plus* a depth edit, and neither
    /// half is expressible without the other. Its inverse is another one, which
    /// is why there is no second variant for "just the eye".
    ///
    /// A hundred and twenty-eight rows at some eighty bytes each is about
    /// 10 KB against a 256 MB budget. A group or an ungroup records this
    /// ALONGSIDE the `NodeAdded` or `NodeRemoved` that mints or retires the
    /// folder, never instead of it, and the order between them is worked
    /// through in [`crate::body::Document::group`].
    Outline { before: Vec<NodeMeta>, after: Vec<NodeMeta> },
    /// A row's boolean state was changed. Applying puts this one back. See
    /// `combine.rs`.
    Boolean { id: NodeId, state: crate::combine::BoolState },
    /// A body's symmetry frame was moved. Applying puts this one back. See
    /// `symmetry_frames.rs`.
    SymmetryFrame { id: NodeId, frame: crate::brush::SymmetryFrame },
    /// A body's symmetry settings were changed: which planes, the radial
    /// copies and their axis. Applying puts this whole symmetry back. See
    /// `symmetry_frames.rs`.
    Symmetry { id: NodeId, symmetry: crate::brush::Symmetry },

    /// A body's whole stack of paint layers before a change to the stack
    /// itself: a layer added, deleted, moved, merged, flattened, or its
    /// name, blend, opacity, eye or lock changed. A stroke on a layer is
    /// [`Change::Bricks`]. The whole stack, as [`Change::WholeMask`] is the
    /// whole mask; see `paint/layers.rs`.
    Layers { body: NodeId, state: Box<crate::paint::layers::LayerState> },

    /// Layers a coat added, by their ids, and the layer active before it:
    /// undoing takes them out, and keeps their paint for the redo as
    /// [`Change::LayersTaken`]. Small where [`Change::Layers`] holds the
    /// whole stack: a coat over a figure adds layers covering all of it,
    /// and a few of them kept whole outgrew the budget and pushed the
    /// oldest entries off. See `paint/coats.rs`.
    LayersAdded {
        body: NodeId,
        ids: Vec<crate::paint::layers::LayerId>,
        active: crate::paint::layers::LayerId,
    },

    /// The settings and order of a body's layers before a change to them
    /// alone: a name, a blend, an opacity, an eye, a lock, a move up or
    /// down. No paint, so a drag of an opacity costs nothing to keep.
    LayerSettings {
        body: NodeId,
        metas: Vec<crate::paint::layers::LayerMeta>,
        active: crate::paint::layers::LayerId,
    },

    /// Layers taken out by undoing a coat, to put back.
    LayersTaken { body: NodeId, taken: Box<crate::paint::layers::TakenLayers> },
}

impl Change {
    /// Whether this is of what a body is made of (its field, its mask, its
    /// paint and their layers) or of which bodies there are, and not of a row's
    /// settings alone. See [`History::content_revision`].
    fn is_of_content(&self) -> bool {
        match self {
            Change::Bricks { .. }
            | Change::NodeAdded { .. }
            | Change::NodeRemoved { .. }
            | Change::WholeMask { .. }
            | Change::WholeVolume { .. }
            | Change::Layers { .. }
            | Change::LayersAdded { .. }
            | Change::LayerSettings { .. }
            | Change::LayersTaken { .. } => true,
            Change::Outline { .. }
            | Change::Boolean { .. }
            | Change::SymmetryFrame { .. }
            | Change::Symmetry { .. } => false,
        }
    }

    /// Put this change into the document and hand back the change that would
    /// put the document back as it was.
    fn apply(self, doc: &mut Document) -> Self {
        match self {
            Change::Bricks { body, edit } => {
                // Always applicable: see the invariant in the module doc. A
                // body cannot have left the document while an edit to it is
                // still on the stack, because the removal that took it out
                // would sit above this entry and eviction is a prefix drop.
                let volume = doc
                    .volume_mut(body)
                    .expect("a brick edit names a body that is still in the document");
                Change::Bricks { body, edit: volume.apply_edit(edit) }
            }
            Change::NodeAdded { at, id } => {
                let node = doc.remove(at);
                debug_assert_eq!(node.id, id, "the node at {at} is not the one that was added");
                Change::NodeRemoved { at, node: Box::new(node) }
            }
            Change::NodeRemoved { at, node } => {
                let id = node.id;
                doc.insert(at, *node);
                Change::NodeAdded { at, id }
            }
            Change::WholeMask { body, mask } => {
                // Always applicable, by the same invariant `Change::Bricks`
                // rests on: a removal sits above every edit to the body it
                // removed, and eviction is a prefix or a suffix drop.
                let volume = doc
                    .volume_mut(body)
                    .expect("a mask change names a body that is still in the document");
                let previous = volume.replace_mask(*mask);
                Change::WholeMask { body, mask: Box::new(previous) }
            }
            Change::Layers { body, state } => {
                let volume = doc
                    .volume_mut(body)
                    .expect("a layers change names a body that is still in the document");
                let previous = volume.restore_layers(*state);
                Change::Layers { body, state: Box::new(previous) }
            }
            Change::LayerSettings { body, metas, active } => {
                let volume = doc
                    .volume_mut(body)
                    .expect("a layers change names a body that is still in the document");
                let (metas, active) = volume.arrange_layers(metas, active);
                Change::LayerSettings { body, metas, active }
            }
            Change::LayersAdded { body, ids, active } => {
                let volume = doc
                    .volume_mut(body)
                    .expect("a layers change names a body that is still in the document");
                let taken = volume.take_layers(&ids);
                if let Some(at) = volume.layers().index_of(active) {
                    volume.set_active_layer(at);
                }
                Change::LayersTaken { body, taken: Box::new(taken) }
            }
            Change::LayersTaken { body, taken } => {
                let volume = doc
                    .volume_mut(body)
                    .expect("a layers change names a body that is still in the document");
                let active = volume.layers().active_id();
                let ids = taken.layers.iter().map(|(_, meta, _)| meta.id).collect();
                volume.put_layers_back(*taken);
                Change::LayersAdded { body, ids, active }
            }
            Change::WholeVolume { body, volume } => {
                // Always applicable, by the same invariant `Change::Bricks`
                // rests on: a removal sits above every edit to the body it
                // removed, and eviction is a prefix or a suffix drop.
                let previous = doc
                    .replace_volume(body, *volume)
                    .expect("a field change names a body that is still in the document");
                // **Both sides marked dirty, and the outgoing side is the half
                // that is easy to forget.** The same pairing
                // [`crate::Volume::replace_mask`] makes, for a sharper reason:
                // the field that arrives brings its own dirty set, and that set
                // is EMPTY, because whatever remeshed it last drained it. So a
                // swap that marks nothing tells the renderer nothing, and the
                // screen goes on drawing the body where the change that is
                // being undone put it -- geometry and interaction in different
                // places, silently. The bricks the outgoing field occupied are
                // marked in the INCOMING one so that each of them remeshes to
                // an empty slice, which is also what hands its pool slot back.
                //
                // Not folded into [`Document::replace_volume`], which would be
                // the tidier home for it: the gizmo takes a field OUT by
                // swapping an empty placeholder in, and a blanket rule there
                // would mark the real field's bricks in a placeholder that is
                // about to be dropped, then mark nothing at all in the field
                // that replaces it. The dirty pairing belongs to the callers
                // that know which two fields are really being exchanged.
                let landed = doc
                    .volume_mut(body)
                    .expect("the field just swapped in is still in the document");
                landed.mark_everything_dirty();
                landed.mark_where_it_was(previous.brick_coords());
                Change::WholeVolume { body, volume: Box::new(previous) }
            }
            Change::Outline { before, after } => {
                debug_assert!(
                    same_ids(&before, &after),
                    "an outline change is a permutation over a fixed id set"
                );
                // Only the eyes this change moved: one that an undo above it
                // opened ([`to_show`]) stays open. And so the inverse
                // holds the outline as it is now, which may not be `after`.
                let now = doc.outline();
                let eye = |metas: &[NodeMeta], id| {
                    metas.iter().find(|meta| meta.id == id).map(|meta| meta.visible)
                };
                let mut back = before;
                for meta in &mut back {
                    if eye(&after, meta.id) == Some(meta.visible) {
                        meta.visible = eye(&now, meta.id).unwrap_or(meta.visible);
                    }
                }
                doc.set_outline(&back);
                Change::Outline { before: now, after: back }
            }
            Change::Boolean { id, state } => {
                let before = doc.put_bool_state(id, state);
                Change::Boolean { id, state: before }
            }
            Change::SymmetryFrame { id, frame } => {
                let before = doc.put_symmetry_frame(id, frame);
                Change::SymmetryFrame { id, frame: before }
            }
            Change::Symmetry { id, symmetry } => {
                let before = doc.symmetry(id);
                doc.put_symmetry(id, symmetry);
                Change::Symmetry { id, symmetry: before }
            }
        }
    }

    /// The change in a document made `factor` times its size: what it holds
    /// in millimetres. A brick, a mask and a layer of paint are by voxel, and
    /// their distances in voxels.
    ///
    /// Every change by name, so that a new one is asked what it holds.
    fn rescale(&mut self, factor: f32) {
        match self {
            Change::NodeRemoved { node, .. } => node.rescale(factor),
            Change::WholeVolume { volume, .. } => volume.rescale(factor),
            Change::SymmetryFrame { frame, .. } => *frame = frame.rescaled(factor),
            Change::Symmetry { symmetry, .. } => *symmetry = symmetry.rescaled(factor),
            Change::Bricks { .. }
            | Change::NodeAdded { .. }
            | Change::WholeMask { .. }
            | Change::Outline { .. }
            | Change::Boolean { .. }
            | Change::Layers { .. }
            | Change::LayersAdded { .. }
            | Change::LayerSettings { .. }
            | Change::LayersTaken { .. } => {}
        }
    }

    /// The node this change is about.
    ///
    /// For an outline change that is the first row it actually moved or
    /// edited, and not simply the first row in the document: what the caller
    /// does with this is name it in a status line, and "renamed Body 1" for a
    /// rename of Body 7 is worse than saying nothing.
    fn node(&self) -> NodeId {
        match self {
            Change::Bricks { body, .. } => *body,
            Change::NodeAdded { id, .. } => *id,
            Change::NodeRemoved { node, .. } => node.id,
            Change::WholeMask { body, .. } => *body,
            Change::WholeVolume { body, .. } => *body,
            Change::Layers { body, .. }
            | Change::LayerSettings { body, .. }
            | Change::LayersAdded { body, .. }
            | Change::LayersTaken { body, .. } => *body,
            Change::Boolean { id, .. }
            | Change::SymmetryFrame { id, .. }
            | Change::Symmetry { id, .. } => *id,
            Change::Outline { before, after } => {
                before.iter().zip(after).find(|(was, now)| was != now).map_or_else(
                    || before.first().map_or(NodeId(0), |meta| meta.id),
                    |(was, _)| was.id,
                )
            }
        }
    }

    /// What this change costs the stroke budget.
    fn stroke_bytes(&self) -> usize {
        match self {
            Change::Bricks { edit, .. } => edit.bytes(),
            // Both hold a whole thing that was moved out of the document
            // rather than copied out of it. See `reclaim_bytes`.
            Change::NodeRemoved { .. } | Change::WholeMask { .. } | Change::WholeVolume { .. } => 0,
            Change::NodeAdded { .. }
            | Change::Boolean { .. }
            | Change::SymmetryFrame { .. }
            | Change::Symmetry { .. } => size_of::<Self>(),
            Change::Outline { before, after } => {
                before.iter().chain(after).map(NodeMeta::bytes).sum()
            }
            Change::Layers { state, .. } => state.bytes(),
            Change::LayersAdded { ids, .. } => size_of::<Self>() + ids.len() * 4,
            Change::LayerSettings { metas, .. } => metas
                .iter()
                .map(|meta| size_of::<crate::paint::layers::LayerMeta>() + meta.name.len())
                .sum(),
            Change::LayersTaken { taken, .. } => taken.bytes(),
        }
    }

    /// What this change costs the reclaim allowance.
    ///
    /// See [`removed_node_bytes`], which is shared with the walk that predicts
    /// a merge's size before the merge happens.
    fn reclaim_bytes(&self) -> usize {
        match self {
            Change::NodeRemoved { node, .. } => removed_node_bytes(node),
            Change::WholeMask { mask, .. } => size_of::<MaskField>() + mask.bytes(),
            // `resident_bytes`, the same measure `removed_node_bytes` takes of
            // a deleted body's field, so a bake and a delete are charged in one
            // currency against one allowance.
            Change::WholeVolume { volume, .. } => {
                size_of::<Volume>() + volume.stats().resident_bytes
            }
            _ => 0,
        }
    }
}

/// Whether two outline snapshots name the same rows, in any order.
///
/// A `debug_assert` and not a refusal: an outline change that added or dropped
/// an id would be a structural edit wearing a permutation's clothes, and the
/// two sides of it could then never be each other's inverse. Sorted rather than
/// hashed because [`crate::body::MAX_NODES`] is 128 and this runs at an undo
/// press.
fn same_ids(before: &[NodeMeta], after: &[NodeMeta]) -> bool {
    let ids = |metas: &[NodeMeta]| {
        let mut ids: Vec<NodeId> = metas.iter().map(|meta| meta.id).collect();
        ids.sort_unstable();
        ids
    };
    ids(before) == ids(after)
}

/// The closed eyes, a body's own and those of the folders over it, that hide
/// what `changes` are of: opened by a step of the history, so that nothing
/// changes out of sight.
///
/// Until issue 908 such a step was refused, and showing the body as the
/// refusal asked was an entry of its own, whose undo hid it again: nothing
/// under it could be undone any more.
///
/// **A change of the rows and of their settings opens nothing**, as the list
/// shows it whatever the eyes say. Opening one would do harm besides:
///
/// - `NodeRemoved` puts back a body that is not in the document, with the
///   eye it had, which a person closed.
/// - `NodeAdded` takes one out. A folder opened for it would stay open over
///   what is still in it.
/// - `Outline` is how the eye itself is undone.
fn to_show(changes: &[Change], doc: &Document) -> Vec<NodeId> {
    let mut closed = Vec::new();
    for change in changes {
        let body = match change {
            Change::Bricks { body, .. }
            | Change::WholeMask { body, .. }
            | Change::WholeVolume { body, .. }
            | Change::Layers { body, .. }
            | Change::LayerSettings { body, .. }
            | Change::LayersAdded { body, .. }
            | Change::LayersTaken { body, .. } => *body,
            Change::NodeAdded { .. }
            | Change::NodeRemoved { .. }
            | Change::Outline { .. }
            | Change::Boolean { .. }
            | Change::SymmetryFrame { .. }
            | Change::Symmetry { .. } => continue,
        };
        for row in doc.closed_eyes_over(body) {
            if !closed.contains(&row) {
                closed.push(row);
            }
        }
    }
    closed
}

/// One gesture: everything it changed, across every body it touched.
pub struct Entry {
    changes: Vec<Change>,
    /// What the application calls it, to say when it is undone or redone;
    /// empty if it was given no name. Nothing here reads it.
    name: String,
    /// Which it is of those the history has taken in, by which the packing
    /// thread's answer finds it ([`packing`]). Nought until then.
    serial: u64,
    stroke_bytes: usize,
    reclaim_bytes: usize,
    /// Where the operation moved the hand, if it did.
    hand: Option<Hand>,
    /// The eyes that the step that made this one opened, which applying it
    /// closes again.
    opened: Opened,
}

/// The rows whose eyes a step of the history opened ([`to_show`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Opened {
    /// Before its changes were made.
    before: Vec<NodeId>,
    /// After them: a body they changed was put under a folder that is hidden,
    /// as by undoing the bake of one.
    after: Vec<NodeId>,
}

impl Opened {
    fn rows(&self) -> Vec<NodeId> {
        self.before.iter().chain(&self.after).copied().collect()
    }
}

/// The body in hand before an operation and the one after it. Two different
/// bodies: an operation that leaves the hand where it was has none of these,
/// and undoing it does not move the hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Hand {
    before: NodeId,
    after: NodeId,
}

impl Hand {
    fn moved(before: NodeId, after: NodeId) -> Option<Self> {
        (before != after).then_some(Self { before, after })
    }
}

impl Entry {
    /// Both byte counts are summed once, here, because a `NodeRemoved` costs a
    /// walk of a whole brick map to measure and the budget asks for it on every
    /// push, trim and eviction.
    ///
    /// An operation that may put another body in hand says so as well, with
    /// [`Entry::with_hand_from`].
    pub fn new(changes: Vec<Change>) -> Self {
        let stroke_bytes = changes.iter().map(Change::stroke_bytes).sum();
        let reclaim_bytes = changes.iter().map(Change::reclaim_bytes).sum();
        Self {
            changes,
            name: String::new(),
            serial: 0,
            stroke_bytes,
            reclaim_bytes,
            hand: None,
            opened: Opened::default(),
        }
    }

    /// This entry, called `name`. Its undo and its redo keep the name.
    #[must_use]
    pub fn named(self, name: impl Into<String>) -> Self {
        Self { name: name.into(), ..self }
    }

    /// The entry of an operation that began with `before` in hand and has left
    /// `doc` as it is now: an undo puts `before` in hand again, and a redo the
    /// body that is in hand now (issue 811). Where they are the same body the
    /// undo does not move the hand.
    #[must_use]
    pub fn with_hand_from(mut self, before: NodeId, doc: &Document) -> Self {
        self.hand = Hand::moved(before, doc.active());
        self
    }

    /// The common case: one stroke, on one body.
    pub fn stroke(body: NodeId, edit: StrokeEdit) -> Self {
        Self::new(vec![Change::Bricks { body, edit }])
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// How many changes one gesture turned out to be.
    ///
    /// The number a caller checks when the whole promise of an operation is
    /// that it is ONE entry however many rows it touched -- a split into forty
    /// parts is forty `NodeAdded` and one `NodeRemoved`, and an assertion on
    /// the body count alone would pass just as well for forty entries.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.changes.len()
    }

    /// Brick snapshots, against [`DEFAULT_HISTORY_BUDGET`].
    #[inline]
    pub fn stroke_bytes(&self) -> usize {
        self.stroke_bytes
    }

    /// Volumes held on behalf of deleted bodies, against
    /// [`DEFAULT_RECLAIM_BUDGET`].
    #[inline]
    pub fn reclaim_bytes(&self) -> usize {
        self.reclaim_bytes
    }

    /// Whether this entry is the only copy of a body that is not in the
    /// document.
    #[inline]
    fn holds_a_body(&self) -> bool {
        self.changes.iter().any(|change| matches!(change, Change::NodeRemoved { .. }))
    }

    /// Whether it adds a row to the document or takes one away, which is what
    /// can put another body in hand: see [`Entry::with_hand_from`].
    #[must_use]
    pub fn changes_rows(&self) -> bool {
        let of_rows = |change: &Change| {
            matches!(change, Change::NodeAdded { .. } | Change::NodeRemoved { .. })
        };
        self.changes.iter().any(of_rows)
    }

    /// Whether any of it is of what a body is made of. See
    /// [`History::content_revision`].
    fn is_of_content(&self) -> bool {
        self.changes.iter().any(Change::is_of_content)
    }

    /// The first node this entry names, which is what the caller selects or
    /// reports on.
    fn first_node(&self) -> Option<NodeId> {
        self.changes.first().map(Change::node)
    }

    /// Apply every change and hand back the entry that would undo this one.
    ///
    /// Reverse order, inverses collected as they are produced. The module doc
    /// works through why, and why the two halves of that sentence are not
    /// interchangeable.
    ///
    /// **The hand goes back to where it was before the operation**, whichever
    /// body has been taken up since, if the operation moved it
    /// ([`Entry::with_hand_from`]). Otherwise it stays where it is. The one
    /// case left is a body in hand that this takes out of the document: the
    /// first that this puts there is in hand after it, or the nearest row if
    /// it puts none ([`Document::remove`]), and the inverse gives it back.
    ///
    /// **What it changes is in view**: the eyes over it are opened, those that are
    /// closed before the changes and those that are after, and the inverse closes
    /// each where this opened it.
    #[contracts::debug_ensures(doc.volume(doc.active()).is_some())]
    fn apply(self, doc: &mut Document) -> Self {
        let in_hand = doc.active();
        let hand = self.hand;
        let before = to_show(&self.changes, doc);
        doc.set_eyes(&before, true);
        doc.set_eyes(&self.opened.after, false);
        let mut inverses = Vec::with_capacity(self.changes.len());
        for change in self.changes.into_iter().rev() {
            inverses.push(change.apply(doc));
        }
        let next = if let Some(hand) = hand {
            Some(hand.before)
        } else if doc.volume(in_hand).is_some() {
            Some(in_hand)
        } else {
            let put_there = |id: NodeId| {
                inverses
                    .iter()
                    .any(|change| matches!(change, Change::NodeAdded { id: at, .. } if *at == id))
            };
            let mut bodies = doc.bodies().map(|(id, _)| id);
            bodies.find(|id| put_there(*id))
        };
        if let Some(next) = next.filter(|id| doc.volume(*id).is_some()) {
            doc.set_active(next);
        }
        let after = to_show(&inverses, doc);
        doc.set_eyes(&after, true);
        doc.set_eyes(&self.opened.before, false);
        let opened = Opened { before, after };
        let hand = match hand {
            Some(Hand { before, after }) => Hand::moved(after, before),
            None => Hand::moved(in_hand, doc.active()),
        };
        Self { hand, opened, ..Self::new(inverses).named(self.name) }
    }
}

/// What an undo or a redo did, and to what.
///
/// It is applied whole or there is nothing to apply: a body that is hidden is
/// shown as part of the step ([`Applied::opened`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoOutcome {
    /// Applied whole.
    Applied(Applied),
    /// The stack was empty.
    Nothing,
}

/// A step of the history, as it went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// The first node the entry touched.
    pub touched: NodeId,
    /// The rows whose eyes it opened, so that what it changed is seen: a body's
    /// own, and those of the folders over it.
    pub opened: Vec<NodeId>,
    /// The rows whose eyes it closed again, the step the other way having opened
    /// them.
    pub closed: Vec<NodeId>,
}

/// What the history is holding, for the debug overlay.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct HistoryStats {
    pub undo_entries: usize,
    pub redo_entries: usize,
    /// Brick snapshots, on both stacks.
    pub bytes: usize,
    pub budget_bytes: usize,
    /// Volumes held on behalf of deleted bodies, on both stacks.
    pub reclaim_bytes: usize,
    pub reclaim_budget_bytes: usize,
    /// Entries dropped off the far end because a budget was reached.
    pub dropped: usize,
    /// Of those, the ones that were holding a deleted body.
    ///
    /// Separate from [`HistoryStats::dropped`] because it is the only one that
    /// has to be said out loud: two 300 MB folder deletes each pass the 512 MB
    /// prompt individually and then evict each other, and no per-operation
    /// prompt can catch that pair. A dropped stroke costs the user a redo they
    /// did not ask for; a dropped body costs them the body.
    pub dropped_bodies: usize,
}

/// A bounded stack of gestures.
pub struct History {
    undo: VecDeque<Entry>,
    /// The gestures that have been undone, oldest-undone FIRST.
    ///
    /// A `VecDeque` and not a `Vec` because both ends are used: the back is the
    /// next entry to redo, and the front is the one furthest into the future,
    /// which is the end [`History::trim`] evicts from.
    redo: VecDeque<Entry>,
    budget: usize,
    reclaim_budget: usize,
    bytes: usize,
    reclaim_bytes: usize,
    dropped: usize,
    dropped_bodies: usize,
    /// One more at every push, undo and redo. See [`History::revision`].
    revision: u64,
    /// The same, of the entries that changed what a body is made of. See
    /// [`History::content_revision`].
    content_revision: u64,
    /// The entry whose mask and paint are being packed, if one is, and how
    /// many entries have been taken in. See [`packing`].
    packing: Option<Away>,
    entries: u64,
    /// See [`History::times_cleared`].
    times_cleared: u64,
}

impl History {
    /// A count of what has happened to the history: one more at every
    /// push, undo and redo. A gesture that should be one entry however
    /// many messages it is (a layer's opacity dragged, its name typed)
    /// pushes once and goes on while this has not moved. See
    /// `app/layers.rs`.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// [`History::revision`] for the entries that changed what a body is made
    /// of or which bodies there are: a row renamed, hidden or combined another
    /// way leaves it where it is. For work on a copy of the bodies, which asks
    /// at its end whether they are the ones it copied (`app/long_work.rs`).
    ///
    /// A body's own counts do not say it alone: an undo that puts a whole
    /// stack of layers back puts their paint's counts back with it, and the
    /// stroke after it comes to a number that was there before, over other
    /// paint.
    pub fn content_revision(&self) -> u64 {
        self.content_revision
    }

    /// How often it was emptied, which it is when the document is another one,
    /// or is on another lattice, or was turned: when a place in the one is no
    /// place in the other. For work whose result is a body more, which asks
    /// nothing else of the document.
    pub fn times_cleared(&self) -> u64 {
        self.times_cleared
    }

    /// One more thing has happened to the history, over an entry that is of a
    /// body's content or is not.
    fn count(&mut self, of_content: bool) {
        self.revision += 1;
        self.content_revision += u64::from(of_content);
    }

    /// The stroke budget is a parameter and the reclaim allowance is not,
    /// because the one number tests and callers vary is the first.
    pub fn new(budget_bytes: usize) -> Self {
        Self::with_budgets(budget_bytes, DEFAULT_RECLAIM_BUDGET)
    }

    pub fn with_budgets(budget_bytes: usize, reclaim_budget_bytes: usize) -> Self {
        Self {
            undo: VecDeque::new(),
            redo: VecDeque::new(),
            budget: budget_bytes,
            reclaim_budget: reclaim_budget_bytes,
            bytes: 0,
            reclaim_bytes: 0,
            dropped: 0,
            dropped_bodies: 0,
            revision: 0,
            content_revision: 0,
            packing: None,
            entries: 0,
            times_cleared: 0,
        }
    }

    /// Record a finished gesture.
    ///
    /// Doing anything new invalidates the redo stack, which is the universal
    /// convention and the only one that cannot produce a history that never
    /// happened.
    pub fn push(&mut self, mut entry: Entry) {
        if entry.is_empty() {
            return;
        }
        entry.serial = self.next_serial();
        self.bytes += entry.stroke_bytes;
        self.reclaim_bytes += entry.reclaim_bytes;
        self.count(entry.is_of_content());
        self.undo.push_back(entry);
        self.clear_redo();
        self.trim();
    }

    fn next_serial(&mut self) -> u64 {
        self.entries += 1;
        self.entries
    }

    /// Drop the entries furthest from where the user is standing, while EITHER
    /// allowance is over.
    ///
    /// **The entry at each end of the cursor is kept whatever it costs**, and
    /// the two protections are the same rule rather than two: dropping
    /// `undo.back()` means the user's last action cannot be undone, dropping
    /// `redo.back()` means the undo they just pressed cannot be taken back.
    /// Both are a silent loss of the gesture they are standing on, and both are
    /// worse than briefly exceeding a soft ceiling. Hence the guard is "while
    /// EITHER stack holds more than one entry" rather than a count of the two
    /// together: an over-budget pair of one undo and one redo is a state this
    /// deliberately settles in.
    ///
    /// **The largest stroke is not counted while it is past the budget by
    /// itself**, wherever in the stacks it is: what lies beside it is held to
    /// the budget alone. Counted, it was dropped by the next entry, however
    /// small, a rename among them (issue 607). So the strokes held are at most
    /// the budget and one entry. A deleted body past its allowance still goes
    /// with the next entry, which is what its prompt said.
    ///
    /// **The undo stack is evicted oldest-first and nothing else, ever.** The
    /// module doc's invariant -- that a `Bricks` change is always applicable --
    /// holds only because eviction is a prefix drop; taking the largest entry
    /// out of the middle instead would leave brick edits above a removal that
    /// is no longer there.
    ///
    /// # Why it also pops the redo stack, and from the FRONT
    ///
    /// Read the two stacks as one timeline with a cursor between them: the undo
    /// stack is the past in order, and the redo stack is the future with its
    /// BACK nearest the cursor. So `redo.front()` is the entry furthest into
    /// the future, and dropping it is the exact mirror of dropping the oldest
    /// undo entry -- a suffix drop, which keeps every entry that remains
    /// applicable in order for the same reason the prefix drop does.
    ///
    /// Nothing evicted the redo stack before this, and it is not a hypothetical
    /// leak. Any entry whose INVERSE is larger than itself grows the history
    /// permanently: a stroke into empty space records `None` per brick, 32
    /// bytes, and hands back the 128 KB bricks it created. Masking makes that
    /// the normal case rather than the odd one, and two hundred such strokes
    /// undone is a redo stack of roughly a gigabyte that nothing would ever
    /// reclaim.
    fn trim(&mut self) {
        while self.is_over() && (self.undo.len() > 1 || self.redo.len() > 1) {
            // The oldest past first, and only then the furthest future: the
            // user is more likely to reach for one more undo than for the redo
            // at the far end of a run they have already walked away from.
            //
            // The loop guard is what makes the second arm safe: reaching it
            // means the undo stack is down to its protected entry, so the redo
            // stack is the one holding more than one and `pop_front` cannot be
            // the entry nearest the cursor.
            let dropped =
                if self.undo.len() > 1 { self.undo.pop_front() } else { self.redo.pop_front() };
            let Some(dropped) = dropped else {
                break;
            };
            self.bytes -= dropped.stroke_bytes;
            self.reclaim_bytes -= dropped.reclaim_bytes;
            self.dropped += 1;
            if dropped.holds_a_body() {
                self.dropped_bodies += 1;
            }
        }
    }

    /// Whether what is held is past either allowance, the largest stroke left
    /// out where it is past the budget by itself.
    fn is_over(&self) -> bool {
        if self.reclaim_bytes > self.reclaim_budget {
            return true;
        }
        if self.bytes <= self.budget {
            return false;
        }
        let entries = self.undo.iter().chain(&self.redo);
        let largest = entries.map(|entry| entry.stroke_bytes).max().unwrap_or(0);
        largest <= self.budget || self.bytes - largest > self.budget
    }

    fn clear_redo(&mut self) {
        for entry in self.redo.drain(..) {
            self.bytes -= entry.stroke_bytes;
            self.reclaim_bytes -= entry.reclaim_bytes;
        }
    }

    #[inline]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    #[inline]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// What the entry the next undo takes back is called: after a redo, the
    /// one redone. Empty if it has no name, `None` with nothing to undo.
    pub fn undo_name(&self) -> Option<&str> {
        self.undo.back().map(|entry| entry.name.as_str())
    }

    /// What the entry the next redo brings back is called: after an undo,
    /// the one undone.
    pub fn redo_name(&self) -> Option<&str> {
        self.redo.back().map(|entry| entry.name.as_str())
    }

    /// Undo the most recent gesture.
    ///
    /// Whole or not at all: half a split is not a state the document's
    /// invariants survive. A body it changes that is hidden is shown with it, and
    /// hidden again by the redo.
    ///
    /// Applying an entry hands back its inverse, so the redo stack is built
    /// from the state that was actually replaced rather than from a guess.
    pub fn undo(&mut self, doc: &mut Document) -> UndoOutcome {
        let Some(entry) = self.undo.pop_back() else {
            return UndoOutcome::Nothing;
        };
        self.count(entry.is_of_content());
        self.apply(entry, doc, |history, inverse| history.redo.push_back(inverse))
    }

    /// Redo the most recently undone gesture, in the same way.
    pub fn redo(&mut self, doc: &mut Document) -> UndoOutcome {
        let Some(entry) = self.redo.pop_back() else {
            return UndoOutcome::Nothing;
        };
        self.count(entry.is_of_content());
        self.apply(entry, doc, |history, inverse| history.undo.push_back(inverse))
    }

    /// The half undo and redo share: swap the entry into the document and put
    /// its inverse on the other stack, keeping both counters straight.
    ///
    /// **Both directions trim, and the reason is that an inverse is NOT the
    /// same bytes.** This used to say it was, and that was wrong in the one
    /// direction that matters: a stroke that CREATES bricks records `None` for
    /// each of them -- 32 bytes -- and its inverse holds the 128 KB bricks the
    /// stroke made. Undoing such a stroke therefore grows the history rather
    /// than moving it, and nothing was there to notice. See [`History::trim`]
    /// for which end it evicts from and why that end is safe.
    fn apply(
        &mut self,
        entry: Entry,
        doc: &mut Document,
        keep: fn(&mut Self, Entry),
    ) -> UndoOutcome {
        self.bytes -= entry.stroke_bytes;
        self.reclaim_bytes -= entry.reclaim_bytes;
        // Read off the entry being applied and not off its inverse: the
        // inverse's changes are in the opposite order, so its first node is
        // this entry's LAST one, which is not what "the body undo touched"
        // means to anything asking.
        let touched = entry.first_node().expect("an entry always holds at least one change");
        let closed = entry.opened.rows();
        let mut inverse = entry.apply(doc);
        inverse.serial = self.next_serial();
        self.bytes += inverse.stroke_bytes;
        self.reclaim_bytes += inverse.reclaim_bytes;
        let opened = inverse.opened.rows();
        keep(self, inverse);
        self.trim();
        UndoOutcome::Applied(Applied { touched, opened, closed })
    }

    /// What it holds, to undo and to redo, at `factor` times its size: called
    /// by [`Document::rescale`], and by nothing else. What is held is kept on
    /// the document's lattice, as the bodies in it are.
    pub(crate) fn rescale(&mut self, factor: f32) {
        for entry in self.undo.iter_mut().chain(&mut self.redo) {
            for change in &mut entry.changes {
                change.rescale(factor);
            }
        }
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.bytes = 0;
        self.reclaim_bytes = 0;
        self.dropped = 0;
        self.dropped_bodies = 0;
        self.times_cleared += 1;
        self.count(true);
    }

    pub fn stats(&self) -> HistoryStats {
        HistoryStats {
            undo_entries: self.undo.len(),
            redo_entries: self.redo.len(),
            bytes: self.bytes,
            budget_bytes: self.budget,
            reclaim_bytes: self.reclaim_bytes,
            reclaim_budget_bytes: self.reclaim_budget,
            dropped: self.dropped,
            dropped_bodies: self.dropped_bodies,
        }
    }
}

/// By its counters rather than its contents: an entry holds volumes, which do
/// not implement `Debug` and which nobody wants printed anyway.
impl std::fmt::Debug for History {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.stats().fmt(f)
    }
}

impl Default for History {
    fn default() -> Self {
        Self::new(DEFAULT_HISTORY_BUDGET)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mask::MaskBrick;
    use crate::paint::field::PaintBrick;
    use crate::volume::Volume;
    use crate::{Brush, BrushDirection, BrushKind, BrushScratch, Stamp};
    use glam::Vec3;
    use std::collections::HashSet;

    /// A brick no encoder can shrink, for the budget and eviction fixtures.
    ///
    /// **Not `dense_filled`.** A brick of one repeated value packs to a few
    /// dozen bytes, so a fixture built from those puts nothing against the budget
    /// and the eviction it is checking never happens -- the test passes by
    /// proving history is empty. Every voxel different is the worst case the
    /// `Whole` form exists for, which is also the weight these budgets were
    /// written against: 131,112 bytes an entry.
    fn incompressible_brick() -> Brick {
        let mut brick = Brick::dense_filled(0.0);
        for (index, slot) in brick.make_dense().iter_mut().enumerate() {
            *slot = f32::from_bits(0x3f00_0000 | (index as u32 & 0xffff));
        }
        brick
    }

    fn sculpted() -> (Document, Brush, BrushScratch) {
        let mut doc = Document::new(1.0);
        doc.active_volume_mut().seed_sphere(Vec3::ZERO, 24.0);
        let brush = Brush { kind: BrushKind::Draw, radius: 8.0, strength: 0.4, ..Brush::default() };
        (doc, brush, BrushScratch::new())
    }

    /// An entry of what a body is made of, or of which there are, counts for
    /// both when it is pushed, undone and redone; one of a row's settings
    /// alone counts for the history and not for the content.
    #[test]
    fn a_rows_settings_are_no_change_of_the_content() {
        let (mut doc, brush, mut scratch) = sculpted();
        let mut history = History::new(1 << 20);
        let body = doc.active();
        let top = Vec3::new(0.0, 0.0, 24.0);
        let of_content = [
            stroke(&mut doc, &brush, &mut scratch, top),
            mask_stroke(&mut doc, &brush, top, crate::MaskOp::Raise),
            Entry::new(vec![Change::Layers {
                body,
                state: Box::new(doc.active_volume().layer_state()),
            }]),
        ];
        let of_a_row = [
            Change::Boolean { id: body, state: doc.bool_state(body) },
            Change::Outline { before: doc.outline(), after: doc.outline() },
        ]
        .map(|change| Entry::new(vec![change]));
        let all = of_content.into_iter().map(|entry| (entry, 1));
        for (entry, counts) in all.chain(of_a_row.into_iter().map(|entry| (entry, 0))) {
            let what = format!("{:?}", entry.changes.first().map(std::mem::discriminant));
            let mut at = (history.revision(), history.content_revision());
            let mut went_on = |history: &History, did: &str| {
                let now = (history.revision(), history.content_revision());
                assert_eq!(now, (at.0 + 1, at.1 + counts), "{what} {did}");
                at = now;
            };
            history.push(entry);
            went_on(&history, "pushed");
            undo(&mut history, &mut doc);
            went_on(&history, "undone");
            redo(&mut history, &mut doc);
            went_on(&history, "redone");
        }
        let before = history.content_revision();
        history.clear();
        assert_ne!(history.content_revision(), before, "a history cleared is another document's");
    }

    /// One MASK stroke on the active body, as one entry.
    fn mask_stroke(doc: &mut Document, brush: &Brush, at: Vec3, op: crate::MaskOp) -> Entry {
        let body = doc.active();
        let volume = doc.volume_mut(body).expect("a body to mask");
        volume.begin_stroke();
        let normal = volume.gradient_world(at);
        crate::testing::mask_dab(volume, brush, &Stamp::new(at, normal, BrushDirection::Add), op);
        Entry::stroke(body, volume.end_stroke().expect("the stroke changed something"))
    }

    /// One stroke on the active body, as one entry.
    fn stroke(doc: &mut Document, brush: &Brush, scratch: &mut BrushScratch, at: Vec3) -> Entry {
        let body = doc.active();
        stroke_on(doc, body, brush, scratch, at)
    }

    fn stroke_on(
        doc: &mut Document,
        body: NodeId,
        brush: &Brush,
        scratch: &mut BrushScratch,
        at: Vec3,
    ) -> Entry {
        let volume = doc.volume_mut(body).expect("a body to stroke");
        volume.begin_stroke();
        let normal = volume.gradient_world(at);
        brush.apply(volume, &Stamp::new(at, normal, BrushDirection::Add), scratch);
        Entry::stroke(body, volume.end_stroke().expect("the stroke changed something"))
    }

    fn undo(history: &mut History, doc: &mut Document) -> UndoOutcome {
        history.undo(doc)
    }

    fn redo(history: &mut History, doc: &mut Document) -> UndoOutcome {
        history.redo(doc)
    }

    fn applied(outcome: UndoOutcome) -> NodeId {
        match outcome {
            UndoOutcome::Applied(step) => step.touched,
            other => panic!("expected the entry to apply, got {other:?}"),
        }
    }

    /// A body big enough that its resident bytes cannot be confused with the
    /// few dozen a node record costs.
    fn heavy(voxel_size: f32) -> Volume {
        let mut volume = Volume::new(voxel_size);
        volume.seed_sphere(Vec3::ZERO, 16.0);
        volume
    }

    /// Everything about a document that undo is supposed to restore, in a form
    /// a failing assertion can print.
    ///
    /// The field is compared by its brick census plus probes rather than voxel
    /// by voxel: a census that matches with different voxels is possible in
    /// principle, and the probes are what make it not worth arranging.
    fn fingerprint(doc: &Document) -> Vec<String> {
        const PROBES: [Vec3; 4] = [
            Vec3::ZERO,
            Vec3::new(16.0, 0.0, 0.0),
            Vec3::new(0.0, 16.0, 0.0),
            Vec3::new(0.0, 0.0, 16.0),
        ];
        doc.nodes()
            .iter()
            .map(|node| {
                let field = match node.volume() {
                    Some(volume) => {
                        let stats = volume.stats();
                        let probes: Vec<String> = PROBES
                            .iter()
                            .map(|probe| format!("{:.6}", volume.sample_world(*probe)))
                            .collect();
                        format!(
                            "{} bricks ({} dense, {} uniform) {}",
                            volume.brick_count(),
                            stats.dense_bricks,
                            stats.uniform_bricks,
                            probes.join(" ")
                        )
                    }
                    None => "folder".to_string(),
                };
                format!(
                    "{:?} {:?} depth {} visible {} :: {field}",
                    node.id,
                    node.name,
                    node.depth(),
                    node.visible
                )
            })
            .collect()
    }

    #[test]
    fn undo_restores_the_field_exactly() {
        let (mut doc, brush, mut scratch) = sculpted();
        let probe = Vec3::new(24.0, 0.0, 0.0);
        let before = doc.active_volume().sample_world(probe);

        let mut history = History::default();
        let entry = stroke(&mut doc, &brush, &mut scratch, probe);
        history.push(entry);
        assert_ne!(
            doc.active_volume().sample_world(probe),
            before,
            "the stroke should have changed the field"
        );

        applied(undo(&mut history, &mut doc));
        assert_eq!(
            doc.active_volume().sample_world(probe),
            before,
            "undo did not restore the value"
        );
    }

    #[test]
    fn redo_puts_it_back() {
        let (mut doc, brush, mut scratch) = sculpted();
        let probe = Vec3::new(24.0, 0.0, 0.0);

        let mut history = History::default();
        let entry = stroke(&mut doc, &brush, &mut scratch, probe);
        history.push(entry);
        let sculpted_value = doc.active_volume().sample_world(probe);

        applied(undo(&mut history, &mut doc));
        applied(redo(&mut history, &mut doc));
        assert_eq!(
            doc.active_volume().sample_world(probe),
            sculpted_value,
            "redo did not restore the stroke"
        );
    }

    #[test]
    fn undo_marks_the_restored_bricks_dirty() {
        // Restoring the field without scheduling a remesh would leave the old
        // triangles on screen, which looks exactly like undo not working.
        let (mut doc, brush, mut scratch) = sculpted();
        let mut history = History::default();
        let entry = stroke(&mut doc, &brush, &mut scratch, Vec3::new(24.0, 0.0, 0.0));
        history.push(entry);

        let mut dirty = Vec::new();
        doc.take_dirty(&mut dirty);
        applied(undo(&mut history, &mut doc));
        doc.take_dirty(&mut dirty);
        assert!(!dirty.is_empty(), "undo scheduled no remesh");
    }

    #[test]
    fn many_strokes_undo_in_reverse_order() {
        let (mut doc, brush, mut scratch) = sculpted();
        let mut history = History::default();

        let probes =
            [Vec3::new(24.0, 0.0, 0.0), Vec3::new(0.0, 24.0, 0.0), Vec3::new(0.0, 0.0, 24.0)];
        let mut checkpoints = vec![probes.map(|p| doc.active_volume().sample_world(p))];
        for probe in probes {
            let entry = stroke(&mut doc, &brush, &mut scratch, probe);
            history.push(entry);
            checkpoints.push(probes.map(|p| doc.active_volume().sample_world(p)));
        }

        for step in (0..probes.len()).rev() {
            applied(undo(&mut history, &mut doc));
            let now = probes.map(|p| doc.active_volume().sample_world(p));
            assert_eq!(now, checkpoints[step], "state after undoing to step {step} is wrong");
        }
        assert!(!history.can_undo());
        assert_eq!(undo(&mut history, &mut doc), UndoOutcome::Nothing);
    }

    #[test]
    fn a_new_stroke_discards_the_redo_stack() {
        let (mut doc, brush, mut scratch) = sculpted();
        let mut history = History::default();
        let entry = stroke(&mut doc, &brush, &mut scratch, Vec3::new(24.0, 0.0, 0.0));
        history.push(entry);
        applied(undo(&mut history, &mut doc));
        assert!(history.can_redo());

        let entry = stroke(&mut doc, &brush, &mut scratch, Vec3::new(0.0, 24.0, 0.0));
        history.push(entry);
        assert!(!history.can_redo(), "a new stroke must invalidate redo");
        assert_eq!(history.stats().undo_entries, 1, "the discarded entry left one behind");
    }

    #[test]
    fn a_stroke_that_changes_nothing_records_no_entry() {
        // Clicking on empty space must not fill history with blanks.
        let mut doc = Document::new(1.0);
        doc.active_volume_mut().seed_sphere(Vec3::ZERO, 24.0);
        doc.active_volume_mut().begin_stroke();
        assert!(doc.active_volume_mut().end_stroke().is_none());
    }

    #[test]
    fn touching_a_brick_repeatedly_snapshots_it_once() {
        let (mut doc, brush, mut scratch) = sculpted();
        let at = Vec3::new(24.0, 0.0, 0.0);
        let volume = doc.active_volume_mut();
        let normal = volume.gradient_world(at);

        volume.begin_stroke();
        brush.apply(volume, &Stamp::new(at, normal, BrushDirection::Add), &mut scratch);
        let after_one = volume.end_stroke().expect("changed something").len();

        volume.begin_stroke();
        for _ in 0..20 {
            brush.apply(volume, &Stamp::new(at, normal, BrushDirection::Add), &mut scratch);
        }
        let after_twenty = volume.end_stroke().expect("changed something").len();

        assert_eq!(
            after_one, after_twenty,
            "twenty stamps on the same spot should snapshot the same bricks once each"
        );
    }

    #[test]
    fn the_budget_drops_the_oldest_entries() {
        let (mut doc, brush, mut scratch) = sculpted();
        // A budget far below one entry, so every push but the last is dropped.
        let mut history = History::new(1);
        for probe in
            [Vec3::new(24.0, 0.0, 0.0), Vec3::new(0.0, 24.0, 0.0), Vec3::new(0.0, 0.0, 24.0)]
        {
            let entry = stroke(&mut doc, &brush, &mut scratch, probe);
            history.push(entry);
        }

        let stats = history.stats();
        assert_eq!(stats.undo_entries, 1, "only the newest entry should survive");
        assert_eq!(stats.dropped, 2);
        assert_eq!(stats.dropped_bodies, 0, "no body was deleted, so none was lost");
        // The most recent action stays undoable even though it is over budget.
        assert!(history.can_undo());
    }

    /// A stroke past the budget by itself is undone after what came after it,
    /// small entries that the budget holds, and is dropped when they pass it
    /// (issue 607).
    #[test]
    fn a_stroke_past_the_budget_outlives_the_small_entries_after_it() {
        // Three bricks are past it, and one is not.
        const BUDGET: usize = 300 * 1024;
        let mut doc = Document::new(1.0);
        let body = doc.active();
        let changed = |doc: &mut Document, bricks: std::ops::Range<i32>| {
            let coords = bricks.map(|x| BrickCoord::new(x, 0, 0));
            let volume = doc.volume_mut(body).expect("the starting body");
            let prior = coords.map(|coord| {
                volume.insert_brick(coord, Brick::Uniform(0.5));
                (coord, Some(Stored::of(&incompressible_brick())))
            });
            Entry::stroke(body, StrokeEdit::from_bricks(prior.collect()))
        };
        let mut history = History::new(BUDGET);
        let large = changed(&mut doc, 0..3);
        let weighs = large.stroke_bytes;
        assert!(weighs > BUDGET);
        history.push(large);
        for small in 3..5 {
            history.push(changed(&mut doc, small..small + 1));
            assert_eq!(history.stats().dropped, 0, "after small entry {small}");
        }
        assert!(history.stats().bytes <= BUDGET + weighs);
        for _ in 0..3 {
            applied(undo(&mut history, &mut doc));
        }
        let volume = doc.volume(body).expect("the starting body");
        for x in 0..5 {
            let brick = volume.brick(BrickCoord::new(x, 0, 0)).expect("a brick");
            assert!(matches!(brick, Brick::Dense(_)), "brick {x} is not what it was");
        }
        for _ in 0..3 {
            applied(redo(&mut history, &mut doc));
        }

        // A third small one passes the budget, and the oldest go, the large
        // one first, until the rest are inside it.
        history.push(changed(&mut doc, 5..6));
        assert_eq!(history.stats().dropped, 2);
        assert!(history.stats().bytes <= BUDGET);
        // A large one leaves those that the budget holds without it.
        history.push(changed(&mut doc, 6..9));
        assert_eq!(history.stats().dropped, 2);
        assert!(history.stats().bytes <= BUDGET + weighs);
    }

    /// **A long undo run must not grow history without bound.**
    ///
    /// A stroke that CREATES bricks records `None` for each of them -- 32 bytes
    /// -- and its inverse holds the bricks it made, at 128 KB apiece. So undoing
    /// one grows the history rather than moving it, and until `trim` learned to
    /// pop the redo stack nothing ever reclaimed that: two hundred such strokes
    /// undone is about a gigabyte no budget could see. A draw into empty space
    /// has always had this shape; a mask stroke over previously-unmasked bricks
    /// makes it the ordinary one.
    ///
    /// Constructed rather than sculpted, because the SHAPE of the entry is the
    /// whole point: a brush that happened to pass over an existing brick would
    /// record its 128 KB on the way in and prove nothing.
    #[test]
    fn undoing_a_run_of_brick_creating_strokes_stays_inside_the_budget() {
        const STROKES: usize = 40;
        const BUDGET: usize = 512 * 1024;

        let mut doc = Document::new(1.0);
        let body = doc.active();
        let mut history = History::new(BUDGET);
        for index in 0..STROKES {
            let coord = BrickCoord::new(index as i32, 0, 0);
            let volume = doc.volume_mut(body).expect("the starting body");
            volume.insert_brick(coord, incompressible_brick());
            history.push(Entry::stroke(body, StrokeEdit::from_bricks(vec![(coord, None)])));
        }
        assert_eq!(history.stats().undo_entries, STROKES, "a push evicted something");
        assert!(
            history.stats().bytes <= BUDGET,
            "the pushes alone are {} bytes, so the fixture proves nothing",
            history.stats().bytes
        );

        for _ in 0..STROKES {
            undo(&mut history, &mut doc);
        }

        let stats = history.stats();
        assert!(
            stats.bytes <= BUDGET || stats.undo_entries + stats.redo_entries == 1,
            "{} entries holding {} bytes against a {BUDGET} byte budget",
            stats.undo_entries + stats.redo_entries,
            stats.bytes
        );
        assert!(stats.dropped > 0, "nothing was evicted, so the budget was never reached");
        assert!(history.can_redo(), "the redo nearest the user was evicted");
    }

    /// The end of the redo stack that gets evicted is the one furthest from the
    /// user, so what survives a run of undos is the redo they would press next.
    ///
    /// Getting this backwards would be worse than not evicting at all: pressing
    /// redo would replay a gesture from the middle of the run and skip the one
    /// the user was standing on.
    #[test]
    fn eviction_takes_the_far_end_of_the_redo_stack_and_leaves_the_near_one() {
        // Three brick-creating entries, and a budget that holds their `None`
        // priors easily and two of their 128 KB inverses not at all.
        const BUDGET: usize = 200 * 1024;

        let mut doc = Document::new(1.0);
        let body = doc.active();
        let coords = [BrickCoord::new(0, 0, 0), BrickCoord::new(1, 0, 0), BrickCoord::new(2, 0, 0)];
        let mut history = History::new(BUDGET);
        for coord in coords {
            let volume = doc.volume_mut(body).expect("the starting body");
            volume.insert_brick(coord, incompressible_brick());
            history.push(Entry::stroke(body, StrokeEdit::from_bricks(vec![(coord, None)])));
        }
        assert_eq!(history.stats().undo_entries, 3, "a push evicted something");

        for _ in 0..coords.len() {
            applied(undo(&mut history, &mut doc));
        }
        let volume = doc.volume(body).expect("the starting body");
        for coord in coords {
            assert!(volume.brick(coord).is_none(), "undo left {coord:?} behind");
        }

        let stats = history.stats();
        assert_eq!(stats.redo_entries, 1, "the squeeze kept the wrong number of redos");
        assert_eq!(stats.dropped, 2);

        applied(redo(&mut history, &mut doc));
        let volume = doc.volume(body).expect("the starting body");
        assert!(
            volume.brick(coords[0]).is_some(),
            "the surviving redo was not the one nearest the user"
        );
        assert!(volume.brick(coords[1]).is_none(), "a later gesture was replayed out of order");
        assert!(volume.brick(coords[2]).is_none());
        assert!(!history.can_redo(), "only one redo should have survived");
    }

    /// **A single undo must never eat the redo it just created.** The gesture
    /// the user is standing on is undoable and redoable at both ends of the
    /// cursor, and no budget is worth taking either away silently.
    ///
    /// The shape that used to break it: history near the ceiling, holding one
    /// small older entry and one brick-creating stroke. Undoing the stroke
    /// hands back the 128 KB bricks it made, which puts the total over -- and
    /// with only one undo entry left to protect, `trim` reached for the redo
    /// stack and took the one entry on it. Ctrl+Y then did nothing, while the
    /// smaller, older undo entry it could have dropped instead was kept.
    ///
    /// The two tests above cannot see this: both leave a run of several redos,
    /// so the last-one rule never comes up.
    #[test]
    fn one_undo_of_an_over_budget_stroke_still_leaves_something_to_redo() {
        // Well under one 128 KB inverse, so the undo is guaranteed to go over.
        const BUDGET: usize = 100 * 1024;

        let mut doc = Document::new(1.0);
        let body = doc.active();
        let older = BrickCoord::new(0, 0, 0);
        let newest = BrickCoord::new(1, 0, 0);
        let mut history = History::new(BUDGET);
        for coord in [older, newest] {
            let volume = doc.volume_mut(body).expect("the starting body");
            volume.insert_brick(coord, incompressible_brick());
            history.push(Entry::stroke(body, StrokeEdit::from_bricks(vec![(coord, None)])));
        }
        assert_eq!(history.stats().undo_entries, 2, "a push evicted something");

        applied(undo(&mut history, &mut doc));

        assert!(
            history.can_redo(),
            "the only redo was evicted by the undo that made it: {:?}",
            history.stats()
        );
        // And it is the right one: redoing puts back exactly the brick the undo
        // took away, rather than replaying something out of order.
        applied(redo(&mut history, &mut doc));
        let volume = doc.volume(body).expect("the starting body");
        assert!(volume.brick(newest).is_some(), "the redo did not put the stroke back");
    }

    #[test]
    fn the_byte_count_returns_to_zero_when_cleared() {
        let (mut doc, brush, mut scratch) = sculpted();
        let mut history = History::default();
        let entry = stroke(&mut doc, &brush, &mut scratch, Vec3::new(24.0, 0.0, 0.0));
        history.push(entry);
        assert!(history.stats().bytes > 0);
        history.clear();
        assert_eq!(history.stats().bytes, 0);
        assert_eq!(history.stats().reclaim_bytes, 0);
    }

    // ------------------------------------------------- compound entries

    /// The ordering rule, in the shape that panics when it is wrong: undoing
    /// has to restore the bricks BEFORE it removes the body they belong to. In
    /// the recorded order it removes the body first and the brick change then
    /// names a body that is not there.
    #[test]
    fn an_add_then_edit_unwinds_in_the_opposite_order() {
        let (mut doc, brush, mut scratch) = sculpted();
        let id = doc.add_body("Body 2", heavy(1.0));
        let at = doc.index_of(id).expect("the body that was just added");
        let edit = match stroke_on(&mut doc, id, &brush, &mut scratch, Vec3::new(16.0, 0.0, 0.0))
            .changes
            .pop()
        {
            Some(Change::Bricks { edit, .. }) => edit,
            _ => panic!("a stroke is one brick change"),
        };

        let mut history = History::default();
        // Recorded in the order the gesture performed them.
        history.push(Entry::new(vec![
            Change::NodeAdded { at, id },
            Change::Bricks { body: id, edit },
        ]));

        applied(undo(&mut history, &mut doc));
        assert_eq!(doc.body_count(), 1, "the added body should be gone again");
        assert!(doc.volume(id).is_none());
    }

    /// The mirror: redo replays the gesture in its ORIGINAL order, so the body
    /// comes back before the edit lands on it, and the field afterwards is the
    /// one the stroke left.
    #[test]
    fn redoing_an_add_then_edit_replays_them_in_the_original_order() {
        let (mut doc, brush, mut scratch) = sculpted();
        let id = doc.add_body("Body 2", heavy(1.0));
        let at = doc.index_of(id).expect("the body that was just added");
        let probe = Vec3::new(16.0, 0.0, 0.0);
        let edit = match stroke_on(&mut doc, id, &brush, &mut scratch, probe).changes.pop() {
            Some(Change::Bricks { edit, .. }) => edit,
            _ => panic!("a stroke is one brick change"),
        };
        let sculpted_value = doc.volume(id).expect("the new body").sample_world(probe);

        let mut history = History::default();
        history.push(Entry::new(vec![
            Change::NodeAdded { at, id },
            Change::Bricks { body: id, edit },
        ]));

        applied(undo(&mut history, &mut doc));
        applied(redo(&mut history, &mut doc));

        let volume = doc.volume(id).expect("redo should have put the body back");
        assert_eq!(volume.sample_world(probe), sculpted_value, "redo lost the edit on the body");
        assert_eq!(doc.index_of(id), Some(at), "the body came back in a different place");
    }

    /// The split shape -- one body out, two in, one gesture -- which is the
    /// smallest entry that a two-change pair cannot stand in for: it is the
    /// only one where applying in the wrong order removes a node whose index
    /// another change in the same entry still depends on.
    #[test]
    fn undoing_and_redoing_a_split_shaped_entry_returns_the_identical_document() {
        let mut doc = Document::new(1.0);
        doc.active_volume_mut().seed_sphere(Vec3::ZERO, 24.0);
        let original = doc.add_body("Original", heavy(1.0));
        let before = fingerprint(&doc);
        let active = doc.active();

        // The split itself: the body leaves the document into the entry, and
        // its two halves are added in its place.
        let at = doc.index_of(original).expect("the body being split");
        let node = doc.remove(at);
        let first = doc.add_body("Part 1", heavy(1.0));
        let second = doc.add_body("Part 2", heavy(1.0));
        let entry = Entry::new(vec![
            Change::NodeRemoved { at, node: Box::new(node) },
            Change::NodeAdded { at: doc.index_of(first).expect("part 1"), id: first },
            Change::NodeAdded { at: doc.index_of(second).expect("part 2"), id: second },
        ]);
        let after_split = fingerprint(&doc);

        let mut history = History::default();
        history.push(entry);

        applied(undo(&mut history, &mut doc));
        assert_eq!(fingerprint(&doc), before, "undoing the split did not restore the document");
        assert_eq!(doc.active(), active, "undo moved the selection");

        applied(redo(&mut history, &mut doc));
        assert_eq!(fingerprint(&doc), after_split, "redoing the split did not replay it");

        applied(undo(&mut history, &mut doc));
        assert_eq!(fingerprint(&doc), before, "the second round trip drifted");
    }

    /// The invariant that makes a liveness check unnecessary: a removal always
    /// sits above every brick edit to the body it removed, so the delete stays
    /// applicable however much is pushed on top of it.
    #[test]
    fn a_body_delete_is_still_undoable_after_a_later_stroke() {
        let (mut doc, brush, mut scratch) = sculpted();
        let doomed = doc.add_body("Body 2", heavy(1.0));
        let probe = Vec3::new(24.0, 0.0, 0.0);
        let before = fingerprint(&doc);

        let at = doc.index_of(doomed).expect("the body being deleted");
        let node = doc.remove(at);
        let mut history = History::default();
        history.push(Entry::new(vec![Change::NodeRemoved { at, node: Box::new(node) }]));

        // A later stroke on a different body, which must not make the delete
        // unreachable.
        let entry = stroke(&mut doc, &brush, &mut scratch, probe);
        history.push(entry);

        applied(undo(&mut history, &mut doc));
        applied(undo(&mut history, &mut doc));
        assert_eq!(fingerprint(&doc), before, "the delete did not come back whole");
    }

    /// A body moved into an entry comes back with everything marked, because
    /// [`crate::Volume::drain_dirty`] drains: without the marking in
    /// [`Document::insert`] the document is right, every assertion here passes,
    /// and the viewport never draws the body again.
    ///
    /// **The drain before the delete is the whole fixture.** Written without
    /// it, the body still carried the dirty set its seeding left behind --
    /// nothing had ever taken it, because a body outside the document is not
    /// walked -- so it came back dirty whatever `insert` did, and the test went
    /// green with the marking deleted. Measured, not reasoned.
    #[test]
    fn undoing_a_delete_marks_every_brick_of_the_restored_body() {
        let mut doc = Document::new(1.0);
        doc.active_volume_mut().seed_sphere(Vec3::ZERO, 24.0);
        let doomed = doc.add_body("Body 2", heavy(1.0));
        let bricks = doc.volume(doomed).expect("the new body").brick_count();
        assert!(bricks > 0, "the fixture must have bricks or this asserts nothing");

        let mut dirty = Vec::new();
        doc.take_dirty(&mut dirty);
        assert!(
            doc.volume(doomed).expect("the new body").dirty_count() == 0,
            "the body has to go into the entry with nothing marked, or this proves nothing"
        );

        let at = doc.index_of(doomed).expect("the body being deleted");
        let node = doc.remove(at);
        let mut history = History::default();
        history.push(Entry::new(vec![Change::NodeRemoved { at, node: Box::new(node) }]));

        applied(undo(&mut history, &mut doc));
        doc.take_dirty(&mut dirty);

        let restored = dirty.iter().filter(|(body, _)| *body == doomed).count();
        assert!(
            restored >= bricks,
            "the restored body scheduled {restored} bricks for remesh, not its {bricks}"
        );
    }

    // --------------------------------------------------- the two counters

    /// `Brick::heap_bytes` knows nothing about whole volumes, so summing it
    /// over an entry that holds one counts a deleted dragon as roughly zero.
    #[test]
    fn a_removed_body_reports_its_resident_bytes_and_not_roughly_nothing() {
        let mut doc = Document::new(1.0);
        doc.active_volume_mut().seed_sphere(Vec3::ZERO, 24.0);
        let doomed = doc.add_body("Body 2", heavy(1.0));
        let resident = doc.volume(doomed).expect("the new body").stats().resident_bytes;
        assert!(resident > 64 * 1024, "the fixture must be big enough to notice");

        let at = doc.index_of(doomed).expect("the body being deleted");
        let node = doc.remove(at);
        let entry = Entry::new(vec![Change::NodeRemoved { at, node: Box::new(node) }]);

        assert!(
            entry.reclaim_bytes() >= resident,
            "the entry reports {} bytes for a {resident} byte body",
            entry.reclaim_bytes()
        );
        assert_eq!(entry.stroke_bytes(), 0, "a deleted body is not a stroke");
    }

    /// The reason there are two counters and not one: a number that answers
    /// "how much history am I holding" cannot also answer "what would this
    /// operation cost to keep", and a whole volume charged to the stroke budget
    /// evicts every stroke behind it on the spot.
    #[test]
    fn a_deleted_body_is_charged_to_the_reclaim_allowance_and_not_the_stroke_budget() {
        let (mut doc, brush, mut scratch) = sculpted();
        let doomed = doc.add_body("Body 2", heavy(1.0));
        let at = doc.index_of(doomed).expect("the body being deleted");
        let node = doc.remove(at);
        let resident = node.volume().expect("a body").stats().resident_bytes;

        let mut history = History::default();
        history.push(Entry::new(vec![Change::NodeRemoved { at, node: Box::new(node) }]));
        let after_delete = history.stats();
        assert_eq!(after_delete.bytes, 0, "a deleted body was charged to the stroke budget");
        assert!(
            after_delete.reclaim_bytes >= resident,
            "a {resident} byte body counted as {} against the allowance",
            after_delete.reclaim_bytes
        );

        // And the other direction: a stroke moves one counter and not both.
        let entry = stroke(&mut doc, &brush, &mut scratch, Vec3::new(24.0, 0.0, 0.0));
        let stroke_bytes = entry.stroke_bytes();
        assert!(stroke_bytes > 0, "the fixture stroke must cost something");
        history.push(entry);

        let stats = history.stats();
        assert_eq!(stats.bytes, stroke_bytes, "the stroke budget counts strokes and only strokes");
        assert_eq!(
            stats.reclaim_bytes, after_delete.reclaim_bytes,
            "a stroke moved the reclaim allowance"
        );
        assert_eq!(stats.dropped_bodies, 0, "nothing should have been evicted yet");
    }

    /// Two 300 MB folder deletes each pass a 512 MB prompt on their own and
    /// then evict each other, so the eviction has to be countable on its own --
    /// a dropped stroke costs a redo, a dropped body costs the body.
    #[test]
    fn an_eviction_that_drops_a_deleted_body_is_counted_apart_from_a_dropped_stroke() {
        let (mut doc, brush, mut scratch) = sculpted();
        let doomed = doc.add_body("Body 2", heavy(1.0));
        let at = doc.index_of(doomed).expect("the body being deleted");
        let node = doc.remove(at);

        // A generous stroke budget and an allowance of one byte: only the
        // reclaim side is over, and it still has to evict.
        let mut history = History::with_budgets(DEFAULT_HISTORY_BUDGET, 1);
        history.push(Entry::new(vec![Change::NodeRemoved { at, node: Box::new(node) }]));
        assert_eq!(history.stats().dropped_bodies, 0, "the only entry is kept over budget");

        let entry = stroke(&mut doc, &brush, &mut scratch, Vec3::new(24.0, 0.0, 0.0));
        history.push(entry);

        let stats = history.stats();
        assert_eq!(stats.undo_entries, 1, "the delete should have been evicted");
        assert_eq!(stats.dropped, 1);
        assert_eq!(stats.dropped_bodies, 1, "nothing said the body was unrecoverable");
        assert_eq!(stats.reclaim_bytes, 0, "the evicted body is still being counted");
    }

    // ------------------------------------------------- what is hidden

    /// A change to a body that is hidden, by its own eye and by two folders over
    /// it, is undone with all three opened, and nothing else's; the redo makes
    /// the change and closes them, and the undo after it opens them again.
    #[test]
    fn a_change_to_a_hidden_body_is_undone_in_view_and_redone_as_it_was() {
        let (mut doc, brush, mut scratch) = sculpted();
        let hidden = doc.add_body("Body 2", heavy(1.0));
        let beside = doc.add_body("Body 3", heavy(1.0));
        let (inner, _) = doc.group(hidden, "Inner").expect("a folder");
        let (outer, _) = doc.group(inner, "Outer").expect("a folder");
        let probe = Vec3::new(16.0, 0.0, 0.0);
        let mut history = History::default();
        let at = |doc: &Document| doc.volume(hidden).expect("the body").sample_world(probe);
        let before = at(&doc);
        history.push(stroke_on(&mut doc, hidden, &brush, &mut scratch, probe));
        let after = at(&doc);
        assert_ne!(before, after, "the fixture's stroke did nothing");
        doc.set_eyes(&[hidden, inner, outer, beside], false);
        let was = doc.outline();

        for _ in 0..2 {
            let UndoOutcome::Applied(step) = history.undo(&mut doc) else {
                panic!("nothing was undone");
            };
            assert_eq!(step.opened, [hidden, inner, outer]);
            assert_eq!((at(&doc), step.closed.len()), (before, 0));
            assert!(!doc.node(beside).expect("a body").visible, "another's eye was opened");
            let mut shown = Vec::new();
            doc.saved_visibility(&mut shown);
            assert!(shown[doc.index_of(hidden).expect("the body")], "it is not in view");

            let UndoOutcome::Applied(step) = history.redo(&mut doc) else {
                panic!("nothing was redone");
            };
            assert_eq!((step.opened.len(), &step.closed[..]), (0, &[hidden, inner, outer][..]));
            assert_eq!((at(&doc), doc.outline()), (after, was.clone()));
        }
    }

    /// A body deleted while it was hidden comes back with its eye closed, as a
    /// person left it.
    #[test]
    fn a_body_that_was_hidden_when_it_was_deleted_comes_back_hidden() {
        let mut doc = Document::new(1.0);
        doc.active_volume_mut().seed_sphere(Vec3::ZERO, 24.0);
        let doomed = doc.add_body("Body 2", heavy(1.0));
        let mut meta = doc.meta(doomed).expect("the second body");
        meta.visible = false;
        doc.set_meta(&meta);

        let at = doc.index_of(doomed).expect("the body being deleted");
        let node = doc.remove(at);
        let mut history = History::default();
        history.push(Entry::new(vec![Change::NodeRemoved { at, node: Box::new(node) }]));

        assert_eq!(applied(undo(&mut history, &mut doc)), doomed);
        assert!(doc.volume(doomed).is_some(), "the hidden body never came back");
        assert!(!doc.node(doomed).expect("the restored body").visible, "its eye was rewritten");
    }

    /// Undoing a hide is that and no more: it opens the eye by being undone, and
    /// says of none that it was opened for something else.
    #[test]
    fn undoing_a_hide_opens_the_eye_and_nothing_besides() {
        let mut doc = Document::new(1.0);
        doc.active_volume_mut().seed_sphere(Vec3::ZERO, 24.0);
        let other = doc.add_body("Body 2", heavy(1.0));

        let before = doc.meta(other).expect("the second body");
        let outline_before = doc.outline();
        doc.set_meta(&NodeMeta { visible: false, ..before.clone() });

        let mut history = History::default();
        history.push(Entry::new(vec![Change::Outline {
            before: outline_before,
            after: doc.outline(),
        }]));

        let step = Applied { touched: other, opened: Vec::new(), closed: Vec::new() };
        assert_eq!(history.undo(&mut doc), UndoOutcome::Applied(step));
        assert!(doc.node(other).expect("the second body").visible, "the eye was not put back");
    }

    // --- the mask half of an entry -------------------------------------------

    /// An entry weighs, **to the byte**, what it holds: a row for each brick,
    /// and the brick as it is kept. The budget is charged that, and not the
    /// live brick's voxels.
    #[test]
    fn an_entry_is_charged_the_bytes_it_holds() {
        const ROW: usize = 40;
        let mut coords = (0..).map(|at| BrickCoord::new(at, 0, 0));
        let mut at = || coords.next().expect("there are enough");
        // A ball's bricks, which pack; voxels all different, which do not; a
        // tile; and a brick that was not there.
        let mut ball = Volume::new(1.0);
        ball.seed_sphere(Vec3::ZERO, 20.0);
        let shell = ball.brick(BrickCoord::new(0, 0, 0)).expect("a brick of its surface");
        let field =
            [Some(shell.clone()), Some(incompressible_brick()), Some(Brick::Uniform(3.0)), None];
        let mut patch = MaskBrick::dense_filled(200);
        patch.make_dense()[77] = 5;
        let masks = [Some(patch), Some(MaskBrick::Uniform(9)), None];
        let mut coat = PaintBrick::dense_filled([1, 2, 3, 255]);
        coat.make_dense()[77] = [0; 4];
        let paints = [Some(coat), None];

        let edit = StrokeEdit::from_parts(
            each(field.map(|brick| (at(), brick)), |brick| Stored::of(&brick)),
            loose(masks.map(|brick| (at(), brick))),
            None,
        )
        .with_paints(loose(paints.map(|brick| ((LayerId::default(), at()), brick))));

        assert_eq!(size_of_val(&edit.bricks[0]), ROW);
        assert_eq!(size_of_val(&edit.sides.masks[0]), ROW);
        assert_eq!(size_of_val(&edit.sides.paints[0]), ROW);
        let held = |stored: &Stored| match stored {
            Stored::Uniform(_) => 0,
            Stored::Packed(packed) => packed.len(),
            Stored::Whole(voxels) => size_of_val(&voxels[..]),
        };
        let bricks: usize =
            edit.bricks.iter().filter_map(|(_, brick)| brick.as_ref()).map(held).sum();
        assert!(bricks > 131_072 && bricks < 131_072 + 131_072 / 4, "{bricks} bytes of field");
        // The mask and the paint as they lie, and then packed: three runs
        // each, a length, and one byte or four.
        assert_eq!(edit.bytes(), 9 * ROW + bricks + 32_768 + 131_072);
        let runs = |value: usize| 4 + 3 * (2 + value);
        assert_eq!(edit.packed().bytes(), 9 * ROW + bricks + runs(1) + runs(4));
        // What a merge quotes before it runs is what the entry then costs.
        let quoted: usize = [Some(shell), Some(&incompressible_brick()), None]
            .map(predicted_prior_bytes)
            .iter()
            .sum();
        assert_eq!(quoted, 3 * ROW + bricks);
    }

    /// **A sculpt stroke records ZERO mask bytes**, and that is what the whole
    /// storage decision was made for.
    ///
    /// The mask is read-only for the length of a sculpt stroke, so there is
    /// nothing of it to put back. Had the mask lived inside `Brick`, every
    /// ordinary carve would have snapshotted 32 KB per brick of a mask it never
    /// wrote -- and `record_for_undo` clones the whole brick, so nothing would
    /// have said so.
    #[test]
    fn a_sculpt_stroke_through_a_mask_records_no_mask_bytes() {
        let (mut doc, brush, mut scratch) = sculpted();
        let at = Vec3::new(24.0, 0.0, 0.0);
        let masking = mask_stroke(&mut doc, &brush, at, crate::MaskOp::Raise);
        let mask_bricks = match masking.changes.first() {
            Some(Change::Bricks { edit, .. }) => edit.mask_len(),
            _ => panic!("a mask stroke is one brick change"),
        };
        assert!(mask_bricks > 0, "the fixture recorded no mask at all");

        // Somewhere else on the sphere, so the carve is not refused by the very
        // mask that was just painted.
        let carve = stroke(&mut doc, &brush, &mut scratch, Vec3::new(-24.0, 0.0, 0.0));
        match carve.changes.first() {
            Some(Change::Bricks { edit, .. }) => {
                assert_ne!(edit.len(), 0, "the fixture carved nothing");
                assert_eq!(edit.mask_len(), 0, "a sculpt stroke recorded mask bricks");
            }
            _ => panic!("a sculpt stroke is one brick change"),
        }
    }

    /// Undoing a mask stroke puts the protection back bit for bit, and marks
    /// bricks dirty so the picture follows.
    ///
    /// The second half is the one that would go unnoticed: the mask is baked
    /// into a vertex attribute at mesh time, so an undo that restored the bytes
    /// and marked nothing would leave the old tint on screen over the restored
    /// mask -- a state where the model and the document disagree and nothing
    /// says which is right.
    #[test]
    fn undoing_a_mask_stroke_restores_it_and_marks_bricks_dirty() {
        let (mut doc, brush, _) = sculpted();
        let at = Vec3::new(24.0, 0.0, 0.0);
        let body = doc.active();
        doc.volume_mut(body).expect("a body").take_dirty(&mut Vec::new());

        let before = doc.volume(body).expect("a body").mask_fill();
        let entry = mask_stroke(&mut doc, &brush, at, crate::MaskOp::Raise);
        let after = doc.volume(body).expect("a body").mask_fill();
        assert!(after > before, "the fixture painted nothing: {before} then {after}");

        let sampled: Vec<u8> = (0..40)
            .map(|step| {
                let cell = glam::IVec3::new(24 - step / 4, step % 4, 0);
                doc.volume(body).expect("a body").mask().at(cell)
            })
            .collect();

        doc.volume_mut(body).expect("a body").take_dirty(&mut Vec::new());
        let mut history = History::new(DEFAULT_HISTORY_BUDGET);
        history.push(entry);
        history.undo(&mut doc);

        let mut dirty = Vec::new();
        doc.volume_mut(body).expect("a body").take_dirty(&mut dirty);
        assert!(!dirty.is_empty(), "undoing a mask stroke marked nothing for a remesh");
        assert_eq!(
            doc.volume(body).expect("a body").mask_fill(),
            before,
            "undo did not put the mask back"
        );

        history.redo(&mut doc);
        let again: Vec<u8> = (0..40)
            .map(|step| {
                let cell = glam::IVec3::new(24 - step / 4, step % 4, 0);
                doc.volume(body).expect("a body").mask().at(cell)
            })
            .collect();
        assert_eq!(again, sampled, "redo did not put the mask back bit for bit");
    }

    // --- the whole-mask verbs --------------------------------------------

    /// A body with a real painted mask on it, and the mask's own byte count.
    fn masked() -> (Document, usize) {
        let (mut doc, brush, _) = sculpted();
        let body = doc.active();
        let volume = doc.volume_mut(body).expect("a body to mask");
        for step in 0..6 {
            let at = Vec3::new(24.0, step as f32 * 3.0 - 7.5, 0.0);
            let normal = volume.gradient_world(at);
            crate::testing::mask_dab(
                volume,
                &brush,
                &Stamp::new(at, normal, BrushDirection::Add),
                crate::MaskOp::Raise,
            );
        }
        volume.mask_mut_unrecorded().collapse();
        let bytes = volume.mask().bytes();
        assert!(bytes > 0, "the fixture painted no mask");
        (doc, bytes)
    }

    /// **Clear costs the reclaim allowance and not one byte of the stroke
    /// budget**, because the map it holds was MOVED out of the document rather
    /// than copied out of it. Charging it to the stroke budget would evict
    /// every stroke behind it on a large mask.
    #[test]
    fn clearing_a_mask_charges_the_reclaim_allowance_and_not_the_stroke_budget() {
        let (mut doc, bytes) = masked();
        let body = doc.active();
        let volume = doc.volume_mut(body).expect("a body");
        let cleared = volume.mask().cleared(false);
        let old = volume.replace_mask(cleared);

        let entry = Entry::new(vec![Change::WholeMask { body, mask: Box::new(old) }]);
        assert_eq!(entry.stroke_bytes(), 0, "a moved mask was charged to the stroke budget");
        assert!(
            entry.reclaim_bytes() >= bytes,
            "the reclaim allowance is not counting the {bytes} bytes it is holding"
        );
    }

    /// Clear gives the memory back, and undoing it puts the mask back bit for
    /// bit -- the same field object, not a rebuilt one.
    #[test]
    fn clearing_a_mask_returns_resident_bytes_and_undoing_it_restores_it_bit_for_bit() {
        let (mut doc, _) = masked();
        let body = doc.active();
        let masked_bytes = doc.totals().resident_bytes;

        let sampled: Vec<u8> = (0..64)
            .map(|step| {
                let cell = glam::IVec3::new(24 - step / 8, step % 8 - 4, 0);
                doc.volume(body).expect("a body").mask().at(cell)
            })
            .collect();
        assert!(sampled.iter().any(|value| *value > 0), "the samples miss the mask entirely");

        // What the document weighed before anything was painted: the same
        // volume with an empty mask on it.
        let bare = {
            let volume = doc.volume_mut(body).expect("a body");
            let cleared = volume.mask().cleared(false);
            let old = volume.replace_mask(cleared);
            let bare = doc.totals().resident_bytes;
            let volume = doc.volume_mut(body).expect("a body");
            volume.replace_mask(old);
            bare
        };
        assert!(bare < masked_bytes, "the fixture's mask weighs nothing");

        let volume = doc.volume_mut(body).expect("a body");
        let cleared = volume.mask().cleared(false);
        let old = volume.replace_mask(cleared);
        assert_eq!(
            doc.totals().resident_bytes,
            bare,
            "clearing the mask did not give its bytes back"
        );

        let mut history = History::new(DEFAULT_HISTORY_BUDGET);
        history.push(Entry::new(vec![Change::WholeMask { body, mask: Box::new(old) }]));
        undo(&mut history, &mut doc);

        let restored: Vec<u8> = (0..64)
            .map(|step| {
                let cell = glam::IVec3::new(24 - step / 8, step % 8 - 4, 0);
                doc.volume(body).expect("a body").mask().at(cell)
            })
            .collect();
        assert_eq!(restored, sampled, "undoing a clear did not put the mask back bit for bit");
        assert_eq!(doc.totals().resident_bytes, masked_bytes);
    }

    /// Mask All is clear-then-invert as ONE change, so undoing it puts the map
    /// and the polarity back together -- the only state either is meaningful in.
    #[test]
    fn undoing_mask_all_puts_the_map_and_the_polarity_back_together() {
        let (mut doc, _) = masked();
        let body = doc.active();
        let before = doc.volume(body).expect("a body").mask_fill();

        let volume = doc.volume_mut(body).expect("a body");
        let all = volume.mask().cleared(true);
        let old = volume.replace_mask(all);
        assert!(volume.mask().protects_everything());

        let mut history = History::new(DEFAULT_HISTORY_BUDGET);
        history.push(Entry::new(vec![Change::WholeMask { body, mask: Box::new(old) }]));
        undo(&mut history, &mut doc);

        let volume = doc.volume(body).expect("a body");
        assert!(!volume.mask().inverted(), "undo left the polarity inverted");
        assert!((volume.mask_fill() - before).abs() < 1.0e-9, "undo did not put the map back");

        redo(&mut history, &mut doc);
        assert!(
            doc.volume(body).expect("a body").mask().protects_everything(),
            "redo did not put Mask All back"
        );
    }

    /// **Invert costs nothing at all, in either direction.** One bool in, one
    /// bool out, no bricks marked and no bytes against either budget -- which
    /// is what stops ctrl+I allocating 1.04 GiB on a lightly masked model.
    #[test]
    fn inverting_a_mask_costs_no_bytes_and_marks_no_bricks_in_either_direction() {
        let (mut doc, _) = masked();
        let body = doc.active();
        doc.volume_mut(body).expect("a body").take_dirty(&mut Vec::new());

        let edit = doc.volume_mut(body).expect("a body").flip_mask_polarity();
        assert_eq!(edit.bytes(), 0, "a polarity flip recorded brick bytes");
        assert!(doc.volume(body).expect("a body").mask().inverted());

        let mut dirty = Vec::new();
        doc.volume_mut(body).expect("a body").take_dirty(&mut dirty);
        assert!(dirty.is_empty(), "a polarity flip marked {} bricks for a remesh", dirty.len());

        let entry = Entry::stroke(body, edit);
        assert_eq!(entry.stroke_bytes(), 0);
        assert_eq!(entry.reclaim_bytes(), 0);

        let mut history = History::new(DEFAULT_HISTORY_BUDGET);
        history.push(entry);
        undo(&mut history, &mut doc);
        assert!(!doc.volume(body).expect("a body").mask().inverted(), "undo did not flip it back");

        let mut dirty = Vec::new();
        doc.volume_mut(body).expect("a body").take_dirty(&mut dirty);
        assert!(
            dirty.is_empty(),
            "undoing a polarity flip marked {} bricks, which is a 475 ms remesh at the ceiling",
            dirty.len()
        );
    }

    /// Replacing a mask marks the bricks either side of the swap, or the tint
    /// that was there stays on screen over a mask that is gone.
    #[test]
    fn replacing_a_mask_marks_the_bricks_either_side_of_the_swap() {
        let (mut doc, _) = masked();
        let body = doc.active();
        doc.volume_mut(body).expect("a body").take_dirty(&mut Vec::new());

        let volume = doc.volume_mut(body).expect("a body");
        let cleared = volume.mask().cleared(false);
        volume.replace_mask(cleared);

        let mut dirty = Vec::new();
        doc.volume_mut(body).expect("a body").take_dirty(&mut dirty);
        assert!(!dirty.is_empty(), "clearing the mask marked nothing for a remesh");
    }

    /// A mask change on a hidden body shows it like any other edit to one.
    #[test]
    fn a_whole_mask_change_on_a_hidden_body_shows_it() {
        let (mut doc, _) = masked();
        let body = doc.active();
        let volume = doc.volume_mut(body).expect("a body");
        let cleared = volume.mask().cleared(false);
        let old = volume.replace_mask(cleared);

        let mut history = History::new(DEFAULT_HISTORY_BUDGET);
        history.push(Entry::new(vec![Change::WholeMask { body, mask: Box::new(old) }]));
        doc.set_eyes(&[body], false);
        applied(history.undo(&mut doc));
        assert!(!doc.volume(body).expect("a body").mask().is_free(), "the mask did not come back");
        assert!(doc.node(body).expect("a body").visible, "it came back out of sight");
    }

    // ------------------------------------------------- a whole field replaced

    /// The gizmo's entry follows [`Change::WholeMask`]'s byte policy exactly,
    /// and the reason is the same one written larger: a 765 MB field against
    /// the 256 MB stroke budget would evict every stroke behind it, so the bake
    /// would destroy the history it was trying to join.
    #[test]
    fn a_whole_volume_change_is_charged_to_reclaim_and_not_the_stroke_budget() {
        let (mut doc, _, _) = sculpted();
        let body = doc.active();
        let resident = doc.volume(body).expect("a body").stats().resident_bytes;
        assert!(resident > 0, "the fixture holds no field");

        let moved = doc.volume(body).expect("a body").shifted(glam::IVec3::new(3, 0, 0));
        let previous = doc.replace_volume(body, moved).expect("the body is in the document");

        let entry = Entry::new(vec![Change::WholeVolume { body, volume: Box::new(previous) }]);
        assert_eq!(entry.stroke_bytes(), 0, "a moved field was charged to the stroke budget");
        assert!(
            entry.reclaim_bytes() >= resident,
            "the reclaim allowance is not counting the {resident} bytes it is holding"
        );
    }

    /// A new working size changes the voxel size and no voxel, and undo and
    /// redo go on over it: whatever they put back is on the document's
    /// lattice, its bounds and its symmetry's frame where the model has them
    /// now. Resized between several of each, against the same document gone
    /// through the same steps and resized after them (issue 769).
    #[test]
    fn what_undo_and_redo_put_back_is_at_the_size_the_document_is_now() {
        fn told(doc: &Document) -> Vec<String> {
            doc.bodies()
                .map(|(id, volume)| {
                    assert_eq!(volume.voxel_size(), doc.voxel_size(), "{id:?} is off the lattice");
                    let bounds = doc.node(id).expect("a row").bounds();
                    assert_eq!(bounds, volume.world_bounds(), "{id:?}: the bounds held");
                    let symmetry = doc.symmetry(id);
                    let on_lattice = symmetry.frame().origin / doc.voxel_size();
                    format!(
                        "{id:?} {:?} {on_lattice:.3?}",
                        volume.surface_bounds().map(|(a, b)| {
                            ((a / doc.voxel_size()).round(), (b / doc.voxel_size()).round())
                        })
                    )
                })
                .collect()
        }
        let frame = |x: f32| crate::SymmetryFrame {
            origin: Vec3::new(x, 0.5, -1.0),
            rotation: glam::Quat::IDENTITY,
        };
        let made = || {
            let mut doc = Document::new(0.5);
            let first = doc.active();
            doc.active_volume_mut().seed_sphere(Vec3::ZERO, 6.0);
            let mut other = Volume::new(0.5);
            other.seed_sphere(Vec3::new(20.0, 0.0, 0.0), 4.0);
            let second = doc.add_body("Body 2", other);
            doc.set_active(first);
            let mut history = History::new(DEFAULT_HISTORY_BUDGET);
            // The first moved, its frame with it, then its frame twice more
            // and its planes; then the second deleted.
            let moved = doc.volume(first).expect("a body").shifted(glam::IVec3::new(9, 0, 0));
            let was = doc.replace_volume(first, moved).expect("a body");
            let mut changes = vec![Change::WholeVolume { body: first, volume: Box::new(was) }];
            changes.extend(doc.set_symmetry_frame(first, frame(4.5)));
            history.push(Entry::new(changes));
            history
                .push(Entry::new(doc.set_symmetry_frame(first, frame(2.0)).into_iter().collect()));
            let planes = crate::Symmetry::OFF.with_axis(crate::MirrorAxis::X, true);
            history
                .push(Entry::new(doc.set_symmetry_settings(first, planes).into_iter().collect()));
            let at = doc.index_of(second).expect("a row");
            let node = doc.remove(at);
            history.push(Entry::new(vec![Change::NodeRemoved { at, node: Box::new(node) }]));
            (doc, history)
        };
        let (mut doc, mut history) = made();
        let (mut plain, mut unscaled) = made();
        let steps = [true, true, true, true, false, false, false, false, true, true, true, true];
        for (step, back) in steps.into_iter().enumerate() {
            // Not powers of two, so that a second way to the size would show.
            doc.rescale([0.7, 1.3, 0.9][step % 3], &mut history);
            for (doc, history) in [(&mut doc, &mut history), (&mut plain, &mut unscaled)] {
                let done = if back { undo(history, doc) } else { redo(history, doc) };
                assert!(matches!(done, UndoOutcome::Applied(_)), "step {step}: {done:?}");
            }
            assert_eq!(told(&doc), told(&plain), "step {step}");
        }
    }

    /// Undoing a bake has to give the field back bit for bit, because a bake is
    /// the one operation whose forward direction is lossy: "turn it back" is
    /// not a recovery path for a free-angle transform the way it is for a
    /// quarter turn.
    #[test]
    fn undoing_a_bake_puts_the_field_back_bit_for_bit() {
        let (mut doc, _, _) = sculpted();
        let body = doc.active();

        let sampled: Vec<f32> = (0..64)
            .map(|step| {
                let at = Vec3::new(20.0 - step as f32 * 0.5, step as f32 * 0.25 - 8.0, 0.0);
                doc.volume(body).expect("a body").sample_world(at)
            })
            .collect();

        // A free-angle turn, so the forward direction really is destructive.
        let placement = crate::Similarity::about(
            Vec3::ZERO,
            glam::Quat::from_rotation_y(0.4),
            Vec3::ONE,
            Vec3::ZERO,
        );
        let baked = doc.volume(body).expect("a body").warped(placement);
        let previous = doc.replace_volume(body, baked).expect("the body is in the document");

        let after: Vec<f32> = (0..64)
            .map(|step| {
                let at = Vec3::new(20.0 - step as f32 * 0.5, step as f32 * 0.25 - 8.0, 0.0);
                doc.volume(body).expect("a body").sample_world(at)
            })
            .collect();
        assert_ne!(after, sampled, "the fixture's transform changed nothing");

        let mut history = History::new(DEFAULT_HISTORY_BUDGET);
        history.push(Entry::new(vec![Change::WholeVolume { body, volume: Box::new(previous) }]));
        undo(&mut history, &mut doc);

        let restored: Vec<f32> = (0..64)
            .map(|step| {
                let at = Vec3::new(20.0 - step as f32 * 0.5, step as f32 * 0.25 - 8.0, 0.0);
                doc.volume(body).expect("a body").sample_world(at)
            })
            .collect();
        assert_eq!(restored, sampled, "undoing a bake did not put the field back");

        redo(&mut history, &mut doc);
        let again: Vec<f32> = (0..64)
            .map(|step| {
                let at = Vec3::new(20.0 - step as f32 * 0.5, step as f32 * 0.25 - 8.0, 0.0);
                doc.volume(body).expect("a body").sample_world(at)
            })
            .collect();
        assert_eq!(again, after, "redo did not put the transform back");
    }

    /// **Putting the field back is only half of undoing a bake; saying so is
    /// the other half, and it is the half that was missing.**
    ///
    /// A field arrives on the stack with an EMPTY dirty set, because whatever
    /// remeshed it last drained it. So a swap that marks nothing leaves the
    /// document holding the original body and the screen holding the moved one
    /// -- and every subsequent stroke, pick and brush ring then acts on a
    /// position the user cannot see. Asserting on the field alone is exactly
    /// what let that through, so this asserts on the dirty set instead, and on
    /// BOTH sides of the swap: the bricks the field arriving occupies, and the
    /// bricks the field leaving vacates, which have to remesh to nothing.
    #[test]
    fn undoing_a_bake_marks_the_bricks_both_fields_touched() {
        let (mut doc, _, _) = sculpted();
        let body = doc.active();

        let before: HashSet<BrickCoord> =
            doc.volume(body).expect("a body").brick_coords().collect();
        // Far enough to clear the original footprint entirely, so "the vacated
        // bricks" is a set the assertion below can actually be about.
        let moved = doc.volume(body).expect("a body").shifted(glam::IVec3::splat(96));
        let after: HashSet<BrickCoord> = moved.brick_coords().collect();
        assert!(
            before.is_disjoint(&after),
            "the fixture did not move the body clear of where it was"
        );
        let previous = doc.replace_volume(body, moved).expect("the body is in the document");

        let mut history = History::new(DEFAULT_HISTORY_BUDGET);
        history.push(Entry::new(vec![Change::WholeVolume { body, volume: Box::new(previous) }]));

        // Drained first, so what the assertion sees is what the undo marked.
        let mut dirty = Vec::new();
        doc.take_dirty(&mut dirty);
        undo(&mut history, &mut doc);
        doc.take_dirty(&mut dirty);
        let marked: HashSet<BrickCoord> =
            dirty.iter().filter(|(id, _)| *id == body).map(|(_, coord)| *coord).collect();

        assert!(
            before.is_subset(&marked),
            "the field going back in was not scheduled for a remesh, so it stays invisible"
        );
        assert!(
            after.is_subset(&marked),
            "the bricks the moved field vacated were not scheduled, so its triangles stay on \
             screen and its pool slices are never handed back"
        );
    }

    /// The same for redo, which walks the identical code with the two fields
    /// the other way round -- and would fail the identical way.
    #[test]
    fn redoing_a_bake_marks_the_bricks_both_fields_touched() {
        let (mut doc, _, _) = sculpted();
        let body = doc.active();

        let before: HashSet<BrickCoord> =
            doc.volume(body).expect("a body").brick_coords().collect();
        let moved = doc.volume(body).expect("a body").shifted(glam::IVec3::splat(96));
        let after: HashSet<BrickCoord> = moved.brick_coords().collect();
        let previous = doc.replace_volume(body, moved).expect("the body is in the document");

        let mut history = History::new(DEFAULT_HISTORY_BUDGET);
        history.push(Entry::new(vec![Change::WholeVolume { body, volume: Box::new(previous) }]));
        undo(&mut history, &mut doc);

        let mut dirty = Vec::new();
        doc.take_dirty(&mut dirty);
        redo(&mut history, &mut doc);
        doc.take_dirty(&mut dirty);
        let marked: HashSet<BrickCoord> =
            dirty.iter().filter(|(id, _)| *id == body).map(|(_, coord)| *coord).collect();

        assert!(before.is_subset(&marked), "redo left the vacated bricks on screen");
        assert!(after.is_subset(&marked), "redo did not schedule the field it put back");
    }

    /// **A bake does not clear the undo history.** `Document::rotate` and
    /// `Document::resample` both leave every older entry naming bricks of a
    /// volume that no longer exists, so their caller drops the whole stack; the
    /// gizmo puts the original field ON the stack instead, so undoing the bake
    /// makes those older coordinates valid again and the stroke behind it still
    /// applies.
    #[test]
    fn a_stroke_behind_a_bake_is_still_undoable_afterwards() {
        let (mut doc, brush, mut scratch) = sculpted();
        let body = doc.active();

        let at = Vec3::new(0.0, 25.0, 0.0);
        let volume = doc.volume_mut(body).expect("a body");
        volume.begin_stroke();
        let normal = volume.gradient_world(at);
        for _ in 0..4 {
            brush.apply(volume, &Stamp::new(at, normal, BrushDirection::Add), &mut scratch);
        }
        let edit = volume.end_stroke().expect("the stroke changed something");
        let after_stroke = doc.volume(body).expect("a body").sample_world(at);

        let mut history = History::new(DEFAULT_HISTORY_BUDGET);
        history.push(Entry::stroke(body, edit));

        let moved = doc.volume(body).expect("a body").shifted(glam::IVec3::new(4, 0, 0));
        let previous = doc.replace_volume(body, moved).expect("the body is in the document");
        history.push(Entry::new(vec![Change::WholeVolume { body, volume: Box::new(previous) }]));

        // Undo the bake, then the stroke behind it. The second one is the
        // claim: it names bricks of the field the bake replaced.
        assert!(matches!(undo(&mut history, &mut doc), UndoOutcome::Applied(_)));
        assert!(
            (doc.volume(body).expect("a body").sample_world(at) - after_stroke).abs() < 1.0e-6,
            "undoing the bake did not restore the sculpted field"
        );
        assert!(matches!(undo(&mut history, &mut doc), UndoOutcome::Applied(_)));
        assert!(
            doc.volume(body).expect("a body").sample_world(at) > after_stroke,
            "the stroke behind the bake did not come off"
        );
    }

    /// A bake on a hidden body shows it for the same reason a stroke on one
    /// does: the field would change with nothing on screen saying so.
    #[test]
    fn undoing_a_bake_on_a_hidden_body_shows_it() {
        let (mut doc, _, _) = sculpted();
        let body = doc.active();
        let moved = doc.volume(body).expect("a body").shifted(glam::IVec3::new(2, 0, 0));
        let previous = doc.replace_volume(body, moved).expect("the body is in the document");

        let mut history = History::new(DEFAULT_HISTORY_BUDGET);
        history.push(Entry::new(vec![Change::WholeVolume { body, volume: Box::new(previous) }]));
        doc.set_eyes(&[body], false);
        assert_eq!(applied(history.undo(&mut doc)), body);
        assert!(doc.node(body).expect("a body").visible, "it went back out of sight");
    }

    /// The name an entry was given goes back and forth with it, and is read
    /// off the side the step landed on.
    #[test]
    fn an_entry_keeps_its_name_through_undo_and_redo() {
        let (mut doc, _, _) = sculpted();
        let body = doc.active();
        let mut history = History::new(DEFAULT_HISTORY_BUDGET);
        for name in ["first", "second"] {
            let moved = doc.volume(body).expect("a body").shifted(glam::IVec3::new(2, 0, 0));
            let previous = doc.replace_volume(body, moved).expect("the body is in the document");
            let change = Change::WholeVolume { body, volume: Box::new(previous) };
            history.push(Entry::new(vec![change]).named(name));
        }
        assert_eq!((history.undo_name(), history.redo_name()), (Some("second"), None));
        for _ in 0..2 {
            assert!(matches!(undo(&mut history, &mut doc), UndoOutcome::Applied(_)));
            assert_eq!((history.undo_name(), history.redo_name()), (Some("first"), Some("second")));
            assert!(matches!(history.redo(&mut doc), UndoOutcome::Applied(_)));
            assert_eq!((history.undo_name(), history.redo_name()), (Some("second"), None));
        }
    }
}
