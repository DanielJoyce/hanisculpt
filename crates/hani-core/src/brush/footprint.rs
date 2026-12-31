// SPDX-License-Identifier: AGPL-3.0-only

//! Where a stamp of a layer or of the mask reaches and how much of it each
//! voxel has, a row of voxels at a time.
//!
//! In a stroke that keeps the most any stamp gave a voxel, most of the voxels
//! in a stamp's reach are not changed by it: one stamp gives a voxel the most,
//! and the others find that out. So what such a stamp costs is working out
//! weights, and here a row of them is worked out in plain loops with nothing
//! in them that depends on what the voxel holds, which the compiler does
//! several at a time. It is the arithmetic of one voxel, in its order, so a
//! row says what its voxels one by one would, to the bit: the tests hold it to
//! that.

use glam::{IVec3, Vec3};

use super::compound::{Shape, Slope};
use crate::brick::BRICK_DIM;

/// What a stamp covers. A mask's is a ball ([`Footprint::ball`]). A layer's is
/// a cylinder about its axis, cut off by a ball, or for a stamp that carries a
/// line on, that swept along its step.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Footprint {
    pub centre: Vec3,
    /// Where the line came from, if the stamp carries one on.
    pub came_from: Option<Vec3>,
    pub normal: Vec3,
    /// How far from its foot anything can change, squared.
    pub within_squared: f32,
    pub inverse_radius: f32,
    pub slope: Slope,
    pub gain: f32,
}

/// The point of the step from `from` to `to` that is nearest `point`.
#[inline(always)]
fn nearest_on(from: Vec3, to: Vec3, point: Vec3) -> Vec3 {
    let step = to - from;
    let along = ((point - from).dot(step) / step.length_squared()).clamp(0.0, 1.0);
    from + step * along
}

impl Footprint {
    /// A stamp that fades with the distance from its middle, whichever way.
    pub fn ball(centre: Vec3, radius: f32, slope: Slope, gain: f32) -> Self {
        Footprint {
            centre,
            came_from: None,
            // Across no surface: all of the way off is across.
            normal: Vec3::ZERO,
            within_squared: radius * radius,
            inverse_radius: 1.0 / radius,
            slope,
            gain,
        }
    }

    /// How far a point is from the foot of it on the stroke's line, and across
    /// the surface from it and not from the centre: see the module
    /// documentation of `layer.rs`. The foot is the nearest point of this step
    /// of the line, or for a dab, the stamp.
    #[inline(always)]
    pub fn off(&self, position: Vec3) -> (Vec3, Vec3) {
        let foot = match self.came_from {
            Some(last) => nearest_on(last, self.centre, position),
            None => self.centre,
        };
        let from_foot = position - foot;
        (from_foot, from_foot - self.normal * from_foot.dot(self.normal))
    }

    /// How much of the stamp a point has, its strength in it, before the
    /// pattern, the tip and the mask: nought where it has none.
    #[inline(always)]
    fn weight(&self, position: Vec3) -> f32 {
        let (from_foot, across) = self.off(position);
        let distance = across.length() * self.inverse_radius;
        let shaped = self.slope.weight(distance) * self.gain;
        // Not `&&`: a row of these has no jumps in it.
        let reached =
            (from_foot.length_squared() < self.within_squared) & (distance < 1.0) & (shaped > 0.0);
        if reached { shaped } else { 0.0 }
    }

    /// [`Footprint::weight`] of a ball ([`Footprint::ball`]) for a voxel by
    /// itself, where a jump past what is out of it is quicker than weighing.
    #[inline(always)]
    pub fn weight_in_ball(&self, position: Vec3) -> f32 {
        debug_assert!(self.came_from.is_none() && self.normal == Vec3::ZERO, "no ball");
        let squared = (position - self.centre).length_squared();
        if squared >= self.within_squared {
            return 0.0;
        }
        let distance = squared.sqrt() * self.inverse_radius;
        if distance < 1.0 { (self.slope.weight(distance) * self.gain).max(0.0) } else { 0.0 }
    }

    /// [`Footprint::weight`] of a row of voxels along X from `first`.
    pub fn weights(&self, first: IVec3, voxel_size: f32, out: &mut [f32]) {
        debug_assert!(out.len() <= BRICK_DIM, "a row of a brick");
        // The shape and whether there is a line, settled before the loop and
        // not in it.
        let shape = |shape| Footprint { slope: Slope { shape, ..self.slope }, ..*self };
        match self.slope.shape {
            Shape::Smooth => shape(Shape::Smooth).line_or_dab(first, voxel_size, out),
            Shape::Linear => shape(Shape::Linear).line_or_dab(first, voxel_size, out),
            Shape::Sharp => shape(Shape::Sharp).line_or_dab(first, voxel_size, out),
            Shape::Wide => shape(Shape::Wide).line_or_dab(first, voxel_size, out),
            Shape::Round => shape(Shape::Round).line_or_dab(first, voxel_size, out),
        }
    }

    /// A copy of itself with what is matched on written into it, so that the
    /// loop is compiled for that and does not ask at every voxel.
    #[inline(always)]
    fn line_or_dab(self, first: IVec3, voxel_size: f32, out: &mut [f32]) {
        match self.came_from {
            Some(last) => Self { came_from: Some(last), ..self }.row(first, voxel_size, out),
            None => Self { came_from: None, ..self }.row(first, voxel_size, out),
        }
    }

    #[inline(always)]
    fn row(self, first: IVec3, voxel_size: f32, out: &mut [f32]) {
        for (step, weight) in out.iter_mut().enumerate() {
            let voxel = IVec3::new(first.x + step as i32, first.y, first.z);
            *weight = self.weight(voxel.as_vec3() * voxel_size);
        }
    }
}

/// The weights of the row of a brick that an edit is in, for one that is asked
/// about its voxels one at a time and in order.
#[derive(Debug)]
pub(crate) struct RowAtHand {
    /// Which row of its brick, and none before the first.
    row: usize,
    /// The last voxel of a row that the edit is asked about.
    last: usize,
    /// The last whose weight is worked out, of this row.
    upto: usize,
    weights: [f32; BRICK_DIM],
}

impl RowAtHand {
    /// For an edit whose last voxel, of the box it visits, is `hi`.
    pub fn new(hi: IVec3) -> Self {
        let last = hi.x.rem_euclid(BRICK_DIM as i32) as usize;
        RowAtHand { row: usize::MAX, last, upto: 0, weights: [0.0; BRICK_DIM] }
    }

    /// The weight `print` gives `voxel`, which is at `index` in its brick.
    ///
    /// At the first of a row, all from there to where the row leaves the box
    /// or the ball `print` ends in: at a brick's corner that is a few, and a
    /// small brush never has more. Where the ball ends is near enough here,
    /// for a voxel past it is worked out by itself.
    #[inline(always)]
    pub fn at(&mut self, print: &Footprint, voxel: IVec3, index: usize, voxel_size: f32) -> f32 {
        let (row, along) = (index / BRICK_DIM, index % BRICK_DIM);
        if row != self.row {
            let from = voxel.as_vec3() * voxel_size - print.centre;
            let half = (print.within_squared - from.y * from.y - from.z * from.z).max(0.0).sqrt();
            // A cast, which gives nought for what is less.
            let more = ((half - from.x) / voxel_size) as usize;
            self.upto = self.last.min(along.saturating_add(more));
            print.weights(voxel, voxel_size, &mut self.weights[along..=self.upto]);
            self.row = row;
        }
        if along > self.upto {
            return print.weight_in_ball(voxel.as_vec3() * voxel_size);
        }
        self.weights[along]
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::FalloffCurve;
    use crate::testing::float_in;

    /// A weight as the module documentation of `layer.rs` says it, with each
    /// question asked and answered by itself.
    fn plainly(print: &Footprint, position: Vec3) -> f32 {
        let foot = match print.came_from {
            None => print.centre,
            Some(last) => {
                let step = print.centre - last;
                let along = (position - last).dot(step) / step.length_squared();
                last + step * along.clamp(0.0, 1.0)
            }
        };
        let from_foot = position - foot;
        if from_foot.length_squared() >= print.within_squared {
            return 0.0;
        }
        let across = from_foot - print.normal * from_foot.dot(print.normal);
        let distance = across.length() * print.inverse_radius;
        if distance >= 1.0 {
            return 0.0;
        }
        let along = ((distance - print.slope.plateau) * print.slope.steepness).max(0.0);
        let curve = match print.slope.shape {
            Shape::Smooth => FalloffCurve::Smooth,
            Shape::Linear => FalloffCurve::Linear,
            Shape::Sharp => FalloffCurve::Sharp,
            Shape::Wide => FalloffCurve::Wide,
            Shape::Round => {
                let along = along.min(1.0);
                return ((1.0 - along * along).sqrt() * print.gain).max(0.0);
            }
        };
        (curve.weight(along) * print.gain).max(0.0)
    }

    /// A ball's weight, as a brush that has no line and no facing works it out.
    #[test]
    fn a_ball_fades_with_the_distance_from_its_middle() {
        let (centre, radius, gain) = (Vec3::new(3.2, -1.1, 0.4), 9.7, 0.6);
        for plateau in [0.0, 0.4] {
            let slope = Slope { shape: Shape::Smooth, plateau, steepness: 1.0 / (1.0 - plateau) };
            let print = Footprint::ball(centre, radius, slope, gain);
            let mut row = RowAtHand::new(IVec3::splat(29));
            for index in 0..BRICK_DIM.pow(3) {
                let [x, y, z] = [1, BRICK_DIM, BRICK_DIM.pow(2)].map(|by| index / by % BRICK_DIM);
                let voxel = IVec3::new(x as i32, y as i32, z as i32);
                let offset = voxel.as_vec3() * 0.5 - centre;
                let want = if offset.length_squared() >= radius * radius {
                    0.0
                } else {
                    slope.weight(offset.length() * (1.0 / radius)) * gain
                };
                let got = row.at(&print, voxel, index, 0.5);
                assert_eq!(got.to_bits(), want.to_bits(), "at {voxel}: {got} and {want}");
                let alone = print.weight_in_ball(voxel.as_vec3() * 0.5);
                assert_eq!(alone.to_bits(), want.to_bits(), "at {voxel}: {alone} by itself");
            }
        }
    }

    proptest! {
        /// A row says what its voxels say one by one, to the bit.
        #[test]
        fn a_row_of_weights_is_each_voxels_own(
            shape in 0_usize..5,
            plateau in float_in(0.0..0.9),
            gain in float_in(0.01..1.0),
            radius in float_in(2.0..30.0),
            centre in (-8.0_f32..8.0, -8.0_f32..8.0, -8.0_f32..8.0),
            step in prop::option::of((-6.0_f32..6.0, -6.0_f32..6.0, float_in(0.1..6.0))),
            facing in (-1.0_f32..1.0, -1.0_f32..1.0, float_in(0.1..1.0)),
            first in (-30_i32..10, -20_i32..20, -20_i32..20),
            long in 1_usize..=BRICK_DIM,
        ) {
            let shapes =
                [Shape::Smooth, Shape::Linear, Shape::Sharp, Shape::Wide, Shape::Round];
            let centre = Vec3::from(centre);
            let print = Footprint {
                centre,
                came_from: step.map(|step| centre + Vec3::from(step)),
                normal: Vec3::from(facing).normalize(),
                within_squared: radius * radius * 2.0,
                inverse_radius: 1.0 / radius,
                slope: Slope { shape: shapes[shape], plateau, steepness: 1.0 / (1.0 - plateau) },
                gain,
            };
            let (first, voxel) = (IVec3::from(first), 0.5);
            let mut row = [f32::NAN; BRICK_DIM];
            print.weights(first, voxel, &mut row[..long]);
            for (x, got) in row[..long].iter().enumerate() {
                let position = (first + IVec3::X * x as i32).as_vec3() * voxel;
                let want = plainly(&print, position);
                prop_assert_eq!(got.to_bits(), want.to_bits(), "at {}: {} and {}", x, got, want);
            }
        }
    }
}
