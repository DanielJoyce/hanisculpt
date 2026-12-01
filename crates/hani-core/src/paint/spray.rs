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

use super::field::{PaintField, PaintVisit, bricks_between};
use super::stroke::{Pigment, laid};
use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, brick_index};
use crate::mask::PROTECTED;
use crate::volume::Volume;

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

/// The least a voxel takes: a spray that would lay less on a voxel lays
/// nothing there.
const LEAST: f32 = 1e-4;

impl Spray {
    /// How far from the axis the spray reaches at all.
    fn reach(&self) -> f32 {
        if self.overspray { self.radius * 2.0 } else { self.radius * 1.25 }
    }

    /// How far from the axis `amount` of this spray can lay anything: no
    /// further than [`Spray::reach`], and no further than where the spot
    /// falls to half the least a voxel takes ([`LEAST`]), as `amount` times
    /// the spot is all a voxel can be given before its facing, which is at
    /// most one.
    ///
    /// Worked out in `f64` and with a half to spare, so that no rounding of
    /// the `f32` arithmetic a voxel is asked by (the distance, the spot's
    /// two exponentials, the products) can carry a voxel past it over the
    /// least: a relative error of a few millionths against a factor of two.
    /// The spot is never stronger further out (a property test holds it to
    /// that), so a voxel past this is given less than [`LEAST`] and takes
    /// nothing, as it took nothing when it was asked.
    fn reach_for(&self, amount: f32) -> f32 {
        let reach = self.reach();
        let wanted = f64::from(LEAST) * 0.5 / f64::from(amount);
        let radius = f64::from(self.radius);
        let spot = |off: f64| {
            let sigma = radius * 0.5;
            let core = (-(off * off) / (2.0 * sigma * sigma)).exp();
            if !self.overspray {
                return core;
            }
            (core + 0.05 * (-(off * off) / (2.0 * radius * radius)).exp()).min(1.0)
        };
        if spot(f64::from(reach)) > wanted {
            return reach;
        }
        // Where the spot falls to what is wanted, from above: `high` is
        // always where it has.
        let (mut low, mut high) = (0.0, f64::from(reach));
        for _ in 0..48 {
            let middle = 0.5 * (low + high);
            if spot(middle) > wanted {
                low = middle;
            } else {
                high = middle;
            }
        }
        (high as f32).min(reach)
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

/// What one brick of a spray takes: the amount at each voxel, and the box
/// of those that take any.
struct Taken {
    coord: BrickCoord,
    low: IVec3,
    high: IVec3,
    take: Vec<f32>,
}

impl Volume {
    /// Spray `amount` of `spray` at `at`, a point on the surface, along
    /// `direction`, from the nozzle toward the surface. `amount` is the
    /// share of a full coat the middle of the spot takes, before the
    /// pigment's own opacity. Returns how many voxels took paint.
    pub fn spray(&mut self, at: Vec3, direction: Vec3, spray: &Spray, amount: f32) -> usize {
        let direction = direction.normalize_or_zero();
        if direction == Vec3::ZERO || amount <= 0.0 || spray.radius <= 0.0 {
            return 0;
        }
        let voxel_size = self.voxel_size();
        // Only as far off the axis as this much paint can lay anything: a
        // frame's spray is a sixtieth of a coat at the middle, and the
        // overspray's halo is a twentieth of that, so most of the reach of
        // a light spray took nothing. Issue 240.
        let reach = spray.reach_for(amount);
        let lo = ((at - Vec3::splat(reach)) / voxel_size).floor().as_ivec3();
        let hi = ((at + Vec3::splat(reach)) / voxel_size).ceil().as_ivec3();

        // What each voxel the spray reaches takes, worked out first, a
        // brick at a time and the bricks across every core: the facing
        // reads the field, which the edit below holds. A brick that is
        // empty space, or solid or empty throughout, holds no paint and is
        // passed over whole; the first version asked every voxel of the box,
        // 35 ms a frame for a 10 mm spot, measured by `what_painting_costs`.
        let reach_squared = reach * reach;
        // A brick none of whose voxels can be within the spray's reach of
        // its axis, or within a radius of the point aimed at along it, is
        // passed over too: the box round the spot is a cube, and the spray
        // reaches a slab of it a spot's diameter deep and a disc of that
        // across. Half the brick's diagonal and a voxel more, so that no
        // rounding of a voxel's own test reaches past it.
        let half_brick = BRICK_DIM as f32 * 0.5 * voxel_size;
        let slack = half_brick * 3.0_f32.sqrt() + voxel_size;
        let may_reach = |coord: BrickCoord| {
            let middle =
                (coord.origin().as_vec3() + Vec3::splat(BRICK_DIM as f32 * 0.5)) * voxel_size - at;
            let along = middle.dot(direction);
            along.abs() <= spray.radius + slack
                && (middle - direction * along).length() <= reach + slack
        };
        let coords: Vec<BrickCoord> =
            bricks_between(BrickCoord::containing(lo).0, BrickCoord::containing(hi).0)
                .filter(|coord| may_reach(*coord))
                .collect();
        let takes: Vec<Taken> = coords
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
                // Made when the first voxel takes: most bricks of the box
                // have none that does, and this is 128 KB.
                let mut take: Option<Vec<f32>> = None;
                let (mut low, mut high) = (to, from);
                // A voxel's value in this brick, or the volume's past its
                // faces: what `sample_voxel` reads, without the map.
                let value_at = |local: IVec3| match values {
                    Brick::Uniform(value) => *value,
                    Brick::Dense(data) => {
                        data[brick_index(local.x as usize, local.y as usize, local.z as usize)]
                    }
                };
                let last = BRICK_DIM as i32 - 1;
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
                            // What the voxel is given before its facing, in
                            // the order it was always multiplied in. A facing
                            // is at most one and a few millionths, so a voxel
                            // given less than this cannot take anything
                            // whichever way it faces, and its normal is not
                            // worked out.
                            let given = amount * spray.spot(off_squared.sqrt());
                            if given <= LEAST * 0.99 {
                                continue;
                            }
                            // The normal by central differences of the stored
                            // field: six lookups, where the trilinear gradient
                            // is forty-eight. In the brick itself where the
                            // neighbour is in it, the same value the map gives.
                            let inner = local.cmpgt(IVec3::ZERO).all()
                                && local.cmplt(IVec3::splat(last)).all();
                            let sample = |step: IVec3| {
                                if inner {
                                    value_at(local + step)
                                } else {
                                    self.sample_voxel(voxel + step)
                                }
                            };
                            let normal = Vec3::new(
                                sample(IVec3::X) - sample(-IVec3::X),
                                sample(IVec3::Y) - sample(-IVec3::Y),
                                sample(IVec3::Z) - sample(-IVec3::Z),
                            )
                            .normalize_or_zero();
                            let facing = (-normal.dot(direction)).max(0.0);
                            let amount = given * facing;
                            if amount > LEAST {
                                let take = take.get_or_insert_with(|| vec![0.0_f32; BRICK_VOXELS]);
                                take[index] = amount.min(1.0);
                                low = low.min(voxel);
                                high = high.max(voxel);
                            }
                        }
                    }
                }
                take.map(|take| Taken { coord, low, high, take })
            })
            .collect();
        if takes.is_empty() {
            return 0;
        }
        let pigment = spray.pigment;
        // Laid a brick at a time across every core, as the stroke lays it
        // (`Volume::edit_paint_across_cores`): each brick's amounts, and a
        // count of what it laid on. Over the box of the voxels that take
        // and no more: the others are given nothing and left as they are,
        // and a box that reaches a face of the brick has the brick across
        // it remeshed.
        let mut visits: Vec<PaintVisit<(Vec<f32>, usize)>> = takes
            .into_iter()
            .map(|Taken { coord, low, high, take }| PaintVisit {
                coord,
                lo: low,
                hi: high,
                state: (take, 0),
            })
            .collect();
        self.edit_paint_across_cores(&mut visits, |state, _, index, _, held, _, protection| {
            let amount = state.0[index];
            if amount <= 0.0 {
                return held;
            }
            let free = 1.0 - f32::from(protection) / f32::from(PROTECTED);
            let amount = amount * free;
            if amount <= 0.0 {
                return held;
            }
            let after = laid(held, pigment, amount);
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
    use crate::paint::field::BARE;
    use crate::paint::stroke::Mode;
    use proptest::prelude::*;

    const RED: Pigment = Pigment { colour: [220, 20, 20], opacity: 1.0, mode: Mode::Paint };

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

    /// Held still, a spot gets darker the longer it is held, and a quick
    /// pass barely tints.
    #[test]
    fn paint_builds_where_the_nozzle_dwells() {
        let mut quick = ball();
        quick.spray(Vec3::new(10.0, 0.0, 0.0), -Vec3::X, &spray(3.0), 0.05);
        let mut held = ball();
        for _ in 0..30 {
            held.spray(Vec3::new(10.0, 0.0, 0.0), -Vec3::X, &spray(3.0), 0.05);
        }
        let (a, b) = (quick.paint().at(middle()), held.paint().at(middle()));
        assert!(a[3] > 0 && a[3] < 40, "a quick pass laid {a:?}");
        assert!(b[3] > 200, "thirty frames held laid only {b:?}");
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

    /// The spray as it was before issue 240, kept to hold the spray to:
    /// every brick of the box round the reach visited, the whole brick's
    /// part of the box laid over, the normal read through the map.
    fn spray_as_it_was(
        volume: &mut Volume,
        at: Vec3,
        direction: Vec3,
        spray: &Spray,
        amount: f32,
    ) -> usize {
        let direction = direction.normalize_or_zero();
        if direction == Vec3::ZERO || amount <= 0.0 || spray.radius <= 0.0 {
            return 0;
        }
        let voxel_size = volume.voxel_size();
        let reach = spray.reach();
        let lo = ((at - Vec3::splat(reach)) / voxel_size).floor().as_ivec3();
        let hi = ((at + Vec3::splat(reach)) / voxel_size).ceil().as_ivec3();
        let reach_squared = reach * reach;
        let coords: Vec<BrickCoord> =
            bricks_between(BrickCoord::containing(lo).0, BrickCoord::containing(hi).0).collect();
        let takes: Vec<(BrickCoord, Vec<f32>)> = coords
            .into_iter()
            .filter_map(|coord| {
                let values = match volume.brick(coord)? {
                    Brick::Uniform(value) if !PaintField::paintable(*value) => return None,
                    brick => brick,
                };
                let origin = coord.origin();
                let (from, to) = (lo.max(origin), hi.min(coord.max_voxel()));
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
                            let sample = |step: IVec3| volume.sample_voxel(voxel + step);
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
        let pigment = spray.pigment;
        let mut visits: Vec<PaintVisit<(Vec<f32>, usize)>> = takes
            .into_iter()
            .map(|(coord, take)| {
                let origin = coord.origin();
                PaintVisit {
                    coord,
                    lo: lo.max(origin),
                    hi: hi.min(coord.max_voxel()),
                    state: (take, 0),
                }
            })
            .collect();
        volume.edit_paint_across_cores(&mut visits, |state, _, index, _, held, _, protection| {
            let amount = state.0[index];
            if amount <= 0.0 {
                return held;
            }
            let free = 1.0 - f32::from(protection) / f32::from(PROTECTED);
            let amount = amount * free;
            if amount <= 0.0 {
                return held;
            }
            let after = laid(held, pigment, amount);
            if after != held {
                state.1 += 1;
            }
            after
        });
        visits.iter().map(|visit| visit.state.1).sum()
    }

    /// Every voxel's paint, brick by brick in order: what two volumes are
    /// compared by.
    fn all_paint(volume: &Volume) -> Vec<(IVec3, crate::paint::field::Rgba)> {
        let mut coords: Vec<BrickCoord> = volume.brick_coords().collect();
        coords.sort_unstable_by_key(|coord| (coord.0.z, coord.0.y, coord.0.x));
        coords
            .into_iter()
            .flat_map(|coord| {
                let origin = coord.origin();
                (0..BRICK_VOXELS as i32).map(move |index| {
                    origin + IVec3::new(index % 32, index / 32 % 32, index / 1024)
                })
            })
            .map(|voxel| (voxel, volume.paint().at(voxel)))
            .filter(|(_, rgba)| *rgba != BARE)
            .collect()
    }

    /// A lumpy body to spray: a ball with a ridge round it and a dent in
    /// it, so that the normal is not the ball's anywhere, at a voxel size
    /// that is not a power of two, half of it under a mask that thins.
    fn lumpy() -> Volume {
        let voxel = 0.37;
        let mut volume = Volume::new(voxel);
        let reach = Vec3::splat(14.0);
        volume.edit_box(-reach, reach, move |p, _| {
            let ball = p.length() - 10.0;
            let ridge = Vec3::new(p.x, p.y * 4.0, p.z).length() - 10.8;
            let dent = (p - Vec3::new(6.0, 6.0, 6.0)).length() - 3.0;
            (ball.min(ridge * 0.25).max(-dent) / voxel)
                .clamp(crate::brick::INSIDE, crate::brick::OUTSIDE)
        });
        let (lo, hi) = (IVec3::splat(-40), IVec3::splat(40));
        volume.edit_mask(lo, hi, |_, at, _| if at.z > 2.0 { PROTECTED / 3 } else { 0 });
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// The spray is what it was, to the bit: the same paint on every voxel,
    /// the same count of voxels laid on, the same undo record, for sprays
    /// of every size, strength and way, light enough that their reach is
    /// cut short and heavy enough that it is not, over paint already laid.
    /// What changed is which bricks it looks at and which it hands to the
    /// remesh (`docs/PERFORMANCE.md`, issue 240).
    #[test]
    fn the_spray_is_what_it_was() {
        let mut random = crate::testing::Noise::seeded(240);
        let mut unit = || random.next() as f32 / u64::MAX as f32;
        let mut now = lumpy();
        let mut was = lumpy();
        now.begin_stroke();
        was.begin_stroke();
        let mut laid_any = 0;
        for spray_index in 0..120 {
            let towards = Vec3::new(unit() * 2.0 - 1.0, unit() * 2.0 - 1.0, unit() * 2.0 - 1.0)
                .normalize_or(Vec3::X);
            let at = towards * (9.5 + unit() * 1.5);
            let direction = (-towards + Vec3::new(unit() - 0.5, unit() - 0.5, unit() - 0.5) * 0.8)
                .normalize_or(-towards);
            let spray = Spray {
                pigment: Pigment {
                    colour: [(unit() * 255.0) as u8, (unit() * 255.0) as u8, 40],
                    opacity: 0.2 + unit() * 0.8,
                    mode: if spray_index % 7 == 6 { Mode::Erase } else { Mode::Paint },
                },
                radius: 0.3 + unit() * 6.0,
                overspray: spray_index % 3 != 0,
            };
            // From a thousandth of a coat to more than one.
            let amount = 10.0_f32.powf(unit() * 3.3 - 3.0);
            let laid_now = now.spray(at, direction, &spray, amount);
            let laid_was = spray_as_it_was(&mut was, at, direction, &spray, amount);
            assert_eq!(laid_now, laid_was, "spray {spray_index} laid on a different count");
            laid_any += laid_now;
        }
        assert!(laid_any > 10_000, "the sprays laid on only {laid_any} voxels");
        assert_eq!(all_paint(&now), all_paint(&was), "the paint differs");
        let (now, was) = (now.end_stroke().expect("a change"), was.end_stroke().expect("a change"));
        assert_eq!((now.len(), now.bytes()), (was.len(), was.bytes()), "the undo differs");
    }

    proptest! {
        /// However light the spray, a voxel past the reach it is cut to
        /// would have been given less than the least a voxel takes.
        #[test]
        fn past_the_reach_for_an_amount_nothing_takes(
            radius in 0.05f32..20.0,
            amount in 1e-6f32..4.0,
            overspray in proptest::bool::ANY,
            past in 0.0f32..1.0,
        ) {
            let spray = Spray { pigment: RED, radius, overspray };
            let cut = spray.reach_for(amount);
            prop_assert!(cut <= spray.reach());
            // Cut short at all: a voxel past the whole reach is not asked.
            if cut < spray.reach() {
                let off = cut + (spray.reach() - cut) * past;
                prop_assert!(amount * spray.spot(off) <= LEAST, "{} at {off}", amount * spray.spot(off));
            }
        }

        /// The spot is strongest at its middle and never stronger further
        /// out, with or without overspray.
        #[test]
        fn the_spot_falls_away_from_its_middle(
            radius in 0.2f32..20.0,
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
