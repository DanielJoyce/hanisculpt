// SPDX-License-Identifier: AGPL-3.0-only

//! What the layer shades for a closed sketch: each surface point seen whose
//! material the cut or the mask will take (issue 399, the maintainer's
//! "shade what goes", 2026-12-20).
//!
//! A closed sketch is cut as a prism along the view, laid at the depth of
//! what its outline circles (`Hani::closed_cutter`). In perspective the
//! prism is not the cone from the eye that the outline on the glass is, so
//! the outline shaded on the glass was not what went: of the Freehand U the
//! review drew, 176 of 325 points shaded stayed and 76 not shaded went.
//! So the layer no longer shades the outline. It asks the cutter.
//!
//! * **What is seen**: the first surface of the drawn bodies under a grid of
//!   points [`STEP_PX`] apart over the view, one ray each, worked out on
//!   every core, and only under the part of the view the shading can be in
//!   ([`Hani::shading_window`]). What a point shows is kept ([`SeenCache`])
//!   while the view, the viewport, the history and the bodies drawn stay as
//!   they were, so a line that grows looks only under what it has newly
//!   reached; it is looked at afresh for each new sketch.
//! * **A frame's worth to a frame**: the look under a line just closed, or
//!   after the view rests, is longer than a frame (about 200 to 250 ms
//!   on the starting ball at 1080p, `docs/PERFORMANCE.md`), so it is done
//!   [`LOOK_PIECE`] rays at a time for as long as the frame has
//!   (`Sketching::look_budget`, a row of stamps' `A_FRAMES_WORTH`), the line
//!   drawn alone until it is done, and frames asked for until then
//!   (`Why::Look`); a frame that spent half its budget on the look leaves
//!   the shading to the next. Not on a thread with a copy of the bodies, as
//!   the smoothing is: a copy of the starting ball was 9 to 11 ms on the
//!   frame's thread and of the review's finer one about 90 when this was
//!   chosen (its paint and its mask are still copied whole, issue 661), and
//!   the key above already drops what was looked at for a view or a document
//!   that has gone. In a test it is whole at once.
//! * **Not while the view moves** (`Hani::view_moving`): what was seen is
//!   then of another view, and a shading of it would lie. The layer shows
//!   the line alone until the view rests, and looks once then.
//! * **What goes**: at each move the cutter is built by
//!   `Hani::closed_cutter`, the one rule the cut and the mask apply, and
//!   each point seen is asked of it ([`Sweep::takes`]). A point with no
//!   surface under it is not shaded, for nothing there goes. For the cut, a
//!   point its body's mask spares ([`hani_core::mask::masked`], the line the
//!   mask draws) is not shaded either, for the cut leaves it.
//! * **The region**: marching squares trace the edge between points taken
//!   and not, across each side of a cell where the cutter's value is
//!   nothing, read between its two ends; outlines filled even-odd. The edge
//!   is never more than a step from where it is (arithmetic: it lies on the
//!   side of a cell whose ends disagree), and on a smooth surface far less.

use super::*;
use crate::app::cutting::nearest_surface_of;
use crate::app::sketching::ViewAxes;
use hani_core::{Projection, Side, Sweep};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use web_time::Instant;

/// Pixels between the points the view is looked at under. A view of
/// 1600 by 1000 is 401 by 251 of them, 100,651 (arithmetic); only those
/// under [`Hani::shading_window`] are looked at.
pub(super) const STEP_PX: f32 = 4.0;

/// Points looked at together on every core, between which the frame asks
/// whether it has time for more: 256 rays, about 0.45 ms on the starting
/// ball at 1080p on twelve cores and 0.9 ms on the review's finer one (the
/// whole look, about 230 and 450 ms in `docs/PERFORMANCE.md`, over the 509
/// pieces of its window: arithmetic), so a frame overruns its budget by
/// little; and on one core, in the browser, about twelve times that.
const LOOK_PIECE: usize = 256;

/// Steps the window is grown by on every side, so that each cell on the
/// edge of what is taken has both its ends looked at.
const WINDOW_MARGIN: i32 = 2;

/// What the picture of the view was taken of: when any of it changes, what
/// is seen may have.
#[derive(Debug, Clone, PartialEq)]
struct Looked {
    frame: ViewAxes,
    size: Vec2,
    revision: u64,
    bodies: Vec<NodeId>,
}

/// What one point of the grid shows.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shows {
    /// Not looked at yet.
    Unlooked,
    /// No surface under it.
    Nothing,
    /// The first surface under it, on the body at this place among those
    /// of [`Looked::bodies`] that are there.
    Surface(Vec3, usize),
}

/// What is seen under each point of a grid over the view, the point at
/// column `i` and row `j` being the pixel `(i, j) * STEP_PX`, as far as it
/// has been looked at.
#[derive(Debug)]
struct Seen {
    looked: Looked,
    columns: usize,
    rows: usize,
    points: Vec<Shows>,
}

/// A box of the grid, its first and last column and row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Window {
    columns: (usize, usize),
    rows: (usize, usize),
}

impl Window {
    fn width(&self) -> usize {
        self.columns.1 - self.columns.0 + 1
    }

    fn height(&self) -> usize {
        self.rows.1 - self.rows.0 + 1
    }

    /// The column and row of each point, row by row.
    fn points(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        (self.rows.0..=self.rows.1)
            .flat_map(move |j| (self.columns.0..=self.columns.1).map(move |i| (i, j)))
    }
}

impl Seen {
    fn new(looked: Looked) -> Self {
        let columns = (looked.size.x / STEP_PX).ceil().max(0.0) as usize + 1;
        let rows = (looked.size.y / STEP_PX).ceil().max(0.0) as usize + 1;
        Seen { looked, columns, rows, points: vec![Shows::Unlooked; columns * rows] }
    }

    /// The grid's points under the pixels from `low` to `high`, grown by
    /// [`WINDOW_MARGIN`]; nothing where that is off the grid.
    fn window(&self, low: Vec2, high: Vec2) -> Option<Window> {
        let last = |count: usize| count as i32 - 1;
        let clamp = |at: f32, count: usize| (at as i32).clamp(-1, count as i32);
        let first_column = clamp((low.x / STEP_PX).floor(), self.columns) - WINDOW_MARGIN;
        let last_column = clamp((high.x / STEP_PX).ceil(), self.columns) + WINDOW_MARGIN;
        let first_row = clamp((low.y / STEP_PX).floor(), self.rows) - WINDOW_MARGIN;
        let last_row = clamp((high.y / STEP_PX).ceil(), self.rows) + WINDOW_MARGIN;
        if last_column < 0
            || last_row < 0
            || first_column > last(self.columns)
            || first_row > last(self.rows)
        {
            return None;
        }
        let within = |at: i32, count: usize| at.clamp(0, last(count)) as usize;
        Some(Window {
            columns: (within(first_column, self.columns), within(last_column, self.columns)),
            rows: (within(first_row, self.rows), within(last_row, self.rows)),
        })
    }
}

/// What is seen, kept: one grid, so it is bounded, and begun again
/// whenever what it was taken of has changed. Not cloned with the rest of
/// the sketch's state: a clone looks afresh.
#[derive(Default)]
pub(super) struct SeenCache {
    kept: Mutex<Option<Seen>>,
    /// The last drawing left its look unfinished: a reason for frames.
    owed: AtomicBool,
}

impl SeenCache {
    /// Look afresh at the next shading.
    pub(super) fn forget(&self) {
        *self.kept.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.owe(false);
    }

    /// Whether the last drawing of a closed sketch left points under its
    /// shading unlooked at, so that it showed the line alone: frames are
    /// asked for until it is finished (`Why::Look`).
    pub(super) fn owed(&self) -> bool {
        self.owed.load(Ordering::Relaxed)
    }

    pub(super) fn owe(&self, owed: bool) {
        self.owed.store(owed, Ordering::Relaxed);
    }

    /// How many points have been looked at, for a test.
    #[cfg(test)]
    pub(super) fn looked_at(&self) -> usize {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.as_ref()
            .map_or(0, |seen| seen.points.iter().filter(|shows| **shows != Shows::Unlooked).count())
    }
}

impl Clone for SeenCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl std::fmt::Debug for SeenCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        f.debug_tuple("SeenCache")
            .field(&kept.as_ref().map(|seen| (seen.columns, seen.rows)))
            .field(&self.owed())
            .finish()
    }
}

/// The points of a window, what each shows and whether the cutter takes
/// it: what the edge is traced over.
struct Patch {
    window: Window,
    points: Vec<Option<Vec3>>,
    taken: Vec<bool>,
}

impl Patch {
    /// The point seen at column `i` and row `j` of the grid, nothing off
    /// the window.
    fn at(&self, i: i32, j: i32) -> Option<Vec3> {
        self.index(i, j).and_then(|index| self.points[index])
    }

    fn is_taken(&self, i: i32, j: i32) -> bool {
        self.index(i, j).is_some_and(|index| self.taken[index])
    }

    fn index(&self, i: i32, j: i32) -> Option<usize> {
        let i = usize::try_from(i).ok()?.checked_sub(self.window.columns.0)?;
        let j = usize::try_from(j).ok()?.checked_sub(self.window.rows.0)?;
        (i < self.window.width() && j < self.window.height()).then(|| j * self.window.width() + i)
    }
}

impl Hani {
    /// What a closed `line` takes, with `flip` and `through`, as outlines in
    /// pixels filled by the even-odd rule: each surface point seen that its
    /// cutter takes and, with `mask_spares`, that its body's mask does not
    /// spare. Nothing for a line the cut refuses.
    pub(super) fn closed_shading(
        &self,
        line: &[Vec2],
        flip: bool,
        through: bool,
        mask_spares: bool,
    ) -> Vec<Vec<Vec2>> {
        let Ok((sweep, _)) = self.closed_cutter(line, flip, through) else {
            return Vec::new();
        };
        let Some(axes) = self.view_axes() else {
            return Vec::new();
        };
        let looked = Looked {
            frame: axes,
            size: self.viewport_size,
            revision: self.history.revision(),
            bodies: self.drawn_bodies(),
        };
        let volumes: Vec<&hani_core::Volume> =
            looked.bodies.iter().filter_map(|body| self.doc.volume(*body)).collect();
        let mut kept = self.sketch.seen.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.as_ref().is_none_or(|seen| seen.looked != looked) {
            *kept = Some(Seen::new(looked));
        }
        let Some(seen) = kept.as_mut() else {
            return Vec::new();
        };
        let Some((low, high)) = self.shading_window(&axes, &sweep, &volumes) else {
            return Vec::new();
        };
        let Some(window) = seen.window(low, high) else {
            return Vec::new();
        };
        if !self.look(seen, window, &volumes) {
            self.sketch.seen.owe(true);
            return Vec::new();
        }
        let columns = seen.columns;
        let shows: Vec<Shows> =
            window.points().map(|(i, j)| seen.points[j * columns + i]).collect();
        let points: Vec<Option<Vec3>> = shows
            .iter()
            .map(|shows| match shows {
                Shows::Surface(at, _) => Some(*at),
                Shows::Unlooked | Shows::Nothing => None,
            })
            .collect();
        let taken: Vec<bool> = shows
            .par_iter()
            .map(|shows| match *shows {
                Shows::Surface(at, body) => {
                    sweep.takes(at)
                        && !(mask_spares
                            && volumes.get(body).is_some_and(|volume| spared_by_mask(volume, at)))
                }
                Shows::Unlooked | Shows::Nothing => false,
            })
            .collect();
        trace(&Patch { window, points, taken }, &sweep)
    }

    /// The pixels the shading of `sweep` can be in, low and high corners:
    /// the box on the glass of what of the drawn bodies' boxes the prism
    /// can reach, or of the whole of them for a sweep that takes what is
    /// outside its outline. Nothing when no body is drawn.
    fn shading_window(
        &self,
        axes: &ViewAxes,
        sweep: &Sweep,
        volumes: &[&hani_core::Volume],
    ) -> Option<(Vec2, Vec2)> {
        let frame = sweep.frame();
        // The prism's box across, in the sweep's frame; along it, any depth.
        let across = (sweep.side() == Side::Inside && sweep.projection() == Projection::Swept)
            .then(|| {
                sweep.outline().iter().fold(
                    (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
                    |(low, high), point| (low.min(*point), high.max(*point)),
                )
            });
        // A corner nearer the eye than the near plane is taken at it.
        let nearest = self.camera.near().max(1.0e-3) - (frame.origin - axes.eye).dot(axes.forward);
        let mut window: Option<(Vec2, Vec2)> = None;
        for volume in volumes {
            let Some((low, high)) = volume.world_bounds() else {
                continue;
            };
            let (mut least, mut most) =
                (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            for index in 0..8 {
                let corner = Vec3::new(
                    if index & 1 == 0 { low.x } else { high.x },
                    if index & 2 == 0 { low.y } else { high.y },
                    if index & 4 == 0 { low.z } else { high.z },
                );
                let local = frame.local(corner);
                least = least.min(local);
                most = most.max(local);
            }
            if let Some((low, high)) = across {
                least = least.max(low.extend(f32::NEG_INFINITY));
                most = most.min(high.extend(f32::INFINITY));
                if least.x > most.x || least.y > most.y {
                    continue;
                }
            }
            least.z = least.z.max(nearest);
            most.z = most.z.max(nearest);
            for index in 0..8 {
                let local = Vec3::new(
                    if index & 1 == 0 { least.x } else { most.x },
                    if index & 2 == 0 { least.y } else { most.y },
                    if index & 4 == 0 { least.z } else { most.z },
                );
                let corner = frame.origin
                    + frame.axes[0] * local.x
                    + frame.axes[1] * local.y
                    + frame.axes[2] * local.z;
                let Some(pixel) =
                    super::measure::to_pixels(&self.camera, corner, self.viewport_size)
                else {
                    continue;
                };
                window = Some(match window {
                    None => (pixel, pixel),
                    Some((low, high)) => (low.min(pixel), high.max(pixel)),
                });
            }
        }
        window
    }

    /// Look at the points of `window` not yet looked at, the first surface
    /// of `volumes` under each, on every core, [`LOOK_PIECE`] at a time for
    /// as long as the frame has (`Sketching::look_budget`), and at least
    /// one piece. Whether the shading can be drawn in this frame: every
    /// point of the window looked at, and, with a budget, no more than half
    /// of it spent on the look, for the shading costs a few milliseconds
    /// more (`docs/PERFORMANCE.md`); else the frame after draws it.
    fn look(&self, seen: &mut Seen, window: Window, volumes: &[&hani_core::Volume]) -> bool {
        let columns = seen.columns;
        let unlooked: Vec<usize> = window
            .points()
            .map(|(i, j)| j * columns + i)
            .filter(|index| seen.points[*index] == Shows::Unlooked)
            .collect();
        let camera = self.camera;
        let size = seen.looked.size;
        let reach = camera.reach();
        let began = Instant::now();
        let spent = |part: u32| {
            self.sketch.look_budget.is_some_and(|budget| began.elapsed() >= budget / part)
        };
        for (count, piece) in unlooked.chunks(LOOK_PIECE).enumerate() {
            if count > 0 && spent(1) {
                return false;
            }
            let shown: Vec<Shows> = piece
                .par_iter()
                .map(|index| {
                    let pixel =
                        Vec2::new((index % columns) as f32, (index / columns) as f32) * STEP_PX;
                    let (origin, ray) = camera.ray_through_pixel(pixel, size);
                    match nearest_surface_of(volumes, origin, ray, reach) {
                        Some((enter, body)) => Shows::Surface(origin + ray * enter, body),
                        None => Shows::Nothing,
                    }
                })
                .collect();
            for (index, shows) in piece.iter().zip(shown) {
                seen.points[*index] = shows;
            }
        }
        unlooked.is_empty() || !spent(2)
    }
}

/// Whether `volume`'s mask spares the surface at `at` from the cut: inside
/// the line the mask draws ([`hani_core::mask::masked`]) at the voxel
/// nearest. The cut lets through what [`hani_core::mask::free`] says, so a
/// feathered edge's surface moves part of the way; the line is the middle of
/// the feather.
fn spared_by_mask(volume: &hani_core::Volume, at: Vec3) -> bool {
    let cell = (at / volume.voxel_size()).round().as_ivec3();
    hani_core::mask::masked(volume.mask().at(cell))
}

/// A side of a cell of the grid: from the point `(i, j)` across to the next
/// column, or down to the next row.
type CellSide = (i32, i32, bool);

/// The edge between the points taken and those not, by marching squares,
/// as closed outlines in pixels. The patch is taken to be ringed by points
/// not taken, so every outline closes.
///
/// Each cell is walked round, across its top, down its right, back along
/// its bottom and up its left; a crossing is where the walk goes into what
/// is taken or out of it, and each piece of the taken inside the cell is
/// closed by a chord from where the walk left it to where it came in. A
/// side shared by two cells is walked one way in each, so a crossing is
/// where one chord ends and the next begins, and following the chords
/// closes each outline. Where a cell's four sides all cross, its two taken
/// corners are kept apart.
fn trace(patch: &Patch, sweep: &Sweep) -> Vec<Vec<Vec2>> {
    let mut crossing: HashMap<CellSide, usize> = HashMap::new();
    let mut points: Vec<Vec2> = Vec::new();
    let mut next: Vec<usize> = Vec::new();
    let mut place = |side: CellSide| -> usize {
        *crossing.entry(side).or_insert_with(|| {
            points.push(crossed(patch, sweep, side));
            next.push(usize::MAX);
            points.len() - 1
        })
    };
    let window = patch.window;
    let (first_column, last_column) = (window.columns.0 as i32, window.columns.1 as i32);
    let (first_row, last_row) = (window.rows.0 as i32, window.rows.1 as i32);
    let mut chords: Vec<(usize, usize)> = Vec::new();
    for j in first_row - 1..=last_row {
        for i in first_column - 1..=last_column {
            // Round the cell: from each corner to the next, and the side
            // walked.
            let walk = [
                ((i, j), (i + 1, j), (i, j, true)),
                ((i + 1, j), (i + 1, j + 1), (i + 1, j, false)),
                ((i + 1, j + 1), (i, j + 1), (i, j + 1, true)),
                ((i, j + 1), (i, j), (i, j, false)),
            ];
            let mut crossings: Vec<(CellSide, bool)> = Vec::with_capacity(4);
            for (from, to, side) in walk {
                let (was, is) = (patch.is_taken(from.0, from.1), patch.is_taken(to.0, to.1));
                if was != is {
                    crossings.push((side, is));
                }
            }
            if crossings.is_empty() {
                continue;
            }
            // Begin at a way in, so the crossings run in, out, in, out.
            let first_in = crossings.iter().position(|(_, into)| *into).unwrap_or(0);
            crossings.rotate_left(first_in);
            for [(into, _), (out, _)] in crossings.as_chunks::<2>().0 {
                let (into, out) = (place(*into), place(*out));
                chords.push((out, into));
            }
        }
    }
    for (from, to) in chords {
        next[from] = to;
    }
    let mut done = vec![false; points.len()];
    let mut outlines = Vec::new();
    for start in 0..points.len() {
        if done[start] {
            continue;
        }
        let mut outline = Vec::new();
        let mut at = start;
        while at != usize::MAX && !done[at] {
            done[at] = true;
            outline.push(points[at]);
            at = next[at];
        }
        if outline.len() >= 3 {
            outlines.push(outline);
        }
    }
    outlines
}

/// Where along `side` the edge crosses, in pixels: where the cutter's value
/// is nothing, read straight between the side's two ends where both have a
/// surface under them, and halfway along where either has none.
fn crossed(patch: &Patch, sweep: &Sweep, side: CellSide) -> Vec2 {
    let (i, j, across) = side;
    let (other_i, other_j) = if across { (i + 1, j) } else { (i, j + 1) };
    let along = match (patch.at(i, j), patch.at(other_i, other_j)) {
        (Some(from), Some(to)) => {
            let (here, there) = (sweep.value(from), sweep.value(to));
            let fall = here - there;
            if fall.abs() > f32::EPSILON { (here / fall).clamp(0.0, 1.0) } else { 0.5 }
        }
        _ => 0.5,
    };
    Vec2::new(i as f32, j as f32).lerp(Vec2::new(other_i as f32, other_j as f32), along) * STEP_PX
}
