// SPDX-License-Identifier: AGPL-3.0-only

//! The airbrush touch, and the brush sizes of the Paint mode. Stage 3 of
//! `docs/PAINT-RACK.md`, section 5; the spray itself is
//! [`hani_core::paint::spray`].
//!
//! The airbrush sprays every frame the button is held, at the pointer,
//! along the view: paint builds where it dwells. How much a second is its
//! flow, times the pen's pressure. The spot is the brush's radius where
//! the surface is as far from the camera as what the camera turns about,
//! and wider further away, as an airbrush held back sprays wider; in an
//! orthographic view it is the brush's radius everywhere. *Size from
//! pressure* sizes it as it sizes every brush, the ring is as big as the spot
//! at full pressure, and it is mirrored as they are (issue 448).
//!
//! The sizes are radii in millimetres a painter knows by their brush:
//! five for a brush, and the drybrush's own three.

use crate::ui::Spec;
use hani_core::paint::spray::{Puff, Spray};
use hani_core::{Brush, BrushDirection};
use web_time::Instant;

use glam::{Vec2, Vec3};
use iced::Element;
use iced::widget::{checkbox, column};

use super::paint_hand::PaintHand;
use super::{Hani, MIRROR_CENTRE};
use crate::app::{BrushMessage, PaintTouch};
use crate::message::Message;
use crate::theme;

/// The brush sizes, by name and radius in millimetres.
pub(super) const SIZES: [(&str, f32); 5] =
    [("Detail", 0.3), ("Fine", 0.6), ("Standard", 1.2), ("Base", 2.5), ("Large", 5.0)];

/// The drybrush's sizes.
pub(super) const DRY_SIZES: [(&str, f32); 3] = [("Small", 1.5), ("Medium", 3.0), ("Large", 6.0)];

/// How much of a full coat a second of spray lays at the middle of the
/// spot, at most and at first.
pub(super) const FLOW_SPEC: Spec = Spec::share(0.1..=4.0).unit(" /s");
const FIRST_FLOW: f32 = 1.0;

/// A wait longer than this between two sprays is sprayed as this long: a
/// stall should not flood the spot.
const LONGEST_WAIT_S: f32 = 0.25;

/// The most sprays one move of the pointer is shared out into.
const MOST_STEPS: usize = 16;

/// How much wider or narrower distance may make the spot.
const SPREAD: std::ops::RangeInclusive<f32> = 0.25..=4.0;

/// The airbrush's settings, and where it is held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct AirbrushState {
    pub flow: f32,
    pub overspray: bool,
    /// The pointer while the button is held, and which way.
    held: Option<(Vec2, BrushDirection)>,
    /// When it last sprayed.
    last: Option<Instant>,
    /// A move has sprayed since the last frame.
    moved: bool,
}

impl Default for AirbrushState {
    fn default() -> Self {
        Self { flow: FIRST_FLOW, overspray: true, held: None, last: None, moved: false }
    }
}

impl AirbrushState {
    /// Whether it is held, and so sprays by the frame though the pointer
    /// is still: one of the reasons for frames (`app/redraw.rs`).
    pub(super) fn is_held(&self) -> bool {
        self.held.is_some()
    }
}

/// A change to the airbrush.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AirbrushMessage {
    /// How much of a coat a second lays at the middle of the spot.
    Flow(f32),
    Overspray(bool),
}

impl Hani {
    pub(super) fn airbrush_changed(&mut self, message: AirbrushMessage) {
        match message {
            AirbrushMessage::Flow(flow) => {
                self.painting.airbrush.flow = FLOW_SPEC.held(flow);
            }
            AirbrushMessage::Overspray(on) => self.painting.airbrush.overspray = on,
        }
    }

    /// Whether a drag of the paint brush is the airbrush's.
    pub(super) fn airbrushing(&self) -> bool {
        self.stroke_touch() == PaintTouch::Airbrush
    }

    /// A press or a move of the airbrush: spray where it is now for the
    /// time since it last sprayed, so a sweep lays a line however few
    /// frames it crosses. A press sprays a sixtieth of a second, so a
    /// click leaves a mark.
    ///
    /// Between two moves further apart than half a spot, the time is
    /// shared out along the way: the pointer's events come further apart
    /// than a spot is wide on a quick sweep, and sprayed only at each it
    /// left a row of dots. Seen on a screen.
    pub(super) fn airbrush_to(&mut self, pixel: Vec2, direction: BrushDirection, start: bool) {
        self.arm_recorder();
        self.painting.airbrush.moved = true;
        let was = self.painting.airbrush.held.map(|(at, _)| at).filter(|_| !start);
        if start {
            self.painting.airbrush.held = Some((pixel, direction));
            self.spray_for(1.0 / 60.0);
            return;
        }
        let seconds = self.since_the_last_spray();
        let from = was.unwrap_or(pixel);
        let brush = self.studio.sized(self.effective_brush(), self.pen_pressure());
        let half_spot = |at: Vec3| (self.spot_at(&brush, at).radius * 0.5).max(1e-3);
        // Where one end is off the body, by what a pixel is at the other; and
        // where both are, at what the view turns about, for a sweep across
        // the whole of it.
        let spots = match (self.surface_under(from), self.surface_under(pixel)) {
            (Some(from), Some(to)) => from.distance(to) / half_spot(from).min(half_spot(to)),
            (one, other) => {
                let at = one.or(other).unwrap_or(self.camera.target);
                let moved = from.distance(pixel);
                moved * self.camera.world_per_pixel(at, self.viewport_size.y) / half_spot(at)
            }
        };
        let steps = (spots.ceil() as usize).clamp(1, MOST_STEPS);
        self.painting.airbrush.held = Some((pixel, direction));
        let way = (0..steps).map(|step| from.lerp(pixel, (step + 1) as f32 / steps as f32));
        self.spray_along(way, direction, seconds);
    }

    /// A frame while the airbrush is held: spray for the time since it last
    /// sprayed. Let go, it is put down.
    pub(super) fn airbrush_frame(&mut self) {
        if self.painting.airbrush.held.is_none() {
            return;
        }
        if self.drag.is_none() || !self.airbrushing() {
            self.painting.airbrush.held = None;
            self.painting.airbrush.last = None;
            self.painting.airbrush.moved = false;
            return;
        }
        // A move has sprayed in this frame: what little time has gone since
        // is the next spray's, and not a whole pass for next to no paint.
        if std::mem::take(&mut self.painting.airbrush.moved) {
            return;
        }
        let seconds = self.since_the_last_spray();
        self.spray_for(seconds);
    }

    /// Seconds since the airbrush last sprayed, no more than a stall's
    /// worth; and now is when it last did.
    fn since_the_last_spray(&mut self) -> f32 {
        let now = Instant::now();
        let seconds =
            self.painting.airbrush.last.map_or(0.0, |last| now.duration_since(last).as_secs_f32());
        self.painting.airbrush.last = Some(now);
        seconds.min(LONGEST_WAIT_S)
    }

    /// Spray where the airbrush is held for `seconds`.
    pub(super) fn spray_for(&mut self, seconds: f32) {
        if self.painting.airbrush.last.is_none() {
            self.painting.airbrush.last = Some(Instant::now());
        }
        if let Some((pixel, direction)) = self.painting.airbrush.held {
            self.spray_along(std::iter::once(pixel), direction, seconds);
        }
    }

    /// Spray for `seconds`, shared out over the points of `way`, in one pass
    /// and with one remesh. A point off the model takes its share with it.
    fn spray_along(
        &mut self,
        way: impl ExactSizeIterator<Item = Vec2>,
        direction: BrushDirection,
        seconds: f32,
    ) {
        let pressure = self.pen_pressure();
        let PaintHand { brush, pigment, symmetry } = self.paint_hand(direction, pressure);
        let spray =
            Spray { pigment, radius: brush.radius, overspray: self.painting.airbrush.overspray };
        let amount = self.painting.airbrush.flow * pressure * seconds / way.len() as f32;
        let puffs: Vec<Puff> = way
            .filter_map(|pixel| {
                let at = self.surface_under(pixel)?;
                let (_, direction) = self.ray_through(pixel);
                Some(Puff { at, direction, spread: self.spray_spread(at), amount })
            })
            .collect();
        if puffs.is_empty() {
            return;
        }
        self.doc.active_volume_mut().spray(&puffs, &spray, symmetry, MIRROR_CENTRE);
        self.remesh_dirty();
    }

    /// `brush` as big as the airbrush sprays with it at `at`.
    pub(super) fn spot_at(&self, brush: &Brush, at: Vec3) -> Brush {
        Brush { radius: brush.radius * self.spray_spread(at), ..*brush }
    }

    /// How much wider the spray is at `at` than at the view's target: as
    /// much as it is further from the viewer. An orthographic view has no
    /// viewer to be further from, and the spray is the size set everywhere
    /// (issue 418).
    fn spray_spread(&self, at: Vec3) -> f32 {
        // The size of a pixel grows with the depth in the one view and not
        // in the other, and how high the view is goes out of the ratio.
        let (here, target) = (
            self.camera.world_per_pixel(at, 1.0),
            self.camera.world_per_pixel(self.camera.target, 1.0),
        );
        (here / target.max(f32::MIN_POSITIVE)).clamp(*SPREAD.start(), *SPREAD.end())
    }

    /// The airbrush's own settings, under the touches.
    pub(super) fn airbrush_settings(&self) -> Element<'_, Message> {
        let airbrush = self.painting.airbrush;
        column![
            crate::ui::number(
                &self.drafts,
                "airbrush.flow",
                "Flow",
                airbrush.flow,
                FLOW_SPEC,
                |flow| Message::Airbrush(AirbrushMessage::Flow(flow)),
            )
            .tip("Coats a second at the middle of the spot"),
            checkbox(airbrush.overspray)
                .label("Overspray")
                .on_toggle(|on| Message::Airbrush(AirbrushMessage::Overspray(on)))
                .text_size(theme::LABEL_SIZE),
        ]
        .spacing(theme::S2)
        .into()
    }

    /// The brush sizes, or the drybrush's: one lit when the radius is it.
    /// Greyed with the radius, for a tool that does not read it (a Fill),
    /// saying `greyed`'s reason on hover.
    pub(super) fn paint_sizes(&self, greyed: Option<&'static str>) -> Element<'_, Message> {
        let sizes: &[(&str, f32)] =
            if self.catch.kind == PaintTouch::Drybrush { &DRY_SIZES } else { &SIZES };
        let radius = self.brush.radius;
        let lit = sizes.iter().position(|(_, size)| (size - radius).abs() < 1e-3);
        crate::ui::segmented_unless(
            sizes
                .iter()
                .enumerate()
                .map(|(at, (name, size))| (Some(at), *name, format!("{size} mm radius"))),
            lit,
            move |at| Message::Brush(BrushMessage::Radius(at.map_or(radius, |at| sizes[at].1))),
            greyed,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::coverage;
    use crate::app::{CoatsMessage, PaintTouchMessage};
    use crate::message::{PointerButton, PointerEvent};
    use iced::Vector;

    const SIZE: Vector = Vector { x: 800.0, y: 600.0 };
    const CENTRE: Vector = Vector { x: 400.0, y: 300.0 };

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn app() -> Hani {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Paint)));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Airbrush)));
        app
    }

    fn press(app: &mut Hani) {
        update(
            app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: CENTRE,
                size: SIZE,
            }),
        );
    }

    fn release(app: &mut Hani) {
        update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    }

    /// Held still, the airbrush lays more the longer it is held, the whole
    /// hold is one undo, and let go it lays no more.
    #[test]
    fn the_airbrush_builds_while_held_and_is_one_undo() {
        let mut app = app();
        press(&mut app);
        let first = coverage(&app);
        assert!(first > 0, "a press laid nothing");
        for _ in 0..10 {
            app.spray_for(0.016);
        }
        let held = coverage(&app);
        assert!(held > first * 3, "ten frames held laid {held} after {first}");
        release(&mut app);
        app.airbrush_frame();
        app.spray_for(0.016);
        assert_eq!(coverage(&app), held, "it sprayed after it was let go");
        update(&mut app, Message::Undo);
        assert_eq!(coverage(&app), 0, "the hold was not one undo");
    }

    /// A sweep lays a line, not a dot at each event of the pointer: the
    /// middle of a move far wider than the spot takes paint.
    #[test]
    fn a_sweep_lays_a_line() {
        let mut app = app();
        press(&mut app);
        std::thread::sleep(std::time::Duration::from_millis(60));
        let to = Vector { x: CENTRE.x + 160.0, y: CENTRE.y };
        update(&mut app, Message::Pointer(PointerEvent::Moved { position: to, size: SIZE }));
        release(&mut app);
        let middle = Vec2::new(CENTRE.x + 80.0, CENTRE.y);
        let at = app.surface_under(middle).expect("the ball is under the middle of the sweep");
        let voxel = (at / app.doc.voxel_size()).round().as_ivec3();
        let volume = app.doc.active_volume();
        let around = (-2..=2)
            .flat_map(|x| {
                (-2..=2).flat_map(move |y| (-2..=2).map(move |z| glam::IVec3::new(x, y, z)))
            })
            .map(|offset| u32::from(volume.paint().at(voxel + offset)[3]))
            .max()
            .unwrap_or(0);
        assert!(around > 0, "the middle of the sweep took no paint");
    }

    fn move_to(app: &mut Hani, position: Vector) {
        update(app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
        update(app, Message::Frame);
    }

    /// A frame that a move has sprayed in sprays no second time, and leaves
    /// the time gone since to the frame after it.
    #[test]
    fn a_move_and_its_frame_spray_once() {
        let mut app = app();
        press(&mut app);
        app.airbrush_to(Vec2::new(420.0, 300.0), BrushDirection::Add, false);
        let earlier = Instant::now().checked_sub(std::time::Duration::from_millis(50));
        app.painting.airbrush.last = earlier;
        let laid = coverage(&app);
        app.airbrush_frame();
        assert_eq!(laid, coverage(&app), "the move's own frame sprayed");
        assert_eq!(app.painting.airbrush.last, earlier, "and its time is lost");
        app.airbrush_frame();
        assert!(coverage(&app) > laid, "held still, it stopped");
    }

    /// A move that begins or ends off the model, or both, lays its line over
    /// what of the model it crosses.
    #[test]
    fn a_sweep_onto_off_and_across_the_model_lays_a_line() {
        let (left, right) = (Vector { x: 2.0, y: 300.0 }, Vector { x: 798.0, y: 300.0 });
        // Between the middle and the edge, a spot or more from both.
        let between = Vector { x: 500.0, y: 300.0 };
        for (from, to) in [(CENTRE, right), (right, CENTRE), (left, right)] {
            let mut app = app();
            press(&mut app);
            move_to(&mut app, from);
            let before = coverage(&app);
            // A tenth of a second since it last sprayed, whatever the machine.
            app.painting.airbrush.last =
                Instant::now().checked_sub(std::time::Duration::from_millis(100));
            move_to(&mut app, to);
            assert!(coverage(&app) > before, "from {from:?} to {to:?} nothing was sprayed");
            let at = app.surface_under(Vec2::new(between.x, between.y)).expect("the ball");
            let voxel = app.doc.voxel_size();
            let laid = crate::app::test_support::painted_cells(&app)
                .iter()
                .any(|(cell, _)| (cell.as_vec3() * voxel).distance(at) < voxel * 2.0);
            assert!(laid, "from {from:?} to {to:?} there is a gap");
        }
    }

    /// The pointer gone off the model, the airbrush sprays nothing, and come
    /// back it sprays again. It went on spraying where the pointer had last
    /// been on the model (issue 448).
    #[test]
    fn off_the_model_the_airbrush_sprays_nothing() {
        let mut app = app();
        press(&mut app);
        let off = Vector { x: 2.0, y: 2.0 };
        assert!(app.surface_under(Vec2::new(off.x, off.y)).is_none(), "the fixture");
        move_to(&mut app, off);
        let left = coverage(&app);
        app.spray_for(0.2);
        assert_eq!(coverage(&app), left, "it sprayed with the pointer off the model");
        move_to(&mut app, CENTRE);
        app.spray_for(0.2);
        assert!(coverage(&app) > left, "it did not spray again");
    }

    /// *Size from pressure* sizes the spot, and pressure is its flow as well
    /// (issue 448).
    #[test]
    fn pressure_sizes_the_spot_where_it_sizes_the_brush() {
        let sprayed = |share: f32, pressure: f32| {
            let mut app = app();
            app.studio.size_from_pressure = share;
            app.painting.airbrush.overspray = false;
            let pen = crate::tablet::PenState {
                in_proximity: true,
                pressure,
                ..crate::tablet::PenState::NONE
            };
            update(&mut app, Message::PenSample(pen));
            press(&mut app);
            update(&mut app, Message::PenSample(pen));
            app.spray_for(0.2);
            app
        };
        let cells = |app: &Hani| crate::app::test_support::covered_voxels(app);
        let (whole, sized) = (sprayed(0.0, 0.5), sprayed(1.0, 0.5));
        assert!(cells(&sized) > 0 && cells(&sized) * 2 < cells(&whole), "the spot was not sized");
        assert!(coverage(&sprayed(0.0, 1.0)) > coverage(&whole), "pressure is not the flow");
    }

    /// The ring is as big as the spot, which is narrower nearer than what the
    /// view turns about (issue 448).
    #[test]
    fn the_ring_is_the_size_of_the_spot() {
        let mut app = app();
        let ringed = |app: &mut Hani, touch: PaintTouch| {
            update(app, Message::PaintTouch(PaintTouchMessage::Chosen(touch)));
            move_to(app, CENTRE);
            let at = app.hover.expect("the pointer is over the ball");
            app.refresh_overlay();
            // Drawn into the buffer that is out, and taken back.
            let mut ring = hani_gpu::OverlayBatch::default();
            app.shared.swap_overlay(&mut ring);
            let across = |vertex: &hani_gpu::OverlayVertex| at.distance(vertex.position.into());
            (at, ring.lines.iter().map(across).fold(0.0, f32::max))
        };
        let (_, brush) = ringed(&mut app, PaintTouch::Loaded);
        let (at, spot) = ringed(&mut app, PaintTouch::Airbrush);
        let spread = app.spray_spread(at);
        assert!(spread < 0.95, "the fixture: {spread}");
        assert!((spot / brush - spread).abs() < 0.03, "{spot} of {brush}, at {spread}");
    }

    /// What a frame of the airbrush and a move of a loaded brush cost, by
    /// the brush's size. A measurement, run by hand in release: `cargo test
    /// --release -p hani-app -- --ignored what_painting_costs --nocapture`.
    #[test]
    #[ignore = "a measurement, not a claim: run by hand, in release"]
    fn what_painting_costs() {
        for radius in [2.0, 5.0, 10.0] {
            let mut app = app();
            update(&mut app, Message::Brush(BrushMessage::Radius(radius)));
            press(&mut app);
            let started = web_time::Instant::now();
            for _ in 0..10 {
                app.spray_for(0.016);
            }
            let spray = started.elapsed().as_secs_f64() * 100.0;
            release(&mut app);

            let mut app = app;
            if std::env::var_os("HANI_LAYERED").is_some() {
                update(&mut app, Message::Coats(crate::app::CoatsMessage::Spongechop));
                crate::app::test_support::settle_long_work(&mut app);
            }
            // A gloss varnish over all of it as well, so that the stack puts
            // a finish together beside the colour at every stamp.
            if std::env::var_os("HANI_VARNISHED").is_some() {
                update(
                    &mut app,
                    Message::Coats(CoatsMessage::Varnish(hani_core::paint::Finish::Gloss)),
                );
                update(&mut app, Message::Coats(CoatsMessage::VarnishCoat));
                update(&mut app, Message::Frame);
            }
            update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Loaded)));
            press(&mut app);
            let started = web_time::Instant::now();
            for step in 1..=10 {
                let to = Vector { x: CENTRE.x + step as f32 * 25.0, y: CENTRE.y };
                update(
                    &mut app,
                    Message::Pointer(PointerEvent::Moved { position: to, size: SIZE }),
                );
                // Moves are held until the next frame. See `pointer_in`.
                update(&mut app, Message::Frame);
            }
            let stroke = started.elapsed().as_secs_f64() * 100.0;
            release(&mut app);
            // And a quick sweep of the airbrush, mirrored, by its moves.
            update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Airbrush)));
            let body = app.doc.active();
            let _ = app.doc.set_symmetry_settings(body, hani_core::Symmetry::X);
            press(&mut app);
            let started = web_time::Instant::now();
            for step in 1..=10 {
                move_to(&mut app, Vector { x: CENTRE.x + step as f32 * 25.0, y: CENTRE.y });
            }
            let sweep = started.elapsed().as_secs_f64() * 100.0;
            release(&mut app);
            eprintln!(
                "radius {radius} mm: airbrush {spray:.1} ms a frame, brush {stroke:.1} ms a \
                 move, airbrush mirrored {sweep:.1} ms a move"
            );
        }
    }

    /// The sizes set the radius and light the one it is.
    #[test]
    fn the_sizes_set_the_radius() {
        let mut app = app();
        update(&mut app, Message::Brush(BrushMessage::Radius(SIZES[1].1)));
        assert_eq!(app.brush.radius, 0.6);
        drop(app.paint_sizes(None));
        update(&mut app, Message::Airbrush(AirbrushMessage::Flow(100.0)));
        assert_eq!(app.painting.airbrush.flow, FLOW_SPEC.most());
        drop(app.airbrush_settings());
    }
}
