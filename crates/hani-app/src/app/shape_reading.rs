// SPDX-License-Identifier: AGPL-3.0-only

//! The shape read in the background: what the window's thread does while
//! the rolling ball's relief (`hani_core::paint::ball`) is worked out on
//! the worker threads, round three of the rolling ball. The maintainer's
//! condition for the rolling ball, 2026-11-28: "as long as it's
//! performant".
//!
//! - **Once a frame** each body's relief is pumped: what was worked out is
//!   filed, a film put together before its relief arrived is put together
//!   again, and what is asked for is sent off.
//! - **A drybrush or a sponge stamp** whose relief is not ready is kept,
//!   with everything it needs, and laid when it is, in order, inside the
//!   same undo step as its stroke. A stroke released with stamps waiting
//!   ends when they are laid.
//! - **Anything else** (an undo, a redo, a save, an export, a change of
//!   body or layer, a new press, closing) first finishes what waits: the
//!   relief still missing is worked out there and then, and the stamps
//!   laid, so that it sees a finished stroke. That waits on the window's
//!   thread, and is the one place that does: chosen as the plain way to
//!   give each of those a finished stroke. An export also finishes the
//!   films, whose colours it bakes.
//! - **The status line** says once that the shape is being read while a
//!   stamp or a film waits, and nothing else is put on the screen.
//! - **Entering Paint** asks for the relief of every body ahead of need,
//!   for the balls paint has asked for on it.
//! - **A whole new model** (opened, recovered, imported) has the relief
//!   under its films worked out before its first picture, on the desktop
//!   and for a second at the most.
//! - **What a drybrush or a sponge would catch** under the ring is shown
//!   once the shape under it is read, and nothing before.

use std::collections::VecDeque;

use glam::Vec3;
use hani_core::paint::ball::relief_in_background;
use hani_core::paint::stroke::Lay;
use hani_core::{Brush, Stamp, Symmetry};

use super::Hani;
use crate::message::Message;

/// What the status line says while a stamp or a film waits for the shape.
pub(crate) const READING: &str = "reading the shape";

/// How long the first picture of a whole new model may wait for the shape
/// under its films. A painted body of 840 bricks at 0.25 mm a voxel wants
/// some 0.4 s on a quiet machine; a ball of 80 mm at 0.1 mm with a wash all
/// over it wants three to four, which would look like a window that hangs.
#[cfg(not(target_arch = "wasm32"))]
const SHAPE_AT_AN_OPEN: std::time::Duration = std::time::Duration::from_secs(1);

/// A stamp kept until the relief under it is worked out: everything
/// [`hani_core::paint::stroke::PaintStroke::stamp_symmetric`] is given.
#[derive(Debug, Clone, Copy)]
pub(super) struct WaitingStamp {
    pub brush: Brush,
    pub stamp: Stamp,
    pub lay: Lay,
    pub symmetry: Symmetry,
    pub centre: Vec3,
}

/// The stamps waiting for the shape, and whether their stroke has been
/// released.
#[derive(Debug, Default)]
pub(super) struct Waiting {
    stamps: VecDeque<WaitingStamp>,
    /// The stroke was released with stamps waiting: it ends when they are
    /// laid.
    ends: bool,
    /// The status line has said [`READING`] for this wait, and what it
    /// said before.
    said: Option<String>,
}

impl Waiting {
    pub(super) fn is_empty(&self) -> bool {
        self.stamps.is_empty() && !self.ends
    }
}

/// Whether `message` lets stamps go on waiting: the frame, and the pointer
/// moving or coming up. Anything else finishes them first.
pub(super) fn lets_stamps_wait(message: &Message) -> bool {
    message.class().lets_stamps_wait()
}

/// Whether `message` reads the colours a film is put together into, so
/// that the films must be finished first: an export bakes them, and so
/// does the 3MF handed to a slicer.
pub(super) fn reads_the_films(message: &Message) -> bool {
    message.class().reads_the_films()
}

impl Hani {
    /// Lay `waiting` now if its relief is ready and nothing waits before
    /// it; otherwise keep it, with what it needs, to be laid in order when
    /// it is. Asking is what sends the relief off to be worked out.
    pub(super) fn lay_or_keep(&mut self, waiting: WaitingStamp) {
        let WaitingStamp { brush, stamp, lay, symmetry, centre } = waiting;
        let shaped = !matches!(lay.catch, hani_core::paint::stroke::Catch::All);
        if shaped && relief_in_background() {
            let ready = self.painting.stroke.ready_to_lay(
                self.doc.active_volume(),
                &brush,
                &stamp,
                &lay,
                symmetry,
                centre,
            );
            if !ready || !self.painting.waiting.stamps.is_empty() {
                self.painting.waiting.stamps.push_back(waiting);
                self.say_the_shape_is_read();
                return;
            }
        }
        self.painting.stroke.stamp_symmetric(
            self.doc.active_volume_mut(),
            &brush,
            &stamp,
            &lay,
            symmetry,
            centre,
        );
    }

    /// The window's thread's turn at the relief, once a frame: each body's
    /// pumped, waiting stamps laid as their relief arrives, and a film put
    /// together again where its relief did.
    pub(super) fn relief_frame(&mut self) {
        let mut arrived = false;
        let mut films_waited = false;
        let mut films_wait = false;
        for (_, volume) in self.doc.bodies_mut() {
            films_waited |= volume.films_wait_for_relief();
            let news = volume.pump_relief();
            arrived |= news.arrived;
            films_wait |= volume.films_wait_for_relief();
        }
        if arrived {
            self.lay_waiting_stamps();
            // What a drybrush or a sponge would catch under the ring, drawn
            // once the shape under it is read. See `app/dry_preview.rs`.
            if self.shows_the_catch() {
                self.refresh_overlay();
            }
        }
        // A film is put together again a few bricks a frame as its relief
        // arrives.
        if arrived || films_waited {
            self.remesh_dirty();
        }
        if films_wait {
            self.say_the_shape_is_read();
        } else if self.painting.waiting.stamps.is_empty() {
            self.done_reading_the_shape();
        }
    }

    /// Lay every waiting stamp whose relief is ready, in order, stopping at
    /// the first that is not; and end the stroke if it was released and
    /// none is left.
    fn lay_waiting_stamps(&mut self) {
        while let Some(next) = self.painting.waiting.stamps.front().copied() {
            let ready = self.painting.stroke.ready_to_lay(
                self.doc.active_volume(),
                &next.brush,
                &next.stamp,
                &next.lay,
                next.symmetry,
                next.centre,
            );
            if !ready {
                return;
            }
            self.painting.waiting.stamps.pop_front();
            self.painting.stroke.stamp_symmetric(
                self.doc.active_volume_mut(),
                &next.brush,
                &next.stamp,
                &next.lay,
                next.symmetry,
                next.centre,
            );
        }
        if self.painting.waiting.ends {
            self.painting.waiting.ends = false;
            self.finish_stroke();
        }
    }

    /// Finish whatever waits for the shape, here and now: the relief still
    /// missing worked out on this thread, the stamps laid and their stroke
    /// ended. What any message but the frame and the pointer's moving does
    /// first, so that it sees a finished stroke.
    pub(super) fn finish_waiting_stamps(&mut self) {
        if self.painting.waiting.is_empty() {
            return;
        }
        self.doc.active_volume_mut().finish_relief();
        self.lay_waiting_stamps();
        // Every stamp's relief is worked out now; one that still waits is
        // laid as it is, as it would have been asked for afresh.
        while let Some(next) = self.painting.waiting.stamps.pop_front() {
            self.painting.stroke.stamp_symmetric(
                self.doc.active_volume_mut(),
                &next.brush,
                &next.stamp,
                &next.lay,
                next.symmetry,
                next.centre,
            );
        }
        if self.painting.waiting.ends {
            self.painting.waiting.ends = false;
            self.finish_stroke();
        }
        self.remesh_dirty();
        self.done_reading_the_shape();
    }

    /// Finish every body's films, here and now: what an export does first.
    pub(super) fn finish_the_films(&mut self) {
        let mut any = false;
        for (_, volume) in self.doc.bodies_mut() {
            if volume.films_wait_for_relief() {
                volume.finish_relief();
                any = true;
            }
        }
        if any {
            self.remesh_dirty();
            self.done_reading_the_shape();
        }
    }

    /// A stroke released: ended now unless stamps wait, and then when the
    /// last is laid. Whether it was ended now.
    pub(super) fn end_stroke_unless_waiting(&mut self) -> bool {
        if self.painting.waiting.stamps.is_empty() {
            return true;
        }
        self.painting.waiting.ends = true;
        false
    }

    /// Ask for every body's relief ahead of need: what entering Paint does.
    pub(super) fn read_the_shape_ahead(&mut self) {
        for (_, volume) in self.doc.bodies() {
            volume.ask_relief_ahead();
        }
    }

    /// Work the shape out under every body's films before they are first
    /// drawn, so that a model just opened is not drawn with its films flat:
    /// for [`SHAPE_AT_AN_OPEN`] at the most, and the rest of a large one
    /// beside the window. Not in a browser, whose one thread is many times
    /// slower at it: there the films are put right as the shape is read.
    pub(super) fn read_the_shape_for_films(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let until = web_time::Instant::now() + SHAPE_AT_AN_OPEN;
            for (_, volume) in self.doc.bodies() {
                if !volume.read_the_shape_for_films(until) {
                    break;
                }
            }
        }
    }

    fn say_the_shape_is_read(&mut self) {
        if self.painting.waiting.said.is_some() {
            return;
        }
        self.painting.waiting.said = Some(std::mem::replace(&mut self.status, READING.to_string()));
    }

    fn done_reading_the_shape(&mut self) {
        if let Some(before) = self.painting.waiting.said.take()
            && self.status == READING
        {
            self.status = before;
        }
    }
}

/// The shape read in the background through the application, as a user
/// paints: a sponge stroke whose stamps wait lays what it lays at once, an
/// undo while they wait finishes the stroke first, and entering Paint reads
/// the shape ahead.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::painted_cells;
    use crate::message::{PaintTouch, PointerButton, PointerEvent};
    use hani_core::BrushKind;
    use hani_core::paint::ball::set_relief_in_background;
    use hani_core::paint::field::Rgba;
    use iced::Vector;

    const SIZE: Vector = Vector { x: 800.0, y: 600.0 };
    const CENTRE: Vector = Vector { x: 400.0, y: 300.0 };

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    /// The application with a sponge in hand.
    fn app() -> Hani {
        app_on(crate::app::MODEL_RADIUS_MM)
    }

    /// The same on a ball `radius_mm` from its middle to its surface.
    fn app_on(radius_mm: f32) -> Hani {
        let mut app = crate::app::test_support::with_ball(radius_mm);
        update(&mut app, Message::BrushKindChanged(BrushKind::Paint));
        update(&mut app, Message::PaintTouchChosen(PaintTouch::Sponge));
        app
    }

    /// A drag across the middle of the model and back, released.
    fn stroke(app: &mut Hani) {
        stroke_held(app);
        update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
    }

    /// The same drag, its button still down.
    fn stroke_held(app: &mut Hani) {
        update(
            app,
            Message::Pointer(PointerEvent::Pressed {
                button: PointerButton::Left,
                position: CENTRE,
                size: SIZE,
            }),
        );
        for step in [20.0, 40.0, 60.0, 40.0, 20.0] {
            let position = Vector::new(CENTRE.x + step, CENTRE.y + step * 0.3);
            update(app, Message::Pointer(PointerEvent::Moved { position, size: SIZE }));
        }
    }

    /// Frames until nothing waits for the shape.
    fn settle(app: &mut Hani) {
        let patience = hani_core::testing::Patience::with("the shape");
        loop {
            update(app, Message::Frame);
            if app.painting.waiting.is_empty() && !app.doc.active_volume().relief_busy() {
                return;
            }
            patience.wait();
        }
    }

    /// The sponge's stroke laid at once: what the others are held to.
    fn at_once() -> Vec<(glam::IVec3, Rgba)> {
        let mut app = app();
        stroke(&mut app);
        painted_cells(&app)
    }

    /// Its stamps wait while the shape is read, the status line says so
    /// once, the stroke is not ended until they are laid, and what they lay
    /// is what the stroke lays at once, voxel for voxel.
    #[test]
    fn a_stroke_whose_stamps_wait_lays_what_it_lays_at_once() {
        let at_once = at_once();
        assert!(
            at_once.iter().filter(|(_, rgba)| rgba[3] > 0).count() > 200,
            "the sponge laid little"
        );
        let mut app = app();
        set_relief_in_background(true);
        stroke(&mut app);
        assert!(!app.painting.waiting.is_empty(), "no stamp waited");
        assert_eq!(app.status, READING, "the status line did not say the shape is being read");
        settle(&mut app);
        set_relief_in_background(false);
        assert!(app.painting.waiting.is_empty());
        assert_ne!(app.status, READING, "the status line still says the shape is being read");
        assert!(painted_cells(&app) == at_once, "the waited-for stroke laid other paint");
        // One stroke, one undo.
        update(&mut app, Message::Undo);
        assert!(painted_cells(&app).iter().all(|(_, rgba)| rgba[3] == 0), "the undo left paint");
    }

    /// An undo while stamps wait finishes the stroke first, then undoes it;
    /// a redo brings back the stroke as laid at once. By the keys, and by a
    /// button of the puck, which is not a message and passes the guard that
    /// lays them.
    #[test]
    fn an_undo_while_stamps_wait_finishes_the_stroke_and_then_undoes_it() {
        let at_once = at_once();
        type Undo = fn(&mut Hani);
        let keys: Undo = |app| update(app, Message::Undo);
        let puck: Undo = |app| app.run_puck_button(crate::spacemouse::ButtonAction::Undo);
        for (by, undo) in [("the keys", keys), ("the puck", puck)] {
            let mut app = app();
            set_relief_in_background(true);
            stroke(&mut app);
            assert!(!app.painting.waiting.is_empty(), "no stamp waited");
            undo(&mut app);
            assert!(app.painting.waiting.is_empty(), "{by}: stamps still wait after the undo");
            assert!(
                painted_cells(&app).iter().all(|(_, rgba)| rgba[3] == 0),
                "{by}: the undo left paint"
            );
            update(&mut app, Message::Redo);
            set_relief_in_background(false);
            assert!(painted_cells(&app) == at_once, "{by}: the redo brought back other paint");
        }
    }

    /// A stroke taken from the hand while its stamps wait is whole before
    /// what took it is done (`app/dropped_drag.rs`): the undo pressed in the
    /// middle of it takes back all of it, and lays none of it later.
    #[test]
    fn an_undo_mid_stroke_with_stamps_waiting_takes_back_the_stroke() {
        let mut app = app();
        set_relief_in_background(true);
        stroke_held(&mut app);
        update(&mut app, Message::Undo);
        set_relief_in_background(false);
        assert!(app.drag.is_none(), "the stroke is still held");
        assert!(app.painting.waiting.is_empty(), "stamps still wait after the undo");
        assert_eq!(app.history.stats().undo_entries, 0, "{}", app.status);
        assert!(painted_cells(&app).iter().all(|(_, rgba)| rgba[3] == 0), "the undo left paint");
        update(&mut app, Message::Redo);
        assert!(
            painted_cells(&app).iter().any(|(_, rgba)| rgba[3] > 0),
            "the redo brought back nothing"
        );
    }

    /// What a sponge would catch under the ring is shown once the shape
    /// under it is read: nothing before, worked out off the window's thread.
    #[test]
    fn the_catch_under_the_ring_is_shown_once_the_shape_is_read() {
        let mut app = app();
        let shown = |app: &mut Hani| {
            let mut batch = hani_gpu::OverlayBatch::default();
            app.add_catch_preview(&mut batch);
            batch.on_surface.len()
        };
        let light = app.catch.sponge.light;
        let on_top = (0..400)
            .map(|step| light * (step as f32 * 0.1))
            .find(|at| app.doc.active_volume().sample_world(*at) > 0.0)
            .expect("the top of the model");
        app.hover = Some(on_top);
        set_relief_in_background(true);
        assert_eq!(shown(&mut app), 0, "the catch was shown before the shape was read");
        settle(&mut app);
        let after = shown(&mut app);
        set_relief_in_background(false);
        assert!(after > 0, "nothing was shown once the shape was read");
    }

    /// A project with a wash in it, opened, is right in its first picture:
    /// it pools as set, no film waits for the shape, and the frames after
    /// change no colour (issue 800: it was drawn flat, by the usual reach,
    /// and put right a brick a frame for seconds).
    #[test]
    fn a_project_opened_is_drawn_with_its_films_pooled() {
        use crate::message::{LayersMessage, PaintingMessage};
        let mut app = crate::app::test_support::app_of_its_own_over(6.0);
        update(&mut app, Message::Painting(PaintingMessage::PoolingReach(2.0)));
        update(&mut app, Message::BrushKindChanged(BrushKind::Paint));
        update(&mut app, Message::Layers(LayersMessage::Added));
        update(&mut app, Message::PaintTouchChosen(PaintTouch::Fill));
        update(&mut app, Message::Painting(PaintingMessage::FillLike(255)));
        stroke(&mut app);
        // Last: a tool picked sets the blend of the layer in hand.
        let wash = hani_core::paint::layers::Blend::Wash;
        update(&mut app, Message::Layers(LayersMessage::Blended(1, wash)));
        let directory = crate::app::test_support::Scratch::new("films-at-open");
        let path = directory.join("washed.hani");
        let mut bytes = Vec::new();
        hani_core::project::write(&mut bytes, &app.doc, &app.project_state()).unwrap();
        std::fs::write(&path, bytes).unwrap();

        let shown = |app: &Hani| -> Vec<Rgba> {
            let volume = app.doc.active_volume();
            painted_cells(app).iter().map(|(at, _)| volume.display_paint().at(*at)).collect()
        };
        set_relief_in_background(true);
        app.open_project(&path);
        assert!(app.status.starts_with("opened"), "{}", app.status);
        let volume = app.doc.active_volume();
        let stack = volume.layer_stack();
        let (meta, paint) = &stack[1];
        assert!(meta.blend == wash && !paint.is_empty(), "there is no wash to see");
        assert_eq!(volume.pooling_reach(), 2.0, "first drawn by another reach");
        assert!(!volume.films_wait_for_relief(), "first drawn flat");
        let first = shown(&app);
        settle(&mut app);
        let settled = shown(&app);
        set_relief_in_background(false);
        assert!(first == settled, "the frames after the first changed its colours");
    }

    /// Entering Paint asks for the shape of every body ahead of the first
    /// stamp, for the balls paint has asked for on it.
    #[test]
    fn entering_paint_reads_the_shape_ahead() {
        let mut app = app_on(10.0);
        set_relief_in_background(true);
        stroke(&mut app);
        settle(&mut app);
        update(&mut app, Message::WorkspaceChosen(crate::message::Workspace::Sculpt));
        settle(&mut app);
        update(&mut app, Message::WorkspaceChosen(crate::message::Workspace::Paint));
        assert!(app.doc.active_volume().relief_busy(), "nothing was asked for ahead");
        settle(&mut app);
        set_relief_in_background(false);
    }
}
