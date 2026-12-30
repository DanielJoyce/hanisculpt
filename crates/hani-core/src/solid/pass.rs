// SPDX-License-Identifier: AGPL-3.0-only

//! Solids joined to a body in one pass over the bricks they reach.
//!
//! A cable along a line is thousands of short runs, and each used to be
//! joined on its own: the bricks round it planned, copied, opened, written
//! and put back, 2,589 times over 48 bricks for one line (issue 586). Here
//! every brick is opened once, with the solids that reach it.
//!
//! # The same to the bit as one after another
//!
//! What a voxel comes to hold depends on the order the solids are joined in:
//! under a mask each takes it a share of the way, and even with none the sum
//! that writes it (`value + (joined - value) * free`) rounds. So a voxel is
//! taken through the solids that reach it **in the order they were given**,
//! by the sums each would have done alone, its narrow part and then its wide
//! part ([`wide::Spreads::reaches`]). A solid that is not asked is one that would have
//! left the voxel as it was.
//!
//! # What is asked of what
//!
//! 1. Each solid says which bricks it may change, by the middle of each.
//! 2. Each brick that may change is taken as [`BLOCKS`] blocks of
//!    [`BLOCK`] voxels a side, and each block is given what is to be done to
//!    it: [`Task`], in the solids' order. The reach is a few voxels and a
//!    brick is thirty-two, so most of a brick's blocks have none, and are not
//!    visited.
//! 3. The bricks are written, each on one core.
//!
//! A solid's wide part is a box of values worked out before anything is
//! written, so solids with one are taken a [`BATCH_VOXELS`] of such boxes at
//! a time.

use glam::{IVec3, Vec3};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use super::wide::{self, Reached};
use super::{
    BLOCK, BLOCK_SHIFT, BLOCKS, How, Join, STEEPEST, Solid, nearer, taken_out, wide_part, width_of,
};
use crate::brick::{BRICK_DIM, BrickCoord, INSIDE, OUTSIDE};
use crate::mask::PROTECTED;
use crate::paint::field::bricks_between;
use crate::progress::{Shared, Steps, Stretch, Told, goes_on};
use crate::volume::{Held, Visit, Volume, VoxelEdit};

/// Blocks in a brick.
const IN_A_BRICK: usize = BLOCKS * BLOCKS * BLOCKS;

/// Half the diagonal of a brick, in voxels: how far any voxel of a brick
/// can be from its middle.
const BRICK_HALF_DIAGONAL: f32 = BRICK_DIM as f32 * 0.866_025_4;

/// The most a steady solid's distance can differ, in voxels, between the
/// middle of a block and any voxel of it: the furthest voxel's centre is a
/// voxel and a half off along each axis, and the distance changes by at most
/// [`STEEPEST`] for each voxel moved.
const BLOCK_REACH: f32 = 1.5 * 1.732_050_8 * STEEPEST;

/// The voxels of wide boxes held at once, four bytes each.
const BATCH_VOXELS: i64 = 8 << 20;

/// How many voxels of the narrow part a voxel of a wide part's box is worth,
/// for [`Join::work_of`].
const A_WIDE_VOXEL: u64 = 1;

/// The most voxels across a layer of a solid's box. A bigger solid is not
/// joined: a list of its bricks would be all the memory there is.
const WIDEST_LAYER: i64 = crate::region::MAX_SAMPLES;

/// What one solid does to one block of voxels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Each voxel asks the solid how far off it is.
    Near,
    /// All of it is so deep in the solid that the join comes to the end of
    /// the band.
    Sunk,
    /// Each voxel is lowered (or, cutting, raised) to what the wide part has
    /// for it.
    Wide,
}

#[derive(Debug, Clone, Copy)]
struct Task {
    /// Which of the batch's solids.
    solid: u32,
    kind: Kind,
    /// Whether some of the block is outside the solid's box, and so not the
    /// solid's to change.
    at_the_edge: bool,
}

/// The tasks of one brick, by the block.
struct Work {
    visit: Visit,
    /// Where the tasks of each block begin in `tasks`, and where the last
    /// block's end.
    first: Box<[u32; IN_A_BRICK + 1]>,
    tasks: Vec<Task>,
}

impl Work {
    #[inline(always)]
    fn of_block(&self, block: usize) -> &[Task] {
        &self.tasks[self.first[block] as usize..self.first[block + 1] as usize]
    }
}

/// Where the block that holds the voxel `local` of a brick is among its
/// blocks.
#[inline(always)]
fn block_index(local: IVec3) -> usize {
    let block = local >> BLOCK_SHIFT;
    block.x as usize + block.y as usize * BLOCKS + block.z as usize * BLOCKS * BLOCKS
}

/// One solid of a batch, and the voxels its narrow part may change.
struct Part<'a> {
    solid: &'a dyn Solid,
    lo: IVec3,
    hi: IVec3,
    /// How far from its surface its distance is one, in voxels.
    sure: f32,
}

/// How the solids of a pass are joined, in voxels.
#[derive(Clone, Copy)]
struct Rules {
    voxel_size: f32,
    cut: bool,
    /// The width of the narrow part.
    blend: f32,
    /// Past this many voxels from a solid its narrow part changes nothing:
    /// the band the field is kept to, and the width of the join.
    reach: f32,
    /// The end of the band a join can only move a voxel toward: solid for a
    /// solid added, empty for one taken out. A voxel there already is left as
    /// it is whatever the solid says, since the nearer of two distances is no
    /// further than either, and the band ends there.
    end: f32,
    /// A test's: with no shortcut taken, every voxel in reach of a brick that
    /// a solid is near is asked, which is what the shortcuts are held to.
    plain: bool,
}

impl Rules {
    fn of(how: How, voxel_size: f32) -> Self {
        // From the field's own distances, as wide as they will do.
        let blend = width_of(how).min(wide::NARROW);
        Self {
            voxel_size,
            cut: how.cut,
            blend,
            reach: OUTSIDE + blend,
            end: if how.cut { OUTSIDE } else { INSIDE },
            plain: crate::volume::shortcuts_off(),
        }
    }

    /// The voxels the narrow part of `solid` may change, or `None` for one
    /// that is not joined.
    fn box_of(&self, volume: &Volume, solid: &dyn Solid) -> Option<(IVec3, IVec3)> {
        let (low, high) = solid.bounds();
        if !(low.is_finite() && high.is_finite()) {
            return None;
        }
        let pad = Vec3::splat((self.reach + 1.0) * self.voxel_size);
        let (lo, hi) = volume.voxel_bounds(low - pad, high + pad);
        let across = (hi - lo + IVec3::ONE).as_i64vec3();
        (across.x * across.y <= WIDEST_LAYER).then_some((lo, hi))
    }

    /// How far from `solid` the middle is of the cube of `side` voxels whose
    /// lowest is `lowest`, in voxels.
    fn off(&self, solid: &dyn Solid, lowest: IVec3, side: usize) -> f32 {
        let middle = lowest.as_vec3() + Vec3::splat(side as f32 * 0.5 - 0.5);
        solid.distance(middle * self.voxel_size) / self.voxel_size
    }

    /// What the narrow part of `solid` does to the block whose lowest voxel is
    /// `lowest`, if anything.
    fn of_block(&self, solid: &dyn Solid, lowest: IVec3) -> Option<Kind> {
        // One that is not steady promises nothing of a block from its middle.
        if self.plain || !solid.steady() {
            return Some(Kind::Near);
        }
        let off = self.off(solid, lowest, BLOCK);
        if off - BLOCK_REACH >= self.reach {
            None
        } else if off + BLOCK_REACH <= INSIDE {
            Some(Kind::Sunk)
        } else {
            Some(Kind::Near)
        }
    }
}

/// The edit of a pass. See the module documentation.
struct Pass<'a> {
    rules: Rules,
    parts: &'a [Part<'a>],
    wide: &'a [Option<Reached>],
    work: &'a [Work],
    which: &'a FxHashMap<BrickCoord, u32>,
}

impl Pass<'_> {
    fn work(&self, coord: BrickCoord) -> Option<&Work> {
        self.which.get(&coord).map(|which| &self.work[*which as usize])
    }

    /// What `voxel` comes to hold: `value` taken through `tasks`.
    #[inline(always)]
    fn through(&self, tasks: &[Task], voxel: IVec3, before: f32, mut value: f32, free: f32) -> f32 {
        let Rules { voxel_size, cut, blend, reach, end, plain } = self.rules;
        let position = voxel.as_vec3() * voxel_size;
        for task in tasks {
            if !plain && value == end {
                break;
            }
            let which = task.solid as usize;
            let joined = match task.kind {
                Kind::Wide => match self.wide[which].as_ref().and_then(|wide| wide.at(voxel)) {
                    Some(reached) if cut => value.max(reached),
                    Some(reached) => value.min(reached),
                    None => continue,
                }
                .clamp(INSIDE, OUTSIDE),
                kind => {
                    let part = &self.parts[which];
                    if task.at_the_edge
                        && !(voxel.cmpge(part.lo).all() && voxel.cmple(part.hi).all())
                    {
                        continue;
                    }
                    if kind == Kind::Sunk {
                        end
                    } else {
                        let off = part.solid.distance(position) / voxel_size;
                        // **A distance the solid is not sure of, short of the
                        // band's end, is "at least this far" and not a
                        // distance.** A body lent smaller than it was kept
                        // (`Lent`), or from a finer voxel, has a band narrower
                        // than the body's: past it its field holds the end of
                        // its own band, which here is less than three voxels.
                        // Taken for a distance, it lowered the outer band of
                        // the body it was joined to over the whole of the
                        // solid's box, found with an insert brush's model set
                        // down small (issue 218). There the body is left as it
                        // was.
                        if off >= reach || (off >= part.sure && off < OUTSIDE) {
                            continue;
                        }
                        if cut {
                            taken_out(value, before, off, blend)
                        } else {
                            value.min(nearer(before, off, blend))
                        }
                        .clamp(INSIDE, OUTSIDE)
                    }
                }
            };
            let new = (value + (joined - value) * free).clamp(INSIDE, OUTSIDE);
            if new != value {
                value = new;
            }
        }
        value
    }
}

impl VoxelEdit for Pass<'_> {
    const SINCE: bool = true;

    fn voxel(&self, _: IVec3, _: Vec3, value: f32, _: f32) -> f32 {
        value
    }

    fn since(
        &self,
        first: IVec3,
        values: &mut [f32],
        before: Option<Held<'_>>,
        local: IVec3,
        _voxel_size: f32,
        free: f32,
    ) -> bool {
        let Some(work) = self.work(BrickCoord::containing(first)).filter(|_| free > 0.0) else {
            return false;
        };
        let mut changed = false;
        for (step, value) in values.iter_mut().enumerate() {
            let along = IVec3::X * step as i32;
            let tasks = work.of_block(block_index(local + along));
            if tasks.is_empty() {
                continue;
            }
            let before = before.map_or(*value, |before| before.at(local + along));
            let new = self.through(tasks, first + along, before, *value, free);
            if new != *value {
                *value = new;
                changed = true;
            }
        }
        changed
    }
}

impl Join {
    /// Join `solids`, one after another: softly to the body as it was before
    /// the stroke, and plainly to what the stroke has joined already. Under a
    /// mask, by as much as the mask lets through. What it leaves is to the
    /// bit what a call for each, in their order, does.
    #[contracts::debug_requires(volume.is_recording(), "a solid is joined to the body as it was before the stroke, which is the open stroke's undo record")]
    pub fn add_all(&mut self, volume: &mut Volume, solids: &[&dyn Solid], how: How) {
        self.add_telling(volume, solids, how, None);
    }

    /// [`Join::add_all`], telling `stretch` how far it is. `None` if it was
    /// stopped: some of them are joined then and some are not, and the body
    /// is for nothing but to be dropped.
    pub fn add_all_telling(
        &mut self,
        volume: &mut Volume,
        solids: &[&dyn Solid],
        how: How,
        stretch: Stretch<'_>,
    ) -> Option<()> {
        let steps = Steps::new(stretch, solids.len());
        self.add_telling(volume, solids, how, Some((&steps, solids.len())));
        steps.goes_on().then_some(())
    }

    /// About how much work it is to join `solids`, by the voxels of their
    /// boxes, for a choice of whether to wait for it. One of a wide part's
    /// counts as [`A_WIDE_VOXEL`] of the others.
    pub fn work_of(volume: &Volume, solids: &[&dyn Solid], how: How) -> u64 {
        let rules = Rules::of(how, volume.voxel_size());
        let of = |solid: &&dyn Solid| {
            let narrow = rules
                .box_of(volume, *solid)
                .map_or(0, |(lo, hi)| (hi - lo + IVec3::ONE).as_i64vec3().element_product());
            let wide = wide_part(how).map_or(0, |width| wide::box_voxels(volume, *solid, width));
            narrow.max(0) as u64 + wide.max(0) as u64 * A_WIDE_VOXEL
        };
        solids.iter().map(of).sum()
    }

    /// [`Join::add_all`], telling a step for each solid. Stopped, some of
    /// them are joined and some are not, and the body is for nothing but to
    /// be put back or dropped.
    pub(super) fn add_telling(
        &mut self,
        volume: &mut Volume,
        solids: &[&dyn Solid],
        how: How,
        told: Told<'_>,
    ) {
        let width = wide_part(how);
        let steps = told.map(|(steps, _)| steps);
        let mut from = 0;
        while from < solids.len() && goes_on(told) {
            let mut to = solids.len();
            if let Some(width) = width {
                let mut held = 0;
                let one = solids[from..].iter().take_while(|solid| {
                    held += wide::box_voxels(volume, **solid, width);
                    held <= BATCH_VOXELS
                });
                to = from + one.count().max(1);
            }
            let batch = &solids[from..to];
            self.add_batch(volume, batch, how, width, steps.map(|steps| (steps, batch.len())));
            from = to;
        }
    }

    fn add_batch(
        &mut self,
        volume: &mut Volume,
        solids: &[&dyn Solid],
        how: How,
        width: Option<f32>,
        told: Told<'_>,
    ) {
        let rules = Rules::of(how, volume.voxel_size());
        let parts: Vec<Part<'_>> = solids
            .iter()
            .filter_map(|solid| {
                let (lo, hi) = rules.box_of(volume, *solid)?;
                Some(Part { solid: *solid, lo, hi, sure: solid.sure() / rules.voxel_size })
            })
            .collect();
        // The wide part of each, all from the body as it was. With one alone
        // the working space is kept for the next: a drag lays a run a move.
        let wide: Vec<Option<Reached>> = match width {
            None => parts.iter().map(|_| None).collect(),
            Some(width) => {
                let reached = |spreads: &mut wide::Spreads, part: &Part<'_>| {
                    goes_on(told).then(|| spreads.reaches(volume, part.solid, how.cut, width))?
                };
                match &parts[..] {
                    [part] => vec![reached(&mut self.spreads, part)],
                    parts => parts.par_iter().map_init(wide::Spreads::default, reached).collect(),
                }
            }
        };

        let touched = bricks_touched(volume, &rules, &parts, &wide);
        let work: Vec<Work> =
            touched.par_iter().filter_map(|brick| work_of(&rules, &parts, &wide, brick)).collect();
        let which: FxHashMap<BrickCoord, u32> =
            work.iter().enumerate().map(|(at, work)| (work.visit.coord, at as u32)).collect();
        let visits: Vec<Visit> = work.iter().map(|work| work.visit).collect();
        let asked: usize = work.iter().map(|work| work.tasks.len()).sum();

        let shared = Shared::of(told, visits.len());
        let pass = Pass { rules, parts: &parts, wide: &wide, work: &work, which: &which };
        // The blocks with nothing to do are left, and all of them once it is
        // stopped.
        let leave = |coord: BrickCoord, _: Held<'_>, lines: &mut [u32; BRICK_DIM * BRICK_DIM]| {
            if !Shared::takes_the_next(&shared) {
                lines.fill(u32::MAX);
                return;
            }
            let Some(work) = pass.work(coord) else {
                return;
            };
            for block in (0..IN_A_BRICK).filter(|block| work.of_block(*block).is_empty()) {
                let [x, y, z] =
                    [block % BLOCKS, block / BLOCKS % BLOCKS, block / (BLOCKS * BLOCKS)]
                        .map(|at| at * BLOCK);
                let bits = ((1u32 << BLOCK) - 1) << x;
                for z in z..z + BLOCK {
                    for y in y..y + BLOCK {
                        lines[y + z * BRICK_DIM] |= bits;
                    }
                }
            }
        };
        volume.edit_visits_since(
            &visits,
            asked as i64 * (BLOCK * BLOCK * BLOCK) as i64,
            leave,
            &pass,
        );
        self.boxes.extend(parts.iter().map(|part| (part.lo, part.hi)));
        self.boxes.extend(wide.iter().flatten().map(Reached::span));
    }
}

/// A brick of a pass, and which of the solids may change it, in their order.
struct Touched {
    coord: BrickCoord,
    solids: Vec<u32>,
}

/// The bricks that `parts` and their `wide` parts may change, strictly
/// ascending in z, y and x: none that the mask protects all of, and none that
/// is all at the end a join moves toward.
fn bricks_touched(
    volume: &Volume,
    rules: &Rules,
    parts: &[Part<'_>],
    wide: &[Option<Reached>],
) -> Vec<Touched> {
    let may_change = |coord: BrickCoord| {
        volume.mask().protection_fill(coord) != Some(PROTECTED)
            && (rules.plain || volume.brick_fill(coord) != Some(rules.end))
    };
    let between = |lo: IVec3, hi: IVec3| {
        bricks_between(BrickCoord::containing(lo).0, BrickCoord::containing(hi).0)
    };
    let mut found: Vec<(BrickCoord, u32)> = parts
        .par_iter()
        .zip(wide)
        .enumerate()
        .flat_map_iter(|(which, (part, wide))| {
            let near = between(part.lo, part.hi).filter(|coord| {
                // Every voxel of the brick is at least this far from it.
                let off = rules.off(part.solid, coord.origin(), BRICK_DIM);
                off - BRICK_HALF_DIAGONAL < rules.reach
            });
            let spread = wide.iter().flat_map(|wide| {
                let (lo, hi) = wide.span();
                between(lo, hi)
            });
            near.chain(spread).filter(|coord| may_change(*coord)).map(move |at| (at, which as u32))
        })
        .collect();
    found.par_sort_unstable_by_key(|(BrickCoord(at), which)| (at.z, at.y, at.x, *which));
    found.dedup();
    found
        .chunk_by(|one, next| one.0 == next.0)
        .map(|same| Touched {
            coord: same[0].0,
            solids: same.iter().map(|(_, which)| *which).collect(),
        })
        .collect()
}

/// What is to be done to each block of a brick, or nothing for one that no
/// block of is to be visited.
fn work_of(
    rules: &Rules,
    parts: &[Part<'_>],
    wide: &[Option<Reached>],
    brick: &Touched,
) -> Option<Work> {
    let origin = brick.coord.origin();
    let mut found: Vec<(u16, Task)> = Vec::new();
    // The blocks of the brick that the box from `lo` to `hi` has a part of,
    // and whether all of each is in it.
    let blocks = |lo: IVec3, hi: IVec3| {
        let first = (lo.max(origin) - origin) >> BLOCK_SHIFT;
        let last = (hi.min(brick.coord.max_voxel()) - origin) >> BLOCK_SHIFT;
        (first.z..=last.z)
            .flat_map(move |z| (first.y..=last.y).map(move |y| (y, z)))
            .flat_map(move |(y, z)| (first.x..=last.x).map(move |x| IVec3::new(x, y, z)))
            .map(move |block| {
                let lowest = origin + (block << BLOCK_SHIFT);
                let whole = lowest.cmpge(lo).all() && (lowest + (BLOCK as i32 - 1)).cmple(hi).all();
                (block_index(block << BLOCK_SHIFT) as u16, lowest, whole)
            })
    };
    for &solid in &brick.solids {
        let part = &parts[solid as usize];
        for (index, lowest, whole) in blocks(part.lo, part.hi) {
            if let Some(kind) = rules.of_block(part.solid, lowest) {
                found.push((index, Task { solid, kind, at_the_edge: !whole }));
            }
        }
        if let Some(wide) = &wide[solid as usize] {
            let (lo, hi) = wide.span();
            for (index, lowest, whole) in blocks(lo, hi) {
                if wide.has_any(lowest, lowest + (BLOCK as i32 - 1)) {
                    found.push((index, Task { solid, kind: Kind::Wide, at_the_edge: !whole }));
                }
            }
        }
    }
    let (index, _) = found.first()?;
    let place = |index: u16| {
        let index = index as usize;
        IVec3::new(
            (index % BLOCKS) as i32,
            (index / BLOCKS % BLOCKS) as i32,
            (index / (BLOCKS * BLOCKS)) as i32,
        )
    };
    let (mut low, mut high) = (place(*index), place(*index));
    // By the block, and within a block in the order they were found.
    let mut first = Box::new([0_u32; IN_A_BRICK + 1]);
    for (index, _) in &found {
        first[*index as usize + 1] += 1;
        (low, high) = (low.min(place(*index)), high.max(place(*index)));
    }
    for index in 0..IN_A_BRICK {
        first[index + 1] += first[index];
    }
    let mut next = first.clone();
    let mut tasks = vec![found[0].1; found.len()];
    for (index, task) in &found {
        let at = &mut next[*index as usize];
        tasks[*at as usize] = *task;
        *at += 1;
    }
    let visit = Visit {
        coord: brick.coord,
        lo: origin + (low << BLOCK_SHIFT),
        hi: origin + (high << BLOCK_SHIFT) + (BLOCK as i32 - 1),
        state: (),
    };
    Some(Work { visit, first, tasks })
}

#[cfg(test)]
#[path = "pass_tests.rs"]
mod tests;
