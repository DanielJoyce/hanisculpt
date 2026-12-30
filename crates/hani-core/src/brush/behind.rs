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

mod kept;
mod reached;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use glam::{IVec3, Vec3};
use rayon::prelude::*;

use self::kept::{Asked, Backs, Kept, READ};
use self::reached::Cells;
use super::facing::Side;
use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, INSIDE, OUTSIDE, brick_index};
use crate::paint::field::{PaintField, bricks_between, can_hold_paint};
use crate::paint::mirror::{Alike, VoxelFlip};
use crate::surface::{self, Foot};
use crate::volume::{Bits, NO_BITS, Volume, line_in_band, voxels};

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

/// How far from the surface, in voxels of value, a voxel is beside it: a
/// voxel of the surface is within one where the field is a distance.
const BESIDE: f32 = 1.5;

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
#[cfg(test)]
pub(crate) static ORACLED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const REACHED: Mark = 0x80;
const CLEAR: Mark = 0x7f;

/// Those of the bricks that have any, by their place in the box of them: a
/// voxel of paint looks its own up, and a map of bricks was dearer than the rest
/// of what it is asked.
#[derive(Debug, Default)]
struct Marks {
    over: Grid,
    bricks: Vec<Option<Box<[Mark; BRICK_VOXELS]>>>,
}

impl FromIterator<(BrickCoord, Box<[Mark; BRICK_VOXELS]>)> for Marks {
    fn from_iter<I: IntoIterator<Item = (BrickCoord, Box<[Mark; BRICK_VOXELS]>)>>(all: I) -> Self {
        let all: Vec<_> = all.into_iter().collect();
        let Some((first, _)) = all.first() else {
            return Self::default();
        };
        let box_of = |(lo, hi): (IVec3, IVec3), (coord, _): &(BrickCoord, _)| {
            (lo.min(coord.0), hi.max(coord.0))
        };
        let (lo, hi) = all.iter().fold((first.0, first.0), box_of);
        let over = Grid::over(lo, hi);
        let mut bricks: Vec<_> = (0..over.len()).map(|_| None).collect();
        for (coord, marks) in all {
            bricks[over.place(coord).expect("one of the box")] = Some(marks);
        }
        Self { over, bricks }
    }
}

/// The bricks of a box, each by its place in it.
#[derive(Debug, Default, Clone, Copy)]
struct Grid {
    first: IVec3,
    count: IVec3,
}

impl Grid {
    /// From the brick at `lo` to the one at `hi`.
    fn over(lo: IVec3, hi: IVec3) -> Self {
        Self { first: lo, count: hi - lo + IVec3::ONE }
    }

    fn len(self) -> usize {
        self.count.element_product() as usize
    }

    /// Each brick, in the order of their places.
    fn coords(self) -> impl Iterator<Item = BrickCoord> {
        bricks_between(self.first, self.first + self.count - IVec3::ONE)
    }

    #[inline]
    fn place(self, coord: BrickCoord) -> Option<usize> {
        let (at, count) = (coord.0 - self.first, self.count);
        (at.cmpge(IVec3::ZERO).all() && at.cmplt(count).all())
            .then(|| (at.x + (at.y + at.z * count.y) * count.x) as usize)
    }
}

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
    kept: Kept,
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
        self.kept.start();
    }
}

/// Where a brush gets to: a rule of where a point is.
pub(crate) trait Within: Sync {
    /// Whether the brush gets to a point, were it to go so many `times` as far up
    /// and down as it does.
    fn within(&self, at: Vec3, times: f32) -> bool;

    /// The same of every point no further than `round` from `at`, where that can
    /// be said of them all at once: only for speed.
    fn within_all(&self, _at: Vec3, _round: f32, _times: f32) -> Option<bool> {
        None
    }
}

/// A rule by itself, as a test has it.
impl<F: Fn(Vec3, f32) -> bool + Sync> Within for F {
    fn within(&self, at: Vec3, times: f32) -> bool {
        self(at, times)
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
    /// Where the brush gets to, in the asked places.
    pub(crate) within: W,
}

impl<W: Within> Under<'_, W> {
    /// What is behind the side the stamp is on, or `None` where the way each
    /// surface under it faces says all there is.
    pub(crate) fn behind(&self, sides: &[Side], twins: &mut Twins) -> Option<Behind> {
        let field = Field::over(self.volume, self.flip, self.lo, self.hi);
        let Twins { alike, known, kept } = twins;
        for one in known.iter().filter(|one| one.from == self.from && one.sides == sides) {
            let Some(of) = VoxelFlip::between(one.flip, self.flip) else {
                continue;
            };
            if alike.round(self.volume, of, &[field.read_from()], 1.0) == [true] {
                let marks = Arc::clone(one.marks.as_ref()?);
                return Some(Behind { marks, of: Some(of) });
            }
        }
        let marks =
            self.anything_to_ask(sides).then(|| Arc::new(self.all_marks(&field, sides, kept)));
        let (flip, from) = (self.flip, self.from);
        known.push(Known { flip, from, sides: sides.to_vec(), marks: marks.clone() });
        let new = marks.map(|marks| Behind { marks, of: None });
        #[cfg(test)]
        if std::env::var_os("ORACLE").is_some() {
            use super::behind_old as old;
            let within = |at: Vec3, times: f32| self.within.within(at, times);
            let was = old::Under {
                volume: self.volume,
                flip: self.flip,
                bricks: self.bricks,
                from: self.from,
                lo: self.lo,
                hi: self.hi,
                within,
            }
            .behind(sides, &mut old::Twins::default());
            for (coord, lo, hi) in self.bricks {
                for z in lo.z..=hi.z {
                    for y in lo.y..=hi.y {
                        for x in lo.x..=hi.x {
                            let _ = coord;
                            if !old::same(&new, &was, IVec3::new(x, y, z)) {
                                let voxel = IVec3::new(x, y, z);
                                let at = self.asked(voxel).as_vec3() * self.volume.voxel_size();
                                let own = self.volume.brick(*coord).unwrap();
                                let index = {
                                    let l = voxel - coord.origin();
                                    brick_index(l.x as usize, l.y as usize, l.z as usize)
                                };
                                let slope =
                                    self.asked_slope(self.volume.slope_in(own, voxel, index));
                                {
                                    let field =
                                        Field::over(self.volume, self.flip, self.lo, self.hi);
                                    let foot = crate::surface::foot_of(
                                        voxel,
                                        own_value(own, index),
                                        slope,
                                    )
                                    .unwrap();
                                    let which = field.which(foot.at, foot.normal);
                                    eprintln!(
                                        "field {}..{} foot {foot:?} which {which:?}",
                                        field.lo, field.hi
                                    );
                                    let of = match which {
                                        kept::Which::Cell(c) => field.foot_in(c),
                                        _ => None,
                                    };
                                    for f in [Some(foot), of].into_iter().flatten() {
                                        eprintln!("  line from {f:?}: {:?}", field.line_in(f));
                                    }
                                    let fresh = Some(Behind {
                                        marks: Arc::new(self.all_marks(
                                            &field,
                                            sides,
                                            &mut Kept::default(),
                                        )),
                                        of: None,
                                    });
                                    eprintln!("fresh {:?}", fresh.map(|n| n.mark(voxel)));
                                }
                                panic!(
                                    "ORACLE {voxel} of {coord:?} {lo}..{hi} box {}..{} flip {} new {:?} was {:?} within {} {} slope {slope} len {} value {} takes {:?} opposed {} sides {sides:?}",
                                    self.lo,
                                    self.hi,
                                    self.flip.is_some(),
                                    new.as_ref().map(|n| n.mark(voxel)),
                                    was.as_ref().map(|n| n.mark(voxel)),
                                    self.within.within(at, 1.0),
                                    self.within.within(at, BEYOND),
                                    slope.length(),
                                    own_value(own, index),
                                    sides.iter().map(|s| s.takes(slope)).collect::<Vec<_>>(),
                                    opposed(sides, slope, slope.length())
                                );
                            }
                        }
                    }
                }
            }
            ORACLED.fetch_add(usize::from(new.is_some()), Relaxed);
        }
        new
    }

    fn all_marks(&self, field: &Field<'_>, sides: &[Side], kept: &mut Kept) -> Marks {
        let t0 = web_time::Instant::now();
        let reached = self.reached(field, kept);
        let t1 = t0.elapsed();
        let coords = || self.bricks.iter().map(|(coord, ..)| *coord);
        let mut backs = kept.take(self.volume, self.flip, coords());
        let marked = |(at, backs): (&(BrickCoord, IVec3, IVec3), &mut Backs)| {
            Some((at.0, self.marks(field, &reached, sides, *at, backs)?))
        };
        let marks = if self.bricks.len() < ACROSS_FROM {
            self.bricks.iter().zip(&mut backs).filter_map(marked).collect()
        } else {
            let each = self.bricks.par_iter().zip(&mut backs).filter_map(marked);
            each.collect::<Vec<_>>().into_iter().collect()
        };
        let t2 = t0.elapsed();
        kept.put(self.flip, coords().zip(backs));
        if std::env::var_os("T839").is_some() {
            eprintln!("  reached {t1:?}, marks {:?}, put {:?}", t2 - t1, t0.elapsed() - t2);
        }
        marks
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
                        (opposed(sides, slope, slope.length()) >= 1.0).then_some(&about)
                    };
                    // Of its kind one is enough.
                    if seen.is_some_and(|seen| seen.load(Relaxed))
                        || !self.within.within(self.asked(voxel).as_vec3() * voxel_size, 1.0)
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
    fn reached(&self, field: &Field<'_>, kept: &mut Kept) -> Cells {
        let voxel_size = self.volume.voxel_size();
        let seeds = self.from.into_iter().flat_map(|from| field.nearest_cells(from / voxel_size));
        Cells::got_to(
            self.volume,
            self.flip,
            field.read_from(),
            seeds,
            &self.within,
            kept.shape(self.volume),
        )
    }

    /// The marks of one brick, or `None` where the way each of its surfaces
    /// faces says all there is.
    fn marks(
        &self,
        field: &Field<'_>,
        reached: &Cells,
        sides: &[Side],
        (coord, lo, hi): (BrickCoord, IVec3, IVec3),
        backs: &mut Backs,
    ) -> Option<Box<[Mark; BRICK_VOXELS]>> {
        let own = self.volume.brick(coord).filter(|field| can_hold_paint(field))?;
        let voxel_size = self.volume.voxel_size();
        let mut marks: Option<Box<[Mark; BRICK_VOXELS]>> = None;
        backs.begin();
        // Whether the stamp gets to all the surface there is about these voxels:
        // then one that faces it needs no more asked.
        let (one, other) = (self.asked(lo), self.asked(hi));
        let round = IVec3::splat(READ);
        let all_there = field.holds(one.min(other) - round, one.max(other) + round)
            && reached.all_round(lo, hi, READ);
        let slope_of = |voxel, index| self.asked_slope(self.volume.slope_in(own, voxel, index));
        let lean = backs.lean(|| Lean::of(own, coord, slope_of));
        // What is asked of a block at once: whether it is passed over, and whether
        // the brush gets to all of it.
        let block = |first: IVec3, lean: &Leans| {
            if all_there && sides.iter().all(|side| side.takes_all(lean.lo, lean.hi)) {
                return None;
            }
            let last = first + IVec3::splat(BLOCK as i32 - 1);
            let middle = (self.asked(first) + self.asked(last)).as_vec3() * 0.5;
            let round = (BLOCK - 1) as f32 * 0.5 * 3.0_f32.sqrt();
            match self.within.within_all(middle * voxel_size, round * voxel_size, 1.0) {
                Some(false) => None,
                all => Some(all.is_some()),
            }
        };
        lean.each((lo, hi), coord, block, |voxel, index, all_within| {
            let slope = slope_of(voxel, index);
            let faces = sides.iter().all(|side| side.takes_all_of(slope));
            if faces && all_there || backs.silent(index) {
                return;
            }
            let value = own_value(own, index);
            // It faces no way: a voxel of a thin wall that both its sides are
            // drawn from.
            let length = slope.length();
            if length < super::facing::A_SLOPE {
                backs.silence(index);
                return;
            }
            // Turned right about: none of it, whatever is across from it.
            let opposed = opposed(sides, slope, length);
            if opposed >= 1.0 {
                return;
            }
            let voxel = self.asked(voxel);
            if !all_within && !self.within.within(voxel.as_vec3() * voxel_size, 1.0) {
                return;
            }
            let Some((by, there)) = backs.by(field, reached, index, &Asked { voxel, value, slope })
            else {
                return;
            };
            if there && faces {
                return;
            }
            // Nothing of it to take away.
            if !there && sides.iter().all(|side| side.takes(slope) <= 0.0) {
                return;
            }
            let behind = backs.behind(field, reached, &by);
            // One toward the stamp is not opposed at all.
            let clear = (1.0 - behind) * (1.0 - opposed);
            let clear = (clear * f32::from(CLEAR)).round() as Mark;
            let mark = if there { clear | REACHED } else { clear };
            if mark != CLEAR {
                marks.get_or_insert_with(|| Box::new([CLEAR; BRICK_VOXELS]))[index] = mark;
            }
        });
        marks
    }
}

impl Behind {
    #[inline]
    pub(crate) fn mark(&self, voxel: IVec3) -> Mark {
        let voxel = self.of.map_or(voxel, |of| of.source(voxel));
        let coord = BrickCoord::containing(voxel);
        let place = self.marks.over.place(coord);
        place.and_then(|place| self.marks.bricks[place].as_ref()).map_or(CLEAR, |marks| {
            let local = voxel - coord.origin();
            marks[brick_index(local.x as usize, local.y as usize, local.z as usize)]
        })
    }

    /// How much of what the stamp lays the voxel takes, 0..=1, of which the
    /// way it faces says `faces`.
    #[inline]
    pub(crate) fn share(&self, voxel: IVec3, faces: f32) -> f32 {
        Self::share_by(self.mark(voxel), faces)
    }

    #[inline]
    fn share_by(mark: Mark, faces: f32) -> f32 {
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

/// How much of what a stamp on each of `sides` lays the voxel takes, by the
/// `slope` of the field there and what is `behind` the stamp's side, where that
/// was asked: the one rule of which side of the model a stamp is on.
#[inline]
pub(crate) fn takes<const SIDES: usize>(
    behind: Option<&Behind>,
    sides: [&Side; SIDES],
    voxel: IVec3,
    slope: Vec3,
) -> [f32; SIDES] {
    let mark = behind.map_or(CLEAR, |behind| behind.mark(voxel));
    sides.map(|side| Behind::share_by(mark, side.takes(slope)))
}

/// How much a surface of this `slope`, so long, is turned right about from every
/// one of `sides`.
#[inline]
fn opposed(sides: &[Side], slope: Vec3, length: f32) -> f32 {
    let mut least = 1.0_f32;
    for side in sides {
        least = least.min(side.opposed(slope, length));
        if least <= 0.0 {
            break;
        }
    }
    least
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

/// How long a side of a block of voxels is.
const BLOCK: usize = 4;
const BLOCKS: usize = BRICK_DIM / BLOCK;

/// The voxels of a brick that can hold paint, and the ways each block of them
/// leans: enough to pass over a block that faces the stamp.
#[derive(Debug)]
struct Lean {
    /// [`PaintField::paintable`], a row at a time.
    band: Bits,
    blocks: Box<[Leans; BLOCKS * BLOCKS * BLOCKS]>,
}

/// The box round the slopes of a block's voxels, and nought of one with none.
#[derive(Debug, Clone, Copy, Default)]
struct Leans {
    lo: Vec3,
    hi: Vec3,
}

impl Lean {
    fn of(field: &Brick, coord: BrickCoord, slope: impl Fn(IVec3, usize) -> Vec3) -> Self {
        let mut band = NO_BITS;
        for (row, bits) in band.iter_mut().enumerate() {
            *bits = match field {
                Brick::Uniform(value) if PaintField::paintable(*value) => u32::MAX,
                Brick::Uniform(_) => 0,
                Brick::Dense(values) => {
                    let row = values[row * BRICK_DIM..].first_chunk();
                    line_in_band(row.expect("a row of the brick"))
                }
            };
        }
        let mut blocks = Box::new([None; BLOCKS * BLOCKS * BLOCKS]);
        let origin = coord.origin();
        for index in voxels(&band) {
            let place = [index, index / BRICK_DIM, index / (BRICK_DIM * BRICK_DIM)]
                .map(|at| at % BRICK_DIM);
            let slope = slope(origin + IVec3::from_array(place.map(|at| at as i32)), index);
            let [x, y, z] = place.map(|at| at / BLOCK);
            let leans = &mut blocks[x + (y + z * BLOCKS) * BLOCKS];
            let Leans { lo, hi } = leans.unwrap_or(Leans { lo: slope, hi: slope });
            *leans = Some(Leans { lo: lo.min(slope), hi: hi.max(slope) });
        }
        Self { band, blocks: Box::new(blocks.map(Option::unwrap_or_default)) }
    }

    /// Each voxel in the box that can hold paint, of the blocks of which `block`,
    /// given the first voxel of one, says something, and what that is.
    #[inline]
    fn each(
        &self,
        (lo, hi): (IVec3, IVec3),
        coord: BrickCoord,
        block: impl Fn(IVec3, &Leans) -> Option<bool>,
        mut each: impl FnMut(IVec3, usize, bool),
    ) {
        const SIDE: i32 = BLOCK as i32;
        let origin = coord.origin();
        let (lo, hi) = (lo - origin, hi - origin);
        let wide = u32::MAX << lo.x & u32::MAX >> (BRICK_DIM as i32 - 1 - hi.x);
        for z in lo.z / SIDE..=hi.z / SIDE {
            for y in lo.y / SIDE..=hi.y / SIDE {
                let rows = (lo.z.max(z * SIDE)..=hi.z.min(z * SIDE + SIDE - 1)).flat_map(|z| {
                    (lo.y.max(y * SIDE)..=hi.y.min(y * SIDE + SIDE - 1)).map(move |y| (y, z))
                });
                let row_of = |(y, z): (i32, i32)| y as usize + z as usize * BRICK_DIM;
                let held = rows.clone().fold(0, |held, at| held | self.band[row_of(at)]) & wide;
                // The voxels along x of the blocks that are asked, and of those
                // the brush gets to all of.
                let (mut asked, mut all) = (0_u32, 0_u32);
                for x in 0..BLOCKS {
                    let along = 0xf << (x * BLOCK);
                    if held & along == 0 {
                        continue;
                    }
                    let first = IVec3::new(x as i32, y, z);
                    let leans = &self.blocks[x + (y as usize + z as usize * BLOCKS) * BLOCKS];
                    if let Some(whole) = block(origin + first * SIDE, leans) {
                        asked |= along;
                        all |= if whole { along } else { 0 };
                    }
                }
                if asked == 0 {
                    continue;
                }
                for at in rows {
                    let row = row_of(at);
                    let mut left = self.band[row] & wide & asked;
                    while left != 0 {
                        let x = left.trailing_zeros();
                        left &= left - 1;
                        let voxel = origin + IVec3::new(x as i32, at.0, at.1);
                        each(voxel, row * BRICK_DIM + x as usize, all >> x & 1 != 0);
                    }
                }
            }
        }
    }
}

#[inline]
fn own_value(field: &Brick, index: usize) -> f32 {
    match field {
        Brick::Uniform(value) => *value,
        Brick::Dense(values) => values[index],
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

/// Where the surface is in a cell with the field at its `eight` corners: the
/// middle of where it crosses the cell's edges, as the mesher has it.
fn middle_of(cell: IVec3, eight: &[f32; 8]) -> Vec3 {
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

/// The field round a stamp, in the asked places: its bricks looked up once.
struct Field<'a> {
    flip: Option<VoxelFlip>,
    /// The box of voxels it is read in, in the asked places.
    lo: IVec3,
    hi: IVec3,
    over: Grid,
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
        let over = Grid::over(
            BrickCoord::containing(one.min(other)).0,
            BrickCoord::containing(one.max(other)).0,
        );
        let bricks = over.coords().map(|coord| volume.brick(coord)).collect();
        let steps = IVec3::AXES.map(|axis| {
            let turned = flip.map_or(axis, |flip| flip.image(axis) - flip.image(IVec3::ZERO));
            turned.dot(IVec3::new(1, BRICK_DIM as i32, (BRICK_DIM * BRICK_DIM) as i32)) as isize
        });
        Self { flip, lo, hi, over, bricks, steps }
    }

    /// Whether all of a box is in the one it is read in.
    #[inline]
    fn holds(&self, lo: IVec3, hi: IVec3) -> bool {
        lo.cmpge(self.lo).all() && hi.cmple(self.hi).all()
    }

    /// Whether a point is read from the field and nothing past the box.
    #[inline]
    fn reads(&self, at: Vec3) -> bool {
        let base = at.floor().as_ivec3();
        self.holds(base, base + IVec3::ONE)
    }

    /// Whether a point is in the stamp's own box, [`ROUND`] in from the one it
    /// is read in.
    #[inline]
    fn under(&self, at: Vec3) -> bool {
        let (lo, hi) = ((self.lo + IVec3::splat(ROUND)), (self.hi - IVec3::splat(ROUND)));
        at.cmpge(lo.as_vec3()).all() && at.cmple(hi.as_vec3()).all()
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
        self.bricks[self.over.place(coord).expect("a brick of the box")]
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
        middle_of(cell, &self.eight(cell))
    }

    /// Each cell the surface is drawn through of the 27 round a point, and where
    /// it is in it, in order: out of the 64 voxels at their corners, read once.
    fn round(&self, point: Vec3, mut each: impl FnMut(IVec3, Vec3)) {
        let first = point.floor().as_ivec3() - IVec3::ONE;
        let held = self.block(first);
        let solid =
            (0..64).fold(0_u64, |bits, at| bits | u64::from(surface::inside(held[at])) << at);
        for at in 0..27 {
            let step = IVec3::new(at % 3, at / 3 % 3, at / 9);
            let low = (step.x + step.y * 4 + step.z * 16) as usize;
            // The eight corners, of which some are in and some are not.
            const EIGHT: u64 = 0x33_0033;
            if matches!(solid >> low & EIGHT, 0 | EIGHT) {
                continue;
            }
            let eight = [0, 1, 4, 5, 16, 17, 20, 21].map(|corner| held[low + corner]);
            let cell = first + step;
            each(cell, middle_of(cell, &eight));
        }
    }

    /// The field at the 64 voxels from `first`, four along each axis.
    fn block(&self, first: IVec3) -> [f32; 64] {
        let last = first + IVec3::splat(3);
        if self.holds(first, last) {
            let image = |at: IVec3| self.flip.map_or(at, |flip| flip.image(at));
            let (one, other) = (image(first), image(last));
            let coord = BrickCoord::containing(one);
            if coord == BrickCoord::containing(other) {
                return match self.brick(coord) {
                    None => [OUTSIDE; 64],
                    Some(Brick::Uniform(value)) => [*value; 64],
                    Some(Brick::Dense(values)) => {
                        let at = one - coord.origin();
                        let start = brick_index(at.x as usize, at.y as usize, at.z as usize);
                        let [x, y, z] = self.steps;
                        std::array::from_fn(|at| {
                            let at = at as isize;
                            let step = (at & 3) * x + (at >> 2 & 3) * y + (at >> 4) * z;
                            values[start.wrapping_add_signed(step)]
                        })
                    }
                };
            }
        }
        std::array::from_fn(|at| {
            let at = at as i32;
            self.at(first + IVec3::new(at & 3, at >> 2 & 3, at >> 4))
        })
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
}

#[cfg(test)]
#[path = "behind_tests.rs"]
mod tests;
