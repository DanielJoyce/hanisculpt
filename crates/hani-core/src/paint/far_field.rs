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
    fn grown(self, by: f32) -> Self {
        Self { lo: self.lo - Vec3::splat(by), hi: self.hi + Vec3::splat(by) }
    }

    fn meets(self, other: Region) -> bool {
        self.lo.cmple(other.hi).all() && self.hi.cmpge(other.lo).all()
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
/// mm either side of it.
#[derive(Clone)]
pub(crate) struct FarField {
    spacing: f32,
    reach: f32,
    /// How far across a point may lie from where the distance is asked and
    /// still be taken by its tangent plane. See [`distance_to`].
    across: f32,
    /// The surface's points. A patch adds the points of what it works out
    /// again and leaves the ones they replace, unread.
    seeds: Vec<Seed>,
    /// How many points a whole build found: what [`Self::worn`] is judged by.
    built_seeds: usize,
    blocks: Blocks,
    /// By block, the point of the surface nearest each node.
    nearest: Vec<[u32; BLOCK_NODES]>,
    /// By block, each node's distance to it, signed by the field, outside
    /// positive; NaN where no point is within the lattice's reach.
    signed: Vec<[f32; BLOCK_NODES]>,
}

impl FarField {
    /// The lattice of `spacing` mm over `volume`, good to `reach` mm off
    /// its surface.
    pub(crate) fn build(volume: &Volume, spacing: f32, reach: f32) -> Self {
        // A point is within seven tenths of a voxel across of the node that
        // holds it, and a node within half the diagonal of a cell of where
        // the distance is asked.
        let across = 0.71 * volume.voxel_size() + 0.87 * spacing;
        let seeds = seeds_of(volume, |_| true);
        let band = (reach / spacing).ceil() as i32 + 1;
        let blocks = Blocks::of(blocks_round(&seeds, spacing, band).into_iter().collect());
        let nearest = flood(&blocks, &seeds, spacing, band);
        let mut field = Self {
            spacing,
            reach,
            across,
            built_seeds: seeds.len(),
            seeds,
            blocks,
            nearest,
            signed: Vec::new(),
        };
        field.signed = (0..field.blocks.order.len())
            .into_par_iter()
            .map(|at| field.signed_block(volume, at))
            .collect();
        field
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

    /// Whether patches have left so many points unread that a whole build
    /// is due: three times what one found.
    pub(crate) fn worn(&self) -> bool {
        self.seeds.len() > 3 * self.built_seeds.max(1024)
    }

    /// Work the lattice out again round `changed`, from the field as it is
    /// now: every node whose distance can have changed, from the points of
    /// the surface that can be nearest it, flooded over the blocks round
    /// them. What the stroke's end does in place of a whole build. Gives
    /// the box of nodes worked out again.
    pub(crate) fn patch(&mut self, volume: &Volume, changed: Region) -> Region {
        let margin = self.margin();
        let written = changed.grown(margin);
        let flooded = written.grown(margin);
        let band = (self.reach / self.spacing).ceil() as i32 + 1;
        let brick_mm = BRICK_DIM as f32 * volume.voxel_size();
        let seeds = seeds_of(volume, |origin_mm| {
            Region { lo: origin_mm, hi: origin_mm + Vec3::splat(brick_mm) }.meets(flooded)
        });

        // Blocks the surface has come into reach of.
        let more: Vec<IVec3> = blocks_round(&seeds, self.spacing, band)
            .into_iter()
            .filter(|block| {
                !self.blocks.index.contains_key(block) && written.meets_block(*block, self.spacing)
            })
            .collect();
        if !more.is_empty() {
            let mut more = more;
            more.sort_unstable_by_key(|block| (block.z, block.y, block.x));
            let mut order = std::mem::take(&mut self.blocks.order);
            order.extend(more);
            self.blocks = Blocks::ordered(order);
            self.nearest.resize(self.blocks.order.len(), [NONE; BLOCK_NODES]);
            self.signed.resize(self.blocks.order.len(), [f32::NAN; BLOCK_NODES]);
        }

        // Flooded on their own: what lies beyond is not read.
        let places = self.blocks.meeting(flooded, self.spacing);
        let local_blocks = Blocks::of(places.iter().map(|at| self.blocks.order[*at]).collect());
        let nearest = flood(&local_blocks, &seeds, self.spacing, band);
        let offset = self.seeds.len() as u32;
        self.seeds.extend(seeds);
        let mut rewritten = Vec::new();
        for (from, block) in local_blocks.order.iter().enumerate() {
            if !written.meets_block(*block, self.spacing) {
                continue;
            }
            let at = self.blocks.index[block] as usize;
            let origin = *block * BLOCK;
            for (index, &held) in nearest[from].iter().enumerate() {
                let here = (origin + unlocal(index)).as_vec3() * self.spacing;
                if written.holds(here) {
                    self.nearest[at][index] = if held == NONE { NONE } else { held + offset };
                }
            }
            rewritten.push(at);
        }
        let signed: Vec<_> =
            rewritten.par_iter().map(|at| self.signed_block(volume, *at)).collect();
        for (at, block) in rewritten.into_iter().zip(signed) {
            self.signed[at] = block;
        }
        written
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
                        // drybrush of 2 mm found nothing proud on the edge
                        // of a cube.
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

    /// The closing and the opening of the solid by a ball of `radius_mm`.
    /// See [`Closing`].
    ///
    /// The ball's centre fits outside where the distance is at least the
    /// radius, and inside where it is at most minus the radius. Each of
    /// those sets is bounded by a level of the distance; the points where a
    /// level crosses an edge of the lattice are flooded as the surface's
    /// points were, and each node keeps the nearest.
    pub(crate) fn closing(&self, radius_mm: f32) -> Closing {
        let places: Vec<usize> = (0..self.blocks.order.len()).collect();
        let (outside, inside) = (self.level(&places, radius_mm), self.level(&places, -radius_mm));
        let mut shut = vec![[NONE; BLOCK_NODES]; places.len()];
        let mut proud = vec![[NONE; BLOCK_NODES]; places.len()];
        for (at, nearest) in self.flood_over(&self.side(&places, 1.0), &outside) {
            shut[at] = nearest;
        }
        for (at, nearest) in self.flood_over(&self.side(&places, -1.0), &inside) {
            proud[at] = nearest;
        }
        Closing {
            spacing: self.spacing,
            radius: radius_mm,
            across: self.across,
            index: self.blocks.index.clone(),
            built_seeds: outside.len() + inside.len(),
            outside,
            inside,
            shut,
            proud,
        }
    }

    /// Of the blocks at `places`, those with a node on the `sign` side of
    /// the surface or within two nodes of it: all that a closing's flood on
    /// that side is read at. Flooding only those halved what a closing
    /// cost.
    fn side(&self, places: &[usize], sign: f32) -> Vec<usize> {
        let near = -2.0 * self.spacing;
        places
            .iter()
            .copied()
            .filter(|&at| self.signed[at].iter().any(|distance| distance * sign >= near))
            .collect()
    }

    /// `seeds` flooded over the blocks at `places` and no others, as each
    /// block's place and its nodes' nearest.
    fn flood_over(&self, places: &[usize], seeds: &[Seed]) -> Vec<(usize, [u32; BLOCK_NODES])> {
        let band = (self.reach / self.spacing).ceil() as i32 + 1;
        let local = Blocks::of(places.iter().map(|at| self.blocks.order[*at]).collect());
        let nearest = flood(&local, seeds, self.spacing, band);
        local.order.iter().map(|block| self.blocks.index[block] as usize).zip(nearest).collect()
    }

    /// `closing`, made from this lattice, worked out again round
    /// `written`, the box of nodes [`Self::patch`] worked out again: as the
    /// patch does, every node whose nearest centre can have moved, from the
    /// crossings that can be nearest it.
    pub(crate) fn patch_closing(&self, closing: &mut Closing, written: Region) {
        let margin = self.margin();
        let rewrite = written.grown(margin);
        let flooded = rewrite.grown(margin);
        if closing.shut.len() < self.blocks.order.len() {
            closing.index = self.blocks.index.clone();
            closing.shut.resize(self.blocks.order.len(), [NONE; BLOCK_NODES]);
            closing.proud.resize(self.blocks.order.len(), [NONE; BLOCK_NODES]);
        }
        let places = self.blocks.meeting(flooded, self.spacing);
        let outside = self.level(&places, closing.radius);
        let inside = self.level(&places, -closing.radius);
        let spacing = self.spacing;
        let nodes_of = |at: usize| {
            let origin = self.blocks.order[at] * BLOCK;
            (0..BLOCK_NODES)
                .filter(move |index| rewrite.holds((origin + unlocal(*index)).as_vec3() * spacing))
        };
        for &at in &places {
            for index in nodes_of(at) {
                closing.shut[at][index] = NONE;
                closing.proud[at][index] = NONE;
            }
        }
        let moved = |held: u32, offset: u32| if held == NONE { NONE } else { held + offset };
        let offset = closing.outside.len() as u32;
        for (at, nearest) in self.flood_over(&self.side(&places, 1.0), &outside) {
            for index in nodes_of(at) {
                closing.shut[at][index] = moved(nearest[index], offset);
            }
        }
        let offset = closing.inside.len() as u32;
        for (at, nearest) in self.flood_over(&self.side(&places, -1.0), &inside) {
            for index in nodes_of(at) {
                closing.proud[at][index] = moved(nearest[index], offset);
            }
        }
        closing.outside.extend(outside);
        closing.inside.extend(inside);
    }

    /// Bytes its nodes and points hold.
    pub(crate) fn resident_bytes(&self) -> usize {
        self.blocks.order.len() * (BLOCK_NODES * 8 + 27 * 4 + 32)
            + self.seeds.len() * std::mem::size_of::<Seed>()
    }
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
/// over it, and how far it stands out of the ball rolled inside: what
/// [`FarField::closing`] makes.
///
/// Each node holds the nearest point of where the ball's centre can be,
/// outside and in. A point's depth is its distance to the nearest of those
/// the eight nodes round it hold, less the radius: the distance to the
/// points themselves and not an interpolation of the nodes' distances, so
/// that it is as sharp as the surface is wherever the lattice's spacing,
/// and a lattice can be as coarse as the ball is smooth.
#[derive(Clone)]
pub(crate) struct Closing {
    spacing: f32,
    radius: f32,
    across: f32,
    index: FxHashMap<IVec3, u32>,
    /// How many centres a whole build found. See [`Closing::worn`].
    built_seeds: usize,
    outside: Vec<Seed>,
    inside: Vec<Seed>,
    shut: Vec<[u32; BLOCK_NODES]>,
    proud: Vec<[u32; BLOCK_NODES]>,
}

impl Closing {
    /// The two depths at `at_mm`, millimetres, nought or more; `None`
    /// where the lattice holds no block round it.
    pub(crate) fn depths(&self, at_mm: Vec3) -> Option<(f32, f32)> {
        let b = (at_mm / self.spacing).floor().as_ivec3();
        let home = b.div_euclid(IVec3::splat(BLOCK));
        let within = b - home * BLOCK;
        let mut home_at = None;
        let (mut shut, mut proud) = ((f32::INFINITY, NONE), (f32::INFINITY, NONE));
        for corner in 0..8 {
            let node = within + IVec3::new(corner & 1, corner >> 1 & 1, corner >> 2);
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
            for (held, seeds, best) in [
                (self.shut[at][index], &self.outside, &mut shut),
                (self.proud[at][index], &self.inside, &mut proud),
            ] {
                if held != NONE && held != best.1 {
                    let gap = distance_to(seeds[held as usize], at_mm, self.across);
                    if gap < best.0 {
                        *best = (gap, held);
                    }
                }
            }
        }
        // No centre within the flood's reach. Outside, that is a crevice
        // deeper than the lattice reaches (a groove three voxels wide and
        // 1.5 mm deep under a ball of a millimetre read open, and a large
        // sponge painted its floor): as deep as the ball is wide, which
        // every reading of depth takes for all the way down. Inside it is
        // a form thinner than the ball, which it cannot be rolled inside
        // at all, and reads as nothing proud (see `docs/STUDIO-PLAN.md`,
        // the rolling ball, not done).
        let depth = |(gap, held): (f32, u32), none: f32| {
            if held == NONE { none } else { (gap - self.radius).max(0.0) }
        };
        Some((depth(shut, self.radius), depth(proud, 0.0)))
    }

    /// Whether patches have left so many centres unread that a whole
    /// build is due, as [`FarField::worn`].
    pub(crate) fn worn(&self) -> bool {
        self.outside.len() + self.inside.len() > 3 * self.built_seeds.max(1024)
    }

    /// Bytes its nodes and points hold.
    pub(crate) fn resident_bytes(&self) -> usize {
        self.shut.len() * BLOCK_NODES * 8
            + (self.outside.len() + self.inside.len()) * std::mem::size_of::<Seed>()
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
}
