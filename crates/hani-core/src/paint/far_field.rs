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
//! What the rolling ball asks ([`Closing`]) is a second flood of
//! the same kind: the points where the distance crosses the ball's radius,
//! outside and in, flooded over the lattice, and each node's distance to
//! the nearest of them is how far it is from where the ball's centre can
//! be. Taken to each crossing's own tangent plane in the same way, so that
//! over a plane, where the crossings are a plane, it is exact.

use std::sync::Arc;

use contracts::debug_requires;
use glam::{IVec3, Vec3, Vec4};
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
    /// The box round the voxels from `lo` to `hi`, `voxel` mm apart.
    pub(crate) fn round((lo, hi): (IVec3, IVec3), voxel: f32) -> Self {
        Self { lo: lo.as_vec3() * voxel, hi: hi.as_vec3() * voxel }
    }

    /// The box `by` mm larger every way.
    pub(crate) fn grown(self, by: f32) -> Self {
        Self { lo: self.lo - Vec3::splat(by), hi: self.hi + Vec3::splat(by) }
    }

    pub(crate) fn meets(self, other: Region) -> bool {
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
    /// Each chunk's box, grown.
    boxes: Vec<Region>,
    /// The box round them all.
    all: Region,
    spacing: f32,
    by: f32,
}

impl Zone {
    fn new(chunks: &[IVec3], spacing: f32, by: f32) -> Self {
        let boxes: Vec<Region> =
            chunks.iter().map(|chunk| chunk_box(*chunk, spacing).grown(by)).collect();
        let nothing = Region { lo: Vec3::INFINITY, hi: Vec3::NEG_INFINITY };
        let all = boxes
            .iter()
            .fold(nothing, |all, one| Region { lo: all.lo.min(one.lo), hi: all.hi.max(one.hi) });
        Self { chunks: chunks.iter().copied().collect(), boxes, all, spacing, by }
    }

    /// Whether `test` is true of a chunk's grown box, asked of no fewer than
    /// those that hold something between `lo` and `hi`, millimetres.
    ///
    /// Asked of every brick of the body and of every point of a level. By
    /// the places a chunk could be in alone, which for a margin wider than a
    /// chunk are hundreds, it held the window's thread for 12 to 15 ms at
    /// each new place of a brush of 1 to 2 mm on a ball of 30 mm at 0.15 mm
    /// a voxel (issue 772).
    fn any(&self, lo: Vec3, hi: Vec3, test: impl Fn(Region) -> bool) -> bool {
        if !self.all.meets(Region { lo, hi }) {
            return false;
        }
        let edge = CHUNK_NODES as f32 * self.spacing;
        let a = ((lo - Vec3::splat(self.by)) / edge).floor().as_ivec3() - IVec3::ONE;
        let b = ((hi + Vec3::splat(self.by)) / edge).floor().as_ivec3() + IVec3::ONE;
        let across = (b - a + IVec3::ONE).as_i64vec3();
        if across.x * across.y * across.z >= self.boxes.len() as i64 {
            return self.boxes.iter().any(|grown| test(*grown));
        }
        (a.z..=b.z).any(|z| {
            (a.y..=b.y).any(|y| {
                (a.x..=b.x).any(|x| {
                    let chunk = IVec3::new(x, y, z);
                    self.chunks.contains(&chunk)
                        && test(chunk_box(chunk, self.spacing).grown(self.by))
                })
            })
        })
    }

    fn holds(&self, at: Vec3) -> bool {
        self.any(at, at, |grown| grown.holds(at))
    }

    /// Whether anything between `lo` and `hi` is in it.
    fn meets(&self, lo: Vec3, hi: Vec3) -> bool {
        self.any(lo, hi, |grown| grown.meets(Region { lo, hi }))
    }

    /// Whether every node of `block` is in it.
    fn holds_block(&self, block: IVec3) -> bool {
        let lo = (block * BLOCK).as_vec3() * self.spacing;
        let hi = (block * BLOCK + IVec3::splat(BLOCK - 1)).as_vec3() * self.spacing;
        self.any(lo, hi, |grown| grown.holds(lo) && grown.holds(hi))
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
    /// Of it, no more than `part` says, where it says.
    fn over(volume: &Volume, lattice: Lattice, zone: &Zone, part: Option<&Part>) -> Self {
        let Lattice { spacing, reach, across } = lattice;
        let gather = reach + across + spacing;
        let brick_mm = BRICK_DIM as f32 * volume.voxel_size();
        let seeds = seeds_of(volume, |origin_mm| {
            part.is_none_or(|part| part.points.meets(origin_mm, origin_mm + Vec3::splat(brick_mm)))
                && zone.meets(
                    origin_mm - Vec3::splat(gather),
                    origin_mm + Vec3::splat(brick_mm + gather),
                )
        });
        let band = band_of(lattice);
        let wanted = zone.blocks();
        let blocks = Blocks::of(
            blocks_round(&seeds, spacing, band)
                .into_iter()
                .filter(|block| {
                    part.is_none_or(|part| part.is_within(*block, part.far))
                        && wanted.contains(block)
                        && zone.meets_block(*block)
                })
                .collect(),
        );
        let nearest = flood(&blocks, &seeds, spacing, band, part.map(|part| (part, part.signed)));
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
        Self::over(volume, lattice, &Zone::new(&chunks, spacing, 0.0), None)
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
    (reach + spacing).max((k + 3) as f32 * spacing + small + across + 0.71 * spacing)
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

/// The most chunks one flood works out at once: what bounds the memory a
/// relief takes while it is worked out, whatever the body's size (issue
/// 557). A block flooded holds each node's point and its number twice over,
/// and a chunk has eight blocks and its margin's besides.
///
/// Fewer take less and are slower, as each flood works its margins out again.
/// A ball of 30 mm at 0.1 mm under a rolling ball of 0.5 mm, of which 157 MB
/// is what is kept (measured, `what_a_relief_takes`, twelve threads):
///
/// | chunks a flood | most held | time |
/// |---|---|---|
/// | 512 | 362 MB | 21 s |
/// | 1,024 | 439 MB | 16 s |
/// | 2,048 | 517 MB | 13 s |
/// | 4,096 | 715 MB | 12 s |
/// | all 16,800 | 1,319 MB | 9 s |
const A_FLOOD: usize = 2048;

/// `chunks` of the closing by a ball of `radius_mm` on `lattice`, worked out
/// from `volume`: by one flood where they are few, as a stroke's are, and by
/// one after another of no more than [`A_FLOOD`] chunks each where they are
/// a whole body's. One flood over a ball of 30 mm at 0.1 mm held 1.3 GB
/// while it ran, and the finer the body or the larger the more.
///
/// What a chunk holds is the same to the bit however they are shared out
/// (`floods_shared_out_are_one_flood`): each flood reads the field as far
/// round its chunks as what they hold depends on it.
pub(crate) fn build_chunks(
    volume: &Volume,
    lattice: Lattice,
    radius_mm: f32,
    chunks: &[IVec3],
) -> Vec<(IVec3, ClosingChunk)> {
    crate::tally::rolled(|| chunks.len());
    build_chunks_by(volume, lattice, radius_mm, chunks, A_FLOOD)
}

/// [`build_chunks`], `at_once` chunks a flood.
fn build_chunks_by(
    volume: &Volume,
    lattice: Lattice,
    radius_mm: f32,
    chunks: &[IVec3],
    at_once: usize,
) -> Vec<(IVec3, ClosingChunk)> {
    if chunks.len() <= at_once {
        return flood_chunks(volume, lattice, radius_mm, chunks, None);
    }
    // Most of a body's box is far from its surface, and what is there holds
    // nothing: not flooded, so that each flood has as much to do.
    let asked: FxHashSet<IVec3> = chunks.iter().copied().collect();
    let near = chunks_near_the_surface(volume, lattice, &asked);
    let mut out: Vec<(IVec3, ClosingChunk)> = asked
        .iter()
        .filter(|chunk| !near.contains(chunk))
        .map(|chunk| (*chunk, ClosingChunk::empty()))
        .collect();
    // Neighbours together, so that a flood's chunks share their margins.
    let mut near: Vec<IVec3> = near.into_iter().collect();
    near.sort_unstable_by_key(|chunk| along_a_curve(*chunk));
    for some in near.chunks(at_once) {
        let part = Part::new(volume, lattice, radius_mm, some);
        let round: Vec<IVec3> = part.asked_round(some, &asked);
        out.extend(flood_chunks(volume, lattice, radius_mm, &round, Some((some, &part))));
    }
    out
}

/// What of a flood over many chunks is worked out for a few of them, so that
/// they hold to the bit what the whole flood gives them.
///
/// A jump flood is a sum of steps: what a node holds after it depends on what
/// is within the sum of them ([`flooded`]) and on nothing further. So does
/// each stage of a closing on the one before it, and here they are added up,
/// in nodes past the chunks. The margin of a flood of its own
/// ([`closing_margin`]) is less: it holds every point a node can be nearest
/// to, and a jump flood does not always find the nearest. Flooded with that
/// alone, up to 21 blocks of 278 held another centre than one flood gave
/// them (measured, `floods_shared_out_are_one_flood`).
struct Part {
    /// How far off, in blocks, each block is from the nearest of the
    /// chunks', as far as any stage reads.
    ring: FxHashMap<IVec3, i32>,
    /// How far past the chunks, in nodes, a centre of the ball can matter to
    /// what they hold, and one of the small ball.
    centres: i32,
    small: i32,
    /// The same of the distance to the surface, and of its points.
    signed: i32,
    far: i32,
    /// Round the chunks, as far as a point of the surface matters to them.
    points: Zone,
    /// How far off, in chunks, one asked for can say what is flooded here.
    halo: i32,
}

impl Part {
    fn new(volume: &Volume, lattice: Lattice, radius_mm: f32, some: &[IVec3]) -> Self {
        let Lattice { spacing, reach, across } = lattice;
        let centres = flooded(band_of(lattice));
        // The convexity's stencil reads the small ball's flood past them.
        let small = stencil(radius_mm, spacing) + flooded(small_band_of(lattice, radius_mm));
        // A crossing is given to a node up to one from the start of its
        // edge, and faces as the nodes one past the edge's ends say.
        let signed = centres.max(small) + 3;
        let far = signed + flooded(band_of(lattice));
        let mut ring: FxHashMap<IVec3, i32> = some
            .iter()
            .flat_map(|chunk| (0..CHUNK_SLOTS).map(|slot| *chunk * CHUNK_BLOCKS + unchunk(slot)))
            .map(|block| (block, 0))
            .collect();
        let mut last: Vec<IVec3> = ring.keys().copied().collect();
        for off in 1..=blocks_of(far) {
            let mut next = Vec::new();
            for block in last {
                for way in 0..27 {
                    let beside = block + IVec3::new(way % 3, way / 3 % 3, way / 9) - IVec3::ONE;
                    ring.entry(beside).or_insert_with(|| {
                        next.push(beside);
                        off
                    });
                }
            }
            last = next;
        }
        // A block is flooded where a point's band meets it.
        let points_mm = (blocks_of(far) * BLOCK + band_of(lattice) + 2) as f32 * spacing;
        // Whether a brick's points are gathered is said by a chunk as far
        // off as the zone's margin, what is gathered round it, and the brick.
        let asked_mm = points_mm
            + BRICK_DIM as f32 * volume.voxel_size()
            + closing_margin(lattice, radius_mm)
            + 2.0 * spacing
            + reach
            + across
            + spacing;
        Self {
            ring,
            centres,
            small,
            signed,
            far,
            points: Zone::new(some, spacing, points_mm),
            halo: (asked_mm / (CHUNK_NODES as f32 * spacing)).ceil() as i32 + 1,
        }
    }

    /// Whether a node of `block` is within `nodes` of the chunks.
    fn is_within(&self, block: IVec3, nodes: i32) -> bool {
        self.ring.get(&block).is_some_and(|ring| *ring <= blocks_of(nodes))
    }

    /// Those of `asked` that say what the whole flood is over near `some`.
    fn asked_round(&self, some: &[IVec3], asked: &FxHashSet<IVec3>) -> Vec<IVec3> {
        let mut round: FxHashSet<IVec3> = some.iter().copied().collect();
        // An axis at a time: three short rows for each and not a cube.
        for axis in [IVec3::X, IVec3::Y, IVec3::Z] {
            let along = |at: &IVec3| {
                let at = *at;
                (-self.halo..=self.halo).map(move |n| at + axis * n)
            };
            round = round.iter().flat_map(along).collect();
        }
        round.retain(|chunk| asked.contains(chunk));
        round.into_iter().collect()
    }
}

/// How many blocks off a node `nodes` away can be.
fn blocks_of(nodes: i32) -> i32 {
    (nodes + BLOCK - 1).div_euclid(BLOCK)
}

/// How many nodes away what a node holds after a flood to `band` can come
/// from.
fn flooded(band: i32) -> i32 {
    steps_of(band).iter().sum()
}

/// How many nodes from the surface a flood of it reaches, and a flood of the
/// ball's centres from them.
fn band_of(lattice: Lattice) -> i32 {
    (lattice.reach / lattice.spacing).ceil() as i32 + 1
}

/// The same of the small ball's centres, as far as the convexity's stencil
/// reads.
fn small_band_of(lattice: Lattice, radius_mm: f32) -> i32 {
    let (spacing, small) = (lattice.spacing, SMOOTHING * radius_mm);
    let k = stencil(radius_mm, spacing);
    (((k + 2) as f32 * spacing + small) / spacing).ceil() as i32 + 2
}

/// Those of `asked` near enough the surface that a closing on `lattice` can
/// hold something there: with a block a point of the surface is a band from,
/// as [`Far::over`] floods no others.
fn chunks_near_the_surface(
    volume: &Volume,
    lattice: Lattice,
    asked: &FxHashSet<IVec3>,
) -> FxHashSet<IVec3> {
    let band = band_of(lattice);
    let by = (band + 1) as f32 * lattice.spacing;
    let brick_mm = BRICK_DIM as f32 * volume.voxel_size();
    let near_one_asked = |lo: Vec3| {
        let brick = Region { lo, hi: lo + Vec3::splat(brick_mm) };
        chunks_meeting(brick.grown(by), lattice.spacing).any(|chunk| asked.contains(&chunk))
    };
    bricks_with_points(volume, near_one_asked)
        .par_iter()
        .map_init(crate::apron::ApronBuffer::new, |apron, coord| {
            blocks_round(&seeds_of_brick(volume, *coord, apron), lattice.spacing, band)
                .into_iter()
                .map(|block| block.div_euclid(IVec3::splat(CHUNK_BLOCKS)))
                .filter(|chunk| asked.contains(chunk))
                .collect::<FxHashSet<IVec3>>()
        })
        .flatten_iter()
        .collect()
}

/// A chunk's place along a curve that keeps neighbours near each other: the
/// bits of its three numbers in turn (Morton's order).
fn along_a_curve(chunk: IVec3) -> u128 {
    // From the least there is, so that the sign is in order too.
    let along = chunk.to_array().map(|n| u128::from((n as u32) ^ (1 << 31)));
    (0..32).fold(0, |out, bit| {
        let of = |axis: usize| (along[axis] >> bit & 1) << (3 * bit + axis as u32);
        out | of(0) | of(1) | of(2)
    })
}

/// `chunks` worked out by ONE flood of the surface over all of them and the
/// margin round them, and one of each ball's centres: margins two chunks
/// share are flooded once. A node takes the nearest point there is, or one
/// about as near: a jump flood misses a few, and which it misses
/// depends on what else was flooded, so a chunk worked out with others can
/// hold another centre here and there (see [`Part`]). Each chunk is
/// returned on its own, keeping only the centres its nodes hold.
///
/// With a `part`, only its chunks, which are among `chunks`, and no more of
/// the flood than what they hold depends on: they are then what the flood
/// over all of `chunks` makes of them.
fn flood_chunks(
    volume: &Volume,
    lattice: Lattice,
    radius_mm: f32,
    chunks: &[IVec3],
    part: Option<(&[IVec3], &Part)>,
) -> Vec<(IVec3, ClosingChunk)> {
    if chunks.is_empty() {
        return Vec::new();
    }
    let spacing = lattice.spacing;
    let margin = closing_margin(lattice, radius_mm);
    let region = Zone::new(chunks, spacing, margin);
    let zone = Zone::new(chunks, spacing, margin + 2.0 * spacing);
    let (chunks, part) = part.map_or((chunks, None), |(some, part)| (some, Some(part)));
    let far = Far::over(volume, lattice, &zone, part);
    let across = lattice.across + 0.71 * spacing;
    let k = stencil(radius_mm, spacing);
    let small = SMOOTHING * radius_mm;
    let places: Vec<usize> = (0..far.blocks.order.len())
        .filter(|at| {
            let block = far.blocks.order[*at];
            part.is_none_or(|part| part.is_within(block, part.signed)) && region.meets_block(block)
        })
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
            if part.is_some_and(|part| !part.is_within(block, part.centres.max(part.small))) {
                return false;
            }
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
            .filter(|block| part.is_none_or(|part| part.is_within(*block, part.small)))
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
            .filter(|block| part.is_none_or(|part| part.is_within(*block, part.centres)))
            .filter(|block| {
                let at = far.blocks.index[block] as usize;
                far.signed[at].iter().any(|d| *d >= -2.0 * spacing)
            })
            .collect(),
    );
    let nearest = flood(&local, &outside, spacing, band_of(lattice), part.map(|part| (part, 0)));
    let small_nearest = flood(
        &thin,
        &smoothed,
        spacing,
        small_band_of(lattice, radius_mm),
        part.map(|part| (part, k)),
    );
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
    // The same for the shorter stencil, which reads crests: of the surface as
    // it is by a small ball, closed by one half the small one's size by a
    // larger, and between the two over a band of sizes, so that a brush
    // resized by a hair catches what it did. Closed always, and over two
    // nodes, on a lattice coarser than a lip: over one, what the lattice
    // cannot place of so small a ball is a crest beside a line. And no crests at all by a ball whose lattice is
    // coarser still, or over a voxel too coarse to hold a line.
    let fade = |at: f32, (from, to): (f32, f32)| ((at - from) / (to - from)).clamp(0.0, 1.0);
    let half = (k / 2).max(1);
    let is_coarse = spacing > A_LIP_MM;
    let closed = if is_coarse { 1.0 } else { fade(radius_mm, CLOSED_FROM_MM) };
    let half = if is_coarse { half.max(2).min(k) } else { half };
    let crests = (1.0 - fade(radius_mm, NO_CRESTS_FROM_MM))
        * (1.0 - fade(volume.voxel_size(), NO_CRESTS_FROM_A_VOXEL_OF));
    let crest_over = CREST_OVER + closed * (CREST_OVER_CLOSED - CREST_OVER);
    let finer_mm = 0.5 * small;
    let (finer, finer_nearest) = if closed == 0.0 || crests == 0.0 {
        (Vec::new(), Vec::new())
    } else {
        let finer = level(finer_mm);
        let band = small_band_of(lattice, radius_mm);
        let nearest = flood(&thin, &finer, spacing, band, part.map(|part| (part, k)));
        (finer, nearest)
    };
    let finer_gap = |node: IVec3| -> Option<f32> {
        let (whole, place) = far.blocks.find(node)?;
        let d = far.signed[whole][place];
        if closed == 0.0 || d >= finer_mm {
            return (!d.is_nan()).then_some(-d);
        }
        let (at, index) = thin.find(node)?;
        let held = finer_nearest[at][index];
        (held != NONE).then(|| {
            let shut = distance_to(finer[held as usize], node.as_vec3() * spacing, across);
            (1.0 - closed) * -d + closed * (shut - finer_mm)
        })
    };
    // The sum of the curvatures at a node, over a radius: a gap grows inward,
    // so round a crest its sum is negative.
    let bend = |gap: &dyn Fn(IVec3) -> Option<f32>, node: IVec3, k: i32| -> Option<f32> {
        let here = gap(node)?;
        let mut sum = 0.0;
        for axis in [IVec3::X, IVec3::Y, IVec3::Z] {
            for sign in [1, -1] {
                sum += gap(node + axis * (k * sign))? - here;
            }
        }
        let h = k as f32 * spacing;
        Some(-radius_mm * sum / (h * h))
    };
    chunks
        .par_iter()
        .map(|&chunk| {
            let mut out = ClosingChunk::empty();
            let mut renumbered: FxHashMap<u32, u16> = FxHashMap::default();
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
                let mut shut = [NO_CENTRE; BLOCK_NODES];
                let mut bent = [Bent::NONE; BLOCK_NODES];
                for (index, &held) in nearest[from].iter().enumerate() {
                    let node = block * BLOCK + unlocal(index);
                    if held != NONE {
                        let next = out.outside.len() as u16;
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
                    //
                    // That stencil lands on the next crest of a row closer
                    // than itself, and reads neither as one: a row of tubes
                    // 1.2 mm thick and 0.2 apart read 0.06 under a 4 mm
                    // drybrush. And the lips of a line finer than the small
                    // ball are closed over with it. What a brush pressed on
                    // the surface catches is read by a stencil half as long
                    // as well (`finer_gap`). Not a film's: by it the flank of
                    // a rod is an edge from crest to foot, and a contrast
                    // went from pale to dark with nothing between.
                    let d = far.signed[at][index];
                    if d.abs() <= 2.0 * spacing
                        && let Some(convex) = bend(&gap, node, k)
                    {
                        let crest = if crests == 0.0 { None } else { bend(&finer_gap, node, half) };
                        let crest = crest.map_or(convex, |crest| {
                            convex + crests * (crest - crest_over - convex).max(0.0)
                        });
                        bent[index] = Bent::of(convex, crest);
                    }
                }
                out.slots[slot] = out.shut.len() as u8;
                out.shut.push(shut);
                if bent.iter().any(|bent| *bent != Bent::NONE) {
                    out.bent[slot] = out.convex.len() as u8;
                    out.convex.push(bent);
                }
            }
            // Kept for as long as the relief is: what each grew to beyond
            // what it holds was 29 in the hundred as much again (measured,
            // `what_a_relief_takes`: 277 MB held where 215 were counted).
            out.shut.shrink_to_fit();
            out.convex.shrink_to_fit();
            out.outside.shrink_to_fit();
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
    /// By block of the chunk ([`chunk_slot`]), its place in `shut`, or
    /// [`NO_BLOCK`] for a block far from the surface.
    slots: [u8; CHUNK_SLOTS],
    /// The same in `convex`: [`NO_BLOCK`] too for a block of `shut` with no
    /// node near enough the surface to say, as those further out are.
    bent: [u8; CHUNK_SLOTS],
    /// By node, the place of its ball's centre in `outside`, or
    /// [`NO_CENTRE`].
    shut: Vec<[u16; BLOCK_NODES]>,
    convex: Vec<[Bent; BLOCK_NODES]>,
    outside: Vec<Seed>,
}

/// How convex the surface is at a node, two ways: at the ball's size, and as
/// something pressed on it finds it. Two halves of a word, so that a relief
/// takes no more memory for the second: in steps of 1/4096, up to 8 either
/// way, where one is all a reader tells from more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Bent {
    convex: i16,
    crest: i16,
}

impl Bent {
    /// Nothing says how convex it is here.
    const NONE: Self = Self { convex: i16::MIN, crest: i16::MIN };
    const STEPS: f32 = 4096.0;

    fn of(convex: f32, crest: f32) -> Self {
        let most = f32::from(i16::MAX);
        let steps = |of: f32| (of * Self::STEPS).round().clamp(-most, most) as i16;
        Self { convex: steps(convex), crest: steps(crest) }
    }

    fn read(self) -> Option<(f32, f32)> {
        let of = |steps: i16| f32::from(steps) / Self::STEPS;
        (self != Self::NONE).then(|| (of(self.convex), of(self.crest)))
    }
}

/// No such block is held.
const NO_BLOCK: u8 = u8::MAX;
/// No centre is near enough this node.
const NO_CENTRE: u16 = u16::MAX;
const _: () = assert!(
    CHUNK_SLOTS * BLOCK_NODES < NO_CENTRE as usize && CHUNK_SLOTS < NO_BLOCK as usize,
    "a chunk holds a centre a node at the most, and each has a number"
);

impl ClosingChunk {
    /// One the surface is nowhere near.
    fn empty() -> Self {
        Self {
            slots: [NO_BLOCK; CHUNK_SLOTS],
            bent: [NO_BLOCK; CHUNK_SLOTS],
            shut: Vec::new(),
            convex: Vec::new(),
            outside: Vec::new(),
        }
    }

    fn resident_bytes(&self) -> usize {
        std::mem::size_of_val(&self.shut[..])
            + std::mem::size_of_val(&self.convex[..])
            + std::mem::size_of_val(&self.outside[..])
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
    /// The one every chunk with nothing in it is.
    empty: Arc<ClosingChunk>,
    /// Chunks held but worked out from a field that has changed near them
    /// since: read until they are worked out again, and not counted as
    /// covering anything.
    stale: FxHashSet<IVec3>,
    /// By chunk, held or not, the relief's count of changes to the shape
    /// when the last of them came near it: what is worked out from a field
    /// taken before then is not fresh. Of a chunk not held too, as it may be
    /// one that is being worked out (issue 813).
    changed_at: FxHashMap<IVec3, u64>,
    /// The same count when this was made: which chunks changed before then
    /// is not known here, so that what was sent off before then, for one of
    /// this ball that was let go, is not fresh.
    made_at: u64,
}

impl Closing {
    /// Nothing worked out yet, after `changes` changes to the shape.
    pub(crate) fn new(lattice: Lattice, radius_mm: f32, changes: u64) -> Self {
        Self {
            lattice,
            radius: radius_mm,
            // The point a node holds is up to seven tenths of a cell across
            // from it, and the node up to the cell's half diagonal from
            // where the depth is read.
            across: lattice.across + 0.71 * lattice.spacing,
            chunks: FxHashMap::default(),
            empty: Arc::new(ClosingChunk::empty()),
            stale: FxHashSet::default(),
            changed_at: FxHashMap::default(),
            made_at: changes,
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

    /// Whether `chunk` is worked out, and fresh.
    #[cfg(test)]
    pub(crate) fn holds_fresh(&self, chunk: IVec3) -> bool {
        self.chunks.contains_key(&chunk) && !self.stale.contains(&chunk)
    }

    /// Whether every node in `region` is worked out, and fresh.
    pub(crate) fn covers(&self, region: Region) -> bool {
        self.missing(region).next().is_none()
    }

    /// File chunks worked out from the field as it was after `since` changes
    /// to the shape. One the shape has changed near since is filed stale, to
    /// be read until it is worked out again; or let go, if it was worked out
    /// again already.
    pub(crate) fn file(&mut self, chunks: Vec<(IVec3, ClosingChunk)>, since: u64) {
        for (chunk, data) in chunks {
            let changed_at = self.changed_at.get(&chunk).map_or(self.made_at, |at| *at);
            if changed_at <= since {
                self.stale.remove(&chunk);
            } else if self.chunks.contains_key(&chunk) && !self.stale.contains(&chunk) {
                continue;
            } else {
                self.stale.insert(chunk);
            }
            // Most of the box round a body is far from its surface.
            let data = if data.shut.is_empty() { self.empty.clone() } else { Arc::new(data) };
            self.chunks.insert(chunk, data);
        }
    }

    /// The shape changed in `changed`, the `at`th change to it: every chunk
    /// held whose nodes can have changed with it is kept to be read until
    /// worked out again.
    #[debug_requires(at > self.made_at, "each change has a number of its own")]
    pub(crate) fn invalidate(&mut self, changed: &[Region], at: u64) {
        let by = influence(self.lattice, self.radius);
        let near: FxHashSet<IVec3> = changed
            .iter()
            .flat_map(|region| chunks_meeting(region.grown(by), self.lattice.spacing))
            .collect();
        for chunk in near {
            if self.chunks.contains_key(&chunk) {
                self.stale.insert(chunk);
            }
            self.changed_at.insert(chunk, at);
        }
    }

    /// The chunks held stale.
    pub(crate) fn stale_chunks(&self) -> Vec<IVec3> {
        let mut out: Vec<IVec3> = self.stale.iter().copied().collect();
        out.sort_unstable_by_key(|c| (c.z, c.y, c.x));
        out
    }

    /// The depth under the ball at `at_mm`, millimetres, nought or more, and
    /// unclamped the convexity there and how much of a crest it is ([`Bent`]);
    /// `None` where no chunk round it is held.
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
        let (mut convex, mut crest, mut convex_weight) = (0.0_f32, 0.0_f32, 0.0_f32);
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
            let slot = chunk_slot(block);
            let at = data.slots[slot];
            if at == NO_BLOCK {
                continue;
            }
            let index = local(in_chunk - block * BLOCK);
            let weight = (if offset.x == 1 { f.x } else { 1.0 - f.x })
                * (if offset.y == 1 { f.y } else { 1.0 - f.y })
                * (if offset.z == 1 { f.z } else { 1.0 - f.z });
            let held = data.shut[at as usize][index];
            if held != NO_CENTRE {
                // The node's own distance to its centre, carried half way to
                // the point along the centre's normal: exact on a plane
                // however far across the centre lies, which the distance from
                // the point itself is not (it read a tilted flat 0.045 mm
                // shut).
                //
                // Half way, because blended over the cell the distances as
                // they are read a curve too shallow, and carried the whole
                // way too deep by as much: half the curvature times the
                // square of the spacing times f (1 - f), either side. Their
                // mean is right to the second order (arithmetic). Carried
                // the whole way, a dome of 6 mm under a ball of 4 read up to
                // 0.079 mm deep where nought is true, and a large sponge
                // left holes in it (issue 240).
                let seed = data.outside[held as usize];
                let node = node.as_vec3() * spacing;
                let reading =
                    distance_to(seed, node, self.across) - 0.5 * seed.normal.dot(at_mm - node);
                gap += weight * reading;
                gap_weight += weight;
            }
            let bent = data.bent[slot];
            if bent != NO_BLOCK
                && let Some((at_its_size, pressed)) = data.convex[bent as usize][index].read()
            {
                convex += weight * at_its_size;
                crest += weight * pressed;
                convex_weight += weight;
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
        let (convex, crest) = if convex_weight > 1e-6 {
            (convex / convex_weight, crest / convex_weight)
        } else {
            (0.0, 0.0)
        };
        Some((shut, convex, crest))
    }

    /// Bytes its nodes and points hold.
    pub(crate) fn resident_bytes(&self) -> usize {
        self.chunks.values().map(|chunk| chunk.resident_bytes()).sum()
    }
}

/// The share of a ball's radius the convexity's own ball is: what it closes
/// over (fine lines, the gaps between close forms) is not read as convex or
/// as a hollow.
const SMOOTHING: f32 = 0.25;

/// How coarse a lattice may be, millimetres, and still read crests of the
/// surface as it is: the lip of a line stands up at least a node off it.
const A_LIP_MM: f32 = 0.25;

/// The balls between which the surface goes from read as it is to read closed,
/// millimetres.
const CLOSED_FROM_MM: (f32, f32) = (1.0, 1.4);

/// The balls between which the crests' own reading goes, millimetres. By a
/// larger one the closing ball is lost between the nodes and a line's floor
/// comes through: a drybrush of 8 mm painted the flat up to a millimetre off
/// a line (the review of pull request 897).
const NO_CRESTS_FROM_MM: (f32, f32) = (2.5, 3.2);

/// The voxels between which it goes too, millimetres. A line 0.15 mm wide is
/// no whole line in a coarser field, and its broken floor reads as crests: up
/// to 1.00 on the flat 0.4 mm off it at a voxel of 0.25, where the convexity
/// reads 0.35 and less by balls of 1.1 to 1.7 mm (measured).
const NO_CRESTS_FROM_A_VOXEL_OF: (f32, f32) = (0.15, 0.2);

/// How much more convex a crest has to read by the short stencil than by the
/// long one to count: on a form broad enough for the long one they say the
/// same, and the short one's reading is the rougher: at a half, the flat off a
/// close row on a tilted slab read 0.46 by a ball of 1 mm, and at this 0.40.
const CREST_OVER: f32 = 0.8;

/// The same where the short stencil reads the surface closed: less, as it is
/// then longer and what it reads the smoother.
const CREST_OVER_CLOSED: f32 = 0.5;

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
    // By the blocks its band spans, which hundreds of points share, most of
    // them one after another.
    let spans: FxHashSet<[IVec3; 2]> = seeds
        .par_chunks(4096)
        .flat_map_iter(|seeds| {
            let mut spans = FxHashSet::default();
            let mut last = None;
            for seed in seeds {
                let node = nearest_node(seed.at, spacing);
                let span = [node - IVec3::splat(band), node + IVec3::splat(band)]
                    .map(|corner| corner >> BLOCK.ilog2());
                if last != Some(span) {
                    last = Some(span);
                    spans.insert(span);
                }
            }
            spans
        })
        .collect();
    let mut all = FxHashSet::default();
    for [lo, hi] in spans {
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

/// The node nearest `at`: as [`Vec3::round`], half a node away from nought,
/// which is a call of the maths library for each number and was some
/// milliseconds of a flood's.
#[inline]
fn nearest_node(at: Vec3, spacing: f32) -> IVec3 {
    let along = |at: f32| {
        // What is cut off is exact, being less than a node of a number a
        // node can have.
        let whole = at as i32;
        let past = at - whole as f32;
        whole + i32::from(past >= 0.5) - i32::from(past <= -0.5)
    };
    let at = at / spacing;
    IVec3::new(along(at.x), along(at.y), along(at.z))
}

/// The steps [`flood`] takes to a band of `band` nodes, one after another.
fn steps_of(band: i32) -> Vec<i32> {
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
    // flooded with it, so that a chunk reads the same whichever chunks it
    // was worked out with: a closing worked out a stamp at a time read the
    // same as one worked out at once on the shape of
    // `chunks_meet_without_a_seam`, with this pass, with two more (at two
    // and one) and with none. The two more cost a third of the flood. On
    // other shapes a node in some thousands holds another centre, about as
    // near, and `Part` is how a whole body's floods are kept from it.
    steps.push(1);
    steps
}

/// Each node of `blocks`, at `spacing` mm, given the nearest of `seeds` by
/// jump flooding: each seed to the node nearest it, then each node keeps
/// the nearest point it or any node a step away holds, the step halving
/// each pass from the largest power of two within `band` (and no more than
/// a block), and a last pass at one to mend what the long steps got wrong.
///
/// With a `part` and a number of nodes, only what is held that near the
/// part's chunks is true: a pass leaves out the blocks no later one can
/// carry anything from to there. Without that, and with every chunk of the
/// box shared out where now only those near the surface are, a body flooded
/// by 1,024 chunks took twice as long (31 s and 16, measured, issue 557).
fn flood(
    blocks: &Blocks,
    seeds: &[Seed],
    spacing: f32,
    band: i32,
    part: Option<(&Part, i32)>,
) -> Vec<[u32; BLOCK_NODES]> {
    let mut nearest = vec![Held::NOTHING; blocks.order.len()];
    // Each point to the node nearest it. (To all eight of its cell, tried
    // so that a coarse lattice loses no point by a sharp edge, it read the
    // lip of a trench right and its floor and its mirror image no better.)
    let mut found = (IVec3::MAX, None);
    for (index, seed) in seeds.iter().enumerate() {
        let node = nearest_node(seed.at, spacing);
        // Points come a brick at a time, so most are in the last one's block.
        let block = IVec3::new(node.x >> 3, node.y >> 3, node.z >> 3);
        if found.0 != block {
            found = (block, blocks.index.get(&block));
        }
        let Some(&at) = found.1 else {
            continue;
        };
        let (held, slot) = (&mut nearest[at as usize], local(node & IVec3::splat(BLOCK - 1)));
        let here = node.as_vec3() * spacing;
        // Of two as near, the one already there, whose number is lower.
        if here.distance_squared(seed.at) < here.distance_squared(held.at(slot)) {
            held.take(slot, index as u32, seed.at);
        }
    }
    let mut left = flooded(band);
    for step in steps_of(band) {
        left -= step;
        let read = |block: IVec3| part.is_none_or(|(part, by)| part.is_within(block, by + left));
        // A block nothing has reached gives its neighbours nothing.
        let reached: Vec<bool> = nearest.iter().map(Held::any).collect();
        nearest = (0..blocks.order.len())
            .into_par_iter()
            .map_init(Around::default, |round, at| {
                if !read(blocks.order[at]) {
                    return Held::NOTHING;
                }
                flood_block(blocks, at, &nearest, &reached, spacing, step, round)
            })
            .collect();
    }
    nearest.iter().map(Held::numbers).collect()
}

/// The point each node of some holds: where it is, infinitely far off for
/// none, and its number as [`order_of`] has it. The places are kept by the
/// node and not looked up among the points, so that a row is measured
/// together: a look-up for each node and way was most of what a flood cost
/// (issue 772).
#[derive(Clone)]
struct Held<const NODES: usize = BLOCK_NODES> {
    x: [f32; NODES],
    y: [f32; NODES],
    z: [f32; NODES],
    order: [f32; NODES],
}

/// The number of a point as a float that is less where the number is, so
/// that four are compared at once as the distances are: the bits of a
/// positive float are in the order of the floats. From the least that is
/// not subnormal, and infinity for [`NONE`].
fn order_of(number: u32) -> f32 {
    debug_assert!(number < f32::INFINITY.to_bits() - f32::MIN_POSITIVE.to_bits());
    f32::from_bits(number + f32::MIN_POSITIVE.to_bits())
}

/// The number [`order_of`] was made from.
fn number_of(order: f32) -> u32 {
    if order == f32::INFINITY { NONE } else { order.to_bits() - f32::MIN_POSITIVE.to_bits() }
}

impl<const NODES: usize> Held<NODES> {
    const NOTHING: Self = Self {
        x: [f32::INFINITY; NODES],
        y: [f32::INFINITY; NODES],
        z: [f32::INFINITY; NODES],
        order: [f32::INFINITY; NODES],
    };

    fn at(&self, slot: usize) -> Vec3 {
        Vec3::new(self.x[slot], self.y[slot], self.z[slot])
    }

    fn take(&mut self, slot: usize, number: u32, at: Vec3) {
        [self.x[slot], self.y[slot], self.z[slot]] = at.to_array();
        self.order[slot] = order_of(number);
    }

    fn any(&self) -> bool {
        self.order.iter().any(|order| *order != f32::INFINITY)
    }

    fn numbers(&self) -> [u32; NODES] {
        self.order.map(number_of)
    }

    /// What the four nodes from `from` on hold.
    #[inline(always)]
    fn four(&self, from: usize) -> Four {
        let four = |of: &[f32; NODES]| Vec4::from_slice(&of[from..from + 4]);
        Four { x: four(&self.x), y: four(&self.y), z: four(&self.z), order: four(&self.order) }
    }

    #[inline(always)]
    fn put_four(&mut self, from: usize, four: Four) {
        four.x.write_to_slice(&mut self.x[from..from + 4]);
        four.y.write_to_slice(&mut self.y[from..from + 4]);
        four.z.write_to_slice(&mut self.z[from..from + 4]);
        four.order.write_to_slice(&mut self.order[from..from + 4]);
    }
}

/// What four nodes in a row hold.
#[derive(Clone, Copy)]
struct Four {
    x: Vec4,
    y: Vec4,
    z: Vec4,
    order: Vec4,
}

impl Four {
    const NOTHING: Self =
        Self { x: Vec4::INFINITY, y: Vec4::INFINITY, z: Vec4::INFINITY, order: Vec4::INFINITY };
}

/// Four nodes in a row being asked: where they are, the nearest found, and
/// how far off it is, squared.
struct Asking {
    x: Vec4,
    y: Vec4,
    z: Vec4,
    best: Four,
    gaps: Vec4,
}

impl Asking {
    /// Each takes what the node of `there` holds if it is nearer than what
    /// it has, or as near and of a lower number.
    #[inline(always)]
    fn take_nearer(&mut self, there: Four) {
        let (dx, dy, dz) = (self.x - there.x, self.y - there.y, self.z - there.z);
        let gaps = dx * dx + dy * dy + dz * dz;
        let nearer =
            gaps.cmplt(self.gaps) | (gaps.cmpeq(self.gaps) & there.order.cmplt(self.best.order));
        let best = &mut self.best;
        best.x = Vec4::select(nearer, there.x, best.x);
        best.y = Vec4::select(nearer, there.y, best.y);
        best.z = Vec4::select(nearer, there.z, best.z);
        best.order = Vec4::select(nearer, there.order, best.order);
        self.gaps = Vec4::select(nearer, gaps, self.gaps);
    }
}

/// How far round a block [`Around`] holds: the longest step short of a
/// whole block.
const REACH: i32 = BLOCK / 2;
const SIDE: usize = (BLOCK + 2 * REACH) as usize;

/// What the nodes of a block and those up to [`REACH`] round it hold, in one
/// piece, so that any four in a row are read straight out of it.
struct Around(Box<Held<{ SIDE * SIDE * SIDE }>>);

impl Default for Around {
    fn default() -> Self {
        Self(Box::new(Held::NOTHING))
    }
}

impl Around {
    /// Where the node `at` from the block's first is.
    #[inline(always)]
    fn index(at: IVec3) -> usize {
        let at = at + IVec3::splat(REACH);
        at.x as usize + SIDE * (at.y as usize + SIDE * at.z as usize)
    }

    /// Take in the nodes up to `step` round a block, from it and the blocks
    /// round it, as `holding` gives them by their place from it.
    fn gather<'a>(&mut self, step: i32, holding: impl Fn(IVec3) -> Option<&'a Held>) {
        let whole = &mut *self.0;
        for way in 0..27 {
            let side = IVec3::new(way % 3, way / 3 % 3, way / 9) - IVec3::ONE;
            let lo = (side * BLOCK).max(IVec3::splat(-step));
            let hi = (side * BLOCK + IVec3::splat(BLOCK)).min(IVec3::splat(BLOCK + step));
            let held = holding(side);
            let long = (hi.x - lo.x) as usize;
            for z in lo.z..hi.z {
                for y in lo.y..hi.y {
                    let to = Self::index(IVec3::new(lo.x, y, z));
                    let to = to..to + long;
                    let Some(held) = held else {
                        whole.x[to.clone()].fill(f32::INFINITY);
                        whole.order[to].fill(f32::INFINITY);
                        continue;
                    };
                    let from = local(IVec3::new(lo.x & 7, y & 7, z & 7));
                    let from = from..from + long;
                    whole.x[to.clone()].copy_from_slice(&held.x[from.clone()]);
                    whole.y[to.clone()].copy_from_slice(&held.y[from.clone()]);
                    whole.z[to.clone()].copy_from_slice(&held.z[from.clone()]);
                    whole.order[to].copy_from_slice(&held.order[from]);
                }
            }
        }
    }
}

/// Block `at` after one pass of [`flood`]: each node the nearest of what it
/// and the 26 nodes `step` away from it held, and of two as near the one of
/// the lower number, so that the order they are looked at in says nothing.
///
/// Four nodes in a row at a time, all the ways out of them one after
/// another, measured together.
fn flood_block(
    blocks: &Blocks,
    at: usize,
    nearest: &[Held],
    reached: &[bool],
    spacing: f32,
    step: i32,
    round: &mut Around,
) -> Held {
    let around = &blocks.around[at];
    let mut out = nearest[at].clone();
    if !around.iter().any(|block| *block != NONE && reached[*block as usize]) {
        return out;
    }
    let holding = |side: IVec3| {
        let block = around[((side.x + 1) + (side.y + 1) * 3 + (side.z + 1) * 9) as usize];
        (block != NONE && reached[block as usize]).then(|| &nearest[block as usize])
    };
    let sides: [IVec3; 27] =
        std::array::from_fn(|way| IVec3::new(way as i32 % 3, way as i32 / 3 % 3, way as i32 / 9))
            .map(|way| way - IVec3::ONE);
    // A step of a whole block lands on the same row of the block beside; a
    // shorter one may part between two, and is read from one piece.
    let mut beside: Vec<&Held> = Vec::new();
    let mut ways = [0_isize; 27];
    if step == BLOCK {
        beside.extend(sides.iter().filter_map(|side| holding(*side)));
    } else {
        debug_assert!(step <= REACH, "a step of {step} is further than is gathered");
        round.gather(step, holding);
        let here = Around::index(IVec3::ZERO) as isize;
        ways = sides.map(|side| Around::index(side * step) as isize - here);
    }
    let origin = blocks.order[at] * BLOCK;
    for from in (0..BLOCK_NODES).step_by(4) {
        let within = unlocal(from);
        let node = origin + within;
        let along = [0, 1, 2, 3].map(|along| (node.x + along) as f32);
        let mut asking = Asking {
            x: Vec4::from_array(along) * spacing,
            y: Vec4::splat(node.y as f32 * spacing),
            z: Vec4::splat(node.z as f32 * spacing),
            best: Four::NOTHING,
            gaps: Vec4::INFINITY,
        };
        if step == BLOCK {
            for held in &beside {
                asking.take_nearer(held.four(from));
            }
        } else {
            let here = Around::index(within) as isize;
            for way in ways {
                asking.take_nearer(round.0.four((here + way) as usize));
            }
        }
        out.put_four(from, asking.best);
    }
    out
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

/// The bricks of `volume` a point of its surface can be in, in a fixed
/// order: those `keep` is true of, given the corner of each in mm.
fn bricks_with_points(volume: &Volume, keep: impl Fn(Vec3) -> bool) -> Vec<BrickCoord> {
    let mut coords: Vec<_> = volume
        .brick_coords()
        .filter(|coord| matches!(volume.brick(*coord), Some(Brick::Dense(_))))
        .filter(|coord| keep(coord.origin().as_vec3() * volume.voxel_size()))
        .collect();
    coords.sort_unstable_by_key(|coord| (coord.0.z, coord.0.y, coord.0.x));
    coords
}

/// The point of the surface each voxel of the field within a voxel of it
/// is nearest, and the way the surface faces there: a brick at a time,
/// from the brick and the voxel round it.
///
/// Only the bricks `keep` is true of, given the corner of each in mm.
fn seeds_of(volume: &Volume, keep: impl Fn(Vec3) -> bool) -> Vec<Seed> {
    bricks_with_points(volume, keep)
        .par_iter()
        .map_init(crate::apron::ApronBuffer::new, |apron, coord| {
            seeds_of_brick(volume, *coord, apron)
        })
        .flatten()
        .collect()
}

/// [`seeds_of`], of brick `coord` alone.
fn seeds_of_brick(
    volume: &Volume,
    coord: BrickCoord,
    apron: &mut crate::apron::ApronBuffer,
) -> Vec<Seed> {
    let voxel = volume.voxel_size();
    volume.gather_apron(coord, apron);
    let origin = coord.origin();
    let dim = BRICK_DIM as i32;
    let at = |p: IVec3| apron.get((p.x + 1) as usize, (p.y + 1) as usize, (p.z + 1) as usize);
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

    /// Issue 240: between two rods joined softly, a voxel in the air can
    /// hold a stored value near nought with no surface near it. The test a
    /// seed passes (its step lands within a tenth of a voxel of nought)
    /// keeps every one of them out: over gaps from one voxel to three in
    /// twentieths, every seed is within a voxel of a place the mesher's
    /// surface crosses a lattice edge. Measured with the seeding as it is,
    /// so the far field needed no change for the ghosts.
    #[test]
    fn no_seed_is_a_ghost_of_a_soft_join() {
        for gap in (0..=40).map(|step| 1.0 + step as f32 * 0.05) {
            let volume = crate::surface::soft_rods(gap, 3.0);
            let seeds = seeds_of(&volume, |_| true);
            assert!(seeds.len() > 1000, "{} seeds at a gap of {gap}", seeds.len());
            for seed in seeds {
                assert!(volume.near_a_crossing(seed.at), "a seed at {} is a ghost", seed.at);
            }
        }
    }

    /// A pass of the flood is the rule it states, node by node: the nearest
    /// of what the node and the 26 a step away held, the lower number of
    /// two as near, over blocks with gaps between them, at every step the
    /// flood takes.
    #[test]
    fn a_pass_of_the_flood_keeps_the_nearest_a_step_away() {
        let mut noise = crate::testing::Noise::seeded(5);
        let order = (0..27)
            .filter(|at| at % 5 != 2)
            .map(|at| IVec3::new(at % 3, at / 3 % 3, at / 9) - IVec3::ONE)
            .collect();
        let blocks = Blocks::of(order);
        let spacing = 0.5;
        // On the nodes themselves, so that many are as near as each other.
        let places: Vec<Vec3> = (0..200)
            .map(|_| Vec3::from_array(std::array::from_fn(|_| noise.below(24) as f32 - 8.0)))
            .map(|node| node * spacing)
            .collect();
        for step in [8, 4, 2, 1] {
            // One block in six holds nothing.
            let numbers: Vec<[u32; BLOCK_NODES]> = (0..blocks.order.len())
                .map(|at| {
                    std::array::from_fn(|_| match noise.below(4) {
                        0 if at % 6 != 0 => noise.below(places.len()) as u32,
                        _ => NONE,
                    })
                })
                .collect();
            let nearest: Vec<Held> = numbers
                .iter()
                .map(|numbers| {
                    let mut held = Held::NOTHING;
                    for (slot, number) in numbers.iter().enumerate() {
                        if *number != NONE {
                            held.take(slot, *number, places[*number as usize]);
                        }
                    }
                    assert_eq!(held.numbers(), *numbers, "a number is kept as it was");
                    held
                })
                .collect();
            let reached: Vec<bool> = nearest.iter().map(Held::any).collect();
            assert!(reached.contains(&false) && reached.contains(&true));
            // One piece for them all, as a thread keeps it from block to
            // block: what the last left in it is not read.
            let mut round = Around::default();
            for at in 0..blocks.order.len() {
                let now = flood_block(&blocks, at, &nearest, &reached, spacing, step, &mut round);
                for (index, number) in now.numbers().into_iter().enumerate() {
                    let within = unlocal(index);
                    let here = (blocks.order[at] * BLOCK + within).as_vec3() * spacing;
                    let rule = (0..27)
                        .map(|way| IVec3::new(way % 3, way / 3 % 3, way / 9) - IVec3::ONE)
                        .filter_map(|way| blocks.step(at, within, way * step))
                        .map(|(block, other)| numbers[block][other])
                        .filter(|held| *held != NONE)
                        .min_by(|one, other| {
                            let gap = |held: u32| here.distance_squared(places[held as usize]);
                            gap(*one).total_cmp(&gap(*other)).then(one.cmp(other))
                        })
                        .unwrap_or(NONE);
                    assert_eq!(number, rule, "step {step}, block {at}, {within}");
                    if rule != NONE {
                        assert_eq!(now.at(index), places[rule as usize], "where {rule} is");
                    }
                }
            }
        }
    }

    /// Of two points as near a node as each other the first has it, from the
    /// moment they are put on nodes: the other is on no node after that, and
    /// so is nowhere in the flood.
    #[test]
    fn a_node_between_two_points_is_given_the_first() {
        let blocks = Blocks::of(vec![IVec3::ZERO]);
        let (spacing, node) = (0.5, IVec3::splat(3));
        for off in Vec3::AXES.map(|axis| axis * 0.125) {
            let seeds =
                [off, -off].map(|off| Seed { at: node.as_vec3() * spacing + off, normal: Vec3::X });
            let nearest = flood(&blocks, &seeds, spacing, 8, None);
            assert!(nearest[0].iter().all(|number| *number == 0), "{off}: {nearest:?}");
        }
    }

    /// Points are told apart by their number however many there are: past
    /// 2^24, where a number is no longer a float of its own, too. A ball of
    /// 41 mm at a voxel of 0.05 has as many (arithmetic).
    #[test]
    fn a_point_s_number_is_kept_however_many_there_are() {
        for most in [0, 1 << 23, 1 << 24, 1 << 25, 1 << 30] {
            for number in most..most + 5 {
                assert_eq!(number_of(order_of(number)), number);
                assert!(order_of(number) < order_of(number + 1), "{number} and the next");
            }
        }
        assert_eq!(number_of(f32::INFINITY), NONE);
    }

    /// A chunk's margin is asked the same whichever way it is asked: of the
    /// chunks themselves, or of the places one could be in.
    #[test]
    fn a_zone_is_asked_the_same_of_few_chunks_and_of_many() {
        let spacing = 0.5;
        let mut noise = crate::testing::Noise::seeded(9);
        // By a margin less than a chunk, and by one of several chunks.
        for by in [1.0, 20.0] {
            for count in [1, 3, 400] {
                let place = |noise: &mut crate::testing::Noise, across: usize| {
                    IVec3::from_array(std::array::from_fn(|_| {
                        noise.below(across) as i32 - across as i32 / 2
                    }))
                };
                let chunks: Vec<IVec3> = (0..count).map(|_| place(&mut noise, 24)).collect();
                let zone = Zone::new(&chunks, spacing, by);
                let boxes = || chunks.iter().map(|chunk| chunk_box(*chunk, spacing).grown(by));
                let (mut inside, mut outside) = (0, 0);
                for _ in 0..2000 {
                    // Within some blocks of one of them, in or out.
                    let near = chunks[noise.below(chunks.len())] * (CHUNK_NODES / BLOCK);
                    let block = near + place(&mut noise, if by > 8.0 { 24 } else { 6 });
                    let lo = (block * BLOCK).as_vec3() * spacing;
                    let hi = (block * BLOCK + IVec3::splat(BLOCK - 1)).as_vec3() * spacing;
                    let at = lo.lerp(hi, 0.3);
                    let holds = boxes().any(|one| one.holds(at));
                    assert_eq!(zone.holds(at), holds, "{count} chunks grown {by}, at {at}");
                    let meets = boxes().any(|one| one.meets(Region { lo, hi }));
                    assert_eq!(zone.meets(lo, hi), meets, "{count} grown {by}, {lo} to {hi}");
                    let whole = boxes().any(|one| one.holds(lo) && one.holds(hi));
                    assert_eq!(zone.holds_block(block), whole, "{count} grown {by}, {block}");
                    *if meets { &mut inside } else { &mut outside } += 1;
                }
                assert!(inside > 0 && outside > 0, "{inside} in and {outside} out");
            }
        }
    }

    /// The nearest node is [`Vec3::round`]'s, halves and either side of
    /// nought among them.
    #[test]
    fn the_nearest_node_is_the_rounded_place() {
        for spacing in [0.5, 0.375, 1.0] {
            for step in -4000..4000 {
                let at = step as f32 * 0.0625 * spacing;
                for at in [at, at.next_down(), at.next_up()] {
                    let at = Vec3::new(at, -at, at + 0.3);
                    let rule = (at / spacing).round().as_ivec3();
                    assert_eq!(nearest_node(at, spacing), rule, "{at} by {spacing}");
                }
            }
        }
    }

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

    /// A chunk is filed as fresh as the shape it was worked out from: from
    /// before a change it is stale, whether one was held when the shape
    /// changed or not, and never lies over one worked out since (issue 813).
    #[test]
    fn a_chunk_is_filed_as_fresh_as_what_it_was_worked_out_from() {
        let lattice = Lattice::new(0.125, 0.25, 1.0 + 1.5 * 0.25);
        let read = |radius: f32| {
            let mut volume = Volume::new(0.125);
            volume.seed_sphere(Vec3::ZERO, radius);
            volume.take_dirty(&mut Vec::new());
            build_chunks(&volume, lattice, 1.0, &[IVec3::ZERO])
        };
        let here = Region { lo: Vec3::splat(0.1), hi: Vec3::splat(0.2) };
        let mut closing = Closing::new(lattice, 1.0, 0);
        // Nothing is held yet when the shape changes the first time.
        closing.invalidate(&[here], 1);
        closing.file(read(1.0), 0);
        assert_eq!(closing.stale_chunks(), [IVec3::ZERO], "from before the change");
        closing.file(read(2.0), 1);
        assert!(closing.stale_chunks().is_empty(), "from after it");
        let kept = closing.chunks[&IVec3::ZERO].clone();
        closing.file(read(1.0), 0);
        assert!(closing.stale_chunks().is_empty(), "a late one made a fresh one stale");
        assert!(Arc::ptr_eq(&kept, &closing.chunks[&IVec3::ZERO]), "a late one over a fresh one");
        // A ball first asked for after the change knows of none before it.
        let mut later = Closing::new(lattice, 1.0, 1);
        later.file(read(2.0), 0);
        assert_eq!(later.stale_chunks(), [IVec3::ZERO], "older than the ball's first asking");
    }

    /// How many blocks of `one` and `other`, the same chunks worked out two
    /// ways, differ in a bit.
    fn blocks_that_differ(
        one: &[(IVec3, ClosingChunk)],
        other: &[(IVec3, ClosingChunk)],
    ) -> (usize, usize) {
        let bits = |seed: &Seed| [seed.at, seed.normal].map(|v| v.to_array().map(f32::to_bits));
        let other: FxHashMap<IVec3, &ClosingChunk> =
            other.iter().map(|(chunk, data)| (*chunk, data)).collect();
        assert_eq!(one.len(), other.len(), "a chunk is missing, or is there twice");
        let (mut differ, mut blocks) = (0, 0);
        for (chunk, a) in one {
            let b = other[chunk];
            for slot in 0..CHUNK_SLOTS {
                let read = |of: &ClosingChunk| {
                    (of.slots[slot] != NO_BLOCK).then(|| {
                        let centres: Vec<_> = of.shut[of.slots[slot] as usize]
                            .iter()
                            .map(|n| (*n != NO_CENTRE).then(|| bits(&of.outside[*n as usize])))
                            .collect();
                        let convex = (of.bent[slot] != NO_BLOCK)
                            .then(|| of.convex[of.bent[slot] as usize].to_vec());
                        (centres, convex)
                    })
                };
                blocks += usize::from(a.slots[slot] != NO_BLOCK);
                differ += usize::from(read(a) != read(b));
            }
        }
        (differ, blocks)
    }

    /// Issue 557: a body's relief is worked out by many floods, each of a
    /// few chunks, so that what it takes does not grow with the body. Every
    /// chunk is what one flood over all of them makes of it, to the bit: no
    /// seam, and nothing that depends on how they were shared out.
    #[test]
    fn floods_shared_out_are_one_flood() {
        let voxel = 0.25;
        type Shape = fn(Vec3) -> f32;
        // Each at the radii its chunks differed at with the margin alone.
        let shapes: [(&str, Shape, &[f32]); 3] = [
            ("a ball", |p| p.length() - 5.0, &[1.4]),
            (
                "a bumpy ball",
                |p| {
                    let bumps = (3.1 * p.x).sin() * (2.7 * p.y).cos() * (3.3 * p.z).sin();
                    p.length() - 4.5 - 0.35 * bumps
                },
                &[0.6],
            ),
            (
                "a box",
                |p| {
                    let q = p.abs() - Vec3::new(5.0, 3.0, 4.0);
                    q.max(Vec3::ZERO).length() + q.max_element().min(0.0)
                },
                &[2.5],
            ),
        ];
        for (name, shape, radii) in shapes {
            let mut volume = Volume::new(voxel);
            volume.edit_box(Vec3::splat(-7.0), Vec3::splat(7.0), |p, _| {
                (shape(p) / voxel).clamp(INSIDE, OUTSIDE)
            });
            for &radius in radii {
                let lattice = crate::paint::ball::lattice_of(voxel, radius);
                let all = volume_box(&volume).expect("a body");
                let chunks: Vec<IVec3> = chunks_meeting(all, lattice.spacing).collect();
                let one = flood_chunks(&volume, lattice, radius, &chunks, None);
                for at_once in [3, 40] {
                    let many = build_chunks_by(&volume, lattice, radius, &chunks, at_once);
                    let (differ, blocks) = blocks_that_differ(&one, &many);
                    assert_eq!(
                        (differ, blocks > 0),
                        (0, true),
                        "{name} under a ball of {radius} mm, {at_once} chunks a flood: {differ} \
                         of {blocks} blocks are not what one flood makes of them"
                    );
                }
            }
        }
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
            let mut closing = Closing::new(lattice, radius, 0);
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
                convex = convex.max((a.1 - b.1).abs()).max((a.2 - b.2).abs());
                seen += 1;
            }
        }
        assert!(seen > 4000, "{seen} points read");
        assert!(shut < 0.005, "the depth differs by {shut} mm across chunks");
        assert!(convex < 0.02, "the convexity differs by {convex} across chunks");
    }
}
