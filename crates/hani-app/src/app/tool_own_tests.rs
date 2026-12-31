// SPDX-License-Identifier: AGPL-3.0-only

//! Each tool's own radius, falloff and strength (issue 446), through the
//! application's messages and pointer events.
//!
//! Before this, the radius and the falloff were one number each for every
//! tool: the radius set with Draw was Smooth's too, and a falloff chosen
//! with the mask in hand put the sculpt brush's Round shape away. Each
//! test here failed on that, and says how.

use hani_core::BrushKind;
use hani_core::FalloffCurve;
use hani_core::brush::compound::{Actions, Shape};
use hani_core::testing::Scratch;
use iced::Vector;

use super::super::adding::Insert;
use super::super::takes::takes_tests::{Row, every_row, set_up_in};
use super::super::test_support::{SIZE, app, centre_of_viewport, key_down, key_up, update};
use super::super::{Hani, Tool};
use super::{Own, Owner};
use crate::app::{
    AddMessage, BrushMessage, DocumentMessage, MeasureMessage, PaintTouch, PaintTouchMessage, Rail,
    SketchMessage, StudioMessage, Workspace, WorkspaceMessage,
};
use crate::app::{PreferencesMessage, ShortcutsMessage};
use crate::message::{Message, PointerEvent};

fn studio(app: &mut Hani, message: StudioMessage) {
    update(app, Message::Studio(message));
}

fn radius(app: &mut Hani, mm: f32) {
    update(app, Message::Brush(BrushMessage::Radius(mm)));
}

fn falloff(app: &mut Hani, curve: FalloffCurve) {
    update(app, Message::Brush(BrushMessage::Falloff(curve)));
}

fn kind(app: &mut Hani, kind: BrushKind) {
    update(app, Message::Brush(BrushMessage::Kind(kind)));
}

fn modifiers(app: &mut Hani, shift: bool, control: bool, alt: bool) {
    update(app, Message::Pointer(PointerEvent::Modifiers { shift, control, alt }));
}

/// Back to Draw on the field in Sculpt, from wherever a row of the table
/// left the window, by the messages a person's clicks send.
pub(super) fn back_to_draw(app: &mut Hani) {
    for message in [
        Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)),
        Message::Measure(MeasureMessage::Armed(false)),
        Message::Sketch(SketchMessage::StrokeShape(None)),
        Message::Sketch(SketchMessage::MaskShape(None)),
        Message::RailChosen(Rail::Brush),
        Message::Add(AddMessage::Chosen(None)),
        Message::Studio(StudioMessage::StampToggled(false)),
        Message::Brush(BrushMessage::Kind(BrushKind::Draw)),
    ] {
        update(app, message);
    }
    assert_eq!((app.tool, app.brush.kind), (Tool::Sculpt, BrushKind::Draw), "not back at Draw");
    assert!(!app.inserting() && !app.stamping(), "not back at Draw on the field");
}

/// Whose numbers a row of the table uses, as a person would say it: the
/// rows that are Draw in another setting use Draw's (a sketched stroke,
/// one stamp at a time, and a shape, which
/// shares the brush's size as the maintainer said on issue 333); the mask's
/// filters use the mask's; every other row is a tool of its own.
fn whose(row: Row) -> Row {
    match row {
        Row::SketchedStroke | Row::Stamp | Row::Place => Row::Draw,
        // Draw given Clay's actions is a brush of Clay's family, with
        // Clay's numbers (issue 578).
        Row::Compound => Row::Clay,
        Row::MaskBlur | Row::MaskSharpen | Row::MaskGrow | Row::MaskShrink => Row::Mask,
        // A touch or a stamp in another setting: a line laid, the paint in
        // hand taken for the decal's colours, the eyedropper armed.
        Row::SketchedPaint | Row::Picking => Row::Loaded,
        Row::DecalAsStamp => Row::Decal,
        Row::SketchedStamps => Row::Stamps,
        row => row,
    }
}

/// Whose falloff a row uses: a row of stamps has a size of its own and
/// Draw's falloff, as one stamp at a time has; every other row uses the
/// falloff of the tool whose size it uses.
fn whose_falloff(row: Row) -> Row {
    match row {
        Row::Stamps | Row::SketchedStamps => Row::Draw,
        row => whose(row),
    }
}

/// The rows whose numbers are the brush's they were made from each time
/// they are set up, and which have none of their own to find again: a part
/// from the palette.
///
/// A brush of Draw given Clay's actions was one too until issue 578, a
/// brush of Clay's family at Draw's numbers, written over Clay's. With it
/// taken out of here, both walks below failed on it: Clay found Draw's.
fn carried(row: Row) -> bool {
    matches!(row, Row::Insert)
}

/// Every row of `app/takes_tests.rs` that reads a radius, each set to a
/// radius of its own in turn, then visited again: each finds the radius
/// last set with a tool whose numbers it uses, and no other's. Draw first
/// and last, so that a row that took Draw's shows.
///
/// Today's rule failed it at the first row after Draw: Clay found the
/// radius set with Draw's successor in the walk, since there was one
/// radius for every tool.
#[test]
fn each_tool_finds_the_radius_it_was_left_at() {
    // A brush of the palette sets the numbers of the tool it is in hand
    // as, which here is Draw's: `a_brush_of_the_palette_sets_its_own_tools_numbers`.
    let rows: Vec<Row> = every_row().into_iter().filter(|row| !carried(*row)).collect();
    let mut app = app();
    let mut set: Vec<(Row, f32)> = Vec::new();
    for (at, row) in rows.iter().enumerate() {
        back_to_draw(&mut app);
        app = set_up_in(app, *row);
        if !app.tool_in_hand().reads().radius {
            continue;
        }
        let mm = 0.5 + 0.25 * at as f32;
        radius(&mut app, mm);
        assert_eq!(app.brush.radius, mm, "{row:?} did not take its radius");
        set.retain(|(whose_, _)| *whose_ != whose(*row));
        set.push((whose(*row), mm));
    }
    let mut wrong = Vec::new();
    for row in rows {
        back_to_draw(&mut app);
        app = set_up_in(app, row);
        if !app.tool_in_hand().reads().radius {
            continue;
        }
        let left = set.iter().find(|(whose_, _)| *whose_ == whose(row)).map(|(_, mm)| *mm);
        if left != Some(app.brush.radius) {
            wrong.push(format!("{row:?} found {} where it was left at {left:?}", app.brush.radius));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Draw's falloff set, then each row that reads a falloff set to another,
/// and Draw taken up again: Draw's is its own, but where the row uses
/// Draw's. And the row, taken up again, finds its own.
///
/// Today's rule failed it at Clay: Draw found Sharp, set with Clay.
#[test]
fn each_tool_finds_the_falloff_it_was_left_at() {
    let mut wrong = Vec::new();
    for row in every_row().into_iter().filter(|row| !carried(*row)) {
        let mut app = app();
        falloff(&mut app, FalloffCurve::Linear);
        app = set_up_in(app, row);
        if !app.tool_in_hand().reads().falloff {
            continue;
        }
        falloff(&mut app, FalloffCurve::Sharp);
        back_to_draw(&mut app);
        let draws = if whose_falloff(row) == Row::Draw {
            FalloffCurve::Sharp
        } else {
            FalloffCurve::Linear
        };
        if app.brush.falloff != draws {
            wrong.push(format!("Draw found {:?} after {row:?}", app.brush.falloff));
        }
        app = set_up_in(app, row);
        if app.brush.falloff != FalloffCurve::Sharp {
            wrong.push(format!("{row:?} found {:?}", app.brush.falloff));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The maintainer's own case on the ticket: a falloff chosen with the mask
/// in hand leaves the sculpt brush's Round shape, and the mask has the
/// falloff it was given when it is taken up again.
///
/// Today's rule failed it: the brush came back with Sharp in place of
/// Round, which `BrushMessage::Falloff` put away whoever's it was.
#[test]
fn a_falloff_chosen_with_the_mask_leaves_the_brushs_round_shape() {
    let mut app = app();
    studio(&mut app, StudioMessage::RoundChosen);
    update(&mut app, Message::RailChosen(Rail::Mask));
    // Never in hand, it starts with the shape in hand, as any tool does.
    assert_eq!(app.profile_in_hand().shape, Shape::Round);
    falloff(&mut app, FalloffCurve::Sharp);
    assert_eq!(app.profile_in_hand().shape, Shape::Sharp);
    update(&mut app, Message::RailChosen(Rail::Brush));
    assert_eq!(app.profile_in_hand().shape, Shape::Round);
    update(&mut app, Message::RailChosen(Rail::Mask));
    assert_eq!(app.brush.falloff, FalloffCurve::Sharp, "the mask lost its falloff");
}

/// A tool never in hand starts with the radius and falloff in hand the
/// first time it is taken up, so that the ring does not jump; its
/// strength is its kind's own. From then on they are its own.
///
/// With the seed taken from the application's first brush in place of
/// the one in hand, it failed at the first assertion: Clay came up at
/// 3 mm.
#[test]
fn a_tool_never_in_hand_starts_with_what_is_in_hand() {
    let mut app = app();
    radius(&mut app, 5.0);
    falloff(&mut app, FalloffCurve::Wide);
    kind(&mut app, BrushKind::Clay);
    assert_eq!(app.effective_brush().radius, 5.0, "the ring jumped when Clay was first taken up");
    assert_eq!(app.brush.falloff, FalloffCurve::Wide);
    assert_eq!(app.brush.strength, BrushKind::Clay.default_strength());
    radius(&mut app, 2.0);
    kind(&mut app, BrushKind::Draw);
    assert_eq!(app.brush.radius, 5.0);
    kind(&mut app, BrushKind::Clay);
    assert_eq!(app.brush.radius, 2.0);
}

/// Shift is Smooth, at the radius of the tool in hand where it reads one
/// and Smooth's own where it does not, and with Smooth's own falloff,
/// Round shape and strength (decided by the maintainer on issue 446,
/// 2026-12-20). Ctrl and Alt change none of it.
///
/// Today's rule failed it on the falloff: Shift over Draw smoothed with
/// Draw's Wide. With the radius taken from Smooth's own it failed on the
/// first assertion, and with the stamp's shape taken from the hand it
/// failed on the Round.
#[test]
fn shift_smooths_at_the_radius_in_hand_with_smooths_own_falloff() {
    let mut app = app();
    kind(&mut app, BrushKind::Smooth);
    radius(&mut app, 2.0);
    falloff(&mut app, FalloffCurve::Sharp);
    update(&mut app, Message::Brush(BrushMessage::Strength(0.4)));
    kind(&mut app, BrushKind::Draw);
    radius(&mut app, 6.0);
    falloff(&mut app, FalloffCurve::Wide);
    studio(&mut app, StudioMessage::RoundChosen);
    for (control, alt) in [(false, false), (true, false), (false, true)] {
        modifiers(&mut app, true, control, alt);
        let brush = app.effective_brush();
        let said = format!("Shift, Ctrl {control}, Alt {alt}");
        assert_eq!(brush.kind, BrushKind::Smooth, "{said}");
        assert_eq!(brush.radius, 6.0, "{said}: not the radius in hand");
        assert_eq!((brush.falloff, brush.strength), (FalloffCurve::Sharp, 0.4), "{said}");
        assert_ne!(app.profile_for(brush).shape, Shape::Round, "{said}: Draw's Round");
    }
    modifiers(&mut app, false, false, false);
    assert_eq!(app.effective_brush().falloff, FalloffCurve::Wide, "Draw's own lost");
    assert_eq!(app.profile_for(app.effective_brush()).shape, Shape::Round);
    // The cut reads no radius: Shift there is Smooth's own.
    update(&mut app, Message::RailChosen(Rail::Cut));
    assert!(!app.tool_in_hand().reads().radius);
    modifiers(&mut app, true, false, false);
    assert_eq!(app.effective_brush().radius, 2.0, "not Smooth's own where none is read");
}

/// A brush of the palette sets the size and falloff of the tool it is in
/// hand as, and of no other: not of the tool in hand before it, nor of
/// the mask, nor of another brush.
///
/// With the numbers set before the kind was changed, as before, it failed
/// on Clay, the brush in hand before, which took the palette brush's size.
#[test]
fn a_brush_of_the_palette_sets_its_own_tools_numbers() {
    let mut app = app();
    let (at, preset) = app
        .studio
        .presets
        .palette()
        .iter()
        .enumerate()
        .find(|(_, (preset, _))| {
            !matches!(preset.kind, BrushKind::Clay | BrushKind::Smooth)
                && preset.size_mm.is_some()
                && preset.profile.shape.curve().is_some()
                && preset.along == 0.0
        })
        .map(|(at, (preset, _))| (at, (*preset).clone()))
        .expect("a brush with a size on the palette, of neither Clay nor Smooth");
    kind(&mut app, BrushKind::Smooth);
    radius(&mut app, 2.0);
    falloff(&mut app, FalloffCurve::Sharp);
    update(&mut app, Message::RailChosen(Rail::Mask));
    radius(&mut app, 1.25);
    falloff(&mut app, FalloffCurve::Wide);
    update(&mut app, Message::RailChosen(Rail::Brush));
    kind(&mut app, BrushKind::Clay);
    radius(&mut app, 4.0);
    falloff(&mut app, FalloffCurve::Linear);

    studio(&mut app, StudioMessage::PresetChosen(at));
    assert_eq!(app.brush.kind, preset.kind);
    let size = preset.size_mm.expect("found with a size").min(app.max_radius());
    assert_eq!(app.brush.radius, size, "the brush's size");
    assert_eq!(Some(app.brush.falloff), preset.profile.shape.curve(), "the brush's falloff");

    kind(&mut app, BrushKind::Clay);
    assert_eq!((app.brush.radius, app.brush.falloff), (4.0, FalloffCurve::Linear), "Clay's");
    kind(&mut app, BrushKind::Smooth);
    assert_eq!((app.brush.radius, app.brush.falloff), (2.0, FalloffCurve::Sharp), "Smooth's");
    update(&mut app, Message::RailChosen(Rail::Mask));
    assert_eq!((app.brush.radius, app.brush.falloff), (1.25, FalloffCurve::Wide), "the mask's");
    update(&mut app, Message::RailChosen(Rail::Brush));
    kind(&mut app, preset.kind);
    assert_eq!(app.brush.radius, size, "its own was not kept");
}

/// S held over Draw and dragged, Smooth taken up under the key, and the
/// drag carried on: the drag goes on from Smooth's own radius, by the
/// travel after the change, and leaves Draw where the drag had brought
/// it. The rest of that question is `sizing_tests.rs`'s (issue 539).
///
/// With the drag anchored on the number moved alone, it failed: Smooth
/// was set from Draw's radius at the start, by the whole travel.
#[test]
fn an_s_drag_goes_on_from_the_tool_taken_up_under_it() {
    let mut app = app();
    kind(&mut app, BrushKind::Smooth);
    radius(&mut app, 2.0);
    kind(&mut app, BrushKind::Draw);
    radius(&mut app, 4.0);
    let middle = centre_of_viewport();
    let to = |left: f32| {
        Message::Pointer(PointerEvent::Moved {
            position: Vector::new(middle.x - left, middle.y),
            size: SIZE,
        })
    };
    update(&mut app, to(0.0));
    update(&mut app, Message::Frame);
    key_down(&mut app, "s");
    for step in 1..=5 {
        update(&mut app, to(12.0 * step as f32));
        update(&mut app, Message::Frame);
    }
    let draws = app.brush.radius;
    assert!(draws < 4.0, "the drag did not move Draw's radius");
    kind(&mut app, BrushKind::Smooth);
    assert_eq!(app.brush.radius, 2.0, "Smooth came up at Draw's radius");
    // The first move after the change is Smooth's, and all of it.
    update(&mut app, to(72.0));
    update(&mut app, Message::Frame);
    let by_twelve = 2.0 * (-12.0_f32 * 0.006).exp();
    assert!((app.brush.radius - by_twelve).abs() < 1.0e-4, "{} by 12 px", app.brush.radius);
    key_up(&mut app, "s");
    kind(&mut app, BrushKind::Draw);
    assert_eq!(app.brush.radius, draws, "Draw's radius moved after Smooth was taken up");
}

/// A finer detail set, which allows a smaller brush than a kept tool was
/// left at, brings that tool out at the most it allows: taken up, and under
/// Shift where the tool in hand reads no radius.
///
/// With Smooth's own radius not held to the document under Shift, it
/// failed on the cut, which smoothed at 16 mm on a lattice that allows 5.
#[test]
fn a_kept_size_is_held_to_the_document_it_is_brought_out_on() {
    let mut app = app();
    kind(&mut app, BrushKind::Smooth);
    radius(&mut app, 16.0);
    assert_eq!(app.brush.radius, 16.0, "the lattice of the fixture allows less than 16 mm");
    kind(&mut app, BrushKind::Draw);
    radius(&mut app, 2.0);
    // The lattice alone, and not by `SizeMessage::Resample`, which would work the
    // whole ball out again at a fifth of the size: what is held is asked of
    // the document in place, however it came to be so fine.
    app.doc = hani_core::Document::from_volume(hani_core::Volume::new(0.05)).into();
    let most = app.max_radius();
    assert!(most < 16.0, "the document allows {most} mm");
    update(&mut app, Message::RailChosen(Rail::Cut));
    modifiers(&mut app, true, false, false);
    assert_eq!(app.effective_brush().radius, most, "Shift over the cut is Smooth's own, unheld");
    modifiers(&mut app, false, false, false);
    back_to_draw(&mut app);
    assert_eq!(app.brush.radius, 2.0, "Draw's own was lost");
    kind(&mut app, BrushKind::Smooth);
    assert_eq!(app.brush.radius, most, "Smooth came out larger than the document allows");
}

/// What Shift blends with in Paint is Paint's Smooth touch, with numbers of
/// its own (issue 575): what is set on Sculpt's Smooth does not reach it,
/// what is set on the touch does, and Sculpt's Smooth is as it was left.
#[test]
fn shift_in_paint_blends_with_the_smooth_touchs_own_numbers() {
    let mut app = app();
    kind(&mut app, BrushKind::Smooth);
    update(&mut app, Message::Brush(BrushMessage::Strength(0.6)));
    falloff(&mut app, FalloffCurve::Sharp);
    kind(&mut app, BrushKind::Draw);
    falloff(&mut app, FalloffCurve::Wide);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    assert_eq!(app.brush.kind, BrushKind::Paint, "Paint opened on a sculpt brush");
    modifiers(&mut app, true, false, false);
    let brush = app.effective_brush();
    assert_eq!(brush.kind, BrushKind::Paint, "Shift in Paint has a sculpt brush");
    // Not taken up yet, it is as it would be first taken up: the falloff in
    // hand, and as strong as Smooth starts.
    let first = BrushKind::Smooth.default_strength();
    assert_eq!((brush.falloff, brush.strength), (app.brush.falloff, first));
    modifiers(&mut app, false, false, false);

    let loaded = app.brush.strength;
    update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Smooth)));
    update(&mut app, Message::Brush(BrushMessage::Strength(0.8)));
    falloff(&mut app, FalloffCurve::Linear);
    update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Loaded)));
    assert_eq!(app.brush.strength, loaded, "Loaded took the Smooth touch's strength");
    modifiers(&mut app, true, false, false);
    let brush = app.effective_brush();
    assert_eq!((brush.falloff, brush.strength), (FalloffCurve::Linear, 0.8), "not the touch's own");
    modifiers(&mut app, false, false, false);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    assert_eq!(app.brush.kind, BrushKind::Draw);
    kind(&mut app, BrushKind::Smooth);
    assert_eq!((app.brush.falloff, app.brush.strength), (FalloffCurve::Sharp, 0.6));
}

/// "Scale with model" scales every tool's size with the model, not only
/// the one in hand: Smooth and Draw both at 2 mm, the model grown under
/// Draw, and Smooth taken up after is the size Draw became (the review of
/// pull request 574, H2).
///
/// With only the size in hand scaled, it failed on Smooth, still at 2 mm.
#[test]
fn scale_with_model_scales_every_tools_size() {
    let mut app = app();
    update(&mut app, Message::Brush(BrushMessage::DynamicRadius(true)));
    kind(&mut app, BrushKind::Smooth);
    radius(&mut app, 2.0);
    kind(&mut app, BrushKind::Draw);
    radius(&mut app, 2.0);
    let grown = app.model_radius * 2.0;
    app.doc.active_volume_mut().seed_sphere(glam::Vec3::ZERO, grown);
    app.doc.active_volume_mut().mark_everything_dirty();
    app.remesh_dirty();
    let draw = app.brush.radius;
    assert!(draw > 3.0, "Draw did not grow with the model: {draw} mm");
    kind(&mut app, BrushKind::Smooth);
    assert_eq!(app.brush.radius, draw, "Smooth kept the size the model had outgrown");
}

/// With the mask up, Shift is the mask's Blur at the mask's own size,
/// falloff and strength: the ring (`app/overlay.rs`, by `effective_brush`)
/// is the brush the mask strokes with (`self.brush`), with none of
/// Smooth's numbers (the review of pull request 574, T2).
///
/// With Smooth's numbers brought out over the mask, it failed on the
/// falloff: the ring Wide, Smooth's, and the stroke Sharp, the mask's.
#[test]
fn with_the_mask_up_the_ring_under_shift_is_the_brush_it_blurs_with() {
    let mut app = app();
    kind(&mut app, BrushKind::Smooth);
    radius(&mut app, 2.0);
    falloff(&mut app, FalloffCurve::Wide);
    update(&mut app, Message::Brush(BrushMessage::Strength(0.7)));
    kind(&mut app, BrushKind::Draw);
    update(&mut app, Message::RailChosen(Rail::Mask));
    radius(&mut app, 4.0);
    falloff(&mut app, FalloffCurve::Sharp);
    modifiers(&mut app, true, false, false);
    assert_eq!(app.mask_op(), hani_core::mask_stroke::MaskOp::Blur);
    let (ring, stroke) = (app.effective_brush(), app.brush);
    assert_eq!(ring.falloff, stroke.falloff, "the ring's falloff is not the blur's");
    assert_eq!((ring.radius, ring.strength), (stroke.radius, stroke.strength));
    assert_eq!(app.profile_for(ring), app.profile_for(stroke));
    assert_eq!((stroke.radius, stroke.falloff), (4.0, FalloffCurve::Sharp), "not the mask's own");
}

/// A tool whose numbers were changed, and how, for a failure to say.
type Changed = (Owner, String);

/// What `act` did to the tools: those of the ones in hand before it whose
/// numbers it changed, each with its numbers before and after; and the
/// tools in hand for the first time after it, each with its numbers.
fn owns_changed_by(
    app: &mut Hani,
    act: impl FnOnce(&mut Hani),
) -> (Vec<Changed>, Vec<(Owner, Own)>) {
    let before = app.every_own();
    act(app);
    let changed = before
        .iter()
        .filter_map(|(owner, own)| {
            let now = app.own(*owner);
            (now != *own).then(|| (*owner, format!("{owner:?} was {own:?} and is {now:?}")))
        })
        .collect();
    let first = app
        .every_own()
        .into_iter()
        .filter(|(owner, _)| !before.iter().any(|(was, _)| was == owner))
        .collect();
    (changed, first)
}

/// A change of workspace is one change of tool: the tool in hand in the
/// workspace left is put away with its numbers as they were, the one in
/// hand in the workspace entered is brought out with its own, and no tool
/// is taken up on the way. A tool in hand for the first time after it is
/// the one in hand, and starts with the size and falloff that were in
/// hand before it (issue 585). Every row, into every other workspace.
///
/// On `main` it failed at every paint tool taken from Paint to Sculpt:
/// the paint brush of Sculpt, never in hand, was taken up on the way, for
/// a moment of Sculpt with Paint's brush still in hand, and kept Paint's
/// numbers as its own.
#[test]
fn a_change_of_workspace_is_one_change_of_tool() {
    let mut wrong = Vec::new();
    for row in every_row() {
        for to in Workspace::ALL {
            let mut app = set_up_in(app(), row);
            if app.desk.now == to {
                continue;
            }
            let in_hand = (app.brush.radius, app.brush.falloff);
            let (changed, first) = owns_changed_by(&mut app, |app| {
                update(app, Message::Workspace(WorkspaceMessage::Chosen(to)))
            });
            let said = format!("{row:?} into {to:?}");
            wrong.extend(changed.into_iter().map(|(_, changed)| format!("{said}: {changed}")));
            let live = app.owners();
            for (owner, own) in first {
                if ![live.radius, live.falloff, live.strength].contains(&owner) {
                    wrong.push(format!("{said}: {owner:?} taken up on the way, at {own:?}"));
                } else if (own.radius, own.falloff) != in_hand {
                    wrong.push(format!("{said}: {owner:?} started at {own:?}, not {in_hand:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A press on any button of the rail, a brush of the palette or a paint of
/// the rack taken up, a part or a cable, an undo, a card and a file opened
/// are each one change of tool or none, sent in any workspace with anything
/// in hand: no tool's numbers are changed by it but those of the one in hand
/// after it, by what brings numbers of its own; and a tool first in hand
/// after it is that one, at the size and falloff that were in hand before
/// (issue 597).
///
/// Before that, the rail's Paint under the mask passed through Draw and came
/// up at Draw's numbers, and what Paint's mode puts down at once (a cable,
/// the rail's Brush) was first brought out there at Paint's.
#[test]
fn a_message_is_one_change_of_tool() {
    let rails = [
        Rail::Brush,
        Rail::Place,
        Rail::Move,
        Rail::Paint,
        Rail::Mask,
        Rail::Transform,
        Rail::Cut,
        Rail::Part,
        Rail::Measure,
    ];
    // What changes no tool, or a tool by way of the document: none passes
    // through one either.
    let folder = Scratch::new("one-change-of-tool");
    let path = folder.join("one.hani");
    app().save_project(&path);
    let others = [
        Message::Undo,
        Message::Preferences(PreferencesMessage::Opened),
        Message::Shortcuts(ShortcutsMessage::Opened),
        Message::Document(DocumentMessage::OpenChosen(Some(path))),
    ];
    let parts = [Insert::Shape(hani_core::solid::Form::Ball), Insert::Laid, Insert::Hung];
    let messages: Vec<Message> = rails
        .into_iter()
        .map(Message::RailChosen)
        .chain(parts.map(|part| Message::Add(AddMessage::Chosen(Some(part)))))
        .chain(others)
        .chain(["Clay", "Rivets", "Simple shapes"].map(|name| {
            let app = app();
            let palette = app.studio.presets.palette();
            let at = palette.iter().position(|(preset, _)| preset.name == name);
            Message::Studio(StudioMessage::PresetChosen(at.expect(name)))
        }))
        .chain([Message::Rack(crate::app::RackMessage::Picked(0))])
        .collect();
    let mut wrong = Vec::new();
    for row in every_row() {
        for message in &messages {
            let mut app = set_up_in(app(), row);
            // Paint and Print have no palette to press a brush of.
            if matches!(message, Message::Studio(_)) && app.desk.now.palette_places().is_none() {
                continue;
            }
            if matches!(message, Message::Undo) {
                update(&mut app, Message::Layers(crate::app::LayersMessage::Added));
            }
            app.unsaved = false;
            let in_hand = (app.brush.radius, app.brush.falloff);
            // The palette's first brush, taken up by the rail where none was
            // in hand before, and a file's own view set the numbers of the
            // tool in hand; and no other's.
            let sets_its_own = match message {
                Message::RailChosen(Rail::Brush) => app.rail_last_brush.0.is_none(),
                Message::Document(DocumentMessage::OpenChosen(_)) | Message::Studio(_) => true,
                _ => false,
            };
            let (changed, first) = owns_changed_by(&mut app, |app| update(app, message.clone()));
            let said = format!("{row:?}, {message:?}");
            let live = app.owners();
            // The brush in hand, too, which with the mask up is under it.
            let brushs = app.owner_of(app.brush.kind);
            let live = [live.radius, live.falloff, live.strength, brushs];
            wrong.extend(
                changed
                    .into_iter()
                    .filter(|(owner, _)| !(sets_its_own && live.contains(owner)))
                    .map(|(_, changed)| format!("{said}: {changed}")),
            );
            for (owner, own) in first {
                if !live.contains(&owner) {
                    wrong.push(format!("{said}: {owner:?} taken up on the way, at {own:?}"));
                } else if !sets_its_own && (own.radius, own.falloff) != in_hand {
                    wrong.push(format!("{said}: {owner:?} started at {own:?}, not {in_hand:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The ticket's two cases (issue 597), by their numbers. The value in hand
/// is the one the ring shows: under the mask the mask's.
#[test]
fn a_tool_first_taken_up_starts_with_what_the_ring_showed() {
    // The rail's Paint in Sculpt, with Draw at 2 mm and the mask up at 0.75.
    let mut app = app();
    radius(&mut app, 2.0);
    falloff(&mut app, FalloffCurve::Wide);
    update(&mut app, Message::RailChosen(Rail::Mask));
    radius(&mut app, 0.75);
    falloff(&mut app, FalloffCurve::Linear);
    update(&mut app, Message::RailChosen(Rail::Paint));
    assert_eq!(app.brush.kind, BrushKind::Paint);
    assert_eq!((app.brush.radius, app.brush.falloff), (0.75, FalloffCurve::Linear), "the ring's");

    // A cable asked for in Paint, which puts it down at once.
    let mut app = super::super::test_support::app();
    radius(&mut app, 2.0);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    radius(&mut app, 1.25);
    falloff(&mut app, FalloffCurve::Sharp);
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Hung))));
    assert_eq!(app.brush.radius, 1.25, "Paint's own moved");
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Hung))));
    assert!(app.inserting(), "no cable in hand");
    assert_eq!(app.brush.radius, 2.0, "the cable came up at Paint's size");
}

/// The reviewer's case on issue 585: the paint brush first taken up in
/// Sculpt starts with Sculpt's numbers in hand, not with Paint's; and
/// each bench's paint brush then finds its own.
///
/// On `main` it failed at "not the numbers in hand": 1.25 mm and Sharp,
/// Paint's.
#[test]
fn the_paint_brush_first_taken_up_in_sculpt_starts_with_sculpts_numbers() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    radius(&mut app, 1.25);
    falloff(&mut app, FalloffCurve::Sharp);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    let sculpts = (app.brush.radius, app.brush.falloff);
    assert_ne!(sculpts, (1.25, FalloffCurve::Sharp), "Sculpt came back at Paint's numbers");
    update(&mut app, Message::RailChosen(Rail::Paint));
    assert_eq!(app.brush.kind, BrushKind::Paint);
    assert_eq!((app.brush.radius, app.brush.falloff), sculpts, "not the numbers in hand");
    radius(&mut app, 6.0);
    falloff(&mut app, FalloffCurve::Wide);
    update(&mut app, Message::RailChosen(Rail::Brush));
    assert_eq!((app.brush.radius, app.brush.falloff), sculpts, "Draw's own lost");
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    assert_eq!((app.brush.radius, app.brush.falloff), (1.25, FalloffCurve::Sharp), "Paint's");
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(&mut app, Message::RailChosen(Rail::Paint));
    assert_eq!((app.brush.radius, app.brush.falloff), (6.0, FalloffCurve::Wide), "Sculpt's");
}

/// The maintainer's case on issue 578: Clay left at 1 mm and Linear, Draw
/// at 3 mm and Wide, and Draw given Clay's actions. The brush made is of
/// Clay's family and comes out with Clay's own numbers, by the door every
/// change of tool goes through; Draw keeps its own, and Clay its own.
///
/// On `main` it failed on the first assertion: the brush made kept
/// Draw's size and falloff, 3 mm and Wide, and wrote them over Clay's.
#[test]
fn a_brush_given_another_familys_actions_takes_that_familys_numbers() {
    let mut app = app();
    kind(&mut app, BrushKind::Clay);
    radius(&mut app, 1.0);
    falloff(&mut app, FalloffCurve::Linear);
    kind(&mut app, BrushKind::Draw);
    radius(&mut app, 3.0);
    falloff(&mut app, FalloffCurve::Wide);
    let clay = Actions::of(BrushKind::Clay).expect("Clay is made of actions");
    studio(&mut app, StudioMessage::ActionsChosen(clay));
    assert_eq!(app.brush.kind, BrushKind::Clay);
    assert_eq!((app.brush.radius, app.brush.falloff), (1.0, FalloffCurve::Linear), "not Clay's");
    kind(&mut app, BrushKind::Draw);
    assert_eq!((app.brush.radius, app.brush.falloff), (3.0, FalloffCurve::Wide), "Draw's");
    kind(&mut app, BrushKind::Clay);
    assert_eq!((app.brush.radius, app.brush.falloff), (1.0, FalloffCurve::Linear), "Clay's");
}

/// A brush's actions changed, to Clay's and to Draw's, with each row in
/// hand: every tool that had been in hand before has the numbers it had,
/// and the change of tool, where it is one, only puts one tool's away and
/// brings another's out (issue 578). Clay and Draw are each other's other
/// family, so every row changes family under one of the two.
///
/// On `main` it failed at every row with a sculpt brush of the other
/// family in hand or under the tool: the new family's size, falloff and
/// strength became the old's.
#[test]
fn a_change_of_actions_changes_no_tools_numbers() {
    let mut wrong = Vec::new();
    for row in every_row() {
        for family in [BrushKind::Clay, BrushKind::Draw] {
            let actions = Actions::of(family).expect("made of actions");
            let mut app = app();
            for (brush, mm, curve) in [
                (BrushKind::Clay, 1.0, FalloffCurve::Linear),
                (BrushKind::Draw, 3.0, FalloffCurve::Wide),
            ] {
                kind(&mut app, brush);
                radius(&mut app, mm);
                falloff(&mut app, curve);
            }
            app = set_up_in(app, row);
            let (changed, _) = owns_changed_by(&mut app, |app| {
                studio(app, StudioMessage::ActionsChosen(actions));
            });
            let said = format!("{row:?} given {family:?}'s actions");
            wrong.extend(changed.into_iter().map(|(_, changed)| format!("{said}: {changed}")));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
