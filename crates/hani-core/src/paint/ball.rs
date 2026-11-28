// SPDX-License-Identifier: AGPL-3.0-only

//! The rolling ball: what of the surface a ball of a given size can reach,
//! and what stands proud of it. The one shape signal every paint that reads
//! the shape reads: the pooling of a glaze, a wash and a contrast, the wash
//! touch, the drybrush, the sponge, and the pictures of them.
//!
//! # Why
//!
//! On 2026-11-28 the maintainer: "The pooling / wash effect still doesn't
//! work well. Maybe AO is not a good proxy and we need something else? The
//! dry brush barely works at all. And the larger the sponge the less it
//! should get into crevices." And a photograph of speedpaint over a pale
//! undercoat on sculpts covered in folds and tentacles: every ridge pale,
//! every fold deep, the run between them smooth, fine lines as firm as broad
//! folds.
//!
//! There were two signals, both poor. The strokes read the field's curvature
//! over one cell (`signals::cell_cavity`), which sees an edge a voxel or two
//! wide and nothing broader: on a figure at a fine voxel every form is many
//! voxels across, and a drybrush found almost nothing raised. The layers
//! pooled by six rays stepped out from the surface reading only the field's
//! sign (`Volume::occlusion_at`): one ray in six shut in was already most of
//! a crease, so it was near on or off, it banded, and it drew blots where
//! bumps met.
//!
//! # What it is
//!
//! Tangent-sphere accessibility (Miller, "Efficient algorithms for local and
//! global accessibility shading", SIGGRAPH 1994), made for exactly dirt,
//! washes and polish: the morphological closing and opening of the solid by
//! a ball of radius `R`. For a point `p` of the surface:
//!
//! * **Shut in.** A ball outside the solid can sit wherever its centre is
//!   at least `R` from the surface. How far `p` is from the nearest such
//!   centre, less `R`, is how deep `p` lies under the ball rolled over the
//!   surface, the depth a liquid lies at under its meniscus: nothing on a
//!   flat or on anything convex, in a crack too narrow for the ball the
//!   crack's depth, and in a corner the depth under the fillet the ball
//!   rounds it with.
//! * **Proud.** The same inside: how far `p` is from the nearest centre at
//!   least `R` inside the surface, less `R`. Nothing on a flat or in a
//!   hollow, and on a ridge or a point sharper than the ball, how far it
//!   stands out of the ball rolled round inside the solid.
//!
//! Both are distance transforms of a level of the distance, and both are
//! worked out on the lattice of `far_field.rs` for each ball in use: a
//! point is given its distance to the nearest centre the eight nodes round
//! it hold.
//!
//! **What was tried first, and dropped.** The plain test: set the ball
//! against `p` along its normal, `c = p + n R`, and read `R - d(c)`. It reads
//! a point on the floor beside a wall as deep as the ball is wide, where the
//! ball rounding the corner leaves it shallow, so a crease read darker beside
//! its foot than in it. Then that test walked on: the ball stepped up the
//! distance's gradient until it fit (sphere tracing). It reached the right
//! depth in a corner and in a trench too narrow for the ball, 1.226 mm where
//! a 2 mm ball resting on the lips of a 2 mm trench lies 1.23 mm above its
//! floor, but on the middle plane of a slot the distance has no slope and
//! the walk stalled, and where it ended depended on its path: two balls two
//! parts in a hundred apart read 0.65 and 1.10 mm in the same slot. The
//! distance transform has no path.
//!
//! # Where the distance comes from
//!
//! The field knows the distance for three voxels either side of the surface
//! and no further, and a ball asks it `R` out. It is read from a
//! [`FarField`]: the distance to the surface itself, on a lattice a quarter
//! to an eighth of the ball's radius apart (and never finer than the voxel), as
//! far out as the ball asks. A lattice half the radius apart was tried, an
//! eighth of the nodes: the level the ball's centre reaches is cut along
//! the lattice's edges, and that coarse it put the floor of a trench under
//! a ball of 2 mm 0.06 mm out, more as the ball grew than as it shrank. `far_field.rs` says why the form pyramid, which
//! the plan meant this to read, does not answer the question, measured.
//!
//! On a plane every node reads the plane's distance and every level of it
//! is a plane, whatever its tilt and phase against the lattice, so a flat
//! face is neither shut in nor proud at any radius. What is left over is a
//! few thousandths of a millimetre, and [`FLAT_SLACK`] of the voxel is taken
//! off both answers so that it reads as nothing.
//!
//! # Kept, and how fresh
//!
//! Painting does not change the shape, so a volume keeps one [`Relief`] for
//! paint ([`Volume::relief`]): not saved, not in undo, built the first time a
//! pooling layer is put together or a gated stroke begins, with only the
//! lattices and the balls in use, and good until the field changes. While a
//! stroke is open the relief as it stood is read, stale near the edit, and
//! when the stroke ends it is built again and the pooling layers are put
//! together again near the edit. See [`Volume::refresh_relief`].

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use contracts::debug_ensures;
use glam::Vec3;

use crate::paint::far_field::{Closing, FarField, Region};
use crate::volume::Volume;

/// How much of the field's voxel is taken off what a ball finds, so that
/// the few thousandths of a millimetre a flat reads read as nothing.
pub const FLAT_SLACK: f32 = 0.05;

/// The radius of a ball over its lattice's spacing is at least this (where
/// the voxel allows), so a lattice is as coarse as it can be and still find
/// the ball's centres finely enough. Tried and dropped, both measured: at a
/// half, a ridge under a ball of a millimetre read 0.285 mm proud of 0.3 and
/// a trench's floor moved 0.08 mm as the ball grew by a hair; at a third in
/// steps of an eighth of an octave (five times faster for a small ball on a
/// fine field), a trench and its mirror image read 0.09 mm apart and a
/// rounded edge a fifth of a millimetre proud of itself; at a third in
/// octaves, a trench's floor read 0.06 and 0.39 mm for radii either side
/// of a change of lattice, where 0.14 and 0.23 are right.
const NODES_A_RADIUS: f32 = 4.0;

/// Lattices are spaced in octaves: the voxel times a power of two, from a
/// quarter of the radius to an eighth.
const LATTICE_STEPS_AN_OCTAVE: f32 = 1.0;

/// Radii are taken to the nearest sixteenth of an octave, about four parts
/// in a hundred, so that a brush resized by a hair reads the closing it
/// had and a drag of the size does not build one for every step.
const STEPS_AN_OCTAVE: f32 = 16.0;

/// What a ball found at a point of the surface, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rolled {
    /// How deep the point lies under the ball rolled over the surface from
    /// outside: nought where the ball touches it.
    pub shut_mm: f32,
    /// How far the point stands out of the ball rolled round inside the
    /// solid: nought where the ball touches it.
    pub proud_mm: f32,
}

/// The distance to one volume's surface, as far out as the balls in use
/// ask, on the lattices they read it from, and the closings of the solid
/// by each of those balls.
#[derive(Clone)]
pub struct Relief {
    /// The fine voxel, millimetres.
    voxel: f32,
    /// By `j`: the lattice of spacing `voxel * 2^j`, if a ball has asked
    /// for it. Each shared, so that a relief given another ball holds what
    /// it had and a reader of the older one keeps what it holds.
    fields: Vec<Option<Arc<FarField>>>,
    /// By radius, as [`quantised`]: the closing and opening by that ball.
    closings: Vec<(f32, Arc<Closing>)>,
    /// The field's generation it was built from. See [`Volume::relief`].
    generation: u64,
}

/// Which lattice a ball of `radius_mm` reads, over a field of `voxel` mm:
/// `j` for a spacing of [`spacing_of`] `j`, the coarsest no coarser than a
/// [`NODES_A_RADIUS`]th of the radius and no finer than the voxel.
fn lattice_for(voxel: f32, radius_mm: f32) -> usize {
    let octaves = (radius_mm / (NODES_A_RADIUS * voxel)).log2();
    (octaves * LATTICE_STEPS_AN_OCTAVE + 1e-4).floor().max(0.0) as usize
}

/// The spacing of lattice `j` over a field of `voxel` mm.
fn spacing_of(voxel: f32, j: usize) -> f32 {
    voxel * (j as f32 / LATTICE_STEPS_AN_OCTAVE).exp2()
}

/// How far off the surface a ball of `radius_mm` reads the distance, on a
/// lattice of `spacing`: past its radius by a node and a half, so that
/// every edge the level at the radius crosses has both its ends. (Three
/// nodes, the first reach, held a third as many nodes again and found
/// nothing more.)
fn reach_for(radius_mm: f32, spacing: f32) -> f32 {
    radius_mm + 1.5 * spacing
}

/// `radius_mm` to the nearest of [`STEPS_AN_OCTAVE`].
fn quantised(radius_mm: f32) -> f32 {
    ((radius_mm.max(1e-3).log2() * STEPS_AN_OCTAVE).round() / STEPS_AN_OCTAVE).exp2()
}

impl Relief {
    /// A relief of `volume` for a ball of `radius_mm`.
    pub fn build(volume: &Volume, radius_mm: f32) -> Self {
        Self {
            voxel: volume.voxel_size(),
            fields: Vec::new(),
            closings: Vec::new(),
            generation: volume.field_generation(),
        }
        .with(volume, radius_mm)
    }

    /// This relief, with what a ball of `radius_mm` reads too.
    fn with(&self, volume: &Volume, radius_mm: f32) -> Self {
        let radius = quantised(radius_mm);
        let mut fields = self.fields.clone();
        let j = lattice_for(self.voxel, radius);
        if fields.len() <= j {
            fields.resize(j + 1, None);
        }
        let spacing = spacing_of(self.voxel, j);
        let reach = reach_for(radius, spacing);
        let field = match &fields[j] {
            Some(held) if held.reach() >= reach => held.clone(),
            held => {
                let wanted = held.as_ref().map_or(reach, |held| held.reach().max(reach));
                Arc::new(FarField::build(volume, spacing, wanted))
            }
        };
        fields[j] = Some(field.clone());
        let mut closings = self.closings.clone();
        closings.retain(|(held, _)| *held != radius);
        closings.push((radius, Arc::new(field.closing(radius))));
        Self { voxel: self.voxel, fields, closings, generation: self.generation }
    }

    /// This relief, worked out again round `changed` from the field as it
    /// is now, for the balls it holds: the pooling's ball and the two read
    /// last besides it, so that a session of many brush sizes does not keep
    /// a closing for every one. A lattice patched so often that it holds
    /// more points unread than read is built whole again.
    fn refreshed(self, volume: &Volume, changed: Region, pooling_mm: f32) -> Self {
        let pooling = quantised(pooling_mm);
        let mut closings = self.closings;
        let others = closings.iter().filter(|(radius, _)| *radius != pooling).count();
        let mut skipped = 0;
        closings.retain(|(radius, _)| {
            let keep = *radius == pooling || skipped + 2 >= others;
            skipped += usize::from(*radius != pooling && !keep);
            keep
        });
        let mut fields: Vec<Option<Arc<FarField>>> = vec![None; self.fields.len()];
        let mut written: Vec<Option<Region>> = vec![None; self.fields.len()];
        for (radius, _) in &closings {
            let j = lattice_for(self.voxel, *radius);
            if fields[j].is_some() {
                continue;
            }
            let Some(held) = self.fields[j].clone() else {
                continue;
            };
            let mut field = Arc::unwrap_or_clone(held);
            if field.worn() {
                field = FarField::build(volume, spacing_of(self.voxel, j), field.reach());
            } else {
                written[j] = Some(field.patch(volume, changed));
            }
            fields[j] = Some(Arc::new(field));
        }
        let closings = closings
            .into_iter()
            .filter_map(|(radius, closing)| {
                let j = lattice_for(self.voxel, radius);
                let field = fields[j].as_ref()?;
                let closing = match written[j] {
                    Some(region) => {
                        let mut closing = Arc::unwrap_or_clone(closing);
                        field.patch_closing(&mut closing, region);
                        if closing.worn() { field.closing(radius) } else { closing }
                    }
                    None => field.closing(radius),
                };
                Some((radius, Arc::new(closing)))
            })
            .collect();
        let refreshed =
            Self { voxel: self.voxel, fields, closings, generation: volume.field_generation() };
        if refreshed.reaches(pooling_mm) { refreshed } else { refreshed.with(volume, pooling_mm) }
    }

    /// The closing a ball of `radius_mm` reads, if this relief has it.
    fn closing_for(&self, radius_mm: f32) -> Option<&Closing> {
        let radius = quantised(radius_mm);
        self.closings.iter().find(|(held, _)| *held == radius).map(|(_, closing)| &**closing)
    }

    /// Whether this relief answers for a ball of `radius_mm` as it is.
    fn reaches(&self, radius_mm: f32) -> bool {
        self.closing_for(radius_mm).is_some()
    }

    /// Bytes its lattices and closings hold between them.
    pub fn resident_bytes(&self) -> usize {
        self.fields.iter().flatten().map(|field| field.resident_bytes()).sum::<usize>()
            + self.closings.iter().map(|(_, closing)| closing.resident_bytes()).sum::<usize>()
    }

    /// How many balls it answers for.
    pub fn ball_count(&self) -> usize {
        self.closings.len()
    }

    /// What a ball of `radius_mm` finds at `at_mm`, a point of the surface.
    /// See the module documentation. A relief that was not built for a
    /// ball this size, or a point further off the surface than it holds,
    /// finds nothing.
    #[debug_ensures(ret.shut_mm >= 0.0 && ret.proud_mm >= 0.0, "a depth is not negative")]
    #[debug_ensures(ret.shut_mm.is_finite() && ret.proud_mm.is_finite(), "a depth is a number")]
    pub fn rolled(&self, at_mm: Vec3, radius_mm: f32) -> Rolled {
        let Some((shut, proud)) =
            self.closing_for(radius_mm).and_then(|closing| closing.depths(at_mm))
        else {
            return Rolled::default();
        };
        let slack = FLAT_SLACK * self.voxel;
        Rolled { shut_mm: (shut - slack).max(0.0), proud_mm: (proud - slack).max(0.0) }
    }
}

/// The relief a volume keeps for paint. See [`Volume::relief`].
#[derive(Default)]
pub(crate) struct ReliefCache {
    kept: Mutex<Option<Arc<Relief>>>,
    /// Whether one is kept: read on every write to the field, which only
    /// notes what it touched while there is a relief to refresh.
    held: AtomicBool,
}

impl ReliefCache {
    pub(crate) fn is_held(&self) -> bool {
        self.held.load(Ordering::Relaxed)
    }

    fn take(&self) -> Option<Arc<Relief>> {
        self.kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }

    /// The kept relief, no longer kept: so that, read by no one else, it
    /// is worked on in place.
    fn take_out(&self) -> Option<Arc<Relief>> {
        self.kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take()
    }

    fn keep(&self, relief: Option<Arc<Relief>>) {
        self.held.store(relief.is_some(), Ordering::Relaxed);
        *self.kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = relief;
    }
}

impl Volume {
    /// The distance to the surface as far out as a ball of `radius_mm`
    /// reads it, built if it has to be.
    ///
    /// Built from the field as it is now unless one is kept from the same
    /// field. **While a stroke is open the kept one is read however stale**:
    /// a sculpt stroke over a wash would otherwise rebuild it a stamp, and
    /// "a wash that lagged a second behind every stroke would be worse than
    /// none" (`docs/STUDIO-PLAN.md`, 8.6). The stroke's end builds it again
    /// ([`Volume::refresh_relief`]).
    pub fn relief(&self, radius_mm: f32) -> Arc<Relief> {
        let kept = self.relief_cache().take();
        let fresh = |relief: &Relief| relief.generation == self.field_generation();
        let relief = match kept {
            Some(relief)
                if relief.reaches(radius_mm) && (fresh(&relief) || self.is_recording()) =>
            {
                return relief;
            }
            Some(relief) if fresh(&relief) || self.is_recording() => {
                Arc::new(relief.with(self, radius_mm))
            }
            _ => Arc::new(Relief::build(self, radius_mm)),
        };
        self.relief_cache().keep(Some(relief.clone()));
        relief
    }

    /// Work the kept relief out again if the field has changed under it,
    /// round what changed, and mark for putting together again every brick
    /// a pooling layer has paint in near it: what a stroke's end does, and
    /// what the stack does before it is put together outside a stroke.
    ///
    /// A relief is kept only while a layer reads the shape; with none, the
    /// stale one is let go and the next reader builds what it needs.
    /// Round what changed and not whole: a whole build of a figure 30 mm
    /// tall at a tenth of a millimetre a voxel took a second, and a
    /// stroke's end waited for it (`docs/PERFORMANCE.md`).
    pub(crate) fn refresh_relief(&mut self) {
        if self.is_recording() {
            return;
        }
        let Some(kept) = self.relief_cache().take() else {
            return;
        };
        if kept.generation == self.field_generation() {
            return;
        }
        if !self.layers_read_the_shape() {
            self.relief_cache().keep(None);
            self.forget_field_touched();
            return;
        }
        // Held by no one else now, so that it is worked on in place.
        drop(kept);
        let pooling = self.pooling_reach();
        let rebuilt = match (self.relief_cache().take_out(), self.field_touched_region()) {
            (Some(kept), Some(changed)) => {
                Arc::unwrap_or_clone(kept).refreshed(self, changed, pooling)
            }
            _ => Relief::build(self, pooling),
        };
        self.relief_cache().keep(Some(Arc::new(rebuilt)));
        let reach_mm = reach_for(self.pooling_reach(), self.voxel_size()) * 2.0;
        self.restack_near_touched(reach_mm);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brick::{INSIDE, OUTSIDE};
    use proptest::prelude::*;

    /// A slab: solid below a plane through `point`, at any tilt and phase,
    /// built from the plane's own distance so the field is exact.
    fn slab(voxel: f32, normal: Vec3, point: Vec3, half: f32) -> Volume {
        let mut volume = Volume::new(voxel);
        volume.edit_box(Vec3::splat(-half), Vec3::splat(half), |position, _| {
            ((position - point).dot(normal) / voxel).clamp(INSIDE, OUTSIDE)
        });
        volume.take_dirty(&mut Vec::new());
        volume
    }

    /// The surface point nearest `near`, by stepping down the field.
    fn on_surface(volume: &Volume, near: Vec3) -> (Vec3, Vec3) {
        let mut at = near;
        for _ in 0..12 {
            let normal = volume.gradient_world(at);
            at -= normal * volume.sample_world(at) * volume.voxel_size();
        }
        (at, volume.gradient_world(at))
    }

    /// A trench `width` mm wide and `depth` deep along z in the top of a
    /// slab at y = 0, with square walls.
    fn trench(voxel: f32, width: f32, depth: f32) -> Volume {
        let mut volume = Volume::new(voxel);
        // Long enough along the trench that a ball rolled into it at the
        // middle never reaches the box's ends, where the field stops short
        // of a closed surface.
        let reach = Vec3::new(9.0, 7.0, 5.5);
        volume.edit_box(-reach, reach, move |position, _| {
            let slab = position.y;
            let cut = (position.x.abs() - width * 0.5).max(-depth - position.y);
            (slab.max(-cut) / voxel).clamp(INSIDE, OUTSIDE)
        });
        volume.take_dirty(&mut Vec::new());
        volume
    }

    #[test]
    fn a_flat_face_is_neither_shut_in_nor_proud() {
        // The no-banding rule, the one that matters most: on a plane, at any
        // tilt and any phase against the lattice, at radii from a voxel to
        // many, nothing is found.
        let tilts = [
            Vec3::Y,
            Vec3::new(1.0, 0.37, 0.0).normalize(),
            Vec3::new(0.61, 0.52, 0.83).normalize(),
            Vec3::new(-0.2, 1.0, 0.45).normalize(),
        ];
        let voxel = 0.25;
        let mut worst: f32 = 0.0;
        for normal in tilts {
            for step in 0..3 {
                let point = normal * (step as f32 * 0.093);
                let volume = slab(voxel, normal, point, 4.0);
                let across = normal.any_orthonormal_vector();
                let along = normal.cross(across);
                for radius in [0.25, 0.8, 1.6] {
                    let relief = volume.relief(radius);
                    for a in -2..=2 {
                        for b in -2..=2 {
                            let at = point + across * (a as f32 * 0.71) + along * (b as f32 * 0.53);
                            let found = relief.rolled(at, radius);
                            worst = worst.max(found.shut_mm).max(found.proud_mm);
                        }
                    }
                }
            }
        }
        assert_eq!(worst, 0.0, "a flat face read {worst} mm");
    }

    #[test]
    fn a_ball_much_smaller_than_a_trench_reaches_its_floor_and_a_larger_does_not() {
        // A trench 2 mm wide and 1.5 deep. At its floor's middle a ball of
        // 0.3 mm sits on the floor; one of 2 mm rests on the lips with its
        // lowest point 0.27 mm below them, 1.23 mm above the floor.
        let volume = trench(0.125, 2.0, 1.5);
        let (floor, normal) = on_surface(&volume, Vec3::new(0.0, -1.5, 0.0));
        assert!(normal.y > 0.95, "the floor faces {normal}");
        let small = volume.relief(0.3).rolled(floor, 0.3);
        let large = volume.relief(2.0).rolled(floor, 2.0);
        assert!(small.shut_mm < 0.02, "a small ball is held {} mm off the floor", small.shut_mm);
        assert!(
            (large.shut_mm - 1.23).abs() < 0.1,
            "a large ball is held {} mm off it, where it rests 1.23 mm off",
            large.shut_mm
        );
        // The lip of the trench is proud of a ball rounder than its corner.
        let (lip, _) = on_surface(&volume, Vec3::new(1.05, 0.05, 0.0));
        let found = volume.relief(1.0).rolled(lip, 1.0);
        assert!(found.proud_mm > 0.1, "the lip stands only {} mm proud", found.proud_mm);
        // A few hundredths of a millimetre: the corner is a cone of distance
        // that the lattice interpolates between nodes a quarter apart.
        assert!(found.shut_mm < 0.03, "the lip is shut in by {}", found.shut_mm);
    }

    #[test]
    fn a_ridge_is_proud_and_a_groove_is_not() {
        // A ridge along z, a round rod half sunk into a slab, and a groove
        // the same shape cut into one. A ball rounder than the rod stands
        // it proud by most of its height, and lies in the groove as deep.
        let voxel = 0.125;
        let rod = 0.5;
        let make = |sign: f32| {
            let mut volume = Volume::new(voxel);
            let reach = Vec3::new(5.0, 4.0, 2.0);
            volume.edit_box(-reach, reach, move |position, _| {
                let slab = position.y;
                let round = Vec3::new(position.x, position.y, 0.0).length() - rod;
                let d = if sign > 0.0 { slab.min(round) } else { slab.max(-round) };
                (d / voxel).clamp(INSIDE, OUTSIDE)
            });
            volume.take_dirty(&mut Vec::new());
            volume
        };
        let (ridge, groove) = (make(1.0), make(-1.0));
        let top = on_surface(&ridge, Vec3::new(0.0, rod + 0.1, 0.0));
        let bottom = on_surface(&groove, Vec3::new(0.0, -rod - 0.1, 0.0));
        let on_ridge = ridge.relief(1.0).rolled(top.0, 1.0);
        let in_groove = groove.relief(1.0).rolled(bottom.0, 1.0);
        assert!(on_ridge.proud_mm > 0.3, "the ridge stands {} mm proud", on_ridge.proud_mm);
        assert_eq!(on_ridge.shut_mm, 0.0);
        assert!(in_groove.shut_mm > 0.3, "the groove is {} mm shut in", in_groove.shut_mm);
        assert_eq!(in_groove.proud_mm, 0.0);
        // Mirror images: the ridge's height is the groove's depth.
        assert!((on_ridge.proud_mm - in_groove.shut_mm).abs() < 0.03, "{on_ridge:?} {in_groove:?}");
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 16, ..ProptestConfig::default() })]

        /// What reaches the floor of a trench never rises as the ball
        /// grows: a larger ball is held off at least as far. And it is
        /// continuous in the radius, across a change of lattice.
        #[test]
        fn a_larger_ball_is_never_nearer_the_floor(
            width in 0.6f32..3.0,
            depth in 0.5f32..2.0,
            across in -0.4f32..0.4,
            radius in 0.25f32..2.5,
        ) {
            let volume = trench(0.125, width, depth);
            let (at, _) = on_surface(&volume, Vec3::new(across * width, -depth, 0.0));
            let read = |radius: f32| volume.relief(radius).rolled(at, radius).shut_mm;
            let (a, b) = (read(radius), read(radius * 1.1));
            // To within what the lattice reads (see below): over a trench
            // with square lips the distance has a crest that the lattice
            // reads by a line under it, up to a tenth of the radius out.
            prop_assert!(b >= a - (0.03 + 0.1 * radius), "{a} at {radius} then {b}");
            // Continuous, to within what the lattice reads a ball's centres
            // to: two percent more radius moves the answer by an eighth of
            // the radius at most. (In a corner a ball rounds, the centres
            // nearest a point are read by their tangent planes, a fillet
            // curves off them, and the answer is up to a twentieth of the
            // radius out either way, measured; two balls a step of the
            // radius apart can fall either side.)
            let c = read(radius * 1.02);
            prop_assert!((c - a).abs() < 0.03 + radius * 0.125, "{a} then {c}");
        }

        /// A mirror image reads the same, to within six hundredths of a
        /// millimetre: the lattice is symmetric about the trench, and the flood
        /// settles a tie between two points as near by which came first (0.056
        /// mm apart was found, by the floor of a crease). The
        /// trench and its mirror across its own middle, at mirrored points.
        #[test]
        fn mirror_images_agree(across in 0.0f32..0.9, radius in 0.25f32..2.0) {
            let volume = trench(0.125, 2.0, 1.2);
            let relief = volume.relief(radius);
            let here = on_surface(&volume, Vec3::new(across, -1.2, 0.0));
            let there = on_surface(&volume, Vec3::new(-across, -1.2, 0.0));
            let a = relief.rolled(here.0, radius);
            let b = relief.rolled(there.0, radius);
            prop_assert!((a.shut_mm - b.shut_mm).abs() < 0.06, "{a:?} and {b:?}");
            prop_assert!((a.proud_mm - b.proud_mm).abs() < 0.06, "{a:?} and {b:?}");
        }
    }

    #[test]
    fn the_lattice_follows_the_radius() {
        assert_eq!(lattice_for(0.25, 0.25), 0);
        assert_eq!(lattice_for(0.25, 1.9), 0);
        assert_eq!(lattice_for(0.25, 2.0), 1);
        assert_eq!(lattice_for(0.25, 4.0), 2);
        assert_eq!(lattice_for(0.03, 4.0), 5);
        // Never coarser than a quarter of the radius, and where the voxel
        // allows, no finer than an eighth.
        for radius in [0.3, 0.9, 1.7, 3.3, 7.1] {
            let spacing = spacing_of(0.1, lattice_for(0.1, radius));
            assert!(
                spacing == 0.1 || spacing <= radius / NODES_A_RADIUS + 1e-5,
                "{radius}: {spacing}"
            );
            assert!(
                spacing == 0.1 || spacing * 2.0 > radius / NODES_A_RADIUS,
                "{radius}: {spacing}"
            );
        }
    }

    #[test]
    fn a_relief_is_kept_until_the_field_changes() {
        let mut volume = Volume::new(0.25);
        volume.seed_sphere(Vec3::ZERO, 3.0);
        let one = volume.relief(1.0);
        assert!(Arc::ptr_eq(&one, &volume.relief(1.0)), "asked twice, built twice");
        // A stroke reads it stale; once the stroke is over it is fresh.
        volume.begin_stroke();
        volume.seed_sphere(Vec3::new(2.0, 0.0, 0.0), 2.0);
        assert!(Arc::ptr_eq(&one, &volume.relief(1.0)), "rebuilt inside a stroke");
        drop(volume.end_stroke());
        assert!(!Arc::ptr_eq(&one, &volume.relief(1.0)), "stale after the stroke");
    }

    /// A relief worked out again round an edit reads what one built whole
    /// from the edited field reads: in the fold the edit made, beside it,
    /// and far from it, where a stale relief would read the field before.
    #[test]
    fn a_relief_patched_round_an_edit_reads_as_one_built_whole() {
        let voxel = 0.25;
        let mut volume = trench(voxel, 1.6, 1.0);
        let radius = 1.0;
        let before = Relief::build(&volume, radius);
        // A rod laid along the slab beside the trench: a new fold at its
        // foot, and the trench's own lip changed near it.
        let (lo, hi) = (Vec3::new(0.0, -0.5, -3.0), Vec3::new(4.0, 2.0, 3.0));
        volume.edit_box(lo, hi, |p, old| {
            let rod = Vec3::new(p.x - 2.2, p.y, 0.0).length() - 0.9;
            old.min(rod / voxel).clamp(INSIDE, OUTSIDE)
        });
        let changed = Region { lo, hi };
        let patched = before.refreshed(&volume, changed, radius);
        let whole = Relief::build(&volume, radius);
        let mut worst: f32 = 0.0;
        let mut deepest: f32 = 0.0;
        for x in -32..=32 {
            for z in [-1.3, 0.2, 2.1] {
                let (at, _) = on_surface(&volume, Vec3::new(x as f32 * 0.21, 0.6, z));
                let (a, b) = (patched.rolled(at, radius), whole.rolled(at, radius));
                worst =
                    worst.max((a.shut_mm - b.shut_mm).abs()).max((a.proud_mm - b.proud_mm).abs());
                deepest = deepest.max(b.shut_mm);
            }
        }
        assert!(deepest > 0.3, "the fold at the rod's foot reads {deepest}");
        assert!(worst < 0.01, "patched and whole differ by {worst} mm");
    }
}
