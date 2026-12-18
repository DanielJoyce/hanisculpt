// SPDX-License-Identifier: AGPL-3.0-only

//! The tests of the falloff curves (`brush/falloff.rs`).

use super::*;

#[test]
fn every_falloff_curve_runs_from_one_to_zero_and_never_rises() {
    for curve in FalloffCurve::ALL {
        assert!((curve.weight(0.0) - 1.0).abs() < 1.0e-6, "{curve} is not 1 at the centre");
        assert_eq!(curve.weight(1.0), 0.0, "{curve} is not 0 at the rim");
        assert_eq!(curve.weight(2.5), 0.0, "{curve} leaks past the rim");

        let mut previous = f32::INFINITY;
        for step in 0..=100 {
            let value = curve.weight(step as f32 / 100.0);
            assert!(value <= previous + 1.0e-6, "{curve} rose at step {step}");
            assert!((0.0..=1.0).contains(&value), "{curve} left the unit range");
            previous = value;
        }
    }
}

#[test]
fn sharp_is_tighter_than_smooth_and_wide_is_broader() {
    let half = 0.5;
    assert!(FalloffCurve::Sharp.weight(half) < FalloffCurve::Smooth.weight(half));
    assert!(FalloffCurve::Wide.weight(half) > FalloffCurve::Smooth.weight(half));
}
