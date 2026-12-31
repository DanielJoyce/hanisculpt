// SPDX-License-Identifier: AGPL-3.0-only

//! Surface nets meshing of a single brick from its apron buffer.

use bytemuck::{Pod, Zeroable};
use glam::{IVec3, Vec3};
use rayon::prelude::*;

use crate::apron::ApronBuffer;
use crate::brick::{APRON_HALO, BRICK_DIM, BrickCoord};
use crate::signals::CAVITY_STENCIL_REACH;

mod ahead;
mod kept;
pub use ahead::MeshedAhead;
pub(crate) use kept::KeptScratch;

// Surface nets over one apron, visiting only the cells the surface is in.
// It was the `fast-surface-nets` crate, which is now what this is tested
// against. See `mesh/nets.rs`.
mod nets;
pub(crate) use nets::{
    NetsBuffer, ReadLines, lines_read, surface_nets, surface_nets_within, within_cells,
};

/// How far past a changed voxel the mesh drawn for a brick can change, in
/// voxels: the one home of that distance, which every mark for the remesh
/// asks ([`bricks_reached`]).
///
/// What [`crate::Volume::mesh_brick`] makes (the geometry, the mask, the
/// paint and the finish) is read from the brick and its apron's halo,
/// [`APRON_HALO`] past each face. The normals and the crease shading of a
/// drawn mesh ([`crate::Volume::mesh_drawn`]) are read of each of the
/// apron's cells with a stencil that goes [`CAVITY_STENCIL_REACH`] past the
/// cell's corners, so past the halo by that much again. A wider halo or a wider
/// stencil widens the marks with it.
pub const MESH_REACH: usize = APRON_HALO + CAVITY_STENCIL_REACH;

// A brick's drawn mesh changes only for a change in it or in the twenty-six
// round it. What marks a whole brick and its neighbours, and what asks for
// every brick that may have a mesh ([`crate::Volume::mark_everything_dirty`],
// `testing::meshes`), counts on it.
const _: () = assert!(MESH_REACH <= BRICK_DIM, "a mesh would reach past the bricks round it");

/// The bricks whose drawn mesh a change to the voxels from `min_voxel` to
/// `max_voxel` (inclusive) can change: every brick within [`MESH_REACH`] of
/// the box. Every mark for the remesh, of a box or of a whole brick, is
/// these. The reach stops at the edge of the lattice: a brick whose last
/// voxel is `i32::MAX` has no voxel, and so no brick, past it.
pub fn bricks_reached(min_voxel: IVec3, max_voxel: IVec3) -> impl Iterator<Item = BrickCoord> {
    let reach = IVec3::splat(MESH_REACH as i32);
    let lo = BrickCoord::containing(min_voxel.saturating_sub(reach)).0;
    let hi = BrickCoord::containing(max_voxel.saturating_add(reach)).0;
    (lo.z..=hi.z).flat_map(move |z| {
        (lo.y..=hi.y).flat_map(move |y| (lo.x..=hi.x).map(move |x| BrickCoord::new(x, y, z)))
    })
}

/// One mesh vertex.
///
/// Normals are unit length from surface nets. Every consumer normalises
/// again all the same (the shader per fragment, the export after summing),
/// so a normal that a later step averages need not be put back to length.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
}

/// The triangles produced for one brick, in world space.
#[derive(Debug, Default, Clone)]
pub struct BrickMesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// The lattice cell each vertex came from, in world voxel coordinates.
    ///
    /// Surface nets puts at most one vertex in each cell, and two bricks sharing
    /// a seam derive that cell from the same world coordinate. So this is an
    /// exact identity for a vertex, which is what export welds on.
    ///
    /// Welding on the positions instead does not work. Two bricks compute the
    /// same seam vertex from the same corner values but at different
    /// intermediate magnitudes, so the results differ in the last bits, and any
    /// scheme that rounds a position onto a grid will split the pair whenever
    /// they straddle a boundary. That happened to about one vertex in a hundred
    /// and left hundreds of holes in an otherwise closed model.
    pub cells: Vec<IVec3>,
    /// The mask's STORED byte at each vertex, one per vertex, blended over its
    /// cell's eight corners by where it is in the cell.
    ///
    /// **Stored, with the polarity NOT applied**, because the polarity is
    /// resolved in the shader from a uniform: that is what makes Invert and
    /// Mask All one `u32` write instead of a remesh of the whole body. See
    /// [`crate::MaskField::bytes_weighted_at_cells`].
    ///
    /// Until issue 743 it was the byte of one corner, the lowest, which in a
    /// thin wall at an angle can be past the wall's middle: a wall masked on
    /// one side was drawn with bare spots there, and spots of mask behind.
    ///
    /// **The same byte in every brick that has the vertex**, or the tint would
    /// step along a seam: the cell is the same (see [`BrickMesh::cells`]), so
    /// the eight voxels are, and where the vertex is in the cell is worked out
    /// alike to the bit (`nets::within_cells`).
    ///
    /// **Always the same length as `vertices`**, including for an unmasked
    /// body, where it is a run of zeros. The pool writes it into a vertex
    /// buffer of its own, so a short one would leave the tail of a brick
    /// reading whatever the previous tenant of that slice left behind.
    pub mask: Vec<u8>,
    /// The paint at each vertex: sRGB and coverage, one for each vertex,
    /// blended as the mask is and by coverage besides. See
    /// [`crate::paint::field`]. A run of zeros for a body with no paint.
    pub paint: Vec<[u8; 4]>,
    /// The finish at each vertex, blended over its cell's eight corners:
    /// how metal, how much of that flakes, how much under a clear coat and
    /// how rough the coat, a byte each
    /// ([`crate::paint::finish::FinishAmounts::to_bytes`]), noughts for
    /// none. Empty for a body with no varnish or metal, which the pool
    /// writes as noughts. See `paint/finish.rs`.
    pub finish: Vec<[u8; 4]>,
    /// How concave the surface is at each vertex, as [`crate::signals`]
    /// encodes it, one byte per vertex.
    ///
    /// **Empty unless something asked for it**, and that is the one way this
    /// differs from `mask` and `paint`: [`crate::Volume::mesh_brick`] never
    /// fills it, [`crate::Volume::mesh_drawn`] does where creases are shown,
    /// and a reader takes an empty run as flat.
    pub cavity: Vec<u8>,
}

impl BrickMesh {
    /// Drop the contents but keep the allocations for reuse.
    #[inline]
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
        self.cells.clear();
        self.mask.clear();
        self.paint.clear();
        self.finish.clear();
        self.cavity.clear();
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    #[inline]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }
}

/// Reusable working memory for meshing.
///
/// Holding one of these across many bricks is what keeps meshing out of the
/// allocator. Create it once per worker and pass it in every time.
pub struct MeshScratch {
    pub(crate) apron: ApronBuffer,
    pub(crate) surface_nets: NetsBuffer,
    /// Where each vertex is in its cell, each 0..=1, for the mask, the paint
    /// and the finish blended by it (`volume/corners.rs`), and for what a
    /// drawn vertex is lit by. [`crate::Volume::mesh_brick`] alone fills it
    /// only for a body with one of the first three.
    pub(crate) within: Vec<glam::Vec3>,
}

impl MeshScratch {
    pub fn new() -> Self {
        Self { apron: ApronBuffer::new(), surface_nets: NetsBuffer::default(), within: Vec::new() }
    }

    /// The apron gathered by the last meshing call, for inspection in tests.
    pub fn apron(&self) -> &ApronBuffer {
        &self.apron
    }
}

impl Default for MeshScratch {
    fn default() -> Self {
        Self::new()
    }
}

/// Below this many bricks in ONE call, the thread hand off costs more than the
/// meshing saves.
///
/// "In one call" is the load-bearing half of that sentence:
/// [`crate::Document::mesh_dirty`] batches dirty bricks from every body so
/// that the comparison is made once, against the real total, instead of once
/// per body against a fraction of it.
pub(crate) const PARALLEL_MESH_THRESHOLD: usize = 4;

/// Mesh each of `work` into its own of `out`: on this core for a few, and on
/// every core for more. The one home of that choice, which is made over a
/// whole batch: see [`crate::Document::mesh_dirty`].
pub(crate) fn each_of<W: Sync>(
    work: &[W],
    out: &mut [BrickMesh],
    mesh_one: impl Fn(&W, &mut MeshScratch, &mut BrickMesh) + Sync,
) {
    assert_eq!(work.len(), out.len(), "one output mesh per brick");
    if work.len() < PARALLEL_MESH_THRESHOLD {
        let mut scratch = KeptScratch::take();
        for (one, mesh) in work.iter().zip(out) {
            mesh_one(one, &mut scratch, mesh);
        }
        return;
    }
    out.par_iter_mut()
        .zip(work)
        .for_each_init(KeptScratch::take, |scratch, (mesh, one)| mesh_one(one, scratch, mesh));
}

/// Run surface nets over an already gathered apron and write world space
/// triangles into `out`.
///
/// Crate private on purpose. Public meshing goes through
/// [`crate::Volume::mesh_brick`], which is the only thing that can produce a
/// gathered apron, so the halo can never be skipped.
///
/// The apron covers world voxels `origin - 1` through `origin + BRICK_DIM`,
/// so a sample at apron local coordinate `l` sits at world voxel
/// `l + origin - 1` ([`BrickCoord::apron_origin`]). Surface nets is asked for the full `[0, 33]` range: it
/// emits vertices for every cell in that range but skips faces on the positive
/// boundary, which is exactly what makes adjacent bricks tile without gaps or
/// double covered quads.
pub(crate) fn mesh_apron(
    apron: &ApronBuffer,
    coord: BrickCoord,
    voxel_size: f32,
    scratch: &mut NetsBuffer,
    out: &mut BrickMesh,
) {
    out.clear();

    surface_nets(apron.samples(), scratch);

    if scratch.indices.is_empty() {
        return;
    }

    // Apron local coordinate to world voxel, then to world space.
    let origin = coord.apron_origin().as_vec3();

    out.vertices.reserve(scratch.positions.len());
    out.cells.reserve(scratch.positions.len());
    // Apron local coordinate of the cell each vertex came from, offset to world.
    let cell_origin = coord.apron_origin();
    for (index, (position, normal)) in
        scratch.positions.iter().zip(scratch.normals.iter()).enumerate()
    {
        let cell = scratch.surface_points[index];
        let cell = cell_origin + IVec3::new(cell[0] as i32, cell[1] as i32, cell[2] as i32);
        out.cells.push(cell);

        let local = Vec3::from_array(*position);
        let world = (local + origin) * voxel_size;
        // Surface nets returns unnormalised gradients. Normalise once here
        // rather than per fragment. Degenerate gradients fall back to up so a
        // zero vector never reaches the shader.
        let n = Vec3::from_array(*normal);
        let n = n.try_normalize().unwrap_or(Vec3::Y);
        out.vertices.push(Vertex { position: world.to_array(), normal: n.to_array() });
    }

    out.indices.extend_from_slice(&scratch.indices);
}

#[cfg(test)]
mod tests {
    use crate::brick::apron_index;
    use fast_surface_nets::ndshape::{ConstShape, ConstShape3u32};

    /// The apron as the `fast-surface-nets` crate sees it. The mesher is this
    /// codebase's own now (`mesh/nets.rs`), and is held to that crate's
    /// output, so the two layouts still have to be the same one.
    type ApronShape = ConstShape3u32<34, 34, 34>;

    const _: () = assert!(
        crate::brick::APRON_DIM == 34,
        "ApronShape is hard coded to 34 because const generics cannot take APRON_DIM directly. \
         If BRICK_DIM changes, change ApronShape to match."
    );

    /// The apron gather writes with X fastest. If ndshape ever disagreed, every
    /// mesh would come out transposed and the seams would be subtly wrong, so
    /// pin the two layouts together.
    #[test]
    fn apron_layout_matches_ndshape() {
        for (x, y, z) in [(0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1), (33, 33, 33), (7, 11, 29)] {
            assert_eq!(
                apron_index(x, y, z) as u32,
                ApronShape::linearize([x as u32, y as u32, z as u32]),
                "layout mismatch at ({x}, {y}, {z})"
            );
        }
    }

    #[test]
    fn apron_shape_size_matches_constants() {
        assert_eq!(ApronShape::SIZE as usize, crate::brick::APRON_VOXELS);
    }
}
