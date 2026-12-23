// SPDX-License-Identifier: AGPL-3.0-only

//! What a copy of a body costs, and what the first change to one costs
//! after it (issue 649).
//!
//! ```text
//! HANI_CARGO_ALONE=1 scripts/cargo-serial.sh run --release -p hani-core --example copy_costs
//! ```
//!
//! On the ball the application opens with (30 mm in radius, 0.25 mm a
//! voxel) and on the same ball at a quarter of that voxel. Each row is the
//! least and the median of its runs. Written against the public interface
//! alone, so that it can be laid over an older tree and run there.

use std::hint::black_box;

use glam::{IVec3, Vec3};
use web_time::Instant;

use hani_core::{Brush, BrushDirection, BrushKind, BrushScratch, FalloffCurve, Pattern};
use hani_core::{Stamp, Volume};

const RADIUS: f32 = 30.0;

/// One row: the least and the median of `runs` of `work`, each on what
/// `make` gives it, whose making and dropping are not timed.
fn row<T, R>(
    label: &str,
    runs: usize,
    mut make: impl FnMut() -> T,
    mut work: impl FnMut(&mut T) -> R,
) {
    let mut times: Vec<f64> = (0..runs)
        .map(|_| {
            let mut on = make();
            let began = Instant::now();
            let found = black_box(work(&mut on));
            let taken = began.elapsed().as_secs_f64() * 1000.0;
            drop(found);
            taken
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!("{label:<58}{:>10.3}{:>10.3}", times[0], times[times.len() / 2]);
}

fn ball(voxel: f32) -> Volume {
    let mut volume = Volume::new(voxel);
    volume.seed_sphere(Vec3::ZERO, RADIUS);
    volume.take_dirty(&mut Vec::new());
    volume
}

/// Every voxel of the body and its band moved a little: a write to every
/// dense brick of it, in one edit.
fn move_all(volume: &mut Volume) {
    let reach = Vec3::splat(RADIUS + volume.voxel_size() * 4.0);
    volume.edit_box(-reach, reach, |_, value| if value.abs() < 2.0 { value - 0.01 } else { value });
}

/// A ring of forty-eight stamps of the application's opening brush size, in
/// an open stroke.
fn ring(volume: &mut Volume, scratch: &mut BrushScratch) {
    let brush = Brush {
        kind: BrushKind::Draw,
        radius: 3.0,
        strength: 0.5,
        falloff: FalloffCurve::Smooth,
        pattern: Pattern::default(),
    };
    volume.begin_stroke();
    for step in 0..48 {
        let turn = step as f32 / 48.0 * std::f32::consts::TAU;
        let normal = Vec3::new(turn.cos(), turn.sin(), 0.35).normalize();
        brush.apply(volume, &Stamp::new(normal * RADIUS, normal, BrushDirection::Add), scratch);
    }
}

fn main() {
    let megabytes = |bytes: usize| bytes as f64 / (1024.0 * 1024.0);
    println!("{} threads", rayon::current_num_threads());
    for (voxel, runs) in [(0.25, 41), (0.0625, 7)] {
        let source = ball(voxel);
        let stats = source.stats();
        println!(
            "\n== a ball of 30 mm at {voxel} mm: {} dense bricks, {:.1} MB ==\n{:<58}{:>10}{:>10}",
            stats.dense_bricks,
            megabytes(stats.resident_bytes),
            "",
            "least ms",
            "median"
        );
        row("seeded anew", runs, || (), |()| ball(voxel));
        row("a copy (duplicated)", runs, || (), |()| source.duplicated(IVec3::ZERO));
        row("a copy of the shape alone (shape_only)", runs, || (), |()| source.shape_only());
        row(
            "a copy dropped",
            runs,
            || Some(source.duplicated(IVec3::ZERO)),
            |copy| drop(copy.take()),
        );
        row("every dense brick written, no other body holding it", runs, || ball(voxel), move_all);
        row(
            "the same, on a copy whose source lives",
            runs,
            || source.duplicated(IVec3::ZERO),
            move_all,
        );
        row(
            "the same, on a copy whose source lives, in a stroke",
            runs,
            || {
                let mut copy = source.duplicated(IVec3::ZERO);
                copy.begin_stroke();
                copy
            },
            move_all,
        );
        let mut scratch = BrushScratch::new();
        row(
            "a ring of 48 stamps in a stroke, no other body",
            runs,
            || ball(voxel),
            |copy| ring(copy, &mut scratch),
        );
        row(
            "a ring of 48 stamps in a stroke, a copy, source living",
            runs,
            || source.duplicated(IVec3::ZERO),
            |copy| ring(copy, &mut scratch),
        );

        let mut copy = source.duplicated(IVec3::ZERO);
        ring(&mut copy, &mut scratch);
        let open = copy.recorder_bytes();
        let entry = copy.end_stroke().expect("the ring changed the body");
        println!(
            "the ring's undo: {} bricks, {:.2} MB while the stroke is open, {:.2} MB in the history",
            entry.len(),
            megabytes(open),
            megabytes(entry.bytes()),
        );
    }
}
