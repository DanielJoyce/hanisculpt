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
//! Where two surfaces disagree, the table says what each does, and the
//! disagreement is named, with its ticket, in [`DISAGREE`]. Nothing here
//! mends one.

use glam::Vec2;
use hani_core::MaskFilter;
use hani_core::brush::BrushKind;

use iced::Point;

use super::super::pressing::{Screen, stands_down};
use super::super::test_support::{SIZE, app, centre_of_viewport, update};
use super::super::{Hani, SizingTarget, Tool};
use super::{Drag, Edge, Heeds, Kept, Number, State, Surfaces, Takes, Weighs};
use crate::message::{
    MeasureMessage, Message, PaintTouch, PointerEvent, Rail, SketchMessage, StudioMessage,
    Workspace,
};

/// A tool to ask the description about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Row {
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
    Mask,
    MaskBlur,
    MaskSharpen,
    MaskGrow,
    MaskShrink,
    Stamp,
    Cut,
    Part,
    Measure,
    Look,
    Gizmo,
    SketchedStroke,
    SketchedMask,
    Insert,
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
        Rail::Place => Row::Insert,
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

/// Every row: those of each kind, touch, filter, tool and rail, and the
/// ones that are a setting of one (a stamp, a sketch, a part held, a
/// compound brush).
fn every_row() -> Vec<Row> {
    let mut rows: Vec<Row> = BrushKind::ALL.into_iter().map(row_of_kind).collect();
    rows.extend(PaintTouch::ALL.into_iter().map(row_of_touch));
    rows.extend(MaskFilter::ALL.into_iter().map(row_of_filter));
    rows.extend(
        [Tool::Sculpt, Tool::Mask, Tool::Cut, Tool::Part, Tool::Look, Tool::Transform]
            .into_iter()
            .map(row_of_tool),
    );
    rows.extend(Rail::ALL.into_iter().map(row_of_rail));
    rows.extend([Row::Stamp, Row::SketchedStroke, Row::SketchedMask, Row::Compound]);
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
    let mut app = app();
    app.welcome = false;
    let kind = |kind| vec![Message::BrushKindChanged(kind)];
    let painting = |touch| {
        vec![Message::WorkspaceChosen(Workspace::Paint), Message::PaintTouchChosen(touch)]
    };
    let masking = |also: Option<MaskFilter>| {
        let mut messages = vec![Message::RailChosen(Rail::Mask)];
        messages.extend(also.map(Message::MaskFilterChosen));
        messages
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
        Row::Mask => masking(None),
        Row::MaskBlur => masking(Some(MaskFilter::Blur)),
        Row::MaskSharpen => masking(Some(MaskFilter::Sharpen)),
        Row::MaskGrow => masking(Some(MaskFilter::Grow)),
        Row::MaskShrink => masking(Some(MaskFilter::Shrink)),
        Row::Stamp => vec![
            Message::BrushKindChanged(BrushKind::Draw),
            Message::Studio(StudioMessage::StampToggled(true)),
            Message::Studio(StudioMessage::StampAlongChanged(0.0)),
        ],
        Row::Cut => vec![Message::RailChosen(Rail::Cut)],
        Row::Part => {
            vec![Message::WorkspaceChosen(Workspace::Transform), Message::RailChosen(Rail::Part)]
        }
        Row::Measure => vec![Message::Measure(MeasureMessage::Armed(true))],
        Row::Look => vec![Message::WorkspaceChosen(Workspace::Print)],
        Row::Gizmo => vec![
            Message::WorkspaceChosen(Workspace::Transform),
            Message::RailChosen(Rail::Transform),
        ],
        Row::SketchedStroke => vec![Message::Sketch(SketchMessage::StrokeShape(Some(
            crate::sketch::Shape::Line,
        )))],
        Row::SketchedMask => vec![
            Message::RailChosen(Rail::Mask),
            Message::Sketch(SketchMessage::MaskShape(Some(crate::sketch::Shape::Line))),
        ],
        Row::Insert => vec![
            Message::LibraryKey(0),
            Message::Studio(StudioMessage::PresetChosen(palette_place("Simple shapes"))),
        ],
        Row::Compound => vec![
            Message::BrushKindChanged(BrushKind::Draw),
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
        Edge::Shapes => 's',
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
        size_from_pressure,
        lazy,
        pressure,
        tilt,
        stamp,
        stroke_shape,
        symmetry,
        mask,
    } = takes;
    let drag = match weight.drag {
        Drag::Changes(which) => weighs(which),
        Drag::Refused => 'x',
    };
    format!(
        "{}{}{} {}{}{} {}{}{} {} {} {} {} {}{} {}{} {} {} {}{} {}",
        surfaces(radius.number.on),
        heeds(radius.drag),
        heeds(radius.keys),
        weighs(weight.shown),
        surfaces(weight.number.on),
        drag,
        surfaces(falloff.on),
        edge(falloff.offers),
        edge(falloff.dock_offers),
        surfaces(pattern.choice.on),
        dock(effect.on),
        dock(dabs.on),
        dock(size_from_pressure.on),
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
/// - weight: which is shown; bar, card, dock; what the U drag changes
/// - falloff: bar, card, dock; what the bar and card offer; the dock's
/// - pattern: bar, card, dock
/// - effect, dabs, size from pressure: the dock
/// - lazy: the dock; heeded by a stroke
/// - pressure, tilt: heeded
/// - stamp: the dock
/// - stroke strip: the bar
/// - symmetry: bar, card, dock; `x`, `y`, `z`
/// - mask controls: bar, card, dock
///
/// `L` live, `G` greyed, `-` not shown; `+` heeded, `x` refused; `S` the
/// strength, `M` the mask's, `O` the opacity; `c` curves, `s` the
/// profile's shapes, `p` the profile row.
fn today(row: Row) -> &'static str {
    match row {
        Row::Draw => "LLL++ SLLLS LLLsp -LL L L L L+ ++ L L L-L+ ---",
        Row::Clay => "LLL++ SLLLS LLLsp -LL L L L L+ ++ L L L-L+ ---",
        Row::Smooth => "LLL++ SLLLS LLLsp -LL L L L L+ ++ L L L-L+ ---",
        Row::Inflate => "LLL++ SLLLS LLLsp -LL L L L L+ ++ L L L-L+ ---",
        Row::Pinch => "LLL++ SLLLS LLLsp -LL L L L L+ ++ L L L-L+ ---",
        Row::Flatten => "LLL++ SLLLS LLLsp -LL L L L L+ ++ L L L-L+ ---",
        Row::Move => "LLL++ SLLLS LLLss -LL - - L L+ ++ L G L-L+ ---",
        Row::Loaded => "LLL++ OLLLS LLLcc -LL - - L L+ ++ - L L-L+ ---",
        Row::Wash => "LLL++ OLLLS LLLcc -LL - - L L+ ++ - L L-L+ ---",
        Row::Contrast => "LLL++ OLLLS LLLcc -LL - - L L+ ++ - L L-L+ ---",
        Row::Drybrush => "LLL++ OLLLS LLLcc -LL - - L L+ ++ - L L-L+ ---",
        Row::Sponge => "LLL++ OLLLS LLLcc -LL - - L L+ ++ - L L-L+ ---",
        Row::Fill => "LLL++ OLLLS LLLcc -LL - - L L+ ++ - G L-L+ ---",
        Row::Airbrush => "LLL++ OLLLS LLLcc -LL - - L L+ ++ - G L-L+ ---",
        Row::Decal => "LLL++ OLLLS LLLcc -LL - - L L+ ++ - G L-L+ ---",
        Row::Mask => "LLL++ MLLLM LLLcc --L - - L L+ ++ L - L-L+ -LL",
        Row::MaskBlur => "LLL++ MLLLM LLLcc --L - - L L+ ++ L - L-L+ -LL",
        Row::MaskSharpen => "LLL++ MLLLM LLLcc --L - - L L+ ++ L - L-L+ -LL",
        Row::MaskGrow => "LLL++ MLLLM LLLcc --L - - L L+ ++ L - L-L+ -LL",
        Row::MaskShrink => "LLL++ MLLLM LLLcc --L - - L L+ ++ L - L-L+ -LL",
        Row::Stamp => "LLL++ SLLLS LLLsp -LL - - L L+ ++ L G L-L+ ---",
        Row::Cut => "-LL++ S-LLS -LLss -LL - - L L+ ++ L - L-L+ ---",
        Row::Part => "-L-++ S---x ---ss -L- - - - -+ ++ - - L-L+ ---",
        Row::Measure => "-LL++ S-LLS -LLsp -LL L L L L+ ++ L - L-L+ ---",
        Row::Look => "-L-++ S-L-S -L-ss -L- - - - -+ ++ - - L--+ ---",
        Row::Gizmo => "-L-++ S---x ---ss -L- - - - -+ ++ - - L-L+ ---",
        Row::SketchedStroke => "LLL++ SLLLS LLLsp -LL L L L Lx xx L L L-L+ ---",
        Row::SketchedMask => "GGG++ MGGGM GGGcc --L - - L L+ ++ L - L-L+ -LL",
        Row::Insert => "LL-++ SGG-x GG-sp -L- - - - -+ ++ - G L--+ ---",
        Row::Compound => "LLL++ SLLLS LLLsp -LL L L L L+ ++ L L L-L+ ---",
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

/// The pointer moved to `at`, over the viewport.
fn moved(at: Vec2) -> Message {
    Message::Pointer(PointerEvent::Moved { position: iced::Vector::new(at.x, at.y), size: SIZE })
}

/// A drag of S or U by its key's message and ten moves of the pointer to
/// the left, each taken in by a frame as on screen.
fn drag(app: &mut Hani, what: SizingTarget) {
    let middle = Vec2::new(centre_of_viewport().x, centre_of_viewport().y);
    update(app, moved(middle));
    update(app, Message::Frame);
    update(app, Message::SizingStarted(what));
    for step in 1..=10 {
        update(app, moved(middle - Vec2::new(step as f32 * 12.0, 0.0)));
        update(app, Message::Frame);
    }
    update(app, Message::SizingEnded);
}

/// What a gesture did: whether it changed what it was watched for.
fn heeded(changed: bool) -> Heeds {
    if changed { Heeds::Heeded } else { Heeds::Refused }
}

/// The S and U drags, `[`, and `x`, for every tool: each changes what the
/// description says it changes, and nothing where it says refused.
#[test]
fn the_drags_and_keys_do_what_the_description_says() {
    let x = hani_core::brush::MirrorAxis::X;
    for row in every_row() {
        let said = set_up(row).takes();

        let mut app = set_up(row);
        let radius = app.brush.radius;
        drag(&mut app, SizingTarget::Radius);
        assert_eq!(heeded(app.brush.radius != radius), said.radius.drag, "{row:?}: the S drag");

        let mut app = set_up(row);
        let (strength, opacity) = (app.brush.strength, app.painting.opacity);
        drag(&mut app, SizingTarget::Strength);
        let did = match (app.brush.strength != strength, app.painting.opacity != opacity) {
            (false, false) => Drag::Refused,
            (true, false) if app.tool == Tool::Mask => Drag::Changes(Weighs::MaskStrength),
            (true, false) => Drag::Changes(Weighs::Strength),
            (false, true) => Drag::Changes(Weighs::Opacity),
            (true, true) => panic!("{row:?}: the U drag changed two weights"),
        };
        assert_eq!(did, said.weight.drag, "{row:?}: the U drag");

        let mut app = set_up(row);
        let radius = app.brush.radius;
        update(&mut app, Message::BrushRadiusScaled(0.5));
        assert_eq!(heeded(app.brush.radius != radius), said.radius.keys, "{row:?}: `[`");

        let mut app = set_up(row);
        let mirrored = app.symmetry_settings().axis(x);
        update(&mut app, Message::SymmetryAxisToggled(x));
        let now = app.symmetry_settings().axis(x);
        assert_eq!(heeded(now != mirrored), said.symmetry.keys, "{row:?}: `x`");
    }
}

/// The draft keys of the numbers `draw` makes ([`crate::ui::DRAWN_KEYS`]).
fn keys_of<T>(draw: impl FnOnce() -> T) -> Vec<&'static str> {
    crate::ui::DRAWN_KEYS.with(|keys| keys.borrow_mut().clear());
    drop(draw());
    crate::ui::DRAWN_KEYS.with(|keys| keys.take())
}

/// The numbers of the description.
fn numbers(takes: &Takes) -> [&Number; 7] {
    [
        &takes.radius.number,
        &takes.weight.number,
        &takes.pattern.feature,
        &takes.pattern.depth,
        &takes.dabs,
        &takes.size_from_pressure,
        &takes.lazy.number,
    ]
}

/// What the description says the bar, the card and the dock draw, as
/// sorted draft keys; and that a number shown has a key there, and one
/// not shown has none.
fn said_keys(takes: &Takes) -> [Vec<&'static str>; 3] {
    let mut said = [Vec::new(), Vec::new(), Vec::new()];
    for number in numbers(takes) {
        let on = [number.on.bar, number.on.card, number.on.dock];
        let keys = [number.keys.bar, number.keys.card, number.keys.dock];
        for ((state, key), said) in on.into_iter().zip(keys).zip(said.iter_mut()) {
            assert_eq!(state == State::Absent, key.is_none(), "a key where nothing is drawn");
            said.extend(key);
        }
    }
    for keys in &mut said {
        keys.sort();
        keys.dedup();
    }
    said
}

/// Every number the bar, the Space card and the dock draw is drawn under
/// the key the description gives for that surface, and only where it says
/// the number is shown: for every tool, with no pattern and with one.
#[test]
fn each_surface_draws_the_numbers_the_description_says_under_its_keys() {
    let tool_tab = crate::message::DockTab::Tool;
    let mut known: Vec<&'static str> = Vec::new();
    let mut cases = Vec::new();
    for row in every_row() {
        for pattern in [None, Some(hani_core::PatternKind::Scales)] {
            let mut app = set_up(row);
            app.expanded = [true; crate::message::PanelSection::ALL.len()];
            if let Some(kind) = pattern {
                update(&mut app, Message::PatternChanged(kind));
            }
            let said = said_keys(&app.takes());
            known.extend(said.iter().flatten());
            let drawn = [
                keys_of(|| app.context_bar_items()),
                keys_of(|| app.tool_menu(Vec2::new(400.0, 300.0))),
                keys_of(|| app.dock_blocks(app.desk.now, tool_tab)),
            ];
            cases.push((row, pattern, said, drawn));
        }
    }
    known.sort();
    known.dedup();
    for (row, pattern, said, drawn) in cases {
        for ((surface, said), drawn) in ["bar", "card", "dock"].into_iter().zip(said).zip(drawn) {
            let mut drawn: Vec<&'static str> =
                drawn.into_iter().filter(|key| known.contains(key)).collect();
            drawn.sort();
            drawn.dedup();
            assert_eq!(drawn, said, "{row:?} with {pattern:?}: the {surface}'s keys");
        }
    }
}

/// The range the description gives is the one each number holds a value
/// to: the weight's as its own field clamps what is typed, the radius's as
/// `update` clamps it.
#[test]
fn each_range_is_the_one_its_number_holds_to() {
    for row in every_row() {
        let mut app = set_up(row);
        let said = app.takes();

        let range = said.radius.number.range.clone();
        for (value, end) in [(1000.0, *range.end()), (-1000.0, *range.start())] {
            update(&mut app, Message::BrushRadiusChanged(value));
            assert_eq!(app.brush.radius, end, "{row:?}: the radius set to {value}");
        }

        let range = said.weight.number.range.clone();
        for (typed, end) in [("1000", *range.end()), ("-1000", *range.start())] {
            let key = app.weight().key();
            app.drafts.insert(key, typed.to_string());
            let submitted = app.weight().submitted();
            update(&mut app, submitted);
            let now = match said.weight.shown {
                Weighs::Opacity => app.painting.opacity,
                Weighs::Strength | Weighs::MaskStrength => app.brush.strength,
            };
            assert_eq!(now, end, "{row:?}: the weight typed as {typed}");
        }
    }
}

/// Where each parameter is kept, a line each.
#[test]
fn where_each_parameter_is_kept() {
    let kept = |row| {
        let Takes {
            radius,
            weight,
            falloff,
            pattern,
            effect,
            dabs,
            size_from_pressure,
            lazy,
            pressure,
            tilt,
            stamp,
            stroke_shape,
            symmetry,
            mask,
        } = set_up(row).takes();
        vec![
            ("radius", radius.number.kept),
            ("weight", weight.number.kept),
            ("falloff", falloff.kept),
            ("pattern", pattern.choice.kept),
            ("pattern feature", pattern.feature.kept),
            ("pattern depth", pattern.depth.kept),
            ("effect", effect.kept),
            ("dabs", dabs.kept),
            ("size from pressure", size_from_pressure.kept),
            ("lazy", lazy.number.kept),
            ("pressure", pressure.kept),
            ("tilt", tilt.kept),
            ("stamp", stamp.kept),
            ("stroke shape", stroke_shape.kept),
            ("symmetry", symmetry.kept),
            ("mask controls", mask.kept),
        ]
    };
    use Kept::{Document, Not, Preset};
    assert_eq!(
        kept(Row::Draw),
        vec![
            ("radius", Preset),
            ("weight", Preset),
            ("falloff", Preset),
            ("pattern", Not),
            ("pattern feature", Not),
            ("pattern depth", Not),
            ("effect", Preset),
            ("dabs", Preset),
            ("size from pressure", Preset),
            ("lazy", Preset),
            ("pressure", Not),
            ("tilt", Not),
            ("stamp", Preset),
            ("stroke shape", Not),
            ("symmetry", Document),
            ("mask controls", Not),
        ]
    );
    // The weight is kept by which weight it is.
    assert_eq!(set_up(Row::Mask).takes().weight.number.kept, Not);
    assert_eq!(set_up(Row::Loaded).takes().weight.number.kept, Not);
}

/// The draft keys of the sliders on `screen` that answer a press, found by
/// pressing below and to the right of each word in `labels`: a live
/// number's slider sends `FieldSet` under its key, a greyed one's rail
/// sends nothing.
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
                if let Message::FieldSet(key, ..) = said {
                    live.push(key);
                }
            }
        }
    }
    live.sort();
    live.dedup();
    live
}

/// The radius and the weight are live on the bar, the Space card and the
/// dock where the description says Live, and greyed where it says Greyed,
/// by pressing their sliders: for tools that between them show each
/// number live, greyed and not at all on each surface.
#[test]
fn each_surface_greys_the_numbers_the_description_greys() {
    if stands_down("what a tool takes greys") {
        return;
    }
    let labels = ["Radius", "Strength", "Opacity"];
    let sample = [
        Row::Draw,
        Row::Loaded,
        Row::Mask,
        Row::Cut,
        Row::Gizmo,
        Row::SketchedMask,
        Row::Insert,
    ];
    let mut seen = Vec::new();
    for row in sample {
        let mut app = set_up(row);
        app.expanded = [true; crate::message::PanelSection::ALL.len()];
        let now = app.desk.now;
        app.desk.memory[now as usize].tab = crate::message::DockTab::Tool;
        let takes = app.takes();
        // One screen at a time: each holds the one renderer.
        let bar = live_keys(&mut Screen::of(app.context_bar()), &labels);
        let card = live_keys(&mut Screen::of(app.tool_menu(Vec2::new(400.0, 300.0))), &labels);
        let dock = live_keys(&mut Screen::of(app.dock()), &labels);
        let drawn = [bar, card, dock];
        for number in [&takes.radius.number, &takes.weight.number] {
            let on = [number.on.bar, number.on.card, number.on.dock];
            let keys = [number.keys.bar, number.keys.card, number.keys.dock];
            for (((surface, state), key), live) in
                ["bar", "card", "dock"].into_iter().zip(on).zip(keys).zip(&drawn)
            {
                seen.push(state);
                let Some(key) = key else { continue };
                assert_eq!(
                    live.contains(&key),
                    state == State::Live,
                    "{row:?}: {key} on the {surface} is said to be {state:?}, and its slider \
                     answers {:?}",
                    live
                );
            }
        }
    }
    for state in [State::Live, State::Greyed, State::Absent] {
        assert!(seen.contains(&state), "the sample never shows a number {state:?}");
    }
}
