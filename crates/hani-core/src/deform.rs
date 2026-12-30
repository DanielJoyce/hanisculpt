// SPDX-License-Identifier: AGPL-3.0-only

//! Deformers: a body twisted, bent or tapered along one of its axes.
//!
//! Each is a warp, `new(p) = old(inverse(p))`, the same idea as
//! [`crate::form`]: whatever was at the source point arrives at `p` as it
//! was, so surface detail rides along. What differs from a move or a turn
//! is that the map is not rigid, so the gradient's length drifts off one
//! where the warp stretches or squeezes; the caller runs
//! [`Volume::redistance`] after, as the form tools do.
//!
//! # The frame
//!
//! The body's surface bounds give a centre and, along the chosen axis, a
//! base and a length `L`. `t` runs from nought at the base to one at the far
//! end. Everything is measured from that, so a deformer means the same on a
//! body wherever it stands. The bounds are those of the narrow band, so a
//! plate of half a voxel is some five voxels long and deforms as any body
//! does. One whose band is a single layer of voxels has no length to measure
//! `t` along, and is refused ([`DeformError::TooThin`], issue 682).
//!
//! * **Twist** turns each slice about the axis by `amount * t` degrees.
//! * **Bend** curls the axis into an arc of `amount` degrees over `L`,
//!   toward the next axis round (X for an upright body, Y otherwise), the
//!   base staying put. A slice stays square to the arc.
//! * **Taper** scales each slice across the axis by `1 + (amount - 1) * t`,
//!   so `amount` is the far end's size and the base keeps its own.
//!
//! # Not done
//!
//! * **The mask is not carried.** Paint and layers are, voxel by voxel.
//! * **No live preview**: each is applied by a button, and undone by undo.
//! * **A bend is at most half a turn.** Past that the arc's inverse is not
//!   one to one with the angle `atan2` gives.

use std::f32::consts::FRAC_PI_2;

use contracts::debug_requires;
use glam::{IVec3, Quat, Vec3};
use rayon::prelude::*;

use crate::brick::{Brick, BrickCoord, INSIDE, OUTSIDE};
use crate::rebuild::by_places;
use crate::region::nearest_voxel;
use crate::shell::settled;
use crate::volume::Volume;

/// Which deformer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DeformKind {
    #[default]
    Twist,
    Bend,
    Taper,
}

impl DeformKind {
    pub const ALL: [DeformKind; 3] = [DeformKind::Twist, DeformKind::Bend, DeformKind::Taper];

    pub fn label(self) -> &'static str {
        match self {
            DeformKind::Twist => "Twist",
            DeformKind::Bend => "Bend",
            DeformKind::Taper => "Taper",
        }
    }

    /// The amount that changes nothing.
    pub fn identity(self) -> f32 {
        match self {
            DeformKind::Twist | DeformKind::Bend => 0.0,
            DeformKind::Taper => 1.0,
        }
    }
}

impl std::fmt::Display for DeformKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// One of the three axes of the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Axis {
    X,
    #[default]
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    pub fn unit(self) -> Vec3 {
        match self {
            Axis::X => Vec3::X,
            Axis::Y => Vec3::Y,
            Axis::Z => Vec3::Z,
        }
    }

    /// The direction a bend along this axis curls toward.
    pub fn toward(self) -> Vec3 {
        match self {
            Axis::Y | Axis::Z => Vec3::X,
            Axis::X => Vec3::Y,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Axis::X => "X",
            Axis::Y => "Y",
            Axis::Z => "Z",
        }
    }
}

impl std::fmt::Display for Axis {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// A deformer and how much of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Deformation {
    pub kind: DeformKind,
    pub axis: Axis,
    /// Degrees for a twist or a bend; the far end's scale for a taper.
    pub amount: f32,
}

/// The most a bend may curl, in degrees.
pub const MAX_BEND_DEGREES: f32 = 180.0;
/// The smallest a taper may make the far end.
pub const MIN_TAPER: f32 = 0.05;

/// Why a body was not deformed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeformError {
    /// It has no surface to take a frame from.
    NoSurface,
    /// Its surface is under a voxel long along the axis.
    TooThin(Axis),
}

/// A deformation fixed to one body's frame, both ways round.
#[derive(Debug, Clone, Copy)]
struct Frame {
    how: Deformation,
    centre: Vec3,
    axis: Vec3,
    toward: Vec3,
    base: f32,
    length: f32,
}

impl Frame {
    #[debug_requires((high - low).dot(how.axis.unit()) > 0.0, "a frame has a length to measure along")]
    fn new(how: Deformation, low: Vec3, high: Vec3) -> Self {
        let axis = how.axis.unit();
        let base = low.dot(axis);
        let length = high.dot(axis) - base;
        Frame { how, centre: (low + high) * 0.5, axis, toward: how.axis.toward(), base, length }
    }

    /// Where along the axis a point is, nought at the base and one at the end.
    fn along(&self, p: Vec3) -> f32 {
        (p.dot(self.axis) - self.base) / self.length
    }

    /// The bend's radius, signed; `None` when it is too slight to be one.
    fn radius(&self) -> Option<f32> {
        let angle = self.how.amount.clamp(-MAX_BEND_DEGREES, MAX_BEND_DEGREES).to_radians();
        (angle.abs() > 1e-4).then(|| self.length / angle)
    }

    fn taper(&self, t: f32) -> f32 {
        (1.0 + (self.how.amount.max(MIN_TAPER) - 1.0) * t).max(MIN_TAPER)
    }

    /// Split a point into (across, along the axis from the base, the rest),
    /// `across` measured along `toward` from the centre line.
    fn bend_parts(&self, p: Vec3) -> (f32, f32, Vec3) {
        let q = p - self.centre;
        let across = q.dot(self.toward);
        let along = p.dot(self.axis) - self.base;
        let rest = q - across * self.toward - q.dot(self.axis) * self.axis;
        (across, along, rest)
    }

    fn bend_join(&self, across: f32, along: f32, rest: Vec3) -> Vec3 {
        let on_axis = self.centre - self.centre.dot(self.axis) * self.axis;
        on_axis + rest + across * self.toward + (along + self.base) * self.axis
    }

    /// Where a point of the body goes.
    fn forward(&self, p: Vec3) -> Vec3 {
        match self.how.kind {
            DeformKind::Twist => {
                let angle = self.how.amount.to_radians() * self.along(p);
                self.centre + Quat::from_axis_angle(self.axis, angle) * (p - self.centre)
            }
            DeformKind::Taper => {
                let q = p - self.centre;
                let on = q.dot(self.axis) * self.axis;
                self.centre + on + (q - on) * self.taper(self.along(p))
            }
            DeformKind::Bend => {
                let Some(radius) = self.radius() else {
                    return p;
                };
                let (across, along, rest) = self.bend_parts(p);
                let angle = along / radius;
                // `radius - (radius - across) * cos` and `(radius - across) *
                // sin`, written so that `across` is never taken from the
                // radius: a slight bend's radius is thousands of times the
                // body, and a float that size holds `across` to no better
                // than its own last place (see `a_slight_bend_comes_back`).
                let (sin, cos) = angle.sin_cos();
                let half = (angle * 0.5).sin();
                self.bend_join(
                    across * cos + 2.0 * radius * half * half,
                    radius * sin - across * sin,
                    rest,
                )
            }
        }
    }

    /// Where a point of the result came from.
    fn inverse(&self, p: Vec3) -> Vec3 {
        match self.how.kind {
            DeformKind::Twist => {
                let angle = self.how.amount.to_radians() * self.along(p);
                self.centre + Quat::from_axis_angle(self.axis, -angle) * (p - self.centre)
            }
            DeformKind::Taper => {
                let q = p - self.centre;
                let on = q.dot(self.axis) * self.axis;
                self.centre + on + (q - on) / self.taper(self.along(p))
            }
            DeformKind::Bend => {
                let Some(radius) = self.radius() else {
                    return p;
                };
                let (across, along, rest) = self.bend_parts(p);
                let sign = radius.signum();
                let from_centre = sign * (radius - across).hypot(along);
                let angle = (along * sign).atan2((radius - across) * sign);
                // `radius - from_centre`, as the difference of their squares
                // over their sum: the two are of one sign and nearly equal,
                // and taking one from the other loses what the answer is.
                let back = (2.0 * radius * across - across * across - along * along)
                    / (radius + from_centre);
                self.bend_join(back, angle * radius, rest)
            }
        }
    }

    /// The box of everywhere [`Frame::forward`] takes the points of the box
    /// from `low` to `high`, but for rounding.
    ///
    /// Worked out and not sampled. With its place along the axis fixed a
    /// point moves in a straight line as its place across does, so the ends
    /// are at the box's corners across. Along the axis a taper only grows or
    /// only shrinks, and its ends are the box's; what a twist or a bend turns
    /// is at an end of the box, or where it has come round to a quarter turn.
    fn forward_box(&self, low: Vec3, high: Vec3) -> (Vec3, Vec3) {
        let mut found = Reach::new(|p| self.forward(p));
        for corner in corners(low, high) {
            found.take(corner);
            match self.how.kind {
                DeformKind::Twist => self.quarters(corner, self.twist_quarter(), low, high),
                DeformKind::Bend => self.bend_quarters(corner, low, high),
                DeformKind::Taper => [None; 4],
            }
            .into_iter()
            .flatten()
            .for_each(|place| found.take(place));
        }
        found.done()
    }

    /// The box of everywhere [`Frame::inverse`] says the points of the box
    /// from `low` to `high` came from, but for rounding: worked out as
    /// [`Frame::forward_box`] is.
    fn inverse_box(&self, low: Vec3, high: Vec3) -> (Vec3, Vec3) {
        let mut found = Reach::new(|p| self.inverse(p));
        for corner in corners(low, high) {
            found.take(corner);
            if self.how.kind == DeformKind::Twist {
                (self.quarters(corner, -self.twist_quarter(), low, high).into_iter().flatten())
                    .for_each(|place| found.take(place));
            }
        }
        let radius = (self.how.kind == DeformKind::Bend).then(|| self.radius()).flatten();
        if let Some(radius) = radius {
            // How far a point is from the arc's centre says how far across it
            // was, and which way it is from there how far along. The farthest
            // is a corner, and so are the ends of the ways, of a box with
            // neither the centre in it nor the line past it.
            let centre = self.bend_join(radius, 0.0, Vec3::ZERO);
            found.take(centre.clamp(low, high));
            let ((from, start, _), (to, end, _)) = (self.bend_parts(low), self.bend_parts(high));
            // Over that line the way jumps from half a turn to half a turn
            // the other way, and either is where a point beside it came from.
            let past = if radius > 0.0 { to >= radius } else { from <= radius };
            if past && start <= 0.0 && end >= 0.0 {
                let half_turn = std::f32::consts::PI * radius;
                for along in [-half_turn, half_turn] {
                    found.hold_along(self.axis, along + self.base);
                }
            }
        }
        found.done()
    }

    /// How far along the axis a twist takes to turn by a quarter.
    fn twist_quarter(&self) -> f32 {
        self.length * 90.0 / self.how.amount
    }

    /// The places on the line along the axis through `corner`, in the box
    /// from `low` to `high`, where a turn by a quarter every `quarter` along
    /// it has brought the line square to the axes across: four, which are
    /// all the ways there are, where there are more.
    fn quarters(&self, corner: Vec3, quarter: f32, low: Vec3, high: Vec3) -> [Option<Vec3>; 4] {
        let out = corner - self.centre;
        let up = self.axis.cross(self.toward);
        let already = out.dot(up).atan2(out.dot(self.toward)) / FRAC_PI_2;
        self.at_quarters(corner, already, quarter, low, high)
    }

    /// The same for a bend, which turns every line along the axis from
    /// straight on.
    fn bend_quarters(&self, corner: Vec3, low: Vec3, high: Vec3) -> [Option<Vec3>; 4] {
        self.radius().map_or([None; 4], |radius| {
            self.at_quarters(corner, 0.0, radius * FRAC_PI_2, low, high)
        })
    }

    fn at_quarters(
        &self,
        corner: Vec3,
        already: f32,
        quarter: f32,
        low: Vec3,
        high: Vec3,
    ) -> [Option<Vec3>; 4] {
        let (low, high) = (low.dot(self.axis), high.dot(self.axis));
        let turned = |along: f32| already + (along - self.base) / quarter;
        let (from, to) = (turned(low).min(turned(high)), turned(low).max(turned(high)));
        std::array::from_fn(|step| {
            let whole = from.ceil() + step as f32;
            (quarter.is_finite() && whole <= to).then(|| {
                let along = (self.base + (whole - already) * quarter).clamp(low, high);
                corner + (along - corner.dot(self.axis)) * self.axis
            })
        })
    }
}

/// The eight corners of a box.
fn corners(low: Vec3, high: Vec3) -> [Vec3; 8] {
    std::array::from_fn(|corner| {
        let bit = |bit: usize| corner >> bit & 1 == 1;
        Vec3::select(glam::BVec3::new(bit(0), bit(1), bit(2)), high, low)
    })
}

/// The box round where a map takes the places it is given.
struct Reach<F> {
    map: F,
    low: Vec3,
    high: Vec3,
}

impl<F: Fn(Vec3) -> Vec3> Reach<F> {
    fn new(map: F) -> Self {
        Reach { map, low: Vec3::INFINITY, high: Vec3::NEG_INFINITY }
    }

    fn take(&mut self, place: Vec3) {
        let at = (self.map)(place);
        (self.low, self.high) = (self.low.min(at), self.high.max(at));
    }

    /// Reach `to` along `axis`, one of the world's, and no farther across.
    fn hold_along(&mut self, axis: Vec3, to: f32) {
        self.low += (to - self.low.dot(axis)).min(0.0) * axis;
        self.high += (to - self.high.dot(axis)).max(0.0) * axis;
    }

    fn done(self) -> (Vec3, Vec3) {
        (self.low, self.high)
    }
}

/// How far out the last bits of a place worked out may put it, in voxels: a
/// hundredth is some ten times what they come to ten thousand voxels from
/// the origin (arithmetic).
const ROUNDING: f32 = 0.01;

/// The voxels round every place in the box from `low` to `high`: those a read
/// anywhere in it is a blend of.
fn voxels_round((low, high): (Vec3, Vec3), voxel_size: f32) -> (IVec3, IVec3) {
    let (low, high) = (low / voxel_size - ROUNDING, high / voxel_size + ROUNDING);
    (low.floor().as_ivec3(), high.ceil().as_ivec3())
}

impl Volume {
    /// This body deformed, or why it was not. The result's distances are
    /// not redistanced; see the module header.
    pub fn deformed(&self, how: Deformation) -> Result<Volume, DeformError> {
        let (low, high) = self.surface_bounds().ok_or(DeformError::NoSurface)?;
        // Whole voxels, which the difference of two places in millimetres
        // is not quite.
        if ((high - low).dot(how.axis.unit()) / self.voxel_size()).round() < 1.0 {
            return Err(DeformError::TooThin(how.axis));
        }
        let frame = Frame::new(how, low, high);
        let coords = self.where_it_goes(&frame).ok_or(DeformError::NoSurface)?;
        Ok(self.deformed_in(&frame, &coords))
    }

    /// The bricks this body can come to be in: those meeting the box of where
    /// the box of what it holds goes ([`Frame::forward_box`]).
    ///
    /// Of the box of its voxels and not of its stored bricks, which round out
    /// to 32 voxels. A taper goes on past the ends of the body, so on a plate
    /// a few voxels thick the corner of a brick was scaled by many times the
    /// amount asked, and the list was as much longer each way (issue 682).
    fn where_it_goes(&self, frame: &Frame) -> Option<Vec<BrickCoord>> {
        let voxel_size = self.voxel_size();
        let (low, high) = self.material_bounds()?;
        // What is read between voxels reaches one past the last of them.
        let goes = frame.forward_box(low - voxel_size, high + voxel_size);
        let (first, last) = voxels_round(goes, voxel_size);
        let (first, last) = (BrickCoord::containing(first).0, BrickCoord::containing(last).0);
        let mut coords = Vec::new();
        for z in first.z..=last.z {
            for y in first.y..=last.y {
                for x in first.x..=last.x {
                    coords.push(BrickCoord::new(x, y, z));
                }
            }
        }
        Some(coords)
    }

    /// This body deformed by `frame`, worked out in `coords` and nowhere
    /// else.
    fn deformed_in(&self, frame: &Frame, coords: &[BrickCoord]) -> Volume {
        let voxel_size = self.voxel_size();
        let built: Vec<(BrickCoord, Brick)> = coords
            .par_iter()
            .filter_map(|&coord| {
                let (origin, end) = (coord.origin(), coord.max_voxel());
                // What every voxel of it is read from. All one end of the
                // band, and so is the brick (issue 709: this was judged from
                // 27 places in the brick and 18 voxels round them, which a
                // strong twist stepped over).
                let [low, high] = [origin, end].map(|voxel| voxel.as_vec3() * voxel_size);
                let (low, high) = voxels_round(frame.inverse_box(low, high), voxel_size);
                if let Some(value) = self.one_end_in(low, high) {
                    return (value == INSIDE).then_some((coord, Brick::Uniform(INSIDE)));
                }
                let mut brick = Brick::dense_filled(OUTSIDE);
                let from = |voxel: IVec3| frame.inverse(voxel.as_vec3() * voxel_size);
                by_places(self, origin, from, brick.open());
                settled(brick).map(|brick| (coord, brick))
            })
            .collect();

        let mut out = self.made_into(voxel_size);
        let mut wanted = Vec::new();
        for (coord, brick) in built {
            if matches!(brick, Brick::Dense(_)) {
                wanted.push(coord);
            }
            out.insert_brick(coord, brick);
        }
        // The paint goes where the surface went, nearest voxel.
        let source_of =
            |cell: IVec3| nearest_voxel(frame.inverse(cell.as_vec3() * voxel_size) / voxel_size);
        out.carry_layers_from(self, |paint| paint.gathered_through(&wanted, source_of));
        out.mark_everything_dirty();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::field::tone;
    use crate::primitive::{PrimitiveKind, build};
    use crate::tally::{self, Grid};
    use proptest::prelude::*;

    fn cube() -> Volume {
        build(PrimitiveKind::Cube, 0.25, Vec3::ZERO, 5.0)
    }

    fn solid(volume: &Volume, at: Vec3) -> bool {
        volume.sample_world(at) < 0.0
    }

    /// Only what has surface in it is read, and what is stored is what reading
    /// every voxel of every brick would store: each in its place in the body
    /// it came from, one at a time.
    #[test]
    fn a_deformed_body_is_every_voxel_read_one_at_a_time() {
        let body = cube();
        let (low, high) = body.surface_bounds().expect("a surface");
        for (kind, amount) in
            [(DeformKind::Twist, 90.0), (DeformKind::Bend, 70.0), (DeformKind::Taper, 0.4)]
        {
            let how = Deformation { kind, axis: Axis::Y, amount };
            let frame = Frame::new(how, low, high);
            let (new, counted) = tally::counted(|| body.deformed(how).expect("a surface"));
            let mut coords: Vec<BrickCoord> = new.brick_coords().collect();
            coords.sort();
            for &coord in &coords {
                assert!(
                    new.brick(coord).and_then(Brick::is_collapsible).is_none()
                        || new.brick_fill(coord).is_some(),
                    "{kind:?}: {coord:?} is one value and stored as detail"
                );
            }
            // And a brick more each way, where nothing should be missing.
            let first = coords.iter().fold(IVec3::MAX, |low, coord| low.min(coord.0)) - 1;
            let last = coords.iter().fold(IVec3::MIN, |high, coord| high.max(coord.0)) + 1;
            let (lo, hi) = (BrickCoord(first).origin(), BrickCoord(last).max_voxel());
            for z in lo.z..=hi.z {
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        let voxel = IVec3::new(x, y, z);
                        let at = frame.inverse(voxel.as_vec3() * body.voxel_size());
                        let wanted = body.sample_world(at).clamp(INSIDE, OUTSIDE);
                        let found = new.sample_voxel(voxel);
                        assert_eq!(found.to_bits(), wanted.to_bits(), "{kind:?}: {voxel}");
                    }
                }
            }
            let read = counted.visited[Grid::Field as usize];
            let detail = (new.stats().dense_bricks * crate::brick::BRICK_VOXELS) as u64;
            assert!(read > 0 && read < detail, "{kind:?}: {read} read for {detail} stored");
        }
    }

    /// A plate `thick` voxels through along Y and 20 mm square, at 0.5 mm.
    fn flat_plate(thick: f32) -> Volume {
        let half = Vec3::new(10.0, thick * 0.25, 10.0);
        let mut volume = Volume::new(0.5);
        volume.edit_box(Vec3::splat(-14.0), Vec3::splat(14.0), move |p, _| {
            let outside = p.abs() - half;
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            (distance / 0.5).clamp(INSIDE, OUTSIDE)
        });
        volume
    }

    /// A square whose band is `count` layers of voxels from y = 0 up, as no
    /// distance is and an import or a cut may leave: of one, issue 682's body.
    fn layers(count: usize) -> Volume {
        let top = (count as f32 - 0.75) * 0.5;
        let mut volume = Volume::new(0.5);
        volume.edit_box(Vec3::splat(-12.0), Vec3::splat(12.0), |p, _| {
            if (0.0..top).contains(&p.y) && p.abs().max_element() < 10.0 { -0.5 } else { OUTSIDE }
        });
        volume
    }

    /// Two balls 60 mm apart.
    fn two_parts() -> Volume {
        let mut volume = Volume::new(0.5);
        for centre in [Vec3::new(-30.0, 0.0, 0.0), Vec3::new(30.0, 4.0, 1.0)] {
            volume.edit_box(centre - 6.0, centre + 6.0, move |p, _| {
                ((p.distance(centre) - 3.0) / 0.5).clamp(INSIDE, OUTSIDE)
            });
        }
        volume
    }

    fn frame_of(body: &Volume, how: Deformation) -> Frame {
        let (low, high) = body.surface_bounds().expect("a surface");
        Frame::new(how, low, high)
    }

    /// `coords` and `by` more bricks each way of the box they fill.
    fn grown(coords: &[BrickCoord], by: i32) -> Vec<BrickCoord> {
        let first = coords.iter().fold(IVec3::MAX, |low, coord| low.min(coord.0)) - by;
        let last = coords.iter().fold(IVec3::MIN, |high, coord| high.max(coord.0)) + by;
        (first.z..=last.z)
            .flat_map(|z| {
                (first.y..=last.y)
                    .flat_map(move |y| (first.x..=last.x).map(move |x| BrickCoord::new(x, y, z)))
            })
            .collect()
    }

    /// The amount a share `of_range` of the way through what the application
    /// offers.
    fn amount_of(kind: DeformKind, of_range: f32) -> f32 {
        match kind {
            DeformKind::Twist => (of_range * 2.0 - 1.0) * 720.0,
            DeformKind::Bend => (of_range * 2.0 - 1.0) * MAX_BEND_DEGREES,
            DeformKind::Taper => MIN_TAPER + of_range * (4.0 - MIN_TAPER),
        }
    }

    /// A box `size` voxels a side, its lowest corner at `corner`.
    fn block(corner: Vec3, size: Vec3) -> Volume {
        let half = size * 0.5;
        let middle = corner + half;
        let mut volume = Volume::new(1.0);
        volume.edit_box(corner - 5.0, corner + size + 5.0, move |p, _| {
            let outside = (p - middle).abs() - half;
            let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
            distance.clamp(INSIDE, OUTSIDE)
        });
        volume
    }

    /// How many voxels of `body` deformed are not what reading each one from
    /// where it came gives, in the bricks it is worked out in and one more
    /// each way.
    fn unlike_every_voxel(body: &Volume, how: Deformation) -> usize {
        let deformed = body.deformed(how).expect("a surface");
        let frame = frame_of(body, how);
        let coords = grown(&body.where_it_goes(&frame).expect("a body"), 1);
        let unlike = |coord: &BrickCoord| {
            let mut sampler = body.sampler();
            let voxels = (0..32 * 32 * 32).filter(|index| {
                let voxel =
                    coord.origin() + IVec3::new(index % 32, index / 32 % 32, index / (32 * 32));
                let from = frame.inverse(voxel.as_vec3() * body.voxel_size());
                let wanted = sampler.sample(from).clamp(INSIDE, OUTSIDE);
                deformed.sample_voxel(voxel).to_bits() != wanted.to_bits()
            });
            voxels.count()
        };
        coords.par_iter().map(unlike).sum()
    }

    /// Issue 709: a wide thin body twisted hard about a short axis sweeps
    /// round between any few places of a brick, and pieces of it were left
    /// out where none of them met it. Each is every voxel read.
    #[test]
    fn a_long_thin_body_twisted_hard_is_whole() {
        let blade = block(Vec3::new(-80.0, -24.0, -4.0), Vec3::new(160.0, 48.0, 8.0));
        let bar = block(Vec3::new(-64.0, -8.0, -8.0), Vec3::new(128.0, 16.0, 16.0));
        for (body, axis) in [(&blade, Axis::Z), (&blade, Axis::Y), (&bar, Axis::Y)] {
            for amount in [180.0, -360.0] {
                let how = Deformation { kind: DeformKind::Twist, axis, amount };
                let unlike = unlike_every_voxel(body, how);
                assert_eq!(unlike, 0, "{unlike} voxels are not what was there: {how:?}");
            }
        }
    }

    /// Pull request 715: what is read between voxels reaches one past the
    /// last of them, and a body that ends on a brick's side is worked out in
    /// the brick past it too. Without that voxel on either side 103 of the
    /// first are unlike, and without it on the high side alone 206 of the
    /// second.
    #[test]
    fn a_body_that_ends_at_a_brick_s_side_is_whole() {
        let size = Vec3::new(28.0, 20.0, 24.0);
        let how = Deformation { kind: DeformKind::Taper, axis: Axis::Y, amount: 4.0 };
        for middle in [2.0, -2.0] {
            let body = block(Vec3::splat(middle) - size * 0.5, size);
            assert_eq!(unlike_every_voxel(&body, how), 0, "a body about {middle}");
        }
    }

    /// A place in the box of `size` from `low` that a deform takes, or says
    /// came from, out of the voxels worked out for the box ([`voxels_round`]).
    fn out_of_its_box(how: Deformation, low: Vec3, size: Vec3) -> Option<String> {
        let frame = Frame::new(how, Vec3::new(-12.0, -6.0, -4.0), Vec3::new(12.0, 6.0, 4.0));
        let boxes = [frame.forward_box(low, low + size), frame.inverse_box(low, low + size)]
            .map(|ends| voxels_round(ends, 1.0));
        (0..17 * 17 * 17).find_map(|index| {
            let step = IVec3::new(index % 17, index / 17 % 17, index / 289).as_vec3() / 16.0;
            let p = low + size * step;
            boxes.iter().zip([frame.forward(p), frame.inverse(p)]).find_map(
                |((least, most), at)| {
                    let (first, last) = (at.floor().as_ivec3(), at.ceil().as_ivec3());
                    let held = first.cmpge(*least).all() && last.cmple(*most).all();
                    (!held).then(|| format!("{how:?}: {p} is at {at}, out of {least} to {most}"))
                },
            )
        })
    }

    /// 20 and 21 across is 29 out, a whole voxel: come round to a quarter it
    /// is at 29 but for the last bit, and a read there is of the thirtieth.
    #[test]
    fn a_box_that_ends_on_a_voxel_holds_the_last_bit() {
        let how = Deformation { kind: DeformKind::Twist, axis: Axis::Y, amount: -405.0 };
        let (low, high) = (Vec3::new(-21.0, -10.0, -20.0), Vec3::new(0.0, -4.0, 0.0));
        assert_eq!(out_of_its_box(how, low, high - low), None);
    }

    /// Issue 682: a body with no length along the axis has no far end to
    /// twist, bend or taper toward. It is refused at once and not worked out
    /// over a list thousands of bricks across, and along its other axes it
    /// deforms.
    #[test]
    fn a_body_of_one_layer_is_refused_along_its_thin_axis_alone() {
        let body = layers(1);
        for (kind, amount) in
            [(DeformKind::Twist, 90.0), (DeformKind::Bend, 70.0), (DeformKind::Taper, 0.5)]
        {
            let along = |axis| body.deformed(Deformation { kind, axis, amount });
            assert_eq!(along(Axis::Y).err(), Some(DeformError::TooThin(Axis::Y)), "{kind}");
            for axis in [Axis::X, Axis::Z] {
                assert!(along(axis).expect("long enough").surface_bounds().is_some(), "{kind}");
            }
        }
        let how = Deformation { kind: DeformKind::Twist, axis: Axis::Y, amount: 90.0 };
        assert_eq!(Volume::new(0.5).deformed(how).err(), Some(DeformError::NoSurface));
    }

    /// Issue 682: the bricks a deform is worked out in are those the body can
    /// come to, however thin it is, and not those the corners of its stored
    /// bricks would be thrown to.
    #[test]
    fn a_thin_body_is_worked_out_in_a_short_list() {
        for thick in [0.5, 1.0, 3.0] {
            let body = flat_plate(thick);
            for amount in [MIN_TAPER, 0.5, 4.0] {
                let how = Deformation { kind: DeformKind::Taper, axis: Axis::Y, amount };
                let bricks = body.where_it_goes(&frame_of(&body, how)).expect("a body").len();
                assert!(bricks <= 200, "{thick} voxels, to {amount}: {bricks} bricks");
                assert!(body.deformed(how).expect("a surface").surface_bounds().is_some());
            }
        }
    }

    /// A stored brick with nothing in it, wherever it is, is no part of what
    /// a deform works out.
    #[test]
    fn an_empty_brick_far_away_does_not_make_the_list_longer() {
        let body = cube();
        let mut with_empty = body.duplicated(IVec3::ZERO);
        with_empty.insert_brick(BrickCoord::new(40, 0, 0), Brick::dense_filled(OUTSIDE));
        assert_eq!(with_empty.world_bounds().map(|(_, high)| high.x > 300.0), Some(true));
        for kind in DeformKind::ALL {
            let frame = frame_of(&body, Deformation { kind, axis: Axis::Y, amount: 0.4 });
            assert_eq!(with_empty.where_it_goes(&frame), body.where_it_goes(&frame), "{kind}");
        }
    }

    /// A solid brick with no surface near it is material too: it is no part
    /// of the length the body is deformed over, and it goes with the body.
    #[test]
    fn a_solid_brick_with_no_band_goes_with_the_body() {
        let mut body = cube();
        body.insert_brick(BrickCoord::new(5, 0, 0), Brick::dense_filled(INSIDE));
        let (_, high) = body.surface_bounds().expect("a surface");
        assert!(high.x < 8.0, "the brick is in the surface's box, which ends at {high}");
        for (kind, amount) in
            [(DeformKind::Twist, 90.0), (DeformKind::Bend, 70.0), (DeformKind::Taper, 0.5)]
        {
            for axis in Axis::ALL {
                let how = Deformation { kind, axis, amount };
                let frame = frame_of(&body, how);
                let coords = body.where_it_goes(&frame).expect("a body");
                let wide = body.deformed_in(&frame, &grown(&coords, 7));
                let deformed = body.deformed(how).expect("a surface");
                assert!(crate::testing::same_bricks_and_field(&deformed, &wide), "{how:?}");
            }
        }
    }

    #[test]
    fn a_twisted_cube_turns_its_middle_by_half_the_angle() {
        let how = Deformation { kind: DeformKind::Twist, axis: Axis::Y, amount: 90.0 };
        let twisted = cube().deformed(how).expect("a surface");
        // Turned 45 degrees, the square's corner stands on the X axis.
        assert!(solid(&twisted, Vec3::new(6.5, 0.0, 0.0)), "the corner came round");
        assert!(!solid(&twisted, Vec3::new(4.5, 0.0, 4.5)), "and left the diagonal");
        // The base is where it was.
        assert!(solid(&twisted, Vec3::new(3.5, -4.7, 3.5)));
    }

    #[test]
    fn a_bent_cube_lays_its_top_on_its_side() {
        let how = Deformation { kind: DeformKind::Bend, axis: Axis::Y, amount: 90.0 };
        let bent = cube().deformed(how).expect("a surface");
        let radius = 10.0 / 90f32.to_radians();
        let y = -5.0 + radius;
        assert!(solid(&bent, Vec3::new(radius - 0.4, y, 0.0)), "just inside the old top");
        assert!(!solid(&bent, Vec3::new(radius + 0.4, y, 0.0)), "just past it");
        assert!(solid(&bent, Vec3::new(0.0, -4.7, 0.0)), "the base stays");
    }

    #[test]
    fn a_taper_narrows_the_far_end_and_keeps_the_base() {
        let how = Deformation { kind: DeformKind::Taper, axis: Axis::Y, amount: 0.5 };
        let tapered = cube().deformed(how).expect("a surface");
        assert!(solid(&tapered, Vec3::new(2.2, 4.6, 0.0)));
        assert!(!solid(&tapered, Vec3::new(3.2, 4.6, 0.0)), "the top is half as wide");
        assert!(solid(&tapered, Vec3::new(4.7, -4.7, 0.0)), "the base keeps its size");
    }

    #[test]
    fn paint_goes_with_the_surface() {
        let mut volume = cube();
        let on_top = IVec3::new(0, 20, 18);
        // A small block, so that rounding either way still lands in it.
        for z in -1..=1 {
            for y in -1..=1 {
                for x in -1..=1 {
                    volume.paint_mut().write(on_top + IVec3::new(x, y, z), tone(5));
                }
            }
        }
        let how = Deformation { kind: DeformKind::Twist, axis: Axis::Y, amount: 90.0 };
        let twisted = volume.deformed(how).expect("a surface");
        // (0, 5, 4.5) at the top turns about 85.5 degrees, to near (4.5, 5, 0).
        let (low, high) = volume.surface_bounds().expect("a surface");
        let frame = Frame::new(how, low, high);
        let moved = (frame.forward(on_top.as_vec3() * 0.25) / 0.25).round().as_ivec3();
        assert_eq!(twisted.paint().at(moved), tone(5));
    }

    /// A bend too slight to see still comes back to where it started.
    ///
    /// Issue 182: `inverse_undoes_forward` failed once on macOS and once on
    /// Linux (2026-11-30, a bend of -0.0338 degrees about Y: the origin came
    /// back 0.00195 away, twice the tolerance). A bend of that little over a
    /// box of 10 has a radius of 17,000, where a float's last place is
    /// 0.00195 (2 to the -9, arithmetic): `radius - across` threw the point's
    /// own place away. Held here to a tenth of the property's tolerance, at
    /// every angle from the slightest that is a bend at all.
    #[test]
    fn a_slight_bend_comes_back() {
        let mut worst = 0.0f32;
        for axis in Axis::ALL {
            for amount in [0.006, 0.01, 0.033_819_318, 0.067_638_636, 0.1, 0.5, 1.0, 5.0] {
                for sign in [-1.0, 1.0] {
                    let how = Deformation { kind: DeformKind::Bend, axis, amount: amount * sign };
                    let frame = Frame::new(how, Vec3::splat(-5.0), Vec3::splat(5.0));
                    for z in -2..=2 {
                        for y in -2..=2 {
                            for x in -2..=2 {
                                let p = Vec3::new(x as f32, y as f32, z as f32) * 2.5;
                                let moved = frame.forward(p);
                                let back = frame.inverse(moved);
                                worst = worst.max(back.distance(p));
                                assert!(
                                    back.distance(p) < 1e-4,
                                    "{how:?} {p} went to {moved} and came back as {back}"
                                );
                                // And so slight a bend moves nothing far: a
                                // point of this box turns through at most the
                                // angle, about a centre no further than the
                                // box's own diagonal from it (arithmetic: under
                                // seven times the angle; eight, for room).
                                let most = 8.0 * amount.to_radians() + 1e-4;
                                assert!(
                                    moved.distance(p) <= most,
                                    "{how:?} moved {p} to {moved}, more than {most}"
                                );
                            }
                        }
                    }
                }
            }
        }
        eprintln!("the worst a slight bend came back by: {worst}");
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]
        #[test]
        fn inverse_undoes_forward(
            kind in prop::sample::select(DeformKind::ALL.to_vec()),
            axis in prop::sample::select(Axis::ALL.to_vec()),
            amount in -170.0f32..170.0,
            p in (-5.0f32..5.0, -5.0f32..5.0, -5.0f32..5.0),
        ) {
            // A bend tighter than the body is thick folds it through its own
            // centre of curvature, which no inverse undoes: kept to a radius
            // wider than the box.
            let amount = match kind {
                DeformKind::Taper => 1.0 + amount / 200.0,
                DeformKind::Bend => amount / 2.0,
                DeformKind::Twist => amount,
            };
            let how = Deformation { kind, axis, amount };
            let frame = Frame::new(how, Vec3::splat(-5.0), Vec3::splat(5.0));
            let p = Vec3::new(p.0, p.1, p.2);
            let back = frame.inverse(frame.forward(p));
            prop_assert!(back.distance(p) < 1e-3, "{:?} {} came back as {}", how, p, back);
        }
    }

    proptest! {
        // Each is a body deformed twice, where the others are arithmetic on
        // one place.
        #![proptest_config(ProptestConfig::with_cases(24))]

        /// The list leaves nothing out: worked out in it and two bricks more
        /// each way, a deform is the same body to the bit, at every amount
        /// the application offers.
        #[test]
        fn a_deform_is_whole_in_the_list_it_is_worked_out_in(
            body in 0_usize..8,
            kind in prop::sample::select(DeformKind::ALL.to_vec()),
            axis in prop::sample::select(Axis::ALL.to_vec()),
            of_range in crate::testing::float_in(0.0..1.0),
        ) {
            let body = match body {
                0 => cube(),
                1 => flat_plate(0.5),
                2 => crate::surface::fixtures::thin_plate(0.5),
                3 => two_parts(),
                more => layers(more - 3),
            };
            let how = Deformation { kind, axis, amount: amount_of(kind, of_range) };
            let Ok(deformed) = body.deformed(how) else {
                return Ok(());
            };
            let frame = frame_of(&body, how);
            let coords = body.where_it_goes(&frame).expect("a body");
            let wide = body.deformed_in(&frame, &grown(&coords, 2));
            prop_assert!(crate::testing::same_bricks_and_field(&deformed, &wide), "{:?}", how);
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// The voxels worked out for a box hold those a read at any place in it
        /// is a blend of, both ways round. Whole places and eighths of a turn
        /// are asked as often as any others: there an end is on a voxel, and
        /// the last bits of it say which side.
        #[test]
        fn a_box_holds_where_every_point_of_it_goes(
            kind in prop::sample::select(DeformKind::ALL.to_vec()),
            axis in prop::sample::select(Axis::ALL.to_vec()),
            of_range in crate::testing::float_in(0.0..1.0),
            corner in [crate::testing::float_in(-30.0..30.0), crate::testing::float_in(-30.0..30.0), crate::testing::float_in(-30.0..30.0)],
            size in [crate::testing::float_in(0.0..30.0), crate::testing::float_in(0.0..30.0), crate::testing::float_in(0.0..30.0)],
            whole in any::<bool>(),
        ) {
            let (mut low, mut size) = (Vec3::from_array(corner), Vec3::from_array(size));
            let mut amount = amount_of(kind, of_range);
            if whole {
                (low, size) = (low.round(), size.round());
                let step = if kind == DeformKind::Taper { 0.25 } else { 45.0 };
                amount = (amount / step).round() * step;
            }
            let out = out_of_its_box(Deformation { kind, axis, amount }, low, size);
            prop_assert!(out.is_none(), "{}", out.unwrap_or_default());
        }

        #[test]
        fn nothing_asked_is_nothing_done(
            kind in prop::sample::select(DeformKind::ALL.to_vec()),
            axis in prop::sample::select(Axis::ALL.to_vec()),
            p in (-5.0f32..5.0, -5.0f32..5.0, -5.0f32..5.0),
        ) {
            let how = Deformation { kind, axis, amount: kind.identity() };
            let frame = Frame::new(how, Vec3::splat(-5.0), Vec3::splat(5.0));
            let p = Vec3::new(p.0, p.1, p.2);
            prop_assert!(frame.forward(p).distance(p) < 1e-4);
        }
    }
}
