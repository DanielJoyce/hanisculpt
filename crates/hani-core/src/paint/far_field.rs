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
    /// The field's voxel, millimetres: the tops are kept a voxel apart.
    voxel: f32,
}

impl Lattice {
    pub(crate) fn new(voxel: f32, spacing: f32, reach: f32) -> Self {
        // A point is within seven tenths of a voxel across of the node that
        // holds it, and a node within half the diagonal of a cell of where
        // the distance is asked.
        Self { spacing, reach, across: 0.71 * voxel + 0.87 * spacing, voxel }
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
        let Lattice { spacing, reach, across, .. } = lattice;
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
    /// lattice to, and what the tops ([`stands_at`]) and the small ball's
    /// footing (`build_chunks`) read. `None` where a node holds none.
    fn sample(&self, at_mm: Vec3) -> Option<f32> {
        self.sample_near(&mut (IVec3::MAX, NONE), at_mm)
    }

    /// [`Far::sample`] for one point after another near the last: `home` is
    /// the block the last was read in and its place, found again only when
    /// the point has left it (a line of a top's reading crosses three or
    /// four blocks in its 29 places).
    #[inline]
    fn sample_near(&self, home: &mut (IVec3, u32), at_mm: Vec3) -> Option<f32> {
        let grid = at_mm / self.lattice.spacing;
        let base = grid.floor();
        let f = grid - base;
        let b = base.as_ivec3();
        let block = IVec3::new(b.x >> 3, b.y >> 3, b.z >> 3);
        if block != home.0 {
            *home = (block, self.blocks.index.get(&block).copied().unwrap_or(NONE));
        }
        if home.1 == NONE {
            return None;
        }
        let at = home.1 as usize;
        let within = b - block * BLOCK;
        let c = if within.cmplt(IVec3::splat(BLOCK - 1)).all() {
            // The cell's eight nodes are this block's.
            let (held, i) = (&self.signed[at], local(within));
            [
                held[i],
                held[i + 1],
                held[i + 8],
                held[i + 9],
                held[i + 64],
                held[i + 65],
                held[i + 72],
                held[i + 73],
            ]
        } else {
            let mut c = [0.0_f32; 8];
            for (corner, value) in c.iter_mut().enumerate() {
                let offset =
                    IVec3::new((corner & 1) as i32, (corner >> 1 & 1) as i32, (corner >> 2) as i32);
                let (block, index) = self.blocks.step(at, within, offset)?;
                *value = self.signed[block][index];
            }
            c
        };
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let y0 = lerp(lerp(c[0], c[1], f.x), lerp(c[2], c[3], f.x), f.y);
        let y1 = lerp(lerp(c[4], c[5], f.x), lerp(c[6], c[7], f.x), f.y);
        // A node that holds no distance holds a NaN, and so does this.
        let read = lerp(y0, y1, f.z);
        (!read.is_nan()).then_some(read)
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
    let Lattice { spacing, reach, across, .. } = lattice;
    let k = stencil(radius_mm, spacing);
    let small = SMOOTHING * radius_mm;
    (reach + spacing).max((k + 3) as f32 * spacing + small + across + 0.71 * spacing)
}

/// How far round a chunk the distance to the surface is read to find its
/// tops ([`stands_at`]), millimetres: from the foot of a voxel of the chunk
/// (its voxels run a node past its last node, and a foot lies within a voxel
/// of its own) out along the surface to a fifth past the brush's radius and
/// the places past that a rim there is told by ([`TOP_BUMP`]), and the cell
/// round the last place read.
fn top_margin(lattice: Lattice, radius_mm: f32) -> f32 {
    let (places, step) = top_places(lattice, radius_mm);
    (places + TOP_BUMP) as f32 * step + 3.0 * lattice.spacing
}

/// How far round a chunk the distance to the surface is worked out: as far
/// as the closing reads it, and as far as the tops are looked for.
fn far_margin(lattice: Lattice, radius_mm: f32) -> f32 {
    (closing_margin(lattice, radius_mm) + 2.0 * lattice.spacing).max(top_margin(lattice, radius_mm))
}

/// How far from a change to the surface a node of a closing by a ball of
/// `radius_mm` can change, millimetres: the closing's margin (its centres,
/// and the small ball's for the convexity's stencil) or the tops' (the
/// distance read out to the brush's radius), and the lattice's reach from
/// the surface to them.
fn influence(lattice: Lattice, radius_mm: f32) -> f32 {
    far_margin(lattice, radius_mm) + lattice.reach + lattice.across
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
    far_margin(lattice, radius_mm) + lattice.reach + lattice.across + lattice.spacing
}

/// `chunks` of the closing by a ball of `radius_mm` on `lattice`, worked out
/// from `volume` by ONE flood of the surface over all of them and the
/// margin round them, and one of each ball's centres: margins two chunks
/// share are flooded once. What a chunk holds is a function of the volume
/// alone, the same whichever other chunks it was worked out with, as each
/// node takes the nearest point there is (see [`flood`] for how near to
/// exact that is, measured). Each chunk is returned on its own, keeping
/// only the centres its nodes hold.
///
/// With `tops`, how much of a top the surface is at each node as well
/// ([`stands_at`]), which only a drybrush and a sponge read: a film asks
/// without, and its distance is worked out no further than the closing
/// reads it (issue 240, round three of the review: the pooling's closing
/// had worked them out for nothing).
pub(crate) fn build_chunks(
    volume: &Volume,
    lattice: Lattice,
    radius_mm: f32,
    chunks: &[IVec3],
    tops: bool,
) -> Vec<(IVec3, ClosingChunk)> {
    if chunks.is_empty() {
        return Vec::new();
    }
    let spacing = lattice.spacing;
    let margin = closing_margin(lattice, radius_mm);
    // The distance as far out as the tops are looked for; the closing's
    // centres no further than they are read.
    let reach = if tops { far_margin(lattice, radius_mm) } else { margin + 2.0 * lattice.spacing };
    let far = Far::over(volume, lattice, &Zone::new(chunks, spacing, reach));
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
        if held == NONE {
            return None;
        }
        let here = node.as_vec3() * spacing;
        let centred = distance_to(smoothed[held as usize], here, across) - small;
        if d.is_nan() {
            return Some(centred);
        }
        // Where the small ball sits on the surface right over the node, the
        // closed surface is the surface, and the node's own distance is
        // exact. The nearest centre's tangent plane is not: on a convex
        // form it stands off the centres' curve by the square of how far
        // across the centre is, over twice the form's radius, which the
        // stencil's six differences multiply (issue 240: a dome of 10 mm
        // under a 10 mm drybrush read from 0.59 to 0.91 convex, in squares
        // a node across, at a quarter of a millimetre). So the centres are
        // taken only where the ball over the node is held off, as in a
        // line too narrow for it, by as much as it is.
        let held_off = far.gradient(whole, unlocal(place)).map_or(1.0, |normal| {
            far.sample(here + normal * (small - d))
                .map_or(1.0, |there| ((small - there) / (FREE_BALL_SLACK * small)).clamp(0.0, 1.0))
        });
        Some(-d + held_off * (centred.max(-d) + d))
    };
    let h = k as f32 * spacing;
    let mut built: Vec<(IVec3, ClosingChunk)> = chunks
        .par_iter()
        .map(|&chunk| {
            let mut out = ClosingChunk {
                slots: [NONE; CHUNK_SLOTS],
                shut: Vec::new(),
                convex: Vec::new(),
                top_slots: Vec::new(),
                tops: Vec::new(),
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
                    }
                }
                out.slots[slot] = out.shut.len() as u32;
                out.shut.push(shut);
                out.convex.push(bent);
            }
            (chunk, out)
        })
        .collect();
    if tops {
        let mut read = tops_of(volume, &far, radius_mm, chunks);
        for (chunk, data) in &mut built {
            if let Some((slots, blocks)) = read.remove(chunk) {
                data.top_slots = slots;
                data.tops = blocks;
            }
        }
    }
    built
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
    /// By block of the chunk's voxels ([`top_slot`], [`TOP_BLOCK`] voxels
    /// along an edge), its place in [`ClosingChunk::tops`], or [`NONE`] for
    /// a block with no voxel on the surface. Empty where no tops were read.
    top_slots: Vec<u32>,
    /// How much of a top the surface is ([`stands_at`]) at each voxel of a
    /// block, out of [`TOP_LEVELS`]; [`NO_TOP`] off the surface. A byte a
    /// voxel, by block: until round four a byte a node of the lattice (see
    /// [`tops_of`] for why not), and before that a number a node, which
    /// held 12 bytes where main held 8.
    tops: Vec<[u8; TOP_BLOCK_VOXELS]>,
    outside: Vec<Seed>,
}

impl ClosingChunk {
    fn resident_bytes(&self) -> usize {
        self.shut.len() * BLOCK_NODES * 8
            + self.top_slots.len() * 4
            + self.tops.len() * TOP_BLOCK_VOXELS
            + self.outside.len() * std::mem::size_of::<Seed>()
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
    /// Whether its chunks read how much of a top the surface is: once a
    /// drybrush or a sponge has asked for this ball ([`Closing::want_tops`]).
    tops: bool,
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
            tops: false,
        }
    }

    /// Whether its chunks are worked out with how much of a top the
    /// surface is.
    pub(crate) fn tops(&self) -> bool {
        self.tops
    }

    /// From now on its chunks read how much of a top the surface is: every
    /// chunk held without is stale, read until worked out again.
    pub(crate) fn want_tops(&mut self) {
        if self.tops {
            return;
        }
        self.tops = true;
        self.invalidations += 1;
        let at = self.invalidations;
        for chunk in self.chunks.keys() {
            self.stale.insert(*chunk);
            self.stale_at.insert(*chunk, at);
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
    /// the convexity there, unclamped, each blended over the nodes round it
    /// that hold one, and how much of a top it is ([`Closing::stands`]);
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
        let (mut convex, mut convex_weight) = (0.0_f32, 0.0_f32);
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
        Some((shut, convex, self.stands(at_mm)))
    }

    /// How much of a top the surface is at `at_mm` ([`stands_at`]): what the
    /// voxels round it that are on the surface read, each at its own foot,
    /// blended by where the point is among them. Nought where none holds a
    /// reading.
    fn stands(&self, at_mm: Vec3) -> f32 {
        if !self.tops {
            return 0.0;
        }
        let edge = chunk_voxels(self.lattice);
        let blocks = (edge / TOP_BLOCK) as usize;
        let grid = at_mm / self.lattice.voxel;
        let base = grid.floor();
        let f = grid - base;
        let b = base.as_ivec3();
        let mut held: Option<(IVec3, Option<&ClosingChunk>)> = None;
        let (mut stands, mut weight) = (0.0_f32, 0.0_f32);
        for corner in 0..8 {
            let offset = IVec3::new(corner & 1, corner >> 1 & 1, corner >> 2);
            let voxel = b + offset;
            let chunk = voxel.div_euclid(IVec3::splat(edge));
            let data = match held {
                Some((at, data)) if at == chunk => data,
                _ => {
                    let data = self.chunks.get(&chunk).map(|c| &**c);
                    held = Some((chunk, data));
                    data
                }
            };
            let Some(data) = data else {
                continue;
            };
            let within = voxel - chunk * edge;
            let block = within / TOP_BLOCK;
            let Some(&slot) = data.top_slots.get(top_slot(block, blocks)) else {
                continue;
            };
            if slot == NONE {
                continue;
            }
            let top = data.tops[slot as usize][local(within - block * TOP_BLOCK)];
            if top == NO_TOP {
                continue;
            }
            let share = (if offset.x == 1 { f.x } else { 1.0 - f.x })
                * (if offset.y == 1 { f.y } else { 1.0 - f.y })
                * (if offset.z == 1 { f.z } else { 1.0 - f.z });
            stands += share * f32::from(top) / TOP_LEVELS;
            weight += share;
        }
        if weight > 1e-6 { stands / weight } else { 0.0 }
    }

    /// Bytes its nodes and points hold.
    pub(crate) fn resident_bytes(&self) -> usize {
        self.chunks.values().map(|chunk| chunk.resident_bytes()).sum()
    }
}

/// How high a step has to be for the ground past it to count wholly to a
/// top, as a share of the ball's radius: a tenth. Half a millimetre under
/// the ball a 10 mm drybrush reads by (5 mm), a tenth of a millimetre under
/// a 2 mm one's. Tuned on `high_ground_tests`' round tops half a millimetre
/// tall: at a tenth, the middle of a 4 mm top under a 5 mm brush reads a
/// whole top at a tenth of a millimetre a voxel and at a quarter
/// (`high_ground_tables`).
const TOP_HEIGHT: f32 = 0.1;

/// The brush's radius, in the ball's radii: two. A top is whole up to it
/// across ([`TOP_WHOLE`]), and is looked for out to it and a little past
/// ([`TOP_FADE`]).
const TOP_REACH: f32 = 2.0;

/// The chord a top is whole across, and the chord it is nothing across, in
/// brush radii ([`TOP_REACH`]): along a line through a point, the rims on either side
/// are as far apart as a top is across there. Up to the brush's radius a
/// top is whole at every point of it, so its middle is caught evenly. A
/// fifth over: a rim is found where the surface has fallen half its step,
/// a twentieth of the ball's radius past its corner at most, and of the
/// eight ways a point is read one lies within 22.5 degrees of straight
/// across a top, where one as wide as the radius is 1.08 times it (both
/// arithmetic). At a tenth over, until round four, tops from nine tenths
/// of the radius to the radius read short once turned off the lattice's
/// axes: of 152 such, 22 laid under 0.7 somewhere inside, the least 0.46
/// (`high_ground_motion_tests`' measurement); at a fifth, none of the
/// same. Between the two its reading falls in a straight line with
/// its width, about a quarter less for every millimetre under a 4 mm
/// brush; at twice the brush's radius it is a broad flat. Tuned on
/// `high_ground_tests`' round tops half a millimetre tall only, against
/// the issue's own words ("a drybrush much larger than the tops"):
/// `a_top_is_caught_evenly_across_itself` and
/// `a_tops_middle_reads_less_of_a_top_as_it_widens_and_smoothly` hold
/// them.
const TOP_WHOLE: f32 = 1.2;
const TOP_NONE: f32 = 2.0;

/// How far past the brush's radius a top is looked for, as a share of it,
/// and over which a rim found fades out as it nears the end of what is
/// read, so that a top's reading runs on to nothing as its far rim leaves
/// the reach and does not drop there: a fifth, with the chord a top is
/// whole across ([`TOP_WHOLE`]). A top up to the brush's
/// radius across has every rim within the brush's radius of every point
/// of it, so none of it fades. Looked for no further than the brush's
/// radius, the fade fell inside it: a 4 mm top under a 4 mm brush read
/// less between its middle and its rim, where the convexity had not yet
/// taken over, and laid 0.37 of a full touch there against 0.61 in its
/// middle (`high_ground_tables`). Over a fifth of it, round two's reading
/// stepped by 0.16 in a top's middle from one voxel to the next at a
/// quarter of a millimetre, and it was a tenth until round four; read a
/// voxel at a time it does not (`a_top_is_caught_evenly_across_itself`
/// holds it). Taken
/// with the chord by the smaller of the two: by their product a top's
/// reading fell by 0.38 from 6 mm across to 7 under a 4 mm brush.
const TOP_FADE: f32 = 0.2;

/// How little a fall may be, as a share of a whole step ([`TOP_HEIGHT`]),
/// and still be a rim: a quarter, from which a rim counts in proportion to
/// its height up to a whole step, so that a top's reading runs on smoothly
/// as it is made taller. A run of places that fall together by less than
/// half of this is the distance's own error and no step ([`steps_in`]).
const TOP_LOW: f32 = 0.25;

/// The most places read along each way from a point, out to a fifth past
/// the brush's radius: twelve, a fifth of the ball's radius apart, whatever
/// the lattice's spacing (which is from a quarter of the ball's radius to an
/// eighth, `ball::lattice_for`), so that what is a step and what is a curve
/// ([`TOP_BEND`]) is the same at every voxel size. Fewer only where the
/// lattice is coarser than that, under a ball of a few voxels.
const TOP_PLACES: usize = 12;

/// The places read along each way from a point: those a rim is looked for
/// at, and past them as many as a rim at the last of them is told by
/// ([`TOP_BUMP`]). With none read past the reach, a fall begun in the last
/// two places had not come back when the reading stopped and counted as a
/// slope that stays: an oblong 3.5 mm wide under a 4 mm brush, at a
/// sixteenth of a millimetre a voxel and tilted, read 0.44 of a top 0.3 mm
/// inside one long rim, its other rim 3.5 mm off, in 12 points of 84
/// thousand over 15 frames (round four's trace).
const TOP_SIDE: usize = TOP_PLACES + TOP_BUMP;

/// The slopes along a whole line: twice a side's.
const LINE: usize = 2 * TOP_SIDE;

/// How many places either side of a place the slope is looked at to tell a
/// step from the ground: a bump in the slope that comes back to the ground's
/// slope within twice this is a step ([`steps_in`]). Three, so six places,
/// 1.2 of the ball's radius: the lattice's interpolation spreads a sharp rim
/// over a cell either side, and a line that crosses a rim at 45 degrees is
/// in its fall for 1.4 times as long; the oblong's rim read diagonally, half
/// a millimetre tall under a 4 mm brush, rises over five places (measured,
/// round four's trace).
const TOP_BUMP: usize = 3;

/// The most the ground's slope may grow from one place to the next, in
/// whole steps a place, and still be the ground's: three tenths. A ball or
/// a cylinder's slope grows by the square of a place over its radius
/// (arithmetic), which is three tenths of a step at a radius of 1.33 of the
/// ball's; a form rounder than that is as convex as the ball and is caught
/// as an edge is. A wall taller than [`TOP_BUMP`] reaches is a slope that
/// does not come back: it is a step by as much as it grows faster than
/// this.
const TOP_BEND: f32 = 0.3;

/// How sharply a fall must begin to be a step, in whole steps a place:
/// one whose slope leaves the ground's by 0.18 a place or less is none,
/// and one that leaves it by [`TOP_BEND`] is a whole one. A slope that
/// grows gently and then stops stands over the ground round it for as
/// long as [`TOP_BUMP`] reaches, and without this the foot of a gentle
/// dome 10 mm across read as a rim under a 10 mm brush, in steps of 0.65
/// of a full touch from one voxel to the next
/// (`a_gentle_dome_is_caught_evenly`). Falls only: a rise counts by what
/// it holds, whatever its beginning. With rises held to it as well, the
/// fall into an engraved line counted and the rise out of it, which the
/// lattice had rounded, did not, and the panels between lines read 0.32
/// of a top (`panels_between_lines_are_no_tops`).
const TOP_GENTLE: f32 = 0.18;

/// How wide a gap a side falls into and comes back up from is, in the
/// brush's radii, where it is a fine line and no rim, and where it is a gap
/// and a whole rim: from a quarter to one, in a straight line. Measured
/// from where the fall passes half a whole step ([`TOP_HEIGHT`]) on one side
/// to where it passes it again, and a gap whose far side is near the end
/// of what is read counts as wider ([`TOP_FADE`]), so that a gap's far side
/// leaving the reach makes no step. The review of pull request 256's
/// default, the maintainer's to overrule: a real drybrush dragged over
/// panels bridges a line narrower than its bristles' reach and catches the
/// lines' edges, not the faces. Measured against the ball's radius (a
/// twentieth to three twentieths), panels between lines 0.5 mm wide under
/// a 4 mm brush read 0.47 of a full touch at a quarter of a millimetre and
/// nought at a tenth (`panels_between_lines_are_no_tops`). Close tops are
/// each a top by the line across each that misses the others
/// (`close_tops_are_each_caught_whole`).
const TOP_FINE: f32 = 0.25;
const TOP_GAP: f32 = 1.0;

/// The least a whole step ([`TOP_HEIGHT`]) is, in voxels: a half.
const TOP_FINEST: f32 = 0.5;

/// How far the ground between a point and a fall may step up above the
/// point, as a share of a whole step ([`TOP_HEIGHT`]), before the point is
/// under something on that side and the fall no rim of it: a half.
const TOP_RISE: f32 = 0.5;

/// How far off the surface, in voxels, a voxel's top is read and kept:
/// nine tenths out of it and half a voxel under it. Along the way the
/// surface faces, the eight voxels round a point of it are spread over a
/// voxel or more, some out and some under (arithmetic), so one of them is
/// under by no more than a half or out by less than nine tenths, and holds
/// a reading. No deeper under: a voxel under a top's face and as near its
/// side wall has a gradient that leans to the wall, and which face it
/// answers for is the lattice's to say. Kept as far under as out, with the
/// reading of the voxel next to it along its own gradient, such a voxel
/// took the wall's reading and lent a sixth of it to the face over it: a
/// ridge at a quarter of a millimetre, tilted 35 degrees, read 0.88 of a
/// top a voxel inside its rim and a drybrush laid 0.51 (round four).
const TOP_OFF: f32 = 0.9;
const TOP_UNDER: f32 = 0.5;

/// How far apart, out of [`TOP_LEVELS`], the readings round a voxel may be
/// and the voxel still take theirs for its own: two, under a hundredth of
/// a top.
const TOP_SAME: u8 = 2;

/// Voxels along the edge of a block of a chunk's tops.
const TOP_BLOCK: i32 = 8;
const TOP_BLOCK_VOXELS: usize = (TOP_BLOCK * TOP_BLOCK * TOP_BLOCK) as usize;
const _: () = assert!(TOP_BLOCK == BLOCK, "`local` places a voxel in a block of tops as a node");

/// A top is kept as a byte: this is a whole one.
const TOP_LEVELS: f32 = 254.0;

/// No top was read at this voxel: it is off the surface.
const NO_TOP: u8 = u8::MAX;

/// How far the small ball over a node may be held off, as a share of its
/// radius, before its centres are read in place of the node's own distance
/// (see `build_chunks`' `gap`): a fiftieth. Interpolating the distance over
/// a convex form reads it a little long, never short, so a ball resting on
/// a convex form is never taken for one held off. The convexity's own ball
/// only: round two did the same for the depth under the large ball, and the
/// floor of a groove beside its wall read shallower where the cell's upper
/// nodes lay over the plate (round three of the review); the depth is
/// main's, and what its centres' planes can misread is let go of where the
/// convexity is let go by it (`Relief::rolled`).
const FREE_BALL_SLACK: f32 = 0.02;

/// How much of a top the surface is at each voxel on it, for every chunk of
/// `chunks`: by chunk, the place of each block of its voxels that holds any
/// and the blocks. See [`ClosingChunk::tops`].
///
/// Read at the fine field's own voxels, each at its own foot on the surface
/// (`surface::foot`, the point a stamp paints the voxel for), and not at the
/// nodes of the closing's lattice. Until round four of issue 240 a top was
/// read at the foot of each node within half a node of the surface and
/// blended over the cell round a point, as the convexity is. A cell is as
/// large as a top is tall (0.4 mm under a 4 mm brush at a tenth of a
/// millimetre), and which face a node's foot lands on, a top's or the wall
/// under its rim, or within a voxel of the rim where the fine field's normal
/// leans between the two, is where the lattice happens to lie. The second
/// review moved an oblong 2 by 8 mm up by three hundredths of a millimetre:
/// the foot of the node 0.2 mm inside its rim moved from 0.126 mm off the
/// rim's corner to 0.094, under a voxel, its normal leaned 8.7 degrees, it
/// read no top, and the cell carried that 0.4 mm into the top, where the
/// convexity is a half: two bare stripes down its length (248 of 1125
/// points under a half of a full touch). A reading kept a voxel apart is
/// carried a voxel at most, where the rim is caught as an edge.
///
/// Not done in round four: the level along each line is still read off the
/// ball's lattice ([`stands_at`]), and what the lattice cannot tell this
/// cannot. An engraved line a node wide, turned off the axes, reads wider
/// than it is; and a line as far from a point as the reading ends reads as
/// a rim, its far side not seen. The middle of a panel 2.3 mm wide between
/// lines 0.5 mm wide reads up to 0.82 of a top under a 2 mm brush, and a
/// drybrush lays up to 0.37 there
/// (`high_ground_motion_tests::what_reads_between_lines`).
fn tops_of(
    volume: &Volume,
    far: &Far,
    radius_mm: f32,
    chunks: &[IVec3],
) -> FxHashMap<IVec3, (Vec<u32>, Vec<[u8; TOP_BLOCK_VOXELS]>)> {
    let voxel_mm = volume.voxel_size();
    let edge = chunk_voxels(far.lattice);
    let dim = BRICK_DIM as i32;
    // The bricks each chunk's voxels are in.
    let mut bricks: FxHashMap<BrickCoord, Vec<IVec3>> = FxHashMap::default();
    for &chunk in chunks {
        let lo = (chunk * edge).div_euclid(IVec3::splat(dim));
        let hi = (chunk * edge + IVec3::splat(edge - 1)).div_euclid(IVec3::splat(dim));
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let coord = BrickCoord(IVec3::new(x, y, z));
                    if matches!(volume.brick(coord), Some(Brick::Dense(_))) {
                        bricks.entry(coord).or_default().push(chunk);
                    }
                }
            }
        }
    }
    let mut bricks: Vec<(BrickCoord, Vec<IVec3>)> = bricks.into_iter().collect();
    bricks.sort_unstable_by_key(|(coord, _)| (coord.0.z, coord.0.y, coord.0.x));
    let read: Vec<(IVec3, IVec3, u8)> = bricks
        .par_iter()
        .map_init(crate::apron::ApronBuffer::new, |apron, (coord, chunks)| {
            volume.gather_apron(*coord, apron);
            let origin = coord.origin();
            let at =
                |p: IVec3| apron.get((p.x + 1) as usize, (p.y + 1) as usize, (p.z + 1) as usize);
            // The field a voxel or two past the brick, which a reading
            // one voxel out of it asks for.
            let field = |p: IVec3| {
                if p.cmpge(IVec3::splat(-1)).all() && p.cmple(IVec3::splat(dim)).all() {
                    at(p)
                } else {
                    volume.sample_voxel(origin + p)
                }
            };
            let mut readings: FxHashMap<IVec3, u8> = FxHashMap::default();
            let mut read_at = |voxel: IVec3| -> Option<u8> {
                if let Some(level) = readings.get(&voxel) {
                    return Some(*level);
                }
                let foot = foot_from_outside(field, voxel)?;
                let stands = stands_at(
                    far,
                    voxel_mm,
                    (origin.as_vec3() + foot.at) * voxel_mm,
                    foot.normal,
                    radius_mm,
                );
                let level = (stands.clamp(0.0, 1.0) * TOP_LEVELS).round() as u8;
                readings.insert(voxel, level);
                Some(level)
            };
            let mut out = Vec::new();
            for &chunk in chunks {
                let first = chunk * edge;
                let lo = (first - origin).max(IVec3::ZERO);
                let hi = (first + IVec3::splat(edge) - origin).min(IVec3::splat(dim));
                for z in lo.z..hi.z {
                    for y in lo.y..hi.y {
                        for x in lo.x..hi.x {
                            let here = IVec3::new(x, y, z);
                            let off = at(here);
                            if !(-TOP_UNDER..TOP_OFF).contains(&off) {
                                continue;
                            }
                            // A voxel further than half a voxel out takes
                            // the reading of the one next to it on the
                            // surface's side, along the axis the surface
                            // faces most: the two have nearly one foot, and
                            // a face is read once and not twice.
                            let slope = crate::surface::gradient(at, here);
                            let axis = slope.abs().max_position();
                            let mut along = IVec3::ZERO;
                            along[axis] = 1;
                            let nearer = if off <= TOP_UNDER {
                                here
                            } else if slope[axis] > 0.0 {
                                here - along
                            } else {
                                here + along
                            };
                            // And is read itself only where the voxels two
                            // apart round it differ: those with even places
                            // across the surface are read, and one between
                            // them whose neighbours on every side read alike
                            // reads as they do. Three quarters of a figure's
                            // voxels, and of what the tops cost (round four
                            // of issue 240, `shape_costs`). A top a voxel
                            // wide is lost between two that are read, and is
                            // an edge to the convexity.
                            let across = [(axis + 1) % 3, (axis + 2) % 3];
                            let odd = across.map(|axis| (origin + nearer)[axis] & 1 != 0);
                            let between = (odd[0] || odd[1])
                                .then(|| {
                                    let (mut least, mut most) = (u8::MAX, 0_u8);
                                    for corner in 0..4 {
                                        // Either way along each axis its
                                        // place is odd on, once.
                                        if (0..2).any(|bit| !odd[bit] && corner >> bit & 1 == 1) {
                                            continue;
                                        }
                                        let mut column = nearer;
                                        for (bit, &axis) in across.iter().enumerate() {
                                            if odd[bit] {
                                                column[axis] +=
                                                    if corner >> bit & 1 == 0 { -1 } else { 1 };
                                            }
                                        }
                                        // The voxel of that column on the
                                        // surface: this one, or the next
                                        // either way along the axis.
                                        let on = [column, column - along, column + along]
                                            .into_iter()
                                            .find(|voxel| field(*voxel).abs() <= 0.5)?;
                                        let level = read_at(on)?;
                                        (least, most) = (least.min(level), most.max(level));
                                    }
                                    (most - least <= TOP_SAME).then_some(least + (most - least) / 2)
                                })
                                .flatten();
                            let Some(level) =
                                between.or_else(|| read_at(nearer)).or_else(|| read_at(here))
                            else {
                                continue;
                            };
                            out.push((chunk, origin + here - first, level));
                        }
                    }
                }
            }
            out
        })
        .flatten()
        .collect();
    let blocks = (edge / TOP_BLOCK) as usize;
    let mut out: FxHashMap<IVec3, (Vec<u32>, Vec<[u8; TOP_BLOCK_VOXELS]>)> = FxHashMap::default();
    for (chunk, within, level) in read {
        let (slots, held) =
            out.entry(chunk).or_insert_with(|| (vec![NONE; blocks * blocks * blocks], Vec::new()));
        let block = within / TOP_BLOCK;
        let slot = &mut slots[top_slot(block, blocks)];
        if *slot == NONE {
            *slot = held.len() as u32;
            held.push([NO_TOP; TOP_BLOCK_VOXELS]);
        }
        held[*slot as usize][local(within - block * TOP_BLOCK)] = level;
    }
    out
}

/// The point of the surface a voxel on it answers for, and the way the
/// surface faces there, as `surface::foot` gives them but with the gradient
/// read a voxel further out, on the open side.
///
/// Under a convex rim the field's gradient leans between the two faces: a
/// voxel just inside a top's face, within two voxels of its side, is as
/// near the side as the face, and central differences across it blend the
/// two (8.7 degrees a tenth of a millimetre from an oblong's rim at a tenth
/// of a millimetre a voxel, round four's trace). Outside a convex rim the
/// distance is the face's own up to the rim, so the gradient a voxel out
/// is the face's to within a voxel of the rim (arithmetic: 1.1 degrees
/// eight tenths of a voxel from it). At the foot of a wall it is the open
/// side that leans; nothing there is a top.
fn foot_from_outside(
    field: impl Fn(IVec3) -> f32 + Copy,
    voxel: IVec3,
) -> Option<crate::surface::Foot> {
    let own = crate::surface::gradient(field, voxel);
    let axis = own.abs().max_position();
    let mut out = IVec3::ZERO;
    out[axis] = if own[axis] >= 0.0 { 1 } else { -1 };
    let normal = crate::surface::gradient(field, voxel + out)
        .try_normalize()
        .or_else(|| own.try_normalize())?;
    Some(crate::surface::Foot { at: voxel.as_vec3() - normal * field(voxel), normal })
}

/// Voxels along a chunk's edge: its nodes, each as many voxels apart as the
/// lattice is spaced (a power of two, `ball::spacing_of`), so a whole
/// number of blocks of tops.
fn chunk_voxels(lattice: Lattice) -> i32 {
    CHUNK_NODES * (lattice.spacing / lattice.voxel).round().max(1.0) as i32
}

/// The place in a chunk's tops of the block `block` blocks from its first,
/// of `blocks` along an edge.
#[inline]
fn top_slot(block: IVec3, blocks: usize) -> usize {
    block.x as usize + (block.y as usize + block.z as usize * blocks) * blocks
}

/// How many places a top is read at each way from a point out to a tenth
/// past the brush's radius, for a ball of `radius_mm` on `lattice`, and how
/// far apart they are, millimetres: [`TOP_PLACES`], or as many as the
/// lattice has nodes in that far where it is coarser than that.
fn top_places(lattice: Lattice, radius_mm: f32) -> (usize, f32) {
    let reach = TOP_REACH * (1.0 + TOP_FADE) * radius_mm;
    let places = if lattice.spacing * TOP_PLACES as f32 <= 1.5 * reach {
        TOP_PLACES
    } else {
        ((reach / lattice.spacing).round() as usize).clamp(2, TOP_PLACES)
    };
    (places, reach / places as f32)
}

/// How much of a top the surface is at `foot`, a point of it facing
/// `normal`, for a ball of `radius_mm`, 0..=1: of the four lines across the
/// surface through it (along its tangent plane, a quarter turn apart and
/// the two halves between), the most any one reads of whether the surface
/// steps down on both its sides within the brush's radius ([`TOP_REACH`])
/// and how far apart the two rims are ([`TOP_WHOLE`], [`TOP_NONE`]). The
/// most and not the mean: a top is as much a top as it is narrow across,
/// and with the four averaged an oblong, a ridge or a strap, which has no
/// rim along its length, read three quarters of one at most (round three
/// of the review of pull request 256).
///
/// Issue 240: a drybrush much larger than the round flat tops under it
/// caught each round its rim and left its middle bare ("Drybrush and
/// sponge can still be patchy even on high areas where every part should
/// be caught"). The middle of a flat top is convex at no size, and the
/// convexity's stencil, half the ball's radius, did not reach the rim
/// from it. A top's middle stands over everything round it: along a line
/// through it the surface steps down past the rim, on both sides.
///
/// Along each line the distance from the tangent plane to the surface is
/// read a fifth of the ball's radius apart ([`TOP_PLACES`]), and the
/// surface's LEVEL at each place is the sum of its steps between the point
/// and there ([`steps_in`]): what it falls or rises by where its slope
/// leaves the ground's and comes back. A slope that stays (a plane the
/// tangent plane leans from, at any lean) and one that grows steadily (a
/// dome, a ball, a cylinder, the inside of a bowl) is the ground, and no
/// step. On that level, in whole steps ([`TOP_HEIGHT`]): a rim is where the
/// level has fallen by half of what it has fallen by at the end and stays
/// so to the end, with no step up over the point between ([`TOP_RISE`]). A
/// gap that comes back up is a rim by how wide it is against the brush's
/// radius ([`TOP_FINE`], [`TOP_GAP`]): the brush bridges a line engraved
/// between panels, and the panels are no tops, and a top a gap as wide as
/// the brush's radius from the next is a top of its own. Read on both sides
/// of each line, so that the face beside a cube's edge, which falls away on
/// the edge's side only, is no top, nor the ground beside a top's foot,
/// which steps up on its side.
///
/// Until round four the level was the distance itself, less a curve: a
/// parabola through what the surface fell by two places out, on the flatter
/// side or the mean of both, carried out to the end of what is read. The
/// second review of pull request 256 moved its fixtures by a fraction of a
/// voxel and the tops came out in stripes and notches. Traced: the
/// lattice's interpolated distance two places out on a flat top, within a
/// cell of the top's other rim, read 0.018 mm where nought is true; the
/// parabola through it, carried from 0.8 mm out to 4.4, is 30 times that,
/// 0.36 mm, nearly two whole steps off a top 0.5 mm tall, and a point with
/// an exact foot and an exact normal read 0.645 of a top and took no paint.
/// A lean of the tangent plane was carried out the same way. Nothing here
/// is carried: a step is told where it is, by the slope either side of it.
///
/// Tried first and dropped in round four: the level as the sum of what the
/// surface fell by sharply from one place to the next, past the slope it
/// had a place back. The lattice spreads a rim over a cell either side, and
/// a fall that grew a little faster each place was taken for the ground's
/// slope: a rim crossed at 45 degrees read 0.47 of a step where 2.5 is
/// true, and the level ground after a fall read as a step back up.
///
/// Tried first and dropped before, each found on the high ground chart or
/// measured: the fall read at four rings of half the ball's radius, at the
/// nearest node to each, a step where it passed the flattest curve the
/// rings inside allowed, which read the 4 and 6 mm tops under a 4 mm
/// drybrush in blotches a node across (a ring rounded to its node took a
/// rim or missed it, and each line counted all or nothing), and needed the
/// closing worked out four times as far past the chunk; how much of the
/// way out lay a step down, on the side where least did, which was smooth
/// but read a top's middle by how far its far rim was from each point, so
/// that a 4 mm top under a 4 mm brush varied by a fifth of a full touch
/// from one voxel to the next at a quarter of a millimetre
/// (`high_ground_tables`), and stepped as the far rim passed the last
/// place; and the curve's least taken from the convexity read at the node,
/// which near a rim is the rim's own and took every far rim away.
fn stands_at(far: &Far, voxel: f32, foot: Vec3, normal: Vec3, radius_mm: f32) -> f32 {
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
    // A whole step, and no less than half a voxel: under that the field
    // does not hold one.
    let full = (TOP_HEIGHT * radius_mm).max(TOP_FINEST * voxel);
    let brush = TOP_REACH * radius_mm;
    let reach = brush * (1.0 + TOP_FADE);
    let (places, step) = top_places(far.lattice, radius_mm);
    let side = places + TOP_BUMP;
    let n = 2 * side;
    // The surface's level along a line, at each place out from the foot on
    // either side, in whole steps, below the foot's positive.
    let levels = |way: Vec3| -> Option<([f32; TOP_PLACES], [f32; TOP_PLACES])> {
        // The slope from each place to the next along the whole line, the
        // foot in the middle, falling positive.
        let mut slope = [f32::NAN; LINE];
        let mut last: Option<f32> = None;
        let mut home = (IVec3::MAX, NONE);
        for at in 0..=n {
            // The foot is on the surface, and its distance is nought: what
            // the lattice interpolates there is its own error, 0.047 mm on
            // a flat top 0.3 mm from its rim at a sixteenth of a millimetre
            // a voxel (a quarter of a step under a 4 mm brush), which read
            // as a step up on leaving the foot and took half a far rim's
            // height off (round four's trace).
            let here = if at == side {
                Some(0.0)
            } else {
                far.sample_near(&mut home, foot + way * ((at as f32 - side as f32) * step))
            };
            if at > 0
                && let (Some(last), Some(here)) = (last, here)
            {
                slope[at - 1] = (here - last) / full;
            }
            last = here;
        }
        // Out of the lattice's reach nothing is read, and no step: the
        // slope the line had nearer the foot.
        for at in side..n {
            if slope[at].is_nan() {
                slope[at] = if at > side { slope[at - 1] } else { 0.0 };
            }
        }
        for at in (0..side).rev() {
            if slope[at].is_nan() {
                slope[at] = slope[at + 1];
            }
        }
        // A side steps down by no more than its slope falls in all, so a
        // line with too little on either side to make a rim is done here:
        // most of a figure's surface, and most of what reading it costs.
        let falls =
            |side: &[f32], sign: f32| -> f32 { side.iter().map(|&s| (sign * s).max(0.0)).sum() };
        if falls(&slope[side..side + places], 1.0) < TOP_LOW
            || falls(&slope[side - places..side], -1.0) < TOP_LOW
        {
            return None;
        }
        // Each side's falls, and the line is done where either has too
        // few to make a rim. The same line read the other way is its
        // slopes turned about and upside down.
        let fell = |steps: &[f32; TOP_SIDE]| steps[..places].iter().sum::<f32>();
        let ahead_falls = steps_in(&slope[..n], side, true);
        if fell(&ahead_falls) < TOP_LOW {
            return None;
        }
        let mut back = [0.0_f32; LINE];
        for at in 0..n {
            back[at] = -slope[n - 1 - at];
        }
        let behind_falls = steps_in(&back[..n], side, true);
        if fell(&behind_falls) < TOP_LOW {
            return None;
        }
        // And each side's rises: a step up is a step down of the surface
        // turned over.
        let mut up = [0.0_f32; LINE];
        let mut back_up = [0.0_f32; LINE];
        for at in 0..n {
            up[at] = -slope[at];
            back_up[at] = slope[n - 1 - at];
        }
        let level = |falls: &[f32; TOP_SIDE], up: &[f32; LINE]| -> [f32; TOP_PLACES] {
            let rises = steps_in(&up[..n], side, false);
            let mut below = [0.0_f32; TOP_PLACES];
            let mut level = 0.0_f32;
            for (at, slot) in below[..places].iter_mut().enumerate() {
                level += falls[at] - rises[at];
                *slot = level.clamp(-1.0, 1.0);
            }
            below
        };
        Some((level(&ahead_falls, &up), level(&behind_falls, &back_up)))
    };
    // Where along one side the surface falls away for good, and by how
    // much of a whole step: `None` where it does not.
    let rim = |below: &[f32]| -> Option<(f32, f32)> {
        let last = *below.last()?;
        if last < TOP_LOW {
            return None;
        }
        let half = 0.5 * last;
        let mut first = below.len() - 1;
        while first > 0 && below[first - 1] >= half {
            first -= 1;
        }
        // Ground stepping up over the point between it and the fall: the
        // point lies under something on this side, and is no top.
        if below[..first].iter().any(|&x| x < -TOP_RISE) {
            return None;
        }
        let (t0, x0) =
            if first == 0 { (0.0, 0.0) } else { (first as f32 * step, below[first - 1]) };
        let t1 = (first + 1) as f32 * step;
        let x1 = below[first];
        let at = if x1 > x0 { t0 + (half - x0.min(half)) / (x1 - x0) * (t1 - t0) } else { t1 };
        Some((at, ((last - TOP_LOW) / (1.0 - TOP_LOW)).clamp(0.0, 1.0)))
    };
    // Where along one side the surface first falls half a whole step into
    // a gap and comes back up within the reach, by how much, and how much a
    // gap it is by its width, from a fine line (0) to a gap ([`TOP_GAP`]).
    let gap = |below: &[f32]| -> Option<(f32, f32, f32)> {
        // Where the fall passes half a step between place `at` and the one
        // before it (or the foot).
        let crossing = |at: usize| -> f32 {
            let (t0, x0) = if at == 0 { (0.0, 0.0) } else { (at as f32 * step, below[at - 1]) };
            let (t1, x1) = ((at + 1) as f32 * step, below[at]);
            if (x1 - x0).abs() > f32::EPSILON {
                t0 + ((0.5 - x0) / (x1 - x0)).clamp(0.0, 1.0) * (t1 - t0)
            } else {
                t1
            }
        };
        let enter = below.iter().position(|&x| x >= 0.5)?;
        if below[..enter].iter().any(|&x| x < -TOP_RISE) {
            return None;
        }
        let leave = enter + below[enter..].iter().position(|&x| x < 0.5)?;
        let (start, end) = (crossing(enter), crossing(leave));
        let deep = below[enter..leave].iter().fold(0.0_f32, |most, &x| most.max(x));
        // A gap that comes back up only near the end of what is read is
        // as good as one that does not, so that a gap's far side leaving
        // the reach does not make it a rim all at once.
        let toward_end = (1.0 - (reach - end) / (TOP_FADE * brush)).clamp(0.0, 1.0);
        let width = (end - start) / brush + TOP_GAP * toward_end;
        let wide = (width - TOP_FINE) / (TOP_GAP - TOP_FINE);
        Some((start, ((deep - TOP_LOW) / (1.0 - TOP_LOW)).clamp(0.0, 1.0), wide.clamp(0.0, 1.0)))
    };
    // The rims a side may have, each with how much it counts: a gap as much
    // as it is one, and the fall for good the rest.
    let rims = |below: &[f32]| -> [(f32, Option<(f32, f32)>); 2] {
        match gap(below) {
            Some((at, high, wide)) => [(wide, Some((at, high))), (1.0 - wide, rim(below))],
            None => [(1.0, rim(below)), (0.0, None)],
        }
    };
    let diagonal = std::f32::consts::FRAC_1_SQRT_2;
    let mut most = 0.0_f32;
    for way in [one, other, (one + other) * diagonal, (one - other) * diagonal] {
        let Some((ahead, behind)) = levels(way) else {
            continue;
        };
        let mut line = 0.0_f32;
        for (ahead_counts, ahead_rim) in rims(&ahead[..places]) {
            for (behind_counts, behind_rim) in rims(&behind[..places]) {
                let (Some((there, high)), Some((back, low))) = (ahead_rim, behind_rim) else {
                    continue;
                };
                let across = (there + back) / brush;
                let whole = ((TOP_NONE - across) / (TOP_NONE - TOP_WHOLE)).clamp(0.0, 1.0);
                let held = ((reach - there.max(back)) / (TOP_FADE * brush)).clamp(0.0, 1.0);
                line += ahead_counts * behind_counts * whole.min(held) * high.min(low);
            }
        }
        most = most.max(line);
        if most >= 1.0 {
            break;
        }
    }
    most
}

/// What the surface steps down by at each place of a line, in whole steps,
/// given its slope from each place to the next (whole steps a place, falling
/// positive): the bumps in the slope.
///
/// A step is where the slope leaves the ground's and comes back to it, and
/// what the bump holds is the step's height. The ground's slope is the
/// slope with every bump narrower than twice [`TOP_BUMP`] places taken off
/// (a morphological opening: the least over the places round each place,
/// then the most of those), and it grows by no more than [`TOP_BEND`] from
/// one place to the next, so that a wall too tall to come back within the
/// places is a step as well. A slope that stays, however steep, has no
/// bump, and one that grows steadily has none: a plane seen from a tangent
/// plane that leans, and a ball, are the ground exactly (arithmetic: the
/// opening of a run that only rises is the run). A step is measured from
/// level ground or ground already falling, never from ground that rises to
/// it: past the lip of a bowl the plate lies level, which is a fall only
/// against the bowl's own side. A run of places that fall together by less
/// than half of [`TOP_LOW`] is the distance's own error: the lattice
/// interpolates a curved form in a plaid a cell across.
fn steps_in(slope: &[f32], first: usize, falls: bool) -> [f32; TOP_SIDE] {
    let n = slope.len() as isize;
    let bump = TOP_BUMP as isize;
    // Worked out from the bump's reach before `first`, which is as far back
    // as a place there is looked at from `first` on.
    let start = first as isize - bump;
    let count = (n - start) as usize;
    // Past either end of the line the slope is the slope at the end: a
    // slope still growing where the reading stops has not come back. (With
    // the places past the end left out, the last three of every line stood
    // over the three before them, and a plain ball read rims at the end of
    // its reach on every side: 0.19 of a top round the pole of a ball 6 mm
    // across under a 4 mm brush, `a_ball_is_no_top`.)
    let mut ground = [0.0_f32; TOP_SIDE + 5 * TOP_BUMP];
    for (at, slot) in ground[..count + 4 * TOP_BUMP].iter_mut().enumerate() {
        let place = start - 2 * bump + at as isize;
        *slot = slope[place.clamp(0, n - 1) as usize].max(0.0);
    }
    // The least round each place, from the bump's reach before `start` to
    // the bump's reach past the end.
    let mut worn = [0.0_f32; TOP_SIDE + 3 * TOP_BUMP];
    for (at, slot) in worn[..count + 2 * TOP_BUMP].iter_mut().enumerate() {
        *slot = ground[at..=at + 2 * TOP_BUMP].iter().fold(f32::INFINITY, |least, &s| least.min(s));
    }
    let mut out = [0.0_f32; TOP_SIDE + TOP_BUMP];
    let mut base = 0.0_f32;
    let (mut from, mut held, mut sharpest, mut before) = (0, 0.0_f32, 0.0_f32, 0.0_f32);
    for at in 0..=count {
        let over = if at < count {
            let opened =
                worn[at..=at + 2 * TOP_BUMP].iter().fold(f32::NEG_INFINITY, |most, &s| most.max(s));
            base = if at == 0 { opened } else { opened.min(base + TOP_BEND) };
            ground[at + 2 * TOP_BUMP] - base
        } else {
            0.0
        };
        if over > 1e-4 {
            out[at] = over;
            held += over;
            sharpest = sharpest.max(over - before);
            before = over;
            continue;
        }
        // The run of places that fell together ends here: it counts by
        // what it holds and, a fall, by how sharply it began.
        let eased = |x: f32| {
            let x = x.clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        };
        let sharp =
            if falls { eased((sharpest - TOP_GENTLE) / (TOP_BEND - TOP_GENTLE)) } else { 1.0 };
        let counts = eased((held - 0.5 * TOP_LOW) / (0.5 * TOP_LOW)) * sharp;
        for slot in &mut out[from..at] {
            *slot *= counts;
        }
        from = at + 1;
        (held, sharpest, before) = (0.0, 0.0, 0.0);
    }
    let mut steps = [0.0_f32; TOP_SIDE];
    steps[..count - TOP_BUMP].copy_from_slice(&out[TOP_BUMP..count]);
    steps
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
                        let read = far.sample(at).expect("within reach");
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
                let read = far.sample(at).expect("within reach");
                worst = worst.max((read - off).abs());
                let further = far.sample(at + way * 0.1).expect("within reach");
                assert!(further > read + 0.08, "the distance grows {read} to {further} at {at}");
            }
        }
        // Interpolated across half a millimetre over a curved surface.
        assert!(worst < 0.06, "a ball's distance was read {worst} mm out");
        assert!(far.sample(Vec3::splat(9.0)).is_none(), "far off reads a distance");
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
                closing.file(build_chunks(&volume, lattice, radius, &missing, true), 0);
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
