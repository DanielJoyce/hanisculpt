// SPDX-License-Identifier: AGPL-3.0-only

//! In Paint, Shift blends the paint and never touches the shape (issue
//! 575). The maintainer, 2026-12-21: "Smooth in paint should be blend
//! instead." Driven by the application's messages and pointer events, with
//! a frame between moves as the window gives them (`row_tests::drag`).

use std::collections::HashSet;

use super::super::row_tests::{CENTRE, drag, line};
use super::super::test_support::{digest, painted, painted_cells, update, with_ball};
use super::tests::{across, keys, opened};
use super::*;
use crate::app::adding::Insert;
use crate::app::takes::ToolInHand;
use crate::app::{
    AddMessage, BrushMessage, LayersMessage, PaintMode, PaintTouchMessage, PaintingMessage,
    SketchMessage, StudioMessage, WorkspaceMessage,
};
use crate::message::Message;
use crate::sketch::Shape;
use crate::ui::greyed_tips_drawn_by;
use hani_core::paint::field::Rgba;
use hani_core::solid::Form;
use hani_core::{BrushKind, MirrorAxis};

/// An application with Paint open, over a small ball.
fn in_paint() -> Hani {
    let mut app = with_ball(10.0);
    update(&mut app, Message::Brush(BrushMessage::Radius(1.0)));
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    app
}

/// A drag with Shift held from before its press to after its release.
fn shift_drag(app: &mut Hani, points: &[[f32; 2]]) {
    keys(app, true);
    drag(app, points, 1);
    keys(app, false);
}

/// The fault the ticket was opened for: whatever touch is in hand, a Shift
/// drag in Paint leaves every bit of the sculpt field as it was.
#[test]
fn a_shift_drag_in_paint_leaves_the_shape_alone_under_every_touch() {
    let mut app = in_paint();
    let shape = digest(&app);
    let mut wrong = Vec::new();
    for touch in PaintTouch::ALL {
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
        shift_drag(&mut app, &across());
        if digest(&app) != shape {
            wrong.push(touch);
            while digest(&app) != shape {
                update(&mut app, Message::Undo);
            }
        }
    }
    assert!(wrong.is_empty(), "the shape changed under {wrong:?}");
}

/// Nor with what Sculpt left on: the stamp turned on there, and a part
/// taken up.
#[test]
fn a_shift_drag_in_paint_sets_nothing_down() {
    let mut app = opened();
    update(&mut app, Message::Studio(StudioMessage::StampToggled(true)));
    assert!(app.stamping(), "the stamp was not taken up");
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    let (shape, bodies) = (digest(&app), app.doc.node_count());
    shift_drag(&mut app, &across());
    assert_eq!(digest(&app), shape, "the stamp left on shaped the model");

    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    update(&mut app, Message::Add(AddMessage::Chosen(Some(Insert::Shape(Form::Ball)))));
    assert!(app.inserting(), "no part was taken up: {}", app.status);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    shift_drag(&mut app, &across());
    app.finish_placed();
    assert_eq!(digest(&app), shape, "the part in hand shaped the model");
    assert_eq!(app.doc.node_count(), bodies, "the part in hand was set down");
}

/// Paint open, a stroke of it across the ball, and a second layer over
/// that with a stroke of its own: what a Shift drag along [`down`] has to
/// blend, over paint it has no business with.
fn two_layers_painted() -> Hani {
    let mut app = in_paint();
    drag(&mut app, &across(), 1);
    update(&mut app, Message::Layers(LayersMessage::Added));
    drag(&mut app, &across(), 1);
    app
}

/// Down across the ball, crossing [`across`].
fn down() -> Vec<[f32; 2]> {
    line([CENTRE[0] + 20.0, CENTRE[1] - 30.0], [CENTRE[0] + 30.0, CENTRE[1] + 30.0], 8)
}

/// The active layer's own paint, with the other layer put in its place and
/// back by the messages of a click.
fn paint_of_each_layer(app: &mut Hani) -> Vec<Vec<Rgba>> {
    let active = app.doc.active_volume().layers().active();
    let count = app.doc.active_volume().layers().metas().len();
    let mut each = Vec::new();
    for layer in 0..count {
        update(app, Message::Layers(LayersMessage::Chosen(layer)));
        each.push(painted(app));
    }
    update(app, Message::Layers(LayersMessage::Chosen(active)));
    each
}

/// What a blend is: the active layer's paint changed and no other's, the
/// shape as it was, one undo entry, and an undo that puts every voxel back.
/// Shift over Loaded and the Smooth touch chosen are the same stroke.
#[test]
fn a_blend_is_one_entry_on_the_active_layer() {
    let mut laid = Vec::new();
    for touch in [PaintTouch::Loaded, PaintTouch::Smooth] {
        let mut app = two_layers_painted();
        let (before, shape) = (paint_of_each_layer(&mut app), digest(&app));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
        let entries = app.history.stats().undo_entries;
        if touch == PaintTouch::Smooth {
            drag(&mut app, &down(), 1);
        } else {
            shift_drag(&mut app, &down());
        }
        assert_eq!(app.history.stats().undo_entries, entries + 1, "{touch:?}: not one entry");
        let after = paint_of_each_layer(&mut app);
        assert_eq!(digest(&app), shape, "{touch:?}: the shape changed");
        assert_eq!(after[0], before[0], "{touch:?}: the layer under changed");
        assert_ne!(after[1], before[1], "{touch:?}: nothing was blended");
        update(&mut app, Message::Undo);
        assert!(paint_of_each_layer(&mut app) == before, "{touch:?}: an undo left something");
        laid.push(after);
    }
    assert!(laid[0] == laid[1], "Shift is not the Smooth touch");
}

/// Each touch with Shift held blends as Loaded does: Fill, the airbrush and
/// the decal, which do not stamp paint along a stroke, among them.
#[test]
fn shift_blends_the_same_under_every_touch() {
    let blended = |touch: PaintTouch| {
        let mut app = in_paint();
        drag(&mut app, &across(), 1);
        let (before, shape) = (painted(&app), digest(&app));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
        shift_drag(&mut app, &down());
        assert_eq!(digest(&app), shape, "{touch:?}: the shape changed");
        assert!(painted(&app) != before, "{touch:?}: nothing was blended");
        painted(&app)
    };
    let loaded = blended(PaintTouch::Loaded);
    for touch in [PaintTouch::Sponge, PaintTouch::Fill, PaintTouch::Airbrush, PaintTouch::Decal] {
        assert!(blended(touch) == loaded, "{touch:?}: another blend");
    }
}

/// Under Shift what is in hand is the Smooth touch, whichever is picked, so
/// the bar and the ring have what a stroke of it reads: a radius over Fill.
/// And over Fill, which has no size, the stroke is the Smooth touch's own,
/// in its size and in how far apart its stamps are.
#[test]
fn under_shift_the_smooth_touch_is_in_hand() {
    let mut app = in_paint();
    for touch in PaintTouch::ALL {
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
        let aside = app.tool_in_hand();
        keys(&mut app, true);
        assert_eq!(app.tool_in_hand(), ToolInHand::PaintStroke { laid: false }, "{touch:?}");
        keys(&mut app, false);
        assert_eq!(app.tool_in_hand(), aside, "{touch:?} after Shift");
    }

    let blended = |shift: bool| {
        let mut app = in_paint();
        drag(&mut app, &across(), 1);
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Fill)));
        let mm = app.brush.radius;
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Smooth)));
        update(&mut app, Message::Brush(BrushMessage::Radius(2.0 * mm)));
        if shift {
            update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Fill)));
            assert_eq!(app.brush.radius, mm, "Fill took the Smooth touch's size");
            shift_drag(&mut app, &down());
        } else {
            drag(&mut app, &down(), 1);
        }
        painted(&app)
    };
    assert!(blended(true) == blended(false), "Shift over Fill is not the Smooth touch");
}

/// The mirrors are honoured, as by any stroke of the paint brush: with one
/// on, a stroke down one side blends the paint of both. The two sides are
/// told apart by the sign of x, the mirror's axis.
#[test]
fn a_blend_honours_the_mirror() {
    // Paint on both sides, and what a stroke down the right one changed.
    let changed = |mirrored: bool| {
        let mut app = in_paint();
        update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
        drag(&mut app, &across(), 1);
        if !mirrored {
            update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
        }
        let before: HashSet<_> = painted_cells(&app).into_iter().collect();
        shift_drag(&mut app, &down());
        let mut sides = [0usize; 2];
        for (cell, _) in painted_cells(&app).iter().filter(|cell| !before.contains(cell)) {
            sides[usize::from(cell.x > 0)] += 1;
        }
        sides
    };
    let [off, on] = [changed(false), changed(true)];
    assert!(off[1] > 0 && off[0] * 4 < off[1], "one side alone was to change: {off:?}");
    assert!(on[0] * 10 > on[1] * 9 && on[1] * 10 > on[0] * 9, "not both sides: {on:?}");
}

/// A layer locked or hidden is refused, as it is to any stroke of paint,
/// and one with nothing on it is said to have nothing.
#[test]
fn a_blend_is_refused_on_a_layer_that_takes_none() {
    for (message, why) in
        [(LayersMessage::Locked(1), "is locked"), (LayersMessage::Shown(1), "is hidden")]
    {
        let mut app = two_layers_painted();
        let before = paint_of_each_layer(&mut app);
        update(&mut app, Message::Layers(message));
        let entries = app.history.stats().undo_entries;
        shift_drag(&mut app, &down());
        assert!(app.status.ends_with(why), "{why}: {}", app.status);
        assert_eq!(app.history.stats().undo_entries, entries, "{why}: an entry");
        assert!(paint_of_each_layer(&mut app) == before, "{why}: blended all the same");
    }

    let mut app = in_paint();
    drag(&mut app, &across(), 1);
    update(&mut app, Message::Layers(LayersMessage::Added));
    let entries = app.history.stats().undo_entries;
    shift_drag(&mut app, &down());
    assert_eq!(app.status, "nothing is painted on this layer to smooth");
    assert_eq!(app.history.stats().undo_entries, entries, "an entry for nothing");
}

/// A Line of the Stroke strip let go with Shift held blends along the line,
/// and the shape is as it was.
#[test]
fn a_sketch_applied_with_shift_held_blends() {
    let mut app = in_paint();
    drag(&mut app, &across(), 1);
    update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(Shape::Line))));
    assert!(app.stroke_sketches(), "no line on the strip");
    let (before, shape, entries) = (painted(&app), digest(&app), app.history.stats().undo_entries);
    shift_drag(&mut app, &down());
    assert!(painted(&app) != before, "nothing was blended");
    assert_eq!(digest(&app), shape, "the shape changed");
    assert_eq!(app.history.stats().undo_entries, entries + 1, "not one entry");
}

/// In Sculpt the paint brush keeps Sculpt's rule: Shift smooths the shape.
#[test]
fn shift_over_the_paint_brush_in_sculpt_smooths_the_shape() {
    let mut app = opened();
    update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Paint)));
    let shape = digest(&app);
    shift_drag(&mut app, &across());
    assert_ne!(digest(&app), shape, "Shift in Sculpt left the shape");
}

/// Smooth lays no colour, so what chooses one is greyed under it, moves no
/// layer and keeps the way of painting; under Shift the tab stays the
/// tool in hand's.
#[test]
fn choosing_smooth_greys_the_colour_and_moves_no_layer() {
    let greyed = |app: &Hani| greyed_tips_drawn_by(|| drop(app.paint_in_hand())).len();
    let mut app = two_layers_painted();
    update(&mut app, Message::Painting(PaintingMessage::Mode(PaintMode::Glaze)));
    let active = app.doc.active_volume().layers().active();
    let live = greyed(&app);
    keys(&mut app, true);
    assert_eq!(greyed(&app), live, "Shift greyed the tab");
    keys(&mut app, false);
    update(&mut app, Message::Painting(PaintingMessage::PickArmed));
    assert!(app.painting.picking);
    update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Smooth)));
    assert!(!app.painting.picking, "an armed eyedropper stayed so");
    assert!(greyed(&app) > live, "nothing is greyed under Smooth");
    assert_eq!(app.doc.active_volume().layers().active(), active, "the layer moved");
    assert_eq!(app.painting.mode, PaintMode::Glaze, "the way of painting changed");
    update(&mut app, Message::Painting(PaintingMessage::PickArmed));
    assert!(!app.painting.picking, "the eyedropper was armed under Smooth");
}
