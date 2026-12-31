// SPDX-License-Identifier: AGPL-3.0-only

//! Which bricks of a box an edit opens, and how much of each.
//!
//! One plan for the three grids a body is made of: the field
//! ([`super::Volume::edit_voxels_where`]), the mask
//! ([`super::Volume::edit_mask_where`]) and a layer of the paint
//! ([`super::Volume::edit_paint_where`]). An edit covers a box, and most of
//! a box is bricks it cannot change: outside its ball, protected, or all one
//! value that it leaves alone. The caller says which, a brick at a time, in
//! a [`BrickVerdict`]; what the brick holds is in the [`BrickPreview`] it is
//! handed.
//!
//! What a plan leaves out is never opened, recorded for undo or marked for
//! the remesh, so a verdict has to be right and not only likely: what an
//! edit leaves is the same to the bit with the plan and without it. The
//! tests hold every caller to that with `volume::without_settled`, which
//! turns the plan off.

use glam::IVec3;

use crate::brick::{BRICK_DIM, BRICK_VOXELS, BrickCoord};
use crate::paint::field::bricks_between;
use crate::tally::{self, Part};

/// Voxels to visit below which an edit of the field stays on one core. The
/// mask and the paint have their own (`ACROSS_FROM` in `side_write.rs`).
///
/// Measured, and it matters in both directions. Sending a small stamp to a
/// thread pool cost more than it saved and put the fast drag case over its
/// budget. Two bricks' worth of voxels sits comfortably between the two
/// regimes.
pub(crate) const PARALLEL_VOXEL_THRESHOLD: i64 = 2 * BRICK_VOXELS as i64;

/// What is known about one brick before an edit decides whether to touch it.
///
/// `V` is what a voxel of the grid holds: a distance, a protection or a
/// paint.
///
/// The useful part is [`BrickPreview::uniform`]. Most of a large brush's box is
/// deep interior or far exterior, saturated at a single value across whole
/// bricks, and a brush that resamples or averages cannot change a region that
/// already reads as one value everywhere. Answering that before the brick is
/// made dense is what keeps a 20 mm brush from allocating and rewriting thirty
/// megabytes it will not change.
#[derive(Debug, Clone, Copy)]
pub struct BrickPreview<V = f32> {
    pub coord: BrickCoord,
    /// Inclusive world voxel range of this brick that the edit's box covers.
    pub lo: IVec3,
    pub hi: IVec3,
    /// `Some(v)` when every voxel of this brick holds `v`, which covers both a
    /// uniform tile and an absent brick -- absent reads as [`crate::OUTSIDE`]
    /// in the field and as bare in the paint. `None` when the brick carries
    /// detail, or may.
    ///
    /// For the mask it is RESOLVED protection, as [`BrickPreview::mask`] is.
    ///
    /// This says nothing about its neighbours. A brush that answers
    /// [`BrickVerdict::OnlyNearDifferentNeighbours`] is telling the volume it
    /// leaves `v` alone, and the volume works out how much of the brick is far
    /// enough from anything else for that to hold.
    pub uniform: Option<V>,
    /// `Some(p)` when every voxel of this brick resolves to the same
    /// protection `p`, which covers an absent mask brick as well as a collapsed
    /// tile. `None` when the mask carries detail across it.
    ///
    /// **RESOLVED protection, with polarity already applied**, so
    /// `Some(`[`crate::PROTECTED`]`)` means "no brush may touch any of this" whichever
    /// way the polarity is pointing. Reading it as the stored byte instead
    /// would fire the skip on the fully FREE bricks the moment Invert is on,
    /// which is the loudest possible way to get masking wrong.
    ///
    /// Always `Some(`[`crate::UNMASKED`]`)` for an edit that passed `use_mask` as
    /// false, so a caller that does not mask sees a mask that protects nothing
    /// rather than a mask it has to reason about.
    pub mask: Option<u8>,
}

/// What an edit wants done with one brick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrickVerdict {
    /// Nothing in it can change, so do not read it, make it dense, record it
    /// for undo or write it.
    ///
    /// A fully protected brick is the strongest case there is for this, and the
    /// only one that needs no reasoning about neighbours at all: a mask kills
    /// the WRITE rather than the read, so there is nothing that could reach in
    /// and no rim to leave behind. The consequence is worth stating plainly --
    /// a stroke over a masked region gets cheaper, not dearer.
    Skip,
    /// Resolve every voxel of it that the edit's box covers.
    Whole,
    /// It holds one value that this edit leaves alone, so only the part of it
    /// within reach of a neighbour holding something different can change.
    ///
    /// Only legal when [`BrickPreview::uniform`] is `Some`. This is where the
    /// bulk of a large brush's saving comes from, and it is much stronger than
    /// asking for the whole neighbourhood to be uniform: a brick is 32 voxels
    /// across and a stamp reads two, so a tile sitting against the surface
    /// still has 96 percent of itself out of reach.
    OnlyNearDifferentNeighbours,
    /// It holds one value everywhere, and the edit has worked out for itself
    /// which part of it can change. Only that inclusive voxel range is
    /// resolved, and the rest is left exactly as it was.
    ///
    /// [`BrickVerdict::OnlyNearDifferentNeighbours`] is this with the volume
    /// doing the working out, which it can only do for an edit whose reads come
    /// from the volume. A warping gesture reads a copy locked before the
    /// gesture started and displaces by tens of voxels along the drag, so
    /// neither the grid nor the shape of the reach is the volume's to reason
    /// about, and it answers for itself. See [`crate::brush::MoveStroke`].
    OnlyWithin(IVec3, IVec3),
}

impl BrickVerdict {
    /// The part of the inclusive box `lo..=hi` of a brick that is to be
    /// visited, for an edit that never answers
    /// [`BrickVerdict::OnlyNearDifferentNeighbours`]: how much that leaves is
    /// the plan's to work out, from the bricks round this one.
    pub(crate) fn within(self, lo: IVec3, hi: IVec3) -> Option<(IVec3, IVec3)> {
        debug_assert!(self != BrickVerdict::OnlyNearDifferentNeighbours, "asked of the plan");
        match self {
            BrickVerdict::Skip => None,
            BrickVerdict::Whole | BrickVerdict::OnlyNearDifferentNeighbours => Some((lo, hi)),
            BrickVerdict::OnlyWithin(near_lo, near_hi) => clipped(lo, hi, near_lo, near_hi),
        }
    }
}

/// What of the inclusive box `lo..=hi` is in the other, if anything is.
fn clipped(lo: IVec3, hi: IVec3, near_lo: IVec3, near_hi: IVec3) -> Option<(IVec3, IVec3)> {
    let (lo, hi) = (lo.max(near_lo), hi.min(near_hi));
    lo.cmple(hi).all().then_some((lo, hi))
}

/// What the last edit's planning phase decided, brick by brick and voxel by
/// voxel.
///
/// Bricks alone cannot answer whether the skipping is working. A brick the
/// classifier narrowed to a two voxel slab still counts as one visited brick,
/// so a brick ratio reads a 94 percent saving as no saving at all. The voxel
/// counts are the ones to look at; the verdict tallies say which rule earned
/// them.
///
/// For the tests: a build that ships counts the voxels to visit
/// ([`Plan::voxels`]) and nothing else.
#[cfg(test)]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlanStats {
    /// Bricks the edit's box covers, whatever was decided about them.
    pub bricks_in_box: usize,
    /// Bricks the edit ruled out entirely, by either verdict.
    pub bricks_skipped: usize,
    /// Bricks resolved over the whole of what the box covers.
    pub bricks_whole: usize,
    /// Bricks narrowed to the part within reach of a different neighbour,
    /// by [`BrickVerdict::OnlyNearDifferentNeighbours`] or
    /// [`BrickVerdict::OnlyWithin`].
    pub bricks_narrowed: usize,
    /// Voxels the edit's box covers.
    pub voxels_in_box: i64,
    /// Bricks with detail in them whose settled voxels were found and left
    /// alone, one by one. Those voxels are still in [`Plan::voxels`]: they
    /// are found on the workers, where nothing is counted. See
    /// `volume/settled.rs`.
    pub bricks_settled: usize,
}

/// One brick an edit visits: which, the box of it to edit, and what the
/// edit keeps for that brick alone (a stroke's coverage of it, a spray's
/// amounts), which is `()` for most.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Visit<T = ()> {
    pub coord: BrickCoord,
    pub lo: IVec3,
    pub hi: IVec3,
    pub state: T,
}

impl<T> Visit<T> {
    pub(crate) fn voxels(&self) -> i64 {
        (self.hi - self.lo + IVec3::ONE).as_i64vec3().element_product()
    }

    /// The same visit, with something of its own to keep.
    pub(crate) fn with<S>(self, state: S) -> Visit<S> {
        let Self { coord, lo, hi, .. } = self;
        Visit { coord, lo, hi, state }
    }
}

/// Every brick of the inclusive voxel box `lo..=hi`, each over all the box
/// covers of it: a plan that leaves nothing out.
pub(crate) fn visits_of(lo: IVec3, hi: IVec3) -> impl Iterator<Item = Visit> {
    bricks_between(BrickCoord::containing(lo).0, BrickCoord::containing(hi).0)
        .map(move |coord| Visit {
            coord,
            lo: lo.max(coord.origin()),
            hi: hi.min(coord.max_voxel()),
            state: (),
        })
        .filter(|visit| visit.lo.cmple(visit.hi).all())
}

/// A plan, and the working space it is made in, kept from edit to edit by
/// whoever makes many.
#[derive(Debug)]
pub(crate) struct Plan<V> {
    /// One entry per brick of the edit's box, plus as many rings around it as
    /// the edit's reach can cross: `Some(v)` when every voxel of that brick holds
    /// `v`. Laid out with X fastest, from the grown box's minimum brick.
    pub fills: Vec<Option<V>>,
    /// The lowest brick of that grid and how many bricks it is each way.
    pub grid_min: IVec3,
    pub grid_size: IVec3,
    /// Bricks the classifier kept, strictly ascending in z, y and x.
    pub visits: Vec<Visit>,
    /// How many voxels those come to: what says whether an edit is worth the
    /// other cores.
    pub voxels: i64,
    /// What was decided, for a test to see.
    #[cfg(test)]
    pub stats: PlanStats,
}

impl<V> Default for Plan<V> {
    fn default() -> Self {
        Self {
            fills: Vec::new(),
            grid_min: IVec3::ZERO,
            grid_size: IVec3::ZERO,
            visits: Vec::new(),
            voxels: 0,
            #[cfg(test)]
            stats: PlanStats::default(),
        }
    }
}

impl<V: Copy + PartialEq> Plan<V> {
    /// Work out which bricks of the inclusive voxel box `v_min..=v_max` the
    /// edit will visit, and how much of each.
    ///
    /// Two passes. The first records, for every brick of the box and of as many
    /// rings of bricks around it as `reach` can cross ([`rings_of`]), whether
    /// it holds a single value everywhere -- one map lookup each, which `fill`
    /// makes. The second
    /// offers each brick of the box to `decide`, and for the ones it answers
    /// [`BrickVerdict::OnlyNearDifferentNeighbours`] about, narrows the range
    /// to whatever sits within `reach` voxels of a neighbour that holds
    /// something else.
    ///
    /// `reach` is `None` for an edit that never gives that answer, and there
    /// is then no ring: round a stamp two bricks across it is seven looked up
    /// for each one of the box.
    ///
    /// The mask is answered per brick by `protection` -- one lookup, no ring,
    /// because a mask kills the write and so needs no neighbour reasoning.
    pub(crate) fn make(
        &mut self,
        v_min: IVec3,
        v_max: IVec3,
        reach: Option<i32>,
        fill: impl Fn(BrickCoord) -> Option<V>,
        protection: impl Fn(BrickCoord) -> Option<u8>,
        mut decide: impl FnMut(&BrickPreview<V>) -> BrickVerdict,
    ) {
        let _planning = tally::during(Part::Planning);
        let b_min = BrickCoord::containing(v_min).0;
        let b_max = BrickCoord::containing(v_max).0;
        // As many bricks of margin as a voxel at a brick's face reads across.
        let rings = reach.map_or(0, rings_of);
        let ring = IVec3::splat(rings);
        let grid_min = b_min - ring;
        let grid_size = b_max - b_min + IVec3::ONE + 2 * ring;
        self.grid_min = grid_min;
        self.grid_size = grid_size;

        self.fills.clear();
        self.fills.reserve(grid_size.max(IVec3::ZERO).as_i64vec3().element_product() as usize);
        for z in 0..grid_size.z {
            for y in 0..grid_size.y {
                for x in 0..grid_size.x {
                    self.fills.push(fill(BrickCoord(grid_min + IVec3::new(x, y, z))));
                }
            }
        }

        let at = |brick: IVec3| {
            let local = brick - grid_min;
            (local.x + local.y * grid_size.x + local.z * grid_size.x * grid_size.y) as usize
        };

        self.visits.clear();
        self.voxels = 0;
        #[cfg(test)]
        {
            self.stats = PlanStats::default();
        }
        for bz in b_min.z..=b_max.z {
            for by in b_min.y..=b_max.y {
                for bx in b_min.x..=b_max.x {
                    let brick = IVec3::new(bx, by, bz);
                    let coord = BrickCoord(brick);
                    let lo = v_min.max(coord.origin());
                    let hi = v_max.min(coord.max_voxel());
                    if lo.cmpgt(hi).any() {
                        continue;
                    }
                    let mut visit = Visit { coord, lo, hi, state: () };
                    #[cfg(test)]
                    {
                        self.stats.bricks_in_box += 1;
                        self.stats.voxels_in_box += visit.voxels();
                    }

                    let uniform = self.fills[at(brick)];
                    // Resolved protection, not the stored byte: see
                    // `BrickPreview::mask`.
                    let mask = protection(coord);
                    let verdict = decide(&BrickPreview { coord, lo, hi, uniform, mask });
                    let within = match verdict {
                        BrickVerdict::Skip | BrickVerdict::Whole => verdict.within(lo, hi),
                        BrickVerdict::OnlyWithin(..) => {
                            debug_assert!(
                                uniform.is_some(),
                                "a brick with detail in it has no constant to leave alone"
                            );
                            verdict.within(lo, hi)
                        }
                        BrickVerdict::OnlyNearDifferentNeighbours => match (uniform, reach) {
                            // `None` when nothing else is close enough to
                            // reach in, so the whole brick stays the value it
                            // is.
                            (Some(value), Some(reach)) => reachable_from_elsewhere(
                                brick,
                                value,
                                reach,
                                rings,
                                &at,
                                &self.fills,
                            ),
                            _ => {
                                debug_assert!(
                                    uniform.is_some(),
                                    "a brick with detail in it has no constant to leave alone"
                                );
                                debug_assert!(reach.is_some(), "an edit with no reach has no ring");
                                Some((lo, hi))
                            }
                        },
                    };
                    let within =
                        within.and_then(|(near_lo, near_hi)| clipped(lo, hi, near_lo, near_hi));
                    let Some((near_lo, near_hi)) = within else {
                        #[cfg(test)]
                        {
                            self.stats.bricks_skipped += 1;
                        }
                        continue;
                    };
                    (visit.lo, visit.hi) = (near_lo, near_hi);
                    #[cfg(test)]
                    if verdict == BrickVerdict::Whole {
                        self.stats.bricks_whole += 1;
                    } else {
                        self.stats.bricks_narrowed += 1;
                    }
                    self.voxels += visit.voxels();
                    self.visits.push(visit);
                }
            }
        }
    }
}

/// How many bricks away the furthest is that has a voxel within `reach` voxels
/// of a brick's face, and so has to be asked what it holds: one for a reach of
/// up to a brick, 32 voxels, two for up to 64. Never none, for what is found
/// beside a brick is read by more than the narrowing (`Volume::make_lines`).
///
/// It was one whatever the reach, and a reach past a brick was cut to a brick:
/// a brick of one value that something two bricks off reached into was left as
/// it was, under a brush of more than 80 voxels at full strength (issue 874).
fn rings_of(reach: i32) -> i32 {
    debug_assert!(reach >= 0, "an edit reads {reach} voxels from the one it writes");
    (reach + BRICK_DIM as i32 - 1).div_euclid(BRICK_DIM as i32).max(1)
}

/// The part of a uniform brick that an edit could still change, given that the
/// brick holds `value` everywhere and can read `reach` voxels past its own
/// faces.
///
/// Returns the inclusive voxel range within `reach` of a brick that holds
/// something other than `value`, or `None` when every brick up to `rings` away
/// ([`rings_of`]), the 26 beside it or more, holds `value` too and the brick is
/// therefore untouchable.
///
/// A bounding box of the union rather than the union itself, which is exact
/// whenever the differing neighbours are all on one side -- the usual case,
/// because what makes a neighbour differ is the surface passing through it.
fn reachable_from_elsewhere<V: PartialEq>(
    brick: IVec3,
    value: V,
    reach: i32,
    rings: i32,
    at: &impl Fn(IVec3) -> usize,
    fills: &[Option<V>],
) -> Option<(IVec3, IVec3)> {
    let dim = BRICK_DIM as i32;
    let origin = brick * dim;
    let last = origin + IVec3::splat(dim - 1);

    let mut lo = IVec3::splat(i32::MAX);
    let mut hi = IVec3::splat(i32::MIN);

    for dz in -rings..=rings {
        for dy in -rings..=rings {
            for dx in -rings..=rings {
                let offset = IVec3::new(dx, dy, dz);
                if offset == IVec3::ZERO {
                    continue;
                }
                if fills[at(brick + offset)].as_ref() == Some(&value) {
                    continue;
                }
                // The slab of this brick lying within `reach` of that
                // neighbour, per axis: the near face, the far face, or all of
                // it when the neighbour is not offset along that axis at all.
                let mut near_lo = origin;
                let mut near_hi = last;
                for axis in 0..3 {
                    // What is left of the reach past the bricks between.
                    let left = reach - (offset[axis].abs() - 1) * dim;
                    match offset[axis].signum() {
                        -1 => near_hi[axis] = near_hi[axis].min(origin[axis] + left - 1),
                        1 => near_lo[axis] = near_lo[axis].max(last[axis] - left + 1),
                        _ => {}
                    }
                }
                if near_lo.cmpgt(near_hi).any() {
                    continue;
                }
                lo = lo.min(near_lo);
                hi = hi.max(near_hi);
            }
        }
    }

    (lo.cmple(hi).all()).then_some((lo, hi))
}
