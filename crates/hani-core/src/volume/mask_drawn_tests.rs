// SPDX-License-Identifier: AGPL-3.0-only

//! The mask is drawn where it is held (issue 743).
//!
//! A vertex took the mask of one voxel, the lowest corner of its cell. In a
//! thin wall at an angle to the lattice that corner can be past the wall's
//! middle, on the side nobody masked, and a wall masked to the full on one
//! side was drawn with bare spots on it. It is blended now over the cell's
//! eight corners by where the vertex is, as the paint is.

use glam::{IVec3, Vec3};
use proptest::prelude::*;
use rustc_hash::FxHashMap;

use crate::mask::{PROTECTED, UNMASKED, masked};
use crate::mesh::{BrickMesh, MeshScratch, bricks_reached};
use crate::testing::{Marks, Noise, float_in};
use crate::volume::Volume;

/// How far out a wall is made, in voxels, and how far out it is looked at,
/// short of the edges it was cut off at.
const OUT: i32 = 22;
const LOOKED: f32 = 16.0;

/// A wall `thick` voxels through at `middle` along `up`, its near half, the
/// one toward `up`, masked to the full and its far half not at all: what a
/// stroke that stays on one side leaves of a wall it has been over.
fn half_masked_wall(up: Vec3, middle: f32, thick: f32) -> Volume {
    let mut volume = Volume::new(1.0);
    volume.edit_voxels(IVec3::splat(-OUT), IVec3::splat(OUT), |_, at, _| {
        (at.dot(up) - middle).abs() - thick * 0.5
    });
    volume.edit_mask(IVec3::splat(-OUT), IVec3::splat(OUT), |_, at, _| {
        if at.dot(up) > middle { PROTECTED } else { UNMASKED }
    });
    volume
}

/// How a wall's two faces are drawn, over some walls.
#[derive(Debug, Default)]
struct Drawn {
    near: usize,
    /// Of the near face, drawn less than half masked.
    bare: usize,
    /// The walls with any of those.
    walls_with_bare: usize,
    /// The least a vertex of the near face is drawn masked.
    least_near: Option<u8>,
    far: usize,
    /// Of the far face, drawn half masked or more.
    masked: usize,
    /// The most a vertex of the far face is drawn masked, and all of them.
    most_far: u8,
    sum_far: u64,
}

impl Drawn {
    fn add(&mut self, volume: &Volume, up: Vec3, middle: f32) {
        let (mut scratch, mut mesh) = (MeshScratch::new(), BrickMesh::default());
        let bare_before = self.bare;
        for coord in volume.brick_coords() {
            volume.mesh_brick(coord, &mut scratch, &mut mesh);
            for (vertex, held) in mesh.vertices.iter().zip(&mesh.mask) {
                let at = Vec3::from_array(vertex.position);
                if at.abs().max_element() > LOOKED {
                    continue;
                }
                if at.dot(up) > middle {
                    self.near += 1;
                    self.bare += usize::from(!masked(*held));
                    self.least_near = Some(self.least_near.map_or(*held, |least| least.min(*held)));
                } else {
                    self.far += 1;
                    self.masked += usize::from(masked(*held));
                    self.most_far = self.most_far.max(*held);
                    self.sum_far += u64::from(*held);
                }
            }
        }
        self.walls_with_bare += usize::from(self.bare > bare_before);
    }
}

/// A wall of 2 voxels and up masked on one side is drawn masked on that side,
/// whichever way it stands, and not on the other.
#[test]
fn a_wall_masked_on_one_side_is_drawn_so_at_any_angle() {
    let mut noise = Noise::seeded(743);
    let mut part = || (noise.next() >> 40) as f32 / (1 << 24) as f32;
    let walls: Vec<(Vec3, f32)> = std::iter::repeat_with(|| {
        (Vec3::from_array(std::array::from_fn(|_| part() * 2.0 - 1.0)), part())
    })
    .filter(|(way, _)| (0.1..1.0).contains(&way.length()))
    .map(|(way, middle)| (way.normalize(), middle))
    .take(24)
    .collect();

    let table: Vec<(f32, Drawn)> = [1.0_f32, 1.5, 2.0, 2.5, 3.0, 4.0, 6.0]
        .into_iter()
        .map(|thick| {
            let mut drawn = Drawn::default();
            for (up, middle) in &walls {
                drawn.add(&half_masked_wall(*up, *middle, thick), *up, *middle);
            }
            (thick, drawn)
        })
        .collect();
    for (thick, drawn) in &table {
        println!(
            "{thick}: near bare {:.2}% in {} walls, least {:?}; far masked {:.2}%, most {}, mean {:.1}",
            100.0 * drawn.bare as f64 / drawn.near as f64,
            drawn.walls_with_bare,
            drawn.least_near,
            100.0 * drawn.masked as f64 / drawn.far as f64,
            drawn.most_far,
            drawn.sum_far as f64 / drawn.far as f64,
        );
    }
    for (thick, drawn) in table.iter().filter(|(thick, _)| *thick >= 2.0) {
        assert!(drawn.near > 10_000 && drawn.far > 10_000, "a wall of {thick}: {drawn:?}");
        assert_eq!(drawn.bare, 0, "a wall of {thick}, its masked side: {drawn:?}");
        assert_eq!(drawn.masked, 0, "a wall of {thick}, its other side: {drawn:?}");
        // And nearly whole on the one side and nearly bare on the other: a
        // cell on the surface may have a corner past the middle, of small
        // weight.
        assert!(drawn.least_near > Some(222), "a wall of {thick}, its masked side: {drawn:?}");
        assert!(drawn.most_far < 32, "a wall of {thick}, its other side: {drawn:?}");
    }
}

/// Every vertex of `volume` that more than one brick has, held to be drawn
/// the same in each, its mask and its paint. How many there were.
fn seams_agree(volume: &Volume) -> usize {
    let (mut scratch, mut mesh) = (MeshScratch::new(), BrickMesh::default());
    let mut drawn: FxHashMap<IVec3, (u8, [u8; 4])> = FxHashMap::default();
    let mut shared = 0;
    // A surface by a face has cells in a brick that holds none of the body.
    let coords: std::collections::BTreeSet<_> = volume
        .brick_coords()
        .flat_map(|coord| bricks_reached(coord.origin(), coord.max_voxel()))
        .collect();
    for coord in coords {
        volume.mesh_brick(coord, &mut scratch, &mut mesh);
        for ((cell, mask), paint) in mesh.cells.iter().zip(&mesh.mask).zip(&mesh.paint) {
            if let Some(there) = drawn.insert(*cell, (*mask, *paint)) {
                assert_eq!(there, (*mask, *paint), "the cell {cell} in {coord:?} and before");
                shared += 1;
            }
        }
    }
    shared
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// **The tint is continuous across a brick's seam**: a vertex that two
    /// bricks have, or four at an edge, is drawn with the same byte in each,
    /// and with the same paint, on any ball under a mask and a paint that
    /// change at every voxel. Were one a step from the other, the pixels
    /// would show it as a line every 32 voxels.
    #[test]
    fn a_vertex_two_bricks_have_is_drawn_the_same_in_both(
        centre in prop::array::uniform3(float_in(-16.0..16.0)),
        radius in float_in(20.0..36.0),
        seed in any::<u64>(),
    ) {
        let centre = Vec3::from_array(centre);
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(centre, radius);
        // Any value at each voxel, by its place and the seed.
        let any = |at: IVec3| {
            let place = at.to_array().map(|on| u64::from(on as u8));
            Noise::seeded(seed ^ (place[0] << 1 | place[1] << 9 | place[2] << 17)).next()
        };
        let lo = (centre - radius - 3.0).as_ivec3();
        let hi = (centre + radius + 3.0).as_ivec3();
        volume.edit_mask(lo, hi, |at, _, _| (any(at) >> 56) as u8);
        volume.edit_paint(lo, hi, |at, _, _, _| ((any(at) >> 24) as u32).to_le_bytes());
        let shared = seams_agree(&volume);
        prop_assert!(shared > 100, "the ball had {} vertices at a seam", shared);
    }

    /// A mask that ends at the face where two bricks meet is drawn in both,
    /// and both are marked for the remesh, by the edit and by its undo: the
    /// vertices of the lower brick's last cells are between its last voxel
    /// and the upper one's first.
    #[test]
    fn a_mask_ending_at_a_bricks_face_leaves_nothing_stale_past_it(
        axis in 0_usize..3,
        above in any::<bool>(),
        deep in 0_i32..6,
    ) {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::ZERO, 20.0);
        let mut marks = Marks::of(&mut volume);
        // The whole of the ball in the other two axes, and on this one some
        // rows from the face at nought up, or down.
        let (mut lo, mut hi) = (IVec3::splat(-24), IVec3::splat(24));
        (lo[axis], hi[axis]) = if above { (0, deep) } else { (-1 - deep, -1) };
        volume.begin_stroke();
        volume.edit_mask(lo, hi, |_, _, _| PROTECTED);
        let undo = volume.end_stroke().expect("the ball was masked");
        let (_, differently) = marks.hold(&mut volume, "a mask up to a face");
        prop_assert_eq!(differently, 8, "of the eight bricks the ball is in");
        volume.apply_edit(undo);
        let (_, differently) = marks.hold(&mut volume, "a mask up to a face, undone");
        prop_assert_eq!(differently, 8, "of the eight bricks the ball is in");
    }
}
