// SPDX-License-Identifier: AGPL-3.0-only

//! When the window asks for frames, and the one list of why (issue 50).
//!
//! # What was wrong
//!
//! The application subscribed to `iced::window::frames()` whatever it was
//! doing. Every redraw of the window is broadcast to the subscriptions as a
//! `RedrawRequested` event, `frames()` turns that into `Message::Frame`, and
//! iced answers every message by building the interface again (`view()`)
//! and asking for another redraw (`iced_winit` 0.14, `lib.rs`, the
//! `AboutToWait` arm). So the subscription kept itself going: with a model
//! open and nobody touching it, every display refresh ran the frame
//! handler, built every widget, wrote the viewport's uniforms, uploaded the
//! overlays and drew the whole model. A card and a core kept busy by a
//! model nobody was touching.
//!
//! # What it does now
//!
//! `frames()` is subscribed to only while [`Hani::wants_frames`], and that
//! is the list below, in one place. When nothing is on it the window draws
//! on input and on change, which iced does after every message, and nothing
//! else. A thing hung on the frame from now on goes on the list, with its
//! reason, or it freezes: which is how the list was found.
//!
//! # What wakes a window that draws nothing
//!
//! - **Any message**: iced builds the interface and redraws after each, and
//!   one frame is owed after it ([`Why::Owed`]).
//! - **A timer** set for the next thing kept for later ([`Hani::next_due`]):
//!   the crash net, the lights kept once still, a lit row going out, a
//!   picture of a body once its geometry has settled. A thread of its own
//!   that sleeps until then, as iced's `time::every` does not exist under the
//!   `thread-pool` feature this is built with.
//! - **The SpaceMouse**, whose reader thread is outside iced and sends the
//!   window nothing: [`crate::spacemouse::SpaceMouse::wakes`].
//! - **The pen on Wayland**, whose news waits on the compositor's
//!   connection until a redraw reads it: its widget asks for redraws of its
//!   own (`crate::pen::layer`, [`crate::pen::watch`]).
//! - **Work on another thread that answers with a `Task`** (an import, the
//!   worker threads measured, an update fetched, a file read): its answer
//!   is a message. Work whose result is looked for on a frame instead is on
//!   the list as long as it runs: the relief of `app/shape_reading.rs`, and
//!   the crash net written in pieces.
//!
//! # What was relied on
//!
//! "Frames stop when the compositor stops asking" was relied on in two
//! places, and both still hold. The crash net (`Hani::maybe_autosave`) used
//! the frame tick as its clock and said it stalled on a minimised window;
//! the clock is now the timer, which does not stall, and the pieces still
//! go a frame at a time, so a write begun on a hidden window waits there
//! for it to be shown, as everything on this list does. And
//! `docs/DRIVING-THE-APP.md` says a locked session draws nothing: still so,
//! as a locked compositor sends no redraws whatever the application asks.

use iced::Subscription;
use web_time::Instant;

use super::Hani;
use crate::message::Message;

/// What this module keeps between messages.
#[derive(Debug, Default)]
pub(super) struct Redraw {
    /// A message other than the frame has come since the last frame.
    owed: bool,
    /// A frame has been handled since the application started.
    framed: bool,
}

/// Why the window asks for frames. Every reason there is: a thing that
/// needs a frame and is not here will freeze.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Why {
    /// A message came since the last frame: one frame after it, for what
    /// the frame does after any change. The moves of the pointer, kept and
    /// handled together on the frame (`Hani::pointer_in`); a body made
    /// since given the pooling (`app/pooling.rs`); the status line into
    /// the trail (`app/diagnostics.rs`); a mask filter whose slider went
    /// away committed (`app/mask_ops.rs`); the relief freshened round what
    /// a stroke changed (`app/shape_reading.rs`); the phase log written out
    /// once a stroke is over (`app/phases.rs`).
    Owed,
    /// The first frame, which is when there is a window: the update marker
    /// cleared, the session's facts noted, the monitor and the pen asked
    /// for (`app/ui_scale.rs`, `app/pen.rs`).
    FirstFrame,
    /// A stroke, an orbit, a drag of anything or a resize by holding: kept
    /// at the display's rate, as the readout and the phase timings measure
    /// a stroke by the frame.
    Gesture,
    /// A finger down: one held still on the model becomes a stroke by the
    /// clock and not by a move (`app/touch.rs`).
    Touch,
    /// The view flying to a face of the cube (`app/camera_ops.rs`).
    Flight,
    /// The parts on their way apart or back together (`app/explode.rs`).
    Explode,
    /// The airbrush held: it sprays by the time it is held, though the
    /// pointer is still (`app/airbrush.rs`).
    Airbrush,
    /// The SpaceMouse pushed, or a button of it pressed and not yet taken.
    /// Its reader is another thread and says nothing to the window, so it
    /// is looked at by the frame (`app/input.rs`).
    Puck,
    /// A picture of a body to ask for, the geometry having settled, or one
    /// asked for and not yet drawn: the viewport draws it on a frame with
    /// no uploads (`app/outliner.rs`, `SharedFrame::apply`).
    Thumbnail,
    /// The shape being read for paint on other threads, or stamps and films
    /// waiting on it: looked for once a frame (`app/shape_reading.rs`). The
    /// relief's workers are the core's (`hani_core::paint::ball`) and have
    /// no way to wake the window, so this is a term and not a message.
    ShapeReading,
    /// The crash net being written, a piece a frame (`app/autosave.rs`).
    Autosave,
    /// A stroke being played (`HANI_REPLAY`) or recorded (`HANI_RECORD`),
    /// a frame line a frame (`app/replay.rs`).
    Replay,
}

impl Why {
    /// Every reason, cheapest to ask first.
    pub(super) const ALL: [Why; 12] = [
        Why::Owed,
        Why::FirstFrame,
        Why::Gesture,
        Why::Touch,
        Why::Flight,
        Why::Explode,
        Why::Airbrush,
        Why::Replay,
        Why::Autosave,
        Why::Puck,
        Why::Thumbnail,
        Why::ShapeReading,
    ];
}

impl Hani {
    /// Whether `why` is a reason for frames now.
    pub(super) fn frames_for(&self, why: Why) -> bool {
        match why {
            Why::Owed => self.redraw.owed,
            Why::FirstFrame => !self.redraw.framed,
            Why::Gesture => self.drag.is_some() || self.sizing.is_some(),
            Why::Touch => self.touches.any(),
            Why::Flight => self.flight.is_some(),
            Why::Explode => self.explode.apart != if self.explode.on { 1.0 } else { 0.0 },
            Why::Airbrush => self.painting.airbrush.is_held(),
            Why::Puck => self.spacemouse.motion().live || self.spacemouse.presses_pending(),
            Why::Thumbnail => {
                self.thumbnails
                    && ((self.thumbs.next_stale().is_some() && self.thumbs.settled())
                        || self.shared.thumbnail_pending())
            }
            Why::ShapeReading => {
                !self.painting.waiting.is_empty()
                    || self
                        .doc
                        .bodies()
                        .any(|(_, volume)| volume.relief_busy() || volume.films_wait_for_relief())
            }
            Why::Autosave => self.autosave.in_flight(),
            Why::Replay => self.replay.wants_frames(),
        }
    }

    /// The first reason for frames, if there is one.
    pub(super) fn why_frames(&self) -> Option<Why> {
        Why::ALL.into_iter().find(|why| self.frames_for(*why))
    }

    /// Whether the window asks for a frame at every refresh of the display.
    pub(super) fn wants_frames(&self) -> bool {
        self.why_frames().is_some()
    }

    /// When the next thing kept for later is due, if anything is: what the
    /// timer is set for while no frames are asked for. While they are, the
    /// frame looks at each of these itself.
    pub(super) fn next_due(&self) -> Option<Instant> {
        let now = Instant::now();
        // A row lit by a press goes out by the clock. Only one still lit
        // counts: one gone out has been drawn so already.
        let lit = [
            self.preferences
                .then(|| self.puck_pressed.iter().flatten().map(|at| *at + super::BUTTON_LIT).max())
                .flatten(),
            self.pen_rows_lit_until(),
        ]
        .into_iter()
        .flatten()
        .filter(|at| *at > now);
        let settling =
            (self.thumbnails && self.thumbs.next_stale().is_some() && !self.thumbs.settled())
                .then(|| self.thumbs.settles_at());
        [self.autosave_due(), self.lighting_kept_at(), settling]
            .into_iter()
            .flatten()
            .chain(lit)
            .min()
    }

    /// Frames while they are wanted; otherwise what wakes a window that
    /// draws nothing: the timer, and the puck.
    pub(super) fn redraw_subscription(&self) -> Subscription<Message> {
        if self.wants_frames() {
            return iced::window::frames().map(|_| Message::Frame);
        }
        let due = self.next_due().map(|due| at(due).map(|()| Message::Wake));
        Subscription::batch(
            due.into_iter().chain([self.spacemouse.wakes().map(|()| Message::Wake)]),
        )
    }

    /// Note a message as it comes: every one but the frame is owed a frame.
    pub(super) fn note_message(&mut self, message: &Message) {
        if !matches!(message, Message::Frame) {
            self.redraw.owed = true;
        }
    }

    /// Something kept for later came due, or the puck was touched. What is
    /// due is done; the puck is looked at by the frame this message is owed.
    pub(super) fn woken(&mut self) {
        let timed = self.phases.enter(super::phases::Phase::Save);
        self.maybe_autosave();
        self.phases.leave(timed);
        self.keep_lighting_when_still();
    }

    /// The frame is handled. If it is the last for now, the frame rate and
    /// the phases' interval forget the frame before it, so that the readout
    /// says the window is idle and the next frame, whenever it comes, is not
    /// measured from this one.
    pub(super) fn frame_handled(&mut self) {
        self.redraw.owed = false;
        self.redraw.framed = true;
        if !self.wants_frames() {
            self.perf.last_frame = None;
            self.perf.frame_ms.clear();
            self.phases.frames_stopped();
        }
    }

    /// The frame rate as the readout says it: idle when no frames have been
    /// asked for since the last ones stopped.
    pub(super) fn frame_rate_said(&self) -> String {
        if self.perf.frame_ms.is_empty() {
            return "idle".to_string();
        }
        let frame_ms = self.perf.average_frame_ms();
        let fps = if frame_ms > 0.0 { 1000.0 / frame_ms } else { 0.0 };
        format!(
            "{fps:6.1} fps    {frame_ms:5.2} ms avg   {:5.2} ms worst",
            self.perf.worst_frame_ms()
        )
    }
}

/// One `()` at `due`, or at once if it is past.
///
/// A thread that sleeps until then, as iced's `time::every` is not there
/// under the `thread-pool` feature. It wakes early and ends if the
/// subscription is let go of first, which drops the sender it waits on, so
/// that a timer set for a crash net two minutes away does not keep a
/// thread for two minutes after the user came back.
#[cfg(not(target_arch = "wasm32"))]
fn at(due: Instant) -> Subscription<()> {
    use iced::futures::StreamExt;
    use std::sync::mpsc::RecvTimeoutError;

    Subscription::run_with(due, |due| {
        let due = *due;
        let (ring, rung) = iced::futures::channel::oneshot::channel::<()>();
        let (held, let_go) = std::sync::mpsc::channel::<()>();
        let started = std::thread::Builder::new().name("hani-timer".to_string()).spawn(move || {
            let wait = due.saturating_duration_since(Instant::now());
            if let Err(RecvTimeoutError::Timeout) = let_go.recv_timeout(wait) {
                let _ = ring.send(());
            }
        });
        if let Err(why) = started {
            log::warn!("no timer could be started, so what is due waits for a frame: {why}");
        }
        iced::futures::stream::once(async move {
            let _held = held;
            rung.await
        })
        .filter_map(|rung| async move { rung.ok() })
    })
}

/// In a browser there are no threads to sleep on: iced's own clock, a
/// quarter of a second at a time, while anything is due.
#[cfg(target_arch = "wasm32")]
fn at(_due: Instant) -> Subscription<()> {
    iced::time::every(std::time::Duration::from_millis(250)).map(|_| ())
}

#[cfg(test)]
#[path = "redraw_tests.rs"]
mod redraw_tests;
