// SPDX-License-Identifier: AGPL-3.0-only

//! The airbrush: paint sprayed along the view rather than laid by a
//! stamp. Stage 3 of `docs/PAINT-RACK.md`, section 5.
//!
//! One [`Puff`] is one moment of spraying. The application asks for one every
//! frame the button is held, with how much paint that frame's time and
//! the pen's pressure let through, so paint builds where the nozzle
//! dwells and a quick pass barely tints. A quick move is several, a line of
//! them, laid in one pass.
//!
//! A voxel takes `amount * spot * facing * free` of the pigment, where:
//!
//! - `spot` is a Gaussian on the voxel's distance from the spray's axis,
//!   the line from the nozzle through the point aimed at, with a standard
//!   deviation of half the spot's radius; and, with overspray on, a faint
//!   wide halo added, a twentieth as strong with twice the reach;
//! - `facing` is how squarely the surface there faces the nozzle: the dot
//!   of its normal with the way back along the spray, nothing for a
//!   surface turned away;
//! - `free` is what the mask leaves free, so a stencil is the mask.
//!
//! Only voxels within a spot's radius of the point aimed at, along the
//! axis, are reached: the surface the spray meets, and not a surface
//! further back along the same line that a real spray could not reach
//! through it. Paint is laid as the colour brush lays it,
//! [`crate::paint::stroke::laid`], so an Erase sprays too.
//!
//! Under a symmetry the spray is several, the one aimed and its twins, laid
//! together (issue 448). A twin asks what the spray itself asks, at the voxel
//! that is the mirror image (`paint/mirror.rs`), so that the two sides take
//! the same paint: to the bit under the mirror planes of a body not turned,
//! where a voxel's image is a voxel. Where more than one reaches a voxel it takes
//! what the strongest gives it, and not all of them: a spray held on the
//! plane is one spray, and lays what it lays with no mirror.

use glam::{IVec3, Vec3};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use super::field::{PaintField, bricks_between};
use super::mirror::Asks;
use super::stroke::{Pigment, laid};
use crate::brick::{BRICK_VOXELS, Brick, BrickCoord, brick_index};
use crate::brush::{BrushDirection, Stamp, Symmetry};
use crate::mask::free;
use crate::surface::gradient;
use crate::volume::Volume;
use crate::volume::plan::Visit;

/// What is in the airbrush.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spray {
    pub pigment: Pigment,
    /// The spot's radius on the surface, world units: where the spray is
    /// about an eighth as strong as at its middle.
    pub radius: f32,
    /// A faint wide halo round the spot.
    pub overspray: bool,
}

/// One moment of spraying.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Puff {
    /// A point on the surface.
    pub at: Vec3,
    /// From the nozzle toward the surface.
    pub direction: Vec3,
    /// How many times [`Spray::radius`] its spot is: a spray is wider on
    /// what is further away.
    pub spread: f32,
    /// How many coats' worth of paint leaves for the middle of the spot,
    /// before the pigment's own opacity. What is laid of it is
    /// `1 - exp(-amount)` of a coat, so that it is the same however it is
    /// cut up into frames.
    pub amount: f32,
}

impl Spray {
    /// How far from the axis the spray reaches at all.
    fn reach(&self) -> f32 {
        if self.overspray { self.radius * 2.0 } else { self.radius * 1.25 }
    }

    /// How strong the spray is at `off` from its axis, 0..=1.
    pub fn spot(&self, off: f32) -> f32 {
        let sigma = self.radius * 0.5;
        let core = (-(off * off) / (2.0 * sigma * sigma)).exp();
        if !self.overspray {
            return core;
        }
        let wide = self.radius;
        (core + 0.05 * (-(off * off) / (2.0 * wide * wide)).exp()).min(1.0)
    }
}

/// A puff, or a twin of it: what it asks, and the voxels it can reach.
struct Reaching {
    asks: Asks,
    /// Which puff it is, or is a twin of; its spray, as wide as it is, and
    /// its amount.
    puff: usize,
    spray: Spray,
    amount: f32,
    /// The point aimed at and the way back up the spray, as it asks.
    at: Vec3,
    back: Vec3,
    lo: IVec3,
    hi: IVec3,
}

impl Reaching {
    #[inline]
    fn holds(&self, voxel: IVec3) -> bool {
        voxel.cmpge(self.lo).all() && voxel.cmple(self.hi).all()
    }

    /// How far from its axis the voxel is, squared, where it reaches so far
    /// and the voxel is no further than a spot's radius along it.
    #[inline]
    fn off_squared(&self, voxel: IVec3, voxel_size: f32) -> Option<f32> {
        let position = self.asks.position(voxel, voxel.as_vec3() * voxel_size, voxel_size);
        let offset = position - self.at;
        let along = offset.dot(self.back);
        let reach = self.spray.reach();
        (along.abs() <= self.spray.radius)
            .then(|| (offset - self.back * along).length_squared())
            .filter(|off| *off <= reach * reach)
    }

    /// How squarely the surface faces the nozzle, by the field's slope.
    #[inline]
    fn facing(&self, slope: Vec3) -> f32 {
        self.asks.slope(slope).normalize_or_zero().dot(self.back).max(0.0)
    }
}

impl Volume {
    /// Lay `puffs` of `spray`, and as much at each one's twins under
    /// `symmetry` about `centre`: a voxel takes of a puff what the strongest
    /// of it and its twins gives, and of several puffs the sum.
    /// Returns how many voxels took paint.
    ///
    /// The puffs of a line overlap, and in one pass a voxel is walked to,
    /// asked its slope and written once for all of them.
    pub fn spray(
        &mut self,
        puffs: &[Puff],
        spray: &Spray,
        symmetry: Symmetry,
        centre: Vec3,
    ) -> usize {
        let voxel_size = self.voxel_size();
        let box_of = |at: Vec3, reach: f32| {
            (
                ((at - Vec3::splat(reach)) / voxel_size).floor().as_ivec3(),
                ((at + Vec3::splat(reach)) / voxel_size).ceil().as_ivec3(),
            )
        };
        let copies = symmetry.twins(centre);
        // In the order of the puffs, which the walk below sums by.
        let mut twins: Vec<Reaching> = Vec::new();
        for (index, puff) in puffs.iter().enumerate() {
            let direction = puff.direction.normalize_or_zero();
            let spray = Spray { radius: spray.radius * puff.spread, ..*spray };
            if direction == Vec3::ZERO || puff.amount <= 0.0 || spray.radius <= 0.0 {
                continue;
            }
            // A stamp that looks back up the spray, for its twins.
            let stamp = Stamp::new(puff.at, -direction, BrushDirection::Add);
            twins.extend(copies.stamps(&stamp).map(|twin| {
                let asks = Asks::of(&stamp, &twin, voxel_size);
                let (at, back) = (asks.stamp.centre, asks.stamp.normal);
                let (lo, hi) = asks.covers(box_of(at, spray.reach()));
                Reaching { asks, puff: index, spray, amount: puff.amount, at, back, lo, hi }
            }));
        }
        let mut near: FxHashMap<BrickCoord, Vec<&Reaching>> = FxHashMap::default();
        for twin in &twins {
            let (first, last) = (BrickCoord::containing(twin.lo), BrickCoord::containing(twin.hi));
            for coord in bricks_between(first.0, last.0) {
                near.entry(coord).or_default().push(twin);
            }
        }

        // What each voxel the spray reaches takes, worked out first, a
        // brick at a time and the bricks across every core: the facing
        // reads the field, which the edit below holds. A brick that is
        // empty space, or solid or empty throughout, holds no paint and is
        // passed over whole; the first version asked every voxel of the box,
        // 35 ms a frame for a 10 mm spot, measured by `what_painting_costs`.
        let mut visits: Vec<Visit<(Vec<f32>, usize)>> = near
            .into_par_iter()
            .filter_map(|(coord, near)| {
                let alone = near.len() == 1;
                let values = match self.brick(coord)? {
                    Brick::Uniform(value) if !PaintField::paintable(*value) => return None,
                    brick => brick,
                };
                let origin = coord.origin();
                let (lo, hi) = near
                    .iter()
                    .fold((near[0].lo, near[0].hi), |(lo, hi), at| (lo.min(at.lo), hi.max(at.hi)));
                let (from, to) = (lo.max(origin), hi.min(coord.max_voxel()));
                let mut take = vec![0.0_f32; BRICK_VOXELS];
                let mut any = false;
                for z in from.z..=to.z {
                    for y in from.y..=to.y {
                        for x in from.x..=to.x {
                            let voxel = IVec3::new(x, y, z);
                            let local = voxel - origin;
                            let index =
                                brick_index(local.x as usize, local.y as usize, local.z as usize);
                            let distance = match values {
                                Brick::Uniform(value) => *value,
                                Brick::Dense(data) => data[index],
                            };
                            if !PaintField::paintable(distance) {
                                continue;
                            }
                            // Of the stored field, six voxels, where the
                            // trilinear gradient blends forty-eight. Asked
                            // once, and only of a voxel a spray reaches.
                            let mut slope = None;
                            let mut amount = 0.0_f32;
                            // The puff being asked, and its strongest yet.
                            let (mut puff, mut strongest) = (0, 0.0_f32);
                            for twin in &near {
                                // Alone, its box is the one walked.
                                if !alone && !twin.holds(voxel) {
                                    continue;
                                }
                                if let Some(off) = twin.off_squared(voxel, voxel_size) {
                                    let slope = *slope.get_or_insert_with(|| {
                                        gradient(|at| self.sample_voxel(at), voxel)
                                    });
                                    let spot = twin.spray.spot(off.sqrt());
                                    let takes = twin.amount * spot * twin.facing(slope);
                                    if twin.puff != puff {
                                        amount += strongest;
                                        (puff, strongest) = (twin.puff, 0.0);
                                    }
                                    strongest = strongest.max(takes.min(1.0));
                                }
                            }
                            amount += strongest;
                            if amount > 1e-4 {
                                take[index] = amount;
                                any = true;
                            }
                        }
                    }
                }
                any.then_some(Visit { coord, lo: from, hi: to, state: (take, 0) })
            })
            .collect();
        if visits.is_empty() {
            return 0;
        }
        // The opacity is in the share below, with the rest of what thins it.
        let opacity = spray.pigment.opacity.clamp(0.0, 1.0);
        let pigment = Pigment { opacity: 1.0, ..spray.pigment };
        let holds = self.layers().active_holds();
        // Laid a brick at a time across every core, as the stroke lays it
        // (`Volume::edit_paint_bricks`): each brick's amounts, and a
        // count of what it laid on.
        self.edit_paint_bricks(&mut visits, |state, _, index, _, held, _, protection| {
            let amount = state.0[index];
            if amount <= 0.0 {
                return held;
            }
            let free = free(protection);
            // Paint sprayed in two parts is as much as in one: what a coat
            // lets through is multiplied, so a slow frame lays what the quick
            // ones it stands for do (issue 509).
            let amount = 1.0 - (-amount * free * opacity).exp();
            if amount <= 0.0 {
                return held;
            }
            let after = laid(held, pigment, holds, amount);
            if after != held {
                state.1 += 1;
            }
            after
        });
        visits.iter().map(|visit| visit.state.1).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mask::PROTECTED;
    use crate::paint::field::BARE;
    use crate::paint::stroke::Mode;
    use proptest::prelude::*;

    const RED: Pigment =
        Pigment { colour: [220, 20, 20], opacity: 1.0, mode: Mode::Paint, ..Pigment::PLAIN };

    fn ball() -> Volume {
        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::ZERO, 10.0);
        volume
    }

    /// The voxel of the surface on the +x side, at the middle of a spray
    /// from +x.
    fn middle() -> IVec3 {
        IVec3::new(20, 0, 0)
    }

    fn spray(radius: f32) -> Spray {
        Spray { pigment: RED, radius, overspray: false }
    }

    /// Sprayed at the middle of the +x side, from +x, with no mirror.
    fn sprayed(volume: &mut Volume, spray: &Spray, amount: f32) {
        let at = Vec3::new(10.0, 0.0, 0.0);
        let puff = Puff { at, direction: -Vec3::X, spread: 1.0, amount };
        volume.spray(&[puff], spray, Symmetry::OFF, Vec3::ZERO);
    }

    /// A light spray of gloss held over a whole matte coat turns it gloss,
    /// satin at no time, once as much is laid as covers it, and that at one
    /// amount of paint whatever the frame rate. It stayed matte for ever
    /// (issue 509).
    #[test]
    fn a_light_spray_of_a_finish_takes_over_another_at_any_frame_rate() {
        use crate::paint::Finish;
        use crate::paint::layers::Blend;
        let varnish = |finish| Pigment { finish, ..Pigment::PLAIN };
        let turned = |a_frame: f32| {
            let mut volume = ball();
            volume.add_layer("Varnish", Blend::Varnish).expect("room");
            volume.coat(varnish(Finish::Matte));
            let gloss = Spray { pigment: varnish(Finish::Gloss), ..spray(3.0) };
            for frame in 1..=(8.0 / a_frame) as i32 {
                sprayed(&mut volume, &gloss, a_frame);
                match Finish::held(volume.paint().at(middle())) {
                    Some(Finish::Matte) => {}
                    Some(Finish::Gloss) => return frame as f32 * a_frame,
                    other => panic!("{other:?} between a matte and a gloss"),
                }
            }
            panic!("still matte at {a_frame} of a coat a frame");
        };
        let slow = turned(0.1);
        for a_frame in [0.05, 0.02, 0.005] {
            let quick = turned(a_frame);
            assert!((slow - quick).abs() <= 0.1, "{quick} of a coat at {a_frame}, {slow} at 0.1");
        }
    }

    /// A light spray of varnish on a bare surface lays as much at any frame
    /// rate: a frame of less than half a 255th laid nothing (issue 509).
    #[test]
    fn a_light_spray_of_a_first_finish_builds_up_at_any_frame_rate() {
        use crate::paint::Finish;
        use crate::paint::layers::Blend;
        let laid = |frames: i32| {
            let mut volume = ball();
            volume.add_layer("Varnish", Blend::Varnish).expect("room");
            let gloss = Pigment { finish: Finish::Gloss, ..Pigment::PLAIN };
            let gloss = Spray { pigment: gloss, ..spray(3.0) };
            for _ in 0..frames {
                sprayed(&mut volume, &gloss, 0.4 / frames as f32);
            }
            volume.paint().at(middle())[3]
        };
        let slow = laid(10);
        assert!(slow > 40, "{slow}");
        for frames in [60, 480] {
            let quick = laid(frames);
            assert!(quick.abs_diff(slow) <= 2, "{quick} in {frames} frames and {slow} in 10");
        }
    }

    /// Held still, a spot gets darker the longer it is held, and a quick
    /// pass barely tints.
    #[test]
    fn paint_builds_where_the_nozzle_dwells() {
        let mut quick = ball();
        sprayed(&mut quick, &spray(3.0), 0.05);
        let mut held = ball();
        for _ in 0..40 {
            sprayed(&mut held, &spray(3.0), 0.05);
        }
        let (a, b) = (quick.paint().at(middle()), held.paint().at(middle()));
        assert!(a[3] > 0 && a[3] < 40, "a quick pass laid {a:?}");
        assert!(b[3] > 200, "forty frames held laid only {b:?}");
    }

    /// Nothing lands on the far side of the ball, which faces away and is
    /// behind the surface the spray meets.
    #[test]
    fn the_far_side_takes_nothing() {
        let mut volume = ball();
        for _ in 0..20 {
            sprayed(&mut volume, &spray(4.0), 0.2);
        }
        assert_eq!(volume.paint().at(-middle()), BARE);
        assert_ne!(volume.paint().at(middle()), BARE);
    }

    /// The mask holds the spray off, as it holds a brush.
    #[test]
    fn the_mask_is_a_stencil() {
        let mut volume = ball();
        let (lo, hi) = (IVec3::splat(-30), IVec3::splat(30));
        volume.edit_mask(lo, hi, |_, at, _| if at.y > 0.0 { PROTECTED } else { 0 });
        for _ in 0..20 {
            sprayed(&mut volume, &spray(4.0), 0.2);
        }
        assert_eq!(volume.paint().at(IVec3::new(19, 4, 0)), BARE, "paint under the stencil");
        assert_ne!(volume.paint().at(IVec3::new(19, -4, 0)), BARE);
    }

    /// Overspray reaches further than the spot without it.
    #[test]
    fn overspray_reaches_further() {
        let far = IVec3::new(18, 9, 0);
        let mut clean = ball();
        let mut misty = ball();
        for _ in 0..30 {
            sprayed(&mut clean, &spray(3.0), 0.3);
            sprayed(&mut misty, &Spray { overspray: true, ..spray(3.0) }, 0.3);
        }
        assert_eq!(clean.paint().at(far), BARE);
        assert_ne!(misty.paint().at(far), BARE);
    }

    proptest! {
        /// The spot is strongest at its middle and never stronger further
        /// out, with or without overspray.
        #[test]
        fn the_spot_falls_away_from_its_middle(
            radius in crate::testing::float_in(0.2..20.0),
            a in 0.0f32..1.0,
            b in 0.0f32..1.0,
            overspray in proptest::bool::ANY,
        ) {
            let spray = Spray { pigment: RED, radius, overspray };
            let (near, far) = (a.min(b) * radius * 2.0, a.max(b) * radius * 2.0);
            prop_assert!(spray.spot(near) >= spray.spot(far));
            prop_assert!(spray.spot(0.0) <= 1.0 && spray.spot(far) >= 0.0);
        }
    }
}
