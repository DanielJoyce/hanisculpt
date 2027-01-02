// SPDX-License-Identifier: AGPL-3.0-only

//! The one rule for how hard a stamp bites (issue 430): asked by every writer
//! that weighs a stamp by its strength, and by Smooth all over at a pressure
//! of 1.

/// How hard a stamp bites: its brush's strength times its pressure, held to
/// `0..=1`, and nothing for a number that is not one.
///
/// Nothing the application sends goes past 1 (the slider stops at 0.80 and
/// the pressure at 1; Move's own strength is 1 and the mask's at most 1);
/// a weight past 1 is past what a stamp may do (the head of `brush.rs`).
#[inline]
pub(crate) fn gain(strength: f32, pressure: f32) -> f32 {
    let gain = strength * pressure;
    // `clamp` keeps a NaN: one comes out as nothing here.
    if gain.is_nan() { 0.0 } else { gain.clamp(0.0, 1.0) }
}
