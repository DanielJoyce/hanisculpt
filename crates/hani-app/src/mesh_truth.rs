// SPDX-License-Identifier: AGPL-3.0-only

//! The mesh the mesher builds, as the truth a test measures against.
//!
//! Issue 240: what is drawn on the surface (the brush ring, the catch
//! preview's squares) was checked by the same test of "on the surface" the
//! code drew it by, which can catch nothing wrong with that test. The
//! surface a user sees is the mesh, so this measures against the mesh's own
//! triangles: how far a point is from the nearest of them, and the mesh's
//! vertices to ask the other way about.

use std::collections::HashMap;

use glam::{IVec3, Vec3};
use hani_core::{BrickCoord, BrickMesh, Volume};

/// The triangles of a body's mesh, bucketed by the voxel they pass over.
pub struct MeshTruth {
    triangles: Vec<[Vec3; 3]>,
    vertices: Vec<Vec3>,
    buckets: HashMap<IVec3, Vec<u32>>,
    voxel: f32,
}

impl MeshTruth {
    /// The mesh of every brick of `volume` and of every brick beside one.
    pub fn of(volume: &Volume) -> Self {
        let mut coords: Vec<BrickCoord> = Vec::new();
        for coord in volume.brick_coords() {
            for z in -1..=1 {
                for y in -1..=1 {
                    for x in -1..=1 {
                        coords.push(BrickCoord(coord.0 + IVec3::new(x, y, z)));
                    }
                }
            }
        }
        coords.sort_unstable_by_key(|coord| (coord.0.z, coord.0.y, coord.0.x));
        coords.dedup();
        let mut meshes = vec![BrickMesh::default(); coords.len()];
        volume.mesh_bricks(&coords, &mut meshes);
        let voxel = volume.voxel_size();
        let mut triangles = Vec::new();
        let mut vertices = Vec::new();
        for mesh in &meshes {
            let at = |index: u32| Vec3::from_array(mesh.vertices[index as usize].position);
            vertices.extend(mesh.vertices.iter().map(|vertex| Vec3::from_array(vertex.position)));
            for corner in mesh.indices.as_chunks::<3>().0 {
                triangles.push([at(corner[0]), at(corner[1]), at(corner[2])]);
            }
        }
        let mut buckets: HashMap<IVec3, Vec<u32>> = HashMap::new();
        for (index, [a, b, c]) in triangles.iter().enumerate() {
            let lo = (a.min(*b).min(*c) / voxel).floor().as_ivec3();
            let hi = (a.max(*b).max(*c) / voxel).floor().as_ivec3();
            for z in lo.z..=hi.z {
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        buckets.entry(IVec3::new(x, y, z)).or_default().push(index as u32);
                    }
                }
            }
        }
        Self { triangles, vertices, buckets, voxel }
    }

    /// How far `point` is from the nearest triangle, in voxels; infinite
    /// where none is within three voxels.
    pub fn distance(&self, point: Vec3) -> f32 {
        let centre = (point / self.voxel).floor().as_ivec3();
        let mut best = f32::INFINITY;
        for z in -3..=3 {
            for y in -3..=3 {
                for x in -3..=3 {
                    let Some(near) = self.buckets.get(&(centre + IVec3::new(x, y, z))) else {
                        continue;
                    };
                    for index in near {
                        let [a, b, c] = self.triangles[*index as usize];
                        best = best.min(closest_on_triangle(point, a, b, c).distance(point));
                    }
                }
            }
        }
        best / self.voxel
    }

    /// The mesh's vertices, in world units.
    pub fn vertices(&self) -> &[Vec3] {
        &self.vertices
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }
}

/// The point of the triangle `a b c` nearest `p` (Ericson, "Real-Time
/// Collision Detection", 5.1.5).
fn closest_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denominator = 1.0 / (va + vb + vc);
    a + ab * (vb * denominator) + ac * (vc * denominator)
}

/// Fields that are not distances, and some that are, for the tests of what
/// is drawn on the surface. Millimetres, at half a millimetre a voxel.
pub mod fixtures {
    use glam::Vec3;
    use hani_core::Volume;
    use hani_core::brick::{INSIDE, OUTSIDE};
    use hani_core::combine::BoolOp;

    pub const VOXEL: f32 = 0.5;

    fn field(reach: f32, value: impl Fn(Vec3) -> f32 + Sync) -> Volume {
        let mut volume = Volume::new(VOXEL);
        let reach = Vec3::splat(reach);
        volume.edit_box(-reach, reach, move |position, _| value(position).clamp(INSIDE, OUTSIDE));
        volume
    }

    fn voxels(distance: f32) -> f32 {
        (distance / VOXEL).clamp(INSIDE, OUTSIDE)
    }

    /// Two rods 5.2 mm thick side by side along z with a gap of about a
    /// millimetre, joined softly over three voxels as a shape set down in
    /// Sculpt is. Their tops are at y = 2.6, over x = -3.1 and 3.1.
    pub fn soft_rods() -> Volume {
        field(12.0, |p| {
            let rod = |x: f32| {
                let across = Vec3::new(p.x - x, p.y, 0.0).length() - 2.6;
                voxels(across.max(p.z.abs() - 8.0))
            };
            BoolOp::Add.apply_soft(rod(-3.1), rod(3.1), 3.0)
        })
    }

    /// A ball of 6 mm cut softly over three voxels by a ball of 4 whose top
    /// is a voxel and an eighth under the first's. Its top is at y = 6.
    pub fn soft_cut() -> Volume {
        let below = 6.0 - 4.0 - 1.125 * VOXEL;
        field(8.0, move |p| {
            let ball = voxels(p.length() - 6.0);
            let cutter = voxels((p - Vec3::new(0.0, below, 0.0)).length() - 4.0);
            BoolOp::Cut.apply_soft(ball, cutter, 3.0)
        })
    }

    /// Two balls of 4 mm overlapping by two voxels, kept where both are,
    /// softly over three: a lens about the origin, thin along x.
    pub fn soft_keep() -> Volume {
        let apart = 4.0 - 2.0 * VOXEL * 0.5;
        field(8.0, move |p| {
            let a = voxels((p - Vec3::new(-apart, 0.0, 0.0)).length() - 4.0);
            let b = voxels((p - Vec3::new(apart, 0.0, 0.0)).length() - 4.0);
            BoolOp::Keep.apply_soft(a, b, 3.0)
        })
    }

    /// A ball of 5 mm whose field is its distance times `scale`.
    pub fn scaled_ball(scale: f32) -> Volume {
        field(8.0, move |p| (p.length() - 5.0) * scale / VOXEL)
    }

    /// A box with its faces at `half` mm.
    pub fn box_at(half: f32) -> Volume {
        field(half + 3.0, move |p| {
            let outside = p.abs() - Vec3::splat(half);
            voxels(outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0))
        })
    }
}
