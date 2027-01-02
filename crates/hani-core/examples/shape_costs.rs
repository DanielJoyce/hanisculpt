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

use hani_core::paint::catch::{Drybrush, Sponge};
use hani_core::paint::layers::Blend;
use hani_core::paint::stroke::{Catch, Lay, Mode, PaintStroke, Pigment};
use hani_core::{
    Brush, BrushDirection, BrushKind, BrushScratch, FalloffCurve, Stamp, Symmetry, Volume,
};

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

/// The figure in a light coat with a dark wash over the whole of it.
fn washed_figure(voxel: f32) -> Volume {
    let mut volume = figure(voxel);
    let (lo, hi) = volume.voxel_bounds(Vec3::new(-12.0, -2.0, -7.0), Vec3::new(12.0, 32.0, 7.0));
    volume.edit_paint(lo, hi, |_, _, _, _| [230, 225, 215, 255]);
    volume.add_layer("Wash", Blend::Wash).expect("room");
    volume.edit_paint(lo, hi, |_, _, _, _| [40, 30, 20, 255]);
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
    if std::env::var_os("HANI_SHAPE_HOVER").is_some() {
        hover();
        return;
    }
    if std::env::var_os("HANI_SHAPE_ROUND_THREE").is_some() {
        round_three();
        return;
    }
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
        let pigment =
            Pigment { colour: [240, 235, 220], opacity: 1.0, mode: Mode::Paint, ..Pigment::PLAIN };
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
    let pigment =
        Pigment { colour: [240, 235, 220], opacity: 1.0, mode: Mode::Paint, ..Pigment::PLAIN };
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

/// Round three's questions, on the figure at 0.1 mm, the relief worked out
/// in the background as the application does: how long the window's thread
/// spends on it a frame, how soon the whole body is ready for a 1 mm ball,
/// and how soon the chunks under a local sculpt stroke are ready after its
/// end. Each the best of five. Run with `HANI_SHAPE_ROUND_THREE=1`.
fn round_three() {
    use hani_core::paint::ball::{Relief, set_relief_in_background};
    let voxel = 0.1;
    let runs = 5;
    // A frame at 60 a second, less what the window's thread spent on the
    // relief in it: what is copied a frame comes as often as frames do.
    let frame = std::time::Duration::from_micros(
        std::env::var("HANI_SHAPE_FRAME_US").ok().and_then(|us| us.parse().ok()).unwrap_or(16_667),
    );

    // `HANI_SHAPE_ONLY=local` and the like run one part.
    let only = std::env::var("HANI_SHAPE_ONLY").unwrap_or_default();
    let part = |name: &str| only.is_empty() || only == name;

    // The whole body, worked out at once on every core.
    let volume = figure(voxel);
    for radius in [1.0_f32, 0.5, 2.0].into_iter().filter(|_| part("once")) {
        let mut best = f64::INFINITY;
        let mut cpu = f64::INFINITY;
        let mut bytes = 0;
        for _ in 0..runs {
            let began = Instant::now();
            let cpu_began = cpu_ms();
            let relief = Relief::build(&volume, radius);
            best = best.min(began.elapsed().as_secs_f64() * 1000.0);
            cpu = cpu.min(cpu_ms() - cpu_began);
            bytes = relief.resident_bytes();
        }
        eprintln!(
            "    whole body, {radius} mm ball, at once: {best:.0} ms, {cpu:.0} ms of every core's time, {:.1} MB",
            bytes as f64 / 1048576.0
        );
    }

    // The same asked for ahead of need, in the background: from asking to
    // ready, and the most a frame spent on it.
    set_relief_in_background(true);
    let mut ready_best = f64::INFINITY;
    let mut frame_worst: f64 = 0.0;
    for _ in (0..runs).filter(|_| part("ahead")) {
        let mut volume = figure(voxel);
        // A brush of 2 mm has asked for a 1 mm ball on this body.
        let _ = volume.relief_ready(1.0, Vec3::new(0.0, 25.0, 4.0), Vec3::new(0.5, 25.5, 4.5));
        let began = Instant::now();
        volume.ask_relief_ahead();
        let mut worst: f64 = 0.0;
        loop {
            let pumped = Instant::now();
            let news = volume.pump_relief(1);
            worst = worst.max(pumped.elapsed().as_secs_f64() * 1000.0);
            if !news.waiting {
                break;
            }
            std::thread::sleep(frame);
        }
        ready_best = ready_best.min(began.elapsed().as_secs_f64() * 1000.0);
        frame_worst = frame_worst.max(worst);
    }
    eprintln!(
        "    whole body, 1 mm ball, in the background: ready {ready_best:.0} ms after asking; the window's thread at most {frame_worst:.2} ms a frame"
    );

    // A local sculpt stroke over a wash: from its end until the chunks
    // under it are ready again, and what the end itself costs.
    let mut end_best = f64::INFINITY;
    let mut ready_best = f64::INFINITY;
    let mut frame_worst: f64 = 0.0;
    let mut restack_worst: f64 = 0.0;
    let mut whole_best = f64::INFINITY;
    for run in (0..runs).filter(|_| part("local")) {
        let mut volume = washed_figure(voxel);
        let mut dirty = Vec::new();
        volume.take_dirty(&mut dirty);
        loop {
            let news = volume.pump_relief(1);
            volume.take_dirty(&mut dirty);
            if !news.waiting {
                break;
            }
            std::thread::sleep(frame);
        }
        let draw = Brush {
            kind: BrushKind::Draw,
            radius: 2.5,
            strength: 0.3,
            falloff: FalloffCurve::Smooth,
            ..Brush::default()
        };
        volume.begin_stroke();
        for step in 0..4 {
            let at = Vec3::new(0.0, 14.0 + run as f32 * 0.4 + step as f32 * 0.2, 4.5);
            let stamp = Stamp::new(at, Vec3::Z, BrushDirection::Add);
            draw.apply(&mut volume, &stamp, &mut BrushScratch::new());
            volume.take_dirty(&mut dirty);
        }
        let began = Instant::now();
        drop(volume.end_stroke());
        volume.take_dirty(&mut dirty);
        end_best = end_best.min(began.elapsed().as_secs_f64() * 1000.0);
        let mut worst: f64 = 0.0;
        let mut again: f64 = 0.0;
        let mut ready = f64::INFINITY;
        loop {
            let pumped = Instant::now();
            let news = volume.pump_relief(1);
            worst = worst.max(pumped.elapsed().as_secs_f64() * 1000.0);
            if ready.is_infinite() && !volume.relief_busy() {
                ready = began.elapsed().as_secs_f64() * 1000.0;
            }
            let restacked = Instant::now();
            volume.take_dirty(&mut dirty);
            again = again.max(restacked.elapsed().as_secs_f64() * 1000.0);
            if !news.waiting {
                break;
            }
            std::thread::sleep(frame);
        }
        ready_best = ready_best.min(ready);
        whole_best = whole_best.min(began.elapsed().as_secs_f64() * 1000.0);
        frame_worst = frame_worst.max(worst);
        restack_worst = restack_worst.max(again);
    }
    eprintln!(
        "    local sculpt stroke over a wash: its end {end_best:.1} ms; chunks under it ready {ready_best:.0} ms after; the window's thread at most {frame_worst:.2} ms a frame on the relief; the wash put together again where it arrived by {whole_best:.0} ms, at most {restack_worst:.1} ms a frame"
    );

    // A wash just laid over the whole body, so that every brick of it waits
    // for the relief, and a sculpt stroke over them meanwhile: what a stamp
    // takes, and what a frame spends on the relief.
    if part("reach") {
        let mut frame_worst: f64 = 0.0;
        let (mut stamps, mut frames, mut waited) = (0.0, 0.0, 0);
        for _ in 0..runs {
            let mut volume = washed_figure(voxel);
            let mut dirty = Vec::new();
            volume.take_dirty(&mut dirty);
            volume.pump_relief(1);
            volume.begin_stroke();
            for step in 0..40 {
                let turn = step as f32 / 40.0 * std::f32::consts::TAU;
                let normal = Vec3::new(turn.cos(), 0.0, turn.sin());
                let at = Vec3::new(0.0, 15.0, 0.0) + normal * 4.5;
                let draw = Brush { kind: BrushKind::Draw, radius: 2.0, ..Brush::default() };
                let stamp = Stamp::new(at, normal, BrushDirection::Add);
                let began = Instant::now();
                draw.apply(&mut volume, &stamp, &mut BrushScratch::new());
                volume.take_dirty(&mut dirty);
                let stamped = began.elapsed().as_secs_f64() * 1000.0;
                let pumped = Instant::now();
                volume.pump_relief(1);
                let framed = pumped.elapsed().as_secs_f64() * 1000.0;
                stamps += stamped;
                frames += framed;
                waited += usize::from(volume.films_wait_for_relief());
                frame_worst = frame_worst.max(framed);
            }
            drop(volume.end_stroke());
        }
        let count = (runs * 40) as f64;
        eprintln!(
            "    sculpt stamp while a whole wash waits for the relief: {:.2} ms a stamp, and {:.2} ms a frame on the relief, {frame_worst:.2} at most; the wash waited in {waited} of {count} frames",
            stamps / count,
            frames / count
        );
    }

    // A drybrush's first stamp of a size never used: what asking costs the
    // window's thread, and how soon it can be laid.
    let pigment =
        Pigment { colour: [240, 235, 220], opacity: 1.0, mode: Mode::Paint, ..Pigment::PLAIN };
    for radius in [1.0_f32, 5.0].into_iter().filter(|_| part("stamp")) {
        let mut ask_worst: f64 = 0.0;
        let mut ready_best = f64::INFINITY;
        for _ in 0..runs {
            let mut volume = figure(voxel);
            let ball = hani_core::paint::catch::ball_for(voxel, radius);
            let at = Vec3::new(0.0, 15.0, 4.5);
            let (lo, hi) = (at - Vec3::splat(radius), at + Vec3::splat(radius));
            let began = Instant::now();
            let asked = Instant::now();
            let mut ready = volume.relief_ready(ball, lo, hi);
            ask_worst = ask_worst.max(asked.elapsed().as_secs_f64() * 1000.0);
            while !ready {
                let pumped = Instant::now();
                volume.pump_relief(1);
                ask_worst = ask_worst.max(pumped.elapsed().as_secs_f64() * 1000.0);
                std::thread::sleep(frame);
                let asked = Instant::now();
                ready = volume.relief_ready(ball, lo, hi);
                ask_worst = ask_worst.max(asked.elapsed().as_secs_f64() * 1000.0);
            }
            ready_best = ready_best.min(began.elapsed().as_secs_f64() * 1000.0);
            let brush = Brush { kind: BrushKind::Paint, radius, ..Brush::default() };
            let lay =
                Lay { catch: Catch::Raised(Drybrush::default()), seed: 7, ..Lay::loaded(pigment) };
            let mut stroke = PaintStroke::new();
            volume.begin_stroke();
            stroke.begin();
            stroke.stamp(&mut volume, &brush, &Stamp::new(at, Vec3::Z, BrushDirection::Add), &lay);
            drop(volume.end_stroke());
        }
        eprintln!(
            "    drybrush {radius} mm, never used: ready to lay {ready_best:.0} ms after asking; the window's thread at most {ask_worst:.2} ms a frame"
        );
    }
    set_relief_in_background(false);
}

/// The ticket's question (issue 772): how late the sponge's preview is at
/// each new place it hovers, 40 of them 2 mm apart round a ball of 30 mm,
/// each asked as the application asks, with the relief worked out in the
/// background, and how long the thread that asks is held. Run with
/// `HANI_SHAPE_HOVER=1`.
fn hover() {
    use hani_core::paint::ball::set_relief_in_background;
    use hani_core::paint::catch::{CatchScratch, Dab};
    set_relief_in_background(true);
    let middle = |times: &mut Vec<f64>| {
        times.sort_by(f64::total_cmp);
        (times.get(times.len() / 2).copied().unwrap_or(0.0), times.last().copied().unwrap_or(0.0))
    };
    for voxel in [0.25_f32, 0.15] {
        let mut ball = Volume::new(voxel);
        ball.seed_sphere(Vec3::ZERO, 30.0);
        for radius in [0.5_f32, 1.0, 2.0, 5.0] {
            let mut volume = ball.duplicated(glam::IVec3::ZERO);
            let mut scratch = CatchScratch::new();
            let (mut late, mut shown, mut held) = (Vec::new(), Vec::new(), 0.0_f64);
            let cpu_began = cpu_ms();
            for step in 0..40 {
                let turn = step as f32 * 2.0 / 30.0;
                let at = Vec3::new(turn.cos(), 0.3, turn.sin()).normalize() * 30.0;
                let brush = Brush { kind: BrushKind::Paint, radius, ..Brush::default() };
                let stamp = Stamp::new(at, at.normalize(), BrushDirection::Add);
                let dab = Dab {
                    brush,
                    stamp,
                    pigment: Default::default(),
                    symmetry: Symmetry::OFF,
                    centre: Vec3::ZERO,
                };
                let began = Instant::now();
                let mut waited = false;
                loop {
                    let asked = Instant::now();
                    let mesh = volume.sponge_would_catch(&dab, Sponge::default(), &mut scratch);
                    let took = asked.elapsed().as_secs_f64() * 1000.0;
                    held = held.max(took);
                    if !mesh.points.is_empty() {
                        shown.push(took);
                        if waited {
                            late.push(began.elapsed().as_secs_f64() * 1000.0 - took);
                        }
                        break;
                    }
                    waited = true;
                    loop {
                        let pumped = Instant::now();
                        let news = volume.pump_relief(1);
                        held = held.max(pumped.elapsed().as_secs_f64() * 1000.0);
                        if news.arrived {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_micros(200));
                    }
                }
            }
            let cpu = cpu_ms() - cpu_began;
            let waits = late.len();
            let ((late, most), (shown, _)) = (middle(&mut late), middle(&mut shown));
            eprintln!(
                "    voxel {voxel} mm, ring {radius} mm: {waits} of 40 waited, late {late:.0} ms, at most {most:.0}; the preview {shown:.2} ms; the thread held at most {held:.1} ms; every core's time {cpu:.0} ms"
            );
        }
    }
    set_relief_in_background(false);
}

/// The time every thread of this process has run, milliseconds, from
/// `/proc/self/stat` (a hundredth of a second at a time): what a change
/// to the work costs, whatever else shares the machine.
fn cpu_ms() -> f64 {
    let Ok(stat) = std::fs::read_to_string("/proc/self/stat") else {
        return 0.0;
    };
    let after = stat.rsplit_once(')').map_or("", |(_, rest)| rest);
    let fields: Vec<&str> = after.split_whitespace().collect();
    let ticks = |at: usize| fields.get(at).and_then(|f| f.parse::<f64>().ok()).unwrap_or(0.0);
    // utime and stime, the 14th and 15th fields, 11 and 12 after the name.
    (ticks(11) + ticks(12)) * 10.0
}
