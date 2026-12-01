// SPDX-License-Identifier: AGPL-3.0-only

//! What paint that reads the shape lays on high ground: the tops of round
//! bosses, a gentle dome, the floors of grooves and a flat, under a
//! drybrush, a sponge and the three films. Issue 240.
//!
//! The tables of the pull request are printed by
//!
//! ```text
//! cargo test --release -p hani-core high_ground_tables -- --ignored --nocapture
//! ```

use glam::{IVec3, Vec3};

use crate::Volume;
use crate::brick::{INSIDE, OUTSIDE};
use crate::paint::layers::Blend;
use crate::paint::occlusion::{POOLING, crease_of};
use crate::paint::stroke::{WASH_FLAT, pooled};
use crate::paint::touch::{Drybrush, Sponge, ball_for, raised, shut};

/// How tall each boss stands, millimetres.
const BOSS_HEIGHT: f32 = 0.5;

/// The bosses' diameters, millimetres, and where along x each stands.
const BOSSES: [(f32, f32); 5] = [(1.0, -24.0), (2.0, -12.0), (4.0, 2.0), (8.0, 20.0), (6.0, 34.0)];

/// Half the plate's length along x and its width along z, millimetres.
const PLATE_X: f32 = 46.0;
const PLATE_Z: f32 = 14.0;

/// How deep the plate is: deep enough that no ball read here sees its
/// underside from above (`stroke.rs`'s `shaped` says what a thin one did).
const PLATE_DEPTH: f32 = 14.0;

/// A plate whose top is y = 0, its signed distance `shape` adds to.
fn plate(voxel: f32, shape: impl Fn(Vec3, f32) -> f32 + Sync) -> Volume {
    let mut volume = Volume::new(voxel);
    let lo = Vec3::new(-PLATE_X - 1.0, -PLATE_DEPTH - 1.0, -PLATE_Z - 1.0);
    let hi = Vec3::new(PLATE_X + 1.0, 3.0, PLATE_Z + 1.0);
    volume.edit_box(lo, hi, move |p, _| {
        let slab = p.y.max(-PLATE_DEPTH - p.y).max(p.x.abs() - PLATE_X).max(p.z.abs() - PLATE_Z);
        (shape(p, slab) / voxel).clamp(INSIDE, OUTSIDE)
    });
    let mut dirty = Vec::new();
    volume.take_dirty(&mut dirty);
    volume
}

/// The plate with the four round flat-topped bosses of [`BOSSES`] along
/// its middle, sharp at the rim.
pub(super) fn bosses(voxel: f32) -> Volume {
    plate(voxel, |p, slab| {
        BOSSES.iter().fold(slab, |d, (diameter, x)| {
            let across = Vec3::new(p.x - x, 0.0, p.z).length() - diameter * 0.5;
            d.min(across.max(p.y - BOSS_HEIGHT).max(-p.y - 1.0))
        })
    })
}

/// The plate with a gentle dome on it: a cap of a ball of 10 mm, 2 mm
/// tall and 12 mm across, at the origin.
pub(super) fn dome(voxel: f32) -> Volume {
    plate(voxel, |p, slab| slab.min((p - Vec3::new(0.0, -8.0, 0.0)).length() - 10.0))
}

/// The high ground chart's dome: a cap of a ball of 6 mm, 1.2 mm tall.
fn small_dome(voxel: f32) -> Volume {
    plate(voxel, |p, slab| slab.min((p - Vec3::new(0.0, SMALL_DOME_Y, 0.0)).length() - 6.0))
}

/// Where the small dome's ball's centre is, below the plate's top.
const SMALL_DOME_Y: f32 = -4.8;

/// The grooves' widths, millimetres, and where along x each runs. Each is
/// a millimetre deep, along z, with a flat floor.
const GROOVES: [(f32, f32); 3] = [(0.5, -12.0), (1.0, 0.0), (2.0, 12.0)];
const GROOVE_DEPTH: f32 = 1.0;

pub(super) fn grooves(voxel: f32) -> Volume {
    plate(voxel, |p, slab| {
        GROOVES.iter().fold(slab, |d, (width, x)| {
            let cut = ((p.x - x).abs() - width * 0.5).max(-GROOVE_DEPTH - p.y);
            d.max(-cut)
        })
    })
}

/// The voxels of the top face of the boss `diameter` mm across at `x`:
/// those within the top's radius of its axis, split at half that radius
/// into its middle and its rim.
fn top_of(volume: &Volume, diameter: f32, x: f32) -> (Vec<IVec3>, Vec<IVec3>) {
    let voxel = volume.voxel_size();
    let y = (BOSS_HEIGHT / voxel).round() as i32;
    let radius = diameter * 0.5;
    let (lo, hi) = volume.voxel_bounds(
        Vec3::new(x - radius, BOSS_HEIGHT, -radius),
        Vec3::new(x + radius, BOSS_HEIGHT, radius),
    );
    let (mut middle, mut rim) = (Vec::new(), Vec::new());
    for z in lo.z..=hi.z {
        for x_at in lo.x..=hi.x {
            let at = IVec3::new(x_at, y, z);
            let from = Vec3::new(x_at as f32 * voxel - x, 0.0, z as f32 * voxel).length();
            // On the top face, and not the voxel of the rim's own corner,
            // whose surface point is on the side as much as on the top.
            if from > radius - voxel {
                continue;
            }
            if from <= radius * 0.5 { middle.push(at) } else { rim.push(at) }
        }
    }
    (middle, rim)
}

/// The surface voxel above `at_mm` on a face whose top is `y_mm`.
fn on_face(volume: &Volume, at_mm: Vec3) -> IVec3 {
    (at_mm / volume.voxel_size()).round().as_ivec3()
}

/// What a drybrush shows and lays, with no direction of travel and the
/// bristles' middle: the catch preview's question.
fn dry_amount(dry: Drybrush, up: f32) -> f32 {
    dry.amount(up, 0.5, 0.5, 1.0)
}

/// How rough what a drybrush lays is over a patch of surface: the largest
/// difference between the amounts at two neighbouring places of `patch`
/// (by its grid, a voxel apart), and the mean amount. A top that stands up
/// is caught evenly across itself; a reading that wobbles shows as a
/// pattern under a threshold (issue 240).
fn roughness(
    volume: &Volume,
    relief: &crate::paint::ball::Relief,
    ball: f32,
    dry: Drybrush,
    patch: &[(IVec3, IVec3)],
) -> (f32, f32) {
    let amounts: std::collections::HashMap<IVec3, f32> = patch
        .iter()
        .map(|(grid, at)| (*grid, dry_amount(dry, raised(volume.rolled_at(relief, *at, ball)))))
        .collect();
    let mut most: f32 = 0.0;
    for (grid, amount) in &amounts {
        for way in [IVec3::X, IVec3::Z] {
            if let Some(next) = amounts.get(&(*grid + way)) {
                most = most.max((amount - next).abs());
            }
        }
    }
    (most, amounts.values().sum::<f32>() / amounts.len().max(1) as f32)
}

/// The face of a top `diameter` mm across at `x` more than `clear` mm in
/// from its rim, by its grid: what [`roughness`] reads.
fn top_patch(volume: &Volume, diameter: f32, x: f32, clear: f32) -> Vec<(IVec3, IVec3)> {
    let (middle, rim) = top_of(volume, diameter, x);
    let voxel = volume.voxel_size();
    middle
        .into_iter()
        .chain(rim)
        .filter(|at| {
            Vec3::new(at.x as f32 * voxel - x, 0.0, at.z as f32 * voxel).length()
                <= diameter * 0.5 - clear
        })
        .map(|at| (at, at))
        .collect()
}

/// The dome's surface within `round` mm of its axis, a voxel apart, by
/// its grid.
fn dome_patch(volume: &Volume, round: f32, ball: f32, centre: f32) -> Vec<(IVec3, IVec3)> {
    let voxel = volume.voxel_size();
    let n = (round / voxel) as i32;
    let mut out = Vec::new();
    for i in -n..=n {
        for j in -n..=n {
            let (x, z) = (i as f32 * voxel, j as f32 * voxel);
            if x * x + z * z > round * round {
                continue;
            }
            let y = centre + (ball * ball - x * x - z * z).sqrt();
            out.push((IVec3::new(i, 0, j), on_face(volume, Vec3::new(x, y, z))));
        }
    }
    out
}

/// A share as a percentage, for the tables.
fn pc(share: f32) -> String {
    format!("{:.0}%", share * 100.0)
}

/// The tables of the pull request: what a drybrush and a sponge lay on the
/// bosses' tops, and what the films and the wash touch lay on a flat, a
/// boss's top, the dome and the grooves' floors at three pooling reaches.
#[test]
#[ignore = "a measurement, not a claim: run by hand, in release"]
fn high_ground_tables() {
    let dry = Drybrush::default();
    let sponge = Sponge::default();
    // `HANI_HIGH_GROUND=touches` or `films` prints one table.
    let only = std::env::var("HANI_HIGH_GROUND").unwrap_or_default();
    for voxel in [0.1_f32, 0.25].into_iter().filter(|_| only != "films") {
        let volume = bosses(voxel);
        let domed = dome(voxel);
        println!("\n## Bosses at {voxel} mm a voxel");
        println!(
            "\n| Brush | Boss | Drybrush, middle caught | rim caught | middle raised | rim raised \
             | Sponge share, middle | rim |"
        );
        println!("|---|---|---|---|---|---|---|---|");
        for radius in [2.0_f32, 4.0, 5.0, 10.0] {
            let ball = ball_for(voxel, radius);
            let relief = volume.relief(ball);
            // Places that are not high ground, which must stay as they
            // were: the plate beside the largest boss's foot, and a gentle
            // dome broader than every brush here.
            let dome_relief = domed.relief(ball);
            for (name, body, read, at) in [
                ("the plate 1 mm off the 8 mm boss", &volume, &relief, Vec3::new(25.0, 0.0, 0.0)),
                ("the dome's top", &domed, &dome_relief, Vec3::new(0.0, 2.0, 0.0)),
                (
                    "the dome's side",
                    &domed,
                    &dome_relief,
                    Vec3::new(4.0, -8.0 + (100.0_f32 - 16.0).sqrt(), 0.0),
                ),
            ] {
                let rolled = body.rolled_at(read, on_face(body, at), ball);
                let up = raised(rolled);
                println!(
                    "| {radius} mm | {name} | {} | | {up:.2} | | {} | |",
                    pc(f32::from(u8::from(dry_amount(dry, up) > 0.0))),
                    pc(sponge.share(up, shut(rolled), 1.0).min(1.0))
                );
            }
            for (diameter, x) in BOSSES {
                let (middle, rim) = top_of(&volume, diameter, x);
                let read = |voxels: &[IVec3]| {
                    let n = voxels.len().max(1) as f32;
                    let (mut caught, mut up_sum, mut share) = (0.0, 0.0, 0.0);
                    for at in voxels {
                        let rolled = volume.rolled_at(&relief, *at, ball);
                        let up = raised(rolled);
                        caught += f32::from(u8::from(dry_amount(dry, up) > 0.0));
                        up_sum += up;
                        share += sponge.share(up, shut(rolled), 1.0).min(1.0);
                    }
                    (caught / n, up_sum / n, share / n)
                };
                let (mid, edge) = (read(&middle), read(&rim));
                // A top a voxel or two across has no rim but its corner.
                let rim_cell = |text: String| if rim.is_empty() { "-".to_string() } else { text };
                println!(
                    "| {radius} mm | {diameter} mm | {} | {} | {:.2} | {} | {} | {} |",
                    pc(mid.0),
                    rim_cell(pc(edge.0)),
                    mid.1,
                    rim_cell(format!("{:.2}", edge.1)),
                    pc(mid.2),
                    rim_cell(pc(edge.2))
                );
            }
            // How even the reading is over the dome's top, a smooth form
            // whose every point is alike: the spread of what is read there
            // is the lattice's, and a drybrush near its threshold shows it
            // as a pattern of squares.
            let mut ups = Vec::new();
            let mut convexes = Vec::new();
            let mut depths = Vec::new();
            let mut caught = 0;
            let step = voxel.max(0.2);
            let n = (3.0 / step) as i32;
            for i in -n..=n {
                for j in -n..=n {
                    let (x, z) = (i as f32 * step, j as f32 * step);
                    if x * x + z * z > 9.0 {
                        continue;
                    }
                    let y = -8.0 + (100.0 - x * x - z * z).sqrt();
                    let rolled =
                        domed.rolled_at(&dome_relief, on_face(&domed, Vec3::new(x, y, z)), ball);
                    ups.push(raised(rolled));
                    convexes.push(rolled.convex);
                    depths.push(rolled.shut_mm);
                    caught += usize::from(dry_amount(dry, raised(rolled)) > 0.0);
                }
            }
            let spread = |values: &[f32]| {
                let low = values.iter().copied().fold(f32::INFINITY, f32::min);
                let high = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                let mean = values.iter().sum::<f32>() / values.len() as f32;
                format!("{low:.2} / {mean:.2} / {high:.2}")
            };
            println!(
                "| {radius} mm | the dome's top, 3 mm round: least / mean / most | {} caught | depth {} mm | convex {} | raised {} | | |",
                pc(caught as f32 / ups.len() as f32),
                spread(&depths),
                spread(&convexes),
                spread(&ups)
            );
            // And a point of the plate far from every boss.
            let flat = on_face(&volume, Vec3::new(-30.0, 0.0, 8.0));
            let rolled = volume.rolled_at(&relief, flat, ball);
            println!(
                "| {radius} mm | the plate | {} | | {:.2} | | {} | |",
                pc(f32::from(u8::from(dry_amount(dry, raised(rolled)) > 0.0))),
                raised(rolled),
                pc(sponge.share(raised(rolled), shut(rolled), 1.0))
            );
        }
        // How even what a drybrush lays is: over a top's face more than the
        // convexity's stencil in from its rim, and over the dome's top.
        let small_domed = small_dome(voxel);
        println!("\n### How rough a drybrush lays at {voxel} mm a voxel");
        println!(
            "\n| Brush | Where | Largest step between neighbours, catch 0.4 | mean | catch 0.6 | mean | catch 0.8 | mean |"
        );
        println!("|---|---|---|---|---|---|---|---|");
        for radius in [2.0_f32, 4.0, 5.0, 10.0] {
            let ball = ball_for(voxel, radius);
            let relief = volume.relief(ball);
            let dome_relief = domed.relief(ball);
            let small_relief = small_domed.relief(ball);
            let mut rows: Vec<(String, &Volume, &crate::paint::ball::Relief, Vec<_>)> = BOSSES
                .iter()
                .filter(|(diameter, _)| *diameter >= 4.0)
                .map(|(diameter, x)| {
                    (
                        format!("{diameter} mm top, more than {:.2} mm in", 0.5 * ball),
                        &volume,
                        &*relief,
                        top_patch(&volume, *diameter, *x, 0.5 * ball),
                    )
                })
                .collect();
            rows.push((
                "the dome, 3 mm round".into(),
                &domed,
                &*dome_relief,
                dome_patch(&domed, 3.0, 10.0, -8.0),
            ));
            rows.push((
                "the chart's dome, 2 mm round".into(),
                &small_domed,
                &*small_relief,
                dome_patch(&small_domed, 2.0, 6.0, SMALL_DOME_Y),
            ));
            for (name, body, read, patch) in rows.into_iter().filter(|row| !row.3.is_empty()) {
                let cells: Vec<String> = [0.4, 0.6, 0.8]
                    .into_iter()
                    .map(|catch| {
                        let (rough, mean) =
                            roughness(body, read, ball, Drybrush { catch, ..dry }, &patch);
                        format!("{rough:.2} | {mean:.2}")
                    })
                    .collect();
                println!("| {radius} mm | {name} | {} |", cells.join(" | "));
            }
        }
    }

    // Across the 4 mm top under a 4 mm brush, from its axis to its rim:
    // where the convexity gives way to the reading of a top.
    if only != "films" {
        let volume = bosses(0.1);
        let ball = ball_for(0.1, 4.0);
        let relief = volume.relief(ball);
        println!("\n### Across the 4 mm top under a 4 mm brush, at 0.1 mm a voxel");
        println!("\n| From its axis | convex | stands | raised | drybrush amount |");
        println!("|---|---|---|---|---|");
        for step in 0..=19 {
            let r = step as f32 * 0.1;
            let rolled = volume.rolled_at(
                &relief,
                on_face(&volume, Vec3::new(2.0 + r, BOSS_HEIGHT, 0.0)),
                ball,
            );
            println!(
                "| {r:.1} mm | {:.2} | {:.2} | {:.2} | {:.2} |",
                rolled.convex,
                rolled.stands,
                raised(rolled),
                dry_amount(dry, raised(rolled))
            );
        }
    }

    // How much of a top a top's middle reads as it widens, a millimetre at
    // a time: it falls smoothly, without a step.
    if only != "films" {
        println!("\n### A top's middle against its width, at 0.25 mm a voxel");
        println!("\n| Brush | Top | stands | raised | drybrush amount |");
        println!("|---|---|---|---|---|");
        for radius in [4.0_f32, 5.0] {
            for (diameter, stands, up) in widening(radius) {
                println!(
                    "| {radius} mm | {diameter} mm | {stands:.2} | {up:.2} | {:.2} |",
                    dry_amount(dry, up)
                );
            }
        }
    }

    for voxel in [0.1_f32, 0.25].into_iter().filter(|_| only != "touches") {
        let (with_bosses, with_dome, with_grooves) = (bosses(voxel), dome(voxel), grooves(voxel));
        println!("\n## Films at {voxel} mm a voxel, pooling {POOLING}");
        println!(
            "\n| Reach | Where | Depth under the ball | Convex | Crease | Wash | Contrast | Glaze \
             | Wash touch |"
        );
        println!("|---|---|---|---|---|---|---|---|---|");
        for reach in [0.5_f32, 1.0, 4.0] {
            let places: Vec<(String, &Volume, IVec3)> = vec![
                ("flat".into(), &with_bosses, on_face(&with_bosses, Vec3::new(-30.0, 0.0, 8.0))),
                (
                    "4 mm boss, top's middle".into(),
                    &with_bosses,
                    on_face(&with_bosses, Vec3::new(2.0, BOSS_HEIGHT, 0.0)),
                ),
                (
                    "8 mm boss, top's middle".into(),
                    &with_bosses,
                    on_face(&with_bosses, Vec3::new(20.0, BOSS_HEIGHT, 0.0)),
                ),
                ("dome's top".into(), &with_dome, on_face(&with_dome, Vec3::new(0.0, 2.0, 0.0))),
                (
                    "dome's side".into(),
                    &with_dome,
                    on_face(&with_dome, Vec3::new(4.0, -8.0 + (100.0_f32 - 16.0).sqrt(), 0.0)),
                ),
            ]
            .into_iter()
            .chain(GROOVES.iter().map(|(width, x)| {
                (
                    format!("{width} mm groove's floor"),
                    &with_grooves,
                    on_face(&with_grooves, Vec3::new(*x, -GROOVE_DEPTH, 0.0)),
                )
            }))
            .collect();
            for (name, volume, at) in places {
                let relief = volume.relief(reach);
                let rolled = volume.rolled_at(&relief, at, reach);
                let crease = crease_of(rolled, POOLING);
                // How thick a full coat lies there, and that as a share of
                // what it lies on a flat.
                let share = |blend: Blend| {
                    let thick = blend.film_thickness(crease).expect("a film");
                    let flat = blend.film_thickness(0.0).expect("a film");
                    format!("{thick:.2} ({})", pc(thick / flat))
                };
                println!(
                    "| {reach} mm | {name} | {:.2} mm | {:.2} | {:.2} | {} | {} | {} | {} |",
                    rolled.shut_mm,
                    rolled.convex,
                    crease,
                    share(Blend::Wash),
                    share(Blend::Contrast),
                    share(Blend::Glaze),
                    pc(pooled(-crease)),
                );
            }
        }
    }
}

/// A small plate, 24 mm square and 8 deep, whose top is y = 0, at a
/// quarter of a millimetre: what the tests read, quick in a debug build.
fn small(shape: impl Fn(Vec3, f32) -> f32 + Sync) -> Volume {
    let voxel = 0.25;
    let mut volume = Volume::new(voxel);
    let half = 12.0;
    volume.edit_box(
        Vec3::new(-half - 1.0, -9.0, -half - 1.0),
        Vec3::new(half + 1.0, 3.0, half + 1.0),
        move |p, _| {
            let slab = p.y.max(-8.0 - p.y).max(p.x.abs() - half).max(p.z.abs() - half);
            (shape(p, slab) / voxel).clamp(INSIDE, OUTSIDE)
        },
    );
    let mut dirty = Vec::new();
    volume.take_dirty(&mut dirty);
    volume
}

/// One round flat top `diameter` mm across and [`BOSS_HEIGHT`] tall at the
/// origin of a small plate.
fn one_boss(diameter: f32) -> Volume {
    small(move |p, slab| {
        let across = Vec3::new(p.x, 0.0, p.z).length() - diameter * 0.5;
        slab.min(across.max(p.y - BOSS_HEIGHT).max(-p.y - 1.0))
    })
}

/// The sponge of the high ground chart (`hani-app`'s `paint_charts`) on a
/// plain flat, where what a sponge reads of the shape is the same at every
/// point: how the coat it lays varies across its strokes, with the
/// strokes one radius apart (as on the chart) and half a radius apart. A
/// measurement for the pull request: the bands on the chart are the
/// strokes', not the reading's.
#[test]
#[ignore = "a measurement, not a claim: run by hand, in release"]
fn a_sponges_bands_on_a_flat() {
    use crate::brush::{Brush, BrushDirection, BrushKind, Stamp};
    use crate::paint::stroke::{Catch, Lay, Mode, PaintStroke, Pigment};
    use crate::paint::touch::Foam;
    let sponge = Sponge { foam: Foam::Smooth, reach: 0.0, ..Sponge::default() };
    let light = Pigment { colour: [238, 232, 214], opacity: 1.0, mode: Mode::Paint };
    for radius in [1.0_f32, 4.0] {
        for (name, apart) in [("a radius", radius), ("half a radius", radius * 0.5)] {
            let mut volume = small(|_, slab| slab);
            let (lo, hi) = volume.voxel_bounds(Vec3::splat(-12.0), Vec3::new(12.0, 2.0, 12.0));
            volume.edit_paint(lo, hi, |_, _, _, _| [42, 40, 44, 255]);
            let brush = Brush { kind: BrushKind::Paint, radius, ..Brush::default() };
            let mut stroke = PaintStroke::new();
            let rows = (16.0 / apart) as i32;
            for row in 0..=rows {
                let z = -8.0 + row as f32 * apart;
                volume.begin_stroke();
                stroke.begin();
                for step in 0..=(16.0 / (radius * 0.25)) as i32 {
                    let at = Vec3::new(-8.0 + step as f32 * radius * 0.25, 0.0, z);
                    let stamp = Stamp::new(at, Vec3::Y, BrushDirection::Add).with_tangent(Vec3::X);
                    let lay = Lay {
                        catch: Catch::Specks(sponge),
                        seed: 11 + row as u32,
                        ..Lay::loaded(light)
                    };
                    stroke.stamp(&mut volume, &brush, &stamp, &lay);
                }
                drop(volume.end_stroke());
            }
            volume.take_dirty(&mut Vec::new());
            // Along z at x = 0, over the strokes' middle, the red channel.
            let voxel = volume.voxel_size();
            let reds: Vec<f32> = (-(4.0 / voxel) as i32..=(4.0 / voxel) as i32)
                .map(|z| f32::from(volume.display_paint().at(IVec3::new(0, 0, z))[0]))
                .collect();
            let low = reds.iter().copied().fold(f32::INFINITY, f32::min);
            let high = reds.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            println!("sponge {radius} mm, strokes {name} apart: red {low:.0} to {high:.0}");
        }
    }
}

/// What the middle of a top reads under a brush of `radius` mm as the top
/// widens from 2 mm to 14, a millimetre at a time: the diameter, how much
/// of a top it is, and how raised.
fn widening(radius: f32) -> Vec<(f32, f32, f32)> {
    (2..=14)
        .map(|diameter| {
            let diameter = diameter as f32;
            let volume = one_boss(diameter);
            let ball = ball_for(volume.voxel_size(), radius);
            let rolled = volume.rolled_at(
                &volume.relief(ball),
                on_face(&volume, Vec3::new(0.0, BOSS_HEIGHT, 0.0)),
                ball,
            );
            (diameter, rolled.stands, raised(rolled))
        })
        .collect()
}

/// A top's middle reads less of a top as the top widens, smoothly: for
/// each millimetre, no more than a straight fall from whole at the
/// brush's radius to nothing at twice it allows, with the rims found up to
/// a fifth of a millimetre past their corners (3/8 under a 4 mm brush);
/// and nothing once it is twice the brush's radius across, where it is a
/// broad flat. A larger brush is what catches a wider top's middle
/// (`docs/help/paints.md`).
#[test]
fn a_tops_middle_reads_less_of_a_top_as_it_widens_and_smoothly() {
    let radius = 4.0;
    let read = widening(radius);
    let mut last = 1.0_f32;
    for (diameter, stands, _) in &read {
        assert!(*stands <= last + 0.02, "{diameter} mm: {stands} after {last}");
        assert!(last - stands <= 1.5 / radius, "{diameter} mm: {stands} after {last}, a step");
        last = *stands;
    }
    assert!(read[0].1 > 0.95 && read[2].1 > 0.95, "a top narrower than the brush: {read:?}");
    assert!(read.last().expect("read").1 < 0.05, "a top much wider than the brush: {read:?}");
}

/// Issue 240, the maintainer's picture: a drybrush much larger than a
/// round flat top caught it round its rim and left its middle bare. Every
/// voxel of a top 4 mm across under a brush of 5 mm is caught now, by the
/// gate a stamp asks and by the preview, and its rim more than its middle.
/// (Before, none of its middle was: `high_ground_tables`.)
#[test]
fn a_drybrush_much_larger_than_a_top_catches_all_of_it() {
    let volume = one_boss(4.0);
    let radius = 5.0;
    let ball = ball_for(volume.voxel_size(), radius);
    let relief = volume.relief(ball);
    let (middle, rim) = top_of(&volume, 4.0, 0.0);
    assert!(middle.len() > 20 && rim.len() > 40, "{} and {}", middle.len(), rim.len());
    let dry = Drybrush::default();
    let read = |at: &IVec3| raised(volume.rolled_at(&relief, *at, ball));
    for at in middle.iter().chain(&rim) {
        let rolled = volume.rolled_at(&relief, *at, ball);
        assert!(dry_amount(dry, read(at)) > 0.0, "{at} on the top is bare: {rolled:?}");
    }
    let mean = |voxels: &[IVec3]| voxels.iter().map(read).sum::<f32>() / voxels.len() as f32;
    assert!(mean(&rim) > mean(&middle), "the rim {} and the middle {}", mean(&rim), mean(&middle));

    // The preview shows what a stroke lays: paint at every vertex of the
    // mesh on the top within the ring.
    let mut scratch = crate::paint::touch::TouchScratch::new();
    let dab = crate::paint::touch::Dab::plain(&volume, Vec3::new(0.0, BOSS_HEIGHT, 0.0), radius);
    let shown = volume.drybrush_would_catch(&dab, dry, &mut scratch);
    let on_top: Vec<f32> = shown
        .points
        .iter()
        .zip(&shown.amounts)
        .filter(|(at, _)| at.y > BOSS_HEIGHT - 0.1 && Vec3::new(at.x, 0.0, at.z).length() < 1.75)
        .map(|(_, amount)| *amount)
        .collect();
    assert!(on_top.len() > 20, "the preview has {} vertices on the top", on_top.len());
    let bare = on_top.iter().filter(|amount| **amount <= 0.0).count();
    assert_eq!(bare, 0, "the preview shows {bare} of the top's {} vertices bare", on_top.len());
}

/// A top that stands up is caught evenly across itself: the review of
/// pull request 256 found the first reading of a top laid the middles of
/// the high ground chart's 4 and 6 mm tops under a 4 mm drybrush in
/// blotches a node across. More than the convexity's stencil in from the
/// rim, no two neighbouring voxels differ by more than a tenth of a full
/// touch, at a light catch, the default and a heavy one, on a top up to
/// the brush's radius across. Not on a top wider than that: one is caught
/// more towards its rim, where it is narrower across a line through a
/// point, and at the drybrush's threshold that rise steps by up to a third
/// of a full touch between voxels at a quarter of a millimetre (the 6 mm
/// top under a 4 mm brush; main steps by 0.36 there at a heavy catch, from
/// the convexity's fall inside the rim). That it does not dip is
/// `high_ground_shapes_tests`' to hold.
#[test]
fn a_top_is_caught_evenly_across_itself() {
    for (diameter, radius, catches) in [
        (3.0_f32, 4.0_f32, &[0.4_f32, 0.6, 0.8][..]),
        (4.0, 4.0, &[0.4, 0.6, 0.8]),
        (4.0, 5.0, &[0.4, 0.6, 0.8]),
    ] {
        let volume = one_boss(diameter);
        let ball = ball_for(volume.voxel_size(), radius);
        let relief = volume.relief(ball);
        let patch = top_patch(&volume, diameter, 0.0, 0.5 * ball);
        assert!(patch.len() > 10, "{} on the {diameter} mm top", patch.len());
        for &catch in catches {
            let dry = Drybrush { catch, streak: 0.0, ..Drybrush::default() };
            let (rough, mean) = roughness(&volume, &relief, ball, dry, &patch);
            assert!(
                rough <= EVEN,
                "the {diameter} mm top under {radius} mm, catch {catch}: steps of {rough}, \
                 {mean} laid"
            );
            // Even, and caught: nothing laid is even too (round three of the
            // review). At the default catch and over, a top up to the
            // brush's radius across takes three quarters of a full touch.
            if catch >= 0.6 && diameter <= radius {
                assert!(
                    mean >= 0.7,
                    "the {diameter} mm top under {radius} mm, catch {catch}: {mean}"
                );
            }
        }
    }
}

/// How much two neighbouring voxels of a top or a dome may differ in what
/// a drybrush lays there, as a share of a full touch.
const EVEN: f32 = 0.1;

/// From a top's middle to its rim a default drybrush lays no less than in
/// the middle, less a little. Between the two, where the convexity has not
/// yet risen, the nodes over the rim read the top along their own tangent
/// planes, which dip into the top's side and come back up, and took that
/// for a fine line and no rim: a 4 mm top under a 4 mm brush read 0.80 of a
/// top 0.4 mm inside its rim, and a drybrush laid 0.33 of a full touch
/// there where the middle took 0.75 (`high_ground_tables`, at a tenth of a
/// millimetre), a dark ring inside a pale rim on the high ground chart.
#[test]
fn a_tops_middle_runs_on_to_its_rim_without_a_dip() {
    let volume = bosses(0.1);
    let ball = ball_for(0.1, 4.0);
    let relief = volume.relief(ball);
    let dry = Drybrush { streak: 0.0, ..Drybrush::default() };
    let laid = |r: f32| {
        let at = on_face(&volume, Vec3::new(2.0 + r, BOSS_HEIGHT, 0.0));
        dry_amount(dry, raised(volume.rolled_at(&relief, at, ball)))
    };
    let middle = laid(0.0);
    assert!(middle > 0.7, "{middle} in the middle");
    for step in 1..=19 {
        let r = step as f32 * 0.1;
        let here = laid(r);
        assert!(here >= middle - 0.1, "{here} at {r} mm from the axis, {middle} in the middle");
    }
}

/// Close tops are each a top: the high ground chart's 4 mm top has a 2 mm
/// top 0.6 mm off it on one side and a 6 mm top 0.6 mm off it on the
/// other. Read as one high ground with them along the line through all
/// three, too wide for a 4 mm brush, its middle read three quarters of a
/// top and a drybrush left a bare patch either side of it (the chart after
/// the review of pull request 256). Along the lines across it that miss its
/// neighbours it is a whole top, and a top is as much a top as its most
/// such line reads: its middle is a whole top, and the top is caught
/// evenly.
#[test]
fn close_tops_are_each_caught_whole() {
    let volume = small(|p, slab| {
        let mut d = slab;
        for (x, diameter) in [(-3.6_f32, 2.0_f32), (0.0, 4.0), (5.6, 6.0)] {
            let across = Vec3::new(p.x - x, 0.0, p.z).length() - diameter * 0.5;
            d = d.min(across.max(p.y - BOSS_HEIGHT).max(-p.y - 1.0));
        }
        d
    });
    let ball = ball_for(volume.voxel_size(), 4.0);
    let relief = volume.relief(ball);
    let at = on_face(&volume, Vec3::new(0.0, BOSS_HEIGHT, 0.0));
    let middle = volume.rolled_at(&relief, at, ball);
    assert!(middle.stands > 0.9, "the middle of the 4 mm top: {middle:?}");
    let patch = top_patch(&volume, 4.0, 0.0, 0.5 * ball);
    assert!(patch.len() > 10, "{} on the 4 mm top", patch.len());
    for catch in [0.4_f32, 0.6, 0.8] {
        let dry = Drybrush { catch, streak: 0.0, ..Drybrush::default() };
        let (rough, mean) = roughness(&volume, &relief, ball, dry, &patch);
        assert!(rough <= EVEN, "catch {catch}: steps of {rough}, {mean} laid");
        if catch >= 0.6 {
            assert!(mean >= 0.7, "catch {catch}: {mean} laid");
        }
    }
}

/// A gentle dome takes an even amount under a drybrush: the review of pull
/// request 256 found the high ground chart's dome laid in a plaid under a
/// 4 mm drybrush, on main as well, and `high_ground_tables` the dome of 10
/// mm under a 10 mm one (on main, steps of 0.79 of a full touch between
/// neighbouring voxels at a quarter of a millimetre). The convexity read
/// from the small ball's centres by their tangent planes, and the depth
/// under the ball from its own, carry an error a node across that the
/// stencil multiplies; where the ball rests on the surface they are not
/// read now.
#[test]
fn a_gentle_dome_is_caught_evenly() {
    for (ball_radius, centre, radius) in [(10.0_f32, -8.0_f32, 10.0_f32), (6.0, SMALL_DOME_Y, 4.0)]
    {
        let domed = small(move |p, slab| {
            slab.min((p - Vec3::new(0.0, centre, 0.0)).length() - ball_radius)
        });
        let ball = ball_for(domed.voxel_size(), radius);
        let relief = domed.relief(ball);
        let patch = dome_patch(&domed, 2.0, ball_radius, centre);
        for catch in [0.4, 0.6, 0.8] {
            let dry = Drybrush { catch, streak: 0.0, ..Drybrush::default() };
            let (rough, mean) = roughness(&domed, &relief, ball, dry, &patch);
            assert!(
                rough <= EVEN,
                "the dome of {ball_radius} mm under {radius} mm, catch {catch}: steps of \
                 {rough}, {mean} laid"
            );
            // Even, and caught where the brush is large enough to find the
            // dome raised: the 10 mm brush's ball reads it 0.9 convex.
            if radius >= 10.0 && catch >= 0.6 {
                assert!(mean >= 0.9, "the dome under {radius} mm, catch {catch}: {mean} laid");
            }
        }
    }
}

/// What is not high ground is read as it was: the plate beside a top's
/// foot, and a dome broader than the brush, whose top is not a step.
#[test]
fn the_ground_beside_a_top_and_a_broad_dome_are_no_tops() {
    let volume = one_boss(3.0);
    let ball = ball_for(volume.voxel_size(), 5.0);
    let relief = volume.relief(ball);
    for x in [2.5_f32, 3.5, 5.0] {
        let rolled = volume.rolled_at(&relief, on_face(&volume, Vec3::new(x, 0.0, 0.0)), ball);
        assert_eq!(rolled.stands, 0.0, "the plate {x} mm off the axis: {rolled:?}");
    }
    let domed = small(|p, slab| slab.min((p - Vec3::new(0.0, -8.0, 0.0)).length() - 10.0));
    let relief = domed.relief(ball);
    for at in [Vec3::new(0.0, 2.0, 0.0), Vec3::new(3.0, -8.0 + 91.0_f32.sqrt(), 0.0)] {
        let rolled = domed.rolled_at(&relief, on_face(&domed, at), ball);
        // What it reads of a top is a few hundredths, the lattice's, and
        // less than its convexity: it adds nothing to what is raised.
        assert!(rolled.stands < 0.1, "the dome at {at}: {rolled:?}");
        assert_eq!(raised(rolled), rolled.convex, "the dome at {at}: {rolled:?}");
    }
}

/// Catch still orders things: the lightest catch takes a top's rim, which
/// is an edge, and not its middle; a middling one takes both.
#[test]
fn the_lightest_catch_takes_a_tops_rim_and_not_its_middle() {
    // A top 4 mm across under a 5 mm brush: the convexity's stencil, 1.5
    // mm here, reaches the rim from all of it but its middle, within 0.4
    // mm of its axis, which only the reading of a top finds.
    let volume = one_boss(4.0);
    let ball = ball_for(volume.voxel_size(), 5.0);
    let relief = volume.relief(ball);
    let (middle, rim) = top_of(&volume, 4.0, 0.0);
    let voxel = volume.voxel_size();
    let middle: Vec<IVec3> = middle
        .into_iter()
        .filter(|at| Vec3::new(at.x as f32, 0.0, at.z as f32).length() * voxel <= 0.4)
        .collect();
    assert!(middle.len() >= 5, "{} in the middle", middle.len());
    let light = Drybrush { catch: 0.2, streak: 0.0, ..Drybrush::default() };
    let caught = |dry: Drybrush, voxels: &[IVec3]| {
        voxels
            .iter()
            .filter(|at| dry.catches(raised(volume.rolled_at(&relief, **at, ball)), 1.0, 0.5, 1.0))
            .count()
    };
    assert_eq!(caught(light, &middle), 0, "the lightest catch took the middle");
    assert!(caught(light, &rim) > 0, "the lightest catch took nothing of the rim");
    let middling = Drybrush { catch: 0.6, streak: 0.0, ..Drybrush::default() };
    assert_eq!(caught(middling, &middle), middle.len());
}

/// A sponge favours a whole top as it does an edge, by its *More on edges*.
#[test]
fn a_sponge_favours_the_whole_of_a_top() {
    let volume = one_boss(4.0);
    let ball = ball_for(volume.voxel_size(), 5.0);
    let relief = volume.relief(ball);
    let (middle, _) = top_of(&volume, 4.0, 0.0);
    let sponge = Sponge::default();
    for at in &middle {
        let rolled = volume.rolled_at(&relief, *at, ball);
        let share = sponge.share(raised(rolled), shut(rolled), 1.0);
        assert!(share > sponge.density + 0.2, "{at}: {share}");
    }
}

/// Issue 240: "Pooling Reach, right now leaves spots it doesn't reach
/// almost entirely unpainted". A larger reach pools wider recesses and
/// leaves the high ground as a smaller one does: the top of a gentle dome
/// takes a wash and a contrast at the largest reach within a few hundredths
/// of what it takes at the usual one, and nine tenths of a flat's or more,
/// while a groove twice the usual ball wide pools at the largest.
#[test]
fn a_larger_pooling_reach_pools_wider_and_thins_the_high_ground_no_more() {
    let domed = small(|p, slab| slab.min((p - Vec3::new(0.0, -8.0, 0.0)).length() - 10.0));
    let top = on_face(&domed, Vec3::new(0.0, 2.0, 0.0));
    let crease = |reach: f32| crease_of(domed.rolled_at(&domed.relief(reach), top, reach), POOLING);
    let (usual, largest) = (crease(1.0), crease(4.0));
    assert!((usual - largest).abs() < 0.03, "the dome's top: {usual} at 1 mm, {largest} at 4");
    for blend in [Blend::Wash, Blend::Contrast, Blend::Glaze] {
        let share = blend.film_thickness(largest).expect("a film")
            / blend.film_thickness(0.0).expect("a film");
        assert!(share > 0.9, "{blend:?} keeps {share} of a flat's on the dome at 4 mm");
    }
    // The wash touch takes a ridge's relief off a flat's share, as on main
    // (round three of the review): at the largest reach what it takes at the
    // usual one.
    assert!(
        (pooled(-largest) - pooled(-usual)).abs() < 0.03,
        "the wash touch keeps {} at 4 mm and {} at 1",
        pooled(-largest),
        pooled(-usual)
    );
    assert!(pooled(-largest) > WASH_FLAT * 0.6, "the wash touch keeps {}", pooled(-largest));

    let grooved = small(|p, slab| slab.max(-(p.x.abs() - 1.0).max(-GROOVE_DEPTH - p.y)));
    let floor = on_face(&grooved, Vec3::new(0.0, -GROOVE_DEPTH, 0.0));
    let pooled_at =
        |reach: f32| crease_of(grooved.rolled_at(&grooved.relief(reach), floor, reach), POOLING);
    assert!(
        pooled_at(4.0) > 0.9 && pooled_at(0.5) < 0.1,
        "the groove's floor: {} at 4 mm, {} at 0.5",
        pooled_at(4.0),
        pooled_at(0.5)
    );
}
