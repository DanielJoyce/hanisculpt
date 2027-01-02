// SPDX-License-Identifier: AGPL-3.0-only

//! How long after a project is opened its glazes, washes and contrasts are
//! wrong on the screen: the relief they pool by is worked out in the
//! background, and then as many bricks as a frame has room for are put
//! together again, by frames 16.7 ms apart and at the pace of the
//! application's. What it costs to have them right in the first picture
//! instead; and the same after a stroke over a film, a step of *Pooling* and
//! one of *Pooling reach*, and a drag of either.
//!
//! ```text
//! cargo run --release -p hani-core --example films_at_open -- FILE.hani REACH POOLING
//! ```
//!
//! REACH and POOLING are the settings of the application, given to a body
//! before its first picture.

use std::time::{Duration, Instant};

use glam::{IVec3, Vec3};
use hani_core::brick::BrickCoord;
use hani_core::paint::ball::{films_next, set_relief_in_background};
use hani_core::paint::layers::Blend;
use hani_core::{Brush, BrushDirection, BrushKind, BrushScratch, Document, Stamp, Volume, raycast};

const FRAME: Duration = Duration::from_micros(16_667);
/// What of a frame the application gives films at rest (`FILMS_AT_REST` of its
/// `app/shape_reading.rs`).
const FILMS: Duration = Duration::from_millis(12);

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

fn open(bytes: &[u8]) -> Document {
    hani_core::project::read(&mut &bytes[..]).expect("a project").0
}

/// Put together and mesh what is dirty, as the application's remesh does:
/// how many bricks, and the milliseconds of putting together and of meshing.
fn picture(doc: &mut Document) -> (usize, f64, f64) {
    let mut dirty = Vec::new();
    let began = Instant::now();
    doc.take_dirty(&mut dirty);
    let together = ms(began);
    let began = Instant::now();
    let mut meshes: Vec<_> = dirty.iter().map(|_| Default::default()).collect();
    doc.mesh_dirty(&dirty, &mut meshes);
    (dirty.len(), together, ms(began))
}

fn median(mut of: Vec<f64>) -> f64 {
    of.sort_by(f64::total_cmp);
    of.get(of.len() / 2).copied().unwrap_or(0.0)
}

fn settings(doc: &mut Document, reach: f32, pooling: f32) {
    for (_, volume) in doc.bodies_mut() {
        volume.set_pooling(pooling);
        volume.set_pooling_reach(reach);
    }
}

/// Frames as the application steps them, until no body waits: how long it was
/// until every film was right, how many frames put films right, and the longest
/// frame. `each` is done first in every frame, by its number.
fn frames_with(doc: &mut Document, what: &str, each: impl Fn(&mut Volume, usize)) {
    let mut last = (0, Duration::ZERO);
    let began = Instant::now();
    let (mut together, mut meshing, mut counts) = (Vec::new(), Vec::new(), Vec::new());
    let (mut frames, mut late, mut longest, mut arrived) = (0, 0, 0.0_f64, Vec::new());
    loop {
        let frame = Instant::now();
        let mut wait = false;
        let most = films_next(last.0, last.1, FILMS);
        let mut films = 0;
        for (_, volume) in doc.bodies_mut() {
            each(volume, frames);
            let pumped = volume.pump_relief(most - films);
            if pumped.arrived {
                arrived.push(ms(began).round());
            }
            films += pumped.films;
            wait |= pumped.waiting;
        }
        let taken = Instant::now();
        let (_, put, meshed) = picture(doc);
        if films > 0 {
            last = (films, taken.elapsed());
            together.push(put);
            meshing.push(meshed);
            counts.push(films as f64);
        }
        frames += 1;
        longest = longest.max(ms(frame));
        late += usize::from(frame.elapsed() > FRAME);
        if !wait {
            break;
        }
        std::thread::sleep(FRAME.saturating_sub(frame.elapsed()));
    }
    println!(
        "  {what}: all right after {:.0} ms, {frames} frames, {late} of them over 16.7 ms and the longest {longest:.0}; \
         {} put films right, in the median {:.1} ms together and {:.1} ms meshing for {} bricks; \
         relief arrived at {arrived:?} ms",
        ms(began),
        together.len(),
        median(together),
        median(meshing),
        median(counts),
    );
}

fn frames(doc: &mut Document, what: &str) {
    frames_with(doc, what, |_, _| ());
}

/// An open with the relief read before the first picture or after it.
fn opened(bytes: &[u8], reach: f32, pooling: f32, read_first: bool) -> Document {
    let mut doc = open(bytes);
    settings(&mut doc, reach, pooling);
    let began = Instant::now();
    if read_first {
        // As long as the application gives it.
        let until = Instant::now() + Duration::from_secs(1);
        let all = doc.bodies().all(|(_, volume)| volume.read_the_shape_for_films(until));
        println!("  relief read first in {:.0} ms, all of it {all}", ms(began));
    }
    let (bricks, ..) = picture(&mut doc);
    println!("  first picture after {:.0} ms ({bricks} bricks)", ms(began));
    frames(&mut doc, if read_first { "open, read in time" } else { "open, not read" });
    doc
}

/// A stroke of Clay over a film: twelve stamps, a frame each, and then what
/// is left to put right.
fn stroke(doc: &mut Document) {
    let body = doc.active();
    let volume = doc.volume_mut(body).expect("a body");
    let voxel = volume.voxel_size();
    // The layers that pool, read at every fourth voxel: which bricks hold one.
    let stack = volume.layer_stack();
    let film = |blend| matches!(blend, Blend::Wash | Blend::Glaze | Blend::Contrast);
    let holds = |coord: &BrickCoord| {
        let every = (0..8).flat_map(|z| (0..8).flat_map(move |y| (0..8).map(move |x| [x, y, z])));
        every
            .map(|at| coord.origin() + IVec3::from(at) * 4)
            .any(|at| stack.iter().any(|(meta, paint)| film(meta.blend) && paint.at(at)[3] > 0))
    };
    let mut films: Vec<BrickCoord> = volume.brick_coords().filter(holds).collect();
    films.sort_unstable();
    let Some(film) = films.get(films.len() / 2) else {
        return;
    };
    let middle = (film.origin() + film.max_voxel()).as_vec3() * 0.5 * voxel;
    let out = volume.gradient_world(middle).normalize_or(Vec3::Y);
    let across = out.any_orthonormal_vector();
    let brush = Brush { kind: BrushKind::Clay, radius: 12.0 * voxel, ..Brush::default() };
    let mut scratch = BrushScratch::new();
    volume.begin_stroke();
    let mut longest = 0.0_f64;
    for step in 0..12 {
        let from = middle + across * (step as f32 * 3.0 * voxel) + out * 200.0 * voxel;
        let frame = Instant::now();
        let volume = doc.volume_mut(body).expect("the body");
        if let Some(hit) = raycast(volume, from, -out, 400.0 * voxel) {
            let stamp = Stamp::new(hit.position, hit.normal, BrushDirection::Add);
            brush.apply(volume, &stamp, &mut scratch);
            scratch.finish_frame(volume);
        }
        picture(doc);
        longest = longest.max(ms(frame));
    }
    drop(doc.volume_mut(body).expect("the body").end_stroke());
    picture(doc);
    println!("  a stroke, its longest frame {longest:.0} ms");
    frames(doc, "after the stroke");
}

/// A step of a slider: what its message takes, and then until all is right.
fn step(doc: &mut Document, what: &str, set: impl Fn(&mut Volume)) {
    let began = Instant::now();
    for (_, volume) in doc.bodies_mut() {
        set(volume);
    }
    let (bricks, ..) = picture(doc);
    println!("  {what}: the message took {:.0} ms ({bricks} bricks)", ms(began));
    frames(doc, what);
}

fn main() {
    let mut words = std::env::args().skip(1);
    let path = words.next().expect("a project to open");
    let mut number =
        |usual: f32| words.next().map_or(usual, |word| word.parse().expect("a number"));
    let (reach, pooling) = (number(1.0), number(1.0));
    let bytes = std::fs::read(path).expect("the file");
    set_relief_in_background(true);
    for (_, volume) in open(&bytes).bodies() {
        println!("voxel {} mm", volume.voxel_size());
        for (meta, paint) in volume.layer_stack() {
            println!("  {:?}: painted {}", meta.blend, !paint.is_empty());
        }
    }
    for run in 1..=3 {
        println!("run {run}");
        drop(opened(&bytes, reach, pooling, false));
        let mut doc = opened(&bytes, reach, pooling, true);
        stroke(&mut doc);
        step(&mut doc, "a step of Pooling", |volume| volume.set_pooling(pooling * 0.9));
        step(&mut doc, "a step of Pooling reach", |volume| volume.set_pooling_reach(reach * 0.8));
        // A second of a slider moved in every frame, and then until all is right.
        let at = |frame: usize| 1.0 - frame.min(60) as f32 / 200.0;
        frames_with(&mut doc, "a drag of Pooling", |volume, frame| {
            volume.set_pooling(pooling * at(frame));
        });
        frames_with(&mut doc, "a drag of Pooling reach", |volume, frame| {
            volume.set_pooling_reach(reach * at(frame));
        });
    }
}
