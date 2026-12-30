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
//!   after the view rests, is longer than a frame (`docs/PERFORMANCE.md`), so it is done
//!   [`LOOK_PIECE`] rays at a time for as long as the frame has
//!   (`Sketching::look_budget`, a row of stamps' `A_FRAMES_WORTH`, from when
//!   the frame began on the shading, the cutter in it), the line
//!   drawn alone until it is done, and frames asked for until then
//!   (`Why::Look`); a frame that spent half its budget on the look leaves
//!   the shading to the next. Not on a thread with a copy of the bodies, as
//!   the smoothing is: a copy of the starting ball was 9 to 11 ms on the
//!   frame's thread and of the review's finer one about 90 when this was
//!   chosen (a copy has shared its bricks since, issues 649 and 661), and
//!   the key above already drops what was looked at for a view or a document
//!   that has gone. In a test it is whole at once.
//! * **Not while the view moves** (`Hani::view_moving`): what was seen is
//!   then of another view, and a shading of it would lie. The layer shows
//!   the line alone until the view rests, and looks once then.
//! * **What goes**: at each move the cutter is built by
//!   `Hani::closed_cutter`, the one rule the cut and the mask apply, and
//!   each point seen is asked of it, and of its twins through the mirror
//!   planes, which are cut with it ([`Sweep::takes`]). A point with no
//!   surface under it is not shaded, for nothing there goes. For the cut, a
//!   point its body's mask spares ([`hani_core::mask::masked`], the line the
//!   mask draws) is not shaded either, for the cut leaves it.
//! * **An open line** goes at every depth, so the region of the glass its
//!   cut takes is what is shaded, the very one; the surface seen is looked
//!   at only for what a mask spares of it, which is traced as below and left
//!   out ([`Hani::open_shading`]).
//! * **The region**: marching squares trace the edge between points taken
//!   and not, across each side of a cell where what goes stops between its
//!   two ends, found by halving; outlines filled even-odd. The edge
//!   is never more than a step from where it is (arithmetic: it lies on the
//!   side of a cell whose ends disagree), and on a smooth surface far less.

use super::*;
use crate::app::cutting::nearest_surface_of;
use crate::app::sketching::ViewAxes;
use hani_core::{Projection, RayBody, Side, Sweep};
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
/// whether it has time for more: 256 rays, a quarter to half a millisecond at
/// 1080p on four cores and about a millisecond on one (`docs/PERFORMANCE.md`),
/// so a frame overruns its budget by little.
pub(super) const LOOK_PIECE: usize = 256;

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
    /// The first surface under it, on the body at this place among
    /// [`Hani::drawn_ray_bodies`].
    Surface(Vec3, usize),
}

/// What is seen under each point of a grid over the view, the point at
/// column `i` and row `j` being the pixel `(i, j) * STEP_PX`, as far as it
/// has been looked at.
#[derive(Debug)]
pub(super) struct Seen {
    looked: Looked,
    columns: usize,
    rows: usize,
    points: Vec<Shows>,
}

/// A box of the grid, its first and last column and row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Window {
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
}

impl Seen {
    fn new(looked: Looked) -> Self {
        let columns = (looked.size.x / STEP_PX).ceil().max(0.0) as usize + 1;
        let rows = (looked.size.y / STEP_PX).ceil().max(0.0) as usize + 1;
        Seen { looked, columns, rows, points: vec![Shows::Unlooked; columns * rows] }
    }

    /// The next points of `window` not looked at, at most [`LOOK_PIECE`], by
    /// their places in the grid, from row `from` on, which is left at the
    /// row they end in: the rows before it are then all looked at.
    fn unlooked(&self, window: Window, from: &mut usize) -> Vec<usize> {
        let mut piece = Vec::with_capacity(LOOK_PIECE);
        for row in *from..=window.rows.1 {
            *from = row;
            let first = row * self.columns + window.columns.0;
            for (at, shows) in self.points[first..first + window.width()].iter().enumerate() {
                if *shows == Shows::Unlooked {
                    piece.push(first + at);
                    if piece.len() == LOOK_PIECE {
                        return piece;
                    }
                }
            }
        }
        piece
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

    /// Whether the last drawing of a sketch left points under its shading
    /// unlooked at, so that a closed line was shown alone, and an open one with
    /// what the mask spares: frames are asked for until it is finished
    /// (`Why::Look`).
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

/// The points of a window and whether each is taken: what the edge is traced
/// over.
struct Patch<'a> {
    seen: &'a Seen,
    window: Window,
    taken: Vec<bool>,
}

impl<'a> Patch<'a> {
    /// `seen` over `window`, a point taken where it shows a surface that
    /// `takes` takes.
    fn of(seen: &'a Seen, window: Window, takes: impl Fn(Vec3, usize) -> bool + Sync) -> Self {
        let mut taken = vec![false; window.width() * window.height()];
        taken.par_chunks_mut(window.width()).enumerate().for_each(|(row, taken)| {
            let first = (window.rows.0 + row) * seen.columns + window.columns.0;
            for (taken, shows) in taken.iter_mut().zip(&seen.points[first..]) {
                *taken = matches!(*shows, Shows::Surface(at, body) if takes(at, body));
            }
        });
        Patch { seen, window, taken }
    }

    /// The surface seen at column `i` and row `j` of the grid, and the body
    /// it is on; nothing off the window.
    fn at(&self, i: i32, j: i32) -> Option<(Vec3, usize)> {
        self.index(i, j)?;
        match self.seen.points[j as usize * self.seen.columns + i as usize] {
            Shows::Surface(at, body) => Some((at, body)),
            Shows::Unlooked | Shows::Nothing => None,
        }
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
    /// cutter takes, or the cutter's twin through a mirror, and, with
    /// `mask_spares`, that its body's mask does not spare. Nothing for a line
    /// the cut refuses.
    pub(super) fn closed_shading(
        &self,
        line: &[Vec2],
        flip: bool,
        through: bool,
        mask_spares: bool,
    ) -> Vec<Vec<Vec2>> {
        let began = Instant::now();
        let Ok((sweep, _)) = self.closed_cutter(line, flip, through) else {
            return Vec::new();
        };
        let twins = self.framed_symmetry().twins(MIRROR_CENTRE);
        let mut sweeps: Vec<Sweep> =
            twins.copies().iter().map(|flip| sweep.mirrored(*flip)).collect();
        sweeps.push(sweep);
        self.over_what_is_seen(&sweeps, began, |seen, window, bodies| {
            let goes = |at: Vec3, body: usize| {
                sweeps.iter().any(|sweep| sweep.takes(at))
                    && !(mask_spares && spared_by_mask(bodies[body].volume(), at))
            };
            let patch = Patch::of(seen, window, goes);
            // Between two points of the surface the edge is where what goes
            // stops on the straight line from the one to the other.
            trace(&patch, |here, there| match (here.1, there.1) {
                (Some((from, body)), Some((to, _))) => {
                    crossed(|along| goes(from.lerp(to, along), body))
                }
                _ => 0.5,
            })
        })
        .unwrap_or_default()
    }

    /// What an open `line` takes, with `flip`, as outlines in pixels filled
    /// by the even-odd rule: the region of the glass its cut takes, the same
    /// one, and, with `mask_spares`, less the surface seen that its body's
    /// mask spares. That is the region whole until the look at a masked body
    /// is done, and while the view moves: it is right but for the mask, which
    /// is drawn on the body.
    pub(super) fn open_shading(
        &self,
        line: &[Vec2],
        flip: bool,
        mask_spares: bool,
    ) -> Vec<Vec<Vec2>> {
        let began = Instant::now();
        let masked = |body: &NodeId| self.doc.volume(*body).is_some_and(|v| !v.mask().is_free());
        if !mask_spares || self.view_moving() || !self.drawn_bodies().iter().any(masked) {
            return self.open_region(line, flip).into_iter().collect();
        }
        let Some((region, sweep)) = self.open_sweep(line, flip) else {
            return Vec::new();
        };
        let (camera, size) = (self.camera, self.viewport_size);
        let spared =
            self.over_what_is_seen(std::slice::from_ref(&sweep), began, |seen, window, bodies| {
                let stays = |at: Vec3, body: usize| {
                    spared_by_mask(bodies[body].volume(), at) && sweep.takes(at)
                };
                let patch = Patch::of(seen, window, stays);
                // Where it is the region that ends between two points, the edge
                // is the region's own, on the glass: even-odd would shade what
                // reached past it.
                let within = |pixel: Vec2| {
                    let (origin, ray) = camera.ray_through_pixel(pixel, size);
                    sweep.takes(origin + ray)
                };
                trace(&patch, |here, there| {
                    if within(here.0) == within(there.0) {
                        0.5
                    } else {
                        crossed(|along| within(here.0.lerp(there.0, along)))
                    }
                })
            });
        std::iter::once(region).chain(spared.unwrap_or_default()).collect()
    }

    /// `shade` over what is seen under the part of the view that `sweeps`
    /// can take any of, looked at as far as it has not been
    /// ([`Hani::look`]). `None` while that look is under way: a frame is
    /// then owed. Nothing to shade where no body is under them. `began` is
    /// when the frame's work on the shading did, so that the cutter is
    /// within the look's budget.
    pub(super) fn over_what_is_seen(
        &self,
        sweeps: &[Sweep],
        began: Instant,
        shade: impl FnOnce(&Seen, Window, &[RayBody<'_>]) -> Vec<Vec<Vec2>>,
    ) -> Option<Vec<Vec<Vec2>>> {
        let axes = self.view_axes()?;
        let looked = Looked {
            frame: axes,
            size: self.viewport_size,
            revision: self.history.revision(),
            bodies: self.drawn_bodies(),
        };
        let bodies = self.drawn_ray_bodies();
        let mut kept = self.sketch.seen.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.as_ref().is_some_and(|seen| seen.looked != looked) {
            *kept = None;
        }
        let seen = kept.get_or_insert_with(|| Seen::new(looked));
        let window = sweeps
            .iter()
            .filter_map(|sweep| self.shading_window(&axes, sweep, &bodies))
            .reduce(|one, other| (one.0.min(other.0), one.1.max(other.1)))
            .and_then(|(low, high)| seen.window(low, high));
        let Some(window) = window else {
            return Some(Vec::new());
        };
        if !self.look(seen, window, &bodies, began) {
            self.sketch.seen.owe(true);
            return None;
        }
        Some(shade(seen, window, &bodies))
    }

    /// The pixels the shading of `sweep` can be in, low and high corners:
    /// the box on the glass of what of the drawn bodies' boxes the prism
    /// can reach, or of the whole of them for a sweep that takes what is
    /// outside its outline. Nothing when no body is drawn.
    fn shading_window(
        &self,
        axes: &ViewAxes,
        sweep: &Sweep,
        bodies: &[RayBody<'_>],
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
        let nearest = self.camera.near() - (frame.origin - axes.eye).dot(axes.forward);
        let mut window: Option<(Vec2, Vec2)> = None;
        for body in bodies {
            let (low, high) = body.bounds();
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
                let Some(pixel) = self.camera.pixel_of(corner, self.viewport_size) else {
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
    /// of `bodies` under each, on every core, [`LOOK_PIECE`] at a time for
    /// as long as the frame has (`Sketching::look_budget`, counted from
    /// `began`), and at least one piece. Whether the shading can be drawn in
    /// this frame: every point of the window looked at, and, with a budget, no
    /// more than half of it spent on the look, for the shading costs a few
    /// milliseconds more (`docs/PERFORMANCE.md`); else the frame after draws
    /// it.
    fn look(
        &self,
        seen: &mut Seen,
        window: Window,
        bodies: &[RayBody<'_>],
        began: Instant,
    ) -> bool {
        let columns = seen.columns;
        let camera = self.camera;
        let size = seen.looked.size;
        let reach = camera.reach();
        let spent = |part: u32| {
            self.sketch.look_budget.is_some_and(|budget| began.elapsed() >= budget / part)
        };
        let mut from = window.rows.0;
        let mut looked_at_any = false;
        loop {
            let piece = seen.unlooked(window, &mut from);
            if piece.is_empty() {
                return !looked_at_any || !spent(2);
            }
            if looked_at_any && spent(1) {
                return false;
            }
            looked_at_any = true;
            let shown: Vec<Shows> = piece
                .par_iter()
                .map(|index| {
                    let pixel =
                        Vec2::new((index % columns) as f32, (index / columns) as f32) * STEP_PX;
                    let (origin, ray) = camera.ray_through_pixel(pixel, size);
                    match nearest_surface_of(bodies, origin, ray, reach) {
                        Some((enter, body)) => Shows::Surface(origin + ray * enter, body),
                        None => Shows::Nothing,
                    }
                })
                .collect();
            for (index, shows) in piece.into_iter().zip(shown) {
                seen.points[index] = shows;
            }
        }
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
///
/// `along` is how far from the one end of a side to the other the edge
/// crosses it, asked of the two with the pixel of each and what is seen
/// there.
fn trace(patch: &Patch, along: impl Fn(End, End) -> f32) -> Vec<Vec<Vec2>> {
    let mut crossing: HashMap<CellSide, usize> = HashMap::new();
    let mut points: Vec<Vec2> = Vec::new();
    let mut next: Vec<usize> = Vec::new();
    let end = |(i, j): (i32, i32)| (Vec2::new(i as f32, j as f32) * STEP_PX, patch.at(i, j));
    let mut place = |side: CellSide| -> usize {
        *crossing.entry(side).or_insert_with(|| {
            let (i, j, across) = side;
            let here = end((i, j));
            let there = end(if across { (i + 1, j) } else { (i, j + 1) });
            points.push(here.0.lerp(there.0, along(here, there)));
            next.push(usize::MAX);
            points.len() - 1
        })
    };
    let window = patch.window;
    let (first_column, last_column) = (window.columns.0 as i32, window.columns.1 as i32);
    let (first_row, last_row) = (window.rows.0 as i32, window.rows.1 as i32);
    let mut chords: Vec<(usize, usize)> = Vec::new();
    for j in first_row - 1..=last_row {
        // The cell's two corners at its left are the last one's at its right.
        let mut left = (false, false);
        for i in first_column - 1..=last_column {
            let right = (patch.is_taken(i + 1, j), patch.is_taken(i + 1, j + 1));
            let was = std::mem::replace(&mut left, right);
            // Most cells are all taken or all not, and no edge is in them.
            if was.0 == was.1 && was == right {
                continue;
            }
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

/// An end of a side of a cell: its pixel, and the surface seen there with
/// the body it is on.
type End = (Vec2, Option<(Vec3, usize)>);

/// Halvings of a side to find where the edge crosses it: to a sixty-fourth
/// of [`STEP_PX`], a sixteenth of a pixel (arithmetic).
const EDGE_HALVINGS: u32 = 6;

/// How far along from 0 to 1 `holds` stops being what it is at 0.
fn crossed(holds: impl Fn(f32) -> bool) -> f32 {
    let first = holds(0.0);
    let (mut near, mut far) = (0.0, 1.0);
    for _ in 0..EDGE_HALVINGS {
        let middle = 0.5 * (near + far);
        if holds(middle) == first { near = middle } else { far = middle }
    }
    0.5 * (near + far)
}
