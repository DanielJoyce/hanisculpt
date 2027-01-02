// SPDX-License-Identifier: AGPL-3.0-only

//! Smooth: a blur, as a painting program's is one (issue 938).
//!
//! *"Smooth just needs to smooth. Adapt ideas from how it works in 2D
//! painting tools (more like a blur?)."* A stamp of Smooth blurs the field
//! under it and moves each voxel a share of the way to what the blur says.
//! How wide the blur is goes with the brush's size and with nothing else
//! ([`WIDTH`]), so a large brush takes away larger forms than a small one.
//! The share is the falloff times the strength times the pressure, less the
//! mask, so those say how much and never how far. One blur and one write a
//! stamp, and nothing of it is kept for the next.
//!
//! **The blur is of cells, not of voxels**, so that what it costs does not
//! grow with how wide it is: the field's mean over cells half the blur's
//! width across, a Gaussian over those along each axis in turn
//! (`brush/blur/cells.rs`), and a quadratic B-spline read between them, whose slope has
//! no steps in it for the light to find.
//!
//! **The blur is scaled back to a distance.** The field holds a distance
//! only within three voxels of the surface and one value beyond, so its blur
//! is far shallower than a distance is. By how much is the same for every
//! stretch of surface that is flat at the blur's width, so two numbers a
//! brush size put it right ([`flat`]): what the blur makes of a flat face is
//! that face again, which is why a flat face stays where it is.
//!
//! A brush of several actions that smooths goes by it in its stamp
//! (`brush/compound.rs`), a layer after it is laid (`brush/compound/layer.rs`),
//! and Smooth all over a piece of the body at a time (`brush/press.rs`).

mod cells;

use glam::IVec3;

use crate::brick::{INSIDE, NARROW_BAND, OUTSIDE};
use crate::volume::Volume;
use cells::Plan;
pub(crate) use cells::{BlurScratch, Over, UNLAID};

/// How wide the blur is: its Gaussian's width over the brush's radius.
pub(crate) const WIDTH: f32 = 0.25;

/// The blurred field round a stamp, in voxels from the surface.
pub(crate) struct Blur<'a> {
    cells: &'a [f32],
    dims: IVec3,
    base: IVec3,
    step: i32,
    /// How much of the cell before a voxel's own, of its own and of the one
    /// after it, for each place in a cell.
    shares: [Vec<f32>; 3],
}

/// What a blur is of.
#[derive(Clone, Copy)]
pub(crate) enum Of<'a> {
    /// The field as it is.
    Now,
    /// The field as it was before the open stroke.
    Before,
    /// The field with this laid over it.
    Under(Over<'a>),
}

/// Blur the field of `volume` for the voxels from `lo` to `hi`, for a brush
/// `radius` voxels in radius, on cells laid from `anchor`: from the stamp, so
/// that nothing of the grid is left in the surface by a stroke, or from the
/// lattice, for blurs that are to agree where they meet.
pub(crate) fn blurred<'s>(
    volume: &Volume,
    of: Of<'_>,
    anchor: IVec3,
    (lo, hi): (IVec3, IVec3),
    radius: f32,
    scratch: &'s mut BlurScratch,
) -> Blur<'s> {
    let plan = Plan::new(anchor, lo, hi, radius * WIDTH);
    let (before, over) = match of {
        Of::Now => (false, None),
        Of::Before => (true, None),
        Of::Under(over) => (false, Some(over)),
    };
    plan.blur(volume, before, over, scratch);
    let shares = shares(plan.step);
    let [slope, bend] = flat(&plan, &shares);
    for cell in &mut scratch.blurred {
        *cell *= slope + bend * (*cell * *cell);
    }
    Blur { cells: &scratch.blurred, dims: plan.dims, base: plan.base, step: plan.step, shares }
}

/// How far from a voxel a change to it shows in the blur of a brush `radius`
/// voxels in radius, in voxels.
pub(super) fn shows(radius: f32) -> i32 {
    let plan = Plan::new(IVec3::ZERO, IVec3::ZERO, IVec3::ZERO, radius * WIDTH);
    (plan.reach + 2) * plan.step - 1
}

/// The quadratic B-spline's three weights, for each place in a cell.
fn shares(step: i32) -> [Vec<f32>; 3] {
    let places = || (0..step).map(|at| (at as f32 + 0.5) / step as f32 - 0.5);
    [
        places().map(|t| 0.5 * (0.5 - t) * (0.5 - t)).collect(),
        places().map(|t| 0.75 - t * t).collect(),
        places().map(|t| 0.5 * (0.5 + t) * (0.5 + t)).collect(),
    ]
}

/// What puts the blur of a flat face back to a distance: a cell holding `b`
/// is to hold `b * (slope + bend * b * b)`. Worked out from the blur of a
/// flat face along one axis, averaged over where in a cell the face is, to
/// come right one voxel from the face and at the end of the band.
fn flat(plan: &Plan, shares: &[Vec<f32>; 3]) -> [f32; 2] {
    let (step, reach) = (plan.step, plan.reach);
    // The blurs, and their cubes, one voxel out and three.
    let mut sums = [[0.0_f32; 2]; 2];
    for face in 0..step {
        let cell = |at: i32| -> f32 {
            let mut total = 0.0;
            for (k, weight) in plan.kernel.iter().enumerate() {
                let first = (at + k as i32 - reach) * step;
                let mean: f32 =
                    (first..first + step).map(|x| ((x - face) as f32).clamp(INSIDE, OUTSIDE)).sum();
                total += weight * mean / step as f32;
            }
            total
        };
        for (sum, out) in sums.iter_mut().zip([1, NARROW_BAND as i32]) {
            let (at, place) = ((face + out).div_euclid(step), (face + out).rem_euclid(step));
            for (k, share) in shares.iter().enumerate() {
                let held = cell(at + k as i32 - 1);
                sum[0] += share[place as usize] * held / step as f32;
                sum[1] += share[place as usize] * held * held * held / step as f32;
            }
        }
    }
    let [[near, near_cubed], [far, far_cubed]] = sums;
    let of = near * far_cubed - far * near_cubed;
    [(far_cubed - NARROW_BAND * near_cubed) / of, (NARROW_BAND * near - far) / of]
}

/// `held`, a `share` of the way to `blurred`. Both are in voxels from the
/// surface, and the share is above nought and no more than one.
#[inline(always)]
pub(super) fn toward(held: f32, blurred: f32, share: f32) -> f32 {
    held + (blurred - held) * share
}

impl Blur<'_> {
    /// The cells along X under the run of voxels that begins at `first`,
    /// with the nine rows round it made one: the cell the first of them is,
    /// and where in it the run begins.
    #[inline(always)]
    fn rows(&self, first: IVec3) -> (usize, usize, [(usize, f32); 9]) {
        let local = first - self.base;
        let (cell, place) = (local / self.step, local % self.step);
        let (row, plane) = (self.dims.x as usize, (self.dims.x * self.dims.y) as usize);
        let corner = (cell.y as usize - 1) * row + (cell.z as usize - 1) * plane;
        let (y, z) = (place.y as usize, place.z as usize);
        let rows = std::array::from_fn(|at| {
            let (j, k) = (at % 3, at / 3);
            (corner + j * row + k * plane, self.shares[j][y] * self.shares[k][z])
        });
        (cell.x as usize, place.x as usize, rows)
    }

    /// The blur at one voxel. The same sums as [`Self::run`]'s, in its order.
    #[inline]
    pub(super) fn at(&self, voxel: IVec3) -> f32 {
        let (cell, place, rows) = self.rows(voxel);
        let column = |at: usize| {
            let mut total = 0.0;
            for (row, weight) in rows {
                total += self.cells[row + at] * weight;
            }
            total
        };
        column(cell - 1) * self.shares[0][place]
            + column(cell) * self.shares[1][place]
            + column(cell + 1) * self.shares[2][place]
    }

    /// The blur at every voxel along X from `first`, into `out`.
    #[cfg(target_arch = "x86_64")]
    #[inline]
    pub(super) fn run(&self, first: IVec3, out: &mut [f32]) {
        const MOST: usize = crate::brick::BRICK_DIM / 2 + 3;
        debug_assert!(out.len() <= crate::brick::BRICK_DIM && self.step >= 2);
        let (cell, place, rows) = self.rows(first);
        let step = self.step as usize;
        let count = (place + out.len()).div_ceil(step) + 2;
        let mut columns = [0.0_f32; MOST];
        let columns = &mut columns[..count];
        for (row, weight) in rows {
            let from = row + cell - 1;
            for (total, &held) in columns.iter_mut().zip(&self.cells[from..from + count]) {
                *total += held * weight;
            }
        }
        let [before, own, after] = &self.shares;
        let mut done = 0;
        let mut from = place;
        for three in columns.windows(3) {
            let to = step.min(from + out.len() - done);
            let part = &mut out[done..done + to - from];
            let shares = before[from..to].iter().zip(&own[from..to]).zip(&after[from..to]);
            for (out, ((before, own), after)) in part.iter_mut().zip(shares) {
                *out = three[0] * before + three[1] * own + three[2] * after;
            }
            done += to - from;
            from = 0;
        }
    }

    /// Whether the blur is at or past `end`, an end of the band, at every
    /// voxel from `lo` to `hi`: what is there now and holds that end keeps
    /// it. No value read between cells is past the cells it is read from.
    pub(super) fn past(&self, end: f32, lo: IVec3, hi: IVec3) -> bool {
        let from = (lo - self.base) / self.step - IVec3::ONE;
        let to = (hi - self.base) / self.step + IVec3::ONE;
        let row = self.dims.x;
        (from.z..=to.z).all(|z| {
            (from.y..=to.y).all(|y| {
                let line = (y * row + z * row * self.dims.y) as usize;
                self.cells[line + from.x as usize..=line + to.x as usize]
                    .iter()
                    .all(|&cell| if end < 0.0 { cell <= end } else { cell >= end })
            })
        })
    }
}
