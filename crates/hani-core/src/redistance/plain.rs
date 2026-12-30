// SPDX-License-Identifier: AGPL-3.0-only

//! The pass as it was before it went only to the voxels that can move: every
//! voxel of every brick with detail in it, in every sweep of every round, a
//! brick at a time on one core. What the pass has to agree with to the bit.
//!
//! Kept simple, not quick, and none of it shared with what it judges but the
//! arithmetic of one voxel ([`godunov`], [`seed_gradient`], [`keep_sign`]).

use std::cell::RefCell;

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::sweep::{FACES, godunov};
use super::tests::body_of;
use super::{GRADIENT_TOLERANCE, SETTLED, SWEEPS, in_band, keep_sign, seed_gradient, unindex};
use crate::apron::ApronBuffer;
use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, NARROW_BAND, OUTSIDE};
use crate::tally::{Grid, counted};
use crate::testing::{Noise, assert_same_bits, float_in};
use crate::volume::Volume;

/// The six face neighbours of a voxel, in the apron's own coordinates.
fn beside(apron: &ApronBuffer, index: usize) -> [f32; 6] {
    let (x, y, z) = unindex(index);
    let (x, y, z) = (x + 1, y + 1, z + 1);
    [
        apron.get(x - 1, y, z),
        apron.get(x + 1, y, z),
        apron.get(x, y - 1, z),
        apron.get(x, y + 1, z),
        apron.get(x, y, z - 1),
        apron.get(x, y, z + 1),
    ]
}

fn inside(value: f32) -> bool {
    value.total_cmp(&0.0).is_le()
}

fn brick_of(values: &[f32]) -> Brick {
    let mut brick = Brick::dense_filled(0.0);
    brick.make_dense().copy_from_slice(values);
    match brick.is_collapsible() {
        Some(value) => Brick::Uniform(value),
        None => brick,
    }
}

/// Put the distances back, whether they need it or not, and say how many
/// voxels moved.
pub(super) fn redistance(volume: &mut Volume) -> usize {
    let mut coords: Vec<BrickCoord> = volume
        .brick_coords()
        .filter(|coord| matches!(volume.brick(*coord), Some(Brick::Dense(_))))
        .collect();
    coords.sort();

    let mut apron = ApronBuffer::new();
    let mut staged = Vec::new();
    for coord in &coords {
        volume.gather_apron(*coord, &mut apron);
        let mut values = vec![0.0; BRICK_VOXELS];
        for (index, value) in values.iter_mut().enumerate() {
            let (x, y, z) = unindex(index);
            let was = apron.get(x + 1, y + 1, z + 1);
            if !in_band(was) {
                *value = was;
                continue;
            }
            let at_surface =
                beside(&apron, index).into_iter().any(|there| inside(there) != inside(was));
            let gradient = seed_gradient(&apron, x, y, z);
            *value = if at_surface && gradient > f32::EPSILON {
                keep_sign(was, (was.abs() / gradient).min(NARROW_BAND))
            } else {
                keep_sign(was, OUTSIDE)
            };
        }
        let mut brick = Brick::dense_filled(0.0);
        brick.make_dense().copy_from_slice(&values);
        staged.push((*coord, brick));
    }
    for (coord, brick) in staged {
        volume.insert_brick(coord, brick);
    }

    let mut corrected = 0;
    for _ in 0..NARROW_BAND as usize + 1 {
        let mut moved = 0;
        for colour in 0..8 {
            for coord in &coords {
                let v = coord.0;
                if (v.x & 1) | ((v.y & 1) << 1) | ((v.z & 1) << 2) != colour {
                    continue;
                }
                volume.gather_apron(*coord, &mut apron);
                let before: Vec<f32> = (0..BRICK_VOXELS)
                    .map(|index| {
                        let (x, y, z) = unindex(index);
                        apron.get(x + 1, y + 1, z + 1)
                    })
                    .collect();
                for sweep in 0..SWEEPS {
                    if sweep_all(&mut apron, sweep) == 0 {
                        break;
                    }
                }
                let after: Vec<f32> = (0..BRICK_VOXELS)
                    .map(|index| {
                        let (x, y, z) = unindex(index);
                        keep_sign(before[index], apron.get(x + 1, y + 1, z + 1).abs())
                    })
                    .collect();
                moved +=
                    before.iter().zip(&after).filter(|(a, b)| (*a - *b).abs() > SETTLED).count();
                volume.insert_brick(*coord, brick_of(&after));
            }
        }
        corrected += moved;
        if moved == 0 {
            break;
        }
    }
    corrected
}

/// Every voxel of the brick once, in the order of one of the eight diagonals.
fn sweep_all(apron: &mut ApronBuffer, sweep: usize) -> usize {
    let along = |back: bool, step: usize| if back { BRICK_DIM - 1 - step } else { step };
    let mut lowered = 0;
    for step in 0..BRICK_VOXELS {
        let (x, y, z) = unindex(step);
        let (x, y, z) =
            (along(sweep & 1 != 0, x), along(sweep & 2 != 0, y), along(sweep & 4 != 0, z));
        let near = beside(apron, x + y * BRICK_DIM + z * BRICK_DIM * BRICK_DIM).map(f32::abs);
        let candidate = godunov(near[0].min(near[1]), near[2].min(near[3]), near[4].min(near[5]));
        let at = crate::brick::apron_index(x + 1, y + 1, z + 1);
        let value = &mut apron.samples_mut()[at];
        if candidate < value.abs() {
            if value.abs() - candidate > SETTLED {
                lowered += 1;
            }
            *value = candidate;
        }
    }
    lowered
}

/// The worst drift, a voxel at a time.
fn drift(volume: &Volume) -> f32 {
    let mut apron = ApronBuffer::new();
    let mut worst: f32 = 0.0;
    for coord in volume.brick_coords() {
        if !matches!(volume.brick(coord), Some(Brick::Dense(_))) {
            continue;
        }
        volume.gather_apron(coord, &mut apron);
        for index in 0..BRICK_VOXELS {
            let (x, y, z) = unindex(index);
            let near = beside(&apron, index);
            if in_band(apron.get(x + 1, y + 1, z + 1)) && near.into_iter().all(in_band) {
                let length = 0.5
                    * Vec3::new(near[1] - near[0], near[3] - near[2], near[5] - near[4]).length();
                worst = worst.max((length - 1.0).abs());
            }
        }
    }
    worst
}

/// The pass on one thread and on several gives the field the plain one gives,
/// to the bit and to the brick, and moves as many voxels.
fn agrees(body: impl Fn() -> Volume, what: &str) {
    let mut plain = body();
    let corrected = redistance(&mut plain);
    for threads in [1, 4] {
        let mut volume = body();
        let report = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .expect("a pool")
            .install(|| volume.redistance())
            .expect("the fixture needs the pass");
        assert_eq!(report.corrected, corrected, "{what}, on {threads}: other voxels moved");
        assert_same_bits(&plain, &volume, &format!("{what}, on {threads} threads"));
    }
}

/// A ball whose distances are `slope` times what they should be, in voxels.
fn ball(centre: Vec3, radius: f32, slope: f32) -> impl Fn(IVec3) -> f32 + Copy {
    move |voxel| (voxel.as_vec3().distance(centre) - radius) * slope
}

#[test]
fn a_ball_across_eight_bricks_comes_out_as_it_did() {
    agrees(|| body_of(-1..=0, ball(Vec3::new(0.3, -2.0, 1.1), 14.0, 0.5)), "a ball");
}

/// Two surfaces a voxel and a half apart, on a slant across eight bricks: every
/// voxel between them is in the band of both.
#[test]
fn a_thin_wall_comes_out_as_it_did() {
    let normal = Vec3::new(0.48, 0.6, 0.64);
    let wall = move |voxel: IVec3| ((voxel.as_vec3().dot(normal) - 0.4).abs() - 0.75) * 0.6;
    agrees(|| body_of(-1..=0, wall), "a wall");
}

/// One voxel in four holds a value drawn from -1 to 1 and the rest hold the end
/// of the band. The seed is one whose field comes out another when either end of a
/// row is left out of what `sweep::take_in` takes over any one of the six faces.
/// The other bodies here see such an end lost over +X, +Y and +Z, and none of them
/// sees it over -X, -Y or -Z.
#[test]
fn every_end_of_a_row_is_handed_over_every_face() {
    let body = || {
        let noise = RefCell::new(Noise::seeded(13));
        body_of(-1..=0, |_| {
            let drawn = noise.borrow_mut().next();
            if drawn.is_multiple_of(4) {
                (drawn >> 40) as f32 / (1 << 23) as f32 - 1.0
            } else {
                OUTSIDE
            }
        })
    };
    agrees(body, "noise");
}

/// A body that is one brick, with nothing stored round it.
#[test]
fn a_body_of_one_brick_comes_out_as_it_did() {
    agrees(|| body_of(0..=0, ball(Vec3::splat(15.0), 14.5, 0.4)), "one brick");
}

/// Two surfaces with a brick between them that has neither in it, only
/// distances from both. It has nothing to work out until its neighbours have
/// moved: the first of them is solved before it in the same round and the other
/// after it, so its voxels move in the first round and again in the second.
/// Then the same with each surface next to the face, where the brick's first
/// voxels are marked by the seeds of its neighbours and by nothing else.
#[test]
fn a_brick_with_no_surface_is_solved_in_the_round_its_neighbour_moves() {
    for (left, over) in [(29.6, 33.6), (30.6, 32.6)] {
        let corner = move |voxel: IVec3| {
            let voxel = voxel.as_vec3();
            (voxel.x - left).min(over - voxel.y) * 0.5
        };
        agrees(|| body_of(0..=1, corner), "a brick between two surfaces");
    }
}

/// A brick that held distances, all of them too short, holds nothing but the
/// end of the band when they are put back, and is a tile again.
#[test]
fn a_brick_left_flat_is_a_tile() {
    let body = || body_of(0..=1, |voxel| (voxel.x as f32 - 20.4) * 0.2);
    let beyond = BrickCoord(IVec3::X);
    assert!(matches!(body().brick(beyond), Some(Brick::Dense(_))), "the fixture has no distances");
    let mut volume = body();
    volume.redistance().expect("the fixture needs the pass");
    assert!(matches!(volume.brick(beyond), Some(Brick::Uniform(OUTSIDE))), "it stayed dense");
    agrees(body, "a brick left flat");
}

/// The question before the pass is of [`GRADIENT_TOLERANCE`], over and under.
#[test]
fn the_pass_runs_from_the_tolerance_on() {
    let body = |slope: f32| body_of(0..=0, move |voxel| (voxel.x as f32 - 15.4) * slope);
    for (slope, needed) in [(0.88, true), (0.92, false), (1.08, false), (1.12, true)] {
        assert_eq!(body(slope).redistance().is_some(), needed, "a slope of {slope}");
    }
}

/// A tile that holds a distance and not an end of the band is never solved, and
/// is still a neighbour to solve from.
#[test]
fn a_tile_in_the_band_is_solved_from() {
    let body = || {
        let mut volume = body_of(0..=0, ball(Vec3::splat(15.0), 6.0, 0.4));
        for step in FACES {
            volume.insert_brick(BrickCoord(step), Brick::Uniform(1.25));
        }
        volume
    };
    let mut with = body();
    with.redistance().expect("the fixture needs the pass");
    for corner in [IVec3::new(0, 9, 9), IVec3::new(9, 31, 9), IVec3::new(9, 9, 31)] {
        assert!(with.sample_voxel(corner) < OUTSIDE, "nothing came from the tile at {corner}");
    }
    agrees(body, "tiles in the band");
}

/// The pass goes to the voxels that can move and not to all there are.
#[test]
fn the_sweeps_go_only_to_voxels_that_can_move() {
    let mut volume = body_of(-1..=0, ball(Vec3::ZERO, 14.0, 0.5));
    let (report, tally) = counted(|| volume.redistance().expect("the fixture needs the pass"));
    let band = volume
        .brick_coords()
        .filter_map(|coord| match volume.brick(coord) {
            Some(Brick::Dense(data)) => Some(data.iter().filter(|value| in_band(**value)).count()),
            _ => None,
        })
        .sum::<usize>();
    let visited = tally.visited_in(Grid::Field) as usize;
    // 2.9 times the band when this was written. All the voxels there are, once,
    // is 17.6 times.
    assert!(
        visited < 4 * band,
        "{visited} voxels were worked out for a band of {band}, in {} bricks",
        report.bricks
    );
}

/// A distance a voxel may have beside it, or none yet.
fn a_neighbour() -> impl Strategy<Value = f32> {
    prop_oneof![4 => float_in(0.0..4.0), 1 => Just(f32::INFINITY)]
}

proptest! {
    /// The pass and the ways of Smooth share the arithmetic of one voxel, so
    /// neither can judge it. The equation does: the squares of how far the
    /// answer is past each neighbour nearer than it come to one, and which
    /// neighbour is along which axis is nothing to it.
    #[test]
    fn a_voxel_is_one_from_the_neighbours_nearer_than_it(
        a in a_neighbour(), b in a_neighbour(), c in a_neighbour(),
    ) {
        let solved = godunov(a, b, c);
        for other in [(a, c, b), (b, a, c), (b, c, a), (c, a, b), (c, b, a)] {
            prop_assert_eq!(solved.to_bits(), godunov(other.0, other.1, other.2).to_bits());
        }
        if [a, b, c].iter().all(|beside| beside.is_infinite()) {
            prop_assert_eq!(solved, f32::INFINITY);
        } else {
            let past = |beside: f32| (solved - beside).max(0.0).powi(2);
            let squares = past(a) + past(b) + past(c);
            prop_assert!((squares - 1.0).abs() < 1.0e-3, "{solved}: {squares}");
        }
    }
}

fn blob() -> impl Strategy<Value = (Vec3, f32, f32)> {
    let across = || -18.0f32..18.0;
    ((across(), across(), across()).prop_map(Vec3::from), 1.0f32..15.0, float_in(0.2..2.5))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8))]

    /// Whatever the balls, how steep each is and how they meet: the same field
    /// to the bit, and the same drift measured before it.
    #[test]
    fn any_body_comes_out_as_it_did(blobs in prop::collection::vec(blob(), 1..4)) {
        let body = || body_of(-1..=0, |voxel| {
            blobs
                .iter()
                .map(|(centre, radius, slope)| ball(*centre, *radius, *slope)(voxel))
                .fold(f32::INFINITY, f32::min)
        });
        let worst = drift(&body());
        prop_assert_eq!(body().gradient_drift().to_bits(), worst.to_bits());
        if worst > GRADIENT_TOLERANCE {
            agrees(body, "blobs");
        } else {
            prop_assert_eq!(body().redistance(), None);
        }
    }
}
