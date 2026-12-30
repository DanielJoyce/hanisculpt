// SPDX-License-Identifier: AGPL-3.0-only

//! Sphere tracing the volume to find the surface under the cursor.

use glam::Vec3;

use crate::brick::{BrickCoord, NARROW_BAND};
use crate::volume::{Sampler, Volume};

/// Where a ray met the surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// World space point on the surface.
    pub position: Vec3,
    /// Outward unit normal at that point.
    pub normal: Vec3,
    /// Distance along the ray.
    pub distance: f32,
}

/// Upper bound on the steps of one leg of a march: from where it is to the
/// next crossing.
///
/// Values are clamped to the narrow band, so near the surface a step advances
/// by at most NARROW_BAND voxels, and by as little as a quarter of one where
/// the ray runs along a surface. A brick with no surface in it, of air or of
/// solid, is crossed in one ([`plain_brick_span`]). So the bound is 4096
/// voxels of a ray that skims a surface the whole way, and 49,152 of one deep
/// in bricks that hold detail (arithmetic). It is there so that no ray runs
/// without end; `max_distance` is what stops one in practice.
///
/// It was 512 for the whole ray. A rod of 1536 voxels or more seen end on was
/// then entered and never left, and so was not there (issue 608), and a ray
/// that skimmed a wall within a quarter of a voxel gave up after 128.
const MAX_STEPS: u32 = 16_384;

/// Bisection steps used to refine the crossing once it is bracketed.
const REFINE_STEPS: u32 = 20;

/// March a ray through the volume and return the first surface crossing.
///
/// `direction` must be unit length.
pub fn raycast(volume: &Volume, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<Hit> {
    raycast_with(&mut volume.sampler(), origin, direction, max_distance)
}

/// [`raycast`] through a [`Sampler`] of the volume that the caller keeps,
/// for a caller that casts many rays near each other (the ring under the
/// pointer). The same hit to the bit.
///
/// The march and the bisection read the field a step apart, and each read
/// was eight lookups in the volume's map and each step one more for the
/// brick's fill; through the sampler a read in the brick of the one before
/// it looks nothing up (`volume/sampler.rs`).
pub fn raycast_with(
    sampler: &mut Sampler<'_>,
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
) -> Option<Hit> {
    let mut march = March::begin(sampler, origin, direction, max_distance);
    // A ray that starts inside the solid is a hit where it starts, so that
    // the caller still has somewhere to put the brush.
    let distance = if march.is_inside() { 0.0 } else { march.next_crossing()? };
    let position = origin + direction * distance;
    Some(Hit { position, normal: sampler.gradient(position), distance })
}

/// A body for rays to be aimed at: its volume and the box it is in, worked
/// out once for all of them.
///
/// A ray that misses the box is answered with no march, and one that meets it
/// begins to march there. The air round a body was near half of what the
/// closed sketch's look at the view cost (`docs/PERFORMANCE.md`).
#[derive(Clone, Copy)]
pub struct RayBody<'a> {
    volume: &'a Volume,
    bounds: (Vec3, Vec3),
}

impl<'a> RayBody<'a> {
    /// `volume` with the box of its bricks, no larger, or `None` for one with
    /// none. It goes over the bricks once, so it is for many rays; a single
    /// one has [`crate::Document::pick`], which keeps a box that may be larger.
    pub fn of(volume: &'a Volume) -> Option<Self> {
        Some(RayBody::new(volume, volume.world_bounds()?))
    }

    /// `volume`, whose every brick is within `bounds`.
    pub(crate) fn new(volume: &'a Volume, bounds: (Vec3, Vec3)) -> Self {
        RayBody { volume, bounds }
    }

    pub fn volume(&self) -> &'a Volume {
        self.volume
    }

    /// The low and high corners of a box that holds the body.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.bounds
    }

    /// How far along the ray to begin, or `None` where it never comes to the
    /// box.
    ///
    /// Backed off a narrow band, because that is the width of the only part
    /// of the field that carries a distance: a surface sitting against the
    /// box face has to be bracketed from outside it to be found at all.
    ///
    /// The box is met a voxel wider all round: a body solid to its brick's
    /// last voxel, with no brick past it, has its surface between that voxel
    /// and the next, and a ray may meet the body there and nowhere else.
    fn start(&self, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<f32> {
        let voxel = self.volume.voxel_size();
        let (low, high) = self.bounds;
        let entry = ray_meets_box(origin, direction, (low - voxel, high + voxel), max_distance)?;
        Some((entry - NARROW_BAND * voxel).max(0.0))
    }

    /// [`raycast`] at this body.
    pub fn hit(&self, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<Hit> {
        let start = self.start(origin, direction, max_distance)?;
        let from = origin + direction * start;
        let hit = raycast(self.volume, from, direction, max_distance - start)?;
        Some(Hit { distance: hit.distance + start, ..hit })
    }

    /// How far along the ray it first crosses into solid, and nothing more:
    /// no normal, and no march on through the solid to its far side.
    ///
    /// `None` for a ray that starts inside, as [`RayBody::solid_spans`] has no
    /// span for one, and for a ray that meets nothing within `max_distance`.
    /// It is the first leg of that march, so where this answers that has a
    /// first span whose `enter` is this to the bit. `direction` must be unit
    /// length.
    ///
    /// For a caller that asks only what is seen, as the closed sketch's look
    /// at every few pixels of the glass does (`app/sketch_shade.rs`): the walk
    /// on through the body and the march to the surface behind it are most of
    /// what the spans cost.
    pub fn first_crossing(&self, origin: Vec3, direction: Vec3, max_distance: f32) -> Option<f32> {
        let start = self.start(origin, direction, max_distance)?;
        let sampler = &mut self.volume.sampler();
        let from = origin + direction * start;
        let mut march = March::begin(sampler, from, direction, max_distance - start);
        if march.is_inside() { None } else { Some(start + march.next_crossing()?) }
    }

    /// The first run of solid along a ray, and the start of the one behind it.
    /// `direction` must be unit length.
    ///
    /// **A ray that starts inside contributes nothing.** [`raycast`] reports
    /// that as a hit at zero so the brush has somewhere to go. Here it would
    /// be a span with a fabricated `enter`, and a far cap placed from it sits
    /// at a depth measured from a surface the ray never crossed.
    pub fn solid_spans(&self, origin: Vec3, direction: Vec3, max_distance: f32) -> SolidSpans {
        let Some(start) = self.start(origin, direction, max_distance) else {
            return SolidSpans::default();
        };
        let sampler = &mut self.volume.sampler();
        let from = origin + direction * start;
        let mut march = March::begin(sampler, from, direction, max_distance - start);
        if march.is_inside() {
            return SolidSpans::default();
        }
        let mut next = || march.next_crossing().map(|at| start + at);
        let Some(enter) = next() else {
            return SolidSpans::default();
        };
        let exit = next();
        let next_enter = exit.and_then(|_| next());
        SolidSpans { first: Some(Span { enter, exit }), next_enter }
    }
}

/// The one march along a ray, from each crossing of the surface to the next,
/// into solid and out of it by turns. [`raycast_with`],
/// [`RayBody::first_crossing`] and [`RayBody::solid_spans`] each ask it for as
/// many as they need.
struct March<'s, 'v> {
    sampler: &'s mut Sampler<'v>,
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
    voxel_size: f32,
    /// How far along the ray the field was last read, and what it was there,
    /// in millimetres.
    at: f32,
    field: f32,
}

impl<'s, 'v> March<'s, 'v> {
    fn begin(
        sampler: &'s mut Sampler<'v>,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
    ) -> Self {
        let voxel_size = sampler.volume().voxel_size();
        let mut march =
            March { sampler, origin, direction, max_distance, voxel_size, at: 0.0, field: 0.0 };
        march.field = march.read(0.0);
        march
    }

    fn read(&mut self, distance: f32) -> f32 {
        self.sampler.sample(self.origin + self.direction * distance) * self.voxel_size
    }

    /// Whether the march stands in solid.
    fn is_inside(&self) -> bool {
        self.field <= 0.0
    }

    /// March on to where the ray next goes through the surface, into solid
    /// from outside and out of it from inside, and stand just past it.
    /// `None` where it does not within `max_distance` or [`MAX_STEPS`].
    fn next_crossing(&mut self) -> Option<f32> {
        let inside = self.is_inside();
        // Never let a step stall: a grazing ray can sit at a near zero
        // distance from the surface for a long time otherwise.
        let min_step = 0.25 * self.voxel_size;
        for _ in 0..MAX_STEPS {
            // The distance to the surface is the field's size on either side
            // of it.
            let mut from = self.at;
            if from >= self.max_distance {
                return None;
            }
            // The last step ends at the limit and not short of it: a surface
            // just within it is met, as the pick asks of the bodies after the
            // first, whose limit is the nearest hit so far.
            let mut to = (from + self.field.abs().max(min_step)).min(self.max_distance);
            // A brick with no surface in it costs one step rather than one
            // per three voxels. The bracket moves with it: no crossing can
            // lie inside the jump, so its near side is still on this side of
            // the surface, and `refine` still sees a single sign change.
            if let Some(jump) = plain_brick_span(
                self.sampler,
                self.origin + self.direction * to,
                self.direction,
                inside,
            ) {
                from = to;
                to = (to + jump).min(self.max_distance);
            }
            self.at = to;
            self.field = self.read(to);
            if self.is_inside() != inside {
                return Some(self.refine(from, to, inside));
            }
        }
        None
    }

    /// Bisect a bracketed crossing: at `near` the ray is inside or out as
    /// `inside` says, and at `far` it is not.
    fn refine(&mut self, mut near: f32, mut far: f32, inside: bool) -> f32 {
        for _ in 0..REFINE_STEPS {
            let middle = 0.5 * (near + far);
            if (self.read(middle) <= 0.0) == inside {
                near = middle;
            } else {
                far = middle;
            }
        }
        0.5 * (near + far)
    }
}

/// A run of solid along a ray.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    /// Distance along the ray where the solid begins.
    pub enter: f32,
    /// Distance along the ray where it ends, or `None` where the ray was still
    /// in it at the end of its march. The surface is at `enter` all the same;
    /// a depth must not be made up for the far side.
    pub exit: Option<f32>,
}

/// What a ray found: the first run of solid, and where the next one starts.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SolidSpans {
    /// The first run of solid the ray came to. `None` when it met no surface,
    /// and when it began in one.
    pub first: Option<Span>,
    /// Where the NEXT run of solid begins, if the ray reached one.
    ///
    /// This is the number a depth cap has to respect: it is the surface behind
    /// the thing being cut off, and the wall that a cutter reaching too far
    /// would thin from the front without anybody seeing it.
    pub next_enter: Option<f32>,
}

/// How far the ray may advance from `point` without any chance of stepping
/// over a surface, when `point` sits in a brick that is solid everywhere, if
/// `inside`, or empty everywhere, if not.
///
/// `None` when the brick carries detail, when it is the other of the two, or
/// when the saving would be nothing.
///
/// # Why this cannot skip a crossing
///
/// [`Volume::sample_world`] interpolates between `floor(p / voxel_size)` and
/// the voxel one further on, and nothing else. So every sample taken strictly
/// inside the box from the brick's origin voxel to its LAST voxel reads only
/// voxels belonging to this brick -- one voxel is given up at the high face
/// and none at the low one. A brick whose every voxel is positive therefore
/// samples positive over the whole of that box, and a sign change inside it is
/// not merely unlikely but impossible. The same is so of a brick of solid.
///
/// The half voxel taken off the exit is float safety, not part of the
/// argument: it keeps the next sample clear of the face the argument rests on.
///
/// **A back off measured along the ray would not have been enough**, which is
/// the trap here. A ray running nearly parallel to a side face is metres from
/// its exit face and a thousandth of a voxel from the neighbouring brick the
/// whole way, and that neighbour may be dense. The box is what makes the
/// distance to EVERY face part of the bound; `box_exit` takes the nearest of
/// the six.
///
/// The brick is asked of the sampler, which keeps it: the read at the same
/// point that follows finds it there.
fn plain_brick_span(
    sampler: &mut Sampler<'_>,
    point: Vec3,
    direction: Vec3,
    inside: bool,
) -> Option<f32> {
    let voxel_size = sampler.volume().voxel_size();
    let coord = BrickCoord::containing((point / voxel_size).floor().as_ivec3());
    // An absent brick answers `OUTSIDE`, which is the common case and the one
    // worth the most: the air in front of a model is not stored at all.
    if (sampler.fill(coord)? <= 0.0) != inside {
        return None;
    }
    let low = coord.origin().as_vec3() * voxel_size;
    let high = coord.max_voxel().as_vec3() * voxel_size;
    let span = box_exit(point, direction, low, high)? - 0.5 * voxel_size;
    (span > 0.0).then_some(span)
}

/// Where a ray enters a world space box, or `None` when it never does inside
/// `far`.
///
/// Zero for a ray that starts inside, which is what a caller wants: the march
/// begins where it already is.
///
/// **Written out per axis rather than as the branchless reciprocal form, and
/// the reason is a failure this had before it had a test.** The usual trick
/// multiplies by `1 / direction` and leans on `f32::min` discarding the NaN
/// that `0 * infinity` produces. That works only while the other operand is
/// finite: a ray running exactly along a box face gives NaN against `+infinity`
/// on the same axis, `min` keeps the infinity, and the box is reported as
/// missed by a ray that grazes it. Three explicit branches cost nothing
/// measurable beside the sphere trace they are protecting and cannot be wrong
/// that way.
fn ray_meets_box(
    origin: Vec3,
    direction: Vec3,
    (low, high): (Vec3, Vec3),
    far: f32,
) -> Option<f32> {
    let mut enters = 0.0_f32;
    let mut leaves = far;
    for axis in 0..3 {
        if direction[axis] == 0.0 {
            // Parallel to this pair of faces: the ray is either between them
            // for its whole length or it never meets the box at all.
            if origin[axis] < low[axis] || origin[axis] > high[axis] {
                return None;
            }
            continue;
        }
        let to_low = (low[axis] - origin[axis]) / direction[axis];
        let to_high = (high[axis] - origin[axis]) / direction[axis];
        enters = enters.max(to_low.min(to_high));
        leaves = leaves.min(to_low.max(to_high));
    }
    (enters <= leaves).then_some(enters)
}

/// Distance along the ray from `point` to where it leaves an axis aligned box.
///
/// Negative or `None` when `point` is not inside, which the caller reads as
/// "no saving here" rather than as an error.
fn box_exit(point: Vec3, direction: Vec3, low: Vec3, high: Vec3) -> Option<f32> {
    let mut exit = f32::INFINITY;
    for axis in 0..3 {
        let step = direction[axis];
        if step == 0.0 {
            // Parallel to this pair of faces: it never leaves through them,
            // but it also has to already be between them.
            if point[axis] < low[axis] || point[axis] > high[axis] {
                return None;
            }
            continue;
        }
        let near = (low[axis] - point[axis]) / step;
        let far = (high[axis] - point[axis]) / step;
        exit = exit.min(near.max(far));
    }
    exit.is_finite().then_some(exit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::{Form, Placed};
    use glam::IVec3;

    fn aimed(volume: &Volume) -> RayBody<'_> {
        RayBody::of(volume).expect("a body")
    }

    /// A ray running exactly along a box face is where the branchless slab test
    /// used to answer "misses" for a ray that hits, and it is why
    /// [`ray_meets_box`] is written out per axis.
    #[test]
    fn the_box_test_survives_a_ray_lying_in_the_plane_of_a_face() {
        let box_ = (Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0));
        // Along +X at exactly y = -1 and z = -1, which is an edge of the box.
        let along = ray_meets_box(Vec3::new(-10.0, -1.0, -1.0), Vec3::X, box_, 100.0);
        assert_eq!(along, Some(9.0), "a ray along an edge was refused");

        assert_eq!(ray_meets_box(Vec3::ZERO, Vec3::X, box_, 100.0), Some(0.0), "inside is zero");
        assert_eq!(
            ray_meets_box(Vec3::new(-10.0, 5.0, 0.0), Vec3::X, box_, 100.0),
            None,
            "a ray passing above the box was admitted"
        );
        assert_eq!(
            ray_meets_box(Vec3::new(-10.0, 0.0, 0.0), Vec3::X, box_, 5.0),
            None,
            "a box past `far` was admitted"
        );
        assert_eq!(
            ray_meets_box(Vec3::new(10.0, 0.0, 0.0), Vec3::X, box_, 100.0),
            None,
            "a box behind the ray was admitted"
        );
    }

    fn sphere_volume() -> (Volume, Vec3, f32) {
        let centre = Vec3::splat(64.0);
        let radius = 20.0;
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(centre, radius);
        (volume, centre, radius)
    }

    #[test]
    fn hits_a_sphere_where_geometry_says_it_should() {
        let (volume, centre, radius) = sphere_volume();
        let origin = centre - Vec3::X * 200.0;
        let hit = raycast(&volume, origin, Vec3::X, 1000.0).expect("ray should hit the sphere");

        let expected = centre.x - radius - origin.x;
        assert!(
            (hit.distance - expected).abs() < 0.5,
            "hit at {} but geometry says {expected}",
            hit.distance
        );
        // The normal on the minus X side of a sphere points along minus X.
        assert!(hit.normal.dot(-Vec3::X) > 0.95, "normal was {:?}", hit.normal);
    }

    #[test]
    fn misses_when_the_ray_passes_by() {
        let (volume, centre, radius) = sphere_volume();
        let origin = centre - Vec3::X * 200.0 + Vec3::Y * (radius * 3.0);
        assert!(raycast(&volume, origin, Vec3::X, 1000.0).is_none());
    }

    #[test]
    fn respects_the_maximum_distance() {
        let (volume, centre, radius) = sphere_volume();
        let origin = centre - Vec3::X * 200.0;
        let short = 200.0 - radius - 10.0;
        assert!(raycast(&volume, origin, Vec3::X, short).is_none());
    }

    #[test]
    fn a_ray_starting_inside_reports_its_own_origin() {
        let (volume, centre, _) = sphere_volume();
        let hit = raycast(&volume, centre, Vec3::X, 1000.0).expect("inside counts as a hit");
        assert_eq!(hit.distance, 0.0);
        assert_eq!(hit.position, centre);
    }

    /// The reach the empty brick skip exists for.
    ///
    /// Without it a step was at most [`crate::brick::NARROW_BAND`] voxels, so
    /// the 512 steps there were then bounded the march at about 1536 voxels
    /// of travel and this ray -- 3540 voxels of empty space before the sphere
    /// -- ran out of steps and reported a miss. The picker backs its start up to the body's
    /// bounding box, which hides the failure for a ray aimed at the near face
    /// and does nothing for one crossing the box's own empty interior.
    #[test]
    fn a_ray_crossing_a_large_empty_region_still_finds_the_far_surface() {
        let voxel_size = 0.0565;
        let centre = Vec3::splat(200.0);
        let radius = 10.0;
        let mut volume = Volume::new(voxel_size);
        volume.seed_sphere(centre, radius);

        let origin = centre - Vec3::X * 200.0;
        assert!(
            200.0 / voxel_size > 3000.0,
            "the gap has to be past the old bound for this test to mean anything"
        );

        let hit = raycast(&volume, origin, Vec3::X, 1000.0)
            .expect("the surface is right there, 3540 voxels away");
        let expected = 200.0 - radius;
        assert!(
            (hit.distance - expected).abs() < voxel_size * 2.0,
            "hit at {} but geometry says {expected}",
            hit.distance
        );
    }

    /// The skip must not read a neighbouring brick's surface as empty.
    ///
    /// A ray sliding along the inside of a brick face is the case a back off
    /// measured along the ray gets wrong: it is far from its exit face and
    /// touching the neighbour the whole way.
    #[test]
    fn a_ray_grazing_the_face_of_an_empty_brick_still_sees_the_brick_beyond_it() {
        let voxel_size = 1.0;
        let mut volume = Volume::new(voxel_size);
        // Big enough to span many bricks, so the march is mostly skipping.
        volume.seed_sphere(Vec3::splat(256.0), 60.0);

        // Aimed just under the sphere's equator, so the ray runs close to the
        // surface for a long way before meeting it.
        for offset in [0.0_f32, 0.5, 0.9, 1.1, 5.0, 20.0, 55.0] {
            let origin = Vec3::new(0.0, 256.0 + offset, 256.0);
            let hit = raycast(&volume, origin, Vec3::X, 1000.0);
            let expected = 256.0 - (60.0_f32 * 60.0 - offset * offset).sqrt();
            let hit = hit.unwrap_or_else(|| panic!("missed the sphere at offset {offset}"));
            assert!(
                (hit.distance - expected).abs() < 2.0,
                "at offset {offset} hit {} but geometry says {expected}",
                hit.distance
            );
        }
    }

    /// The skip is an optimisation, so it has to agree with the march it
    /// replaces everywhere, not only where it was aimed.
    #[test]
    fn skipping_empty_bricks_finds_the_same_surface_as_crawling_through_them() {
        let (volume, centre, radius) = sphere_volume();
        for (dy, dz) in [(0.0, 0.0), (5.0, -3.0), (-12.0, 8.0), (19.0, 0.0), (0.0, -19.5)] {
            let origin = centre - Vec3::X * 300.0 + Vec3::new(0.0, dy, dz);
            let hit = raycast(&volume, origin, Vec3::X, 1000.0)
                .unwrap_or_else(|| panic!("missed at {dy},{dz}"));
            let sideways = (dy * dy + dz * dz).sqrt();
            let expected = 300.0 - (radius * radius - sideways * sideways).sqrt();
            assert!(
                (hit.distance - expected).abs() < 1.0,
                "at {dy},{dz} hit {} but geometry says {expected}",
                hit.distance
            );
        }
    }

    /// Two balls in a row: the march must report the first as a complete span
    /// and the second as the surface behind it.
    ///
    /// This is the measurement the depth cap is placed from, so getting the
    /// second number wrong is what makes a cutter eat the wall behind a spur.
    #[test]
    fn a_ray_through_two_balls_reports_the_first_and_the_start_of_the_second() {
        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::new(0.0, 0.0, 0.0), 10.0);
        volume.seed_sphere(Vec3::new(0.0, 0.0, 40.0), 10.0);

        let origin = Vec3::new(0.0, 0.0, -40.0);
        let spans = aimed(&volume).solid_spans(origin, Vec3::Z, 200.0);

        let first = spans.first.expect("the ray met the near ball");
        // Enters at z = -10 and leaves at z = +10, measured from z = -40.
        assert!((first.enter - 30.0).abs() < 1.0, "entered at {}", first.enter);
        let exit = first.exit.expect("the ray left the near ball");
        assert!((exit - 50.0).abs() < 1.0, "left at {exit}");
        let next = spans.next_enter.expect("the ray met the far ball");
        // The far ball's near face is at z = 30.
        assert!((next - 70.0).abs() < 1.0, "the next surface was reported at {next}");
    }

    /// One ball is one span and nothing behind it, which is what tells the
    /// depth rule there is nothing to spare and the cut may go through.
    #[test]
    fn a_ray_through_one_ball_reports_no_surface_behind_it() {
        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::ZERO, 10.0);

        let spans = aimed(&volume).solid_spans(Vec3::new(0.0, 0.0, -40.0), Vec3::Z, 200.0);
        assert!(spans.first.is_some(), "the ray missed the ball");
        assert_eq!(spans.next_enter, None, "a lone ball reported something behind it");
    }

    /// A ray that misses reports nothing at all, rather than a span of zero
    /// length that a cap could be placed from.
    #[test]
    fn a_ray_that_misses_reports_nothing() {
        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::ZERO, 10.0);

        let spans = aimed(&volume).solid_spans(Vec3::new(50.0, 0.0, -40.0), Vec3::Z, 200.0);
        assert_eq!(spans, SolidSpans::default());
    }

    /// A ray that starts inside contributes nothing, deliberately: it has no
    /// entry, and a cap placed from a fabricated one sits at a depth measured
    /// from a surface the ray never crossed.
    #[test]
    fn a_ray_that_starts_inside_reports_no_span() {
        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::ZERO, 10.0);

        let spans = aimed(&volume).solid_spans(Vec3::ZERO, Vec3::Z, 200.0);
        assert_eq!(spans.first, None, "a ray starting inside invented an entry");
    }

    /// A body 400 voxels across is entered and left where it is.
    #[test]
    fn a_ray_crosses_a_wide_body() {
        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::ZERO, 100.0);

        let spans = aimed(&volume).solid_spans(Vec3::new(0.0, 0.0, -200.0), Vec3::Z, 600.0);
        let first = spans.first.expect("the march did not reach a 200 mm ball");
        let exit = first.exit.expect("the march did not cross a 200 mm ball");
        assert!((exit - first.enter - 200.0).abs() < 2.0, "span was {first:?}");
    }

    /// A rod of `length` along z from the origin, `radius` round.
    fn rod(voxel_size: f32, radius: f32, length: f32) -> Volume {
        let middle = Vec3::Z * (length / 2.0);
        let on = Placed::on(Form::Cylinder, middle, Vec3::Z, Vec3::Y, radius, 0.0);
        let rod = Placed { deep: length / 2.0 / radius, ..on.expect("a rod") };
        crate::solid::body(voxel_size, &[&rod])
    }

    /// **A rod deeper than the old march went is entered and left** (issue
    /// 608): 1800 voxels end on and 8 across, so that every brick of it
    /// holds detail and none is crossed in one step. The march was 512
    /// steps of at most 3 voxels, and this rod had no span at all.
    #[test]
    fn a_rod_seen_end_on_is_entered_and_left_however_deep() {
        let rod = rod(1.0, 4.0, 1800.0);
        let origin = Vec3::Z * -50.0;
        let spans = aimed(&rod).solid_spans(origin, Vec3::Z, 4000.0);
        let first = spans.first.expect("the rod is not seen");
        assert!((first.enter - 50.0).abs() < 1.0, "entered at {}", first.enter);
        let exit = first.exit.expect("the rod has no far end");
        assert!((exit - 1850.0).abs() < 1.0, "left at {exit}");
        assert_eq!(spans.next_enter, None);
    }

    /// A body solid to its brick's last voxel, with no brick past it, has its
    /// surface past the box of its bricks, and is met there.
    #[test]
    fn a_body_filled_to_its_brick_s_face_is_met_past_it() {
        let mut volume = Volume::new(1.0);
        volume.edit_box(Vec3::ZERO, Vec3::splat(31.0), |_, _| crate::brick::INSIDE);
        let body = RayBody::of(&volume).expect("a brick");
        let (_, high) = body.bounds();
        // Along the face, a fifth of a voxel past the box.
        let origin = Vec3::new(high.x + 0.2, 16.0, -20.0);
        let along = raycast(&volume, origin, Vec3::Z, 100.0).expect("the surface is past the box");
        let first = body.first_crossing(origin, Vec3::Z, 100.0).expect("begun at the box");
        assert!((first - along.distance).abs() < 0.01, "{first} for {}", along.distance);
        assert!(body.hit(origin, Vec3::Z, 100.0).is_some());
        // And by a ray that ends just past it, as the pick's does at the
        // nearest hit of the bodies before.
        let ends = along.distance + 0.05;
        assert!(body.hit(origin, Vec3::Z, ends).is_some(), "the last step was not taken");
    }

    /// A ray still in solid at the end of its march has its surface where it
    /// went in, and no made-up far side.
    #[test]
    fn a_ray_that_ends_in_solid_keeps_the_surface_it_entered() {
        let (volume, centre, radius) = sphere_volume();
        let origin = centre - Vec3::X * 200.0;
        let spans = aimed(&volume).solid_spans(origin, Vec3::X, 200.0);
        let first = spans.first.expect("the ray went in");
        assert!((first.enter - (200.0 - radius)).abs() < 1.0, "entered at {}", first.enter);
        assert_eq!((first.exit, spans.next_enter), (None, None));
        assert_eq!(aimed(&volume).first_crossing(origin, Vec3::X, 200.0), Some(first.enter));
    }

    /// **A ray that skims a wall finds what stands at the end of it**: a tenth
    /// of a voxel off a wall 600 voxels long, where a step is the least there
    /// is. 512 steps gave up a fifth of the way along.
    #[test]
    fn a_ray_that_skims_a_wall_finds_what_is_at_its_end() {
        let mut volume = Volume::new(1.0);
        volume.edit_voxels(IVec3::new(-3, -3, -3), IVec3::new(603, 20, 3), |_, at, _| {
            let wall = at.y;
            let end = 600.0 - at.x;
            wall.min(end).clamp(crate::INSIDE, crate::OUTSIDE)
        });
        let origin = Vec3::new(2.0, 0.1, 0.0);
        let enter =
            aimed(&volume).first_crossing(origin, Vec3::X, 1000.0).expect("the end is not seen");
        assert!((enter - 598.0).abs() < 0.5, "the end was met at {enter}");
    }

    /// A body of two shells, a ball hollowed out: the first run is the near
    /// wall, and the surface behind it the inside of the far one. From the
    /// hollow the far wall is the first run.
    #[test]
    fn a_hollow_body_is_its_near_wall_and_then_its_far_one() {
        let mut volume = Volume::new(0.5);
        volume.seed_sphere(Vec3::ZERO, 20.0);
        let most = IVec3::splat(48);
        volume.edit_voxels(-most, most, |_, at, value| {
            value.max((16.0 - at.length()) / 0.5).clamp(crate::INSIDE, crate::OUTSIDE)
        });
        let near = |found: f32, wanted: f32| (found - wanted).abs() < 0.5;
        let spans = aimed(&volume).solid_spans(Vec3::Z * -60.0, Vec3::Z, 200.0);
        let first = spans.first.expect("the near wall");
        assert!(
            near(first.enter, 40.0) && first.exit.is_some_and(|at| near(at, 44.0)),
            "{first:?}"
        );
        assert!(spans.next_enter.is_some_and(|at| near(at, 76.0)), "{spans:?}");
        let within = aimed(&volume).solid_spans(Vec3::ZERO, Vec3::Z, 200.0);
        let first = within.first.expect("the wall round the hollow");
        assert!(
            near(first.enter, 16.0) && first.exit.is_some_and(|at| near(at, 20.0)),
            "{first:?}"
        );
    }

    /// A sheet 2 voxels thick is met on its edge and on its face.
    #[test]
    fn a_thin_sheet_is_met_edge_on_and_face_on() {
        let mut volume = Volume::new(0.5);
        volume.edit_voxels(IVec3::new(-46, -8, -46), IVec3::new(46, 8, 46), |_, at, _| {
            let sheet = (at.y.abs() - 0.5).max(at.x.abs() - 20.0).max(at.z.abs() - 20.0);
            (sheet / 0.5).clamp(crate::INSIDE, crate::OUTSIDE)
        });
        for (from, towards, enter, thick) in
            [(Vec3::Z * -50.0, Vec3::Z, 30.0, 40.0), (Vec3::Y * -50.0, Vec3::Y, 49.5, 1.0)]
        {
            let first = aimed(&volume).solid_spans(from, towards, 200.0).first.expect("the sheet");
            let exit = first.exit.expect("its far side");
            assert!((first.enter - enter).abs() < 0.3, "{towards}: {first:?}");
            assert!((exit - first.enter - thick).abs() < 0.3, "{towards}: {first:?}");
        }
    }

    /// Rays cast through one sampler the caller keeps, as the ring casts
    /// them, find what each finds through a sampler of its own, to the bit:
    /// what the sampler keeps from one ray is no answer for the next. And
    /// each finds what a march by the volume's own reads finds.
    #[test]
    fn rays_through_one_sampler_find_what_rays_alone_find() {
        let (volume, centre, radius) = sphere_volume();
        let mut kept = volume.sampler();
        let mut hits = 0;
        for step in 0..400 {
            let turn = step as f32 * 0.37;
            let towards = Vec3::new(turn.cos(), (turn * 0.61).sin(), turn.sin()).normalize();
            // From outside, from inside, and grazing past the surface.
            let offset = [3.0, 0.5, 1.02][step % 3];
            let origin = centre + towards * radius * offset;
            let direction = (-towards + Vec3::new(0.0, 0.3, 0.1) * (step % 5) as f32).normalize();
            let alone = raycast(&volume, origin, direction, 200.0);
            let through = raycast_with(&mut kept, origin, direction, 200.0);
            let bits = |hit: Option<Hit>| {
                hit.map(|hit| {
                    (
                        hit.position.to_array().map(f32::to_bits),
                        hit.normal.to_array().map(f32::to_bits),
                        hit.distance.to_bits(),
                    )
                })
            };
            assert_eq!(bits(alone), bits(through), "ray {step}");
            hits += usize::from(alone.is_some());
            if let Some(hit) = alone {
                // The volume's own read at the hit agrees with the march's.
                assert_eq!(volume.gradient_world(hit.position), hit.normal);
            }
        }
        assert!(hits > 100, "only {hits} of the rays met the ball");
    }

    /// Two balls in a row with a gap between them, built once.
    fn two_balls_in_a_row() -> &'static (Volume, [(Vec3, f32); 2]) {
        static BUILT: std::sync::OnceLock<(Volume, [(Vec3, f32); 2])> = std::sync::OnceLock::new();
        BUILT.get_or_init(|| {
            let balls = [(Vec3::new(40.0, 64.0, 64.0), 14.0), (Vec3::new(90.0, 64.0, 64.0), 18.0)];
            let mut volume = Volume::new(1.0);
            for (centre, radius) in balls {
                volume.seed_sphere(centre, radius);
            }
            (volume, balls)
        })
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(512))]

        /// [`RayBody::first_crossing`] is the `enter` of the first span of
        /// [`RayBody::solid_spans`] to the bit, and there where that is, from
        /// anywhere round two balls; and a ray from inside the solid crosses
        /// into nothing.
        #[test]
        fn the_first_crossing_is_where_the_first_span_enters(
            origin in proptest::array::uniform3(crate::testing::float_in(-20.0..150.0)),
            towards in proptest::array::uniform3(crate::testing::float_in(-1.0..1.0)),
        ) {
            let (volume, balls) = two_balls_in_a_row();
            let origin = Vec3::from_array(origin);
            let towards = Vec3::from_array(towards);
            proptest::prop_assume!(towards.length() > 0.1);
            let direction = towards.normalize();
            let within = balls.iter().any(|(centre, radius)| origin.distance(*centre) < radius - 1.0);
            let spans = aimed(volume).solid_spans(origin, direction, 400.0);
            let crossing = aimed(volume).first_crossing(origin, direction, 400.0);
            if within {
                proptest::prop_assert_eq!(crossing, None, "a ray from inside crossed into solid");
            }
            let enter = spans.first.map(|first| first.enter.to_bits());
            proptest::prop_assert_eq!(crossing.map(f32::to_bits), enter);
        }
    }
}
