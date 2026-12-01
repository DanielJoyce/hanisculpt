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
//! # Why it is the same move
//!
//! A stamp moves the surface at a voxel `f d` toward the copy's, where `f`
//! is its weight there and `d` how far the copy's surface is from it. A
//! copy serves several stamps, and after each `d` is `1 - f` of what it
//! was, so after `n` the surface has moved `1 - Π(1 - fᵢ)` of the first
//! `d`. The move made is `1 - (1 - Σ fᵢ / n)ⁿ` of `d`: the same for one
//! stamp, and for several
//! where their weights are alike, as the weights of stamps a quarter of a
//! radius apart are. Held, as each stamp's is, to `Σ fᵢ mᵢ`, `mᵢ` what a
//! stamp may move the surface. The mask is let in after, as the blends that
//! may overshoot let it in (`super::super::admit`).
//!
//! What differs: the copy is made at a group's first kept stamp, from the
//! field before its blend, as a stamp's own is made; and the group has one
//! reach, where a pen's pressure changed
//! along it: the mean of its stamps', each by how much it moves (its
//! strength, pressure and degree). Made at the frame's end instead, the copy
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

use super::{
    BEHIND, ReachScratch, SPAN, Smoothed, cell_of, coming_in, copy_for, nearest, reach_voxels,
    tidy, walled,
};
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
}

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
}

impl ReachScratch {
    /// Keep a stamp of the Smooth brush at `centre`, of `radius`, `gain` (its
    /// strength times its pressure), `falloff` and `pattern`, for its wider
    /// move at the frame's end. `displacement` is the most it may move the
    /// surface, in voxels. Nothing where its reach is under
    /// [`super::LEAST_REACH`], where it is the old stamp whole.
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
        let voxel_size = volume.voxel_size();
        let sigma = reach_voxels(gain, radius / voxel_size);
        let degree = coming_in(sigma, radius / voxel_size);
        if degree <= 0.0 {
            return;
        }
        let body = volume as *const Volume as usize;
        let generation = volume.field_generation();
        if !self.frame.groups.is_empty()
            && (self.frame.body != body || self.frame.written != generation)
        {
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
    /// documentation. Nothing if there were none, or if the field has been
    /// written since by something else, or the body is not theirs.
    pub(crate) fn finish_frame(&mut self, volume: &mut Volume, region: &mut FieldRegion) {
        self.frame.begun = false;
        if self.frame.groups.is_empty() {
            return;
        }
        let body = volume as *const Volume as usize;
        if self.frame.body == body && self.frame.written == volume.field_generation() {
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
        // at the first may serve; where a pen's pressure changed, their mean.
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
            (group.lo, group.hi),
            group.extent,
            stamps,
        );

        let shape = self.kept.as_ref().expect("a kept copy").shape;
        let smoothed: Smoothed = shape.over(&self.packed);
        let stamps = &group.stamps[..];
        let smoothed = &smoothed;
        let voxel_size = volume.voxel_size();
        let wider = Wider { smoothed, voxel_size, field: volume };
        let (lo, hi) = (group.lo, group.hi);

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
                        kept.centre.clamp(low, high).distance_squared(kept.centre)
                            < kept.radius_squared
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

        // What each voxel is to hold, worked out from the field as the
        // frame's blends left it, a brick at a time and across the cores.
        let read: &Volume = volume;
        let work_out = |region: &mut FieldRegion, &(brick, from, to): &(IVec3, IVec3, IVec3)| {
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

/// The field at each of `voxels`, which lie together: the brick map is asked
/// once for those in the brick the first is in, and again only for one that
/// is not.
#[inline]
fn read_field<const N: usize>(field: &Volume, voxels: [IVec3; N]) -> [f32; N] {
    let first = BrickCoord::containing(voxels[0]);
    let held = field.brick(first);
    voxels.map(|voxel| {
        let coord = BrickCoord::containing(voxel);
        let brick = if coord == first { held } else { field.brick(coord) };
        match brick {
            None => OUTSIDE,
            Some(brick) => {
                let local = voxel - coord.origin();
                brick.get(local.x as usize, local.y as usize, local.z as usize)
            }
        }
    })
}

/// The wider move at the frame's end, worked out.
#[derive(Clone, Copy)]
struct Wider<'a> {
    smoothed: &'a Smoothed<'a>,
    voxel_size: f32,
    /// The field as the frame's blends left it, for the bend of the surface
    /// where a brick's own snapshot does not reach.
    field: &'a Volume,
}

impl Wider<'_> {
    /// What a voxel holding `value` holds after the move, its weights
    /// summing to `sum` and each times what its stamp may move the surface
    /// to `held`, over `count` stamps, and the copy's
    /// surface `shift` from it: see the module documentation.
    #[inline]
    fn moved(&self, value: f32, (sum, held, count): (f32, f32, u32), shift: f32) -> f32 {
        let share = (sum / count as f32).min(1.0);
        let moved = (1.0 - (1.0 - share).powi(count as i32)) * shift;
        (value + moved.clamp(-held, held)).clamp(INSIDE, OUTSIDE)
    }

    /// One voxel, its six neighbours read from `region`.
    fn one(&self, region: &FieldRegion, voxel: IVec3, value: f32, weights: (f32, f32, u32)) -> f32 {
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
        let behind = Vec3::new(
            foot.x - x * inverse * BEHIND,
            foot.y - y * inverse * BEHIND,
            foot.z - z * inverse * BEHIND,
        );
        self.moved(value, weights, self.kept(region, foot, behind, self.smoothed.shift(foot)))
    }

    /// `shift`, the wider move of the surface at `foot`, less what would
    /// thin a wall ([`walled`]): `behind` is the point [`BEHIND`] voxels
    /// behind the surface there. Read from the brick's snapshot where that
    /// holds what is read, and from the field where it does not.
    #[inline]
    fn kept(&self, region: &FieldRegion, foot: Vec3, behind: Vec3, shift: f32) -> f32 {
        if shift <= 0.0 || shift.is_nan() {
            return shift;
        }
        let at = nearest(foot);
        let (cell, along) = cell_of(behind);
        let (lo, hi) = region.bounds();
        let span = IVec3::splat(SPAN);
        let round = [
            at,
            at + IVec3::X * SPAN,
            at - IVec3::X * SPAN,
            at + IVec3::Y * SPAN,
            at - IVec3::Y * SPAN,
            at + IVec3::Z * SPAN,
            at - IVec3::Z * SPAN,
        ];
        let [here, up_x, down_x, up_y, down_y, up_z, down_z] =
            if (at - span).cmplt(lo).any() || (at + span).cmpgt(hi).any() {
                read_field(self.field, round)
            } else {
                round.map(|voxel| region.get(voxel))
            };
        let six = [up_x, down_x, up_y, down_y, up_z, down_z];
        let corners = if cell.cmplt(lo).any() || cell.cmpge(hi).any() {
            read_field(
                self.field,
                std::array::from_fn(|corner| {
                    let corner = corner as i32;
                    cell + IVec3::new(corner & 1, corner >> 1 & 1, corner >> 2 & 1)
                }),
            )
        } else {
            region.cell(cell)
        };
        walled(shift, here, six, corners, along)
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
        let clear = local.x > 0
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
            if let Some((shift, reaching, feet)) =
                self.smoothed.shift_four(six, here, value, settled, lanes)
            {
                let mut shifts = [0.0_f32; 4];
                _mm_storeu_ps(shifts.as_mut_ptr(), shift);
                let moving = _mm_movemask_ps(reaching) & lanes;
                for lane in 0..4 {
                    if moving >> lane & 1 != 0 {
                        let [foot, behind] =
                            feet.map(|at| Vec3::new(at[0][lane], at[1][lane], at[2][lane]));
                        let shift = self.kept(region, foot, behind, shifts[lane]);
                        values[lane] = self.moved(values[lane], at(lane), shift);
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
                    let left = kept.radius_squared - dy * dy - dz * dz;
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
                                if wanted >> lane & 1 != 0 && weight > 0.0 {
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
