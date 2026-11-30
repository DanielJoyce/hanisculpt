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
//! The mesher draws the surface where the stored value changes sign along
//! a lattice edge (`mesh/nets.rs`: inside is below nought, and nought is
//! outside), and nowhere else: its surface passes through the **crossings**
//! of the edges, each where the line between the edge's two values is
//! nought. A voxel that holds exactly nought beside one inside is a
//! crossing too, the field's own word that the surface is there: on a face
//! lying on a lattice plane every voxel of the face holds it. But the catch preview took for "the surface's own layer" every
//! voxel whose stored value was within half a voxel of nought, and put its
//! square a step of that value down the gradient. That is the surface only
//! where the stored field is a true distance:
//!
//! * **A ghost.** Where the field is lowered toward nought and not through
//!   it, a voxel reads "half a voxel from the surface" with no surface near
//!   it. A soft join does this between two shapes set down near each other
//!   (`BoolOp::apply_soft`, a polynomial smooth minimum: two surfaces `d`
//!   voxels away either side of a voxel give it `d - soft / 4`, so at the
//!   default soft join of three voxels the middle of a gap a voxel and a
//!   half to two and a half wide reads under half a voxel; arithmetic), and
//!   a soft cut does it in a thin skin over a cavity.
//! * **A hole.** Where the field is steeper than a distance, a column of
//!   voxels can step from below minus a half to above a half with no voxel
//!   in between, and the surface there had no square.
//!
//! # The answer
//!
//! Everything is asked of the crossings themselves, whatever the values at
//! the ends of their edges, so that there is no steepness at which it stops
//! working:
//!
//! * A **square** of the catch preview ([`squares`]) is drawn for each
//!   voxel of the half layer, and for the nearer end of each crossed edge
//!   the half layer misses. It is at the voxel's [`foot`] where that is on
//!   the surface (the field between the lattice points is within a tenth of
//!   a voxel of it there, and a crossing of the voxel's own edges is within
//!   a voxel), and else at the nearest crossing of the voxel's own edges. A
//!   voxel of the half layer with no crossed edge of its own has a square
//!   only where its foot is on the surface and within a voxel of a
//!   crossing; a ghost is neither. So every square is within a voxel of a
//!   crossing, and every crossing has a square within a voxel.
//! * A voxel is a **ghost** ([`ghost`]) when no crossing is within its
//!   stored value of it and [`GHOST_SLACK`] more: the value says the surface
//!   is near and the lattice says it is not. On a true distance no voxel
//!   is one (measured on planes at random and on balls).
//! * The **foot** of a voxel, the point of the surface its paint is for, is
//!   one step down the gradient by the stored value over the gradient's
//!   length where that is longer than one ([`foot`]): exact on a plane at
//!   any steepness, and the step every reader took until now wherever the
//!   gradient is one or shorter.

use contracts::debug_ensures;
use glam::{IVec3, Vec3};

use crate::region::FieldRegion;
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

/// How near nought, in voxels of distance, the field between the lattice
/// points has to be where a step lands for the step to have reached the
/// surface: the field's value there over the length of its gradient. The
/// tenth the far field seeds the rolling ball with (`paint/far_field.rs`).
pub const LANDED: f32 = 0.1;

/// How much further than its stored value a crossing may be from a voxel
/// before the voxel is a [`ghost`], in voxels. On a true distance the
/// nearest crossing is never more than 0.404 of a voxel further than the
/// distance on a plane, at any tilt and offset (twenty thousand planes at
/// random), nor 0.452 on a ball of 2.5 to 18 voxels at offsets off the
/// lattice (worked out voxel by voxel in a script, and held here by
/// `no_voxel_beside_a_plane_is_a_ghost` and
/// `a_ghost_is_one_only_where_the_field_is_not_a_distance`). A soft join reads the middle of its
/// gap lower by up to three quarters of a voxel at the insert brush's soft
/// join of three.
pub const GHOST_SLACK: f32 = 0.5;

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
    foot_of(voxel, sample(voxel), gradient(&sample, voxel))
}

/// [`foot`] from the value and the gradient.
#[inline]
fn foot_of(voxel: IVec3, value: f32, slope: Vec3) -> Option<Foot> {
    let length = slope.length();
    if length <= 1e-6 || !length.is_finite() {
        return None;
    }
    let normal = slope / length;
    Some(Foot { at: voxel.as_vec3() - normal * (value / length.max(1.0)), normal })
}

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

/// Where the line between two values on an edge is nought, as a share of
/// the edge from the first, if the edge is crossed.
#[inline]
fn crossed(here: f32, there: f32) -> Option<f32> {
    (inside(here) != inside(there)).then(|| here / (here - there))
}

/// Whether a voxel that holds exactly nought is on the surface: some voxel
/// of the block of 27 about it is inside, so that it is a corner of a cell
/// the mesher draws through. One with nothing inside round it touches the
/// surface at a point, and the mesher draws nothing there.
fn nought_on_surface(sample: &impl Fn(IVec3) -> f32, voxel: IVec3) -> bool {
    (0..27).any(|index: i32| {
        let step = IVec3::new(index % 3, index / 3 % 3, index / 9) - IVec3::ONE;
        inside(sample(voxel + step))
    })
}

/// Whether some lattice edge is crossed, or some voxel holds exactly
/// nought, within `reach` voxels (at most a voxel and a half) of `point`,
/// in voxels.
pub fn crossing_within(sample: impl Fn(IVec3) -> f32, point: Vec3, reach: f32) -> bool {
    debug_assert!(reach <= 1.5, "a reach past the block read");
    // The values of the block of six about the point, read once each.
    let base = point.floor().as_ivec3() - IVec3::splat(2);
    let mut values = [0.0_f32; 216];
    for (index, value) in values.iter_mut().enumerate() {
        let index = index as i32;
        *value = sample(base + IVec3::new(index % 6, index / 6 % 6, index / 36));
    }
    let at = |x: i32, y: i32, z: i32| values[(x + y * 6 + z * 36) as usize];
    let reach_squared = reach * reach + 1e-4;
    for z in 0..6 {
        for y in 0..6 {
            for x in 0..6 {
                let here = at(x, y, z);
                let from = (base + IVec3::new(x, y, z)).as_vec3();
                if here == 0.0
                    && from.distance_squared(point) <= reach_squared
                    && nought_on_surface(&sample, base + IVec3::new(x, y, z))
                {
                    return true;
                }
                for (step, inside_block) in [(Vec3::X, x < 5), (Vec3::Y, y < 5), (Vec3::Z, z < 5)] {
                    if !inside_block {
                        continue;
                    }
                    let there = at(x + step.x as i32, y + step.y as i32, z + step.z as i32);
                    if let Some(t) = crossed(here, there)
                        && (from + step * t).distance_squared(point) <= reach_squared
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Whether a voxel is a ghost: no lattice edge is crossed within its stored
/// value of it and [`GHOST_SLACK`] more. The value says the surface is that
/// near, and the mesher draws none there. Asked of voxels within a voxel of
/// nought by value; past that it says nothing useful.
pub fn ghost(sample: impl Fn(IVec3) -> f32, voxel: IVec3) -> bool {
    let here = sample(voxel);
    if here == 0.0 && nought_on_surface(&sample, voxel) {
        return false;
    }
    let reach = here.abs() + GHOST_SLACK;
    // The voxel's own edges answer for nearly every voxel of a surface.
    for step in SIX {
        if let Some(t) = crossed(here, sample(voxel + step))
            && t <= reach
        {
            return false;
        }
    }
    !crossing_within(&sample, voxel.as_vec3(), reach.min(1.5))
}

/// A square of the catch preview: where it is drawn, the way out there,
/// and where a stroke asks what it lays for the voxel (its [`foot`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Square {
    /// On the surface, in voxels.
    pub at: Vec3,
    /// Unit length.
    pub normal: Vec3,
    /// The voxel's foot, where a stroke's gate is asked; `None` where the
    /// field is flat at the voxel.
    pub gate: Option<Foot>,
}

/// The square for a voxel of the half layer, or for the nearer end of a
/// crossed edge, or `None` where it has none (a ghost). See the module
/// documentation.
fn square_at(region: &FieldRegion, voxel: IVec3) -> Option<Square> {
    let here = region.get(voxel);
    let around = region.six(voxel);
    let slope =
        Vec3::new(around[0] - around[1], around[2] - around[3], around[4] - around[5]) * 0.5;
    let gate = foot_of(voxel, here, slope);
    let length = slope.length();
    // The nearest crossing of the voxel's own edges.
    let mut nearest: Option<(f32, IVec3)> = None;
    for (step, there) in SIX.iter().zip(around) {
        if let Some(t) = crossed(here, there)
            && nearest.is_none_or(|(best, _)| t < best)
        {
            nearest = Some((t, *step));
        }
    }
    // Where the gradient is a distance's, a step lands on a plane exactly
    // and on a curve within a hair; the field is read between the lattice
    // points only where it is not, as between two near surfaces, where the
    // gradient can point along the gap and a step lands in the air.
    let on_surface = |foot: &Foot| {
        (0.9..=1.1).contains(&length) || region.sample(foot.at).abs() <= LANDED * length
    };
    match nearest {
        Some((t, step)) => {
            let crossing = voxel.as_vec3() + step.as_vec3() * t;
            if let Some(foot) = gate
                && (foot.at - voxel.as_vec3()).length() <= 0.5 + 1e-4
                && foot.at.distance(crossing) <= 1.0 + 1e-4
                && on_surface(&foot)
            {
                return Some(Square { at: foot.at, normal: foot.normal, gate });
            }
            let outward = if inside(here) { step.as_vec3() } else { -step.as_vec3() };
            let normal = gate.map_or(outward, |foot| foot.normal);
            Some(Square { at: crossing, normal, gate })
        }
        None => {
            let foot = gate?;
            (on_surface(&foot) && crossing_within(|at| region.get(at), foot.at, 1.0))
                .then_some(Square { at: foot.at, normal: foot.normal, gate })
        }
    }
}

/// Every square of the catch preview for the voxels from `lo` to `hi`,
/// handed to `each` with its voxel. `region` has to hold the box and four
/// voxels round it.
///
/// One read a voxel and three of its forward neighbours, along rows of the
/// region: the half layer is found by its values, and the nearer ends of
/// the crossed edges it misses by the edges themselves.
pub fn squares(region: &FieldRegion, lo: IVec3, hi: IVec3, mut each: impl FnMut(IVec3, Square)) {
    let half = |value: f32| (-0.5..0.5).contains(&value);
    let mut steep: Vec<IVec3> = Vec::new();
    for z in lo.z - 1..=hi.z {
        for y in lo.y - 1..=hi.y {
            let row = region.row(lo.x - 1, hi.x + 1, y, z);
            let up = region.row(lo.x - 1, hi.x + 1, y + 1, z);
            let far = region.row(lo.x - 1, hi.x + 1, y, z + 1);
            // Most rows of the box are wholly out of the half layer on one
            // side, with their neighbours on the same side: no square and
            // no crossed edge, found by a pass a compiler can run several
            // values at a time.
            let all_out = |values: &[f32], least: f32| values.iter().all(|value| *value >= least);
            let all_in = |values: &[f32], most: f32| values.iter().all(|value| *value <= most);
            if (all_out(row, 0.5) && all_out(up, 0.0) && all_out(far, 0.0))
                || (all_in(row, -0.5 - f32::EPSILON)
                    && all_in(up, -f32::MIN_POSITIVE)
                    && all_in(far, -f32::MIN_POSITIVE))
            {
                continue;
            }
            let in_box = y >= lo.y && z >= lo.z;
            for k in 0..row.len() - 1 {
                let here = row[k];
                // Out of the half layer, and on the side its three forward
                // neighbours are on: nearly every voxel near the surface.
                let side = inside(here);
                if !half(here)
                    && inside(row[k + 1]) == side
                    && inside(up[k]) == side
                    && inside(far[k]) == side
                {
                    continue;
                }
                let voxel = IVec3::new(lo.x - 1 + k as i32, y, z);
                if half(here) {
                    // A crossed edge from a voxel of the half layer has its
                    // nearer end in the half layer too.
                    if in_box
                        && voxel.x >= lo.x
                        && let Some(square) = square_at(region, voxel)
                    {
                        each(voxel, square);
                    }
                    continue;
                }
                for (step, there) in [(IVec3::X, row[k + 1]), (IVec3::Y, up[k]), (IVec3::Z, far[k])]
                {
                    if inside(here) == inside(there) || half(there) {
                        continue;
                    }
                    let nearer = if here.abs() < there.abs()
                        || (here.abs() == there.abs() && inside(here))
                    {
                        voxel
                    } else {
                        voxel + step
                    };
                    if nearer.cmpge(lo).all() && nearer.cmple(hi).all() {
                        steep.push(nearer);
                    }
                }
            }
        }
    }
    steep.sort_unstable_by_key(|voxel| (voxel.z, voxel.y, voxel.x));
    steep.dedup();
    for voxel in steep {
        if let Some(square) = square_at(region, voxel) {
            each(voxel, square);
        }
    }
}

/// The voxels of the box from `lo` to `hi`.
fn voxels_of(lo: IVec3, hi: IVec3) -> impl Iterator<Item = IVec3> + Clone {
    (lo.z..=hi.z).flat_map(move |z| {
        (lo.y..=hi.y).flat_map(move |y| (lo.x..=hi.x).map(move |x| IVec3::new(x, y, z)))
    })
}

/// Every place a lattice edge from one of `voxels` toward `+x`, `+y` or
/// `+z` crosses the surface, and every one of them that holds exactly
/// nought, in voxels.
fn crossings(sample: &impl Fn(IVec3) -> f32, voxels: impl Iterator<Item = IVec3>) -> Vec<Vec3> {
    let mut out = Vec::new();
    for voxel in voxels {
        let here = sample(voxel);
        if here == 0.0 && nought_on_surface(sample, voxel) {
            out.push(voxel.as_vec3());
        }
        for step in [IVec3::X, IVec3::Y, IVec3::Z] {
            if let Some(t) = crossed(here, sample(voxel + step)) {
                out.push(voxel.as_vec3() + step.as_vec3() * t);
            }
        }
    }
    out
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
        let reach_squared = reach * reach + 1e-4;
        for z in -2..=2 {
            for y in -2..=2 {
                for x in -2..=2 {
                    let Some(points) = self.0.get(&(centre + IVec3::new(x, y, z))) else {
                        continue;
                    };
                    if points.iter().any(|point| point.distance_squared(at) <= reach_squared) {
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
    /// The squares the catch preview draws now ([`squares`]).
    pub squares: usize,
    /// Of those, the ones more than a voxel from any crossing.
    pub square_ghosts: usize,
    /// Crossings with none of those squares within a voxel.
    pub square_holes: usize,
}

impl Volume {
    /// The [`Census`] of the voxels from `lo` to `hi`.
    pub fn surface_census(&self, lo: IVec3, hi: IVec3) -> Census {
        // Squares and crossings are found two voxels past the box, so that
        // one in the box has what is near it whichever side of the box's
        // edge that is; and counted in the box.
        let margin = IVec3::splat(2);
        let (outer_lo, outer_hi) = (lo - margin, hi + margin);
        let mut region = FieldRegion::new();
        self.snapshot(outer_lo - IVec3::splat(4), outer_hi + IVec3::splat(4), &mut region);
        let sample = |voxel: IVec3| region.get(voxel);
        let in_box = |at: Vec3| at.cmpge(lo.as_vec3()).all() && at.cmple(hi.as_vec3()).all();
        let crossed = crossings(&sample, voxels_of(outer_lo, outer_hi));
        let near_crossing = Near::of(&crossed);
        let crossed: Vec<Vec3> = crossed.into_iter().filter(|at| in_box(*at)).collect();
        let mut census = Census { crossings: crossed.len(), ..Census::default() };
        let mut drawn = Vec::new();
        squares(&region, outer_lo, outer_hi, |voxel, square| {
            drawn.push(square.at);
            if !in_box(voxel.as_vec3()) {
                return;
            }
            census.squares += 1;
            if !near_crossing.any_within(square.at, 1.0) {
                census.square_ghosts += 1;
            }
        });
        let mut old = Vec::new();
        for voxel in voxels_of(outer_lo, outer_hi) {
            let value = sample(voxel);
            if !(-0.5..0.5).contains(&value) {
                continue;
            }
            let counted = in_box(voxel.as_vec3());
            census.half_layer += usize::from(counted);
            let normal = gradient(sample, voxel).normalize_or_zero();
            if normal == Vec3::ZERO {
                continue;
            }
            let square = voxel.as_vec3() - normal * value;
            if counted && !near_crossing.any_within(square, 1.0) {
                census.ghosts += 1;
            }
            old.push(square);
        }
        let (near_old, near_new) = (Near::of(&old), Near::of(&drawn));
        census.holes = crossed.iter().filter(|at| !near_old.any_within(**at, 1.0)).count();
        census.square_holes = crossed.iter().filter(|at| !near_new.any_within(**at, 1.0)).count();
        census
    }

    /// The [`Census`] of the box round every brick that holds more than
    /// one value.
    pub fn surface_census_of_every_brick(&self) -> Census {
        let mut bounds: Option<(IVec3, IVec3)> = None;
        for coord in self.brick_coords() {
            if !matches!(self.brick(coord), Some(crate::brick::Brick::Dense(_))) {
                continue;
            }
            let (lo, hi) = (coord.origin(), coord.max_voxel());
            bounds = Some(bounds.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
        }
        bounds.map_or_else(Census::default, |(lo, hi)| self.surface_census(lo, hi))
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
        crossing_within(|voxel| self.sample_voxel(voxel), point / self.voxel_size(), 1.0)
    }
}

/// Fixtures of fields that are not distances, for the tests of the
/// readers. Each is millimetres at half a millimetre a voxel.
#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;
    use crate::brick::{INSIDE, OUTSIDE};
    use crate::combine::BoolOp;

    pub(crate) const VOXEL: f32 = 0.5;

    fn field(reach: f32, value: impl Fn(Vec3) -> f32 + Sync) -> Volume {
        let mut volume = Volume::new(VOXEL);
        let reach = Vec3::splat(reach);
        volume.edit_box(-reach, reach, move |position, _| value(position).clamp(INSIDE, OUTSIDE));
        volume
    }

    /// A distance in millimetres, in voxels and kept to the band.
    fn voxels(distance: f32) -> f32 {
        (distance / VOXEL).clamp(INSIDE, OUTSIDE)
    }

    /// Two rods 5.2 mm thick and 12 long side by side along z, `gap` voxels
    /// apart, joined as a combining folder joins them over `soft` voxels:
    /// the fixture of the soft join's ghosts.
    pub(crate) fn soft_rods(gap: f32, soft: f32) -> Volume {
        let centre = 2.6 + gap * VOXEL * 0.5;
        field(10.0, move |p| {
            let rod = |x: f32| {
                let across = Vec3::new(p.x - x, p.y, 0.0).length() - 2.6;
                voxels(across.max(p.z.abs() - 6.0))
            };
            BoolOp::Add.apply_soft(rod(-centre), rod(centre), soft)
        })
    }

    /// A ball of 6 mm cut softly over `soft` voxels by a ball of 4 whose
    /// top is `skin` voxels under the first's: a thin skin over a cavity.
    pub(crate) fn soft_cut(skin: f32, soft: f32) -> Volume {
        let below = 6.0 - 4.0 - skin * VOXEL;
        field(8.0, move |p| {
            let ball = voxels(p.length() - 6.0);
            let cutter = voxels((p - Vec3::new(0.0, below, 0.0)).length() - 4.0);
            BoolOp::Cut.apply_soft(ball, cutter, soft)
        })
    }

    /// Two balls of 4 mm overlapping by `overlap` voxels, kept where both
    /// are, softly over `soft` voxels: a lens.
    pub(crate) fn soft_keep(overlap: f32, soft: f32) -> Volume {
        let apart = 4.0 - overlap * VOXEL * 0.5;
        field(8.0, move |p| {
            let a = voxels((p - Vec3::new(-apart, 0.0, 0.0)).length() - 4.0);
            let b = voxels((p - Vec3::new(apart, 0.0, 0.0)).length() - 4.0);
            BoolOp::Keep.apply_soft(a, b, soft)
        })
    }

    /// A ball of 5 mm whose field is its distance times `scale`: steeper
    /// than a distance above one, shallower below.
    pub(crate) fn scaled_ball(scale: f32) -> Volume {
        field(8.0, move |p| (p.length() - 5.0) * scale / VOXEL)
    }

    /// A box of side 16 mm about the origin, its faces at `half` mm: on the
    /// lattice's planes where `half` is a whole number of half millimetres.
    pub(crate) fn box_at(half: f32) -> Volume {
        field(half + 3.0, move |p| {
            let outside = p.abs() - Vec3::splat(half);
            voxels(outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0))
        })
    }

    /// A ball of `radius` mm about `centre`, a true distance.
    pub(crate) fn ball(centre: Vec3, radius: f32) -> Volume {
        field(radius + centre.abs().max_element() + 3.0, move |p| {
            voxels((p - centre).length() - radius)
        })
    }
}

#[cfg(test)]
pub(crate) use fixtures::soft_rods;

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;

    fn census_of(volume: &Volume) -> Census {
        volume.surface_census_of_every_brick()
    }

    /// On a true distance the squares are the half layer's, every one, with
    /// no ghost and no hole, on the lattice's planes and off them.
    #[test]
    fn a_distance_has_no_ghosts_and_no_holes() {
        for volume in [
            ball(Vec3::ZERO, 5.0),
            ball(Vec3::new(0.13, 0.31, 0.07), 4.3),
            box_at(8.0),
            box_at(8.13),
        ] {
            let census = census_of(&volume);
            assert!(census.crossings > 1000, "{census:?}");
            assert_eq!((census.ghosts, census.holes), (0, 0), "{census:?}");
            assert_eq!(census.squares, census.half_layer, "{census:?}");
            assert_eq!((census.square_ghosts, census.square_holes), (0, 0), "{census:?}");
        }
    }

    /// A field steeper than a distance has holes in the half layer, and one
    /// shallower draws the half layer far from the surface. The squares have
    /// neither at any scale from an eighth to eight times a distance: they
    /// are asked of the crossed edges, whatever the values at their ends.
    #[test]
    fn the_squares_hold_at_any_steepness() {
        let mut steep_holes = 0;
        for scale in [0.125_f32, 0.25, 0.5, 0.8, 1.5, 2.0, 2.5, 3.0, 4.0, 6.0, 8.0] {
            let census = census_of(&scaled_ball(scale));
            if scale >= 2.5 {
                steep_holes = steep_holes.max(census.holes);
            }
            assert!(census.crossings > 1000, "scale {scale}: {census:?}");
            assert_eq!(
                (census.square_ghosts, census.square_holes),
                (0, 0),
                "scale {scale}: {census:?}"
            );
        }
        assert!(steep_holes > 100, "the steep balls had too few holes to test: {steep_holes}");
    }

    /// Soft joins of every kind leave the field near nought where the
    /// mesher draws nothing: an add in the gap between two rods, a cut in a
    /// thin skin over a cavity, a keep along the rim of a lens. The squares
    /// have no ghost and no hole at any gap, skin or overlap; joined hard,
    /// the half layer has none either.
    #[test]
    fn the_squares_hold_over_every_soft_join() {
        let mut ghosts = 0;
        let mut check = |what: &str, census: Census| {
            ghosts = ghosts.max(census.ghosts);
            assert_eq!((census.square_ghosts, census.square_holes), (0, 0), "{what}: {census:?}");
        };
        for soft in [1.0_f32, 2.0, 3.0, 4.0] {
            for step in 0..=12 {
                let gap = 1.0 + step as f32 * 0.25;
                check(&format!("add, gap {gap}, soft {soft}"), census_of(&soft_rods(gap, soft)));
            }
            for skin in [0.5_f32, 0.75, 1.0, 1.125, 1.25, 1.5, 2.0] {
                check(&format!("cut, skin {skin}, soft {soft}"), census_of(&soft_cut(skin, soft)));
            }
            for overlap in [1.0_f32, 2.0, 3.0] {
                check(
                    &format!("keep, overlap {overlap}, soft {soft}"),
                    census_of(&soft_keep(overlap, soft)),
                );
            }
        }
        // Measured: up to 56 of the half layer's squares more than a voxel
        // from any crossing, along 24 voxels of rod.
        assert!(ghosts > 40, "the soft joins made only {ghosts} ghosts of the half layer");
        let hard = census_of(&soft_rods(2.0, 0.0));
        assert_eq!((hard.ghosts, hard.holes), (0, 0), "{hard:?}");
    }

    /// No voxel within a voxel of nought by value is a ghost on a true
    /// distance, on the lattice's planes or off them; the middle of a soft
    /// join's gap is.
    #[test]
    fn a_ghost_is_one_only_where_the_field_is_not_a_distance() {
        for volume in [
            ball(Vec3::ZERO, 5.0),
            ball(Vec3::new(0.13, 0.31, 0.07), 2.1),
            box_at(8.0),
            box_at(8.13),
        ] {
            let sample = |voxel: IVec3| volume.sample_voxel(voxel);
            let (lo, hi) = volume.voxel_bounds(Vec3::splat(-12.0), Vec3::splat(12.0));
            let ghosts = voxels_of(lo, hi)
                .filter(|voxel| sample(*voxel).abs() <= 1.0 && ghost(sample, *voxel))
                .count();
            assert_eq!(ghosts, 0);
        }
        let rods = soft_rods(2.25, 3.0);
        let sample = |voxel: IVec3| rods.sample_voxel(voxel);
        // The middle of the gap is the plane x = 0.
        let middle = (-4..=4).filter(|y| ghost(sample, IVec3::new(0, *y, 0))).count();
        assert!(middle >= 5, "{middle} of the gap's middle are ghosts");
    }

    /// Planes at random tilts and offsets: no voxel within a voxel of one is
    /// a ghost, which is what [`GHOST_SLACK`] is measured on.
    #[test]
    fn no_voxel_beside_a_plane_is_a_ghost() {
        let mut seed = 12_345_u32;
        let mut random = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32
        };
        for _ in 0..2000 {
            let normal =
                Vec3::new(random() - 0.5, random() - 0.5, random() - 0.5).normalize_or(Vec3::X);
            let offset = random() * 2.0 - 1.0;
            let sample = |voxel: IVec3| voxel.as_vec3().dot(normal) - offset;
            assert!(!ghost(sample, IVec3::ZERO), "beside {normal} at {offset}");
        }
    }
}
