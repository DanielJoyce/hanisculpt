// SPDX-License-Identifier: AGPL-3.0-only

//! The airbrush touch, and the brush sizes of the Paint mode. Stage 3 of
//! `docs/PAINT-RACK.md`, section 5; the spray itself is
//! [`hani_core::paint::spray`].
//!
//! The airbrush sprays every frame the button is held, at the pointer,
//! along the view: paint builds where it dwells. How much a second is its
//! flow, times the pen's pressure. The spot is the brush's radius where
//! the surface is as far from the camera as what the camera turns about,
//! and wider further away, as an airbrush held back sprays wider.
//!
//! The sizes are radii in millimetres a painter knows by their brush:
//! five for a brush, and the drybrush's own three.

use hani_core::BrushDirection;
use hani_core::paint::spray::Spray;
use web_time::Instant;

use glam::{Vec2, Vec3};
use iced::Element;
use iced::widget::{checkbox, column};

use super::Hani;
use crate::message::{AirbrushMessage, Message, PaintTouch};
use crate::theme;

/// The brush sizes, by name and radius in millimetres.
pub(super) const SIZES: [(&str, f32); 5] =
    [("Detail", 0.3), ("Fine", 0.6), ("Standard", 1.2), ("Base", 2.5), ("Large", 5.0)];

/// The drybrush's sizes.
pub(super) const DRY_SIZES: [(&str, f32); 3] = [("Small", 1.5), ("Medium", 3.0), ("Large", 6.0)];

/// How much of a full coat a second of spray lays at the middle of the
/// spot, at most and at first.
pub(super) const FLOW_RANGE: std::ops::RangeInclusive<f32> = 0.1..=4.0;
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
    /// Where the pointer was when it last sprayed.
    sprayed: Option<Vec2>,
    /// Whether a move has sprayed since the last frame, which then has
    /// nothing to spray: the time since is carried to the next spray.
    sprayed_by_a_move: bool,
    /// The seconds sprayed since it was taken up, for a test to hold the
    /// time laid to the time held.
    #[cfg(test)]
    seconds: f32,
    /// A clock of a test's own, moved on by [`AirbrushState::tick`], for a
    /// test or a measurement that drives frames faster than a clock would.
    #[cfg(test)]
    clock: Option<Instant>,
}

impl Default for AirbrushState {
    fn default() -> Self {
        Self {
            flow: FIRST_FLOW,
            overspray: true,
            held: None,
            last: None,
            sprayed: None,
            sprayed_by_a_move: false,
            #[cfg(test)]
            seconds: 0.0,
            #[cfg(test)]
            clock: None,
        }
    }
}

impl AirbrushState {
    /// Whether it is held, and so sprays by the frame though the pointer
    /// is still: one of the reasons for frames (`app/redraw.rs`).
    pub(super) fn is_held(&self) -> bool {
        self.held.is_some()
    }

    /// Move the airbrush's clock on by `seconds`: from then on it reads the
    /// time from this clock and not the machine's, so that a test or a
    /// measurement (`app/stroke_costs.rs`) sprays the same paint however
    /// long its frames take to work out.
    #[cfg(test)]
    pub(super) fn tick(&mut self, seconds: f32) {
        let now = self.clock.unwrap_or_else(Instant::now);
        self.clock = Some(now + std::time::Duration::from_secs_f32(seconds));
    }

    /// What the time is.
    fn now(&self) -> Instant {
        #[cfg(test)]
        if let Some(clock) = self.clock {
            return clock;
        }
        Instant::now()
    }
}

impl Hani {
    pub(super) fn airbrush_changed(&mut self, message: AirbrushMessage) {
        match message {
            AirbrushMessage::Flow(flow) => {
                self.painting.airbrush.flow = flow.clamp(*FLOW_RANGE.start(), *FLOW_RANGE.end());
            }
            AirbrushMessage::Overspray(on) => self.painting.airbrush.overspray = on,
        }
    }

    /// Whether a drag of the paint brush is the airbrush's.
    pub(super) fn airbrushing(&self) -> bool {
        self.touch.kind == PaintTouch::Airbrush
    }

    /// A press or a move of the airbrush. A press sprays a sixtieth of a
    /// second where it is, so a click leaves a mark.
    ///
    /// A move sprays only once it has carried the airbrush half a spot or
    /// more from where it last sprayed, and then along the way, the time
    /// since it last sprayed shared out between the steps: the pointer's
    /// events come further apart than a spot is wide on a quick sweep, and
    /// sprayed only at each it left a row of dots. Seen on a screen. A
    /// shorter move sprays nothing, and the frame sprays where it has
    /// come to for the time since ([`Hani::airbrush_frame`]).
    ///
    /// Until issue 240 every move sprayed where it was, however short, and
    /// the frame sprayed again: three sprays a frame on a sweep with a
    /// mouse that reports twice a frame, each a whole spot worked out, each
    /// remeshed. The time laid a second is the same either way, and so is
    /// how far apart a sweep's sprays may be; what is laid where differs
    /// by less than a move, which is not the same bits.
    pub(super) fn airbrush_to(&mut self, pixel: Vec2, direction: BrushDirection, start: bool) {
        self.arm_recorder();
        if start {
            self.painting.airbrush.held = Some((pixel, direction));
            self.painting.airbrush.sprayed = Some(pixel);
            self.spray_for(1.0 / 60.0);
            return;
        }
        self.painting.airbrush.held = Some((pixel, direction));
        let was = self.painting.airbrush.sprayed.unwrap_or(pixel);
        let steps = match (self.surface_under(was), self.surface_under(pixel)) {
            (Some(from), Some(to)) => {
                let half_spot = (self.brush.radius * 0.5).max(1e-3);
                let apart = from.distance(to) / half_spot;
                if apart < 1.0 {
                    return;
                }
                (apart.ceil() as usize).clamp(1, MOST_STEPS)
            }
            // Off the model at either end, where how far it came cannot be
            // measured: once, where it is.
            _ => 1,
        };
        let seconds = self.since_the_last_spray();
        // The steps' sprays, and then one remesh for all of them: each
        // step was remeshed on its own until issue 240, up to sixteen
        // times a move, for paint that only the last remesh is seen with.
        for step in 1..=steps {
            let along = step as f32 / steps as f32;
            self.painting.airbrush.held = Some((was.lerp(pixel, along), direction));
            self.spray_here(seconds / steps as f32);
        }
        self.painting.airbrush.sprayed = Some(pixel);
        self.painting.airbrush.sprayed_by_a_move = true;
        self.remesh_dirty();
    }

    /// A frame while the airbrush is held: spray where it is for the time
    /// since it last sprayed, unless a move of this frame has. Let go, it
    /// is put down.
    pub(super) fn airbrush_frame(&mut self) {
        if self.painting.airbrush.held.is_none() {
            return;
        }
        if self.drag.is_none() || !self.airbrushing() {
            self.painting.airbrush.held = None;
            self.painting.airbrush.last = None;
            self.painting.airbrush.sprayed = None;
            self.painting.airbrush.sprayed_by_a_move = false;
            return;
        }
        if std::mem::take(&mut self.painting.airbrush.sprayed_by_a_move) {
            return;
        }
        let seconds = self.since_the_last_spray();
        self.painting.airbrush.sprayed = self.painting.airbrush.held.map(|(at, _)| at);
        // Charged to the edit, as a move's spray is (`input.rs`).
        let timed = self.phases.enter(super::phases::Phase::Edit);
        self.spray_for(seconds);
        self.phases.leave(timed);
    }

    /// Seconds since the airbrush last sprayed, no more than a stall's
    /// worth; and now is when it last did.
    fn since_the_last_spray(&mut self) -> f32 {
        let now = self.painting.airbrush.now();
        let seconds =
            self.painting.airbrush.last.map_or(0.0, |last| now.duration_since(last).as_secs_f32());
        self.painting.airbrush.last = Some(now);
        seconds.min(LONGEST_WAIT_S)
    }

    /// Spray where the airbrush is held for `seconds`, and remesh what it
    /// laid on.
    pub(super) fn spray_for(&mut self, seconds: f32) {
        self.spray_here(seconds);
        self.remesh_dirty();
    }

    /// Spray where the airbrush is held for `seconds`, and leave what it
    /// laid on to be remeshed.
    fn spray_here(&mut self, seconds: f32) {
        if self.painting.airbrush.last.is_none() {
            self.painting.airbrush.last = Some(self.painting.airbrush.now());
        }
        let Some((pixel, direction)) = self.painting.airbrush.held else {
            return;
        };
        #[cfg(test)]
        {
            self.painting.airbrush.seconds += seconds;
        }
        let (origin, ray) = self.ray_through(pixel);
        let picking = self.phases.enter(super::phases::Phase::Pick);
        let hit = self.doc.pick_body(self.doc.active(), origin, ray, self.camera.far());
        self.phases.leave(picking);
        let Some(at) = hit.map(|hit| hit.position) else {
            return;
        };
        let away = at.distance(origin);
        let spread = (away / self.camera.distance.max(1e-3)).clamp(*SPREAD.start(), *SPREAD.end());
        let pressure = self.tablet.stamp_pressure(self.pressure_enabled, self.pressure_curve);
        let spray = Spray {
            pigment: self.pigment(direction),
            radius: self.brush.radius * spread,
            overspray: self.painting.airbrush.overspray,
        };
        let amount = self.painting.airbrush.flow * seconds * pressure;
        let ray: Vec3 = ray;
        self.doc.active_volume_mut().spray(at, ray, &spray, amount);
        // A spray is the airbrush's stamp, in the readout's count.
        self.phases.count(|frame| frame.stamps += 1);
    }

    /// The airbrush's own settings, under the touches.
    pub(super) fn airbrush_settings(&self) -> Element<'_, Message> {
        let airbrush = self.painting.airbrush;
        column![
            crate::ui::number(
                &self.drafts,
                "airbrush.flow",
                "Flow, coats a second",
                airbrush.flow,
                FLOW_RANGE,
                |flow| Message::Airbrush(AirbrushMessage::Flow(flow)),
            )
            .shown(format!("{:.2}", airbrush.flow)),
            checkbox(airbrush.overspray)
                .label("Overspray")
                .on_toggle(|on| Message::Airbrush(AirbrushMessage::Overspray(on)))
                .text_size(theme::LABEL_SIZE),
        ]
        .spacing(theme::S2)
        .into()
    }

    /// The brush sizes, or the drybrush's: one lit when the radius is it.
    pub(super) fn paint_sizes(&self) -> Element<'_, Message> {
        let sizes: &[(&str, f32)] =
            if self.touch.kind == PaintTouch::Drybrush { &DRY_SIZES } else { &SIZES };
        let radius = self.brush.radius;
        let lit = sizes.iter().position(|(_, size)| (size - radius).abs() < 1e-3);
        crate::ui::segmented_tips(
            sizes.iter().enumerate().map(|(at, (name, size))| {
                (Some(at), *name, format!("A brush of radius {size} mm"))
            }),
            lit,
            move |at| Message::BrushRadiusChanged(at.map_or(radius, |at| sizes[at].1)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{PointerButton, PointerEvent};
    use iced::Vector;

    const SIZE: Vector = Vector { x: 800.0, y: 600.0 };
    const CENTRE: Vector = Vector { x: 400.0, y: 300.0 };

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn app() -> Hani {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(&mut app, Message::BrushKindChanged(hani_core::BrushKind::Paint));
        update(&mut app, Message::PaintTouchChosen(PaintTouch::Airbrush));
        app
    }

    fn coverage(app: &Hani) -> u32 {
        let volume = app.doc.active_volume();
        let mut total = 0;
        for coord in volume.brick_coords() {
            let origin = coord.origin();
            for index in 0..32 * 32 * 32 {
                let cell = origin + glam::IVec3::new(index % 32, (index / 32) % 32, index / 1024);
                total += u32::from(volume.paint().at(cell)[3]);
            }
        }
        total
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

    /// A slow sweep, two short moves of the pointer a frame as a mouse
    /// reports them, sprays once a frame, and lays all the time it was held
    /// for: a move's spray and the frame's were three a frame until issue
    /// 240, each a spot worked out and remeshed. A quick move still sprays
    /// along the way, and the frame after it then sprays nothing, its time
    /// carried to the next spray.
    #[test]
    fn a_slow_sweep_sprays_once_a_frame_for_all_the_time_it_is_held() {
        let mut app = app();
        // A clock of the test's own, a sixtieth of a second a frame.
        app.painting.airbrush.tick(0.0);
        press(&mut app);
        app.phases.begin_run();
        let frames = 30;
        for frame in 0..frames {
            for half in 1..=2 {
                let x = CENTRE.x + (frame * 2 + half) as f32 * 0.5;
                let to = Vector { x, y: CENTRE.y };
                update(
                    &mut app,
                    Message::Pointer(PointerEvent::Moved { position: to, size: SIZE }),
                );
            }
            app.painting.airbrush.tick(1.0 / 60.0);
            update(&mut app, Message::Frame);
        }
        let sprays: Vec<u32> = app.phases.end_run().iter().map(|frame| frame.stamps).collect();
        assert!(sprays.iter().all(|sprays| *sprays == 1), "sprays a frame: {sprays:?}");
        let held = 1.0 / 60.0 * (frames + 1) as f32;
        let laid = app.painting.airbrush.seconds;
        assert!((laid - held).abs() < 1e-5, "{laid} seconds laid for {held} held");

        // A quick move, many spots long: sprays along the way, and the
        // frame after it nothing.
        app.phases.begin_run();
        let far = Vector { x: CENTRE.x + 150.0, y: CENTRE.y };
        app.painting.airbrush.tick(1.0 / 60.0);
        update(&mut app, Message::Pointer(PointerEvent::Moved { position: far, size: SIZE }));
        update(&mut app, Message::Frame);
        app.painting.airbrush.tick(1.0 / 60.0);
        update(&mut app, Message::Frame);
        let sprays: Vec<u32> = app.phases.end_run().iter().map(|frame| frame.stamps).collect();
        assert!(sprays[0] > 2 && sprays[1] == 1, "sprays a frame: {sprays:?}");
        let held = held + 2.0 / 60.0;
        let laid = app.painting.airbrush.seconds;
        assert!((laid - held).abs() < 1e-5, "{laid} seconds laid for {held} held");
        release(&mut app);
    }

    /// What a frame of the airbrush and a move of a loaded brush cost, by
    /// the brush's size. A measurement, run by hand in release: `cargo test
    /// --release -p hani-app -- --ignored what_painting_costs --nocapture`.
    #[test]
    #[ignore = "a measurement, not a claim: run by hand, in release"]
    fn what_painting_costs() {
        for radius in [2.0, 5.0, 10.0] {
            let mut app = app();
            update(&mut app, Message::BrushRadiusChanged(radius));
            press(&mut app);
            let started = web_time::Instant::now();
            for _ in 0..10 {
                app.spray_for(0.016);
            }
            let spray = started.elapsed().as_secs_f64() * 100.0;
            release(&mut app);

            let mut app = app;
            if std::env::var_os("HANI_LAYERED").is_some() {
                update(&mut app, Message::Coats(crate::message::CoatsMessage::Spongechop));
                update(&mut app, Message::Frame);
            }
            // A gloss varnish over all of it as well, so that the stack puts
            // a finish together beside the colour at every stamp.
            if std::env::var_os("HANI_VARNISHED").is_some() {
                use crate::message::CoatsMessage;
                update(
                    &mut app,
                    Message::Coats(CoatsMessage::Varnish(hani_core::paint::Finish::Gloss)),
                );
                update(&mut app, Message::Coats(CoatsMessage::VarnishCoat));
                update(&mut app, Message::Frame);
            }
            update(&mut app, Message::PaintTouchChosen(PaintTouch::Loaded));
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
            eprintln!(
                "radius {radius} mm: airbrush {spray:.1} ms a frame, brush {stroke:.1} ms a move"
            );
        }
    }

    /// The sizes set the radius and light the one it is.
    #[test]
    fn the_sizes_set_the_radius() {
        let mut app = app();
        update(&mut app, Message::BrushRadiusChanged(SIZES[1].1));
        assert_eq!(app.brush.radius, 0.6);
        drop(app.paint_sizes());
        update(&mut app, Message::Airbrush(AirbrushMessage::Flow(100.0)));
        assert_eq!(app.painting.airbrush.flow, *FLOW_RANGE.end());
        drop(app.airbrush_settings());
    }
}
