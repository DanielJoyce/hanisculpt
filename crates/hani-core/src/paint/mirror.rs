// SPDX-License-Identifier: AGPL-3.0-only

//! What a mirror's twin of a stamp of paint asks, and where: the question
//! the stamp itself asks, at the voxel that is the mirror image, so that
//! the two sides take the same paint to the bit (issue 701).
//!
//! # Why
//!
//! A twin asked for itself: the brush carried across, over its own side of
//! the model. For a loaded brush that comes to the same. A drybrush and a
//! sponge read the rolling ball (`ball.rs`), and the ball is worked out on
//! a lattice in the room's order: of two points as near a node it keeps the
//! first along x. On a mirrored model every node ON the plane has two such
//! points, one the image of the other, so the two sides of the plane read
//! different ones. And where the plane is not a plane of the lattice, which
//! is coarser than the voxels for a large brush, the lattice lies otherwise
//! on the two sides and they read different balls altogether.
//!
//! No order of looking mends that without changing what paint without a
//! mirror reads, which is not to change. So the twin reads what the stamp
//! read: where the model round it is the image of the model round the
//! stamp, to the bit, that is what it would have read worked out in a
//! mirror. Where it is not, the two sides are not the same model, and the
//! twin reads the ball of its own side as it did.
//!
//! So the side that is pressed decides the paint of both. Where the two sides
//! would read different balls, a stroke on one side and the same stroke on
//! the other leave different paint, each of them the same on its two sides.

use glam::{IVec3, Mat3, Vec3};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::brick::{BRICK_DIM, BrickCoord};
use crate::brush::{Flip, Stamp, Symmetry};
use crate::paint::field::bricks_between;
use crate::region::FieldRegion;
use crate::surface::{self, Foot};
use crate::volume::Volume;

/// How far off a whole number of voxels a copy may land and still be one
/// that takes voxels to voxels: what rounding leaves of a plane given in
/// millimetres.
const OFF_THE_LATTICE: f32 = 1e-3;

/// A copy that takes every voxel to a voxel: a mirror across a plane
/// through voxels or half way between them, a quarter turn, or several.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct VoxelFlip {
    /// Nought and one and minus one.
    turn: Mat3,
    by: IVec3,
}

impl VoxelFlip {
    /// `flip` as voxels of `voxel` mm see it, or `None` where it takes them
    /// between voxels. `None` for the copy that is no copy as well, which
    /// has nothing to carry.
    pub(crate) fn of(flip: Flip, voxel: f32) -> Option<Self> {
        if flip == Flip::IDENTITY {
            return None;
        }
        let near = |from: Vec3| (from - from.round()).abs().max_element() < OFF_THE_LATTICE;
        let Mat3 { x_axis, y_axis, z_axis } = flip.linear;
        let by = flip.offset / voxel;
        [x_axis, y_axis, z_axis, by].into_iter().all(near).then(|| Self {
            turn: Mat3::from_cols(x_axis.round(), y_axis.round(), z_axis.round()),
            by: by.round().as_ivec3(),
        })
    }

    /// The copy that takes the side of one twin to the side of another, each
    /// given by its own from the stamp's; `None` where they are one side.
    pub(crate) fn between(one: Option<Self>, other: Option<Self>) -> Option<Self> {
        let still = Self { turn: Mat3::IDENTITY, by: IVec3::ZERO };
        let (one, other) = (one.unwrap_or(still), other.unwrap_or(still));
        let turn = other.turn * one.turn.transpose();
        let between = Self { turn, by: other.by - (turn * one.by.as_vec3()).as_ivec3() };
        (between != still).then_some(between)
    }

    /// Where the stamp's `voxel` is on the twin's side.
    #[inline]
    pub(crate) fn image(&self, voxel: IVec3) -> IVec3 {
        (self.turn * voxel.as_vec3()).as_ivec3() + self.by
    }

    /// Which of the stamp's voxels the twin's `voxel` is the image of.
    #[inline]
    pub(crate) fn source(&self, voxel: IVec3) -> IVec3 {
        (self.turn.transpose() * (voxel - self.by).as_vec3()).as_ivec3()
    }

    /// [`VoxelFlip::image`] of a place between voxels, in voxels.
    #[inline]
    pub(super) fn point(&self, at: Vec3) -> Vec3 {
        self.turn * at + self.by.as_vec3()
    }

    /// The way a direction on the twin's side is on the stamp's.
    #[inline]
    pub(crate) fn back(&self, along: Vec3) -> Vec3 {
        self.turn.transpose() * along
    }

    /// The way a direction on the stamp's side is on the twin's.
    #[inline]
    pub(super) fn direction(&self, along: Vec3) -> Vec3 {
        self.turn * along
    }
}

/// Which stamp a place's brush is asked of, and at which position: the
/// stamp the twin is the image of, at the voxel's own image, wherever the
/// copy takes voxels to voxels; and otherwise the twin, where it lies.
#[derive(Debug, Clone, Copy)]
pub(super) struct Asks {
    pub(super) stamp: Stamp,
    pub(super) flip: Option<VoxelFlip>,
}

impl Asks {
    /// Of `twin`, a copy of a stroke's own stamp `source`, or that stamp.
    #[contracts::debug_requires(
        source.twin == Flip::IDENTITY,
        "a stamp a symmetry carried is no stroke's own"
    )]
    pub(super) fn of(source: &Stamp, twin: &Stamp, voxel: f32) -> Self {
        let flip = VoxelFlip::of(twin.twin, voxel);
        Self { stamp: if flip.is_some() { *source } else { *twin }, flip }
    }

    /// The box of voxels the paint goes in, of the box from `lo` to `hi` the
    /// stamp asked of lies in. Carried as voxels: worked out from the twin's
    /// own place, a box that ends on a voxel ends beside it by rounding.
    pub(super) fn covers(&self, (lo, hi): (IVec3, IVec3)) -> (IVec3, IVec3) {
        match &self.flip {
            Some(flip) => {
                let (one, other) = (flip.image(lo), flip.image(hi));
                (one.min(other), one.max(other))
            }
            None => (lo, hi),
        }
    }

    /// Where to ask of the voxel at `position`, on a lattice of
    /// `voxel_size`.
    #[inline]
    pub(super) fn position(&self, voxel: IVec3, position: Vec3, voxel_size: f32) -> Vec3 {
        match &self.flip {
            Some(flip) => flip.source(voxel).as_vec3() * voxel_size,
            None => position,
        }
    }

    /// The slope of the field, read where the paint goes, as the stamp asked
    /// of would have read it: for its own side of the model
    /// (`brush/facing.rs`).
    #[inline]
    pub(super) fn slope(&self, slope: Vec3) -> Vec3 {
        self.flip.map_or(slope, |flip| flip.back(slope))
    }

    /// The point of the surface `voxel` is paint for, one step down the
    /// gradient from it, as the stamp asked of has it: from the field's
    /// `value` there and its [`Asks::slope`].
    #[inline]
    pub(super) fn foot(&self, voxel: IVec3, value: f32, slope: Vec3) -> Foot {
        let voxel = self.flip.map_or(voxel, |flip| flip.source(voxel));
        surface::foot_of(voxel, value, slope)
            .unwrap_or(Foot { at: voxel.as_vec3(), normal: Vec3::ZERO })
    }

    /// Where the ball is read for a [`Asks::foot`] at `at`: with the model
    /// there the `image` of the one the stamp is on, where the stamp read it.
    #[inline]
    pub(super) fn rolled_at(&self, at: Vec3, image: bool) -> Vec3 {
        self.flip.filter(|_| !image).map_or(at, |flip| flip.point(at))
    }

    /// The normal of a [`Asks::foot`] in the room, which no mirror turns: the
    /// light's.
    #[inline]
    pub(super) fn in_room(&self, normal: Vec3) -> Vec3 {
        self.flip.map_or(normal, |flip| flip.direction(normal))
    }
}

/// A box of voxels, from its lowest to its highest.
type Span = (IVec3, IVec3);

/// Which bricks of the field are the image of the field on the other side,
/// to the bit, as strokes of paint have found them. Each is compared once
/// for as long as the field stays as it is, which paint leaves it: for a wide
/// brush the comparison is most of what a mirror's first stamp costs.
#[derive(Debug, Default)]
pub(crate) struct Alike {
    generation: u64,
    /// Of each brick the box of its voxels that are not the image, if any.
    seen: Vec<(VoxelFlip, FxHashMap<BrickCoord, Option<Span>>)>,
}

impl Alike {
    /// For each box of voxels in `places`, whether the field in it and for
    /// `within` voxels round it is `flip`'s image of the field where it comes
    /// from. What is not is held as one box in each brick, so a place may be
    /// refused for a voxel a little further off.
    pub(crate) fn round(
        &mut self,
        volume: &Volume,
        flip: VoxelFlip,
        places: &[Span],
        within: f32,
    ) -> Vec<bool> {
        let Some(&(lo, hi)) = places.first() else {
            return Vec::new();
        };
        if self.generation != volume.field_generation() {
            self.seen.clear();
            self.generation = volume.field_generation();
        }
        let place = self.seen.iter().position(|(held, _)| *held == flip).unwrap_or_else(|| {
            // Those of a symmetry since moved or turned off.
            if self.seen.len() >= Symmetry::MAX_TWINS {
                self.seen.clear();
            }
            self.seen.push((flip, FxHashMap::default()));
            self.seen.len() - 1
        });
        let seen = &mut self.seen[place].1;
        let (lo, hi) =
            places.iter().fold((lo, hi), |(lo, hi), (first, last)| (lo.min(*first), hi.max(*last)));
        let reach = IVec3::splat(within.ceil() as i32);
        let (first, last) =
            (BrickCoord::containing(lo - reach), BrickCoord::containing(hi + reach));
        let all: Vec<BrickCoord> = bricks_between(first.0, last.0).collect();
        let asked: Vec<(BrickCoord, Option<Span>)> = all
            .iter()
            .filter(|coord| !seen.contains_key(coord))
            .copied()
            .collect::<Vec<_>>()
            .into_par_iter()
            .map_init(FieldRegion::new, |region, coord| {
                (coord, not_the_image(volume, flip, coord, region))
            })
            .collect();
        seen.extend(asked);
        let unlike: Vec<Span> = all.iter().filter_map(|at| seen[at]).collect();
        let gap = |lo: IVec3, hi: IVec3, round: &Span| {
            (round.0 - hi).max(lo - round.1).max(IVec3::ZERO).as_vec3().length_squared()
        };
        places
            .iter()
            .map(|(lo, hi)| !unlike.iter().any(|not| gap(*lo, *hi, not) <= within * within))
            .collect()
    }
}

/// The box round the voxels of the brick at `coord` whose field is not, to the
/// bit, `flip`'s image of the field where it comes from; `None` where all is.
fn not_the_image(
    volume: &Volume,
    flip: VoxelFlip,
    coord: BrickCoord,
    region: &mut FieldRegion,
) -> Option<Span> {
    let (one, other) = (flip.source(coord.origin()), flip.source(coord.max_voxel()));
    let (lo, hi) = (one.min(other), one.max(other));
    if let Some(fill) = volume.brick_fill(coord)
        && bricks_between(BrickCoord::containing(lo).0, BrickCoord::containing(hi).0)
            .all(|from| volume.brick_fill(from) == Some(fill))
    {
        return None;
    }
    volume.snapshot(lo, hi, region);
    let held = volume.brick(coord);
    let dim = BRICK_DIM as i32;
    let origin = coord.origin();
    let mut not = None;
    for z in 0..dim {
        for y in 0..dim {
            for x in 0..dim {
                let here = held.map_or(crate::brick::OUTSIDE, |brick| {
                    brick.get(x as usize, y as usize, z as usize)
                });
                let voxel = origin + IVec3::new(x, y, z);
                if here != region.get(flip.source(voxel)) {
                    let (lo, hi): (IVec3, IVec3) = not.unwrap_or((voxel, voxel));
                    not = Some((lo.min(voxel), hi.max(voxel)));
                }
            }
        }
    }
    not
}
