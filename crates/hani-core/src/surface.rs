// SPDX-License-Identifier: AGPL-3.0-only

//! Where the surface is: one answer, the mesher's, for everything that asks.
//!
//! # Why
//!
//! Issue 240, the maintainer: "The sponge brush is useful for finding
//! "ghost" cells in the octree that are apparently occupied for sampling,
//! but produce no geometry", with a picture of the sponge's catch preview
//! drawn as a sheet and a spike in mid air between two soft-joined spikes
//! where the model has nothing; "here you can see some missing squares
//! which should be hit", holes in the squares over the top of a dome; and
//! "the brush cursor doesn't always project to the surface".
//!
//! The mesher draws the surface where the stored value changes sign
//! between two neighbouring voxels (`mesh/nets.rs`: inside is below
//! nought), and nowhere else. The pick does the same with the trilinear
//! sample (`raycast.rs`). But the catch preview took for "the surface's own
//! layer" every voxel whose stored value was within half a voxel of nought,
//! and put its square a step of that value down the gradient. That is the
//! surface only where the stored field is a true distance:
//!
//! * **A ghost.** Where the field is lowered toward nought and not through
//!   it, a voxel reads "half a voxel from the surface" with no surface near
//!   it. The soft join of a combining folder does this between two shapes
//!   set down near each other (`BoolOp::apply_soft`, a polynomial smooth
//!   minimum: two surfaces `d` apart each side of a voxel give it
//!   `d - soft / 4`, so at the default soft join of three voxels every
//!   voxel of the middle sheet of a gap a voxel and a half to two and a
//!   half wide reads under half a voxel, with no change of sign within a
//!   voxel of it). Measured by `ghosts_of_a_soft_join_are_in_the_gap` and in
//!   the application's census of a placed shape.
//! * **A hole.** Where the gradient is longer than one, a column of voxels
//!   can step from below minus a half to above a half with no voxel in
//!   between, and the surface there had no square.
//!
//! # The answer
//!
//! * A voxel **touches** the surface when it is a corner of a lattice cell
//!   the mesher draws through: some voxel of the three by three by three
//!   block about it is on the other side ([`touches`]). Exactly the voxels
//!   whose paint the mesh shows, since a vertex is coloured from the eight
//!   corners of its cell (`PaintField::rgba_weighted_at_cells`).
//! * A voxel is in the surface's **layer** when it is the nearer end of a
//!   lattice edge the surface crosses ([`in_layer`]): one point a crossing,
//!   and every crossing has one, so no hole however long the gradient.
//! * The catch preview draws a **square** for a voxel of the half layer,
//!   or of the layer where the half layer misses a crossing
//!   ([`stands_for_surface`]), at its foot where that lands on the mesher's
//!   surface and else where its edge is crossed; a voxel with neither,
//!   which is what a ghost is, has none ([`square`]). On a true distance
//!   the squares are the half layer's, every one.
//! * The **foot** of a voxel, the point of the surface its paint is for, is
//!   one step down the gradient by the stored value over the gradient's
//!   length where that is longer than one ([`foot`]): exact on a plane at
//!   any scale of the field, and the step every reader took until now
//!   wherever the gradient is one or shorter.

use contracts::debug_ensures;
use glam::{IVec3, Vec3};

use crate::brick::{BRICK_DIM, Brick, BrickCoord};
use crate::volume::Volume;

/// Which side of the surface a stored value is on: the mesher's own test.
#[inline]
pub fn inside(value: f32) -> bool {
    value < 0.0
}

/// The six lattice neighbours of a voxel.
pub const SIX: [IVec3; 6] = [
    IVec3::new(1, 0, 0),
    IVec3::new(-1, 0, 0),
    IVec3::new(0, 1, 0),
    IVec3::new(0, -1, 0),
    IVec3::new(0, 0, 1),
    IVec3::new(0, 0, -1),
];

/// Whether `voxel` is a corner of a lattice cell the surface passes
/// through: some voxel of the block of 27 about it is on the other side.
/// The voxels whose paint the mesh shows. See the module documentation.
pub fn touches(sample: impl Fn(IVec3) -> f32, voxel: IVec3) -> bool {
    let side = inside(sample(voxel));
    // The six first: on a surface they answer for nearly every voxel.
    if SIX.iter().any(|step| inside(sample(voxel + *step)) != side) {
        return true;
    }
    for z in -1..=1 {
        for y in -1..=1 {
            for x in -1..=1 {
                let step = IVec3::new(x, y, z);
                if step.abs().element_sum() >= 2 && inside(sample(voxel + step)) != side {
                    return true;
                }
            }
        }
    }
    false
}

/// Whether `voxel` is the nearer end of a lattice edge the surface
/// crosses, the inside end where the two are as near: one voxel a
/// crossing, and one for every crossing.
pub fn in_layer(sample: impl Fn(IVec3) -> f32, voxel: IVec3) -> bool {
    let here = sample(voxel);
    let side = inside(here);
    SIX.iter().any(|step| {
        let there = sample(voxel + *step);
        inside(there) != side && (here.abs() < there.abs() || (here.abs() == there.abs() && side))
    })
}

/// Whether `voxel` may stand for the surface: a voxel of the half layer
/// (stored value within half a voxel of nought), or the nearer end
/// ([`in_layer`]) of a crossed edge whose ends are both further than that.
/// On a field whose gradient is one or less the second adds nothing: a
/// lattice edge whose ends differ in value by no more than one has its
/// nearer end within half a voxel of nought. Where the field is steeper,
/// the edges the half layer misses have their nearer end, so no crossing
/// goes without a voxel.
///
/// A voxel of the half layer where the field is lowered toward nought
/// without crossing it is let through here and stopped by [`square`]: its
/// step lands in no crossed cell and it has no crossed edge. Asking
/// [`touches`] here as well says the same thing at six reads more for
/// every voxel of the half layer, and the voxels round one are a plane of
/// the region away: on a shared machine each read of them is a miss of the
/// cache.
pub fn stands_for_surface(sample: impl Fn(IVec3) -> f32, voxel: IVec3) -> bool {
    let value = sample(voxel);
    (-0.5..0.5).contains(&value) || (value.abs() < STEEPEST_END && in_layer(&sample, voxel))
}

/// How far from nought, in voxels, the nearer end of a crossed edge is
/// looked for outside the half layer. The nearer end of an edge is at most
/// half the edge's change of value from nought, so this finds every
/// crossing of a field that changes by less than two a voxel along an
/// axis: twice a distance, past [`crate::solid::STEEPEST`] and past the
/// steepest the brushes were measured to leave. Looked for at one and a
/// half, with [`touches`] asked of the half layer too, the catch preview
/// took two and a half times as long as before issue 240 on the edge of a
/// box at a 10 mm brush (`what_the_surface_test_costs_the_preview`); as it
/// is, about one and a half.
pub const STEEPEST_END: f32 = 1.0;

/// Whether `point`, in voxels, is in a lattice cell with corners on both
/// sides of the surface, or on the face, edge or corner of one: on or
/// beside the mesher's surface, which runs through such cells.
pub fn cell_crossed(sample: impl Fn(IVec3) -> f32, point: Vec3) -> bool {
    // A point on a cell's boundary is in every cell that boundary is of,
    // which matters on a face lying on a lattice plane: there the surface
    // is on the boundary and a voxel's step lands exactly on it.
    const ON: f32 = 1e-4;
    let base = point.floor();
    let frac = point - base;
    let base = base.as_ivec3();
    let low = IVec3::new(i32::from(frac.x < ON), i32::from(frac.y < ON), i32::from(frac.z < ON));
    let high = IVec3::new(
        i32::from(frac.x > 1.0 - ON),
        i32::from(frac.y > 1.0 - ON),
        i32::from(frac.z > 1.0 - ON),
    );
    for z in -low.z..=high.z {
        for y in -low.y..=high.y {
            for x in -low.x..=high.x {
                let cell = base + IVec3::new(x, y, z);
                let first = inside(sample(cell));
                let crossed = (1..8).any(|corner: i32| {
                    let step = IVec3::new(corner & 1, (corner >> 1) & 1, (corner >> 2) & 1);
                    inside(sample(cell + step)) != first
                });
                if crossed {
                    return true;
                }
            }
        }
    }
    false
}

/// The gradient of the stored field at a voxel, by central differences, in
/// voxels of value a voxel.
#[inline]
pub fn gradient(sample: impl Fn(IVec3) -> f32, voxel: IVec3) -> Vec3 {
    Vec3::new(
        sample(voxel + IVec3::X) - sample(voxel - IVec3::X),
        sample(voxel + IVec3::Y) - sample(voxel - IVec3::Y),
        sample(voxel + IVec3::Z) - sample(voxel - IVec3::Z),
    ) * 0.5
}

/// The point of the surface a voxel's paint is for, and the way out there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Foot {
    /// In voxels.
    pub at: Vec3,
    /// Unit length.
    pub normal: Vec3,
}

/// One step down the gradient from a voxel to the surface: by the stored
/// value over the gradient's length where that is more than one, which is
/// where the field is steeper than a distance and a step of the value
/// overshoots; by the value itself elsewhere, as every reader stepped
/// before this. `None` where the field is flat.
#[debug_ensures(ret.is_none_or(|foot| (foot.at - voxel.as_vec3()).length() <= sample(voxel).abs() + 1e-4))]
pub fn foot(sample: impl Fn(IVec3) -> f32, voxel: IVec3) -> Option<Foot> {
    let value = sample(voxel);
    let slope = gradient(&sample, voxel);
    let length = slope.length();
    if length <= 1e-6 || !length.is_finite() {
        return None;
    }
    let normal = slope / length;
    Some(Foot { at: voxel.as_vec3() - normal * (value / length.max(1.0)), normal })
}

/// How near nought, in voxels, the field between the lattice points has to
/// be where a step lands for the step to have reached the surface. The
/// tenth the far field seeds the rolling ball with (`paint/far_field.rs`).
pub const LANDED: f32 = 0.1;

/// The field between the lattice points, at `point` in voxels.
pub fn trilinear(sample: impl Fn(IVec3) -> f32, point: Vec3) -> f32 {
    let base = point.floor();
    let f = point - base;
    let b = base.as_ivec3();
    let c = |x: i32, y: i32, z: i32| sample(b + IVec3::new(x, y, z));
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let y0 = lerp(lerp(c(0, 0, 0), c(1, 0, 0), f.x), lerp(c(0, 1, 0), c(1, 1, 0), f.x), f.y);
    let y1 = lerp(lerp(c(0, 0, 1), c(1, 0, 1), f.x), lerp(c(0, 1, 1), c(1, 1, 1), f.x), f.y);
    lerp(y0, y1, f.z)
}

/// Whether a foot is on the mesher's surface: the field between the
/// lattice points is within [`LANDED`] of nought there, and the cell it is
/// in is one the mesher draws through. Between two near surfaces the
/// gradient can point along the gap, and a step down it lands in the air.
pub fn landed(sample: impl Fn(IVec3) -> f32, foot: &Foot) -> bool {
    trilinear(&sample, foot.at).abs() <= LANDED && cell_crossed(&sample, foot.at)
}

/// Where the surface crosses the lattice edge from `voxel` that it crosses
/// nearest `voxel`, with the field's way out there (or the edge's, where
/// the field is flat): a point the mesher's surface passes through.
/// `None` where no edge from `voxel` is crossed.
pub fn crossing_from(sample: impl Fn(IVec3) -> f32, voxel: IVec3) -> Option<Foot> {
    let here = sample(voxel);
    let side = inside(here);
    let (step, t) = SIX
        .iter()
        .filter_map(|step| {
            let there = sample(voxel + *step);
            (inside(there) != side).then(|| (*step, here / (here - there)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    let outward = if side { step.as_vec3() } else { -step.as_vec3() };
    let normal = gradient(&sample, voxel).try_normalize().unwrap_or(outward);
    Some(Foot { at: voxel.as_vec3() + step.as_vec3() * t, normal })
}

/// The voxels of the box from `lo` to `hi`.
fn voxels_of(lo: IVec3, hi: IVec3) -> impl Iterator<Item = IVec3> + Clone {
    (lo.z..=hi.z).flat_map(move |z| {
        (lo.y..=hi.y).flat_map(move |y| (lo.x..=hi.x).map(move |x| IVec3::new(x, y, z)))
    })
}

/// Every place a lattice edge from one of `voxels` toward `+x`, `+y` or
/// `+z` crosses the surface, in voxels.
fn crossings(sample: &impl Fn(IVec3) -> f32, voxels: impl Iterator<Item = IVec3>) -> Vec<Vec3> {
    let mut out = Vec::new();
    for voxel in voxels {
        let here = sample(voxel);
        for step in [IVec3::X, IVec3::Y, IVec3::Z] {
            let there = sample(voxel + step);
            if inside(here) != inside(there) {
                let t = here / (here - there);
                out.push(voxel.as_vec3() + step.as_vec3() * t);
            }
        }
    }
    out
}

/// Where the catch preview draws a square for `voxel`, and the way out
/// there, or `None` where it draws none: a voxel that
/// [`stands_for_surface`], at its [`foot`] where that has [`landed`] on
/// the mesher's surface, and else where the surface crosses the edge from
/// it nearest it ([`crossing_from`]).
pub fn square(sample: impl Fn(IVec3) -> f32, voxel: IVec3) -> Option<Foot> {
    if !stands_for_surface(&sample, voxel) {
        return None;
    }
    foot(&sample, voxel)
        .filter(|foot| landed(&sample, foot))
        .or_else(|| crossing_from(&sample, voxel))
}

/// Points bucketed by the voxel they round to, for a question of what is
/// within a voxel of a point.
struct Near(rustc_hash::FxHashMap<IVec3, Vec<Vec3>>);

impl Near {
    fn of(points: &[Vec3]) -> Self {
        let mut map: rustc_hash::FxHashMap<IVec3, Vec<Vec3>> = Default::default();
        for point in points {
            map.entry(point.round().as_ivec3()).or_default().push(*point);
        }
        Self(map)
    }

    /// Whether any point is within `reach` voxels (at most a voxel and a
    /// half) of `at`.
    fn any_within(&self, at: Vec3, reach: f32) -> bool {
        let centre = at.round().as_ivec3();
        for z in -2..=2 {
            for y in -2..=2 {
                for x in -2..=2 {
                    let Some(points) = self.0.get(&(centre + IVec3::new(x, y, z))) else {
                        continue;
                    };
                    if points.iter().any(|point| point.distance(at) <= reach) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// How a box of a field reads, against the mesher's surface: what the
/// catch preview drew before issue 240 and what it draws now. A
/// measurement, for the tests of the producers and the readers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Census {
    /// Lattice edges the surface crosses.
    pub crossings: usize,
    /// Voxels whose stored value is within half a voxel of nought: the
    /// layer the catch preview drew before issue 240.
    pub half_layer: usize,
    /// Of those, the ones whose square (a step of the value down the unit
    /// gradient) is more than a voxel from any crossing: ghosts.
    pub ghosts: usize,
    /// Crossings with no square of the half layer within a voxel: holes.
    pub holes: usize,
    /// Voxels whose stored value is within half a voxel of nought that
    /// touch no cell the surface crosses.
    pub stranded: usize,
    /// The squares the catch preview draws now ([`square`]).
    pub squares: usize,
    /// Of those, the ones more than a voxel from any crossing.
    pub square_ghosts: usize,
    /// Crossings with none of those squares within a voxel.
    pub square_holes: usize,
}

impl Volume {
    /// The [`Census`] of the voxels from `lo` to `hi`.
    pub fn surface_census(&self, lo: IVec3, hi: IVec3) -> Census {
        self.census_of(voxels_of(lo, hi))
    }

    /// The [`Census`] of every brick that holds more than one value.
    pub fn surface_census_of_every_brick(&self) -> Census {
        let mut coords: Vec<BrickCoord> = self
            .brick_coords()
            .filter(|coord| matches!(self.brick(*coord), Some(Brick::Dense(_))))
            .collect();
        coords.sort_unstable_by_key(|coord| (coord.0.z, coord.0.y, coord.0.x));
        let dim = BRICK_DIM as i32 - 1;
        self.census_of(
            coords
                .into_iter()
                .flat_map(|coord| voxels_of(coord.origin(), coord.origin() + IVec3::splat(dim))),
        )
    }

    fn census_of(&self, voxels: impl Iterator<Item = IVec3> + Clone) -> Census {
        let sample = |voxel: IVec3| self.sample_voxel(voxel);
        let crossed = crossings(&sample, voxels.clone());
        let near_crossing = Near::of(&crossed);
        let (mut old, mut new) = (Vec::new(), Vec::new());
        let mut census = Census { crossings: crossed.len(), ..Census::default() };
        for voxel in voxels {
            if let Some(foot) = square(sample, voxel) {
                census.squares += 1;
                if !near_crossing.any_within(foot.at, 1.0) {
                    census.square_ghosts += 1;
                }
                new.push(foot.at);
            }
            let value = sample(voxel);
            if !(-0.5..0.5).contains(&value) {
                continue;
            }
            census.half_layer += 1;
            if !touches(sample, voxel) {
                census.stranded += 1;
            }
            let normal = gradient(sample, voxel).normalize_or_zero();
            if normal == Vec3::ZERO {
                continue;
            }
            let square = voxel.as_vec3() - normal * value;
            if !near_crossing.any_within(square, 1.0) {
                census.ghosts += 1;
            }
            old.push(square);
        }
        let (near_old, near_new) = (Near::of(&old), Near::of(&new));
        census.holes = crossed.iter().filter(|at| !near_old.any_within(**at, 1.0)).count();
        census.square_holes = crossed.iter().filter(|at| !near_new.any_within(**at, 1.0)).count();
        census
    }

    /// Every place in the voxels from `lo` to `hi` where the surface
    /// crosses a lattice edge, in world units: the mesher's surface.
    pub fn crossings(&self, lo: IVec3, hi: IVec3) -> Vec<Vec3> {
        let sample = |voxel: IVec3| self.sample_voxel(voxel);
        crossings(&sample, voxels_of(lo, hi)).into_iter().map(|at| at * self.voxel_size()).collect()
    }

    /// Of `wanted`, the places with none of `shown` within a voxel; all
    /// in world units.
    pub fn none_within_a_voxel(&self, wanted: &[Vec3], shown: &[Vec3]) -> Vec<Vec3> {
        let voxel = self.voxel_size();
        let shown: Vec<Vec3> = shown.iter().map(|at| *at / voxel).collect();
        let near = Near::of(&shown);
        wanted.iter().copied().filter(|at| !near.any_within(*at / voxel, 1.0)).collect()
    }

    /// Whether `point`, in world units, is within a voxel of a place where
    /// the surface crosses a lattice edge.
    pub fn near_a_crossing(&self, point: Vec3) -> bool {
        let at = point / self.voxel_size();
        let base = at.round().as_ivec3();
        let sample = |voxel: IVec3| self.sample_voxel(voxel);
        let crossed = crossings(&sample, voxels_of(base - IVec3::splat(2), base + IVec3::splat(1)));
        crossed.iter().any(|crossing| crossing.distance(at) <= 1.0)
    }

    /// Whether the lattice cell holding `point`, in world units, is one the
    /// mesher draws through. See [`cell_crossed`].
    pub fn cell_crossed_at(&self, point: Vec3) -> bool {
        cell_crossed(|voxel| self.sample_voxel(voxel), point / self.voxel_size())
    }
}

/// Two rods 5.2 mm thick and 12 long side by side along z, `gap` voxels
/// of half a millimetre apart, joined as a combining folder joins them
/// over `soft` voxels: the fixture of the soft join's ghosts.
#[cfg(test)]
pub(crate) fn soft_rods(gap: f32, soft: f32) -> Volume {
    use crate::brick::{INSIDE, OUTSIDE};
    const VOXEL: f32 = 0.5;
    let centre = 2.6 + gap * VOXEL * 0.5;
    let mut volume = Volume::new(VOXEL);
    let reach = Vec3::splat(10.0);
    volume.edit_box(-reach, reach, move |p, _| {
        let rod = |x: f32| {
            let across = Vec3::new(p.x - x, p.y, 0.0).length() - 2.6;
            (across.max(p.z.abs() - 6.0) / VOXEL).clamp(INSIDE, OUTSIDE)
        };
        crate::combine::BoolOp::Add.apply_soft(rod(-centre), rod(centre), soft)
    });
    volume
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brick::{INSIDE, OUTSIDE};

    const VOXEL: f32 = 0.5;

    /// A field from a function of the position in millimetres giving a
    /// distance in millimetres.
    fn field(half: f32, distance: impl Fn(Vec3) -> f32 + Sync) -> Volume {
        let mut volume = Volume::new(VOXEL);
        let reach = Vec3::splat(half);
        volume.edit_box(-reach, reach, move |position, _| {
            (distance(position) / VOXEL).clamp(INSIDE, OUTSIDE)
        });
        volume
    }

    fn box_of(volume: &Volume, half: f32) -> (IVec3, IVec3) {
        volume.voxel_bounds(Vec3::splat(-half), Vec3::splat(half))
    }

    /// On a true distance the half layer is the surface: no ghost, no
    /// hole, nothing stranded.
    #[test]
    fn a_distance_has_no_ghosts_and_no_holes() {
        let ball = field(8.0, |p| p.length() - 5.0);
        let (lo, hi) = box_of(&ball, 7.0);
        let census = ball.surface_census(lo, hi);
        assert!(census.crossings > 1000, "{census:?}");
        assert_eq!((census.ghosts, census.holes, census.stranded), (0, 0, 0), "{census:?}");
        // And the squares drawn now are the half layer's, every one.
        assert_eq!(census.squares, census.half_layer, "{census:?}");
        assert_eq!((census.square_ghosts, census.square_holes), (0, 0), "{census:?}");
    }

    /// A field steeper than a distance, the same ball's distance times one
    /// and a half: the half layer has holes, and every crossing still has
    /// a voxel of the layer at the nearer end of its edge, whose foot is on
    /// the surface.
    #[test]
    fn a_steep_field_has_holes_in_the_half_layer_and_none_in_the_layer() {
        let steep = field(8.0, |p| (p.length() - 5.0) * 1.5);
        let (lo, hi) = box_of(&steep, 7.0);
        let census = steep.surface_census(lo, hi);
        assert!(census.holes > 100, "the steep ball has too few holes to test: {census:?}");
        assert_eq!((census.square_ghosts, census.square_holes), (0, 0), "{census:?}");
        let sample = |voxel: IVec3| steep.sample_voxel(voxel);
        let mut feet = Vec::new();
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let voxel = IVec3::new(x, y, z);
                    if in_layer(sample, voxel) {
                        let foot = foot(sample, voxel).expect("a layer voxel has a gradient");
                        let off = (foot.at * VOXEL).length() - 5.0;
                        assert!(off.abs() < 0.05 * VOXEL, "a foot {off} mm off the ball");
                        feet.push(foot.at);
                    }
                }
            }
        }
        let near = Near::of(&feet);
        let crossed = crossings(&sample, voxels_of(lo, hi));
        let missed = crossed.iter().filter(|at| !near.any_within(**at, 1.0)).count();
        assert_eq!(
            missed,
            0,
            "{missed} of {} crossings have no foot within a voxel",
            crossed.len()
        );
    }

    /// Two rods side by side a little apart, joined softly over three
    /// voxels as a shape set down in Sculpt is: where the gap between them
    /// is about two voxels wide, its middle is lowered toward nought and
    /// not through it, and reads as ghosts. Joined hard, never. The squares
    /// drawn now have neither ghosts nor holes at any gap.
    #[test]
    fn ghosts_of_a_soft_join_are_in_the_gap() {
        let census = |soft: f32, gap: f32| {
            let pair = soft_rods(gap, soft);
            let (lo, hi) = box_of(&pair, 9.0);
            pair.surface_census(lo, hi)
        };
        let (mut ghosts, mut stranded) = (0, 0);
        for step in 0..=12 {
            let gap = 1.0 + step as f32 * 0.25;
            let hard = census(0.0, gap);
            assert_eq!((hard.ghosts, hard.holes, hard.stranded), (0, 0, 0), "{gap}: {hard:?}");
            let soft = census(3.0, gap);
            assert_eq!((soft.square_ghosts, soft.square_holes), (0, 0), "{gap}: {soft:?}");
            ghosts = ghosts.max(soft.ghosts);
            stranded = stranded.max(soft.stranded);
        }
        // Measured: 56 squares off the surface and 81 voxels of the half
        // layer touching no crossed cell, at gaps of two voxels and a
        // quarter more, along 24 voxels of rod.
        assert!(ghosts > 40 && stranded > 40, "the soft join made {ghosts} and {stranded}");
    }

    #[test]
    #[ignore = "a measurement"]
    fn feet_that_do_not_land() {
        for gap in [1.25_f32, 2.0, 2.25, 3.0] {
            for soft in [0.0_f32, 3.0] {
                let rods = soft_rods(gap, soft);
                let (lo, hi) = box_of(&rods, 9.0);
                let sample = |voxel: IVec3| rods.sample_voxel(voxel);
                let (mut shown, mut astray) = (0, 0);
                for voxel in voxels_of(lo, hi) {
                    if !touches(sample, voxel) {
                        continue;
                    }
                    shown += 1;
                    if !foot(sample, voxel).is_some_and(|foot| landed(sample, &foot)) {
                        astray += 1;
                    }
                }
                eprintln!("gap {gap} soft {soft}: {astray} of {shown} feet astray");
            }
        }
    }

    /// A voxel touches exactly when it is a corner of a crossed cell, and
    /// the layer is a part of what touches.
    #[test]
    fn the_layer_touches_and_a_far_voxel_does_not() {
        let ball = field(8.0, |p| p.length() - 5.0);
        let sample = |voxel: IVec3| ball.sample_voxel(voxel);
        let on = IVec3::new(10, 0, 0);
        assert!(in_layer(sample, on) && touches(sample, on));
        assert!(!touches(sample, IVec3::new(13, 0, 0)));
        assert!(!touches(sample, IVec3::ZERO));
        assert!(cell_crossed(sample, Vec3::new(9.5, 0.2, 0.2)));
        assert!(!cell_crossed(sample, Vec3::new(12.5, 0.2, 0.2)));
    }
}
