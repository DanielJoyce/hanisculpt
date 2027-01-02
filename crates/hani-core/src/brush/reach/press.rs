// SPDX-License-Identifier: AGPL-3.0-only

//! A press of the whole-body Smooth: about what a pass of the Smooth brush
//! does under its middle, everywhere at once.
//!
//! # What a press is
//!
//! Decided on 2026-11-30, of the maintainer's "a button you can click to
//! apply smoothing to the current object at some strength, repeatedly": one
//! press at strength `s` does to the whole body about what one pass of the
//! Smooth brush as it opens ([`PRESS_BRUSH`], 3 mm) at `s` does under its
//! middle. It was one stamp of a brush of 16 voxels, and on the opening ball
//! four presses at 0.5 only softened the tips of horns that three passes of
//! the brush made knobs.
//!
//! A pass lays seven stamps over a point under its middle, a quarter of the
//! radius apart, whose weights in the brush's falloff add up to four (1,
//! 0.84, 0.5 and 0.16 each side; arithmetic), each against a smoothed copy
//! that serves several stamps, and each moving the surface a voxel at most.
//! A press is [`PRESS_SWEEPS`] writes against one copy, each at the
//! strength that four times over comes to the seven stamps'
//! ([`press_gain`]) and each moving the surface a voxel at most: as far and
//! as much. Measured beside the brush (`examples/smooth_reach.rs presses`):
//! see `docs/PERFORMANCE.md`.
//!
//! # How
//!
//! In pieces of [`PIECE_BRICKS`] bricks a side. A piece's copy is made from
//! the field as it was before the press, so it is one smoothing of one field
//! and not each piece smoothing the last one's work; its first write reads
//! that field too, and its later ones the field as its own writes left it.
//! Then a voxel the writes left near nought with no crossing beside it is
//! taken to its side's half voxel (`brush/reach/tidy.rs`).
//!
//! Each write worked out a brick at a time across the cores and then
//! written, as the frame's end of `brush/reach/frame.rs` is, was tried: it
//! read every voxel of the bricks the writes reach, where a write through
//! the volume's settled lines reads only the band, and a press cost 5.9 to
//! 8.5 seconds of processor against about 2 (measured,
//! load 15 to 22). `body/smooth` of `benches/operations.rs` times a press.
//!
//! It opens a stroke on the body, carries paint onto whatever came into the
//! band (`paint/carry.rs`, as a sculpting stroke does), and closes it,
//! handing back the stroke's record as one undo entry.

use glam::IVec3;

use super::{Further, ReachScratch, Shape, coming_in, reach_voxels, smoothed, tidy};
use crate::brick::{BRICK_DIM, Brick, INSIDE, NARROW_BAND, OUTSIDE};
use crate::progress::{Progress, Steps, Stretch};
use crate::region::FieldRegion;
use crate::volume::{BrickPreview, BrickVerdict, Volume};

/// The brush a press of the whole-body Smooth is a pass of, in world units:
/// the Smooth brush as it opens, 3 mm.
pub const PRESS_BRUSH: f32 = 3.0;

/// How many times a press writes the body: see the module documentation.
pub const PRESS_SWEEPS: usize = 4;

/// The weight of each of a press's [`PRESS_SWEEPS`] writes at `strength`:
/// what of the way to its target a voxel under the middle of a pass is left
/// by the pass's seven stamps, `Π (1 - s fᵢ)`, taken in equal steps.
pub fn press_gain(strength: f32) -> f32 {
    let falloff = crate::brush::FalloffCurve::Smooth;
    let left: f32 =
        (-3_i32..=3).map(|k| 1.0 - strength * falloff.weight(k.abs() as f32 / 4.0)).product();
    1.0 - left.max(0.0).powf(1.0 / PRESS_SWEEPS as f32)
}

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
    /// Smooth the whole of this body once at `strength` (`0..=1`), less
    /// what the mask protects: see `brush/reach/press.rs`.
    #[contracts::debug_requires(!self.is_recording(), "a stroke is already open on this body")]
    pub fn smooth_all_over(&mut self, strength: f32) -> SmoothedAllOver {
        self.smooth_all_over_telling(strength, Progress::default().whole())
            .expect("nobody stopped it")
    }

    /// [`Volume::smooth_all_over`], saying how far through it is in
    /// `telling` as it goes: each piece written, then each piece's voxels
    /// near nought looked at. `None` if it was stopped, and the body is then
    /// smoothed in part, with no record of it: for a copy, to be thrown away.
    #[contracts::debug_requires(!self.is_recording(), "a stroke is already open on this body")]
    pub fn smooth_all_over_telling(
        &mut self,
        strength: f32,
        telling: Stretch<'_>,
    ) -> Option<SmoothedAllOver> {
        // The one rule for how hard a stamp bites, at a pressure of 1.
        let strength = crate::brush::gain(strength, 1.0);
        if strength <= 0.0 {
            return Some(SmoothedAllOver { edit: None, pieces: 0 });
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

        let radius = PRESS_BRUSH / self.voxel_size();
        // The brush's reach, whatever the strength: the strength is how much
        // of the way each write goes.
        let sigma = reach_voxels(radius);
        let degree = coming_in(sigma);
        let gain = press_gain(strength);
        let most =
            (radius * crate::brush::STAMP_FRACTION_OF_RADIUS).min(crate::brush::MAX_STAMP_VOXELS);
        let side = PIECE_BRICKS * BRICK_DIM as i32;
        let foot = IVec3::splat(NARROW_BAND as i32 + 2);
        let box_of = |piece: IVec3| {
            let lo = piece * side;
            (lo, lo + IVec3::splat(side - 1))
        };
        let copy_of = |volume: &Volume, piece: IVec3, before: bool, scratch: &mut ReachScratch| {
            let (lo, hi) = box_of(piece);
            let anchor = lo + IVec3::splat(side / 2);
            Shape::of(&smoothed(volume, anchor, lo - foot, hi + foot, sigma, before, scratch))
        };

        // Each piece counted twice for its writes and once for its voxels
        // near nought: the writes are four times over.
        let steps = Steps::new(telling, pieces.len() * 3);

        let mut scratch = ReachScratch::default();
        let mut region = FieldRegion::new();
        let decide = |preview: &BrickPreview| {
            if preview.mask == Some(crate::mask::PROTECTED) {
                return BrickVerdict::Skip;
            }
            match preview.uniform {
                // The six-neighbour blend's claim, and the wider
                // smoothing's: see `Further::blend`.
                Some(value) if value == INSIDE || value == OUTSIDE => {
                    BrickVerdict::OnlyNearDifferentNeighbours
                }
                _ => BrickVerdict::Whole,
            }
        };
        self.begin_stroke();
        for &piece in &pieces {
            if !steps.goes_on() {
                break;
            }
            steps.step(2);
            let (lo, hi) = box_of(piece);
            let shape = (degree > 0.0).then(|| copy_of(self, piece, true, &mut scratch));
            for sweep in 0..PRESS_SWEEPS {
                // Of a piece this wide a sweep is as long as can be waited for.
                if !steps.goes_on() {
                    break;
                }
                if sweep == 0 {
                    self.snapshot_before(lo, hi, &mut region);
                } else {
                    self.snapshot(lo, hi, &mut region);
                }
                let further = shape.map(|shape| Further {
                    smoothed: shape.over(&scratch.packed, &[]),
                    degree,
                    most,
                });
                let region = &region;
                self.edit_voxels_where(
                    lo,
                    hi,
                    1,
                    true,
                    crate::Settled::ends(true, true),
                    decide,
                    |voxel, _position, value, free| {
                        if gain * free <= 0.0 {
                            return value;
                        }
                        // The Smooth stamp's own write: `Brush::stamp`'s arm.
                        match &further {
                            Some(further) => further.write(region, voxel, value, value, gain, free),
                            None => {
                                let average = region.neighbour_average(voxel);
                                value + (average - value) * gain * free
                            }
                        }
                    },
                );
            }
        }
        // What the writes left near nought with no crossing beside it, to
        // its side: a press leaves no more of it than the brush does.
        let near = |preview: &BrickPreview| {
            if preview.mask == Some(crate::mask::PROTECTED) {
                return BrickVerdict::Skip;
            }
            match preview.uniform {
                Some(value) if value.abs() >= tidy::NEAR => BrickVerdict::Skip,
                _ => BrickVerdict::Whole,
            }
        };
        for &piece in &pieces {
            if !steps.goes_on() {
                break;
            }
            steps.step(1);
            let (lo, hi) = box_of(piece);
            self.snapshot(lo, hi, &mut region);
            let region = &region;
            self.edit_voxels_where(
                lo,
                hi,
                1,
                true,
                crate::Settled::NONE,
                near,
                |voxel, _position, value, free| {
                    if value.abs() >= tidy::NEAR {
                        return value;
                    }
                    match tidy::pushed_out_at(|at| region.get(at), voxel) {
                        Some(target) => crate::brush::admit(value, target, free),
                        None => value,
                    }
                },
            );
        }
        if steps.goes_on()
            && let Some((low, high)) = self.world_bounds()
        {
            let (lo, hi) = self.voxel_bounds(low, high);
            self.carry_paint_while(lo, hi, || steps.goes_on());
        }
        let edit = self.end_stroke();
        steps.goes_on().then_some(SmoothedAllOver { edit, pieces: pieces.len() })
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;

    /// In both of its loops, and with no stroke left open on the body.
    #[test]
    fn a_stop_is_heard_between_two_pieces() {
        let ball = || {
            let mut volume = Volume::new(0.5);
            volume.seed_sphere(Vec3::ZERO, 40.0);
            volume
        };
        // A piece is up to two steps, of three for each there is.
        let piece = 2000 / (3 * ball().smooth_all_over(1.0).pieces as u32) + 1;
        for at in [1, 200, 500, 700, 900] {
            let mut volume = ball();
            let progress = Progress::that_stops_at(at);
            assert!(volume.smooth_all_over_telling(1.0, progress.whole()).is_none(), "at {at}");
            assert!(progress.thousandths() <= at + piece, "went on to {}", progress.thousandths());
            assert!(!volume.is_recording(), "a stroke is left open");
        }
    }
}
