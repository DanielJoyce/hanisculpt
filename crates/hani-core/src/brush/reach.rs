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
//! and it also moves the surface toward a blurred copy of itself, blurred
//! over a distance set by the brush's size and by nothing else: [`REACH`] of
//! the radius. A brush whose reach is under [`LEAST_REACH`] voxels is the
//! brush it always was, to the bit.
//!
//! Two roads make the wider move. A brush that only smooths, which is what
//! Smooth is to a user, keeps its stamps and moves at the frame's end, by
//! the rule of `reach/frame.rs`: what stands on ground under the brush comes
//! down whole (issue 274). A brush of actions that smooths and does more,
//! and a press of Smooth all over, move in the write of the blend, by
//! [`Further`]. What follows holds for both but where it says which.
//!
//! The wider move is added to the blend, and does not take its place. In
//! place of it the wider move took the bulk of a knob down and left its fine
//! shape standing: the knobs under a stroke came out as pucks, with a rim
//! where the top met the side and a crease at the foot. The blend is what
//! takes the sharpest bend first.
//!
//! The copy is worked out on a coarser grid than the field, cells some
//! voxels across ([`smoothed`]), so that its cost does not grow with the
//! cube of the reach. Each cell is the mean of every voxel in it, so nothing
//! narrower than a cell is lost between them. The coarse copy is blurred by
//! a Gaussian.
//!
//! # Smooth is smooth
//!
//! Said by the maintainer on 2026-12-01, after trying the six rounds of
//! pull request 250 on a screen: "Smooth is smooth. Sharp edges and fine
//! details go away. Strength should not affect area." So:
//!
//! - **The brush's size says how far the smoothing looks, and the strength
//!   and the pen's pressure how much of it a stamp lays.** The reach was the
//!   strength times the pressure times the radius, so strength came in
//!   twice, and a harder press looked further as well as moving more. Now
//!   the target a stamp moves toward does not depend on the strength at
//!   all, and the stamp goes a share of the way there: more strength never
//!   smooths less, with nothing done to make it so.
//! - **One blur.** The surface moves toward where the blur puts it. A blur
//!   rounds everything, a ball as well as a bump on it: a Gaussian of width
//!   `σ` moves a sphere of radius `R` in by about `σ² / R` (arithmetic: the
//!   blur of a distance is the distance and `σ² / 2` of its Laplacian, which
//!   on a sphere is `2 / R`), and a smoothed thing shrinks, as it
//!   does under any smoothing brush. Until now a second blur was made and
//!   the two weighed against each other to cancel that; where the form was
//!   not large beside both blurs the weighing came out wrong, and each case
//!   of that had a rule of its own: a hold between nothing and the first
//!   blur's move, a form past the hold taken to be going, a form small
//!   beside the first blur moved whatever the second said, the large form's
//!   rounding read from the copy and taken out of it, a body with nothing
//!   large under the brush left to the blend. All of those are gone with
//!   the second blur.
//! - **Thin things thin.** A flat wall was told from a ridge by reading
//!   behind the surface and across it, and kept. A blur does not know one
//!   from the other and neither does the brush now: a wall of half the
//!   radius or less wears away under it as a ridge does. Measured with a
//!   probe for issue 274, at 0.4 and 0.8: a wall of a quarter of the radius
//!   is through in two passes at most, one of two thirds is 6.6 and 3.6
//!   voxels thick of its 8 after eight, and one as thick as the radius keeps
//!   its thickness.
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
//! blur makes only the cells that are read. A stamp of the Smooth brush is
//! the old stamp, and the wider move of all a frame's stamps is made once at
//! its end, against one copy (`reach/frame.rs`). `docs/PERFORMANCE.md` has the
//! measurements.
//!
//! # How the field moves toward it
//!
//! The field holds distances for three voxels and is clamped past them, so a
//! blurred field has a gradient well under one: written back as it is, it
//! would leave the surface in the right place and a band that no longer
//! holds distances. So the blurred copy is read only at the surface. For
//! each voxel, the point of the surface below it is the voxel moved along
//! the field's normal by the distance it holds once blended (the mean of
//! its six neighbours, in a stamp's own write; its own, at a frame's end,
//! where the blends have been made), and there the blur's value over its
//! gradient is how far the blurred surface lies from the one there now.
//! Voxels along one normal of a smooth surface move by the same amount, as
//! an inflate moves them, and the band stays a distance field there. Not
//! where the surface has a sharp edge or a corner under the stroke: see
//! what is not done in the Smooth row of `docs/STUDIO-PLAN.md`.
//!
//! The move in a stamp's own write is at most what a stamp may move the
//! surface ([`super::MAX_STAMP_VOXELS`], less for a small brush), weighted by
//! the same weight the blend has: falloff, strength, pressure, pattern, tip
//! and mask. Each voxel's own move is held to that, and no more is asked of
//! the stamp as a whole. At a frame's end the first step is held so, and
//! further ones follow where the ground is far: see `reach/frame.rs`.
//!
//! # What reads what
//!
//! The copy is made from the field before the stamp, and the normal and the
//! six neighbours are read from the stamp's own snapshot, which is the field
//! before the stamp too. A voxel holding an end of the band moves only where
//! one of its six neighbours holds something else: the claim the six
//! neighbour blend makes of the same voxels
//! ([`super::Brush::leaves_constant_alone`]), so the same voxels and bricks
//! are skipped, and for the same reason. A frame's end has a wider box than
//! its stamps' and picks its own bricks by that claim.

use std::sync::atomic::{AtomicU32, Ordering};

use glam::{IVec3, Vec3};
use rayon::prelude::*;

use crate::brick::{BRICK_DIM, Brick, BrickCoord, INSIDE, NARROW_BAND, OUTSIDE, brick_index};
use crate::region::FieldRegion;
use crate::volume::Volume;

#[cfg(target_arch = "x86_64")]
mod four;
mod frame;
mod laid;
mod press;
mod tidy;
mod way;

#[cfg(target_arch = "x86_64")]
use four::{Feet, Places, choose, hold, mix_four, shift_of_four};
pub(crate) use frame::Frame;
pub(super) use frame::Touch;
pub use laid::laid_reach;
pub(crate) use laid::{LaidScratch, laid_margin};
pub use press::{PRESS_BRUSH, PRESS_SWEEPS, SmoothedAllOver, press_gain};

/// How far a brush's smoothing reaches, as a share of its radius: the width
/// `σ` of the Gaussian, in voxels, is this times the radius.
///
/// A quarter: what the brush the application opens with reached at its own
/// strength while the reach went with the strength (0.6 of the radius at
/// full strength, so 0.24 at the 0.4 it opens at), which is the brush the
/// maintainer tried on a screen and kept. A third was tried first and is
/// more of everything: a ball of 60 voxels came in 2.8 voxels under two
/// passes of a brush of 30 at 0.4, where a blur as wide as a quarter takes
/// nine sixteenths of that from it (arithmetic: the blur takes `σ² / R`).
///
/// The Smooth brush the application opens with, 3 mm on a voxel of 0.25 mm,
/// reaches 3 voxels, and on one of 0.1 mm 7.5. A brush of 1 mm at 0.25 mm
/// reaches 1, under [`LEAST_REACH`], and is the six neighbours' blend.
pub const REACH: f32 = 0.25;

/// The least reach, in voxels, at which the wider smoothing is done at all.
/// Below it the six neighbours reach as far, and the stamp is the Smooth
/// stamp it always was, to the bit. From this to [`WHOLE_REACH`] the wider
/// smoothing comes in by degrees, so that no brush size is a step.
pub const LEAST_REACH: f32 = 1.9;

/// The reach, in voxels, from which the wider smoothing is whole.
pub const WHOLE_REACH: f32 = 2.8;

/// The width of the Gaussian in cells of the coarse grid, near enough: the
/// cell is the reach over this, rounded, and never under two voxels. Two
/// cells keeps the blur round (a Gaussian one cell wide on a cubic grid is
/// not) and the reads between the cells smooth.
const CELLS_ACROSS: f32 = 2.0;

/// How many widths of the Gaussian its kernel runs to each side. Two was
/// tried first; one and a half reads a quarter fewer cells along each axis
/// and left every row of the bump table at the passes it took
/// (`examples/smooth_reach.rs`).
const KERNEL_WIDTHS: f32 = 1.5;

/// A gradient of the blur below this is no surface: a region that holds one
/// end of the band all through, where the blur is flat. The gradient is
/// taken for this there, and the distance comes out as far as can be, the
/// way the blur's value says, and is held to what a stamp may move. A blur's
/// gradient at a surface is about `2.4 / σ`, so this is far below any reach
/// a brush can have.
const FLAT: f32 = 1.0e-3;

/// Cells in a grid below which its passes stay on one core: handing out a
/// grid of a stamp's size across the cores cost more than it saved on the
/// build machine, which is shared: each pass across the cores waits for its
/// slowest core, and on a loaded machine one of them is late. A stamp's
/// grid, a few tens of thousands of cells, stays on one core; a piece of a
/// body smoothed all over is larger and goes across them.
pub(super) const PARALLEL_CELLS: usize = 1 << 17;

/// Voxels a copy reads from the field for its cells' means, past which the
/// reading is shared out across the cores, in one pass: a brush of 128
/// voxels reads some twelve million (arithmetic), one of 12 a quarter of a
/// million.
const PARALLEL_READS: usize = 1 << 20;

/// How many stamps one copy serves, counting the one it was made for. A
/// copy is of the field as the stamps before the first of them left it,
/// read over up to five stamps (see [`make_next`]), so the last stamp moves
/// toward a smoothing of the field up to nine stamps old: a stroke's stamps
/// overlap by three quarters, and the knob profiles and the pictures were
/// looked at with it so. Three, as it was in round two, finished a copy on
/// every third stamp, and that stamp was the slow one
/// (measured: the 8 mm brush's 95th percentile 154 to 169 ms of a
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
    pub(super) means: Vec<f32>,
    /// The blur of the copy last made. The kept copy's ways are worked out
    /// from it after the copy is made ([`ReachScratch::find_ways`]), and
    /// always before the next is blurred.
    pub(super) blurred: Vec<f32>,
    /// What a pass along one axis of the blur is made in; after the blur,
    /// how far each cell is from the blurred surface ([`way::distances`]).
    pub(super) spare: Vec<f32>,
    /// The blur and its gradient, per cell, over the cells read.
    packed: Vec<Cell>,
    /// Which way the blurred surface lies from each of those cells, where
    /// the copy was made with its ways.
    ways: Vec<Way>,
    /// Which of those cells hold more material than air, where the copy was
    /// made with its ways: what a frame's end asks is joined to what
    /// (`frame/joined.rs`).
    solid: Vec<bool>,
    /// What that is worked out in.
    joined: frame::Joined,
    /// What `packed` is a copy of, while the next stamps may use it.
    kept: Option<Kept>,
    /// Where the last stamp was, in voxels, and of which body.
    last: Option<(usize, Vec3)>,
    /// The body and the stroke on it the copies and the last stamp are of:
    /// see [`ReachScratch::of_this_stroke`].
    stroke: (usize, u64),
    /// The body and its count of writes after the last stamp of Smooth: where
    /// the field is still that, the stamps since are one run, and the way the
    /// last went is the way the next goes.
    after: (usize, u64),
    /// The next copy, made a part a stamp while `kept` serves, ahead of
    /// where the stroke is going: see [`Further::of`].
    next: Option<Next>,
    /// What the next copy is made into, and then swapped with `packed` and
    /// `solid`.
    next_packed: Vec<Cell>,
    next_solid: Vec<bool>,
    /// The stamps of a frame whose wider move waits for its end, when the
    /// caller asks for that: see [`frame`].
    pub(crate) frame: Frame,
    /// Whether the stamp now being made is one of Smooth's, whose writes the
    /// copy may outlive: see [`ReachScratch::stamped`].
    pub(crate) smoothing: bool,
}

/// The next copy, while it is being made: of which body, at what reach, for
/// what box, after which write of the field, its grid, whether it is to have
/// its ways, and how much of it is made. `shape` is there once it is whole,
/// in `next_packed`.
#[derive(Debug)]
struct Next {
    body: usize,
    sigma: u32,
    serves: (IVec3, IVec3),
    written: u64,
    plan: Plan,
    ways: bool,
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
    inverse_step: f32,
    dims: IVec3,
    ways: Ways,
}

/// Whether a copy knows which way its surface lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ways {
    /// It was not asked: only the wider move at a frame's end reads them.
    NotAsked,
    /// Asked, and still to be worked out from the blur, whose grid is `skip`
    /// cells more than the copy's each way and its cells `step` voxels wide:
    /// see [`ReachScratch::find_ways`].
    Wanted {
        skip: i32,
        step: i32,
    },
    /// Asked, and the blur has no surface among the cells.
    NoSurface,
    Known,
}

impl Shape {
    fn of(smoothed: &Smoothed) -> Shape {
        Shape {
            origin: smoothed.origin,
            inverse_step: smoothed.inverse_step,
            dims: smoothed.dims,
            ways: Ways::NotAsked,
        }
    }

    /// How many cells it has.
    fn count(&self) -> usize {
        (self.dims.x * self.dims.y * self.dims.z) as usize
    }

    /// The copy in `cells`, with its `ways` where it knows them.
    fn over<'a>(self, cells: &'a [Cell], ways: &'a [Way]) -> Smoothed<'a> {
        debug_assert!(!matches!(self.ways, Ways::Wanted { .. }), "a copy read before its ways");
        let count = self.count();
        Smoothed {
            origin: self.origin,
            inverse_step: self.inverse_step,
            dims: self.dims,
            cells: &cells[..count],
            ways: if self.ways == Ways::Known { &ways[..count] } else { &[] },
            joined: &[],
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

    /// Forget what was kept for another stroke. A copy serves the stamps
    /// after the one it was made for, and a stamp moves the surface toward
    /// the copy's: so the next stroke over the same place, served by the
    /// last stroke's copy, found the surface already there and moved
    /// nothing. Clicks of a brush of 15 voxels on a ball of 40 at full
    /// strength took 0.292, 0.001, 0, 0, 0 and 0.280 voxels (the review of
    /// pull request 273). A stroke is one the body has opened
    /// ([`Volume::begin_stroke`]); stamps laid with none open are one run.
    pub(crate) fn of_this_stroke(&mut self, volume: &Volume) {
        let stroke = (volume as *const Volume as usize, volume.strokes_begun());
        if self.stroke != stroke {
            self.stroke = stroke;
            self.kept = None;
            self.next = None;
            self.last = None;
            self.frame.begins_a_stroke();
        }
    }

    /// Do `work`, the blend of a stamp that does nothing but smooth, with
    /// [`ReachScratch::find_ways`] beside it where the ways are asked for:
    /// the frame's first stamp has made the copy its end will read, and what
    /// is left of making it goes on a core of its own.
    pub(in crate::brush) fn beside_the_ways(&mut self, work: impl FnOnce() + Send) {
        if matches!(&self.kept, Some(kept) if matches!(kept.shape.ways, Ways::Wanted { .. })) {
            rayon::join(work, || self.find_ways());
        } else {
            work();
        }
    }

    /// Work out which way the kept copy's surface lies from each of its
    /// cells, if that is still to be done.
    ///
    /// Apart from the copy, for the sweeps it takes are one after another on
    /// one core (2.2 ms of a frame of a brush of 100 voxels), need only the
    /// blur, and are read first at the frame's end: a stamp has them made
    /// beside its own blend ([`ReachScratch::beside_the_ways`]).
    pub(crate) fn find_ways(&mut self) {
        let Some(kept) = &mut self.kept else { return };
        let Ways::Wanted { skip, step } = kept.shape.ways else { return };
        let inner = kept.shape.dims;
        kept.shape.ways =
            ways_of(&self.blurred, inner, (skip, step), &mut self.spare, &mut self.ways);
    }

    /// Whether nothing but Smooth's stamps has written `volume` since the
    /// last of them: the stamps are one run, and the way the last went is
    /// the way the next will.
    pub(crate) fn continues(&self, volume: &Volume) -> bool {
        self.after == (volume as *const Volume as usize, volume.field_generation())
    }
}

/// What [`Smoothed::shift_four`] makes of four voxels: their shifts, and
/// which of them have one.
#[cfg(target_arch = "x86_64")]
pub(crate) type FourShifts = (std::arch::x86_64::__m128, std::arch::x86_64::__m128);

/// One cell of the copy: the blurred field and the length of its gradient,
/// in voxels.
type Cell = [f32; 2];

/// Which way the blurred surface lies from a cell: the way out of it there,
/// a length of one or none ([`way::way`]), and how far the cell is out along
/// it, in voxels.
type Way = [f32; 4];

/// Two cells mixed, `share` of the way from `a` to `b`. Written out so that
/// [`Smoothed::shift_four`] can make the same steps four voxels at a time
/// and come to the same bits.
#[inline(always)]
fn mix<const N: usize>(a: [f32; N], b: [f32; N], share: f32) -> [f32; N] {
    std::array::from_fn(|n| a[n] * (1.0 - share) + b[n] * share)
}

/// The blurred copy of the field over a box, on a grid of cells.
pub(crate) struct Smoothed<'a> {
    /// The voxel coordinate of the middle of cell `(0, 0, 0)`.
    origin: Vec3,
    inverse_step: f32,
    dims: IVec3,
    cells: &'a [Cell],
    /// A way for each cell, or none at all: see [`Ways`].
    ways: &'a [Way],
    /// How much of a frame's wider move a surface at each cell has, or
    /// nothing where it has the whole of it at every one
    /// (`frame/joined.rs`).
    joined: &'a [[f32; 1]],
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
        let (index, share) = self.placed(point);
        self.between(self.cells, index, share)
    }

    /// The cell at a point, as [`Smoothed::at`] reads it, and the way there:
    /// none, and no distance, where the copy knows none.
    #[inline]
    fn at_with_way(&self, point: Vec3) -> (Cell, Way) {
        let (index, share) = self.placed(point);
        let way =
            if self.ways.is_empty() { [0.0; 4] } else { self.between(self.ways, index, share) };
        (self.between(self.cells, index, share), way)
    }

    /// How much of a frame's wider move the surface at a point has.
    #[inline]
    fn joined_at(&self, point: Vec3) -> f32 {
        if self.joined.is_empty() {
            return 1.0;
        }
        let (index, share) = self.placed(point);
        self.between(self.joined, index, share)[0]
    }

    /// Whether a surface in the voxels `from` to `to` has any of a frame's
    /// wider move: a voxel's foot is within the band of it, and is read
    /// between the cells round it.
    fn any_joined(&self, from: IVec3, to: IVec3) -> bool {
        if self.joined.is_empty() {
            return true;
        }
        let band = Vec3::splat(OUTSIDE + 1.0);
        let last = (self.dims - IVec3::ONE).as_vec3();
        let grid = |at: Vec3| (at - self.origin) * self.inverse_step;
        let lo = grid(from.as_vec3() - band).floor().clamp(Vec3::ZERO, last).as_ivec3();
        let hi = grid(to.as_vec3() + band).ceil().clamp(Vec3::ZERO, last).as_ivec3();
        (lo.z..=hi.z).any(|z| {
            (lo.y..=hi.y).any(|y| {
                let row = ((z * self.dims.y + y) * self.dims.x) as usize;
                let cells = &self.joined[row + lo.x as usize..=row + hi.x as usize];
                cells.iter().any(|&[share]| share > 0.0)
            })
        })
    }

    /// The first of the eight cells a point is read between, and the share
    /// of the way on to the next along each axis.
    #[inline]
    fn placed(&self, point: Vec3) -> (usize, [f32; 3]) {
        let point = point.to_array();
        let mut base = [0.0_f32; 3];
        let mut share = [0.0_f32; 3];
        for axis in 0..3 {
            (base[axis], share[axis]) = self.place(point[axis], axis);
        }
        (self.index(base), share)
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

    /// `cells`, or the ways beside them, read between from the first of eight.
    #[inline(always)]
    fn between<const N: usize>(
        &self,
        cells: &[[f32; N]],
        index: usize,
        share: [f32; 3],
    ) -> [f32; N] {
        let row = self.dims.x as usize;
        let plane = (self.dims.x * self.dims.y) as usize;
        let c = |offset: usize| cells[index + offset];
        let x00 = mix(c(0), c(1), share[0]);
        let x10 = mix(c(row), c(row + 1), share[0]);
        let x01 = mix(c(plane), c(plane + 1), share[0]);
        let x11 = mix(c(plane + row), c(plane + row + 1), share[0]);
        mix(mix(x00, x10, share[1]), mix(x01, x11, share[1]), share[2])
    }

    /// [`Smoothed::shift`] at the points of the surface below four voxels
    /// along X from `first`, given their six neighbours in
    /// `FieldRegion::neighbours`' order and what each holds (`value`: for a
    /// stamp's write, the mean of its neighbours), for those whose
    /// bit is set in `lanes` and not in `settled` and where the field has a
    /// way it faces: the shifts and those lanes, or nothing if there are
    /// none. To the bits [`Further::write`] has, a voxel at a time.
    #[cfg(target_arch = "x86_64")]
    #[inline]
    pub(crate) fn shift_four(
        &self,
        six: [std::arch::x86_64::__m128; 6],
        first: IVec3,
        value: std::arch::x86_64::__m128,
        settled: std::arch::x86_64::__m128,
        lanes: i32,
    ) -> Option<FourShifts> {
        let feet = Feet::below(six, first, value, settled, lanes)?;
        let places = self.place_four(&feet);
        Some((shift_of_four(self.cells_four(&places)), feet.reaching))
    }

    /// [`Smoothed::placed`] of four feet.
    ///
    /// Safe, as every `_four` here is: SSE2 is part of x86-64, and every
    /// load is of a slice that was bounds checked, so the `unsafe` is inside
    /// and asks nothing of the caller.
    #[cfg(target_arch = "x86_64")]
    #[inline(always)]
    fn place_four(&self, feet: &Feet) -> Places {
        use std::arch::x86_64::*;
        let origin = self.origin.to_array();
        // SAFETY: SSE2, and a store into an array of four.
        unsafe {
            let (zero, one) = (_mm_setzero_ps(), _mm_set1_ps(1.0));
            let inverse_step = _mm_set1_ps(self.inverse_step);
            let along = |axis: usize| {
                let last = _mm_set1_ps((self.dims[axis] - 1) as f32);
                let from = _mm_sub_ps(feet.foot[axis], _mm_set1_ps(origin[axis]));
                let grid = hold(_mm_mul_ps(from, inverse_step), zero, last);
                let cell = _mm_cvtepi32_ps(_mm_cvttps_epi32(grid));
                let before = _mm_sub_ps(last, one);
                let cell = choose(_mm_cmpgt_ps(cell, before), before, cell);
                let cell = choose(_mm_cmplt_ps(cell, zero), zero, cell);
                (cell, _mm_sub_ps(grid, cell))
            };
            let ((x, share_x), (y, share_y), (z, share_z)) = (along(0), along(1), along(2));
            // `Smoothed::index`, in floats: whole numbers, and exact to
            // sixteen million cells, where a copy has some tens of thousands
            // whatever the brush.
            debug_assert!(self.cells.len() < 1 << 24, "a copy too great to be placed in floats");
            let row = _mm_set1_ps(self.dims.x as f32);
            let plane = _mm_set1_ps((self.dims.x * self.dims.y) as f32);
            let index = _mm_cvttps_epi32(_mm_add_ps(
                _mm_add_ps(x, _mm_mul_ps(y, row)),
                _mm_mul_ps(z, plane),
            ));
            let mut places =
                Places { index: [0; 4], share: [share_x, share_y, share_z], same: false };
            _mm_storeu_si128(places.index.as_mut_ptr().cast(), index);
            // A lane that is not asked for reads where one that is does.
            let first = places.index[feet.active.trailing_zeros() as usize];
            let alike = _mm_castsi128_ps(_mm_cmpeq_epi32(index, _mm_set1_epi32(first)));
            places.same = _mm_movemask_ps(alike) & feet.active == feet.active;
            for lane in 0..4 {
                if feet.active >> lane & 1 == 0 {
                    places.index[lane] = first;
                }
            }
            places
        }
    }

    /// The eight of `cells`, or of the ways beside them, read between from
    /// the first of them at `index`: a slice that holds them all.
    #[cfg(target_arch = "x86_64")]
    #[inline(always)]
    fn eight<'c, const N: usize>(&self, cells: &'c [[f32; N]], index: i32) -> &'c [[f32; N]] {
        let index = index as usize;
        &cells[index..index + (self.dims.x * self.dims.y + self.dims.x) as usize + 2]
    }

    /// [`Smoothed::between`] of the cells at four places: the blur and its
    /// gradient's length, four of each. Where the four read between the same
    /// eight cells, as voxels side by side mostly do, the cells once and
    /// each number four lanes at a time; else a lane at a time, its two
    /// numbers in two places at once. The same sums in the same order
    /// either way.
    #[cfg(target_arch = "x86_64")]
    #[inline(always)]
    fn cells_four(&self, places: &Places) -> [std::arch::x86_64::__m128; 2] {
        use std::arch::x86_64::*;
        let row = self.dims.x as usize;
        let plane = (self.dims.x * self.dims.y) as usize;
        // SAFETY: SSE2, and loads of two numbers of a cell at most a plane,
        // a row and one past the first of `eight`, which holds that many.
        unsafe {
            if places.same {
                let eight = self.eight(self.cells, places.index[0]);
                let along = places.share;
                let number = |n: usize| {
                    let c = |offset: usize| _mm_set1_ps(eight.get_unchecked(offset)[n]);
                    let x00 = mix_four(c(0), c(1), along[0]);
                    let x10 = mix_four(c(row), c(row + 1), along[0]);
                    let x01 = mix_four(c(plane), c(plane + 1), along[0]);
                    let x11 = mix_four(c(plane + row), c(plane + row + 1), along[0]);
                    mix_four(mix_four(x00, x10, along[1]), mix_four(x01, x11, along[1]), along[2])
                };
                return [number(0), number(1)];
            }
            let read = |lane: usize| {
                let eight = self.eight(self.cells, places.index[lane]);
                let along = places.shares_of(lane);
                let two = |low: usize, high: usize| {
                    let cell = |at: usize| {
                        _mm_castsi128_ps(_mm_loadl_epi64(eight.as_ptr().add(at).cast()))
                    };
                    _mm_movelh_ps(cell(low), cell(high))
                };
                // Of the near plane, the rows at 0 and 1; of the far one.
                let near = mix_four(two(0, row), two(1, row + 1), along[0]);
                let far =
                    mix_four(two(plane, plane + row), two(plane + 1, plane + row + 1), along[0]);
                let planes = mix_four(_mm_movelh_ps(near, far), _mm_movehl_ps(far, near), along[1]);
                mix_four(planes, _mm_movehl_ps(planes, planes), along[2])
            };
            // Two numbers a lane, dealt out a number to a lane.
            let low = _mm_unpacklo_ps(read(0), read(2));
            let high = _mm_unpacklo_ps(read(1), read(3));
            [_mm_unpacklo_ps(low, high), _mm_unpackhi_ps(low, high)]
        }
    }

    /// [`Smoothed::between`] of the ways at four places: the way along X, Y
    /// and Z and how far, four of each. A lane at a time, its four numbers
    /// at once, and then turned about.
    #[cfg(target_arch = "x86_64")]
    #[inline(always)]
    fn ways_four(&self, places: &Places) -> [std::arch::x86_64::__m128; 4] {
        use std::arch::x86_64::*;
        let row = self.dims.x as usize;
        let plane = (self.dims.x * self.dims.y) as usize;
        // SAFETY: SSE2, and loads of a way at most a plane, a row and one
        // past the first of `eight`, which holds that many.
        unsafe {
            if self.ways.is_empty() {
                return [_mm_setzero_ps(); 4];
            }
            let read = |lane: usize| {
                let eight = self.eight(self.ways, places.index[lane]);
                let along = places.shares_of(lane);
                let c = |offset: usize| _mm_loadu_ps(eight.as_ptr().add(offset).cast());
                let x00 = mix_four(c(0), c(1), along[0]);
                let x10 = mix_four(c(row), c(row + 1), along[0]);
                let x01 = mix_four(c(plane), c(plane + 1), along[0]);
                let x11 = mix_four(c(plane + row), c(plane + row + 1), along[0]);
                mix_four(mix_four(x00, x10, along[1]), mix_four(x01, x11, along[1]), along[2])
            };
            let (mut x, mut y, mut z, mut far) = (read(0), read(1), read(2), read(3));
            _MM_TRANSPOSE4_PS(&mut x, &mut y, &mut z, &mut far);
            [x, y, z, far]
        }
    }

    /// [`Smoothed::joined_at`] at four places: a lane at a time, for only a
    /// frame with something in it that is not joined asks.
    #[cfg(target_arch = "x86_64")]
    #[inline(always)]
    fn joined_four(&self, places: &Places) -> std::arch::x86_64::__m128 {
        use std::arch::x86_64::*;
        let mut share = [[0.0_f32; 4]; 3];
        // SAFETY: SSE2, and stores into and a load of arrays of four.
        unsafe {
            for (share, along) in share.iter_mut().zip(places.share) {
                _mm_storeu_ps(share.as_mut_ptr(), along);
            }
            let joined: [f32; 4] = std::array::from_fn(|lane| {
                let along = [share[0][lane], share[1][lane], share[2][lane]];
                self.between(self.joined, places.index[lane] as usize, along)[0]
            });
            _mm_loadu_ps(joined.as_ptr())
        }
    }

    /// [`Smoothed::faced`] for four voxels, by its steps.
    #[cfg(target_arch = "x86_64")]
    #[inline(always)]
    fn faced_four(
        &self,
        shift: std::arch::x86_64::__m128,
        way: [std::arch::x86_64::__m128; 4],
        six: [std::arch::x86_64::__m128; 6],
        own: std::arch::x86_64::__m128,
    ) -> std::arch::x86_64::__m128 {
        use std::arch::x86_64::*;
        // SAFETY: SSE2.
        unsafe {
            let (zero, one) = (_mm_setzero_ps(), _mm_set1_ps(1.0));
            if self.ways.is_empty() {
                return one;
            }
            let [way_x, way_y, way_z, _] = way;
            let [up_x, down_x, up_y, down_y, up_z, down_z] = six;
            // `if (way > 0.0) == goes_in { up - own } else { own - down }`
            let goes_in = _mm_cmpgt_ps(shift, zero);
            let rise = |way: __m128, up: __m128, down: __m128| {
                let other = _mm_xor_ps(_mm_cmpgt_ps(way, zero), goes_in);
                choose(other, _mm_sub_ps(own, down), _mm_sub_ps(up, own))
            };
            let along = _mm_add_ps(
                _mm_add_ps(
                    _mm_mul_ps(rise(way_x, up_x, down_x), way_x),
                    _mm_mul_ps(rise(way_y, up_y, down_y), way_y),
                ),
                _mm_mul_ps(rise(way_z, up_z, down_z), way_z),
            );
            hold(along, zero, one)
        }
    }

    /// How far the surface through `foot`, a point on it in voxels, is from
    /// where the blur puts it, in voxels: positive where it goes in, so that
    /// the values about it grow.
    ///
    /// The blur is read as a distance, its value over its gradient: the
    /// blur of a field clamped three voxels out has a gradient well under
    /// one. That is the distance to the blurred surface only near it. Far
    /// from it, at a horn's tip, well outside its own blurred copy, it reads
    /// further than it is, and where the blur is flat its gradient is taken
    /// for the least there is and it reads as far as can be; both the right
    /// way, and a stamp moves a voxel no further than it may whatever this
    /// says ([`Further::write`]).
    #[inline]
    pub(crate) fn shift(&self, foot: Vec3) -> f32 {
        shift_of(self.at(foot))
    }

    /// How much of the way out of the blurred surface the field faces at a
    /// voxel holding `own` among its `six` neighbours
    /// (`FieldRegion::neighbours`' order), where it goes in or comes out by
    /// `shift`: one where a distance faces the blurred surface squarely,
    /// nothing where it is side on to it or faces away.
    ///
    /// The facing is what keeps a lump from becoming a needle (issue 274).
    /// A field carried a short distance against the way changes, at a
    /// voxel, by that distance times how much it rises along the way,
    /// read on the side the voxel's new value comes from: between it and
    /// the neighbour up the way where the surface goes in, down the way
    /// where it comes out. That is the field's own gradient along the way
    /// and is not made a unit length. Inside a thin tip the field rises
    /// slowly along the axis, and the tip is carried down whole; a normal
    /// made a unit length said all the axis faces the ground squarely and
    /// took it faster than the sides. Half the difference of the two
    /// neighbours did less well: a lump as tall as the brush's radius lost
    /// a third of its height in one frame, where this reading takes a
    /// fifth (`reach/lumps_tests.rs`). The top
    /// of a lump faces the ground the blur keeps, and comes down. Its sides
    /// are side on to that ground, and stay where they are; read without
    /// the facing they came in as fast as the top came down, and a lump
    /// taller than half its width was a needle and then nothing. The way to
    /// the blurred surface is not the blur's own gradient, which above the
    /// blur's reach is the lump's: see [`way`]. A surface facing away is
    /// left, not moved the other way: a thing wholly above the blurred
    /// surface comes down from its top, and is not grown from below to meet
    /// it. A copy whose blur has no surface, as of a plate thinner than the
    /// blur keeps, has no way, and all of it is faced.
    #[inline]
    fn faced(&self, shift: f32, way: Way, six: [f32; 6], own: f32) -> f32 {
        if self.ways.is_empty() {
            return 1.0;
        }
        let [way_x, way_y, way_z, _] = way;
        let [up_x, down_x, up_y, down_y, up_z, down_z] = six;
        let goes_in = shift > 0.0;
        let rise = |way: f32, up: f32, down: f32| {
            if (way > 0.0) == goes_in { up - own } else { own - down }
        };
        let along = rise(way_x, up_x, down_x) * way_x
            + rise(way_y, up_y, down_y) * way_y
            + rise(way_z, up_z, down_z) * way_z;
        along.clamp(0.0, 1.0)
    }
}

/// [`Smoothed::shift`], of a cell already read at the foot.
#[inline(always)]
fn shift_of([blurred, slope]: Cell) -> f32 {
    let slope = if slope < FLAT { FLAT } else { slope };
    blurred / slope
}

/// The reach of a brush's smoothing, in voxels: [`REACH`] of its radius,
/// whatever its strength and the pen's pressure, which say how much of the
/// smoothing a stamp lays and not how far it looks.
#[inline]
pub fn reach_voxels(radius_voxels: f32) -> f32 {
    REACH * radius_voxels
}

/// How much of the wider smoothing a brush of this reach has: nothing below
/// [`LEAST_REACH`], all of it from [`WHOLE_REACH`], and in between by
/// degrees.
#[inline]
pub fn coming_in(sigma: f32) -> f32 {
    ((sigma - LEAST_REACH) / (WHOLE_REACH - LEAST_REACH)).clamp(0.0, 1.0)
}

/// The wider smoothing one stamp does, made ready before its write: the
/// blurred copy, how much of the smoothing the brush has, and how far a
/// stamp may move the surface.
pub(crate) struct Further<'a> {
    smoothed: Smoothed<'a>,
    degree: f32,
    most: f32,
}

impl Further<'_> {
    /// Ready the wider smoothing for a stamp at `centre` of `radius`, both in
    /// world units: nothing when the brush's reach is under [`LEAST_REACH`],
    /// or when `gain`, the strength times the pressure times the brush's
    /// amount of smoothing, is nothing, and the stamp moves nothing.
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
        let sigma = reach_voxels(radius / voxel_size);
        let degree = coming_in(sigma);
        if degree <= 0.0 || gain <= 0.0 || gain.is_nan() {
            return None;
        }
        scratch.of_this_stroke(volume);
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
        copy_for(
            volume,
            scratch,
            body,
            sigma,
            (here, travel),
            (lo, hi),
            radius / voxel_size,
            1,
            false,
        );
        let shape = scratch.kept.as_ref().expect("a kept copy").shape;
        let smoothed = shape.over(&scratch.packed, &[]);
        Some(Further { smoothed, degree, most: displacement })
    }

    /// What the voxel at `voxel` is left holding by the smooth: `value` is
    /// what it held before the stamp, `from` what the stamp has made of it
    /// so far (the same, for Smooth; a brush of several actions may have
    /// moved it already), `weight` the stamp's weight there without the
    /// mask, in `0..=1`, and `free` what the mask lets through. `region` is
    /// the stamp's snapshot of the field before it.
    ///
    /// **One blend toward one target**: where the blurred copy's surface
    /// puts the voxel, read at the point of the surface below it as the mean
    /// of its six neighbours would leave it, and no further from that mean
    /// than a stamp may move the surface. Within that of the copy's surface
    /// the target is the copy's surface and nothing else; further off it is
    /// the neighbours' mean and a stamp's most on from it, so that a form
    /// loses its sharpest bend as it comes down and does not come down as a
    /// puck. The target does not depend on the stamp's strength, and the
    /// stamp goes `weight` of the way to it. Two things were tried before:
    ///
    /// - **A move added to the blend**, the copy's surface read below the
    ///   voxel as it is and not as the blend would leave it. Both take away
    ///   a bump a voxel across, and added together they took it away more
    ///   than once: a voxel high one stamp came out further low the next,
    ///   and above a weight of two thirds the swing grew, a few dozen stamps
    ///   on one place, into a crust (`probe_plane`, 2026-12-01: 0.74 voxels
    ///   after 60 stamps at 0.8, 0.007 at 0.4; a lattice of voxels high and
    ///   low by turns is twice its height from its neighbours' mean and once
    ///   from the copy, three shares where two is the most that settles).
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
            // and the point of the surface below it that way: below the
            // voxel as the blend would leave it, holding the mean of its
            // neighbours.
            let (x, y, z) = (up_x - down_x, up_y - down_y, up_z - down_z);
            let inverse = 1.0 / (x * x + y * y + z * z).sqrt();
            if inverse.is_finite() && inverse > 0.0 {
                let foot = Vec3::new(
                    voxel.x as f32 - x * inverse * average,
                    voxel.y as f32 - y * inverse * average,
                    voxel.z as f32 - z * inverse * average,
                );
                let shift = self.smoothed.shift(foot);
                let shift = if shift < -self.most {
                    -self.most
                } else if shift > self.most {
                    self.most
                } else {
                    shift
                };
                // From the blend on to the copy's surface, as far as a
                // stamp may go.
                target += shift * self.degree;
            }
        }
        let full = (from + (target - from) * weight).clamp(INSIDE, OUTSIDE);
        super::admit(from, full, free)
    }

    /// [`Further::write`] for four voxels along X from `first`, given their
    /// six neighbours in `FieldRegion::neighbours`' order, those whose bit
    /// is set in `lanes`; what comes back for the others is not to be used.
    /// The same steps, four at a time, to the same bits.
    ///
    /// Safe: SSE2 is part of x86-64, and every load is of a slice that was
    /// bounds checked, so the `unsafe` is inside and asks nothing of the
    /// caller.
    #[cfg(target_arch = "x86_64")]
    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(crate) fn write_four(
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
        // SAFETY: SSE2 is part of x86-64, and every load is of a slice that
        // was bounds checked.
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
                    self.smoothed.shift_four(six, first, average, settled, lanes)
                {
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
/// last stamp, in voxels, `extent` the brush's radius in voxels, `stamps`
/// how many stamps the copy serves now and `ways` whether it is asked which
/// way its surface lies. It is in `scratch.packed` and `scratch.ways`, read
/// as `scratch.kept`'s shape says.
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
    ways: bool,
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
        next.body != body
            || next.sigma != sigma.to_bits()
            || next.written != generation
            || (ways && !next.ways)
    }) {
        scratch.next = None;
    }
    let usable = scratch.kept.as_ref().is_some_and(|kept| {
        kept.body == body
            && kept.sigma == sigma.to_bits()
            && kept.written == generation
            && kept.used < KEPT_FOR
            && !(ways && kept.shape.ways == Ways::NotAsked)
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
        std::mem::swap(&mut scratch.solid, &mut scratch.next_solid);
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
        let plan = Plan::new(anchor, serves.0, serves.1, sigma, 3);
        let shape = made(volume, &plan, false, None, ways, scratch);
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
    make_next(volume, scratch, body, sigma, used, (here, travel), (need_lo, need_hi), extent, ways);
}

/// The box a copy made for a stamp needing `need_lo` to `need_hi` serves:
/// that, and as far again ahead as [`AHEAD`] times the last stamp's
/// `travel`, held to `extent`, the brush's radius in voxels.
///
/// Not more on every side for a stroke that bends. With a stamp's travel
/// added all round, a stroke over a ball four radii across made a copy
/// whole at a stamp only at its start, where it had made one every few
/// stamps; but every copy was bigger, and the stamps that finished one
/// cost more than that saved (measured, 95th percentile of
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
/// (counted while it was being made).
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
    ways: bool,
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
        let plan = Plan::new(anchor, serves.0, serves.1, sigma, 3);
        scratch.means.clear();
        scratch.means.resize(plan.count, 0.0);
        scratch.next = Some(Next {
            body,
            sigma: sigma.to_bits(),
            serves,
            written: volume.field_generation(),
            plan,
            ways,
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
        gather(volume, &next.plan, false, None, &mut scratch.means, next.gathered..to);
        next.gathered = to;
    }
    if used >= KEPT_FOR {
        // The blur the kept copy's ways would be worked out from goes.
        scratch.find_ways();
        let Some(next) = &mut scratch.next else { return };
        let shape = finish(
            &next.plan,
            &scratch.means,
            &mut scratch.blurred,
            &mut scratch.spare,
            &mut scratch.next_packed,
            next.ways.then_some(&mut scratch.next_solid),
        );
        next.shape = Some(shape);
    }
}

/// The grid and the kernel of a copy, worked out before any of it is read.
#[derive(Debug)]
pub(super) struct Plan {
    pub step: i32,
    every: i32,
    pub kernel: Vec<f32>,
    pub reach: i32,
    pub dims: IVec3,
    pub base: IVec3,
    pub count: usize,
}

impl Plan {
    /// The copy round the voxel box `need_lo` to `need_hi`, reaching `sigma`
    /// voxels, on a grid anchored at `anchor`: see [`smoothed`].
    pub fn new(
        anchor: IVec3,
        need_lo: IVec3,
        need_hi: IVec3,
        sigma: f32,
        round: i32,
    ) -> Plan {
        // The cell, and the Gaussian's width in cells. Never a cell of one
        // voxel: a grid as fine as the field, round a brush of a dozen
        // voxels, was 140,000 cells, forty times the stamp it served
        // (measured), for a reach so short
        // that it is only coming in.
        let step = ((sigma / CELLS_ACROSS).round() as i32).max(2);
        // Every row of a cell's voxels is read for a small cell, and for a
        // large one the middle one of every three along Y and Z: see
        // `gather`.
        let (step, every) =
            if step < 5 { (step.min(3), 1) } else { ((step + 1) / 3 * 3, 3) };
        let kernel = gaussian(sigma / step as f32);
        let reach = (kernel.len() / 2) as i32;
        // The cells read: the box's, with one more each side for the reads
        // between cells. Their gradients read two cells further, and the
        // blur of those reads the kernel's half width further again.
        let cell_of = |voxel: IVec3| {
            IVec3::new(
                (voxel.x - anchor.x).div_euclid(step),
                (voxel.y - anchor.y).div_euclid(step),
                (voxel.z - anchor.z).div_euclid(step),
            )
        };
        let margin = round + reach;
        let low = cell_of(need_lo) - IVec3::splat(margin);
        let high = cell_of(need_hi) + IVec3::splat(margin);
        let dims = high - low + IVec3::ONE;
        let base = anchor + low * step;
        let count = (dims.x * dims.y * dims.z) as usize;
        Plan { step, every, kernel, reach, dims, base, count }
    }
}

/// Make the blurred copy of the field round the voxel box `need_lo` to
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
    smoothed_over(volume, anchor, need_lo, need_hi, sigma, before, None, scratch)
}

/// What a voxel holds in place of the field's own, for a copy made of
/// something other than the field as it is: for a brick, the bits of an
/// `f32` a voxel in the brick's own order, and [`UNLAID`] for a voxel the
/// field is to be read at. A brick it gives nothing for is the field's.
pub(crate) type Over<'a> = &'a (dyn Fn(BrickCoord) -> Option<&'a [AtomicU32]> + Sync);

/// The bits that stand for no value in what an [`Over`] gives. Not a
/// number: no field holds it.
pub(crate) const UNLAID: u32 = u32::MAX;

/// [`smoothed`], of the field with `over` laid over it where `over` holds
/// anything.
#[allow(clippy::too_many_arguments)]
pub(crate) fn smoothed_over<'s>(
    volume: &Volume,
    anchor: IVec3,
    need_lo: IVec3,
    need_hi: IVec3,
    sigma: f32,
    before: bool,
    over: Option<Over<'_>>,
    scratch: &'s mut ReachScratch,
) -> Smoothed<'s> {
    let plan = Plan::new(anchor, need_lo, need_hi, sigma, 3);
    let shape = made(volume, &plan, before, over, false, scratch);
    shape.over(&scratch.packed, &[])
}

/// Make the copy of `plan` whole, into `scratch.packed`: how to read it comes
/// back, with its ways wanted where `ways` asks for them.
fn made(
    volume: &Volume,
    plan: &Plan,
    before: bool,
    over: Option<Over<'_>>,
    ways: bool,
    scratch: &mut ReachScratch,
) -> Shape {
    scratch.means.clear();
    scratch.means.resize(plan.count, 0.0);
    gather(volume, plan, before, over, &mut scratch.means, 0..plan.dims.z as usize);
    finish(
        plan,
        &scratch.means,
        &mut scratch.blurred,
        &mut scratch.spare,
        &mut scratch.packed,
        ways.then_some(&mut scratch.solid),
    )
}

/// Blur the cells' means of `plan` into `blurred`, and pack the blur and its
/// gradient into `packed`: how to read them comes back, with the ways wanted
/// where `solid` is there, which then has which cells hold more material than
/// air.
fn finish(
    plan: &Plan,
    means: &[f32],
    blurred: &mut Vec<f32>,
    spare: &mut Vec<f32>,
    packed: &mut Vec<Cell>,
    solid: Option<&mut Vec<bool>>,
) -> Shape {
    let Plan { step, ref kernel, reach, dims, base, count, .. } = *plan;
    let parallel = count >= PARALLEL_CELLS;
    blur(&means[..count], blurred, dims, kernel, spare, reach, parallel);

    // The blur and its gradient in voxels, over the cells read. The gradient
    // by differences across four cells and not two, which are right to the
    // fourth power of the cell over the blur's width and not the second: a
    // gradient a little short at the surface is a distance a little long.
    let blurred = &blurred[..count];
    let skip = (2 + reach) as usize;
    let inner = dims - IVec3::splat(2 * skip as i32);
    let inner_count = (inner.x * inner.y * inner.z) as usize;
    packed.resize(inner_count, [0.0; 2]);
    let row = dims.x as usize;
    let plane = (dims.x * dims.y) as usize;
    let inverse = 1.0 / (12.0 * step as f32);
    let inner_plane = (inner.x * inner.y) as usize;
    let pack = |(z, slab): (usize, &mut [Cell])| {
        let z = z + skip;
        for y in 0..inner.y as usize {
            for x in 0..inner.x as usize {
                let index = (x + skip) + (y + skip) * row + z * plane;
                let across = |by: usize| {
                    (8.0 * (blurred[index + by] - blurred[index - by])
                        - (blurred[index + 2 * by] - blurred[index - 2 * by]))
                        * inverse
                };
                let slope = Vec3::new(across(1), across(row), across(plane)).length();
                slab[x + y * inner.x as usize] = [blurred[index], slope];
            }
        }
    };
    let cells = &mut packed[..inner_count];
    if parallel {
        cells.par_chunks_mut(inner_plane).enumerate().for_each(pack);
    } else {
        cells.chunks_mut(inner_plane).enumerate().for_each(pack);
    }

    let ways = match solid {
        Some(solid) => {
            solid.clear();
            for z in 0..inner.z as usize {
                for y in 0..inner.y as usize {
                    let start = skip + (y + skip) * row + (z + skip) * plane;
                    let means = &means[start..start + inner.x as usize];
                    solid.extend(means.iter().map(|&mean| mean < 0.0));
                }
            }
            Ways::Wanted { skip: skip as i32, step }
        }
        None => Ways::NotAsked,
    };
    let step_f = step as f32;
    let inner_base = base + IVec3::splat(skip as i32 * step);
    Shape {
        // The middle of the voxels read of a cell: of all of them along X,
        // and of the rows read along Y and Z.
        origin: inner_base.as_vec3()
            + Vec3::splat((step_f - 1.0) * 0.5),
        inverse_step: 1.0 / step_f,
        dims: inner,
        ways,
    }
}

/// Which way the surface of `blurred` lies from each cell of a copy of
/// `inner` cells, `skip` in from each face of the blur's grid and `step`
/// voxels wide, into `ways`: not the blur's own gradient, which says so only
/// as far as the blur reaches (`way`). The distances are made in `spare`.
fn ways_of(
    blurred: &[f32],
    inner: IVec3,
    (skip, step): (i32, i32),
    spare: &mut Vec<f32>,
    ways: &mut Vec<Way>,
) -> Ways {
    let dims = inner + IVec3::splat(2 * skip);
    let count = (dims.x * dims.y * dims.z) as usize;
    // The kernel's half width in from the faces is what the blur made: a
    // copy is two cells in from that.
    if !way::distances(&blurred[..count], dims, skip - 2, spare) {
        return Ways::NoSurface;
    }
    let far = &spare[..count];
    let skip = skip as usize;
    let (row, plane) = (dims.x as usize, (dims.x * dims.y) as usize);
    let inner_plane = (inner.x * inner.y) as usize;
    let inner_count = inner_plane * inner.z as usize;
    ways.resize(inner_count, [0.0; 4]);
    let pack = |(z, slab): (usize, &mut [Way])| {
        let z = z + skip;
        for y in 0..inner.y as usize {
            for x in 0..inner.x as usize {
                let index = (x + skip) + (y + skip) * row + z * plane;
                let out = way::way(far, index, row, plane);
                let off = if far[index].is_finite() { far[index] * step as f32 } else { 0.0 };
                slab[x + y * inner.x as usize] = [out.x, out.y, out.z, off];
            }
        }
    };
    let ways = &mut ways[..inner_count];
    if count >= PARALLEL_CELLS {
        ways.par_chunks_mut(inner_plane).enumerate().for_each(pack);
    } else {
        ways.chunks_mut(inner_plane).enumerate().for_each(pack);
    }
    Ways::Known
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
pub(super) fn gather(
    volume: &Volume,
    plan: &Plan,
    before: bool,
    over: Option<Over<'_>>,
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
pub(super) fn blur(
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

#[cfg(test)]
mod frame_tests;

#[cfg(test)]
mod door_tests;

#[cfg(test)]
mod joined_tests;
#[cfg(test)]
mod lumps_tests;

#[cfg(test)]
mod monotone_tests;

#[cfg(test)]
mod past_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brush::{Brush, BrushDirection, BrushKind, BrushScratch, Stamp};
    use crate::testing::float_in;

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

    /// The wider move made once a frame comes near what it comes to stamp by
    /// stamp: over a bump, two passes, in frames of one, three (seventeen
    /// stamps: the stroke's last frame is two) and eight; and a ball's shrink.
    /// A stamp with no frame round it is a frame of its own, so a frame of
    /// one stamp is the stamp to the bit. Measured, 2026-12-24: by frames of
    /// three and eight the surfaces at most 0.320 and 0.406 voxels apart, of
    /// the 4.24 the stroke moved the bump's top, and the plain balls 0.156
    /// and 0.097. Before the further steps of issue 274 the bump's were 0.178
    /// and 0.161: a group makes its further steps once for all its stamps,
    /// and a stamp by itself makes them for itself.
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
            assert!(surface < 0.5, "by frames of {frame} the surface is {surface} off");
            assert!(shrink < 0.25, "by frames of {frame} a plain ball is {shrink} off");
        }
    }

    /// One stamp, by itself a frame, is the stamp to the bit.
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
    /// Measured, 2026-12-24: 0.139 voxels from the stroke stamp by stamp, and
    /// the twins 0.049 apart (0.0007 stamp by stamp; 0.084 while a frame's
    /// first stamp was made whole). Not alike enough: the one side's copy is
    /// made at the frame's first kept stamp and the twin's at the frame's
    /// end, from the field the frame's blends have moved, and a copy's age
    /// shows in where it puts the surface. Issue 271. These twins are far
    /// apart: `joined_tests.rs` has a stroke whose twins' balls meet.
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
        let (twins, stamp_by_stamp) = (side(&framed, 1.0), side(&stamped, 1.0));
        assert!(off < 0.25, "the mirrored stroke by frames is {off} off");
        assert!(twins < 0.12, "the twins are {twins} apart, {stamp_by_stamp} stamp by stamp");
    }

    /// A pen pressing harder and softer from stamp to stamp within a frame:
    /// one reach for the frame, the brush's, and each stamp's weight its own.
    /// Measured, 2026-12-24: 0.348 voxels apart of the 4.05 the stroke moved
    /// the bump's top.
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
        // The brush the application opens with, 3 mm on a voxel of 0.25 mm,
        // has the whole of it, and a brush of 1 mm has none.
        assert_eq!(coming_in(reach_voxels(12.0)), 1.0);
        assert_eq!(coming_in(reach_voxels(4.0)), 0.0);
        // A small brush has none of it at any strength, and is the Smooth
        // stamp it always was; a big one has it however gentle, but not
        // where it has no strength at all.
        let (volume, centre) = ball(20.0, None);
        let mut scratch = ReachScratch::default();
        let top = centre + Vec3::Y * 20.0;
        assert!(reach_voxels(4.0) < LEAST_REACH);
        assert!(Further::of(&volume, top, 4.0, 1.0, 1.0, &mut scratch).is_none());
        assert!(Further::of(&volume, top, 12.0, 0.05, 1.0, &mut scratch).is_some());
        assert!(Further::of(&volume, top, 12.0, 0.0, 1.0, &mut scratch).is_none());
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

    /// What the passes that take a bump away take from the ball it stands on.
    /// A blur rounds everything: one as wide as `σ` takes `σ² / R` from a ball
    /// of radius `R`, and each copy made along a stroke is a blur of the ball
    /// the last left. Until 2026-12-01 a second blur was weighed against the
    /// first to cancel that, and the ball came in under 0.08 of what the bump
    /// lost; it is not cancelled now, and this holds what it comes to: under a
    /// blur and a quarter's worth a pass, and no dent where the bump was.
    /// Measured, 2026-12-01, a ball of 120 voxels with a bump 20 across under
    /// four passes of a brush of 30: at 0.4 the ball came in 1.39 voxels and
    /// the bump lost 7.73 of its 9.98, at 0.8 1.96 and 8.72; one blur of that
    /// brush takes 0.47 (arithmetic).
    #[test]
    fn a_smoothed_ball_comes_in_as_a_blur_takes_it() {
        let across = 20.0;
        let radius = 1.5 * across;
        let ball_radius = 120.0;
        let a_blur = reach_voxels(radius).powi(2) / ball_radius;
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
            assert!(taken < first + 0.15, "at {strength} the bump left a dent: {taken} of {first}");
            assert!(taken > 0.6 * first, "at {strength} four passes took {taken} of {first}");
            assert!(shrink > 0.0, "at {strength} the ball grew {}", -shrink);
            assert!(
                shrink < 5.0 * a_blur,
                "at {strength} the ball came in {shrink}, and a blur takes {a_blur}"
            );
        }
    }

    /// A flat surface stamped sixty times over one place at 0.8 stays where
    /// it was: 0.008 voxels at most (measured, 2026-12-01; the same at 0.4,
    /// and 0.006 and 0.017 for brushes of 12 and 40). The grid's own error.
    /// With the copy's surface read below the voxel as it is, and not as the
    /// blend would leave it, the same sixty stamps raised a crust 0.74 voxels
    /// high: see [`Further::write`].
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

    /// Nothing further from the brush's middle than its radius and
    /// [`frame::TALL`] of it moves, and a voxel the mask protects in full
    /// does not either, wherever it is. Past the ball itself some do, since
    /// issue 274: what stands on a foot that is under the brush.
    #[test]
    fn nothing_past_the_reach_or_under_the_mask_moves() {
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
        let (mut moved_inside, mut furthest) = (0, 0.0_f32);
        for z in lo_all.z..=hi_all.z {
            for y in lo_all.y..=hi_all.y {
                for x in lo_all.x..=hi_all.x {
                    let voxel = IVec3::new(x, y, z);
                    let (was, now) = (before.sample_voxel(voxel), volume.sample_voxel(voxel));
                    let away = voxel.as_vec3().distance(top);
                    if was != now {
                        furthest = furthest.max(away);
                    }
                    let outside = away >= radius + (radius * frame::TALL).ceil() + 1.0;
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
        assert!(furthest > radius, "the furthest that moved was {furthest} of {radius}");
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

    /// The rule of [`a_smooth_stamp_only_blends_toward_its_targets`], of one
    /// stamp.
    fn only_blends_toward_its_targets(
        strength: f32,
        radius: f32,
        pressure: f32,
        angle: f32,
        across: f32,
    ) -> proptest::test_runner::TestCaseResult {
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
                        .map(|axis| {
                            before.sample_voxel(at + *axis) + before.sample_voxel(at - *axis)
                        })
                        .sum::<f32>()
                        / 6.0;
                    let bound = (average - was).abs() + most + frame::FURTHER as f32 + 1e-4;
                    proptest::prop_assert!(
                        (now - was).abs() <= bound,
                        "{at:?} moved {} past {bound}",
                        (now - was).abs()
                    );
                }
            }
        }
        Ok(())
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(24))]

        /// A stamp of Smooth moves no voxel further than toward the mean of
        /// its neighbours, then a stamp's most, then a voxel for each of the
        /// further steps: the blend and the wider move added to it, and
        /// nothing of its own. For any strength, radius, pressure and place
        /// on a bumped ball. Without the further steps, issue 274's, a case
        /// it drew went 0.034 of a voxel past.
        #[test]
        fn a_smooth_stamp_only_blends_toward_its_targets(
            strength in float_in(0.05..=1.0),
            radius in 3.0_f32..=20.0,
            pressure in float_in(0.1..=1.0),
            angle in -0.4_f32..=0.4,
            across in 2.0_f32..=12.0,
        ) {
            only_blends_toward_its_targets(strength, radius, pressure, angle, across)?;
        }
    }

    /// The two cases recorded, by pull requests 250 and 712: a strong stamp
    /// near the top of the bump.
    #[test]
    fn a_strong_smooth_stamp_on_a_bump_only_blends_toward_its_targets() {
        only_blends_toward_its_targets(0.8898832, 15.078482, 0.9193581, 0.0037036808, 5.644697)
            .unwrap();
        only_blends_toward_its_targets(0.9149479, 16.424265, 0.77932733, 0.0, 7.4335346).unwrap();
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

    /// A light press goes [`press_gain`] of the way at each of its writes and
    /// not its strength of it. A bump hardly tells the two apart and a thin
    /// sheet does: this one keeps 42 in 100 of its voxels by the one and 23
    /// by the other (measured).
    #[test]
    fn a_light_press_leaves_a_thin_sheet_standing() {
        let mut volume = Volume::new(0.25);
        let half = Vec3::new(6.0, 6.0, 0.5);
        volume.edit_box(-half - Vec3::splat(1.5), half + Vec3::splat(1.5), |at, _| {
            (((at - Vec3::splat(0.075)).abs() - half).max_element() / 0.25).clamp(INSIDE, OUTSIDE)
        });
        let first = crate::testing::solid_voxels(&volume);
        drop(volume.smooth_all_over(0.3));
        let left = crate::testing::solid_voxels(&volume);
        assert!(left * 3 > first, "of {first} voxels a light press left {left}");
    }

    /// A knob on a neck, a ball let into the top of a larger one with its
    /// middle above the surface: no click raises its top, and three take it
    /// down. The knob is the application's own fixture in voxels, and the
    /// ball half as wide as its own, since a click is a pass over all of it.
    #[test]
    fn a_knob_on_a_neck_comes_down_and_never_up() {
        let mut volume = Volume::new(1.0);
        let centre = Vec3::new(64.37, 64.21, 64.43);
        let radius = 56.0;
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
            width in float_in(0.6..4.0),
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
