// SPDX-License-Identifier: AGPL-3.0-only

//! Which cells of the drawn surface a stamp gets to over the surface, found a
//! row of 32 cells at a time (issue 839).
//!
//! From a cell the way goes on across a face with corners on both sides. Which
//! faces those are is worked out for a whole row of a brick from the signs of
//! four rows of voxels, so what is left to ask of a cell by itself is whether
//! the brush gets to it.

use std::sync::Arc;

use glam::{IVec3, Vec3};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use super::{BEYOND, Grid, Within};
use crate::brick::{BRICK_DIM, Brick, BrickCoord, OUTSIDE, brick_index};
use crate::paint::field::bricks_between;
use crate::paint::mirror::VoxelFlip;
use crate::surface;
use crate::volume::{Bits, NO_BITS, Volume, solid_in_line};

/// Some of the cells of a box, a bit each, by the bricks the box is over: as
/// the room has them, and asked for in the asked places.
pub(super) struct Cells {
    over: Over,
    bricks: Vec<Bits>,
    /// Those the surface is drawn through, reached or not: `None` of a brick
    /// with none.
    drawn: Vec<Option<Arc<Drawn>>>,
}

/// From how many bricks they are read across the cores: a stamp of 12 voxels is
/// over a dozen, and to share those out cost it more than to read them.
const ACROSS_FROM: usize = 27;

/// `of` each brick, in their order.
fn of_each<T: Sync, R: Send>(bricks: &[T], of: impl Fn(&T) -> R + Sync + Send) -> Vec<R> {
    if bricks.len() < ACROSS_FROM {
        bricks.iter().map(of).collect()
    } else {
        bricks.par_iter().map(of).collect()
    }
}

/// The bricks of a box, and how a cell is asked for of them.
struct Over {
    /// What a mirror's twin is asked through.
    flip: Option<VoxelFlip>,
    grid: Grid,
    coords: Vec<BrickCoord>,
}

impl Over {
    fn asked(&self, voxel: IVec3) -> IVec3 {
        self.flip.map_or(voxel, |flip| flip.source(voxel))
    }

    #[inline]
    fn beside(&self, brick: usize, step: IVec3) -> Option<usize> {
        self.grid.place(BrickCoord(self.coords[brick].0 + step))
    }

    /// Of the cells of a brick the surface is `drawn` through, those whose middles
    /// are `within` the brush and what is beyond it.
    fn those(&self, brick: usize, drawn: &Drawn, within: &impl Within, voxel: f32) -> Box<Bits> {
        // A block of cells at once, where the brush says it of them all.
        const BLOCK: usize = 8;
        let round = (BLOCK - 1) as f32 * 0.5 * 3.0_f32.sqrt() * voxel;
        let origin = self.coords[brick].origin();
        let mut those = Box::new(NO_BITS);
        for block in 0..(BRICK_DIM / BLOCK).pow(3) {
            const BLOCKS: usize = BRICK_DIM / BLOCK;
            let first =
                [block, block / BLOCKS, block / (BLOCKS * BLOCKS)].map(|at| at % BLOCKS * BLOCK);
            let rows = (first[2]..first[2] + BLOCK)
                .flat_map(|z| (first[1]..first[1] + BLOCK).map(move |y| y + z * BRICK_DIM));
            let along = 0xff << first[0];
            if rows.clone().all(|row| drawn.cells[row] & along == 0) {
                continue;
            }
            // The corner its cells lie about.
            let middle = origin
                + IVec3::from_array(first.map(|at| at as i32))
                + IVec3::splat(BLOCK as i32 / 2);
            let all = within.within_all(self.asked(middle).as_vec3() * voxel, round, BEYOND);
            for row in rows {
                let cells = drawn.cells[row] & along;
                those[row] |= match all {
                    Some(true) => cells,
                    Some(false) => 0,
                    None => self.some(brick, row, cells, within, voxel),
                };
            }
        }
        those
    }

    /// Of some `cells` of a row of a brick, those within, each by itself.
    fn some(&self, brick: usize, row: usize, cells: u32, within: &impl Within, voxel: f32) -> u32 {
        let line = self.coords[brick].origin()
            + IVec3::new(0, (row % BRICK_DIM) as i32, (row / BRICK_DIM) as i32);
        let (mut left, mut those) = (cells, 0);
        while left != 0 {
            let bit = left & left.wrapping_neg();
            left ^= bit;
            let cell = line + IVec3::X * bit.trailing_zeros() as i32;
            let asked = self
                .flip
                .map_or(cell, |flip| flip.source(cell).min(flip.source(cell + IVec3::ONE)));
            if within.within((asked.as_vec3() + Vec3::splat(0.5)) * voxel, BEYOND) {
                those |= bit;
            }
        }
        those
    }

    /// The brick a cell asked for is in, the row of it and the bit of that.
    #[inline]
    fn place(&self, cell: IVec3) -> Option<(usize, usize, u32)> {
        let cell =
            self.flip.map_or(cell, |flip| flip.image(cell).min(flip.image(cell + IVec3::ONE)));
        let coord = BrickCoord::containing(cell);
        let local = cell - coord.origin();
        let brick = self.grid.place(coord)?;
        Some((brick, local.y as usize + local.z as usize * BRICK_DIM, 1 << local.x))
    }
}

/// What the shape says of the cells of a brick, a row at a time.
#[derive(Debug)]
pub(super) struct Drawn {
    /// Those the surface is drawn through: with corners on both sides.
    cells: Bits,
    /// Those it goes on from across a face to the next along x, y and z.
    across: [Bits; 3],
}

/// The same of the bricks about the last stamp, each with whether that or a twin of
/// it had a use for it.
#[derive(Debug, Default)]
pub(super) struct Shape {
    bricks: FxHashMap<BrickCoord, (bool, Option<Arc<Drawn>>)>,
}

impl Shape {
    /// Of the bricks at `coords`, in their order, as if there were nothing past
    /// the box `cut`. What is kept is of the whole shape: a brick that the box
    /// cuts is read for this stamp alone, and no further than the box.
    fn of(
        &mut self,
        volume: &Volume,
        coords: &[BrickCoord],
        cut: (IVec3, IVec3),
    ) -> Vec<Option<Arc<Drawn>>> {
        let whole = |coord: BrickCoord| {
            let (first, last) = (coord.origin(), coord.max_voxel() + IVec3::ONE);
            first.cmpge(cut.0).all() && last.cmple(cut.1).all()
        };
        let read = |coord: &BrickCoord| {
            let whole = whole(*coord);
            match self.bricks.get(coord) {
                Some((_, kept)) if whole => (kept.clone(), whole),
                _ => {
                    let cut = (!whole).then_some(cut);
                    (drawn_in(volume, *coord, cut).map(Arc::new), whole)
                }
            }
        };
        let read = of_each(coords, read);
        let whole = coords.iter().zip(&read).filter(|(_, (_, whole))| *whole);
        self.bricks.extend(whole.map(|(coord, (drawn, _))| (*coord, (true, drawn.clone()))));
        read.into_iter().map(|(drawn, _)| drawn).collect()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub(super) fn held(&self) -> usize {
        self.bricks.len()
    }

    /// Before a stamp and its twins: what the last did not ask is let go.
    pub(super) fn start(&mut self) {
        self.bricks.retain(|_, (asked, _)| std::mem::take(asked));
    }
}

/// Cells just come to, of one row of a brick.
struct Run {
    brick: usize,
    row: usize,
    cells: u32,
}

/// The last cell of a row.
const LAST: u32 = 1 << (BRICK_DIM - 1);

impl Cells {
    /// Those got to from `seeds` over cells whose middles are `within` the brush
    /// and what is beyond it, in the asked places. By what the field says in `cut`,
    /// the box of the room's voxels it is read in, and as if there were nothing
    /// past it: a brush that leans gets to a little past its corners, and how far
    /// must not turn on where the bricks lie, which is not alike on the two sides
    /// of a mirror.
    pub(super) fn got_to(
        volume: &Volume,
        flip: Option<VoxelFlip>,
        cut: (IVec3, IVec3),
        seeds: impl Iterator<Item = IVec3>,
        within: &impl Within,
        shape: &mut Shape,
    ) -> Self {
        // A cell is by its lowest corner, so the first are a step out of the box.
        let grid = Grid::over(
            BrickCoord::containing(cut.0 - IVec3::ONE).0,
            BrickCoord::containing(cut.1).0,
        );
        let over = Over { flip, grid, coords: grid.coords().collect() };
        let mut bricks = vec![NO_BITS; over.coords.len()];
        let voxel = volume.voxel_size();
        let drawn = shape.of(volume, &over.coords, cut);
        // Asked of every cell first, across the cores: what is left is to follow
        // them.
        let bricks_of: Vec<_> = drawn.iter().enumerate().collect();
        let open = of_each(&bricks_of, |(brick, drawn)| {
            Some(over.those(*brick, drawn.as_ref()?, within, voxel))
        });
        let faces = |brick: usize, axis: usize, row: usize| {
            drawn[brick].as_ref().map_or(0, |drawn| drawn.across[axis][row])
        };
        let mut next = Vec::new();
        for seed in seeds {
            if let Some((brick, row, bit)) = over.place(seed) {
                bricks[brick][row] |= bit;
                next.push(Run { brick, row, cells: bit });
            }
        }
        while let Some(Run { brick, row, cells: run }) = next.pop() {
            let mut add = |brick: usize, row: usize, some: u32| {
                let open = open[brick].as_ref().map_or(0, |open| open[row]);
                let new = some & open & !bricks[brick][row];
                if new != 0 {
                    bricks[brick][row] |= new;
                    next.push(Run { brick, row, cells: new });
                }
            };
            // Across a cell's own faces on, and across those of the cell before
            // it back.
            let own = faces(brick, 0, row);
            add(brick, row, (run & own) << 1 | run >> 1 & own);
            if run & own & LAST != 0
                && let Some(beside) = over.beside(brick, IVec3::X)
            {
                add(beside, row, 1);
            }
            if run & 1 != 0
                && let Some(beside) = over.beside(brick, IVec3::NEG_X)
            {
                add(beside, row, faces(beside, 0, row) & LAST);
            }
            // Along y the rows of a plane follow one another, and along z the
            // planes.
            for (axis, step, place) in [(1, 1, row % BRICK_DIM), (2, BRICK_DIM, row / BRICK_DIM)] {
                let whole = step * (BRICK_DIM - 1);
                let on = run & faces(brick, axis, row);
                if place + 1 < BRICK_DIM {
                    add(brick, row + step, on);
                } else if on != 0
                    && let Some(beside) = over.beside(brick, IVec3::AXES[axis])
                {
                    add(beside, row - whole, on);
                }
                if place > 0 {
                    add(brick, row - step, run & faces(brick, axis, row - step));
                } else if let Some(beside) = over.beside(brick, -IVec3::AXES[axis]) {
                    add(beside, row + whole, run & faces(beside, axis, row + whole));
                }
            }
        }
        Self { over, bricks, drawn }
    }

    /// Whether every cell the surface is drawn through within `round` voxels of a
    /// box of the room's is one of these.
    pub(super) fn all_round(&self, lo: IVec3, hi: IVec3, round: i32) -> bool {
        let (lo, hi) = (lo - IVec3::splat(round), hi + IVec3::splat(round));
        bricks_between(BrickCoord::containing(lo).0, BrickCoord::containing(hi).0).all(|coord| {
            let Some(brick) = self.over.grid.place(coord) else {
                return false;
            };
            let Some(drawn) = &self.drawn[brick] else {
                return true;
            };
            let origin = coord.origin();
            let (lo, hi) = (lo.max(origin) - origin, hi.min(coord.max_voxel()) - origin);
            let along = u32::MAX << lo.x & u32::MAX >> (BRICK_DIM as i32 - 1 - hi.x);
            (lo.z..=hi.z).all(|z| {
                (lo.y..=hi.y).all(|y| {
                    let row = y as usize + z as usize * BRICK_DIM;
                    drawn.cells[row] & along & !self.bricks[brick][row] == 0
                })
            })
        })
    }

    #[inline]
    pub(super) fn has(&self, cell: IVec3) -> bool {
        self.over.place(cell).is_some_and(|(brick, row, bit)| self.bricks[brick][row] & bit != 0)
    }
}

/// What the shape says of the cells of a brick, or `None` where the surface is
/// drawn through none: as if there were nothing past the box `cut`, if any.
fn drawn_in(volume: &Volume, coord: BrickCoord, cut: Option<(IVec3, IVec3)>) -> Option<Drawn> {
    // The brick and those a step on from it, where the corners of its last
    // cells are.
    let round: [Option<&Brick>; 8] = std::array::from_fn(|at| {
        let at = at as i32;
        volume.brick(BrickCoord(coord.0 + IVec3::new(at & 1, at >> 1 & 1, at >> 2)))
    });
    let one = |brick: &Option<&Brick>| match brick {
        None => Some(false),
        Some(Brick::Uniform(value)) => Some(surface::inside(*value)),
        Some(Brick::Dense(_)) => None,
    };
    let side = one(&round[0]);
    if cut.is_none_or(|_| side == Some(false))
        && side.is_some()
        && round.iter().all(|brick| one(brick) == side)
    {
        return None;
    }
    // The box from the first voxel of the brick, and which of a row are in it.
    let dim = BRICK_DIM as i32;
    let cut = cut.map(|(lo, hi)| (lo - coord.origin(), hi - coord.origin()));
    let wide = cut.map_or(u64::MAX, |(lo, hi)| {
        (0..=dim).filter(|x| (lo.x..=hi.x).contains(x)).fold(0, |bits, x| bits | 1 << x)
    });
    // The voxels of a row that are inside, and the first of the next brick.
    let solid = |y: usize, z: usize| {
        let of = (y / BRICK_DIM) * 2 + (z / BRICK_DIM) * 4;
        let row = brick_index(0, y % BRICK_DIM, z % BRICK_DIM);
        let own = match round[of] {
            None => 0,
            Some(Brick::Uniform(value)) => u32::from(surface::inside(*value)).wrapping_neg(),
            Some(Brick::Dense(values)) => {
                solid_in_line(values[row..].first_chunk().expect("a row of the brick"))
            }
        };
        let next = round[of + 1].map_or(OUTSIDE, |brick| match brick {
            Brick::Uniform(value) => *value,
            Brick::Dense(values) => values[row],
        });
        let there = cut.is_none_or(|(lo, hi)| {
            (lo.y..=hi.y).contains(&(y as i32)) && (lo.z..=hi.z).contains(&(z as i32))
        });
        let held = u64::from(own) | u64::from(surface::inside(next)) << BRICK_DIM;
        if there { held & wide } else { 0 }
    };
    let (mut cells, mut across) = (NO_BITS, [NO_BITS; 3]);
    let mut rows = [[0_u64; BRICK_DIM + 1]; 2];
    let plane = |z: usize| std::array::from_fn(|y| solid(y, z));
    // A cell a step before the box has corners in it.
    let of = |axis: usize| match cut {
        None => 0..BRICK_DIM,
        Some((lo, hi)) => {
            (lo[axis] - 1).clamp(0, dim) as usize..(hi[axis] + 1).clamp(0, dim) as usize
        }
    };
    let (ys, zs) = (of(1), of(2));
    rows[1] = plane(zs.start);
    for z in zs {
        rows = [rows[1], plane(z + 1)];
        for y in ys.clone() {
            let [own, up, on, both] = [rows[0][y], rows[0][y + 1], rows[1][y], rows[1][y + 1]];
            let mixed = |any: u64, all: u64| (any & !all) as u32;
            let row = y + z * BRICK_DIM;
            let along = |of: u64| (of | of >> 1, of & of >> 1);
            let [own2, up2, on2, both2] = [own, up, on, both].map(along);
            cells[row] = mixed(own2.0 | up2.0 | on2.0 | both2.0, own2.1 & up2.1 & on2.1 & both2.1);
            across[0][row] = mixed((own | up | on | both) >> 1, (own & up & on & both) >> 1);
            across[1][row] = mixed(up2.0 | both2.0, up2.1 & both2.1);
            across[2][row] = mixed(on2.0 | both2.0, on2.1 & both2.1);
        }
    }
    (cells != NO_BITS).then_some(Drawn { cells, across })
}
