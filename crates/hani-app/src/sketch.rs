// SPDX-License-Identifier: AGPL-3.0-only

//! The sketch: one way to draw a line in the viewport, for every tool that
//! takes one (stage K2 of `docs/SKETCH.md`, issue 387).
//!
//! A sketch is a list of knots in widget pixels, each a corner or smooth,
//! and whether it is closed. It is drawn as one of four shapes, chosen on
//! the bar: a **Line** (press, drag, release), a **Polyline** or a **Curve**
//! (a click for each point; a click on the first closes it, a double click
//! or Enter ends it open) and a **Freehand** line (press, drag, release;
//! released near where it began, it is closed). Nothing is read from how
//! the hand moved: a Line is straight however it got there, and a Freehand
//! line is what was drawn however straight it is, never further from the
//! path than [`FIT_BOUND_PX`].
//!
//! With **Edit** on, a finished sketch stays up to be changed before it is
//! applied: a knot dragged, a knot put on the line by a click there, a knot
//! changed between a corner and smooth by a double click, a knot taken out
//! by dragging it onto its neighbour or by Backspace with the pointer on it.
//!
//! This is the state machine and the geometry on the glass, and it is pure:
//! no camera, no document, no iced. The time of a press comes in as an
//! argument, so that a test sets the clock a double click is read by.
//! `app/sketching.rs` is what holds it and wires it in.

use glam::Vec2;
use hani_core::outline::{self, Knot};
use web_time::{Duration, Instant};

use crate::settings::{Value, by_its_word};

/// How far from the curve its flattening may be, in pixels.
pub const FLATNESS_PX: f32 = 0.25;

/// How near a press must be to a knot, or to the line, to take it: the ring
/// cut's reach for its handles.
pub const KNOT_REACH_PX: f32 = 12.0;

/// How near its start a Freehand line must end to be closed.
pub const CLOSE_REACH_PX: f32 = 28.0;

/// The Douglas-Peucker tolerance a Freehand path is fitted to.
pub const FIT_PX: f32 = 3.0;

/// How far apart, in time and on the glass, two clicks may be and still be
/// one double click.
pub const DOUBLE_CLICK: Duration = Duration::from_millis(400);
pub const DOUBLE_CLICK_PX: f32 = 6.0;

/// The steps a Line's angle is held to with Shift.
pub const ANGLE_STEP_DEGREES: f32 = 15.0;

/// The farthest a fitted Freehand line may be from the path drawn: twice
/// the tolerance it is fitted to (see [`fitted`]).
pub const FIT_BOUND_PX: f32 = 2.0 * FIT_PX;

/// How far apart the points of a Freehand path are kept while it is drawn.
const PATH_SPACING_PX: f32 = 2.0;

/// The shapes, in the order of the bar's strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shape {
    #[default]
    Line,
    Polyline,
    Curve,
    Freehand,
}

impl Shape {
    pub const ALL: [Shape; 4] = [Shape::Line, Shape::Polyline, Shape::Curve, Shape::Freehand];

    /// The name on the strip, and in a status line.
    pub fn name(self) -> &'static str {
        match self {
            Shape::Line => "Line",
            Shape::Polyline => "Polyline",
            Shape::Curve => "Curve",
            Shape::Freehand => "Freehand",
        }
    }

    /// The word in a settings file.
    pub fn key(self) -> &'static str {
        match self {
            Shape::Line => "line",
            Shape::Polyline => "polyline",
            Shape::Curve => "curve",
            Shape::Freehand => "freehand",
        }
    }

    /// Whether its knots are smooth when drawn.
    fn smooth(self) -> bool {
        matches!(self, Shape::Curve | Shape::Freehand)
    }
}

by_its_word!(Shape);

/// What the mask is laid by: a shape, or none for its brush.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaskShape(pub Option<Shape>);

impl MaskShape {
    /// The word for the brush.
    const BRUSH: &str = "brush";
}

/// The shape's word, or the brush's.
impl Value for MaskShape {
    type Range = ();

    fn parsed(text: &str) -> Option<Self> {
        let shape = || Shape::parsed(text).map(Some);
        if text == Self::BRUSH { Some(None) } else { shape() }.map(Self)
    }

    fn written(&self) -> String {
        self.0.map_or(Self::BRUSH, Shape::key).to_string()
    }

    fn held(self, (): &Self::Range) -> Self {
        self
    }

    #[cfg(test)]
    fn ends((): &Self::Range) -> Option<(f32, f32)> {
        None
    }
}

/// What a tool takes from the sketch: the shapes it offers, and whether a
/// sketch may close. What Apply does is the tool's own
/// (`app/sketching.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offer {
    pub shapes: &'static [Shape],
    pub closed: bool,
}

/// The cut: every shape, open or closed.
pub const CUT: Offer = Offer { shapes: &Shape::ALL, closed: true };

/// The mask's shapes: every shape, open or closed, as the cut's.
pub const MASK: Offer = Offer { shapes: &Shape::ALL, closed: true };

/// The revolve's profile: every shape, open or closed. An open one is
/// closed to the axis, a closed one spun as a ring (issue 389).
pub const REVOLVE: Offer = Offer { shapes: &Shape::ALL, closed: true };

/// Part's Line: a parting is one plane.
pub const PART_LINE: Offer = Offer { shapes: &[Shape::Line], closed: false };

/// A brush's stroke: a Line, a Polyline or a Curve, open or closed. A
/// closed one is stroked round the loop (issue 390).
pub const STROKE: Offer =
    Offer { shapes: &[Shape::Line, Shape::Polyline, Shape::Curve], closed: true };

/// A cable's: every shape, open or closed. A closed one is a loop with no
/// ends (issue 571).
pub const CABLE: Offer = Offer { shapes: &Shape::ALL, closed: true };

/// A finished sketch.
#[derive(Debug, Clone, PartialEq)]
pub struct Sketch {
    pub shape: Shape,
    pub knots: Vec<Knot>,
    pub closed: bool,
}

impl Sketch {
    /// The line as drawn and as used: the knots flattened to a quarter
    /// pixel, cleaned of repeated points and of a line that goes out and
    /// straight back.
    pub fn line(&self) -> Vec<Vec2> {
        cleaned(outline::flattened(&self.knots, self.closed, FLATNESS_PX), self.closed)
    }

    /// Whether any two of its points are `slop` apart: a click is not a
    /// sketch.
    pub fn spans(&self, slop: f32) -> bool {
        let line = self.line();
        line.first().is_some_and(|first| line.iter().any(|p| p.distance(*first) >= slop))
    }

    /// The fewest knots it may have: two open, three closed.
    fn fewest(&self) -> usize {
        if self.closed { 3 } else { 2 }
    }
}

/// `points` with no point on the one before it, and no point where the
/// line turns straight back on itself (the tip of an out-and-back), so that
/// what reaches the core never encloses a crack of no width. Closed, the
/// last point is not the first again.
#[contracts::debug_ensures(ret.windows(2).all(|pair| pair[0] != pair[1]))]
pub fn cleaned(points: Vec<Vec2>, closed: bool) -> Vec<Vec2> {
    let near = |a: Vec2, b: Vec2| a.distance_squared(b) <= 1e-6;
    let mut out: Vec<Vec2> = Vec::with_capacity(points.len());
    for point in points {
        if out.last().is_some_and(|last| near(*last, point)) {
            continue;
        }
        out.push(point);
        // The tip of a spike: the line came to the point before this one
        // and goes straight back the way it came.
        while out.len() >= 3 {
            let [a, b, c] = [out[out.len() - 3], out[out.len() - 2], out[out.len() - 1]];
            let (into, back) = (b - a, c - b);
            if into.perp_dot(back).abs() > 1e-4 * into.length() * back.length()
                || into.dot(back) >= 0.0
            {
                break;
            }
            out.remove(out.len() - 2);
            if near(out[out.len() - 2], out[out.len() - 1]) {
                out.pop();
            }
        }
    }
    if closed {
        while out.len() > 1 && near(out[0], out[out.len() - 1]) {
            out.pop();
        }
    }
    out
}

/// Whether a Freehand path's ends are within [`CLOSE_REACH_PX`] of each
/// other, which closes it.
pub fn ends_meet(path: &[Vec2]) -> bool {
    match (path.first(), path.last()) {
        (Some(first), Some(last)) => first.distance(*last) <= CLOSE_REACH_PX,
        _ => false,
    }
}

/// An upright line on the glass at `x`: a Freehand line with either end
/// within `reach` of it stays open, however near its ends are to each
/// other. The revolve's axis, which closes an open line itself: a ball's
/// arc drawn from the axis round and back to it has its ends a ball's
/// width apart, within [`CLOSE_REACH_PX`] for a small one, and closed by
/// its chord it would spin into a ring round a hole (issue 389).
///
/// A small ball's outline drawn a little further off stays open too (issue
/// 412): never further than [`CLOSE_REACH_PX`] from where it began, and with
/// an end nearer the axis than its ends are to each other, which are three
/// quarters as far apart as any of it is from its first point, or more. A
/// small loop let go a little short of its start has its ends near each
/// other and closes, as one that has been further than the reach and come
/// back does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpenBeside {
    pub x: f32,
    pub reach: f32,
}

impl OpenBeside {
    /// Whether either end of `path` is within the reach, or it is as a small
    /// ball's outline is: see the type.
    fn holds_open(&self, path: &[Vec2]) -> bool {
        let (Some(first), Some(last)) = (path.first(), path.last()) else {
            return true;
        };
        let off = (first.x - self.x).abs().min((last.x - self.x).abs());
        let apart = first.distance(*last);
        let furthest = path.iter().map(|point| point.distance(*first)).fold(0.0, f32::max);
        off <= self.reach || off < apart && furthest <= CLOSE_REACH_PX && apart >= 0.75 * furthest
    }
}

/// Whether a Freehand path closes: its ends meet, and neither is held open
/// by `beside`.
fn freehand_closes(path: &[Vec2], beside: Option<OpenBeside>) -> bool {
    ends_meet(path) && !beside.is_some_and(|beside| beside.holds_open(path))
}

/// An open line closed into a region, by the straight line through its two
/// ends: carried on `far` past its first point away from its last, and
/// `far` past its last away from its first, then closed round the half of
/// the picture on one side of that straight line, `far` out. `positive`
/// takes the side the way angles grow in these coordinates: in pixels,
/// whose y runs down, that is the right of the direction from the first
/// point to the last, and its opposite the left.
///
/// No direction is read from the stroke, so a hand's last twitch moves the
/// region by no more than it moves the last point. The two carried ends
/// point opposite ways along one straight line and never meet, so for any
/// two values of `far` past the distance from either end to a point, the
/// region holds that point at both or at neither (the ray from it square to
/// the straight line, away from the closing, meets the same edges). Nothing
/// when the two ends are one point: there is no straight line through them.
pub fn through_ends(line: &[Vec2], far: f32, positive: bool) -> Option<Vec<Vec2>> {
    let (&first, &last) = (line.first()?, line.last()?);
    let along = (last - first).try_normalize()?;
    // The left of `along` on a y-down screen, or with `positive` its right.
    let left = Vec2::new(along.y, -along.x);
    let side = if positive { -left } else { left };
    let (start, end) = (first - along * far, last + along * far);
    let mut out = line.to_vec();
    out.extend([end, end + side * far, start + side * far, start]);
    Some(cleaned(out, true))
}

/// How far an open line must be carried for the region in a view of
/// `size` to be the same however much further it is carried: past the
/// distance from either end to any corner of the view, and to any point of
/// the line. Doubled, for room.
pub fn least_reach(line: &[Vec2], size: Vec2) -> f32 {
    let corners = [Vec2::ZERO, Vec2::new(size.x, 0.0), Vec2::new(0.0, size.y), size];
    let ends = [line.first(), line.last()];
    let mut most: f32 = 0.0;
    for end in ends.into_iter().flatten() {
        for point in corners.iter().chain(line) {
            most = most.max(end.distance(*point));
        }
    }
    2.0 * most
}

/// The knots a Freehand path is fitted to: the path simplified to
/// [`FIT_PX`], each knot smooth, except that both knots of a span whose
/// curve strays more than [`FIT_BOUND_PX`] from the path it stands for are
/// corners, which makes that span straight, within [`FIT_PX`] of its path.
/// A span's curve is decided by its two knots and their neighbours'
/// places, so turning a knot into a corner straightens only the spans it
/// ends and leaves every other as it was measured: no point of the line is
/// further than [`FIT_BOUND_PX`] from the path drawn.
pub fn fitted(path: &[Vec2], closed: bool) -> Vec<Knot> {
    let mut points = outline::simplify(path, FIT_PX);
    if closed && points.len() > 3 && points[points.len() - 1].distance(path[0]) <= FIT_PX {
        points.pop();
    }
    // Where each knot is in the path: the simplified points are the path's
    // own, in order.
    let mut places = Vec::with_capacity(points.len());
    let mut from = 0;
    for point in &points {
        let place = path[from..].iter().position(|p| p == point).map_or(from, |at| from + at);
        places.push(place);
        from = place;
    }
    let mut knots: Vec<Knot> = points.iter().copied().map(Knot::smooth).collect();
    let count = knots.len();
    let mut corners = vec![false; count];
    let mut flat = Vec::new();
    for index in 0..outline::segments(count, closed) {
        let next = (index + 1) % count;
        // The stretch of the path the span stands for; the closing span of a
        // closed path runs on from its last knot to the start.
        let stretch: Vec<Vec2> = if next > index {
            path[places[index]..=places[next]].to_vec()
        } else {
            path[places[index]..].iter().chain(&path[..=places[next]]).copied().collect()
        };
        flat.clear();
        flat.push(knots[index].at);
        outline::flatten_segment(&knots, closed, index, FLATNESS_PX, &mut flat);
        let strays = flat.iter().any(|point| distance_to_path(*point, &stretch) > FIT_BOUND_PX);
        if strays {
            corners[index] = true;
            corners[next] = true;
        }
    }
    for (knot, corner) in knots.iter_mut().zip(corners) {
        knot.smooth = !corner;
    }
    knots
}

/// How far `point` is from the nearest point of `path`, taken as a
/// polyline.
pub fn distance_to_path(point: Vec2, path: &[Vec2]) -> f32 {
    match path {
        [] => f32::INFINITY,
        [only] => point.distance(*only),
        _ => path
            .windows(2)
            .map(|pair| outline::distance_to_segment(point, pair[0], pair[1]))
            .fold(f32::INFINITY, f32::min),
    }
}

/// `to` with the angle from `from` held to steps of fifteen degrees.
pub fn stepped(from: Vec2, to: Vec2) -> Vec2 {
    let offset = to - from;
    let step = ANGLE_STEP_DEGREES.to_radians();
    let angle = (offset.to_angle() / step).round() * step;
    from + Vec2::from_angle(angle) * offset.length()
}

/// Why a gesture that ended drew nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Undrawn {
    /// A Line or a Freehand line let go where it was pressed, here: a
    /// click, and no line.
    Click(Vec2),
    /// An open line too short to be one, or of one point.
    Short,
    /// A closed one that encloses nothing: drawn out and back along itself.
    Empty,
}

/// What came of an event.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Nothing changed.
    Nothing,
    /// What is drawn changed.
    Changed,
    /// The sketch is finished and to be applied.
    Apply(Sketch),
    /// A gesture ended that drew nothing.
    Refused(Undrawn),
    /// What was up was dropped.
    Dropped,
    /// Nothing was up: Escape puts the tool down.
    PutDown,
}

/// A knot held in Edit.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Grab {
    knot: usize,
    pressed: Vec2,
    moved: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
enum State {
    #[default]
    Idle,
    /// A Line, the button down.
    Line { from: Vec2, to: Vec2 },
    /// A Freehand line, the button down: the points kept, each at least
    /// [`PATH_SPACING_PX`] from the last, and where the pointer is now,
    /// which the release adds to them.
    Freehand { path: Vec<Vec2>, pointer: Vec2 },
    /// A Polyline or Curve being placed, a click a point.
    /// `held` is whether the button went down in this state, so that a
    /// release whose press was elsewhere places nothing.
    Placing { shape: Shape, knots: Vec<Vec2>, pointer: Vec2, held: bool },
    /// Finished, up in Edit.
    Up { sketch: Sketch, grab: Option<Grab>, pointer: Vec2 },
}

/// The sketch being drawn or edited, and the last click, for a double one.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sketcher {
    state: State,
    last_click: Option<(Vec2, Instant)>,
    /// What keeps a Freehand line open: see [`OpenBeside`].
    open_beside: Option<OpenBeside>,
}

/// What the layer draws.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    /// The sketch as it would be applied now, with the pointer as its next
    /// point while one is being placed.
    pub sketch: Sketch,
    /// The knots, drawn as dots, in Edit.
    pub knots: bool,
    /// The first point, lit while a release or a click there would close.
    pub lit_first: Option<Vec2>,
}

impl Sketcher {
    /// Whether anything is drawn: a gesture under way, or a sketch up.
    pub fn is_up(&self) -> bool {
        self.state != State::Idle
    }

    /// Whether a finished sketch is up in Edit, for Apply and Drop.
    pub fn editing(&self) -> bool {
        matches!(self.state, State::Up { .. })
    }

    /// Drop whatever is drawn.
    pub fn drop_it(&mut self) {
        self.state = State::Idle;
        self.last_click = None;
    }

    /// What keeps a Freehand line open from now on, or nothing.
    pub fn set_open_beside(&mut self, beside: Option<OpenBeside>) {
        self.open_beside = beside;
    }

    /// A finished sketch put back up in Edit, as a release in Edit leaves
    /// one: a sketch its tool would not apply, kept for the user to mend.
    pub fn put_up(&mut self, sketch: Sketch) {
        let pointer = sketch.knots.last().map_or(Vec2::ZERO, |knot| knot.at);
        self.state = State::Up { sketch, grab: None, pointer };
        self.last_click = None;
    }

    /// The left button down at `at`. The second press of a double click
    /// ends a Polyline or Curve open, kept up in Edit when `edit`.
    pub fn press(&mut self, at: Vec2, now: Instant, shape: Shape, edit: bool, slop: f32) -> Event {
        let double = self.last_click.is_some_and(|(where_, when)| {
            now.saturating_duration_since(when) <= DOUBLE_CLICK
                && where_.distance(at) <= DOUBLE_CLICK_PX
        });
        match &mut self.state {
            State::Idle => {
                self.last_click = None;
                self.state = match shape {
                    Shape::Line => State::Line { from: at, to: at },
                    Shape::Freehand => State::Freehand { path: vec![at], pointer: at },
                    Shape::Polyline | Shape::Curve => {
                        State::Placing { shape, knots: Vec::new(), pointer: at, held: true }
                    }
                };
                Event::Changed
            }
            State::Placing { knots, pointer, held, .. } => {
                *pointer = at;
                if double && knots.len() >= 2 {
                    // Its release finds the sketch gone, or up with no knot
                    // held, and does nothing.
                    return self.finish_placing(false, edit, slop);
                }
                *held = true;
                Event::Changed
            }
            State::Up { sketch, grab, pointer } => {
                *pointer = at;
                let near = nearest_knot(&sketch.knots, at);
                if let Some(knot) = near
                    && double
                {
                    sketch.knots[knot].smooth = !sketch.knots[knot].smooth;
                    self.last_click = None;
                    return Event::Changed;
                }
                if let Some(knot) = near {
                    *grab = Some(Grab { knot, pressed: at, moved: false });
                    return Event::Nothing;
                }
                // On the line: a knot put there, and held.
                if let Some((segment, on)) = nearest_segment(sketch, at)
                    && on.distance(at) <= KNOT_REACH_PX
                {
                    let count = sketch.knots.len();
                    let (a, b) = (sketch.knots[segment], sketch.knots[(segment + 1) % count]);
                    let knot = Knot { at: on, smooth: a.smooth && b.smooth };
                    sketch.knots.insert(segment + 1, knot);
                    *grab = Some(Grab { knot: segment + 1, pressed: at, moved: true });
                    return Event::Changed;
                }
                Event::Nothing
            }
            // A second button, or a second finger, while one is down.
            State::Line { .. } | State::Freehand { .. } => Event::Nothing,
        }
    }

    /// The pointer moved, the button up or down. `shift` holds a Line's
    /// angle to steps.
    pub fn moved(&mut self, at: Vec2, shift: bool) -> Event {
        match &mut self.state {
            State::Idle => Event::Nothing,
            State::Line { from, to } => {
                *to = if shift { stepped(*from, at) } else { at };
                Event::Changed
            }
            State::Freehand { path, pointer } => {
                // The pointer is the line's end until the release, whether
                // or not it is far enough on to be kept, so that what is
                // drawn is what the release takes (issue 388).
                let moved = *pointer != at;
                *pointer = at;
                if path.last().is_none_or(|last| last.distance(at) >= PATH_SPACING_PX) {
                    path.push(at);
                    return Event::Changed;
                }
                if moved { Event::Changed } else { Event::Nothing }
            }
            State::Placing { pointer, .. } => {
                *pointer = at;
                Event::Changed
            }
            State::Up { sketch, grab, pointer } => {
                *pointer = at;
                let Some(held) = grab else {
                    return Event::Nothing;
                };
                if !held.moved && held.pressed.distance(at) < DOUBLE_CLICK_PX {
                    return Event::Nothing;
                }
                held.moved = true;
                sketch.knots[held.knot].at = at;
                Event::Changed
            }
        }
    }

    /// The left button up at `at`. `edit` keeps a finished sketch up rather
    /// than applying it; `closes` says whether the tool takes a closed one.
    pub fn release(
        &mut self,
        at: Vec2,
        now: Instant,
        shift: bool,
        edit: bool,
        closes: bool,
        slop: f32,
    ) -> Event {
        let state = std::mem::take(&mut self.state);
        match state {
            State::Idle => Event::Nothing,
            State::Line { from, .. } => {
                let to = if shift { stepped(from, at) } else { at };
                if from.distance(to) < slop {
                    self.last_click = None;
                    return Event::Refused(Undrawn::Click(from));
                }
                let sketch = Sketch {
                    shape: Shape::Line,
                    knots: vec![Knot::corner(from), Knot::corner(to)],
                    closed: false,
                };
                self.finished(sketch, edit, slop)
            }
            State::Freehand { mut path, .. } => {
                if path.last() != Some(&at) {
                    path.push(at);
                }
                if path.iter().all(|point| point.distance(path[0]) < slop) {
                    self.last_click = None;
                    return Event::Refused(Undrawn::Click(path[0]));
                }
                // Ends within the reach close it, whether or not the pointer
                // ever left the reach: a small loop is a small loop, and its
                // chord of a few pixels says no side. Not so beside an axis,
                // which closes what is open: see [`OpenBeside`].
                let closed = closes && freehand_closes(&path, self.open_beside);
                let sketch =
                    Sketch { shape: Shape::Freehand, knots: fitted(&path, closed), closed };
                self.finished(sketch, edit, slop)
            }
            State::Placing { shape, mut knots, held, .. } => {
                if !held {
                    self.state = State::Placing { shape, knots, pointer: at, held: false };
                    return Event::Nothing;
                }
                self.last_click = Some((at, now));
                let closing = closes && knots.len() >= 3 && knots[0].distance(at) <= KNOT_REACH_PX;
                if !closing && knots.last().is_none_or(|last| last.distance(at) >= DOUBLE_CLICK_PX)
                {
                    knots.push(at);
                }
                self.state = State::Placing { shape, knots, pointer: at, held: false };
                if closing {
                    return self.finish_placing(true, edit, slop);
                }
                Event::Changed
            }
            State::Up { mut sketch, grab, pointer } => {
                let Some(held) = grab else {
                    self.state = State::Up { sketch, grab: None, pointer };
                    return Event::Nothing;
                };
                if !held.moved {
                    self.last_click = Some((at, now));
                } else {
                    // Dropped onto a neighbour: taken out.
                    let count = sketch.knots.len();
                    let neighbours = [(held.knot + count - 1) % count, (held.knot + 1) % count];
                    let onto = neighbours.into_iter().any(|other| {
                        other != held.knot
                            && (sketch.closed || other.abs_diff(held.knot) == 1)
                            && sketch.knots[other].at.distance(at) <= KNOT_REACH_PX
                    });
                    if onto && count > sketch.fewest() {
                        sketch.knots.remove(held.knot);
                    }
                }
                self.state = State::Up { sketch, grab: None, pointer: at };
                Event::Changed
            }
        }
    }

    /// The button's drag ended without its release: nothing is finished or
    /// placed, and nothing applied. A Line or a Freehand line goes. The
    /// points a Polyline or Curve has stay, without the one being placed,
    /// and so does a sketch in Edit, its knot where it was dragged.
    pub fn let_go(&mut self) {
        self.last_click = None;
        match &mut self.state {
            State::Placing { knots, held, .. } if !knots.is_empty() => *held = false,
            State::Idle | State::Line { .. } | State::Freehand { .. } | State::Placing { .. } => {
                self.state = State::Idle;
            }
            State::Up { grab, .. } => *grab = None,
        }
    }

    /// Enter: a Polyline or Curve ended open, or a sketch in Edit applied.
    pub fn enter(&mut self, edit: bool, slop: f32) -> Event {
        match &self.state {
            State::Placing { .. } => self.finish_placing(false, edit, slop),
            State::Up { .. } => self.apply(slop),
            _ => Event::Nothing,
        }
    }

    /// Apply the sketch up in Edit.
    pub fn apply(&mut self, slop: f32) -> Event {
        let State::Up { sketch, .. } = std::mem::take(&mut self.state) else {
            return Event::Nothing;
        };
        self.finished(sketch, false, slop)
    }

    /// Backspace: the last point placed taken back, or in Edit the knot
    /// under the pointer taken out.
    pub fn backspace(&mut self) -> Event {
        match &mut self.state {
            State::Placing { knots, .. } => {
                if knots.pop().is_none() {
                    return Event::Nothing;
                }
                if knots.is_empty() {
                    self.state = State::Idle;
                    return Event::Dropped;
                }
                Event::Changed
            }
            State::Up { sketch, pointer, grab: None } => {
                match nearest_knot(&sketch.knots, *pointer) {
                    Some(knot) if sketch.knots.len() > sketch.fewest() => {
                        sketch.knots.remove(knot);
                        Event::Changed
                    }
                    _ => Event::Nothing,
                }
            }
            _ => Event::Nothing,
        }
    }

    /// Escape: what is drawn dropped, or with nothing drawn, the tool put
    /// down.
    pub fn escape(&mut self) -> Event {
        if self.is_up() {
            self.drop_it();
            Event::Dropped
        } else {
            Event::PutDown
        }
    }

    /// A Polyline or Curve finished: closed on its first point, or ended
    /// open by a double click or Enter.
    fn finish_placing(&mut self, closed: bool, edit: bool, slop: f32) -> Event {
        let State::Placing { shape, knots, .. } = std::mem::take(&mut self.state) else {
            return Event::Nothing;
        };
        if knots.len() < if closed { 3 } else { 2 } {
            return Event::Refused(Undrawn::Short);
        }
        let smooth = shape.smooth();
        let sketch = Sketch {
            shape,
            knots: knots.into_iter().map(|at| Knot { at, smooth }).collect(),
            closed,
        };
        self.finished(sketch, edit, slop)
    }

    /// A sketch finished: up in Edit, or to be applied; refused when it
    /// spans no more than a click, or has too few knots.
    fn finished(&mut self, sketch: Sketch, edit: bool, slop: f32) -> Event {
        self.last_click = None;
        if !sketch.spans(slop) || sketch.knots.len() < sketch.fewest() {
            self.state = State::Idle;
            return Event::Refused(match sketch.closed {
                true => Undrawn::Empty,
                false => Undrawn::Short,
            });
        }
        if edit {
            let pointer = sketch.knots.last().map_or(Vec2::ZERO, |knot| knot.at);
            self.state = State::Up { sketch, grab: None, pointer };
            return Event::Changed;
        }
        self.state = State::Idle;
        Event::Apply(sketch)
    }

    /// What the layer draws, or nothing.
    pub fn picture(&self) -> Option<Picture> {
        match &self.state {
            State::Idle => None,
            State::Line { from, to } => Some(Picture {
                sketch: Sketch {
                    shape: Shape::Line,
                    knots: vec![Knot::corner(*from), Knot::corner(*to)],
                    closed: false,
                },
                knots: false,
                lit_first: None,
            }),
            State::Freehand { path, pointer } => {
                // As the release will take it, which adds the pointer.
                let mut path = path.clone();
                if path.last() != Some(pointer) {
                    path.push(*pointer);
                }
                let closing = freehand_closes(&path, self.open_beside);
                Some(Picture {
                    sketch: Sketch {
                        shape: Shape::Freehand,
                        knots: fitted(&path, closing),
                        closed: closing,
                    },
                    knots: false,
                    lit_first: closing.then_some(path[0]),
                })
            }
            State::Placing { shape, knots, pointer, .. } => {
                let closing = knots.len() >= 3 && knots[0].distance(*pointer) <= KNOT_REACH_PX;
                let smooth = shape.smooth();
                let mut all: Vec<Knot> = knots.iter().map(|at| Knot { at: *at, smooth }).collect();
                if !closing && knots.last() != Some(pointer) {
                    all.push(Knot { at: *pointer, smooth });
                }
                Some(Picture {
                    sketch: Sketch { shape: *shape, knots: all, closed: closing },
                    knots: true,
                    lit_first: closing.then(|| knots[0]),
                })
            }
            State::Up { sketch, .. } => {
                Some(Picture { sketch: sketch.clone(), knots: true, lit_first: None })
            }
        }
    }
}

/// The knot nearest `at` within reach.
fn nearest_knot(knots: &[Knot], at: Vec2) -> Option<usize> {
    knots
        .iter()
        .enumerate()
        .map(|(index, knot)| (index, knot.at.distance(at)))
        .filter(|(_, distance)| *distance <= KNOT_REACH_PX)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}

/// The segment of the sketch whose flattening passes nearest `at`, and the
/// nearest point on it.
fn nearest_segment(sketch: &Sketch, at: Vec2) -> Option<(usize, Vec2)> {
    let mut best: Option<(usize, Vec2, f32)> = None;
    for index in 0..outline::segments(sketch.knots.len(), sketch.closed) {
        let mut piece = vec![sketch.knots[index].at];
        outline::flatten_segment(&sketch.knots, sketch.closed, index, FLATNESS_PX, &mut piece);
        for pair in piece.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let along = b - a;
            let t = if along.length_squared() > 0.0 {
                ((at - a).dot(along) / along.length_squared()).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let on = a + along * t;
            let distance = on.distance(at);
            if best.is_none_or(|(_, _, least)| distance < least) {
                best = Some((index, on, distance));
            }
        }
    }
    best.map(|(index, on, _)| (index, on))
}

#[cfg(test)]
mod tests;
