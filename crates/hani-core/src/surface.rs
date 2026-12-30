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
//! nought, with a vertex in each cell whose corners are not all on one
//! side. A voxel that holds exactly nought beside one inside is a crossing
//! too, the field's own word that the surface is there: on a face lying on
//! a lattice plane every voxel of the face holds it. But the catch preview
//! took for "the surface's own layer" every voxel whose stored value was
//! within half a voxel of nought, and put its square a step of that value
//! down the gradient. That is the surface only where the stored field is a
//! true distance:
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
//! And even on a true distance a square a voxel across at a point of a
//! tilted surface cannot tile it: seen on a screen, the squares overlapped
//! in zigzag rows with gaps between them, and stood off a curve like
//! scales.
//!
//! # The answer
//!
//! * The **catch preview** is the mesher's own triangles, from the mesher
//!   itself (`Volume::brick_surface_within`), tinted: see
//!   `paint/catch.rs`, `Volume::sponge_would_catch`. It is the drawn
//!   surface, so it has no ghost, no hole and no gap by construction.
//! * A voxel is a **ghost** ([`ghost`]) when it is a corner of no cell the
//!   mesher draws through and no crossing is within its stored value of it
//!   and [`GHOST_SLACK`] more: the value says the surface is near and the
//!   lattice says it is not. A corner of a drawn cell never is one, since
//!   its paint shows on the mesh. On a true distance no voxel is one
//!   (measured on planes at random and on balls).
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

/// How far from a voxel its [`foot`] reads the field, in voxels: the
/// neighbours its [`gradient`] is taken from.
pub const FOOT_REACH: i32 = 1;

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
pub(crate) fn foot_of(voxel: IVec3, value: f32, slope: Vec3) -> Option<Foot> {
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
    let corners = [
        c(0, 0, 0),
        c(1, 0, 0),
        c(0, 1, 0),
        c(1, 1, 0),
        c(0, 0, 1),
        c(1, 0, 1),
        c(0, 1, 1),
        c(1, 1, 1),
    ];
    trilinear_of(corners, f)
}

/// [`trilinear`] from the values at the corners of the cell, x first and z
/// last, and how far into the cell the point is, each way 0..=1.
#[inline]
pub(crate) fn trilinear_of(c: [f32; 8], f: Vec3) -> f32 {
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let y0 = lerp(lerp(c[0], c[1], f.x), lerp(c[2], c[3], f.x), f.y);
    let y1 = lerp(lerp(c[4], c[5], f.x), lerp(c[6], c[7], f.x), f.y);
    lerp(y0, y1, f.z)
}

/// Where the line between two values on an edge is nought, as a share of
/// the edge from the first, if the edge is crossed.
#[inline]
fn crossed(here: f32, there: f32) -> Option<f32> {
    (inside(here) != inside(there)).then(|| here / (here - there))
}

/// Whether a voxel is a corner of a cell the mesher draws through: some
/// voxel of the block of 27 about it is on the other side, which is to say
/// one of the eight cells it is a corner of has corners on both sides. The
/// mesh shows such a voxel's paint (`PaintField::rgba_weighted_at_cells`
/// blends a vertex's eight corners).
pub fn corner_of_a_drawn_cell(sample: impl Fn(IVec3) -> f32, voxel: IVec3) -> bool {
    let side = inside(sample(voxel));
    (0..27).any(|index: i32| {
        let step = IVec3::new(index % 3, index / 3 % 3, index / 9) - IVec3::ONE;
        step != IVec3::ZERO && inside(sample(voxel + step)) != side
    })
}

/// Whether a voxel that holds exactly nought is on the surface: it is a
/// corner of a cell the mesher draws through. One with nothing inside
/// round it touches the surface at a point, and the mesher draws nothing
/// there.
fn nought_on_surface(sample: &impl Fn(IVec3) -> f32, voxel: IVec3) -> bool {
    corner_of_a_drawn_cell(sample, voxel)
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

/// Whether a voxel is a ghost: it is a corner of no cell the mesher draws
/// through ([`corner_of_a_drawn_cell`]), and no lattice edge is crossed
/// within its stored value of it and [`GHOST_SLACK`] more. The value says
/// the surface is that near, and the mesher draws none there. Asked of
/// voxels within a voxel of nought by value; past that it says nothing
/// useful.
///
/// A corner of a drawn cell is never a ghost, whatever its value: the mesh
/// shows its paint. Until 2026-11-30 the slack alone decided, and on thin
/// shapes that are true distances (a plate half a voxel thick, a ball of a
/// voxel, the edge of a wedge, the tip of a cone) it called such corners
/// ghosts, and a fill there painted less than it had (the second review of
/// pull request 248).
pub fn ghost(sample: impl Fn(IVec3) -> f32, voxel: IVec3) -> bool {
    if corner_of_a_drawn_cell(&sample, voxel) {
        return false;
    }
    let here = sample(voxel);
    let reach = here.abs() + GHOST_SLACK;
    !crossing_within(&sample, voxel.as_vec3(), reach.min(1.5))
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
/// catch preview drew before issue 240, a square for each voxel of the half
/// layer. A measurement of the old drawing's faults, for the tests that
/// show a case's fault on it before they show its absence on the mesh.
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
        let near_old = Near::of(&old);
        census.holes = crossed.iter().filter(|at| !near_old.any_within(**at, 1.0)).count();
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

    /// A plate `thickness` voxels thick and 12 mm square about the origin,
    /// turned off every axis of the lattice: an exact box in its own frame.
    pub(crate) fn thin_plate(thickness: f32) -> Volume {
        let turn = glam::Quat::from_euler(glam::EulerRot::XYZ, 0.41, 0.23, 0.17);
        let half = Vec3::new(6.0, 6.0, thickness * VOXEL * 0.5);
        field(9.0, move |p| {
            let outside = (turn.inverse() * (p - Vec3::new(0.13, 0.31, 0.07))).abs() - half;
            voxels(outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0))
        })
    }

    /// The exact distance from a 2D wedge whose apex is at the origin and
    /// which opens down `-y` by `angle` degrees, at `(across, up)` with
    /// `across` not negative.
    pub(crate) fn wedge_2d(across: f32, up: f32, angle: f32) -> f32 {
        let (sin, cos) = (angle.to_radians() * 0.5).sin_cos();
        // Down the wedge's middle, and along its side.
        let q = glam::Vec2::new(across, -up);
        if q.dot(glam::Vec2::new(sin, cos)) < 0.0 { q.length() } else { q.x * cos - q.y * sin }
    }

    /// A wedge of `angle` degrees, its edge along z at y = 3.31 mm off the
    /// lattice and opening down `-y`, 10 mm long: an exact distance,
    /// extruded with its ends.
    pub(crate) fn wedge(angle: f32) -> Volume {
        field(9.0, move |p| {
            let p = p - Vec3::new(0.13, 3.31, 0.07);
            let flat = wedge_2d(p.x.abs(), p.y, angle);
            let w = glam::Vec2::new(flat, p.z.abs() - 5.0);
            voxels(w.max_element().min(0.0) + w.max(glam::Vec2::ZERO).length())
        })
    }

    /// A cone of `angle` degrees, its tip at y = 3.31 mm off the lattice and
    /// opening down `-y`: an exact distance where the box it is written in
    /// does not cut it.
    pub(crate) fn cone(angle: f32) -> Volume {
        field(9.0, move |p| {
            let p = p - Vec3::new(0.13, 3.31, 0.07);
            voxels(wedge_2d(Vec3::new(p.x, 0.0, p.z).length(), p.y, angle))
        })
    }

    /// A ball of 5 mm about the origin with three horns set into it, as a
    /// model with shapes set down on it: cones of 40 degrees, their tips
    /// 9 mm out, leaning from straight up, each cut off inside the ball.
    /// The least of their distances: the cones' sharp edges and the
    /// creases where they meet the ball are what a drybrush and a sponge
    /// are for.
    pub(crate) fn horns() -> Volume {
        let axes = [Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.7, 0.7, 0.1), Vec3::new(-0.5, 0.8, 0.4)]
            .map(Vec3::normalize);
        field(12.0, move |p| {
            let ball = p.length() - 5.0;
            let horn = axes
                .iter()
                .map(|axis| {
                    let tip = *axis * 9.0;
                    let up = (p - tip).dot(*axis);
                    let across = (p - tip - *axis * up).length();
                    wedge_2d(across, up, 40.0).max(-(up + 6.0))
                })
                .fold(f32::INFINITY, f32::min);
            voxels(ball.min(horn))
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

    /// On a true distance the half layer has no ghost and no hole, on the
    /// lattice's planes and off them: its faults there are the squares'
    /// own, which `paint/catch.rs` and the application's tests measure.
    #[test]
    fn a_distance_has_no_ghosts_and_no_holes_in_the_half_layer() {
        for volume in [
            ball(Vec3::ZERO, 5.0),
            ball(Vec3::new(0.13, 0.31, 0.07), 4.3),
            box_at(8.0),
            box_at(8.13),
        ] {
            let census = census_of(&volume);
            assert!(census.crossings > 1000, "{census:?}");
            assert_eq!((census.ghosts, census.holes), (0, 0), "{census:?}");
        }
    }

    /// The fixtures make the faults they are for: a field steeper than a
    /// distance holes in the half layer, and soft joins of every kind ghosts
    /// (an add in the gap between two rods, a cut in a thin skin over a
    /// cavity, a keep along the rim of a lens); joined hard, the half layer
    /// has neither.
    #[test]
    fn the_fixtures_make_the_faults_they_are_for() {
        let steep: usize =
            [2.5_f32, 4.0, 8.0].into_iter().map(|scale| census_of(&scaled_ball(scale)).holes).sum();
        assert!(steep > 100, "the steep balls had {steep} holes");
        let ghosts = |volume: Volume| census_of(&volume).ghosts;
        assert!(ghosts(soft_rods(2.25, 3.0)) > 20, "the soft rods");
        assert!(ghosts(soft_cut(1.125, 3.0)) > 0, "the soft cut");
        let hard = census_of(&soft_rods(2.0, 0.0));
        assert_eq!((hard.ghosts, hard.holes), (0, 0), "{hard:?}");
    }

    /// The ghosts of a volume within a voxel of nought by value, in the box
    /// of 12 mm about the origin.
    fn ghosts_of(volume: &Volume) -> Vec<IVec3> {
        let sample = |voxel: IVec3| volume.sample_voxel(voxel);
        let (lo, hi) = volume.voxel_bounds(Vec3::splat(-12.0), Vec3::splat(12.0));
        voxels_of(lo, hi)
            .filter(|voxel| sample(*voxel).abs() <= 1.0 && ghost(sample, *voxel))
            .collect()
    }

    /// Every corner of every cell the mesher itself gives a vertex.
    fn corners_of_drawn_cells(volume: &Volume) -> std::collections::HashSet<IVec3> {
        let coords: Vec<_> = volume
            .brick_coords()
            .flat_map(|coord| {
                (0..27).map(move |index: i32| {
                    let step = IVec3::new(index % 3, index / 3 % 3, index / 9) - IVec3::ONE;
                    coord.0 + step
                })
            })
            .map(|coord| (coord.z, coord.y, coord.x))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(|(z, y, x)| crate::brick::BrickCoord::new(x, y, z))
            .collect();
        let mut meshes = vec![crate::BrickMesh::default(); coords.len()];
        volume.mesh_bricks(&coords, &mut meshes);
        let mut corners = std::collections::HashSet::new();
        for cell in meshes.iter().flat_map(|mesh| mesh.cells.iter()) {
            for bit in 0..8 {
                corners.insert(*cell + IVec3::new(bit & 1, (bit >> 1) & 1, (bit >> 2) & 1));
            }
        }
        corners
    }

    /// No voxel within a voxel of nought by value is a ghost on a true
    /// distance the lattice holds, on its planes or off them, nor on balls
    /// of 0.6 to 1.6 voxels. The middle of a soft join's gap is.
    #[test]
    fn a_ghost_is_one_only_where_the_field_is_not_a_distance() {
        let mut volumes = vec![
            ball(Vec3::ZERO, 5.0),
            ball(Vec3::new(0.13, 0.31, 0.07), 2.1),
            box_at(8.0),
            box_at(8.13),
        ];
        for radius in [0.6_f32, 0.8, 1.0, 1.2, 1.4, 1.6] {
            volumes.push(ball(Vec3::new(0.13, 0.31, 0.07), radius * VOXEL));
        }
        let counts: Vec<usize> = volumes.iter().map(|volume| ghosts_of(volume).len()).collect();
        assert!(counts.iter().all(|count| *count == 0), "ghosts, shape by shape: {counts:?}");
        let rods = soft_rods(2.25, 3.0);
        let sample = |voxel: IVec3| rods.sample_voxel(voxel);
        // The middle of the gap is the plane x = 0.
        let middle = (-4..=4).filter(|y| ghost(sample, IVec3::new(0, *y, 0))).count();
        assert!(middle >= 5, "{middle} of the gap's middle are ghosts");
    }

    /// On a shape thinner or sharper than the lattice holds (a plate half a
    /// voxel thick at a tilt, the edges of wedges of 20 and 40 degrees, a
    /// cone's tip) the mesher draws the surface with holes where it slips
    /// between the lattice points, and blunts the edge and the tip: a voxel
    /// past where the drawn surface stops, and more than its value and a
    /// half from where it goes on, is a ghost, though the field is a
    /// distance. None of those is a corner of a cell the mesher draws, held
    /// against the mesher's own cells: its paint could not show. Measured:
    /// 10 on the plate, 43 on each wedge, 6 at the tip.
    #[test]
    fn a_ghost_is_never_a_corner_of_a_cell_the_mesher_draws() {
        for (what, volume) in [
            ("the plate", thin_plate(0.5)),
            ("the wedge of 20", wedge(20.0)),
            ("the wedge of 40", wedge(40.0)),
            ("the cone", cone(20.0)),
            ("the soft rods", soft_rods(2.25, 3.0)),
            ("the soft cut", soft_cut(1.125, 3.0)),
        ] {
            let ghosts = ghosts_of(&volume);
            let drawn = corners_of_drawn_cells(&volume);
            eprintln!("{what}: {} ghosts", ghosts.len());
            for voxel in ghosts {
                assert!(!drawn.contains(&voxel), "{what}: {voxel} is a ghost and a drawn corner");
            }
        }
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
