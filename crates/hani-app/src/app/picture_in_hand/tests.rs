// SPDX-License-Identifier: AGPL-3.0-only

//! The picture in hand through the application, by its messages and the
//! pointer: that each bench has its own across changes of workspace, that
//! a kept brush and a file go to the bench they were chosen in, and that
//! no drag in Paint is a stamp.

use std::time::Duration;

use hani_core::brush::alpha::{Alpha, BuiltIn};
use hani_core::{BrushKind, FalloffCurve};

use super::super::presets::StampOf;
use super::super::row_tests::{
    CENTRE, app, digest, drag, line, moved, pressed, released, row_brush, set, update,
};
use super::super::{Hani, brush_pictures};
use crate::message::{LoadedStamp, Message, PaintTouch, StudioMessage, Workspace};

fn enter(app: &mut Hani, workspace: Workspace) {
    update(app, Message::WorkspaceChosen(workspace));
}

/// A short drag across the middle of the model.
fn across() -> Vec<[f32; 2]> {
    line(CENTRE, [CENTRE[0] + 60.0, CENTRE[1]], 6)
}

/// Which change of the active body's paint it is on.
fn paint_laid(app: &Hani) -> u64 {
    app.doc.active_volume().paint().revision()
}

/// A picture of the test's own, as a file taken in gives it. `seed` makes
/// it unlike any other test's: the library held for the session is the
/// whole suite's.
fn a_file(name: &str, seed: u8) -> LoadedStamp {
    let picture = image::DynamicImage::ImageLuma8(image::GrayImage::from_fn(20, 20, |x, y| {
        image::Luma([(x as u8).wrapping_add(seed).wrapping_mul(y as u8 | 1)])
    }));
    let mut bytes = Vec::new();
    picture.write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
    let (name, alpha) = brush_pictures::take_in(name, &bytes).expect("a PNG is a brush picture");
    LoadedStamp { name: name.as_str().to_string(), alpha, own: Some(name) }
}

/// Where on the palette the first brush that `has` is.
fn brush_that(app: &Hani, has: impl Fn(&super::super::presets::Preset) -> bool) -> usize {
    app.studio
        .presets
        .palette()
        .iter()
        .position(|(preset, _)| has(preset))
        .expect("the palette has such a brush")
}

/// Issue 275, as the maintainer met it: a picture picked for a brush in
/// Sculpt is not the paint brush's, and one picked in Paint is not the
/// sculpting brush's. Each has the rivet to start, and finds its own as it
/// was left, by its name and by what it is.
#[test]
fn a_picture_picked_in_one_workspace_is_not_the_others() {
    let mut app = app();
    set(&mut app, StudioMessage::StampToggled(true));
    set(&mut app, StudioMessage::StampChosen(BuiltIn::Star));
    assert_eq!(app.studio.alpha_name, "Star");

    enter(&mut app, Workspace::Paint);
    assert_eq!(app.studio.built_in, Some(BuiltIn::Rivet), "Sculpt's picture is the paint brush's");
    assert_eq!(app.studio.alpha_name, "Rivet");
    assert_eq!(*app.studio.alpha, Alpha::built_in(BuiltIn::Rivet));
    assert_eq!(app.studio.own_in_hand, None);

    // One of the user's own, picked in Paint.
    let leaf = a_file("A leaf for the paint brush.png", 0x31);
    let name = leaf.own.expect("it is kept");
    set(&mut app, StudioMessage::StampImageLoaded(Some(Ok(leaf.clone()))));
    assert_eq!(app.studio.own_in_hand, Some(name));

    enter(&mut app, Workspace::Sculpt);
    assert_eq!(app.studio.built_in, Some(BuiltIn::Star), "Paint's picture is the sculpt brush's");
    assert_eq!(app.studio.alpha_name, "Star");
    assert_eq!(*app.studio.alpha, Alpha::built_in(BuiltIn::Star));
    assert_eq!(app.studio.own_in_hand, None);
    // The list of the user's own is the library's, and is everyone's.
    assert_eq!(app.studio.own, vec![name]);

    enter(&mut app, Workspace::Paint);
    assert_eq!(app.studio.own_in_hand, Some(name), "Paint did not find its picture as it left it");
    assert_eq!(app.studio.built_in, None);
    assert_eq!(app.studio.alpha_name, leaf.name);
    assert_eq!(*app.studio.alpha, *leaf.alpha);

    // And by Tab, which goes back.
    update(&mut app, Message::WorkspaceBack);
    assert_eq!(app.studio.built_in, Some(BuiltIn::Star));
}

/// Whether the picture is across the tip is a workspace's own too. A brush
/// with a picture across its tip, left for Paint and come back to, has the
/// picture across its tip and makes the stroke it made: the rail's way
/// back takes the palette's brush up again, which has no picture, and the
/// tip was off (a probe on `e3a8520`).
#[test]
fn the_tip_toggle_is_a_workspaces_own_and_is_found_as_it_was_left() {
    let tipped = |visit: bool| {
        let mut app = app();
        set(&mut app, StudioMessage::TipToggled(true));
        set(&mut app, StudioMessage::StampChosen(BuiltIn::Scale));
        if visit {
            enter(&mut app, Workspace::Paint);
            assert!(!app.studio.tip_on, "Sculpt's tip is Paint's");
            assert_eq!(app.studio.built_in, Some(BuiltIn::Rivet));
            enter(&mut app, Workspace::Sculpt);
        }
        assert!(app.studio.tip_on, "the picture is no longer across the tip");
        assert_eq!(app.studio.built_in, Some(BuiltIn::Scale));
        let name = app.live_brush_name();
        drag(&mut app, &across(), 1);
        (digest(&app), name)
    };
    let (stayed, visited) = (tipped(false), tipped(true));
    assert_eq!(visited.1, stayed.1, "the brush in hand has another name after Paint");
    assert_eq!(visited.0, stayed.0, "the stroke after a visit to Paint is another stroke");

    // A plain stroke is not that stroke: the tip shapes it.
    let mut plain = app();
    drag(&mut plain, &across(), 1);
    assert_ne!(digest(&plain), stayed.0, "the fixture's tip does nothing");

    // A tip left on over a kept brush that is a stamp, which the rail takes
    // up again on the way back: the tip is what was in hand, and not both.
    let mut app = app();
    let rivets = brush_that(&app, |preset| preset.stamp.is_some() && preset.along == 0.0);
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(rivets)));
    enter(&mut app, Workspace::Paint);
    enter(&mut app, Workspace::Sculpt);
    assert!(app.studio.stamp_on && !app.studio.tip_on, "a stamp did not come back a stamp");
    set(&mut app, StudioMessage::TipToggled(true));
    enter(&mut app, Workspace::Paint);
    enter(&mut app, Workspace::Sculpt);
    assert!(app.studio.tip_on && !app.studio.stamp_on, "a tip and a stamp at once, or no tip");
}

/// Transform's brushes are Sculpt's, and Print shows none: both have
/// Sculpt's picture, and only Paint has another.
#[test]
fn transform_and_print_have_sculpts_picture() {
    let mut app = app();
    set(&mut app, StudioMessage::TipToggled(true));
    set(&mut app, StudioMessage::StampChosen(BuiltIn::Bolt));
    for workspace in [Workspace::Transform, Workspace::Print, Workspace::Sculpt] {
        enter(&mut app, workspace);
        assert_eq!(app.studio.built_in, Some(BuiltIn::Bolt), "{workspace:?} has another picture");
    }
    enter(&mut app, Workspace::Paint);
    set(&mut app, StudioMessage::StampChosen(BuiltIn::Dome));
    for workspace in [Workspace::Transform, Workspace::Print] {
        enter(&mut app, workspace);
        assert_eq!(app.studio.built_in, Some(BuiltIn::Bolt), "{workspace:?} has Paint's picture");
        enter(&mut app, Workspace::Paint);
        assert_eq!(app.studio.built_in, Some(BuiltIn::Dome), "Paint lost its own to {workspace:?}");
    }
}

/// A brush kept with a picture takes it up in the workspace it is chosen
/// in, as its stamp or across its tip, and the other's is left alone.
#[test]
fn a_kept_brush_takes_its_picture_up_where_it_is_chosen() {
    let mut app = app();
    let is = |preset: &super::super::presets::Preset, picture: BuiltIn| {
        preset.stamp.map(|(of, _)| of) == Some(StampOf::BuiltIn(picture))
    };
    // A stamp of neither the rivet, which is what Paint starts with, nor
    // the bar, which is the tip's below.
    let others = [BuiltIn::Dome, BuiltIn::Bolt, BuiltIn::Scale, BuiltIn::Star];
    let stamp = brush_that(&app, |preset| others.iter().any(|kind| is(preset, *kind)));
    let picture = app.studio.presets.palette()[stamp].0.stamp.map(|(of, _)| of);
    let Some(StampOf::BuiltIn(picture)) = picture else { unreachable!() };
    let name = app.studio.presets.palette()[stamp].0.name.to_uppercase();
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(stamp)));
    assert_eq!(app.studio.built_in, Some(picture));

    enter(&mut app, Workspace::Paint);
    assert_eq!(app.studio.built_in, Some(BuiltIn::Rivet), "a sculpt brush's picture is Paint's");

    // One with a picture across its tip, by its message in Paint, where no
    // control sends it: it is Paint's.
    let tip = brush_that(&app, |preset| preset.tip == Some(StampOf::BuiltIn(BuiltIn::Bar)));
    assert_ne!(picture, BuiltIn::Bar);
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(tip)));
    assert_eq!(app.studio.built_in, Some(BuiltIn::Bar));
    assert!(app.studio.tip_on);

    enter(&mut app, Workspace::Sculpt);
    assert_eq!(app.studio.built_in, Some(picture), "a brush chosen in Paint changed Sculpt's");
    assert!(!app.studio.tip_on);
    enter(&mut app, Workspace::Paint);
    assert_eq!(app.studio.built_in, Some(BuiltIn::Bar));
    assert!(app.studio.tip_on);

    // And the kept brush chosen in Sculpt is the brush in hand there after
    // a visit to Paint, with its picture.
    enter(&mut app, Workspace::Sculpt);
    update(&mut app, Message::Studio(StudioMessage::PresetChosen(stamp)));
    enter(&mut app, Workspace::Paint);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(app.live_brush_name(), name);
    assert_eq!(app.studio.built_in, Some(picture));
}

/// A picture file is asked for through a dialog, and the window may be in
/// the other workspace by the time it is read: it is the picture of the
/// workspace that asked.
#[test]
fn a_picture_file_goes_to_the_workspace_that_asked_for_it() {
    let mut app = app();
    set(&mut app, StudioMessage::TipToggled(true));
    // The dialog is a task, which a test does not run.
    set(&mut app, StudioMessage::StampImageRequested);
    enter(&mut app, Workspace::Paint);
    let bark = a_file("Bark for the sculpt brush.png", 0x47);
    let name = bark.own.expect("it is kept");
    set(&mut app, StudioMessage::StampImageLoaded(Some(Ok(bark.clone()))));
    assert_eq!(app.studio.built_in, Some(BuiltIn::Rivet), "Sculpt's file is the paint brush's");
    assert_eq!(app.studio.own_in_hand, None);
    assert!(app.studio.own.contains(&name), "the picture taken in is not listed");
    assert_eq!(app.status, format!("stamp image: {}", bark.name));

    enter(&mut app, Workspace::Sculpt);
    assert_eq!(app.studio.own_in_hand, Some(name), "the file did not reach the brush it was for");
    assert_eq!(app.studio.alpha_name, bark.name);
    assert_eq!(*app.studio.alpha, *bark.alpha);
    assert!(app.studio.tip_on, "the file took the tip off");

    // The next one read was asked for by nobody: it is the open one's.
    let moss = a_file("Moss for whoever is here.png", 0x59);
    enter(&mut app, Workspace::Paint);
    set(&mut app, StudioMessage::StampImageLoaded(Some(Ok(moss.clone()))));
    assert_eq!(app.studio.own_in_hand, moss.own);
    enter(&mut app, Workspace::Sculpt);
    assert_eq!(app.studio.own_in_hand, Some(name));

    // A dialog dismissed is asked for no longer.
    set(&mut app, StudioMessage::StampImageRequested);
    set(&mut app, StudioMessage::StampImageLoaded(None));
    enter(&mut app, Workspace::Paint);
    set(&mut app, StudioMessage::StampImageLoaded(Some(Ok(bark))));
    assert_eq!(app.studio.own_in_hand, Some(name), "a dialog dismissed still spoke for Sculpt");
}

/// Stamp is not Paint's: not offered there, its message passed over, and
/// no prompt for it, whatever it is set to in Sculpt.
#[test]
fn stamp_is_not_offered_in_paint_and_its_message_is_passed_over() {
    let mut app = app();
    assert!(app.offers_stamp());
    enter(&mut app, Workspace::Transform);
    assert!(app.offers_stamp());
    enter(&mut app, Workspace::Paint);
    assert!(!app.offers_stamp(), "Stamp is offered in Paint");
    let status = app.status.clone();
    set(&mut app, StudioMessage::StampToggled(true));
    assert!(!app.studio.stamp_on, "Stamp was turned on from Paint");
    assert_eq!(app.status, status, "Paint said how to press a stamp");
    assert_eq!(app.stamp_prompt(), None);
    drop(app.stroke_panel());

    // On in Sculpt and still on in Paint, with the paint brush in hand in
    // both: it is Sculpt's, kept as it is, and is nothing to Paint.
    let mut app = self::app();
    update(&mut app, Message::BrushKindChanged(BrushKind::Paint));
    set(&mut app, StudioMessage::StampToggled(true));
    assert!(app.stamping());
    assert!(app.stamp_prompt().is_some());
    enter(&mut app, Workspace::Paint);
    assert!(app.studio.stamp_on, "the fixture's Stamp did not come into Paint on");
    assert!(!app.stamping());
    assert_eq!(app.stamp_prompt(), None, "Paint prompts for a stamp");
    assert_ne!(app.live_brush_name(), "STAMP");
    set(&mut app, StudioMessage::StampToggled(false));
    assert!(app.studio.stamp_on, "Sculpt's Stamp was turned off from Paint");
    drop(app.stroke_panel());
}

/// Issue 265: with Stamp on, a drag in Paint pressed the picture into the
/// model and laid no paint, under every touch of the paint brush. Each of
/// the eight leaves the field as it was and does with its paint what it
/// does with Stamp off.
#[test]
fn no_touch_of_the_paint_brush_presses_a_stamp() {
    for touch in PaintTouch::ALL {
        let painted = |stamp: bool| {
            let mut app = app();
            // With the paint brush in hand in Sculpt, so that the rail has
            // nothing to take up on the way into Paint and Stamp comes in
            // as it is.
            update(&mut app, Message::BrushKindChanged(BrushKind::Paint));
            set(&mut app, StudioMessage::StampToggled(stamp));
            enter(&mut app, Workspace::Paint);
            assert_eq!(app.studio.stamp_on, stamp, "{touch:?}: the fixture's Stamp");
            assert_eq!(app.brush.kind, BrushKind::Paint);
            update(&mut app, Message::PaintTouchChosen(touch));
            let (field, paint) = (digest(&app), paint_laid(&app));
            drag(&mut app, &across(), 1);
            assert_eq!(digest(&app), field, "{touch:?}: a drag in Paint moved the surface");
            paint_laid(&app) != paint
        };
        let (with, without) = (painted(true), painted(false));
        assert_eq!(with, without, "{touch:?}: Stamp changed whether the drag laid paint");
        if touch == PaintTouch::Loaded {
            assert!(with, "a loaded brush laid no paint");
        }
    }
}

/// A row of stamps reads the picture in hand as each stamp is laid, and a
/// frame may leave stamps owed (`app/rows.rs`). A change of workspace, or
/// another picture picked, with stamps owed finds the row laid whole from
/// the picture it was begun with.
#[test]
fn a_change_of_workspace_with_stamps_owed_finds_the_row_whole() {
    let far = [CENTRE[0] + 220.0, CENTRE[1]];
    // Paint has the star, so that a stamp laid from Paint's picture is
    // another stamp.
    let ready = |paint_brush: bool| {
        let mut app = app();
        enter(&mut app, Workspace::Paint);
        set(&mut app, StudioMessage::StampChosen(BuiltIn::Star));
        enter(&mut app, Workspace::Sculpt);
        if paint_brush {
            update(&mut app, Message::BrushKindChanged(BrushKind::Paint));
        }
        row_brush(&mut app, 1.0, 1.5);
        set(&mut app, StudioMessage::StampChosen(BuiltIn::Bolt));
        app
    };
    let mut whole = ready(false);
    drag(&mut whole, &[CENTRE, far], 1);
    let whole = digest(&whole);

    let owing_with = |let_go: bool, paint_brush: bool| {
        let mut app = ready(paint_brush);
        // No time at all: a frame lays the one stamp every frame lays.
        app.studio.rows.budget = Some(Duration::ZERO);
        update(&mut app, moved(CENTRE));
        update(&mut app, pressed(CENTRE));
        update(&mut app, moved(far));
        update(&mut app, Message::Frame);
        if let_go {
            update(&mut app, released());
        }
        assert!(app.rows_owed(), "the fixture owes nothing");
        assert_ne!(digest(&app), whole, "the fixture's row is whole already");
        app
    };
    let owing = |let_go: bool| owing_with(let_go, false);

    let mut changed = owing(true);
    enter(&mut changed, Workspace::Paint);
    assert!(!changed.rows_owed(), "stamps are still owed in Paint");
    assert_eq!(changed.studio.built_in, Some(BuiltIn::Star));
    assert_eq!(digest(&changed), whole, "a row was cut short, or laid from Paint's picture");
    assert_eq!(changed.history_stats.undo_entries, 1, "the row let go was not ended");
    for _ in 0..4 {
        update(&mut changed, Message::Frame);
    }
    assert_eq!(digest(&changed), whole, "a frame in Paint laid more of the row");

    // The button still down: laid whole all the same.
    let mut held = owing(false);
    enter(&mut held, Workspace::Paint);
    assert!(!held.rows_owed());
    assert_eq!(digest(&held), whole);

    // With the paint brush in hand in Sculpt, where Stamp is on over any
    // brush: the rail has nothing to take up on the way into Paint, so no
    // message of its own has the row laid, and a frame in Paint would lay
    // the rest from the star.
    let mut painting = owing_with(true, true);
    enter(&mut painting, Workspace::Paint);
    assert!(!painting.rows_owed(), "stamps are still owed in Paint");
    for _ in 0..4 {
        update(&mut painting, Message::Frame);
    }
    assert_eq!(digest(&painting), whole, "a row was laid from Paint's picture");

    // And another picture picked, with stamps owed.
    let mut picked = owing(true);
    set(&mut picked, StudioMessage::StampChosen(BuiltIn::Dome));
    assert!(!picked.rows_owed());
    assert_eq!(digest(&picked), whole, "the stamps owed were laid from the picture picked after");
}

/// The lead, the size from pressure and the falloff are the one setting
/// they were, in every workspace: set in Sculpt they are Paint's, and set
/// in Paint they are the same there after a look at Transform.
#[test]
fn the_lead_and_the_falloff_are_every_workspaces() {
    let mut app = app();
    set(&mut app, StudioMessage::LazyChanged(24.0));
    set(&mut app, StudioMessage::SizeFromPressureChanged(0.5));
    update(&mut app, Message::FalloffChanged(FalloffCurve::Sharp));
    enter(&mut app, Workspace::Paint);
    assert_eq!(app.studio.lazy_px, 24.0);
    assert_eq!(app.studio.size_from_pressure, 0.5);
    assert_eq!(app.brush.falloff, FalloffCurve::Sharp);
    set(&mut app, StudioMessage::LazyChanged(8.0));
    enter(&mut app, Workspace::Transform);
    enter(&mut app, Workspace::Paint);
    assert_eq!(app.studio.lazy_px, 8.0);
    drop(app.stroke_panel());
}
