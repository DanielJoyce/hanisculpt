// SPDX-License-Identifier: AGPL-3.0-only

//! The way a drag of Move has gone since the lock, in steps no longer than
//! what cannot fold, and where what is at a place now was at the lock.
//!
//! A step carries what is under the brush by its own length times the
//! cross-section, and the next begins where it left what was pressed. So what
//! is at `x` after step `i` was at `x - f * w(|x - c| / R) * s` before it: `c`
//! where the step began, `s` how far it went, and `f` what the mask left the
//! material. [`Course::back`] is that, from the last step to the first.
//!
//! **Most of a step is no work.** Out of the brush's reach nothing moves until
//! the brush can have come as near, and under the flat middle everything goes
//! by the same amount until the edge can have come to it. Both are counted and
//! passed over at once. What is left is the edge of the cross-section going
//! by, which for a brush of 40 voxels flat to 0.95 is two voxels wide.
//!
//! What is passed over is reckoned from the place and the step alone, and not
//! from where the way ends. So a voxel that the later steps do not reach comes
//! from the same place, to the bit, whether they have been taken yet or not:
//! `until` in what follows is that.
//!
//! Everything here is in voxels.

use glam::Vec3;

use super::super::compound::Slope;

/// How far short of an edge a count of steps stops, for the rounding of the
/// distances it was reckoned from.
const SLACK: f32 = 0.01;

/// What a box is grown by at each step it is taken back, for the rounding of
/// the places in it.
const ROUNDING: f32 = 5e-4;

/// What a step does to what is near it.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Reach {
    pub radius: f32,
    /// The longest a step is, and the most that one displaces anything.
    pub step: f32,
    pub slope: Slope,
    /// The most the cross-section falls in a voxel ([`Profile::max_slope`]).
    ///
    /// [`Profile::max_slope`]: super::super::compound::Profile::max_slope
    pub steepest: f32,
}

impl Reach {
    #[inline]
    pub fn weight(&self, distance: f32) -> f32 {
        // The line holds the rim of the dome, and any fall narrower than a
        // voxel. It is above every other.
        let line = (self.radius - distance).max(0.0) * self.steepest;
        self.slope.weight(distance / self.radius).min(line)
    }

    /// How far from the brush everything is carried whole. The straight side
    /// of a fall narrower than a voxel begins within the flat middle.
    #[inline]
    fn flat(&self) -> f32 {
        (self.slope.plateau * self.radius).min(self.radius - 1.0 / self.steepest)
    }

    /// How many steps a gap of `gap` between the brush and a place lasts, if
    /// it closes by `by` a step: this one, and those after it.
    #[inline]
    fn lasts(gap: f32, by: f32) -> usize {
        (((gap - SLACK).max(0.0) / by) as usize).saturating_add(1)
    }

    /// How many steps on end what is `off` from where the brush will be
    /// stays under the flat middle, held back by the share `held` of each. Of
    /// material that is free, all there are.
    #[inline]
    fn rides(&self, off: f32, held: f32) -> usize {
        let room = self.flat() - SLACK - off - self.step;
        match () {
            _ if room < 0.0 => 0,
            _ if held <= 0.0 => usize::MAX,
            _ => ((room / (held * self.step)) as usize).saturating_add(1),
        }
    }
}

/// The brush that is nearest to a place at a step.
struct Nearest {
    which: usize,
    /// How far out of its reach the place is: under nothing if it is within.
    gap: f32,
    /// The same of the next nearest, and for one brush no number is as far.
    next: f32,
}

/// The way of every copy of the brush since the lock.
#[derive(Debug, Default)]
pub(super) struct Course {
    /// Of each copy, where each step began, and where the last one ended.
    pub ways: Vec<Vec<Vec3>>,
    pub reach: Reach,
}

impl Course {
    /// How many steps there are. They are counted from one.
    #[inline]
    pub fn steps(&self) -> usize {
        self.ways.first().map_or(0, |way| way.len() - 1)
    }

    /// Which brush is nearest as step `step` begins, by `far`, the distance
    /// of what is asked about from a place.
    #[inline]
    fn nearest(&self, step: usize, far: impl Fn(Vec3) -> f32) -> Nearest {
        let mut found = Nearest { which: 0, gap: f32::INFINITY, next: f32::INFINITY };
        for (which, way) in self.ways.iter().enumerate() {
            let gap = far(way[step - 1]) - self.reach.radius;
            if gap < found.gap {
                found = Nearest { which, gap, next: found.gap };
            } else {
                found.next = found.next.min(gap);
            }
        }
        found
    }

    /// The last step that reached `at`, of those from `until` on.
    #[inline]
    pub fn reached(&self, at: Vec3, until: usize) -> Option<usize> {
        let mut step = self.steps();
        while step >= until.max(1) {
            let nearest = self.nearest(step, |from| at.distance(from));
            if nearest.gap < 0.0 {
                return Some(step);
            }
            step = step.saturating_sub(Reach::lasts(nearest.gap, self.reach.step));
        }
        None
    }

    /// Where what is at `at` after step `from` was at the lock, if the mask
    /// leaves it the share `free`.
    pub fn back(&self, mut at: Vec3, free: f32, from: usize) -> Vec3 {
        let mut step = from;
        #[cfg(test)]
        super::probe::add(0, 1);
        while step > 0 {
            #[cfg(test)]
            super::probe::add(1, 1);
            let nearest = self.nearest(step, |place| at.distance(place));
            if nearest.gap >= 0.0 {
                step = step.saturating_sub(Reach::lasts(nearest.gap, self.reach.step));
                continue;
            }
            if nearest.next < 0.0 {
                // Two copies at once: near a mirror plane. Both add up, and
                // together they carry no more than one does.
                let carried = self.ways.iter().map(|way| {
                    let weight = self.reach.weight(at.distance(way[step - 1]));
                    (way[step] - way[step - 1]) * weight
                });
                at -= carried.sum::<Vec3>().clamp_length_max(self.reach.step) * free;
                step -= 1;
                continue;
            }
            let way = &self.ways[nearest.which];
            let rides = self.reach.rides(at.distance(way[step]), 1.0 - free);
            if rides > 0 {
                let alone = Reach::lasts(nearest.next, 2.0 * self.reach.step);
                let to = step - rides.min(alone).min(step);
                at -= (way[step] - way[to]) * free;
                step = to;
            } else {
                let weight = self.reach.weight(nearest.gap + self.reach.radius);
                at -= (way[step] - way[step - 1]) * (weight * free);
                step -= 1;
            }
        }
        at
    }

    /// A box that holds everywhere the places of the box `lo..=hi` were at
    /// the lock, if the mask left each of them a share between the two of
    /// `free`. `None` when no step from `until` on reaches any.
    pub fn back_from(
        &self,
        (mut lo, mut hi): (Vec3, Vec3),
        free: (f32, f32),
        until: usize,
    ) -> Option<(Vec3, Vec3)> {
        lo -= SLACK;
        hi += SLACK;
        let mut step = self.steps();
        let mut reached = false;
        #[cfg(test)]
        super::probe::add(2, 1);
        while step > 0 {
            #[cfg(test)]
            super::probe::add(3, 1);
            if !reached && step < until {
                return None;
            }
            let nearest = self.nearest(step, |place| place.clamp(lo, hi).distance(place));
            if nearest.gap >= 0.0 {
                step = step.saturating_sub(Reach::lasts(nearest.gap, self.reach.step));
                continue;
            }
            reached = true;
            let furthest = |place: Vec3| (place - lo).abs().max((place - hi).abs()).length();
            let way = &self.ways[nearest.which];
            let rides = if nearest.next < 0.0 {
                0
            } else {
                self.reach.rides(furthest(way[step]), 1.0 - free.0)
            };
            let (mut least, mut most) = (Vec3::ZERO, Vec3::ZERO);
            if rides > 0 {
                let alone = Reach::lasts(nearest.next, 2.0 * self.reach.step);
                let to = step - rides.min(alone).min(step);
                let by = way[step] - way[to];
                (least, most) = ((by * free.0).min(by * free.1), (by * free.0).max(by * free.1));
                step = to;
            } else {
                let mut whole = 0.0;
                for way in &self.ways {
                    let place = way[step - 1];
                    let weight = self.reach.weight(place.clamp(lo, hi).distance(place));
                    if weight <= 0.0 {
                        continue;
                    }
                    whole += weight;
                    let by = way[step] - place;
                    let one = by * (weight * free.1);
                    let other = by * (self.reach.weight(furthest(place)) * free.0);
                    least += one.min(other);
                    most += one.max(other);
                }
                if whole > 1.0 {
                    // Held to what one carries, which is to say shortened.
                    (least, most) = (least.min(Vec3::ZERO), most.max(Vec3::ZERO));
                }
                step -= 1;
            }
            lo -= most + ROUNDING;
            hi -= least - ROUNDING;
        }
        reached.then_some((lo, hi))
    }
}
