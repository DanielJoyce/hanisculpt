// SPDX-License-Identifier: AGPL-3.0-only

//! Which way the blurred surface lies from a cell of the copy, however far
//! the cell is from it (issue 274).
//!
//! The blur is of a field clamped three voxels from its surface, so its own
//! gradient says which way the blurred surface lies only as far from it as
//! the blur reaches: the band and the Gaussian's kernel. Past that the blur
//! holds nothing of the ground a lump stands on. All of its gradient there
//! is the lump's own, and points out of the lump's sides as the lump's own
//! normal does. Smooth read that as the way to the blurred surface, so the
//! sides of a lump taller than the reach came in as fast as its top came
//! down, and a lump taller than half its width became a needle and went
//! whole.
//!
//! So the way is not read from the blur's gradient. Where the blur changes
//! sign between two cells is the blurred surface. The distance to it is
//! carried out from there over every cell kept, by the sweeps
//! [`Volume::redistance`](crate::volume::Volume::redistance) makes of a
//! body's own band ([`godunov`]), and the way is that distance's gradient:
//! up, over ground, at any height.
//!
//! The distance itself is coarse: a cell is two voxels or more and the
//! sweeps are right to the first power of it. So what a stamp moves by is
//! still read from the blur's value over its gradient, which is right near
//! the blurred surface, and the distance is asked only which way.
//!
//! Tried with it and dropped: a pace for each cell, one over how far the
//! field's surface stands from the blurred one near it, so that a lump kept
//! its shape as it came down. The rule the lump tests state held as well
//! without it (the most a lump lost in a frame was 0.39 of its height with
//! it and 0.40 without, measured by `lumps_tests.rs`), and with it rough
//! ground came smooth at about a third of the pace.

use glam::{IVec3, Vec3};

use crate::redistance::godunov;

/// How the grid is swept: once each of the eight ways. A distance from a
/// surface with nothing in the way is whole after one round; behind a
/// corner it is long, which turns the way a little there and no more.
const WAYS: usize = 8;

/// A way shorter than this is none: a cell as far from two parts of the
/// blurred surface as from one, where the two ways cancel.
const NO_WAY: f32 = 1.0e-6;

/// The distance from each kept cell of `blurred` to where the blur changes
/// sign, in cells and with the blur's own sign, into `distance`: the cells
/// `keep` in from each face of the grid, which are those the blur made.
/// Whether the blur changes sign anywhere among them; where it does not,
/// `distance` says nothing.
pub(super) fn distances(blurred: &[f32], dims: IVec3, keep: i32, distance: &mut Vec<f32>) -> bool {
    let count = (dims.x * dims.y * dims.z) as usize;
    distance.clear();
    distance.resize(count, f32::INFINITY);
    // The cells a neighbour of which has come nearer since they were solved.
    let mut stale = vec![false; count];
    debug_assert!(keep > 0, "a kept cell has a neighbour each way");
    let row = dims.x as usize;
    let plane = (dims.x * dims.y) as usize;
    let by = [1, row, plane];
    let (lo, hi) = (IVec3::splat(keep), dims - IVec3::splat(keep));
    let index = |cell: IVec3| cell.x as usize + cell.y as usize * row + cell.z as usize * plane;

    // The cells beside the blurred surface: how far along each axis the
    // blur comes to nothing between a cell and its neighbour, read as a
    // line between the two, and the distance to a plane that far along
    // each axis.
    let mut any = false;
    for z in lo.z..hi.z {
        for y in lo.y..hi.y {
            for x in lo.x..hi.x {
                let cell = IVec3::new(x, y, z);
                let at = index(cell);
                let here = blurred[at];
                let mut inverse_squares = 0.0_f32;
                for axis in 0..3 {
                    let mut nearest = f32::INFINITY;
                    if cell[axis] > lo[axis] {
                        nearest = nearest.min(crossing(here, blurred[at - by[axis]]));
                    }
                    if cell[axis] + 1 < hi[axis] {
                        nearest = nearest.min(crossing(here, blurred[at + by[axis]]));
                    }
                    if nearest.is_finite() {
                        // A cell on the surface is nothing from it.
                        let nearest = nearest.max(1.0e-3);
                        inverse_squares += 1.0 / (nearest * nearest);
                    }
                }
                if inverse_squares > 0.0 {
                    distance[at] = 1.0 / inverse_squares.sqrt();
                    for by in by {
                        stale[at - by] = true;
                        stale[at + by] = true;
                    }
                    any = true;
                }
            }
        }
    }
    if !any {
        return false;
    }

    // Out from there, each of the eight ways across the grid. A cell is
    // solved again only where a neighbour has come nearer since it was last:
    // solved from the same neighbours it comes to the same distance. That
    // was most of the sweeps' work, and leaves what they find as it was.
    let wide = (hi.x - lo.x) as usize;
    for way in 0..WAYS {
        let ordered = |axis: usize, step: i32| {
            if way >> axis & 1 == 0 { lo[axis] + step } else { hi[axis] - 1 - step }
        };
        for k in 0..hi.z - lo.z {
            let z = ordered(2, k);
            for j in 0..hi.y - lo.y {
                let begin = index(IVec3::new(lo.x, ordered(1, j), z));
                if way & 1 == 0 {
                    let mut at = begin;
                    while let Some(on) = stale[at..begin + wide].iter().position(|&stale| stale) {
                        at += on;
                        solve(distance, &mut stale, at, by);
                        at += 1;
                    }
                } else {
                    let mut end = begin + wide;
                    while let Some(on) = stale[begin..end].iter().rposition(|&stale| stale) {
                        end = begin + on;
                        solve(distance, &mut stale, end, by);
                    }
                }
            }
        }
    }

    for z in lo.z..hi.z {
        for y in lo.y..hi.y {
            for x in lo.x..hi.x {
                let at = index(IVec3::new(x, y, z));
                if blurred[at] < 0.0 {
                    distance[at] = -distance[at];
                }
            }
        }
    }
    true
}

/// Solve the cell `at` again from its neighbours, `by` apart along each
/// axis, and have those it may bring nearer solved again. A cell out of
/// those kept is as far as can be and is never solved.
#[inline]
fn solve(distance: &mut [f32], stale: &mut [bool], at: usize, by: [usize; 3]) {
    stale[at] = false;
    let beside = |by: usize| distance[at - by].min(distance[at + by]);
    let reached = godunov(beside(by[0]), beside(by[1]), beside(by[2]));
    if reached < distance[at] {
        distance[at] = reached;
        for by in by {
            for at in [at - by, at + by] {
                // A neighbour nearer than this cell is not reached by way of
                // it. The little is for what a sum is rounded by.
                if distance[at] > reached - 1.0e-2 {
                    stale[at] = true;
                }
            }
        }
    }
}

/// How far from a cell holding `here` the blur comes to nothing on the way
/// to its neighbour holding `there`, in cells: nothing where the two have
/// one sign.
#[inline]
fn crossing(here: f32, there: f32) -> f32 {
    if (here < 0.0) == (there < 0.0) {
        return f32::INFINITY;
    }
    let apart = here.abs() + there.abs();
    if apart > 0.0 { here.abs() / apart } else { 0.5 }
}

/// The way out of the blurred surface at the cell `at` of `distance`, a
/// cell in from the kept cells' rim: a length of one, or nothing where
/// there is no one way.
#[inline]
pub(super) fn way(distance: &[f32], at: usize, row: usize, plane: usize) -> Vec3 {
    let across = |by: usize| distance[at + by] - distance[at - by];
    let slope = Vec3::new(across(1), across(row), across(plane));
    let length = slope.length();
    if length > NO_WAY && length.is_finite() { slope / length } else { Vec3::ZERO }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grid holding a ramp along Y with a post on it: a blur that has
    /// nothing of the ground at the post's top.
    fn post(dims: IVec3) -> Vec<f32> {
        let mut blurred = Vec::new();
        for z in 0..dims.z {
            for y in 0..dims.y {
                for x in 0..dims.x {
                    let ground = y as f32 - 4.5;
                    let across = ((x - dims.x / 2).pow(2) + (z - dims.z / 2).pow(2)) as f32;
                    let side = across.sqrt() - 1.5;
                    let stands = if y < 14 { side } else { 3.0 };
                    blurred.push(ground.min(stands).clamp(-3.0, 3.0));
                }
            }
        }
        blurred
    }

    #[test]
    fn the_way_is_up_from_the_ground_at_any_height() {
        // Ground alone, clamped three cells from it: its own gradient is
        // nothing from four cells up, and the way is still up there.
        let dims = IVec3::new(12, 20, 12);
        let ground: Vec<f32> = (0..dims.x * dims.y * dims.z)
            .map(|i| ((i / dims.x % dims.y) as f32 - 4.5).clamp(-3.0, 3.0))
            .collect();
        let mut distance = Vec::new();
        assert!(distances(&ground, dims, 1, &mut distance));
        let (row, plane) = (dims.x as usize, (dims.x * dims.y) as usize);
        for y in [2, 5, 10, 17] {
            let at = 6 + y * row + 6 * plane;
            assert_eq!(ground[at + row] - ground[at - row] == 0.0, y >= 10, "row {y}");
            let up = way(&distance, at, row, plane);
            assert!(up.y > 0.999, "the way at row {y} is {up}");
            let far = y as f32 - 4.5;
            assert!((distance[at] - far).abs() < 1.0e-3, "row {y} is {} from it", distance[at]);
        }
    }

    #[test]
    fn a_grid_with_no_surface_says_so() {
        let dims = IVec3::splat(8);
        let mut distance = Vec::new();
        assert!(!distances(&vec![3.0; 512], dims, 1, &mut distance));
        assert!(!distances(&vec![-3.0; 512], dims, 1, &mut distance));
    }

    #[test]
    fn beside_a_post_the_blur_kept_the_way_is_out_of_it() {
        // The post is the surface here, as a lump the blur kept is, and
        // beside it the way is out of it. Above the reach of a ground that
        // is the only surface, a post the blur lost has no say: that is the
        // first test.
        let dims = IVec3::new(16, 20, 16);
        let blurred = post(dims);
        let mut distance = Vec::new();
        assert!(distances(&blurred, dims, 1, &mut distance));
        let (row, plane) = (dims.x as usize, (dims.x * dims.y) as usize);
        // Beside the post, half way up it: out of the post.
        let beside = way(&distance, 11 + 9 * row + 8 * plane, row, plane);
        assert!(beside.x > 0.9, "beside the post the way is {beside}");
        // Above the post: up.
        let above = way(&distance, 8 + 17 * row + 8 * plane, row, plane);
        assert!(above.y > 0.9, "above the post the way is {above}");
    }
}
