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
//! The wider move is added to the blend, and does not take its place. In
//! place of it, as rounds one and two had it, the wider move took the bulk
//! of a knob down and left its fine shape standing: the knobs under a stroke
//! came out as pucks, with a rim where the top met the side and a crease at
//! the foot. The blend is what takes the sharpest bend first, and with it
//! kept, the sharpest bend along a knob's profile falls every pass, to what
//! the measure makes of a plain ball (`examples/smooth_reach.rs profile`).
//!
//! The copy is worked out on a coarser grid than the field, cells some
//! voxels across ([`smoothed`]), so that its cost does not grow with the
//! cube of the reach. Each cell is the mean of every voxel in it, so nothing
//! narrower than a cell is lost between them. The coarse copy is blurred by a
//! Gaussian, `G`, and that blurred again, `G G`.
//!
//! # What it costs, and what keeps that down
//!
//! A stamp of Smooth had runs of four voxels at a time (`brush/runs.rs`), and
//! the wider smoothing has them too: [`Further::write_four`] is
//! [`Further::write`] four voxels at a time, to the bit, and the voxels at
//! an end of the band, most of any run, are a blend toward their neighbours
//! and nothing more. A copy is kept for the stamps after the one it was made
//! for, [`KEPT_FOR`] of them, made a little ahead along the stroke, while
//! nothing else writes the field; the next copy is made a part a stamp over
//! those, where the stroke will be when it is wanted ([`make_next`]), so
//! that no stamp of a stroke going on as it went makes a whole one; and its
//! blur makes only the cells that are read. Where the caller ends its frames
//! (the application does), a stamp of the Smooth brush is the old stamp and
//! the wider move of all a frame's stamps is made once at its end, against
//! one copy (`reach/frame.rs`). `docs/PERFORMANCE.md` has the measurements.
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
//! mask. Every move of a stamp is scaled alike to keep the largest to that,
//! and none is cut off at it: a cut-off move is the same for all of a form
//! the smoothing would take away, and the form sank whole ([`scale_for`]).
//! A click of Smooth all over has one scale for the whole body.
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

mod frame;

pub(crate) use frame::Frame;

/// How far a stamp's smoothing reaches, as a share of the brush's radius at
/// full strength and full pressure: the width `σ` of the Gaussian, in voxels,
/// is this times the strength times the pressure times the radius.
///
/// Set, with [`LEAST_REACH`] and [`WHOLE_REACH`], so that the Smooth brush
/// the application opens with, 3 mm at 0.4 on a voxel of 0.25 mm, has the
/// whole of the wider smoothing (a reach of 2.88), and at 0.1 a 3 mm brush
/// is the old brush on a voxel of 0.25 or of 0.1 mm (0.72 and 1.8). Half,
/// as it was first, left the opening brush the old one (a reach of 2.4, under
/// the least of 2.5), and a bump 10 voxels across took 24 passes to halve;
/// now 4 (`examples/smooth_reach.rs defaults`). Three quarters took it in 3
/// and made every copy of a big brush half as wide again, and the copy's
/// cost goes with its width.
pub const REACH: f32 = 0.6;

/// The least reach, in voxels, at which the wider smoothing is done at all.
/// Below it the six neighbours reach as far, and the stamp is the Smooth
/// stamp it always was, to the bit. From this to [`WHOLE_REACH`] the wider
/// smoothing comes in by degrees, so that no strength is a step.
pub const LEAST_REACH: f32 = 1.9;

/// The reach, in voxels, from which the wider smoothing is whole.
pub const WHOLE_REACH: f32 = 2.8;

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
/// build machine, which is shared: each pass across the cores waits for its
/// slowest core, and on a loaded machine one of them is late. A stamp's
/// grid, a few tens of thousands of cells, stays on one core; a piece of a
/// body smoothed all over is larger and goes across them.
const PARALLEL_CELLS: usize = 1 << 17;

/// Voxels a copy reads from the field for its cells' means, past which the
/// reading is shared out across the cores, in one pass: a brush of 128
/// voxels at 0.5 reads some twelve million (arithmetic), one of 12 a
/// quarter of a million.
const PARALLEL_READS: usize = 1 << 20;

/// How many stamps one copy serves, counting the one it was made for. A
/// copy is of the field as the stamps before the first of them left it,
/// read over up to five stamps (see [`make_next`]), so the last stamp moves
/// toward a smoothing of the field up to nine stamps old: a stroke's stamps
/// overlap by three quarters, and the knob profiles and the pictures were
/// looked at with it so. Three, as it was in round two, finished a copy on
/// every third stamp, and that stamp was the slow one (`examples/
/// stroke_work.rs`: the 8 mm brush's 95th percentile 154 to 169 ms of a
/// core against 140 to 151 at five).
const KEPT_FOR: u32 = 5;

/// How far ahead along the stroke a copy is made, in stamps: the travel
/// from the last stamp to this one, this many times over, is added to the
/// box on the side the stroke is going, the rest of the stamps it serves.
const AHEAD: f32 = 4.0;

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
    /// How far the surface in each cell of `packed` would move, where it
    /// has surface in it: see `moves`.
    moves: Vec<f32>,
    /// What `packed` is a copy of, while the next stamps may use it.
    kept: Option<Kept>,
    /// Where the last stamp was, in voxels, and of which body.
    last: Option<(usize, Vec3)>,
    /// The body and its count of writes after the last stamp of Smooth: where
    /// the field is still that, the stamps since are one run, and the way the
    /// last went is the way the next goes.
    after: (usize, u64),
    /// The next copy, made a part a stamp while `kept` serves, ahead of
    /// where the stroke is going: see [`Further::of`].
    next: Option<Next>,
    /// What the next copy is made into, and then swapped with `packed` and
    /// `moves`.
    next_packed: Vec<Cell>,
    next_moves: Vec<f32>,
    /// The stamps of a frame whose wider move waits for its end, when the
    /// caller asks for that: see [`frame`].
    pub(crate) frame: Frame,
    /// Whether the stamp now being made is one of Smooth's, whose writes the
    /// copy may outlive: see [`ReachScratch::stamped`].
    pub(crate) smoothing: bool,
}

/// The next copy, while it is being made: of which body, at what reach, for
/// what box, after which write of the field, its grid, and how much of it
/// is made. `shape` is there once it is whole, in `next_packed`.
#[derive(Debug)]
struct Next {
    body: usize,
    sigma: u32,
    serves: (IVec3, IVec3),
    written: u64,
    plan: Plan,
    begun: u32,
    gathered: usize,
    shape: Option<Shape>,
}

/// A copy kept for the stamps after the one it was made for: which body it
/// is of, at what reach, the box of voxels it can serve, the field's count
/// of writes after the stamp that made or last used it, how many stamps it
/// has served, and how to read it.
#[derive(Debug)]
struct Kept {
    body: usize,
    sigma: u32,
    serves: (IVec3, IVec3),
    written: u64,
    used: u32,
    shape: Shape,
}

/// How to read a finished copy: [`Smoothed`] without its cells.
#[derive(Debug, Clone, Copy)]
struct Shape {
    origin: Vec3,
    first_weight: f32,
    second_weight: f32,
    inverse_step: f32,
    dims: IVec3,
}

impl Shape {
    fn of(smoothed: &Smoothed) -> Shape {
        Shape {
            origin: smoothed.origin,
            first_weight: smoothed.first_weight,
            second_weight: smoothed.second_weight,
            inverse_step: smoothed.inverse_step,
            dims: smoothed.dims,
        }
    }

    fn over<'a>(self, cells: &'a [Cell]) -> Smoothed<'a> {
        let count = (self.dims.x * self.dims.y * self.dims.z) as usize;
        Smoothed {
            origin: self.origin,
            first_weight: self.first_weight,
            second_weight: self.second_weight,
            inverse_step: self.inverse_step,
            dims: self.dims,
            cells: &cells[..count],
        }
    }
}

impl ReachScratch {
    /// A stamp has written the field. If it was one of Smooth's, whose
    /// writes the copy may outlive, the copy and the frame's stamps are of
    /// the field as it left it: if nothing else writes it before the next
    /// stamp, that stamp may use the copy too, and the next copy may go on
    /// being made. Any other write (another brush, an undo, a deformer, a
    /// boolean) leaves them behind the field's count of writes, and the
    /// next stamp of Smooth makes a copy of its own.
    ///
    /// Every brush once called this whatever it was, so a Draw stamp
    /// between two strokes of Smooth (Draw, then Shift) left the copy taken
    /// for current: in the application, 1,907 voxels came out up to 1.586
    /// voxels from a fresh scratch's (the review of pull request 250).
    pub(crate) fn stamped(&mut self, volume: &Volume) {
        if !std::mem::take(&mut self.smoothing) {
            return;
        }
        let generation = volume.field_generation();
        self.after = (volume as *const Volume as usize, generation);
        if let Some(kept) = &mut self.kept {
            kept.written = generation;
        }
        if let Some(next) = &mut self.next {
            next.written = generation;
        }
        self.frame.stamped(volume);
    }

    /// Whether nothing but Smooth's stamps has written `volume` since the
    /// last of them: the stamps are one run, and the way the last went is
    /// the way the next will.
    pub(crate) fn continues(&self, volume: &Volume) -> bool {
        self.after == (volume as *const Volume as usize, volume.field_generation())
    }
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
    ///
    /// Each step is written out, and not left to `Vec3`'s own, so that
    /// `Further::write_four` can make the same steps four voxels at a time
    /// and come to the same bits.
    #[inline]
    fn at(&self, point: Vec3) -> Cell {
        let point = point.to_array();
        let mut base = [0.0_f32; 3];
        let mut share = [0.0_f32; 3];
        for axis in 0..3 {
            (base[axis], share[axis]) = self.place(point[axis], axis);
        }
        self.between(self.index(base), share)
    }

    /// Where along `axis` a coordinate falls: the cell before it, held to
    /// the grid, and the share of the way on to the next.
    #[inline(always)]
    fn place(&self, coordinate: f32, axis: usize) -> (f32, f32) {
        let last = (self.dims[axis] - 1) as f32;
        let grid = (coordinate - self.origin[axis]) * self.inverse_step;
        let grid = if grid < 0.0 {
            0.0
        } else if grid > last {
            last
        } else {
            grid
        };
        // Not below nought, so the cast is the floor.
        let base = grid as i32 as f32;
        let base = if base > last - 1.0 { last - 1.0 } else { base };
        let base = if base < 0.0 { 0.0 } else { base };
        (base, grid - base)
    }

    /// The first of a place's eight cells.
    #[inline(always)]
    fn index(&self, base: [f32; 3]) -> usize {
        let row = self.dims.x as usize;
        let plane = (self.dims.x * self.dims.y) as usize;
        base[0] as usize + base[1] as usize * row + base[2] as usize * plane
    }

    /// The cells read between, from the first of eight.
    #[inline(always)]
    fn between(&self, index: usize, share: [f32; 3]) -> Cell {
        let row = self.dims.x as usize;
        let plane = (self.dims.x * self.dims.y) as usize;
        let c = |offset: usize| self.cells[index + offset];
        let x00 = c(0).lerp(c(1), share[0]);
        let x10 = c(row).lerp(c(row + 1), share[0]);
        let x01 = c(plane).lerp(c(plane + 1), share[0]);
        let x11 = c(plane + row).lerp(c(plane + row + 1), share[0]);
        x00.lerp(x10, share[1]).lerp(x01.lerp(x11, share[1]), share[2])
    }

    /// [`Smoothed::shift`] at the points of the surface below four voxels
    /// along X from `first`, given their six neighbours in
    /// `FieldRegion::neighbours`' order and their values, for those whose
    /// bit is set in `lanes` and not in `settled` and where the field has a
    /// way it faces: the shifts and those lanes, or nothing if there are
    /// none. To the bits [`Further::write`] has, a voxel at a time.
    ///
    /// # Safety
    ///
    /// None of its own: SSE2 is part of x86-64, and every load is of a slice
    /// that was bounds checked.
    #[cfg(target_arch = "x86_64")]
    #[inline]
    pub(crate) unsafe fn shift_four(
        &self,
        six: [std::arch::x86_64::__m128; 6],
        first: IVec3,
        value: std::arch::x86_64::__m128,
        settled: std::arch::x86_64::__m128,
        lanes: i32,
    ) -> Option<(std::arch::x86_64::__m128, std::arch::x86_64::__m128)> {
        use std::arch::x86_64::*;
        // SAFETY: as the function's own note says.
        unsafe {
            let zero = _mm_setzero_ps();
            let choose = |mask: __m128, yes: __m128, no: __m128| {
                _mm_or_ps(_mm_and_ps(mask, yes), _mm_andnot_ps(mask, no))
            };
            // `if v < low { low } else if v > high { high } else { v }`
            let hold = |v: __m128, low: __m128, high: __m128| {
                choose(_mm_cmplt_ps(v, low), low, choose(_mm_cmpgt_ps(v, high), high, v))
            };
            let [up_x, down_x, up_y, down_y, up_z, down_z] = six;
            let (x, y, z) =
                (_mm_sub_ps(up_x, down_x), _mm_sub_ps(up_y, down_y), _mm_sub_ps(up_z, down_z));
            let squared =
                _mm_add_ps(_mm_add_ps(_mm_mul_ps(x, x), _mm_mul_ps(y, y)), _mm_mul_ps(z, z));
            let inverse = _mm_div_ps(_mm_set1_ps(1.0), _mm_sqrt_ps(squared));
            let finite =
                _mm_cmplt_ps(_mm_andnot_ps(_mm_set1_ps(-0.0), inverse), _mm_set1_ps(f32::INFINITY));
            let faces = _mm_and_ps(finite, _mm_cmpgt_ps(inverse, zero));
            let reaching = _mm_andnot_ps(settled, faces);
            let active = _mm_movemask_ps(reaching) & lanes;
            if active == 0 {
                return None;
            }
            let voxel = [
                _mm_cvtepi32_ps(_mm_setr_epi32(first.x, first.x + 1, first.x + 2, first.x + 3)),
                _mm_set1_ps(first.y as f32),
                _mm_set1_ps(first.z as f32),
            ];
            let foot = [
                _mm_sub_ps(voxel[0], _mm_mul_ps(_mm_mul_ps(x, inverse), value)),
                _mm_sub_ps(voxel[1], _mm_mul_ps(_mm_mul_ps(y, inverse), value)),
                _mm_sub_ps(voxel[2], _mm_mul_ps(_mm_mul_ps(z, inverse), value)),
            ];
            // `Smoothed::place`, along each axis.
            let smoothed = self;
            let origin = smoothed.origin.to_array();
            let mut base = [[0.0_f32; 4]; 3];
            let mut share = [[0.0_f32; 4]; 3];
            for axis in 0..3 {
                let last = _mm_set1_ps((smoothed.dims[axis] - 1) as f32);
                let grid = _mm_mul_ps(
                    _mm_sub_ps(foot[axis], _mm_set1_ps(origin[axis])),
                    _mm_set1_ps(smoothed.inverse_step),
                );
                let grid = hold(grid, zero, last);
                let cell = _mm_cvtepi32_ps(_mm_cvttps_epi32(grid));
                let before = _mm_sub_ps(last, _mm_set1_ps(1.0));
                let cell = choose(_mm_cmpgt_ps(cell, before), before, cell);
                let cell = choose(_mm_cmplt_ps(cell, zero), zero, cell);
                _mm_storeu_ps(base[axis].as_mut_ptr(), cell);
                _mm_storeu_ps(share[axis].as_mut_ptr(), _mm_sub_ps(grid, cell));
            }
            // `Smoothed::between`. Where the four read between the
            // same eight cells, as voxels side by side mostly do,
            // the cells once and each number four lanes at a time:
            // each lane's sums are the same sums in the same order.
            let first_active = active.trailing_zeros() as usize;
            let same = (0..4).all(|lane| {
                active >> lane & 1 == 0
                    || (0..3).all(|axis| base[axis][lane] == base[axis][first_active])
            });
            let [once, slope_once, twice, slope_twice] = if same {
                let index = smoothed.index([
                    base[0][first_active],
                    base[1][first_active],
                    base[2][first_active],
                ]);
                let row = smoothed.dims.x as usize;
                let plane = (smoothed.dims.x * smoothed.dims.y) as usize;
                let corner =
                    |offset: usize| _mm_loadu_ps(smoothed.cells[index + offset].as_ref().as_ptr());
                let corners = [
                    corner(0),
                    corner(1),
                    corner(row),
                    corner(row + 1),
                    corner(plane),
                    corner(plane + 1),
                    corner(plane + row),
                    corner(plane + row + 1),
                ];
                let along = [
                    _mm_loadu_ps(share[0].as_ptr()),
                    _mm_loadu_ps(share[1].as_ptr()),
                    _mm_loadu_ps(share[2].as_ptr()),
                ];
                let one = _mm_set1_ps(1.0);
                // `Vec4::lerp`: `a * (1 - t) + b * t`.
                let lerp = |a: __m128, b: __m128, t: __m128| {
                    _mm_add_ps(_mm_mul_ps(a, _mm_sub_ps(one, t)), _mm_mul_ps(b, t))
                };
                let number = |n: usize| {
                    let take = |v: __m128| {
                        let mut held = [0.0_f32; 4];
                        _mm_storeu_ps(held.as_mut_ptr(), v);
                        _mm_set1_ps(held[n])
                    };
                    let c: [__m128; 8] = std::array::from_fn(|k| take(corners[k]));
                    let x00 = lerp(c[0], c[1], along[0]);
                    let x10 = lerp(c[2], c[3], along[0]);
                    let x01 = lerp(c[4], c[5], along[0]);
                    let x11 = lerp(c[6], c[7], along[0]);
                    lerp(lerp(x00, x10, along[1]), lerp(x01, x11, along[1]), along[2])
                };
                [number(0), number(1), number(2), number(3)]
            } else {
                // A voxel at a time, and then its four numbers dealt
                // out a number to a lane.
                let mut cells = [zero; 4];
                for (lane, cell) in cells.iter_mut().enumerate() {
                    if active >> lane & 1 != 0 {
                        let index = smoothed.index([base[0][lane], base[1][lane], base[2][lane]]);
                        let read = smoothed
                            .between(index, [share[0][lane], share[1][lane], share[2][lane]]);
                        *cell = _mm_loadu_ps(read.as_ref().as_ptr());
                    }
                }
                let low = _mm_unpacklo_ps(cells[0], cells[1]);
                let high = _mm_unpacklo_ps(cells[2], cells[3]);
                let low_up = _mm_unpackhi_ps(cells[0], cells[1]);
                let high_up = _mm_unpackhi_ps(cells[2], cells[3]);
                [
                    _mm_movelh_ps(low, high),
                    _mm_movehl_ps(high, low),
                    _mm_movelh_ps(low_up, high_up),
                    _mm_movehl_ps(high_up, low_up),
                ]
            };
            // `Smoothed::shift`.
            let flat = _mm_or_ps(
                _mm_cmplt_ps(slope_once, _mm_set1_ps(FLAT)),
                _mm_cmplt_ps(slope_twice, _mm_set1_ps(FLAT)),
            );
            let first_distance = _mm_div_ps(once, slope_once);
            let combined = _mm_sub_ps(
                _mm_mul_ps(_mm_set1_ps(smoothed.first_weight), first_distance),
                _mm_div_ps(_mm_mul_ps(_mm_set1_ps(smoothed.second_weight), twice), slope_twice),
            );
            let low = choose(_mm_cmplt_ps(first_distance, zero), first_distance, zero);
            let high = choose(_mm_cmpgt_ps(first_distance, zero), first_distance, zero);
            let shift = choose(flat, zero, hold(combined, low, high));
            Some((shift, reaching))
        }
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
        let low = if first < 0.0 { first } else { 0.0 };
        let high = if first > 0.0 { first } else { 0.0 };
        if combined < low {
            low
        } else if combined > high {
            high
        } else {
            combined
        }
    }
}

/// The reach of a stamp of smoothing, in voxels: `gain` is the strength
/// times the pressure times the brush's amount of smoothing.
#[inline]
pub fn reach_voxels(gain: f32, radius_voxels: f32) -> f32 {
    REACH * gain * radius_voxels
}

/// How much of the wider smoothing a stamp of this reach has: nothing below
/// [`LEAST_REACH`], all of it from [`WHOLE_REACH`], and in between by degrees.
#[inline]
pub fn coming_in(sigma: f32) -> f32 {
    ((sigma - LEAST_REACH) / (WHOLE_REACH - LEAST_REACH)).clamp(0.0, 1.0)
}

/// The wider smoothing one stamp does, made ready before its write: the
/// smoothed copies, how much of the smoothing the stamp has, and how far it
/// may move the surface.
pub(crate) struct Further<'a> {
    smoothed: Smoothed<'a>,
    degree: f32,
    most: f32,
    /// What every move of the stamp is scaled by, so that the largest is
    /// no more than `most`: see [`scale_for`].
    scale: f32,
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
        let body = volume as *const Volume as usize;
        let here = centre / voxel_size;

        // Which way the stroke goes, where the last stamp of Smooth was the
        // last write: after any other, as a fresh scratch would have it.
        let continues = scratch.continues(volume);
        let travel = match scratch.last.replace((body, here)) {
            Some((last, was)) if last == body && continues => here - was,
            _ => Vec3::ZERO,
        };
        copy_for(volume, scratch, body, sigma, (here, travel), (lo, hi), radius / voxel_size, 1);
        let shape = scratch.kept.as_ref().expect("a kept copy").shape;
        let smoothed = shape.over(&scratch.packed);
        let scale = scale_for(&smoothed, &scratch.moves, lo, hi, displacement);
        Some(Further { smoothed, degree, most: displacement, scale })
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
        if !settled {
            // The way the field faces at the voxel, `try_normalize`'s steps,
            // and the point of the surface below it that way.
            let (x, y, z) = (up_x - down_x, up_y - down_y, up_z - down_z);
            let inverse = 1.0 / (x * x + y * y + z * z).sqrt();
            if inverse.is_finite() && inverse > 0.0 {
                let foot = Vec3::new(
                    voxel.x as f32 - x * inverse * value,
                    voxel.y as f32 - y * inverse * value,
                    voxel.z as f32 - z * inverse * value,
                );
                let shift = self.smoothed.shift(foot) * self.scale;
                let shift = if shift < -self.most {
                    -self.most
                } else if shift > self.most {
                    self.most
                } else {
                    shift
                };
                // Added to the six-neighbour blend, not put in its place.
                target += shift * self.degree;
            }
        }
        let full = (from + (target - from) * weight).clamp(INSIDE, OUTSIDE);
        super::admit(from, full, free)
    }

    /// [`Further::write`] for four voxels along X from `first`, given their
    /// six neighbours in `FieldRegion::neighbours`' order, those whose bit
    /// is set in `lanes`; what comes back for the others is not to be used.
    /// The same steps, four at a time, to the same bits, but for the reads
    /// of the cells, which are wherever each voxel's surface is.
    ///
    /// # Safety
    ///
    /// None of its own: SSE2 is part of x86-64, and every load is of a slice
    /// that was bounds checked.
    #[cfg(target_arch = "x86_64")]
    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(crate) unsafe fn write_four(
        &self,
        six: [std::arch::x86_64::__m128; 6],
        first: IVec3,
        value: std::arch::x86_64::__m128,
        from: std::arch::x86_64::__m128,
        weight: std::arch::x86_64::__m128,
        free: f32,
        lanes: i32,
    ) -> std::arch::x86_64::__m128 {
        use std::arch::x86_64::*;
        // SAFETY: as the function's own note says.
        unsafe {
            let zero = _mm_setzero_ps();
            let choose = |mask: __m128, yes: __m128, no: __m128| {
                _mm_or_ps(_mm_and_ps(mask, yes), _mm_andnot_ps(mask, no))
            };
            // `if v < low { low } else if v > high { high } else { v }`
            let hold = |v: __m128, low: __m128, high: __m128| {
                choose(_mm_cmplt_ps(v, low), low, choose(_mm_cmpgt_ps(v, high), high, v))
            };
            let [up_x, down_x, up_y, down_y, up_z, down_z] = six;
            let sum = _mm_add_ps(up_x, down_x);
            let sum = _mm_add_ps(sum, up_y);
            let sum = _mm_add_ps(sum, down_y);
            let sum = _mm_add_ps(sum, up_z);
            let sum = _mm_add_ps(sum, down_z);
            let average = _mm_div_ps(sum, _mm_set1_ps(6.0));
            let mut settled = _mm_or_ps(
                _mm_cmpeq_ps(value, _mm_set1_ps(INSIDE)),
                _mm_cmpeq_ps(value, _mm_set1_ps(OUTSIDE)),
            );
            for next in six {
                settled = _mm_and_ps(settled, _mm_cmpeq_ps(next, value));
            }
            let mut target = average;
            if _mm_movemask_ps(settled) & lanes != lanes {
                // Most fours are all at an end of the band with their
                // neighbours, and for those the blend is all.
                // `write`'s own steps from the shift.
                if let Some((shift, reaching)) =
                    self.smoothed.shift_four(six, first, value, settled, lanes)
                {
                    let shift = _mm_mul_ps(shift, _mm_set1_ps(self.scale));
                    let most = _mm_set1_ps(self.most);
                    let shift = hold(shift, _mm_sub_ps(zero, most), most);
                    let further = _mm_add_ps(average, _mm_mul_ps(shift, _mm_set1_ps(self.degree)));
                    target = choose(reaching, further, average);
                }
            }
            let full = _mm_add_ps(from, _mm_mul_ps(_mm_sub_ps(target, from), weight));
            let full = hold(full, _mm_set1_ps(INSIDE), _mm_set1_ps(OUTSIDE));
            if free >= 1.0 {
                full
            } else {
                _mm_add_ps(from, _mm_mul_ps(_mm_sub_ps(full, from), _mm_set1_ps(free)))
            }
        }
    }
}

/// Make ready the copy a stamp, or a frame's stamps, at `here` reaches
/// with: the kept one, or the next one if it is whole, or a new one. `lo` to
/// `hi` is the voxel box written, `travel` the way the stroke went at the
/// last stamp, in voxels, `extent` the brush's radius in voxels and
/// `stamps` how many stamps the copy serves now. It is in
/// `scratch.packed`, read as `scratch.kept`'s shape says.
#[allow(clippy::too_many_arguments)]
fn copy_for(
    volume: &Volume,
    scratch: &mut ReachScratch,
    body: usize,
    sigma: f32,
    (here, travel): (Vec3, Vec3),
    (lo, hi): (IVec3, IVec3),
    extent: f32,
    stamps: u32,
) {
    // The point of the surface below a voxel the stamp moves is no
    // further from it than the band is wide, and a voxel past the band
    // moves only beside one in it.
    let foot = IVec3::splat(NARROW_BAND as i32 + 2);
    let (need_lo, need_hi) = (lo - foot, hi + foot);
    scratch.smoothing = true;
    // The copy the last stamps used, where it is of this body at this
    // reach, covers this stamp's box, has served fewer than `KEPT_FOR`
    // and nothing but those stamps has written the field since it was
    // made. The body is told by where it is and by its count of writes.
    let generation = volume.field_generation();
    let fits =
        |serves: (IVec3, IVec3)| need_lo.cmpge(serves.0).all() && need_hi.cmple(serves.1).all();
    // A next copy of another body or reach, or after a write that was
    // not these stamps', is of nothing this stroke wants.
    if scratch.next.as_ref().is_some_and(|next| {
        next.body != body || next.sigma != sigma.to_bits() || next.written != generation
    }) {
        scratch.next = None;
    }
    let usable = scratch.kept.as_ref().is_some_and(|kept| {
        kept.body == body
            && kept.sigma == sigma.to_bits()
            && kept.written == generation
            && kept.used < KEPT_FOR
            && fits(kept.serves)
    });
    if usable && let Some(kept) = &mut scratch.kept {
        kept.used += stamps;
    } else if let Some(next) =
        scratch.next.take_if(|next| next.shape.is_some() && fits(next.serves))
    {
        // The next copy is whole and serves this stamp: it is the kept
        // one now.
        std::mem::swap(&mut scratch.packed, &mut scratch.next_packed);
        std::mem::swap(&mut scratch.moves, &mut scratch.next_moves);
        scratch.kept = Some(Kept {
            body,
            sigma: sigma.to_bits(),
            serves: next.serves,
            written: generation,
            used: stamps,
            shape: next.shape.expect("a whole copy"),
        });
    } else {
        // A new copy, now, of this stamp's box and as far again ahead
        // along the stroke as the next stamps will want, by the way it
        // last went. What was being made of the next is lost with the
        // working memory this takes.
        scratch.next = None;
        let serves = ahead_of(need_lo, need_hi, travel, extent);
        let anchor = here.round().as_ivec3();
        let shape = Shape::of(&smoothed(volume, anchor, serves.0, serves.1, sigma, false, scratch));
        scratch.kept = Some(Kept {
            body,
            sigma: sigma.to_bits(),
            serves,
            written: generation,
            used: stamps,
            shape,
        });
    }
    let used = scratch.kept.as_ref().map_or(KEPT_FOR, |kept| kept.used);
    make_next(volume, scratch, body, sigma, used, (here, travel), (need_lo, need_hi), extent);
}

/// The box a copy made for a stamp needing `need_lo` to `need_hi` serves:
/// that, and as far again ahead as [`AHEAD`] times the last stamp's
/// `travel`, held to `extent`, the brush's radius in voxels.
///
/// Not more on every side for a stroke that bends. With a stamp's travel
/// added all round, a stroke over a ball four radii across made a copy
/// whole at a stamp only at its start, where it had made one every few
/// stamps; but every copy was bigger, and the stamps that finished one
/// cost more than that saved (`examples/stroke_work.rs`, 95th percentile of
/// the 8 mm brush 181 ms of a core against 151 to 158).
fn ahead_of(need_lo: IVec3, need_hi: IVec3, travel: Vec3, extent: f32) -> (IVec3, IVec3) {
    let ahead = (travel * AHEAD).clamp(Vec3::splat(-extent), Vec3::splat(extent));
    (
        need_lo + ahead.min(Vec3::ZERO).floor().as_ivec3(),
        need_hi + ahead.max(Vec3::ZERO).ceil().as_ivec3(),
    )
}

/// A part of the next copy, at the stamp that has used the kept one `used`
/// times. The kept copy serves [`KEPT_FOR`] stamps; the next is begun at
/// the first of them that knows which way the stroke is going (not the
/// first of a stroke), for where the stroke will be when it is wanted,
/// read from the field a share a stamp over all of them but the last, and
/// blurred at the last. So no stamp makes a whole copy while the stroke
/// goes on in a line, but the first two of a stroke and one where it has
/// bent out of the box the copy was made for: over a ball four radii
/// across, four or five whole copies to a stroke of twelve stamps
/// (`examples/stroke_work.rs`, counted while it was being made).
///
/// Made from the field as these stamps leave it, a part a stamp, so a
/// next copy is of a field one to five stamps old when it is taken.
#[allow(clippy::too_many_arguments)]
fn make_next(
    volume: &Volume,
    scratch: &mut ReachScratch,
    body: usize,
    sigma: f32,
    used: u32,
    (here, travel): (Vec3, Vec3),
    (need_lo, need_hi): (IVec3, IVec3),
    extent: f32,
) {
    // Begun at the first stamp of a kept copy that knows which way the
    // stroke is going: not the first of a stroke, which does not.
    if scratch.next.is_none() && used < KEPT_FOR && travel != Vec3::ZERO {
        // Where the stroke will be when the kept copy is spent, if it goes
        // on as it went.
        let stamps = (KEPT_FOR + 1 - used) as f32;
        let shift = (travel * stamps).round().as_ivec3();
        let serves = ahead_of(need_lo + shift, need_hi + shift, travel, extent);
        let anchor = (here + travel * stamps).round().as_ivec3();
        let plan = Plan::new(anchor, serves.0, serves.1, sigma);
        scratch.means.clear();
        scratch.means.resize(plan.count, 0.0);
        scratch.next = Some(Next {
            body,
            sigma: sigma.to_bits(),
            serves,
            written: volume.field_generation(),
            plan,
            begun: used,
            gathered: 0,
            shape: None,
        });
    }
    let Some(next) = &mut scratch.next else { return };
    if next.shape.is_some() {
        return;
    }
    // Read a share of the field at each stamp from the one it was begun at
    // to the last but one of the kept copy's, and the rest, with the blur,
    // at its last.
    let slabs = next.plan.dims.z as usize;
    let to = if used >= KEPT_FOR {
        slabs
    } else {
        let parts = (KEPT_FOR - next.begun) as usize;
        let done = (used - next.begun + 1) as usize;
        (slabs * done / parts.max(1)).clamp(next.gathered, slabs)
    };
    if to > next.gathered {
        gather(volume, &next.plan, false, &mut scratch.means, next.gathered..to);
        next.gathered = to;
    }
    if used >= KEPT_FOR {
        let made = finish(
            &next.plan,
            &scratch.means,
            (&mut scratch.once, &mut scratch.twice),
            (&mut scratch.spare_once, &mut scratch.spare_twice),
            (&mut scratch.next_packed, &mut scratch.next_moves),
        );
        next.shape = Some(made);
    }
}

/// The grid and the kernels of a copy, worked out before any of it is read.
#[derive(Debug)]
struct Plan {
    step: i32,
    every: i32,
    first: Vec<f32>,
    second: Vec<f32>,
    reach: i32,
    dims: IVec3,
    base: IVec3,
    count: usize,
}

impl Plan {
    /// The copy round the voxel box `need_lo` to `need_hi`, reaching `sigma`
    /// voxels, on a grid anchored at `anchor`: see [`smoothed`].
    fn new(anchor: IVec3, need_lo: IVec3, need_hi: IVec3, sigma: f32) -> Plan {
        // The cell, and the Gaussians' widths in cells: the second is the
        // first twice over, a Gaussian as wide again by the root of two.
        // Never a cell of one voxel: a grid as fine as the field, round a
        // brush of a dozen voxels, was 140,000 cells, forty times the stamp
        // it served (measured, `examples/smooth_reach.rs cost`), for a reach
        // so short that it is only coming in.
        let step = ((sigma / CELLS_ACROSS).round() as i32).max(2);
        // Every row of a cell's voxels is read for a small cell, and for a
        // large one every second or fourth along Y and Z: see `gather`.
        let every = match step {
            0..=3 => 1,
            4..=7 => 2,
            _ => 4,
        };
        let step = (step / every) * every;
        let width = sigma / step as f32;
        let first = gaussian(width);
        let second = gaussian(width * std::f32::consts::SQRT_2);
        let reach = (second.len() / 2) as i32;
        // The cells read: the box's, with one more each side for the reads
        // between cells. Their gradients read two cells further, and the
        // blurs of those read the kernel's half width further again.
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
        Plan { step, every, first, second, reach, dims, base, count }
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
    let plan = Plan::new(anchor, need_lo, need_hi, sigma);
    scratch.means.clear();
    scratch.means.resize(plan.count, 0.0);
    gather(volume, &plan, before, &mut scratch.means, 0..plan.dims.z as usize);
    let shape = finish(
        &plan,
        &scratch.means,
        (&mut scratch.once, &mut scratch.twice),
        (&mut scratch.spare_once, &mut scratch.spare_twice),
        (&mut scratch.packed, &mut scratch.moves),
    );
    shape.over(&scratch.packed)
}

/// Blur the cells' means of `plan` twice, into `once` and `twice`, and pack
/// the blurs and their gradients into `packed`, with each cell's move into
/// `moves`: how to read them comes back.
fn finish(
    plan: &Plan,
    means: &[f32],
    (once, twice): (&mut Vec<f32>, &mut Vec<f32>),
    (spare_once, spare_twice): (&mut Vec<f32>, &mut Vec<f32>),
    (packed, moves_out): (&mut Vec<Cell>, &mut Vec<f32>),
) -> Shape {
    let Plan { step, every, ref first, ref second, reach, dims, base, count } = *plan;
    let parallel = count >= PARALLEL_CELLS;
    let means = &means[..count];
    if parallel {
        rayon::join(
            || blur(means, once, dims, first, spare_once, reach, parallel),
            || blur(means, twice, dims, second, spare_twice, reach, parallel),
        );
    } else {
        blur(means, once, dims, first, spare_once, reach, parallel);
        blur(means, twice, dims, second, spare_twice, reach, parallel);
    }

    // The two blurs and their gradients in voxels, over the cells read. The
    // gradients by differences across four cells and not two, which are
    // right to the fourth power of the cell over the blur's width and not
    // the second: a gradient a little short at the surface is a distance a
    // little long, by a share that is not the same for the two blurs, and
    // that would undo the cancelling.
    let once = &once[..count];
    let twice = &twice[..count];
    let skip = (2 + reach) as usize;
    let inner = dims - IVec3::splat(2 * skip as i32);
    let inner_count = (inner.x * inner.y * inner.z) as usize;
    packed.resize(inner_count, Vec4::ZERO);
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
    let cells = &mut packed[..inner_count];
    if parallel {
        cells.par_chunks_mut(inner_plane).enumerate().for_each(pack);
    } else {
        cells.chunks_mut(inner_plane).enumerate().for_each(pack);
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
    let every_f = every as f32;
    let (spread_once, spread_twice) = (spread(first), spread(second));
    let second_weight = (alike + spread_once) / (spread_twice - spread_once);
    let first_weight = 1.0 + second_weight;
    moves(means, &packed[..inner_count], dims, skip, first_weight, second_weight, moves_out);
    let inner_base = base + IVec3::splat(skip as i32 * step);
    Shape {
        // The middle of the voxels read of a cell: of all of them along X,
        // and of the rows read along Y and Z.
        origin: inner_base.as_vec3()
            + Vec3::new((step_f - 1.0) * 0.5, (step_f - every_f) * 0.5, (step_f - every_f) * 0.5),
        first_weight,
        second_weight,
        inverse_step: 1.0 / step_f,
        dims: inner,
    }
}

/// The mean of a cell, in voxels, nearer the surface than which the cell is
/// taken to hold some of it, for [`moves`].
const NEAR: f32 = 1.5;

/// For each cell of `packed` that holds some of the surface, how far
/// [`Smoothed::shift`] would move that surface, into `out`; nought for the
/// rest. Worked out at the cell's middle: the shift there, less the cell's
/// own distance from the surface, which its mean is near enough to.
fn moves(
    means: &[f32],
    packed: &[Cell],
    dims: IVec3,
    skip: usize,
    first_weight: f32,
    second_weight: f32,
    out: &mut Vec<f32>,
) {
    out.clear();
    out.resize(packed.len(), 0.0);
    let inner = dims - IVec3::splat(2 * skip as i32);
    let (row, plane) = (dims.x as usize, (dims.x * dims.y) as usize);
    let mut at = 0;
    for z in 0..inner.z as usize {
        for y in 0..inner.y as usize {
            for x in 0..inner.x as usize {
                let mean = means[(x + skip) + (y + skip) * row + (z + skip) * plane];
                let [once, slope_once, twice, slope_twice] = packed[at].to_array();
                if mean.abs() < NEAR && slope_once >= FLAT && slope_twice >= FLAT {
                    let first = once / slope_once - mean;
                    let combined = first_weight * (once / slope_once)
                        - second_weight * twice / slope_twice
                        - mean;
                    out[at] = combined.clamp(first.min(0.0), first.max(0.0)).abs();
                }
                at += 1;
            }
        }
    }
}

/// What a stamp's moves are scaled by: one, or `most` over the largest move
/// of a cell whose middle is in the voxel box `lo` to `hi`, if that is more.
///
/// Scaled and not cut off. A move cut off at `most` is the same move for all
/// of a form much smaller than the reach, which the stamp then carries in
/// as it is, and a stroke of a large Smooth over knobs on a ball sank each
/// knob whole into the ball, a flat disc with a ring round it where the
/// knob had met the ball; three clicks of Smooth all over at full strength
/// did the same to every knob (`a_long_smooth_stroke_to_look_at` in
/// `hani-gpu`'s offscreen tests, looked at). Scaled, the knob comes down as
/// the smoothing would take it, its top fastest, and the bump table's
/// passes were the same in every row (`examples/smooth_reach.rs`).
fn scale_for(smoothed: &Smoothed, moves: &[f32], lo: IVec3, hi: IVec3, most: f32) -> f32 {
    let dims = smoothed.dims;
    let cell = |voxel: IVec3, up: bool| -> IVec3 {
        let at = (voxel.as_vec3() - smoothed.origin) * smoothed.inverse_step;
        let at = if up { at.ceil() } else { at.floor() };
        at.as_ivec3().clamp(IVec3::ZERO, dims - IVec3::ONE)
    };
    let (from, to) = (cell(lo, true), cell(hi, false));
    let mut largest: f32 = 0.0;
    for z in from.z..=to.z {
        for y in from.y..=to.y {
            if from.x <= to.x {
                let start = (from.x + y * dims.x + z * dims.x * dims.y) as usize;
                let end = start + (to.x - from.x) as usize;
                for &moved in &moves[start..=end] {
                    largest = largest.max(moved);
                }
            }
        }
    }
    if largest > most { most / largest } else { 1.0 }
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
/// the voxels from `base + (i, j, k) * step` for `step` each way, every
/// voxel along X and every `every`th row along Y and Z.
///
/// Not fewer rows than that. Rows half a cell apart, read every voxel of
/// them, made a cell that rounded less across its rows than along them, and
/// a ball under the largest brush came in 2.4 voxels in three passes; two
/// voxels along each axis, half a cell apart, read too far apart to see the
/// band, six voxels deep, cross between them, and the surface along a long
/// stroke of the largest brush came out more than a voxel uneven (both
/// `examples/smooth_reach.rs terrace`, `docs/PERFORMANCE.md`).
///
/// A brick at a time, so that the brick map is asked once a brick and not
/// once a voxel, and a brick that holds one value is not read at all. A
/// slab of cells at a time, across the cores when there are enough: the
/// slabs hold disjoint voxels.
fn gather(
    volume: &Volume,
    plan: &Plan,
    before: bool,
    sums: &mut [f32],
    slabs: std::ops::Range<usize>,
) {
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
        let first = lo + (from - lo).rem_euclid(every);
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
                                let z_first = from.z + (base.z - from.z).rem_euclid(every);
                                let y_first = y0 + (base.y - y0).rem_euclid(every);
                                for z in (z_first..=to.z).step_by(every as usize) {
                                    for y in (y_first..=y1).step_by(every as usize) {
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
    // Across the cores when there is enough to read: one pass, and the
    // reading is most of what a large copy costs.
    let first = slabs.start;
    let part = &mut sums[slabs.start * plane..slabs.end * plane];
    let reads = part.len() * step as usize * (across * across) as usize;
    if plan.count >= PARALLEL_CELLS || reads >= PARALLEL_READS {
        part.par_chunks_mut(plane).enumerate().for_each(|(z, slab)| fill((z + first, slab)));
    } else {
        part.chunks_mut(plane).enumerate().for_each(|(z, slab)| fill((z + first, slab)));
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
fn blur(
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

/// The brush the whole-body smoothing is, in voxels of radius: a click is a
/// stamp of Smooth this size laid everywhere at once, at the click's
/// strength and with no falloff, so that at full strength it reaches
/// [`REACH`] times this, 9.6 voxels. The wider smoothing comes in from a
/// strength of about a fifth ([`LEAST_REACH`] over the reach at full) and is
/// whole from under a third ([`WHOLE_REACH`] over it); below a fifth a click
/// is the six neighbours' blend alone. A click is meant to be clicked again: it takes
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
        let foot = IVec3::splat(NARROW_BAND as i32 + 2);

        // One scale for the whole body, so that the largest move of any
        // piece is no more than `most` and no piece's is cut off: see
        // `scale_for`. A scale for each piece would meet the next piece's
        // at a seam. Each piece's copy is made twice for it, once here.
        let t0 = std::time::Instant::now(); // TEMP
        let mut scale: f32 = 1.0;
        if degree > 0.0 {
            for piece in &pieces {
                let lo = *piece * side;
                let hi = lo + IVec3::splat(side - 1);
                let anchor = lo + IVec3::splat(side / 2);
                let shape = Shape::of(&smoothed(
                    self,
                    anchor,
                    lo - foot,
                    hi + foot,
                    sigma,
                    false,
                    &mut scratch,
                ));
                let made = shape.over(&scratch.packed);
                scale = scale.min(scale_for(&made, &scratch.moves, lo, hi, most));
            }
        }

        let t1 = std::time::Instant::now(); // TEMP
        let mut copies = 0.0; // TEMP
        self.begin_stroke();
        for piece in &pieces {
            let lo = *piece * side;
            let hi = lo + IVec3::splat(side - 1);
            self.snapshot_before(lo, hi, &mut region);
            let tc = std::time::Instant::now(); // TEMP
            let further = (degree > 0.0).then(|| {
                let anchor = lo + IVec3::splat(side / 2);
                let shape = Shape::of(&smoothed(
                    self,
                    anchor,
                    lo - foot,
                    hi + foot,
                    sigma,
                    true,
                    &mut scratch,
                ));
                Further { smoothed: shape.over(&scratch.packed), degree, most, scale }
            });
            copies += tc.elapsed().as_secs_f64(); // TEMP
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
        let t2 = std::time::Instant::now(); // TEMP
        if let Some((low, high)) = self.world_bounds() {
            let (lo, hi) = self.voxel_bounds(low, high);
            self.carry_paint_onto_new_surface(lo, hi);
        }
        eprintln!("TIMES scale {:.0} write {:.0} (copies {:.0}) carry {:.0}", (t1-t0).as_secs_f64()*1e3, (t2-t1).as_secs_f64()*1e3, copies*1e3, t2.elapsed().as_secs_f64()*1e3); // TEMP
        SmoothedAllOver { edit: self.end_stroke(), pieces: pieces.len() }
    }
}

#[cfg(test)]
mod frame_tests;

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

    /// A stroke as [`pass`] lays one, along Z over the top `aside` voxels to
    /// one side of the middle, by frames of `frame` stamps where there is a
    /// frame (the stroke's last as short as it comes) and stamp by stamp
    /// where there is not: each stamp's pressure `pressure` of its index, and
    /// mirrored across the middle in X if `mirrored`.
    #[allow(clippy::too_many_arguments)]
    fn pass_by_frames(
        volume: &mut Volume,
        centre: Vec3,
        ball: f32,
        brush: &Brush,
        frame: Option<usize>,
        pressure: &dyn Fn(usize) -> f32,
        mirrored: bool,
        aside: f32,
    ) {
        let mut scratch = BrushScratch::new();
        scratch.smooth_by_frames(frame.is_some());
        let spacing = brush.spacing(1.0);
        let half_length = 2.0 * brush.radius;
        let steps = (2.0 * half_length / spacing).round() as i32;
        let symmetry =
            if mirrored { crate::brush::Symmetry::X } else { crate::brush::Symmetry::OFF };
        for step in 0..=steps {
            let angle = (-half_length + step as f32 * spacing) / ball;
            let towards = Vec3::new(aside / ball, angle.cos(), angle.sin()).normalize();
            let point = centre + towards * out_along(volume, centre, towards);
            let stamp = Stamp::new(point, volume.gradient_world(point), BrushDirection::Add)
                .with_pressure(pressure(step as usize));
            brush.apply_symmetric(volume, &stamp, symmetry, centre, &mut scratch);
            if let Some(frame) = frame
                && ((step as usize + 1).is_multiple_of(frame) || step == steps)
            {
                scratch.finish_frame(volume);
            }
        }
    }

    /// How far apart two fields' surfaces are, in voxels, at most, over the
    /// rays from `centre` through a grid on the top of the ball.
    fn apart(one: &Volume, other: &Volume, centre: Vec3) -> f32 {
        let mut most: f32 = 0.0;
        for i in -12..=12 {
            for k in -12..=12 {
                let towards = Vec3::new(i as f32 * 0.04, 1.0, k as f32 * 0.04).normalize();
                most = most.max(
                    (out_along(one, centre, towards) - out_along(other, centre, towards)).abs(),
                );
            }
        }
        most
    }

    /// The wider move made once a frame comes to what it came to stamp by
    /// stamp: over a bump, two passes, in frames of one, three (seventeen
    /// stamps: the stroke's last frame is two) and eight; and a ball's shrink.
    /// A frame's first stamp is made whole, so a frame of one stamp is the
    /// stamp to the bit. Measured, in release: by frames of three and eight
    /// the surfaces at most 0.174 and 0.220 voxels apart, of the 4.57 the
    /// stroke moved the bump's top, and the plain balls 0.043 and 0.059.
    #[test]
    fn a_frame_moves_the_surface_as_its_stamps_did() {
        let across = 10.0;
        let ball_radius = 60.0;
        let brush = smooth(1.5 * across, 0.8);
        let full = |_: usize| 1.0;
        let run = |frame: Option<usize>, bump: bool| {
            let (mut volume, centre) = ball(ball_radius, bump.then_some(across));
            for _ in 0..2 {
                pass_by_frames(&mut volume, centre, ball_radius, &brush, frame, &full, false, 0.0);
            }
            (volume, centre)
        };
        let (stamped, centre) = run(None, true);
        let (plain_stamped, _) = run(None, false);
        let (start, _) = ball(ball_radius, Some(across));
        for frame in [1, 3, 8] {
            let (framed, _) = run(Some(frame), true);
            let (plain_framed, _) = run(Some(frame), false);
            let surface = apart(&stamped, &framed, centre);
            let shrink = apart(&plain_stamped, &plain_framed, centre);
            let moved = apart(&start, &stamped, centre);
            assert!(moved > 4.0, "the stroke moved the bump {moved}");
            if frame == 1 {
                assert_eq!(surface, 0.0, "a frame of one stamp is not the stamp");
                assert_eq!(shrink, 0.0, "a frame of one stamp is not the stamp");
            }
            assert!(surface < 0.25, "by frames of {frame} the surface is {surface} off");
            assert!(shrink < 0.1, "by frames of {frame} a plain ball is {shrink} off");
        }
    }

    /// One stamp, by itself a frame, is the stamp: the first of a frame is
    /// made whole.
    #[test]
    fn a_single_dab_by_frames_is_the_stamp() {
        let ball_radius = 60.0;
        let brush = smooth(15.0, 0.8);
        let (start, centre) = ball(ball_radius, Some(10.0));
        let dab = |frames: bool| {
            let mut volume = start.shape_only();
            let mut scratch = BrushScratch::new();
            scratch.smooth_by_frames(frames);
            let point = centre + Vec3::Y * out_along(&volume, centre, Vec3::Y);
            let stamp = Stamp::new(point, volume.gradient_world(point), BrushDirection::Add);
            brush.apply(&mut volume, &stamp, &mut scratch);
            scratch.finish_frame(&mut volume);
            volume
        };
        let (stamped, framed) = (dab(false), dab(true));
        let (off, moved) = (apart(&stamped, &framed, centre), apart(&start, &stamped, centre));
        assert!(moved > 0.5, "the dab moved the bump {moved}");
        assert_eq!(off, 0.0, "the dab by a frame is {off} off");
    }

    /// A stroke and its mirror twin, each a group of its own with a copy of
    /// its own: the two sides move alike, and as they did stamp by stamp.
    /// Measured: 0.045 voxels from the stroke stamp by stamp, and the twins
    /// 0.033 apart (0.013 stamp by stamp: the first stamp of a frame is
    /// made whole and its twin is kept for the frame's end).
    #[test]
    fn a_mirrored_stroke_by_frames_moves_both_sides_alike() {
        let ball_radius = 60.0;
        let brush = smooth(15.0, 0.8);
        let full = |_: usize| 1.0;
        let run = |frame: Option<usize>| {
            let (mut volume, centre) = ball(ball_radius, Some(10.0));
            pass_by_frames(&mut volume, centre, ball_radius, &brush, frame, &full, true, 20.0);
            (volume, centre)
        };
        let (stamped, centre) = run(None);
        let (framed, _) = run(Some(4));
        let side = |volume: &Volume, sign: f32| {
            let mut most: f32 = 0.0;
            for k in -10..=10 {
                let towards = Vec3::new(sign * 0.33, 1.0, k as f32 * 0.05).normalize();
                let mirror = Vec3::new(-towards.x, towards.y, towards.z);
                most = most.max(
                    (out_along(volume, centre, towards) - out_along(volume, centre, mirror)).abs(),
                );
            }
            most
        };
        let off = apart(&stamped, &framed, centre);
        assert!(off < 0.1, "the mirrored stroke by frames is {off} off");
        let (twins, stamp_by_stamp) = (side(&framed, 1.0), side(&stamped, 1.0));
        assert!(twins < 0.06, "the twins are {twins} apart, {stamp_by_stamp} stamp by stamp");
    }

    /// A pen pressing harder and softer from stamp to stamp within a frame:
    /// one reach for the frame, the mean of its stamps' by how much each
    /// moves, and each stamp's weight its own. Measured: 0.30 voxels apart
    /// of the 4.01 the stroke moved the bump's top, the furthest of these;
    /// stamp by stamp each stamp has a copy at its own reach.
    #[test]
    fn a_pen_whose_pressure_changes_along_a_frame() {
        let ball_radius = 60.0;
        let brush = smooth(15.0, 0.8);
        let pressing = |index: usize| [0.35, 1.0, 0.6, 0.9][index % 4];
        let run = |frame: Option<usize>| {
            let (mut volume, centre) = ball(ball_radius, Some(10.0));
            for _ in 0..2 {
                pass_by_frames(
                    &mut volume,
                    centre,
                    ball_radius,
                    &brush,
                    frame,
                    &pressing,
                    false,
                    0.0,
                );
            }
            (volume, centre)
        };
        let (stamped, centre) = run(None);
        let (framed, _) = run(Some(4));
        let (start, _) = ball(ball_radius, Some(10.0));
        let (off, moved) = (apart(&stamped, &framed, centre), apart(&start, &stamped, centre));
        assert!(moved > 3.5, "the stroke moved the bump {moved}");
        assert!(off < 0.4, "the stroke by frames is {off} off");
    }

    #[test]
    fn the_wider_smoothing_comes_in_by_degrees_and_only_past_its_least() {
        assert_eq!(coming_in(0.0), 0.0);
        assert_eq!(coming_in(LEAST_REACH), 0.0);
        assert_eq!(coming_in(WHOLE_REACH), 1.0);
        assert_eq!(coming_in(50.0), 1.0);
        let mut was = 0.0;
        for step in 0..=200 {
            let now = coming_in(step as f32 * 0.02);
            let most = 0.02 / (WHOLE_REACH - LEAST_REACH) + 1e-5;
            assert!(now >= was && now - was <= most, "a step at {step}");
            was = now;
        }
        // The brush the application opens with, 3 mm at 0.4 on a voxel of
        // 0.25 mm, has the whole of it; at 0.1 a 3 mm brush has none, at
        // 0.25 mm or at 0.1 mm.
        assert_eq!(coming_in(reach_voxels(0.4, 12.0)), 1.0);
        assert_eq!(coming_in(reach_voxels(0.1, 12.0)), 0.0);
        assert_eq!(coming_in(reach_voxels(0.1, 30.0)), 0.0);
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

    /// A flat surface stamped sixty times over one place at 0.8 stays where
    /// it was: under a tenth of a voxel everywhere. Under five hundredths
    /// until the six neighbours' blend was kept under the wider smoothing
    /// and the reach made 0.6 of the radius: then 0.057, against 0.033 with
    /// the blend kept at the reach of half, and 0.004 for the old brush. The
    /// grid's own error, which grows with the reach; sixty stamps on one
    /// place is far more than a stroke lays.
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
        assert!(most < 0.1, "the plane moved {most} voxels");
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
    /// old brush, the same two passes with the wider smoothing turned off,
    /// left 2,364 of 17,160 band voxels here off one by more than a tenth;
    /// this leaves under one in ten (784 of 16,701 when it was written).
    /// It left fewer before the six neighbours' blend was kept under the
    /// wider smoothing (686 of 16,663 with the law of the reach before;
    /// round two's two in a hundred), and that blend is what makes the
    /// sharpest edges go first.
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
        assert!(off * 10 < band, "{off} of {band} band voxels are off one by more than a tenth");
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(24))]

        /// A stamp of Smooth moves no voxel further than toward the mean of
        /// its neighbours and then a stamp's most: the blend and the wider
        /// move added to it, and nothing of its own. For any strength,
        /// radius, pressure and place on a bumped ball. It said "or,
        /// whichever is further" until round four, true while the wider move
        /// took the blend's place and not since it was added to it (round
        /// three); the cases it drew had passed by chance.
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
                        let bound = (average - was).abs() + most + 1e-4;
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

    /// The blur `blur` stands for, a cell and a tap at a time with every
    /// read held to its line.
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

        /// The cells kept are the plain blur's to the bit, for any grid and
        /// any width, with rows that hold one value among the rest.
        #[test]
        fn the_blur_is_the_plain_blur(
            x in 0_i32..10,
            y in 0_i32..10,
            z in 0_i32..10,
            more in 0_i32..3,
            width in 0.6_f32..4.0,
            seed in 0_u32..1000,
            parallel in proptest::bool::ANY,
        ) {
            let kernel = gaussian(width);
            let keep = (kernel.len() / 2) as i32 + more;
            let dims = IVec3::new(x, y, z) + IVec3::splat(2 * keep + 1);
            let count = (dims.x * dims.y * dims.z) as usize;
            let hash = |i: u32| i.wrapping_mul(2_654_435_761) ^ seed;
            // Every third row one value, an end of the band or another.
            let input: Vec<f32> = (0..count)
                .map(|i| {
                    let line = (i / dims.x as usize) as u32;
                    if hash(line) % 3 == 0 {
                        [INSIDE, OUTSIDE, 1.25][(hash(line) / 3 % 3) as usize]
                    } else {
                        (hash(i as u32) % 1000) as f32 / 160.0 - 3.0
                    }
                })
                .collect();
            let mut output = Vec::new();
            let mut spare = Vec::new();
            blur(&input, &mut output, dims, &kernel, &mut spare, keep, parallel);
            let plain = blurred_plainly(&input, dims, &kernel);
            for z in keep..dims.z - keep {
                for y in keep..dims.y - keep {
                    for x in keep..dims.x - keep {
                        let at = (x + y * dims.x + z * dims.x * dims.y) as usize;
                        proptest::prop_assert!(
                            output[at].to_bits() == plain[at].to_bits(),
                            "{} against {} at {x} {y} {z}", output[at], plain[at]
                        );
                    }
                }
            }
        }
    }
}
