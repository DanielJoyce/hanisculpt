// SPDX-License-Identifier: AGPL-3.0-only

//! What a stroke set down that does not reach the body, taken off again.
//!
//! Issue 719. A map stamped where a model ends goes on past the end
//! (`solid/relief.rs`), and a part of it that lies wholly past, a second bump
//! beside a pillar or a grain, hung in the air by itself. It is not set down.
//!
//! **By what is joined and not by how far off it is.** A voxel is joined when
//! it can be reached, through solid voxels across their faces, from one that
//! was solid before the stroke. A long arm that leans out from the body is
//! joined however far it goes, and a bump a voxel from the body is not.
//!
//! A brick's solid voxels are a bit each, a line of the brick to a word, so
//! that a line is filled and handed to the ones beside it at once: this is
//! asked at every move of a drag.

use std::collections::VecDeque;

use glam::{IVec3, Vec3};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use crate::brick::{BRICK_DIM, Brick, BrickCoord, NARROW_BAND};
use crate::volume::{BrickPreview, BrickVerdict, Held, Volume, VoxelEdit};

const DIM: usize = BRICK_DIM;

/// A bit for each voxel of a brick: the lines along X, by `y + z * DIM`.
pub(crate) type Lines = Box<[u32; DIM * DIM]>;

pub(crate) fn none() -> Lines {
    Box::new([0; DIM * DIM])
}

/// The solid voxels of a brick.
pub(crate) fn solid(brick: Option<&Brick>) -> Lines {
    let mut lines = none();
    match brick {
        None => {}
        Some(Brick::Uniform(value)) => lines.fill(if *value < 0.0 { u32::MAX } else { 0 }),
        Some(Brick::Dense(values)) => {
            for (line, values) in lines.iter_mut().zip(values.as_chunks::<DIM>().0) {
                *line = (values.iter().enumerate())
                    .fold(0, |bits, (x, value)| bits | u32::from(*value < 0.0) << x);
            }
        }
    }
    lines
}

/// Every bit of `within` that touches one of `from` along the line, and so on
/// to the ends of its run.
fn along(mut from: u32, within: u32) -> u32 {
    loop {
        let next = (from | from << 1 | from >> 1) & within;
        if next == from {
            return from;
        }
        from = next;
    }
}

/// One brick the stroke wrote.
struct Part {
    coord: BrickCoord,
    solid: Lines,
    /// Those of its solid voxels that are joined to the body.
    joined: Lines,
}

impl Part {
    fn of(volume: &Volume, coord: BrickCoord) -> Self {
        let solid_now = solid(volume.brick(coord));
        let mut joined = solid(volume.brick_before_stroke(coord));
        for (was, is) in joined.iter_mut().zip(solid_now.iter()) {
            *was &= is;
        }
        Self { coord, solid: solid_now, joined }
    }

    /// Go on through the solid voxels of the brick from those that are
    /// joined, over it and back until nothing more is reached.
    fn fill(&mut self) {
        let mut line = |index: usize| {
            let (y, z) = (index % DIM, index / DIM);
            let within = self.solid[index];
            if within & !self.joined[index] == 0 {
                return false;
            }
            let mut from = self.joined[index];
            from |= if y > 0 { self.joined[index - 1] } else { 0 };
            from |= if y + 1 < DIM { self.joined[index + 1] } else { 0 };
            from |= if z > 0 { self.joined[index - DIM] } else { 0 };
            from |= if z + 1 < DIM { self.joined[index + DIM] } else { 0 };
            let reached = along(from & within, within);
            std::mem::replace(&mut self.joined[index], reached) != reached
        };
        loop {
            let mut more = false;
            for index in 0..DIM * DIM {
                more |= line(index);
            }
            for index in (0..DIM * DIM).rev() {
                more |= line(index);
            }
            if !more {
                return;
            }
        }
    }

    /// Take in what `beside`, the bits of the brick on the `up` side along
    /// `axis`, has at the face between them. Whether that reached anything.
    fn take_in(&mut self, beside: &[u32; DIM * DIM], axis: usize, up: bool) -> bool {
        let (here, there) = if up { (DIM - 1, 0) } else { (0, DIM - 1) };
        let mut more = false;
        let mut join = |index: usize, bits: u32| {
            let new = bits & self.solid[index] & !self.joined[index];
            self.joined[index] |= new;
            more |= new != 0;
        };
        for other in 0..DIM {
            match axis {
                0 => {
                    for index in (0..DIM).map(|y| y + other * DIM) {
                        join(index, (beside[index] >> there & 1) << here);
                    }
                }
                1 => join(here + other * DIM, beside[there + other * DIM]),
                _ => join(other + here * DIM, beside[other + there * DIM]),
            }
        }
        more
    }

    /// Its solid voxels that are not joined to the body.
    fn loose(&self) -> Lines {
        let mut lines = none();
        for ((line, solid), joined) in lines.iter_mut().zip(&*self.solid).zip(&*self.joined) {
            *line = solid & !joined;
        }
        lines
    }
}

/// The brick on the `up` side of `coord` along `axis`.
fn beside(coord: BrickCoord, axis: usize, up: bool) -> BrickCoord {
    let mut beside = coord;
    beside.0[axis] += if up { 1 } else { -1 };
    beside
}

const FACES: [(usize, bool); 6] =
    [(0, false), (0, true), (1, false), (1, true), (2, false), (2, true)];

/// The bricks of the open stroke with what of each is joined to the body.
fn parts_of(volume: &Volume) -> (Vec<Part>, FxHashMap<BrickCoord, usize>) {
    let mut parts: Vec<Part> =
        volume.stroke_bricks().into_par_iter().map(|coord| Part::of(volume, coord)).collect();
    let slot_of: FxHashMap<BrickCoord, usize> =
        parts.iter().enumerate().map(|(slot, part)| (part.coord, slot)).collect();
    // A brick beside the stroke's that it did not write is the body.
    parts.par_iter_mut().for_each(|part| {
        for (axis, up) in FACES {
            let coord = beside(part.coord, axis, up);
            if !slot_of.contains_key(&coord) && volume.brick(coord).is_some() {
                part.take_in(&solid(volume.brick(coord)), axis, up);
            }
        }
        part.fill();
    });
    let mut waiting: VecDeque<usize> = (0..parts.len()).collect();
    while let Some(slot) = waiting.pop_front() {
        for (axis, up) in FACES {
            let Some(&next) = slot_of.get(&beside(parts[slot].coord, axis, up)) else {
                continue;
            };
            let [from, to] = parts.get_disjoint_mut([slot, next]).expect("two bricks");
            if to.take_in(&from.joined, axis, !up) {
                to.fill();
                waiting.push_back(next);
            }
        }
    }
    (parts, slot_of)
}

/// How far from a solid voxel the distance to its surface is told, in voxels:
/// the band, and the voxel the surface may stand past it.
const BAND: i32 = NARROW_BAND as i32 + 1;

/// The voxels of the brick within the band of any of `bits`, those of it and
/// of the 26 round it: along X, then Z, then Y, so that each line is read once.
fn near(bits: &[Option<&Lines>; 27]) -> Lines {
    const REACH: usize = BAND as usize;
    const WIDE: usize = DIM + 2 * REACH;
    // Which brick, 0 to 2, and which line of it, `at` is of a run that begins
    // [`REACH`] lines before the brick.
    let split = |at: usize| ((at + DIM - REACH) / DIM, (at + DIM - REACH) % DIM);
    let mut lines = none();
    if bits.iter().all(Option::is_none) {
        return lines;
    }
    let mut along_x = vec![[0_u32; WIDE]; WIDE];
    for (z, plane) in along_x.iter_mut().enumerate() {
        let (brick_z, z) = split(z);
        for (y, line) in plane.iter_mut().enumerate() {
            let (brick_y, y) = split(y);
            let row = brick_y * 3 + brick_z * 9;
            let [before, here, after] =
                [0, 1, 2].map(|x| bits[row + x].map_or(0, |lines| lines[y + z * DIM]));
            *line = (1..=REACH).fold(here, |found, step| {
                let (up, down) = (here << step, here >> step);
                found | up | down | before >> (DIM - step) | after << (DIM - step)
            });
        }
    }
    for (planes, lines) in along_x.windows(2 * REACH + 1).zip(lines.chunks_mut(DIM)) {
        let wide: [u32; WIDE] =
            std::array::from_fn(|y| planes.iter().fold(0, |all, plane| all | plane[y]));
        for (line, around) in lines.iter_mut().zip(wide.windows(2 * REACH + 1)) {
            *line = around.iter().fold(0, |all, line| all | line);
        }
    }
    lines
}

/// The brick at `coord` and the 26 round it.
pub(crate) fn around(coord: BrickCoord) -> [BrickCoord; 27] {
    std::array::from_fn(|index| {
        let index = index as i32;
        let step = IVec3::new(index % 3, index / 3 % 3, index / 9) - IVec3::ONE;
        BrickCoord(coord.0 + step)
    })
}

/// What goes of the brick at `coord` with what is `loose`: its own loose
/// voxels, and of the band round any of them what no solid of `stays` is in
/// reach of.
pub(crate) fn with_band<'a>(
    coord: BrickCoord,
    loose: &FxHashMap<BrickCoord, Lines>,
    stays: impl Fn(BrickCoord) -> Option<&'a Lines>,
) -> Lines {
    let bricks = around(coord);
    let mut lines = near(&bricks.map(|coord| loose.get(&coord)));
    let stays = near(&bricks.map(stays));
    let own = loose.get(&coord);
    for (index, line) in lines.iter_mut().enumerate() {
        *line = *line & !stays[index] | own.map_or(0, |own| own[index]);
    }
    lines
}

/// Take what the open stroke has set down, and is not joined to the body as it
/// was before, off `volume`: every voxel of it, and of the band round it that
/// no solid that stays is in reach of, holds what it held before the stroke.
pub(super) fn take_off(volume: &mut Volume) {
    let (parts, slot_of) = parts_of(volume);
    let loose: FxHashMap<BrickCoord, Lines> = (parts.iter())
        .map(|part| (part.coord, part.loose()))
        .filter(|(_, lines)| lines.iter().any(|line| *line != 0))
        .collect();
    if loose.is_empty() {
        return;
    }
    let reached: Vec<&Part> = (parts.par_iter())
        .filter(|part| around(part.coord).iter().any(|coord| loose.contains_key(coord)))
        .collect();
    // What the body has in the bricks round those that the stroke did not write.
    let mut unwritten: Vec<BrickCoord> = (reached.iter())
        .flat_map(|part| around(part.coord))
        .filter(|coord| !slot_of.contains_key(coord) && volume.brick(*coord).is_some())
        .collect();
    unwritten.sort_unstable_by_key(|coord| coord.0.to_array());
    unwritten.dedup();
    let unwritten: FxHashMap<BrickCoord, Lines> =
        unwritten.into_par_iter().map(|coord| (coord, solid(volume.brick(coord)))).collect();
    let put_back: FxHashMap<BrickCoord, Lines> = (reached.par_iter())
        .map(|part| {
            let stays = |coord| match slot_of.get(&coord) {
                Some(slot) => Some(&parts[*slot].joined),
                None => unwritten.get(&coord),
            };
            (part.coord, with_band(part.coord, &loose, stays))
        })
        .filter(|(_, lines)| lines.iter().any(|line| *line != 0))
        .collect();
    let (low, high) = (put_back.keys()).fold((IVec3::MAX, IVec3::MIN), |(low, high), coord| {
        (low.min(coord.origin()), high.max(coord.max_voxel()))
    });
    volume.edit_voxels_since(
        low,
        high,
        false,
        |preview: &BrickPreview| match put_back.contains_key(&preview.coord) {
            true => BrickVerdict::Whole,
            false => BrickVerdict::Skip,
        },
        |coord, _: Held<'_>, leave: &mut [u32; DIM * DIM]| {
            for (leave, back) in leave.iter_mut().zip(put_back[&coord].iter()) {
                *leave |= !back;
            }
        },
        PutBack(&put_back),
    );
}

/// The edit that gives the voxels marked what they held before the stroke.
struct PutBack<'a>(&'a FxHashMap<BrickCoord, Lines>);

impl VoxelEdit for PutBack<'_> {
    const SINCE: bool = true;

    fn voxel(&self, _voxel: IVec3, _position: Vec3, value: f32, _free: f32) -> f32 {
        debug_assert!(false, "what is put back is asked by what a voxel held before the stroke");
        value
    }

    fn since(
        &self,
        first: IVec3,
        values: &mut [f32],
        before: Option<Held<'_>>,
        local: IVec3,
        _voxel_size: f32,
        _free: f32,
    ) -> bool {
        let Some(before) = before else {
            return false;
        };
        let lines = &self.0[&BrickCoord::containing(first)];
        let line = lines[local.y as usize + local.z as usize * DIM] >> local.x;
        let mut changed = false;
        for (step, value) in values.iter_mut().enumerate().filter(|(step, _)| line >> step & 1 == 1)
        {
            let was = before.at(local + IVec3::X * step as i32);
            changed |= was != *value;
            *value = was;
        }
        changed
    }
}
