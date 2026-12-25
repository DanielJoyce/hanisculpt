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
//! `HANI_FRAME=n` times a frame of `n` stamps in place of a stamp, and makes
//! Smooth's wider move once a frame (`BrushScratch::smooth_by_frames`).
//! `HANI_THREADS=n` lays the strokes on `n` threads (0: as many as the
//! machine has) and then times by the clock, since one thread's time on a
//! core is no longer the stamp's: for that the machine wants to be idle
//! (`HANI_CARGO_ALONE=1 scripts/cargo-serial.sh run ...`). `HANI_RADII=n`
//! lays strokes of that radius, in voxels, in place of the three. Each may be
//! a list, `1,2`, and then every one is timed with every other.

use glam::Vec3;
use hani_core::{Brush, BrushDirection, BrushKind, BrushScratch, Stamp, Volume};

/// The time this thread has been on a core, in nanoseconds; with
/// `by_the_clock`, the time since `began`.
fn on_core(by_the_clock: bool, began: std::time::Instant) -> u64 {
    if by_the_clock {
        return began.elapsed().as_nanos() as u64;
    }
    std::fs::read_to_string("/proc/thread-self/schedstat")
        .ok()
        .and_then(|line| line.split_whitespace().next().and_then(|first| first.parse().ok()))
        .unwrap_or(0)
}

/// The numbers of the list in the variable `name`, or `default`.
fn listed<T: std::str::FromStr>(name: &str, default: Vec<T>) -> Vec<T> {
    let read = |list: String| list.split(',').filter_map(|n| n.trim().parse().ok()).collect();
    std::env::var(name).map_or(default, read)
}

fn main() {
    let radii = listed("HANI_RADII", vec![12.0_f32, 48.0, 128.0]);
    for threads in listed("HANI_THREADS", vec![1_usize]) {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("a pool");
        for &frame in &listed("HANI_FRAME", vec![1_usize]) {
            println!("frames of {frame} stamps, on {} threads", pool.current_num_threads());
            println!("| radius, voxels | frames | mean ms | median ms | 95th ms | most ms |");
            println!("|---|---|---|---|---|---|");
            for &radius in &radii {
                row(radius, pool.install(|| stroke(radius, frame, threads != 1)));
            }
        }
    }
}

/// One line of the table.
fn row(radius: f32, mut times: Vec<f64>) {
    times.sort_by(f64::total_cmp);
    let at = |share: f64| times[((times.len() - 1) as f64 * share).round() as usize];
    println!(
        "| {radius} | {} | {:.3} | {:.3} | {:.3} | {:.3} |",
        times.len(),
        times.iter().sum::<f64>() / times.len() as f64,
        at(0.5),
        at(0.95),
        times[times.len() - 1]
    );
}

/// Three strokes of Smooth at 0.5 with a brush of `radius_voxels`, and the
/// milliseconds of a core each frame of `frame` stamps took, or with
/// `by_the_clock` the milliseconds that passed.
fn stroke(radius_voxels: f32, frame: usize, by_the_clock: bool) -> Vec<f64> {
    let began = std::time::Instant::now();
    let on_core = || on_core(by_the_clock, began);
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
    scratch.smooth_by_frames(frame > 1);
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
                scratch.finish_frame(&mut volume);
                times.push((on_core() - started) as f64 / 1e6);
                started = on_core();
            }
        }
    }
    times
}
