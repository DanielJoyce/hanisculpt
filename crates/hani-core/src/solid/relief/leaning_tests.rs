// SPDX-License-Identifier: AGPL-3.0-only

//! What is held of a map whose shape leans out past its square (issue 670):
//! it is solid there wherever the shape is, and only there.

use glam::{IVec3, Mat3, Vec2, Vec3};
use proptest::prelude::*;

use super::*;
use crate::testing::{assert_same_bits, float_in};

/// The middle of the top of [`flat`].
pub(super) const MIDDLE: Vec3 = Vec3::new(64.0, 64.0, 31.5);

/// Half of a stamp of 64 voxels across.
pub(super) const HALF: f32 = 32.0;

/// A slab with a flat top.
pub(super) fn flat() -> Volume {
    slab(0, 127)
}

/// A slab with the top of [`flat`], whose lowest voxel is `floor` up and
/// which ends `end` voxels along X.
pub(super) fn slab(floor: i32, end: i32) -> Volume {
    let mut volume = Volume::new(1.0);
    let (lo, hi) = (IVec3::new(0, 0, floor), IVec3::new(end, 127, 63));
    volume.edit_voxels(lo, hi, |_, position, _| (position.z - MIDDLE.z).clamp(INSIDE, OUTSIDE));
    volume
}

/// A ball under [`MIDDLE`], which falls away by a voxel in ten at the edge
/// of a stamp there and by more past it.
fn ball() -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(MIDDLE - Vec3::Z * 60.0, 60.0);
    volume
}

/// A few bumps, each where it is on the square and how wide, and moved its
/// own way: up, down, and leaning.
pub(super) fn bumps(drawn: &[([f32; 3], [f32; 3])]) -> VectorMap {
    VectorMap::from_fn(33, |u, v| {
        drawn
            .iter()
            .map(|([x, y, wide], way)| {
                let off = ((u - x).powi(2) + (v - y).powi(2)).sqrt() / wide;
                Vec3::from_array(*way) * (1.0 - off).max(0.0)
            })
            .sum()
    })
}

/// The bump of issue 670: at u 0.7, leaning 0.9 and rising 0.9.
pub(super) fn leaning() -> VectorMap {
    bumps(&[([0.7, 0.0, 1.0], [0.9, 0.0, 0.9])])
}

/// A ball held out past the square, half of it under the line of the
/// surface: its middle is 1.75 half-widths from the square's.
pub(super) fn held_out() -> VectorMap {
    VectorMap::from_fn(129, |u, v| {
        let flat = Vec2::new(u - 0.4, v);
        let share = 1.0 - flat.length() / 0.5;
        if share <= 0.0 {
            return Vec3::ZERO;
        }
        let around = flat.normalize_or(Vec2::X);
        // The outer rings are drawn in to the near end of the ball, and the
        // others go round it to the far end.
        let point = if share < 0.3 {
            let foot = Vec3::new(u, v, 0.0);
            foot.lerp(Vec3::new(1.3, 0.0, 0.0), share / 0.3)
        } else {
            let turn = (share - 0.3) / 0.7 * std::f32::consts::PI;
            let ring = turn.sin() * 0.45;
            Vec3::new(1.75 - 0.45 * turn.cos(), ring * around.y, -ring * around.x)
        };
        point - Vec3::new(u, v, 0.0)
    })
}

pub(super) fn relief_of(map: &VectorMap) -> Relief {
    Relief::for_small_stamps(map).expect("a shape")
}

/// `volume` with `relief` set down at each of `seats` in one open stroke,
/// each a middle and a frame, and every voxel past the edge of all of the
/// squares held to the rule. How many of them are deep in the shape.
///
/// The shape is what the level says it is, over the surface, and nothing
/// else is solid that was not: past the edge a voxel is solid if it was, or
/// if it is in the shape of one of the stamps. Where the plate is, farther
/// under the surface than the band, it is as it was, to the bit.
fn held_past_the_edge(
    volume: &mut Volume,
    relief: &Relief,
    seats: &[(Vec3, Mat3)],
    half: f32,
    turned: bool,
) -> usize {
    volume.begin_stroke();
    let heights: Vec<Heights> = (seats.iter())
        .map(|(middle, frame)| Heights::under(volume, relief, *middle, *frame, half))
        .collect();
    let stamps: Vec<Draped<'_>> = (seats.iter().zip(&heights))
        .map(|((middle, frame), heights)| {
            Draped::on(relief, heights, *middle, *frame, half, 1.0, turned).expect("a stamp")
        })
        .collect();
    let (mut lo, mut hi) = (IVec3::MAX, IVec3::MIN);
    for stamp in &stamps {
        let (low, high) = stamp.reach(volume).expect("a frame");
        (lo, hi) = (lo.min(low), hi.max(high));
    }
    let (mut before, mut after) = (FieldRegion::new(), FieldRegion::new());
    volume.snapshot(lo, hi, &mut before);
    let mut join = Join::new();
    // The displacement alone: a crumb of the shape that does not reach the
    // body is taken off after it (`solid/loose.rs`).
    for stamp in &stamps {
        join.displace(volume, stamp).expect("a stamp this size fits");
    }
    volume.snapshot(lo, hi, &mut after);

    let mut deep = 0;
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let voxel = IVec3::new(x, y, z);
                let locals = || stamps.iter().map(|stamp| (stamp, stamp.local(voxel.as_vec3())));
                if locals().any(|(_, local)| local.truncate().abs().max_element() <= 1.0) {
                    continue;
                }
                let (was, is) = (before.get(voxel), after.get(voxel));
                // Whether every stamp is to leave the voxel as it was, and
                // the shape's field there: the least of the stamps'.
                let (mut left, mut shape) = (true, OUTSIDE);
                for (stamp, local) in locals() {
                    let over = local.z - stamp.heights.at(local.x, local.y).0;
                    let (low, high) = stamp.span();
                    let far = local.truncate().abs().max_element() > stamp.wide();
                    if turned || far || over < low - MARGIN || over > high + MARGIN {
                        continue;
                    }
                    let voxels = stamp.level.across as f32 * 0.5;
                    let plate = over * voxels;
                    // How far it is past the plate's side.
                    let past =
                        (local.truncate().abs().max_element() - 1.0) * voxels - PLATE_PAST as f32;
                    left &= plate.max(past) <= INSIDE;
                    if plate.max(past) > 0.0 {
                        shape = shape.min(stamp.held(local, over));
                    } else if plate.max(past) > INSIDE {
                        // Just inside the plate the field may be the
                        // plate's or the shape's: nothing is said of it.
                        shape = f32::NAN;
                        break;
                    }
                }
                if left {
                    assert_eq!(is.to_bits(), was.to_bits(), "{voxel} was {was} and is {is}");
                } else if shape.abs() > 0.01 {
                    let solid = was < 0.0 || shape < 0.0;
                    assert_eq!(is < 0.0, solid, "{voxel}: {is}, was {was}, the shape {shape}");
                    deep += usize::from(shape <= INSIDE + 1.0e-3);
                }
            }
        }
    }
    deep
}

/// The ticket's own bump, stamped 64 voxels across: four voxels past the
/// edge the column went solid, then air for ten voxels, then solid again.
#[test]
fn a_shape_that_leans_past_its_square_is_solid_through() {
    let relief = relief_of(&leaning());
    let mut volume = flat();
    let deep = held_past_the_edge(&mut volume, &relief, &[(MIDDLE, Mat3::IDENTITY)], HALF, false);
    assert!(deep > 1000, "only {deep} voxels past the edge are deep in the shape");
    let edge = MIDDLE.x as i32 + HALF as i32;
    let solid: Vec<bool> =
        (32..70).map(|z| volume.sample_voxel(IVec3::new(edge + 4, 64, z)) < 0.0).collect();
    // Air under the lean, where it hangs over the slab, and then the shape,
    // once and all through.
    let runs: Vec<usize> = (solid.chunk_by(|a, b| a == b)).map(<[bool]>::len).collect();
    assert!(!solid[0] && runs.len() == 3, "the column is not one run: {solid:?}");
    assert!(runs[1] > 15, "the column is {} voxels thick", runs[1]);
}

/// The rule for each way a shape may lean, on a flat, on a slab thinner than
/// the plate is deep and on one that ends short of the square's edge (the
/// plate is solid there and the shape is not), and on a ball.
///
/// Three seconds of processor time: nine maps made shapes, and every voxel
/// of the box of 36 stamps held to the rule.
#[test]
fn a_shape_is_solid_past_its_square_however_it_leans() {
    let maps = [
        ("the ticket's", leaning(), true),
        ("past a corner", bumps(&[([0.6, 0.6, 0.6], [0.8, 0.8, 0.7])]), true),
        ("over the square and the next edge", bumps(&[([-0.1, 0.0, 0.85], [2.4, 0.0, 1.2])]), true),
        (
            "two that meet",
            bumps(&[([0.6, 0.4, 0.5], [0.8, -0.4, 0.7]), ([0.6, -0.4, 0.5], [0.8, 0.4, 0.7])]),
            true,
        ),
        (
            "over itself and down to the surface again",
            VectorMap::from_fn(65, |u, v| {
                let turn = (1.0 - Vec2::new(u - 0.5, v).length() / 0.5).max(0.0) * 3.6;
                Vec3::new(0.5 * (1.0 - turn.cos()), 0.0, 0.6 * turn.sin())
            }),
            true,
        ),
        (
            "with a pit beside it",
            bumps(&[([0.6, 0.0, 0.5], [0.8, 0.0, 0.7]), ([-0.3, 0.0, 0.5], [0.0, 0.0, -0.5])]),
            true,
        ),
        ("held out past the plate", held_out(), true),
        ("all of it, to a cliff", VectorMap::from_fn(33, |_, _| Vec3::new(0.4, 0.0, 0.5)), true),
        ("not at all, to a cliff", VectorMap::from_fn(33, |_, _| Vec3::Z * 0.5), false),
    ];
    type Body = (&'static str, fn() -> Volume);
    let bodies: [Body; 4] = [
        ("a flat", flat),
        ("thin", || slab(29, 127)),
        ("ending", || slab(0, 84)),
        ("a ball", ball),
    ];
    maps.par_iter().for_each(|(way, map, leans)| {
        let relief = relief_of(map);
        for (on, body) in bodies {
            let seat = (MIDDLE, Mat3::IDENTITY);
            let deep = held_past_the_edge(&mut body(), &relief, &[seat], HALF, false);
            println!("{way}, on {on}: {deep} voxels past the edge are deep in the shape");
            assert_eq!(deep > 0, *leans, "{way}, on {on}: {deep} deep past the edge");
        }
    });
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    /// Whatever leans, wherever on a ball it is set down and however turned,
    /// with a twin in the mirror or without: past the squares it is solid
    /// where the shape is and nowhere else, and turned inside out it does
    /// nothing there. Undone, the body is as it was.
    ///
    /// Under three seconds of processor time: twelve maps, each made a shape
    /// at two sizes, and every voxel of its stamps' box held to the rule.
    #[test]
    fn whatever_leans_is_solid_past_the_square_and_undone_whole(
        drawn in prop::collection::vec(
            (
                [float_in(-0.8..0.8), float_in(-0.8..0.8), float_in(0.4..1.0)],
                [float_in(-1.2..1.2), float_in(-1.2..1.2), float_in(-0.3..1.0)],
            ),
            1..3,
        ),
        way in [float_in(-1.0..1.0), float_in(-1.0..1.0), float_in(-1.0..1.0)],
        twist in float_in(0.0..6.3),
        half in float_in(16.0..34.0),
        twin in any::<bool>(),
        turned in prop::bool::weighted(0.2),
    ) {
        let Ok(relief) = Relief::for_small_stamps(&bumps(&drawn)) else {
            return Ok(());
        };
        let centre = MIDDLE - Vec3::Z * 60.0;
        let out = Vec3::from_array(way).normalize_or(Vec3::Y);
        let across = Mat3::from_axis_angle(out, twist) * out.any_orthonormal_vector();
        let frame = Mat3::from_cols(across, out.cross(across), out);
        let mirror = Mat3::from_diagonal(Vec3::new(-1.0, 1.0, 1.0));
        let mut seats = vec![(centre + out * 60.0, frame)];
        if twin {
            seats.push((centre + mirror * out * 60.0, mirror * frame));
        }
        let (untouched, mut volume) = (ball(), ball());
        held_past_the_edge(&mut volume, &relief, &seats, half, turned);
        if let Some(edit) = volume.end_stroke() {
            volume.apply_edit(edit);
        }
        assert_same_bits(&volume, &untouched, "stamped and undone");
    }
}
