// SPDX-License-Identifier: AGPL-3.0-only

//! The smoothing of a stroke that lays one layer: the layer as it was laid,
//! blurred, and read back as a distance.
//!
//! # Why a layer's smoothing is not a stamp's
//!
//! A stamp of Smooth moves the surface a voxel at most toward a blurred
//! copy of the field, and a stroke is its stamps one after another, each on
//! what the last left ([`super`]). A layer has no "one after another": each
//! voxel is what the one stamp that covered it best made of the field as it
//! was before the stroke (`brush/compound/layer.rs`). Until this was built a
//! layer's smoothing was one blend toward the mean of the six neighbours and
//! no more however the stroke was drawn, which took a bump of two voxels
//! down to 1.78 where one pass of the same brush with build-up on left
//! 0.18, and on a brush that levels to a plane it did nothing at all, the
//! plane having the last word (the maintainer, 2026-12-13: "the smooth
//! slider appears to have no effect", and "Clay strips is where smoothing
//! seems to work very poorly").
//!
//! So a layer's smoothing is one thing, and the last a stamp does (the
//! maintainer, the same day: "Smooth for every brush should be the last
//! step"): the layer is laid with no smoothing in it, and then each voxel
//! the stroke has covered goes toward **where a blur of the layer as laid
//! puts the surface**, as much of the way as the most any stamp gave it
//! says. What was laid and how much each voxel was given are all it is made
//! from, so a second pass over the same ground, which changes neither,
//! moves nothing.
//!
//! # A distance, read back from the blur
//!
//! The field holds distances for three voxels either side of the surface
//! and is clamped past them, and the blur of that is not a distance: it is
//! nought where the blurred surface is, and flatter than one everywhere, by
//! more the further from the surface. A stamp of Smooth gets round that by
//! reading the blur only at the surface, below each voxel along the field's
//! own normal, which is right for a move of a voxel. A layer's move is as
//! far as the blur says: a knob the blur takes away is all of it outside
//! afterwards, the voxels deep in it too, which hold the end of the band and
//! have no normal to read along.
//!
//! What a blur as wide as this one makes of a flat surface is known: the
//! blur of a clamped ramp, which rises all the way through the band and so
//! can be read backwards ([`Back`]). Read back, the blur of a flat surface
//! is the distance from it again, to the table's step. Of a surface that
//! bends it is the distance from the blurred surface near it, and of the
//! right sign everywhere, which is what a voxel needs to hold.
//!
//! # One grid for every copy
//!
//! A stamp of Smooth anchors its copy's grid at the stamp, so that nothing
//! of the grid is left in the surface by a stroke of stamps that compound.
//! A layer's stamps do not compound: what one writes stays, beside what the
//! next writes from a copy of its own. So every copy is on the lattice's own
//! grid, and two of the same layer hold the same cells where they overlap,
//! to the bit. That is what makes a layer's smoothing the same whichever
//! stamp wrote it last.
//!
//! A copy is made for each stamp that changes what was laid, over that
//! stamp's box and as far round it as a change can be seen through the blur
//! ([`laid_margin`]). One kept for the whole stroke was built first, when
//! the blur was of the field before the stroke; the layer as laid changes
//! with every stamp.

use glam::{IVec3, Vec3};

use super::{LEAST_REACH, Over, Plan, ReachScratch, Smoothed, reach_voxels, smoothed_over};
use crate::brick::{INSIDE, NARROW_BAND, OUTSIDE};
use crate::volume::Volume;

/// The steps a layer's blur widens by, one to the next: a width is taken to
/// the nearest of them. A pen that sizes the brush by its pressure changes
/// the width at every stamp, and the table a blur is read back by serves
/// only the width it was made at ([`Back`]): at a tenth a step, a stroke
/// that swells to twice its size makes a table for that seven times and
/// not at every stamp.
const WIDER: f32 = 1.1;

/// How many steps the table that reads a blur back has, from nought to the
/// end of the band.
const STEPS: usize = 256;

/// By how much a cell has to be past where the blur reads back as an end of
/// the band before a region of such cells is said to hold that end: the
/// reads between cells are sums of products, and may come out a rounding
/// under the least of what they are read between.
const PAST: f32 = 1.0e-3;

/// How wide a layer's blur is for a brush of this radius, both in voxels:
/// what a stamp of Smooth reaches ([`reach_voxels`]) and never under
/// [`LEAST_REACH`], the least a copy on a grid of cells can be made at, to
/// the nearest of [`WIDER`]'s steps.
///
/// A brush that builds up and reaches less than that is the six neighbours'
/// blend alone, stamp after stamp. One blend is all a layer could have of
/// that, which is next to nothing, so a small brush's layer is blurred as
/// the smallest brush that reaches is.
pub fn laid_reach(radius_voxels: f32) -> f32 {
    let sigma = reach_voxels(radius_voxels).max(LEAST_REACH);
    let steps = ((sigma / LEAST_REACH).ln() / WIDER.ln()).round();
    LEAST_REACH * WIDER.powf(steps)
}

/// How far from a voxel anything the blur at it is made of can be, in
/// voxels along each axis, for a brush of this radius: a change to the
/// field is seen through the blur no further off than this.
///
/// Arithmetic: a read is made through the three cells nearest a point,
/// whose voxels are within two cells of it; each is the kernel's half width
/// of cells either way; and one cell more for where a cell's middle is
/// taken to be when not all of its rows are read.
pub(crate) fn laid_margin(radius_voxels: f32) -> i32 {
    let plan = Plan::new(IVec3::ZERO, IVec3::ZERO, IVec3::ZERO, laid_reach(radius_voxels));
    (plan.reach + 3) * plan.step
}

/// The working memory a layer's blurred copies are made in, and the table
/// they are read back by.
#[derive(Debug, Default)]
pub(crate) struct LaidScratch {
    scratch: ReachScratch,
    back: Back,
    /// The width the table was made for, as its bits.
    back_for: Option<u32>,
    /// How many copies have been made: what a test counts.
    #[cfg(test)]
    made: usize,
    /// For each cell of the copy last made, whether a read made nearest it
    /// is the end of the band whatever the point: [`ALL_INSIDE`],
    /// [`ALL_OUTSIDE`], or [`MIXED`].
    ends: Vec<u8>,
    /// Room to work `ends` out in.
    working: Vec<u8>,
}

/// A cell that is not past either end of the band, or has a neighbour that
/// is not past the same one.
const MIXED: u8 = 0;
/// A cell that, with the 26 round it, is past the inside end of the band.
const ALL_INSIDE: u8 = 1;
/// A cell that, with the 26 round it, is past the outside end of the band.
const ALL_OUTSIDE: u8 = 2;

impl LaidScratch {
    /// How many copies this has made, over every stroke.
    #[cfg(test)]
    pub(crate) fn made(&self) -> usize {
        self.made
    }

    /// The blurred copy of `volume` with `over` laid over it, for a brush
    /// of `radius` voxels, readable over the voxel box `need`.
    pub(crate) fn ready(
        &mut self,
        volume: &Volume,
        over: Option<Over<'_>>,
        radius: f32,
        need: (IVec3, IVec3),
    ) -> Laid<'_> {
        let sigma = laid_reach(radius);
        let plan = Plan::new(IVec3::ZERO, need.0, need.1, sigma);
        if self.back_for != Some(sigma.to_bits()) {
            self.back = Back::of(&plan);
            self.back_for = Some(sigma.to_bits());
        }
        // Two cells more than the box each way, so that no read in the box
        // is held to the grid's rim: a read that is, is not the read
        // another copy makes of the same point.
        let pad = IVec3::splat(2 * plan.step);
        #[cfg(test)]
        {
            self.made += 1;
        }
        let smoothed = smoothed_over(
            volume,
            IVec3::ZERO,
            need.0 - pad,
            need.1 + pad,
            sigma,
            false,
            over,
            &mut self.scratch,
        );
        ends_of(&smoothed, self.back.whole + PAST, &mut self.ends, &mut self.working);
        Laid { smoothed, back: &self.back, ends: &self.ends }
    }
}

/// Which cells of a copy have a read made nearest them at one end of the
/// band whatever the point: the cell and the 26 round it all at least
/// `least` past the same end, since a read is a mean of those 27. A cell at
/// the grid's rim is never one, and no read is made nearest it.
///
/// Most of what a brush covers is not near the surface, and a read there
/// is 27 cells and a table for an answer that is known. Measured in
/// `what_a_layer_costs`: see `docs/PERFORMANCE.md`.
fn ends_of(smoothed: &Smoothed<'_>, least: f32, ends: &mut Vec<u8>, working: &mut Vec<u8>) {
    let Smoothed { dims, cells, .. } = *smoothed;
    let (across, up, deep) = (dims.x as usize, dims.y as usize, dims.z as usize);
    let count = across * up * deep;
    ends.clear();
    ends.extend(cells[..count].iter().map(|cell| {
        if cell[0] <= -least {
            ALL_INSIDE
        } else if cell[0] >= least {
            ALL_OUTSIDE
        } else {
            MIXED
        }
    }));
    // A cell and its two neighbours along each axis in turn.
    for stride in [1, across, across * up] {
        working.clear();
        working.extend_from_slice(ends);
        for index in 0..count {
            let same = index >= stride
                && index + stride < count
                && working[index - stride] == working[index]
                && working[index + stride] == working[index];
            if !same {
                ends[index] = MIXED;
            }
        }
    }
    // The rim, where a neighbour "along the axis" was the far end of the
    // row before or after.
    for z in 0..deep {
        for y in 0..up {
            let line = (y + z * up) * across;
            let rim = z == 0 || z + 1 == deep || y == 0 || y + 1 == up;
            if rim {
                ends[line..line + across].fill(MIXED);
            } else {
                ends[line] = MIXED;
                ends[line + across - 1] = MIXED;
            }
        }
    }
}

/// A layer's blurred copy, ready to be read.
pub(crate) struct Laid<'a> {
    smoothed: Smoothed<'a>,
    back: &'a Back,
    ends: &'a [u8],
}

impl Laid<'_> {
    /// How far the point is from where the blur puts the surface, in
    /// voxels and held to the band, inside negative: what a voxel there
    /// holds once all of the layer's smoothing is laid. `point` is in
    /// voxels.
    #[inline]
    pub(crate) fn distance(&self, point: Vec3) -> f32 {
        let (middle, past) = self.nearest(point);
        let dims = self.smoothed.dims;
        let cell = middle[0] + (middle[1] + middle[2] * dims.y as usize) * dims.x as usize;
        match self.ends[cell] {
            ALL_INSIDE => INSIDE,
            ALL_OUTSIDE => OUTSIDE,
            _ => self.back.read(self.blur(middle, past)),
        }
    }

    /// The cell nearest a point given in voxels, never one at the grid's
    /// rim, and how far past its middle the point is along each axis, in
    /// cells.
    #[inline]
    fn nearest(&self, point: Vec3) -> ([usize; 3], [f32; 3]) {
        let Smoothed { origin, inverse_step, dims, .. } = self.smoothed;
        let (point, origin) = (point.to_array(), origin.to_array());
        let (mut middle, mut past) = ([0_usize; 3], [0.0_f32; 3]);
        for axis in 0..3 {
            let last = (dims[axis] - 2) as f32;
            let grid = ((point[axis] - origin[axis]) * inverse_step).clamp(0.5, last + 0.5);
            let nearest = (grid + 0.5).floor().clamp(1.0, last);
            (middle[axis], past[axis]) = (nearest as usize, grid - nearest);
        }
        (middle, past)
    }

    /// The blur at a point `past` the middle of the cell `middle`, as
    /// [`Laid::nearest`] gives them: read between the three cells nearest
    /// the point along each axis, and held to the grid at its rim.
    ///
    /// Not between the two either side, straight, as a stamp of Smooth
    /// reads it ([`Smoothed::at`]). That read bends at every cell's middle,
    /// and a layer writes what it reads: under a brush of 24 voxels, cells
    /// three across, the surface came out crossed by a lattice of faint
    /// creases three voxels apart, seen in a picture of it. A stamp of
    /// Smooth moves a voxel at most toward each of many copies on grids of
    /// their own, and nothing of any one is left. Read through three cells
    /// by a curve (a quadratic B-spline) the blur has no bends, and is as
    /// much wider at every point: a quarter of a cell's width, squared,
    /// which [`Back::of`] counts.
    #[inline]
    fn blur(&self, middle: [usize; 3], past: [f32; 3]) -> f32 {
        let Smoothed { dims, cells, .. } = self.smoothed;
        let shares = past.map(|past| {
            [
                0.5 * (0.5 - past) * (0.5 - past),
                0.75 - past * past,
                0.5 * (0.5 + past) * (0.5 + past),
            ]
        });
        let (row, plane) = (dims.x as usize, (dims.x * dims.y) as usize);
        let first = (middle[0] - 1) + (middle[1] - 1) * row + (middle[2] - 1) * plane;
        let mut blur = 0.0;
        for (z, share_z) in shares[2].iter().enumerate() {
            let mut across = 0.0;
            for (y, share_y) in shares[1].iter().enumerate() {
                let line = first + y * row + z * plane;
                across += share_y
                    * (cells[line][0] * shares[0][0]
                        + cells[line + 1][0] * shares[0][1]
                        + cells[line + 2][0] * shares[0][2]);
            }
            blur += share_z * across;
        }
        blur
    }

    /// Whether [`Laid::distance`] is `end`, one of the band's two, at every
    /// point of the voxel box `lo` to `hi`: nothing of the blurred surface
    /// is within the band of any of it.
    pub(crate) fn holds(&self, lo: IVec3, hi: IVec3, end: f32) -> bool {
        let Smoothed { origin, inverse_step, dims, cells, .. } = self.smoothed;
        // The cells a read anywhere in the box is made between: the one
        // nearest and one either side of it.
        let cell = |voxel: IVec3, more: i32| {
            let at = ((voxel.as_vec3() - origin) * inverse_step).floor().as_ivec3();
            (at + IVec3::splat(more)).clamp(IVec3::ZERO, dims - IVec3::ONE)
        };
        let (first, last) = (cell(lo, -1), cell(hi, 2));
        let least = self.back.whole + PAST;
        let (row, plane) = (dims.x as usize, (dims.x * dims.y) as usize);
        for z in first.z..=last.z {
            for y in first.y..=last.y {
                let line = y as usize * row + z as usize * plane;
                let run = &cells[line + first.x as usize..=line + last.x as usize];
                let past = if end > 0.0 {
                    run.iter().all(|cell| cell[0] >= least)
                } else {
                    run.iter().all(|cell| cell[0] <= -least)
                };
                if !past {
                    return false;
                }
            }
        }
        true
    }
}

/// What reads a blur back as a distance: for each value the blur of a flat
/// surface can have, how far from the surface it has it.
///
/// The field across a flat surface is a ramp, the distance, clamped at the
/// band's ends. Blurred by a Gaussian of width `σ` it is the mean of the
/// clamped ramp under that Gaussian, which has a closed form and rises
/// through the whole band, so each value of it is one distance. The table
/// is that, backwards, for one side of the surface; the other is its
/// mirror.
#[derive(Debug, Default)]
struct Back {
    /// The distance at each of [`STEPS`] and one values of the blur, evenly
    /// from nought to the end of the band, and never past the band's end.
    distance: Vec<f32>,
    /// The least value of the blur from which the distance is all of the
    /// band, to the bit.
    whole: f32,
}

impl Back {
    /// The table for a copy on `plan`'s grid.
    ///
    /// The width is not the Gaussian's alone. A cell is the mean of its
    /// voxels, the kernel is cut short and laid on cells, and a read is
    /// made through three cells: each a blur of its own, and their widths
    /// add as squares ([`Back::width`]).
    fn of(plan: &Plan) -> Back {
        let sigma = Back::width(plan);

        let band = f64::from(NARROW_BAND);
        let distance: Vec<f32> = (0..=STEPS)
            .map(|index| {
                let value = band * index as f64 / STEPS as f64;
                // On the surface, and past the blur of the band's end, to
                // the bit.
                if index == 0 {
                    return 0.0;
                }
                if blurred_ramp(band, sigma) <= value {
                    return NARROW_BAND;
                }
                // The ramp's blur rises with the distance: halve to it.
                let (mut low, mut high) = (0.0_f64, band);
                for _ in 0..40 {
                    let middle = (low + high) * 0.5;
                    if blurred_ramp(middle, sigma) < value {
                        low = middle;
                    } else {
                        high = middle;
                    }
                }
                ((low + high) * 0.5) as f32
            })
            .collect();
        let first = distance.iter().position(|far| *far == NARROW_BAND).unwrap_or(STEPS);
        Back { distance, whole: NARROW_BAND * first as f32 / STEPS as f32 }
    }

    /// How wide the blur a copy on `plan`'s grid is read as, in voxels: the
    /// root of the sum of the squares of its three blurs' widths
    /// (arithmetic: a cell of `n` voxels is a box of variance
    /// `(n² - 1) / 12`, the kernel's is its weights' own, and the curve a
    /// read is made through is `n² / 4` wherever the point is).
    fn width(plan: &Plan) -> f64 {
        let step = f64::from(plan.step);
        let half = (plan.kernel.len() / 2) as i64;
        let kernel: f64 = plan
            .kernel
            .iter()
            .enumerate()
            .map(|(index, weight)| {
                let off = (index as i64 - half) as f64 * step;
                f64::from(*weight) * off * off
            })
            .sum();
        (kernel + (step * step - 1.0) / 12.0 + step * step / 4.0).sqrt()
    }

    /// The distance a blur of `value` is read back as, held to the band.
    #[inline]
    fn read(&self, value: f32) -> f32 {
        let along = (value.abs() * (STEPS as f32 / NARROW_BAND)).min(STEPS as f32);
        // Not below nought, so the cast is the floor.
        let index = (along as usize).min(STEPS - 1);
        let (near, far) = (self.distance[index], self.distance[index + 1]);
        // Written so that between two steps that hold the band's end the
        // answer is the band's end, to the bit.
        let distance = near + (far - near) * (along - index as f32);
        if value < 0.0 { -distance } else { distance }
    }
}

/// The blur by a Gaussian of width `sigma` of a ramp clamped at `band`
/// either side of nought, at `distance` along it: the mean of
/// `clamp(distance + sigma * Z)` for a standard normal `Z`.
fn blurred_ramp(distance: f64, sigma: f64) -> f64 {
    let band = f64::from(NARROW_BAND);
    let (low, high) = ((-band - distance) / sigma, (band - distance) / sigma);
    let density = |z: f64| (-0.5 * z * z).exp() / (2.0 * std::f64::consts::PI).sqrt();
    let below = |z: f64| 0.5 * (1.0 + erf(z / std::f64::consts::SQRT_2));
    -band * below(low)
        + band * (1.0 - below(high))
        + distance * (below(high) - below(low))
        + sigma * (density(low) - density(high))
}

/// The error function, to 1.5 parts in ten million (Abramowitz and Stegun,
/// 7.1.26).
fn erf(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let series = t
        * (0.254_829_592
            + t * (-0.284_496_736
                + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429))));
    let value = 1.0 - series * (-x * x).exp();
    if x < 0.0 { -value } else { value }
}

// What a point deep inside or far outside holds is one of the band's ends,
// which is what the table's last step is.
const _: () = assert!(INSIDE == -NARROW_BAND && OUTSIDE == NARROW_BAND);

#[cfg(test)]
mod tests {
    use super::*;

    /// A ball of thirty voxels.
    fn ball() -> Volume {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::splat(48.0), 30.0);
        volume
    }

    /// Two copies of one field hold the same cells where their boxes
    /// overlap, to the rims of both, so two stamps that write neighbouring
    /// voxels from one each leave no seam between them; what a copy reads
    /// back on the ball is the distance from a ball a little smaller, as a
    /// blur makes of one; and a change to the field is seen through the
    /// blur no further off than [`laid_margin`] says.
    #[test]
    fn two_copies_agree_and_a_change_is_seen_no_further_than_the_margin() {
        let mut volume = ball();
        let radius = 12.0;
        let (mut one, mut other) = (LaidScratch::default(), LaidScratch::default());
        let here = (IVec3::new(30, 60, 30), IVec3::new(60, 90, 60));
        let there = (IVec3::new(41, 55, 37), IVec3::new(71, 85, 67));
        let (lo, hi) = (here.0.max(there.0), here.1.min(there.1));
        let read = |laid: &Laid<'_>, lo: IVec3, hi: IVec3| {
            let mut all = Vec::new();
            for z in lo.z..=hi.z {
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        all.push(laid.distance(IVec3::new(x, y, z).as_vec3()));
                    }
                }
            }
            all
        };
        {
            let first = one.ready(&volume, None, radius, here);
            let second = other.ready(&volume, None, radius, there);
            let mut near = 0;
            // How many reads were of each kind: made, and known to be the
            // inside and the outside end of the band.
            let mut short = [0_usize; 3];
            for z in lo.z..=hi.z {
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        let point = IVec3::new(x, y, z).as_vec3();
                        let (a, b) = (first.distance(point), second.distance(point));
                        assert_eq!(a.to_bits(), b.to_bits(), "two copies differ at {point}");
                        // The read that is known without being made is the
                        // read made.
                        let (middle, past) = first.nearest(point);
                        let long = first.back.read(first.blur(middle, past));
                        assert_eq!(
                            a.to_bits(),
                            long.to_bits(),
                            "a read at {point} was cut short wrongly"
                        );
                        let dims = first.smoothed.dims;
                        let cell =
                            middle[0] + (middle[1] + middle[2] * dims.y as usize) * dims.x as usize;
                        short[usize::from(first.ends[cell])] += 1;
                        // A ball of 30 under a blur 3 wide comes in by
                        // about 0.3 (arithmetic: the square of the width
                        // over the radius).
                        let out = (point - Vec3::splat(48.0)).length() - 30.0;
                        if out.abs() < 1.5 {
                            near += 1;
                            assert!(
                                (a - out - 0.3).abs() < 0.2,
                                "{out} voxels out of the ball was read back as {a}"
                            );
                        }
                    }
                }
            }
            assert!(near > 1000, "the boxes overlap the surface at {near} points only");
            assert!(
                short.iter().all(|count| *count > 500),
                "reads made, and known inside and outside: {short:?}"
            );
            // Deep inside and far outside, the band's ends and nothing else.
            assert!(first.holds(IVec3::new(40, 60, 40), IVec3::new(50, 64, 50), INSIDE));
            assert!(!first.holds(IVec3::new(40, 60, 40), IVec3::new(50, 76, 50), INSIDE));
            assert!(first.holds(IVec3::new(40, 88, 40), IVec3::new(50, 90, 50), OUTSIDE));
            assert!(!first.holds(IVec3::new(40, 80, 40), IVec3::new(50, 90, 50), OUTSIDE));
            assert!(!first.holds(IVec3::new(40, 88, 40), IVec3::new(50, 90, 50), INSIDE));
            // And where it says so, every read is that end to the bit.
            for y in 60..=64 {
                assert_eq!(first.distance(Vec3::new(45.3, y as f32, 44.6)), INSIDE);
            }
        }

        // A dent in the top of the ball changes the blur within the margin
        // of it, and nowhere past that.
        let before = read(&one.ready(&volume, None, radius, here), here.0, here.1);
        let dent = (IVec3::new(46, 76, 46), IVec3::new(49, 79, 49));
        volume.edit_voxels(dent.0, dent.1, |_, _, value| value + 1.0);
        let after = read(&one.ready(&volume, None, radius, here), here.0, here.1);
        let margin = laid_margin(radius);
        let (mut index, mut changed) = (0, 0);
        for z in here.0.z..=here.1.z {
            for y in here.0.y..=here.1.y {
                for x in here.0.x..=here.1.x {
                    let voxel = IVec3::new(x, y, z);
                    let off = (dent.0 - voxel).max(voxel - dent.1).max_element();
                    if before[index].to_bits() != after[index].to_bits() {
                        changed += 1;
                        assert!(off <= margin, "the blur changed {off} voxels from the dent");
                    }
                    index += 1;
                }
            }
        }
        assert!(changed > 100, "the dent changed the blur at {changed} voxels only");
        assert_eq!(one.made(), 3);
    }

    /// The table reads the blur of a flat surface back as the distance from
    /// it, is the band's end to the bit past where the blur is whole, and is
    /// the same either side of the surface.
    #[test]
    fn a_blurred_ramp_is_read_back_as_its_distance() {
        for sigma in [LEAST_REACH, 3.0, 7.5, 20.0] {
            let plan = Plan::new(IVec3::ZERO, IVec3::ZERO, IVec3::splat(8), sigma);
            let back = Back::of(&plan);
            let width = Back::width(&plan);
            for tenth in 0..=28 {
                let distance = f64::from(tenth) * 0.1;
                let value = blurred_ramp(distance, width) as f32;
                let read = back.read(value);
                assert!(
                    (f64::from(read) - distance).abs() < 0.03,
                    "at a width of {sigma}, {distance} voxels out was read back as {read}"
                );
                assert_eq!(back.read(-value), -read);
            }
            assert_eq!(back.read(NARROW_BAND), OUTSIDE);
            assert_eq!(back.read(-NARROW_BAND), INSIDE);
            assert_eq!(back.read(back.whole), OUTSIDE);
            assert_eq!(back.read(-(back.whole + (NARROW_BAND - back.whole) * 0.37)), INSIDE);
            assert_eq!(back.read(0.0), 0.0);
        }
    }

    /// A width is taken to a step, the same step for widths near it, and
    /// never under the least a copy is made at.
    #[test]
    fn a_layers_reach_goes_by_steps_and_never_under_the_least() {
        assert_eq!(laid_reach(1.0), LEAST_REACH);
        assert_eq!(laid_reach(7.0), LEAST_REACH);
        let (one, other) = (laid_reach(38.0), laid_reach(39.0));
        assert_eq!(one, other, "a brush a fortieth bigger had a copy of its own");
        assert!((one / 9.5 - 1.0).abs() < 0.06, "a brush of 38 voxels reaches {one}, not 9.5");
        assert!(laid_reach(80.0) > laid_reach(40.0) * 1.8);
    }
}
