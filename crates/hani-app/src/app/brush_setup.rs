// SPDX-License-Identifier: AGPL-3.0-only

//! What a brush does and how its stroke goes, once. Issue 445.
//!
//! A kept brush (`presets::Preset`) and a brush put by whole
//! (`brush_in_hand::Held`) had a field each for the same things, copied to
//! and from the brush in hand by four pieces of code, and the pattern was in
//! none of them: chosen on one brush, it was on the next. Now each has a
//! [`BrushSetup`], and the brush in hand gives one and takes one here. Both
//! take it to pieces with no `..`, so a new field that one of them leaves
//! out does not compile.
//!
//! What is not in it is what the two hold differently, and not by accident:
//!
//! - the size, the strength and the cross-section, which are the tool's
//!   (`app/tool_own.rs`): a kept brush says them or leaves them, and one put
//!   by finds them where its tool left them;
//! - the picture, which a kept brush names and one put by has in memory;
//! - the stamp's height and spacing, which a kept brush has only with the
//!   stamp on.

use hani_core::brush::compound::Actions;
use hani_core::{MAX_SCALE_MM, Pattern, PatternKind};

use super::Hani;
use super::pattern_controls::DEPTH_RANGE;

/// What a brush does and how its stroke goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct BrushSetup {
    /// What the brush does, where that is not what its kind does.
    pub custom: Option<Actions>,
    /// The surface pattern multiplied into its weight.
    pub pattern: Pattern,
    /// Whether every stamp works on what the last one left, so that a
    /// stroke is taller where it dwelt or crossed itself, which is how a
    /// brush has always worked; or, `false`, a stroke lays one layer.
    pub build_up: bool,
    /// How far apart the brush is set down along a stroke, in its own
    /// widths, or nothing for a line.
    pub dabs: f32,
    /// How far the brush trails the pointer, in pixels. Zero is off.
    pub lazy_px: f32,
    /// How much of the brush's size pressure decides.
    pub size_from_pressure: f32,
}

impl Default for BrushSetup {
    /// A classic brush's.
    fn default() -> Self {
        Self {
            custom: None,
            pattern: Pattern::default(),
            build_up: true,
            dabs: 0.0,
            lazy_px: 0.0,
            size_from_pressure: 0.0,
        }
    }
}

/// `pattern` as a kept brush has it: its numbers within what one can have,
/// and with no pattern the numbers one starts at, so that two brushes with
/// none are the same brush.
pub(super) fn settled_pattern(pattern: Pattern) -> Pattern {
    let first = Pattern::default();
    if pattern.kind == PatternKind::None {
        return first;
    }
    let within = |value: f32, least: f32, most: f32, first: f32| {
        if value.is_finite() { value.clamp(least, most) } else { first }
    };
    Pattern {
        kind: pattern.kind,
        scale_mm: within(pattern.scale_mm, super::MIN_RADIUS_MM, MAX_SCALE_MM, first.scale_mm),
        depth: within(pattern.depth, *DEPTH_RANGE.start(), *DEPTH_RANGE.end(), first.depth),
    }
}

impl Hani {
    /// The setup of the brush in hand.
    pub(super) fn setup_in_hand(&self) -> BrushSetup {
        let studio = &self.studio;
        BrushSetup {
            custom: studio.custom,
            pattern: self.brush.pattern,
            build_up: studio.build_up,
            dabs: studio.dabs,
            lazy_px: studio.lazy_px,
            size_from_pressure: studio.size_from_pressure,
        }
    }

    /// Give the brush in hand `setup`, all of it.
    pub(super) fn set_up_as(&mut self, setup: BrushSetup) {
        let BrushSetup { custom, pattern, build_up, dabs, lazy_px, size_from_pressure } = setup;
        self.brush.pattern = pattern;
        let studio = &mut self.studio;
        studio.custom = custom;
        studio.build_up = build_up;
        studio.dabs = dabs;
        studio.lazy_px = lazy_px;
        studio.size_from_pressure = size_from_pressure;
    }
}
