// SPDX-License-Identifier: AGPL-3.0-only

//! What the tool in hand takes: for each parameter, whether the context
//! bar, the Space card and the dock's Tool tab show it live, greyed or not
//! at all, whether the drags and the keys change it, its range,
//! its draft key on each surface, and where it is kept (issue 441).
//!
//! Named for the question it answers, "what does this tool take?", and not
//! for the controls (`knobs`, the working name of issue 422's section 7):
//! the drags, the keys, the pen and the preset are here too, and none of
//! them is a control on a panel.
//!
//! **The drags and the keys are decided here** (issue 442): S, U, `[`,
//! `]` and `x` move a number only where the bar shows it live (and S and
//! the brackets a cable's thickness on Transform's Place, where the card
//! shows it), and U moves the weight the bar shows. [`Takes::drags`] is what the sizing
//! gesture asks (`app/sizing.rs`), and `toggle_mirror` asks
//! [`Symmetry::keys`]; nothing else decides them.
//!
//! What the surfaces draw is not decided here yet: the bar
//! (`app/context.rs`), the card (`tool_menu` in `app/panel.rs`), the dock
//! (`app/tool_tab.rs` and `stroke_panel` in `app/studio.rs`) and the
//! preset (`app/presets.rs`) each decide on their own. [`Hani::takes`] is
//! put together from the predicates they ask (`sized_now`,
//! `painting_now`, `weight`, `weight_greyed`, `card_weighs`,
//! `card_chooses_pattern`, `falloff_is_curves`, `field_brush`,
//! `made_of_in_hand`, `offers_stamp`, `stroke_strip_shown`,
//! `stroke_live`, `stroke_sketches`, `mask_sketches`), and says what each
//! surface does where two disagree: the disagreements are named in
//! `app/takes_tests.rs`.
//!
//! Where a surface decides in the shape of its code and not by a predicate
//! that can be asked (the arms of `tool_tab`, a draft key, where a value is
//! kept), this restates it, says so where it does, and the tests of
//! `app/takes_tests.rs` hold the two together. Issue 443 turns the
//! surfaces round, so that they read it and nothing is restated.
//!
//! A number's step and unit are not here: each lives only in the view
//! that builds the number (a literal step, a unit inside its `shown`
//! string), and `ui::Number` gives neither back, so writing them here
//! would be a second copy that nothing could hold to the first. One spec
//! a number, which the views and this would both read, is issue 444.

use std::ops::RangeInclusive;

use super::{Hani, MIN_RADIUS_MM, MIN_STRENGTH, SizingTarget, Tool};
use crate::message::Workspace;

/// How a surface shows a parameter, by the rule of issue 333: greyed when
/// it can be live again in this workspace, not shown when it never
/// applies there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum State {
    Live,
    Greyed,
    Absent,
}

impl State {
    /// Live, or greyed when `greyed`.
    fn unless(greyed: bool) -> State {
        if greyed { State::Greyed } else { State::Live }
    }
}

/// A parameter on the three surfaces that draw controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Surfaces {
    pub(super) bar: State,
    pub(super) card: State,
    pub(super) dock: State,
}

/// Whether a gesture, a key or the pen is heeded with the tool in hand.
/// A gesture cannot be greyed: it does its work or it does nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Heeds {
    Heeded,
    /// Refused, or, for the pen and lazy, put off for the length of the
    /// action (a stroke laid along a sketch).
    Refused,
}

/// Where a parameter's value is kept between runs. No brush parameter is
/// kept in a settings file of its own: what is kept is kept in a preset
/// (`app/presets.rs`) or in the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kept {
    /// In a brush preset.
    Preset,
    /// In the project, with the body it belongs to.
    Document,
    /// In a brush preset, and in the project's view as well, which sets it
    /// again when the project is opened (`apply_view`).
    PresetAndDocument,
    /// Not kept: a new window starts from the default.
    Not,
}

/// Each surface's draft key for a number: the key its field is drafted
/// under in `Hani::drafts`, or `None` where the surface does not draw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Keys {
    pub(super) bar: Option<&'static str>,
    pub(super) card: Option<&'static str>,
    pub(super) dock: Option<&'static str>,
}

/// The range a number's slider spans.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Range {
    /// Asked of what the views that draw the number ask.
    Carried(RangeInclusive<f32>),
    /// Not carried: the range is written only in each view that draws the
    /// number, and a copy here would be one more to keep in step. One home
    /// for a number's range, which the views and this would both ask, is
    /// issue 444.
    NotCarried,
}

/// A number the tool takes.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Number {
    pub(super) on: Surfaces,
    pub(super) keys: Keys,
    pub(super) range: Range,
    pub(super) kept: Kept,
}

/// A choice or a toggle the tool takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Choice {
    pub(super) on: Surfaces,
    pub(super) kept: Kept,
}

/// The size of the brush.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Radius {
    pub(super) number: Number,
    /// The S drag.
    pub(super) drag: Heeds,
    /// `[` and `]`.
    pub(super) keys: Heeds,
}

/// Which weight a surface means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Weighs {
    /// The brush's strength, kept a kind each.
    Strength,
    /// The mask brush's strength, a slot of its own.
    MaskStrength,
    /// The paint's opacity.
    Opacity,
}

/// The weight of the brush: which weight the surfaces show, and whether
/// the U drag moves it. The drag moves the weight shown or nothing: until
/// issue 442 it moved the strength while the bar showed the opacity
/// (issue 351).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Weight {
    pub(super) shown: Weighs,
    pub(super) number: Number,
    /// The U drag.
    pub(super) drag: Heeds,
}

/// What a falloff control offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Edge {
    /// The four falloff curves.
    Curves,
    /// The profile's shapes, Round among them.
    Shapes,
    /// The dock's profile row, with its drawing.
    Profile,
}

/// The edge of the brush.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Falloff {
    pub(super) on: Surfaces,
    /// What the bar and the card offer.
    pub(super) offers: Edge,
    /// What the dock offers.
    pub(super) dock_offers: Edge,
    pub(super) kept: Kept,
}

/// The surface pattern: its choice, and its two numbers, which are drawn
/// only once a pattern is chosen.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Pattern {
    pub(super) choice: Choice,
    pub(super) feature: Number,
    pub(super) depth: Number,
}

/// The mirror planes and radial copies, with `x`, `y` and `z`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Symmetry {
    pub(super) on: Surfaces,
    pub(super) keys: Heeds,
    pub(super) kept: Kept,
}

/// The pen's pressure or tilt: on the pen page of Preferences whatever the
/// tool, and heeded or put off with the tool in hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Pen {
    pub(super) heeds: Heeds,
    pub(super) kept: Kept,
}

/// The stroke's lead: a number in the dock, and whether a stroke heeds it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Lazy {
    pub(super) number: Number,
    pub(super) heeds: Heeds,
}

/// What the tool in hand takes, a field a parameter. A new parameter is a
/// new field, and the table test of `app/takes_tests.rs` does not compile
/// until it has a column.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Takes {
    pub(super) radius: Radius,
    pub(super) weight: Weight,
    pub(super) falloff: Falloff,
    pub(super) pattern: Pattern,
    /// A compound brush's actions and tip: EFFECT and TIP in the dock.
    pub(super) effect: Choice,
    /// How far apart a built-up stroke's dabs are set down.
    pub(super) dabs: Number,
    /// STROKE's Builds up or One layer, beside the dabs.
    pub(super) builds_up: Choice,
    pub(super) size_from_pressure: Number,
    /// SIZE's "scale with model": the radius follows a resample.
    pub(super) scale_with_model: Choice,
    pub(super) lazy: Lazy,
    pub(super) pressure: Pen,
    pub(super) tilt: Pen,
    /// The Stamp toggle.
    pub(super) stamp: Choice,
    /// The bar's Stroke strip: a stroke drawn, or laid along a sketch.
    pub(super) stroke_shape: Choice,
    pub(super) symmetry: Symmetry,
    /// The mask's own controls: Clear, Invert, the filters, Amount, Tint.
    pub(super) mask: Choice,
}

impl Hani {
    /// What the tool in hand takes, on each surface. See the module's
    /// heading.
    pub(super) fn takes(&self) -> Takes {
        let absent = State::Absent;
        let only = |shown: bool, state: State| if shown { state } else { absent };
        let mask = self.tool == Tool::Mask;
        // The bar's brush numbers (`context_bar_items`).
        let sized = self.sized_now();
        // The card's weight and falloff (`tool_menu`).
        let weighs = self.card_weighs();
        // The dock's brush panels and its STROKE panel: Sculpt's, unless a
        // part is held, and Paint's. This restates the arms of `tool_tab`,
        // which decides by the shape of its `match` and has no predicate to
        // ask; issue 443 turns the tab round to read this.
        let docked = match self.desk.now {
            Workspace::Sculpt => !self.holding_a_part(),
            Workspace::Paint => true,
            Workspace::Transform | Workspace::Print => false,
        };
        let sketches = self.mask_sketches();

        let radius_state = State::unless(sketches);
        let radius_bar = only(sized, radius_state);
        let radius_read = if self.placing_a_cable() { radius_state } else { radius_bar };
        let radius = Radius {
            number: Number {
                on: Surfaces {
                    bar: radius_bar,
                    card: radius_state,
                    dock: only(docked, radius_state),
                },
                keys: Keys {
                    bar: sized.then_some(RADIUS_KEY),
                    card: Some(RADIUS_KEY),
                    dock: docked.then_some(RADIUS_KEY),
                },
                range: Range::Carried(MIN_RADIUS_MM..=self.max_radius()),
                // Where each parameter is kept is restated, and held to a
                // preset, a project and a new window by
                // `where_each_parameter_is_kept`, until issue 443.
                // A sculpt's view keeps the radius too (`apply_view`).
                kept: Kept::PresetAndDocument,
            },
            // Only where the bar shows it live (issue 442); and a cable on
            // Transform's Place, which is as thick as the radius, where the
            // card does (issue 443 has the bar show it there).
            drag: heeded_on(radius_read),
            keys: heeded_on(radius_read),
        };

        // The bar's and the dock's weight is `weight()`, asked here for
        // which weight it is and whether it is greyed.
        let number = self.weight();
        let key = number.key();
        let painting = self.painting_now();
        let weight_state = State::unless(number.is_greyed());
        let shown = if painting {
            Weighs::Opacity
        } else if mask {
            Weighs::MaskStrength
        } else {
            Weighs::Strength
        };
        let weight_bar = only(sized, weight_state);
        let weight = Weight {
            shown,
            number: Number {
                on: Surfaces {
                    bar: weight_bar,
                    // Painting, the card's opacity is the colour picker's,
                    // which is never greyed.
                    card: if painting { State::Live } else { only(weighs, weight_state) },
                    dock: only(docked, weight_state),
                },
                keys: Keys {
                    bar: sized.then_some(key),
                    card: (painting || weighs).then_some(key),
                    dock: docked.then_some(key),
                },
                range: Range::Carried(if painting {
                    super::painting::OPACITY_RANGE
                } else {
                    MIN_STRENGTH..=self.max_strength()
                }),
                // A sculpt's view keeps `brush.strength`, which is the
                // mask's strength while the mask is in hand.
                kept: match shown {
                    Weighs::Strength => Kept::PresetAndDocument,
                    Weighs::MaskStrength => Kept::Document,
                    Weighs::Opacity => Kept::Not,
                },
            },
            // The weight the bar shows, and only where it shows it live
            // (issue 442): the opacity while painting (issue 351).
            drag: heeded_on(weight_bar),
        };

        // `falloff_choice`: greyed as the strength is.
        let edge_greyed = State::unless(self.weight_greyed());
        let offers = if self.falloff_is_curves() { Edge::Curves } else { Edge::Shapes };
        let field_brush = self.field_brush();
        let falloff = Falloff {
            on: Surfaces {
                bar: only(sized, edge_greyed),
                card: only(weighs, edge_greyed),
                dock: only(docked, if field_brush { State::Live } else { edge_greyed }),
            },
            offers,
            dock_offers: if field_brush { Edge::Profile } else { offers },
            kept: Kept::Preset,
        };

        // The card draws the pattern but for the mask; the numbers only once
        // one is chosen (hidden and not greyed). `chosen` restates the test
        // the card and `pattern_panel` each make inline, until issue 443.
        let chosen = self.brush.pattern.kind != hani_core::PatternKind::None;
        let card_pattern = self.card_chooses_pattern();
        let pattern_number = |card: &'static str, dock: &'static str| Number {
            on: Surfaces {
                bar: absent,
                card: only(card_pattern && chosen, State::Live),
                dock: only(docked && chosen, State::Live),
            },
            keys: Keys {
                bar: None,
                card: (card_pattern && chosen).then_some(card),
                dock: (docked && chosen).then_some(dock),
            },
            range: Range::NotCarried,
            kept: Kept::Not,
        };
        let pattern = Pattern {
            choice: Choice {
                on: Surfaces {
                    bar: absent,
                    card: only(card_pattern, State::Live),
                    dock: only(docked, State::Live),
                },
                kept: Kept::Not,
            },
            feature: pattern_number("menu.pattern_feature", "pattern.feature"),
            depth: pattern_number("menu.pattern_depth", "pattern.depth"),
        };

        // EFFECT, TIP and the dabs: the dock's, for a brush made of
        // actions (`brush_panels`, `building_controls`).
        let made_of = docked && self.made_of_in_hand().is_some();
        let dock_only =
            |shown: bool| Surfaces { bar: absent, card: absent, dock: only(shown, State::Live) };
        let effect = Choice { on: dock_only(made_of), kept: Kept::Preset };
        let dabs = Number {
            on: dock_only(made_of),
            keys: Keys { bar: None, card: None, dock: made_of.then_some("studio.dabs") },
            range: Range::NotCarried,
            kept: Kept::Preset,
        };
        let builds_up = Choice { on: dock_only(made_of), kept: Kept::Preset };
        let size_from_pressure = Number {
            on: dock_only(docked),
            keys: Keys {
                bar: None,
                card: None,
                dock: docked.then_some("studio.size_from_pressure"),
            },
            range: Range::Carried(super::studio::SIZE_RANGE),
            kept: Kept::Preset,
        };
        // Drawn under the dock's radius (`size_section`), never greyed.
        let scale_with_model = Choice { on: dock_only(docked), kept: Kept::Not };
        // A stroke laid along a sketch puts the pen and the lead off
        // (`lay_stroke_along`).
        let laid = if self.stroke_sketches() { Heeds::Refused } else { Heeds::Heeded };
        let lazy = Lazy {
            number: Number {
                on: dock_only(docked),
                keys: Keys { bar: None, card: None, dock: docked.then_some("studio.lazy") },
                range: Range::Carried(super::studio::LAZY_RANGE),
                kept: Kept::Preset,
            },
            heeds: laid,
        };
        let stamp = Choice { on: dock_only(docked && self.offers_stamp()), kept: Kept::Preset };
        let strip = self.stroke_strip_shown();
        let stroke_shape = Choice {
            on: Surfaces {
                bar: only(strip, State::unless(!self.stroke_live())),
                card: absent,
                dock: absent,
            },
            kept: Kept::Not,
        };
        // The bar's mirror toggles are drawn whatever the tool; SYMMETRY is
        // on Sculpt's and Paint's tabs, and on Transform's: the arms of
        // `tool_tab` again, restated until issue 443.
        let symmetry_bar = State::Live;
        let symmetry = Symmetry {
            on: Surfaces {
                bar: symmetry_bar,
                card: absent,
                dock: only(docked || self.desk.now == Workspace::Transform, State::Live),
            },
            keys: heeded_on(symmetry_bar),
            kept: Kept::Document,
        };
        // The card's mask block is drawn where its pattern is not; MASK on
        // the dock is `mask_section`'s, with the mask in hand.
        let mask_controls = Choice {
            on: Surfaces {
                bar: absent,
                card: only(!card_pattern, State::Live),
                dock: only(mask && docked, State::Live),
            },
            kept: Kept::Not,
        };

        Takes {
            radius,
            weight,
            falloff,
            pattern,
            effect,
            dabs,
            builds_up,
            size_from_pressure,
            scale_with_model,
            lazy,
            pressure: Pen { heeds: laid, kept: Kept::Not },
            tilt: Pen { heeds: laid, kept: Kept::Not },
            stamp,
            stroke_shape,
            symmetry,
            mask: mask_controls,
        }
    }
}

/// A drag or a key is heeded where the bar shows what it moves live, and
/// refused where the bar greys it or does not show it (issue 442): a
/// number moved where it cannot be seen is the fault of issues 351 and
/// 407. The one rule for S, U, `[`, `]` and `x`; a cable on Transform's
/// Place asks it of the card (`Hani::placing_a_cable`).
fn heeded_on(bar: State) -> Heeds {
    match bar {
        State::Live => Heeds::Heeded,
        State::Greyed | State::Absent => Heeds::Refused,
    }
}

/// The number a sizing drag moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Moved {
    Radius,
    Weight(Weighs),
}

impl Takes {
    /// What the drag of `what` moves with the tool in hand, and the range
    /// it is kept to; `None` where the drag is refused. What the S and U
    /// keys ask (`app/sizing.rs`).
    pub(super) fn drags(&self, what: SizingTarget) -> Option<(Moved, RangeInclusive<f32>)> {
        match what {
            SizingTarget::Radius => (self.radius.drag == Heeds::Heeded)
                .then(|| (Moved::Radius, self.radius.number.range.carried())),
            SizingTarget::Weight => (self.weight.drag == Heeds::Heeded)
                .then(|| (Moved::Weight(self.weight.shown), self.weight.number.range.carried())),
        }
    }

    /// The range `[` and `]` keep the radius to, or `None` where they are
    /// refused.
    pub(super) fn steps_radius(&self) -> Option<RangeInclusive<f32>> {
        (self.radius.keys == Heeds::Heeded).then(|| self.radius.number.range.carried())
    }
}

impl Range {
    /// The range carried. The radius and the weight always carry theirs,
    /// and a drag moves nothing else.
    fn carried(&self) -> RangeInclusive<f32> {
        match self {
            Range::Carried(range) => range.clone(),
            Range::NotCarried => unreachable!("a number a drag moves carries its range"),
        }
    }
}

/// The radius's draft key, on every surface that draws it: restated from
/// `radius_number`, until issue 444 gives a number one home.
const RADIUS_KEY: &str = "brush.radius";

#[cfg(test)]
#[path = "takes_tests.rs"]
mod takes_tests;
