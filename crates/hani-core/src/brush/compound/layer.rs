// SPDX-License-Identifier: AGPL-3.0-only

//! A stroke that lays one layer: a brush with build-up off.
//!
//! A brush builds up: every stamp works
//! on what the last one left, so a stroke that dwells, or crosses itself,
//! is taller there. That is what clay does and it is the default. With
//! build-up off a stroke lays **one layer**, as tall where it crossed
//! itself three times as where it passed once, and how tall is set by the
//! strength and not by how long the hand stayed.
//!
//! # How
//!
//! The way the paint brush lays its coat ([`crate::paint::stroke`]), and by
//! the same two means:
//!
//! * **Every stamp works from the field as it was before the stroke**, and
//!   not from what the stamps before it left. That field costs nothing to
//!   keep: it is the stroke's own undo record, read back
//!   ([`Volume::snapshot_before`]).
//! * **Each voxel keeps the most any stamp has given it**, and a stamp
//!   writes a voxel only when it gives it more. So a voxel holds what the
//!   one stamp that covered it best made of the field before the stroke,
//!   and a second pass over the same ground, which gives nothing more,
//!   writes nothing.
//!
//! One thing the paint brush did not need. A stamp is aimed at a surface,
//! and under a stroke that has already raised it the surface as it is NOW
//! is not the one the stroke was aimed at. A brush that levels to a plane
//! held off the surface would climb its own work, clay on clay, and each
//! stamp's plane would tilt with whatever the last one left. Seen on a
//! screen before this was understood, three passes of clay with build-up
//! off were a strip of rubble.
//!
//! **So the stamps of a layer are aimed at the surface as it was before
//! the stroke, and that is the caller's to do**: the centre where the
//! pointer's ray meets that surface ([`Volume::sample_world_before`]), and
//! the normal the way that surface faces
//! ([`Volume::gradient_world_before`]). The application does both. A
//! centre that is off that surface by some voxels all the same is put
//! back on it along the stamp's normal ([`settled`]), which is right for a
//! stamp that arrives square on its own work and is all this module can do
//! without knowing where the pointer is. (Working out the way the surface
//! used to face from the stamp, here, was built first. It had to treat any
//! difference between the stamp's normal and the surface as it is now as a
//! pen's lean, and so a second pass over a stroke was steered by the
//! first.)
//!
//! # A line is one footprint, swept
//!
//! As the paint brush found: keep the most any
//! stamp gives each voxel, and the middle of a line gets all of a stamp
//! where a stamp landed and a little less half way to the next, which is
//! ribs along the stroke. Seen on a screen here too. So the stamps of a
//! line are joined: each one's footprint is the brush swept from where the
//! last was put down to where this one is, and a voxel is weighed by how
//! far it is from that step of the stroke's line and not from either end
//! of it. A brush set down in separate dabs ([`Layer::begin`]) is not
//! joined, which is what makes them separate.
//!
//! **What "one layer" can and cannot promise of a line.** A brush that
//! dwells leaves the field the same to the bit: each voxel is what the one
//! stamp that covered it best made of it. Dabs set down over the same
//! ground in another order do too: a dab has a voxel when it gives it more, by
//! however little, and of two that give it alike to the bit the one that moves it
//! further has it ([`goes_before`]). The first to come had it, for as long as
//! the next gave no more than [`MORE`] over it, and at a brush of 36 on the
//! tests' ball of 30, where two dabs face 2.4 radians apart, that was 2.39 voxels
//! one way or the other (issue 384). A smoothing is the same to 0.00001 of a
//! voxel (measured), its blur adding the same numbers up in another order, for
//! as long as the dabs are of one size. Where the pen sets the size of a brush
//! that smooths it is not the same: the blur is as wide as the stamp it is made
//! with, so the last to change a spot says how far it is smoothed from (1.35
//! voxels at most for Draw with half a smooth at 36, by the pen from 0.4 of that).
//! That is of dabs that go one way, as a stroke's all do: one that takes away
//! leaves out what is empty already and does not say what it would have given
//! it (`brush/skip.rs`), and so one that adds could have it after.
//!
//! A line walked back over itself is one layer too, no taller anywhere, but
//! not to the bit: a step of the line
//! is measured across the way its LATER end faces, and walked the other
//! way that is the other end. On a surface that curves the two differ by
//! the turn of the surface between two stamps, and a few voxels at the
//! flanks take their value from the other stamp.
//!
//! # A layer's footprint is measured across the surface
//!
//! A brush that builds up weighs a voxel by how far it is from the stamp's
//! centre, in any direction: its footprint is a ball. For a stamp that
//! moves the surface a voxel that is the same as measuring across the
//! surface. A layer may be half a radius tall, and the top of it is then
//! half a radius from the centre however near the axis it is: weighed by
//! the ball, the layer falls short of what its strength says, by an eighth
//! at a strength of a half (2.19 voxels for 2.5, which is what the first
//! test of this found). So a layer weighs a voxel by how far it is from the
//! stamp's AXIS, and its footprint is a cylinder, cut off by a ball big
//! enough to hold the layer ([`REACH`]).
//!
//! # How tall a layer is
//!
//! A stamp of a brush that builds up moves the surface a voxel at most,
//! because stamps overlap and what each does compounds
//! ([`super::super::MAX_STAMP_VOXELS`]). A layer is laid once, from a clean
//! field, so that limit is not its limit:
//!
//! * a **push** moves the surface [`LAYER_DEPTH`] of the radius at full
//!   strength, in the middle of the stroke;
//! * a blend toward the **plane**, and a **pinch**, are what
//!   [`LAYER_STAMPS`] stamps of the brush would have come to, which is how
//!   many a stroke lays across any one point at upstream's spacing. So
//!   clay with build-up off reaches its plane at a strength of a quarter
//!   and lays a strip of one thickness from there up;
//! * a **smoothing** goes toward where a blur of the layer as laid puts
//!   the surface, a blur as wide as the brush's size says, and in the
//!   middle of the stroke as much of the way there as that many stamps are
//!   worth (`smoothing_share`): all of it from a strength of a quarter up,
//!   as clay reaches its plane. See below;
//! * an **inflation** is an offset of the level set, and the field is only
//!   kept three voxels either side of the surface, so it is the push's
//!   depth and no more than [`MOST_OFFSET_VOXELS`].
//!
//! # What a layer's smoothing is
//!
//! `brush/reach/laid.rs`. Smoothing is the one action that is its own
//! repetition: a stamp of Smooth moves the surface a voxel at most, and a
//! stroke of it smooths because its stamps follow one another. A layer's
//! stamps do not, and for as long as a layer's smoothing was a stamp's, one
//! blend toward the mean of the six neighbours made before the blend toward
//! the plane, it did next to nothing: a knob two voxels tall under a layer
//! of Smooth was left 1.78 of them, and a strip of clay was the same strip
//! whatever its smoothing was set to, the plane having had the last word.
//! The maintainer, 2026-12-13: "When using layer instead of build up for
//! sculpt brushes, the smooth slider appears to have no effect", "Clay
//! strips is where smoothing seems to work very poorly", and then the rule:
//! "Smooth for every brush should be the last step. So each brush should
//! follow the same order of operations."
//!
//! So a stamp of a brush that smooths is laid in two steps:
//!
//! 1. **The layer, with no smoothing in it**: the reads from somewhere
//!    else, the offset, the blend toward the plane, in that order, as a
//!    brush that does not smooth lays it. What each voxel was left holding
//!    is kept for the length of the stroke (`Layer::plain`), with how much
//!    of the way its smoothing is to go, beside the most any stamp has
//!    given it.
//! 2. **The smoothing of what was laid.** Where a stamp changed the layer,
//!    and as far round that as the change shows through the blur, the
//!    layer as laid is blurred, and every voxel the stroke has covered
//!    goes from what was laid on it toward where the blur puts the
//!    surface, as much of the way as the stamp that gave it the most said
//!    (`smoothing_share`).
//!
//! The field after a stamp is made from what was laid and how far each
//! voxel's smoothing goes, and from nothing else: not from the field the
//! stamp found, which is the last stamp's smoothing. The blur reads what
//! was laid where anything was and the field only where nothing was, and a
//! voxel is written from what was laid on it. So a stamp that gives
//! nothing more changes nothing, to the bit, and takes neither step two nor
//! a copy; and dabs of one size set down in any order smooth the same,
//! wherever what they lay and how far each voxel's smoothing goes are the
//! same. Those are the plain layer's to keep, and it keeps them (above).
//!
//! Built first: what was laid written back into the field, over the box
//! the smoothing is made in, for the blur to read. A review found what
//! that missed. The blur reads a margin past that box, where the field
//! held the smoothing of the stamps before, so nine dabs of Smooth set
//! down forwards and backwards differed at 3150 voxels by up to 0.0126 of
//! one.
//!
//! What that makes of each brush: a layer of Smooth alone takes down what
//! is under it; a layer that pushes is rounded where it meets the surface,
//! and what was rough under it is smooth on top of it; a strip of clay
//! loses the corner of its edge and whatever its plane did not cover.
//!
//! One thing was built first and dropped: a smoothing worked out from the
//! field before the stroke and added to what the other actions read. It
//! smoothed the ground and left the layer's own shape alone, so on a strip
//! of clay, whose plane covers the ground, it still showed nothing.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use contracts::debug_requires;
use glam::{IVec3, Vec3};
use rustc_hash::FxHashMap;

use super::super::alpha::Alpha;
use super::super::reach::{LaidScratch, UNLAID, laid_margin};
use super::super::skip::{Skipping, Stamped};
use super::super::{BrushDirection, BrushScratch, PINCH_PULL_VOXELS, Stamp, Symmetry, admit};
use super::{Compound, Frame, Side};
use crate::brick::{BRICK_DIM, BRICK_VOXELS, BrickCoord, INSIDE, OUTSIDE, brick_index};
use crate::brush::footprint::Footprint;
use crate::volume::{BrickPreview, BrickVerdict, Held, Volume, VoxelEdit};

/// How far a push at full strength moves the surface in the middle of a
/// layer, as a share of the brush's radius.
///
/// Half: a layer as tall as its brush is wide would be a wall, and the
/// brush's reach is a ball of its radius, so the top of anything taller
/// than this is outside what the brush can write.
pub const LAYER_DEPTH: f32 = 0.5;

/// How many stamps of a brush that builds up a layer's blends, its pinch
/// and its smoothing are worth.
///
/// A stroke lays a stamp every quarter of a radius ([`super::super::Brush::spacing`]),
/// and with upstream's smooth falloff the weights of the stamps that reach
/// any one point on its line come to four: 1 at the point, and 0.844, 0.5
/// and 0.156 from the three either side. So this is one pass of the brush.
pub const LAYER_STAMPS: f32 = 4.0;

/// The most an inflation may offset the level set in one layer, in voxels.
///
/// The field is kept to three voxels either side of the surface
/// ([`OUTSIDE`]). An offset of more than that turns every clamped value
/// the brush can reach to the other sign, which is a ball of solid the
/// size of the brush and not an inflation.
pub const MOST_OFFSET_VOXELS: f32 = 2.0;

/// How far from a stamp's centre a layer's stamp may write, in radii: a
/// ball that holds a cylinder of the brush's radius and a layer either way
/// of its middle, with room for a curved surface to fall away under it.
const REACH: f32 = std::f32::consts::SQRT_2;

/// By how much a stamp of a line has to give a voxel more than it has been
/// given before it writes it, as a share of all a stamp can give.
///
/// Not nothing, because a second pass over the same ground does not give
/// exactly what the first did: the same step of the line walked the other
/// way finds each voxel's foot on it a rounding apart. Without this a
/// pass that gives nothing more rewrote a scatter of voxels by the last
/// bit of their values, which is no harm to the surface and a whole
/// undo record's worth of bricks marked changed. A dab set down again gives
/// what it did to the bit, and needs none.
const MORE: f32 = 1.0e-4;

/// How near the axis of the brush a pinch may read from, as a share of how
/// far from it the voxel is. Less than all of it, so that a pinch gathers
/// the surface toward the axis and never reads from across it.
const MOST_PULL: f32 = 0.75;

/// What one stroke of a layer brush has given each voxel so far.
///
/// Kept for the length of a stroke: [`Layer::begin`] when it starts.
#[derive(Debug)]
pub struct Layer {
    /// The most any stamp of the stroke has given each voxel, as the bits
    /// of an `f32`, by brick. Atoms because a stamp is laid across every
    /// core: each voxel is visited by one of them, so there is nothing to
    /// order, only something to be allowed to write through a shared
    /// reference.
    coverage: FxHashMap<BrickCoord, Box<[AtomicU32]>>,
    /// Whether the stroke is a line, its stamps joined, and not separate
    /// dabs.
    line: bool,
    /// Where the last stamp of a line was put down: the stroke's own, and
    /// each of its mirrors'.
    last: [Option<Vec3>; Symmetry::MAX_TWINS],
    /// The widest any stamp of the stroke may be: see [`Layer::up_to`].
    widest: f32,
    /// What each voxel the stroke has covered was left holding by the
    /// layer before any of it was smoothed, as the bits of an `f32`, by
    /// brick, and [`UNLAID`] for a voxel that has not been laid on; and
    /// after a brick's voxels, how much of the way each one's smoothing
    /// goes. Kept only by a brush that smooths: its smoothing is made from
    /// this and from nothing else, and the field holds the result.
    plain: FxHashMap<BrickCoord, Box<[AtomicU32]>>,
    /// The working memory of the blurred copies a brush that smooths reads.
    /// See `brush/reach/laid.rs`.
    smoothing: LaidScratch,
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            coverage: FxHashMap::default(),
            line: false,
            last: [None; Symmetry::MAX_TWINS],
            widest: 0.0,
            plain: FxHashMap::default(),
            smoothing: LaidScratch::default(),
        }
    }
}

impl Layer {
    pub fn new() -> Self {
        Self::default()
    }

    /// A new stroke: nothing covered yet. `line` for a stroke whose stamps
    /// are near enough to read as one line, and are joined into one; not
    /// for a brush set down in separate dabs.
    pub fn begin(&mut self, line: bool) {
        self.coverage.clear();
        self.line = line;
        self.last = [None; Symmetry::MAX_TWINS];
        self.widest = 0.0;
        self.plain.clear();
    }

    /// Say how wide a stamp of this stroke may be, for one whose stamps are
    /// not all of a size: a pen that sizes them by how hard it is pressed.
    ///
    /// A stamp leaves out the voxels too deep for it to change, and with them
    /// what it would have given them. A wider one after it moves the surface
    /// further, and then wrote there what the harder stamp before it should
    /// have kept it from: a shell of material, with a gap of the depth the
    /// narrow one had stopped at under it (issue 565).
    pub fn up_to(&mut self, radius: f32) {
        self.widest = self.widest.max(radius);
    }

    /// How wide a stamp of this stroke has been said to be able to be.
    pub fn widest(&self) -> f32 {
        self.widest
    }

    /// How many bricks the stroke has covered any of.
    pub fn bricks(&self) -> usize {
        self.coverage.len()
    }

    /// How many blurred copies of a layer a brush that smooths has had
    /// made, over every stroke: one for each stamp that changed what was
    /// laid. What a test and a measurement count.
    pub fn copies_made(&self) -> usize {
        self.smoothing.made()
    }
}

/// Each voxel is read and written by the one thread that visits it.
const RELAXED: Ordering = Ordering::Relaxed;

/// Where a voxel is in its brick's array.
#[inline]
fn local_index(voxel: IVec3, coord: BrickCoord) -> usize {
    let local = voxel - coord.origin();
    brick_index(local.x as usize, local.y as usize, local.z as usize)
}

/// A brick of coverage with nothing covered.
fn blank() -> Box<[AtomicU32]> {
    (0..BRICK_VOXELS).map(|_| AtomicU32::new(0)).collect()
}

/// A brick of what was laid with nothing laid: what each voxel was left
/// holding, and after those how much of the way its smoothing goes.
fn unlaid() -> Box<[AtomicU32]> {
    (0..2 * BRICK_VOXELS)
        .map(|index| AtomicU32::new(if index < BRICK_VOXELS { UNLAID } else { 0 }))
        .collect()
}

/// The bricks of coverage one stamp can reach, and of what was laid, laid
/// out as a box so that a voxel finds its own without a hash, and made as
/// they are first written so that a brick the stamp gives nothing to costs
/// nothing.
struct Reach {
    lo: IVec3,
    size: IVec3,
    bricks: Vec<OnceLock<Box<[AtomicU32]>>>,
    /// What was laid, for a brush that smooths: see [`Layer::plain`].
    plain: Vec<OnceLock<Box<[AtomicU32]>>>,
    /// Which of them this stamp has given a voxel more than it had.
    won: Vec<AtomicBool>,
}

impl Reach {
    /// Take the coverage of the bricks in a voxel box out of the layer, and
    /// what was laid on them.
    fn take(layer: &mut Layer, lo: IVec3, hi: IVec3) -> Self {
        let lo = BrickCoord::containing(lo).0;
        let size = BrickCoord::containing(hi).0 - lo + IVec3::ONE;
        let count = (size.x * size.y * size.z) as usize;
        let mut reach = Self {
            lo,
            size,
            bricks: Vec::with_capacity(count),
            plain: Vec::with_capacity(count),
            won: (0..count).map(|_| AtomicBool::new(false)).collect(),
        };
        for index in 0..count {
            let coord = reach.coord(index);
            let (cell, plain) = (OnceLock::new(), OnceLock::new());
            // A cell just made holds nothing, so neither can fail.
            if let Some(held) = layer.coverage.remove(&coord) {
                let _ = cell.set(held);
            }
            if let Some(held) = layer.plain.remove(&coord) {
                let _ = plain.set(held);
            }
            reach.bricks.push(cell);
            reach.plain.push(plain);
        }
        reach
    }

    /// Hand the coverage back, with whatever the stamp added.
    fn give_back(self, layer: &mut Layer) {
        let coords: Vec<BrickCoord> =
            (0..self.bricks.len()).map(|index| self.coord(index)).collect();
        for ((cell, plain), coord) in self.bricks.into_iter().zip(self.plain).zip(coords) {
            if let Some(held) = cell.into_inner() {
                layer.coverage.insert(coord, held);
            }
            if let Some(held) = plain.into_inner() {
                layer.plain.insert(coord, held);
            }
        }
    }

    fn coord(&self, index: usize) -> BrickCoord {
        let index = index as i32;
        let (x, rest) = (index % self.size.x, index / self.size.x);
        let (y, z) = (rest % self.size.y, rest / self.size.y);
        BrickCoord(self.lo + IVec3::new(x, y, z))
    }

    #[inline]
    fn index(&self, coord: BrickCoord) -> usize {
        let at = coord.0 - self.lo;
        (at.x + self.size.x * (at.y + self.size.y * at.z)) as usize
    }

    /// Whether anything has been laid on a brick by a brush that smooths.
    fn is_laid(&self, coord: BrickCoord) -> bool {
        self.plain[self.index(coord)].get().is_some()
    }

    /// Which brick a voxel is in, and where in it.
    #[inline]
    fn place(&self, voxel: IVec3) -> (usize, usize) {
        let coord = BrickCoord::containing(voxel);
        (self.index(coord), local_index(voxel, coord))
    }

    /// Where the most each voxel of a brick has been given is kept, from the
    /// one at `local` on.
    #[inline]
    fn slots(&self, (brick, local): (usize, usize)) -> &[AtomicU32] {
        &self.bricks[brick].get_or_init(blank)[local..]
    }

    /// Keep what a stamp has laid on a voxel and how much of the way its
    /// smoothing goes there, and that it has laid something in the voxel's
    /// brick.
    #[inline]
    fn lay(&self, (brick, local): (usize, usize), laid: f32, share: f32) {
        let held = self.plain[brick].get_or_init(unlaid);
        held[local].store(laid.to_bits(), RELAXED);
        held[BRICK_VOXELS + local].store(share.to_bits(), RELAXED);
        // Read first: a flag every core writes at every voxel is a line of
        // memory passed between them.
        if !self.won[brick].load(RELAXED) {
            self.won[brick].store(true, RELAXED);
        }
    }

    /// What was laid on a voxel, where anything was, and how much of the
    /// way its smoothing goes: what the stamp that gave it the most said.
    #[inline]
    fn laid(&self, voxel: IVec3) -> Option<(f32, f32)> {
        let (brick, local) = self.place(voxel);
        let held = self.plain[brick].get()?;
        let bits = held[local].load(RELAXED);
        (bits != UNLAID).then(|| {
            (f32::from_bits(bits), f32::from_bits(held[BRICK_VOXELS + local].load(RELAXED)))
        })
    }

    /// What was laid on a brick, a voxel's bits in the brick's order and
    /// [`UNLAID`] where nothing was: `None` for a brick this stamp did not
    /// take, and `Some(None)` for one it took that has nothing laid on it.
    fn plain_of(&self, coord: BrickCoord) -> Option<Option<&[AtomicU32]>> {
        let at = coord.0 - self.lo;
        if at.cmplt(IVec3::ZERO).any() || at.cmpge(self.size).any() {
            return None;
        }
        Some(self.plain[self.index(coord)].get().map(|held| &held[..BRICK_VOXELS]))
    }

    /// The voxel box of the bricks this stamp has laid anything on, within
    /// the stamp's own box `lo` to `hi`, and nothing where it has laid
    /// nothing.
    fn changed(&self, lo: IVec3, hi: IVec3) -> Option<(IVec3, IVec3)> {
        let mut found: Option<(IVec3, IVec3)> = None;
        for (index, won) in self.won.iter().enumerate() {
            if !won.load(RELAXED) {
                continue;
            }
            let coord = self.coord(index);
            let (from, to) = (coord.origin().max(lo), coord.max_voxel().min(hi));
            found = Some(match found {
                Some((low, high)) => (low.min(from), high.max(to)),
                None => (from, to),
            });
        }
        found
    }
}

/// A stamp's centre put back along its normal onto the surface as it was
/// before the open stroke.
///
/// The field says how far off its surface a point is, up to three voxels,
/// so each step lands on the surface when it is that near and three voxels
/// nearer when it is not. `rise` is how far the stroke can have moved the
/// surface, in voxels, and sets how many steps are worth taking.
fn settled(volume: &Volume, centre: Vec3, normal: Vec3, rise: f32) -> Vec3 {
    let voxel_size = volume.voxel_size();
    let steps = (rise / OUTSIDE).ceil() as usize + 3;
    let mut at = centre;
    for _ in 0..steps {
        let off = volume.sample_world_before(at);
        if off.abs() < 0.01 {
            break;
        }
        at -= normal * (off * voxel_size);
    }
    // A point that never came within the band (a stamp given a centre far
    // off any surface) is left where it was given.
    if volume.sample_world_before(at).abs() < 1.0 { at } else { centre }
}

/// How much of the way to where the blur puts the surface a voxel goes:
/// `amount` is the stamp's strength times the brush's smoothing, and
/// `shape` how much of the stamp the voxel has, from nothing at the rim of
/// the brush to all of it, the strength left out.
///
/// **How far, in the middle**, is worth [`LAYER_STAMPS`] stamps, as a
/// layer's blend toward a plane is, so that a brush smooths all of the way
/// at the strength it levels all of the way: a strip of clay at a strength
/// of 0.3 with all of its smoothing. Tried first, and too little there:
/// what is left to go after that many stamps that each go their weight of
/// what is left, which at that strength is three quarters of the way, and
/// the strip's facets still showed in a picture of it.
///
/// **Where** is the brush's own shape, and not the weight, which has the
/// strength in it. A share worked out from the weight gets to all of the
/// way a little in from the rim of a strong brush, and what the blur takes
/// off a surface that curves (a fifth of a voxel off the fixture's ball)
/// was then taken off in the last quarter of the radius: a faint line
/// round the stroke, seen in a picture of one. A strip of clay is meant to
/// have an edge. A smoothing is not. The shape is taken twice over, what
/// is left after two goes of it, so that the flanks of a strip are
/// smoothed nearly as its top is.
///
/// The mask is in neither: what is free of a voxel multiplies the share
/// once, as it does what is laid there. Inside the shape's curve a voxel
/// half masked had three quarters of its smoothing (found by a review).
#[inline]
fn smoothing_share(amount: f32, shape: f32) -> f32 {
    let rest = (1.0 - shape).clamp(0.0, 1.0);
    (amount * LAYER_STAMPS).clamp(0.0, 1.0) * (1.0 - rest * rest)
}

/// Whether of two dabs that weigh a voxel alike the first has it and not the
/// second, each given as what it lays there and how much of the way its
/// smoothing goes: the one that moves it further from what it held `before` the
/// stroke. Past that something fixed, so that no two that differ go before each
/// other and the order the dabs came in is never asked.
fn goes_before(one: (f32, f32), other: (f32, f32), before: f32) -> bool {
    let key = |(laid, share): (f32, f32)| [(laid - before).abs(), -laid, share];
    key(one) > key(other)
}

/// A layer's edit: what it makes of a row of voxels from what each held before
/// the stroke, a brick's row or part of one.
struct Laying<F>(F);

impl<F> VoxelEdit for Laying<F>
where
    F: Fn(IVec3, &mut [f32], Option<Held<'_>>, IVec3, f32) -> bool + Sync,
{
    const SINCE: bool = true;

    fn voxel(&self, _: IVec3, _: Vec3, value: f32, _: f32) -> f32 {
        debug_assert!(false, "a layer is laid from what a voxel held before the stroke");
        value
    }

    #[inline]
    fn since(
        &self,
        first: IVec3,
        values: &mut [f32],
        before: Option<Held<'_>>,
        local: IVec3,
        _voxel_size: f32,
        free: f32,
    ) -> bool {
        (self.0)(first, values, before, local, free)
    }
}

impl Compound {
    /// Lay one stamp of a stroke that lays one layer, plus its mirrors when
    /// symmetry is on. See the module documentation.
    #[allow(clippy::too_many_arguments)]
    pub fn lay_symmetric(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        tip: Option<&Alpha>,
        symmetry: Symmetry,
        centre: Vec3,
        layer: &mut Layer,
        scratch: &mut BrushScratch,
    ) {
        self.lay_symmetric_where(
            volume,
            stamp,
            tip,
            symmetry,
            centre,
            layer,
            scratch,
            Skipping::On,
        );
    }

    /// [`Compound::lay_symmetric`], with the option of visiting every brick
    /// of each box whether it can change or not, as
    /// [`crate::brush::Brush::apply_symmetric_where`] has. Nothing outside
    /// the tests asks for [`Skipping::Off`].
    #[allow(clippy::too_many_arguments)]
    pub(in crate::brush) fn lay_symmetric_where(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        tip: Option<&Alpha>,
        symmetry: Symmetry,
        centre: Vec3,
        layer: &mut Layer,
        scratch: &mut BrushScratch,
        skipping: Skipping,
    ) {
        for (which, (_, twin)) in symmetry.twins(centre).stamps(stamp).enumerate() {
            self.lay_one(volume, &twin, tip, layer, which, scratch, skipping);
        }
    }

    /// Lay one stamp of a stroke that lays one layer.
    pub fn lay(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        tip: Option<&Alpha>,
        layer: &mut Layer,
        scratch: &mut BrushScratch,
    ) {
        self.lay_one(volume, stamp, tip, layer, 0, scratch, Skipping::On);
    }

    /// Lay one stamp of the stroke, or of one of its mirrors: `which` says
    /// whose line it carries on.
    ///
    /// Not one loop for each set of actions, as [`Compound::apply`] is: a
    /// layer's stamp also reads the field before the stroke and keeps what
    /// each voxel has been given, and what asking about each action at
    /// each voxel costs beside those is in `what_a_layer_costs`.
    #[debug_requires(self.actions.is_legal(), "a brush's amounts are within what a brush can be")]
    #[debug_requires(
        volume.is_recording(),
        "a layer is laid over the field as it was before the stroke, which is the open stroke's \
         undo record: with no stroke open every stamp would build on the last"
    )]
    #[allow(clippy::too_many_arguments)]
    fn lay_one(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        tip: Option<&Alpha>,
        layer: &mut Layer,
        which: usize,
        scratch: &mut BrushScratch,
        skipping: Skipping,
    ) {
        let actions = self.actions;
        if self.radius <= 0.0
            || self.strength <= 0.0
            || stamp.pressure <= 0.0
            || actions.is_nothing()
        {
            return;
        }

        // A frame's kept stamps of Smooth have their wider move made first.
        // See `brush/door.rs`.
        scratch.finish_frame(volume);

        let voxel_size = volume.voxel_size();
        let radius = self.radius;
        let inverse_radius = 1.0 / radius;
        // No more than all of a layer, however hard the brush is set.
        let gain = crate::brush::gain(self.strength, stamp.pressure);
        // How far a push moves the surface at full weight, in voxels, and
        // an inflation.
        let depth = radius / voxel_size * LAYER_DEPTH;
        let offset = depth.min(MOST_OFFSET_VOXELS);
        let direction = stamp.direction;
        let normal = stamp.normal;

        // The stamp, back on the surface it was aimed at.
        let levels = actions.level != 0.0;
        let rise = gain * depth * actions.push.abs()
            + gain * offset * actions.inflate.abs()
            + if levels { actions.plane.abs() * radius / voxel_size } else { 0.0 };
        let centre = settled(volume, stamp.centre, normal, rise);
        // Where the line came from, if this stamp carries one on. A stamp
        // a long way from the last is not carrying on a line: the pointer
        // left the model and came back to it somewhere else.
        let near_last = layer.last[which].filter(|last| last.distance(centre) < radius * 2.0);
        let came_from = near_last.filter(|last| layer.line && *last != centre);
        layer.last[which] = Some(centre);
        let line = layer.line;

        let pinch_turn = match direction {
            BrushDirection::Subtract if actions.only_pinches() => -1.0,
            _ => 1.0,
        };
        let plane_point = if actions.plane != 0.0 {
            centre + normal * (radius * actions.plane * direction.outward_sign())
        } else {
            centre
        };

        let pull = PINCH_PULL_VOXELS * LAYER_STAMPS;
        // How far from itself a voxel is read under a brush of `radius` at
        // this stamp's gain, in voxels.
        let reads_to = |radius: f32| {
            let radius = radius / voxel_size;
            let share = super::GATHER * LAYER_STAMPS * gain * actions.gather.abs();
            let gathered = super::gather_reach(radius, share, pull);
            let pushed = actions.push.abs() * radius * LAYER_DEPTH;
            gain * (pushed + actions.pinch.abs() * pull) + gathered
        };
        let reach_voxels = reads_to(radius);
        let reach = reach_voxels * voxel_size;
        let within = radius * REACH;
        let extent = Vec3::splat(within);
        // The box of the whole step, from where the line came from to here.
        let start = came_from.unwrap_or(centre);
        let (box_lo, box_hi) = (start.min(centre), start.max(centre));
        let stepped = start.distance(centre);
        let (lo, hi) = volume.voxel_bounds(box_lo - extent, box_hi + extent);
        let read_extent = extent + Vec3::splat(reach);
        let (read_lo, read_hi) = volume.voxel_bounds(box_lo - read_extent, box_hi + read_extent);
        // A brush that smooths lays its layer plain and smooths what was
        // laid, last: see the module documentation. `margin` is how far a
        // change to what was laid shows through the blur, in voxels.
        let smooths = actions.smooth != 0.0;
        let margin = if smooths { laid_margin(radius / voxel_size) } else { 0 };

        let pattern = self.pattern.prepare(voxel_size, stamp);
        let slope = self.profile.slope();
        let frame = Frame::of(stamp);

        let around = IVec3::splat(margin);
        let taken = Reach::take(layer, lo - around, hi + around);
        let covering = &taken;

        // Which bricks of the box can change at all: the generic brush's
        // own answer, less the plane. See `brush/skip.rs`.
        //
        // No plane: a stamp writes a voxel only where it gives more than
        // any stamp before it, so a stamp that leaves a voxel out must
        // also leave it out of `most`, which only a voxel that keeps its
        // value whatever the stamp's weight and plane can afford. A brick
        // left out because this stamp's plane lies beyond it is not one:
        // a weaker stamp after it, its plane tilted to reach the brick,
        // would write what the stroke with nothing left out would not.
        let verdict = Stamped {
            skipping,
            voxel_size,
            // From the nearer end of the step, a point the brush reaches
            // from anywhere on it: no part of the step is further from both
            // ends than its middle.
            ends: [centre, start],
            reach: within + stepped * 0.5,
            alone: actions.alone(direction),
            plane: None,
            layer: true,
        };
        let decide = |preview: &BrickPreview| verdict.of(preview);

        // How near a brick holding something else a voxel of a brick deep
        // inside or far outside has to be for the stamp to visit it. For a
        // brush that smooths, further than its reads go: the blur may put
        // the surface within the band of a voxel that far from where it
        // was, and such a voxel has to have been given its weight by every
        // stamp that reached it, or what it is smoothed by would hang on
        // which stamp came first.
        //
        // Asked of the widest stamp of the stroke and not of this one: a
        // voxel left out has not been given its weight, and a wider stamp
        // after it, reading from further, would write there under it
        // ([`Layer::up_to`]). But at this stamp's gain: a stamp pressed
        // harder reads from further only where it weighs more than this one
        // can anywhere, and there it has the voxel either way.
        //
        // Smooth by itself asks no further than a brick away, though its blur
        // is made over more from about 45 voxels up: at 100, asking in full
        // made a stamp 130 ms and not 105. That is right to 0.00001 of a voxel
        // for one dab, and not for a stroke whose size a pen changes, where it
        // was seen to be out by up to 0.96 over two or three dabs and 2.17 over
        // twelve (issue 874). What does anything else as well asks in full: its
        // push takes the surface to bricks further off, and held to a brick it
        // was out by up to 3.2 voxels.
        let widest = radius.max(layer.widest);
        let read_voxels = reads_to(widest).ceil() as i32 + 1;
        let near = if smooths {
            let blurred = read_voxels + laid_margin(widest / voxel_size) + OUTSIDE as i32;
            let nothing_else = super::Actions { smooth: 0.0, ..actions }.is_nothing();
            if nothing_else { blurred.min(BRICK_DIM as i32) } else { blurred }
        } else {
            read_voxels
        };
        let planned = volume.plan_edit(lo, hi, near, true, decide);
        // A copy of the field as it was before the stroke, for a brush that
        // reads it from somewhere else. What the voxel itself held is in the
        // stroke's record.
        let warps = actions.push != 0.0 || actions.pinch != 0.0 || actions.gather != 0.0;
        if warps {
            let reads = reach_voxels.ceil() as i32 + 1;
            volume.snapshot_before_for(&planned, read_lo, read_hi, reads, &mut scratch.region);
        }
        let region = &scratch.region;
        let print = Footprint {
            centre,
            came_from,
            normal,
            within_squared: within * within,
            inverse_radius,
            slope,
            gain,
        };
        let plain = pattern.is_off() && tip.is_none();
        let lay = Laying(|first: IVec3, values: &mut [f32], held: Option<Held>, local, free| {
            if free <= 0.0 {
                return false;
            }
            let mut weights = [0.0_f32; BRICK_DIM];
            let weights = &mut weights[..values.len()];
            print.weights(first, voxel_size, weights);
            if !plain {
                for (step, weight) in weights.iter_mut().enumerate().filter(|(_, w)| **w > 0.0) {
                    let position = (first + IVec3::X * step as i32).as_vec3() * voxel_size;
                    *weight *= pattern.weight(position);
                    if let Some(image) = tip {
                        *weight *= frame.height(image, position - centre, inverse_radius);
                    }
                }
            }
            // Before a brick of the layer is asked for: one is made for it.
            if weights.iter().all(|weight| *weight <= 0.0) {
                return false;
            }
            let (brick, row): (usize, usize) = covering.place(first);
            let slots = &covering.slots((brick, row))[..weights.len()];
            let mut changed = false;
            for (step, &patterned) in
                weights.iter().enumerate().filter(|(_, weight)| **weight > 0.0)
            {
                let voxel = first + IVec3::X * step as i32;
                let position = voxel.as_vec3() * voxel_size;
                let weight: f32 = patterned * free;

                // Only a stamp that gives the voxel more than any before it
                // writes it, and what it writes is made from the field as
                // it was before the stroke.
                let most = &slots[step];
                let given = f32::from_bits(most.load(RELAXED));
                if if line { weight <= given + MORE } else { weight < given } {
                    continue;
                }
                let value = values[step];
                let before = held.map_or(value, |held| held.at(local + IVec3::X * step as i32));
                let mut held = before;

                if warps {
                    let (_, across) = print.off(position);
                    let mut from = position;
                    if actions.push != 0.0 {
                        from -= normal
                            * (weight
                                * depth
                                * voxel_size
                                * direction.outward_sign()
                                * actions.push);
                    }
                    if actions.pinch != 0.0 {
                        let lateral = -across;
                        let off_axis = lateral.length();
                        if let Some(to_axis) = lateral.try_normalize() {
                            let far = (weight * pull * voxel_size * actions.pinch.abs())
                                .min(off_axis * MOST_PULL);
                            from += to_axis * (far * pinch_turn * actions.pinch.signum());
                        }
                    }
                    if actions.gather != 0.0 {
                        // From further off the line by a share of how far
                        // off it the voxel is: `super::GATHER`. A layer's
                        // foot is on the stroke's line already, so `across`
                        // is the way off it.
                        let share =
                            (super::GATHER * LAYER_STAMPS * weight * pinch_turn * actions.gather)
                                .clamp(-super::MOST_GATHER, super::MOST_GATHER);
                        from += (across * share).clamp_length_max(pull * voxel_size);
                    }
                    // Or the read is off the edge of the copy.
                    debug_assert!(
                        from.distance(position) <= reach * 1.001 + voxel_size * 1.0e-3,
                        "a read {} off, of a reach of {reach}",
                        from.distance(position)
                    );
                    held = region.sample(from / voxel_size);
                }
                if actions.inflate != 0.0 {
                    held += direction.field_sign() * weight * offset * actions.inflate;
                }
                if levels {
                    let plane = (position - plane_point).dot(normal) / voxel_size;
                    let share = (patterned * actions.level * LAYER_STAMPS).min(1.0);
                    let blended = held + (plane - held) * share;
                    let adds = match direction {
                        BrushDirection::Add => true,
                        BrushDirection::Subtract => false,
                    };
                    let kept = match (actions.side, adds) {
                        (Side::Both, _) => blended,
                        (Side::Fill, true) | (Side::Cut, false) => blended.min(held),
                        (Side::Fill, false) | (Side::Cut, true) => blended.max(held),
                    };
                    held = admit(held, kept.clamp(INSIDE, OUTSIDE), free);
                }
                held = held.clamp(INSIDE, OUTSIDE);
                // The mask comes in once, as it does to what was laid.
                let share = if smooths {
                    smoothing_share(gain * actions.smooth, patterned / gain) * free
                } else {
                    0.0
                };
                // Two dabs that give it alike, to the bit.
                if weight == given {
                    let kept = if smooths { covering.laid(voxel) } else { Some((value, 0.0)) };
                    if kept.is_some_and(|kept| !goes_before((held, share), kept, before)) {
                        continue;
                    }
                }
                most.store(weight.to_bits(), RELAXED);
                // What a brush that smooths has laid here, kept: the field
                // will hold the smoothing of it.
                if smooths {
                    covering.lay((brick, row + step), held, share);
                }
                if held != value {
                    values[step] = held;
                    changed = true;
                }
            }
            changed
        });
        volume.write_planned(planned, verdict.settled(), lay);

        // The smoothing, last, of what has been laid: where this stamp
        // changed it, and as far round that as the change shows through
        // the blur. A stamp that gave no voxel more than it had changed
        // nothing that the smoothing is made from.
        if let Some((changed_lo, changed_hi)) = covering.changed(lo, hi).filter(|_| smooths) {
            let (lo, hi) = (changed_lo - around, changed_hi + around);
            let mut copies = std::mem::take(&mut layer.smoothing);
            {
                // The blur is of what was laid, and of the field where
                // nothing has been: never of the field where something
                // has, which holds the smoothing the stamps before this
                // one left. It reads further than the bricks this stamp
                // took, into what the stroke laid before.
                let rest = &layer.plain;
                let laid = |coord: BrickCoord| match covering.plain_of(coord) {
                    Some(here) => here,
                    None => rest.get(&coord).map(|held| &held[..BRICK_VOXELS]),
                };
                let blurred = copies.ready(volume, Some(&laid), radius / voxel_size, (lo, hi));
                let blurred = &blurred;
                volume.edit_voxels_where(
                    lo,
                    hi,
                    0,
                    false,
                    crate::Settled::NONE,
                    |preview: &BrickPreview| match preview.uniform {
                        _ if !covering.is_laid(preview.coord) => BrickVerdict::Skip,
                        // Deep inside or far outside, and the blurred
                        // surface nowhere near: it stays as it is. (A
                        // voxel of it that was laid on either holds the
                        // same end of the band or goes all of the way to
                        // it: nothing between two values no greater than
                        // the end is the end.)
                        Some(value)
                            if (value == INSIDE || value == OUTSIDE)
                                && blurred.holds(preview.lo, preview.hi, value) =>
                        {
                            BrickVerdict::Skip
                        }
                        _ => BrickVerdict::Whole,
                    },
                    move |voxel, _, value, _| {
                        // Made from what was laid, and not from what the
                        // voxel holds, which is the last smoothing.
                        let Some((laid, share)) = covering.laid(voxel) else {
                            return value;
                        };
                        if share <= 0.0 {
                            laid
                        } else if share >= 1.0 {
                            blurred.distance(voxel.as_vec3())
                        } else {
                            laid + (blurred.distance(voxel.as_vec3()) - laid) * share
                        }
                    },
                );
            }
            layer.smoothing = copies;
        }
        taken.give_back(layer);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Actions, Profile, Shape};
    use super::*;
    use crate::mask::PROTECTED;
    use crate::pattern::Pattern;
    use crate::testing::assert_same_field;

    const CENTRE: Vec3 = Vec3::splat(48.0);
    const RADIUS: f32 = 30.0;

    /// The generic brush's fixture: a ball of thirty voxels, a voxel a
    /// unit, far enough from the origin to straddle brick boundaries.
    fn ball() -> Volume {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(CENTRE, RADIUS);
        volume.take_dirty(&mut Vec::new());
        volume
    }

    fn brush(actions: Actions, radius: f32, strength: f32) -> Compound {
        Compound {
            actions,
            radius,
            strength,
            profile: Profile::default(),
            pattern: Pattern::default(),
        }
    }

    /// Directions from the ball's centre along a stroke over its top, a
    /// quarter of `radius` apart, which is upstream's spacing.
    fn path(radius: f32, stamps: usize) -> Vec<Vec3> {
        let step = radius * 0.25 / RADIUS;
        (0..stamps)
            .map(|index| {
                let angle = (index as f32 - (stamps - 1) as f32 / 2.0) * step;
                Vec3::new(angle.sin(), angle.cos(), 0.0)
            })
            .collect()
    }

    /// A stamp on the fresh ball's surface, out along `towards`.
    fn stamp(towards: Vec3) -> Stamp {
        Stamp::new(CENTRE + towards * RADIUS, towards, BrushDirection::Add).with_tangent(Vec3::X)
    }

    /// How far out along `towards` the surface is from where the fresh
    /// ball has it, in voxels: found by walking out from well inside until
    /// the field changes sign.
    fn rise(volume: &Volume, towards: Vec3) -> f32 {
        let mut last = (RADIUS - 12.0, volume.sample_world(CENTRE + towards * (RADIUS - 12.0)));
        assert!(last.1 < 0.0, "the walk began outside the model");
        let mut along = last.0;
        while along < RADIUS + 20.0 {
            along += 0.125;
            let value = volume.sample_world(CENTRE + towards * along);
            if value >= 0.0 {
                let share = last.1 / (last.1 - value);
                return last.0 + (along - last.0) * share - RADIUS;
            }
            last = (along, value);
        }
        panic!("no surface along {towards}");
    }

    /// One stroke of `passes` passes over `stamps`, laid as a line of one
    /// layer.
    fn laid(compound: &Compound, stamps: &[Stamp], passes: usize) -> Volume {
        laid_as(true, compound, stamps, passes)
    }

    /// One stroke of `passes` passes over `stamps`, there and back as a
    /// hand scrubs, laid as one layer: a line, or separate dabs.
    fn laid_as(line: bool, compound: &Compound, stamps: &[Stamp], passes: usize) -> Volume {
        let mut volume = ball();
        let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
        volume.begin_stroke();
        layer.begin(line);
        for pass in 0..passes {
            // There and back, as a hand scrubs.
            let mut there: Vec<&Stamp> = stamps.iter().collect();
            if pass % 2 == 1 {
                there.reverse();
            }
            for stamp in there {
                compound.lay(&mut volume, stamp, None, &mut layer, &mut scratch);
            }
        }
        volume.end_stroke();
        volume
    }

    /// The same, with build-up on.
    fn built(compound: &Compound, stamps: &[Stamp], passes: usize) -> Volume {
        let mut volume = ball();
        let mut scratch = BrushScratch::new();
        volume.begin_stroke();
        for _ in 0..passes {
            for stamp in stamps {
                compound.apply(&mut volume, stamp, None, &mut scratch);
            }
        }
        volume.end_stroke();
        volume
    }

    /// The most two fields differ by anywhere near the stroke, in voxels.
    fn most_apart(one: &Volume, other: &Volume) -> f32 {
        let mut most = 0.0_f32;
        for z in 10..90 {
            for y in 40..100 {
                for x in 10..90 {
                    let voxel = IVec3::new(x, y, z);
                    most = most.max((one.sample_voxel(voxel) - other.sample_voxel(voxel)).abs());
                }
            }
        }
        most
    }

    /// A layer is as tall as the strength says, in the middle of a stamp
    /// and of a stroke, and a brush that dwells lays no more of it. With
    /// build-up on the same dwelling is taller for every stamp.
    #[test]
    fn a_layer_is_as_tall_as_its_strength_says_however_long_the_brush_dwells() {
        let (radius, strength) = (10.0, 0.5);
        let draw = brush(Actions::DRAW, radius, strength);
        let top = Vec3::Y;
        let expected = radius * LAYER_DEPTH * strength;

        let once = laid(&draw, &[stamp(top)], 1);
        let tall = rise(&once, top);
        assert!((tall - expected).abs() < 0.2, "one stamp rose {tall} voxels, not {expected}");
        let dwelt = laid(&draw, &[stamp(top)], 30);
        assert_same_field(&once, &dwelt, "thirty stamps in one place and one");

        // Along a stroke the middle of it is the same height, and so is
        // the middle of one scrubbed there and back and there again. Not
        // to the bit, for a line: see the module documentation. The same
        // stamps set down as dabs are, in whatever order.
        let stamps: Vec<Stamp> = path(radius, 9).into_iter().map(stamp).collect();
        let stroke = laid(&draw, &stamps, 1);
        let along = rise(&stroke, top);
        assert!((along - expected).abs() < 0.2, "a stroke rose {along} voxels, not {expected}");
        let scrubbed = laid(&draw, &stamps, 3);
        let (again, apart) = (rise(&scrubbed, top), most_apart(&stroke, &scrubbed));
        assert!((again - along).abs() < 0.02, "scrubbed, it is {again} voxels and not {along}");
        assert!(apart < 0.1, "scrubbing a line moved the field by {apart} voxels somewhere");
        assert_same_field(
            &laid_as(false, &draw, &stamps, 1),
            &laid_as(false, &draw, &stamps, 3),
            "dabs set down three times and once",
        );
        // A line has no ribs: half way between two stamps it is as tall as
        // it is at a stamp. The same stamps as dabs are not joined, and
        // are lower there.
        let towards = path(radius, 9);
        let half_way = (towards[4] + towards[5]).normalize();
        let (at, between) = (rise(&stroke, towards[4]), rise(&stroke, half_way));
        assert!((at - between).abs() < 0.02, "{at} voxels at a stamp and {between} between two");
        let dabbed = laid_as(false, &draw, &stamps, 1);
        let dip = rise(&dabbed, towards[4]) - rise(&dabbed, half_way);
        assert!(dip > 0.03, "dabs a quarter of a radius apart dip only {dip} voxels between");

        // Control: build-up on, the same dwelling is taller each time.
        let (one, thirty) = (built(&draw, &[stamp(top)], 1), built(&draw, &[stamp(top)], 30));
        assert!(rise(&thirty, top) > rise(&one, top) + 2.0, "build-up did not build up");

        // Half the strength is half the layer, and the invert key cuts
        // one as deep as it would have been tall.
        let half = laid(&brush(Actions::DRAW, radius, strength / 2.0), &[stamp(top)], 1);
        assert!((rise(&half, top) - expected / 2.0).abs() < 0.2, "{}", rise(&half, top));
        let cut = Stamp { direction: BrushDirection::Subtract, ..stamp(top) };
        let sunk = rise(&laid(&draw, &[cut], 4), top);
        assert!((sunk + expected).abs() < 0.2, "a cut went {sunk} voxels, not {}", -expected);
    }

    /// A stamp that arrives on what the stroke has already built is put
    /// back on the surface as it was, so the stroke does not climb its own
    /// work.
    #[test]
    fn a_stamp_is_put_back_on_the_surface_as_it_was_before_the_stroke() {
        let (radius, strength) = (10.0, 0.5);
        let draw = brush(Actions::DRAW, radius, strength);
        let top = Vec3::Y;
        let mut volume = ball();
        let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
        volume.begin_stroke();
        layer.begin(true);
        draw.lay(&mut volume, &stamp(top), None, &mut layer, &mut scratch);
        // Where a ray from the camera would now land: on top of the layer.
        let raised = rise(&volume, top);
        assert!(raised > 2.0, "the fixture's layer is only {raised} voxels tall");
        let on_the_layer = CENTRE + top * (RADIUS + raised);
        let back = settled(&volume, on_the_layer, top, raised + 1.0);
        let off = (back - (CENTRE + top * RADIUS)).length();
        assert!(off < 0.05, "put back {off} voxels from the surface as it was");
        // From under it too, which is where a cut leaves the pointer.
        let under = settled(&volume, CENTRE + top * (RADIUS - 5.0), top, 6.0);
        assert!((under - (CENTRE + top * RADIUS)).length() < 0.05);
        // And a point nowhere near any surface is left where it was.
        let nowhere = CENTRE + top * (RADIUS + 40.0);
        assert_eq!(settled(&volume, nowhere, top, 2.0), nowhere);
        // The surface as it was still faces the way it did, under the
        // layer: on the shoulder of it, where the surface as it is now
        // leans away.
        let aside = Vec3::new(0.2, 0.98, 0.0).normalize();
        let shoulder = CENTRE + aside * (RADIUS + rise(&volume, aside));
        let leaning = volume.gradient_world(shoulder);
        assert!(leaning.dot(aside) < 0.99, "the fixture's shoulder does not lean: {leaning}");
        let faced = volume.gradient_world_before(CENTRE + aside * RADIUS);
        assert!(faced.dot(aside) > 0.995, "faced {faced}, and the ball there faces {aside}");
        volume.end_stroke();

        // Clay is the brush that shows why. Its plane is held off the
        // surface and faces the way the stamp does, so a stamp aimed at
        // the top of its own strip would hold the plane that much higher
        // again, tilted with whatever the strip's top is.
        // A smaller brush than the one above, for a ball of thirty voxels:
        // each stamp's plane touches the ball at its own centre, and with
        // a brush a third of the ball across the planes of two stamps a
        // quarter of a radius apart are most of a voxel apart at the rim.
        let radius = 5.0;
        let clay = brush(Actions::CLAY, radius, strength);
        let ridden = |layered: bool, passes: usize| {
            let mut volume = ball();
            let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
            volume.begin_stroke();
            layer.begin(true);
            for pass in 0..passes {
                let mut there = path(radius, 9);
                if pass % 2 == 1 {
                    there.reverse();
                }
                for towards in there {
                    // Where the application aims a stamp. With build-up on,
                    // at the surface as it is now, facing the way it faces
                    // now. For a layer, along the same ray, at the surface
                    // as it was and facing the way that faces.
                    let stamp = if layered {
                        let at = CENTRE + towards * RADIUS;
                        Stamp::new(at, volume.gradient_world_before(at), BrushDirection::Add)
                    } else {
                        let at = CENTRE + towards * (RADIUS + rise(&volume, towards));
                        Stamp::new(at, volume.gradient_world(at), BrushDirection::Add)
                    };
                    if layered {
                        clay.lay(&mut volume, &stamp, None, &mut layer, &mut scratch);
                    } else {
                        clay.apply(&mut volume, &stamp, None, &mut scratch);
                    }
                }
            }
            volume.end_stroke();
            volume
        };
        // At this strength a layer of clay reaches its plane: a strip as
        // thick as the plane is held proud.
        let strip = ridden(true, 1);
        let thick = rise(&strip, top);
        let plane = radius * 0.35;
        assert!((thick - plane).abs() < 0.3, "a strip of clay is {thick} voxels, not {plane}");
        let again = ridden(true, 3);
        let (thick_again, apart) = (rise(&again, top), most_apart(&strip, &again));
        assert!(
            (thick_again - thick).abs() < 0.05 && apart < 0.25,
            "three passes of clay with build-up off are {thick_again} voxels thick and not \
             {thick}, and differ from one pass by {apart} voxels somewhere"
        );
        // Control: with build-up on, three passes are taller than one.
        let (one, three) = (ridden(false, 1), ridden(false, 3));
        assert!(rise(&three, top) > rise(&one, top) + 0.5, "clay did not build up");
    }

    /// A layer is one undo, a mask is honoured, and a mirrored stroke is
    /// one layer on each side.
    #[test]
    fn a_layer_is_one_undo_under_a_mask_and_mirrored() {
        let draw = brush(Actions::DRAW, 8.0, 0.6);
        let stamps: Vec<Stamp> = path(8.0, 7).into_iter().map(stamp).collect();
        let mut volume = ball();
        let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
        volume.begin_stroke();
        layer.begin(true);
        for stamp in &stamps {
            draw.lay(&mut volume, stamp, None, &mut layer, &mut scratch);
        }
        assert!(layer.bricks() > 0);
        // A layer reaches as far as the brush does, and not through the
        // ball: its far side is as it was. (Its middle cannot say so: the
        // field there is held at the narrow band's floor, and a stroke
        // that adds only pushes it further in, so it reads the same
        // whether the layer reached it or not.)
        let far = CENTRE - Vec3::Y * RADIUS;
        let (now, was) = (volume.sample_world(far), ball().sample_world(far));
        assert_eq!(now, was, "the layer reached the far side of the ball");
        let edit = volume.end_stroke().expect("the stroke changed the field");
        assert!(rise(&volume, Vec3::Y) > 1.0);
        volume.apply_edit(edit);
        assert_same_field(&volume, &ball(), "a layer undone");
        // A new stroke begins with nothing covered.
        layer.begin(true);
        assert_eq!(layer.bricks(), 0);

        let mut masked = ball();
        masked.edit_mask(IVec3::splat(0), IVec3::splat(100), |_, _, _| PROTECTED);
        masked.begin_stroke();
        for stamp in &stamps {
            draw.lay(&mut masked, stamp, None, &mut layer, &mut scratch);
        }
        assert!(masked.end_stroke().is_none(), "a layer got under the mask");

        // Mirrored across X through the ball's centre: the same on both
        // sides, and walked twice the same as once.
        let symmetry = Symmetry::OFF.with_axis(crate::brush::MirrorAxis::X, true);
        let side = Vec3::new(0.6, 0.8, 0.0);
        let mirrored = |passes: usize| {
            let mut volume = ball();
            let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
            volume.begin_stroke();
            for _ in 0..passes {
                draw.lay_symmetric(
                    &mut volume,
                    &stamp(side),
                    None,
                    symmetry,
                    CENTRE,
                    &mut layer,
                    &mut scratch,
                );
            }
            volume.end_stroke();
            volume
        };
        let once = mirrored(1);
        let (here, there) = (rise(&once, side), rise(&once, Vec3::new(-0.6, 0.8, 0.0)));
        assert!(
            here > 1.0 && (here - there).abs() < 0.05,
            "{here} on one side, {there} on the other"
        );
        assert_same_field(&once, &mirrored(2), "a mirrored layer laid twice and once");
    }

    /// The fixture's ball with a knob on top of it: one dab of a small
    /// brush, two voxels tall and eight across.
    fn knobbed() -> Volume {
        let mut volume = ball();
        let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
        volume.begin_stroke();
        layer.begin(false);
        brush(Actions::DRAW, 4.0, 1.0).lay(
            &mut volume,
            &stamp(Vec3::Y),
            None,
            &mut layer,
            &mut scratch,
        );
        volume.end_stroke();
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// One stroke of `passes` passes of a line of one layer over `stamps`,
    /// on `volume`: the field it leaves and how many blurred copies it
    /// made.
    fn laid_on(
        mut volume: Volume,
        compound: &Compound,
        stamps: &[Stamp],
        passes: usize,
    ) -> (Volume, usize) {
        let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
        volume.begin_stroke();
        layer.begin(true);
        for pass in 0..passes {
            let mut there: Vec<&Stamp> = stamps.iter().collect();
            if pass % 2 == 1 {
                there.reverse();
            }
            for stamp in there {
                compound.lay(&mut volume, stamp, None, &mut layer, &mut scratch);
            }
        }
        volume.end_stroke();
        (volume, layer.copies_made())
    }

    /// How many voxels near the surface under the top of the ball hold a
    /// field that is not a distance: whose gradient is off one by more than
    /// a tenth. Of how many.
    fn off_a_distance(volume: &Volume) -> (usize, usize) {
        let (mut band, mut off) = (0, 0);
        for z in 20..76 {
            for y in 60..96 {
                for x in 20..76 {
                    let at = IVec3::new(x, y, z);
                    if volume.sample_voxel(at).abs() >= 2.0 {
                        continue;
                    }
                    let d = |axis: IVec3| {
                        (volume.sample_voxel(at + axis) - volume.sample_voxel(at - axis)) * 0.5
                    };
                    let length = Vec3::new(d(IVec3::X), d(IVec3::Y), d(IVec3::Z)).length();
                    band += 1;
                    off += usize::from((length - 1.0).abs() > 0.1);
                }
            }
        }
        (off, band)
    }

    /// A layer of a brush that smooths takes a knob under it down, where it
    /// was one blend toward the six neighbours and took a ninth of it: more
    /// of it for more strength, no more of it for being scrubbed, nothing
    /// of it under a mask, and what it leaves is a distance field.
    #[test]
    fn a_layer_of_smoothing_takes_a_knob_down_and_no_more_for_dwelling() {
        let top = Vec3::Y;
        let radius = 12.0;
        let stamps: Vec<Stamp> = path(radius, 9).into_iter().map(stamp).collect();
        let knob = rise(&knobbed(), top);
        assert!((knob - 2.0).abs() < 0.1, "the fixture's knob is {knob} voxels tall");

        let smooth = brush(Actions::SMOOTH, radius, 0.33);
        let (once, copies) = laid_on(knobbed(), &smooth, &stamps, 1);
        let left = rise(&once, top);
        // Measured: 0.08 voxels, where the six neighbours' blend left 1.78
        // and a pass with build-up on leaves 0.56.
        assert!(left.abs() < 0.3, "a layer of Smooth left {left} voxels of a knob of {knob}");
        let built = built_on(knobbed(), &smooth, &stamps);
        assert!(
            left < rise(&built, top) + 0.1,
            "a pass with build-up on left {}",
            rise(&built, top)
        );
        // Beside the knob the ball comes in as a blur a quarter of the
        // brush wide takes it: about the square of that over the radius,
        // 0.3 of a voxel (arithmetic), and not as the knob went.
        let aside = Vec3::new(0.2, 0.98, 0.0).normalize();
        let came_in = rise(&once, aside);
        assert!((-0.45..0.0).contains(&came_in), "the ball beside the knob moved {came_in}");
        // A copy for each stamp that laid something, and no more.
        assert!((1..=stamps.len()).contains(&copies), "nine stamps made {copies} copies");

        // Scrubbed there and back and there again it is the same layer.
        let (scrubbed, _) = laid_on(knobbed(), &smooth, &stamps, 3);
        let apart = most_apart(&once, &scrubbed);
        assert!(apart < 0.1, "scrubbing a layer of Smooth moved the field {apart} voxels");
        // Control: with build-up on, a second pass takes more.
        let mut twice = built_on(knobbed(), &smooth, &stamps);
        twice = built_on(twice, &smooth, &stamps);
        assert!(rise(&twice, top) < rise(&built, top) - 0.1, "build-up did not build up");

        // Set down as dabs, a second go over the same ground gives no voxel
        // more, changes nothing to the bit, and has no copy made.
        let dabbed = |passes: usize| {
            let mut volume = knobbed();
            let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
            volume.begin_stroke();
            layer.begin(false);
            for _ in 0..passes {
                for stamp in &stamps {
                    smooth.lay(&mut volume, stamp, None, &mut layer, &mut scratch);
                }
            }
            volume.end_stroke();
            (volume, layer.copies_made())
        };
        let ((one, made), (two, made_twice)) = (dabbed(1), dabbed(2));
        assert_same_field(&one, &two, "dabs of Smooth set down twice and once");
        assert_eq!(made, made_twice, "a stamp that laid nothing had a copy made");

        // Less strength, less of it; and the amount of smoothing is a
        // share of the strength. Measured: 1.2 voxels left at a tenth.
        let (gentle, _) = laid_on(knobbed(), &brush(Actions::SMOOTH, radius, 0.1), &stamps, 1);
        let some = rise(&gentle, top);
        assert!(some > left + 0.4 && some < knob - 0.3, "at a strength of 0.1, {some} voxels");
        let third = Actions { smooth: 0.3, ..Actions::NOTHING };
        let (shared, _) = laid_on(knobbed(), &brush(third, radius, 0.33), &stamps, 1);
        assert!((rise(&shared, top) - some).abs() < 0.1, "0.3 of 0.33 is not 0.1 of all");

        // It is still a field of distances: measured, none of 13,824
        // voxels off by a tenth, where the knob as it was set down has 136.
        let (off, band) = off_a_distance(&once);
        assert!(band > 10_000 && off * 50 < band, "{off} of {band} voxels are off a distance");

        // Nothing under a mask.
        let mut masked = knobbed();
        masked.edit_mask(IVec3::splat(0), IVec3::splat(100), |_, _, _| PROTECTED);
        let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
        masked.begin_stroke();
        layer.begin(true);
        for stamp in &stamps {
            smooth.lay(&mut masked, stamp, None, &mut layer, &mut scratch);
        }
        assert!(masked.end_stroke().is_none(), "a layer of Smooth got under the mask");
    }

    /// One pass of a brush with build-up on over `stamps`, on `volume`.
    fn built_on(mut volume: Volume, compound: &Compound, stamps: &[Stamp]) -> Volume {
        let mut scratch = BrushScratch::new();
        volume.begin_stroke();
        for stamp in stamps {
            compound.apply(&mut volume, stamp, None, &mut scratch);
        }
        volume.end_stroke();
        volume
    }

    /// How uneven the surface is along the top of the ball, the way the
    /// fixture's strokes go: the mean of how far each of 80 points a third
    /// of a voxel apart is from half way between its neighbours, in voxels.
    fn unevenness(volume: &Volume) -> f32 {
        let height = |index: i32| {
            let angle = index as f32 * (1.0 / 3.0) / RADIUS;
            rise(volume, Vec3::new(angle.sin(), angle.cos(), 0.0))
        };
        let heights: Vec<f32> = (-41..=41).map(height).collect();
        heights.windows(3).map(|three| (three[1] - (three[0] + three[2]) * 0.5).abs()).sum::<f32>()
            / (heights.len() - 2) as f32
    }

    /// A layer's smoothing is the last thing its stamp does, and is of the
    /// layer as laid: a strip of clay is smoother along its top for it,
    /// where the strip was the same strip whatever the smoothing was set
    /// to; a layer that pushes is still a layer, and what was rough under
    /// it is not rough on top of it; and a brush with no smoothing has
    /// none of this done.
    #[test]
    fn a_layers_smoothing_is_of_the_layer_as_laid() {
        let top = Vec3::Y;
        let radius = 12.0;
        let stamps: Vec<Stamp> = path(radius, 9).into_iter().map(stamp).collect();
        let lay = |actions: Actions, strength: f32, on: Volume| {
            laid_on(on, &brush(actions, radius, strength), &stamps, 1).0
        };

        // Clay strips, as it comes: a strength of 0.3. Each stamp's plane
        // is its own, and the strip is facets along its length.
        let strip = |smooth: f32| lay(Actions { smooth, ..Actions::CLAY }, 0.3, knobbed());
        let (plain, some, all) = (strip(0.0), strip(0.5), strip(1.0));
        let (rough, less, least) = (unevenness(&plain), unevenness(&some), unevenness(&all));
        // Measured: 0.021 voxels uneven with none, 0.009 with half and
        // 0.002 with all of it.
        assert!(rough > 0.02, "the fixture's strip is only {rough} voxels uneven");
        assert!(less < rough * 0.8, "half the smoothing left {less} of {rough} voxels");
        assert!(least < rough * 0.5 && least < less, "all of it left {least} of {rough} voxels");
        // And it is still a strip: no lower than what the blur takes of
        // one.
        // Measured: 6.2 voxels over the knob, and 4.5 smoothed.
        let (tall, soft) = (rise(&plain, top), rise(&all, top));
        assert!(soft > tall * 0.6 && soft < tall, "a strip of {tall} voxels smoothed is {soft}");
        // More than once over, it is the strip once over.
        let scrubbed = laid_on(
            knobbed(),
            &brush(Actions { smooth: 1.0, ..Actions::CLAY }, radius, 0.3),
            &stamps,
            3,
        )
        .0;
        // Measured: 0.40 of a voxel at most, at the flanks, where a line
        // walked back takes a few voxels from the other stamp's plane.
        let apart = most_apart(&all, &scrubbed);
        assert!(apart < 0.6, "scrubbing a smoothed strip moved the field {apart} voxels");

        // A layer that pushes. On the plain ball it is a layer still, less
        // what a blur takes off the top of a ridge.
        let strength = 0.5;
        let expected = radius * LAYER_DEPTH * strength;
        let pushes = |smooth: f32| Actions { smooth, ..Actions::DRAW };
        let layer = rise(&lay(pushes(0.0), strength, ball()), top);
        assert!((layer - expected).abs() < 0.2, "the fixture's layer is {layer} voxels");
        // Measured: 3 voxels, and 2.26 smoothed.
        let softened = rise(&lay(pushes(1.0), strength, ball()), top);
        assert!(
            softened > layer * 0.6 && softened < layer,
            "smoothed, {layer} voxels is {softened}"
        );
        // Over the knob, the knob is on top of the layer: and smoothed, it
        // is not.
        // Measured: 5 voxels, and 2.69 smoothed.
        let on_knob = rise(&lay(pushes(0.0), strength, knobbed()), top);
        let over_knob = rise(&lay(pushes(1.0), strength, knobbed()), top);
        assert!((on_knob - layer - 2.0).abs() < 0.3, "a layer over the knob is {on_knob} voxels");
        assert!(
            (over_knob - softened).abs() < 0.6,
            "smoothed, it is {over_knob}: {softened} on the ball"
        );

        // An inflation likewise: two voxels at most, and still there.
        let puff = Actions { inflate: 1.0, ..Actions::NOTHING };
        // Measured: 1 voxel, and 0.86 smoothed.
        let puffed = rise(&lay(puff, strength, ball()), top);
        let soft = rise(&lay(Actions { smooth: 1.0, ..puff }, strength, ball()), top);
        assert!(puffed > 0.9, "the fixture's inflation is {puffed} voxels");
        assert!(soft > puffed * 0.6 && soft <= puffed + 0.05, "an inflation of {puffed} is {soft}");

        // And nothing of the smoothing is done by a brush with none of it:
        // no copy is made, and nothing is kept of what was laid.
        let (mut volume, mut layer, mut scratch) = (knobbed(), Layer::new(), BrushScratch::new());
        volume.begin_stroke();
        layer.begin(true);
        for stamp in &stamps {
            brush(Actions::DRAW, radius, strength).lay(
                &mut volume,
                stamp,
                None,
                &mut layer,
                &mut scratch,
            );
        }
        assert_eq!(layer.copies_made(), 0, "a brush that does not smooth had a blurred copy made");
        assert!(layer.plain.is_empty(), "a brush that does not smooth kept what it laid");
    }

    /// A layer's smoothing is made from what was laid and from nothing
    /// else, so where dabs in another order lay the same they smooth the
    /// same, to the bit at this brush of 12; a mirrored stroke is its mirror
    /// image as near as the blur's cells let it be, and a mask lets through
    /// what it lets through of the layer. Found by a review of the first of
    /// this: the blur read a margin past the box that what was laid had been
    /// written back to, and nine dabs of Smooth set down backwards differed
    /// at 3150 voxels.
    #[test]
    fn a_layers_smoothing_does_not_hang_on_the_order_of_its_dabs() {
        let radius = 12.0;
        let stamps: Vec<Stamp> = path(radius, 9).into_iter().map(stamp).collect();
        let dabbed = |compound: &Compound, order: &[usize]| {
            let mut volume = knobbed();
            let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
            volume.begin_stroke();
            layer.begin(false);
            for index in order {
                compound.lay(&mut volume, &stamps[*index], None, &mut layer, &mut scratch);
            }
            volume.end_stroke();
            volume
        };
        let forward: Vec<usize> = (0..9).collect();
        let backward: Vec<usize> = (0..9).rev().collect();
        let shuffled = [4, 0, 7, 2, 8, 1, 5, 3, 6];
        for (name, compound) in [
            ("Smooth", brush(Actions::SMOOTH, radius, 0.33)),
            ("Draw that smooths", brush(Actions { smooth: 0.5, ..Actions::DRAW }, radius, 0.5)),
            ("Clay that smooths", brush(Actions { smooth: 1.0, ..Actions::CLAY }, radius, 0.3)),
        ] {
            let first = dabbed(&compound, &forward);
            // Control: it smoothed.
            assert!(most_apart(&first, &knobbed()) > 0.5, "{name} did nothing");
            assert_same_field(&first, &dabbed(&compound, &backward), "dabs forwards and backwards");
            assert_same_field(&first, &dabbed(&compound, &shuffled), "dabs in order and shuffled");
        }
        // Mirrored across X, close enough to the plane that the two sides'
        // boxes overlap: the field is its own mirror image to a hundredth
        // of a voxel. Measured: 0.0024, where a layer with no
        // smoothing is 0.0000024. Not to the bit, because the blur's cells
        // are the lattice's, two voxels across here, and the mirror is
        // through the middle of a voxel: no cell is another's image.
        let symmetry = Symmetry::OFF.with_axis(crate::brush::MirrorAxis::X, true);
        let lopsided = |compound: &Compound| {
            let mut volume = knobbed();
            let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
            volume.begin_stroke();
            layer.begin(false);
            for towards in [Vec3::new(0.1, 0.99, 0.0), Vec3::new(0.25, 0.95, 0.1)] {
                compound.lay_symmetric(
                    &mut volume,
                    &stamp(towards.normalize()),
                    None,
                    symmetry,
                    CENTRE,
                    &mut layer,
                    &mut scratch,
                );
            }
            volume.end_stroke();
            let mut most = 0.0_f32;
            for z in 10..90 {
                for y in 40..100 {
                    for x in 10..48 {
                        let here = volume.sample_voxel(IVec3::new(x, y, z));
                        let there = volume.sample_voxel(IVec3::new(96 - x, y, z));
                        most = most.max((here - there).abs());
                    }
                }
            }
            most
        };
        let (drawn, smooth) = (
            lopsided(&brush(Actions::DRAW, radius, 0.5)),
            lopsided(&brush(Actions::SMOOTH, radius, 0.33)),
        );
        assert!(
            drawn < 1.0e-4 && smooth < 0.01,
            "off its mirror image: {drawn}, and smoothed {smooth}"
        );

        // Half masked, half of it. (A mask of 128 in 255.)
        let knob_left = |mask: u8| {
            let mut volume = knobbed();
            volume.edit_mask(IVec3::splat(0), IVec3::splat(100), |_, _, _| mask);
            rise(&laid_on(volume, &brush(Actions::SMOOTH, radius, 0.33), &stamps, 1).0, Vec3::Y)
        };
        let (free, half) = (knob_left(0), knob_left(128));
        let through = (2.0 - half) / (2.0 - free);
        // Measured: 0.07 of the knob left free, 1.07 half masked, which
        // is 0.48 of the way. It was 0.73 with the mask inside the
        // share's curve.
        assert!(
            (through - 0.5).abs() < 0.1,
            "a half mask let {through} of a layer's smoothing through"
        );
    }

    /// A layer needs the stroke open: what the field was before the stroke
    /// is the stroke's undo record, and with none every stamp would build
    /// on the last and say nothing about it.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "a layer is laid over the field as it was before the stroke")]
    fn a_layer_laid_with_no_stroke_open_is_refused() {
        let mut volume = ball();
        brush(Actions::DRAW, 8.0, 0.5).lay(
            &mut volume,
            &stamp(Vec3::Y),
            None,
            &mut Layer::new(),
            &mut BrushScratch::new(),
        );
    }

    mod properties {
        use super::*;
        use crate::testing::float_in;
        use proptest::prelude::*;
        use proptest::test_runner::TestCaseResult;

        fn actions() -> impl Strategy<Value = Actions> {
            let amount = || -1.5_f32..1.5;
            let side = prop::sample::select(Side::ALL.to_vec());
            (amount(), amount(), amount(), amount(), amount(), amount(), side, amount()).prop_map(
                |(push, inflate, pinch, smooth, level, plane, side, gather)| {
                    Actions { push, inflate, pinch, gather, smooth, level, plane, side }.legal()
                },
            )
        }

        /// The rule of [`any_layer_is_laid_once_and_stays_in_reach`], of one
        /// brush and one stroke of `stamps`.
        fn is_laid_once_in_reach(
            actions: Actions,
            profile: Profile,
            radius: f32,
            strength: f32,
            subtract: bool,
            stamps: usize,
        ) -> TestCaseResult {
            let compound = Compound { profile, ..brush(actions, radius, strength) };
            let direction = if subtract { BrushDirection::Subtract } else { BrushDirection::Add };
            let stamps: Vec<Stamp> = path(radius, stamps)
                .into_iter()
                .map(|towards| Stamp { direction, ..stamp(towards) })
                .collect();
            let once = laid_as(false, &compound, &stamps, 1);
            let twice = laid_as(false, &compound, &stamps, 2);
            // And as a line: what it leaves is still a field.
            let line = laid(&compound, &stamps, 2);
            let fresh = ball();
            for z in 10..90 {
                for y in 10..100 {
                    for x in 10..90 {
                        let voxel = IVec3::new(x, y, z);
                        let value = once.sample_voxel(voxel);
                        prop_assert_eq!(
                            value.to_bits(),
                            twice.sample_voxel(voxel).to_bits(),
                            "a second pass changed {}",
                            voxel
                        );
                        prop_assert!((INSIDE..=OUTSIDE).contains(&value), "{} at {}", value, voxel);
                        prop_assert!((INSIDE..=OUTSIDE).contains(&line.sample_voxel(voxel)));
                        let near = stamps.iter().any(|stamp| {
                            (voxel.as_vec3() - stamp.centre).length() < radius * REACH + 1.0
                        });
                        if !near {
                            prop_assert_eq!(
                                value.to_bits(),
                                fresh.sample_voxel(voxel).to_bits(),
                                "changed out of reach at {}",
                                voxel
                            );
                        }
                    }
                }
            }
            Ok(())
        }

        proptest! {
            // Each case lays strokes on a ball: fewer of them.
            #![proptest_config(ProptestConfig::with_cases(24))]

            /// Whatever the brush is made of: its dabs set down twice, the
            /// second time in the other order, are its dabs set down
            /// once, to the bit; what it leaves is still a field, as dabs
            /// and as a line; and it changes nothing further from its
            /// stamps than the brush reaches.
            #[test]
            fn any_layer_is_laid_once_and_stays_in_reach(
                actions in actions(),
                shape in prop::sample::select(Shape::ALL.to_vec()),
                plateau in 0.0_f32..0.9,
                radius in 4.0_f32..12.0,
                strength in float_in(0.05..=1.0),
                subtract in any::<bool>(),
                stamps in 1_usize..5,
            ) {
                let profile = Profile { shape, plateau };
                is_laid_once_in_reach(actions, profile, radius, strength, subtract, stamps)?;
            }
        }

        /// How many voxels of a stroke of dabs differ, and by how much at most,
        /// from the same dabs in the order `keys` sorts them into. Each dab has
        /// the brush it is laid with, whose size a pen may have set.
        fn apart_in_another_order(
            symmetry: Symmetry,
            dabs: &[(Compound, Stamp)],
            keys: &[u32],
        ) -> (usize, f32) {
            let dabbed = |order: &[usize]| {
                let mut volume = knobbed();
                volume.edit_mask(IVec3::new(50, 0, 0), IVec3::splat(100), |_, _, _| 90);
                let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
                volume.begin_stroke();
                layer.begin(false);
                for index in order {
                    let (compound, stamp) = &dabs[*index];
                    compound.lay_symmetric(
                        &mut volume,
                        stamp,
                        None,
                        symmetry,
                        CENTRE,
                        &mut layer,
                        &mut scratch,
                    );
                }
                volume.end_stroke();
                volume
            };
            let first: Vec<usize> = (0..dabs.len()).collect();
            let mut other = first.clone();
            other.sort_by_key(|index| keys[*index]);
            crate::testing::voxels_that_differ(&dabbed(&first), &dabbed(&other))
        }

        /// Of two dabs that weigh a voxel alike and differ in anything, one
        /// goes before the other and not the other way about, whichever of the
        /// two things laid it is that they differ in; and one that differs in
        /// nothing does not go before itself.
        #[test]
        fn of_two_dabs_that_differ_one_goes_before_the_other() {
            let before = 0.5;
            let laid = [-1.5, 0.5, 1.0, 2.5];
            let all: Vec<(f32, f32)> =
                laid.iter().flat_map(|laid| [0.0, 0.25, 1.0].map(|share| (*laid, share))).collect();
            for one in &all {
                for other in &all {
                    let ways =
                        [goes_before(*one, *other, before), goes_before(*other, *one, before)];
                    let wanted = usize::from(one != other);
                    let went = ways.iter().filter(|way| **way).count();
                    assert_eq!(went, wanted, "{one:?} and {other:?}: {ways:?}");
                }
            }
        }

        /// Nine dabs over the ball from side to side, forwards and backwards
        /// (issue 384). At a brush of 36, which is wider than the ball, the
        /// first and the last give a voxel at its side the same to the bit and
        /// face 2.4 radians apart: it was 2.39 voxels one way or the other.
        #[test]
        fn dabs_forwards_and_backwards_are_one_layer() {
            for (name, actions, strength) in
                [("Draw", Actions::DRAW, 0.5), ("Clay", Actions::CLAY, 0.3)]
            {
                for radius in [12.0, 24.0, 36.0] {
                    let compound = brush(actions, radius, strength);
                    let dabs: Vec<_> =
                        path(radius, 9).into_iter().map(|at| (compound, stamp(at))).collect();
                    let keys: Vec<u32> = (0..9).rev().collect();
                    let apart = apart_in_another_order(Symmetry::OFF, &dabs, &keys);
                    assert_eq!(apart, (0, 0.0), "{name} at {radius}");
                }
            }
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(12))]

            /// Dabs set down in any order are the same layer (issue 384):
            /// whatever the brush is made of, wherever they are, whichever way
            /// the stroke goes and however hard each is pressed, over ground half
            /// of which is masked, and mirrored; and, for a brush that does not
            /// smooth, whatever size the pen gives each. To the bit, but for a
            /// smoothing, whose blur adds the same numbers up in another order:
            /// 0.00001 of a voxel is the most that was measured.
            #[test]
            fn dabs_in_any_order_are_one_layer(
                actions in actions(),
                smooths in any::<bool>(),
                shape in prop::sample::select(Shape::ALL.to_vec()),
                plateau in prop_oneof![Just(0.0_f32), 0.0_f32..0.9],
                radius in prop::sample::select(vec![12.0_f32, 24.0, 36.0]),
                strength in float_in(0.05..=1.0),
                subtract in any::<bool>(),
                mirrored in any::<bool>(),
                dabs in prop::collection::vec(
                    (-1.0_f32..1.0, -1.0_f32..1.0, 1_u8..4, any::<u32>()),
                    2..7,
                ),
            ) {
                let actions =
                    Actions { smooth: if smooths { actions.smooth } else { 0.0 }, ..actions };
                let profile = Profile { shape, plateau };
                let compound = Compound { profile, ..brush(actions, radius, strength) };
                let direction =
                    if subtract { BrushDirection::Subtract } else { BrushDirection::Add };
                let laid: Vec<(Compound, Stamp)> = (dabs.iter())
                    .map(|(x, z, pressure, _)| {
                        let pressure = f32::from(*pressure) / 3.0;
                        let at = stamp(Vec3::new(*x, 1.0, *z).normalize());
                        // A smoothing reads as far as the stamp it is made with.
                        let sized = if actions.smooth == 0.0 { pressure } else { 1.0 };
                        (
                            Compound { radius: radius * sized, ..compound },
                            Stamp { direction, pressure, ..at },
                        )
                    })
                    .collect();
                let keys: Vec<u32> = dabs.iter().map(|dab| dab.3).collect();
                let symmetry = Symmetry::OFF.with_axis(crate::brush::MirrorAxis::X, mirrored);
                let (count, most) = apart_in_another_order(symmetry, &laid, &keys);
                if actions.smooth == 0.0 {
                    prop_assert_eq!(count, 0, "{} voxels, {} at most", count, most);
                }
                prop_assert!(most < 1.0e-4, "{} voxels, {} at most", count, most);
            }
        }

        /// The case that pull request 31 recorded: two dabs of the smallest
        /// and weakest brush, spreading alone.
        #[test]
        fn a_weak_spread_is_laid_once_and_stays_in_reach() {
            let actions = Actions { pinch: -1.0, ..Actions::default() };
            let profile = Profile { shape: Shape::Smooth, plateau: 0.0 };
            is_laid_once_in_reach(actions, profile, 4.0, 0.05, false, 2).unwrap();
        }
    }

    /// Issue 438: a layer walks each of a symmetry's places once, with the
    /// `which` of each the old loop gave it, so that each twin's line is
    /// joined to its own last stamp. To the bit under one mirror, three and
    /// six round Y; under sixteen round Y with three mirrors, the first half
    /// of the old loop (whose 128 twins are more than a layer now keeps a
    /// line for, so the whole of it is not run here).
    #[test]
    fn a_layer_walks_each_place_once() {
        use crate::brush::symmetry_frames::symmetry_tests::{old_stamps, roads_symmetries};
        use crate::testing::assert_same_bits;
        let compound =
            brush(Actions::of(crate::BrushKind::Draw).expect("Draw is actions"), 6.0, 0.5);
        // Three stamps of a line, out along a way no plane or turn maps
        // to itself.
        let stamps: Vec<Stamp> = (0..3)
            .map(|index| {
                let towards = Vec3::new(0.48 + 0.03 * index as f32, 0.6, 0.64).normalize();
                stamp(towards).with_tangent(Vec3::X)
            })
            .collect();
        for (name, symmetry) in roads_symmetries() {
            let places = symmetry.twins(CENTRE).len();
            let lay = |by: &dyn Fn(&mut Volume, &Stamp, &mut Layer, &mut BrushScratch)| {
                let mut volume = ball();
                let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
                volume.begin_stroke();
                layer.begin(true);
                for stamp in &stamps {
                    by(&mut volume, stamp, &mut layer, &mut scratch);
                }
                volume.end_stroke();
                volume
            };
            let now = lay(&|volume, stamp, layer, scratch| {
                compound.lay_symmetric(volume, stamp, None, symmetry, CENTRE, layer, scratch)
            });
            let old = lay(&|volume, stamp, layer, scratch| {
                let twins = old_stamps(symmetry, CENTRE, stamp);
                if !name.starts_with("sixteen") {
                    assert_eq!(twins.len(), places, "{name}: the old loop repeated");
                }
                for (which, (_, twin)) in twins[..places].iter().enumerate() {
                    compound.lay_one(volume, twin, None, layer, which, scratch, Skipping::On);
                }
            });
            assert_same_bits(&now, &old, &format!("a layer, {name}"));
        }
    }
}

#[cfg(test)]
mod timing {
    use super::super::{Actions, Profile};
    use super::*;
    use crate::pattern::Pattern;
    use web_time::Instant;

    /// What a stamp of a layer costs beside the same brush with build-up
    /// on. Run by hand, in release:
    /// `cargo test --release -p hani-core --lib what_a_layer_costs -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement, not a claim: run by hand, in release"]
    fn what_a_layer_costs() {
        const CENTRE: Vec3 = Vec3::splat(96.0);
        const RADIUS: f32 = 60.0;
        let brushes = [
            ("Draw", Actions::DRAW),
            ("Clay", Actions::CLAY),
            ("Flatten", Actions::FLATTEN),
            ("Smooth", Actions::SMOOTH),
            ("Draw that smooths", Actions { smooth: 0.5, ..Actions::DRAW }),
            ("Clay that smooths", Actions { smooth: 0.5, ..Actions::CLAY }),
        ];
        for (name, actions) in brushes {
            for radius in [8.0_f32, 12.0, 24.0, 48.0] {
                let compound = Compound {
                    actions,
                    radius,
                    strength: 0.3,
                    profile: Profile::default(),
                    pattern: Pattern::default(),
                };
                let stamps: Vec<Stamp> = (0..40)
                    .map(|index| {
                        let angle = (index as f32 - 20.0) * radius * 0.25 / RADIUS;
                        let towards = Vec3::new(angle.sin(), angle.cos(), 0.0);
                        Stamp::new(CENTRE + towards * RADIUS, towards, BrushDirection::Add)
                    })
                    .collect();
                let timed = |layered: bool| {
                    let mut best = f64::MAX;
                    for _ in 0..5 {
                        let mut volume = Volume::new(1.0);
                        volume.seed_sphere(CENTRE, RADIUS);
                        let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
                        volume.begin_stroke();
                        let started = Instant::now();
                        for stamp in &stamps {
                            if layered {
                                compound.lay(&mut volume, stamp, None, &mut layer, &mut scratch);
                            } else {
                                compound.apply(&mut volume, stamp, None, &mut scratch);
                            }
                        }
                        best = best.min(started.elapsed().as_secs_f64() * 1000.0 / 40.0);
                        volume.end_stroke();
                    }
                    best
                };
                let (on, off) = (timed(false), timed(true));
                println!(
                    "{name} at {radius} voxels: build-up on {on:.3} ms a stamp, off {off:.3} ms, \
                     {:+.0}%",
                    (off / on - 1.0) * 100.0
                );
            }
        }
    }
}
