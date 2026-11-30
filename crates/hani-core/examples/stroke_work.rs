// SPDX-License-Identifier: AGPL-3.0-only

//! The work each stamp of a Smooth stroke does, stamp by stamp, on one
//! thread: the time the thread was on a core while it stamped, from
//! `/proc/thread-self/schedstat`, which other work on a shared machine moves
//! far less than the clock. For setting a tree beside another one on a
//! machine too loaded for `what_a_stroke_costs` to say much: it uses only
//! what main has too, so the same file runs on both.
//!
//! ```text
//! cargo run --release -p hani-core --example stroke_work
//! ```
//!
//! The three strokes `what_a_stroke_costs` lays with Smooth, at its strength
//! of 0.5: the 3 mm brush on the ball the application opens with (0.25 mm,
//! 12 voxels), the 3 mm brush at 0.0625 mm (48 voxels) and the 8 mm brush
//! there (128 voxels). Each is a stroke of a stamp every quarter of the
//! radius along an arc over a ball four radii across, three times along
//! three arcs. Printed: the mean, the median, the 95th percentile and the
//! most, in milliseconds of a core a stamp. The kernel counts a thread's
//! time on a core a scheduler's tick at a time, about a millisecond here,
//! so a stamp of the small brush, under that, is told only by the mean.
//!
//! `HANI_FRAME=n` times a frame of `n` stamps in place of a stamp, and on
//! this branch makes Smooth's wider move once a frame
//! (`BrushScratch::smooth_by_frames`); a line that says `frames` is taken
//! out for main, which has neither.

use glam::Vec3;
use hani_core::{Brush, BrushDirection, BrushKind, BrushScratch, Stamp, Volume};

/// The time this thread has been on a core, in nanoseconds.
fn on_core() -> u64 {
    std::fs::read_to_string("/proc/thread-self/schedstat")
        .ok()
        .and_then(|line| line.split_whitespace().next().and_then(|first| first.parse().ok()))
        .unwrap_or(0)
}

fn main() {
    let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().expect("a pool");
    let frame: usize = std::env::var("HANI_FRAME").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
    println!("frames of {frame} stamps");
    println!("| stroke | frames | mean ms | median ms | 95th ms | most ms |");
    println!("|---|---|---|---|---|---|");
    for (name, radius_voxels) in [
        ("ball, 3 mm at 0.25 mm", 12.0_f32),
        ("3 mm at 0.0625 mm", 48.0),
        ("8 mm at 0.0625 mm", 128.0),
    ] {
        let times = pool.install(|| stroke(radius_voxels, frame));
        let mut sorted = times.clone();
        sorted.sort_by(f64::total_cmp);
        let at = |share: f64| sorted[((sorted.len() - 1) as f64 * share).round() as usize];
        println!(
            "| {name} | {} | {:.3} | {:.3} | {:.3} | {:.3} |",
            sorted.len(),
            sorted.iter().sum::<f64>() / sorted.len() as f64,
            at(0.5),
            at(0.95),
            sorted[sorted.len() - 1]
        );
    }
}

/// Three strokes of Smooth at 0.5 with a brush of `radius_voxels`, and the
/// milliseconds of a core each frame of `frame` stamps took.
fn stroke(radius_voxels: f32, frame: usize) -> Vec<f64> {
    let voxel = 1.0_f32;
    let ball = 4.0 * radius_voxels;
    let mut volume = Volume::new(voxel);
    let centre = Vec3::new(0.37, 0.21, 0.43);
    volume.seed_sphere(centre, ball);
    volume.take_dirty(&mut Vec::new());
    let brush = Brush {
        kind: BrushKind::Smooth,
        radius: radius_voxels * voxel,
        strength: 0.5,
        ..Brush::default()
    };
    let mut scratch = BrushScratch::new();
    scratch.smooth_by_frames(frame > 1); // frames
    let spacing = brush.spacing(voxel);
    let mut times = Vec::new();
    for (turn, tilt) in [(0.0_f32, 0.0_f32), (0.7, 0.3), (1.9, -0.4)] {
        // An arc over the ball, turned about the vertical by `turn` and
        // leaned by `tilt`, a little under three radii long.
        let half = 1.4 * radius_voxels;
        let steps = (2.0 * half / spacing).round() as i32;
        let mut started = on_core();
        for step in 0..=steps {
            let along = (-half + step as f32 * spacing) / ball;
            let local = Vec3::new(along.sin(), along.cos(), tilt * along.cos() * 0.5).normalize();
            let towards = glam::Quat::from_rotation_y(turn) * local;
            let point = centre + towards * ball;
            let stamp = Stamp::new(point, volume.gradient_world(point), BrushDirection::Add);
            brush.apply(&mut volume, &stamp, &mut scratch);
            if (step as usize + 1).is_multiple_of(frame) || step == steps {
                scratch.finish_frame(&mut volume); // frames
                times.push((on_core() - started) as f64 / 1e6);
                started = on_core();
            }
        }
    }
    times
}
