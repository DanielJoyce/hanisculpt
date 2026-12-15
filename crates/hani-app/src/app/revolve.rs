// SPDX-License-Identifier: AGPL-3.0-only

//! Revolve: a vertical line on the screen through the point the view turns
//! about, a profile sketched beside it, and the solid that profile makes
//! spun round it, added as a body of its own.
//!
//! `hani_core::revolve` has the geometry. Here are the button in A
//! REVOLVED PROFILE (last on Transform's Pick tab since issue 270, piece
//! 3b), the layer that draws the axis and the faint mirror of the profile
//! on its other side (the half of the solid the user is not drawing), the
//! revolve's controls on the bar, and the step from a finished sketch to a
//! body.
//!
//! # The profile is a sketch (issue 389)
//!
//! It is drawn as the cut's line is, by `crate::sketch` and
//! `app/sketching.rs`, with the purpose [`CutDrag::Revolve`]: a Line, a
//! Polyline, a Curve or Freehand, open or closed, and with Edit on it stays
//! up to be moved by its knots before Revolve (or Enter) spins it. An open
//! profile is folded onto one side of the axis and closed to it; a closed
//! one is spun as it is drawn, a ring, and refused if it crosses the axis.
//! The sketch's layer draws the line; nothing is shaded, for nothing is
//! taken.
//!
//! # Where the axis is in the world
//!
//! On the screen it is upright through the view's target. In the world it
//! is the camera's up through the target, and the profile lies in the
//! plane through the target that faces the camera: each pixel is taken onto
//! that plane, and its distance across and along the axis there is the
//! profile, in millimetres. So what is drawn is what is made, at the size it
//! was drawn, and turning the view first chooses which way the axis lies.
//!
//! The sketch is kept in pixels, on the glass. The view can be turned and
//! panned with the other buttons while it is up; the axis follows the
//! target, and the line is taken onto the plane as the camera has it when
//! Revolve is pressed.
//!
//! # When the axis goes
//!
//! A body made, Escape with no sketch up, the button again, another tool
//! taken up, or another workspace: each puts the axis away, and a profile
//! up or half drawn goes with it, unspun, even with its button still down.

use glam::Vec2;
use iced::widget::{canvas, column, container, row};
use iced::{Element, Length, Point};

use super::measure::to_pixels;
use super::part_tool::CutDrag;
use super::sketching::{STRIP_WIDTH, bar_toggle, shape_tip};
use super::{Drag, DragKind, Hani, Tool};
use crate::camera::OrbitCamera;
use crate::message::{Message, PointerButton, RevolveMessage, SketchMessage};
use crate::sketch::{Shape, Sketch};
use crate::theme;

/// What the application remembers of a revolve.
#[derive(Debug, Default, Clone)]
pub(super) struct RevolveState {
    /// The axis is up and the next left drag draws a profile.
    pub armed: bool,
    /// The tool in hand when the axis went up: another taken up puts the
    /// axis away.
    with: Option<Tool>,
}

/// The layer that draws the axis and the mirror of the profile.
struct AxisLayer {
    axis_x: f32,
    /// The profile on the glass, while one is drawn or up.
    line: Vec<Vec2>,
    closed: bool,
}

impl<Message> canvas::Program<Message> for AxisLayer {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let stroke = |colour: iced::Color, width: f32, dashed: bool| canvas::Stroke {
            style: canvas::Style::Solid(colour),
            width,
            line_cap: canvas::LineCap::Round,
            line_dash: if dashed {
                canvas::LineDash { segments: &[8.0, 6.0], offset: 0 }
            } else {
                canvas::LineDash::default()
            },
            ..canvas::Stroke::default()
        };
        let axis = canvas::Path::line(
            Point::new(self.axis_x, 0.0),
            Point::new(self.axis_x, bounds.height),
        );
        frame.stroke(&axis, stroke(theme::ACCENT, 1.5, true));
        let mirror = mirrored(&self.line, self.axis_x);
        if mirror.len() >= 2 {
            let path = canvas::Path::new(|path| {
                for (index, pixel) in mirror.iter().enumerate() {
                    let at = Point::new(pixel.x, pixel.y);
                    if index == 0 { path.move_to(at) } else { path.line_to(at) }
                }
                if self.closed {
                    path.close();
                }
            });
            frame.stroke(&path, stroke(theme::TEXT_DIM, 1.0, false));
        }
        vec![frame.into_geometry()]
    }
}

/// A line on the glass reflected across the upright axis at `axis_x`.
pub(super) fn mirrored(line: &[Vec2], axis_x: f32) -> Vec<Vec2> {
    line.iter().map(|pixel| Vec2::new(2.0 * axis_x - pixel.x, pixel.y)).collect()
}

impl Hani {
    pub(super) fn revolve_changed(&mut self, message: RevolveMessage) {
        match message {
            RevolveMessage::Armed(armed) => {
                // Whatever sketch is up, the revolve's or another tool's,
                // is not the axis's to go on with.
                if self.sketch.purpose.is_some() {
                    self.revolve_put_down_sketch();
                }
                self.revolve = RevolveState { armed, with: armed.then_some(self.tool) };
                if armed {
                    self.status = "revolve: draw a line beside the axis".to_string();
                }
            }
        }
    }

    /// The sketch up or half drawn goes, and its drag with it, so that no
    /// release still to come spins it.
    fn revolve_put_down_sketch(&mut self) {
        if self.drag.is_some_and(|drag| matches!(drag.kind, DragKind::Cutting(_))) {
            self.drag = None;
        }
        self.drop_the_sketch();
    }

    /// After every message: another tool taken up puts the axis away. See
    /// [`RevolveState::with`].
    pub(super) fn revolve_follows_the_tool(&mut self) {
        if self.revolve.armed && self.revolve.with != Some(self.tool) {
            self.revolve_changed(RevolveMessage::Armed(false));
            self.status = "revolve put away".to_string();
        }
    }

    /// Escape: the profile up goes first, and the axis stays; with none,
    /// the axis goes. Whether either was up.
    pub(super) fn revolve_escaped(&mut self) -> bool {
        if !self.revolve.armed {
            return false;
        }
        if self.sketch.purpose == Some(CutDrag::Revolve) && self.sketch_escaped() {
            return true;
        }
        self.revolve_changed(RevolveMessage::Armed(false));
        self.status = "revolve put away".to_string();
        true
    }

    /// A press on the viewport: whether the revolve took it. A left press
    /// off the navigation cube begins, or goes on with, the profile.
    pub(super) fn revolve_pressed(&mut self, button: PointerButton, pixel: Vec2) -> bool {
        if !self.revolve.armed || button != PointerButton::Left {
            return false;
        }
        if crate::navcube::pick(&self.camera, self.viewport_size, pixel).is_some() {
            return false;
        }
        self.sketch_pressed(pixel, CutDrag::Revolve);
        self.drag = Some(Drag {
            button,
            kind: DragKind::Cutting(CutDrag::Revolve),
            origin: pixel,
            pivot: None,
        });
        true
    }

    /// Where the axis is drawn across the viewport, in pixels.
    pub(super) fn revolve_axis_x(&self) -> Option<f32> {
        to_pixels(&self.camera, self.camera.target, self.viewport_size).map(|at| at.x)
    }

    /// A pixel taken onto the plane through the target facing the camera, as
    /// millimetres across and along the axis.
    pub(super) fn on_revolve_plane(camera: &OrbitCamera, size: Vec2, pixel: Vec2) -> Option<Vec2> {
        let ndc = OrbitCamera::ndc_from_pixels(pixel, size);
        let (origin, direction) = camera.ray(ndc, size.x / size.y.max(1.0));
        let facing = (camera.target - camera.eye()).try_normalize()?;
        let square = direction.dot(facing);
        if square.abs() < 1e-6 {
            return None;
        }
        let along_ray = (camera.target - origin).dot(facing) / square;
        let offset = origin + direction * along_ray - camera.target;
        Some(Vec2::new(offset.dot(camera.right()), offset.dot(camera.up())))
    }

    /// A finished profile spun into a body, about the axis as the camera
    /// has it now. One undo entry, as every body made is.
    pub(super) fn revolve_sketch(&mut self, sketch: &Sketch) {
        let started = web_time::Instant::now();
        let voxel_size = self.doc.voxel_size();
        let profile: Vec<Vec2> = sketch
            .line()
            .iter()
            .filter_map(|pixel| Self::on_revolve_plane(&self.camera, self.viewport_size, *pixel))
            .collect();
        let profile = hani_core::revolve::thinned(&profile, voxel_size);
        let how = hani_core::revolve::Revolve {
            origin: self.camera.target,
            axis: self.camera.up(),
            profile,
            closed: sketch.closed,
        };
        match hani_core::revolve::revolve(voxel_size, &how) {
            Ok(volume) => {
                let note = format!(
                    "revolved {} line of {} points into a body ({:.0} ms)",
                    if how.closed { "a closed" } else { "a" },
                    how.profile.len(),
                    started.elapsed().as_secs_f64() * 1000.0
                );
                self.revolve = RevolveState::default();
                self.add_made_body(None, "Revolved".to_string(), volume, note);
            }
            Err(why) => self.status = format!("nothing revolved: {why}"),
        }
    }

    /// The layer over the viewport with the axis, while the tool is out.
    pub(super) fn revolve_layer(&self) -> Option<Element<'_, Message>> {
        if !self.revolve.armed {
            return None;
        }
        let axis_x = self.revolve_axis_x()?;
        let (line, closed) = self
            .revolve_profile_drawn()
            .map(|sketch| (sketch.line(), sketch.closed))
            .unwrap_or_default();
        Some(
            canvas(AxisLayer { axis_x, line, closed })
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        )
    }

    /// The profile drawn or up now, as the sketch's layer draws it.
    pub(super) fn revolve_profile_drawn(&self) -> Option<Sketch> {
        if self.sketch.purpose != Some(CutDrag::Revolve) {
            return None;
        }
        self.sketch.sketcher.picture().map(|picture| picture.sketch)
    }

    /// The revolve's controls on the bar: its shape and Edit. Revolve and
    /// Drop come after them, from `sketch_bar`, while a profile is up.
    pub(super) fn revolve_sketch_bar(&self) -> Vec<Element<'_, Message>> {
        let settings = self.sketch.settings;
        vec![
            container(crate::ui::segmented_tips(
                Shape::ALL.map(|shape| (shape, shape.name(), revolve_shape_tip(shape))),
                settings.revolve_shape,
                |shape| Message::Sketch(SketchMessage::RevolveShape(shape)),
            ))
            .width(Length::Fixed(STRIP_WIDTH))
            .into(),
            bar_toggle(
                "Edit",
                settings.revolve_edit,
                true,
                Message::Sketch(SketchMessage::RevolveEdit(!settings.revolve_edit)),
                "Keep the finished line up to move its points before it is spun",
            ),
        ]
    }

    /// A REVOLVED PROFILE, the group last on Transform's Pick tab.
    pub(super) fn revolve_panel(&self) -> Element<'_, Message> {
        let armed = self.revolve.armed;
        column![row![crate::ui::tip(
            crate::ui::toggle(
                "Draw a profile",
                armed,
                Message::Revolve(RevolveMessage::Armed(!armed))
            ),
            "A line beside the axis, spun round it into a new body",
        )]]
        .spacing(theme::S2)
        .into()
    }
}

/// What a shape on the revolve's strip says it does.
fn revolve_shape_tip(shape: Shape) -> &'static str {
    match shape {
        Shape::Line => "A straight line from the press to the release, spun round the axis",
        other => shape_tip(other),
    }
}

/// The world axis a revolve would use with this camera: for tests.
#[cfg(test)]
pub(super) fn axis_of(camera: &OrbitCamera) -> (glam::Vec3, glam::Vec3) {
    (camera.target, camera.up())
}

#[cfg(test)]
mod tests;
