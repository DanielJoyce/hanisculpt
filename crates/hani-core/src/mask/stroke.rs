// SPDX-License-Identifier: AGPL-3.0-only

//! A mask stroke that ends in the brush's own falloff.
//!
//! Found by the maintainer on 2026-11-27: the brushes "instead of a smooth
//! fade to 0% at the ring ... almost always has some kind of edge / border
//! when painting / masking".
//!
//! The mask was first blended toward its target by each stamp's weight,
//! once a stamp, and a stroke is a stamp every few voxels. So a voxel the
//! brush passed over was blended dozens of times, and with eight bits
//! rounded to nearest it settled where one more step is under half a
//! level: at `255 - 0.5 / weight`. Under the smooth falloff a weight of a
//! two hundredth is 96 percent of the way out, so a stroke was protected
//! nearly to the full at 96 percent of its radius and nothing beyond: the
//! ring the maintainer saw. Measured then: 300 stamps at radius 8 left
//! `[255 x 8, 0]`, and a stroke at radius 10, a stamp every half
//! millimetre, `[255 x 7, 247, 190, 59, 0, 0]`.
//!
//! A [`MaskStroke`] gives a voxel the most weight any stamp of the stroke
//! gave it, applied once to what the voxel held when the stroke first
//! reached it: `before + (target - before) * most`. A stroke's middle is
//! the brush's strength of the way to the target, and across it the
//! protection follows the falloff out to nothing at the radius, however
//! many stamps there are. A second stroke over the first goes the same
//! share again of what is left, as a second coat of paint does
//! (`paint/stroke.rs` lays its coats the same way).
//!
//! **A stroke goes one way.** It is made with its [`MaskOp`] and a stamp is
//! not given one: what it has given a voxel is a share of the way to one
//! target, and says nothing of the way to another. So a brick that already
//! holds the target throughout can be passed over with nothing noted of it.
//! While a stamp was given its op, a stroke could turn in the middle, and
//! left a step of up to 255 where it did.
//!
//! Blur has no target and is stamped by itself, here too
//! (`Brush::blur_mask`), as is the [`MaskOp`] a stroke is given.
//!
//! **A stroke reaches through or stays on one side** ([`MaskReach`], asked for
//! by the maintainer in issue 695), and does so from its first stamp to its
//! last. Which voxels are on the stamp's side is `mask/one_side.rs`.

use std::collections::HashMap;

use glam::{IVec3, Vec3};

use crate::brick::{BRICK_VOXELS, BrickCoord};
use crate::brush::behind::Twins;
use crate::brush::compound::{Profile, Slope};
use crate::brush::footprint::{Footprint, RowAtHand};
use crate::brush::{Brush, BrushScratch, Stamp, Symmetry};
use crate::mask::one_side::{BESIDE, OneSide, Share, SharesRound};
use crate::mask::{PROTECTED, UNMASKED};
use crate::volume::plan::Visit;
use crate::volume::{BrickPreview, BrickVerdict, Volume};

/// What a mask stroke does to the protection under the brush.
///
/// Three operations and no fourth, and the absence of one is worth naming: a
/// destructive whole-mask operation is **never** the degenerate no-movement
/// case of a local one. ZBrush's blur is the zero-drag case of its mask paint,
/// which has been its top masking complaint since 2007 and which its vendor
/// answers by telling people to set the blur strength to zero and leave the
/// gesture firing. A mask stroke of zero length here is a zero-length stroke,
/// full stop; Clear, Invert and the absolute Blur are buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskOp {
    /// Paint protection in. The plain left drag.
    Raise,
    /// Take it away. Control, alt, or the eraser end of the stylus -- the
    /// direction is worked out by the caller and NOT by
    /// [`BrushKind::is_directional`], which answers false for three of the seven
    /// brushes and would silently invert this for them.
    ///
    /// [`BrushKind::is_directional`]: crate::brush::BrushKind::is_directional
    Lower,
    /// Soften what is already there, locally, under the brush. Shift.
    Blur,
}

/// How far into the model a stroke of the mask's brush goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MaskReach {
    /// All of the brush's ball, the far side of a thin part with the near one:
    /// a wing in one stroke.
    #[default]
    Through,
    /// The side of the model the stamp is pressed on, as paint is laid
    /// (`brush/facing.rs`): round an edge and into a groove, and not through a
    /// wall.
    OneSide,
}

/// What one stroke has done to the voxels of one brick.
struct Held {
    /// What each voxel held when the stroke first reached it.
    before: Box<[u8; BRICK_VOXELS]>,
    /// The most weight any stamp of the stroke gave each voxel, in 255ths.
    /// Nought is a voxel the stroke has not reached.
    most: Box<[u8; BRICK_VOXELS]>,
}

impl Held {
    fn new() -> Self {
        let zeros =
            || vec![0_u8; BRICK_VOXELS].into_boxed_slice().try_into().expect("BRICK_VOXELS");
        Self { before: zeros(), most: zeros() }
    }
}

/// One stroke of the mask brush, of one op from its first stamp to its last.
/// Another stroke is another of these. See the module documentation.
pub struct MaskStroke {
    op: MaskOp,
    reach: MaskReach,
    held: HashMap<BrickCoord, Held>,
    twins: Twins,
}

impl MaskStroke {
    /// A stroke that is to do `op`, through the model, and has reached
    /// nothing yet.
    pub fn new(op: MaskOp) -> Self {
        Self { op, reach: MaskReach::Through, held: HashMap::new(), twins: Twins::default() }
    }

    /// The stroke, before its first stamp, going as far into the model as
    /// `reach` says.
    pub fn reaching(self, reach: MaskReach) -> Self {
        debug_assert!(self.held.is_empty(), "a stroke has one reach");
        Self { reach, ..self }
    }

    /// Mask under one stamp of the stroke, and under its mirrors when
    /// symmetry is on, each on its own side of the model.
    ///
    /// Mirroring was not in the mask's first plan and is here on
    /// purpose: the three mirror toggles stay lit in the tool strip while the
    /// mask tool is live, and the mirror planes stay drawn in the viewport, so
    /// a mask that ignored them would be the interface saying one thing and
    /// the tool doing another.
    pub fn stamp(
        &mut self,
        brush: &Brush,
        volume: &mut Volume,
        stamp: &Stamp,
        symmetry: Symmetry,
        centre: Vec3,
        scratch: &mut BrushScratch,
    ) {
        let profile = Profile::of(brush.falloff);
        self.stamp_shaped(brush, profile, volume, stamp, symmetry, centre, scratch);
    }

    /// [`MaskStroke::stamp`] with a cross-section that is more than the
    /// brush's own falloff curve: a flat middle, or the dome.
    ///
    /// However wide the flat middle, a voxel is left for the edge to fall
    /// over: narrower is a step, which no road may write ([`crate::mask`]).
    #[allow(clippy::too_many_arguments)]
    pub fn stamp_shaped(
        &mut self,
        brush: &Brush,
        profile: Profile,
        volume: &mut Volume,
        stamp: &Stamp,
        symmetry: Symmetry,
        centre: Vec3,
        scratch: &mut BrushScratch,
    ) {
        let widest = (1.0 - volume.voxel_size() / brush.radius).max(0.0);
        let slope = Profile { plateau: profile.plateau.min(widest), ..profile }.slope();
        // A frame's kept stamps of Smooth are let through by the mask they
        // were laid under: their wider move is made before the mask changes.
        // See `brush/door.rs`.
        scratch.finish_frame(volume);
        let stamp = &match self.reach {
            MaskReach::Through => *stamp,
            MaskReach::OneSide => OneSide::found(volume, stamp, brush.radius),
        };
        self.twins.start();
        for twin in symmetry.twins(centre).stamps(stamp) {
            let side = (self.reach == MaskReach::OneSide)
                .then(|| OneSide::of(volume, stamp, &twin, brush.radius, &mut self.twins));
            match self.op {
                MaskOp::Blur => brush.blur_mask(slope, volume, &twin, side.as_ref(), scratch),
                MaskOp::Raise | MaskOp::Lower => {
                    self.one(brush, slope, volume, &twin, side.as_ref())
                }
            }
        }
    }

    fn one(
        &mut self,
        brush: &Brush,
        slope: Slope,
        volume: &mut Volume,
        stamp: &Stamp,
        side: Option<&OneSide>,
    ) {
        let op = self.op;
        if brush.radius <= 0.0 || brush.strength <= 0.0 || stamp.pressure <= 0.0 {
            return;
        }
        let voxel_size = volume.voxel_size();
        let gain = crate::brush::gain(brush.strength, stamp.pressure);
        let extent = Vec3::splat(brush.radius);
        let (lo, hi) = volume.voxel_bounds(stamp.centre - extent, stamp.centre + extent);
        let pattern = brush.pattern.prepare(voxel_size, stamp);
        let middle = stamp.centre;
        let print = Footprint::ball(middle, brush.radius, slope, gain);
        // Each brick with what the stroke has done to it, taken out for the
        // stamp and put back after it, as a stroke of paint does with its
        // coverage. A brick out of the ball is not reached, and one that is
        // already everywhere what this lays has nothing to be given, now or
        // by a later stamp, which lays the same.
        let whole = if op == MaskOp::Raise { PROTECTED } else { UNMASKED };
        let target = f32::from(whole);
        let planned = volume.plan_mask(lo, hi, None, |preview| {
            if out_of_the_ball(preview, middle, brush.radius, voxel_size)
                || preview.uniform == Some(whole)
            {
                BrickVerdict::Skip
            } else {
                BrickVerdict::Whole
            }
        });
        // And what of each is on the stamp's side, all of it to a stamp that
        // goes through.
        let shares = match side {
            None => vec![Share::All(255); planned.len()],
            Some(side) => {
                let bricks: Vec<BrickCoord> = planned.iter().map(|visit| visit.coord).collect();
                side.of_bricks(volume, &bricks)
            }
        };
        let mut visits: Vec<Visit<(Option<Held>, Share, RowAtHand)>> = planned
            .into_iter()
            .zip(shares)
            .filter(|(_, share)| *share != Share::All(0))
            .map(|(visit, share)| {
                let held = self.held.remove(&visit.coord);
                let row = RowAtHand::new(visit.hi);
                visit.with((held, share, row))
            })
            .collect();
        let ball = (middle, brush.radius);
        let lay = Lay { op, target, pattern: &pattern };
        // A stamp of a few voxels has rows too short to be worth weighing
        // together (timed at 1 to 12 voxels of radius).
        if hi.x - lo.x < 14 {
            volume.edit_mask_bricks(
                &mut visits,
                ball,
                |(held, share, _), _, index, position, was| {
                    let weight = print.weight_in_ball(position);
                    lay.given(held, share, index, was, weight, position)
                },
            );
        } else {
            volume.edit_mask_bricks(
                &mut visits,
                ball,
                |(held, share, row), voxel, index, position, was| {
                    let weight = row.at(&print, voxel, index, voxel_size);
                    lay.given(held, share, index, was, weight, position)
                },
            );
        }
        for visit in visits {
            if let Some(held) = visit.state.0 {
                self.held.insert(visit.coord, held);
            }
        }
    }
}

/// What Raise and Lower lay, a voxel at a time.
struct Lay<'a> {
    op: MaskOp,
    /// What the op takes a voxel toward.
    target: f32,
    pattern: &'a crate::brush::pattern::Prepared,
}

impl Lay<'_> {
    /// What a voxel that held `protection` has of a stamp that has `weight` of
    /// itself there, and `held`, what the stroke has given its brick.
    #[inline(always)]
    fn given(
        &self,
        held: &mut Option<Held>,
        share: &Share,
        index: usize,
        protection: u8,
        weight: f32,
        position: Vec3,
    ) -> u8 {
        let share = share.at(index);
        if weight <= 0.0 || share == 0 {
            return protection;
        }
        let weight = weight * self.pattern.weight(position) * (f32::from(share) / 255.0);
        let weight = byte_near(weight.clamp(0.0, 1.0) * 255.0);
        if weight == 0 {
            return protection;
        }
        let brick = held.get_or_insert_with(Held::new);
        if brick.most[index] == 0 {
            brick.before[index] = protection;
        } else if weight <= brick.most[index] {
            return protection;
        }
        brick.most[index] = brick.most[index].max(weight);
        let before = f32::from(brick.before[index]);
        let next = before + (self.target - before) * f32::from(brick.most[index]) / 255.0;
        // **Toward the self.target only where it is within a level.** Eight
        // bits cannot hold a proportional blend exactly, so the rounding
        // has to go somewhere. To nearest alone can stop a level short
        // of `PROTECTED`, and the planner's skip and the plane cut's
        // spared-brick test both compare against `PROTECTED` exactly,
        // so a mask a user had painted solid would still let a cut
        // through. Toward the self.target everywhere would add a level to
        // every voxel the brush touches at all, since a step of
        // `(255 - before) * w` ceils to 1 however small `w` is, and
        // stroke over stroke harden the feathered rim `crate::mask`
        // requires. So Raise snaps in the last level alone.
        //
        // **Lower floors everywhere, because `UNMASKED` is not a value
        // but the absent state.** [`crate::MaskField::collapse`] drops a
        // brick only at exactly 0, so a residue of 2 left by a rounded
        // erase is permanent: `is_free` stays false, the standing card
        // goes on naming a body at 1%, Move's cap goes on being halved,
        // and no amount of further erasing clears it. Falling short of
        // 255 has no equivalent: it costs sparing at the rim of a cut
        // and nothing else.
        let next = match self.op {
            MaskOp::Raise if self.target - next < 1.0 => byte_up(next),
            MaskOp::Lower => next as u8,
            _ => byte_near(next),
        };
        next.clamp(UNMASKED, PROTECTED)
    }
}

/// `value.round()` as the byte it casts to. As with `floor`
/// ([`crate::region::floor_parts`]), a rounding is no instruction of the
/// processor a release is built for, and a cast is. Added and not chosen:
/// which way a voxel rounds is anyone's guess, and a jump on it cost more than
/// the rounding.
#[inline(always)]
fn byte_near(value: f32) -> u8 {
    let whole = value as u8;
    whole.saturating_add(u8::from(value - f32::from(whole) >= 0.5))
}

/// `value.ceil()`, the same way.
#[inline(always)]
fn byte_up(value: f32) -> u8 {
    let whole = value as u8;
    whole.saturating_add(u8::from(value > f32::from(whole)))
}

/// Whether no voxel of the brick that a stamp's box covers is within
/// `radius` of the stamp's middle. Grown by a voxel, so that this bounds the
/// test each voxel makes and does not race the last bit of its rounding.
fn out_of_the_ball(preview: &BrickPreview<u8>, middle: Vec3, radius: f32, voxel_size: f32) -> bool {
    box_out_of_the_ball(preview.lo, preview.hi, middle, radius, voxel_size)
}

/// [`out_of_the_ball`] of the box of voxels from `lo` to `hi`.
fn box_out_of_the_ball(lo: IVec3, hi: IVec3, middle: Vec3, radius: f32, voxel_size: f32) -> bool {
    let slack = Vec3::splat(voxel_size);
    let low = lo.as_vec3() * voxel_size - slack;
    let high = hi.as_vec3() * voxel_size + slack;
    middle.clamp(low, high).distance_squared(middle) >= radius * radius
}

impl Brush {
    /// Blur the mask under one stamp.
    ///
    /// # Why this is not a `BrushKind`
    ///
    /// Masking is a TOOL and never a brush: the digits index
    /// [`BrushKind::ALL`], and a `BrushKind` that must never write the field
    /// would need an arm in five exhaustive matches inside this crate for a
    /// variant every one of them would have to refuse. It borrows the brush's
    /// radius, falloff, pattern and pressure -- which is what makes `s`, `[`,
    /// `]` and the falloff curves work on it with no new code, and which is
    /// what ZBrush does -- and it has its own strength, held by the caller.
    ///
    /// # Blend toward the target, never add to the value
    ///
    /// `new = old + (target - old) * weight`, with `weight` in `0..=1` by
    /// construction, exactly as Smooth, Flatten and Clay blend toward theirs,
    /// and the target is the voxel's neighbourhood average. Repeated stamps
    /// converge on it instead of overshooting it, and the edge of every stamp
    /// is FEATHERED because the falloff is a factor of the blend rather than
    /// an addition to it. The second is a rule and not a preference --
    /// [`crate::mask`] gives its three independent justifications, of which
    /// the sharpest is that a step in the mask is a fold in the geometry
    /// under Move.
    ///
    /// The pattern multiplies in here as it does on the field, and that is
    /// deliberate: it is already pinned to `0..=1`, so blurring through
    /// Scales or Cracks cannot escape the range. Turning it off would be code
    /// added to remove capability.
    ///
    /// [`BrushKind::ALL`]: crate::brush::BrushKind::ALL
    ///
    /// # On one side
    ///
    /// With a `side`, the average is of the neighbours on it, each by its
    /// share: a wall of a few voxels has the far side's a voxel or two under
    /// the near one's, and stamp after stamp the bare far side would wash the
    /// near one's protection out.
    fn blur_mask(
        &self,
        slope: Slope,
        volume: &mut Volume,
        stamp: &Stamp,
        side: Option<&OneSide>,
        scratch: &mut BrushScratch,
    ) {
        if self.radius <= 0.0 || self.strength <= 0.0 || stamp.pressure <= 0.0 {
            return;
        }

        let voxel_size = volume.voxel_size();
        let inverse_radius = 1.0 / self.radius;
        let gain = crate::brush::gain(self.strength, stamp.pressure);
        let extent = Vec3::splat(self.radius);
        let (lo, hi) = volume.voxel_bounds(stamp.centre - extent, stamp.centre + extent);

        // Blur is not a per voxel function, so it runs the same two-phase
        // shape every field brush that reads its neighbours runs: copy the box
        // out, then write back using only the copy. Without it a voxel would
        // average a mixture of old and new values and the result would depend
        // on visiting order. The copy is of what the plan visits, and so is
        // made after it.

        let pattern = self.pattern.prepare(voxel_size, stamp);

        let centre = stamp.centre;
        let radius_squared = self.radius * self.radius;

        // A voxel is averaged with the six it touches, and an average of one
        // value is that value: in a brick that holds one, only what is a voxel
        // from something else can change.
        let decide = |preview: &BrickPreview<u8>| {
            if out_of_the_ball(preview, centre, self.radius, voxel_size) {
                BrickVerdict::Skip
            } else if preview.uniform.is_some() {
                BrickVerdict::OnlyNearDifferentNeighbours
            } else {
                BrickVerdict::Whole
            }
        };
        let planned = volume.plan_mask(lo, hi, Some(1), decide);
        let shares = side.map(|side| {
            let bricks: Vec<BrickCoord> = planned.iter().map(|visit| visit.coord).collect();
            side.and_beside(volume, &bricks, |coord| {
                let (low, high) = (coord.origin(), coord.max_voxel());
                !box_out_of_the_ball(low, high, centre, self.radius, voxel_size)
            })
        });
        let mut visits: Vec<Visit<Option<SharesRound<'_>>>> = planned
            .into_iter()
            .map(|visit| {
                let around = shares.as_ref().map(|shares| SharesRound::new(shares, visit.coord));
                visit.with(around)
            })
            .filter(|visit| visit.state.as_ref().is_none_or(|around| *around.own != Share::All(0)))
            .collect();
        let parts = visits.iter().map(|visit| (visit.lo, visit.hi));
        volume.snapshot_mask_round(lo, hi, &mut scratch.region, 1, parts);
        let region = &scratch.region;
        let ball = (centre, self.radius);
        volume.edit_mask_bricks(&mut visits, ball, |around, voxel, index, position, protection| {
            let offset = position - centre;
            if offset.length_squared() >= radius_squared {
                return protection;
            }
            let distance = offset.length() * inverse_radius;
            let mut weight = slope.weight(distance) * gain * pattern.weight(position);
            if weight <= 0.0 {
                return protection;
            }
            // The kernel Smooth already uses on the field, over a snapshot of
            // the mask instead of a snapshot of the distances.
            let held = protection as f32;
            let target = match around {
                Some(around) => {
                    weight *= f32::from(around.own.at(index)) / 255.0;
                    if weight <= 0.0 {
                        return protection;
                    }
                    match around.beside(index) {
                        None => region.neighbour_average(voxel),
                        Some(beside) => {
                            let all: u32 = beside.iter().map(|share| u32::from(*share)).sum();
                            let sum: f32 = BESIDE
                                .iter()
                                .zip(beside)
                                .map(|(step, share)| f32::from(share) * region.get(voxel + step))
                                .sum();
                            if all > 0 { sum / all as f32 } else { held }
                        }
                    }
                }
                None => region.neighbour_average(voxel),
            };
            // To nearest, and snapped toward neither end: Blur has no exact
            // target, and rounding its step away from the value would make a
            // settled region dither one level either side of its own
            // neighbourhood average forever. Raise and Lower snap, and say
            // why, in `MaskStroke`.
            byte_near(held + (target - held) * weight)
        });
    }
}

#[cfg(test)]
#[path = "stroke_tests.rs"]
mod mask_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brush::compound::{MOST_PLATEAU, Shape};
    use crate::brush::{BrushDirection, FalloffCurve};
    use glam::IVec3;

    /// A flat floor at z = 0 in a box, at one voxel a millimetre.
    fn floor() -> Volume {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::new(0.0, 0.0, -400.0), 400.0);
        volume
    }

    /// The protection along a line across a straight stroke down the y
    /// axis, from its middle line outward, one voxel a step.
    fn across(volume: &Volume, out: i32) -> Vec<u8> {
        (0..=out).map(|x| volume.mask().at(IVec3::new(x, 0, 0))).collect()
    }

    /// A stroke down the y axis, a stamp every `spacing` millimetres.
    fn stroke(volume: &mut Volume, brush: &Brush, op: MaskOp, spacing: f32) {
        stroke_shaped(volume, brush, Profile::of(brush.falloff), op, spacing);
    }

    /// [`stroke`] with a cross-section of its own.
    fn stroke_shaped(
        volume: &mut Volume,
        brush: &Brush,
        profile: Profile,
        op: MaskOp,
        spacing: f32,
    ) {
        let mut stroke = MaskStroke::new(op);
        let mut scratch = BrushScratch::new();
        let mut y = -30.0;
        while y <= 30.0 {
            let stamp = Stamp::new(Vec3::new(0.0, y, 0.0), Vec3::Z, BrushDirection::Add);
            let (off, middle) = (Symmetry::default(), Vec3::ZERO);
            stroke.stamp_shaped(brush, profile, volume, &stamp, off, middle, &mut scratch);
            y += spacing;
        }
    }

    /// A stroke's protection across it is the falloff, from full in the
    /// middle to nothing at the radius, however close the stamps are: the
    /// ring the maintainer saw was a stroke settling nearly solid out to
    /// the rim.
    #[test]
    fn a_stroke_fades_to_nothing_at_its_radius_however_many_stamps() {
        let brush = Brush { radius: 10.0, strength: 1.0, ..Brush::default() };
        for spacing in [0.5_f32, 2.0, 5.0] {
            let mut volume = floor();
            stroke(&mut volume, &brush, MaskOp::Raise, spacing);
            let profile = across(&volume, 11);
            assert_eq!(profile[0], PROTECTED, "{spacing}: {profile:?}");
            for x in 0..=11 {
                let falloff = FalloffCurve::Smooth.weight(x as f32 / 10.0);
                let want = (falloff * 255.0).round();
                assert!(
                    (f32::from(profile[x]) - want).abs() <= 2.0,
                    "spacing {spacing}: {x} mm out is {} where the falloff is {want}: {profile:?}",
                    profile[x]
                );
            }
            assert!(profile[10] == 0 && profile[11] == 0);
        }
    }

    /// A stroke has the cross-section the brush shows, its flat middle and
    /// its dome with it (issue 440), whether it protects or frees. The widest
    /// middle leaves a voxel for the edge: at ten voxels nine tenths of the
    /// radius, and not the nineteen twentieths asked for, which is a step.
    #[test]
    fn a_stroke_has_the_cross_section_the_brush_shows() {
        let brush = Brush { radius: 10.0, strength: 1.0, ..Brush::default() };
        for shape in Shape::ALL {
            for (asked, left) in [(0.0, 0.0), (0.5, 0.5), (MOST_PLATEAU, 0.9)] {
                let shown = Profile { shape, plateau: left };
                let profile = Profile { shape, plateau: asked };
                let mut volume = floor();
                stroke_shaped(&mut volume, &brush, profile, MaskOp::Raise, 1.0);
                let raised = across(&volume, 11);
                volume.edit_mask(IVec3::splat(-40), IVec3::splat(40), |_, _, _| PROTECTED);
                stroke_shaped(&mut volume, &brush, profile, MaskOp::Lower, 1.0);
                let lowered = across(&volume, 11);
                for x in 0..=11 {
                    let want = shown.weight(x as f32 / 10.0) * 255.0;
                    let (up, down) = (f32::from(raised[x]), 255.0 - f32::from(lowered[x]));
                    assert!((up - want).abs() <= 2.0, "{profile:?} at {x}: {raised:?}");
                    assert!((down - want).abs() <= 2.0, "{profile:?} at {x}: {lowered:?}");
                }
            }
        }
    }

    /// And a stamp of Blur goes that share of the way to what is around a
    /// voxel, over a mask that stops dead at the plane x = 0.
    #[test]
    fn a_blur_has_the_cross_section_the_brush_shows() {
        let brush = Brush { radius: 10.0, strength: 1.0, ..Brush::default() };
        let stamp = Stamp::new(Vec3::ZERO, Vec3::Z, BrushDirection::Add);
        for shape in Shape::ALL {
            let profile = Profile { shape, plateau: 0.5 };
            let mut volume = floor();
            let (lo, hi) = (IVec3::splat(-12), IVec3::splat(12));
            volume.edit_mask(
                lo,
                hi,
                |_, position, _| {
                    if position.x < 0.0 { PROTECTED } else { UNMASKED }
                },
            );
            let mut stroke = MaskStroke::new(MaskOp::Blur);
            let (off, scratch) = (Symmetry::default(), &mut BrushScratch::new());
            stroke.stamp_shaped(&brush, profile, &mut volume, &stamp, off, Vec3::ZERO, scratch);
            for y in 0..=10 {
                // One of the six neighbours is over the line.
                let want = 255.0 / 6.0 * profile.weight(y as f32 / 10.0);
                let held = f32::from(volume.mask().at(IVec3::new(0, y, 0)));
                assert!((held - want).abs() <= 1.0, "{profile:?} at {y}: {held}, not {want}");
            }
        }
    }

    /// A stroke at half strength goes half way, and a second goes half of
    /// what is left; an eraser at full strength leaves nothing in its
    /// middle and a fade at its edge.
    #[test]
    fn strokes_go_their_strength_of_the_way_and_an_eraser_clears() {
        let half = Brush { radius: 8.0, strength: 0.5, ..Brush::default() };
        let mut volume = floor();
        stroke(&mut volume, &half, MaskOp::Raise, 1.0);
        assert_eq!(volume.mask().at(IVec3::ZERO), 128);
        stroke(&mut volume, &half, MaskOp::Raise, 1.0);
        assert_eq!(volume.mask().at(IVec3::ZERO), 192);

        let full = Brush { radius: 8.0, strength: 1.0, ..Brush::default() };
        stroke(&mut volume, &full, MaskOp::Raise, 1.0);
        assert_eq!(volume.mask().at(IVec3::ZERO), PROTECTED);
        let was = across(&volume, 8);
        let eraser = Brush { radius: 4.0, ..full };
        stroke(&mut volume, &eraser, MaskOp::Lower, 1.0);
        let profile = across(&volume, 8);
        assert_eq!(profile[0], UNMASKED, "{profile:?}");
        for x in 1..4 {
            // What was there, less the eraser's falloff of it.
            let left = 1.0 - FalloffCurve::Smooth.weight(x as f32 / 4.0);
            let want = f32::from(was[x]) * left;
            assert!((f32::from(profile[x]) - want).abs() <= 1.5, "{x}: {profile:?} from {was:?}");
        }
        assert_eq!(profile[4..], was[4..], "past the eraser's radius");
    }
}

#[cfg(test)]
mod timing {
    use super::*;
    use crate::brush::BrushDirection;

    /// The twin of the paint's `what_a_stamp_of_paint_costs`.
    #[test]
    #[ignore = "a measurement, not a claim: run by hand, in release"]
    fn what_a_stamp_of_the_mask_costs() {
        for (voxel, radius) in [(0.25_f32, 3.0_f32), (0.25, 10.0), (0.1, 5.0)] {
            let brush = Brush { radius, ..Brush::default() };
            // Twenty stamps a quarter of a radius apart, as a stroke lays
            // them; the middle of eleven strokes, each on what the last left.
            let mut volume = Volume::new(voxel);
            volume.seed_sphere(Vec3::ZERO, 30.0);
            let mut time_of = |op: MaskOp| {
                let mut took: Vec<f64> = (0..11)
                    .map(|_| {
                        let mut stroke = MaskStroke::new(op);
                        let mut scratch = BrushScratch::new();
                        volume.begin_stroke();
                        let started = web_time::Instant::now();
                        for step in 0..20 {
                            let at = Vec3::new(step as f32 * radius * 0.25, 0.0, 30.0);
                            let stamp = Stamp::new(at, Vec3::Z, BrushDirection::Add);
                            let off = Symmetry::OFF;
                            stroke.stamp(
                                &brush,
                                &mut volume,
                                &stamp,
                                off,
                                Vec3::ZERO,
                                &mut scratch,
                            );
                        }
                        let each = started.elapsed().as_secs_f64() * 1000.0 / 20.0;
                        let _ = volume.end_stroke();
                        each
                    })
                    .collect();
                took.sort_by(f64::total_cmp);
                took[took.len() / 2]
            };
            let raise = time_of(MaskOp::Raise);
            let blur = time_of(MaskOp::Blur);
            let lower = time_of(MaskOp::Lower);
            eprintln!(
                "{:.0} voxels of radius at {voxel} mm: raise {raise:.3} ms a stamp, blur \
                 {blur:.3}, lower {lower:.3}",
                radius / voxel
            );
        }
    }
}
