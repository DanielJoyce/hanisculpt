// SPDX-License-Identifier: AGPL-3.0-only

//! The steps a read of the blurred copy is made of, four voxels at a time.
//!
//! Each is the step its one-voxel form makes, in its order, done to four
//! numbers where that does it to one: an addition, a multiplication, a
//! division and a square root come to the same bits four at a time as one
//! at a time (`brush/runs.rs` has the same rule, and the tests of both hold
//! the two forms to each other). A stamp's write
//! ([`super::Further::write_four`]) and the wider move at a frame's end
//! (`frame/wider.rs`) are both made of them.
//!
//! Safe to call: SSE2 is part of x86-64, so the `unsafe` in each asks
//! nothing of the caller.

use std::arch::x86_64::*;

use glam::IVec3;

use super::FLAT;

/// `mask ? yes : no`
#[inline(always)]
pub(super) fn choose(mask: __m128, yes: __m128, no: __m128) -> __m128 {
    // SAFETY: SSE2.
    unsafe { _mm_or_ps(_mm_and_ps(mask, yes), _mm_andnot_ps(mask, no)) }
}

/// `if v < low { low } else if v > high { high } else { v }`, which is
/// `f32::clamp` too.
#[inline(always)]
pub(super) fn hold(v: __m128, low: __m128, high: __m128) -> __m128 {
    // SAFETY: SSE2.
    unsafe { choose(_mm_cmplt_ps(v, low), low, choose(_mm_cmpgt_ps(v, high), high, v)) }
}

/// [`super::mix`]: `a * (1 - share) + b * share`.
#[inline(always)]
pub(super) fn mix_four(a: __m128, b: __m128, share: __m128) -> __m128 {
    // SAFETY: SSE2.
    unsafe { _mm_add_ps(_mm_mul_ps(a, _mm_sub_ps(_mm_set1_ps(1.0), share)), _mm_mul_ps(b, share)) }
}

/// [`super::shift_of`].
#[inline(always)]
pub(super) fn shift_of_four([blurred, slope]: [__m128; 2]) -> __m128 {
    // SAFETY: SSE2.
    unsafe {
        let flat = _mm_set1_ps(FLAT);
        _mm_div_ps(blurred, choose(_mm_cmplt_ps(slope, flat), flat, slope))
    }
}

/// `x * x + y * y + z * z`, in that order.
#[inline(always)]
pub(super) fn squared_four([x, y, z]: [__m128; 3]) -> __m128 {
    // SAFETY: SSE2.
    unsafe { _mm_add_ps(_mm_add_ps(_mm_mul_ps(x, x), _mm_mul_ps(y, y)), _mm_mul_ps(z, z)) }
}

/// The points of the surface below four voxels, in voxels, and the lanes
/// that have one, as a mask and as bits.
pub(super) struct Feet {
    pub(super) foot: [__m128; 3],
    pub(super) reaching: __m128,
    pub(super) active: i32,
}

impl Feet {
    /// The feet of four voxels along X from `first` holding `value` among
    /// their `six` neighbours, of those whose bit is set in `lanes` and not
    /// in `settled` and where the field has a way it faces; nothing where
    /// there are none.
    #[inline(always)]
    pub(super) fn below(
        six: [__m128; 6],
        first: IVec3,
        value: __m128,
        settled: __m128,
        lanes: i32,
    ) -> Option<Feet> {
        // SAFETY: SSE2.
        unsafe {
            let [up_x, down_x, up_y, down_y, up_z, down_z] = six;
            let across =
                [_mm_sub_ps(up_x, down_x), _mm_sub_ps(up_y, down_y), _mm_sub_ps(up_z, down_z)];
            let inverse = _mm_div_ps(_mm_set1_ps(1.0), _mm_sqrt_ps(squared_four(across)));
            let finite =
                _mm_cmplt_ps(_mm_andnot_ps(_mm_set1_ps(-0.0), inverse), _mm_set1_ps(f32::INFINITY));
            let faces = _mm_and_ps(finite, _mm_cmpgt_ps(inverse, _mm_setzero_ps()));
            let reaching = _mm_andnot_ps(settled, faces);
            let active = _mm_movemask_ps(reaching) & lanes;
            if active == 0 {
                return None;
            }
            let voxel = voxels_four(first);
            let foot = std::array::from_fn(|axis| {
                _mm_sub_ps(voxel[axis], _mm_mul_ps(_mm_mul_ps(across[axis], inverse), value))
            });
            Some(Feet { foot, reaching, active })
        }
    }
}

/// Four voxels along X from `first`, as numbers.
#[inline(always)]
pub(super) fn voxels_four(first: IVec3) -> [__m128; 3] {
    // SAFETY: SSE2.
    unsafe {
        [
            _mm_cvtepi32_ps(_mm_setr_epi32(first.x, first.x + 1, first.x + 2, first.x + 3)),
            _mm_set1_ps(first.y as f32),
            _mm_set1_ps(first.z as f32),
        ]
    }
}

/// Where four points fall among a copy's cells: the first of the eight
/// cells each is read between, the share of the way on to the next along
/// each axis, and whether the eight are the same for all four.
pub(super) struct Places {
    pub(super) index: [i32; 4],
    pub(super) share: [__m128; 3],
    pub(super) same: bool,
}

impl Places {
    /// One lane's shares, each in all four.
    #[inline(always)]
    pub(super) fn shares_of(&self, lane: usize) -> [__m128; 3] {
        // SAFETY: SSE2.
        self.share.map(|share| unsafe {
            match lane {
                0 => _mm_shuffle_ps::<0x00>(share, share),
                1 => _mm_shuffle_ps::<0x55>(share, share),
                2 => _mm_shuffle_ps::<0xaa>(share, share),
                _ => _mm_shuffle_ps::<0xff>(share, share),
            }
        })
    }
}
