// SPDX-License-Identifier: AGPL-3.0-only

//! The wider move of a frame's stamps worked out, a brick to a core: what
//! each voxel is to hold, four voxels at a time where the processor has the
//! means, and which of them would be left near nought with no crossing
//! beside them.
//!
//! [`Wider::one`] is the move, a voxel at a time. [`Wider::four`] is the
//! same steps in the same order done to four, to the same bits, as
//! `brush/runs.rs` does a stamp's write; `wider_tests.rs` holds it to the
//! other. A stamp with a surface pattern or an image across its tip is weighed
//! a voxel at a time.

use glam::{IVec3, Vec3};
use rustc_hash::FxHashMap;

use super::{FURTHER, Kept, LEAST, SHARE};
use crate::brick::{BRICK_DIM, BrickCoord, INSIDE, OUTSIDE, brick_index};
use crate::brush::reach::{Smoothed, shift_of, tidy};
use crate::region::FieldRegion;
use crate::surface::{SIX, inside};
use crate::volume::Volume;

/// What the voxels of each brick are to hold, by their places in it, in
/// their order.
pub(super) type Changes = FxHashMap<IVec3, Vec<(u16, f32)>>;

/// What is worked out of one brick.
#[derive(Debug, Default)]
pub(super) struct Worked {
    /// The voxels the move changes, by their place in the brick and in that
    /// order, and what each is to hold.
    pub(super) changes: Vec<(u16, f32)>,
    /// The voxels that may be left near nought with no crossing beside them
    /// and which only another brick's changes can tell: see
    /// [`push_out_beside`].
    pub(super) beside: Vec<IVec3>,
    /// Whether any voxel asks for a further step.
    pub(super) more: bool,
}

/// The wider move at the frame's end, worked out.
#[derive(Clone, Copy)]
pub(super) struct Wider<'a> {
    pub(super) smoothed: &'a Smoothed<'a>,
    pub(super) voxel_size: f32,
    pub(super) stamps: &'a [Kept],
    pub(super) step: u32,
    pub(super) tall: f32,
}

impl Wider<'_> {
    /// What a voxel holding `value` holds after this step of the move (see
    /// the head of `frame.rs`): `sum` its stamps' weights added up, `held`
    /// the same of each times the most its stamp may move the surface, and
    /// `count` how many they are; `shift` how far the blurred surface is by
    /// the blur's own value, `facing` the field's gradient that way, and
    /// `far` how far it is by the distance carried out from it. And whether
    /// a further step would move it by [`LEAST`] or more.
    #[inline]
    fn moved(
        &self,
        value: f32,
        (sum, held, count): (f32, f32, u32),
        (shift, facing): (f32, f32),
        far: f32,
    ) -> (f32, bool) {
        let share = (sum / count as f32).min(1.0);
        let part = 1.0 - times_itself(1.0 - share, count);
        // What is left for the steps after this one.
        let left = part * SHARE * far.abs() - held - self.step as f32;
        // A voxel at an end of the band, or one that faces along the
        // surface, has a great way left and next to nothing a step would
        // move it by: it asks for none.
        let more = self.step < FURTHER && left.min(1.0) * facing >= LEAST;
        if self.step == 0 {
            let moved = part * shift;
            return ((value + moved.clamp(-held, held) * facing).clamp(INSIDE, OUTSIDE), more);
        }
        let take = left + 1.0;
        if take <= 0.0 || (far > 0.0) != (shift > 0.0) {
            return (value, more);
        }
        ((value + take.min(1.0) * far.signum() * facing).clamp(INSIDE, OUTSIDE), more)
    }

    /// Whether a voxel `far` from the blurred surface has nothing left at
    /// this step whatever its stamps weigh. What is left is the most here,
    /// where they weigh one and hold it to nothing, and each step of
    /// [`Wider::moved`] from there only takes away, so a voxel this says
    /// nothing is left of is left as it is there too and asks for no more.
    #[inline(always)]
    fn spent(&self, far: f32) -> bool {
        self.step > 0 && SHARE * far.abs() - self.step as f32 + 1.0 <= 0.0
    }

    /// One voxel, its six neighbours read from `region`: what it is to
    /// hold, and whether it asks for a further step.
    fn one(&self, region: &FieldRegion, voxel: IVec3, value: f32) -> (f32, bool) {
        let six = region.neighbours(voxel);
        let [up_x, down_x, up_y, down_y, up_z, down_z] = six;
        let (x, y, z) = (up_x - down_x, up_y - down_y, up_z - down_z);
        let inverse = 1.0 / (x * x + y * y + z * z).sqrt();
        if !(inverse.is_finite() && inverse > 0.0) {
            return (value, false);
        }
        let foot = Vec3::new(
            voxel.x as f32 - x * inverse * value,
            voxel.y as f32 - y * inverse * value,
            voxel.z as f32 - z * inverse * value,
        );
        let (cell, way) = self.smoothed.at_with_way(foot);
        let [way_x, way_y, way_z, far] = way;
        if self.spent(far) {
            return (value, false);
        }
        // Each stamp is weighed between the voxel and its foot on the
        // blurred surface.
        let base = foot - Vec3::new(way_x, way_y, way_z) * far;
        let here = voxel.as_vec3() * self.voxel_size;
        let along = base * self.voxel_size - here;
        let length = along.length_squared();
        let inverse = if length > 0.0 { 1.0 / length } else { 0.0 };
        let (mut sum, mut held, mut count) = (0.0_f32, 0.0_f32, 0_u32);
        for kept in self.stamps {
            let weight = kept.weigh(here, along, inverse);
            if weight > 0.0 {
                sum += weight;
                held += weight * kept.most;
                count += 1;
            }
        }
        if count == 0 {
            return (value, false);
        }
        // What only stands near the ground under the stamps has none of it.
        let joined = self.smoothed.joined_at(foot);
        let (sum, held) = (sum * joined, held * joined);
        let shift = shift_of(cell);
        let facing = self.smoothed.faced(shift, way, six, value);
        self.moved(value, (sum, held, count), (shift, facing), far)
    }

    /// The voxels of one brick, `from` to `to` of the box `lo` to `hi` the
    /// move is made in, worked out from `region`, which holds them and a
    /// voxel more each way and is left holding what they are to hold.
    pub(super) fn brick(
        &self,
        region: &mut FieldRegion,
        (from, to): (IVec3, IVec3),
        (lo, hi): (IVec3, IVec3),
    ) -> Worked {
        let mut worked = Worked::default();
        self.rows(region, from, to, &mut worked);
        push_out(region, (from, to), (lo, hi), &mut worked);
        worked
    }

    /// From where to where along X, of the row from `from` to `to`, a stamp
    /// may move a voxel: as far as [`super::TALL`] past its ball.
    #[inline]
    fn span(&self, from: IVec3, to: i32) -> Option<(i32, i32)> {
        let size = self.voxel_size;
        let (py, pz) = (from.y as f32 * size, from.z as f32 * size);
        let (mut start, mut end) = (i32::MAX, i32::MIN);
        for kept in self.stamps {
            let (dy, dz) = (py - kept.centre.y, pz - kept.centre.z);
            let wide = kept.radius_squared.sqrt() + self.tall * size;
            let left = wide * wide - dy * dy - dz * dz;
            if left <= 0.0 {
                continue;
            }
            // A voxel past either end by a little is weighed and comes to
            // nought, as one past the radius does.
            let half = left.sqrt() / size;
            let middle = kept.centre.x / size;
            start = start.min(((middle - half).floor() as i32).max(from.x));
            end = end.max(((middle + half).ceil() as i32).min(to));
        }
        (start <= end).then_some((start, end))
    }

    /// [`Wider::brick`]'s voxels, a row at a time, before any is pushed out.
    fn rows(&self, region: &FieldRegion, from: IVec3, to: IVec3, worked: &mut Worked) {
        let (low, size, field) = region.layout();
        let count = (to.x - from.x + 1) as usize;
        let (row, plane) = (size.x as usize, (size.x * size.y) as usize);
        #[cfg(target_arch = "x86_64")]
        let fours = self.stamps.iter().all(Kept::is_round);
        for z in from.z..=to.z {
            for y in from.y..=to.y {
                let Some((start, end)) = self.span(IVec3::new(from.x, y, z), to.x) else {
                    continue;
                };
                let first = IVec3::new(from.x, y, z);
                let local = first - low;
                let begin = local.x as usize + local.y as usize * row + local.z as usize * plane;
                let (start, end) = ((start - from.x) as usize, (end - from.x) as usize);
                let within = (u32::MAX >> (31 - end)) & (u32::MAX << start);
                // A voxel at an end of the band with its six neighbours
                // does not move, and is not weighed: most of a brick's.
                let mut moving = unsettled(field, begin, (row, plane), count) & within;
                let index = place(first);
                #[cfg(target_arch = "x86_64")]
                while fours && moving != 0 {
                    let at = moving.trailing_zeros() as usize & !3;
                    if at + 4 > count {
                        break;
                    }
                    let lanes = (moving >> at & 15) as i32;
                    moving &= !(15 << at);
                    let four = first + IVec3::X * at as i32;
                    let (new, changed, asks) =
                        self.four(field, begin + at, (row, plane), four, lanes);
                    worked.more |= asks;
                    for (lane, &new) in new.iter().enumerate() {
                        if changed >> lane & 1 != 0 {
                            worked.changes.push(((index + at + lane) as u16, new));
                        }
                    }
                }
                while moving != 0 {
                    let at = moving.trailing_zeros() as usize;
                    moving &= moving - 1;
                    let value = field[begin + at];
                    let (new, asks) = self.one(region, first + IVec3::X * at as i32, value);
                    worked.more |= asks;
                    if new.to_bits() != value.to_bits() {
                        worked.changes.push(((index + at) as u16, new));
                    }
                }
            }
        }
    }
}

#[cfg(target_arch = "x86_64")]
mod four {
    use std::arch::x86_64::*;

    use super::*;
    use crate::brush::compound::Shape;
    use crate::brush::reach::four::{Feet, choose, hold, shift_of_four, squared_four, voxels_four};

    impl Kept {
        /// [`Kept::weigh`] for four voxels, of a stamp that is round.
        #[inline(always)]
        fn weigh_four(&self, here: [__m128; 3], along: [__m128; 3], inverse: __m128) -> __m128 {
            // SAFETY: SSE2.
            unsafe {
                let (zero, one) = (_mm_setzero_ps(), _mm_set1_ps(1.0));
                let centre = self.centre.to_array().map(|c| _mm_set1_ps(c));
                let to: [__m128; 3] =
                    std::array::from_fn(|axis| _mm_sub_ps(centre[axis], here[axis]));
                let dot = _mm_add_ps(
                    _mm_add_ps(_mm_mul_ps(to[0], along[0]), _mm_mul_ps(to[1], along[1])),
                    _mm_mul_ps(to[2], along[2]),
                );
                let share = hold(_mm_mul_ps(dot, inverse), zero, one);
                // `Kept::at`, of the nearest point.
                let from_centre: [__m128; 3] = std::array::from_fn(|axis| {
                    let point = _mm_add_ps(here[axis], _mm_mul_ps(along[axis], share));
                    _mm_sub_ps(point, centre[axis])
                });
                let squared = squared_four(from_centre);
                let within = _mm_cmplt_ps(squared, _mm_set1_ps(self.radius_squared));
                if _mm_movemask_ps(within) == 0 {
                    return zero;
                }
                let distance = _mm_mul_ps(_mm_sqrt_ps(squared), _mm_set1_ps(self.inverse_radius));
                // `Slope::weight`.
                let slope = &self.slope;
                let along = _mm_max_ps(
                    _mm_mul_ps(
                        _mm_sub_ps(distance, _mm_set1_ps(slope.plateau)),
                        _mm_set1_ps(slope.steepness),
                    ),
                    zero,
                );
                let t = hold(_mm_sub_ps(one, along), zero, one);
                let curved = match slope.shape {
                    Shape::Smooth => _mm_mul_ps(
                        _mm_mul_ps(t, t),
                        _mm_sub_ps(_mm_set1_ps(3.0), _mm_mul_ps(_mm_set1_ps(2.0), t)),
                    ),
                    Shape::Linear => t,
                    Shape::Sharp => _mm_mul_ps(_mm_mul_ps(t, t), t),
                    Shape::Round => {
                        let along = _mm_min_ps(along, one);
                        _mm_sqrt_ps(_mm_sub_ps(one, _mm_mul_ps(along, along)))
                    }
                    Shape::Wide => {
                        let left = _mm_sub_ps(one, t);
                        _mm_sub_ps(one, _mm_mul_ps(_mm_mul_ps(left, left), left))
                    }
                };
                let shaped = _mm_mul_ps(curved, _mm_set1_ps(self.gain));
                _mm_and_ps(within, _mm_mul_ps(shaped, _mm_set1_ps(self.degree)))
            }
        }
    }

    impl Wider<'_> {
        /// [`Wider::one`] for the four voxels along X from `first`, the
        /// first of them at `at` of `field`, whose rows and planes are
        /// `row` and `plane` apart: of those whose bit is set in `lanes`,
        /// what each is to hold, the bits of those that hold it already
        /// left out, and whether any asks for a further step. For stamps
        /// that are round.
        #[inline]
        pub(super) fn four(
            &self,
            field: &[f32],
            at: usize,
            (row, plane): (usize, usize),
            first: IVec3,
            lanes: i32,
        ) -> ([f32; 4], i32, bool) {
            let load = |at: usize| {
                let four: &[f32; 4] = field[at..at + 4].try_into().expect("four");
                // SAFETY: SSE2, and a load of an array of four.
                unsafe { _mm_loadu_ps(four.as_ptr()) }
            };
            let value = load(at);
            // `FieldRegion::neighbours`' order.
            let six = [
                load(at + 1),
                load(at - 1),
                load(at + row),
                load(at - row),
                load(at + plane),
                load(at - plane),
            ];
            let none = ([0.0; 4], 0, false);
            // SAFETY: SSE2, and a store into an array of four.
            unsafe {
                let (zero, one) = (_mm_setzero_ps(), _mm_set1_ps(1.0));
                let Some(feet) = Feet::below(six, first, value, zero, lanes) else {
                    return none;
                };
                let places = self.smoothed.place_four(&feet);
                let way = self.smoothed.ways_four(&places);
                let far = way[3];
                let size = _mm_set1_ps(self.voxel_size);
                let step = _mm_set1_ps(self.step as f32);
                let off = _mm_andnot_ps(_mm_set1_ps(-0.0), far);
                if self.step > 0 {
                    // `Wider::spent`, of all four.
                    let most = _mm_mul_ps(_mm_set1_ps(SHARE), off);
                    let left = _mm_add_ps(_mm_sub_ps(most, step), one);
                    let going = _mm_cmpgt_ps(left, zero);
                    if _mm_movemask_ps(going) & feet.active == 0 {
                        return none;
                    }
                }
                let voxel = voxels_four(first);
                let here = voxel.map(|voxel| _mm_mul_ps(voxel, size));
                let along: [__m128; 3] = std::array::from_fn(|axis| {
                    let base = _mm_sub_ps(feet.foot[axis], _mm_mul_ps(way[axis], far));
                    _mm_sub_ps(_mm_mul_ps(base, size), here[axis])
                });
                let length = squared_four(along);
                // One over nought is masked to nought.
                let inverse = _mm_and_ps(_mm_cmpgt_ps(length, zero), _mm_div_ps(one, length));
                let (mut sum, mut held, mut count) = (zero, zero, _mm_setzero_si128());
                for kept in self.stamps {
                    // Nought where it is none, and adds nought.
                    let weight = kept.weigh_four(here, along, inverse);
                    let weighs = _mm_cmpgt_ps(weight, zero);
                    sum = _mm_add_ps(sum, _mm_and_ps(weighs, weight));
                    let most = _mm_mul_ps(weight, _mm_set1_ps(kept.most));
                    held = _mm_add_ps(held, _mm_and_ps(weighs, most));
                    count = _mm_sub_epi32(count, _mm_castps_si128(weighs));
                }
                let weighed = _mm_castsi128_ps(_mm_cmpgt_epi32(count, _mm_setzero_si128()));
                let active = feet.active & _mm_movemask_ps(weighed);
                if active == 0 {
                    return none;
                }
                if !self.smoothed.joined.is_empty() {
                    let joined = self.smoothed.joined_four(&places);
                    (sum, held) = (_mm_mul_ps(sum, joined), _mm_mul_ps(held, joined));
                }
                let shift = shift_of_four(self.smoothed.cells_four(&places));
                let facing = self.smoothed.faced_four(shift, way, six, value);

                // `Wider::moved`.
                let share = _mm_min_ps(_mm_div_ps(sum, _mm_cvtepi32_ps(count)), one);
                let rest = times_itself_four(_mm_sub_ps(one, share), count, self.stamps.len());
                let part = _mm_sub_ps(one, rest);
                let left = _mm_sub_ps(
                    _mm_sub_ps(_mm_mul_ps(_mm_mul_ps(part, _mm_set1_ps(SHARE)), off), held),
                    step,
                );
                let asks =
                    _mm_cmpge_ps(_mm_mul_ps(_mm_min_ps(left, one), facing), _mm_set1_ps(LEAST));
                let more = self.step < FURTHER && _mm_movemask_ps(asks) & active != 0;
                let ends = (_mm_set1_ps(INSIDE), _mm_set1_ps(OUTSIDE));
                let new = if self.step == 0 {
                    let moved = hold(_mm_mul_ps(part, shift), _mm_sub_ps(zero, held), held);
                    hold(_mm_add_ps(value, _mm_mul_ps(moved, facing)), ends.0, ends.1)
                } else {
                    let take = _mm_add_ps(left, one);
                    let stays = _mm_or_ps(
                        _mm_cmple_ps(take, zero),
                        _mm_xor_ps(_mm_cmpgt_ps(far, zero), _mm_cmpgt_ps(shift, zero)),
                    );
                    // `take.min(1.0) * far.signum()`
                    let sign = _mm_or_ps(_mm_and_ps(_mm_set1_ps(-0.0), far), one);
                    let taken = _mm_mul_ps(_mm_mul_ps(_mm_min_ps(take, one), sign), facing);
                    choose(stays, value, hold(_mm_add_ps(value, taken), ends.0, ends.1))
                };
                let same = _mm_cmpeq_epi32(_mm_castps_si128(new), _mm_castps_si128(value));
                let changed = !_mm_movemask_ps(_mm_castsi128_ps(same)) & active;
                let mut out = [0.0_f32; 4];
                _mm_storeu_ps(out.as_mut_ptr(), new);
                (out, changed, more)
            }
        }
    }

    /// [`times_itself`] for four, `most` the greatest of the counts.
    #[inline(always)]
    fn times_itself_four(value: __m128, count: __m128i, most: usize) -> __m128 {
        // SAFETY: SSE2.
        unsafe {
            let one = _mm_set1_ps(1.0);
            let (mut product, mut power, mut bit) = (one, value, 1);
            loop {
                let bits = _mm_set1_epi32(bit);
                let set = _mm_castsi128_ps(_mm_cmpeq_epi32(_mm_and_si128(count, bits), bits));
                product = choose(set, _mm_mul_ps(product, power), product);
                bit <<= 1;
                if bit as usize > most {
                    return product;
                }
                power = _mm_mul_ps(power, power);
            }
        }
    }
}

/// `value` times itself `count` times, by squares: the order written down
/// here, as `f32::powi` does not say its own, so that four at a time comes
/// to the same bits.
#[inline]
fn times_itself(value: f32, count: u32) -> f32 {
    let (mut product, mut power, mut left) = (1.0, value, count);
    loop {
        if left & 1 != 0 {
            product *= power;
        }
        left >>= 1;
        if left == 0 {
            return product;
        }
        power *= power;
    }
}

/// Where a voxel is in its brick.
#[inline]
fn place(voxel: IVec3) -> usize {
    let local = voxel & IVec3::splat(BRICK_DIM as i32 - 1);
    brick_index(local.x as usize, local.y as usize, local.z as usize)
}

/// Where the move leaves a voxel near nought with no crossing beside it, it
/// holds its side's half voxel instead (`reach/tidy.rs`): looked for at each
/// voxel the move leaves near nought, and beside each it takes across. With
/// a group's stamps moved at once, a plate two voxels thick under 99 stamps
/// in one frame was left with more such voxels than the same stamps left one
/// at a time (237 against 226, `frame_tests.rs`).
///
/// A push is by a voxel's own value and which side its neighbours are on,
/// and leaves its own side as it was, so no push hangs on another and they
/// are made in any order. So most are made here, with the brick's own: a
/// voxel whose neighbours are all of the brick, or out of the move's box and
/// left as they are. The few that another brick's changes may decide are
/// left in `worked.beside`.
fn push_out(
    region: &mut FieldRegion,
    (from, to): (IVec3, IVec3),
    (lo, hi): (IVec3, IVec3),
    worked: &mut Worked,
) {
    if worked.changes.is_empty() {
        return;
    }
    let within =
        |voxel: IVec3, (lo, hi): (IVec3, IVec3)| voxel.cmpge(lo).all() && voxel.cmple(hi).all();
    let origin = BrickCoord::containing(from).origin();
    let (low, size, field) = region.layout_mut();
    let (row, plane) = (size.x as usize, (size.x * size.y) as usize);
    let index = |voxel: IVec3| {
        let local = voxel - low;
        local.x as usize + local.y as usize * row + local.z as usize * plane
    };
    let dim = BRICK_DIM as i32;
    let mut looked = Vec::new();
    for &(at, new) in &worked.changes {
        let at = at as i32;
        let voxel = origin + IVec3::new(at % dim, at / dim % dim, at / (dim * dim));
        let was = std::mem::replace(&mut field[index(voxel)], new);
        if new.abs() < tidy::NEAR {
            looked.push(voxel);
        }
        if inside(was) != inside(new) {
            looked
                .extend(SIX.map(|side| voxel + side).into_iter().filter(|&v| within(v, (lo, hi))));
        }
    }
    for voxel in looked {
        if !within(voxel, (from, to)) {
            worked.beside.push(voxel);
            continue;
        }
        let value = field[index(voxel)];
        if value.abs() >= tidy::NEAR {
            continue;
        }
        // A neighbour in the box and in another brick may be changed there.
        let known = |beside: IVec3| within(beside, (from, to)) || !within(beside, (lo, hi));
        let beside = SIX.map(|side| voxel + side);
        let across = |&beside: &IVec3| inside(field[index(beside)]) != inside(value);
        if beside.iter().filter(|&&beside| known(beside)).any(across) {
            continue;
        }
        if !beside.into_iter().all(known) {
            worked.beside.push(voxel);
            continue;
        }
        if let Some(pushed) = tidy::pushed_out(value, beside.map(|beside| field[index(beside)])) {
            field[index(voxel)] = pushed;
            put(&mut worked.changes, place(voxel) as u16, pushed);
        }
    }
}

/// The pushes of [`push_out`] that hang on more than one brick's changes:
/// of the voxels `beside`, with what all the bricks are to hold known.
pub(super) fn push_out_beside(read: &Volume, beside: Vec<IVec3>, changes: &mut Changes) {
    for voxel in beside {
        let at = |voxel: IVec3| {
            let brick = BrickCoord::containing(voxel);
            let list = changes.get(&brick.0);
            let index = place(voxel) as u16;
            let changed = list.and_then(|list| {
                let found = list.binary_search_by_key(&index, |&(place, _)| place).ok()?;
                Some(list[found].1)
            });
            changed.unwrap_or_else(|| read.sample_voxel(voxel))
        };
        if let Some(value) = tidy::pushed_out_at(at, voxel) {
            let list = changes.entry(BrickCoord::containing(voxel).0).or_default();
            put(list, place(voxel) as u16, value);
        }
    }
}

/// Have the voxel at `index` hold `value`, in a brick's changes.
fn put(changes: &mut Vec<(u16, f32)>, index: u16, value: f32) {
    match changes.binary_search_by_key(&index, |&(place, _)| place) {
        Ok(found) => changes[found].1 = value,
        Err(place) => changes.insert(place, (index, value)),
    }
}

/// Which `count` voxels of a row of `field` from `begin` can move, a bit
/// each: those not at an end of the band with all six neighbours, which are
/// `row` and `plane` apart.
fn unsettled(field: &[f32], begin: usize, (row, plane): (usize, usize), count: usize) -> u32 {
    let side = |from: usize| &field[from..from + count];
    let own = side(begin);
    let six = [
        side(begin - 1),
        side(begin + 1),
        side(begin - row),
        side(begin + row),
        side(begin - plane),
        side(begin + plane),
    ];
    let mut moving = 0;
    #[allow(unused_mut)]
    let mut at = 0;
    #[cfg(target_arch = "x86_64")]
    while at + 4 <= count {
        use std::arch::x86_64::*;
        // SAFETY: SSE2, and loads of four of `count` from `at`, which are
        // no more than it has.
        let settled = unsafe {
            let value = _mm_loadu_ps(own.as_ptr().add(at));
            let ends = _mm_or_ps(
                _mm_cmpeq_ps(value, _mm_set1_ps(INSIDE)),
                _mm_cmpeq_ps(value, _mm_set1_ps(OUTSIDE)),
            );
            _mm_movemask_ps(six.iter().fold(ends, |settled, side| {
                let beside = _mm_loadu_ps(side.as_ptr().add(at));
                _mm_and_ps(settled, _mm_cmpeq_ps(beside, value))
            }))
        };
        moving |= (!settled as u32 & 15) << at;
        at += 4;
    }
    for at in at..count {
        let value = own[at];
        let settled =
            (value == INSIDE || value == OUTSIDE) && six.iter().all(|side| side[at] == value);
        moving |= u32::from(!settled) << at;
    }
    moving
}

#[cfg(test)]
#[path = "wider_tests.rs"]
mod tests;
