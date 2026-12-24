// SPDX-License-Identifier: AGPL-3.0-only

//! What is held of a map stamped where the model ends inside its square
//! (issue 707): its ground goes on there, and the shape is whole.

use glam::{IVec3, Mat3, Vec2, Vec3};

use super::leaning_tests::{HALF, MIDDLE, bumps, flat, leaning, relief_of, slab};
use super::*;
use crate::testing::assert_same_bits;

/// `volume` with `map` set down on it at [`MIDDLE`], the stroke still open.
fn stamped(mut volume: Volume, relief: &Relief, turned: bool) -> Volume {
    volume.begin_stroke();
    let heights = Heights::under(&volume, relief, MIDDLE, Mat3::IDENTITY, HALF);
    let stamp =
        Draped::on(relief, &heights, MIDDLE, Mat3::IDENTITY, HALF, 1.0, turned).expect("a stamp");
    Join::new().stamp(&mut volume, &stamp).expect("a stamp this size fits");
    volume
}

/// Voxels from the lowest to the highest a stamp of these tests writes.
fn voxels() -> impl Iterator<Item = IVec3> {
    let across = |z| (0..128).flat_map(move |y| (0..128).map(move |x| IVec3::new(x, y, z)));
    (-40..80).flat_map(across)
}

/// How many voxels there are in each piece of `volume` that is solid.
fn pieces(volume: &Volume) -> Vec<usize> {
    let mut left: std::collections::HashSet<IVec3> =
        voxels().filter(|voxel| volume.sample_voxel(*voxel) < 0.0).collect();
    let mut found = Vec::new();
    while let Some(first) = left.iter().next().copied() {
        left.remove(&first);
        let (mut reached, mut count) = (vec![first], 0);
        while let Some(voxel) = reached.pop() {
            count += 1;
            for step in IVec3::AXES {
                reached.extend([voxel + step, voxel - step].iter().filter(|at| left.remove(at)));
            }
        }
        found.push(count);
    }
    found
}

/// On a slab that ends inside the square a map is what it is on one that
/// goes on: over the line of its top everywhere, and in the slab as far as
/// it goes. Past its end nothing is set down more than two voxels under
/// that line, and what there is is one piece with the slab. The ticket's
/// bump stood on a second ground half a square down, and so did a dome that
/// does not lean.
///
/// About 6 s of processor time, 2 s of the clock on 4 processors: each way a
/// map can be raised over an end is one of the maps, and each of 48 stamps
/// is read voxel by voxel.
#[test]
fn a_map_over_the_end_of_a_slab_is_what_it_is_on_one_that_goes_on() {
    let maps = [
        ("the bump that leans", leaning()),
        ("a dome", bumps(&[([0.0, 0.0, 1.0], [0.0, 0.0, 0.6])])),
        ("the stud", BuiltInMap::Stud.map()),
        ("the shingle", BuiltInMap::Shingle.map()),
        (
            "a bump and a pit",
            bumps(&[([0.3, 0.3, 0.6], [0.3, 0.0, 0.6]), ([-0.4, -0.4, 0.5], [0.0, 0.0, -0.5])]),
        ),
        ("a cliff", VectorMap::from_fn(33, |_, _| Vec3::Z * 0.4)),
    ];
    maps.par_iter().for_each(|(way, map)| {
        let relief = relief_of(map);
        for turned in [false, true] {
            let whole = stamped(flat(), &relief, turned);
            for (floor, end) in [(0, 84), (0, 70), (20, 58)] {
                let said = format!("{way}, turned {turned}, on a slab from {floor} to {end}");
                let found = stamped(slab(floor, end), &relief, turned);
                for voxel in voxels() {
                    let (is, there) = (found.sample_voxel(voxel), whole.sample_voxel(voxel));
                    let (over, off) = (voxel.z as f32 - MIDDLE.z, voxel.x > end);
                    if over > 1.0 || (over > 0.0 && !off) || (voxel.x < end && voxel.z > floor + 3)
                    {
                        // The surfaces may part by the rounding of a height.
                        assert!(
                            (is < 0.0) == (there < 0.0) || is.abs().max(there.abs()) < 0.01,
                            "{said}: {voxel} is {is}, and {there} where the slab goes on"
                        );
                    } else if off && over > 0.0 {
                        // Off the slab a rise of less than a voxel is none.
                        assert!(is >= 0.0 || there < 0.0, "{said}: {voxel} is {is}");
                    } else if off && over < -2.0 {
                        assert!(is >= 0.0, "{said}: {voxel} is solid under the line: {is}");
                    }
                }
                let pieces = pieces(&found);
                assert_eq!(pieces.len(), 1, "{said}: in pieces of {pieces:?}");
            }
        }
    });
}

/// Where a map does nothing nothing is set down past the end of a model, not
/// a sheet of its ground: beside a small bump over the end, to the bit.
#[test]
fn nothing_is_set_down_past_the_end_where_the_map_does_nothing() {
    let at = Vec2::new(0.2, 0.1);
    let relief = relief_of(&bumps(&[([at.x, at.y, 0.4], [0.0, 0.0, 0.5])]));
    let (was, found) = (slab(0, 70), stamped(slab(0, 70), &relief, false));
    let mut changed = 0;
    for voxel in voxels() {
        let flat = (voxel.as_vec3() - MIDDLE).truncate() / HALF;
        // A texel of the map and the band past the bump.
        if flat.distance(at) > 0.4 + 0.0625 * 1.5 + 0.1 {
            let (was, is) = (was.sample_voxel(voxel), found.sample_voxel(voxel));
            assert_eq!(is.to_bits(), was.to_bits(), "{voxel} was {was} and is {is}");
        } else {
            changed += usize::from(voxel.x > 72 && found.sample_voxel(voxel) < 0.0);
        }
    }
    assert!(changed > 500, "the bump is only {changed} voxels past the end");
}

/// A bump as wide as the square, clipped to a cliff at its rim, on a ball
/// that does not reach the corners of the square: one piece. It left two
/// crumbs of 18 voxels by the corners, half a square down.
#[test]
fn a_map_wider_than_the_ball_it_is_on_leaves_no_crumb() {
    let ball = || {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(MIDDLE - Vec3::Z * 40.0, 40.0);
        volume
    };
    for map in [leaning(), BuiltInMap::Stud.map(), VectorMap::from_fn(33, |_, _| Vec3::Z * 0.4)] {
        let found = stamped(ball(), &relief_of(&map), false);
        let pieces = pieces(&found);
        assert_eq!(pieces.len(), 1, "{pieces:?}");
    }
}

/// The ground goes on from the heights beside it, ring by ring, and no
/// height that was found is touched. With a surface under every point there
/// is none that is bare, and on nothing at all every one is as far down as
/// was looked, as it was.
#[test]
fn the_ground_goes_on_where_the_model_ends() {
    let relief = relief_of(&leaning());
    let under = |volume: &Volume| Heights::under(volume, &relief, MIDDLE, Mat3::IDENTITY, HALF);
    let ending = under(&slab(0, 70));
    assert!(ending.bare.contains(&true) && ending.bare.contains(&false));
    assert!(ending.values.iter().all(|height| height.abs() < 1.0e-3), "{:?}", ending.values);
    // The box a stamp is held to is as it was measured.
    assert_eq!(ending.span.0, -1.0);
    let whole = under(&flat());
    // The slab ends short of how far the bump leans, and not of the square.
    assert!(!whole.ends(0.9, 0.0) && ending.ends(0.9, 0.0) && !ending.ends(-0.5, 0.0));
    assert!(under(&Volume::new(1.0)).values.iter().all(|height| *height == -1.0));
}

/// Undone, a stamp over the end of a model is gone to the bit.
#[test]
fn a_map_over_the_end_is_undone_whole() {
    let mut found = stamped(slab(0, 70), &relief_of(&leaning()), false);
    if let Some(edit) = found.end_stroke() {
        found.apply_edit(edit);
    }
    assert_same_bits(&found, &slab(0, 70), "stamped over the end and undone");
}
