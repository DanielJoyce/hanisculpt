// SPDX-License-Identifier: AGPL-3.0-only

//! Which voxels a stamp of the mask takes when it stays on the side of the
//! model it is pressed on (issue 695).
//!
//! The rule is the paint's, [`behind::takes`] (`brush/behind.rs`): all of a
//! surface down to side on from the stamp, and of one turned away from it what
//! is not behind the side it is on. What the mask adds is **the voxels that
//! are on no surface**. Paint has none there. The mask has: the surface grows
//! out into the air under Draw and sinks into the model under a carve, and a
//! mask that was a skin of the field's band alone would let go of a softly
//! masked face three voxels on. The field says nothing of a way out there,
//! since its distances stop at the band. So such a voxel is on the side of the
//! surface nearest to it along the stamp's own way, up or down: the near half
//! of a thick wall and the air before it are the near side's, the far half and
//! the air behind it are not.
//!
//! The way is the axis of the lattice nearest to the stamp's. Along any line
//! through a wall of even thickness the half way point is the middle of the
//! wall, so the axis serves as well as the way itself, and a line of voxels is
//! read in order.

use std::cell::OnceCell;
use std::sync::OnceLock;

use glam::{IVec3, Vec3};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, INSIDE, OUTSIDE, brick_index};
use crate::brush::behind::{self, BEYOND, Behind, Twins, Under, Within};
use crate::brush::facing::{Side, on_its_side};
use crate::brush::{Flip, Stamp};
use crate::paint::field::bricks_between;
use crate::paint::mirror::VoxelFlip;
use crate::volume::Volume;

/// How much of each voxel of one brick a stamp takes, in 255ths.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Share {
    All(u8),
    Each(Box<[u8; BRICK_VOXELS]>),
}

impl Share {
    /// `shares` as one where they are: most of a wide stamp's bricks are all
    /// on its side.
    fn of(shares: Box<[u8; BRICK_VOXELS]>) -> Self {
        let first = shares[0];
        if shares.iter().all(|share| *share == first) {
            Share::All(first)
        } else {
            Share::Each(shares)
        }
    }

    #[inline]
    pub(super) fn at(&self, index: usize) -> u8 {
        match self {
            Share::All(share) => *share,
            Share::Each(shares) => shares[index],
        }
    }
}

/// The nearest surface one way along a line, and how much of it is taken.
#[derive(Debug, Clone, Copy)]
struct End {
    /// Its place along the brick's line, which may be off the brick.
    at: i32,
    share: u8,
}

/// The side of the model one stamp is on, to ask of a brick at a time.
pub(super) struct OneSide {
    side: Side,
    /// What of what the brush reaches is behind that side, where the way each
    /// surface faces does not say it all.
    behind: Option<Behind>,
    /// The axis nearest to the way the stamp's side faces, and which way
    /// along it that is.
    axis: usize,
    up: i32,
    /// How far along the axis a surface is looked for, in voxels: twice the
    /// brush's radius, past which one is further from any voxel under the
    /// brush than the surface it is pressed on.
    far: i32,
}

/// How many bricks from which they are worked out across the cores.
const ACROSS_FROM: usize = 2;

impl OneSide {
    /// `stamp` with its side worked out, before it is mirrored, so that every
    /// twin has the image of it.
    pub(super) fn found(volume: &Volume, stamp: &Stamp, radius: f32) -> Stamp {
        on_its_side(volume, stamp, radius)
    }

    /// The side of `twin`, a copy of a `stamp` of [`OneSide::found`].
    pub(super) fn of(
        volume: &Volume,
        stamp: &Stamp,
        twin: &Stamp,
        radius: f32,
        twins: &mut Twins,
    ) -> Self {
        let voxel_size = volume.voxel_size();
        let way = twin.surface.way();
        let size = way.abs();
        let axis = (0..3).fold(0, |most, axis| if size[axis] > size[most] { axis } else { most });
        Self {
            side: twin.surface,
            behind: behind(volume, stamp, twin, radius, twins),
            axis,
            up: if way[axis] < 0.0 { -1 } else { 1 },
            far: (2.0 * radius / voxel_size).ceil() as i32,
        }
    }

    /// The shares of `bricks`, in their order.
    pub(super) fn of_bricks(&self, volume: &Volume, bricks: &[BrickCoord]) -> Vec<Share> {
        self.among(volume, &self.surfaces(volume, bricks), bricks)
    }

    /// The shares of `bricks` and of those beside them that `reached` says the
    /// stamp gets to, for one that reads a voxel's neighbours.
    pub(super) fn and_beside(
        &self,
        volume: &Volume,
        bricks: &[BrickCoord],
        reached: impl Fn(BrickCoord) -> bool,
    ) -> FxHashMap<BrickCoord, Share> {
        let mut surfaces = self.surfaces(volume, bricks);
        let mut all: FxHashMap<BrickCoord, Share> =
            bricks.iter().copied().zip(self.among(volume, &surfaces, bricks)).collect();
        let mut beside: Vec<BrickCoord> = bricks
            .iter()
            .filter(|coord| all[*coord] != Share::All(0))
            .flat_map(|coord| BESIDE.map(|step| BrickCoord(coord.0 + step)))
            .filter(|coord| !all.contains_key(coord) && reached(*coord))
            .collect();
        beside.sort_unstable_by_key(|coord| coord.0.to_array());
        beside.dedup();
        for (coord, surface) in self.surfaces(volume, &beside) {
            surfaces.entry(coord).or_insert(surface);
        }
        let shares = self.among(volume, &surfaces, &beside);
        all.extend(beside.into_iter().zip(shares));
        all
    }

    fn among(&self, volume: &Volume, surfaces: &Surfaces<'_>, bricks: &[BrickCoord]) -> Vec<Share> {
        if bricks.len() < ACROSS_FROM {
            return bricks.iter().map(|coord| self.brick(volume, surfaces, *coord)).collect();
        }
        bricks.par_iter().map(|coord| self.brick(volume, surfaces, *coord)).collect()
    }

    /// The bricks with a surface that a line of one of `bricks` may be asked
    /// to, none of them read yet.
    fn surfaces<'a>(&self, volume: &'a Volume, bricks: &[BrickCoord]) -> Surfaces<'a> {
        let far = self.bricks_far();
        let mut asked: FxHashSet<BrickCoord> = FxHashSet::default();
        for coord in bricks {
            asked.extend((-far..=far).map(|on| BrickCoord(coord.0 + self.along(on))));
        }
        asked
            .into_iter()
            .filter_map(|coord| {
                let brick = volume.brick(coord)?;
                (!saturated_throughout(brick))
                    .then(|| (coord, Surface { brick, edges: OnceLock::new() }))
            })
            .collect()
    }

    fn bricks_far(&self) -> i32 {
        1 + self.far / BRICK_DIM as i32
    }

    /// `on` steps along the axis.
    fn along(&self, on: i32) -> IVec3 {
        let mut step = IVec3::ZERO;
        step[self.axis] = on;
        step
    }

    fn takes(&self, voxel: IVec3, slope: Vec3) -> u8 {
        let [takes] = behind::takes(self.behind.as_ref(), [&self.side], voxel, slope);
        (takes * 255.0).round() as u8
    }

    fn brick(&self, volume: &Volume, surfaces: &Surfaces<'_>, coord: BrickCoord) -> Share {
        const DIM: i32 = BRICK_DIM as i32;
        const STRIDES: [usize; 3] = [1, BRICK_DIM, BRICK_DIM * BRICK_DIM];
        let field = volume.brick(coord);
        let origin = coord.origin();
        let stride = STRIDES[self.axis];
        let (one, other) = ((self.axis + 1) % 3, (self.axis + 2) % 3);
        let lines = (0..DIM).flat_map(|b| (0..DIM).map(move |a| (a, b)));
        // The bricks below and above, looked up once and not for every line.
        let (below, above) = (OnceCell::new(), OnceCell::new());
        let below = |line| {
            self.seek(volume, below.get_or_init(|| self.beyond(surfaces, coord, -1)), -1, line)
        };
        let above = |line| {
            self.seek(volume, above.get_or_init(|| self.beyond(surfaces, coord, 1)), 1, line)
        };

        // One value of the band throughout has no way out: side on.
        if matches!(field, Some(Brick::Uniform(value)) if !is_saturated(*value)) {
            return Share::All(255);
        }
        let Some(field @ Brick::Dense(values)) = field else {
            // On no surface: only what is above and below it says.
            let mut ends = [(None, None); BRICK_DIM * BRICK_DIM];
            for (line, ends) in ends.iter_mut().enumerate() {
                *ends = (below(line), above(line));
            }
            let first = ends[0].0.or(ends[0].1).map_or(255, |end| end.share);
            let same = |end: &Option<End>| end.is_none_or(|end| end.share == first);
            // A line with no surface at all is taken, so it is one with the
            // rest only where they are.
            if ends.iter().all(|(low, high)| {
                same(low) && same(high) && (low.is_some() || high.is_some() || first == 255)
            }) {
                return Share::All(first);
            }
            let mut shares = nothing();
            for ((a, b), (low, high)) in lines.zip(ends) {
                let base = a as usize * STRIDES[one] + b as usize * STRIDES[other];
                for t in 0..DIM {
                    shares[base + t as usize * stride] = self.nearer(t, low, high);
                }
            }
            return Share::of(shares);
        };

        let mut shares = nothing();
        for (line, (a, b)) in lines.enumerate() {
            let base = a as usize * STRIDES[one] + b as usize * STRIDES[other];
            let place = |t: i32| {
                let mut voxel = origin;
                voxel[one] += a;
                voxel[other] += b;
                voxel[self.axis] += t;
                voxel
            };
            let mut low: Option<End> = None;
            // Where a run of voxels on no surface began.
            let mut run: Option<i32> = None;
            for t in 0..DIM {
                let index = base + t as usize * stride;
                if is_saturated(values[index]) {
                    run.get_or_insert(t);
                    continue;
                }
                let share = self.takes(place(t), volume.slope_in(field, place(t), index));
                shares[index] = share;
                let here = Some(End { at: t, share });
                if let Some(from) = run.take() {
                    let low = low.or_else(|| below(line));
                    for t in from..t {
                        shares[base + t as usize * stride] = self.nearer(t, low, here);
                    }
                }
                low = here;
            }
            if let Some(from) = run {
                let low = low.or_else(|| below(line));
                let high = above(line);
                for t in from..DIM {
                    shares[base + t as usize * stride] = self.nearer(t, low, high);
                }
            }
        }
        Share::of(shares)
    }

    /// The share of the voxel at `t` along a line, on no surface, between the
    /// surfaces `low` and `high`: the nearer one's, and half way the one's on
    /// the stamp's side. With neither there is no far side to be on.
    #[inline]
    fn nearer(&self, t: i32, low: Option<End>, high: Option<End>) -> u8 {
        match (low, high) {
            (None, None) => 255,
            (Some(end), None) | (None, Some(end)) => end.share,
            (Some(low), Some(high)) => {
                let past = (t - low.at) - (high.at - t);
                let high_wins = past > 0 || (past == 0 && self.up > 0);
                if high_wins { high.share } else { low.share }
            }
        }
    }

    /// The bricks with a surface beyond the one at `coord` by `way` along the
    /// axis, nearest first, and how many bricks on each is.
    fn beyond<'a, 'b>(
        &self,
        surfaces: &'b Surfaces<'a>,
        coord: BrickCoord,
        way: i32,
    ) -> Vec<(i32, BrickCoord, &'b Surface<'a>)> {
        (1..=self.bricks_far())
            .filter_map(|on| {
                let there = BrickCoord(coord.0 + self.along(on * way));
                Some((on * way, there, surfaces.get(&there)?))
            })
            .collect()
    }

    /// The first voxel of a surface met going `way` through the bricks
    /// `beyond`, along `line`.
    fn seek(
        &self,
        volume: &Volume,
        beyond: &[(i32, BrickCoord, &Surface<'_>)],
        way: i32,
        line: usize,
    ) -> Option<End> {
        beyond.iter().find_map(|(on, coord, surface)| {
            let edges = surface.edges.get_or_init(|| self.edges(volume, *coord, surface.brick));
            let (first, last) = edges[line];
            let end = if way > 0 { first } else { last }?;
            Some(End { at: on * BRICK_DIM as i32 + end.at, ..end })
        })
    }

    /// The first and the last voxel of a surface along each line of a brick.
    fn edges(&self, volume: &Volume, coord: BrickCoord, brick: &Brick) -> Edges {
        const DIM: i32 = BRICK_DIM as i32;
        let (one, other) = ((self.axis + 1) % 3, (self.axis + 2) % 3);
        let origin = coord.origin();
        let mut edges: Edges = Box::new([(None, None); BRICK_DIM * BRICK_DIM]);
        for (line, edges) in edges.iter_mut().enumerate() {
            let mut local = IVec3::ZERO;
            local[one] = (line % BRICK_DIM) as i32;
            local[other] = (line / BRICK_DIM) as i32;
            let index = |at: i32| {
                let mut local = local;
                local[self.axis] = at;
                (local, brick_index(local.x as usize, local.y as usize, local.z as usize))
            };
            let on_a_surface = |at: &i32| match brick {
                Brick::Dense(values) => !is_saturated(values[index(*at).1]),
                Brick::Uniform(value) => !is_saturated(*value),
            };
            let end = |at: i32| {
                let (local, index) = index(at);
                let voxel = origin + local;
                End { at, share: self.takes(voxel, volume.slope_in(brick, voxel, index)) }
            };
            if let Some(first) = (0..DIM).find(on_a_surface) {
                let last = (first..DIM).rev().find(on_a_surface).unwrap_or(first);
                *edges = (Some(end(first)), Some(end(last)));
            }
        }
        edges
    }
}

/// Where the mask's brush gets to.
struct Ball {
    centre: Vec3,
    radius: f32,
}

impl Within for Ball {
    #[inline]
    fn within(&self, at: Vec3, times: f32) -> bool {
        at.distance(self.centre) <= self.radius * times
    }

    #[inline]
    fn within_all(&self, at: Vec3, round: f32, times: f32) -> Option<bool> {
        let (gap, radius) = (at.distance(self.centre), self.radius * times);
        // Rounding is far less than this.
        let near = radius * 1e-3;
        let all = gap + round < radius - near;
        (all || gap - round > radius + near).then_some(all)
    }
}

/// What is behind the side of `twin`, asked as `stamp` asks it where the copy
/// between them takes voxels to voxels, of what is within the brush's ball.
#[contracts::debug_requires(
    stamp.twin == Flip::IDENTITY,
    "a stamp a symmetry carried is no stroke's own"
)]
fn behind(
    volume: &Volume,
    stamp: &Stamp,
    twin: &Stamp,
    radius: f32,
    twins: &mut Twins,
) -> Option<Behind> {
    if radius <= 0.0 {
        return None;
    }
    let flip = VoxelFlip::of(twin.twin, volume.voxel_size());
    let asked = if flip.is_some() { stamp } else { twin };
    let over = |times: f32| {
        let extent = Vec3::splat(radius * times);
        volume.voxel_bounds(asked.centre - extent, asked.centre + extent)
    };
    let (lo, hi) = over(1.0);
    let (one, other) = flip.map_or((lo, hi), |flip| (flip.image(lo), flip.image(hi)));
    let (first, last) = (one.min(other), one.max(other));
    let bricks: Vec<(BrickCoord, IVec3, IVec3)> =
        bricks_between(BrickCoord::containing(first).0, BrickCoord::containing(last).0)
            .map(|coord| (coord, first.max(coord.origin()), last.min(coord.max_voxel())))
            .collect();
    let (lo, hi) = over(BEYOND);
    let within = Ball { centre: asked.centre, radius };
    Under { volume, flip, bricks: &bricks, from: [asked.centre; 2], lo, hi, within }
        .behind(&[asked.surface], twins)
}

/// The first and the last surface along each line of a brick.
type Edges = Box<[(Option<End>, Option<End>); BRICK_DIM * BRICK_DIM]>;

/// A brick with a surface in it, and its edges once a line has asked: every
/// brick above and below it asks the same, so they are worked out once.
struct Surface<'a> {
    brick: &'a Brick,
    edges: OnceLock<Edges>,
}

type Surfaces<'a> = FxHashMap<BrickCoord, Surface<'a>>;

/// The shares of a brick and of the six it touches, in the order of
/// [`BESIDE`], for a stamp that reads a voxel's neighbours: taken out of the
/// map once a brick, and not by every voxel at its faces.
pub(super) struct SharesRound<'a> {
    pub(super) own: &'a Share,
    beside: [&'a Share; 6],
    /// Whether all of all seven is on the side, and nothing is weighed.
    all: bool,
}

impl<'a> SharesRound<'a> {
    /// A brick beside that is not among `shares` is one the stamp does not
    /// get to.
    pub(super) fn new(shares: &'a FxHashMap<BrickCoord, Share>, coord: BrickCoord) -> Self {
        const NONE: &Share = &Share::All(0);
        let of = |coord: BrickCoord| shares.get(&coord).unwrap_or(NONE);
        let own = of(coord);
        let beside = BESIDE.map(|step| of(BrickCoord(coord.0 + step)));
        let all = [own].iter().chain(&beside).all(|share| **share == Share::All(255));
        Self { own, beside, all }
    }

    /// The shares of the six neighbours of the voxel at `index`, in the order
    /// of [`BESIDE`], or `None` where all of all of them is on the side.
    #[inline]
    pub(super) fn beside(&self, index: usize) -> Option<[u8; 6]> {
        const LAST: usize = BRICK_DIM - 1;
        if self.all {
            return None;
        }
        let shares = std::array::from_fn(|way| {
            let stride = [1, BRICK_DIM, BRICK_DIM * BRICK_DIM][way / 2];
            let at = index / stride % BRICK_DIM;
            match (way % 2 == 0, at) {
                (true, LAST) => self.beside[way].at(index - LAST * stride),
                (true, _) => self.own.at(index + stride),
                (false, 0) => self.beside[way].at(index + LAST * stride),
                (false, _) => self.own.at(index - stride),
            }
        });
        (shares != [255; 6]).then_some(shares)
    }
}

/// The steps to the six neighbours of a voxel or a brick.
pub(super) const BESIDE: [IVec3; 6] =
    [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z];

fn nothing() -> Box<[u8; BRICK_VOXELS]> {
    vec![0_u8; BRICK_VOXELS].into_boxed_slice().try_into().expect("BRICK_VOXELS")
}

/// Whether a distance is past the band, and so on no surface.
#[inline]
fn is_saturated(distance: f32) -> bool {
    distance <= INSIDE || distance >= OUTSIDE
}

fn saturated_throughout(brick: &Brick) -> bool {
    matches!(brick, Brick::Uniform(value) if is_saturated(*value))
}

#[cfg(test)]
#[path = "one_side_tests.rs"]
mod tests;
