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
//! taken. A profile refused with Edit on stays up, to be mended.
//!
//! # The axis is sticky
//!
//! Within [`AXIS_SNAP_PX`] of the axis on the glass, either side, a knot
//! of the profile and a point of its flattened line are put on the axis
//! before it is spun, and a span between two knots on it is made straight,
//! so a line drawn along the axis by hand, which never lies on it to the
//! pixel, spins into a solid with no hole down its middle
//! ([`stuck_to_the_axis`]); and a Freehand line with
//! either end that near the axis is left open, however near its ends are,
//! for the axis to close, and so is a small ball's outline a little off it
//! (`crate::sketch::OpenBeside`). The core's own
//! snap, half a voxel, is the floor under this one when the view is far
//! out.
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
use hani_core::mesh::MeshedAhead;
use iced::widget::{canvas, column, container, row};
use iced::{Element, Length, Point};

use super::long_work::{Of, Words, made_then_meshed};
use super::part_tool::CutDrag;
use super::refused_tools;
use super::sketching::{STRIP_WIDTH, bar_toggle, shape_tip};
use super::status::Status;
use super::{Drag, DragKind, Hani, Tool};
use crate::app::SketchMessage;
use crate::camera::OrbitCamera;
use crate::message::{Message, PointerButton};
use crate::sketch::{OpenBeside, Shape, Sketch};
use crate::theme;

/// What a body made here is called.
const REVOLVED: &str = "Revolved";

/// How much of a revolve, in thousandths, is the filling of its voxels: the
/// rest is the meshes. By `what_a_stop_takes` (`app/engine_profile.rs`).
const FILLING: u32 = 850;

/// How near the axis on the glass, either side, a point of a profile is
/// put on the axis before it is spun, and an end of a Freehand line keeps
/// it open. See the module's notes. Four pixels, half a millimetre at the
/// first view (0.1245 mm a pixel, arithmetic): the hand-drawn cases of
/// the review of pull request 408 came to three pixels off, and a pixel to
/// spare. A Freehand knot is a point of the path drawn, so the fit adds
/// nothing at a knot; between knots [`stuck_to_the_axis`] straightens.
pub(super) const AXIS_SNAP_PX: f32 = 4.0;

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

/// A sketch with its knots within [`AXIS_SNAP_PX`] of the axis at `axis_x`
/// put on it, and a span with both knots on the axis made straight. A
/// smooth span between two knots on the axis bows off it by the turn at its
/// ends: a half disc drawn down the axis, fitted, bowed 5.3 pixels off it
/// beside its run, measured by the test of it, which the fit allows
/// (`FIT_BOUND_PX`, six pixels from the path drawn).
pub(super) fn stuck_to_the_axis(sketch: &Sketch, axis_x: f32) -> Sketch {
    let mut stuck = sketch.clone();
    for knot in &mut stuck.knots {
        if (knot.at.x - axis_x).abs() <= AXIS_SNAP_PX {
            knot.at.x = axis_x;
        }
    }
    let count = stuck.knots.len();
    let on = |index: usize, knots: &[hani_core::outline::Knot]| knots[index].at.x == axis_x;
    for index in 0..hani_core::outline::segments(count, stuck.closed) {
        let next = (index + 1) % count;
        if on(index, &stuck.knots) && on(next, &stuck.knots) {
            stuck.knots[index].smooth = false;
            stuck.knots[next].smooth = false;
        }
    }
    stuck
}

/// An open profile, in millimetres, without the points on the axis at its
/// ends but the one of each run that is nearest its middle. An open profile
/// is closed to the axis from its ends, and a stretch of it along the axis
/// at an end, as a half disc drawn down the axis and round, would be an
/// edge on the axis, which the open profile's outline counts as surface:
/// a hairline down the middle of the solid.
pub(super) fn off_the_axis_at_the_ends(profile: Vec<Vec2>) -> Vec<Vec2> {
    let off = |p: &Vec2| p.x != 0.0;
    let (Some(first), Some(last)) = (profile.iter().position(off), profile.iter().rposition(off))
    else {
        // All on the axis: one point of it, which makes nothing.
        return profile.into_iter().take(1).collect();
    };
    let from = first.saturating_sub(1);
    let to = (last + 1).min(profile.len() - 1);
    profile[from..=to].to_vec()
}

/// A line on the glass reflected across the upright axis at `axis_x`.
pub(super) fn mirrored(line: &[Vec2], axis_x: f32) -> Vec<Vec2> {
    line.iter().map(|pixel| Vec2::new(2.0 * axis_x - pixel.x, pixel.y)).collect()
}

/// The revolve's controls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RevolveMessage {
    /// Put the axis up for a line to be drawn, or away.
    Armed(bool),
}

impl Hani {
    pub(super) fn revolve_changed(&mut self, message: RevolveMessage) {
        match message {
            RevolveMessage::Armed(armed) => {
                // Whatever sketch is up, the revolve's or another tool's,
                // is not the axis's to go on with; another tool's is named
                // on the status line, for it went without a key pressed.
                let whose = match self.sketch.purpose {
                    Some(CutDrag::Line) => Some("Part's line"),
                    Some(CutDrag::Mask) => Some("the mask's line"),
                    Some(CutDrag::Stroke) => Some("the stroke's line"),
                    Some(CutDrag::Carve | CutDrag::Ring) => Some("the cut's line"),
                    Some(CutDrag::Revolve) | None => None,
                }
                .filter(|_| self.sketch.sketcher.is_up());
                if self.sketch.purpose.is_some() {
                    self.revolve_put_down_sketch();
                }
                // One thing in hand: a part is put down for the axis, as it is
                // for Part, and Place takes it up again (issue 363).
                if armed {
                    self.put_the_part_down_for_a_tool();
                }
                // A measurement being taken would have the press first.
                if armed {
                    self.put_measuring_down();
                }
                self.revolve = RevolveState { armed, with: armed.then_some(self.tool) };
                if armed {
                    self.status = Status::told(match whose {
                        Some(whose) => format!("revolve: {whose} put away; draw beside the axis"),
                        None => format!("revolve: {}", refused_tools::BESIDE_THE_AXIS),
                    });
                }
            }
        }
    }

    /// The sketch up or half drawn goes, and its drag with it, so that no
    /// release still to come spins it.
    fn revolve_put_down_sketch(&mut self) {
        self.drop_the_sketch();
    }

    /// After every message: another tool taken up puts the axis away, a
    /// part among them, which is over a tool and not one
    /// ([`RevolveState::with`]).
    pub(super) fn revolve_follows_the_tool(&mut self) {
        let another = self.revolve.with != Some(self.tool);
        if self.revolve.armed && (another || self.inserting()) {
            self.revolve_changed(RevolveMessage::Armed(false));
            self.status = Status::told("revolve put away");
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
        self.status = Status::told("revolve put away");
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
            kind: DragKind::Cutting(CutDrag::Revolve, self.begun_now()),
            origin: pixel,
            pivot: None,
        });
        true
    }

    /// Where the axis is drawn across the viewport, in pixels.
    pub(super) fn revolve_axis_x(&self) -> Option<f32> {
        self.camera.pixel_of(self.camera.target, self.viewport_size).map(|at| at.x)
    }

    /// A pixel taken onto the plane through the target facing the camera, as
    /// millimetres across and along the axis.
    pub(super) fn on_revolve_plane(camera: &OrbitCamera, size: Vec2, pixel: Vec2) -> Option<Vec2> {
        let (origin, direction) = camera.ray_through_pixel(pixel, size);
        let facing = camera.forward();
        let square = direction.dot(facing);
        if square.abs() < 1e-6 {
            return None;
        }
        let along_ray = (camera.target - origin).dot(facing) / square;
        let offset = origin + direction * along_ray - camera.target;
        Some(Vec2::new(offset.dot(camera.right()), offset.dot(camera.up())))
    }

    /// What keeps a Freehand line open while `what` is drawn: the axis,
    /// for the revolve. See [`AXIS_SNAP_PX`].
    pub(super) fn sketch_open_beside(&self, what: CutDrag) -> Option<OpenBeside> {
        if what != CutDrag::Revolve {
            return None;
        }
        self.revolve_axis_x().map(|x| OpenBeside { x, reach: AXIS_SNAP_PX })
    }

    /// A finished profile spun into a body, about the axis as the camera
    /// has it now. One undo entry, as every body made is. Whether it was
    /// made; the status line says why not.
    pub(super) fn revolve_sketch(&mut self, sketch: &Sketch) -> bool {
        let voxel_size = self.doc.voxel_size();
        let axis_x = self.revolve_axis_x();
        let stuck = axis_x.map(|x| stuck_to_the_axis(sketch, x));
        let profile: Vec<Vec2> = stuck
            .as_ref()
            .unwrap_or(sketch)
            .line()
            .iter()
            .filter_map(|pixel| {
                let on = Self::on_revolve_plane(&self.camera, self.viewport_size, *pixel)?;
                // The axis is sticky: see the module's notes.
                let sticks = axis_x.is_some_and(|x| (pixel.x - x).abs() <= AXIS_SNAP_PX);
                Some(if sticks { Vec2::new(0.0, on.y) } else { on })
            })
            .collect();
        let profile = if sketch.closed { profile } else { off_the_axis_at_the_ends(profile) };
        let profile = hani_core::revolve::thinned(&profile, voxel_size);
        let how = hani_core::revolve::Revolve {
            origin: self.camera.target,
            axis: self.camera.up(),
            profile,
            closed: sketch.closed,
        };
        let spinning = match hani_core::revolve::spinning(voxel_size, &how) {
            Ok(spinning) => spinning,
            Err(why) => {
                self.status =
                    Status::refused(format!("nothing revolved: {}", refused_tools::revolve(why)));
                return false;
            }
        };
        self.revolve = RevolveState::default();
        if self.has_no_room_for(REVOLVED) {
            return true;
        }
        let line = if how.closed { "a closed" } else { "a" };
        let points = how.profile.len();
        let begun_with = (self.doc.active(), self.history.revision());
        let ahead = self.meshing_ahead();
        let words = Words {
            doing: "revolving".to_string(),
            not_done: "nothing revolved".to_string(),
            stopped: "the revolve stopped",
            changed: "the whole model was replaced, turned or scaled",
        };
        self.begin_long_work(words, Of::NewBody, move |progress| {
            let (filling, meshing) = made_then_meshed(ahead, FILLING);
            let mut volume = spinning.spun(progress.stretch(filling))?;
            let drawn = match ahead {
                Some(cavity) => {
                    let telling = progress.stretch(meshing);
                    Some(MeshedAhead::of_unnamed(&mut [&mut volume], cavity, telling)?)
                }
                None => None,
            };
            Some(Box::new(move |app: &mut Hani, took| {
                let note = format!(
                    "revolved {line} line of {points} points into a body ({:.0} ms)",
                    took.as_secs_f64() * 1000.0
                );
                // In hand, unless something else has been taken up since.
                let chosen = begun_with == (app.doc.active(), app.history.revision());
                let name = REVOLVED.to_string();
                if let Some(body) = app.add_made_body(name, volume, note, chosen)
                    && let Some(drawn) = drawn
                {
                    app.publish_meshed(drawn.named(&[body]));
                }
            }))
        });
        true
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
        let settings = self.sketch_settings();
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
                Message::Sketch(SketchMessage::RevolveEdit(!settings.revolve_edit)),
                "Keep the finished line up to move its points before it is spun",
                None,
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
