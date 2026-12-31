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
//! - **What reads or changes the body finishes it first.** An undo, a
//!   save, another press, a brush chosen, a key's command: whatever is not
//!   on the list of what waits first has everything owed laid, there and
//!   then, and the stroke ended if it was let go, so that it sees a
//!   finished row. That is the one place a row can still hold the window.
//!   (A drag of Move, below, is held to a number of locks there.)
//!   What waits (`Class::lets_rows_wait`): the frame; the pointer moving or
//!   coming up, and a finger; the keys held round it changing; and a key
//!   that does nothing of its own. A shortcut's letter is one of those: what
//!   it asks for is a message after it, which is asked in its turn.
//! - **What moves the camera waits too** ([`Hani::rows_wait_for`]): the
//!   wheel, a press of the right or the middle button or on the cube, a
//!   finger, the lens and the SpaceMouse. A move is kept with its own camera,
//!   and one of Move as a place on the body, so the view has no part in what
//!   is left. The view framed on the body does have it laid, for it goes by
//!   how large the body is; and so does a second button pressed in a stroke,
//!   which ends the stroke.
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
//! # A stroke along a sketch waits in the same queue
//!
//! Issue 414. A brush laid along a sketched line is hundreds of moves owed
//! at once, and laid in one message they held the window for up to 724 ms.
//! They are kept here, in the one queue, and laid by the same frames. A row
//! of stamps along the line is the moves of any row. Any other brush's are
//! kept a hand's frame at a time ([`Owed::Line`], [`A_HANDS_MOVES`]),
//! because Smooth's wider move is made once a frame of the pointer's
//! moves (`Hani::end_the_frame`), so that how many moves a frame has is
//! part of what Smooth lays. Here that number is fixed: a frame of the
//! window lays as many of those groups as it has time for, and at least
//! one, and the stroke is the same whatever it had time for.
//!
//! # So does a drag of the Move brush
//!
//! Issue 440. One lock of Move carries the material only so far
//! (`hani_core`'s `max_drag`): three quarters of a voxel with the widest flat
//! middle, and half of that over a mask. A quick drag is many locks an event,
//! and laid two an event at most the rest was dropped, so that the same 4 mm
//! went 0.4 mm in one event and 3.7 in ten (the review of pull request 848).
//!
//! So where the pointer went is kept ([`Owed::Drag`]) and gone to a lock at a
//! time, one lock being one step of a frame's time as one stamp of a row is.
//! **Where the material ends does not depend on how the moves fell into
//! frames**: the same places in the same order, each gone to from where the
//! last lock left it. A place that a later one follows and that would not use
//! the lock up is passed over, which is what the later one would have made of
//! it (`MoveStroke::would_reach_the_limit`). The release waits, as a row's
//! does, and the whole is one undo entry.
//!
//! ## What is owed of a drag is bounded by what it costs to finish
//!
//! A second of scribbling at the widest flat middle over a mask, with a brush
//! of 40 voxels, was owed 1681 locks, and an undo after it held the window
//! for 37 s (the second review of pull request 848). A row's stamps cannot be
//! dropped; the way a drag took can, since only where it ends is kept. So a
//! drag is owed [`Hani::most_locks`] and no more, which is counted in the
//! voxels those visit ([`MOST_VISITS`], [`MOST_LOCKS`]) and not on a clock:
//!
//! - **An undo drops the rest** and does not lay it first
//!   ([`Hani::drop_the_drag_owed`]). The document is the one before the drag,
//!   and redo gives what had been laid. So does a document put in the place
//!   of this one.
//! - **A way past the limit loses its detours, the oldest first**
//!   ([`Hani::owe_a_drag`]), and in the end goes straight to the last place.
//! - **Each lock goes further when the straight way is past it**
//!   ([`Hani::reach_of_a_lock`], `MoveStroke::lock_again`), so that the locks
//!   there may be suffice. The edge of the cross-section stays as it is drawn,
//!   and the wake is a little rougher. Once the hand is done the locks left
//!   are counted down, so that the model does not go on moving after the pen
//!   is up either.
//!
//! What can still take more is a way so long that the locks would have to go
//! further than one may (`LONGEST_SHARE` in the core's `move_stroke.rs`), over
//! a mask a fifth of the radius each; and a brush of which one lock is past the
//! limit by itself. **Symmetry makes both of them common**: a lock is made in
//! every copy, and is counted so, and with eight copies of a brush of 40
//! voxels one lock is past the limit. The way is then as many locks as it has
//! fifths of the radius, and is not cut short: the material ends where the hand
//! was. A press, a tool or a save waits 0.3 s for 18 mm of it over a mask, and
//! 0.4 s with three mirrors (measured for issue 860 on all threads of the
//! build machine; on one thread 0.7 and 1.2 s: `docs/PERFORMANCE.md`).
//!
//! Off unless set ([`Rows::budget`]): the application sets it for its
//! window, and a test and a picture lay a move whole, as the relief is
//! read at once where nothing asked for it in the background
//! (`hani_core::paint::ball`).

use std::collections::VecDeque;
use std::time::Duration;

use glam::{Vec2, Vec3};
use hani_core::brush::compound::Profile;
use hani_core::brush::stamp::{Placement, StampError};
use hani_core::{Brush, BrushDirection};
use web_time::Instant;

use super::Hani;
use super::phases::Phase;
use super::shift_smooths::Begun;
use crate::camera::OrbitCamera;
use crate::message::{Message, PointerEvent};

/// How many times the pointer's line is halved to find where a step ends.
/// Twelve is a four thousandth of the line: under a hundredth of a
/// millimetre for any drag a viewport has room for.
const HALVINGS: usize = 12;

/// How much of a step counts as one: less, and the line dropped behind an
/// edge. On a surface that goes on, the halving ends within a four thousandth
/// of the line of a whole step.
const WHOLE_STEP: f32 = 0.5;

/// How much of a step lies across the surface before a stamp is turned by it
/// and not by the row before: half, which is 60 degrees out of the surface.
const ACROSS: f32 = 0.5;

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
/// drawing come out of the rest. The closed sketch's look at what is seen
/// is done a piece at a time for as long too (`app/sketch_shade.rs`).
pub(super) const A_FRAMES_WORTH: Duration = Duration::from_millis(8);

/// The most moves kept owed. Frames stop coming to a window nothing is
/// shown of, and moves may not (`Hani::pointer_in`): they are not kept
/// without limit. Past it a row's are laid without waiting for a frame, and
/// a drag's first is dropped ([`Hani::owe_a_drag`]).
const MOST_OWED: usize = 256;

/// The most voxels the locks a drag of Move is owed may visit between them:
/// what an undo, a press or a save can have to wait for.
///
/// Arithmetic from what a lock was measured at, 28 to 30 ns a voxel of
/// `MoveStroke::visits` (a brush of 40 voxels, release): about 150 ms, of the
/// fifth of a second in which an answer is still at once. That is 7 locks of
/// a brush of 40 voxels.
const MOST_VISITS: usize = 5_000_000;

/// The most locks a drag of Move is owed, however small the brush. A lock
/// costs more than the voxels it visits: of a brush of 12 voxels 142 took
/// 0.23 s and of one of 5 voxels 823 took 0.35 s, with [`MOST_VISITS`] alone.
const MOST_LOCKS: usize = 100;

/// How many moves of a sketched line are laid as one frame of a hand's: a
/// mouse that reports 240 times a second, over a window drawn 60 times. A
/// hand has two to eight. Only Smooth asks (the module's heading).
pub(super) const A_HANDS_MOVES: usize = 4;

/// What the status line says while a sketched line's stroke is laid.
pub(super) const LAYING: &str = "laying the stroke";

/// What is owed: a move of a row, which is laid from a stamp at a time, one
/// hand's frame of a sketched line, which is laid whole, or a move of the
/// Move brush, which is laid from a lock at a time.
#[derive(Debug, Clone, Copy)]
enum Owed {
    Row(RowMove),
    Line(HandsFrame),
    Drag(DragMove),
}

/// Where one pointer event took the material Move holds, and what it held it
/// with. Kept, and not asked for when it is laid: once the button is up
/// Shift makes another brush of the one in hand (`Hani::effective_brush`),
/// and a key held lets what is owed go on waiting.
#[derive(Debug, Clone, Copy)]
pub(super) struct DragMove {
    pub target: Vec3,
    pub pressure: f32,
    pub brush: Brush,
    pub profile: Profile,
}

/// One hand's frame of a brush's stroke along a sketched line: up to
/// [`A_HANDS_MOVES`] moves handled together, and what the stroke is, which
/// a drag would have held. Laid by `Hani::lay_a_hands_frame`
/// (`app/sketch_stroke.rs`).
#[derive(Debug, Clone, Copy)]
pub(super) struct HandsFrame {
    moves: [Vec2; A_HANDS_MOVES],
    /// How many of `moves` there are: the line's last frame has what is
    /// left.
    count: usize,
    pub(super) direction: BrushDirection,
    pub(super) begun: Begun,
    /// Where the line began.
    pub(super) origin: Vec2,
    pub(super) camera: OrbitCamera,
    pub(super) viewport: Vec2,
}

impl HandsFrame {
    /// Where the pointer goes in this frame.
    pub(super) fn moves(&self) -> &[Vec2] {
        &self.moves[..self.count]
    }
}

/// A stroke along a sketched line, for [`Hani::owe_a_line`].
#[derive(Debug, Clone, Copy)]
pub(super) struct Line<'a> {
    /// Where the pointer goes after the press.
    pub moves: &'a [Vec2],
    pub direction: BrushDirection,
    pub begun: Begun,
    /// Where it was pressed.
    pub origin: Vec2,
    /// A row of the picture in hand, and not a stroke of the brush.
    pub row: bool,
}

/// A move of the pointer a row has not caught up with: where it went, and
/// how the model was looked at when it did.
#[derive(Debug, Clone, Copy)]
struct RowMove {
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

/// Where the next stamp of a row is owed, and which way the row was going.
#[derive(Debug, Clone, Copy)]
struct Trail {
    /// The point on the surface.
    at: Vec3,
    /// The pixel it was under.
    under: Vec2,
    /// The last whole step, for a stamp at an edge, where the line has no
    /// next step to face along. None before the first.
    heading: Option<Vec3>,
    /// The stamp here is laid, and the row waits for the pointer to be past
    /// the drop the line comes to next.
    laid: bool,
}

/// What a row in progress keeps between pointer events and frames.
#[derive(Debug, Default)]
pub(super) struct Rows {
    /// Where the next stamp of a row is owed.
    trail: Option<Trail>,
    /// The moves not yet caught up with, the oldest first.
    owed: VecDeque<Owed>,
    /// The stroke was let go with moves owed: it ends when they are laid.
    ends: bool,
    /// How many locks the rest of a drag has, once the hand is done with it
    /// or something waits for it: counted down from [`Hani::most_locks`].
    left: Option<usize>,
    /// How long a frame goes on beginning stamps, or `None` for as long as
    /// it takes: every move laid whole, as it comes. See the module's
    /// heading.
    pub budget: Option<Duration>,
    /// How long this frame has gone on stamps, and how many steps it took.
    spent: Duration,
    steps: u32,
    /// Stamps have been laid that nothing has meshed.
    unmeshed: bool,
    /// What is owed is a sketched line's stroke, which the status line says
    /// (`Hani::status_shown`).
    line: bool,
    /// A hand's frame of a line is being laid: what it laid is meshed with
    /// the rest of the window's frame, and not by it (`remesh_dirty`).
    pub laying: bool,
}

impl Rows {
    /// Whether the frame has no time left to begin another stamp in.
    fn out_of_time(&self) -> bool {
        self.budget.is_some_and(|budget| self.steps > 0 && self.spent >= budget)
    }

    /// Something was laid that took this long, since `began`.
    fn took(&mut self, began: Instant) {
        self.spent += began.elapsed();
        self.steps += 1;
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

/// Whether `message` lets what is owed go on waiting: the frame, the
/// pointer moving or coming up, a finger, the wheel, the keys held changing,
/// and a key that does nothing of its own. Anything else has it laid first,
/// but for what [`Hani::rows_wait_for`] adds.
pub(super) fn lets_rows_wait(message: &Message) -> bool {
    message.class().lets_rows_wait()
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
            // Nothing is owed: a press has it laid first, as a message
            // (`update`) and as one that is not (`Hani::on_pointer`).
            self.studio.rows.trail = None;
            let Some(point) = self.surface_under(pixel) else {
                return;
            };
            self.arm_recorder();
            self.studio.rows.trail =
                Some(Trail { at: point, under: pixel, heading: None, laid: false });
            return;
        }
        self.owe_a_row_move(pixel, direction);
        let all = self.studio.rows.owed.len() > MOST_OWED;
        self.lay_owed_rows(all);
    }

    /// Keep a move of a row, under the view it is made in.
    fn owe_a_row_move(&mut self, pixel: Vec2, direction: BrushDirection) {
        self.studio.rows.owed.push_back(Owed::Row(RowMove {
            pixel,
            direction,
            camera: self.camera,
            viewport: self.viewport_size,
            pointer: None,
            steps: 0,
        }));
    }

    /// Keep a whole sketched line's moves, in the order the pointer would
    /// make them, and lay from them as far as this frame has time. The
    /// press is laid already (`Hani::lay_stroke_along`), and the caller
    /// ends the stroke as a release does.
    #[contracts::debug_requires(!self.rows_owed(), "a stroke before the line is not finished")]
    pub(super) fn owe_a_line(&mut self, line: Line<'_>) {
        if line.row {
            for &pixel in line.moves {
                self.owe_a_row_move(pixel, line.direction);
            }
        } else {
            for group in line.moves.chunks(A_HANDS_MOVES) {
                let mut moves = [Vec2::ZERO; A_HANDS_MOVES];
                moves[..group.len()].copy_from_slice(group);
                self.studio.rows.owed.push_back(Owed::Line(HandsFrame {
                    moves,
                    count: group.len(),
                    direction: line.direction,
                    begun: line.begun,
                    origin: line.origin,
                    camera: self.camera,
                    viewport: self.viewport_size,
                }));
            }
        }
        self.studio.rows.line = true;
        let timed = self.phases.enter(Phase::Edit);
        self.phases.count(|frame| frame.stroke = true);
        self.lay_owed_rows(false);
        self.phases.leave(timed);
    }

    /// Keep a move of the Move brush, and lay from what is kept as far as
    /// this frame has time.
    pub(super) fn owe_a_drag(&mut self, drag: DragMove) {
        self.studio.rows.owed.push_back(Owed::Drag(drag));
        // Past what may be owed the oldest are dropped: the way there is
        // straighter, and ends in the same place.
        while self.studio.rows.owed.len() > 1
            && (self.studio.rows.owed.len() > MOST_OWED || self.owes_too_long_a_way())
        {
            self.studio.rows.owed.pop_front();
        }
        self.lay_owed_rows(false);
    }

    /// The most locks a drag may be owed, or `None` where every move is laid
    /// whole as it comes ([`Rows::budget`]).
    fn most_locks(&self) -> Option<usize> {
        self.studio.rows.budget?;
        let visits = self.move_stroke.visits(self.doc.voxel_size()).max(1);
        Some((MOST_VISITS / visits).clamp(1, MOST_LOCKS))
    }

    /// How far the material Move holds has still to go: to `next`, if that is
    /// taken off the queue already, and then by way of every place owed.
    fn way_owed(&self, next: Option<&DragMove>) -> f32 {
        let Some(grab) = self.move_grab else {
            return 0.0;
        };
        let owed = self.studio.rows.owed.iter().filter_map(|owed| match owed {
            Owed::Drag(drag) => Some(drag),
            _ => None,
        });
        let mut places = next.into_iter().chain(owed);
        let Some(first) = places.next() else {
            return 0.0;
        };
        let holds = grab + self.move_stroke.applied();
        let way = self.move_stroke.way(holds, first.target, first.pressure);
        let (way, _) = places.fold((way, first.target), |(way, from), drag| {
            (way + from.distance(drag.target), drag.target)
        });
        way
    }

    /// Whether the way owed is more than the locks there may be go with no
    /// fold.
    fn owes_too_long_a_way(&self) -> bool {
        self.most_locks()
            .is_some_and(|most| self.way_owed(None) > most as f32 * self.move_stroke.a_lock())
    }

    /// How far the next lock of a drag has to go for the locks it still has
    /// to suffice, `drag` being the move it is laid for.
    pub(super) fn reach_of_a_lock(&self, drag: &DragMove) -> f32 {
        let Some(most) = self.most_locks() else {
            return 0.0;
        };
        self.way_owed(Some(drag)) / self.studio.rows.left.unwrap_or(most).max(1) as f32
    }

    /// Give up what a drag of Move still owes, and end its stroke if it was
    /// let go: for an undo, and for a document that goes. A row's stamps and a
    /// sketched line's are not given up.
    ///
    /// One lock is laid of a drag of which nothing was: with no entry of its
    /// own, an undo would take back the stroke before it.
    pub(super) fn drop_the_drag_owed(&mut self) {
        let Some(&Owed::Drag(last)) = self.studio.rows.owed.back() else {
            return;
        };
        self.studio.rows.owed.clear();
        if self.move_stroke.applied() == Vec3::ZERO {
            self.lay_a_lock(&last);
            self.studio.rows.unmeshed = true;
        }
        self.lay_all_that_is_owed();
    }

    /// Lay what of a Move's drag was left to a later move of the frame, when
    /// none is to come: as far as the frame has time, like any other.
    pub(super) fn lay_the_frames_drag(&mut self) {
        if self.move_stroke.is_active() {
            self.lay_owed_rows(false);
        }
    }

    /// Where the last of the drag owed goes, if any is.
    pub(super) fn last_owed_drag(&self) -> Option<Vec3> {
        match self.studio.rows.owed.back() {
            Some(Owed::Drag(drag)) => Some(drag.target),
            _ => None,
        }
    }

    /// Whether there are moves not caught up with: a row's, a sketched
    /// line's, or the Move brush's.
    pub(super) fn rows_owed(&self) -> bool {
        !self.studio.rows.owed.is_empty()
    }

    /// Whether what is owed goes on waiting at `message`: [`lets_rows_wait`],
    /// and what of a press and of the View menu only moves the camera.
    pub(super) fn rows_wait_for(&self, message: &Message) -> bool {
        match message {
            Message::Pointer(PointerEvent::Pressed { button, position, .. }) => {
                self.only_moves_the_view(*button, Vec2::new(position.x, position.y))
            }
            Message::Lens(_) => true,
            message => lets_rows_wait(message),
        }
    }

    /// Whether a stroke along a sketched line is still being laid.
    pub(super) fn laying_a_line(&self) -> bool {
        self.studio.rows.line && self.rows_owed()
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

    /// Lay everything owed, here and now, and end its stroke if it was let
    /// go: what any message that does not let it wait
    /// ([`Hani::rows_wait_for`]) does first, so that it sees a finished stroke.
    ///
    /// Meshed too, asked from among several moves handled together or not:
    /// what asks for it here is about to change what the rest is laid with.
    pub(super) fn finish_owed_rows(&mut self) {
        if !self.rows_owed() {
            return;
        }
        let line = self.studio.rows.line;
        // The rest of a drag is held to the locks it may take.
        if self.studio.rows.left.is_none() {
            self.studio.rows.left = self.most_locks();
        }
        self.lay_all_that_is_owed();
        // A line of paint may have left stamps waiting for the shape, which
        // whoever asked has already had laid once (`update`).
        if line {
            self.finish_waiting_stamps();
        }
    }

    /// [`Hani::lay_owed_rows`], all of them, and meshed though several moves
    /// are being handled together.
    fn lay_all_that_is_owed(&mut self) {
        let batching = std::mem::replace(&mut self.batching, false);
        self.lay_owed_rows(true);
        self.batching = batching;
    }

    /// A stroke released: ended now unless some of it is owed, and then when
    /// the last is laid. Whether it is to be ended now.
    pub(super) fn end_stroke_unless_rows_owed(&mut self) -> bool {
        self.lay_the_frames_drag();
        if !self.rows_owed() {
            return true;
        }
        self.studio.rows.ends = true;
        self.studio.rows.left = self.most_locks();
        false
    }

    /// Lay from the moves owed, the oldest first, for as long as the frame
    /// has time, or `all` of them; mesh what was laid, unless a later move
    /// of the frame is to; and end the stroke if it was let go and nothing
    /// is owed any more.
    pub(super) fn lay_owed_rows(&mut self, all: bool) {
        while let Some(mut owed) = self.studio.rows.owed.pop_front() {
            let done = match &mut owed {
                Owed::Row(row) => self.lay_row_to(row, all),
                Owed::Drag(drag) => self.lay_drag_to(drag, all),
                Owed::Line(_) if !all && self.studio.rows.out_of_time() => false,
                Owed::Line(group) => {
                    let began = Instant::now();
                    self.studio.rows.laying = true;
                    self.lay_a_hands_frame(group);
                    let rows = &mut self.studio.rows;
                    rows.laying = false;
                    rows.unmeshed = true;
                    rows.took(began);
                    true
                }
            };
            if !done {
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
            // The ring stands where Move holds the material, for as long as
            // the button is down: the stroke's, and not one that turns the
            // view after it.
            if self.move_grab.is_some() && self.drag.is_some_and(|drag| drag.kind.is_a_stroke()) {
                self.hover = self.move_grab;
                self.refresh_overlay();
            }
        }
        if self.rows_owed() {
            return;
        }
        self.studio.rows.left = None;
        let ended = std::mem::take(&mut self.studio.rows.ends);
        if ended {
            self.finish_stroke();
        }
        if std::mem::take(&mut self.studio.rows.line) || ended {
            // The surface under a pointer that has not moved since is not
            // where it was.
            if let Some(at) = self.cursor {
                self.refresh_hover(at);
            }
            self.refresh_overlay();
        }
    }

    /// Take the material Move holds to where one move took it, a lock at a
    /// time, until it is there or the frame is out of time. Whether the move
    /// is done with.
    ///
    /// A move that does not use the lock up is laid over by the next one,
    /// which warps the same locked field anew. So it is not laid when there
    /// is a next one, and waits for one while more of the frame's moves are
    /// to come.
    fn lay_drag_to(&mut self, drag: &DragMove, all: bool) -> bool {
        loop {
            if !self.move_stroke.would_reach_the_limit(drag.target, drag.pressure) {
                if self.rows_owed() {
                    return true;
                }
                if self.batching {
                    return false;
                }
            }
            if !all && self.studio.rows.out_of_time() {
                return false;
            }
            let began = Instant::now();
            let there = self.lay_a_lock(drag);
            self.studio.rows.left = self.studio.rows.left.map(|left| left.saturating_sub(1));
            self.studio.rows.unmeshed = true;
            self.studio.rows.took(began);
            if there {
                return true;
            }
        }
    }

    /// Lay stamps along one move's line, from where the row has got to
    /// toward where the pointer was, until it has caught up, the frame is
    /// out of time, or the move is over. Whether the move is done with.
    fn lay_row_to(&mut self, owed: &mut RowMove, all: bool) -> bool {
        let Some(mut trail) = self.studio.rows.trail else {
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
            if (pointer - trail.at).length() < step {
                break;
            }
            if !all && self.studio.rows.out_of_time() {
                done = false;
                break;
            }
            owed.steps += 1;
            let began = Instant::now();
            let came = self.lay_a_step(owed, pointer, &mut trail, radius, height);
            self.studio.rows.took(began);
            if came == Step::Over {
                break;
            }
        }
        self.studio.rows.trail = Some(trail);
        done
    }

    /// One step of a row: find where the step from the trail ends on the
    /// move's line, press a stamp at the trail facing it, and move on to
    /// there.
    ///
    /// **Each place is pressed once.** Where the line leaves an edge the
    /// furthest point within a step is the edge itself, however often it is
    /// asked for: the row pressed there again and again and climbed its own
    /// pile, 48 mm of it off a cube (issue 294).
    ///
    /// **Past the drop the row goes on a step further along the screen**, and
    /// waits for the pointer to be that far. The first of the line past it
    /// will not do: that is a step away in depth, and the drop is as often as
    /// not the side of a stamp this row laid, so that the row went from the
    /// top of one to the ground behind it and back, and climbed as before.
    fn lay_a_step(
        &mut self,
        owed: &RowMove,
        pointer: Vec3,
        trail: &mut Trail,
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
            match on_the_line(self, trail.under.lerp(pixel, middle)) {
                Some(at) if (at - trail.at).length() < step => near = middle,
                _ => far = middle,
            }
        }
        // Not the row's own pixel, where the surface may have risen since.
        let whole = on_the_line(self, trail.under.lerp(pixel, near))
            .filter(|next| near > 0.0 && (*next - trail.at).length() >= step * WHOLE_STEP);
        let ahead = whole.map(|next| next - trail.at);
        let normal = self.doc.active_volume().gradient_world(trail.at).try_normalize();
        if let Some(normal) = normal.filter(|_| !trail.laid) {
            let up = facing(normal, ahead, trail.heading, pointer - trail.at);
            let placement = Placement { centre: trail.at, normal, up, radius, height };
            let symmetry = self.framed_symmetry();
            let studio = &mut self.studio;
            studio.gesture.begin();
            let pressed = studio.gesture.apply(
                self.brush_scratch.settle(self.doc.active_volume_mut()),
                &studio.alpha,
                &placement,
                symmetry,
                super::MIRROR_CENTRE,
            );
            studio.gesture.end();
            // `lay` holds the radius to the largest that is pressed.
            debug_assert_ne!(pressed, Err(StampError::TooBig), "a held stamp was refused");
            if pressed.is_ok() {
                self.studio.rows.unmeshed = true;
                // Into the frame being timed. See `app/phases.rs`.
                self.phases.count(|frame| frame.stamps += 1);
            }
        }
        if let Some(next) = whole {
            *trail = Trail {
                at: next,
                under: trail.under.lerp(pixel, near),
                heading: ahead,
                laid: false,
            };
            return Step::On;
        }
        trail.laid = true;
        let a_step = step / owed.camera.world_per_pixel(trail.at, owed.viewport.y);
        let line = pixel - trail.under;
        if line.length() < a_step {
            return Step::Over;
        }
        let past = trail.under + line.normalize() * a_step;
        let (at, under, came) = match on_the_line(self, past) {
            Some(at) => (at, past, Step::On),
            // A gap in the model: from under the pointer.
            None => (pointer, pixel, Step::Over),
        };
        (trail.at, trail.under, trail.laid) = (at, under, false);
        came
    }
}

/// Which way up a stamp of a row is laid on a surface that faces `normal`:
/// along the step `ahead` of it. Where there is none, or it runs nearly into
/// the surface, as over a sharp edge, along whichever of it and the row's
/// `heading` before the edge lies more across the surface; and with neither,
/// `toward` the pointer.
fn facing(normal: Vec3, ahead: Option<Vec3>, heading: Option<Vec3>, toward: Vec3) -> Vec3 {
    let across = |way: Vec3| way.normalize_or_zero().reject_from_normalized(normal).length();
    match (ahead, heading) {
        (Some(ahead), Some(heading))
            if across(ahead) < ACROSS && across(heading) > across(ahead) =>
        {
            heading
        }
        (Some(ahead), _) => ahead,
        (None, Some(heading)) if across(heading) >= across(toward) => heading,
        (None, _) => toward,
    }
}

#[cfg(test)]
mod drag_tests;
#[cfg(test)]
mod tests;
