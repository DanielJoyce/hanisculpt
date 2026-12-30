// SPDX-License-Identifier: AGPL-3.0-only

//! Which pieces of what a stroke added stand proud of the body: see
//! [`PROUD`].
//!
//! **By a distance, and not by a difference of two fields** (issues 313 and
//! 316). A point stands proud when no point of the body before the stroke is
//! within [`PROUD`] of it, whatever the field before reads there: over a narrow
//! pit it is flatter than a distance and over a bump it is steeper, and the
//! rule that read it as one kept films under a voxel high and dropped others
//! over.
//!
//! It is dear asked of every voxel, and is not: a piece is kept at the first
//! point found, which for a piece that is high is about the first looked at,
//! and a point that does not stand proud is found out by the body straight
//! under it, which is looked for first.

use std::sync::atomic::{AtomicBool, Ordering};

use glam::{IVec3, Vec3};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use super::{Bits, Built, PROUD, value_at, voxel_at};
use crate::brick::{BRICK_VOXELS, Brick, BrickCoord, NARROW_BAND, brick_index};
use crate::cavity::{DIRECTIONS, face_tables};
use crate::split::{NO_LABEL, Scratch, Sets, label_dense};
use crate::volume::Volume;

/// The fewest voxels of a piece that is kept beside a larger one. The lattice
/// makes crumbs of one or two where the fringe of a map meets it aslant (issue
/// 286), each within 2.9 voxels of a larger piece (measured, 25 crumbs of the maps
/// that come with the application; on 72 other bodies three lay 5 to 7 off, and
/// are kept). By itself a piece as small is a detail, and is
/// kept: a ridge a voxel and a half wide at 45 degrees is nothing but such.
const LEAST: u32 = 4;

/// How near a larger piece a crumb is, in voxels.
const BESIDE: i32 = NARROW_BAND as i32;

/// The body before the stroke and as it is now, read the way round that adds.
struct Rise<'a> {
    volume: &'a Volume,
    sign: f32,
}

impl Rise<'_> {
    fn before(&self, point: Vec3) -> f32 {
        self.sign * self.volume.sample_world_before(point * self.volume.voxel_size())
    }

    fn now(&self, point: Vec3) -> f32 {
        self.sign * self.volume.sample_world(point * self.volume.voxel_size())
    }

    /// Whether no point of the body before is within `far` voxels of `point`.
    fn clear(&self, point: Vec3, far: f32) -> bool {
        let mut read = self.before(point);
        if read <= 0.0 {
            return false;
        }
        // Down to the body, and from where that ends to the nearest of it.
        let mut at = point;
        for _ in 0..3 {
            let across = |step: Vec3| self.before(at + step) - self.before(at - step);
            let slope =
                Vec3::new(across(Vec3::X * 0.5), across(Vec3::Y * 0.5), across(Vec3::Z * 0.5));
            let foot = at - slope * (read / slope.length_squared().max(1.0e-6));
            let Some(way) = (foot - point).try_normalize() else {
                break;
            };
            at = point + way * far;
            read = self.before(at);
            if read <= 0.0 {
                return false;
            }
        }
        // None of it in any cell that is as near: there is none.
        let (lo, hi) = ((point - far).floor().as_ivec3(), (point + far).ceil().as_ivec3());
        let mut solid = false;
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    solid |=
                        self.sign * self.volume.sample_voxel_before(IVec3::new(x, y, z)) <= 0.0;
                }
            }
        }
        !solid
            || !(0..27).filter(|way| *way != 13).any(|way| {
                let way = (IVec3::new(way % 3, way / 3 % 3, way / 9) - IVec3::ONE).as_vec3();
                let way = way.normalize() * far;
                self.before(point + way) <= 0.0 || self.before(point + way * 0.5) <= 0.0
            })
    }

    /// Where the surface now is between `voxel`, which is inside it, and a
    /// neighbour `step` away that is not.
    fn crossing(&self, voxel: IVec3, step: IVec3) -> Option<Vec3> {
        let read = |voxel: IVec3| self.sign * self.volume.sample_voxel(voxel);
        if read(voxel + step) < 0.0 {
            return None;
        }
        let (from, step) = (voxel.as_vec3(), step.as_vec3());
        // Straight between two voxels along a line of them, and not across.
        let (mut inside, mut outside) = (0.0_f32, 1.0_f32);
        for _ in 0..8 {
            let middle = (inside + outside) * 0.5;
            *(if self.now(from + step * middle) < 0.0 { &mut inside } else { &mut outside }) =
                middle;
        }
        Some(from + step * inside)
    }

    /// Whether the piece stands proud at `voxel` of it or on the surface beside
    /// it.
    fn stands(&self, voxel: IVec3, was: f32) -> bool {
        if was > 0.0 && self.clear(voxel.as_vec3(), PROUD) {
            return true;
        }
        let mut nearly = false;
        for step in ways(1) {
            if let Some(point) = self.crossing(voxel, step) {
                if self.clear(point, PROUD) {
                    return true;
                }
                nearly = nearly || self.clear(point, PROUD * 0.95);
            }
        }
        // The top of a cell is not on its edges.
        nearly
            && (ways(2).chain(ways(3)))
                .filter_map(|step| self.crossing(voxel, step))
                .any(|point| self.clear(point, PROUD))
    }
}

/// The steps to the neighbours of a voxel that differ from it along `axes`.
fn ways(axes: i32) -> impl Iterator<Item = IVec3> {
    (0..27)
        .map(|way| IVec3::new(way % 3, way / 3 % 3, way / 9) - IVec3::ONE)
        .filter(move |step| step.abs().element_sum() == axes)
}

/// The pieces of what was lifted, joined across the faces of their voxels.
struct Pieces {
    /// The piece of each voxel of each brick, numbered within the brick.
    labels: Vec<Vec<u16>>,
    /// The first number of each brick among all of them.
    offsets: Vec<usize>,
    /// The number each of them all is one with.
    whole: Vec<u32>,
    /// How many voxels that has.
    sizes: Vec<u32>,
}

impl Pieces {
    fn of(built: &[Built], slot_of: &FxHashMap<BrickCoord, usize>) -> Self {
        let (labels, local): (Vec<Vec<u16>>, Vec<Vec<u32>>) = (built.par_iter())
            .map_init(Scratch::default, |scratch, built| match &built.brick {
                Brick::Dense(values) => {
                    let sizes = label_dense(values, scratch);
                    (std::mem::take(&mut scratch.labels), sizes)
                }
                Brick::Uniform(_) if built.inside(0) => {
                    (vec![0; BRICK_VOXELS], vec![BRICK_VOXELS as u32])
                }
                Brick::Uniform(_) => (vec![NO_LABEL; BRICK_VOXELS], Vec::new()),
            })
            .unzip();
        let offsets: Vec<usize> = (local.iter())
            .scan(0, |next, sizes| Some(std::mem::replace(next, *next + sizes.len())))
            .collect();
        let mut sets = Sets::new(local.iter().map(Vec::len).sum());
        let tables = face_tables();
        for (slot, brick) in built.iter().enumerate() {
            // Each pair of bricks from the lower of the two.
            for face in [0, 2, 4] {
                let Some(&other) = slot_of.get(&BrickCoord(brick.coord.0 + DIRECTIONS[face]))
                else {
                    continue;
                };
                for (here, there) in &tables[face] {
                    let (here, there) = (labels[slot][*here], labels[other][*there]);
                    if here != NO_LABEL && there != NO_LABEL {
                        let one = offsets[slot] + usize::from(here);
                        sets.union(one as u32, (offsets[other] + usize::from(there)) as u32);
                    }
                }
            }
        }
        let count = local.iter().map(Vec::len).sum::<usize>() as u32;
        let whole: Vec<u32> = (0..count).map(|label| sets.find(label)).collect();
        let mut sizes = vec![0; whole.len()];
        for (whole, voxels) in whole.iter().zip(local.iter().flatten()) {
            sizes[*whole as usize] += voxels;
        }
        Self { labels, offsets, whole, sizes }
    }

    /// The piece that voxel `index` of a brick is of, if it is of one.
    #[inline]
    fn piece(&self, slot: usize, index: usize) -> Option<usize> {
        let label = self.labels[slot][index];
        (label != NO_LABEL).then(|| self.whole[self.offsets[slot] + usize::from(label)] as usize)
    }

    /// Which of the pieces that stand `proud` are of under [`LEAST`] voxels and
    /// within [`BESIDE`] of one that is not.
    fn crumbs(
        &self,
        built: &[Built],
        slot_of: &FxHashMap<BrickCoord, usize>,
        proud: &[bool],
    ) -> Vec<bool> {
        let mut crumbs = vec![false; self.sizes.len()];
        if !(self.sizes.iter().zip(proud)).any(|(size, proud)| *proud && *size < LEAST) {
            return crumbs;
        }
        let larger = |at: IVec3| {
            let coord = BrickCoord::containing(at);
            let local = (at - coord.origin()).to_array().map(|at| at as usize);
            (slot_of.get(&coord))
                .and_then(|slot| self.piece(*slot, brick_index(local[0], local[1], local[2])))
                .is_some_and(|piece| proud[piece] && self.sizes[piece] >= LEAST)
        };
        let found: Vec<usize> = (built.par_iter().enumerate())
            .flat_map_iter(|(slot, brick)| {
                (0..BRICK_VOXELS).filter_map(move |index| {
                    let piece = self.piece(slot, index)?;
                    let small = proud[piece] && self.sizes[piece] < LEAST;
                    small.then(|| (piece, voxel_at(brick.coord, index)))
                })
            })
            .filter(|(_, at)| {
                let reach = || -BESIDE..=BESIDE;
                reach().any(|z| {
                    reach().any(|y| {
                        reach().any(|x| {
                            let step = IVec3::new(x, y, z);
                            step.length_squared() <= BESIDE * BESIDE && larger(*at + step)
                        })
                    })
                })
            })
            .map(|(piece, _)| piece)
            .collect();
        for piece in found {
            crumbs[piece] = true;
        }
        crumbs
    }
}

/// For each voxel of each brick, whether it is in a piece that stands proud
/// somewhere and is no crumb of a larger one.
pub(super) fn kept(
    volume: &Volume,
    built: &[Built],
    slot_of: &FxHashMap<BrickCoord, usize>,
    sign: f32,
) -> Vec<Bits> {
    let rise = Rise { volume, sign };
    let pieces = Pieces::of(built, slot_of);
    // Whether each is known to, which any voxel of it may find.
    let proud: Vec<AtomicBool> = pieces.sizes.iter().map(|_| AtomicBool::new(false)).collect();
    built.par_iter().enumerate().for_each(|(slot, brick)| {
        let before = volume.brick_before_stroke(brick.coord);
        for index in 0..BRICK_VOXELS {
            let Some(piece) = pieces.piece(slot, index) else {
                continue;
            };
            if proud[piece].load(Ordering::Relaxed) {
                continue;
            }
            if rise.stands(voxel_at(brick.coord, index), sign * value_at(before, index)) {
                proud[piece].store(true, Ordering::Relaxed);
            }
        }
    });
    let proud: Vec<bool> = proud.into_iter().map(AtomicBool::into_inner).collect();
    let crumbs = pieces.crumbs(built, slot_of, &proud);
    (0..built.len())
        .into_par_iter()
        .map(|slot| {
            let mut kept = Bits::default();
            for index in 0..BRICK_VOXELS {
                let piece = pieces.piece(slot, index);
                if piece.is_some_and(|piece| proud[piece] && !crumbs[piece]) {
                    kept.set(index);
                }
            }
            kept
        })
        .collect()
}
