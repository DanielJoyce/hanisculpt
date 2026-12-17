// SPDX-License-Identifier: AGPL-3.0-only

//! Every paint tool lays the share of its paint the mask leaves free, by the
//! one rule of [`crate::mask::free`], and takes the mask's polarity the same
//! way (issue 431).
//!
//! The brush, the airbrush, a decal, a coat and a Fill are each laid once on
//! the front of a ball, over a mask of one protection everywhere, and what
//! each laid is held to what it lays with no mask, scaled by the free share.
//! Then the same with the mask inverted and the same protection painted into
//! it: an inverted mask that resolves to a protection is that protection to
//! every tool, to the bit.

use glam::{IVec3, Vec3};

use crate::brush::{Brush, BrushDirection, BrushKind, Stamp};
use crate::mask::{PROTECTED, UNMASKED, free};
use crate::paint::decal::{Dab, Picture};
use crate::paint::field::Rgba;
use crate::paint::fill::{Fill, INTO_THE_LINE};
use crate::paint::spray::Spray;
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
fn ball(protection: u8, inverted: bool) -> Volume {
    let mut volume = Volume::new(VOXEL);
    volume.seed_sphere(Vec3::ZERO, RADIUS);
    let mask = volume.mask_mut();
    mask.set_inverted(inverted);
    let reach = (RADIUS / VOXEL) as i32 + 6;
    for z in -reach..=reach {
        for y in -reach..=reach {
            for x in -reach..=reach {
                // `write` takes the protection with the polarity applied.
                mask.write(IVec3::new(x, y, z), protection);
            }
        }
    }
    volume
}

/// Lay `tool` once at [`FRONT`], as one undo stroke.
fn lay(volume: &mut Volume, tool: Tool) {
    let pigment = Pigment { opacity: 1.0, ..Pigment::default() };
    volume.begin_stroke();
    match tool {
        Tool::Brush => {
            let brush = Brush { kind: BrushKind::Paint, radius: 3.0, ..Brush::default() };
            let stamp = Stamp::new(FRONT, Vec3::Z, BrushDirection::Add);
            PaintStroke::new().stamp(volume, &brush, &stamp, &Lay::loaded(pigment));
        }
        Tool::Airbrush => {
            let spray = Spray { pigment, radius: 3.0, overspray: false };
            volume.spray(FRONT, -Vec3::Z, &spray, 1.0);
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
                stamp: None,
            };
            volume.dab(&picture, &dab, None);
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
/// twice can part them by. Full protection lays nothing.
#[test]
fn every_paint_tool_lays_the_share_the_mask_leaves_free() {
    for tool in TOOLS {
        let open = laid_under(tool, UNMASKED, false);
        let reached = open.iter().filter(|rgba| rgba[3] > 0).count();
        assert!(reached > 50, "{tool:?} laid paint at {reached} voxels with no mask");
        for protection in PROTECTIONS.into_iter().chain([PROTECTED]) {
            let share = free(protection);
            let masked = laid_under(tool, protection, false);
            let mut parted = 0;
            for (with, without) in masked.iter().zip(&open) {
                let wanted = f32::from(without[3]) * share;
                if (f32::from(with[3]) - wanted).abs() > 1.0 {
                    parted += 1;
                }
            }
            assert_eq!(
                parted, 0,
                "{tool:?} at a protection of {protection} (free {share}) laid other than the free \
                 share at {parted} of {reached} voxels"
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
