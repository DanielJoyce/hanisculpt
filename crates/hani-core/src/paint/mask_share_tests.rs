// SPDX-License-Identifier: AGPL-3.0-only

//! Every paint tool lays the share of its paint the mask leaves free, by the
//! one rule of [`crate::mask::free`], and takes the mask's polarity the same
//! way (issue 431).
//!
//! The brush, the airbrush, a decal, a coat and a Fill are each laid once on
//! the front of a ball, over a mask of one protection everywhere, and what
//! each laid is held to what it lays with no mask, scaled by the free share.
//! A Fill begun inside the masked region ([`crate::mask::masked`]) lays
//! nothing, and here the whole ball is inside it from 128 up. Then the same
//! with the mask inverted and its stored bytes the complement: an inverted
//! mask that resolves to a protection is that protection to every tool, to
//! the bit.

use glam::{IVec3, Vec3};

use crate::brush::{Brush, BrushDirection, BrushKind, Stamp, Symmetry};
use crate::mask::{PROTECTED, UNMASKED, free};
use crate::paint::decal::{Dab, DabPaint, Picture};
use crate::paint::field::Rgba;
use crate::paint::fill::{Fill, INTO_THE_LINE};
use crate::paint::spray::{Puff, Spray};
use crate::paint::stroke::{Lay, PaintStroke, Pigment};
use crate::volume::Volume;

/// The tools that lay paint under a mask.
#[derive(Debug, Clone, Copy)]
enum Tool {
    Brush,
    Airbrush,
    Decal,
    Coat,
    Fill,
}

const TOOLS: [Tool; 5] = [Tool::Brush, Tool::Airbrush, Tool::Decal, Tool::Coat, Tool::Fill];

/// Protections either side of a half, the ends, and a byte off each end.
const PROTECTIONS: [u8; 7] = [UNMASKED, 1, 51, 125, 128, 153, 254];

/// The ball's radius, world units, and its voxel.
const RADIUS: f32 = 10.0;
const VOXEL: f32 = 0.5;

/// The point of the ball every tool is aimed at.
const FRONT: Vec3 = Vec3::new(0.0, 0.0, RADIUS);

/// The front half of the ball and its band, in voxels: everything the
/// brush, the airbrush and the decal reach, and half of what a coat and a
/// Fill do.
const LO: IVec3 = IVec3::new(-24, -24, 0);
const HI: IVec3 = IVec3::new(24, 24, 24);

/// A ball under a mask that resolves to `protection` all through it, by the
/// polarity `inverted`. Outside the box written the inverted mask protects
/// everything, so the box holds the whole ball and its band.
///
/// The byte STORED is written upright and the polarity set after, so that
/// an inverted mask holds the complement and only the readers resolve it:
/// `write` resolves on the way in, and a mask written through it inverted
/// would hold `protection` whatever `resolved` did with the polarity.
fn ball(protection: u8, inverted: bool) -> Volume {
    let mut volume = Volume::new(VOXEL);
    volume.seed_sphere(Vec3::ZERO, RADIUS);
    let stored = if inverted { PROTECTED - protection } else { protection };
    let mask = volume.mask_mut_unrecorded();
    let reach = (RADIUS / VOXEL) as i32 + 6;
    for z in -reach..=reach {
        for y in -reach..=reach {
            for x in -reach..=reach {
                mask.write(IVec3::new(x, y, z), stored);
            }
        }
    }
    mask.set_inverted(inverted);
    volume
}

/// The share of the paint it lays with no mask that `tool` lays under a mask of
/// `protection` everywhere: what the mask leaves free, and for a Fill begun
/// inside the masked region, at half protection (128) or more, nothing.
/// The line is written out here, not asked of `masked`, so that the test
/// holds it where it is.
fn share(tool: Tool, protection: u8) -> f32 {
    match tool {
        Tool::Fill if protection >= 128 => 0.0,
        _ => free(protection),
    }
}

/// Lay `tool` once at [`FRONT`], as one undo stroke; but a coat, which makes
/// a layer, outside one, as its undo is of the layer.
fn lay(volume: &mut Volume, tool: Tool) {
    let pigment = Pigment { opacity: 1.0, ..Pigment::default() };
    if !matches!(tool, Tool::Coat) {
        volume.begin_stroke();
    }
    match tool {
        Tool::Brush => {
            let brush = Brush { kind: BrushKind::Paint, radius: 3.0, ..Brush::default() };
            let stamp = Stamp::new(FRONT, Vec3::Z, BrushDirection::Add);
            PaintStroke::new().stamp(volume, &brush, &stamp, &Lay::loaded(pigment));
        }
        Tool::Airbrush => {
            let spray = Spray { pigment, radius: 3.0, overspray: false };
            let puff = Puff { at: FRONT, direction: -Vec3::Z, spread: 1.0, amount: 1.0 };
            volume.spray(&[puff], &spray, Symmetry::OFF, Vec3::ZERO);
        }
        Tool::Decal => {
            let picture = Picture::from_fn(8, 8, |_, _| [200, 20, 20, 255]);
            let dab = Dab {
                at: FRONT,
                along: -Vec3::Z,
                right: Vec3::X,
                up: Vec3::Y,
                size: 6.0,
                turn: 0.0,
                soft: 0.25,
                paint: DabPaint::OWN,
            };
            volume.dab(&picture, &[dab], None);
        }
        Tool::Coat => {
            volume.base_coat([200, 20, 20]);
        }
        Tool::Fill => {
            let lines = Fill {
                stop_at_creases: None,
                stop_at_edges: None,
                crease_gain: 1.0,
                limit: usize::MAX,
                into_the_line: INTO_THE_LINE,
                room: crate::GrowthGuard::of(0.0, 0.0),
            };
            volume.fill_colour(FRONT, pigment, 0, lines);
        }
    }
    let _ = volume.end_stroke();
}

/// What `tool` laid at each voxel of the box, in order: a coat goes on a
/// new layer under the rest, everything else on the layer in hand.
fn laid(volume: &Volume, tool: Tool) -> Vec<Rgba> {
    let mut out = Vec::new();
    for z in LO.z..=HI.z {
        for y in LO.y..=HI.y {
            for x in LO.x..=HI.x {
                let cell = IVec3::new(x, y, z);
                out.push(match tool {
                    Tool::Coat => volume.layer_fields()[0].at(cell),
                    _ => volume.paint().at(cell),
                });
            }
        }
    }
    out
}

fn laid_under(tool: Tool, protection: u8, inverted: bool) -> Vec<Rgba> {
    let mut volume = ball(protection, inverted);
    lay(&mut volume, tool);
    laid(&volume, tool)
}

/// Each tool lays, under a protection, the free share of what it lays with
/// none: to a level of alpha, which is what rounding a share to a byte
/// twice can part them by. Full protection lays nothing, and neither does a
/// Fill from 128 up.
#[test]
fn every_paint_tool_lays_the_share_the_mask_leaves_free() {
    for tool in TOOLS {
        let open = laid_under(tool, UNMASKED, false);
        let reached = open.iter().filter(|rgba| rgba[3] > 0).count();
        assert!(reached > 50, "{tool:?} laid paint at {reached} voxels with no mask");
        for protection in PROTECTIONS.into_iter().chain([PROTECTED]) {
            let share = share(tool, protection);
            let masked = laid_under(tool, protection, false);
            let mut parted = 0;
            for (with, without) in masked.iter().zip(&open) {
                let whole = f32::from(without[3]) / 255.0;
                // The mask holds off a share of the paint, and what the
                // airbrush covers with it is `1 - exp(-paint)`.
                let wanted = match tool {
                    Tool::Airbrush => 255.0 * (1.0 - (1.0 - whole).powf(share)),
                    _ => 255.0 * whole * share,
                };
                if (f32::from(with[3]) - wanted).abs() > 1.0 {
                    parted += 1;
                }
            }
            assert_eq!(
                parted, 0,
                "{tool:?} at a protection of {protection} laid other than a share of {share} at \
                 {parted} of {reached} voxels"
            );
        }
    }
}

/// An inverted mask that resolves to a protection lays, by every tool,
/// exactly what a mask holding that protection the right way up lays.
#[test]
fn every_paint_tool_takes_an_inverted_mask_as_the_protection_it_resolves_to() {
    for tool in TOOLS {
        for protection in PROTECTIONS.into_iter().chain([PROTECTED]) {
            let upright = laid_under(tool, protection, false);
            let inverted = laid_under(tool, protection, true);
            let parted = upright.iter().zip(&inverted).filter(|(a, b)| a != b).count();
            assert_eq!(
                parted, 0,
                "{tool:?} at a protection of {protection} laid differently at {parted} voxels \
                 when the mask was inverted"
            );
        }
    }
}

/// The ring of [`a_ring_drawn_with_the_mask_brush_walls_a_fill_off`]: a
/// ball of radius [`RADIUS`] at `voxel`, and a stroke of the mask brush
/// round its equator (the plane y = 0) the way the application draws one:
/// the default falloff, Smooth, at strength 1.0, a stamp every quarter of
/// the brush's radius, under `pressure`. With `inverted`, the mask is
/// inverted and cleared to free first, and the ring drawn through the door
/// as on an upright one.
fn ringed(voxel: f32, pressure: f32, inverted: bool) -> Volume {
    use crate::brush::{BrushScratch, MaskOp};
    use crate::mask::stroke::MaskStroke;

    let mut volume = Volume::new(voxel);
    volume.seed_sphere(Vec3::ZERO, RADIUS);
    if inverted {
        volume.mask_mut_unrecorded().set_inverted(true);
        let reach = IVec3::splat((RADIUS / voxel) as i32 + 6);
        volume.edit_mask(-reach, reach, |_, _, _| UNMASKED);
    }
    let brush = Brush { radius: RING, strength: 1.0, ..Brush::default() };
    assert_eq!(brush.falloff, crate::brush::FalloffCurve::Smooth, "the default falloff moved");
    let step = brush.radius * 0.25 / RADIUS;
    let mut stroke = MaskStroke::new(MaskOp::Raise);
    let mut scratch = BrushScratch::new();
    let mut turn = 0.0_f32;
    while turn <= std::f32::consts::TAU + step {
        let out = Vec3::new(turn.cos(), 0.0, turn.sin());
        let stamp = Stamp::new(out * RADIUS, out, BrushDirection::Add).with_pressure(pressure);
        stroke.stamp(&brush, &mut volume, &stamp, Symmetry::default(), Vec3::ZERO, &mut scratch);
        turn += step;
    }
    volume
}

/// The mask brush's radius for the ring, in millimetres.
const RING: f32 = 3.0;

/// Every paintable voxel of a ringed ball, with its place in millimetres.
fn paintable(volume: &Volume) -> Vec<(IVec3, Vec3)> {
    let voxel = volume.voxel_size();
    let reach = (RADIUS / voxel) as i32 + 4;
    let mut out = Vec::new();
    for z in -reach..=reach {
        for y in -reach..=reach {
            for x in -reach..=reach {
                let cell = IVec3::new(x, y, z);
                if crate::paint::field::PaintField::paintable(volume.sample_voxel(cell)) {
                    out.push((cell, cell.as_vec3() * voxel));
                }
            }
        }
    }
    out
}

/// Issue 431, from its review. A ring drawn round a ball with the mask
/// brush walls a Fill off: poured at the north pole, it lays nothing south
/// of the ring. The brush reaches 255 only where its falloff and the pen's
/// pressure are both all but whole, so between its stamps a stroke at full
/// pressure dips to about 243, and under 0.9 or 0.6 of it no voxel is full;
/// a flood that stopped only at 255 went through all three and painted the
/// whole south. It stops at half. Under 0.4 of the pressure the ring is
/// under half everywhere, and the Fill crosses it, laying what the mask
/// leaves free.
#[test]
fn a_ring_drawn_with_the_mask_brush_walls_a_fill_off() {
    let red = Pigment { opacity: 1.0, ..Pigment::default() };
    let lines = Fill {
        stop_at_creases: None,
        stop_at_edges: None,
        crease_gain: 1.0,
        limit: usize::MAX,
        into_the_line: INTO_THE_LINE,
        room: crate::GrowthGuard::of(0.0, 0.0),
    };
    let south = |at: Vec3| at.y < -(RING + 1.0);
    for voxel in [0.25_f32, 0.5] {
        for inverted in [false, true] {
            for pressure in [1.0_f32, 0.9, 0.6, 0.4] {
                let mut volume = ringed(voxel, pressure, inverted);
                let filled = volume.fill_colour(Vec3::new(0.0, RADIUS, 0.0), red, 0, lines);
                let all = paintable(&volume);
                let (mut painted, mut southern) = (0, 0);
                for (cell, at) in &all {
                    let rgba = volume.paint().at(*cell);
                    painted += usize::from(rgba[3] > 0);
                    if !south(*at) {
                        continue;
                    }
                    southern += 1;
                    if pressure > 0.5 {
                        assert_eq!(
                            rgba[3], 0,
                            "{voxel} mm, pressure {pressure}, inverted {inverted}: the fill crossed \
                             the ring to {at}"
                        );
                    }
                }
                assert!(southern > 1000, "{southern} voxels south of the ring");
                assert!(painted > southern, "{voxel} mm, pressure {pressure}: {filled:?}");
                if pressure < 0.5 {
                    for (cell, at) in &all {
                        let protection = volume.mask().at(*cell);
                        let wanted = crate::paint::stroke::laid(
                            crate::paint::field::BARE,
                            red,
                            crate::paint::layers::Holds::Colour,
                            free(protection),
                        );
                        assert_eq!(
                            volume.paint().at(*cell),
                            wanted,
                            "{voxel} mm, pressure {pressure}, inverted {inverted}, at {at} under \
                             {protection}"
                        );
                    }
                }
            }
        }
    }
}
