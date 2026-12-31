// SPDX-License-Identifier: AGPL-3.0-only

//! What the shape alone says of the voxels a stamp asks about, kept from one
//! stamp to the next (issue 839): which cell of the drawn surface a voxel is
//! of, and where the line in from it, square to it, comes out again.
//!
//! Neither changes while the shape does not, which paint, Smooth and the mask
//! leave it. What does change is which cells the stamp reaches
//! (`reached.rs`), and that is a bit to look up. So a stamp a little on from
//! the last walks only the lines that have come under it.
//!
//! **Kept is what it would be worked out as.** A stamp reads the field in a box
//! about it, and past that reads outside. So an answer is kept only where all
//! it was read from is in the box, and is had again only by a stamp whose own
//! box holds the same ([`Line::stands`]). Where a point is as near two cells,
//! which has it turns on what is reached: both are kept ([`Which::Tied`]).
//!
//! Held of the bricks under the last stamp and no more ([`Kept::start`]).

use glam::{IVec3, Vec3};
use rustc_hash::FxHashMap;

use super::reached::{Cells, Shape};
use super::{Field, Lean, back_to_back};
use crate::brick::{BRICK_VOXELS, Brick, BrickCoord, INSIDE, OUTSIDE};
use crate::paint::mirror::VoxelFlip;
use crate::surface::{self, Foot};
use crate::volume::Volume;

/// How far a surface falls away from its own plane, as a share of the way
/// gone along it, by which it is one that bends: a ball falls away by two
/// fifths of its radius in a radius (arithmetic).
const BENDS: f32 = 0.15;

/// What of that is the rounding a sharp crest has on the lattice, in voxels.
const CREST: f32 = 0.5;

/// The cosine of the angle between the way a voxel faces and the way the
/// surface of its cell does, above which the cell answers for it: 18 degrees.
const ALIKE: f32 = 0.95;

/// How far from a voxel what says its cell and the way out of that is read, in
/// voxels: its foot is no further off than the band is deep, the cell a
/// quarter and one more, and a cell's corners one again.
pub(super) const READ: i32 = 6;

/// How much further than another, in voxels, a cell may be from a point and be
/// as near.
const AS_NEAR: f32 = 1e-3;

/// By the copy a twin asks through, and by the bricks as the room has them.
type Sides = Vec<(Option<VoxelFlip>, FxHashMap<BrickCoord, Backs>)>;

/// What is kept, of the shape it was worked out of.
#[derive(Debug, Default)]
pub(super) struct Kept {
    generation: u64,
    sides: Sides,
    shape: Shape,
}

impl Kept {
    /// Before a stamp and its twins: what the last did not ask is let go.
    pub(super) fn start(&mut self) {
        for (_, bricks) in &mut self.sides {
            bricks.retain(|_, backs| std::mem::take(&mut backs.asked));
        }
        self.sides.retain(|(_, bricks)| !bricks.is_empty());
        self.shape.start();
    }

    /// How many bricks something is held of.
    #[cfg(any(test, feature = "test-support"))]
    pub(super) fn held(&self) -> usize {
        self.sides.iter().map(|(_, bricks)| bricks.len()).sum::<usize>() + self.shape.held()
    }

    /// What is held is of the shape of `volume` as it is.
    fn of(&mut self, volume: &Volume) {
        if self.generation != volume.field_generation() {
            *self = Self { generation: volume.field_generation(), ..Self::default() };
        }
    }

    /// What it says of the cells of the drawn surface.
    pub(super) fn shape(&mut self, volume: &Volume) -> &mut Shape {
        self.of(volume);
        &mut self.shape
    }

    /// What is held for the bricks at `coords`, for [`Kept::put`] to have back.
    pub(super) fn take(
        &mut self,
        volume: &Volume,
        flip: Option<VoxelFlip>,
        coords: impl Iterator<Item = BrickCoord>,
    ) -> Vec<Backs> {
        self.of(volume);
        let mut held = self.sides.iter_mut().find(|(of, _)| *of == flip);
        coords
            .map(|coord| {
                held.as_mut().and_then(|(_, bricks)| bricks.remove(&coord)).unwrap_or_default()
            })
            .collect()
    }

    pub(super) fn put(
        &mut self,
        flip: Option<VoxelFlip>,
        backs: impl Iterator<Item = (BrickCoord, Backs)>,
    ) {
        let place = self.sides.iter().position(|(of, _)| *of == flip).unwrap_or_else(|| {
            self.sides.push((flip, FxHashMap::default()));
            self.sides.len() - 1
        });
        let asked = backs.filter(|(_, backs)| backs.lean.is_some());
        self.sides[place]
            .1
            .extend(asked.map(|(coord, backs)| (coord, Backs { asked: true, ..backs })));
    }
}

/// What is kept of one brick.
#[derive(Debug, Default)]
pub(super) struct Backs {
    /// Whether the last stamp had a use for it.
    asked: bool,
    /// Which stamp this is, of those that have asked.
    stamp: u32,
    lean: Option<Lean>,
    /// Of each voxel, one of the numbers below, or two more than the place of
    /// what it is asked by in `held`.
    places: Option<Box<[u32; BRICK_VOXELS]>>,
    /// Where in `held` each cell is.
    cells: FxHashMap<IVec3, u32>,
    held: Vec<Held>,
    /// Of a voxel as near to several cells, each and what it is asked by there.
    ties: Vec<Vec<(Near, u32)>>,
}

/// Not asked yet, or not to be kept.
const UNASKED: u32 = 0;
/// It has no say: it faces no way, or is of no cell.
const SILENT: u32 = 1;
const FIRST: u32 = 2;
/// As near to several cells: the rest is its place in `ties`.
const TIED: u32 = 1 << 31;

/// What one or more voxels are asked by: a cell, or, at an edge of the form,
/// where one cell stands for voxels that face two ways, the way one of them
/// faces itself.
#[derive(Debug)]
struct Held {
    cell: IVec3,
    /// Where the line in begins: `None` where the cell faces no way.
    foot: Option<Foot>,
    line: Option<Line>,
    /// What it said to a stamp, and which: the voxels it stands for all ask.
    said: (u32, f32),
    /// Of a voxel by itself, its cell's: that is asked first, and has the say
    /// where all of it is behind.
    of: Option<u32>,
}

/// A line in from a foot, by how far along it one is, in voxels.
#[derive(Debug)]
pub(super) enum Line {
    /// Still inside at the edge of the stamp's box, so far along. A form that
    /// goes on past the stamp has nothing across it.
    Past(f32),
    Out(Out),
}

/// Where a line comes out.
#[derive(Debug)]
pub(super) struct Out {
    gone: f32,
    /// The surface there is of the one cell or the other, as the end is up to a
    /// step past it.
    ends: [Which; 2],
    /// How much it is back to back with the foot, and the point of the field
    /// that was read for how the form bends. Not worked out until it is reached,
    /// nor kept where that point is past the stamp's box.
    share: Option<(f32, Vec3)>,
}

/// The cell of the drawn surface a point beside it is of.
#[derive(Debug, Clone)]
pub(super) enum Which {
    None,
    Cell(IVec3),
    /// Of several as near, in the order they were come to, the one that is
    /// reached has it.
    Tied(Box<[Near]>),
}

/// A cell and how far it is from a point, in voxels.
#[derive(Debug, Clone, Copy)]
pub(super) struct Near {
    cell: IVec3,
    gap: f32,
}

/// Which of several `cells` has a point, by its place among them, and whether it
/// is one of `reached`: the nearest, and of those as near one that is reached
/// before one that is not.
fn nearest(cells: impl Iterator<Item = Near>, reached: &Cells) -> Option<(usize, bool)> {
    let mut nearest = (f32::INFINITY, None);
    for (at, Near { cell, gap }) in cells.enumerate() {
        let there = reached.has(cell);
        if gap < nearest.0 - AS_NEAR || (gap < nearest.0 + AS_NEAR && there) {
            nearest = (gap, Some((at, there)));
        }
    }
    nearest.1
}

impl Which {
    /// The cell, and whether it is one of `reached`.
    #[inline]
    pub(super) fn of(&self, reached: &Cells) -> Option<(IVec3, bool)> {
        match self {
            Which::None => None,
            Which::Cell(cell) => Some((*cell, reached.has(*cell))),
            Which::Tied(cells) => {
                nearest(cells.iter().copied(), reached).map(|(at, there)| (cells[at].cell, there))
            }
        }
    }
}

/// A voxel that is asked about, and what is known of it.
pub(super) struct Asked {
    pub(super) voxel: IVec3,
    pub(super) value: f32,
    pub(super) slope: Vec3,
}

/// What a voxel is asked by: something held, or a cell and the voxel's own foot.
pub(super) enum By {
    Held(u32),
    Itself(IVec3, Foot),
}

impl Backs {
    /// Before one stamp asks: which way its voxels lean, as far as that is
    /// known, for [`Backs::end`] to have back.
    pub(super) fn begin(&mut self, field: &Brick) -> Lean {
        self.stamp += 1;
        self.lean.take().unwrap_or_else(|| Lean::of(field))
    }

    pub(super) fn end(&mut self, lean: Lean) {
        self.lean = Some(lean);
    }

    pub(super) fn places(&mut self) -> &mut [u32; BRICK_VOXELS] {
        self.places.get_or_insert_with(|| {
            vec![UNASKED; BRICK_VOXELS].into_boxed_slice().try_into().expect("a brick of them")
        })
    }

    /// Whether the voxel at `index` was found to have no say.
    #[inline]
    pub(super) fn silent(&mut self, index: usize) -> bool {
        self.places()[index] == SILENT
    }

    /// The voxel at `index` has no say, whatever the stamp.
    pub(super) fn silence(&mut self, index: usize) {
        self.places()[index] = SILENT;
    }

    /// What a voxel is asked by, and whether the stamp reaches it: `None` where
    /// it has no say.
    #[inline]
    pub(super) fn by(
        &mut self,
        field: &Field<'_>,
        reached: &Cells,
        index: usize,
        asked: &Asked,
    ) -> Option<(By, bool)> {
        if self.places()[index] == UNASKED
            && let Some(by) = self.find(field, reached, index, asked)
        {
            return Some(by);
        }
        let place = self.places()[index];
        if place & TIED != 0 {
            let tie = &self.ties[(place ^ TIED) as usize];
            let (at, there) = nearest(tie.iter().map(|(near, _)| *near), reached)?;
            return Some((By::Held(tie[at].1), there));
        }
        let held = place.checked_sub(FIRST)?;
        Some((By::Held(held), reached.has(self.held[held as usize].cell)))
    }

    /// Finds a voxel's place, or what it is asked by where that is not to be
    /// kept.
    fn find(
        &mut self,
        field: &Field<'_>,
        reached: &Cells,
        index: usize,
        asked: &Asked,
    ) -> Option<(By, bool)> {
        let kept = field.holds(asked.voxel - IVec3::splat(READ), asked.voxel + IVec3::splat(READ));
        let foot = surface::foot_of(asked.voxel, asked.value, asked.slope);
        let found = foot.map(|foot| (foot, field.which(foot.at, foot.normal)));
        if !kept {
            let (foot, which) = found?;
            let (cell, there) = which.of(reached)?;
            return Some((By::Itself(cell, foot), there));
        }
        let place = match found {
            None | Some((_, Which::None)) => SILENT,
            Some((foot, Which::Cell(cell))) => FIRST + self.place_of(field, cell, foot),
            Some((foot, Which::Tied(cells))) => {
                let tie = cells.iter().map(|near| (*near, self.place_of(field, near.cell, foot)));
                let tie = tie.collect();
                self.ties.push(tie);
                TIED | (self.ties.len() as u32 - 1)
            }
        };
        self.places()[index] = place;
        None
    }

    fn place_of(&mut self, field: &Field<'_>, cell: IVec3, foot: Foot) -> u32 {
        let held = &mut self.held;
        let mut push = |one: Held| {
            held.push(one);
            held.len() as u32 - 1
        };
        let of = *self.cells.entry(cell).or_insert_with(|| {
            push(Held { cell, foot: field.foot_in(cell), line: None, said: (0, 0.0), of: None })
        });
        let alike = |own: Foot| own.normal.dot(foot.normal) > ALIKE;
        if self.held[of as usize].foot.is_some_and(alike) {
            return of;
        }
        self.held.push(Held { cell, foot: Some(foot), line: None, said: (0, 0.0), of: Some(of) });
        self.held.len() as u32 - 1
    }

    /// The same of the line in from one foot held.
    fn line_of(&mut self, field: &Field<'_>, reached: &Cells, place: u32) -> f32 {
        let Held { foot, line, .. } = &mut self.held[place as usize];
        foot.map_or(0.0, |foot| Line::behind(line, field, reached, foot))
    }

    /// How much of what is asked `by` is behind what the stamp reaches.
    #[inline]
    pub(super) fn behind(&mut self, field: &Field<'_>, reached: &Cells, by: &By) -> f32 {
        match by {
            By::Held(place) => {
                let place = *place as usize;
                let (stamp, said) = self.held[place].said;
                if stamp == self.stamp {
                    return said;
                }
                let first = self.held[place].of.map_or(0.0, |of| self.line_of(field, reached, of));
                let said =
                    if first >= 1.0 { first } else { self.line_of(field, reached, place as u32) };
                self.held[place].said = (self.stamp, said);
                said
            }
            By::Itself(cell, foot) => {
                if let Some(of) = field.foot_in(*cell) {
                    let behind = Line::behind(&mut None, field, reached, of);
                    if behind >= 1.0 || of.normal.dot(foot.normal) > ALIKE {
                        return behind;
                    }
                }
                Line::behind(&mut None, field, reached, *foot)
            }
        }
    }
}

impl Line {
    /// How much what is across the form from `foot` is back to back with it, if
    /// the stamp reaches it: by the `line` in from it, which is walked where it
    /// was not or was for a stamp whose box says otherwise.
    #[inline]
    fn behind(line: &mut Option<Line>, field: &Field<'_>, reached: &Cells, foot: Foot) -> f32 {
        let line = match line {
            Some(held) if held.stands(field, foot) => held,
            _ => line.insert(field.line_in(foot)),
        };
        let Line::Out(Out { gone, ends, share }) = line else {
            return 0.0;
        };
        if !ends.iter().any(|which| which.of(reached).is_some_and(|(_, there)| there)) {
            return 0.0;
        }
        if let Some((share, _)) = share {
            return *share;
        }
        // Read past the box it is an answer for this stamp alone: the next may
        // read further.
        let found = field.back_to_back(foot, *gone);
        if field.reads(found.1) {
            *share = Some(found);
        }
        found.0
    }

    /// Whether a stamp that reads `field` would find the same.
    #[inline]
    fn stands(&self, field: &Field<'_>, foot: Foot) -> bool {
        let along = |gone: f32| field.under(foot.at - foot.normal * gone);
        match self {
            Line::Past(gone) => !along(*gone),
            // What is between two points of a box is in it.
            Line::Out(Out { gone, share, .. }) => {
                along(BEGIN) && along(*gone) && share.is_none_or(|(_, read)| field.reads(read))
            }
        }
    }
}

/// How far in a line begins: out of the voxel its foot is in.
const BEGIN: f32 = 0.75;

/// How far back out from where a line ends the surface is looked for.
const ENDS: [f32; 2] = [0.0, 0.5];

impl Field<'_> {
    /// The line in from `foot`, until it is out of the form or of the stamp's
    /// box.
    fn line_in(&self, foot: Foot) -> Line {
        // By what the field says is free of a surface, but never less than a
        // quarter.
        let mut gone = BEGIN;
        let out = loop {
            let at = foot.at - foot.normal * gone;
            if !self.under(at) {
                return Line::Past(gone);
            }
            let from = gone;
            let distance = self.between(at);
            if !surface::inside(distance) {
                break at;
            }
            gone += (-distance).max(0.25);
            // Through a brick that is all inside, by the steps it would take,
            // unread.
            if distance <= INSIDE {
                let end = from + self.solid_for(at, -foot.normal);
                while gone < end {
                    gone -= INSIDE;
                }
            }
        };
        let ends = ENDS.map(|on| self.which(out + foot.normal * on, foot.normal));
        Line::Out(Out { gone, ends, share: None })
    }

    /// How much what is across the form from `foot`, `gone` voxels in, is back
    /// to back with it, and the point read for how the form bends.
    fn back_to_back(&self, foot: Foot, gone: f32) -> (f32, Vec3) {
        let across = self.slope_between(foot.at - foot.normal * gone).normalize_or_zero();
        // Toward where the two would meet, along the surface: how far has it
        // fallen away half as far on as the form is thick?
        let toward = across + foot.normal;
        let toward = (toward - foot.normal * toward.dot(foot.normal)).normalize_or_zero();
        let along = gone * 0.5;
        let read = foot.at + toward * along;
        let fallen = self.between(read);
        // The field says no more than its band's depth.
        let bends = if fallen >= OUTSIDE * 0.97 {
            1.0
        } else {
            ((fallen - CREST) / (along * BENDS)).clamp(0.0, 1.0)
        };
        (back_to_back(-across.dot(foot.normal), bends), read)
    }

    /// The cell of the drawn surface a point beside it is of: the one the point
    /// is in, or a little in or out from it by the way out `normal` (a flat face
    /// on the lattice is between two cells and drawn through one), or where the
    /// surface is not drawn through those, the one beside it nearest to it.
    pub(super) fn which(&self, point: Vec3, normal: Vec3) -> Which {
        let mut last = None;
        for off in [0.0, -0.25, 0.25] {
            let cell = (point + normal * off).floor().as_ivec3();
            if last != Some(cell) && self.drawn(cell) {
                return Which::Cell(cell);
            }
            last = Some(cell);
        }
        let mut round = Vec::with_capacity(16);
        self.round(point, |cell, middle| round.push(Near { cell, gap: middle.distance(point) }));
        let nearest = round.iter().map(|near| near.gap).fold(f32::INFINITY, f32::min);
        // One further off than this is passed over whichever are reached
        // ([`nearest`]).
        round.retain(|near| near.gap <= nearest + 2.0 * AS_NEAR);
        match round[..] {
            [] => Which::None,
            [Near { cell, .. }] => Which::Cell(cell),
            _ => Which::Tied(round.into()),
        }
    }
}
