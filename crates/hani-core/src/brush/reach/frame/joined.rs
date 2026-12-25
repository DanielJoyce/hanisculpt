// SPDX-License-Identifier: AGPL-3.0-only

//! What is joined to the ground under a frame's stamps, and what only stands
//! near it (issue 274, the review of pull request 712).
//!
//! A stamp is weighed for the wider move at the nearest point of the line
//! from a voxel to the blurred surface, so that a lump comes down with the
//! ground it stands on (`frame.rs`). That line asks nothing of what it goes
//! through. A shelf over the ground had its foot on the ground, through the
//! air between: one pass of a brush of 20 at 0.4 along the ground left 13 in
//! a hundred of a shelf 4 voxels thick and 14 up. An arm beside a trunk was
//! worn the same way, and the gap under a plate stroked on its top, whose
//! foot is through the plate, was filled whole.
//!
//! So a stamp's wider move is of what is joined to the ground it is on. From
//! the material nearest a stamp's middle, and from the air nearest it, how
//! far each cell of the copy is by a way that stays in the material, or in
//! the air: [`Joined::find`]. The move is whole up to [`WHOLE`] of the radius
//! that way and none from [`NONE`]. A surface has two sides and both have to
//! be joined: a shelf's material is not, though the air under it is, and
//! under a plate it is the air that is not. A mushroom's cap is, by its stem,
//! and the air under it, round its rim. What the wider move leaves alone
//! still has a stamp's own blend, inside its ball, as before issue 274.
//!
//! And the way has to be near the line, [`DIRECT`]: up a lump it is, and round
//! by a wall to the shelf it holds it is not, however near the wall. Judged by
//! its length alone, a shelf 8 thick and 20 up with its wall 8 from the stroke
//! was gone after one pass of a brush of 30 (the second review). What stands
//! right under the stroke has its way up along the line, whatever it holds: a
//! thin post there is taken for a lump, and wears the shelf over it. With half
//! the slack ([`ROUND`]) most such shelves were kept, and lumps were not brought
//! down: a horn of 20 under a brush of 12 at 0.4 was 17.7 high after a pass,
//! for 12.2.
//!
//! A piece of material with only air round it, and no wider than the brush's
//! radius ([`SCRAP`]), counts as joined. It is joined to nothing, and is moved
//! all the same: what a stroke leaves loose is mostly its own doing. A brush
//! of 12 at 0.8 cuts a mushroom's stem of 5 by the blends in its ball,
//! whichever the wider move, and the cap of some 300 voxels was left in the
//! air for good, in 8 of 16 strokes tried with no such rule and before issue
//! 274 too. With it none is. (Since the way has to be near the line as well,
//! none is left in twenty such strokes without it either; it stands for what a
//! stroke finds loose.) A wider loose piece is left to the stamps' own blends.
//!
//! It is read from the copy, so from the field before the frame, and between
//! its cells, so it does not jump from a voxel to the next.
//!
//! Tried before it, and dropped: to ask whether the line itself stays in
//! material, or in air where it fills. That kept a shelf whose gap the ball
//! does not reach across. Where the shelf is itself in the ball, the blur
//! takes it, the gap and the ground for one thing, its surface is inside the
//! shelf, and the line to it is all in material: 16 of the review's 96 shelves
//! kept 20 in a hundred less than before issue 274, and 18 of its 96 gaps
//! filled by hundreds of voxels.
//!
//! A cell is two voxels at least and an eighth of the radius
//! (`super::super::Plan`): a gap or a shelf thinner than a cell is not seen.

use std::ops::Range;

use contracts::{debug_ensures, debug_requires};
use glam::{IVec3, Vec3};

#[cfg(test)]
#[path = "joined_tests.rs"]
mod tests;

/// How far from a stamp's middle, by a way that stays in what is joined, the
/// wider move is whole, as a share of the radius. Past [`super::TALL`] more
/// than the radius, as the way to a lump's top is along the ground and then
/// up it, not the line. A cone 30 high under a brush of 20 is 35 from a stamp
/// 5 beside it, by the way, and 30.4 by the line. At 1.5 here and 1.75 for
/// [`NONE`], one pass at 0.4 left a needle of it 28.1 high, for 17.8.
const WHOLE: f32 = 1.75;

/// And from how far it is none.
const NONE: f32 = 2.0;

/// How many times as long as the line from the nearest stamp's middle the way
/// may be, past [`ROUND`], for the move to be whole. By the cells it is up to
/// a twelfth longer on open ground.
const DIRECT: f32 = 1.1;

/// And from how many times it is none.
const ROUND_ABOUT: f32 = 1.25;

/// The way to a neighbour by a face, an edge and a corner, in tenths of a
/// cell.
const STEPS: [u32; 3] = [10, 14, 17];

/// Where [`Cells::beside`] has the neighbours each of [`STEPS`] is to.
const BY_STEP: [Range<usize>; 3] = [0..6, 6..18, 18..26];

/// How much longer than the line a way over open ground may come out, in
/// tenths of a cell, beside a share of it: for the cell it begins at and the
/// one it ends at.
const ROUND: u32 = 20;

/// How near to the nearest another cell is as near, in cells: a stamp's
/// middle midway between two begins at both. Begun at whichever came first, a
/// mirrored stroke on rough ground came out 0.48 voxels apart.
const AS_NEAR: f32 = 0.01;

/// Buckets enough for every step to fall in one of its own.
const BUCKETS: usize = 18;

/// Not come to.
const NOT_JOINED: u32 = u32::MAX;

/// Not come to, and part of more than a scrap.
const NO_SCRAP: u32 = NOT_JOINED - 1;

/// Not come to, and of the piece that is being gone through.
const LOOKED_AT: u32 = NOT_JOINED - 2;

/// How wide a piece of material joined to nothing may be, along any axis, to
/// be moved with the ground it is over, as a share of the brush's radius. By
/// its width and not by how much it holds: an arm that a stroke has cut from
/// its shoulder is long, and holds little.
const SCRAP: f32 = 1.0;

/// How far the way is carried, in tenths of a cell: to where none of the move
/// is left, and [`ROUND`] on.
fn furthest(radius: f32, step: f32) -> u32 {
    (10.0 * NONE * radius / step) as u32 + ROUND
}

/// The cells of a copy: where the middle of the first is, in voxels, how wide
/// each is, how many there are, and which hold more material than air.
pub(super) struct Cells<'a> {
    origin: Vec3,
    step: f32,
    dims: IVec3,
    solid: &'a [bool],
    /// A cell's 26 neighbours, those by a face first, then by an edge and by a
    /// corner ([`BY_STEP`]): which way each is, and how far on in `solid`.
    beside: [(IVec3, isize); 26],
}

impl<'a> Cells<'a> {
    #[debug_requires(step > 0.0 && solid.len() as i32 == dims.element_product())]
    pub(super) fn new(origin: Vec3, step: f32, dims: IVec3, solid: &'a [bool]) -> Cells<'a> {
        let mut beside = [(IVec3::ZERO, 0); 26];
        let mut next = BY_STEP.map(|at| at.start);
        for index in 0..27 {
            let way = IVec3::new(index % 3, index / 3 % 3, index / 9) - IVec3::ONE;
            let axes = way.abs().element_sum() as usize;
            if axes > 0 {
                let by = way.x + dims.x * (way.y + dims.y * way.z);
                beside[next[axes - 1]] = (way, by as isize);
                next[axes - 1] += 1;
            }
        }
        Cells { origin, step, dims, solid, beside }
    }
}

impl Cells<'_> {
    fn row(&self) -> usize {
        self.dims.x as usize
    }

    fn plane(&self) -> usize {
        (self.dims.x * self.dims.y) as usize
    }

    fn index(&self, cell: IVec3) -> usize {
        cell.x as usize + cell.y as usize * self.row() + cell.z as usize * self.plane()
    }

    fn cell(&self, index: usize) -> IVec3 {
        let (row, plane) = (self.row(), self.plane());
        IVec3::new((index % row) as i32, (index % plane / row) as i32, (index / plane) as i32)
    }

    /// The cells whose middles are in the ball of `radius` voxels round
    /// `centre`, and how far each is from it, in voxels.
    fn ball(&self, centre: Vec3, radius: f32, mut each: impl FnMut(usize, IVec3, f32)) {
        let middle = (centre - self.origin) / self.step;
        let extent = Vec3::splat(radius / self.step);
        let last = self.dims - IVec3::ONE;
        let lo = (middle - extent).ceil().as_ivec3().max(IVec3::ZERO);
        let hi = (middle + extent).floor().as_ivec3().min(last);
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let cell = IVec3::new(x, y, z);
                    let off = cell.as_vec3().distance(middle) * self.step;
                    if off <= radius {
                        each(self.index(cell), cell, off);
                    }
                }
            }
        }
    }

    /// Tell `each` of a cell's neighbours a way of [`STEPS`]`[step]` off, where
    /// they are.
    #[inline(always)]
    fn around(&self, index: usize, cell: IVec3, step: usize, mut each: impl FnMut(usize)) {
        let beside = &self.beside[BY_STEP[step].clone()];
        // Most cells have all their neighbours, and are not asked of each.
        if self.within(cell) {
            beside.iter().for_each(|&(_, by)| each((index as isize + by) as usize));
            return;
        }
        for &(way, by) in beside {
            let at = cell + way;
            if at.cmpge(IVec3::ZERO).all() && at.cmplt(self.dims).all() {
                each((index as isize + by) as usize);
            }
        }
    }

    /// Whether a cell has a neighbour on every side.
    #[inline]
    fn within(&self, cell: IVec3) -> bool {
        cell.cmpgt(IVec3::ZERO).all() && (cell + 1).cmplt(self.dims).all()
    }
}

/// How far each cell is joined, and what it is worked out in: kept from frame
/// to frame.
#[derive(Debug, Default)]
pub(in crate::brush::reach) struct Joined {
    /// How much of the wider move a surface has, a number a cell.
    share: Vec<[f32; 1]>,
    /// How much of it each cell has by its own way, whatever is beside it.
    own: Vec<f32>,
    /// How far each cell is from the nearest stamp's middle, in tenths of a
    /// cell, through what is joined.
    far: Vec<u32>,
    buckets: [Vec<u32>; BUCKETS],
}

impl Joined {
    /// How much of the wider move a surface has at each cell, for stamps in
    /// the middle of `stamps`, in voxels, the widest `radius` voxels across
    /// half: nothing where it has all of it wherever a stamp reaches, as on
    /// any ground with nothing beside it, so that nothing is read for it.
    #[debug_requires(radius > 0.0)]
    pub(super) fn find(
        &mut self,
        cells: &Cells,
        stamps: impl Iterator<Item = Vec3> + Clone,
        radius: f32,
    ) -> &[[f32; 1]] {
        self.carry(cells, stamps.clone(), radius);
        let tenths = 10.0 * radius / cells.step;
        let middles = stamps.clone();
        let own = |far: u32, cell: IVec3| -> f32 {
            if far >= LOOKED_AT {
                return 0.0;
            }
            let near = (NONE * tenths - far as f32) / ((NONE - WHOLE) * tenths);
            if near <= 0.0 || far <= ROUND {
                return near.clamp(0.0, 1.0);
            }
            let at = cells.origin + cell.as_vec3() * cells.step;
            let line = middles.clone().map(|middle| middle.distance_squared(at));
            let line = 10.0 * line.fold(f32::INFINITY, f32::min).sqrt() / cells.step;
            let over = ROUND_ABOUT * line - (far - ROUND) as f32;
            let direct = over / ((ROUND_ABOUT - DIRECT) * line).max(1.0);
            near.min(1.0) * direct.clamp(0.0, 1.0)
        };
        // Whether any surface a stamp reaches has less than the whole.
        let mut less = false;
        let (row, plane) = (cells.row(), cells.plane());
        for centre in stamps {
            cells.ball(centre, (1.0 + super::TALL) * radius, |at, cell, off| {
                // Near the end of the reach the way by the cells is longer
                // than the line on any ground, and that takes nothing away
                // that is worth reading for.
                let straight = (10.0 * DIRECT * off / cells.step) as u32 + ROUND;
                if less || self.far[at] <= straight || own(self.far[at], cell) >= 1.0 {
                    return;
                }
                let solid = cells.solid[at];
                for (axis, by) in [1, row, plane].into_iter().enumerate() {
                    less |= cell[axis] > 0 && cells.solid[at - by] != solid;
                    less |= cell[axis] + 1 < cells.dims[axis] && cells.solid[at + by] != solid;
                }
            });
        }
        if !less {
            return &[];
        }
        self.join_scraps(cells, radius);
        // A surface is between a cell of material and one of air: a cell has
        // the less of its own and of the nearest of the other's.
        self.own.clear();
        self.own.extend((0..cells.solid.len()).map(|at| own(self.far[at], cells.cell(at))));
        self.share.clear();
        self.share.extend((0..cells.solid.len()).map(|at| {
            let mut share = self.own[at];
            let (mut step, mut met) = (0, share == 0.0);
            while step < STEPS.len() && !met {
                cells.around(at, cells.cell(at), step, |beside| {
                    if cells.solid[beside] != cells.solid[at] {
                        share = share.min(self.own[beside]);
                        met = true;
                    }
                });
                step += 1;
            }
            [share]
        }));
        &self.share
    }

    /// Have every scrap of material be joined as the ground is: a piece with
    /// only air round it, no wider than [`SCRAP`] of the radius.
    #[debug_requires(self.far.len() == cells.solid.len())]
    #[debug_ensures(self.far.iter().all(|&far| far != LOOKED_AT))]
    fn join_scraps(&mut self, cells: &Cells, radius: f32) {
        let far = &mut self.far;
        let most = (SCRAP * radius / cells.step).ceil() as i32;
        let mut piece = Vec::new();
        for start in 0..cells.solid.len() {
            if !cells.solid[start] || far[start] != NOT_JOINED {
                continue;
            }
            piece.clear();
            piece.push(start);
            far[start] = LOOKED_AT;
            let (mut looked, mut scrap) = (0, true);
            let (mut lo, mut hi) = (cells.cell(start), cells.cell(start));
            while scrap && looked < piece.len() {
                let (at, cell) = (piece[looked], cells.cell(piece[looked]));
                looked += 1;
                // What goes on past the copy is not known to end there.
                scrap = cells.within(cell);
                (lo, hi) = (lo.min(cell), hi.max(cell));
                scrap &= (hi - lo).max_element() < most;
                for step in 0..STEPS.len() {
                    cells.around(at, cell, step, |beside| {
                        if !cells.solid[beside] || far[beside] == LOOKED_AT {
                            return;
                        }
                        if far[beside] == NOT_JOINED {
                            far[beside] = LOOKED_AT;
                            piece.push(beside);
                        } else {
                            scrap = false;
                        }
                    });
                }
            }
            // A piece found to be more is not gone through again from its
            // other cells.
            piece.iter().for_each(|&at| far[at] = if scrap { 0 } else { NO_SCRAP });
        }
    }

    /// Carry how far each cell is out from the stamps' middles into
    /// `self.far`, from a cell to those beside it that hold what it holds,
    /// the nearest first, no further than [`furthest`].
    #[debug_ensures(self.far.len() == cells.solid.len())]
    fn carry(&mut self, cells: &Cells, stamps: impl Iterator<Item = Vec3>, radius: f32) {
        let Joined { far, buckets, .. } = self;
        far.clear();
        far.resize(cells.solid.len(), NOT_JOINED);
        let most = furthest(radius, cells.step);
        let mut starts = Vec::new();
        for centre in stamps {
            // The nearest material to the stamp's middle, and the nearest air.
            let mut nearest = [f32::INFINITY; 2];
            cells.ball(centre, radius, |at, _, off| {
                let side = &mut nearest[usize::from(cells.solid[at])];
                *side = side.min(off);
            });
            cells.ball(centre, radius, |at, _, off| {
                let least = nearest[usize::from(cells.solid[at])];
                if off <= least + AS_NEAR * cells.step {
                    starts.push(((10.0 * least / cells.step) as u32, at));
                }
            });
        }
        starts.sort_unstable();
        // Each bucket holds the cells one distance away; a cell is in every
        // bucket it was brought nearer by, and is gone on from in the last.
        buckets.iter_mut().for_each(Vec::clear);
        let mut starts = starts.into_iter().peekable();
        let mut waiting = 0;
        let mut now = 0;
        loop {
            while let Some((off, at)) = starts.next_if(|&(off, _)| off <= now) {
                if off < far[at] {
                    far[at] = off;
                    buckets[now as usize % BUCKETS].push(at as u32);
                    waiting += 1;
                }
            }
            if waiting == 0 {
                match starts.peek() {
                    Some(&(off, _)) => {
                        now = off;
                        continue;
                    }
                    None => break,
                }
            }
            let mut bucket = std::mem::take(&mut buckets[now as usize % BUCKETS]);
            waiting -= bucket.len();
            for at in bucket.drain(..).map(|at| at as usize) {
                if far[at] != now {
                    continue;
                }
                let (cell, solid) = (cells.cell(at), cells.solid[at]);
                for (step, by) in STEPS.into_iter().enumerate() {
                    let next = now + by;
                    if next > most {
                        break;
                    }
                    let bucket = &mut buckets[next as usize % BUCKETS];
                    cells.around(at, cell, step, |beside| {
                        if next < far[beside] && cells.solid[beside] == solid {
                            far[beside] = next;
                            bucket.push(beside as u32);
                            waiting += 1;
                        }
                    });
                }
            }
            buckets[now as usize % BUCKETS] = bucket;
            now += 1;
        }
    }
}
