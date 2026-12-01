// SPDX-License-Identifier: AGPL-3.0-only

//! How a paint stroke touches the surface: all of what is under the brush,
//! or only what a nearly dry brush or a sponge would catch.
//!
//! [`crate::brush::Brush::apply_paint`] writes a paint number into every
//! voxel under the brush. That is a loaded brush, and it is the right tool
//! for a base coat and for detail. A miniature painter has two more ways of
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
//! voxel: does this brush catch here. That question is a [`Touch`], and
//! `docs/STUDIO-PLAN.md` decision D4 is that it is asked by a gate on the
//! brush and is not a tool of its own.
//!
//! # Why this suits a paint number so well
//!
//! A voxel holds one paint or another and nothing between
//! ([`crate::paint`]). A soft fade is the one thing that cannot hold. A
//! drybrush and a sponge are the opposite of a soft fade: every bristle mark
//! and every speck is paint or no paint. So the two techniques that are
//! hardest to fake in an RGB painting program, where they are textures
//! stamped onto a picture, are here exactly what the storage is good at, and
//! they are true to the shape under them because the shape is asked.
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

use crate::brick::NARROW_BAND;
use crate::brush::{Brush, Flip, Stamp, Symmetry};
use crate::mask::PROTECTED;
use crate::paint::ball::Rolled;
use crate::pattern::Prepared;
use crate::region::FieldRegion;
use crate::surface;
use crate::volume::Volume;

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
///
/// And the whole of a top that stands up into the brush, to
/// [`TOP_SHARE`]: the middle of a flat top up to the brush's radius across
/// is convex at no size, and a drybrush much larger than a row of round
/// tops caught each round its rim and left its middle bare (issue 240,
/// [`Rolled::stands`]).
///
/// Where the ball cannot reach, both are let go already, by how deep under
/// it the point lies (`Relief::rolled`). Until issue 240 they were let go a
/// second time here, by [`shut`]: so a depth the lattice misreads on a
/// convex form (up to 0.035 mm on the top of a dome under a 10 mm brush's
/// ball, where nought is true) took a third off what it read, and the top
/// of a dome read from 0.39 to 0.91 raised where it read from 0.59 to 0.91
/// convex (measured, `high_ground_tables`).
#[debug_ensures((0.0..=1.0).contains(&ret))]
pub fn raised(rolled: Rolled) -> f32 {
    rolled.convex.clamp(0.0, 1.0).max(TOP_SHARE * rolled.stands.clamp(0.0, 1.0))
}

/// How raised the middle of a whole top is, against a full edge: less, so
/// that the lightest catch still takes the sharpest edges only and a top's
/// rim, which is convex as well, is caught the most.
///
/// Tuned on `high_ground_tests`' round tops half a millimetre tall only:
/// as much as the lightest catch (0.2) leaves alone where the surface
/// faces squarely into the stroke
/// (`the_lightest_catch_takes_a_tops_rim_and_not_its_middle`), so that a
/// default drybrush lays as full a coat on a top's middle as it can. At
/// three quarters it laid six tenths of a full touch there, and the high
/// ground chart's tops showed a grey middle inside a pale rim.
pub const TOP_SHARE: f32 = 0.8;

/// How far out of a ball's reach a point lies, 0 where the ball touches it
/// to 1 deep under it. In millimetres of depth and not in shares of the
/// ball, so that a larger ball, held off at least as far, never reaches
/// further.
#[debug_ensures((0.0..=1.0).contains(&ret))]
pub fn shut(rolled: Rolled) -> f32 {
    1.0 - (-rolled.shut_mm / SPONGE_DEPTH_MM).exp()
}

/// A voxel at least this protected is left alone by a paint stamp, on
/// upstream's own line: `brush.rs` has the same number, privately, and
/// `a_gated_stamp_respects_the_mask_and_the_pattern_as_a_plain_one_does`
/// holds this copy to it by comparing what the two stamps write.
const PAINT_PROTECTED: u8 = PROTECTED / 2 + 1;

/// A pattern weight below this stencils the paint out. Also upstream's line,
/// held by the same test.
const PAINT_STENCIL: f32 = 0.5;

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

/// What a paint stroke catches.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Touch {
    /// Everything under the brush.
    #[default]
    Loaded,
    Drybrush(Drybrush),
    Sponge(Sponge),
}

/// One stroke's worth of touch: the kind, and the things that are fixed from
/// the press to the release.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coat {
    pub touch: Touch,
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

impl Coat {
    /// A loaded brush, which reads none of the other fields.
    pub const LOADED: Coat = Coat { touch: Touch::Loaded, seed: 0, origin: Vec3::ZERO, load: 1.0 };

    /// Write `slot` into the voxels of one stamp that this touch catches.
    ///
    /// A loaded brush is [`Brush::apply_paint`] itself, not a copy of it, so
    /// the plain path stays upstream's to the bit. A loaded brush does not
    /// touch the scratch.
    pub fn apply(
        &self,
        brush: &Brush,
        volume: &mut Volume,
        stamp: &Stamp,
        slot: u8,
        scratch: &mut TouchScratch,
    ) {
        self.apply_flipped(brush, volume, stamp, stamp, Flip::IDENTITY, slot, scratch);
    }

    /// One stamp and its mirrors.
    ///
    /// A mirrored twin asks the gate at the point its voxel is the mirror
    /// image OF, so the speckle on one side of the plane is the reflection
    /// of the speckle on the other, as the stamp's shape already is.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_symmetric(
        &self,
        brush: &Brush,
        volume: &mut Volume,
        stamp: &Stamp,
        slot: u8,
        symmetry: Symmetry,
        centre: Vec3,
        scratch: &mut TouchScratch,
    ) {
        self.apply(brush, volume, stamp, slot, scratch);
        if symmetry.is_off() {
            return;
        }
        let mut twins = [*stamp; Symmetry::MAX_MIRRORS];
        let mut flips = [Flip::IDENTITY; Symmetry::MAX_MIRRORS];
        let count = symmetry.mirrors(stamp, centre, &mut twins);
        let flipped = symmetry.flips(centre, &mut flips);
        debug_assert_eq!(count, flipped, "a stamp has one twin a flip");
        for (twin, flip) in twins[..count].iter().zip(&flips[..count]) {
            self.apply_flipped(brush, volume, twin, stamp, *flip, slot, scratch);
        }
    }

    /// `stamp` is where the paint goes. `source` and `flip` say which stamp
    /// it is the mirror image of: the gate's pattern is laid out in the
    /// source's frame and read through the flip.
    #[allow(clippy::too_many_arguments)]
    fn apply_flipped(
        &self,
        brush: &Brush,
        volume: &mut Volume,
        stamp: &Stamp,
        source: &Stamp,
        flip: Flip,
        slot: u8,
        scratch: &mut TouchScratch,
    ) {
        let gate = match self.touch {
            Touch::Loaded => {
                let mut unused = crate::brush::BrushScratch::default();
                brush.apply_paint(volume, stamp, slot, &mut unused);
                return;
            }
            Touch::Drybrush(dry) => Gate::Dry(dry),
            Touch::Sponge(sponge) => Gate::Sponge(sponge),
        };
        if brush.radius <= 0.0 {
            return;
        }

        let voxel_size = volume.voxel_size();
        let extent = Vec3::splat(brush.radius);
        let (lo, hi) = volume.voxel_bounds(stamp.centre - extent, stamp.centre + extent);
        let ball = ball_for(voxel_size, brush.radius);
        let reach = IVec3::splat(NARROW_BAND.ceil() as i32 + 3);
        volume.snapshot(lo - reach, hi + reach, &mut scratch.region);
        let region = &scratch.region;
        let relief = volume.relief_near(ball, lo.as_vec3() * voxel_size, hi.as_vec3() * voxel_size);

        let pattern = if brush.pattern.is_off() {
            Prepared::OFF
        } else {
            brush.pattern.prepare(voxel_size, stamp.normal, stamp.tangent)
        };
        let frame = Frame::of(source, self.origin);
        let centre = stamp.centre;
        let radius_squared = brush.radius * brush.radius;
        // Which way the brush is travelling over THIS stamp, for the lee
        // side. A stroke that has not moved yet has no lee side.
        let travel = stamp.tangent.normalize_or_zero();
        let coat = *self;

        volume.edit_colour(lo, hi, |voxel, position, held, protection| {
            if (position - centre).length_squared() >= radius_squared {
                return held;
            }
            if protection >= PAINT_PROTECTED {
                return held;
            }
            if pattern.weight(position) < PAINT_STENCIL {
                return held;
            }

            // One step down the gradient to the surface this voxel is
            // paint for ([`surface::foot`]).
            let foot = surface::foot(|at| region.get(at), voxel)
                .unwrap_or(surface::Foot { at: voxel.as_vec3(), normal: Vec3::ZERO });
            let normal = foot.normal;
            let rolled = relief.rolled(foot.at * voxel_size, ball);
            let up = raised(rolled);

            // The gate's pattern is read where this point is the image of.
            let world = position + (foot.at - voxel.as_vec3()) * voxel_size;
            let in_source = flip.source_of(world);
            let caught = match gate {
                Gate::Dry(dry) => {
                    let facing = 0.5 - 0.5 * normal.dot(travel);
                    dry.catches(up, facing, frame.bristle(in_source, dry, coat.seed), coat.load)
                }
                Gate::Sponge(sponge) => sponge.catches(
                    up,
                    shut(rolled),
                    normal.dot(sponge.light),
                    Frame::speck(in_source, sponge, coat.seed),
                ),
            };
            if caught { slot } else { held }
        });
    }
}

#[derive(Clone, Copy)]
enum Gate {
    Dry(Drybrush),
    Sponge(Sponge),
}

impl Drybrush {
    /// Whether a point is caught.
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
    pub fn catches(&self, raised: f32, facing: f32, bristle: f32, load: f32) -> bool {
        self.margin(raised, facing, bristle, load) > 0.0
    }

    /// By how much a point is caught: what reaches it, less what the brush
    /// asks for before it leaves anything.
    fn margin(&self, raised: f32, facing: f32, bristle: f32, load: f32) -> f32 {
        let reach = raised * (LEE_SHARE + (1.0 - LEE_SHARE) * facing.clamp(0.0, 1.0));
        let asked =
            (1.0 - self.catch.clamp(0.0, 1.0)) + self.streak.clamp(0.0, 1.0) * (bristle - 0.5);
        reach * load.clamp(0.0, 1.0) - asked.max(DRY_FLOOR)
    }

    /// How much of a full touch a point takes, 0..=1, for paint that can be
    /// laid in part ([`crate::paint::stroke`]). More than nothing exactly
    /// where [`Drybrush::catches`], and more the further the surface stands
    /// into the brush: a drybrush is heaviest on the sharpest edge and
    /// fades off down its sides.
    #[debug_ensures((0.0..=1.0).contains(&ret), "a share of a full touch")]
    pub fn amount(&self, raised: f32, facing: f32, bristle: f32, load: f32) -> f32 {
        (self.margin(raised, facing, bristle, load) / DRY_RAMP).clamp(0.0, 1.0)
    }
}

impl Sponge {
    /// Whether a point is caught. `raised` is how far the surface stands
    /// up into the sponge there ([`raised`], 0 to 1 on a full edge),
    /// `under` how far out of its reach it lies ([`shut`], 0 where the
    /// sponge's ball touches to 1 deep under it), and `facing` how squarely
    /// it faces the light (the dot of its normal with the light). `speck` is
    /// uniform in 0..1 over the surface, so on a flat facing the light the
    /// share caught is the density.
    pub fn catches(&self, raised: f32, under: f32, facing: f32, speck: f32) -> bool {
        speck < self.share(raised, under, facing)
    }

    /// The share of the surface a sponge covers at a point. See
    /// [`Sponge::catches`] for what it is given.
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
    /// not a staircase: full inside it, nothing outside, and half about
    /// where [`Sponge::catches`] draws the line. The rim is laid so that a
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

    /// What [`Sponge::amount`] lays at a point on average over the specks,
    /// which fall evenly in 0..1 over the surface: what the catch preview
    /// shows, since which speck falls where is drawn afresh each stroke.
    /// The share itself for a smooth sponge; for a speckled one, the
    /// amount's ramp worked out over the specks (arithmetic): full below
    /// `top - rim`, falling evenly to nothing at `top`.
    #[debug_ensures((0.0..=1.0).contains(&ret), "a share of a full touch")]
    pub fn expected(&self, raised: f32, under: f32, facing: f32) -> f32 {
        let share = self.share(raised, under, facing).clamp(0.0, 1.0);
        if self.foam == Foam::Smooth {
            return share;
        }
        let top = share * (1.0 + SPECK_RIM);
        let (full, end) = ((top - SPECK_RIM).clamp(0.0, 1.0), top.clamp(0.0, 1.0));
        let left = |speck: f32| (top - speck) * (top - speck) / (2.0 * SPECK_RIM);
        (full + left(full) - left(end)).clamp(0.0, 1.0)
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
pub struct TouchScratch {
    /// The field under the stamp, and a margin round it.
    pub(super) region: FieldRegion,
    /// The catch preview's: the mesher's scratch, a brick at a time, and
    /// what the preview gathers before it asks the relief.
    mesh: crate::mesh::MeshScratch,
    catch: CatchScratch,
}

/// What the catch preview gathers from the mesher before it asks the
/// relief: the voxels whose paint the drawn vertices show, each with its
/// foot, and the vertices with their eight corners and weights.
#[derive(Default)]
struct CatchScratch {
    /// Each voxel of the brick's apron asked, once: where in `feet` it is,
    /// and which were asked, to put back.
    asked: Vec<u32>,
    touched: Vec<u32>,
    /// What is asked of each voxel, `None` where the dab lays nothing there
    /// (out of its reach, or out of the band).
    feet: Vec<Option<Asked>>,
    /// What a stroke lays at each, worked out from `feet`.
    laid: Vec<f32>,
    /// Each vertex in the brick: where it is in `vertices`.
    seen: Vec<u32>,
    /// Each vertex: where it is, and its cell's corners with their weights.
    vertices: Vec<(Vec3, [(u32, f32); 8])>,
    /// Each triangle, into `vertices`.
    triangles: Vec<[u32; 3]>,
}

/// What the catch preview asks of a voxel the dab reaches: its step down
/// the gradient, what of the brush reaches it there (falloff, pressure and
/// mask), and the pattern's weight there.
#[derive(Clone, Copy)]
struct Asked {
    foot: surface::Foot,
    reach: f32,
    pattern: f32,
}

/// The one dab a catch preview stands for: the brush set down at the
/// pointer as the first stamp of a stroke is, and the pigment's opacity.
#[derive(Debug, Clone, Copy)]
pub struct Dab {
    pub brush: Brush,
    pub stamp: Stamp,
    pub opacity: f32,
}

impl Dab {
    /// A plain dab: a paint brush of `radius` with the default falloff and
    /// no pattern, square to the surface at `centre`, pressed fully, at full
    /// opacity.
    pub fn plain(volume: &Volume, centre: Vec3, radius: f32) -> Self {
        let brush = Brush { kind: crate::brush::BrushKind::Paint, radius, ..Brush::default() };
        let normal = volume.gradient_world(centre);
        let stamp = Stamp::new(centre, normal, crate::brush::BrushDirection::Add);
        Self { brush, stamp, opacity: 1.0 }
    }
}

impl std::fmt::Debug for TouchScratch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TouchScratch").finish_non_exhaustive()
    }
}

impl TouchScratch {
    pub fn new() -> Self {
        Self::default()
    }
}

/// What a drybrush or a sponge would catch under the brush, as the part of
/// the drawn surface it would land on: the mesher's own triangles, each
/// corner with how much paint the mesh would show there after a stroke.
/// What the application draws under the brush, so that what a stroke will
/// hit is seen before it is made.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CatchMesh {
    /// Vertices of the mesh the mesher draws, world units, exactly.
    pub points: Vec<Vec3>,
    /// The paint's coverage at each vertex, 0..=1, after one dab: what the
    /// dab lays at the eight corners of the vertex's cell (falloff,
    /// pressure, mask, pattern, catch and opacity), blended by where the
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
    /// full load, no direction of travel and the bristles' middle: what the
    /// brush catches whichever way it is drawn. See [`CatchMesh`].
    ///
    /// Asked for by the maintainer on 2026-11-25: "dry brushes need to show
    /// how high you are above a surface so you can see what parts you are
    /// gonna hit."
    pub fn drybrush_would_catch(
        &self,
        dab: &Dab,
        dry: Drybrush,
        scratch: &mut TouchScratch,
    ) -> CatchMesh {
        self.would_catch(dab, scratch, |up, _, _| dry.amount(up, 0.5, 0.5, 1.0))
    }

    /// Where on the surface one `dab` of a sponge would leave paint, and
    /// how much: more on what stands up, less in a recess out of its ball's
    /// reach by as little as its foam gives, and less on what faces from
    /// the light. The specks themselves are laid from a seed each stroke
    /// draws afresh, so what is shown is what they lay on average
    /// ([`Sponge::expected`]) and not where each will fall. See
    /// [`CatchMesh`].
    ///
    /// Asked for by the maintainer on 2026-11-27, beside the drybrush's.
    pub fn sponge_would_catch(
        &self,
        dab: &Dab,
        sponge: Sponge,
        scratch: &mut TouchScratch,
    ) -> CatchMesh {
        self.would_catch(dab, scratch, |up, under, normal| {
            sponge.expected(up, under, normal.dot(sponge.light))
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
    /// each voxel's [`surface::foot`]: the brush's falloff and pressure
    /// (`stroke::dab_reach`), the mask, the pattern, what the surface
    /// catches, and the pigment's opacity; at the eight corners of the
    /// vertex's cell, blended as the mesh blends paint. What is shown is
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
        scratch: &mut TouchScratch,
        amount: impl Fn(f32, f32, Vec3) -> f32 + Sync,
    ) -> CatchMesh {
        use rayon::prelude::*;
        let voxel_size = self.voxel_size();
        let mut caught = CatchMesh::default();
        let Dab { brush, stamp, opacity } = *dab;
        let (centre, radius) = (stamp.centre, brush.radius);
        if radius <= 0.0 || opacity <= 0.0 {
            return caught;
        }
        let dab_reach = crate::paint::stroke::dab_reach(&brush, &stamp);
        let pattern = if brush.pattern.is_off() {
            Prepared::OFF
        } else {
            brush.pattern.prepare(voxel_size, stamp.normal, stamp.tangent)
        };
        let mask = self.mask();
        let (lo, hi) =
            self.voxel_bounds(centre - Vec3::splat(radius), centre + Vec3::splat(radius));
        let ball = ball_for(voxel_size, radius);
        // Nothing is shown until the relief under the ring is worked out,
        // in the background if it is worked out there: asked for, and shown
        // once it arrives. See `paint/ball.rs`.
        if !self.relief_ready(ball, lo.as_vec3() * voxel_size, hi.as_vec3() * voxel_size) {
            return caught;
        }
        let relief = self.relief_near(ball, lo.as_vec3() * voxel_size, hi.as_vec3() * voxel_size);
        let TouchScratch { mesh, catch, .. } = scratch;
        let CatchScratch { asked, touched, feet, laid, seen, vertices, triangles } = catch;
        asked.resize(crate::brick::APRON_VOXELS, u32::MAX);
        feet.clear();
        vertices.clear();
        triangles.clear();
        // A triangle with a corner in the ring has its cells within a voxel
        // of the box, and its quad's own cell, the highest of the four,
        // within a voxel above that: those quads are made, of the cells
        // from a voxel below those, each by the brick that owns it, of
        // only that part of the brick.
        let (cells_lo, cells_hi) = (lo - IVec3::splat(2), hi + IVec3::ONE);
        let (first, last) = (
            crate::brick::BrickCoord::containing(cells_lo).0,
            crate::brick::BrickCoord::containing(cells_hi + IVec3::ONE).0,
        );
        let last_cell = IVec3::splat(crate::brick::APRON_DIM as i32 - 2);
        for coord in crate::paint::field::bricks_between(first, last) {
            let low = coord.origin() - IVec3::ONE;
            let (from, to) = ((cells_lo - low).max(IVec3::ZERO), (cells_hi - low).min(last_cell));
            if from.cmpgt(to).any() {
                continue;
            }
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
            let origin = coord.origin().as_vec3() - Vec3::ONE;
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
                    // A cell with a corner in the dab's box.
                    if cell.cmpge(lo - IVec3::ONE).all() && cell.cmple(hi).all() {
                        let within =
                            (world / voxel_size - cell.as_vec3()).clamp(Vec3::ZERO, Vec3::ONE);
                        let weights = crate::paint::field::corner_weights(within);
                        for (bit, weight) in weights.into_iter().enumerate() {
                            let bit = bit as i32;
                            if weight <= 0.0 {
                                continue;
                            }
                            let voxel = cell + IVec3::new(bit & 1, (bit >> 1) & 1, (bit >> 2) & 1);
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
                                let position = voxel.as_vec3() * voxel_size;
                                let reach = if voxel.cmpge(lo).all()
                                    && voxel.cmple(hi).all()
                                    && crate::colour::ColourField::paintable(sample(voxel))
                                {
                                    let free =
                                        1.0 - f32::from(mask.at(voxel)) / f32::from(PROTECTED);
                                    dab_reach(position) * free
                                } else {
                                    0.0
                                };
                                feet.push((reach > 0.0).then(|| Asked {
                                    foot: surface::foot(sample, voxel).unwrap_or(surface::Foot {
                                        at: voxel.as_vec3(),
                                        normal: Vec3::ZERO,
                                    }),
                                    reach,
                                    pattern: pattern.weight(position),
                                }));
                                asked[slot] = feet.len() as u32 - 1;
                                touched.push(slot as u32);
                            }
                            corners[bit as usize] = (asked[slot], weight);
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
            .map(|asked| {
                asked.map_or(0.0, |Asked { foot, reach, pattern }| {
                    let rolled = relief.rolled(foot.at * voxel_size, ball);
                    let thinned = (pattern * amount(raised(rolled), shut(rolled), foot.normal))
                        .clamp(0.0, 1.0);
                    ((reach * thinned).clamp(0.0, 1.0) * opacity).clamp(0.0, 1.0)
                })
            })
            .collect_into_vec(laid);
        let shown: Vec<f32> = vertices
            .iter()
            .map(|(_, corners)| {
                corners
                    .iter()
                    .filter(|(at, _)| *at != u32::MAX)
                    .map(|(at, weight)| laid[*at as usize] * weight)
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
    use crate::brush::BrushDirection;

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

    fn paint_brush(radius: f32) -> Brush {
        Brush { kind: crate::brush::BrushKind::Paint, radius, ..Brush::default() }
    }

    /// Every paintable voxel within `radius` of `centre`, with its slot.
    fn painted_near(volume: &Volume, centre: Vec3, radius: f32) -> Vec<(IVec3, Vec3, u8)> {
        let (lo, hi) =
            volume.voxel_bounds(centre - Vec3::splat(radius), centre + Vec3::splat(radius));
        let mut out = Vec::new();
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let voxel = IVec3::new(x, y, z);
                    let position = voxel.as_vec3() * VOXEL;
                    if (position - centre).length() >= radius {
                        continue;
                    }
                    if !crate::colour::ColourField::paintable(volume.sample_voxel(voxel)) {
                        continue;
                    }
                    out.push((voxel, position, volume.colour().at(voxel)));
                }
            }
        }
        out
    }

    /// The middle of the cube's top face, and the middle of the edge where
    /// the +x and +y faces meet.
    const ON_FLAT: Vec3 = Vec3::new(0.0, 0.0, HALF);
    const ON_EDGE: Vec3 = Vec3::new(HALF, HALF, 0.0);

    fn coat(touch: Touch) -> Coat {
        Coat { touch, seed: 7, origin: Vec3::ZERO, load: 1.0 }
    }

    /// How far a point is from the nearest edge of the cube, in millimetres.
    fn from_an_edge(position: Vec3) -> f32 {
        let mut gaps = (Vec3::splat(HALF) - position.abs()).abs().to_array();
        gaps.sort_by(f32::total_cmp);
        // On an edge the two smallest gaps are both nothing.
        gaps[1]
    }

    /// A drybrush shows the edge of a cube and not the middle of its face,
    /// and given more catch it never shows less.
    #[test]
    fn a_drybrush_shows_what_it_would_catch() {
        let volume = cube();
        let mut scratch = TouchScratch::new();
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
        let mut scratch = TouchScratch::new();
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
    /// bristles and specks fall, on a box's edge, over a ball and over a
    /// ball with horns, at full opacity and at half. A speckled sponge lays
    /// specks: there each quarter of the radius with 30 vertices or more is
    /// held on average, to within 0.08.
    ///
    /// The third review of pull request 248 found the falloff and the
    /// opacity missing from the preview (and from main's): a drybrush on a
    /// box's edge showed 0.41 at the rim where a dab laid 0.03.
    #[test]
    fn the_preview_is_what_one_dab_lays() {
        use crate::paint::stroke::{Catch, Lay, Mode, PaintStroke, Pigment};
        use crate::surface::fixtures as shapes;
        // What the mesh shows of paint at each of the vertices surface nets
        // made that a triangle of the mesh is drawn through (a brick also
        // keeps the vertices of its border cells, which its neighbour draws
        // with its own, in other bits), by the vertex's bits: not those
        // `split_paint_boundaries`
        // adds between two cells painted differently, which the preview has
        // no vertex for (its triangles are the unsplit ones, in the same
        // planes).
        let painted = |volume: &Volume| {
            let coords: Vec<_> = volume.brick_coords().collect();
            let mut meshes = vec![crate::BrickMesh::default(); coords.len()];
            volume.mesh_bricks(&coords, &mut meshes);
            let mut out = std::collections::HashMap::new();
            for mesh in &meshes {
                for &index in &mesh.indices {
                    let index = index as usize;
                    if mesh.cells[index] == mesh.partners[index] {
                        let (vertex, paint) = (mesh.vertices[index], mesh.paint[index]);
                        out.insert(vertex.position.map(f32::to_bits), f32::from(paint[3]) / 255.0);
                    }
                }
            }
            out
        };
        // Shown against laid at each vertex the preview shows, with how far
        // across the ring it is.
        let compare = |what: &str, mut volume: Volume, dab: Dab, catch: Catch| {
            let mut scratch = TouchScratch::new();
            let shown = match catch {
                Catch::Raised(dry) => volume.drybrush_would_catch(&dab, dry, &mut scratch),
                Catch::Specks(sponge) => volume.sponge_would_catch(&dab, sponge, &mut scratch),
                _ => unreachable!("a preview is of a drybrush or a sponge"),
            };
            let lay = Lay {
                pigment: Pigment {
                    colour: [255, 255, 255],
                    opacity: dab.opacity,
                    mode: Mode::Paint,
                },
                catch,
                seed: 7,
                origin: dab.stamp.centre,
                load: 1.0,
            };
            volume.begin_stroke();
            PaintStroke::new().stamp_symmetric(
                &mut volume,
                &dab.brush,
                &dab.stamp,
                &lay,
                Symmetry::OFF,
                Vec3::ZERO,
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
        let at_edge = Vec3::new(HALF, HALF, 0.0);
        let ball = || shapes::ball(Vec3::new(0.13, 0.31, 0.07), 6.0);
        let horns = shapes::horns;
        let over = |volume: &Volume, x: f32, z: f32| {
            crate::raycast(volume, Vec3::new(x, 20.0, z), -Vec3::Y, 40.0)
                .expect("the pointer is over the model")
                .position
        };
        let on_ball = over(&ball(), 1.0, 0.5);
        let on_horns = over(&horns(), 2.6, 1.0);
        let dry = Catch::Raised(Drybrush { catch: 0.7, streak: 0.0, ..Drybrush::default() });
        let smooth = Catch::Specks(Sponge { foam: Foam::Smooth, edges: 0.6, ..Sponge::default() });
        let mut worst = 0.0_f32;
        for opacity in [1.0, 0.5] {
            let cases: [Shape; 3] = [
                ("a box's edge", edge, at_edge),
                ("a ball", ball, on_ball),
                ("the horns", horns, on_horns),
            ];
            for (name, volume, centre) in cases {
                for (touch, catch) in [("drybrush", dry), ("smooth sponge", smooth)] {
                    let volume = volume();
                    let dab = Dab { opacity, ..Dab::plain(&volume, centre, 3.0) };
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
        // A speckled sponge, each quarter of the radius on average.
        let speckled = Catch::Specks(Sponge::default());
        let cases: [Shape; 3] = [
            ("a box's edge", edge, at_edge),
            ("a ball", ball, on_ball),
            ("the horns", horns, on_horns),
        ];
        for (name, volume, centre) in cases {
            let volume = volume();
            let dab = Dab::plain(&volume, centre, 3.0);
            let pairs = compare(&format!("a speckled sponge over {name}"), volume, dab, speckled);
            for quarter in 0..4 {
                let inside: Vec<_> = pairs
                    .iter()
                    .filter(|(across, ..)| (*across * 4.0).floor() as i32 == quarter)
                    .collect();
                let mean = |pick: fn(&&(f32, f32, f32)) -> f32| {
                    inside.iter().map(pick).sum::<f32>() / inside.len().max(1) as f32
                };
                let (shown, laid) = (mean(|pair| pair.1), mean(|pair| pair.2));
                eprintln!(
                    "a speckled sponge over {name}, quarter {quarter}: {} vertices, shown \
                     {shown:.3}, laid {laid:.3}",
                    inside.len()
                );
                // A quarter with few vertices is a handful of specks.
                assert!(
                    inside.len() < 30 || (shown - laid).abs() <= 0.08,
                    "a speckled sponge over {name}, quarter {quarter}: {shown} shown, {laid} laid"
                );
            }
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
        let mut scratch = TouchScratch::new();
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

    /// A loaded coat is upstream's paint stamp and not a copy of it.
    #[test]
    fn a_loaded_coat_is_the_plain_paint_stamp() {
        let brush = paint_brush(6.0);
        let stamp = Stamp::new(ON_EDGE, Vec3::new(1.0, 1.0, 0.0).normalize(), BrushDirection::Add)
            .with_tangent(Vec3::Z);
        let mut plain = cube();
        brush.apply_paint(&mut plain, &stamp, 3, &mut crate::brush::BrushScratch::new());
        let mut loaded = cube();
        Coat::LOADED.apply(&brush, &mut loaded, &stamp, 3, &mut TouchScratch::new());

        let wanted = painted_near(&plain, ON_EDGE, 8.0);
        assert!(wanted.iter().any(|(_, _, slot)| *slot == 3), "the plain stamp painted nothing");
        assert_eq!(painted_near(&loaded, ON_EDGE, 8.0), wanted);
    }

    /// The gated stamp has its own copy of the three tests the plain one
    /// makes: the disc, the mask and the pattern's stencil. A sponge at full
    /// density catches everything, so what it writes has to be exactly what
    /// the plain stamp writes, under a mask and through a pattern.
    #[test]
    fn a_gated_stamp_respects_the_mask_and_the_pattern_as_a_plain_one_does() {
        let pattern = crate::pattern::Pattern {
            kind: crate::pattern::PatternKind::Scales,
            scale_mm: 3.0,
            depth: 1.0,
        };
        let brush = Brush { pattern, ..paint_brush(7.0) };
        let stamp = Stamp::new(ON_FLAT, Vec3::Z, BrushDirection::Add).with_tangent(Vec3::X);
        let masked = || {
            let mut volume = cube();
            // A ramp of protection across the stamp, so the half line falls
            // inside it.
            volume.edit_mask(IVec3::splat(-40), IVec3::splat(40), |_, position, _| {
                ((position.x + 7.0) / 14.0 * 255.0).clamp(0.0, 255.0) as u8
            });
            volume
        };
        let mut plain = masked();
        brush.apply_paint(&mut plain, &stamp, 2, &mut crate::brush::BrushScratch::new());
        let mut gated = masked();
        let everything =
            Touch::Sponge(Sponge { density: 1.0, grain_mm: 1.0, edges: 0.0, ..Sponge::PLAIN });
        coat(everything).apply(&brush, &mut gated, &stamp, 2, &mut TouchScratch::new());

        let wanted = painted_near(&plain, ON_FLAT, 9.0);
        let on = wanted.iter().filter(|(_, _, slot)| *slot == 2).count();
        // The fixture has to exercise all three: some painted, and some left
        // out by the mask and by the pattern, inside the disc.
        assert!(on > 200, "the plain stamp painted only {on} voxels");
        assert!(
            wanted
                .iter()
                .any(|(_, at, slot)| *slot == 0 && at.x < -1.0 && (*at - ON_FLAT).length() < 5.0),
            "the pattern stencilled nothing out of the unprotected half"
        );
        assert!(
            wanted.iter().all(|(_, at, slot)| *slot == 0 || at.x < 0.5),
            "the mask protected nothing"
        );
        assert_eq!(painted_near(&gated, ON_FLAT, 9.0), wanted);
    }

    /// A drybrush paints what stands up and nothing else: over an edge it
    /// leaves a line of paint along the edge and the two faces clean.
    #[test]
    fn a_drybrush_paints_the_edge_and_leaves_the_faces_clean() {
        let brush = paint_brush(8.0);
        let stamp = Stamp::new(ON_EDGE, Vec3::new(1.0, 1.0, 0.0).normalize(), BrushDirection::Add);
        let dry = Touch::Drybrush(Drybrush { catch: 0.7, streak: 0.0, bristle_mm: 0.4 });
        let mut volume = cube();
        coat(dry).apply(&brush, &mut volume, &stamp, 4, &mut TouchScratch::new());

        // A face is clean further from the edge than the brush's ball
        // reaches round it: half the brush.
        let ball = ball_for(VOXEL, brush.radius);
        let voxels = painted_near(&volume, ON_EDGE, 7.5);
        let on_edge: Vec<_> =
            voxels.iter().filter(|(_, at, _)| from_an_edge(*at) <= VOXEL * 0.75).collect();
        let on_face: Vec<_> =
            voxels.iter().filter(|(_, at, _)| from_an_edge(*at) >= ball).collect();
        assert!(
            on_edge.len() > 25 && on_face.len() > 300,
            "the fixture has {} voxels on the edge and {} on the faces",
            on_edge.len(),
            on_face.len()
        );
        let caught = on_edge.iter().filter(|(_, _, slot)| *slot == 4).count();
        assert!(
            caught * 10 > on_edge.len() * 8,
            "only {caught} of the {} voxels on the edge were caught",
            on_edge.len()
        );
        let stray = on_face.iter().filter(|(_, _, slot)| *slot != 0).count();
        assert_eq!(stray, 0, "{stray} voxels of the flat faces took a drybrush");

        // The control for "leaves the faces clean": a loaded brush does not.
        let mut loaded = cube();
        Coat::LOADED.apply(&brush, &mut loaded, &stamp, 4, &mut TouchScratch::new());
        let filled = painted_near(&loaded, ON_EDGE, 7.5)
            .iter()
            .filter(|(_, at, slot)| from_an_edge(*at) >= ball && *slot == 4)
            .count();
        assert_eq!(filled, on_face.len(), "the loaded control did not paint the faces");
    }

    /// An edge catches more on the side the brush comes at. The edge between
    /// the +x and +y faces, brushed toward -x, takes more paint on its +x
    /// side; brushed toward -y, more on its +y side.
    #[test]
    fn a_drybrush_catches_more_on_the_side_it_comes_at() {
        let brush = paint_brush(8.0);
        let normal = Vec3::new(1.0, 1.0, 0.0).normalize();
        // Asked for enough that a side facing away falls short and a side
        // facing in does not. A sharp edge is proud of the brush's ball by
        // two fifths of its radius, the most a right angle stands, and the
        // faces fall away from it across the ball: a light catch takes the
        // edge's own band, and the side facing away less of it.
        // A light catch: the whole band round a sharp edge is convex at the
        // ball's size (round two), and what decides is the facing.
        let dry = Touch::Drybrush(Drybrush { catch: 0.2, streak: 0.0, bristle_mm: 0.4 });
        let sides = |travel: Vec3| {
            let stamp = Stamp::new(ON_EDGE, normal, BrushDirection::Add).with_tangent(travel);
            let mut volume = cube();
            coat(dry).apply(&brush, &mut volume, &stamp, 4, &mut TouchScratch::new());
            let caught: Vec<_> = painted_near(&volume, ON_EDGE, 7.5)
                .into_iter()
                .filter(|(_, _, slot)| *slot == 4)
                .collect();
            // Which side of the edge's own diagonal a voxel is on.
            let on_x = caught.iter().filter(|(_, at, _)| at.x > at.y).count();
            let on_y = caught.iter().filter(|(_, at, _)| at.y > at.x).count();
            (on_x, on_y)
        };
        let (x_side, y_side) = sides(-Vec3::X);
        assert!(
            x_side > 20 && x_side > y_side * 2,
            "brushed toward -x the edge took {x_side} on its x side and {y_side} on its y side"
        );
        let (x_side, y_side) = sides(-Vec3::Y);
        assert!(
            y_side > 20 && y_side > x_side * 2,
            "brushed toward -y the edge took {x_side} on its x side and {y_side} on its y side"
        );
        // And with no direction of travel it has no preference.
        let (x_side, y_side) = sides(Vec3::ZERO);
        assert_eq!(x_side, y_side, "a brush that has not moved favoured a side");
    }

    /// What counts as raised is the brush's size to say. A cube whose edges
    /// are rounded to 3 mm (six voxels; at four, 2 mm, the lattice of a
    /// ball of a millimetre read the round a fifth of a millimetre proud of
    /// it): a small drybrush, whose ball is rounder than
    /// nothing there, leaves the rounded edge clean; a large one, whose
    /// ball is far rounder than the edge, catches it. On a sharp edge both
    /// catch.
    #[test]
    fn the_brush_size_decides_what_is_raised() {
        let rounded = || {
            let mut volume = Volume::new(VOXEL);
            let reach = Vec3::splat(HALF + NARROW_BAND * VOXEL * 2.0);
            volume.edit_box(-reach, reach, move |position, _| {
                let round = 3.0;
                let outside = position.abs() - Vec3::splat(HALF - round);
                let distance =
                    outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0) - round;
                (distance / VOXEL).clamp(crate::brick::INSIDE, crate::brick::OUTSIDE)
            });
            volume
        };
        let normal = Vec3::new(1.0, 1.0, 0.0).normalize();
        let on_round = Vec3::new(HALF - 3.0, HALF - 3.0, 0.0) + normal * 3.0;
        let dry = Touch::Drybrush(Drybrush { catch: 0.7, streak: 0.0, bristle_mm: 0.4 });
        let caught = |volume: &mut Volume, at: Vec3, radius: f32| {
            let stamp = Stamp::new(at, normal, BrushDirection::Add);
            coat(dry).apply(&paint_brush(radius), volume, &stamp, 4, &mut TouchScratch::new());
            painted_near(volume, at, 1.5).iter().filter(|v| v.2 == 4).count()
        };
        let small = caught(&mut rounded(), on_round, 2.0);
        let large = caught(&mut rounded(), on_round, 10.0);
        assert_eq!(small, 0, "a small drybrush caught {small} of a rounded edge");
        assert!(large > 20, "a large drybrush caught only {large} of a rounded edge");
        assert!(caught(&mut cube(), ON_EDGE, 2.0) > 10, "a small drybrush missed a sharp edge");
        assert!(caught(&mut cube(), ON_EDGE, 10.0) > 10, "a large drybrush missed a sharp edge");
    }

    /// The brush runs out. Less load never catches a voxel that more load
    /// missed, and none catches nothing.
    #[test]
    fn a_drybrush_runs_out() {
        let brush = paint_brush(8.0);
        let stamp = Stamp::new(ON_EDGE, Vec3::new(1.0, 1.0, 0.0).normalize(), BrushDirection::Add);
        let dry = Touch::Drybrush(Drybrush { catch: 0.6, streak: 0.6, bristle_mm: 0.5 });
        let with_load = |load: f32| {
            let mut volume = cube();
            Coat { load, ..coat(dry) }.apply(
                &brush,
                &mut volume,
                &stamp,
                4,
                &mut TouchScratch::new(),
            );
            painted_near(&volume, ON_EDGE, 7.5)
        };
        let (full, half, none) = (with_load(1.0), with_load(0.6), with_load(0.0));
        let count = |voxels: &[(IVec3, Vec3, u8)]| voxels.iter().filter(|v| v.2 == 4).count();
        assert!(count(&full) > 100, "a full brush caught only {}", count(&full));
        assert!(
            count(&half) > 10 && count(&half) * 10 < count(&full) * 9,
            "a brush at 0.6 caught {} against {} when full",
            count(&half),
            count(&full)
        );
        assert_eq!(count(&none), 0, "an empty brush left paint");
        for (less, more) in half.iter().zip(&full) {
            assert!(
                less.2 == 0 || more.2 == 4,
                "{} was caught by less load and not by more",
                less.0
            );
        }
    }

    /// Streaks: with `streak` up, the paint along an edge is broken into
    /// runs, and the runs lie along the stroke.
    #[test]
    fn a_streaky_drybrush_breaks_the_line_into_runs_along_the_stroke() {
        let brush = paint_brush(10.0);
        let normal = Vec3::new(1.0, 1.0, 0.0).normalize();
        // Along the edge, so facing plays no part: the edge's normal is
        // square to the travel.
        let stamp = Stamp::new(ON_EDGE, normal, BrushDirection::Add).with_tangent(Vec3::Z);
        let along_the_edge = |streak: f32| {
            let dry = Touch::Drybrush(Drybrush { catch: 0.6, streak, bristle_mm: 0.5 });
            let mut volume = cube();
            coat(dry).apply(&brush, &mut volume, &stamp, 4, &mut TouchScratch::new());
            // The voxels of the edge itself, in order along it.
            (-16..=16).map(|z| volume.colour().at(IVec3::new(24, 24, z)) == 4).collect::<Vec<_>>()
        };
        let solid = along_the_edge(0.0);
        assert!(solid.iter().all(|on| *on), "with no streak the edge is not painted end to end");

        // Brushed ALONG the edge, a bristle either rides the edge or does
        // not: the line is nearly all on or nearly all off, in long runs.
        let streaked = along_the_edge(1.0);
        let changes = streaked.windows(2).filter(|pair| pair[0] != pair[1]).count();
        assert!(
            changes <= 4,
            "brushed along the edge the line changed {changes} times in 33 voxels"
        );

        // Brushed ACROSS it, each bristle crosses the edge once, so the line
        // is cut into as many pieces as there are bristles.
        let across = Stamp::new(ON_EDGE, normal, BrushDirection::Add)
            .with_tangent(Vec3::new(1.0, -1.0, 0.0).normalize());
        let dry = Touch::Drybrush(Drybrush { catch: 0.6, streak: 1.0, bristle_mm: 0.5 });
        let mut volume = cube();
        coat(dry).apply(&brush, &mut volume, &across, 4, &mut TouchScratch::new());
        let crossed: Vec<bool> =
            (-16..=16).map(|z| volume.colour().at(IVec3::new(24, 24, z)) == 4).collect();
        let on = crossed.iter().filter(|on| **on).count();
        let cuts = crossed.windows(2).filter(|pair| pair[0] != pair[1]).count();
        assert!(on > 6 && on < 30, "brushed across, {on} of 33 edge voxels took paint");
        assert!(cuts >= 5, "brushed across the edge the line was cut only {cuts} times");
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
                                if !dry.catches(raised, facing, bristle, load) {
                                    continue;
                                }
                                let label = format!(
                                    "catch {catch} streak {streak} bristle {bristle} \
                                     raised {raised} facing {facing} load {load}"
                                );
                                assert!(raised > 0.0, "a flat was caught: {label}");
                                assert!(dry.catches(1.0, facing, bristle, load), "raised: {label}");
                                assert!(dry.catches(raised, 1.0, bristle, load), "facing: {label}");
                                assert!(dry.catches(raised, facing, bristle, 1.0), "load: {label}");
                                let more = Drybrush { catch: 1.0, ..dry };
                                assert!(
                                    more.catches(raised, facing, bristle, load),
                                    "catch: {label}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    /// A sponge's density is the share of a flat it covers, more density
    /// only adds, and the speckle is one speckle all the way through the
    /// band.
    #[test]
    fn a_sponge_covers_its_density_of_a_flat_and_the_same_specks_through_the_band() {
        let brush = paint_brush(10.0);
        let stamp = Stamp::new(ON_FLAT, Vec3::Z, BrushDirection::Add);
        let sponged = |density: f32| {
            let sponge =
                Touch::Sponge(Sponge { density, grain_mm: 1.0, edges: 0.0, ..Sponge::PLAIN });
            let mut volume = cube();
            coat(sponge).apply(&brush, &mut volume, &stamp, 5, &mut TouchScratch::new());
            volume
        };
        // The layer of voxels on the surface itself, well inside the disc.
        let share = |volume: &Volume| {
            let layer: Vec<_> = painted_near(volume, ON_FLAT, 9.0)
                .into_iter()
                .filter(|(voxel, _, _)| voxel.z == 24)
                .collect();
            assert!(layer.len() > 900, "the layer is only {} voxels", layer.len());
            layer.iter().filter(|v| v.2 == 5).count() as f32 / layer.len() as f32
        };
        let (light, heavy) = (sponged(0.3), sponged(0.6));
        let (light_share, heavy_share) = (share(&light), share(&heavy));
        assert!(
            (light_share - 0.3).abs() < 0.08,
            "a sponge of density 0.3 covered {light_share} of a flat"
        );
        assert!(
            (heavy_share - 0.6).abs() < 0.08,
            "a sponge of density 0.6 covered {heavy_share} of a flat"
        );
        for (less, more) in
            painted_near(&light, ON_FLAT, 9.0).iter().zip(painted_near(&heavy, ON_FLAT, 9.0))
        {
            assert!(less.2 == 0 || more.2 == 5, "{} lost its speck to more density", less.0);
        }

        // Through the band: every voxel above and below a surface voxel has
        // what the surface voxel has.
        let mut columns = 0;
        for (voxel, _, slot) in painted_near(&light, ON_FLAT, 8.0) {
            if voxel.z != 24 {
                continue;
            }
            columns += 1;
            for depth in [-2, -1, 1, 2] {
                let other = light.colour().at(voxel + IVec3::new(0, 0, depth));
                assert_eq!(other, slot, "the speck at {voxel} is not the speck {depth} from it");
            }
        }
        assert!(columns > 700, "only {columns} columns were compared");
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

    /// A sponge leaves more on edges when asked to, and at full bias an edge
    /// is covered whatever the density.
    #[test]
    fn a_sponge_can_favour_the_edges() {
        let brush = paint_brush(8.0);
        let stamp = Stamp::new(ON_EDGE, Vec3::new(1.0, 1.0, 0.0).normalize(), BrushDirection::Add);
        let on_the_edge = |edges: f32| {
            let sponge =
                Touch::Sponge(Sponge { density: 0.1, grain_mm: 1.0, edges, ..Sponge::PLAIN });
            let mut volume = cube();
            coat(sponge).apply(&brush, &mut volume, &stamp, 5, &mut TouchScratch::new());
            let line: Vec<bool> =
                (-12..=12).map(|z| volume.colour().at(IVec3::new(24, 24, z)) == 5).collect();
            line.iter().filter(|on| **on).count() as f32 / line.len() as f32
        };
        let (plain, biased) = (on_the_edge(0.0), on_the_edge(1.0));
        assert!(plain < 0.4, "with no bias a thin sponge covered {plain} of the edge");
        assert!(biased > 0.8, "at full bias a thin sponge covered only {biased} of the edge");
    }

    /// Two stamps of one stroke give a voxel the same answer, so going over a
    /// place twice within a stroke adds nothing. A second stroke, with its
    /// own seed, does add.
    #[test]
    fn stamps_of_one_stroke_agree_and_a_second_stroke_adds() {
        let brush = paint_brush(8.0);
        let first = Stamp::new(ON_FLAT, Vec3::Z, BrushDirection::Add).with_tangent(Vec3::X);
        // A quarter of a radius on, as a stroke spaces them, and the stroke
        // has turned a little.
        let second = Stamp::new(ON_FLAT + Vec3::new(2.0, 0.0, 0.0), Vec3::Z, BrushDirection::Add)
            .with_tangent(Vec3::new(1.0, 0.3, 0.0).normalize());
        let sponge = coat(Touch::Sponge(Sponge {
            density: 0.3,
            grain_mm: 1.0,
            edges: 0.5,
            ..Sponge::PLAIN
        }));
        let under_the_first = |volume: &Volume| painted_near(volume, ON_FLAT, 7.9);

        let mut once = cube();
        sponge.apply(&brush, &mut once, &first, 5, &mut TouchScratch::new());
        let mut twice = cube();
        sponge.apply(&brush, &mut twice, &first, 5, &mut TouchScratch::new());
        sponge.apply(&brush, &mut twice, &second, 5, &mut TouchScratch::new());
        assert_eq!(
            under_the_first(&twice),
            under_the_first(&once),
            "a second stamp of the same stroke changed what the first had decided"
        );

        let mut again = cube();
        sponge.apply(&brush, &mut again, &first, 5, &mut TouchScratch::new());
        Coat { seed: 8, ..sponge }.apply(&brush, &mut again, &second, 5, &mut TouchScratch::new());
        let count = |voxels: Vec<(IVec3, Vec3, u8)>| voxels.iter().filter(|v| v.2 == 5).count();
        let (one, two) = (count(under_the_first(&once)), count(under_the_first(&again)));
        assert!(two > one + one / 4, "a second stroke added only {} to {one}", two - one);
    }

    /// A mirrored sponge is the mirror image, speck for speck.
    #[test]
    fn a_mirrored_stamp_leaves_the_mirror_image() {
        let brush = paint_brush(6.0);
        let at = Vec3::new(5.0, 2.0, HALF);
        let stamp = Stamp::new(at, Vec3::Z, BrushDirection::Add).with_tangent(Vec3::X);
        let sponge = coat(Touch::Sponge(Sponge {
            density: 0.4,
            grain_mm: 1.0,
            edges: 0.0,
            ..Sponge::PLAIN
        }));
        let mut volume = cube();
        sponge.apply_symmetric(
            &brush,
            &mut volume,
            &stamp,
            5,
            Symmetry::X,
            Vec3::ZERO,
            &mut TouchScratch::new(),
        );
        let here = painted_near(&volume, at, 5.5);
        let on = here.iter().filter(|v| v.2 == 5).count();
        assert!(on > 100 && on < here.len() - 100, "the fixture is all or nothing: {on}");
        for (voxel, _, slot) in &here {
            let twin = IVec3::new(-voxel.x, voxel.y, voxel.z);
            assert_eq!(volume.colour().at(twin), *slot, "{voxel} and {twin} are not twins");
        }

        // The control: the same sponge put down at the twin's place as a
        // stamp of its own is NOT the mirror image, so the agreement above
        // was the flip's doing and not the noise happening to be symmetric.
        let mut unflipped = cube();
        let twin_stamp = Stamp::new(at * Vec3::new(-1.0, 1.0, 1.0), Vec3::Z, BrushDirection::Add)
            .with_tangent(-Vec3::X);
        sponge.apply(&brush, &mut unflipped, &stamp, 5, &mut TouchScratch::new());
        sponge.apply(&brush, &mut unflipped, &twin_stamp, 5, &mut TouchScratch::new());
        let differing = here
            .iter()
            .filter(|(voxel, _, slot)| {
                unflipped.colour().at(IVec3::new(-voxel.x, voxel.y, voxel.z)) != *slot
            })
            .count();
        assert!(differing > 100, "the control is symmetric by accident: {differing} differ");
    }

    /// A mirrored drybrush lays its bristles as the mirror image too. The
    /// sponge above cannot show this, because a sponge has no direction: the
    /// bristle lines are laid out along the stroke, and the twin's have to
    /// be laid out along the SOURCE stroke and read through the flip.
    #[test]
    fn a_mirrored_drybrush_streaks_the_mirror_image() {
        let brush = paint_brush(9.0);
        // The edge between the +x and +z faces, and its twin between -x and
        // +z. Brushed across, with full streak, so the line is cut by the
        // bristles and where it is cut is the thing compared.
        let at = Vec3::new(HALF, 0.0, HALF);
        let normal = Vec3::new(1.0, 0.0, 1.0).normalize();
        let travel = Vec3::new(1.0, 0.3, -1.0).normalize();
        let stamp = Stamp::new(at, normal, BrushDirection::Add).with_tangent(travel);
        let dry = coat(Touch::Drybrush(Drybrush { catch: 0.45, streak: 1.0, bristle_mm: 0.5 }));
        let mut volume = cube();
        dry.apply_symmetric(
            &brush,
            &mut volume,
            &stamp,
            4,
            Symmetry::X,
            Vec3::ZERO,
            &mut TouchScratch::new(),
        );
        let line = |x: i32| -> Vec<bool> {
            (-14..=14).map(|y| volume.colour().at(IVec3::new(x, y, 24)) == 4).collect()
        };
        let (here, there) = (line(24), line(-24));
        let on = here.iter().filter(|on| **on).count();
        let cuts = here.windows(2).filter(|pair| pair[0] != pair[1]).count();
        assert!(on > 4 && on < 26 && cuts >= 4, "the line is not streaked: {on} on, {cuts} cuts");
        assert_eq!(there, here, "the twin's streaks are not the mirror image");
    }

    /// Erasing goes through the same gate: a sponge with slot 0 chips paint
    /// off, and leaves the field alone like every paint stamp.
    #[test]
    fn a_sponge_can_chip_paint_off_and_never_moves_the_field() {
        let brush = paint_brush(8.0);
        let stamp = Stamp::new(ON_FLAT, Vec3::Z, BrushDirection::Add);
        let untouched = cube();
        let mut volume = cube();
        Coat::LOADED.apply(&brush, &mut volume, &stamp, 6, &mut TouchScratch::new());
        let before = painted_near(&volume, ON_FLAT, 7.5);
        let sponge = coat(Touch::Sponge(Sponge {
            density: 0.3,
            grain_mm: 1.0,
            edges: 0.0,
            ..Sponge::PLAIN
        }));
        sponge.apply(
            &brush,
            &mut volume,
            &stamp,
            crate::colour::UNPAINTED,
            &mut TouchScratch::new(),
        );
        let after = painted_near(&volume, ON_FLAT, 7.5);
        let chipped = after.iter().filter(|v| v.2 == 0).count();
        assert!(before.iter().all(|v| v.2 == 6), "the base coat is not whole");
        assert!(
            chipped * 10 > after.len() && chipped * 2 < after.len(),
            "{chipped} of {} voxels were chipped",
            after.len()
        );
        crate::testing::assert_same_field(
            &volume,
            &untouched,
            "a gated paint stamp moved the field",
        );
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
    use crate::brush::BrushDirection;

    /// The catch preview's walk as it was before issue 240 (every voxel of
    /// the half layer, a step of its value down the unit gradient), for
    /// [`what_the_surface_test_costs_the_preview`] to time beside it.
    fn half_layer_walk(
        volume: &Volume,
        centre: Vec3,
        radius: f32,
        dry: Drybrush,
        region: &mut FieldRegion,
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
            let mut scratch = TouchScratch::new();
            let mut old = FieldRegion::new();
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

    #[test]
    #[ignore = "a measurement, not a claim: run by hand, in release"]
    fn what_a_gated_stamp_costs() {
        for (voxel, radius, flat) in
            [(0.25_f32, 3.0_f32, false), (0.25, 10.0, false), (0.1, 5.0, false), (0.25, 10.0, true)]
        {
            let mut volume = Volume::new(voxel);
            if flat {
                // A face lying exactly on a lattice plane: the worst case,
                // where every voxel answers for a point in eight cells.
                let reach = Vec3::splat(30.0 + NARROW_BAND * voxel * 2.0);
                volume.edit_box(-reach, reach, move |position, _| {
                    let outside = position.abs() - Vec3::splat(30.0);
                    let distance =
                        outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
                    (distance / voxel).clamp(crate::brick::INSIDE, crate::brick::OUTSIDE)
                });
            } else {
                volume.seed_sphere(Vec3::ZERO, 30.0);
            }
            let brush = Brush { kind: crate::brush::BrushKind::Paint, radius, ..Brush::default() };
            let stamp = Stamp::new(Vec3::new(0.0, 0.0, 30.0), Vec3::Z, BrushDirection::Add)
                .with_tangent(Vec3::X);
            let mut region = TouchScratch::new();
            let mut time = |coat: Coat| {
                let rounds = 20;
                let started = web_time::Instant::now();
                for round in 0..rounds {
                    coat.apply(&brush, &mut volume, &stamp, 1 + (round % 2) as u8, &mut region);
                }
                started.elapsed().as_secs_f64() * 1000.0 / f64::from(rounds)
            };
            let base = Coat { seed: 1, origin: Vec3::ZERO, load: 1.0, touch: Touch::Loaded };
            let loaded = time(base);
            let dry = time(Coat { touch: Touch::Drybrush(Drybrush::default()), ..base });
            let sponge = time(Coat { touch: Touch::Sponge(Sponge::default()), ..base });
            eprintln!(
                "flat {flat}, voxel {voxel} mm, radius {radius} mm ({} voxels): loaded {loaded:.2} ms, \
                 drybrush {dry:.2} ms, sponge {sponge:.2} ms",
                radius / voxel
            );
        }
    }

    /// The reworked sponge, stage 4 of `docs/PAINT-RACK.md`.
    mod reworked {
        use super::*;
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
                    let rolled = volume.rolled_at(&volume.relief(ball), floor, ball);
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
            fn every_foam_covers_its_density(density in 0.1f32..0.9, foam in foam(), seed in 0u32..1000) {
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
                        f32::from(u8::from(sponge.catches(0.0, 0.0, 1.0, speck)))
                    };
                }
                let share = caught / samples as f32;
                prop_assert!((share - density).abs() < 0.12, "{:?} at {} caught {}", foam, density, share);
            }
        }
    }
}
