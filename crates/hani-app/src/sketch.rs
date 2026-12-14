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
//! line is what was drawn however straight it is.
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

/// How far back from an end its direction is measured, for carrying an open
/// line on past it.
pub const TAIL_PX: f32 = 16.0;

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

    pub fn from_key(key: &str) -> Option<Shape> {
        Shape::ALL.into_iter().find(|shape| shape.key() == key)
    }

    /// Whether its knots are smooth when drawn.
    fn smooth(self) -> bool {
        matches!(self, Shape::Curve | Shape::Freehand)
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

/// Part's Line: a parting is one plane.
pub const PART_LINE: Offer = Offer { shapes: &[Shape::Line], closed: false };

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

/// The direction an open line runs out at its end (`at_end`) or, walking it
/// backwards, at its start, measured over the last `over` pixels of it:
/// steadier than the last segment, which a hand's last twitch decides.
pub fn tail(line: &[Vec2], at_end: bool, over: f32) -> Option<Vec2> {
    let ordered: Vec<Vec2> =
        if at_end { line.iter().rev().copied().collect() } else { line.to_vec() };
    let tip = *ordered.first()?;
    let mut back = tip;
    let mut walked = 0.0;
    for pair in ordered.windows(2) {
        let step = pair[0].distance(pair[1]);
        if walked + step >= over {
            back = pair[0] + (pair[1] - pair[0]) * ((over - walked) / step);
            break;
        }
        walked += step;
        back = pair[1];
    }
    (tip - back).try_normalize()
}

/// An open line closed into a region: carried on past each end along its
/// tail by `far`, then round a circle twice that far from the middle of its
/// box, the way that keeps the region on one side of the line as drawn.
/// `positive` closes it turning the way angles grow in these coordinates:
/// in pixels, whose y runs down, that is the right of the direction drawn,
/// and its opposite the left.
pub fn carried_round(line: &[Vec2], far: f32, positive: bool) -> Option<Vec<Vec2>> {
    let (&first, &last) = (line.first()?, line.last()?);
    let start = first + tail(line, false, TAIL_PX)? * far;
    let end = last + tail(line, true, TAIL_PX)? * far;
    let (low, high) = line
        .iter()
        .fold((Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)), |(low, high), p| {
            (low.min(*p), high.max(*p))
        });
    let middle = (low + high) * 0.5;
    let radius = 2.0 * far + (high - low).length();
    let angle = |p: Vec2| (p - middle).to_angle();
    let (from, to) = (angle(end), angle(start));
    let tau = std::f32::consts::TAU;
    let turn = if positive { (to - from).rem_euclid(tau) } else { -(from - to).rem_euclid(tau) };
    let mut out = line.to_vec();
    out.push(end);
    // A point every twelfth of a turn at most, so that the arc stays far
    // outside everything between its points.
    let pieces = ((turn.abs() / (tau / 12.0)).ceil() as usize).max(1);
    for piece in 0..=pieces {
        let at = from + turn * piece as f32 / pieces as f32;
        out.push(middle + Vec2::from_angle(at) * radius);
    }
    out.push(start);
    Some(cleaned(out, true))
}

/// `to` with the angle from `from` held to steps of fifteen degrees.
pub fn stepped(from: Vec2, to: Vec2) -> Vec2 {
    let offset = to - from;
    let step = ANGLE_STEP_DEGREES.to_radians();
    let angle = (offset.to_angle() / step).round() * step;
    from + Vec2::from_angle(angle) * offset.length()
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
    /// A gesture ended that drew nothing: a click, or too few points.
    Refused,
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
    /// A Freehand line, the button down.
    Freehand { path: Vec<Vec2> },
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
                    Shape::Freehand => State::Freehand { path: vec![at] },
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
            State::Freehand { path } => {
                if path.last().is_none_or(|last| last.distance(at) >= PATH_SPACING_PX) {
                    path.push(at);
                    return Event::Changed;
                }
                Event::Nothing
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
                let sketch = Sketch {
                    shape: Shape::Line,
                    knots: vec![Knot::corner(from), Knot::corner(to)],
                    closed: false,
                };
                self.finished(sketch, edit, slop)
            }
            State::Freehand { mut path } => {
                if path.last() != Some(&at) {
                    path.push(at);
                }
                let start = path[0];
                let went = path.iter().map(|p| p.distance(start)).fold(0.0, f32::max);
                let closed =
                    closes && went > CLOSE_REACH_PX && at.distance(start) <= CLOSE_REACH_PX;
                let mut fitted = outline::simplify(&path, FIT_PX);
                if closed && fitted.len() > 3 && fitted[fitted.len() - 1].distance(start) <= FIT_PX
                {
                    fitted.pop();
                }
                let sketch = Sketch {
                    shape: Shape::Freehand,
                    knots: fitted.into_iter().map(Knot::smooth).collect(),
                    closed,
                };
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
            return Event::Refused;
        }
        let smooth = shape.smooth();
        let sketch = Sketch {
            shape,
            knots: knots.into_iter().map(|at| Knot { at, smooth }).collect(),
            closed,
        };
        self.finished(sketch, edit, slop)
    }

    /// A sketch finished: up in Edit, or to be applied; refused when it is
    /// a click.
    fn finished(&mut self, sketch: Sketch, edit: bool, slop: f32) -> Event {
        self.last_click = None;
        if !sketch.spans(slop) || sketch.knots.len() < sketch.fewest() {
            self.state = State::Idle;
            return Event::Refused;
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
            State::Freehand { path } => {
                let start = path[0];
                let pointer = *path.last().unwrap_or(&start);
                let went = path.iter().map(|p| p.distance(start)).fold(0.0, f32::max);
                let closing = went > CLOSE_REACH_PX && pointer.distance(start) <= CLOSE_REACH_PX;
                Some(Picture {
                    sketch: Sketch {
                        shape: Shape::Freehand,
                        knots: outline::simplify(path, FIT_PX)
                            .into_iter()
                            .map(Knot::smooth)
                            .collect(),
                        closed: closing,
                    },
                    knots: false,
                    lit_first: closing.then_some(start),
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
