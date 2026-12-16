// SPDX-License-Identifier: AGPL-3.0-only

//! Helpers shared between the unit tests of several modules.
//!
//! Only compiled under `cfg(test)`, so nothing here reaches a release binary.
//!
//! The integration tests under `tests/` cannot see this module -- they link the
//! crate as an ordinary dependency, compiled without `cfg(test)` -- so
//! `tests/hostile_meshes.rs` carries its own copy of [`Noise`]. That is a
//! duplication the compilation model forces rather than one worth removing.

use std::collections::{BTreeMap, BTreeSet};

use glam::IVec3;

use crate::brick::{Brick, BrickCoord};
use crate::mesh::{BrickMesh, MeshScratch};
use crate::volume::Volume;

/// A seeded xorshift.
///
/// Hand rolled rather than pulled in: `rand` is not a dependency of this
/// workspace, and adding one to shuffle bytes in a test would be a poor trade.
/// The point of seeding it is that a failure is reproducible from the seed
/// printed alongside it, on any machine and in CI, which is what makes a
/// randomised test usable as a gate.
pub struct Noise(pub u64);

impl Noise {
    /// A generator from `seed`, spread through a multiply so that neighbouring
    /// seeds do not produce neighbouring streams.
    pub fn seeded(seed: u64) -> Self {
        Self((seed | 1).wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A value in `0..limit`, or zero when the range is empty.
    pub fn below(&mut self, limit: usize) -> usize {
        if limit == 0 { 0 } else { (self.next() % limit as u64) as usize }
    }

    pub fn byte(&mut self) -> u8 {
        (self.next() >> 24) as u8
    }
}

/// Assert two volumes hold the same field, brick for brick.
///
/// Compared through the storage rather than by sampling every voxel,
/// which makes it a memcmp per brick instead of a hash lookup per voxel.
/// The representation has to match too: a brick the unskipped path made
/// dense and then found it had not changed is rolled back to the tile it
/// was, so a difference there would mean one path is leaving 128 KB behind.
///
/// Shared rather than copied because the plane cut needs exactly the
/// comparison the brush's skipping tests need -- "bit-identical" is the same
/// claim whichever operation is making it, and two copies of it would drift.
pub fn assert_same_field(a: &Volume, b: &Volume, what: &str) {
    let mut left: Vec<BrickCoord> = a.brick_coords().collect();
    let mut right: Vec<BrickCoord> = b.brick_coords().collect();
    left.sort();
    right.sort();
    assert_eq!(left, right, "{what}: different bricks are stored");

    for coord in left {
        match (a.brick(coord), b.brick(coord)) {
            (Some(Brick::Uniform(x)), Some(Brick::Uniform(y))) => {
                assert_eq!(x, y, "{what}: tile {coord:?} differs");
            }
            (Some(Brick::Dense(x)), Some(Brick::Dense(y))) => {
                assert!(x[..] == y[..], "{what}: brick {coord:?} differs");
            }
            (x, y) => panic!(
                "{what}: brick {coord:?} is stored differently: {:?} against {:?}",
                x.map(|brick| matches!(brick, Brick::Dense(_))),
                y.map(|brick| matches!(brick, Brick::Dense(_))),
            ),
        }
    }
}

/// What is drawn of `volume`: the mesh of every brick that has one, as
/// [`Volume::mesh_brick`] makes it, flattened to bytes so that two are the
/// same mesh when they are the same bytes. A brick with no triangles is not
/// in the map.
///
/// Every stored brick and the twenty-six round each is asked, because a
/// brick with no voxels of its own still owns the quads on its low faces.
///
/// For the rule the marks for the remesh are there to keep, which is the
/// one a user can see: after an edit, no brick is drawn from a mesh that is
/// no longer the one its voxels make ([`bricks_drawn_differently`]).
pub fn meshes(volume: &Volume) -> BTreeMap<BrickCoord, Vec<u8>> {
    let mut coords = BTreeSet::new();
    for coord in volume.brick_coords() {
        for index in 0..27 {
            let around = IVec3::new(index % 3, index / 3 % 3, index / 9) - IVec3::ONE;
            coords.insert(BrickCoord(coord.0 + around));
        }
    }
    let mut scratch = MeshScratch::new();
    let mut mesh = BrickMesh::default();
    let mut drawn = BTreeMap::new();
    for coord in coords {
        volume.mesh_brick(coord, &mut scratch, &mut mesh);
        if mesh.is_empty() {
            continue;
        }
        let mut bytes = Vec::new();
        bytes.extend_from_slice(bytemuck::cast_slice(&mesh.vertices));
        bytes.extend_from_slice(bytemuck::cast_slice(&mesh.indices));
        bytes.extend_from_slice(bytemuck::cast_slice(&mesh.cells));
        bytes.extend_from_slice(bytemuck::cast_slice(&mesh.partners));
        bytes.extend_from_slice(&mesh.mask);
        bytes.extend_from_slice(&mesh.colour);
        bytes.extend_from_slice(bytemuck::cast_slice(&mesh.paint));
        bytes.extend_from_slice(bytemuck::cast_slice(&mesh.finish));
        drawn.insert(coord, bytes);
    }
    drawn
}

/// The bricks whose mesh is not the same in `before` and `after`
/// ([`meshes`]), in order: the ones an edit between the two has to have
/// marked for the remesh, or they are drawn as they were.
pub fn bricks_drawn_differently(
    before: &BTreeMap<BrickCoord, Vec<u8>>,
    after: &BTreeMap<BrickCoord, Vec<u8>>,
) -> Vec<BrickCoord> {
    let all: BTreeSet<BrickCoord> = before.keys().chain(after.keys()).copied().collect();
    all.into_iter().filter(|coord| before.get(coord) != after.get(coord)).collect()
}

/// Assert that an edit left nothing drawn as it was that is no longer so:
/// every brick whose mesh is not the same in `before` and `after`
/// ([`meshes`], taken either side of the edit) is among `marked`, the
/// bricks the edit marked for the remesh ([`Volume::take_dirty`]).
///
/// It is the least the marks may be, and the whole of what a user can see
/// of them. More may be marked than was drawn differently, and is: a
/// writer marks by the voxels it visited and the voxel round them, not by
/// the ones it changed (issue 356), so two writers that leave the same
/// field need not have marked the same bricks.
pub fn assert_marked_where_drawn_differently(
    before: &BTreeMap<BrickCoord, Vec<u8>>,
    after: &BTreeMap<BrickCoord, Vec<u8>>,
    marked: &[BrickCoord],
    what: &str,
) {
    let marked: BTreeSet<BrickCoord> = marked.iter().copied().collect();
    let stale: Vec<BrickCoord> = bricks_drawn_differently(before, after)
        .into_iter()
        .filter(|coord| !marked.contains(coord))
        .collect();
    assert!(
        stale.is_empty(),
        "{what}: drawn differently and not marked for the remesh: {stale:?}"
    );
}

/// Assert two volumes hold the same field to the bit, which
/// [`assert_same_field`] does not quite: it takes a nought and a minus
/// nought for the same number, and they are not the same bits.
pub fn assert_same_bits(a: &Volume, b: &Volume, what: &str) {
    assert_same_field(a, b, what);
    for coord in a.brick_coords() {
        let same = match (a.brick(coord), b.brick(coord)) {
            (Some(Brick::Uniform(x)), Some(Brick::Uniform(y))) => x.to_bits() == y.to_bits(),
            (Some(Brick::Dense(x)), Some(Brick::Dense(y))) => {
                x.iter().zip(y.iter()).all(|(x, y)| x.to_bits() == y.to_bits())
            }
            _ => false,
        };
        assert!(same, "{what}: brick {coord:?} differs in the sign of a nought");
    }
}
