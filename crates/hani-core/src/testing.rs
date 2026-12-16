// SPDX-License-Identifier: AGPL-3.0-only

//! Helpers shared between the unit tests of several modules, and of the
//! application.
//!
//! Compiled under `cfg(test)` and under the `test-support` feature, which
//! `hani-app` turns on in its `dev-dependencies` alone, so nothing here
//! reaches a release binary (issue 195).
//!
//! The integration tests under `tests/` link the crate without the feature,
//! so `tests/hostile_meshes.rs` carries its own copy of [`Noise`].

use crate::brick::{BRICK_VOXELS, Brick, BrickCoord, OUTSIDE};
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

    /// The next 64 bits of the stream. Never runs out, so not an
    /// [`Iterator`]; the lint sees the name now the module is exported to the
    /// application's tests.
    #[allow(clippy::should_implement_trait)]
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

/// Whether two volumes hold the same field to the bit, however each keeps
/// it: what [`Volume::sample_voxel`] would answer at every voxel, compared a
/// brick at a time.
///
/// Unlike [`assert_same_field`] it does not ask the bricks to be kept the
/// same way. An undo that puts a tile back as a dense brick of its one
/// value, or a brick of [`OUTSIDE`] stored where the other has none, is the
/// same field here, as it is to every voxel read. It is what the
/// application's tests mean by "the same body", where a stroke and its undo
/// need not leave the storage as they found it.
///
/// Voxel by voxel this was one hash lookup a voxel, tens of millions on the
/// application's 30 mm ball; this is one lookup a brick and a pass over the
/// dense ones (issue 195). The voxel size is not compared, as a voxel read
/// does not compare it.
pub fn same_field(a: &Volume, b: &Volume) -> bool {
    let only_in_b = b.brick_coords().filter(|&coord| a.brick(coord).is_none());
    a.brick_coords().chain(only_in_b).all(|coord| same_brick(a.brick(coord), b.brick(coord)))
}

/// Whether two stored bricks, or the absence of one, read the same in every
/// voxel, to the bit.
fn same_brick(x: Option<&Brick>, y: Option<&Brick>) -> bool {
    let tile = |brick: Option<&Brick>| match brick {
        None => Some(OUTSIDE.to_bits()),
        Some(Brick::Uniform(value)) => Some(value.to_bits()),
        Some(Brick::Dense(_)) => None,
    };
    fn dense(brick: Option<&Brick>) -> Option<&[f32]> {
        match brick {
            Some(Brick::Dense(values)) => Some(&values[..]),
            _ => None,
        }
    }
    match (tile(x), tile(y)) {
        (Some(x), Some(y)) => x == y,
        (Some(x), None) => dense(y).is_some_and(|y| y.iter().all(|v| v.to_bits() == x)),
        (None, Some(y)) => dense(x).is_some_and(|x| x.iter().all(|v| v.to_bits() == y)),
        (None, None) => match (dense(x), dense(y)) {
            (Some(x), Some(y)) => {
                debug_assert_eq!(x.len(), BRICK_VOXELS);
                x.iter().zip(y).all(|(x, y)| x.to_bits() == y.to_bits())
            }
            _ => false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brick::BRICK_DIM;
    use proptest::prelude::*;

    /// The comparison [`same_field`] stands in for: every voxel of every
    /// brick either volume stores, read one at a time.
    fn voxel_by_voxel(a: &Volume, b: &Volume) -> bool {
        let dim = BRICK_DIM as i32;
        a.brick_coords().chain(b.brick_coords()).all(|coord| {
            let origin = coord.origin();
            (0..dim).all(|z| {
                (0..dim).all(|y| {
                    (0..dim).all(|x| {
                        let at = origin + glam::IVec3::new(x, y, z);
                        a.sample_voxel(at).to_bits() == b.sample_voxel(at).to_bits()
                    })
                })
            })
        })
    }

    /// One brick of a fixture: absent, a tile, or dense with one voxel
    /// perhaps set to another value.
    #[derive(Debug, Clone)]
    enum Kept {
        Absent,
        Tile(f32),
        Dense(f32, Option<(usize, f32)>),
    }

    /// The values a brick is made of: the background, both noughts, and two
    /// distances, so that ties and near misses come up often.
    fn value() -> impl Strategy<Value = f32> {
        prop_oneof![Just(OUTSIDE), Just(0.0_f32), Just(-0.0_f32), Just(-1.0_f32), Just(0.25_f32)]
    }

    fn kept() -> impl Strategy<Value = Kept> {
        prop_oneof![
            Just(Kept::Absent),
            value().prop_map(Kept::Tile),
            (value(), proptest::option::of((0..BRICK_VOXELS, value())))
                .prop_map(|(fill, odd)| Kept::Dense(fill, odd)),
        ]
    }

    /// Four bricks side by side, each kept as `bricks` says.
    fn volume(bricks: &[Kept]) -> Volume {
        let mut volume = Volume::new(0.25);
        for (at, kept) in bricks.iter().enumerate() {
            let coord = BrickCoord::new(at as i32 % 2, at as i32 / 2, 0);
            match kept {
                Kept::Absent => {}
                Kept::Tile(value) => volume.insert_brick(coord, Brick::Uniform(*value)),
                Kept::Dense(fill, odd) => {
                    let mut brick = Brick::dense_filled(*fill);
                    if let (Some((index, value)), Brick::Dense(values)) = (odd, &mut brick) {
                        values[*index] = *value;
                    }
                    volume.insert_brick(coord, brick);
                }
            }
        }
        volume
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(96))]

        /// Brick by brick says what voxel by voxel says, whatever each
        /// brick is kept as.
        #[test]
        fn same_field_agrees_with_reading_every_voxel(
            a in proptest::collection::vec(kept(), 4),
            b in proptest::collection::vec(kept(), 4),
        ) {
            let (a, b) = (volume(&a), volume(&b));
            prop_assert_eq!(same_field(&a, &b), voxel_by_voxel(&a, &b));
            prop_assert_eq!(same_field(&b, &a), voxel_by_voxel(&a, &b));
        }
    }

    /// The edge cases by name: a tile and a dense brick of its value are the
    /// same field, so are an absent brick and a tile of the background, and
    /// a nought and a minus nought are not.
    #[test]
    fn a_brick_kept_another_way_is_the_same_field() {
        let tile = volume(&[Kept::Tile(-1.0)]);
        assert!(same_field(&tile, &volume(&[Kept::Dense(-1.0, None)])));
        assert!(!same_field(&tile, &volume(&[Kept::Dense(-1.0, Some((77, -0.5)))])));
        assert!(same_field(&volume(&[]), &volume(&[Kept::Tile(OUTSIDE)])));
        assert!(same_field(&volume(&[]), &volume(&[Kept::Dense(OUTSIDE, None)])));
        assert!(!same_field(&volume(&[Kept::Tile(0.0)]), &volume(&[Kept::Tile(-0.0)])));
        assert!(!same_field(&volume(&[]), &tile));
    }
}
