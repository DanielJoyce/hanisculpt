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
//!   every core. Kept ([`SeenCache`]) while the view, the viewport, the
//!   history and the bodies drawn stay as they were, and looked at afresh
//!   for each new sketch.
//! * **What goes**: at each move the cutter is built by
//!   `Hani::closed_cutter`, the one rule the cut and the mask apply, and
//!   each point seen is asked of it ([`Sweep::takes`]). A point with no
//!   surface under it is not shaded, for nothing there goes.
//! * **The region**: marching squares trace the edge between points taken
//!   and not, across each side of a cell where the cutter's value is
//!   nothing, read between its two ends; outlines filled even-odd. The edge
//!   is never more than a step from where it is (arithmetic: it lies on the
//!   side of a cell whose ends disagree), and on a smooth surface far less.

use super::*;
use crate::app::cutting::first_surface_of;
use crate::app::sketching::ViewAxes;
use hani_core::Sweep;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Pixels between the points the view is looked at under. A view of
/// 1600 by 1000 is 401 by 251 of them, 100,651 rays (arithmetic), most of
/// which miss every body's box and cost next to nothing.
pub(super) const STEP_PX: f32 = 4.0;

/// What the picture of the view was taken of: when any of it changes, what
/// is seen may have.
#[derive(Debug, Clone, PartialEq)]
struct Looked {
    frame: ViewAxes,
    size: Vec2,
    revision: u64,
    bodies: Vec<NodeId>,
}

/// The first surface seen under each point of a grid over the view, the
/// point at column `i` and row `j` being the pixel `(i, j) * STEP_PX`.
#[derive(Debug)]
struct Seen {
    looked: Looked,
    columns: usize,
    rows: usize,
    points: Vec<Option<Vec3>>,
}

impl Seen {
    /// The point seen at column `i` and row `j`, nothing off the grid.
    fn at(&self, i: i32, j: i32) -> Option<Vec3> {
        let (Ok(i), Ok(j)) = (usize::try_from(i), usize::try_from(j)) else {
            return None;
        };
        if i >= self.columns || j >= self.rows {
            return None;
        }
        self.points[j * self.columns + i]
    }
}

/// The one picture of the view kept: one, so it is bounded, and replaced
/// whenever what it was taken of has changed. Not cloned with the rest of
/// the sketch's state: a clone looks afresh.
#[derive(Default)]
pub(super) struct SeenCache(Mutex<Option<Arc<Seen>>>);

impl SeenCache {
    /// Look afresh at the next shading.
    pub(super) fn forget(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl Clone for SeenCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl std::fmt::Debug for SeenCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        f.debug_tuple("SeenCache")
            .field(&kept.as_ref().map(|seen| (seen.columns, seen.rows)))
            .finish()
    }
}

impl Hani {
    /// What a closed `line` takes, with `flip` and `through`, as outlines in
    /// pixels filled by the even-odd rule: each surface point seen that its
    /// cutter takes. Nothing for a line the cut refuses.
    pub(super) fn closed_shading(
        &self,
        line: &[Vec2],
        flip: bool,
        through: bool,
    ) -> Vec<Vec<Vec2>> {
        let Ok((sweep, _)) = self.closed_cutter(line, flip, through) else {
            return Vec::new();
        };
        let Some(axes) = self.view_axes() else {
            return Vec::new();
        };
        let seen = self.seen(axes);
        let taken: Vec<bool> =
            seen.points.par_iter().map(|at| at.is_some_and(|at| sweep.takes(at))).collect();
        trace(&seen, &taken, &sweep)
    }

    /// What the view shows under the grid, from the cache or looked at now.
    fn seen(&self, frame: ViewAxes) -> Arc<Seen> {
        let looked = Looked {
            frame,
            size: self.viewport_size,
            revision: self.history.revision(),
            bodies: self.drawn_bodies(),
        };
        let mut kept = self.sketch.seen.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(seen) = kept.as_ref().filter(|seen| seen.looked == looked) {
            return Arc::clone(seen);
        }
        let seen = Arc::new(self.look(looked));
        *kept = Some(Arc::clone(&seen));
        seen
    }

    /// The first surface under each point of the grid, on every core.
    fn look(&self, looked: Looked) -> Seen {
        let size = looked.size;
        let columns = (size.x / STEP_PX).ceil().max(0.0) as usize + 1;
        let rows = (size.y / STEP_PX).ceil().max(0.0) as usize + 1;
        let volumes: Vec<&hani_core::Volume> =
            looked.bodies.iter().filter_map(|body| self.doc.volume(*body)).collect();
        let camera = self.camera;
        let reach = camera.reach();
        let points = (0..columns * rows)
            .into_par_iter()
            .map(|index| {
                let pixel = Vec2::new((index % columns) as f32, (index / columns) as f32) * STEP_PX;
                let (origin, ray) = camera.ray_through_pixel(pixel, size);
                first_surface_of(&volumes, origin, ray, reach).map(|enter| origin + ray * enter)
            })
            .collect();
        Seen { looked, columns, rows, points }
    }
}

/// A side of a cell of the grid: from the point `(i, j)` across to the next
/// column, or down to the next row.
type CellSide = (i32, i32, bool);

/// The edge between the points `taken` and those not, by marching squares,
/// as closed outlines in pixels. The grid is taken to be ringed by points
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
fn trace(seen: &Seen, taken: &[bool], sweep: &Sweep) -> Vec<Vec<Vec2>> {
    let is_taken = |i: i32, j: i32| {
        usize::try_from(i)
            .ok()
            .zip(usize::try_from(j).ok())
            .is_some_and(|(i, j)| i < seen.columns && j < seen.rows && taken[j * seen.columns + i])
    };
    let mut crossing: HashMap<CellSide, usize> = HashMap::new();
    let mut points: Vec<Vec2> = Vec::new();
    let mut next: Vec<usize> = Vec::new();
    let mut place = |side: CellSide| -> usize {
        *crossing.entry(side).or_insert_with(|| {
            points.push(crossed(seen, sweep, side));
            next.push(usize::MAX);
            points.len() - 1
        })
    };
    let (columns, rows) = (seen.columns as i32, seen.rows as i32);
    let mut chords: Vec<(usize, usize)> = Vec::new();
    for j in -1..rows {
        for i in -1..columns {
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
                let (was, is) = (is_taken(from.0, from.1), is_taken(to.0, to.1));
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
fn crossed(seen: &Seen, sweep: &Sweep, side: CellSide) -> Vec2 {
    let (i, j, across) = side;
    let (other_i, other_j) = if across { (i + 1, j) } else { (i, j + 1) };
    let along = match (seen.at(i, j), seen.at(other_i, other_j)) {
        (Some(from), Some(to)) => {
            let (here, there) = (sweep.value(from), sweep.value(to));
            let fall = here - there;
            if fall.abs() > f32::EPSILON { (here / fall).clamp(0.0, 1.0) } else { 0.5 }
        }
        _ => 0.5,
    };
    Vec2::new(i as f32, j as f32).lerp(Vec2::new(other_i as f32, other_j as f32), along) * STEP_PX
}
