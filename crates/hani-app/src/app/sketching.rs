// SPDX-License-Identifier: AGPL-3.0-only

//! The sketch in the application (issue 387, stage K2 of `docs/SKETCH.md`):
//! the state the cut and Part's Line are drawn with, what the pointer and
//! the keys do to it, the bar that sets it, the layer on the glass that
//! draws it, and the settings kept for it.
//!
//! `crate::sketch` is the state machine and is pure. This is what holds
//! it: the time of a click, which tool a sketch was begun for, and when it
//! goes because that tool went. The cutter a sketch makes, and the cut, are
//! `app/cutting.rs`'s.
//!
//! # Whose sketch
//!
//! A press of the cut or of Part's Line begins a sketch for that tool
//! (`part_tool::CutDrag`). A sketch whose tool is no longer in hand (another
//! tool, the other way of Part, another workspace) is dropped after the
//! message that put it down (`Hani::sketch_follows_the_tool`), one whose
//! shape is no longer the strip's with the message that chose another, and
//! one over a document that went with it (`Hani::replace_document`). Its
//! button may still be down: the drag ends there, and the release lays
//! nothing (issue 406). Undo leaves a sketch up: it is drawn on the glass
//! and not on the model.
//!
//! # On the glass
//!
//! A sketch is kept in widget pixels and drawn there, so turning or zooming
//! the view with Edit on leaves it where it was drawn: it is applied to the
//! view as it is when it is applied.
//!
//! # Kept
//!
//! In `sketch.conf`: the cut's shape, its Edit and its Through, Part's
//! Edit, and the mask's shape (Brush or one of the four), its Edit and its
//! Through (issue 388), each with its control on the bar. Flip is not kept:
//! it is off each time the cut, or the mask, is taken up. A browser keeps
//! no settings file: there the settings last until the page is left.

use glam::{Vec2, Vec3};
use iced::widget::{button, canvas, container, text};
use iced::{Element, Length, Point};
use web_time::Instant;

use super::part_tool::CutDrag;
use super::refused_tools;
use super::shift_smooths::Begun;
use super::sketch_twin::SketchTwin;
use super::status::Status;
use super::takes::Greyable;
use super::{CLICK_SLOP_PX, Hani, Tool};
use crate::message::Message;
use crate::sketch::{self, Event, Offer, Shape, Sketcher, Undrawn};
use crate::theme;

/// The settings' file.
const FILE: &str = "sketch.conf";

/// How wide the cut's strip of shapes is on the bar.
pub(super) const STRIP_WIDTH: f32 = 280.0;

/// The sketch's settings that are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SketchSettings {
    /// The cut's shape.
    pub cut_shape: Shape,
    /// The cut's Edit.
    pub cut_edit: bool,
    /// The cut's Through.
    pub cut_through: bool,
    /// Part's Edit.
    pub part_edit: bool,
    /// The mask's shape, or `None` for Brush: the mask as it always was.
    pub mask_shape: Option<Shape>,
    /// The mask's Edit.
    pub mask_edit: bool,
    /// The mask's Through.
    pub mask_through: bool,
    /// The revolve's shape (issue 389).
    pub revolve_shape: Shape,
    /// The revolve's Edit.
    pub revolve_edit: bool,
    /// The brush's Edit, beside its Stroke strip (issue 390). The strip
    /// itself is not kept: it is Drawn at each start.
    pub stroke_edit: bool,
}

impl Default for SketchSettings {
    /// The lead's decisions on issues 387 and 388: the cut a Line, the mask
    /// Brush, Edit off for both, and Through on for both. The maintainer, on
    /// 2026-12-14: "A closed shape should be a "cylinder" that punches
    /// through." And the lead's on issue 389: the revolve Freehand, with
    /// Edit on. And the lead's on issue 390: the brush's Edit off.
    fn default() -> Self {
        Self {
            cut_shape: Shape::Line,
            cut_edit: false,
            cut_through: true,
            part_edit: false,
            mask_shape: None,
            mask_edit: false,
            mask_through: true,
            revolve_shape: Shape::Freehand,
            revolve_edit: true,
            stroke_edit: false,
        }
    }
}

/// The word in the settings file for the mask's Brush.
const BRUSH_KEY: &str = "brush";

impl SketchSettings {
    /// The settings as kept in `places`, or the defaults.
    pub(super) fn kept(places: &crate::paths::Places) -> Self {
        let text = places.config_file(FILE).and_then(|path| std::fs::read_to_string(path).ok());
        Self::from_setting(text.as_deref().unwrap_or(""))
    }

    /// Read from the file's text. What is not understood is the default:
    /// nonsense in the file does not stop the application.
    pub(super) fn from_setting(text: &str) -> Self {
        let mut settings = Self::default();
        let flag = |value: &str, default: bool| match value {
            "true" => true,
            "false" => false,
            _ => default,
        };
        for (key, value) in crate::paths::entries(text) {
            match key {
                "cut_shape" => {
                    settings.cut_shape = Shape::from_key(value).unwrap_or(settings.cut_shape);
                }
                "cut_edit" => settings.cut_edit = flag(value, settings.cut_edit),
                "cut_through" => settings.cut_through = flag(value, settings.cut_through),
                "part_edit" => settings.part_edit = flag(value, settings.part_edit),
                "mask_shape" => {
                    settings.mask_shape = match value {
                        BRUSH_KEY => None,
                        _ => Shape::from_key(value).or(settings.mask_shape),
                    };
                }
                "mask_edit" => settings.mask_edit = flag(value, settings.mask_edit),
                "mask_through" => settings.mask_through = flag(value, settings.mask_through),
                "revolve_shape" => {
                    settings.revolve_shape =
                        Shape::from_key(value).unwrap_or(settings.revolve_shape);
                }
                "revolve_edit" => settings.revolve_edit = flag(value, settings.revolve_edit),
                "stroke_edit" => settings.stroke_edit = flag(value, settings.stroke_edit),
                _ => {}
            }
        }
        settings
    }

    pub(super) fn setting(&self) -> String {
        format!(
            "cut_shape = {}\ncut_edit = {}\ncut_through = {}\npart_edit = {}\n\
             mask_shape = {}\nmask_edit = {}\nmask_through = {}\n\
             revolve_shape = {}\nrevolve_edit = {}\nstroke_edit = {}\n",
            self.cut_shape.key(),
            self.cut_edit,
            self.cut_through,
            self.part_edit,
            self.mask_shape.map_or(BRUSH_KEY, Shape::key),
            self.mask_edit,
            self.mask_through,
            self.revolve_shape.key(),
            self.revolve_edit,
            self.stroke_edit
        )
    }

    /// Write the settings out to `places`. In a browser nothing is kept, and
    /// a switch of the bar does not say so at each press.
    fn keep(&self, places: &crate::paths::Places) -> Result<(), String> {
        if cfg!(target_arch = "wasm32") {
            return Ok(());
        }
        crate::files::keep(places.config_file(FILE).as_deref(), &self.setting())
    }
}

/// What the application holds of the sketch.
#[derive(Debug, Clone, Default)]
pub(super) struct Sketching {
    /// The sketch being drawn or up in Edit.
    pub sketcher: Sketcher,
    /// What the sketch up was begun for.
    pub purpose: Option<CutDrag>,
    /// What is kept.
    pub settings: SketchSettings,
    /// The cut's Flip: the other side goes. Off each time the cut is taken
    /// up.
    pub flip: bool,
    /// The mask's Flip: the other side is masked. Off each time the mask is
    /// taken up.
    pub mask_flip: bool,
    /// The brush's Stroke strip: the shape a stroke is laid along, or
    /// `None` for Drawn, the brush as it always was (issue 390). Not kept:
    /// Drawn at each start. See `app/sketch_stroke.rs`.
    pub stroke_shape: Option<Shape>,
    /// The time a click is read at, for a double click. Set by a test; in a
    /// test build it otherwise stands still at the first time it was asked,
    /// so that no test reads the clock to decide anything.
    pub clock: Option<Instant>,
    /// What the view shows under a grid over it, kept while a closed
    /// sketch is shaded. See `app/sketch_shade.rs`.
    pub seen: crate::app::sketch_shade::SeenCache,
    /// How long a frame goes on looking under a closed sketch, or `None`
    /// for as long as it takes: the whole look at once. Set for the window
    /// as a row of stamps' is (`app/rows.rs`); see `app/sketch_shade.rs`.
    pub look_budget: Option<std::time::Duration>,
}

/// The sketch the cut and Part's Line are drawn with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SketchMessage {
    /// The cut's shape, on its strip.
    Shape(crate::sketch::Shape),
    /// The cut's Edit: a finished sketch stays up to be changed.
    Edit(bool),
    /// The cut's Flip: the other side goes.
    Flip(bool),
    /// The cut's Through: a closed sketch goes all the way through.
    Through(bool),
    /// Part's Edit.
    PartEdit(bool),
    /// The mask's shape, on its strip: `None` is Brush (issue 388).
    MaskShape(Option<crate::sketch::Shape>),
    /// The mask's Edit.
    MaskEdit(bool),
    /// The mask's Flip: the other side is masked.
    MaskFlip(bool),
    /// The mask's Through: a closed sketch masks all the way through.
    MaskThrough(bool),
    /// The mask's brush's Through: thin parts are masked on both sides
    /// (issue 695).
    MaskBrushThrough(bool),
    /// How far the edge of a mask's shape fades, in voxels.
    MaskFeather(f32),
    /// The feather's slider let go: written.
    MaskFeatherKept,
    /// The revolve's shape, on its strip (issue 389).
    RevolveShape(crate::sketch::Shape),
    /// The revolve's Edit.
    RevolveEdit(bool),
    /// The brush's Stroke strip: `None` is Drawn (issue 390).
    StrokeShape(Option<crate::sketch::Shape>),
    /// The brush's Edit, beside its Stroke strip.
    StrokeEdit(bool),
    /// The sketch up in Edit applied.
    Apply,
    /// The sketch up dropped.
    Drop,
}

impl Hani {
    /// What a tool takes. The Stroke strip's is the brush's, or a cable's
    /// with a cable in hand (`Hani::stroke_offer`).
    fn offer(&self, what: CutDrag) -> Offer {
        match what {
            CutDrag::Line => sketch::PART_LINE,
            CutDrag::Carve | CutDrag::Ring => sketch::CUT,
            CutDrag::Mask => sketch::MASK,
            CutDrag::Revolve => sketch::REVOLVE,
            CutDrag::Stroke => self.stroke_offer(),
        }
    }
}

/// Pixels to picture coordinates (see [`crate::camera::ViewFrame`]): an
/// affine map, for a perspective camera has no other distortion and an
/// orthographic one has none at all. Built from the middle of the
/// view and a step across and down from it, so that a point far outside the
/// view needs no ray.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PictureMap {
    centre: Vec2,
    at_centre: Vec2,
    across: Vec2,
    down: Vec2,
}

impl PictureMap {
    pub(super) fn map(&self, pixel: Vec2) -> Vec2 {
        let offset = pixel - self.centre;
        self.at_centre + self.across * offset.x + self.down * offset.y
    }

    /// Picture units in a pixel.
    pub(super) fn scale(&self) -> f32 {
        self.across.length()
    }
}

/// The camera's frame: the eye, the axes across the screen, up it and into
/// it, and which projection is on. See [`crate::camera::ViewFrame`].
pub(super) type ViewAxes = crate::camera::ViewFrame;

/// What the layer draws, worked out where a test can read it.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct SketchDrawing {
    /// What would go, as a closed outline filled by the even-odd rule, or
    /// several of them: nothing for Part, which keeps both sides.
    pub region: Vec<Vec<Vec2>>,
    /// The line as drawn.
    pub line: Vec<Vec2>,
    pub closed: bool,
    /// The knots, in Edit and while points are placed.
    pub knots: Vec<Vec2>,
    /// The first point, lit while a release or a click there would close.
    pub lit_first: Option<Vec2>,
    /// Where the line's cut, mirrored through each mirror plane, meets the
    /// surface.
    pub twins: Vec<SketchTwin>,
}

impl SketchDrawing {
    /// Whether the region shades `pixel`.
    #[cfg(test)]
    pub(super) fn shades(&self, pixel: Vec2) -> bool {
        self.region.iter().filter(|outline| hani_core::outline::contains(outline, pixel)).count()
            % 2
            == 1
    }
}

/// The layer over the viewport.
struct SketchLayer(SketchDrawing);

impl<Message> canvas::Program<Message> for SketchLayer {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let drawing = &self.0;
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let point = |p: &Vec2| Point::new(p.x, p.y);
        let path = |points: &[Vec2], closed: bool| {
            canvas::Path::new(|path| {
                for (index, p) in points.iter().enumerate() {
                    if index == 0 { path.move_to(point(p)) } else { path.line_to(point(p)) }
                }
                if closed {
                    path.close();
                }
            })
        };
        let stroke = |colour: iced::Color, width: f32| canvas::Stroke {
            style: canvas::Style::Solid(colour),
            width,
            line_cap: canvas::LineCap::Round,
            line_join: canvas::LineJoin::Round,
            ..canvas::Stroke::default()
        };
        let mut shade = |outlines: &[Vec<Vec2>], colour: iced::Color| {
            if outlines.is_empty() {
                return;
            }
            let region = canvas::Path::new(|builder| {
                for outline in outlines {
                    for (index, p) in outline.iter().enumerate() {
                        if index == 0 {
                            builder.move_to(point(p))
                        } else {
                            builder.line_to(point(p))
                        }
                    }
                    builder.close();
                }
            });
            frame.fill(
                &region,
                canvas::Fill {
                    style: canvas::Style::Solid(colour),
                    rule: canvas::fill::Rule::EvenOdd,
                },
            );
        };
        shade(&drawing.region, theme::ACCENT_TINT);
        for piece in drawing.twins.iter().flat_map(|twin| &twin.pieces) {
            // Dotted where the model hides it.
            let segments: &[f32] = if piece.hidden { &[1.0, 5.0] } else { &[] };
            let line_dash = canvas::LineDash { segments, offset: 0 };
            let stroke = canvas::Stroke { line_dash, ..stroke(theme::TEXT_DIM, 1.0) };
            frame.stroke(&path(&piece.points, false), stroke);
        }
        if drawing.line.len() >= 2 {
            frame.stroke(&path(&drawing.line, drawing.closed), stroke(theme::TEXT, 2.0));
        }
        for knot in &drawing.knots {
            frame.fill(&canvas::Path::circle(point(knot), 3.5), theme::ACCENT);
        }
        if let Some(first) = drawing.lit_first {
            frame.stroke(&canvas::Path::circle(point(&first), 8.0), stroke(theme::ACCENT, 2.0));
        }
        vec![frame.into_geometry()]
    }
}

impl Hani {
    /// The time a click is read at. See [`Sketching::clock`].
    fn sketch_now(&mut self) -> Instant {
        if cfg!(test) {
            *self.sketch.clock.get_or_insert_with(Instant::now)
        } else {
            Instant::now()
        }
    }

    /// Whether the tool a sketch for `what` was begun with is in hand.
    fn sketch_fits(&self, what: CutDrag) -> bool {
        match what {
            CutDrag::Carve => self.tool == Tool::Cut,
            CutDrag::Line => self.tool == Tool::Part && !self.rings(),
            CutDrag::Ring => false,
            CutDrag::Mask => self.mask_sketches(),
            CutDrag::Revolve => self.revolve.armed,
            CutDrag::Stroke => self.stroke_sketches(),
        }
    }

    /// Whether a sketch for `what` stays up in Edit when it is finished.
    fn sketch_edit(&self, what: CutDrag) -> bool {
        match what {
            CutDrag::Line => self.sketch.settings.part_edit,
            CutDrag::Carve | CutDrag::Ring => self.sketch.settings.cut_edit,
            CutDrag::Mask => self.sketch.settings.mask_edit,
            CutDrag::Revolve => self.sketch.settings.revolve_edit,
            CutDrag::Stroke => self.sketch.settings.stroke_edit,
        }
    }

    /// The shape a sketch for `what` is drawn as.
    fn sketch_shape(&self, what: CutDrag) -> Shape {
        match what {
            CutDrag::Mask => self.sketch.settings.mask_shape.unwrap_or_default(),
            CutDrag::Revolve => self.sketch.settings.revolve_shape,
            CutDrag::Stroke => self.sketch.stroke_shape.unwrap_or_default(),
            CutDrag::Carve | CutDrag::Line | CutDrag::Ring => self.sketch.settings.cut_shape,
        }
    }

    /// Whether a sketch for `what` takes the other side: the cut's Flip, or
    /// the mask's.
    pub(super) fn sketch_flip(&self, what: CutDrag) -> bool {
        match what {
            CutDrag::Mask => self.sketch.mask_flip,
            CutDrag::Revolve | CutDrag::Stroke => false,
            CutDrag::Carve | CutDrag::Line | CutDrag::Ring => self.sketch.flip,
        }
    }

    /// The left button down for the cut, Part's Line or the mask's shape.
    pub(super) fn sketch_pressed(&mut self, at: Vec2, what: CutDrag) {
        // A sketch up for the other tool is not this one's to go on with.
        if self.sketch.purpose != Some(what) {
            self.sketch.sketcher.drop_it();
        }
        // A new sketch looks at the view afresh.
        if self.sketch.sketcher.picture().is_none() {
            self.sketch.seen.forget();
            // A cable hung before is done and joined, as at the press of a
            // drag: Apply would join it first, and the tube is drawn on the
            // body as it will be then (issue 592).
            if what == CutDrag::Stroke {
                self.finish_placed();
            }
        }
        self.sketch.purpose = Some(what);
        let offered = self.offer(what);
        let kept = self.sketch_shape(what);
        let shape = if offered.shapes.contains(&kept) { kept } else { offered.shapes[0] };
        let edit = self.sketch_edit(what);
        let now = self.sketch_now();
        let beside = self.sketch_open_beside(what);
        self.sketch.sketcher.set_open_beside(beside);
        let event = self.sketch.sketcher.press(at, now, shape, edit, CLICK_SLOP_PX);
        self.sketch_event(event, what, self.begun_now());
    }

    /// Whether Shift holds a Line for `what` to steps of 15 degrees. Not
    /// the mask's: with the mask in hand Shift softens, as it does under the
    /// mask brush, and the mask's meaning wins (issue 388). Nor a brush's
    /// stroke: Shift is Smooth there, and the brush's meaning wins (issue
    /// 390).
    fn sketch_steps(&self, what: CutDrag) -> bool {
        self.shift && !matches!(what, CutDrag::Mask | CutDrag::Stroke)
    }

    /// The pointer moved, a button down or not.
    pub(super) fn sketch_moved(&mut self, at: Vec2) {
        if self.sketch.sketcher.is_up() {
            let steps = self.sketch.purpose.is_some_and(|what| self.sketch_steps(what));
            self.sketch.sketcher.moved(at, steps);
        }
    }

    /// The left button up after a press of the cut or Part's Line. `origin`
    /// is where it went down, for a release no move came before. `begun` is
    /// what the drag recorded at its press, what an Apply of this release
    /// smooths with and the way it goes (`app/shift_smooths.rs`).
    pub(super) fn sketch_released(&mut self, origin: Vec2, what: CutDrag, begun: Begun) {
        let at = self.cursor.unwrap_or(origin);
        let edit = self.sketch_edit(what);
        let closes = self.offer(what).closed;
        let now = self.sketch_now();
        let steps = self.sketch_steps(what);
        let beside = self.sketch_open_beside(what);
        self.sketch.sketcher.set_open_beside(beside);
        let event = self.sketch.sketcher.release(at, now, steps, edit, closes, CLICK_SLOP_PX);
        self.sketch_event(event, what, begun);
    }

    /// Enter: a Polyline or Curve ended open, or the sketch up applied.
    pub(super) fn sketch_entered(&mut self) {
        let Some(what) = self.sketch.purpose else {
            return;
        };
        let edit = self.sketch_edit(what);
        let event = self.sketch.sketcher.enter(edit, CLICK_SLOP_PX);
        self.sketch_event(event, what, self.begun_now());
    }

    /// Backspace: the last point placed taken back, or the knot under the
    /// pointer taken out.
    pub(super) fn sketch_backspaced(&mut self) {
        let Some(what) = self.sketch.purpose else {
            return;
        };
        let event = self.sketch.sketcher.backspace();
        self.sketch_event(event, what, self.begun_now());
    }

    /// Escape with a sketch drawn or up: it goes, and the tool stays in
    /// hand. `false` when there was none, for Escape to go on to the next
    /// thing it puts away.
    pub(super) fn sketch_escaped(&mut self) -> bool {
        // `Event::PutDown`, with nothing drawn, is Escape's next arm's to
        // carry out, in `update`.
        if self.sketch.sketcher.escape() != Event::Dropped {
            return false;
        }
        let what = self.sketch.purpose.take().unwrap_or(CutDrag::Carve);
        self.abandon_a_line_in_hand();
        self.status = Status::told(match what {
            CutDrag::Line => "cancelled the line".to_string(),
            CutDrag::Carve | CutDrag::Ring => "cancelled the cut".to_string(),
            CutDrag::Mask => "cancelled the mask".to_string(),
            CutDrag::Revolve => "cancelled the profile".to_string(),
            CutDrag::Stroke if self.cable_in_hand() => "cancelled the cable".to_string(),
            CutDrag::Stroke => "cancelled the stroke".to_string(),
        });
        true
    }

    /// Whatever is drawn, gone, and nothing done with it; and the drag that
    /// was drawing it, so that no release still to come applies it.
    pub(super) fn drop_the_sketch(&mut self) {
        self.abandon_a_line_in_hand();
        self.sketch.sketcher.drop_it();
        self.sketch.purpose = None;
    }

    /// The shape a sketch for `what` is drawn as was changed: one being
    /// drawn, or up, was drawn as the other and goes.
    fn sketch_reshaped(&mut self, what: CutDrag) {
        if self.sketch.purpose == Some(what) {
            self.drop_the_sketch();
        }
    }

    /// After every message: a sketch whose tool is no longer in hand goes,
    /// its button down or not. And Flip is off once the cut is put down.
    pub(super) fn sketch_follows_the_tool(&mut self) {
        if self.tool != Tool::Cut {
            self.sketch.flip = false;
        }
        if self.tool != Tool::Mask {
            self.sketch.mask_flip = false;
        }
        let Some(what) = self.sketch.purpose else {
            return;
        };
        if !self.sketch.sketcher.is_up() {
            self.sketch.purpose = None;
            return;
        }
        if !self.sketch_fits(what) {
            self.drop_the_sketch();
        }
    }

    /// What came of an event of the sketch. `begun` is whether an Apply
    /// smooths and which way it goes: what the drag recorded at its press
    /// when the Apply is that drag's release, and the keys now when it is a
    /// press of its own (`app/shift_smooths.rs`).
    fn sketch_event(&mut self, event: Event, what: CutDrag, begun: Begun) {
        match event {
            Event::Nothing | Event::Changed | Event::PutDown => {}
            Event::Apply(sketch) => {
                self.sketch.purpose = None;
                // What it would begin is refused while another long work runs,
                // and what was drawn for it stays up in Edit.
                let is_long_work = match what {
                    CutDrag::Carve => !self.control,
                    CutDrag::Revolve | CutDrag::Line => true,
                    CutDrag::Ring | CutDrag::Mask | CutDrag::Stroke => false,
                };
                if is_long_work && self.still_at_long_work() {
                    if self.sketch_edit(what) {
                        self.sketch.sketcher.put_up(sketch);
                        self.sketch.purpose = Some(what);
                    }
                    return;
                }
                if what == CutDrag::Revolve {
                    // A profile refused in Edit stays up, to be mended; the
                    // status line says why it was refused.
                    if !self.revolve_sketch(&sketch)
                        && self.revolve.armed
                        && self.sketch_edit(CutDrag::Revolve)
                    {
                        self.sketch.sketcher.put_up(sketch);
                        self.sketch.purpose = Some(CutDrag::Revolve);
                    }
                } else if what == CutDrag::Stroke && self.tube_wanted(begun) {
                    // A cable laid along the line. See `app/sketch_tube.rs`.
                    if !self.lay_tube_along(&sketch, begun) && self.sketch_edit(what) {
                        self.sketch.sketcher.put_up(sketch);
                        self.sketch.purpose = Some(what);
                    }
                } else if what == CutDrag::Stroke {
                    // The brush laid along the line. See
                    // `app/sketch_stroke.rs`.
                    self.lay_stroke_along(&sketch, begun);
                } else {
                    self.apply_sketch(sketch, what, begun);
                }
            }
            Event::Refused(why) => {
                self.sketch.purpose = None;
                // A click with a Line or Freehand on the Stroke strip is the
                // click it is with the strip at Drawn: another body is
                // chosen with it (issue 415).
                if what == CutDrag::Stroke
                    && let Undrawn::Click(at) = why
                    && self.selected_at(at)
                {
                    return;
                }
                self.status = Status::refused(self.undrawn_says(what, why));
            }
            Event::Dropped => {
                self.sketch.purpose = None;
            }
        }
    }

    /// The status line for a gesture for `what` that drew nothing.
    fn undrawn_says(&self, what: CutDrag, why: Undrawn) -> String {
        let (refused, wanted) = match what {
            CutDrag::Line => ("part cancelled", "draw a line across the body"),
            CutDrag::Carve | CutDrag::Ring if !self.control => {
                ("cut cancelled", "draw a line across the model")
            }
            CutDrag::Carve | CutDrag::Ring | CutDrag::Mask => {
                ("mask cancelled", "draw a line across the model")
            }
            CutDrag::Revolve => ("nothing revolved", refused_tools::BESIDE_THE_AXIS),
            CutDrag::Stroke if self.cable_in_hand() => ("no cable", "draw a longer line"),
            CutDrag::Stroke => ("no stroke", "draw a longer line"),
        };
        match why {
            Undrawn::Click(_) | Undrawn::Short => format!("{refused}: {wanted}"),
            // A stroke or a cable goes along the line, and need enclose
            // nothing: a short Freehand line closes on itself by its length.
            Undrawn::Empty if what == CutDrag::Stroke => format!("{refused}: {wanted}"),
            Undrawn::Empty => format!("{refused}: the shape encloses nothing"),
        }
    }

    /// A control of the bar.
    pub(super) fn sketch_changed(&mut self, message: SketchMessage) {
        let before = self.sketch.settings;
        match message {
            SketchMessage::Shape(shape) => {
                self.sketch.settings.cut_shape = shape;
                if shape != before.cut_shape {
                    self.sketch_reshaped(CutDrag::Carve);
                }
            }
            SketchMessage::Edit(on) => self.sketch.settings.cut_edit = on,
            SketchMessage::Flip(on) => self.sketch.flip = on,
            SketchMessage::Through(on) => self.sketch.settings.cut_through = on,
            SketchMessage::PartEdit(on) => self.sketch.settings.part_edit = on,
            SketchMessage::MaskShape(shape) => {
                self.sketch.settings.mask_shape = shape;
                if shape != before.mask_shape {
                    self.sketch_reshaped(CutDrag::Mask);
                }
            }
            SketchMessage::MaskEdit(on) => self.sketch.settings.mask_edit = on,
            SketchMessage::MaskFlip(on) => self.sketch.mask_flip = on,
            SketchMessage::MaskThrough(on) => self.sketch.settings.mask_through = on,
            SketchMessage::MaskBrushThrough(on) => {
                self.settings.set(&crate::settings::MASK_THROUGH, on);
                self.keep_settings();
            }
            SketchMessage::MaskFeather(voxels) => {
                self.settings.set(&crate::settings::MASK_FEATHER, voxels);
            }
            SketchMessage::MaskFeatherKept => {
                self.keep_settings();
            }
            SketchMessage::RevolveShape(shape) => {
                self.sketch.settings.revolve_shape = shape;
                if shape != before.revolve_shape {
                    self.sketch_reshaped(CutDrag::Revolve);
                }
            }
            SketchMessage::RevolveEdit(on) => self.sketch.settings.revolve_edit = on,
            SketchMessage::StrokeShape(shape) => {
                let was = self.sketch.stroke_shape;
                self.sketch.stroke_shape = shape;
                if shape != was {
                    self.sketch_reshaped(CutDrag::Stroke);
                }
            }
            SketchMessage::StrokeEdit(on) => self.sketch.settings.stroke_edit = on,
            SketchMessage::Apply => {
                if let Some(what) = self.sketch.purpose {
                    let event = self.sketch.sketcher.apply(CLICK_SLOP_PX);
                    self.sketch_event(event, what, self.begun_now());
                }
            }
            SketchMessage::Drop => {
                self.sketch_escaped();
            }
        }
        if self.sketch.settings != before
            && let Err(why) = self.sketch.settings.keep(&self.places)
        {
            self.status = Status::refused(crate::files::not_kept("the sketch's settings", why));
        }
    }

    /// The camera's frame, or nothing for a camera with no direction.
    pub(super) fn view_axes(&self) -> Option<ViewAxes> {
        self.camera.frame()
    }

    /// Where the ray through `pixel` is on the picture plane. See
    /// [`PictureMap`].
    fn picture_of(&self, axes: &ViewAxes, pixel: Vec2) -> Option<Vec2> {
        let (origin, ray) = self.ray_through(pixel);
        axes.picture(origin, ray)
    }

    /// The map from pixels to the picture plane, for the view as it is.
    pub(super) fn picture_map(&self, axes: &ViewAxes) -> Option<PictureMap> {
        let centre = self.viewport_size * 0.5;
        let step = 100.0;
        let at_centre = self.picture_of(axes, centre)?;
        let across = (self.picture_of(axes, centre + Vec2::X * step)? - at_centre) / step;
        let down = (self.picture_of(axes, centre + Vec2::Y * step)? - at_centre) / step;
        Some(PictureMap { centre, at_centre, across, down })
    }

    /// Where the ray through `pixel` meets the plane facing the camera
    /// `depth` in front of the eye.
    pub(super) fn onto_facing_plane(
        &self,
        axes: &ViewAxes,
        pixel: Vec2,
        depth: f32,
    ) -> Option<Vec3> {
        axes.on_facing_plane(self.ray_through(pixel), depth)
    }

    /// What the layer draws now, or nothing.
    pub(super) fn sketch_drawing(&self) -> Option<SketchDrawing> {
        let picture = self.sketch.sketcher.picture()?;
        // Owed again only by a look this drawing leaves unfinished.
        self.sketch.seen.owe(false);
        let line = picture.sketch.line();
        let closed = picture.sketch.closed;
        // Part keeps both sides, and the revolve makes a body of the line,
        // so nothing is shaded for either; the cut and the mask shade what
        // they take.
        let region = match self.sketch.purpose {
            // Nor for a brush's stroke, which lays the brush along the line.
            Some(CutDrag::Line | CutDrag::Revolve | CutDrag::Stroke) => Vec::new(),
            purpose => self.sketch_region(&line, closed, purpose.unwrap_or(CutDrag::Carve)),
        };
        let twins = self.sketch_twins(&line, closed);
        Some(SketchDrawing {
            region,
            line,
            closed,
            knots: if picture.knots {
                picture.sketch.knots.iter().map(|knot| knot.at).collect()
            } else {
                Vec::new()
            },
            lit_first: picture.lit_first,
            twins,
        })
    }

    /// What a line for `what` takes, as outlines filled by the even-odd
    /// rule: a closed line each surface point seen that its cut takes
    /// ([`Hani::closed_shading`]), and nothing while the view moves, for
    /// what was seen is then of another view; an open one its
    /// [`Hani::open_region`], the very region the cut takes, less what the
    /// mask spares of it ([`Hani::open_shading`]).
    fn sketch_region(&self, line: &[Vec2], closed: bool, what: CutDrag) -> Vec<Vec<Vec2>> {
        if line.len() < 2 {
            return Vec::new();
        }
        let flip = self.sketch_flip(what);
        // The carving cut leaves what the mask protects; with Ctrl held it
        // selects the mask, which shades what it will mask.
        let mask_spares = what == CutDrag::Carve && !self.control;
        if !closed {
            self.open_shading(line, flip, mask_spares)
        } else if self.view_moving() {
            Vec::new()
        } else {
            self.closed_shading(line, flip, self.sketch_through(what), mask_spares)
        }
    }

    /// The layer over the viewport, while a sketch is drawn or up.
    pub(super) fn sketch_layer(&self) -> Option<Element<'_, Message>> {
        let drawing = self.sketch_drawing()?;
        Some(canvas(SketchLayer(drawing)).width(Length::Fill).height(Length::Fill).into())
    }

    /// Whether the cut's Through can be pressed. Greyed for a Line, which
    /// always goes through, and with Flip on, for the outside of a closed
    /// shape always goes through: both can be live again with another
    /// shape or Flip off, so the toggle is greyed and not hidden.
    pub(super) fn through_is_live(&self) -> bool {
        self.sketch.settings.cut_shape != Shape::Line && !self.sketch.flip
    }

    /// Whether the shape on the strip of the tool in hand, the mask's or the
    /// cut's, is a Line: why its Through is greyed, where it is.
    pub(super) fn sketches_a_line(&self) -> bool {
        let settings = &self.sketch.settings;
        let shape = match self.tool {
            Tool::Mask => settings.mask_shape,
            _ => Some(settings.cut_shape),
        };
        shape == Some(Shape::Line)
    }

    /// The cut's controls on the bar, Part's Line's, the mask's, or
    /// nothing.
    pub(super) fn sketch_bar(&self) -> Vec<Element<'_, Message>> {
        let switch = |label, on, message, says| bar_toggle(label, on, message, says, None);
        let settings = self.sketch.settings;
        let mut controls: Vec<Element<'_, Message>> = Vec::new();
        let what = match self.tool {
            // The revolve is armed from Transform's Pick tab, and its bar is
            // what that tool shows while it is.
            _ if self.revolve.armed => CutDrag::Revolve,
            Tool::Cut => CutDrag::Carve,
            Tool::Part if !self.rings() => CutDrag::Line,
            Tool::Mask => CutDrag::Mask,
            // The Stroke strip, a brush's or a cable's. See
            // `app/sketch_stroke.rs`.
            Tool::Sculpt if self.stroke_strip_shown() => CutDrag::Stroke,
            _ => return controls,
        };
        if what == CutDrag::Mask {
            controls.extend(self.mask_sketch_bar());
        } else if what == CutDrag::Stroke {
            controls.extend(self.stroke_sketch_bar());
        } else if what == CutDrag::Revolve {
            controls.extend(self.revolve_sketch_bar());
        } else if what == CutDrag::Carve {
            controls.push(
                container(crate::ui::segmented_tips(
                    Shape::ALL.map(|shape| (shape, shape.name(), shape_tip(shape))),
                    settings.cut_shape,
                    |shape| Message::Sketch(SketchMessage::Shape(shape)),
                ))
                .width(Length::Fixed(STRIP_WIDTH))
                .into(),
            );
            controls.push(switch(
                "Edit",
                settings.cut_edit,
                Message::Sketch(SketchMessage::Edit(!settings.cut_edit)),
                "Keep the finished line up to move its points before it cuts",
            ));
            let flip = self.sketch.flip;
            controls.push(switch(
                "Flip",
                flip,
                Message::Sketch(SketchMessage::Flip(!flip)),
                "Take the other side of the line",
            ));
            controls.push(bar_toggle(
                "Through",
                settings.cut_through,
                Message::Sketch(SketchMessage::Through(!settings.cut_through)),
                "A closed shape cuts all the way through, not only to behind what it circles",
                self.greyed_why(!self.through_is_live(), Greyable::Through),
            ));
        } else {
            controls.push(switch(
                "Edit",
                settings.part_edit,
                Message::Sketch(SketchMessage::PartEdit(!settings.part_edit)),
                "Keep the line up to move its ends before the body is parted",
            ));
        }
        if self.sketch.sketcher.editing() && self.sketch.purpose == Some(what) {
            let (apply, apply_tip) = match what {
                CutDrag::Line | CutDrag::Carve | CutDrag::Ring => ("Apply", "Enter"),
                CutDrag::Mask => ("Apply", "Enter; Ctrl or Alt unmasks, Shift softens"),
                CutDrag::Revolve => ("Revolve", "Enter"),
                CutDrag::Stroke if self.placing_a_cable() => ("Apply", "Enter; a body of its own"),
                CutDrag::Stroke if self.cable_in_hand() => {
                    ("Apply", "Enter; Shift smooths instead")
                }
                CutDrag::Stroke => ("Apply", "Enter"),
            };
            controls.push(crate::ui::tip(
                button(text(apply).size(theme::LABEL_SIZE))
                    .padding(theme::PAD_CHOICE)
                    .style(theme::tool_button_active)
                    .on_press(Message::Sketch(SketchMessage::Apply)),
                apply_tip,
            ));
            controls.push(crate::ui::tip(
                crate::ui::button_secondary("Drop", Some(Message::Sketch(SketchMessage::Drop))),
                "Escape",
            ));
        }
        controls
    }
}

/// A toggle of the sketch's bar, with its tip: lit when on, and greyed,
/// saying `greyed` on hover, when given a reason ([`Hani::greyed_why`]).
pub(super) fn bar_toggle<'a>(
    label: &'static str,
    on: bool,
    message: Message,
    says: &'static str,
    greyed: Option<&'static str>,
) -> Element<'a, Message> {
    crate::ui::tip_unless(
        button(text(label).size(theme::LABEL_SIZE))
            .padding(theme::PAD_CHOICE)
            .style(match (on, greyed) {
                (true, Some(_)) => theme::tool_button_lit_greyed,
                (on, _) => theme::tool_toggle(on).0,
            })
            .on_press_maybe(greyed.is_none().then_some(message)),
        says,
        greyed,
    )
}

/// What a shape on the strip is, for its tip.
pub(super) fn shape_tip(shape: Shape) -> &'static str {
    match shape {
        Shape::Line => "A straight line from the press to the release; what is left of it goes",
        Shape::Polyline => {
            "A click for each corner; click the first to close it, double-click or Enter to end it"
        }
        Shape::Curve => {
            "A smooth curve through a click for each point; click the first to close it, \
             double-click or Enter to end it"
        }
        Shape::Freehand => "Drawn as the pointer goes; let go near the start to close it",
    }
}

#[cfg(test)]
mod tests;
