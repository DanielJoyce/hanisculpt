// SPDX-License-Identifier: AGPL-3.0-only

//! The cells a blur of the field is made of: a grid as coarse as the blur is
//! wide, the field's mean in each cell, and a Gaussian over them.

use std::sync::atomic::{AtomicU32, Ordering};

use glam::IVec3;
use rayon::prelude::*;

use crate::brick::{BRICK_DIM, Brick, BrickCoord, OUTSIDE, brick_index};
use crate::volume::Volume;

/// The width of the Gaussian in cells, near enough: the cell is the width
/// over this, rounded, and never under two voxels. Two cells keeps the blur
/// round (a Gaussian one cell wide on a cubic grid is not) and the reads
/// between the cells smooth.
const CELLS_ACROSS: f32 = 2.0;

/// How many widths of the Gaussian its kernel runs to each side.
const KERNEL_WIDTHS: f32 = 1.5;

/// Cells in a grid below which its passes stay on one core: handing out a
/// grid of a stamp's size across the cores cost more than it saved (measured),
/// since each pass across the cores waits for its slowest. A piece of a body
/// smoothed all over is larger, and goes across them.
const PARALLEL_CELLS: usize = 1 << 17;

/// Voxels read from the field for the cells' means, past which the reading is
/// shared out across the cores, in one pass.
const PARALLEL_READS: usize = 1 << 20;

/// What a blur reads in place of the field, where it is laid over it: for a
/// brick, the bits of an `f32` a voxel in the brick's own order, and
/// [`UNLAID`] for a voxel the field is to be read at. A brick it gives nothing
/// for is the field's.
pub(crate) type Over<'a> = &'a (dyn Fn(BrickCoord) -> Option<&'a [AtomicU32]> + Sync);

/// The bits that stand for no value in what an [`Over`] gives. Not a
/// number: no field holds it.
pub(crate) const UNLAID: u32 = u32::MAX;

/// Working memory for a blur, kept across a stroke so that a stamp does not
/// allocate.
#[derive(Debug, Default)]
pub(crate) struct BlurScratch {
    /// The mean of the field over each cell.
    means: Vec<f32>,
    /// Their blur.
    pub(super) blurred: Vec<f32>,
    /// What a pass along one axis is made in.
    spare: Vec<f32>,
}

/// The grid and the kernel of a blur, worked out before any of it is read.
#[derive(Debug)]
pub(super) struct Plan {
    pub step: i32,
    every: i32,
    pub kernel: Vec<f32>,
    pub reach: i32,
    pub dims: IVec3,
    pub base: IVec3,
    count: usize,
}

impl Plan {
    /// A blur `width` voxels wide for the voxels from `lo` to `hi`, on cells
    /// laid from `anchor`.
    pub fn new(anchor: IVec3, lo: IVec3, hi: IVec3, width: f32) -> Plan {
        // Never a cell of one voxel: a grid as fine as the field is forty
        // times the stamp it serves.
        let step = ((width / CELLS_ACROSS).round() as i32).max(2);
        // Every row of a cell's voxels is read for a small cell, and for a
        // large one the middle one of every three along Y and Z: see
        // [`gather`].
        let (step, every) = if step < 5 { (step.min(3), 1) } else { ((step + 1) / 3 * 3, 3) };
        let kernel = gaussian(width / step as f32);
        let reach = (kernel.len() / 2) as i32;
        let cell_of = |voxel: IVec3| (voxel - anchor).div_euclid(IVec3::splat(step));
        // One more cell each side, for the reads between cells.
        let margin = IVec3::splat(1 + reach);
        let low = cell_of(lo) - margin;
        let dims = cell_of(hi) + margin - low + IVec3::ONE;
        let count = (dims.x * dims.y * dims.z) as usize;
        Plan { step, every, kernel, reach, dims, base: anchor + low * step, count }
    }

    /// The blur of the field of `volume`, as it is or as it was `before` the
    /// open stroke, with `over` laid over it. Left in `scratch.blurred`.
    pub fn blur(
        &self,
        volume: &Volume,
        before: bool,
        over: Option<Over<'_>>,
        scratch: &mut BlurScratch,
    ) {
        let BlurScratch { means, blurred, spare } = scratch;
        means.clear();
        means.resize(self.count, 0.0);
        gather(volume, self, before, over, means);
        let parallel = self.count >= PARALLEL_CELLS;
        passes(means, blurred, self.dims, &self.kernel, spare, self.reach, parallel);
    }
}

/// A Gaussian `width` cells wide, to [`KERNEL_WIDTHS`] widths each side,
/// its weights adding to one.
fn gaussian(width: f32) -> Vec<f32> {
    let half = (KERNEL_WIDTHS * width).ceil().max(1.0) as i32;
    let mut weights: Vec<f32> =
        (-half..=half).map(|k| (-(k * k) as f32 / (2.0 * width * width)).exp()).collect();
    let total: f32 = weights.iter().sum();
    for weight in &mut weights {
        *weight /= total;
    }
    weights
}

/// The part of a brick a slab of a copy's cells reads, and the cells it
/// falls in.
struct Span {
    /// The copy's first voxel, its cells' width, and every which row is
    /// read.
    base: IVec3,
    step: i32,
    every: i32,
    /// How many cells the copy is across.
    across: i32,
    /// The brick's first voxel, and the voxels of it that are read.
    origin: IVec3,
    from: IVec3,
    to: IVec3,
    cells_y: (i32, i32),
    cells_x: (i32, i32),
}

/// A brick's voxels a row at a time, into the cells the rows fall in. The
/// rows of each cell's voxels are added together first, a whole row at a
/// time, and only then each cell's part of the row: adds that do not wait
/// on each other, which a row is the right length for. `add` adds the row
/// that starts at an index of the brick to the totals.
#[inline(always)]
fn rows_into(span: &Span, slab: &mut [f32], add: impl Fn(usize, &mut [f32; BRICK_DIM])) {
    let Span { base, step, every, across, origin, from, to, cells_y, cells_x } = *span;
    let (x0, x1) = ((from.x - origin.x) as usize, (to.x - origin.x) as usize);
    for cy in cells_y.0..=cells_y.1 {
        let y0 = (base.y + cy * step).max(from.y);
        let y1 = (base.y + cy * step + step - 1).min(to.y);
        let mut rows = [0.0_f32; BRICK_DIM];
        let z_first = from.z + (base.z + every / 2 - from.z).rem_euclid(every);
        let y_first = y0 + (base.y + every / 2 - y0).rem_euclid(every);
        for z in (z_first..=to.z).step_by(every as usize) {
            for y in (y_first..=y1).step_by(every as usize) {
                let start = brick_index(0, (y - origin.y) as usize, (z - origin.z) as usize);
                add(start, &mut rows);
            }
        }
        let line = (cy * across) as usize;
        for cx in cells_x.0..=cells_x.1 {
            let lo = ((base.x + cx * step - origin.x).max(0) as usize).max(x0);
            let hi = ((base.x + cx * step + step - 1 - origin.x) as usize).min(x1);
            let sum: f32 = rows[lo..=hi].iter().sum();
            slab[line + cx as usize] += sum;
        }
    }
}

/// The mean of the field over each cell of the grid: cell `(i, j, k)` holds
/// the voxels from `base + (i, j, k) * step` for `step` each way, every
/// voxel along X and every `every`th row along Y and Z.
///
/// The rows read are the middle ones of every `every`, so that their mean is
/// of the cell's own middle: read from its first row they were half a voxel
/// off it, and a large brush took a flat face along with it, 0.25 mm a touch
/// at full strength (measured). Not fewer rows than these: the band is six
/// voxels deep, and reads further apart miss it crossing between them.
///
/// A brick at a time, so that the brick map is asked once a brick and not
/// once a voxel, and a brick that holds one value is not read at all. A
/// slab of cells at a time, across the cores when there are enough: the
/// slabs hold disjoint voxels.
fn gather(volume: &Volume, plan: &Plan, before: bool, over: Option<Over<'_>>, sums: &mut [f32]) {
    let Plan { base, step, every, dims, .. } = *plan;
    let plane = (dims.x * dims.y) as usize;
    let dim = BRICK_DIM as i32;
    let brick_at = |coord: BrickCoord| -> Option<&Brick> {
        if before { volume.brick_before_stroke(coord) } else { volume.brick(coord) }
    };
    // The cells along an axis a run of voxels from `lo` to `hi` falls in.
    let cells =
        |lo: i32, hi: i32, from: i32| ((lo - from).div_euclid(step), (hi - from).div_euclid(step));
    let across = step / every;
    let inverse = 1.0 / (step * across * across) as f32;
    // How many of the rows from `lo` to `hi` are read, counting from `from`.
    let read = |lo: i32, hi: i32, from: i32| -> i32 {
        if hi < lo {
            return 0;
        }
        let first = lo + (from + every / 2 - lo).rem_euclid(every);
        if first > hi { 0 } else { (hi - first) / every + 1 }
    };
    let box_lo = base;
    let box_hi = base + dims * step - IVec3::ONE;

    let fill = |(cz, slab): (usize, &mut [f32])| {
        let z_lo = base.z + cz as i32 * step;
        let lo = IVec3::new(box_lo.x, box_lo.y, z_lo);
        let hi = IVec3::new(box_hi.x, box_hi.y, z_lo + step - 1);
        let b_lo = BrickCoord::containing(lo).0;
        let b_hi = BrickCoord::containing(hi).0;
        for bz in b_lo.z..=b_hi.z {
            for by in b_lo.y..=b_hi.y {
                for bx in b_lo.x..=b_hi.x {
                    let coord = BrickCoord::new(bx, by, bz);
                    let origin = coord.origin();
                    let from = origin.max(lo);
                    let to = (origin + IVec3::splat(dim - 1)).min(hi);
                    if from.cmpgt(to).any() {
                        continue;
                    }
                    let (cy_lo, cy_hi) = cells(from.y, to.y, base.y);
                    let (cx_lo, cx_hi) = cells(from.x, to.x, base.x);
                    let span = Span {
                        base,
                        step,
                        every,
                        across: dims.x,
                        origin,
                        from,
                        to,
                        cells_y: (cy_lo, cy_hi),
                        cells_x: (cx_lo, cx_hi),
                    };
                    match (brick_at(coord), over.and_then(|over| over(coord))) {
                        (Some(Brick::Dense(data)), None) => {
                            rows_into(&span, slab, |start, rows| {
                                let line = &data[start..start + BRICK_DIM];
                                for (total, &value) in rows.iter_mut().zip(line) {
                                    *total += value;
                                }
                            });
                        }
                        // Something laid over the brick: each voxel is
                        // what is laid over it, or the field where nothing
                        // is.
                        (held, Some(laid)) => {
                            let (data, all) = match held {
                                Some(Brick::Dense(data)) => (Some(data), 0.0),
                                Some(Brick::Uniform(value)) => (None, *value),
                                None => (None, OUTSIDE),
                            };
                            rows_into(&span, slab, |start, rows| {
                                for (x, total) in rows.iter_mut().enumerate() {
                                    let bits = laid[start + x].load(Ordering::Relaxed);
                                    *total += if bits != UNLAID {
                                        f32::from_bits(bits)
                                    } else {
                                        data.map_or(all, |data| data[start + x])
                                    };
                                }
                            });
                        }
                        (held, None) => {
                            let value = match held {
                                Some(Brick::Uniform(value)) => *value,
                                _ => OUTSIDE,
                            };
                            // Each cell the brick overlaps, by how many of its
                            // voxels the overlap holds.
                            let z_count = read(from.z, to.z, base.z) as f32;
                            for cy in cy_lo..=cy_hi {
                                let y0 = (base.y + cy * step).max(from.y);
                                let y1 = (base.y + cy * step + step - 1).min(to.y);
                                let yz_count = read(y0, y1, base.y) as f32 * z_count;
                                for cx in cx_lo..=cx_hi {
                                    let x0 = (base.x + cx * step).max(from.x);
                                    let x1 = (base.x + cx * step + step - 1).min(to.x);
                                    slab[(cx + cy * dims.x) as usize] +=
                                        value * (x1 - x0 + 1) as f32 * yz_count;
                                }
                            }
                        }
                    }
                }
            }
        }
        for sum in slab.iter_mut() {
            *sum *= inverse;
        }
    };
    // One pass across the cores, when there is enough to read.
    let reads = sums.len() * step as usize * (across * across) as usize;
    if plan.count >= PARALLEL_CELLS || reads >= PARALLEL_READS {
        sums.par_chunks_mut(plane).enumerate().for_each(fill);
    } else {
        sums.chunks_mut(plane).enumerate().for_each(fill);
    }
}

/// Blur a grid of `dims` cells by `kernel` along each axis in turn, from
/// `input` into `output`, for the cells `keep` or more from every face of
/// the grid: those are all that are read of it, and `keep` is at least the
/// kernel's half width, so no read of theirs falls off the grid. The cells
/// nearer a face are left as nought. `spare` is working memory, and the two
/// are swapped: what was `spare` holds the blur.
///
/// Each pass makes only what the next reads: along X every row, for the
/// cells kept along X; along Y the rows kept, of every plane; along Z the
/// planes kept. That is about half the work of blurring the whole grid
/// three times over. A row along X that holds one value, as most do away
/// from the surface, is the same sum for every cell of it, and is worked
/// out once. Each cell is the same sum, in the same order, as the plain
/// blur makes of it (`the_blur_is_the_plain_blur`).
fn passes(
    input: &[f32],
    output: &mut Vec<f32>,
    dims: IVec3,
    kernel: &[f32],
    spare: &mut Vec<f32>,
    keep: i32,
    parallel: bool,
) {
    let count = (dims.x * dims.y * dims.z) as usize;
    spare.clear();
    spare.resize(count, 0.0);
    output.clear();
    output.resize(count, 0.0);
    let half = kernel.len() / 2;
    debug_assert!(keep as usize >= half && dims.min_element() > 2 * keep);
    let row = dims.x as usize;
    let plane = (dims.x * dims.y) as usize;
    let keep = keep as usize;
    let (x_lo, x_hi) = (keep, dims.x as usize - keep);
    let (y_lo, y_hi) = (keep, dims.y as usize - keep);
    let (z_lo, z_hi) = (keep, dims.z as usize - keep);
    let input = &input[..count];

    // Along X, every row of every plane, into `spare`.
    let along_x = |(z, out): (usize, &mut [f32])| {
        for y in 0..dims.y as usize {
            let from = z * plane + y * row;
            let source = &input[from..from + row];
            let line = &mut out[y * row..(y + 1) * row];
            let read = &source[x_lo - half..x_hi + half];
            let first = read[0];
            if read.iter().all(|&value| value == first) {
                let mut total = 0.0;
                for &weight in kernel {
                    total += weight * first;
                }
                line[x_lo..x_hi].fill(total);
            } else {
                for (k, &weight) in kernel.iter().enumerate() {
                    let shifted = &source[x_lo + k - half..x_hi + k - half];
                    for (cell, &value) in line[x_lo..x_hi].iter_mut().zip(shifted) {
                        *cell += weight * value;
                    }
                }
            }
        }
    };
    // Along Y, the rows kept of every plane, into `output`.
    let along_y = |source: &[f32], z: usize, out: &mut [f32]| {
        let source = &source[z * plane..(z + 1) * plane];
        for y in y_lo..y_hi {
            let line = &mut out[y * row + x_lo..y * row + x_hi];
            for (k, &weight) in kernel.iter().enumerate() {
                let from = (y + k - half) * row;
                let shifted = &source[from + x_lo..from + x_hi];
                for (cell, &value) in line.iter_mut().zip(shifted) {
                    *cell += weight * value;
                }
            }
        }
    };
    // Along Z, the planes kept, into `spare`.
    let along_z = |source: &[f32], z: usize, out: &mut [f32]| {
        let z = z + z_lo;
        for y in y_lo..y_hi {
            let line = &mut out[y * row + x_lo..y * row + x_hi];
            for (k, &weight) in kernel.iter().enumerate() {
                let from = (z + k - half) * plane + y * row;
                let shifted = &source[from + x_lo..from + x_hi];
                for (cell, &value) in line.iter_mut().zip(shifted) {
                    *cell += weight * value;
                }
            }
        }
    };

    let spare_planes = &mut spare[..count];
    if parallel {
        spare_planes.par_chunks_mut(plane).enumerate().for_each(along_x);
    } else {
        spare_planes.chunks_mut(plane).enumerate().for_each(along_x);
    }
    let output_planes = &mut output[..count];
    if parallel {
        output_planes
            .par_chunks_mut(plane)
            .enumerate()
            .for_each(|(z, out)| along_y(&spare[..count], z, out));
    } else {
        output_planes
            .chunks_mut(plane)
            .enumerate()
            .for_each(|(z, out)| along_y(&spare[..count], z, out));
    }
    // `spare` again, which the pass along Y is done reading: only its
    // planes kept are written, so the others are set to nought first.
    spare[..z_lo * plane].fill(0.0);
    spare[z_hi * plane..count].fill(0.0);
    let kept = &mut spare[z_lo * plane..z_hi * plane];
    kept.fill(0.0);
    if parallel {
        kept.par_chunks_mut(plane)
            .enumerate()
            .for_each(|(z, out)| along_z(&output[..count], z, out));
    } else {
        kept.chunks_mut(plane).enumerate().for_each(|(z, out)| along_z(&output[..count], z, out));
    }
    std::mem::swap(output, spare);
}
