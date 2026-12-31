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
use hani_core::{BrushKind, FalloffCurve, Pattern, PatternKind};

use super::pattern_controls::{DEPTH_SPEC, KEPT_FEATURE_SPEC};
use super::{Hani, SizingTarget};

use crate::ui::Spec;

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
    let within = |value: f32, spec: Spec, first: f32| {
        if value.is_finite() { spec.held(value) } else { first }
    };
    Pattern {
        kind: pattern.kind,
        scale_mm: within(pattern.scale_mm, KEPT_FEATURE_SPEC, first.scale_mm),
        depth: within(pattern.depth, DEPTH_SPEC, first.depth),
    }
}

/// The brush in hand: its kind, its numbers, its curve and its pattern.
#[derive(Debug, Clone)]
pub enum BrushMessage {
    Kind(BrushKind),
    Radius(f32),
    Strength(f32),
    Falloff(FalloffCurve),
    /// Which surface pattern multiplies into the brush. See
    /// `hani_core::pattern`: one control that modifies every brush, rather
    /// than a brush per pattern.
    Pattern(PatternKind),
    PatternScale(f32),
    PatternDepth(f32),
    /// Multiply the brush radius, for the keyboard nudge. Multiplicative
    /// because the radius spans fifty to one and a fixed step would crawl at
    /// the top and jump at the bottom.
    RadiusScaled(f32),
    /// A hold-and-drag adjustment of one brush number has begun. ZBrush's `s`
    /// and `u`: the fast path for radius in every sculpting tool is a drag
    /// against a live ring, not a slider in a panel.
    SizingStarted(SizingTarget),
    SizingEnded(SizingTarget),
    /// The radius, the strength or the flat middle was let go of, or entered:
    /// it is kept for the next run (`app/tool_own/between_runs.rs`).
    NumberReleased,
    /// Whether the radius tracks the model's size (ZBrush calls it Dynamic)
    /// rather than staying a fixed number of millimetres.
    DynamicRadius(bool),
}

impl Hani {
    /// What a message of the brush does.
    pub(super) fn brush_changed(&mut self, message: BrushMessage) {
        match message {
            BrushMessage::Kind(kind) => {
                // Remember what the outgoing brush was set to, and restore what
                // this one was last on. While the MASK tool is live both sides
                // are the mask's own, so choosing a different brush mid-mask
                // leaves the mask's numbers exactly where the user put them --
                // which is the whole point of the mask having its own.
                self.retool(|app| app.brush.kind = kind);
                // A classic brush chosen is the classic brush wanted: with
                // its own curve and not the Round shape or a flat middle,
                // which no classic brush has. Its own, and not the mask's
                // with the mask up. The paint brush and Move, which the
                // rail takes up by this message too, are not classic
                // brushes: each keeps the shape it was left with.
                self.studio.put_away();
                // Nor a pattern, which was the last brush's (issue 445).
                self.brush.pattern = hani_core::Pattern::default();
                if !matches!(kind, BrushKind::Paint | BrushKind::Move) {
                    self.set_own(self.brush_owners().falloff, |own| {
                        own.round = false;
                        own.plateau = 0.0;
                    });
                }
                // And it is the one in hand as. See `app/keeping.rs`.
                self.kept_as.from = None;
                self.kept_as.took_up();
                self.inserts.put_away();
                self.numbers_taken_up();
            }
            BrushMessage::Falloff(curve) => {
                self.brush.falloff = curve;
                // One of upstream's curves, and not the studio's own shape.
                self.studio.falloff_chosen();
            }
            // Clamped rather than trusted. The slider's own range is already
            // voxel-aware, but a message can arrive from a typed field or the
            // right-click menu too, and at a resin lattice an unclamped 20 mm
            // is a quarter of a second per stamp.
            BrushMessage::Radius(radius) => {
                self.brush.radius = self.radius_spec().held(radius);
            }
            BrushMessage::Strength(strength) => self.strength_set(strength),
            BrushMessage::Pattern(kind) => self.brush.pattern.kind = kind,
            BrushMessage::PatternScale(scale) => {
                self.brush.pattern.scale_mm = self.pattern_feature_spec().held(scale);
            }
            BrushMessage::PatternDepth(depth) => {
                self.brush.pattern.depth = DEPTH_SPEC.held(depth);
            }
            // See `app/sizing.rs`.
            BrushMessage::SizingStarted(what) => self.sizing_started(what),
            BrushMessage::SizingEnded(what) => self.sizing_ended(what),
            // Nothing more is owed for it, and so the end of this update
            // writes it: `Hani::keep_tools_after`.
            BrushMessage::NumberReleased => {}

            BrushMessage::DynamicRadius(on) => {
                self.settings.set(&crate::settings::DYNAMIC_RADIUS, on);
                self.keep_settings();
            }
            BrushMessage::RadiusScaled(factor) => self.radius_stepped(factor),
        }
    }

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
