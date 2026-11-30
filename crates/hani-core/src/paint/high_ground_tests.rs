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
const BOSSES: [(f32, f32); 4] = [(1.0, -24.0), (2.0, -12.0), (4.0, 2.0), (8.0, 20.0)];

/// Half the plate's length along x and its width along z, millimetres.
const PLATE_X: f32 = 36.0;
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
        for radius in [2.0_f32, 5.0, 10.0] {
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

    // The preview shows what a stroke lays: every point of the top within
    // the ring.
    let mut scratch = crate::paint::touch::TouchScratch::new();
    let shown =
        volume.drybrush_would_catch(Vec3::new(0.0, BOSS_HEIGHT, 0.0), radius, dry, &mut scratch);
    let on_top = shown
        .iter()
        .filter(|point| {
            point.at.y > BOSS_HEIGHT - 0.1 && Vec3::new(point.at.x, 0.0, point.at.z).length() < 1.75
        })
        .count();
    assert!(
        on_top >= middle.len() + rim.len() - rim.len() / 4,
        "the preview shows {on_top} of the top's {} points",
        middle.len() + rim.len()
    );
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
    assert!(pooled(-largest) > WASH_FLAT * 0.9, "the wash touch keeps {}", pooled(-largest));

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
