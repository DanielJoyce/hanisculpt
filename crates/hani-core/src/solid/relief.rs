// SPDX-License-Identifier: AGPL-3.0-only

//! Vector displacement: a map of displacements set down as a shape.
//!
//! A stamp image
//! ([`crate::brush::alpha`]) is a height at each point of a square: the
//! surface there goes straight out by so much. A VECTOR displacement map
//! holds three numbers at each point, and the surface there goes out,
//! across and up the square by so much: it can lean over itself, which
//! a height cannot say. A horn that curls, a mushroom, a scale with an
//! undercut.
//!
//! # A map is made a shape, once
//!
//! In a sculptor of meshes the map moves the vertices under the brush.
//! Here there are none. [`Relief::of`] instead builds the surface the map
//! describes, a grid of points each moved by its displacement, closes it
//! underneath with a skirt and a floor, and hands that mesh to the
//! voxeliser an imported model goes through ([`crate::voxelise`]). What
//! comes back is a body: the map's shape standing on a flat plate. It is
//! built at several sizes, each when a stamp first reads it, and a stamp
//! reads the one that is no finer than itself, so that what it reads is a
//! distance for as far as the field wants one.
//!
//! # Set down on the surface as it is, and not on a flat
//!
//! The plate is flat and a model is not. Set down as it is, the plate's
//! edge stands proud of a surface that curves away from it by however
//! much the surface curves, and every stamp sits on a square plinth. So
//! the surface under the stamp is measured first ([`Heights::under`]: how
//! far it is from the stamp's own plane, on a grid over the square), and
//! [`Draped`] reads the shape at a point's height ABOVE THE SURFACE and
//! not above the plane. Where the map's displacement is nothing the
//! shape's top is then the surface itself, and the edge of the square
//! cannot be found afterwards.
//!
//! A shape may lean out past the edge of the square. There it is joined to
//! the body, solid wherever the shape is, and what tells it from the plate,
//! which goes on under the edge, is `leans_out`.
//!
//! Where the model ends under the shape there is no surface to measure, and
//! the ground is taken to go on level from what there is beside it. What the
//! map raises there stands out past the end as it would on a model that went
//! on, with an underside about two voxels under that ground ([`Draped`]'s
//! `displaced`), and where the map does nothing nothing is set down. A part
//! that lies wholly past the end, joined to nothing, is taken off again
//! (`solid/loose.rs`).
//!
//! # Up and down, and a difference
//!
//! A map can dig as well as raise, and where it does nothing the body
//! has to be left exactly as it was. So a stamp is not the shape joined
//! to the body. It is what the shape DOES to the flat plate it stands
//! on, the difference between the shape's field and the plate's, added
//! to the body's own field ([`Join::stamp`]). Where the map does nothing
//! that difference is nothing.
//!
//! # A body of its own
//!
//! A stamp left as a body of its own is not the shape on its plate. It was,
//! and the plate came with it: "the brush and some kind of square base is
//! inserted as well" (the maintainer, issue 278). It is what the stamp
//! ADDED to the body, lifted off it, which is read from the stroke the
//! stamp is part of and not from the map: `solid/lifted.rs`.
//!
//! # How big a stamp may be
//!
//! The box of a stamp is the map's square by its height, and its height
//! takes in how far the surface under the square is from the square's
//! plane, counted as half the square wherever the square runs off the edge
//! of the model: it grows as the cube of the drag that sizes it.
//! A box of more than [`crate::region::MAX_SAMPLES`] voxels is too big, and
//! [`Join::stamp`] says so ([`TooBig`]) and leaves the body as it was.
//! [`Square::fits`] is the same question asked beforehand, for whatever
//! sizes a stamp to hold it at the largest that does.
//!
//! The bound was what a copy of the body holds: a stamp read the body as it
//! was before the stroke from a copy of the whole of its box, and one too
//! big for it took the application down (issue 277). There is no copy now.
//! What a voxel held before the stroke is read where the stroke's undo
//! record has it ([`VoxelEdit::since`]), and only near what the stamp
//! changes (`relief/coarse.rs`, issue 281). The bound is kept as one on what
//! a move of a drag may cost.

mod coarse;
#[cfg(test)]
mod ending_tests;
#[cfg(test)]
mod leaning_tests;

use std::ops::Deref;
use std::sync::OnceLock;

use contracts::debug_ensures;
use glam::{IVec3, Mat3, Vec2, Vec3};
use rayon::prelude::*;

use super::Join;
use crate::brick::{BRICK_DIM, BrickCoord, INSIDE, OUTSIDE};
use crate::export::ExportMesh;
use crate::mask::PROTECTED;
use crate::region::FieldRegion;
use crate::volume::{BrickPreview, BrickVerdict, Held, Volume, VoxelEdit};
use crate::voxelise::{MAX_IMPORT_BYTES, VoxeliseOptions, voxelise};

/// The most texels along one side of a map. A stamp is a few dozen
/// voxels across on the model, as [`crate::brush::alpha::MAX_ALPHA_SIZE`]
/// has it for a stamp image.
pub const MAX_MAP_SIZE: usize = 512;

/// How many voxels across the square a map's shape is built at. A stamp
/// reads the largest of these that is no bigger than itself across.
const LEVELS: [usize; 3] = [32, 64, 128];

/// How many cells across the square the surface under a stamp is
/// measured on.
const HEIGHT_CELLS: usize = 24;

/// How far below the deepest the map digs the plate goes, and how far
/// over the highest it rises the air that is taken out goes, in
/// half-widths of the square.
const MARGIN: f32 = 0.08;

/// Why a set of displacements is not a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapError {
    /// Fewer than three texels a side: no texel that is not on the rim.
    TooSmall,
    /// The number of displacements is not `width * height`.
    WrongCount { expected: usize, found: usize },
    /// A displacement is not a number.
    NotFinite,
    /// Every displacement is nothing, or it could not be made a shape.
    NoShape,
}

impl std::fmt::Display for MapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MapError::TooSmall => {
                f.write_str("a displacement map needs at least three pixels a side")
            }
            MapError::WrongCount { expected, found } => {
                write!(f, "a map of that size has {expected} displacements and {found} were given")
            }
            MapError::NotFinite => f.write_str("a map holds a displacement that is not a number"),
            MapError::NoShape => f.write_str("the map displaces nothing"),
        }
    }
}

/// A square of displacements. At each texel, how far the surface there
/// moves: `x` across the square, `y` up it, `z` out of it, in half-widths
/// of the square, so that a `z` of 1 is as high as the square is half
/// across.
#[derive(Debug, Clone, PartialEq)]
pub struct VectorMap {
    size: usize,
    vectors: Vec<Vec3>,
}

impl VectorMap {
    /// A map from `width * height` displacements, row by row from the
    /// TOP of the picture, which is the top of the square. One that is
    /// not square, or is bigger than [`MAX_MAP_SIZE`], is read at the
    /// nearest square size that is.
    pub fn from_vectors(
        width: usize,
        height: usize,
        vectors: &[[f32; 3]],
    ) -> Result<Self, MapError> {
        if width < 3 || height < 3 {
            return Err(MapError::TooSmall);
        }
        if vectors.len() != width * height {
            return Err(MapError::WrongCount { expected: width * height, found: vectors.len() });
        }
        if vectors.iter().flatten().any(|part| !part.is_finite()) {
            return Err(MapError::NotFinite);
        }
        let size = width.max(height).min(MAX_MAP_SIZE);
        let read = |x: usize, y: usize| Vec3::from_array(vectors[x + y * width]);
        let mut held = Vec::with_capacity(size * size);
        for row in 0..size {
            // Row 0 of what is held is the BOTTOM of the square.
            let from_top = (size - 1 - row) as f32 / (size - 1) as f32 * (height - 1) as f32;
            let (y0, ty) = ((from_top as usize).min(height - 2), from_top.fract());
            let ty = if from_top as usize >= height - 1 { 1.0 } else { ty };
            for column in 0..size {
                let across = column as f32 / (size - 1) as f32 * (width - 1) as f32;
                let (x0, tx) = ((across as usize).min(width - 2), across.fract());
                let tx = if across as usize >= width - 1 { 1.0 } else { tx };
                let low = read(x0, y0).lerp(read(x0 + 1, y0), tx);
                let high = read(x0, y0 + 1).lerp(read(x0 + 1, y0 + 1), tx);
                held.push(low.lerp(high, ty));
            }
        }
        Ok(Self { size, vectors: held })
    }

    /// A map worked out from a formula: `displaced(u, v)` for each texel,
    /// `u` across the square and `v` up it, each from -1 to 1.
    pub fn from_fn(size: usize, displaced: impl Fn(f32, f32) -> Vec3) -> Self {
        let size = size.clamp(3, MAX_MAP_SIZE);
        let mut vectors = Vec::with_capacity(size * size);
        for row in 0..size {
            for column in 0..size {
                let at = |texel: usize| texel as f32 / (size - 1) as f32 * 2.0 - 1.0;
                let vector = displaced(at(column), at(row));
                vectors.push(if vector.is_finite() { vector } else { Vec3::ZERO });
            }
        }
        Self { size, vectors }
    }

    pub fn size(&self) -> usize {
        self.size
    }

    /// The displacement at a point of the square, each axis from -1 to 1.
    /// Outside the square is nothing, and so is the outermost ring of
    /// texels, as it is for a stamp image and for its reason: a map
    /// whose edge is not nothing would end in a cliff the shape of the
    /// square.
    pub fn sample(&self, u: f32, v: f32) -> Vec3 {
        if !(u.abs() <= 1.0 && v.abs() <= 1.0) {
            return Vec3::ZERO;
        }
        let last = self.size - 1;
        let texel = |x: usize, y: usize| {
            if x == 0 || y == 0 || x == last || y == last {
                Vec3::ZERO
            } else {
                self.vectors[x + y * self.size]
            }
        };
        let (x, y) = ((u + 1.0) * 0.5 * last as f32, (v + 1.0) * 0.5 * last as f32);
        let (x0, y0) = ((x as usize).min(last - 1), (y as usize).min(last - 1));
        let (tx, ty) = (x - x0 as f32, y - y0 as f32);
        let low = texel(x0, y0).lerp(texel(x0 + 1, y0), tx);
        let high = texel(x0, y0 + 1).lerp(texel(x0 + 1, y0 + 1), tx);
        low.lerp(high, ty)
    }
}

/// The maps that come with the application, worked out from a formula.
/// Each leans over itself somewhere, which is what a map is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltInMap {
    /// A stem with a wider cap on it: a mushroom, a rivet with a neck.
    Stud,
    /// A horn that curls over to one side.
    Horn,
    /// A plate that leans over the surface behind it: a shingle, one
    /// scale of a hide.
    Shingle,
}

impl BuiltInMap {
    pub const ALL: [BuiltInMap; 3] = [BuiltInMap::Stud, BuiltInMap::Horn, BuiltInMap::Shingle];

    pub fn label(self) -> &'static str {
        match self {
            BuiltInMap::Stud => "Stud",
            BuiltInMap::Horn => "Horn",
            BuiltInMap::Shingle => "Shingle",
        }
    }

    pub fn map(self) -> VectorMap {
        VectorMap::from_fn(129, |u, v| self.displaced(u, v))
    }

    fn displaced(self, u: f32, v: f32) -> Vec3 {
        let flat = Vec2::new(u, v);
        let radius = flat.length();
        let around = if radius > 1.0e-6 { flat / radius } else { Vec2::X };
        match self {
            BuiltInMap::Stud => {
                // The ring of the square from 0.9 in to its middle, laid
                // along the outline of a stud from its foot to the top of
                // its cap: in to the stem, up it, OUT under the cap, and
                // over the cap to the middle.
                let outline = [
                    (0.9, 0.0),
                    (0.26, 0.0),
                    (0.22, 0.06),
                    (0.22, 0.30),
                    (0.50, 0.34),
                    (0.56, 0.42),
                    (0.50, 0.52),
                    (0.30, 0.60),
                    (0.0, 0.63),
                ];
                if radius >= 0.9 {
                    return Vec3::ZERO;
                }
                let (out, up) = along(&outline, 1.0 - radius / 0.9);
                (around * out - flat).extend(up)
            }
            BuiltInMap::Horn => {
                // A cone whose middle line bends over toward +u as it
                // rises: its tip is beyond its own foot.
                if radius >= 0.9 {
                    return Vec3::ZERO;
                }
                let foot = 0.34;
                if radius >= 0.5 {
                    // The ring outside the foot is drawn in to it.
                    let out = foot + (0.9 - foot) * (radius - 0.5) / 0.4;
                    return (around * out - flat).extend(0.0);
                }
                let rise = 1.0 - radius / 0.5;
                let turn = rise * 1.5;
                let long = 0.85;
                let middle = Vec3::new(1.0 - turn.cos(), 0.0, turn.sin()) * (long / 1.5);
                let thick = foot * (1.0 - rise).powf(0.8);
                let across = Vec3::new(turn.cos(), 0.0, -turn.sin());
                let point = middle + (across * around.x + Vec3::Y * around.y) * thick;
                point - flat.extend(0.0)
            }
            BuiltInMap::Shingle => {
                // A low dome pushed along +u by more than it slopes: its
                // far edge hangs over the surface behind it.
                let dome = (1.0 - (flat / Vec2::new(0.62, 0.5)).length_squared()).max(0.0);
                let high = 0.26 * dome.powf(0.6);
                Vec3::new(high * 1.6, 0.0, high)
            }
        }
    }
}

/// The point a share `along` of the way down an outline, by length.
fn along(outline: &[(f32, f32)], share: f32) -> (f32, f32) {
    let lengths: Vec<f32> = outline
        .windows(2)
        .map(|pair| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1))
        .collect();
    let mut left = share.clamp(0.0, 1.0) * lengths.iter().sum::<f32>();
    for (pair, length) in outline.windows(2).zip(&lengths) {
        if left <= *length {
            let part = if *length > 0.0 { left / length } else { 0.0 };
            return (
                pair[0].0 + (pair[1].0 - pair[0].0) * part,
                pair[0].1 + (pair[1].1 - pair[0].1) * part,
            );
        }
        left -= length;
    }
    outline[outline.len() - 1]
}

/// One size of a map's shape: a body with the square `across` voxels of
/// one unit a side, in the plane of X and Y about the origin, and the
/// map's `z` along Z.
struct Level {
    across: usize,
    /// The field of the shape's body, in voxels of its own, as far as a
    /// stamp reads it: laid flat, since a stamp reads it between voxels at
    /// each voxel it asks, and finding the bricks of a body for that was
    /// most of what the read cost (`docs/PERFORMANCE.md`).
    field: FieldRegion,
    /// The same shape a block of cells at a time.
    coarse: coarse::Coarse,
}

impl Level {
    /// The shape of `map` at `across` voxels across, on a plate that goes
    /// down to `floor`; `low`, `high` and `lean` are the [`Relief`]'s.
    ///
    /// Nothing for one it cannot be built at, nor for one whose field is
    /// more than a region holds, for a map that leans or rises many times
    /// its own width: a stamp that would read that level is as big or
    /// bigger, and is refused for it ([`Square::fits`]).
    fn of(
        map: &VectorMap,
        across: usize,
        floor: f32,
        low: f32,
        high: f32,
        lean: f32,
    ) -> Option<Self> {
        let (lo, hi) = Self::reads(across, low, high, lean);
        if !FieldRegion::holds(lo, hi) {
            return None;
        }
        let mesh = shape(map, across, floor);
        let options = VoxeliseOptions {
            voxel_size: 1.0,
            centre: false,
            refit_if_implausible: false,
            fill_sealed_cavities: false,
            repair_broken_scan_lines: true,
            coarsen_to_fit: false,
            refine_to_resolve: false,
            already_reserved: 0.0,
            most_bytes: MAX_IMPORT_BYTES,
        };
        let (body, _) = voxelise(&mesh, &options).ok()?;
        let mut field = FieldRegion::new();
        body.snapshot(lo, hi, &mut field);
        let coarse = coarse::Coarse::of(&field, lo, hi, across as f32 * 0.5);
        Some(Self { across, field, coarse })
    }

    /// The voxels a stamp reads of the level `across` voxels across, and two
    /// more each way: one that a read between voxels takes, and one for
    /// rounding. A stamp turned inside out reads the level upside down and
    /// its height over the surface with it, which comes to the same span.
    fn reads(across: usize, low: f32, high: f32, lean: f32) -> (IVec3, IVec3) {
        let half = across as f32 * 0.5;
        let wide = (1.0 + lean.max(0.0)) * half;
        let least = Vec3::new(-wide, -wide, (low - MARGIN) * half) - Vec3::splat(2.0);
        let most = Vec3::new(wide, wide, (high + MARGIN) * half) + Vec3::splat(2.0);
        (least.floor().as_ivec3(), most.ceil().as_ivec3())
    }
}

/// A map made a shape. See the module documentation.
pub struct Relief {
    /// What the shape is of, for the sizes of it not built yet.
    map: VectorMap,
    /// The shape at each of [`LEVELS`], built when a stamp first reads it: a
    /// brush's picture reads the coarsest, and the finest is most of what the
    /// three cost. `None` in one that cannot be built.
    levels: [OnceLock<Option<Level>>; LEVELS.len()],
    /// The deepest the map digs and the highest it rises, in half-widths
    /// of the square: at most nothing, and at least nothing.
    low: f32,
    high: f32,
    /// How far past the edge of the square the shape leans, in
    /// half-widths.
    lean: f32,
}

impl Relief {
    /// The shape of `map`, built at the coarsest size it can be, which is
    /// what says that it is one.
    pub fn of(map: &VectorMap) -> Result<Self, MapError> {
        // What the map does, read on the finest grid a shape is built on.
        let finest = LEVELS[LEVELS.len() - 1];
        let (mut low, mut high, mut lean) = (0.0_f32, 0.0_f32, 0.0_f32);
        for row in 0..=finest {
            for column in 0..=finest {
                let (u, v) = (grid(column, finest), grid(row, finest));
                let moved = Vec3::new(u, v, 0.0) + map.sample(u, v);
                low = low.min(moved.z);
                high = high.max(moved.z);
                lean = lean.max(moved.x.abs().max(moved.y.abs()) - 1.0);
            }
        }
        if high - low < 1.0e-4 {
            return Err(MapError::NoShape);
        }
        let relief = Self { map: map.clone(), levels: Default::default(), low, high, lean };
        if (0..LEVELS.len()).all(|size| relief.built(size).is_none()) {
            return Err(MapError::NoShape);
        }
        Ok(relief)
    }

    /// Every size of the shape, those not built yet built now: so that no
    /// stamp waits for one. A stamp that wants the one being built waits for
    /// it, and does not build it beside.
    pub fn build(&self) {
        for size in 0..LEVELS.len() {
            self.built(size);
        }
    }

    /// Whether every size of the shape has been built.
    pub fn is_built(&self) -> bool {
        self.levels.iter().all(|level| level.get().is_some())
    }

    /// The level of `LEVELS[size]`, built if it was not.
    fn built(&self, size: usize) -> Option<&Level> {
        let build = || {
            let floor = floor_of(self.low);
            Level::of(&self.map, LEVELS[size], floor, self.low, self.high, self.lean)
        };
        self.levels[size].get_or_init(build).as_ref()
    }

    /// The level a stamp `across` voxels of the model reads: the finest
    /// that is no finer than the stamp, so that a voxel of the shape is
    /// at least a voxel of the model and its field is a distance for as
    /// far as the model's is.
    ///
    /// Building one is work for every thread there is, so this is not to be
    /// called from inside such work: [`Draped::on`] asks it once.
    fn level(&self, across: f32) -> &Level {
        let finest = LEVELS.iter().rposition(|level| *level as f32 <= across).unwrap_or(0);
        (0..=finest)
            .rev()
            .chain(finest + 1..LEVELS.len())
            .find_map(|size| self.built(size))
            .expect("a relief has a level, or it is not made")
    }

    /// The highest it rises over the square and the deepest it digs
    /// under it, in half-widths of the square.
    pub fn span(&self) -> (f32, f32) {
        (self.low, self.high)
    }

    /// What it comes to with every size of it built, in bytes, whichever are
    /// built now: what a cache of shapes counts one as, since a size may be
    /// built long after the shape was put there. By arithmetic, from how far
    /// it leans and rises; nothing is built for it.
    pub fn most_bytes(&self) -> usize {
        let level = |across: &usize| {
            let (lo, hi) = Level::reads(*across, self.low, self.high, self.lean);
            if !FieldRegion::holds(lo, hi) {
                return 0;
            }
            let samples = FieldRegion::samples(lo, hi).unwrap_or(0) as usize;
            samples * size_of::<f32>() + coarse::Coarse::bytes(lo, hi)
        };
        size_of_val(self.map.vectors.as_slice()) + LEVELS.iter().map(level).sum::<usize>()
    }

    /// What it holds now, in bytes: [`Relief::most_bytes`] without the sizes
    /// that are not built.
    #[debug_ensures(ret <= self.most_bytes())]
    pub fn held_bytes(&self) -> usize {
        let levels = self.levels.iter().filter_map(|level| level.get()?.as_ref());
        let held = |level: &Level| size_of_val(level.field.layout().2) + level.coarse.held();
        size_of_val(self.map.vectors.as_slice()) + levels.map(held).sum::<usize>()
    }
}

/// Where a grid of `cells` puts its line `index`, from -1 to 1.
fn grid(index: usize, cells: usize) -> f32 {
    index as f32 / cells as f32 * 2.0 - 1.0
}

/// How far under the square the plate's floor is, in half-widths (a
/// negative height): twice as far as the map digs and a quarter of a
/// half-width more, so that the field down to the deepest the map digs
/// is the shape's and not the floor's. A quarter is four voxels of the
/// coarsest level, and a field is the distance to whatever is nearest:
/// with the floor nearer than that, the plate's own field stopped being
/// a height over it two and a half voxels down, and a stamp wrote the
/// difference into the body all over its square (found by the test of
/// the rim, 696 voxels of it).
fn floor_of(low: f32) -> f32 {
    2.0 * low - 2.0 * MARGIN - 0.25
}

/// How far past the square the plate a shape stands on goes, in voxels
/// of the level. The plate has a side, and within the band of it the
/// shape's field is the distance to that side and not to the plate's
/// top. With the side this far out, the field over the whole square is
/// the shape's and the plate's top's alone, and where the map does
/// nothing it is a point's height over the plate and nothing else.
const PLATE_PAST: usize = 6;

/// The map's shape as a closed mesh, with the square `across` units a
/// side: the displaced surface on a plate that goes [`PLATE_PAST`] past
/// the square each way, a skirt from the plate's rim down to `floor`
/// (in half-widths), and the floor.
fn shape(map: &VectorMap, across: usize, floor: f32) -> ExportMesh {
    let half = across as f32 * 0.5;
    let cells = across + 2 * PLATE_PAST;
    let side = cells + 1;
    // Where line `index` of the plate's grid is, in half-widths: line
    // `PLATE_PAST` is the edge of the square.
    let line = |index: usize| (index as f32 - PLATE_PAST as f32) / half - 1.0;
    let mut mesh = ExportMesh::default();
    for row in 0..side {
        for column in 0..side {
            let (u, v) = (line(column), line(row));
            mesh.positions.push((Vec3::new(u, v, 0.0) + map.sample(u, v)) * half);
        }
    }
    let top = |column: usize, row: usize| (column + row * side) as u32;
    for row in 0..cells {
        for column in 0..cells {
            let (a, b, c, d) = (
                top(column, row),
                top(column + 1, row),
                top(column + 1, row + 1),
                top(column, row + 1),
            );
            mesh.triangles.push([a, b, c]);
            mesh.triangles.push([a, c, d]);
        }
    }
    // The rim, once round with the plate on the left: along the bottom,
    // up the right, back along the top, down the left.
    let mut rim: Vec<(usize, usize)> = Vec::with_capacity(4 * cells);
    rim.extend((0..cells).map(|step| (step, 0)));
    rim.extend((0..cells).map(|step| (cells, step)));
    rim.extend((0..cells).map(|step| (cells - step, cells)));
    rim.extend((0..cells).map(|step| (0, cells - step)));
    let under = mesh.positions.len() as u32;
    for (column, row) in &rim {
        mesh.positions.push(Vec3::new(line(*column), line(*row), floor) * half);
    }
    let middle = mesh.positions.len() as u32;
    mesh.positions.push(Vec3::new(0.0, 0.0, floor) * half);
    for (at, (column, row)) in rim.iter().enumerate() {
        let next = (at + 1) % rim.len();
        let (here, there) = (top(*column, *row), top(rim[next].0, rim[next].1));
        let (below, beyond) = (under + at as u32, under + next as u32);
        // The skirt, facing out, and the floor, facing down.
        mesh.triangles.push([here, below, beyond]);
        mesh.triangles.push([here, beyond, there]);
        mesh.triangles.push([middle, beyond, below]);
    }
    mesh
}

/// How far the surface of a body is from a stamp's plane, over the
/// stamp's square: what a stamp is draped on.
#[derive(Debug, Clone, PartialEq)]
pub struct Heights {
    /// The grid covers the square and this much past it each way, in
    /// half-widths: a shape that leans past the edge is over surface too.
    reach: f32,
    /// `HEIGHT_CELLS + 1` a side, row by row from the bottom, in
    /// half-widths of the square.
    values: Vec<f32>,
    /// Which of them have no surface under them, the model having ended:
    /// each goes on from the ground beside it ([`go_on`]). Empty where every
    /// one has.
    bare: Vec<bool>,
    /// The lowest and the highest of them as they were measured, one with no
    /// surface under it taken as far down as was looked, and nought: what a
    /// stamp's box is measured by, so that how big one may be does not turn
    /// on where the ground is taken to go on.
    span: (f32, f32),
}

impl Heights {
    /// A flat surface in the stamp's own plane: a stamp on nothing, as
    /// a body of its own is built.
    pub fn flat() -> Self {
        Self {
            reach: 1.0,
            values: vec![0.0; (HEIGHT_CELLS + 1) * (HEIGHT_CELLS + 1)],
            bare: Vec::new(),
            span: (0.0, 0.0),
        }
    }

    /// The deepest and the highest ground there can be under a stamp of
    /// `half` voxels from its middle to its edge: what fits on this fits on
    /// any ([`Square::samples`]), and nothing is measured to know it. As far
    /// as is looked, and the last step of a ray.
    pub fn worst(half: f32) -> Self {
        let far = 1.0 + OUTSIDE / half;
        Self { span: (-far, far), ..Self::flat() }
    }

    /// The surface of `volume` **as it was before the open stroke**,
    /// measured from the plane through `centre` that `frame` spans (its
    /// `x` across the square, its `y` up it, its `z` out of it), over a
    /// square of half-width `half` and as far past it as `relief` leans.
    ///
    /// From each point of the grid the surface is looked for along the
    /// plane's normal, the nearest to the plane, as far as the square is
    /// half across. Where there is none that near, off the edge of the
    /// model, the ground goes on from what there is beside it ([`go_on`]).
    /// It was taken to be that far down, and a shape over the end of a model
    /// was draped down a cliff that is not there (issue 707).
    pub fn under(volume: &Volume, relief: &Relief, centre: Vec3, frame: Mat3, half: f32) -> Self {
        let (reach, rows) = Self::measured(volume, relief, centre, frame, half, true);
        let (mut values, mut bare): (Vec<f32>, Vec<bool>) =
            rows.into_flattened().into_iter().unzip();
        let span = (values.iter())
            .fold((0.0_f32, 0.0_f32), |(least, most), at| (least.min(*at), most.max(*at)));
        if bare.contains(&true) {
            go_on(&mut values, &bare);
        } else {
            bare.clear();
        }
        Self { reach, values, bare, span }
    }

    /// The deepest ground there can be ([`Heights::worst`]), and the highest
    /// there is: what fits on this fits on what [`Heights::under`] finds, for
    /// far less. The ground is above the square only where a point of the
    /// square is in the body, so each point outside it is one read.
    pub fn under_at_worst(
        volume: &Volume,
        relief: &Relief,
        centre: Vec3,
        frame: Mat3,
        half: f32,
    ) -> Self {
        let (_, rows) = Self::measured(volume, relief, centre, frame, half, false);
        let most = rows.as_flattened().iter().fold(0.0_f32, |most, (at, _)| most.max(*at));
        let (deepest, _) = Self::worst(half / volume.voxel_size()).span;
        Self { span: (deepest, most), ..Self::flat() }
    }

    /// How far the points measured reach, and for each, a row at a time, the
    /// height of the ground and whether there is none under it. With `below`
    /// false a point outside the body is not looked under.
    fn measured(
        volume: &Volume,
        relief: &Relief,
        centre: Vec3,
        frame: Mat3,
        half: f32,
        below: bool,
    ) -> (f32, Vec<[(f32, bool); HEIGHT_CELLS + 1]>) {
        let reach = 1.0 + relief.lean.clamp(0.0, 1.0);
        let voxel = volume.voxel_size();
        let side = HEIGHT_CELLS + 1;
        // A row at a time across the cores, and one sampler for the rays of a
        // row: each ray's reads are a step apart, and the next ray's foot is
        // beside the last's (`volume/sampler.rs`).
        let measured = |row: usize| {
            let mut sampler = volume.sampler_before();
            let mut heights = [(0.0, false); HEIGHT_CELLS + 1];
            for (column, height) in heights.iter_mut().enumerate() {
                let (u, v) = (grid(column, HEIGHT_CELLS) * reach, grid(row, HEIGHT_CELLS) * reach);
                let foot = centre + (frame.x_axis * u + frame.y_axis * v) * half;
                let mut read = |along: f32| sampler.sample(foot + frame.z_axis * along);
                let start = read(0.0);
                // Outside the body the surface is below, and inside it
                // above.
                let way = if start > 0.0 { -1.0 } else { 1.0 };
                if way < 0.0 && !below {
                    continue;
                }
                let (mut along, mut last) = (0.0_f32, start);
                let mut found = None;
                while along.abs() < half {
                    // The field is in voxels and no more than three of
                    // them, so a step of most of what it says cannot pass
                    // the surface, and half a voxel is the least step.
                    let step = (last.abs() * 0.9).max(0.5) * voxel;
                    let next = along + way * step;
                    let value = read(next);
                    if (value > 0.0) != (start > 0.0) {
                        let part = last / (last - value);
                        let part = if part.is_finite() { part } else { 0.5 };
                        found = Some(along + (next - along) * part);
                        break;
                    }
                    (along, last) = (next, value);
                }
                // Inside the body with no way out that near is no end of it.
                *height = (found.unwrap_or(way * half) / half, found.is_none() && way < 0.0);
            }
            heights
        };
        (reach, (0..side).into_par_iter().map(measured).collect())
    }

    /// Whether the model ends in the cell of the grid that holds a point of
    /// the square: some corner of it has no surface under it.
    fn ends(&self, u: f32, v: f32) -> bool {
        if self.bare.is_empty() {
            return false;
        }
        let side = HEIGHT_CELLS + 1;
        let cell = |at: f32| {
            let grid = (at + self.reach) / (2.0 * self.reach / HEIGHT_CELLS as f32);
            (grid.max(0.0) as usize).min(HEIGHT_CELLS - 1)
        };
        let corners = &self.bare[cell(u) + cell(v) * side..][..side + 2];
        corners[0] || corners[1] || corners[side] || corners[side + 1]
    }

    /// The height at a point of the square, and how steep the surface is
    /// there: one over the cosine of its slope.
    fn at(&self, u: f32, v: f32) -> (f32, f32) {
        let side = HEIGHT_CELLS + 1;
        let cell = 2.0 * self.reach / HEIGHT_CELLS as f32;
        let (x, y) = (
            ((u + self.reach) / cell).clamp(0.0, HEIGHT_CELLS as f32),
            ((v + self.reach) / cell).clamp(0.0, HEIGHT_CELLS as f32),
        );
        let (x0, y0) = ((x as usize).min(HEIGHT_CELLS - 1), (y as usize).min(HEIGHT_CELLS - 1));
        let (tx, ty) = (x - x0 as f32, y - y0 as f32);
        // The cell's four corners in one slice, and so one check of its
        // bounds: this is asked of every voxel.
        let corners = &self.values[x0 + y0 * side..][..side + 2];
        let (a, b, c, d) = (corners[0], corners[1], corners[side], corners[side + 1]);
        let height = (a + (b - a) * tx) * (1.0 - ty) + (c + (d - c) * tx) * ty;
        let slope = Vec2::new(
            ((b - a) * (1.0 - ty) + (d - c) * ty) / cell,
            ((c - a) * (1.0 - tx) + (d - b) * tx) / cell,
        );
        (height, (1.0 + slope.length_squared()).sqrt())
    }
}

/// Let the ground go on where a model ends: each of the heights that is
/// `bare`, with no surface under it, is made the mean of those beside it, a
/// ring at a time outward from those that have one. One that has is not
/// touched, and where none has there is nothing to go on from.
fn go_on(values: &mut [f32], bare: &[bool]) {
    let side = HEIGHT_CELLS + 1;
    let mut left = bare.to_vec();
    loop {
        let beside = |index: usize| {
            let (x, y) = (index % side, index / side);
            let (mut sum, mut count) = (0.0, 0);
            for y in y.saturating_sub(1)..=(y + 1).min(side - 1) {
                for x in x.saturating_sub(1)..=(x + 1).min(side - 1) {
                    if !left[x + y * side] {
                        (sum, count) = (sum + values[x + y * side], count + 1);
                    }
                }
            }
            (count > 0).then(|| (index, sum / count as f32))
        };
        let ring: Vec<_> =
            (0..left.len()).filter(|index| left[*index]).filter_map(beside).collect();
        if ring.is_empty() {
            return;
        }
        for (index, height) in ring {
            (values[index], left[index]) = (height, false);
        }
    }
}

/// A stamp that was not set down: its box is more than a stamp's may be
/// ([`crate::region::MAX_SAMPLES`]). The body is as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooBig;

impl std::fmt::Display for TooBig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the map is too big to stamp at that size")
    }
}

/// Where a stamp goes, and so how big it is: its square, the surface under
/// it and which way out it is. The shape itself is not read, which is what
/// [`Draped`] adds, so that a size can be tried ([`Square::samples`]) from
/// inside work for every thread and with no level built for it.
pub struct Square<'a> {
    relief: &'a Relief,
    heights: &'a Heights,
    centre: Vec3,
    frame: Mat3,
    /// Half the square across, in world units.
    half: f32,
    /// A voxel of the model, in world units.
    voxel_size: f32,
    /// Turned inside out: what the map raises is dug, and what it digs
    /// is raised.
    turned: bool,
}

/// A map's shape set down on a surface: to [`Join::stamp`], a DISPLACEMENT
/// of the body it is set down on, up and down ([`Draped::displaced`]).
///
/// It was a [`super::Solid`] as well, what is under its displaced surface
/// down to the plate's floor, and a stamp left as a body of its own was
/// built from that: the map's shape on a square slab (issue 278). A body
/// of its own is now what the stamp added, `solid/lifted.rs`.
pub struct Draped<'a> {
    square: Square<'a>,
    level: &'a Level,
}

impl<'a> Deref for Draped<'a> {
    type Target = Square<'a>;

    fn deref(&self) -> &Self::Target {
        &self.square
    }
}

/// The least change that is one, in voxels: less than this is the rounding
/// of two fields that say the same.
const NOTHING: f32 = 1.0e-4;

/// By how much more than the bare plate, in voxels of the level, a level's
/// field is solid where a part of the shape leans over the plate: less is
/// the rounding of two fields that say the same.
const LEANS: f32 = 1.0e-3;

/// How much more solid a level's field is, where it is `held`, than the
/// plate alone could be at `at`, a point of the level in its voxels, whose
/// square is `half` of them from its middle to its edge. More than [`LEANS`]
/// past the edge of the square, and a part of the shape leans out there.
///
/// The depth alone cannot say so: the plate goes [`PLATE_PAST`] past the
/// edge, and deep in it the field is the same clamp as deep in the shape.
/// But the plate's own field is never less than the height over its top, nor
/// than how far past its side a point is, so what is less is the shape. That
/// is what [`Draped::displaced`] asks of a voxel and `relief/coarse.rs` of a
/// block. (Issue 670: a voxel deep in the shape was left as it was, for not
/// being told from one deep in the plate, and a thick lean was hollow.)
fn leans_out(held: f32, at: Vec3, half: f32) -> f32 {
    let past = at.x.abs().max(at.y.abs()) - half - PLATE_PAST as f32;
    at.z.max(past).clamp(INSIDE, OUTSIDE) - held
}

impl<'a> Draped<'a> {
    /// `relief` set down with its square of half-width `half` in the
    /// plane through `centre` that `frame` spans, on the surface
    /// `heights` measured from that same plane, in a body of
    /// `voxel_size`.
    pub fn on(
        relief: &'a Relief,
        heights: &'a Heights,
        centre: Vec3,
        frame: Mat3,
        half: f32,
        voxel_size: f32,
        turned: bool,
    ) -> Option<Self> {
        let square = Square::on(relief, heights, centre, frame, half, voxel_size, turned)?;
        Some(Self { level: relief.level(2.0 * half / voxel_size), square })
    }

    /// World units to a voxel of the level read.
    fn scale(&self) -> f32 {
        self.half / (self.level.across as f32 * 0.5)
    }

    /// What the level's field says at a point of the square and a
    /// height over the draped surface, in voxels of the level: the
    /// shape's own field, read upside down when the stamp is turned.
    fn held(&self, local: Vec3, over: f32) -> f32 {
        let voxels = self.level.across as f32 * 0.5;
        let read = if self.turned { -over } else { over };
        self.level.field.sample(Vec3::new(local.x, local.y, read) * voxels)
    }

    /// What a voxel is to hold with the map's displacement in it, in
    /// voxels: `before` is what it held before the stroke and `value`
    /// what it holds now. `None` where the map changes nothing.
    ///
    /// **A difference, and not a shape.** The level's field is of the
    /// map's shape standing on a flat plate, and the field of the plate
    /// alone is a point's height over it. The difference of the two is
    /// what the map DOES to a flat surface, and that is added to the
    /// body's own field. Where the map does nothing the difference is
    /// nothing and the body is left exactly as it was, with no edge of a
    /// square to be found.
    ///
    /// The first build of this stage joined the shape to the body as a
    /// solid and took the air over it out as another. Where the map did
    /// nothing, the shape's top and the body's surface were the same
    /// surface said twice, by two fields that do not agree to the last
    /// fraction of a voxel, and every stamp left a faint dotted outline
    /// of its square: seen on a screen. Holding the solids back from the
    /// surface hid it and thinned every low part of every map.
    ///
    /// Where this comes to the same for all of a block of voxels is told
    /// without asking it of any of them: `relief/coarse.rs`, which is to be
    /// brought up to date with every change here. A test holds the two
    /// together.
    fn displaced(&self, point: Vec3, before: f32, value: f32) -> Option<f32> {
        let local = self.local(point);
        if local.x.abs() > self.wide() || local.y.abs() > self.wide() {
            return None;
        }
        let (surface, steep) = self.heights.at(local.x, local.y);
        let over = local.z - surface;
        let (low, high) = self.span();
        if over < low - MARGIN || over > high + MARGIN {
            return None;
        }
        let voxels = self.level.across as f32 * 0.5;
        // A voxel of the level, in voxels of the model, down this slope.
        let model = self.scale() / steep / self.voxel_size;
        let held = self.held(local, over);
        let known = held.abs() < OUTSIDE - 1.0e-3;
        let turn = if self.turned { -1.0 } else { 1.0 };

        // Past the edge of the square the map is nothing: only a part of
        // the shape that leans out over it, joined to the body, and solid
        // where the level's field is a clamp inside it.
        if local.x.abs() > 1.0 || local.y.abs() > 1.0 {
            if self.turned || leans_out(held, local.with_z(over) * voxels, voxels) <= LEANS {
                return None;
            }
            return Some(value.min(if known { held * model } else { INSIDE }));
        }
        // The displaced surface's own field, which turned inside out is
        // the other way up and the other way round.
        let field = turn * held;
        // The height over the plate, in voxels of the level, the way the
        // level is read.
        let plate = turn * over * voxels;
        if plate.abs() >= OUTSIDE {
            // Far from the plate there is only the shape. Over the
            // surface it adds, and where the level's field is a clamp
            // inside it, that is solid. Under the surface it digs, and a
            // clamp outside it is air.
            return if over > 0.0 {
                (field < OUTSIDE - 1.0e-3)
                    .then(|| value.min(if known { field * model } else { INSIDE }))
            } else {
                (field > INSIDE + 1.0e-3)
                    .then(|| value.max(if known { field * model } else { OUTSIDE }))
            };
        }
        let change = turn * (held - plate) * model;
        if change.abs() < NOTHING {
            return None;
        }
        // The body's own field where it is a distance, and where it is a
        // clamp the height over the surface it was measured as.
        let base = if before.abs() < OUTSIDE - 1.0e-3 { before } else { over * voxels * model };
        let moved = base + change;
        // Where the model ends the body's field may say how far its side is
        // and not how far its top, and past the end there is no body. What is
        // raised there stands on itself: solid from the shape's surface down
        // to two voxels of the level under the line of the ground, where the
        // field, three voxels deep at the most, is a voxel under the line's.
        // Where it is raised by less than a voxel there is nothing: a film
        // thinning out in the air is specks (`solid/lifted.rs`). Where the
        // body's surface is that line it is raised as anywhere.
        if change < 0.0 && self.heights.ends(local.x, local.y) {
            let stands = (field * model).max(1.0 + change);
            let on_it = before < OUTSIDE - 1.0e-3 && before - over * voxels * model < 1.0;
            return Some(value.min(if on_it { stands.min(moved) } else { stands }));
        }
        Some(if change < 0.0 { value.min(moved) } else { value.max(moved) })
    }
}

impl<'a> Square<'a> {
    /// [`Draped::on`] without the shape. `None` for a square of no size or
    /// that is nowhere.
    pub fn on(
        relief: &'a Relief,
        heights: &'a Heights,
        centre: Vec3,
        frame: Mat3,
        half: f32,
        voxel_size: f32,
        turned: bool,
    ) -> Option<Self> {
        (half.is_finite() && half > 0.0 && voxel_size > 0.0 && centre.is_finite()).then_some(Self {
            relief,
            heights,
            centre,
            frame,
            half,
            voxel_size,
            turned,
        })
    }

    /// How far from the middle of the square the shape reaches, in
    /// half-widths: the square, and as far past it as the shape leans.
    fn wide(&self) -> f32 {
        1.0 + self.relief.lean.max(0.0)
    }

    /// The heights the displaced surface is between, over the surface it
    /// is draped on, in half-widths.
    fn span(&self) -> (f32, f32) {
        let (low, high) = (self.relief.low, self.relief.high);
        if self.turned { (-high, -low) } else { (low, high) }
    }

    /// A point of the world in the stamp's own square: across, up, and
    /// its height over the stamp's plane, each in half-widths.
    ///
    /// The frame may be a mirror's, its axes the other way round: a
    /// stamp in a mirror is the stamp set down in the mirrored frame.
    fn local(&self, point: Vec3) -> Vec3 {
        self.frame.transpose() * (point - self.centre) / self.half
    }

    /// A box that holds every point the stamp can change
    /// ([`Draped::displaced`] is `None` outside it): the square and as far
    /// past it as the shape leans, from [`MARGIN`] under the deepest the
    /// map digs below the lowest of the surface under it, to as much over
    /// the highest it rises above the highest.
    fn bounds(&self) -> (Vec3, Vec3) {
        let (low, high) = self.span();
        let (floor, top) = (low - MARGIN, high + MARGIN);
        let (least, most) = self.heights.span;
        let wide = self.wide();
        let mut found = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for corner in 0..8 {
            let side = |bit: u8, low: f32, high: f32| if corner & bit == 0 { low } else { high };
            let local = Vec3::new(
                side(1, -wide, wide),
                side(2, -wide, wide),
                side(4, floor + least, top + most),
            );
            let world = self.centre + self.frame * (local * self.half);
            found = (found.0.min(world), found.1.max(world));
        }
        found
    }

    /// The voxels of `volume` the stamp may write: its box and two voxels
    /// more each way. Nothing for a stamp whose frame is no frame.
    fn reach(&self, volume: &Volume) -> Option<(IVec3, IVec3)> {
        let (low, high) = self.bounds();
        if !(low.is_finite() && high.is_finite()) {
            return None;
        }
        let pad = Vec3::splat(2.0 * volume.voxel_size());
        Some(volume.voxel_bounds(low - pad, high + pad))
    }

    /// Whether [`Join::stamp`] would set this down in `volume`: its box is
    /// no more than a stamp's may be. See the module documentation.
    pub fn fits(&self, volume: &Volume) -> bool {
        self.reach(volume).is_none_or(|(lo, hi)| FieldRegion::holds(lo, hi))
    }

    /// How many voxels of `volume` the stamp's box is: what
    /// [`Square::fits`] holds to [`crate::region::MAX_SAMPLES`]. Nought for
    /// a stamp whose frame is no frame.
    ///
    /// For what sets several stamps down in one move, a map in each of a
    /// symmetry's mirrors, and holds them together to what one stamp may
    /// be.
    pub fn samples(&self, volume: &Volume) -> i64 {
        self.reach(volume).map_or(0, |(lo, hi)| FieldRegion::samples(lo, hi).unwrap_or(i64::MAX))
    }
}

/// A stamp as an edit of the body: [`Draped::displaced`] of each voxel, by
/// what it held before the stroke and what it holds.
struct Displace<'a> {
    stamp: &'a Draped<'a>,
    reached: &'a coarse::Reached,
}

impl VoxelEdit for Displace<'_> {
    const SINCE: bool = true;

    fn voxel(&self, _voxel: IVec3, _position: Vec3, value: f32, _free: f32) -> f32 {
        debug_assert!(false, "a stamp is asked by what a voxel held before the stroke");
        value
    }

    fn since(
        &self,
        first: IVec3,
        values: &mut [f32],
        before: Option<Held<'_>>,
        local: IVec3,
        voxel_size: f32,
        free: f32,
    ) -> bool {
        if free <= 0.0 {
            return false;
        }
        let blocks = self.reached.brick(BrickCoord::containing(first));
        let mut changed = false;
        let mut put = |value: &mut f32, wanted: f32| {
            let new = (*value + (wanted - *value) * free).clamp(INSIDE, OUTSIDE);
            changed |= new != *value;
            *value = new;
        };
        let mut along = 0;
        while along < values.len() {
            let (end, open) = blocks.end(local + IVec3::X * along as i32);
            let next = (along + open).min(values.len());
            for (step, value) in (along as i32..).zip(&mut values[along..next]) {
                if let Some(end) = end {
                    put(value, end);
                    continue;
                }
                let position = (first + IVec3::X * step).as_vec3() * voxel_size;
                let was = before.map_or(*value, |before| before.at(local + IVec3::X * step));
                if let Some(wanted) = self.stamp.displaced(position, was, *value) {
                    put(value, wanted.clamp(INSIDE, OUTSIDE));
                }
            }
            along = next;
        }
        changed
    }
}

impl Join {
    /// Stamp a map into the body: its displacement, up and down, of the
    /// surface as it was before the stroke. Part of the stroke as a
    /// solid joined is: [`Join::clear`] takes it away, and one undo.
    /// Under a mask, by as much as the mask lets through.
    ///
    /// What a voxel held before the stroke is read out of the stroke's undo
    /// record and not from a copy of the box, so no memory is kept for it
    /// between moves or after the drag.
    ///
    /// A stamp whose box is more than one may be is not set down, and the
    /// body is as it was before the call: [`TooBig`], which
    /// [`Square::fits`] says beforehand.
    ///
    /// What does not reach the body is not set down, where the model ends
    /// under the stamp (`solid/loose.rs`). For stamps that are set down
    /// together, one in each mirror, [`Join::stamp_all`]: what joins a part of
    /// one may be another.
    pub fn stamp(&mut self, volume: &mut Volume, stamp: &Draped<'_>) -> Result<(), TooBig> {
        self.stamp_all(volume, std::slice::from_ref(stamp))
    }

    /// [`Join::stamp`] for each of `stamps`, or for none if one is too big.
    pub fn stamp_all(&mut self, volume: &mut Volume, stamps: &[Draped<'_>]) -> Result<(), TooBig> {
        if !stamps.iter().all(|stamp| stamp.fits(volume)) {
            return Err(TooBig);
        }
        for stamp in stamps {
            self.displace(volume, stamp)?;
        }
        if stamps.iter().any(|stamp| !stamp.heights.bare.is_empty()) {
            super::loose::take_off(volume);
        }
        Ok(())
    }

    #[contracts::debug_requires(volume.is_recording(), "a stamp displaces the body as it was before the stroke, which is the open stroke's undo record")]
    #[contracts::debug_ensures(ret.is_ok() || !old(stamp.fits(volume)), "a stamp is refused only for its size")]
    fn displace(&mut self, volume: &mut Volume, stamp: &Draped<'_>) -> Result<(), TooBig> {
        let Some((lo, hi)) = stamp.reach(volume) else {
            return Ok(());
        };
        if !FieldRegion::holds(lo, hi) {
            return Err(TooBig);
        }
        let reached = coarse::Reached::by(stamp, lo, hi);
        let decide = |preview: &BrickPreview| {
            let left = preview.mask == Some(PROTECTED) || reached.passes_over(preview.coord);
            if left { BrickVerdict::Skip } else { BrickVerdict::Whole }
        };
        let leave = |coord: BrickCoord, _: Held<'_>, lines: &mut [u32; BRICK_DIM * BRICK_DIM]| {
            reached.leave(coord, lines);
        };
        volume.edit_voxels_since(
            lo,
            hi,
            true,
            decide,
            leave,
            Displace { stamp, reached: &reached },
        );
        self.boxes.push((lo, hi));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::float_in;
    use glam::IVec3;

    const CENTRE: Vec3 = Vec3::splat(64.0);
    const RADIUS: f32 = 40.0;
    /// Half the stamp across, in voxels: the middle level of a relief,
    /// read at its own size.
    const HALF: f32 = 32.0;

    fn ball() -> Volume {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(CENTRE, RADIUS);
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// The frame of a stamp on top of the fixture ball: across along X,
    /// up the square along -Z, out along Y.
    fn frame() -> Mat3 {
        Mat3::from_cols(Vec3::X, -Vec3::Z, Vec3::Y)
    }

    /// The fixture ball stamped on top with `relief`, and the heights it
    /// was draped on.
    fn stamped(relief: &Relief, turned: bool) -> Volume {
        let mut volume = ball();
        let top = CENTRE + Vec3::Y * RADIUS;
        let mut join = Join::new();
        volume.begin_stroke();
        let heights = Heights::under(&volume, relief, top, frame(), HALF);
        let stamp = Draped::on(relief, &heights, top, frame(), HALF, 1.0, turned).expect("a stamp");
        join.stamp(&mut volume, &stamp).expect("a stamp this size fits");
        drop(volume.end_stroke());
        volume
    }

    /// How far from the ball's middle the surface is, looking DOWN the
    /// stamp's normal at a point of its square: the first solid met from
    /// well above.
    fn top_at(volume: &Volume, u: f32, v: f32) -> f32 {
        let foot = CENTRE + Vec3::Y * RADIUS + (frame().x_axis * u + frame().y_axis * v) * HALF;
        let mut along = 50.0;
        while along > -60.0 {
            if volume.sample_world(foot + Vec3::Y * along) < 0.0 {
                return along + 0.25;
            }
            along -= 0.25;
        }
        panic!("nothing under ({u}, {v})");
    }

    /// How far the ball's own surface is below the stamp's plane there.
    fn ball_at(u: f32, v: f32) -> f32 {
        let out = Vec2::new(u, v).length() * HALF;
        (RADIUS * RADIUS - out * out).sqrt() - RADIUS
    }

    /// A map is read the way a picture is laid: its first row is the top
    /// of the square, what is not square is read square, the rim is
    /// nothing, and what is not a map is refused.
    #[test]
    fn a_map_is_read_from_displacements() {
        // Four across and three down, each texel holding where it is.
        let vectors: Vec<[f32; 3]> = (0..3)
            .flat_map(|row| (0..4).map(move |column| [column as f32, row as f32, 1.0]))
            .collect();
        let map = VectorMap::from_vectors(4, 3, &vectors).expect("a map");
        assert_eq!(map.size(), 4);
        // Row 0 of the picture is the top of the square.
        assert!((map.vectors[3 * 4].y - 0.0).abs() < 1.0e-5, "the top row is not the first read");
        assert!((map.vectors[0].y - 2.0).abs() < 1.0e-5);
        assert!((map.vectors[1].x - 1.0).abs() < 1.0e-5);
        assert_eq!(map.sample(-1.0, 0.0), Vec3::ZERO, "the rim displaces something");
        assert_eq!(map.sample(1.2, 0.0), Vec3::ZERO);
        assert!(map.sample(0.0, 0.0).z > 0.5);
        assert_eq!(VectorMap::from_vectors(2, 9, &vectors), Err(MapError::TooSmall));
        assert_eq!(
            VectorMap::from_vectors(4, 4, &vectors),
            Err(MapError::WrongCount { expected: 16, found: 12 })
        );
        let mut broken = vectors.clone();
        broken[5][1] = f32::NAN;
        assert_eq!(VectorMap::from_vectors(4, 3, &broken), Err(MapError::NotFinite));
        let nothing = VectorMap::from_fn(16, |_, _| Vec3::ZERO);
        assert!(matches!(Relief::of(&nothing), Err(MapError::NoShape)));
    }

    /// Each map that comes with the application is a shape that leans
    /// over itself: somewhere there is air with the shape over it and
    /// the plate under it, which a height cannot say.
    #[test]
    fn the_maps_that_come_with_it_lean_over_themselves() {
        for kind in BuiltInMap::ALL {
            // Read at its middle size alone.
            let relief = Relief::of(&kind.map()).expect("a shape");
            let (low, high) = relief.span();
            assert!(low > -0.01 && high > 0.2, "{kind:?} is between {low} and {high}");
            let level = relief.level(64.0);
            let half = level.across as i32 / 2;
            let mut hangs = 0;
            for y in -half..=half {
                for x in -half..=half {
                    // Up from the plate: solid, then air, then solid again.
                    let mut changes = Vec::new();
                    let mut last = true;
                    for z in -1..(high * half as f32) as i32 + 3 {
                        let solid = level.field.get(IVec3::new(x, y, z)) < 0.0;
                        if solid != last {
                            changes.push(z);
                            last = solid;
                        }
                    }
                    if changes.len() >= 3 {
                        hangs += 1;
                    }
                }
            }
            assert!(hangs > 20, "{kind:?} hangs over itself at only {hangs} places");
        }
    }

    /// A stud stamped on a ball: it stands as high over the ball as the
    /// map says, its cap hangs over air, and at the rim of the square,
    /// where the map displaces nothing, the ball is where it was. No
    /// plinth, though the ball curves away under the square by several
    /// voxels.
    #[test]
    fn a_stamp_is_draped_on_the_surface() {
        let relief = Relief::of(&BuiltInMap::Stud.map()).expect("a shape");
        let volume = stamped(&relief, false);
        let (_, high) = relief.span();
        let top = top_at(&volume, 0.0, 0.0);
        assert!(
            (top - high * HALF).abs() < 1.5,
            "the stud stands {top} voxels over the ball and the map says {}",
            high * HALF
        );
        // The ball has curved away by this much at the rim of the square.
        assert!(ball_at(0.95, 0.0) < -10.0, "the fixture's ball is too flat to show a plinth");
        for (u, v) in
            [(0.95, 0.0), (-0.95, 0.0), (0.0, 0.95), (0.0, -0.95), (0.65, 0.65), (0.6, -0.6)]
        {
            let (found, wanted) = (top_at(&volume, u, v), ball_at(u, v));
            assert!(
                (found - wanted).abs() < 0.8,
                "at ({u}, {v}) the surface is at {found} and the ball was at {wanted}"
            );
        }
        // Where the map displaces nothing the body is exactly as it was:
        // past 0.93 of the way to the rim, every voxel, to the bit.
        let untouched = ball();
        let top_of_ball = CENTRE + Vec3::Y * RADIUS;
        let mut changed = 0;
        for z in 0..130 {
            for y in 60..130 {
                for x in 0..130 {
                    let voxel = IVec3::new(x, y, z);
                    let local = frame().transpose() * (voxel.as_vec3() - top_of_ball) / HALF;
                    let out = Vec2::new(local.x, local.y).length();
                    if out > 0.93
                        && volume.sample_voxel(voxel).to_bits()
                            != untouched.sample_voxel(voxel).to_bits()
                    {
                        changed += 1;
                    }
                }
            }
        }
        assert_eq!(changed, 0, "the body changed where the map displaces nothing");
        // Under the cap, outside the stem: air, with the cap over it.
        let under_cap = CENTRE
            + Vec3::Y * (RADIUS + ball_at(0.4, 0.0) + 0.18 * HALF)
            + frame().x_axis * (0.4 * HALF);
        assert!(volume.sample_world(under_cap) > 0.0, "there is no air under the stud's cap");
        assert!(
            volume.sample_world(under_cap + Vec3::Y * (0.22 * HALF)) < 0.0,
            "there is no cap over that air"
        );
    }

    /// A map that digs, digs, and turned inside out it raises by as
    /// much: a stamp is the displaced surface both ways.
    #[test]
    fn a_stamp_digs_as_well_as_raises() {
        let pit = VectorMap::from_fn(65, |u, v| {
            let dome = (1.0 - (u * u + v * v) / 0.36).max(0.0);
            Vec3::new(0.0, 0.0, -0.2 * dome)
        });
        let relief = Relief::of(&pit).expect("a shape");
        let (low, high) = relief.span();
        assert!((low + 0.2).abs() < 0.01 && high.abs() < 1.0e-4);
        let dug = top_at(&stamped(&relief, false), 0.0, 0.0);
        assert!(
            (dug + 0.2 * HALF).abs() < 1.0,
            "the pit is {dug} deep and the map says {}",
            0.2 * HALF
        );
        let raised = top_at(&stamped(&relief, true), 0.0, 0.0);
        assert!((raised - 0.2 * HALF).abs() < 1.0, "turned inside out it stands {raised} high");
        for volume in [stamped(&relief, false), stamped(&relief, true)] {
            let (found, wanted) = (top_at(&volume, 0.9, 0.0), ball_at(0.9, 0.0));
            assert!((found - wanted).abs() < 0.8, "the rim moved to {found} from {wanted}");
        }
    }

    /// A stamp is part of its stroke: cleared it leaves the ball as it
    /// was, and one undo takes it. It copies nothing of the body, so there
    /// is nothing of a copy left to be held when the drag has ended: the
    /// 256 MB of the largest used to be, until the application was closed
    /// (issue 281).
    #[test]
    fn a_stamp_is_one_stroke() {
        let relief = Relief::of(&BuiltInMap::Horn.map()).expect("a shape");
        let untouched = ball();
        let same = |one: &Volume, other: &Volume| {
            (0..130).all(|z| {
                (0..150).all(|y| {
                    (0..130).all(|x| {
                        let voxel = IVec3::new(x, y, z);
                        one.sample_voxel(voxel).to_bits() == other.sample_voxel(voxel).to_bits()
                    })
                })
            })
        };
        let mut volume = ball();
        let top = CENTRE + Vec3::Y * RADIUS;
        let mut join = Join::new();
        volume.begin_stroke();
        let heights = Heights::under(&volume, &relief, top, frame(), HALF);
        let stamp = Draped::on(&relief, &heights, top, frame(), HALF, 1.0, false).expect("a stamp");
        join.stamp(&mut volume, &stamp).expect("a stamp this size fits");
        assert!(!same(&volume, &untouched));
        assert!(join.spreads.region.layout().2.is_empty(), "a stamp copied the body");
        join.clear(&mut volume);
        assert!(same(&volume, &untouched), "a cleared stamp left something");
        drop(volume.end_stroke());
        let mut again = stamped(&relief, false);
        assert!(top_at(&again, 0.0, 0.0) > 5.0, "the horn does not stand on the ball");
        again.begin_stroke();
        drop(again.end_stroke());
    }

    /// Whatever the ground, a stamp's box is no bigger than on the worst there
    /// can be: on none, on a ball, inside a wall, turned every which way.
    #[test]
    fn no_ground_is_worse_than_the_worst() {
        let mut wall = Volume::new(1.0);
        wall.edit_voxels(IVec3::splat(-60), IVec3::new(70, 120, 120), |_, at, _| {
            (at.x - 65.0).clamp(INSIDE, OUTSIDE)
        });
        let relief = Relief::of(&BuiltInMap::Horn.map()).expect("a shape");
        for (which, body) in [Volume::new(1.0), ball(), wall].iter().enumerate() {
            for half in [5.0, 31.0, 70.0] {
                for turn in 0..12 {
                    let turn = turn as f32 * 0.7;
                    let frame = Mat3::from_euler(glam::EulerRot::XYZ, turn, turn * 1.7, turn);
                    let samples = |heights: Heights| {
                        Draped::on(&relief, &heights, CENTRE, frame, half, 1.0, false)
                            .expect("a stamp")
                            .samples(body)
                    };
                    let found = samples(Heights::under(body, &relief, CENTRE, frame, half));
                    let near = Heights::under_at_worst(body, &relief, CENTRE, frame, half);
                    let near = samples(near);
                    assert!(found <= near, "body {which}, {half} at {turn}: {found} of {near}");
                    let worst = samples(Heights::worst(half));
                    assert!(found <= worst, "body {which}, {half} at {turn}: {found} of {worst}");
                }
            }
        }
    }

    /// A stamp whose box is more than one may be is not set down: it says
    /// so, beforehand and when it is tried, and the body is as it was. It
    /// took the application down, from the copy of its box there was then
    /// (issue 277: "a field region of IVec3(417, 392, 448) would hold
    /// 73231872 samples, past the 67108864 limit"). A stamp that fits is
    /// set down by the same join afterwards.
    #[test]
    fn a_stamp_too_big_is_refused_and_the_body_left() {
        let top = CENTRE + Vec3::Y * RADIUS;
        for kind in BuiltInMap::ALL {
            // Its finest level is not what makes a stamp too big, and is most
            // of what a relief costs to make.
            let relief = Relief::of(&kind.map()).expect("a shape");
            let untouched = ball();
            let mut volume = ball();
            let mut join = Join::new();
            volume.begin_stroke();
            // 260 voxels from its middle to its edge, on a ball of 40: the
            // square alone is 520 voxels a side, and the surface under
            // most of it is as far below its plane as a stamp looks.
            let heights = Heights::under(&volume, &relief, top, frame(), 260.0);
            let stamp =
                Draped::on(&relief, &heights, top, frame(), 260.0, 1.0, false).expect("a stamp");
            assert!(!stamp.fits(&volume), "{kind:?}: a stamp 520 voxels across is said to fit");
            assert_eq!(join.stamp(&mut volume, &stamp), Err(TooBig), "{kind:?}");
            assert!(join.is_empty(), "{kind:?}: a stamp refused left something to put back");
            crate::testing::assert_same_field(&volume, &untouched, "a stamp refused");

            let heights = Heights::under(&volume, &relief, top, frame(), HALF);
            let stamp =
                Draped::on(&relief, &heights, top, frame(), HALF, 1.0, false).expect("a stamp");
            assert!(stamp.fits(&volume));
            assert_eq!(join.stamp(&mut volume, &stamp), Ok(()), "{kind:?}");
            assert!(top_at(&volume, 0.0, 0.0) > 2.0, "{kind:?}: nothing was set down after");
            drop(volume.end_stroke());
        }
    }

    proptest::proptest! {
        /// A level left out for being more than a region holds is not
        /// missed: however far a map leans, rises and digs, and however its
        /// square is turned, a stamp two voxels wider than a level or more
        /// that may be set down has that level's field within what a region
        /// holds. Arithmetic, and nothing is built. Half of them are not
        /// turned, and few are much wider than the level: a stamp's box is
        /// the least then, and so nearest to fitting where its level does
        /// not.
        #[test]
        fn a_stamp_that_fits_has_its_level(
            across in proptest::sample::select(LEVELS.to_vec()),
            wider in float_in(2.0..20.0),
            low in float_in(-12.0..0.0),
            high in float_in(0.0..12.0),
            lean in float_in(0.0..12.0),
            axis in [float_in(-1.0..1.0), float_in(-1.0..1.0), float_in(-1.0..1.0)],
            angle in proptest::prop_oneof![proptest::strategy::Just(0.0), float_in(0.0..6.3)],
        ) {
            let map = VectorMap::from_fn(3, |_, _| Vec3::ZERO);
            let relief = Relief { map, levels: Default::default(), low, high, lean };
            let heights = Heights::flat();
            let frame =
                Mat3::from_axis_angle(Vec3::from_array(axis).normalize_or(Vec3::Z), angle);
            let half = (across as f32 + wider) * 0.5;
            let stamp = Square::on(&relief, &heights, CENTRE, frame, half, 1.0, false)
                .expect("a stamp");
            let (lo, hi) = Level::reads(across, low, high, lean);
            proptest::prop_assert!(
                !stamp.fits(&Volume::new(1.0)) || FieldRegion::holds(lo, hi),
                "a stamp of {} samples fits, and its level is {lo} to {hi}",
                stamp.samples(&Volume::new(1.0)),
            );
        }
    }

    /// A size of a map's shape is built when a stamp first reads it, and not
    /// before: the coarsest with the shape, for that says it is one; no
    /// other by trying a square of any size; and each by the stamp that is as
    /// big as it, once.
    #[test]
    fn a_size_is_built_when_a_stamp_first_reads_it() {
        let relief = Relief::of(&BuiltInMap::Stud.map()).expect("a shape");
        let built = || relief.levels.each_ref().map(|level| level.get().is_some());
        assert_eq!(built(), [true, false, false]);
        let heights = Heights::flat();
        for half in [10.0, 40.0, 80.0] {
            let square = Square::on(&relief, &heights, CENTRE, frame(), half, 1.0, false);
            assert!(square.expect("a square").samples(&Volume::new(1.0)) > 0);
        }
        assert_eq!(built(), [true, false, false], "a size was built to be measured");
        let read = |half: f32| {
            let stamp = Draped::on(&relief, &heights, CENTRE, frame(), half, 1.0, false);
            std::ptr::from_ref(stamp.expect("a stamp").level)
        };
        assert_eq!(read(31.0), read(10.0), "a small stamp has a level of its own");
        assert_eq!(built(), [true, false, false], "a small stamp built a finer size");
        let finest = read(64.0);
        assert_eq!(built(), [true, false, true]);
        assert_eq!(read(80.0), finest, "the finest was built twice");
        assert!(!relief.is_built());
        relief.build();
        assert_eq!(built(), [true, true, true]);
        assert!(relief.is_built());
        assert_eq!(read(64.0), finest, "a size that was built was built again");
    }

    /// A map that leans three half-widths past its square and rises four has
    /// no finest level, and is a shape and is stamped all the same. Its
    /// finest would be 74 million samples, more than a region holds, which
    /// panics when it is asked for one.
    #[test]
    fn a_map_whose_finest_level_is_too_big_is_stamped_from_the_others() {
        let map = VectorMap::from_fn(9, |u, v| {
            let off = (1.0 - Vec2::new(u, v).length()).max(0.0);
            Vec3::new(4.0, 0.0, 4.0) * off
        });
        let relief = Relief::of(&map).expect("a shape");
        let (lo, hi) = Level::reads(128, relief.low, relief.high, relief.lean);
        assert!(!FieldRegion::holds(lo, hi), "the finest level would be held: {lo} to {hi}");
        assert_eq!([32.0, 64.0, 128.0].map(|across| relief.level(across).across), [32, 64, 64]);
        assert!(top_at(&stamped(&relief, false), 0.0, 0.0) > 2.0, "nothing was set down");
    }

    /// What a shape is said to come to is what it comes to once every size is
    /// built, one that has no finest size as well, and is said before any is.
    #[test]
    fn a_shape_says_what_every_size_of_it_comes_to() {
        let leaning = |by: f32| {
            VectorMap::from_fn(9, move |u, v| {
                let off = (1.0 - Vec2::new(u, v).length()).max(0.0);
                Vec3::new(by, 0.0, by) * off
            })
        };
        let maps = BuiltInMap::ALL.map(BuiltInMap::map).into_iter().chain([1.5, 4.0].map(leaning));
        for map in maps {
            let relief = Relief::of(&map).expect("a shape");
            let said = relief.most_bytes();
            assert!(relief.held_bytes() < said, "a size that is not built is said to be held");
            relief.build();
            assert_eq!(said, relief.held_bytes());
            assert_eq!(said, relief.most_bytes());
        }
    }

    /// The surface a stamp is draped on is the surface as it was before
    /// the open stroke, whatever the stroke has set down since: measured
    /// again with a horn standing on the ball, the heights are the bare
    /// ball's to the bit. The adversarial review of pull request 264 read
    /// the field as it is here in place of the field as it was, and no
    /// test noticed.
    #[test]
    fn the_heights_are_of_the_surface_before_the_stroke() {
        let relief = Relief::of(&BuiltInMap::Horn.map()).expect("a shape");
        let mut volume = ball();
        let top = CENTRE + Vec3::Y * RADIUS;
        let bits =
            |heights: &Heights| heights.values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        let bare = Heights::under(&volume, &relief, top, frame(), HALF);
        let mut join = Join::new();
        volume.begin_stroke();
        let stamp = Draped::on(&relief, &bare, top, frame(), HALF, 1.0, false).expect("a stamp");
        join.stamp(&mut volume, &stamp).expect("a stamp this size fits");
        assert!(volume.sample_world(top + Vec3::Y * 3.0) < 0.0, "the horn stands on the ball");
        let during = Heights::under(&volume, &relief, top, frame(), HALF);
        assert_eq!(bits(&during), bits(&bare), "the heights took in the stroke's own horn");
        drop(volume.end_stroke());
        let after = Heights::under(&volume, &relief, top, frame(), HALF);
        assert_ne!(bits(&after), bits(&bare), "with the stroke ended the horn is surface");
    }

    /// What it costs to make a map a shape and to set one down, printed: the
    /// three that come with the application, and one that leans past its
    /// square. Each stamp is set down on a ball of 200 voxels, and on one of
    /// 60 that ends short of the larger, and put back, twenty times over, and
    /// the median is what is said. Run by hand, in release: `cargo test
    /// --release -p hani-core -- --ignored what_a_stamp_costs --nocapture`.
    #[test]
    #[ignore = "a measurement, not a test"]
    fn what_a_stamp_costs() {
        let centre = Vec3::splat(256.0);
        let built_in = BuiltInMap::ALL.map(|kind| (format!("{kind:?}"), kind.map()));
        for (name, map) in
            built_in.into_iter().chain([("Leaning".into(), leaning_tests::leaning())])
        {
            let started = web_time::Instant::now();
            let relief = Relief::of(&map).expect("a shape");
            println!("{name}: its shape at its coarsest in {:?}", started.elapsed());
            for across in LEVELS {
                let started = web_time::Instant::now();
                relief.level(across as f32);
                println!("  and at {across} in {:?}", started.elapsed());
            }
            let stamps = [200.0, 60.0].map(|ball| [32.0, 90.0, 120.0].map(|half| (ball, half)));
            for (ball, half) in stamps.into_iter().flatten() {
                let mut volume = Volume::new(1.0);
                volume.seed_sphere(centre, ball);
                let top = centre + Vec3::Y * ball;
                let heights = Heights::under(&volume, &relief, top, frame(), half);
                let stamp =
                    Draped::on(&relief, &heights, top, frame(), half, 1.0, false).expect("a stamp");
                let Some((lo, hi)) = stamp.reach(&volume).filter(|_| stamp.fits(&volume)) else {
                    continue;
                };
                volume.begin_stroke();
                let mut join = Join::new();
                let mut took: Vec<_> = (0..20)
                    .map(|_| {
                        let started = web_time::Instant::now();
                        join.stamp(&mut volume, &stamp).expect("it fits");
                        let took = started.elapsed();
                        join.clear(&mut volume);
                        took
                    })
                    .collect();
                drop(volume.end_stroke());
                took.sort();
                println!(
                    "{name}: on a ball of {ball}, {:.0} voxels across in {:?}, {} blocks asked",
                    half * 2.0,
                    took[took.len() / 2],
                    coarse::Reached::by(&stamp, lo, hi).asked()
                );
            }
        }
    }
}
