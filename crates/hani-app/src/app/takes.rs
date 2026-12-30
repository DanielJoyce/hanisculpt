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
//! **What the surfaces draw is decided here too** (issue 443): the bar
//! (`app/context.rs`), the Space card (`tool_menu` in `app/panel.rs`) and
//! the dock's Tool tab (`app/tool_tab.rs`, `stroke_panel` in
//! `app/studio.rs`, `pattern_panel` in `app/pattern_controls.rs`,
//! `symmetry_panel` in `app/radial.rs`) draw each control by the
//! [`State`] they are given from here, and decide nothing of it.
//!
//! What is decided is said by the rule of issue 333, from two facts:
//!
//! - **What the tool in hand reads** ([`ToolInHand::reads`]): one exhaustive
//!   `match`, a row a tool, found by reading what each passes to the
//!   engine (the table is in the pull request of issue 443). A parameter a
//!   tool does not read is greyed where the workspace has it, and never
//!   live: nothing here is made to read what it did not.
//! - **What the workspace has.** Sculpt and Paint have the brush, so a
//!   brush's control is always there, live or greyed. Transform and Print
//!   have none (but a cable's thickness on Place), so there it is absent.
//!   The mirror planes are the body's own in Transform, and Print has none.
//!
//! The dock draws the brush only where the Tool tab is the brush's
//! ([`Hani::brush_docked`], which `tool_tab` asks too). Where a value is
//! kept is restated, and `where_each_parameter_is_kept` holds it to a
//! preset, a project and a new window.
//!
//! A number's step and unit are not here: each lives only in the view
//! that builds the number (a literal step, a unit inside its `shown`
//! string), and `ui::Number` gives neither back, so writing them here
//! would be a second copy that nothing could hold to the first. One spec
//! a number, which the views and this would both read, is issue 444.

use std::ops::RangeInclusive;

use hani_core::BrushKind;

use super::context::{OPACITY_KEY, RADIUS_KEY, STRENGTH_KEY};
use super::pattern_controls::{DEPTH_KEY, DEPTH_RANGE, FEATURE_KEY};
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

    /// What a view draws: `None` for absent, or whether it is greyed.
    pub(super) fn drawn(self) -> Option<bool> {
        match self {
            State::Live => Some(false),
            State::Greyed => Some(true),
            State::Absent => None,
        }
    }

    /// Greyed as well where `also` holds and it is drawn at all: a
    /// pattern's numbers with no pattern chosen.
    fn greyed_also(self, also: bool) -> State {
        match self {
            State::Live if also => State::Greyed,
            state => state,
        }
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

/// Where a painter's sizes are drawn: neither the bar nor the Space card
/// has them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Sizes {
    /// The PAINTS menu at the pointer, in Paint (`palette_popup`).
    pub(super) menu: State,
    /// SIZE, with the paint brush in Paint.
    pub(super) dock: State,
}

/// The size of the brush.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Radius {
    pub(super) number: Number,
    /// A painter's sizes, named radii in a row, greyed with the number.
    pub(super) sizes: Sizes,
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

/// The surface pattern: its choice, and its two numbers, which are greyed
/// while no pattern is chosen (issue 443; they were hidden).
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

/// What is in hand, as the brush's controls see it: one variant for each
/// set of parameters a tool reads. Asked of the state the rail is lit by
/// (`Hani::rail_lit`), and never of [`Hani::takes`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ToolInHand {
    /// A brush on the field, Move aside: Draw, Clay and the rest, and one
    /// made of actions. Whether it levels to a plane, Flatten and its kin,
    /// which the pen's lean does not steer, is asked of the brush by the
    /// one reader that wants it, the pen's tilt in [`Hani::takes`]
    /// ([`Hani::levels_to_a_plane`]): asked here, it put the brush a stroke
    /// lays, and so `Hani::effective_brush`, under the tool in hand, which
    /// that brush asks for its radius (issue 590).
    ///
    /// `laid`, here and below: a press draws a line, and the stroke laid
    /// along it is a mouse's with the lead off, whose pen goes by
    /// (`Hani::lay_stroke_along`).
    Field {
        laid: bool,
    },
    Move,
    /// The mask brush, with any of its filters.
    Mask,
    /// The mask with a shape on its strip: the shape masks what it takes,
    /// with none of the brush's size, weight, edge, pattern or pen
    /// (`app/sketch_mask.rs`, issue 388).
    MaskShape,
    /// A paint touch laid along the stroke: Loaded, Wash, Contrast,
    /// Drybrush, Sponge, and Smooth, which blends along it and lays none.
    PaintStroke {
        laid: bool,
    },
    Fill,
    Airbrush,
    /// A decal; `as_stamp` when it lays the paint in hand through the
    /// picture, and not the picture's own colours.
    Decal {
        as_stamp: bool,
    },
    /// The stamp, set down once (Along 0).
    Stamp,
    /// The stamp set down along the stroke.
    StampRow {
        laid: bool,
    },
    /// A part set down whole: a shape, a body, a map or a model.
    Shape,
    /// A cable, as thick as the radius.
    Cable,
    Cut,
    Measure,
    /// The eyedropper, armed: the next press takes the colour under it, and
    /// lays nothing (`Hani::eyedropper_takes`).
    Picking,
    /// The transform gizmo.
    Gizmo,
    Part,
    /// Print's nothing in hand.
    Look,
}

/// What a tool reads of the brush's controls, a parameter each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Reads {
    pub(super) radius: bool,
    /// The strength, the mask's strength or the opacity.
    pub(super) weight: bool,
    pub(super) falloff: bool,
    pub(super) pattern: bool,
    pub(super) symmetry: bool,
    pub(super) size_from_pressure: bool,
    pub(super) lazy: bool,
    pub(super) pressure: bool,
    pub(super) tilt: bool,
    /// The Stamp toggle.
    pub(super) stamp: bool,
    /// EFFECT, TIP and the dabs of a brush made of actions.
    pub(super) effect: bool,
}

impl Reads {
    const NOTHING: Reads = Reads {
        radius: false,
        weight: false,
        falloff: false,
        pattern: false,
        symmetry: false,
        size_from_pressure: false,
        lazy: false,
        pressure: false,
        tilt: false,
        stamp: false,
        effect: false,
    };
}

impl ToolInHand {
    /// What it reads. Read from what each passes to the engine, not
    /// assumed; where one ought to read a parameter and does not, it is
    /// greyed here and the ticket is named beside it.
    pub(super) fn reads(self) -> Reads {
        let nothing = Reads::NOTHING;
        match self {
            // A brush that levels to a plane is not steered by the lean
            // (`Hani::stroke_lean`): asked of the brush in `Hani::takes`.
            ToolInHand::Field { laid } => Reads {
                radius: true,
                weight: true,
                falloff: true,
                pattern: true,
                symmetry: true,
                size_from_pressure: !laid,
                lazy: !laid,
                pressure: !laid,
                tilt: !laid,
                stamp: true,
                effect: true,
            },
            // `move_to` takes the falloff's curve, not the profile (Round,
            // the flat middle: issue 440), and no pattern, no lead, no
            // tilt and no size from pressure.
            ToolInHand::Move => Reads {
                radius: true,
                weight: true,
                falloff: true,
                symmetry: true,
                pressure: true,
                ..nothing
            },
            // `mask_to`: no lead and no size from pressure.
            ToolInHand::Mask => Reads {
                radius: true,
                weight: true,
                falloff: true,
                pattern: true,
                symmetry: true,
                pressure: true,
                tilt: true,
                ..nothing
            },
            // `Hani::mask_sketch_applied`: the shape and its twins, and
            // nothing of the brush or the pen.
            ToolInHand::MaskShape => Reads { symmetry: true, ..nothing },
            ToolInHand::PaintStroke { laid } => Reads {
                radius: true,
                weight: true,
                falloff: true,
                pattern: true,
                symmetry: true,
                size_from_pressure: !laid,
                lazy: !laid,
                pressure: !laid,
                tilt: !laid,
                ..nothing
            },
            // A Fill floods the region under the press with the opacity.
            ToolInHand::Fill => Reads { weight: true, lazy: true, ..nothing },
            // `app/airbrush.rs`: a cone of the radius, no edge of its own
            // and no pattern. Not mirrored (issue 448).
            ToolInHand::Airbrush => {
                Reads { radius: true, weight: true, lazy: true, pressure: true, ..nothing }
            }
            // `app/decal.rs`: a dab twice the radius; the opacity only
            // through a stamp's paint: a picture in its own colours is not
            // weighed (issue 448).
            ToolInHand::Decal { as_stamp } => {
                Reads { radius: true, weight: as_stamp, symmetry: true, lazy: true, ..nothing }
            }
            // The picture's own size, set down once where pressed.
            ToolInHand::Stamp => Reads { symmetry: true, stamp: true, ..nothing },
            ToolInHand::StampRow { laid } => {
                Reads { radius: true, symmetry: true, lazy: !laid, stamp: true, ..nothing }
            }
            // A part is as big as its drag; its size stays live by the
            // maintainer's word on issue 333 ("the part shares it").
            ToolInHand::Shape | ToolInHand::Cable => {
                Reads { radius: true, symmetry: true, ..nothing }
            }
            ToolInHand::Cut => Reads { symmetry: true, ..nothing },
            ToolInHand::Measure
            | ToolInHand::Picking
            | ToolInHand::Gizmo
            | ToolInHand::Part
            | ToolInHand::Look => nothing,
        }
    }

    /// Whether a press drags out a run of stamps, or a cable, so that a line
    /// can be laid in its place: what makes the Stroke strip live
    /// ([`Hani::stroke_live`]). Not a tool that drags one press (Move, a
    /// single stamp, a part), nor Fill, which pours at a press, a decal,
    /// which dabs, or the airbrush, which sprays by the clock.
    pub(super) fn lays_along(self) -> bool {
        matches!(
            self,
            ToolInHand::Field { .. }
                | ToolInHand::PaintStroke { .. }
                | ToolInHand::StampRow { .. }
                | ToolInHand::Cable
        )
    }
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
    /// What is in hand, as the brush's controls see it. In the order
    /// `rail_lit` asks: measuring over every tool, then the eyedropper,
    /// which has the press whatever Shift says, then the tool, a part
    /// in hand, the stamp, and the brush's kind; Shift over a part or the
    /// stamp in Sculpt is the Smooth brush, before either, and Shift in
    /// Paint is the Smooth touch, whichever touch is picked.
    pub(super) fn tool_in_hand(&self) -> ToolInHand {
        if !self.measure.armed && self.painting.picking {
            return ToolInHand::Picking;
        }
        // The Smooth touch strokes as Loaded does, over a Fill or a Decal
        // too. See `app/shift_smooths.rs`.
        if !self.measure.armed && self.blends_by_shift() {
            return ToolInHand::PaintStroke { laid: self.stroke_sketches() };
        }
        // Shift over an insert or the stamp is the Smooth brush. See
        // `app/shift_smooths.rs`: only with the Sculpt tool, where the tool
        // in hand, Shift aside, is that part or the stamp. Measuring is
        // before it, as before every tool.
        if !self.measure.armed && self.smooths_over() {
            return ToolInHand::Field { laid: self.stroke_sketches() };
        }
        self.tool_in_hand_shift_aside()
    }

    /// [`Self::tool_in_hand`], Shift and the eyedropper aside: the insert,
    /// cable or stamp in hand even while Shift smooths over it, and the
    /// brush the eyedropper gives the press back to. For
    /// [`Self::effective_brush`], which wants the radius of the tool in hand
    /// under Shift: asked of the tool in hand, which under Shift is Smooth's
    /// and reads a radius, a single stamp would smooth at the brush's size
    /// and not at Smooth's own.
    pub(super) fn tool_in_hand_shift_aside(&self) -> ToolInHand {
        use crate::message::PaintTouch;
        // Laid along the line on the strip, for each that can be
        // ([`ToolInHand::lays_along`]).
        let laid = self.stroke_shape_shown();
        if self.measure.armed {
            return ToolInHand::Measure;
        }
        match self.tool {
            Tool::Mask => {
                return if self.mask_sketches() { ToolInHand::MaskShape } else { ToolInHand::Mask };
            }
            Tool::Cut => return ToolInHand::Cut,
            Tool::Part => return ToolInHand::Part,
            Tool::Look => return ToolInHand::Look,
            Tool::Transform => return ToolInHand::Gizmo,
            Tool::Sculpt => {}
        }
        if let Some(what) = self.inserts.what {
            return if what.is_cable() { ToolInHand::Cable } else { ToolInHand::Shape };
        }
        if self.stamping() {
            return if self.studio.stamp_along > 0.0 {
                ToolInHand::StampRow { laid }
            } else {
                ToolInHand::Stamp
            };
        }
        match self.brush.kind {
            BrushKind::Move => ToolInHand::Move,
            BrushKind::Paint => match self.touch.kind {
                PaintTouch::Fill => ToolInHand::Fill,
                PaintTouch::Airbrush => ToolInHand::Airbrush,
                PaintTouch::Decal => ToolInHand::Decal { as_stamp: self.painting.decal.as_stamp },
                PaintTouch::Loaded
                | PaintTouch::Drybrush
                | PaintTouch::Sponge
                | PaintTouch::Wash
                | PaintTouch::Contrast
                | PaintTouch::Smooth => ToolInHand::PaintStroke { laid },
            },
            _ => ToolInHand::Field { laid },
        }
    }

    /// What the tool in hand takes, on each surface. See the module's
    /// heading.
    pub(super) fn takes(&self) -> Takes {
        let absent = State::Absent;
        let only = |shown: bool, state: State| if shown { state } else { absent };
        let in_hand = self.tool_in_hand();
        let reads = in_hand.reads();
        let now = self.desk.now;
        let mask = self.tool == Tool::Mask;
        // Sculpt and Paint have the brush; Transform and Print never do.
        let brushes = matches!(now, Workspace::Sculpt | Workspace::Paint);
        // The dock's brush panels and its STROKE panel.
        let docked = self.brush_docked();
        // A control of the brush: there in a workspace that has one, and
        // greyed where the tool in hand does not read it (issue 333).
        let brush = |read: bool| only(brushes, State::unless(!read));
        let everywhere =
            |state: State| Surfaces { bar: state, card: state, dock: only(docked, state) };

        // A cable on Transform's Place is as thick as the radius
        // (`Hani::cable_point`), and the bar and the card show it there.
        let radius_state = if self.placing_a_cable() { State::Live } else { brush(reads.radius) };
        let radius_on = everywhere(radius_state);
        let in_paint = now == Workspace::Paint;
        let radius = Radius {
            sizes: Sizes {
                menu: only(in_paint, brush(reads.radius)),
                dock: only(in_paint && self.brush.kind == BrushKind::Paint, radius_on.dock),
            },
            number: Number {
                on: radius_on,
                keys: keyed(radius_on, RADIUS_KEY),
                range: Range::Carried(MIN_RADIUS_MM..=self.max_radius()),
                // A sculpt's view keeps the radius too (`apply_view`).
                kept: Kept::PresetAndDocument,
            },
            // Only where the bar shows it live (issue 442).
            drag: heeded_on(radius_on.bar),
            keys: heeded_on(radius_on.bar),
        };

        let painting = self.painting_now();
        // The Smooth touch blends by a strength; the others lay an opacity.
        let opacity = self.weighs_opacity();
        let shown = if opacity {
            Weighs::Opacity
        } else if mask {
            Weighs::MaskStrength
        } else {
            Weighs::Strength
        };
        let weight_on = everywhere(brush(reads.weight && !self.varnishes_at_full_strength()));
        let weight = Weight {
            shown,
            number: Number {
                on: weight_on,
                keys: keyed(weight_on, if opacity { OPACITY_KEY } else { STRENGTH_KEY }),
                range: Range::Carried(if opacity {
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
            drag: heeded_on(weight_on.bar),
        };

        // The paint, the mask and Move take the four curves; a brush on
        // the field takes a profile's shapes, Round among them, and the
        // dock draws its profile.
        let offers = if painting || mask || in_hand == ToolInHand::Move {
            Edge::Curves
        } else {
            Edge::Shapes
        };
        let falloff = Falloff {
            on: everywhere(brush(reads.falloff)),
            offers,
            dock_offers: if self.field_brush() { Edge::Profile } else { offers },
            kept: Kept::Preset,
        };

        // The mask's card shows its block in the pattern's place, which
        // reads the pattern out and does not choose it (`mask_block`).
        let pattern_state = brush(reads.pattern);
        let choice_on = Surfaces {
            bar: absent,
            card: only(!mask, pattern_state),
            dock: only(docked, pattern_state),
        };
        // Greyed, and not hidden, while no pattern is chosen.
        let none = self.brush.pattern.kind == hani_core::PatternKind::None;
        let numbers_on = Surfaces {
            bar: absent,
            card: choice_on.card.greyed_also(none),
            dock: choice_on.dock.greyed_also(none),
        };
        let pattern_number = |key: &'static str, range| Number {
            on: numbers_on,
            keys: keyed(numbers_on, key),
            range: Range::Carried(range),
            kept: Kept::Not,
        };
        let pattern = Pattern {
            choice: Choice { on: choice_on, kept: Kept::Not },
            feature: pattern_number(FEATURE_KEY, self.pattern_feature_range()),
            depth: pattern_number(DEPTH_KEY, DEPTH_RANGE),
        };

        // EFFECT, TIP and the dabs: the dock's, for a brush made of
        // actions (`brush_panels`, `building_controls`).
        let made_of = docked && self.made_of_in_hand().is_some();
        let dock_only = |state: State| Surfaces { bar: absent, card: absent, dock: state };
        let effect_on = dock_only(only(made_of, brush(reads.effect)));
        let effect = Choice { on: effect_on, kept: Kept::Preset };
        let dabs = Number {
            on: effect_on,
            keys: keyed(effect_on, "studio.dabs"),
            range: Range::NotCarried,
            kept: Kept::Preset,
        };
        let builds_up = Choice { on: effect_on, kept: Kept::Preset };
        let pressure_on = dock_only(only(docked, brush(reads.size_from_pressure)));
        let size_from_pressure = Number {
            on: pressure_on,
            keys: keyed(pressure_on, "studio.size_from_pressure"),
            range: Range::Carried(super::studio::SIZE_RANGE),
            kept: Kept::Preset,
        };
        // Drawn under the dock's radius (`size_section`), and greyed with it.
        let scale_with_model = Choice { on: dock_only(radius_on.dock), kept: Kept::Not };
        let heeded = |read: bool| if read { Heeds::Heeded } else { Heeds::Refused };
        let lazy_on = dock_only(only(docked, brush(reads.lazy)));
        let lazy = Lazy {
            number: Number {
                on: lazy_on,
                keys: keyed(lazy_on, "studio.lazy"),
                range: Range::Carried(super::studio::LAZY_RANGE),
                kept: Kept::Preset,
            },
            heeds: heeded(reads.lazy),
        };
        // Offered where the brushes shape the model. Its state is kept
        // under a tool that does not read it, and shown greyed.
        let stamp = Choice {
            on: dock_only(only(docked && self.offers_stamp(), brush(reads.stamp))),
            kept: Kept::Preset,
        };
        let strip = self.stroke_strip_shown();
        let stroke_shape = Choice {
            on: Surfaces {
                bar: only(strip, State::unless(!self.stroke_live())),
                card: absent,
                dock: absent,
            },
            kept: Kept::Not,
        };
        // The mirror planes are the body's own: in Transform what a part
        // set down repeats, and the frame the gizmo carries; Print has
        // none. Elsewhere they are greyed for a tool that does not mirror.
        let symmetry_state = match now {
            Workspace::Transform => State::Live,
            Workspace::Print => absent,
            Workspace::Sculpt | Workspace::Paint => State::unless(!reads.symmetry),
        };
        let symmetry = Symmetry {
            on: Surfaces {
                bar: symmetry_state,
                card: absent,
                dock: only(docked || now == Workspace::Transform, symmetry_state),
            },
            keys: heeded_on(symmetry_state),
            kept: Kept::Document,
        };
        // The card's mask block is drawn where its pattern is not; MASK on
        // the dock is `mask_section`'s, with the mask in hand.
        let mask_controls = Choice {
            on: Surfaces {
                bar: absent,
                card: only(mask, State::Live),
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
            pressure: Pen { heeds: heeded(reads.pressure), kept: Kept::Not },
            tilt: Pen {
                heeds: heeded(
                    reads.tilt
                        && match in_hand {
                            // Not steered by the lean (`Hani::stroke_lean`).
                            ToolInHand::Field { .. } => !self.levels_to_a_plane(),
                            // The lean turns the pattern and nothing else.
                            ToolInHand::Mask => !none,
                            _ => true,
                        },
                ),
                kept: Kept::Not,
            },
            stamp,
            stroke_shape,
            symmetry,
            mask: mask_controls,
        }
    }
}

/// A control [`Hani::takes`] can grey, by what it is greyed with: each says
/// on hover the reason [`Hani::why_greyed`] gives for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Greyable {
    /// The radius, the painter's sizes and "scale with model".
    Radius,
    /// The strength, the mask's strength or the opacity.
    Weight,
    /// The falloff, the profile and its flat middle.
    Falloff,
    /// The pattern's choice.
    Pattern,
    /// The pattern's Feature size and Depth.
    PatternNumber,
    /// EFFECT, TIP and how a stroke builds.
    Effect,
    Lazy,
    SizeFromPressure,
    /// Stamp, and what is under it while it is on.
    Stamp,
    /// The mirror planes, the radial copies and their axis.
    Symmetry,
    /// The bar's Stroke strip, and its Edit.
    StrokeShape,
    /// The cut's Through, and the mask's with a shape chosen.
    Through,
    /// The colour in hand, the ways of painting it and *Coat the body*.
    Colour,
}

impl Greyable {
    /// Every control that can be greyed, for the tests that ask each.
    #[cfg(test)]
    pub(super) const ALL: [Greyable; 13] = [
        Greyable::Radius,
        Greyable::Weight,
        Greyable::Falloff,
        Greyable::Pattern,
        Greyable::PatternNumber,
        Greyable::Effect,
        Greyable::Lazy,
        Greyable::SizeFromPressure,
        Greyable::Stamp,
        Greyable::Symmetry,
        Greyable::StrokeShape,
        Greyable::Through,
        Greyable::Colour,
    ];
}

/// The one table of why a control is greyed, each reason written once and
/// asked for by every control greyed for it (issue 443).
pub(super) mod why {
    pub(in crate::app) const SHAPE_HAS_NO_BRUSH: &str =
        "A shape masks what it takes, with no radius, strength or falloff";
    pub(in crate::app) const SHAPE_LAYS_NO_PATTERN: &str =
        "A shape masks what it takes, with no pattern";
    pub(in crate::app) const PART_HAS_NO_BRUSH: &str =
        "A part in hand goes on whole: it has no strength or falloff";
    pub(in crate::app) const PART_LAYS_NO_PATTERN: &str =
        "A part in hand goes on whole: it lays no pattern";
    pub(in crate::app) const PART_LAYS_NO_BRUSH: &str =
        "A part in hand goes on whole: it lays no brush's make-up";
    pub(in crate::app) const FILL_HAS_NO_RADIUS: &str = "A Fill floods the region under the press";
    pub(in crate::app) const STAMP_HAS_NO_RADIUS: &str =
        "A stamp set down once is as big as its drag";
    pub(in crate::app) const OWN_COLOURS_UNWEIGHED: &str =
        "A decal in its own colours lays them as they are";
    pub(in crate::app) const VARNISH_UNWEIGHED: &str =
        "A varnish goes on and comes off at full strength";
    pub(in crate::app) const NO_PATTERN_CHOSEN: &str = "Choose a pattern first";
    pub(in crate::app) const LAID_TAKES_NO_LEAD: &str =
        "A stroke laid along a sketch takes no lead";
    pub(in crate::app) const LAID_TAKES_NO_PEN: &str = "A stroke laid along a sketch takes no pen";
    pub(in crate::app) const LAYS_NO_COLOUR: &str =
        "Smooth blends the paint that is there and lays no colour";
    pub(in crate::app) const NO_RADIUS: &str = "The tool in hand has no radius";
    pub(in crate::app) const NO_WEIGHT: &str = "The tool in hand has no strength or opacity";
    pub(in crate::app) const NO_FALLOFF: &str = "The tool in hand has no falloff";
    pub(in crate::app) const NO_PATTERN: &str = "The tool in hand lays no pattern";
    pub(in crate::app) const NO_MAKE_UP: &str = "The tool in hand lays no brush's make-up";
    pub(in crate::app) const NO_LEAD: &str = "The tool in hand takes no lead";
    pub(in crate::app) const NO_SIZE_FROM_PRESSURE: &str =
        "The tool in hand takes no size from pressure";
    pub(in crate::app) const DOES_NOT_STAMP: &str = "The tool in hand does not stamp";
    pub(in crate::app) const NOT_MIRRORED: &str = "The tool in hand is not mirrored";
    pub(in crate::app) const NOT_LAID_ALONG: &str = "The tool in hand is not laid along a line";
    pub(in crate::app) const PICKS_A_COLOUR: &str =
        "The next press takes a colour from the model and paints nothing";
    pub(in crate::app) const A_LINE_GOES_THROUGH: &str = "A line always goes all the way through";
    pub(in crate::app) const THE_OUTSIDE_GOES_THROUGH: &str =
        "With Flip on, the outside of a shape always goes all the way through";
}

impl Hani {
    /// What `control`, greyed by [`Hani::takes`], says on hover: the
    /// reason the tool in hand gives for it, from the one table. Asked
    /// only of a control drawn greyed.
    pub(super) fn why_greyed(&self, control: Greyable) -> &'static str {
        use Greyable as G;
        use ToolInHand as T;
        let in_hand = self.tool_in_hand();
        let reads = in_hand.reads();
        match (control, in_hand) {
            (G::Radius | G::Weight | G::Falloff, T::MaskShape) => why::SHAPE_HAS_NO_BRUSH,
            (G::Pattern | G::PatternNumber, T::MaskShape) => why::SHAPE_LAYS_NO_PATTERN,
            (G::Weight | G::Falloff, T::Shape | T::Cable) => why::PART_HAS_NO_BRUSH,
            (G::Pattern | G::PatternNumber, T::Shape | T::Cable) => why::PART_LAYS_NO_PATTERN,
            (G::Effect, T::Shape | T::Cable) => why::PART_LAYS_NO_BRUSH,
            (G::Radius, T::Fill) => why::FILL_HAS_NO_RADIUS,
            (G::Radius, T::Stamp) => why::STAMP_HAS_NO_RADIUS,
            (G::Weight, T::Decal { as_stamp: false }) => why::OWN_COLOURS_UNWEIGHED,
            (
                G::Radius
                | G::Weight
                | G::Falloff
                | G::Pattern
                | G::PatternNumber
                | G::Effect
                | G::Lazy
                | G::SizeFromPressure
                | G::Stamp
                | G::Symmetry
                | G::StrokeShape,
                T::Picking,
            ) => why::PICKS_A_COLOUR,
            (
                G::Lazy,
                T::Field { laid: true }
                | T::PaintStroke { laid: true }
                | T::StampRow { laid: true },
            ) => why::LAID_TAKES_NO_LEAD,
            (G::SizeFromPressure, T::Field { laid: true } | T::PaintStroke { laid: true }) => {
                why::LAID_TAKES_NO_PEN
            }
            // Read, and greyed for another reason.
            (G::Weight, _) if reads.weight => why::VARNISH_UNWEIGHED,
            (G::PatternNumber, _) if reads.pattern => why::NO_PATTERN_CHOSEN,
            (G::Radius, _) => why::NO_RADIUS,
            (G::Weight, _) => why::NO_WEIGHT,
            (G::Falloff, _) => why::NO_FALLOFF,
            (G::Pattern | G::PatternNumber, _) => why::NO_PATTERN,
            (G::Effect, _) => why::NO_MAKE_UP,
            (G::Lazy, _) => why::NO_LEAD,
            (G::SizeFromPressure, _) => why::NO_SIZE_FROM_PRESSURE,
            (G::Stamp, _) => why::DOES_NOT_STAMP,
            (G::Symmetry, _) => why::NOT_MIRRORED,
            (G::StrokeShape, _) => why::NOT_LAID_ALONG,
            (G::Through, _) if self.sketches_a_line() => why::A_LINE_GOES_THROUGH,
            (G::Through, _) => why::THE_OUTSIDE_GOES_THROUGH,
            (G::Colour, _) => why::LAYS_NO_COLOUR,
        }
    }

    /// The reason `control` says on hover where `greyed`, for a view to
    /// hand a greyed control: `None` where it is live.
    pub(super) fn greyed_why(&self, greyed: bool, control: Greyable) -> Option<&'static str> {
        greyed.then(|| self.why_greyed(control))
    }
}

/// A number's draft key on each surface that draws it.
fn keyed(on: Surfaces, key: &'static str) -> Keys {
    let drawn = |state: State| (state != State::Absent).then_some(key);
    Keys { bar: drawn(on.bar), card: drawn(on.card), dock: drawn(on.dock) }
}

/// A drag or a key is heeded where the bar shows what it moves live, and
/// refused where the bar greys it or does not show it (issue 442): a
/// number moved where it cannot be seen is the fault of issues 351 and
/// 407. The one rule for S, U, `[`, `]` and `x`; a cable on Transform's
/// Place has its thickness live on the bar (`Hani::placing_a_cable`).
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

#[cfg(test)]
#[path = "takes_tests.rs"]
pub(super) mod takes_tests;

#[cfg(test)]
#[path = "takes_reads_tests.rs"]
mod takes_reads_tests;
