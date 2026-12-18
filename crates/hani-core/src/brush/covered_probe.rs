// SPDX-License-Identifier: AGPL-3.0-only

//! A probe, not kept: whether the plane rule and the covered rule of the
//! verdict change what a layer leaves.

use glam::Vec3;

use super::compound::{Actions, Compound, Layer, Profile, Side};
use super::skip::Skipping;
use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, INSIDE, OUTSIDE, brick_index};
use crate::pattern::Pattern;
use crate::testing::same_field;
use crate::{BrushDirection, BrushScratch, Stamp, Symmetry, Volume};

const SURFACE: f32 = 92.0;

fn slab() -> Volume {
    let mut volume = Volume::new(1.0);
    let span = -1..=7;
    for z in span.clone() {
        for y in span.clone() {
            for x in span.clone() {
                let coord = BrickCoord::new(x, y, z);
                let origin = coord.origin();
                let near = origin.x as f32 - SURFACE;
                let far = (origin.x + BRICK_DIM as i32 - 1) as f32 - SURFACE;
                if far <= INSIDE {
                    volume.insert_brick(coord, Brick::Uniform(INSIDE));
                } else if near >= OUTSIDE {
                } else {
                    let mut data = vec![0.0_f32; BRICK_VOXELS];
                    for vz in 0..BRICK_DIM {
                        for vy in 0..BRICK_DIM {
                            for vx in 0..BRICK_DIM {
                                data[brick_index(vx, vy, vz)] = ((origin.x + vx as i32) as f32
                                    - SURFACE)
                                    .clamp(INSIDE, OUTSIDE);
                            }
                        }
                    }
                    let data: Box<[f32; BRICK_VOXELS]> =
                        data.into_boxed_slice().try_into().unwrap();
                    volume.insert_brick(coord, Brick::Dense(data));
                }
            }
        }
    }
    volume.take_dirty(&mut Vec::new());
    volume
}

fn tilted(angle: f32, axis: usize) -> Vec3 {
    let mut normal = Vec3::new(angle.cos(), 0.0, 0.0);
    normal[axis] = angle.sin();
    normal
}

fn lay(
    actions: Actions,
    direction: BrushDirection,
    dabs: &[(f32, usize, f32)],
    skipping: Skipping,
) -> (Volume, usize) {
    let mut volume = slab();
    let compound = Compound {
        actions,
        radius: 20.0,
        strength: 1.0,
        profile: Profile::default(),
        pattern: Pattern::default(),
    };
    let mut layer = Layer::new();
    layer.begin(false);
    let mut scratch = BrushScratch::new();
    let mut skipped = 0;
    volume.begin_stroke();
    let centre = Vec3::new(SURFACE, 112.0, 112.0);
    for &(angle, axis, pressure) in dabs {
        let normal = tilted(angle, axis);
        let mut stamp = Stamp::new(centre, normal, direction)
            .with_tangent(normal.cross(Vec3::Z).normalize_or(Vec3::Y));
        stamp.pressure = pressure;
        compound.lay_symmetric_where(
            &mut volume,
            &stamp,
            None,
            Symmetry::OFF,
            Vec3::ZERO,
            &mut layer,
            &mut scratch,
            skipping,
        );
        skipped += volume.last_plan().bricks_skipped;
    }
    volume.end_stroke();
    (volume, skipped)
}

#[test]
fn probe_the_plane_and_covered_rules_on_a_layer() {
    let mixes = [
        ("flatten", Actions::FLATTEN),
        ("clay", Actions::CLAY),
        (
            "level both -0.3",
            Actions { level: 1.0, plane: -0.3, side: Side::Both, ..Actions::default() },
        ),
        ("level cut", Actions { level: 1.0, side: Side::Cut, ..Actions::default() }),
    ];
    let mut differ = Vec::new();
    let mut cases = 0;
    let mut skipped = 0;
    for (name, actions) in mixes {
        for direction in [BrushDirection::Add, BrushDirection::Subtract] {
            for first in [None, Some(0.03_f32), Some(-0.03), Some(0.1)] {
                for later in [0.2_f32, -0.2, 0.4, -0.4, 0.6, -0.6] {
                    for axis in [1, 2] {
                        for (p1, p3) in [(0.3, 0.5), (0.3, 0.8), (0.2, 0.4)] {
                            let mut dabs = Vec::new();
                            if let Some(angle) = first {
                                dabs.push((angle, axis, p1));
                            }
                            dabs.push((0.0, axis, 1.0));
                            dabs.push((later, axis, p3));
                            let on = lay(actions, direction, &dabs, Skipping::On);
                            let off = lay(actions, direction, &dabs, Skipping::Off);
                            cases += 1;
                            skipped += on.1;
                            if !same_field(&on.0, &off.0) {
                                differ.push(format!(
                                    "{name} {direction:?} first {first:?} later {later} axis {axis} pressures {p1} {p3}"
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    println!("PROBE {} of {cases} differ, {skipped} bricks skipped", differ.len());
    for line in &differ {
        println!("PROBE {line}");
    }
}
