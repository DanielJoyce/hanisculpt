// SPDX-License-Identifier: AGPL-3.0-only

//! The ring cut, stage 1 of `docs/CUT-RING.md`: drag a ring round what to
//! cut, see the cut it proposes, and split the piece off into a body of its
//! own. The engine is [`hani_core::sever`].
//!
//! Asked for by the maintainer on 2026-11-26: a line drawn across an arm
//! is a plane through the whole model and takes the torso too. A ring says
//! which piece. The press is the ring's middle, the drag its radius; when
//! the button comes up the solid under the ring proposes a disc square to
//! its long axis, drawn with the line it would leave on the model, and
//! *Split in two* on the bar makes the piece a body. Another ring replaces
//! the proposal, and Escape drops it. *Line* on the bar is a straight line
//! that parts the body in two with keys (`Hani::part_along`).
//!
//! # Part's, in Transform
//!
//! Since issue 270, piece 3c, the ring is Transform's Part
//! ([`super::Tool::Part`], `app/part_tool.rs`), and Sculpt's Cut, which
//! carves, never reads a drag as one. The way, Ring or Line, is set only
//! with Part in hand, and kept from one visit to Transform to the next.
//!
//! # Stage 2: adjusting it
//!
//! The cut proposed is a ring of its own, which the maintainer asked to be
//! positioned and turned ("people can just rotate it as needed"): a middle,
//! a normal into the piece, an axis across, and a radius. Four handles are
//! drawn on it: on its axis to slide it along, on its rim at the axis
//! across and a quarter turn on to tilt it either way, and on the far side
//! of its rim to widen or narrow it. Each move of a handle fits the cut to
//! what it crosses again ([`hani_core::Volume::fit_to_islands`]) and
//! draws the band again; a ring that fits nothing is drawn alone, in red,
//! and Split in two waits. While a cut is proposed, everything but the
//! piece's side of it is screened (*See-through* on the bar), so the band
//! can be seen where the rest of the model hides it.
//!
//! # Stage 4: bending it
//!
//! Eight points on the line the cut leaves on the model, at even angles
//! round it, each dragged along the surface: the pointer's ray meets the
//! body, and how far that point is along the cut's normal is the point's
//! height. The cut is then the surface through the heights
//! ([`hani_core::sever::Bend`]), a collar's line round a neck, fitted,
//! drawn and keyed as the flat one is. The handles move a bent cut whole.
//! *Flat* puts the points back on the plane.

use crate::ui::Spec;
use glam::{Vec2, Vec3};
use hani_core::sever::{Bend, Disc};
use hani_core::{NodeId, Undivided};
use iced::widget::{button, text};
use iced::{Alignment, Element};

use super::apart::Said;
use super::long_work::Words;
use super::part_tool::CutDrag;
use super::refused_room;
use super::status::Status;
use super::{DragKind, Hani};
use crate::message::Message;
use crate::theme;

/// How much of the body shows through while a ring is placed.
const SEE_THROUGH_SPEC: Spec = Spec::percent(0.0..=1.0);

/// Which way the cut tool reads a drag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CutWay {
    /// A ring round what to cut.
    #[default]
    Ring,
    /// A line, curve or loop on the screen, through everything.
    Line,
}

/// A ring being dragged.
#[derive(Debug, Clone, Copy)]
struct Press {
    pixel: Vec2,
    body: NodeId,
    /// The point of the surface under the press, the view's way there,
    /// and the way the surface faces there.
    at: Vec3,
    along: Vec3,
    facing: Vec3,
}

/// The cut a ring proposes, and what it is adjusted by.
#[derive(Debug, Clone)]
pub(super) struct Proposal {
    pub body: NodeId,
    /// The ring as adjusted: its middle, its normal into the piece, the
    /// axis across it that its first tilt handle is on, and its radius.
    pub ring: Ring,
    /// The cut fitted to what the ring crosses, or `None` where it fits
    /// nothing.
    pub disc: Option<Disc>,
    /// Where the cut meets the surface, as a band lying on it: the line it
    /// would leave, a quad a piece.
    contour: Vec<[Vec3; 4]>,
    /// The keys a parting would put across the cut: planned when it is
    /// fitted, and each draggable across the cut face.
    pub keys: Vec<hani_core::part::Key>,
    /// How far each of the points round the cut is along its normal from
    /// the plane: all zero is flat. See stage 4 above.
    pub lifts: [f32; POINTS],
    /// Where each point is drawn: on the line the cut leaves, by its place
    /// round the cut. A point whose way out meets no surface is left out.
    points: Vec<(usize, Vec3)>,
}

/// A ring in the model: what the handles move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Ring {
    pub centre: Vec3,
    pub normal: Vec3,
    pub across: Vec3,
    pub radius: f32,
}

impl Ring {
    /// The other axis across, a quarter turn on from `across`.
    fn beside(&self) -> Vec3 {
        self.normal.cross(self.across).normalize_or_zero()
    }

    fn disc(&self) -> Disc {
        Disc::round(self.centre, self.normal, self.radius)
    }

    /// The cut bent by `lifts`, with the heights at full value from
    /// `reach` out; flat when every lift is zero.
    fn bent(&self, lifts: &[f32; POINTS], reach: f32) -> Disc {
        let bend = lifts.iter().any(|lift| *lift != 0.0).then(|| Bend {
            u: self.across,
            v: self.beside(),
            heights: lifts.to_vec(),
            reach,
        });
        self.disc().bent(bend)
    }

    /// Where each handle is.
    fn handle(&self, which: Handle) -> Vec3 {
        match which {
            Handle::Slide => self.centre + self.normal * self.radius * 1.4,
            Handle::Tilt => self.centre + self.across * self.radius,
            Handle::Turn => self.centre + self.beside() * self.radius,
            Handle::Size => self.centre - self.across * self.radius,
        }
    }
}

/// The handles on a proposed cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Handle {
    /// Along the normal: slides the cut.
    Slide,
    /// On the rim at the axis across: tilts the cut about the other axis.
    Tilt,
    /// On the rim a quarter turn on: tilts it about the first.
    Turn,
    /// On the far side of the rim: widens or narrows it.
    Size,
}

impl Handle {
    const ALL: [Handle; 4] = [Handle::Slide, Handle::Tilt, Handle::Turn, Handle::Size];
}

/// A handle being dragged: which, from where, and the ring as it was.
#[derive(Debug, Clone, Copy)]
struct Held {
    which: Handle,
    pixel: Vec2,
    ring: Ring,
}

/// What a press on a proposed cut took.
#[derive(Debug, Clone, Copy)]
enum Taken {
    Handle(Held),
    /// A key, by its place in the proposal's list.
    Key(usize),
    /// A point round the cut, by its place round it.
    Point(usize),
}

/// The ring cut's state.
#[derive(Debug)]
pub(super) struct RingCut {
    pub way: CutWay,
    press: Option<Press>,
    radius_px: f32,
    pub proposal: Option<Proposal>,
    held: Option<Taken>,
    /// How much of the rest of the model is screened while a cut is
    /// proposed, 0..=1.
    pub see_through: f32,
}

impl Default for RingCut {
    fn default() -> Self {
        Self {
            way: CutWay::default(),
            press: None,
            radius_px: 0.0,
            proposal: None,
            held: None,
            see_through: SEE_THROUGH,
        }
    }
}

/// How much of the rest is screened unless set otherwise.
const SEE_THROUGH: f32 = 0.6;
/// How near a handle a press takes it, in pixels.
const GRAB_PX: f32 = 12.0;
/// How big a handle is drawn, in pixels.
const HANDLE_PX: f32 = 6.0;
const HANDLE: [f32; 4] = [1.0, 0.85, 0.3, 1.0];
const MISFIT: [f32; 4] = [0.9, 0.2, 0.15, 0.9];
const KEY: [f32; 4] = [0.35, 0.8, 1.0, 1.0];

/// Points round a cut, to bend it by.
pub(super) const POINTS: usize = 8;
const POINT: [f32; 4] = [0.4, 1.0, 0.45, 1.0];

/// Segments round the ring and the disc as they are drawn.
const SEGMENTS: usize = 64;
/// Cells across the disc that its contour is traced in.
const CONTOUR_CELLS: usize = 96;
/// A ring smaller than this, in pixels, is a click and proposes nothing.
const SMALLEST_PX: f32 = 6.0;

/// How wide the band on the surface is drawn, in pixels.
const BAND_PX: f32 = 5.0;

const RING: [f32; 4] = [1.0, 0.55, 0.15, 0.9];
const BAND: [f32; 4] = [1.0, 0.7, 0.2, 0.95];

/// The ring cut.
#[derive(Debug, Clone, PartialEq)]
pub enum RingMessage {
    /// Read the cut tool's drag as a ring or a line.
    Way(crate::app::CutWay),
    /// Split the piece the proposed cut severs into a body of its own.
    Split,
    /// The same, with pegs and sockets between the two.
    Part,
    /// Drop the proposed cut.
    Dropped,
    /// How much of the rest of the model is screened while a cut is
    /// proposed, 0..=1.
    SeeThrough(f32),
    /// Put a bent cut's points back on its plane.
    Flat,
}

impl Hani {
    /// Whether Part is in hand and reads a drag as a ring. Sculpt's cut
    /// never does: the way is Part's alone (issue 270, piece 3c).
    pub(super) fn rings(&self) -> bool {
        self.tool == super::Tool::Part && self.ring_cut.way == CutWay::Ring
    }

    /// Put the ring away, proposed or being dragged, with no undo entry: on
    /// a change of workspace (issue 270, piece 3c), when Part is put down
    /// for another tool (`update_once`), and when the document is replaced
    /// (`replace_document`). A ring's drag under way ends with it, and its
    /// release does nothing.
    pub(super) fn drop_the_ring(&mut self) {
        let had = self.ring_cut.proposal.is_some() || self.ring_cut.press.is_some();
        self.ring_cut.proposal = None;
        self.ring_cut.press = None;
        self.ring_cut.held = None;
        self.ring_cut.radius_px = 0.0;
        if self.drag.is_some_and(|drag| matches!(drag.kind, DragKind::Cutting(CutDrag::Ring, _))) {
            self.abandon_a_line_in_hand();
        }
        if had {
            self.refresh_overlay();
        }
    }

    /// The press of a ring: its middle, on a body.
    pub(super) fn ring_pressed(&mut self, pixel: Vec2) {
        self.ring_cut.press = None;
        self.ring_cut.radius_px = 0.0;
        self.ring_cut.held = None;
        // A handle of the cut proposed, if the press is on one.
        if let Some(proposal) = &self.ring_cut.proposal {
            let ring = proposal.ring;
            let nearest = Handle::ALL
                .into_iter()
                .filter_map(|which| {
                    let at = self.camera.pixel_of(ring.handle(which), self.viewport_size)?;
                    Some((which, at.distance(pixel)))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((which, distance)) = nearest
                && distance <= GRAB_PX
            {
                self.ring_cut.held = Some(Taken::Handle(Held { which, pixel, ring }));
                return;
            }
            // A point round the cut, to bend it there.
            let point = proposal
                .points
                .iter()
                .filter_map(|(k, at)| {
                    let on = self.camera.pixel_of(*at, self.viewport_size)?;
                    Some((*k, on.distance(pixel)))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((k, distance)) = point
                && distance <= GRAB_PX
            {
                self.ring_cut.held = Some(Taken::Point(k));
                return;
            }
            // A key's middle, to drag it across the cut face.
            let key = proposal
                .keys
                .iter()
                .enumerate()
                .filter_map(|(at, key)| {
                    let on = self.camera.pixel_of(key.centre, self.viewport_size)?;
                    Some((at, on.distance(pixel)))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((at, distance)) = key
                && distance <= GRAB_PX
            {
                self.ring_cut.held = Some(Taken::Key(at));
                return;
            }
        }
        let Some((body, hit)) = self.pick(pixel) else {
            self.status = Status::refused("start the ring on the model");
            return;
        };
        let (_, along) = self.ray_through(pixel);
        self.ring_cut.press =
            Some(Press { pixel, body, at: hit.position, along, facing: hit.normal });
        self.refresh_overlay();
    }

    /// A move of the ring: its radius.
    pub(super) fn ring_moved(&mut self, pixel: Vec2) {
        match self.ring_cut.held {
            Some(Taken::Handle(held)) => {
                self.move_handle(held, pixel);
                return;
            }
            Some(Taken::Key(at)) => {
                self.move_key(at, pixel);
                return;
            }
            Some(Taken::Point(k)) => {
                self.move_point(k, pixel);
                return;
            }
            None => {}
        }
        let Some(press) = self.ring_cut.press else {
            return;
        };
        self.ring_cut.radius_px = press.pixel.distance(pixel);
        self.refresh_overlay();
    }

    /// The ring's drag ended without its release. A handle or a point held
    /// is let go where it is; a ring being drawn goes, and proposes nothing.
    /// A cut proposed before stays.
    pub(super) fn ring_let_go(&mut self) {
        if self.ring_cut.held.is_some() {
            self.ring_released();
            return;
        }
        self.ring_cut.press = None;
        self.ring_cut.radius_px = 0.0;
    }

    /// The ring let go: the cut it proposes.
    pub(super) fn ring_released(&mut self) {
        if let Some(held) = self.ring_cut.held.take() {
            // A handle or a point let go: the rough fit of the drag made
            // exact, and the keys planned. See `fit_the_ring_as`.
            if matches!(held, Taken::Handle(_) | Taken::Point(_)) {
                self.fit_the_ring();
                self.refresh_overlay();
            }
            return;
        }
        let Some(press) = self.ring_cut.press.take() else {
            return;
        };
        if self.ring_cut.radius_px < SMALLEST_PX {
            self.refresh_overlay();
            return;
        }
        let Some(volume) = self.doc.volume(press.body) else {
            return;
        };
        // The ring's radius in millimetres at the depth of the disc it
        // proposes, which is the middle of the solid and not its front: at
        // the front, a ring drawn wider than a ball was a disc smaller than
        // the ball, inside it and out of sight (seen on the screen). So the
        // disc is found once at the front's scale and again at its own.
        let px = self.ring_cut.radius_px;
        let first = px * self.world_per_pixel(press.at);
        let Some(near) = volume.disc_across(press.at, press.along, first) else {
            self.status = Status::refused("nothing solid under the ring");
            self.refresh_overlay();
            return;
        };
        let radius = px * self.world_per_pixel(near.centre);
        // The narrowest cut round what the ring is round, fitted to the
        // pieces it crosses. See `hani_core::sever::Volume::propose_cut`.
        let Some(disc) = volume.propose_cut(press.at, press.along, press.facing, radius) else {
            self.ring_cut.proposal = None;
            self.status =
                Status::refused("the ring is not round a part: draw it round a limb or a spur");
            self.refresh_overlay();
            return;
        };
        // The ring the handles move: the cut's plane and middle, its normal
        // turned into the piece, at the radius the ring was drawn.
        let normal =
            if piece_is_in_front(volume, &disc, radius) { disc.normal } else { -disc.normal };
        let ring =
            Ring { centre: disc.centre, normal, across: normal.any_orthonormal_vector(), radius };
        self.ring_cut.proposal = Some(Proposal {
            body: press.body,
            ring,
            disc: None,
            contour: Vec::new(),
            keys: Vec::new(),
            lifts: [0.0; POINTS],
            points: Vec::new(),
        });
        self.fit_the_ring();
        self.status = Status::told(format!("a ring round {:.1} mm", radius * 2.0));
        self.refresh_overlay();
    }

    /// Fit the proposed ring to what it crosses, and its band, again:
    /// exactly, and its keys planned.
    fn fit_the_ring(&mut self) {
        self.fit_the_ring_as(Fitting::Exactly);
    }

    /// Fit the proposed ring, roughly or exactly.
    ///
    /// **Roughly while a handle or a point is being dragged**: the islands
    /// looked for every two voxels and not every one, and the keys left
    /// until the drag is let go, when it is fitted exactly. Measured on the
    /// ball a session opens with (`what_fitting_the_ring_costs`, release
    /// build, five runs each): an exact fit 25.6 ms a move, of it 16.5 ms
    /// the keys and 9.3 ms the islands. The maintainer found moving the
    /// ring "super slow" on 2026-11-27.
    fn fit_the_ring_as(&mut self, fitting: Fitting) {
        let Some(proposal) = &self.ring_cut.proposal else {
            return;
        };
        let (body, ring, lifts) = (proposal.body, proposal.ring, proposal.lifts);
        let Some(volume) = self.doc.volume(body) else {
            return;
        };
        // The bend comes in over most of the way out to where the flat cut
        // meets the surface, so that the middle of the face stays flat.
        let every = match fitting {
            Fitting::Exactly => 1.0,
            Fitting::Roughly => 2.0,
        };
        let flat = volume.fit_to_islands_every(&ring.disc(), every);
        let reach = flat
            .as_ref()
            .map(|disc| rim_points(volume, disc, &ring))
            .filter(|points| !points.is_empty())
            .map_or(ring.radius * 0.5, |points| {
                let sum: f32 = points.iter().map(|(_, at)| ring.centre.distance(*at)).sum();
                sum / points.len() as f32 * 0.8
            });
        let disc = if lifts.iter().all(|lift| *lift == 0.0) {
            flat
        } else {
            volume.fit_to_islands_every(&ring.bent(&lifts, reach), every)
        };
        let points = disc.as_ref().map(|disc| rim_points(volume, disc, &ring)).unwrap_or_default();
        let width = BAND_PX * self.world_per_pixel(ring.centre);
        let band = disc.as_ref().map(|disc| contour(volume, disc, width)).unwrap_or_default();
        // Planned again with the cut: a key moved by hand stays only until
        // the cut itself is moved.
        let keys = match fitting {
            Fitting::Exactly => {
                disc.as_ref().map(|disc| volume.plan_keys(disc, self.key_spec)).unwrap_or_default()
            }
            Fitting::Roughly => Vec::new(),
        };
        if let Some(proposal) = self.ring_cut.proposal.as_mut() {
            proposal.disc = disc;
            proposal.contour = band;
            proposal.keys = keys;
            proposal.points = points;
        }
    }

    /// The proposed cut's keys planned again, with the key settings as they
    /// are now: a change of size or shape shows on the cut at once. The cut
    /// itself is not fitted again.
    pub(super) fn replan_ring_keys(&mut self) {
        let Some(proposal) = &self.ring_cut.proposal else {
            return;
        };
        let (Some(disc), Some(volume)) = (proposal.disc.as_ref(), self.doc.volume(proposal.body))
        else {
            return;
        };
        let keys = volume.plan_keys(disc, self.key_spec);
        if let Some(proposal) = self.ring_cut.proposal.as_mut() {
            proposal.keys = keys;
        }
        self.refresh_overlay();
    }

    /// A point round the cut dragged to `pixel`: its height is how far
    /// along the cut's normal the surface under the pointer is. Off the
    /// body, it stays where it was.
    fn move_point(&mut self, k: usize, pixel: Vec2) {
        let (origin, ray) = self.ray_through(pixel);
        let Some(proposal) = &self.ring_cut.proposal else {
            return;
        };
        let (body, ring) = (proposal.body, proposal.ring);
        let Some(hit) = self.doc.pick_body(body, origin, ray, self.camera.reach()) else {
            return;
        };
        let height = (hit.position - ring.centre).dot(ring.normal);
        let most = ring.radius * 2.0;
        if let Some(proposal) = self.ring_cut.proposal.as_mut()
            && let Some(lift) = proposal.lifts.get_mut(k)
        {
            *lift = height.clamp(-most, most);
        }
        self.fit_the_ring_as(Fitting::Roughly);
        self.refresh_overlay();
    }

    /// A key dragged to `pixel`: to where the pointer's ray meets the cut's
    /// plane, if that is within the cut.
    fn move_key(&mut self, at: usize, pixel: Vec2) {
        let (origin, ray) = self.ray_through(pixel);
        let Some(proposal) = self.ring_cut.proposal.as_mut() else {
            return;
        };
        let Some(disc) = &proposal.disc else {
            return;
        };
        let facing = ray.dot(disc.normal);
        if facing.abs() < 1e-4 {
            return;
        }
        let point = origin + ray * ((disc.centre - origin).dot(disc.normal) / facing);
        // On a bent cut, onto the cut where it stands and square to it.
        if let Some(key) = proposal.keys.get_mut(at)
            && disc.within(point)
        {
            key.centre = disc.on_cut(point);
            let square = disc.normal_at(key.centre);
            key.axis = if key.axis.dot(disc.normal) >= 0.0 { square } else { -square };
        }
        self.refresh_overlay();
    }

    /// A handle dragged to `pixel`: the ring moved from where it was when
    /// the handle was taken, by the drag's pixels measured along the way
    /// the handle moves on the screen.
    fn move_handle(&mut self, held: Held, pixel: Vec2) {
        let ring = held.ring;
        let size = self.viewport_size;
        let on_screen = |point: Vec3| self.camera.pixel_of(point, size);
        let drag = pixel - held.pixel;
        // How far along `way` (from `from`, a radius long in the model) the
        // drag went, in radii.
        let along = |from: Vec3, way: Vec3| -> Option<f32> {
            let (a, b) = (on_screen(from)?, on_screen(from + way * ring.radius)?);
            let span = b - a;
            let length = span.length();
            (length > 1.0).then(|| drag.dot(span / length) / length)
        };
        let moved = match held.which {
            Handle::Slide => along(ring.centre, ring.normal).map(|radii| Ring {
                centre: ring.centre + ring.normal * radii * ring.radius,
                ..ring
            }),
            Handle::Tilt => along(ring.handle(Handle::Tilt), ring.normal).map(|turn| {
                let (sin, cos) = turn.sin_cos();
                Ring {
                    normal: (ring.normal * cos - ring.across * sin).normalize(),
                    across: (ring.across * cos + ring.normal * sin).normalize(),
                    ..ring
                }
            }),
            Handle::Turn => along(ring.handle(Handle::Turn), ring.normal).map(|turn| {
                let (sin, cos) = turn.sin_cos();
                let beside = ring.beside();
                Ring { normal: (ring.normal * cos - beside * sin).normalize(), ..ring }
            }),
            Handle::Size => along(ring.handle(Handle::Size), -ring.across).map(|grown| Ring {
                radius: (ring.radius * (1.0 + grown)).max(self.doc.voxel_size() * 4.0),
                ..ring
            }),
        };
        let Some(moved) = moved else {
            return;
        };
        if let Some(proposal) = self.ring_cut.proposal.as_mut() {
            proposal.ring = moved;
        }
        self.fit_the_ring_as(Fitting::Roughly);
        self.refresh_overlay();
    }

    /// World units a pixel spans at `at`.
    fn world_per_pixel(&self, at: Vec3) -> f32 {
        self.camera.world_per_pixel(at, self.viewport_size.y)
    }

    pub(super) fn ring_changed(&mut self, message: RingMessage) {
        match message {
            // The way is Part's, and set only while Part is in hand, where
            // its control is: nothing else may leave the ring unable to be
            // Part's (issue 270, piece 3c).
            RingMessage::Way(way) if self.tool == super::Tool::Part => {
                self.ring_cut.way = way;
                self.drop_the_ring();
            }
            RingMessage::Way(_) => return,
            RingMessage::Split => self.split_by_the_ring(false),
            RingMessage::Part => self.split_by_the_ring(true),
            RingMessage::Dropped => {
                self.ring_cut.proposal = None;
                self.ring_cut.press = None;
            }
            RingMessage::SeeThrough(amount) => {
                self.ring_cut.see_through = SEE_THROUGH_SPEC.held(amount)
            }
            RingMessage::Flat => {
                if let Some(proposal) = self.ring_cut.proposal.as_mut() {
                    proposal.lifts = [0.0; POINTS];
                }
                self.fit_the_ring();
            }
        }
        self.refresh_overlay();
    }

    /// Whether Escape has a ring to drop, and drop it.
    pub(super) fn ring_escaped(&mut self) -> bool {
        let had = self.ring_cut.proposal.is_some() || self.ring_cut.press.is_some();
        self.ring_cut.proposal = None;
        self.ring_cut.press = None;
        if had {
            self.abandon_a_line_in_hand();
            self.refresh_overlay();
        }
        had
    }

    /// Split the piece the proposed disc severs into a body of its own,
    /// keyed to the rest when `keyed`.
    fn split_by_the_ring(&mut self, keyed: bool) {
        if self.ring_cut.proposal.is_some() && self.still_at_long_work() {
            return;
        }
        let Some(proposal) = self.ring_cut.proposal.clone() else {
            return;
        };
        let Some(disc) = proposal.disc else {
            self.status = Status::refused("not split: the ring is not round a part where it is");
            return;
        };
        let source = proposal.body;
        let name = self.doc.node(source).map(|node| node.name.clone()).unwrap_or_default();
        if let Some(why) = self.doc.split_guard(source, &self.room()) {
            self.status = Status::refused(format!(
                "could not split {name}: {}",
                refused_room::split(&why, &name)
            ));
            return;
        }
        let keys = if keyed { proposal.keys.clone() } else { Vec::new() };
        if keyed && keys.is_empty() {
            self.status =
                Status::refused(format!("not parted: the cut across {name} has no room for a key"));
            return;
        }
        let words = Words {
            doing: format!("{} {name} at the ring", if keyed { "parting" } else { "splitting" }),
            not_done: format!("{name} not {}", if keyed { "parted" } else { "split" }),
            stopped: "the split stopped",
            changed: "the model changed while it was being split",
        };
        // The proposal stays up until the body has gone: a ring that turns out
        // not to go round is there to be moved.
        self.begin_taking_apart(source, words, move |taking, telling| {
            Some(match taking.by_disc(&disc, &keys, telling)? {
                Ok(apart) => {
                    let says = match (apart.bodies() - 1, keyed) {
                        (_, true) => format!("parted {name} at the ring with {} keys", keys.len()),
                        (1, false) => format!("split {name} in two at the ring"),
                        (pieces, false) => {
                            format!("split {pieces} pieces off {name} at the ring")
                        }
                    };
                    Ok((apart, Said::just(says)))
                }
                Err(Undivided::NotRound) => Err(format!(
                    "not split: the ring does not go all the way round that part of {name}"
                )),
                Err(Undivided::Misses) => Err(format!("not split: the ring's cut misses {name}")),
            })
        });
    }

    /// The ring being dragged, or the cut it proposed, over the model.
    pub(super) fn add_ring_preview(&self, batch: &mut hani_gpu::OverlayBatch) {
        if self.tool != super::Tool::Part {
            self.publish_ghost();
            return;
        }
        if let Some(press) = self.ring_cut.press
            && self.ring_cut.radius_px >= SMALLEST_PX
        {
            // A ring square to the camera through the point pressed, so that
            // it is a circle round the press on the screen: square to the
            // ray instead, it sat off to one side.
            let radius = self.ring_cut.radius_px * self.world_per_pixel(press.at);
            let (u, v) = self.camera.forward().any_orthonormal_pair();
            circle(batch, press.at, u, v, radius, RING);
        }
        // The cut proposed, as a band on the surface where it would part
        // it: asked for by the maintainer on 2026-11-26 ("drag a rubber band
        // on the surface ... the disc projects down to a band"), with the
        // ring it is adjusted by and its handles.
        if let Some(proposal) = &self.ring_cut.proposal {
            for [a, b, c, d] in &proposal.contour {
                batch.push_triangle(*a, *b, *c, BAND);
                batch.push_triangle(*a, *c, *d, BAND);
            }
            let ring = proposal.ring;
            let rim = if proposal.disc.is_some() { RING } else { MISFIT };
            circle(batch, ring.centre, ring.across, ring.beside(), ring.radius, rim);
            batch.push_line(ring.centre, ring.handle(Handle::Slide), RING);
            let (u, v) = self.camera.toward_viewer(ring.centre).any_orthonormal_pair();
            for which in Handle::ALL {
                let half = HANDLE_PX * self.world_per_pixel(ring.handle(which));
                // Lifted toward the viewer: on the rim they sit where it meets
                // the surface, and the surface hid three of the four (seen
                // on the screen).
                // Along its own line of sight, so that it stays where it is
                // on the screen: lifted along one shared direction, those
                // off to the side of the view slid off the rim.
                let point = ring.handle(which);
                let at = point + self.camera.toward_viewer(point) * half * 3.0;
                let corner = |a: f32, b: f32| at + (u * a + v * b) * half;
                batch.push_triangle(
                    corner(-1.0, -1.0),
                    corner(1.0, -1.0),
                    corner(1.0, 1.0),
                    HANDLE,
                );
                batch.push_triangle(
                    corner(-1.0, -1.0),
                    corner(1.0, 1.0),
                    corner(-1.0, 1.0),
                    HANDLE,
                );
            }
        }
        if let Some(proposal) = &self.ring_cut.proposal {
            // Each key on the cut face: its rim, and its middle to drag.
            for key in &proposal.keys {
                if key.shape == hani_core::part::KeyShape::Square {
                    // Its square, turned as its solid is: its sides along
                    // the axis's own frame (`hani_core::part::Key`).
                    let across = key.axis.any_orthonormal_vector();
                    let beside = key.axis.cross(across);
                    let corner =
                        |a: f32, b: f32| key.centre + (across * a + beside * b) * key.radius_mm;
                    let corners = [
                        corner(-1.0, -1.0),
                        corner(1.0, -1.0),
                        corner(1.0, 1.0),
                        corner(-1.0, 1.0),
                    ];
                    for side in 0..4 {
                        batch.push_line(corners[side], corners[(side + 1) % 4], HANDLE);
                    }
                } else {
                    let (across, beside) = key.axis.any_orthonormal_pair();
                    circle(batch, key.centre, across, beside, key.radius_mm, HANDLE);
                }
                let half = HANDLE_PX * 0.6 * self.world_per_pixel(key.centre);
                let lift = self.camera.toward_viewer(key.centre) * half * 3.0;
                let at = key.centre + lift;
                let (u, v) = self.camera.toward_viewer(at).any_orthonormal_pair();
                let corner = |a: f32, b: f32| at + (u * a + v * b) * half;
                batch.push_triangle(corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), KEY);
                batch.push_triangle(corner(-1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0), KEY);
            }
            // The points round the cut, each lifted along its own line of
            // sight as the handles are.
            for (_, point) in &proposal.points {
                let half = HANDLE_PX * 0.8 * self.world_per_pixel(*point);
                let toward = self.camera.toward_viewer(*point);
                let at = *point + toward * half * 3.0;
                let (u, v) = toward.any_orthonormal_pair();
                let corner = |a: f32, b: f32| at + (u * a + v * b) * half;
                batch.push_triangle(corner(0.0, -1.3), corner(1.3, 0.0), corner(0.0, 1.3), POINT);
                batch.push_triangle(corner(0.0, -1.3), corner(0.0, 1.3), corner(-1.3, 0.0), POINT);
            }
        }
        self.publish_ghost();
    }

    /// The see-through view: while a cut is proposed, the piece's side of
    /// it (within four radii) solid and the rest screened; otherwise off.
    fn publish_ghost(&self) {
        let view = match &self.ring_cut.proposal {
            Some(proposal) if self.tool == super::Tool::Part => {
                let ring = proposal.ring;
                // A couple of voxels behind the plane, so the cut face itself
                // is never screened; behind the lowest point of a bent cut,
                // with what its curve can overshoot the points by, so that
                // none of a bent face is screened either.
                let lowest = proposal.lifts.iter().copied().fold(0.0_f32, f32::min);
                let highest = proposal.lifts.iter().copied().fold(0.0_f32, f32::max);
                let below = lowest - (highest - lowest) * 0.25;
                let offset = ring.normal.dot(ring.centre) + below - self.doc.voxel_size() * 2.0;
                crate::viewport::GhostView {
                    plane: [ring.normal.x, ring.normal.y, ring.normal.z, offset],
                    keep: [ring.centre.x, ring.centre.y, ring.centre.z, ring.radius * 4.0],
                    amount: self.ring_cut.see_through,
                    // Half as much: the keys on the cut face are inside the
                    // piece, and drawn solid it hid them.
                    kept_amount: self.ring_cut.see_through * 0.5,
                }
            }
            _ => crate::viewport::GhostView::default(),
        };
        self.shared.set_ghost_view(view);
    }

    /// Part's half of the bar: Ring or Line, and while a cut is proposed,
    /// See-through and its buttons.
    pub(super) fn ring_cut_bar(&self) -> Element<'_, Message> {
        iced::widget::Row::with_children(self.ring_cut_controls(true))
            .spacing(theme::S2)
            .align_y(Alignment::Center)
            .into()
    }

    /// What Part offers, one wiring for both places it is drawn: the bar
    /// over the view, in a row with its number `inline`, and PART on the
    /// Tool tab (issue 270, piece 3c), in a column with its number over its
    /// slider.
    ///
    /// The way, *See-through*, *Split in two*, *Part with pegs*, *Drop* and
    /// *Flat*. The pegs' shape and size were here too, the size a number
    /// drawn twice; they are PARTING KEY's alone now, beside PART, with the
    /// key's kind, depth and clearance and the fit test.
    pub(super) fn ring_cut_controls<'a>(&'a self, inline: bool) -> Vec<Element<'a, Message>> {
        let mut controls: Vec<Element<'a, Message>> = vec![crate::ui::segmented_tips(
            [
                (CutWay::Ring, "Ring", "Fit a ring round the part to part it along"),
                (
                    CutWay::Line,
                    "Line",
                    "A straight line across the body parts it in two, with keys where the cut is wide enough",
                ),
            ],
            self.ring_cut.way,
            |way| Message::Ring(RingMessage::Way(way)),
        )];
        let Some(proposal) = &self.ring_cut.proposal else {
            return controls;
        };
        let see_through = crate::ui::number(
            &self.drafts,
            SEE_THROUGH_KEY,
            "See-through",
            self.ring_cut.see_through,
            SEE_THROUGH_SPEC,
            |amount| Message::Ring(RingMessage::SeeThrough(amount)),
        );
        controls.push(if inline { see_through.inline().into() } else { see_through.into() });
        controls.push(crate::ui::tip(
            button(text("Split in two").size(theme::LABEL_SIZE))
                .padding(theme::PAD_CHOICE)
                .style(theme::tool_button_active)
                .on_press_maybe(
                    proposal.disc.is_some().then_some(Message::Ring(RingMessage::Split)),
                ),
            "Along the ring, with no pegs",
        ));
        controls.push(crate::ui::tip(
            button(text("Part with pegs").size(theme::LABEL_SIZE))
                .padding(theme::PAD_CHOICE)
                .style(theme::tool_button)
                .on_press_maybe(
                    (proposal.disc.is_some() && !proposal.keys.is_empty())
                        .then_some(Message::Ring(RingMessage::Part)),
                ),
            "Along the ring, so that the parts fit back",
        ));
        controls.push(crate::ui::tip(
            crate::ui::button_secondary("Drop", Some(Message::Ring(RingMessage::Dropped))),
            "Put the ring away without cutting",
        ));
        if proposal.lifts.iter().any(|lift| *lift != 0.0) {
            controls.push(crate::ui::tip(
                crate::ui::button_secondary("Flat", Some(Message::Ring(RingMessage::Flat))),
                "Make the ring a flat cut again",
            ));
        }
        controls
    }
}

/// The draft key of *See-through*, on the bar and in PART.
pub(super) const SEE_THROUGH_KEY: &str = "ring.see_through";

/// How closely a ring is fitted: roughly while it is dragged, exactly when
/// it is let go. See [`Hani::fit_the_ring_as`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fitting {
    Roughly,
    Exactly,
}

/// Whether the piece a cut takes off is in front of its plane: the side
/// with less solid within three radii of its middle, the body being on the
/// other.
fn piece_is_in_front(volume: &hani_core::Volume, disc: &Disc, radius: f32) -> bool {
    let reach = radius * 3.0;
    let pitch = (reach * 2.0 / 24.0).max(volume.voxel_size());
    let steps = (reach / pitch).ceil() as i32;
    let (mut front, mut back) = (0_usize, 0_usize);
    for z in -steps..=steps {
        for y in -steps..=steps {
            for x in -steps..=steps {
                let offset = Vec3::new(x as f32, y as f32, z as f32) * pitch;
                if offset.length_squared() > reach * reach
                    || volume.sample_world(disc.centre + offset) >= 0.0
                {
                    continue;
                }
                if offset.dot(disc.normal) >= 0.0 { front += 1 } else { back += 1 }
            }
        }
    }
    front <= back
}

/// Where each of the points round a cut is: from the middle out along its
/// angle, on the cut, the furthest place within it where solid gives way
/// to air, which is where the line it leaves on the model is.
fn rim_points(volume: &hani_core::Volume, disc: &Disc, ring: &Ring) -> Vec<(usize, Vec3)> {
    let step = volume.voxel_size() * 0.5;
    let beside = ring.beside();
    (0..POINTS)
        .filter_map(|k| {
            let angle = std::f32::consts::TAU * k as f32 / POINTS as f32;
            let way = ring.across * angle.cos() + beside * angle.sin();
            let mut found = None;
            let mut was_solid = false;
            let mut r = 0.0;
            while r <= disc.radius {
                let flat = disc.centre + way * r;
                if !disc.within(flat) && r > 0.0 {
                    break;
                }
                let at = disc.on_cut(flat);
                let solid = volume.sample_world(at) < 0.0;
                if was_solid && !solid {
                    found = Some(disc.on_cut(disc.centre + way * (r - step * 0.5)));
                }
                was_solid = solid;
                r += step;
            }
            found.map(|at| (k, at))
        })
        .collect()
}

/// A circle of `radius` round `centre` in the plane of `u` and `v`.
fn circle(
    batch: &mut hani_gpu::OverlayBatch,
    centre: Vec3,
    u: Vec3,
    v: Vec3,
    radius: f32,
    colour: [f32; 4],
) {
    let at = |step: usize| {
        let turn = step as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        centre + (u * turn.cos() + v * turn.sin()) * radius
    };
    for step in 0..SEGMENTS {
        batch.push_line(at(step), at(step + 1), colour);
    }
}

/// Where the disc meets the surface, traced on a grid across it by marching
/// squares, as a band `width` wide lying on the surface and lifted a voxel
/// off it: the line the cut would leave on the model.
fn contour(volume: &hani_core::Volume, disc: &Disc, width: f32) -> Vec<[Vec3; 4]> {
    let (u, v) = disc.axes();
    let cells = CONTOUR_CELLS;
    let pitch = disc.radius * 2.0 / cells as f32;
    // On the cut, which is the plane only when it is not bent.
    let flat = |i: usize, j: usize| {
        disc.centre + u * (i as f32 * pitch - disc.radius) + v * (j as f32 * pitch - disc.radius)
    };
    let point = |i: usize, j: usize| disc.on_cut(flat(i, j));
    let values: Vec<f32> = (0..=cells)
        .flat_map(|j| (0..=cells).map(move |i| (i, j)))
        .map(|(i, j)| volume.sample_world(point(i, j)))
        .collect();
    let value = |i: usize, j: usize| values[j * (cells + 1) + i];
    let lift = volume.voxel_size();
    let mut band = Vec::new();
    for j in 0..cells {
        for i in 0..cells {
            if !disc.within((flat(i, j) + flat(i + 1, j + 1)) * 0.5) {
                continue;
            }
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let mut crossings = Vec::with_capacity(4);
            for edge in 0..4 {
                let (a, b) = (corners[edge], corners[(edge + 1) % 4]);
                let (da, db) = (value(a.0, a.1), value(b.0, b.1));
                if (da < 0.0) != (db < 0.0) {
                    let t = da / (da - db);
                    crossings.push(point(a.0, a.1).lerp(point(b.0, b.1), t));
                }
            }
            for [from, to] in crossings.as_chunks::<2>().0.iter().copied() {
                // Across the line in the surface: square to the line and to
                // the surface's normal there.
                let normal = volume.gradient_world((from + to) * 0.5).normalize_or(disc.normal);
                let across = normal.cross(to - from).normalize_or(disc.normal) * (width * 0.5);
                let up = normal * lift;
                band.push([
                    from - across + up,
                    to - across + up,
                    to + across + up,
                    from + across + up,
                ]);
            }
        }
    }
    band
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::app::PreferencesMessage;
    use crate::app::test_support::land_what_was_begun;
    use crate::app::{
        DocumentMessage, ExplodeMessage, KeySetting, Rail, Workspace, WorkspaceMessage,
    };
    use crate::message::{PointerButton, PointerEvent};
    use iced::Vector;

    const SIZE: Vector = Vector { x: 800.0, y: 600.0 };

    /// Set `disc` as the cut proposed on `body`, as a ring would.
    pub(in crate::app) fn set_proposal(app: &mut Hani, body: NodeId, disc: &Disc) {
        let ring = Ring {
            centre: disc.centre,
            normal: disc.normal,
            across: disc.normal.any_orthonormal_vector(),
            radius: disc.radius,
        };
        app.ring_cut.proposal = Some(Proposal {
            body,
            ring,
            disc: Some(disc.clone()),
            contour: Vec::new(),
            keys: Vec::new(),
            lifts: [0.0; POINTS],
            points: Vec::new(),
        });
    }

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    /// Transform, and Part taken up by its rail button: where the ring is
    /// since issue 270, piece 3c. Until then these tests took up the cut
    /// in Sculpt, which proposed the same ring.
    pub(in crate::app) fn take_up_part(app: &mut Hani) {
        app.page = None;
        update(app, Message::Workspace(WorkspaceMessage::Chosen(crate::app::Workspace::Transform)));
        update(app, Message::RailChosen(crate::app::Rail::Part));
        assert_eq!(app.tool, super::super::Tool::Part, "Part was not taken up: {}", app.status);
    }

    fn ring(app: &mut Hani, at: Vector, to: Vector) {
        update(
            app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: at,
                size: SIZE,
            }),
        );
        update(app, Message::Pointer(PointerEvent::Moved { position: to, size: SIZE }));
        update(app, Message::Frame);
        update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    }

    /// The ring is as wide on the screen as it is dragged, and its handles are
    /// one size, in perspective and orthographic, on a surface nearer than
    /// the target.
    #[test]
    fn a_ring_and_its_handles_are_their_size_on_the_screen_in_both_views() {
        for orthographic in [false, true] {
            let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
            take_up_part(&mut app);
            crate::app::test_support::ball_seen(&mut app, orthographic);
            let size = glam::Vec2::new(SIZE.x, SIZE.y);
            let shown = |app: &Hani, colour: [f32; 4], lines: bool| {
                let mut batch = hani_gpu::OverlayBatch::default();
                app.add_ring_preview(&mut batch);
                let from = if lines { &batch.lines } else { &batch.surfaces };
                from.iter()
                    .filter(|vertex| vertex.colour == colour)
                    .map(|vertex| app.camera.pixel_of(Vec3::from(vertex.position), size).unwrap())
                    .collect::<Vec<_>>()
            };
            let pointer = |app: &mut Hani, event| update(app, Message::Pointer(event));
            let at = Vector { x: 400.0, y: 300.0 };
            let (button, to) = (PointerButton::Left, Vector { x: 460.0, y: 300.0 });
            pointer(&mut app, PointerEvent::Pressed { button, position: at, size: SIZE });
            pointer(&mut app, PointerEvent::Moved { position: to, size: SIZE });
            update(&mut app, Message::Frame);
            let rim = shown(&app, RING, true);
            assert!(!rim.is_empty(), "no ring is drawn");
            for point in rim {
                let off = point.distance(glam::Vec2::new(at.x, at.y));
                assert!((off - 60.0).abs() < 1.0, "{off} px, orthographic {orthographic}");
            }
            pointer(&mut app, PointerEvent::Released { button });

            let (body, near) = (app.doc.active(), -app.camera.forward() * 30.0);
            let disc = Disc::round(near, Vec3::Y, 5.0);
            set_proposal(&mut app, body, &disc);
            let handles = shown(&app, HANDLE, false);
            assert!(!handles.is_empty(), "no handle is drawn");
            for triangle in handles.chunks(3) {
                let side = triangle[0].distance(triangle[1]).min(triangle[1].distance(triangle[2]));
                // Lifted toward the eye, which perspective draws a little larger.
                assert!((side - 2.0 * HANDLE_PX).abs() < 1.0, "{side} px, {orthographic}");
            }
        }
    }

    /// Part reads a drag as a ring unless told Line. A ring over the ball
    /// it opens with, small or wider than the ball, is round no part of it,
    /// proposes nothing, and says so. (The cut in Sculpt, until issue 270,
    /// piece 3c.)
    #[test]
    fn a_ring_over_a_lone_ball_proposes_nothing() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        take_up_part(&mut app);
        assert!(app.rings());
        let middle = Vector { x: 400.0, y: 300.0 };
        ring(&mut app, middle, Vector { x: 430.0, y: 300.0 });
        // A ring over the middle of the ball is round no part of it: the
        // ball's cross-section runs far past it.
        assert!(app.ring_cut.proposal.is_none(), "a ring inside the ball proposed a cut");
        assert!(app.status.contains("not round a part"), "{}", app.status);

        // Nor is a ring round the whole ball: a ball alone has no neck,
        // and halving it is the line cut's.
        ring(&mut app, middle, Vector { x: 790.0, y: 590.0 });
        assert!(app.ring_cut.proposal.is_none(), "a ring round a lone ball proposed a cut");

        // Told Line with Part in hand, it reads no ring. It was the cut put
        // down and then told Line until piece 3c; the way is set only with
        // Part in hand now (`the_way_is_part_s_alone`).
        update(&mut app, Message::Ring(RingMessage::Way(CutWay::Line)));
        assert!(!app.rings());
    }

    /// A body with an arm: a ring round the arm splits it off as a body of
    /// its own, the torso whole, in one undo.
    #[test]
    fn a_ring_round_an_arm_splits_it_off() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        let voxel = app.doc.voxel_size();
        // A ball for a body and a rod for an arm, as one shape.
        let mut figure = hani_core::Volume::new(voxel);
        figure.edit_box(Vec3::splat(-11.0), Vec3::new(26.0, 11.0, 11.0), move |position, _| {
            let ball = position.length() - 8.0;
            let along = (position.x - 14.0).abs() - 9.0;
            let round = Vec3::new(0.0, position.y, position.z).length() - 2.0;
            (ball.min(along.max(round)) / voxel)
                .clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
        });
        crate::app::test_support::with_field(&mut app, figure);
        take_up_part(&mut app);
        // The cut a ring round the arm proposes, set as if proposed: where
        // the arm is on the screen depends on the camera.
        let body = app.doc.active();
        let volume = app.doc.active_volume();
        let disc = volume
            .propose_cut(Vec3::new(16.0, 0.0, 2.0), -Vec3::Z, Vec3::Z, 4.0)
            .expect("a cut round the arm");
        assert!(
            disc.normal.dot(Vec3::X).abs() > 0.9,
            "the cut is not across the arm: {:?}",
            disc.normal
        );
        let band = contour(volume, &disc, 0.3);
        assert!(!band.is_empty(), "no band round the arm");
        set_proposal(&mut app, body, &disc);
        if let Some(proposal) = app.ring_cut.proposal.as_mut() {
            proposal.contour = band;
        }
        let mut batch = hani_gpu::OverlayBatch::default();
        app.add_ring_preview(&mut batch);
        assert!(!batch.surfaces.is_empty(), "the band was not drawn");
        drop(app.ring_cut_bar());
        the_dock_s_cut_is_the_bar_s(&app);
        update(&mut app, Message::Ring(RingMessage::Split));
        land_what_was_begun(&mut app);
        assert_eq!(app.doc.bodies().count(), 2, "{}", app.status);
        assert!(
            app.doc.active_volume().sample_world(Vec3::new(20.0, 0.0, 0.0)) < 0.0,
            "the arm is not the piece"
        );
        update(&mut app, Message::Undo);
        assert_eq!(app.doc.bodies().count(), 1);
    }

    /// The Tool tab's PART lays out each control the bar over the view
    /// does, as it stands: in a column, and not one of them left out. It
    /// was Sculpt's CUT (issue 270, piece 3a) until piece 3c.
    fn the_dock_s_cut_is_the_bar_s(app: &Hani) {
        let cut = app
            .tool_tab(crate::app::Workspace::Transform)
            .into_iter()
            .find_map(|block| match block {
                super::super::folds::Block::Panel(panel)
                    if panel.which == crate::app::PanelSection::Part =>
                {
                    Some(panel)
                }
                _ => None,
            })
            .expect("PART on the Tool tab with Part in hand");
        assert!(cut.open, "PART starts open");
        assert_eq!(cut.listed, Some(app.ring_cut_controls(true).len()), "PART is not the bar");
    }

    /// A body with an arm along X, as one shape, in an application with
    /// the cut tool in hand and a cut proposed square across the arm.
    fn armed_with_a_cut() -> Hani {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        let voxel = app.doc.voxel_size();
        let mut figure = hani_core::Volume::new(voxel);
        figure.edit_box(Vec3::splat(-11.0), Vec3::new(26.0, 11.0, 11.0), move |position, _| {
            let ball = position.length() - 8.0;
            let along = (position.x - 14.0).abs() - 9.0;
            let round = Vec3::new(0.0, position.y, position.z).length() - 2.0;
            (ball.min(along.max(round)) / voxel)
                .clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
        });
        crate::app::test_support::with_field(&mut app, figure);
        take_up_part(&mut app);
        let body = app.doc.active();
        set_proposal(&mut app, body, &Disc::round(Vec3::new(16.0, 0.0, 0.0), Vec3::X, 4.0));
        app.fit_the_ring();
        app
    }

    /// Stage 4: the points round the cut sit on the line it leaves; one
    /// dragged along the arm through the pointer raises the cut on that
    /// side, Split in two then leaves that side's sliver with the body and
    /// takes the other side's with the arm, and Flat puts it back.
    #[test]
    fn a_point_dragged_along_the_arm_bends_the_cut() {
        let mut app = armed_with_a_cut();
        app.viewport_size = Vec2::new(SIZE.x, SIZE.y);
        app.fit_the_ring();
        let proposal = app.ring_cut.proposal.clone().expect("a cut");
        assert_eq!(proposal.points.len(), POINTS, "a point round the arm is missing");
        let volume = app.doc.active_volume();
        for (_, at) in &proposal.points {
            assert!((at.x - 16.0).abs() < 0.2, "a point off the cut at {at}");
            assert!(volume.sample_world(*at).abs() < 0.5, "a point off the surface at {at}");
        }
        // The point facing the eye, so the ray along the arm from it meets
        // that side of the arm first.
        let eye = app.camera.eye();
        let centre = proposal.ring.centre;
        let (k, point) = *proposal
            .points
            .iter()
            .max_by(|a, b| {
                (a.1 - centre).dot(eye - centre).total_cmp(&(b.1 - centre).dot(eye - centre))
            })
            .expect("points");
        let target = point + Vec3::X * 1.5;
        let from = app.camera.pixel_of(point, app.viewport_size).expect("on screen");
        let to = app.camera.pixel_of(target, app.viewport_size).expect("on screen");
        update(
            &mut app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: Vector { x: from.x, y: from.y },
                size: SIZE,
            }),
        );
        update(
            &mut app,
            Message::Pointer(PointerEvent::Moved {
                position: Vector { x: to.x, y: to.y },
                size: SIZE,
            }),
        );
        update(&mut app, Message::Frame);
        update(&mut app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
        let bent = app.ring_cut.proposal.clone().expect("a cut");
        assert!((bent.lifts[k] - 1.5).abs() < 0.3, "the point's height is {}", bent.lifts[k]);
        let disc = bent.disc.clone().expect("the bent cut fits");
        assert!(disc.bend.is_some(), "the cut is not bent");
        let moved = bent.points.iter().find(|(at, _)| *at == k).expect("the point").1;
        assert!((moved.x - 17.5).abs() < 0.3, "the point is drawn at {moved}");

        // Flat puts it back, and a bend again is what is split.
        update(&mut app, Message::Ring(RingMessage::Flat));
        let flat = app.ring_cut.proposal.clone().expect("a cut");
        assert!(flat.lifts.iter().all(|lift| *lift == 0.0));
        assert!(flat.disc.as_ref().is_some_and(|disc| disc.bend.is_none()));
        app.ring_cut.proposal = Some(bent);

        // Just inside the arm, a little past the plane: on the raised side
        // that is the body's, on the opposite side the arm's.
        let inward = (centre - point).normalize() * 0.4;
        let raised = Vec3::new(16.6, 0.0, 0.0) + (point - centre).with_x(0.0) + inward;
        let level = Vec3::new(16.6, 0.0, 0.0) - (point - centre).with_x(0.0) - inward;
        update(&mut app, Message::Ring(RingMessage::Split));
        land_what_was_begun(&mut app);
        assert_eq!(app.doc.bodies().count(), 2, "{}", app.status);
        let arm = app.doc.active();
        let body = app.doc.bodies().map(|(id, _)| id).find(|id| *id != arm).expect("the body");
        let (arm, body) =
            (app.doc.volume(arm).expect("the arm"), app.doc.volume(body).expect("the body"));
        assert!(body.sample_world(raised) < 0.0, "the raised side went with the arm");
        assert!(arm.sample_world(level) < 0.0, "the level side stayed with the body");
    }

    /// After a split, Explode keeps the body where it is and moves the arm
    /// split off it. The piece's cached box is still the whole figure's,
    /// and read from that it was taken for the largest part and the body
    /// was pushed away instead (seen on the screen).
    #[test]
    fn explode_after_a_split_moves_the_piece_and_not_the_body() {
        let mut app = armed_with_a_cut();
        update(&mut app, Message::Ring(RingMessage::Split));
        land_what_was_begun(&mut app);
        assert_eq!(app.doc.bodies().count(), 2, "{}", app.status);
        let arm = app.doc.active();
        let body = app.doc.bodies().map(|(id, _)| id).find(|id| *id != arm).expect("the body");
        update(&mut app, Message::Explode(ExplodeMessage::Toggled));
        app.settle_explode();
        let spread = app.shared.spread_snapshot();
        let of = |id| spread.iter().find(|(at, _)| *at == id).map(|(_, offset)| *offset);
        assert_eq!(of(body), Some(Vec3::ZERO), "the body moved: {spread:?}");
        assert!(of(arm).is_some_and(|offset| offset.x > 0.0), "the arm did not: {spread:?}");
    }

    /// Drag a handle of the proposed cut by `by` pixels, through the
    /// pointer as a user does.
    fn drag_handle(app: &mut Hani, which: Handle, by: Vector) {
        let ring = app.ring_cut.proposal.as_ref().expect("a cut").ring;
        let at = app
            .camera
            .pixel_of(ring.handle(which), app.viewport_size)
            .expect("the handle is on the screen");
        let at = Vector { x: at.x, y: at.y };
        update(
            app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: at,
                size: SIZE,
            }),
        );
        update(app, Message::Pointer(PointerEvent::Moved { position: at + by, size: SIZE }));
        update(app, Message::Frame);
        update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    }

    /// The handles move the cut: the slide handle along its normal, the
    /// tilt handles turn it, the size handle widens it, each fitting the
    /// cut again; a press away from every handle is a new ring and leaves
    /// the cut alone until it is let go.
    #[test]
    fn the_handles_slide_turn_and_size_the_cut() {
        let mut app = armed_with_a_cut();
        app.viewport_size = Vec2::new(SIZE.x, SIZE.y);
        let before = app.ring_cut.proposal.as_ref().expect("a cut").ring;
        assert!(app.ring_cut.proposal.as_ref().is_some_and(|proposal| proposal.disc.is_some()));
        // Along the normal's way on the screen.
        let way = |app: &Hani, from: Vec3, to: Vec3| {
            let size = app.viewport_size;
            let a = app.camera.pixel_of(from, size).expect("on screen");
            let b = app.camera.pixel_of(to, size).expect("on screen");
            let d = (b - a).normalize_or_zero() * 30.0;
            Vector { x: d.x, y: d.y }
        };
        let push = way(&app, before.centre, before.centre + before.normal);
        drag_handle(&mut app, Handle::Slide, push);
        let slid = app.ring_cut.proposal.as_ref().expect("a cut").ring;
        let moved = (slid.centre - before.centre).dot(before.normal);
        assert!(moved > 0.5, "the slide handle moved the cut {moved} along its normal");
        assert!((slid.normal - before.normal).length() < 1e-4, "sliding turned it");

        let tilt = way(&app, slid.handle(Handle::Tilt), slid.handle(Handle::Tilt) + slid.normal);
        drag_handle(&mut app, Handle::Tilt, tilt);
        let tilted = app.ring_cut.proposal.as_ref().expect("a cut").ring;
        assert!(tilted.normal.dot(slid.normal) < 0.995, "the tilt handle did not turn the cut");
        assert!((tilted.normal.length() - 1.0).abs() < 1e-4);

        let grow =
            way(&app, tilted.handle(Handle::Size), tilted.handle(Handle::Size) - tilted.across);
        drag_handle(&mut app, Handle::Size, grow);
        let grown = app.ring_cut.proposal.as_ref().expect("a cut").ring;
        assert!(grown.radius > tilted.radius, "the size handle did not widen the cut");
        assert!(
            app.ring_cut.proposal.as_ref().is_some_and(|proposal| proposal.disc.is_some()),
            "it no longer fits"
        );
    }

    /// While a cut is proposed the rest is screened by the see-through
    /// setting, the piece's side kept; dropped, or with another tool, it is
    /// off.
    #[test]
    fn the_rest_is_see_through_while_a_cut_is_proposed() {
        let mut app = armed_with_a_cut();
        update(&mut app, Message::Ring(RingMessage::SeeThrough(0.4)));
        let view = app.shared.ghost_view();
        assert_eq!(view.amount, 0.4);
        let ring = app.ring_cut.proposal.as_ref().expect("a cut").ring;
        assert_eq!(view.plane[..3], ring.normal.to_array());
        // Bent below the plane on one side: none of the bent face screened.
        if let Some(proposal) = app.ring_cut.proposal.as_mut() {
            proposal.lifts[2] = -1.5;
        }
        app.refresh_overlay();
        let bent = app.shared.ghost_view();
        assert!(
            bent.plane[3] <= ring.normal.dot(ring.centre) - 1.5,
            "the bent face is screened: kept from {}",
            bent.plane[3]
        );
        update(&mut app, Message::Ring(RingMessage::Dropped));
        assert_eq!(app.shared.ghost_view().amount, 0.0, "dropped, the rest is still screened");
    }

    /// A cut turned so that it fits nothing is not split, and says so.
    #[test]
    fn a_cut_that_fits_nothing_is_not_split() {
        let mut app = armed_with_a_cut();
        let body = app.doc.active();
        // Lengthwise down the arm into the ball: it crosses the body too.
        set_proposal(&mut app, body, &Disc::round(Vec3::new(10.0, 0.0, 0.0), Vec3::Y, 4.0));
        app.fit_the_ring();
        assert!(app.ring_cut.proposal.as_ref().is_some_and(|proposal| proposal.disc.is_none()));
        drop(app.ring_cut_bar());
        the_dock_s_cut_is_the_bar_s(&app);
        update(&mut app, Message::Ring(RingMessage::Split));
        land_what_was_begun(&mut app);
        assert_eq!(app.doc.bodies().count(), 1);
        assert!(app.status.contains("not round a part"), "{}", app.status);
    }

    /// Keys are planned on a cut that fits; one dragged through the
    /// pointer moves across the cut face and stays on it; Part with pegs
    /// parts the arm off with a peg standing in its socket, one undo.
    /// What each step of fitting the ring costs, on the ball a session
    /// opens with. A measurement, not a claim: run by hand with
    /// `cargo test --release -p hani-app -- --ignored what_fitting_the_ring_costs --nocapture`.
    #[test]
    #[ignore = "a measurement, not a claim: run by hand"]
    fn what_fitting_the_ring_costs() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        app.viewport_size = Vec2::new(SIZE.x, SIZE.y);
        let body = app.doc.active();
        let ring = Ring {
            centre: Vec3::ZERO,
            normal: Vec3::X,
            across: Vec3::Y,
            radius: super::super::MODEL_RADIUS_MM * 1.1,
        };
        app.ring_cut.proposal = Some(Proposal {
            body,
            ring,
            disc: None,
            contour: Vec::new(),
            keys: Vec::new(),
            lifts: [0.0; POINTS],
            points: Vec::new(),
        });
        let volume = app.doc.volume(body).unwrap().duplicated(glam::IVec3::ZERO);
        let time = |name: &str, work: &mut dyn FnMut()| {
            let began = web_time::Instant::now();
            for _ in 0..5 {
                work();
            }
            eprintln!("{name}: {:.1} ms", began.elapsed().as_secs_f64() * 1000.0 / 5.0);
        };
        let disc = volume.fit_to_islands(&ring.disc()).expect("the ball is cut");
        time("fit_to_islands", &mut || drop(volume.fit_to_islands(&ring.disc())));
        time("rim_points", &mut || drop(rim_points(&volume, &disc, &ring)));
        time("contour", &mut || drop(contour(&volume, &disc, 0.5)));
        time("plan_keys", &mut || drop(volume.plan_keys(&disc, app.key_spec)));
        time("fit_the_ring", &mut || app.fit_the_ring());
        time("fit_the_ring, roughly", &mut || app.fit_the_ring_as(Fitting::Roughly));
    }

    /// While a point or a handle is dragged the cut is fitted roughly and
    /// without keys; let go, it is fitted exactly and its keys planned, the
    /// same as a cut that was never dragged.
    #[test]
    fn a_dragged_cut_is_rough_and_let_go_it_is_exact() {
        let mut app = armed_with_a_cut();
        app.key_spec = hani_core::part::KeySpec {
            radius_mm: 0.5,
            depth_mm: 1.0,
            clearance_mm: 0.1,
            wall_mm: 0.4,
            ..hani_core::part::KeySpec::peg()
        };
        app.fit_the_ring();
        let exact = app.ring_cut.proposal.clone().expect("a cut");
        assert!(!exact.keys.is_empty(), "no keys on the exact fit");

        app.fit_the_ring_as(Fitting::Roughly);
        let rough = app.ring_cut.proposal.clone().expect("a cut");
        assert!(rough.keys.is_empty(), "keys were planned on every move of a drag");
        assert!(rough.disc.is_some(), "the rough fit found nothing");

        // Let go of a point: exact again, keys and all.
        app.ring_cut.held = Some(Taken::Point(0));
        app.ring_released();
        let again = app.ring_cut.proposal.clone().expect("a cut");
        assert_eq!(again.keys, exact.keys, "let go, the keys are not the exact fit's");
        assert_eq!(
            again.disc.as_ref().map(|disc| disc.radius),
            exact.disc.as_ref().map(|disc| disc.radius),
            "let go, the cut is not the exact fit's"
        );
    }

    /// The proposed cut's pegs follow the settings in its bar: a bigger
    /// size plans bigger pegs, and Square square ones, without the cut
    /// being drawn again. Found by the maintainer on 2026-11-27: "I can't
    /// seem to scale the pegs in the ring cut or change their shape".
    #[test]
    fn the_proposed_pegs_follow_their_size_and_shape() {
        use hani_core::part::KeyShape;
        let mut app = armed_with_a_cut();
        app.key_spec = hani_core::part::KeySpec {
            radius_mm: 0.5,
            depth_mm: 1.0,
            clearance_mm: 0.1,
            wall_mm: 0.4,
            ..hani_core::part::KeySpec::peg()
        };
        app.fit_the_ring();
        let small = app.ring_cut.proposal.as_ref().expect("a cut").keys[0];
        drop(app.ring_cut_bar());
        the_dock_s_cut_is_the_bar_s(&app);
        update(&mut app, Message::KeySettingChanged(KeySetting::Radius(0.7)));
        let bigger = app.ring_cut.proposal.as_ref().expect("a cut").keys[0];
        assert!(
            bigger.radius_mm > small.radius_mm,
            "{} after {}",
            bigger.radius_mm,
            small.radius_mm
        );
        update(&mut app, Message::KeySettingChanged(KeySetting::Shape(KeyShape::Square)));
        let keys = &app.ring_cut.proposal.as_ref().expect("a cut").keys;
        assert!(!keys.is_empty() && keys.iter().all(|key| key.shape == KeyShape::Square));
    }

    #[test]
    fn part_with_pegs_keys_the_arm_to_the_body() {
        let mut app = armed_with_a_cut();
        app.viewport_size = Vec2::new(SIZE.x, SIZE.y);
        app.key_spec = hani_core::part::KeySpec {
            radius_mm: 0.6,
            depth_mm: 1.0,
            clearance_mm: 0.1,
            wall_mm: 0.4,
            ..hani_core::part::KeySpec::peg()
        };
        app.fit_the_ring();
        let proposal = app.ring_cut.proposal.clone().expect("a cut");
        assert!(!proposal.keys.is_empty(), "no key planned on the arm's face");
        let key = proposal.keys[0];

        // Drag the key a little across the face.
        let at = app.camera.pixel_of(key.centre, app.viewport_size).expect("on screen");
        let start = Vector { x: at.x, y: at.y };
        update(
            &mut app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: start,
                size: SIZE,
            }),
        );
        update(
            &mut app,
            Message::Pointer(PointerEvent::Moved {
                position: start + Vector { x: 0.0, y: 3.0 },
                size: SIZE,
            }),
        );
        update(&mut app, Message::Frame);
        update(&mut app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
        let moved = app.ring_cut.proposal.as_ref().expect("a cut").keys[0];
        let disc = app
            .ring_cut
            .proposal
            .as_ref()
            .and_then(|proposal| proposal.disc.clone())
            .expect("fits");
        assert!(moved.centre != key.centre, "the key did not move");
        assert!(
            disc.side(moved.centre).abs() < 1e-3 && disc.within(moved.centre),
            "it left the face"
        );

        update(&mut app, Message::Ring(RingMessage::Part));
        land_what_was_begun(&mut app);
        assert_eq!(app.doc.bodies().count(), 2, "{}", app.status);
        assert!(app.status.contains("keys"), "{}", app.status);
        let tip = moved.centre + moved.axis * (moved.depth_mm * 0.5);
        let solid_in = |app: &Hani| {
            app.doc.bodies().filter(|(_, volume)| volume.sample_world(tip) < 0.0).count()
        };
        assert_eq!(solid_in(&app), 1, "the peg's tip is in neither body, or in both");
        update(&mut app, Message::Undo);
        assert_eq!(app.doc.bodies().count(), 1);
    }

    /// What a split at a ring costs, and what a parting along a line
    /// costs, on the ball the application opens with and on the same ball
    /// at a quarter of the voxel, timed through the application. A
    /// measurement, run by hand:
    /// `cargo test --release -p hani-app -- --ignored what_a_split_costs --nocapture`.
    #[test]
    #[ignore = "a measurement, run by hand"]
    fn what_a_split_costs() {
        for voxel in [super::super::VOXEL_SIZE_MM, super::super::VOXEL_SIZE_MM / 4.0] {
            let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
            if voxel != super::super::VOXEL_SIZE_MM {
                crate::app::test_support::resampled_to(&mut app, voxel);
            }
            update(&mut app, Message::Frame);
            let body = app.doc.active();
            let disc = Disc::round(Vec3::new(0.1, 0.2, 0.3), Vec3::X, 40.0);
            set_proposal(&mut app, body, &disc);
            let started = web_time::Instant::now();
            update(&mut app, Message::Ring(RingMessage::Split));
            land_what_was_begun(&mut app);
            let split = started.elapsed().as_secs_f32() * 1000.0;
            assert_eq!(app.doc.bodies().count(), 2, "{}", app.status);
            let started = web_time::Instant::now();
            update(&mut app, Message::Frame);
            let frame = started.elapsed().as_secs_f32() * 1000.0;
            eprintln!(
                "voxel {voxel} mm, {} bricks: the split {split:.0} ms, the frame after it {frame:.0} ms",
                app.doc.bodies().map(|(_, volume)| volume.brick_count()).sum::<usize>()
            );
        }
    }

    /// The Cut button's tip in Sculpt and the Part button's in Transform,
    /// read before a cut, against what the cut then does to a body with an
    /// arm: the ring split at the arm (Part's alone), the line dragged
    /// across the middle, the same with Ctrl held, and the line dragged
    /// across the thin arm. Until issue 270, piece 3c, it was the Cut
    /// button's in Sculpt and in Print, with the ring in both; the claims
    /// held are the same, and Print's are Transform's now. A tip says something
    /// "goes" exactly when a point that was solid is solid in no body
    /// after, "two" exactly when the body is two, and "Ctrl" with Ctrl held
    /// exactly when the drag masked. Keys are counted from the status line:
    /// a cut that keys is one whose tip names keys, and a tip that names
    /// keys of a cut that laid none says where they go. The tip said "what
    /// is cut off goes" in Sculpt on the ring, which takes nothing away,
    /// and "with keys" in Print on the ring, whose Split in two keys
    /// nothing, and of a line across the arm, whose face is too small to
    /// key (found in review of pull request 337).
    #[test]
    fn the_cut_tip_says_what_the_cut_then_does() {
        use super::super::test_support::{press, release};
        #[derive(Debug, Clone, Copy, PartialEq)]
        enum Across {
            Middle,
            Arm,
        }
        // The keys the status line counts: "1 cut face, 0 keys; ..." from
        // a line's parting (`Hani::part_along`), none from a split.
        let keys_in = |status: &str| -> usize {
            status.find(" key").map_or(0, |at| {
                let count = status[..at].rsplit(' ').next().unwrap_or("");
                count.parse().unwrap_or_else(|_| panic!("no count of keys in {status:?}"))
            })
        };
        // Above and below the line, the arm beyond the ring and the torso
        // below, none of them on the line, where a parting's kerf is.
        let points = [
            Vec3::new(0.0, 5.0, 0.0),
            Vec3::new(0.0, -5.0, 0.0),
            Vec3::new(21.0, -1.5, 0.0),
            Vec3::new(-4.0, -6.0, 0.0),
        ];
        let (mut keyed, mut unkeyed_parts) = (0, 0);
        for workspace in [Workspace::Sculpt, Workspace::Transform] {
            for (way, control, across) in [
                (CutWay::Ring, false, Across::Middle),
                (CutWay::Line, false, Across::Middle),
                (CutWay::Line, true, Across::Middle),
                (CutWay::Line, false, Across::Arm),
            ] {
                // Sculpt's cut never rings.
                if workspace == Workspace::Sculpt && way == CutWay::Ring {
                    continue;
                }
                let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
                app.page = None;
                update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(workspace)));
                let voxel = app.doc.voxel_size();
                let mut figure = hani_core::Volume::new(voxel);
                figure.edit_box(
                    Vec3::splat(-11.0),
                    Vec3::new(26.0, 11.0, 11.0),
                    move |position, _| {
                        let ball = position.length() - 8.0;
                        let along = (position.x - 14.0).abs() - 9.0;
                        let round = Vec3::new(0.0, position.y, position.z).length() - 2.0;
                        (ball.min(along.max(round)) / voxel)
                            .clamp(hani_core::brick::INSIDE, hani_core::brick::OUTSIDE)
                    },
                );
                crate::app::test_support::with_field(&mut app, figure);
                let solid =
                    |app: &Hani, at: Vec3| app.doc.bodies().any(|(_, v)| v.sample_world(at) < 0.0);
                assert!(points.iter().all(|at| solid(&app, *at)), "the figure is not whole");

                let tip = if workspace == Workspace::Transform {
                    update(&mut app, Message::RailChosen(crate::app::Rail::Part));
                    update(&mut app, Message::Ring(RingMessage::Way(way)));
                    app.part_tip()
                } else {
                    update(&mut app, Message::ToolChanged(super::super::Tool::Cut));
                    assert!(!app.rings(), "Sculpt's cut rings");
                    app.cut_tip()
                };
                if way == CutWay::Ring {
                    let body = app.doc.active();
                    let disc = app
                        .doc
                        .active_volume()
                        .propose_cut(Vec3::new(16.0, 0.0, 2.0), -Vec3::Z, Vec3::Z, 4.0)
                        .expect("a cut round the arm");
                    set_proposal(&mut app, body, &disc);
                    update(&mut app, Message::Ring(RingMessage::Split));
                    land_what_was_begun(&mut app);
                } else {
                    // Looking straight down -Z at the figure's middle: a
                    // drag from left to right across the screen's middle,
                    // or from top to bottom across the arm at x 19, which
                    // is 4 mm across.
                    app.camera.target = Vec3::ZERO;
                    app.camera.yaw = 0.0;
                    app.camera.pitch = 0.0;
                    app.publish_camera();
                    let on_screen = |app: &Hani, at: Vec3| {
                        let clip = app.camera.view_projection(SIZE.x / SIZE.y) * at.extend(1.0);
                        Vector {
                            x: (clip.x / clip.w + 1.0) * 0.5 * SIZE.x,
                            y: (1.0 - clip.y / clip.w) * 0.5 * SIZE.y,
                        }
                    };
                    let (from, to) = match across {
                        Across::Middle => (Vec3::new(-10.5, 0.0, 0.0), Vec3::new(25.5, 0.0, 0.0)),
                        Across::Arm => (Vec3::new(19.0, 10.5, 0.0), Vec3::new(19.0, -10.5, 0.0)),
                    };
                    // By `on_pointer`, as the line's other tests drive it:
                    // through `update`, the way back to the gizmo after a
                    // part writes over the status the part wrote (issue 327).
                    let (from, to) = (on_screen(&app, from), on_screen(&app, to));
                    press(&mut app, from);
                    app.on_pointer(PointerEvent::Moved { position: to, size: SIZE });
                    app.control = control;
                    release(&mut app);
                    app.control = false;
                }

                let case = format!(
                    "{workspace:?}, {way:?}, ctrl {control}, {across:?}: {tip:?}, {:?}",
                    app.status
                );
                let took_away = points.iter().any(|at| !solid(&app, *at));
                let two = app.doc.bodies().count() == 2;
                let keys = keys_in(&app.status);
                assert!(
                    took_away || two || app.status.starts_with("masked"),
                    "nothing done: {case}"
                );
                assert_eq!(tip.contains("goes") && !control, took_away, "{case}");
                assert_eq!(tip.contains("two"), two, "{case}");
                if keys > 0 {
                    assert!(tip.contains("keys"), "keys laid that the tip does not name: {case}");
                    keyed += 1;
                } else if tip.contains("keys") {
                    assert!(
                        tip.contains("wide enough"),
                        "the tip names keys and none were laid: {case}"
                    );
                    unkeyed_parts += 1;
                }
                if control {
                    assert_eq!(tip.contains("Ctrl"), app.status.starts_with("masked"), "{case}");
                }
            }
        }
        // Part's line across the ball keys, with Ctrl and without; across
        // the arm it parts with none.
        assert_eq!((keyed, unkeyed_parts), (2, 1));
    }

    /// A ring proposed is dropped by a change of workspace, to each of the
    /// others: no undo entry, the body as it was, nothing screened, and no
    /// ring when Transform is opened again and Part taken up again
    /// (issue 270, piece 3c, the lead's fifth decision).
    #[test]
    fn a_change_of_workspace_drops_a_ring_proposed() {
        for to in [Workspace::Sculpt, Workspace::Paint, Workspace::Print] {
            let mut app = armed_with_a_cut();
            update(&mut app, Message::Ring(RingMessage::SeeThrough(0.4)));
            assert!(app.ring_cut.proposal.is_some(), "no ring proposed to drop");
            assert_eq!(app.shared.ghost_view().amount, 0.4, "the ring screens nothing");
            let undo = app.history.stats();
            let bricks = app.doc.active_volume().brick_count();
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(to)));
            assert!(app.ring_cut.proposal.is_none(), "{to:?} kept the ring proposed");
            assert!(app.ring_cut.press.is_none(), "{to:?} kept a ring's press");
            assert_eq!(app.shared.ghost_view().amount, 0.0, "{to:?} left the rest screened");
            assert_eq!(app.history.stats(), undo, "{to:?} wrote to the history");
            assert_eq!(app.doc.bodies().count(), 1, "{to:?} parted the body");
            assert_eq!(app.doc.active_volume().brick_count(), bricks);
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
            assert_eq!(app.tool, super::super::Tool::Part, "Part was not taken up again");
            assert!(app.ring_cut.proposal.is_none(), "the ring came back from {to:?}");
            let mut batch = hani_gpu::OverlayBatch::default();
            app.add_ring_preview(&mut batch);
            assert!(batch.surfaces.is_empty(), "a ring is drawn back from {to:?}");
        }
    }

    /// A ring half drawn when a card opens is dropped: no press, nothing
    /// drawn, and its release proposes nothing. A cut already proposed
    /// stays, its point let go where it was dragged to (issue 583).
    #[test]
    fn a_card_drops_a_ring_half_drawn_and_keeps_one_proposed() {
        let pointer = |app: &mut Hani, event| update(app, Message::Pointer(event));
        let button = PointerButton::Left;
        let drag = |app: &mut Hani, from: Vec2, to: Vec2| {
            let position = |at: Vec2| Vector::new(at.x, at.y);
            pointer(app, PointerEvent::Pressed { button, position: position(from), size: SIZE });
            pointer(app, PointerEvent::Moved { position: position(to), size: SIZE });
            update(app, Message::Frame);
        };
        // What the renderer was last handed, and not what would be built.
        let drawn = |app: &Hani| app.shared.overlay_snapshot().lines.len();
        let under_a_card = |app: &mut Hani| {
            update(app, Message::Preferences(PreferencesMessage::Opened));
            assert!(app.drag.is_none(), "still held under the card");
            assert!(app.ring_cut.press.is_none(), "the press was kept");
            assert!(app.ring_cut.held.is_none(), "the point was kept in hand");
            assert_eq!(app.ring_cut.radius_px, 0.0);
            pointer(app, PointerEvent::Released { button });
            assert_eq!(app.doc.bodies().count(), 1);
            assert_eq!(app.history.stats().undo_entries, 0);
        };

        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        take_up_part(&mut app);
        let middle = Vec2::new(SIZE.x / 2.0, SIZE.y / 2.0);
        app.refresh_overlay();
        let without = drawn(&app);
        drag(&mut app, middle, middle + Vec2::X * 60.0);
        assert!(app.ring_cut.press.is_some(), "no ring under way: {}", app.status);
        assert!(drawn(&app) > without, "the ring under way is not drawn");
        under_a_card(&mut app);
        assert_eq!(drawn(&app), without, "the ring half drawn is still on the screen");
        assert!(app.ring_cut.proposal.is_none(), "a ring half drawn proposed a cut");

        // A point of a cut proposed, dragged along the arm: as its release
        // leaves it.
        let dragged = || {
            let mut app = armed_with_a_cut();
            app.viewport_size = Vec2::new(SIZE.x, SIZE.y);
            app.fit_the_ring();
            let proposal = app.ring_cut.proposal.clone().expect("a cut");
            let towards = app.camera.eye() - proposal.ring.centre;
            let facing = |at: Vec3| (at - proposal.ring.centre).dot(towards);
            let points = proposal.points.iter();
            let (_, point) =
                points.max_by(|a, b| facing(a.1).total_cmp(&facing(b.1))).expect("one");
            let pixel = |at: Vec3| app.camera.pixel_of(at, app.viewport_size).expect("seen");
            let (from, to) = (pixel(*point), pixel(*point + Vec3::X * 1.5));
            drag(&mut app, from, to);
            assert!(app.ring_cut.held.is_some(), "no point was taken");
            app
        };
        let mut let_go = dragged();
        pointer(&mut let_go, PointerEvent::Released { button });
        let mut app = dragged();
        under_a_card(&mut app);
        let lifts = |app: &Hani| app.ring_cut.proposal.as_ref().expect("a cut").lifts;
        assert!(lifts(&app).iter().any(|lift| lift.abs() > 1.0), "the point was not raised");
        assert_eq!(lifts(&app), lifts(&let_go), "not where its release leaves it");
    }

    /// A second button during a ring's drag does nothing, as during a line
    /// of the cut: the first one's release still proposes the ring. It took
    /// the drag, and the ring stayed drawn with its press kept.
    #[test]
    fn a_second_button_during_a_ring_is_ignored() {
        let middle = Vector::new(SIZE.x / 2.0, SIZE.y / 2.0);
        let run = |second: bool| {
            let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
            take_up_part(&mut app);
            let pointer = |app: &mut Hani, event| update(app, Message::Pointer(event));
            let pressed = |button| PointerEvent::Pressed { button, position: middle, size: SIZE };
            let to = |x: f32| PointerEvent::Moved {
                position: Vector::new(middle.x + x, middle.y),
                size: SIZE,
            };
            pointer(&mut app, pressed(PointerButton::Left));
            pointer(&mut app, to(60.0));
            assert!(app.ring_cut.press.is_some(), "no ring under way: {}", app.status);
            let view = app.camera.yaw;
            if second {
                pointer(&mut app, pressed(PointerButton::Right));
                pointer(&mut app, to(90.0));
                pointer(&mut app, PointerEvent::Released { button: PointerButton::Right });
                assert!(app.ring_cut.press.is_some(), "the second button took the ring");
            }
            pointer(&mut app, to(300.0));
            pointer(&mut app, PointerEvent::Released { button: PointerButton::Left });
            assert!(app.drag.is_none() && app.ring_cut.press.is_none());
            assert_eq!(app.camera.yaw, view, "the second button turned the view");
            (app.status.clone(), app.ring_cut.proposal.is_some())
        };
        assert_eq!(run(true), run(false));
    }

    /// Part put down for another tool puts its ring down with it, as a
    /// change of workspace does: the gizmo, Place or Measure taken up, then
    /// Part again, and no cut is proposed or drawn (the review of pull
    /// request 352, T2). It was kept, and Part taken up again offered
    /// *Split in two* on it.
    #[test]
    fn putting_part_down_drops_the_ring_proposed() {
        for other in [Rail::Transform, Rail::Place, Rail::Measure] {
            let mut app = armed_with_a_cut();
            assert!(app.ring_cut.proposal.is_some(), "no ring proposed to drop");
            let undo = app.history.stats();
            update(&mut app, Message::RailChosen(other));
            assert_ne!(app.tool, super::super::Tool::Part, "{other:?} left Part in hand");
            assert!(app.ring_cut.proposal.is_none(), "{other:?} kept the ring proposed");
            update(&mut app, Message::RailChosen(Rail::Part));
            assert_eq!(app.tool, super::super::Tool::Part, "Part was not taken up again");
            assert!(app.ring_cut.proposal.is_none(), "the ring came back after {other:?}");
            let mut batch = hani_gpu::OverlayBatch::default();
            app.add_ring_preview(&mut batch);
            assert!(batch.surfaces.is_empty(), "a ring is drawn back after {other:?}");
            assert_eq!(app.history.stats(), undo, "{other:?} wrote to the history");
            assert_eq!(app.doc.bodies().count(), 1, "{other:?} parted the body");
        }
    }

    /// Escape is for the menu, then for the ring, and then for Part.
    #[test]
    fn escape_puts_the_ring_down_after_a_menu_and_before_part() {
        let mut app = armed_with_a_cut();
        app.menu = Some(crate::app::OpenMenu::Palette(glam::Vec2::new(300.0, 200.0)));
        let state = |app: &Hani| (app.menu.is_some(), app.ring_cut.proposal.is_some(), app.tool);
        assert_eq!(state(&app), (true, true, crate::app::Tool::Part));
        for next in [(false, true, crate::app::Tool::Part), (false, false, crate::app::Tool::Part)]
        {
            crate::app::test_support::escape(&mut app);
            assert_eq!(state(&app), next);
        }
        crate::app::test_support::escape(&mut app);
        assert_ne!(app.tool, crate::app::Tool::Part);
    }

    /// A new working size leaves the body elsewhere than under the ring,
    /// which is in millimetres (issue 769).
    #[test]
    fn a_new_working_size_drops_the_ring_proposed() {
        let mut app = armed_with_a_cut();
        assert!(app.ring_cut.proposal.is_some(), "no ring proposed to drop");
        app.set_working_size(20.0);
        assert!(app.status.starts_with("working size"), "{}", app.status);
        assert!(app.ring_cut.proposal.is_none(), "the ring stayed where the body was");
    }

    /// The model turned leaves the body elsewhere than under the ring too.
    #[test]
    fn a_turn_of_the_model_drops_the_ring_proposed() {
        let mut app = armed_with_a_cut();
        let up = hani_core::AxisRotation::taking(hani_core::Facing::Front, hani_core::Facing::Up);
        app.orient(up);
        assert!(app.status.starts_with("turned the model"), "{}", app.status);
        assert!(app.ring_cut.proposal.is_none(), "the ring stayed where the body was");
    }

    /// A new document puts the ring down: a cut proposed on a body of the
    /// document that went is not kept over the new one (the review of pull
    /// request 352, T1). It was, and *Split in two* on it was refused with
    /// "the ring does not go all the way round".
    #[test]
    fn a_new_document_drops_the_ring_proposed() {
        let mut app = armed_with_a_cut();
        assert!(app.ring_cut.proposal.is_some(), "no ring proposed to drop");
        update(&mut app, Message::Document(DocumentMessage::NewSculpt));
        assert!(app.ring_cut.proposal.is_none(), "a new document kept the ring proposed");
        assert!(app.ring_cut.press.is_none(), "a new document kept a ring's press");
        let mut batch = hani_gpu::OverlayBatch::default();
        app.add_ring_preview(&mut batch);
        assert!(batch.surfaces.is_empty(), "a ring is drawn over the new document");
    }

    /// Part's ring under way, and a key pressed before the release that
    /// puts Part down (W for the gizmo, C for Part again): nothing carved,
    /// nothing parted, no undo entry, the drag closed, its press let go and
    /// no cut proposed. The reviewer's probe of pull request 352 (H1), kept:
    /// the release asked the tool in hand then, which was no longer Part,
    /// and carved the body, solid 625 to 312, leaving the ring's press set.
    #[test]
    fn a_key_during_a_ring_s_drag_carves_nothing() {
        for character in ["w", "c"] {
            let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
            take_up_part(&mut app);
            app.camera.yaw = 0.0;
            app.camera.pitch = 0.0;
            app.publish_camera();
            assert!(app.rings());
            let solid = |app: &Hani| {
                let mut solid = 0;
                for x in -12..=12 {
                    for y in -12..=12 {
                        let at = Vec3::new(x as f32, y as f32, 0.0);
                        if app.doc.bodies().any(|(_, volume)| volume.sample_world(at) < 0.0) {
                            solid += 1;
                        }
                    }
                }
                solid
            };
            let before = solid(&app);
            let undo = app.history.stats();
            let middle = Vector::new(SIZE.x / 2.0, SIZE.y / 2.0);
            update(
                &mut app,
                Message::Pointer(PointerEvent::Pressed {
                    button: PointerButton::Left,
                    position: middle,
                    size: SIZE,
                }),
            );
            for to in [
                Vector::new(middle.x + 60.0, middle.y),
                Vector::new(middle.x + 300.0, middle.y + 10.0),
            ] {
                update(
                    &mut app,
                    Message::Pointer(PointerEvent::Moved { position: to, size: SIZE }),
                );
            }
            assert!(app.ring_cut.press.is_some(), "{character}: no ring under way");
            update(
                &mut app,
                Message::KeyPressed {
                    key: iced::keyboard::Key::Character(character.into()),
                    modifiers: iced::keyboard::Modifiers::default(),
                },
            );
            update(
                &mut app,
                Message::Pointer(PointerEvent::Released { button: PointerButton::Left }),
            );
            assert_eq!(solid(&app), before, "{character}: the ring's drag carved");
            assert_eq!(app.doc.bodies().count(), 1, "{character}: the ring's drag parted");
            assert_eq!(app.history.stats(), undo, "{character}: wrote to the history");
            assert!(app.drag.is_none(), "{character}: the drag is still open");
            assert!(!app.sketch.sketcher.is_up(), "{character}: a line is still drawn");
            assert!(app.ring_cut.press.is_none(), "{character}: the ring's press is still set");
            assert!(app.ring_cut.proposal.is_none(), "{character}: a cut is proposed");
        }
    }

    /// The way is Part's alone: a message to set it with anything else in
    /// hand changes nothing, so that Sculpt's cut cannot leave Part unable
    /// to ring when Transform is next opened; and what Part was set to is
    /// kept from one visit to Transform to the next (issue 270, piece 3c).
    #[test]
    fn the_way_is_part_s_alone() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        app.page = None;
        update(&mut app, Message::ToolChanged(super::super::Tool::Cut));
        assert_eq!(app.tool, super::super::Tool::Cut);
        update(&mut app, Message::Ring(RingMessage::Way(CutWay::Line)));
        assert_eq!(app.ring_cut.way, CutWay::Ring, "Sculpt's cut set Part's way");
        assert!(!app.rings(), "Sculpt's cut rings");
        take_up_part(&mut app);
        assert!(app.rings(), "Part does not ring after Sculpt's cut");
        update(&mut app, Message::Ring(RingMessage::Way(CutWay::Line)));
        assert!(!app.rings(), "Part was not set to Line");
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
        update(&mut app, Message::Ring(RingMessage::Way(CutWay::Ring)));
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        assert_eq!(app.tool, super::super::Tool::Part);
        assert_eq!(app.ring_cut.way, CutWay::Line, "Part's way was not kept");
    }

    /// The bar and PART are one wiring, and the bar has no number of the
    /// key's: with a ring proposed and not bent, the way, *See-through*,
    /// *Split in two*, *Part with pegs* and *Drop*, five, in both. The
    /// pegs' shape and size were on the bar too, and the size under the
    /// draft key `ring.peg` beside PARTING KEYS' `key.radius`; they are
    /// PARTING KEY's alone.
    #[test]
    fn part_s_bar_has_no_number_of_the_key_s() {
        let app = armed_with_a_cut();
        assert!(app.ring_cut.proposal.is_some());
        assert_eq!(app.ring_cut_controls(true).len(), 5, "the bar is not what PART says");
        assert_eq!(app.ring_cut_controls(false).len(), 5);
    }
}
