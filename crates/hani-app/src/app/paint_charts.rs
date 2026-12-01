// SPDX-License-Identifier: AGPL-3.0-only

//! Pictures of the paints on a panel of folds and tentacles, made by the
//! engine, to be held against the maintainer's photograph of speedpaint on
//! bottle toppers (2026-11-28): every ridge pale, every fold deep, the run
//! between smooth, fine lines as firm as broad folds. The preview ball's
//! shallow bumps are a poor stand-in for that.
//!
//! ```text
//! HANI_PAINT_CHART=/some/dir cargo test -p hani-app charts_of_the_paints -- --ignored
//! ```
//!
//! Written against the core's public interface only, so that the same file
//! makes the same pictures of the tree before the rolling ball
//! (`hani_core::paint::ball`).

use glam::{IVec3, Vec2, Vec3};
use hani_core::Volume;
use hani_core::brush::{Brush, BrushDirection, BrushKind, Stamp};
use hani_core::paint::layers::Blend;
use hani_core::paint::stroke::{Catch, Lay, Mode, PaintStroke, Pigment};
use hani_core::paint::touch::{Drybrush, Sponge};

/// The panel's voxel: a figure worked finely.
const VOXEL: f32 = 0.1;
/// Half the panel's width, millimetres.
const HALF: f32 = 8.0;

/// A tentacle: a tube lying half sunk along a wave across the panel.
struct Tube {
    z: f32,
    amplitude: f32,
    frequency: f32,
    phase: f32,
    radius: f32,
}

const TUBES: [Tube; 7] = [
    Tube { z: -0.6, amplitude: 0.5, frequency: 0.7, phase: 0.0, radius: 0.35 },
    Tube { z: 0.55, amplitude: 0.6, frequency: 0.6, phase: 0.8, radius: 0.6 },
    Tube { z: 2.05, amplitude: 0.5, frequency: 0.65, phase: 1.5, radius: 0.8 },
    Tube { z: 3.85, amplitude: 0.7, frequency: 0.55, phase: 2.2, radius: 0.9 },
    Tube { z: 5.55, amplitude: 0.5, frequency: 0.75, phase: 0.4, radius: 0.6 },
    Tube { z: 6.85, amplitude: 0.4, frequency: 0.8, phase: 2.9, radius: 0.45 },
    Tube { z: 7.75, amplitude: 0.3, frequency: 0.9, phase: 1.1, radius: 0.3 },
];

/// The panel's signed distance at `p`, millimetres: a slab whose top is
/// y = 0, tentacles across its far half with gaps a few tenths of a
/// millimetre between them, fine lines engraved across the near left, and
/// a broad hollow on the near right.
fn panel(p: Vec3) -> f32 {
    let mut d = p.y.max(-p.y - 3.0).max(p.x.abs() - HALF).max(p.z.abs() - HALF);
    for tube in &TUBES {
        let wave = tube.z + tube.amplitude * (p.x * tube.frequency + tube.phase).sin();
        let slope = tube.amplitude * tube.frequency * (p.x * tube.frequency + tube.phase).cos();
        let across = (p.z - wave) / (1.0 + slope * slope).sqrt();
        let round = Vec2::new(across, p.y - tube.radius * 0.45).length() - tube.radius;
        let within = round.max(p.x.abs() - HALF + 0.3);
        d = d.min(within);
    }
    // Fine lines, 0.15 mm wide and 0.3 deep, and one 0.3 wide.
    for (index, width) in [0.15_f32, 0.15, 0.15, 0.3].into_iter().enumerate() {
        let z = -6.5 + index as f32 * 1.3 + 0.2 * (p.x * 1.3).sin();
        let line = ((p.z - z).abs() - width * 0.5).max(-p.y - 0.3).max(p.x + 0.5).max(-p.x - 7.0);
        d = d.max(-line);
    }
    // A broad hollow, five millimetres across and nine tenths deep.
    let hollow = (p - Vec3::new(4.2, 2.6, -4.2)).length() - 3.5;
    d.max(-hollow)
}

/// Thin forms on a slab: rods 1, 2 and 3 mm thick lying on it, a blade
/// 1.5 mm thick on its edge, and a fold of a cloak, a sheet 1.2 mm thick
/// bent over on itself. What a drybrush must find crests on however thin.
fn thin_forms(p: Vec3) -> f32 {
    let mut d = p.y.max(-p.y - 3.0).max(p.x.abs() - HALF).max(p.z.abs() - HALF);
    for (z, radius) in [(-6.0_f32, 0.5_f32), (-3.5, 1.0), (-0.5, 1.5)] {
        let rod = Vec2::new(p.z - z, p.y - radius).length() - radius;
        d = d.min(rod.max(p.x.abs() - HALF + 0.3));
    }
    // A blade on its edge, 1.5 mm thick and 2 high.
    let blade = ((p.z - 2.5).abs() - 0.75).max(p.y - 2.0).max(p.x.abs() - HALF + 0.3);
    d = d.min(blade);
    // A fold: a sheet 1.2 mm thick round a half cylinder of 1.5 mm, lying
    // along x at z = 6.
    let r = Vec2::new(p.z - 6.0, p.y).length();
    let fold = (r - 1.5).abs() - 0.6;
    d.min(fold.max(-p.y).max(p.x.abs() - HALF + 0.3))
}

/// The shapes round three of the review of pull request 256 found the
/// reading of high ground wrong on (issue 240): a dish cut into the plate,
/// an oblong 2 by 6 mm, a ridge 3 mm wide and panels between lines 0.5 mm
/// wide.
fn round_three(p: Vec3) -> f32 {
    let mut d = p.y.max(-p.y - 3.0).max(p.x.abs() - HALF).max(p.z.abs() - HALF);
    let dish = (p - Vec3::new(-4.0, 1.5, -4.0)).length() - 3.0;
    d = d.max(-dish);
    let oblong =
        ((p.x - 3.5).abs() - 1.0).max((p.z + 4.5).abs() - 3.0).max(p.y - 0.5).max(-p.y - 1.0);
    d = d.min(oblong);
    let ridge =
        ((p.z - 1.5).abs() - 1.5).max((p.x + 4.0).abs() - 3.0).max(p.y - 0.5).max(-p.y - 1.0);
    d = d.min(ridge);
    if p.x > 1.0 && p.z > 1.0 {
        let fx = p.x - 1.0 - ((p.x - 1.0) / 3.0).round() * 3.0;
        let fz = p.z - 1.0 - ((p.z - 1.0) / 3.0).round() * 3.0;
        let line = |f: f32| (f.abs() - 0.25).max(-0.3 - p.y);
        d = d.max(-line(fx)).max(-line(fz));
    }
    d
}

/// High ground, issue 240: round flat-topped bosses 1, 2, 4 and 6 mm
/// across and half a millimetre tall in a row along the far side of a
/// slab, a cluster of three close together on the near left, as in the
/// maintainer's picture, and a gentle dome (a cap of a ball of 6 mm,
/// 1.2 mm tall) on the near right. What a drybrush and a sponge must catch
/// all over, and a wash and a contrast must tint as they do a flat.
fn bosses(p: Vec3) -> f32 {
    let mut d = p.y.max(-p.y - 3.0).max(p.x.abs() - HALF).max(p.z.abs() - HALF);
    for (x, z, diameter) in [
        (-6.8_f32, -5.0_f32, 1.0_f32),
        (-4.6, -5.0, 2.0),
        (-1.0, -5.0, 4.0),
        (4.6, -5.0, 6.0),
        (-5.0, 3.0, 2.4),
        (-2.5, 3.2, 2.2),
        (-3.8, 5.5, 2.0),
    ] {
        let across = Vec2::new(p.x - x, p.z - z).length() - diameter * 0.5;
        d = d.min(across.max(p.y - 0.5).max(-p.y - 1.0));
    }
    let dome = (p - Vec3::new(4.2, -4.8, 3.8)).length() - 6.0;
    d.min(dome)
}

fn fixture(shape: fn(Vec3) -> f32) -> Volume {
    let mut volume = Volume::new(VOXEL);
    // Above the tallest form, the 3 mm rod, by half a millimetre.
    let reach = Vec3::new(HALF + 0.5, 3.5, HALF + 0.5);
    volume.edit_box(Vec3::new(-reach.x, -3.5, -reach.z), reach, |position, _| {
        (shape(position) / VOXEL).clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
    });
    let mut dirty = Vec::new();
    volume.take_dirty(&mut dirty);
    volume
}

/// The whole panel's paint at once: everything within `bounds`.
fn coat(volume: &mut Volume, rgb: [u8; 3]) {
    let (lo, hi) = volume.voxel_bounds(Vec3::new(-9.0, -4.0, -9.0), Vec3::new(9.0, 4.0, 9.0));
    volume.edit_paint(lo, hi, |_, _, _, _| [rgb[0], rgb[1], rgb[2], 255]);
}

/// Strokes of `lay` across the panel along x, one a row, rows `radius`
/// apart, a stamp every quarter radius.
fn stroked(volume: &mut Volume, radius: f32, lay: Lay) {
    let brush = Brush { kind: BrushKind::Paint, radius, ..Brush::default() };
    let mut stroke = PaintStroke::new();
    let rows = (2.0 * HALF / radius).ceil() as i32;
    for row in 0..=rows {
        let z = -HALF + row as f32 * radius;
        volume.begin_stroke();
        stroke.begin();
        let steps = (2.0 * HALF / (radius * 0.25)).ceil() as i32;
        for step in 0..=steps {
            let x = -HALF + step as f32 * radius * 0.25;
            // On the surface under the stroke, from above.
            let mut at = Vec3::new(x, 3.5, z);
            for _ in 0..80 {
                let d = volume.sample_world(at) * VOXEL;
                if d < VOXEL * 0.05 {
                    break;
                }
                at.y -= d.max(VOXEL * 0.2);
            }
            let normal = volume.gradient_world(at);
            let stamp = Stamp::new(at, normal, BrushDirection::Add).with_tangent(Vec3::X);
            stroke.stamp(volume, &brush, &stamp, &Lay { seed: 11 + row as u32, ..lay });
        }
        drop(volume.end_stroke());
    }
    let mut dirty = Vec::new();
    volume.take_dirty(&mut dirty);
}

/// The panel looked at from above and in front, `size` pixels square, lit
/// from the upper left, each pixel its paint as the stack puts it
/// together.
fn picture(volume: &Volume, size: usize) -> Vec<[u8; 3]> {
    let toward = Vec3::new(0.0, 1.0, 0.75).normalize();
    let right = Vec3::X;
    let up = toward.cross(right).normalize();
    let light = Vec3::new(-0.45, 0.85, 0.35).normalize();
    let mut out = Vec::with_capacity(size * size);
    let span = HALF * 2.1;
    for y in 0..size {
        for x in 0..size {
            let flat = (Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / size as f32 - 0.5) * span;
            let mut at = right * flat.x - up * flat.y + toward * 12.0;
            let mut hit = None;
            for _ in 0..400 {
                let d = volume.sample_world(at) * VOXEL;
                if d < VOXEL * 0.05 {
                    hit = Some(at);
                    break;
                }
                at -= toward * d.max(VOXEL * 0.1);
                if at.dot(toward) < -6.0 {
                    break;
                }
            }
            let Some(point) = hit else {
                out.push([40, 40, 44]);
                continue;
            };
            let normal = volume.gradient_world(point);
            // The paint, interpolated over the voxels round the point that
            // hold any.
            let grid = point / VOXEL;
            let base = grid.floor();
            let f = grid - base;
            let mut sum = [0.0_f32; 3];
            let mut weight = 0.0;
            for corner in 0..8 {
                let offset = IVec3::new(corner & 1, corner >> 1 & 1, corner >> 2);
                let w = (if offset.x == 1 { f.x } else { 1.0 - f.x })
                    * (if offset.y == 1 { f.y } else { 1.0 - f.y })
                    * (if offset.z == 1 { f.z } else { 1.0 - f.z });
                let rgba = volume.display_paint().at(base.as_ivec3() + offset);
                if rgba[3] == 0 {
                    continue;
                }
                for c in 0..3 {
                    sum[c] += w * f32::from(rgba[c]);
                }
                weight += w;
            }
            let albedo = if weight > 0.0 {
                sum.map(|c| c / weight / 255.0)
            } else {
                [150.0 / 255.0, 140.0 / 255.0, 130.0 / 255.0]
            };
            let lit = 0.3 + 0.8 * normal.dot(light).max(0.0);
            out.push(albedo.map(|c| (c * lit * 255.0).round().clamp(0.0, 255.0) as u8));
        }
    }
    out
}

#[test]
#[ignore = "pictures, written to a directory"]
fn charts_of_the_paints_on_folds() {
    chart(panel, "folds.png");
}

#[test]
#[ignore = "pictures, written to a directory"]
fn charts_of_the_paints_on_thin_forms() {
    chart(thin_forms, "thin.png");
}

#[test]
#[ignore = "pictures, written to a directory"]
fn charts_of_the_paints_on_high_ground() {
    chart(bosses, "high.png");
}

#[test]
#[ignore = "pictures, written to a directory"]
fn charts_of_the_paints_on_round_three_shapes() {
    chart(round_three, "shapes.png");
}

/// The same shapes off the voxel lattice: turned 22.5 degrees, tilted 8
/// about an axis askew to the lattice's, and raised three tenths of a
/// voxel. Round four of the review of pull request 256: every fault the
/// second review found lay off the lattice, where no chart looked.
fn round_three_moved(p: Vec3) -> f32 {
    let turn =
        glam::Mat3::from_axis_angle(Vec3::new(1.0, 0.0, 0.6).normalize(), 8.0_f32.to_radians())
            * glam::Mat3::from_rotation_y(22.5_f32.to_radians());
    round_three(turn.transpose() * (p - Vec3::new(0.37, 0.3, 0.23) * VOXEL))
}

#[test]
#[ignore = "pictures, written to a directory"]
fn charts_of_the_paints_on_round_three_shapes_off_the_lattice() {
    chart(round_three_moved, "shapes-moved.png");
}

/// The films and the touches on `shape`, a sheet written as `file`.
fn chart(shape: fn(Vec3) -> f32, file: &str) {
    let Ok(to) = std::env::var("HANI_PAINT_CHART") else {
        return;
    };
    let to = std::path::PathBuf::from(to);
    let size = 420usize;
    let pale = [236, 232, 222];
    let dark = [42, 40, 44];
    let mut cells: Vec<(String, Vec<[u8; 3]>)> = Vec::new();

    // Films over a pale undercoat, each on a layer of its own, at the usual
    // pooling reach and the last two at the largest (issue 240).
    for (name, blend, colour, reach) in [
        ("contrast red", Blend::Contrast, [150, 20, 25], 1.0_f32),
        ("contrast blue", Blend::Contrast, [30, 50, 150], 1.0),
        ("contrast hide", Blend::Contrast, [170, 110, 60], 1.0),
        ("wash sepia", Blend::Wash, [90, 60, 35], 1.0),
        ("glaze green", Blend::Glaze, [40, 120, 50], 1.0),
        ("contrast red, reach 4 mm", Blend::Contrast, [150, 20, 25], 4.0),
        ("wash sepia, reach 4 mm", Blend::Wash, [90, 60, 35], 4.0),
    ] {
        let mut volume = fixture(shape);
        volume.set_pooling_reach(reach);
        coat(&mut volume, pale);
        volume.add_layer(name, blend).expect("room");
        coat(&mut volume, colour);
        let mut dirty = Vec::new();
        volume.take_dirty(&mut dirty);
        cells.push((name.to_string(), picture(&volume, size)));
    }

    // A drybrush and a sponge over a dark coat, small and large.
    let light = Pigment { colour: [238, 232, 214], opacity: 1.0, mode: Mode::Paint };
    for (name, catch) in [
        ("drybrush", Catch::Raised(Drybrush { streak: 0.0, ..Drybrush::default() })),
        (
            "sponge",
            Catch::Specks(Sponge {
                foam: hani_core::paint::touch::Foam::Smooth,
                reach: 0.0,
                ..Sponge::default()
            }),
        ),
    ] {
        for radius in [1.0_f32, 4.0] {
            let mut volume = fixture(shape);
            coat(&mut volume, dark);
            stroked(&mut volume, radius, Lay { catch, ..Lay::loaded(light) });
            cells.push((format!("{name} {radius} mm"), picture(&volume, size)));
        }
    }

    let across = 5;
    let rows = cells.len().div_ceil(across);
    let mut sheet = image::RgbImage::from_pixel(
        (size * across) as u32,
        (size * rows) as u32,
        image::Rgb([30, 30, 32]),
    );
    for (at, (name, pixels)) in cells.iter().enumerate() {
        let (cx, cy) = (at % across * size, at / across * size);
        for (index, rgb) in pixels.iter().enumerate() {
            sheet.put_pixel(
                (cx + index % size) as u32,
                (cy + index / size) as u32,
                image::Rgb(*rgb),
            );
        }
        eprintln!("cell {at}: {name}");
    }
    sheet.save(to.join(file)).expect("the sheet is written");
}
