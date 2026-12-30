// SPDX-License-Identifier: AGPL-3.0-only

//! Revolve: a profile drawn beside an axis, spun round it into a solid.
//!
//! The profile is a line of points `(across, along)` in millimetres: how far
//! from the axis, and how far along it. It is open or closed.
//!
//! # An open profile
//!
//! Which side of the axis a point is on does not matter, only how far, so a
//! squiggle drawn either side, or across the axis, spins into the same thing
//! as its fold onto one side.
//!
//! The solid's meridian section is the region the profile bounds together
//! with its mirror image: the profile, a flat cap across the axis at its last
//! point, the profile mirrored and walked back, and a cap at its first. That
//! closed outline is symmetric about the axis, so a point at distance `r`
//! from the axis and `h` along it is as far from the solid as `(r, h)` is from
//! the outline, exactly: the nearest point of a solid of revolution lies in
//! the same half plane. Inside and outside is the even-odd rule, so a profile
//! that crosses itself still gives a solid.
//!
//! # A closed profile: a ring
//!
//! A closed profile is spun as it is drawn, with no caps to the axis: a
//! circle beside the axis spins into a torus. It is folded onto one side, but
//! it may not cross the axis: one with points more than half a voxel either
//! side is refused ([`RevolveError::CrossesAxis`]), since its fold would be
//! a shape nobody drew. A point within half a voxel of the axis is put on it,
//! and an edge with both ends on the axis is not surface: it is the inside of
//! the solid, so a loop with a side on the axis, or within half a voxel of
//! it, spins into a solid with no hole down its middle. Half a voxel is the
//! floor: a loop a little further off spins round a hole a voxel or two
//! wide, so a caller drawing by hand puts points within a reach of its own
//! on the axis first (the application's is four pixels on the glass). The
//! distance is the same exact one as an open
//! profile's, to the ring's own edges in the half plane `r >= 0`, and the
//! inside is the even-odd rule, so a loop that crosses itself still gives a
//! solid. A line of either kind whose section is nowhere half a voxel deep is
//! refused as [`RevolveError::TooThin`], wherever on the grid it is drawn.
//!
//! # What it costs
//!
//! The outline's distance is worked out once on a grid of half a voxel in
//! `(r, h)` (a [`crate::outline`] table) and read bilinearly per voxel, so the
//! cost per voxel does not grow with the number of points drawn. The table
//! asks a tree over the outline's edges ([`EdgeTree`]) which is nearest, and
//! only near the outline: further off than [`TABLE_REACH`] every voxel
//! saturates, and the table holds that and a sign. A brick is classed by the
//! tree too, and one the surface runs through is filled in blocks of four
//! voxels a side, each written whole when the table at its middle shows that
//! all of it saturates. What is left is the surface: `docs/PERFORMANCE.md`.
//!
//! # Not done
//!
//! * **A profile is one line.** Holes, a second line inside the first, are
//!   not.
//! * **Not smoothed.** The points are used as given; a caller thins them.

use glam::{Vec2, Vec3};
use rayon::prelude::*;

use crate::brick::{BRICK_DIM, Brick, BrickCoord, INSIDE, NARROW_BAND, OUTSIDE, brick_index};
use crate::outline::{EdgeTree, Table};
use crate::progress::{Progress, Steps, Stretch};
use crate::shell::{settled, voxel_of};
use crate::tally::{self, Grid, Part};
use crate::volume::Volume;

/// Moved to [`crate::outline`], where the sweep cutter reads it too.
pub use crate::outline::thinned;

/// Voxels along a side of the blocks a brick is filled in.
const BLOCK: usize = 4;

/// The size of the table's value at a block's middle, in voxels, from which
/// every voxel of the block saturates: the band, half a block's diagonal, and
/// 0.36 of a voxel at each for the table, which reads the distance between
/// grid points half a voxel apart.
const SATURATED: f32 = NARROW_BAND + 0.5 * (BLOCK - 1) as f32 * 1.7321 + 0.72;

/// How far from the outline, in voxels, the table's distance is worked out.
/// A read between a held grid point and one that is not is less than the
/// reach by no more than the way between them, 0.71 of a voxel, and that is
/// still [`SATURATED`].
const TABLE_REACH: f32 = SATURATED + 0.72;

/// A revolve: the axis, as a point on it and its direction, and the profile.
#[derive(Debug, Clone, PartialEq)]
pub struct Revolve {
    pub origin: Vec3,
    pub axis: Vec3,
    /// `(across, along)` in millimetres from `origin`.
    pub profile: Vec<Vec2>,
    /// Whether the profile is a closed loop, spun as a ring, or an open line,
    /// folded onto one side and closed to the axis. See the module's words.
    pub closed: bool,
}

/// Why nothing was made.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RevolveError {
    /// Fewer than two points, or three for a closed profile.
    TooShort,
    /// Every point is within a voxel of the axis, or the section is nowhere
    /// half a voxel deep.
    TooThin,
    /// A closed profile with points more than half a voxel either side of
    /// the axis.
    CrossesAxis,
}

impl std::fmt::Display for RevolveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RevolveError::TooShort => write!(f, "draw a line beside the axis"),
            RevolveError::TooThin => {
                write!(f, "the line is too thin, or too close to the axis, to make a solid")
            }
            RevolveError::CrossesAxis => {
                write!(f, "a closed line must stay on one side of the axis")
            }
        }
    }
}

/// The closed outline of a profile's meridian section: the profile folded
/// onto one side, then mirrored and walked back.
fn outline(profile: &[Vec2]) -> Vec<Vec2> {
    let folded: Vec<Vec2> = profile.iter().map(|p| Vec2::new(p.x.abs(), p.y)).collect();
    let mirrored = folded.iter().rev().map(|p| Vec2::new(-p.x, p.y));
    folded.iter().copied().chain(mirrored).collect()
}

/// A closed profile put on one side of the axis: refused if it has points
/// more than `tolerance` either side, and with every point within
/// `tolerance` of the axis put on it.
fn ring(profile: &[Vec2], tolerance: f32) -> Result<Vec<Vec2>, RevolveError> {
    let left = profile.iter().any(|p| p.x < -tolerance);
    let right = profile.iter().any(|p| p.x > tolerance);
    if left && right {
        return Err(RevolveError::CrossesAxis);
    }
    Ok(profile
        .iter()
        .map(|p| Vec2::new(if p.x.abs() <= tolerance { 0.0 } else { p.x.abs() }, p.y))
        .collect())
}

/// The solid a revolve makes, at `voxel_size`, every brick marked dirty.
///
/// For a caller that has nothing to do until it is done. One that has does the
/// two halves of it: [`spinning`], which says what is refused, and then
/// [`Spinning::spun`] on another thread.
#[contracts::debug_requires(voxel_size > 0.0 && voxel_size.is_finite())]
#[contracts::debug_requires(how.origin.is_finite() && how.axis.is_finite())]
#[contracts::debug_requires(how.profile.iter().all(|p| p.is_finite()))]
pub fn revolve(voxel_size: f32, how: &Revolve) -> Result<Volume, RevolveError> {
    let spinning = spinning(voxel_size, how)?;
    Ok(spinning.spun(Progress::default().whole()).expect("nobody stopped it"))
}

/// A revolve that will make a solid, and what its voxels are read from.
pub struct Spinning {
    voxel_size: f32,
    origin: Vec3,
    axis: Vec3,
    /// The meridian section: how far it reaches from the axis, and from where
    /// to where along it.
    section: EdgeTree,
    reach: f32,
    along: (f32, f32),
    table: Table,
}

/// What a revolve would be made from, or why it makes nothing: short beside
/// the making of it.
#[contracts::debug_requires(voxel_size > 0.0 && voxel_size.is_finite())]
pub fn spinning(voxel_size: f32, how: &Revolve) -> Result<Spinning, RevolveError> {
    if how.closed {
        if how.profile.len() < 3 {
            return Err(RevolveError::TooShort);
        }
        let ring = ring(&how.profile, voxel_size * 0.5)?;
        return section_of(voxel_size, how, EdgeTree::beside_axis(ring));
    }
    if how.profile.len() < 2 {
        return Err(RevolveError::TooShort);
    }
    section_of(voxel_size, how, EdgeTree::new(outline(&how.profile)))
}

/// The meridian section `section` bounds, to be spun about `how`'s axis.
/// Refused when it is nowhere half a voxel deep: of less than a voxel's width
/// everywhere, it would spin into a hairline or a sheet. That is asked of the
/// outline, so it does not go by where the line lies on the grid (issue 409).
fn section_of(voxel_size: f32, how: &Revolve, section: EdgeTree) -> Result<Spinning, RevolveError> {
    let polygon = section.points();
    let axis = how.axis.try_normalize().unwrap_or(Vec3::Y);
    let reach = polygon.iter().fold(0.0f32, |most, p| most.max(p.x.abs()));
    let low_h = polygon.iter().fold(f32::INFINITY, |least, p| least.min(p.y));
    let high_h = polygon.iter().fold(f32::NEG_INFINITY, |most, p| most.max(p.y));
    if reach < voxel_size {
        return Err(RevolveError::TooThin);
    }
    let margin = margin(voxel_size);
    let table = Table::new(
        &section,
        Vec2::new(0.0, low_h - margin),
        Vec2::new(reach + margin, high_h + margin),
        voxel_size * 0.5,
        TABLE_REACH * voxel_size,
    );
    if !table.has_room_for(&section, 0.5 * voxel_size) {
        return Err(RevolveError::TooThin);
    }
    let along = (low_h, high_h);
    Ok(Spinning { voxel_size, origin: how.origin, axis, section, reach, along, table })
}

/// How far round the section, in millimetres, voxels are not all outside.
fn margin(voxel_size: f32) -> f32 {
    NARROW_BAND * voxel_size + 2.0 * voxel_size
}

impl Spinning {
    /// The solid, every brick marked dirty, saying in `telling` how far it is.
    /// `None` if it was stopped. There are always voxels of it: those beside
    /// the section's own points are in the band.
    #[contracts::debug_ensures(telling.is_over())]
    #[contracts::debug_ensures(ret.as_ref().is_none_or(|made| made.brick_count() > 0
        && made.voxel_size() == self.voxel_size))]
    pub fn spun(&self, telling: Stretch<'_>) -> Option<Volume> {
        let Self { voxel_size, origin: from, axis, ref section, reach, along, ref table } = *self;
        let (low_h, high_h) = along;
        let band = NARROW_BAND * voxel_size;
        let margin = margin(voxel_size);
        // Where a point is in the half plane: how far from the axis, and along it.
        let place = |world: Vec3| {
            let q = world - from;
            let h = q.dot(axis);
            Vec2::new((q - h * axis).length(), h)
        };

        // The box round a cylinder of radius `reach + margin` along the axis.
        let middle = from + axis * (low_h + high_h) * 0.5;
        let half_length = (high_h - low_h) * 0.5 + margin;
        let radius = reach + margin;
        let extent = Vec3::new(
            radius * (1.0 - axis.x * axis.x).max(0.0).sqrt() + half_length * axis.x.abs(),
            radius * (1.0 - axis.y * axis.y).max(0.0).sqrt() + half_length * axis.y.abs(),
            radius * (1.0 - axis.z * axis.z).max(0.0).sqrt() + half_length * axis.z.abs(),
        );
        let first = BrickCoord::containing(((middle - extent) / voxel_size).floor().as_ivec3()).0;
        let last = BrickCoord::containing(((middle + extent) / voxel_size).ceil().as_ivec3()).0;
        let mut coords = Vec::new();
        for z in first.z..=last.z {
            for y in first.y..=last.y {
                for x in first.x..=last.x {
                    coords.push(BrickCoord::new(x, y, z));
                }
            }
        }
        let half_diagonal = (BRICK_DIM as f32 * 0.5) * 3f32.sqrt() * voxel_size;
        let _visiting = tally::during(Part::Visiting(Grid::Field));
        // One more, for the bricks put together.
        let steps = Steps::new(telling, coords.len() + 1);
        let built: Vec<(BrickCoord, Brick)> = coords
            .par_iter()
            .filter(|_| steps.goes_on())
            .inspect(|_| steps.step(1))
            .filter_map(|&coord| {
                let origin = coord.origin();
                let centre =
                    (origin.as_vec3() + Vec3::splat((BRICK_DIM as f32 - 1.0) * 0.5)) * voxel_size;
                let middle = section.signed_distance(place(centre));
                // A distance changes no faster than the point does; the table's
                // error, under half a voxel, is in the slack.
                if middle - half_diagonal >= band + voxel_size {
                    return None;
                }
                if middle + half_diagonal <= -band - voxel_size {
                    return Some((coord, Brick::Uniform(INSIDE)));
                }
                let mut brick = Brick::dense_filled(OUTSIDE);
                let data = brick.make_dense();
                for z in (0..BRICK_DIM).step_by(BLOCK) {
                    for y in (0..BRICK_DIM).step_by(BLOCK) {
                        for x in (0..BRICK_DIM).step_by(BLOCK) {
                            fill_block(data, origin, [x, y, z], voxel_size, |world| {
                                table.at(place(world))
                            });
                        }
                    }
                }
                settled(brick).map(|brick| (coord, brick))
            })
            .collect();
        if !steps.goes_on() {
            return None;
        }
        let mut volume = Volume::new(voxel_size);
        for (coord, brick) in built {
            volume.insert_brick(coord, brick);
        }
        volume.mark_everything_dirty();
        steps.step(1);
        Some(volume)
    }
}

/// The voxels of one block of the brick at `origin`, its first at `first`,
/// from the distance in millimetres.
#[inline]
fn fill_block(
    data: &mut [f32],
    origin: glam::IVec3,
    first: [usize; 3],
    voxel_size: f32,
    distance: impl Fn(Vec3) -> f32,
) {
    let [left, low, near] = first;
    let half = 0.5 * (BLOCK - 1) as f32;
    let corner = voxel_of(origin, left, low, near).as_vec3();
    let middle = distance((corner + half) * voxel_size) / voxel_size;
    let one_side = (middle.abs() >= SATURATED).then(|| middle.clamp(INSIDE, OUTSIDE));
    for z in near..near + BLOCK {
        for y in low..low + BLOCK {
            let row = &mut data[brick_index(left, y, z)..][..BLOCK];
            if let Some(value) = one_side {
                row.fill(value);
                continue;
            }
            for (x, voxel) in row.iter_mut().enumerate() {
                let at = voxel_of(origin, left + x, y, z).as_vec3() * voxel_size;
                *voxel = (distance(at) / voxel_size).clamp(INSIDE, OUTSIDE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::{contains, crosses, edges, segment_distance_squared, signed_distance};
    use proptest::prelude::*;
    use proptest::test_runner::TestCaseResult;

    fn solid(volume: &Volume, at: Vec3) -> bool {
        volume.sample_world(at) < 0.0
    }

    #[test]
    fn a_line_beside_the_axis_spins_into_a_cylinder() {
        let how = Revolve {
            origin: Vec3::ZERO,
            axis: Vec3::Y,
            profile: vec![Vec2::new(5.0, -5.0), Vec2::new(5.0, 5.0)],
            closed: false,
        };
        let volume = revolve(0.25, &how).expect("a solid");
        assert!(solid(&volume, Vec3::new(4.7, 0.0, 0.0)));
        assert!(!solid(&volume, Vec3::new(5.3, 0.0, 0.0)));
        assert!(solid(&volume, Vec3::new(0.0, 0.0, -4.7)), "all the way round");
        assert!(solid(&volume, Vec3::new(0.0, 4.7, 0.0)), "the cap");
        assert!(!solid(&volume, Vec3::new(0.0, 5.3, 0.0)), "and no further");
        assert!(solid(&volume, Vec3::new(0.1, 0.0, 0.0)), "solid on the axis");
        assert_eq!(volume.sample_world(Vec3::ZERO), INSIDE, "deep inside is saturated");
    }

    #[test]
    fn either_side_of_the_axis_is_the_same_solid() {
        let right = Revolve {
            origin: Vec3::new(1.0, 2.0, 3.0),
            axis: Vec3::new(0.0, 1.0, 1.0),
            profile: vec![Vec2::new(2.0, -4.0), Vec2::new(4.0, 0.0), Vec2::new(1.0, 4.0)],
            closed: false,
        };
        let mut left = right.clone();
        for point in &mut left.profile {
            point.x = -point.x;
        }
        let one = revolve(0.25, &right).expect("a solid");
        let other = revolve(0.25, &left).expect("a solid");
        for coord in one.brick_coords() {
            let corner = coord.origin();
            assert_eq!(one.sample_voxel(corner), other.sample_voxel(corner));
        }
    }

    /// A stop is heard before the next brick, and gives nothing half made.
    #[test]
    fn a_stop_is_heard_between_two_bricks() {
        let how = Revolve {
            origin: Vec3::ZERO,
            axis: Vec3::Y,
            profile: vec![Vec2::new(20.0, -20.0), Vec2::new(20.0, 20.0)],
            closed: false,
        };
        let spinning = spinning(0.25, &how).expect("a solid");
        for at in [1, 300, 600, 900] {
            let progress = Progress::that_stops_at(at);
            assert!(spinning.spun(progress.whole()).is_none(), "at {at}");
            // Those begun on the other cores are told.
            assert!(progress.thousandths() <= at + 100, "on to {}", progress.thousandths());
        }
    }

    #[test]
    fn a_half_circle_spins_into_a_ball() {
        let profile: Vec<Vec2> = (0..=64)
            .map(|step| {
                let angle = std::f32::consts::PI * (step as f32 / 64.0 - 0.5);
                Vec2::new(6.0 * angle.cos(), 6.0 * angle.sin())
            })
            .collect();
        let how = Revolve { origin: Vec3::ZERO, axis: Vec3::Y, profile, closed: false };
        let volume = revolve(0.25, &how).expect("a solid");
        for direction in [Vec3::X, Vec3::Y, -Vec3::Y, Vec3::new(1.0, 1.0, 1.0).normalize()] {
            assert!(solid(&volume, direction * 5.7), "inside along {direction}");
            assert!(!solid(&volume, direction * 6.3), "outside along {direction}");
        }
    }

    #[test]
    fn too_little_is_refused() {
        let point =
            Revolve { origin: Vec3::ZERO, axis: Vec3::Y, profile: vec![Vec2::ONE], closed: false };
        assert_eq!(revolve(0.25, &point).err(), Some(RevolveError::TooShort));
        let on_axis = Revolve { profile: vec![Vec2::new(0.1, 0.0), Vec2::new(-0.1, 5.0)], ..point };
        assert_eq!(revolve(0.25, &on_axis).err(), Some(RevolveError::TooThin));
    }

    /// Every voxel of a revolve, bits and place, folded into one number.
    fn fingerprint(volume: &Volume) -> u64 {
        let mut coords: Vec<BrickCoord> = volume.brick_coords().collect();
        coords.sort();
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut mix = |word: u32| {
            for byte in word.to_le_bytes() {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
            }
        };
        for coord in coords {
            let origin = coord.origin();
            for value in [origin.x, origin.y, origin.z] {
                mix(value as u32);
            }
            for z in 0..BRICK_DIM as i32 {
                for y in 0..BRICK_DIM as i32 {
                    for x in 0..BRICK_DIM as i32 {
                        mix(volume.sample_voxel(origin + glam::IVec3::new(x, y, z)).to_bits());
                    }
                }
            }
        }
        hash
    }

    /// **The revolve makes the field it made before its outline moved to
    /// `outline.rs`, to the bit.** The numbers were taken at `050c23e`, before
    /// the move, from three profiles with no sine or cosine in them, so that
    /// they do not hang on a platform's maths library: a straight line on an
    /// oblique axis, a zigzag that crosses itself and the axis, and a stepped
    /// vase of many points.
    #[test]
    fn the_revolve_makes_the_field_it_made_before_the_outline_moved() {
        let line = Revolve {
            origin: Vec3::new(1.5, -2.0, 0.75),
            axis: Vec3::new(0.3, 1.0, -0.2),
            profile: vec![Vec2::new(4.0, -5.0), Vec2::new(4.5, 5.0)],
            closed: false,
        };
        let zigzag = Revolve {
            origin: Vec3::ZERO,
            axis: Vec3::Z,
            profile: vec![
                Vec2::new(-3.0, -4.0),
                Vec2::new(5.0, -1.0),
                Vec2::new(-2.0, 2.0),
                Vec2::new(4.0, 4.5),
                Vec2::new(1.0, -3.0),
            ],
            closed: false,
        };
        let vase = Revolve {
            origin: Vec3::new(-1.0, 0.5, 2.0),
            axis: Vec3::Y,
            profile: (0..=40)
                .map(|step| {
                    let h = step as f32 * 0.3 - 6.0;
                    let r = 2.0 + (step % 7) as f32 * 0.45 + (step / 10) as f32 * 0.25;
                    Vec2::new(r, h)
                })
                .collect(),
            closed: false,
        };
        let got: Vec<u64> = [line, zigzag, vase]
            .iter()
            .map(|how| fingerprint(&revolve(0.25, how).expect("a solid")))
            .collect();
        assert_eq!(
            got,
            vec![4758542585010522101, 1519075132216448693, 10839674257941381158],
            "the revolve's field moved"
        );
    }

    /// Signed distance from `p`, with `p.x >= 0`, to the surface a ring makes,
    /// by a walk over every edge: one with both ends on the axis is inside the
    /// solid and is left out.
    fn ring_distance(ring: &[Vec2], p: Vec2) -> f32 {
        let mut nearest = f32::INFINITY;
        let mut inside = false;
        for (a, b) in edges(ring) {
            if a.x != 0.0 || b.x != 0.0 {
                nearest = nearest.min(segment_distance_squared(p, a, b));
            }
            inside ^= crosses(a, b, p);
        }
        if inside { -nearest.sqrt() } else { nearest.sqrt() }
    }

    /// **What the table and the blocks leave out changes no voxel.** Every
    /// voxel of a revolve, and of a brick's width round it, is what a table
    /// worked out from every edge at every grid point reads there, to the
    /// bit: a dense lumpy ring with a side on the axis, thicker than the
    /// table's reach, and a zigzag line, on a skew axis.
    #[test]
    fn a_revolve_is_the_table_of_every_edge_at_every_voxel() {
        let voxel = 0.5;
        let lumpy: Vec<Vec2> = (0..200)
            .map(|step| {
                let angle = std::f32::consts::TAU * step as f32 / 200.0;
                let radius = 6.5 + (9.0 * angle).sin();
                Vec2::new((6.0 + radius * angle.cos()).max(0.0), radius * angle.sin())
            })
            .collect();
        let zigzag =
            [(-3.0, -4.0), (9.0, -1.0), (-2.0, 2.0), (4.0, 4.5), (1.0, -3.0)].map(Vec2::from);
        for (profile, closed) in [(lumpy, true), (zigzag.to_vec(), false)] {
            let how = Revolve {
                origin: Vec3::new(1.5, -2.0, 0.75),
                axis: Vec3::new(0.3, 1.0, -0.2),
                profile,
                closed,
            };
            let made = revolve(voxel, &how).expect("a solid");
            let section = if closed {
                ring(&how.profile, voxel * 0.5).expect("one side of the axis")
            } else {
                outline(&how.profile)
            };
            let far = section.iter().fold(Vec2::ZERO, |most, p| most.max(p.abs()));
            let (low, high) = section
                .iter()
                .fold((far.y, -far.y), |(low, high), p| (low.min(p.y), high.max(p.y)));
            let margin = (NARROW_BAND + 2.0) * voxel;
            let table = Table::from_fn(
                Vec2::new(0.0, low - margin),
                Vec2::new(far.x + margin, high + margin),
                voxel * 0.5,
                |at| {
                    if closed { ring_distance(&section, at) } else { signed_distance(&section, at) }
                },
            );
            let axis = how.axis.normalize();
            let first = BrickCoord::containing((how.origin / voxel).as_ivec3() - 48).0;
            let last = BrickCoord::containing((how.origin / voxel).as_ivec3() + 48).0;
            let mut held = 0;
            for coord in (first.x..=last.x).flat_map(|x| {
                (first.y..=last.y)
                    .flat_map(move |y| (first.z..=last.z).map(move |z| BrickCoord::new(x, y, z)))
            }) {
                held += usize::from(made.brick(coord).is_some());
                for slot in 0..BRICK_DIM.pow(3) {
                    let (x, y) = (slot % BRICK_DIM, slot / BRICK_DIM % BRICK_DIM);
                    let cell = voxel_of(coord.origin(), x, y, slot / (BRICK_DIM * BRICK_DIM));
                    let q = cell.as_vec3() * voxel - how.origin;
                    let h = q.dot(axis);
                    let distance = table.at(Vec2::new((q - h * axis).length(), h));
                    let want = (distance / voxel).clamp(INSIDE, OUTSIDE);
                    let got = made.sample_voxel(cell);
                    assert_eq!(got.to_bits(), want.to_bits(), "voxel {cell}: {got}, not {want}");
                }
            }
            assert_eq!(held, made.brick_count(), "a brick lies outside what was looked at");
        }
    }

    // --- a closed profile: a ring ------------------------------------------

    /// A closed profile about the Y axis through the origin.
    fn ring_of(profile: Vec<Vec2>) -> Revolve {
        Revolve { origin: Vec3::ZERO, axis: Vec3::Y, profile, closed: true }
    }

    /// A circle of `radius` about `(across, along)`, of `count` points.
    fn circle(across: f32, along: f32, radius: f32, count: usize) -> Vec<Vec2> {
        (0..count)
            .map(|step| {
                let angle = std::f32::consts::TAU * step as f32 / count as f32;
                Vec2::new(across + radius * angle.cos(), along + radius * angle.sin())
            })
            .collect()
    }

    /// Every voxel of `one` and `other` agree within `tolerance`, over the
    /// bricks of both.
    fn same_field(one: &Volume, other: &Volume, tolerance: f32) {
        for coord in one.brick_coords().chain(other.brick_coords()) {
            let origin = coord.origin();
            for z in 0..BRICK_DIM as i32 {
                for y in 0..BRICK_DIM as i32 {
                    for x in 0..BRICK_DIM as i32 {
                        let voxel = origin + glam::IVec3::new(x, y, z);
                        let (a, b) = (one.sample_voxel(voxel), other.sample_voxel(voxel));
                        assert!((a - b).abs() <= tolerance, "{a} and {b} at voxel {voxel}");
                    }
                }
            }
        }
    }

    /// The sign in the tube and in the hole: a circle beside the axis spins
    /// into a torus, solid round the circle and open down the middle.
    #[test]
    fn a_circle_beside_the_axis_spins_into_a_torus() {
        let volume = revolve(0.25, &ring_of(circle(6.0, 0.0, 2.0, 64))).expect("a solid");
        assert!(solid(&volume, Vec3::new(6.0, 0.0, 0.0)), "the tube");
        assert!(solid(&volume, Vec3::new(0.0, 0.0, -6.0)), "all the way round");
        assert!(solid(&volume, Vec3::new(7.7, 0.0, 0.0)));
        assert!(!solid(&volume, Vec3::new(8.3, 0.0, 0.0)));
        assert!(solid(&volume, Vec3::new(4.3, 0.0, 0.0)));
        assert!(!solid(&volume, Vec3::new(3.7, 0.0, 0.0)));
        assert!(solid(&volume, Vec3::new(6.0, 1.7, 0.0)));
        assert!(!solid(&volume, Vec3::new(6.0, 2.3, 0.0)));
        assert!(!solid(&volume, Vec3::ZERO), "the hole");
        assert_eq!(volume.sample_world(Vec3::ZERO), OUTSIDE, "the hole is not a near miss");
        assert!(!solid(&volume, Vec3::new(0.0, 2.5, 0.0)), "no cap over the hole");
    }

    #[test]
    fn either_winding_is_the_same_ring() {
        let profile = vec![
            Vec2::new(3.0, -4.0),
            Vec2::new(7.0, -3.0),
            Vec2::new(5.0, 0.5),
            Vec2::new(8.0, 4.0),
            Vec2::new(2.5, 3.0),
        ];
        let mut backward = profile.clone();
        backward.reverse();
        let one = revolve(0.25, &ring_of(profile)).expect("a solid");
        let other = revolve(0.25, &ring_of(backward)).expect("a solid");
        same_field(&one, &other, 1e-4);
    }

    /// A loop with a side on the axis spins into a solid with no hairline
    /// down its middle: a rectangle with one side on the axis is the
    /// cylinder the open line of its far side makes, and so it is with that
    /// side within half a voxel of the axis, and no further: past that it
    /// is a hole, and the caller's to put on the axis first.
    #[test]
    fn a_loop_against_the_axis_has_no_hole_down_its_middle() {
        let open = Revolve {
            origin: Vec3::ZERO,
            axis: Vec3::Y,
            profile: vec![Vec2::new(4.0, -5.0), Vec2::new(4.0, 5.0)],
            closed: false,
        };
        let cylinder = revolve(0.25, &open).expect("a solid");
        for near in [0.0, 0.1, -0.1] {
            let against = ring_of(vec![
                Vec2::new(near, -5.0),
                Vec2::new(4.0, -5.0),
                Vec2::new(4.0, 5.0),
                Vec2::new(-near, 5.0),
            ]);
            let volume = revolve(0.25, &against).expect("a solid");
            for h in [-4.0, 0.0, 3.0] {
                assert_eq!(volume.sample_world(Vec3::new(0.0, h, 0.0)), INSIDE, "{near} at {h}");
            }
            same_field(&cylinder, &volume, 1e-4);
        }
    }

    /// **Whether a thin line is made does not go by where it is drawn**
    /// (issue 409): a strip slid along by a sixteenth of a voxel at a time,
    /// upright and slanted, is made at every place or refused at every place.
    /// Asked of the table's grid points, one of 0.3 mm was made at 4 of 8.
    #[test]
    fn a_thin_ring_is_made_or_refused_wherever_it_is_drawn() {
        let voxel = 0.25;
        for lean in [0.0f32, 0.35] {
            for (width, wanted) in [
                (0.1, false),
                (0.2, false),
                (0.23, false),
                (0.25, true),
                (0.3, true),
                (0.375, true),
            ] {
                for offset in 0..16 {
                    let slid = Vec2::splat(offset as f32 / 16.0 * voxel);
                    let (along, across) = (Vec2::from_angle(lean).perp(), Vec2::from_angle(lean));
                    let from = Vec2::new(5.0, -2.0) + slid;
                    // A hair wide of the width, for the rounding of `f32`.
                    let side = across * (width * 1.0001);
                    let strip =
                        vec![from, from + side, from + side + along * 4.0, from + along * 4.0];
                    let made = spinning(voxel, &ring_of(strip)).map(|_| true);
                    let want = if wanted { Ok(true) } else { Err(RevolveError::TooThin) };
                    assert_eq!(made, want, "{width} mm, leaning {lean}, slid {slid}");
                }
            }
        }
    }

    /// An open line that spins into a sheet of no thickness is refused as one:
    /// a line straight out from the axis, and one there and back.
    #[test]
    fn an_open_line_that_makes_no_more_than_a_sheet_is_refused() {
        let line = |profile: Vec<Vec2>| Revolve { closed: false, ..ring_of(profile) };
        let out = line(vec![Vec2::new(0.0, 1.0), Vec2::new(6.0, 1.0)]);
        assert_eq!(revolve(0.25, &out).err(), Some(RevolveError::TooThin));
        let disc = line(vec![Vec2::new(6.0, 1.0), Vec2::new(6.0, 1.3)]);
        assert!(revolve(0.25, &disc).is_ok(), "a disc over a voxel thick");
    }

    #[test]
    fn a_ring_thinner_than_a_voxel_is_refused() {
        let strip = |width: f32| {
            ring_of(vec![
                Vec2::new(5.0, -5.0),
                Vec2::new(5.0 + width, -5.0),
                Vec2::new(5.0 + width, 5.0),
                Vec2::new(5.0, 5.0),
            ])
        };
        assert_eq!(revolve(0.25, &strip(0.1)).err(), Some(RevolveError::TooThin));
        assert_eq!(revolve(0.25, &strip(0.0)).err(), Some(RevolveError::TooThin));
        let made = revolve(0.25, &strip(1.5)).expect("a wall six voxels thick");
        assert!(solid(&made, Vec3::new(5.75, 0.0, 0.0)));
        assert!(!solid(&made, Vec3::new(4.5, 0.0, 0.0)), "and hollow inside it");
        // Three points in a row enclose nothing.
        let flat = ring_of(vec![Vec2::new(3.0, 0.0), Vec2::new(5.0, 1.0), Vec2::new(7.0, 2.0)]);
        assert_eq!(revolve(0.25, &flat).err(), Some(RevolveError::TooThin));
    }

    #[test]
    fn a_closed_line_across_the_axis_is_refused_and_one_wholly_left_is_its_fold() {
        let across = ring_of(circle(0.5, 0.0, 2.0, 32));
        assert_eq!(revolve(0.25, &across).err(), Some(RevolveError::CrossesAxis));
        // More than half a voxel over is over: one point 0.2 past the axis.
        let mut touching = circle(2.0, 0.0, 2.0, 32);
        touching[16].x = -0.2;
        assert_eq!(revolve(0.25, &ring_of(touching)).err(), Some(RevolveError::CrossesAxis));

        let right = revolve(0.25, &ring_of(circle(5.0, 1.0, 2.0, 32))).expect("a solid");
        let left = revolve(0.25, &ring_of(circle(-5.0, 1.0, 2.0, 32))).expect("a solid");
        same_field(&right, &left, 1e-4);
    }

    /// A loop that crosses itself is solid where the even-odd rule says, in
    /// both lobes of a figure eight and not between them.
    #[test]
    fn a_figure_eight_is_solid_in_both_lobes() {
        let bow = ring_of(vec![
            Vec2::new(3.0, -4.0),
            Vec2::new(7.0, 4.0),
            Vec2::new(3.0, 4.0),
            Vec2::new(7.0, -4.0),
        ]);
        let volume = revolve(0.25, &bow).expect("a solid");
        assert!(solid(&volume, Vec3::new(5.0, 3.0, 0.0)), "the top lobe");
        assert!(solid(&volume, Vec3::new(0.0, -3.0, 5.0)), "the bottom lobe, round the axis");
        assert!(!solid(&volume, Vec3::new(3.5, 0.0, 0.0)), "beside the crossing");
        assert!(!solid(&volume, Vec3::new(6.5, 0.0, 0.0)), "the other side of it");
    }

    #[test]
    fn a_closed_profile_needs_three_points() {
        let two = ring_of(vec![Vec2::new(3.0, 0.0), Vec2::new(5.0, 2.0)]);
        assert_eq!(revolve(0.25, &two).err(), Some(RevolveError::TooShort));
    }

    /// The distance from a world point to the surface a ring spins into, by
    /// brute force: the ring's edges off the axis sampled, each sample swung
    /// round the axis a degree at a time. Nothing of the half plane argument
    /// the revolve stands on is in it.
    fn swung_distance(ring: &[Vec2], at: Vec3) -> f32 {
        let mut nearest = f32::INFINITY;
        for (a, b) in edges(ring) {
            if a.x == 0.0 && b.x == 0.0 {
                continue;
            }
            for step in 0..=64 {
                let q = a + (b - a) * (step as f32 / 64.0);
                for degree in 0..360 {
                    let angle = (degree as f32).to_radians();
                    let swung = Vec3::new(q.x * angle.cos(), q.y, q.x * angle.sin());
                    nearest = nearest.min(swung.distance(at));
                }
            }
        }
        nearest
    }

    /// [`a_ring_is_as_far_as_the_swung_outline_says`] for one loop round
    /// `middle`, put against the axis or not, sampled at `picks`.
    fn swung_outline_says(
        middle: (f32, f32),
        radii: &[f32],
        against: bool,
        picks: &[(f32, f32, f32)],
    ) -> TestCaseResult {
        let voxel = 0.25;
        let count = radii.len();
        let mut profile: Vec<Vec2> = radii
            .iter()
            .enumerate()
            .map(|(i, radius)| {
                let angle = std::f32::consts::TAU * i as f32 / count as f32;
                Vec2::new(middle.0 + radius * angle.cos(), middle.1 + radius * angle.sin())
            })
            .collect();
        if against {
            // Every point nearer the axis than the middle put on it.
            for p in &mut profile {
                if p.x < middle.0 {
                    p.x = 0.0;
                }
            }
        }
        let snapped = ring(&profile, voxel * 0.5).expect("one side");
        let volume = revolve(voxel, &ring_of(profile.clone())).expect("a solid");
        let reach = profile.iter().fold(0.0f32, |most, p| most.max(p.x)) + 1.0;
        for &(fr, fh, ft) in picks {
            // Squared, so that more samples fall near the axis, where a
            // ring against it is most easily wrong.
            let r = fr * fr * reach;
            let h = middle.1 - 4.0 + fh * 8.0;
            let angle = ft * std::f32::consts::TAU;
            let voxel_at = (Vec3::new(r * angle.cos(), h, r * angle.sin()) / voxel).round();
            let at = voxel_at * voxel;
            let across = Vec2::new(at.x, at.z).length();
            let sign = if contains(&snapped, Vec2::new(across, at.y)) { -1.0 } else { 1.0 };
            let truth = sign * swung_distance(&snapped, at) / voxel;
            let got = volume.sample_voxel(voxel_at.as_ivec3());
            if truth.abs() < NARROW_BAND - 1.0 {
                prop_assert!((got - truth).abs() <= 1.0, "{got} against {truth} at {at}");
            } else {
                // Beyond the band the field is saturated, or the brick
                // left out, on the side the truth says.
                prop_assert!(got.signum() == truth.signum(), "{got} against {truth} at {at}");
            }
        }
        Ok(())
    }

    /// The loop [`a_ring_is_as_far_as_the_swung_outline_says`] failed on
    /// while the revolve's ring was built, in pull request 408, as it
    /// shrank: five radii, four at the least, put against the axis. Its seed
    /// drew it from the strategy before `float_in`, which draws another from
    /// the same seed (issue 534).
    #[test]
    fn a_ring_of_four_least_radii_against_the_axis_is_as_far_as_the_swung_outline_says() {
        let picks = [
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.56086826, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (0.0, 0.0, 0.14218695),
            (0.27448887, 0.603911, 0.69299865),
            (0.34415957, 0.6652913, 0.5634614),
            (0.13172288, 0.7529229, 0.21686623),
            (0.88105625, 0.64615375, 0.32044303),
            (0.68181384, 0.404046, 0.29320425),
            (0.9574738, 0.45772195, 0.55749923),
            (0.87003684, 0.24382555, 0.68561995),
            (0.3386824, 0.8585805, 0.8974501),
            (0.39805326, 0.32263356, 0.11925499),
            (0.6570607, 0.26385322, 0.24713519),
            (0.8772708, 0.8890538, 0.35020894),
            (0.2967053, 0.68769467, 0.7531983),
        ];
        swung_outline_says((3.0, 0.0), &[0.8, 0.8, 1.9624695, 0.8, 0.8], true, &picks).unwrap();
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]
        /// **A ring is as far from a point as the point is from it.** A
        /// lumpy loop beside the axis, sometimes put against it, sampled at
        /// voxels round it, against [`swung_distance`]: within one voxel in
        /// the band (the samples are at most a tenth of a millimetre apart
        /// and a degree round; the table is half a voxel), and on the side
        /// the truth says beyond it.
        #[test]
        fn a_ring_is_as_far_as_the_swung_outline_says(
            middle in (3.0f32..6.0, -2.0f32..2.0),
            radii in prop::collection::vec(crate::testing::float_in(0.8..2.5), 5..10),
            against in any::<bool>(),
            picks in prop::collection::vec((0.0f32..1.0, 0.0f32..1.0, 0.0f32..1.0), 40),
        ) {
            swung_outline_says(middle, &radii, against, &picks)?;
        }

        /// **Any loop is as far as an independent distance says**: points in
        /// any order (so concave and self-crossing loops, of either winding),
        /// on either side, some on the axis or within the half-voxel snap of
        /// it, against a distance worked in `f64` that shares nothing with
        /// the revolve but [`contains`]: the nearest edge off the axis, signed
        /// by even and odd. Within one voxel in the band, and on the side it
        /// says beyond. From the review of pull request 408, whose own run of
        /// it found 0.199 of a voxel at worst.
        #[test]
        fn any_loop_is_as_far_as_an_independent_distance_says(
            points in prop::collection::vec((0u8..6, 0.0f32..1.0, -5.0f32..5.0), 3..10),
            left in any::<bool>(),
            around in prop::option::of((2.0f32..5.0, -1.0f32..1.0)),
            picks in prop::collection::vec((0.0f32..1.0, -6.5f32..6.5, 0.0f32..1.0), 40),
        ) {
            let voxel = 0.25f32;
            let mut profile: Vec<Vec2> = points
                .iter()
                .map(|&(kind, along, y)| {
                    let x = match kind {
                        0 => 0.0,
                        1 => -0.12 + 0.24 * along,
                        _ => 0.5 + 7.5 * along,
                    };
                    Vec2::new(if left { -x } else { x }, y)
                })
                .collect();
            if let Some((mx, my)) = around {
                // Sorted by their angle about a middle point: a star, often
                // concave, never crossing itself.
                let angle = |p: &Vec2| (p.y - my).atan2(p.x.abs() - mx);
                profile.sort_by(|a, b| angle(a).total_cmp(&angle(b)));
            }
            let Ok(volume) = revolve(voxel, &ring_of(profile.clone())) else {
                // Refused: too thin, or folded onto the axis.
                return Ok(());
            };
            let half = f64::from(voxel) * 0.5;
            let truth_ring: Vec<(f64, f64)> = profile
                .iter()
                .map(|p| {
                    let x = f64::from(p.x).abs();
                    (if x <= half { 0.0 } else { x }, f64::from(p.y))
                })
                .collect();
            let as_f32: Vec<Vec2> =
                truth_ring.iter().map(|&(x, y)| Vec2::new(x as f32, y as f32)).collect();
            let truth = |r: f64, h: f64| -> f64 {
                let mut best = f64::INFINITY;
                for i in 0..truth_ring.len() {
                    let (a, b) = (truth_ring[i], truth_ring[(i + 1) % truth_ring.len()]);
                    if a.0 == 0.0 && b.0 == 0.0 {
                        continue;
                    }
                    let (ex, ey) = (b.0 - a.0, b.1 - a.1);
                    let t = (((r - a.0) * ex + (h - a.1) * ey) / (ex * ex + ey * ey).max(1e-18))
                        .clamp(0.0, 1.0);
                    best = best.min((r - a.0 - ex * t).hypot(h - a.1 - ey * t));
                }
                if contains(&as_f32, Vec2::new(r as f32, h as f32)) { -best } else { best }
            };
            let reach = truth_ring.iter().fold(0.0f64, |most, p| most.max(p.0)) + 1.5;
            for (fr, h, ft) in picks {
                let r = f64::from(fr).powi(2) * reach;
                let angle = f64::from(ft) * std::f64::consts::TAU;
                let voxel_at = (Vec3::new((r * angle.cos()) as f32, h, (r * angle.sin()) as f32)
                    / voxel)
                    .round();
                let at = voxel_at * voxel;
                let across = f64::from(at.x).hypot(f64::from(at.z));
                let want = truth(across, f64::from(at.y)) / f64::from(voxel);
                let got = f64::from(volume.sample_voxel(voxel_at.as_ivec3()));
                if want.abs() < f64::from(NARROW_BAND - 1.0) {
                    prop_assert!((got - want).abs() <= 1.0, "{got} against {want} at {at}");
                } else {
                    prop_assert!(got.signum() == want.signum(), "{got} against {want} at {at}");
                }
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]
        #[test]
        fn the_outline_distance_is_zero_on_the_profile(
            points in prop::collection::vec((-8.0f32..8.0, -8.0f32..8.0), 2..12),
            pick in 0usize..12,
            along in 0.0f32..1.0,
        ) {
            let profile: Vec<Vec2> = points.iter().map(|(x, y)| Vec2::new(*x, *y)).collect();
            let polygon = outline(&profile);
            let i = pick % (profile.len() - 1);
            let a = Vec2::new(profile[i].x.abs(), profile[i].y);
            let b = Vec2::new(profile[i + 1].x.abs(), profile[i + 1].y);
            let on = a + (b - a) * along;
            prop_assert!(signed_distance(&polygon, on).abs() < 1e-3);
        }

        #[test]
        fn thinning_keeps_both_ends_and_the_spacing(
            points in prop::collection::vec((-8.0f32..8.0, -8.0f32..8.0), 2..40),
            spacing in crate::testing::float_in(0.1..3.0),
        ) {
            let points: Vec<Vec2> = points.iter().map(|(x, y)| Vec2::new(*x, *y)).collect();
            let thin = thinned(&points, spacing);
            prop_assert_eq!(thin[0], points[0]);
            prop_assert_eq!(*thin.last().unwrap(), *points.last().unwrap());
            for pair in thin[..thin.len() - 1].windows(2) {
                prop_assert!(pair[0].distance(pair[1]) >= spacing);
            }
        }
    }

    // --- what it costs -----------------------------------------------------

    /// What a revolve costs, best of three, at the application's 0.25 mm
    /// voxel, for profiles of the size the application's tests draw. A
    /// measurement, run by hand in release (`docs/PERFORMANCE.md`); it
    /// decides nothing.
    #[test]
    #[ignore = "a measurement, run by hand in release"]
    fn what_a_revolve_costs() {
        let voxel = 0.25;
        let vase: Vec<Vec2> = (0..64)
            .map(|step| {
                let along = -12.0 + 24.0 * step as f32 / 63.0;
                Vec2::new(8.0 + 3.0 * (along * 0.4).sin(), along)
            })
            .collect();
        let cases = [
            (
                "open, an upright line 10 mm out and 25 tall",
                vec![Vec2::new(10.0, -12.5), Vec2::new(10.0, 12.5)],
                false,
            ),
            ("open, a vase of 64 points", vase, false),
            (
                "open, an upright line 23 mm out and 16 tall",
                vec![Vec2::new(23.0, -8.0), Vec2::new(23.0, 8.0)],
                false,
            ),
            ("closed, a loop of 48 points, 3.3 mm round, 10 out", circle(10.0, 0.0, 3.3, 48), true),
            ("closed, a loop of 64 points, 8 mm round, 15 out", circle(15.0, 0.0, 8.0, 64), true),
            // The large ones of issue 410.
            ("open, the loop of 503 points below", circle(25.0, 0.0, 20.0, 503), false),
            (
                "closed, a loop of 503 points, 20 mm round, 25 out",
                circle(25.0, 0.0, 20.0, 503),
                true,
            ),
            ("closed, the same of 5000 points", circle(25.0, 0.0, 20.0, 5000), true),
            (
                "closed, a loop of 1256 points, 50 mm round, 60 out",
                circle(60.0, 0.0, 50.0, 1256),
                true,
            ),
        ];
        for (name, profile, closed) in cases {
            let how = Revolve { origin: Vec3::ZERO, axis: Vec3::Y, profile, closed };
            let mut best = f64::INFINITY;
            let mut bricks = 0;
            for _ in 0..3 {
                let started = std::time::Instant::now();
                let made = revolve(voxel, &how).expect("made");
                best = best.min(started.elapsed().as_secs_f64() * 1000.0);
                bricks = made.brick_count();
            }
            println!("{name}: {best:.1} ms, {bricks} bricks");
        }
    }
}
