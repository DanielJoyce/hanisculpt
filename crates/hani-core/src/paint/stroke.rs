// SPDX-License-Identifier: AGPL-3.0-only

//! A stroke of paint: one colour, laid over the surface once, however many
//! stamps the stroke is made of.
//!
//! # A stroke is a layer
//!
//! A brush that blended its colour into the surface at every stamp would
//! compound. A stroke is hundreds of overlapping stamps, a voxel under it is
//! under eight or so of them, and each would lay its share over the last
//! one's result: a stroke at half strength would come out nearly opaque, a
//! slow stroke darker than a fast one, and the soft edge of the brush would
//! be eaten from the inside.
//!
//! So nothing here reads what the last stamp wrote. Through a stroke each
//! voxel keeps its **coverage**, and what it holds is
//!
//! ```text
//! laid(what it held when the stroke began, the pigment, coverage)
//! ```
//!
//! worked out from the paint as it was before the stroke, which the open
//! undo record already holds ([`Volume::edit_paint_bricks`]). A second
//! stroke lays a second coat.
//!
//! # Coverage: the most, and what was deposited
//!
//! The coverage is the larger of two numbers, held to one coat:
//!
//! - the **most** any one stamp of the stroke gave the voxel, which is
//!   what a click without moving lays: the brush's own falloff;
//! - what the stroke has **deposited** there as it travelled: each stamp
//!   lays what it reaches by the distance it moved, scaled so that the
//!   middle of one straight pass is one coat. A slow stroke and a fast one
//!   deposit the same.
//!
//! The coverage was the most alone until 2026-11-25, when the maintainer
//! saw a return pass laid beside a first one leave a paler seam between
//! them, and a turn leave a pale wedge inside its corner: each of those is
//! reached only by the soft edges of the brush, and the most of two soft
//! edges is less than either middle. Deposited, the two edges add up to a
//! coat. A stroke still never lays more than a coat, so going over paint
//! with the same stroke never makes it paler or darker than a coat of it.
//!
//! # Linear light
//!
//! Colours are stored as sRGB and mixed as light. Half a coat of red over
//! green is the olive a palette gives and not the brown that averaging the
//! bytes does. [`laid`] is the whole of that arithmetic, and the shader's
//! compositing of paint over clay is its twin.

use contracts::{debug_ensures, debug_requires, test_ensures};
use glam::{IVec3, Vec3};
use rustc_hash::FxHashMap;

use crate::brick::{BRICK_VOXELS, BrickCoord, NARROW_BAND};
use crate::brush::behind::{self, BEYOND, Behind, Twins, Under, Within};
use crate::brush::facing::{self, Side, on_its_side};
use crate::brush::{Brush, Flip, Stamp, Symmetry};
use crate::mask::free;
use crate::paint::field::{Rgba, bricks_between};
use crate::volume::plan::Visit;

use crate::paint::ball::{MOST_BALLS, field_read_within, quantised, touch_region};
use crate::paint::catch::{Drybrush, Frame, Sponge, ball_for, raised, shut};
use crate::paint::far_field::Region;
use crate::paint::layers::Holds;
use crate::paint::mirror::Asks;
use crate::paint::varnish::Varnished;
use crate::paint::{Finish, linear, srgb};
use crate::surface;
use crate::volume::Volume;

/// How the pigment combines with what is under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Covers.
    #[default]
    Paint,
    /// Takes paint off, back toward the clay. The colour is not read.
    Erase,
}

/// What is on the brush: a colour and a varnish's finish, of which the layer
/// takes the one it holds ([`Holds`]).
///
/// The brush does not say which, so that a colour cannot be laid as a finish
/// nor a finish as a colour: until issue 509 it did, and the engine laid
/// either on any layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pigment {
    /// sRGB: what a layer of colour takes.
    pub colour: [u8; 3],
    /// What a Varnish layer takes.
    pub finish: Finish,
    /// How much of it a full touch of the brush lays, 0..=1.
    pub opacity: f32,
    pub mode: Mode,
}

/// How far apart two colours are, in the furthest of their channels, that one
/// laid over the other is seen for all it is, for [`Pigment::changes`].
const UNLIKE: f32 = 32.0;

impl Pigment {
    /// Black, or a matte varnish, laid whole.
    pub const PLAIN: Self =
        Self { colour: [0; 3], finish: Finish::Matte, opacity: 1.0, mode: Mode::Paint };

    /// How much paint comes or goes where `amount` of this is laid over
    /// `before` on a layer that `holds` its kind, 0..=1: what the catch preview
    /// shows (issue 261). An eraser takes off its share of what is there. Paint
    /// is shown for all that is laid over the bare body or over another paint,
    /// and over its own colour or finish only for what it adds to the coverage.
    ///
    /// Of a finish over another that is what is laid, whether it shows or
    /// gathers (`paint/varnish.rs`): `amount` is a mean over specks, of which
    /// some turn a point that the mean of them would not.
    #[debug_ensures((0.0..=1.0).contains(&ret))]
    pub(super) fn changes(self, holds: Holds, before: Rgba, amount: f32) -> f32 {
        let a = (amount * self.opacity).clamp(0.0, 1.0);
        let under = f32::from(before[3]) / 255.0;
        if self.mode == Mode::Erase {
            return under * a;
        }
        let alike = match holds {
            Holds::Colour => {
                let apart = self.colour.iter().zip(before).map(|(to, from)| to.abs_diff(from));
                1.0 - (f32::from(apart.max().unwrap_or(0)) / UNLIKE).min(1.0)
            }
            Holds::Finish => f32::from(u8::from(Finish::held(before) == Some(self.finish))),
        };
        a * (1.0 - under * alike)
    }
}

impl Default for Pigment {
    fn default() -> Self {
        Self::PLAIN
    }
}

/// What of the surface under the brush the paint comes off on.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Catch {
    /// All of it.
    #[default]
    All,
    /// What stands up into a nearly dry brush.
    Raised(Drybrush),
    /// The specks of a sponge.
    Specks(Sponge),
}

/// One stroke's worth of paint: what is on the brush, how it catches, and
/// the things that are fixed from the press to the release.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lay {
    pub pigment: Pigment,
    pub catch: Catch,
    /// Fixed for a stroke, different between strokes: which speckle, which
    /// bristles. See [`crate::paint::catch`] for why it is not per stamp.
    pub seed: u32,
    /// Where the stroke began, in world space. Bristle lines are counted
    /// from here.
    pub origin: Vec3,
    /// How much paint is left on a dry brush, 1 down to 0.
    pub load: f32,
}

impl Lay {
    /// A loaded brush of `pigment`, which reads none of the other fields.
    pub fn loaded(pigment: Pigment) -> Self {
        Self { pigment, catch: Catch::All, seed: 0, origin: Vec3::ZERO, load: 1.0 }
    }
}

/// What a voxel holds once `amount` of a full touch of `pigment` is laid
/// over `before`, on a layer that `holds` the one or the other. `amount` is
/// the stroke's coverage of the voxel, 0..=1, and the pigment's opacity
/// scales it.
///
/// Straight alpha in and out, a colour mixed in linear light. A finish is a
/// category and is not mixed (issue 434): the voxel keeps one, and what is
/// laid of another gathers until it takes over (`paint/varnish.rs`).
/// Nothing laid is `before` to the bit, and a voxel left with no coverage is
/// bare.
pub fn laid(before: Rgba, pigment: Pigment, holds: Holds, amount: f32) -> Rgba {
    Ready::of(pigment, holds).over(before, amount)
}

/// sRGB to linear light, a byte at a time, from a table: a stamp asks this
/// of three channels of every voxel under it, and the curve is a power.
pub(super) fn light(byte: u8) -> f32 {
    static TABLE: std::sync::LazyLock<[f32; 256]> =
        std::sync::LazyLock::new(|| std::array::from_fn(|byte| linear([byte as u8; 3])[0]));
    TABLE[usize::from(byte)]
}

/// Linear light back to an sRGB byte: [`srgb`] to the bit, without its
/// power.
///
/// A stamp asks this of three channels of every voxel it lays paint on.
/// What the three savings of this file are worth together (this table,
/// the one for [`light`], and making the pigment [`Ready`] once a stamp),
/// measured with `what_a_stamp_of_paint_costs` in release on one core of
/// the build container, for a loaded stamp that lays paint on every voxel
/// under it: 3.8 ms before them and about 3.0 after at 40 voxels of
/// radius, 9.8 and about 5.0 at 50. Runs of the measurement differ from
/// each other by about a fifth, so the first of those is a small gain and
/// the second is a real one.
///
/// Exact and not approximate, because a stroke that passes over paint must
/// hand back the bytes it found. For each level the least value that
/// [`srgb`] gives that level is found once, by bisection on `srgb` itself,
/// and a value is encoded by where it falls among those: a coarse table
/// says where to start looking, and it is never more than a step or two
/// away.
struct Encode {
    /// `least[level]` is the least value that encodes to `level` or more.
    least: [f32; 256],
    /// The level of the low end of each of 4096 equal parts of 0..=1.
    start: [u8; 4097],
}

impl Encode {
    fn new() -> Self {
        let exact = |c: f32| srgb([c; 3])[0];
        let mut least = [0.0_f32; 256];
        for (level, slot) in least.iter_mut().enumerate().skip(1) {
            // The least f32 in 0..=1 that encodes to this level or more.
            // Non-negative floats order as their bits do.
            let (mut below, mut at) = (0.0_f32.to_bits(), 1.0_f32.to_bits());
            while at - below > 1 {
                let middle = below + (at - below) / 2;
                if usize::from(exact(f32::from_bits(middle))) >= level {
                    at = middle;
                } else {
                    below = middle;
                }
            }
            *slot = f32::from_bits(at);
        }
        let start = std::array::from_fn(|part| exact(part as f32 / 4096.0));
        Self { least, start }
    }

    #[test_ensures(ret == srgb([c; 3])[0], "the table is the curve")]
    fn byte(&self, c: f32) -> u8 {
        let c = c.clamp(0.0, 1.0);
        // A value that is not a number is nothing, as `srgb` has it.
        let mut level = usize::from(self.start[(c * 4096.0) as usize]);
        while level < 255 && c >= self.least[level + 1] {
            level += 1;
        }
        level as u8
    }
}

pub(super) fn encode(colour: [f32; 3]) -> [u8; 3] {
    static ENCODE: std::sync::LazyLock<Encode> = std::sync::LazyLock::new(Encode::new);
    colour.map(|c| ENCODE.byte(c))
}

/// A pigment made ready to lay: its colour as light, worked out once for a
/// stamp and not once for every voxel under it.
#[derive(Debug, Clone, Copy)]
struct Ready {
    over: Over,
    opacity: f32,
    mode: Mode,
}

/// What a [`Ready`] lays.
#[derive(Debug, Clone, Copy)]
enum Over {
    /// A colour, as light.
    Colour([f32; 3]),
    Finish(Finish),
}

impl Ready {
    fn of(pigment: Pigment, holds: Holds) -> Self {
        let over = match holds {
            Holds::Colour => Over::Colour(pigment.colour.map(light)),
            Holds::Finish => Over::Finish(pigment.finish),
        };
        Self { over, opacity: pigment.opacity, mode: pigment.mode }
    }

    /// [`laid`], which is this.
    #[debug_requires(!amount.is_nan() && !self.opacity.is_nan(), "an amount is a number")]
    #[debug_ensures(ret == crate::paint::field::stored(ret), "laid as paint is stored")]
    #[debug_ensures(self.mode != Mode::Erase || ret[3] <= before[3], "an eraser adds nothing")]
    #[debug_ensures(
        self.mode == Mode::Erase
            || ret[3] >= before[3]
            || matches!(self.over, Over::Finish(_)) && Finish::held(before).is_none(),
        "paint takes nothing off that is there"
    )]
    fn over(&self, before: Rgba, amount: f32) -> Rgba {
        let a = (amount * self.opacity).clamp(0.0, 1.0);
        let under_a = f32::from(before[3]) / 255.0;
        let alpha = |coverage: f32| (coverage.clamp(0.0, 1.0) * 255.0).round() as u8;
        match (self.mode, self.over) {
            // What is left is what was there, colour or finish, less.
            (Mode::Erase, over) => {
                let varnished = match over {
                    Over::Colour(_) => None,
                    Over::Finish(_) => Varnished::erased(before, a),
                };
                let [r, g, b, _] = before;
                varnished.unwrap_or_else(|| {
                    crate::paint::field::stored([r, g, b, alpha(under_a * (1.0 - a))])
                })
            }
            (Mode::Paint, Over::Colour(over)) => {
                let under = [light(before[0]), light(before[1]), light(before[2])];
                let coverage = a + under_a * (1.0 - a);
                let mix = |c: usize| (over[c] * a + under[c] * under_a * (1.0 - a)) / coverage;
                let [r, g, b] = encode([mix(0), mix(1), mix(2)]);
                crate::paint::field::stored([r, g, b, alpha(coverage)])
            }
            (Mode::Paint, Over::Finish(finish)) => Varnished::laid(before, finish, a),
        }
    }
}

/// A stroke in progress: the coverage it has given so far, and the scratch
/// its stamps work in.
///
/// Kept by the caller from one stroke to the next, so that a stroke does
/// not allocate once it is under way. [`PaintStroke::begin`] starts a new
/// one.
///
/// **A stroke of paint is laid inside an undo stroke**
/// ([`Volume::begin_stroke`]), one for one. What a voxel held before the
/// stroke is read back from the undo record, and with none open there is
/// no "before": each stamp would lay over the last one's result, which is
/// the compounding this type exists to prevent. A debug build refuses a
/// stamp laid outside one.
#[derive(Debug, Default)]
pub struct PaintStroke {
    /// What this stroke has given each voxel, a brick at a time. Only the
    /// bricks a stamp has laid paint in.
    coverage: FxHashMap<BrickCoord, Cover>,
    /// The last stamp of this stroke: the brush is swept from there to the
    /// next.
    last: Option<End>,
    /// Where the model is its own mirror image: of the field and not of the
    /// stroke, so the next stroke has it as well.
    pub(super) twins: Twins,
}

/// The brush's footprint between two stamps: a disc pressed onto the
/// surface and dragged from one to the other.
///
/// Not a ball about each stamp, for two reasons that were both seen on a
/// screen before this was written. A ball lays less on a voxel a layer
/// under the surface than on the one above it, since the one under is
/// further from the middle; neighbouring vertices of the mesh read from
/// different layers, and a stroke came out hatched at the scale of the
/// lattice. And balls a quarter of a radius apart are a string of beads
/// once the stroke is faster than the stamps.
///
/// So how much of the brush a voxel is under is measured ACROSS the
/// surface, along the stamps' own normal, and to the path between the two
/// stamps and not to either one. Every voxel on a line through the band
/// gets the same, and the path is one stripe.
#[derive(Debug, Clone, Copy)]
struct Sweep {
    from: Vec3,
    to: Vec3,
    /// How hard the pen was pressed at each end. Between them it is taken
    /// to have changed evenly, so that a stroke swells and thins along its
    /// length and not in steps a stamp long.
    pressed: (f32, f32),
    along: Vec3,
    /// One over the squared length of the path as seen along the axis, or
    /// nothing for a stamp that has not moved.
    per_length: f32,
    axis: Vec3,
    /// The side of the model it is on ([`on_its_side`]).
    side: Side,
    radius: f32,
}

impl Sweep {
    /// The sweep from `one` stamp to `other`.
    ///
    /// The same sweep whichever of the two is given first, to the bit, and
    /// its mirror image for mirrored stamps, to the bit: the ends are put
    /// in an order that neither a reversal nor a mirror changes before
    /// anything is worked out from them. A stroke walked backwards lays
    /// the paint it lays forwards, and a property test holds it to that.
    fn between(one: End, other: End, radius: f32) -> Self {
        let key = |end: End| end.at.abs().to_array();
        let (first, second) = if key(other) < key(one) { (other, one) } else { (one, other) };
        let axis = facing::between(first.facing, second.facing);
        let side = first.side.and(second.side);
        let path = second.at - first.at;
        let along = path - axis * path.dot(axis);
        let length_squared = along.length_squared();
        let per_length = if length_squared > 0.0 { 1.0 / length_squared } else { 0.0 };
        let pressed = (first.pressure.clamp(0.0, 1.0), second.pressure.clamp(0.0, 1.0));
        // A stamp that has not moved is both its ends at once: pressed as
        // hard as the harder of them.
        let pressed = if length_squared > 0.0 {
            pressed
        } else {
            (pressed.0.max(pressed.1), pressed.0.max(pressed.1))
        };
        Self { from: first.at, to: second.at, pressed, along, per_length, axis, side, radius }
    }

    /// Whether any voxel of the brick at `coord` can be within reach.
    ///
    /// [`Sweep::reach`] takes a voxel a radius across the surface and a
    /// radius above or below it at most, so nothing further than the
    /// radius times the square root of two from the path is reached. A
    /// brick whose middle is further than that and half its own diagonal
    /// is not. Measured on 2026-11-26: a 10 mm stamp on a ball at a
    /// sixteenth of a millimetre visited 762 bricks.
    fn may_reach_brick(&self, coord: BrickCoord, voxel_size: f32) -> bool {
        let half = crate::brick::BRICK_DIM as f32 * 0.5 * voxel_size;
        let middle = (coord.origin().as_vec3() + Vec3::splat(crate::brick::BRICK_DIM as f32 * 0.5))
            * voxel_size;
        let path = self.to - self.from;
        let length_squared = path.length_squared();
        let t = if length_squared > 0.0 {
            ((middle - self.from).dot(path) / length_squared).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let nearest = self.from + path * t;
        let reach = self.radius * std::f32::consts::SQRT_2 + half * 3.0_f32.sqrt();
        nearest.distance_squared(middle) <= reach * reach
    }

    /// The box of voxels the sweep can reach.
    fn bounds(&self, volume: &Volume) -> (IVec3, IVec3) {
        let extent = Vec3::splat(self.radius);
        volume.voxel_bounds(self.from.min(self.to) - extent, self.from.max(self.to) + extent)
    }

    /// The bricks the sweep can reach, each with the box of its voxels
    /// that is inside the box from `lo` to `hi`. A brick it cannot reach is
    /// passed over: the corners of the box round a stamp are most of it.
    fn bricks(
        self,
        voxel_size: f32,
        (lo, hi): (IVec3, IVec3),
    ) -> impl Iterator<Item = (BrickCoord, IVec3, IVec3)> + use<> {
        bricks_between(BrickCoord::containing(lo).0, BrickCoord::containing(hi).0).filter_map(
            move |coord| {
                if !self.may_reach_brick(coord, voxel_size) {
                    return None;
                }
                let (from, to) = (lo.max(coord.origin()), hi.min(coord.max_voxel()));
                (!from.cmpgt(to).any()).then_some((coord, from, to))
            },
        )
    }

    /// How far `position` is from the path, across the surface, as a share
    /// of the radius: 0 on the path, 1 at the brush's rim. More than 1,
    /// and out of the brush, for a point further than a radius above or
    /// below the path, which is some other part of the model. And how hard
    /// the pen was pressed at the point of the path nearest it.
    ///
    /// Asked of every paintable voxel under a stamp, and the compiler left
    /// to itself made it a call in one build and not in the next (issue
    /// 649): a stamp of paint then took a sixth longer.
    #[inline]
    #[debug_requires(self.radius > 0.0, "a brush of some size")]
    #[debug_ensures(ret.0 >= 0.0 && (0.0..=1.0).contains(&ret.1), "a distance and a pressure")]
    fn reach(&self, position: Vec3) -> (f32, f32) {
        self.reach_down(position, 1.0)
    }

    /// The same, of a brush that goes so many `times` as far up and down.
    #[inline]
    fn reach_down(&self, position: Vec3, times: f32) -> (f32, f32) {
        let (gap, depth, pressed) = self.off(position);
        if depth.abs() > self.radius * times {
            return (2.0, pressed);
        }
        ((gap - self.axis * depth).length() / self.radius, pressed)
    }

    /// The way to a world position from the point of the path nearest it across
    /// the surface, how much of that is up, and how hard the pen was pressed
    /// there.
    #[inline]
    fn off(&self, position: Vec3) -> (Vec3, f32, f32) {
        let offset = position - self.from;
        let across = offset - self.axis * offset.dot(self.axis);
        let t = (across.dot(self.along) * self.per_length).clamp(0.0, 1.0);
        let nearest = self.from + (self.to - self.from) * t;
        let pressed = self.pressed.0 + (self.pressed.1 - self.pressed.0) * t;
        let gap = position - nearest;
        (gap, gap.dot(self.axis), pressed)
    }

    /// What is behind the side of the model the sweep is on, and each of
    /// `sides` beside its own, over `bricks`: `None` where the way each
    /// surface faces says all there is (`brush/behind.rs`).
    fn behind(
        &self,
        volume: &Volume,
        asks: &Asks,
        bricks: &[(BrickCoord, IVec3, IVec3)],
        sides: &[Side],
        twins: &mut Twins,
    ) -> Option<Behind> {
        let (lo, hi) = Self { radius: self.radius * BEYOND, ..*self }.bounds(volume);
        let from = [self.from, self.to];
        Under { volume, flip: asks.flip, bricks, from, lo, hi, within: *self }.behind(sides, twins)
    }
}

impl Within for Sweep {
    #[inline]
    fn within(&self, at: Vec3, times: f32) -> bool {
        self.reach_down(at, times).0 <= 1.0
    }

    #[inline]
    fn within_all(&self, at: Vec3, round: f32, times: f32) -> Option<bool> {
        let (gap, depth, _) = self.off(at);
        let across = (gap - self.axis * depth).length();
        // Going a way changes how far across one is by no more than that. The path
        // may climb under it, and changes how far up by what it climbs besides.
        let climbs = (self.to - self.from).dot(self.axis).abs() * self.per_length.sqrt();
        let up = round * (1.0 + climbs);
        // Rounding is far less than this.
        let (rim, top) = (self.radius, self.radius * times);
        let near = self.radius * 1e-3;
        let all = across + round < rim - near && depth.abs() + up < top - near;
        let none = across - round > rim + near || depth.abs() - up > top + near;
        (all || none).then_some(all)
    }
}

/// One stamp set down by itself, the first of a stroke, as
/// [`PaintStroke::stamp_symmetric`] lays it, from the same sweep. A stamp set
/// down by itself deposits nothing beyond that (its sweep has no length), so
/// a full touch times [`Pressed::lays`] is what it leaves, before the mask,
/// the pattern, what the surface catches and the pigment's opacity. The catch
/// preview asks it (`paint/catch.rs`, issue 240), and Smooth
/// (`paint/smooth.rs`).
#[derive(Debug)]
pub(crate) struct Pressed {
    sweep: Sweep,
    falloff: crate::brush::FalloffCurve,
    behind: Option<Behind>,
}

impl Pressed {
    /// `twin` set down on `volume`, asked as `asks` says.
    pub(super) fn new(
        volume: &Volume,
        brush: &Brush,
        twin: &Stamp,
        asks: &Asks,
        twins: &mut Twins,
    ) -> Self {
        let here = End::of(&asks.stamp);
        let sweep = Sweep::between(here, here, brush.radius);
        let bricks = dab_bricks(volume, brush, twin, asks);
        let behind = sweep.behind(volume, asks, &bricks, &[sweep.side], twins);
        Self { sweep, falloff: brush.falloff, behind }
    }

    /// How far the brush reaches a world position, 0..=1, whichever way the
    /// surface there faces: the brush's falloff across the surface times how
    /// hard it is pressed.
    #[inline]
    pub fn reach(&self, position: Vec3) -> f32 {
        let (across, pressed) = self.sweep.reach(position);
        self.falloff.weight(across) * pressed
    }

    /// What of a full touch goes on `voxel`, 0..=1, asked at `position`: the
    /// reach, and none of it on another side of the model than the stamp's.
    /// The `slope` of the field is asked for only within reach.
    #[inline]
    pub fn lays(&self, voxel: IVec3, position: Vec3, slope: impl FnOnce() -> Vec3) -> f32 {
        let reach = self.reach(position);
        if reach <= 0.0 {
            return 0.0;
        }
        let [takes] = behind::takes(self.behind.as_ref(), [&self.sweep.side], voxel, slope());
        reach * takes
    }

    /// How much `voxel` counts to a stamp that reads what is under it, for
    /// all that the way it faces does not say.
    #[inline]
    pub fn before(&self, voxel: IVec3) -> f32 {
        self.behind.as_ref().map_or(1.0, |behind| behind.before(voxel))
    }
}

/// The box of voxels one stamp set down by itself lies in.
pub(super) fn dab_box(volume: &Volume, brush: &Brush, asks: &Asks) -> (IVec3, IVec3) {
    let here = End::of(&asks.stamp);
    asks.covers(Sweep::between(here, here, brush.radius).bounds(volume))
}

/// The bricks [`Pressed::reach`] can be more than nought in, each with the box
/// of its voxels that is under the brush.
pub(super) fn dab_bricks(
    volume: &Volume,
    brush: &Brush,
    stamp: &Stamp,
    asks: &Asks,
) -> Vec<(BrickCoord, IVec3, IVec3)> {
    let here = End::of(stamp);
    let within = dab_box(volume, brush, asks);
    Sweep::between(here, here, brush.radius).bricks(volume.voxel_size(), within).collect()
}

/// One end of a sweep: where a stamp was, which way the brush faced there,
/// which way the side of the model it was on did, and how hard the pen was
/// pressed.
#[derive(Debug, Clone, Copy)]
struct End {
    at: Vec3,
    facing: Vec3,
    side: Side,
    pressure: f32,
}

impl End {
    fn of(stamp: &Stamp) -> Self {
        Self {
            at: stamp.centre,
            facing: stamp.normal,
            side: stamp.surface,
            pressure: stamp.pressure,
        }
    }

    /// The end as `twin` sees it, carried by the copy that carried the
    /// stamp there; for the stroke's own stamp, the end itself.
    fn carried_as(self, twin: &Stamp) -> Self {
        let flip = twin.twin;
        if flip == Flip::IDENTITY {
            return self;
        }
        Self {
            at: flip.point(self.at),
            facing: flip.direction(self.facing),
            side: self.side.turned(flip),
            ..self
        }
    }
}

/// A stamp of a stroke with all that laying it takes, so that it can be kept
/// until the relief under it is worked out.
#[derive(Debug, Clone, Copy)]
pub struct WaitingStamp {
    pub brush: Brush,
    pub stamp: Stamp,
    pub lay: Lay,
    pub symmetry: Symmetry,
    /// The middle of the symmetry.
    pub centre: Vec3,
}

impl WaitingStamp {
    /// The ball its touch reads the shape by, as it is kept, so that two
    /// stamps that read one closing say the same; `None` of one that reads
    /// none or lays nothing.
    fn ball(&self, voxel: f32) -> Option<f32> {
        if self.brush.radius <= 0.0 || self.lay.pigment.opacity <= 0.0 {
            return None;
        }
        match self.lay.catch {
            Catch::All => None,
            Catch::Raised(_) | Catch::Specks(_) => {
                Some(quantised(ball_for(voxel, self.brush.radius)))
            }
        }
    }

    /// The boxes of the voxels it and each of its mirrors are laid over, swept
    /// from `from`, or from itself if it is its stroke's first.
    fn boxes(&self, from: Option<End>, volume: &Volume) -> Vec<(IVec3, IVec3)> {
        let radius = self.brush.radius.max(0.0);
        let from = from.unwrap_or(End::of(&self.stamp));
        self.symmetry
            .twins(self.centre)
            .stamps(&self.stamp)
            .map(|twin| {
                let path = Sweep::between(from.carried_as(&twin), End::of(&twin), radius);
                path.bounds(volume)
            })
            .collect()
    }
}

impl PaintStroke {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start a new stroke: what the last one covered is forgotten, and this
    /// one lays a coat over it.
    pub fn begin(&mut self) {
        self.coverage.clear();
        self.last = None;
    }

    /// The stroke has ended, or waits a while: what is kept from stamp to stamp
    /// for speed is let go. A stamp laid after it is the same.
    pub fn rest(&mut self) {
        self.twins.rest();
    }

    /// How many bricks something is kept of for the next stamp.
    #[cfg(any(test, feature = "test-support"))]
    pub fn held(&self) -> usize {
        self.twins.held()
    }

    /// How many bricks this stroke has laid paint in.
    pub fn bricks(&self) -> usize {
        self.coverage.len()
    }

    /// Lay one stamp of the stroke: the brush, swept here from where the
    /// stroke's last stamp was.
    ///
    /// The brush gives the radius, the falloff and the pattern. The mask
    /// holds paint off in proportion: a voxel half protected takes half.
    /// The stamp's pressure scales what it lays.
    pub fn stamp(&mut self, volume: &mut Volume, brush: &Brush, stamp: &Stamp, lay: &Lay) {
        self.stamp_symmetric(volume, brush, stamp, lay, Symmetry::OFF, Vec3::ZERO);
    }

    /// Whether `next` can be laid now, as this stroke's next stamp: whether
    /// the relief its touch reads under it and under each of its mirrors is
    /// worked out. What is not is asked for: in the background, when the
    /// relief is worked out there
    /// ([`crate::paint::ball::set_relief_in_background`]), so that the
    /// stamp is kept and laid when it arrives; otherwise here and now, and
    /// it is ready. A touch that reads no shape is always ready.
    ///
    /// The same boxes the stamp reads, swept from where the stroke's last
    /// stamp was: a stroke whose stamps wait is laid in order, so asked
    /// again when its turn comes, this is the box it is laid over.
    pub fn ready_to_lay(&self, volume: &Volume, next: &WaitingStamp) -> bool {
        let Some(ball) = next.ball(volume.voxel_size()) else {
            return true;
        };
        // Every box asked for, so that all of them are worked out together.
        let mut ready = true;
        for box_ in next.boxes(self.last, volume) {
            let read = touch_region(box_, volume.voxel_size());
            ready &= volume.relief_ready(ball, read.lo, read.hi);
        }
        ready
    }

    /// Lay `next` as this stroke's next stamp, with its mirrors.
    pub fn lay(&mut self, volume: &mut Volume, next: &WaitingStamp) {
        let WaitingStamp { brush, stamp, lay, symmetry, centre } = next;
        self.stamp_symmetric(volume, brush, stamp, lay, *symmetry, *centre);
    }

    /// Lay every one of `waiting`, in order, here and now, for one that
    /// cannot wait for the relief to come back from the background. What
    /// they read of the shape is worked out together, and so is what the
    /// films under them read, which are then put together as they will stay.
    /// Nothing away from them is: that goes on where it is.
    pub fn lay_waiting(&mut self, volume: &mut Volume, waiting: &[WaitingStamp]) {
        let voxel = volume.voxel_size();
        let mut under = Vec::new();
        let mut rest = waiting;
        while !rest.is_empty() {
            // The pen's pressure changes the ball along a stroke, and may go to
            // and fro between two. So as many stamps at a time as read no more
            // balls than a body keeps, one spared for the pooling's, and each
            // ball worked out once under all of them that read it.
            let mut balls: Vec<(f32, Vec<Region>)> = Vec::new();
            let mut from = self.last;
            let mut many = 0;
            for next in rest {
                let boxes = next.boxes(from, volume);
                if let Some(ball) = next.ball(voxel) {
                    let held = balls.iter().position(|(held, _)| *held == ball);
                    if held.is_none() && balls.len() == MOST_BALLS - 1 {
                        break;
                    }
                    let held = held.unwrap_or_else(|| {
                        balls.push((ball, Vec::new()));
                        balls.len() - 1
                    });
                    balls[held].1.extend(boxes.iter().map(|box_| touch_region(*box_, voxel)));
                }
                under.extend(boxes.into_iter().map(|box_| Region::round(box_, voxel)));
                from = Some(End::of(&next.stamp));
                many += 1;
            }
            for (ball, over) in &balls {
                volume.finish_relief_over(*ball, over);
            }
            let (now, later) = rest.split_at(many);
            for next in now {
                self.lay(volume, next);
            }
            rest = later;
        }
        // After them: what they laid on a film's own layer pools as well.
        volume.finish_films_over(&under);
    }

    /// One stamp and its mirrors.
    ///
    /// A mirrored twin asks what the stamp asks, at the point its voxel is
    /// the mirror image of, so that the paint on one side of the plane is the
    /// reflection of the paint on the other, speckle and all, and to the bit
    /// where the model is (`paint/mirror.rs`).
    #[debug_requires(
        volume.is_recording(),
        "a stroke of paint is laid inside an undo stroke: that is where what was there is kept"
    )]
    pub fn stamp_symmetric(
        &mut self,
        volume: &mut Volume,
        brush: &Brush,
        stamp: &Stamp,
        lay: &Lay,
        symmetry: Symmetry,
        centre: Vec3,
    ) {
        let stamp = &on_its_side(volume, stamp, brush.radius);
        let here = End::of(stamp);
        // The first stamp of a stroke is swept from itself.
        let from = self.last.unwrap_or(here);
        self.twins.start();
        for twin in symmetry.twins(centre).stamps(stamp) {
            self.stamp_twin(volume, brush, &twin, Origin { stamp, from }, lay);
        }
        self.last = Some(here);
    }

    /// `twin` is where the paint goes: the stroke's own stamp, or a copy of
    /// it, which is swept from the image of where the stamp is.
    ///
    /// Of a twin whose copy takes voxels to voxels, everything is asked as
    /// the stamp it is the image of asks it, at the voxel's own image
    /// (`paint/mirror.rs`).
    #[debug_requires(brush.radius.is_finite(), "a brush has a size")]
    #[debug_ensures(
        self.coverage.len() >= old(self.coverage.len()),
        "what a stroke has covered, it has covered"
    )]
    fn stamp_twin(
        &mut self,
        volume: &mut Volume,
        brush: &Brush,
        twin: &Stamp,
        origin: Origin<'_>,
        lay: &Lay,
    ) {
        let radius = brush.radius;
        if radius <= 0.0 || lay.pigment.opacity <= 0.0 {
            return;
        }
        let voxel_size = volume.voxel_size();
        // Where the paint goes, before what is asked.
        let from = origin.from.carried_as(twin);
        let place = Sweep::between(from, End::of(twin), radius);
        let asks = Asks::of(origin.stamp, twin, voxel_size);
        let stamp = &asks.stamp;
        let from = if asks.flip.is_some() { origin.from } else { from };
        // From the stamp that is asked to the stroke's own: nowhere, where it
        // is that one that is asked.
        let to_own = stamp.twin.inverse();
        // The path here from the last stamp, and the brush set down here
        // as well, square to the surface where it is: on a curved surface
        // the path's own axis is a compromise between its two ends, and
        // each end is owed its own. (It is also what makes a path the same
        // paint walked either way: each stamp is set down once, whichever
        // end the stroke came from.)
        let here = End::of(stamp);
        let sweep = Sweep::between(from, here, radius);
        // A stamp that has not moved or turned is swept from itself, and
        // the sweep is the brush set down already.
        let moved = from.at != here.at || from.facing != here.facing || from.side != here.side;
        let dab = moved.then(|| Sweep::between(here, here, radius));
        // What this stamp deposits on a voxel the sweep reaches fully, in
        // coats: the distance moved across the surface over what one
        // straight pass deposits on its middle line. See the module
        // documentation.
        let moved_across =
            if sweep.per_length > 0.0 { sweep.per_length.recip().sqrt() } else { 0.0 };
        let per_reach = moved_across / (2.0 * radius * falloff_mean(brush.falloff)) * COAT as f32;
        let Self { coverage, twins, .. } = self;
        // The box the stamp asked of lies in, and the one the paint goes in.
        let asked = sweep.bounds(volume);
        let (lo, hi) = asks.covers(asked);

        // What the surface is like under the stamp, for a brush that asks:
        // the rolling ball (`paint/ball.rs`), as large as the brush's share
        // for a drybrush or a sponge. The surface point a voxel answers for
        // is up to a band away, and a ball small enough to read the field
        // itself reaches two further.
        let ball = match lay.catch {
            Catch::All => None,
            Catch::Raised(_) | Catch::Specks(_) => Some(ball_for(volume.voxel_size(), radius)),
        };
        let places: Vec<(BrickCoord, IVec3, IVec3)> = place.bricks(voxel_size, (lo, hi)).collect();
        let sides = [sweep.side, dab.as_ref().map_or(sweep.side, |dab| dab.side)];
        let behind = sweep.behind(volume, &asks, &places, &sides, twins);
        let behind = behind.as_ref();
        // Of a twin, the bricks round which the model is the image of the
        // model it is carried from: there it reads the ball the stamp read.
        let images = match (ball, asks.flip) {
            (Some(ball), Some(flip)) => {
                // Of the surface a voxel is paint for, no further off than the band.
                let within = field_read_within(voxel_size, ball) / voxel_size + NARROW_BAND;
                let places: Vec<_> = places.iter().map(|(_, lo, hi)| (*lo, *hi)).collect();
                twins.alike.round(volume, flip, &places, within)
            }
            _ => vec![false; places.len()],
        };
        let relief = ball.map(|ball| {
            // Worked out under the stamp and no further: see `paint/ball.rs`.
            let mut read = Vec::with_capacity(2);
            if images.iter().any(|image| !image) {
                read.push(touch_region((lo, hi), voxel_size));
            }
            if images.iter().any(|image| *image) {
                // The very box the stamp itself read.
                read.push(touch_region(asked, voxel_size));
            }
            (ball, volume.relief_over(ball, &read))
        });
        let pattern = brush.pattern.prepare(voxel_size, stamp);
        let frame = Frame::of(origin.stamp, lay.origin);
        let falloff = brush.falloff;
        // Which way the brush is travelling over this stamp, for the lee
        // side of a drybrush. A stroke that has not moved has none.
        let travel = stamp.tangent.normalize_or_zero();
        let lay = *lay;
        let ready = Ready::of(lay.pigment, volume.layers().active_holds());

        // Each brick of the stamp with its own coverage, taken out for the
        // stamp and put back after it, the bricks written across every
        // core (`Volume::edit_paint_bricks`). A brick's coverage is
        // only made when the stamp has something to lay in it.
        let mut visits: Vec<Visit<(Option<Cover>, bool)>> = places
            .into_iter()
            .zip(images)
            .map(|((coord, lo, hi), image)| {
                let state = (coverage.remove(&coord), image);
                Visit { coord, lo, hi, state }
            })
            .collect();
        volume.edit_paint_by_slope(
            &mut visits,
            |(cover, image), voxel, index, position, held, before, protection, slope| {
                let free = free(protection);
                let position = asks.position(voxel, position, voxel_size);
                let (across, pressed) = sweep.reach(position);
                let mut swept = falloff.weight(across) * pressed * free;
                let mut dabbed = dab.as_ref().map_or(0.0, |dab| {
                    let (across, pressed) = dab.reach(position);
                    falloff.weight(across) * pressed * free
                });
                // Outside the brush, or wholly protected. Only for speed:
                // nothing would be laid here further down either.
                if swept.max(dabbed) <= 0.0 {
                    return held;
                }
                // Nothing on another side of the model than the brush's, the
                // path and the stamp at its end each asked by its own way.
                let (value, slope) = (slope.value(), asks.slope(slope.read()));
                if let Some(dab) = &dab {
                    let sides = [&sweep.side, &dab.side];
                    let [path, end] = behind::takes(behind, sides, voxel, slope);
                    (swept, dabbed) = (swept * path, dabbed * end);
                } else {
                    let [path] = behind::takes(behind, [&sweep.side], voxel, slope);
                    swept *= path;
                }
                let reach = swept.max(dabbed);
                if reach <= 0.0 {
                    return held;
                }
                // What thins the paint apart from the brush: the pattern, and
                // what of the surface the touch catches.
                let mut thinned = pattern.weight(position);
                if let Some((ball, relief)) = &relief {
                    // One step down the gradient to the surface this voxel
                    // is paint for.
                    let surface::Foot { at, normal } = asks.foot(voxel, value, slope);
                    // The pattern on the stroke's own side.
                    let in_source = to_own.point(at * voxel_size);
                    let rolled = relief.rolled(asks.rolled_at(at, *image) * voxel_size, *ball);
                    thinned *= match lay.catch {
                        Catch::All => 1.0,
                        Catch::Raised(dry) => {
                            let facing = 0.5 - 0.5 * normal.dot(travel);
                            let bristle = frame.bristle(in_source, dry, lay.seed);
                            dry.amount(raised(rolled), facing, bristle, lay.load)
                        }
                        Catch::Specks(sponge) => sponge.amount(
                            raised(rolled),
                            shut(rolled),
                            asks.in_room(normal).dot(sponge.light),
                            Frame::speck(in_source, sponge.grain_mm, sponge.foam, lay.seed),
                        ),
                    };
                }
                let thinned = thinned.clamp(0.0, 1.0);
                let most = ((reach * thinned).clamp(0.0, 1.0) * 255.0).round() as u8;
                // Whole numbers, so that the sum is the same in any order.
                // Only the sweep deposits, not the dab at its end, which is
                // at the other end when the stroke is walked the other way.
                let deposit = (swept * thinned * per_reach).round() as u32;
                if most == 0 && deposit == 0 {
                    return held;
                }
                let cover = cover.get_or_insert_with(Cover::nothing);
                let was = cover.at(index);
                cover.most[index] = cover.most[index].max(most);
                cover.deposited[index] =
                    (u32::from(cover.deposited[index]) + deposit).min(COAT) as u16;
                let wanted = cover.at(index);
                // Only ever more: a voxel a stamp has covered is not
                // uncovered by a later one that gives it less.
                if wanted <= was {
                    return held;
                }
                ready.over(before, f32::from(wanted) / 255.0)
            },
        );
        for visit in visits {
            if let Some(cover) = visit.state.0 {
                coverage.insert(visit.coord, cover);
            }
        }
    }
}

/// What a twin is a copy of: the stroke's own stamp and where it is swept
/// from, the last stamp's place and facing. Which copy the twin is, it says
/// itself ([`Stamp::twin`]).
#[derive(Debug, Clone, Copy)]
struct Origin<'a> {
    stamp: &'a Stamp,
    from: End,
}

/// One coat deposited, in [`Cover::deposited`]'s units. Whole numbers, so
/// that what is deposited adds up the same in any order: a stroke walked
/// backwards lays the paint it lays forwards, to the bit.
const COAT: u32 = 1 << 15;

/// What a stroke has given the voxels of one brick. See the module
/// documentation.
#[derive(Debug, Clone)]
struct Cover {
    /// The most any one stamp gave, 0..=255.
    most: Box<[u8; BRICK_VOXELS]>,
    /// What the stroke has deposited, [`COAT`] being one coat, held there.
    deposited: Box<[u16; BRICK_VOXELS]>,
}

impl Cover {
    fn nothing() -> Self {
        Self {
            most: vec![0_u8; BRICK_VOXELS].into_boxed_slice().try_into().expect("BRICK_VOXELS"),
            deposited: vec![0_u16; BRICK_VOXELS]
                .into_boxed_slice()
                .try_into()
                .expect("BRICK_VOXELS"),
        }
    }

    /// The coverage at `index`, 0..=255: the larger of the most and what
    /// was deposited, held to a coat.
    fn at(&self, index: usize) -> u8 {
        let deposited = (u32::from(self.deposited[index]) * 255 + COAT / 2) / COAT;
        self.most[index].max(deposited.min(255) as u8)
    }
}

/// The mean of a falloff over the brush's radius: what a straight pass
/// deposits on its middle line is this times the brush's width.
fn falloff_mean(falloff: crate::brush::FalloffCurve) -> f32 {
    const SAMPLES: usize = 64;
    let sum: f32 = (0..SAMPLES).map(|at| falloff.weight((at as f32 + 0.5) / SAMPLES as f32)).sum();
    (sum / SAMPLES as f32).max(1e-3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brush::{BrushDirection, BrushKind, FalloffCurve};
    use crate::mask::PROTECTED;
    use crate::paint::field::{BARE, PaintField};
    use crate::testing::float_in;

    const VOXEL: f32 = 0.5;
    const HALF: f32 = 12.0;
    const RED: [u8; 3] = [200, 30, 20];
    const GREEN: [u8; 3] = [30, 160, 40];

    /// The middle of the cube's top face, and the middle of the edge where
    /// the +x and +y faces meet.
    const ON_FLAT: Vec3 = Vec3::new(0.0, 0.0, HALF);
    const ON_EDGE: Vec3 = Vec3::new(HALF, HALF, 0.0);

    fn cube_distance(position: Vec3) -> f32 {
        let outside = position.abs() - Vec3::splat(HALF);
        outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0)
    }

    /// A cube of side 24 mm about the origin: six flats, twelve sharp edges.
    fn cube() -> Volume {
        let mut volume = Volume::new(VOXEL);
        let reach = Vec3::splat(HALF + NARROW_BAND * VOXEL * 2.0);
        volume.edit_box(-reach, reach, move |position, _| {
            (cube_distance(position) / VOXEL).clamp(crate::brick::INSIDE, crate::brick::OUTSIDE)
        });
        volume
    }

    fn brush(radius: f32) -> Brush {
        Brush { kind: BrushKind::Paint, radius, ..Brush::default() }
    }

    /// A pass of the paint brush fades to nothing at its radius, with no
    /// ring: asked after by the maintainer on 2026-11-27, of the paint and
    /// mask brushes. Run then: at radius 8, half a millimetre a voxel, it
    /// was [255, 255, 251, 237, 218, 196, 174, 151, 128, 104, 81, 59, 40,
    /// 24, 11, 3, 0, 0] from the middle out. The mask's ring was the
    /// mask's own (`mask_stroke.rs`).
    #[test]
    fn a_pass_fades_to_nothing_at_its_radius() {
        for radius in [4.0_f32, 8.0] {
            let brush = brush(radius);
            let red = pigment(RED, 1.0);
            let mut volume = cube();
            let mut stroke = PaintStroke::new();
            volume.begin_stroke();
            stroke.begin();
            let mut x = -8.0;
            while x <= 8.0 {
                stroke.stamp(
                    &mut volume,
                    &brush,
                    &on(ON_FLAT + Vec3::X * x, Vec3::Z),
                    &Lay::loaded(red),
                );
                x += 0.25;
            }
            let row: Vec<u8> = (0..=(radius / VOXEL) as i32 + 1)
                .map(|y| volume.paint().at(IVec3::new(0, y, (HALF / VOXEL) as i32))[3])
                .collect();
            let last = (radius / VOXEL) as usize;
            assert_eq!(row[0], 255, "{row:?}");
            assert!(row.windows(2).all(|pair| pair[0] >= pair[1]), "{row:?}");
            // No step anywhere across it bigger than the falloff's own
            // steepest, a voxel's worth of it, and a little for the sum.
            let steepest = 1.5 * VOXEL / radius * 255.0 * 1.2;
            assert!(row.windows(2).all(|pair| f32::from(pair[0] - pair[1]) <= steepest), "{row:?}");
            assert!(row[last - 1] <= 12 && row[last] == 0, "{row:?}");
        }
    }

    fn pigment(colour: [u8; 3], opacity: f32) -> Pigment {
        Pigment { colour, opacity, ..Pigment::PLAIN }
    }

    fn on(centre: Vec3, normal: Vec3) -> Stamp {
        Stamp::new(centre, normal, BrushDirection::Add)
    }

    /// One stamp, as a stroke of its own.
    fn dab(volume: &mut Volume, brush: &Brush, stamp: &Stamp, lay: &Lay) {
        dab_mirrored(volume, brush, stamp, lay, Symmetry::OFF);
    }

    fn dab_mirrored(
        volume: &mut Volume,
        brush: &Brush,
        stamp: &Stamp,
        lay: &Lay,
        symmetry: Symmetry,
    ) {
        volume.begin_stroke();
        PaintStroke::new().stamp_symmetric(volume, brush, stamp, lay, symmetry, Vec3::ZERO);
        let _ = volume.end_stroke();
    }

    fn lay(pigment: Pigment, catch: Catch) -> Lay {
        Lay { catch, seed: 7, ..Lay::loaded(pigment) }
    }

    /// Every paintable voxel within `radius` of `centre`, with where it is
    /// and its paint.
    fn near(volume: &Volume, centre: Vec3, radius: f32) -> Vec<(IVec3, Vec3, Rgba)> {
        let (lo, hi) =
            volume.voxel_bounds(centre - Vec3::splat(radius), centre + Vec3::splat(radius));
        let mut out = Vec::new();
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let voxel = IVec3::new(x, y, z);
                    let position = voxel.as_vec3() * VOXEL;
                    if (position - centre).length() < radius
                        && PaintField::paintable(volume.sample_voxel(voxel))
                    {
                        out.push((voxel, position, volume.paint().at(voxel)));
                    }
                }
            }
        }
        out
    }

    fn mixed(under: [u8; 3], over: [u8; 3], amount: f32) -> [u8; 3] {
        let (under, over) = (linear(under), linear(over));
        srgb(std::array::from_fn(|c| under[c] * (1.0 - amount) + over[c] * amount))
    }

    /// Nothing laid is what was there, to the bit, and a colour comes back
    /// from linear light as the byte it went in as: a stroke that passes
    /// over paint without laying anything on it must not walk its colour.
    #[test]
    fn nothing_laid_is_what_was_there() {
        for byte in 0..=u8::MAX {
            assert_eq!(srgb(linear([byte; 3])), [byte; 3], "byte {byte} does not survive");
            let before = [byte, 255 - byte, byte / 2, 200];
            for mode in [Mode::Paint, Mode::Erase] {
                let brush = Pigment { colour: RED, opacity: 1.0, mode, ..Pigment::PLAIN };
                assert_eq!(laid(before, brush, Holds::Colour, 0.0), before);
                assert_eq!(
                    laid(before, Pigment { opacity: 0.0, ..brush }, Holds::Colour, 1.0),
                    before
                );
                assert_eq!(
                    laid(BARE, brush, Holds::Colour, 0.0),
                    BARE,
                    "nothing over nothing, {mode:?}"
                );
            }
            // Half of it taken off again: the colour is kept as it was.
            let erased = laid(
                before,
                Pigment { colour: RED, opacity: 1.0, mode: Mode::Erase, ..Pigment::PLAIN },
                Holds::Colour,
                0.5,
            );
            assert_eq!(erased, [byte, 255 - byte, byte / 2, 100]);
        }
    }

    /// The tables are the curves: every byte decodes as [`linear`] decodes
    /// it, and every value encodes as [`srgb`] encodes it, at each level's
    /// own threshold, a step either side of it, and at a few hundred
    /// thousand values between.
    #[test]
    fn the_tables_are_the_curves_they_stand_in_for() {
        for byte in 0..=u8::MAX {
            assert_eq!(light(byte).to_bits(), linear([byte; 3])[0].to_bits(), "byte {byte}");
        }
        let same = |c: f32| assert_eq!(encode([c; 3]), srgb([c; 3]), "the value {c:e}");
        let table = Encode::new();
        for level in 1..=255 {
            let least = table.least[level];
            assert!(least > table.least[level - 1], "level {level} begins at {least}");
            for bits in least.to_bits() - 2..=least.to_bits() + 2 {
                same(f32::from_bits(bits));
            }
            assert_eq!(usize::from(srgb([least; 3])[0]), level);
            assert_eq!(usize::from(srgb([f32::from_bits(least.to_bits() - 1); 3])[0]), level - 1);
        }
        for step in 0..=400_000 {
            same(step as f32 / 400_000.0);
            // Thick where the curve is steep.
            same(step as f32 / 400_000.0 * 0.01);
        }
        for odd in [-1.0, 0.0, 1.0, 2.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            same(odd);
        }
    }

    /// Paint covers by its amount, in linear light.
    #[test]
    fn paint_covers_by_its_amount_in_linear_light() {
        let red = pigment(RED, 1.0);
        let green = [GREEN[0], GREEN[1], GREEN[2], 255];
        // All of it, over anything, is the colour.
        for before in [BARE, green, [9, 9, 9, 40]] {
            assert_eq!(
                laid(before, red, Holds::Colour, 1.0),
                [200, 30, 20, 255],
                "over {before:?}"
            );
        }
        // Half of it over bare clay is the colour at half coverage.
        assert_eq!(laid(BARE, red, Holds::Colour, 0.5), [200, 30, 20, 128]);
        // Half of it over a full coat of green is half way between the two
        // as light, which is not half way between their bytes.
        let [r, g, b] = mixed(GREEN, RED, 0.5);
        assert_eq!(laid(green, red, Holds::Colour, 0.5), [r, g, b, 255]);
        let averaged = [115, 95, 30];
        assert!(
            (0..3).any(|c| (i32::from([r, g, b][c]) - averaged[c]).abs() > 20),
            "the fixture cannot tell linear light from bytes: {:?}",
            [r, g, b]
        );
        // Over half a coat, what shows of the green is what the red left
        // uncovered of it: the coverage adds up as two films do.
        let over_half = laid([GREEN[0], GREEN[1], GREEN[2], 128], red, Holds::Colour, 0.5);
        assert_eq!(over_half[3], 192, "half over half is three quarters");
        let share = 0.5 / (0.5 + (128.0 / 255.0) * 0.5);
        let [r, g, b] = mixed(GREEN, RED, share);
        assert_eq!(over_half[..3], [r, g, b]);
        // The opacity is a scale on the amount and nothing else, and the
        // two together are kept to what a coat can be: no more than all of
        // it, and no less than none.
        for before in [BARE, green] {
            assert_eq!(
                laid(before, pigment(RED, 0.5), Holds::Colour, 1.0),
                laid(before, red, Holds::Colour, 0.5)
            );
            assert_eq!(laid(before, pigment(RED, 3.0), Holds::Colour, 1.0), [200, 30, 20, 255]);
            assert_eq!(laid(before, red, Holds::Colour, -0.5), before);
        }
    }

    /// An eraser takes paint off and leaves its colour. A glaze is not a
    /// way of laying paint any more but a layer's blend, put together over
    /// the layers under it: `paint/layers.rs`, `Film`.
    #[test]
    fn an_eraser_takes_off() {
        let eraser = Pigment { colour: RED, opacity: 1.0, mode: Mode::Erase, ..Pigment::PLAIN };
        assert_eq!(laid([GREEN[0], GREEN[1], GREEN[2], 255], eraser, Holds::Colour, 1.0), BARE);
        assert_eq!(laid(BARE, eraser, Holds::Colour, 1.0), BARE);
        assert_eq!(laid([30, 160, 40, 200], eraser, Holds::Colour, 0.25), [30, 160, 40, 150]);
    }

    /// A finish is a category and not a colour (issue 434). Gloss laid at a
    /// share `a` over a whole coat of chrome (a file can hold one) mixes
    /// their codes, 3 and 5, to `5 - 2a`: a metallic's 4 from a quarter to
    /// three quarters, which neither of them is. What is kept of the chrome
    /// is `1 - a`, so the gloss takes the voxel from a half. Over half a
    /// coat, 128, at 0.4 the chrome kept is 0.30 to the gloss's 0.4, and
    /// the codes would have mixed to 3.86, a metallic again. A soft stamp
    /// leaves chrome or gloss under all of its falloff.
    #[test]
    fn a_soft_edge_between_two_finishes_is_one_or_the_other() {
        let chrome = Finish::Chrome.coat(255);
        let gloss =
            Pigment { finish: Finish::Gloss, opacity: 1.0, mode: Mode::Paint, ..Pigment::PLAIN };
        assert_eq!(Finish::held(laid(chrome, gloss, Holds::Finish, 0.4)), Some(Finish::Chrome));
        assert_eq!(laid(chrome, gloss, Holds::Finish, 0.5), Finish::Gloss.coat(255));
        // Which it is and its coverage, to a 255th: it is kept finer.
        let is = |held: Rgba| (Finish::held(held), held[3]);
        let turned = laid(Finish::Chrome.coat(128), gloss, Holds::Finish, 0.4);
        assert_eq!(is(turned), (Some(Finish::Gloss), 179));
        assert_eq!(laid(BARE, gloss, Holds::Finish, 0.4), Finish::Gloss.coat(102));
        let eraser = Pigment { mode: Mode::Erase, ..gloss };
        assert_eq!(is(laid(chrome, eraser, Holds::Finish, 0.5)), (Some(Finish::Chrome), 128));

        let mut volume = cube();
        volume.add_layer("Varnish", crate::paint::layers::Blend::Varnish).expect("room");
        volume.edit_paint(IVec3::splat(-40), IVec3::splat(40), |_, _, _, _| chrome);
        dab(&mut volume, &brush(4.0), &on(ON_FLAT, Vec3::Z), &Lay::loaded(gloss));
        let held: Vec<Option<Finish>> =
            near(&volume, ON_FLAT, 6.0).iter().map(|(_, _, rgba)| Finish::held(*rgba)).collect();
        let count = |finish: Finish| held.iter().filter(|held| **held == Some(finish)).count();
        assert_eq!(count(Finish::Metallic), 0, "a soft edge read as a third finish");
        assert!(count(Finish::Gloss) > 20 && count(Finish::Chrome) > 20, "{held:?}");
        assert_eq!(count(Finish::Gloss) + count(Finish::Chrome), held.len());
    }

    /// A stroke lays one coat: each voxel takes the most any stamp gave it,
    /// over what it held before the stroke, however many stamps cross it.
    /// A click lays the brush's falloff, and a stamp twice over in the same
    /// place lays it once. A pass lays a coat down its middle and never
    /// more; the brush is measured across the surface. Going back over a
    /// pass in the same stroke is no thinner and no more than a coat, and a
    /// second stroke lays a second coat.
    #[test]
    fn a_stroke_lays_one_coat_however_many_stamps_cross_a_voxel() {
        let brush = brush(4.0);
        let half_red = pigment(RED, 0.5);
        let stamps: Vec<Stamp> =
            (0..=12).map(|step| on(ON_FLAT + Vec3::X * (step as f32 * 0.5), Vec3::Z)).collect();

        for under in [BARE, [GREEN[0], GREEN[1], GREEN[2], 255]] {
            let coat = laid(under, half_red, Holds::Colour, 1.0);

            // A click: the falloff, to the bit, measured across the face.
            let mut volume = cube();
            volume.edit_paint(IVec3::splat(-40), IVec3::splat(40), |_, _, _, _| under);
            let mut stroke = PaintStroke::new();
            volume.begin_stroke();
            stroke.begin();
            stroke.stamp(&mut volume, &brush, &stamps[0], &Lay::loaded(half_red));
            stroke.stamp(&mut volume, &brush, &stamps[0], &Lay::loaded(half_red));
            for (voxel, position, paint) in near(&volume, ON_FLAT, 5.0) {
                let across = Vec3::new(position.x - ON_FLAT.x, position.y, 0.0).length();
                let coverage = (brush.falloff.weight(across / 4.0) * 255.0).round() as u8;
                assert_eq!(
                    paint,
                    laid(under, half_red, Holds::Colour, f32::from(coverage) / 255.0),
                    "{voxel}"
                );
            }
            drop(volume.end_stroke());

            let mut volume = cube();
            volume.edit_paint(IVec3::splat(-40), IVec3::splat(40), |_, _, _, _| under);
            let mut stroke = PaintStroke::new();
            volume.begin_stroke();
            stroke.begin();
            for stamp in &stamps {
                // Each stamp twice over, which is a stamp too many.
                stroke.stamp(&mut volume, &brush, stamp, &Lay::loaded(half_red));
                stroke.stamp(&mut volume, &brush, stamp, &Lay::loaded(half_red));
            }
            let after = near(&volume, ON_FLAT + Vec3::X * 3.0, 9.0);
            let (mut soft, mut full) = (0, 0);
            for (voxel, position, paint) in &after {
                // A coat down the middle of the pass, and nothing past the
                // brush's rim.
                let along = position.x.clamp(0.0, 6.0);
                let across = Vec3::new(position.x - along, position.y, 0.0).length();
                if across < 0.5 && (1.0..5.0).contains(&position.x) {
                    assert_eq!(*paint, coat, "{voxel} on the middle line");
                }
                if across > 4.0 {
                    assert_eq!(*paint, under, "{voxel} past the rim");
                }
                assert!(paint[3] <= coat[3], "{voxel}: more than a coat");
                let laid_here = *paint != under;
                soft += usize::from(laid_here && *paint != coat);
                full += usize::from(*paint == coat);
            }
            // Controls: the brush has a soft edge, and a middle that is not.
            assert!(soft > 500 && full > 5, "{soft} voxels part covered and {full} wholly");
            // And through the band a voxel holds what the one on the
            // surface holds, to the bit: the brush is measured across the
            // surface, and a voxel under it is no further from it.
            for (voxel, _, paint) in &after {
                let on_the_face = IVec3::new(voxel.x, voxel.y, (HALF / VOXEL) as i32);
                assert_eq!(*paint, volume.paint().at(on_the_face), "{voxel} and the face over it");
            }
            assert!(stroke.bricks() > 0);

            // The same stamps again, still in the stroke: thicker on the
            // soft edge, and the middle still a coat.
            for stamp in stamps.iter().rev() {
                stroke.stamp(&mut volume, &brush, stamp, &Lay::loaded(half_red));
            }
            let again = near(&volume, ON_FLAT + Vec3::X * 3.0, 9.0);
            let mut thicker = 0;
            for ((voxel, _, was), (_, _, now)) in after.iter().zip(&again) {
                assert!(now[3] >= was[3] && now[3] <= coat[3], "{voxel}: {was:?} then {now:?}");
                if *was == coat {
                    assert_eq!(*now, coat, "{voxel}");
                }
                thicker += usize::from(now != was);
            }
            assert!(thicker > 100, "going back added to {thicker} voxels");
            let edit = volume.end_stroke().expect("a stroke that painted");

            // A second stroke over the first lays a second coat.
            volume.begin_stroke();
            stroke.begin();
            stroke.stamp(&mut volume, &brush, &stamps[0], &Lay::loaded(half_red));
            let twice = volume.paint().at((ON_FLAT / VOXEL).as_ivec3());
            assert_eq!(
                twice,
                laid(laid(under, half_red, Holds::Colour, 1.0), half_red, Holds::Colour, 1.0)
            );
            assert_ne!(twice, laid(under, half_red, Holds::Colour, 1.0));
            let second = volume.end_stroke().expect("a second stroke");

            // And each is one undo, back to what was there.
            volume.apply_edit(second);
            assert_eq!(near(&volume, ON_FLAT + Vec3::X * 3.0, 9.0), again);
            volume.apply_edit(edit);
            for (voxel, _, paint) in near(&volume, ON_FLAT + Vec3::X * 3.0, 9.0) {
                assert_eq!(paint, under, "{voxel} after the undo");
            }
        }
    }

    /// A pass and a return beside it in one stroke, three quarters of a
    /// radius apart: the line between them is a coat, as their middles
    /// are, and not the paler seam the most of two soft edges left (seen
    /// by the maintainer, 2026-11-25). The same for the inside of a turn.
    #[test]
    fn a_return_pass_beside_the_first_leaves_no_paler_seam() {
        let brush = brush(4.0);
        let half_red = pigment(RED, 0.5);
        let coat = laid(BARE, half_red, Holds::Colour, 1.0);
        let gap = 3.0;
        let out = (0..=24).map(|step| on(ON_FLAT + Vec3::X * (step as f32 * 0.5), Vec3::Z));
        let back = (0..=24)
            .rev()
            .map(|step| on(ON_FLAT + Vec3::new(step as f32 * 0.5, gap, 0.0), Vec3::Z));
        let mut volume = cube();
        let mut stroke = PaintStroke::new();
        volume.begin_stroke();
        stroke.begin();
        for stamp in out.chain(back) {
            stroke.stamp(&mut volume, &brush, &stamp, &Lay::loaded(half_red));
        }
        let face = (HALF / VOXEL) as i32;
        let at = |x: f32, y: f32| {
            volume.paint().at(IVec3::new((x / VOXEL) as i32, (y / VOXEL) as i32, face))
        };
        for x in [4.0, 6.0, 8.0] {
            assert_eq!(at(x, 0.0), coat, "the first pass's middle at {x}");
            assert_eq!(at(x, gap), coat, "the return's middle at {x}");
            assert_eq!(at(x, gap / 2.0), coat, "the seam between them at {x}");
        }
        drop(volume.end_stroke());
    }

    /// The mask holds paint off in proportion, the pen's pressure scales
    /// what a stamp lays, a pattern thins it, and a brush of no size or a
    /// pigment of no opacity lays nothing.
    #[test]
    fn the_mask_the_pressure_and_the_pattern_each_scale_what_is_laid() {
        let brush = brush(5.0);
        let red = pigment(RED, 1.0);
        let stamp = on(ON_FLAT, Vec3::Z);
        let stamped = |brush: &Brush, stamp: &Stamp, prepare: &dyn Fn(&mut Volume)| {
            let mut volume = cube();
            prepare(&mut volume);
            dab(&mut volume, brush, stamp, &Lay::loaded(red));
            volume
        };
        // Across the face, as the brush is measured.
        let weight =
            |position: Vec3| brush.falloff.weight((position - ON_FLAT).truncate().length() / 5.0);
        let alpha = |amount: f32| (((amount * 255.0).round() / 255.0) * 255.0).round() as u8;

        // A ramp of protection across the left half of the stamp, and the
        // right half protected wholly.
        let protection =
            |position: Vec3| ((position.x + 5.0) / 5.0 * 255.0).clamp(0.0, 255.0) as u8;
        let masked = stamped(&brush, &stamp, &|volume| {
            volume.edit_mask(IVec3::splat(-40), IVec3::splat(40), |_, position, _| {
                protection(position)
            });
        });
        let (mut held_off, mut part) = (0, 0);
        for (voxel, position, paint) in near(&masked, ON_FLAT, 6.0) {
            let free = free(protection(position));
            assert_eq!(paint[3], alpha(weight(position) * free), "{voxel}");
            held_off += usize::from(weight(position) > 0.5 && paint == BARE);
            part += usize::from(free > 0.3 && free < 0.7 && paint[3] > 20);
        }
        assert!(held_off > 5 && part > 100, "{held_off} held off wholly and {part} in part");

        // Half the pressure, half the paint.
        let light = stamped(&brush, &stamp.with_pressure(0.5), &|_| {});
        let mut judged = 0;
        for (voxel, position, paint) in near(&light, ON_FLAT, 6.0) {
            assert_eq!(paint[3], alpha(weight(position) * 0.5), "{voxel}");
            judged += usize::from(paint[3] > 100);
        }
        assert!(judged > 50, "only {judged} voxels near the middle of a light stamp");

        // A pattern takes some of it off, somewhere under the brush.
        let pattern = crate::pattern::Pattern {
            kind: crate::pattern::PatternKind::Scales,
            scale_mm: 3.0,
            depth: 1.0,
        };
        let plain = stamped(&brush, &stamp, &|_| {});
        let scaled = stamped(&Brush { pattern, ..brush }, &stamp.with_tangent(Vec3::X), &|_| {});
        let (mut less, mut same) = (0, 0);
        for ((voxel, _, with), (_, _, without)) in
            near(&scaled, ON_FLAT, 6.0).into_iter().zip(near(&plain, ON_FLAT, 6.0))
        {
            assert!(with[3] <= without[3], "{voxel}: a pattern added paint");
            less += usize::from(with[3] + 40 < without[3]);
            same += usize::from(with[3] == without[3] && with[3] > 100);
        }
        assert!(less > 100 && same > 5, "{less} voxels thinned and {same} left alone");

        // Nothing to lay it with, nothing to lay, or nowhere it may go: no
        // paint, and nothing kept of the stamp either.
        assert!(stamped(&Brush { radius: 0.0, ..brush }, &stamp, &|_| {}).paint().is_empty());
        let mut volume = cube();
        let mut stroke = PaintStroke::new();
        volume.begin_stroke();
        stroke.stamp(&mut volume, &brush, &stamp, &Lay::loaded(pigment(RED, 0.0)));
        assert!(volume.paint().is_empty() && stroke.bricks() == 0);
        volume.edit_mask(IVec3::splat(-40), IVec3::splat(40), |_, _, _| PROTECTED);
        stroke.stamp(&mut volume, &brush, &stamp, &Lay::loaded(red));
        assert!(volume.paint().is_empty() && stroke.bricks() == 0);
        // Control: a stamp that does lay something is kept count of.
        let mut volume = cube();
        volume.begin_stroke();
        stroke.stamp(&mut volume, &brush, &stamp, &Lay::loaded(red));
        assert!(stroke.bricks() > 0);
        // And it is paint and not sculpture: the field is as it was.
        let fresh = cube();
        for (voxel, _, _) in near(&plain, ON_FLAT, 6.0) {
            assert_eq!(plain.sample_voxel(voxel).to_bits(), fresh.sample_voxel(voxel).to_bits());
        }
    }

    /// A drybrush lays paint on what stands up, most on the sharpest of it,
    /// and none on the faces further from the edge than its ball reaches;
    /// a sponge lays its density of a flat in specks with soft rims.
    #[test]
    fn a_drybrush_catches_edges_and_a_sponge_lays_specks() {
        let wide = Brush { falloff: FalloffCurve::Wide, ..brush(8.0) };
        let red = pigment(RED, 1.0);
        let from_an_edge = |position: Vec3| {
            let mut gaps = (Vec3::splat(HALF) - position.abs()).abs().to_array();
            gaps.sort_by(f32::total_cmp);
            gaps[1]
        };

        let dry = Drybrush { catch: 0.7, streak: 0.0, bristle_mm: 0.4 };
        let stamp = on(ON_EDGE, Vec3::new(1.0, 1.0, 0.0).normalize());
        let mut volume = cube();
        dab(&mut volume, &wide, &stamp, &lay(red, Catch::Raised(dry)));
        let ball = ball_for(VOXEL, wide.radius);
        let voxels = near(&volume, ON_EDGE, 7.5);
        let on_edge: Vec<_> =
            voxels.iter().filter(|(_, at, _)| from_an_edge(*at) <= VOXEL * 0.75).collect();
        let on_face: Vec<_> =
            voxels.iter().filter(|(_, at, _)| from_an_edge(*at) >= ball).collect();
        assert!(on_edge.len() > 20 && on_face.len() > 300, "{} {}", on_edge.len(), on_face.len());
        let caught = on_edge.iter().filter(|(_, _, paint)| paint[3] > 128).count();
        assert!(caught * 10 > on_edge.len() * 8, "{caught} of {} on the edge", on_edge.len());
        let stray = on_face.iter().filter(|(_, _, paint)| *paint != BARE).count();
        assert_eq!(stray, 0, "{stray} voxels of the flat faces took a drybrush");
        // Off the edge and still in its band, a voxel is paint for the edge
        // and takes what the edge takes: the edge is what is nearest it,
        // though the field out there is curved a good deal less.
        let mut judged = 0;
        for z in -4..=4 {
            let on_it = volume.paint().at(IVec3::new(24, 24, z));
            let off_it = volume.paint().at(IVec3::new(26, 26, z));
            assert!(on_it[3] > 128, "the edge itself took {on_it:?} at z = {z}");
            assert!(
                i32::from(off_it[3]) + 40 > i32::from(on_it[3]),
                "off the edge {off_it:?}, on it {on_it:?}"
            );
            judged += 1;
        }
        assert_eq!(judged, 9);
        // Nothing stands up out of the middle of a face: no paint, and
        // nothing kept of the stamp.
        let mut face = cube();
        let mut stroke = PaintStroke::new();
        face.begin_stroke();
        stroke.stamp(&mut face, &wide, &on(ON_FLAT, Vec3::Z), &lay(red, Catch::Raised(dry)));
        assert!(near(&face, ON_FLAT, 4.0).iter().all(|(_, _, paint)| *paint == BARE));
        assert_eq!(stroke.bricks(), 0, "a stamp that laid nothing kept count of it");
        // Streaked, it is a different set of bristles each stroke.
        let streaked = |seed: u32| {
            let streaky = Drybrush { streak: 1.0, ..dry };
            let mut volume = cube();
            let lay = Lay { seed, ..lay(red, Catch::Raised(streaky)) };
            dab(&mut volume, &wide, &stamp.with_tangent(Vec3::Z), &lay);
            near(&volume, ON_EDGE, 6.0)
        };
        assert_ne!(streaked(7), streaked(8), "the seed changed no bristle");
        assert_eq!(streaked(7), streaked(7));
        // With less on the brush, less on the edge, and not nothing.
        let mut running_out = cube();
        let low = Lay { load: 0.6, ..lay(red, Catch::Raised(dry)) };
        dab(&mut running_out, &wide, &stamp, &low);
        let sum = |volume: &Volume| {
            near(volume, ON_EDGE, 6.0).iter().map(|(_, _, paint)| u32::from(paint[3])).sum::<u32>()
        };
        assert!(sum(&running_out) > 0 && sum(&running_out) * 4 < sum(&volume) * 3);
        // It catches more on the side it comes at: brushed toward -x, the
        // edge takes more on its +x face than its +y, and the other way
        // about brushed toward -y.
        // With a light catch, as the band round a sharp edge is all convex
        // at the ball's size (round two) and the facing decides.
        let sides = |travel: Vec3| {
            let mut volume = cube();
            let coming = stamp.with_tangent(travel);
            dab(
                &mut volume,
                &wide,
                &coming,
                &lay(red, Catch::Raised(Drybrush { catch: 0.2, ..dry })),
            );
            let (mut x_face, mut y_face) = (0, 0);
            for (_, at, paint) in near(&volume, ON_EDGE, 6.0) {
                if at.x > at.y {
                    x_face += u32::from(paint[3]);
                } else if at.y > at.x {
                    y_face += u32::from(paint[3]);
                }
            }
            (x_face, y_face)
        };
        let (x_face, y_face) = sides(-Vec3::X);
        assert!(x_face > y_face + y_face / 4, "toward -x: {x_face} on +x and {y_face} on +y");
        let (x_face, y_face) = sides(-Vec3::Y);
        assert!(y_face > x_face + x_face / 4, "toward -y: {x_face} on +x and {y_face} on +y");

        // A sponge on the flat, at its density of it: the layer of voxels on
        // the surface itself, well inside the brush.
        // A brush much wider than the patch judged, so that what varies
        // across the patch is the sponge and not the brush's own edge.
        let wide = Brush { radius: 30.0, ..wide };
        let sponge = Sponge { density: 0.4, grain_mm: 1.0, edges: 0.0, ..Sponge::PLAIN };
        let stamp = on(ON_FLAT, Vec3::Z);
        let mut volume = cube();
        let mut stroke = PaintStroke::new();
        volume.begin_stroke();
        stroke.stamp(&mut volume, &wide, &stamp, &lay(red, Catch::Specks(sponge)));
        let layer = |volume: &Volume, radius: f32| -> Vec<Rgba> {
            near(volume, ON_FLAT, radius)
                .into_iter()
                .filter(|(voxel, _, _)| voxel.z == 24)
                .map(|(_, _, paint)| paint)
                .collect()
        };
        let voxels = layer(&volume, 9.0);
        assert!(voxels.len() > 900, "the layer is only {} voxels", voxels.len());
        // Counted where it is at least half covered: the rim is soft.
        let covered = voxels.iter().filter(|paint| paint[3] >= 128).count() as f32;
        let share = covered / voxels.len() as f32;
        assert!((share - 0.4).abs() < 0.08, "a sponge at 0.4 covered {share} of the flat");
        // Near the middle, where the brush itself lays all it has: a speck
        // has a middle that is wholly covered and a rim that is not.
        let middle = layer(&volume, 4.0);
        let rim = middle.iter().filter(|paint| paint[3] > 20 && paint[3] < 200).count();
        let solid = middle.iter().filter(|paint| paint[3] > 230).count();
        assert!(rim > 15 && solid > 15, "{rim} voxels of rim and {solid} of speck");
        // The same specks through the band: every voxel above and below one
        // on the surface holds what it holds.
        let mut columns = 0;
        for x in -8..=8 {
            for y in -8..=8 {
                let on_it = volume.paint().at(IVec3::new(x, y, 24));
                for dz in [-2, -1, 1, 2] {
                    let off_it = volume.paint().at(IVec3::new(x, y, 24 + dz));
                    assert!(
                        (i32::from(off_it[3]) - i32::from(on_it[3])).abs() <= 3,
                        "{dz} off the face at {x} {y}: {off_it:?} against {on_it:?}"
                    );
                }
                columns += 1;
            }
        }
        assert!(columns > 200);
        // A stamp beside it in the same stroke agrees about the specks
        // they share, and another seed is another speckle.
        let specks = |volume: &Volume| -> Vec<bool> {
            layer(volume, 5.0).iter().map(|paint| *paint != BARE).collect()
        };
        let before = specks(&volume);
        let beside = on(ON_FLAT + Vec3::X * 2.0, Vec3::Z);
        stroke.stamp(&mut volume, &wide, &beside, &lay(red, Catch::Specks(sponge)));
        assert_eq!(specks(&volume), before, "a second stamp moved the specks");
        let mut other = cube();
        let reseeded = Lay { seed: 8, ..lay(red, Catch::Specks(sponge)) };
        dab(&mut other, &wide, &stamp, &reseeded);
        assert_ne!(specks(&other), before, "the seed changed nothing");
        // All of a flat is all of it, and none of it is none.
        for (density, alpha) in [(1.0, 255), (0.0, 0)] {
            let sponge = Sponge { density, grain_mm: 1.0, edges: 0.0, ..Sponge::PLAIN };
            let mut volume = cube();
            dab(&mut volume, &wide, &stamp, &lay(red, Catch::Specks(sponge)));
            let patch = layer(&volume, 2.0);
            assert!(patch.len() > 40);
            assert!(patch.iter().all(|paint| paint[3] == alpha), "a density of {density}");
        }
    }

    /// A mirrored stamp lays the mirror image, specks and all.
    #[test]
    fn a_mirrored_stamp_lays_the_mirror_image() {
        let brush = brush(5.0);
        let sponge = Sponge { density: 0.5, grain_mm: 1.0, edges: 0.0, ..Sponge::PLAIN };
        let at = Vec3::new(6.0, 2.0, HALF);
        let mut volume = cube();
        dab_mirrored(
            &mut volume,
            &brush,
            &on(at, Vec3::Z),
            &lay(pigment(RED, 1.0), Catch::Specks(sponge)),
            Symmetry::X,
        );
        let here = near(&volume, at, 5.5);
        let painted = here.iter().filter(|(_, _, paint)| *paint != BARE).count();
        assert!(painted > 200 && painted < here.len() - 200, "{painted} of {}", here.len());
        for (voxel, _, paint) in here {
            let twin = IVec3::new(-voxel.x, voxel.y, voxel.z);
            assert_eq!(volume.paint().at(twin), paint, "{voxel} and its twin {twin}");
        }
        // A streaky drybrush along an edge, mirrored: the same bristles on
        // the twin edge.
        let dry = Drybrush { catch: 0.8, streak: 1.0, bristle_mm: 0.6 };
        let along = on(ON_EDGE, Vec3::new(1.0, 1.0, 0.0).normalize()).with_tangent(Vec3::Z);
        let mut volume = cube();
        dab_mirrored(
            &mut volume,
            &Brush { radius: 8.0, ..brush },
            &along,
            &lay(pigment(RED, 1.0), Catch::Raised(dry)),
            Symmetry::X,
        );
        let here = near(&volume, ON_EDGE, 7.0);
        let painted = here.iter().filter(|(_, _, paint)| *paint != BARE).count();
        assert!(painted > 20, "{painted}");
        for (voxel, _, paint) in here {
            let twin = IVec3::new(-voxel.x, voxel.y, voxel.z);
            assert_eq!(volume.paint().at(twin), paint, "{voxel} and its twin {twin}");
        }

        // With the symmetry off, the other side is bare.
        let mut alone = cube();
        dab_mirrored(
            &mut alone,
            &brush,
            &on(at, Vec3::Z),
            &Lay::loaded(pigment(RED, 1.0)),
            Symmetry::OFF,
        );
        assert!(near(&alone, at * Vec3::new(-1.0, 1.0, 1.0), 5.5).iter().all(|v| v.2 == BARE));
        assert!(near(&alone, at, 5.5).iter().any(|v| v.2 != BARE));
    }

    /// A slab at y = 0, `voxel` mm a voxel, with a rod of radius `rod`
    /// half sunk in it along z (`sign` 1) or a groove that shape cut into it
    /// (`sign` -1, and then `rod` is the groove's half width, `depth` its
    /// depth, its floor flat).
    fn shaped(voxel: f32, rod: f32, depth: f32, sign: f32) -> Volume {
        let mut volume = Volume::new(voxel);
        // Long and deep enough that the largest ball here never reaches the
        // box's ends, where the field stops short of a closed surface: a
        // slab 4 mm thick read the floor of a groove as open to a ball of
        // 3 mm, by the outside below the slab.
        let (lo, hi) = (Vec3::new(-7.0, -9.0, -7.0), Vec3::new(7.0, 4.0, 7.0));
        volume.edit_box(lo, hi, move |p, _| {
            let d = if sign > 0.0 {
                p.y.min(Vec3::new(p.x, p.y, 0.0).length() - rod)
            } else {
                p.y.max(-(p.x.abs() - rod).max(-depth - p.y))
            };
            (d / voxel).clamp(crate::brick::INSIDE, crate::brick::OUTSIDE)
        });
        volume
    }

    /// The paint of the surface's own layer of voxels whose surface point
    /// is inside `keep`.
    fn surface_paint(volume: &Volume, keep: impl Fn(Vec3) -> bool) -> Vec<Rgba> {
        let voxel = volume.voxel_size();
        let (lo, hi) = volume.voxel_bounds(Vec3::new(-6.0, -3.0, -1.0), Vec3::new(6.0, 3.0, 1.0));
        let mut out = Vec::new();
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let at = IVec3::new(x, y, z);
                    if !(-0.5..0.5).contains(&volume.sample_voxel(at)) {
                        continue;
                    }
                    if keep(at.as_vec3() * voxel) {
                        out.push(volume.paint().at(at));
                    }
                }
            }
        }
        out
    }

    /// A drybrush pass along a rod many voxels across lays paint on its
    /// crest and not down its flanks into the foot, nor on the flats
    /// beside it: at a quarter of a millimetre, where the rod is eight
    /// voxels across, and at a tenth, where it is twenty. With the
    /// curvature of one cell that read the shape until 2026-11-28, a form
    /// this broad stood up nowhere and the stroke laid nothing.
    #[test]
    fn a_drybrush_catches_the_crest_of_a_broad_form() {
        for voxel in [0.25_f32, 0.1] {
            let rod = 1.0;
            let mut volume = shaped(voxel, rod, 0.0, 1.0);
            let brush = Brush { falloff: FalloffCurve::Wide, ..brush(4.0) };
            let dry = Drybrush { catch: 0.6, streak: 0.0, bristle_mm: 0.4 };
            let mut stroke = PaintStroke::new();
            volume.begin_stroke();
            for step in -4..=4 {
                let at = Vec3::new(0.0, rod, step as f32 * 0.25);
                let stamp = on(at, Vec3::Y).with_tangent(Vec3::Z);
                stroke.stamp(
                    &mut volume,
                    &brush,
                    &stamp,
                    &lay(pigment(RED, 1.0), Catch::Raised(dry)),
                );
            }
            drop(volume.end_stroke());
            let painted = |paint: &[Rgba]| paint.iter().filter(|rgba| rgba[3] > 64).count();
            // The crest: the top sixty degrees of the rod.
            let crest = surface_paint(&volume, |p| p.y > rod * 0.85 && p.x.abs() < rod * 0.5);
            // The foot of the flanks, where the rod meets the slab, and the
            // flats beyond it.
            let foot = surface_paint(&volume, |p| p.y < rod * 0.3 && p.x.abs() < rod * 1.4);
            let flats = surface_paint(&volume, |p| p.y.abs() < voxel && p.x.abs() > rod * 2.2);
            assert!(crest.len() > 10 && foot.len() > 10 && flats.len() > 10, "{voxel}: a fixture");
            assert!(
                painted(&crest) * 10 > crest.len() * 8,
                "{voxel} mm: {} of {} crest voxels took paint",
                painted(&crest),
                crest.len()
            );
            assert_eq!(painted(&foot), 0, "{voxel} mm: the foot took paint");
            assert_eq!(painted(&flats), 0, "{voxel} mm: the flats took paint");
        }
    }

    /// The maintainer's rule: the larger the sponge, the less it gets into
    /// crevices. A smooth, rigid sponge (its foam giving nothing) dabbed
    /// over a groove 2.4 mm wide: a small one, whose ball fits in, lays its
    /// share on the floor; a large one, whose ball rests on the lips, lays
    /// nothing there. Both lay paint on the flat beside it.
    #[test]
    fn a_large_sponge_leaves_a_narrow_floor_clean_that_a_small_one_paints() {
        let voxel = 0.25;
        let half = 1.2;
        let sponge = Sponge {
            density: 0.6,
            edges: 0.0,
            reach: 0.0,
            foam: crate::paint::catch::Foam::Smooth,
            ..Sponge::PLAIN
        };
        let dabbed = |radius: f32| {
            let mut volume = shaped(voxel, half, 1.5, -1.0);
            let mut stroke = PaintStroke::new();
            volume.begin_stroke();
            let wide = Brush { falloff: FalloffCurve::Wide, ..brush(radius) };
            let lay = lay(pigment(RED, 1.0), Catch::Specks(sponge));
            stroke.stamp(&mut volume, &wide, &on(Vec3::new(0.0, -0.75, 0.0), Vec3::Y), &lay);
            drop(volume.end_stroke());
            let mean = |paint: Vec<Rgba>| {
                paint.iter().map(|rgba| f32::from(rgba[3])).sum::<f32>() / paint.len().max(1) as f32
            };
            let floor = mean(surface_paint(&volume, |p| p.y < -1.4 && p.x.abs() < 0.15));
            let flat = mean(surface_paint(&volume, |p| {
                p.y.abs() < voxel && (1.5..1.9).contains(&p.x.abs())
            }));
            (floor, flat)
        };
        let (small_floor, small_flat) = dabbed(2.0);
        let (large_floor, large_flat) = dabbed(6.0);
        assert!(small_floor > 100.0, "a small sponge laid {small_floor} on the floor");
        assert!(large_floor < 10.0, "a large sponge laid {large_floor} on the floor");
        // The flat beside the groove is near the small brush's rim, where
        // its falloff has thinned it.
        assert!(
            small_flat > 30.0 && large_flat > 100.0,
            "the flats took {small_flat} and {large_flat}"
        );
    }

    /// The edge of the cube, voxel by voxel along z, as whether each took
    /// at least half a coat.
    fn along_the_edge(volume: &Volume, reach: i32) -> Vec<bool> {
        (-reach..=reach).map(|z| volume.paint().at(IVec3::new(24, 24, z))[3] >= 128).collect()
    }

    /// Streaks: with `streak` up, the paint along an edge is broken into
    /// runs, and the runs lie along the stroke. Ported from the slot
    /// brush's test of it (issue 190). Read over the middle half of a wide
    /// brush, where its falloff leaves more than half a coat: the slot
    /// brush had no falloff.
    #[test]
    fn a_streaky_drybrush_breaks_the_line_into_runs_along_the_stroke() {
        let brush = Brush { falloff: FalloffCurve::Wide, ..brush(16.0) };
        let red = pigment(RED, 1.0);
        let normal = Vec3::new(1.0, 1.0, 0.0).normalize();
        // Along the edge, so facing plays no part: the edge's normal is
        // square to the travel.
        let along = on(ON_EDGE, normal).with_tangent(Vec3::Z);
        let laid_along = |streak: f32| {
            let dry = Drybrush { catch: 0.6, streak, bristle_mm: 0.5 };
            let mut volume = cube();
            dab(&mut volume, &brush, &along, &lay(red, Catch::Raised(dry)));
            along_the_edge(&volume, 16)
        };
        let solid = laid_along(0.0);
        assert!(solid.iter().all(|on| *on), "with no streak the edge is not painted end to end");

        // Brushed ALONG the edge, a bristle either rides the edge or does
        // not: the line is nearly all on or nearly all off, in long runs.
        let streaked = laid_along(1.0);
        assert!(streaked.contains(&true), "brushed along the edge, a streak laid nothing");
        let changes = streaked.windows(2).filter(|pair| pair[0] != pair[1]).count();
        assert!(changes <= 4, "brushed along the edge the line changed {changes} times in 33");

        // Brushed ACROSS it, each bristle crosses the edge once, so the line
        // is cut into as many pieces as there are bristles.
        let across = on(ON_EDGE, normal).with_tangent(Vec3::new(1.0, -1.0, 0.0).normalize());
        let dry = Drybrush { catch: 0.6, streak: 1.0, bristle_mm: 0.5 };
        let mut volume = cube();
        dab(&mut volume, &brush, &across, &lay(red, Catch::Raised(dry)));
        let crossed = along_the_edge(&volume, 16);
        let laid = crossed.iter().filter(|on| **on).count();
        let cuts = crossed.windows(2).filter(|pair| pair[0] != pair[1]).count();
        assert!(laid > 6 && laid < 30, "brushed across, {laid} of 33 edge voxels took paint");
        assert!(cuts >= 5, "brushed across the edge the line was cut only {cuts} times");
    }

    /// The brush runs out: less load never lays more on a voxel than more
    /// load, and none lays nothing. Ported from the slot brush's test of it
    /// (issue 190); `a_drybrush_catches_edges_and_a_sponge_lays_specks`
    /// holds only that less lays less in all.
    #[test]
    fn a_drybrush_runs_out_voxel_by_voxel() {
        let brush = brush(8.0);
        let red = pigment(RED, 1.0);
        let stamp = on(ON_EDGE, Vec3::new(1.0, 1.0, 0.0).normalize());
        let dry = Drybrush { catch: 0.6, streak: 0.6, bristle_mm: 0.5 };
        let with_load = |load: f32| {
            let mut volume = cube();
            dab(&mut volume, &brush, &stamp, &Lay { load, ..lay(red, Catch::Raised(dry)) });
            near(&volume, ON_EDGE, 7.5)
        };
        let (full, part, none) = (with_load(1.0), with_load(0.6), with_load(0.0));
        let covered = |voxels: &[(IVec3, Vec3, Rgba)]| voxels.iter().filter(|v| v.2[3] > 0).count();
        assert!(covered(&full) > 100, "a full brush covered only {}", covered(&full));
        assert!(
            covered(&part) > 10 && covered(&part) * 10 < covered(&full) * 9,
            "a brush at 0.6 covered {} against {} when full",
            covered(&part),
            covered(&full)
        );
        assert_eq!(covered(&none), 0, "an empty brush left paint");
        for (less, more) in part.iter().zip(&full) {
            assert_eq!(less.0, more.0);
            assert!(less.2[3] <= more.2[3], "{} took more from less load", less.0);
        }
    }

    /// What is raised is the brush's own ball's to say: a small drybrush
    /// leaves an edge rounded to 3 mm clean, a large one catches it, and on
    /// a sharp edge both catch. Ported from the slot brush's test of it
    /// (issue 190).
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
        let dry = Drybrush { catch: 0.7, streak: 0.0, bristle_mm: 0.4 };
        let red = pigment(RED, 1.0);
        let caught = |mut volume: Volume, at: Vec3, radius: f32| {
            dab(&mut volume, &brush(radius), &on(at, normal), &lay(red, Catch::Raised(dry)));
            near(&volume, at, 1.5).iter().filter(|v| v.2[3] >= 128).count()
        };
        let small = caught(rounded(), on_round, 2.0);
        let large = caught(rounded(), on_round, 10.0);
        assert_eq!(small, 0, "a small drybrush caught {small} of a rounded edge");
        assert!(large > 20, "a large drybrush caught only {large} of a rounded edge");
        assert!(caught(cube(), ON_EDGE, 2.0) > 10, "a small drybrush missed a sharp edge");
        assert!(caught(cube(), ON_EDGE, 10.0) > 10, "a large drybrush missed a sharp edge");
    }

    /// A sponge leaves more on edges when asked to, and at full bias an edge
    /// is covered whatever the density. Ported from the slot brush's test
    /// of it (issue 190), and read over the middle half of a wide brush,
    /// as the streaks are.
    #[test]
    fn a_sponge_can_favour_the_edges() {
        let brush = Brush { falloff: FalloffCurve::Wide, ..brush(12.0) };
        let red = pigment(RED, 1.0);
        let stamp = on(ON_EDGE, Vec3::new(1.0, 1.0, 0.0).normalize());
        let on_the_edge = |edges: f32| {
            let sponge = Sponge { density: 0.1, grain_mm: 1.0, edges, ..Sponge::PLAIN };
            let mut volume = cube();
            dab(&mut volume, &brush, &stamp, &lay(red, Catch::Specks(sponge)));
            let line = along_the_edge(&volume, 12);
            line.iter().filter(|on| **on).count() as f32 / line.len() as f32
        };
        let (plain, biased) = (on_the_edge(0.0), on_the_edge(1.0));
        assert!(plain < 0.4, "with no bias a thin sponge covered {plain} of the edge");
        assert!(biased > 0.8, "at full bias a thin sponge covered only {biased} of the edge");
    }

    /// An eraser goes through the same gate: a sponge of it chips a coat in
    /// specks, and leaves the field alone like every paint stamp. Ported
    /// from the slot brush's test of it (issue 190), over a coat poured
    /// whole and read over the middle half of a wide brush.
    #[test]
    fn a_sponge_can_chip_paint_off_and_never_moves_the_field() {
        let brush = Brush { falloff: FalloffCurve::Wide, ..brush(8.0) };
        let stamp = on(ON_FLAT, Vec3::Z);
        let untouched = cube();
        let mut volume = cube();
        let [r, g, b] = RED;
        volume.edit_paint(IVec3::splat(-40), IVec3::splat(40), |_, _, _, _| [r, g, b, 255]);
        let before = near(&volume, ON_FLAT, 4.0);
        assert!(before.iter().all(|v| v.2[3] == 255), "the base coat is not whole");
        let sponge = Sponge { density: 0.3, grain_mm: 1.0, edges: 0.0, ..Sponge::PLAIN };
        let eraser = Pigment { colour: RED, opacity: 1.0, mode: Mode::Erase, ..Pigment::PLAIN };
        dab(&mut volume, &brush, &stamp, &lay(eraser, Catch::Specks(sponge)));
        let after = near(&volume, ON_FLAT, 4.0);
        let chipped = after.iter().filter(|v| v.2[3] < 128).count();
        assert!(
            chipped * 10 > after.len() && chipped * 2 < after.len(),
            "{chipped} of {} voxels were chipped",
            after.len()
        );
        crate::testing::assert_same_field(&volume, &untouched, "a paint stamp moved the field");
    }
    /// Issue 438: paint is laid at each of a symmetry's places once, in the
    /// old loop's order, each swept from its own mirror of the last stamp:
    /// to the bit under one mirror, three and six round Y, and the first
    /// half of the old loop under sixteen round Y with three mirrors. Laid
    /// as the old loop laid it, each place twice, that last laid the same
    /// voxels more heavily (issue 287).
    #[test]
    fn paint_is_laid_at_each_place_once() {
        use crate::brush::symmetry_frames::symmetry_tests::{old_stamps, roads_symmetries};
        let sponge = Sponge { density: 0.5, grain_mm: 1.0, edges: 0.0, ..Sponge::PLAIN };
        let speckled = lay(pigment(RED, 0.8), Catch::Specks(sponge));
        let wide = Brush { falloff: FalloffCurve::Wide, ..brush(3.0) };
        let stamps: Vec<Stamp> = (0..3)
            .map(|index| on(Vec3::new(3.1 + 0.7 * index as f32, 2.3, HALF), Vec3::Z))
            .collect();
        // One cube for them all, its paint taken off again after each, so
        // that its relief is worked out once.
        let mut volume = cube();
        for (name, symmetry) in roads_symmetries() {
            let places = symmetry.twins(Vec3::ZERO).len();
            let mut laid = |by: &dyn Fn(&mut PaintStroke, &mut Volume, &Stamp)| {
                let mut stroke = PaintStroke::new();
                volume.begin_stroke();
                stroke.begin();
                for stamp in &stamps {
                    by(&mut stroke, &mut volume, stamp);
                }
                let _ = volume.end_stroke();
                std::mem::take(volume.paint_mut())
            };
            let old = |of: usize| {
                move |stroke: &mut PaintStroke, volume: &mut Volume, stamp: &Stamp| {
                    let here = End::of(stamp);
                    let from = stroke.last.unwrap_or(here);
                    let twins = old_stamps(symmetry, Vec3::ZERO, stamp);
                    let take = if of == 0 { twins.len() } else { of };
                    for twin in &twins[..take] {
                        let origin = Origin { stamp, from };
                        stroke.stamp_twin(volume, &wide, twin, origin, &speckled);
                    }
                    stroke.last = Some(here);
                }
            };
            let now = laid(&|stroke, volume, stamp| {
                stroke.stamp_symmetric(volume, &wide, stamp, &speckled, symmetry, Vec3::ZERO)
            });
            assert!(!now.is_empty(), "{name}: nothing was laid");
            assert!(now.bricks() == laid(&old(places)).bricks(), "{name}: not the old loop");
            let doubled = laid(&old(0));
            let repeats = places < old_stamps(symmetry, Vec3::ZERO, &stamps[0]).len();
            assert_eq!(
                now.bricks() != doubled.bricks(),
                repeats,
                "{name}: whether laying each place twice left other paint"
            );
            assert_eq!(repeats, name.contains("sixteen"), "{name}: which symmetry repeated");
            if repeats {
                // The same voxels, laid more heavily: 1,400,364 of alpha in
                // all against 1,356,760, on 11,184 voxels, when this was
                // written.
                let mut alpha = |paint: PaintField| -> (u64, usize) {
                    *volume.paint_mut() = paint;
                    let voxels = near(&volume, Vec3::ZERO, HALF + 3.0);
                    let laid = voxels.iter().filter(|v| v.2[3] > 0).count();
                    (voxels.iter().map(|v| u64::from(v.2[3])).sum(), laid)
                };
                let ((once, here), (twice, there)) = (alpha(now), alpha(doubled));
                *volume.paint_mut() = PaintField::default();
                assert!(
                    twice > once && here == there,
                    "{name}: {once} on {here}, {twice} on {there}"
                );
            }
        }
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(2000))]

        /// What a sweep says of all the points about one is so of each, one that
        /// climbs along its own way up, and one that has not moved, too.
        #[test]
        fn a_sweep_says_of_many_points_what_it_says_of_each(
            to in proptest::array::uniform3(float_in(-2.0..=2.0)),
            climb in float_in(0.0..=1.0),
            still in proptest::bool::ANY,
            facing in proptest::array::uniform3(float_in(-1.0..=1.0)),
            at in proptest::array::uniform3(float_in(-3.0..=3.0)),
            round in float_in(0.0..=1.0),
            times in float_in(1.0..=2.0),
        ) {
            let facing = Vec3::from(facing).normalize_or(Vec3::Z);
            let to = Vec3::from(to).lerp(facing * 2.0, climb);
            let to = if still { Vec3::ZERO } else { to };
            let end = |at| End::of(&Stamp::new(at, facing, BrushDirection::Add));
            let sweep = Sweep::between(end(Vec3::ZERO), end(to), 1.5);
            let at = Vec3::from(at);
            if let Some(all) = sweep.within_all(at, round, times) {
                // Every way about it, and those of the sweep's own.
                let steps = || -1..=1;
                let ways = steps()
                    .flat_map(|x| steps().flat_map(move |y| steps().map(move |z| (x, y, z))))
                    .map(|(x, y, z)| glam::IVec3::new(x, y, z).as_vec3())
                    .chain([sweep.axis, sweep.along, sweep.axis + sweep.along.normalize_or_zero()])
                    .chain([sweep.axis - sweep.along.normalize_or_zero()]);
                for way in ways.flat_map(|way| [way, -way]) {
                    let there = at + way.normalize_or_zero() * round;
                    proptest::prop_assert_eq!(sweep.within(there, times), all, "{}", there);
                }
            }
        }
    }
}

#[cfg(test)]
mod timing {
    use super::*;
    use crate::brush::{BrushDirection, BrushKind};

    #[test]
    #[ignore = "a measurement, not a claim: run by hand, in release"]
    fn what_a_stamp_of_paint_costs() {
        for (voxel, radius) in [(0.25_f32, 3.0_f32), (0.25, 12.0), (0.1, 10.0)] {
            let mut volume = Volume::new(voxel);
            volume.seed_sphere(Vec3::ZERO, 30.0);
            let brush = Brush { kind: BrushKind::Paint, radius, ..Brush::default() };
            let stamp = Stamp::new(Vec3::new(0.0, 0.0, 30.0), Vec3::Z, BrushDirection::Add)
                .with_tangent(Vec3::X);
            let pigment = Pigment {
                colour: [200, 30, 20],
                opacity: 0.8,
                mode: Mode::Paint,
                ..Pigment::PLAIN
            };
            // As a stroke lays them: twenty stamps a quarter of a radius
            // apart, where most of what a stamp covers the one before it has
            // covered already.
            let along = {
                let mut stroke = PaintStroke::new();
                let lay = Lay::loaded(pigment);
                volume.begin_stroke();
                let started = web_time::Instant::now();
                for step in 0..20 {
                    let centre = Vec3::new(step as f32 * radius * 0.25, 0.0, 30.0);
                    let stamp = Stamp::new(centre, Vec3::Z, BrushDirection::Add);
                    stroke.stamp(&mut volume, &brush, &stamp, &lay);
                }
                let each = started.elapsed().as_secs_f64() * 1000.0 / 20.0;
                let _ = volume.end_stroke();
                each
            };
            // One undo stroke for all that follows, so that every round
            // lays its paint over the same thing: what was there before.
            volume.begin_stroke();
            let time_of = |volume: &mut Volume, pigment: Pigment, catch: Catch| {
                let rounds = 20;
                let mut stroke = PaintStroke::new();
                let lay = Lay { catch, seed: 1, ..Lay::loaded(pigment) };
                let started = web_time::Instant::now();
                for _ in 0..rounds {
                    // A new stroke each time, so that every stamp lays its
                    // paint: a second stamp in the same place in the same
                    // stroke lays none, and costs less.
                    stroke.begin();
                    stroke.stamp(volume, &brush, &stamp, &lay);
                }
                started.elapsed().as_secs_f64() * 1000.0 / f64::from(rounds)
            };
            let loaded = time_of(&mut volume, pigment, Catch::All);
            let dry = time_of(&mut volume, pigment, Catch::Raised(Drybrush::default()));
            let sponge = time_of(&mut volume, pigment, Catch::Specks(Sponge::default()));
            // A varnish's finish, on a layer of its own over the colour.
            let varnish = Pigment {
                finish: Finish::Gloss,
                opacity: 1.0,
                mode: Mode::Paint,
                ..Pigment::PLAIN
            };
            let _ = volume.end_stroke();
            volume.add_layer("Varnish", crate::paint::layers::Blend::Varnish).expect("room");
            volume.begin_stroke();
            let varnish = time_of(&mut volume, varnish, Catch::All);
            let _ = volume.end_stroke();
            volume.set_active_layer(0);
            volume.begin_stroke();
            // And loaded again over a mask that is partial everywhere and
            // changes smoothly, so that no brick of it is uniform and a stamp
            // reads a byte a voxel.
            let reach = (radius / voxel).ceil() as i32 + 2;
            let middle = (Vec3::new(0.0, 0.0, 30.0) / voxel).round().as_ivec3();
            for z in -reach..=reach {
                for y in -reach..=reach {
                    for x in -reach..=reach {
                        let cell = middle + IVec3::new(x, y, z);
                        let across = (cell.as_vec3() * voxel).dot(Vec3::ONE) * 0.02;
                        volume
                            .mask_mut_unrecorded()
                            .write(cell, ((0.5 + 0.45 * across.sin()) * 255.0) as u8);
                    }
                }
            }
            let masked = time_of(&mut volume, pigment, Catch::All);
            eprintln!(
                "{:.0} voxels of radius at {voxel} mm: loaded {loaded:.2} ms, along a stroke \
                 {along:.2}, drybrush {dry:.2}, sponge {sponge:.2}, \
                 varnish {varnish:.2}, loaded over a partial mask {masked:.2}",
                radius / voxel
            );
        }
    }
}
