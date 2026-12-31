// SPDX-License-Identifier: AGPL-3.0-only

//! What each tool takes today, as one table (issue 441), and the tests
//! that tie the description to what the surfaces, the drags and the keys
//! do.
//!
//! A row a tool, set up by the messages a user's clicks send. A new tool
//! does not compile without a row: each of `Tool`, `BrushKind`,
//! `PaintTouch`, `MaskFilter` and `Rail` is matched to a row with no
//! wildcard, and [`today`] matches every row. A new parameter does not
//! compile without a column: [`line`] takes [`Takes`] apart with no `..`.
//!
//! The bar, the Space card and the dock draw by the description (issue
//! 443), and the tests below hold each to it by key and tip, greyed and
//! live alike.

use glam::Vec2;
use hani_core::MaskFilter;
use hani_core::brush::BrushKind;

use iced::Point;

use super::super::adding::Insert;
use super::super::at_pointer::OpenMenu;
use super::super::pressing::{Screen, stands_down};
use super::super::test_support::{
    Scratch, app, app_of_its_own_over, app_over, drag_holding, key_down, update,
};
use super::super::tool_own::Owner;
use super::super::{Hani, Tool};
use super::{Edge, Greyable, Heeds, Kept, Number, State, Surfaces, Takes, ToolInHand, Weighs};
use hani_core::solid::Form;

use crate::app::PenMessage;
use crate::app::{
    AddMessage, BrushMessage, DecalMessage, DockTab, DocumentMessage, FieldMessage, KeysMessage,
    MaskMessage, MeasureMessage, PaintTouch, PaintTouchMessage, PaintingMessage, PanelSection,
    PenButtonMessage, Rail, SketchMessage, StudioMessage, Workspace, WorkspaceMessage,
};
use crate::message::Message;
use crate::pen::{PenAction, PenButton};
use crate::spacemouse::ButtonAction;
use crate::ui::{Drawn, Greyed, Spec, greyed_tips_drawn_by, numbers_drawn_by, tips_drawn_by};

/// A tool to ask the description about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(in crate::app) enum Row {
    Draw,
    Clay,
    Smooth,
    Inflate,
    Pinch,
    Flatten,
    Move,
    Loaded,
    Wash,
    Contrast,
    Drybrush,
    Sponge,
    Fill,
    Airbrush,
    Decal,
    /// A decal that lays the paint in hand through its picture.
    DecalAsStamp,
    /// Paint's Smooth touch, which blends the paint that is there.
    Blend,
    Mask,
    MaskBlur,
    MaskSharpen,
    MaskGrow,
    MaskShrink,
    Stamp,
    /// A row of stamps along the stroke, spaced by the stamp's spacing,
    /// sized by a radius of its own (`Owner::StampRow`).
    Stamps,
    Cut,
    Part,
    Measure,
    Look,
    Gizmo,
    SketchedStroke,
    /// A paint touch, and a row of stamps, laid along a sketch.
    SketchedPaint,
    SketchedStamps,
    SketchedMask,
    /// The eyedropper armed over the paint brush.
    Picking,
    /// An insert brush in hand in Sculpt.
    Insert,
    /// A shape in hand on Transform's Place.
    Place,
    /// A hung cable in hand on Transform's Place, as thick as the radius.
    PlaceCable,
    Compound,
}

/// A sculpt kind's row; the paint brush's is Paint's first touch.
fn row_of_kind(kind: BrushKind) -> Row {
    match kind {
        BrushKind::Draw => Row::Draw,
        BrushKind::Clay => Row::Clay,
        BrushKind::Smooth => Row::Smooth,
        BrushKind::Inflate => Row::Inflate,
        BrushKind::Pinch => Row::Pinch,
        BrushKind::Flatten => Row::Flatten,
        BrushKind::Move => Row::Move,
        BrushKind::Paint => Row::Loaded,
    }
}

fn row_of_touch(touch: PaintTouch) -> Row {
    match touch {
        PaintTouch::Loaded => Row::Loaded,
        PaintTouch::Wash => Row::Wash,
        PaintTouch::Contrast => Row::Contrast,
        PaintTouch::Drybrush => Row::Drybrush,
        PaintTouch::Sponge => Row::Sponge,
        PaintTouch::Fill => Row::Fill,
        PaintTouch::Airbrush => Row::Airbrush,
        PaintTouch::Decal => Row::Decal,
        PaintTouch::Smooth => Row::Blend,
    }
}

fn row_of_filter(filter: MaskFilter) -> Row {
    match filter {
        MaskFilter::Blur => Row::MaskBlur,
        MaskFilter::Sharpen => Row::MaskSharpen,
        MaskFilter::Grow => Row::MaskGrow,
        MaskFilter::Shrink => Row::MaskShrink,
    }
}

fn row_of_tool(tool: Tool) -> Row {
    match tool {
        Tool::Sculpt => Row::Draw,
        Tool::Mask => Row::Mask,
        Tool::Cut => Row::Cut,
        Tool::Part => Row::Part,
        Tool::Look => Row::Look,
        Tool::Transform => Row::Gizmo,
    }
}

fn row_of_rail(rail: Rail) -> Row {
    match rail {
        Rail::Brush => Row::Draw,
        Rail::Place => Row::Place,
        Rail::Measure => Row::Measure,
        Rail::Move => Row::Move,
        Rail::Paint => Row::Loaded,
        Rail::Mask => Row::Mask,
        Rail::Transform => Row::Gizmo,
        Rail::Cut => Row::Cut,
        Rail::Part => Row::Part,
        Rail::Look => Row::Look,
    }
}

/// The row that stands for a tool in hand. A new tool does not compile
/// without one, nor its row without a line of [`set_up_in`] and [`today`];
/// [`every_tool_in_hand_has_its_row`] holds each to be the tool it is for.
fn row_of_in_hand(tool: ToolInHand) -> Row {
    match tool {
        ToolInHand::Field { laid: false } => Row::Draw,
        ToolInHand::Field { laid: true } => Row::SketchedStroke,
        ToolInHand::Move => Row::Move,
        ToolInHand::Mask => Row::Mask,
        ToolInHand::MaskShape => Row::SketchedMask,
        ToolInHand::PaintStroke { laid: false } => Row::Loaded,
        ToolInHand::PaintStroke { laid: true } => Row::SketchedPaint,
        ToolInHand::Fill => Row::Fill,
        ToolInHand::Airbrush => Row::Airbrush,
        ToolInHand::Decal => Row::Decal,
        ToolInHand::Stamp => Row::Stamp,
        ToolInHand::StampRow { laid: false } => Row::Stamps,
        ToolInHand::StampRow { laid: true } => Row::SketchedStamps,
        ToolInHand::Shape => Row::Insert,
        ToolInHand::Cable => Row::PlaceCable,
        ToolInHand::Cut => Row::Cut,
        ToolInHand::Measure => Row::Measure,
        ToolInHand::Picking => Row::Picking,
        ToolInHand::Gizmo => Row::Gizmo,
        ToolInHand::Part => Row::Part,
        ToolInHand::Look => Row::Look,
    }
}

/// Each row's tool in hand is the one its row is kept for.
#[test]
fn every_tool_in_hand_has_its_row() {
    for row in every_row() {
        let tool = set_up(row).tool_in_hand();
        let kept_for = row_of_in_hand(tool);
        assert_eq!(set_up(kept_for).tool_in_hand(), tool, "{row:?} is stood for by {kept_for:?}");
    }
}

/// Every row: those of each kind, touch, filter, tool and rail, and the
/// ones that are a setting of one (a stamp, a sketch, a part held in
/// Sculpt, a cable on Place, a compound brush).
pub(in crate::app) fn every_row() -> Vec<Row> {
    let mut rows: Vec<Row> = BrushKind::ALL.into_iter().map(row_of_kind).collect();
    rows.extend(PaintTouch::ALL.into_iter().map(row_of_touch));
    rows.extend(MaskFilter::ALL.into_iter().map(row_of_filter));
    rows.extend(
        [Tool::Sculpt, Tool::Mask, Tool::Cut, Tool::Part, Tool::Look, Tool::Transform]
            .into_iter()
            .map(row_of_tool),
    );
    rows.extend(Rail::ALL.into_iter().map(row_of_rail));
    rows.extend([
        Row::Stamp,
        Row::Stamps,
        Row::DecalAsStamp,
        Row::SketchedStroke,
        Row::SketchedPaint,
        Row::SketchedStamps,
        Row::SketchedMask,
        Row::Picking,
        Row::Insert,
        Row::PlaceCable,
        Row::Compound,
    ]);
    rows.sort();
    rows.dedup();
    rows
}

/// Where a preset that came with the application stands on the palette.
fn palette_place(name: &str) -> usize {
    super::super::presets::core()
        .iter()
        .position(|preset| preset.name == name)
        .unwrap_or_else(|| panic!("no {name} came with the application"))
}

/// A new window with the row's tool in hand, by the messages its clicks
/// send.
fn set_up(row: Row) -> Hani {
    set_up_in(app(), row)
}

/// `app` with the row's tool in hand, by the messages its clicks send.
pub(in crate::app) fn set_up_in(mut app: Hani, row: Row) -> Hani {
    app.page = None;
    let kind = |kind| vec![Message::Brush(BrushMessage::Kind(kind))];
    let painting = |touch| {
        vec![
            Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)),
            Message::PaintTouch(PaintTouchMessage::Chosen(touch)),
        ]
    };
    let masking = |also: Option<MaskFilter>| {
        let mut messages = vec![Message::RailChosen(Rail::Mask)];
        messages.extend(also.map(|filter| Message::Mask(MaskMessage::FilterChosen(filter))));
        messages
    };
    let line = || Message::Sketch(SketchMessage::StrokeShape(Some(crate::sketch::Shape::Line)));
    let placing = |what| {
        vec![
            Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)),
            Message::Add(AddMessage::Chosen(Some(what))),
        ]
    };
    let messages = match row {
        Row::Draw => kind(BrushKind::Draw),
        Row::Clay => kind(BrushKind::Clay),
        Row::Smooth => kind(BrushKind::Smooth),
        Row::Inflate => kind(BrushKind::Inflate),
        Row::Pinch => kind(BrushKind::Pinch),
        Row::Flatten => kind(BrushKind::Flatten),
        Row::Move => vec![Message::RailChosen(Rail::Move)],
        Row::Loaded => painting(PaintTouch::Loaded),
        Row::Wash => painting(PaintTouch::Wash),
        Row::Contrast => painting(PaintTouch::Contrast),
        Row::Drybrush => painting(PaintTouch::Drybrush),
        Row::Sponge => painting(PaintTouch::Sponge),
        Row::Fill => painting(PaintTouch::Fill),
        Row::Airbrush => painting(PaintTouch::Airbrush),
        Row::Decal => painting(PaintTouch::Decal),
        Row::DecalAsStamp => {
            let mut messages = painting(PaintTouch::Decal);
            messages.push(Message::Decal(DecalMessage::AsStamp(true)));
            messages
        }
        Row::Blend => painting(PaintTouch::Smooth),
        Row::Mask => masking(None),
        Row::MaskBlur => masking(Some(MaskFilter::Blur)),
        Row::MaskSharpen => masking(Some(MaskFilter::Sharpen)),
        Row::MaskGrow => masking(Some(MaskFilter::Grow)),
        Row::MaskShrink => masking(Some(MaskFilter::Shrink)),
        Row::Stamp => vec![
            Message::Brush(BrushMessage::Kind(BrushKind::Draw)),
            Message::Studio(StudioMessage::StampToggled(true)),
            Message::Studio(StudioMessage::StampAlongChanged(0.0)),
        ],
        Row::Stamps => vec![
            Message::Brush(BrushMessage::Kind(BrushKind::Draw)),
            Message::Studio(StudioMessage::StampToggled(true)),
            Message::Studio(StudioMessage::StampAlongChanged(0.5)),
        ],
        Row::Cut => vec![Message::RailChosen(Rail::Cut)],
        Row::Part => {
            vec![
                Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)),
                Message::RailChosen(Rail::Part),
            ]
        }
        Row::Measure => vec![Message::Measure(MeasureMessage::Armed(true))],
        Row::Look => vec![Message::Workspace(WorkspaceMessage::Chosen(Workspace::Print))],
        Row::Gizmo => vec![
            Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)),
            Message::RailChosen(Rail::Transform),
        ],
        Row::SketchedStroke => vec![line()],
        Row::SketchedPaint => {
            let mut messages = painting(PaintTouch::Loaded);
            messages.push(line());
            messages
        }
        Row::SketchedStamps => vec![
            Message::Brush(BrushMessage::Kind(BrushKind::Draw)),
            Message::Studio(StudioMessage::StampToggled(true)),
            Message::Studio(StudioMessage::StampAlongChanged(0.5)),
            line(),
        ],
        Row::Picking => {
            let mut messages = painting(PaintTouch::Loaded);
            messages.push(Message::Painting(PaintingMessage::PickArmed));
            messages
        }
        Row::SketchedMask => vec![
            Message::RailChosen(Rail::Mask),
            Message::Sketch(SketchMessage::MaskShape(Some(crate::sketch::Shape::Line))),
        ],
        Row::Insert => vec![
            Message::Keys(KeysMessage::Library(0)),
            Message::Studio(StudioMessage::PresetChosen(palette_place("Simple shapes"))),
        ],
        Row::Place => placing(Insert::Shape(Form::Ball)),
        Row::PlaceCable => placing(Insert::Hung),
        Row::Compound => vec![
            Message::Brush(BrushMessage::Kind(BrushKind::Draw)),
            Message::Studio(StudioMessage::ActionsChosen(
                hani_core::brush::compound::Actions::of(BrushKind::Clay)
                    .expect("Clay is made of actions"),
            )),
        ],
    };
    for message in messages {
        update(&mut app, message);
    }
    app
}

fn state(state: State) -> char {
    match state {
        State::Live => 'L',
        State::Greyed => 'G',
        State::Absent => '-',
    }
}

/// Bar, card and dock, in that order.
fn surfaces(on: Surfaces) -> String {
    [on.bar, on.card, on.dock].into_iter().map(state).collect()
}

fn heeds(heeds: Heeds) -> char {
    match heeds {
        Heeds::Heeded => '+',
        Heeds::Refused => 'x',
    }
}

fn weighs(weighs: Weighs) -> char {
    match weighs {
        Weighs::Strength => 'S',
        Weighs::MaskStrength => 'M',
        Weighs::Opacity => 'O',
    }
}

fn edge(edge: Edge) -> char {
    match edge {
        Edge::Curves => 'c',
        Edge::Profile => 'p',
    }
}

/// The dock alone, for what is drawn nowhere else.
fn dock(on: Surfaces) -> char {
    assert_eq!((on.bar, on.card), (State::Absent, State::Absent), "drawn beyond the dock");
    state(on.dock)
}

/// What the description says of a tool, in the table's columns. Every
/// field is named, so a new one does not compile without a column here.
fn line(takes: &Takes) -> String {
    let Takes {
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
        pressure,
        tilt,
        stamp,
        stroke_shape,
        symmetry,
        mask,
    } = takes;
    format!(
        "{}{}{} {}{}{} {}{} {} {} {}{} {}{} {}{} {}{} {} {} {}{} {}",
        surfaces(radius.number.on),
        heeds(radius.drag),
        heeds(radius.keys),
        weighs(weight.shown),
        surfaces(weight.number.on),
        heeds(weight.drag),
        surfaces(falloff.on),
        edge(falloff.offers),
        surfaces(pattern.choice.on),
        dock(effect.on),
        dock(dabs.on),
        dock(builds_up.on),
        dock(size_from_pressure.on),
        dock(scale_with_model.on),
        dock(lazy.number.on),
        heeds(lazy.heeds),
        heeds(pressure.heeds),
        heeds(tilt.heeds),
        dock(stamp.on),
        state(stroke_shape.on.bar),
        surfaces(symmetry.on),
        heeds(symmetry.keys),
        surfaces(mask.on),
    )
}

/// What each tool takes today. The columns, each a cell:
///
/// - radius: bar, card, dock; the S drag; `[` and `]`
/// - weight: which is shown; bar, card, dock; the U drag, which moves the
///   weight shown
/// - falloff: bar, card, dock; what is offered, the same on all three
/// - pattern: bar, card, dock
/// - effect: the dock
/// - dabs and builds up: the dock
/// - size from pressure and scale with model: the dock
/// - lazy: the dock; heeded by a stroke
/// - pressure, tilt: heeded
/// - stamp: the dock
/// - stroke strip: the bar
/// - symmetry: bar, card, dock; `x`, `y`, `z`
/// - mask controls: bar, card, dock
///
/// `L` live, `G` greyed, `-` not shown; `+` heeded, `x` refused; `S` the
/// strength, `M` the mask's, `O` the opacity; `c` the four curves, `p` the
/// profile, which is the curves, Round and the plateau.
fn today(row: Row) -> &'static str {
    match row {
        Row::Draw => "LLL++ SLLL+ LLLp -LL L LL LL L+ ++ L L L-L+ ---",
        Row::Clay => "LLL++ SLLL+ LLLp -LL L LL LL L+ +x L L L-L+ ---",
        Row::Smooth => "LLL++ SLLL+ LLLp -LL L LL LL L+ ++ L L L-L+ ---",
        Row::Inflate => "LLL++ SLLL+ LLLp -LL L LL LL L+ ++ L L L-L+ ---",
        Row::Pinch => "LLL++ SLLL+ LLLp -LL L LL LL L+ ++ L L L-L+ ---",
        Row::Flatten => "LLL++ SLLL+ LLLp -LL L LL LL L+ +x L L L-L+ ---",
        Row::Move => "LLL++ SLLL+ LLLp -GG - -- GL Gx +x G G L-L+ ---",
        Row::Loaded => "LLL++ OLLL+ LLLc -LL - -- LL L+ ++ - L L-L+ ---",
        Row::Wash => "LLL++ OLLL+ LLLc -LL - -- LL L+ ++ - L L-L+ ---",
        Row::Contrast => "LLL++ OLLL+ LLLc -LL - -- LL L+ ++ - L L-L+ ---",
        Row::Drybrush => "LLL++ OLLL+ LLLc -LL - -- LL L+ ++ - L L-L+ ---",
        Row::Sponge => "LLL++ OLLL+ LLLc -LL - -- LL L+ ++ - L L-L+ ---",
        Row::Fill => "GGGxx OLLL+ GGGc -GG - -- GG L+ xx - G G-Gx ---",
        Row::Airbrush => "LLL++ OLLL+ GGGc -GG - -- LL L+ +x - G L-L+ ---",
        Row::Decal => "LLL++ OLLL+ GGGc -GG - -- GL L+ xx - G L-L+ ---",
        Row::Blend => "LLL++ SLLL+ LLLc -LL - -- LL L+ ++ - L L-L+ ---",
        Row::Mask => "LLL++ MLLL+ LLLp --L - -- GL Gx +x G - L-L+ -LL",
        Row::MaskBlur => "LLL++ MLLL+ LLLp --L - -- GL Gx +x G - L-L+ -LL",
        Row::MaskSharpen => "LLL++ MLLL+ LLLp --L - -- GL Gx +x G - L-L+ -LL",
        Row::MaskGrow => "LLL++ MLLL+ LLLp --L - -- GL Gx +x G - L-L+ -LL",
        Row::MaskShrink => "LLL++ MLLL+ LLLp --L - -- GL Gx +x G - L-L+ -LL",
        Row::Stamp => "GGGxx SGGGx GGGp -GG - -- GG Gx xx L G L-L+ ---",
        Row::Stamps => "LLL++ SGGGx GGGp -GG - -- GL L+ xx L L L-L+ ---",
        Row::Cut => "GGGxx SGGGx GGGp -GG - -- GG Gx xx G - L-L+ ---",
        Row::Part => "---xx S---x ---p --- - -- -- -x xx - - L-L+ ---",
        Row::Measure => "GGGxx SGGGx GGGp -GG G GG GG Gx xx G - G-Gx ---",
        Row::Look => "---xx S---x ---p --- - -- -- -x xx - - ---x ---",
        Row::Gizmo => "---xx S---x ---p --- - -- -- -x xx - - L-L+ ---",
        Row::SketchedStroke => "LLL++ SLLL+ LLLp -LL L LL GL Gx xx L L L-L+ ---",
        Row::SketchedMask => "GGGxx MGGGx GGGp --G - -- GG Gx xx G - L-L+ -LL",
        Row::DecalAsStamp => "LLL++ OLLL+ GGGc -GG - -- GL L+ xx - G L-L+ ---",
        Row::SketchedPaint => "LLL++ OLLL+ LLLc -LL - -- GL Gx xx - L L-L+ ---",
        Row::SketchedStamps => "LLL++ SGGGx GGGp -GG - -- GL Gx xx L L L-L+ ---",
        Row::Picking => "GGGxx OGGGx GGGc -GG - -- GG Gx xx - G G-Gx ---",
        Row::Insert => "LL-++ SGG-x GG-p -G- - -- -- -x xx - G L--+ ---",
        Row::Place => "---xx S---x ---p --- - -- -- -x xx - - L-L+ ---",
        Row::PlaceCable => "LL-++ S---x ---p --- - -- -- -x xx - L L-L+ ---",
        Row::Compound => "LLL++ SLLL+ LLLp -LL L LL LL L+ +x L L L-L+ ---",
    }
}

/// The table, row by row: what the description says of each tool is what
/// it said when the table was written.
#[test]
fn what_each_tool_takes_today() {
    let mut wrong = Vec::new();
    for row in every_row() {
        let said = line(&set_up(row).takes());
        if said != today(row) {
            wrong.push(format!("        Row::{row:?} => \"{said}\","));
        }
    }
    assert!(wrong.is_empty(), "the description now says:\n{}", wrong.join("\n"));
}

/// The mask's strength, in the brush while the mask is in hand and kept
/// with the mask while it is not.
fn mask_strength(app: &Hani) -> f32 {
    app.own(Owner::Mask).strength
}

/// The name the weight `shown` goes by in [`everything_kept`].
fn weight_name(shown: Weighs) -> &'static str {
    match shown {
        Weighs::Strength => "strength",
        Weighs::MaskStrength => "mask strength",
        Weighs::Opacity => "opacity",
    }
}

/// Every number and choice a tool keeps, by name, read so that two can be
/// compared: each probe of [`probes`], the three weights apart, every
/// other tool's strength, size and falloff, the undo entries, and what else a gesture over
/// the view could reach: whether the document is unsaved, Part's key, the
/// mirror on Y and Z, the view, and how Place sets a part down. Not the
/// field itself, which no gesture here touches without an undo entry.
fn everything_kept(app: &Hani) -> Vec<(&'static str, String)> {
    let mut kept: Vec<(&'static str, String)> = probes()
        .into_iter()
        .filter(|probe| probe.name != "weight")
        .map(|probe| (probe.name, (probe.read)(app)))
        .collect();
    kept.sort();
    kept.dedup();
    kept.extend([
        (weight_name(Weighs::Strength), app.own_strength().to_string()),
        (weight_name(Weighs::MaskStrength), mask_strength(app).to_string()),
        (weight_name(Weighs::Opacity), app.painting.opacity.to_string()),
    ]);
    let own = app.brush_owners().strength;
    let others: Vec<(Owner, f32)> = app
        .every_own()
        .into_iter()
        .filter(|(owner, _)| *owner != own && *owner != Owner::Mask)
        .map(|(owner, numbers)| (owner, numbers.strength))
        .collect();
    kept.push(("other strengths", format!("{others:?}")));
    let live = app.owners();
    let sizes: Vec<_> = app
        .every_own()
        .into_iter()
        .filter(|(owner, _)| *owner != live.radius && *owner != live.falloff)
        .map(|(owner, own)| (owner, own.radius, own.falloff, own.round, own.plateau))
        .collect();
    kept.push(("other sizes and falloffs", format!("{sizes:?}")));
    kept.push(("undo entries", app.history.stats().undo_entries.to_string()));
    let mirror = app.symmetry_settings();
    let mirrored = |axis| mirror.axis(axis).to_string();
    let place = &app.inserts;
    kept.extend([
        ("unsaved", app.unsaved.to_string()),
        ("part's key", format!("{:?}", app.key_spec)),
        ("symmetry on Y", mirrored(hani_core::brush::MirrorAxis::Y)),
        ("symmetry on Z", mirrored(hani_core::brush::MirrorAxis::Z)),
        ("view", format!("{:?}", app.camera)),
        (
            "placing",
            format!(
                "{} {} {} {:?} {:?}",
                place.blend, place.lift, place.sag, place.start, place.end
            ),
        ),
    ]);
    kept
}

/// The names of what `act` changed in `app`.
fn changed_by(app: &mut Hani, act: impl FnOnce(&mut Hani)) -> Vec<&'static str> {
    let before = everything_kept(app);
    act(app);
    before
        .into_iter()
        .zip(everything_kept(app))
        .filter(|((_, was), (_, now))| was != now)
        .map(|((name, _), _)| name)
        .collect()
}

/// What a key or drag the description says is `heeded` may change: `moves`
/// and nothing else, or nothing at all.
fn may_change(heeds: Heeds, moves: &[&'static str]) -> Vec<&'static str> {
    match heeds {
        Heeds::Heeded => moves.to_vec(),
        Heeds::Refused => Vec::new(),
    }
}

/// The puck's first button, set to the mirror, pressed and taken in on a
/// frame as the puck's reader delivers it (`run_puck_button`).
fn puck_mirror(app: &mut Hani) {
    app.spacemouse.config.buttons[0] = ButtonAction::ToggleSymmetry;
    app.spacemouse.simulate_press(0);
    app.drive_from_spacemouse(16.0);
}

/// The pen's lower button, set to the mirror, pressed and let go: through
/// the pen's door to `run_puck_button`.
fn pen_mirror(app: &mut Hani) {
    let run = PenAction::Run(ButtonAction::ToggleSymmetry);
    app.pen_buttons.bindings.set(PenButton::Lower, run);
    update(
        app,
        Message::PenButton(PenButtonMessage::Pressed(PenButton::Lower, crate::pen::PenPress::Down)),
    );
    update(
        app,
        Message::PenButton(PenButtonMessage::Pressed(PenButton::Lower, crate::pen::PenPress::Up)),
    );
}

/// A gesture by its name, how it is made, and what it may change.
type Gesture = (&'static str, Box<dyn Fn(&mut Hani)>, Vec<&'static str>);

/// The S and U drags, `[`, `]`, `x` and the puck's and the pen's buttons
/// set to the mirror, for every tool, pressed as keys and dragged with the
/// pointer as a person does (issue 442): each moves
/// the number the description says, and that alone, where it says the
/// drag or key is heeded; and nothing at all, no number of any tool and
/// no undo entry, where it says refused. The description heeds them where
/// the bar shows their number live (`heeded_on`), which
/// [`the_drags_are_heeded_where_the_bar_shows_their_number`] holds it to.
#[test]
fn the_drags_and_keys_do_what_the_description_says() {
    let mut wrong = Vec::new();
    for row in every_row() {
        let said = set_up(row).takes();
        let weight = weight_name(said.weight.shown);
        // The mirror is the document's: a change to it is unsaved.
        let mirror = may_change(said.symmetry.keys, &["symmetry", "undo entries", "unsaved"]);
        let gestures: [Gesture; 7] = [
            (
                "the S drag",
                Box::new(|app| drag_holding(app, "s")),
                may_change(said.radius.drag, &["radius"]),
            ),
            (
                "the U drag",
                Box::new(|app| drag_holding(app, "u")),
                may_change(said.weight.drag, &[weight]),
            ),
            ("`[`", Box::new(|app| key_down(app, "[")), may_change(said.radius.keys, &["radius"])),
            ("`]`", Box::new(|app| key_down(app, "]")), may_change(said.radius.keys, &["radius"])),
            ("`x`", Box::new(|app| key_down(app, "x")), mirror.clone()),
            ("the puck's mirror button", Box::new(puck_mirror), mirror.clone()),
            ("the pen's mirror button", Box::new(pen_mirror), mirror),
        ];
        // One window for the row's gestures, each held to what was there
        // before it.
        let mut app = set_up(row);
        for (what, act, said) in gestures {
            // As if just saved, so that a gesture that leaves work unsaved
            // is seen where the set-up or a gesture before it has already.
            app.unsaved = false;
            let did = changed_by(&mut app, act);
            if did != said {
                wrong.push(format!(
                    "{row:?}: {what} changed {did:?}, and is said to change {said:?}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The description heeds a drag or a key where the bar shows its number
/// live, and only there (issue 442's rule): a number greyed or not shown is
/// not moved by a gesture the person cannot see the end of. A cable on
/// Transform's Place is as thick as the radius, which the bar shows live
/// there (issue 443), so S and the brackets size it by the same rule.
#[test]
fn the_drags_are_heeded_where_the_bar_shows_their_number() {
    let heeded_on = |bar: State| if bar == State::Live { Heeds::Heeded } else { Heeds::Refused };
    for row in every_row() {
        let takes = set_up(row).takes();
        let radius = heeded_on(takes.radius.number.on.bar);
        assert_eq!(takes.radius.drag, radius, "{row:?}: the S drag");
        assert_eq!(takes.radius.keys, radius, "{row:?}: `[` and `]`");
        assert_eq!(takes.weight.drag, heeded_on(takes.weight.number.on.bar), "{row:?}: U");
        assert_eq!(takes.symmetry.keys, heeded_on(takes.symmetry.on.bar), "{row:?}: `x`");
    }
}

/// The surfaces, in the order of [`Surfaces`] and [`super::Keys`].
const SURFACES: [&str; 3] = ["bar", "card", "dock"];

fn each(on: Surfaces) -> [State; 3] {
    [on.bar, on.card, on.dock]
}

fn keys(keys: super::Keys) -> [Option<&'static str>; 3] {
    [keys.bar, keys.card, keys.dock]
}

/// The numbers of the description, each by its name.
fn numbers(takes: &Takes) -> [(&'static str, &Number); 7] {
    [
        ("radius", &takes.radius.number),
        ("weight", &takes.weight.number),
        ("pattern feature", &takes.pattern.feature),
        ("pattern depth", &takes.pattern.depth),
        ("dabs", &takes.dabs),
        ("size from pressure", &takes.size_from_pressure),
        ("lazy", &takes.lazy.number),
    ]
}

/// What a greyed number of the description is greyed as, for the reason
/// it says on hover.
fn greyed_as(name: &str) -> Greyable {
    match name {
        "radius" => Greyable::Radius,
        "weight" => Greyable::Weight,
        "pattern feature" | "pattern depth" => Greyable::PatternNumber,
        "dabs" => Greyable::Effect,
        "size from pressure" => Greyable::SizeFromPressure,
        "lazy" => Greyable::Lazy,
        other => panic!("no number {other:?}"),
    }
}

/// What one surface drew: its numbers, what its tips say, and its greyed
/// controls with what each says on hover.
struct Drew {
    numbers: Vec<Drawn>,
    tips: Vec<String>,
    greyed: Vec<Greyed>,
}

/// What each control greyed with the tool in hand says on hover
/// ([`Hani::why_greyed`]).
type Reasons = Vec<(Greyable, &'static str)>;

fn reasons(app: &Hani) -> Reasons {
    Greyable::ALL.into_iter().map(|control| (control, app.why_greyed(control))).collect()
}

/// The reason `control` gives in `reasons`.
fn reason(reasons: &Reasons, control: Greyable) -> &'static str {
    reasons.iter().find(|(each, _)| *each == control).map(|(_, why)| *why).expect("every control")
}

fn drew<T>(draw: impl FnOnce() -> T) -> Drew {
    let mut tips = Vec::new();
    let mut greyed = Vec::new();
    let numbers = numbers_drawn_by(|| greyed = greyed_tips_drawn_by(|| tips = tips_drawn_by(draw)));
    Drew { numbers, tips, greyed }
}

/// Where the Space card is opened.
const CARD_AT: Vec2 = Vec2::new(400.0, 300.0);

/// The bar, the Space card and the dock's Tool tab, drawn with every
/// panel open. In Paint the card is drawn with the PAINTS menu at the
/// pointer, which has a painter's sizes (`Sizes::menu`).
fn drawn(app: &mut Hani) -> [Drew; 3] {
    app.expanded = [true; PanelSection::ALL.len()];
    let now = app.desk.now;
    if now == Workspace::Paint {
        app.menu = Some(OpenMenu::Palette(CARD_AT));
    }
    [
        drew(|| app.context_bar_items()),
        drew(|| (app.tool_menu(CARD_AT), app.palette_popup())),
        drew(|| app.dock_blocks(now, DockTab::Tool)),
    ]
}

/// One case: its name, its description, what each surface drew, and what
/// each greyed control says on hover.
type Case = (String, Takes, [Drew; 3], Reasons);

/// Every tool, with no pattern chosen and with one, and the stamp laid
/// in a row: its description, what each surface drew, and the reasons.
fn every_case() -> Vec<Case> {
    let mut cases = Vec::new();
    for row in every_row() {
        for pattern in [None, Some(hani_core::PatternKind::Scales)] {
            let mut app = set_up(row);
            if let Some(kind) = pattern {
                update(&mut app, Message::Brush(BrushMessage::Pattern(kind)));
            }
            let takes = app.takes();
            let drew = drawn(&mut app);
            cases.push((format!("{row:?} with {pattern:?}"), takes, drew, reasons(&app)));
        }
    }
    // Along on: the only case that draws `studio.stamp_along`.
    let mut app = set_up(Row::Stamp);
    update(&mut app, Message::Studio(StudioMessage::StampAlongChanged(2.0)));
    assert!(app.studio.stamp_along > 0.0, "Along did not go on");
    let takes = app.takes();
    let drew = drawn(&mut app);
    cases.push(("Stamp with Along on".to_string(), takes, drew, reasons(&app)));
    cases
}

/// How a choice is found on a surface: by a tip one of its controls has,
/// or by the draft key of a number drawn with it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Finder {
    Tip(&'static str),
    Key(&'static str),
}

impl Finder {
    fn found_in(self, drew: &Drew) -> bool {
        match self {
            Finder::Tip(tip) => drew.tips.iter().any(|said| said == tip),
            Finder::Key(key) => drew.numbers.iter().any(|number| number.key == key),
        }
    }
}

/// The Stamp toggle's tip (`stamp_controls`).
const STAMP_TIP: &str = "Press the brush in once, sized and turned by the drag";
/// Along the stroke's tip, under Stamp (`stamp_controls`).
const ALONG_TIP: &str = "A row of stamps along the stroke, at the brush's size";
/// TIP's toggle's tip (`tip_controls`).
const TIP_TIP: &str = "Where the picture is bright the brush works, its top along the stroke";
/// A picture of the picker under TIP and Stamp, greyed (`picture_picker`):
/// live, it says nothing but its name.
const PICTURE_TIP: &str = "This picture across the tip";
/// The same under Stamp.
const PRESSED_TIP: &str = "Press this picture";
/// Radial's Axis (`symmetry_panel`).
const AXIS_TIP: &str = "The axis the radial copies turn about";
/// The largest of a painter's sizes, and of a drybrush's
/// (`paint_sizes`).
const SIZES_TIPS: [&str; 2] = ["5 mm radius", "6 mm radius"];
/// The stroke strip's first choice (`stroke_sketch_bar`).
const STRIP_TIP: &str = super::super::sketch_stroke::DRAWN_TIP;
/// The bar's mirror across X (`mirror_toggles`).
const MIRROR_TIP: &str = "Mirror across X  X";
/// The mask's four filters' (`mask_controls`).
const FILTER_TIP: &str = super::super::tips::MASK_FILTER;
/// Builds up's own tip (`building_controls`).
const BUILDS_UP_TIP: &str = "Each pass over a place adds to the last";
/// The Size panel's "scale with model" (`size_section`).
const SCALE_TIP: &str = super::super::tool_tab::SCALE_WITH_MODEL_TIP;

/// A choice of the description, and how each surface's drawing of it is
/// found: drawn where any of `find` is, and where it is drawn, none of
/// `not` (the other edges of the falloff). Greyed, it says the reason
/// [`Hani::why_greyed`] gives for `why`; one that is never greyed has none.
struct Sought {
    name: &'static str,
    on: Surfaces,
    find: [Vec<Finder>; 3],
    not: [Vec<Finder>; 3],
    why: Option<Greyable>,
}

/// The choices of the description, each with how it is found.
fn sought(takes: &Takes) -> Vec<Sought> {
    use super::super::tips;
    use hani_core::PatternKind::Scales;
    let curves = Finder::Tip(tips::falloff(hani_core::FalloffCurve::Smooth));
    // The profile's own shape: its Smooth has the curve's tip.
    let shapes = Finder::Tip(tips::profile(hani_core::brush::compound::Shape::Round));
    let profile = Finder::Key("studio.plateau");
    let falloff = &takes.falloff;
    // The flat middle is the dock's alone.
    let edge = |state: State, dock: bool| match (state, falloff.offers) {
        (State::Absent, _) => (vec![curves, shapes, profile], vec![]),
        (_, Edge::Curves) => (vec![curves], vec![shapes, profile]),
        (_, Edge::Profile) if dock => (vec![profile, shapes], vec![]),
        (_, Edge::Profile) => (vec![shapes], vec![profile]),
    };
    let [bar, card, dock] =
        [edge(falloff.on.bar, false), edge(falloff.on.card, false), edge(falloff.on.dock, true)];
    let same = |finder: Finder| [vec![finder], vec![finder], vec![finder]];
    let none = || [vec![], vec![], vec![]];
    let pattern_tip = Finder::Tip(tips::pattern(Scales));
    let pattern_label = Finder::Tip(Scales.label());
    let radial = Finder::Key("symmetry.radial");
    let mirror = Finder::Tip(MIRROR_TIP);
    let axis = Finder::Tip(AXIS_TIP);
    // Each side of a levelling brush's plane, drawn with EFFECT where it
    // levels.
    let sides = hani_core::brush::compound::Side::ALL.map(|side| Finder::Tip(tips::side(side)));
    // The PAINTS menu is drawn with the card ([`drawn`]).
    let sizes_on = takes.radius.sizes;
    let sizes = SIZES_TIPS.map(Finder::Tip).to_vec();
    vec![
        Sought {
            name: "falloff",
            on: falloff.on,
            find: [bar.0, card.0, dock.0],
            not: [bar.1, card.1, dock.1],
            why: Some(Greyable::Falloff),
        },
        Sought {
            name: "pattern",
            on: takes.pattern.choice.on,
            find: [vec![pattern_tip, pattern_label], vec![pattern_tip], vec![pattern_tip]],
            not: none(),
            why: Some(Greyable::Pattern),
        },
        Sought {
            name: "effect",
            on: takes.effect.on,
            find: same(Finder::Key("amount.push")).map(|find| [find, sides.to_vec()].concat()),
            not: none(),
            why: Some(Greyable::Effect),
        },
        // TIP is the dock's alone, drawn with EFFECT.
        Sought {
            name: "tip",
            on: Surfaces { bar: State::Absent, card: State::Absent, dock: takes.effect.on.dock },
            find: [vec![], vec![], vec![Finder::Tip(TIP_TIP)]],
            not: none(),
            why: Some(Greyable::Effect),
        },
        Sought {
            name: "builds up",
            on: takes.builds_up.on,
            find: same(Finder::Tip(BUILDS_UP_TIP)),
            not: none(),
            why: Some(Greyable::Effect),
        },
        Sought {
            name: "scale with model",
            on: takes.scale_with_model.on,
            find: same(Finder::Tip(SCALE_TIP)),
            not: none(),
            why: Some(Greyable::Radius),
        },
        Sought {
            name: "paint sizes",
            on: Surfaces { bar: State::Absent, card: sizes_on.menu, dock: sizes_on.dock },
            find: [vec![], sizes.clone(), sizes],
            not: none(),
            why: Some(Greyable::Radius),
        },
        Sought {
            name: "stamp",
            on: takes.stamp.on,
            find: same(Finder::Tip(STAMP_TIP)),
            not: none(),
            why: Some(Greyable::Stamp),
        },
        Sought {
            name: "stroke strip",
            on: takes.stroke_shape.on,
            find: same(Finder::Tip(STRIP_TIP)),
            not: none(),
            why: Some(Greyable::StrokeShape),
        },
        Sought {
            name: "symmetry",
            on: takes.symmetry.on,
            find: [vec![mirror], vec![mirror, radial, axis], vec![radial, axis]],
            not: none(),
            why: Some(Greyable::Symmetry),
        },
        Sought {
            name: "mask",
            on: takes.mask.on,
            find: same(Finder::Tip(FILTER_TIP)),
            not: none(),
            why: None,
        },
    ]
}

/// What a number the description leaves out is drawn under: a choice it
/// describes whole, and so is drawn only where that choice is drawn, and
/// greyed where it is greyed (issue 443), or a tool's own.
#[derive(Debug, Clone, Copy)]
enum Under {
    Stamp,
    Effect,
    Mask,
    Own,
}

impl Under {
    /// What a number under this says on hover where it is greyed: what
    /// it is under says. The mask's and a tool's own are never greyed.
    fn greyed_as(self) -> Option<Greyable> {
        match self {
            Under::Stamp => Some(Greyable::Stamp),
            Under::Effect => Some(Greyable::Effect),
            Under::Mask | Under::Own => None,
        }
    }

    /// How what a number under this is under is drawn on `surface` of
    /// `takes`: a tool's own is live wherever it is drawn.
    fn on(self, takes: &Takes, surface: usize) -> State {
        match self {
            Under::Stamp => each(takes.stamp.on)[surface],
            Under::Effect => each(takes.effect.on)[surface],
            Under::Mask => each(takes.mask.on)[surface],
            Under::Own => State::Live,
        }
    }
}

/// The numbers a surface draws that the description leaves out, each with
/// what it is under and why. A number drawn under a key that is neither the
/// description's nor here, or drawn where what it is under is not, or
/// drawn live where that is greyed, fails [`each_surface_draws_the_numbers_the_description_says`]; and a key
/// here that the description gives fails it too.
const LEFT_OUT: &[(&str, Under, &str)] = &[
    ("studio.stamp_height", Under::Stamp, "under Stamp, which is described whole"),
    ("studio.stamp_along", Under::Stamp, "One every: under Stamp, which is described whole"),
    ("amount.gather", Under::Effect, "an action of EFFECT, which is described whole"),
    ("amount.inflate", Under::Effect, "an action of EFFECT, which is described whole"),
    ("amount.level", Under::Effect, "an action of EFFECT, which is described whole"),
    ("amount.pinch", Under::Effect, "an action of EFFECT, which is described whole"),
    ("amount.plane", Under::Effect, "an action of EFFECT, which is described whole"),
    ("amount.smooth", Under::Effect, "an action of EFFECT, which is described whole"),
    ("mask.amount", Under::Mask, "one of the mask's controls, described whole"),
    ("mask.feather", Under::Own, "a mask's shape's own, on the bar beside its Through"),
    ("mask.feature", Under::Mask, "one of the mask's controls, described whole"),
    ("mask.thinner", Under::Mask, "one of the mask's controls, described whole"),
    ("mask.tint", Under::Mask, "one of the mask's controls, described whole"),
    ("add.blend", Under::Own, "the insert brush's own, as its models are"),
    ("add.lift", Under::Own, "the insert brush's own, as its models are"),
    ("add.sag", Under::Own, "a hung cable's own, as the insert brush's models are"),
    ("key.clearance", Under::Own, "Part's key, a tool's own and no brush's"),
    ("key.depth", Under::Own, "Part's key, a tool's own and no brush's"),
    ("key.radius", Under::Own, "Part's key, a tool's own and no brush's"),
    ("airbrush.flow", Under::Own, "the airbrush's own touch"),
    ("decal.soft", Under::Own, "the decal's own touch"),
    ("paint.fill_like", Under::Own, "the fill's own touch"),
    ("paints.a_line_is_sharper_than", Under::Own, "a touch's own"),
    ("paints.bristle", Under::Own, "a touch's own"),
    ("paints.catches", Under::Own, "a touch's own"),
    ("paints.covers", Under::Own, "a touch's own"),
    ("paints.more_on_edges", Under::Own, "a touch's own"),
    ("paints.reach", Under::Own, "a touch's own"),
    ("paints.runs_out", Under::Own, "a touch's own"),
    ("paints.speck", Under::Own, "a touch's own"),
    ("paints.streaks", Under::Own, "a touch's own"),
    ("paints.toward_light", Under::Own, "a touch's own"),
];

/// Every number the bar, the Space card and the dock draw, for every tool,
/// with no pattern and with one, is one the description says is drawn
/// there, under the key it gives and greyed as it says, or is one it
/// leaves out ([`LEFT_OUT`]) where what it is under is drawn, and greyed
/// where that is; and every number it says is drawn there is. The keys of the choices ([`sought`])
/// are the choices'. No key is both the description's and left out.
#[test]
fn each_surface_draws_the_numbers_the_description_says() {
    let mut wrong = Vec::new();
    let mut unknown: Vec<(&'static str, String)> = Vec::new();
    let cases = every_case();
    for (case, takes, ..) in &cases {
        let described = numbers(takes).into_iter().flat_map(|(_, number)| keys(number.keys));
        let chosen = sought(takes).into_iter().flat_map(|choice| choice.find).flatten();
        let chosen = chosen.filter_map(|finder| match finder {
            Finder::Key(key) => Some(key),
            Finder::Tip(_) => None,
        });
        for key in described.flatten().chain(chosen) {
            if let Some((_, _, why)) = LEFT_OUT.iter().find(|(out, _, _)| *out == key) {
                wrong.push(format!("{case}: {key:?} is described, and left out as {why}"));
            }
        }
    }
    for (case, takes, drew, reasons) in cases {
        let sought = sought(&takes);
        for (surface, drew) in drew.iter().enumerate() {
            let at = format!("{case}, on the {}", SURFACES[surface]);
            // A greyed number says the reason of the one table, and not a
            // wording of its own (issue 443).
            for number in drew.numbers.iter().filter(|number| number.greyed) {
                if !reasons.iter().any(|(_, why)| number.said == Some(*why)) {
                    wrong.push(format!(
                        "{at}: {} is greyed saying {:?}, which is no reason of the table",
                        number.key, number.said
                    ));
                }
            }
            let mut said = Vec::new();
            for (name, number) in numbers(&takes) {
                let state = each(number.on)[surface];
                let key = keys(number.keys)[surface];
                assert_eq!(state == State::Absent, key.is_none(), "{at}: {name}'s key");
                let Some(key) = key else { continue };
                said.push(key);
                let found: Vec<&Drawn> = drew.numbers.iter().filter(|n| n.key == key).collect();
                if found.is_empty() {
                    wrong.push(format!("{at}: {name} is said to be {state:?} and is not drawn"));
                }
                let why = reason(&reasons, greyed_as(name));
                for number in found {
                    if number.greyed != (state == State::Greyed) {
                        wrong.push(format!(
                            "{at}: {name} is said to be {state:?} and is drawn with greyed {}",
                            number.greyed
                        ));
                    }
                    if number.greyed && number.said != Some(why) {
                        wrong.push(format!(
                            "{at}: {name} is greyed saying {:?}, and not {why:?}",
                            number.said
                        ));
                    }
                }
            }
            for number in &drew.numbers {
                let a_choices = sought.iter().any(|choice| {
                    each(choice.on)[surface] != State::Absent
                        && choice.find[surface].contains(&Finder::Key(number.key))
                });
                let out = LEFT_OUT.iter().find(|(key, _, _)| *key == number.key);
                let under = out.map(|(_, under, _)| under.on(&takes, surface));
                let left_out = under.is_some_and(|under| under != State::Absent);
                if under == Some(State::Greyed) && !number.greyed {
                    wrong.push(format!("{at}: {} is drawn live under what is greyed", number.key));
                }
                let why = out.and_then(|(_, under, _)| under.greyed_as());
                if let (true, Some(why)) = (number.greyed, why) {
                    let why = reason(&reasons, why);
                    if number.said != Some(why) {
                        wrong.push(format!(
                            "{at}: {} is greyed saying {:?}, and not {why:?}",
                            number.key, number.said
                        ));
                    }
                }
                if !said.contains(&number.key) && !a_choices && !left_out {
                    unknown.push((number.key, at.clone()));
                }
            }
        }
    }
    unknown.sort();
    unknown.dedup_by(|one, other| one.0 == other.0);
    for (key, first) in unknown {
        wrong.push(format!("{key:?} is drawn, first at {first}, and is neither said nor left out"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Each number is drawn by one spec on every surface that draws it, the
/// one the description carries, for every tool, with no pattern and with
/// one: the same range, the same step, unit and way of writing it.
#[test]
fn each_number_is_drawn_by_the_spec_the_description_carries() {
    let mut wrong = Vec::new();
    for (case, takes, drew, _) in every_case() {
        for (name, number) in numbers(&takes) {
            for (surface, key) in keys(number.keys).into_iter().enumerate() {
                let Some(key) = key else { continue };
                for drawn in drew[surface].numbers.iter().filter(|drawn| drawn.key == key) {
                    if drawn.spec != number.spec {
                        wrong.push(format!(
                            "{case}: {name} on the {} is {:?}, and is said to be {:?}",
                            SURFACES[surface], drawn.spec, number.spec
                        ));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What the description says a number can be is what `update` holds it to,
/// whoever sends the value, for every tool: a strength sent by anything but
/// its field was kept as it came (issue 444).
#[test]
fn each_number_is_held_to_its_spec_by_update() {
    for row in every_row() {
        let mut app = set_up(row);
        let said = app.takes();
        let weight: fn(f32) -> Message = match said.weight.shown {
            Weighs::Opacity => |value| Message::Painting(PaintingMessage::Opacity(value)),
            Weighs::Strength | Weighs::MaskStrength => {
                |value| Message::Brush(BrushMessage::Strength(value))
            }
        };
        type Sent<'a> = (&'a Number, fn(f32) -> Message, fn(&Hani) -> f32);
        let sent: [Sent; 6] = [
            (
                &said.radius.number,
                |value| Message::Brush(BrushMessage::Radius(value)),
                |app| app.brush.radius,
            ),
            (
                &said.pattern.feature,
                |value| Message::Brush(BrushMessage::PatternScale(value)),
                |app| app.brush.pattern.scale_mm,
            ),
            (
                &said.pattern.depth,
                |value| Message::Brush(BrushMessage::PatternDepth(value)),
                |app| app.brush.pattern.depth,
            ),
            (&said.dabs, |v| Message::Studio(StudioMessage::DabsChanged(v)), |app| app.studio.dabs),
            (
                &said.lazy.number,
                |v| Message::Studio(StudioMessage::LazyChanged(v)),
                |app| app.studio.lazy_px,
            ),
            (
                &said.size_from_pressure,
                |v| Message::Studio(StudioMessage::SizeFromPressureChanged(v)),
                |app| app.studio.size_from_pressure,
            ),
        ];
        let mut check = |spec: Spec, message: fn(f32) -> Message, now: &dyn Fn(&Hani) -> f32| {
            for (value, end) in
                [(1000.0, spec.most()), (-1000.0, spec.least()), (f32::NAN, spec.held(0.0))]
            {
                update(&mut app, message(value));
                assert_eq!(now(&app), end, "{row:?}: {:?}", message(value));
            }
        };
        for (number, message, now) in sent {
            check(number.spec, message, &now);
        }
        let shown = said.weight.shown;
        check(said.weight.number.spec, weight, &move |app: &Hani| match shown {
            Weighs::Opacity => app.painting.opacity,
            Weighs::Strength | Weighs::MaskStrength => app.brush.strength,
        });
    }
}

/// Every choice is drawn on each surface where the description says it
/// is shown, and on no other, for every tool, with no pattern and with
/// one; the falloff with the edge it says, and a choice greyed as it
/// says, whether it is found by its number or by its tip; and greyed, it
/// says the reason the one table gives for it (issue 443).
#[test]
fn each_surface_draws_the_choices_the_description_says() {
    let mut wrong = Vec::new();
    for (case, takes, drew, reasons) in every_case() {
        for (surface, drew) in drew.iter().enumerate() {
            for greyed in &drew.greyed {
                if !reasons.iter().any(|(_, why)| *why == greyed.why) {
                    wrong.push(format!(
                        "{case}: {:?} on the {} is greyed saying {:?}, which is no reason of \
                         the table",
                        greyed.name, SURFACES[surface], greyed.why
                    ));
                }
            }
        }
        for choice in sought(&takes) {
            let why = choice.why.map(|control| reason(&reasons, control));
            for (surface, drew) in drew.iter().enumerate() {
                let state = each(choice.on)[surface];
                let found: Vec<Finder> = choice.find[surface]
                    .iter()
                    .copied()
                    .filter(|finder| finder.found_in(drew))
                    .collect();
                let at = format!("{case}: {} on the {}", choice.name, SURFACES[surface]);
                if found.is_empty() != (state == State::Absent) {
                    wrong.push(format!("{at} is said to be {state:?}, and found by {found:?}"));
                }
                if state == State::Absent {
                    continue;
                }
                for not in choice.not[surface].iter().filter(|finder| finder.found_in(drew)) {
                    wrong.push(format!("{at} is drawn with {not:?}, another edge"));
                }
                for finder in found {
                    let key = match finder {
                        Finder::Key(key) => key,
                        Finder::Tip(tip) => {
                            let said = drew.greyed.iter().find(|greyed| greyed.name == tip);
                            let greyed = said.is_some();
                            if greyed != (state == State::Greyed) {
                                wrong.push(format!(
                                    "{at} is said to be {state:?}, and {tip:?} is drawn with \
                                     greyed {greyed}"
                                ));
                            }
                            if let Some(said) = said
                                && Some(said.why) != why
                            {
                                wrong.push(format!(
                                    "{at}: {tip:?} is greyed saying {:?}, and not {why:?}",
                                    said.why
                                ));
                            }
                            continue;
                        }
                    };
                    for number in drew.numbers.iter().filter(|number| number.key == key) {
                        if number.greyed != (state == State::Greyed) {
                            wrong.push(format!(
                                "{at} is said to be {state:?}, and {key} is drawn with greyed {}",
                                number.greyed
                            ));
                        }
                        if number.greyed && number.said != why {
                            wrong.push(format!(
                                "{at}: {key} is greyed saying {:?}, and not {why:?}",
                                number.said
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The draft keys of the sliders on `screen` that answer a press, found by
/// pressing below and to the right of each word in `labels`: a live
/// number's slider sends `FieldMessage::Set` under its key, a greyed
/// one's rail sends nothing.
fn live_keys(screen: &mut Screen<'_>, labels: &[&str]) -> Vec<&'static str> {
    let words = screen.words();
    let mut live = Vec::new();
    for (_, at) in words.iter().filter(|(word, _)| labels.contains(&word.as_str())) {
        let below = (4..=48).step_by(4).flat_map(|dy| {
            [8.0, 60.0, 120.0].map(|dx| Point::new(at.x + dx, at.y + at.height + dy as f32))
        });
        let beside =
            (4..=160).step_by(6).map(|dx| Point::new(at.x + at.width + dx as f32, at.center_y()));
        for point in below.chain(beside).collect::<Vec<_>>() {
            for said in screen.press_at(point) {
                if let Message::Field(FieldMessage::Set(key, ..)) = said {
                    live.push(key.name);
                }
            }
        }
    }
    live.sort();
    live.dedup();
    live
}

/// Tools that between them show each control the Screen test presses, live
/// and greyed, on each surface it is shown on.
const PRESSED: [Row; 11] = [
    Row::Draw,
    Row::Picking,
    Row::Loaded,
    Row::Mask,
    Row::Cut,
    Row::Gizmo,
    Row::SketchedMask,
    Row::Insert,
    Row::Move,
    Row::Fill,
    Row::Measure,
];

/// What a Screen can press: the radius and the weight by their sliders,
/// and each choice found by a tip, with its state on each surface.
fn pressed_states(takes: &Takes) -> Vec<(&'static str, usize, State)> {
    let mut states = Vec::new();
    for (name, number) in [("radius", &takes.radius.number), ("weight", &takes.weight.number)] {
        for (surface, state) in each(number.on).into_iter().enumerate() {
            states.push((name, surface, state));
        }
    }
    for choice in sought(takes) {
        for (surface, state) in each(choice.on).into_iter().enumerate() {
            let by_tip = choice.find[surface].iter().any(|finder| matches!(finder, Finder::Tip(_)));
            if by_tip && state != State::Absent {
                states.push((choice.name, surface, state));
            }
        }
    }
    states
}

/// The radius and the weight, and each choice found by a tip, answer a
/// press on the bar, the Space card and the dock where the description
/// says Live, and not where it says Greyed: for tools that between them
/// show each of them each way on each surface ([`PRESSED`]).
#[test]
fn each_surface_greys_what_the_description_greys() {
    if stands_down("what a tool takes greys") {
        return;
    }
    let mut every = Vec::new();
    for row in every_row() {
        every.extend(pressed_states(&set_up(row).takes()));
    }
    let mut seen = Vec::new();
    let labels = ["Radius", "Strength", "Opacity"];
    for row in PRESSED {
        let mut app = set_up(row);
        app.expanded = [true; PanelSection::ALL.len()];
        let now = app.desk.now;
        app.desk.memory[now as usize].tab = DockTab::Tool;
        let takes = app.takes();
        seen.extend(pressed_states(&takes));
        let choices = sought(&takes);
        for (surface, name) in SURFACES.into_iter().enumerate() {
            // One screen at a time: each holds the one renderer. The card
            // with the PAINTS menu, as `drawn` draws it.
            if now == Workspace::Paint {
                app.menu = Some(OpenMenu::Palette(CARD_AT));
            }
            let mut screen = match surface {
                0 => Screen::of(app.context_bar()),
                1 => Screen::of(
                    iced::widget::column![app.tool_menu(CARD_AT)].push(app.palette_popup()),
                ),
                _ => Screen::of(app.dock()),
            };
            let live = live_keys(&mut screen, &labels);
            for number in [&takes.radius.number, &takes.weight.number] {
                let state = each(number.on)[surface];
                let Some(key) = keys(number.keys)[surface] else { continue };
                assert_eq!(
                    live.contains(&key),
                    state == State::Live,
                    "{row:?}: {key} on the {name} is said to be {state:?}, and its slider \
                     answers {live:?}",
                );
            }
            for choice in &choices {
                let state = each(choice.on)[surface];
                if state == State::Absent {
                    continue;
                }
                let tips: Vec<&'static str> = choice.find[surface]
                    .iter()
                    .filter_map(|finder| match finder {
                        Finder::Tip(tip) => Some(*tip),
                        Finder::Key(_) => None,
                    })
                    .collect();
                // Every button of the first tip drawn: one, or the three
                // mirror planes, or the three axes.
                let drawn = screen.tips();
                let Some(tip) = tips.into_iter().find(|tip| drawn.iter().any(|(at, _)| at == tip))
                else {
                    continue;
                };
                for (_, bounds) in drawn.iter().filter(|(said, _)| said == tip) {
                    assert!(
                        bounds.width > 0.0 && bounds.height > 0.0,
                        "{row:?}: {tip:?} is drawn on the {name} where no press reaches it",
                    );
                    let answers = !screen.press_at(bounds.center()).is_empty();
                    assert_eq!(
                        answers,
                        state == State::Live,
                        "{row:?}: {} on the {name} is said to be {state:?}, and {tip:?} at \
                         {bounds:?} answers a press: {answers}",
                        choice.name,
                    );
                }
            }
        }
    }
    every.sort_by_key(|(name, surface, state)| (*name, *surface, *state as u8));
    every.dedup();
    let missing: Vec<_> = every.iter().filter(|state| !seen.contains(state)).collect();
    assert!(missing.is_empty(), "no tool of PRESSED shows {missing:?}");
}

/// A parameter's value, read so that two can be compared.
type Read = fn(&Hani) -> String;

/// A parameter set off its default in a tool, by the messages its control
/// sends, and read back.
struct Probe {
    name: &'static str,
    row: Row,
    set: Vec<Message>,
    read: Read,
}

fn probe(name: &'static str, row: Row, set: Vec<Message>, read: Read) -> Probe {
    Probe { name, row, set, read }
}

/// One of each parameter the description says is kept, and the three
/// weights, which are kept by which weight is shown.
fn probes() -> Vec<Probe> {
    use hani_core::PatternKind::Scales;
    let studio = Message::Studio;
    let clay = hani_core::brush::compound::Actions::of(BrushKind::Clay).expect("Clay's actions");
    let x = hani_core::brush::MirrorAxis::X;
    let line = Some(crate::sketch::Shape::Line);
    vec![
        probe("radius", Row::Draw, vec![Message::Brush(BrushMessage::Radius(7.25))], |app| {
            app.brush.radius.to_string()
        }),
        probe("weight", Row::Draw, vec![Message::Brush(BrushMessage::Strength(0.37))], |app| {
            app.own_strength().to_string()
        }),
        probe("weight", Row::Mask, vec![Message::Brush(BrushMessage::Strength(0.37))], |app| {
            mask_strength(app).to_string()
        }),
        probe(
            "weight",
            Row::Loaded,
            vec![Message::Painting(PaintingMessage::Opacity(0.37))],
            |app| app.painting.opacity.to_string(),
        ),
        probe(
            "falloff",
            Row::Draw,
            vec![Message::Brush(BrushMessage::Falloff(hani_core::FalloffCurve::Sharp))],
            |app| format!("{:?}", app.brush.falloff),
        ),
        probe("pattern", Row::Draw, vec![Message::Brush(BrushMessage::Pattern(Scales))], |app| {
            format!("{:?}", app.brush.pattern.kind)
        }),
        probe(
            "pattern feature",
            Row::Draw,
            vec![
                Message::Brush(BrushMessage::Pattern(Scales)),
                Message::Brush(BrushMessage::PatternScale(3.5)),
            ],
            |app| app.brush.pattern.scale_mm.to_string(),
        ),
        probe(
            "pattern depth",
            Row::Draw,
            vec![
                Message::Brush(BrushMessage::Pattern(Scales)),
                Message::Brush(BrushMessage::PatternDepth(0.35)),
            ],
            |app| app.brush.pattern.depth.to_string(),
        ),
        probe("effect", Row::Draw, vec![studio(StudioMessage::ActionsChosen(clay))], |app| {
            format!("{:?}", app.made_of_in_hand())
        }),
        probe("dabs", Row::Draw, vec![studio(StudioMessage::DabsChanged(0.35))], |app| {
            app.studio.dabs.to_string()
        }),
        probe("builds up", Row::Draw, vec![studio(StudioMessage::BuildUpToggled(false))], |app| {
            app.studio.build_up.to_string()
        }),
        probe(
            "scale with model",
            Row::Draw,
            vec![Message::Brush(BrushMessage::DynamicRadius(true))],
            |app| app.settings.get(&crate::settings::DYNAMIC_RADIUS).to_string(),
        ),
        probe(
            "size from pressure",
            Row::Draw,
            vec![studio(StudioMessage::SizeFromPressureChanged(0.35))],
            |app| app.studio.size_from_pressure.to_string(),
        ),
        probe("lazy", Row::Draw, vec![studio(StudioMessage::LazyChanged(12.0))], |app| {
            app.studio.lazy_px.to_string()
        }),
        probe("pressure", Row::Draw, vec![Message::Pen(PenMessage::Pressure(false))], |app| {
            app.pressure_enabled.to_string()
        }),
        probe("tilt", Row::Draw, vec![Message::Pen(PenMessage::Tilt(false))], |app| {
            app.tilt_enabled.to_string()
        }),
        probe("stamp", Row::Draw, vec![studio(StudioMessage::StampToggled(true))], |app| {
            app.studio.stamp_on.to_string()
        }),
        probe(
            "stroke shape",
            Row::Draw,
            vec![Message::Sketch(SketchMessage::StrokeShape(line))],
            |app| format!("{:?}", app.sketch.stroke_shape),
        ),
        probe("symmetry", Row::Draw, vec![Message::SymmetryAxisToggled(x)], |app| {
            app.symmetry_settings().axis(hani_core::brush::MirrorAxis::X).to_string()
        }),
        probe(
            "mask controls",
            Row::Mask,
            vec![Message::Mask(MaskMessage::TintChanged(0.8))],
            |app| app.mask_tint.to_string(),
        ),
    ]
}

/// Where the description says each parameter is kept, by name. Every field
/// is named, so a new one does not compile without a line here.
fn said_kept(takes: &Takes) -> Vec<(&'static str, Kept)> {
    let Takes {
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
        pressure,
        tilt,
        stamp,
        stroke_shape,
        symmetry,
        mask,
    } = takes;
    vec![
        ("radius", radius.number.kept),
        ("weight", weight.number.kept),
        ("falloff", falloff.kept),
        ("pattern", pattern.choice.kept),
        ("pattern feature", pattern.feature.kept),
        ("pattern depth", pattern.depth.kept),
        ("effect", effect.kept),
        ("dabs", dabs.kept),
        ("builds up", builds_up.kept),
        ("size from pressure", size_from_pressure.kept),
        ("scale with model", scale_with_model.kept),
        ("lazy", lazy.number.kept),
        ("pressure", pressure.kept),
        ("tilt", tilt.kept),
        ("stamp", stamp.kept),
        ("stroke shape", stroke_shape.kept),
        ("symmetry", symmetry.kept),
        ("mask controls", mask.kept),
    ]
}

/// The name a brush is kept under in [`kept_by_trial`].
const KEPT_AS: &str = "Kept round trip";

/// How big a ball [`kept_by_trial`] keeps: what is kept does not hang on
/// it, and the starting ball's sculpt is about 40 MB a save.
const KEPT_BALL_MM: f32 = 6.0;

/// A window of its own, over a small ball.
fn small_window() -> Hani {
    app_of_its_own_over(KEPT_BALL_MM)
}

/// Where a parameter is kept, found by keeping it: set off its default, the
/// brush kept as a preset and the sculpt saved; then a new window over the
/// same folders, where it is back if it is the settings', and not until the
/// preset is taken up if it is the brush's;
/// and another new window of its own, where the sculpt is opened.
fn kept_by_trial(probe: &Probe, folder: &std::path::Path) -> Kept {
    let name = probe.name;
    let mut first = set_up_in(small_window(), probe.row);
    let default = (probe.read)(&first);
    for message in probe.set.clone() {
        update(&mut first, message);
    }
    let set = (probe.read)(&first);
    assert_ne!(set, default, "{name}: the value did not move off its default");
    update(&mut first, Message::Studio(StudioMessage::PresetNamed(KEPT_AS.to_string())));
    update(&mut first, Message::Studio(StudioMessage::PresetSaved));
    let file = format!("{}-{:?}.hani", name.replace(' ', "-"), probe.row);
    let path = folder.join(file);
    first.save_project(&path);
    assert!(first.status.starts_with("saved"), "{name}: {}", first.status);

    let mut again = set_up_in(app_over(first.places.clone()), probe.row);
    // The settings', which is back whatever is in hand.
    if (probe.read)(&again) == set {
        return Kept::Settings;
    }
    // A test's window is not given the brushes at its start (`Hani::new`).
    again.studio.presets = super::super::presets::Presets::load(&again.places);
    let place = again
        .studio
        .presets
        .palette()
        .iter()
        .position(|(preset, _)| preset.name == KEPT_AS)
        .unwrap_or_else(|| panic!("{name}: the brush kept is not on the palette"));
    update(&mut again, Message::Studio(StudioMessage::PresetChosen(place)));
    let by_preset = (probe.read)(&again) == set;

    let mut other = set_up_in(small_window(), probe.row);
    update(&mut other, Message::Document(DocumentMessage::OpenRecent(path.clone())));
    // The starting ball's sculpts filled the temporary folder in an
    // earlier run; this test wrote it, and takes it away.
    std::fs::remove_file(&path).ok();
    assert!(other.status.starts_with("opened"), "{name}: {}", other.status);
    let by_document = (probe.read)(&other) == set;

    match (by_preset, by_document) {
        (true, false) => Kept::Preset,
        (false, true) => Kept::Document,
        (false, false) => Kept::Not,
        (true, true) => Kept::PresetAndDocument,
    }
}

/// Where each parameter is kept is where the description says, found by
/// keeping it ([`kept_by_trial`]): three windows a parameter, and a small
/// sculpt saved and opened, which makes it the slowest test here. It
/// leaves nothing in the temporary folder.
#[test]
fn where_each_parameter_is_kept() {
    let folder = Scratch::new("what-a-tool-keeps");
    let probes = probes();
    let draw = said_kept(&set_up(Row::Draw).takes());
    for (name, _) in &draw {
        assert!(probes.iter().any(|probe| probe.name == *name), "no probe of {name}");
    }
    let mut wrong = Vec::new();
    for probe in &probes {
        let said = said_kept(&set_up(probe.row).takes())
            .into_iter()
            .find(|(name, _)| *name == probe.name)
            .map(|(_, kept)| kept)
            .unwrap_or_else(|| panic!("the description has no {}", probe.name));
        let found = kept_by_trial(probe, &folder);
        if found != said {
            wrong.push(format!(
                "{} in {:?} is said to be kept {said:?}, and is kept {found:?}",
                probe.name, probe.row
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// [`Greyable::ALL`] holds each control at most once, in the order of this
/// match, which a new control does not compile without. That it leaves none
/// out is not held here. [`reasons`] is built from `ALL`, so
/// `each_surface_draws_the_choices_the_description_says` or
/// `each_surface_draws_the_numbers_the_description_says` fails for a control
/// greyed for a reason `ALL` leaves out: [`reason`] finds none for it
/// ("every control"), or it says "which is no reason of the table".
#[test]
fn greyable_all_holds_each_control_in_its_place() {
    for control in Greyable::ALL {
        let at = match control {
            Greyable::Radius => 0,
            Greyable::Weight => 1,
            Greyable::Falloff => 2,
            Greyable::Pattern => 3,
            Greyable::PatternNumber => 4,
            Greyable::Effect => 5,
            Greyable::Lazy => 6,
            Greyable::SizeFromPressure => 7,
            Greyable::Stamp => 8,
            Greyable::Symmetry => 9,
            Greyable::StrokeShape => 10,
            Greyable::Through => 11,
            Greyable::Colour => 12,
        };
        assert_eq!(Greyable::ALL[at], control);
    }
}

/// What a surface drew greyed under `tip`, if it drew it greyed.
fn greyed_under<'a>(drew: &'a Drew, tip: &str) -> Option<&'a Greyed> {
    drew.greyed.iter().find(|greyed| greyed.name == tip)
}

/// What belongs to Stamp, greyed and on, is drawn greyed in the dock and
/// says Stamp's reason: the picture, Height, Along the stroke and One
/// every. With Stamp off none of it is drawn. Under Move, the mask and
/// Measure, none of which stamps (issue 443).
#[test]
fn what_is_under_a_greyed_stamp_that_is_on_is_drawn_greyed() {
    for row in [Row::Move, Row::Mask, Row::Measure] {
        for on in [true, false] {
            // As an earlier brush would have left it.
            let mut app = set_up(row);
            app.studio.stamp_on = on;
            app.studio.stamp_along = 2.0;
            assert_eq!(app.studio.stamp_on, on, "{row:?}: Stamp was not left {on}");
            assert_eq!(app.takes().stamp.on.dock, State::Greyed, "{row:?}: Stamp in the dock");
            let why = app.why_greyed(Greyable::Stamp);
            let [_, _, dock] = drawn(&mut app);
            for key in ["studio.stamp_height", "studio.stamp_along"] {
                let found: Vec<&Drawn> = dock.numbers.iter().filter(|n| n.key == key).collect();
                assert_eq!(found.is_empty(), !on, "{row:?} with Stamp {on}: {key} drawn");
                for number in found {
                    assert!(number.greyed, "{row:?}: {key} is drawn live under a greyed Stamp");
                    assert_eq!(number.said, Some(why), "{row:?}: what {key} says");
                }
            }
            for tip in [PRESSED_TIP, ALONG_TIP] {
                let drawn = dock.tips.iter().any(|said| said == tip);
                assert_eq!(drawn, on, "{row:?} with Stamp {on}: {tip:?} drawn");
                if on {
                    let greyed = greyed_under(&dock, tip);
                    assert_eq!(greyed.map(|greyed| greyed.why), Some(why), "{row:?}: {tip:?}");
                }
            }
        }
    }
}

/// The Stroke strip's Edit, with a shape chosen, is greyed with the strip
/// and says the strip's reason where the tool in hand lays no run of stamps
/// (Move), and is live under Draw (issue 443).
#[test]
fn the_stroke_strips_edit_says_the_strips_reason() {
    const EDIT_TIP: &str =
        "Keep the finished line up to move its points before the brush is laid along it";
    for (row, greyed) in [(Row::Move, true), (Row::Draw, false)] {
        let mut app = set_up(row);
        app.sketch.stroke_shape = Some(crate::sketch::Shape::Line);
        let said = if greyed { State::Greyed } else { State::Live };
        assert_eq!(app.takes().stroke_shape.on.bar, said, "{row:?}: the strip on the bar");
        let why = app.why_greyed(Greyable::StrokeShape);
        let [bar, _, _] = drawn(&mut app);
        assert!(bar.tips.iter().any(|tip| tip == EDIT_TIP), "{row:?}: Edit is not drawn");
        let found = greyed_under(&bar, EDIT_TIP).map(|greyed| greyed.why);
        assert_eq!(found, greyed.then_some(why), "{row:?}: Edit");
    }
}

/// TIP's picker, with a picture across the tip, is drawn greyed with the
/// toggle and says its reason where the tool in hand lays no brush's
/// make-up (Measure over Sculpt), and live under Draw. With TIP off
/// it is not drawn (issue 443).
#[test]
fn the_picker_under_a_greyed_tip_that_is_on_is_drawn_greyed() {
    if super::super::pressing::stands_down("TIP's picker") {
        return;
    }
    for (row, greyed) in [(Row::Measure, true), (Row::Draw, false)] {
        for on in [true, false] {
            let mut app = set_up(row);
            app.studio.tip_on = on;
            assert_eq!(app.studio.tip_on, on, "{row:?}: TIP was not left {on}");
            let said = if greyed { State::Greyed } else { State::Live };
            assert_eq!(app.takes().effect.on.dock, said, "{row:?}: TIP in the dock");
            let why = app.why_greyed(Greyable::Effect);
            let [_, _, dock] = drawn(&mut app);
            let name = hani_core::brush::alpha::BuiltIn::ALL[0].label();
            let picker = app.dock_blocks(app.desk.now, DockTab::Tool);
            let shown = picker
                .into_iter()
                .any(|block| super::super::pressing::Screen::of(block).shows(name));
            assert_eq!(shown, on, "{row:?} with TIP {on}: the picker drawn");
            let found = greyed_under(&dock, PICTURE_TIP).map(|greyed| greyed.why);
            assert_eq!(found, (on && greyed).then_some(why), "{row:?} with TIP {on}");
        }
    }
}

/// A greyed number says why wherever the pointer rests on it, the field and
/// the slider with the label, and a live one names its key on the label
/// alone, clear of the field. On the bar and in the dock's form.
#[test]
fn a_greyed_number_says_why_all_over() {
    if stands_down("a greyed number's reason") {
        return;
    }
    let mut app = app();
    let covered = |app: &Hani, on: State, inline: bool| {
        let number = app.radius_number(inline, on).expect("a radius");
        let mut screen = Screen::of(number);
        let (words, tips) = (screen.words(), screen.tips());
        let label = words.iter().find(|(word, _)| word == "Radius").expect("its label").1;
        let [(said, at)] = &tips[..] else { panic!("not one tip: {tips:?}") };
        (said.clone(), at.width > label.width + 100.0)
    };
    for inline in [true, false] {
        let (said, all_over) = covered(&app, State::Live, inline);
        assert!(!all_over, "live, {said:?} covers the field, inline {inline}");
    }
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    for inline in [true, false] {
        let (said, all_over) = covered(&app, State::Greyed, inline);
        assert_eq!(said, app.why_greyed(Greyable::Radius));
        assert!(all_over, "greyed, its reason is on the label alone, inline {inline}");
    }
}

/// What trails a greyed number has one tip over it and not two: Print
/// size's *set*, with no model to size.
#[test]
fn what_trails_a_greyed_number_has_its_own_tip_alone() {
    if stands_down("the tips of what trails a number") {
        return;
    }
    let mut app = app();
    let empty = hani_core::Volume::new(app.doc.voxel_size());
    let body = app.doc.active();
    app.doc.replace_volume(body, empty);
    app.refresh_model_radius();
    let mut screen = Screen::of(app.print_size_panel());
    let set = screen.words().into_iter().find(|(word, _)| word == "set").expect("no set").1;
    let tips = screen.tips();
    let over: Vec<_> = tips.iter().filter(|(_, at)| at.contains(set.center())).collect();
    assert_eq!(over.len(), 1, "over set: {over:?}");
    assert_eq!(tips.len(), 2, "the number's reason is gone: {tips:?}");
}
