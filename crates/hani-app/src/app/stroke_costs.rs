// SPDX-License-Identifier: AGPL-3.0-only

//! What a stroke costs a frame, for the two things the maintainer found
//! slow on issue 240: "for being just a spray thing, airbrush seems really
//! slow", and "Brushes that use "One Layer" somehow slower than when
//! buildup is selected". A measurement, run by hand in release:
//!
//! ```text
//! cargo test --release -p hani-app -- --ignored --nocapture what_the_airbrush_and_a_layer_cost
//! ```
//!
//! Each stroke is driven through the application's own pointer path, a
//! frame at a time, at 60 frames a second as far as the airbrush can tell
//! (it lays by the time since it last sprayed, and its clock is a test's
//! own, moved on a sixtieth of a second a frame however long the frame took
//! to work out: `AirbrushState::tick`), and undone after, so that every round starts
//! from the same body. Two bodies: the ball the application opens with
//! (0.25 mm), and a figure 30 mm tall at 0.1 mm, the one
//! `hani_core`'s `examples/shape_costs.rs` times the relief on.
//!
//! `HANI_COST_ROUNDS` sets how many rounds (5 unless it says), and
//! `HANI_COST_ONLY` runs only the cases whose label holds it.

use glam::Vec3;
use iced::Vector;

use super::Hani;
use super::phases::{Frame, Phase};
use crate::message::{Message, PaintTouch, PointerButton, PointerEvent, StudioMessage};
use hani_core::{BrushKind, Document, Volume};

const SIZE: Vector = Vector { x: 800.0, y: 600.0 };

/// How many frames a sweep takes, and how many pointer moves come in a
/// frame: a second's sweep with a mouse at 120 reports a second.
const FRAMES: usize = 60;
const MOVES_A_FRAME: usize = 2;

/// How far either side of the middle of the viewport a sweep goes.
const HALF_SWEEP_PX: f32 = 70.0;

fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
}

/// A capsule from `a` to `b` of radius `r`, signed distance in mm.
fn capsule(p: Vec3, a: Vec3, b: Vec3, r: f32) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    (p - (a + ab * t)).length() - r
}

/// The figure of `examples/shape_costs.rs`: legs, a body ringed with folds,
/// arms and a grooved head, 30 mm tall.
pub(super) fn figure(voxel: f32) -> Volume {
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
    volume.mark_everything_dirty();
    volume
}

/// The application with `volume` for its one body, meshed, and the camera
/// framed on it.
pub(super) fn holding(volume: Volume) -> Hani {
    let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
    app.viewport_size = glam::Vec2::new(SIZE.x, SIZE.y);
    app.doc = Document::from_volume(volume);
    app.model_radius_body = app.doc.active();
    app.rebuild_everything();
    app.frame_active();
    update(&mut app, Message::Frame);
    app
}

/// The two bodies, by name.
fn bodies() -> [(&'static str, Hani); 2] {
    [
        ("the opening ball, 0.25 mm", Hani::with_tablet(crate::tablet::Tablet::inert())),
        ("a 30 mm figure, 0.1 mm", holding(figure(0.1))),
    ]
}

/// The pointer at a share of the sweep, 0 to 1.
fn along(share: f32) -> Vector {
    Vector::new(SIZE.x / 2.0 - HALF_SWEEP_PX + 2.0 * HALF_SWEEP_PX * share, SIZE.y / 2.0)
}

/// What one stroke cost.
#[derive(Debug, Clone, Copy, Default)]
struct Cost {
    /// Over the stroke, milliseconds: everything timed, the edit, the
    /// remesh and the picks.
    total: f32,
    edit: f32,
    remesh: f32,
    pick: f32,
    /// The stroke's worst frame.
    worst: f32,
    /// Over the stroke: stamps (sprays for the airbrush), bricks meshed.
    stamps: u32,
    meshed: u32,
    /// The most paint any voxel near the middle of the sweep holds, 0 to 255.
    middle: u8,
}

fn median(mut values: Vec<f32>) -> f32 {
    values.sort_by(f32::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

/// One sweep, by pointer events a frame at a time, and undone after.
fn sweep(app: &mut Hani) -> Cost {
    let press = |app: &mut Hani| {
        update(
            app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: along(0.0),
                size: SIZE,
            }),
        );
    };
    update(app, Message::Pointer(PointerEvent::Moved { position: along(0.0), size: SIZE }));
    update(app, Message::Frame);
    // The airbrush's clock, a sixtieth of a second a frame however long the
    // frame takes to work out, so that it lays the same paint whatever the
    // machine is doing.
    app.painting.airbrush.tick(0.0);
    app.phases.begin_run();
    press(app);
    let moves = FRAMES * MOVES_A_FRAME;
    for frame in 0..FRAMES {
        for step in 1..=MOVES_A_FRAME {
            let at = along((frame * MOVES_A_FRAME + step) as f32 / moves as f32);
            update(app, Message::Pointer(PointerEvent::Moved { position: at, size: SIZE }));
        }
        app.painting.airbrush.tick(1.0 / 60.0);
        update(app, Message::Frame);
    }
    update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    update(app, Message::Frame);
    let frames: Vec<Frame> =
        app.phases.end_run().into_iter().filter(|frame| frame.stroke).collect();
    let middle = app.surface_under(glam::Vec2::new(along(0.5).x, along(0.5).y)).map_or(0, |at| {
        let voxel = (at / app.doc.voxel_size()).round().as_ivec3();
        let volume = app.doc.active_volume();
        let mut most = 0;
        for x in -2..=2 {
            for y in -2..=2 {
                for z in -2..=2 {
                    most = most.max(volume.paint().at(voxel + glam::IVec3::new(x, y, z))[3]);
                }
            }
        }
        most
    });
    let of = |phase: Phase| frames.iter().map(|frame| frame.of(phase)).sum();
    let cost = Cost {
        total: frames.iter().map(Frame::timed_ms).sum(),
        edit: of(Phase::Edit),
        remesh: of(Phase::Remesh),
        pick: of(Phase::Pick),
        worst: frames.iter().map(Frame::timed_ms).fold(0.0, f32::max),
        stamps: frames.iter().map(|frame| frame.stamps).sum(),
        meshed: frames.iter().map(|frame| frame.meshed).sum(),
        middle,
    };
    update(app, Message::Undo);
    update(app, Message::Frame);
    cost
}

/// A case: its label, and how to take up the brush.
type Case = (String, Box<dyn Fn(&mut Hani)>);

fn cases() -> Vec<Case> {
    let mut cases: Vec<Case> = Vec::new();
    // The loaded brush at twice the airbrush's largest too: an airbrush's
    // overspray reaches twice its radius from the middle of the spot.
    let paints = [1.2_f32, 2.5, 5.0, 10.0].into_iter().flat_map(|radius| {
        let touches: &[PaintTouch] = if radius > 5.0 {
            &[PaintTouch::Loaded]
        } else {
            &[PaintTouch::Airbrush, PaintTouch::Loaded]
        };
        touches.iter().map(move |touch| (radius, *touch))
    });
    for (radius, touch) in paints {
        {
            cases.push((
                format!("paint {touch:?}, {radius} mm"),
                Box::new(move |app: &mut Hani| {
                    update(app, Message::BrushKindChanged(BrushKind::Paint));
                    update(app, Message::PaintTouchChosen(touch));
                    update(app, Message::BrushRadiusChanged(radius));
                }),
            ));
        }
    }
    for name in ["Draw", "Clay", "Inflate", "Pinch", "Flatten", "Polish", "Crease"] {
        for build_up in [true, false] {
            cases.push((
                format!("{name}, {}, 3 mm", if build_up { "builds up" } else { "one layer" }),
                Box::new(move |app: &mut Hani| {
                    let index = app
                        .studio
                        .presets
                        .palette()
                        .iter()
                        .position(|(preset, _)| preset.name == name)
                        .unwrap_or_else(|| panic!("there is no brush called {name}"));
                    update(app, Message::Studio(StudioMessage::PresetChosen(index)));
                    update(app, Message::Studio(StudioMessage::BuildUpToggled(build_up)));
                    update(app, Message::BrushRadiusChanged(3.0));
                }),
            ));
        }
    }
    cases
}

/// What the drybrush's and the sponge's preview costs the window's thread,
/// on the figure at 0.1 mm, the pointer on the folds round its body: the
/// least and the median of fifteen, after one to read the shape.
///
/// ```text
/// cargo test --release -p hani-app -- --ignored --nocapture what_the_catch_costs_on_a_figure
/// ```
#[test]
#[ignore = "a measurement, not a claim: run by hand, in release"]
fn what_the_catch_costs_on_a_figure() {
    let mut app = holding(figure(0.1));
    update(&mut app, Message::BrushKindChanged(BrushKind::Paint));
    let centre = glam::Vec2::new(SIZE.x / 2.0, SIZE.y / 2.0);
    let on = app.surface_under(centre).expect("the figure is under the middle of the view");
    for touch in [PaintTouch::Drybrush, PaintTouch::Sponge] {
        update(&mut app, Message::PaintTouchChosen(touch));
        for radius in [2.0_f32, 5.0, 10.0] {
            app.brush.radius = radius;
            app.hover = Some(on);
            let mut batch = hani_gpu::OverlayBatch::default();
            app.add_catch_preview(&mut batch);
            let mut times = Vec::new();
            for _ in 0..15 {
                batch.on_surface.clear();
                let started = web_time::Instant::now();
                app.add_catch_preview(&mut batch);
                times.push(started.elapsed().as_secs_f32() * 1000.0);
            }
            let least = times.iter().copied().fold(f32::INFINITY, f32::min);
            let triangles = batch.on_surface.len() / 3;
            // Off the window's thread, as the overlay asks it: what the
            // window spends asking (the copy of the part under the ring),
            // and how long after the answer is there to draw. The pointer
            // a voxel apart each time, so that each is asked afresh.
            let (mut asking, mut answered) = (Vec::new(), Vec::new());
            for run in 0..15 {
                let offset = app.doc.voxel_size() * (run % 2) as f32;
                app.hover = Some(on + glam::Vec3::new(offset, 0.0, 0.0));
                batch.on_surface.clear();
                let started = web_time::Instant::now();
                app.add_catch_preview_as_it_comes(&mut batch);
                asking.push(started.elapsed().as_secs_f32() * 1000.0);
                while app.dry_preview.is_working() {
                    std::thread::sleep(std::time::Duration::from_micros(200));
                    app.catch_frame();
                }
                answered.push(started.elapsed().as_secs_f32() * 1000.0);
            }
            let least_of = |values: &[f32]| values.iter().copied().fold(f32::INFINITY, f32::min);
            println!(
                "{touch:?} {radius} mm: on the window's thread {least:.2} / {:.2} ms, {triangles} \
                 triangles; off it, asking {:.2} / {:.2} ms, there {:.2} / {:.2} ms after",
                median(times),
                least_of(&asking),
                median(asking.clone()),
                least_of(&answered),
                median(answered.clone()),
            );
        }
    }
}

#[test]
#[ignore = "a measurement, not a claim: run by hand, in release"]
fn what_the_airbrush_and_a_layer_cost() {
    let rounds: usize =
        std::env::var("HANI_COST_ROUNDS").ok().and_then(|text| text.parse().ok()).unwrap_or(5);
    let only = std::env::var("HANI_COST_ONLY").ok();
    let cases: Vec<Case> = cases()
        .into_iter()
        .filter(|(label, _)| only.as_ref().is_none_or(|only| label.contains(only.as_str())))
        .collect();
    for (body, mut app) in bodies() {
        let stats = app.doc.totals();
        println!("\n== {body}: {} dense bricks ==", stats.dense_bricks);
        println!(
            "{:<30}{:>17}{:>17}{:>15}{:>17}{:>15}{:>7}{:>7}{:>8}{:>6}",
            "least / median of rounds, ms",
            "stroke",
            "edit",
            "edit a stamp",
            "remesh",
            "worst frame",
            "pick",
            "stamps",
            "meshed",
            "paint"
        );
        let mut costs: Vec<Vec<Cost>> = vec![Vec::new(); cases.len()];
        // Round by round, so that a spell of load on the machine falls on
        // every case alike.
        for _ in 0..rounds {
            for ((_, take_up), kept) in cases.iter().zip(costs.iter_mut()) {
                take_up(&mut app);
                kept.push(sweep(&mut app));
            }
        }
        for ((label, _), kept) in cases.iter().zip(&costs) {
            let both = |of: &dyn Fn(&Cost) -> f32, places: usize| {
                let values: Vec<f32> = kept.iter().map(of).collect();
                let least = values.iter().copied().fold(f32::INFINITY, f32::min);
                format!("{least:.places$} / {:.places$}", median(values))
            };
            let last = kept.last().copied().unwrap_or_default();
            println!(
                "{label:<30}{:>17}{:>17}{:>15}{:>17}{:>15}{:>7.1}{:>7}{:>8}{:>6}",
                both(&|cost| cost.total, 1),
                both(&|cost| cost.edit, 1),
                both(&|cost| cost.edit / cost.stamps.max(1) as f32, 2),
                both(&|cost| cost.remesh, 1),
                both(&|cost| cost.worst, 1),
                median(kept.iter().map(|cost| cost.pick).collect()),
                last.stamps,
                last.meshed,
                last.middle,
            );
        }
    }
}
