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

use glam::{IVec3, Vec3, Vec4};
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
    /// The stamp's weight for the wider move at four positions along X,
    /// `xs`, at `y` and `z`: as `Brush::stamp` weighs its blend there, times
    /// its degree, and nought outside its ball.
    #[inline]
    fn four(&self, xs: Vec4, y: f32, z: f32) -> Vec4 {
        let (dy, dz) = (y - self.centre.y, z - self.centre.z);
        let dx = xs - Vec4::splat(self.centre.x);
        let squared = dx * dx + Vec4::splat(dy * dy + dz * dz);
        let inside = squared.cmplt(Vec4::splat(self.radius_squared));
        if !inside.any() {
            return Vec4::ZERO;
        }
        let t = (Vec4::ONE - squared.sqrt() * self.inverse_radius).clamp(Vec4::ZERO, Vec4::ONE);
        let curve = match self.falloff {
            FalloffCurve::Smooth => t * t * (Vec4::splat(3.0) - 2.0 * t),
            FalloffCurve::Linear => t,
            FalloffCurve::Sharp => t * t * t,
            FalloffCurve::Wide => {
                let inverse = Vec4::ONE - t;
                Vec4::ONE - inverse * inverse * inverse
            }
        };
        let mut shaped = Vec4::select(inside, curve * self.gain, Vec4::ZERO);
        if !self.pattern.is_off() {
            let mut lanes = shaped.to_array();
            for (lane, value) in lanes.iter_mut().enumerate() {
                *value *= self.pattern.weight(Vec3::new(xs[lane], y, z));
            }
            shaped = Vec4::from_array(lanes);
        }
        shaped * self.degree
    }

    /// EXPERIMENT: the weight for a cell at `here` whose foot on the blurred
    /// surface is `base`, both in voxels: the stamp's weight at the nearest
    /// the line between them comes to its middle, coming down to nought
    /// over [`RIM`] voxels at the rim of its ball, and never less than its
    /// weight at the cell.
    fn weigh(&self, here: Vec3, base: Vec3, voxel_size: f32) -> f32 {
        let at = |point: Vec3| {
            let point = point * voxel_size;
            self.four(Vec4::splat(point.x), point.y, point.z).x
        };
        let centre = self.centre / voxel_size;
        let along = base - here;
        let length = along.length_squared();
        let share =
            if length > 0.0 { ((centre - here).dot(along) / length).clamp(0.0, 1.0) } else { 0.0 };

        at(here).max(at(here + along * share))
    }
}

/// EXPERIMENT: over how many voxels in from the rim of a stamp's ball the
/// weight at a cell's foot comes in.
const RIM: f32 = 4.0;

/// EXPERIMENT: the share of how far a cell stands from the blurred surface
/// that a stamp at full weight may take.
const SHARE: f32 = 0.7;

/// EXPERIMENT: how far past a stamp's ball a cell whose foot is under it
/// is moved, as a share of the radius.
const TALL: f32 = 0.5;

/// EXPERIMENT: the most further steps of a voxel after a frame's first.
const FURTHER: u32 = 4;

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
    /// Whether the frame has had its first stamp of Smooth, which is made
    /// whole, as a stamp of its own: a frame of one stamp is the stamp.
    pub(crate) begun: bool,
}

impl Frame {
    /// A stamp wrote the field: the stamps are of the field as it left it.
    pub(super) fn stamped(&mut self, volume: &Volume) {
        if !self.groups.is_empty() {
            self.written = volume.field_generation();
        }
    }

    /// Whether a stamp of Smooth has been laid since the frame's end.
    pub(crate) fn is_open(&self) -> bool {
        self.begun || !self.groups.is_empty()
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
                (lo, hi),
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
        // Counted as serving none: the frame's stamps are counted at its end.
        copy_for(volume, self, body, sigma, (here, step), (lo, hi), extent, 0);
    }

    /// Make the wider move of the frame's stamps, once: see the module
    /// documentation. Nothing if there were none.
    pub(crate) fn finish_frame(&mut self, volume: &mut Volume, region: &mut FieldRegion) {
        self.frame.begun = false;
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
            (
                group.lo - IVec3::splat((group.extent * TALL).ceil() as i32),
                group.hi + IVec3::splat((group.extent * TALL).ceil() as i32),
            ),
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
        // EXPERIMENT: a first step, and further ones while a cell stands far
        // from the blurred surface.
        for step in 0..=FURTHER {
            let more = std::sync::atomic::AtomicBool::new(false);
            let wider = Wider { smoothed, voxel_size, stamps, step, more: &more, tall };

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
                            Some(value) => [
                                IVec3::X,
                                IVec3::NEG_X,
                                IVec3::Y,
                                IVec3::NEG_Y,
                                IVec3::Z,
                                IVec3::NEG_Z,
                            ]
                            .iter()
                            .any(|&side| fill(brick + side) != Some(value)),
                        };
                        if moves {
                            bricks.push((brick, from, to));
                        }
                    }
                }
            }

            // What each voxel is to hold, worked out from the field as the
            // frame's blends left it, a brick at a time and across the cores.
            let read: &Volume = volume;
            let work_out = |region: &mut FieldRegion,
                            &(brick, from, to): &(IVec3, IVec3, IVec3)| {
                read.snapshot(from, to, region);
                wider.brick(region, stamps, from, to).map(|changes| (brick, changes))
            };
            let mut changes: FxHashMap<IVec3, Vec<(u16, f32)>> = if bricks.len() > 1 {
                bricks.par_iter().map_init(FieldRegion::new, work_out).flatten().collect()
            } else {
                bricks.iter().filter_map(|brick| work_out(region, brick)).collect()
            };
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
            if !more.load(std::sync::atomic::Ordering::Relaxed) {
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
    more: &'a std::sync::atomic::AtomicBool,
    tall: f32,
}

impl Wider<'_> {
    /// What a voxel holding `value` holds after the move, its weights
    /// summing to `sum` and each times what its stamp may move the surface
    /// to `held`, over `count` stamps, and the copy's
    /// surface `shift` from it: see the module documentation.
    #[inline]
    fn moved(
        &self,
        value: f32,
        (sum, held, count): (f32, f32, u32),
        (shift, facing): (f32, f32),
        far: f32,
    ) -> f32 {
        let share = (sum / count as f32).min(1.0);
        let part = 1.0 - (1.0 - share).powi(count as i32);
        // EXPERIMENT: what is left for the steps after this one.
        let left = part * SHARE * far.abs() - held - self.step as f32;
        if left > 0.0 && facing > 0.0 && self.step < FURTHER {
            self.more.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if self.step == 0 {
            let moved = part * shift;
            return (value + moved.clamp(-held, held) * facing).clamp(INSIDE, OUTSIDE);
        }
        let take = left + 1.0;
        if take <= 0.0 || (far > 0.0) != (shift > 0.0) {
            return value;
        }
        (value + take.min(1.0) * far.signum() * facing).clamp(INSIDE, OUTSIDE)
    }

    /// One voxel, its six neighbours read from `region`.
    fn one(&self, region: &FieldRegion, voxel: IVec3, value: f32, _: (f32, f32, u32)) -> f32 {
        let six = region.neighbours(voxel);
        if (value == INSIDE || value == OUTSIDE) && six.iter().all(|&next| next == value) {
            return value;
        }
        let [up_x, down_x, up_y, down_y, up_z, down_z] = six;
        let (x, y, z) = (up_x - down_x, up_y - down_y, up_z - down_z);
        let inverse = 1.0 / (x * x + y * y + z * z).sqrt();
        if !(inverse.is_finite() && inverse > 0.0) {
            return value;
        }
        let foot = Vec3::new(
            voxel.x as f32 - x * inverse * value,
            voxel.y as f32 - y * inverse * value,
            voxel.z as f32 - z * inverse * value,
        );
        // EXPERIMENT: each stamp weighed between the cell and its foot on
        // the blurred surface.
        let (way, far) = self.smoothed.stands(foot);
        let base = foot - way * far;
        let (mut sum, mut held, mut count) = (0.0_f32, 0.0_f32, 0_u32);
        for kept in self.stamps {
            let weight = kept.weigh(voxel.as_vec3(), base, self.voxel_size);
            if weight > 0.0 {
                sum += weight;
                held += weight * kept.most;
                count += 1;
            }
        }
        if count == 0 {
            return value;
        }
        self.moved(value, (sum, held, count), self.smoothed.shift(foot, six, value), far)
    }

    /// Four voxels along X from `here`, those whose bit is set in `lanes`,
    /// into `values`: [`Wider::one`] four at a time, to its bits.
    #[cfg(target_arch = "x86_64")]
    fn four(
        &self,
        region: &FieldRegion,
        here: IVec3,
        values: &mut [f32],
        weights: (&[f32], &[f32], &[u32]),
        lanes: i32,
    ) {
        use std::arch::x86_64::*;
        let (sums, holds, counts) = weights;
        let at = |lane: usize| (sums[lane], holds[lane], counts[lane]);
        let (low, size, field) = region.layout();
        let local = here - low;
        // EXPERIMENT: the scalar road alone.
        let clear = false
            && local.x > 0
            && local.x + 4 < size.x
            && local.y > 0
            && local.y + 1 < size.y
            && local.z > 0
            && local.z + 1 < size.z;
        if !clear {
            for (lane, value) in values.iter_mut().enumerate().take(4) {
                if lanes >> lane & 1 != 0 {
                    let voxel = here + IVec3::X * lane as i32;
                    *value = self.one(region, voxel, *value, at(lane));
                }
            }
            return;
        }
        let (row, plane) = (size.x as usize, (size.x * size.y) as usize);
        let index = local.x as usize + local.y as usize * row + local.z as usize * plane;
        // SAFETY: SSE2 is part of x86-64, and every load is of a slice that
        // was bounds checked.
        unsafe {
            let load = |from: usize| _mm_loadu_ps(field[from..from + 4].as_ptr());
            let six = [
                load(index + 1),
                load(index - 1),
                load(index + row),
                load(index - row),
                load(index + plane),
                load(index - plane),
            ];
            let value = _mm_loadu_ps(values[..4].as_ptr());
            let mut settled = _mm_or_ps(
                _mm_cmpeq_ps(value, _mm_set1_ps(INSIDE)),
                _mm_cmpeq_ps(value, _mm_set1_ps(OUTSIDE)),
            );
            for next in six {
                settled = _mm_and_ps(settled, _mm_cmpeq_ps(next, value));
            }
            if let Some((shift, facing, reaching)) =
                self.smoothed.shift_four(six, here, (value, value), settled, lanes)
            {
                let (mut shifts, mut facings) = ([0.0_f32; 4], [0.0_f32; 4]);
                _mm_storeu_ps(shifts.as_mut_ptr(), shift);
                _mm_storeu_ps(facings.as_mut_ptr(), facing);
                let moving = _mm_movemask_ps(reaching) & lanes;
                for lane in 0..4 {
                    if moving >> lane & 1 != 0 {
                        values[lane] =
                            self.moved(values[lane], at(lane), (shifts[lane], facings[lane]), 0.0);
                    }
                }
            }
        }
    }

    /// The voxels of one brick, `from` to `to`, that the move changes, by
    /// their place in the brick, and what each is to hold: nothing if none.
    fn brick(
        &self,
        region: &FieldRegion,
        stamps: &[Kept],
        from: IVec3,
        to: IVec3,
    ) -> Option<Vec<(u16, f32)>> {
        let (low, size, field) = region.layout();
        let count = (to.x - from.x + 1) as usize;
        let mut changes = Vec::new();
        let mut sums = [0.0_f32; BRICK_DIM];
        let mut holds = [0.0_f32; BRICK_DIM];
        let mut counts = [0_u32; BRICK_DIM];
        let mut values = [0.0_f32; BRICK_DIM];
        // The stamps that reach a row, and from where to where along it.
        let mut spans: Vec<(usize, i32, i32)> = Vec::with_capacity(stamps.len());
        let size_v = self.voxel_size;
        for z in from.z..=to.z {
            for y in from.y..=to.y {
                spans.clear();
                let (py, pz) = (y as f32 * size_v, z as f32 * size_v);
                for (index, kept) in stamps.iter().enumerate() {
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
                    let start = ((middle - half).floor() as i32).max(from.x);
                    let end = ((middle + half).ceil() as i32).min(to.x);
                    if start <= end {
                        spans.push((index, start, end));
                    }
                }
                if spans.is_empty() {
                    continue;
                }
                let first = IVec3::new(from.x, y, z);
                let local = first - low;
                let (row, plane) = (size.x as usize, (size.x * size.y) as usize);
                let start = local.x as usize + local.y as usize * row + local.z as usize * plane;
                let before = &field[start..start + count];
                // The voxels of the row at an end of the band with their six
                // neighbours do not move, and are not weighed: most of a
                // brick's.
                let mut moving = 0_u32;
                for (at, &value) in before.iter().enumerate() {
                    let index = start + at;
                    let settled = (value == INSIDE || value == OUTSIDE)
                        && field[index - 1] == value
                        && field[index + 1] == value
                        && field[index - row] == value
                        && field[index + row] == value
                        && field[index - plane] == value
                        && field[index + plane] == value;
                    if !settled {
                        moving |= 1 << at;
                    }
                }
                if moving == 0 {
                    continue;
                }
                let sums = &mut sums[..count];
                let holds = &mut holds[..count];
                let counts = &mut counts[..count];
                sums.fill(0.0);
                holds.fill(0.0);
                counts.fill(0);
                for &(index, start, end) in &spans {
                    let kept = &stamps[index];
                    let (mut at, last) = ((start - from.x) as usize, (end - from.x) as usize);
                    while at <= last {
                        let lanes = (last - at + 1).min(4);
                        let wanted = moving >> at & ((1 << lanes) - 1);
                        if wanted != 0 {
                            let xs = Vec4::new(0.0, 1.0, 2.0, 3.0)
                                + Vec4::splat((from.x + at as i32) as f32);
                            let weights = kept.four(xs * size_v, py, pz).to_array();
                            for (lane, &weight) in weights.iter().enumerate().take(lanes) {
                                let _ = weight;
                                if wanted >> lane & 1 != 0 {
                                    sums[at + lane] += weight;
                                    holds[at + lane] += weight * kept.most;
                                    counts[at + lane] += 1;
                                }
                            }
                        }
                        at += 4;
                    }
                }
                let values = &mut values[..count];
                values.copy_from_slice(before);
                #[cfg_attr(not(target_arch = "x86_64"), allow(unused_mut))]
                let mut done = 0;
                #[cfg(target_arch = "x86_64")]
                while done + 4 <= count {
                    let lanes = (0..4).fold(0, |lanes, lane| {
                        if counts[done + lane] > 0 { lanes | 1 << lane } else { lanes }
                    });
                    if lanes != 0 {
                        self.four(
                            region,
                            first + IVec3::X * done as i32,
                            &mut values[done..done + 4],
                            (
                                &sums[done..done + 4],
                                &holds[done..done + 4],
                                &counts[done..done + 4],
                            ),
                            lanes,
                        );
                    }
                    done += 4;
                }
                for at in done..count {
                    if counts[at] > 0 {
                        let voxel = first + IVec3::X * at as i32;
                        values[at] =
                            self.one(region, voxel, values[at], (sums[at], holds[at], counts[at]));
                    }
                }
                let brick_first = first & IVec3::splat(BRICK_DIM as i32 - 1);
                let index = brick_index(
                    brick_first.x as usize,
                    brick_first.y as usize,
                    brick_first.z as usize,
                );
                for at in 0..count {
                    if values[at].to_bits() != before[at].to_bits() {
                        changes.push(((index + at) as u16, values[at]));
                    }
                }
            }
        }
        (!changes.is_empty()).then_some(changes)
    }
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
