// SPDX-License-Identifier: AGPL-3.0-only

//! What a stamp does to the body a block of voxels at a time, and so which
//! voxels need not be asked (issue 281).
//!
//! A map displaces a surface, and all it changes is near two surfaces, the
//! one it moves and the one it is moved to, and what is between them. The box
//! that holds a stamp is the map's square by its height, and by how far the
//! surface under the square falls away besides, so at 280 voxels across it
//! is 2,700 bricks, 90 of which come out changed. Every voxel of the 640
//! nearest used to be asked, and that was eight parts in ten of what a move
//! of a drag cost (measured, `docs/PERFORMANCE.md`).
//!
//! So a level of the shape keeps the least and the most of its field a block
//! of [`CELLS`] a side at a time ([`Coarse`]), and a stamp asks that of a
//! brick, then of the parts of it, down to the blocks an edit can pass over
//! whole ([`Reached`]): where [`Draped::displaced`] has nothing to say, and
//! where all it has to say is that a voxel is deep in what is raised, or in
//! the air of what is dug out.
//!
//! **It is a proof and not a guess**, and what is set down is the same to the
//! bit as with every voxel asked. For a cube of voxels it takes the least and
//! the most of everything `displaced` works out on the way (where in the
//! square, the surface's height there, the height over it, the shape's
//! field), and answers only where every value between comes to the same.
//! Where it cannot tell, the voxels are asked.

use glam::{IVec3, Vec3};
use rayon::prelude::*;

use super::super::{BLOCK, BLOCK_SHIFT, BLOCKS};
use super::{Draped, HEIGHT_CELLS, Heights, LEANS, MARGIN, NOTHING, leans_out};
use crate::brick::{BRICK_DIM, BrickCoord, INSIDE, OUTSIDE};
use crate::region::FieldRegion;

/// How many cells of a level a block of its [`Coarse`] is a side.
const CELLS: i32 = 4;

/// How near an end of the band counts as that end, in voxels: half of what
/// [`Draped::displaced`] allows, the other half being for the rounding of a
/// blend of eight of them.
const AT_THE_END: f32 = 5.0e-4;

/// What a stamp does to every voxel of a cube, whatever the body holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Does {
    /// Nothing.
    Nothing,
    /// Makes it solid, by as much as the mask lets through.
    Solid,
    /// Makes it air, by as much as the mask lets through.
    Air,
    /// Not known without asking each.
    Ask,
}

/// The least and the most of a field over some cells: the wrong way round
/// over none.
#[derive(Debug, Clone, Copy)]
struct Between {
    least: f32,
    most: f32,
}

impl Between {
    const NONE: Self = Self { least: f32::INFINITY, most: f32::NEG_INFINITY };

    fn and(self, value: Self) -> Self {
        Self { least: self.least.min(value.least), most: self.most.max(value.most) }
    }
}

/// The field of a level's shape over one block of its cells: over those of
/// them that are far over the plate, near it, and far under it, which
/// [`Draped::displaced`] does not treat alike.
#[derive(Debug, Clone, Copy)]
struct Block {
    over: Between,
    near: Between,
    under: Between,
    /// The most the field near the plate is from the plate's own, a point's
    /// height over the plate.
    change: f32,
    /// The most [`leans_out`] comes to anywhere in it.
    leans: f32,
}

/// A level of a map's shape, a block of cells at a time.
#[derive(Debug)]
pub(super) struct Coarse {
    /// The lowest block, and how many there are each way.
    low: IVec3,
    size: IVec3,
    blocks: Vec<Block>,
}

impl Coarse {
    /// Of a level's `field`, whose square is `half` voxels from its middle
    /// to its edge, and whose voxels from `lo` to `hi` are all that a
    /// stamp reads. A block at the edge that goes past them has no cell
    /// there that is read, and takes the edge's voxels again for those.
    pub(super) fn of(field: &FieldRegion, lo: IVec3, hi: IVec3, half: f32) -> Self {
        let (first, size) = Self::over(lo, hi);
        let blocks = (0..size.element_product())
            .into_par_iter()
            .map(|index| Block::of(field, (first + place(index, size)) * CELLS, half))
            .collect();
        Self { low: first, size, blocks }
    }

    /// The lowest block of a level whose voxels from `lo` to `hi` are read,
    /// and how many there are each way.
    fn over(lo: IVec3, hi: IVec3) -> (IVec3, IVec3) {
        let first = lo.div_euclid(IVec3::splat(CELLS));
        (first, hi.div_euclid(IVec3::splat(CELLS)) - first + IVec3::ONE)
    }

    /// What one over the voxels from `lo` to `hi` comes to, in bytes.
    pub(super) fn bytes(lo: IVec3, hi: IVec3) -> usize {
        let count: usize =
            Self::over(lo, hi).1.to_array().iter().map(|side| *side as usize).product();
        count * size_of::<Block>()
    }

    /// What this one holds, in bytes.
    #[cfg(test)]
    pub(super) fn held(&self) -> usize {
        size_of_val(self.blocks.as_slice())
    }

    /// Whether every block that holds a cell from `from` to `to` passes
    /// `holds`, which is given the heights over the plate of the part of the
    /// block that is between them. A block outside the level is not known
    /// and does not.
    fn all(&self, from: Vec3, to: Vec3, holds: impl Fn(&Block, f32, f32) -> bool) -> bool {
        let cells = IVec3::splat(CELLS);
        let first = from.floor().as_ivec3().div_euclid(cells) - self.low;
        let last = to.floor().as_ivec3().div_euclid(cells) - self.low;
        if first.cmplt(IVec3::ZERO).any() || last.cmpge(self.size).any() {
            return false;
        }
        (first.z..=last.z).all(|z| {
            let floor = ((z + self.low.z) * CELLS) as f32;
            let (under, over) = (from.z.max(floor), to.z.min(floor + CELLS as f32));
            (first.y..=last.y).all(|y| {
                let row = (y + z * self.size.y) * self.size.x;
                self.blocks[(row + first.x) as usize..=(row + last.x) as usize]
                    .iter()
                    .all(|block| holds(block, under, over))
            })
        })
    }
}

impl Block {
    /// The block whose lowest cell's low corner is `corner`.
    fn of(field: &FieldRegion, corner: IVec3, half: f32) -> Self {
        let band = OUTSIDE as i32;
        let none = Between::NONE;
        let mut block = Self { over: none, near: none, under: none, change: 0.0, leans: 0.0 };
        for z in 0..=CELLS {
            let height = corner.z + z;
            let mut layer = none;
            let mut change = 0.0_f32;
            for y in 0..=CELLS {
                for x in 0..=CELLS {
                    let voxel = IVec3::new(corner.x + x, corner.y + y, height);
                    let held = field.get(voxel);
                    layer = layer.and(Between { least: held, most: held });
                    change = change.max((held - height as f32).abs());
                    // Between voxels it is no more than at the most of
                    // them: what is taken from is the greatest of heights
                    // and distances that are each a straight line from
                    // voxel to voxel, held to the band at whole voxels.
                    block.leans = block.leans.max(leans_out(held, voxel.as_vec3(), half));
                }
            }
            // A layer of voxels is the top of the cells under it and the
            // floor of those over it, as many of them as are in the block.
            for cell in (height - 1).max(corner.z)..=height.min(corner.z + CELLS - 1) {
                if cell >= band {
                    block.over = block.over.and(layer);
                } else if cell < -band {
                    block.under = block.under.and(layer);
                } else {
                    block.near = block.near.and(layer);
                    block.change = block.change.max(change);
                }
            }
        }
        block
    }

    /// Over the whole of it.
    fn all(&self) -> Between {
        self.over.and(self.near).and(self.under)
    }
}

/// The voxels of the model a voxel of the level may be under a cube: the
/// most, on a flat, and the least, down the steepest slope there.
#[derive(Clone, Copy)]
struct Model {
    least: f32,
    most: f32,
}

impl Model {
    /// Whether a level's field that is at least `least` is the air's end of
    /// the model's band, or past it.
    fn air(self, least: f32) -> bool {
        least >= OUTSIDE - AT_THE_END || least * self.least >= OUTSIDE * (1.0 + 1.0e-5)
    }

    /// Whether one that is at most `most` is the solid's end, or past it.
    fn solid(self, most: f32) -> bool {
        most <= INSIDE + AT_THE_END || most * self.least <= INSIDE * (1.0 + 1.0e-5)
    }

    /// Whether the shape does nothing in the part of `block` from `under` to
    /// `over` the plate, over the square. Near the plate the shape is the
    /// plate. Far over it, the shape is air, and far under it solid.
    fn quiet(self, block: &Block, under: f32, over: f32) -> bool {
        (under >= OUTSIDE || over < INSIDE || (block.change + 1.0e-5) * self.most < NOTHING)
            && (over < OUTSIDE || self.air(block.over.least))
            && (under > INSIDE || self.solid(block.under.most))
    }
}

impl Heights {
    /// The least and the most of [`Heights::at`] over a box of the square,
    /// from `(low.x, low.y)` to `(high.x, high.y)`, and the steepest.
    ///
    /// In a cell of the grid the height is bilinear, and the least and the
    /// most of that over a box are at the box's corners; and its slope each
    /// way is between those of the cell's two sides that way.
    fn between(&self, low: Vec3, high: Vec3) -> (f32, f32, f32) {
        let cell = 2.0 * self.reach / HEIGHT_CELLS as f32;
        let side = HEIGHT_CELLS + 1;
        let cells = |low: f32, high: f32| {
            let grid = |at: f32| ((at + self.reach) / cell).clamp(0.0, HEIGHT_CELLS as f32);
            let (low, high) = (grid(low), grid(high));
            // The cells either end may be read as in, were it rounded the
            // other way.
            let first = ((low - 1.0e-4).max(0.0) as usize).min(HEIGHT_CELLS - 1);
            let last = ((high + 1.0e-4) as usize).min(HEIGHT_CELLS - 1);
            (first..=last).map(move |cell| {
                let within = |at: f32| (at - cell as f32).clamp(0.0, 1.0);
                (cell, within(low), within(high))
            })
        };
        let (mut least, mut most, mut slope) = (f32::INFINITY, f32::NEG_INFINITY, 0.0_f32);
        for (y, bottom, top) in cells(low.y, high.y) {
            for (x, left, right) in cells(low.x, high.x) {
                let value = |x: usize, y: usize| self.values[x + y * side];
                let (a, b, c, d) =
                    (value(x, y), value(x + 1, y), value(x, y + 1), value(x + 1, y + 1));
                for ty in [bottom, top] {
                    for tx in [left, right] {
                        let height = (a + (b - a) * tx) * (1.0 - ty) + (c + (d - c) * tx) * ty;
                        (least, most) = (least.min(height), most.max(height));
                    }
                }
                let across = (b - a).abs().max((d - c).abs());
                let up = (c - a).abs().max((d - b).abs());
                slope = slope.max(across * across + up * up);
            }
        }
        (least, most, (1.0 + slope / (cell * cell)).sqrt() * (1.0 + 1.0e-5))
    }
}

impl Draped<'_> {
    /// What [`Draped::displaced`] comes to at every voxel of the cube `side`
    /// voxels a side whose lowest is `first`, whatever the body holds there.
    fn does(&self, first: IVec3, side: i32) -> Does {
        let reach = Vec3::splat((side - 1) as f32 * 0.5);
        let middle = (first.as_vec3() + reach) * self.voxel_size;
        let reach = reach * self.voxel_size / self.half;
        // As far as the cube goes each way along the stamp's own axes, and
        // what the arithmetic may be out by: a position is worked out to
        // some parts in ten million of how far it is from the origin.
        let along = |axis: Vec3| axis.abs().dot(reach);
        let rounding = 1.0e-5
            + (middle.abs().max_element() + self.centre.abs().max_element()) / self.half * 1.0e-6;
        let ways =
            Vec3::new(along(self.frame.x_axis), along(self.frame.y_axis), along(self.frame.z_axis))
                + Vec3::splat(rounding);
        let local = self.local(middle);
        let wide = self.wide();
        let square = Vec3::new(wide, wide, f32::INFINITY);
        let (from, to) = (local - ways, local + ways);
        // Whether every voxel of it is one the stamp displaces: as far out
        // as it does, which turned inside out is over the square, and of a
        // height it reads.
        let within = |far: f32| from.x >= -far && from.y >= -far && to.x <= far && to.y <= far;
        let over_square = within(1.0);
        let mut whole = over_square || (!self.turned && within(wide));
        let (from, to) = (from.max(-square), to.min(square));
        if from.x > to.x || from.y > to.y {
            return Does::Nothing;
        }
        // The heights over the surface the cube is between, as far as the
        // stamp reads.
        let (least, most, steep) = self.heights.between(from, to);
        let (low, high) = self.span();
        let (under, over) = (from.z - most - rounding, to.z - least + rounding);
        whole &= under >= low - MARGIN && over <= high + MARGIN;
        let (under, over) = (under.max(low - MARGIN), over.min(high + MARGIN));
        if under > over {
            return Does::Nothing;
        }
        // The same in the level, which a stamp turned inside out reads
        // upside down.
        let (under, over) = if self.turned { (-over, -under) } else { (under, over) };
        let voxels = self.level.across as f32 * 0.5;
        let level = &self.level.coarse;
        let flat = self.scale() / self.voxel_size;
        let model = Model { least: flat / steep * (1.0 - 1.0e-5), most: flat };

        // Raised, far over the plate and deep in the shape, past the
        // square's edge as well as over it. (A stamp turned inside out has
        // this and what is dug, below, each for the other.)
        let (from, to) = (from.with_z(under) * voxels, to.with_z(over) * voxels);
        let raised = whole
            && under * voxels >= OUTSIDE
            && level.all(from, to, |block, _, _| model.solid(block.over.most));
        if raised {
            return if self.turned { Does::Air } else { Does::Solid };
        }
        // Past the square's edge, where a stamp turned inside out does
        // nothing at all, and one that is not adds only what leans out.
        if from.x < -voxels || from.y < -voxels || to.x > voxels || to.y > voxels {
            let clear = |block: &Block, _: f32, _: f32| {
                block.leans <= LEANS * 0.5 || model.air(block.all().least)
            };
            if !self.turned && !level.all(from, to, clear) {
                return Does::Ask;
            }
        }
        // And over the square.
        let edge = Vec3::new(voxels, voxels, f32::INFINITY);
        let (from, to) = (from.max(-edge), to.min(edge));
        if from.x > to.x || from.y > to.y {
            return Does::Nothing;
        }
        if level.all(from, to, |block, under, over| model.quiet(block, under, over)) {
            return Does::Nothing;
        }
        // Dug, far under the plate and well out of the shape: over the
        // square alone. (A cube across the edge is never found to be: the
        // plate's side is `PLATE_PAST` cells out, and its band is in the
        // block there.)
        if whole
            && over_square
            && over * voxels < INSIDE
            && level.all(from, to, |block, _, _| model.air(block.under.least))
        {
            return if self.turned { Does::Solid } else { Does::Air };
        }
        Does::Ask
    }
}

/// What a stamp does to each block of a brick: a bit for each, [`BLOCKS`]
/// rows of a byte in each `u64`, a layer of blocks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Blocks {
    /// It does something, or may.
    reached: [u64; BLOCKS],
    /// Of those, all it does is make them solid.
    solid: [u64; BLOCKS],
    /// Of those, all it does is make them air.
    air: [u64; BLOCKS],
}

impl Blocks {
    /// The end of the band the voxel at `local` in the brick is taken to,
    /// where that is known, and of how many voxels from there on along X
    /// the answer is the same.
    #[inline]
    pub(super) fn end(&self, local: IVec3) -> (Option<f32>, usize) {
        let block = local.as_uvec3() >> BLOCK_SHIFT as u32;
        let bit = 1 << (block.x as usize + block.y as usize * BLOCKS);
        let layer = block.z as usize;
        let end = if self.solid[layer] & bit != 0 {
            Some(INSIDE)
        } else if self.air[layer] & bit != 0 {
            Some(OUTSIDE)
        } else {
            None
        };
        (end, BLOCK - local.x as usize % BLOCK)
    }

    /// Set the cube `side` blocks a side at `at`.
    fn set(&mut self, does: Does, at: IVec3, side: usize) {
        let row = ((1u64 << side) - 1) << at.x;
        let cube =
            (at.y as usize..at.y as usize + side).fold(0, |layer, y| layer | (row << (y * BLOCKS)));
        for layer in at.z as usize..at.z as usize + side {
            self.reached[layer] |= cube;
            match does {
                Does::Solid => self.solid[layer] |= cube,
                Does::Air => self.air[layer] |= cube,
                Does::Nothing | Does::Ask => {}
            }
        }
    }

    /// Set what `stamp` does in the cube `side` blocks a side at `at` in the
    /// brick whose lowest voxel is `origin`: nothing where that is all it
    /// does, one answer where it is one, and otherwise by the cube's eight
    /// halves, down to a block.
    fn find(&mut self, stamp: &Draped<'_>, origin: IVec3, at: IVec3, side: usize) {
        let does = stamp.does(origin + at * BLOCK as i32, (side * BLOCK) as i32);
        match does {
            Does::Nothing => {}
            Does::Ask if side > 1 => {
                let half = side / 2;
                for corner in 0..8 {
                    let step = IVec3::new(corner & 1, corner >> 1 & 1, corner >> 2);
                    self.find(stamp, origin, at + step * half as i32, half);
                }
            }
            Does::Solid | Does::Air | Does::Ask => self.set(does, at, side),
        }
    }
}

/// What a stamp does to each block of its box.
pub(super) struct Reached {
    /// The lowest brick, and how many there are each way.
    low: IVec3,
    size: IVec3,
    bricks: Vec<Blocks>,
}

impl Reached {
    /// Of `stamp`, over the voxels from `lo` to `hi`.
    pub(super) fn by(stamp: &Draped<'_>, lo: IVec3, hi: IVec3) -> Self {
        let low = BrickCoord::containing(lo).0;
        let size = BrickCoord::containing(hi).0 - low + IVec3::ONE;
        let bricks = (0..size.element_product().max(0))
            .into_par_iter()
            .map(|index| {
                let mut blocks = Blocks::default();
                let origin = BrickCoord(low + place(index, size)).origin();
                blocks.find(stamp, origin, IVec3::ZERO, BLOCKS);
                blocks
            })
            .collect();
        Self { low, size, bricks }
    }

    /// How many blocks are to be asked voxel by voxel: for a test and a
    /// measurement.
    #[cfg(test)]
    pub(super) fn asked(&self) -> u32 {
        (self.bricks.iter())
            .flat_map(|blocks| {
                (0..BLOCKS).map(|z| blocks.reached[z] & !(blocks.solid[z] | blocks.air[z]))
            })
            .map(u64::count_ones)
            .sum()
    }

    /// Those of the brick at `coord`, which is one of the box's.
    #[inline]
    pub(super) fn brick(&self, coord: BrickCoord) -> &Blocks {
        let local = coord.0 - self.low;
        &self.bricks[(local.x + (local.y + local.z * self.size.y) * self.size.x) as usize]
    }

    /// Whether the stamp does nothing anywhere in the brick.
    pub(super) fn passes_over(&self, coord: BrickCoord) -> bool {
        self.brick(coord).reached == [0; BLOCKS]
    }

    /// Set a bit for each voxel of the brick the stamp leaves as it is, as
    /// [`Volume::edit_voxels_leaving`] has them.
    pub(super) fn leave(&self, coord: BrickCoord, lines: &mut [u32; BRICK_DIM * BRICK_DIM]) {
        let reached = &self.brick(coord).reached;
        for (z, layer) in lines.as_chunks_mut::<BRICK_DIM>().0.iter_mut().enumerate() {
            for (y, line) in layer.iter_mut().enumerate() {
                let row = (reached[z >> BLOCK_SHIFT] >> ((y >> BLOCK_SHIFT) * BLOCKS)) as u8;
                for block in 0..BLOCKS {
                    if row >> block & 1 == 0 {
                        *line |= ((1u32 << BLOCK) - 1) << (block * BLOCK);
                    }
                }
            }
        }
    }
}

/// Where the one at `index` is in a box of `size`, along X first.
fn place(index: i32, size: IVec3) -> IVec3 {
    IVec3::new(index % size.x, index / size.x % size.y, index / (size.x * size.y))
}

#[cfg(test)]
mod tests {
    use glam::Mat3;
    use proptest::prelude::*;

    use super::super::leaning_tests::{MIDDLE, bumps, flat, held_out, slab};
    use super::super::{BuiltInMap, Relief, VectorMap};
    use super::*;
    use crate::MaskOp;
    use crate::brush::{Brush, BrushDirection, Stamp};
    use crate::solid::Join;
    use crate::testing::{assert_same_bits, float_in, mask_dab};
    use crate::volume::{BrickVerdict, Settled, Volume};

    const CENTRE: Vec3 = Vec3::splat(48.0);
    const RADIUS: f32 = 30.0;

    /// A ball with a side of it cut away flat, so that a stamp near the
    /// edge has ground under one half of it and none under the other.
    fn body() -> Volume {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(CENTRE, RADIUS);
        let (lo, hi) = (IVec3::splat(10), IVec3::new(90, 90, 90));
        volume.edit_voxels(lo, hi, |_, position, value| {
            value.max((position.x - 60.0).clamp(INSIDE, OUTSIDE))
        });
        volume
    }

    /// A stamp set down with every voxel of its box asked, and what it held
    /// before the stroke read from a copy. Before issue 281 it was so but for
    /// bricks left out by an estimate at their middles, some of them wrongly.
    fn every_voxel(volume: &mut Volume, stamp: &Draped<'_>) {
        let (lo, hi) = stamp.reach(volume).expect("a frame");
        let mut region = FieldRegion::new();
        volume.snapshot_before(lo, hi, &mut region);
        let ask = |voxel: IVec3, position: Vec3, value: f32, free: f32| {
            if free <= 0.0 {
                return value;
            }
            match stamp.displaced(position, region.get(voxel), value) {
                Some(wanted) => value + (wanted.clamp(INSIDE, OUTSIDE) - value) * free,
                None => value,
            }
        };
        volume.edit_voxels_where(lo, hi, 0, true, Settled::NONE, |_| BrickVerdict::Whole, ask);
    }

    fn map() -> impl Strategy<Value = VectorMap> {
        let place = [float_in(-0.9..0.9), float_in(-0.9..0.9), float_in(0.2..1.0)];
        let way = [float_in(-0.6..0.6), float_in(-0.6..0.6), float_in(-0.7..0.9)];
        prop_oneof![
            proptest::sample::select(BuiltInMap::ALL.to_vec()).prop_map(|kind| kind.map()),
            prop::collection::vec((place, way), 1..4).prop_map(|drawn| bumps(&drawn)),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(10))]

        /// Whatever the map, however it is turned and wherever it is set
        /// down, off the edge of the model too, in a mirror and in a second
        /// one over the first, under a mask: what is set down by the blocks
        /// that are reached is what was with every voxel asked, to the bit,
        /// kept in the same bricks.
        ///
        /// About six and a half seconds of processor time: ten maps, each made
        /// a shape at two sizes, and every voxel of two stamps asked.
        #[test]
        fn a_stamp_is_what_it_was_with_every_voxel_asked(
            map in map(),
            way in [float_in(-1.0..1.0), float_in(-1.0..1.0), float_in(-1.0..1.0)],
            twist in float_in(0.0..6.3),
            half in float_in(9.0..36.0),
            turned in any::<bool>(),
            masked in prop::option::of([float_in(-1.0..1.0), float_in(-1.0..1.0)]),
        ) {
            let Ok(relief) = Relief::of(&map) else {
                return Ok(());
            };
            let out = Vec3::from_array(way).normalize_or(Vec3::Y);
            let across = Mat3::from_axis_angle(out, twist) * out.any_orthonormal_vector();
            let frame = Mat3::from_cols(across, out.cross(across), out);
            // The stamp, and the same in a mirror across the ball's middle,
            // which is a frame of the other hand.
            let mirror = Mat3::from_diagonal(Vec3::new(1.0, -1.0, 1.0));
            let placed = [(out, frame), (mirror * out, mirror * frame)];

            let ready = || {
                let mut volume = body();
                if let Some([y, z]) = masked {
                    let at = CENTRE + (out + Vec3::new(0.0, y, z) * 0.5) * RADIUS;
                    let dab = Stamp::new(at, out, BrushDirection::Add);
                    let brush = Brush { radius: 14.0, ..Brush::default() };
                    mask_dab(&mut volume, &brush, &dab, MaskOp::Raise);
                }
                volume
            };
            let (mut volume, mut plain) = (ready(), ready());
            volume.begin_stroke();
            plain.begin_stroke();
            let mut join = Join::new();
            for (out, frame) in placed {
                let centre = CENTRE + out * RADIUS;
                let heights = Heights::under(&volume, &relief, centre, frame, half);
                let stamp = Draped::on(&relief, &heights, centre, frame, half, 1.0, turned)
                    .expect("a stamp");
                // The displacement alone: what does not reach the body is
                // taken off after it (`solid/loose.rs`).
                join.displace(&mut volume, &stamp).expect("a stamp this size fits");
                every_voxel(&mut plain, &stamp);
            }
            assert_same_bits(&volume, &plain, "stamped by its blocks, and with every voxel asked");
        }
    }

    /// A stamp turned inside out does nothing past its square, and its shape
    /// may lean out over the edge and be deep there: a block that lies
    /// across the edge is asked, and not all of it made air because the part
    /// of it over the square is. The shape is one that is deep, both sides
    /// of the edge, for the whole height of a block of the level.
    #[test]
    fn a_shape_that_leans_out_of_a_turned_stamp_stops_at_the_edge() {
        let map = bumps(&[([0.7, 0.0, 1.0], [0.9, 0.0, 1.2])]);
        let relief = Relief::of(&map).expect("a shape");
        let (mut volume, mut plain) = (flat(), flat());
        volume.begin_stroke();
        plain.begin_stroke();
        let heights = Heights::flat();
        let stamp = Draped::on(&relief, &heights, MIDDLE, Mat3::IDENTITY, 32.0, 1.0, true)
            .expect("a stamp");
        Join::new().stamp(&mut volume, &stamp).expect("a stamp this size fits");
        every_voxel(&mut plain, &stamp);
        assert_same_bits(&volume, &plain, "turned inside out, leaning over its edge");
    }

    /// A shape that leans out past its square is filled by its blocks as it
    /// is with every voxel asked, and the thick of it is not asked: past the
    /// edge as over the square, a block deep in the shape is known to be
    /// solid (issue 670). The shape is the square's own, as high as half of
    /// it and pushed as far along.
    #[test]
    fn a_shape_that_leans_past_its_square_is_filled_by_its_blocks() {
        let map = VectorMap::from_fn(33, |_, _| Vec3::new(1.0, 0.0, 1.0));
        let relief = Relief::of(&map).expect("a shape");
        let (mut volume, mut plain) = (flat(), flat());
        volume.begin_stroke();
        plain.begin_stroke();
        let heights = Heights::flat();
        let stamp = Draped::on(&relief, &heights, MIDDLE, Mat3::IDENTITY, 32.0, 1.0, false)
            .expect("a stamp");
        Join::new().stamp(&mut volume, &stamp).expect("a stamp this size fits");
        every_voxel(&mut plain, &stamp);
        assert_same_bits(&volume, &plain, "leaning over its edge");

        // The blocks the stamp knows to be solid past the edge, and across it.
        let edge = MIDDLE.x as i32 + 32;
        let (mut known, mut across) = (0, 0);
        for index in 0..32 * 32 * 32 {
            let first = place(index, IVec3::splat(32)) * BLOCK as i32;
            if stamp.does(first, BLOCK as i32) == Does::Solid {
                known += i32::from(first.x > edge);
                across += i32::from(first.x <= edge && first.x + BLOCK as i32 - 1 > edge);
            }
        }
        assert!(known > 50 && across > 20, "{known} blocks past the edge, {across} across it");
    }

    /// A shape held out past the plate goes under the line of the surface
    /// there, and so has blocks that are deep in it and near that line: they
    /// are asked and not passed over.
    #[test]
    fn a_shape_held_out_past_the_plate_is_filled_by_its_blocks() {
        let relief = Relief::of(&held_out()).expect("a shape");
        let (mut volume, mut plain) = (Volume::new(1.0), Volume::new(1.0));
        volume.begin_stroke();
        plain.begin_stroke();
        let heights = Heights::flat();
        let stamp = Draped::on(&relief, &heights, MIDDLE, Mat3::IDENTITY, 32.0, 1.0, false)
            .expect("a stamp");
        Join::new().stamp(&mut volume, &stamp).expect("a stamp this size fits");
        every_voxel(&mut plain, &stamp);
        assert_same_bits(&volume, &plain, "held out past the plate");
    }

    /// The blocks hold to the threshold the voxels do ([`LEANS`]): a mushroom
    /// whose cap goes past all four edges is, on a flat and over the end of a
    /// slab, what it is with every voxel asked. A block passed over when it
    /// leans out by up to a quarter of a voxel, where a voxel counts from a
    /// thousandth, is seen here (issue 707).
    #[test]
    fn the_blocks_hold_to_the_threshold_of_the_voxels() {
        let stud = BuiltInMap::Stud.map();
        let map = VectorMap::from_fn(65, |u, v| {
            // The stud's cap goes 0.56 out from its middle, and here 1.34.
            let (at, moved) = (Vec3::new(u, v, 0.0), stud.sample(u, v));
            let wider = 1.0 + 1.4 * (moved.z / 0.42).clamp(0.0, 1.0);
            (at + moved) * Vec3::new(wider, wider, 1.2) - at
        });
        let relief = Relief::of(&map).expect("a shape");
        assert!(relief.lean > 0.2, "the cap leans out by {}", relief.lean);
        for body in [flat, || slab(0, 80)] {
            let (mut volume, mut plain) = (body(), body());
            volume.begin_stroke();
            plain.begin_stroke();
            let heights = Heights::under(&volume, &relief, MIDDLE, Mat3::IDENTITY, 32.0);
            let stamp = Draped::on(&relief, &heights, MIDDLE, Mat3::IDENTITY, 32.0, 1.0, false)
                .expect("a stamp");
            Join::new().stamp(&mut volume, &stamp).expect("a stamp this size fits");
            every_voxel(&mut plain, &stamp);
            assert_same_bits(&volume, &plain, "a mushroom wider than its square");
        }
    }

    /// The blocks a stamp asks are those near what it does, and not its box:
    /// a stud at 64 voxels across on a flat asks under three blocks for each
    /// one it changes, and passes over nine parts in ten of the box.
    #[test]
    fn a_stamp_asks_only_near_what_it_changes() {
        let relief = Relief::of(&BuiltInMap::Stud.map()).expect("a shape");
        let (before, mut volume) = (flat(), flat());
        let heights = Heights::flat();
        let stamp = Draped::on(&relief, &heights, MIDDLE, Mat3::IDENTITY, 32.0, 1.0, false)
            .expect("a stamp");
        let (lo, hi) = stamp.reach(&volume).expect("a frame");
        let reached = Reached::by(&stamp, lo, hi);
        let asked = reached.asked();

        volume.begin_stroke();
        Join::new().stamp(&mut volume, &stamp).expect("a stamp this size fits");
        let low = BrickCoord::containing(lo).origin();
        let size = reached.size * BLOCKS as i32;
        let changed = (0..size.element_product())
            .filter(|index| {
                let block = place(*index, size);
                (0..(BLOCK * BLOCK * BLOCK) as i32).any(|voxel| {
                    let voxel =
                        low + block * BLOCK as i32 + place(voxel, IVec3::splat(BLOCK as i32));
                    volume.sample_voxel(voxel) != before.sample_voxel(voxel)
                })
            })
            .count() as u32;
        assert!(changed > 0, "the stud did nothing");
        assert!(asked < 3 * changed, "{asked} blocks asked to change {changed}");
        assert!(asked * 10 < size.element_product() as u32, "{asked} blocks asked of {size}");
    }
}
