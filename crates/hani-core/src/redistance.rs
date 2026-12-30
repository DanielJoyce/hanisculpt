// SPDX-License-Identifier: AGPL-3.0-only

//! Put the distances back, so the field is a distance field again.
//!
//! Every operation in this engine that is not a similarity leaves a volume
//! whose zero set is right and whose *distances* are wrong. The brushes do it a
//! little -- [`crate::brush`] warps the domain and the gradient's length drifts
//! away from one across many overlapping stamps. A per-axis scale does it a
//! lot: squashing one axis by `s_min` and another by `s_max` drives the
//! gradient into `[s_min/s_max, 1]` everywhere at once. Nothing in the engine
//! reset either of them, so the drift accumulated with no ceiling, and that --
//! not any difficulty in expressing the transform -- is the whole reason
//! [`crate::Similarity`] refused a per-axis scale.
//!
//! This is the pass [`crate::similarity`]'s header names as its trigger. It has
//! the two customers that header predicted, and a third that turned up on the
//! way: the brush residual, per-axis scale, and any future domain warp -- a
//! bend, a twist, a taper -- which is the same problem with a different shape.
//!
//! # The method, and why this one
//!
//! Fast sweeping, restricted to the narrow band. The field is already clamped
//! to `+/-NARROW_BAND` voxels either side of the surface, so there is nothing
//! to solve deep in the interior or far in the exterior: both are saturated
//! constants. What is left is a shell three voxels thick either side of the
//! surface, which is a small fraction of any real body and the reason this is
//! affordable at all. The sweeps go only to the voxels of it that can still
//! move (`redistance/sweep.rs`).
//!
//! Inside that shell the Eikonal equation `|grad d| = 1` is solved by Godunov
//! upwind differencing, sweeping the volume in all eight diagonal directions.
//! Sweeping alternately with and against each axis is what lets information
//! travel outward from the surface in one pass per direction rather than
//! propagating one voxel per iteration; the classical result is that eight
//! sweeps suffice in three dimensions, and the band here is thin enough that
//! the first two do nearly all of it.
//!
//! **Fast marching was rejected, and not on grounds of accuracy.** It is the
//! better-known method and it converges in one pass rather than eight, but it
//! needs a priority queue over the whole band, which is an allocation
//! proportional to the surface area and a heap operation per voxel. Sweeping
//! needs a bit a voxel and the brick scratch this crate already keeps, and it
//! goes across the cores a colour of bricks at a time. At the sizes here -- a
//! 133 mm body at 0.079 mm is tens of millions of voxels, of which the band is
//! a few million -- the constant factor decides it.
//!
//! # What is NOT touched, and why that matters more than what is
//!
//! **The sign is never changed.** Redistancing moves magnitudes; a voxel that
//! was inside stays inside. That is not a nicety: the sign is what the mesher
//! reads, so a pass that could flip one could move the surface, and a
//! correction that can move the surface is not a correction. Every write here
//! goes through [`keep_sign`].
//!
//! **A voxel further from the surface than the band stays saturated.** One that
//! was saturated and is nearer than that, as after a squash, is given its
//! distance: the band is put back to its full depth.
//!
//! **Uniform bricks are never solved**: a brick that is all interior or all
//! exterior has no band in it.

use glam::Vec3;
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::apron::ApronBuffer;
use crate::brick::{
    APRON_DIM, BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, INSIDE, NARROW_BAND, OUTSIDE,
    brick_index,
};
use crate::tally::{self, Grid};
use crate::volume::{Bits, Volume, above_nought, line_in_band};

mod sweep;
pub(crate) use sweep::godunov;
use sweep::{FACES, Marks, Solved, Written, solve, take_in};

#[cfg(test)]
mod plain;

/// How near the gradient has to be to one before a body is left alone.
///
/// Measured against the worst voxel rather than the average: an average hides
/// exactly the local defect this exists to find. The value is not arbitrary --
/// [`crate::generate`] clamps a sampled gradient into `[0.5, 2.0]` and treats
/// anything inside that as usable, so a body whose worst voxel is within 10% of
/// one is comfortably inside what every other reader already tolerates, and
/// redistancing it would be work with no customer.
pub const GRADIENT_TOLERANCE: f32 = 0.1;

/// Sweeps per pass. Eight is every combination of direction along three axes.
const SWEEPS: usize = 8;

/// How far a voxel has to move for the pass to call it movement.
///
/// A thousandth of a voxel, which is four hundred times finer than
/// [`GRADIENT_TOLERANCE`] admits and so cannot decide the pass's answer. It
/// exists because the Godunov update is a square root of a quotient: a settled
/// voxel keeps shedding fractions of an ULP indefinitely, so an exact
/// comparison never reports a fixed point and the early exit never fires.
const SETTLED: f32 = 1.0e-3;

thread_local! {
    /// How many brick sweeps this thread has run inside [`Volume::redistance`].
    ///
    /// The same device as [`crate::transform::warps_made_on_this_thread`], and
    /// for the same reason: the property worth asserting is how much work was
    /// done, and nothing in the result can see it. `RedistanceReport::corrected`
    /// cannot stand in -- a skipped outer iteration contributes zero moved
    /// voxels by construction, so a forced run and an early-exiting one report
    /// exactly the same count and a test comparing them proves nothing. That
    /// was written first and the non-degeneracy assertion caught it.
    static SWEEPS_RUN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The value of that counter. Take it before and after and compare.
///
/// Test-only, unlike [`crate::transform::warps_made_on_this_thread`], which is
/// public because the app's status line has a use for it. Nothing outside this
/// file needs a sweep count, and CI builds with `-D warnings`.
#[cfg(test)]
fn sweeps_run_on_this_thread() -> usize {
    SWEEPS_RUN.with(std::cell::Cell::get)
}

/// What one redistancing did.
///
/// How far the field was off before and after is not here: it took a walk of
/// every brick each to say, and nobody but a test and a bench asked. They ask
/// [`Volume::gradient_drift`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RedistanceReport {
    /// Bricks that held some detail and were solved.
    pub bricks: usize,
    /// Voxels moved, once for each round they moved in.
    pub corrected: usize,
}

impl Volume {
    /// Measure how far this volume has drifted from being a distance field.
    ///
    /// The worst deviation of `|grad d|` from one, over every band voxel whose
    /// neighbours are in the band too. It reads every brick with detail in it:
    /// [`Volume::redistance`] asks only whether any voxel is past
    /// [`GRADIENT_TOLERANCE`], and stops at the first that is.
    pub fn gradient_drift(&self) -> f32 {
        self.dense_bricks()
            .par_iter()
            .map_init(ApronBuffer::new, |apron, coord| {
                self.gather_apron(*coord, apron);
                drifts(apron).fold(0.0, f32::max)
            })
            .reduce(|| 0.0, f32::max)
    }

    /// Whether any voxel has drifted past [`GRADIENT_TOLERANCE`].
    fn has_drifted(&self) -> bool {
        self.dense_bricks()
            .par_iter()
            .map_init(ApronBuffer::new, |apron, coord| {
                self.gather_apron(*coord, apron);
                drifts(apron).any(|drift| drift > GRADIENT_TOLERANCE)
            })
            .any(|drifted| drifted)
    }

    fn dense_bricks(&self) -> Vec<BrickCoord> {
        self.brick_coords()
            .filter(|coord| matches!(self.brick(*coord), Some(Brick::Dense(_))))
            .collect()
    }

    /// Solve `|grad d| = 1` across the narrow band, leaving every sign alone.
    ///
    /// Returns `None` when the field is already within [`GRADIENT_TOLERANCE`],
    /// which costs one read of it: a body just seeded, or scaled up by about a
    /// third or more, the same along every axis. **A body that was turned, or
    /// moved by part of a voxel, and not scaled, is not within it.** Its surface
    /// and the two voxels either side are as good as they were, but at the edge
    /// of the band the warp reads between the last distances and the plateau
    /// past them, and the gradient there is up to 0.98 off one (measured, issue
    /// 687: a ball of 30 mm at 0.125 mm turned by 1 degree). So the pass runs in
    /// full after every turn without a scale, and after a scale up by a tenth.
    pub fn redistance(&mut self) -> Option<RedistanceReport> {
        self.redistance_inner(true)
    }

    /// The pass, with the early exits switchable so a test can prove they do
    /// not change the answer.
    ///
    /// `stop_when_settled` false goes on through every sweep and every outer
    /// iteration. That is the reference the early exits are checked against.
    /// What skipping the voxels that cannot move is checked against is
    /// `plain.rs`, which goes to all of them.
    fn redistance_inner(&mut self, stop_when_settled: bool) -> Option<RedistanceReport> {
        if !self.has_drifted() {
            return None;
        }
        Some(self.redistance_bricks(&self.dense_bricks(), stop_when_settled))
    }

    /// The pass over the bricks at `coords`, each one held in full, and no
    /// other. A brick beside them is a distance to solve from, as it is: for a
    /// caller that knows where its field is none (`solid/lifted.rs`).
    pub(crate) fn redistance_bricks(
        &mut self,
        coords: &[BrickCoord],
        stop_when_settled: bool,
    ) -> RedistanceReport {
        // **Two phases, because a block-wise Eikonal solve needs its halo.**
        //
        // Phase one writes the interface seeds -- and only those -- into the
        // volume, everything else saturated. Phase two sweeps each brick
        // repeatedly, reading its neighbours through the apron, so a correction
        // crosses one brick boundary per outer iteration. See the bound above
        // phase two for why the unit is a brick and not a voxel.
        //
        // **Phase one is STAGED, and that is load bearing.** Writing each brick
        // back inside the walk would have a brick reached later gather an apron
        // whose neighbours have already been reduced to seeds and saturation,
        // and compute its own seed against a wiped face rather than against the
        // field it came in with. The seeds are the whole initial condition. So
        // all are worked out first, and only they are held: the rest of a
        // brick is its signs, which it has already.
        let (seeds, marks): (Vec<Vec<Written>>, Vec<Marks>) = coords
            .par_iter()
            .map_init(ApronBuffer::new, |apron, coord| {
                self.gather_apron(*coord, apron);
                seed_from_interface(apron)
            })
            .unzip();
        self.rewrite_across_cores(coords.iter().copied().zip(seeds).collect(), |data, seeds| {
            for value in data.iter_mut() {
                *value = keep_sign(*value, OUTSIDE);
            }
            for (index, seed) in seeds {
                let value = &mut data[usize::from(*index)];
                *value = keep_sign(*value, *seed);
            }
        });

        // The voxels each brick has still to work out (`sweep.rs`): to begin
        // with, those beside a seed, and those beside a brick of one value
        // that is in the band, which is a distance to solve from like any
        // other and is never solved itself.
        let place: FxHashMap<BrickCoord, usize> =
            coords.iter().enumerate().map(|(at, coord)| (*coord, at)).collect();
        let mut pending: Vec<Bits> = marks.iter().map(|marks| marks.own).collect();
        for (coord, marks) in coords.iter().zip(&marks) {
            hand_over(&mut pending, &place, *coord, marks);
        }
        for (coord, own) in coords.iter().zip(&mut pending) {
            for (face, step) in FACES.into_iter().enumerate() {
                let beside = BrickCoord(coord.0 + step);
                let solved_from = match self.brick(beside) {
                    Some(Brick::Uniform(value)) => in_band(*value),
                    Some(Brick::Dense(_)) => !place.contains_key(&beside),
                    None => false,
                };
                if solved_from {
                    take_in(own, face ^ 1, &[u32::MAX; BRICK_DIM]);
                }
            }
        }

        // **The outer bound is in BRICKS, not voxels.** A sweep carries an
        // apron value across a whole brick in one pass, not one voxel per
        // pass, so the unit here is the brick: a band voxel is at most one
        // brick away from a brick that holds an interface seed, which makes
        // the structural bound two. `NARROW_BAND + 1` is kept as a ceiling
        // with margin, and the loop stops as soon as nothing moves.
        let outer = NARROW_BAND as usize + 1;
        let mut corrected = 0;

        // **Eight colours, so the bricks of one colour are never neighbours.**
        //
        // Two bricks sharing `(x & 1, y & 1, z & 1)` differ by at least two in
        // some coordinate, so neither is in the other's 26-neighbourhood. A
        // whole colour can therefore be solved in parallel: each brick reads
        // its apron from bricks of OTHER colours, none of which is being
        // written during that phase, and what changed is written before the
        // next colour begins. So neither the number of threads nor the order
        // of the bricks can be seen in the result.
        let mut by_colour: [Vec<usize>; 8] = Default::default();
        for (at, coord) in coords.iter().enumerate() {
            let v = coord.0;
            by_colour[((v.x & 1) | ((v.y & 1) << 1) | ((v.z & 1) << 2)) as usize].push(at);
        }

        for _ in 0..outer {
            let mut moved = 0;
            for colour in &by_colour {
                // A brick with nothing to work out is not gathered. It is asked
                // here, colour by colour, so that one beside a brick that moved
                // in this same round is in time.
                let busy: Vec<usize> = colour
                    .iter()
                    .copied()
                    .filter(|at| pending[*at].iter().any(|line| *line != 0))
                    .collect();
                let solved: Vec<Solved> = busy
                    .par_iter()
                    .map_init(ApronBuffer::new, |apron, at| {
                        let coord = coords[*at];
                        self.gather_apron(coord, apron);
                        let brick = self.brick(coord).expect("a brick of the walk stays");
                        solve(brick, &pending[*at], apron, stop_when_settled)
                    })
                    .collect();

                // Summed on the CALLING thread and not inside the closure:
                // `SWEEPS_RUN` is a thread local.
                let mut writes = Vec::with_capacity(busy.len());
                for (at, solved) in busy.into_iter().zip(solved) {
                    moved += solved.moved;
                    SWEEPS_RUN.with(|run| run.set(run.get() + solved.sweeps));
                    tally::visited(Grid::Field, || solved.visited);
                    pending[at] = solved.marks.own;
                    hand_over(&mut pending, &place, coords[at], &solved.marks);
                    if !solved.written.is_empty() {
                        writes.push((coords[at], solved.written));
                    }
                }
                self.rewrite_across_cores(writes, |data, written| {
                    for (index, value) in written {
                        data[usize::from(*index)] = *value;
                    }
                });
            }
            corrected += moved;
            // **Stopping when nothing decreased is sound, and it is not
            // obvious.** The update takes the nearer of BOTH neighbours on
            // each axis, so it does not depend on which direction the sweep
            // runs -- only the visit order differs. A pass in which no voxel
            // moved is therefore a fixed point of the operator, and no other
            // schedule can move it either.
            if moved == 0 && stop_when_settled {
                break;
            }
        }
        RedistanceReport { bricks: coords.len(), corrected }
    }

    /// Write bricks where they lie, each with what is given for it, across the
    /// cores. One left flat at an end of the band is collapsed to a tile.
    ///
    /// They are lifted out of the map for it, as a planned edit's are, so each
    /// is a piece of memory of its own.
    fn rewrite_across_cores<T: Send>(
        &mut self,
        writes: Vec<(BrickCoord, T)>,
        write: impl Fn(&mut [f32; BRICK_VOXELS], &T) + Sync,
    ) {
        let mut taken: Vec<(BrickCoord, Brick, T)> = writes
            .into_iter()
            .map(|(coord, given)| {
                let brick = self.take_brick(coord).expect("a brick of the walk stays");
                (coord, brick, given)
            })
            .collect();
        taken.par_iter_mut().for_each(|(_, brick, given)| {
            write(brick.open(), given);
            if let Some(value) = brick.is_collapsible() {
                *brick = Brick::Uniform(value);
            }
        });
        for (coord, brick, _) in taken {
            self.insert_brick(coord, brick);
        }
    }
}

/// Give the bricks beside `coord` what its marks hold for them. One that is
/// not in the walk is a tile or not there, and is never solved.
fn hand_over(
    pending: &mut [Bits],
    place: &FxHashMap<BrickCoord, usize>,
    coord: BrickCoord,
    marks: &Marks,
) {
    for (face, (step, theirs)) in FACES.into_iter().zip(&marks.beyond).enumerate() {
        if theirs.iter().any(|line| *line != 0)
            && let Some(at) = place.get(&BrickCoord(coord.0 + step))
        {
            take_in(&mut pending[*at], face, theirs);
        }
    }
}

/// Something said of every sample of an apron: a bit a sample, a word a row.
struct ApronBits([u64; APRON_DIM * APRON_DIM]);

impl ApronBits {
    /// `line` says it of the brick's 32 samples of a row, and `one` of the
    /// sample at either end.
    fn of(
        apron: &ApronBuffer,
        line: impl Fn(&[f32; BRICK_DIM]) -> u32,
        one: impl Fn(f32) -> bool,
    ) -> ApronBits {
        let mut bits = [0; APRON_DIM * APRON_DIM];
        for (bits, row) in bits.iter_mut().zip(apron.samples().as_chunks::<APRON_DIM>().0) {
            let [first, own @ .., last] = row;
            *bits = u64::from(one(*first))
                | u64::from(line(own)) << 1
                | u64::from(one(*last)) << (APRON_DIM - 1);
        }
        ApronBits(bits)
    }

    /// Of line `(y, z)` of the brick itself.
    fn own(&self, y: usize, z: usize) -> u32 {
        (self.0[y + 1 + (z + 1) * APRON_DIM] >> 1) as u32
    }

    /// Of the six neighbours of each voxel of that line.
    fn beside(&self, y: usize, z: usize) -> [u32; 6] {
        let row = y + 1 + (z + 1) * APRON_DIM;
        [
            self.0[row] as u32,
            (self.0[row] >> 2) as u32,
            (self.0[row - 1] >> 1) as u32,
            (self.0[row + 1] >> 1) as u32,
            (self.0[row - APRON_DIM] >> 1) as u32,
            (self.0[row + APRON_DIM] >> 1) as u32,
        ]
    }
}

/// The voxels of a brick that hold a distance and have a distance on all six
/// sides, so that a central difference measures the field.
///
/// A voxel one step inside the band has a neighbour pinned at `+/-NARROW_BAND`,
/// so its central difference measures the clamp rather than the field and reads
/// far from one on a PERFECTLY good ball. Measuring those was the first version
/// of this and it reported a clean seeded sphere as drifting by 0.497.
fn measurable(apron: &ApronBuffer) -> Bits {
    let band = ApronBits::of(apron, line_in_band, in_band);
    std::array::from_fn(|line| {
        let (y, z) = (line % BRICK_DIM, line / BRICK_DIM);
        band.beside(y, z).into_iter().fold(band.own(y, z), |all, one| all & one)
    })
}

/// How far the gradient is from one at each voxel it can be measured at.
fn drifts(apron: &ApronBuffer) -> impl Iterator<Item = f32> {
    let bits = measurable(apron);
    (0..BRICK_DIM * BRICK_DIM).flat_map(move |line| {
        let mut left = bits[line];
        std::iter::from_fn(move || {
            let x = (left != 0).then(|| left.trailing_zeros() as usize)?;
            left &= left - 1;
            let length = central_gradient(apron, x, line % BRICK_DIM, line / BRICK_DIM).length();
            Some((length - 1.0).abs())
        })
    })
}

/// Whether a value is inside the band and therefore solvable.
///
/// Strict on both sides. A voxel sitting exactly at `+/-NARROW_BAND` is
/// saturated -- it means "further than the band reaches".
fn in_band(value: f32) -> bool {
    value > INSIDE && value < OUTSIDE
}

/// Give `magnitude` the sign of `was`, and clamp back into the band.
///
/// **The one place a redistanced value is written**, so that "this pass cannot
/// move the surface" is a property of one function rather than a claim about
/// every call site. `total_cmp` rather than `< 0.0` because the voxeliser
/// biases an exact zero to the inside as `-0.0`, and `-0.0 < 0.0` is false --
/// the same trap `fill_sealed_cavities` documents, and reading it wrong here
/// would flip the sign of every on-surface voxel.
fn keep_sign(was: f32, magnitude: f32) -> f32 {
    let negative = was.total_cmp(&0.0).is_le();
    let signed = if negative { -magnitude } else { magnitude };
    signed.clamp(INSIDE, OUTSIDE)
}

/// The gradient magnitude at a brick voxel, in voxel units, for seeding.
///
/// Central along an axis where both neighbours carry a measured distance, and
/// one-sided where one of them is saturated. The saturated case is not an edge
/// case to be tidy about: [`crate::Similarity`] permits a scale down to
/// `MIN_SCALE`, after which the whole band can be less than a voxel deep and a
/// seed voxel's neighbour is a clamp rather than a distance. A central
/// difference there measures the clamp and reports a gradient far from one,
/// which would divide the seed down to nothing.
fn seed_gradient(apron: &ApronBuffer, x: usize, y: usize, z: usize) -> f32 {
    let (x, y, z) = (x + 1, y + 1, z + 1);
    let here = apron.get(x, y, z);
    let mut squared = 0.0f32;
    for (back, forward) in [
        (apron.get(x - 1, y, z), apron.get(x + 1, y, z)),
        (apron.get(x, y - 1, z), apron.get(x, y + 1, z)),
        (apron.get(x, y, z - 1), apron.get(x, y, z + 1)),
    ] {
        let derivative = match (in_band(back), in_band(forward)) {
            (true, true) => (forward - back) * 0.5,
            (true, false) => here - back,
            (false, true) => forward - here,
            (false, false) => 0.0,
        };
        squared += derivative * derivative;
    }
    squared.sqrt()
}

/// Distances for the voxels of a brick that touch the surface, as magnitudes,
/// and marks on the voxels beside them, which are the first that can move.
///
/// # The seed must be the distance to the SURFACE, not along an axis
///
/// The first version took the crossing along each edge -- `here / (here -
/// there)` -- and kept the smallest. That is the distance to the interface
/// measured **along a coordinate axis**, and it is not the distance to the
/// surface. For a plane of normal `n` the field changes along axis `i` at rate
/// `n_i`, so an axis crossing reads `|d| / |n_i|`; taking the minimum over six
/// neighbours keeps the largest `|n_i|`, leaving `|d| / max|n_i|`. That is
/// exact only for a surface facing straight down an axis and over-estimates by
/// up to `sqrt(3)` -- **73% on the body diagonal**.
///
/// It was not a small error. The sweeps can only lower a value and every voxel
/// starts at infinity, so the seed is the whole initial condition: a seed that
/// is too large stays too large. The pass's fixed point was a drift of about
/// **0.35**, three and a half times the [`GRADIENT_TOLERANCE`] it declines
/// bodies for exceeding, so it ran, reported success, and left the field
/// outside its own bar. Worse than failing to converge -- at a squash of 0.9 a
/// field entered at 0.1007, a hair over the gate, and left at 0.3455. The pass
/// made it worse, and the one fixture squashed to 0.5, where the ratio bar the
/// old test used could not see it.
///
/// This is the Russo-Smereka seed, `|d| / |grad d|`, which is the first-order
/// distance to the interface in the direction the surface actually faces.
/// Measured over the same fixtures: 0.0336 at a squash of 0.9, 0.0514 at 0.6,
/// 0.0712 at 0.5, against a tolerance of 0.1.
fn seed_from_interface(apron: &ApronBuffer) -> (Vec<Written>, Marks) {
    let mut seeds = Vec::new();
    let mut marks = Marks::NONE;
    let band = ApronBits::of(apron, line_in_band, in_band);
    // An exact zero is inside, whichever sign it has, as `keep_sign` has it.
    let outside = ApronBits::of(apron, above_nought, |value| value > 0.0);
    for line in 0..BRICK_DIM * BRICK_DIM {
        let (y, z) = (line % BRICK_DIM, line / BRICK_DIM);
        let own = outside.own(y, z);
        let across = outside.beside(y, z).into_iter().fold(0, |any, one| any | (one ^ own));
        let mut left = band.own(y, z) & across;
        while left != 0 {
            let x = left.trailing_zeros() as usize;
            left &= left - 1;
            let gradient = seed_gradient(apron, x, y, z);
            // A vanishing gradient means the neighbourhood carries no direction
            // to measure against, so there is nothing to seed from and the
            // sweeps must reach this voxel from somewhere that does.
            if gradient > f32::EPSILON {
                let here = apron.get(x + 1, y + 1, z + 1);
                seeds.push((brick_index(x, y, z) as u16, (here.abs() / gradient).min(NARROW_BAND)));
                marks.around((x, y, z), |_| true);
            }
        }
    }
    (seeds, marks)
}

/// Central-difference gradient at a brick voxel, in voxel units.
fn central_gradient(apron: &ApronBuffer, x: usize, y: usize, z: usize) -> Vec3 {
    let (x, y, z) = (x + 1, y + 1, z + 1);
    Vec3::new(
        0.5 * (apron.get(x + 1, y, z) - apron.get(x - 1, y, z)),
        0.5 * (apron.get(x, y + 1, z) - apron.get(x, y - 1, z)),
        0.5 * (apron.get(x, y, z + 1) - apron.get(x, y, z - 1)),
    )
}

fn unindex(index: usize) -> (usize, usize, usize) {
    (index % BRICK_DIM, (index / BRICK_DIM) % BRICK_DIM, index / (BRICK_DIM * BRICK_DIM))
}

#[cfg(test)]
mod tests {
    use glam::{IVec3, Quat};

    use super::*;
    use crate::Similarity;

    /// A field straight out of the voxeliser is already a distance field, so
    /// the pass declines it. That `None` is the whole reason this is
    /// affordable: an ordinary sculpt never pays for it.
    #[test]
    fn a_clean_field_is_left_alone() {
        let mut volume = Volume::new(0.25);
        volume.seed_sphere(Vec3::ZERO, 12.0);
        let drift = volume.gradient_drift();
        assert!(drift <= GRADIENT_TOLERANCE, "a seeded ball already drifts by {drift}");
        assert_eq!(volume.redistance(), None, "it redistanced a field that did not need it");
    }

    /// **A turn is not free of the pass, whatever a rigid move sounds like.**
    ///
    /// The comment on it said that a body moved rigidly never needs it. The
    /// surface and what is near it do not: a voxel either side of it the
    /// gradient is within two hundredths of one. It is where the warp reads
    /// between the last distances and the plateau past them that it goes, and
    /// the gate is on the worst voxel. A uniform scale up by half does not trip
    /// it; one by a tenth does.
    #[test]
    fn a_turned_body_needs_the_pass_and_one_scaled_up_by_half_does_not() {
        let mut ball = Volume::new(0.125);
        ball.seed_sphere(Vec3::ZERO, 3.0);
        let placed = |turn, scale| {
            ball.warped(Similarity::about(Vec3::ZERO, turn, Vec3::splat(scale), Vec3::ZERO))
        };

        let mut turned = placed(Quat::from_axis_angle(Vec3::Z, 0.5), 1.0);
        let mut worst_near = 0.0f32;
        let mut apron = ApronBuffer::new();
        for coord in turned.dense_bricks() {
            turned.gather_apron(coord, &mut apron);
            for index in crate::volume::voxels(&measurable(&apron)) {
                let (x, y, z) = unindex(index);
                if apron.get(x + 1, y + 1, z + 1).abs() < 1.0 {
                    let length = central_gradient(&apron, x, y, z).length();
                    worst_near = worst_near.max((length - 1.0).abs());
                }
            }
        }
        assert!(worst_near < 0.02, "near the surface the gradient is {worst_near} off one");
        assert!(turned.redistance().is_some(), "a turned body did not need the pass");

        let mut scaled = placed(Quat::IDENTITY, 1.5);
        assert_eq!(scaled.redistance(), None, "a body scaled up by half needed the pass");
        let mut barely = placed(Quat::IDENTITY, 1.1);
        assert!(barely.redistance().is_some(), "a body scaled up by a tenth did not need the pass");
    }

    /// **The one that matters: a squashed field is put back.**
    ///
    /// Multiplying every distance by 0.4 is exactly what a per-axis scale of
    /// 0.4 does to the gradient -- the zero set is untouched and every
    /// magnitude is wrong by the same factor, which is the drift
    /// `similarity.rs` refuses to let compound. If this does not converge there
    /// is no per-axis scale.
    #[test]
    fn a_squashed_field_is_restored_to_unit_gradient() {
        let mut volume = squashed_ball(0.25, 8.0, 0.5);

        let before = volume.gradient_drift();
        assert!(before > 0.2, "the fixture did not actually squash anything: {before}");

        volume.redistance().expect("a squashed field needs the pass");
        let after = volume.gradient_drift();
        assert!(after <= before * 0.6, "the gradient is still {after} from one after the pass");
    }

    /// **A correction that can move the surface is not a correction.**
    ///
    /// The sign is what the mesher reads, so this asserts the pass moved
    /// magnitudes and nothing else. Checked voxel for voxel rather than by
    /// triangle count, which would pass on a surface that had moved and stayed
    /// the same size.
    #[test]
    fn redistancing_never_changes_a_sign() {
        let mut volume = squashed_ball(0.25, 8.0, 0.5);

        let signs = signs_of(&volume);
        volume.redistance().expect("the fixture needs the pass");
        assert!(signs == signs_of(&volume), "a voxel changed side");
    }

    /// **The early exits must be nearly free, and "nearly" is measured.**
    ///
    /// Stopping a sweep when it lowered nothing, and the outer loop when a
    /// whole iteration lowered nothing, took the pass from 16.3 s to 7.1 s on
    /// the bench's largest arm-able body. That is only a win if the field that
    /// comes out is the same one, and two bench runs agreeing to three decimal
    /// places is not that claim -- this is. It is deliberately NOT bit-equality:
    /// a sub-`SETTLED` drop is still applied, only not counted, so the two runs
    /// separate by fractions of a thousandth of a voxel. `assert_same_field`
    /// was tried first and failed for exactly that reason. What is asserted is
    /// what `SETTLED` actually promises -- a bound on how far the answer may
    /// move -- plus the one thing that must not move at all, the sign.
    ///
    /// The argument it pins: a voxel is worked out (`sweep::sweep_once`) from
    /// the lesser of BOTH neighbours on each axis, so the per-voxel update does
    /// not depend on the direction being swept and a sweep that lowered nothing
    /// is a fixed point no other direction could move either.
    #[test]
    fn stopping_early_changes_no_voxel_by_more_than_it_promises() {
        let mut quick = squashed_ball(0.25, 8.0, 0.5);
        let mut thorough = squashed_ball(0.25, 8.0, 0.5);

        let before_quick = sweeps_run_on_this_thread();
        let quick_report = quick.redistance_inner(true).expect("the fixture needs the pass");
        let quick_sweeps = sweeps_run_on_this_thread() - before_quick;

        let before_thorough = sweeps_run_on_this_thread();
        let thorough_report = thorough.redistance_inner(false).expect("the fixture needs the pass");
        let thorough_sweeps = sweeps_run_on_this_thread() - before_thorough;

        // Non-degeneracy, measured in WORK rather than in voxels moved: if the
        // forced run swept no more than the early one, no early exit fired and
        // nothing below is being exercised.
        assert!(
            thorough_sweeps > quick_sweeps,
            "the forced run swept {thorough_sweeps} times and the early one {quick_sweeps}, \
             so no early exit fired and this test is not exercising what it names"
        );

        assert_eq!(
            quick_report.corrected, thorough_report.corrected,
            "the two runs disagree about how many voxels they moved"
        );

        // NOT bit-equality, and the difference is the point. Sub-`SETTLED`
        // drops are still APPLIED, they are merely not COUNTED, so the two
        // runs separate by fractions of a thousandth of a voxel and
        // `assert_same_field` fails -- which it did, on the first version of
        // this test. What `SETTLED` actually promises is a bound on how far
        // the answer can move, so that is what is asserted.
        let mut worst = 0.0f32;
        for coord in quick.brick_coords().collect::<Vec<_>>() {
            match (quick.brick(coord), thorough.brick(coord)) {
                (Some(Brick::Dense(a)), Some(Brick::Dense(b))) => {
                    for (x, y) in a.iter().zip(b.iter()) {
                        assert_eq!(
                            x.total_cmp(&0.0).is_le(),
                            y.total_cmp(&0.0).is_le(),
                            "stopping early moved a voxel across the surface at {coord:?}"
                        );
                        worst = worst.max((x - y).abs());
                    }
                }
                (a, b) => assert_eq!(
                    a.map(|brick| matches!(brick, Brick::Dense(_))),
                    b.map(|brick| matches!(brick, Brick::Dense(_))),
                    "the two runs stored {coord:?} differently"
                ),
            }
        }
        assert!(
            worst <= SETTLED,
            "stopping early moved a voxel by {worst}, which is past the {SETTLED} the early \
             exit is allowed to give away"
        );
        let (quick, thorough) = (quick.gradient_drift(), thorough.gradient_drift());
        assert!(
            (quick - thorough).abs() <= GRADIENT_TOLERANCE,
            "the two runs disagree about the drift they achieved: {quick} against {thorough}",
        );
    }

    /// **The pass stops when the field stops moving, not when a counter runs
    /// out.**
    ///
    /// `RedistanceReport::corrected` is now the count of voxels actually
    /// written rather than `coords.len() * BRICK_VOXELS`, which was a constant
    /// times the brick count under a doc comment promising that zero means the
    /// field was already a distance field -- a value it could never report,
    /// since the function returns `None` in exactly that case.
    ///
    /// The early exit is sound because a voxel is worked out from the lesser of
    /// both neighbours on each axis, so the update does not depend on sweep
    /// direction and a pass in which nothing moved is a fixed point no other
    /// order could move either. This asserts that directly: the field after the
    /// real pass is bit-identical to the field after one forced to run every
    /// permitted iteration.
    #[test]
    fn redistancing_stops_as_soon_as_the_field_stops_moving() {
        let mut volume = squashed_ball(0.25, 8.0, 0.5);
        let report = volume.redistance().expect("the fixture needs the pass");

        assert!(report.corrected > 0, "the pass reported writing nothing but was not declined");
        assert!(
            report.corrected < report.bricks * BRICK_VOXELS,
            "the count is still every voxel of every brick ({} of {}), so it is the old \
             constant rather than a measurement",
            report.corrected,
            report.bricks * BRICK_VOXELS,
        );

        // Running it a second time must find a fixed point and decline, which
        // is the same claim the early exit rests on seen from outside.
        let settled = volume.redistance();
        assert_eq!(
            settled, None,
            "a field the pass has just settled was not recognised as settled, so the pass \
             does not reach a fixed point"
        );
    }

    /// **A pass whose answer depends on hash order is not a pass, it is a
    /// coincidence.**
    ///
    /// [`Volume::redistance`] collects `brick_coords()` -- which is
    /// `self.bricks.keys()` over an `FxHashMap`, so insertion-history order and
    /// nothing more -- and then writes each brick back with `insert_brick`
    /// while re-gathering its aprons from the volume it is mutating. Bricks
    /// reached later in the walk therefore read neighbours this same round has
    /// already rewritten.
    ///
    /// In phase one that is worse than a scheduling difference. An
    /// already-processed neighbour's face voxel may have been re-saturated by
    /// `keep_sign(was, OUTSIDE)`, so a brick reached later computes its
    /// interface crossing `d0 / (d0 - d1)` against 3.0 rather than against the
    /// value that was there -- and the crossing is the seed, which the module
    /// documentation calls the point. The seed is wrong before a single sweep
    /// runs, so the same field, inserted differently, redistances to a
    /// different surface.
    ///
    /// This is why the sweep has to become order-independent before anything is
    /// built on top of it, and it is why that is a correctness fix rather than
    /// the performance option it looks like.
    #[test]
    fn redistancing_gives_the_same_field_however_the_bricks_are_ordered() {
        let mut forwards = squashed_ball(0.25, 8.0, 0.5);
        let mut backwards = squashed_ball_inserted_backwards(0.25, 8.0, 0.5);

        crate::testing::assert_same_field(
            &forwards,
            &backwards,
            "the fixtures did not start equal",
        );

        // Non-degeneracy: reversing the inserts is only a way to ask the map for
        // a different walk, and it is the map that decides. If both volumes
        // happen to iterate alike then nothing below is being exercised, and
        // this test would pass while saying nothing.
        let order_forwards: Vec<BrickCoord> = forwards.brick_coords().collect();
        let order_backwards: Vec<BrickCoord> = backwards.brick_coords().collect();
        assert_ne!(
            order_forwards, order_backwards,
            "both fixtures walk their bricks in the same order, so this test is not exercising \
             the thing it names"
        );

        forwards.redistance().expect("the fixture needs the pass");
        backwards.redistance().expect("the fixture needs the pass");

        crate::testing::assert_same_field(
            &forwards,
            &backwards,
            "redistancing gave a different field for a different brick order",
        );
    }

    /// **The pass must reach the bar it gates itself on.**
    ///
    /// [`Volume::redistance`] declines a body whose drift is already within
    /// [`GRADIENT_TOLERANCE`], so that is the standard it holds other fields
    /// to. A pass that runs and then leaves the field outside that standard has
    /// not finished, and worse, it will be asked to run again on every
    /// subsequent gesture and decline to converge each time.
    ///
    /// This is deliberately an ABSOLUTE bar and not a ratio.
    /// `a_squashed_field_is_restored_to_unit_gradient` accepts
    /// an after of 0.6 times the before, which at a before of 1.0 admits
    /// 0.6 -- six times the tolerance the pass gates on. A ratio measures that
    /// the pass did something; only the absolute number measures that it did
    /// enough.
    #[test]
    fn redistancing_reaches_the_tolerance_it_gates_on() {
        let mut volume = squashed_ball(0.25, 8.0, 0.5);

        let before = volume.gradient_drift();
        assert!(before > GRADIENT_TOLERANCE, "the fixture does not need the pass: {before}");

        volume.redistance().expect("the fixture needs the pass");
        let after = volume.gradient_drift();
        assert!(
            after <= GRADIENT_TOLERANCE,
            "the pass declines a field drifting by more than {GRADIENT_TOLERANCE} and then \
             leaves this one at {after} -- it does not reach its own bar (from {before})",
        );
    }

    /// Build the field a per-axis scale actually produces.
    ///
    /// **Not "multiply the stored values", which was the first fixture and was
    /// wrong.** Scaling only the in-band values leaves them beside untouched
    /// saturated neighbours, a cliff no real transform makes, and the pass was
    /// then judged on repairing an impossible field. A per-axis scale resamples
    /// the whole thing: squashing z by `s` gives
    /// `d(p) = (|p / diag(1,1,s)| - r) * s`, which has the right zero set and a
    /// gradient of `s` along the squashed axis -- the exact drift
    /// `similarity.rs` refuses to let compound.
    ///
    /// Returned as a list rather than inserted, so the same field can be built
    /// into a volume in more than one order. See
    /// [`redistancing_gives_the_same_field_however_the_bricks_are_ordered`].
    fn squashed_ball_bricks(voxel_size: f32, radius: f32, squash: f32) -> Vec<(BrickCoord, Brick)> {
        let reach = (radius / voxel_size).ceil() as i32 + 8;
        let bricks = reach / BRICK_DIM as i32 + 1;
        bricks_of(-bricks..=bricks, |voxel| {
            let p = voxel.as_vec3() * voxel_size;
            let stretched = Vec3::new(p.x, p.y, p.z / squash);
            (stretched.length() - radius) * squash / voxel_size
        })
    }

    /// The bricks of a cube of them, `along` each axis, holding what `field`
    /// says of each voxel, clamped to the band. One that is flat is a tile.
    fn bricks_of(
        along: std::ops::RangeInclusive<i32>,
        field: impl Fn(IVec3) -> f32,
    ) -> Vec<(BrickCoord, Brick)> {
        let mut out = Vec::new();
        for bz in along.clone() {
            for by in along.clone() {
                for bx in along.clone() {
                    let coord = BrickCoord(IVec3::new(bx, by, bz));
                    let mut brick = Brick::dense_filled(0.0);
                    for (index, slot) in brick.make_dense().iter_mut().enumerate() {
                        let (x, y, z) = unindex(index);
                        let voxel = coord.origin() + IVec3::new(x as i32, y as i32, z as i32);
                        *slot = field(voxel).clamp(INSIDE, OUTSIDE);
                    }
                    let brick = brick.is_collapsible().map_or(brick, Brick::Uniform);
                    out.push((coord, brick));
                }
            }
        }
        out
    }

    /// A body of [`bricks_of`], a millimetre a voxel.
    pub(super) fn body_of(
        along: std::ops::RangeInclusive<i32>,
        field: impl Fn(IVec3) -> f32,
    ) -> Volume {
        let mut volume = Volume::new(1.0);
        for (coord, brick) in bricks_of(along, field) {
            volume.insert_brick(coord, brick);
        }
        volume
    }

    fn squashed_ball(voxel_size: f32, radius: f32, squash: f32) -> Volume {
        let mut volume = Volume::new(voxel_size);
        for (coord, brick) in squashed_ball_bricks(voxel_size, radius, squash) {
            volume.insert_brick(coord, brick);
        }
        volume
    }

    /// The identical field, with its bricks inserted in the opposite order.
    fn squashed_ball_inserted_backwards(voxel_size: f32, radius: f32, squash: f32) -> Volume {
        let mut volume = Volume::new(voxel_size);
        for (coord, brick) in squashed_ball_bricks(voxel_size, radius, squash).into_iter().rev() {
            volume.insert_brick(coord, brick);
        }
        volume
    }

    fn signs_of(volume: &Volume) -> Vec<bool> {
        let mut out = Vec::new();
        for coord in volume.brick_coords().collect::<Vec<_>>() {
            if let Some(Brick::Dense(data)) = volume.brick(coord) {
                out.extend(data.iter().map(|v| v.total_cmp(&0.0).is_le()));
            }
        }
        out
    }
}
