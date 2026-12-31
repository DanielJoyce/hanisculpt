// SPDX-License-Identifier: AGPL-3.0-only

//! What the status line says when a tool did nothing, a row cannot go where
//! it is dragged, or a picture is no map and no tip.
//!
//! The engine refuses with a type and has no words for it
//! (`docs/guidelines/core.md`); these are the words, a function for each
//! type, after what the tool says was not done (issue 463).

use hani_core::DropRefusal;
use hani_core::brush::alpha::AlphaError;
use hani_core::extract::ExtractError;
use hani_core::form::FormError;
use hani_core::part::coupon::CouponError;
use hani_core::revolve::RevolveError;
use hani_core::shell::ShellError;
use hani_core::solid::MapError;

/// What a revolve asks for, before a line and after one that is none.
pub(super) const BESIDE_THE_AXIS: &str = "draw a line beside the axis";

pub(super) fn shell(why: ShellError) -> String {
    match why {
        ShellError::TooThin(mm) => format!("a wall thinner than {mm:.2} mm"),
        ShellError::Empty => "nothing to hollow".into(),
    }
}

pub(super) fn extract(why: ExtractError) -> String {
    match why {
        ExtractError::NothingMasked => "nothing is masked".into(),
        ExtractError::TooThin(mm) => format!("a plate thinner than {mm:.2} mm"),
    }
}

pub(super) fn revolve(why: RevolveError) -> &'static str {
    match why {
        RevolveError::TooShort => BESIDE_THE_AXIS,
        RevolveError::TooThin => "the line is too thin, or too close to the axis, to make a solid",
        RevolveError::CrossesAxis => "a closed line must stay on one side of the axis",
    }
}

pub(super) fn form(why: FormError) -> String {
    match why {
        FormError::NoSuchLevel => {
            "the model has no form at that detail size: try a smaller one".into()
        }
        FormError::TooFar { most_mm } => format!(
            "that is further than this detail size can carry: {most_mm:.2} mm at most, or choose \
             a larger detail size"
        ),
        FormError::NotFinite => "that is not a number".into(),
    }
}

/// Of a fit test for keys.
pub(super) fn coupon(why: CouponError) -> String {
    match why {
        CouponError::TooNarrow { voxel_mm } => format!(
            "that key is too narrow to cut at this detail: it needs a voxel of {voxel_mm:.2} mm \
             or finer"
        ),
    }
}

/// Of a row dragged in the outliner, after its name.
pub(super) fn drop_of(why: DropRefusal) -> &'static str {
    match why {
        DropRefusal::IntoItself => "cannot go inside itself",
        DropRefusal::TooDeep => {
            "would sit past the eighth level, which is as deep as the panel goes"
        }
        DropRefusal::Nowhere => "cannot go there",
    }
}

/// Of a displacement map.
pub(super) fn map(why: MapError) -> String {
    match why {
        MapError::TooSmall => "a displacement map needs at least three pixels a side".into(),
        MapError::WrongCount { expected, found } => {
            format!("a map of that size has {expected} displacements and {found} were given")
        }
        MapError::NotFinite => "a map holds a displacement that is not a number".into(),
        MapError::NoShape => "the map displaces nothing".into(),
    }
}

/// Of the picture across a brush's tip.
pub(super) fn alpha(why: AlphaError) -> String {
    match why {
        AlphaError::TooSmall => "a stamp needs at least two pixels a side".into(),
        AlphaError::WrongCount { expected, found } => {
            format!("a stamp of that size has {expected} heights and {found} were given")
        }
        AlphaError::NotFinite => "a stamp holds a height that is not a number".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every refusal of these, as a person reads it.
    #[test]
    fn a_tool_that_did_nothing_says_why() {
        let said = [
            (shell(ShellError::TooThin(0.25)), "a wall thinner than 0.25 mm"),
            (shell(ShellError::Empty), "nothing to hollow"),
            (extract(ExtractError::NothingMasked), "nothing is masked"),
            (extract(ExtractError::TooThin(0.25)), "a plate thinner than 0.25 mm"),
            (revolve(RevolveError::TooShort).into(), "draw a line beside the axis"),
            (
                revolve(RevolveError::TooThin).into(),
                "the line is too thin, or too close to the axis, to make a solid",
            ),
            (
                revolve(RevolveError::CrossesAxis).into(),
                "a closed line must stay on one side of the axis",
            ),
            (
                form(FormError::NoSuchLevel),
                "the model has no form at that detail size: try a smaller one",
            ),
            (
                form(FormError::TooFar { most_mm: 0.5 }),
                "that is further than this detail size can carry: 0.50 mm at most, or choose a \
                 larger detail size",
            ),
            (form(FormError::NotFinite), "that is not a number"),
            (
                coupon(CouponError::TooNarrow { voxel_mm: 0.333 }),
                "that key is too narrow to cut at this detail: it needs a voxel of 0.33 mm or \
                 finer",
            ),
            (drop_of(DropRefusal::IntoItself).into(), "cannot go inside itself"),
            (
                drop_of(DropRefusal::TooDeep).into(),
                "would sit past the eighth level, which is as deep as the panel goes",
            ),
            (drop_of(DropRefusal::Nowhere).into(), "cannot go there"),
            (map(MapError::TooSmall), "a displacement map needs at least three pixels a side"),
            (
                map(MapError::WrongCount { expected: 16, found: 12 }),
                "a map of that size has 16 displacements and 12 were given",
            ),
            (map(MapError::NotFinite), "a map holds a displacement that is not a number"),
            (map(MapError::NoShape), "the map displaces nothing"),
            (alpha(AlphaError::TooSmall), "a stamp needs at least two pixels a side"),
            (
                alpha(AlphaError::WrongCount { expected: 9, found: 8 }),
                "a stamp of that size has 9 heights and 8 were given",
            ),
            (alpha(AlphaError::NotFinite), "a stamp holds a height that is not a number"),
        ];
        for (words, wanted) in said {
            assert_eq!(words, wanted);
        }
    }
}
