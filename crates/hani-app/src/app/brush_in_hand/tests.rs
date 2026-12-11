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
use hani_core::{BrushKind, FalloffCurve};
use proptest::prelude::*;

use super::super::row_tests::{
    CENTRE, app, digest, drag, line, moved, pressed, released, set, update,
};
use super::super::{Hani, Insert, MapName, Tool};
use super::Held;
use crate::message::{KeepMessage, Message, Rail, RevolveMessage, StudioMessage, Workspace};

/// Everything of the brush in hand, as the application holds it.
#[derive(Debug, Clone, PartialEq)]
struct Whole {
    kind: BrushKind,
    radius: f32,
    /// Its own: under the mask, the one waiting in its kind's slot.
    strength: f32,
    falloff: FalloffCurve,
    custom: Option<Actions>,
    round: bool,
    plateau: f32,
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
    alpha: Alpha,
    tip_on: bool,
    from: Option<String>,
}

fn whole(app: &Hani) -> Whole {
    let strength = if app.tool == Tool::Mask {
        app.strengths[Hani::strength_slot(app.brush.kind)]
    } else {
        app.brush.strength
    };
    let studio = &app.studio;
    Whole {
        kind: app.brush.kind,
        radius: app.brush.radius,
        strength,
        falloff: app.brush.falloff,
        custom: studio.custom,
        round: studio.round,
        plateau: studio.plateau,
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
        alpha: (*studio.alpha).clone(),
        tip_on: studio.tip_on,
        from: app.kept_as.from.clone(),
    }
}

/// The same, of a brush kept whole: for the paint brush the application
/// starts with.
fn whole_of(held: &Held) -> Whole {
    Whole {
        kind: held.kind,
        radius: held.radius,
        strength: held.strength,
        falloff: held.falloff,
        custom: held.custom,
        round: held.round,
        plateau: held.plateau,
        build_up: held.build_up,
        dabs: held.dabs,
        lazy_px: held.lazy_px,
        size_from_pressure: held.size_from_pressure,
        stamp_on: held.stamp_on,
        stamp_height: held.stamp_height,
        stamp_along: held.stamp_along,
        picture: held.picture.name.clone(),
        built_in: held.picture.built_in,
        own: held.picture.own,
        alpha: (*held.picture.alpha).clone(),
        tip_on: held.picture.tip_on,
        from: held.from.clone(),
    }
}

fn enter(app: &mut Hani, workspace: Workspace) {
    update(app, Message::WorkspaceChosen(workspace));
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
    update(app, Message::BrushRadiusChanged(6.5));
    update(app, Message::BrushStrengthChanged(0.61));
    update(app, Message::FalloffChanged(FalloffCurve::Sharp));
    set(app, StudioMessage::LazyChanged(17.0));
    set(app, StudioMessage::SizeFromPressureChanged(0.4));
    set(app, StudioMessage::DabsChanged(0.3));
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
    assert_eq!(name, "STAMP");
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
    assert_eq!(paint, whole_of(&Held::paint()), "Paint's brush is not the one it starts with");
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(whole(&app), left);
}

/// Paint, Sculpt, Paint: the paint brush, changed, is found as it was.
#[test]
fn the_paint_brush_changed_is_found_as_it_was_left() {
    let mut app = app();
    clay_changed(&mut app);
    let sculpts = whole(&app);
    enter(&mut app, Workspace::Paint);
    update(&mut app, Message::BrushRadiusChanged(9.0));
    update(&mut app, Message::BrushStrengthChanged(0.33));
    update(&mut app, Message::FalloffChanged(FalloffCurve::Wide));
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

/// The paint brush the application starts with is the application's
/// brush of the paint brush's kind: what a fresh application has in hand
/// with the paint brush taken up and nothing else changed.
#[test]
fn the_paint_brush_to_start_is_the_applications() {
    let mut app = app();
    update(&mut app, Message::BrushKindChanged(BrushKind::Paint));
    assert_eq!(whole(&app), whole_of(&Held::paint()));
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
    update(&mut app, Message::BrushRadiusChanged(4.25));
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
            update(&mut app, Message::BrushRadiusChanged(3.75));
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
    update(&mut app, Message::BrushRadiusChanged(5.5));
    assert_eq!(changed_from(&app).as_deref(), Some("My clay"));
    let left = whole(&app);
    enter(&mut app, Workspace::Paint);
    let mine = named(&app, "My clay");
    set(&mut app, StudioMessage::PresetRemoved(mine));
    assert!(app.studio.presets.palette().iter().all(|(preset, _)| preset.name != "My clay"));
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(whole(&app), left, "forgotten");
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
    update(&mut app, Message::BrushRadiusChanged(5.5));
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

/// A kept brush saved over while away, here by the paint brush kept under
/// its name in Paint: the brush comes back as it was left, still taken up
/// as that name.
#[test]
fn a_kept_brush_saved_over_while_away() {
    let mut app = app();
    clay_changed(&mut app);
    save_as(&mut app, "My clay");
    update(&mut app, Message::BrushRadiusChanged(5.5));
    let left = whole(&app);
    enter(&mut app, Workspace::Paint);
    update(&mut app, Message::BrushRadiusChanged(2.0));
    set(&mut app, StudioMessage::PresetNamed("My clay".to_string()));
    set(&mut app, StudioMessage::PresetSaved);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(whole(&app), left, "saved over");
    assert_eq!(app.brush.kind, BrushKind::Clay);
    assert_eq!(app.kept_as.from.as_deref(), Some("My clay"));
}

/// A new sculpt begun, or a file opened, while away does not change the
/// brush, but for its size, which is held to what the document allows.
#[test]
fn a_new_sculpt_or_a_file_opened_while_away() {
    let directory =
        std::env::temp_dir().join(format!("hani-brush-comes-back-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("saved.hani");
    let mut app = app();
    app.save_project(&path);
    clay_changed(&mut app);
    let left = whole(&app);
    enter(&mut app, Workspace::Paint);
    update(&mut app, Message::NewSculpt);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(whole(&app), left, "a new sculpt");
    enter(&mut app, Workspace::Paint);
    update(&mut app, Message::OpenRecent(path.clone()));
    assert!(app.status.starts_with("opened"), "{}", app.status);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(whole(&app), left, "a file opened");
    std::fs::remove_dir_all(&directory).ok();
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
    update(&mut app, Message::BrushStrengthChanged(0.31));
    set(&mut app, StudioMessage::PresetNamed(first.clone()));
    set(&mut app, StudioMessage::PresetSaved);
    assert_eq!(app.studio.presets.palette()[0].0.strength, Some(0.31), "{}", app.status);
    update(&mut app, Message::BrushStrengthChanged(0.93));
    choose(&mut app, "Clay");
    enter(&mut app, Workspace::Paint);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(app.live_brush_name(), "CLAY");
    update(&mut app, Message::BrushKindChanged(kind));
    assert_eq!(app.brush.strength, 0.93);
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
    update(&mut app, Message::BrushRadiusChanged(8.0));
    update(&mut app, Message::RailChosen(Rail::Move));
    update(&mut app, Message::BrushRadiusChanged(6.0));
    enter(&mut app, Workspace::Paint);
    update(&mut app, Message::BrushRadiusChanged(4.0));
    app.working_size_field = format!("{}", longest(&app) * 0.5);
    update(&mut app, Message::WorkingSizeCommitted);
    assert!((app.brush.radius - 2.0).abs() < 1.0e-3, "{}", app.status);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(app.rail_lit(), Rail::Move);
    assert!((app.brush.radius - 3.0).abs() < 1.0e-3, "Move: {}", app.brush.radius);
    update(&mut app, Message::RailChosen(Rail::Brush));
    assert_eq!(app.brush.kind, BrushKind::Clay);
    assert!((app.brush.radius - 4.0).abs() < 1.0e-3, "under Move: {}", app.brush.radius);
}

/// A file opened while away whose lattice is finer than the brush kept is
/// large: the brush comes back held to what that lattice allows.
#[test]
fn a_file_with_a_finer_lattice_opened_while_away_holds_the_brush_kept_to_it() {
    let directory =
        std::env::temp_dir().join(format!("hani-brush-kept-fine-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("fine.hani");
    let mut fine = app();
    fine.doc.rescale(0.125);
    fine.save_project(&path);
    let most = fine.max_radius();
    assert!(most < 4.0, "{most}");

    let mut app = app();
    update(&mut app, Message::BrushRadiusChanged(20.0));
    assert_eq!(app.brush.radius, 20.0);
    enter(&mut app, Workspace::Paint);
    update(&mut app, Message::OpenRecent(path.clone()));
    assert!(app.status.starts_with("opened"), "{}", app.status);
    assert_eq!(app.max_radius(), most);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(app.brush.radius, most);
    std::fs::remove_dir_all(&directory).ok();
}

/// A mesh taken in sets the brush in hand to a twentieth of it, and the
/// brush kept for the other bench too.
#[test]
fn a_mesh_taken_in_sets_the_brush_kept_too() {
    let mut app = app();
    enter(&mut app, Workspace::Paint);
    update(&mut app, Message::BrushRadiusChanged(1.5));
    enter(&mut app, Workspace::Transform);
    let mut volume = hani_core::Volume::new(0.5);
    volume.seed_sphere(glam::Vec3::ZERO, 6.0);
    volume.mark_everything_dirty();
    app.adopt_import(crate::message::Imported {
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
                assert!(app.revolve.drawing);
            }
            enter(&mut app, to);
            assert!(!app.revolve.armed, "{to:?}: the revolve is still armed");
            assert!(app.revolve_layer().is_none(), "{to:?}: its axis is drawn");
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

/// One step of a run of the proptest below.
#[derive(Debug, Clone)]
enum Step {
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
    Rail(Rail),
}

fn a_step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => prop::sample::select(vec![
            Workspace::Sculpt,
            Workspace::Transform,
            Workspace::Paint,
            Workspace::Print,
        ])
        .prop_map(Step::Enter),
        2 => (0usize..64).prop_map(Step::Choose),
        1 => (0.5f32..12.0).prop_map(Step::Radius),
        1 => (0.05f32..1.0).prop_map(Step::Strength),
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
        2 => prop::sample::select(vec![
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

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// Over any run of changes of workspace, brushes taken up and brushes
    /// changed: each bench finds its brush whole as it was last left, the
    /// tool its workspace was left with, and Sculpt the part it had in
    /// hand. Paint's, never left, is the one it starts with.
    #[test]
    fn each_bench_finds_its_brush_as_it_was_left(steps in prop::collection::vec(a_step(), 1..24)) {
        let mut app = app();
        // The brush each bench was last left with: shaping, painting.
        let mut left: [Option<Whole>; 2] = [None, Some(whole_of(&Held::paint()))];
        let mut part: Option<Option<Insert>> = None;
        let mut tools: [Option<Rail>; 4] = [None; 4];
        let bench = |workspace: Workspace| usize::from(workspace == Workspace::Paint);
        for step in steps {
            match step {
                Step::Enter(to) => {
                    let from = app.desk.now;
                    if to == from {
                        continue;
                    }
                    left[bench(from)] = Some(whole(&app));
                    tools[from as usize] = Some(app.rail_lit());
                    if from == Workspace::Sculpt {
                        part = Some(app.inserts.what);
                    }
                    enter(&mut app, to);
                    if let Some(expected) = &left[bench(to)] {
                        prop_assert_eq!(&whole(&app), expected, "into {:?} from {:?}", to, from);
                    }
                    // The tools of the workspace that are not the brush
                    // (a message may put up one it has not): the rail's Brush,
                    // Move, Paint and Place are what the brush in hand is,
                    // and the brush is held above, whole, which a brush
                    // taken up in Transform for Sculpt has changed.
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
                Step::Radius(mm) => update(&mut app, Message::BrushRadiusChanged(mm)),
                Step::Strength(of) => update(&mut app, Message::BrushStrengthChanged(of)),
                Step::Lazy(px) => set(&mut app, StudioMessage::LazyChanged(px)),
                Step::Falloff(curve) => update(&mut app, Message::FalloffChanged(curve)),
                Step::Tip(on) => set(&mut app, StudioMessage::TipToggled(on)),
                Step::Stamp(on) => set(&mut app, StudioMessage::StampToggled(on)),
                Step::Picture(picture) => set(&mut app, StudioMessage::StampChosen(picture)),
                Step::Rail(rail) => update(&mut app, Message::RailChosen(rail)),
            }
        }
    }
}
