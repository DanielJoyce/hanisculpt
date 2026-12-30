// SPDX-License-Identifier: AGPL-3.0-only

//! What of the model is behind the side a stamp is on: what the way a surface
//! faces ([`Side`]) cannot say by itself (issue 706).
//!
//! By its direction alone the far flank of a ridge is the far side of a wall,
//! and the back of a fold's next flank, which leans toward the stamp again, is
//! ground before it. So three things more are asked, each of the shape:
//!
//! 1. Whether the stamp **reaches** a surface: whether one gets there from
//!    under the stamp over the drawn surface without leaving the brush. The
//!    way goes through the cells the mesher draws through, from one to the
//!    next across a face with corners on both sides, so that the two sides of
//!    a wall of one voxel are two surfaces.
//! 2. What is **across the form** from it: where a line in from the surface,
//!    square to it, comes out again.
//! 3. Whether the two are **back to back** ([`back_to_back`]).
//!
//! A surface is behind the stamp's side where across the form from it is one
//! the stamp reaches, back to back with it. Then ([`Behind::share`]) a surface
//! turned away that the stamp reaches takes paint all the same unless it is
//! behind: a ridge's far flank, the far side of a bump on rough ground, the
//! next flank of a fold. But never one turned right about from the ground under
//! the stamp ([`Side::opposed`]): the rim of a leaf is as blunt as many a
//! ridge, and what is round it from the broad face is the leaf's back. And one
//! turned toward the stamp that it does not reach takes none where it is
//! behind: the back of that fold. One it does not reach and is not behind
//! anything, a plate beside another, takes what it always did.
//!
//! None of it is asked of a stamp with no surface turned away from it in
//! reach, which is nearly all of them, nor of one over a wall, whose surfaces
//! face it or are turned right about ([`Under::behind`]).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use glam::{IVec3, Vec3};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use super::facing::Side;
use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, INSIDE, OUTSIDE, brick_index};
use crate::paint::field::{PaintField, can_hold_paint};
use crate::paint::mirror::{Alike, VoxelFlip};
use crate::surface::{self, Foot};
use crate::volume::{Bits, NO_BITS, Volume};
pub(crate) fn same(a: &Option<super::behind::Behind>, b: &Option<Behind>, v: IVec3) -> bool {
    a.as_ref().map(|a| a.mark(v)) == b.as_ref().map(|b| b.mark(v))
}

/// The cosine of the angle between two surfaces, one turned about, from which
/// they begin to be back to back and at which they are, where the surface is
/// flat between them: a blade of 37 degrees has two flanks and one of 21 has
/// two sides (arithmetic).
const FLAT: (f32, f32) = (0.8, 0.93);

/// The same where the surface bends away between them, as it does round a
/// limb. By [`FLAT`] alone the underside of a limb 8 mm wide and 4 thick was
/// painted from 100 to about 150 degrees round under a brush of 6 mm, 364 of
/// its 585 vertices, and by this none (measured).
const BENT: (f32, f32) = (0.4, 0.6);

/// How far a surface falls away from its own plane, as a share of the way
/// gone along it, by which it is one that bends: a ball falls away by two
/// fifths of its radius in a radius (arithmetic).
const BENDS: f32 = 0.15;

/// What of that is the rounding a sharp crest has on the lattice, in voxels.
const CREST: f32 = 0.5;

/// How far from the surface, in voxels of value, a voxel is beside it: a
/// voxel of the surface is within one where the field is a distance.
const BESIDE: f32 = 1.5;

/// The cosine of the angle between the way a voxel faces and the way the
/// surface of its cell does, above which the cell answers for it: 18 degrees.
const ALIKE: f32 = 0.95;

/// How many times as far up and down as the brush goes a surface may be and be
/// one the stamp reaches. A brush lays its whole strength down to where it
/// stops, a radius under the stamp, and what is across the form from the last
/// of it is further off: with nothing beyond, the back of a crumpled sheet had
/// paint in a line there (seen in a test of Smooth).
pub(crate) const BEYOND: f32 = 1.5;

/// From how many bricks they are read across the cores.
const ACROSS_FROM: usize = 8;

/// How much two surfaces are back to back, 0..=1, by the cosine of the angle
/// between one's way out and the other's way in, and by how much the surface
/// bends away between them, 0..=1.
fn back_to_back(cosine: f32, bends: f32) -> f32 {
    let at = |flat: f32, bent: f32| flat + (bent - flat) * bends;
    let (from, to) = (at(FLAT.0, BENT.0), at(FLAT.1, BENT.1));
    ((cosine - from) / (to - from)).clamp(0.0, 1.0)
}

/// One voxel's answer: its top bit is whether the stamp reaches it, and the
/// rest how much of it is not behind the stamp's side.
type Mark = u8;
const REACHED: Mark = 0x80;
const CLEAR: Mark = 0x7f;

type Marks = FxHashMap<BrickCoord, Box<[Mark; BRICK_VOXELS]>>;

/// What the way it faces does not say of the voxels under one stamp.
#[derive(Debug, Default)]
pub(crate) struct Behind {
    marks: Arc<Marks>,
    /// Where the marks are another twin's: the copy from its side to this one.
    of: Option<VoxelFlip>,
}

/// What has been worked out for the twins of one stamp, so that it is worked
/// out once for those round which the model is the same: a copy of it, to the
/// bit, as [`Alike`] has it.
#[derive(Debug, Default)]
pub(crate) struct Twins {
    pub(crate) alike: Alike,
    known: Vec<Known>,
}

#[derive(Debug)]
struct Known {
    flip: Option<VoxelFlip>,
    /// Where it was asked, and of which sides: a twin whose copy takes voxels
    /// between voxels asks for itself.
    from: [Vec3; 2],
    sides: Vec<Side>,
    /// None where the way each surface faces said all there is.
    marks: Option<Arc<Marks>>,
}

impl Twins {
    /// Before the first twin of a stamp: another stamp may be in the same place
    /// with another radius, or after the shape has changed.
    pub(crate) fn start(&mut self) {
        self.known.clear();
    }
}

/// Where a stamp is asked about: in the room, or, for a mirror's twin whose
/// copy takes voxels to voxels, at the voxels of the stamp it is the image of
/// (`paint/mirror.rs`), so that the two sides answer alike to the bit.
pub(crate) struct Under<'a, W> {
    pub(crate) volume: &'a Volume,
    pub(crate) flip: Option<VoxelFlip>,
    /// The bricks the stamp is over, each with the box of its voxels that is.
    pub(crate) bricks: &'a [(BrickCoord, IVec3, IVec3)],
    /// Where the stamp is, and where it is swept from: in the asked places.
    pub(crate) from: [Vec3; 2],
    /// The box of voxels within [`BEYOND`] of the brush, in the asked places.
    pub(crate) lo: IVec3,
    pub(crate) hi: IVec3,
    /// Whether the brush gets to a point, in the asked places, were it to go
    /// so many times as far up and down as it does.
    pub(crate) within: W,
}

impl<W: Fn(Vec3, f32) -> bool + Sync> Under<'_, W> {
    /// What is behind the side the stamp is on, or `None` where the way each
    /// surface under it faces says all there is.
    pub(crate) fn behind(&self, sides: &[Side], twins: &mut Twins) -> Option<Behind> {
        let field = Field::over(self.volume, self.flip, self.lo, self.hi);
        let Twins { alike, known } = twins;
        for one in known.iter().filter(|one| one.from == self.from && one.sides == sides) {
            let Some(of) = VoxelFlip::between(one.flip, self.flip) else {
                continue;
            };
            if alike.round(self.volume, of, &[field.read_from()], 1.0) == [true] {
                let marks = Arc::clone(one.marks.as_ref()?);
                return Some(Behind { marks, of: Some(of) });
            }
        }
        let marks = self.anything_to_ask(sides).then(|| Arc::new(self.all_marks(&field, sides)));
        let (flip, from) = (self.flip, self.from);
        known.push(Known { flip, from, sides: sides.to_vec(), marks: marks.clone() });
        Some(Behind { marks: marks?, of: None })
    }

    fn all_marks(&self, field: &Field<'_>, sides: &[Side]) -> Marks {
        let reached = self.reached(field);
        let marked = |(coord, lo, hi): &(BrickCoord, IVec3, IVec3)| {
            let marks = self.marks(field, &reached, sides, *coord, *lo, *hi)?;
            Some((*coord, marks))
        };
        if self.bricks.len() < ACROSS_FROM {
            self.bricks.iter().filter_map(marked).collect()
        } else {
            self.bricks.par_iter().filter_map(marked).collect::<Vec<_>>().into_iter().collect()
        }
    }

    /// Whether the way the surfaces under the stamp face leaves anything to ask:
    /// one is turned away and not right about, or some are turned right about
    /// and others are aslant ([`Side::aslant`]). Those lean toward the stamp and
    /// may be behind: of a flat wall seen from the front there is none. By the
    /// voxels beside the surface: of the whole band they are a third.
    fn anything_to_ask(&self, sides: &[Side]) -> bool {
        let voxel_size = self.volume.voxel_size();
        let (aslant, about) = (AtomicBool::new(false), AtomicBool::new(false));
        let any = |(coord, lo, hi): &(BrickCoord, IVec3, IVec3)| {
            let Some(field @ Brick::Dense(values)) = self.volume.brick(*coord) else {
                return false;
            };
            rows(*coord, *lo, *hi).any(|(first, row)| {
                let held = &values[row..row + (hi.x - first.x + 1) as usize];
                held.iter().zip(0..).any(|(value, along)| {
                    if value.abs() >= BESIDE {
                        return false;
                    }
                    let voxel = first + IVec3::X * along;
                    let slope = self.volume.slope_in(field, voxel, row + along as usize);
                    let slope = self.asked_slope(slope);
                    let seen = if sides.iter().all(|side| side.takes(slope) >= 1.0) {
                        if !sides.iter().any(|side| side.aslant(slope)) {
                            return false;
                        }
                        Some(&aslant)
                    } else {
                        (opposed(sides, slope) >= 1.0).then_some(&about)
                    };
                    // Of its kind one is enough.
                    if seen.is_some_and(|seen| seen.load(Relaxed))
                        || !(self.within)(self.asked(voxel).as_vec3() * voxel_size, 1.0)
                    {
                        return false;
                    }
                    let Some(seen) = seen else {
                        return true;
                    };
                    seen.store(true, Relaxed);
                    aslant.load(Relaxed) && about.load(Relaxed)
                })
            })
        };
        if self.bricks.len() < ACROSS_FROM {
            self.bricks.iter().any(any)
        } else {
            self.bricks.par_iter().any(any)
        }
    }

    /// Which of the stamp's voxels `voxel` answers for.
    #[inline]
    fn asked(&self, voxel: IVec3) -> IVec3 {
        self.flip.map_or(voxel, |flip| flip.source(voxel))
    }

    #[inline]
    fn asked_slope(&self, slope: Vec3) -> Vec3 {
        self.flip.map_or(slope, |flip| flip.back(slope))
    }

    /// The cells of the drawn surface that the stamp gets to.
    fn reached(&self, field: &Field<'_>) -> Cells {
        let voxel_size = self.volume.voxel_size();
        let mut cells = Cells::none(self.lo - IVec3::splat(2), self.hi + IVec3::ONE);
        let mut next: Vec<IVec3> = Vec::new();
        for from in self.from {
            for cell in field.nearest_cells(from / voxel_size) {
                if cells.add(cell) {
                    next.push(cell);
                }
            }
        }
        while let Some(cell) = next.pop() {
            let corners = field.corners(cell);
            for (step, face) in FACES {
                if corners & face == 0 || corners & face == face {
                    continue;
                }
                let beside = cell + step;
                let middle = (beside.as_vec3() + Vec3::splat(0.5)) * voxel_size;
                if !cells.has(beside) && (self.within)(middle, BEYOND) && cells.add(beside) {
                    next.push(beside);
                }
            }
        }
        cells
    }

    /// The marks of one brick, or `None` where the way each of its surfaces
    /// faces says all there is.
    fn marks(
        &self,
        field: &Field<'_>,
        reached: &Cells,
        sides: &[Side],
        coord: BrickCoord,
        lo: IVec3,
        hi: IVec3,
    ) -> Option<Box<[Mark; BRICK_VOXELS]>> {
        let own = self.volume.brick(coord).filter(|field| can_hold_paint(field))?;
        let voxel_size = self.volume.voxel_size();
        let mut marks: Option<Box<[Mark; BRICK_VOXELS]>> = None;
        let mut asked_cells = Answers::round(self.asked(lo), self.asked(hi));
        for (voxel, index) in each(coord, lo, hi) {
            let value = own_value(own, index);
            if !PaintField::paintable(value) {
                continue;
            }
            let asked = self.asked(voxel);
            let slope = self.asked_slope(self.volume.slope_in(own, voxel, index));
            // It faces no way: a voxel of a thin wall that both its sides are
            // drawn from.
            if slope.length() < super::facing::A_SLOPE {
                continue;
            }
            // Turned right about: none of it, whatever is across from it.
            let opposed = opposed(sides, slope);
            if opposed >= 1.0 {
                continue;
            }
            let Some((foot, (cell, there))) = surface::foot_of(asked, value, slope)
                .and_then(|foot| Some((foot, field.cell_of(reached, foot.at, foot.normal)?)))
            else {
                continue;
            };
            if there && sides.iter().all(|side| side.takes(slope) >= 1.0) {
                continue;
            }
            // Nothing of it to take away.
            if !there && sides.iter().all(|side| side.takes(slope) <= 0.0) {
                continue;
            }
            if !(self.within)(asked.as_vec3() * voxel_size, 1.0) {
                continue;
            }
            let answer = asked_cells.of(cell, || {
                let foot = field.foot_in(cell)?;
                Some((foot.normal, self.behind_what_is_reached(field, reached, foot)))
            });
            // At an edge of the form one cell stands for voxels that face two
            // ways: there each is asked by the way it faces itself.
            let behind = match answer {
                Some((normal, behind)) if behind >= 1.0 || normal.dot(foot.normal) > ALIKE => {
                    behind
                }
                _ => self.behind_what_is_reached(field, reached, foot),
            };
            // One toward the stamp is not opposed at all.
            let clear = (1.0 - behind) * (1.0 - opposed);
            let clear = (clear * f32::from(CLEAR)).round() as Mark;
            let mark = if there { clear | REACHED } else { clear };
            if mark != CLEAR {
                marks.get_or_insert_with(|| Box::new([CLEAR; BRICK_VOXELS]))[index] = mark;
            }
        }
        marks
    }

    /// How much what is across the form from `foot` is back to back with it,
    /// if the stamp reaches it. A form that goes on past the stamp has nothing
    /// across it.
    fn behind_what_is_reached(&self, field: &Field<'_>, reached: &Cells, foot: Foot) -> f32 {
        // Out of the voxel the foot is in, and then by what the field says is
        // free of a surface, but never less than a quarter.
        let mut gone = 0.75;
        let (lo, hi) = (self.lo.as_vec3(), self.hi.as_vec3());
        let out = loop {
            let at = foot.at - foot.normal * gone;
            if at.cmplt(lo).any() || at.cmpgt(hi).any() {
                return 0.0;
            }
            let from = gone;
            let distance = field.between(at);
            if !surface::inside(distance) {
                break at;
            }
            gone += (-distance).max(0.25);
            // Through a brick that is all inside, by the steps it would take,
            // unread.
            if distance <= INSIDE {
                let end = from + field.solid_for(at, -foot.normal);
                while gone < end {
                    gone -= INSIDE;
                }
            }
        };
        // The end is up to a step past the surface.
        let there = |at| field.cell_of(reached, at, foot.normal).is_some_and(|(_, there)| there);
        if !there(out) && !there(out + foot.normal * 0.5) {
            return 0.0;
        }
        let across = field.slope_between(out).normalize_or_zero();
        // Toward where the two would meet, along the surface: how far has it
        // fallen away half as far on as the form is thick?
        let toward = across + foot.normal;
        let toward = (toward - foot.normal * toward.dot(foot.normal)).normalize_or_zero();
        let along = gone * 0.5;
        let fallen = field.between(foot.at + toward * along);
        // The field says no more than its band's depth.
        let bends = if fallen >= OUTSIDE * 0.97 {
            1.0
        } else {
            ((fallen - CREST) / (along * BENDS)).clamp(0.0, 1.0)
        };
        back_to_back(-across.dot(foot.normal), bends)
    }
}

impl Behind {
    #[inline]
    pub(crate) fn mark(&self, voxel: IVec3) -> Mark {
        let voxel = self.of.map_or(voxel, |of| of.source(voxel));
        let coord = BrickCoord::containing(voxel);
        self.marks.get(&coord).map_or(CLEAR, |marks| {
            let local = voxel - coord.origin();
            marks[brick_index(local.x as usize, local.y as usize, local.z as usize)]
        })
    }

    /// How much of what the stamp lays the voxel takes, 0..=1, of which the
    /// way it faces says `faces`.
    #[inline]
    pub(crate) fn share(&self, voxel: IVec3, faces: f32) -> f32 {
        let mark = self.mark(voxel);
        if mark == CLEAR {
            return faces;
        }
        let clear = f32::from(mark & CLEAR) / f32::from(CLEAR);
        if mark & REACHED != 0 { faces.max(clear) } else { faces * clear }
    }

    /// How much a voxel that faces the stamp is before it, 0..=1, for one that
    /// reads what is under it.
    #[inline]
    pub(crate) fn before(&self, voxel: IVec3) -> f32 {
        self.share(voxel, 1.0)
    }
}

/// How much of what a stamp on `side` lays the voxel takes, by the `slope` of
/// the field there and what is `behind` the stamp's side, where that was
/// asked: the one rule of which side of the model a stamp is on.
#[inline]
pub(crate) fn takes(behind: Option<&Behind>, side: &Side, voxel: IVec3, slope: Vec3) -> f32 {
    let faces = side.takes(slope);
    behind.map_or(faces, |behind| behind.share(voxel, faces))
}

/// How much a surface is turned right about from every one of `sides`.
#[inline]
fn opposed(sides: &[Side], slope: Vec3) -> f32 {
    sides.iter().map(|side| side.opposed(slope, slope.length())).fold(1.0, f32::min)
}

/// The first voxel of each row of a brick that is in the box from `lo` to
/// `hi`, and where it is in the brick.
fn rows(coord: BrickCoord, lo: IVec3, hi: IVec3) -> impl Iterator<Item = (IVec3, usize)> {
    let origin = coord.origin();
    let (lo, hi) = (lo - origin, hi - origin);
    (lo.z..=hi.z).flat_map(move |z| {
        (lo.y..=hi.y).map(move |y| {
            let at = IVec3::new(lo.x, y, z);
            (origin + at, brick_index(at.x as usize, y as usize, z as usize))
        })
    })
}

/// Each voxel of the same.
fn each(coord: BrickCoord, lo: IVec3, hi: IVec3) -> impl Iterator<Item = (IVec3, usize)> {
    rows(coord, lo, hi).flat_map(move |(first, row)| {
        (0..=hi.x - lo.x).map(move |along| (first + IVec3::X * along, row + along as usize))
    })
}

#[inline]
fn own_value(field: &Brick, index: usize) -> f32 {
    match field {
        Brick::Uniform(value) => *value,
        Brick::Dense(values) => values[index],
    }
}

/// What a cell answers: the way out of its surface, and how much of it is
/// behind what the stamp reaches. Nothing where it faces no way.
type Answer = Option<(Vec3, f32)>;

/// What was worked out of the cells the voxels of one brick stand for: once a
/// cell, which six or so voxels one over the other share.
struct Answers {
    lo: IVec3,
    size: IVec3,
    /// One more than the place of the cell's answer, and nought where it was
    /// not asked.
    places: Vec<u32>,
    held: Vec<Answer>,
}

impl Answers {
    /// For the voxels of the box between two corners: a voxel's cell is no
    /// further from it than the band is deep, and one beside that.
    fn round(one: IVec3, other: IVec3) -> Self {
        let lo = one.min(other) - IVec3::splat(5);
        let size = one.max(other) + IVec3::splat(5) - lo + IVec3::ONE;
        Self { lo, size, places: vec![0; size.element_product() as usize], held: Vec::new() }
    }

    #[inline]
    fn of(&mut self, cell: IVec3, answer: impl FnOnce() -> Answer) -> Answer {
        let at = cell - self.lo;
        let at = (at.x + (at.y + at.z * self.size.y) * self.size.x) as usize;
        if self.places[at] == 0 {
            self.held.push(answer());
            self.places[at] = self.held.len() as u32;
        }
        self.held[self.places[at] as usize - 1]
    }
}

/// The eight corners of a cell, in the order of the bits of
/// [`Field::corners`].
const CORNERS: [IVec3; 8] = [
    IVec3::new(0, 0, 0),
    IVec3::new(1, 0, 0),
    IVec3::new(0, 1, 0),
    IVec3::new(1, 1, 0),
    IVec3::new(0, 0, 1),
    IVec3::new(1, 0, 1),
    IVec3::new(0, 1, 1),
    IVec3::new(1, 1, 1),
];

/// The way to the cell across each face, and the corners of that face.
const FACES: [(IVec3, u8); 6] = [
    (IVec3::NEG_X, 0b0101_0101),
    (IVec3::X, 0b1010_1010),
    (IVec3::NEG_Y, 0b0011_0011),
    (IVec3::Y, 0b1100_1100),
    (IVec3::NEG_Z, 0b0000_1111),
    (IVec3::Z, 0b1111_0000),
];

/// The field round a stamp, in the asked places: its bricks looked up once.
struct Field<'a> {
    flip: Option<VoxelFlip>,
    /// The box of voxels it is read in, in the asked places.
    lo: IVec3,
    hi: IVec3,
    first: IVec3,
    count: IVec3,
    bricks: Vec<Option<&'a Brick>>,
    /// How far on in a brick the next voxel along each axis is.
    steps: [isize; 3],
}

/// How far out of the box of its voxels a stamp reads the field: a step out
/// of the form and the slope there, between voxels.
const ROUND: i32 = 4;

impl<'a> Field<'a> {
    fn over(volume: &'a Volume, flip: Option<VoxelFlip>, lo: IVec3, hi: IVec3) -> Self {
        let (lo, hi) = (lo - IVec3::splat(ROUND), hi + IVec3::splat(ROUND));
        let (one, other) = flip.map_or((lo, hi), |flip| (flip.image(lo), flip.image(hi)));
        let first = BrickCoord::containing(one.min(other)).0;
        let count = BrickCoord::containing(one.max(other)).0 - first + IVec3::ONE;
        let bricks = (0..count.element_product())
            .map(|at| {
                let step =
                    IVec3::new(at % count.x, at / count.x % count.y, at / (count.x * count.y));
                volume.brick(BrickCoord(first + step))
            })
            .collect();
        let steps = IVec3::AXES.map(|axis| {
            let turned = flip.map_or(axis, |flip| flip.image(axis) - flip.image(IVec3::ZERO));
            turned.dot(IVec3::new(1, BRICK_DIM as i32, (BRICK_DIM * BRICK_DIM) as i32)) as isize
        });
        Self { flip, lo, hi, first, count, bricks, steps }
    }

    /// The box of the model it is read from. A slope is read a voxel past it.
    fn read_from(&self) -> (IVec3, IVec3) {
        let (one, other) =
            self.flip.map_or((self.lo, self.hi), |flip| (flip.image(self.lo), flip.image(self.hi)));
        (one.min(other), one.max(other))
    }

    /// The field at a voxel, and outside past the box: by the box and not by
    /// the bricks looked up, which lie otherwise on the two sides of a mirror.
    #[inline]
    fn at(&self, voxel: IVec3) -> f32 {
        if voxel.cmplt(self.lo).any() || voxel.cmpgt(self.hi).any() {
            return OUTSIDE;
        }
        let voxel = self.flip.map_or(voxel, |flip| flip.image(voxel));
        let coord = BrickCoord::containing(voxel);
        self.brick(coord).map_or(OUTSIDE, |brick| {
            let local = voxel - coord.origin();
            brick.get(local.x as usize, local.y as usize, local.z as usize)
        })
    }

    #[inline]
    fn brick(&self, coord: BrickCoord) -> Option<&'a Brick> {
        let step = coord.0 - self.first;
        self.bricks[(step.x + (step.y + step.z * self.count.y) * self.count.x) as usize]
    }

    /// The field at the eight corners of a cell, in the order of [`CORNERS`]:
    /// out of one brick where they are in one.
    #[inline]
    fn eight(&self, cell: IVec3) -> [f32; 8] {
        if cell.cmpge(self.lo).all() && cell.cmplt(self.hi).all() {
            let image = |at: IVec3| self.flip.map_or(at, |flip| flip.image(at));
            let (one, other) = (image(cell), image(cell + IVec3::ONE));
            let coord = BrickCoord::containing(one);
            if coord == BrickCoord::containing(other) {
                return match self.brick(coord) {
                    None => [OUTSIDE; 8],
                    Some(Brick::Uniform(value)) => [*value; 8],
                    Some(Brick::Dense(values)) => {
                        let local = one - coord.origin();
                        let first =
                            brick_index(local.x as usize, local.y as usize, local.z as usize);
                        let [x, y, z] = self.steps;
                        [0, x, y, x + y, z, x + z, y + z, x + y + z]
                            .map(|step| values[first.wrapping_add_signed(step)])
                    }
                };
            }
        }
        CORNERS.map(|corner| self.at(cell + corner))
    }

    #[inline]
    fn between(&self, at: Vec3) -> f32 {
        let base = at.floor();
        surface::trilinear_of(self.eight(base.as_ivec3()), at - base)
    }

    /// The surface of a cell it is drawn through, and the way out there.
    fn foot_in(&self, cell: IVec3) -> Option<Foot> {
        let at = self.middle(cell);
        Some(Foot { at, normal: self.slope_between(at).try_normalize()? })
    }

    /// How far on from `at` along `way` the field is all inside, as far as one
    /// brick says: nought but in a brick of one value.
    fn solid_for(&self, at: Vec3, way: Vec3) -> f32 {
        let image = |at: IVec3| self.flip.map_or(at, |flip| flip.image(at));
        let coord = BrickCoord::containing(image(at.floor().as_ivec3()));
        match self.brick(coord) {
            Some(Brick::Uniform(value)) if *value <= INSIDE => {}
            _ => return 0.0,
        }
        let source = |at: IVec3| self.flip.map_or(at, |flip| flip.source(at)).as_vec3();
        let (one, other) = (source(coord.origin()), source(coord.max_voxel()));
        let end = Vec3::select(way.cmpgt(Vec3::ZERO), one.max(other), one.min(other));
        let along = (end - at) / way;
        // Square to an axis it does not leave by that one.
        Vec3::select(way.abs().cmplt(Vec3::splat(1e-6)), Vec3::INFINITY, along).min_element()
    }

    /// The slope of the field between the corners of the cell `at` is in: a
    /// voxel's own is over two voxels, and in a wall of two reads the other
    /// side with it.
    fn slope_between(&self, at: Vec3) -> Vec3 {
        let base = at.floor();
        let f = at - base;
        let v = self.eight(base.as_ivec3());
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let over = |a: [f32; 4], s: f32, t: f32| lerp(lerp(a[0], a[1], s), lerp(a[2], a[3], s), t);
        Vec3::new(
            over([v[1] - v[0], v[3] - v[2], v[5] - v[4], v[7] - v[6]], f.y, f.z),
            over([v[2] - v[0], v[3] - v[1], v[6] - v[4], v[7] - v[5]], f.x, f.z),
            over([v[4] - v[0], v[5] - v[1], v[6] - v[2], v[7] - v[3]], f.x, f.y),
        )
    }

    /// Which corners of a cell are inside, a bit each.
    #[inline]
    fn corners(&self, cell: IVec3) -> u8 {
        let eight = self.eight(cell);
        (0..8).fold(0, |bits, bit| bits | u8::from(surface::inside(eight[bit])) << bit)
    }

    fn drawn(&self, cell: IVec3) -> bool {
        !matches!(self.corners(cell), 0 | 0xff)
    }

    /// Where the surface is in a cell it is drawn through: the middle of
    /// where it crosses the cell's edges, as the mesher has it.
    fn middle(&self, cell: IVec3) -> Vec3 {
        let eight = self.eight(cell);
        let mut sum = Vec3::ZERO;
        let mut crossed = 0.0;
        for (at, corner) in CORNERS.iter().enumerate() {
            for axis in [1, 2, 4].into_iter().filter(|axis| at & axis == 0) {
                let (one, other) = (eight[at], eight[at | axis]);
                if surface::inside(one) != surface::inside(other) {
                    sum += corner.as_vec3().lerp(CORNERS[at | axis].as_vec3(), one / (one - other));
                    crossed += 1.0;
                }
            }
        }
        cell.as_vec3() + sum / f32::max(crossed, 1.0)
    }

    /// The cells of the drawn surface nearest to a point, in voxels, of those
    /// within two: more than one only where they are as near as each other,
    /// so that a mirror finds the images.
    fn nearest_cells(&self, point: Vec3) -> Vec<IVec3> {
        let mut nearest = (f32::INFINITY, Vec::new());
        for cell in self.cells_round(point, 2) {
            let gap = self.middle(cell).distance(point);
            if gap < nearest.0 - 1e-3 {
                nearest = (gap, vec![cell]);
            } else if gap < nearest.0 + 1e-3 {
                nearest.1.push(cell);
            }
        }
        nearest.1
    }

    fn cells_round(&self, point: Vec3, out: i32) -> impl Iterator<Item = IVec3> {
        let own = point.floor().as_ivec3();
        let side = move || -out..=out;
        side()
            .flat_map(move |z| side().flat_map(move |y| side().map(move |x| IVec3::new(x, y, z))))
            .map(move |step| own + step)
            .filter(|cell| self.drawn(*cell))
    }

    /// The cell of the drawn surface a point beside it is of, and whether that
    /// is one of `reached`: the cell the point is in, or a little in or out from
    /// it by the way out `normal` (a flat face on the lattice is between two
    /// cells and drawn through one), or where the surface is not drawn through
    /// those, the one beside it nearest to the point, one that is reached
    /// before one that is not.
    fn cell_of(&self, reached: &Cells, point: Vec3, normal: Vec3) -> Option<(IVec3, bool)> {
        let mut last = None;
        for off in [0.0, -0.25, 0.25] {
            let cell = (point + normal * off).floor().as_ivec3();
            if last == Some(cell) {
                continue;
            }
            last = Some(cell);
            if reached.has(cell) {
                return Some((cell, true));
            }
            if self.drawn(cell) {
                return Some((cell, false));
            }
        }
        let mut nearest = (f32::INFINITY, None);
        for cell in self.cells_round(point, 1) {
            let gap = self.middle(cell).distance(point);
            let there = reached.has(cell);
            if gap < nearest.0 - 1e-3 || (gap < nearest.0 + 1e-3 && there) {
                nearest = (gap, Some((cell, there)));
            }
        }
        nearest.1
    }
}

/// Some of the cells of a box, a bit each, by the bricks the box is over.
struct Cells {
    first: IVec3,
    count: IVec3,
    bricks: Vec<Bits>,
}

impl Cells {
    fn none(lo: IVec3, hi: IVec3) -> Self {
        let first = BrickCoord::containing(lo).0;
        let count = BrickCoord::containing(hi).0 - first + IVec3::ONE;
        Self { first, count, bricks: vec![NO_BITS; count.element_product() as usize] }
    }

    /// The brick a cell is in, the row of it and the bit of that.
    #[inline]
    fn place(&self, cell: IVec3) -> Option<(usize, usize, u32)> {
        let coord = BrickCoord::containing(cell);
        let (at, local) = (coord.0 - self.first, cell - coord.origin());
        if at.cmplt(IVec3::ZERO).any() || at.cmpge(self.count).any() {
            return None;
        }
        let brick = at.x + (at.y + at.z * self.count.y) * self.count.x;
        Some((brick as usize, local.y as usize + local.z as usize * BRICK_DIM, 1 << local.x))
    }

    /// Whether the cell is of the box and was not among them.
    fn add(&mut self, cell: IVec3) -> bool {
        let Some((brick, row, bit)) = self.place(cell) else {
            return false;
        };
        let held = &mut self.bricks[brick][row];
        let new = *held & bit == 0;
        *held |= bit;
        new
    }

    #[inline]
    fn has(&self, cell: IVec3) -> bool {
        self.place(cell).is_some_and(|(brick, row, bit)| self.bricks[brick][row] & bit != 0)
    }
}
