// SPDX-License-Identifier: AGPL-3.0-only

//! That passing over the triangles that are surely farther changes nothing.

use proptest::prelude::*;

use super::*;
use crate::testing::float_in;

/// Up to a brick and a bit across, whole voxels as often as not, where
/// distances tie; three of them a triangle, which may be a speck, a sliver
/// or right across the brick.
fn triangle() -> impl Strategy<Value = [Vec3; 3]> {
    let corner = (float_in(-3.0..35.0), float_in(-3.0..35.0), float_in(-3.0..35.0));
    let side = (float_in(-1.0..1.0), float_in(-1.0..1.0), float_in(-1.0..1.0));
    let long = prop::sample::select(vec![0.01_f32, 1.0, 6.0, 40.0]);
    (corner, [side.clone(), side], long.clone(), long, any::<bool>()).prop_map(
        |(corner, [one, other], long, wide, whole)| {
            let corner = Vec3::from(corner);
            let made = [corner, corner + Vec3::from(one) * long, corner + Vec3::from(other) * wide];
            if whole { made.map(Vec3::round) } else { made }
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// A voxel holds its distance from the nearest of all the triangles, to
    /// the bit, however many of them were not asked.
    #[test]
    fn a_voxel_holds_the_distance_of_the_nearest_triangle(
        corners in prop::collection::vec(triangle(), 1..14),
        voxel_size in prop::sample::select(vec![0.03_f32, 0.25, 0.7]),
    ) {
        let corners: Corners =
            corners.into_iter().map(|triangle| triangle.map(|at| at * voxel_size)).collect();
        let coord = BrickCoord(IVec3::ZERO);
        let sign =
            SignField::build(&corners, coord.origin(), coord.max_voxel(), voxel_size, false);
        let all: Vec<u32> = (0..corners.len() as u32).collect();
        let flips = std::sync::atomic::AtomicUsize::new(0);
        let filled = fill_brick(coord, &all, &corners, &sign, voxel_size, &flips);
        // No brick where none of them comes near this one.
        let mut brick = filled.map_or(Brick::Uniform(OUTSIDE), |(_, brick)| brick);
        let held = brick.make_dense();
        for z in (0..BRICK_DIM).step_by(3) {
            for y in (0..BRICK_DIM).step_by(3) {
                for x in (0..BRICK_DIM).step_by(3) {
                    let at = IVec3::new(x as i32, y as i32, z as i32).as_vec3() * voxel_size;
                    let nearest = corners
                        .iter()
                        .map(|triangle| point_triangle_distance_squared(at, triangle))
                        .fold(f32::INFINITY, f32::min);
                    let nearest = (nearest.sqrt() / voxel_size).min(OUTSIDE);
                    let value = held[brick_index(x, y, z)];
                    // Nought is held a little to the inside.
                    prop_assert!(
                        value.abs() == nearest || (nearest == 0.0 && value.abs() < 2.0e-5),
                        "{x} {y} {z} holds {value}, and the nearest is {nearest} away"
                    );
                }
            }
        }
    }
}
