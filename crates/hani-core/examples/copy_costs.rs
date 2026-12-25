// SPDX-License-Identifier: AGPL-3.0-only

//! What a copy of a body costs, what the first change to one costs after it
//! (issues 649 and 661), and what the end of a stroke does (issue 674).
//!
//! ```text
//! HANI_CARGO_ALONE=1 scripts/cargo-serial.sh run --release -p hani-core --example copy_costs
//! HANI_CARGO_ALONE=1 scripts/cargo-serial.sh run --release -p hani-core --example copy_costs strokes
//! HANI_CARGO_ALONE=1 scripts/cargo-serial.sh run --release -p hani-core --example copy_costs ends
//! ```
//!
//! On the ball the application opens with (30 mm in radius, 0.25 mm a
//! voxel) and on the same ball at a quarter of that voxel: as it is, masked
//! all over, painted all over, and both. Each row is the least and the
//! median of its runs. With `strokes`, Draw, the mask and paint in place of
//! the copies, on a body no other shares and on a copy whose source lives,
//! which is what a body is while a save of it is being written. With `ends`,
//! the end of such a stroke, where its entry is filed, and an undo of it.
//!
//! At the fine voxel the processor rests before each run. A laptop runs above
//! its steady clock for some seconds of full load and then falls back, by a
//! third on the machine this was written on, and what the untimed setting up
//! of a run took decides which of the two it is timed at: a copy that costs
//! 4 ms in place of 420 made the ring after it look a quarter slower. At
//! 0.25 mm there is no rest: a run of 20 ms after one is timed while the
//! clock is on its way up.
//!
//! Written against the public interface alone, so that it can be laid over
//! an older tree and run there: one from before issue 674, without
//! `packed_behind`.

use std::hint::black_box;
use std::time::Duration;

use glam::{IVec3, Vec3};
use web_time::Instant;

use hani_core::mask_stroke::{MaskOp, MaskStroke};
use hani_core::paint::stroke::{Lay, PaintStroke, Pigment};
use hani_core::{
    Brush, BrushDirection, BrushKind, BrushScratch, Document, Entry, History, Stamp, Symmetry,
    Volume,
};

const RADIUS: f32 = 30.0;

/// How many stamps a ring round the ball is.
const RING: usize = 48;

/// How often a row is run, and how long the processor rests before each.
#[derive(Clone, Copy)]
struct Runs {
    of: usize,
    rest: Duration,
}

/// One row: the least and the median of `runs` of `work`, each on what
/// `make` gives it, whose making and dropping are not timed.
fn row<T, R>(
    label: &str,
    runs: Runs,
    mut make: impl FnMut() -> T,
    mut work: impl FnMut(&mut T) -> R,
) {
    let mut times: Vec<f64> = (0..runs.of)
        .map(|_| {
            let mut on = make();
            std::thread::sleep(runs.rest);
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

/// The box that holds the ball and its band.
fn whole(volume: &Volume) -> (IVec3, IVec3) {
    let reach = Vec3::splat(RADIUS + volume.voxel_size() * 4.0);
    volume.voxel_bounds(-reach, reach)
}

/// The ball with a mask, a coat of paint, or both, over the whole of it,
/// neither of one value in any brick.
fn dressed(voxel: f32, masked: bool, painted: bool) -> Volume {
    let mut volume = ball(voxel);
    let coords: Vec<_> = volume.brick_coords().collect();
    for coord in coords {
        let (lo, hi) = (coord.origin(), coord.max_voxel());
        if masked {
            volume.edit_mask(lo, hi, |cell, _, _| 64 + cell.x.rem_euclid(128) as u8);
        }
        if painted {
            volume.edit_paint(lo, hi, |cell, _, _, _| {
                [cell.x.rem_euclid(256) as u8, cell.y.rem_euclid(256) as u8, 90, u8::MAX]
            });
        }
    }
    volume.take_dirty(&mut Vec::new());
    volume
}

/// Every voxel of the body and its band moved a little: a write to every
/// dense brick of it, in one edit.
fn move_all(volume: &mut Volume) {
    let reach = Vec3::splat(RADIUS + volume.voxel_size() * 4.0);
    volume.edit_box(-reach, reach, |_, value| if value.abs() < 2.0 { value - 0.01 } else { value });
}

/// Every voxel of the mask changed, in one edit.
fn mask_all(volume: &mut Volume) {
    let (lo, hi) = whole(volume);
    volume.edit_mask(lo, hi, |_, _, held| if held == 0 { 0 } else { held ^ 1 });
}

/// Every voxel of the paint changed, in one edit.
fn paint_all(volume: &mut Volume) {
    let (lo, hi) = whole(volume);
    volume.edit_paint(lo, hi, |_, _, [r, g, b, a], _| [r, g, b ^ 1, a]);
}

/// Every voxel of the mask and the paint gone over by an edit that leaves
/// each as it is.
fn change_nothing(volume: &mut Volume) {
    let (lo, hi) = whole(volume);
    volume.edit_mask(lo, hi, |_, _, held| held);
    volume.edit_paint(lo, hi, |_, _, held, _| held);
}

/// What a stroke lays.
#[derive(Clone, Copy)]
enum Laid {
    Draw,
    Mask,
    Paint,
}

/// A ring of forty-eight stamps, in an open stroke.
fn ring(volume: &mut Volume, scratch: &mut BrushScratch, laid: Laid, radius: f32) {
    let brush = |kind| Brush { kind, radius, strength: 0.5, ..Brush::default() };
    let stamps = (0..RING).map(|step| {
        let turn = step as f32 / RING as f32 * std::f32::consts::TAU;
        let normal = Vec3::new(turn.cos(), turn.sin(), 0.35).normalize();
        Stamp::new(normal * RADIUS, normal, BrushDirection::Add)
    });
    volume.begin_stroke();
    match laid {
        Laid::Draw => {
            let brush = brush(BrushKind::Draw);
            stamps.for_each(|stamp| brush.apply(volume, &stamp, scratch));
        }
        Laid::Mask => {
            let brush = brush(BrushKind::Draw);
            let mut stroke = MaskStroke::new(MaskOp::Raise);
            let one = Symmetry::default();
            stamps.for_each(|stamp| {
                stroke.stamp(&brush, volume, &stamp, one, Vec3::ZERO, scratch);
            });
        }
        Laid::Paint => {
            let brush = brush(BrushKind::Paint);
            let pigment = Pigment { opacity: 0.8, ..Pigment::default() };
            let mut stroke = PaintStroke::new();
            stroke.begin();
            stamps.for_each(|stamp| stroke.stamp(volume, &brush, &stamp, &Lay::loaded(pigment)));
        }
    }
}

fn megabytes(bytes: usize) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn heading(volume: &Volume, what: &str) {
    let stats = volume.stats();
    println!(
        "\n== a ball of 30 mm at {} mm{what}: {} dense bricks, {} of mask, {} of paint, {:.1} MB ==\n{:<58}{:>10}{:>10}",
        volume.voxel_size(),
        stats.dense_bricks,
        stats.mask_dense_bricks,
        stats.paint_dense_bricks,
        megabytes(stats.resident_bytes),
        "",
        "least ms",
        "median"
    );
}

fn copies(voxel: f32, runs: Runs) {
    let source = ball(voxel);
    heading(&source, "");
    row("seeded anew", runs, || (), |()| ball(voxel));
    row("a copy (duplicated)", runs, || (), |()| source.duplicated(IVec3::ZERO));
    row("a copy of the shape alone (shape_only)", runs, || (), |()| source.shape_only());
    row("a copy dropped", runs, || Some(source.duplicated(IVec3::ZERO)), |copy| drop(copy.take()));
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
        || in_a_stroke(&source),
        move_all,
    );
    let mut scratch = BrushScratch::new();
    let mut copy = source.duplicated(IVec3::ZERO);
    ring(&mut copy, &mut scratch, Laid::Draw, 3.0);
    let open = copy.recorder_bytes();
    let entry = copy.end_stroke().expect("the ring changed the body");
    println!(
        "a ring's undo: {} bricks, {:.2} MB while the stroke is open, {:.2} MB in the history",
        entry.len(),
        megabytes(open),
        megabytes(entry.bytes()),
    );

    for (what, masked, painted) in [
        (", masked all over", true, false),
        (", painted all over", false, true),
        (", masked and painted all over", true, true),
    ] {
        let source = dressed(voxel, masked, painted);
        heading(&source, what);
        row("a copy (duplicated)", runs, || (), |()| source.duplicated(IVec3::ZERO));
        row(
            "a copy dropped",
            runs,
            || Some(source.duplicated(IVec3::ZERO)),
            |copy| drop(copy.take()),
        );
        let writes: [fn(&mut Volume); 2] = [mask_all, paint_all];
        for (which, write) in ["the mask", "the paint"].into_iter().zip(writes) {
            if which == "the mask" && !masked || which == "the paint" && !painted {
                continue;
            }
            // Written once already, so that no other body holds it.
            let own = || {
                let mut own = source.duplicated(IVec3::ZERO);
                write(&mut own);
                own
            };
            row(&format!("every voxel of {which}, no other body holding it"), runs, own, write);
            row(
                "the same, on a copy whose source lives",
                runs,
                || source.duplicated(IVec3::ZERO),
                write,
            );
            row(
                "the same, on a copy whose source lives, in a stroke",
                runs,
                || in_a_stroke(&source),
                write,
            );
        }
        row(
            "an edit over all of it that changes nothing, on a copy",
            runs,
            || source.duplicated(IVec3::ZERO),
            change_nothing,
        );
    }
}

/// A copy of `source` with a stroke open on it.
fn in_a_stroke(source: &Volume) -> Volume {
    let mut copy = source.duplicated(IVec3::ZERO);
    copy.begin_stroke();
    copy
}

/// Rings of stamps: milliseconds a RING, of forty-eight.
fn strokes(voxel: f32, runs: Runs) {
    let source = dressed(voxel, true, true);
    heading(&source, ", masked and painted all over, a ring of 48 stamps");
    let mut scratch = BrushScratch::new();
    for (name, laid) in [("Draw", Laid::Draw), ("Mask", Laid::Mask), ("Paint", Laid::Paint)] {
        for radius in [3.0, 10.0] {
            // Every brick written once, so that no other body holds any.
            let own = || {
                let mut own = source.duplicated(IVec3::ZERO);
                move_all(&mut own);
                mask_all(&mut own);
                paint_all(&mut own);
                own
            };
            row(&format!("{name}, {radius} mm, no other body"), runs, own, |volume| {
                ring(volume, &mut scratch, laid, radius);
            });
            row(
                &format!("{name}, {radius} mm, a copy, source living"),
                runs,
                || source.duplicated(IVec3::ZERO),
                |volume| ring(volume, &mut scratch, laid, radius),
            );
        }
    }
}

/// The end of a stroke that went over what the same stroke laid before, and
/// an undo of it; then of one edit over the whole of a body.
fn ends(voxel: f32, runs: Runs) {
    let source = ball(voxel);
    heading(&source, ", a ring of 48 stamps over the same ring");
    let mut scratch = BrushScratch::new();
    for (name, laid) in [("Draw", Laid::Draw), ("Mask", Laid::Mask), ("Paint", Laid::Paint)] {
        for radius in [3.0, 10.0] {
            let mut before = source.duplicated(IVec3::ZERO);
            ring(&mut before, &mut scratch, laid, radius);
            before.end_stroke();
            end_of(&format!("{name}, {radius} mm"), runs, || {
                let mut body = before.duplicated(IVec3::ZERO);
                ring(&mut body, &mut scratch, laid, radius);
                body
            });
        }
    }
    let source = dressed(voxel, true, true);
    type Write = fn(&mut Volume);
    let writes: [(&str, Write); 3] =
        [("the shape", move_all), ("the mask", mask_all), ("the paint", paint_all)];
    for (name, write) in writes {
        end_of(&format!("every voxel of {name}"), runs, || {
            let mut body = in_a_stroke(&source);
            write(&mut body);
            body
        });
    }
}

/// The end of the stroke `open` leaves open, and an undo of it.
fn end_of(name: &str, runs: Runs, mut open: impl FnMut() -> Volume) {
    row(&format!("{name}, the end"), runs, &mut open, Volume::end_stroke);
    let mut entry = (0, 0);
    let ended = || {
        let mut body = open();
        let edit = body.end_stroke().expect("a stroke that changed something");
        entry = (edit.len(), edit.bytes());
        (body, Some(edit))
    };
    row(&format!("{name}, an undo"), runs, ended, |(body, edit)| {
        body.apply_edit(edit.take().expect("one undo a run"))
    });
    println!("  the entry: {} bricks, {:.3} MB", entry.0, megabytes(entry.1));
    packed_behind(name, runs, open);
}

/// The entry of that stroke packed by the history behind the window: how long
/// that takes, the longest of it on the calling thread, and an undo of it then.
fn packed_behind(name: &str, runs: Runs, mut open: impl FnMut() -> Volume) {
    let (mut all, mut longest, mut bytes) = (Duration::ZERO, Duration::ZERO, 0);
    let packed = || {
        let mut body = open();
        let edit = body.end_stroke().expect("a stroke that changed something");
        let mut doc = Document::new(body.voxel_size());
        *doc.active_volume_mut() = body;
        let mut history = History::new(usize::MAX);
        history.push(Entry::stroke(doc.active(), edit));
        let began = Instant::now();
        while history.is_packing() {
            let asked = Instant::now();
            history.go_on_packing();
            longest = longest.max(asked.elapsed());
            std::thread::sleep(Duration::from_millis(1));
        }
        all = all.max(began.elapsed());
        bytes = history.stats().bytes;
        (doc, history)
    };
    row(&format!("{name}, an undo once packed"), runs, packed, |(doc, history)| {
        history.undo(doc, &[true])
    });
    println!(
        "  packed: {:.3} MB, in {:.1} ms at the most, {:.3} of them the caller's at one asking",
        megabytes(bytes),
        all.as_secs_f64() * 1000.0,
        longest.as_secs_f64() * 1000.0,
    );
}

fn main() {
    println!("{} threads", rayon::current_num_threads());
    let asked = |mode: &str| std::env::args().any(|argument| argument == mode);
    let laying = asked("strokes") || asked("ends");
    let timed = match laying {
        true if asked("ends") => ends,
        true => strokes,
        false => copies,
    };
    timed(0.25, Runs { of: 41, rest: Duration::ZERO });
    timed(0.0625, Runs { of: 5, rest: Duration::from_secs(if laying { 3 } else { 1 }) });
}
