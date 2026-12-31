// SPDX-License-Identifier: AGPL-3.0-only

//! Surface nets over one brick's apron, visiting only the cells the surface
//! is in.
//!
//! The mesher was the `fast-surface-nets` crate, and it is a good one. What
//! it cannot know is what this field looks like: a brick's apron is 35,937
//! cells, and the surface passes through a sheet of them, a thousand or two.
//! The crate reads the eight corners of every cell to find that out, and for
//! a remesh that is most of the work: `stroke_profile` had it at 105
//! microseconds a brick on one core, bricks with no surface included.
//!
//! This finds the cells first. One pass over the samples makes a row of sign
//! bits for each of the apron's 34 by 34 lines, and a cell has the surface in
//! it exactly when its eight corners' bits are not all the same, which for a
//! whole line of cells is four rows and a few shifts. Only those cells are
//! then visited.
//!
//! **What it makes is what the crate makes, to the bit and in the same
//! order**: the same vertices, the same normals, the same triangles. The
//! arithmetic below is the crate's, written out a component at a time in the
//! order the crate's vector type does it, and a test holds the two to each
//! other on every kind of field there is a fixture for. That matters past
//! tidiness. A brick's mesh is compared, counted and exported all over this
//! codebase, and a mesher that differed in the last bit would move every one
//! of those numbers.

use glam::Vec3;

use crate::brick::{APRON_DIM, APRON_VOXELS, BRICK_DIM};

/// One line of the apron, a bit a sample: set where the sample is negative.
type Row = u64;

const DIM: usize = APRON_DIM;
/// Cells along an axis: one fewer than samples.
const CELLS: usize = DIM - 1;
const STRIDE_Y: usize = DIM;
const STRIDE_Z: usize = DIM * DIM;

const _: () = assert!(DIM <= 64, "a line of the apron has to fit a row of bits");

/// Offsets of a cell's eight corners from its lowest, in the crate's order:
/// bit 0 is x, bit 1 is y, bit 2 is z.
const CORNERS: [usize; 8] = [
    0,
    1,
    STRIDE_Y,
    STRIDE_Y + 1,
    STRIDE_Z,
    STRIDE_Z + 1,
    STRIDE_Z + STRIDE_Y,
    STRIDE_Z + STRIDE_Y + 1,
];

/// What the mesher makes, and what it keeps between calls so that a remesh
/// allocates nothing once warm.
#[derive(Debug, Default, Clone)]
pub(crate) struct NetsBuffer {
    /// A vertex for each cell the surface is in, in apron coordinates.
    pub positions: Vec<[f32; 3]>,
    /// The field's gradient at each vertex. Not unit length.
    pub normals: Vec<[f32; 3]>,
    /// Three to a triangle, into `positions`.
    pub indices: Vec<u32>,
    /// The cell each vertex came from.
    pub surface_points: Vec<[u32; 3]>,
    /// The same cell as an index into the samples.
    surface_strides: Vec<u32>,
    /// From a cell's index to its vertex. Only the entries of cells with a
    /// vertex are ever read, so the rest are whatever they were.
    stride_to_index: Vec<u32>,
    rows: Vec<Row>,
}

/// Mesh an apron of samples. Negative is inside.
pub(crate) fn surface_nets(sdf: &[f32; APRON_VOXELS], out: &mut NetsBuffer) {
    surface_nets_within(sdf, [0; 3], [CELLS - 1; 3], out);
}

/// Mesh the cells of an apron from `low` to `high` (each 0 to 32), and make
/// the quads only of the vertices of those a cell or more above `low` on
/// every axis, whose quads' other cells are among them: the same vertices
/// and the same quads [`surface_nets`] makes there, to the bit. Only the
/// samples from `low` to `high` and one more on each axis are read.
///
/// For the catch preview, which wants the mesh under the brush and not the
/// whole brick (issue 240). From nought to 32 on every axis it is
/// [`surface_nets`].
pub(crate) fn surface_nets_within(
    sdf: &[f32; APRON_VOXELS],
    low: [usize; 3],
    high: [usize; 3],
    out: &mut NetsBuffer,
) {
    out.positions.clear();
    out.normals.clear();
    out.indices.clear();
    out.surface_points.clear();
    out.surface_strides.clear();
    out.stride_to_index.resize(APRON_VOXELS, u32::MAX);
    out.rows.resize(DIM * DIM, 0);

    // Which samples are negative, a row of bits a line.
    let (mut any, mut all) = (0 as Row, !(0 as Row));
    let (lines, _) = sdf.as_chunks::<DIM>();
    for z in low[2]..=high[2] + 1 {
        for y in low[1]..=high[1] + 1 {
            let line = y + z * DIM;
            let bits = negatives(&lines[line]);
            out.rows[line] = bits;
            any |= bits;
            all &= bits;
        }
    }
    let whole: Row = (1 << DIM) - 1;
    if any == 0 || all & whole == whole {
        // One sign throughout: no surface, and no cell to visit.
        return;
    }

    // The cells from `low` to `high` along a line.
    let cells: Row = ((1 << (high[0] + 1)) - 1) & !((1 << low[0]) - 1);
    for z in low[2]..=high[2] {
        for y in low[1]..=high[1] {
            let row = y + z * DIM;
            let (a, b, c, d) =
                (out.rows[row], out.rows[row + 1], out.rows[row + DIM], out.rows[row + DIM + 1]);
            let mut mixed = crossed([a, b, c, d]) & cells;
            while mixed != 0 {
                let x = mixed.trailing_zeros() as usize;
                mixed &= mixed - 1;
                let stride = x + y * STRIDE_Y + z * STRIDE_Z;
                vertex(sdf, [x, y, z], stride, out);
            }
        }
    }

    quads(sdf, low.map(|at| at as u32), out);
}

/// The cells of a line that the surface is in, a bit each, from which samples
/// of the four lines along the cells' edges are negative. A cell's corners are
/// at x and x + 1 of each of the four.
#[inline]
fn crossed([a, b, c, d]: [Row; 4]) -> Row {
    let (some, every) = (a | b | c | d, a & b & c & d);
    (some | (some >> 1)) & !(every & (every >> 1))
}

/// Which voxels of a brick are a corner of a cell the surface is in, a bit
/// each, a line along X to a number: the voxels whose paint and mask a mesh
/// reads, this brick's or the one's beside it.
pub(crate) type ReadLines = [u32; BRICK_DIM * BRICK_DIM];

/// The [`ReadLines`] of the voxels from `lo` to `hi` of a brick (each 0 to 31),
/// from its apron. Of the samples only those from `lo` to two past `hi` along Y
/// and Z are read, and the lines along X whole; what is outside the box is
/// left at nought.
pub(crate) fn lines_read(sdf: &[f32; APRON_VOXELS], lo: [usize; 2], hi: [usize; 2]) -> ReadLines {
    let (lines, _) = sdf.as_chunks::<DIM>();
    let mut negative = [0 as Row; DIM * DIM];
    for z in lo[1]..=hi[1] + 2 {
        for y in lo[0]..=hi[0] + 2 {
            negative[y + z * DIM] = negatives(&lines[y + z * DIM]);
        }
    }
    let cells = |y: usize, z: usize| {
        let at = y + z * DIM;
        crossed([negative[at], negative[at + 1], negative[at + DIM], negative[at + DIM + 1]])
    };
    let mut out = [0; BRICK_DIM * BRICK_DIM];
    for z in lo[1]..=hi[1] {
        for y in lo[0]..=hi[0] {
            // A voxel is one along from its place in the apron, and is a
            // corner of the cell there and of the cell before it, each way.
            let round = cells(y, z) | cells(y + 1, z) | cells(y, z + 1) | cells(y + 1, z + 1);
            out[y + z * BRICK_DIM] = (round | (round >> 1)) as u32;
        }
    }
    out
}

/// Which samples of a line are negative, a bit each, the first sample lowest.
///
/// This is the one pass over every sample, 39,304 of them a brick, so it is
/// worth four at a time where the machine can: a compare and a movemask, both
/// of which every x86-64 has. `-0.0` and a NaN are not negative here, as they
/// are not for `<`.
#[cfg(target_arch = "x86_64")]
#[inline]
fn negatives(line: &[f32; DIM]) -> Row {
    use std::arch::x86_64::{_mm_cmplt_ps, _mm_loadu_ps, _mm_movemask_ps, _mm_setzero_ps};
    let mut bits: Row = 0;
    let (fours, rest) = line.as_chunks::<4>();
    let mut at = 0;
    for four in fours {
        // SAFETY: SSE2 is part of x86-64, and `four` is four floats, which is
        // what an unaligned load reads.
        let mask =
            unsafe { _mm_movemask_ps(_mm_cmplt_ps(_mm_loadu_ps(four.as_ptr()), _mm_setzero_ps())) };
        bits |= (mask as Row) << at;
        at += 4;
    }
    for (index, value) in rest.iter().enumerate() {
        bits |= Row::from(*value < 0.0) << (at + index);
    }
    bits
}

#[cfg(not(target_arch = "x86_64"))]
#[inline]
fn negatives(line: &[f32; DIM]) -> Row {
    let mut bits: Row = 0;
    for (x, value) in line.iter().enumerate() {
        bits |= Row::from(*value < 0.0) << x;
    }
    bits
}

/// The vertex of one cell the surface is in: the mean of where the surface
/// crosses the cell's edges, and the field's gradient there.
#[inline]
fn vertex(sdf: &[f32; APRON_VOXELS], cell: [usize; 3], stride: usize, out: &mut NetsBuffer) {
    let d = corners(sdf, stride);
    let s = place(&d);
    out.stride_to_index[stride] = out.positions.len() as u32;
    out.positions.push([cell[0] as f32 + s[0], cell[1] as f32 + s[1], cell[2] as f32 + s[2]]);
    out.normals.push(gradient(&d, s));
    out.surface_points.push([cell[0] as u32, cell[1] as u32, cell[2] as u32]);
    out.surface_strides.push(stride as u32);
}

/// Where each vertex of `nets`, the mesh of `sdf`, is in its cell, 0..=1 on
/// each axis from the cell's lowest corner, into `out`: what a blend of the
/// voxels round a vertex weighs them by.
///
/// **The same to the bit in every brick that has the vertex.** The cells
/// along an apron's faces are in two bricks' meshes and more, at the low end
/// of one and at the high end of the other, and a place worked out from the
/// position is rounded differently at the two. So theirs is worked out as the
/// mesher did, from the eight samples, which are the same samples in each.
/// Every other vertex is in this mesh alone, and there the cell is taken from
/// the position, which costs less.
pub(crate) fn within_cells(sdf: &[f32; APRON_VOXELS], nets: &NetsBuffer, out: &mut Vec<Vec3>) {
    const LAST: u32 = CELLS as u32 - 1;
    out.clear();
    out.extend(nets.positions.iter().zip(&nets.surface_points).zip(&nets.surface_strides).map(
        |((position, cell), stride)| {
            if cell.iter().any(|at| *at == 0 || *at == LAST) {
                Vec3::from_array(place(&corners(sdf, *stride as usize)))
            } else {
                Vec3::from_array(*position) - Vec3::from_array(cell.map(|at| at as f32))
            }
        },
    ));
}

/// The samples at the eight corners of the cell at `stride`.
#[inline(always)]
fn corners(sdf: &[f32; APRON_VOXELS], stride: usize) -> [f32; 8] {
    let corners = &sdf[stride..stride + CORNERS[7] + 1];
    CORNERS.map(|corner| corners[corner])
}

/// Where the vertex of a cell with the samples `d` at its corners is in it:
/// the mean of where the surface crosses the cell's edges.
#[inline(always)]
fn place(d: &[f32; 8]) -> [f32; 3] {
    // The mean of the edge crossings, an edge at a time.
    //
    // The crate has this as `interp2 * corner1 + interp1 * corner2` on
    // vectors, where the corners are the ends of the edge and every
    // coordinate of them is nought or one. Written out by coordinate that is
    // one of three things, and each is here as what it comes to:
    //
    // - along the edge, where the ends are nought and one: `interp2 * 0.0 +
    //   interp1`, kept as written, because nought times a number is not
    //   always the nought it looks like;
    // - across it where both ends are one: `interp2 + interp1`, which is not
    //   always one and so is added up as it is;
    // - across it where both ends are nought: nought, and adding it to a sum
    //   that began at nought and has only had numbers that are not negative
    //   added to it changes nothing, so it is left out.
    //
    // The edges are in the crate's order, because the sum is taken in it.
    let mut count = 0u32;
    let mut sum = [0.0f32; 3];
    macro_rules! edge {
        ($first:expr, $second:expr, along $along:expr, at one [$($one:expr),*]) => {
            let (d1, d2) = (d[$first], d[$second]);
            if (d1 < 0.0) != (d2 < 0.0) {
                count += 1;
                let interp1 = d1 / (d1 - d2);
                let interp2 = 1.0 - interp1;
                sum[$along] += interp2 * 0.0 + interp1;
                $( sum[$one] += interp2 + interp1; )*
            }
        };
    }
    edge!(0b000, 0b001, along 0, at one []);
    edge!(0b000, 0b010, along 1, at one []);
    edge!(0b000, 0b100, along 2, at one []);
    edge!(0b001, 0b011, along 1, at one [0]);
    edge!(0b001, 0b101, along 2, at one [0]);
    edge!(0b010, 0b011, along 0, at one [1]);
    edge!(0b010, 0b110, along 2, at one [1]);
    edge!(0b011, 0b111, along 2, at one [0, 1]);
    edge!(0b100, 0b101, along 0, at one [2]);
    edge!(0b100, 0b110, along 1, at one [2]);
    edge!(0b101, 0b111, along 1, at one [0, 2]);
    edge!(0b110, 0b111, along 0, at one [1, 2]);
    let count = count as f32;
    [sum[0] / count, sum[1] / count, sum[2] / count]
}

/// The field's gradient at `s` inside a cell: along each axis, the four
/// edges that run that way, blended by where `s` is across the other two.
///
/// The crate's, a coordinate at a time. Its `yzx` and `zxy` are which of the
/// other two coordinates each line reads.
#[inline]
fn gradient(d: &[f32; 8], s: [f32; 3]) -> [f32; 3] {
    let neg = [1.0 - s[0], 1.0 - s[1], 1.0 - s[2]];
    // The four edge differences along one axis, and the two coordinates
    // across it, in the order the crate blends them.
    #[inline(always)]
    fn blend(edges: [f32; 4], neg: [f32; 3], s: [f32; 3], u: usize, v: usize) -> f32 {
        let [d00, d10, d01, d11] = edges;
        neg[u] * neg[v] * d00 + neg[u] * s[v] * d10 + s[u] * neg[v] * d01 + s[u] * s[v] * d11
    }
    [
        blend(
            [d[0b001] - d[0b000], d[0b101] - d[0b100], d[0b011] - d[0b010], d[0b111] - d[0b110]],
            neg,
            s,
            1,
            2,
        ),
        blend(
            [d[0b010] - d[0b000], d[0b011] - d[0b001], d[0b110] - d[0b100], d[0b111] - d[0b101]],
            neg,
            s,
            2,
            0,
        ),
        blend(
            [d[0b100] - d[0b000], d[0b110] - d[0b010], d[0b101] - d[0b001], d[0b111] - d[0b011]],
            neg,
            s,
            0,
            1,
        ),
    ]
}

/// A quad for every edge of the lattice the surface crosses, between the
/// vertices of the four cells round that edge.
///
/// A quad's other cells are below its vertex's along the two axes across
/// its edge, so only the vertices of cells above `low` on every axis (or at
/// nought, where the apron's own rule below leaves them out) have quads.
fn quads(sdf: &[f32; APRON_VOXELS], low: [u32; 3], out: &mut NetsBuffer) {
    let NetsBuffer { positions, indices, surface_points, surface_strides, stride_to_index, .. } =
        out;
    // No faces on the highest plane of cells: the brick beyond owns those,
    // which is what makes neighbours tile with no gap and no doubled quad.
    let last = (CELLS - 1) as u32;
    for (&[x, y, z], &stride) in surface_points.iter().zip(surface_strides.iter()) {
        if x < low[0] + u32::from(low[0] > 0)
            || y < low[1] + u32::from(low[1] > 0)
            || z < low[2] + u32::from(low[2] > 0)
        {
            continue;
        }
        let p = stride as usize;
        if y != 0 && z != 0 && x != last {
            quad(sdf, stride_to_index, positions, p, p + 1, STRIDE_Y, STRIDE_Z, indices);
        }
        if x != 0 && z != 0 && y != last {
            quad(sdf, stride_to_index, positions, p, p + STRIDE_Y, STRIDE_Z, 1, indices);
        }
        if x != 0 && y != 0 && z != last {
            quad(sdf, stride_to_index, positions, p, p + STRIDE_Z, 1, STRIDE_Y, indices);
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn quad(
    sdf: &[f32; APRON_VOXELS],
    stride_to_index: &[u32],
    positions: &[[f32; 3]],
    p1: usize,
    p2: usize,
    axis_b: usize,
    axis_c: usize,
    indices: &mut Vec<u32>,
) {
    let negative_face = match (sdf[p1] < 0.0, sdf[p2] < 0.0) {
        (true, false) => false,
        (false, true) => true,
        _ => return,
    };

    // Seen from the front:
    // v1 v3
    // v2 v4
    let v1 = stride_to_index[p1];
    let v2 = stride_to_index[p1 - axis_b];
    let v3 = stride_to_index[p1 - axis_c];
    let v4 = stride_to_index[p1 - axis_b - axis_c];
    let apart = |a: u32, b: u32| {
        let (a, b) = (positions[a as usize], positions[b as usize]);
        let (x, y, z) = (a[0] - b[0], a[1] - b[1], a[2] - b[2]);
        x * x + y * y + z * z
    };
    // Split along the shorter diagonal.
    let quad = if apart(v1, v4) < apart(v2, v3) {
        if negative_face { [v1, v4, v2, v1, v3, v4] } else { [v1, v2, v4, v1, v4, v3] }
    } else if negative_face {
        [v2, v3, v4, v2, v1, v3]
    } else {
        [v2, v4, v3, v2, v3, v1]
    };
    indices.extend_from_slice(&quad);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Noise;
    use fast_surface_nets::ndshape::ConstShape3u32;
    use fast_surface_nets::{SurfaceNetsBuffer, surface_nets as theirs};
    use proptest::prelude::*;

    type Shape = ConstShape3u32<34, 34, 34>;

    /// Hold this mesher to the crate's on one apron: every buffer, bit for
    /// bit and in order.
    fn same_as_the_crate(sdf: &[f32; APRON_VOXELS], what: &str) -> usize {
        let mut reference = SurfaceNetsBuffer::default();
        theirs(sdf.as_slice(), &Shape {}, [0; 3], [(APRON_DIM - 1) as u32; 3], &mut reference);
        let mut ours = NetsBuffer::default();
        // Twice into one buffer, so that what a call leaves behind is seen
        // not to reach the next.
        surface_nets(sdf, &mut ours);
        surface_nets(sdf, &mut ours);

        let bits = |list: &[[f32; 3]]| -> Vec<[u32; 3]> {
            list.iter().map(|v| [v[0].to_bits(), v[1].to_bits(), v[2].to_bits()]).collect()
        };
        assert_eq!(ours.surface_points, reference.surface_points, "{what}: the cells");
        assert_eq!(bits(&ours.positions), bits(&reference.positions), "{what}: the vertices");
        assert_eq!(bits(&ours.normals), bits(&reference.normals), "{what}: the normals");
        assert_eq!(ours.indices, reference.indices, "{what}: the triangles");
        ours.positions.len()
    }

    fn apron(mut of: impl FnMut(f32, f32, f32) -> f32) -> Box<[f32; APRON_VOXELS]> {
        let mut samples = vec![0.0f32; APRON_VOXELS];
        for (index, sample) in samples.iter_mut().enumerate() {
            let (x, y, z) = (index % DIM, index / DIM % DIM, index / (DIM * DIM));
            *sample = of(x as f32, y as f32, z as f32).clamp(-3.0, 3.0);
        }
        samples.into_boxed_slice().try_into().expect("an apron's worth")
    }

    #[test]
    fn a_ball_a_plane_and_a_corner_mesh_as_the_crate_meshes_them() {
        let ball = apron(|x, y, z| {
            ((x - 16.3).powi(2) + (y - 15.1).powi(2) + (z - 17.7).powi(2)).sqrt() - 11.4
        });
        assert!(same_as_the_crate(&ball, "a ball") > 500);
        // Through the lattice exactly: samples of nought, which are not
        // negative, and of minus nought, which is not either.
        let plane = apron(|x, _, _| x - 16.0);
        assert!(same_as_the_crate(&plane, "a plane on the lattice") > 500);
        let minus_nought = apron(|x, _, _| if x == 16.0 { -0.0 } else { x - 16.0 });
        same_as_the_crate(&minus_nought, "a plane of minus nought");
        // Against every face of the apron, the first cells and the last.
        let corner = apron(|x, y, z| (x - 0.5).min(y - 0.5).min(z - 0.5).min(32.5 - x));
        assert!(same_as_the_crate(&corner, "a corner against the apron's faces") > 500);
        let thin = apron(|x, y, _| ((x - 20.0).abs() - 0.4).max(y - 30.0));
        same_as_the_crate(&thin, "a sheet thinner than a cell");
    }

    /// The row of bits is `<` on every sample, whatever the samples: noughts
    /// of both signs, the smallest numbers there are, and things that are not
    /// numbers.
    #[test]
    fn a_row_of_bits_is_less_than_nought_sample_by_sample() {
        let odd = [0.0f32, -0.0, f32::MIN_POSITIVE, -f32::MIN_POSITIVE, f32::NAN, -f32::NAN];
        let mut random = Noise::seeded(7);
        for _ in 0..500 {
            let line: [f32; DIM] = std::array::from_fn(|_| match random.below(4) {
                0 => odd[random.below(odd.len())],
                1 => 3.0,
                2 => -3.0,
                _ => random.below(2001) as f32 / 1000.0 - 1.0,
            });
            let expected = line
                .iter()
                .enumerate()
                .fold(0 as Row, |bits, (x, value)| bits | (Row::from(*value < 0.0) << x));
            assert_eq!(negatives(&line), expected, "{line:?}");
        }
    }

    /// The lines of voxels a mesh reads are the corners of the cells it has a
    /// vertex in, over the lines asked for, and none past them.
    #[test]
    fn the_voxels_a_mesh_reads_are_the_corners_of_its_cells() {
        let mut random = Noise::seeded(238);
        for round in 0..60 {
            // Rough enough to be crossed anywhere, on the seams too.
            let rough = apron(|_, _, _| random.below(2001) as f32 / 1000.0 - 0.02 * round as f32);
            let mut nets = NetsBuffer::default();
            surface_nets(&rough, &mut nets);
            let mut read = [0u32; BRICK_DIM * BRICK_DIM];
            for cell in &nets.surface_points {
                for corner in 0..8 {
                    let at = [0, 1, 2].map(|axis| cell[axis] + (corner >> axis & 1));
                    // The brick's own voxels are 1 to 32 of its apron.
                    if at.iter().all(|at| (1..=BRICK_DIM as u32).contains(at)) {
                        let [x, y, z] = at.map(|at| at as usize - 1);
                        read[y + z * BRICK_DIM] |= 1 << x;
                    }
                }
            }
            let (lo, hi) = ([random.below(16), random.below(16)], [31, 16 + random.below(16)]);
            let found = lines_read(&rough, lo, hi);
            for (line, (found, read)) in found.iter().zip(&read).enumerate() {
                let (y, z) = (line % BRICK_DIM, line / BRICK_DIM);
                let asked = (lo[0]..=hi[0]).contains(&y) && (lo[1]..=hi[1]).contains(&z);
                assert_eq!(*found, if asked { *read } else { 0 }, "round {round}, {y} {z}");
            }
        }
    }

    /// The triangles of a buffer, each as the cells of its corners and
    /// their positions' bits, in the order the mesher winds them.
    fn triangles_of(out: &NetsBuffer) -> Vec<[([u32; 3], [u32; 3]); 3]> {
        out.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|triangle| {
                triangle.map(|index| {
                    let index = index as usize;
                    (out.surface_points[index], out.positions[index].map(f32::to_bits))
                })
            })
            .collect()
    }

    /// Part of an apron meshes as the whole does there: every triangle the
    /// part makes is one the whole makes, to the bit and wound the same,
    /// and every triangle the whole makes whose quad's vertex is in the
    /// part, a cell or more above its low corner, the part makes. Issue
    /// 240's catch preview meshes only what is under the brush.
    #[test]
    fn part_of_an_apron_meshes_as_the_whole_does_there() {
        let mut noise = crate::testing::Noise::seeded(248);
        let ball = apron(|x, y, z| {
            ((x - 16.3).powi(2) + (y - 15.1).powi(2) + (z - 17.7).powi(2)).sqrt() - 11.4
        });
        let rough = apron(|x, y, z| (x * 0.9 + y * 0.4).sin() * 3.0 + (z * 0.7).cos() * 2.0 - 0.3);
        for sdf in [&ball, &rough] {
            let mut whole = NetsBuffer::default();
            surface_nets(sdf, &mut whole);
            let all = triangles_of(&whole);
            let known: std::collections::HashSet<_> = all.iter().copied().collect();
            let mut part = NetsBuffer::default();
            for _ in 0..40 {
                let low: [usize; 3] = std::array::from_fn(|_| noise.below(CELLS));
                let high: [usize; 3] =
                    std::array::from_fn(|axis| low[axis] + noise.below(CELLS - low[axis]));
                surface_nets_within(sdf, low, high, &mut part);
                let some = triangles_of(&part);
                for triangle in &some {
                    assert!(known.contains(triangle), "{low:?} to {high:?}: {triangle:?}");
                }
                // The quad's own vertex is the one all four of its cells
                // are at or below: the highest of its corners' cells.
                let inside = |triangle: &[([u32; 3], [u32; 3]); 3]| {
                    let top: [u32; 3] = std::array::from_fn(|axis| {
                        triangle.iter().map(|(cell, _)| cell[axis]).max().unwrap_or(0)
                    });
                    (0..3).all(|axis| {
                        let above = low[axis] as u32 + u32::from(low[axis] > 0);
                        top[axis] >= above && top[axis] <= high[axis] as u32
                    })
                };
                let wanted = all.iter().filter(|triangle| inside(triangle)).count();
                assert_eq!(some.len(), wanted, "{low:?} to {high:?}");
            }
        }
    }

    #[test]
    fn an_apron_of_one_sign_has_no_mesh() {
        for value in [3.0f32, -3.0, 0.0] {
            let flat = apron(|_, _, _| value);
            assert_eq!(same_as_the_crate(&flat, "one value throughout"), 0);
        }
        // And a buffer that held a mesh is empty after one.
        let mut buffer = NetsBuffer::default();
        surface_nets(&apron(|x, _, _| x - 16.5), &mut buffer);
        assert!(!buffer.indices.is_empty());
        surface_nets(&apron(|_, _, _| 3.0), &mut buffer);
        assert!(buffer.indices.is_empty() && buffer.positions.is_empty());
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// Noise, which is every case at once: cells with one corner in,
        /// with seven, surfaces through every face of the apron.
        #[test]
        fn noise_meshes_as_the_crate_meshes_it(seed in any::<u64>(), rough in 0.0f32..1.0) {
            let mut random = Noise::seeded(seed);
            let mut samples = vec![0.0f32; APRON_VOXELS];
            for (index, sample) in samples.iter_mut().enumerate() {
                let x = (index % DIM) as f32;
                let noise = (random.below(2001) as f32 / 1000.0 - 1.0) * 6.0 * rough;
                *sample = (x - 16.5 + noise).clamp(-3.0, 3.0);
            }
            let samples: Box<[f32; APRON_VOXELS]> =
                samples.into_boxed_slice().try_into().expect("an apron's worth");
            same_as_the_crate(&samples, "noise");
        }

        /// A tilted plane at any angle and offset: the smooth surfaces a
        /// sculpt is mostly made of.
        #[test]
        fn a_plane_at_any_angle_meshes_as_the_crate_meshes_it(
            nx in -1.0f32..1.0, ny in -1.0f32..1.0, nz in -1.0f32..1.0, offset in 0.0f32..33.0,
        ) {
            prop_assume!(nx.abs() + ny.abs() + nz.abs() > 0.1);
            let length = (nx * nx + ny * ny + nz * nz).sqrt();
            let plane = apron(|x, y, z| {
                ((x - 16.5) * nx + (y - 16.5) * ny + (z - 16.5) * nz) / length + offset - 16.5
            });
            same_as_the_crate(&plane, "a plane");
        }
    }
}
