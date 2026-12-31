// SPDX-License-Identifier: AGPL-3.0-only

//! A cable laid along a sketch, and its tube drawn while the sketch is
//! drawn and its knots are dragged (issue 571).
//!
//! With a cable in hand, Laid or Hung, the Stroke strip of
//! `app/sketch_stroke.rs` is live and offers every shape, Freehand too
//! (`sketch::CABLE`). The sketch is the cut's, as for a brush: the same
//! state machine, keys and Edit. Drawn on the strip, a drag lays or hangs
//! the cable as it always did (`app/adding.rs`).
//!
//! What the cable follows, [`Hani::cable_line`]:
//!
//! * **Laid** follows the model under the line: each pixel of it, in steps
//!   of `STEP_PX`, is dropped onto the model along the view as a drag's
//!   pointer is ([`Hani::cable_point`]), and a point is kept each
//!   [`LAID_STEP`] of the radius, as the drag keeps them, and the line's
//!   last. Off the model in the middle of the line nothing is found and the
//!   cable goes straight on to where the line comes back over it, as the
//!   drag's does. An open line's ends that are off the model are kept, in the
//!   air at the depth of the cable where it meets the model
//!   ([`Hani::laid_along`], issue 592).
//! * **Hung**, a Line or a Polyline: each knot is an end, dropped onto the
//!   model, and between each two the cable hangs and sags as a hung drag's
//!   does, by Sag of the distance between them. A knot off the model hangs
//!   nothing, and says so.
//! * **Hung**, a Curve or Freehand: the line itself, through space, at the
//!   depth of what it is drawn over (the median depth of the surface under
//!   it, as a cut's outline is put, `Hani::sketch_anchor`), with no sag: a
//!   curve already says how it bends.
//!
//! A closed sketch is a loop with no ends. Of the cable's own thickness
//! (`self.brush.radius` while it is in hand, `app/tool_own.rs`), lifted
//! by Lift, with the ends and the join of the card: what the drag
//! makes of the same points.
//!
//! **The tube is drawn as the sketch is**: while it is drawn, while it is
//! up in Edit, and while a knot is dragged, from what it would set down at
//! Apply ([`Hani::cable_line`] and [`Hani::preview_cable`]): the surface of
//! the very pieces Apply joins, mirrored as symmetry asks, with the soft
//! join to the body unless it is to be a body of its own (on Transform's
//! Place); and red, without it, with the invert key down. Made
//! again only when what it is made from has changed ([`Sketched`]): the
//! sketch, the view, the settings, the symmetry or the document.
//!
//! Apply sets the cable down as one gesture and one undo entry
//! ([`Hani::lay_cable`]); Escape puts the line away and adds nothing.
//! Shift at Apply smooths along the line, as a Shift drag over a cable
//! does (`app/shift_smooths.rs`): the line is laid as a drag along it
//! would lay it (`Hani::lay_stroke_along`), which smooths and sets
//! nothing down; and no tube is drawn while Shift is held. That is Sculpt's.
//! On Transform's Place the cable is made a body of its own whatever is
//! held, as a drag's is there (issue 592).

use std::collections::HashMap;

use glam::{Mat4, Vec2, Vec3};
use hani_core::solid::{self, End};
use hani_core::{NodeId, Symmetry};

use super::Hani;
use super::adding::{HUNG_RUNS, Insert, LAID_STEP, laid_takes};
use super::part_tool::CutDrag;
use super::shift_smooths::{Begun, Smooths};
use super::sketch_stroke::stroke_pixels;
use super::status::Status;
use crate::sketch::{Shape, Sketch};

/// The centre line of a cable to be set down along a sketch, in the world.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CableLine {
    pub points: Vec<Vec3>,
    /// A loop, from the last point back to the first, with no ends.
    pub closed: bool,
}

/// Why a sketch lays no cable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NoCable {
    /// Less of the line on the model than one run of the cable.
    Short,
    /// A hung cable's knot over nothing.
    KnotOff,
    /// A camera with no direction.
    NoView,
}

impl NoCable {
    /// The status line.
    pub(super) fn said(self) -> &'static str {
        match self {
            NoCable::Short => "no cable: draw a longer line over the model",
            NoCable::KnotOff => "no cable: every point of a hung cable must be on the model",
            NoCable::NoView => "no cable: the view has no direction",
        }
    }
}

/// What where a pixel's cable is depends on, besides the pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Under {
    view: Mat4,
    size: Vec2,
    radius: f32,
    lift: f32,
    body: NodeId,
    field: u64,
}

/// Where the cable is under each pixel of the line last dropped onto the
/// model ([`Hani::cable_point`]). A line grows by its end, or by the spans
/// beside the knot in hand, and the rest of it lies where it lay: of a long
/// line that was the most of a move (issue 586). Holds one line's pixels.
#[derive(Debug, Default)]
pub(super) struct Dropped {
    under: Option<Under>,
    points: HashMap<[u32; 2], Option<Vec3>>,
    /// How many pixels were dropped, ever.
    #[cfg(test)]
    pub(super) asked: usize,
}

/// Everything the tube drawn along a sketch is made from. While none of
/// it has changed the tube stands as it was made.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Sketched {
    sketch: Sketch,
    view: Mat4,
    size: Vec2,
    radius: f32,
    lift: f32,
    sag: f32,
    start: End,
    end: End,
    what: Insert,
    blend: f32,
    separate: bool,
    cuts: bool,
    symmetry: Symmetry,
    body: NodeId,
    revision: u64,
}

impl Hani {
    /// Whether a cable is in hand, laid or hung.
    pub(super) fn cable_in_hand(&self) -> bool {
        self.inserts.what.is_some_and(Insert::is_cable)
    }

    /// Whether an Apply that smooths as `begun` sets a cable down along the
    /// sketch: a cable in hand, and not smoothed over (Shift, or a pen's
    /// button set to smooth: `app/shift_smooths.rs`).
    pub(super) fn tube_wanted(&self, begun: Begun) -> bool {
        self.cable_in_hand() && begun.smooths != Smooths::Over
    }

    /// The path the cable in hand follows along `sketch`. See the module's
    /// heading.
    pub(super) fn cable_line(&self, sketch: &Sketch) -> Result<CableLine, NoCable> {
        let line = sketch.line();
        let closed = sketch.closed && line.len() > 2;
        let radius = self.brush.radius;
        let points = match (self.inserts.what, sketch.shape) {
            (Some(Insert::Hung), Shape::Line | Shape::Polyline) => {
                let knots: Option<Vec<Vec3>> =
                    line.iter().map(|pixel| self.cable_point(*pixel)).collect();
                let knots = knots.ok_or(NoCable::KnotOff)?;
                let mut corners = knots.clone();
                if closed {
                    corners.push(knots[0]);
                }
                let mut points: Vec<Vec3> = Vec::new();
                for span in corners.windows(2) {
                    let hung = solid::hang(span[0], span[1], self.inserts.sag, -Vec3::Y, HUNG_RUNS);
                    let skip = usize::from(!points.is_empty());
                    points.extend(hung.into_iter().skip(skip));
                }
                if closed {
                    // Back where it began: the loop's last step is to it.
                    points.pop();
                }
                points
            }
            (Some(Insert::Hung), Shape::Curve | Shape::Freehand) => {
                let axes = self.view_axes().ok_or(NoCable::NoView)?;
                let depth = self.sketch_anchor(&axes, &line);
                spaced(
                    stroke_pixels(&line, closed)
                        .iter()
                        .filter_map(|pixel| self.onto_facing_plane(&axes, *pixel, depth)),
                    radius,
                    closed,
                )
            }
            _ => spaced(self.laid_along(&line, closed).into_iter(), radius, closed),
        };
        if points.len() < 2 {
            return Err(NoCable::Short);
        }
        let closed = closed && points.len() > 2;
        Ok(CableLine { points, closed })
    }

    /// The points a laid cable goes through along `line`: each pixel of it
    /// on the model, and an open line's ends that are off it. Nothing for a
    /// line that never meets the model.
    fn laid_along(&self, line: &[Vec2], closed: bool) -> Vec<Vec3> {
        let pixels = stroke_pixels(line, closed);
        let on = self.dropped(&pixels);
        let (Some(first), Some(last)) =
            (on.iter().position(Option::is_some), on.iter().rposition(Option::is_some))
        else {
            return Vec::new();
        };
        let mut points: Vec<Vec3> = Vec::new();
        if !closed && let Some(meets) = on[first] {
            points = self.off_the_model(meets, pixels[..first].iter().rev());
            points.reverse();
        }
        points.extend(on[first..=last].iter().flatten());
        if !closed && let Some(leaves) = on[last] {
            points.extend(self.off_the_model(leaves, pixels[last + 1..].iter()));
        }
        points
    }

    /// [`Hani::cable_point`] of each of `pixels`, those of the line before
    /// not worked out again.
    fn dropped(&self, pixels: &[Vec2]) -> Vec<Option<Vec3>> {
        let aspect = self.viewport_size.x / self.viewport_size.y.max(1.0);
        let under = Some(Under {
            view: self.camera.view_projection(aspect),
            size: self.viewport_size,
            radius: self.brush.radius,
            lift: self.inserts.lift,
            body: self.doc.active(),
            field: self.doc.active_volume().field_generation(),
        });
        let mut last = self.inserts.dropped.borrow_mut();
        if last.under != under {
            last.under = under;
            last.points.clear();
        }
        let last = &mut *last;
        let mut points = HashMap::with_capacity(pixels.len());
        let drop = |pixel: &Vec2| {
            let key = [pixel.x.to_bits(), pixel.y.to_bits()];
            *points.entry(key).or_insert_with(|| {
                last.points.get(&key).copied().unwrap_or_else(|| {
                    #[cfg(test)]
                    {
                        last.asked += 1;
                    }
                    self.cable_point(*pixel)
                })
            })
        };
        let on = pixels.iter().map(drop).collect();
        last.points = points;
        on
    }

    /// `pixels`, going away from the model, at the depth of `from`, where
    /// the cable is on it. `from` is lifted off the surface, at an edge
    /// sideways and past the first few of the pixels: they are left out up
    /// to the one nearest it, or the cable would double back.
    fn off_the_model<'a>(&self, from: Vec3, pixels: impl Iterator<Item = &'a Vec2>) -> Vec<Vec3> {
        let Some(axes) = self.view_axes() else {
            return Vec::new();
        };
        let depth = (from - axes.eye).dot(axes.forward);
        let mut points: Vec<Vec3> =
            pixels.filter_map(|pixel| self.onto_facing_plane(&axes, *pixel, depth)).collect();
        let passed = points
            .windows(2)
            .take_while(|pair| pair[1].distance(from) <= pair[0].distance(from))
            .count();
        points.drain(..passed);
        points
    }

    /// What the tube along the sketch up now would be made from: nothing
    /// where Apply would lay no cable (with no cable in hand, with Shift
    /// held, or with the active body not drawn, as [`Hani::lay_tube_along`]
    /// refuses), nor without a sketch for it or the strip shown.
    fn sketched(&self) -> Option<Sketched> {
        if self.sketch.purpose != Some(CutDrag::Stroke) || !self.tube_wanted(self.begun_or_now()) {
            return None;
        }
        if !self.active_is_drawn() {
            return None;
        }
        if !self.stroke_sketches() {
            return None;
        }
        let sketch = self.sketch.sketcher.picture()?.sketch;
        let aspect = self.viewport_size.x / self.viewport_size.y.max(1.0);
        Some(Sketched {
            sketch,
            view: self.camera.view_projection(aspect),
            size: self.viewport_size,
            radius: self.brush.radius,
            lift: self.inserts.lift,
            sag: self.inserts.sag,
            start: self.inserts.start,
            end: self.inserts.end,
            what: self.inserts.what?,
            blend: self.inserts.blend,
            separate: self.inserts.separate,
            cuts: self.preview_cuts(),
            symmetry: self.framed_symmetry(),
            body: self.doc.active(),
            revision: self.history.revision(),
        })
    }

    /// After every message: the tube along the sketch made again if what
    /// it is made from has changed, and gone with the sketch or the cable.
    /// And a shape only a cable is offered (Freehand) back to Drawn once
    /// the cable is put down, with its sketch.
    pub(super) fn tube_follows_the_sketch(&mut self) {
        if let Some(shape) = self.sketch.stroke_shape
            && !self.stroke_offer().shapes.contains(&shape)
        {
            self.sketch.stroke_shape = None;
            if self.sketch.purpose == Some(CutDrag::Stroke) {
                self.drop_the_sketch();
            }
        }
        let wanted = self.sketched();
        if wanted == self.inserts.sketched {
            return;
        }
        let line = wanted.as_ref().map(|now| self.cable_line(&now.sketch));
        self.inserts.sketched = wanted;
        match line {
            Some(Ok(line)) => self.preview_cable(&line.points, line.closed),
            Some(Err(_)) | None => {
                self.inserts.preview.clear();
                self.refresh_overlay();
            }
        }
    }

    /// The tube along the sketch, no longer drawn.
    fn forget_the_tube(&mut self) {
        if self.inserts.sketched.take().is_some() {
            self.inserts.preview.clear();
            self.refresh_overlay();
        }
    }

    /// The cable in hand set down along a finished sketch, added or taken
    /// away as `begun`, the Apply's (`Hani::sketch_event`), says. See the
    /// module's heading.
    ///
    /// Whether the line is done with: not where the cable was refused, past the
    /// memory ceiling as a drag's press is, or a long one for another long work
    /// that runs.
    #[contracts::debug_requires(
        self.cable_in_hand() && self.stroke_sketches(),
        "a line outlived its cable"
    )]
    pub(super) fn lay_tube_along(&mut self, sketch: &Sketch, begun: Begun) -> bool {
        if self.no_room_for_a_stroke() {
            return false;
        }
        self.forget_the_tube();
        if !self.active_is_drawn() {
            let active = self.doc.active();
            let name = self.doc.node(active).map_or("the active body", |node| node.name.as_str());
            self.status = Status::refused(format!("no cable: {name} is not shown"));
            return true;
        }
        match self.cable_line(sketch) {
            Ok(CableLine { points, closed }) => {
                self.lay_cable(&points, closed, self.direction_begun(begun))
            }
            Err(why) => {
                self.status = Status::refused(why.said());
                true
            }
        }
    }
}

/// Of `points` along a path, those a cable of `radius` takes, as a laid
/// drag takes them ([`laid_takes`], a gap of [`LAID_STEP`] of the radius):
/// the first, each after it that the last kept takes, and the path's last
/// (in place of the last kept, when that is nearer it than a quarter of
/// the gap). Closed, the points at the end that the first would not take
/// go, for the loop's last step is back to it.
fn spaced(points: impl Iterator<Item = Vec3>, radius: f32, closed: bool) -> Vec<Vec3> {
    let mut kept: Vec<Vec3> = Vec::new();
    let mut seen = None;
    for point in points {
        seen = Some(point);
        if kept.last().is_none_or(|last| laid_takes(*last, point, radius)) {
            kept.push(point);
        }
    }
    if let (Some(seen), Some(&last)) = (seen, kept.last())
        && seen != last
    {
        if kept.len() > 1 && last.distance(seen) < radius * LAID_STEP * 0.25 {
            kept.pop();
        }
        kept.push(seen);
    }
    while closed && kept.len() > 2 && !laid_takes(kept[0], kept[kept.len() - 1], radius) {
        kept.pop();
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One point each gap along a straight path, the last its end; closed,
    /// none at the end that is nearer the start than a gap.
    #[test]
    fn a_path_is_spaced_a_gap_apart_and_keeps_its_end() {
        // A cable whose gap is 1.
        let radius = 1.0 / LAID_STEP;
        let along = |count: usize| (0..=count).map(|step| Vec3::X * step as f32 * 0.1);
        let open = spaced(along(25), radius, false);
        assert_eq!(open.len(), 4, "{open:?}");
        assert!(open[3].distance(Vec3::X * 2.5) < 1.0e-5, "{open:?}");
        // The end a twentieth of a gap past a kept point takes its place.
        let close = spaced(along(21), radius, false);
        assert_eq!(close.len(), 3, "{close:?}");
        assert!(close[2].distance(Vec3::X * 2.1) < 1.0e-5, "{close:?}");
        let square = [Vec3::ZERO, Vec3::X * 4.0, Vec3::new(4.0, 4.0, 0.0), Vec3::Y * 4.0];
        let walk: Vec<Vec3> = (0..=40)
            .map(|step| {
                let at = step as f32 / 10.0;
                let side = (at as usize).min(3);
                square[side].lerp(square[(side + 1) % 4], at - side as f32)
            })
            .collect();
        // Round a square of side 4 in steps of 0.4: each third step kept,
        // a corner cut short, and none at the end within a gap of the start.
        let looped = spaced(walk.into_iter(), radius, true);
        assert_eq!(looped.len(), 12, "{looped:?}");
        for (at, point) in looped.iter().enumerate() {
            let next = looped[(at + 1) % looped.len()];
            assert!(point.distance(next) >= 1.0 - 1.0e-5, "{looped:?}");
        }
    }
}
