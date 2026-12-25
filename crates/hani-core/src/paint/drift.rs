// SPDX-License-Identifier: AGPL-3.0-only

//! How far the paint of each voxel is from where its material is now.
//!
//! A Move carries the paint by copying it from the nearest voxel, never by
//! blending, since a blend blurs an edge a little at every move and a
//! finish's code is no colour to blend. So each lock of a Move leaves the
//! paint up to half a voxel, on each axis, from where the material went. The
//! field is blended and goes the whole way, and the next lock starts from
//! both. Before this was kept, a hundred moves of a third of a voxel took the
//! surface thirty voxels and its paint none (issue 503).
//!
//! What is left over is kept here, a [`Drift`] a voxel, and the next lock
//! reads it ([`DriftRegion::source`]). The error is then near that of one
//! copy however many moves there were, but where the material was squeezed and
//! stretched again: paint squeezed off the grid is lost.
//!
//! **One for the whole stack of layers,** which a Move carries alike.
//!
//! **It is of the paint that drifted and of no other.** What any other stroke
//! lays belongs where it is laid. So where a stroke that is no Move changed
//! the paint of any layer, its end puts the drift back to none, there and as
//! far round it as a lookup goes ([`Drift::forget_round`]): a voxel by a new
//! line would otherwise still say that its paint is found where the line now
//! is. Found from the stroke's own record of the paint, so that no tool has to
//! know of it. Paint left alone in that margin stays where it is seen, and is
//! out by what it was out by before.
//!
//! **Beside the document, not in it.** It is undone and redone with the
//! stroke that wrote it, and a duplicate has it. No file does, and a body
//! made anew (a turn, a resample) starts with none: either loses what was
//! left over once.
//!
//! Kept in a [`PaintField`], which has four bytes a voxel, a record for undo
//! and nothing where nothing is: absent, as bare, is no drift.

use glam::{IVec3, Vec3};

use super::field::{BARE, PaintBrick, PaintField, PaintRegion, Rgba, can_hold_paint};
use crate::brick::{BRICK_DIM, Block, Brick, BrickCoord};
use crate::volume::plan::Visit;
use crate::volume::side_write::{GridBrick, Recorded};
use crate::volume::{Altered, Bits, Held, Near, VolumeStats, worn};
use rustc_hash::FxHashMap;

/// How far from the nearest voxel, along each axis, the one whose paint is
/// taken may be: what a reader of a [`DriftRegion`] has to have locked round
/// the box it asks about.
pub(crate) const STRAY: i32 = 2;

/// Steps to a voxel.
const STEPS: f32 = 256.0;
/// The most steps ten bits hold either way: just under two voxels.
const MOST: f32 = 511.0;

/// From a voxel to where its paint belongs, in voxels, as it is kept: ten bits
/// an axis, and a bit that says there is one, in the byte a paint keeps its
/// coverage in.
///
/// One too long to keep is cut short, which is harmless: it is long only
/// where the material was stretched and many voxels wear one paint, and the
/// place it is cut to is among them.
fn kept(drift: Vec3) -> Rgba {
    let steps = (drift * STEPS).round().clamp(Vec3::splat(-MOST), Vec3::splat(MOST)).as_ivec3();
    if steps == IVec3::ZERO {
        return BARE;
    }
    let bits = |step: i32| (step + 512) as u32;
    (1 << 30 | bits(steps.z) << 20 | bits(steps.y) << 10 | bits(steps.x)).to_le_bytes()
}

fn read(kept: Rgba) -> Vec3 {
    if kept == BARE {
        return Vec3::ZERO;
    }
    let bits = u32::from_le_bytes(kept);
    let step = |shift: u32| (bits >> shift & 1023) as i32 - 512;
    IVec3::new(step(0), step(10), step(20)).as_vec3() / STEPS
}

/// The prior drift of a set of bricks, as the live bricks: what an undo entry
/// keeps packed.
pub(crate) type DriftsBefore = Vec<(BrickCoord, Option<PaintBrick>)>;

/// The drift of a body's paint, and the open stroke's record of it.
#[derive(Debug, Default)]
pub(crate) struct Drift {
    held: PaintField,
    recorder: Option<Recorded<PaintBrick>>,
    /// Whether the open stroke is a Move that carried paint.
    carried: bool,
}

/// OR into `out` the voxels at which two bricks of paint differ, one that is
/// not there being bare.
fn differing(was: Option<&PaintBrick>, is: Option<&PaintBrick>, out: &mut Bits) {
    let bare = PaintBrick::tile(BARE);
    let (was, is) = (was.unwrap_or(&bare).held(), is.unwrap_or(&bare).held());
    for (line, bits) in out.iter_mut().enumerate() {
        let start = IVec3::new(0, (line % BRICK_DIM) as i32, (line / BRICK_DIM) as i32);
        for x in 0..BRICK_DIM as i32 {
            let at = start + IVec3::X * x;
            *bits |= u32::from(was.at(at) != is.at(at)) << x;
        }
    }
}

impl Drift {
    /// Whether two hold the same, for the tests.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn same_as(&self, other: &Drift) -> bool {
        self.held.bricks() == other.held.bricks()
    }

    pub(crate) fn begin_stroke(&mut self) {
        self.recorder = Some(FxHashMap::default());
        self.carried = false;
    }

    /// Put the drift back to none round what the open stroke painted, unless
    /// it is a Move. `priors` is the stroke's record of the paint, each layer
    /// by some name for it, and `now` what a brick of a layer holds now.
    pub(crate) fn forget_round<'a, L: Copy>(
        &mut self,
        priors: &[((L, BrickCoord), Option<PaintBrick>)],
        now: impl Fn(L, BrickCoord) -> Option<&'a PaintBrick>,
        field: &FxHashMap<BrickCoord, Brick>,
    ) {
        if self.carried || self.held.is_empty() {
            return;
        }
        let mut painted: FxHashMap<BrickCoord, Box<Bits>> = FxHashMap::default();
        for ((layer, coord), was) in priors {
            let bits = painted.entry(*coord).or_insert_with(|| Box::new([0; _]));
            differing(was.as_ref(), now(*layer, *coord), bits);
        }
        let near = |coord| Near::round(coord, |coord| painted.get(&coord));
        let mut visits: Vec<Visit> = self
            .held
            .bricks()
            .keys()
            .filter(|coord| near(**coord).any(|bits| bits.is_some()))
            .map(|&coord| Visit { coord, lo: coord.origin(), hi: coord.max_voxel(), state: () })
            .collect();
        self.held.edit_bricks(&mut self.recorder, &mut visits, |visit, brick| {
            let near = near(visit.coord);
            let mut clear = [0; _];
            worn(STRAY as usize, &mut clear, |brick, line| {
                near.all()[brick].map_or(u32::MAX, |bits| !bits[line])
            });
            // Where no paint can lie there is none that drifted.
            let field = Held::of(field.get(&visit.coord));
            brick.each_voxel(visit.coord, visit.lo, visit.hi, |brick, voxel, index| {
                let kept = clear[index / BRICK_DIM] >> (index % BRICK_DIM) & 1 != 0;
                if !kept || !PaintField::paintable(field.at(voxel - visit.coord.origin())) {
                    brick.put(index, BARE);
                }
            })
        });
    }

    pub(crate) fn end_stroke(&mut self) -> DriftsBefore {
        self.held.collapse();
        self.recorder.take().unwrap_or_default().into_iter().collect()
    }

    /// Put `priors` back, and hand out what was there.
    pub(crate) fn put_back(&mut self, priors: DriftsBefore) -> DriftsBefore {
        let swap = |(coord, brick)| {
            let was = self.held.brick(coord).cloned();
            self.held.restore_brick(coord, brick);
            (coord, was)
        };
        priors.into_iter().map(swap).collect()
    }

    pub(crate) fn translated(&self, offset_bricks: IVec3) -> Drift {
        Drift { held: self.held.translated(offset_bricks), recorder: None, carried: false }
    }

    pub(crate) fn add_to_stats(&self, stats: &mut VolumeStats) {
        self.held.add_memory_to_stats(stats);
    }

    /// Copy the drift of the inclusive voxel box `lo..=hi` out.
    pub(crate) fn lock(&self, lo: IVec3, hi: IVec3, region: &mut DriftRegion) {
        region.any = self.held.any_in(lo, hi);
        if region.any {
            self.held.copy_out(lo, hi, &mut region.held);
        }
    }

    /// Write the drift of every voxel of `visits` that can hold paint, from
    /// where it is and what it holds. Nothing is marked for the remesh:
    /// nothing draws it.
    pub(crate) fn edit(
        &mut self,
        field: &FxHashMap<BrickCoord, Brick>,
        visits: &mut [Visit<()>],
        edit: impl Fn(IVec3) -> Option<Vec3> + Sync,
    ) {
        self.carried = true;
        self.held.edit_bricks(&mut self.recorder, visits, |visit, brick| {
            let Some(field) = field.get(&visit.coord).filter(|field| can_hold_paint(field)) else {
                return Altered::NONE;
            };
            brick.each_voxel(visit.coord, visit.lo, visit.hi, |brick, voxel, index| {
                if let Brick::Dense(values) = field
                    && !PaintField::paintable(values[index])
                {
                    return;
                }
                if let Some(drift) = edit(voxel) {
                    brick.put(index, kept(drift));
                }
            })
        });
    }
}

/// The drift of a box of voxels, as it was when a Move locked it.
#[derive(Debug, Default)]
pub(crate) struct DriftRegion {
    held: PaintRegion,
    any: bool,
}

impl DriftRegion {
    /// Whether any voxel of the box had drifted.
    pub(crate) fn any(&self) -> bool {
        self.any
    }

    pub(crate) fn at(&self, voxel: IVec3) -> Vec3 {
        if self.any { read(self.held.get(voxel)) } else { Vec3::ZERO }
    }

    /// The voxel that holds the paint which belongs at `from`, in voxels, and
    /// how far from there it belongs itself.
    ///
    /// With no drift that is the nearest voxel. With some, it is looked for
    /// from there, each step by what the last one was out: drift changes
    /// slowly but where it wraps by a voxel, so that two steps are nearly
    /// always enough. The nearest met is taken.
    #[inline]
    pub(crate) fn source(&self, from: Vec3) -> (IVec3, Vec3) {
        let nearest = from.round().as_ivec3();
        if !self.any {
            return (nearest, nearest.as_vec3() - from);
        }
        let stray = IVec3::splat(STRAY);
        let mut at = nearest;
        let mut best = (nearest, Vec3::INFINITY);
        for _ in 0..3 {
            let off = at.as_vec3() - from + self.at(at);
            if off.length_squared() < best.1.length_squared() {
                best = (at, off);
            }
            let next = (at - off.round().as_ivec3()).clamp(nearest - stray, nearest + stray);
            if next == at {
                break;
            }
            at = next;
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// What is kept is what was given, to half a step, or cut short; and
        /// it is stored as a paint is, bare or with a coverage.
        #[test]
        fn a_drift_is_read_back_as_it_was_kept(drift in prop::array::uniform3(-3.0_f32..3.0)) {
            let drift = Vec3::from_array(drift);
            let stored = kept(drift);
            prop_assert!(stored == BARE || stored[3] != 0);
            let most = Vec3::splat(MOST / STEPS);
            let off = (read(stored) - drift.clamp(-most, most)).abs().max_element();
            prop_assert!(off <= 0.5 / STEPS + 1e-6, "{drift} came back {off} out");
        }
    }
}
