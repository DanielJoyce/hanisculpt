// SPDX-License-Identifier: AGPL-3.0-only

//! How long after a project is opened its glazes, washes and contrasts are
//! wrong on the screen: the relief they pool by is worked out in the
//! background, and then a brick a frame is put together again, by frames
//! 16.7 ms apart as the application's are. And what it costs to have them
//! right in the first picture instead.
//!
//! ```text
//! cargo run --release -p hani-core --example films_at_open -- FILE.hani REACH POOLING
//! ```
//!
//! REACH and POOLING are the settings of the application, given to a body on
//! the first frame after it is opened ("late") or before its first picture.

use std::time::{Duration, Instant};

use hani_core::Document;
use hani_core::paint::ball::set_relief_in_background;

const FRAME: Duration = Duration::from_micros(16_667);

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

fn background(bytes: &[u8], reach: f32, pooling: f32, late: bool) {
    let mut doc = open(bytes);
    if !late {
        settings(&mut doc, reach, pooling);
    }
    let began = Instant::now();
    let (bricks, ..) = picture(&mut doc);
    let first = ms(began);
    let (mut together, mut meshing) = (Vec::new(), Vec::new());
    let (mut frames, mut longest, mut arrived) = (0, 0.0_f64, Vec::new());
    loop {
        let frame = Instant::now();
        settings(&mut doc, reach, pooling);
        let mut wait = false;
        let mut news = false;
        for (_, volume) in doc.bodies_mut() {
            news |= volume.films_wait_for_relief();
            let pumped = volume.pump_relief();
            if pumped.arrived {
                arrived.push(ms(began).round());
            }
            news |= pumped.arrived;
            wait |= pumped.waiting;
        }
        if news || frames == 0 {
            let (bricks, put, meshed) = picture(&mut doc);
            if frames > 0 && bricks > 0 {
                together.push(put);
                meshing.push(meshed);
            }
        }
        frames += 1;
        longest = longest.max(ms(frame));
        if !wait {
            break;
        }
        std::thread::sleep(FRAME.saturating_sub(frame.elapsed()));
    }
    println!(
        "  settings late {late}: first picture {first:.0} ms ({bricks} bricks); relief arrived at \
         {arrived:?} ms; all right after {:.0} ms, {frames} frames, the longest {longest:.0} ms",
        ms(began)
    );
    println!(
        "    {} frames put films right, in the median {:.1} ms together and {:.1} ms meshing",
        together.len(),
        median(together),
        median(meshing)
    );
}

fn at_once(bytes: &[u8], reach: f32, pooling: f32) {
    let mut doc = open(bytes);
    settings(&mut doc, reach, pooling);
    let began = Instant::now();
    // As long as the application gives it.
    let until = Instant::now() + Duration::from_secs(1);
    let all = doc.bodies().all(|(_, volume)| volume.read_the_shape_for_films(until));
    let relief = ms(began);
    let (bricks, ..) = picture(&mut doc);
    println!(
        "  relief first: {relief:.0} ms, all of it {all}; the first picture in {:.0} ms ({bricks} bricks)",
        ms(began)
    );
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
        background(&bytes, reach, pooling, true);
        background(&bytes, reach, pooling, false);
        at_once(&bytes, reach, pooling);
    }
}
