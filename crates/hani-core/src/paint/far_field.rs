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

use glam::{IVec3, Vec3};
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::brick::{BRICK_DIM, Brick};
use crate::volume::Volume;

/// Nodes along a block's edge. A block is the unit the lattice is stored
/// and flooded in, and no flood steps further than a block.
const BLOCK: i32 = 8;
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
        let over = there.div_euclid(IVec3::splat(BLOCK));
        let block = self.around[at][((over.x + 1) + (over.y + 1) * 3 + (over.z + 1) * 9) as usize];
        (block != NONE).then(|| (block as usize, local(there - over * BLOCK)))
    }

    /// The places of the blocks that meet `region`, on a lattice of
    /// `spacing`.
    fn meeting(&self, region: Region, spacing: f32) -> Vec<usize> {
        (0..self.order.len()).filter(|at| region.meets_block(self.order[*at], spacing)).collect()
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

    /// Whether `at` is in it, its upper faces left to the box beyond, so
    /// that boxes side by side share no node.
    fn holds_open(self, at: Vec3) -> bool {
        at.cmpge(self.lo).all() && at.cmplt(self.hi).all()
    }

    fn holds(self, at: Vec3) -> bool {
        at.cmpge(self.lo).all() && at.cmple(self.hi).all()
    }

    /// Whether any node of `block`, on a lattice of `spacing`, is in it.
    fn meets_block(self, block: IVec3, spacing: f32) -> bool {
        let lo = (block * BLOCK).as_vec3() * spacing;
        let hi = (block * BLOCK + IVec3::splat(BLOCK - 1)).as_vec3() * spacing;
        lo.cmple(self.hi).all() && hi.cmpge(self.lo).all()
    }
}
/// The distance to the surface on a lattice of `spacing` mm, out to `reach`
/// mm either side of it, worked out only where it has been asked for.
#[derive(Clone)]
pub(crate) struct FarField {
    spacing: f32,
    reach: f32,
    /// How far across a point may lie from where the distance is asked and
    /// still be taken by its tangent plane. See [`distance_to`].
    across: f32,
    /// The surface's points. Working a part out again adds the points it
    /// found and leaves the ones they replace, unread, until there are too
    /// many of those ([`Self::compact`]).
    seeds: Vec<Seed>,
    /// How many points were read at the last count.
    live_seeds: usize,
    blocks: Blocks,
    /// By block, the point of the surface nearest each node.
    nearest: Vec<[u32; BLOCK_NODES]>,
    /// By block, each node's distance to it, signed by the field, outside
    /// positive; NaN where no point is within the lattice's reach, or the
    /// node has not been worked out.
    signed: Vec<[f32; BLOCK_NODES]>,
    /// The chunks whose nodes are worked out.
    covered: FxHashSet<IVec3>,
    /// A chunk's edge, millimetres.
    chunk_mm: f32,
}

/// Nodes along a chunk's edge, and the fewest volume bricks. A lattice and
/// a closing are worked out a chunk at a time, each from the volume round
/// it alone, so a chunk carries a margin of the ball's reach worked out
/// with it and thrown away: a chunk of so many nodes keeps that margin in
/// proportion. Measured on the figure at a tenth of a millimetre, on a
/// machine shared with other work (`docs/PERFORMANCE.md`, the rolling
/// ball, round two): with chunks of one brick a first wash on the head
/// took 7.0 s and a local sculpt stroke's end 2.5 to 3.0 s; of six bricks,
/// 1.4 s and 1.0 to 1.2 s, the first stamp of a small brush dearer (4.7 s
/// against 1.8 for a 1 mm drybrush) and of a large one cheaper.
const CHUNK_NODES: f32 = 16.0;
const CHUNK_BRICKS: f32 = 6.0;

/// The chunks, of `chunk_mm` along an edge, that meet `region`.
fn chunks_meeting(region: Region, chunk_mm: f32) -> impl Iterator<Item = IVec3> {
    let lo = (region.lo / chunk_mm).floor().as_ivec3();
    let hi = (region.hi / chunk_mm).floor().as_ivec3();
    (lo.z..=hi.z).flat_map(move |z| {
        (lo.y..=hi.y).flat_map(move |y| (lo.x..=hi.x).map(move |x| IVec3::new(x, y, z)))
    })
}

/// The box of chunk `chunk`, millimetres.
fn chunk_box(chunk: IVec3, chunk_mm: f32) -> Region {
    let lo = chunk.as_vec3() * chunk_mm;
    Region { lo, hi: lo + Vec3::splat(chunk_mm) }
}

impl FarField {
    /// A lattice of `spacing` mm over `volume`, good to `reach` mm off its
    /// surface, with nothing worked out yet.
    pub(crate) fn empty(volume: &Volume, spacing: f32, reach: f32) -> Self {
        Self {
            spacing,
            reach,
            // A point is within seven tenths of a voxel across of the node
            // that holds it, and a node within half the diagonal of a cell
            // of where the distance is asked.
            across: 0.71 * volume.voxel_size() + 0.87 * spacing,
            seeds: Vec::new(),
            live_seeds: 0,
            blocks: Blocks::ordered(Vec::new()),
            nearest: Vec::new(),
            signed: Vec::new(),
            covered: FxHashSet::default(),
            chunk_mm: (CHUNK_NODES * spacing)
                .max(CHUNK_BRICKS * BRICK_DIM as f32 * volume.voxel_size()),
        }
    }

    /// The lattice over the whole of `volume`.
    #[cfg(test)]
    pub(crate) fn build(volume: &Volume, spacing: f32, reach: f32) -> Self {
        let mut field = Self::empty(volume, spacing, reach);
        if let Some(all) = volume_box(volume) {
            field.cover(volume, all);
        }
        field
    }

    /// Work out every chunk that meets `region` and is not yet. The tests'
    /// way in; the application's is [`Self::cover_closing`], which works out
    /// the lattice past each chunk of a closing it is asked for.
    #[cfg(test)]
    pub(crate) fn cover(&mut self, volume: &Volume, region: Region) {
        let missing: Vec<IVec3> = chunks_meeting(region, self.chunk_mm)
            .filter(|chunk| !self.covered.contains(chunk))
            .collect();
        self.work_chunks(volume, &missing);
        self.covered.extend(missing);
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
            let here = (origin + unlocal(index)).as_vec3() * self.spacing;
            let distance = distance_to(self.seeds[held as usize], here, self.across);
            if distance > self.reach {
                continue;
            }
            let inside = volume.sample_world(here) < 0.0;
            *slot = if inside { -distance } else { distance };
        }
        out
    }

    /// How far from a change in the surface a node's distance can change:
    /// a node takes a point no further than its reach, rounded over the
    /// slack, and the flood carries it no further than its band.
    fn margin(&self) -> f32 {
        self.reach + self.across + 2.0 * self.spacing
    }

    /// Work the lattice out again round `changed`, from the field as it is
    /// now: every chunk worked out before in which a node's distance can
    /// have changed. What a stroke's end does in place of a whole build.
    pub(crate) fn patch(&mut self, volume: &Volume, changed: Region) {
        let chunks: Vec<IVec3> = chunks_meeting(changed.grown(self.margin()), self.chunk_mm)
            .filter(|chunk| self.covered.contains(chunk))
            .collect();
        self.work_chunks(volume, &chunks);
    }

    /// Each of `chunks` worked out, across every core, and stored, with
    /// the blocks the surface has come into reach of.
    fn work_chunks(&mut self, volume: &Volume, chunks: &[IVec3]) {
        if chunks.is_empty() {
            return;
        }
        let worked: Vec<_> = chunks
            .par_iter()
            .map(|chunk| self.work_chunk(volume, chunk_box(*chunk, self.chunk_mm)))
            .collect();
        // The blocks the surface has come into reach of, added at once: the
        // index of every block is built again with them, and built again a
        // chunk at a time it was most of what a first stamp cost.
        let mut more: Vec<IVec3> = worked
            .iter()
            .flat_map(|(_, nodes)| nodes.iter().map(|(block, _)| *block))
            .filter(|block| !self.blocks.index.contains_key(block))
            .collect::<FxHashSet<_>>()
            .into_iter()
            .collect();
        if !more.is_empty() {
            more.sort_unstable_by_key(|block| (block.z, block.y, block.x));
            let mut order = std::mem::take(&mut self.blocks.order);
            order.extend(more);
            self.blocks = Blocks::ordered(order);
            self.nearest.resize(self.blocks.order.len(), [NONE; BLOCK_NODES]);
            self.signed.resize(self.blocks.order.len(), [f32::NAN; BLOCK_NODES]);
        }
        let mut rewritten = FxHashSet::default();
        for (chunk, (seeds, nodes)) in chunks.iter().zip(worked) {
            // What the chunk held is let go first: a block the surface has
            // left is not among the flood's.
            let written = chunk_box(*chunk, self.chunk_mm);
            for at in self.blocks.meeting(written, self.spacing) {
                let origin = self.blocks.order[at] * BLOCK;
                for (index, held) in self.nearest[at].iter_mut().enumerate() {
                    if written.holds_open((origin + unlocal(index)).as_vec3() * self.spacing) {
                        *held = NONE;
                    }
                }
                rewritten.insert(at);
            }
            let offset = self.seeds.len() as u32;
            for (block, writes) in nodes {
                let at = self.blocks.index[&block] as usize;
                for (index, held) in writes {
                    self.nearest[at][index] = if held == NONE { NONE } else { held + offset };
                }
                rewritten.insert(at);
            }
            self.seeds.extend(seeds);
        }
        let rewritten: Vec<usize> = rewritten.into_iter().collect();
        let signed: Vec<_> =
            rewritten.par_iter().map(|at| self.signed_block(volume, *at)).collect();
        for (at, block) in rewritten.into_iter().zip(signed) {
            self.signed[at] = block;
        }
        if self.seeds.len() > 2 * self.live_seeds.max(1024) {
            self.compact();
        }
    }

    /// The nodes of the chunk `written`, worked out from the points of the
    /// surface in the bricks round it, flooded over the blocks round those
    /// points: from the volume alone, so a chunk is the same whichever was
    /// asked for first (a path painted there and back again lays the same
    /// paint, which a lattice worked out a box at a time, the box being what
    /// was not yet, did not).
    #[allow(clippy::type_complexity)]
    fn work_chunk(
        &self,
        volume: &Volume,
        written: Region,
    ) -> (Vec<Seed>, Vec<(IVec3, Vec<(usize, u32)>)>) {
        let flooded = written.grown(self.reach + self.across + self.spacing);
        let band = (self.reach / self.spacing).ceil() as i32 + 1;
        let brick_mm = BRICK_DIM as f32 * volume.voxel_size();
        let seeds = seeds_of(volume, |origin_mm| {
            Region { lo: origin_mm, hi: origin_mm + Vec3::splat(brick_mm) }.meets(flooded)
        });
        let local = Blocks::of(
            blocks_round(&seeds, self.spacing, band)
                .into_iter()
                .filter(|block| flooded.meets_block(*block, self.spacing))
                .collect(),
        );
        let nearest = flood(&local, &seeds, self.spacing, band);
        let mut nodes = Vec::new();
        for (from, block) in local.order.iter().enumerate() {
            if !written.meets_block(*block, self.spacing) {
                continue;
            }
            let origin = *block * BLOCK;
            let writes: Vec<(usize, u32)> = nearest[from]
                .iter()
                .enumerate()
                .filter(|(index, _)| {
                    written.holds_open((origin + unlocal(*index)).as_vec3() * self.spacing)
                })
                .map(|(index, held)| (index, *held))
                .collect();
            if !writes.is_empty() {
                nodes.push((*block, writes));
            }
        }
        (seeds, nodes)
    }

    /// Drop the points no node holds. Until 2026-11-28 a lattice patched
    /// often enough was built whole again, which a lattice built only where
    /// it is read cannot be.
    fn compact(&mut self) {
        let mut moved = vec![NONE; self.seeds.len()];
        let mut kept = Vec::new();
        for block in &mut self.nearest {
            for held in block.iter_mut().filter(|held| **held != NONE) {
                let old = *held as usize;
                if moved[old] == NONE {
                    moved[old] = kept.len() as u32;
                    kept.push(self.seeds[old]);
                }
                *held = moved[old];
            }
        }
        self.live_seeds = kept.len();
        self.seeds = kept;
    }

    /// The signed distance at `at_mm`, millimetres, by trilinear
    /// interpolation of the nodes round it: what the tests hold the
    /// lattice to. `None` where a node holds none.
    #[cfg(test)]
    fn distance(&self, at_mm: Vec3) -> Option<f32> {
        let grid = at_mm / self.spacing;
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

    /// How far off the surface it holds the distance, millimetres.
    pub(crate) fn reach(&self) -> f32 {
        self.reach
    }

    /// The points where the distance crosses `target` along the edges from
    /// the nodes of the blocks at `places`.
    fn level(&self, places: &[usize], target: f32) -> Vec<Seed> {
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
                        let at_mm =
                            ((origin + within).as_vec3() + axis.as_vec3() * t) * self.spacing;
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
                        let normal = self
                            .gradient(at, within)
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

    /// The closing of the solid by a ball of `radius_mm`, and how convex
    /// the surface is at the ball's size, with nothing worked out yet. See
    /// [`Closing`].
    pub(crate) fn closing(&self, radius_mm: f32) -> Closing {
        Closing {
            spacing: self.spacing,
            radius: radius_mm,
            // The point a node holds is up to seven tenths of a cell across
            // from it, and the node up to the cell's half diagonal from
            // where the depth is read.
            across: self.across + 0.71 * self.spacing,
            index: self.blocks.index.clone(),
            outside: Vec::new(),
            live_seeds: 0,
            shut: Vec::new(),
            convex: Vec::new(),
            covered: FxHashSet::default(),
            chunk_mm: self.chunk_mm,
        }
    }

    /// How far past a region of the closing this lattice must be worked
    /// out for the closing to be: the ball's reach for the centres, and the
    /// convexity's stencil.
    fn feeds(&self, closing: &Closing) -> f32 {
        self.reach
            + 2.0 * self.spacing
            + stencil(closing.radius, self.spacing) as f32 * self.spacing
    }

    /// Work out every chunk of `closing` that meets `region` and is not yet,
    /// and this lattice first wherever those chunks read it: [`Self::feeds`]
    /// past the whole of each chunk and not only past `region`. (Past
    /// `region` alone, round two, a chunk reaching beyond what a stamp asked
    /// for was closed over a lattice not yet worked out at its far side,
    /// and kept: a seam in tone at every chunk face on the paint charts.)
    pub(crate) fn cover_closing(&mut self, volume: &Volume, closing: &mut Closing, region: Region) {
        let missing: Vec<IVec3> = chunks_meeting(region, closing.chunk_mm)
            .filter(|chunk| !closing.covered.contains(chunk))
            .collect();
        let feeds = self.feeds(closing);
        let reads: Vec<IVec3> = missing
            .iter()
            .flat_map(|chunk| {
                chunks_meeting(chunk_box(*chunk, closing.chunk_mm).grown(feeds), self.chunk_mm)
            })
            .filter(|chunk| !self.covered.contains(chunk))
            .collect::<FxHashSet<_>>()
            .into_iter()
            .collect();
        self.work_chunks(volume, &reads);
        self.covered.extend(reads);
        self.close_chunks(closing, &missing);
        closing.covered.extend(missing);
    }

    /// Work `closing`, made from this lattice, out again round `changed`:
    /// every chunk of it worked out before whose centres or convexity can
    /// have changed. After [`Self::patch`] with the same change.
    pub(crate) fn patch_closing(&self, closing: &mut Closing, changed: Region) {
        let chunks: Vec<IVec3> =
            chunks_meeting(changed.grown(2.0 * self.margin()), closing.chunk_mm)
                .filter(|chunk| closing.covered.contains(chunk))
                .collect();
        self.close_chunks(closing, &chunks);
    }

    /// Each of `chunks` of `closing` worked out, across every core, and
    /// stored.
    fn close_chunks(&self, closing: &mut Closing, chunks: &[IVec3]) {
        if chunks.is_empty() {
            return;
        }
        if closing.shut.len() < self.blocks.order.len() {
            closing.index = self.blocks.index.clone();
            closing.shut.resize(self.blocks.order.len(), [NONE; BLOCK_NODES]);
            closing.convex.resize(self.blocks.order.len(), [f32::NAN; BLOCK_NODES]);
        }
        let (radius, across, chunk_mm) = (closing.radius, closing.across, closing.chunk_mm);
        let worked: Vec<_> = chunks
            .par_iter()
            .map(|chunk| self.close_chunk(radius, across, chunk_box(*chunk, chunk_mm)))
            .collect();
        for (chunk, (outside, nodes)) in chunks.iter().zip(worked) {
            let written = chunk_box(*chunk, chunk_mm);
            for at in self.blocks.meeting(written, self.spacing) {
                let origin = self.blocks.order[at] * BLOCK;
                for index in 0..BLOCK_NODES {
                    if written.holds_open((origin + unlocal(index)).as_vec3() * self.spacing) {
                        closing.shut[at][index] = NONE;
                        closing.convex[at][index] = f32::NAN;
                    }
                }
            }
            let offset = closing.outside.len() as u32;
            for (at, writes) in nodes {
                for (index, held, convex) in writes {
                    closing.shut[at][index] = if held == NONE { NONE } else { held + offset };
                    closing.convex[at][index] = convex;
                }
            }
            closing.outside.extend(outside);
        }
        if closing.outside.len() > 2 * closing.live_seeds.max(1024) {
            closing.compact();
        }
    }

    /// One chunk of a closing by a ball of `radius_mm`, worked out from this
    /// lattice alone: the centres the chunk's nodes are nearest, and the
    /// convexity at those near the surface. Read only from the lattice in
    /// the chunk's reach, which is worked out the same whichever was asked
    /// first, so a chunk is the same whenever it is worked out.
    ///
    /// The ball's centre fits outside where the distance is at least the
    /// radius. That set is bounded by a level of the distance; the points
    /// where the level crosses an edge of the lattice are flooded as the
    /// surface's points were, and each node keeps the nearest. (The ball
    /// rolled inside was flooded the same way until round two and read what
    /// stands up; the convexity reads it now. See `paint/ball.rs`.)
    #[allow(clippy::type_complexity)]
    fn close_chunk(
        &self,
        radius_mm: f32,
        across: f32,
        written: Region,
    ) -> (Vec<Seed>, Vec<(usize, Vec<(usize, u32, f32)>)>) {
        let spacing = self.spacing;
        let k = stencil(radius_mm, spacing);
        let small = SMOOTHING * radius_mm;
        // The ball's centres for every node of the chunk, and the small
        // ball's for every node the convexity's stencil reads, up to the
        // stencil past the chunk.
        let region = written
            .grown((self.reach + spacing).max((k + 3) as f32 * spacing + small + self.across));
        let places = self.blocks.meeting(region, spacing);
        let level = |target: f32| -> Vec<Seed> {
            self.level(&places, target).into_iter().filter(|seed| region.holds(seed.at)).collect()
        };
        let outside = level(radius_mm);
        let smoothed = level(small);
        // The flood reaches as deep inside as the convexity's stencil reads.
        let near = -((k + 2) as f32) * spacing;
        let inside = |at: usize, index: usize| {
            region.holds((self.blocks.order[at] * BLOCK + unlocal(index)).as_vec3() * spacing)
        };
        let side: Vec<IVec3> = places
            .iter()
            .copied()
            .filter(|&at| {
                self.signed[at].iter().enumerate().any(|(index, d)| *d >= near && inside(at, index))
            })
            .map(|at| self.blocks.order[at])
            .collect();
        let local = Blocks::of(side);
        let band = (self.reach / spacing).ceil() as i32 + 1;
        let nearest = flood(&local, &outside, spacing, band);
        let small_band = (((k + 2) as f32 * spacing + small) / spacing).ceil() as i32 + 2;
        let small_nearest = flood(&local, &smoothed, spacing, small_band);
        // How far a node is from the surface closed by the small ball,
        // outside negative: its distance to the small ball's centre, less
        // its radius.
        let gap = |block: IVec3, within: IVec3| -> Option<f32> {
            // Where the small ball's centre can be, the closed surface is as
            // far as the surface is (its distance to the nearest centre is
            // nought there, not the distance to the set's edge, which read a
            // crest concave).
            let (whole, place) = self.blocks.find(block * BLOCK + within)?;
            let d = self.signed[whole][place];
            if d >= small {
                return Some(-d);
            }
            let (at, index) = local.find(block * BLOCK + within)?;
            let held = small_nearest[at][index];
            (held != NONE).then(|| {
                let here = (block * BLOCK + within).as_vec3() * spacing;
                distance_to(smoothed[held as usize], here, across) - small
            })
        };
        let h = k as f32 * spacing;
        let mut nodes = Vec::new();
        for (from, block) in local.order.iter().enumerate() {
            if !written.meets_block(*block, spacing) {
                continue;
            }
            let at = self.blocks.index[block] as usize;
            let mut writes = Vec::new();
            for (index, &held) in nearest[from].iter().enumerate() {
                let within = unlocal(index);
                if !written.holds_open((*block * BLOCK + within).as_vec3() * spacing) {
                    continue;
                }
                // How convex the surface is here, at the ball's size: the
                // sum of its curvatures (the Laplacian of the distance) by a
                // stencil of half the radius, times the radius: the radius
                // over the crest's on a crest, twice that on a dome. Of the
                // surface closed by a ball a quarter the size, so that a
                // flat with fine lines cut in it is a flat (by the surface's
                // own distance it read a fifth convex between lines 1.3 mm
                // apart). Not closed by the ball itself, which bridged the
                // gaps between close tubes and read their crests no more
                // convex than a flat: a 4 mm drybrush caught them in
                // blotches (round two's charts).
                let d = self.signed[at][index];
                let mut convex = f32::NAN;
                if d.abs() <= 2.0 * spacing
                    && let Some(here) = gap(*block, within)
                {
                    let mut sum = 0.0;
                    let mut whole = true;
                    for axis in [IVec3::X, IVec3::Y, IVec3::Z] {
                        for sign in [1, -1] {
                            let node = *block * BLOCK + within + axis * (k * sign);
                            let other = node.div_euclid(IVec3::splat(BLOCK));
                            match gap(other, node - other * BLOCK) {
                                Some(there) => sum += there - here,
                                None => whole = false,
                            }
                        }
                    }
                    if whole {
                        // The closed solid's gap grows inward, so a convex
                        // surface's is a crest: the sum is negative there.
                        convex = -radius_mm * sum / (h * h);
                    }
                }
                writes.push((index, held, convex));
            }
            nodes.push((at, writes));
        }
        (outside, nodes)
    }

    /// Bytes its nodes and points hold.
    pub(crate) fn resident_bytes(&self) -> usize {
        self.blocks.order.len() * (BLOCK_NODES * 8 + 27 * 4 + 32)
            + self.seeds.len() * std::mem::size_of::<Seed>()
    }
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

/// How deep a point of the surface lies under a ball of one radius rolled
/// over it, and how convex the surface is there at the ball's size: what
/// [`FarField::closing`] makes, worked out where it is read.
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
    spacing: f32,
    radius: f32,
    across: f32,
    index: FxHashMap<IVec3, u32>,
    outside: Vec<Seed>,
    /// How many centres were read at the last count.
    live_seeds: usize,
    shut: Vec<[u32; BLOCK_NODES]>,
    /// By block, how convex the surface is at each node near it, at the
    /// ball's size; NaN off it. See [`FarField::convexity`].
    convex: Vec<[f32; BLOCK_NODES]>,
    covered: FxHashSet<IVec3>,
    chunk_mm: f32,
}

impl Closing {
    /// The depth under the ball at `at_mm`, millimetres, nought or more,
    /// and the convexity there, unclamped; `None` where the lattice holds
    /// no block round it.
    pub(crate) fn depths(&self, at_mm: Vec3) -> Option<(f32, f32)> {
        let grid = at_mm / self.spacing;
        let base = grid.floor();
        let f = grid - base;
        let b = base.as_ivec3();
        let home = b.div_euclid(IVec3::splat(BLOCK));
        let within = b - home * BLOCK;
        let mut home_at = None;
        let (mut gap, mut gap_weight) = (0.0_f32, 0.0_f32);
        let (mut convex, mut convex_weight) = (0.0_f32, 0.0_f32);
        for corner in 0..8 {
            let offset = IVec3::new(corner & 1, corner >> 1 & 1, corner >> 2);
            let node = within + offset;
            let (at, index) = if node.cmplt(IVec3::splat(BLOCK)).all() {
                let at = match home_at {
                    Some(at) => at,
                    None => {
                        let at = *self.index.get(&home)? as usize;
                        home_at = Some(at);
                        at
                    }
                };
                (at, local(node))
            } else {
                let node = home * BLOCK + node;
                let block = node.div_euclid(IVec3::splat(BLOCK));
                (*self.index.get(&block)? as usize, local(node - block * BLOCK))
            };
            let weight = (if offset.x == 1 { f.x } else { 1.0 - f.x })
                * (if offset.y == 1 { f.y } else { 1.0 - f.y })
                * (if offset.z == 1 { f.z } else { 1.0 - f.z });
            let held = self.shut.get(at).map_or(NONE, |block| block[index]);
            if held != NONE {
                // The node's own distance to its centre, carried to the
                // point along the centre's normal: exact on a plane however
                // far across the centre lies, which the distance from the
                // point itself is not (it read a tilted flat 0.045 mm shut).
                let seed = self.outside[held as usize];
                let node = ((home * BLOCK + within + offset).as_vec3()) * self.spacing;
                let reading = distance_to(seed, node, self.across) - seed.normal.dot(at_mm - node);
                gap += weight * reading;
                gap_weight += weight;
            }
            let bent = self.convex.get(at).map_or(f32::NAN, |block| block[index]);
            if !bent.is_nan() {
                convex += weight * bent;
                convex_weight += weight;
            }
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
        Some((shut, convex))
    }

    /// Drop the centres no node holds. See [`FarField::compact`].
    fn compact(&mut self) {
        let mut moved = vec![NONE; self.outside.len()];
        let mut kept = Vec::new();
        for block in &mut self.shut {
            for held in block.iter_mut().filter(|held| **held != NONE) {
                let old = *held as usize;
                if moved[old] == NONE {
                    moved[old] = kept.len() as u32;
                    kept.push(self.outside[old]);
                }
                *held = moved[old];
            }
        }
        self.live_seeds = kept.len();
        self.outside = kept;
    }

    /// Whether every node in `region` is worked out.
    pub(crate) fn covers(&self, region: Region) -> bool {
        chunks_meeting(region, self.chunk_mm).all(|chunk| self.covered.contains(&chunk))
    }

    /// Bytes its nodes and points hold.
    pub(crate) fn resident_bytes(&self) -> usize {
        self.shut.len() * BLOCK_NODES * 8 + self.outside.len() * std::mem::size_of::<Seed>()
    }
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
    steps.push(1);
    for step in steps {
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
                        here.distance_squared(seeds[best as usize].at)
                    };
                    for dz in -1..=1 {
                        for dy in -1..=1 {
                            for dx in -1..=1 {
                                if dx == 0 && dy == 0 && dz == 0 {
                                    continue;
                                }
                                let offset = IVec3::new(dx, dy, dz) * step;
                                let Some((block, other)) = blocks.step(at, within, offset) else {
                                    continue;
                                };
                                let held = nearest[block][other];
                                if held == NONE || held == best {
                                    continue;
                                }
                                let gap = here.distance_squared(seeds[held as usize].at);
                                if gap < best_gap || (gap == best_gap && held < best) {
                                    best = held;
                                    best_gap = gap;
                                }
                            }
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
    (within.x + within.y * BLOCK + within.z * BLOCK * BLOCK) as usize
}

#[inline]
fn unlocal(index: usize) -> IVec3 {
    let index = index as i32;
    IVec3::new(index % BLOCK, (index / BLOCK) % BLOCK, index / (BLOCK * BLOCK))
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
                let far = FarField::build(&volume, 0.5, 3.0);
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
        let far = FarField::build(&volume, 0.5, 3.5);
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

    /// A closing worked out a chunk at a time reads what one worked out in
    /// a single chunk reads: no seam where two chunks meet. (Round two's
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
        let (spacing, reach) = (0.25, radius + 1.5 * 0.25);
        let all = Region { lo: Vec3::new(-4.5, -2.0, -4.5), hi: Vec3::new(4.5, 2.0, 4.5) };
        let read = |chunk_mm: f32| {
            let mut far = FarField::empty(&volume, spacing, reach);
            far.chunk_mm = chunk_mm;
            let mut closing = far.closing(radius);
            // A stamp's worth at a time, as a stroke asks, along x.
            for step in 0..9 {
                let x = all.lo.x + step as f32;
                let part = Region {
                    lo: Vec3::new(x, all.lo.y, all.lo.z),
                    hi: Vec3::new(x + 1.0, all.hi.y, all.hi.z),
                };
                far.cover_closing(&volume, &mut closing, part);
            }
            closing
        };
        let (chunked, whole) = (read(4.0), read(64.0));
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
