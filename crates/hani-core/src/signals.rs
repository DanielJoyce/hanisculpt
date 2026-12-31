// SPDX-License-Identifier: AGPL-3.0-only

//! Signals read off the geometry: where the creases are, and where the edges.
//!
//! A wash runs into recesses and off edges, a drybrush catches edges and
//! nothing else, and a sculptor judging a form wants the creases drawn a
//! little darker than the light alone draws them. All three want one number
//! per point of the surface: how concave it is there.
//!
//! [`crate::generate`] already computes that number, for one purpose, into a
//! mask. This is the same measurement made available per mesh vertex, so the
//! viewport can draw it and so a paint operation previewed in the shader and
//! applied on the CPU have one definition to agree on.
//!
//! # The measurement
//!
//! For a true distance field the Laplacian is the sum of the principal
//! curvatures, and dividing by the gradient's length keeps that true where the
//! brushes have let the gradient drift from one. [`crate::generate`] argues
//! both at length and they are not repeated here.
//!
//! What is different is WHERE it is taken. A mask wants the value at a voxel.
//! A mesh vertex is not at a voxel: surface nets puts it somewhere inside a
//! lattice cell. So this is the curvature at the vertex: the measure at the
//! cell's eight corners, blended by where the vertex is among them, which is
//! a compact form over the 4x4x4 block of voxels round the cell.
//!
//! It was the measure at the middle of the cell until 2026-12-30 (issue 251).
//! Beside a hard crease the measure goes from all to nothing in a voxel or
//! two, and the middle of a cell is up to 0.87 of a voxel from its vertex, so
//! neighbours along one crease were given different values, and every crease
//! was drawn with a fringe of dark spikes.
//!
//! # The normal, from the same block
//!
//! What the window lights a vertex by is read there too, creases shown or
//! not: the field's differences a voxel either side of the vertex. The
//! mesher's own normal is the gradient over the one cell, and where a brush
//! has left the field a little uneven it changes from cell to cell by more
//! than the surface does, which was seen as a hatch of triangles over a
//! stroke (issue 178). Where the two part by more than a few degrees it is a
//! hard edge or a thin wall, and the mesher's is the truer
//! ([`Reading::facing`]). Only what is drawn has this normal
//! ([`Volume::mesh_drawn`]). [`Volume::mesh_brick`], which an export is made
//! from, keeps the mesher's, and neither the places nor the triangles are
//! touched.
//!
//! # Why it is bit for bit the same on both sides of a brick seam
//!
//! A vertex on a seam is emitted twice, once by each brick, and both have to
//! shade it identically or the seam is drawn. The cell is the identity that
//! makes that possible: both bricks derive it from the same world coordinate
//! ([`BrickMesh::cells`]), and where the vertex is in it is the same to the
//! bit in both (`mesh::within_cells`), so both evaluate the same expression
//! over the same 32 stored values in the same order. Where the block
//! overhangs a brick's own apron, by one voxel on the cells along its faces,
//! the missing samples are read from the volume, which is where the apron got
//! the rest.
//!
//! # What it costs
//!
//! 32 samples a vertex, which the normal wants whether creases are shown or
//! not. The byte is made only where a caller asks for it:
//! [`Document::mesh_dirty_with_cavity`] sits beside [`Document::mesh_dirty`]
//! and the application chooses between them by whether anything on screen is
//! using the result. A mesh made without it carries an empty
//! [`BrickMesh::cavity`], which every reader takes as flat.

use glam::{IVec3, Vec3, Vec4};

use crate::body::{Document, NodeId};
use crate::brick::{APRON_DIM, APRON_VOXELS, BrickCoord, NARROW_BAND, apron_index};
use crate::mesh::{self, BrickMesh, MeshScratch, within_cells};
use crate::volume::{Held, Near, Volume};

/// The feature size that is a full crease, in millimetres: what the view draws
/// fully dark, and what a Fill that stops at creases stops at first.
///
/// A size and not a curvature, for the reason the cavity MASK's slider is one:
/// it means the same thing at every voxel size. Narrower features than this
/// saturate; broader ones fade in proportion, so a fold four times as wide is
/// drawn a quarter as dark. One millimetre is about the finest thing a
/// filament printer resolves, which makes "drawn fully dark" and "will be a
/// real crease in the print" roughly the same statement.
const CREASE_MM: f32 = 1.0;

/// How many units of the crease signal a full crease is, at `voxel_size`
/// millimetres a voxel.
///
/// A feature `w` voxels across reads a curvature of `4 / w`, so `w / 4` brings
/// one of exactly that size to a full crease, and one twice as broad to half
/// of one. The voxel size is in the ratio, so the same model at a finer voxel
/// has the same creases.
#[contracts::debug_requires(voxel_size > 0.0)]
pub fn crease_gain(voxel_size: f32) -> f32 {
    CREASE_MM / voxel_size / 4.0
}

/// The largest curvature the byte can carry, in 1/voxel.
///
/// A sphere of radius `R` voxels reads `2 / R`, so this is a feature two
/// voxels across, which is the finest thing the lattice can be said to hold
/// at all ([`crate::generate`] draws the same line for its slider).
pub const CAVITY_RANGE: f32 = 2.0;

/// The byte that means flat.
pub const CAVITY_FLAT: u8 = 128;

/// The byte that means "not measured", which is what a mesh made without the
/// signal uploads. Never produced by [`encode_cavity`].
pub const CAVITY_ABSENT: u8 = 0;

/// The gradient lengths the normalisation will believe. [`crate::generate`]'s
/// own, for its own reasons: a plateau would turn rounding into curvature.
const GRADIENT_FLOOR: f32 = 0.5;
const GRADIENT_CEILING: f32 = 2.0;

/// Curvature as a byte: 128 flat, above it concave, below it convex.
///
/// **A square root curve, not a straight line.** Most of a real surface is
/// nearly flat, and the differences worth drawing there are small: a 2 mm
/// fold on a 0.1 mm voxel reads 0.2 of a range of 2. On a straight line that
/// is thirteen levels from flat to full. On this curve it is forty.
///
/// Never returns [`CAVITY_ABSENT`]: the most convex value encodes as 1.
#[inline]
pub fn encode_cavity(cavity: f32) -> u8 {
    let scaled = (cavity.abs() / CAVITY_RANGE).min(1.0).sqrt() * 127.0;
    let signed = if cavity < 0.0 { -scaled } else { scaled };
    (128.0 + signed).round().clamp(1.0, 255.0) as u8
}

/// The inverse of [`encode_cavity`], in 1/voxel. Positive is concave.
///
/// [`CAVITY_ABSENT`] decodes as flat, which is what makes a mesh without the
/// signal draw exactly as it did before the signal existed.
///
/// `sculpt.wgsl` has the same arithmetic, on the [`CAVITY_RANGE`] it is
/// handed, and `the_shader_decodes_cavity_the_way_the_engine_encodes_it` in
/// `hani-gpu` holds the two together.
#[cfg(any(test, feature = "test-support"))]
pub fn decode_cavity(byte: u8) -> f32 {
    if byte == CAVITY_ABSENT {
        return 0.0;
    }
    let t = (f32::from(byte) - 128.0) / 127.0;
    CAVITY_RANGE * t * t.abs()
}

/// Voxels the stencil of a drawn vertex ([`Reading::of`]) reads past the
/// corners of the cell the vertex is in, on each axis: from
/// `-CAVITY_STENCIL_REACH` to `1 + CAVITY_STENCIL_REACH` of the cell's base
/// corner. The marks for the remesh reach this far past a brick's apron
/// ([`crate::mesh::MESH_REACH`]).
pub const CAVITY_STENCIL_REACH: usize = 1;

/// The offsets of the stencil's outer reads from a cell's base corner, below
/// it and above it.
const STENCIL_LOW: i32 = -(CAVITY_STENCIL_REACH as i32);
const STENCIL_HIGH: i32 = 1 + CAVITY_STENCIL_REACH as i32;

/// Samples of an apron from the first a cell's stencil reads to the last.
const BLOCK: usize = {
    let across = (STENCIL_HIGH - STENCIL_LOW) as usize;
    apron_index(across, across, across) + 1
};

/// The cosine of how far the two readings of the way a surface faces, a voxel
/// either side of a vertex and over its own cell, may be apart and still be
/// of one surface: 3 degrees. On a stroke of clay, whose hatch the wider one
/// is there for, nine in ten are nearer than that.
const AGREED: f32 = 0.998_63;

/// The cosine of how far apart they are of two surfaces: 6 degrees. The wider
/// reading then goes round a hard edge or through a thin wall, and the cell's
/// own is of the vertex's face.
const PARTED: f32 = 0.994_52;

/// What the field says at a point in a lattice cell, from the voxels round it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Reading {
    /// Half the difference across the two voxels round the point, on each
    /// axis. Not unit length.
    gradient: Vec3,
    /// The sum of the second differences.
    laplacian: f32,
}

impl Reading {
    /// The field at `within` a cell, 0..=1 on each axis from its base corner:
    /// the differences at the cell's eight corners, each weighed by how near
    /// the point is to it.
    ///
    /// `row` takes the offset of a row along X from the base corner, on Y and
    /// on Z, each in `STENCIL_LOW..=STENCIL_HIGH` (`-1..=2`), and returns the
    /// four stored distances from `STENCIL_LOW` to `STENCIL_HIGH` along it.
    /// `None` when any of the 32 samples that count is saturated or not
    /// finite: a stencil with a foot on the edge of the band measures the
    /// band.
    ///
    /// The order of every sum below is fixed and is part of the contract. Two
    /// bricks evaluating this for one vertex must get the same bits. It is
    /// written a row at a time and not a line of the cell at a time, and the
    /// second differences are left at nought unless `BENT`: every vertex of
    /// every remesh is read by this.
    #[inline(always)]
    fn of<const BENT: bool>(row: impl Fn(i32, i32) -> Vec4, within: Vec3) -> Option<Self> {
        const LOW: i32 = STENCIL_LOW;
        const HIGH: i32 = STENCIL_HIGH;
        let ([x0, y0, z0], [x1, y1, z1]) = ((1.0 - within).to_array(), within.to_array());
        // The rows through the cell, then those beside it on Y and on Z.
        let [a, b, c, d] = [row(0, 0), row(1, 0), row(0, 1), row(1, 1)];
        let beside_y = [row(LOW, 0), row(HIGH, 0), row(LOW, 1), row(HIGH, 1)];
        let beside_z = [row(0, LOW), row(0, HIGH), row(1, LOW), row(1, HIGH)];

        // Not a number is not less than the band either. Of a row beside the
        // cell the two samples over the cell count alone.
        let believed = |rows: [Vec4; 4]| {
            let [a, b, c, d] = rows.map(|row| row.abs().cmplt(Vec4::splat(NARROW_BAND)));
            (a & b & c & d).bitmask()
        };
        let over_the_cell = believed(beside_y) & believed(beside_z);
        if believed([a, b, c, d]) != 0b1111 || over_the_cell & 0b0110 != 0b0110 {
            return None;
        }

        // Half a difference across the point on an axis is of the four rows
        // or samples along it, blended by the place on the other two.
        let place = (a * y0 + b * y1) * z0 + (c * y0 + d * y1) * z1;
        let over_x = Vec4::new(0.0, x0, x1, 0.0);
        let steps = |[before, after]: [Vec4; 2], [low, high]: [Vec4; 2], at: [f32; 2]| {
            (high - before) * at[0] + (after - low) * at[1]
        };
        let bends = |[before, after]: [Vec4; 2], [low, high]: [Vec4; 2], at: [f32; 2]| {
            (before - low - low + high) * at[0] + (low - high - high + after) * at[1]
        };
        let [y_low, y_high] = [[beside_y[0], beside_y[1]], [beside_y[2], beside_y[3]]];
        let [z_low, z_high] = [[beside_z[0], beside_z[1]], [beside_z[2], beside_z[3]]];
        let across_y = steps(y_low, [a, b], [y0, y1]) * z0 + steps(y_high, [c, d], [y0, y1]) * z1;
        let across_z = steps(z_low, [a, c], [z0, z1]) * y0 + steps(z_high, [b, d], [z0, z1]) * y1;
        let gradient = Vec3::new(
            place.dot(Vec4::new(-x0, -x1, x0, x1)),
            across_y.dot(over_x),
            across_z.dot(over_x),
        );
        let mut laplacian = 0.0;
        if BENT {
            let bent_y = bends(y_low, [a, b], [y0, y1]) * z0 + bends(y_high, [c, d], [y0, y1]) * z1;
            let bent_z = bends(z_low, [a, c], [z0, z1]) * y0 + bends(z_high, [b, d], [z0, z1]) * y1;
            laplacian = place.dot(Vec4::new(x0, x1 - 2.0 * x0, x0 - 2.0 * x1, x1))
                + (bent_y + bent_z).dot(over_x);
        }
        Some(Self { gradient: gradient * 0.5, laplacian })
    }

    /// Curvature in 1/voxel, positive where the surface is concave.
    fn cavity(&self) -> f32 {
        // The field is negative inside, so the Laplacian is positive on a
        // convex surface. A cavity is the other sign.
        -self.laplacian / self.gradient.length().clamp(GRADIENT_FLOOR, GRADIENT_CEILING)
    }

    /// The way to light a vertex whose own cell has it facing `cell`: this
    /// reading's where the two agree, the cell's where they part, and between
    /// the two a blend, so that nothing jumps from one vertex to the next.
    /// See [`AGREED`] and [`PARTED`].
    ///
    /// With this reading everywhere a hard edge was drawn a quarter wider and
    /// a wall of a voxel twice as far off its face (issue 251).
    fn facing(&self, cell: Vec3) -> Vec3 {
        let wide = self.gradient / self.gradient.length();
        let together = wide.dot(cell);
        if together >= AGREED {
            wide
        } else if together > PARTED {
            cell.lerp(wide, (together - PARTED) / (AGREED - PARTED)).normalize()
        } else {
            // Or not a number, of a gradient of nought.
            cell
        }
    }
}

impl Volume {
    /// The field at `within` the cell whose base corner is the world voxel
    /// `cell`, read straight from the volume: what [`Volume::mesh_drawn`] is
    /// held to.
    #[cfg(test)]
    fn reading_at(&self, cell: IVec3, within: Vec3) -> Option<Reading> {
        let row = |y, z| {
            Vec4::from_array(std::array::from_fn(|x| {
                self.sample_voxel(cell + IVec3::new(x as i32 + STENCIL_LOW, y, z))
            }))
        };
        Reading::of::<true>(row, within)
    }

    /// One brick as the window draws it: [`Volume::mesh_brick`], each vertex
    /// lit by the way the field round it faces, and with its cavity bytes if
    /// creases are shown.
    pub fn mesh_drawn(
        &self,
        coord: BrickCoord,
        cavity: bool,
        scratch: &mut MeshScratch,
        out: &mut BrickMesh,
    ) {
        if cavity {
            self.mesh_read::<true>(coord, scratch, out);
        } else {
            self.mesh_read::<false>(coord, scratch, out);
        }
    }

    /// [`Volume::mesh_drawn`], built once for each answer to `CAVITY`.
    fn mesh_read<const CAVITY: bool>(
        &self,
        coord: BrickCoord,
        scratch: &mut MeshScratch,
        out: &mut BrickMesh,
    ) {
        self.mesh_brick(coord, scratch, out);
        if out.vertices.is_empty() {
            return;
        }
        let MeshScratch { apron, surface_nets, within } = scratch;
        debug_assert_eq!(apron.coord(), Some(coord), "the apron is some other brick's");
        if within.len() != out.vertices.len() {
            within_cells(apron.samples(), surface_nets, within);
        }
        let samples: &[f32; APRON_VOXELS] = apron.samples();
        // For the cells along the apron's faces, near one vertex in five:
        // the bricks round this one, each looked up once, where a lookup a
        // sample was most of what a drawn mesh cost.
        let near = Near::round(coord, |coord| Held::of(self.brick(coord)));
        // Apron local `l` is world voxel `l + origin - 1`.
        let apron_origin = coord.apron_origin();
        let last = APRON_DIM as i32 - 1;
        if CAVITY {
            out.cavity.reserve(out.vertices.len());
        }
        for ((vertex, cell), within) in out.vertices.iter_mut().zip(&out.cells).zip(&*within) {
            let local = *cell - apron_origin;
            // The block spans `local + STENCIL_LOW` through
            // `local + STENCIL_HIGH` on each axis.
            let inside =
                local.min_element() >= -STENCIL_LOW && local.max_element() <= last - STENCIL_HIGH;
            let reading = if inside {
                let low = local + IVec3::splat(STENCIL_LOW);
                let from = apron_index(low.x as usize, low.y as usize, low.z as usize);
                let block = samples[from..].first_chunk::<BLOCK>().expect("inside the apron");
                let step = |at: i32| (at - STENCIL_LOW) as usize;
                let row = |y, z| Vec4::from_slice(&block[apron_index(0, step(y), step(z))..]);
                Reading::of::<CAVITY>(row, *within)
            } else {
                // A cell along a face of the apron. The same expression over
                // the same stored values, so the brick across the seam, for
                // which this cell may be interior, gets the same bits.
                let row = |y, z| near.four(*cell + IVec3::new(STENCIL_LOW, y, z));
                Reading::of::<CAVITY>(row, *within)
            };
            let normal = Vec3::from_array(vertex.normal);
            if let Some(reading) = reading {
                vertex.normal = reading.facing(normal).to_array();
            }
            if CAVITY {
                out.cavity.push(reading.map_or(CAVITY_FLAT, |read| encode_cavity(read.cavity())));
            }
        }
    }

    /// [`Volume::mesh_bricks`], each as the window draws it.
    pub fn mesh_bricks_drawn(&self, coords: &[BrickCoord], cavity: bool, out: &mut [BrickMesh]) {
        mesh::each_of(coords, out, |coord, scratch, mesh| {
            self.mesh_drawn(*coord, cavity, scratch, mesh);
        });
    }
}

impl Document {
    /// [`Document::mesh_dirty`], with each mesh also carrying its cavity
    /// bytes.
    pub fn mesh_dirty_with_cavity(&self, work: &[(NodeId, BrickCoord)], out: &mut [BrickMesh]) {
        self.mesh_batch(work, true, out);
    }
}

#[cfg(test)]
mod tests {
    use rustc_hash::FxHashMap;

    use super::*;
    use crate::brick::{INSIDE, OUTSIDE};
    use crate::brush::{Brush, BrushDirection, BrushKind, BrushScratch, Stamp};
    use crate::paint::Finish;

    fn ball(radius: f32) -> Volume {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::splat(48.0), radius);
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// A solid block with a spherical void in the middle of it: the same
    /// surface as [`ball`], facing the other way.
    fn void(radius: f32) -> Volume {
        let mut volume = Volume::new(1.0);
        let centre = Vec3::splat(48.0);
        volume.edit_box(Vec3::splat(8.0), Vec3::splat(88.0), |position, _| {
            (radius - position.distance(centre)).clamp(INSIDE, OUTSIDE)
        });
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// Mesh every brick that could carry surface, with cavity, keyed by brick.
    fn meshed(volume: &Volume) -> Vec<(BrickCoord, BrickMesh)> {
        let mut coords: FxHashMap<BrickCoord, ()> = FxHashMap::default();
        for coord in volume.brick_coords() {
            for dz in -1..=1 {
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        coords.insert(BrickCoord(coord.0 + IVec3::new(dx, dy, dz)), ());
                    }
                }
            }
        }
        let mut coords: Vec<BrickCoord> = coords.into_keys().collect();
        coords.sort();
        let mut scratch = MeshScratch::new();
        coords
            .into_iter()
            .filter_map(|coord| {
                let mut mesh = BrickMesh::default();
                volume.mesh_drawn(coord, true, &mut scratch, &mut mesh);
                (!mesh.is_empty()).then_some((coord, mesh))
            })
            .collect()
    }

    /// Mean decoded cavity over the vertices within `reach` of the fixtures'
    /// centre. The reach is what keeps [`void`]'s outer faces, where the
    /// block simply stops, out of a mean that is about its inner one.
    fn mean_cavity(meshes: &[(BrickCoord, BrickMesh)], reach: f32) -> (f32, usize) {
        let mut sum = 0.0;
        let mut count = 0;
        for (_, mesh) in meshes {
            assert_eq!(mesh.cavity.len(), mesh.vertices.len(), "one cavity byte per vertex");
            for (vertex, byte) in mesh.vertices.iter().zip(&mesh.cavity) {
                if Vec3::from_array(vertex.position).distance(Vec3::splat(48.0)) < reach {
                    sum += decode_cavity(*byte);
                    count += 1;
                }
            }
        }
        (sum / count as f32, count)
    }

    /// A hollow a millimetre across, meshed, is a full crease at the voxel size
    /// it is that wide at, and one twice as broad half of one.
    #[test]
    fn a_hollow_a_millimetre_across_is_a_full_crease() {
        for radius in [6.0, 12.0] {
            let (bend, count) = mean_cavity(&meshed(&void(radius)), radius + 3.0);
            assert!(count > 100, "{count} vertices");
            let drawn = |mm: f32| bend * crease_gain(mm / (2.0 * radius));
            assert!((drawn(1.0) - 1.0).abs() < 0.15, "{radius}: {}", drawn(1.0));
            assert!((drawn(2.0) - 0.5).abs() < 0.08, "{radius}: {}", drawn(2.0));
        }
    }

    #[test]
    fn the_byte_round_trips_and_keeps_its_sign() {
        assert_eq!(encode_cavity(0.0), CAVITY_FLAT);
        assert_eq!(decode_cavity(CAVITY_FLAT), 0.0);
        assert_eq!(decode_cavity(CAVITY_ABSENT), 0.0, "an unmeasured vertex must draw as flat");
        let mut last = 0u8;
        for step in -40..=40 {
            let cavity = step as f32 * 0.06;
            let byte = encode_cavity(cavity);
            assert_ne!(byte, CAVITY_ABSENT, "{cavity} encoded as the byte that means absent");
            assert!(byte >= last, "the encoding is not monotonic at {cavity}");
            last = byte;
            let back = decode_cavity(byte);
            let clamped = cavity.clamp(-CAVITY_RANGE, CAVITY_RANGE);
            // The quantisation step grows with the value: fine near flat,
            // where it matters, and coarse at the ends.
            let step_here = 2.0 * CAVITY_RANGE * (clamped.abs() / CAVITY_RANGE).sqrt() / 127.0;
            assert!((back - clamped).abs() <= step_here + 1.0e-3, "{cavity} came back as {back}");
        }
        // Past the range it saturates and does not wrap.
        assert_eq!(encode_cavity(9.0), 255);
        assert_eq!(encode_cavity(-9.0), 1);
    }

    #[test]
    fn a_ball_reads_convex_and_a_void_reads_concave_by_two_over_the_radius() {
        // The two signs are one character apart and both produce a plausible
        // picture, which is why `generate` tests each and why this does.
        for radius in [8.0_f32, 16.0, 30.0] {
            let expected = 2.0 / radius;

            let (convex, count) = mean_cavity(&meshed(&ball(radius)), radius + 3.0);
            assert!(count > 500, "a ball of radius {radius} meshed to {count} vertices");
            assert!(
                (convex + expected).abs() < 0.2 * expected + 0.004,
                "a ball of radius {radius} read {convex}, expected {}",
                -expected
            );

            let (concave, hollow) = mean_cavity(&meshed(&void(radius)), radius + 3.0);
            assert!(hollow > 500, "a void of radius {radius} meshed to {hollow} vertices");
            assert!(
                (concave - expected).abs() < 0.2 * expected + 0.004,
                "a void of radius {radius} read {concave}, expected {expected}"
            );
        }
    }

    #[test]
    fn a_flat_face_reads_flat() {
        let mut volume = Volume::new(1.0);
        let normal = Vec3::new(0.3, 1.0, -0.45).normalize();
        volume.edit_box(Vec3::splat(8.0), Vec3::splat(88.0), |position, _| {
            ((position - Vec3::splat(48.3)).dot(normal)).clamp(INSIDE, OUTSIDE)
        });
        // Only the middle of the slab: its rim, where the box ends, is an
        // edge of the fixture and not a flat face.
        let mut seen = 0;
        for (_, mesh) in meshed(&volume) {
            for (vertex, byte) in mesh.vertices.iter().zip(&mesh.cavity) {
                let at = Vec3::from_array(vertex.position);
                if (at - Vec3::splat(48.0)).abs().max_element() < 24.0 {
                    seen += 1;
                    assert!(
                        (i16::from(*byte) - i16::from(CAVITY_FLAT)).abs() <= 1,
                        "a flat face read byte {byte} at {at}"
                    );
                }
            }
        }
        assert!(seen > 500, "only {seen} vertices of the face were looked at");
    }

    #[test]
    fn both_sides_of_a_brick_seam_are_lit_the_same() {
        // A sculpted ball, so the values along the seams are not the tidy
        // ones a seeded sphere has. Every vertex that two bricks both emit
        // must carry one byte and one normal, or the seam is drawn.
        let mut volume = ball(30.0);
        let brush =
            Brush { kind: BrushKind::Draw, radius: 12.0, strength: 0.8, ..Brush::default() };
        let mut scratch = BrushScratch::new();
        for towards in [Vec3::X, Vec3::new(0.5, 0.6, 0.62), Vec3::new(-0.3, 0.2, 0.93)] {
            let towards = towards.normalize();
            let stamp =
                Stamp::new(Vec3::splat(48.0) + towards * 30.0, towards, BrushDirection::Add);
            for _ in 0..4 {
                brush.apply(&mut volume, &stamp, &mut scratch);
            }
        }

        // And a cut askew, whose hard rim is lit by neither reading alone.
        let cut = Vec3::new(-0.7, 0.5, 0.3).normalize();
        volume.edit_box(Vec3::splat(8.0), Vec3::splat(88.0), |position, now| {
            now.max((position - Vec3::splat(48.0)).dot(cut) - 14.0).clamp(INSIDE, OUTSIDE)
        });

        let mut seen: FxHashMap<IVec3, ((u8, [u32; 3]), BrickCoord)> = FxHashMap::default();
        let mut shared = 0;
        let mut distinct: FxHashMap<u8, ()> = FxHashMap::default();
        for (coord, mesh) in meshed(&volume) {
            for index in 0..mesh.vertices.len() {
                let byte = mesh.cavity[index];
                distinct.insert(byte, ());
                let lit = (byte, mesh.vertices[index].normal.map(f32::to_bits));
                if let Some((other, from)) = seen.insert(mesh.cells[index], (lit, coord)) {
                    shared += 1;
                    assert_eq!(
                        other, lit,
                        "a vertex shared by {from:?} and {coord:?} reads {other:?} in one and \
                         {lit:?} in the other"
                    );
                }
            }
        }
        // The controls: there were seams to disagree across, and the signal
        // varies, so agreeing was not the agreement of two constants.
        assert!(shared > 200, "only {shared} vertices were shared between bricks");
        assert!(distinct.len() > 20, "the sculpted ball reads only {} values", distinct.len());
    }

    #[test]
    fn the_apron_path_and_the_volume_path_agree() {
        // `mesh_drawn` takes the fast path through the apron for every cell
        // it can. That must be the same numbers the slow path gives, at every
        // vertex, because the slow path is what the brick across a seam may
        // be taking for the same cell.
        let volume = ball(22.0);
        let (mut scratch, mut mesh) = (MeshScratch::new(), BrickMesh::default());
        let (mut checked, mut turned) = (0, 0);
        for coord in volume.brick_coords() {
            volume.mesh_brick(coord, &mut scratch, &mut mesh);
            let own: Vec<Vec3> = mesh.vertices.iter().map(|v| Vec3::from(v.normal)).collect();
            volume.mesh_drawn(coord, true, &mut scratch, &mut mesh);
            for (at, vertex) in mesh.vertices.iter().enumerate() {
                let reading =
                    volume.reading_at(mesh.cells[at], scratch.within[at]).expect("a clean ball");
                assert_eq!(mesh.cavity[at], encode_cavity(reading.cavity()), "{coord:?} {at}");
                let facing = reading.facing(own[at]);
                assert_eq!(vertex.normal, facing.to_array(), "{coord:?} {at}");
                turned += usize::from(facing != own[at]);
                checked += 1;
            }
        }
        assert!(checked > 1000);
        assert!(turned > 1000, "only {turned} normals are not the mesher's own");
    }

    /// [`Reading::of`] a field of the offset from the cell's base corner.
    fn read(field: impl Fn(Vec3) -> f32, within: Vec3) -> Option<Reading> {
        let row = |y, z| {
            let at = |x| field(IVec3::new(x, y, z).as_vec3());
            Vec4::new(at(-1), at(0), at(1), at(2))
        };
        Reading::of::<true>(row, within)
    }

    #[test]
    fn a_stencil_with_a_foot_on_the_band_edge_is_not_believed() {
        // A field that saturates between samples the block reads: the honest
        // answer is "not measured", which draws as flat.
        let middle = Vec3::splat(0.5);
        assert_eq!(read(|at| if at.x < 2.0 { 0.5 } else { OUTSIDE }, middle), None);
        assert_eq!(read(|_| f32::NAN, middle), None);
        // Nor is a gradient of nought a way to face.
        let still = read(|_| 0.5, middle).expect("measured");
        assert_eq!(still.facing(Vec3::Y), Vec3::Y);
        // And the control: a clean linear field is measured, is flat, and
        // faces the way it rises, wherever in the cell it is asked.
        let slope = Vec3::new(0.7, -0.3, 0.2);
        for within in [middle, Vec3::ZERO, Vec3::new(0.9, 0.2, 0.4)] {
            let flat = read(|at| 0.3 + slope.dot(at), within).expect("a clean field");
            assert!(flat.cavity().abs() < 1.0e-5, "{flat:?}");
            assert!(flat.gradient.distance(slope) < 1.0e-5, "{flat:?}");
            // Taken where the cell says the same within a few degrees, and
            // left where it does not.
            let way = slope.normalize();
            assert!(flat.facing(way).distance(way) < 1.0e-5, "{flat:?}");
            let across = way.any_orthonormal_vector();
            let turned = |by: f32| (way + across * by.to_radians().tan()).normalize();
            assert!(flat.facing(turned(2.5)).distance(way) < 1.0e-5, "{flat:?}");
            let between = flat.facing(turned(4.5));
            assert!(between.dot(way) > turned(4.5).dot(way) && between.dot(way) < 0.999_99);
            assert_eq!([turned(6.5), -way].map(|cell| flat.facing(cell)), [turned(6.5), -way]);
        }
    }

    /// What is drawn is what is exported but for the way it is lit: not a
    /// vertex is moved, and not a triangle is another.
    #[test]
    fn a_drawn_brick_is_the_mesh_with_other_normals() {
        // Painted, varnished and masked, so that each has something to differ in.
        let mut volume = ball(26.0);
        assert!(volume.base_coat([200, 40, 10]) && volume.varnish_coat(Finish::Gloss));
        volume.edit_mask(IVec3::splat(8), IVec3::splat(48), |at, _, _| (at.x * 5 % 256) as u8);
        // What puts the layers together, as a frame does.
        volume.take_dirty(&mut Vec::new());
        let (mut scratch, mut plain) = (MeshScratch::new(), BrickMesh::default());
        let (mut seen, mut masked, mut finished) = (0, 0, 0);
        for (coord, drawn) in meshed(&volume) {
            volume.mesh_brick(coord, &mut scratch, &mut plain);
            let places = |mesh: &BrickMesh| -> Vec<[u32; 3]> {
                mesh.vertices.iter().map(|vertex| vertex.position.map(f32::to_bits)).collect()
            };
            assert_eq!(places(&plain), places(&drawn));
            assert_eq!((&plain.indices, &plain.cells), (&drawn.indices, &drawn.cells));
            assert_eq!((&plain.mask, &plain.paint), (&drawn.mask, &drawn.paint));
            assert_eq!(plain.finish, drawn.finish);
            masked += drawn.mask.iter().filter(|byte| **byte != 0).count();
            finished += drawn.finish.iter().filter(|finish| **finish != [0; 4]).count();
            seen += drawn.vertices.len();
        }
        assert!(seen > 1000, "the fixture meshed to {seen} vertices");
        assert!(masked > 500 && finished > 1000, "{masked} masked, {finished} varnished");
    }

    /// Two flat faces that meet in a hard crease, askew through the lattice,
    /// and the ways the two face and the crease runs.
    fn wedge() -> (Volume, [Vec3; 3]) {
        let turn = glam::Quat::from_euler(glam::EulerRot::YXZ, 0.5, 0.35, 0.2);
        let [one, other, along] = [Vec3::Y, Vec3::X, Vec3::Z].map(|axis| turn * axis);
        let mut volume = Volume::new(1.0);
        volume.edit_box(Vec3::splat(8.0), Vec3::splat(88.0), |position, _| {
            let from = position - Vec3::splat(48.4);
            from.dot(one).min(from.dot(other)).clamp(INSIDE, OUTSIDE)
        });
        (volume, [one, other, along])
    }

    /// A hard crease is drawn even along its length (issue 251): each face
    /// lit as its own from a little beyond the crease, and the crease shaded
    /// by how far from it a vertex is and not by where the lattice cut it.
    #[test]
    fn a_hard_crease_is_even_along_its_length() {
        let (volume, [one, other, along]) = wedge();
        // By how far a vertex is from the crease, a quarter of a voxel each:
        // how far its normal is off its own face's, and its shading.
        let mut off = vec![Vec::new(); 20];
        let mut shade = vec![Vec::new(); 20];
        for (_, mesh) in meshed(&volume) {
            for (vertex, byte) in mesh.vertices.iter().zip(&mesh.cavity) {
                let from = Vec3::from(vertex.position) - Vec3::splat(48.4);
                let row = ((from - along * from.dot(along)).length() * 4.0) as usize;
                if from.length() > 24.0 || row >= off.len() {
                    continue;
                }
                let face = if from.dot(one) < from.dot(other) { one } else { other };
                let turned = Vec3::from(vertex.normal).dot(face).clamp(-1.0, 1.0).acos();
                off[row].push(turned.to_degrees());
                // As the window has it at 0.25 mm: all of a crease from 1.
                shade[row].push(decode_cavity(*byte).min(1.0));
            }
        }
        let mean = |row: &[f32]| row.iter().sum::<f32>() / row.len() as f32;
        let spread = |row: &[f32]| {
            let mean = mean(row);
            (row.iter().map(|at| (at - mean).powi(2)).sum::<f32>() / row.len() as f32).sqrt()
        };
        for (row, (off, shade)) in off.iter().zip(&shade).enumerate() {
            let out = row as f32 / 4.0;
            // Measured where the vertex is it is 0.19 at the most, and at the
            // middle of its cell 0.32, which is the fringe of the issue.
            let spread = spread(shade);
            assert!(spread < 0.22, "{out} voxels out the shading varies by {spread}");
            let most = off.iter().copied().fold(0.0, f32::max);
            let allowed = match out {
                2.0.. => 0.6,
                1.5.. => 3.0,
                1.0.. => 7.5,
                _ => continue,
            };
            assert!(most < allowed, "{out} voxels out a normal is {most} degrees off its face");
        }
    }

    /// How far each vertex's normal is off the mean of those it shares a
    /// triangle with, in degrees, over the vertices `near` says: the mean.
    fn hatch(meshes: &[BrickMesh], near: impl Fn(Vec3) -> bool) -> f32 {
        let (mut sum, mut count) = (0.0, 0);
        for mesh in meshes {
            let normal = |at: u32| Vec3::from(mesh.vertices[at as usize].normal);
            let mut round = vec![Vec3::ZERO; mesh.vertices.len()];
            for triangle in mesh.indices.as_chunks::<3>().0 {
                let whole: Vec3 = triangle.iter().map(|at| normal(*at)).sum();
                for at in triangle {
                    round[*at as usize] += whole - normal(*at);
                }
            }
            for (vertex, round) in mesh.vertices.iter().zip(round) {
                if near(Vec3::from(vertex.position)) && round != Vec3::ZERO {
                    let turned = Vec3::from(vertex.normal).dot(round.normalize());
                    sum += turned.clamp(-1.0, 1.0).acos().to_degrees();
                    count += 1;
                }
            }
        }
        assert!(count > 500, "only {count} vertices were looked at");
        sum / count as f32
    }

    /// A strip of clay is lit smoothly along its flanks, where the mesher's
    /// own normals change from cell to cell (issue 178).
    #[test]
    fn a_strip_of_clay_is_not_hatched() {
        use crate::brush::compound::{Actions, Compound, Layer};
        let mut volume = ball(30.0);
        let clay = Compound {
            actions: Actions::CLAY,
            radius: 12.0,
            strength: 0.3,
            profile: Default::default(),
            pattern: Default::default(),
        };
        let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
        volume.begin_stroke();
        layer.begin(true);
        let middle = Vec3::new(0.45, 0.35, 1.0).normalize();
        let along = middle.cross(Vec3::Y).normalize() + Vec3::Y * 0.4;
        for step in -8..=8 {
            let way = (middle + along * (step as f32 * 0.08)).normalize();
            let stamp = Stamp::new(Vec3::splat(48.0) + way * 30.0, way, BrushDirection::Add);
            clay.lay(&mut volume, &stamp.with_tangent(along), None, &mut layer, &mut scratch);
        }
        volume.end_stroke();
        let near = |at: Vec3| (at - Vec3::splat(48.0)).normalize().dot(middle) > 0.8;
        let coords: Vec<BrickCoord> = volume.brick_coords().collect();
        let mut meshes = vec![BrickMesh::default(); coords.len()];
        volume.mesh_bricks(&coords, &mut meshes);
        let own = hatch(&meshes, near);
        volume.mesh_bricks_drawn(&coords, false, &mut meshes);
        let drawn = hatch(&meshes, near);
        // 1.9 degrees and 1.0.
        assert!(drawn < own * 0.6, "neighbours are {drawn} degrees apart, by the mesher {own}");
    }

    /// A thin thing is lit as its own faces, the voxels past the far one
    /// notwithstanding: how far each normal is off its face, in degrees, by
    /// the mesher's normals and by the drawn ones.
    #[test]
    fn a_thin_wall_is_lit_as_its_own_faces() {
        let way = Vec3::new(0.3, 1.0, -0.45).normalize();
        let centre = Vec3::splat(48.4);
        type Shape = Box<dyn Fn(Vec3) -> (f32, Vec3) + Sync>;
        let wall = |half: f32| -> Shape {
            Box::new(move |at| {
                let up = at.dot(way);
                (up.abs() - half, way * up.signum())
            })
        };
        let rod = |radius: f32| -> Shape {
            Box::new(move |at| {
                let out = at - way * at.dot(way);
                (out.length() - radius, out.normalize_or(Vec3::Y))
            })
        };
        // How much further off than the mesher's the drawn ones may be, on
        // average.
        for (name, shape, more) in [
            ("a wall of 0.6", wall(0.3), 0.2),
            ("a wall of 1", wall(0.5), 0.2),
            ("a wall of 1.4", wall(0.7), 0.2),
            ("a wall of 2", wall(1.0), 2.0),
            ("a wall of 3", wall(1.5), 0.5),
            ("a rod of 1.4", rod(0.7), 0.0),
            ("a rod of 2", rod(1.0), 0.0),
            ("a rod of 3", rod(1.5), 0.0),
            ("a rod of 5", rod(2.5), 0.0),
        ] {
            let mut volume = Volume::new(1.0);
            volume.edit_box(Vec3::splat(8.0), Vec3::splat(88.0), |position, _| {
                shape(position - centre).0.clamp(INSIDE, OUTSIDE)
            });
            let (mut scratch, mut mesh) = (MeshScratch::new(), BrickMesh::default());
            let mut errors = [Vec::new(), Vec::new()];
            for coord in volume.brick_coords() {
                for (which, errors) in errors.iter_mut().enumerate() {
                    if which == 0 {
                        volume.mesh_brick(coord, &mut scratch, &mut mesh);
                    } else {
                        volume.mesh_drawn(coord, false, &mut scratch, &mut mesh);
                    }
                    for vertex in &mesh.vertices {
                        let at = Vec3::from(vertex.position) - centre;
                        if at.length() < 20.0 {
                            let turned = Vec3::from(vertex.normal).dot(shape(at).1);
                            errors.push(turned.clamp(-1.0, 1.0).acos().to_degrees());
                        }
                    }
                }
            }
            let mean = |errors: &[f32]| errors.iter().sum::<f32>() / errors.len() as f32;
            let most = |errors: &[f32]| errors.iter().copied().fold(0.0, f32::max);
            let [own, drawn] = &errors;
            assert!(own.len() > 200, "{name}: {} vertices", own.len());
            assert!(mean(drawn) < mean(own) + more, "{name}: off by {} on average", mean(drawn));
            // Never far out where the mesher is not.
            assert!(most(drawn) < most(own).max(5.0) + 0.1, "{name}: off by {}", most(drawn));
        }
    }

    #[test]
    fn meshing_with_cavity_changes_nothing_but_the_cavity() {
        // The whole promise of putting this beside `mesh_dirty` instead of
        // inside it.
        let doc = Document::from_volume(ball(26.0));
        let body = doc.active();
        let mut coords: Vec<BrickCoord> = doc.active_volume().brick_coords().collect();
        coords.sort();
        let work: Vec<(NodeId, BrickCoord)> = coords.iter().map(|coord| (body, *coord)).collect();

        let mut plain = vec![BrickMesh::default(); work.len()];
        let mut with = vec![BrickMesh::default(); work.len()];
        doc.mesh_dirty(&work, &mut plain);
        doc.mesh_dirty_with_cavity(&work, &mut with);

        let mut vertices = 0;
        for (a, b) in plain.iter().zip(&with) {
            assert_eq!(a.vertices, b.vertices);
            assert_eq!(a.indices, b.indices);
            assert_eq!(a.cells, b.cells);
            assert_eq!(a.mask, b.mask);
            assert_eq!(a.paint, b.paint);
            assert!(a.cavity.is_empty(), "the plain path grew a cavity");
            assert_eq!(b.cavity.len(), b.vertices.len());
            vertices += b.vertices.len();
        }
        assert!(vertices > 1000, "the fixture meshed to {vertices} vertices");

        // A buffer reused by the plain path after the other must not keep the
        // last tenant's bytes: the pool would upload them.
        doc.mesh_dirty(&work, &mut with);
        assert!(with.iter().all(|mesh| mesh.cavity.is_empty()), "a reused mesh kept stale cavity");
    }
}
