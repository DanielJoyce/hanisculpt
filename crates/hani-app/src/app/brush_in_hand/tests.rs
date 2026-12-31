// SPDX-License-Identifier: AGPL-3.0-only

//! The brush a workspace was left with, through the application's
//! messages and the pointer: that each bench finds its own whole, by every
//! way in and out of it, and that nothing of a change of workspace is left
//! armed or half done.
//!
//! **The whole brush is read here, field by field, from where the
//! application keeps it** ([`Whole`]), and not by `Hani::brush_held`, the
//! reading the mend keeps and takes back: a field that reading forgot
//! would be forgotten by both sides of every comparison (the lesson of
//! issue 315).

use hani_core::brush::alpha::{Alpha, BuiltIn};
use hani_core::brush::compound::Actions;
use hani_core::solid::Form;
use hani_core::testing::Scratch;
use hani_core::{BrushKind, FalloffCurve, Pattern, PatternKind};
use proptest::prelude::*;
use proptest::test_runner::TestCaseResult;
use std::hash::{DefaultHasher, Hash, Hasher};

use super::super::picture_in_hand::Bench;
use super::super::presets::{Preset, Presets};
use super::super::row_tests::{CENTRE, app, drag, line, moved, pressed, released, set, update};
use super::super::test_support::digest;
use super::super::{Hani, Insert, MapName, Tool};
use crate::app::KeepMessage;
use crate::app::{
    AddMessage, BrushMessage, DocumentMessage, Rail, RevolveMessage, SizeMessage, StudioMessage,
    WorkbenchMessage, Workspace, WorkspaceMessage,
};
use crate::message::Message;

/// A change made by name, so that a failure says which.
type Named = (&'static str, fn(&mut Hani));

/// Everything of the brush in hand, as the application holds it.
#[derive(Debug, Clone, PartialEq)]
struct Whole {
    kind: BrushKind,
    /// The size, strength, falloff and round of its kind, which are its
    /// kind's own (`app/tool_own.rs`): under the mask, or with a cable or a
    /// row of stamps in hand, the ones kept for it.
    radius: f32,
    strength: f32,
    falloff: FalloffCurve,
    custom: Option<Actions>,
    round: bool,
    plateau: f32,
    pattern: Pattern,
    build_up: bool,
    dabs: f32,
    lazy_px: f32,
    size_from_pressure: f32,
    stamp_on: bool,
    stamp_height: f32,
    stamp_along: f32,
    picture: String,
    built_in: Option<BuiltIn>,
    own: Option<MapName>,
    /// The picture's heights, by a hash of them, so that a failure prints
    /// in a line.
    alpha: u64,
    tip_on: bool,
    from: Option<String>,
}

/// The numbers the brush `kind` has now, in hand or kept.
fn own_of(app: &Hani, kind: BrushKind) -> (f32, f32, FalloffCurve, bool, f32) {
    let own = app.own(app.owner_of(kind));
    (own.radius, own.strength, own.falloff, own.round, own.plateau)
}

fn whole(app: &Hani) -> Whole {
    let (radius, strength, falloff, round, plateau) = own_of(app, app.brush.kind);
    let studio = &app.studio;
    Whole {
        kind: app.brush.kind,
        radius,
        strength,
        falloff,
        custom: studio.custom,
        round,
        plateau,
        pattern: app.brush.pattern,
        build_up: studio.build_up,
        dabs: studio.dabs,
        lazy_px: studio.lazy_px,
        size_from_pressure: studio.size_from_pressure,
        stamp_on: studio.stamp_on,
        stamp_height: studio.stamp_height,
        stamp_along: studio.stamp_along,
        picture: studio.alpha_name.clone(),
        built_in: studio.built_in,
        own: studio.own_in_hand,
        alpha: heights(&studio.alpha),
        tip_on: studio.tip_on,
        from: app.kept_as.from.clone(),
    }
}

/// A hash of a picture's heights.
fn heights(alpha: &Alpha) -> u64 {
    let mut hasher = DefaultHasher::new();
    format!("{alpha:?}").hash(&mut hasher);
    hasher.finish()
}

fn enter(app: &mut Hani, workspace: Workspace) {
    update(app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
}

/// Where on the palette the brush called `name` is.
fn named(app: &Hani, name: &str) -> usize {
    app.studio
        .presets
        .palette()
        .iter()
        .position(|(preset, _)| preset.name == name)
        .unwrap_or_else(|| panic!("the palette has {name}"))
}

fn choose(app: &mut Hani, name: &str) {
    let at = named(app, name);
    set(app, StudioMessage::PresetChosen(at));
    assert_eq!(app.kept_as.from.as_deref(), Some(name));
}

/// Where on the palette the first brush that adds a shape is.
fn a_shape(app: &Hani) -> usize {
    app.studio
        .presets
        .palette()
        .iter()
        .position(|(preset, _)| {
            preset
                .add
                .is_some_and(|setup| matches!(setup.what, super::super::adding::Kind::Shape(_)))
        })
        .expect("the palette has a brush that adds a shape")
}

/// A short drag across the middle of the model.
fn across() -> Vec<[f32; 2]> {
    line(CENTRE, [CENTRE[0] + 60.0, CENTRE[1]], 6)
}

/// Which change of the active body's paint it is on.
fn paint_laid(app: &Hani) -> u64 {
    app.doc.active_volume().paint().revision()
}

/// Clay, changed in every way a brush can be: its size, strength and
/// falloff, the amounts and the stroke, the picture across its tip.
fn clay_changed(app: &mut Hani) {
    choose(app, "Clay");
    update(app, Message::Brush(BrushMessage::Radius(6.5)));
    update(app, Message::Brush(BrushMessage::Strength(0.61)));
    update(app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Sharp)));
    set(app, StudioMessage::LazyChanged(17.0));
    set(app, StudioMessage::SizeFromPressureChanged(0.4));
    set(app, StudioMessage::DabsChanged(0.3));
    update(app, Message::Brush(BrushMessage::Pattern(PatternKind::Hair)));
    update(app, Message::Brush(BrushMessage::PatternScale(3.5)));
    update(app, Message::Brush(BrushMessage::PatternDepth(0.4)));
    set(app, StudioMessage::TipToggled(true));
    set(app, StudioMessage::StampChosen(BuiltIn::Scale));
    assert_eq!(app.live_brush_name(), "CLAY, CHANGED");
}

/// Issue 296, the first probe on it: *Rivets*, Paint and back, then Clay
/// with the picture across its tip and Scale picked, Paint and back. The
/// rail took up *Rivets*, the brush last lit on a way out, and the picture
/// was the only thing of Clay that came back (by these messages on
/// `8e1f8d8`).
#[test]
fn clay_with_the_scale_across_its_tip_comes_back_whole() {
    let mut app = app();
    choose(&mut app, "Rivets");
    enter(&mut app, Workspace::Paint);
    enter(&mut app, Workspace::Sculpt);
    choose(&mut app, "Clay");
    set(&mut app, StudioMessage::TipToggled(true));
    set(&mut app, StudioMessage::StampChosen(BuiltIn::Scale));
    assert_eq!(app.studio.built_in, Some(BuiltIn::Scale));
    let left = whole(&app);
    let name = app.live_brush_name();
    assert_eq!(name, "CLAY, CHANGED");
    enter(&mut app, Workspace::Paint);
    assert_eq!(app.brush.kind, BrushKind::Paint);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(whole(&app), left);
    assert_eq!(app.live_brush_name(), name);
    assert_eq!(app.rail_lit(), Rail::Brush);
}

/// Issue 296, the second probe: a kept stamp brush with the star picked
/// over it. It came back as Draw with Stamp off, since no brush of the
/// palette was lit when Sculpt was left.
#[test]
fn a_kept_stamp_with_the_star_picked_over_it_comes_back_whole() {
    let mut app = app();
    choose(&mut app, "Rivets");
    set(&mut app, StudioMessage::StampChosen(BuiltIn::Star));
    let left = whole(&app);
    assert!(left.stamp_on);
    let name = app.live_brush_name();
    assert_eq!(name, "RIVETS, CHANGED");
    enter(&mut app, Workspace::Paint);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(whole(&app), left);
    assert_eq!(app.live_brush_name(), name);
    assert_eq!(app.changed_from().map(|(_, from, _)| from.name).as_deref(), Some("Rivets"));
    // And Revert means what it meant: *Rivets*, as it was kept.
    update(&mut app, Message::Keep(KeepMessage::Revert));
    assert_eq!(app.studio.built_in, Some(BuiltIn::Rivet));
    assert_eq!(app.live_brush_name(), "RIVETS");
}

/// Every way a brush can be changed comes back, with the paint brush's
/// own in Paint between.
#[test]
fn every_change_of_a_brush_comes_back_and_paint_has_its_own() {
    let mut app = app();
    clay_changed(&mut app);
    let left = whole(&app);
    enter(&mut app, Workspace::Paint);
    let paint = whole(&app);
    // A paint tool never in hand starts with the size and falloff in
    // hand, and with the paint brush's own strength (issue 446).
    let numbers =
        Whole { strength: BrushKind::Paint.default_strength(), round: false, ..left.clone() };
    assert_eq!(
        paint,
        first_paint(&left, &numbers, &whole(&self::app())),
        "Paint's brush is not the one it starts with"
    );
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(whole(&app), left);
}

/// A brush taken up has its own pattern, or none: it had the pattern of the
/// brush before it (issue 445). By the palette, by a classic brush's message
/// and by the rail, with the pattern kept with a brush its own again.
#[test]
fn a_brush_taken_up_has_its_own_pattern_or_none() {
    let scales = Pattern { kind: PatternKind::Scales, scale_mm: 4.0, depth: 0.5 };
    let patterned = |app: &mut Hani| {
        choose(app, "Clay");
        update(app, Message::Brush(BrushMessage::Pattern(scales.kind)));
        update(app, Message::Brush(BrushMessage::PatternScale(scales.scale_mm)));
        update(app, Message::Brush(BrushMessage::PatternDepth(scales.depth)));
        assert_eq!(app.live_brush_name(), "CLAY, CHANGED");
    };
    let mut app = app();
    patterned(&mut app);
    save_as(&mut app, "Hide");
    for (road, taken_up) in [
        ("the palette", (|app| choose(app, "Draw")) as fn(&mut Hani)),
        ("the kind", |app| update(app, Message::Brush(BrushMessage::Kind(BrushKind::Inflate)))),
        ("Move", |app| update(app, Message::RailChosen(Rail::Move))),
        ("Paint", |app| enter(app, Workspace::Paint)),
    ] {
        enter(&mut app, Workspace::Sculpt);
        choose(&mut app, "Hide");
        assert_eq!(app.brush.pattern, scales, "before {road}");
        assert_eq!(app.live_brush_name(), "HIDE");
        taken_up(&mut app);
        assert_eq!(app.brush.pattern, Pattern::default(), "{road}");
    }
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(app.brush.pattern, scales, "Sculpt's own was lost in Paint");
}

/// Paint, Sculpt, Paint: the paint brush, changed, is found as it was.
#[test]
fn the_paint_brush_changed_is_found_as_it_was_left() {
    let mut app = app();
    clay_changed(&mut app);
    let sculpts = whole(&app);
    enter(&mut app, Workspace::Paint);
    update(&mut app, Message::Brush(BrushMessage::Radius(9.0)));
    update(&mut app, Message::Brush(BrushMessage::Strength(0.33)));
    update(&mut app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Wide)));
    set(&mut app, StudioMessage::LazyChanged(5.0));
    set(&mut app, StudioMessage::StampChosen(BuiltIn::Bolt));
    let paints = whole(&app);
    assert_eq!(paints.kind, BrushKind::Paint);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(whole(&app), sculpts);
    enter(&mut app, Workspace::Paint);
    assert_eq!(whole(&app), paints);
    assert_eq!(app.rail_lit(), Rail::Paint);
}

/// Review of pull request 331, its third ticket: Paint's first brush was
/// 3 mm whatever the model's size. On `main` the paint brush the first
/// time Paint is opened is the brush in hand with the paint brush's kind
/// taken up (`BrushMessage::Kind`), and so of the size of the shaping brush,
/// which is the model's. It is again: here against that road itself, on a
/// second application changed the same way.
#[test]
fn paints_first_brush_is_the_shaping_brush_made_the_paint_brush() {
    let changed = |app: &mut Hani| {
        update(app, Message::Brush(BrushMessage::Radius(7.25)));
        update(app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Wide)));
        set(app, StudioMessage::LazyChanged(11.0));
        update(app, Message::Brush(BrushMessage::Pattern(PatternKind::Weave)));
    };
    let mut app = app();
    changed(&mut app);
    enter(&mut app, Workspace::Paint);
    let mut main = self::app();
    changed(&mut main);
    update(&mut main, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
    assert_eq!(app.brush.radius, 7.25, "Paint's first brush is not the shaping brush's size");
    assert_eq!(whole(&app), whole(&main));
}

/// And a mesh taken in before Paint is first opened sets the size of
/// Paint's first brush, as it sets the shaping brush's.
#[test]
fn a_mesh_taken_in_before_paint_is_opened_sizes_its_first_brush() {
    let mut app = app();
    let mut volume = hani_core::Volume::new(0.5);
    volume.seed_sphere(glam::Vec3::ZERO, 6.0);
    volume.mark_everything_dirty();
    app.adopt_import(crate::app::document_io::Imported {
        volume,
        report: hani_core::voxelise::VoxeliseReport { longest_mm: 100.0, ..Default::default() },
        source: std::path::PathBuf::from("taken-in.stl"),
        elapsed_ms: 0.0,
        resting_up: None,
    });
    assert_eq!(app.brush.radius, 5.0);
    enter(&mut app, Workspace::Paint);
    assert_eq!(app.brush.kind, BrushKind::Paint);
    assert_eq!(app.brush.radius, 5.0, "Paint's first brush is not the model's size");
}

/// Issue 298: Sculpt left with the mask up comes back to the mask over its
/// own brush, and the mask put down leaves Clay, and a drag sculpts and
/// lays no paint. It left the paint brush in hand, and a drag laid paint
/// (by these messages on `8e1f8d8`).
#[test]
fn the_mask_put_down_in_sculpt_after_paint_leaves_sculpts_brush() {
    let mut app = app();
    clay_changed(&mut app);
    update(&mut app, Message::RailChosen(Rail::Mask));
    assert_eq!(app.tool, Tool::Mask);
    let left = whole(&app);
    enter(&mut app, Workspace::Paint);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(app.rail_lit(), Rail::Mask, "Sculpt did not come back to its mask");
    assert_eq!(whole(&app), left, "the brush under the mask");
    update(&mut app, Message::RailChosen(Rail::Mask));
    assert_eq!(app.tool, Tool::Sculpt, "the mask was not put down");
    assert_eq!(app.brush.kind, BrushKind::Clay, "the mask put down left another brush in hand");
    assert_eq!(whole(&app), left);
    assert_eq!(app.brush.strength, 0.61, "the strength in hand is the mask's");
    let (field, paint) = (digest(&app), paint_laid(&app));
    drag(&mut app, &across(), 1);
    assert_ne!(digest(&app), field, "a drag in Sculpt did not sculpt");
    assert_eq!(paint_laid(&app), paint, "a drag in Sculpt laid paint");
}

/// Whatever tool Sculpt was left with comes back over its brush, and the
/// brush comes back under it: Move, the mask, Cut and Measure, by Paint;
/// and from each the Brush button finds Clay as it was changed.
#[test]
fn every_tool_sculpt_is_left_with_comes_back_over_its_brush() {
    for tool in Workspace::Sculpt.rail() {
        let mut app = app();
        clay_changed(&mut app);
        let clay = whole(&app);
        update(&mut app, Message::RailChosen(*tool));
        assert_eq!(app.rail_lit(), *tool);
        let left = whole(&app);
        for between in [Workspace::Paint, Workspace::Transform, Workspace::Print] {
            enter(&mut app, between);
            enter(&mut app, Workspace::Sculpt);
            assert_eq!(app.rail_lit(), *tool, "{tool:?} by {between:?}");
            assert_eq!(whole(&app), left, "{tool:?} by {between:?}");
        }
        // Back to the brush by the rail, as the tool is put down.
        match tool {
            Rail::Mask | Rail::Measure => update(&mut app, Message::RailChosen(*tool)),
            _ => update(&mut app, Message::RailChosen(Rail::Brush)),
        }
        assert_eq!(app.rail_lit(), Rail::Brush, "{tool:?}");
        assert_eq!(whole(&app), clay, "{tool:?}: the brush under it");
    }
}

/// A part in hand in Sculpt, a shape baked in, is in hand over its brush
/// when Sculpt is come back to; and the brush under it is the one it was.
#[test]
fn a_part_in_hand_in_sculpt_is_in_hand_again() {
    let mut app = app();
    let shape = a_shape(&app);
    set(&mut app, StudioMessage::PresetChosen(shape));
    let part = app.inserts.what;
    assert!(part.is_some());
    update(&mut app, Message::Brush(BrushMessage::Radius(4.25)));
    let left = whole(&app);
    for between in [Workspace::Paint, Workspace::Transform, Workspace::Print] {
        enter(&mut app, between);
        enter(&mut app, Workspace::Sculpt);
        assert_eq!(app.inserts.what, part, "by {between:?}");
        assert_eq!(whole(&app), left, "by {between:?}");
    }
    // And with the rail's Move between: the Brush button takes it up again.
    update(&mut app, Message::RailChosen(Rail::Move));
    assert_eq!(app.inserts.what, None);
    update(&mut app, Message::RailChosen(Rail::Brush));
    assert_eq!(app.inserts.what, part);
    assert_eq!(whole(&app), left);
}

/// Found by the property test below: Sculpt left with the paint brush in
/// hand, which its rail does not offer and a message can put there, over a
/// shape baked in. The rail falls back to Brush on the way back, which takes
/// up the brush kept under the paint brush with its part; the brush comes
/// back as it was left, and the part it did not have is not left in hand
/// under it.
#[test]
fn sculpt_left_with_the_paint_brush_over_a_part_has_no_part_again() {
    let mut app = app();
    let shape = a_shape(&app);
    set(&mut app, StudioMessage::PresetChosen(shape));
    assert!(app.inserts.what.is_some());
    update(&mut app, Message::RailChosen(Rail::Paint));
    assert_eq!(app.inserts.what, None);
    let left = whole(&app);
    for by in [Workspace::Transform, Workspace::Paint, Workspace::Print] {
        enter(&mut app, by);
        enter(&mut app, Workspace::Sculpt);
        assert_eq!(whole(&app), left, "by {by:?}");
        assert_eq!(app.inserts.what, None, "a part under the paint brush, by {by:?}");
    }
}

/// Transform and Print have Sculpt's brush, whole, and a change to it
/// there is Sculpt's, by Paint between or not.
#[test]
fn transform_and_print_share_sculpts_brush() {
    for there in [Workspace::Transform, Workspace::Print] {
        for by_paint in [false, true] {
            let mut app = app();
            clay_changed(&mut app);
            let left = whole(&app);
            enter(&mut app, there);
            assert_eq!(whole(&app), left, "{there:?}");
            update(&mut app, Message::Brush(BrushMessage::Radius(3.75)));
            set(&mut app, StudioMessage::LazyChanged(2.0));
            set(&mut app, StudioMessage::StampChosen(BuiltIn::Bar));
            let changed = whole(&app);
            assert_eq!(changed.radius, 3.75);
            if by_paint {
                enter(&mut app, Workspace::Paint);
            }
            enter(&mut app, Workspace::Sculpt);
            assert_eq!(whole(&app), changed, "{there:?}, by Paint {by_paint}");
        }
    }
}

/// A brush that adds, taken up in Transform, is Sculpt's brush, with its
/// part: taken up there by the palette, it is in hand in Sculpt.
#[test]
fn a_brush_taken_up_in_transform_is_sculpts_with_its_part() {
    let mut app = app();
    clay_changed(&mut app);
    enter(&mut app, Workspace::Transform);
    let shape = a_shape(&app);
    set(&mut app, StudioMessage::PresetChosen(shape));
    let part = app.inserts.what;
    assert!(part.is_some());
    let there = whole(&app);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(app.inserts.what, part);
    assert_eq!(whole(&app), there);
}

/// A stroke open when the workspace is changed is ended there, as letting
/// go ends it: one thing to undo, which undoes the whole of it, and the
/// moves and the release after it do nothing in the workspace entered.
#[test]
fn a_stroke_open_on_the_way_out_is_ended_there() {
    for to in [Workspace::Paint, Workspace::Transform, Workspace::Print] {
        let mut app = app();
        choose(&mut app, "Clay");
        let before = digest(&app);
        let paint = paint_laid(&app);
        let path = across();
        update(&mut app, moved(path[0]));
        update(&mut app, Message::Frame);
        update(&mut app, pressed(path[0]));
        for at in &path[1..4] {
            update(&mut app, moved(*at));
            update(&mut app, Message::Frame);
        }
        enter(&mut app, to);
        assert!(app.drag.is_none(), "{to:?}: the drag went on");
        for _ in 0..4 {
            update(&mut app, Message::Frame);
        }
        let ended = digest(&app);
        assert_ne!(ended, before, "{to:?}: the stroke made nothing");
        for at in &path[4..] {
            update(&mut app, moved(*at));
            update(&mut app, Message::Frame);
        }
        update(&mut app, released());
        for _ in 0..4 {
            update(&mut app, Message::Frame);
        }
        assert_eq!(digest(&app), ended, "{to:?}: the moves after went on");
        assert_eq!(paint_laid(&app), paint, "{to:?}: the moves after laid paint");
        update(&mut app, Message::Undo);
        assert_eq!(digest(&app), before, "{to:?}: one undo is not the whole stroke");
        assert!(!app.history.can_undo(), "{to:?}: a second thing to undo");
    }
}

/// The paint brush's stroke open on the way out of Paint is ended there
/// too, and Sculpt's brush does not take it on.
#[test]
fn a_paint_stroke_open_on_the_way_out_is_ended_there() {
    let mut app = app();
    enter(&mut app, Workspace::Paint);
    let field = digest(&app);
    let path = across();
    update(&mut app, moved(path[0]));
    update(&mut app, Message::Frame);
    update(&mut app, pressed(path[0]));
    for at in &path[1..4] {
        update(&mut app, moved(*at));
        update(&mut app, Message::Frame);
    }
    enter(&mut app, Workspace::Sculpt);
    assert!(app.drag.is_none());
    for at in &path[4..] {
        update(&mut app, moved(*at));
        update(&mut app, Message::Frame);
    }
    update(&mut app, released());
    for _ in 0..4 {
        update(&mut app, Message::Frame);
    }
    assert_eq!(digest(&app), field, "Sculpt's brush took the paint stroke on");
}

/// Save as new under `name`, by the keeping row.
fn save_as(app: &mut Hani, name: &str) {
    update(app, Message::Keep(KeepMessage::SaveAsOpened));
    update(app, Message::Keep(KeepMessage::SaveAsNamed(name.to_string())));
    update(app, Message::Keep(KeepMessage::SaveAsKept));
    assert_eq!(app.kept_as.from.as_deref(), Some(name), "{}", app.status);
}

/// The name of the kept brush that Save would write over and Revert take
/// up, as the keeping row reads it.
fn changed_from(app: &Hani) -> Option<String> {
    app.changed_from().map(|(_, from, _)| from.name)
}

/// A kept brush forgotten while away: the brush comes back as it was
/// left, taken up as a brush that is gone, and Save and Revert answer for
/// it as for any such brush, by its family's.
#[test]
fn a_kept_brush_forgotten_while_away() {
    let mut app = app();
    clay_changed(&mut app);
    save_as(&mut app, "My clay");
    update(&mut app, Message::Brush(BrushMessage::Radius(5.5)));
    assert_eq!(changed_from(&app).as_deref(), Some("My clay"));
    let left = whole(&app);
    enter(&mut app, Workspace::Paint);
    let mine = named(&app, "My clay");
    set(&mut app, StudioMessage::PresetRemoved(mine));
    assert!(app.studio.presets.palette().iter().all(|(preset, _)| preset.name != "My clay"));
    enter(&mut app, Workspace::Sculpt);
    // All but the name, which another brush may now be given.
    assert_eq!(whole(&app), Whole { from: None, ..left }, "forgotten");
    assert_eq!(changed_from(&app).as_deref(), Some("Clay"));
}

/// A brush that came with the application, saved over and then restored
/// while away (forgetting the user's version is how it is restored): the
/// brush comes back as it was left, and Revert takes up Clay as it came.
#[test]
fn a_kept_brush_restored_while_away() {
    let mut app = app();
    clay_changed(&mut app);
    update(&mut app, Message::Keep(KeepMessage::Save));
    assert_eq!(changed_from(&app), None, "saved, and not changed");
    update(&mut app, Message::Brush(BrushMessage::Radius(5.5)));
    let left = whole(&app);
    enter(&mut app, Workspace::Paint);
    let clay = named(&app, "Clay");
    set(&mut app, StudioMessage::PresetRemoved(clay));
    assert!(app.status.contains("back as it came"), "{}", app.status);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(whole(&app), left, "restored");
    assert_eq!(app.live_brush_name(), "CLAY, CHANGED");
    update(&mut app, Message::Keep(KeepMessage::Revert));
    assert_eq!(app.live_brush_name(), "CLAY");
    assert_eq!(app.studio.lazy_px, 0.0, "Revert did not take up Clay as it came");
}

/// A kept brush written over while away, here on the disk by hand and read
/// again in Paint: the brush comes back as it was left, still taken up as
/// that name.
#[test]
fn a_kept_brush_written_over_while_away() {
    let mut app = app();
    clay_changed(&mut app);
    save_as(&mut app, "My clay");
    update(&mut app, Message::Brush(BrushMessage::Radius(5.5)));
    let left = whole(&app);
    enter(&mut app, Workspace::Paint);
    let written = Preset { size_mm: Some(2.0), ..Preset::plain("My clay") };
    Presets::write(&app.places, &written).expect("the brush is written");
    set(&mut app, StudioMessage::BrushesReloaded);
    let at = named(&app, "My clay");
    assert_eq!(app.studio.presets.palette()[at].0.size_mm, Some(2.0), "it was not written over");
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(whole(&app), left, "written over");
    assert_eq!(app.brush.kind, BrushKind::Clay);
    assert_eq!(app.kept_as.from.as_deref(), Some("My clay"));
}

/// A new sculpt begun, or a file opened, while away does not change what the
/// brush is and does, its cross-section and its strength among it. Its size
/// starts afresh, from the one in hand, as every tool's does with another
/// document (issue 579).
#[test]
fn a_new_sculpt_or_a_file_opened_while_away() {
    let directory = Scratch::new("brush-comes-back");
    let path = directory.join("saved.hani");
    let mut app = app();
    app.save_project(&path);
    for message in [
        Message::Document(DocumentMessage::NewSculpt),
        Message::Document(DocumentMessage::OpenRecent(path.clone())),
    ] {
        clay_changed(&mut app);
        let left = whole(&app);
        enter(&mut app, Workspace::Paint);
        update(&mut app, Message::Brush(BrushMessage::Radius(2.25)));
        update(&mut app, Message::Brush(BrushMessage::Falloff(FalloffCurve::Wide)));
        update(&mut app, message);
        let radius = app.brush.radius;
        assert_ne!(radius, left.radius, "{}", app.status);
        enter(&mut app, Workspace::Sculpt);
        assert_ne!(left.falloff, FalloffCurve::Wide, "the two brushes have one falloff");
        assert_eq!(whole(&app), Whole { radius, ..left }, "{}", app.status);
    }
}

/// Sculpt's brush is back in hand before the rail takes Brush up over it.
/// With the paint brush still in hand there, Brush would take up the
/// palette's first brush, and with it the strength that brush was kept
/// with, into its kind's slot: the strength the kind was last used at,
/// which is not the brush's, would be lost.
#[test]
fn the_rail_takes_nothing_up_from_the_palette_on_the_way_back() {
    let mut app = app();
    let first = app.studio.presets.palette()[0].0.name.clone();
    choose(&mut app, &first);
    let kind = app.brush.kind;
    assert_ne!(kind, BrushKind::Clay);
    // A version of it that says its strength.
    update(&mut app, Message::Brush(BrushMessage::Strength(0.31)));
    update(&mut app, Message::Keep(KeepMessage::Save));
    assert_eq!(app.studio.presets.palette()[0].0.strength, Some(0.31), "{}", app.status);
    update(&mut app, Message::Brush(BrushMessage::Strength(0.73)));
    choose(&mut app, "Clay");
    enter(&mut app, Workspace::Paint);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(app.live_brush_name(), "CLAY");
    update(&mut app, Message::Brush(BrushMessage::Kind(kind)));
    assert_eq!(app.brush.strength, 0.73);
}

/// The longest side of the model, as the working size field takes it.
fn longest(app: &Hani) -> f32 {
    let (lo, hi) = app.doc.active_volume().surface_bounds().expect("a model");
    (hi - lo).max_element()
}

/// The model made another size while a brush is kept: the kept brushes are
/// scaled with it as the brush in hand is, the other bench's and the one
/// the rail keeps under Move.
#[test]
fn the_model_resized_while_away_resizes_the_brush_kept() {
    let mut app = app();
    choose(&mut app, "Clay");
    update(&mut app, Message::Brush(BrushMessage::Radius(8.0)));
    update(&mut app, Message::RailChosen(Rail::Move));
    update(&mut app, Message::Brush(BrushMessage::Radius(6.0)));
    enter(&mut app, Workspace::Paint);
    update(&mut app, Message::Brush(BrushMessage::Radius(4.0)));
    let half = longest(&app) * 0.5;
    update(&mut app, Message::Size(SizeMessage::Longest(half)));
    assert!((app.brush.radius - 2.0).abs() < 1.0e-3, "{}", app.status);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(app.rail_lit(), Rail::Move);
    assert!((app.brush.radius - 3.0).abs() < 1.0e-3, "Move: {}", app.brush.radius);
    update(&mut app, Message::RailChosen(Rail::Brush));
    assert_eq!(app.brush.kind, BrushKind::Clay);
    assert!((app.brush.radius - 4.0).abs() < 1.0e-3, "under Move: {}", app.brush.radius);
}

/// A file opened while away whose lattice is finer than the brush kept is
/// large: the brush comes back at the size in hand, held to that lattice.
#[test]
fn a_file_with_a_finer_lattice_opened_while_away_holds_the_brush_kept_to_it() {
    let directory = Scratch::new("brush-kept-fine");
    let path = directory.join("fine.hani");
    let mut fine = app();
    fine.doc.rescale(0.125, &mut fine.history);
    fine.save_project(&path);
    let most = fine.max_radius();
    assert!(most < 4.0, "{most}");

    let mut app = app();
    update(&mut app, Message::Brush(BrushMessage::Radius(20.0)));
    assert_eq!(app.brush.radius, 20.0);
    enter(&mut app, Workspace::Paint);
    update(&mut app, Message::Document(DocumentMessage::OpenRecent(path.clone())));
    assert!(app.status.starts_with("opened"), "{}", app.status);
    assert_eq!(app.max_radius(), most);
    let in_hand = app.brush.radius;
    assert!(in_hand <= most, "{in_hand}");
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(app.brush.radius, in_hand);
}

/// A mesh taken in sets the brush in hand to a twentieth of it, and the
/// brush kept for the other bench too.
#[test]
fn a_mesh_taken_in_sets_the_brush_kept_too() {
    let mut app = app();
    enter(&mut app, Workspace::Paint);
    update(&mut app, Message::Brush(BrushMessage::Radius(1.5)));
    enter(&mut app, Workspace::Transform);
    let mut volume = hani_core::Volume::new(0.5);
    volume.seed_sphere(glam::Vec3::ZERO, 6.0);
    volume.mark_everything_dirty();
    app.adopt_import(crate::app::document_io::Imported {
        volume,
        report: hani_core::voxelise::VoxeliseReport { longest_mm: 100.0, ..Default::default() },
        source: std::path::PathBuf::from("taken-in.stl"),
        elapsed_ms: 0.0,
        resting_up: None,
    });
    assert_eq!(app.brush.radius, 5.0);
    enter(&mut app, Workspace::Paint);
    assert_eq!(app.brush.kind, BrushKind::Paint);
    assert_eq!(app.brush.radius, 5.0);
}

/// Issue 266: the revolve's axis is put away on the way out of Transform,
/// armed or with a line half drawn, and the line is not spun into a body
/// by the release that comes after.
#[test]
fn the_revolve_is_put_away_on_the_way_out_of_transform() {
    for to in [Workspace::Sculpt, Workspace::Paint, Workspace::Print] {
        for half_drawn in [false, true] {
            let mut app = app();
            enter(&mut app, Workspace::Transform);
            let bodies = app.doc.body_count();
            update(&mut app, Message::Revolve(RevolveMessage::Armed(true)));
            assert!(app.revolve.armed);
            if half_drawn {
                update(&mut app, moved([460.0, 150.0]));
                update(&mut app, pressed([460.0, 150.0]));
                for step in 1..=20 {
                    update(&mut app, moved([460.0, 150.0 + step as f32 * 10.0]));
                }
                assert!(app.sketch.sketcher.is_up());
            }
            enter(&mut app, to);
            assert!(!app.revolve.armed, "{to:?}: the revolve is still armed");
            assert!(app.revolve_layer().is_none(), "{to:?}: its axis is drawn");
            assert!(!app.sketch.sketcher.is_up(), "{to:?}: the profile is still up");
            update(&mut app, released());
            for _ in 0..4 {
                update(&mut app, Message::Frame);
            }
            assert_eq!(app.doc.body_count(), bodies, "{to:?}: the release revolved a body");
            // And a drag in Sculpt is the brush's.
            if to == Workspace::Sculpt {
                let field = digest(&app);
                drag(&mut app, &across(), 1);
                assert_ne!(digest(&app), field, "a drag in Sculpt drew a profile");
                assert_eq!(app.doc.body_count(), bodies);
            }
        }
    }
}

/// Review of pull request 331, its first hold: the Place road lost the
/// brush. In Transform the rail's Place takes a part up over the brush the
/// three shaping workspaces share, and taking one up put the amounts of
/// that brush away for good: by Sculpt, Transform, Place, the gizmo and
/// Sculpt, Rivets came back as Draw with Stamp off, Crease without its
/// amounts, and Clay without the picture across its tip. A part is over
/// the brush and does not change it: each comes back whole.
#[test]
fn the_place_road_leaves_the_brush_whole() {
    let brushes: [Named; 3] = [
        ("Rivets", |app| choose(app, "Rivets")),
        ("Crease", |app| choose(app, "Crease")),
        ("Clay with the tip", |app| {
            choose(app, "Clay");
            set(app, StudioMessage::TipToggled(true));
            set(app, StudioMessage::StampChosen(BuiltIn::Scale));
        }),
    ];
    for (name, taken_up) in brushes {
        let mut app = app();
        taken_up(&mut app);
        let left = whole(&app);
        let shown = app.live_brush_name();
        enter(&mut app, Workspace::Transform);
        update(&mut app, Message::RailChosen(Rail::Place));
        assert!(app.inserting(), "{name}: Place took no part up");
        assert!(!app.stamping(), "{name}: a part and a stamp in hand at once");
        update(&mut app, Message::RailChosen(Rail::Transform));
        assert!(!app.inserting(), "{name}: the gizmo left the part in hand");
        assert_eq!(whole(&app), left, "{name}: the gizmo taken up");
        enter(&mut app, Workspace::Sculpt);
        assert_eq!(whole(&app), left, "{name}: back in Sculpt");
        assert_eq!(app.live_brush_name(), shown, "{name}");
    }
}

/// And left with the part in hand: Sculpt finds the brush under it.
#[test]
fn sculpt_finds_the_brush_under_transforms_part() {
    let mut app = app();
    choose(&mut app, "Crease");
    let left = whole(&app);
    enter(&mut app, Workspace::Transform);
    update(&mut app, Message::RailChosen(Rail::Place));
    enter(&mut app, Workspace::Sculpt);
    assert!(!app.inserting());
    assert_eq!(whole(&app), left);
}

/// Review of pull request 331, its second hold: Transform left with Place
/// in hand, and Rivets taken up in Sculpt, came back with the part taken up
/// again and Rivets' stamp taken back over it, a part and a stamp in hand
/// at once (`inserting=true stamp_on=true stamping=true`, by these
/// messages on `d728df6`). The part is over the brush: Stamp is off under
/// it, and the gizmo taken up leaves Rivets as it was.
#[test]
fn transform_left_with_place_takes_the_part_up_over_the_brush() {
    let mut app = app();
    enter(&mut app, Workspace::Transform);
    update(&mut app, Message::RailChosen(Rail::Place));
    enter(&mut app, Workspace::Sculpt);
    choose(&mut app, "Rivets");
    let rivets = whole(&app);
    assert!(rivets.stamp_on);
    enter(&mut app, Workspace::Transform);
    assert_eq!(app.rail_lit(), Rail::Place);
    assert!(app.inserting());
    assert!(!app.studio.stamp_on, "Rivets' stamp was taken back over the part");
    assert!(!app.stamping());
    update(&mut app, Message::RailChosen(Rail::Transform));
    assert_eq!(whole(&app), rivets);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(whole(&app), rivets);
}

/// Issue 334: the workbench opened put the part in hand away by a road of
/// its own, which did not give back the brush under it: Rivets was left with
/// Stamp off.
#[test]
fn the_workbench_leaves_the_brush_under_a_part_whole() {
    let mut app = app();
    choose(&mut app, "Rivets");
    let rivets = whole(&app);
    assert!(rivets.stamp_on);
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Box)))));
    assert!(app.inserting() && !app.studio.stamp_on);
    update(&mut app, Message::Workbench(WorkbenchMessage::Opened(super::super::Piece::Ball)));
    assert!(!app.inserting(), "the part is in hand on the workbench");
    assert_eq!(whole(&app), rivets, "on the workbench");
    update(&mut app, Message::Workbench(WorkbenchMessage::Left));
    assert_eq!(whole(&app), rivets, "off the workbench");
}

/// Issue 334, its other half: a tool of the rail taken up over a part and
/// put down again leaves the part over the same brush.
#[test]
fn a_tool_taken_up_over_a_part_keeps_the_brush_under_it() {
    for tool in [Rail::Move, Rail::Mask, Rail::Cut] {
        let mut app = app();
        choose(&mut app, "Rivets");
        let rivets = whole(&app);
        update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Box)))));
        update(&mut app, Message::RailChosen(tool));
        update(&mut app, Message::RailChosen(Rail::Brush));
        assert!(app.inserting(), "{tool:?} lost the part");
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        assert_eq!(whole(&app), rivets, "{tool:?}");
    }
}

/// The part put away by the stamp taken up: the brush under it comes back
/// and the stamp is taken up on it, and not on a brush with what a part
/// puts away put away. Crease is Draw with amounts of its own, which the
/// stamp puts away as it would with no part between; the round, the
/// plateau, its falloff, lead and the rest are the brush's still.
#[test]
fn the_stamp_taken_up_over_a_part_is_the_brush_unders() {
    let crease = |app: &mut Hani| {
        choose(app, "Crease");
        set(app, StudioMessage::RoundChosen);
        set(app, StudioMessage::PlateauChanged(0.4));
    };
    let mut app = app();
    crease(&mut app);
    enter(&mut app, Workspace::Transform);
    update(&mut app, Message::RailChosen(Rail::Place));
    set(&mut app, StudioMessage::StampToggled(true));
    assert!(!app.inserting());
    assert!(app.studio.round);
    // As the stamp taken up on Crease with no part between.
    let mut none = self::app();
    crease(&mut none);
    enter(&mut none, Workspace::Transform);
    set(&mut none, StudioMessage::StampToggled(true));
    assert_eq!(whole(&app), whole(&none));
    assert_eq!(app.brush.kind, BrushKind::Draw);
    assert_eq!(app.live_brush_name(), none.live_brush_name());
}

/// The round cross-section, the stamp's height and a strength under the
/// mask, each by itself and each by the road it could be lost on (review
/// of pull request 331): changed in Sculpt, it is not Paint's, and changed
/// in Paint, not Sculpt's; Transform and Print are Sculpt's; and changed
/// over a part, it goes with the part and the brush under comes back.
#[test]
fn the_round_the_stamps_height_and_the_strength_under_the_mask_come_back() {
    let changes: [Named; 3] = [
        ("round", |app| set(app, StudioMessage::RoundChosen)),
        ("stamp height", |app| set(app, StudioMessage::StampHeightChanged(0.8))),
        ("strength under the mask", |app| {
            update(app, Message::Brush(BrushMessage::Strength(0.27)));
            update(app, Message::RailChosen(Rail::Mask));
            update(app, Message::Brush(BrushMessage::Strength(0.9)));
        }),
    ];
    for (name, change) in changes {
        // Each bench's own: changed on one, the other's is as it was left.
        for (on, other) in
            [(Workspace::Sculpt, Workspace::Paint), (Workspace::Paint, Workspace::Sculpt)]
        {
            let mut app = app();
            choose(&mut app, "Clay");
            enter(&mut app, Workspace::Paint);
            enter(&mut app, other);
            let theirs = whole(&app);
            enter(&mut app, on);
            let before = whole(&app);
            change(&mut app);
            let left = whole(&app);
            assert_ne!(left, before, "{name} in {on:?}: nothing changed");
            enter(&mut app, other);
            assert_eq!(whole(&app), theirs, "{name} in {on:?} reached {other:?}");
            enter(&mut app, on);
            assert_eq!(whole(&app), left, "{name} in {on:?}, back from {other:?}");
            if app.tool == Tool::Mask {
                update(&mut app, Message::RailChosen(Rail::Mask));
                assert_eq!(app.brush.strength, 0.27, "{name} in {on:?}");
            }
        }
        // The shaping bench's own, by Transform and Print.
        for by in [Workspace::Transform, Workspace::Print] {
            let mut app = app();
            choose(&mut app, "Clay");
            change(&mut app);
            let left = whole(&app);
            enter(&mut app, by);
            enter(&mut app, Workspace::Sculpt);
            assert_eq!(whole(&app), left, "{name}, by {by:?}");
        }
    }
    // Over a part in Transform the stamp's height is the part's: put away,
    // the brush under comes back as it was. Round and the strength are the
    // brush's own, part or none (issue 446), and go to the brush under as
    // they would with nothing in hand.
    //
    // Since issue 333 (issue 270, piece 3b) no control sends "strength"
    // with a part in hand: Strength is not shown in Transform, is greyed in
    // Sculpt, and the U drag moves nothing (`app/place/tests.rs`); the
    // falloff and Round are greyed with it. The messages are still taken,
    // so this keeps those roads whole; they are no longer ones a user can
    // take.
    let over: [(Named, bool); 3] = [
        (("round", |app| set(app, StudioMessage::RoundChosen)), false),
        (("stamp height", |app| set(app, StudioMessage::StampHeightChanged(0.8))), true),
        (("strength", |app| update(app, Message::Brush(BrushMessage::Strength(0.27)))), false),
    ];
    for ((name, change), the_parts) in over {
        let mut app = app();
        choose(&mut app, "Clay");
        let clay = if the_parts {
            whole(&app)
        } else {
            let mut plain = super::super::row_tests::app();
            choose(&mut plain, "Clay");
            change(&mut plain);
            whole(&plain)
        };
        enter(&mut app, Workspace::Transform);
        update(&mut app, Message::RailChosen(Rail::Place));
        assert!(app.inserting());
        change(&mut app);
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        assert_eq!(whole(&app), clay, "{name} over a part");
    }
}

/// One step of a run of the proptest below.
#[derive(Debug, Clone)]
enum Step {
    Pattern(PatternKind),
    Enter(Workspace),
    /// A brush of the palette, by its place modulo the palette's length.
    Choose(usize),
    Radius(f32),
    Strength(f32),
    Lazy(f32),
    Falloff(FalloffCurve),
    Tip(bool),
    Stamp(bool),
    Picture(BuiltIn),
    /// Amounts of its own: a push and a smooth.
    Actions(f32, f32),
    Round,
    Plateau(f32),
    BuildUp(bool),
    Dabs(f32),
    SizeFromPressure(f32),
    StampHeight(f32),
    StampAlong(f32),
    /// The part in hand put away, as its tile lit again does.
    PartDown,
    Rail(Rail),
}

fn a_step() -> impl Strategy<Value = Step> {
    prop_oneof![
        1 => prop::sample::select(PatternKind::ALL.to_vec()).prop_map(Step::Pattern),
        3 => prop::sample::select(vec![
            Workspace::Sculpt,
            Workspace::Transform,
            Workspace::Paint,
            Workspace::Print,
        ])
        .prop_map(Step::Enter),
        2 => (0usize..64).prop_map(Step::Choose),
        1 => (0.5f32..12.0).prop_map(Step::Radius),
        1 => hani_core::testing::float_in(0.05..1.0).prop_map(Step::Strength),
        1 => (0.0f32..40.0).prop_map(Step::Lazy),
        1 => prop::sample::select(vec![
            FalloffCurve::Smooth,
            FalloffCurve::Sharp,
            FalloffCurve::Wide,
        ])
        .prop_map(Step::Falloff),
        1 => any::<bool>().prop_map(Step::Tip),
        1 => any::<bool>().prop_map(Step::Stamp),
        1 => prop::sample::select(BuiltIn::ALL.to_vec()).prop_map(Step::Picture),
        1 => (-1.0f32..1.0, 0.0f32..1.0).prop_map(|(push, smooth)| Step::Actions(push, smooth)),
        1 => Just(Step::Round),
        1 => (0.0f32..1.0).prop_map(Step::Plateau),
        1 => any::<bool>().prop_map(Step::BuildUp),
        1 => (0.0f32..2.0).prop_map(Step::Dabs),
        1 => (0.0f32..1.0).prop_map(Step::SizeFromPressure),
        1 => hani_core::testing::float_in(0.05..1.0).prop_map(Step::StampHeight),
        1 => (0.0f32..2.0).prop_map(Step::StampAlong),
        1 => Just(Step::PartDown),
        3 => prop::sample::select(vec![
            Rail::Brush,
            Rail::Move,
            Rail::Mask,
            Rail::Cut,
            Rail::Measure,
            Rail::Paint,
            Rail::Transform,
            Rail::Place,
        ])
        .prop_map(Step::Rail),
    ]
}

/// The brush of the open bench as this test has seen it: the one in hand,
/// or with a part in hand the one this test saw in hand before the part
/// was taken up over it, with its kind's numbers as they are now (a shape
/// shares the brush's size, and the falloff and strength set with a part
/// in hand are the brush's) and the kept brush the hand is in hand as: the
/// brush's own, since no step here keeps a part as a brush. `None` where the test cannot say: under the part of a brush
/// of the palette that adds, which is that brush.
fn seen(app: &Hani, under: &Option<Whole>) -> Option<Whole> {
    if app.inserting() {
        under.clone().map(|under| {
            let (radius, strength, falloff, round, plateau) = own_of(app, under.kind);
            Whole {
                radius,
                strength,
                falloff,
                round,
                plateau,
                from: app.kept_as.from.clone(),
                ..under
            }
        })
    } else {
        Some(whole(app))
    }
}

/// The paint brush the first time Paint is opened, as the paint brush
/// taken up on `main` was: the shaping brush of the paint brush's kind,
/// with no amounts of its own, Stamp off, and the picture a fresh
/// application has; and with the numbers of `numbers`, which are the
/// paint tool's own (`app/tool_own.rs`).
fn first_paint(shaping: &Whole, numbers: &Whole, fresh: &Whole) -> Whole {
    Whole {
        kind: BrushKind::Paint,
        radius: numbers.radius,
        strength: numbers.strength,
        falloff: numbers.falloff,
        round: numbers.round,
        custom: None,
        plateau: 0.0,
        pattern: Pattern::default(),
        build_up: true,
        dabs: 0.0,
        stamp_on: false,
        picture: fresh.picture.clone(),
        built_in: fresh.built_in,
        own: fresh.own,
        alpha: fresh.alpha,
        tip_on: fresh.tip_on,
        from: None,
        ..shaping.clone()
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// Over any run of changes of workspace, brushes taken up, every
    /// setting of a brush changed, parts taken up and put away: each
    /// bench finds its brush whole as it was last left, the tool its
    /// workspace was left with, and Sculpt the part it had in hand; a part
    /// put away leaves the brush that was under it; the rail's Brush takes
    /// up the brush it kept under Move and Paint; and never are a part and
    /// a stamp in hand at once.
    ///
    /// What each bench was left with is this test's own record of what it
    /// saw in hand ([`seen`]), and not the application's reading of it.
    ///
    /// Its `Strength` and `Falloff` steps are messages, sent with a part
    /// in hand as readily as without. Since issue 333 (issue 270, piece
    /// 3b) no control sends either with a part in hand: Strength and the
    /// falloff shapes are not shown in Transform and are greyed in Sculpt,
    /// and the U drag moves nothing (`app/place/tests.rs`). The handlers
    /// still take them, and the rule here still holds for them; those runs
    /// are of a road a user can no longer take.
    #[test]
    fn each_bench_finds_its_brush_as_it_was_left(steps in prop::collection::vec(a_step(), 1..32)) {
        finds_its_brush_as_it_was_left(steps)?;
    }
}

/// [`each_bench_finds_its_brush_as_it_was_left`] for one run of steps.
fn finds_its_brush_as_it_was_left(steps: Vec<Step>) -> TestCaseResult {
    let mut app = app();
    let fresh = whole(&app);
    // The brush each bench was last left with: shaping, painting.
    // Painting's is made on the way in the first time.
    let mut left: [Option<Whole>; 2] = [None, None];
    let mut painted = false;
    let mut under: Option<Whole> = None;
    // What the rail kept under Move and Paint, if it has kept one.
    let mut kept: Option<Option<Whole>> = None;
    let mut part: Option<Option<Insert>> = None;
    let mut tools: [Option<Rail>; 4] = [None; 4];
    let bench = |workspace: Workspace| usize::from(workspace == Workspace::Paint);
    for step in steps {
        // A brush of the palette or amounts of its own make a brush
        // that shapes of the paint brush, which Paint turns back into
        // the paint brush when a tool is next put down: Paint's rule
        // (`Hani::keep_to_the_mode`), and not this test's case.
        // So does the rail's Brush, which Paint's rail has no button for
        // (`Workspace::rail`) and no key sends: by the message alone it
        // takes up the brush kept or the palette's first in Paint, and a
        // sculpt brush is one tool wherever it is (`app/tool_own.rs`), so
        // that would set Sculpt's brush's numbers by a road no one has.
        if app.desk.now == Workspace::Paint
            && matches!(step, Step::Choose(_) | Step::Actions(..) | Step::Rail(Rail::Brush))
        {
            continue;
        }
        let had = app.inserting();
        let before = seen(&app, &under);
        // What the brush of the open bench is after a step that is not
        // a hand changing it: `None` for a step that is, `Some(None)`
        // where the test cannot say.
        let mut expected: Option<Option<Whole>> = None;
        match step.clone() {
            Step::Enter(to) => {
                let from = app.desk.now;
                if to == from {
                    continue;
                }
                left[bench(from)] = before.clone();
                tools[from as usize] = Some(app.rail_lit());
                if from == Workspace::Sculpt {
                    part = Some(app.inserts.what);
                }
                let first = to == Workspace::Paint && !painted;
                enter(&mut app, to);
                if first {
                    // The paint tool's numbers the first time are what
                    // was in hand when it was first brought out, which a
                    // tool taken up on the way in may change: decision 3
                    // of issue 446, which `app/tool_own_tests.rs` states.
                    // Here they are read and the rest is checked.
                    painted = true;
                    let numbers = whole(&app);
                    left[1] =
                        left[0].as_ref().map(|shaping| first_paint(shaping, &numbers, &fresh));
                }

                expected = Some(left[bench(to)].clone());
                // The tools of the workspace that are not the brush
                // (a message may put up one it has not): the rail's Brush,
                // Move, Paint and Place are what the brush in hand is.
                if let Some(tool) = tools[to as usize]
                    && matches!(tool, Rail::Mask | Rail::Cut | Rail::Measure | Rail::Transform)
                    && to.tools().contains(&tool)
                {
                    prop_assert_eq!(app.rail_lit(), tool, "the tool of {:?}", to);
                }
                if to == Workspace::Sculpt
                    && let Some(part) = part
                {
                    prop_assert_eq!(app.inserts.what, part, "Sculpt's part");
                }
            }
            Step::Choose(at) => {
                let len = app.studio.presets.palette().len();
                set(&mut app, StudioMessage::PresetChosen(at % len));
                // Taken up in Transform, the part is Sculpt's too.
                if app.desk.now != Workspace::Sculpt && app.desk.now != Workspace::Paint {
                    part = Some(app.inserts.what);
                }
            }
            Step::Radius(mm) => update(&mut app, Message::Brush(BrushMessage::Radius(mm))),
            Step::Strength(of) => update(&mut app, Message::Brush(BrushMessage::Strength(of))),
            Step::Lazy(px) => set(&mut app, StudioMessage::LazyChanged(px)),
            Step::Pattern(kind) => update(&mut app, Message::Brush(BrushMessage::Pattern(kind))),
            Step::Falloff(curve) => update(&mut app, Message::Brush(BrushMessage::Falloff(curve))),
            Step::Tip(on) => set(&mut app, StudioMessage::TipToggled(on)),
            Step::Stamp(on) => set(&mut app, StudioMessage::StampToggled(on)),
            Step::Picture(picture) => set(&mut app, StudioMessage::StampChosen(picture)),
            Step::Actions(push, smooth) => {
                set(
                    &mut app,
                    StudioMessage::ActionsChosen(Actions { push, smooth, ..Actions::default() }),
                );
            }
            Step::Round => set(&mut app, StudioMessage::RoundChosen),
            Step::Plateau(share) => set(&mut app, StudioMessage::PlateauChanged(share)),
            Step::BuildUp(on) => set(&mut app, StudioMessage::BuildUpToggled(on)),
            Step::Dabs(widths) => set(&mut app, StudioMessage::DabsChanged(widths)),
            Step::SizeFromPressure(share) => {
                set(&mut app, StudioMessage::SizeFromPressureChanged(share));
            }
            Step::StampHeight(share) => set(&mut app, StudioMessage::StampHeightChanged(share)),
            Step::StampAlong(widths) => set(&mut app, StudioMessage::StampAlongChanged(widths)),
            Step::PartDown => {
                update(&mut app, Message::Add(AddMessage::Chosen(None)));
                // The brush under comes back. Paint, which offers no
                // brush of the palette, then takes up its painting
                // over it, which is the paint brush
                // (`Hani::keep_to_the_mode`); Transform's and Print's
                // first tools leave the brush as it is.
                if app.desk.now != Workspace::Paint {
                    expected = Some(before.clone());
                }
            }
            Step::Rail(rail) => {
                let away = !app.inserting()
                    && matches!(app.brush.kind, BrushKind::Move | BrushKind::Paint);
                let shaping = app.bench() == Bench::Shaping;
                if matches!(rail, Rail::Move | Rail::Paint) && !away && shaping {
                    // Move or Paint under a part is not a brush to come back
                    // to: the one kept before it stays, as the brush it was.
                    let under = before.clone();
                    kept = Some(match under {
                        Some(under) if matches!(under.kind, BrushKind::Move | BrushKind::Paint) => {
                            kept.flatten()
                        }
                        under => under,
                    });
                }
                // Its size, falloff and strength are its kind's own, which
                // a shape taken up since shares and may have changed.
                if let Some(Some(was)) = &mut kept {
                    (was.radius, was.strength, was.falloff, was.round, was.plateau) =
                        own_of(&app, was.kind);
                }
                // A tool the workspace has not (by a message alone)
                // falls back to its first; Paint's is its painting,
                // which takes up the paint brush. Transform's and
                // Print's leave the brush as it is.
                let stays =
                    app.desk.now.tools().contains(&rail) || app.desk.now != Workspace::Paint;
                update(&mut app, Message::RailChosen(rail));
                match rail {
                    // Back from Move or Paint to the brush kept, or
                    // the palette's first if none was.
                    Rail::Brush if away && stays => expected = Some(kept.clone().flatten()),
                    // Not a hand changing the brush.
                    Rail::Mask | Rail::Cut | Rail::Measure | Rail::Transform | Rail::Place
                        if stays =>
                    {
                        expected = Some(before.clone());
                    }
                    _ => {}
                }
            }
        }
        // What is under a part in hand, as far as this test has seen.
        if !app.inserting() || matches!(step, Step::Choose(_)) {
            // Under the part of a brush of the palette that adds is
            // that brush, which the test does not follow.
            under = None;
        } else if let Some(expected) = &expected {
            // A brush taken back with a part in hand goes under it.
            under = expected.clone();
        } else if !had {
            under = before.clone();
        }
        prop_assert!(
            !(app.inserting() && app.stamping()),
            "a part and a stamp in hand at once after {:?}",
            step
        );
        if let Some(Some(expected)) = expected {
            prop_assert_eq!(&seen(&app, &under).expect("seen"), &expected, "after {:?}", step);
            if !app.inserting() {
                prop_assert_eq!(&whole(&app), &expected, "after {:?}", step);
            }
        }
    }
    Ok(())
}

/// The rail's Brush gives a brush back, and never Move: with a shape of the
/// palette in hand over Move, Move pressed again kept Move as the brush to
/// come back to, and the shape put down after Brush left Move in hand with
/// no press of Brush that gave Draw back.
#[test]
fn the_rails_brush_is_never_move() {
    for before in [Some("Crease"), None] {
        let mut app = app();
        if let Some(name) = before {
            choose(&mut app, name);
            update(&mut app, Message::RailChosen(Rail::Move));
        } else {
            update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Move)));
        }
        // Transform's shape is Sculpt's to take up, over Move.
        enter(&mut app, Workspace::Transform);
        let part = Some(Insert::Shape(hani_core::solid::Form::Box));
        update(&mut app, Message::Add(AddMessage::Chosen(part)));
        app.part_follows_the_brush();
        enter(&mut app, Workspace::Sculpt);
        assert_eq!((app.inserts.what, app.brush_under().kind), (part, BrushKind::Move));
        update(&mut app, Message::RailChosen(Rail::Move));
        update(&mut app, Message::RailChosen(Rail::Brush));
        assert_eq!(app.inserts.what, part, "{before:?}: the shape is not in hand again");
        update(&mut app, Message::Add(AddMessage::Chosen(None)));
        assert_eq!(app.rail_lit(), Rail::Brush, "{before:?}: Brush gave Move back");
        if before.is_some() {
            assert!(app.studio.custom.is_some(), "Crease came back without its amounts");
        }
    }
}

/// The runs [`each_bench_finds_its_brush_as_it_was_left`] failed on while
/// the brush in hand was made one per bench, in pull request 331 (issues
/// 266, 296 and 298), as they shrank. Their seeds drew them from the
/// strategy before `float_in`, which draws others from the same seeds
/// (issue 534).
#[test]
fn the_runs_that_once_lost_a_benchs_brush_find_it_as_it_was_left() {
    use Rail::{Brush, Mask, Move, Place};
    use Step::{Actions, Choose, Enter, PartDown, Rail as To, Round};
    use Workspace::{Paint, Sculpt, Transform};
    for steps in [
        vec![To(Rail::Transform), Enter(Transform), Enter(Sculpt)],
        vec![Choose(24), To(Rail::Paint), Enter(Transform), Enter(Sculpt)],
        vec![Enter(Paint), Round, To(Rail::Cut)],
        vec![To(Move), Enter(Paint), To(Brush)],
        vec![Enter(Paint), To(Mask), Actions(0.0, 0.0), To(Mask)],
        vec![To(Rail::Paint), To(Place), To(Brush)],
        vec![Enter(Paint), To(Mask), Choose(0), To(Mask)],
        vec![Enter(Transform), To(Move), To(Place), To(Brush), PartDown],
        // A shape taken up again on the way back put down the Measure that
        // Sculpt was left with.
        vec![Choose(24), To(Rail::Measure), Enter(Transform), Enter(Sculpt)],
        // Drawn by CI on pull request 829: a shape in hand over Move, and
        // Move pressed again, lost the brush the rail had kept.
        vec![
            Enter(Transform),
            Choose(24),
            To(Move),
            Enter(Sculpt),
            To(Move),
            Step::Radius(0.5),
            To(Brush),
        ],
    ] {
        finds_its_brush_as_it_was_left(steps.clone()).unwrap_or_else(|e| panic!("{steps:?}: {e}"));
    }
}
