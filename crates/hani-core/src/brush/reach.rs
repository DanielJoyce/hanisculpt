// SPDX-License-Identifier: AGPL-3.0-only

//! How far a smooth reaches: what lets a big brush take away a big form.
//!
//! # Why the six neighbours were not enough
//!
//! The Smooth brush blends a voxel toward the mean of its six neighbours.
//! That is one step of diffusion, and diffusion spreads as the square root
//! of the steps: a form `L` voxels across needs on the order of `L²` steps
//! to go, whatever the brush's size. Measured with `examples/smooth_reach.rs`
//! (a ball with a half ball on it, a stroke across it with a brush three
//! times the bump's width): at full strength a bump 5 voxels across took 3
//! passes to halve, one of 10 took 12, one of 20 took 47. A voxel of 0.1 mm
//! makes every form two and a half times the voxels it is at 0.25 mm, so the
//! finer the model the less the same brush seemed to do.
//!
//! # What reaches further
//!
//! Each stamp of Smooth still blends toward the mean of the six neighbours,
//! and in the same write it now also moves the surface toward a smoothed copy
//! of itself, the copy smoothed over a distance that grows with the brush:
//! [`REACH`] times the strength times the pressure times the radius. A small
//! or a gentle brush, whose reach is under [`LEAST_REACH`], is the brush it
//! was to the bit; a big strong one takes away forms a third of its width in
//! a pass or two.
//!
//! The copy is worked out on a coarser grid than the field, cells some
//! voxels across ([`smoothed`]), so that its cost does not grow with the
//! cube of the reach. Each cell is the mean of every voxel in it, so nothing
//! narrower than a cell is lost between them. The coarse copy is blurred by a
//! Gaussian, `G`, and that blurred again, `G G`.
//!
//! # Why twice
//!
//! A blur rounds everything, a ball as well as a bump on it: a Gaussian of
//! width `σ` moves a sphere of radius `R` in by about `σ² / R`, which is
//! where the shrinking of a smoothed ball comes from. The surface is moved
//! not to where the blur puts it, `d₁`, but to `2 d₁ - d₂`, where `d₂` is
//! where the blur blurred again puts it. For small changes that is the
//! filter `1 - (1 - G)²`, what the blur takes away taken away again from
//! what it takes away: its response at every frequency is between nought and
//! one, so it amplifies nothing ([`crate::brush`]'s rule against gain above
//! one), and the `σ²` term, the rounding of a large form, cancels, because
//! blurring twice rounds by `2 σ² / R`. What is left of the shrinking goes as
//! the fourth power of the reach. Measured: the table in
//! `docs/PERFORMANCE.md`.
//!
//! That arithmetic holds while a form is large beside the blur. A knob on a
//! neck is not, and there `2 d₁ - d₂` came out the other way and raised the
//! knob, so the move is held between nothing and `d₁` ([`Smoothed::shift`]).
//!
//! # How the field moves toward it
//!
//! The field holds distances for three voxels and is clamped past them, so a
//! blurred field has a gradient well under one: written back as it is, it
//! would leave the surface in the right place and a band that no longer
//! holds distances. So the blurred copies are read only at the surface. For
//! each voxel, the point of the surface below it is the voxel moved along
//! the field's normal by its own distance, and there each blur's value over
//! its gradient is how far the blurred surface lies from the one there now.
//! Every voxel along one normal moves by the same amount, as an inflate
//! moves them, and the band stays a distance field.
//!
//! The move is at most what a stamp may move the surface
//! ([`super::MAX_STAMP_VOXELS`], less for a small brush), weighted by the
//! same weight the blend has: falloff, strength, pressure, pattern, tip and
//! mask.
//!
//! # What reads what
//!
//! The copy is made from the field before the stamp, and the normal and the
//! six neighbours are read from the stamp's own snapshot, which is the field
//! before the stamp too. A voxel holding an end of the band moves only where
//! one of its six neighbours holds something else: the claim the six
//! neighbour blend makes of the same voxels
//! ([`super::Brush::leaves_constant_alone`]), so the same voxels and bricks
//! are skipped, and for the same reason.

use glam::{IVec3, Vec3, Vec4};
use rayon::prelude::*;

use crate::brick::{BRICK_DIM, Brick, BrickCoord, INSIDE, NARROW_BAND, OUTSIDE, brick_index};
use crate::region::FieldRegion;
use crate::volume::Volume;

/// How far a stamp's smoothing reaches, as a share of the brush's radius at
/// full strength and full pressure: the width `σ` of the Gaussian, in voxels,
/// is this times the strength times the pressure times the radius.
pub const REACH: f32 = 0.5;

/// The least reach, in voxels, at which the wider smoothing is done at all.
/// Below it the six neighbours reach as far, and the stamp is the Smooth
/// stamp it always was, to the bit. Between this and twice it the wider
/// smoothing comes in by degrees, so that no strength is a step.
///
/// One and a half was tried first, and it took a bump a third of a small
/// brush's width away a pass sooner; but it put the wider smoothing under
/// the brush the application opens with (12 voxels at the default 0.4, a
/// reach of 2.4), and that stamp went from half a millisecond to several
/// (`examples/smooth_reach.rs cost`, `docs/PERFORMANCE.md`). At two and a
/// half that brush is the brush it was, and the reach is for the brushes
/// too big or too strong for the six neighbours.
pub const LEAST_REACH: f32 = 2.5;

/// The width of the Gaussian in cells of the coarse grid, near enough: the
/// cell is the reach over this, rounded, and never under two voxels. Two
/// cells keeps the blur round (a Gaussian one cell wide on a cubic grid is
/// not) and the reads between the cells smooth. One and a half was tried: a
/// third cheaper, and a ball smoothed at full strength by a brush of 30
/// voxels shrank 0.43 voxels against 0.07 at two (both measured before the
/// hold in [`Smoothed::shift`], `examples/smooth_reach.rs`).
const CELLS_ACROSS: f32 = 2.0;

/// How many widths of the Gaussian its kernel runs to each side. Two was
/// tried first; one and a half reads a quarter fewer cells along each axis
/// and left every row of the bump table at the passes it took
/// (`examples/smooth_reach.rs`).
const KERNEL_WIDTHS: f32 = 1.5;

/// A gradient of a blur below this is no surface: a region that holds one
/// end of the band all through, where the blur is flat and nothing is to
/// move. A blur's gradient at a surface is about `2.4 / σ`, so this is far
/// below any reach a brush can have.
const FLAT: f32 = 1.0e-3;

/// Cells in a grid below which its passes stay on one core: handing out a
/// grid of a stamp's size across the cores cost more than it saved on the
/// build machine, which is shared. Raised from 4,096 to 32,768 together
/// with the kernel's trim, and not measured on its own.
const PARALLEL_CELLS: usize = 1 << 15;

/// Working memory for the coarse copy, kept across a stroke so that a stamp
/// does not allocate.
#[derive(Debug, Default)]
pub(crate) struct ReachScratch {
    /// The mean of the field over each cell.
    means: Vec<f32>,
    /// The first blur.
    once: Vec<f32>,
    /// The second blur.
    twice: Vec<f32>,
    /// What a pass along one axis of each blur is made in.
    spare_once: Vec<f32>,
    spare_twice: Vec<f32>,
    /// The two blurs and their gradients, per cell, over the cells read.
    packed: Vec<Cell>,
}

/// One cell of the copy: `G φ` and the length of its gradient, then `G G φ`
/// and the length of its, in voxels.
///
/// A `Vec4`, so that the reads between cells are four lanes at once.
type Cell = Vec4;

/// The smoothed copies of the field over a box, on a grid of cells.
pub(crate) struct Smoothed<'a> {
    /// The voxel coordinate of the middle of cell `(0, 0, 0)`.
    origin: Vec3,
    /// What the two blurs are weighed by: see [`Smoothed::shift`].
    first_weight: f32,
    second_weight: f32,
    inverse_step: f32,
    dims: IVec3,
    cells: &'a [Cell],
}

impl Smoothed<'_> {
    /// A cell's values at a point given in voxels, read trilinearly between
    /// the cells and held to the grid at its rim.
    #[inline]
    fn at(&self, point: Vec3) -> Cell {
        let grid = ((point - self.origin) * self.inverse_step)
            .clamp(Vec3::ZERO, (self.dims - IVec3::ONE).as_vec3());
        let base = grid.floor().as_ivec3().min(self.dims - IVec3::splat(2)).max(IVec3::ZERO);
        let t = grid - base.as_vec3();
        let row = self.dims.x as usize;
        let plane = (self.dims.x * self.dims.y) as usize;
        let index = base.x as usize + base.y as usize * row + base.z as usize * plane;
        let c = |offset: usize| self.cells[index + offset];
        let x00 = c(0).lerp(c(1), t.x);
        let x10 = c(row).lerp(c(row + 1), t.x);
        let x01 = c(plane).lerp(c(plane + 1), t.x);
        let x11 = c(plane + row).lerp(c(plane + row + 1), t.x);
        x00.lerp(x10, t.y).lerp(x01.lerp(x11, t.y), t.z)
    }

    /// How far the surface through `foot`, a point on it in voxels, is from
    /// where the smoothing puts it, in voxels: positive where it goes in, so
    /// that the values about it grow. Nothing where either blur is flat.
    ///
    /// Each blur is read as a distance, its value over its gradient, and the
    /// two distances are what is combined, `2 d₁ - d₂`. Combined as values
    /// they would not cancel the rounding of a large form: the blurs of a
    /// field clamped three voxels out have gradients well under one, and
    /// unlike each other.
    ///
    /// Not quite `2 d₁ - d₂`. Both blurs are of the cells' means and both are
    /// read between cells, and each of those rounds a little as a blur does,
    /// by a width `v₀` the two have alike: so the first blur rounds by
    /// `v₀ + σ₁²` and the second by `v₀ + σ₂²`. The weights `a` and `b`,
    /// with `a - b = 1` so that a flat surface stays where it is, are the
    /// ones that make `a (v₀ + σ₁²) - b (v₀ + σ₂²)` nought, which cancels
    /// it: for `σ₂² = 2 σ₁²` and `ρ = v₀ / σ₁²`, `2 + ρ` and `1 + ρ`. With the
    /// cells' rounding as a blur of its own the response is
    /// `u^(1+ρ) (2 + ρ - (1 + ρ) u)` for `u` the Gaussian's, which rises
    /// with `u` from nought to one: it amplifies nothing.
    ///
    /// **And never further than the one blur, nor the other way.** That
    /// holds of the arithmetic only while a form is large beside the blur.
    /// A form the second blur takes away and the first does not, a knob on a
    /// neck, has `d₂` more than twice `d₁`, and the combination came out
    /// the other way: on the application's ball, a click of the whole-body
    /// smooth raised such a knob's top a quarter of a voxel
    /// (`a_click_lowers_a_bump_and_undo_puts_it_back_to_the_bit`). So the
    /// move is held between nothing and `d₁`. For a form large beside the
    /// blur the hold never bites: there the combination is `d₁` times
    /// `1 - Ĝ`, which is between nought and one.
    #[inline]
    pub(crate) fn shift(&self, foot: Vec3) -> f32 {
        let [once, slope_once, twice, slope_twice] = self.at(foot).to_array();
        if slope_once < FLAT || slope_twice < FLAT {
            return 0.0;
        }
        let first = once / slope_once;
        let combined = self.first_weight * first - self.second_weight * twice / slope_twice;
        combined.clamp(first.min(0.0), first.max(0.0))
    }
}

/// The reach of a stamp of smoothing, in voxels: `gain` is the strength
/// times the pressure times the brush's amount of smoothing.
#[inline]
pub fn reach_voxels(gain: f32, radius_voxels: f32) -> f32 {
    REACH * gain * radius_voxels
}

/// How much of the wider smoothing a stamp of this reach has: nothing below
/// [`LEAST_REACH`], all of it from twice that, and in between by degrees.
#[inline]
pub fn coming_in(sigma: f32) -> f32 {
    ((sigma - LEAST_REACH) / LEAST_REACH).clamp(0.0, 1.0)
}

/// The wider smoothing one stamp does, made ready before its write: the
/// smoothed copies, how much of the smoothing the stamp has, and how far it
/// may move the surface.
pub(crate) struct Further<'a> {
    smoothed: Smoothed<'a>,
    degree: f32,
    most: f32,
}

impl Further<'_> {
    /// Ready the wider smoothing for a stamp at `centre` of `radius`, both in
    /// world units: nothing when its reach is under [`LEAST_REACH`].
    /// `displacement` is the most the stamp may move the surface, in voxels.
    pub(crate) fn of<'s>(
        volume: &Volume,
        centre: Vec3,
        radius: f32,
        gain: f32,
        displacement: f32,
        scratch: &'s mut ReachScratch,
    ) -> Option<Further<'s>> {
        let voxel_size = volume.voxel_size();
        let sigma = reach_voxels(gain, radius / voxel_size);
        let degree = coming_in(sigma);
        if degree <= 0.0 {
            return None;
        }
        let extent = Vec3::splat(radius);
        let (lo, hi) = volume.voxel_bounds(centre - extent, centre + extent);
        // The point of the surface below a voxel the stamp moves is no
        // further from it than the band is wide, and a voxel past the band
        // moves only beside one in it.
        let foot = IVec3::splat(NARROW_BAND as i32 + 2);
        let anchor = (centre / voxel_size).round().as_ivec3();
        let smoothed = smoothed(volume, anchor, lo - foot, hi + foot, sigma, false, scratch);
        Some(Further { smoothed, degree, most: displacement })
    }

    /// What the voxel at `voxel` is left holding by the smooth: `value` is
    /// what it held before the stamp, `from` what the stamp has made of it
    /// so far (the same, for Smooth; a brush of several actions may have
    /// moved it already), `weight` the stamp's weight there without the
    /// mask, in `0..=1`, and `free` what the mask lets through. `region` is
    /// the stamp's snapshot of the field before it.
    ///
    /// **One blend toward one target**: the mean of the six neighbours and
    /// where the smoothing puts the voxel, mixed by how much of the wider
    /// smoothing the stamp has. Two things were tried before it:
    ///
    /// - **A move added to the blend.** Both take away a bump a voxel
    ///   across, and added together they took it away more than once: a
    ///   voxel high one stamp came out further low the next, and at full
    ///   strength the swing grew, a few dozen stamps on one place, into a
    ///   crust (`examples/smooth_reach.rs plane`: 0.64 voxels after 60).
    /// - **A blend from the blend.** Stable, but no longer in proportion
    ///   to the weight, so a voxel half protected by the mask moved more
    ///   than half as far (`a_half_masked_stroke_moves_a_voxel_half_way`).
    ///
    /// **The mask is let in after the band's clamp, as Flatten and Clay let
    /// it in** (`super::admit`): the target can lie past the end of the
    /// band, and a clamp after the mask would put a half-protected voxel on
    /// the same end as an unprotected one.
    #[inline]
    pub(crate) fn write(
        &self,
        region: &FieldRegion,
        voxel: IVec3,
        value: f32,
        from: f32,
        weight: f32,
        free: f32,
    ) -> f32 {
        let [up_x, down_x, up_y, down_y, up_z, down_z] = region.neighbours(voxel);
        // `FieldRegion::neighbour_average`, added in its order.
        let average = (up_x + down_x + up_y + down_y + up_z + down_z) / 6.0;
        let mut target = average;
        // An end of the band with all six neighbours at it: nothing near it
        // is surface, and the wider smoothing leaves it to the blend, which
        // leaves it as it is. The six-neighbour blend's own claim; see the
        // module documentation.
        let settled = (value == INSIDE || value == OUTSIDE)
            && [up_x, down_x, up_y, down_y, up_z, down_z].iter().all(|&next| next == value);
        // The way the field faces at the voxel, and the point of the surface
        // below it that way.
        if !settled
            && let Some(normal) =
                Vec3::new(up_x - down_x, up_y - down_y, up_z - down_z).try_normalize()
        {
            let foot = voxel.as_vec3() - normal * value;
            let smoothed = value + self.smoothed.shift(foot).clamp(-self.most, self.most);
            target += (smoothed - average) * self.degree;
        }
        let full = (from + (target - from) * weight).clamp(INSIDE, OUTSIDE);
        super::admit(from, full, free)
    }
}

/// Make the smoothed copies of the field round the voxel box `need_lo` to
/// `need_hi`, reaching `sigma` voxels, on a grid anchored at `anchor`.
///
/// The grid is anchored at the stamp, not at the lattice, so that where a
/// cell's edge falls on a form moves from stamp to stamp, and nothing of the
/// grid is left in the surface by a stroke.
///
/// `before` reads the field as it was before the open stroke
/// ([`Volume::snapshot_before`]'s sense), for smoothing a whole body a piece
/// at a time from one starting field.
pub(crate) fn smoothed<'s>(
    volume: &Volume,
    anchor: IVec3,
    need_lo: IVec3,
    need_hi: IVec3,
    sigma: f32,
    before: bool,
    scratch: &'s mut ReachScratch,
) -> Smoothed<'s> {
    // The cell, and the Gaussians' widths in cells: the second is the first
    // twice over, a Gaussian as wide again by the root of two. Never a cell
    // of one voxel: a grid as fine as the field, round a brush of a dozen
    // voxels, was 140,000 cells, forty times the stamp it served (measured,
    // `examples/smooth_reach.rs cost`), for a reach so short that it is only
    // coming in.
    let step = ((sigma / CELLS_ACROSS).round() as i32).max(2);
    // Every row of a cell's voxels is read for a small cell, and for a large
    // one every second or fourth along Y and Z: see `gather`.
    let rows_every = match step {
        0..=3 => 1,
        4..=7 => 2,
        _ => 4,
    };
    let step = (step / rows_every) * rows_every;
    let width = sigma / step as f32;
    let first = gaussian(width);
    let second = gaussian(width * std::f32::consts::SQRT_2);
    let reach = (second.len() / 2) as i32;

    // The cells read: the box's, with one more each side for the reads
    // between cells. Their gradients read two cells further, and the blurs
    // of those read the kernel's half width further again.
    let cell_of = |voxel: IVec3| {
        IVec3::new(
            (voxel.x - anchor.x).div_euclid(step),
            (voxel.y - anchor.y).div_euclid(step),
            (voxel.z - anchor.z).div_euclid(step),
        )
    };
    let margin = 1 + 2 + reach;
    let low = cell_of(need_lo) - IVec3::splat(margin);
    let high = cell_of(need_hi) + IVec3::splat(margin);
    let dims = high - low + IVec3::ONE;
    let base = anchor + low * step;
    let count = (dims.x * dims.y * dims.z) as usize;
    let parallel = count >= PARALLEL_CELLS;

    gather(volume, base, step, rows_every, dims, before, &mut scratch.means);
    let means = &scratch.means[..count];
    let (once, twice) = (&mut scratch.once, &mut scratch.twice);
    let (spare_once, spare_twice) = (&mut scratch.spare_once, &mut scratch.spare_twice);
    if parallel {
        rayon::join(
            || blur(means, once, dims, &first, spare_once, parallel),
            || blur(means, twice, dims, &second, spare_twice, parallel),
        );
    } else {
        blur(means, once, dims, &first, spare_once, parallel);
        blur(means, twice, dims, &second, spare_twice, parallel);
    }

    // The two blurs and their gradients in voxels, over the cells read. The
    // gradients by differences across four cells and not two, which are
    // right to the fourth power of the cell over the blur's width and not
    // the second: a gradient a little short at the surface is a distance a
    // little long, by a share that is not the same for the two blurs, and
    // that would undo the cancelling.
    let once = &scratch.once[..count];
    let twice = &scratch.twice[..count];
    let skip = (2 + reach) as usize;
    let inner = dims - IVec3::splat(2 * skip as i32);
    let inner_count = (inner.x * inner.y * inner.z) as usize;
    scratch.packed.resize(inner_count, Vec4::ZERO);
    let row = dims.x as usize;
    let plane = (dims.x * dims.y) as usize;
    let inverse = 1.0 / (12.0 * step as f32);
    let inner_plane = (inner.x * inner.y) as usize;
    let pack = |(z, slab): (usize, &mut [Cell])| {
        let z = z + skip;
        for y in 0..inner.y as usize {
            for x in 0..inner.x as usize {
                let index = (x + skip) + (y + skip) * row + z * plane;
                let across = |values: &[f32], by: usize| {
                    (8.0 * (values[index + by] - values[index - by])
                        - (values[index + 2 * by] - values[index - 2 * by]))
                        * inverse
                };
                let slope = |values: &[f32]| {
                    Vec3::new(across(values, 1), across(values, row), across(values, plane))
                        .length()
                };
                slab[x + y * inner.x as usize] =
                    Vec4::new(once[index], slope(once), twice[index], slope(twice));
            }
        }
    };
    let packed = &mut scratch.packed[..inner_count];
    if parallel {
        packed.par_chunks_mut(inner_plane).enumerate().for_each(pack);
    } else {
        packed.chunks_mut(inner_plane).enumerate().for_each(pack);
    }

    // How wide a blur each Gaussian is, in voxels squared along an axis, and
    // the rounding the two have alike: a mean over `step` voxels, and a read
    // between cells, which on average is a sixth of a cell squared. See
    // `Smoothed::shift` for what is made of them.
    let step_f = step as f32;
    let spread = |kernel: &[f32]| -> f32 {
        let half = (kernel.len() / 2) as i32;
        kernel
            .iter()
            .enumerate()
            .map(|(k, weight)| weight * ((k as i32 - half) as f32).powi(2))
            .sum::<f32>()
            * step_f
            * step_f
    };
    let alike = (step_f * step_f - 1.0) / 12.0 + step_f * step_f / 6.0;
    let (spread_once, spread_twice) = (spread(&first), spread(&second));
    let second_weight = (alike + spread_once) / (spread_twice - spread_once);
    let inner_base = base + IVec3::splat(skip as i32 * step);
    Smoothed {
        // The middle of the voxels read of a cell: of all of them along X,
        // and of the rows read along Y and Z.
        origin: inner_base.as_vec3()
            + Vec3::new(
                (step_f - 1.0) * 0.5,
                (step_f - rows_every as f32) * 0.5,
                (step_f - rows_every as f32) * 0.5,
            ),
        first_weight: 1.0 + second_weight,
        second_weight,
        inverse_step: 1.0 / step_f,
        dims: inner,
        cells: &scratch.packed[..inner_count],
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

/// The mean of the field over each cell of the grid: cell `(i, j, k)` holds
/// the voxels from `base + (i, j, k) * step` for `step` each way.
///
/// A brick at a time, so that the brick map is asked once a brick and not
/// once a voxel, and a brick that holds one value is not read at all. A
/// slab of cells at a time, across the cores when there are enough: the
/// slabs hold disjoint voxels.
#[allow(clippy::too_many_arguments)]
fn gather(
    volume: &Volume,
    base: IVec3,
    step: i32,
    rows_every: i32,
    dims: IVec3,
    before: bool,
    sums: &mut Vec<f32>,
) {
    let count = (dims.x * dims.y * dims.z) as usize;
    sums.clear();
    sums.resize(count, 0.0);
    let plane = (dims.x * dims.y) as usize;
    let dim = BRICK_DIM as i32;
    let brick_at = |coord: BrickCoord| -> Option<&Brick> {
        if before { volume.brick_before_stroke(coord) } else { volume.brick(coord) }
    };
    // The cells along an axis a run of voxels from `lo` to `hi` falls in.
    let cells =
        |lo: i32, hi: i32, from: i32| ((lo - from).div_euclid(step), (hi - from).div_euclid(step));
    let across = step / rows_every;
    let inverse = 1.0 / (step * across * across) as f32;
    // How many of the rows from `lo` to `hi` are read, counting from `from`.
    let read = |lo: i32, hi: i32, from: i32| -> i32 {
        if hi < lo {
            return 0;
        }
        let first = lo + (from - lo).rem_euclid(rows_every);
        if first > hi { 0 } else { (hi - first) / rows_every + 1 }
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
                    match brick_at(coord) {
                        Some(Brick::Dense(data)) => {
                            // The rows of each cell's voxels added together
                            // first, a whole row at a time, and only then
                            // each cell's part of the row: adds that do not
                            // wait on each other, which a row is the right
                            // length for.
                            let (x0, x1) =
                                ((from.x - origin.x) as usize, (to.x - origin.x) as usize);
                            for cy in cy_lo..=cy_hi {
                                let y0 = (base.y + cy * step).max(from.y);
                                let y1 = (base.y + cy * step + step - 1).min(to.y);
                                let mut rows = [0.0_f32; BRICK_DIM];
                                let z_first = from.z + (base.z - from.z).rem_euclid(rows_every);
                                let y_first = y0 + (base.y - y0).rem_euclid(rows_every);
                                for z in (z_first..=to.z).step_by(rows_every as usize) {
                                    for y in (y_first..=y1).step_by(rows_every as usize) {
                                        let start = brick_index(
                                            0,
                                            (y - origin.y) as usize,
                                            (z - origin.z) as usize,
                                        );
                                        let line = &data[start..start + BRICK_DIM];
                                        for (total, &value) in rows.iter_mut().zip(line) {
                                            *total += value;
                                        }
                                    }
                                }
                                let line = (cy * dims.x) as usize;
                                for cx in cx_lo..=cx_hi {
                                    let lo =
                                        ((base.x + cx * step - origin.x).max(0) as usize).max(x0);
                                    let hi = ((base.x + cx * step + step - 1 - origin.x) as usize)
                                        .min(x1);
                                    let sum: f32 = rows[lo..=hi].iter().sum();
                                    slab[line + cx as usize] += sum;
                                }
                            }
                        }
                        held => {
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
    if count >= PARALLEL_CELLS {
        sums.par_chunks_mut(plane).enumerate().for_each(fill);
    } else {
        sums.chunks_mut(plane).enumerate().for_each(fill);
    }
}

/// Blur a grid of `dims` cells by `kernel` along each axis in turn, from
/// `input` into `output`, its rim held. `spare` is working memory.
///
/// Each pass is the grid shifted along its axis and added in, weighed by
/// the kernel, as one long run of cells: along Z a shift is whole planes,
/// along Y whole rows of each plane, and along X the grid laid flat, one
/// cell. Long runs of the same multiply and add are what the compiler does
/// several at a time. Where a shift reads past the end of a line, which
/// along X is into the next row, the cells within the kernel's half width of
/// the end are worked out again afterwards, reading the end of the line.
fn blur(
    input: &[f32],
    output: &mut Vec<f32>,
    dims: IVec3,
    kernel: &[f32],
    spare: &mut Vec<f32>,
    parallel: bool,
) {
    let count = (dims.x * dims.y * dims.z) as usize;
    spare.resize(count, 0.0);
    output.resize(count, 0.0);
    let row = dims.x as usize;
    let plane = (dims.x * dims.y) as usize;
    blur_along(&input[..count], &mut spare[..count], dims.x, 1, row, kernel, parallel);
    blur_along(&spare[..count], &mut output[..count], dims.y, row, plane, kernel, parallel);
    blur_along(&output[..count], &mut spare[..count], dims.z, plane, count, kernel, parallel);
    output[..count].copy_from_slice(&spare[..count]);
}

/// One pass of [`blur`]: along lines `length` cells long, a cell `stride`
/// apart, in blocks `block` cells long that hold whole lines (a row for X, a
/// plane for Y, the whole grid for Z). The blocks are disjoint, and are
/// shared out across the cores.
fn blur_along(
    input: &[f32],
    output: &mut [f32],
    length: i32,
    stride: usize,
    block: usize,
    kernel: &[f32],
    parallel: bool,
) {
    let half = (kernel.len() / 2) as i32;
    let reach = half as usize * stride;
    let span = length as usize * stride;
    // Along Z the block is the whole grid, and is shared out a plane at a
    // time instead; each piece then reads the planes round it.
    let (piece, pieces) = if block == input.len() && stride > 1 {
        (stride, input.len() / stride)
    } else {
        (block, input.len() / block)
    };
    let work = |(index, out): (usize, &mut [f32])| {
        let start = index * piece;
        // The block this piece is part of, and where in it the piece is.
        let block_start = start - start % block;
        let source = &input[block_start..block_start + block];
        let offset = start - block_start;
        out.fill(0.0);
        // The shifted runs, for the cells whose reads all fall in the block.
        for (k, &weight) in kernel.iter().enumerate() {
            let shift = k as isize - half as isize;
            let delta = shift * stride as isize;
            // Cells of the piece whose read `offset + i + delta` is in the
            // block.
            let lo = (-(offset as isize) - delta).max(0) as usize;
            let hi = ((block as isize - offset as isize - delta).min(out.len() as isize)).max(0)
                as usize;
            if lo >= hi {
                continue;
            }
            let from = (offset as isize + lo as isize + delta) as usize;
            for (cell, &value) in out[lo..hi].iter_mut().zip(&source[from..from + (hi - lo)]) {
                *cell += weight * value;
            }
        }
        // The cells within the kernel's reach of an end of their line, again,
        // with each read held to the line.
        let end = offset + out.len();
        let mut fix = |at: usize| {
            let in_block = offset + at;
            let line_start = in_block - (in_block % span) + in_block % stride;
            let position = ((in_block % span) / stride) as i32;
            let mut total = 0.0;
            for (k, &weight) in kernel.iter().enumerate() {
                let along = (position + k as i32 - half).clamp(0, length - 1) as usize;
                total += weight * source[line_start + along * stride];
            }
            out[at] = total;
        };
        // Those cells are the first and the last `reach` of each run of
        // `span` cells, clipped to the piece.
        let mut line = offset - offset % span;
        while line < end {
            for range in
                [line..line + reach.min(span), (line + span).saturating_sub(reach)..line + span]
            {
                for in_block in range.start.max(offset)..range.end.min(end) {
                    fix(in_block - offset);
                }
            }
            line += span;
        }
    };
    if parallel {
        output.par_chunks_mut(piece).enumerate().take(pieces).for_each(work);
    } else {
        output.chunks_mut(piece).enumerate().take(pieces).for_each(work);
    }
}

/// The brush the whole-body smoothing is, in voxels of radius: a click is a
/// stamp of Smooth this size laid everywhere at once, at the click's
/// strength and with no falloff, so that at full strength it reaches
/// [`REACH`] times this, eight voxels. The wider smoothing comes in from a
/// strength of about a third ([`LEAST_REACH`] over the reach at full) and is
/// whole from about two thirds; below a third a click is the six
/// neighbours' blend alone. A click is meant to be clicked again: it takes
/// away forms of a few voxels and leaves the larger ones, and each click
/// after reaches as far again.
pub const BODY_RADIUS_VOXELS: f32 = 16.0;

/// The side of a piece of a body smoothed at once, in bricks. Large enough
/// that the coarse copy's margin, which a piece pays for on every side, is a
/// small part of it; small enough that the copy of a piece is a few
/// megabytes and not the body's.
const PIECE_BRICKS: i32 = 4;

/// What smoothing a whole body did.
#[derive(Debug)]
pub struct SmoothedAllOver {
    /// The prior contents of every brick it changed, for undo: the open
    /// stroke's record.
    pub edit: Option<crate::undo::StrokeEdit>,
    /// Pieces of the body smoothed, of [`PIECE_BRICKS`] bricks a side.
    pub pieces: usize,
}

impl Volume {
    /// Smooth the whole of this body once at `strength` (`0..=1`): a Smooth
    /// stamp of [`BODY_RADIUS_VOXELS`] everywhere at once, at that strength,
    /// with no falloff, less what the mask protects. The same arithmetic as
    /// the brush's, voxel for voxel: the blend toward the six neighbours, and
    /// the wider smoothing of `brush/reach.rs` at the reach the strength
    /// gives.
    ///
    /// Done in pieces, each read from the field as it was before any piece
    /// was written, so it is one smoothing of one field and not each piece
    /// smoothing the last one's work. That is the open stroke's record, so
    /// this opens one, carries paint onto whatever came into the band
    /// (`paint/carry.rs`, as a sculpting stroke does), and closes it, handing
    /// back the record as one undo entry.
    #[contracts::debug_requires(!self.is_recording(), "a stroke is already open on this body")]
    pub fn smooth_all_over(&mut self, strength: f32) -> SmoothedAllOver {
        let strength = if strength.is_nan() { 0.0 } else { strength.clamp(0.0, 1.0) };
        if strength <= 0.0 {
            return SmoothedAllOver { edit: None, pieces: 0 };
        }
        // The pieces with surface in them or beside them. A piece of nothing
        // but the deep inside or the far outside has nothing to smooth.
        let mut pieces: Vec<IVec3> = Vec::new();
        {
            let mut seen = rustc_hash::FxHashSet::default();
            for coord in self.brick_coords() {
                let carries = match self.brick(coord) {
                    Some(Brick::Uniform(value)) => *value != INSIDE && *value != OUTSIDE,
                    Some(Brick::Dense(_)) => true,
                    None => false,
                };
                if !carries {
                    continue;
                }
                for z in -1..=1 {
                    for y in -1..=1 {
                        for x in -1..=1 {
                            let near = coord.0 + IVec3::new(x, y, z);
                            let piece = IVec3::new(
                                near.x.div_euclid(PIECE_BRICKS),
                                near.y.div_euclid(PIECE_BRICKS),
                                near.z.div_euclid(PIECE_BRICKS),
                            );
                            if seen.insert(piece) {
                                pieces.push(piece);
                            }
                        }
                    }
                }
            }
        }
        // In order, so the same body smooths the same way every time.
        pieces.sort_by_key(|piece| (piece.z, piece.y, piece.x));

        let sigma = reach_voxels(strength, BODY_RADIUS_VOXELS);
        let degree = coming_in(sigma);
        let most =
            (BODY_RADIUS_VOXELS * super::STAMP_FRACTION_OF_RADIUS).min(super::MAX_STAMP_VOXELS);
        let side = PIECE_BRICKS * BRICK_DIM as i32;
        let mut region = FieldRegion::new();
        let mut scratch = ReachScratch::default();

        self.begin_stroke();
        for piece in &pieces {
            let lo = *piece * side;
            let hi = lo + IVec3::splat(side - 1);
            self.snapshot_before(lo, hi, &mut region);
            let further = (degree > 0.0).then(|| {
                let foot = IVec3::splat(NARROW_BAND as i32 + 2);
                let anchor = lo + IVec3::splat(side / 2);
                Further {
                    smoothed: smoothed(
                        self,
                        anchor,
                        lo - foot,
                        hi + foot,
                        sigma,
                        true,
                        &mut scratch,
                    ),
                    degree,
                    most,
                }
            });
            let region = &region;
            let decide = |preview: &crate::volume::BrickPreview| {
                if preview.mask == Some(crate::mask::PROTECTED) {
                    return crate::volume::BrickVerdict::Skip;
                }
                match preview.uniform {
                    // The six-neighbour blend's claim, and the wider
                    // smoothing's: see `Further::blend`.
                    Some(value) if value == INSIDE || value == OUTSIDE => {
                        crate::volume::BrickVerdict::OnlyNearDifferentNeighbours
                    }
                    _ => crate::volume::BrickVerdict::Whole,
                }
            };
            self.edit_voxels_where(
                lo,
                hi,
                1,
                true,
                crate::Settled::ends(true, true),
                decide,
                |voxel, _position, value, free| {
                    let weight = strength * free;
                    if weight <= 0.0 {
                        return value;
                    }
                    // The Smooth stamp's own write: `Brush::stamp`'s arm.
                    match &further {
                        Some(further) => further.write(region, voxel, value, value, strength, free),
                        None => {
                            let average = region.neighbour_average(voxel);
                            value + (average - value) * weight
                        }
                    }
                },
            );
        }
        if let Some((low, high)) = self.world_bounds() {
            let (lo, hi) = self.voxel_bounds(low, high);
            self.carry_paint_onto_new_surface(lo, hi);
        }
        SmoothedAllOver { edit: self.end_stroke(), pieces: pieces.len() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brush::{Brush, BrushDirection, BrushKind, BrushScratch, Stamp};

    /// A ball of `radius` voxels at a voxel of one, off the lattice, with a
    /// half ball `across` voxels wide standing on its top when there is one.
    fn ball(radius: f32, across: Option<f32>) -> (Volume, Vec3) {
        let mut volume = Volume::new(1.0);
        let centre = Vec3::new(64.37, 64.21, 64.43);
        volume.seed_sphere(centre, radius);
        if let Some(across) = across {
            let top = centre + Vec3::Y * radius;
            let half = across * 0.5;
            let (lo, hi) =
                volume.voxel_bounds(top - Vec3::splat(half + 4.0), top + Vec3::splat(half + 4.0));
            volume
                .edit_voxels(lo, hi, |_, position, value| value.min(position.distance(top) - half));
        }
        volume.take_dirty(&mut Vec::new());
        (volume, centre)
    }

    /// How far out from `centre` along `towards` the surface is: its
    /// outermost crossing.
    fn out_along(volume: &Volume, centre: Vec3, towards: Vec3) -> f32 {
        let at = |t: f32| volume.sample_world(centre + towards * t);
        let mut outer = 1.0;
        while at(outer) <= 0.0 || (0..8).any(|k| at(outer + k as f32) <= 0.0) {
            outer += 1.0;
        }
        let (mut lo, mut hi) = (outer - 1.0, outer);
        while at(lo) > 0.0 {
            lo -= 1.0;
        }
        for _ in 0..40 {
            let middle = 0.5 * (lo + hi);
            if at(middle) > 0.0 { hi = middle } else { lo = middle }
        }
        0.5 * (lo + hi)
    }

    /// A stroke of `brush` across the top of the ball through the bump, laid
    /// as the application lays one: a stamp each quarter radius, on the
    /// surface and facing the way it faces.
    fn pass(
        volume: &mut Volume,
        centre: Vec3,
        ball: f32,
        brush: &Brush,
        scratch: &mut BrushScratch,
    ) {
        let spacing = brush.spacing(1.0);
        let half_length = 2.0 * brush.radius;
        let steps = (2.0 * half_length / spacing).round() as i32;
        for step in 0..=steps {
            let angle = (-half_length + step as f32 * spacing) / ball;
            let towards = Vec3::new(angle.sin(), angle.cos(), 0.0);
            let point = centre + towards * out_along(volume, centre, towards);
            let stamp = Stamp::new(point, volume.gradient_world(point), BrushDirection::Add);
            brush.apply(volume, &stamp, scratch);
        }
    }

    fn smooth(radius: f32, strength: f32) -> Brush {
        Brush { kind: BrushKind::Smooth, radius, strength, ..Brush::default() }
    }

    #[test]
    fn the_wider_smoothing_comes_in_by_degrees_and_only_past_its_least() {
        assert_eq!(coming_in(0.0), 0.0);
        assert_eq!(coming_in(LEAST_REACH), 0.0);
        assert_eq!(coming_in(2.0 * LEAST_REACH), 1.0);
        assert_eq!(coming_in(50.0), 1.0);
        let mut was = 0.0;
        for step in 0..=200 {
            let now = coming_in(step as f32 * 0.02);
            assert!(now >= was && now - was <= 0.02 / LEAST_REACH + 1e-6, "a step at {step}");
            was = now;
        }
        // A gentle or a small brush has none of it, and is the Smooth stamp
        // it always was.
        let (volume, centre) = ball(20.0, None);
        let mut scratch = ReachScratch::default();
        let top = centre + Vec3::Y * 20.0;
        let gentle = reach_voxels(0.1, 12.0);
        assert!(gentle < LEAST_REACH);
        assert!(Further::of(&volume, top, 12.0, 0.1, 1.0, &mut scratch).is_none());
        assert!(Further::of(&volume, top, 12.0, 0.8, 1.0, &mut scratch).is_some());
    }

    /// The maintainer's "smooth doesn't seem strong enough": at full
    /// strength a bump a third of the brush's width is half gone in a pass
    /// or two. Before the wider smoothing this took 12 passes (the table in
    /// `docs/PERFORMANCE.md`).
    #[test]
    fn a_strong_big_smooth_halves_a_bump_a_third_its_width_in_two_passes() {
        let across = 10.0;
        let radius = 1.5 * across;
        let ball_radius = 60.0;
        let (mut volume, centre) = ball(ball_radius, Some(across));
        let (mut plain, _) = ball(ball_radius, None);
        let brush = smooth(radius, 0.8);
        let mut scratch = BrushScratch::new();
        let height = |volume: &Volume, plain: &Volume| {
            out_along(volume, centre, Vec3::Y) - out_along(plain, centre, Vec3::Y)
        };
        let first = height(&volume, &plain);
        assert!(first > 4.0, "the bump stands {first}");
        for _ in 0..2 {
            pass(&mut volume, centre, ball_radius, &brush, &mut scratch);
            pass(&mut plain, centre, ball_radius, &brush, &mut scratch);
        }
        let now = height(&volume, &plain);
        assert!(now <= 0.5 * first, "two passes took the bump from {first} to {now}");
    }

    /// The same passes take a ball in by less than a tenth of what they take
    /// off the bump: what the old six-neighbour brush cost was 0.08 of it
    /// (`docs/PERFORMANCE.md`), and taking the second blur's rounding away
    /// is what keeps this one under it.
    #[test]
    fn a_smoothed_ball_shrinks_less_than_the_old_brush_for_the_detail_taken() {
        let across = 20.0;
        let radius = 1.5 * across;
        let ball_radius = 120.0;
        for strength in [0.4, 0.8] {
            let (mut volume, centre) = ball(ball_radius, Some(across));
            let (mut plain, _) = ball(ball_radius, None);
            let brush = smooth(radius, strength);
            let mut scratch = BrushScratch::new();
            let was = out_along(&plain, centre, Vec3::Y);
            let first = out_along(&volume, centre, Vec3::Y) - was;
            for _ in 0..4 {
                pass(&mut volume, centre, ball_radius, &brush, &mut scratch);
                pass(&mut plain, centre, ball_radius, &brush, &mut scratch);
            }
            let shrink = was - out_along(&plain, centre, Vec3::Y);
            let taken =
                first - (out_along(&volume, centre, Vec3::Y) - out_along(&plain, centre, Vec3::Y));
            assert!(taken > 0.3 * first, "at {strength} four passes took {taken} of {first}");
            assert!(
                shrink < 0.08 * taken,
                "at {strength} the ball came in {shrink} for {taken} of the bump"
            );
        }
    }

    /// A flat surface stamped sixty times over one place at full strength
    /// stays where it was: under five hundredths of a voxel everywhere.
    #[test]
    fn a_plane_stamped_over_and_over_stays_where_it_is() {
        let normal = Vec3::new(0.31, 1.0, 0.17).normalize();
        let origin = Vec3::new(64.3, 64.6, 64.1);
        let mut volume = Volume::new(1.0);
        let (lo, hi) = volume.voxel_bounds(origin - Vec3::splat(70.0), origin + Vec3::splat(70.0));
        volume.edit_voxels(lo, hi, |_, position, _| (position - origin).dot(normal));
        let brush = smooth(20.0, 0.8);
        let mut scratch = BrushScratch::new();
        for round in 0..60 {
            let wobble = Vec3::new((round % 3) as f32 * 0.37, 0.0, (round % 5) as f32 * 0.29);
            let at = origin + wobble - normal * wobble.dot(normal);
            brush.apply(&mut volume, &Stamp::new(at, normal, BrushDirection::Add), &mut scratch);
        }
        let u = normal.any_orthonormal_vector();
        let v = normal.cross(u);
        let mut most: f32 = 0.0;
        for a in -12..=12 {
            for b in -12..=12 {
                let on = origin + u * a as f32 + v * b as f32;
                let (mut low, mut high) = (-4.0_f32, 4.0_f32);
                for _ in 0..40 {
                    let middle = 0.5 * (low + high);
                    if volume.sample_world(on + normal * middle) > 0.0 {
                        high = middle
                    } else {
                        low = middle
                    }
                }
                most = most.max((0.5 * (low + high)).abs());
            }
        }
        assert!(most < 0.05, "the plane moved {most} voxels");
    }

    /// Nothing outside the ball moves, and a voxel the mask protects in full
    /// does not either.
    #[test]
    fn nothing_outside_the_ball_or_under_the_mask_moves() {
        let (mut volume, centre) = ball(40.0, Some(12.0));
        let before = volume.duplicated(IVec3::ZERO);
        let top = centre + Vec3::Y * 40.0;
        let radius = 18.0;
        // One side of the top protected.
        let (lo, hi) = volume
            .voxel_bounds(top - Vec3::new(30.0, 30.0, 30.0), top + Vec3::new(0.0, 30.0, 30.0));
        volume.edit_mask(lo, hi, |_, _, _| crate::mask::PROTECTED);
        let brush = smooth(radius, 0.8);
        let mut scratch = BrushScratch::new();
        for _ in 0..6 {
            let normal = volume.gradient_world(top);
            brush.apply(&mut volume, &Stamp::new(top, normal, BrushDirection::Add), &mut scratch);
        }
        let (low, high) = before.world_bounds().expect("a field");
        let (lo_all, hi_all) = before.voxel_bounds(low, high);
        let mut moved_inside = 0;
        for z in lo_all.z..=hi_all.z {
            for y in lo_all.y..=hi_all.y {
                for x in lo_all.x..=hi_all.x {
                    let voxel = IVec3::new(x, y, z);
                    let (was, now) = (before.sample_voxel(voxel), volume.sample_voxel(voxel));
                    let outside = voxel.as_vec3().distance(top) >= radius;
                    let protected = voxel.cmpge(lo).all() && voxel.cmple(hi).all();
                    if outside || protected {
                        assert!(
                            was.to_bits() == now.to_bits(),
                            "{voxel:?} moved from {was} to {now}"
                        );
                    } else if was != now {
                        moved_inside += 1;
                    }
                }
            }
        }
        assert!(moved_inside > 100, "only {moved_inside} voxels moved");
    }

    /// The band holds distances after the bump is half smoothed away: the
    /// old brush left most of it off one by more than a tenth (61,627 of
    /// 101,887 voxels on this fixture's larger cousin), this leaves next to
    /// none.
    #[test]
    fn the_band_stays_a_distance_field() {
        let across = 10.0;
        let ball_radius = 60.0;
        let (mut volume, centre) = ball(ball_radius, Some(across));
        let brush = smooth(1.5 * across, 0.8);
        let mut scratch = BrushScratch::new();
        for _ in 0..2 {
            pass(&mut volume, centre, ball_radius, &brush, &mut scratch);
        }
        let top = (centre + Vec3::Y * ball_radius).round().as_ivec3();
        let reach = IVec3::splat(30);
        let (mut band, mut off) = (0, 0);
        for z in (top - reach).z..=(top + reach).z {
            for y in (top - reach).y..=(top + reach).y {
                for x in (top - reach).x..=(top + reach).x {
                    let at = IVec3::new(x, y, z);
                    if volume.sample_voxel(at).abs() >= NARROW_BAND - 1.0 {
                        continue;
                    }
                    let d = |axis: IVec3| {
                        (volume.sample_voxel(at + axis) - volume.sample_voxel(at - axis)) * 0.5
                    };
                    let length = Vec3::new(d(IVec3::X), d(IVec3::Y), d(IVec3::Z)).length();
                    band += 1;
                    off += usize::from((length - 1.0).abs() > 0.1);
                }
            }
        }
        assert!(band > 1000);
        assert!(off * 50 < band, "{off} of {band} band voxels are off one by more than a tenth");
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(24))]

        /// A stamp of Smooth moves no voxel further than toward the mean of
        /// its neighbours or a stamp's most, whichever is further: it blends
        /// toward targets, and adds nothing of its own. For any strength,
        /// radius, pressure and place on a bumped ball.
        #[test]
        fn a_smooth_stamp_only_blends_toward_its_targets(
            strength in 0.05_f32..=1.0,
            radius in 3.0_f32..=20.0,
            pressure in 0.1_f32..=1.0,
            angle in -0.4_f32..=0.4,
            across in 2.0_f32..=12.0,
        ) {
            let (mut volume, centre) = ball(36.0, Some(across));
            let towards = Vec3::new(angle.sin(), angle.cos(), 0.0);
            let point = centre + towards * out_along(&volume, centre, towards);
            let before = volume.duplicated(IVec3::ZERO);
            let stamp = Stamp::new(point, volume.gradient_world(point), BrushDirection::Add)
                .with_pressure(pressure);
            let brush = smooth(radius, strength);
            brush.apply(&mut volume, &stamp, &mut BrushScratch::new());
            let most = (radius * super::super::STAMP_FRACTION_OF_RADIUS).min(1.0);
            let lo = (point - Vec3::splat(radius + 1.0)).floor().as_ivec3();
            let hi = (point + Vec3::splat(radius + 1.0)).ceil().as_ivec3();
            for z in lo.z..=hi.z {
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        let at = IVec3::new(x, y, z);
                        let was = before.sample_voxel(at);
                        let now = volume.sample_voxel(at);
                        let average = [IVec3::X, IVec3::Y, IVec3::Z]
                            .iter()
                            .map(|axis| before.sample_voxel(at + *axis) + before.sample_voxel(at - *axis))
                            .sum::<f32>()
                            / 6.0;
                        let bound = (average - was).abs().max(most) + 1e-4;
                        proptest::prop_assert!(
                            (now - was).abs() <= bound,
                            "{at:?} moved {} past {bound}", (now - was).abs()
                        );
                    }
                }
            }
        }
    }

    /// The whole body smoothed: the bump comes down, a protected part stays
    /// to the bit, and the record puts everything back to the bit.
    #[test]
    fn smoothing_all_over_lowers_a_bump_keeps_the_mask_and_undoes() {
        let (mut volume, centre) = ball(30.0, Some(8.0));
        let was = out_along(&volume, centre, Vec3::Y);
        let original = volume.duplicated(IVec3::ZERO);
        // The bottom half protected.
        let (low, high) = volume.world_bounds().expect("a field");
        let (lo, hi) = volume.voxel_bounds(low, Vec3::new(high.x, centre.y, high.z));
        volume.edit_mask(lo, hi, |_, _, _| crate::mask::PROTECTED);
        let masked = volume.duplicated(IVec3::ZERO);

        let done = volume.smooth_all_over(1.0);
        assert!(done.pieces > 0);
        let now = out_along(&volume, centre, Vec3::Y);
        assert!(now < was - 0.3, "the bump stood {was} and stands {now}");
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let at = IVec3::new(x, y, z);
                    assert!(
                        volume.sample_voxel(at).to_bits() == masked.sample_voxel(at).to_bits(),
                        "a protected voxel moved at {at:?}"
                    );
                }
            }
        }
        let edit = done.edit.expect("an edit");
        drop(volume.apply_edit(edit));
        crate::testing::assert_same_bits(&volume, &masked, "undone");
        let _ = original;

        // Nothing asked, nothing done.
        let mut again = masked.duplicated(IVec3::ZERO);
        assert!(again.smooth_all_over(0.0).edit.is_none());
    }

    /// A knob on a neck, a ball let into the top of a larger one with its
    /// middle above the surface, the application's own fixture in voxels:
    /// no click raises its top, and three take it down.
    #[test]
    fn a_knob_on_a_neck_comes_down_and_never_up() {
        let mut volume = Volume::new(1.0);
        let centre = Vec3::new(64.37, 64.21, 64.43);
        let radius = 119.0;
        volume.seed_sphere(centre, radius);
        let top = centre + Vec3::Y * (radius + 3.0);
        let (lo, hi) = volume.voxel_bounds(top - Vec3::splat(12.0), top + Vec3::splat(12.0));
        volume.edit_voxels(lo, hi, |_, position, value| value.min(position.distance(top) - 8.0));
        volume.take_dirty(&mut Vec::new());
        let first = out_along(&volume, centre, Vec3::Y);
        let mut was = first;
        for click in 0..3 {
            drop(volume.smooth_all_over(1.0));
            let now = out_along(&volume, centre, Vec3::Y);
            assert!(now <= was + 1e-3, "click {click} raised the top from {was} to {now}");
            was = now;
        }
        assert!(was < first - 0.5, "three clicks took the knob from {first} to {was}");
    }

    /// The same body smooths the same way every time.
    #[test]
    fn smoothing_all_over_is_the_same_every_time() {
        let (one, _) = ball(24.0, Some(6.0));
        let mut first = one.duplicated(IVec3::ZERO);
        let mut second = one.duplicated(IVec3::ZERO);
        drop(first.smooth_all_over(0.7));
        drop(second.smooth_all_over(0.7));
        crate::testing::assert_same_bits(&first, &second, "twice");
    }

    /// The blur the long runs of `blur` stand for, a cell and a tap at a
    /// time with every read held to its line.
    fn blurred_plainly(input: &[f32], dims: IVec3, kernel: &[f32]) -> Vec<f32> {
        let half = (kernel.len() / 2) as i32;
        let index = |at: IVec3| (at.x + at.y * dims.x + at.z * dims.x * dims.y) as usize;
        let mut values = input.to_vec();
        for axis in 0..3 {
            let mut next = values.clone();
            for z in 0..dims.z {
                for y in 0..dims.y {
                    for x in 0..dims.x {
                        let at = IVec3::new(x, y, z);
                        let mut total = 0.0;
                        for (k, weight) in kernel.iter().enumerate() {
                            let mut from = at;
                            from[axis] = (from[axis] + k as i32 - half).clamp(0, dims[axis] - 1);
                            total += weight * values[index(from)];
                        }
                        next[index(at)] = total;
                    }
                }
            }
            values = next;
        }
        values
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(48))]

        /// The long runs and the fixed up ends are the plain blur, for any
        /// grid and any width, a grid narrower than the kernel among them.
        #[test]
        fn the_blur_is_the_plain_blur(
            x in 1_i32..14,
            y in 1_i32..14,
            z in 1_i32..14,
            width in 0.6_f32..4.0,
            seed in 0_u32..1000,
            parallel in proptest::bool::ANY,
        ) {
            let dims = IVec3::new(x, y, z);
            let count = (x * y * z) as usize;
            let input: Vec<f32> = (0..count)
                .map(|i| (((i as u32).wrapping_mul(2_654_435_761) ^ seed) % 1000) as f32 / 160.0 - 3.0)
                .collect();
            let kernel = gaussian(width);
            let mut output = Vec::new();
            let mut spare = Vec::new();
            blur(&input, &mut output, dims, &kernel, &mut spare, parallel);
            let plain = blurred_plainly(&input, dims, &kernel);
            for (fast, slow) in output.iter().zip(&plain) {
                proptest::prop_assert!((fast - slow).abs() < 1.0e-4, "{fast} against {slow}");
            }
        }
    }
}
