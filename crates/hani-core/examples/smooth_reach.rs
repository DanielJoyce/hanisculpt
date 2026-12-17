// SPDX-License-Identifier: AGPL-3.0-only

//! How strong the Smooth brush is: passes of a stroke to halve a bump.
//!
//! A ball with a bump on it, a straight stroke of the Smooth brush across the
//! bump's top laid the way the application lays one (a stamp every quarter of
//! the radius, each on the surface and facing the way it faces), and the
//! bump's height measured after each pass until it is half what it was. The
//! brush is three times the bump's width. Printed, for the pull request and
//! `docs/PERFORMANCE.md`:
//!
//! ```text
//! cargo run --release -p hani-core --example smooth_reach
//! ```
//!
//! Beside each count: how far a ball with no bump on it, stroked the same
//! number of times, came in under the stroke (the shrink a smooth costs), and
//! how many voxels of the band have a gradient more than a tenth off one,
//! before and after.

use std::time::Instant;

use glam::{IVec3, Vec3};
use hani_core::{Brush, BrushDirection, BrushKind, BrushScratch, NARROW_BAND, Stamp, Volume};

/// The most passes tried before giving up on halving a bump.
const MOST_PASSES: usize = 400;

/// The most passes the default brush is given in `defaults`: past it the
/// brush is far weaker than the brief asks, and how much weaker is not worth
/// the minutes it takes to count.
const FEWEST_SHOWN: usize = 40;

/// A ball of `radius` voxels at a voxel of `voxel` mm, with, when `bump` is
/// some, a half ball of that diameter in voxels standing on its top.
fn fixture(voxel: f32, radius: f32, bump: Option<f32>) -> (Volume, Vec3) {
    let mut volume = Volume::new(voxel);
    let centre = Vec3::splat(0.37 * voxel);
    volume.seed_sphere(centre, radius * voxel);
    if let Some(across) = bump {
        let top = centre + Vec3::Y * radius * voxel;
        let half = across * 0.5 * voxel;
        let (lo, hi) = volume.voxel_bounds(
            top - Vec3::splat(half + 4.0 * voxel),
            top + Vec3::splat(half + 4.0 * voxel),
        );
        volume.edit_voxels(lo, hi, |_, position, value| {
            let bump = (position.distance(top) - half) / voxel;
            value.min(bump)
        });
    }
    volume.take_dirty(&mut Vec::new());
    (volume, centre)
}

/// How far from `centre` the surface is along `towards`, in voxels: the
/// outermost crossing of zero.
fn reach_along(volume: &Volume, centre: Vec3, towards: Vec3, voxel: f32, from: f32) -> f32 {
    let at = |t: f32| volume.sample_world(centre + towards * t * voxel);
    let mut outer = from;
    while at(outer) <= 0.0 {
        outer += 4.0;
    }
    let mut inner = outer;
    while at(inner) > 0.0 && inner > 0.0 {
        inner -= 0.5;
    }
    let (mut lo, mut hi) = (inner, inner + 0.5);
    for _ in 0..40 {
        let middle = 0.5 * (lo + hi);
        if at(middle) > 0.0 {
            hi = middle;
        } else {
            lo = middle;
        }
    }
    0.5 * (lo + hi)
}

/// The stamps of a frame, from `HANI_FRAME`: with it, Smooth's wider move
/// is made once a frame of that many stamps
/// (`BrushScratch::smooth_by_frames`); without it, by every stamp.
fn frame() -> Option<usize> {
    std::env::var("HANI_FRAME").ok().and_then(|n| n.parse().ok())
}

/// Working memory for a stroke, by frames if `HANI_FRAME` says.
fn scratch() -> BrushScratch {
    let mut scratch = BrushScratch::new();
    scratch.smooth_by_frames(frame().is_some());
    scratch
}

/// Lay a stamp, and end the frame if it is the last of one or of the
/// stroke.
fn lay(
    volume: &mut Volume,
    brush: &Brush,
    stamp: &Stamp,
    scratch: &mut BrushScratch,
    (index, last): (usize, bool),
) {
    brush.apply(volume, stamp, scratch);
    if let Some(frame) = frame()
        && ((index + 1) % frame.max(1) == 0 || last)
    {
        scratch.finish_frame(volume);
    }
}

/// One pass: a straight stroke over the ball's top from one side to the
/// other, the stamps on the surface where it is now.
fn pass(volume: &mut Volume, centre: Vec3, ball: f32, brush: &Brush, scratch: &mut BrushScratch) {
    let voxel = volume.voxel_size();
    let radius_voxels = brush.radius / voxel;
    let spacing = brush.spacing(voxel) / voxel;
    let half_length = 2.0 * radius_voxels;
    let steps = (2.0 * half_length / spacing).round() as i32;
    for step in 0..=steps {
        let along = -half_length + step as f32 * spacing;
        // An angle on the ball's great circle through the top, across X.
        let angle = along / ball;
        let towards = Vec3::new(angle.sin(), angle.cos(), 0.0);
        let out = reach_along(volume, centre, towards, voxel, ball - 4.0);
        let point = centre + towards * out * voxel;
        let normal = volume.gradient_world(point);
        let stamp = Stamp::new(point, normal, BrushDirection::Add);
        lay(volume, brush, &stamp, scratch, (step as usize, step == steps));
    }
}

/// Voxels of the band under the stroke, and of them how many have a
/// gradient more than a tenth off one.
fn off_one(volume: &Volume, centre: Vec3, ball: f32, reach: f32) -> (usize, usize) {
    let voxel = volume.voxel_size();
    let top = centre / voxel + Vec3::Y * ball;
    let lo = (top - Vec3::splat(reach)).floor().as_ivec3();
    let hi = (top + Vec3::splat(reach)).ceil().as_ivec3();
    let (mut band, mut off) = (0, 0);
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let at = IVec3::new(x, y, z);
                let value = volume.sample_voxel(at);
                // Two voxels in, so every difference reads inside the band.
                if value.abs() >= NARROW_BAND - 1.0 {
                    continue;
                }
                let d = |axis: IVec3| {
                    (volume.sample_voxel(at + axis) - volume.sample_voxel(at - axis)) * 0.5
                };
                let length = Vec3::new(d(IVec3::X), d(IVec3::Y), d(IVec3::Z)).length();
                band += 1;
                if (length - 1.0).abs() > 0.1 {
                    off += 1;
                }
            }
        }
    }
    (band, off)
}

/// The least time a stamp took, over many at one place on a ball: the
/// least, because the machine is shared and a stamp can only be slowed.
/// Processor time this process has had, in milliseconds, from
/// `/proc/self/stat`: what a stamp costs whatever else the machine is doing,
/// to a hundredth of a second over the whole run of stamps.
fn processor_ms() -> f64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    // The fields after the command's name, which is in brackets.
    let after = stat.rsplit(')').next().unwrap_or("");
    let fields: Vec<&str> = after.split_whitespace().collect();
    let ticks = |index: usize| fields.get(index).and_then(|field| field.parse::<f64>().ok());
    // utime and stime are the 14th and 15th fields, the 12th and 13th here.
    (ticks(11).unwrap_or(0.0) + ticks(12).unwrap_or(0.0)) * 10.0
}

fn cost() {
    println!(
        "| brush radius voxels | strength | least ms a stamp | median | processor ms a stamp |"
    );
    println!("|---|---|---|---|---|");
    for radius_voxels in [12.0_f32, 30.0, 48.0] {
        let ball = 4.0 * radius_voxels;
        for strength in [0.4_f32, 0.8] {
            let brush = Brush {
                kind: BrushKind::Smooth,
                radius: radius_voxels,
                strength,
                ..Brush::default()
            };
            let (mut volume, centre) = fixture(1.0, ball, Some(radius_voxels / 1.5));
            let mut scratch = scratch();
            let mut times = Vec::new();
            let mut processor = 0.0;
            for round in 0..60 {
                let angle = 0.02 * (round % 5) as f32;
                let towards = Vec3::new(angle.sin(), angle.cos(), 0.0);
                let out = reach_along(&volume, centre, towards, 1.0, ball - 4.0);
                let point = centre + towards * out;
                let stamp = Stamp::new(point, volume.gradient_world(point), BrushDirection::Add);
                let started = Instant::now();
                let held = processor_ms();
                brush.apply(&mut volume, &stamp, &mut scratch);
                processor += processor_ms() - held;
                times.push(started.elapsed().as_secs_f64() * 1000.0);
            }
            times.sort_by(f64::total_cmp);
            println!(
                "| {radius_voxels} | {strength} | {:.3} | {:.3} | {:.2} |",
                times[0],
                times[times.len() / 2],
                processor / times.len() as f64
            );
        }
    }
}

/// A tilted plane stamped over and over at one place: how far the plane
/// moves, which it should not at all.
fn plane() {
    println!("| brush radius voxels | strength | stamps | most moved voxels | mean moved |");
    println!("|---|---|---|---|---|");
    let normal = Vec3::new(0.31, 1.0, 0.17).normalize();
    let origin = Vec3::new(40.3, 40.6, 40.1);
    for radius_voxels in [12.0_f32, 30.0] {
        for strength in [0.4_f32, 0.8] {
            let mut volume = Volume::new(1.0);
            let extent = Vec3::splat(radius_voxels * 4.0 + 8.0);
            let (lo, hi) = volume.voxel_bounds(origin - extent, origin + extent);
            volume.edit_voxels(lo, hi, |_, position, _| (position - origin).dot(normal));
            let brush = Brush {
                kind: BrushKind::Smooth,
                radius: radius_voxels,
                strength,
                ..Brush::default()
            };
            let mut scratch = scratch();
            let stamps: usize =
                std::env::var("STAMPS").ok().and_then(|n| n.parse().ok()).unwrap_or(60);
            for round in 0..stamps {
                // A little to and fro, as a hand is.
                let wobble = Vec3::new((round % 3) as f32 * 0.37, 0.0, (round % 5) as f32 * 0.29);
                let at = origin + wobble - normal * wobble.dot(normal);
                let stamp = Stamp::new(at, normal, BrushDirection::Add);
                brush.apply(&mut volume, &stamp, &mut scratch);
            }
            // How far the surface is from the plane along the normal, over a
            // grid of points under the brush.
            let (mut most, mut total, mut count) = (0.0_f32, 0.0_f32, 0);
            let u = normal.any_orthonormal_vector();
            let v = normal.cross(u);
            let reach = radius_voxels * 0.8;
            let mut a = -reach;
            while a <= reach {
                let mut b = -reach;
                while b <= reach {
                    let on = origin + u * a + v * b;
                    // Where the field is nought along the normal through `on`.
                    let (mut low, mut high) = (-4.0_f32, 4.0_f32);
                    for _ in 0..40 {
                        let middle = 0.5 * (low + high);
                        if volume.sample_world(on + normal * middle) > 0.0 {
                            high = middle;
                        } else {
                            low = middle;
                        }
                    }
                    let moved = (0.5 * (low + high)).abs();
                    most = most.max(moved);
                    total += moved;
                    count += 1;
                    b += 1.7;
                }
                a += 1.7;
            }
            println!(
                "| {radius_voxels} | {strength} | {stamps} | {most:.3} | {:.3} |",
                total / count as f32
            );
        }
    }
}

/// Whether the grid of cells the wider smoothing is worked out on is left
/// in the surface: a long straight stroke of the largest brush, 100 voxels
/// and at full strength, a reach of 40 voxels on cells of 20, over the top of
/// a ball of 1200 voxels, which under the brush is all but flat, and of one
/// of 300. Then the surface along the stroke's line, every half voxel, as
/// how far it is from where it was; and how much of that is at the cell's
/// period and at periods round it, by the amplitude of that one frequency
/// over the line. The grid is anchored at each stamp, so its edges move
/// with the brush: a period of 20 standing out of the ones round it is
/// what a grid left behind would look like.
fn terrace() {
    println!(
        "| ball radius voxels | passes | moved, mean | most from the mean | at 20 voxels (the cell) | at 13 | at 17 | at 23 | at 29 |"
    );
    println!("|---|---|---|---|---|---|---|---|---|");
    let radius = 100.0_f32;
    let brush = Brush { kind: BrushKind::Smooth, radius, strength: 0.8, ..Brush::default() };
    for ball in [1200.0_f32, 300.0] {
        let mut volume = Volume::new(1.0);
        let centre = Vec3::new(0.37, 0.21, 0.43);
        volume.seed_sphere(centre, ball);
        volume.take_dirty(&mut Vec::new());
        let mut scratch = scratch();
        // Along the arc over the top in the plane of X and Y: angle `a` from
        // straight up.
        let towards = |a: f32| Vec3::new(a.sin(), a.cos(), 0.0);
        let half_length = 3.0 * radius;
        let spacing = brush.spacing(1.0);
        let passes = 3;
        for pass in 0..passes {
            let steps = (2.0 * half_length / spacing).round() as i32;
            for step in 0..=steps {
                let along = -half_length + step as f32 * spacing;
                let along = if pass % 2 == 0 { along } else { -along };
                let direction = towards(along / ball).normalize();
                let out = reach_along(&volume, centre, direction, 1.0, ball - 10.0);
                let point = centre + direction * out;
                let stamp = Stamp::new(point, volume.gradient_world(point), BrushDirection::Add);
                brush.apply(&mut volume, &stamp, &mut scratch);
            }
        }
        // The surface along the middle of the stroke, within its middle two
        // radii either way, every half voxel of arc.
        let mut moved = Vec::new();
        let mut along = -2.0 * radius;
        while along <= 2.0 * radius {
            let direction = towards(along / ball).normalize();
            moved.push(reach_along(&volume, centre, direction, 1.0, ball - 10.0) - ball);
            along += 0.5;
        }
        let mean = moved.iter().sum::<f32>() / moved.len() as f32;
        let most = moved.iter().map(|m| (m - mean).abs()).fold(0.0_f32, f32::max);
        let amplitude = |period: f32| {
            let (mut re, mut im) = (0.0_f64, 0.0_f64);
            for (k, m) in moved.iter().enumerate() {
                let phase = 2.0 * std::f64::consts::PI * (k as f64 * 0.5) / period as f64;
                re += (m - mean) as f64 * phase.cos();
                im += (m - mean) as f64 * phase.sin();
            }
            2.0 * (re * re + im * im).sqrt() / moved.len() as f64
        };
        println!(
            "| {ball} | {passes} | {mean:.3} | {most:.3} | {:.4} | {:.4} | {:.4} | {:.4} | {:.4} |",
            amplitude(20.0),
            amplitude(13.0),
            amplitude(17.0),
            amplitude(23.0),
            amplitude(29.0)
        );
    }
}

/// A capsule from `a` to `b` of radius `r`, signed distance in mm.
fn capsule(p: Vec3, a: Vec3, b: Vec3, r: f32) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    (p - (a + ab * t)).length() - r
}

/// `examples/shape_costs.rs`'s figure, 30 mm tall, which the performance
/// document times paint on: legs, a body, arms and a head, the body ringed
/// with folds and the head grooved. Copied and not shared: that example is
/// paint's, and this one's figure must not change under it.
fn figure(voxel: f32) -> Volume {
    let mut volume = Volume::new(voxel);
    let lo = Vec3::new(-11.0, -1.5, -6.5);
    let hi = Vec3::new(11.0, 31.0, 6.5);
    volume.edit_box(lo, hi, move |p, _| {
        let legs = capsule(p, Vec3::new(-2.5, 1.5, 0.0), Vec3::new(-2.0, 11.0, 0.0), 2.0)
            .min(capsule(p, Vec3::new(2.5, 1.5, 0.0), Vec3::new(2.0, 11.0, 0.0), 2.0));
        let body = capsule(p, Vec3::new(0.0, 11.0, 0.0), Vec3::new(0.0, 19.0, 0.0), 4.5);
        let arms = capsule(p, Vec3::new(-4.0, 19.0, 0.0), Vec3::new(-9.0, 12.0, 1.5), 1.4)
            .min(capsule(p, Vec3::new(4.0, 19.0, 0.0), Vec3::new(9.0, 12.0, 1.5), 1.4));
        let head = (p - Vec3::new(0.0, 25.0, 0.0)).length() - 4.0;
        let mut d = legs.min(body).min(arms).min(head);
        for ring in 0..5 {
            let y = 12.0 + ring as f32 * 1.6;
            let q = Vec3::new(p.x, p.y - y, p.z);
            let torus = (Vec3::new(q.x, 0.0, q.z).length() - 4.6).hypot(q.y) - 0.45;
            d = d.max(-torus);
        }
        for groove in 0..4 {
            let turn = groove as f32 * 0.8;
            let n = Vec3::new(turn.cos(), 0.3, turn.sin()).normalize();
            let q = p - Vec3::new(0.0, 25.0, 0.0);
            let ring = (q - n * q.dot(n)).length() - 4.0;
            let cut = ring.hypot(q.dot(n)) - 0.15;
            d = d.max(-cut);
        }
        (d / voxel).clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
    });
    volume.take_dirty(&mut Vec::new());
    volume
}

/// What one click of the whole-body Smooth costs on the figure, on 4 and on
/// all the threads: the best of three.
fn all_over() {
    println!("| voxel mm | dense bricks | strength | threads | ms a click |");
    println!("|---|---|---|---|---|");
    let most = std::thread::available_parallelism().map_or(1, |n| n.get());
    for voxel in [0.25_f32, 0.1] {
        let body = figure(voxel);
        let dense = body.stats().dense_bricks;
        for strength in [0.5_f32, 1.0] {
            for threads in [4, most] {
                let pool =
                    rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("a pool");
                let best = pool.install(|| {
                    (0..3)
                        .map(|_| {
                            let mut copy = body.duplicated(glam::IVec3::ZERO);
                            let began = Instant::now();
                            drop(copy.smooth_all_over(strength));
                            began.elapsed().as_secs_f64() * 1000.0
                        })
                        .fold(f64::INFINITY, f64::min)
                });
                println!("| {voxel} | {dense} | {strength} | {threads} | {best:.0} |");
            }
        }
    }
}

/// Passes of [`pass`] to halve a bump `across` voxels wide on a ball, with
/// `brush`: the count, or `None` past [`FEWEST_SHOWN`].
fn passes_to_half(voxel: f32, across: f32, brush: &Brush) -> Option<usize> {
    let radius_voxels = brush.radius / voxel;
    let ball = (4.0 * radius_voxels).max(40.0);
    let (mut volume, centre) = fixture(voxel, ball, Some(across));
    let (mut plain, _) = fixture(voxel, ball, None);
    let mut scratch = scratch();
    let top = |volume: &Volume| reach_along(volume, centre, Vec3::Y, voxel, ball - 4.0);
    let height = |volume: &Volume, plain: &Volume| top(volume) - top(plain);
    let first = height(&volume, &plain);
    let mut passes = 0;
    while height(&volume, &plain) > 0.5 * first {
        if passes == FEWEST_SHOWN {
            return None;
        }
        pass(&mut volume, centre, ball, brush, &mut scratch);
        pass(&mut plain, centre, ball, brush, &mut scratch);
        passes += 1;
    }
    Some(passes)
}

/// The default Smooth brush, 3 mm, at the strengths a user sets, on the two
/// bumps the round-three brief names: passes to half, and the reach in
/// voxels. Main's column in `docs/PERFORMANCE.md` ("Smooth that reaches")
/// was made with the wider smoothing turned off by hand, which leaves main's brush to the bit.
fn defaults() {
    println!(
        "| voxel mm | bump voxels | brush radius voxels | strength | reach voxels | passes to half |"
    );
    println!("|---|---|---|---|---|---|");
    for voxel in [0.25_f32, 0.1] {
        for across in [5.0_f32, 10.0] {
            for strength in [0.1_f32, 0.2, 0.4, 0.8] {
                let brush =
                    Brush { kind: BrushKind::Smooth, radius: 3.0, strength, ..Brush::default() };
                let radius_voxels = brush.radius / voxel;
                let reach = hani_core::brush::reach::reach_voxels(radius_voxels);
                let passes = passes_to_half(voxel, across, &brush)
                    .map_or(format!("more than {FEWEST_SHOWN}"), |passes| passes.to_string());
                println!(
                    "| {voxel} | {across} | {radius_voxels} | {strength} | {reach:.2} | {passes} |"
                );
            }
        }
    }
}

/// The surface along the arc through the ball's top across X, `reach`
/// voxels each way: its height over the ball's radius every voxel, the
/// sharpest bend on it (the largest second difference of the height, in
/// voxels) and where, and how many tops it has that stand [`TOP`] or more
/// over the lowest point within three voxels on either side.
fn bends(volume: &Volume, centre: Vec3, ball: f32, reach: i32) -> (Vec<f32>, (f32, i32), usize) {
    let voxel = volume.voxel_size();
    let heights: Vec<f32> = (-reach..=reach)
        .map(|x| {
            let towards = Vec3::new(x as f32, ball, 0.0).normalize();
            reach_along(volume, centre, towards, voxel, ball - 4.0) - ball
        })
        .collect();
    let mut sharpest: (f32, i32) = (0.0, 0);
    for i in 1..heights.len() - 1 {
        let bend = (heights[i + 1] - 2.0 * heights[i] + heights[i - 1]).abs();
        if bend > sharpest.0 {
            sharpest = (bend, i as i32 - reach);
        }
    }
    let tops = (3..heights.len() - 3)
        .filter(|&i| {
            let near = &heights[i - 3..=i + 3];
            let highest = near.iter().all(|&h| h <= heights[i]);
            let left = heights[i - 3..i].iter().copied().fold(f32::INFINITY, f32::min);
            let right = heights[i + 1..=i + 3].iter().copied().fold(f32::INFINITY, f32::min);
            highest && heights[i] - left >= TOP && heights[i] - right >= TOP
        })
        .count();
    (heights, sharpest, tops)
}

/// How far a top must stand over the surface round it to be counted, in
/// voxels: past what the reading of the surface between voxels makes of a
/// plain ball.
const TOP: f32 = 0.02;

/// A knob's profile, pass by pass: [`bends`] of the surface through a knob
/// 10 voxels across at 0.25 mm, after each pass of the default brush and of
/// one four times the knob's width, at 0.4 and 0.8; beside it, the same of
/// a plain ball under the same passes, which is the most the measure makes
/// of a surface with no edge on it. A smooth takes the sharpest bend down
/// every pass, to that, and makes no new top.
fn profile() {
    println!(
        "| brush radius voxels | strength | passes | knob height | sharpest bend | at voxels from the middle | tops | plain ball's sharpest bend | its tops |"
    );
    println!("|---|---|---|---|---|---|---|---|---|");
    let voxel = 0.25_f32;
    let across = 10.0_f32;
    for (radius_voxels, strength) in [(12.0_f32, 0.4_f32), (12.0, 0.8), (40.0, 0.4), (40.0, 0.8)] {
        let brush = Brush {
            kind: BrushKind::Smooth,
            radius: radius_voxels * voxel,
            strength,
            ..Brush::default()
        };
        let ball = (4.0 * radius_voxels).max(40.0);
        let (mut volume, centre) = fixture(voxel, ball, Some(across));
        let (mut plain, _) = fixture(voxel, ball, None);
        let mut scratch = scratch();
        let reach = (across as i32) + 6;
        for passes in 0..=6 {
            if passes > 0 {
                pass(&mut volume, centre, ball, &brush, &mut scratch);
                pass(&mut plain, centre, ball, &brush, &mut scratch);
            }
            let (heights, sharpest, tops) = bends(&volume, centre, ball, reach);
            let (_, floor, floor_tops) = bends(&plain, centre, ball, reach);
            let middle = heights[reach as usize];
            println!(
                "| {radius_voxels} | {strength} | {passes} | {middle:.2} | {:.3} | {} | {tops} | {:.3} | {floor_tops} |",
                sharpest.0, sharpest.1, floor.0
            );
            if std::env::var_os("HANI_HEIGHTS").is_some() {
                let row: Vec<String> = heights.iter().map(|h| format!("{h:.2}")).collect();
                println!("heights {}", row.join(" "));
            }
        }
    }
}

/// Presses of the whole-body Smooth to halve a bump `across` voxels wide on
/// a ball of 48 voxels at 0.25 mm, at `strength`: the count, or `None` past
/// [`FEWEST_SHOWN`].
fn presses_to_half(across: f32, strength: f32) -> Option<usize> {
    let voxel = 0.25;
    let ball = 48.0;
    let (mut volume, centre) = fixture(voxel, ball, Some(across));
    let (mut plain, _) = fixture(voxel, ball, None);
    let top = |volume: &Volume| reach_along(volume, centre, Vec3::Y, voxel, ball - 4.0);
    let height = |volume: &Volume, plain: &Volume| top(volume) - top(plain);
    let first = height(&volume, &plain);
    let mut presses = 0;
    while height(&volume, &plain) > 0.5 * first {
        if presses == FEWEST_SHOWN {
            return None;
        }
        drop(volume.smooth_all_over(strength));
        drop(plain.smooth_all_over(strength));
        presses += 1;
    }
    Some(presses)
}

/// The whole-body Smooth beside the brush it is meant to match: presses to
/// halve a 5- and a 10-voxel bump at 0.25 mm, against passes of the
/// default Smooth brush (3 mm) at the same strength.
fn presses() {
    println!("| bump voxels | strength | passes of the 3 mm brush | presses |");
    println!("|---|---|---|---|");
    let shown = |n: Option<usize>| n.map_or(format!("more than {FEWEST_SHOWN}"), |n| n.to_string());
    for across in [5.0_f32, 10.0] {
        for strength in [0.25_f32, 0.5, 1.0] {
            let brush =
                Brush { kind: BrushKind::Smooth, radius: 3.0, strength, ..Brush::default() };
            let passes = passes_to_half(0.25, across, &brush);
            println!(
                "| {across} | {strength} | {} | {} |",
                shown(passes),
                shown(presses_to_half(across, strength))
            );
        }
    }
}

/// The opening ball, 30 mm across at 0.25 mm, with four horns 1 mm across
/// and 4 mm long standing out of it.
fn opening_ball() -> Volume {
    let voxel = 0.25;
    let mut volume = Volume::new(voxel);
    volume.seed_sphere(Vec3::ZERO, 30.0);
    for towards in [Vec3::Y, Vec3::X, Vec3::NEG_X, Vec3::Z] {
        let (a, b) = (towards * 29.0, towards * 34.0);
        let reach = Vec3::splat(1.0 + 4.0 * voxel);
        let (lo, hi) = volume.voxel_bounds(a.min(b) - reach, a.max(b) + reach);
        volume.edit_voxels(lo, hi, |_, position, value| {
            value.min(capsule(position, a, b, 0.5) / voxel)
        });
    }
    volume.take_dirty(&mut Vec::new());
    volume
}

/// What a press of the whole-body Smooth costs on the opening ball, at 0.5
/// and 1.0, the best of three, with the copy the application makes first.
fn press_cost() {
    let body = opening_ball();
    println!("dense bricks {}", body.stats().dense_bricks);
    println!("| strength | copy ms | press ms, least | processor ms a press | pieces |");
    println!("|---|---|---|---|---|");
    for strength in [0.5_f32, 1.0] {
        let (mut copy_ms, mut press_ms, mut pieces) = (f64::INFINITY, f64::INFINITY, 0);
        let mut processor = 0.0;
        for _ in 0..3 {
            let began = Instant::now();
            let mut copy = body.duplicated(glam::IVec3::ZERO);
            copy_ms = copy_ms.min(began.elapsed().as_secs_f64() * 1000.0);
            let (began, was) = (Instant::now(), processor_ms());
            let done = copy.smooth_all_over(strength);
            press_ms = press_ms.min(began.elapsed().as_secs_f64() * 1000.0);
            processor += (processor_ms() - was) / 3.0;
            pieces = done.pieces;
        }
        println!("| {strength} | {copy_ms:.0} | {press_ms:.0} | {processor:.0} | {pieces} |");
    }
}

/// What presses at 0.5 do to the opening ball's horns: how far the top
/// horn stands out of the ball, in millimetres, after each of four.
fn horns() {
    let mut body = opening_ball();
    let stands = |volume: &Volume| {
        let at = |t: f32| volume.sample_world(Vec3::Y * t);
        let (mut lo, mut hi) = (25.0_f32, 40.0_f32);
        for _ in 0..40 {
            let middle = 0.5 * (lo + hi);
            if (0..20).all(|k| at(middle + k as f32 * 0.1) > 0.0) {
                hi = middle
            } else {
                lo = middle
            }
        }
        0.5 * (lo + hi) - 30.0
    };
    let strength: f32 =
        std::env::var("HANI_STRENGTH").ok().and_then(|v| v.parse().ok()).unwrap_or(0.5);
    // Passes of the 3 mm Smooth brush across the top horn as seen from
    // above, a stamp a quarter radius on the first surface down.
    let mut brushed = body.duplicated(glam::IVec3::ZERO);
    let brush = Brush { kind: BrushKind::Smooth, radius: 3.0, strength, ..Brush::default() };
    let pass = |volume: &mut Volume| {
        let mut scratch = BrushScratch::new();
        let mut x = -6.0_f32;
        while x <= 6.0 {
            let mut y = 40.0_f32;
            while y > 0.0 && volume.sample_world(Vec3::new(x, y, 0.1)) > 0.0 {
                y -= 0.05;
            }
            let point = Vec3::new(x, y, 0.1);
            let normal = volume.gradient_world(point);
            brush.apply(volume, &Stamp::new(point, normal, BrushDirection::Add), &mut scratch);
            x += brush.spacing(0.25);
        }
    };
    println!("| at {strength} | presses: the top horn stands, mm | passes of the brush |");
    println!("|---|---|---|");
    println!("| 0 | {:.2} | {:.2} |", stands(&body), stands(&brushed));
    for times in 1..=4 {
        drop(body.smooth_all_over(strength));
        pass(&mut brushed);
        println!("| {times} | {:.2} | {:.2} |", stands(&body), stands(&brushed));
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("defaults") {
        defaults();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("profile") {
        profile();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("all_over") {
        all_over();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("presses") {
        presses();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("horns") {
        horns();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("press_cost") {
        press_cost();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("cost") {
        cost();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("terrace") {
        terrace();
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("plane") {
        plane();
        return;
    }
    println!(
        "| voxel mm | bump voxels | brush radius voxels | strength | passes to half | \
         ball shrink voxels | band off one, before | after | ms a stamp |"
    );
    println!("|---|---|---|---|---|---|---|---|---|");
    for voxel in [0.25_f32, 0.1] {
        for across in [2.0_f32, 5.0, 10.0, 20.0] {
            // `smooth_reach 20` measures the one bump size only.
            if let Some(only) = std::env::args().nth(1).and_then(|only| only.parse::<f32>().ok())
                && only != across
            {
                continue;
            }
            let radius_voxels = 1.5 * across;
            let ball = (4.0 * radius_voxels).max(40.0);
            for strength in [0.4_f32, 0.8] {
                let brush = Brush {
                    kind: BrushKind::Smooth,
                    radius: radius_voxels * voxel,
                    strength,
                    ..Brush::default()
                };
                let (mut volume, centre) = fixture(voxel, ball, Some(across));
                // The same passes over a ball with nothing on it, alongside:
                // the bump's height is over that, so the shrink is not counted
                // as detail taken away.
                let (mut plain, _) = fixture(voxel, ball, None);
                let mut scratch = scratch();
                let top = |volume: &Volume| reach_along(volume, centre, Vec3::Y, voxel, ball - 4.0);
                let was = top(&plain);
                let height = |volume: &Volume, plain: &Volume| top(volume) - top(plain);
                let first = height(&volume, &plain);
                let before = off_one(&volume, centre, ball, 2.0 * radius_voxels);
                let mut passes = 0;
                let mut spent = 0.0;
                let mut stamps = 0usize;
                while height(&volume, &plain) > 0.5 * first && passes < MOST_PASSES {
                    let started = Instant::now();
                    pass(&mut volume, centre, ball, &brush, &mut scratch);
                    spent += started.elapsed().as_secs_f64();
                    pass(&mut plain, centre, ball, &brush, &mut scratch);
                    passes += 1;
                    stamps +=
                        (4.0 * radius_voxels / (brush.spacing(voxel) / voxel)).round() as usize + 1;
                }
                let per_stamp = spent * 1000.0 / stamps.max(1) as f64;
                let after = off_one(&volume, centre, ball, 2.0 * radius_voxels);
                let shrink = was - top(&plain);

                let passes = if height(&volume, &plain) > 0.5 * first {
                    format!("more than {MOST_PASSES}")
                } else {
                    passes.to_string()
                };
                println!(
                    "| {voxel} | {across} | {radius_voxels} | {strength} | {passes} | \
                     {shrink:.2} | {} of {} | {} of {} | {per_stamp:.2} |",
                    before.1, before.0, after.1, after.0
                );
            }
        }
    }
}
