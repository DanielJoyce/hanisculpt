// SPDX-License-Identifier: AGPL-3.0-only

//! How the voxels near nought of a field stand to the surface the mesher
//! draws, counted: what `surface.rs` is the answer to, for the tests that
//! show the fault on a body before they show that it is gone.

use glam::{IVec3, Vec3};

use crate::brick::Brick;
use crate::region::FieldRegion;
#[cfg(test)]
use crate::surface::crossing_within;
use crate::surface::{crossed, gradient, nought_on_surface};
use crate::volume::Volume;

/// The voxels of the box from `lo` to `hi`.
pub(crate) fn voxels_of(lo: IVec3, hi: IVec3) -> impl Iterator<Item = IVec3> + Clone {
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
            if !matches!(self.brick(coord), Some(Brick::Dense(_))) {
                continue;
            }
            let (lo, hi) = (coord.origin(), coord.max_voxel());
            bounds = Some(bounds.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
        }
        bounds.map_or_else(Census::default, |(lo, hi)| self.surface_census(lo, hi))
    }

    /// Whether `point`, in world units, is within a voxel of a place where
    /// the surface crosses a lattice edge.
    #[cfg(test)]
    pub(crate) fn near_a_crossing(&self, point: Vec3) -> bool {
        crossing_within(|voxel| self.sample_voxel(voxel), point / self.voxel_size(), 1.0)
    }
}
