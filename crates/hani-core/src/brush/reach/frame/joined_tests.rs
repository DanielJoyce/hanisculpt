// SPDX-License-Identifier: AGPL-3.0-only

//! What is joined, on grids of cells: the carrying out against a plain
//! search, and which loose pieces are scraps.

use proptest::prelude::*;

use super::*;
use crate::testing::{Noise, float_in};

const DIMS: IVec3 = IVec3::new(17, 15, 16);
const STEP: f32 = 2.0;

fn cells(solid: &[bool]) -> Cells<'_> {
    Cells::new(Vec3::ZERO, STEP, DIMS, solid)
}

fn filled(solid: impl Fn(IVec3) -> bool) -> Vec<bool> {
    let empty = vec![false; DIMS.element_product() as usize];
    (0..empty.len()).map(|at| solid(cells(&empty).cell(at))).collect()
}

/// The way to every cell by going over all of them till none is nearer.
fn searched(cells: &Cells, stamps: &[Vec3], radius: f32) -> Vec<u32> {
    let mut far = vec![NOT_JOINED; cells.solid.len()];
    for &centre in stamps {
        for side in [false, true] {
            let off = |at: usize| cells.cell(at).as_vec3().distance(centre / STEP) * STEP;
            let its = |&at: &usize| cells.solid[at] == side && off(at) <= radius;
            let nearest = (0..far.len()).filter(its).map(off).fold(f32::INFINITY, f32::min);
            for at in (0..far.len()).filter(its) {
                if off(at) <= nearest + AS_NEAR * STEP {
                    far[at] = far[at].min((10.0 * nearest / STEP) as u32);
                }
            }
        }
    }
    let most = furthest(radius, STEP);
    let mut nearer = true;
    while nearer {
        nearer = false;
        for at in 0..far.len() {
            let mut least = far[at];
            for beside in 0..27 {
                let by = IVec3::new(beside % 3, beside / 3 % 3, beside / 9) - 1;
                let cell = cells.cell(at) + by;
                let axes = by.abs().element_sum() as usize;
                if axes == 0 || cell.cmplt(IVec3::ZERO).any() || cell.cmpge(DIMS).any() {
                    continue;
                }
                let beside = cells.index(cell);
                if cells.solid[beside] == cells.solid[at] && far[beside] != NOT_JOINED {
                    least = least.min(far[beside] + STEPS[axes - 1]);
                }
            }
            if least < far[at] && least <= most {
                far[at] = least;
                nearer = true;
            }
        }
    }
    far
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Whatever the cells hold and wherever the stamps are, each is as far
    /// as the shortest way to it through its own kind.
    #[test]
    fn each_cell_is_as_far_as_the_shortest_way(
        seed in 0..u64::from(u32::MAX),
        coarse in 1..4_i32,
        among in 60..200_u8,
        radius in float_in(4.0..14.0),
        stamps in prop::collection::vec(
            (float_in(0.0..32.0), float_in(0.0..28.0), float_in(0.0..30.0)), 1..4),
    ) {
        let solid = filled(|cell| {
            let at = cell / coarse;
            let place = (at.x + at.y * 64 + at.z * 4096) as u64;
            Noise::seeded(seed.wrapping_mul(0x1_0000).wrapping_add(place * 2)).byte() < among
        });
        let stamps: Vec<Vec3> = stamps.into_iter().map(Vec3::from).collect();
        let mut joined = Joined::default();
        joined.carry(&cells(&solid), stamps.iter().copied(), radius);
        prop_assert_eq!(&joined.far, &searched(&cells(&solid), &stamps, radius));
    }
}

/// Ground with nothing beside it has the whole of the move, and nothing is
/// kept to be read for it.
#[test]
fn bare_ground_is_all_joined() {
    let solid = filled(|cell| cell.y < 6);
    let stamp = Vec3::new(16.0, 11.0, 16.0);
    assert!(Joined::default().find(&cells(&solid), std::iter::once(stamp), 6.0).is_empty());
}

/// Over ground, a loose piece no wider than a scrap has the whole of the
/// move, and one that is wider, or goes on past the copy, has none.
#[test]
fn only_a_scrap_is_moved_loose() {
    let radius = 10.0;
    let ground = |cell: IVec3| cell.y < 4;
    let block =
        |cell: IVec3, lo: IVec3, wide: i32| cell.cmpge(lo).all() && cell.cmplt(lo + wide).all();
    // The radius is of 5 cells.
    for (lo, wide, share) in [
        (IVec3::new(6, 6, 6), 5, 1.0),
        (IVec3::new(5, 6, 5), 6, 0.0),
        (IVec3::new(0, 6, 7), 3, 0.0),
    ] {
        let solid = filled(|cell| ground(cell) || block(cell, lo, wide));
        let cells = cells(&solid);
        let stamp = Vec3::new(if lo.x == 0 { 4.0 } else { 16.0 }, 7.0, 16.0);
        let mut joined = Joined::default();
        let shares = joined.find(&cells, std::iter::once(stamp), radius);
        assert!(!shares.is_empty(), "{wide} wide at {lo}: nothing less than whole");
        let middle = cells.index(lo + wide / 2);
        assert_eq!(shares[middle][0], share, "{wide} wide at {lo}");
        assert_eq!(shares[cells.index(IVec3::new(8, 3, 8))][0], 1.0, "the ground");
    }
}

/// A stamp midway between two cells, by a wall as far to one side of it as to
/// the other: what is joined is the same on both sides.
#[test]
fn a_stamp_between_two_cells_begins_at_both() {
    let last = DIMS.x - 2;
    let solid = filled(|cell| cell.x <= last && (cell.y < 6 || cell.x == 3 || cell.x == last - 3));
    let cells = cells(&solid);
    let middle = Vec3::new(0.5 * last as f32, 5.0, 8.0) * STEP;
    let mut joined = Joined::default();
    joined.carry(&cells, std::iter::once(middle), 10.0);
    for (at, &far) in joined.far.iter().enumerate() {
        let cell = cells.cell(at);
        if cell.x <= last {
            let twin = cells.index(IVec3::new(last - cell.x, cell.y, cell.z));
            assert_eq!(far, joined.far[twin], "{cell} and its twin");
        }
    }
}
