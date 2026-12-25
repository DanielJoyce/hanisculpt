// SPDX-License-Identifier: AGPL-3.0-only

//! How a vertex reads the grids a body has beside its field: the mask, the
//! paint and its finish.
//!
//! A vertex is somewhere in a cell of the lattice, between eight voxels, and
//! is drawn with a blend of what the eight hold by where it is among them.
//! Here are the eight, whichever grid they are of, and what each weighs. How
//! they are blended is the grid's own: a byte of protection as it is
//! ([`crate::MaskField::bytes_weighted_at_cells`]), a colour by its coverage
//! ([`crate::paint::field::PaintField::rgba_weighted_at_cells`]), a coat's
//! roughness by its coat ([`crate::paint::finish::finish_weighted_at_cells`]).

use glam::{IVec3, Vec3};
use rustc_hash::FxHashMap;

use crate::brick::{BRICK_DIM, BrickCoord, brick_index};

use super::Held;
use super::side_write::SideBrick;

/// The eight corners of a cell from its lowest, x fastest.
pub(crate) const CORNERS: [IVec3; 8] = [
    IVec3::new(0, 0, 0),
    IVec3::new(1, 0, 0),
    IVec3::new(0, 1, 0),
    IVec3::new(1, 1, 0),
    IVec3::new(0, 0, 1),
    IVec3::new(1, 0, 1),
    IVec3::new(0, 1, 1),
    IVec3::new(1, 1, 1),
];

/// How far past the lowest corner's place in a brick each corner's is.
const OFFSETS: [usize; 8] = {
    let mut offsets = [0; 8];
    let mut corner = 0;
    while corner < 8 {
        offsets[corner] = brick_index(corner & 1, corner >> 1 & 1, corner >> 2 & 1);
        corner += 1;
    }
    offsets
};

/// What the grid `bricks` holds at the eight corners of each of `cells`, in
/// the order of [`CORNERS`], handed to `each` a cell at a time.
///
/// The cells are a mesh's: nearly all have their eight corners in the brick
/// `coord`, which is looked up once for them all. The rest are along its
/// faces, and a corner past a face is looked up by itself.
pub(crate) fn corners_at_cells<B: SideBrick>(
    bricks: &FxHashMap<BrickCoord, B>,
    coord: BrickCoord,
    cells: &[IVec3],
    mut each: impl FnMut([B::Value; 8]),
) {
    let held_by = |coord| bricks.get(&coord).map_or(Held::Uniform(B::ABSENT), B::held);
    let held = held_by(coord);
    let origin = coord.origin();
    let last = BRICK_DIM as i32 - 1;
    for cell in cells {
        let low = *cell - origin;
        if low.min_element() >= 0 && low.max_element() < last {
            each(match held {
                Held::Uniform(value) => [value; 8],
                Held::Dense(values) => {
                    let base = brick_index(low.x as usize, low.y as usize, low.z as usize);
                    OFFSETS.map(|offset| values[base + offset])
                }
            });
        } else {
            each(CORNERS.map(|corner| {
                let local = low + corner;
                if local.min_element() >= 0 && local.max_element() <= last {
                    held.at(local)
                } else {
                    let at = *cell + corner;
                    let coord = BrickCoord::containing(at);
                    held_by(coord).at(at - coord.origin())
                }
            }));
        }
    }
}

/// The trilinear weights of a cell's eight corners, in the order of
/// [`CORNERS`], for a point `within` the cell, each 0..=1 from its lowest
/// corner. They add to one.
pub(crate) fn corner_weights(within: Vec3) -> [f32; 8] {
    let f = within.clamp(Vec3::ZERO, Vec3::ONE);
    std::array::from_fn(|corner| {
        let pick =
            |bit: usize, share: f32| if corner >> bit & 1 == 1 { share } else { 1.0 - share };
        pick(0, f.x) * pick(1, f.y) * pick(2, f.z)
    })
}
