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
//! So where the caller says where its frames end
//! ([`crate::BrushScratch::smooth_by_frames`]), the first stamp of Smooth in a
//! frame is made whole, as a stamp of its own, and every later one is the old
//! Smooth stamp, to the bit and at its cost, and is kept: its middle, radius,
//! strength, pressure, falloff and pattern. At the frame's end
//! ([`crate::BrushScratch::finish_frame`]) the wider move of the kept stamps
//! is made once, over their boxes, against one copy, a brick to a core. A
//! frame of one stamp is the stamp to the bit; when every stamp was kept, a
//! frame of one stamp paid for a group, a copy and a pass over its bricks,
//! and the opening ball's edit was 5 to 12 times main's.
//!
//! Kept and not added up voxel by voxel as the stamps went: the stamp's own
//! write untouched is main's, and a sum kept beside each voxel of the band
//! was a second stream of memory as large as the field's, half as dear again
//! a stamp (`examples/stroke_work.rs`, round four). A stamp's weight at a
//! voxel is a falloff of its distance from the middle, which is as cheap to
//! work out again at the end.
//!
//! On one core the frame's end costs more than the kept stamps' own wider
//! writes did: it reads every voxel of every brick its stamps reach, where a
//! stamp's write visits only the band through the volume's settled lines.
//! What it gains is that it goes across the cores (`docs/PERFORMANCE.md`).
//!
//! # Why it is near enough the same move
//!
//! Not the same law to the letter. A stamp made whole (`Further::write`)
//! is one blend toward one target, the copy's surface read below the voxel
//! as the mean of its neighbours leaves it. A kept stamp is the six
//! neighbours' blend by itself, and the frame's end then moves the field
//! those blends left toward the copy's surface, read below each voxel as
//! it then is: the blend first and the move after, where the stamp makes
//! both at once. Both settle (a plane under 60 stamps by frames moves
//! 0.007 to 0.013 voxels at strengths up to 1), and they leave a rough
//! surface differently rough: on a noisy plane four stamps of a brush of
//! 16 at 0.5 left roughness of 0.030 stamp by stamp and 0.0068 as one
//! frame (the review of pull request 273).
//!
//! A stamp moves the surface at a voxel `f d` toward the copy's, where `f`
//! is its weight there and `d` how far the copy's surface is from it. A
//! copy serves several stamps, and after each `d` is `1 - f` of what it
//! was, so after `n` the surface has moved `1 - Π(1 - fᵢ)` of the first
//! `d`. The move made is `1 - (1 - Σ fᵢ / n)ⁿ` of `d`: the same for one
//! stamp, and for several
//! where their weights are alike, as the weights of stamps a quarter of a
//! radius apart are. Held, as each stamp's is, to `Σ fᵢ mᵢ`, `mᵢ` what a
//! stamp may move the surface, and then times the field's gradient along the
//! way to the copy's surface, as a stamp's is ([`Smoothed::shift`], which
//! gives the frame the same `d` and the same facing as it gives a stamp). The
//! mask is
//! let in after, as the blends that may overshoot let it in
//! (`super::super::admit`).
//!
//! What differs: the copy is made at a group's first kept stamp, from the
//! field before its blend, as a stamp's own is made; and the group has one
//! reach, where the brush's size changed along it: the mean of its stamps',
//! each by how much it moves (its strength, pressure and degree). Made at
//! the frame's end instead, the copy
//! was of the field the frame's blends had shrunk, and a crease showed across
//! a knob in the offscreen picture.
//!
//! # A few at a time, and before anything else
//!
//! A group holds [`MOST_KEPT`] stamps at most; the stamp after them ends the
//! frame and is the first of the next, made whole. Any stamp of another
//! brush ends the frame before it writes, and the application ends one on
//! every way out of a frame and of a stroke. A voxel the frame's end leaves
//! near nought with no crossing beside it is taken to its side's half voxel
//! (`reach/tidy.rs`). The copy and the kept stamps outlive only Smooth's own
//! writes: see [`super::ReachScratch::stamped`].
//!
//! # Stamps far apart
//!
//! Stamps whose boxes meet are a group, with one copy; a stamp's mirror
//! twin, whose box is across the body, is a group of its own, so a
//! symmetric stroke makes a copy a twin a frame.
//!
//! # What is not kept
//!
//! A brush of the studio's own (`super::super::compound`), with a tip or a
//! mix of actions, makes its wider move a stamp at a time as it did.

use glam::{IVec3, Vec3};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use super::{ReachScratch, Smoothed, coming_in, copy_for, reach_voxels, tidy};
use crate::brick::{BRICK_DIM, BrickCoord, INSIDE, OUTSIDE, brick_index};
use crate::brush::FalloffCurve;
use crate::pattern::Prepared;
use crate::region::FieldRegion;
use crate::volume::{BrickPreview, BrickVerdict, Volume, VoxelEdit};

/// A stamp of the frame, as much of it as its weight at a voxel needs, in
/// world units: how much of the wider smoothing it has, the most it may
/// move the surface, in voxels, and its reach.
#[derive(Debug, Clone, Copy)]
struct Kept {
    centre: Vec3,
    radius_squared: f32,
    inverse_radius: f32,
    gain: f32,
    falloff: FalloffCurve,
    pattern: Prepared,
    degree: f32,
    most: f32,
    sigma: f32,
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
        let mut shaped = self.falloff.weight(squared.sqrt() * self.inverse_radius) * self.gain;
        if !self.pattern.is_off() {
            shaped *= self.pattern.weight(point);
        }
        shaped * self.degree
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
    /// under a pattern, which may, the voxel's own is asked too.
    #[inline]
    fn weigh(&self, here: Vec3, along: Vec3, inverse: f32) -> f32 {
        let share = ((self.centre - here).dot(along) * inverse).clamp(0.0, 1.0);
        let nearest = self.at(here + along * share);
        if self.pattern.is_off() { nearest } else { nearest.max(self.at(here)) }
    }
}

/// The share of how far a voxel stands from the blurred surface that a
/// stamp at full weight may take.
const SHARE: f32 = 0.7;

/// How far past a stamp's ball a voxel whose foot is under it is moved, as
/// a share of the radius.
const TALL: f32 = 0.5;

/// How far past a stamp's box the wider move reaches, in voxels, for a brush
/// of `extent` voxels: [`TALL`] of its radius.
fn past(extent: f32) -> IVec3 {
    IVec3::splat((extent * TALL).ceil() as i32)
}

/// The most further steps of a voxel after a frame's first.
const FURTHER: u32 = 4;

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

/// The most kept stamps a group holds before its wider move is made: the
/// stamp after them is the first of a frame, made whole, so a frame is four
/// stamps at most. With no bound, a plate two voxels thick under 99 stamps
/// in one frame broke its band (217 neighbours more than 1.5 apart), and how
/// far a stroke by frames came from the same stroke stamp by stamp went up
/// and down with the frame: at Smooth's default (15 voxels at 0.4 over a
/// 10-voxel bump) 0.025, 0.117, 0.323 and 0.150 voxels of the 2.04 it moved,
/// by frames of 2, 4, 8 and 30 (the review of pull request 250). Measured
/// with `frame_tests.rs`'s `frames_table`, a bound of 1, 2, 3, 4, 6 and none:
/// 3 is the steadiest under a tenth of the move (5.7 hundredths at most, at
/// 0.4 and 0.8, 15 and 40 voxels), where 2 came to 0.19 by frames of 4 and 4
/// to 0.078 by frames of 8.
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
    /// is going, and how many stamps the largest group had.
    last: Vec<Vec3>,
    last_stamps: u32,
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

    /// Whether a group holds as many kept stamps as one may: see
    /// [`MOST_KEPT`].
    pub(crate) fn full(&self) -> bool {
        self.groups.iter().any(|group| group.stamps.len() >= MOST_KEPT)
    }

    /// Forget the frame's stamps.
    fn forget(&mut self) {
        self.groups.clear();
    }

    /// Another stroke: where the last one's frames ended says nothing of
    /// which way this one goes.
    pub(super) fn begins_a_stroke(&mut self) {
        self.last.clear();
        self.last_stamps = 0;
    }
}

impl ReachScratch {
    /// Keep a stamp of the Smooth brush at `centre`, of `radius`, `gain` (its
    /// strength times its pressure), `falloff` and `pattern`, for its wider
    /// move at the frame's end. `displacement` is the most it may move the
    /// surface, in voxels. Nothing where its reach is under
    /// [`super::LEAST_REACH`], where it is the old stamp whole, or where it
    /// has no strength and moves nothing.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn defer(
        &mut self,
        volume: &Volume,
        centre: Vec3,
        radius: f32,
        gain: f32,
        displacement: f32,
        falloff: FalloffCurve,
        pattern: Prepared,
    ) {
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
            falloff,
            pattern,
            degree,
            most: displacement,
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
            most: displacement,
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
        copy_for(volume, self, body, sigma, (here, step), (lo, hi), extent, 0);
    }

    /// Make the wider move of the frame's stamps, once: see the module
    /// documentation. Nothing if there were none.
    pub(crate) fn finish_frame(&mut self, volume: &mut Volume, region: &mut FieldRegion) {
        if self.frame.groups.is_empty() {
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
            self.frame.last_stamps =
                groups.iter().map(|group| group.stamps.len() as u32).max().unwrap_or(1);
            // The copy the frame used may serve the next.
            self.smoothing = true;
            self.stamped(volume);
        }
        self.frame.forget();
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
        );

        let shape = self.kept.as_ref().expect("a kept copy").shape;
        let smoothed: Smoothed = shape.over(&self.packed);
        let stamps = &group.stamps[..];
        let smoothed = &smoothed;
        let voxel_size = volume.voxel_size();
        let tall = (group.extent * TALL).ceil();
        let reach = IVec3::splat(tall as i32);
        let (lo, hi) = (group.lo - reach, group.hi + reach);
        // The bricks the stamps reach that can move: holding detail, or one
        // value with a neighbour that holds another. A brick none of the
        // stamps' weights is more than nought in is not read.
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
                    if !reached {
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
                let (changes, more) = wider.brick(region, from, to);
                (brick, changes, more)
            };
            let worked: Vec<(IVec3, Vec<(u16, f32)>, bool)> = if bricks.len() > 1 {
                bricks.par_iter().map_init(FieldRegion::new, work_out).collect()
            } else {
                bricks.iter().map(|brick| work_out(region, brick)).collect()
            };
            // The bricks worked out come back in their order.
            let mut asked = worked.iter().map(|&(_, _, more)| more);
            bricks.retain(|_| asked.next() == Some(true));
            let mut changes: FxHashMap<IVec3, Vec<(u16, f32)>> = worked
                .into_iter()
                .filter(|(_, changes, _)| !changes.is_empty())
                .map(|(brick, changes, _)| (brick, changes))
                .collect();
            push_out_ghosts(read, (lo, hi), &mut changes);

            // Then written. The mask is let in here.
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

/// Where the move leaves a voxel near nought with no crossing beside it, it
/// holds its side's half voxel instead (`reach/tidy.rs`): looked for at each
/// voxel the move leaves near nought, and beside each it takes across. With
/// a group's stamps moved at once, a plate two voxels thick under 99 stamps
/// in one frame was left with more such voxels than the same stamps left one
/// at a time (237 against 226, `frame_tests.rs`).
fn push_out_ghosts(
    read: &Volume,
    (lo, hi): (IVec3, IVec3),
    changes: &mut FxHashMap<IVec3, Vec<(u16, f32)>>,
) {
    let at = |changes: &FxHashMap<IVec3, Vec<(u16, f32)>>, voxel: IVec3| {
        let brick = BrickCoord::containing(voxel);
        if let Some(list) = changes.get(&brick.0) {
            let local = voxel - brick.origin();
            let index = brick_index(local.x as usize, local.y as usize, local.z as usize) as u16;
            if let Ok(found) = list.binary_search_by_key(&index, |&(place, _)| place) {
                return list[found].1;
            }
        }
        read.sample_voxel(voxel)
    };
    let dim = BRICK_DIM as i32;
    let mut looked = Vec::new();
    for (brick, list) in changes.iter() {
        let origin = *brick * dim;
        for &(index, new) in list {
            let index = index as i32;
            let voxel = origin + IVec3::new(index % dim, index / dim % dim, index / (dim * dim));
            if new.abs() < tidy::NEAR {
                looked.push(voxel);
            }
            if crate::surface::inside(read.sample_voxel(voxel)) != crate::surface::inside(new) {
                looked.extend(crate::surface::SIX.map(|side| voxel + side));
            }
        }
    }
    looked.sort_unstable_by_key(|voxel| (voxel.z, voxel.y, voxel.x));
    looked.dedup();
    let pushed: Vec<(IVec3, f32)> = looked
        .into_iter()
        .filter(|voxel| voxel.cmpge(lo).all() && voxel.cmple(hi).all())
        .filter_map(|voxel| {
            tidy::pushed_out_at(|v| at(changes, v), voxel).map(|value| (voxel, value))
        })
        .collect();
    for (voxel, value) in pushed {
        let brick = BrickCoord::containing(voxel);
        let local = voxel - brick.origin();
        let index = brick_index(local.x as usize, local.y as usize, local.z as usize) as u16;
        let list = changes.entry(brick.0).or_default();
        match list.binary_search_by_key(&index, |&(place, _)| place) {
            Ok(found) => list[found].1 = value,
            Err(place) => list.insert(place, (index, value)),
        }
    }
}

/// The wider move at the frame's end, worked out.
#[derive(Clone, Copy)]
struct Wider<'a> {
    smoothed: &'a Smoothed<'a>,
    voxel_size: f32,
    stamps: &'a [Kept],
    step: u32,
    tall: f32,
}

impl Wider<'_> {
    /// What a voxel holding `value` holds after the move, its weights
    /// summing to `sum` and each times what its stamp may move the surface
    /// to `held`, over `count` stamps, and the copy's
    /// surface `shift` from it: see the module documentation. And whether a
    /// further step would move it by [`LEAST`] or more.
    #[inline]
    fn moved(
        &self,
        value: f32,
        (sum, held, count): (f32, f32, u32),
        (shift, facing): (f32, f32),
        far: f32,
    ) -> (f32, bool) {
        let share = (sum / count as f32).min(1.0);
        let part = 1.0 - (1.0 - share).powi(count as i32);
        // What is left for the steps after this one.
        let left = part * SHARE * far.abs() - held - self.step as f32;
        // A voxel at an end of the band, or one that faces along the
        // surface, has a great way left and next to nothing a step would
        // move it by: it asks for none.
        let more = self.step < FURTHER && left.min(1.0) * facing >= LEAST;
        if self.step == 0 {
            let moved = part * shift;
            return ((value + moved.clamp(-held, held) * facing).clamp(INSIDE, OUTSIDE), more);
        }
        let take = left + 1.0;
        if take <= 0.0 || (far > 0.0) != (shift > 0.0) {
            return (value, more);
        }
        ((value + take.min(1.0) * far.signum() * facing).clamp(INSIDE, OUTSIDE), more)
    }

    /// One voxel, its six neighbours read from `region`: what it is to
    /// hold, and whether it asks for a further step.
    fn one(&self, region: &FieldRegion, voxel: IVec3, value: f32) -> (f32, bool) {
        let six = region.neighbours(voxel);
        let [up_x, down_x, up_y, down_y, up_z, down_z] = six;
        let (x, y, z) = (up_x - down_x, up_y - down_y, up_z - down_z);
        let inverse = 1.0 / (x * x + y * y + z * z).sqrt();
        if !(inverse.is_finite() && inverse > 0.0) {
            return (value, false);
        }
        let foot = Vec3::new(
            voxel.x as f32 - x * inverse * value,
            voxel.y as f32 - y * inverse * value,
            voxel.z as f32 - z * inverse * value,
        );
        // Each stamp is weighed between the voxel and its foot on the
        // blurred surface.
        let cell = self.smoothed.at(foot);
        let (way, far) = (Vec3::new(cell[2], cell[3], cell[4]), cell[5]);
        let base = foot - way * far;
        let here = voxel.as_vec3() * self.voxel_size;
        let along = base * self.voxel_size - here;
        let length = along.length_squared();
        let inverse = if length > 0.0 { 1.0 / length } else { 0.0 };
        let (mut sum, mut held, mut count) = (0.0_f32, 0.0_f32, 0_u32);
        for kept in self.stamps {
            let weight = kept.weigh(here, along, inverse);
            if weight > 0.0 {
                sum += weight;
                held += weight * kept.most;
                count += 1;
            }
        }
        if count == 0 {
            return (value, false);
        }
        self.moved(value, (sum, held, count), self.smoothed.faced(cell, six, value), far)
    }

    /// The voxels of one brick, `from` to `to`, that the move changes, by
    /// their place in the brick, and what each is to hold; and whether any
    /// voxel of it asks for a further step.
    fn brick(&self, region: &FieldRegion, from: IVec3, to: IVec3) -> (Vec<(u16, f32)>, bool) {
        let (low, size, field) = region.layout();
        let count = (to.x - from.x + 1) as usize;
        let mut changes = Vec::new();
        let mut more = false;
        let mut moving = [false; BRICK_DIM];
        let size_v = self.voxel_size;
        let (row, plane) = (size.x as usize, (size.x * size.y) as usize);
        for z in from.z..=to.z {
            for y in from.y..=to.y {
                // From where to where along the row a stamp reaches.
                let (py, pz) = (y as f32 * size_v, z as f32 * size_v);
                let (mut start, mut end) = (i32::MAX, i32::MIN);
                for kept in self.stamps {
                    let (dy, dz) = (py - kept.centre.y, pz - kept.centre.z);
                    let wide = kept.radius_squared.sqrt() + self.tall * size_v;
                    let left = wide * wide - dy * dy - dz * dz;
                    if left <= 0.0 {
                        continue;
                    }
                    // A voxel past either end by a little is weighed and
                    // comes to nought, as one past the radius does.
                    let half = left.sqrt() / size_v;
                    let middle = kept.centre.x / size_v;
                    start = start.min(((middle - half).floor() as i32).max(from.x));
                    end = end.max(((middle + half).ceil() as i32).min(to.x));
                }
                if start > end {
                    continue;
                }
                let first = IVec3::new(from.x, y, z);
                let local = first - low;
                let begin = local.x as usize + local.y as usize * row + local.z as usize * plane;
                let before = &field[begin..begin + count];
                // A voxel at an end of the band with its six neighbours
                // does not move, and is not weighed: most of a brick's.
                if !unsettled(field, begin, (row, plane), &mut moving[..count]) {
                    continue;
                }
                let brick_first = first & IVec3::splat(BRICK_DIM as i32 - 1);
                let index = brick_index(
                    brick_first.x as usize,
                    brick_first.y as usize,
                    brick_first.z as usize,
                );
                for at in (start - from.x) as usize..=(end - from.x) as usize {
                    if !moving[at] {
                        continue;
                    }
                    let value = before[at];
                    let (new, asks) = self.one(region, first + IVec3::X * at as i32, value);
                    more |= asks;
                    if new.to_bits() != value.to_bits() {
                        changes.push(((index + at) as u16, new));
                    }
                }
            }
        }
        (changes, more)
    }
}

/// Which voxels of a row of `field` from `begin` can move, into `moving`,
/// one for each: those not at an end of the band with all six neighbours,
/// which are `row` and `plane` apart. And whether any can.
///
/// Seven slices of one length and no branch, so that the compiler makes the
/// comparisons several voxels at a time: a voxel at a time this was the
/// greatest part of a brick's work.
fn unsettled(
    field: &[f32],
    begin: usize,
    (row, plane): (usize, usize),
    moving: &mut [bool],
) -> bool {
    let count = moving.len();
    let side = |from: usize| &field[from..from + count];
    let own = side(begin);
    let (west, east) = (side(begin - 1), side(begin + 1));
    let (south, north) = (side(begin - row), side(begin + row));
    let (below, above) = (side(begin - plane), side(begin + plane));
    let mut any = false;
    for (at, moves) in moving.iter_mut().enumerate() {
        let value = own[at];
        let settled = ((value == INSIDE) | (value == OUTSIDE))
            & (west[at] == value)
            & (east[at] == value)
            & (south[at] == value)
            & (north[at] == value)
            & (below[at] == value)
            & (above[at] == value);
        *moves = !settled;
        any |= !settled;
    }
    any
}

/// The wider move written: what each voxel was worked out to hold, the mask
/// let in after.
struct Written<'a> {
    changes: &'a FxHashMap<IVec3, Vec<(u16, f32)>>,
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
