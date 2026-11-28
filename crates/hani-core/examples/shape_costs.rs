// SPDX-License-Identifier: AGPL-3.0-only

//! What reading the shape costs paint, on a body the size of a figure:
//! the rolling ball's relief built by threads, the stack put together, a
//! sculpt stamp over a wash and the stroke's end that works the relief out
//! again, and gated paint stamps.
//!
//! ```text
//! cargo run --release -p hani-core --example shape_costs
//! ```
//!
//! Written against the public interface, so that the same file, less the
//! relief's lines, run on the tree before the rolling ball (`paint/ball.rs`)
//! timed the rays and the one-cell curvature it replaced:
//! `docs/PERFORMANCE.md` has both.

use glam::Vec3;
use web_time::Instant;

use hani_core::paint::layers::Blend;
use hani_core::paint::stroke::{Catch, Lay, Mode, PaintStroke, Pigment};
use hani_core::paint::touch::{Drybrush, Sponge};
use hani_core::{Brush, BrushDirection, BrushKind, BrushScratch, FalloffCurve, Stamp, Volume};

/// A capsule from `a` to `b` of radius `r`, signed distance in mm.
fn capsule(p: Vec3, a: Vec3, b: Vec3, r: f32) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    (p - (a + ab * t)).length() - r
}

/// A figure 30 mm tall: legs, a body, arms and a head, the body ringed with
/// folds half a millimetre deep and the head with fine grooves.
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
        // Folds round the body: tori cut into it.
        for ring in 0..5 {
            let y = 12.0 + ring as f32 * 1.6;
            let q = Vec3::new(p.x, p.y - y, p.z);
            let torus = (Vec3::new(q.x, 0.0, q.z).length() - 4.6).hypot(q.y) - 0.45;
            d = d.max(-torus);
        }
        // Fine grooves over the head.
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

/// `work` timed in a pool of `threads`, the best of `runs`, milliseconds.
fn timed(threads: usize, runs: usize, mut work: impl FnMut() + Send) -> f64 {
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("a pool");
    pool.install(|| {
        (0..runs)
            .map(|_| {
                let began = Instant::now();
                work();
                began.elapsed().as_secs_f64() * 1000.0
            })
            .fold(f64::INFINITY, f64::min)
    })
}

fn main() {
    if std::env::var_os("HANI_SHAPE_ROUND_TWO").is_some() {
        round_two();
        return;
    }
    let most = std::thread::available_parallelism().map_or(1, |n| n.get());
    let counts = hani_core::calibrate::counts(most);
    for voxel in [0.25_f32, 0.1] {
        let began = Instant::now();
        let mut volume = figure(voxel);
        let stats = volume.stats();
        eprintln!(
            "figure at {voxel} mm: {} dense bricks, {:.1} MB, made in {:.0} ms",
            stats.dense_bricks,
            stats.resident_bytes as f64 / 1048576.0,
            began.elapsed().as_secs_f64() * 1000.0
        );

        // What the rolling ball keeps, built whole, by threads.
        for radius in [0.5_f32, 1.0, 2.0] {
            let mut line = String::new();
            let mut bytes = 0;
            for &threads in &counts {
                let ms = timed(threads, 2, || {
                    let relief = hani_core::paint::ball::Relief::build(&volume, radius);
                    bytes = relief.resident_bytes();
                });
                line += &format!(" {threads}: {ms:.0} ms;");
            }
            eprintln!(
                "    relief for a ball of {radius} mm, {:.1} MB, built by threads:{line}",
                bytes as f64 / 1048576.0
            );
        }

        // A coat over everything and a wash layer over that: the whole
        // body put together, as a pooling change or a first wash does.
        let (lo, hi) =
            volume.voxel_bounds(Vec3::new(-12.0, -2.0, -7.0), Vec3::new(12.0, 32.0, 7.0));
        volume.edit_paint(lo, hi, |_, _, _, _| [230, 225, 215, 255]);
        volume.add_layer("Wash", Blend::Wash).expect("room");
        volume.edit_paint(lo, hi, |_, _, _, _| [40, 30, 20, 255]);
        let mut dirty = Vec::new();
        // The first put together builds whatever the shape is read from.
        let began = Instant::now();
        volume.take_dirty(&mut dirty);
        eprintln!(
            "    first put together, {} bricks: {:.0} ms",
            dirty.len(),
            began.elapsed().as_secs_f64() * 1000.0
        );
        let mut line = String::new();
        for &threads in &counts {
            let mut toggle = 0;
            let ms = timed(threads, 2, || {
                // A change of pooling puts every painted brick together.
                toggle += 1;
                volume.set_pooling(if toggle % 2 == 0 { 2.0 } else { 2.5 });
                volume.take_dirty(&mut dirty);
            });
            line += &format!(" {threads}: {ms:.0} ms;");
        }
        eprintln!("    whole stack put together again, by threads:{line}");

        // A sculpt stamp with the wash in the stack, and the stroke's end.
        let draw = Brush {
            kind: BrushKind::Draw,
            radius: 2.0,
            strength: 0.3,
            falloff: FalloffCurve::Smooth,
            ..Brush::default()
        };
        let mut stamps = Vec::new();
        let mut ends = Vec::new();
        for round in 0..3 {
            volume.begin_stroke();
            let began = Instant::now();
            let count = 12;
            for step in 0..count {
                let turn =
                    (step as f32 / count as f32 + round as f32 * 0.1) * std::f32::consts::TAU;
                let normal = Vec3::new(turn.cos(), 0.0, turn.sin());
                let at = Vec3::new(0.0, 15.0, 0.0) + normal * 4.5;
                draw.apply(
                    &mut volume,
                    &Stamp::new(at, normal, BrushDirection::Add),
                    &mut BrushScratch::new(),
                );
                volume.take_dirty(&mut dirty);
            }
            stamps.push(began.elapsed().as_secs_f64() * 1000.0 / count as f64);
            let began = Instant::now();
            drop(volume.end_stroke());
            volume.take_dirty(&mut dirty);
            ends.push(began.elapsed().as_secs_f64() * 1000.0);
        }
        eprintln!(
            "    sculpt stamp over a wash, with its put together: {:.1} ms a stamp; stroke's end: {:.0} ms ({:?})",
            stamps.iter().sum::<f64>() / stamps.len() as f64,
            ends.iter().sum::<f64>() / ends.len() as f64,
            ends.iter().map(|ms| ms.round()).collect::<Vec<_>>()
        );

        // Gated paint stamps on the body, the live path.
        let pigment = Pigment { colour: [240, 235, 220], opacity: 1.0, mode: Mode::Paint };
        for (name, catch) in [
            ("drybrush", Catch::Raised(Drybrush::default())),
            ("sponge", Catch::Specks(Sponge::default())),
        ] {
            for radius in [1.5_f32, 5.0] {
                let brush = Brush { kind: BrushKind::Paint, radius, ..Brush::default() };
                let lay = Lay { catch, seed: 7, ..Lay::loaded(pigment) };
                let mut line = String::new();
                for &threads in &counts {
                    let mut stroke = PaintStroke::new();
                    let mut step = 0;
                    let ms = timed(threads, 3, || {
                        volume.begin_stroke();
                        stroke.begin();
                        for _ in 0..8 {
                            step += 1;
                            let turn = step as f32 * 0.37;
                            let normal = Vec3::new(turn.cos(), 0.0, turn.sin());
                            let at = Vec3::new(0.0, 15.0, 0.0) + normal * 4.5;
                            stroke.stamp(
                                &mut volume,
                                &brush,
                                &Stamp::new(at, normal, BrushDirection::Add).with_tangent(Vec3::Y),
                                &lay,
                            );
                        }
                        drop(volume.end_stroke());
                    }) / 8.0;
                    line += &format!(" {threads}: {ms:.2};");
                }
                eprintln!("    {name} stamp, {radius} mm brush, ms a stamp by threads:{line}");
            }
        }
    }
}

/// Round two's questions, on the figure at 0.1 mm: what the first stamp of
/// a brush size never used costs over a later one, what the first put
/// together of a wash costs laid on part of the body and on all of it, and
/// what the end of a local sculpt stroke costs with a wash in the stack.
/// Run with `HANI_SHAPE_ROUND_TWO=1`.
fn round_two() {
    let voxel = 0.1;
    let pigment = Pigment { colour: [240, 235, 220], opacity: 1.0, mode: Mode::Paint };
    for (name, catch) in [
        ("drybrush", Catch::Raised(Drybrush::default())),
        ("sponge", Catch::Specks(Sponge::default())),
    ] {
        for radius in [1.0_f32, 1.5, 5.0] {
            let mut volume = figure(voxel);
            let brush = Brush { kind: BrushKind::Paint, radius, ..Brush::default() };
            let lay = Lay { catch, seed: 7, ..Lay::loaded(pigment) };
            let mut stroke = PaintStroke::new();
            volume.begin_stroke();
            stroke.begin();
            let mut times = Vec::new();
            for step in 0..24 {
                // Along the body, a fifth of the radius a stamp, as a
                // stroke is laid.
                let at = Vec3::new(0.0, 12.5 + step as f32 * radius * 0.2, 4.5);
                let stamp = Stamp::new(at, Vec3::Z, BrushDirection::Add).with_tangent(Vec3::Y);
                let began = Instant::now();
                stroke.stamp(&mut volume, &brush, &stamp, &lay);
                times.push(began.elapsed().as_secs_f64() * 1000.0);
            }
            drop(volume.end_stroke());
            let later = &times[1..];
            let mean = later.iter().sum::<f64>() / later.len() as f64;
            let most = later.iter().copied().fold(0.0, f64::max);
            eprintln!(
                "    {name} {radius} mm, never used: first stamp {:.1} ms; later ones {mean:.1} ms on average, {most:.1} at most",
                times[0]
            );
        }
    }

    // A wash laid on the head alone, then on all of it.
    let mut volume = figure(voxel);
    let mut dirty = Vec::new();
    let (lo, hi) = volume.voxel_bounds(Vec3::new(-12.0, -2.0, -7.0), Vec3::new(12.0, 32.0, 7.0));
    volume.edit_paint(lo, hi, |_, _, _, _| [230, 225, 215, 255]);
    volume.take_dirty(&mut dirty);
    volume.add_layer("Wash", Blend::Wash).expect("room");
    let (head_lo, head_hi) =
        volume.voxel_bounds(Vec3::new(-4.5, 21.0, -4.5), Vec3::new(4.5, 29.5, 4.5));
    volume.edit_paint(head_lo, head_hi, |_, _, _, _| [40, 30, 20, 255]);
    let began = Instant::now();
    volume.take_dirty(&mut dirty);
    eprintln!(
        "    first put together of a wash on the head, {} bricks: {:.0} ms",
        dirty.len(),
        began.elapsed().as_secs_f64() * 1000.0
    );
    volume.edit_paint(lo, hi, |_, _, _, _| [40, 30, 20, 255]);
    let began = Instant::now();
    volume.take_dirty(&mut dirty);
    eprintln!(
        "    then on all of it, {} bricks: {:.0} ms",
        dirty.len(),
        began.elapsed().as_secs_f64() * 1000.0
    );

    // A local sculpt stroke over the wash: one 5 mm stamp's worth.
    let draw = Brush {
        kind: BrushKind::Draw,
        radius: 2.5,
        strength: 0.3,
        falloff: FalloffCurve::Smooth,
        ..Brush::default()
    };
    let mut ends = Vec::new();
    for round in 0..3 {
        volume.begin_stroke();
        for step in 0..4 {
            let at = Vec3::new(0.0, 14.0 + round as f32 * 1.6 + step as f32 * 0.2, 4.5);
            draw.apply(
                &mut volume,
                &Stamp::new(at, Vec3::Z, BrushDirection::Add),
                &mut BrushScratch::new(),
            );
            volume.take_dirty(&mut dirty);
        }
        let began = Instant::now();
        drop(volume.end_stroke());
        volume.take_dirty(&mut dirty);
        ends.push(began.elapsed().as_secs_f64() * 1000.0);
    }
    eprintln!(
        "    end of a local sculpt stroke over the wash: {:?} ms",
        ends.iter().map(|ms| ms.round()).collect::<Vec<_>>()
    );
}
