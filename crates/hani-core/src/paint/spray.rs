// SPDX-License-Identifier: AGPL-3.0-only

//! The airbrush: paint sprayed along the view rather than laid by a
//! stamp. Stage 3 of `docs/PAINT-RACK.md`, section 5.
//!
//! One call is one moment of spraying. The application calls it every
//! frame the button is held, with how much paint that frame's time and
//! the pen's pressure let through, so paint builds where the nozzle
//! dwells and a quick pass barely tints.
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

use glam::{IVec3, Vec3};
use rayon::prelude::*;

use super::field::{PaintField, bricks_between};
use super::stroke::{Pigment, laid};
use crate::brick::{BRICK_VOXELS, Brick, BrickCoord, brick_index};
use crate::mask::free;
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

impl Volume {
    /// Spray `amount` of `spray` at `at`, a point on the surface, along
    /// `direction`, from the nozzle toward the surface. `amount` is how many
    /// coats' worth of paint leaves for the middle of the spot, before the
    /// pigment's own opacity: what is laid of it is `1 - exp(-amount)` of a
    /// coat, so that it is the same however it is cut up into frames.
    /// Returns how many voxels took paint.
    pub fn spray(&mut self, at: Vec3, direction: Vec3, spray: &Spray, amount: f32) -> usize {
        let direction = direction.normalize_or_zero();
        if direction == Vec3::ZERO || amount <= 0.0 || spray.radius <= 0.0 {
            return 0;
        }
        let voxel_size = self.voxel_size();
        let reach = spray.reach();
        let lo = ((at - Vec3::splat(reach)) / voxel_size).floor().as_ivec3();
        let hi = ((at + Vec3::splat(reach)) / voxel_size).ceil().as_ivec3();

        // What each voxel the spray reaches takes, worked out first, a
        // brick at a time and the bricks across every core: the facing
        // reads the field, which the edit below holds. A brick that is
        // empty space, or solid or empty throughout, holds no paint and is
        // passed over whole; the first version asked every voxel of the box,
        // 35 ms a frame for a 10 mm spot, measured by `what_painting_costs`.
        let reach_squared = reach * reach;
        let coords: Vec<BrickCoord> =
            bricks_between(BrickCoord::containing(lo).0, BrickCoord::containing(hi).0).collect();
        let takes: Vec<(BrickCoord, Vec<f32>)> = coords
            .into_par_iter()
            .filter_map(|coord| {
                let values = match self.brick(coord)? {
                    Brick::Uniform(value) if !PaintField::paintable(*value) => return None,
                    brick => brick,
                };
                let origin = coord.origin();
                let from = lo.max(origin);
                let to = hi.min(coord.max_voxel());
                if from.cmpgt(to).any() {
                    return None;
                }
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
                            let offset = voxel.as_vec3() * voxel_size - at;
                            let along = offset.dot(direction);
                            if along.abs() > spray.radius {
                                continue;
                            }
                            let across = offset - direction * along;
                            let off_squared = across.length_squared();
                            if off_squared > reach_squared {
                                continue;
                            }
                            // The normal by central differences of the stored
                            // field: six voxels, where the trilinear gradient
                            // blends forty-eight.
                            let sample = |step: IVec3| self.sample_voxel(voxel + step);
                            let normal = Vec3::new(
                                sample(IVec3::X) - sample(-IVec3::X),
                                sample(IVec3::Y) - sample(-IVec3::Y),
                                sample(IVec3::Z) - sample(-IVec3::Z),
                            )
                            .normalize_or_zero();
                            let facing = (-normal.dot(direction)).max(0.0);
                            let amount = amount * spray.spot(off_squared.sqrt()) * facing;
                            if amount > 1e-4 {
                                take[index] = amount.min(1.0);
                                any = true;
                            }
                        }
                    }
                }
                any.then_some((coord, take))
            })
            .collect();
        if takes.is_empty() {
            return 0;
        }
        // The opacity is in the share below, with the rest of what thins it.
        let opacity = spray.pigment.opacity.clamp(0.0, 1.0);
        let pigment = Pigment { opacity: 1.0, ..spray.pigment };
        let holds = self.layers().active_holds();
        // Laid a brick at a time across every core, as the stroke lays it
        // (`Volume::edit_paint_bricks`): each brick's amounts, and a
        // count of what it laid on.
        let mut visits: Vec<Visit<(Vec<f32>, usize)>> = takes
            .into_iter()
            .map(|(coord, take)| {
                let origin = coord.origin();
                Visit { coord, lo: lo.max(origin), hi: hi.min(coord.max_voxel()), state: (take, 0) }
            })
            .collect();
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
                volume.spray(Vec3::new(10.0, 0.0, 0.0), -Vec3::X, &gloss, a_frame);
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
                volume.spray(Vec3::new(10.0, 0.0, 0.0), -Vec3::X, &gloss, 0.4 / frames as f32);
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
        quick.spray(Vec3::new(10.0, 0.0, 0.0), -Vec3::X, &spray(3.0), 0.05);
        let mut held = ball();
        for _ in 0..40 {
            held.spray(Vec3::new(10.0, 0.0, 0.0), -Vec3::X, &spray(3.0), 0.05);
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
            volume.spray(Vec3::new(10.0, 0.0, 0.0), -Vec3::X, &spray(4.0), 0.2);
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
            volume.spray(Vec3::new(10.0, 0.0, 0.0), -Vec3::X, &spray(4.0), 0.2);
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
            clean.spray(Vec3::new(10.0, 0.0, 0.0), -Vec3::X, &spray(3.0), 0.3);
            misty.spray(
                Vec3::new(10.0, 0.0, 0.0),
                -Vec3::X,
                &Spray { overspray: true, ..spray(3.0) },
                0.3,
            );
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
