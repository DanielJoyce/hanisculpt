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
//! Applied, the brush is laid along the line as one stroke, through the
//! very road a pointer takes: [`Hani::sculpt_press`] and
//! [`Hani::drag_begun`] for the press, a move to each pixel of the line in
//! steps of at most [`STEP_PX`] through [`Hani::pointer_in`], and the
//! release. So a sketched stroke is whatever a drawn one along the same
//! pixels is, bit for bit, with no rule of its own: one undo entry; off
//! the model nothing is stamped (`surface_under` finds nothing) and the
//! stroke goes on from its last stamp when the line comes back over it;
//! mirrored as the brush mirrors; and a closed sketch is stroked round the
//! loop and ends where it began.
//!
//! While the line is laid the pressure is full, the lazy lead is off and
//! the pen does not lean: the line has none of the three, and the drawn
//! stroke it is the same as is a mouse's with the lead off. They are put
//! back as they were after. The brush's keys are read at Apply, as they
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
use iced::{Element, Length, Vector};

use super::sketching::{STRIP_WIDTH, bar_toggle, shape_tip};
use super::takes::Greyable;
use super::{Hani, Tool};
use crate::message::{Message, PaintTouch, PointerButton, PointerEvent, SketchMessage, Workspace};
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
    /// no lean. See the module's heading.
    ///
    /// What a press finds done is done here too: the press that began the
    /// line finished the stroke before it, and nothing stamps while a line
    /// is drawn; Enter and Apply are messages that `update` finishes the
    /// moves, rows and stamps before.
    #[contracts::debug_requires(
        self.moves.is_empty() && !self.rows_owed() && self.painting.waiting.is_empty(),
        "a stroke before the line is not finished"
    )]
    pub(super) fn lay_stroke_along(&mut self, sketch: &Sketch) {
        // A key may have put the brush down while the line's button was
        // held: the release applies what the press began, and there is no
        // brush left to lay.
        if !self.stroke_strip_shown() || !self.stroke_live() {
            self.status = "no stroke: the brush was put down".to_string();
            return;
        }
        let pixels = stroke_pixels(&sketch.line(), sketch.closed);
        let Some(&first) = pixels.first() else {
            return;
        };
        let kept = (self.pressure_enabled, self.tilt_enabled, self.studio.lazy_px, self.cursor);
        self.pressure_enabled = false;
        self.tilt_enabled = false;
        self.studio.lazy_px = 0.0;
        let size = Vector::new(self.viewport_size.x, self.viewport_size.y);

        // The press, as `on_pointer`'s: what it begins, then the drag
        // held and its first stamp.
        self.cursor = Some(first);
        // What it smooths is the line's: taken at the press of its drag
        // when this is that drag's release, or now at an Apply of its own.
        // See `app/shift_smooths.rs`.
        let kind = self.sculpt_press(first, self.begun_or_now());
        self.drag_begun(PointerButton::Left, kind, first);
        for pixel in &pixels[1..] {
            self.pointer_in(PointerEvent::Moved { position: Vector::new(pixel.x, pixel.y), size });
        }
        self.pointer_in(PointerEvent::Released { button: PointerButton::Left });
        // Laid now, and not over the frames to come: the stroke is one
        // action, and what follows it sees it done.
        self.finish_owed_rows();
        self.finish_waiting_stamps();

        (self.pressure_enabled, self.tilt_enabled, self.studio.lazy_px) = (kept.0, kept.1, kept.2);
        // The ring back where the pointer is.
        match kept.3 {
            Some(at) => {
                self.on_pointer(PointerEvent::Moved { position: Vector::new(at.x, at.y), size })
            }
            None => self.cursor = None,
        }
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
