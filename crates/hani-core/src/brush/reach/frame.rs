// SPDX-License-Identifier: AGPL-3.0-only

//! The wider move of a frame's stamps of Smooth, made once at the frame's
//! end.
//!
//! # Why
//!
//! A stamp of Smooth that reaches further is two writes in one: the blend
//! toward the six neighbours, which is the stamp it always was and costs what
//! it always did, and the wider move toward a smoothed copy of the field,
//! which reads the copy at every voxel near the surface and wants a copy over
//! the stamp's box. Every stamp made both, and with eight pointer events to a
//! frame the 3 mm brush on a voxel of 0.0625 mm cost 76 ms a frame where Draw
//! cost 11.5 (`what_a_stroke_costs`, round three, `docs/PERFORMANCE.md`).
//!
//! So every stamp of a brush that only smooths makes the first of the two
//! in its edit, the old Smooth stamp to the bit and at its cost, and is kept:
//! its middle, radius, gain, slope, pattern and tip. The wider move of the
//! kept stamps is made once, over their boxes, against one copy, a brick to a
//! core: at the frame's end, where the caller says where its frames end
//! ([`crate::BrushScratch::smooth_by_frames`],
//! [`crate::BrushScratch::finish_frame`]), and otherwise at the stamp's own.
//!
//! The first stamp of a frame was made whole in its edit until issue 274,
//! which a frame of one paid less for. It cannot be with the move below,
//! which goes past the stamp's ball and takes further steps
//! (`docs/PERFORMANCE.md`).
//!
//! Kept and not added up voxel by voxel as the stamps went: the stamp's own
//! write is then what it always was, and a sum kept beside each voxel of the
//! band was a second stream of memory as large as the field's, half as dear
//! again a stamp (`examples/stroke_work.rs`, round four). A stamp's weight at
//! a voxel is a falloff of its distance from the middle, which is as cheap to
//! work out again at the end.
//!
//! # The move (issue 274)
//!
//! For each voxel near the surface, in the field the frame's blends left:
//!
//! - Its foot is the nearest point of its own surface to it, and its base the
//!   nearest point to that foot of the blurred surface, which the copy says
//!   the way to and the distance of however far it is (`reach/way.rs`).
//! - A stamp's weight is asked where the line from the voxel to its base
//!   comes nearest the stamp's middle, not at the voxel. So a lump whose
//!   ground is under the brush comes down whole, its top with its sides, and
//!   its voxels past the ball move too, as far past as [`TALL`] of the
//!   radius.
//! - What only stands near that ground, a shelf over it or an arm beside it,
//!   and the air on the far side of what is stroked, has none of the move:
//!   the weight is times how much the foot is joined to the ground under the
//!   stamps (`frame/joined.rs`).
//! - `n` stamps that weigh `fᵢ` there have `1 - (1 - Σ fᵢ / n)ⁿ` of the way
//!   to make: what `n` stamps one after another would, where their weights
//!   are alike, as the weights of stamps a quarter of a radius apart are.
//! - The first step is that share of the way the blur's value says, held to
//!   `Σ fᵢ mᵢ`, `mᵢ` the most a stamp may move the surface. Then up to
//!   [`FURTHER`] steps of at most a voxel each, the way read afresh for each,
//!   until [`SHARE`] of the share of the whole way to the base is made. So a
//!   tall lump comes down faster than a low one, and they go together.
//! - Each step is times the field's gradient along the way, and the mask is
//!   let in as it is written ([`super::super::admit`]). A voxel the mask holds
//!   by half is so let in once a step, and moves by more than half of what a
//!   free one does.
//!
//! What it replaced asked a stamp's weight at the voxel, and moved it once: a
//! lump taller than the brush lost its sides and kept its top, and became a
//! needle, a blade, or a piece hanging loose.
//!
//! # By frames and stamp by stamp
//!
//! Not the same to the letter. A frame of `n` stamps has `n` voxels and
//! [`FURTHER`] more to go, where `n` frames of one have that `n` times over,
//! so what a first pass leaves of a steep lump hangs on how the stamps fall
//! into frames: 2.15 to 4.37 voxels of a horn 12 high, over eight ways to
//! fall, against 1.29 to 1.70 before issue 274, and within about 0.15 of that
//! after the third pass (a brush of 20 at 0.8, measured by the review of pull
//! request 712). Over ground that is not steep the two
//! are within a fifth of the move (`frame_tests.rs`, `frames_table`).
//!
//! The copy is made at a group's first kept stamp, from the field before its
//! blend; and the group has one reach, where the brush's size changed along
//! it: the mean of its stamps', each by how much it moves (its strength,
//! pressure and degree). Made at the frame's end instead, the copy was of the
//! field the frame's blends had shrunk, and a crease showed across a knob in
//! the offscreen picture.
//!
//! # A few at a time, and before anything else
//!
//! A frame holds [`MOST_KEPT`] stamps at most, each with its mirrored twins;
//! the stamp after them ends the frame and is the first of the next. Any
//! stamp of another brush ends the frame before it writes, and the
//! application ends one on every way out of a frame and of a stroke. A voxel
//! the frame's end leaves near nought with no crossing beside it is taken to
//! its side's half voxel (`reach/tidy.rs`).
//! The copy and the kept stamps outlive only Smooth's own writes: see
//! [`super::ReachScratch::stamped`].
//!
//! # Stamps far apart
//!
//! Stamps whose boxes meet are a group, with one copy; a stamp's mirror
//! twin, whose box is across the body, is a group of its own, so a
//! symmetric stroke makes a copy a twin a frame.
//!
//! # What is not kept
//!
//! A brush of actions that smooths and does more (`super::super::compound`)
//! makes its wider move inside its own write, by the rule before issue 274
//! ([`super::Further`]), and so does a press of Smooth all over
//! (`reach/press.rs`).

use glam::{IVec3, Vec3};
use rayon::prelude::*;

use super::{ReachScratch, Smoothed, coming_in, copy_for, reach_voxels};
use crate::brick::{BRICK_DIM, BrickCoord, INSIDE, OUTSIDE, brick_index};
use crate::brush::compound::{Slope, Tip};
use crate::pattern::Prepared;
use crate::region::FieldRegion;
use crate::volume::{BrickPreview, BrickVerdict, Volume, VoxelEdit};

mod joined;
mod wider;

use joined::Cells;
pub(super) use joined::Joined;
use wider::{Changes, Wider, Worked, push_out_beside};

/// A stamp of the frame, as much of it as its weight at a voxel needs, in
/// world units: how much of the wider smoothing it has, the most it may
/// move the surface, in voxels, and its reach.
#[derive(Debug, Clone)]
struct Kept {
    centre: Vec3,
    radius_squared: f32,
    inverse_radius: f32,
    gain: f32,
    slope: Slope,
    pattern: Prepared,
    tip: Option<Tip>,
    degree: f32,
    most: f32,
    sigma: f32,
}

/// A stamp that does nothing but smooth, as [`ReachScratch::defer`] takes
/// it: in world units, `gain` its strength times its pressure times its
/// amount of smoothing, and `most` the most it may move the surface, in
/// voxels.
#[derive(Debug, Clone)]
pub(in crate::brush) struct Touch {
    pub(in crate::brush) centre: Vec3,
    pub(in crate::brush) radius: f32,
    pub(in crate::brush) gain: f32,
    pub(in crate::brush) most: f32,
    pub(in crate::brush) slope: Slope,
    pub(in crate::brush) pattern: Prepared,
    pub(in crate::brush) tip: Option<Tip>,
}

impl Kept {
    /// The stamp's weight for the wider move at a point in world units: as
    /// `Brush::stamp` weighs its blend there, times its degree, and nought
    /// outside its ball.
    #[inline]
    fn at(&self, point: Vec3) -> f32 {
        let squared = point.distance_squared(self.centre);
        if squared >= self.radius_squared {
            return 0.0;
        }
        let mut shaped = self.slope.weight(squared.sqrt() * self.inverse_radius) * self.gain;
        if !self.pattern.is_off() {
            shaped *= self.pattern.weight(point);
        }
        if let Some(tip) = &self.tip {
            shaped *= tip.height(point - self.centre, self.inverse_radius);
        }
        shaped * self.degree
    }

    /// Whether the weight only falls away from the middle, whichever way:
    /// a stamp with neither a pattern nor an image across its tip.
    #[inline]
    fn is_round(&self) -> bool {
        self.pattern.is_off() && self.tip.is_none()
    }

    /// The stamp's weight for a voxel at `here` whose foot on the blurred
    /// surface is `along` from it, in world units, `inverse` being one over
    /// the square of that length (nought where the voxel is its foot): its
    /// weight at the nearest the line between them comes to its middle. A
    /// lump comes down with the ground it stands on, wherever in the brush
    /// it stands.
    ///
    /// Never less than its weight at the voxel: a falloff does not rise
    /// away from the middle, so the nearest point has the most of it, and
    /// under a pattern or an image, which may, the voxel's own is asked too.
    #[inline]
    fn weigh(&self, here: Vec3, along: Vec3, inverse: f32) -> f32 {
        let share = ((self.centre - here).dot(along) * inverse).clamp(0.0, 1.0);
        let nearest = self.at(here + along * share);
        if self.is_round() { nearest } else { nearest.max(self.at(here)) }
    }
}

/// The share of how far a voxel stands from the blurred surface that a
/// stamp at full weight may take.
const SHARE: f32 = 0.7;

/// How far past a stamp's ball a voxel whose foot is under it is moved, as
/// a share of the radius.
pub(super) const TALL: f32 = 0.5;

/// How far past a stamp's box the wider move reaches, in voxels, for a brush
/// of `extent` voxels: [`TALL`] of its radius.
fn past(extent: f32) -> IVec3 {
    IVec3::splat((extent * TALL).ceil() as i32)
}

/// The most further steps of a voxel after a frame's first.
pub(super) const FURTHER: u32 = 4;

/// The least a further step is to move a voxel by, in voxels, for the voxel
/// to ask for one: a hundredth.
const LEAST: f32 = 0.01;

/// The stamps of a frame whose boxes meet: their box; the sums over them of
/// their reach, weighed by their strength times their pressure times their
/// degree, and of those weights, and of their middles, in voxels; the most
/// any of them may move the surface and the widest radius, in voxels; and
/// which they are.
#[derive(Debug, Clone)]
struct Group {
    lo: IVec3,
    hi: IVec3,
    sigma: f32,
    weight: f32,
    here: Vec3,
    most: f32,
    extent: f32,
    stamps: Vec<Kept>,
}

/// The most stamps a frame holds before its wider move is made, a stamp and
/// its mirrored twins one: the stamp after them ends the frame. Counted by
/// the group, twins near the mirror's plane were parted, three in one frame
/// and one in the next, and a horn of 10 voxels stood 1.06 voxels higher on
/// one side of the plane than on the other (the review of pull request 712).
/// With no bound, a plate two voxels thick under 99 stamps in one frame broke
/// its band (217 neighbours more than 1.5 apart, the review of pull request
/// 250). Three was chosen by the move that was before issue 274, as the
/// steadiest of 1, 2, 3, 4, 6 and no bound (`frame_tests.rs`,
/// `frames_table`). The others were not measured again with this one.
pub(crate) const MOST_KEPT: usize = 3;

/// What a debug build says of kept stamps that meet a field written since,
/// or a stroke after their own.
const UNFINISHED: &str = "a frame's kept stamps of Smooth met a field written since, or another \
                          stroke: a writer, or the stroke's end, did not end the frame";

/// The stamps of the frame so far.
#[derive(Debug, Default)]
pub(crate) struct Frame {
    /// Whether the wider move waits for the frame's end at all.
    pub(crate) on: bool,
    /// Of which body the stamps are, and its count of writes after the last
    /// of them: a write that was not the frame's own makes them stamps of
    /// nothing.
    body: usize,
    written: u64,
    /// Of which of the body's strokes ([`Volume::strokes_begun`]): one that
    /// has ended has had its undo entry, and its stamps' move is not the
    /// next stroke's to make.
    stroke: u64,
    groups: Vec<Group>,
    /// Each group's middle at the last frame's end, for which way the stroke
    /// is going, and how many stamps it had, their twins not counted.
    last: Vec<Vec3>,
    last_stamps: u32,
    /// How many stamps the frame has had, their twins not counted.
    count: usize,
}

impl Frame {
    /// A stamp wrote the field: the stamps are of the field as it left it.
    pub(super) fn stamped(&mut self, volume: &Volume) {
        if !self.groups.is_empty() {
            self.written = volume.field_generation();
        }
    }

    /// Whether a stamp of Smooth waits for the frame's end.
    pub(crate) fn is_open(&self) -> bool {
        !self.groups.is_empty()
    }

    /// Whether a stamp, or a mirrored `twin` of one, is one more than a
    /// frame may have: see [`MOST_KEPT`].
    pub(crate) fn full(&self, twin: bool) -> bool {
        !twin && self.count >= MOST_KEPT
    }

    /// A stamp of Smooth is begun, or a mirrored `twin` of the last.
    pub(crate) fn begins(&mut self, twin: bool) {
        self.count += usize::from(!twin);
    }

    /// Forget the frame's stamps.
    fn forget(&mut self) {
        self.groups.clear();
        self.count = 0;
    }

    /// Another stroke: where the last one's frames ended says nothing of
    /// which way this one goes.
    pub(super) fn begins_a_stroke(&mut self) {
        self.last.clear();
        self.last_stamps = 0;
    }
}

impl ReachScratch {
    /// Keep a stamp that does nothing but smooth for its wider move at the
    /// frame's end. Nothing where its reach is under [`super::LEAST_REACH`],
    /// where it is its blend and no more, or where it has no strength and
    /// moves nothing.
    pub(in crate::brush) fn defer(&mut self, volume: &Volume, touch: Touch) {
        let Touch { centre, radius, gain, most, slope, pattern, tip } = touch;
        // A stamp of the frame, whose blend the copy and the kept stamps
        // outlive, whether it reaches or not.
        self.smoothing = true;
        self.of_this_stroke(volume);
        let voxel_size = volume.voxel_size();
        let sigma = reach_voxels(radius / voxel_size);
        let degree = coming_in(sigma);
        if degree <= 0.0 || gain <= 0.0 || gain.is_nan() {
            return;
        }
        let body = volume as *const Volume as usize;
        let generation = volume.field_generation();
        let stroke = volume.strokes_begun();
        let stale = !self.frame.groups.is_empty()
            && (self.frame.body != body
                || self.frame.written != generation
                || self.frame.stroke != stroke);
        // Every writer ends the frame first (`brush/door.rs`): kept stamps of
        // another field are a writer that did not.
        debug_assert!(!stale, "{UNFINISHED}");
        if stale {
            self.frame.forget();
        }
        let extent = Vec3::splat(radius);
        let (lo, hi) = volume.voxel_bounds(centre - extent, centre + extent);
        if self.frame.groups.is_empty() {
            self.copy_for_the_frame(
                volume,
                body,
                sigma,
                centre / voxel_size,
                (lo - past(radius / voxel_size), hi + past(radius / voxel_size)),
                radius / voxel_size,
            );
        }
        let frame = &mut self.frame;
        frame.body = body;
        frame.written = generation;
        frame.stroke = stroke;
        let kept = Kept {
            centre,
            radius_squared: radius * radius,
            inverse_radius: 1.0 / radius,
            gain,
            slope,
            pattern,
            tip,
            degree,
            most,
            sigma,
        };
        // Into the group whose box it meets, and every group that then meets
        // it is one with it.
        let mut group = Group {
            lo,
            hi,
            sigma: sigma * gain * degree,
            weight: gain * degree,
            here: centre / voxel_size,
            most,
            extent: radius / voxel_size,
            stamps: vec![kept],
        };
        let mut index = 0;
        while index < frame.groups.len() {
            let other = &frame.groups[index];
            if other.lo.cmple(group.hi).all() && group.lo.cmple(other.hi).all() {
                let mut other = frame.groups.remove(index);
                other.stamps.append(&mut group.stamps);
                group = Group {
                    lo: other.lo.min(group.lo),
                    hi: other.hi.max(group.hi),
                    sigma: other.sigma + group.sigma,
                    weight: other.weight + group.weight,
                    here: other.here + group.here,
                    most: other.most.max(group.most),
                    extent: other.extent.max(group.extent),
                    stamps: other.stamps,
                };
                index = 0;
            } else {
                index += 1;
            }
        }
        frame.groups.push(group);
    }

    /// The copy a frame's wider move is made against, made at its first
    /// kept stamp, from the field as the stamps before it left it, as a
    /// stamp's own copy is: over the stamp's box `lo` to `hi` and as far
    /// again on as the last frame's stamps went, the way they went. Made at
    /// the frame's end instead, it was of the field the frame's blends had
    /// shrunk: a crease across a knob in the offscreen picture after two
    /// passes at 0.8, and a pen pressing harder and softer 0.79 voxels from
    /// stamp by stamp, against 0.32.
    fn copy_for_the_frame(
        &mut self,
        volume: &Volume,
        body: usize,
        sigma: f32,
        here: Vec3,
        (lo, hi): (IVec3, IVec3),
        extent: f32,
    ) {
        let stamps = self.frame.last_stamps.max(1);
        // A stamp's travel: the last frame's middle was half its stamps back,
        // where nothing but Smooth has written the field since.
        let last: &[Vec3] = if self.continues(volume) { &self.frame.last } else { &[] };
        let step = last
            .iter()
            .copied()
            .min_by(|a, b| a.distance_squared(here).total_cmp(&b.distance_squared(here)))
            .filter(|was| was.distance(here) <= 2.0 * extent)
            .map_or(Vec3::ZERO, |was| (here - was) / ((stamps + 1) as f32 * 0.5));
        let on = (step * (stamps - 1) as f32)
            .clamp(Vec3::splat(-2.0 * extent), Vec3::splat(2.0 * extent));
        let (lo, hi) =
            (lo + on.min(Vec3::ZERO).floor().as_ivec3(), hi + on.max(Vec3::ZERO).ceil().as_ivec3());
        copy_for(volume, self, body, sigma, (here, step), (lo, hi), extent, 0, true);
    }

    /// Make the wider move of the frame's stamps, once: see the module
    /// documentation. Nothing if there were none.
    pub(crate) fn finish_frame(&mut self, volume: &mut Volume, region: &mut FieldRegion) {
        if self.frame.groups.is_empty() {
            self.frame.forget();
            return;
        }
        let body = volume as *const Volume as usize;
        let theirs = self.frame.body == body
            && self.frame.written == volume.field_generation()
            && self.frame.stroke == volume.strokes_begun();
        // Every writer ends the frame first (`brush/door.rs`), and so does
        // every way out of a stroke, so the field is still the one the
        // stamps were kept against, in their stroke. In a release build they
        // are forgotten, which leaves the field whole and short of their
        // wider move.
        debug_assert!(theirs, "{UNFINISHED}");
        if theirs {
            let groups = std::mem::take(&mut self.frame.groups);
            let mut heres = Vec::with_capacity(groups.len());
            for group in &groups {
                self.move_group(volume, region, body, group);
                heres.push(group.here / group.stamps.len() as f32);
            }
            self.frame.last = heres;
            self.frame.last_stamps = self.frame.count as u32;
            // The copy the frame used may serve the next.
            self.smoothing = true;
            self.stamped(volume);
        }
        self.frame.forget();
    }

    /// The kept copy, its ways known, with how much of the wider move of a
    /// group's stamps each surface of it has.
    fn copy_with_what_is_joined(&mut self, group: &Group, voxel_size: f32) -> Smoothed<'_> {
        let shape = self.kept.as_ref().expect("a kept copy").shape;
        let solid = &self.solid[..shape.count()];
        let cells = Cells::new(shape.origin, 1.0 / shape.inverse_step, shape.dims, solid);
        let middles = group.stamps.iter().map(|kept| kept.centre / voxel_size);
        let joined = self.joined.find(&cells, middles, group.extent);
        Smoothed { joined, ..shape.over(&self.packed, &self.ways) }
    }

    /// The wider move of one group of a frame's stamps.
    fn move_group(
        &mut self,
        volume: &mut Volume,
        region: &mut FieldRegion,
        body: usize,
        group: &Group,
    ) {
        let stamps = group.stamps.len() as u32;
        // One reach: the stamps', where they had one, so that the copy made
        // at the first may serve; where the brush's size changed, their mean.
        let first = group.stamps[0].sigma;
        let sigma = if group.stamps.iter().all(|kept| kept.sigma == first) {
            first
        } else {
            group.sigma / group.weight
        };
        let here = group.here / stamps as f32;
        // Which way the stroke went, a stamp's worth: from the nearest
        // group's middle at the last frame's end, if it is near.
        let travel = self
            .frame
            .last
            .iter()
            .copied()
            .min_by(|a, b| a.distance_squared(here).total_cmp(&b.distance_squared(here)))
            .filter(|was| was.distance(here) <= 2.0 * group.extent)
            .map_or(Vec3::ZERO, |was| (here - was) / stamps as f32);
        copy_for(
            volume,
            self,
            body,
            sigma,
            (here, travel),
            (group.lo - past(group.extent), group.hi + past(group.extent)),
            group.extent,
            stamps,
            true,
        );

        // Worked out already beside a stamp's blend, but where the copy was
        // made just now: a group far from the frame's first.
        self.find_ways();
        let stamps = &group.stamps[..];
        let voxel_size = volume.voxel_size();
        let smoothed = &self.copy_with_what_is_joined(group, voxel_size);
        let tall = (group.extent * TALL).ceil();
        let reach = IVec3::splat(tall as i32);
        let (lo, hi) = (group.lo - reach, group.hi + reach);
        // The bricks the stamps reach that can move: holding detail, or one
        // value with a neighbour that holds another. A brick none of the
        // stamps' weights is more than nought in is not read, nor one with
        // no surface in it that is joined to the ground under them.
        let fill = |brick: IVec3| volume.brick_fill(BrickCoord(brick));
        let (b_lo, b_hi) = (BrickCoord::containing(lo).0, BrickCoord::containing(hi).0);
        let mut bricks = Vec::new();
        for bz in b_lo.z..=b_hi.z {
            for by in b_lo.y..=b_hi.y {
                for bx in b_lo.x..=b_hi.x {
                    let brick = IVec3::new(bx, by, bz);
                    let origin = brick * BRICK_DIM as i32;
                    let (from, to) =
                        (origin.max(lo), (origin + IVec3::splat(BRICK_DIM as i32 - 1)).min(hi));
                    if from.cmpgt(to).any() {
                        continue;
                    }
                    let (low, high) = (from.as_vec3() * voxel_size, to.as_vec3() * voxel_size);
                    let reached = stamps.iter().any(|kept| {
                        kept.centre.clamp(low, high).distance(kept.centre) - tall * voxel_size
                            < kept.radius_squared.sqrt()
                    });
                    if !reached || !smoothed.any_joined(from, to) {
                        continue;
                    }
                    let moves = match fill(brick) {
                        None => true,
                        Some(value) if value != INSIDE && value != OUTSIDE => true,
                        Some(value) => {
                            [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z]
                                .iter()
                                .any(|&side| fill(brick + side) != Some(value))
                        }
                    };
                    if moves {
                        bricks.push((brick, from, to));
                    }
                }
            }
        }

        // A first step, and further ones over the bricks where a voxel still
        // stands far from the blurred surface.
        for step in 0..=FURTHER {
            let wider = Wider { smoothed, voxel_size, stamps, step, tall };

            // What each voxel is to hold, worked out from the field as the
            // frame's blends left it, a brick at a time and across the cores.
            let read: &Volume = volume;
            let work_out = |region: &mut FieldRegion,
                            &(brick, from, to): &(IVec3, IVec3, IVec3)| {
                read.snapshot(from, to, region);
                (brick, wider.brick(region, (from, to), (lo, hi)))
            };
            let worked: Vec<(IVec3, Worked)> = if bricks.len() > 1 {
                bricks.par_iter().map_init(FieldRegion::new, work_out).collect()
            } else {
                bricks.iter().map(|brick| work_out(region, brick)).collect()
            };
            // The bricks worked out come back in their order.
            let mut asked = worked.iter().map(|(_, worked)| worked.more);
            bricks.retain(|_| asked.next() == Some(true));
            let mut changes = Changes::default();
            let mut beside = Vec::new();
            for (brick, worked) in worked {
                beside.extend(worked.beside);
                if !worked.changes.is_empty() {
                    changes.insert(brick, worked.changes);
                }
            }
            push_out_beside(read, beside, &mut changes);

            // Then written. The mask is let in here,
            // at each step.
            let decide = |preview: &BrickPreview| {
                if preview.mask == Some(crate::mask::PROTECTED)
                    || !changes.contains_key(&preview.coord.0)
                {
                    BrickVerdict::Skip
                } else {
                    BrickVerdict::Whole
                }
            };
            volume.edit_voxels_by_runs(
                lo,
                hi,
                0,
                true,
                crate::Settled::NONE,
                decide,
                Written { changes: &changes },
            );
            if bricks.is_empty() {
                break;
            }
        }
    }
}

/// The wider move written: what each voxel was worked out to hold, the mask
/// let in after.
struct Written<'a> {
    changes: &'a Changes,
}

impl Written<'_> {
    /// The changes of the brick a run of voxels from `first` is in, from the
    /// first at or past it.
    #[inline]
    fn from(&self, first: IVec3) -> Option<(usize, &[(u16, f32)])> {
        let brick = BrickCoord::containing(first);
        let changes = self.changes.get(&brick.0)?;
        let local = first - brick.origin();
        let index = brick_index(local.x as usize, local.y as usize, local.z as usize);
        let at = changes.partition_point(|&(place, _)| (place as usize) < index);
        Some((index, &changes[at..]))
    }
}

impl VoxelEdit for Written<'_> {
    fn voxel(&self, voxel: IVec3, _position: Vec3, value: f32, free: f32) -> f32 {
        match self.from(voxel) {
            Some((index, changes))
                if changes.first().is_some_and(|&(at, _)| at as usize == index) =>
            {
                crate::brush::admit(value, changes[0].1, free)
            }
            _ => value,
        }
    }

    fn run(&self, first: IVec3, values: &mut [f32], _voxel_size: f32, free: f32) -> (usize, bool) {
        let Some((index, changes)) = self.from(first) else {
            return (values.len(), false);
        };
        let mut changed = false;
        for &(at, target) in changes {
            let Some(value) = values.get_mut(at as usize - index) else {
                break;
            };
            let new = crate::brush::admit(*value, target, free);
            if new != *value {
                *value = new;
                changed = true;
            }
        }
        (values.len(), changed)
    }
}
