// SPDX-License-Identifier: AGPL-3.0-only

//! What a paint stroke catches on the surface: all of what is under the
//! brush, or only what a nearly dry brush or a sponge would pick out.
//!
//! A loaded brush lays its colour over every voxel under it
//! ([`crate::paint::stroke`]), and it is the right tool for a base coat and
//! for detail. A miniature painter has two more ways of
//! putting a brush to a model, and both of them are about what the brush does
//! NOT touch:
//!
//! * **Drybrush.** Most of the paint is wiped off first, and the brush is
//!   dragged lightly across the model. Paint comes off only on what stands
//!   up into the bristles: raised edges, and more on the side of an edge the
//!   brush is coming at. It comes off in streaks, because a dry brush is
//!   separate bristles and not a wet point, and it runs out.
//! * **Sponge.** A torn piece of foam is dabbed on. It leaves a speckle, and
//!   a bit more of it on edges, which is how chipped paint is done.
//!
//! Both are the plain paint stamp with one more question asked of every
//! voxel: does this brush catch here. That question is the lay's
//! [`crate::paint::stroke::Catch`], and `docs/STUDIO-PLAN.md` decision D4
//! is that it is asked by a gate on the brush and is not a tool of its own.
//!
//! # A gate has to give the same answer twice
//!
//! A stroke is hundreds of overlapping stamps, and a voxel under a stroke is
//! under eight or so of them. If each stamp rolled its own dice, a voxel
//! would be painted if ANY of the eight said yes, and a sponge set to cover a
//! tenth of the surface would cover more than half of it. So nothing here is
//! random per stamp. Whether a voxel is caught is a function of where it is,
//! of the shape of the surface there, and of a seed that is fixed for the
//! whole stroke. Two stamps over one voxel agree, and painting over the same
//! place twice within a stroke changes nothing. A second STROKE has a second
//! seed and adds to the first, as a second pass with a real sponge does.
//!
//! The one thing that does differ between the stamps of a stroke is the
//! direction of travel, which a drybrush reads, and the load, which runs
//! down. Both only ever lose paint along the stroke, so a voxel caught early
//! stays caught.
//!
//! # Where on the model the question is asked
//!
//! Paint is written through the whole narrow band and not only at the
//! surface, so that it is still there after the surface has been sculpted a
//! voxel deeper. The gate is therefore asked at the point of the surface
//! nearest each voxel, found by one step down the gradient, and every voxel
//! along a line through the band gets the answer its surface point gets.
//! Without that, the speckle at depth would be a different speckle, and the
//! first smoothing stroke would shuffle it.
//!
//! # What of the shape it asks: the brush as a ball
//!
//! Both read the rolling ball of `paint/ball.rs`, a ball whose radius
//! follows the brush's ([`ball_for`]): half of it, and never under
//! [`BALL_FLOOR_VOXELS`]. A drybrush catches what is convex at that ball's
//! size where the ball can reach it ([`raised`]), so a small brush catches
//! the fine edges and a large one the crests of broad forms as well, on a
//! form of any thickness. A sponge is that ball pressed on: what lies
//! under it, out of its reach ([`shut`]), is spared by as much as its foam
//! does not give, so the larger the sponge the less it gets into crevices,
//! as the maintainer asked on 2026-11-28.
//!
//! Until then both read the field's curvature over one cell times the
//! view's crease gain, which sees an edge a voxel or two wide and nothing
//! broader: on a figure at a fine voxel a drybrush found almost nothing
//! raised ("The dry brush barely works at all"), and a sponge's reach knew
//! nothing of its size.

use contracts::debug_ensures;

use glam::{IVec3, Vec3};

use super::mirror::Asks;
use crate::brick::{BrickCoord, NARROW_BAND};
use crate::brush::behind::Twins;
use crate::brush::{Brush, Stamp, Symmetry};
use crate::mask::free;
use crate::paint::ball::{Rolled, field_read_within};
use crate::paint::far_field::Region;
use crate::paint::field::{PaintField, Rgba, bricks_between};
use crate::paint::stroke::{Pigment, Pressed, dab_box};
use crate::surface;
use crate::volume::Volume;
use crate::volume::corners::{CORNERS, corner_weights};

/// The share of the brush's radius that the ball a drybrush or a sponge
/// reads the shape with is.
pub const BALL_SHARE: f32 = 0.5;

/// The smallest that ball is, in voxels: under two the field cannot say
/// what is convex at its size.
pub const BALL_FLOOR_VOXELS: f32 = 2.0;

/// How deep under the ball, in millimetres, a point is about two thirds out
/// of a sponge's reach.
const SPONGE_DEPTH_MM: f32 = 0.1;

/// The radius of the ball a brush of `radius` reads the shape with, over a
/// field of `voxel` mm. See the module documentation.
#[debug_ensures(ret >= BALL_FLOOR_VOXELS * voxel)]
pub fn ball_for(voxel: f32, radius: f32) -> f32 {
    (BALL_SHARE * radius.max(0.0)).max(BALL_FLOOR_VOXELS * voxel)
}

/// How far a point stands up into a brush whose ball is the one `rolled`
/// was read with, 0 on a flat or in a hollow to 1 on a crest as sharp as
/// the ball or sharper: how convex the surface is at the ball's size, where
/// the ball can reach it from outside. A crest broader than the ball reads
/// in part (a 1 mm crest under a ball of half a millimetre reads a half),
/// so a large brush finds broad forms a small one barely touches; and a
/// form of any thickness has crests (by the ball rolled inside, until
/// round two, a form thinner than the ball had none).
#[debug_ensures((0.0..=1.0).contains(&ret))]
pub fn raised(rolled: Rolled) -> f32 {
    rolled.convex.clamp(0.0, 1.0) * (1.0 - shut(rolled))
}

/// How far out of a ball's reach a point lies, 0 where the ball touches it
/// to 1 deep under it. In millimetres of depth and not in shares of the
/// ball, so that a larger ball, held off at least as far, never reaches
/// further.
#[debug_ensures((0.0..=1.0).contains(&ret))]
pub fn shut(rolled: Rolled) -> f32 {
    1.0 - (-rolled.shut_mm / SPONGE_DEPTH_MM).exp()
}

/// The least a drybrush has to be asked for before it leaves anything. With
/// this above zero a flat, which is raised by nothing, can never be caught
/// however the sliders are set. A brush that paints flats is the loaded
/// brush, and there is a button for it.
const DRY_FLOOR: f32 = 0.02;

/// How much an edge facing away from the stroke catches, against one facing
/// into it. Half: the far side of a ridge still gets some, which is what a
/// real pass leaves and why a painter goes over a model from two directions.
const LEE_SHARE: f32 = 0.5;

/// How far past just caught a drybrush has to be to lay a full touch, in
/// the units `raised` is in: a quarter of the way from a flat to a full
/// edge.
const DRY_RAMP: f32 = 0.25;

/// How wide the soft rim of a sponge's speck is, as a share of the noise's
/// range. The noise crosses about this much in a voxel at a grain of two
/// voxels, so the rim is about a voxel wide there and thinner, in voxels,
/// on a coarser grain.
const SPECK_RIM: f32 = 0.25;

/// How much longer than it is wide one bristle mark is. Value noise is
/// sampled this much more slowly along the stroke than across it.
const STREAK_LENGTH: f32 = 12.0;

/// A nearly dry brush.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drybrush {
    /// How lightly the brush has to touch to leave paint, 0..=1. At 0.2 only
    /// the sharpest edges are caught. At 0.9 every raised form is.
    pub catch: f32,
    /// How broken the marks are, 0..=1. At 0 the paint goes on wherever the
    /// shape says. At 1 it goes on in separate bristle lines.
    pub streak: f32,
    /// How wide one bristle's mark is, in millimetres.
    pub bristle_mm: f32,
}

impl Default for Drybrush {
    fn default() -> Self {
        Self { catch: 0.6, streak: 0.5, bristle_mm: 0.4 }
    }
}

/// A sponge.
///
/// Reworked in stage 4 of `docs/PAINT-RACK.md` to work as a torn foam
/// sponge does on a figure: it prefers what stands up and what faces the
/// light, and keeps out of recesses by as much as its reach says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sponge {
    /// How much of a flat is covered, 0..=1, as a share of its area.
    pub density: f32,
    /// How big one speck is, in millimetres.
    pub grain_mm: f32,
    /// How much more lands on raised edges, 0..=1. At 1 a full edge is
    /// covered whatever the density.
    pub edges: f32,
    /// How far the foam gives, 0..=1: at 1 it presses into every recess
    /// and a recess takes as much as a flat; at 0 it is a rigid ball half
    /// the brush's size, and what that ball cannot reach takes nothing.
    pub reach: f32,
    /// How much it prefers what faces the light, 0..=1: at 1 a face turned
    /// from the light takes nothing.
    pub toward_light: f32,
    /// Toward the light. Up, unless a zenithal says otherwise.
    pub light: Vec3,
    pub foam: Foam,
}

/// The texture of the sponge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Foam {
    /// Small, even specks.
    #[default]
    Fine,
    /// Specks twice the size.
    Coarse,
    /// Specks with ragged edges, as a piece of foam torn off a pack.
    Torn,
    /// No specks: an even coat, thinned by the share the sponge's other
    /// settings give a point. Asked for by the maintainer on 2026-11-27:
    /// "You should be able to turn off the sponge and drybrush
    /// speckles/bristles/etc entirely".
    Smooth,
}

impl Foam {
    pub const ALL: [Foam; 4] = [Foam::Fine, Foam::Coarse, Foam::Torn, Foam::Smooth];

    pub fn label(self) -> &'static str {
        match self {
            Foam::Fine => "Fine",
            Foam::Coarse => "Coarse",
            Foam::Torn => "Torn",
            Foam::Smooth => "Smooth",
        }
    }
}

impl Sponge {
    /// The sponge as it was before stage 4: as much in a recess as on a
    /// flat, no light, fine foam. What the older tests are written for.
    pub const PLAIN: Sponge = Sponge {
        density: 0.35,
        grain_mm: 0.6,
        edges: 0.5,
        reach: 1.0,
        toward_light: 0.0,
        light: Vec3::Y,
        foam: Foam::Fine,
    };
}

impl Default for Sponge {
    /// Out of the recesses for the most part, and not yet minding the
    /// light.
    fn default() -> Self {
        Self { reach: 0.35, ..Self::PLAIN }
    }
}

/// What one stroke fixes from the press to the release: its seed, where it
/// began, and how much is left on a dry brush.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coat {
    /// Fixed for a stroke, different between strokes. See the module
    /// documentation for why it is not per stamp.
    pub seed: u32,
    /// Where the stroke began, in world space. The bristle lines are counted
    /// from here, so that they turn about the stroke and not about the
    /// origin of the world, which may be a long way off.
    pub origin: Vec3,
    /// How much paint is left on the brush, 1 down to 0. The caller runs it
    /// down along the stroke. A sponge does not read it.
    pub load: f32,
}

impl Drybrush {
    /// By how much a point is caught: what reaches it, less what the brush
    /// asks for before it leaves anything.
    fn margin(&self, raised: f32, facing: f32, bristle: f32, load: f32) -> f32 {
        let reach = raised * (LEE_SHARE + (1.0 - LEE_SHARE) * facing.clamp(0.0, 1.0));
        let asked =
            (1.0 - self.catch.clamp(0.0, 1.0)) + self.streak.clamp(0.0, 1.0) * (bristle - 0.5);
        reach * load.clamp(0.0, 1.0) - asked.max(DRY_FLOOR)
    }

    /// How much of a full touch a point takes, 0..=1, for paint that can be
    /// laid in part ([`crate::paint::stroke`]). More than nothing where the
    /// point is caught at all, and more the further the surface stands into
    /// the brush: a drybrush is heaviest on the sharpest edge and fades off
    /// down its sides.
    ///
    /// `raised` is how far the surface stands up there, 0 on a flat to 1 on
    /// a full edge. `facing` is 1 where the surface faces into the stroke,
    /// 0 where it faces away and one half where there is no direction to
    /// face. `bristle` is this point's bristle, 0..1. `load` is the paint
    /// left on the brush.
    ///
    /// Monotone in every argument a painter would call "more": more raised,
    /// more facing, more load and more catch never lose a point that less
    /// had. `a_drybrush_never_loses_a_point_by_being_given_more` holds it,
    /// and the stroke's consistency depends on it.
    #[debug_ensures((0.0..=1.0).contains(&ret), "a share of a full touch")]
    pub fn amount(&self, raised: f32, facing: f32, bristle: f32, load: f32) -> f32 {
        (self.margin(raised, facing, bristle, load) / DRY_RAMP).clamp(0.0, 1.0)
    }

    /// What [`Drybrush::amount`] lays at a point over the bristles, which fall
    /// evenly in 0..1 over the surface: what the catch preview shows is its
    /// mean, since which bristle falls where is drawn afresh each stroke. The
    /// amount at the middle bristle is not it: an edge the middle one just
    /// misses is caught by nearly half of them.
    fn drawn(&self, raised: f32, facing: f32, load: f32) -> Drawn {
        // The margin before its floor on what is asked, and that floor's.
        let bare = Self { streak: 0.0, ..*self };
        let floor = Self { catch: 1.0, ..bare };
        let most = (floor.margin(raised, facing, 0.5, load) / DRY_RAMP).clamp(0.0, 1.0);
        let reach = floor.margin(raised, facing, 0.5, load) + DRY_FLOOR;
        let middle = reach - (1.0 - self.catch.clamp(0.0, 1.0));
        let spread = self.streak.clamp(0.0, 1.0) * 0.5;
        Drawn {
            from: (middle - spread) / DRY_RAMP,
            to: (middle + spread) / DRY_RAMP,
            most,
            of: 1.0,
        }
    }
}

/// How much is laid at a point where that hangs on which bristle or speck
/// falls there: `of` times a number that falls evenly between `from` and `to`,
/// held to 0..=`most`.
#[derive(Debug, Clone, Copy)]
struct Drawn {
    from: f32,
    to: f32,
    most: f32,
    of: f32,
}

impl Drawn {
    /// The same wherever the bristles and the specks fall.
    fn always(amount: f32) -> Self {
        Self { from: amount, to: amount, most: 1.0, of: 1.0 }
    }

    /// On average over the bristles or the specks (arithmetic).
    #[debug_ensures((0.0..=1.0).contains(&ret), "a share of a full touch")]
    fn mean(self) -> f32 {
        let Self { from, to, most, of } = self;
        if to - from < 1e-3 {
            return of * ((from + to) * 0.5).clamp(0.0, most);
        }
        let below = |at: f32| {
            let held = at.clamp(0.0, most);
            held * held * 0.5 + most * (at - held).max(0.0)
        };
        of * ((below(to) - below(from)) / (to - from)).clamp(0.0, most)
    }

    /// How often no more than `amount` is laid.
    fn within(self, amount: f32) -> f32 {
        let Self { from, to, most, of } = self;
        if amount >= of * most {
            return 1.0;
        }
        let at = amount / of;
        if to - from < 1e-3 {
            return f32::from(u8::from((from + to) * 0.5 <= at));
        }
        ((at - from) / (to - from)).clamp(0.0, 1.0)
    }

    /// The most of several on average, where the bristles or the specks of
    /// each fall on their own: more than the most of their averages, which was
    /// 0.39 of a coat short at a vertex where eight sponges meet (the review of
    /// pull request 849). It is what is laid at the
    /// least, and past that how often any of them lays more.
    #[debug_ensures((0.0..=1.0).contains(&ret), "a share of a full touch")]
    fn most_of(all: &[Self]) -> f32 {
        const STEPS: u8 = 16;
        if let [one] = all {
            return one.mean();
        }
        let greatest = |end: fn(&Self) -> f32| {
            all.iter().map(|one| one.of * end(one).clamp(0.0, one.most)).fold(0.0, f32::max)
        };
        let (least, most) = (greatest(|one| one.from), greatest(|one| one.to));
        let step = (most - least) / f32::from(STEPS);
        let more: f32 = (0..STEPS)
            .map(|at| least + (f32::from(at) + 0.5) * step)
            .map(|amount| 1.0 - all.iter().map(|one| one.within(amount)).product::<f32>())
            .sum();
        (least + more * step).clamp(0.0, 1.0)
    }
}

impl Sponge {
    /// The share of the surface a sponge covers at a point: the specks
    /// below it are caught. `raised` is how far the surface stands up into
    /// the sponge there ([`raised`], 0 to 1 on a full edge), `under` how far
    /// out of its reach it lies ([`shut`], 0 where the sponge's ball touches
    /// to 1 deep under it), and `facing` how squarely it faces the light
    /// (the dot of its normal with the light). A speck is uniform in 0..1
    /// over the surface, so on a flat facing the light the share caught is
    /// the density.
    #[debug_ensures(ret >= 0.0)]
    pub fn share(&self, raised: f32, under: f32, facing: f32) -> f32 {
        let density = self.density.clamp(0.0, 1.0);
        let share = density + (1.0 - density) * self.edges.clamp(0.0, 1.0) * raised.clamp(0.0, 1.0);
        // What the ball cannot reach is spared, by as much as the foam does
        // not give.
        let share = share * (1.0 - (1.0 - self.reach.clamp(0.0, 1.0)) * under.clamp(0.0, 1.0));
        let lit = (facing.clamp(-1.0, 1.0) + 1.0) * 0.5;
        share * (1.0 - self.toward_light.clamp(0.0, 1.0) * (1.0 - lit))
    }

    /// How much of a full touch a point takes, 0..=1, for paint that can be
    /// laid in part ([`crate::paint::stroke`]). A speck has a soft rim and
    /// not a staircase: full inside it, nothing outside, and part of a
    /// touch about where [`Sponge::share`] draws the line. The rim is laid so that a
    /// share of everything is still everything and a share of nothing is
    /// still nothing.
    #[debug_ensures((0.0..=1.0).contains(&ret), "a share of a full touch")]
    pub fn amount(&self, raised: f32, under: f32, facing: f32, speck: f32) -> f32 {
        let share = self.share(raised, under, facing);
        if self.foam == Foam::Smooth {
            // No specks: the share itself, as a thinner coat.
            return share.clamp(0.0, 1.0);
        }
        ((share * (1.0 + SPECK_RIM) - speck) / SPECK_RIM).clamp(0.0, 1.0)
    }

    /// What [`Sponge::amount`] lays at a point over the specks, which fall
    /// evenly in 0..1 over the surface: what the catch preview shows is its
    /// mean, since which speck falls where is drawn afresh each stroke. The
    /// share itself for a smooth sponge; for a speckled one, the amount's ramp
    /// over the specks.
    fn drawn(&self, raised: f32, under: f32, facing: f32) -> Drawn {
        let share = self.share(raised, under, facing).clamp(0.0, 1.0);
        if self.foam == Foam::Smooth {
            return Drawn::always(share);
        }
        let top = share * (1.0 + SPECK_RIM);
        Drawn { from: (top - 1.0) / SPECK_RIM, to: top / SPECK_RIM, most: 1.0, of: 1.0 }
    }
}

/// The directions a gate's pattern is laid out along: the stroke, across it,
/// and out of the surface.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    origin: Vec3,
    along: Vec3,
    across: Vec3,
    out: Vec3,
}

impl Frame {
    pub(super) fn of(stamp: &Stamp, origin: Vec3) -> Self {
        let out = stamp.normal.normalize_or(Vec3::Z);
        // The stroke's direction, laid into the surface. A stroke that has
        // not travelled, or is travelling straight in, has none: then any
        // direction across the surface does, and the same one each time.
        let lying = stamp.tangent - out * stamp.tangent.dot(out);
        let along = if lying.length_squared() > 1e-12 {
            lying.normalize()
        } else {
            out.any_orthonormal_vector()
        };
        Self { origin, along, across: out.cross(along), out }
    }

    /// Which bristle a point is under, as a number in 0..1 that is nearly
    /// constant along the stroke and changes from bristle to bristle across
    /// it.
    pub(super) fn bristle(&self, world: Vec3, dry: Drybrush, seed: u32) -> f32 {
        let width = dry.bristle_mm.max(1e-3);
        let from = world - self.origin;
        // Evened like the sponge's, so that "streak" takes the same share of
        // bristles off the brush at every setting of "catch".
        evened(value_noise(
            Vec3::new(
                from.dot(self.along) / (width * STREAK_LENGTH),
                from.dot(self.across) / width,
                from.dot(self.out) / width,
            ),
            seed,
        ))
    }

    /// The sponge's texture at a point, uniform in 0..1.
    ///
    /// Fixed in the world and not in the stroke's frame: a sponge has no
    /// direction, and a pattern that turned with the stroke would give one
    /// voxel two answers from two stamps of a curving stroke. It does not
    /// read the frame at all, and is here beside `bristle` so that the two
    /// gates are fed the same way.
    pub(super) fn speck(world: Vec3, sponge: Sponge, seed: u32) -> f32 {
        let grain = sponge.grain_mm.max(1e-3);
        let at = TURNED * (world / grain);
        match sponge.foam {
            Foam::Fine => evened(value_noise(at, seed)),
            Foam::Coarse => evened(value_noise(at * 0.5, seed)),
            // The same noise, read where a coarser noise pushes it: the
            // share under a threshold is the same, and the edges are torn.
            Foam::Torn => {
                let push = |offset: u32| value_noise(at * 0.35, seed.wrapping_add(offset)) - 0.5;
                let warp = Vec3::new(push(101), push(202), push(303)) * 2.5;
                evened(value_noise(at + warp, seed))
            }
            // No texture: everywhere the sponge's share reaches is caught.
            Foam::Smooth => 0.0,
        }
    }
}

/// A fixed turn put on a sponge's texture before it is sampled.
///
/// Without it a flat face of the model that lies along the world's axes,
/// which on a printed part is most of them, can cut the noise exactly on one
/// of its lattice planes. There the noise is a blend of four numbers and
/// not eight, it bunches less, and a sponge set to cover 60% of the face
/// covered 50% of it: measured, on the top of the test cube, before this was
/// here. Turned, no axis of the world is an axis of the lattice.
///
/// Orthonormal, from the 3-4-5 triangle twice over, so it is exact in
/// decimal and changes no distance.
const TURNED: glam::Mat3 = glam::Mat3::from_cols(
    Vec3::new(0.36, -0.8, 0.48),
    Vec3::new(0.48, 0.6, 0.64),
    Vec3::new(-0.8, 0.0, 0.6),
);

/// Scratch a gated stamp works in, kept by the caller so that a stroke does
/// not allocate once it is under way.
#[derive(Default)]
pub struct CatchScratch {
    /// The catch preview's: the mesher's scratch, a brick at a time, and
    /// what the preview gathers before it asks the relief.
    mesh: crate::mesh::MeshScratch,
    preview: PreviewScratch,
    /// What is known of where the model is its own mirror image.
    twins: Twins,
}

/// What the catch preview gathers from the mesher before it asks the
/// relief: the voxels whose paint the drawn vertices show, each with its
/// foot, and the vertices with their eight corners and weights.
#[derive(Default)]
struct PreviewScratch {
    /// Each voxel of the brick's apron asked, once: where in `under` it is,
    /// and which were asked, to put back.
    asked: Vec<u32>,
    touched: Vec<u32>,
    /// The paint each voxel asked holds.
    under: Vec<Rgba>,
    /// What is asked of the voxels by each of the dab's twins that lays
    /// anything there.
    feet: Vec<Asked>,
    /// What each of `feet` lays.
    laid: Vec<Drawn>,
    /// The most that is laid on each voxel on average, and then what it
    /// changes.
    most: Vec<f32>,
    /// Each vertex in the brick: where it is in `vertices`.
    seen: Vec<u32>,
    /// Each vertex: where it is, and its cell's corners with their weights.
    vertices: Vec<(Vec3, [(u32, f32); 8])>,
    /// Each triangle, into `vertices`.
    triangles: Vec<[u32; 3]>,
}

/// What the catch preview asks of a voxel one of the dab's twins reaches:
/// where in `under` it is, where the ball is read and the way the surface
/// faces in the room, what of the brush reaches it there (falloff, pressure
/// and mask), and the pattern's weight there.
#[derive(Clone, Copy)]
struct Asked {
    voxel: u32,
    rolled_at: Vec3,
    normal: Vec3,
    reach: f32,
    pattern: f32,
}

/// One twin of the dab a catch preview stands for, the dab itself among them.
struct Twin {
    asks: Asks,
    pressed: Pressed,
    /// The box of voxels it lies in.
    lo: IVec3,
    hi: IVec3,
    /// Whether it reads the ball where the dab itself does.
    image: bool,
}

/// The one dab a catch preview stands for: the brush set down at the
/// pointer as the first stamp of a stroke is, what is on it, and the symmetry
/// it is laid with, about `centre`.
#[derive(Debug, Clone, Copy)]
pub struct Dab {
    pub brush: Brush,
    pub stamp: Stamp,
    pub pigment: Pigment,
    pub symmetry: Symmetry,
    pub centre: Vec3,
}

impl Dab {
    /// A plain dab: a paint brush of `radius` with the default falloff and
    /// no pattern, square to the surface at `centre`, pressed fully, of black at
    /// full opacity, and no symmetry.
    pub fn plain(volume: &Volume, centre: Vec3, radius: f32) -> Self {
        let brush = Brush { kind: crate::brush::BrushKind::Paint, radius, ..Brush::default() };
        let normal = volume.gradient_world(centre);
        let stamp = Stamp::new(centre, normal, crate::brush::BrushDirection::Add);
        Self {
            brush,
            stamp,
            pigment: Pigment::default(),
            symmetry: Symmetry::OFF,
            centre: Vec3::ZERO,
        }
    }
}

impl std::fmt::Debug for CatchScratch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CatchScratch").finish_non_exhaustive()
    }
}

impl CatchScratch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Nothing is previewed for now: what is kept from one place of the brush
    /// to the next for speed is let go.
    pub fn rest(&mut self) {
        self.twins.rest();
    }

    /// How many bricks something is kept of for the next place.
    pub fn held(&self) -> usize {
        self.twins.held()
    }
}

/// What a drybrush or a sponge would catch under the brush, as the part of
/// the drawn surface it would land on: the mesher's own triangles, each
/// corner with how much paint would be seen to come there, or to go under an
/// eraser.
/// What the application draws under the brush, so that what a stroke will
/// hit is seen before it is made.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CatchMesh {
    /// Vertices of the mesh the mesher draws, world units, exactly.
    pub points: Vec<Vec3>,
    /// The paint one dab adds at each vertex, or an eraser takes off, 0..=1
    /// ([`Pigment`]'s `changes`): what the dab and its twins lay at the eight
    /// corners of the vertex's cell (falloff, pressure, mask, pattern, catch
    /// and opacity) over what is there, blended by where the
    /// vertex is in it as the mesh shows paint
    /// (`PaintField::rgba_weighted_at_cells`).
    pub amounts: Vec<f32>,
    /// Three indices into `points` a triangle, wound as the mesher winds
    /// them: those with paint at any corner.
    pub triangles: Vec<[u32; 3]>,
}

impl CatchMesh {
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }
}

impl Volume {
    /// Where on the surface one `dab` of a drybrush would leave paint, and
    /// how much, asked as a stroke asks it ([`Drybrush::amount`]), with a
    /// full load and no direction of travel: what the brush catches whichever
    /// way it is drawn, on average over its bristles.
    /// See [`CatchMesh`].
    ///
    /// Asked for by the maintainer on 2026-11-25: "dry brushes need to show
    /// how high you are above a surface so you can see what parts you are
    /// gonna hit."
    pub fn drybrush_would_catch(
        &self,
        dab: &Dab,
        dry: Drybrush,
        scratch: &mut CatchScratch,
    ) -> CatchMesh {
        self.would_catch(dab, scratch, |up, _, _| dry.drawn(up, 0.5, 1.0))
    }

    /// Where on the surface one `dab` of a sponge would leave paint, and
    /// how much: more on what stands up, less in a recess out of its ball's
    /// reach by as little as its foam gives, and less on what faces from
    /// the light. The specks themselves are laid from a seed each stroke
    /// draws afresh, so what is shown is what they lay on average and not
    /// where each will fall. See [`CatchMesh`].
    ///
    /// Asked for by the maintainer on 2026-11-27, beside the drybrush's.
    pub fn sponge_would_catch(
        &self,
        dab: &Dab,
        sponge: Sponge,
        scratch: &mut CatchScratch,
    ) -> CatchMesh {
        self.would_catch(dab, scratch, |up, under, normal| {
            sponge.drawn(up, under, normal.dot(sponge.light))
        })
    }

    /// The triangles of the drawn surface under the ring that a stroke
    /// would lay any paint on, with what the mesh would show at each of
    /// their corners.
    ///
    /// Issue 240. Until 2026-11-30 this was a square a voxel across at a
    /// point of the surface for each voxel of a layer, turned its own way:
    /// squares at points of a tilted surface cannot tile it, since the
    /// surface a column of voxels stands for is wider than a voxel by one
    /// over the cosine of the tilt (arithmetic), so the squares overlapped
    /// in zigzag rows with gaps between, stood off a curve like scales, and
    /// were drawn in mid air where the field did not reach the surface (a
    /// soft join's gap) and missing where it stepped over it (a steep
    /// stroke). Seen on a screen by the maintainer and the lead. The
    /// mesher's quads tile the drawn surface exactly, at any tilt and on
    /// any field, so the preview is now those quads, tinted: from the
    /// mesher itself ([`Volume::brick_surface_within`]), of only the part
    /// of each brick under the ring.
    ///
    /// What each corner is tinted by is what one dab lays, asked as the
    /// stroke asks it (`PaintStroke::stamp_symmetric`), voxel by voxel at
    /// each voxel's [`surface::foot`]: the brush's falloff and pressure and
    /// which way the surface faces (`stroke::Pressed`), the mask, the
    /// pattern, what the surface catches, and the pigment's opacity; at the
    /// eight corners of the vertex's cell, blended as the mesh blends paint. What is shown is
    /// what the mesh would show after the dab. Until the third review of
    /// pull request 248 the falloff and the opacity were left out (as on
    /// main): a drybrush on a box's edge showed 0.41 at the ring's rim
    /// where a dab laid 0.03, and a sponge a flat 0.48 over a ball where a
    /// dab laid 0.66 falling to 0.12 (the reviewer's measures). The asking is the most of the cost (on
    /// the edge of a box at 0.25 mm a voxel, 0.37 ms a 2 mm brush with it
    /// and 0.19 without, 1.86 and 0.98 at 5 mm; measured), so it is asked
    /// once a voxel across the bricks, on every core.
    /// Asked once at a
    /// vertex instead, with the mesh's normal, it showed nothing on a box's
    /// edge (the mesher cuts the edge's corner, and on the cut the ball
    /// finds nothing raised); asked at the nearest corner, what an edge
    /// showed hung on which of two corners as near as each other won.
    fn would_catch(
        &self,
        dab: &Dab,
        scratch: &mut CatchScratch,
        drawn: impl Fn(f32, f32, Vec3) -> Drawn + Sync,
    ) -> CatchMesh {
        use rayon::prelude::*;
        let voxel_size = self.voxel_size();
        let mut caught = CatchMesh::default();
        let Dab { brush, stamp, pigment, symmetry, centre } = *dab;
        let radius = brush.radius;
        if radius <= 0.0 || pigment.opacity <= 0.0 {
            return caught;
        }
        let CatchScratch { mesh, preview, twins: known } = scratch;
        let ball = ball_for(voxel_size, radius);
        // As `PaintStroke::stamp_symmetric` lays the first stamp of a stroke.
        let stamp = crate::brush::facing::on_its_side(self, &stamp, radius);
        known.start();
        let within = field_read_within(voxel_size, ball) / voxel_size + NARROW_BAND;
        let twins: Vec<Twin> = symmetry
            .twins(centre)
            .stamps(&stamp)
            .map(|(flip, twin)| {
                let asks = Asks::of(&stamp, &twin, flip, voxel_size);
                let (lo, hi) = dab_box(self, &brush, &asks);
                let pressed = Pressed::new(self, &brush, &twin, &asks, known);
                let image = asks
                    .flip
                    .is_some_and(|flip| known.alike.round(self, flip, &[(lo, hi)], within)[0]);
                Twin { asks, pressed, lo, hi, image }
            })
            .collect();
        // Nothing is shown until the relief under every ring is worked out,
        // in the background if it is worked out there: asked for, all of it
        // together, and shown once it arrives. See `paint/ball.rs`.
        let read: Vec<Region> = twins
            .iter()
            .filter(|twin| !twin.image)
            .map(|twin| Region {
                lo: twin.lo.as_vec3() * voxel_size,
                hi: twin.hi.as_vec3() * voxel_size,
            })
            .collect();
        let mut ready = true;
        for over in &read {
            ready &= self.relief_ready(ball, over.lo, over.hi);
        }
        if !ready {
            return caught;
        }
        let relief = self.relief_over(ball, &read);
        let pattern: Vec<_> =
            twins.iter().map(|twin| brush.pattern.prepare(voxel_size, &twin.asks.stamp)).collect();
        let mask = self.mask();
        let PreviewScratch { asked, touched, under, feet, laid, most, seen, vertices, triangles } =
            preview;
        asked.resize(crate::brick::APRON_VOXELS, u32::MAX);
        under.clear();
        feet.clear();
        vertices.clear();
        triangles.clear();
        // A triangle with a corner in a ring has its cells within a voxel
        // of its box, and its quad's own cell, the highest of the four,
        // within a voxel above that: those quads are made, of the cells
        // from a voxel below those, each by the brick that owns it, of
        // only that part of the brick.
        let cells: Vec<(IVec3, IVec3)> =
            twins.iter().map(|twin| (twin.lo - IVec3::splat(2), twin.hi + IVec3::ONE)).collect();
        let mut coords: Vec<BrickCoord> = cells
            .iter()
            .flat_map(|(lo, hi)| {
                bricks_between(
                    BrickCoord::containing(*lo).0,
                    BrickCoord::containing(*hi + IVec3::ONE).0,
                )
            })
            .collect();
        coords.sort_unstable_by_key(|coord| (coord.0.z, coord.0.y, coord.0.x));
        coords.dedup();
        let last_cell = IVec3::splat(crate::brick::APRON_DIM as i32 - 2);
        for coord in coords {
            let low = coord.apron_origin();
            // The box round what of the brick is under any of them.
            let Some((from, to)) = cells
                .iter()
                .map(|(lo, hi)| ((*lo - low).max(IVec3::ZERO), (*hi - low).min(last_cell)))
                .filter(|(from, to)| from.cmple(*to).all())
                .reduce(|(from, to), (lo, hi)| (from.min(lo), to.max(hi)))
            else {
                continue;
            };
            let Some((gathered_lo, gathered_hi)) = self.brick_surface_within(coord, from, to, mesh)
            else {
                continue;
            };
            let nets = &mesh.surface_nets;
            let apron = mesh.apron.samples();
            let sample = |voxel: IVec3| {
                let local = voxel - low;
                if local.cmpge(gathered_lo).all() && local.cmple(gathered_hi).all() {
                    apron[crate::brick::apron_index(
                        local.x as usize,
                        local.y as usize,
                        local.z as usize,
                    )]
                } else {
                    self.sample_voxel(voxel)
                }
            };
            let origin = low.as_vec3();
            seen.clear();
            seen.resize(nets.positions.len(), u32::MAX);
            for triangle in nets.indices.as_chunks::<3>().0 {
                let corners = triangle.map(|index| {
                    let index = index as usize;
                    if seen[index] != u32::MAX {
                        return seen[index];
                    }
                    // As `mesh_apron` places the vertex and `mesh_brick`
                    // blends its cell's corners.
                    let world = (Vec3::from_array(nets.positions[index]) + origin) * voxel_size;
                    let cell = nets.surface_points[index];
                    let cell = low + IVec3::new(cell[0] as i32, cell[1] as i32, cell[2] as i32);
                    let mut corners = [(u32::MAX, 0.0); 8];
                    // A cell with a corner in the box of one of them.
                    if twins.iter().any(|twin| {
                        cell.cmpge(twin.lo - IVec3::ONE).all() && cell.cmple(twin.hi).all()
                    }) {
                        let within =
                            (world / voxel_size - cell.as_vec3()).clamp(Vec3::ZERO, Vec3::ONE);
                        let weights = corner_weights(within);
                        for (bit, weight) in weights.into_iter().enumerate() {
                            if weight <= 0.0 {
                                continue;
                            }
                            let voxel = cell + CORNERS[bit];
                            let local = (voxel - low).as_uvec3();
                            let slot = crate::brick::apron_index(
                                local.x as usize,
                                local.y as usize,
                                local.z as usize,
                            );
                            if asked[slot] == u32::MAX {
                                // As the stroke asks it: in the stamp's
                                // box, in the band, what of the brush
                                // reaches the voxel, at the voxel's foot.
                                let at = under.len() as u32;
                                under.push(self.paint().at(voxel));
                                asked[slot] = at;
                                let position = voxel.as_vec3() * voxel_size;
                                let value = sample(voxel);
                                let free = if PaintField::paintable(value) {
                                    free(mask.at(voxel))
                                } else {
                                    0.0
                                };
                                let mut slope = None;
                                for (twin, pattern) in twins.iter().zip(&pattern) {
                                    if free <= 0.0
                                        || voxel.cmplt(twin.lo).any()
                                        || voxel.cmpgt(twin.hi).any()
                                    {
                                        continue;
                                    }
                                    let asks = &twin.asks;
                                    let position = asks.position(voxel, position, voxel_size);
                                    let mut sloped = || {
                                        asks.slope(*slope.get_or_insert_with(|| {
                                            surface::gradient(sample, voxel)
                                        }))
                                    };
                                    let reach =
                                        twin.pressed.lays(voxel, position, &mut sloped) * free;
                                    if reach <= 0.0 {
                                        continue;
                                    }
                                    let foot = asks.foot(voxel, value, sloped());
                                    feet.push(Asked {
                                        voxel: at,
                                        rolled_at: asks.rolled_at(foot.at, twin.image),
                                        normal: asks.in_room(foot.normal),
                                        reach,
                                        pattern: pattern.weight(position),
                                    });
                                }
                                touched.push(slot as u32);
                            }
                            corners[bit] = (asked[slot], weight);
                        }
                    }
                    seen[index] = vertices.len() as u32;
                    vertices.push((world, corners));
                    seen[index]
                });
                triangles.push(corners);
            }
            for slot in touched.drain(..) {
                asked[slot as usize] = u32::MAX;
            }
        }
        // What a stroke lays at each voxel asked: the most of the cost, on
        // every core, 256 at least to a core. Asked on this thread alone
        // below 512, 5 mm at 0.25 mm a voxel took 2.12 to 3.51 ms against
        // 1.93 (measured, `what_the_surface_test_costs_the_preview`), and
        // 2 mm was no cheaper.
        feet.par_iter()
            .with_min_len(256)
            .map(|Asked { rolled_at, normal, reach, pattern, .. }| {
                let rolled = relief.rolled(*rolled_at * voxel_size, ball);
                let drawn = drawn(raised(rolled), shut(rolled), *normal);
                Drawn { of: (reach * pattern).clamp(0.0, 1.0), ..drawn }
            })
            .collect_into_vec(laid);
        // Where two of them meet a stroke keeps the most, and lays that over
        // what is there. Those of one voxel are beside each other.
        most.clear();
        most.resize(under.len(), 0.0);
        let mut from = 0;
        for one in feet.chunk_by(|one, next| one.voxel == next.voxel) {
            let to = from + one.len();
            most[one[0].voxel as usize] = Drawn::most_of(&laid[from..to]);
            from = to;
        }
        let holds = self.layers().active_holds();
        for (most, under) in most.iter_mut().zip(under.iter()) {
            *most = pigment.changes(holds, *under, *most);
        }
        let shown: Vec<f32> = vertices
            .iter()
            .map(|(_, corners)| {
                corners
                    .iter()
                    .filter(|(at, _)| *at != u32::MAX)
                    .map(|(at, weight)| most[*at as usize] * weight)
                    .sum::<f32>()
                    .min(1.0)
            })
            .collect();
        let mut placed = vec![u32::MAX; vertices.len()];
        for triangle in triangles.iter() {
            if triangle.iter().all(|index| shown[*index as usize] <= 0.0) {
                continue;
            }
            caught.triangles.push(triangle.map(|index| {
                let index = index as usize;
                if placed[index] == u32::MAX {
                    placed[index] = caught.points.len() as u32;
                    caught.points.push(vertices[index].0);
                    caught.amounts.push(shown[index]);
                }
                placed[index]
            }));
        }
        caught
    }
}

/// One octave of value noise in 0..1: a hash at each lattice point, blended
/// between them. Smooth, so that a threshold on it cuts blobs and not dust.
fn value_noise(p: Vec3, seed: u32) -> f32 {
    let base = p.floor();
    let f = p - base;
    let t = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let (x, y, z) = (base.x as i32, base.y as i32, base.z as i32);
    let corner = |dx: i32, dy: i32, dz: i32| {
        (hash(x + dx, y + dy, z + dz, seed) >> 8) as f32 / (1 << 24) as f32
    };
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let c00 = lerp(corner(0, 0, 0), corner(1, 0, 0), t.x);
    let c10 = lerp(corner(0, 1, 0), corner(1, 1, 0), t.x);
    let c01 = lerp(corner(0, 0, 1), corner(1, 0, 1), t.x);
    let c11 = lerp(corner(0, 1, 1), corner(1, 1, 1), t.x);
    lerp(lerp(c00, c10, t.y), lerp(c01, c11, t.y), t.z)
}

/// An integer hash of a lattice point and a seed. The mixing steps are the
/// finaliser of MurmurHash3, which is public domain.
fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut h = seed
        ^ (x as u32).wrapping_mul(0x9e37_79b1)
        ^ (y as u32).wrapping_mul(0x85eb_ca6b)
        ^ (z as u32).wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

/// Value noise is a blend of eight uniform numbers, so it bunches round one
/// half: a threshold at 0.35 would catch far less than 35% of a surface.
/// This maps a noise value to the share of all noise values below it, which
/// is uniform, so that a sponge's density is a share of area.
///
/// The table is the measured distribution, in twentieths, and
/// `the_evening_table_is_the_noises_own_distribution` measures it again.
fn evened(noise: f32) -> f32 {
    let scaled = noise.clamp(0.0, 1.0) * (QUANTILES.len() - 1) as f32;
    let index = (scaled as usize).min(QUANTILES.len() - 2);
    let within = scaled - index as f32;
    QUANTILES[index] + (QUANTILES[index + 1] - QUANTILES[index]) * within
}

/// The share of value noise that falls below each twentieth of its range.
/// Filled in from the measurement the test repeats.
const QUANTILES: [f32; 21] = [
    0.0, 0.0019, 0.0098, 0.0274, 0.0576, 0.1021, 0.1623, 0.2360, 0.3227, 0.4164, 0.5133, 0.6106,
    0.7022, 0.7840, 0.8520, 0.9071, 0.9472, 0.9740, 0.9908, 0.9983, 1.0,
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brush::MirrorAxis;

    /// The share of value noise below each twentieth, measured.
    fn measured_quantiles() -> [f32; 21] {
        let mut counts = [0_u64; 21];
        let mut total = 0_u64;
        // Off the lattice in every axis, over several seeds, so that the
        // figure is the noise's and not one seed's.
        for seed in [1_u32, 77, 4242, 90_001] {
            for i in 0..60 {
                for j in 0..60 {
                    for k in 0..60 {
                        let p =
                            Vec3::new(i as f32, j as f32, k as f32) * 0.173 + Vec3::splat(0.031);
                        let noise = value_noise(p, seed);
                        assert!((0.0..=1.0).contains(&noise), "noise left 0..1: {noise}");
                        for (index, count) in counts.iter_mut().enumerate() {
                            if noise < index as f32 / 20.0 {
                                *count += 1;
                            }
                        }
                        total += 1;
                    }
                }
            }
        }
        let mut quantiles = [0.0; 21];
        for (quantile, count) in quantiles.iter_mut().zip(counts) {
            *quantile = count as f32 / total as f32;
        }
        quantiles[20] = 1.0;
        quantiles
    }

    const VOXEL: f32 = 0.5;
    const HALF: f32 = 12.0;

    /// A cube of side 24 mm about the origin: six flats, twelve sharp edges.
    fn cube() -> Volume {
        let mut volume = Volume::new(VOXEL);
        let reach = Vec3::splat(HALF + NARROW_BAND * VOXEL * 2.0);
        volume.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - Vec3::splat(HALF);
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / VOXEL).clamp(crate::brick::INSIDE, crate::brick::OUTSIDE)
        });
        volume
    }

    /// A drybrush shows the edge of a cube and not the middle of its face,
    /// and given more catch it never shows less.
    #[test]
    fn a_drybrush_shows_what_it_would_catch() {
        let volume = cube();
        let mut scratch = CatchScratch::new();
        let at_edge = Vec3::new(HALF, HALF, 0.0);
        let mid_face = Vec3::new(0.0, HALF, 0.0);
        let light = Drybrush { catch: 0.4, ..Drybrush::default() };
        let edge =
            volume.drybrush_would_catch(&Dab::plain(&volume, at_edge, 2.0), light, &mut scratch);
        let face =
            volume.drybrush_would_catch(&Dab::plain(&volume, mid_face, 2.0), light, &mut scratch);
        assert!(edge.triangles.len() > 5, "the edge caught {} triangles", edge.triangles.len());
        assert!(face.is_empty(), "the middle of a face caught {} triangles", face.triangles.len());
        let mut last = 0;
        for catch in [0.2, 0.4, 0.6, 0.8, 1.0] {
            let dry = Drybrush { catch, ..Drybrush::default() };
            let shown =
                volume.drybrush_would_catch(&Dab::plain(&volume, at_edge, 3.0), dry, &mut scratch);
            let shown = shown.triangles.len();
            assert!(shown >= last, "catch {catch} showed {shown}, less than {last}");
            last = shown;
        }
        // A corner of a triangle shows paint laid at the corners of its
        // cell, each within the ring: within the ring and the cell's
        // diagonal; and a triangle with such a corner reaches a cell's
        // diagonal further.
        let reach = 2.0 + VOXEL * 3.0_f32.sqrt() * 2.0;
        for (at, amount) in edge.points.iter().zip(&edge.amounts) {
            assert!((0.0..=1.0).contains(amount) && at.distance(at_edge) <= reach);
        }
    }

    /// A sponge shows the share it would cover: on a flat facing the light
    /// its density, more on an edge the more it favours edges, and nothing
    /// on a face turned from the light when it wants the light wholly.
    #[test]
    fn a_sponge_shows_what_it_would_catch() {
        let volume = cube();
        let mut scratch = CatchScratch::new();
        let top = Vec3::new(0.0, 0.0, HALF);
        let edge = Vec3::new(HALF, HALF, 0.0);
        let even = Sponge { density: 0.4, edges: 0.0, reach: 1.0, light: Vec3::Z, ..Sponge::PLAIN };
        let flat = volume.sponge_would_catch(&Dab::plain(&volume, top, 2.0), even, &mut scratch);
        assert!(flat.triangles.len() > 5, "the flat showed {} triangles", flat.triangles.len());
        let mut inner = 0;
        for (at, amount) in flat.points.iter().zip(&flat.amounts) {
            assert!(at.distance(top) <= 2.0 + VOXEL * 3.0_f32.sqrt());
            // Every corner of its cell is within the ring: its density
            // as the brush's falloff gives it there.
            if at.distance(top) < 2.0 - VOXEL * 2.0 {
                inner += 1;
                let wanted =
                    0.4 * crate::brush::FalloffCurve::Smooth.weight(at.distance(top) / 2.0);
                assert!(
                    (amount - wanted).abs() < 0.05,
                    "a flat point showed {amount}, not {wanted}"
                );
            }
        }
        assert!(inner > 5, "{inner} points well inside the ring");
        let most = |shown: &CatchMesh| shown.amounts.iter().copied().fold(0.0, f32::max);
        let plain =
            most(&volume.sponge_would_catch(&Dab::plain(&volume, edge, 2.0), even, &mut scratch));
        let edgy = Sponge { edges: 1.0, ..even };
        let favoured =
            most(&volume.sponge_would_catch(&Dab::plain(&volume, edge, 2.0), edgy, &mut scratch));
        // The mesh blends a vertex's cell's eight corners, so the share of
        // the edge's own voxels is spread over the cells about the edge.
        assert!(favoured > plain + 0.1, "edges 1 showed {favoured} on an edge, edges 0 {plain}");
        // The bottom face looks straight away from a light overhead.
        let shy = Sponge { toward_light: 1.0, ..even };
        let bottom = Vec3::new(0.0, 0.0, -HALF);
        let away = volume.sponge_would_catch(&Dab::plain(&volume, bottom, 2.0), shy, &mut scratch);
        assert!(
            away.is_empty(),
            "the face from the light showed {} triangles",
            away.triangles.len()
        );
    }

    /// What a dab is laid over, the function that makes it, and where.
    type Shape = (&'static str, fn() -> Volume, Vec3);

    /// The preview is what one dab lays: the catch preview is taken, the
    /// same dab is laid through the stroke the application paints with
    /// (`PaintStroke::stamp_symmetric`, as its first stamp), and the paint
    /// the mesh shows at each vertex the preview shows is what the preview
    /// showed there, to within 0.01 (paint is kept in bytes, so a voxel's
    /// share is rounded to a 255th, twice); and every vertex the dab
    /// painted more than that is in the preview. For a drybrush without
    /// streaks and a smooth sponge, which lay the same wherever their
    /// bristles and specks fall, on a box's edge, over a ball, over one
    /// smaller than the brush and over a ball with horns, at full opacity and
    /// at half. A speckled sponge lays specks: there each quarter of the radius with 30 vertices or more is
    /// held on average, to within 0.08.
    ///
    /// The third review of pull request 248 found the falloff and the
    /// opacity missing from the preview (and from main's): a drybrush on a
    /// box's edge showed 0.41 at the rim where a dab laid 0.03.
    #[test]
    fn the_preview_is_what_one_dab_lays() {
        use crate::paint::stroke::{Catch, Lay, PaintStroke};
        use crate::surface::fixtures as shapes;
        // What the mesh shows of paint at each of the vertices that a
        // triangle of the mesh is drawn through (a brick also keeps the
        // vertices of its border cells, which its neighbour draws with its
        // own, in other bits), by the vertex's bits.
        let painted = |volume: &Volume| {
            let coords: Vec<_> = volume.brick_coords().collect();
            let mut meshes = vec![crate::BrickMesh::default(); coords.len()];
            volume.mesh_bricks(&coords, &mut meshes);
            let mut out = std::collections::HashMap::new();
            for mesh in &meshes {
                for &index in &mesh.indices {
                    let index = index as usize;
                    let (vertex, paint) = (mesh.vertices[index], mesh.paint[index]);
                    out.insert(vertex.position.map(f32::to_bits), f32::from(paint[3]) / 255.0);
                }
            }
            out
        };
        // Shown against laid at each vertex the preview shows, with how far
        // across the ring it is.
        let compare = |what: &str, mut volume: Volume, dab: Dab, catch: Catch| {
            let mut scratch = CatchScratch::new();
            let shown = match catch {
                Catch::Raised(dry) => volume.drybrush_would_catch(&dab, dry, &mut scratch),
                Catch::Specks(sponge) => volume.sponge_would_catch(&dab, sponge, &mut scratch),
                _ => unreachable!("a preview is of a drybrush or a sponge"),
            };
            let lay =
                Lay { pigment: dab.pigment, catch, seed: 7, origin: dab.stamp.centre, load: 1.0 };
            volume.begin_stroke();
            PaintStroke::new().stamp_symmetric(
                &mut volume,
                &dab.brush,
                &dab.stamp,
                &lay,
                dab.symmetry,
                dab.centre,
            );
            let _ = volume.end_stroke();
            let laid = painted(&volume);
            let mut pairs = Vec::new();
            for (at, amount) in shown.points.iter().zip(&shown.amounts) {
                let paint = laid
                    .get(&at.to_array().map(f32::to_bits))
                    .unwrap_or_else(|| panic!("{what}: {at} is no vertex of the mesh"));
                let across = at.distance(dab.stamp.centre) / dab.brush.radius;
                pairs.push((across, *amount, *paint));
            }
            let shown_at: std::collections::HashSet<_> =
                shown.points.iter().map(|at| at.to_array().map(f32::to_bits)).collect();
            let unshown: Vec<_> = laid
                .iter()
                .filter(|(at, paint)| **paint > 0.01 && !shown_at.contains(*at))
                .map(|(at, paint)| {
                    let at = Vec3::from_array(at.map(f32::from_bits));
                    (at, *paint, at.distance(dab.stamp.centre) / dab.brush.radius)
                })
                .collect();
            assert!(
                unshown.is_empty(),
                "{what}: vertices the dab painted that the preview left out: {unshown:?}"
            );
            assert!(pairs.len() > 20, "{what}: {} vertices shown", pairs.len());
            pairs
        };
        let edge = || cube();
        // Smaller than the brush: its far side is in reach, and takes none.
        let small = || shapes::ball(Vec3::new(0.13, 0.31, 0.07), 2.0);
        let at_edge = Vec3::new(HALF, HALF, 0.0);
        let ball = || shapes::ball(Vec3::new(0.13, 0.31, 0.07), 6.0);
        let horns = shapes::horns;
        // Its far flank is turned away from a stamp on the near one, and
        // takes paint all the same (`brush/behind.rs`).
        let ridge = || {
            let mut volume = Volume::new(VOXEL);
            volume.edit_box(Vec3::splat(-12.0), Vec3::splat(12.0), |at, _| {
                let flanks = at.x.abs() * 0.9 + at.y * 0.436;
                (flanks.max(at.z.abs() - 9.0).max(-9.0 - at.y) / VOXEL)
                    .clamp(crate::brick::INSIDE, crate::brick::OUTSIDE)
            });
            volume
        };
        let over = |volume: &Volume, x: f32, z: f32| {
            crate::raycast(volume, Vec3::new(x, 20.0, z), -Vec3::Y, 40.0)
                .expect("the pointer is over the model")
                .position
        };
        let on_ball = over(&ball(), 1.0, 0.5);
        let on_small = over(&small(), 0.4, 0.2);
        let on_horns = over(&horns(), 2.6, 1.0);
        let on_ridge = over(&ridge(), 0.4, 0.2);
        let dry = Catch::Raised(Drybrush { catch: 0.7, streak: 0.0, ..Drybrush::default() });
        let smooth = Catch::Specks(Sponge { foam: Foam::Smooth, edges: 0.6, ..Sponge::default() });
        let mut worst = 0.0_f32;
        for opacity in [1.0, 0.5] {
            let cases: [Shape; 5] = [
                ("a box's edge", edge, at_edge),
                ("a ball", ball, on_ball),
                ("a ball smaller than the brush", small, on_small),
                ("the horns", horns, on_horns),
                ("a ridge", ridge, on_ridge),
            ];
            for (name, volume, centre) in cases {
                for (touch, catch) in [("drybrush", dry), ("smooth sponge", smooth)] {
                    let volume = volume();
                    let pigment = Pigment { opacity, ..Pigment::default() };
                    let dab = Dab { pigment, ..Dab::plain(&volume, centre, 3.0) };
                    let what = format!("a {touch} over {name} at opacity {opacity}");
                    for (across, shown, laid) in compare(&what, volume, dab, catch) {
                        worst = worst.max((shown - laid).abs());
                        assert!(
                            (shown - laid).abs() <= 0.01,
                            "{what}: {shown} shown and {laid} laid, {across:.2} of the radius out"
                        );
                    }
                }
            }
        }
        eprintln!("shown against laid, a vertex at a time: at worst {worst:.4} apart");
        // A mirror and its twin: across a plane voxels lie on and one they do
        // not, with the ring over the plane and clear of it, and turned.
        let x = Symmetry::OFF.with_axis(MirrorAxis::X, true);
        let radial = Symmetry::OFF.with_radial(3, MirrorAxis::Y);
        for (about, symmetry) in [(0.0, x), (0.07, x), (0.0, radial)] {
            for (name, volume, centre) in
                [("the horns", horns as fn() -> Volume, on_horns), ("a box's edge", edge, at_edge)]
            {
                for (touch, catch) in [("drybrush", dry), ("smooth sponge", smooth)] {
                    let volume = volume();
                    let centre_of = Vec3::X * about;
                    let dab =
                        Dab { symmetry, centre: centre_of, ..Dab::plain(&volume, centre, 3.0) };
                    let what = format!("a mirrored {touch} over {name}, about {about}");
                    let pairs = compare(&what, volume, dab, catch);
                    for (_, shown, laid) in pairs {
                        assert!((shown - laid).abs() <= 0.01, "{what}: {shown} shown, {laid} laid");
                    }
                }
            }
        }
    }

    /// What bristles and specks fall where is drawn afresh each stroke, so a
    /// preview of them is what dabs lay on average over the draws: at every
    /// vertex, and in the middle of the ring as at its rim.
    #[test]
    fn the_preview_of_bristles_and_specks_is_what_dabs_lay_on_average() {
        use crate::paint::stroke::{Catch, Lay, PaintStroke};
        use crate::surface::fixtures as shapes;
        const DABS: u32 = 160;
        let radial = Symmetry::OFF.with_radial(8, MirrorAxis::Y);
        let across = Symmetry::OFF.with_axis(MirrorAxis::X, true);
        let ball = || shapes::ball(Vec3::new(0.13, 0.31, 0.07), 6.0);
        let over = |volume: &Volume, x: f32, z: f32| {
            crate::raycast(volume, Vec3::new(x, 20.0, z), -Vec3::Y, 40.0)
                .expect("the pointer is over the model")
                .position
        };
        let cases = [
            ("a box's edge", cube(), Vec3::new(HALF, HALF, 0.0), Symmetry::OFF),
            ("a ball", ball(), over(&ball(), 1.0, 0.5), Symmetry::OFF),
            ("the horns", shapes::horns(), over(&shapes::horns(), 2.6, 1.0), Symmetry::OFF),
            // Eight that lie over each other, and two half over their plane. By
            // the most of their averages, the first was 0.17 short of a
            // drybrush at a vertex.
            ("the horns, eight about", shapes::horns(), over(&shapes::horns(), 2.6, 1.0), radial),
            ("a box's edge, two", cube(), Vec3::new(1.5, HALF, HALF), across),
        ];
        for (name, mut volume, centre, symmetry) in cases {
            for (touch, catch) in [
                ("drybrush", Catch::Raised(Drybrush::default())),
                (
                    "streaky drybrush",
                    Catch::Raised(Drybrush { catch: 0.6, streak: 1.0, ..Drybrush::default() }),
                ),
                ("sponge", Catch::Specks(Sponge::default())),
            ] {
                let dab = Dab { symmetry, ..Dab::plain(&volume, centre, 3.0) };
                let mut scratch = CatchScratch::new();
                let shown = match catch {
                    Catch::Raised(dry) => volume.drybrush_would_catch(&dab, dry, &mut scratch),
                    Catch::Specks(sponge) => volume.sponge_would_catch(&dab, sponge, &mut scratch),
                    Catch::All => unreachable!("a preview is of a drybrush or a sponge"),
                };
                let mut laid = vec![0.0_f32; shown.points.len()];
                for seed in 0..DABS {
                    let lay = Lay { catch, seed, origin: centre, ..Lay::loaded(dab.pigment) };
                    volume.begin_stroke();
                    PaintStroke::new().stamp_symmetric(
                        &mut volume,
                        &dab.brush,
                        &dab.stamp,
                        &lay,
                        dab.symmetry,
                        dab.centre,
                    );
                    for (laid, at) in laid.iter_mut().zip(&shown.points) {
                        *laid += coverage(&volume, *at) / DABS as f32;
                    }
                    let edit = volume.end_stroke().expect("the dab laid something");
                    volume.apply_edit(edit);
                }
                let mut worst = (0.0_f32, 0.0, 0.0);
                for (shown, laid) in shown.amounts.iter().zip(&laid) {
                    if (shown - laid).abs() > worst.0 {
                        worst = ((shown - laid).abs(), *shown, *laid);
                    }
                }
                let mean = |of: &[f32]| of.iter().sum::<f32>() / of.len().max(1) as f32;
                let apart = (mean(&shown.amounts) - mean(&laid)).abs();
                eprintln!("a {touch} over {name}: {} vertices, {worst:?}, {apart}", laid.len());
                assert!(worst.0 <= 0.1, "a {touch} over {name}, shown and laid: {worst:?}");
                assert!(apart <= 0.01, "a {touch} over {name}: {apart} apart on the whole");
            }
        }
    }

    /// The preview is of the shape as it is, worked out in the background or
    /// not: a stroke changes it, and with that undone it is what it was.
    #[test]
    fn the_preview_follows_the_shape_and_its_undo() {
        use crate::paint::background_tests::in_background;
        let edge = Vec3::new(HALF, HALF, 0.0);
        let follow = || {
            let mut volume = cube();
            let shown = |volume: &mut Volume| {
                let dab = Dab::plain(volume, edge, 3.0);
                let mut scratch = CatchScratch::new();
                drop(volume.sponge_would_catch(&dab, Sponge::PLAIN, &mut scratch));
                volume.finish_relief();
                volume.sponge_would_catch(&dab, Sponge::PLAIN, &mut scratch)
            };
            let before = shown(&mut volume);
            assert!(!before.is_empty(), "the fixture");
            volume.begin_stroke();
            volume.edit_box(edge - 4.0, edge + 4.0, |at, held| {
                held.max((1.2 - at.distance(edge + Vec3::Z * 1.5)) / VOXEL)
            });
            let edit = volume.end_stroke().expect("the edge was cut");
            assert_ne!(shown(&mut volume), before, "a cut in the edge is not seen");
            volume.apply_edit(edit);
            assert_eq!(shown(&mut volume), before, "the cut is seen after its undo");
        };
        follow();
        in_background(follow);
    }

    /// The coverage the mesh shows at a vertex at `at`.
    fn coverage(volume: &Volume, at: Vec3) -> f32 {
        let at = at / VOXEL;
        let cell = at.floor();
        let weights = corner_weights(at - cell);
        let alpha = |bit: usize| volume.paint().at(cell.as_ivec3() + CORNERS[bit])[3];
        (0..8).map(|bit| weights[bit] * f32::from(alpha(bit)) / 255.0).sum()
    }

    /// Over paint the preview shows what a dab adds to it: nothing where its
    /// own colour is whole, what is missing where it is half there, and all of
    /// it over another colour; and of an eraser, what it takes off.
    #[test]
    fn the_preview_shows_what_a_dab_adds_or_takes_off() {
        use crate::paint::Finish;
        use crate::paint::layers::Blend;
        use crate::paint::stroke::Mode;
        let (red, blue) = ([200, 30, 20], [20, 40, 200]);
        let shown = |under: Option<([u8; 3], u8)>, mode: Mode| {
            let mut volume = cube();
            if let Some(([r, g, b], alpha)) = under {
                let all = IVec3::splat((HALF / VOXEL) as i32 + 4);
                volume.edit_paint(-all, all, |_, _, _, _| [r, g, b, alpha]);
            }
            let pigment = Pigment { colour: red, mode, ..Pigment::PLAIN };
            let dab = Dab { pigment, ..Dab::plain(&volume, Vec3::new(HALF, HALF, 0.0), 3.0) };
            let sponge = Sponge::PLAIN;
            volume
                .sponge_would_catch(&dab, sponge, &mut CatchScratch::new())
                .amounts
                .iter()
                .fold(0.0_f32, |most, amount| most.max(*amount))
        };
        let bare = shown(None, Mode::Paint);
        assert!(bare > 0.4, "{bare} over the bare body");
        assert_eq!(shown(Some((red, 255)), Mode::Paint), 0.0, "red over whole red");
        let half = shown(Some((red, 128)), Mode::Paint);
        assert!((half - bare * 0.5).abs() < 0.01, "{half} over half of red, {bare} over none");
        let other = shown(Some((blue, 255)), Mode::Paint);
        assert!((other - bare).abs() < 0.01, "{other} over blue, {bare} over none");
        assert_eq!(shown(None, Mode::Erase), 0.0, "an eraser over the bare body");
        let off = shown(Some((blue, 128)), Mode::Erase);
        assert!((off - bare * 0.5).abs() < 0.01, "{off} off half a coat, {bare} laid");
        // A finish on a Varnish layer: over its own what it adds, over another
        // all that is laid, though some of it gathers unseen.
        let varnish = |finish: Finish, coverage: u8, mode: Mode| {
            let mut volume = cube();
            volume.add_layer("Varnish", Blend::Varnish).expect("room");
            let all = IVec3::splat((HALF / VOXEL) as i32 + 4);
            volume.edit_paint(-all, all, |_, _, _, _| Finish::Matte.coat(coverage));
            let pigment = Pigment { finish, mode, ..Pigment::PLAIN };
            let dab = Dab { pigment, ..Dab::plain(&volume, Vec3::new(HALF, HALF, 0.0), 3.0) };
            let shown = volume.sponge_would_catch(&dab, Sponge::PLAIN, &mut CatchScratch::new());
            shown.amounts.iter().fold(0.0_f32, |most, amount| most.max(*amount))
        };
        assert_eq!(varnish(Finish::Matte, 255, Mode::Paint), 0.0, "matte over whole matte");
        for (finish, coverage, mode, share) in [
            (Finish::Matte, 128, Mode::Paint, 0.5),
            (Finish::Gloss, 255, Mode::Paint, 1.0),
            (Finish::Gloss, 128, Mode::Erase, 0.5),
        ] {
            let shown = varnish(finish, coverage, mode);
            let what = format!("{finish:?}, {mode:?}, over matte at {coverage}");
            assert!((shown - bare * share).abs() < 0.01, "{what}: {shown}, {bare} over none");
        }
    }

    /// The triangles of the drawn mesh, each as its three corners' bits in
    /// order of the bits: what a test holds the catch preview to.
    fn drawn_triangles(volume: &Volume) -> std::collections::HashSet<[[u32; 3]; 3]> {
        let coords: Vec<_> = volume
            .brick_coords()
            .flat_map(|coord| {
                (0..27).map(move |index: i32| {
                    let step = IVec3::new(index % 3, index / 3 % 3, index / 9) - IVec3::ONE;
                    crate::brick::BrickCoord(coord.0 + step)
                })
            })
            .map(|coord| (coord.0.z, coord.0.y, coord.0.x))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(|(z, y, x)| crate::brick::BrickCoord::new(x, y, z))
            .collect();
        let mut meshes = vec![crate::BrickMesh::default(); coords.len()];
        volume.mesh_bricks(&coords, &mut meshes);
        let mut out = std::collections::HashSet::new();
        for mesh in &meshes {
            for triangle in mesh.indices.as_chunks::<3>().0 {
                let mut corners =
                    triangle.map(|index| mesh.vertices[index as usize].position.map(f32::to_bits));
                corners.sort_unstable();
                out.insert(corners);
            }
        }
        out
    }

    /// Issue 240. What a sponge shows is the drawn surface itself: every
    /// triangle it shows is a triangle of the mesh, to the bit, and every
    /// triangle of the mesh well inside the ring is shown, where the plain
    /// sponge lays something everywhere. Over the gap between two rods
    /// joined softly, where the field is lowered toward nought and not
    /// through it, the half layer drew squares in mid air; over a ball
    /// whose field is half again as steep as a distance, it left holes; and
    /// over any tilted surface its squares overlapped and left gaps.
    #[test]
    fn a_sponge_shows_the_drawn_surface_and_only_it() {
        let sponge = Sponge::PLAIN;
        let mut scratch = CatchScratch::new();
        let mut check = |what: &str, volume: &Volume, centre: Vec3, radius: f32| {
            let drawn = drawn_triangles(volume);
            let shown = volume.sponge_would_catch(
                &Dab::plain(volume, centre, radius),
                sponge,
                &mut scratch,
            );
            let key = |triangle: &[u32; 3]| {
                let mut corners =
                    triangle.map(|index| shown.points[index as usize].to_array().map(f32::to_bits));
                corners.sort_unstable();
                corners
            };
            let shown_set: std::collections::HashSet<_> = shown.triangles.iter().map(key).collect();
            let off = shown_set.iter().filter(|triangle| !drawn.contains(*triangle)).count();
            let inside = radius - VOXEL * 2.0;
            let wanted: Vec<_> = drawn
                .iter()
                .filter(|triangle| {
                    triangle.iter().all(|corner| {
                        Vec3::from_array(corner.map(f32::from_bits)).distance(centre) < inside
                    })
                })
                .collect();
            let missing = wanted.iter().filter(|triangle| !shown_set.contains(**triangle)).count();
            assert!(wanted.len() > 50, "{what}: {} triangles under the ring", wanted.len());
            assert_eq!((off, missing), (0, 0), "{what}: of {} shown", shown_set.len());
        };
        // Each under the ring from straight above, where the pick finds it.
        use crate::surface::fixtures as shapes;
        let mut check_above = |what: &str, volume: &Volume, x: f32, z: f32, radius: f32| {
            let hit = crate::raycast(volume, Vec3::new(x, 20.0, z), -Vec3::Y, 40.0)
                .unwrap_or_else(|| panic!("{what}: nothing under the pointer"));
            check(what, volume, hit.position, radius);
        };
        for gap in [1.25_f32, 2.0, 2.25] {
            let rods = shapes::soft_rods(gap, 3.0);
            // On the inner side of a rod, the ring over the gap.
            check_above(&format!("the rods {gap} apart"), &rods, 1.2, 0.0, 3.0);
        }
        check_above("a soft cut's skin", &shapes::soft_cut(1.125, 3.0), 0.3, 0.2, 3.0);
        check_above("a soft keep's rim", &shapes::soft_keep(3.0, 3.0), 0.0, 0.3, 3.0);
        for scale in [0.125_f32, 1.5, 4.0, 8.0] {
            check_above(&format!("a ball at {scale}"), &shapes::scaled_ball(scale), 1.0, 0.7, 3.0);
        }
        check_above("a box on the planes", &shapes::box_at(8.0), 7.0, 6.5, 3.0);
        check_above("a box off them", &shapes::box_at(8.13), 7.0, 6.5, 3.0);
        let ball = shapes::ball(Vec3::ZERO, 8.0);
        let tilted = Vec3::new(1.0, 2.0, 0.5).normalize() * 8.0;
        check("a ball, tilted to the lattice", &ball, tilted, 4.0);
    }

    #[test]
    fn a_crease_is_not_raised() {
        // The cube with a square slot cut across its top face: creases
        // along the foot of the slot's walls, edges along their tops. The
        // foot is out of a brush's ball's reach and not proud of it; the
        // lip the other way about.
        let (depth, half) = (4.0, 3.0);
        let mut volume = Volume::new(VOXEL);
        let reach = Vec3::splat(HALF + NARROW_BAND * VOXEL * 2.0);
        volume.edit_box(-reach, reach, move |position, _| {
            let outside = position.abs() - Vec3::splat(HALF);
            let cube = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            let slot = (position.x.abs() - half).max(HALF - depth - position.z);
            (cube.max(-slot) / VOXEL).clamp(crate::brick::INSIDE, crate::brick::OUTSIDE)
        });
        let ball = ball_for(VOXEL, 3.0);
        let relief = volume.relief(ball);
        // The voxels on the two corners, in voxels.
        let foot = IVec3::new((half / VOXEL) as i32, 0, ((HALF - depth) / VOXEL) as i32);
        let lip = IVec3::new((half / VOXEL) as i32, 0, (HALF / VOXEL) as i32);
        let (at_foot, at_lip) =
            (volume.rolled_at(&relief, foot, ball), volume.rolled_at(&relief, lip, ball));
        assert!(shut(at_foot) > 0.5, "the foot is {at_foot:?}");
        // To within what the lattice reads of a sharp corner: a few
        // hundredths of a millimetre proud, a hundredth raised.
        assert!(raised(at_foot) < 0.05, "the foot is raised: {at_foot:?}");
        assert!(raised(at_lip) > 0.5, "the lip is {at_lip:?}");
        assert_eq!(shut(at_lip), 0.0, "the lip is shut in: {at_lip:?}");
    }

    /// More of anything a painter would call more never loses a point.
    #[test]
    fn a_drybrush_never_loses_a_point_by_being_given_more() {
        let steps = [0.0, 0.1, 0.3, 0.5, 0.7, 0.9, 1.0];
        for catch in steps {
            for streak in [0.0, 0.5, 1.0] {
                for bristle in steps {
                    for raised in steps {
                        for facing in steps {
                            for load in steps {
                                let dry = Drybrush { catch, streak, bristle_mm: 0.4 };
                                let caught = |dry: Drybrush, raised, facing, load| {
                                    dry.amount(raised, facing, bristle, load) > 0.0
                                };
                                if !caught(dry, raised, facing, load) {
                                    continue;
                                }
                                let label = format!(
                                    "catch {catch} streak {streak} bristle {bristle} \
                                     raised {raised} facing {facing} load {load}"
                                );
                                assert!(raised > 0.0, "a flat was caught: {label}");
                                assert!(caught(dry, 1.0, facing, load), "raised: {label}");
                                assert!(caught(dry, raised, 1.0, load), "facing: {label}");
                                assert!(caught(dry, raised, facing, 1.0), "load: {label}");
                                let more = Drybrush { catch: 1.0, ..dry };
                                assert!(caught(more, raised, facing, load), "catch: {label}");
                            }
                        }
                    }
                }
            }
        }
    }

    /// Either texture can be turned off entirely: a smooth sponge lays its
    /// share of a coat whatever the speck, and a drybrush with no streaks
    /// lays the same whatever bristle a point is under.
    #[test]
    fn the_sponge_and_drybrush_textures_turn_off() {
        let smooth = Sponge { foam: Foam::Smooth, ..Sponge::default() };
        for (up, under, facing) in [(0.0, 0.0, 1.0), (0.8, 0.0, 0.3), (0.0, 0.5, 1.0)] {
            let share = smooth.share(up, under, facing);
            for speck in [0.0, 0.3, 0.7, 0.99] {
                assert_eq!(smooth.amount(up, under, facing, speck), share.clamp(0.0, 1.0));
            }
        }
        assert_eq!(Frame::speck(Vec3::new(1.0, 2.0, 3.0), smooth, 7), 0.0);

        let even = Drybrush { streak: 0.0, ..Drybrush::default() };
        let at = |bristle: f32| even.amount(0.9, 1.0, bristle, 1.0);
        assert!(at(0.5) > 0.0, "a raised edge is caught");
        for bristle in [0.0, 0.2, 0.8, 1.0] {
            assert_eq!(at(bristle), at(0.5), "bristle {bristle}");
        }
    }

    #[test]
    fn the_evening_table_is_the_noises_own_distribution() {
        let measured = measured_quantiles();
        for (index, (table, measured)) in QUANTILES.iter().zip(measured).enumerate() {
            assert!(
                (table - measured).abs() < 0.01,
                "at {}: the table says {table} and the noise measures {measured}",
                index as f32 / 20.0
            );
        }
    }
}

#[cfg(test)]
mod timing {
    use super::*;
    use crate::brick::NARROW_BAND;

    /// The catch preview's walk as it was before issue 240 (every voxel of
    /// the half layer, a step of its value down the unit gradient), for
    /// [`what_the_surface_test_costs_the_preview`] to time beside it.
    fn half_layer_walk(
        volume: &Volume,
        centre: Vec3,
        radius: f32,
        dry: Drybrush,
        region: &mut crate::region::FieldRegion,
    ) -> usize {
        let voxel_size = volume.voxel_size();
        let (lo, hi) =
            volume.voxel_bounds(centre - Vec3::splat(radius), centre + Vec3::splat(radius));
        let ball = ball_for(voxel_size, radius);
        // As the walk asked, then and now.
        assert!(volume.relief_ready(ball, lo.as_vec3() * voxel_size, hi.as_vec3() * voxel_size));
        let reach = IVec3::splat(NARROW_BAND.ceil() as i32 + 3);
        volume.snapshot(lo - reach, hi + reach, region);
        let region = &*region;
        let relief = volume.relief_near(ball, lo.as_vec3() * voxel_size, hi.as_vec3() * voxel_size);
        let sample = |voxel: IVec3| region.get(voxel);
        let mut caught = 0;
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let voxel = IVec3::new(x, y, z);
                    let distance = sample(voxel);
                    if !(-0.5..0.5).contains(&distance) {
                        continue;
                    }
                    let normal = surface::gradient(sample, voxel).normalize_or_zero();
                    if normal == Vec3::ZERO {
                        continue;
                    }
                    let at = (voxel.as_vec3() - normal * distance) * voxel_size;
                    if at.distance_squared(centre) > radius * radius {
                        continue;
                    }
                    let rolled = relief.rolled(at, ball);
                    caught += usize::from(dry.amount(raised(rolled), 0.5, 0.5, 1.0) > 0.0);
                }
            }
        }
        caught
    }

    /// Issue 240: what drawing the mesher's own quads costs the catch
    /// preview, the walk before it and the quads now timed in turn in one
    /// process, so that both see the same load on a shared machine. On the
    /// edge of a box at the application's voxel, as `what_the_catch_costs`
    /// measures.
    #[test]
    #[ignore = "a measurement, not a claim: run by hand, in release"]
    fn what_the_surface_test_costs_the_preview() {
        for voxel in [0.25_f32, 0.1] {
            let half = 12.0;
            let mut volume = Volume::new(voxel);
            let reach = Vec3::splat(half + 3.0);
            volume.edit_box(-reach, reach, move |position, _| {
                let outside = position.abs() - Vec3::splat(half);
                let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
                (distance / voxel).clamp(crate::brick::INSIDE, crate::brick::OUTSIDE)
            });
            let centre = Vec3::new(half, half, 0.0);
            let dry = Drybrush::default();
            let mut scratch = CatchScratch::new();
            let mut old = crate::region::FieldRegion::new();
            for radius in [2.0_f32, 5.0, 10.0] {
                let (mut before, mut now) = (f64::MAX, f64::MAX);
                for _ in 0..15 {
                    let started = web_time::Instant::now();
                    std::hint::black_box(half_layer_walk(&volume, centre, radius, dry, &mut old));
                    before = before.min(started.elapsed().as_secs_f64() * 1000.0);
                    let started = web_time::Instant::now();
                    std::hint::black_box(volume.drybrush_would_catch(
                        &Dab::plain(&volume, centre, radius),
                        dry,
                        &mut scratch,
                    ));
                    now = now.min(started.elapsed().as_secs_f64() * 1000.0);
                }
                eprintln!(
                    "voxel {voxel} mm, radius {radius} mm: before {before:.2} ms, now {now:.2} ms \
                 (least of 15)"
                );
            }
        }
    }

    /// The reworked sponge, stage 4 of `docs/PAINT-RACK.md`.
    mod reworked {
        use super::*;
        use crate::testing::relief_round;
        use proptest::prelude::*;

        fn foam() -> impl Strategy<Value = Foam> {
            prop_oneof![Just(Foam::Fine), Just(Foam::Coarse), Just(Foam::Torn), Just(Foam::Smooth)]
        }

        /// A slab with a groove `width` mm wide and 1.5 deep along z, at a
        /// quarter of a millimetre.
        fn grooved(width: f32) -> Volume {
            let voxel = 0.25;
            let mut volume = Volume::new(voxel);
            let reach = Vec3::new(10.0, 6.0, 5.0);
            volume.edit_box(-reach, reach, move |position, _| {
                let cut = (position.x.abs() - width * 0.5).max(-1.5 - position.y);
                (position.y.max(-cut) / voxel).clamp(crate::brick::INSIDE, crate::brick::OUTSIDE)
            });
            volume
        }

        proptest! {
            #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

            /// Standing up more, or facing the light more, never takes a
            /// sponge less, nor does lying less far out of its reach; at a
            /// foam that gives wholly and no light a recess takes what a
            /// flat does, and at a rigid one what the ball cannot reach at
            /// all takes nothing.
            #[test]
            fn more_raised_or_more_lit_is_never_less(
                density in 0.0f32..1.0,
                edges in 0.0f32..1.0,
                reach in 0.0f32..1.0,
                toward_light in 0.0f32..1.0,
                a in 0.0f32..1.0,
                b in 0.0f32..1.0,
                under in 0.0f32..1.0,
                facing in -1.0f32..1.0,
                lit in -1.0f32..1.0,
            ) {
                let sponge = Sponge { density, edges, reach, toward_light, ..Sponge::default() };
                let (low, high) = (a.min(b), a.max(b));
                prop_assert!(sponge.share(high, under, facing) >= sponge.share(low, under, facing) - 1e-6);
                prop_assert!(sponge.share(a, low, facing) >= sponge.share(a, high, facing) - 1e-6);
                let (away, toward) = (facing.min(lit), facing.max(lit));
                prop_assert!(sponge.share(a, under, toward) >= sponge.share(a, under, away) - 1e-6);
                let open = Sponge { reach: 1.0, toward_light: 0.0, ..sponge };
                prop_assert!((open.share(0.0, under, facing) - open.share(0.0, 0.0, facing)).abs() < 1e-6);
                let rigid = Sponge { reach: 0.0, toward_light: 0.0, ..sponge };
                prop_assert!(rigid.share(a, 1.0, facing) < 1e-6, "out of reach took paint at no give");
            }
        }

        proptest! {
            #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

            /// The maintainer's rule, on the sponge's own amount: the larger
            /// the sponge, the less it gets into a crevice. At the floor of
            /// a groove, a larger brush never lays more than a smaller one.
            #[test]
            fn a_larger_sponge_never_reaches_further_into_a_groove(
                width in 0.75f32..3.0,
                small in 0.5f32..3.0,
                larger in 1.05f32..2.0,
                reach in 0.0f32..0.6,
            ) {
                let volume = grooved(width);
                let voxel = volume.voxel_size();
                // The reach alone: no edges, which read the convexity and
                // not how far the ball gets in. (With them, a groove's floor
                // a ball's radius from its fillets read up to a third convex
                // at a quarter of a millimetre a voxel; round two, not done.)
                let sponge = Sponge { reach, edges: 0.0, foam: Foam::Smooth, ..Sponge::PLAIN };
                let floor = IVec3::new(0, (-1.5 / voxel) as i32, 0);
                let amount = |radius: f32| {
                    let ball = ball_for(voxel, radius);
                    // As far round the voxel as it steps onto the surface.
                    let step = (crate::brick::NARROW_BAND + 1.0) * voxel;
                    let relief = relief_round(&volume, ball, &[floor.as_vec3() * voxel], step);
                    let rolled = volume.rolled_at(&relief, floor, ball);
                    sponge.amount(raised(rolled), shut(rolled), 1.0, 0.0)
                };
                let (one, other) = (amount(small), amount(small * larger));
                prop_assert!(other <= one + 0.02, "{} mm laid {one}, {} mm laid {other}", small, small * larger);
            }
        }

        proptest! {
            /// Whatever the foam, the share of a flat a sponge catches is
            /// its density, near enough; with no specks, the paint it lays.
            #[test]
            fn every_foam_covers_its_density(density in crate::testing::float_in(0.1..0.9), foam in foam(), seed in 0u32..1000) {
                let sponge = Sponge { density, grain_mm: 1.0, foam, ..Sponge::PLAIN };
                let mut caught = 0.0;
                let samples = 4000;
                for at in 0..samples {
                    let world = Vec3::new((at % 80) as f32 * 0.9, 0.0, (at / 80) as f32 * 0.9);
                    let speck = Frame::speck(world, sponge, seed);
                    caught += if foam == Foam::Smooth {
                        // No specks: every point takes the share as a thinner
                        // coat, so the paint laid is what is counted.
                        sponge.amount(0.0, 0.0, 1.0, speck)
                    } else {
                        f32::from(u8::from(speck < sponge.share(0.0, 0.0, 1.0)))
                    };
                }
                let share = caught / samples as f32;
                prop_assert!((share - density).abs() < 0.12, "{:?} at {} caught {}", foam, density, share);
            }
        }
    }
}
