// SPDX-License-Identifier: AGPL-3.0-only

//! Filling: a paint poured onto an area, which runs until something stops
//! it.
//!
//! A base coat at the bench is area by area. This panel in blue, that strap
//! in brown. With a brush that is a lot of careful strokes up to a line, and
//! the line is nearly always one the model already has: the groove round
//! the panel, the edge of the strap. So the fill here is a flood from the
//! point under the cursor, and what stops it is the model's own shape.
//!
//! # What stops a fill
//!
//! * **Another paint.** A fill replaces the paint it started on and spreads
//!   only through that paint, as a bucket does in any painting program. On
//!   an unpainted model that is everything, and the next two are what bound
//!   it.
//! * **A crease**, when asked: a groove, a panel line, the foot of a rivet.
//!   The fill runs up to it from one side and does not cross.
//! * **An edge**, when asked: the rim of a plate, the corner of a block.
//! * **The mask**, always. A fill stops where the masked region begins,
//!   at half protection ([`crate::mask::masked`]), and a fill begun there
//!   lays nothing and says so ([`Ended::OnTheMask`]). Under the line it
//!   lays the share the mask leaves free ([`crate::mask::free`]), as every
//!   paint tool does, so it lays lighter as the mask rises toward the line
//!   (issue 431). A line and not full protection, because a mask drawn by
//!   hand is seldom full: the mask brush reaches 255 only where its falloff
//!   and the pressure are both all but whole, so a stroke dips between its
//!   stamps and a pen's stays under, and a ring drawn with it would not
//!   hold a flood that stopped only at 255.
//! * **A limit on how much**, so that a click on a model with no lines on it
//!   is an answer and not a wait.
//!
//! A fill that starts ON a crease or an edge it was asked to stop at does
//! the opposite: it runs along the line and stays inside it. That is panel
//! lining, a dark paint in every groove, in a click a groove.
//!
//! The crease and the edge are measured at the gain the viewport draws them
//! with, so switching "show creases" on is how to see where a fill will go
//! before pouring it.
//!
//! They are NOT the same number the viewport shades with, and the difference
//! was found by a fill going where it should not. The viewport's signal is
//! the sum of the surface's two curvatures, which is what a wash wants. But
//! where a groove runs off the edge of a part a concave line meets a convex
//! one, the sum passes through nothing, and a fill asked to stop at edges
//! walked through that point onto the next face.
//!
//! The two curvatures taken separately, from the field's second
//! derivatives, were tried next and are not here. They are right along a
//! line and weak exactly where three faces meet, which is where the hole
//! was: 0.25 of a full edge at the voxel that mattered, under any threshold
//! worth setting.
//!
//! What a fill reads is how far the surface's NORMAL turns between a voxel
//! and each of its six neighbours, along the step between them. Turning
//! apart is an edge and turning together is a crease, a voxel can be both,
//! and where three faces meet the normals of neighbouring voxels point three
//! ways, which is the strongest reading there is and not the weakest.
//!
//! # A panel is painted up to the middle of its lines
//!
//! A line has a width: two or three voxels. A fill that stopped at the
//! first voxel of it would leave every panel with a bare margin, and two
//! panels filled side by side with a bare stripe between them. So once the
//! flood has run, it goes on [`INTO_THE_LINE`] voxels further into the lines
//! that stopped it, and no further and nowhere else.
//!
//! # On the surface first, and then through the band
//!
//! Paint is in the whole narrow band and not only on the surface, so that it
//! is still there when the surface moves a voxel. A flood cannot run through
//! the whole band, though, and the first two versions of this did.
//!
//! The first judged each voxel where it stood, and ran under a groove
//! through the voxels a little inside the model. The second judged each
//! voxel by the point of the surface nearest it, which is how a drybrush
//! judges ([`super::catch`]) and is right for a drybrush. It still leaked,
//! at every sharp edge: inside a sharp convex edge NO voxel's nearest point
//! is the edge. The voxels on one side of the diagonal are nearest one face
//! and those on the other are nearest the other, and the flood stepped from
//! the first to the second without meeting the line at all. Measured, on
//! this module's fixture, as 3,538 voxels on a face it should not have
//! reached.
//!
//! So the flood runs in the SHELL: the voxels within [`SHELL`] of the
//! surface, one or two deep, where a line is a row of voxels it has to
//! cross. Then every other voxel of the band takes the answer of the shell
//! voxel it leads down to, by stepping to whichever neighbour is nearest the
//! surface until it is in the shell. What a fill paints is so a rule of the
//! field and not of the order the voxels are walked in, and the same fill of
//! the same body is the same paint every time (issue 686).

use std::collections::VecDeque;

use contracts::debug_ensures;
use glam::{IVec3, Vec3};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::apron::ApronBuffer;
use crate::body::{GrowthGuard, PastCeiling};
use crate::brick::{BRICK_DIM, BRICK_VOXELS, BrickCoord, brick_index};
use crate::mask::{free, masked};
use crate::paint::Finish;
use crate::paint::field::{PaintField, Rgba};
use crate::paint::growth::PaintChange;
use crate::paint::layers::Holds;
use crate::paint::stroke::{Pigment, laid};
use crate::shell::voxel_of;
use crate::volume::Volume;

/// How many voxels into a line that stopped it a fill goes on painting.
///
/// Two, because a line reads over about three voxels and two panels meeting
/// on it are then painted to the middle from each side. More would put a
/// panel's paint on the far side of a thin line; it never leaves the line,
/// so the worst that does is paint the whole of it.
pub const INTO_THE_LINE: usize = 2;

/// How far from the surface, in voxels, the flood itself runs.
///
/// One: the slab of voxels within one of a plane is two thick, which is
/// thick enough that six-connected steps can follow a surface at any angle
/// (a slab thinner than the square root of three can be stepped through
/// diagonally), and thin enough that a sharp line cannot be passed
/// underneath.
pub const SHELL: f32 = 1.0;

#[cfg(test)]
thread_local! {
    /// Whether the flood stands on ghosts as it did before issue 240: for
    /// the test that holds a fill on a distance to the fill it was.
    static KEEP_GHOSTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
fn ghosts_kept() -> bool {
    KEEP_GHOSTS.with(std::cell::Cell::get)
}

#[cfg(not(test))]
#[inline]
fn ghosts_kept() -> bool {
    false
}

/// What stops a fill, and how much it may take.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fill {
    /// Stop at a recess at least this deep, as a share of a full crease,
    /// 0..=1. `None` to run across creases.
    pub stop_at_creases: Option<f32>,
    /// Stop at an edge at least this sharp, likewise. `None` to run over
    /// edges.
    pub stop_at_edges: Option<f32>,
    /// How many units of the crease signal a full crease is: the viewport's
    /// gain.
    pub crease_gain: f32,
    /// The most voxels of the shell one fill may flood.
    pub limit: usize,
    /// How many voxels into a line that stopped it the fill goes on
    /// painting. [`INTO_THE_LINE`] unless there is a reason.
    pub into_the_line: usize,
    /// The document's room under its memory ceiling: a fill whose paint
    /// would take the document past it lays nothing
    /// ([`Ended::PastTheCeiling`], issue 557).
    pub room: GrowthGuard,
}

/// What a fill did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filled {
    /// How many voxels changed paint.
    pub voxels: usize,
    /// Why it ended.
    pub ended: Ended,
    /// What it would have taken, when the memory ceiling refused it, so that
    /// a drag inside need not flood it again to be refused again.
    pub refused: Option<Area>,
}

/// The surface a fill reached: its voxels of the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Area(FxHashSet<IVec3>);

impl Area {
    /// Whether the voxel of `volume`'s grid nearest `point`, a world
    /// position, is in it.
    pub fn holds(&self, volume: &Volume, point: Vec3) -> bool {
        self.0.contains(&seed_at(volume, point))
    }
}

/// The voxel a fill from `point`, a world position, begins at.
fn seed_at(volume: &Volume, point: Vec3) -> IVec3 {
    (point / volume.voxel_size()).round().as_ivec3()
}

/// Why a fill ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// It ran out of area: lines, other paint and the mask stopped it, or
    /// it had nowhere to go.
    RanOut,
    /// It reached [`Fill::limit`]. What was painted up to then stays
    /// painted.
    AtTheLimit,
    /// It began inside the masked region ([`crate::mask::masked`]) and laid
    /// nothing.
    OnTheMask,
    /// What it reached would have taken the document past its memory
    /// ceiling ([`Fill::room`]), and it laid nothing.
    PastTheCeiling(PastCeiling),
}

impl Filled {
    /// A fill that had nowhere to go.
    pub const NOTHING: Filled = Filled { voxels: 0, ended: Ended::RanOut, refused: None };
    /// A fill begun inside the masked region.
    pub const ON_THE_MASK: Filled = Filled { voxels: 0, ended: Ended::OnTheMask, refused: None };
}

impl Volume {
    /// Pour a colour from the surface nearest `seed`, a world position: the
    /// colour brush's fill ([`crate::paint::stroke`]).
    ///
    /// It runs over the surface until the model's own lines stop it, and
    /// over paint LIKE the paint where it began: within `tolerance` levels
    /// of it, in colour and in coverage. A colour is more or less like
    /// another, so a fill has to be told how alike is alike. Bare clay is
    /// like bare clay, whatever colour it last was.
    ///
    /// What it reaches takes the pigment at full strength, by the
    /// pigment's own opacity and in its own mode, less what the mask holds
    /// off. `lines` gives the lines to stop at and the limit.
    ///
    /// Nothing happens when the seed is not on the model, is inside the
    /// masked region ([`Ended::OnTheMask`]), or would not be changed by the
    /// pigment.
    ///
    /// With a stroke being recorded, what it has painted already is neither
    /// begun on nor run into: a fill dragged from one area to another fills
    /// each once, though the paint it laid in the first is now like the
    /// second's (issue 527). One call is one edit: with an undo recorder
    /// armed it is one entry, like a stroke.
    ///
    /// [`Fill::limit`] counts the voxels of the shell, which is what the
    /// flood costs. [`Filled::voxels`] counts every voxel painted, through
    /// the band.
    #[debug_ensures(ret.voxels > 0 || ret.ended != Ended::AtTheLimit, "a fill that reached its limit reached something")]
    #[debug_ensures(ret.voxels == 0 || ret.ended != Ended::OnTheMask, "a fill begun on the mask laid something")]
    pub fn fill_colour(
        &mut self,
        seed: Vec3,
        pigment: Pigment,
        tolerance: u8,
        lines: Fill,
    ) -> Filled {
        let seed = seed_at(self, seed);
        let like = self.paint().at(seed);
        let holds = self.layers().active_holds();
        if laid(like, pigment, holds, 1.0) == like || self.painted_this_stroke(seed) {
            return Filled::NOTHING;
        }
        let same = |volume: &Volume, voxel: IVec3| {
            alike(volume.paint().at(voxel), like, tolerance, holds)
                && !volume.painted_this_stroke(voxel)
        };
        let flood = match self.flooded(seed, lines, &same) {
            Ok(flood) => flood,
            Err(nothing) => return nothing,
        };
        let reached = &flood.reached;
        // Asked of the bricks the flood reached, before a voxel is laid: a
        // brick the fill writes in is left dense, which is what is charged.
        let bricks: Vec<BrickCoord> =
            reached.iter().map(|&voxel| BrickCoord::containing(voxel)).collect();
        if let Some(past) =
            lines.room.past_the_ceiling(self.paint_growth(&PaintChange::Laid(bricks)))
        {
            let shell = reached.iter().copied().filter(|at| self.sample_voxel(*at).abs() <= SHELL);
            let refused = Some(Area(shell.collect()));
            return Filled { voxels: 0, ended: Ended::PastTheCeiling(past), refused };
        }
        self.edit_paint(flood.lo, flood.hi, |voxel, _, held, protection| {
            if !reached.contains(&voxel) {
                return held;
            }
            let free = free(protection);
            laid(held, pigment, holds, free)
        });
        let ended = if flood.reached_the_limit { Ended::AtTheLimit } else { Ended::RanOut };
        Filled { voxels: flood.reached.len(), ended, refused: None }
    }

    /// The voxels a fill from `seed` reaches: over the shell until a line
    /// stops it, into the line, and through the band. `same` says whether
    /// a voxel holds what the fill is replacing. What the fill did instead
    /// when the seed is not on the model or is inside the masked region.
    fn flooded(
        &self,
        seed: IVec3,
        fill: Fill,
        same: &dyn Fn(&Volume, IVec3) -> bool,
    ) -> Result<Flood, Filled> {
        if self.sample_voxel(seed).abs() > SHELL {
            return Err(Filled::NOTHING);
        }
        if masked(self.mask().at(seed)) {
            return Err(Filled::ON_THE_MASK);
        }

        let mut judge = Judge { volume: self, fill, same, normals: FxHashMap::default() };
        // A fill that starts ON a line it was asked to stop at runs along
        // the line and stays in it. Otherwise a click in a groove would
        // paint one voxel, and a click in a groove means the groove: that is
        // panel lining, which at the bench is a fine brush and a steady
        // hand.
        let in_the_line = judge.stops(seed);
        let mut reached: FxHashSet<IVec3> = FxHashSet::default();
        let mut frontier = VecDeque::new();
        // The voxels of a line that stopped the flood, to go on into after.
        let mut shore: Vec<IVec3> = Vec::new();
        reached.insert(seed);
        frontier.push_back(seed);
        let mut reached_the_limit = false;
        'flood: while let Some(voxel) = frontier.pop_front() {
            for step in STEPS {
                let next = voxel + step;
                if reached.contains(&next) || !judge.in_the_shell(next) {
                    continue;
                }
                if judge.stops(next) != in_the_line {
                    if !in_the_line {
                        shore.push(next);
                    }
                    continue;
                }
                if reached.len() >= fill.limit {
                    reached_the_limit = true;
                    break 'flood;
                }
                reached.insert(next);
                frontier.push_back(next);
            }
        }

        // Into the lines, a ring at a time, through line and nothing else.
        for _ in 0..fill.into_the_line {
            if reached_the_limit {
                break;
            }
            let ring = std::mem::take(&mut shore);
            for voxel in ring {
                if reached.contains(&voxel) {
                    continue;
                }
                if reached.len() >= fill.limit {
                    reached_the_limit = true;
                    break;
                }
                reached.insert(voxel);
                for step in STEPS {
                    let next = voxel + step;
                    if !reached.contains(&next) && judge.in_the_shell(next) && judge.stops(next) {
                        shore.push(next);
                    }
                }
            }
        }

        let shell: Vec<IVec3> = reached.iter().copied().collect();
        through_the_band(&judge, &mut reached, shell);

        let (mut lo, mut hi) = (seed, seed);
        for voxel in &reached {
            lo = lo.min(*voxel);
            hi = hi.max(*voxel);
        }
        Ok(Flood { reached, lo, hi, reached_the_limit })
    }
}

/// Go on from the `shell` a flood reached through the rest of the band,
/// adding to `reached` every voxel that is led down to it.
///
/// A voxel off the shell is painted when the neighbour it leads down to is:
/// the one nearest the surface of all twenty-six ([`Leads`]).
/// Where several are as near, ANY of them painted is enough. Along a
/// straight edge three in a row are exactly as near, and taking the first of
/// them made a voxel beside the mask follow a masked one and stay bare.
///
/// So what is painted is the least set that holds the shell and every voxel
/// with a painted neighbour among its nearest, and a least set does not
/// depend on the order it is found in. That needs a voxel to be asked again
/// whenever any of its nearest is painted, so each voxel painted asks all
/// twenty-six round it. Until issue 686 it asked the six across its faces:
/// a voxel whose face neighbours had all been taken before the diagonal one
/// it leads down to stayed bare, and which came first was the order of a
/// hash set, another each run.
///
/// Which neighbours each voxel leads down to is worked out a brick at a
/// time ([`Leads`]). Looked up a voxel at a time, a fill of a ball of 40 mm
/// took three times as long as the walk that asked six.
fn through_the_band(judge: &Judge, reached: &mut FxHashSet<IVec3>, shell: Vec<IVec3>) {
    let mut frontier = shell;
    let mut leads = Leads::of(judge);
    while let Some(voxel) = frontier.pop() {
        for (at, step) in around() {
            let next = voxel + step;
            // `voxel` is from `next` the way back, the 26th less `at`.
            let toward = leads.at(next);
            if *toward & (1 << (26 - at)) != 0 {
                // Painted, and asked no more.
                *toward = 0;
                reached.insert(next);
                frontier.push(next);
            }
        }
    }
}

/// The neighbours each voxel off the shell takes the fill's answer from, a
/// bit each in the order of [`around`]: those nearest the surface, where any
/// is nearer than the voxel itself. None for a voxel this fill cannot paint,
/// and none for one of the shell.
///
/// Of twenty-six and not six, because a field cut by a plane is flat along
/// the diagonal inside a concave corner, and a voxel there has no face
/// neighbour nearer the surface than itself. That was measured as 242 voxels
/// of the fixture left bare by a fill with nothing to stop it.
///
/// A shell voxel the flood did not reach is one it was stopped from
/// reaching. A ghost too: one the flood cannot stand on is not led down to
/// either. Led down to, ghosts past a stop line were painted from beside
/// it: on a wedge of 20 degrees at 0.25 mm a voxel with its creases and
/// edges stopping the fill, 772 voxels more than main's fill, every one a
/// ghost and none drawn (the third review of pull request 248 found it as
/// 1,584 voxels on the seeded face against 1,366). A fill now paints no
/// ghost, and a ghost is no corner of a cell the mesher draws through: what
/// is drawn is painted as it was.
struct Leads<'a> {
    judge: &'a Judge<'a>,
    apron: ApronBuffer,
    /// The bricks worked out so far, each when it is first asked about.
    bricks: Vec<Box<[u32]>>,
    slots: FxHashMap<BrickCoord, usize>,
    /// The brick asked about last, which is nearly always the next one too.
    last: Option<(BrickCoord, usize)>,
}

impl<'a> Leads<'a> {
    fn of(judge: &'a Judge<'a>) -> Self {
        let slots = FxHashMap::default();
        Self { judge, apron: ApronBuffer::new(), bricks: Vec::new(), slots, last: None }
    }

    fn at(&mut self, voxel: IVec3) -> &mut u32 {
        let coord = BrickCoord::containing(voxel);
        let slot = match self.last {
            Some((last, slot)) if last == coord => slot,
            _ => {
                let slot = self.slots.get(&coord).copied().unwrap_or_else(|| self.work_out(coord));
                self.last = Some((coord, slot));
                slot
            }
        };
        let local = (voxel - coord.origin()).as_usizevec3();
        &mut self.bricks[slot][brick_index(local.x, local.y, local.z)]
    }

    fn work_out(&mut self, coord: BrickCoord) -> usize {
        let Self { judge, apron, .. } = self;
        judge.volume.gather_apron(coord, apron);
        let origin = coord.origin();
        let mut brick = vec![0; BRICK_VOXELS].into_boxed_slice();
        for z in 0..BRICK_DIM {
            for y in 0..BRICK_DIM {
                for x in 0..BRICK_DIM {
                    // A brick's voxels begin one in from its apron's corner.
                    let value = apron.get(x + 1, y + 1, z + 1);
                    let depth = value.abs();
                    if depth <= SHELL
                        || !PaintField::paintable(value)
                        || !judge.takes(voxel_of(origin, x, y, z))
                    {
                        continue;
                    }
                    let mut depths = [f32::INFINITY; 27];
                    for (at, step) in around() {
                        let beside =
                            (IVec3::new(x as i32, y as i32, z as i32) + 1 + step).as_usizevec3();
                        depths[at] = apron.get(beside.x, beside.y, beside.z).abs();
                    }
                    let nearest = depths.iter().copied().fold(f32::INFINITY, f32::min);
                    if nearest < depth {
                        brick[brick_index(x, y, z)] = (0..27)
                            .filter(|at| depths[*at] <= nearest + AS_NEAR)
                            .fold(0, |bits, at| bits | 1 << at);
                    }
                }
            }
        }
        self.bricks.push(brick);
        self.slots.insert(coord, self.bricks.len() - 1);
        self.bricks.len() - 1
    }
}

/// How much further from the surface than the nearest, in voxels, a
/// neighbour is still as near: the rounding of a stored distance.
const AS_NEAR: f32 = 1.0e-4;

/// The steps to the twenty-six voxels round one, each with its place among
/// the twenty-seven of the block they are in, the one itself being the 13th.
fn around() -> impl Iterator<Item = (usize, IVec3)> {
    (0..27).filter(|at| *at != 13).map(|at| {
        let place = at as i32;
        (at, IVec3::new(place % 3 - 1, place / 3 % 3 - 1, place / 9 - 1))
    })
}

/// What a flood reached: the voxels, the box they are in, and whether it
/// stopped at its limit and not for want of anywhere to go.
struct Flood {
    reached: FxHashSet<IVec3>,
    lo: IVec3,
    hi: IVec3,
    reached_the_limit: bool,
}

/// Whether two paints of a layer that `holds` a colour or a finish are
/// alike enough for a fill to run from one onto the other: their coverage
/// within `tolerance` levels, and what they hold too, unless there is so
/// little of either that it is not to be seen. Colours are alike within `tolerance` levels. Finishes are a
/// category: two that each hold one are alike when it is the same one,
/// however faint, and every finish is alike at the most tolerance; where
/// one holds none, they are alike when both are faint, so that a fill
/// begun on bare surface runs over the faint edge of a spray (issue 434).
#[debug_ensures(!(one == other) || ret, "a paint is like itself")]
pub fn alike(one: Rgba, other: Rgba, tolerance: u8, holds: Holds) -> bool {
    let apart = |channel: usize| one[channel].abs_diff(other[channel]);
    if apart(3) > tolerance {
        return false;
    }
    let faint = one[3] <= tolerance && other[3] <= tolerance;
    match holds {
        Holds::Colour => faint || (0..3).all(|channel| apart(channel) <= tolerance),
        Holds::Finish => {
            tolerance == u8::MAX
                || match (Finish::held(one), Finish::held(other)) {
                    (Some(one), Some(other)) => one == other,
                    (None, None) => true,
                    _ => faint,
                }
        }
    }
}

/// What a fill asks of a voxel, with the normal at each voxel worked out
/// once.
struct Judge<'a> {
    volume: &'a Volume,
    fill: Fill,
    /// Whether a voxel holds what the fill is replacing.
    same: &'a dyn Fn(&Volume, IVec3) -> bool,
    /// The unit normal of the field at a voxel, or `None` where the voxel
    /// is outside the band or the field is flat there.
    normals: FxHashMap<IVec3, Option<Vec3>>,
}

impl Judge<'_> {
    /// Whether a voxel can be painted by this fill at all: it is in the
    /// band, it holds the paint being replaced, and it is outside the
    /// masked region. What it is then laid is the share the mask leaves
    /// free, as every paint tool lays (issue 431).
    fn takes(&self, voxel: IVec3) -> bool {
        PaintField::paintable(self.volume.sample_voxel(voxel))
            && (self.same)(self.volume, voxel)
            && !masked(self.volume.mask().at(voxel))
    }

    /// Whether the flood itself can stand on a voxel: it can be painted,
    /// it is at the surface, within [`SHELL`] of it by value, and it is not
    /// a [`crate::surface::ghost`].
    ///
    /// The last is issue 240's. Between two shapes set down near each other
    /// and joined softly, the field is lowered toward nought and not
    /// through it, and a sheet of voxels in the air reads within a voxel of
    /// the surface; the flood walked across it onto the other shape (4,887
    /// voxels of the far rod, in `a_fill_does_not_cross_a_soft_join_s_gap`).
    /// On a true distance no voxel is a ghost, and the shell is as it was:
    /// `a_fill_on_a_distance_is_the_fill_it_was` holds it to the voxel.
    fn in_the_shell(&self, voxel: IVec3) -> bool {
        self.volume.sample_voxel(voxel).abs() <= SHELL
            && self.takes(voxel)
            && (ghosts_kept() || !crate::surface::ghost(|at| self.volume.sample_voxel(at), voxel))
    }

    fn normal(&mut self, voxel: IVec3) -> Option<Vec3> {
        let volume = self.volume;
        *self.normals.entry(voxel).or_insert_with(|| {
            if !PaintField::paintable(volume.sample_voxel(voxel)) {
                return None;
            }
            Vec3::new(
                volume.sample_voxel(voxel + IVec3::X) - volume.sample_voxel(voxel - IVec3::X),
                volume.sample_voxel(voxel + IVec3::Y) - volume.sample_voxel(voxel - IVec3::Y),
                volume.sample_voxel(voxel + IVec3::Z) - volume.sample_voxel(voxel - IVec3::Z),
            )
            .try_normalize()
        })
    }

    /// How sharp a crease and how sharp an edge the surface is at a voxel,
    /// each in 1/voxel and never negative.
    ///
    /// Along a step from this voxel to a neighbour, the normal either leans
    /// further the way the step goes, which is the surface turning away from
    /// itself, an edge; or leans back against it, a crease. The sharpest of
    /// each over the six steps is the answer. On a ball of radius `R` voxels
    /// both steps along the surface read `1 / R` as an edge, which is its
    /// curvature.
    fn bends(&mut self, voxel: IVec3) -> (f32, f32) {
        let Some(here) = self.normal(voxel) else {
            return (0.0, 0.0);
        };
        let (mut crease, mut edge) = (0.0_f32, 0.0_f32);
        for step in STEPS {
            if let Some(there) = self.normal(voxel + step) {
                let turn = (there - here).dot(step.as_vec3());
                edge = edge.max(turn);
                crease = crease.max(-turn);
            }
        }
        (crease, edge)
    }

    /// Whether a voxel is on a crease or an edge the fill was asked to stop
    /// at.
    fn stops(&mut self, voxel: IVec3) -> bool {
        if self.fill.stop_at_creases.is_none() && self.fill.stop_at_edges.is_none() {
            return false;
        }
        let (crease, edge) = self.bends(voxel);
        let gain = self.fill.crease_gain;
        self.fill.stop_at_creases.is_some_and(|depth| crease * gain >= depth.max(f32::EPSILON))
            || self.fill.stop_at_edges.is_some_and(|sharp| edge * gain >= sharp.max(f32::EPSILON))
    }
}

/// The six steps to a voxel's face neighbours, in the fixed order every
/// loop here takes them in.
const STEPS: [IVec3; 6] = [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z];

#[cfg(test)]
mod order_tests;

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use super::*;
    use crate::brick::{INSIDE, NARROW_BAND, OUTSIDE};
    use crate::clip::ClipPlane;
    use crate::mask::PROTECTED;
    use crate::paint::field::BARE;

    const VOXEL: f32 = 0.5;
    const HALF: f32 = 12.0;
    /// The slot is 6 mm wide and 5 mm deep, down the middle of the +z face.
    const SLOT_HALF: f32 = 3.0;
    const FLOOR: f32 = HALF - 5.0;

    fn slotted_cube() -> Volume {
        let mut volume = Volume::new(VOXEL);
        let reach = Vec3::splat(HALF + NARROW_BAND * VOXEL * 2.0);
        volume.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - Vec3::splat(HALF);
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / VOXEL).clamp(INSIDE, OUTSIDE)
        });
        volume.clip_convex(&[
            ClipPlane { point: Vec3::new(-SLOT_HALF, 0.0, 0.0), normal: Vec3::X },
            ClipPlane { point: Vec3::new(SLOT_HALF, 0.0, 0.0), normal: -Vec3::X },
            ClipPlane { point: Vec3::new(0.0, 0.0, FLOOR), normal: Vec3::Z },
        ]);
        volume
    }

    /// Nothing to stop a fill, and no limit.
    fn plain() -> Fill {
        Fill {
            stop_at_creases: None,
            stop_at_edges: None,
            crease_gain: 1.0,
            limit: usize::MAX,
            into_the_line: INTO_THE_LINE,
            room: GrowthGuard::of(0.0, 0.0),
        }
    }

    /// What every fill here pours, at full strength over bare clay.
    const POURED: Rgba = [200, 30, 20, 255];

    /// Pour [`POURED`] from `seed`, over paint exactly like the paint there.
    fn pour(volume: &mut Volume, seed: Vec3, how: Fill) -> Filled {
        volume.fill_colour(seed, paint(RED, 1.0), 0, how)
    }

    /// Issue 240. A fill poured on one of two rods set side by side a
    /// little apart stays on it: between them the mesher draws nothing, and
    /// a fill that runs over nothing but the surface has no way across.
    /// Joined softly, the middle of the gap is lowered toward nought and
    /// not through it, a sheet of voxels within a voxel of nought in the
    /// air; the flood, which stood on any voxel within a voxel of nought,
    /// walked across it onto the other rod.
    #[test]
    fn a_fill_does_not_cross_a_soft_join_s_gap() {
        for gap in [2.25_f32, 2.5, 3.0] {
            for soft in [0.0_f32, 3.0] {
                let mut rods = crate::surface::soft_rods(gap, soft);
                let centre = 2.6 + gap * VOXEL * 0.5;
                let filled = pour(&mut rods, Vec3::new(-centre, 2.6, 0.0), plain());
                assert!(filled.voxels > 1000, "gap {gap}, soft {soft}: {filled:?}");
                let across = voxels(&rods)
                    .into_iter()
                    .filter(|(at, rgba)| *rgba == POURED && at.x > VOXEL)
                    .count();
                eprintln!("gap {gap}, soft {soft}: {across} voxels of the far rod filled");
                assert_eq!(across, 0, "gap {gap}, soft {soft}: the fill crossed the gap");
            }
        }
    }

    /// The slotted cube with its faces at `half` mm: on the lattice's planes
    /// at a whole number of half millimetres, off them otherwise.
    fn slotted_cube_at(half: f32) -> Volume {
        let mut volume = Volume::new(VOXEL);
        let reach = Vec3::splat(half + NARROW_BAND * VOXEL * 2.0);
        volume.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - Vec3::splat(half);
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / VOXEL).clamp(INSIDE, OUTSIDE)
        });
        let floor = half - 5.0;
        volume.clip_convex(&[
            ClipPlane { point: Vec3::new(-SLOT_HALF, 0.0, 0.0), normal: Vec3::X },
            ClipPlane { point: Vec3::new(SLOT_HALF, 0.0, 0.0), normal: -Vec3::X },
            ClipPlane { point: Vec3::new(0.0, 0.0, floor), normal: Vec3::Z },
        ]);
        volume
    }

    /// Issue 240: on a true distance a fill paints what is drawn exactly as
    /// it did before ghosts were taken out of the shell, and every voxel
    /// that is not a ghost as it did; a ghost, which no drawn cell has for
    /// a corner, it leaves bare. On the lattice's planes and off them: the
    /// slotted cube at 12 mm and at 12.13, poured with nothing to stop it,
    /// stopping at creases and edges on the top, begun in the corner of the
    /// slot and on its floor; a ball; the cube cut at a whole millimetre and
    /// on the mirror plane; and the thinnest shapes a distance holds, a
    /// tilted plate half a voxel thick, balls of 0.6 to 1.6 voxels, wedges
    /// of 20 and 40 degrees and a cone's tip; and a wedge of 20 degrees at a
    /// quarter of a millimetre with its creases and edges stopping the fill,
    /// where the third review of pull request 248 found the fill painting
    /// ghosts past the stop that main's did not (all 772 of the voxels more
    /// were ghosts, measured). Each fill is made twice, the flood standing
    /// on every voxel within a voxel of nought (as before) and not on
    /// ghosts, and the two compared voxel for voxel and vertex for vertex
    /// of the mesh. Measured: the ghosts left bare are 4 on the cut, 45 on
    /// the plate, 228 on each wedge and 50 and 28 at the cones' tips, and
    /// none elsewhere.
    #[test]
    fn a_fill_on_a_distance_is_the_fill_it_was() {
        let lines = Fill { stop_at_creases: Some(0.3), stop_at_edges: Some(0.3), ..plain() };
        let creases = Fill { stop_at_creases: Some(0.3), ..plain() };
        let cut = |half: f32| {
            let mut volume = slotted_cube_at(half);
            volume.clip_convex(&[
                ClipPlane { point: Vec3::new(0.0, 3.0, 0.0), normal: -Vec3::Y },
                ClipPlane { point: Vec3::ZERO, normal: -Vec3::X },
            ]);
            volume
        };
        let ball = || {
            let mut volume = Volume::new(VOXEL);
            volume.seed_sphere(Vec3::new(0.13, 0.31, 0.07), 9.0);
            volume
        };
        // What is filled, the body it is poured on, where, and how.
        type Case<'a> = (String, Box<dyn Fn() -> Volume + 'a>, Vec3, Fill);
        let cases: Vec<Case> = vec![
            ("top, nothing".into(), Box::new(|| slotted_cube_at(12.0)), ON_THE_TOP, plain()),
            ("top, lines".into(), Box::new(|| slotted_cube_at(12.0)), ON_THE_TOP, lines),
            ("corner".into(), Box::new(|| slotted_cube_at(12.0)), IN_THE_CORNER, creases),
            ("floor".into(), Box::new(|| slotted_cube_at(12.0)), ON_THE_FLOOR, lines),
            (
                "top, lines, 12.13".into(),
                Box::new(|| slotted_cube_at(12.13)),
                ON_THE_TOP + Vec3::Z * 0.13,
                lines,
            ),
            (
                "corner, 12.13".into(),
                Box::new(|| slotted_cube_at(12.13)),
                IN_THE_CORNER + Vec3::Z * 0.13,
                creases,
            ),
            ("ball".into(), Box::new(ball), Vec3::new(0.13, 9.31, 0.07), lines),
            // The cut takes out what is both under y = 3 and under x = 0.
            ("cut".into(), Box::new(|| cut(12.0)), Vec3::new(-8.0, 6.0, 12.0), lines),
            ("cut, nothing".into(), Box::new(|| cut(12.0)), Vec3::new(8.0, 0.0, 12.0), plain()),
        ];
        // The thinnest shapes a distance holds, where every voxel near the
        // surface is a corner of a cell the mesher draws through (the second
        // review of pull request 248): a plate half a voxel thick at a
        // tilt, balls of a voxel or so, the edges of wedges and a cone's tip.
        use crate::surface::fixtures as shapes;
        let off = Vec3::new(0.13, 0.31, 0.07);
        let turn = glam::Quat::from_euler(glam::EulerRot::XYZ, 0.41, 0.23, 0.17);
        let mut cases = cases;
        cases.push((
            "a plate half a voxel thick".into(),
            Box::new(|| shapes::thin_plate(0.5)),
            off + turn * Vec3::new(1.0, 1.0, 0.125),
            plain(),
        ));
        for radius in [0.6_f32, 1.0, 1.6] {
            cases.push((
                format!("a ball of {radius} voxels"),
                Box::new(move || shapes::ball(off, radius * VOXEL)),
                off + Vec3::Y * radius * VOXEL,
                plain(),
            ));
        }
        let apex = Vec3::new(0.13, 3.31, 0.07);
        for angle in [20.0_f32, 40.0] {
            let (sin, cos) = (angle.to_radians() * 0.5).sin_cos();
            let down_the_side = Vec3::new(sin, -cos, 0.0) * 3.0;
            cases.push((
                format!("a wedge of {angle} degrees"),
                Box::new(move || shapes::wedge(angle)),
                apex + down_the_side,
                plain(),
            ));
            cases.push((
                format!("the tip of a cone of {angle} degrees"),
                Box::new(move || shapes::cone(angle)),
                apex + down_the_side * 0.3,
                plain(),
            ));
        }
        // The wedge of 20 degrees at a quarter of a millimetre, its creases
        // and edges stopping the fill: where the third review of pull
        // request 248 found the fill painting more than main's.
        let apex = Vec3::new(0.13, 3.31, 0.07);
        let (sin, cos) = (10.0_f32.to_radians()).sin_cos();
        cases.push((
            "a wedge of 20 degrees at 0.25 mm, lines".into(),
            Box::new(move || fine_wedge(20.0)),
            apex + Vec3::new(sin, -cos, 0.0) * 3.0 + Vec3::Z * 1.3,
            lines,
        ));
        let mut ghosts_left = 0;
        for (what, make, seed, how) in cases {
            let volume = make();
            let poured = |keep: bool| {
                KEEP_GHOSTS.with(|kept| kept.set(keep));
                let mut volume = volume.duplicated(IVec3::ZERO);
                let filled = pour(&mut volume, seed, how);
                KEEP_GHOSTS.with(|kept| kept.set(false));
                (filled, painted(&volume), drawn_pieces(&volume))
            };
            let (before, painted_before, drawn_before) = poured(true);
            let (now, painted_now, drawn_now) = poured(false);
            assert!(before.voxels > 20, "{what}: the fill painted only {before:?}");
            let differ: Vec<_> = painted_now.symmetric_difference(&painted_before).collect();
            let not_ghosts = differ
                .iter()
                .filter(|voxel| !crate::surface::ghost(|at| volume.sample_voxel(at), ***voxel))
                .count();
            assert_eq!(not_ghosts, 0, "{what}: the fills differ on {not_ghosts} voxels not ghosts");
            assert!(
                differ.iter().all(|voxel| painted_before.contains(*voxel)),
                "{what}: the fill painted a voxel main's did not"
            );
            assert!(drawn_now == drawn_before, "{what}: the fills differ on what is drawn");
            ghosts_left += differ.len();
            eprintln!(
                "{what}: {} voxels against {}, {} ghosts left bare",
                now.voxels,
                before.voxels,
                differ.len()
            );
        }
        assert!(ghosts_left > 0, "no fill met a ghost: the fixtures do not hold the rule");
    }

    /// Issue 240, and what a fill now does that it did not: on a plate
    /// thinner than a voxel, which the mesher draws with holes, a fill runs
    /// over the drawn surface and stops at a hole too wide to stand across.
    /// Each plate is a third of a voxel thick at a quarter of a millimetre,
    /// at three tilts, poured on with nothing to stop it. Measured: at the
    /// first tilt the plate is drawn in 5 pieces, and main's fill painted
    /// the seed's piece and 1,304 drawn vertices of the others (12,587
    /// voxels); this one paints the seed's piece whole and nothing of the
    /// others (2,905 voxels). At the other two (19 and 23 pieces) the holes
    /// are narrow and both fills reach every piece. A sheet thinner than a
    /// voxel is no sound body, and is drawn with holes on main as well.
    ///
    /// Held here: this fill paints no drawn vertex main's did not, every
    /// drawn vertex of the seed's own piece that main's painted, and at the
    /// first tilt leaves drawn vertices of other pieces bare.
    #[test]
    fn a_fill_stops_at_a_hole_in_a_plate_thinner_than_a_voxel() {
        let size = 0.25_f32;
        let thickness = 0.3_f32;
        let mut left_bare = Vec::new();
        for normal in
            [Vec3::new(0.05, 1.0, 0.9), Vec3::new(0.3, 1.0, 0.2), Vec3::new(0.7, 1.0, 0.45)]
        {
            let normal = normal.normalize();
            let turn = glam::Quat::from_rotation_arc(Vec3::Z, normal);
            let half = Vec3::new(5.0, 5.0, thickness * size * 0.5);
            let make = || {
                let mut volume = Volume::new(size);
                let reach = Vec3::splat(8.0);
                volume.edit_box(-reach, reach, move |p, _| {
                    let outside = (turn.inverse() * p).abs() - half;
                    let d = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
                    (d / size).clamp(INSIDE, OUTSIDE)
                });
                volume
            };
            let seed = normal * thickness * size * 0.5 + turn * Vec3::new(1.0, 0.5, 0.0);
            let poured = |keep: bool| {
                KEEP_GHOSTS.with(|kept| kept.set(keep));
                let mut volume = make();
                pour(&mut volume, seed, plain());
                KEEP_GHOSTS.with(|kept| kept.set(false));
                drawn_pieces(&volume)
            };
            let (main, now) = (poured(true), poured(false));
            let home = main
                .keys()
                .min_by(|a, b| {
                    let at = |cell: &IVec3| cell.as_vec3().distance(seed / size);
                    at(a).total_cmp(&at(b))
                })
                .map(|cell| main[cell].0)
                .expect("the plate is drawn");
            let mut bare = 0;
            for (cell, (piece, was)) in &main {
                let painted_now = now[cell].1;
                assert!(!painted_now || *was, "{normal}: {cell} painted where main's was not");
                if *was && !painted_now {
                    assert_ne!(*piece, home, "{normal}: {cell} of the seed's own piece left bare");
                    bare += 1;
                }
            }
            eprintln!(
                "a plate tilted to {normal}: {bare} drawn vertices of other pieces left bare"
            );
            left_bare.push(bare);
        }
        assert!(left_bare[0] > 1000, "the plate drawn with holes is not: {left_bare:?}");
    }

    /// A wedge of `angle` degrees at a quarter of a millimetre a voxel, its
    /// edge along z at y = 3.31 mm and opening down `-y`, 10 mm long: an
    /// exact distance.
    fn fine_wedge(angle: f32) -> Volume {
        let size = 0.25_f32;
        let apex = Vec3::new(0.13, 3.31, 0.07);
        let mut volume = Volume::new(size);
        let reach = Vec3::splat(8.0);
        volume.edit_box(-reach, reach, move |p, _| {
            let p = p - apex;
            let flat = crate::surface::fixtures::wedge_2d(p.x.abs(), p.y, angle);
            let w = glam::Vec2::new(flat, p.z.abs() - 5.0);
            ((w.max_element().min(0.0) + w.max(glam::Vec2::ZERO).length()) / size)
                .clamp(INSIDE, OUTSIDE)
        });
        volume
    }

    /// Every voxel of `volume` that can be painted and holds [`POURED`].
    fn painted(volume: &Volume) -> HashSet<IVec3> {
        crate::testing::painted_cells(volume, volume.paint())
            .into_iter()
            .filter(|(_, rgba)| *rgba == POURED)
            .map(|(voxel, _)| voxel)
            .filter(|voxel| PaintField::paintable(volume.sample_voxel(*voxel)))
            .collect()
    }

    /// The drawn surface's pieces, as joined by its triangles: for each
    /// drawn vertex's cell, which piece, by the least of its cells, and
    /// whether the mesh shows paint there.
    fn drawn_pieces(volume: &Volume) -> HashMap<IVec3, (IVec3, bool)> {
        let coords: Vec<_> = volume.brick_coords().collect();
        let mut meshes = vec![crate::BrickMesh::default(); coords.len()];
        volume.mesh_bricks(&coords, &mut meshes);
        let mut parent: HashMap<IVec3, IVec3> = HashMap::new();
        fn root(parent: &mut HashMap<IVec3, IVec3>, at: IVec3) -> IVec3 {
            let mut top = at;
            while parent[&top] != top {
                top = parent[&top];
            }
            // Every cell on the way is put straight under the top, or the
            // chains grow with the surface and most of the test is walking
            // them (issue 195).
            let mut at = at;
            while at != top {
                at = parent.insert(at, top).expect("a cell on the way");
            }
            top
        }
        let mut shown = HashMap::new();
        for mesh in &meshes {
            for triangle in mesh.indices.as_chunks::<3>().0 {
                let cells = triangle.map(|index| mesh.cells[index as usize]);
                for (index, cell) in triangle.iter().zip(cells) {
                    parent.entry(cell).or_insert(cell);
                    shown.insert(cell, mesh.paint[*index as usize][3] > 0);
                }
                for other in &cells[1..] {
                    let (a, b) = (root(&mut parent, cells[0]), root(&mut parent, *other));
                    if a != b {
                        parent.insert(a, b);
                    }
                }
            }
        }
        let cells: Vec<IVec3> = parent.keys().copied().collect();
        let mut least: HashMap<IVec3, IVec3> = HashMap::new();
        for cell in &cells {
            let held = least.entry(root(&mut parent, *cell)).or_insert(*cell);
            *held = std::cmp::min_by_key(*held, *cell, IVec3::to_array);
        }
        cells
            .into_iter()
            .map(|cell| (cell, (least[&root(&mut parent, cell)], shown[&cell])))
            .collect()
    }

    /// Every paintable voxel of the fixture, with where it is and its
    /// paint.
    fn voxels(volume: &Volume) -> Vec<(Vec3, Rgba)> {
        let reach = ((HALF / VOXEL) as i32) + 8;
        let mut out = Vec::new();
        for z in -reach..=reach {
            for y in -reach..=reach {
                for x in -reach..=reach {
                    let voxel = IVec3::new(x, y, z);
                    if PaintField::paintable(volume.sample_voxel(voxel)) {
                        out.push((voxel.as_vec3() * VOXEL, volume.paint().at(voxel)));
                    }
                }
            }
        }
        out
    }

    /// Whether each voxel `voxels` lists is in the shell, in the same order.
    fn shell_of(volume: &Volume) -> Vec<bool> {
        voxels(volume)
            .iter()
            .map(|(at, _)| volume.sample_voxel((*at / VOXEL).round().as_ivec3()).abs() <= SHELL)
            .collect()
    }

    /// The middle of the slot's floor, the middle of the top face to one
    /// side of the slot, and the corner where the floor meets a wall.
    const ON_THE_FLOOR: Vec3 = Vec3::new(0.0, 0.0, FLOOR);
    const ON_THE_TOP: Vec3 = Vec3::new(-8.0, 0.0, HALF);
    const IN_THE_CORNER: Vec3 = Vec3::new(-SLOT_HALF, 0.0, FLOOR);

    /// How far the band reaches either side of a face, in millimetres.
    const BAND: f32 = NARROW_BAND * VOXEL;

    /// With nothing to stop it a fill takes the whole body, and with a limit
    /// it takes that many voxels and says it was stopped.
    #[test]
    fn a_fill_with_nothing_to_stop_it_takes_the_body_or_its_limit() {
        let mut volume = slotted_cube();
        let all = voxels(&volume).len();
        let filled = pour(&mut volume, ON_THE_TOP, plain());
        assert_eq!(filled, Filled { voxels: all, ended: Ended::RanOut, refused: None });
        assert!(voxels(&volume).iter().all(|(_, rgba)| *rgba == POURED));

        // The limit is on the shell, which is what the flood costs, and the
        // band under what was reached is painted with it.
        let mut volume = slotted_cube();
        let filled = pour(&mut volume, ON_THE_TOP, Fill { limit: 1000, ..plain() });
        assert_eq!(filled.ended, Ended::AtTheLimit, "a fill of a thousand took the whole body");
        assert!(
            filled.voxels >= 1000 && filled.voxels < 4000,
            "a shell of 1000 voxels painted {} through the band",
            filled.voxels
        );
        let on_the_shell = voxels(&volume)
            .iter()
            .zip(shell_of(&volume))
            .filter(|((_, rgba), shell)| *rgba == POURED && *shell)
            .count();
        assert_eq!(on_the_shell, 1000, "the limit is not a count of the shell");
        let painted = voxels(&volume).iter().filter(|(_, rgba)| *rgba == POURED).count();
        assert_eq!(painted, filled.voxels, "what was reached before the limit was not kept");
    }

    /// Asked to stop at creases and edges, a fill poured on the slot's floor
    /// paints the floor: up to the two walls, out to the two ends, and not
    /// up a wall, onto the top, or under either through the band.
    #[test]
    fn a_fill_stops_at_the_lines_the_model_has() {
        let mut volume = slotted_cube();
        let bounded = Fill { stop_at_creases: Some(0.3), stop_at_edges: Some(0.3), ..plain() };
        let filled = pour(&mut volume, ON_THE_FLOOR, bounded);
        assert_eq!(filled.ended, Ended::RanOut);
        let painted: Vec<Vec3> = voxels(&volume)
            .into_iter()
            .filter(|(_, rgba)| *rgba == POURED)
            .map(|(at, _)| at)
            .collect();
        assert_eq!(painted.len(), filled.voxels);
        // The floor is 6 mm by 24 mm: 12 by 48 voxels, less the lines it
        // stops short of, through a band 6 deep.
        assert!(painted.len() > 1500, "the floor took only {} voxels", painted.len());
        // The floor, the band above and below it, and no more than
        // `INTO_THE_LINE` voxels into the lines round it: so nothing up a
        // wall, and nothing down an end face.
        let into = INTO_THE_LINE as f32 * VOXEL;
        for at in &painted {
            assert!(at.x.abs() <= SLOT_HALF + BAND, "{at} is past a wall");
            assert!(at.z < FLOOR + SHELL * VOXEL + into + 0.01, "{at} is up a wall");
            assert!(at.z > FLOOR - BAND, "{at} is below the floor's band");
            assert!(at.y.abs() <= HALF + BAND, "{at} is past the end of the slot");
            // Down an end face: beyond the end and below the floor's line.
            assert!(
                !(at.y.abs() > HALF - 0.01 && at.z < FLOOR - SHELL * VOXEL - into - 0.01),
                "{at} is down an end face"
            );
        }
        // It did reach from wall to wall and from end to end, less a
        // couple of voxels at each line.
        let reach = |pick: fn(&Vec3) -> f32| {
            painted
                .iter()
                .map(pick)
                .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
        };
        let (x, y) = (reach(|at| at.x), reach(|at| at.y));
        assert!(x.0 < -SLOT_HALF + 1.5 && x.1 > SLOT_HALF - 1.5, "x only {x:?}");
        assert!(y.0 < -HALF + 1.5 && y.1 > HALF - 1.5, "y only {y:?}");

        // The control: the same pour with nothing asked runs everywhere.
        let mut open = slotted_cube();
        let everywhere = pour(&mut open, ON_THE_FLOOR, plain());
        assert!(everywhere.voxels > painted.len() * 10, "the unbounded control did not spread");
    }

    /// What counts as a line is the caller's gain. At a tenth of it the
    /// cube's edges and the slot's corners are a tenth as sharp, nothing is
    /// a line, and the pour that painted the floor paints the body.
    #[test]
    fn the_gain_decides_what_is_sharp_enough_to_stop_at() {
        let bounded = Fill { stop_at_creases: Some(0.3), stop_at_edges: Some(0.3), ..plain() };
        let mut volume = slotted_cube();
        let all = voxels(&volume).len();
        let floor = pour(&mut volume, ON_THE_FLOOR, bounded).voxels;
        assert!(floor * 10 < all, "the floor is {floor} of {all} voxels");

        let mut volume = slotted_cube();
        let dull = pour(&mut volume, ON_THE_FLOOR, Fill { crease_gain: 0.1, ..bounded });
        assert_eq!(dull.voxels, all, "at a tenth of the gain something still stopped the fill");
    }

    /// The paint that goes on into a line stays in the line, however far it
    /// is told to go: six voxels into the corner's line is still the corner
    /// and no way up the wall.
    #[test]
    fn going_further_into_a_line_never_leaves_it() {
        let deep = Fill {
            stop_at_creases: Some(0.3),
            stop_at_edges: Some(0.3),
            into_the_line: 6,
            ..plain()
        };
        let mut volume = slotted_cube();
        let further = pour(&mut volume, ON_THE_FLOOR, deep).voxels;
        let highest = voxels(&volume)
            .iter()
            .zip(shell_of(&volume))
            // On the shell, which is where paint shows. A voxel deeper in
            // the band takes the answer of whichever shell voxel it is
            // nearest, and beside a line that can be one a step along.
            .filter(|(_, on_the_shell)| *on_the_shell)
            .map(|(voxel, _)| voxel)
            // Away from the slot's ends. There the corner's line meets the
            // edges of the end faces, which are lines too, and paint told to
            // go six voxels into a line does go six voxels along those:
            // measured, to z = 9.5. That is the line, and is why two is the
            // default.
            .filter(|(at, rgba)| {
                *rgba == POURED && at.x.abs() > SLOT_HALF - BAND && at.y.abs() < HALF / 2.0
            })
            .map(|(at, _)| at.z)
            .fold(f32::MIN, f32::max);
        // The line is the corner's voxel and one each side of it. Six rings
        // let loose would be three millimetres up the wall.
        assert!(
            highest < FLOOR + 1.5,
            "paint going into the line climbed the wall to z = {highest} from a floor at {FLOOR}"
        );
        // And it is more than none: the control that the setting is read.
        let mut volume = slotted_cube();
        let none = pour(&mut volume, ON_THE_FLOOR, Fill { into_the_line: 0, ..deep }).voxels;
        assert!(further > none, "going into the line painted nothing more ({further}, {none})");
    }

    /// Creases alone do not bound the floor: the fill goes out of the ends
    /// of the slot, over the cube's edges and round. And edges alone do not
    /// either: it climbs the walls from the floor. Each stop is its own.
    #[test]
    fn creases_and_edges_are_asked_for_separately() {
        let on_top = |volume: &Volume| {
            voxels(volume)
                .iter()
                .filter(|(at, rgba)| {
                    *rgba == POURED && at.z > HALF - BAND && at.x < -SLOT_HALF - 2.0
                })
                .count()
        };
        let on_a_wall = |volume: &Volume| {
            voxels(volume)
                .iter()
                .filter(|(at, rgba)| {
                    *rgba == POURED
                        && (at.x + SLOT_HALF).abs() < BAND
                        && at.z > FLOOR + 2.0
                        && at.z < HALF - 2.0
                })
                .count()
        };

        let mut creases = slotted_cube();
        pour(&mut creases, ON_THE_FLOOR, Fill { stop_at_creases: Some(0.3), ..plain() });
        assert!(on_top(&creases) > 500, "with edges open the fill did not get round to the top");

        let mut edges = slotted_cube();
        pour(&mut edges, ON_THE_FLOOR, Fill { stop_at_edges: Some(0.3), ..plain() });
        assert!(on_a_wall(&edges) > 200, "with creases open the fill did not climb the wall");
        assert_eq!(on_top(&edges), 0, "with edges stopping it the fill got onto the top");
    }

    /// A fill that starts in a groove stays in the groove and runs its
    /// length: panel lining.
    #[test]
    fn a_fill_begun_in_a_crease_lines_the_crease() {
        let mut volume = slotted_cube();
        let lining = Fill { stop_at_creases: Some(0.3), ..plain() };
        let filled = pour(&mut volume, IN_THE_CORNER, lining);
        let painted: Vec<Vec3> = voxels(&volume)
            .into_iter()
            .filter(|(_, rgba)| *rgba == POURED)
            .map(|(at, _)| at)
            .collect();
        assert_eq!(painted.len(), filled.voxels);
        assert!(painted.len() > 100, "the line took only {} voxels", painted.len());
        for at in &painted {
            let from_the_line = Vec3::new(at.x + SLOT_HALF, 0.0, at.z - FLOOR).length();
            assert!(from_the_line < BAND + VOXEL, "{at} is {from_the_line} mm from the corner");
        }
        let ends = painted
            .iter()
            .map(|at| at.y)
            .fold((f32::MAX, f32::MIN), |(lo, hi), y| (lo.min(y), hi.max(y)));
        assert!(ends.0 < -HALF + 2.5 && ends.1 > HALF - 2.5, "the line ran only {ends:?}");
        // The other corner is the same kind of line and is not this line.
        assert!(painted.iter().all(|at| at.x < 0.0), "the fill jumped to the other corner");
    }

    /// A fill replaces the paint it started on and spreads through that
    /// paint only. Poured where the paint already is, it does nothing, and
    /// an eraser poured on what it laid strips that back, on the same rules.
    #[test]
    fn a_fill_spreads_through_the_paint_it_started_on_and_no_other() {
        const GREEN: Rgba = [30, 160, 40, 255];
        let mut volume = slotted_cube();
        volume.edit_paint(IVec3::splat(-40), IVec3::splat(40), |_, at, _, _| {
            if at.y < 0.0 { GREEN } else { BARE }
        });
        let before = voxels(&volume);
        let filled = pour(&mut volume, Vec3::new(-8.0, 6.0, HALF), plain());
        let after = voxels(&volume);
        let mut changed = 0;
        for ((at, was), (_, now)) in before.iter().zip(&after) {
            if at.y < 0.0 {
                assert_eq!(
                    (*was, *now),
                    (GREEN, GREEN),
                    "the fill crossed into another paint at {at}"
                );
            } else {
                assert_eq!((*was, *now), (BARE, POURED), "the fill missed {at}");
                changed += 1;
            }
        }
        assert_eq!(filled.voxels, changed);

        assert_eq!(pour(&mut volume, Vec3::new(-8.0, 6.0, HALF), plain()), Filled::NOTHING);
        let eraser = Pigment {
            colour: RED,
            opacity: 1.0,
            mode: crate::paint::stroke::Mode::Erase,
            ..Pigment::PLAIN
        };
        let stripped = volume.fill_colour(Vec3::new(-8.0, 6.0, HALF), eraser, 0, plain());
        assert_eq!(stripped.voxels, changed);
        assert!(voxels(&volume) == before);
    }

    /// The mask stops a fill, a protected seed fills nothing, and so does a
    /// seed that is not on the model at all.
    #[test]
    fn a_fill_respects_the_mask_and_needs_a_surface_to_start_on() {
        let mut volume = slotted_cube();
        volume.edit_mask(IVec3::splat(-40), IVec3::splat(40), |_, at, _| {
            if at.y < 0.0 { PROTECTED } else { 0 }
        });
        let filled = pour(&mut volume, Vec3::new(-8.0, 6.0, HALF), plain());
        assert!(filled.voxels > 5000);
        for (at, rgba) in voxels(&volume) {
            assert_eq!(rgba == POURED, at.y >= 0.0, "at {at}");
        }
        assert_eq!(pour(&mut volume, Vec3::new(-8.0, -6.0, HALF), plain()), Filled::ON_THE_MASK);
        assert_eq!(pour(&mut volume, Vec3::splat(40.0), plain()), Filled::NOTHING);
        assert_eq!(pour(&mut volume, Vec3::ZERO, plain()), Filled::NOTHING, "deep inside");
    }

    /// A smooth ball has no lines on it, so a fill asked to stop at lines
    /// takes all of it: the control for every "stops" above. A measure that
    /// saw lines in the lattice's own grain would leave it in patches.
    #[test]
    fn a_ball_has_no_lines_and_a_bounded_fill_takes_all_of_it() {
        let mut volume = Volume::new(VOXEL);
        volume.seed_sphere(Vec3::ZERO, 12.0);
        let bounded = Fill { stop_at_creases: Some(0.3), stop_at_edges: Some(0.3), ..plain() };
        let filled = pour(&mut volume, Vec3::new(0.0, 0.0, 12.0), bounded);
        assert_eq!(filled.ended, Ended::RanOut);
        let all = voxels(&volume);
        let bare = all.iter().filter(|(_, rgba)| *rgba != POURED).count();
        assert!(all.len() > 40_000, "the ball is only {} voxels", all.len());
        assert_eq!(bare, 0, "{bare} of {} voxels of a smooth ball were left bare", all.len());
        assert_eq!(filled.voxels, all.len());
    }

    /// The field is not touched, as by every paint operation.
    #[test]
    fn a_fill_never_moves_the_field() {
        let untouched = slotted_cube();
        let mut volume = slotted_cube();
        pour(
            &mut volume,
            ON_THE_FLOOR,
            Fill { stop_at_creases: Some(0.3), stop_at_edges: Some(0.3), ..plain() },
        );
        crate::testing::assert_same_field(&volume, &untouched, "a fill moved the field");
    }

    const RED: [u8; 3] = [200, 30, 20];

    fn paint(colour: [u8; 3], opacity: f32) -> Pigment {
        Pigment { colour, opacity, ..Pigment::PLAIN }
    }

    /// It spreads over paint like the paint it began on and stops at paint
    /// that is not, by as much as it is told is alike.
    #[test]
    fn a_fill_of_colour_spreads_over_paint_like_where_it_began() {
        const GREEN: Rgba = [30, 160, 40, 255];
        const BLUE: Rgba = [20, 40, 210, 255];
        let two = || {
            let mut volume = slotted_cube();
            volume.edit_paint(IVec3::splat(-40), IVec3::splat(40), |_, at, _, _| {
                if at.y < 0.0 { GREEN } else { BLUE }
            });
            volume
        };
        let from_green = Vec3::new(-8.0, -6.0, HALF);
        let mut volume = two();
        let filled = volume.fill_colour(from_green, paint(RED, 1.0), 10, plain());
        assert!(filled.voxels > 5000, "{filled:?}");
        for (at, rgba) in voxels(&volume) {
            let wanted = if at.y < 0.0 { [200, 30, 20, 255] } else { BLUE };
            assert_eq!(rgba, wanted, "at {at}");
        }
        // Told that anything is alike, it takes everything.
        let mut volume = two();
        volume.fill_colour(from_green, paint(RED, 1.0), 255, plain());
        assert!(voxels(&volume).iter().all(|(_, rgba)| *rgba == [200, 30, 20, 255]));

        // Across a shade that changes evenly, it goes as far as the shade
        // is alike and no further: a level a voxel along x, from 100.
        let mut volume = slotted_cube();
        volume.edit_paint(IVec3::splat(-40), IVec3::splat(40), |voxel, _, _, _| {
            [(100 + voxel.x) as u8, 50, 50, 255]
        });
        // From the slot's floor, where x is nothing.
        volume.fill_colour(ON_THE_FLOOR, paint(RED, 1.0), 6, plain());
        for (at, rgba) in voxels(&volume) {
            let along = (at.x / VOXEL).round() as i32;
            let wanted = if along.abs() <= 6 {
                [200, 30, 20, 255]
            } else {
                [(100 + along) as u8, 50, 50, 255]
            };
            assert_eq!(rgba, wanted, "at {at}");
        }
    }

    /// A fill of a finish runs over the finish it began on and stops at
    /// another at any tolerance short of the most: a finish is a category,
    /// and its code is no level to be near another's (issue 434). Told that
    /// anything is alike, it takes everything.
    #[test]
    fn a_fill_of_a_finish_stops_at_another_finish() {
        let two = || varnished_halves(Finish::Matte.coat(255), Finish::Satin.coat(255));
        let mut volume = two();
        let filled = volume.fill_colour(FROM_BELOW, GLOSS, 254, plain());
        assert!(filled.voxels > 5000, "{filled:?}");
        for (at, rgba) in voxels(&volume) {
            let wanted = if at.y < 0.0 { Finish::Gloss } else { Finish::Satin };
            assert_eq!(rgba, wanted.coat(255), "at {at}");
        }
        let mut volume = two();
        volume.fill_colour(FROM_BELOW, GLOSS, 255, plain());
        assert!(voxels(&volume).iter().all(|(_, rgba)| *rgba == Finish::Gloss.coat(255)));
    }

    /// However faint, a finish is still that finish: a fill begun on a faint
    /// matte stops at a satin as faint, though both are under the tolerance
    /// (the review of issue 434: at 32 over two finishes at 20, it ran
    /// over both).
    #[test]
    fn a_fill_of_a_faint_finish_stops_at_another_as_faint() {
        let mut volume = varnished_halves(Finish::Matte.coat(20), Finish::Satin.coat(20));
        let filled = volume.fill_colour(FROM_BELOW, GLOSS, 32, plain());
        assert!(filled.voxels > 5000, "{filled:?}");
        for (at, rgba) in voxels(&volume) {
            let wanted = if at.y < 0.0 { Finish::Gloss.coat(255) } else { Finish::Satin.coat(20) };
            assert_eq!(rgba, wanted, "at {at}");
        }
    }

    /// A fill begun on bare surface still runs over a finish too faint to
    /// be seen, the edge a spray leaves, so it leaves no rim of it.
    #[test]
    fn a_fill_from_bare_surface_runs_over_a_faint_finish() {
        let mut volume = varnished_halves(BARE, Finish::Matte.coat(20));
        volume.fill_colour(FROM_BELOW, GLOSS, 32, plain());
        for (at, rgba) in voxels(&volume) {
            assert_eq!(rgba, Finish::Gloss.coat(255), "at {at}");
        }
    }

    /// A whole coat of gloss varnish, as a fill lays it.
    const GLOSS: Pigment = Pigment { finish: Finish::Gloss, ..Pigment::PLAIN };

    /// A place on the lower half of `varnished_halves`.
    const FROM_BELOW: Vec3 = Vec3::new(-8.0, -6.0, HALF);

    /// `below` where y is under nothing and `above` elsewhere.
    fn paint_halves(volume: &mut Volume, below: Rgba, above: Rgba) {
        volume.edit_paint(IVec3::splat(-40), IVec3::splat(40), |_, at, _, _| {
            if at.y < 0.0 { below } else { above }
        });
    }

    /// The slotted cube in halves of two finishes, on a Varnish layer.
    fn varnished_halves(below: Rgba, above: Rgba) -> Volume {
        let mut volume = slotted_cube();
        volume.add_layer("Varnish", crate::paint::layers::Blend::Varnish).expect("room");
        paint_halves(&mut volume, below, above);
        volume
    }

    /// What it reaches takes the pigment as a stroke at full strength would
    /// lay it: by its opacity, in its mode, and less what the mask holds
    /// off. And it is one step of the undo history.
    #[test]
    fn a_fill_of_colour_lays_the_pigment_as_a_stroke_would() {
        use crate::paint::stroke::Mode;
        let mut volume = slotted_cube();
        volume.begin_stroke();
        let half = volume.fill_colour(ON_THE_TOP, paint(RED, 0.5), 0, plain());
        let edit = volume.end_stroke().expect("a fill that painted");
        assert!(half.voxels > 10_000);
        assert!(voxels(&volume).iter().all(|(_, rgba)| *rgba == [200, 30, 20, 128]));
        // A full coat of grey over that covers it, the red and the clay
        // the red left bare alike; an eraser takes all of it off again.
        let grey =
            Pigment { colour: [128, 128, 128], opacity: 1.0, mode: Mode::Paint, ..Pigment::PLAIN };
        volume.fill_colour(ON_THE_TOP, grey, 0, plain());
        assert!(voxels(&volume).iter().all(|(_, rgba)| *rgba == [128, 128, 128, 255]));
        let eraser = Pigment { colour: RED, opacity: 1.0, mode: Mode::Erase, ..Pigment::PLAIN };
        volume.fill_colour(ON_THE_TOP, eraser, 0, plain());
        assert!(
            voxels(&volume).iter().all(|(_, rgba)| *rgba == [0; 4]),
            "an eraser poured over everything left paint"
        );
        volume.apply_edit(edit);

        // Under a mask: nothing where it is protected wholly, and less where
        // it is protected less than that.
        let mut volume = slotted_cube();
        volume.edit_mask(IVec3::splat(-40), IVec3::splat(40), |_, at, _| {
            if at.x < -4.0 {
                PROTECTED
            } else if at.x < 4.0 {
                51
            } else {
                0
            }
        });
        volume.fill_colour(Vec3::new(8.0, 0.0, HALF), paint(RED, 1.0), 0, plain());
        let (mut held, mut part, mut free) = (0, 0, 0);
        for (at, rgba) in voxels(&volume) {
            if at.x < -4.0 {
                assert_eq!(rgba, [0; 4], "paint under the mask at {at}");
                held += 1;
            } else if at.x < 4.0 {
                assert_eq!(rgba, [200, 30, 20, 204], "a fifth protected at {at}");
                part += 1;
            } else {
                assert_eq!(rgba, [200, 30, 20, 255], "free at {at}");
                free += 1;
            }
        }
        assert!(held > 1000 && part > 1000 && free > 1000, "{held} {part} {free}");
    }

    /// Issue 431. A fill stops where the masked region begins, at half
    /// protection, and lays the share the mask leaves free up to there.
    /// Across a band masked at 49% and a second band, it goes on to the
    /// free clay beyond when the second is at 49% too, laying a little over
    /// half in both; when the second is at 50% or 60% it is a wall, and the
    /// fill lays the first band and stops at it. Poured inside a wall it
    /// lays nothing and says the mask is why.
    #[test]
    fn a_fill_runs_over_a_part_mask_and_lays_what_it_leaves_free() {
        const NEARLY_HALF: u8 = 125;
        const HALF_HELD: u8 = 128;
        const THREE_FIFTHS: u8 = 153;
        let protection = |at: Vec3, wall: u8| {
            if (0.0..4.0).contains(&at.x) {
                NEARLY_HALF
            } else if (-4.0..0.0).contains(&at.x) {
                wall
            } else {
                0
            }
        };
        let banded = |wall: u8| {
            let mut volume = slotted_cube();
            volume.edit_mask(IVec3::splat(-40), IVec3::splat(40), |_, at, _| protection(at, wall));
            volume
        };
        let red = paint(RED, 1.0);
        // Written out, not asked of `masked`, so that the test holds the line
        // where it is.
        for (wall, crossed) in [(NEARLY_HALF, true), (HALF_HELD, false), (THREE_FIFTHS, false)] {
            let mut volume = banded(wall);
            let filled = volume.fill_colour(Vec3::new(8.0, 0.0, HALF), red, 0, plain());
            let all = voxels(&volume);
            let (mut first, mut second, mut beyond) = (0, 0, 0);
            for (at, rgba) in &all {
                let wanted = if crossed || at.x >= 0.0 {
                    laid(BARE, red, Holds::Colour, free(protection(*at, wall)))
                } else {
                    BARE
                };
                assert_eq!(*rgba, wanted, "a wall at {wall}, at {at}");
                first += usize::from((0.0..4.0).contains(&at.x));
                second += usize::from((-4.0..0.0).contains(&at.x));
                beyond += usize::from(at.x < -4.0);
            }
            let laid_on = all.iter().filter(|(_, rgba)| *rgba != BARE).count();
            assert_eq!(filled.voxels, laid_on, "a wall at {wall}: {filled:?}");
            assert_eq!(filled.ended, Ended::RanOut, "a wall at {wall}");
            assert!(
                first > 1000 && second > 1000 && beyond > 1000,
                "{first} in the first band, {second} in the second, {beyond} beyond"
            );
            assert!(laid_on > first, "a wall at {wall} painted only {laid_on}");

            let mut volume = banded(wall);
            let inside = volume.fill_colour(Vec3::new(-2.0, 6.0, FLOOR), red, 0, plain());
            if crossed {
                assert_eq!(inside.voxels, all.len(), "poured inside a band at {wall}: {inside:?}");
            } else {
                assert_eq!(inside, Filled::ON_THE_MASK, "poured inside a wall at {wall}");
                assert!(volume.paint().is_empty(), "a wall at {wall} was painted");
            }
        }
    }

    /// A fill of colour that has nothing to do does nothing: off the
    /// model, under the mask (and says so), or where the pigment would
    /// change nothing.
    #[test]
    fn a_fill_of_colour_with_nothing_to_do_does_nothing() {
        let mut volume = slotted_cube();
        let red = paint(RED, 1.0);
        assert_eq!(volume.fill_colour(Vec3::splat(40.0), red, 0, plain()), Filled::NOTHING);
        assert_eq!(volume.fill_colour(Vec3::ZERO, red, 0, plain()), Filled::NOTHING);
        assert!(volume.paint().is_empty());
        volume.fill_colour(ON_THE_TOP, red, 0, plain());
        // Red over red changes nothing, and is not done.
        volume.begin_stroke();
        assert_eq!(volume.fill_colour(ON_THE_TOP, red, 0, plain()), Filled::NOTHING);
        assert!(volume.end_stroke().is_none());
        volume.mask_mut_unrecorded().write((ON_THE_TOP / VOXEL).round().as_ivec3(), PROTECTED);
        let blue = paint([20, 40, 210], 1.0);
        assert_eq!(volume.fill_colour(ON_THE_TOP, blue, 0, plain()), Filled::ON_THE_MASK);
    }
}
