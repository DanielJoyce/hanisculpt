// SPDX-License-Identifier: AGPL-3.0-only

//! More strength, or more pressure, never smooths less, and neither
//! changes how far the smoothing looks.
//!
//! The second review of pull request 250 found that more strength smoothed
//! less: under the brush the application opens with, three passes left a
//! ridge 2.92 voxels high at a strength of 0.5 and 4.74 at 0.8, and a brush
//! of 30 voxels cut a horn by 17.6 voxels at 0.3 and by 11.5 at 0.8. The
//! reach was the strength times the radius then. It is the radius's alone
//! now (the maintainer, 2026-12-01: "Strength should not affect area"), so
//! a stamp's target is the same at any strength and the stamp goes a share
//! of the way to it. Held here for a ridge, a horn, a bump and a step, each
//! over a range of sizes, of brushes and of pairs of gains, stamp by stamp
//! and by frames.

use super::*;
use crate::brush::{Brush, BrushDirection, BrushKind, BrushScratch, Stamp};
use crate::testing::float_in;

/// A form standing on flat ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Form {
    /// Half a cylinder of this radius lying along X.
    Ridge(f32),
    /// A cone of this radius at its foot and three times as high.
    Horn(f32),
    /// Half a ball of this radius.
    Bump(f32),
    /// The ground this much higher on one side of the stroke than the other.
    Step(f32),
}

impl Form {
    /// How high the form stands, in voxels.
    pub(super) fn height(self) -> f32 {
        match self {
            Form::Ridge(radius) | Form::Bump(radius) => radius,
            Form::Horn(radius) => 3.0 * radius,
            Form::Step(height) => height,
        }
    }

    /// The form's distance at `d` from its foot's middle, with the ground's.
    fn distance(self, d: Vec3) -> f32 {
        match self {
            Form::Ridge(radius) => d.y.min(Vec3::new(0.0, d.y, d.z).length() - radius),
            Form::Bump(radius) => d.y.min(d.length() - radius),
            Form::Horn(radius) => {
                let slope = 1.0 / 3.0;
                let out = Vec3::new(d.x, 0.0, d.z).length();
                let cone = ((out - (3.0 * radius - d.y) * slope) / (1.0 + slope * slope).sqrt())
                    .max(-d.y)
                    .max(d.y - 3.0 * radius);
                d.y.min(cone)
            }
            // A cliff along X: its top is the ground of the far side.
            Form::Step(height) => (d.y - height).max(d.y.min(-d.z)).min(d.y),
        }
    }
}

/// Where the forms stand: off the lattice.
const FOOT: Vec3 = Vec3::new(64.3, 160.6, 64.1);

/// Ground deep and wide enough for a brush of `radius` voxels to see
/// nothing of its end, with `form` on it.
pub(super) fn ground_with(form: Form, radius: f32) -> Volume {
    let mut volume = Volume::new(1.0);
    let deep = 2.5 * radius + 8.0;
    let wide = 4.5 * radius + 12.0;
    let high = form.height() + 8.0;
    let (lo, hi) =
        volume.voxel_bounds(FOOT - Vec3::new(wide, deep, wide), FOOT + Vec3::new(wide, high, wide));
    volume.edit_voxels(lo, hi, |_, position, _| {
        form.distance(position - FOOT).clamp(INSIDE, OUTSIDE)
    });
    volume.take_dirty(&mut Vec::new());
    volume
}

/// How high the surface is over the ground at `x`, `z` from the foot: its
/// highest crossing.
fn height_at(volume: &Volume, form: Form, x: f32, z: f32) -> f32 {
    let at = |y: f32| volume.sample_world(FOOT + Vec3::new(x, y, z));
    let mut high = form.height() + 4.0;
    while high > -12.0 && at(high - 0.5) > 0.0 {
        high -= 0.5;
    }
    let mut low = high - 0.5;
    for _ in 0..30 {
        let middle = 0.5 * (low + high);
        if at(middle) > 0.0 { high = middle } else { low = middle }
    }
    0.5 * (low + high)
}

impl Form {
    /// How far from its middle the form's foot reaches, in voxels.
    fn foot(self) -> f32 {
        match self {
            Form::Ridge(radius) | Form::Bump(radius) | Form::Horn(radius) => radius,
            Form::Step(_) => 0.0,
        }
    }
}

/// How high the ground beside the form is: the mean of it eight voxels
/// past the form's foot on either side of the stroke.
pub(super) fn ground_beside(volume: &Volume, form: Form) -> f32 {
    let aside = form.foot() + 8.0;
    0.5 * (height_at(volume, form, 0.0, aside) + height_at(volume, form, 0.0, -aside))
}

/// How tall the form stands over the ground beside it: its top, or for a
/// step how much higher the ground is two voxels one side of its edge than
/// the other.
pub(super) fn standing(volume: &Volume, form: Form) -> f32 {
    match form {
        Form::Step(_) => height_at(volume, form, 0.0, 2.0) - height_at(volume, form, 0.0, -2.0),
        _ => {
            let mut top = f32::MIN;
            for x in -1..=1 {
                for z in -1..=1 {
                    top = top.max(height_at(volume, form, x as f32, z as f32));
                }
            }
            top - ground_beside(volume, form)
        }
    }
}

/// Passes of a Smooth of `radius` voxels over the form, along X, a stamp
/// each quarter radius, at the form's half height: at `strength` and
/// `pressure`, by frames of two stamps as the application lays them or
/// stamp by stamp.
pub(super) fn smoothed_over(
    start: &Volume,
    form: Form,
    radius: f32,
    (strength, pressure): (f32, f32),
    frames: bool,
    passes: usize,
) -> Volume {
    let mut volume = start.shape_only();
    let brush = Brush { kind: BrushKind::Smooth, radius, strength, ..Brush::default() };
    let mut scratch = BrushScratch::new();
    scratch.smooth_by_frames(frames);
    let steps = 8;
    for pass in 0..passes {
        for step in -steps..=steps {
            let at = FOOT
                + Vec3::new(step as f32 * radius / 4.0, 0.5 * form.height(), pass as f32 * 0.7);
            let stamp = Stamp::new(at, Vec3::Y, BrushDirection::Add).with_pressure(pressure);
            brush.apply(&mut volume, &stamp, &mut scratch);
            if frames && step % 2 == 0 {
                scratch.finish_frame(&mut volume);
            }
        }
        scratch.finish_frame(&mut volume);
    }
    volume
}

/// A flat wall `thick` voxels through, wide enough for a brush of `radius`.
fn wall(thick: f32, radius: f32) -> Volume {
    let mut volume = Volume::new(1.0);
    let wide = 4.5 * radius + 12.0;
    let (lo, hi) =
        volume.voxel_bounds(FOOT - Vec3::new(wide, 30.0, wide), FOOT + Vec3::new(wide, 30.0, wide));
    volume.edit_voxels(lo, hi, |_, position, _| {
        ((position - FOOT).y.abs() - 0.5 * thick).clamp(INSIDE, OUTSIDE)
    });
    volume.take_dirty(&mut Vec::new());
    volume
}

/// How thick the wall is at its thinnest under the stroke's middle.
fn thinnest(volume: &Volume) -> f32 {
    let mut least = f32::MAX;
    for x in -8..=8 {
        for z in -4..=4 {
            let through = (-200..=200)
                .filter(|&y| {
                    let at = FOOT + Vec3::new(x as f32 * 1.3, y as f32 * 0.1, z as f32 * 1.3);
                    volume.sample_world(at) < 0.0
                })
                .count();
            least = least.min(through as f32 * 0.1);
        }
    }
    least
}

/// The review's two: under the brush the application opens with, three
/// passes left a ridge of 6 voxels taller at a strength of 0.8 than at 0.5
/// (4.74 against 2.92), and a brush of 30 cut a horn less at 0.8 than at
/// 0.3 (by 11.5 against 17.6). Those stood on a plate of eight voxels with
/// nothing under it. Here on ground that is ground all the way down, where
/// the ridge now stands 3.12 against 5.49 and the horn 0.42 against 7.24
/// (measured, stamp by stamp; by frames 3.03 against 5.48 and 0.41 against
/// 7.35). The code before round six passes this too: on such ground its
/// ridge came down further for more strength, and what it got wrong there
/// was the horn at other strengths, which the property test below and
/// `standing_table` hold.
#[test]
fn the_reviews_ridge_and_horn_come_down_further_for_more_strength() {
    // Stamp by stamp only under the small brush: the large one so was two
    // fifths of this test's cost.
    for (form, radius, less, more, ways) in [
        (Form::Ridge(6.0), 12.0, 0.5, 0.8, &[false, true][..]),
        (Form::Horn(8.0), 30.0, 0.3, 0.8, &[true]),
    ] {
        let start = ground_with(form, radius);
        for &frames in ways {
            let stands = |strength: f32| {
                standing(&smoothed_over(&start, form, radius, (strength, 1.0), frames, 3), form)
            };
            let (gentle, strong) = (stands(less), stands(more));
            assert!(
                strong <= gentle + 0.05,
                "{form:?} under a brush of {radius}, frames {frames}: {strong} at {more}, \
                 {gentle} at {less}"
            );
            assert!(strong < standing(&start, form) - 2.0, "{form:?} at {more} stands {strong}");
        }
    }
}

/// A lighter touch never smooths more: a pen at 0.1, 0.2 and 0.3 of a
/// big brush's 0.8. Three light passes of a brush of 100 at 0.1 changed the
/// surface by 14.38 voxels and at 0.3 by 5.48 in the review, whose forms
/// stood on a plate of eight voxels; on ground all the way down the code
/// before round six passes this too.
#[test]
fn a_lighter_touch_never_smooths_more() {
    let radius = 20.0;
    for form in [Form::Ridge(6.0), Form::Horn(4.0)] {
        let start = ground_with(form, radius);
        let (mut was_standing, mut was_changed) = (f32::MAX, 0.0_f32);
        for pressure in [0.1, 0.2, 0.3] {
            let after = smoothed_over(&start, form, radius, (0.8, pressure), true, 3);
            let now = standing(&after, form);
            // The most the surface moved anywhere near the form.
            let mut changed: f32 = 0.0;
            for x in -10..=10 {
                for z in -10..=10 {
                    let (x, z) = (x as f32 * 1.7, z as f32 * 1.7);
                    changed = changed
                        .max((height_at(&after, form, x, z) - height_at(&start, form, x, z)).abs());
                }
            }
            assert!(
                now <= was_standing + 0.05,
                "{form:?} at a pressure of {pressure} stands {now}, and {was_standing} lighter"
            );
            assert!(
                changed >= was_changed - 0.05,
                "{form:?} at a pressure of {pressure} moved {changed}, and {was_changed} lighter"
            );
            (was_standing, was_changed) = (now, changed);
        }
    }
}

/// Not a test: what passes of Smooth leave of a flat wall, by frames of two
/// stamps a quarter of the radius apart, as the application lays them. A
/// blur does not know a wall from a ridge, and a wall thin beside the
/// brush's reach wears away under it as a ridge does: nothing keeps it now
/// (`walled` did, until 2026-12-01). `cargo test -p hani-core --lib
/// what_is_left_of_a_wall -- --ignored --nocapture`.
#[test]
#[ignore]
fn what_is_left_of_a_wall() {
    eprintln!("| wall | brush | strength | after 1 pass | 2 | 4 | 8 |");
    for (thick, radius) in
        [(4.0, 8.0), (8.0, 8.0), (8.0, 12.0), (8.0, 30.0), (12.0, 12.0), (12.0, 30.0), (24.0, 30.0)]
    {
        let start = wall(thick, radius);
        for strength in [0.4, 0.8] {
            let mut volume = start.shape_only();
            let brush = Brush { kind: BrushKind::Smooth, radius, strength, ..Brush::default() };
            let mut scratch = BrushScratch::new();
            scratch.smooth_by_frames(true);
            let mut line = format!("| {thick} | {radius} | {strength} |");
            for pass in 0..8 {
                for step in -10..=10 {
                    let at = FOOT + Vec3::new(step as f32 * radius / 4.0, 0.5 * thick, pass as f32);
                    brush.apply(
                        &mut volume,
                        &Stamp::new(at, Vec3::Y, BrushDirection::Add),
                        &mut scratch,
                    );
                    if step % 2 == 0 {
                        scratch.finish_frame(&mut volume);
                    }
                }
                scratch.finish_frame(&mut volume);
                if [0, 1, 3, 7].contains(&pass) {
                    line += &format!(" {:.1} |", thinnest(&volume));
                }
            }
            eprintln!("{line}");
        }
    }
}

/// The maintainer's "Strength should not affect area": of one stamp at two
/// strengths, the stronger moves no voxel the weaker left alone but by a
/// fiftieth of a voxel, moves none by less than the weaker did but by a tenth of a
/// voxel, and moves them all by more, taken together: twice as much at three
/// times the strength. Until issue 274 each voxel's move was the strength's
/// share of one way to go, to 1e-4 of a voxel. It is not now: the wider move
/// is worked out from what the stamp's own blend left, and its further
/// steps from what the step before left, so a stronger stamp has less left
/// to go. Measured, 2026-12-24: 0.062 of a voxel short at the worst (the
/// horn), and 2.6 to 2.9 times as far in all; one voxel, under the bump,
/// 0.005 moved by the stronger alone.
#[test]
fn a_stamps_strength_is_how_far_it_goes_and_not_where() {
    for (form, radius) in
        [(Form::Ridge(4.0), 12.0), (Form::Horn(3.0), 20.0), (Form::Bump(6.0), 30.0)]
    {
        let start = ground_with(form, radius);
        let at = FOOT + Vec3::new(1.3, 0.5 * form.height(), -0.7);
        let dab = |strength: f32| {
            let mut volume = start.shape_only();
            let brush = Brush { kind: BrushKind::Smooth, radius, strength, ..Brush::default() };
            brush.apply(
                &mut volume,
                &Stamp::new(at, Vec3::Y, BrushDirection::Add),
                &mut BrushScratch::new(),
            );
            volume
        };
        let (less, more) = (0.25_f32, 0.75_f32);
        let (gentle, strong) = (dab(less), dab(more));
        let reach = IVec3::splat((1.5 * radius) as i32 + 3);
        let middle = at.round().as_ivec3();
        let (mut moved, mut alone, mut short): (usize, f32, f32) = (0, 0.0, 0.0);
        let (mut all_gentle, mut all_strong) = (0.0_f64, 0.0_f64);
        for z in (middle - reach).z..=(middle + reach).z {
            for y in (middle - reach).y..=(middle + reach).y {
                for x in (middle - reach).x..=(middle + reach).x {
                    let voxel = IVec3::new(x, y, z);
                    let was = start.sample_voxel(voxel);
                    let (a, b) = (gentle.sample_voxel(voxel), strong.sample_voxel(voxel));
                    if [a, b].iter().any(|&now| now <= INSIDE || now >= OUTSIDE) {
                        continue;
                    }
                    moved += usize::from(b != was);
                    if a == was {
                        alone = alone.max((b - was).abs());
                    }
                    short = short.max((a - was).abs() - (b - was).abs());
                    all_gentle += f64::from((a - was).abs());
                    all_strong += f64::from((b - was).abs());
                }
            }
        }
        assert!(moved > 500, "{form:?}: only {moved} voxels moved");
        assert!(alone < 0.02, "{form:?}: {less} left alone what {more} moved by {alone}");
        assert!(short < 0.1, "{form:?}: {more} moved a voxel {short} less than {less} did");
        assert!(
            all_strong > 2.0 * all_gentle,
            "{form:?}: {all_strong} moved in all at {more}, {all_gentle} at {less}"
        );
    }
}

fn a_form() -> impl proptest::strategy::Strategy<Value = Form> {
    use proptest::prelude::*;
    prop_oneof![
        (2.0_f32..=7.0).prop_map(Form::Ridge),
        (2.0_f32..=6.0).prop_map(Form::Horn),
        (2.0_f32..=7.0).prop_map(Form::Bump),
        (2.0_f32..=6.0).prop_map(Form::Step),
    ]
}

/// The rule of [`more_gain_never_leaves_a_form_standing_taller`], of one form
/// and two gains.
fn stands_no_taller(
    form: Form,
    radius: f32,
    (one, other): (f32, f32),
    by_pressure: bool,
    frames: bool,
) -> proptest::test_runner::TestCaseResult {
    let (less, more) = if one < other { (one, other) } else { (other, one) };
    let start = ground_with(form, radius);
    let stands = |gain: f32| {
        let pressing = if by_pressure { (1.0, gain) } else { (gain, 1.0) };
        standing(&smoothed_over(&start, form, radius, pressing, frames, 2), form)
    };
    let (gentle, strong) = (stands(less), stands(more));
    proptest::prop_assert!(
        strong <= gentle + 0.05,
        "{:?} under a brush of {}: {} at {}, {} at {}",
        form,
        radius,
        strong,
        more,
        gentle,
        less
    );
    Ok(())
}

proptest::proptest! {
    // Few and no large brush: a case is four passes, and its cost goes as the
    // cube of the radius (issue 650). A brush of 30 is above.
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(10))]

    /// For any of the forms, any brush and any two gains, the form stands
    /// no taller after two passes at the greater than at the less, by more
    /// than a twentieth of a voxel: whether the gain is the strength or the
    /// pen's pressure, stamp by stamp or by frames.
    #[test]
    fn more_gain_never_leaves_a_form_standing_taller(
        form in a_form(),
        radius in 4.0_f32..=20.0,
        one in float_in(0.05..=1.0),
        other in float_in(0.05..=1.0),
        by_pressure in proptest::bool::ANY,
        frames in proptest::bool::ANY,
    ) {
        stands_no_taller(form, radius, (one, other), by_pressure, frames)?;
    }
}

/// The case that pull request 250 recorded: a thin horn under a brush larger
/// than the property draws now, two strengths far apart.
#[test]
fn a_thin_horn_stands_no_taller_for_more_strength() {
    stands_no_taller(Form::Horn(2.0), 27.04002, (0.9974616, 0.6165287), false, false).unwrap();
}

/// Not a test: how tall each form stands after two passes of Smooth, by the
/// gain. `cargo test -p hani-core --lib standing_table -- --ignored
/// --nocapture`, with `HANI_RADII` for other radii than its four (`8,16`), and
/// `HANI_FRAMES` set to anything to smooth by frames.
#[test]
#[ignore]
fn standing_table() {
    let radii: Vec<f32> = std::env::var("HANI_RADII")
        .ok()
        .map(|list| list.split(',').map(|radius| radius.parse().expect("a radius")).collect())
        .unwrap_or(vec![6.0, 12.0, 20.0, 30.0]);
    let frames = std::env::var_os("HANI_FRAMES").is_some();
    let gains =
        [0.1_f32, 0.15, 0.2, 0.25, 0.3, 0.35, 0.4, 0.45, 0.5, 0.55, 0.6, 0.7, 0.8, 0.9, 1.0];
    let forms = [
        Form::Ridge(3.0),
        Form::Ridge(6.0),
        Form::Horn(2.0),
        Form::Horn(4.0),
        Form::Horn(8.0),
        Form::Bump(3.0),
        Form::Bump(6.0),
        Form::Step(3.0),
        Form::Step(6.0),
    ];
    for radius in radii {
        for form in forms {
            let start = ground_with(form, radius);
            let mut line = format!("| {form:?} | {radius} | {:.2} |", standing(&start, form));
            let mut was = f32::MAX;
            let (mut worst, mut drift): (f32, f32) = (0.0, 0.0);
            for gain in gains {
                let after = smoothed_over(&start, form, radius, (gain, 1.0), frames, 2);
                let now = standing(&after, form);
                worst = worst.max(now - was);
                was = was.min(now);
                let ground = ground_beside(&after, form);
                if ground.abs() > drift.abs() {
                    drift = ground;
                }
                line += &format!(" {now:.2} |");
            }
            eprintln!("{line} worst rise {worst:.3}, the ground moved {drift:.3} at most");
        }
    }
}
