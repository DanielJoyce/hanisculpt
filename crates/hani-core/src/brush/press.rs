// SPDX-License-Identifier: AGPL-3.0-only

//! A press of the whole-body Smooth: about what a pass of the Smooth brush
//! does under its middle, everywhere at once.
//!
//! Decided on 2026-11-30, of the maintainer's "a button you can click to
//! apply smoothing to the current object at some strength, repeatedly". A
//! press at strength `s` is one blur of the body, as wide as the Smooth brush
//! makes it as it opens ([`PRESS_BRUSH`], 3 mm), and one write, as much of the
//! way to it as the seven stamps a pass lays over one point go ([`share`]).
//! The brush blurs again at each of those stamps and a press does not, so
//! a press past about half strength does less than the pass: press again.
//!
//! In pieces of [`PIECE_BRICKS`] bricks a side. A piece's blur is of the body
//! as it was before the press, on cells laid from the lattice, so that it is
//! one blur of one body, and two pieces agree where they meet.
//!
//! It opens a stroke on the body, carries paint onto whatever came into the
//! band (`paint/carry.rs`, as a sculpting stroke does), and closes it,
//! handing back the stroke's record as one undo entry. `body/smooth` of
//! `benches/operations.rs` times it.

use glam::IVec3;

use super::FalloffCurve;
use super::blur::{BlurScratch, Of, blurred, toward};
use crate::brick::{BRICK_DIM, Brick, INSIDE, OUTSIDE};
use crate::mask::PROTECTED;
use crate::progress::{Progress, Steps, Stretch};
use crate::volume::{BrickPreview, BrickVerdict, Settled, Volume};

/// The brush a press of the whole-body Smooth is a pass of, in world units:
/// the Smooth brush as it opens, 3 mm.
pub(super) const PRESS_BRUSH: f32 = 3.0;

/// How much of the way a press at `strength` goes: what of it a pass's seven
/// stamps, a quarter of the radius apart, leave under its middle,
/// `Π (1 - s fᵢ)`, taken from all of it.
pub(super) fn share(strength: f32) -> f32 {
    let falloff = FalloffCurve::Smooth;
    let left: f32 =
        (-3_i32..=3).map(|k| 1.0 - strength * falloff.weight(k.abs() as f32 / 4.0)).product();
    1.0 - left.max(0.0)
}

/// The side of a piece of a body smoothed at once, in bricks. Large enough
/// that the margin a piece's blur reads past it is a small part of it; small
/// enough that the blur of a piece is a few megabytes and not the body's.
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
    /// what the mask protects: see `brush/press.rs`.
    #[contracts::debug_requires(!self.is_recording(), "a stroke is already open on this body")]
    pub fn smooth_all_over(&mut self, strength: f32) -> SmoothedAllOver {
        self.smooth_all_over_telling(strength, Progress::default().whole())
            .expect("nobody stopped it")
    }

    /// [`Volume::smooth_all_over`], saying how far through it is in
    /// `telling` as it goes, a piece at a time. `None` if it was stopped, and
    /// the body is then smoothed in part, with no record of it: for a copy, to
    /// be thrown away.
    #[contracts::debug_requires(!self.is_recording(), "a stroke is already open on this body")]
    pub fn smooth_all_over_telling(
        &mut self,
        strength: f32,
        telling: Stretch<'_>,
    ) -> Option<SmoothedAllOver> {
        // The one rule for how hard a stamp bites, at a pressure of 1.
        let share = share(super::gain(strength, 1.0));
        if share <= 0.0 {
            return Some(SmoothedAllOver { edit: None, pieces: 0 });
        }
        let pieces = self.pieces_with_surface();
        let radius = PRESS_BRUSH / self.voxel_size();
        let side = PIECE_BRICKS * BRICK_DIM as i32;
        let steps = Steps::new(telling, pieces.len());
        let mut scratch = BlurScratch::default();
        self.begin_stroke();
        for &piece in &pieces {
            if !steps.goes_on() {
                break;
            }
            steps.step(1);
            let lo = piece * side;
            let hi = lo + IVec3::splat(side - 1);
            let blur = blurred(self, Of::Before, IVec3::ZERO, (lo, hi), radius, &mut scratch);
            self.edit_voxels_where(
                lo,
                hi,
                0,
                true,
                Settled::NONE,
                |preview: &BrickPreview| match preview.uniform {
                    _ if preview.mask == Some(PROTECTED) => BrickVerdict::Skip,
                    Some(end)
                        if (end == INSIDE || end == OUTSIDE)
                            && blur.past(end, preview.lo, preview.hi) =>
                    {
                        BrickVerdict::Skip
                    }
                    _ => BrickVerdict::Whole,
                },
                |voxel, _position, value, free| {
                    if free <= 0.0 { value } else { toward(value, blur.at(voxel), share * free) }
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

    /// The pieces with surface in them or beside them, in order, so that the
    /// same body smooths the same way every time. A piece of nothing but the
    /// deep inside or the far outside has nothing to smooth.
    fn pieces_with_surface(&self) -> Vec<IVec3> {
        let mut pieces = rustc_hash::FxHashSet::default();
        for coord in self.brick_coords() {
            match self.brick(coord) {
                Some(Brick::Uniform(value)) if *value == INSIDE || *value == OUTSIDE => continue,
                None => continue,
                _ => {}
            }
            let whole = IVec3::splat(PIECE_BRICKS);
            let (lo, hi) = (coord.0 - IVec3::ONE, coord.0 + IVec3::ONE);
            let (lo, hi) = (lo.div_euclid(whole), hi.div_euclid(whole));
            for z in lo.z..=hi.z {
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        pieces.insert(IVec3::new(x, y, z));
                    }
                }
            }
        }
        let mut pieces: Vec<IVec3> = pieces.into_iter().collect();
        pieces.sort_by_key(|piece| (piece.z, piece.y, piece.x));
        pieces
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;

    /// With no stroke left open on the body.
    #[test]
    fn a_stop_is_heard_between_two_pieces() {
        let ball = || {
            let mut volume = Volume::new(0.5);
            volume.seed_sphere(Vec3::ZERO, 40.0);
            volume
        };
        let piece = 1000 / ball().smooth_all_over(1.0).pieces as u32 + 1;
        for at in [1, 200, 500, 900] {
            let mut volume = ball();
            let progress = Progress::that_stops_at(at);
            assert!(volume.smooth_all_over_telling(1.0, progress.whole()).is_none(), "at {at}");
            assert!(progress.thousandths() <= at + piece, "went on to {}", progress.thousandths());
            assert!(!volume.is_recording(), "a stroke is left open");
        }
    }
}
