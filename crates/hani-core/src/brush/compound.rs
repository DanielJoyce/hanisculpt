// SPDX-License-Identifier: AGPL-3.0-only

//! A brush as its settings: amounts of the few things a brush can do.
//!
//! The brush engine that came before this one (deleted in issue 428) made a
//! brush out of parts, and one of the parts was an operator chosen from a list: Draw, Clay, Smooth,
//! Inflate, Pinch, Flatten. A brush was exactly one of them, and Crease had
//! to be written as a seventh because it is Draw and Pinch at once.
//!
//! Looked at for what they do to the field, the list is five **actions**:
//!
//! * **push**: read the field from behind, along the stroke's normal, so
//!   the surface moves out (Draw);
//! * **inflate**: offset the level set, so the surface swells along its own
//!   normals (Inflate);
//! * **pinch**: read the field from further from the brush's axis, so the
//!   surface is drawn toward it, or with the sign turned, spread from it
//!   (Pinch);
//! * **smooth**: blend toward the mean of the neighbours (Smooth);
//! * **level**: blend toward a plane, the one under the brush or one held
//!   off it, filling up to it, cutting down to it, or both (Flatten, Clay).
//!
//! A [`Compound`] is an amount of each, with a size, a strength and a tip.
//! The two that read the field from somewhere else add, as displacements,
//! into one read. Then the offset, then the blend toward the plane, and the
//! smoothing last, of what the others have made of the voxel: every brush
//! in that order, with build-up on and off (the maintainer, 2026-12-13:
//! "Smooth for every brush should be the last step. So each brush should
//! follow the same order of operations"). One kernel, and a crease is
//! `push -0.6, pinch 1` with nothing written for it.
//!
//! # The classic brushes are the oracle
//!
//! A compound of one action at full amount does what the classic kernel of
//! that name does **to the bit**: the field, how each brick is stored, and
//! the undo entry. `one_action_is_the_classic_brush_of_that_name` holds it
//! to the classic [`super::Brush`], over cases that have every three of
//! falloff, pattern, direction, pressure, masking and brush in them.
//! That is why the arithmetic below is written the way it is, with each
//! amount multiplied in last (a multiplication by one is exact) and each
//! action skipped outright when its amount is nothing (an addition of
//! nothing is exact too, but a read that is not made is cheaper).
//!
//! # What the invert key reverses
//!
//! What the brush BUILDS: the push, the inflation, and which side of its
//! plane a levelling brush fills. It reverses the pinch only when pinch is
//! all the brush does, which is what Pinch has always done with it, and
//! leaves the pinch of a crease a pinch, which is what Crease has always
//! done.

use std::sync::Arc;

use contracts::{debug_ensures, debug_requires};
use glam::Vec3;

mod layer;

pub use layer::{LAYER_DEPTH, LAYER_STAMPS, Layer, MOST_OFFSET_VOXELS};

use super::alpha::Alpha;
use super::reach::{Further, Touch};
use super::skip::{Alone, Plane, Skipping, Stamped};
use super::{
    BrushDirection, BrushKind, BrushScratch, CLAY_OFFSET, FalloffCurve, Flip, MAX_STAMP_VOXELS,
    PINCH_PULL_VOXELS, STAMP_FRACTION_OF_RADIUS, Stamp, Symmetry, admit,
};
use crate::brick::{INSIDE, OUTSIDE};
use crate::pattern::Pattern;
use crate::volume::{BrickPreview, Volume};

/// How far a crease cuts at full weight, as a share of what Draw moves.
/// Less than one, so that a groove is cut over a few stamps and can be
/// stopped part way, and so that the cut and the pinch together stay inside
/// the reach a stamp declares.
pub const CREASE_DEPTH: f32 = 0.6;

/// How far a crease cuts as a share of a full push: [`CREASE_DEPTH`],
/// inward.
pub const CREASE_PUSH: f32 = -CREASE_DEPTH;

/// How far a gather reads from beyond where a voxel is, as a share of the
/// voxel's distance from the stroke's line, at full strength and full
/// weight.
///
/// **A share of the distance, and that is the whole of what makes it a
/// pinch.** Upstream's pinch reads from a fixed step away, however near
/// the axis the voxel is. A voxel beside the axis then reads from most of
/// a voxel off, and the top of a ridge under the brush is either smeared
/// flat (reading from nearer) or lost (reading from further). A step that
/// is a share of the distance is nothing ON the line and grows away from
/// it, which is a squeeze of everything toward the line: a ridge is
/// narrower by that share at each stamp, and its top, on the line, is
/// where it was.
pub const GATHER: f32 = 0.2;

/// The most a gather's share may be at one voxel, whatever the strength:
/// less than all of the distance, so that a spread never reads from the
/// other side of the line.
pub(super) const MOST_GATHER: f32 = 0.5;

/// How far from where a voxel is a gather reads at most, in voxels: `share`
/// of its distance from the line, which is at most `radius` voxels, and no
/// further than `most`. It is not `share` of `most`: a light gather under a
/// large brush reads as far as a hard one does.
pub(super) fn gather_reach(radius: f32, share: f32, most: f32) -> f32 {
    (radius * share.min(MOST_GATHER)).min(most)
}

/// The most of the middle of a stroke that may be flat. Less than all of
/// it, so that a brush always has a rim that tapers and never a wall.
pub const MOST_PLATEAU: f32 = 0.95;

/// Which way a levelling brush moves the surface to its plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Side {
    /// Up to it and down to it: Flatten.
    #[default]
    Both,
    /// Up to it only, so that material is added and none is taken: Clay.
    Fill,
    /// Down to it only, so that what stands proud is taken off and nothing
    /// is filled: a scraper.
    Cut,
}

impl Side {
    pub const ALL: [Side; 3] = [Side::Both, Side::Fill, Side::Cut];

    pub fn label(self) -> &'static str {
        match self {
            Side::Both => "Both",
            Side::Fill => "Fill",
            Side::Cut => "Cut",
        }
    }
}

/// What a brush does to the surface, as an amount of each thing a brush
/// can do. Nothing of all of them is a brush that does nothing.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Actions {
    /// Move the surface out along the stroke's normal, -1..=1. Negative
    /// moves it in.
    pub push: f32,
    /// Swell the surface along its own normals, -1..=1. Negative shrinks.
    pub inflate: f32,
    /// Upstream's pinch, -1..=1: read the field from nearer the brush's
    /// axis by a fixed step, or with a negative amount from further off.
    /// Named for what upstream calls it and not for what it does to a
    /// ridge under the brush, which is to keep its top and make it
    /// broader and steeper sided; negative, it wears the ridge away. See
    /// [`Actions::gather`], which is the pinch a ridge is narrowed by.
    pub pinch: f32,
    /// Gather the surface toward the stroke's line, -1..=1: a ridge under
    /// the brush is narrower and as tall. Negative spreads it from the
    /// line: wider, and as tall. See [`GATHER`].
    pub gather: f32,
    /// Blend toward the mean of the neighbours, 0..=1.
    pub smooth: f32,
    /// Blend toward the plane, 0..=1.
    pub level: f32,
    /// How far off the surface the plane is held, in radii of the brush,
    /// -1..=1. Positive is proud of it, which is where clay builds to.
    pub plane: f32,
    pub side: Side,
}

impl Actions {
    /// These amounts brought to what a brush can be: each within its range,
    /// anything that is not a number taken as nothing, and the push and the
    /// inflation together no more than one stamp may move the surface.
    ///
    /// The last is the brush's own rule ([`MAX_STAMP_VOXELS`]): a
    /// stamp moves the surface by at most a voxel, because stamps overlap
    /// and what each does compounds. Two actions that each move it a voxel
    /// would be two voxels.
    #[debug_ensures(ret.is_legal(), "what is made legal is legal")]
    pub fn legal(self) -> Self {
        let number = |amount: f32| if amount.is_finite() { amount } else { 0.0 };
        let mut push = number(self.push).clamp(-1.0, 1.0);
        let mut inflate = number(self.inflate).clamp(-1.0, 1.0);
        let moved = push.abs() + inflate.abs();
        if moved > 1.0 {
            push /= moved;
            inflate /= moved;
            // A division is not exact, and the sum of two that should come
            // to one may come to a hair over it.
            if push.abs() + inflate.abs() > 1.0 {
                inflate = inflate.signum() * (1.0 - push.abs());
            }
        }
        Self {
            push,
            inflate,
            pinch: number(self.pinch).clamp(-1.0, 1.0),
            gather: number(self.gather).clamp(-1.0, 1.0),
            smooth: number(self.smooth).clamp(0.0, 1.0),
            level: number(self.level).clamp(0.0, 1.0),
            plane: number(self.plane).clamp(-1.0, 1.0),
            side: self.side,
        }
    }

    /// Whether these amounts are ones [`Actions::legal`] would leave alone.
    pub fn is_legal(&self) -> bool {
        (-1.0..=1.0).contains(&self.push)
            && (-1.0..=1.0).contains(&self.inflate)
            && self.push.abs() + self.inflate.abs() <= 1.0
            && (-1.0..=1.0).contains(&self.pinch)
            && (-1.0..=1.0).contains(&self.gather)
            && (0.0..=1.0).contains(&self.smooth)
            && (0.0..=1.0).contains(&self.level)
            && (-1.0..=1.0).contains(&self.plane)
    }

    /// Whether the brush does nothing at all.
    pub fn is_nothing(&self) -> bool {
        self.push == 0.0
            && self.inflate == 0.0
            && self.pinch == 0.0
            && self.gather == 0.0
            && self.smooth == 0.0
            && self.level == 0.0
    }

    /// Which ends of the band a stamp of these amounts leaves alone, laid
    /// in `direction` (`brush/skip.rs`). A blend toward a plane varies
    /// across a brick, so nothing is said of one. An offset lands back on
    /// the clamp it started at only in the direction the clamp already
    /// holds. A read of a constant from anywhere, and the mean of six equal
    /// values, are that constant.
    pub(super) fn alone(self, direction: BrushDirection) -> Alone {
        // Which way the offset goes, with the amount's own sign.
        let inflating = match direction {
            BrushDirection::Add => self.inflate,
            BrushDirection::Subtract => -self.inflate,
        };
        let unlevelled = self.level == 0.0;
        Alone { inside: unlevelled && inflating >= 0.0, outside: unlevelled && inflating <= 0.0 }
    }

    /// Whether these amounts do nothing but smooth, if that: what lets a
    /// stamp's copy of the field serve the next (`brush/reach.rs`).
    pub(super) fn only_smooths(self) -> bool {
        // Every field named, so that a new action is asked here.
        let Actions { push, inflate, pinch, gather, smooth: _, level, plane: _, side: _ } = self;
        push == 0.0 && inflate == 0.0 && pinch == 0.0 && gather == 0.0 && level == 0.0
    }

    /// Whether these amounts do nothing but blend toward the plane, if
    /// that: what lets a brick wholly beyond the plane be left out
    /// (`brush/skip.rs`).
    pub(super) fn only_levels(self) -> bool {
        self.push == 0.0
            && self.inflate == 0.0
            && self.pinch == 0.0
            && self.gather == 0.0
            && self.smooth == 0.0
    }

    /// Whether a pinch or a gather is all these amounts do. Only then does
    /// the invert key turn one round, into a spread: see the module
    /// documentation.
    pub(super) fn only_pinches(self) -> bool {
        self.push == 0.0 && self.inflate == 0.0 && self.smooth == 0.0 && self.level == 0.0
    }

    /// Whether a stroke of these amounts laid the other way does anything
    /// else: whether the invert key turns the brush round. As the kernel
    /// reads the direction, action by action, and the one place that says
    /// so: `the_invert_key_turns_what_says_it_turns` holds it to that.
    pub fn is_directional(self) -> bool {
        // Every field named, so that a new action is asked here.
        let Actions { push, inflate, pinch, gather, smooth: _, level, plane, side } = self;
        push != 0.0
            || inflate != 0.0
            || ((pinch != 0.0 || gather != 0.0) && self.only_pinches())
            || (level != 0.0 && (plane != 0.0 || side != Side::Both))
    }

    /// What the classic brush of this kind does, or nothing for the two
    /// that are not brushes on the field: Move, which drags the surface
    /// with the pointer, and Paint, which writes no distances at all.
    pub fn of(kind: BrushKind) -> Option<Actions> {
        match kind {
            BrushKind::Draw => Some(Actions::DRAW),
            BrushKind::Clay => Some(Actions::CLAY),
            BrushKind::Smooth => Some(Actions::SMOOTH),
            BrushKind::Inflate => Some(Actions::INFLATE),
            BrushKind::Pinch => Some(Actions::PINCH),
            BrushKind::Flatten => Some(Actions::FLATTEN),
            BrushKind::Move | BrushKind::Paint => None,
        }
    }

    /// The classic brush these amounts are nearest to: the one whose key
    /// and whose remembered strength a brush made of them goes by. Whether
    /// the invert key turns it round is not the family's to say: a pinch
    /// that also smooths is of Pinch's family and has no opposite
    /// ([`Actions::is_directional`]).
    #[debug_ensures(Actions::of(ret).is_some(), "a family is a brush on the field")]
    pub fn family(&self) -> BrushKind {
        if self.push != 0.0 {
            BrushKind::Draw
        } else if self.inflate != 0.0 {
            BrushKind::Inflate
        } else if self.pinch != 0.0 || self.gather != 0.0 {
            BrushKind::Pinch
        } else if self.level == 0.0 {
            BrushKind::Smooth
        } else if self.side == Side::Both && self.plane == 0.0 {
            BrushKind::Flatten
        } else {
            BrushKind::Clay
        }
    }

    /// What Draw does: push.
    pub const DRAW: Actions = Actions { push: 1.0, ..Actions::NOTHING };
    /// What Inflate does.
    pub const INFLATE: Actions = Actions { inflate: 1.0, ..Actions::NOTHING };
    /// What Pinch does.
    pub const PINCH: Actions = Actions { pinch: 1.0, ..Actions::NOTHING };
    /// A true pinch: gather the surface toward the stroke's line.
    pub const GATHER: Actions = Actions { gather: 1.0, ..Actions::NOTHING };
    /// What Smooth does.
    pub const SMOOTH: Actions = Actions { smooth: 1.0, ..Actions::NOTHING };
    /// What Flatten does: level to the plane under the brush.
    pub const FLATTEN: Actions = Actions { level: 1.0, ..Actions::NOTHING };
    /// What Clay does: fill up to a plane held proud of the surface.
    pub const CLAY: Actions =
        Actions { level: 1.0, plane: CLAY_OFFSET, side: Side::Fill, ..Actions::NOTHING };
    /// What Crease does: cut in and pinch shut.
    pub const CREASE: Actions = Actions { push: CREASE_PUSH, pinch: 1.0, ..Actions::NOTHING };

    const NOTHING: Actions = Actions {
        push: 0.0,
        inflate: 0.0,
        pinch: 0.0,
        gather: 0.0,
        smooth: 0.0,
        level: 0.0,
        plane: 0.0,
        side: Side::Both,
    };
}

/// The shape of a stroke's cross-section, from its middle to its rim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shape {
    /// No slope at the middle or the rim. [`FalloffCurve::Smooth`].
    #[default]
    Smooth,
    /// A straight side: a cone. [`FalloffCurve::Linear`].
    Linear,
    /// Gathered at the middle: a spike. [`FalloffCurve::Sharp`].
    Sharp,
    /// Broad, with a quick roll off at the rim. [`FalloffCurve::Wide`].
    Wide,
    /// A dome: the cross-section of a ball, upright at the rim.
    Round,
}

impl Shape {
    pub const ALL: [Shape; 5] =
        [Shape::Smooth, Shape::Linear, Shape::Sharp, Shape::Wide, Shape::Round];

    pub fn label(self) -> &'static str {
        match self {
            Shape::Smooth => "Smooth",
            Shape::Linear => "Linear",
            Shape::Sharp => "Sharp",
            Shape::Wide => "Wide",
            Shape::Round => "Round",
        }
    }

    /// The falloff curve this shape is, or nothing for the one shape no
    /// curve of upstream's has.
    pub fn curve(self) -> Option<FalloffCurve> {
        match self {
            Shape::Smooth => Some(FalloffCurve::Smooth),
            Shape::Linear => Some(FalloffCurve::Linear),
            Shape::Sharp => Some(FalloffCurve::Sharp),
            Shape::Wide => Some(FalloffCurve::Wide),
            Shape::Round => None,
        }
    }

    /// The shape a falloff curve is.
    pub fn of(curve: FalloffCurve) -> Self {
        match curve {
            FalloffCurve::Smooth => Shape::Smooth,
            FalloffCurve::Linear => Shape::Linear,
            FalloffCurve::Sharp => Shape::Sharp,
            FalloffCurve::Wide => Shape::Wide,
        }
    }
}

/// The cross-section of a stroke: a shape, and how much of the middle is
/// flat before the shape begins.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Profile {
    pub shape: Shape,
    /// The share of the radius that is flat, 0..=[`MOST_PLATEAU`]. The
    /// shape runs from there to the rim.
    pub plateau: f32,
}

impl Profile {
    /// The profile a falloff curve is: its shape and no plateau.
    pub fn of(curve: FalloffCurve) -> Self {
        Self { shape: Shape::of(curve), plateau: 0.0 }
    }

    /// The weight at a distance from the middle, as a share of the radius:
    /// 1 on the plateau, falling to 0 at the rim.
    ///
    /// With no plateau the four shapes upstream has are upstream's curves,
    /// to the bit: the distance is handed to the curve as it came.
    #[inline]
    #[debug_ensures((0.0..=1.0).contains(&ret) || distance.is_nan(), "a weight is a share")]
    pub fn weight(self, distance: f32) -> f32 {
        self.slope().weight(distance)
    }

    /// Steepest the weight changes between two places `apart`, as a share of
    /// the radius: the change over the distance. With `apart` nought it is the
    /// slope itself, which the dome has no end to at its rim.
    ///
    /// Only a displacement spread over the profile needs it
    /// ([`MoveStroke`](super::MoveStroke)), which folds where it changes faster
    /// than the distance.
    #[debug_requires(apart >= 0.0, "a distance")]
    #[debug_ensures(ret > 0.0, "a profile falls somewhere")]
    pub fn max_slope(self, apart: f32) -> f32 {
        let Slope { shape, steepness, .. } = self.slope();
        // The same distance as a share of what the plateau leaves.
        let share = apart * steepness;
        let own = match shape.curve() {
            Some(curve) => curve.max_slope(),
            // From one place on the dome to the rim, where it is steepest.
            None if share < 1.0 => ((2.0 - share) / share).sqrt(),
            None => 1.0 / share,
        };
        // No two weights are further apart than one and nought.
        (own * steepness).min(1.0 / apart)
    }

    /// This profile made ready for a stamp: the plateau brought into its
    /// range and the division it implies done, once and not at every voxel.
    #[inline]
    pub(crate) fn slope(self) -> Slope {
        let plateau =
            if self.plateau.is_finite() { self.plateau.clamp(0.0, MOST_PLATEAU) } else { 0.0 };
        Slope { shape: self.shape, plateau, steepness: 1.0 / (1.0 - plateau) }
    }
}

/// A [`Profile`] with its arithmetic done. A stamp asks the weight of every
/// voxel in its box, and asked the plain way (bring the plateau into range,
/// divide, choose) it was a third of what a stamp cost: measured.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Slope {
    pub(super) shape: Shape,
    pub(super) plateau: f32,
    /// One over what is left of the radius past the plateau.
    pub(super) steepness: f32,
}

impl Default for Slope {
    fn default() -> Self {
        Profile::default().slope()
    }
}

impl Slope {
    /// With no plateau this is the distance as it came, to the bit: nothing
    /// taken from it and one multiplied into it.
    #[inline(always)]
    pub(crate) fn weight(&self, distance: f32) -> f32 {
        let along = ((distance - self.plateau) * self.steepness).max(0.0);
        match self.shape {
            Shape::Smooth => FalloffCurve::Smooth.weight(along),
            Shape::Linear => FalloffCurve::Linear.weight(along),
            Shape::Sharp => FalloffCurve::Sharp.weight(along),
            Shape::Wide => FalloffCurve::Wide.weight(along),
            Shape::Round => {
                let along = along.min(1.0);
                (1.0 - along * along).sqrt()
            }
        }
    }
}

/// A brush as its settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Compound {
    pub actions: Actions,
    /// Radius of influence in world units.
    pub radius: f32,
    /// How hard one stamp bites. Per stamp and not per stroke.
    pub strength: f32,
    pub profile: Profile,
    pub pattern: Pattern,
}

impl Compound {
    /// Apply one stamp, plus its mirrors when symmetry is on. `tip` is an
    /// image across the brush, or nothing for a plain one.
    pub fn apply_symmetric(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        tip: Option<&Alpha>,
        symmetry: Symmetry,
        centre: Vec3,
        scratch: &mut BrushScratch,
    ) {
        self.apply_symmetric_where(volume, stamp, tip, symmetry, centre, scratch, Skipping::On);
    }

    /// [`Compound::apply_symmetric`], with the option of visiting every
    /// brick of each box whether it can change or not, as
    /// [`super::Brush::apply_symmetric_where`] has. Nothing outside the
    /// tests asks for [`Skipping::Off`].
    #[allow(clippy::too_many_arguments)]
    pub(in crate::brush) fn apply_symmetric_where(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        tip: Option<&Alpha>,
        symmetry: Symmetry,
        centre: Vec3,
        scratch: &mut BrushScratch,
        skipping: Skipping,
    ) {
        for twin in symmetry.twins(centre).stamps(stamp) {
            self.apply_where(volume, &twin, tip, scratch, skipping);
        }
    }

    /// Apply one stamp.
    ///
    /// Which of the actions the brush has is looked at here, once, and the
    /// stamp is run by the loop compiled for exactly those, so that the
    /// choice costs one jump a stamp and nothing a voxel. Written the plain
    /// way first, with each action asked about at each voxel, a stamp of one
    /// action cost from a quarter to nine tenths more than the classic
    /// kernel of that action.
    pub fn apply(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        tip: Option<&Alpha>,
        scratch: &mut BrushScratch,
    ) {
        self.apply_where(volume, stamp, tip, scratch, Skipping::On);
    }

    /// [`Compound::apply`], with the option of visiting every brick of the
    /// box whether it can change or not.
    #[debug_requires(self.actions.is_legal(), "a brush's amounts are within what a brush can be")]
    fn apply_where(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        tip: Option<&Alpha>,
        scratch: &mut BrushScratch,
        skipping: Skipping,
    ) {
        let actions = self.actions;
        let has = (
            actions.push != 0.0 || actions.pinch != 0.0 || actions.gather != 0.0,
            actions.inflate != 0.0,
            actions.smooth != 0.0,
            actions.level != 0.0,
        );
        // Thirty-two loops: one for each set of actions a brush can have,
        // with an image across its tip and without.
        macro_rules! run {
            ($($warps:literal $inflates:literal $smooths:literal $levels:literal,)*) => {
                match (has, tip.is_some()) {
                    $((($warps, $inflates, $smooths, $levels), false) => self
                        .run::<$warps, $inflates, $smooths, $levels, false>(
                            volume, stamp, tip, scratch, skipping,
                        ),
                    (($warps, $inflates, $smooths, $levels), true) => self
                        .run::<$warps, $inflates, $smooths, $levels, true>(
                            volume, stamp, tip, scratch, skipping,
                        ),)*
                }
            };
        }
        run! {
            false false false false, false false false true,
            false false true false, false false true true,
            false true false false, false true false true,
            false true true false, false true true true,
            true false false false, true false false true,
            true false true false, true false true true,
            true true false false, true true false true,
            true true true false, true true true true,
        }
    }

    /// One stamp, by the loop for a brush that has these actions and no
    /// others: `WARPS` for a push or a pinch, which are one read, one each
    /// for the other three, and `TIPPED` for an image across the tip.
    ///
    /// The structure is [`super::Brush::stamp`]'s, step for step, and
    /// where one action is all the brush does the arithmetic is that
    /// kernel's arithmetic in its order.
    fn run<
        const WARPS: bool,
        const INFLATES: bool,
        const SMOOTHS: bool,
        const LEVELS: bool,
        const TIPPED: bool,
    >(
        &self,
        volume: &mut Volume,
        stamp: &Stamp,
        tip: Option<&Alpha>,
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
        // A brush that does nothing but smooth is Smooth, and its stamps are
        // kept as Smooth's are. Any other has a frame's kept stamps' wider
        // move made first. See `brush/reach/frame.rs`.
        let only_smooths = SMOOTHS && actions.only_smooths();
        scratch.begin_stamp(volume, stamp, only_smooths);

        let voxel_size = volume.voxel_size();
        let radius = self.radius;
        let inverse_radius = 1.0 / radius;
        let gain = super::gain(self.strength, stamp.pressure);
        let displacement = (radius / voxel_size * STAMP_FRACTION_OF_RADIUS).min(MAX_STAMP_VOXELS);
        let direction = stamp.direction;
        let normal = stamp.normal;
        let centre = stamp.centre;

        // What each action needs of the stamp. The two that read the field
        // from somewhere else, and the one that reads its neighbours, need a
        // copy of it; the other two write from the voxel's own value.
        let reads = WARPS || SMOOTHS;
        // Which way the stroke is going, laid into the surface: what a
        // gather draws toward the line of. Nothing for a stamp that has
        // not travelled.
        let along = {
            let lying = stamp.tangent - normal * stamp.tangent.dot(normal);
            lying.try_normalize()
        };
        // Pinch turns into spread under the invert key only when it is all
        // the brush does. See the module documentation.
        let pinch_turn = match direction {
            BrushDirection::Subtract if actions.only_pinches() => -1.0,
            _ => 1.0,
        };
        // The plane: under the brush, or held off it along the normal, on
        // the side the brush is building toward, as far as the strength
        // says and no further than a stamp may move the surface. See
        // `brush/build_up.rs`.
        let plane_point = if actions.plane != 0.0 {
            let held = super::build_up::plane_height(radius, actions.plane, gain, voxel_size);
            centre + normal * (held * direction.outward_sign())
        } else {
            centre
        };

        // Two boxes: the one written is the brush's own reach, the one read
        // is that grown by however far the warps read from.
        let gathered = gather_reach(
            radius / voxel_size,
            GATHER * gain * actions.gather.abs(),
            PINCH_PULL_VOXELS,
        );
        let reach_voxels = gain
            * (actions.push.abs() * displacement + actions.pinch.abs() * PINCH_PULL_VOXELS)
            + gathered;
        let reach = reach_voxels * voxel_size;
        let extent = Vec3::splat(radius);
        let (lo, hi) = volume.voxel_bounds(centre - extent, centre + extent);
        let read_extent = extent + Vec3::splat(reach);
        let (read_lo, read_hi) = volume.voxel_bounds(centre - read_extent, centre + read_extent);
        let pattern = self.pattern.prepare(voxel_size, stamp);
        let slope = self.profile.slope();
        let frame = Frame::of(stamp);

        // A brush that smooths reaches further than its six neighbours, as
        // far as its size says, and lays its amount of smoothing of it: kept
        // for its frame's end where that is all it does, and in the stamp
        // where it does more. See `brush/reach.rs`.
        let copies = &mut scratch.reach;
        let (further, kept) = if only_smooths {
            copies.defer(
                volume,
                Touch {
                    centre,
                    radius,
                    gain: gain * actions.smooth,
                    most: displacement,
                    slope,
                    pattern,
                    tip: tip.map(|image| Tip { frame, image: Arc::new(image.clone()) }),
                },
            );
            (None, Some(copies))
        } else if SMOOTHS {
            let amount = gain * actions.smooth;
            (Further::of(volume, centre, radius, amount, displacement, copies), None)
        } else {
            (None, None)
        };
        let further = further.as_ref();
        let read_voxels = (reach / voxel_size).ceil() as i32 + 1;

        // Which bricks of the box can change at all. Each action's own
        // answer, as the classic kernel of that action gives it, and the
        // brush's answer is the most cautious of them: a different verdict
        // is a different undo entry even where the field agrees. See
        // `brush/skip.rs`.
        let verdict = Stamped {
            skipping,
            voxel_size,
            ends: [centre, centre],
            reach: radius,
            alone: actions.alone(direction),
            plane: actions.only_levels().then_some(Plane { point: plane_point, normal }),
            layer: false,
        };
        let decide = |preview: &BrickPreview| verdict.of(preview);

        let radius_squared = radius * radius;

        // What `decide` says of a brick that holds one value, said of a
        // voxel. See `volume/settled.rs`.
        let settled = verdict.settled();

        // Planned first, so that what is copied is what the stamp can read.
        let planned = volume.plan_edit(lo, hi, read_voxels, true, decide);
        if reads {
            volume.snapshot_for(&planned, read_lo, read_hi, read_voxels, &mut scratch.region);
        }
        let region = &scratch.region;

        // The same arithmetic a run of voxels at a time, where the brush
        // can be done that way: with no pattern and no picture across its
        // tip. See `brush/runs.rs`.
        let run = (!TIPPED && pattern.is_off() && !crate::volume::shortcuts_off()).then_some(
            super::runs::Kernel {
                centre,
                radius_squared,
                inverse_radius,
                slope,
                gain,
                displacement,
                direction,
                normal,
                actions,
                pinch_turn,
                along,
                plane_point,
                region,
                further,
            },
        );

        let edit = super::runs::Edit {
            run,
            voxel: move |voxel: glam::IVec3, position: Vec3, value: f32, free: f32| {
                let offset = position - centre;
                if offset.length_squared() >= radius_squared {
                    return value;
                }
                let distance = offset.length() * inverse_radius;
                let shaped = slope.weight(distance) * gain;
                if shaped <= 0.0 {
                    return value;
                }
                // The tip's factors. Each stays in 0..=1, so the product
                // does.
                let mut patterned = shaped * pattern.weight(position);
                if TIPPED && let Some(image) = tip {
                    patterned *= frame.height(image, offset, inverse_radius);
                }
                if patterned <= 0.0 || free <= 0.0 {
                    return value;
                }
                let weight = patterned * free;
                let mut held = value;

                // The reads from somewhere else, as one read. Each amount
                // is multiplied in last: by one, that is exact.
                if WARPS {
                    let mut from = position;
                    let mut read = false;
                    if actions.push != 0.0 {
                        let shift = normal
                            * (weight
                                * displacement
                                * voxel_size
                                * direction.outward_sign()
                                * actions.push);
                        from -= shift;
                        read = true;
                    }
                    if actions.pinch != 0.0 {
                        let to_centre = centre - position;
                        // Along the surface only, or pinch quietly doubles
                        // as inflate.
                        let lateral = to_centre - normal * to_centre.dot(normal);
                        // On the axis there is nowhere to be drawn toward.
                        if let Some(to_axis) = lateral.try_normalize() {
                            let pull = to_axis
                                * (weight
                                    * PINCH_PULL_VOXELS
                                    * voxel_size
                                    * pinch_turn
                                    * actions.pinch);
                            from += pull;
                            read = true;
                        }
                    }
                    if actions.gather != 0.0 {
                        // How far the voxel is from the stroke's line,
                        // along the surface: from the line where the
                        // stroke has a way it is going, and from the
                        // brush's axis where it has not yet.
                        let from_centre = position - centre;
                        let mut off = from_centre - normal * from_centre.dot(normal);
                        if let Some(along) = along {
                            off -= along * off.dot(along);
                        }
                        // Read from further off the line by a share of how
                        // far off it the voxel is, which is what narrows
                        // whatever is there and leaves what is ON the line
                        // where it was: see `GATHER`. Spreading reads from
                        // nearer the line by the same share, and a share
                        // of less than all of it cannot cross the line.
                        let share = (GATHER * weight * pinch_turn * actions.gather)
                            .clamp(-MOST_GATHER, MOST_GATHER);
                        let step = off * share;
                        let most = PINCH_PULL_VOXELS * voxel_size;
                        from += step.clamp_length_max(most);
                        read = true;
                    }
                    if read {
                        // Or the read is off the edge of the copy.
                        debug_assert!(
                            from.distance(position) <= reach * 1.001 + voxel_size * 1.0e-3,
                            "a read {} off, of a reach of {reach}",
                            from.distance(position)
                        );
                        held = region.sample(from / voxel_size);
                    }
                }

                // The offset of the level set.
                if INFLATES {
                    held += direction.field_sign() * weight * displacement * actions.inflate;
                }

                // Toward the plane. The mask is let in after the blend and
                // not folded into its weight, as Flatten and Clay have it:
                // see `admit`.
                if LEVELS {
                    let plane = (position - plane_point).dot(normal) / voxel_size;
                    let blended = held + (plane - held) * (patterned * actions.level);
                    // Only the half of the blend that moves material the
                    // way this side of the brush moves it.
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

                // Toward the mean of the neighbours, last: of whatever
                // the brush's other actions have made of the voxel. Every
                // brush in this order, at the maintainer's word on
                // 2026-12-13: "Smooth for every brush should be the last
                // step. So each brush should follow the same order of
                // operations." It came before the blend toward the plane
                // until then.
                if SMOOTHS {
                    match &further {
                        // Reaching further, the mask let in after the
                        // band's clamp. See `brush/reach.rs`.
                        Some(further) => {
                            held = further.write(
                                region,
                                voxel,
                                value,
                                held,
                                patterned * actions.smooth,
                                free,
                            );
                        }
                        None => {
                            let average = region.neighbour_average(voxel);
                            held += (average - held) * (weight * actions.smooth);
                        }
                    }
                }
                held
            },
        };
        match kept {
            Some(copies) => copies.beside_the_ways(|| volume.write_planned(planned, settled, edit)),
            None => volume.write_planned(planned, settled, edit),
        }
        // The kept copy may serve the next stamp, if the stamp did nothing
        // but smooth toward it. See `brush/reach.rs`. A stamp that also
        // moved the field another way left it behind the field: a brush that
        // smoothed and inflated, served its copy, smoothed toward the form
        // before the inflate, by up to 0.66 voxels against a fresh scratch's
        // (issue 272, `reach/door_tests.rs`).
        scratch.end_stamp(volume, only_smooths);
    }
}

/// The image across a stamp's tip, for a stamp kept past its own writing
/// (`brush/reach/frame.rs`). The image is the stamp's own copy: a megabyte
/// at most ([`super::alpha::MAX_ALPHA_SIZE`]).
#[derive(Debug, Clone)]
pub(super) struct Tip {
    frame: Frame,
    image: Arc<Alpha>,
}

impl Tip {
    /// The image's height over a point `offset` from the stamp's centre.
    pub(super) fn height(&self, offset: Vec3, inverse_radius: f32) -> f32 {
        self.frame.height(&self.image, offset, inverse_radius)
    }
}

/// Where a point of a stamp is across its tip: along the stroke and across
/// it, on the surface.
#[derive(Debug, Clone, Copy)]
struct Frame {
    along: Vec3,
    across: Vec3,
}

impl Frame {
    /// Of a stamp a symmetry carried, the frame of the stroke's own stamp,
    /// carried by the same copy ([`Stamp::twin`]), as
    /// [`crate::pattern::Pattern::prepare`] reads a pattern: so that each
    /// copy lays the mirror or turned image of the picture. Made afresh from
    /// the copy's own normal and tangent it is not that: a reflection turns
    /// a cross product over, and the direction taken for a stamp that has
    /// not travelled is not the image of the one the stroke's stamp takes
    /// (issue 593).
    fn of(stamp: &Stamp) -> Self {
        if stamp.twin == Flip::IDENTITY {
            return Self::across(stamp.normal, stamp.tangent);
        }
        let back = stamp.twin.inverse();
        let own = Self::across(back.direction(stamp.normal), back.direction(stamp.tangent));
        Self { along: stamp.twin.direction(own.along), across: stamp.twin.direction(own.across) }
    }

    /// Across a surface facing `normal`, for a stroke going along `tangent`.
    fn across(normal: Vec3, tangent: Vec3) -> Self {
        let out = normal.normalize_or(Vec3::Z);
        // The stroke's direction, laid into the surface. A stamp that has
        // not travelled has none: then any direction across the surface
        // does, and the same one each time.
        let lying = tangent - out * tangent.dot(out);
        let along = if lying.length_squared() > 1e-12 {
            lying.normalize()
        } else {
            out.any_orthonormal_vector()
        };
        Self { along, across: out.cross(along) }
    }

    /// The image's height over a point `offset` from the stamp's centre.
    #[inline]
    fn height(&self, image: &Alpha, offset: Vec3, inverse_radius: f32) -> f32 {
        let u = offset.dot(self.across) * inverse_radius;
        let v = offset.dot(self.along) * inverse_radius;
        image.sample(u, v).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brush::{Brush, MaskOp, MirrorAxis};
    use crate::mask::PROTECTED;
    use crate::pattern::PatternKind;
    use crate::testing::{
        Kept, assert_marked_no_more_than, assert_marked_where_drawn_differently, assert_same_field,
        meshes,
    };
    use glam::IVec3;
    use std::cmp::Reverse;
    use std::collections::HashSet;

    const CENTRE: Vec3 = Vec3::splat(48.0);
    const RADIUS: f32 = 30.0;

    /// A ball big enough to have solid interior under the brush and far
    /// enough from the origin to straddle brick boundaries on every axis.
    ///
    /// A ball and not a slab: a slab's field is linear, so smooth's average
    /// and flatten's plane hand every voxel its own value back, and two
    /// wrong implementations of either would agree with each other.
    fn ball() -> Volume {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(CENTRE, RADIUS);
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// Where a short stroke lands, as directions from the ball's centre.
    /// The stamps overlap, so a difference in one compounds into the next.
    fn stroke() -> [Vec3; 4] {
        [
            Vec3::new(0.6, 0.8, 0.0),
            Vec3::new(0.55, 0.8, 0.2),
            Vec3::new(0.5, 0.8, 0.35),
            Vec3::new(0.4, 0.8, 0.45),
        ]
        .map(Vec3::normalize)
    }

    /// One way of preparing the mask before the stroke.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Masking {
        /// Never touched, which is the path every unmasked model takes.
        None,
        /// A soft stroke of protection over part of the stroke's path, so
        /// the brush meets every value between free and protected.
        Partial,
        /// The same, read inverted: polarity is resolved inside the edit,
        /// and a brush that read the stored byte would get this backwards.
        PartialInverted,
    }

    impl Masking {
        const ALL: [Masking; 3] = [Masking::None, Masking::Partial, Masking::PartialInverted];
    }

    fn prepare(masking: Masking) -> Volume {
        let mut volume = ball();
        if masking == Masking::None {
            return volume;
        }
        let masker = Brush { radius: 11.0, strength: 0.7, ..Brush::default() };
        for towards in &stroke()[..2] {
            let at = CENTRE + *towards * RADIUS;
            crate::testing::mask_dab(
                &mut volume,
                &masker,
                &Stamp::new(at, *towards, BrushDirection::Add),
                MaskOp::Raise,
            );
        }
        if masking == Masking::PartialInverted {
            let _ = volume.flip_mask_polarity();
        }
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// Run the stroke through `stamp_with` on a copy of `from` and hand
    /// back the volume and the undo entry it recorded.
    fn stroked_from(
        from: &Volume,
        pressure: f32,
        direction: BrushDirection,
        mut stamp_with: impl FnMut(&mut Volume, &Stamp, &mut BrushScratch),
    ) -> (Volume, Option<(usize, usize)>) {
        let mut volume = from.duplicated(IVec3::ZERO);
        volume.take_dirty(&mut Vec::new());
        volume.begin_stroke();
        let mut scratch = BrushScratch::new();
        let path = stroke();
        for (index, towards) in path.iter().enumerate() {
            let at = CENTRE + *towards * RADIUS;
            let next = path[(index + 1) % path.len()];
            let stamp = Stamp::new(at, *towards, direction)
                .with_pressure(pressure)
                .with_tangent((next - *towards).normalize_or_zero());
            stamp_with(&mut volume, &stamp, &mut scratch);
        }
        let undo = volume.end_stroke().map(|edit| (edit.len(), edit.bytes()));
        (volume, undo)
    }

    /// The same, from a volume prepared for it.
    fn stroked(
        masking: Masking,
        pressure: f32,
        direction: BrushDirection,
        stamp_with: impl FnMut(&mut Volume, &Stamp, &mut BrushScratch),
    ) -> (Volume, Option<(usize, usize)>) {
        stroked_from(&prepare(masking), pressure, direction, stamp_with)
    }

    /// The six classic brushes that stamp the field, each with the
    /// compound of its one action.
    fn classics() -> Vec<(BrushKind, Actions)> {
        let classics: Vec<_> = BrushKind::ALL
            .into_iter()
            .filter_map(|kind| Actions::of(kind).map(|actions| (kind, actions)))
            .collect();
        assert_eq!(classics.len(), 6, "a classic brush has no compound, or one too many has");
        classics
    }

    const DIRECTIONS: [BrushDirection; 2] = [BrushDirection::Add, BrushDirection::Subtract];
    const PRESSURES: [f32; 2] = [1.0, 0.4];

    /// One case of the matrix the classic brushes are held to: an index
    /// into each axis, in the order of [`AXES`].
    type Case = [usize; 6];

    /// How many values each axis has: the classic brush, the pattern, the
    /// falloff, the masking, the direction and the pressure. Each reaches
    /// arithmetic the others do not: the pattern is a factor on the
    /// weight, the pressure a factor on the gain, the direction a sign in
    /// four of the six brushes, the mask a second argument to all of them
    /// and a path of its own in two.
    const AXES: Case = [6, 6, 4, 3, 2, 2];

    /// How many axes at a time [`covering_cases`] covers every combination
    /// of. Three: a fault in one brush under one pattern and one masking is
    /// in a combination of three, and a pairwise set (36 cases) holds each
    /// brush beside each pattern once, under one masking of the three.
    const STRENGTH: usize = 3;

    /// Every case of the matrix, 1,728, the first axis slowest.
    fn every_case() -> impl Iterator<Item = Case> {
        (0..AXES.iter().product::<usize>()).map(|mut index| {
            let mut case = [0; 6];
            for axis in (0..AXES.len()).rev() {
                case[axis] = index % AXES[axis];
                index /= AXES[axis];
            }
            case
        })
    }

    /// Every set of `size` axes, each in ascending order.
    fn axis_sets(size: usize) -> Vec<Vec<usize>> {
        let mut sets = vec![Vec::new()];
        for axis in 0..AXES.len() {
            for set in sets.clone() {
                if set.len() < size {
                    sets.push([set, vec![axis]].concat());
                }
            }
        }
        sets.retain(|set| set.len() == size);
        sets
    }

    /// The values a case has on a set of axes, each with its axis, or
    /// nothing while one of them is still to be chosen.
    fn held(case: &[Option<usize>; 6], axes: &[usize]) -> Option<Vec<(usize, usize)>> {
        axes.iter().map(|&axis| case[axis].map(|value| (axis, value))).collect()
    }

    /// Cases built one at a time, each chosen for what it adds.
    struct Covering {
        sets: Vec<Vec<usize>>,
        pairs: Vec<Vec<usize>>,
        seen: HashSet<Vec<(usize, usize)>>,
        used: [Vec<usize>; 6],
        cases: Vec<Case>,
    }

    impl Covering {
        /// How many combinations not yet held a value would add to a case.
        fn gain(
            &self,
            case: &[Option<usize>; 6],
            axis: usize,
            value: usize,
            sets: &[Vec<usize>],
        ) -> usize {
            let mut trial = *case;
            trial[axis] = Some(value);
            sets.iter()
                .filter(|set| set.contains(&axis))
                .filter_map(|set| held(&trial, set))
                .filter(|combination| !self.seen.contains(combination))
                .count()
        }

        /// Fill in the axes a case leaves open, each in turn with the value
        /// that adds the most combinations of `STRENGTH` not yet held, then
        /// the most pairs, then the value used least so far, then the
        /// first; and keep it.
        fn add(&mut self, mut case: [Option<usize>; 6]) {
            for axis in 0..AXES.len() {
                if case[axis].is_some() {
                    continue;
                }
                let value = (0..AXES[axis])
                    .max_by_key(|&value| {
                        (
                            self.gain(&case, axis, value, &self.sets),
                            self.gain(&case, axis, value, &self.pairs),
                            Reverse(self.used[axis][value]),
                            Reverse(value),
                        )
                    })
                    .expect("an axis has values");
                case[axis] = Some(value);
            }
            for set in self.sets.iter().chain(&self.pairs) {
                self.seen.insert(held(&case, set).expect("every axis is chosen"));
            }
            let case = case.map(|value| value.expect("every axis is chosen"));
            for (axis, value) in case.iter().enumerate() {
                self.used[axis][*value] += 1;
            }
            self.cases.push(case);
        }
    }

    /// Cases that between them hold every value of any `strength` axes
    /// beside every value of the others of them: a covering array. First
    /// one case for each combination of the first `strength` axes, which is
    /// the fewest there can be (144 at strength three), the rest of each
    /// chosen by [`Covering::add`]; then a case for any combination still
    /// missing. Deterministic, and checked whole by
    /// `the_covering_cases_hold_every_combination`.
    fn covering_cases(strength: usize) -> Vec<Case> {
        let mut covering = Covering {
            sets: axis_sets(strength),
            pairs: axis_sets(2),
            seen: HashSet::new(),
            used: AXES.map(|size| vec![0; size]),
            cases: Vec::new(),
        };
        for start in every_case().filter(|case| case[strength..].iter().all(|value| *value == 0)) {
            let mut case = [None; 6];
            for axis in 0..strength {
                case[axis] = Some(start[axis]);
            }
            covering.add(case);
        }
        for set in covering.sets.clone() {
            for whole in every_case() {
                let mut case = [None; 6];
                for &axis in &set {
                    case[axis] = Some(whole[axis]);
                }
                if !covering.seen.contains(&held(&case, &set).expect("the set is chosen")) {
                    covering.add(case);
                }
            }
        }
        covering.cases
    }

    /// One case: a classic brush and the compound of its one action
    /// through the same stroke from copies of the same volume, to the bit:
    /// the field, how each brick is stored, and the undo entry. Returns
    /// whether the stroke changed anything.
    ///
    /// **The compound strokes with the shortcuts off** (`without_settled`),
    /// a voxel at a time, and the classic brush as it runs in use. Both
    /// build the same `runs::Kernel` where a brick offers runs, so with
    /// both on the shortcuts the cases that take runs would hold the
    /// kernel to itself; this way they hold it to the per-voxel closure.
    fn one_action_against_its_classic(case: Case, prepared: &[Volume; 3]) -> bool {
        let [kind, pattern, falloff, masking, direction, pressure] = case;
        let (kind, actions) = classics()[kind];
        let pattern = Pattern { kind: PatternKind::ALL[pattern], scale_mm: 5.0, depth: 0.8 };
        let falloff = FalloffCurve::ALL[falloff];
        let (direction, pressure) = (DIRECTIONS[direction], PRESSURES[pressure]);
        let brush = Brush { kind, radius: 9.0, strength: 0.6, falloff, pattern };
        let compound = Compound {
            actions,
            radius: 9.0,
            strength: 0.6,
            profile: Profile::of(falloff),
            pattern,
        };
        let what = format!(
            "{kind} {falloff} {:?} {direction:?} pressure {pressure} {:?}",
            pattern.kind,
            Masking::ALL[masking]
        );
        let from = &prepared[masking];
        let (old, old_undo) =
            stroked_from(from, pressure, direction, |v, s, scratch| brush.apply(v, s, scratch));
        let (new, new_undo) = crate::volume::without_settled(|| {
            stroked_from(from, pressure, direction, |v, s, scratch| {
                compound.apply(v, s, None, scratch)
            })
        });
        assert_same_field(&old, &new, &what);
        assert_eq!(old_undo, new_undo, "{what}: the undo entry differs");
        old_undo.is_some()
    }

    /// The lists the axes index, at the lengths [`AXES`] gives them.
    #[test]
    fn the_axes_are_the_lists_they_index() {
        assert_eq!(
            AXES,
            [
                classics().len(),
                PatternKind::ALL.len(),
                FalloffCurve::ALL.len(),
                Masking::ALL.len(),
                DIRECTIONS.len(),
                PRESSURES.len(),
            ]
        );
        assert_eq!(every_case().count(), 6 * 6 * 4 * 3 * 2 * 2);
        assert_eq!(every_case().collect::<HashSet<_>>().len(), 1728, "a case came twice");
    }

    /// The cases the classic brushes are held to hold every combination of
    /// values of any three axes, and so of any two and of any one.
    #[test]
    fn the_covering_cases_hold_every_combination() {
        let cases = covering_cases(STRENGTH);
        assert_eq!(cases.len(), 145, "the covering set is not the one this was written for");
        for case in &cases {
            assert!(case.iter().zip(AXES).all(|(value, size)| *value < size), "{case:?}");
        }
        let on =
            |case: &Case, axes: &[usize]| axes.iter().map(|&axis| case[axis]).collect::<Vec<_>>();
        for size in 1..=STRENGTH {
            for axes in axis_sets(size) {
                let held: HashSet<_> = cases.iter().map(|case| on(case, &axes)).collect();
                for whole in every_case() {
                    let wanted = on(&whole, &axes);
                    assert!(held.contains(&wanted), "no case has {wanted:?} on axes {axes:?}");
                }
            }
        }
    }

    /// One action at full amount is the classic brush of that name, bit for
    /// bit, over the cases that hold every falloff, pattern, direction,
    /// pressure and masking beside every other two of them: 145 of the
    /// 1,728 (issue 197).
    #[test]
    fn one_action_is_the_classic_brush_of_that_name() {
        let prepared = Masking::ALL.map(prepare);
        let cases = covering_cases(STRENGTH);
        let mut changed = 0;
        for case in &cases {
            changed += usize::from(one_action_against_its_classic(*case, &prepared));
        }
        // The control: two paths that both did nothing agree perfectly.
        // Smooth and Flatten have no inverse and still change a ball.
        assert_eq!(changed, cases.len(), "some strokes changed nothing");
    }

    /// The same over the whole matrix, 1,728 cases. Run by hand
    /// (`docs/PERFORMANCE.md`, "The brush matrix in full").
    #[test]
    #[ignore = "the whole matrix the covering cases are taken from: run by hand"]
    fn one_action_is_the_classic_brush_of_that_name_in_every_case() {
        let prepared = Masking::ALL.map(prepare);
        let mut compared = 0;
        let mut changed = 0;
        for case in every_case() {
            changed += usize::from(one_action_against_its_classic(case, &prepared));
            compared += 1;
        }
        assert_eq!(compared, 1728);
        assert_eq!(changed, compared, "some strokes changed nothing");
    }

    /// And under every mirror, and with a brush big enough to have whole
    /// bricks of solid under it, which is the only place the verdicts that
    /// skip a saturated brick are exercised.
    #[test]
    fn one_action_is_the_classic_brush_mirrored_and_at_a_radius_that_reaches_the_tiles() {
        let symmetries = [
            Symmetry::OFF.with_axis(MirrorAxis::X, true),
            Symmetry::OFF
                .with_axis(MirrorAxis::X, true)
                .with_axis(MirrorAxis::Y, true)
                .with_axis(MirrorAxis::Z, true),
        ];
        let partial = prepare(Masking::Partial);
        for (kind, actions) in classics() {
            for direction in DIRECTIONS {
                let pattern = Pattern { kind: PatternKind::Hair, scale_mm: 5.0, depth: 0.8 };
                for (radius, symmetry) in
                    [(9.0, symmetries[0]), (9.0, symmetries[1]), (26.0, Symmetry::OFF)]
                {
                    let brush = Brush {
                        kind,
                        radius,
                        strength: 0.6,
                        falloff: FalloffCurve::Smooth,
                        pattern,
                    };
                    let compound = Compound {
                        actions,
                        radius,
                        strength: 0.6,
                        profile: Profile::default(),
                        pattern,
                    };
                    let what = format!("{kind} {direction:?} radius {radius} {}", symmetry.label());
                    let (old, old_undo) =
                        stroked_from(&partial, 1.0, direction, |v, s, scratch| {
                            brush.apply_symmetric(v, s, symmetry, CENTRE, scratch)
                        });
                    let (new, new_undo) =
                        stroked_from(&partial, 1.0, direction, |v, s, scratch| {
                            compound.apply_symmetric(v, s, None, symmetry, CENTRE, scratch)
                        });
                    assert_same_field(&old, &new, &what);
                    assert_eq!(old_undo, new_undo, "{what}: the undo entry differs");
                    // Smooth's six-neighbour blend is kept under its wider
                    // move (round three of pull request 250), so it too
                    // changes something, however far it reaches.
                    assert!(old_undo.is_some(), "{what}: the stroke changed nothing");
                }
            }
        }
    }

    /// At a radius that has whole bricks of solid under it, each stamp of
    /// one action is planned as the classic brush plans it: the same bricks
    /// resolved, skipped and settled. The plan is compared and not only the
    /// result because one mistake leaves no other trace: a reach declared
    /// short resolves a thinner rim of each tile, and at these strengths
    /// the voxels it wrongly leaves out are ones the stamp would have
    /// handed their own value back to. The field agrees, the undo entry
    /// agrees, and the brush is one stronger setting away from smearing.
    /// (Taken from the engine's test of the same, where a reach of nothing
    /// for Draw was caught by this comparison and by nothing else.)
    #[test]
    fn one_action_plans_each_stamp_as_the_classic_brush_does() {
        for (kind, actions) in classics() {
            for direction in DIRECTIONS {
                let brush = Brush { kind, radius: 44.0, strength: 0.5, ..Brush::default() };
                let compound = Compound {
                    actions,
                    radius: 44.0,
                    strength: 0.5,
                    profile: Profile::default(),
                    pattern: Pattern::default(),
                };
                let what = format!("{kind} {direction:?} at a large radius");
                let run = |with: &dyn Fn(&mut Volume, &Stamp, &mut BrushScratch)| {
                    let mut volume = ball();
                    volume.begin_stroke();
                    let mut scratch = BrushScratch::new();
                    let mut plans = Vec::new();
                    for stand_off in [0.0, -8.0, 8.0] {
                        let at = CENTRE + Vec3::X * (RADIUS + stand_off);
                        with(&mut volume, &Stamp::new(at, Vec3::X, direction), &mut scratch);
                        plans.push(volume.last_plan());
                    }
                    let undo = volume.end_stroke().map(|edit| (edit.len(), edit.bytes()));
                    (volume, undo, plans)
                };
                let (old, old_undo, old_plans) = run(&|v, s, scratch| brush.apply(v, s, scratch));
                let (new, new_undo, new_plans) =
                    run(&|v, s, scratch| compound.apply(v, s, None, scratch));
                assert_same_field(&old, &new, &what);
                assert_eq!(old_undo, new_undo, "{what}: the undo entry differs");
                assert_eq!(old_plans, new_plans, "{what}: the two planned differently");
            }
        }
    }

    /// A brush that cannot bite does nothing and records nothing: no
    /// radius, no strength, no pressure. This holds the outcome, not the
    /// early return of `run`: with no strength or no pressure the gain is
    /// nothing, every write leaves its value, and the volume records
    /// nothing either way (tried with the return taken out, issue 428).
    #[test]
    fn a_brush_that_cannot_bite_does_nothing() {
        let stamp = Stamp::new(CENTRE + Vec3::X * RADIUS, Vec3::X, BrushDirection::Add);
        let able = Compound {
            actions: Actions::DRAW,
            radius: 9.0,
            strength: 0.6,
            profile: Profile::default(),
            pattern: Pattern::default(),
        };
        let cases = [
            (Compound { radius: 0.0, ..able }, stamp, "no radius"),
            (Compound { strength: 0.0, ..able }, stamp, "no strength"),
            (able, stamp.with_pressure(0.0), "no pressure"),
        ];
        for (compound, stamp, what) in cases {
            let mut volume = ball();
            volume.begin_stroke();
            compound.apply(&mut volume, &stamp, None, &mut BrushScratch::new());
            assert!(volume.end_stroke().is_none(), "{what} still recorded an edit");
            assert_same_field(&volume, &ball(), what);
        }
        // The control: the brush those were cut down from does bite.
        let mut volume = ball();
        volume.begin_stroke();
        able.apply(&mut volume, &stamp, None, &mut BrushScratch::new());
        assert!(volume.end_stroke().is_some(), "the able brush changed nothing either");
    }

    /// Leaving settled voxels alone changes nothing a compound brush
    /// writes: each classic set of actions, the crease, and two that are
    /// several at once, both ways, at a radius where there are bricks with detail in
    /// them to settle, against the same stamps with no voxel treated as
    /// settled.
    #[test]
    fn settled_voxels_change_nothing_a_compound_brush_writes() {
        let mut settled_some = 0;
        let drawn_before = meshes(&ball());
        let start = Kept::of(&ball());
        let several = [
            Actions { push: 0.6, pinch: 0.5, ..Actions::NOTHING },
            Actions { smooth: 0.5, gather: 0.4, ..Actions::NOTHING },
        ];
        let all = classics()
            .into_iter()
            .map(|(_, actions)| actions)
            .chain([Actions::CREASE])
            .chain(several);
        for (index, actions) in all.enumerate() {
            for direction in [BrushDirection::Add, BrushDirection::Subtract] {
                let compound = Compound {
                    actions,
                    radius: 40.0,
                    strength: 0.6,
                    profile: Profile::default(),
                    pattern: Pattern::default(),
                };
                let what = format!("actions {index} {direction:?}");
                let run = || {
                    let mut volume = ball();
                    volume.begin_stroke();
                    let mut scratch = BrushScratch::new();
                    let mut settled = 0;
                    for stand_off in [0.0, -6.0, 6.0, 0.0] {
                        let at = CENTRE + Vec3::X * (RADIUS + stand_off);
                        let stamp = Stamp::new(at, Vec3::X, direction);
                        compound.apply(&mut volume, &stamp, None, &mut scratch);
                        settled += volume.last_plan().bricks_settled;
                    }
                    let undo = volume.end_stroke().map(|edit| (edit.len(), edit.bytes()));
                    let mut dirty = Vec::new();
                    volume.take_dirty(&mut dirty);
                    dirty.sort_unstable();
                    (volume, undo, dirty, settled)
                };
                let (with, with_undo, with_dirty, settled) = run();
                let (without, without_undo, without_dirty, none) =
                    crate::volume::without_settled(run);
                assert_eq!(none, 0, "{what}: the comparison settled voxels too");
                assert_same_field(&with, &without, &what);
                assert_eq!(with_undo, without_undo, "{what}: the undo entry differs");
                assert_eq!(with_dirty, without_dirty, "{what}: different bricks to remesh");
                // And what the marks are for: no brick is left with the
                // mesh it had that the stamps changed, the crease shading
                // with the rest; and none is meshed again that reads nothing
                // they changed.
                let reached = start.boxes(&without).reached();
                assert_marked_no_more_than(&reached, &without_dirty, &what);
                for (volume, dirty, way) in
                    [(&with, &with_dirty, "settled"), (&without, &without_dirty, "none settled")]
                {
                    assert_marked_where_drawn_differently(
                        &drawn_before,
                        &meshes(volume),
                        dirty,
                        &format!("{what}, {way}"),
                    );
                }
                settled_some += usize::from(settled > 0);
            }
        }
        assert!(settled_some >= 6, "only {settled_some} of the runs settled any voxel");
    }

    /// A ball that is not on the lattice, at a voxel size, with a brick
    /// under a mask that lets half through and one beside it under a mask
    /// that lets nothing through.
    fn off_the_lattice(voxel_size: f32) -> (Volume, Vec3, f32) {
        use crate::brick::{BRICK_DIM, BrickCoord};
        let middle = Vec3::new(41.3, 39.9, 44.6) * voxel_size;
        let ball = 31.7 * voxel_size;
        let mut volume = Volume::new(voxel_size);
        volume.seed_sphere(middle, ball);
        let side = BRICK_DIM as i32;
        for (brick, level) in [(glam::IVec3::new(2, 1, 1), 128u8), (glam::IVec3::new(2, 2, 1), 255)]
        {
            let origin = BrickCoord(brick).origin();
            for index in 0..side * side * side {
                let cell =
                    glam::IVec3::new(index % side, index / side % side, index / (side * side));
                volume.mask_mut_unrecorded().write(origin + cell, level);
            }
        }
        volume.mask_mut_unrecorded().collapse();
        volume.take_dirty(&mut Vec::new());
        (volume, middle, ball)
    }

    /// A stroke of nine overlapping stamps round that ball with a brush,
    /// the first of them with no way it is going yet, by runs of voxels and
    /// then a voxel at a time, and the two held to each other to the bit.
    /// Returns how many voxels were done by runs.
    fn by_runs_and_by_voxels(compound: &Compound, direction: BrushDirection, what: &str) -> usize {
        let voxel_size = compound.radius / 19.4;
        let run = || {
            let (mut volume, middle, ball) = off_the_lattice(voxel_size);
            volume.begin_stroke();
            let mut scratch = BrushScratch::new();
            for step in 0..9 {
                let angle = step as f32 * 0.21;
                let towards = Vec3::new(angle.cos(), angle.sin(), 0.3).normalize();
                let stamp = Stamp::new(middle + towards * ball, towards, direction);
                let stamp = match step {
                    0 => stamp,
                    _ => stamp.with_tangent(towards.cross(Vec3::Z).normalize_or(Vec3::Y)),
                };
                compound.apply(&mut volume, &stamp, None, &mut scratch);
            }
            let undo = volume.end_stroke().map(|edit| (edit.len(), edit.bytes()));
            (volume, undo)
        };
        let before = crate::brush::runs::DONE_BY_RUNS.get();
        let (by_runs, runs_undo) = run();
        let taken = crate::brush::runs::DONE_BY_RUNS.get() - before;
        let (by_voxels, voxels_undo) = crate::volume::without_settled(run);
        assert_eq!(
            crate::brush::runs::DONE_BY_RUNS.get() - before,
            taken,
            "{what}: the comparison took runs too"
        );
        crate::testing::assert_same_bits(&by_runs, &by_voxels, what);
        assert_eq!(runs_undo, voxels_undo, "{what}: the undo entry differs");
        taken
    }

    /// A brush a run of voxels at a time (`brush/runs.rs`) is that brush a
    /// voxel at a time, to the bit: the brushes of the palette that are
    /// amounts of their own and a few that are every action at once, each
    /// shape of profile with a plateau and without, both ways, at a voxel
    /// size that is a power of two and at one that is not.
    #[test]
    fn a_brush_by_runs_is_that_brush() {
        let nothing = Actions::NOTHING;
        let brushes = [
            Actions::GATHER,
            Actions { gather: -1.0, ..nothing },
            Actions { pinch: -1.0, ..nothing },
            Actions { push: 0.6, gather: 1.0, ..nothing },
            Actions { level: 1.0, plane: -0.15, side: Side::Cut, ..nothing },
            Actions { level: 1.0, side: Side::Fill, ..nothing },
            Actions { smooth: 0.5, level: 0.5, ..nothing },
            Actions::CREASE,
            Actions::DRAW,
            Actions::PINCH,
            Actions {
                push: 0.6,
                inflate: -0.4,
                pinch: 0.5,
                gather: 0.6,
                smooth: 0.3,
                level: 0.2,
                plane: 0.1,
                side: Side::Fill,
            },
            Actions {
                push: -0.3,
                inflate: 0.7,
                pinch: -0.6,
                gather: -0.9,
                smooth: 0.7,
                level: 0.6,
                plane: -0.2,
                side: Side::Cut,
            },
        ];
        for (index, actions) in brushes.into_iter().enumerate() {
            for half in 0..2 {
                let direction = match (index + half) % 2 {
                    0 => BrushDirection::Add,
                    _ => BrushDirection::Subtract,
                };
                let shape = Shape::ALL[(index + half * 2) % Shape::ALL.len()];
                let plateau = [0.0, 0.6, 0.25][(index + half) % 3];
                let (voxel_size, strength) = [(1.0f32, 0.9f32), (0.3, 0.35)][half];
                let compound = Compound {
                    actions,
                    radius: 19.4 * voxel_size,
                    strength,
                    profile: Profile { shape, plateau },
                    pattern: Pattern::default(),
                };
                let what = format!(
                    "brush {index} {direction:?} {shape:?} with a plateau of {plateau} at voxel \
                     {voxel_size}"
                );
                let taken = by_runs_and_by_voxels(&compound, direction, &what);
                // The stamps are small enough to be made on this thread,
                // which is where the count is kept.
                #[cfg(target_arch = "x86_64")]
                assert!(taken > 0, "{what}: no voxel was done by a run");
                #[cfg(not(target_arch = "x86_64"))]
                let _ = taken;
            }
        }
    }

    fn furthest_apart(one: &Volume, other: &Volume) -> f32 {
        let mut most = 0.0_f32;
        for z in 10..90 {
            for y in 10..90 {
                for x in 10..90 {
                    let voxel = glam::IVec3::new(x, y, z);
                    most = most.max((one.sample_voxel(voxel) - other.sample_voxel(voxel)).abs());
                }
            }
        }
        most
    }

    fn crease(radius: f32, strength: f32) -> Compound {
        Compound {
            actions: Actions::CREASE,
            radius,
            strength,
            profile: Profile::default(),
            pattern: Pattern::default(),
        }
    }

    /// One stamp of a crease, worked out the slow way from what a crease
    /// is: every voxel read from the volume as it stood before the stamp,
    /// from where a pinch and a cut of [`CREASE_DEPTH`] of what Draw moves
    /// would carry it, a hash lookup a sample, with no snapshot, no plan
    /// and no product of amounts. Taken from the engine's crease, which the
    /// compound's replaced (issue 428).
    fn crease_by_definition(
        before: &Volume,
        radius: f32,
        strength: f32,
        falloff: FalloffCurve,
        stamp: &Stamp,
    ) -> Vec<(IVec3, f32)> {
        let voxel_size = before.voxel_size();
        let displacement = (radius / voxel_size * STAMP_FRACTION_OF_RADIUS).min(MAX_STAMP_VOXELS);
        let extent = Vec3::splat(radius);
        let (lo, hi) = before.voxel_bounds(stamp.centre - extent, stamp.centre + extent);
        let mut out = Vec::new();
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let voxel = IVec3::new(x, y, z);
                    let position = voxel.as_vec3() * voxel_size;
                    let offset = position - stamp.centre;
                    let value = before.sample_voxel(voxel);
                    if offset.length() >= radius {
                        out.push((voxel, value));
                        continue;
                    }
                    let weight =
                        falloff.weight(offset.length() / radius) * strength * stamp.pressure;
                    let to_centre = stamp.centre - position;
                    let lateral = to_centre - stamp.normal * to_centre.dot(stamp.normal);
                    let pull =
                        lateral.normalize_or_zero() * (weight * PINCH_PULL_VOXELS * voxel_size);
                    let cut = stamp.normal
                        * (weight
                            * displacement
                            * CREASE_DEPTH
                            * voxel_size
                            * stamp.direction.outward_sign());
                    out.push((voxel, before.sample_world(position + pull + cut)));
                }
            }
        }
        out
    }

    /// A crease is what its definition says, voxel for voxel, in both
    /// directions and at a strength high enough to read as far as it
    /// declares: a push of [`CREASE_PUSH`] and a pinch, with nothing written
    /// for it. To within rounding and not to the bit, because the
    /// definition multiplies its depth in at another place in the product.
    /// A reach understated by a voxel reads the snapshot's rim where the
    /// definition reads the field, and the two part company.
    #[test]
    fn a_crease_is_its_definition_read_the_slow_way() {
        for direction in DIRECTIONS {
            // Small brushes with a tip that is still heavy a voxel from its
            // rim are here because they read furthest past their own box.
            for (radius, strength, falloff) in [
                (9.0, 0.6, FalloffCurve::Smooth),
                (3.0, 1.0, FalloffCurve::Smooth),
                (14.0, 1.0, FalloffCurve::Smooth),
                (2.5, 1.0, FalloffCurve::Wide),
                (4.0, 1.0, FalloffCurve::Wide),
            ] {
                let compound =
                    Compound { profile: Profile::of(falloff), ..crease(radius, strength) };
                let at = CENTRE + stroke()[0] * RADIUS;
                let stamp =
                    Stamp::new(at, stroke()[0], direction).with_pressure(0.9).with_tangent(Vec3::X);
                let before = ball();
                let mut after = ball();
                compound.apply(&mut after, &stamp, None, &mut BrushScratch::new());
                let mut moved = 0;
                for (voxel, expected) in
                    crease_by_definition(&before, radius, strength, falloff, &stamp)
                {
                    let got = after.sample_voxel(voxel);
                    assert!(
                        (got - expected).abs() < 1.0e-5,
                        "{direction:?} at radius {radius}, {voxel}: {got} against {expected}"
                    );
                    moved += usize::from((got - before.sample_voxel(voxel)).abs() > 1.0e-3);
                }
                assert!(moved > 10, "{direction:?} at radius {radius} moved only {moved} voxels");
            }
        }
    }

    /// How far the surface has moved along `towards` from the ball's own
    /// radius, in voxels, outward positive.
    fn surface_shift(volume: &Volume, towards: Vec3) -> f32 {
        // The field is a distance in voxels and the voxel is one unit, so
        // the value at the old surface is how far the new one is from it.
        -volume.sample_world(CENTRE + towards * RADIUS)
    }

    /// A crease cuts in, inverted it raises, and either way it is pinched:
    /// narrower for its depth than Draw is with the same tip.
    #[test]
    fn a_crease_cuts_a_groove_narrower_than_draw_does_and_inverted_raises_a_ridge() {
        let axis = stroke()[0];
        let at = CENTRE + axis * RADIUS;
        // A direction off the axis by half the brush's radius along the
        // surface.
        let radius = 9.0;
        let side = (axis.cross(Vec3::Z)).normalize();
        let off_axis = (axis * RADIUS + side * (radius * 0.5)).normalize();

        let stamped = |compound: Compound, direction: BrushDirection| {
            let mut volume = ball();
            let mut scratch = BrushScratch::new();
            for _ in 0..6 {
                compound.apply(&mut volume, &Stamp::new(at, axis, direction), None, &mut scratch);
            }
            (surface_shift(&volume, axis), surface_shift(&volume, off_axis))
        };

        let (groove, groove_side) = stamped(crease(radius, 0.8), BrushDirection::Add);
        assert!(groove < -1.0, "six stamps of a crease cut only {groove} voxels");
        let (ridge, _) = stamped(crease(radius, 0.8), BrushDirection::Subtract);
        assert!(ridge > 1.0, "six stamps of an inverted crease raised only {ridge} voxels");

        // Draw cutting in, for the comparison: how much of the depth at the
        // axis is still there half a radius out.
        let draw = Compound { actions: Actions::DRAW, ..crease(radius, 0.8) };
        let (dent, dent_side) = stamped(draw, BrushDirection::Subtract);
        assert!(dent < -1.0, "the Draw control cut only {dent} voxels");
        let (kept_by_crease, kept_by_draw) = (groove_side / groove, dent_side / dent);
        // Measured with this crease on 2026-12-15, printed from this test:
        // 0.6175 against 0.7257, a groove 15% narrower at this point (the
        // engine's crease gave 0.62 against 0.73). The bar is set inside
        // that and is not the measurement.
        assert!(
            kept_by_crease < kept_by_draw * 0.92,
            "half a radius out a crease keeps {kept_by_crease} of its depth and Draw keeps \
             {kept_by_draw}: the crease is not pinched"
        );
    }

    /// The rules every brush answers to, asked of the crease, which no
    /// classic brush is there to hold it to: nothing outside the brush
    /// moves, nothing under full protection moves, one stamp moves the
    /// surface no more than [`MAX_STAMP_VOXELS`], a stroke is one undo
    /// entry, and a mirror cuts the twin.
    #[test]
    fn a_crease_keeps_the_rules_every_brush_keeps() {
        let axis = stroke()[0];
        let at = CENTRE + axis * RADIUS;
        let compound = crease(9.0, 1.0);
        let stamp = Stamp::new(at, axis, BrushDirection::Add);

        let before = ball();
        let mut once = ball();
        once.begin_stroke();
        compound.apply(&mut once, &stamp, None, &mut BrushScratch::new());
        let entry = once.end_stroke();
        assert!(entry.is_some_and(|edit| !edit.is_empty()), "a crease recorded nothing to undo");
        let reach = Vec3::splat(compound.radius + 6.0);
        let (lo, hi) = before.voxel_bounds(at - reach, at + reach);
        let mut furthest: f32 = 0.0;
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let voxel = IVec3::new(x, y, z);
                    let (was, now) = (before.sample_voxel(voxel), once.sample_voxel(voxel));
                    if (voxel.as_vec3() - at).length() >= compound.radius {
                        assert_eq!(was.to_bits(), now.to_bits(), "{voxel} is outside the brush");
                    }
                    furthest = furthest.max((now - was).abs());
                }
            }
        }
        assert!(furthest > 0.3, "one stamp at full strength moved the field by only {furthest}");
        assert!(
            furthest <= MAX_STAMP_VOXELS + 1.0e-4,
            "one stamp moved the field by {furthest} voxels, past the limit of {MAX_STAMP_VOXELS}"
        );

        // Everything protected: the stamp changes nothing at all.
        let mut masked = ball();
        masked.mask_mut_unrecorded().set_inverted(true);
        let untouched = masked.duplicated(IVec3::ZERO);
        compound.apply(&mut masked, &stamp, None, &mut BrushScratch::new());
        assert_same_field(&masked, &untouched, "a crease cut through full protection");

        // And mirrored it lands on the twin.
        let mut mirrored = ball();
        compound.apply_symmetric(
            &mut mirrored,
            &stamp,
            None,
            Symmetry::X,
            CENTRE,
            &mut BrushScratch::new(),
        );
        let twin = Vec3::new(-axis.x, axis.y, axis.z);
        assert!(surface_shift(&mirrored, axis) < -0.1, "the stamp itself did not cut");
        assert!(surface_shift(&mirrored, twin) < -0.1, "the mirror of a crease did not cut");
        assert_eq!(surface_shift(&once, twin), 0.0, "the unmirrored control cut the twin");
    }

    /// Two actions at once do something neither does alone, and a brush of
    /// no actions does nothing and records nothing.
    #[test]
    fn actions_add_up_and_none_of_them_is_nothing() {
        let with = |actions: Actions| {
            let compound = Compound {
                actions,
                radius: 9.0,
                strength: 0.6,
                profile: Profile::default(),
                pattern: Pattern::default(),
            };
            stroked(Masking::None, 1.0, BrushDirection::Add, |v, s, scratch| {
                compound.apply(v, s, None, scratch)
            })
        };
        let (nothing, undo) = with(Actions::default());
        assert!(undo.is_none(), "a brush of no actions recorded an edit");
        assert_same_field(&nothing, &ball(), "a brush of no actions");

        let (pushed, _) = with(Actions::DRAW);
        let (smoothed, _) = with(Actions::SMOOTH);
        let (both, _) = with(Actions { smooth: 1.0, ..Actions::DRAW });
        assert!(furthest_apart(&both, &pushed) > 0.01, "smoothing a push changed nothing");
        assert!(furthest_apart(&both, &smoothed) > 0.2, "pushing a smooth changed nothing");
        // Half a push moves the surface less than a whole one, and the
        // other way with the sign turned.
        let (half, _) = with(Actions { push: 0.5, ..Actions::default() });
        let (back, _) = with(Actions { push: -1.0, ..Actions::default() });
        let moved = |volume: &Volume| furthest_apart(volume, &ball());
        assert!(moved(&half) > 0.1 && moved(&half) < moved(&pushed) * 0.8);
        let at = (CENTRE + stroke()[0] * RADIUS).round().as_ivec3();
        assert!(pushed.sample_voxel(at) < ball().sample_voxel(at), "a push did not add");
        assert!(back.sample_voxel(at) > ball().sample_voxel(at), "a negative push did not cut");
    }

    /// The smoothing is the last thing a stamp does: a voxel a brush levels
    /// and smooths goes toward its plane first, and what that leaves goes
    /// toward the mean of its neighbours. It was the other way about until
    /// 2026-12-13, and the plane had the last word.
    #[test]
    fn a_stamp_smooths_last() {
        use glam::IVec3;

        // A bump on the ball, so that the mean of a voxel's neighbours is
        // somewhere other than the voxel, and a brush small enough that its
        // smoothing is that mean and nothing wider.
        let towards = stroke()[0];
        let at = Stamp::new(CENTRE + towards * RADIUS, towards, BrushDirection::Add);
        let brush = |actions: Actions, radius: f32| Compound {
            actions,
            radius,
            strength: 0.8,
            profile: Profile::default(),
            pattern: Pattern::default(),
        };
        let mut scratch = BrushScratch::new();
        let mut bumped = ball();
        for _ in 0..6 {
            brush(Actions::DRAW, 3.0).apply(&mut bumped, &at, None, &mut scratch);
        }
        let after = |actions: Actions| {
            let mut volume = bumped.duplicated(IVec3::ZERO);
            brush(actions, 6.0).apply(&mut volume, &at, None, &mut BrushScratch::new());
            volume
        };
        let levelled = after(Actions::FLATTEN);
        let smoothed = after(Actions::SMOOTH);
        let both = after(Actions { smooth: 1.0, ..Actions::FLATTEN });

        let middle = at.centre.round().as_ivec3();
        let (mut held, mut other) = (0, 0);
        for z in -7..=7 {
            for y in -7..=7 {
                for x in -7..=7 {
                    let voxel = middle + IVec3::new(x, y, z);
                    let was = bumped.sample_voxel(voxel);
                    let mean = IVec3::AXES
                        .iter()
                        .map(|axis| {
                            bumped.sample_voxel(voxel + *axis) + bumped.sample_voxel(voxel - *axis)
                        })
                        .sum::<f32>()
                        / 6.0;
                    let (level, smooth) =
                        (levelled.sample_voxel(voxel), smoothed.sample_voxel(voxel));
                    // Where both actions moved the voxel, and nothing is at
                    // an end of the band.
                    let inside = |value: f32| value.abs() < OUTSIDE - 0.05;
                    if (mean - was).abs() < 0.05
                        || (level - was).abs() < 0.05
                        || ![was, level, smooth].into_iter().all(inside)
                    {
                        continue;
                    }
                    // The stamp's weight there, from what the smooth alone
                    // did, and the plane, from what the level alone did.
                    let weight = (smooth - was) / (mean - was);
                    let plane = was + (level - was) / weight;
                    let last = level + (mean - level) * weight;
                    let first = (was + (mean - was) * weight) * (1.0 - weight) + plane * weight;
                    let now = both.sample_voxel(voxel);
                    assert!(
                        (now - last).abs() < 1e-3,
                        "{voxel} holds {now}: levelled and then smoothed it is {last}"
                    );
                    held += 1;
                    other += usize::from((now - first).abs() > 0.02);
                }
            }
        }
        // Counted: 85.
        assert!(held > 50, "the fixture has {held} voxels both actions move");
        assert!(other > 20, "smoothed first it is the same at all but {other} voxels");
    }

    /// A slab with a ridge along it: the ground at z = 40, and a ridge
    /// drawn along x through y = 48.
    fn ridged() -> Volume {
        let mut volume = Volume::new(1.0);
        volume.edit_voxels(
            glam::IVec3::new(0, 16, 20),
            glam::IVec3::new(96, 80, 60),
            |_, at, _| at.z - 40.0,
        );
        let draw = Compound {
            actions: Actions::DRAW,
            radius: 6.0,
            strength: 0.6,
            profile: Profile::default(),
            pattern: Pattern::default(),
        };
        along_the_ridge(&mut volume, &draw, 3);
        volume
    }

    /// A stroke along the ridge's line, `passes` times over.
    fn along_the_ridge(volume: &mut Volume, compound: &Compound, passes: usize) {
        let mut scratch = BrushScratch::new();
        for _ in 0..passes {
            for step in 0..40 {
                let at = Vec3::new(18.0 + step as f32 * 1.5, 48.0, 40.0);
                let stamp = Stamp::new(at, Vec3::Z, BrushDirection::Add).with_tangent(Vec3::X);
                compound.apply(volume, &stamp, None, &mut scratch);
            }
        }
    }

    /// How tall the ridge is at the middle of its length, and how wide at
    /// half that height, in voxels.
    fn ridge(volume: &Volume) -> (f32, f32) {
        let height = |y: f32| {
            let mut z = 56.0;
            while z > 30.0 && volume.sample_world(Vec3::new(48.0, y, z)) > 0.0 {
                z -= 0.02;
            }
            z - 40.0
        };
        let top = height(48.0);
        let wide = (0..240).filter(|step| height(36.0 + *step as f32 * 0.1) > top * 0.5).count();
        (top, wide as f32 * 0.1)
    }

    /// A gather is a pinch: a ridge under the stroke is narrower and as
    /// tall. Turned round it is wider and as tall. Upstream's pinch on the
    /// same ridge makes it broader, which is why there is a gather.
    #[test]
    fn a_gather_narrows_a_ridge_and_keeps_its_top() {
        let brush = |actions: Actions| Compound {
            actions,
            radius: 8.0,
            strength: 0.6,
            profile: Profile::default(),
            pattern: Pattern::default(),
        };
        let after = |actions: Actions| {
            let mut volume = ridged();
            along_the_ridge(&mut volume, &brush(actions), 2);
            ridge(&volume)
        };
        let (top, wide) = ridge(&ridged());
        assert!(top > 2.0 && wide > 5.0, "the fixture's ridge is {top} tall and {wide} wide");

        let (gathered_top, gathered) = after(Actions::GATHER);
        assert!(gathered < wide * 0.75, "gathered, the ridge is {gathered} wide of {wide}");
        assert!((gathered_top - top).abs() < top * 0.1, "and {gathered_top} tall of {top}");

        let (spread_top, spread) = after(Actions { gather: -1.0, ..Actions::default() });
        assert!(spread > wide * 1.2, "spread, the ridge is {spread} wide of {wide}");
        assert!((spread_top - top).abs() < top * 0.1, "and {spread_top} tall of {top}");

        // The invert key turns a gather that is all the brush does into a
        // spread, as it turns upstream's pinch round.
        let mut inverted = ridged();
        let mut scratch = BrushScratch::new();
        for _ in 0..2 {
            for step in 0..40 {
                let at = Vec3::new(18.0 + step as f32 * 1.5, 48.0, 40.0);
                let stamp = Stamp::new(at, Vec3::Z, BrushDirection::Subtract).with_tangent(Vec3::X);
                brush(Actions::GATHER).apply(&mut inverted, &stamp, None, &mut scratch);
            }
        }
        assert!((ridge(&inverted).1 - spread).abs() < 0.3, "{} and {spread}", ridge(&inverted).1);

        // Control: upstream's pinch on the same ridge is broader, which
        // is what there is a gather for. (Its opposite wore the ridge of
        // the brush pictures down to a quarter, `app/swatch.rs`, over
        // more passes than this; here, on a ridge the stroke runs dead
        // along, two passes leave its top, so that is not asked.)
        let (_, pinched) = after(Actions::PINCH);
        assert!(pinched > wide * 1.1, "upstream's pinch left the ridge {pinched} wide of {wide}");

        // And a gather on flat ground, with nothing to gather, moves
        // nothing: it only ever reads the field from beside where it is.
        let mut flat = Volume::new(1.0);
        flat.edit_voxels(glam::IVec3::new(0, 16, 20), glam::IVec3::new(96, 80, 60), |_, at, _| {
            at.z - 40.0
        });
        let before = flat.sample_world(Vec3::new(48.0, 50.0, 40.3));
        along_the_ridge(&mut flat, &brush(Actions::GATHER), 2);
        assert!((flat.sample_world(Vec3::new(48.0, 50.0, 40.3)) - before).abs() < 1e-4);
    }

    /// The six classic brushes are each their own family, and the two
    /// that are not brushes on the field have no actions.
    #[test]
    fn a_classic_brush_is_its_own_family() {
        for kind in BrushKind::ALL {
            match Actions::of(kind) {
                Some(actions) => {
                    assert!(actions.is_legal());
                    assert_eq!(actions.family(), kind, "{kind:?}");
                }
                None => assert!(matches!(kind, BrushKind::Move | BrushKind::Paint)),
            }
        }
        // And the ones that cost only their settings.
        assert_eq!(Actions::CREASE.family(), BrushKind::Draw);
        assert_eq!(Actions { pinch: -1.0, ..Actions::default() }.family(), BrushKind::Pinch);
        assert_eq!(Actions::GATHER.family(), BrushKind::Pinch);
        assert_eq!(Actions { gather: -1.0, ..Actions::default() }.family(), BrushKind::Pinch);
        // Every shape upstream has a curve for is that curve's shape.
        for shape in Shape::ALL {
            match shape.curve() {
                Some(curve) => assert_eq!(Shape::of(curve), shape),
                None => assert_eq!(shape, Shape::Round),
            }
        }
    }

    /// A scraper takes down what stands proud of its plane and fills
    /// nothing, where Flatten does both and Clay only fills.
    #[test]
    fn the_side_of_the_plane_decides_what_levelling_moves() {
        let levelled = |side: Side| {
            let compound = Compound {
                // A plane held a little under the top of the ball: the
                // middle of the brush stands proud of it and the rim of
                // the brush is under it, so there is something to cut and
                // something to fill.
                actions: Actions { level: 1.0, plane: -0.1, side, ..Actions::default() },
                radius: 12.0,
                strength: 1.0,
                profile: Profile::default(),
                pattern: Pattern::default(),
            };
            stroked(Masking::None, 1.0, BrushDirection::Add, |v, s, scratch| {
                compound.apply(v, s, None, scratch)
            })
            .0
        };
        let fresh = ball();
        let (mut raised, mut lowered) = ([0; 3], [0; 3]);
        for (index, side) in Side::ALL.into_iter().enumerate() {
            let after = levelled(side);
            for z in 10..90 {
                for y in 10..90 {
                    for x in 10..90 {
                        let voxel = glam::IVec3::new(x, y, z);
                        let change = after.sample_voxel(voxel) - fresh.sample_voxel(voxel);
                        // The field falls where material is added.
                        raised[index] += usize::from(change < -1e-3);
                        lowered[index] += usize::from(change > 1e-3);
                    }
                }
            }
        }
        let [both, fill, cut] = [0, 1, 2];
        assert!(
            lowered[both] > 300 && raised[both] > 300,
            "the fixture: levelling took off {} voxels and filled {}",
            lowered[both],
            raised[both]
        );
        assert_eq!(lowered[fill], 0, "a brush that only fills took material off");
        assert_eq!(raised[cut], 0, "a brush that only cuts added material");
        // About what flatten does of each, and not exactly: the stamps
        // overlap, and what one filled the next does not find to cut.
        assert!(lowered[cut] > 300, "a scraper took off {} voxels", lowered[cut]);
        assert!(raised[fill] > 300, "a filler filled {} voxels", raised[fill]);
    }

    /// A profile is its shape past its plateau: flat across the plateau,
    /// the shape's own curve from there to the rim, never rising outward,
    /// and the four shapes upstream has are upstream's curves with none.
    #[test]
    fn a_profile_is_flat_on_its_plateau_and_its_shape_beyond() {
        for curve in FalloffCurve::ALL {
            for step in 0..=100 {
                let distance = step as f32 / 80.0;
                assert_eq!(
                    Profile::of(curve).weight(distance).to_bits(),
                    curve.weight(distance).to_bits(),
                    "{curve} at {distance}"
                );
            }
        }
        for shape in Shape::ALL {
            for plateau in [0.0, 0.3, 0.6, 0.95, 4.0] {
                let profile = Profile { shape, plateau };
                let flat = plateau.min(MOST_PLATEAU);
                let mut last = 1.0;
                for step in 0..=200 {
                    let distance = step as f32 / 160.0;
                    let weight = profile.weight(distance);
                    assert!(weight <= last + 1e-6, "{shape:?} rises at {distance}");
                    if distance <= flat {
                        assert_eq!(weight, 1.0, "{shape:?} {plateau} at {distance}");
                    }
                    if distance >= 1.0 {
                        assert_eq!(weight, 0.0, "{shape:?} {plateau} at {distance}");
                    }
                    last = weight;
                }
            }
        }
        // A dome is a dome: at three fifths of the way out, four fifths
        // as high.
        let dome = Profile { shape: Shape::Round, plateau: 0.0 };
        assert!((dome.weight(0.6) - 0.8).abs() < 1e-6);
        assert!(dome.weight(0.9) > Profile::default().weight(0.9) * 4.0, "a dome has no shoulder");
    }

    /// An image across the tip is one more factor on the weight: nothing
    /// where the image is nothing, and laid out along the stroke.
    #[test]
    fn an_image_across_the_tip_shapes_what_a_stamp_does() {
        // A bar across the middle of the image: rows of full height from a
        // quarter to three quarters of the way down, nothing above or below.
        let size = 32;
        let heights: Vec<f32> = (0..size * size)
            .map(|texel| {
                let row = texel / size;
                if (size / 4..size * 3 / 4).contains(&row) { 1.0 } else { 0.0 }
            })
            .collect();
        let bar = Alpha::from_heights(size, size, &heights).expect("a bar");
        let compound = Compound {
            actions: Actions::DRAW,
            radius: 9.0,
            strength: 1.0,
            profile: Profile { shape: Shape::Wide, plateau: 0.9 },
            pattern: Pattern::default(),
        };
        let towards = Vec3::Y;
        let at = CENTRE + towards * RADIUS;
        let stamped = |tangent: Vec3, tip: Option<&Alpha>| {
            let mut volume = ball();
            let stamp = Stamp::new(at, towards, BrushDirection::Add).with_tangent(tangent);
            compound.apply(&mut volume, &stamp, tip, &mut BrushScratch::new());
            volume
        };
        let fresh = ball();
        let moved = |volume: &Volume, offset: Vec3| {
            let voxel = (at + offset).round().as_ivec3();
            (volume.sample_voxel(voxel) - fresh.sample_voxel(voxel)).abs()
        };
        // Travelling along x, "down the image" is along x: the bar lies
        // across the stroke, so the middle moves and the ends of the
        // stroke's own line do not.
        let along_x = stamped(Vec3::X, Some(&bar));
        assert!(moved(&along_x, Vec3::ZERO) > 0.3, "under the bar nothing moved");
        assert!(moved(&along_x, Vec3::Z * 6.0) > 0.3, "along the bar nothing moved");
        assert!(moved(&along_x, Vec3::X * 6.0) < 1e-6, "off the bar something moved");
        // Turned to travel along z, the bar turns with it.
        let along_z = stamped(Vec3::Z, Some(&bar));
        assert!(moved(&along_z, Vec3::X * 6.0) > 0.3, "the image did not turn with the stroke");
        assert!(moved(&along_z, Vec3::Z * 6.0) < 1e-6);
        // Control: with no image, all four places move.
        let plain = stamped(Vec3::X, None);
        assert!(moved(&plain, Vec3::X * 6.0) > 0.3 && moved(&plain, Vec3::Z * 6.0) > 0.3);
    }

    mod properties {
        use super::*;
        use crate::testing::float_in;
        use proptest::prelude::*;
        use proptest::test_runner::TestCaseResult;

        fn side() -> impl Strategy<Value = Side> {
            prop_oneof![Just(Side::Both), Just(Side::Fill), Just(Side::Cut)]
        }

        /// Amounts as a file or a slider might hand them over: mostly in
        /// range, sometimes well out of it.
        fn loose() -> impl Strategy<Value = Actions> {
            let amount = || -3.0_f32..3.0;
            let gather = prop_oneof![Just(0.0_f32), -3.0_f32..3.0];
            (amount(), amount(), amount(), amount(), amount(), amount(), side(), gather).prop_map(
                |(push, inflate, pinch, smooth, level, plane, side, gather)| Actions {
                    push,
                    inflate,
                    pinch,
                    gather,
                    smooth,
                    level,
                    plane,
                    side,
                },
            )
        }

        fn shape() -> impl Strategy<Value = Shape> {
            prop::sample::select(Shape::ALL.to_vec())
        }

        /// The rule of [`any_brush_by_runs_is_that_brush`], of one brush.
        fn by_runs_is_by_voxels(
            actions: Actions,
            profile: Profile,
            strength: f32,
            adds: bool,
            voxel_size: f32,
        ) -> TestCaseResult {
            let actions = actions.legal();
            prop_assume!(!actions.is_nothing());
            let compound = Compound {
                actions,
                radius: 19.4 * voxel_size,
                strength,
                profile,
                pattern: Pattern::default(),
            };
            let direction = if adds { BrushDirection::Add } else { BrushDirection::Subtract };
            let _ = by_runs_and_by_voxels(&compound, direction, "a brush of any amounts");
            Ok(())
        }

        proptest! {
            // Each case is two strokes on a ball: fewer of them.
            #![proptest_config(ProptestConfig::with_cases(48))]

            /// Whatever the brush is made of and whatever its profile, a
            /// run of voxels at a time it is what it is a voxel at a time,
            /// to the bit.
            #[test]
            fn any_brush_by_runs_is_that_brush(
                actions in loose(),
                shape in shape(),
                plateau in prop_oneof![Just(0.0_f32), 0.0_f32..0.95],
                strength in float_in(0.05..1.0),
                adds in any::<bool>(),
                voxel_size in prop_oneof![Just(1.0_f32), Just(0.0625_f32), float_in(0.1..2.0)],
            ) {
                by_runs_is_by_voxels(actions, Profile { shape, plateau }, strength, adds, voxel_size)?;
            }
        }

        /// The two cases that pull request 72 recorded: a push out with a
        /// pinch and a little smoothing, and a gather with nothing beside it.
        #[test]
        fn a_pinch_and_a_gather_by_runs_are_those_brushes() {
            let pinch = Actions {
                push: -0.9991511,
                pinch: 2.3461907,
                smooth: 0.0016068296,
                ..Actions::default()
            };
            let gather = Actions { gather: 1.0132395, ..Actions::default() };
            let profile = Profile { shape: Shape::Smooth, plateau: 0.0 };
            for (actions, strength) in [(pinch, 0.507989), (gather, 0.05)] {
                by_runs_is_by_voxels(actions, profile, strength, false, 1.0).unwrap();
            }
        }

        proptest! {
            /// Every brush has a family, which is a brush on the field.
            #[test]
            fn every_brush_has_a_family(actions in loose()) {
                prop_assert!(Actions::of(actions.legal().family()).is_some());
            }

            /// Any amounts at all are brought to what a brush can be, and
            /// what already is one is left exactly as it was.
            #[test]
            fn amounts_are_made_legal_and_legal_ones_left_alone(actions in loose()) {
                let legal = actions.legal();
                prop_assert!(legal.is_legal(), "{:?}", legal);
                prop_assert_eq!(legal.legal(), legal);
                if actions.is_legal() {
                    prop_assert_eq!(legal, actions);
                }
                // The push and the inflation keep their signs and their
                // proportion: only their size is brought down.
                prop_assert!(legal.push * actions.push >= 0.0);
                prop_assert!(legal.inflate * actions.inflate >= 0.0);
            }

            /// A weight is a share, whatever the shape, the plateau or the
            /// distance, and is all of it at the middle.
            #[test]
            fn a_profile_gives_a_share(
                shape in shape(),
                plateau in -1.0_f32..2.0,
                distance in 0.0_f32..3.0,
            ) {
                let profile = Profile { shape, plateau };
                let weight = profile.weight(distance);
                prop_assert!((0.0..=1.0).contains(&weight), "{}", weight);
                prop_assert_eq!(profile.weight(0.0), 1.0);
            }
        }

        /// The ball after one stamp of a brush of these amounts, in a
        /// stroke that builds up or in one layer. The stamp's normal leans
        /// off the ball's, so that there is something on both sides of its
        /// plane.
        fn on_a_slope(
            actions: Actions,
            radius: f32,
            direction: BrushDirection,
            in_a_layer: bool,
        ) -> Volume {
            let compound = Compound {
                actions,
                radius,
                strength: 0.6,
                profile: Profile::default(),
                pattern: Pattern::default(),
            };
            let towards = stroke()[0];
            let at = CENTRE + towards * RADIUS;
            let normal = (towards + Vec3::new(0.2, 0.5, -0.3)).normalize();
            let stamp = Stamp::new(at, normal, direction).with_tangent(Vec3::Z);
            let scratch = &mut BrushScratch::new();
            let mut volume = ball();
            if in_a_layer {
                volume.begin_stroke();
                compound.lay_symmetric(
                    &mut volume,
                    &stamp,
                    None,
                    Symmetry::OFF,
                    Vec3::ZERO,
                    &mut Layer::default(),
                    scratch,
                );
            } else {
                compound.apply(&mut volume, &stamp, None, scratch);
            }
            volume
        }

        /// A brush that fills to a plane held 2.4 voxels under the surface,
        /// where the ball falls 2.0 inside the brush, has nothing to fill. A
        /// layer holds its plane there and leaves the ball as it was, either
        /// way. A stamp that builds up holds it a voxel under and no further
        /// (`brush/build_up.rs`), which the ball does fall below, and fills.
        /// With the plane at 1.8 voxels the layer fills too.
        #[test]
        fn a_layer_has_nothing_to_level_to_a_plane_below_all_of_the_surface() {
            let changed = |plane: f32, direction: BrushDirection, in_a_layer: bool| {
                let actions = Actions { level: 0.3, plane, side: Side::Fill, ..Actions::default() };
                let after = on_a_slope(actions, 6.0, direction, in_a_layer);
                crate::testing::voxels_that_differ(&ball(), &after).0
            };
            for direction in DIRECTIONS {
                assert_eq!(changed(-0.4, direction, true), 0, "{direction:?}");
            }
            assert_ne!(changed(-0.4, BrushDirection::Add, false), 0);
            assert_ne!(changed(-0.3, BrushDirection::Add, true), 0);
        }

        proptest! {
            // Each case stamps a ball: fewer of them.
            #![proptest_config(ProptestConfig::with_cases(32))]

            /// The invert key turns round the brushes that say it does, and
            /// no other: stamped on a slope both ways, the fields differ
            /// where [`Actions::is_directional`] says that they do and are
            /// the same to the bit where it says not. In stamps that build
            /// up, and in one layer (issue 440). An amount too small to
            /// show is not drawn, nor a plane so far off the surface that
            /// there is nothing between the two to level: the ball falls
            /// 0.33 of the smallest radius drawn below the stamp's centre,
            /// and more of a larger one, so a plane is drawn to 0.3. See
            /// [`a_layer_has_nothing_to_level_to_a_plane_below_all_of_the_surface`].
            #[test]
            fn the_invert_key_turns_what_says_it_turns(
                parts in proptest::array::uniform6(prop_oneof![Just(0.0_f32), 0.3_f32..=1.0]),
                turned in proptest::array::uniform4(any::<bool>()),
                plane in prop_oneof![Just(0.0_f32), float_in(0.1..=0.3), float_in(-0.3..=-0.1)],
                side in prop_oneof![Just(Side::Both), Just(Side::Fill), Just(Side::Cut)],
                radius in 6.0_f32..12.0,
            ) {
                let [push, inflate, pinch, gather, smooth, level] = parts;
                let signed = |amount: f32, turned: bool| if turned { -amount } else { amount };
                let actions = Actions {
                    push: signed(push, turned[0]),
                    inflate: signed(inflate, turned[1]),
                    pinch: signed(pinch, turned[2]),
                    gather: signed(gather, turned[3]),
                    smooth,
                    level,
                    plane,
                    side,
                }
                .legal();
                for in_a_layer in [false, true] {
                    let [added, taken] = DIRECTIONS
                        .map(|direction| on_a_slope(actions, radius, direction, in_a_layer));
                    prop_assert_eq!(
                        crate::testing::voxels_that_differ(&added, &taken).0 != 0,
                        actions.is_directional(),
                        "{:?}, in a layer {}", actions, in_a_layer
                    );
                }
            }

            /// Whatever a brush is made of, a stamp of it leaves a field
            /// that is still a field (every value within the band), touches
            /// nothing outside its own radius, and touches nothing under a
            /// mask that protects everything.
            #[test]
            fn any_brush_leaves_a_field_and_stays_in_its_radius(
                actions in loose(),
                shape in shape(),
                plateau in 0.0_f32..0.95,
                radius in 3.0_f32..14.0,
                strength in float_in(0.05..=1.0),
                subtract in any::<bool>(),
            ) {
                let compound = Compound {
                    actions: actions.legal(),
                    radius,
                    strength,
                    profile: Profile { shape, plateau },
                    pattern: Pattern::default(),
                };
                let towards = stroke()[0];
                let at = CENTRE + towards * RADIUS;
                let direction =
                    if subtract { BrushDirection::Subtract } else { BrushDirection::Add };
                let stamp = Stamp::new(at, towards, direction).with_tangent(Vec3::Z);
                let fresh = ball();
                let mut volume = ball();
                for _ in 0..3 {
                    compound.apply(&mut volume, &stamp, None, &mut BrushScratch::new());
                }
                for z in 10..90 {
                    for y in 10..90 {
                        for x in 10..90 {
                            let voxel = glam::IVec3::new(x, y, z);
                            let value = volume.sample_voxel(voxel);
                            prop_assert!(
                                (INSIDE..=OUTSIDE).contains(&value),
                                "{} at {} is outside the band",
                                value,
                                voxel
                            );
                            if (voxel.as_vec3() - at).length() >= radius {
                                prop_assert_eq!(
                                    value.to_bits(),
                                    fresh.sample_voxel(voxel).to_bits(),
                                    "changed outside the brush at {}",
                                    voxel
                                );
                            }
                        }
                    }
                }

                let mut masked = ball();
                masked.edit_mask(
                    glam::IVec3::splat(0),
                    glam::IVec3::splat(100),
                    |_, _, _| PROTECTED,
                );
                masked.begin_stroke();
                compound.apply(&mut masked, &stamp, None, &mut BrushScratch::new());
                prop_assert!(masked.end_stroke().is_none(), "a stamp got under the mask");
            }
        }
    }
}

#[cfg(test)]
mod timing {
    use super::*;
    use crate::brush::Brush;

    /// What a stamp of the generic brush costs beside the classic brush it
    /// stands in for: each of the six at radii of 8 and 24 voxels, the
    /// best of five runs of 200 stamps, printed and not asserted. The
    /// application stamps a classic brush with the classic code on the
    /// strength of it (`app/studio.rs`).
    ///
    /// ```text
    /// cargo test --release -p hani-core --lib -- --ignored --nocapture what_a_generic_stamp_costs_beside_a_classic_one
    /// ```
    #[test]
    #[ignore = "a measurement, not a claim: run by hand, in release"]
    fn what_a_generic_stamp_costs_beside_a_classic_one() {
        let centre = Vec3::splat(48.0);
        for kind in BrushKind::ALL {
            let Some(actions) = Actions::of(kind) else {
                continue;
            };
            for radius in [8.0_f32, 24.0] {
                let stamp = Stamp::new(centre + Vec3::Y * 40.0, Vec3::Y, BrushDirection::Add)
                    .with_tangent(Vec3::X);
                let rounds = 200;
                let time = |run: &dyn Fn(&mut Volume, &mut BrushScratch)| {
                    let mut best = f64::MAX;
                    for _ in 0..5 {
                        let mut volume = Volume::new(1.0);
                        volume.seed_sphere(centre, 40.0);
                        let mut scratch = BrushScratch::new();
                        let started = web_time::Instant::now();
                        for _ in 0..rounds {
                            run(&mut volume, &mut scratch);
                        }
                        best =
                            best.min(started.elapsed().as_secs_f64() * 1000.0 / f64::from(rounds));
                    }
                    best
                };
                let brush = Brush {
                    kind,
                    radius,
                    strength: 0.3,
                    falloff: FalloffCurve::default(),
                    pattern: Pattern::default(),
                };
                let compound = Compound {
                    actions,
                    radius,
                    strength: 0.3,
                    profile: Profile::of(FalloffCurve::default()),
                    pattern: Pattern::default(),
                };
                let classic = time(&|volume, scratch| brush.apply(volume, &stamp, scratch));
                let generic =
                    time(&|volume, scratch| compound.apply(volume, &stamp, None, scratch));
                eprintln!(
                    "{kind} at {radius} voxels: classic {classic:.3} ms, generic {generic:.3} ms, \
                     {:+.0}%",
                    (generic / classic - 1.0) * 100.0
                );
            }
        }
    }
}
