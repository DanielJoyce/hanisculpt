// SPDX-License-Identifier: AGPL-3.0-only

//! What is so of a number wherever it is met: the least and the most it can
//! be, the step of its slider, its unit and how it is written (issue 444).
//!
//! Written once a number, beside what the number is of, and asked by every
//! surface that shows it ([`super::number`] takes nothing else), by
//! `Hani::update`, which holds to it a value from any sender
//! ([`Spec::held`]), by the drags and the keys (`app/takes.rs`), and by what
//! reads the number from a file.
//!
//! **Like quantities have one step**, which is why the makers below are
//! named for quantities and give it: a share goes by hundredths, a length by
//! twentieths of a millimetre, an angle by whole degrees, a multiple by
//! twentieths. [`Spec::step`] is for the number that has a reason to go by
//! another, said where it is.

use std::ops::RangeInclusive;

use super::Unit;

/// A number's range, step, unit and how it is written. See the module's
/// heading.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spec {
    least: f32,
    most: f32,
    step: f32,
    unit: Unit,
    /// How many places of decimals it is written to.
    places: usize,
    /// Whether one above nothing is written with its sign.
    signed: bool,
    /// The value that is written as a word, and the word.
    word: Option<(f32, &'static str)>,
    /// Whether [`Spec::step`] set its step, for the test that holds each such
    /// number to its list.
    #[cfg(test)]
    by_another: bool,
}

impl Spec {
    /// A share of something, or a weight: hundredths, to two places.
    pub const fn share(range: RangeInclusive<f32>) -> Self {
        Self {
            least: *range.start(),
            most: *range.end(),
            step: 0.01,
            unit: Unit::NONE,
            places: 2,
            signed: false,
            word: None,
            #[cfg(test)]
            by_another: false,
        }
    }

    /// A share shown and read in hundredths, to the whole one: 0.5 is `50%`,
    /// and "50" typed is 0.5.
    pub const fn percent(range: RangeInclusive<f32>) -> Self {
        Self { unit: Unit::PERCENT, places: 0, ..Self::share(range) }
    }

    /// A length in millimetres: twentieths, to two places.
    pub const fn millimetres(range: RangeInclusive<f32>) -> Self {
        Self { step: 0.05, ..Self::share(range) }.unit(" mm")
    }

    /// An angle in degrees: whole ones.
    pub const fn degrees(range: RangeInclusive<f32>) -> Self {
        Self::whole(range).unit("°")
    }

    /// A number of times, shown as `x 1.50` and read with the sign or
    /// without: twentieths.
    pub const fn times(range: RangeInclusive<f32>) -> Self {
        let unit = Unit { before: "x ", ..Unit::NONE };
        Self { step: 0.05, unit, ..Self::share(range) }
    }

    /// A count, or anything else that goes by ones.
    pub const fn whole(range: RangeInclusive<f32>) -> Self {
        Self { step: 1.0, places: 0, ..Self::share(range) }
    }

    /// With another step than its quantity's, and `places` to show it in.
    /// Typing is not held to a step.
    pub const fn step(self, step: f32, places: usize) -> Self {
        Self {
            step,
            places,
            #[cfg(test)]
            by_another: true,
            ..self
        }
    }

    /// With the unit its field shows after the number and reads after one
    /// typed, and the space before it if it has one: `" mm"`, `"%"`.
    pub const fn unit(self, after: &'static str) -> Self {
        Self { unit: Unit { after, ..Unit::NONE }, ..self }
    }

    /// Written with its sign above nothing too: +0.30, out, and -0.30, in.
    pub const fn signed(self) -> Self {
        Self { signed: true, ..self }
    }

    /// Written as `word`, with no unit, where it is just `at`: a sag of
    /// nothing is "none".
    pub const fn word(self, at: f32, word: &'static str) -> Self {
        Self { word: Some((at, word)), ..self }
    }

    /// The same number counted in another measure, `each` of it to one of
    /// this: voxels as millimetres. Its unit is said after.
    pub fn scaled(self, each: f32) -> Self {
        Self { least: self.least * each, most: self.most * each, step: self.step * each, ..self }
    }

    /// The least it can be, and the most.
    pub const fn range(&self) -> RangeInclusive<f32> {
        self.least..=self.most
    }

    pub const fn least(&self) -> f32 {
        self.least
    }

    pub const fn most(&self) -> f32 {
        self.most
    }

    /// `value` as the number can be: held to the range, and nothing, or
    /// what is nearest to it, for what is no number. (`f32::clamp` hands a
    /// NaN on, and one in a brush is one in every voxel it touches.)
    pub fn held(&self, value: f32) -> f32 {
        let value = if value.is_nan() { 0.0 } else { value };
        // Not `clamp`, which panics where a range that follows the voxel
        // has its ends crossed.
        value.min(self.most).max(self.least)
    }

    pub(super) const fn by(&self) -> f32 {
        self.step
    }

    pub(super) const fn read_by(&self) -> Unit {
        self.unit
    }

    /// How `value` is written in its field, without its unit.
    pub(super) fn written(&self, value: f32) -> String {
        if let Some((at, word)) = self.word
            && value == at
        {
            return word.to_string();
        }
        let (value, places) = (value * self.unit.per, self.places);
        if self.signed { format!("{value:+.places$}") } else { format!("{value:.places$}") }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// The numbers that go by another step than their quantity's, each for
    /// the reason said where its spec is.
    const BY_ANOTHER_STEP: &[&str] = &[
        "add.blend",
        "autosave.every",
        "boolean.soft",
        "mask.feather",
        "mask.amount",
        "paint.sparkle",
        "paints.runs_out",
        "reference.across",
        "reference.depth",
        "reference.up",
        "reference.width",
        "spacemouse.stale_ms",
        "studio.dabs",
        "studio.stamp_along",
        "model.working_size",
    ];

    /// Every number any test draws goes by the step of its quantity, and a
    /// step of its slider changes what is written: one that does not is a
    /// slider that moves and a number that stands still.
    pub(in crate::ui) fn goes_by_its_quantity(key: &str, spec: &Spec) {
        let written = 10.0_f32.powi(-(spec.places as i32)) / spec.unit.per;
        assert!(spec.step > 0.999 * written, "a step of {key} is not seen: {spec:?}");
        let step = match (spec.unit.before, spec.unit.after) {
            ("", " mm") | ("x ", "") => 0.05,
            ("", "%") => 0.01,
            ("", "°") => 1.0,
            // A share, or a count of something: its maker's own step.
            _ => spec.step,
        };
        let its_own = spec.step == step && !spec.by_another;
        assert!(
            its_own || BY_ANOTHER_STEP.contains(&key),
            "{key} goes by {}, and not by its quantity's step: {spec:?}",
            spec.step
        );
    }

    /// Each maker's numbers as a field writes them.
    #[test]
    fn a_number_is_written_by_its_spec() {
        for (spec, value, written) in [
            (Spec::share(0.0..=1.0), 0.5, "0.50"),
            (Spec::percent(0.0..=1.0), 0.5, "50"),
            (Spec::millimetres(0.0..=9.0), 1.25, "1.25"),
            (Spec::degrees(-90.0..=90.0), -45.0, "-45"),
            (Spec::whole(0.0..=9.0).step(0.5, 1), 2.5, "2.5"),
            (Spec::share(-1.0..=1.0).signed(), 0.3, "+0.30"),
            (Spec::share(-1.0..=1.0).signed(), -0.3, "-0.30"),
            (Spec::share(0.0..=1.0).word(0.0, "none"), 0.0, "none"),
            (Spec::share(0.0..=1.0).word(0.0, "none"), 0.01, "0.01"),
        ] {
            assert_eq!(spec.written(value), written, "{spec:?}");
        }
    }

    /// What is no number is nothing, or the nearest the number has to it.
    #[test]
    fn what_is_no_number_is_held_to_nothing() {
        for (spec, nothing) in [
            (Spec::share(-1.0..=1.0), 0.0),
            (Spec::share(0.02..=0.8), 0.02),
            (Spec::share(-3.0..=-1.0), -1.0),
        ] {
            assert_eq!(spec.held(f32::NAN), nothing, "{spec:?}");
        }
    }

    /// Whatever is sent is held to the range, what is in it is left alone,
    /// and ends that have crossed are no panic.
    #[test]
    fn what_is_held_is_in_range() {
        let ends = [-100.0_f32, -2.5, 0.0, 0.3, 100.0];
        let beyond =
            [f32::NEG_INFINITY, f32::MIN, -0.0, 1.0e-40, 0.2, 7.0, f32::MAX, f32::INFINITY];
        for (least, most) in ends.into_iter().flat_map(|least| ends.map(|most| (least, most))) {
            let spec = Spec::share(least..=most);
            for value in ends.into_iter().chain(beyond).chain([f32::NAN]) {
                let held = spec.held(value);
                assert!(held >= least, "{value} held to {held} by {spec:?}");
                assert!(least > most || held <= most, "{value} held to {held} by {spec:?}");
                assert!(!spec.range().contains(&value) || held == value, "{value}: {held}");
            }
        }
    }
}
