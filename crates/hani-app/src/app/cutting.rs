// SPDX-License-Identifier: AGPL-3.0-only

//! The cut: the cutter a sketch makes, and what the cut did. Moved out of
//! `app.rs` (issue 189); built from the sketch since issue 387 (stage K2 of
//! `docs/SKETCH.md`), where it was built from a drag read for its shape.
//!
//! # Three cutters
//!
//! * **A Line** is one plane through the eye and the two rays through its
//!   ends: what goes is to the left of the line as drawn, so a drag from
//!   left to right takes the top half. Flip takes the other.
//! * **An open Polyline, Curve or Freehand line** is a [`Sweep`] from the
//!   eye: the line with the straight line through its two ends carried on
//!   past each, closed far outside everything drawn round the half on its
//!   left (with Flip, its right). Seen
//!   from the eye it is the line as drawn, at every depth, so nothing the
//!   line crosses on the screen is left standing behind it.
//! * **A closed sketch** is a [`Sweep`] along the view direction, the same
//!   width front and back, placed at the depth of what the outline lies
//!   on. Unless Through is on it stops a band behind what it encloses
//!   ([`Hani::depth_cap`]). Flip takes the outside, which always goes
//!   through.
//!
//! [`Sweep`]: hani_core::Sweep

use super::long_work::{Of, Words, made_then_meshed};
use super::*;
use crate::app::part_tool::CutDrag;
use crate::app::sketching::ViewAxes;
use crate::sketch::{Shape, Sketch};
use hani_core::{Cutter, Frame, Projection, Side, Sweep};

/// How far an open line is carried, in multiples of the scene's extent on
/// the picture plane (see [`Hani::scene_extent`]).
///
/// The region must take in every point of every drawn body on its side and
/// none on the other. The scene lies within the extent `E` of the picture's
/// middle, and the line was drawn in the view, which lies within it too, so
/// with the straight line through its ends carried `4E` past each and the
/// closing `4E` to the side, the closing of the region is at least `2E`
/// clear of anything that could be cut (arithmetic). Four and not a
/// thousand because the region is kept
/// in single precision, and a sweep whose points run from a fraction of a
/// unit to millions of units builds its facets from rays that differ in the
/// seventh digit.
const OPEN_REACH: f32 = 4.0;

/// The most outline points read for the anchor, or moved inward as probes
/// for the cap. A Freehand outline has hundreds; every one of them is a ray
/// through every drawn body.
const MOST_OUTLINE_PROBES: usize = 64;

/// Rows and columns of the grid of probes over a closed outline's box, of
/// which those inside are cast.
const CAP_GRID: usize = 8;

/// The least a closed outline may enclose, in square voxels at its depth,
/// before it is refused. A region thinner than the lattice falls on voxel
/// centres in some places and between them in others, so it would take
/// material here and not there for reasons no one can see, and report
/// success.
const LEAST_AREA_VOXELS: f32 = 4.0;

/// How deep a cut went, or a mask, for its status line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Depth {
    /// No cap: through everything behind.
    Through,
    /// Stopped behind what it enclosed, this many millimetres from the
    /// front of it.
    Deep(f32),
    /// No cap, and why.
    Note(&'static str),
}

impl Depth {
    /// The end of a status line that says how deep.
    pub(super) fn words(self) -> String {
        match self {
            Depth::Through => ", all the way through".to_string(),
            Depth::Deep(deep) => format!(", {deep:.0} mm deep"),
            Depth::Note(note) => format!(", {note}"),
        }
    }
}

/// Why a sketch made no cutter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Refusal {
    /// It encloses less than the lattice can hold.
    Small,
    /// The view or the line has no direction to build from.
    Shapeless,
}

/// Bricks a cut may walk looking for loose pieces before it gives up.
///
/// **Sized from a time budget rather than from a memory one.**
/// `Document::split_plan` measures 13 to 17 microseconds per brick, 423
/// bricks in 7.2 ms, 7,665 in 103 ms, close to linear, so a brick ceiling IS
/// a time ceiling once the slope is known. At 14 us a brick, 1,200 bricks is
/// about one 16 ms frame, which is the right order for something appended to a
/// status line.
///
/// The number this replaced was 24,000, chosen to sound like "a large model".
/// At the measured slope that is roughly 320 milliseconds, twenty frames --
/// spent deciding whether to add five words to a sentence, on top of a cut that
/// costs five.
const MOST_BRICKS_TO_WALK: usize = 1_200;

/// How much of a cut, in thousandths, is the cutting: the rest is the meshes.
/// By `what_a_stop_takes` (`app/engine_profile.rs`).
const CUTTING: u32 = 800;

/// What the status line says of a cut beside its count: what it took of the
/// body, the mirror it was made through, and how deep.
struct CutSaid {
    region: String,
    mirrored: String,
    depth: String,
}

/// Where a closed cut stops, or why it does not.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Capped {
    /// At `depth` from the eye, `thickness` behind the front of what it
    /// encloses.
    At { depth: f32, thickness: f32 },
    /// Not at all: there is no room behind to stop in.
    Spared(&'static str),
    /// Not at all: nothing is under the outline.
    Missed,
}

/// How far along `ray` from `origin` it first enters any of `volumes`,
/// within `reach`, in lengths of `ray`: [`Hani::first_surface`], for work
/// spread over the cores, which borrows the bodies and not the application.
pub(super) fn first_surface_of(
    volumes: &[&hani_core::Volume],
    origin: Vec3,
    ray: Vec3,
    reach: f32,
) -> Option<f32> {
    nearest_surface_of(volumes, origin, ray, reach).map(|(enter, _)| enter)
}

/// [`first_surface_of`], and which of `volumes` it entered there.
///
/// Each ray stops at its first crossing ([`hani_core::first_crossing`]):
/// what lies past the front of a body is nothing a caller here asks for, and
/// the walk on through it was most of what a ray cost.
pub(super) fn nearest_surface_of(
    volumes: &[&hani_core::Volume],
    origin: Vec3,
    ray: Vec3,
    reach: f32,
) -> Option<(f32, usize)> {
    volumes
        .iter()
        .enumerate()
        .filter_map(|(which, volume)| {
            hani_core::first_crossing(volume, origin, ray, reach).map(|enter| (enter, which))
        })
        .min_by(|one, other| one.0.total_cmp(&other.0))
}

/// The box of some points.
fn bounds(points: &[Vec2]) -> (Vec2, Vec2) {
    points
        .iter()
        .fold((Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)), |(low, high), p| {
            (low.min(*p), high.max(*p))
        })
}

impl Hani {
    /// The plane of a Line from `from` to `to`, holding the sight lines
    /// through both: the side that goes is to the left of the line as
    /// drawn, or with `flip` to its right. In perspective it is built from
    /// the eye and not from the near plane, where the rays start: the near
    /// point lies on the first ray and the normal is square to both, so for
    /// one plane the two agree exactly; the eye says so without that
    /// coincidence. Orthographic, it is the plane along the view through the
    /// two (`ViewFrame::plane_through`).
    ///
    /// Which side goes is what `a_left_to_right_drag_removes_a_consistent_side`
    /// observes, not what the cross product was reasoned to give.
    pub(super) fn line_plane(
        &self,
        from: Vec2,
        to: Vec2,
        flip: bool,
    ) -> Option<hani_core::ClipPlane> {
        let axes = self.view_axes()?;
        let (point, normal) = axes.plane_through(self.ray_through(from), self.ray_through(to));
        let mut plane = hani_core::ClipPlane::new(point, normal)?;
        if flip {
            plane.normal = -plane.normal;
        }
        Some(plane)
    }

    /// How far from the middle of the picture plane the view and every
    /// drawn body reach, in its units: the larger of the view's corners and
    /// the corners of each drawn body's box, each where it is on the
    /// picture. In perspective a corner nearer the eye than the near plane
    /// is taken at the near plane.
    fn scene_extent(&self, axes: &ViewAxes, map: &crate::app::sketching::PictureMap) -> f32 {
        let size = self.viewport_size;
        let mut extent = [Vec2::ZERO, Vec2::new(size.x, 0.0), Vec2::new(0.0, size.y), size]
            .iter()
            .map(|corner| map.map(*corner).abs().max_element())
            .fold(0.0, f32::max);
        let near = self.camera.near().max(1.0e-3);
        for body in self.drawn_bodies() {
            let Some((low, high)) = self.doc.volume(body).and_then(|volume| volume.world_bounds())
            else {
                continue;
            };
            for index in 0..8 {
                let corner = Vec3::new(
                    if index & 1 == 0 { low.x } else { high.x },
                    if index & 2 == 0 { low.y } else { high.y },
                    if index & 4 == 0 { low.z } else { high.z },
                );
                extent = extent.max(axes.picture_of_point(corner, near).abs().max_element());
            }
        }
        extent
    }

    /// The region of an open line, in pixels: everything on the left of the
    /// straight line from its first point to its last, or with `flip` its
    /// right, with what was drawn between them (`sketch::through_ends`). The
    /// one region both the layer shades and the cut takes, carried one
    /// reach: [`OPEN_REACH`] times the scene's extent, and never less than
    /// `sketch::least_reach`, past which the region in the view does not
    /// change; never past `ViewFrame::farthest_picture`. Nothing for a line whose
    /// ends are one point, or a view with no direction.
    pub(super) fn open_region(&self, line: &[Vec2], flip: bool) -> Option<Vec<Vec2>> {
        let axes = self.view_axes()?;
        let map = self.picture_map(&axes)?;
        let scale = map.scale();
        let reach = (OPEN_REACH * self.scene_extent(&axes, &map) / scale)
            .max(crate::sketch::least_reach(line, self.viewport_size))
            .min(axes.farthest_picture() / scale);
        crate::sketch::through_ends(line, reach, flip)
    }

    /// The cutter of an open line: its [`Hani::open_region`], carried into
    /// the scene along the sight lines, from the eye in perspective and along
    /// the view orthographic.
    fn open_cutter(&self, line: &[Vec2], flip: bool) -> Option<Cutter> {
        let axes = self.view_axes()?;
        let map = self.picture_map(&axes)?;
        let region = self.open_region(line, flip)?;
        // The map is affine, and the image of a region under an affine map is
        // the region; the even-odd rule does not care that it turns the
        // outline's winding over.
        let outline: Vec<Vec2> = region.iter().map(|pixel| map.map(*pixel)).collect();
        let frame = Frame::new(axes.eye, [axes.right, axes.up, axes.forward])?;
        Sweep::new(&outline, frame, axes.projection(), Side::Inside, None).map(Cutter::Sweep)
    }

    /// The depth from the eye of what a closed outline lies on: the median
    /// of the first surface under its points, over at most
    /// [`MOST_OUTLINE_PROBES`] of them, or the depth of the camera's target
    /// where none is under any.
    pub(super) fn sketch_anchor(&self, axes: &ViewAxes, line: &[Vec2]) -> f32 {
        let bodies = self.drawn_bodies();
        let reach = self.camera.reach();
        let stride = line.len().div_ceil(MOST_OUTLINE_PROBES).max(1);
        let mut depths: Vec<f32> = line
            .iter()
            .step_by(stride)
            .filter_map(|pixel| {
                let (origin, ray) = self.ray_through(*pixel);
                let scale = ray.dot(axes.forward);
                if scale <= 0.0 {
                    return None;
                }
                let base = (origin - axes.eye).dot(axes.forward);
                self.first_surface(&bodies, origin, ray, reach).map(|enter| base + enter * scale)
            })
            .collect();
        if depths.is_empty() {
            return (self.camera.target - axes.eye).dot(axes.forward);
        }
        depths.sort_by(f32::total_cmp);
        depths[depths.len() / 2]
    }

    /// How far along `ray` from `origin` it first enters any of `bodies`,
    /// within `reach`, in lengths of `ray`.
    pub(super) fn first_surface(
        &self,
        bodies: &[NodeId],
        origin: Vec3,
        ray: Vec3,
        reach: f32,
    ) -> Option<f32> {
        let volumes: Vec<&hani_core::Volume> =
            bodies.iter().filter_map(|body| self.doc.volume(*body)).collect();
        first_surface_of(&volumes, origin, ray, reach)
    }

    /// The cutter of a closed outline, and how deep it goes: the one rule
    /// of what a closed sketch takes, which the cut and the mask apply and
    /// the layer asks of each surface point it shades
    /// (`app/sketch_shade.rs`).
    pub(super) fn closed_cutter(
        &self,
        line: &[Vec2],
        flip: bool,
        through: bool,
    ) -> Result<(Sweep, Depth), Refusal> {
        let axes = self.view_axes().ok_or(Refusal::Shapeless)?;
        let anchor = self.sketch_anchor(&axes, line);
        let origin = axes.eye + axes.forward * anchor;
        let outline: Vec<Vec2> = line
            .iter()
            .map(|pixel| {
                let at = self.onto_facing_plane(&axes, *pixel, anchor)?;
                let from = at - origin;
                Some(Vec2::new(from.dot(axes.right), from.dot(axes.up)))
            })
            .collect::<Option<_>>()
            .ok_or(Refusal::Shapeless)?;
        let voxel = self.doc.voxel_size();
        if voxel > 0.0 {
            let (low, high) = bounds(&outline);
            // A quarter of a voxel a row, or fewer rows on an outline so
            // large that four rows a voxel would be thousands.
            let step = (voxel / 4.0).max((high.y - low.y) / 1024.0);
            if hani_core::outline::even_odd_area(&outline, step) < LEAST_AREA_VOXELS * voxel * voxel
            {
                return Err(Refusal::Small);
            }
        }
        let frame =
            Frame::new(origin, [axes.right, axes.up, axes.forward]).ok_or(Refusal::Shapeless)?;
        let (side, cap, depth) = if flip {
            (Side::Outside, None, Depth::Through)
        } else if through {
            (Side::Inside, None, Depth::Through)
        } else {
            match self.depth_cap(&axes, &outline) {
                Capped::At { depth, thickness } => {
                    (Side::Inside, Some(depth - anchor), Depth::Deep(thickness))
                }
                Capped::Spared(note) => (Side::Inside, None, Depth::Note(note)),
                Capped::Missed => (Side::Inside, None, Depth::Through),
            }
        };
        let sweep =
            Sweep::new(&outline, frame, Projection::Swept, side, cap).ok_or(Refusal::Shapeless)?;
        Ok((sweep, depth))
    }

    /// Where a closed cut stops: its depth from the eye, so that it stops
    /// behind what it is cutting off instead of carrying on through the
    /// model.
    ///
    /// **This is the request, in one function.** "Something that makes it
    /// easier to cut off things that are sticking out of the main body" is
    /// unanswerable with an unbounded cutter: circling a spur on the near side
    /// of a scan also takes whatever is behind it, and the only defence is a
    /// hand-painted mask on the far side.
    ///
    /// The probes are rays along the view direction, as the cutter is: a grid
    /// over the outline's box, kept where it is inside, and the outline's
    /// points moved half a voxel inward, so that a long thin loop is probed
    /// along its length and not only where a grid cell falls. Each starts on
    /// the plane sight lines start at, the eye's in perspective and the near
    /// plane orthographic, so that all of the model in front of the outline
    /// is on it; a distance along it, with that plane's depth, is a depth
    /// from the eye.
    ///
    /// # Why the cap is clamped against the NEXT surface
    ///
    /// Placing it one band past the deepest exit is the obvious rule and it is
    /// wrong. At a 0.25 mm voxel a band is 0.75 mm, so a wall half a millimetre
    /// behind a spur is thinned from the front by a quarter of a millimetre
    /// with a sharp step, and `is_printable` returns true for the result,
    /// because it counts holes and winding and has no thickness term at all.
    /// So the cap is pulled back to stay a full band clear of whatever is
    /// behind, and where there is not room for both it declines and says so. A
    /// tool that quietly thins the wall behind is worse than one that admits it
    /// cannot help.
    fn depth_cap(&self, axes: &ViewAxes, outline: &[Vec2]) -> Capped {
        let voxel = self.doc.voxel_size();
        let (low, high) = bounds(outline);
        let mut probes = Vec::new();
        for row in 0..CAP_GRID {
            for column in 0..CAP_GRID {
                let at = low
                    + (high - low)
                        * Vec2::new(
                            (column as f32 + 0.5) / CAP_GRID as f32,
                            (row as f32 + 0.5) / CAP_GRID as f32,
                        );
                if hani_core::outline::contains(outline, at) {
                    probes.push(at);
                }
            }
        }
        let count = outline.len();
        let stride = count.div_ceil(MOST_OUTLINE_PROBES).max(1);
        for index in (0..count).step_by(stride) {
            let (previous, next) =
                (outline[(index + count - 1) % count], outline[(index + 1) % count]);
            let Some(along) = (next - previous).try_normalize() else {
                continue;
            };
            let across = along.perp() * (voxel * 0.5);
            if let Some(inward) = [outline[index] + across, outline[index] - across]
                .into_iter()
                .find(|at| hani_core::outline::contains(outline, *at))
            {
                probes.push(inward);
            }
        }

        let bodies = self.drawn_bodies();
        let reach = self.camera.reach();
        let mut deepest_exit = f32::NEG_INFINITY;
        let mut shallowest_enter = f32::INFINITY;
        let mut nearest_behind = f32::INFINITY;
        for probe in probes {
            let origin = axes.on_front(probe);
            for body in &bodies {
                let Some(volume) = self.doc.volume(*body) else {
                    continue;
                };
                let spans = hani_core::first_solid_spans(volume, origin, axes.forward, reach);
                if let Some(span) = spans.first {
                    deepest_exit = deepest_exit.max(axes.front + span.exit);
                    shallowest_enter = shallowest_enter.min(axes.front + span.enter);
                }
                if let Some(next) = spans.next_enter {
                    nearest_behind = nearest_behind.min(axes.front + next);
                }
            }
        }
        if deepest_exit == f32::NEG_INFINITY {
            // Every probe missed: there is no depth here to stop behind.
            return Capped::Missed;
        }
        let margin = hani_core::NARROW_BAND * voxel;
        let want = deepest_exit + margin;
        let depth = if nearest_behind.is_finite() {
            if nearest_behind - deepest_exit < 2.0 * margin {
                return Capped::Spared("nothing behind it to spare, the cut went through");
            }
            want.min(nearest_behind - margin)
        } else {
            want
        };
        Capped::At { depth, thickness: depth - shallowest_enter }
    }

    /// How many loose pieces the cut left behind, as a phrase to append to the
    /// status, or nothing.
    ///
    /// **A cut that severs a body leaves two shells inside one `Volume` with
    /// nothing anywhere saying so.** The user gets a model that looks right,
    /// exports as one object, and arrives at the slicer in two pieces -- which
    /// is precisely the failure the research identified in the tools this one
    /// is meant to beat.
    ///
    /// `Document::split_plan` is read-only, parallel and already tested, so
    /// this is a report and not a second connectivity walk. It is specifically
    /// NOT a brick-level walk: `split.rs` measures one finding a single
    /// component on the reference dragon where the voxel walk finds 29, 47, 85
    /// and 182 at four voxel sizes, and fusing parts of a real four-part model.
    ///
    /// # It is expensive, so it is bounded three ways
    ///
    /// `split_plan` is a per-voxel union-find and costs roughly 13 to 17
    /// microseconds per brick -- more, on the bench fixture, than the entire
    /// cut that preceded it. Left unbounded this one status-line suffix is the
    /// most expensive thing on the commit path by a wide margin. So:
    ///
    /// 1. **Only bodies the cut actually changed.** They come from the outcome
    ///    rather than from asking each body whether anything is dirty, which
    ///    would be reading an answer off a set that merely has not been drained
    ///    yet. Walking a body the cutter never reached costs full price and can
    ///    only ever find what was already there before the gesture.
    /// 2. **One budget across all of them**, not one each: eight small bodies
    ///    are eight walks, and a per-body gate lets them through.
    /// 3. **A budget sized in bricks from a time target.** See
    ///    [`MOST_BRICKS_TO_WALK`].
    ///
    /// Going over budget stops and reports what was found so far rather than
    /// reporting nothing: pieces already counted are true, and throwing them
    /// away because a later body was large would hide a real severance behind
    /// an unrelated body's size.
    fn loose_pieces_note(&self, changed: &[NodeId]) -> String {
        let mut pieces = 0usize;
        let mut walked = 0usize;
        for body in changed {
            let Some(volume) = self.doc.volume(*body) else {
                continue;
            };
            // `brick_count` and not `brick_coords().count()`: the second walks
            // the map to answer a question the map already knows.
            walked += volume.brick_count();
            if walked > MOST_BRICKS_TO_WALK {
                break;
            }
            let Some(plan) = self.doc.split_plan(*body) else {
                continue;
            };
            // One part is the body itself and is not news.
            pieces += plan.parts.len().saturating_sub(1);
        }
        match pieces {
            0 => String::new(),
            1 => ", 1 loose piece".to_string(),
            many => format!(", {many} loose pieces"),
        }
    }

    /// The DRAWN bodies, by node id -- the same set the cut acts on.
    pub(super) fn drawn_bodies(&self) -> Vec<NodeId> {
        let visible = self.drawn_nodes();
        self.doc
            .nodes()
            .iter()
            .enumerate()
            .filter(|(index, _)| visible.get(*index).copied().unwrap_or(false))
            .map(|(_, node)| node.id)
            .collect()
    }

    /// Whether a closed sketch for `what` goes all the way through: the
    /// mask's Through for the mask's shape, the cut's for the rest.
    pub(super) fn sketch_through(&self, what: CutDrag) -> bool {
        if what == CutDrag::Mask {
            self.sketch.settings.mask_through
        } else {
            self.sketch.settings.cut_through
        }
    }

    /// A sketch applied: the cut, the mask under Ctrl, Part's parting, or
    /// the mask's own shape (`app/sketch_mask.rs`).
    ///
    /// **It cuts every body the user can SEE**, which is [`Document::clip`]'s
    /// whole job: solo narrows the set, a hidden body the line passes over is
    /// left bit-identical, and the whole gesture is one undo entry.
    ///
    /// **And it answers to the mask**, on the same principle: a cut acts on what
    /// is drawn, and a masked region is drawn as protected. A cut a mask blocked
    /// entirely produces the same zero as a cut that missed, so the zero case
    /// below tells the two apart and names the body.
    ///
    /// `what` is what the press began, Part's Line, the cut or the mask,
    /// carried in the drag (`part_tool::CutDrag`) and not read from the tool
    /// now. `begun` is whether the mask's shape softens (`mask_sketch_op`).
    pub(super) fn apply_sketch(
        &mut self,
        sketch: Sketch,
        what: CutDrag,
        begun: crate::app::shift_smooths::Begun,
    ) {
        let line = sketch.line();
        let parts = what == CutDrag::Line;
        let verb = if parts {
            "part"
        } else if what == CutDrag::Mask || self.control {
            "mask"
        } else {
            "cut"
        };
        let (Some(&first), Some(&last)) = (line.first(), line.last()) else {
            self.status = format!("{verb} cancelled: draw a line across the model");
            self.refresh_overlay();
            return;
        };
        if !sketch.spans(CLICK_SLOP_PX) {
            // A click is not a cut. Without this, taking the tool up and
            // clicking once would take an arbitrary half of the model away.
            self.status = format!("{verb} cancelled: draw a line across the model");
            self.refresh_overlay();
            return;
        }

        // **Part keeps both sides, and keys them.** One whole plane through
        // one body, so neither the cap nor the mirror applies to it.
        if parts {
            let Some(plane) = self.line_plane(first, last, false) else {
                self.status = "part cancelled: that line has no direction".to_string();
                self.refresh_overlay();
                return;
            };
            // The gizmo, if W took it up during the drag, is on the body
            // about to be parted, which is gone after: put down first, and
            // armed again on a half by `update_once`.
            self.disarm_gizmo(true);
            self.part_along(plane);
            // One shot per arming, as the cut and the mask are.
            self.put_part_down();
            self.refresh_overlay();
            return;
        }

        let flip = self.sketch_flip(what);
        let through = self.sketch_through(what);
        let name = sketch.shape.name();
        let built = if sketch.shape == Shape::Line {
            self.line_plane(first, last, flip)
                .map(|plane| (Cutter::Planes(vec![plane]), Depth::Through, None))
                .ok_or(Refusal::Shapeless)
        } else if sketch.closed {
            let place = if flip { "outside" } else { "inside" };
            self.closed_cutter(&line, flip, through).map(|(sweep, depth)| {
                (Cutter::Sweep(sweep), depth, Some(format!("{place} the {name}")))
            })
        } else {
            self.open_cutter(&line, flip)
                .map(|cutter| (cutter, Depth::Through, Some(format!("beside the {name}"))))
                .ok_or(Refusal::Shapeless)
        };
        let (cutter, depth, region) = match built {
            Ok(built) => built,
            Err(Refusal::Small) => {
                self.status =
                    format!("{verb} cancelled: the {name} encloses less than the voxel grid holds");
                self.refresh_overlay();
                return;
            }
            Err(Refusal::Shapeless) => {
                self.status = format!("{verb} cancelled: that {name} has no direction");
                self.refresh_overlay();
                return;
            }
        };

        // **The cut honours the mirror the way every brush does.** With X on,
        // a stroke lands on both sides, so a cut with X on takes both sides:
        // the cutter drawn and its reflection through each enabled plane,
        // depth cap included, as ONE gesture and ONE undo entry. The layer
        // draws the twins for the same reason.
        let twins = self.framed_symmetry().mirrored_cutters(&cutter, MIRROR_CENTRE);
        let mirrored = if twins.is_empty() {
            String::new()
        } else {
            format!(", mirrored {}", self.symmetry_settings().label())
        };
        let mut cutters = vec![cutter];
        cutters.extend(twins);

        // **The mask's own shape lays its region on the mask**, added or
        // taken away, and the mask stays in hand. See `app/sketch_mask.rs`.
        if what == CutDrag::Mask {
            let op = self.mask_sketch_op(begun);
            self.mask_sketch_applied(op, &cutters, region.as_deref(), depth, &mirrored, name);
            self.refresh_overlay();
            return;
        }

        // **Ctrl turns the cut into a selection**: the same region, writing
        // protection instead of removing material. Read at the apply, where
        // the region exists.
        if self.control {
            self.mask_cutter(&cutters, region.as_deref());
            // One shot per arming, exactly as the cut is.
            self.put_cut_down();
            self.refresh_overlay();
            return;
        }

        // One cut per arming. A destructive tool that stays live is how a
        // stray click removes half the model. **This is the call that carries
        // the one-shot property, not the assignment in the Escape arm.**
        self.put_cut_down();
        let cutting = self.doc.cutting(cutters, &self.drawn_nodes());
        if cutting.misses() {
            self.status = "the cut missed the model".to_string();
            return;
        }
        let region = region.unwrap_or_else(|| "along the Line".to_string());
        let how = CutSaid { region, mirrored, depth: depth.words() };
        let ahead = self.meshing_ahead();
        let words = Words {
            doing: "cutting".to_string(),
            not_done: "not cut".to_string(),
            stopped: "the cut stopped",
            changed: "the model changed while it was being cut",
        };
        self.begin_long_work(words, Of::Document, move |progress| {
            let (carving, meshing) = made_then_meshed(ahead, CUTTING);
            let away = cutting.cut(progress.stretch(carving))?;
            let away = away.meshed(ahead, progress.stretch(meshing))?;
            Some(Box::new(move |app: &mut Hani, _| app.put_cut_in_place(away, &how)))
        });
    }

    /// Put a finished cut in place, as one undo entry, or say why it took
    /// nothing.
    fn put_cut_in_place(&mut self, away: hani_core::CutAway, how: &CutSaid) {
        let (outcome, taken) = self.doc.take_cut(away);
        if outcome.bricks > 0 {
            let before = self.history.stats();
            if let Some(entry) = outcome.entry {
                self.history.push(entry);
            }
            self.unsaved = true;
            let body_count = if outcome.bodies_cut.len() > 1 {
                format!(" across {} bodies", outcome.bodies_cut.len())
            } else {
                String::new()
            };
            let CutSaid { region, mirrored, depth } = how;
            self.status = format!(
                "cut {} bricks {region}{body_count}{mirrored}{depth}{}",
                outcome.bricks,
                self.loose_pieces_note(&outcome.bodies_cut)
            );
            // After the cut's own message on purpose: an eviction that took
            // a deleted body with it outranks a count of bricks.
            self.record_history(before);
            self.show_what_was_taken(taken);
            self.remesh_dirty();
            self.refresh_overlay();
        } else {
            // Nothing changed, so nothing is recorded. The two ways to get
            // here read very differently to a user, so they are told apart: a
            // mask that blocked the whole cut, and a line that passed over a
            // body and found only empty space inside its box. One that went
            // nowhere near anything was said at the press.
            self.status = if outcome.bricks_spared_by_mask > 0 {
                // **The mask comes first, and it names the body.** Otherwise
                // a cut that does nothing because of protection painted
                // minutes ago reports itself as a miss, and sends the user to
                // redraw a line that was never the problem.
                match outcome.bodies_spared_by_mask.as_slice() {
                    [only] => format!(
                        "the mask on {} blocked the cut",
                        self.doc
                            .meta(*only)
                            .map_or_else(|| "that body".to_string(), |meta| meta.name)
                    ),
                    many => format!("the mask blocked the cut on {} bodies", many.len()),
                }
            } else {
                format!(
                    "the cut crossed {} bodies and found nothing to remove",
                    outcome.bodies_crossed
                )
            };
        }
    }

    /// The cut put down once it has cut, to the brush: one shot per arming.
    /// **Only if it is still in hand.** A key pressed during the drag that
    /// took another tool up (M for the mask) is not undone by the release,
    /// which carves because the press began a carving cut
    /// (`part_tool::CutDrag`).
    fn put_cut_down(&mut self) {
        if self.tool == Tool::Cut {
            self.tool = Tool::Sculpt;
        }
    }
}
