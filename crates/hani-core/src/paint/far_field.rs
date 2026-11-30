// SPDX-License-Identifier: AGPL-3.0-only

//! The distance to the surface further out than the field holds it: what a
//! rolling ball (`paint/ball.rs`) reads where its centre is a millimetre or
//! more off the surface.
//!
//! # Why not the form pyramid
//!
//! The plan meant a wash to read the form pyramid (`pyramid.rs`), and the
//! first version of the ball did: each level is a distance field good for
//! three of its own voxels, so the level whose voxel is about the ball's
//! radius reaches as far as the ball does. Measured, it does not answer the
//! ball's question. A level is a LOW PASS of the solid, the distance to a
//! smoothed form and not to the surface: it bridges a groove only once its
//! voxel is several times the groove's width (the pyramid's own test reads
//! a slot four voxels wide as 0.6, 3.6 and 9.6 mm below the form at levels
//! of four, eight and sixteen voxels, of a slot twelve deep). A trench 2 mm
//! wide and 1.5 deep, under a ball of 2 mm, lies 1.23 mm under the rolled
//! ball; the level read 0.61. And as the radius crossed from one level to
//! the next the depth fell where it should rise: 0.58 mm at a radius of
//! 0.61 and 0.36 at one a tenth larger, on a trench 0.6 wide. It costs
//! too: 0.33 s for the six levels of a ball 120 voxels across, 0.68 s for
//! one 240 across, most of it the band rebuilt at each level.
//!
//! # What this is instead
//!
//! The distance to the surface itself, on a coarser lattice than the
//! field's and as far out as a ball asks. Every voxel of the field within a
//! voxel of the surface gives the point of the surface nearest it and the
//! way the surface faces there (a step down the field's gradient: exact on
//! a plane). Each node of the lattice takes the nearest of those points,
//! found by jump flooding (Rong and Tan, "Jump flooding in GPU with
//! applications to Voronoi diagram and distance transform", I3D 2006):
//! each node looks at its neighbours eight, four, two and one nodes away
//! and keeps the nearest point any of them holds. The node's distance is
//! its distance to that point, signed by the field.
//!
//! What a node holds is a distance to the surface and not to a smoothed
//! form, whatever the lattice's spacing; the spacing decides only how
//! finely it is interpolated. So the depth under a ball does not jump as
//! the ball's radius takes it to another spacing.
//!
//! On a plane every node's nearest point is right under it to within a
//! voxel across, and its distance is taken to the point's own tangent plane
//! for that last voxel, so it is the plane's distance exactly; trilinear
//! interpolation of a plane's distance is exact; and a flat face reads as
//! flat at every tilt and phase.
//!
//! # The closing, on the same lattice
//!
//! What the rolling ball asks ([`FarField::closing`]) is a second flood of
//! the same kind: the points where the distance crosses the ball's radius,
//! outside and in, flooded over the lattice, and each node's distance to
//! the nearest of them is how far it is from where the ball's centre can
//! be. Taken to each crossing's own tangent plane in the same way, so that
//! over a plane, where the crossings are a plane, it is exact.

use std::sync::Arc;

use glam::{IVec3, Vec3};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::brick::{BRICK_DIM, Brick, BrickCoord};
use crate::volume::Volume;

/// Nodes along a block's edge. A block is the unit the lattice is stored
/// and flooded in, and no flood steps further than a block.
const BLOCK: i32 = 8;
const _: () = assert!(BLOCK == 8, "`Blocks::step`, `local` and `unlocal` shift by three");
const BLOCK_NODES: usize = (BLOCK * BLOCK * BLOCK) as usize;

/// No point reached this node, or no block is there.
const NONE: u32 = u32::MAX;

/// How far off the surface, in voxels, a point found by a step down the
/// field may land and still be taken for a point of the surface: a step on
/// a ball of twelve voxels' radius lands a hundredth of a voxel off it.
const SEED_SLACK: f32 = 0.1;

/// A point of the surface (or of a level of the distance) and the way it
/// faces there, millimetres.
#[derive(Debug, Clone, Copy)]
struct Seed {
    at: Vec3,
    normal: Vec3,
}

/// The blocks of a lattice: which there are, in a fixed order, and for
/// each the 27 round it, so that a flood steps between them without a
/// lookup.
#[derive(Clone)]
struct Blocks {
    order: Vec<IVec3>,
    index: FxHashMap<IVec3, u32>,
    around: Vec<[u32; 27]>,
}

impl Blocks {
    fn of(mut order: Vec<IVec3>) -> Self {
        order.sort_unstable_by_key(|block| (block.z, block.y, block.x));
        Self::ordered(order)
    }

    /// The blocks in the order given.
    fn ordered(order: Vec<IVec3>) -> Self {
        let index: FxHashMap<IVec3, u32> =
            order.iter().enumerate().map(|(at, block)| (*block, at as u32)).collect();
        let around = order
            .iter()
            .map(|block| {
                std::array::from_fn(|at| {
                    let at = at as i32;
                    let offset = IVec3::new(at % 3, at / 3 % 3, at / 9) - IVec3::ONE;
                    index.get(&(*block + offset)).copied().unwrap_or(NONE)
                })
            })
            .collect();
        Self { order, index, around }
    }

    /// Where `node` is held: its block's place and its own within it.
    fn find(&self, node: IVec3) -> Option<(usize, usize)> {
        let block = node.div_euclid(IVec3::splat(BLOCK));
        let at = *self.index.get(&block)?;
        Some((at as usize, local(node - block * BLOCK)))
    }

    /// Where the node `offset` from node `within` of block `at` is held,
    /// for an offset of no more than a block.
    #[inline]
    fn step(&self, at: usize, within: IVec3, offset: IVec3) -> Option<(usize, usize)> {
        let there = within + offset;
        // By shifts and masks, a block being eight nodes: by division the
        // flood spent most of its time here.
        let (ox, oy, oz) = (there.x >> 3, there.y >> 3, there.z >> 3);
        let block = self.around[at][((ox + 1) + (oy + 1) * 3 + (oz + 1) * 9) as usize];
        let index = ((there.x & 7) | (there.y & 7) << 3 | (there.z & 7) << 6) as usize;
        (block != NONE).then_some((block as usize, index))
    }
}

/// A box, millimetres: what changed in the field, and how far round it a
/// lattice is worked out again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Region {
    pub(crate) lo: Vec3,
    pub(crate) hi: Vec3,
}

impl Region {
    /// The box `by` mm larger every way.
    pub(crate) fn grown(self, by: f32) -> Self {
        Self { lo: self.lo - Vec3::splat(by), hi: self.hi + Vec3::splat(by) }
    }

    fn meets(self, other: Region) -> bool {
        self.lo.cmple(other.hi).all() && self.hi.cmpge(other.lo).all()
    }

    fn holds(self, at: Vec3) -> bool {
        at.cmpge(self.lo).all() && at.cmple(self.hi).all()
    }
}

/// Blocks along a chunk's edge. A closing is kept, asked for and worked out
/// again a chunk at a time: sixteen nodes along an edge.
const CHUNK_BLOCKS: i32 = 2;
const CHUNK_NODES: i32 = CHUNK_BLOCKS * BLOCK;
const CHUNK_SLOTS: usize = (CHUNK_BLOCKS * CHUNK_BLOCKS * CHUNK_BLOCKS) as usize;

/// The chunks a point anywhere in `region` reads from, on a lattice of
/// `spacing`: the nodes of the cell round the point, so one past the box's
/// last node as well.
pub(crate) fn chunks_meeting(region: Region, spacing: f32) -> impl Iterator<Item = IVec3> {
    let lo = (region.lo / spacing).floor().as_ivec3().div_euclid(IVec3::splat(CHUNK_NODES));
    let hi = ((region.hi / spacing).floor().as_ivec3() + IVec3::ONE)
        .div_euclid(IVec3::splat(CHUNK_NODES));
    (lo.z..=hi.z).flat_map(move |z| {
        (lo.y..=hi.y).flat_map(move |y| (lo.x..=hi.x).map(move |x| IVec3::new(x, y, z)))
    })
}

/// The box of chunk `chunk`'s nodes, millimetres, from its first node to
/// its last.
pub(crate) fn chunk_box(chunk: IVec3, spacing: f32) -> Region {
    let lo = chunk * CHUNK_NODES;
    Region {
        lo: lo.as_vec3() * spacing,
        hi: (lo + IVec3::splat(CHUNK_NODES - 1)).as_vec3() * spacing,
    }
}

/// The lattice a ball of one size is read on: its spacing, how far off the
/// surface it holds the distance, and how far across a point may lie from
/// where the distance is asked and still be taken by its tangent plane
/// ([`distance_to`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Lattice {
    pub(crate) spacing: f32,
    pub(crate) reach: f32,
    across: f32,
}

impl Lattice {
    pub(crate) fn new(voxel: f32, spacing: f32, reach: f32) -> Self {
        // A point is within seven tenths of a voxel across of the node that
        // holds it, and a node within half the diagonal of a cell of where
        // the distance is asked.
        Self { spacing, reach, across: 0.71 * voxel + 0.87 * spacing }
    }
}

/// Some chunks, each grown `by` millimetres: what one flood works out, and
/// the test of whether a node or a point is in it.
struct Zone {
    chunks: FxHashSet<IVec3>,
    spacing: f32,
    by: f32,
}

impl Zone {
    fn new(chunks: &[IVec3], spacing: f32, by: f32) -> Self {
        Self { chunks: chunks.iter().copied().collect(), spacing, by }
    }

    /// The chunks whose grown box may hold something between `lo` and
    /// `hi`, millimetres.
    fn near(&self, lo: Vec3, hi: Vec3) -> impl Iterator<Item = IVec3> + '_ {
        let edge = CHUNK_NODES as f32 * self.spacing;
        let a = ((lo - Vec3::splat(self.by)) / edge).floor().as_ivec3() - IVec3::ONE;
        let b = ((hi + Vec3::splat(self.by)) / edge).floor().as_ivec3() + IVec3::ONE;
        (a.z..=b.z)
            .flat_map(move |z| {
                (a.y..=b.y).flat_map(move |y| (a.x..=b.x).map(move |x| IVec3::new(x, y, z)))
            })
            .filter(|chunk| self.chunks.contains(chunk))
    }

    fn holds(&self, at: Vec3) -> bool {
        self.near(at, at).any(|chunk| chunk_box(chunk, self.spacing).grown(self.by).holds(at))
    }

    /// Whether anything between `lo` and `hi` is in it.
    fn meets(&self, lo: Vec3, hi: Vec3) -> bool {
        let other = Region { lo, hi };
        self.near(lo, hi).any(|chunk| chunk_box(chunk, self.spacing).grown(self.by).meets(other))
    }

    /// Whether every node of `block` is in it.
    fn holds_block(&self, block: IVec3) -> bool {
        let lo = (block * BLOCK).as_vec3() * self.spacing;
        let hi = (block * BLOCK + IVec3::splat(BLOCK - 1)).as_vec3() * self.spacing;
        self.near(lo, hi).any(|chunk| {
            let grown = chunk_box(chunk, self.spacing).grown(self.by);
            grown.holds(lo) && grown.holds(hi)
        })
    }

    fn meets_block(&self, block: IVec3) -> bool {
        let lo = (block * BLOCK).as_vec3() * self.spacing;
        let hi = (block * BLOCK + IVec3::splat(BLOCK - 1)).as_vec3() * self.spacing;
        self.meets(lo, hi)
    }

    /// Every block meeting it.
    fn blocks(&self) -> FxHashSet<IVec3> {
        let grow = (self.by / self.spacing).ceil() as i32;
        let mut out = FxHashSet::default();
        for chunk in &self.chunks {
            let lo = (*chunk * CHUNK_NODES - IVec3::splat(grow)).div_euclid(IVec3::splat(BLOCK));
            let hi = (*chunk * CHUNK_NODES + IVec3::splat(CHUNK_NODES - 1 + grow))
                .div_euclid(IVec3::splat(BLOCK));
            for z in lo.z..=hi.z {
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        out.insert(IVec3::new(x, y, z));
                    }
                }
            }
        }
        out
    }
}

/// The distance to the surface on a lattice, out to its reach either side,
/// worked out by one flood over some chunks and the margin round them:
/// what a closing is worked out from, and let go after.
pub(crate) struct Far {
    lattice: Lattice,
    /// The surface's points.
    seeds: Vec<Seed>,
    blocks: Blocks,
    /// By block, the point of the surface nearest each node.
    nearest: Vec<[u32; BLOCK_NODES]>,
    /// By block, each node's distance to it, signed by the field, outside
    /// positive; NaN where no point is within the lattice's reach.
    signed: Vec<[f32; BLOCK_NODES]>,
}

impl Far {
    /// The lattice over the nodes `zone` holds, exact there: the points of
    /// the surface are gathered as far round it as a node in it reaches.
    fn over(volume: &Volume, lattice: Lattice, zone: &Zone) -> Self {
        let Lattice { spacing, reach, across } = lattice;
        let gather = reach + across + spacing;
        let brick_mm = BRICK_DIM as f32 * volume.voxel_size();
        let seeds = seeds_of(volume, |origin_mm| {
            zone.meets(origin_mm - Vec3::splat(gather), origin_mm + Vec3::splat(brick_mm + gather))
        });
        let band = (reach / spacing).ceil() as i32 + 1;
        let wanted = zone.blocks();
        let blocks = Blocks::of(
            blocks_round(&seeds, spacing, band)
                .into_iter()
                .filter(|block| wanted.contains(block) && zone.meets_block(*block))
                .collect(),
        );
        let nearest = flood(&blocks, &seeds, spacing, band);
        let mut far = Self { lattice, seeds, blocks, nearest, signed: Vec::new() };
        far.signed = (0..far.blocks.order.len())
            .into_par_iter()
            .map(|at| far.signed_block(volume, at))
            .collect();
        far
    }

    /// The lattice over the whole of `volume`.
    #[cfg(test)]
    pub(crate) fn build(volume: &Volume, spacing: f32, reach: f32) -> Self {
        let lattice = Lattice::new(volume.voxel_size(), spacing, reach);
        let chunks: Vec<IVec3> = match volume_box(volume) {
            Some(all) => chunks_meeting(all, spacing).collect(),
            None => Vec::new(),
        };
        Self::over(volume, lattice, &Zone::new(&chunks, spacing, 0.0))
    }

    /// Each node of block `at`'s distance to its point, signed by the field.
    fn signed_block(&self, volume: &Volume, at: usize) -> [f32; BLOCK_NODES] {
        let origin = self.blocks.order[at] * BLOCK;
        let mut out = [f32::NAN; BLOCK_NODES];
        for (index, slot) in out.iter_mut().enumerate() {
            let held = self.nearest[at][index];
            if held == NONE {
                continue;
            }
            let here = (origin + unlocal(index)).as_vec3() * self.lattice.spacing;
            let distance = distance_to(self.seeds[held as usize], here, self.lattice.across);
            if distance > self.lattice.reach {
                continue;
            }
            let inside = volume.sample_world(here) < 0.0;
            *slot = if inside { -distance } else { distance };
        }
        out
    }

    /// The signed distance at `at_mm`, millimetres, by trilinear
    /// interpolation of the nodes round it: what the tests hold the
    /// lattice to. `None` where a node holds none.
    #[cfg(test)]
    fn distance(&self, at_mm: Vec3) -> Option<f32> {
        let grid = at_mm / self.lattice.spacing;
        let base = grid.floor();
        let f = grid - base;
        let b = base.as_ivec3();
        let (home, _) = self.blocks.find(b)?;
        let within = b - self.blocks.order[home] * BLOCK;
        let mut c = [0.0_f32; 8];
        for (corner, value) in c.iter_mut().enumerate() {
            let at =
                IVec3::new((corner & 1) as i32, (corner >> 1 & 1) as i32, (corner >> 2) as i32);
            let (block, index) = self.blocks.step(home, within, at)?;
            *value = self.signed[block][index];
            if value.is_nan() {
                return None;
            }
        }
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let y0 = lerp(lerp(c[0], c[1], f.x), lerp(c[2], c[3], f.x), f.y);
        let y1 = lerp(lerp(c[4], c[5], f.x), lerp(c[6], c[7], f.x), f.y);
        Some(lerp(y0, y1, f.z))
    }

    /// The points where the distance crosses `target` along the edges from
    /// the nodes of the blocks at `places`, in the order of the blocks.
    fn level(&self, places: &[usize], target: f32) -> Vec<Seed> {
        let spacing = self.lattice.spacing;
        places
            .par_iter()
            .flat_map_iter(|&at| {
                let origin = self.blocks.order[at] * BLOCK;
                let mut out = Vec::new();
                for index in 0..BLOCK_NODES {
                    let here = self.signed[at][index];
                    if here.is_nan() {
                        continue;
                    }
                    let within = unlocal(index);
                    for axis in [IVec3::X, IVec3::Y, IVec3::Z] {
                        let Some((block, other)) = self.blocks.step(at, within, axis) else {
                            continue;
                        };
                        let there = self.signed[block][other];
                        if there.is_nan() || here == there {
                            continue;
                        }
                        if (here - target) * (there - target) > 0.0 {
                            continue;
                        }
                        // One crossing an edge, kept from its lower end: an
                        // edge whose far end sits on the level is the next
                        // edge's crossing.
                        let t = (target - here) / (there - here);
                        if !(0.0..1.0).contains(&t) {
                            continue;
                        }
                        let at_mm = ((origin + within).as_vec3() + axis.as_vec3() * t) * spacing;
                        // The level faces as the distance climbs: its
                        // gradient by the nodes either side, exact on a
                        // plane. Two ways tried first: the way from the
                        // nearest point to the crossing leans by as far as
                        // the crossing is across from the point, and read a
                        // plane up to 0.016 mm out; the way the nearest
                        // point faces is a face's by a sharp edge, where
                        // the level round the edge is a cylinder, and a
                        // drybrush of 2 mm found nothing on the edge of a
                        // cube.
                        //
                        // Read at both ends of the edge and blended by where
                        // the crossing is along it, not at the lower end
                        // alone: a mirror image's edge runs the other way,
                        // and its crossing took the other end's gradient.
                        // At the foot of a wall, where the level turns its
                        // corner, the two ends face 40 degrees apart, and a
                        // point 0.16 mm from the wall under a ball of 0.38
                        // read 0.076 mm shut on one side and 0.004 on its
                        // mirror (0.053 is true), measured
                        // (`mirror_images_agree`).
                        let low = self.gradient(at, within);
                        let high = self.gradient(block, unlocal(other));
                        let normal = match (low, high) {
                            (Some(low), Some(high)) => low.lerp(high, t).try_normalize(),
                            (low, high) => low.or(high),
                        }
                        .unwrap_or_else(|| self.seeds[self.nearest[at][index] as usize].normal);
                        out.push(Seed { at: at_mm, normal });
                    }
                }
                out.into_iter()
            })
            .collect()
    }

    /// The way the distance climbs at node `within` of block `at`, by the
    /// nodes either side of it; `None` where one holds none.
    fn gradient(&self, at: usize, within: IVec3) -> Option<Vec3> {
        let mut out = [0.0_f32; 3];
        for (axis, slot) in [IVec3::X, IVec3::Y, IVec3::Z].into_iter().zip(&mut out) {
            let read = |offset: IVec3| {
                let (block, index) = self.blocks.step(at, within, offset)?;
                let distance = self.signed[block][index];
                (!distance.is_nan()).then_some(distance)
            };
            *slot = read(axis)? - read(-axis)?;
        }
        Vec3::from_array(out).try_normalize()
    }
}

/// How far round a chunk of a closing by a ball of `radius_mm` the closing
/// is worked out, millimetres: the ball's centres for every node of the
/// chunk, and the small ball's for every node the convexity's stencil
/// reads, up to the stencil past the chunk.
fn closing_margin(lattice: Lattice, radius_mm: f32) -> f32 {
    let Lattice { spacing, reach, across } = lattice;
    let k = stencil(radius_mm, spacing);
    let small = SMOOTHING * radius_mm;
    // The convexity's stencil reads the small ball's centres as far as it
    // reaches, and the rings a top is looked for at (`top_of`) four times
    // as far.
    let rings = TOP_RINGS * k;
    (reach + spacing).max((rings + 3) as f32 * spacing + small + across + 0.71 * spacing)
}

/// How far from a change to the surface a node of a closing by a ball of
/// `radius_mm` can change, millimetres: the closing's margin (its centres,
/// and the small ball's for the convexity's stencil), and the lattice's
/// reach from the surface to them.
fn influence(lattice: Lattice, radius_mm: f32) -> f32 {
    closing_margin(lattice, radius_mm) + 2.0 * lattice.spacing + lattice.reach + lattice.across
}

/// The bricks of `volume`'s field `chunks` of a closing by a ball of
/// `radius_mm` on `lattice` read, and the one round each for its apron.
pub(crate) fn bricks_read(
    volume: &Volume,
    lattice: Lattice,
    radius_mm: f32,
    chunks: &[IVec3],
) -> Vec<BrickCoord> {
    let brick_mm = BRICK_DIM as f32 * volume.voxel_size();
    let zone = Zone::new(chunks, lattice.spacing, field_margin(lattice, radius_mm) + brick_mm);
    volume
        .brick_coords()
        .filter(|coord| {
            let lo = coord.origin().as_vec3() * volume.voxel_size();
            zone.meets(lo, lo + Vec3::splat(brick_mm))
        })
        .collect()
}

/// How far round a chunk asked for the field must be read to work out the
/// closing there: the closing's margin, the lattice past it for the
/// crossings and their gradients, and the surface as far again as a node
/// of the lattice reaches. Millimetres.
pub(crate) fn field_margin(lattice: Lattice, radius_mm: f32) -> f32 {
    closing_margin(lattice, radius_mm)
        + 2.0 * lattice.spacing
        + lattice.reach
        + lattice.across
        + lattice.spacing
}

/// `chunks` of the closing by a ball of `radius_mm` on `lattice`, worked out
/// from `volume` by ONE flood of the surface over all of them and the
/// margin round them, and one of each ball's centres: margins two chunks
/// share are flooded once. What a chunk holds is a function of the volume
/// alone, the same whichever other chunks it was worked out with, as each
/// node takes the nearest point there is (see [`flood`] for how near to
/// exact that is, measured). Each chunk is returned on its own, keeping
/// only the centres its nodes hold.
pub(crate) fn build_chunks(
    volume: &Volume,
    lattice: Lattice,
    radius_mm: f32,
    chunks: &[IVec3],
) -> Vec<(IVec3, ClosingChunk)> {
    if chunks.is_empty() {
        return Vec::new();
    }
    let spacing = lattice.spacing;
    let margin = closing_margin(lattice, radius_mm);
    let far = Far::over(volume, lattice, &Zone::new(chunks, spacing, margin + 2.0 * spacing));
    let region = Zone::new(chunks, spacing, margin);
    let across = lattice.across + 0.71 * spacing;
    let k = stencil(radius_mm, spacing);
    let small = SMOOTHING * radius_mm;
    let places: Vec<usize> = (0..far.blocks.order.len())
        .filter(|at| region.meets_block(far.blocks.order[*at]))
        .collect();
    let level = |target: f32| -> Vec<Seed> {
        far.level(&places, target).into_iter().filter(|seed| region.holds(seed.at)).collect()
    };
    let outside = level(radius_mm);
    let smoothed = level(small);
    // The flood reaches as deep inside as the convexity's stencil reads.
    let near = -((k + 2) as f32) * spacing;
    let side: Vec<IVec3> = places
        .iter()
        .copied()
        .filter(|&at| {
            let block = far.blocks.order[at];
            let whole = region.holds_block(block);
            far.signed[at].iter().enumerate().any(|(index, d)| {
                *d >= near
                    && (whole || region.holds((block * BLOCK + unlocal(index)).as_vec3() * spacing))
            })
        })
        .map(|at| far.blocks.order[at])
        .collect();
    // The small ball's centres are asked only where the convexity's
    // stencil reads them: within the stencil and a node of the surface,
    // under the small ball's own level. (Flooded over every block the
    // ball's are, it was half of what a chunk cost, measured.)
    let thin = Blocks::of(
        side.iter()
            .copied()
            .filter(|block| {
                let at = far.blocks.index[block] as usize;
                far.signed[at].iter().any(|d| *d >= near - spacing && *d <= small + spacing)
            })
            .collect(),
    );
    // The ball's centres are read only at the nodes of a cell round a point
    // of the surface: none deeper inside than a cell's diagonal. (Flooded
    // down to the convexity's stencil, as the small ball's are, the blocks
    // inside were a fifth of the flood.)
    let local = Blocks::of(
        side.into_iter()
            .filter(|block| {
                let at = far.blocks.index[block] as usize;
                far.signed[at].iter().any(|d| *d >= -2.0 * spacing)
            })
            .collect(),
    );
    let band = (lattice.reach / spacing).ceil() as i32 + 1;
    let nearest = flood(&local, &outside, spacing, band);
    let small_band = (((k + 2) as f32 * spacing + small) / spacing).ceil() as i32 + 2;
    let small_nearest = flood(&thin, &smoothed, spacing, small_band);
    // How far a node is from the surface closed by the small ball, outside
    // negative: its distance to the small ball's centre, less its radius.
    let gap = |node: IVec3| -> Option<f32> {
        // Where the small ball's centre can be, the closed surface is as
        // far as the surface is (its distance to the nearest centre is
        // nought there, not the distance to the set's edge, which read a
        // crest concave).
        let (whole, place) = far.blocks.find(node)?;
        let d = far.signed[whole][place];
        if d >= small {
            return Some(-d);
        }
        let (at, index) = thin.find(node)?;
        let held = small_nearest[at][index];
        (held != NONE).then(|| {
            let here = node.as_vec3() * spacing;
            distance_to(smoothed[held as usize], here, across) - small
        })
    };
    let h = k as f32 * spacing;
    chunks
        .par_iter()
        .map(|&chunk| {
            let mut out = ClosingChunk {
                slots: [NONE; CHUNK_SLOTS],
                shut: Vec::new(),
                convex: Vec::new(),
                stands: Vec::new(),
                outside: Vec::new(),
            };
            let mut renumbered: FxHashMap<u32, u32> = FxHashMap::default();
            for slot in 0..CHUNK_SLOTS {
                let offset = unchunk(slot);
                let block = chunk * CHUNK_BLOCKS + offset;
                let Some(&from) = local.index.get(&block) else {
                    continue;
                };
                let Some(&at) = far.blocks.index.get(&block) else {
                    continue;
                };
                let (from, at) = (from as usize, at as usize);
                let mut shut = [NONE; BLOCK_NODES];
                let mut bent = [f32::NAN; BLOCK_NODES];
                let mut top = [f32::NAN; BLOCK_NODES];
                for (index, &held) in nearest[from].iter().enumerate() {
                    let node = block * BLOCK + unlocal(index);
                    if held != NONE {
                        let next = out.outside.len() as u32;
                        shut[index] = *renumbered.entry(held).or_insert_with(|| {
                            out.outside.push(outside[held as usize]);
                            next
                        });
                    }
                    // How convex the surface is here, at the ball's size: the
                    // sum of its curvatures (the Laplacian of the distance) by
                    // a stencil of half the radius, times the radius: the
                    // radius over the crest's on a crest, twice that on a
                    // dome. Of the surface closed by a ball a quarter the
                    // size, so that a flat with fine lines cut in it is a
                    // flat (by the surface's own distance it read a fifth
                    // convex between lines 1.3 mm apart). Not closed by the
                    // ball itself, which bridged the gaps between close tubes
                    // and read their crests no more convex than a flat: a
                    // 4 mm drybrush caught them in blotches (round two's
                    // charts).
                    let d = far.signed[at][index];
                    if d.abs() <= 2.0 * spacing
                        && let Some(here) = gap(node)
                    {
                        let mut sum = 0.0;
                        let mut whole = true;
                        for axis in [IVec3::X, IVec3::Y, IVec3::Z] {
                            for sign in [1, -1] {
                                match gap(node + axis * (k * sign)) {
                                    Some(there) => sum += there - here,
                                    None => whole = false,
                                }
                            }
                        }
                        if whole {
                            // The closed solid's gap grows inward, so a
                            // convex surface's is a crest: the sum is
                            // negative there.
                            bent[index] = -radius_mm * sum / (h * h);
                        }
                        let normal = far.gradient(at, unlocal(index));
                        top[index] = normal.map_or(0.0, |normal| {
                            top_of(node, here, normal, k, spacing, radius_mm, &gap)
                        });
                    }
                }
                out.slots[slot] = out.shut.len() as u32;
                out.shut.push(shut);
                out.convex.push(bent);
                out.stands.push(top);
            }
            (chunk, out)
        })
        .collect()
}

/// The place in a chunk of the block `offset` blocks from its first.
#[inline]
fn chunk_slot(offset: IVec3) -> usize {
    (offset.x + offset.y * CHUNK_BLOCKS + offset.z * CHUNK_BLOCKS * CHUNK_BLOCKS) as usize
}

#[inline]
fn unchunk(slot: usize) -> IVec3 {
    let slot = slot as i32;
    IVec3::new(
        slot % CHUNK_BLOCKS,
        (slot / CHUNK_BLOCKS) % CHUNK_BLOCKS,
        slot / (CHUNK_BLOCKS * CHUNK_BLOCKS),
    )
}

/// One chunk of a closing: for each of its blocks near the surface, the
/// place each node's ball centre is ([`ClosingChunk::outside`]) and how
/// convex the surface is at the nodes on it.
pub(crate) struct ClosingChunk {
    /// By block of the chunk ([`chunk_slot`]), its place in the arrays, or
    /// [`NONE`] for a block far from the surface.
    slots: [u32; CHUNK_SLOTS],
    shut: Vec<[u32; BLOCK_NODES]>,
    convex: Vec<[f32; BLOCK_NODES]>,
    /// How much of a top the surface is at the nodes on it, 0..=1. See
    /// [`top_of`].
    stands: Vec<[f32; BLOCK_NODES]>,
    outside: Vec<Seed>,
}

impl ClosingChunk {
    fn resident_bytes(&self) -> usize {
        self.shut.len() * BLOCK_NODES * 12 + self.outside.len() * std::mem::size_of::<Seed>()
    }
}

/// How deep a point of the surface lies under a ball of one radius rolled
/// over it, and how convex the surface is there at the ball's size: kept by
/// chunk, each worked out by [`build_chunks`] where it is read.
///
/// Each node holds the nearest place the ball's centre can be. A point's
/// depth is its distance to each of the eight nodes' centres round it, by
/// the centre's tangent plane for the first stretch across it, blended by
/// where the point is in its cell, less the radius. Blended and not the
/// nearest of the eight, which changed its candidates at every cell face
/// and drew a cell-long tooth along a crest (seen on the paint charts,
/// round one of the rolling ball).
#[derive(Clone)]
pub(crate) struct Closing {
    lattice: Lattice,
    radius: f32,
    across: f32,
    chunks: FxHashMap<IVec3, Arc<ClosingChunk>>,
    /// Chunks held but worked out from a field that has changed near them
    /// since: read until they are worked out again, and not counted as
    /// covering anything.
    stale: FxHashSet<IVec3>,
    /// By chunk, the count of [`Closing::invalidate`] calls when it was last
    /// made stale: a chunk worked out from a field taken before then is
    /// filed and kept stale.
    stale_at: FxHashMap<IVec3, u64>,
    invalidations: u64,
}

impl Closing {
    pub(crate) fn new(lattice: Lattice, radius_mm: f32) -> Self {
        Self {
            lattice,
            radius: radius_mm,
            // The point a node holds is up to seven tenths of a cell across
            // from it, and the node up to the cell's half diagonal from
            // where the depth is read.
            across: lattice.across + 0.71 * lattice.spacing,
            chunks: FxHashMap::default(),
            stale: FxHashSet::default(),
            stale_at: FxHashMap::default(),
            invalidations: 0,
        }
    }

    pub(crate) fn lattice(&self) -> Lattice {
        self.lattice
    }

    pub(crate) fn radius(&self) -> f32 {
        self.radius
    }

    /// The chunks a read anywhere in `region` needs and this has not, or
    /// has stale.
    pub(crate) fn missing(&self, region: Region) -> impl Iterator<Item = IVec3> + '_ {
        chunks_meeting(region, self.lattice.spacing)
            .filter(|chunk| !self.chunks.contains_key(chunk) || self.stale.contains(chunk))
    }

    /// Whether every node in `region` is worked out, and fresh.
    pub(crate) fn covers(&self, region: Region) -> bool {
        self.missing(region).next().is_none()
    }

    /// How many invalidations there have been: what a chunk worked out now
    /// is filed against.
    pub(crate) fn invalidations(&self) -> u64 {
        self.invalidations
    }

    /// File chunks worked out from the field as it was when there had been
    /// `since` invalidations. One made stale after that is kept stale.
    pub(crate) fn file(&mut self, chunks: Vec<(IVec3, ClosingChunk)>, since: u64) {
        for (chunk, data) in chunks {
            self.chunks.insert(chunk, Arc::new(data));
            if self.stale_at.get(&chunk).is_none_or(|at| *at <= since) {
                self.stale.remove(&chunk);
                self.stale_at.remove(&chunk);
            }
        }
    }

    /// Every chunk held whose nodes can have changed with a change to the
    /// field in `changed`: kept to be read until worked out again.
    pub(crate) fn invalidate(&mut self, changed: &[Region]) {
        self.invalidations += 1;
        let by = influence(self.lattice, self.radius);
        let at = self.invalidations;
        let held: FxHashSet<IVec3> = changed
            .iter()
            .flat_map(|region| chunks_meeting(region.grown(by), self.lattice.spacing))
            .filter(|chunk| self.chunks.contains_key(chunk))
            .collect();
        for chunk in held {
            self.stale.insert(chunk);
            self.stale_at.insert(chunk, at);
        }
    }

    /// The chunks held stale.
    pub(crate) fn stale_chunks(&self) -> Vec<IVec3> {
        let mut out: Vec<IVec3> = self.stale.iter().copied().collect();
        out.sort_unstable_by_key(|c| (c.z, c.y, c.x));
        out
    }

    /// The depth under the ball at `at_mm`, millimetres, nought or more,
    /// the convexity there, unclamped, and how much of a top it is
    /// ([`top_of`]); `None` where no chunk round it is held.
    pub(crate) fn depths(&self, at_mm: Vec3) -> Option<(f32, f32, f32)> {
        let spacing = self.lattice.spacing;
        let grid = at_mm / spacing;
        let base = grid.floor();
        let f = grid - base;
        let b = base.as_ivec3();
        let home = b.div_euclid(IVec3::splat(CHUNK_NODES));
        let mut home_chunk: Option<Option<&ClosingChunk>> = None;
        let mut any = false;
        let (mut gap, mut gap_weight) = (0.0_f32, 0.0_f32);
        let (mut convex, mut convex_weight) = (0.0_f32, 0.0_f32);
        let (mut stands, mut stands_weight) = (0.0_f32, 0.0_f32);
        for corner in 0..8 {
            let offset = IVec3::new(corner & 1, corner >> 1 & 1, corner >> 2);
            let node = b + offset;
            let chunk = node.div_euclid(IVec3::splat(CHUNK_NODES));
            let data = if chunk == home {
                *home_chunk.get_or_insert_with(|| self.chunks.get(&home).map(|c| &**c))
            } else {
                self.chunks.get(&chunk).map(|c| &**c)
            };
            let Some(data) = data else {
                continue;
            };
            any = true;
            let in_chunk = node - chunk * CHUNK_NODES;
            let block = in_chunk.div_euclid(IVec3::splat(BLOCK));
            let at = data.slots[chunk_slot(block)];
            if at == NONE {
                continue;
            }
            let index = local(in_chunk - block * BLOCK);
            let weight = (if offset.x == 1 { f.x } else { 1.0 - f.x })
                * (if offset.y == 1 { f.y } else { 1.0 - f.y })
                * (if offset.z == 1 { f.z } else { 1.0 - f.z });
            let held = data.shut[at as usize][index];
            if held != NONE {
                // The node's own distance to its centre, carried to the
                // point along the centre's normal: exact on a plane however
                // far across the centre lies, which the distance from the
                // point itself is not (it read a tilted flat 0.045 mm shut).
                let seed = data.outside[held as usize];
                let node = node.as_vec3() * spacing;
                let reading = distance_to(seed, node, self.across) - seed.normal.dot(at_mm - node);
                gap += weight * reading;
                gap_weight += weight;
            }
            let bent = data.convex[at as usize][index];
            if !bent.is_nan() {
                convex += weight * bent;
                convex_weight += weight;
            }
            let top = data.stands[at as usize][index];
            if !top.is_nan() {
                stands += weight * top;
                stands_weight += weight;
            }
        }
        if !any {
            return None;
        }
        // No centre within the flood's reach is a crevice deeper than the
        // lattice reaches (a groove three voxels wide and 1.5 mm deep under
        // a ball of a millimetre read open, and a large sponge painted its
        // floor): as deep as the ball is wide, which every reader of depth
        // takes for all the way down.
        // Held to the radius: a ball does not tell deeper from deeper still,
        // and what the flood carries runs out not far past it.
        let shut = if gap_weight > 1e-6 {
            (gap / gap_weight - self.radius).clamp(0.0, self.radius)
        } else {
            self.radius
        };
        let convex = if convex_weight > 1e-6 { convex / convex_weight } else { 0.0 };
        let stands = if stands_weight > 1e-6 { stands / stands_weight } else { 0.0 };
        Some((shut, convex, stands))
    }

    /// Bytes its nodes and points hold.
    pub(crate) fn resident_bytes(&self) -> usize {
        self.chunks.values().map(|chunk| chunk.resident_bytes()).sum()
    }
}

/// How high a top has to stand over what is round it to be a whole top,
/// as a share of the ball's radius: a tenth. Under the ball a 10 mm
/// drybrush reads by (5 mm), half a millimetre; under a 2 mm one's, a
/// tenth of a millimetre.
const TOP_HEIGHT: f32 = 0.1;

/// How far out a top is looked for, in the convexity's stencils (half the
/// ball's radius each): four, the ball's diameter, which is the brush's
/// own radius.
const TOP_RINGS: i32 = 4;

/// How little the surface may fall between the last two rings, as a share
/// of a whole top's height, and be taken to have levelled off. See
/// [`top_of`].
const TOP_LEVEL: f32 = 0.25;

/// How much of a top the closed surface is at `node`, 0..=1: of the four
/// lines across the surface through it (along its tangent plane, a
/// quarter turn apart and the two halves between), the share along which
/// the surface steps down on both sides within the brush's radius, each by
/// as much as it steps up to [`TOP_HEIGHT`].
///
/// Issue 240: a drybrush much larger than the round flat tops under it
/// caught each round its rim and left its middle bare ("Drybrush and
/// sponge can still be patchy even on high areas where every part should
/// be caught"). The middle of a flat top is convex at no size, and the
/// convexity's stencil, half the ball's radius, did not reach the rim from
/// it. A top's middle stands over everything round it: along every line
/// through it the surface falls away past the rim, on both sides.
///
/// Along each way the surface is read at rings of half the ball's radius,
/// out to [`TOP_RINGS`] of them: how far below the node's tangent plane it
/// lies at each. A step is what it falls by past the flattest smooth curve
/// those falls allow (see `side` below): a dome or a cylinder, which the
/// convexity reads, is no top, and the middle of a form broader than the
/// brush is none. Read on both sides of each line, so that the face beside
/// a cube's edge, which falls away on the edge's side only, is no top
/// either.
///
/// Tried first and dropped, each measured: one ring at the ball's radius
/// against one at half it, which found the middle of a top only where the
/// rim was within the ball's radius on both sides, and raised the middle
/// of a 4 mm top under a 5 mm brush to 0.19 of the 0.75 it should read
/// (`high_ground_tables`); four rings, each step taken against the curve
/// the ring before it gave, which read a rim that fell part of its height
/// by one ring as a curve and took the rest off, so that an 8 mm top under
/// a 10 mm brush read 0.51; and four rings against the flattest curve of
/// all four, outer ones as well, which read a rounded edge as a step where
/// its round gives way to a flat face, so that a 2 mm drybrush caught 18
/// voxels of a cube's edge rounded to 3 mm, which is no edge at its size
/// (`the_brush_size_decides_what_is_raised`).
///
/// The ring's points are nodes, the nearest to each place; the tangent
/// plane's own fall to that node is taken off, so a flat reads nothing at
/// any tilt. `k` is the convexity's stencil in nodes, half the radius.
fn top_of(
    node: IVec3,
    here: f32,
    normal: Vec3,
    k: i32,
    spacing: f32,
    radius_mm: f32,
    gap: &impl Fn(IVec3) -> Option<f32>,
) -> f32 {
    // Two directions across the surface, from the world's axis that lies
    // most across it, so that a mirror image looks along the mirror images
    // of the same lines.
    let axis = if normal.x.abs() <= normal.y.abs() && normal.x.abs() <= normal.z.abs() {
        Vec3::X
    } else if normal.y.abs() <= normal.z.abs() {
        Vec3::Y
    } else {
        Vec3::Z
    };
    let Some(one) = (axis - normal * axis.dot(normal)).try_normalize() else {
        return 0.0;
    };
    let other = normal.cross(one);
    let full = TOP_HEIGHT * radius_mm;
    // How far below the tangent plane through the node the closed surface
    // lies `nodes` along `way`, and the square of how far across the plane
    // the node read there is (the nearest node to the place, so not quite
    // `nodes` along).
    let fall = |way: Vec3, nodes: i32| -> Option<(f32, f32)> {
        let offset = (way * nodes as f32).round().as_ivec3();
        let there = gap(node + offset)?;
        // The gap is how far into the closed solid a node is: the plane
        // would have it at `here` less the offset's height over the node.
        let apart = offset.as_vec3() * spacing;
        let up = normal.dot(apart);
        let plane = here - up;
        Some((plane - there, (apart.length_squared() - up * up).max(1e-6)))
    };
    // The most the surface falls along `way`: at the first ring, all of
    // it, and at each ring out from there, what it falls past the flattest
    // curve the rings inside allow. A smooth form falls with the square of
    // the distance, so its fall at a ring over the ring's distance squared
    // is the same at every ring, and the least of those inside is the curve
    // it goes on along; a step falls by nothing before it, so the curve
    // inside it is flat, and by its height at the rings past it. At the
    // first ring a smooth form broader than the ball falls by less than a
    // tenth of the ball's radius, which is what a whole top falls by
    // ([`TOP_HEIGHT`]).
    //
    // A rim the first ring only grazes falls there by part of its height,
    // and that part, taken for a curve, takes the rest off at the rings
    // past it. So where the surface has levelled off by the last ring, as
    // the ground round a top does, the curve is the flattest of all the
    // rings, outer as well: a curve does not level off. (Not where it goes
    // on falling: a round that gives way to a flat face falls more slowly
    // than a curve past the join, and the flattest of all its rings read
    // its round as a step.) Nothing is read past where the lattice stops.
    let side = |way: Vec3| -> f32 {
        let mut rings = [(0.0_f32, 1.0_f32); TOP_RINGS as usize];
        let mut read = 0;
        let (mut most, mut curve) = (0.0_f32, f32::INFINITY);
        for (ring, slot) in (1..=TOP_RINGS).zip(&mut rings) {
            let Some((drop, across)) = fall(way, ring * k) else {
                break;
            };
            most = most.max(drop - curve.max(0.0) * across);
            curve = curve.min(drop / across);
            *slot = (drop, across);
            read += 1;
        }
        // Levelled off: the ground past a top. Not risen again, as at the
        // next form along: where the last ring lands on another form the
        // closed surface there depends on centres past the chunk's margin
        // (`a_stroke_lays_the_same_paint_whether_its_relief_waited_or_not`
        // caught it).
        let levelled = read == TOP_RINGS as usize
            && (rings[read - 1].0 - rings[read - 2].0).abs() <= TOP_LEVEL * full;
        if levelled {
            let flattest = curve.max(0.0);
            for (drop, across) in &rings[..read] {
                most = most.max(drop - flattest * across);
            }
        }
        most
    };
    let diagonal = std::f32::consts::FRAC_1_SQRT_2;
    let mut sum = 0.0;
    for way in [one, other, (one + other) * diagonal, (one - other) * diagonal] {
        sum += (side(way).min(side(-way)) / full).clamp(0.0, 1.0);
    }
    sum / 4.0
}

/// The share of a ball's radius the convexity's own ball is: what it closes
/// over (fine lines, the gaps between close forms) is not read as convex or
/// as a hollow.
const SMOOTHING: f32 = 0.25;

/// The convexity's stencil, in nodes: half the radius, and at least one.
fn stencil(radius_mm: f32, spacing: f32) -> i32 {
    ((0.5 * radius_mm / spacing).round() as i32).clamp(1, BLOCK)
}

/// The box round every brick of `volume`, millimetres.
pub(crate) fn volume_box(volume: &Volume) -> Option<Region> {
    let mut bricks = volume.brick_coords().map(|coord| coord.0);
    let first = bricks.next()?;
    let (lo, hi) = bricks.fold((first, first), |(lo, hi), b| (lo.min(b), hi.max(b)));
    let brick_mm = BRICK_DIM as f32 * volume.voxel_size();
    Some(Region { lo: lo.as_vec3() * brick_mm, hi: (hi + IVec3::ONE).as_vec3() * brick_mm })
}

/// Every block holding a node within `band` nodes of a node one of `seeds`
/// is nearest, on a lattice of `spacing`. Node by node and not block by
/// block: a band of more than a block's half reached two blocks out from
/// every block a point was in, nearly five times the nodes the band holds.
fn blocks_round(seeds: &[Seed], spacing: f32, band: i32) -> FxHashSet<IVec3> {
    let seen: FxHashSet<IVec3> =
        seeds.iter().map(|seed| (seed.at / spacing).round().as_ivec3()).collect();
    let mut all = FxHashSet::default();
    for node in seen {
        let lo = (node - IVec3::splat(band)).div_euclid(IVec3::splat(BLOCK));
        let hi = (node + IVec3::splat(band)).div_euclid(IVec3::splat(BLOCK));
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    all.insert(IVec3::new(x, y, z));
                }
            }
        }
    }
    all
}

/// Each node of `blocks`, at `spacing` mm, given the nearest of `seeds` by
/// jump flooding: each seed to the node nearest it, then each node keeps
/// the nearest point it or any node a step away holds, the step halving
/// each pass from the largest power of two within `band` (and no more than
/// a block), and a last pass at one to mend what the long steps got wrong.
fn flood(blocks: &Blocks, seeds: &[Seed], spacing: f32, band: i32) -> Vec<[u32; BLOCK_NODES]> {
    let mut nearest = vec![[NONE; BLOCK_NODES]; blocks.order.len()];
    // Each point to the node nearest it. (To all eight of its cell, tried
    // so that a coarse lattice loses no point by a sharp edge, it read the
    // lip of a trench right and its floor and its mirror image no better.)
    for (index, seed) in seeds.iter().enumerate() {
        let node = (seed.at / spacing).round().as_ivec3();
        let Some((at, slot)) = blocks.find(node) else {
            continue;
        };
        let held = &mut nearest[at][slot];
        let here = node.as_vec3() * spacing;
        let better = *held == NONE || {
            let was = here.distance_squared(seeds[*held as usize].at);
            let gap = here.distance_squared(seed.at);
            gap < was || (gap == was && (index as u32) < *held)
        };
        if better {
            *held = index as u32;
        }
    }
    let mut step = 1;
    while step * 2 <= band.min(BLOCK) {
        step *= 2;
    }
    let mut steps = Vec::new();
    while step >= 1 {
        steps.push(step);
        step /= 2;
    }
    // A last pass at one, to mend what the long steps got wrong. A node is
    // to take the nearest point there is, whichever other points were
    // flooded with it, so that a chunk is the same whichever chunks it was
    // worked out with (`build_chunks`): a closing worked out a stamp at a
    // time read the same as one worked out at once to the bit, measured
    // (`chunks_meet_without_a_seam`), with this pass, with two more (at two
    // and one) and with none. The two more cost a third of the flood.
    steps.push(1);
    // The points' places alone, close together, as the passes read nothing
    // else of them.
    let places: Vec<Vec3> = seeds.iter().map(|seed| seed.at).collect();
    for step in steps {
        let offsets: Vec<IVec3> = (0..27)
            .filter(|at| *at != 13)
            .map(|at| (IVec3::new(at % 3, at / 3 % 3, at / 9) - IVec3::ONE) * step)
            .collect();
        nearest = (0..blocks.order.len())
            .into_par_iter()
            .map(|at| {
                let mut out = [NONE; BLOCK_NODES];
                let origin = blocks.order[at] * BLOCK;
                for (index, slot) in out.iter_mut().enumerate() {
                    let within = unlocal(index);
                    let here = (origin + within).as_vec3() * spacing;
                    let mut best = nearest[at][index];
                    let mut best_gap = if best == NONE {
                        f32::INFINITY
                    } else {
                        here.distance_squared(places[best as usize])
                    };
                    for offset in &offsets {
                        let Some((block, other)) = blocks.step(at, within, *offset) else {
                            continue;
                        };
                        let held = nearest[block][other];
                        if held == NONE || held == best {
                            continue;
                        }
                        let gap = here.distance_squared(places[held as usize]);
                        if gap < best_gap || (gap == best_gap && held < best) {
                            best = held;
                            best_gap = gap;
                        }
                    }
                    *slot = best;
                }
                out
            })
            .collect();
    }
    nearest
}

/// The distance from `here` to the surface at `seed`: to its tangent plane
/// for the first `slack` across it, and to the point beyond that. On a
/// plane the nearest point the eight nodes round `here` hold is never more
/// than that across, and the distance is the plane's exactly; at a corner,
/// where the nearest point is far across, it is the distance to the corner,
/// rounded over the slack.
fn distance_to(seed: Seed, here: Vec3, slack: f32) -> f32 {
    let gap = here - seed.at;
    let along = seed.normal.dot(gap);
    let across = (gap.length_squared() - along * along).max(0.0);
    (along * along + (across - slack * slack).max(0.0)).sqrt()
}

/// The point of the surface each voxel of the field within a voxel of it
/// is nearest, and the way the surface faces there: a brick at a time,
/// from the brick and the voxel round it.
///
/// Only the bricks `keep` is true of, given the corner of each in mm.
fn seeds_of(volume: &Volume, keep: impl Fn(Vec3) -> bool) -> Vec<Seed> {
    let voxel = volume.voxel_size();
    let mut coords: Vec<_> = volume
        .brick_coords()
        .filter(|coord| matches!(volume.brick(*coord), Some(Brick::Dense(_))))
        .filter(|coord| keep(coord.origin().as_vec3() * voxel))
        .collect();
    coords.sort_unstable_by_key(|coord| (coord.0.z, coord.0.y, coord.0.x));
    coords
        .par_iter()
        .map_init(crate::apron::ApronBuffer::new, |apron, coord| {
            volume.gather_apron(*coord, apron);
            let origin = coord.origin();
            let dim = BRICK_DIM as i32;
            let at =
                |p: IVec3| apron.get((p.x + 1) as usize, (p.y + 1) as usize, (p.z + 1) as usize);
            let mut out = Vec::new();
            for z in 0..dim {
                for y in 0..dim {
                    for x in 0..dim {
                        let here = IVec3::new(x, y, z);
                        let distance = at(here);
                        if distance.abs() >= 1.0 {
                            continue;
                        }
                        let normal = Vec3::new(
                            at(here + IVec3::X) - at(here - IVec3::X),
                            at(here + IVec3::Y) - at(here - IVec3::Y),
                            at(here + IVec3::Z) - at(here - IVec3::Z),
                        )
                        .normalize_or_zero();
                        if normal == Vec3::ZERO {
                            continue;
                        }
                        // Only a point on the surface. In a sharp crease a
                        // voxel in the air between the two sides has a
                        // normal averaged across the crease, straight out
                        // of it, and the step lands in the air over the
                        // crease's foot: kept, those points filled the
                        // crease in, and two balls joined read a fifth as
                        // deep as they are where they meet. (Stepped again
                        // until they land, tried, they land on the crease's
                        // own line facing out of it, and fill it as much.)
                        let foot = here.as_vec3() - normal * distance;
                        let landed = (origin.as_vec3() + foot) * voxel;
                        let off = if foot.cmpge(Vec3::splat(-1.0)).all()
                            && foot.cmplt(Vec3::splat(dim as f32)).all()
                        {
                            trilinear(&at, foot)
                        } else {
                            volume.sample_world(landed)
                        };
                        if off.abs() > SEED_SLACK {
                            continue;
                        }
                        out.push(Seed { at: landed, normal });
                    }
                }
            }
            out
        })
        .flatten()
        .collect()
}

/// The field at `p`, in voxels of the brick (from -1 to its edge), from
/// the brick and its apron.
fn trilinear(at: &impl Fn(IVec3) -> f32, p: Vec3) -> f32 {
    let base = p.floor();
    let f = p - base;
    let b = base.as_ivec3();
    let c = |x: i32, y: i32, z: i32| at(b + IVec3::new(x, y, z));
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let y0 = lerp(lerp(c(0, 0, 0), c(1, 0, 0), f.x), lerp(c(0, 1, 0), c(1, 1, 0), f.x), f.y);
    let y1 = lerp(lerp(c(0, 0, 1), c(1, 0, 1), f.x), lerp(c(0, 1, 1), c(1, 1, 1), f.x), f.y);
    lerp(y0, y1, f.z)
}

#[inline]
fn local(within: IVec3) -> usize {
    (within.x | within.y << 3 | within.z << 6) as usize
}

#[inline]
fn unlocal(index: usize) -> IVec3 {
    let index = index as i32;
    IVec3::new(index & 7, (index >> 3) & 7, index >> 6)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brick::{INSIDE, OUTSIDE};
    use glam::Vec2;

    #[test]
    fn a_plane_reads_its_own_distance_at_every_tilt_and_phase() {
        let voxel = 0.25;
        let mut worst: f32 = 0.0;
        for normal in [
            Vec3::Y,
            Vec3::new(1.0, 0.37, 0.0).normalize(),
            Vec3::new(0.61, 0.52, 0.83).normalize(),
        ] {
            for step in 0..3 {
                let point = normal * (step as f32 * 0.093);
                let mut volume = Volume::new(voxel);
                volume.edit_box(Vec3::splat(-6.0), Vec3::splat(6.0), |position, _| {
                    ((position - point).dot(normal) / voxel).clamp(INSIDE, OUTSIDE)
                });
                let far = Far::build(&volume, 0.5, 3.0);
                let across = normal.any_orthonormal_vector();
                for off in [-1.7, -1.0, -0.3, 0.4, 1.1, 1.8] {
                    for a in -3..=3 {
                        let at = point + across * (a as f32 * 0.37) + normal * off;
                        let read = far.distance(at).expect("within reach");
                        worst = worst.max((read - off).abs());
                    }
                }
            }
        }
        assert!(worst < 0.01, "a plane's distance was read {worst} mm out");
    }

    #[test]
    fn a_ball_reads_its_own_distance_far_off_it() {
        let voxel = 0.25;
        let mut volume = Volume::new(voxel);
        volume.seed_sphere(Vec3::ZERO, 3.0);
        let far = Far::build(&volume, 0.5, 3.5);
        let mut worst: f32 = 0.0;
        for (index, way) in
            [Vec3::X, Vec3::new(0.3, 0.8, -0.5).normalize(), -Vec3::Z].into_iter().enumerate()
        {
            for off in [-2.0, -1.0, 0.5, 1.5, 2.2] {
                let at = way * (3.0 + off + index as f32 * 0.01);
                let read = far.distance(at).expect("within reach");
                worst = worst.max((read - off).abs());
                let further = far.distance(at + way * 0.1).expect("within reach");
                assert!(further > read + 0.08, "the distance grows {read} to {further} at {at}");
            }
        }
        // Interpolated across half a millimetre over a curved surface.
        assert!(worst < 0.06, "a ball's distance was read {worst} mm out");
        assert!(far.distance(Vec3::splat(9.0)).is_none(), "far off reads a distance");
    }

    /// A closing worked out a stamp's width at a time reads what one worked
    /// out all at once reads: no seam where two chunks meet. (Round two's
    /// charts showed one at every chunk face: the convexity's stencil read
    /// centres a chunk's flood had not been given.)
    #[test]
    fn chunks_meet_without_a_seam() {
        let voxel = 0.125;
        let mut volume = Volume::new(voxel);
        volume.edit_box(Vec3::new(-6.0, -3.0, -6.0), Vec3::new(6.0, 3.0, 6.0), |p, _| {
            let rod = Vec2::new(p.x + 1.3 + 0.4 * p.z.sin(), p.y).length() - 0.9;
            let bump = (p - Vec3::new(2.1, -0.4, 1.7)).length() - 1.6;
            let groove = -(Vec2::new(p.z - 2.6 + 0.3 * p.x.cos(), p.y).length() - 0.35);
            (p.y.max(groove).min(rod).min(bump) / voxel).clamp(INSIDE, OUTSIDE)
        });
        volume.take_dirty(&mut Vec::new());
        let radius = 1.0;
        let lattice = Lattice::new(voxel, 0.25, radius + 1.5 * 0.25);
        let all = Region { lo: Vec3::new(-4.5, -2.0, -4.5), hi: Vec3::new(4.5, 2.0, 4.5) };
        let read = |parts: usize| {
            let mut closing = Closing::new(lattice, radius);
            // A stamp's worth at a time, as a stroke asks, along x.
            let wide = (all.hi.x - all.lo.x) / parts as f32;
            for step in 0..parts {
                let x = all.lo.x + step as f32 * wide;
                let part = Region {
                    lo: Vec3::new(x, all.lo.y, all.lo.z),
                    hi: Vec3::new(x + wide, all.hi.y, all.hi.z),
                };
                let missing: Vec<IVec3> = closing.missing(part).collect();
                closing.file(build_chunks(&volume, lattice, radius, &missing), 0);
            }
            closing
        };
        let (chunked, whole) = (read(9), read(1));
        let (mut shut, mut convex, mut seen) = (0.0_f32, 0.0_f32, 0);
        for x in -34..=34 {
            for z in -34..=34 {
                // Down onto the surface from above.
                let mut at = Vec3::new(x as f32 * 0.13, 2.5, z as f32 * 0.13);
                for _ in 0..200 {
                    let d = volume.sample_world(at) * voxel;
                    if d < voxel * 0.02 {
                        break;
                    }
                    at.y -= d.max(voxel * 0.1);
                }
                let (Some(a), Some(b)) = (chunked.depths(at), whole.depths(at)) else {
                    continue;
                };
                shut = shut.max((a.0 - b.0).abs());
                convex = convex.max((a.1 - b.1).abs());
                seen += 1;
            }
        }
        assert!(seen > 4000, "{seen} points read");
        assert!(shut < 0.005, "the depth differs by {shut} mm across chunks");
        assert!(convex < 0.02, "the convexity differs by {convex} across chunks");
    }
}
