// SPDX-License-Identifier: AGPL-3.0-only

//! A measurement, thrown away before the pull request.

use hani_core::MirrorAxis;
use hani_core::brush::compound::{Profile, Shape};

use super::super::cross_section_tests::{pixels, pulled};
use super::super::row_tests::{CENTRE, line, moved, pressed, released};
use super::super::test_support::{resampled_to, update};
use super::*;
use crate::app::RadialMessage;
use crate::message::Rail;

fn load() -> String {
    let load = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    load.split(' ').take(1).collect()
}

fn made(plateau: f32, masked: bool, copies: &str) -> Hani {
    let mut app = pulled(Profile { shape: Shape::Smooth, plateau }, 8.0, masked);
    resampled_to(&mut app, 0.2);
    assert!(!app.symmetry_settings().axis(MirrorAxis::X), "a mirror is on");
    match copies {
        "radial 8" => {
            update(&mut app, Message::Radial(RadialMessage::Copies(8.0)));
            update(&mut app, Message::Radial(RadialMessage::Axis(MirrorAxis::Y)));
        }
        "3 mirrors" => {
            for axis in [MirrorAxis::X, MirrorAxis::Y, MirrorAxis::Z] {
                if !app.symmetry_settings().axis(axis) {
                    update(&mut app, Message::SymmetryAxisToggled(axis));
                }
            }
        }
        _ => {}
    }
    app.studio.rows.budget = Some(A_FRAMES_WORTH);
    update(&mut app, Message::Frame);
    app
}

/// Drag `mm` across the middle at `step` an event, an event to a frame.
fn dragged(app: &mut Hani, mm: f32, step: f32) -> Vec<f32> {
    let half = pixels(app, 4.5) / 4.5 * mm / 2.0;
    let (from, to) = ([CENTRE[0] - half, CENTRE[1]], [CENTRE[0] + half, CENTRE[1]]);
    update(app, moved(from));
    update(app, pressed(from));
    update(app, Message::Frame);
    let mut took = Vec::new();
    for &at in &line(from, to, (mm / step).round() as usize)[1..] {
        let began = Instant::now();
        update(app, moved(at));
        update(app, Message::Frame);
        took.push(began.elapsed().as_secs_f32() * 1000.0);
    }
    took
}

#[test]
#[ignore = "a measurement, not a test"]
fn what_a_drag_makes_wait() {
    for (plateau, masked, step) in [
        (0.0, false, 3.0),
        (0.0, false, 0.5),
        (0.6, true, 3.0),
        (0.95, false, 3.0),
        (0.95, true, 3.0),
        (0.95, true, 0.5),
    ] {
        let mut app = made(plateau, masked, "one");
        let took = dragged(&mut app, 18.0, step);
        let mean = took.iter().sum::<f32>() / took.len() as f32;
        let worst = took.iter().copied().fold(0.0, f32::max);
        update(&mut app, released());
        let mut after = Vec::new();
        while app.rows_owed() {
            let began = Instant::now();
            update(&mut app, Message::Frame);
            after.push(began.elapsed().as_secs_f32() * 1000.0);
        }
        println!(
            "one, flat {plateau}, masked {masked}, {step} mm an event: mean {mean:.1} worst {worst:.1} ms; then {} frames, {:.0} ms; load {}",
            after.len(),
            after.iter().sum::<f32>(),
            load()
        );
    }
    for (copies, plateau, masked) in [
        ("one", 0.95, true),
        ("radial 8", 0.95, true),
        ("3 mirrors", 0.95, true),
        ("radial 8", 0.6, true),
        ("3 mirrors", 0.6, true),
        ("3 mirrors", 0.0, true),
        ("radial 8", 0.95, false),
    ] {
        let mut app = made(plateau, masked, copies);
        let took = dragged(&mut app, 18.0, 3.0);
        let worst = took.iter().copied().fold(0.0, f32::max);
        update(&mut app, released());
        let began = Instant::now();
        update(&mut app, Message::RailChosen(Rail::Brush));
        let tool = began.elapsed().as_secs_f32() * 1000.0;
        println!(
            "{copies}, flat {plateau}, masked {masked}: worst frame {worst:.0} ms, another tool waits {tool:.0} ms; load {}",
            load()
        );
    }
}
