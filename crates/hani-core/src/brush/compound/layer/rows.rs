// SPDX-License-Identifier: AGPL-3.0-only

//! Where a layer's stamp reaches and how much of it each voxel has, a row of
//! voxels at a time.
//!
//! Most of the voxels in a layer's reach are not changed by the stamp that
//! visits them: one stamp in the stroke gives a voxel the most, and the others
//! find that out. So what a stamp of a layer costs is working out weights, and
//! here a row of them is worked out in plain loops with nothing in them that
//! depends on what the voxel holds, which the compiler does several at a time.
//! It is the arithmetic of one voxel, in its order, so a row says what its
//! voxels one by one would, to the bit: the tests hold it to that.

use glam::{IVec3, Vec3};

use super::super::{Shape, Slope};
use crate::brick::BRICK_DIM;

/// What a stamp of a layer covers: a cylinder about its axis, cut off by a
/// ball, or for a stamp that carries a line on, that swept along its step.
#[derive(Debug, Clone, Copy)]
pub(super) struct Footprint {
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

    proptest! {
        /// A row says what its voxels say one by one, to the bit.
        #[test]
        fn a_row_of_weights_is_each_voxels_own(
            shape in 0_usize..5,
            plateau in float_in(0.0..0.9),
            gain in float_in(0.01..1.0),
            radius in float_in(2.0..30.0),
            centre in (-8.0_f32..8.0, -8.0_f32..8.0, -8.0_f32..8.0),
            step in prop::option::of((-6.0_f32..6.0, -6.0_f32..6.0, 0.1_f32..6.0)),
            facing in (-1.0_f32..1.0, -1.0_f32..1.0, 0.1_f32..1.0),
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
