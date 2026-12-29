// SPDX-License-Identifier: AGPL-3.0-only

//! A brush's stroke laid along a sketch (stage K5 of `docs/SKETCH.md`,
//! issue 390).
//!
//! In Sculpt and Paint, with a brush whose stroke is a run of stamps, the
//! bar has a strip, Stroke: Drawn, Line, Polyline, Curve. Drawn is the
//! brush as it always was. A shape is the cut's sketch: the same state
//! machine, layer, keys and Edit (`app/sketching.rs`), begun as
//! `CutDrag::Stroke` and offered the three shapes that are lines
//! (`sketch::STROKE`). Nothing is shaded and no mirror twin is drawn: the
//! layer draws the line and its knots.
//!
//! Applied, the brush is laid along the line as one stroke, by the very
//! code a pointer's stroke is: [`Hani::press_in_hand`] and
//! [`Hani::drag_begun`] for the press, [`Hani::sculpt_to`] for a move to
//! each pixel of the line in steps of at most [`STEP_PX`], and
//! [`Hani::finish_stroke`] for the release. So a sketched stroke is
//! whatever a drawn one along the same pixels is, bit for bit, with no rule
//! of its own: one undo entry; off the model nothing is stamped
//! (`surface_under` finds nothing) and the stroke goes on from its last
//! stamp when the line comes back over it; mirrored as the brush mirrors;
//! and a closed sketch is stroked round the loop and ends where it began.
//! It differs in one thing: a line that begins over another body is still
//! laid on the one in hand, where a pointer's press chooses the other. A
//! click with a Line or Freehand chosen is no line, and chooses it (issue
//! 415); with a Polyline or a Curve a click is a point.
//!
//! **It is laid over the frames after Apply**, a frame's worth to a frame,
//! from the queue a row of stamps waits in (`app/rows.rs`, issue 414), and
//! the status line says so until it is done. For Smooth, which lays by the
//! frame as well as by the stamp, the drawn stroke it is the same as is one
//! with [`super::rows::A_HANDS_MOVES`] moves to a frame, however many the
//! window's frame had time for. What is done meanwhile finds the stroke
//! finished, or lets it go on: `Class::lets_rows_wait`.
//!
//! While the line is laid the pressure is full, the lazy lead is off and
//! the pen does not lean: the line has none of the three, and the drawn
//! stroke it is the same as is a mouse's with the lead off. They are the
//! hand's again between the frames. The brush's keys are read at Apply, as they
//! would be at a press: Shift smooths, and Ctrl, Alt or the eraser
//! inverts. So Shift does not hold a Line to steps of 15 degrees here, as
//! it does with the cut: the brush's meaning wins, as the mask's does.
//!
//! With a cable in hand, laid or hung, the strip is live and offers
//! Freehand besides (`sketch::CABLE`), and Apply lays the cable along the
//! line instead (`app/sketch_tube.rs`, issue 571).
//!
//! The strip is greyed for a brush that drags one press, for which a line
//! means nothing: Move, a picture stamped once, a part or a shape being
//! added that is not a cable; and for the paint brush's Fill, which pours at a press, its
//! Decal, which dabs, its Airbrush, which sprays by the clock, and while
//! the eyedropper waits for its press. Each can be live again with another
//! brush, so the strip is greyed and not hidden (issue 333). A picture
//! stamped as a row (Along above zero) is a run of stamps, and is laid
//! along the line as a row.
//!
//! Edit is kept in `sketch.conf`. The strip is not kept: it is Drawn at
//! each start.

use glam::Vec2;
use iced::widget::container;
use iced::{Element, Length};

use super::rows::{HandsFrame, Line};
use super::shift_smooths::Begun;
use super::sketching::{STRIP_WIDTH, bar_toggle, shape_tip};
use super::takes::Greyable;
use super::{Drag, DragKind, Hani, Tool};
use crate::message::{Message, PaintTouch, PointerButton, SketchMessage, Workspace};
use crate::sketch::{self, Sketch};
use hani_core::BrushKind;

/// The longest step a sketched stroke's pointer takes along the line, in
/// pixels: the lead's decision on issue 390. A stamp is laid a spacing of
/// the brush apart along the surface whatever the step, so the step only
/// has to be short beside the smallest spacing a brush has on the screen.
pub(super) const STEP_PX: f32 = 2.0;

/// The pixels a sketched stroke's pointer goes through along `line`: its
/// first point, then every point of it in order, with as few points
/// between two of them, evenly spaced, as keep each step at most
/// [`STEP_PX`]. Closed, the line is gone round and ends at its first
/// point again.
#[contracts::debug_ensures(ret.first() == line.first())]
#[contracts::debug_ensures(
    ret.windows(2).all(|pair| pair[0].distance(pair[1]) <= STEP_PX * (1.0 + 1.0e-4))
)]
#[contracts::debug_ensures(!closed || line.len() < 2 || ret.last() == line.first())]
pub(super) fn stroke_pixels(line: &[Vec2], closed: bool) -> Vec<Vec2> {
    let Some(&first) = line.first() else {
        return Vec::new();
    };
    let mut corners: Vec<Vec2> = line.to_vec();
    if closed && line.len() >= 2 {
        corners.push(first);
    }
    let mut out = vec![first];
    for pair in corners.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let length = from.distance(to);
        if length == 0.0 {
            continue;
        }
        let steps = (length / STEP_PX).ceil().max(1.0) as usize;
        for step in 1..steps {
            out.push(from.lerp(to, step as f32 / steps as f32));
        }
        // The corner itself, and not where the last step's sum came to.
        out.push(to);
    }
    out
}

impl Hani {
    /// Whether the brush in hand lays a run of stamps along a stroke, so
    /// that a line can be stroked: the Stroke strip can be pressed. The
    /// brush chosen, and not the one Shift makes of it, so that the strip
    /// does not flicker with Shift.
    pub(super) fn stroke_live(&self) -> bool {
        if self.inserting() {
            // A cable is a tube along a path, and a sketch is a path; a
            // shape, a body or a model is one press dragged (issue 571).
            return self.cable_in_hand();
        }
        if self.stamping() {
            // A picture pressed once is one press dragged; a row of them is
            // a run of stamps.
            return self.studio.stamp_along > 0.0;
        }
        match self.brush.kind {
            BrushKind::Move => false,
            BrushKind::Paint => {
                !self.painting.picking
                    && !matches!(
                        self.touch.kind,
                        PaintTouch::Fill | PaintTouch::Decal | PaintTouch::Airbrush
                    )
            }
            _ => true,
        }
    }

    /// Whether the bar shows the Stroke strip: the brush in hand, in Sculpt
    /// or Paint, and the left click not taken by a measurement or the
    /// revolve's axis.
    pub(super) fn stroke_strip_shown(&self) -> bool {
        self.tool == Tool::Sculpt
            && matches!(self.desk.now, Workspace::Sculpt | Workspace::Paint)
            && !self.measure.armed
            && !self.revolve.armed
    }

    /// The shapes the Stroke strip offers: the three lines for a brush,
    /// and with a cable in hand every shape, Freehand too, open or closed
    /// (`app/sketch_tube.rs`).
    pub(super) fn stroke_offer(&self) -> sketch::Offer {
        if self.cable_in_hand() { sketch::CABLE } else { sketch::STROKE }
    }

    /// Whether a press of the brush draws a sketch to stroke along rather
    /// than a stroke: a shape chosen on the strip, and the strip live.
    pub(super) fn stroke_sketches(&self) -> bool {
        self.sketch.stroke_shape.is_some() && self.stroke_strip_shown() && self.stroke_live()
    }

    /// The brush laid along a finished sketch, as one stroke: what a
    /// pointer pressed at its first pixel, moved through
    /// [`stroke_pixels`] and let go does, with full pressure, no lead and
    /// no lean. The press is laid here, and the moves from here on: see
    /// the module's heading.
    ///
    /// What a press finds done is done here too: the press that began the
    /// line finished the stroke before it, and nothing stamps while a line
    /// is drawn; Enter and Apply are messages that `update` finishes the
    /// moves, rows and stamps before.
    #[contracts::debug_requires(
        self.moves.is_empty() && !self.rows_owed() && self.painting.waiting.is_empty(),
        "a stroke before the line is not finished"
    )]
    #[contracts::debug_requires(self.stroke_sketches(), "a line outlived its brush")]
    pub(super) fn lay_stroke_along(&mut self, sketch: &Sketch, begun: Begun) {
        let pixels = stroke_pixels(&sketch.line(), sketch.closed);
        let Some(&first) = pixels.first() else {
            return;
        };
        // The drag that drew the line, if this is its release: it is being
        // ended (`Hani::end_the_drag`), and is put back to be. The line's
        // own is held only for as long as something of it is laid.
        let (held, cursor, hover) = (self.drag, self.cursor, self.hover);
        let hand = self.take_the_hand_off();

        // The press, as `on_pointer`'s: what it begins, then the drag
        // held and its first stamp. What it smooths is `begun`, the
        // Apply's (`Hani::sketch_event`). See `app/shift_smooths.rs`. It is
        // the body in hand's, whatever the line begins over (issue 415).
        self.cursor = Some(first);
        let kind = self.press_in_hand(first, begun);
        self.drag_begun(PointerButton::Left, kind, first);
        // Whether the moves are a row's is asked with the drag held, which
        // is what knows whether it smooths instead.
        let row = self.stamping() && !self.smooths_over();

        self.put_the_hand_back(hand);
        self.drag = held;
        // The ring back where the pointer is.
        self.cursor = cursor;
        self.hover = hover;

        // A press may be refused: no stroke.
        if let DragKind::Sculpt(direction, begun) = kind {
            self.owe_a_line(Line { moves: &pixels[1..], direction, begun, origin: first, row });
            // The release: ended now, or when the last of it is laid.
            self.finish_stroke();
        }
        if let Some(at) = cursor {
            self.refresh_hover(at);
        }
        self.refresh_overlay();
    }

    /// Lay one hand's frame of a sketched line: its moves as a frame of a
    /// drag's are handled (`Hani::handle_moves`), under the drag, the view
    /// and the settings the line has, which are not the pointer's of now.
    /// They are put back after.
    pub(super) fn lay_a_hands_frame(&mut self, group: &HandsFrame) {
        let kind = DragKind::Sculpt(group.direction, group.begun);
        let drag = Drag { button: PointerButton::Left, kind, origin: group.origin, pivot: None };
        let held = self.drag.replace(drag);
        let camera = std::mem::replace(&mut self.camera, group.camera);
        let viewport = std::mem::replace(&mut self.viewport_size, group.viewport);
        let hand = self.take_the_hand_off();
        let batching = self.batching;

        let last = group.moves().len().saturating_sub(1);
        for (index, &pixel) in group.moves().iter().enumerate() {
            self.batching = index < last;
            // The last of them ends the frame. See `end_the_frame`.
            self.sculpt_to(pixel, group.direction, false);
        }

        self.batching = batching;
        self.put_the_hand_back(hand);
        self.viewport_size = viewport;
        self.camera = camera;
        self.drag = held;
    }

    /// Full pressure, no lean and no lead, which is what a line has. What
    /// the hand has is given back, for [`Hani::put_the_hand_back`].
    fn take_the_hand_off(&mut self) -> Hand {
        Hand {
            pressure: std::mem::replace(&mut self.pressure_enabled, false),
            tilt: std::mem::replace(&mut self.tilt_enabled, false),
            lead: std::mem::replace(&mut self.studio.lazy_px, 0.0),
        }
    }

    fn put_the_hand_back(&mut self, hand: Hand) {
        self.pressure_enabled = hand.pressure;
        self.tilt_enabled = hand.tilt;
        self.studio.lazy_px = hand.lead;
    }

    /// The brush's controls on the bar: the Stroke strip, and with a shape
    /// chosen its Edit. Greyed, not hidden, for a brush that lays no run of
    /// stamps (issue 333).
    pub(super) fn stroke_sketch_bar(&self) -> Vec<Element<'_, Message>> {
        let live = self.stroke_live();
        let shape = self.sketch.stroke_shape;
        let cable = self.cable_in_hand();
        let offered = self.stroke_offer().shapes;
        let choices = std::iter::once((None, "Drawn", "The brush as the pointer draws it")).chain(
            offered.iter().map(move |&each| (Some(each), each.name(), stroke_tip(each, cable))),
        );
        let strip = if live {
            crate::ui::segmented_tips(choices, shape, |shape| {
                Message::Sketch(SketchMessage::StrokeShape(shape))
            })
        } else {
            crate::ui::segmented_greyed(choices, shape, self.why_greyed(Greyable::StrokeShape))
        };
        // The cut's strip is four wide; this one is Drawn and the shapes.
        let wide = STRIP_WIDTH * (offered.len() + 1) as f32 / 4.0;
        let mut controls: Vec<Element<'_, Message>> =
            vec![container(strip).width(Length::Fixed(wide)).into()];
        if shape.is_none() {
            return controls;
        }
        let edit = self.sketch.settings.stroke_edit;
        controls.push(bar_toggle(
            "Edit",
            edit,
            live,
            Message::Sketch(SketchMessage::StrokeEdit(!edit)),
            "Keep the finished line up to move its points before the brush is laid along it",
            Some(self.why_greyed(Greyable::StrokeShape)),
        ));
        controls
    }
}

/// What a drawn stroke has of the hand, and a line has not: whether the
/// pen's pressure and lean are heeded, and the lead in pixels.
struct Hand {
    pressure: bool,
    tilt: bool,
    lead: f32,
}

/// What a shape on the Stroke strip is, for its tip: the cut's, but for
/// the Line, whose tip says what is laid.
fn stroke_tip(shape: crate::sketch::Shape, cable: bool) -> &'static str {
    match shape {
        crate::sketch::Shape::Line if cable => {
            "A straight line from the press to the release; the cable is laid along it"
        }
        crate::sketch::Shape::Line => {
            "A straight line from the press to the release; the brush is laid along it"
        }
        other => shape_tip(other),
    }
}
