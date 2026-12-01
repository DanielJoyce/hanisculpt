// SPDX-License-Identifier: AGPL-3.0-only

//! A stamp of a stroke that lays one layer, a run of voxels at a time.
//!
//! The brushes that build up were given their arithmetic four voxels at a
//! time in pull requests 71 to 73 (`brush/runs.rs`), and a stroke that lays
//! one layer was not: it kept the closure of `layer.rs`, a voxel at a time.
//! Said by the maintainer on issue 240: "Brushes that use "One Layer"
//! somehow slower than when buildup is selected". This is that closure four
//! voxels at a time, with the operations every x86-64 has, as `runs.rs` is
//! `Compound::run`'s.
//!
//! **What a run writes is what the closure writes, to the bit.** Each line
//! below names the line of the closure it is, done to four numbers where
//! the closure does it to one, in the closure's order. Nothing is reordered
//! and nothing is fused. The most each voxel has been given (the layer's
//! cap) is read and written for the same voxels, and the brick of it made at
//! the same moment, so that the next stamp finds what it would have found.
//! The tests compare the two with the shortcuts off, when no run is offered
//! (`layer.rs`).
//!
//! As in `runs.rs`, which of two noughts of opposite sign `f32::min` and
//! `f32::max` return is not held: the two are equal.
//!
//! Only with no pattern and no picture across the tip, only under a mask
//! that is one value across a brick, and only on x86-64.

use glam::{IVec3, Vec3};

use super::super::BrushDirection;
use super::layer::Reach;
use super::{Actions, Slope};
use crate::region::FieldRegion;
use crate::volume::VoxelEdit;

/// A layer's stamp: the closure, and the run where it can take one.
pub(super) struct Edit<'a, F> {
    pub voxel: F,
    pub run: Option<Kernel<'a>>,
}

impl<F> VoxelEdit for Edit<'_, F>
where
    F: Fn(IVec3, Vec3, f32, f32) -> f32 + Sync,
{
    #[inline(always)]
    fn voxel(&self, voxel: IVec3, position: Vec3, value: f32, free: f32) -> f32 {
        (self.voxel)(voxel, position, value, free)
    }

    #[inline]
    fn run(&self, first: IVec3, values: &mut [f32], voxel_size: f32, free: f32) -> (usize, bool) {
        match &self.run {
            Some(kernel) => kernel.run(first, values, voxel_size, free),
            None => (0, false),
        }
    }
}

/// What one stamp of a layer holds constant, by the names `lay_one` has
/// them under.
#[cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]
pub(super) struct Kernel<'a> {
    /// Where the line came from, for a stamp that carries one on.
    pub came_from: Option<Vec3>,
    pub centre: Vec3,
    pub within_squared: f32,
    pub normal: Vec3,
    pub inverse_radius: f32,
    pub slope: Slope,
    pub gain: f32,
    pub depth: f32,
    pub offset: f32,
    pub direction: BrushDirection,
    pub actions: Actions,
    pub pull: f32,
    pub pinch_turn: f32,
    pub plane_point: Vec3,
    pub region: &'a FieldRegion,
    pub covering: &'a Reach,
}

#[cfg(test)]
thread_local! {
    /// How many voxels this thread has done by runs, for a test to see that
    /// the runs it means to compare were taken at all.
    pub(super) static DONE_BY_RUNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Kernel<'_> {
    #[cfg(not(target_arch = "x86_64"))]
    #[inline]
    fn run(&self, _: IVec3, _: &mut [f32], _: f32, _: f32) -> (usize, bool) {
        (0, false)
    }

    /// Four voxels at a time for as many fours as the run holds. The
    /// closure this follows is `lay_one`'s, and each line here names the
    /// line there.
    #[cfg(target_arch = "x86_64")]
    #[inline]
    fn run(&self, first: IVec3, values: &mut [f32], voxel_size: f32, free: f32) -> (usize, bool) {
        use std::arch::x86_64::*;
        use std::sync::atomic::Ordering;

        use super::super::compound::{GATHER, MOST_GATHER, Shape, Side};
        use super::layer::{LAYER_STAMPS, MORE, MOST_PULL};
        use crate::brick::{INSIDE, OUTSIDE};
        use crate::brush::runs::Source;

        let (fours, _) = values.as_chunks_mut::<4>();
        let count = fours.len() * 4;
        #[cfg(test)]
        DONE_BY_RUNS.set(DONE_BY_RUNS.get() + count);
        // `if patterned <= 0.0 || free <= 0.0 { return value; }`, and
        // nothing before it writes.
        if free <= 0.0 {
            return (count, false);
        }
        let actions = self.actions;
        let warps = actions.push != 0.0 || actions.pinch != 0.0 || actions.gather != 0.0;
        let adds = matches!(self.direction, BrushDirection::Add);
        let outward = self.direction.outward_sign();
        let field_sign = self.direction.field_sign();
        let (centre, normal, plane_point) =
            (self.centre.to_array(), self.normal.to_array(), self.plane_point.to_array());
        // `position = voxel.as_vec3() * voxel_size`, for the two
        // coordinates a line shares.
        let position_y = first.y as f32 * voxel_size;
        let position_z = first.z as f32 * voxel_size;
        // The step of the line this stamp is the end of, from where it came
        // from: `nearest_on(last, centre, position)`'s constants.
        let line = self.came_from.map(|last| {
            let step = self.centre - last;
            (last.to_array(), step.to_array(), step.length_squared())
        });
        let copy = Source::of(self.region);
        // The most each voxel of this run has been given, in the brick of
        // it the run is in, made when a voxel first asks: `covering.slot`.
        let cover = self.covering.cells_of(first);
        let mut changed = false;

        // SAFETY: every intrinsic here is SSE2, which is part of x86-64.
        // What is loaded and stored through a pointer is four floats of a
        // slice or an array four long or longer, each named where it is.
        unsafe {
            let size = _mm_set1_ps(voxel_size);
            let zero = _mm_setzero_ps();
            let one = _mm_set1_ps(1.0);
            let sign = _mm_set1_ps(-0.0);
            // `mask ? yes : no`
            let choose = |mask: __m128, yes: __m128, no: __m128| {
                _mm_or_ps(_mm_and_ps(mask, yes), _mm_andnot_ps(mask, no))
            };
            // `f32::clamp`
            let clamp = |value: __m128, low: f32, high: f32| {
                let (low, high) = (_mm_set1_ps(low), _mm_set1_ps(high));
                let below = _mm_cmplt_ps(value, low);
                let above = _mm_cmpgt_ps(value, high);
                choose(below, low, choose(above, high, value))
            };
            // `Vec3::dot`: x and y, and then z.
            let dot = |a: &[__m128; 3], b: [f32; 3]| {
                _mm_add_ps(
                    _mm_add_ps(
                        _mm_mul_ps(a[0], _mm_set1_ps(b[0])),
                        _mm_mul_ps(a[1], _mm_set1_ps(b[1])),
                    ),
                    _mm_mul_ps(a[2], _mm_set1_ps(b[2])),
                )
            };
            // `Vec3::length_squared`, the same way.
            let squared = |a: &[__m128; 3]| {
                _mm_add_ps(
                    _mm_add_ps(_mm_mul_ps(a[0], a[0]), _mm_mul_ps(a[1], a[1])),
                    _mm_mul_ps(a[2], a[2]),
                )
            };

            for (four, values) in fours.iter_mut().enumerate() {
                let x = first.x + (four * 4) as i32;
                let position = [
                    _mm_mul_ps(_mm_cvtepi32_ps(_mm_setr_epi32(x, x + 1, x + 2, x + 3)), size),
                    _mm_set1_ps(position_y),
                    _mm_set1_ps(position_z),
                ];
                // `foot = match came_from { Some(last) => nearest_on(last,
                // centre, position), None => centre }`
                let foot = match line {
                    Some((last, step, length_squared)) => {
                        // `along = ((point - from).dot(step) /
                        // step.length_squared()).clamp(0.0, 1.0)`
                        let from_last = [
                            _mm_sub_ps(position[0], _mm_set1_ps(last[0])),
                            _mm_set1_ps(position_y - last[1]),
                            _mm_set1_ps(position_z - last[2]),
                        ];
                        let along = clamp(
                            _mm_div_ps(dot(&from_last, step), _mm_set1_ps(length_squared)),
                            0.0,
                            1.0,
                        );
                        // `from + step * along`
                        [
                            _mm_add_ps(
                                _mm_set1_ps(last[0]),
                                _mm_mul_ps(_mm_set1_ps(step[0]), along),
                            ),
                            _mm_add_ps(
                                _mm_set1_ps(last[1]),
                                _mm_mul_ps(_mm_set1_ps(step[1]), along),
                            ),
                            _mm_add_ps(
                                _mm_set1_ps(last[2]),
                                _mm_mul_ps(_mm_set1_ps(step[2]), along),
                            ),
                        ]
                    }
                    None => {
                        [_mm_set1_ps(centre[0]), _mm_set1_ps(centre[1]), _mm_set1_ps(centre[2])]
                    }
                };
                // `from_foot = position - foot`
                let from_foot = [
                    _mm_sub_ps(position[0], foot[0]),
                    _mm_sub_ps(position[1], foot[1]),
                    _mm_sub_ps(position[2], foot[2]),
                ];
                // `if from_foot.length_squared() >= within_squared { return
                // value; }`
                let inside = _mm_cmplt_ps(squared(&from_foot), _mm_set1_ps(self.within_squared));
                if _mm_movemask_ps(inside) == 0 {
                    continue;
                }
                // `across = from_foot - normal * from_foot.dot(normal)`
                let up = dot(&from_foot, normal);
                let across = [
                    _mm_sub_ps(from_foot[0], _mm_mul_ps(_mm_set1_ps(normal[0]), up)),
                    _mm_sub_ps(from_foot[1], _mm_mul_ps(_mm_set1_ps(normal[1]), up)),
                    _mm_sub_ps(from_foot[2], _mm_mul_ps(_mm_set1_ps(normal[2]), up)),
                ];
                // `distance = across.length() * inverse_radius`, and `if
                // distance >= 1.0 { return value; }`
                let distance =
                    _mm_mul_ps(_mm_sqrt_ps(squared(&across)), _mm_set1_ps(self.inverse_radius));
                let near = _mm_and_ps(inside, _mm_cmplt_ps(distance, one));
                if _mm_movemask_ps(near) == 0 {
                    continue;
                }
                // `Slope::weight`: `along = ((distance - plateau) *
                // steepness).max(0.0)`, as `runs.rs` has it.
                let along = _mm_max_ps(
                    _mm_mul_ps(
                        _mm_sub_ps(distance, _mm_set1_ps(self.slope.plateau)),
                        _mm_set1_ps(self.slope.steepness),
                    ),
                    zero,
                );
                let curved = match self.slope.shape {
                    Shape::Round => {
                        let along = _mm_min_ps(along, one);
                        _mm_sqrt_ps(_mm_sub_ps(one, _mm_mul_ps(along, along)))
                    }
                    shape => {
                        let t = clamp(_mm_sub_ps(one, along), 0.0, 1.0);
                        match shape {
                            Shape::Smooth => _mm_mul_ps(
                                _mm_mul_ps(t, t),
                                _mm_sub_ps(_mm_set1_ps(3.0), _mm_mul_ps(_mm_set1_ps(2.0), t)),
                            ),
                            Shape::Linear => t,
                            Shape::Sharp => _mm_mul_ps(_mm_mul_ps(t, t), t),
                            Shape::Wide | Shape::Round => {
                                let inverse = _mm_sub_ps(one, t);
                                _mm_sub_ps(one, _mm_mul_ps(_mm_mul_ps(inverse, inverse), inverse))
                            }
                        }
                    }
                };
                // `shaped = slope.weight(distance) * gain`, and `if shaped <=
                // 0.0 { return value; }`
                let shaped = _mm_mul_ps(curved, _mm_set1_ps(self.gain));
                let moving = _mm_and_ps(near, _mm_cmpgt_ps(shaped, zero));
                let moved = _mm_movemask_ps(moving);
                if moved == 0 {
                    continue;
                }
                // `patterned = shaped * pattern.weight(position)`, times one
                // with no pattern, and `weight = patterned * free`.
                let patterned = shaped;
                let weight = _mm_mul_ps(patterned, _mm_set1_ps(free));

                // `most = covering.slot(voxel)`, and `if weight <=
                // f32::from_bits(most.load(RELAXED)) + MORE { return value;
                // }`, else `most.store(weight.to_bits(), RELAXED)`.
                let cells = cover();
                let at = four * 4;
                let mut most = [0.0f32; 4];
                for (lane, most) in most.iter_mut().enumerate() {
                    *most = f32::from_bits(cells[at + lane].load(Ordering::Relaxed));
                }
                let more = _mm_add_ps(_mm_loadu_ps(most.as_ptr()), _mm_set1_ps(MORE));
                let gives = _mm_movemask_ps(_mm_and_ps(moving, _mm_cmpgt_ps(weight, more)));
                if gives == 0 {
                    continue;
                }
                let mut weights = [0.0f32; 4];
                _mm_storeu_ps(weights.as_mut_ptr(), weight);
                for (lane, weight) in weights.iter().enumerate() {
                    if gives >> lane & 1 != 0 {
                        cells[at + lane].store(weight.to_bits(), Ordering::Relaxed);
                    }
                }
                let giving = _mm_castsi128_ps(_mm_setr_epi32(
                    -(gives & 1),
                    -(gives >> 1 & 1),
                    -(gives >> 2 & 1),
                    -(gives >> 3 & 1),
                ));
                let voxel = IVec3::new(x, first.y, first.z);
                // `held = region.get(voxel)`
                let mut held = copy.four(self.region, voxel);

                if warps {
                    // `from = position`
                    let mut from = position;
                    if actions.push != 0.0 {
                        // `from -= normal * (weight * depth * voxel_size *
                        // direction.outward_sign() * actions.push)`
                        let by = _mm_mul_ps(
                            _mm_mul_ps(
                                _mm_mul_ps(_mm_mul_ps(weight, _mm_set1_ps(self.depth)), size),
                                _mm_set1_ps(outward),
                            ),
                            _mm_set1_ps(actions.push),
                        );
                        for axis in 0..3 {
                            from[axis] =
                                _mm_sub_ps(from[axis], _mm_mul_ps(_mm_set1_ps(normal[axis]), by));
                        }
                    }
                    if actions.pinch != 0.0 {
                        // `lateral = -across`, `off_axis = lateral.length()`
                        let lateral = [
                            _mm_xor_ps(across[0], sign),
                            _mm_xor_ps(across[1], sign),
                            _mm_xor_ps(across[2], sign),
                        ];
                        let off_axis = _mm_sqrt_ps(squared(&lateral));
                        // `lateral.try_normalize()`: one over its length, and
                        // none where that is not a number above nought.
                        let recip = _mm_div_ps(one, _mm_sqrt_ps(squared(&lateral)));
                        let finite =
                            _mm_cmplt_ps(_mm_andnot_ps(sign, recip), _mm_set1_ps(f32::INFINITY));
                        let drawn = _mm_and_ps(finite, _mm_cmpgt_ps(recip, zero));
                        // `far = (weight * pull * voxel_size *
                        // actions.pinch.abs()).min(off_axis * MOST_PULL)`
                        let far = _mm_min_ps(
                            _mm_mul_ps(
                                _mm_mul_ps(_mm_mul_ps(weight, _mm_set1_ps(self.pull)), size),
                                _mm_set1_ps(actions.pinch.abs()),
                            ),
                            _mm_mul_ps(off_axis, _mm_set1_ps(MOST_PULL)),
                        );
                        // `from += to_axis * (far * pinch_turn *
                        // actions.pinch.signum())`
                        let by = _mm_mul_ps(
                            _mm_mul_ps(far, _mm_set1_ps(self.pinch_turn)),
                            _mm_set1_ps(actions.pinch.signum()),
                        );
                        for axis in 0..3 {
                            let to_axis = _mm_mul_ps(lateral[axis], recip);
                            let pulled = _mm_add_ps(from[axis], _mm_mul_ps(to_axis, by));
                            from[axis] = choose(drawn, pulled, from[axis]);
                        }
                    }
                    if actions.gather != 0.0 {
                        // `share = (GATHER * LAYER_STAMPS * weight * pinch_turn
                        // * actions.gather).clamp(-MOST_GATHER, MOST_GATHER)`
                        let share = clamp(
                            _mm_mul_ps(
                                _mm_mul_ps(
                                    _mm_mul_ps(_mm_set1_ps(GATHER * LAYER_STAMPS), weight),
                                    _mm_set1_ps(self.pinch_turn),
                                ),
                                _mm_set1_ps(actions.gather),
                            ),
                            -MOST_GATHER,
                            MOST_GATHER,
                        );
                        // `from += (across * share).clamp_length_max(pull *
                        // voxel_size)`: `most * (step / length)` where the
                        // step is longer than `most`, and the step where not.
                        let step = [
                            _mm_mul_ps(across[0], share),
                            _mm_mul_ps(across[1], share),
                            _mm_mul_ps(across[2], share),
                        ];
                        let most = self.pull * voxel_size;
                        let long = squared(&step);
                        let longer = _mm_cmpgt_ps(long, _mm_set1_ps(most * most));
                        let length = _mm_sqrt_ps(long);
                        for axis in 0..3 {
                            let shortened =
                                _mm_mul_ps(_mm_set1_ps(most), _mm_div_ps(step[axis], length));
                            from[axis] =
                                _mm_add_ps(from[axis], choose(longer, shortened, step[axis]));
                        }
                    }
                    // `held = region.sample(from / voxel_size)`
                    let at = [
                        _mm_div_ps(from[0], size),
                        _mm_div_ps(from[1], size),
                        _mm_div_ps(from[2], size),
                    ];
                    held = copy.sample(self.region, at, gives);
                }
                // `held += direction.field_sign() * weight * offset *
                // actions.inflate`
                if actions.inflate != 0.0 {
                    held = _mm_add_ps(
                        held,
                        _mm_mul_ps(
                            _mm_mul_ps(
                                _mm_mul_ps(_mm_set1_ps(field_sign), weight),
                                _mm_set1_ps(self.offset),
                            ),
                            _mm_set1_ps(actions.inflate),
                        ),
                    );
                }
                // `average = region.neighbour_average(voxel)`, and `held +=
                // (average - held) * (weight * actions.smooth *
                // LAYER_STAMPS).min(1.0)`
                if actions.smooth != 0.0 {
                    let average = copy.neighbours(self.region, voxel, gives);
                    let share = _mm_min_ps(
                        _mm_mul_ps(
                            _mm_mul_ps(weight, _mm_set1_ps(actions.smooth)),
                            _mm_set1_ps(LAYER_STAMPS),
                        ),
                        one,
                    );
                    held = _mm_add_ps(held, _mm_mul_ps(_mm_sub_ps(average, held), share));
                }
                if actions.level != 0.0 {
                    // `plane = (position - plane_point).dot(normal) /
                    // voxel_size`
                    let from_plane = [
                        _mm_sub_ps(position[0], _mm_set1_ps(plane_point[0])),
                        _mm_sub_ps(position[1], _mm_set1_ps(plane_point[1])),
                        _mm_sub_ps(position[2], _mm_set1_ps(plane_point[2])),
                    ];
                    let plane = _mm_div_ps(dot(&from_plane, normal), size);
                    // `share = (patterned * actions.level *
                    // LAYER_STAMPS).min(1.0)`
                    let share = _mm_min_ps(
                        _mm_mul_ps(
                            _mm_mul_ps(patterned, _mm_set1_ps(actions.level)),
                            _mm_set1_ps(LAYER_STAMPS),
                        ),
                        one,
                    );
                    // `blended = held + (plane - held) * share`
                    let blended = _mm_add_ps(held, _mm_mul_ps(_mm_sub_ps(plane, held), share));
                    let kept = match (actions.side, adds) {
                        (Side::Both, _) => blended,
                        // `blended.min(held)`
                        (Side::Fill, true) | (Side::Cut, false) => _mm_min_ps(blended, held),
                        // `blended.max(held)`
                        (Side::Fill, false) | (Side::Cut, true) => _mm_max_ps(blended, held),
                    };
                    // `held = admit(held, kept.clamp(INSIDE, OUTSIDE), free)`
                    let target = clamp(kept, INSIDE, OUTSIDE);
                    held = if free >= 1.0 {
                        target
                    } else {
                        _mm_add_ps(held, _mm_mul_ps(_mm_sub_ps(target, held), _mm_set1_ps(free)))
                    };
                }

                // The clamp and the comparison the loop makes of whatever an
                // edit returns: `new = edit(..).clamp(INSIDE, OUTSIDE)`, and
                // `if new != old`.
                let old = _mm_loadu_ps(values.as_ptr());
                let new = clamp(held, INSIDE, OUTSIDE);
                let differs = _mm_and_ps(giving, _mm_cmpneq_ps(new, old));
                if _mm_movemask_ps(differs) != 0 {
                    _mm_storeu_ps(values.as_mut_ptr(), choose(differs, new, old));
                    changed = true;
                }
            }
        }
        (count, changed)
    }
}
