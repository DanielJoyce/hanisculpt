// SPDX-License-Identifier: AGPL-3.0-only

//! Which bricks of a boolean group's result are drawn with a mesh that one of
//! its rows has already.
//!
//! A result holds a row's own bricks where no other row reaches (`Tile::apply`
//! in `combine.rs`), and a mesh is made of its brick and as far round it as
//! [`crate::mesh::MESH_REACH`], which is inside the 26 bricks round it. So
//! where those 27 are the row's, the row's mesh is the result's, and is handed
//! on to it in place of being made again. A shape set down on a body is a
//! folder of the two, and four in five of the result's meshes were the body's
//! (issue 667).
//!
//! **Asked by which brick it is and never by what is in it.** That is a
//! pointer a brick, and it says no where a copy happens to hold the same.
//!
//! What a mesh is made of besides the field: a result shows no mask and no
//! finish (`result_paint.rs`), so a row that has either there does not hand
//! its mesh on. It shows the rows' paint, which where one row reaches is that
//! row's. Creases are worked out of the field, no further off than the reach.
//! Where a row stands and how it is tinted is the renderer's, by whose mesh it
//! is, and is in no mesh.

use glam::IVec3;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::body::{Document, NodeId};
use crate::brick::{Brick, BrickCoord};
use crate::combine::BoolOp;
use crate::volume::Volume;

/// A brick of a combining folder's result that is drawn with a row's mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandedOn {
    pub folder: NodeId,
    pub coord: BrickCoord,
    /// The body whose mesh at `coord` it is.
    pub row: NodeId,
}

/// Bodies of a document, by name.
type Rows<'a> = Vec<(NodeId, &'a Volume)>;

impl Document {
    /// Take out of `dirty`, as [`Document::take_dirty`] left it, the bricks of
    /// results that a row's mesh is handed on to. What is left is to be
    /// meshed ([`Document::mesh_dirty`]), and drawn first: a row's own brick
    /// may be in it.
    pub fn take_handed_on(&self, dirty: &mut Vec<(NodeId, BrickCoord)>) -> Vec<HandedOn> {
        let mut results: FxHashMap<NodeId, (&Volume, Rows<'_>)> = FxHashMap::default();
        for node in self.nodes() {
            if let Some(result) = self.boolean_result(node.id) {
                let mut added = Vec::new();
                self.added_rows(node.id, &mut added);
                results.insert(node.id, (result, added));
            }
        }
        if results.is_empty() {
            return Vec::new();
        }
        let row_of = |(folder, coord): &(NodeId, BrickCoord)| {
            let (result, added) = results.get(folder)?;
            let (row, _) = added.iter().find(|(_, row)| draws_the_same(row, result, *coord))?;
            Some(HandedOn { folder: *folder, coord: *coord, row: *row })
        };
        let found: Vec<Option<HandedOn>> = dirty.par_iter().with_min_len(512).map(row_of).collect();
        let mut at = found.iter();
        dirty.retain(|_| at.next().is_some_and(Option::is_none));
        found.into_iter().flatten().collect()
    }

    /// The bodies whose material a folder's result can be: those shown and
    /// added, through the folders inside it. Not one that cuts or keeps, which
    /// may be a copy of one that is added, and hold the very same bricks.
    fn added_rows<'a>(&'a self, folder: NodeId, out: &mut Rows<'a>) {
        let combines = self.combines(folder);
        for (row, op) in self.operands(folder) {
            if combines && op != BoolOp::Add {
                continue;
            }
            match self.volume(row) {
                Some(volume) if !volume.shows_a_finish() => out.push((row, volume)),
                Some(_) => {}
                None => self.added_rows(row, out),
            }
        }
    }
}

/// Whether the mesh of `row` at a brick is that of `result`, which one of the
/// two has voxels for: see the module.
fn draws_the_same(row: &Volume, result: &Volume, coord: BrickCoord) -> bool {
    matches!(row.brick(coord), Some(Brick::Dense(_)))
        && Brick::is_the_very(row.brick(coord), result.brick(coord))
        && (0..27).all(|at| {
            let step = IVec3::new(at % 3, at / 3 % 3, at / 9) - IVec3::ONE;
            let near = BrickCoord(coord.0 + step);
            Brick::is_the_very(row.brick(near), result.brick(near))
                && row.mask().stores_nothing_in(near)
        })
}

#[cfg(test)]
mod tests;
