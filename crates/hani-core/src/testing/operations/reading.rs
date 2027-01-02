// SPDX-License-Identifier: AGPL-3.0-only

//! Reading the field between its voxels: where the pointer's ray meets the
//! surface, how far off it a point is, and which way it faces. One of each is
//! a microsecond or so, so a case does many.
//!
//! What is read is no visit (`tally.rs`), so these count nothing, and a case
//! holds what it found in place of that.

use std::hint::black_box;

use glam::Vec3;

use super::Case;
use super::samples::{Coat, Shape, VOXEL, sample};
use crate::raycast::RayBody;

/// Rays, or lines of points, each way over the top.
const ACROSS: i32 = 24;

/// Points along each line, half a voxel apart: what a walk along a ray near
/// the surface reads.
const ALONG: i32 = 48;

/// Places spread over the top of the block, within a large brush of its middle.
fn places() -> impl Iterator<Item = Vec3> {
    let middle = Shape::Bumpy.stamp(0.0).centre;
    let step = 190.0 * VOXEL / ACROSS as f32;
    let at = move |n: i32| (n as f32 + 0.37 - ACROSS as f32 / 2.0) * step;
    (0..ACROSS).flat_map(move |x| (0..ACROSS).map(move |z| middle + Vec3::new(at(x), 0.0, at(z))))
}

pub(super) fn cases() -> Vec<Case> {
    let body = || sample(Shape::Bumpy, Coat::Bare);
    let rays = ACROSS * ACROSS;
    let points = rays * ALONG;
    let half_a_voxel = Vec3::X * 0.5 * VOXEL;
    vec![
        // From an eye as far off as a view of the whole block has it, by what
        // `Document::pick_body` asks: the body's box, and a march within it.
        Case::new(format!("read/ray/bumpy/{rays}"), body, move |volume| {
            let body = RayBody::of(volume).expect("the block has bricks");
            let eye = Vec3::new(0.35, 1.0, 0.25).normalize() * 400.0 * VOXEL;
            let hits = places()
                .filter_map(|aim| {
                    let way = aim - eye;
                    body.hit(eye, way.normalize(), way.length() * 2.0)
                })
                .map(|hit| black_box(hit).distance)
                .filter(|distance| *distance > 0.0);
            assert_eq!(hits.count() as i32, rays, "a ray at the block missed it");
        }),
        // A reader that is kept, as the march of a ray and the aim of a layer
        // keep one: most reads are in the brick of the one before.
        Case::new(format!("read/value/bumpy/{points}"), body, move |volume| {
            let mut sampler = volume.sampler();
            let found: f32 = places()
                .flat_map(|at| (0..ALONG).map(move |n| at + half_a_voxel * n as f32))
                .map(|at| sampler.sample(at).abs())
                .sum();
            assert!(black_box(found) > 0.0, "every point was on the surface");
        }),
        // Each by itself, as a stamp asks which way the surface under it faces.
        Case::new(format!("read/gradient/bumpy/{points}"), body, move |volume| {
            let found: Vec3 = places()
                .flat_map(|at| (0..ALONG).map(move |n| at + half_a_voxel * n as f32))
                .map(|at| volume.gradient_world(at))
                .sum();
            assert!(black_box(found).y > 0.0, "the top of the block does not face up");
        }),
    ]
}
