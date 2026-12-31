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
//!   the crash net, the settings and the lights kept once still, a lit row going out, a
//!   picture of a body once its geometry has settled. One thread of the
//!   window's own that sleeps until then (`app/clock.rs`), as iced's
//!   `time::every` does not exist under the `thread-pool` feature this is
//!   built with.
//! - **The SpaceMouse**, whose reader thread is outside iced and sends the
//!   window nothing: [`crate::spacemouse::SpaceMouse::wakes`].
//! - **The pen read from the kernel** (X11, and where the compositor does
//!   not give it), while Preferences shows its readout:
//!   [`crate::tablet::Tablet::wakes`].
//! - **The pen on Wayland**, whose news waits on the compositor's
//!   connection until a redraw reads it: its widget asks for redraws of its
//!   own (`crate::pen::layer`, [`crate::pen::watch_at`]): every frame for
//!   half a second after it does something, every tenth of a second while
//!   it is still or away, and once a second where no tablet is listed. A
//!   tremor of the pen is not something it does.
//! - **Work on another thread that answers with a `Task`** (an import, the
//!   worker threads measured, an update fetched, a file read): its answer
//!   is a message, a save's and the crash net's among them
//!   (`app/writer.rs`). Work whose result is looked for on a frame instead
//!   is on the list as long as it runs: the relief of
//!   `app/shape_reading.rs`, what undo holds being packed
//!   (`hani_core::undo`), and long work on the document
//!   (`app/long_work.rs`).
//!
//! # What was relied on
//!
//! "Frames stop when the compositor stops asking" was relied on in two
//! places, and both still hold. The crash net (`Hani::maybe_autosave`) used
//! the frame tick as its clock and said it stalled on a minimised window;
//! the clock is now the timer, which does not stall, and nothing of the
//! write waits for a frame. And
//! `docs/DRIVING-THE-APP.md` says a locked session draws nothing: still so,
//! as a locked compositor sends no redraws whatever the application asks.
//!
//! # What never idles
//!
//! A recording (`HANI_RECORD`) keeps a line for every frame, as it did when
//! every refresh was a frame: a window recording never idles.

use std::sync::Arc;

use iced::{Subscription, Task};
use web_time::Instant;

use super::clock::{self, Clock};
use super::{Hani, phases};
use crate::message::Message;

/// What this module keeps between messages.
#[derive(Debug, Default)]
pub(super) struct Redraw {
    /// A message other than the frame has come since the last frame.
    owed: bool,
    /// A frame has been handled since the application started.
    framed: bool,
    /// The timer. See `app/clock.rs`.
    clock: Arc<Clock>,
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
    /// pointer is still (`app/airbrush.rs`). Gesture covers it today, as
    /// holding the airbrush is a drag; it stays here because it is why.
    Airbrush,
    /// The SpaceMouse pushed, or a button of it pressed and not yet taken.
    /// Its reader is another thread and says nothing to the window, so it
    /// is looked at by the frame (`app/input.rs`).
    Puck,
    /// The pen in range of a tablet read from the kernel, with Preferences
    /// up: its readout there (pressure, lean, peak) is written by the
    /// reader thread (`tablet.rs`), and drawn by the frame.
    PenReadout,
    /// A picture of a body to ask for, the geometry having settled, or one
    /// asked for and not yet drawn: the viewport draws it on a frame with
    /// no uploads (`app/outliner.rs`, `SharedFrame::apply`).
    Thumbnail,
    /// The shape being read for paint on other threads, or stamps and films
    /// waiting on it: looked for once a frame (`app/shape_reading.rs`). The
    /// relief's workers are the core's (`hani_core::paint::ball`) and have
    /// no way to wake the window, so this is a term and not a message.
    ShapeReading,
    /// The masks and paints undo holds being packed on a thread of their own,
    /// or, in the browser, a few to a frame: filed by the frame
    /// (`History::go_on_packing`).
    Packing,
    /// A body being smoothed all over (`app/smooth_body.rs`), which is a
    /// [`Why::LongWork`] with a name of its own.
    SmoothBody,
    /// Work on the document on a thread of its own, looked for once a
    /// frame and put in place by the frame it is found
    /// (`app/long_work.rs`). Not while it is done and has to wait, for a
    /// card to be answered or the workbench to be left.
    LongWork,
    /// What the view shows under a closed sketch being looked at, a
    /// frame's worth to a frame, the line drawn alone until it is done
    /// (`app/sketch_shade.rs`).
    Look,
    /// A stroke being played (`HANI_REPLAY`) or recorded (`HANI_RECORD`),
    /// a frame line a frame (`app/replay.rs`).
    Replay,
    /// A row of stamps, or a stroke along a sketched line, with moves it has
    /// not caught up with: laid from a frame's worth to a frame, and its
    /// stroke, if it was let go, ended by the frame that lays the last
    /// (`app/rows.rs`). The button may be
    /// up by then, so the gesture is no reason any more.
    Rows,
}

impl Why {
    /// Every reason, cheapest to ask first.
    pub(super) const ALL: [Why; 17] = [
        Why::Owed,
        Why::FirstFrame,
        Why::Gesture,
        Why::Rows,
        Why::Touch,
        Why::Flight,
        Why::Explode,
        Why::Airbrush,
        Why::Replay,
        Why::SmoothBody,
        Why::LongWork,
        Why::Look,
        Why::Puck,
        Why::PenReadout,
        Why::Thumbnail,
        Why::ShapeReading,
        Why::Packing,
    ];
}

impl Hani {
    /// One frame: what is owed by it, in this order.
    pub(super) fn frame(&mut self) -> Task<Message> {
        let elapsed_ms = self.perf.record_frame();
        // What a row of stamps had no time for in the frames
        // before, as far as this one has. See `app/rows.rs`.
        self.rows_frame();
        // A finger held still on the model. See `app/touch.rs`.
        self.touch_held();
        // A body made since is given the pooling. See `app/pooling.rs`.
        if self.keep_pooling() {
            self.remesh_dirty();
        }
        // The shape read in the background: what arrived filed, and
        // stamps and films that waited on it laid. See
        // `app/shape_reading.rs`.
        self.relief_frame();
        // What undo holds, packed behind the window.
        if self.history.is_packing() {
            self.history.go_on_packing();
        }
        // Work on the document done on its own thread, put in
        // place. See `app/long_work.rs`.
        self.long_work_frame();
        let exported = self.after_the_export();
        // What was set and is still, written. See `app/still.rs`.
        self.keep_what_is_still(Instant::now());
        // **The update took.** Cleared on the first drawn frame, which
        // is the earliest honest evidence that this build starts. A
        // build that dies before here leaves the marker behind, and the
        // next launch reverts. The cost is stated in the plan and is the
        // right way round: a session killed inside its first frame --
        // a broken driver, a headless run, a window closed instantly --
        // reverts a good update, and being stuck on an older build
        // beats being stuck with one that will not start.
        if let Some(marker) = self.update_pending_marker.take() {
            let _ = std::fs::remove_file(marker);
        }
        if !self.facts_recorded {
            self.facts_recorded = true;
            self.record_session_facts();
        }
        self.record_status_change();
        if self.advance_flight(elapsed_ms) {
            self.publish_camera();
        }
        // Explode's parts on their way apart or back. See
        // `app/explode.rs`.
        self.explode_frame(elapsed_ms);
        self.drive_from_spacemouse(elapsed_ms);
        // The airbrush, held, sprays by the frame. See
        // `app/airbrush.rs`.
        self.airbrush_frame();
        let timed = self.phases.enter(phases::Phase::Save);
        let autosaved = self.maybe_autosave();
        self.phases.leave(timed);
        self.request_a_thumbnail();
        // The frame's timings are closed off, and a replay takes its
        // next frame's worth. See `app/phases.rs` and `app/replay.rs`.
        self.note_a_stroke();
        let cost = self.shared.take_cost();
        self.phases.add(phases::Phase::Upload, cost.prepare_ms);
        self.phases.add(phases::Phase::Encode, cost.encode_ms);
        self.phases.count(|frame| {
            frame.uploaded += cost.uploaded;
            frame.uploaded_bytes += cost.uploaded_bytes;
        });
        self.phases.end_frame();
        // The monitor's size, once there is a window on one. See
        // `app/ui_scale.rs`.
        // And the compositor for the pen, as that is asked: once.
        // See `app/pen.rs`.
        let tasks = Task::batch([
            autosaved,
            exported,
            self.ask_the_monitor(),
            self.ask_for_the_pen(),
            self.replay_frame(),
        ]);
        return tasks;
    }

    /// Whether `why` is a reason for frames now.
    pub(super) fn frames_for(&self, why: Why) -> bool {
        match why {
            Why::Owed => self.redraw.owed,
            Why::FirstFrame => !self.redraw.framed,
            // S or U held, heeded or not (not `sizing_heeded`): a refused
            // key costs frames until it comes up, and no fault.
            Why::Gesture => self.drag.is_some() || self.sizing.is_some(),
            Why::Rows => self.rows_owed(),
            Why::Touch => self.touches.any(),
            Why::Flight => self.flight.is_some(),
            Why::Explode => self.explode.apart != if self.explode.on { 1.0 } else { 0.0 },
            Why::Airbrush => self.painting.airbrush.is_held(),
            Why::Puck => self.spacemouse.motion().live || self.spacemouse.presses_pending(),
            // Only while PEN, where the readout is, is open and up.
            Why::PenReadout => {
                self.preference_shown(super::PreferencesPanel::Pen)
                    && self.tablet.read_from_the_kernel()
                    && self.tablet.state().in_proximity
            }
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
            Why::Packing => self.history.is_packing(),
            Why::SmoothBody => self.smooth_body.is_running() && self.long_work_wants_frames(),
            Why::LongWork => self.long_work_wants_frames(),
            Why::Look => self.sketch.sketcher.is_up() && self.sketch.seen.owed(),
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

    /// Whether the frame about to be handled may change the document by
    /// itself: what is under way goes on in it, and no message says so. For
    /// the room that is made first beside a copy being written
    /// (`Hani::make_room_to_change`).
    pub(super) fn a_frame_may_change_the_document(&self) -> bool {
        Why::ALL.into_iter().any(|why| match why {
            Why::Gesture | Why::Rows | Why::Touch | Why::Airbrush | Why::Replay => {
                self.frames_for(why)
            }
            // Its cap only turns the view, and its buttons say so themselves
            // (`Hani::run_puck_button`).
            Why::Puck => false,
            // What was read is filed beside the bricks; what waited for it is
            // laid in them.
            Why::ShapeReading => {
                !self.painting.waiting.is_empty()
                    || self.doc.bodies().any(|(_, volume)| volume.films_wait_for_relief())
            }
            // They say so themselves, when they put in place what they made
            // (`Hani::long_work_frame`).
            Why::SmoothBody | Why::LongWork => false,
            // The message that is owed the frame has said so already, and the
            // moves of the pointer kept for it say so as they are handled
            // (`Hani::handle_moves`).
            Why::Owed => false,
            Why::FirstFrame
            | Why::Flight
            | Why::Explode
            | Why::PenReadout
            | Why::Thumbnail
            | Why::Look
            | Why::Packing => false,
        })
    }

    /// When the next thing kept for later is due, if anything is: what the
    /// timer is set for while no frames are asked for. While they are, the
    /// frame looks at each of these itself.
    ///
    /// **Each source must move on once it has woken the window**: the crash
    /// net begun (none is due while it is written), and then heard of or put
    /// off (`last_autosave`, `last_activity`), the settings and the lights
    /// written, or put off (`app/still.rs`), the card of what waits for a save
    /// up, and then answerable (`app/save_waits.rs`), a sculpt to open again
    /// tried (`app/resume.rs`), a lit row gone out (only rows still to come
    /// count), a picture settled (then a frame's to ask for). The clock does
    /// not ring twice for one deadline (`app/clock.rs`, `rung`), so a source
    /// that stayed at a deadline already rung would hide every later one
    /// behind it.
    pub(super) fn next_due(&self) -> Option<Instant> {
        self.next_due_at(Instant::now())
    }

    /// [`Self::next_due`] as it is at `now`: which lit rows are still to go
    /// out is a matter of when it is asked.
    pub(super) fn next_due_at(&self, now: Instant) -> Option<Instant> {
        // A row lit by a press goes out by the clock, each when its own
        // time comes. Only one still lit counts: one gone out has been drawn
        // so already.
        let puck_row = self
            .puck_pressed
            .iter()
            .flatten()
            .map(|at| *at + super::BUTTON_LIT)
            .filter(|out| self.preference_shown(super::PreferencesPanel::SpaceMouse) && *out > now)
            .min();
        let lit = [puck_row, self.next_pen_row_out(now)].into_iter().flatten();
        let settling =
            (self.thumbnails && self.thumbs.next_stale().is_some() && !self.thumbs.settled())
                .then(|| self.thumbs.settles_at());
        [
            self.autosave_due(),
            self.lighting_due(),
            self.settings_due(),
            settling,
            self.offer_due_at(),
            self.resume_due(),
        ]
        .into_iter()
        .flatten()
        .chain(lit)
        .min()
    }

    /// Frames while they are wanted, and in place for the window's life
    /// what wakes it when it draws nothing: the timer, the puck, and the pen
    /// read from the kernel. Those three stay subscribed whether frames are
    /// asked for or not, so that nothing about them is made again, and no
    /// event is lost, as frames come and go.
    pub(super) fn redraw_subscription(&self) -> Subscription<Message> {
        // Listening first, then asking whether frames are wanted, which
        // looks at the puck and the pen: see `SpaceMouse::listen`.
        self.spacemouse.listen(true);
        self.tablet.listen(self.preference_shown(super::PreferencesPanel::Pen));
        let frames = self.wants_frames();
        if frames {
            self.spacemouse.listen(false);
            self.tablet.listen(false);
        }
        self.redraw.clock.set(self.next_due());
        let mut subscriptions = vec![
            clock::rings(&self.redraw.clock).map(|()| Message::Wake),
            self.spacemouse.wakes().map(|()| Message::Wake),
            self.tablet.wakes().map(|()| Message::Wake),
            crate::card::losses().map(|()| Message::CardLost),
            crate::web::hidings().map(|()| Message::PageHidden),
        ];
        if frames {
            subscriptions.push(iced::window::frames().map(|_| Message::Frame));
        }
        Subscription::batch(subscriptions)
    }

    /// How many timer threads this window has started. See `app/clock.rs`.
    #[cfg(test)]
    pub(super) fn timer_threads(&self) -> usize {
        self.redraw.clock.threads_started()
    }

    /// Note a message as it comes: every one but the frame is owed a frame.
    pub(super) fn note_message(&mut self, message: &Message) {
        if !matches!(message, Message::Frame) {
            self.redraw.owed = true;
        }
    }

    /// Something kept for later came due, or the puck was touched. What is
    /// due is done; the puck is looked at by the frame this message is owed.
    pub(super) fn woken(&mut self) -> Task<Message> {
        let timed = self.phases.enter(super::phases::Phase::Save);
        let autosaved = self.maybe_autosave();
        self.phases.leave(timed);
        self.keep_what_is_still(Instant::now());
        self.offer_to_go_on(Instant::now());
        self.go_on_with_the_resume(Instant::now());
        autosaved
    }

    /// The frame is handled, and what `update` does after every message
    /// with it. A status line written in that is owed a frame, to be put in
    /// the trail. If it is the last frame for now, the frame rate and the
    /// phases forget the frames before it, so that the readout says the
    /// window is idle and the next frame, whenever it comes, is not measured
    /// from this one.
    pub(super) fn frame_handled(&mut self) {
        self.redraw.owed = !self.status.is(&self.crumbed_status);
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

#[cfg(test)]
#[path = "redraw_tests.rs"]
mod redraw_tests;
