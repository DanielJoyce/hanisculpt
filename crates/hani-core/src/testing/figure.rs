// SPDX-License-Identifier: AGPL-3.0-only

//! A body with folds and grooves in it, for an instrument to measure on.

use glam::Vec3;

use crate::brick::{INSIDE, OUTSIDE};
use crate::paint::layers::Blend;
use crate::volume::Volume;

/// How tall the figure is as it is written down, millimetres.
const HEIGHT: f32 = 30.0;

/// A capsule from `a` to `b` of radius `r`, signed distance.
fn capsule(p: Vec3, a: Vec3, b: Vec3, r: f32) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    (p - (a + ab * t)).length() - r
}

/// A figure `height` mm tall at `voxel` mm, as `sample_costs` and
/// `shape_costs` build it 30 mm tall: legs, a body ringed with folds, arms,
/// and a head with fine grooves.
pub fn figure(height: f32, voxel: f32) -> Volume {
    let (tall, mut volume) = (height / HEIGHT, Volume::new(voxel));
    let (lo, hi) = (Vec3::new(-11.0, -1.5, -6.5), Vec3::new(11.0, 31.0, 6.5));
    volume.edit_box(lo * tall, hi * tall, move |p, _| {
        let p = p / tall;
        let legs = capsule(p, Vec3::new(-2.5, 1.5, 0.0), Vec3::new(-2.0, 11.0, 0.0), 2.0)
            .min(capsule(p, Vec3::new(2.5, 1.5, 0.0), Vec3::new(2.0, 11.0, 0.0), 2.0));
        let body = capsule(p, Vec3::new(0.0, 11.0, 0.0), Vec3::new(0.0, 19.0, 0.0), 4.5);
        let arms = capsule(p, Vec3::new(-4.0, 19.0, 0.0), Vec3::new(-9.0, 12.0, 1.5), 1.4)
            .min(capsule(p, Vec3::new(4.0, 19.0, 0.0), Vec3::new(9.0, 12.0, 1.5), 1.4));
        let head = (p - Vec3::new(0.0, 25.0, 0.0)).length() - 4.0;
        let mut d = legs.min(body).min(arms).min(head);
        for ring in 0..5 {
            let q = Vec3::new(p.x, p.y - (12.0 + ring as f32 * 1.6), p.z);
            d = d.max(-((Vec3::new(q.x, 0.0, q.z).length() - 4.6).hypot(q.y) - 0.45));
        }
        for groove in 0..4 {
            let turn = groove as f32 * 0.8;
            let n = Vec3::new(turn.cos(), 0.3, turn.sin()).normalize();
            let q = p - Vec3::new(0.0, 25.0, 0.0);
            d = d.max(-(((q - n * q.dot(n)).length() - 4.0).hypot(q.dot(n)) - 0.15));
        }
        (d * tall / voxel).clamp(INSIDE, OUTSIDE)
    });
    volume.take_dirty(&mut Vec::new());
    volume
}

/// [`figure`] under a light coat, two washes and a glaze, each over the whole
/// of it.
pub fn painted_figure(height: f32, voxel: f32) -> Volume {
    let mut volume = figure(height, voxel);
    let tall = height / HEIGHT;
    let (lo, hi) = (Vec3::new(-12.0, -2.0, -7.0) * tall, Vec3::new(12.0, 32.0, 7.0) * tall);
    let (lo, hi) = volume.voxel_bounds(lo, hi);
    volume.edit_paint(lo, hi, |_, _, _, _| [230, 225, 215, 255]);
    for (name, blend, colour) in [
        ("Wash", Blend::Wash, [40, 30, 20, 255]),
        ("Second wash", Blend::Wash, [30, 40, 90, 200]),
        ("Glaze", Blend::Glaze, [150, 60, 30, 160]),
    ] {
        volume.add_layer(name, blend).expect("room for a layer");
        volume.edit_paint(lo, hi, move |_, _, _, _| colour);
    }
    volume
}
