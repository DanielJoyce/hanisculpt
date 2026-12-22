// SPDX-License-Identifier: AGPL-3.0-only

//! What a change to a body's paint would add to the document's charge,
//! worked out before the change is made (issue 557).
//!
//! The charge is the writer's ([`crate::project::charged`]): every layer's
//! bricks at their rates, and, for a stack that is not one plain layer, the
//! most it can be put together into ([`super::layers::most_composed`]). A
//! change is laid over a copy of the stack's coordinates and metas, and the
//! two counts are taken again, by the same functions the census uses. So a
//! change asked about here is charged as Save will charge it.
//!
//! **Which way it errs.** A brick a change lays in is counted dense, as an
//! edit leaves it (`Volume::edit_paint`). A brick the edit leaves unchanged
//! goes back as it was, so a brick wholly under the mask, which every paint
//! tool leaves be by [`crate::mask::free`] (issue 431), is not counted: a
//! tool that ignored the mask would be charged late, never early. What is
//! left is a brick the change names and finds already holding what it
//! lays: counted, and added to by nothing. A coat over itself on a dense
//! brick is counted nothing; on a uniform one it is counted the difference
//! between a dense and a uniform brick, its array of 128 KiB, early by
//! that much a brick. The bricks a Fill reaches and a coat covers are the bricks
//! it can write in, which the edit opens and nothing else does. Which bricks
//! a change names is its caller's to say: a caller that names more than it
//! lays is asked early by the difference.

use rustc_hash::FxHashSet;

use super::field::PaintBrick;
use super::layers::{LayerMeta, coords_of, most_composed};
use crate::brick::BrickCoord;
use crate::io::project::charge::BrickOf;
use crate::volume::Volume;

/// A change to the paint of a body, as the charge sees it before it is made.
#[derive(Debug, Clone)]
pub enum PaintChange {
    /// Paint laid on the active layer in these bricks.
    Laid(Vec<BrickCoord>),
    /// New layers over the active one, each laid in these bricks: none for
    /// an empty layer, every brick that can hold paint for a coat.
    Added { metas: Vec<LayerMeta>, laid: Vec<BrickCoord> },
    /// The layer at this index copied.
    Duplicated(usize),
    /// The layer at this index made this: a blend, a flag, an opacity.
    Meta(usize, LayerMeta),
}

impl Volume {
    /// How many bytes `change` would add to what the document is charged:
    /// none for a change that keeps it or brings it down.
    pub fn paint_growth(&self, change: &PaintChange) -> u64 {
        let layers = self.layers();
        let mut metas = layers.metas();
        let fields: Vec<_> =
            (0..metas.len()).map(|index| layers.field(index, self.paint())).collect();
        let before = most_composed(&metas, fields.iter().map(|field| coords_of(field)));
        let dense = BrickOf::Paint.bytes(true);

        // Each layer's coordinates after the change, and what its bricks add.
        let mut after: Vec<Vec<BrickCoord>> =
            fields.iter().map(|field| coords_of(field).collect()).collect();
        let mut bricks: u64 = 0;
        match change {
            PaintChange::Laid(laid) => {
                let active = layers.active().min(after.len() - 1);
                let held = fields[active].bricks();
                let mut seen: FxHashSet<BrickCoord> = FxHashSet::default();
                let laid = laid.iter().copied().filter(|coord| !self.wholly_masked(*coord));
                for coord in laid.filter(|coord| seen.insert(*coord)) {
                    bricks += match held.get(&coord) {
                        None => {
                            after[active].push(coord);
                            dense
                        }
                        Some(PaintBrick::Uniform(_)) => dense - BrickOf::Paint.bytes(false),
                        Some(PaintBrick::Dense(_)) => 0,
                    };
                }
            }
            PaintChange::Added { metas: added, laid } => {
                let laid: Vec<BrickCoord> = laid
                    .iter()
                    .copied()
                    .filter(|coord| !self.wholly_masked(*coord))
                    .collect::<FxHashSet<_>>()
                    .into_iter()
                    .collect();
                let at = (layers.active() + 1).min(metas.len());
                for meta in added.iter().rev() {
                    metas.insert(at, meta.clone());
                    after.insert(at, laid.clone());
                    bricks += laid.len() as u64 * dense;
                }
            }
            PaintChange::Duplicated(index) => {
                let Some(field) = fields.get(*index) else { return 0 };
                bricks += field
                    .bricks()
                    .values()
                    .map(|brick| BrickOf::Paint.bytes(matches!(brick, PaintBrick::Dense(_))))
                    .sum::<u64>();
                metas.insert(index + 1, metas[*index].clone());
                after.insert(index + 1, after[*index].clone());
            }
            PaintChange::Meta(index, meta) => {
                let Some(slot) = metas.get_mut(*index) else { return 0 };
                *slot = meta.clone();
            }
        }
        let composed = most_composed(&metas, after.iter().map(|coords| coords.iter().copied()));
        bricks.saturating_add(composed.saturating_sub(before) * dense)
    }

    /// Whether every voxel of the brick at `coord` is held whole by the
    /// mask, so that no tool lays paint in it: one lookup in the mask.
    fn wholly_masked(&self, coord: BrickCoord) -> bool {
        let mask = self.mask();
        mask.slab(coord).fill().is_some_and(|byte| mask.resolve(byte) == crate::mask::PROTECTED)
    }

    /// The bricks of the body that can hold paint: every brick of its field
    /// that is not wholly beyond the surface's band. What a coat covers.
    pub fn paintable_bricks(&self) -> impl Iterator<Item = BrickCoord> + '_ {
        self.brick_coords().filter(|coord| match self.brick(*coord) {
            Some(crate::brick::Brick::Uniform(value)) => {
                super::field::PaintField::paintable(*value)
            }
            _ => true,
        })
    }
}
