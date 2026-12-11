// SPDX-License-Identifier: AGPL-3.0-only

//! A row of stamps laid as the pointer passes it, a frame's worth to a
//! frame (issue 279).
//!
//! The maintainer, of the brush "Rivet row": "The stitch repeat brush is
//! pretty quick but the bolt/boss repeat brush is slow and nothing is shown
//! for several seconds."
//!
//! # What was wrong, measured
//!
//! `what_a_row_of_stamps_costs` (`app/replay.rs`), and `docs/PERFORMANCE.md`
//! for the tables.
//!
//! - **A stamp laid by a move that was not the last of its frame was not
//!   meshed.** The moves that arrive between two frames are handled
//!   together and meshed once, by the last of them (`Hani::pointer_in`).
//!   A stroke asks for that remesh at every move; a row asked only at a
//!   move that had laid a stamp, and the remesh passes over every move but
//!   the last. So with a mouse that reports many times a frame a stamp was
//!   on the screen only once a later one happened to be laid by the last
//!   move of a frame: twenty-four moves to a frame laid 21 stamps and
//!   meshed none of them while the button was down. That is "nothing is
//!   shown".
//! - **Every brick of a stamp's box was made dense and visited**, of which
//!   94 to 97 in a hundred came out as they went in. That was the time: 10
//!   to 21 ms a stamp for a brush of 16 voxels and 210 to 300 ms for one at
//!   the largest a stamp may be. Mended in the core
//!   (`hani_core::brush::stamp`).
//! - The thirteen picks a stamp were 0.1 ms of it: not a cause.
//!
//! # What a frame has no time for waits for the next
//!
//! One move of the pointer can owe many stamps: it lays one a step along
//! its line until it has caught up with the pointer. Each is cheap now and
//! a long fast move of small ones is still more than a frame has room for,
//! and laid all at once the window draws nothing until the last.
//!
//! So a move is kept ([`Owed`]) and laid from, in order, for as long as
//! the frame has time ([`A_FRAMES_WORTH`]); what is left is laid from in
//! the frames after, each drawn, before any later move is. **Nothing owed
//! is dropped, and the row is the row it would have been**: the same moves
//! in the same order from the same view, each stamp placed on the surface
//! the stamps before it left. A move is kept with the camera it was made
//! under, since the view may have turned by the frame it is laid in.
//!
//! - **The release waits.** A stroke let go with stamps owed ends when the
//!   last is laid, as a paint stroke whose stamps wait for the shape does
//!   (`app/shape_reading.rs`). The row is one undo entry either way.
//! - **Anything else finishes it first.** An undo, a save, a key, another
//!   press, a brush chosen: whatever is not the frame or the pointer
//!   moving or coming up first has everything owed laid, there and then,
//!   and the stroke ended if it was let go, so that it sees a finished
//!   row. That is the one place a row can still hold the window.
//! - **Frames are asked for while anything is owed** (`app/redraw.rs`,
//!   `Why::Rows`).
//! - **A row owed is a stroke under way** to what waits for a stroke's
//!   end (`Hani::stroke_under_way`, `app/meshing.rs`): the document is not
//!   measured, and so a Dynamic brush not resized, under the stamps still
//!   to come. Asked of the button alone, which is up by then, a row of
//!   eight came out seven (the review of pull request 289).
//! - **A replay is not over while anything is owed** (`app/replay.rs`), and
//!   no crash net is begun (`autosave_due`).
//!
//! Off unless set ([`Rows::budget`]): the application sets it for its
//! window, and a test and a picture lay a move whole, as the relief is
//! read at once where nothing asked for it in the background
//! (`hani_core::paint::ball`).

use std::collections::VecDeque;
use std::time::Duration;

use glam::{Vec2, Vec3};
use hani_core::BrushDirection;
use hani_core::brush::stamp::{Placement, StampError};
use web_time::Instant;

use super::Hani;
use super::phases::Phase;
use crate::camera::OrbitCamera;
use crate::message::{Message, PointerEvent};

/// How many times the pointer's line is halved to find where a step ends.
/// Twelve is a four thousandth of the line: under a hundredth of a
/// millimetre for any drag a viewport has room for.
const HALVINGS: usize = 12;

/// The most stamps one pointer event lays along a stroke. A pointer that
/// jumps the width of the model in one event is a row that long, and no
/// longer than this.
const MOST_A_MOVE: usize = 64;

/// What the status line says while a row of stamps is laid with a brush
/// larger than a stamp may be, and each is held at the largest. The words
/// of one stamp dragged out (`adding::AT_ITS_LARGEST`) tell the user to
/// drag back in, which does nothing to a row.
pub(super) const ROW_AT_ITS_LARGEST: &str = "At its largest: a smaller brush lays smaller stamps";

/// How long a frame goes on beginning stamps of a row: a stamp is begun
/// while less than this has gone on the ones before it in the frame, so a
/// frame lays at least one, and overruns by no more than its last.
///
/// Eight milliseconds, of the fifteen to twenty a feature is landed at
/// (the maintainer, 2026-12-04: "I'm willing to accept 15ms or even 20ms
/// to land a feature"): the remesh of what was laid, the ring and the
/// drawing come out of the rest.
pub(super) const A_FRAMES_WORTH: Duration = Duration::from_millis(8);

/// The most moves kept owed before they are laid without waiting for a
/// frame. Frames stop coming to a window nothing is shown of, and moves
/// may not (`Hani::pointer_in`): they are not kept without limit.
const MOST_OWED: usize = 256;

/// A move of the pointer a row has not caught up with: where it went, and
/// how the model was looked at when it did.
#[derive(Debug, Clone, Copy)]
struct Owed {
    /// Where the pointer was, on its lead (`StudioState::follow`).
    pixel: Vec2,
    direction: BrushDirection,
    camera: OrbitCamera,
    viewport: Vec2,
    /// The surface under the pointer, found when the move was first laid
    /// from: on the surface as the moves before it left it, and not as the
    /// stamps of this one do.
    pointer: Option<Vec3>,
    /// How many steps along its line have been taken, of
    /// [`MOST_A_MOVE`].
    steps: usize,
}

/// What a row in progress keeps between pointer events and frames.
#[derive(Debug, Default)]
pub(super) struct Rows {
    /// Where the next stamp of a row is owed: a point on the surface, and
    /// the pixel it was under.
    trail: Option<(Vec3, Vec2)>,
    /// The moves not yet caught up with, the oldest first.
    owed: VecDeque<Owed>,
    /// The stroke was let go with moves owed: it ends when they are laid.
    ends: bool,
    /// How long a frame goes on beginning stamps, or `None` for as long as
    /// it takes: every move laid whole, as it comes. See the module's
    /// heading.
    pub budget: Option<Duration>,
    /// How long this frame has gone on stamps, and how many steps it took.
    spent: Duration,
    steps: u32,
    /// Stamps have been laid that nothing has meshed.
    unmeshed: bool,
}

impl Rows {
    /// Whether the frame has no time left to begin another stamp in.
    fn out_of_time(&self) -> bool {
        self.budget.is_some_and(|budget| self.steps > 0 && self.spent >= budget)
    }
}

/// What came of one step along a move's line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The row is a step further on, with a stamp laid or without.
    On,
    /// The move is done with: a gap in the model, or a stamp refused.
    Over,
}

/// Whether `message` lets a row's owed stamps go on waiting: the frame,
/// and the pointer moving, coming up or changing its keys. Anything else
/// has them laid first.
pub(super) fn lets_rows_wait(message: &Message) -> bool {
    match message {
        Message::Frame => true,
        Message::Pointer(event) => matches!(
            event,
            PointerEvent::Moved { .. }
                | PointerEvent::Released { .. }
                | PointerEvent::Modifiers { .. }
        ),
        _ => false,
    }
}

impl Hani {
    /// One pointer event of a row of stamps: the image pressed in again and
    /// again along the drag, each at the brush's size, with its top
    /// pointing the way the row is going.
    ///
    /// A stamp is laid where the last one's step ended, once the pointer
    /// has gone a step on from there, because until then there is no
    /// telling which way it should face. So the first is at the press, the
    /// row follows the pointer a step behind, and a press with no drag
    /// lays nothing.
    ///
    /// **Where a step ends is looked for on the screen and not in space.**
    /// The straight line from a stamp toward the pointer cuts under a
    /// curved surface, by 3 mm for a 12 mm step on the starting ball, and
    /// the field cannot bring a point back from there: three voxels under
    /// the surface it is flat and has no gradient to follow. (That was
    /// built first, and a test of a long step found it.) What is always on
    /// the surface is whatever is under a pixel. So the next stamp's place
    /// is the point under the line the pointer drew, from the last stamp's
    /// pixel to where the pointer is now, that is one step from the last
    /// stamp, found by halving.
    ///
    /// Each stamp is a whole gesture of the core's, begun and ended here,
    /// so a row is as many stamps as it looks like and none is pressed
    /// twice. The undo entry is the drag's: one for the row.
    ///
    /// The move is kept and laid from as far as the frame has time: see
    /// the module's heading.
    pub(super) fn stamp_along(&mut self, pixel: Vec2, direction: BrushDirection, start: bool) {
        // A row is a stroke, and can be led like one.
        let pixel = self.studio.follow(pixel, start);
        if start {
            // A press is not a message a row waits through (`update`), so
            // nothing is owed by the time one is here. Were something, it
            // is the row before's, and is laid before this one begins.
            self.finish_owed_rows();
            self.studio.rows.trail = None;
            let Some(point) = self.surface_under(pixel) else {
                return;
            };
            self.arm_recorder();
            self.studio.rows.trail = Some((point, pixel));
            return;
        }
        self.studio.rows.owed.push_back(Owed {
            pixel,
            direction,
            camera: self.camera,
            viewport: self.viewport_size,
            pointer: None,
            steps: 0,
        });
        let all = self.studio.rows.owed.len() > MOST_OWED;
        self.lay_owed_rows(all);
    }

    /// Whether a row has moves it has not caught up with.
    pub(super) fn rows_owed(&self) -> bool {
        !self.studio.rows.owed.is_empty()
    }

    /// The frame's turn at a row: what the frames before had no time for,
    /// as far as this one has, and the frame's time begun again.
    pub(super) fn rows_frame(&mut self) {
        if self.rows_owed() {
            let timed = self.phases.enter(Phase::Edit);
            // The stroke may have been let go: its stamps are still a
            // stroke's, in the frame being timed. See `app/phases.rs`.
            self.phases.count(|frame| frame.stroke = true);
            self.lay_owed_rows(false);
            self.phases.leave(timed);
        }
        let rows = &mut self.studio.rows;
        rows.spent = Duration::ZERO;
        rows.steps = 0;
    }

    /// Lay everything a row owes, here and now, and end its stroke if it
    /// was let go: what any message but the frame and the pointer's moving
    /// does first, so that it sees a finished row.
    pub(super) fn finish_owed_rows(&mut self) {
        if self.rows_owed() {
            self.lay_owed_rows(true);
        }
    }

    /// A stroke released: ended now unless a row has stamps owed, and then
    /// when the last is laid. Whether it is to be ended now.
    pub(super) fn end_stroke_unless_rows_owed(&mut self) -> bool {
        if !self.rows_owed() {
            return true;
        }
        self.studio.rows.ends = true;
        false
    }

    /// Lay from the moves owed, the oldest first, for as long as the frame
    /// has time, or `all` of them; mesh what was laid, unless a later move
    /// of the frame is to; and end the stroke if it was let go and nothing
    /// is owed any more.
    fn lay_owed_rows(&mut self, all: bool) {
        while let Some(mut owed) = self.studio.rows.owed.pop_front() {
            if !self.lay_row_to(&mut owed, all) {
                self.studio.rows.owed.push_front(owed);
                break;
            }
        }
        // **Whichever move laid them.** Of several moves handled together
        // only the last may mesh (`remesh_dirty`), and the last has often
        // laid nothing: asked for only by a move that laid a stamp, the
        // remesh was passed over and the stamp not drawn. See the
        // module's heading.
        if self.studio.rows.unmeshed && !self.batching {
            self.studio.rows.unmeshed = false;
            self.remesh_dirty();
        }
        if self.studio.rows.ends && !self.rows_owed() {
            self.studio.rows.ends = false;
            self.finish_stroke();
        }
    }

    /// Lay stamps along one move's line, from where the row has got to
    /// toward where the pointer was, until it has caught up, the frame is
    /// out of time, or the move is over. Whether the move is done with.
    fn lay_row_to(&mut self, owed: &mut Owed, all: bool) -> bool {
        let Some((mut anchor, mut under)) = self.studio.rows.trail else {
            // The press was off the model: there is no row.
            return true;
        };
        let pointer = match owed.pointer {
            Some(pointer) => pointer,
            None => {
                let found = self.surface_under_from(&owed.camera, owed.viewport, owed.pixel);
                let Some(pointer) = found else {
                    return true;
                };
                owed.pointer = Some(pointer);
                pointer
            }
        };
        // **Held at the largest a stamp may be**, as one stamp dragged out
        // is (`stamp_to`), and the status line says so. With a brush past
        // that the core refused every stamp of the row, so the row laid
        // nothing, and the refusal's words went to a status line the row's
        // prompt covers: the review of pull request 280 laid a row with a
        // brush of 72 voxels at a height of 0.35, where the largest is 62,
        // and moved no voxel. A row with a brush past the largest is the
        // row a brush at the largest lays, its steps with it.
        let largest = hani_core::brush::stamp::largest_radius(
            self.doc.voxel_size(),
            self.studio.stamp_height,
        );
        self.studio.held = self.brush.radius > largest;
        let radius = self.brush.radius.min(largest);
        let step = radius * 2.0 * self.studio.stamp_along;
        let height = radius * self.studio.stamp_height * owed.direction.outward_sign();
        let mut done = true;
        while owed.steps < MOST_A_MOVE {
            if (pointer - anchor).length() < step {
                break;
            }
            if !all && self.studio.rows.out_of_time() {
                done = false;
                break;
            }
            owed.steps += 1;
            let began = Instant::now();
            let came = self.lay_a_step(owed, pointer, &mut anchor, &mut under, radius, height);
            let rows = &mut self.studio.rows;
            rows.spent += began.elapsed();
            rows.steps += 1;
            if came == Step::Over {
                break;
            }
        }
        self.studio.rows.trail = Some((anchor, under));
        done
    }

    /// One step of a row: find where the step from `anchor` ends on the
    /// move's line, press a stamp at `anchor` facing it, and move on to
    /// there.
    fn lay_a_step(
        &mut self,
        owed: &Owed,
        pointer: Vec3,
        anchor: &mut Vec3,
        under: &mut Vec2,
        radius: f32,
        height: f32,
    ) -> Step {
        let step = radius * 2.0 * self.studio.stamp_along;
        let pixel = owed.pixel;
        let on_the_line =
            |app: &Self, at: Vec2| app.surface_under_from(&owed.camera, owed.viewport, at);
        // The furthest point along the pointer's line that is still
        // within a step of this stamp.
        let (mut near, mut far) = (0.0_f32, 1.0_f32);
        for _ in 0..HALVINGS {
            let middle = (near + far) / 2.0;
            match on_the_line(self, under.lerp(pixel, middle)) {
                Some(at) if (at - *anchor).length() < step => near = middle,
                _ => far = middle,
            }
        }
        let next_under = under.lerp(pixel, near);
        let next = on_the_line(self, next_under).filter(|_| near > 0.0);
        let Some(next) = next else {
            // Nothing within a step along that line: a gap in the
            // model, or a drop behind an edge. The row takes up again
            // from under the pointer. NOT UNDER TEST: it wants a model
            // with a gap in it, and the fixtures here are a ball.
            (*anchor, *under) = (pointer, pixel);
            return Step::Over;
        };
        let normal = self.doc.active_volume().gradient_world(*anchor).try_normalize();
        if let Some(normal) = normal {
            let placement =
                Placement { centre: *anchor, normal, up: next - *anchor, radius, height };
            let symmetry = self.framed_symmetry();
            let studio = &mut self.studio;
            studio.gesture.begin();
            let pressed = studio.gesture.apply(
                self.doc.active_volume_mut(),
                &studio.alpha,
                &placement,
                symmetry,
                super::MIRROR_CENTRE,
            );
            studio.gesture.end();
            if pressed == Err(StampError::TooBig) {
                // Laid on the frame, and said for the drag that laid it. See
                // `app/said.rs`.
                self.say("that stamp is too big to press: make the brush smaller".to_string());
                return Step::Over;
            }
            if pressed.is_ok() {
                self.studio.rows.unmeshed = true;
                // Into the frame being timed. See `app/phases.rs`.
                self.phases.count(|frame| frame.stamps += 1);
            }
        }
        (*anchor, *under) = (next, next_under);
        Step::On
    }
}

#[cfg(test)]
mod tests;
