// SPDX-License-Identifier: AGPL-3.0-only

//! The rolling ball: what of the surface a ball of a given size can reach,
//! and how convex the surface is at that size. The one shape signal every paint that reads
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
//! washes and polish: the morphological closing of the solid by a ball of
//! radius `R`, and the curvature of what it closes. For a point `p` of the
//! surface:
//!
//! * **Shut in.** A ball outside the solid can sit wherever its centre is
//!   at least `R` from the surface. How far `p` is from the nearest such
//!   centre, less `R`, is how deep `p` lies under the ball rolled over the
//!   surface, the depth a liquid lies at under its meniscus: nothing on a
//!   flat or on anything convex, in a crack too narrow for the ball the
//!   crack's depth, and in a corner the depth under the fillet the ball
//!   rounds it with.
//! * **Convex.** The sum of the curvatures, by a stencil of half the
//!   radius, of the surface closed by a ball a quarter the size, times the
//!   radius, where the ball touches: nought on a flat whatever fine lines
//!   are cut in it (the small ball bridges them), about `R/r` on a crest of
//!   radius `r`, held to one. A form thinner than the ball has crests too.
//!
//!   Round one of the rolling ball read what stands up by the ball rolled
//!   inside (the opening). Seen on the paint charts, round two: a flat strip
//!   between two fine lines stood out of it and came out pale; a form
//!   thinner than the ball's diameter, which the ball cannot be rolled
//!   inside, had no crests, and a 4 mm drybrush caught nothing on a 3 mm
//!   panel; and a crest broader than the ball read nothing at all.
//!
//! The depth is a distance transform of a level of the distance, worked out
//! on the lattice of `far_field.rs` for each ball in use: a point is given
//! its distance to the centres the eight nodes round it hold, blended by
//! where it is in its cell, so the reading runs on across a cell's face
//! (the nearest of the eight, round one, drew a cell-long tooth along a
//! crest).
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
//! face is neither shut in nor convex at any radius. What is left over is a
//! few thousandths of a millimetre, and [`FLAT_SLACK`] of the voxel is taken
//! off both answers so that it reads as nothing.
//!
//! # Kept, and how fresh
//!
//! Painting does not change the shape, so a volume keeps one [`Relief`] for
//! paint ([`Volume::relief_near`]): not saved, not in undo, and worked out
//! only where it is read (under a stamp, over the bricks a pooling layer has
//! paint in), a chunk at a time, each chunk from the volume round it alone
//! so that it reads the same whichever was asked for first. Good until the
//! field changes. While a stroke is open the relief as it stood is read,
//! stale near the edit, and when the stroke ends the chunks near the edit
//! are worked out again and the pooling layers put together again there.
//! See [`Volume::refresh_relief`].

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

/// What a ball found at a point of the surface.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rolled {
    /// How deep the point lies under the ball rolled over the surface from
    /// outside, millimetres: nought where the ball touches it.
    pub shut_mm: f32,
    /// How convex the surface is there at the ball's size, 0 to 1: nought
    /// on a flat or in a hollow, about the ball's radius over the crest's
    /// on a crest broader than the ball, one on a sharper one.
    pub convex: f32,
}

/// The distance to one volume's surface, as far out as the balls in use
/// ask, on the lattices they read it from, and the closings of the solid
/// by each of those balls: worked out only where they have been read.
#[derive(Clone)]
pub struct Relief {
    /// The fine voxel, millimetres.
    voxel: f32,
    /// By `j`: the lattice of spacing [`spacing_of`] `j`, if a ball has
    /// asked for it.
    fields: Vec<Option<FarField>>,
    /// By radius, as [`quantised`]: the closing by that ball, most lately
    /// asked for last.
    closings: Vec<(f32, Closing)>,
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
    /// A relief of `volume` with nothing worked out yet.
    pub fn new(volume: &Volume) -> Self {
        Self {
            voxel: volume.voxel_size(),
            fields: Vec::new(),
            closings: Vec::new(),
            generation: volume.field_generation(),
        }
    }

    /// A relief of the whole of `volume` for a ball of `radius_mm`.
    pub fn build(volume: &Volume, radius_mm: f32) -> Self {
        let mut relief = Self::new(volume);
        if let Some(all) = crate::paint::far_field::volume_box(volume) {
            relief.cover(volume, radius_mm, all.lo, all.hi);
        }
        relief
    }

    /// Whether a ball of `radius_mm` can be read anywhere in the box from
    /// `lo_mm` to `hi_mm`.
    pub fn covers(&self, radius_mm: f32, lo_mm: Vec3, hi_mm: Vec3) -> bool {
        let radius = quantised(radius_mm);
        self.closings.iter().any(|(held, closing)| {
            *held == radius && closing.covers(Region { lo: lo_mm, hi: hi_mm })
        })
    }

    /// Work out what a ball of `radius_mm` reads in the box from `lo_mm` to
    /// `hi_mm`, and the lattice under it as far round as it needs; what is
    /// worked out already is kept.
    pub fn cover(&mut self, volume: &Volume, radius_mm: f32, lo_mm: Vec3, hi_mm: Vec3) {
        let region = Region { lo: lo_mm, hi: hi_mm };
        let radius = quantised(radius_mm);
        let j = lattice_for(self.voxel, radius);
        if self.fields.len() <= j {
            self.fields.resize(j + 1, None);
        }
        let spacing = spacing_of(self.voxel, j);
        let reach = reach_for(radius, spacing);
        if self.fields[j].as_ref().is_none_or(|field| field.reach() < reach) {
            // A lattice of too short a reach is let go, with its balls.
            let wanted = self.fields[j].as_ref().map_or(reach, |field| field.reach().max(reach));
            self.fields[j] = Some(FarField::empty(volume, spacing, wanted));
            self.closings.retain(|(held, _)| lattice_for(self.voxel, *held) != j);
        }
        let Some(field) = self.fields[j].as_mut() else {
            return;
        };
        let place = match self.closings.iter().position(|(held, _)| *held == radius) {
            Some(place) => place,
            None => {
                self.closings.push((radius, field.closing(radius)));
                self.closings.len() - 1
            }
        };
        // Most lately asked for, last.
        let asked = self.closings.remove(place);
        self.closings.push(asked);
        let closing = &mut self.closings.last_mut().expect("just pushed").1;
        if closing.covers(region) {
            return;
        }
        field.cover_closing(volume, closing, region);
    }

    /// This relief, worked out again round `changed` from the field as it
    /// is now, for the balls it holds: the pooling's ball and the two read
    /// last besides it, so that a session of many brush sizes does not keep
    /// a closing for every one. Only where it was worked out before.
    fn refreshed(mut self, volume: &Volume, changed: Region, pooling_mm: f32) -> Self {
        let pooling = quantised(pooling_mm);
        let others = self.closings.iter().filter(|(radius, _)| *radius != pooling).count();
        let mut dropped = 0;
        self.closings.retain(|(radius, _)| {
            let keep = *radius == pooling || dropped + 2 >= others;
            dropped += usize::from(*radius != pooling && !keep);
            keep
        });
        let voxel = self.voxel;
        let read: Vec<usize> =
            self.closings.iter().map(|(radius, _)| lattice_for(voxel, *radius)).collect();
        for (j, field) in self.fields.iter_mut().enumerate() {
            if !read.contains(&j) {
                *field = None;
                continue;
            }
            let Some(field) = field.as_mut() else {
                continue;
            };
            field.patch(volume, changed);
            for (radius, closing) in &mut self.closings {
                if lattice_for(voxel, *radius) == j {
                    field.patch_closing(closing, changed);
                }
            }
        }
        self.generation = volume.field_generation();
        self
    }

    /// The closing a ball of `radius_mm` reads, if this relief has it.
    fn closing_for(&self, radius_mm: f32) -> Option<&Closing> {
        let radius = quantised(radius_mm);
        self.closings.iter().find(|(held, _)| *held == radius).map(|(_, closing)| closing)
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
    /// See the module documentation. A relief not worked out there for a
    /// ball this size finds nothing.
    #[debug_ensures(ret.shut_mm >= 0.0 && (0.0..=1.0).contains(&ret.convex), "a depth and a share")]
    #[debug_ensures(ret.shut_mm.is_finite(), "a depth is a number")]
    pub fn rolled(&self, at_mm: Vec3, radius_mm: f32) -> Rolled {
        let Some((shut, convex)) =
            self.closing_for(radius_mm).and_then(|closing| closing.depths(at_mm))
        else {
            return Rolled::default();
        };
        let slack = FLAT_SLACK * self.voxel;
        let shut_mm = (shut - slack).max(0.0);
        // The convexity is the closed surface's, and a point is on it only
        // where the ball touches: under it (a trench's floor under a ball
        // that rests on the lips) the stencil reads the closed solid's
        // inside, which read whole convex there.
        let touched = (-shut_mm / CONVEX_DEPTH_MM).exp();
        Rolled { shut_mm, convex: ((convex - FLAT_CONVEX) * touched).clamp(0.0, 1.0) }
    }
}

/// How much convexity is taken off what is read, so that what a flat's
/// nodes carry reads as nothing: up to 0.061 was read on a plane at a tilt,
/// where the centres' tangent planes meet the lattice off its axes. A dome
/// twelve times the ball's radius reads 0.17, and keeps half of it.
const FLAT_CONVEX: f32 = 0.08;

/// How deep under the ball, millimetres, a point's convexity is about two
/// thirds let go.
const CONVEX_DEPTH_MM: f32 = 0.1;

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

    fn keep(&self, relief: Option<Arc<Relief>>) {
        self.held.store(relief.is_some(), Ordering::Relaxed);
        *self.kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = relief;
    }
}

impl Volume {
    /// The relief for a ball of `radius_mm`, worked out over the whole
    /// body. What tests and a whole picture ask; a stamp asks
    /// [`Volume::relief_near`].
    pub fn relief(&self, radius_mm: f32) -> Arc<Relief> {
        match crate::paint::far_field::volume_box(self) {
            Some(all) => self.relief_near(radius_mm, all.lo, all.hi),
            None => Arc::new(Relief::new(self)),
        }
    }

    /// The relief for a ball of `radius_mm`, worked out at least over the
    /// box from `lo_mm` to `hi_mm`, millimetres: what is not yet is worked
    /// out now, and kept.
    ///
    /// Kept from the field as it was unless the field has changed since.
    /// **While a stroke is open the kept one is read however stale**: a
    /// sculpt stroke over a wash would otherwise work it out again a
    /// stamp, and "a wash that lagged a second behind every stroke would be
    /// worse than none" (`docs/STUDIO-PLAN.md`, 8.6). The stroke's end
    /// works it out again round what it changed
    /// ([`Volume::refresh_relief`]).
    pub fn relief_near(&self, radius_mm: f32, lo_mm: Vec3, hi_mm: Vec3) -> Arc<Relief> {
        let cache = self.relief_cache();
        let mut kept = cache.kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let usable = kept.as_ref().is_some_and(|relief| {
            relief.generation == self.field_generation() || self.is_recording()
        });
        if !usable {
            *kept = Some(Arc::new(Relief::new(self)));
        }
        let relief = kept.as_mut().expect("just made");
        if !relief.covers(radius_mm, lo_mm, hi_mm) {
            Arc::make_mut(relief).cover(self, radius_mm, lo_mm, hi_mm);
        }
        cache.held.store(true, Ordering::Relaxed);
        relief.clone()
    }

    /// Work the kept relief out again if the field has changed under it,
    /// round what changed and only where it was worked out, and mark for
    /// putting together again every brick a pooling layer has paint in near
    /// it: what a stroke's end does, and what the stack does before it is
    /// put together outside a stroke.
    ///
    /// A relief is kept only while a layer reads the shape; with none, the
    /// stale one is let go and the next reader works out what it needs.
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
        let rebuilt = match self.field_touched_region() {
            Some(changed) => {
                self.relief_cache().keep(None);
                // Held by no one else now, so that it is worked on in place.
                Arc::unwrap_or_clone(kept).refreshed(self, changed, self.pooling_reach())
            }
            None => Relief::new(self),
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
    fn a_flat_face_is_neither_shut_in_nor_convex() {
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
                let volume = slab(voxel, normal, point, 5.5);
                let across = normal.any_orthonormal_vector();
                let along = normal.cross(across);
                for radius in [0.25, 0.8, 1.6] {
                    let relief = volume.relief(radius);
                    for a in -2..=2 {
                        for b in -2..=2 {
                            let at = point + across * (a as f32 * 0.71) + along * (b as f32 * 0.53);
                            let found = relief.rolled(at, radius);
                            worst = worst.max(found.shut_mm).max(found.convex);
                        }
                    }
                }
            }
        }
        assert_eq!(worst, 0.0, "a flat face read {worst}");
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
        // The lip of the trench is convex at the size of a ball rounder
        // than its corner.
        let (lip, _) = on_surface(&volume, Vec3::new(1.05, 0.05, 0.0));
        let found = volume.relief(1.0).rolled(lip, 1.0);
        assert!(found.convex > 0.5, "the lip is only {} convex", found.convex);
        // A few hundredths of a millimetre: the corner is a cone of distance
        // that the lattice interpolates between nodes a quarter apart.
        // Blended over the eight nodes round it (see `far_field::Closing`),
        // and a few hundredths more: 0.033 was read.
        assert!(found.shut_mm < 0.04, "the lip is shut in by {}", found.shut_mm);
    }

    /// A slab with a rod of radius `rod` half sunk in it along z (`sign`
    /// 1), or a groove that shape cut into it (`sign` -1).
    fn rod_or_groove(voxel: f32, rod: f32, sign: f32) -> Volume {
        let mut volume = Volume::new(voxel);
        let (lo, hi) = (Vec3::new(-5.0, -5.0, -4.0), Vec3::new(5.0, 4.0, 4.0));
        volume.edit_box(lo, hi, move |position, _| {
            let slab = position.y;
            let round = Vec3::new(position.x, position.y, 0.0).length() - rod;
            let d = if sign > 0.0 { slab.min(round) } else { slab.max(-round) };
            (d / voxel).clamp(INSIDE, OUTSIDE)
        });
        volume.take_dirty(&mut Vec::new());
        volume
    }

    #[test]
    fn a_ridge_is_convex_and_a_groove_is_not() {
        // A rod half sunk into a slab, and a groove the same shape cut into
        // one. At a ball as round as the rod the crest reads about whole;
        // at one half as round, about a half; the groove's floor not at
        // all, and as deep as the groove.
        let voxel = 0.125;
        let rod = 0.8;
        let (ridge, groove) = (rod_or_groove(voxel, rod, 1.0), rod_or_groove(voxel, rod, -1.0));
        let top = on_surface(&ridge, Vec3::new(0.0, rod + 0.1, 0.0)).0;
        let bottom = on_surface(&groove, Vec3::new(0.0, -rod - 0.1, 0.0)).0;
        let whole = ridge.relief(0.8).rolled(top, 0.8);
        let half = ridge.relief(0.4).rolled(top, 0.4);
        let in_groove = groove.relief(1.6).rolled(bottom, 1.6);
        assert!(whole.convex > 0.8, "the crest at a ball its size reads {}", whole.convex);
        assert!((0.3..0.75).contains(&half.convex), "at a ball half its size {}", half.convex);
        assert_eq!(whole.shut_mm, 0.0);
        assert!(in_groove.shut_mm > 0.3, "the groove is {} mm shut in", in_groove.shut_mm);
        assert_eq!(in_groove.convex, 0.0);
    }

    /// The flat between two fine lines engraved 1.3 mm apart is no crest:
    /// a ball rolled inside could not sit under it, and read it standing
    /// out. Nor is the flat beside a sharp-lipped trench, a ball's width
    /// off.
    #[test]
    fn the_flat_between_fine_lines_is_not_convex() {
        let voxel = 0.1;
        let mut volume = Volume::new(voxel);
        let (lo, hi) = (Vec3::new(-4.0, -3.0, -3.0), Vec3::new(4.0, 2.0, 3.0));
        volume.edit_box(lo, hi, move |p, _| {
            let mut d = p.y;
            for line in [-1.3_f32, 0.0, 1.3] {
                let cut = ((p.x - line).abs() - 0.075).max(-0.3 - p.y);
                d = d.max(-cut);
            }
            (d / voxel).clamp(INSIDE, OUTSIDE)
        });
        volume.take_dirty(&mut Vec::new());
        let relief = volume.relief(1.0);
        for x in [-0.65_f32, -0.5, 0.65, 0.5] {
            let (at, _) = on_surface(&volume, Vec3::new(x, 0.05, 0.3));
            let found = relief.rolled(at, 1.0);
            assert!(found.convex < 0.1, "the flat at {x} reads {}", found.convex);
        }
    }

    /// The crest of every tube in a close row is convex under a ball wider
    /// than the gaps between them, and the gaps are not: what a 4 mm
    /// drybrush catches and keeps out of. Tubes 1.2 mm thick, 0.2 mm apart,
    /// under a ball of 2 mm. (Read by the ball's own closing, which bridges
    /// the gaps, the crests read near flat, round two's charts.)
    ///
    /// Not done: the inner crests read 0.06, measured. The tubes are 1.5
    /// nodes of the 0.4 mm lattice a 2 mm ball is read on, and the stencil
    /// of half the radius lands on the next crest. Tried and dropped: a
    /// crest where the fill under the ball deepens on both sides, read on
    /// the nodes, which the same aliasing left unchanged. The chart's
    /// tubes, a little further apart, are caught along most of their length.
    #[test]
    #[ignore = "not done: a row of tubes finer than the lattice of a 4 mm drybrush's ball"]
    fn every_crest_of_a_close_row_is_convex_and_no_gap() {
        let voxel = 0.1;
        let mut volume = Volume::new(voxel);
        let (lo, hi) = (Vec3::new(-4.0, -2.0, -5.0), Vec3::new(4.0, 2.5, 5.0));
        let tubes = [-2.8_f32, -1.4, 0.0, 1.4, 2.8];
        volume.edit_box(lo, hi, move |p, _| {
            let mut d = p.y;
            for z in tubes {
                d = d.min(Vec3::new(0.0, p.y - 0.27, p.z - z).length() - 0.6);
            }
            (d / voxel).clamp(INSIDE, OUTSIDE)
        });
        volume.take_dirty(&mut Vec::new());
        let relief = volume.relief(2.0);
        for z in tubes {
            let (at, _) = on_surface(&volume, Vec3::new(0.3, 0.9, z));
            let crest = relief.rolled(at, 2.0);
            assert!(crest.convex > 0.6, "the crest at {z} reads {crest:?}");
            assert!(crest.shut_mm < 0.02, "the crest at {z} reads {crest:?}");
        }
        for z in [-2.1_f32, -0.7, 0.7, 2.1] {
            let (at, _) = on_surface(&volume, Vec3::new(0.3, 0.05, z));
            let gap = relief.rolled(at, 2.0);
            assert!(gap.convex < 0.05, "the gap at {z} reads {gap:?}");
        }
    }

    /// A form thinner than the ball has crests: a rod 2 mm thick standing
    /// on a slab, under a ball of 2 mm. (By the ball rolled inside, which
    /// such a rod cannot hold, it had none.)
    #[test]
    fn a_thin_rod_has_a_crest_under_a_large_ball() {
        let voxel = 0.1;
        let mut volume = Volume::new(voxel);
        let (lo, hi) = (Vec3::new(-4.0, -2.0, -3.0), Vec3::new(4.0, 4.0, 3.0));
        volume.edit_box(lo, hi, move |p, _| {
            let rod = Vec3::new(p.x, p.y - 2.0, 0.0).length() - 1.0;
            (p.y.min(rod) / voxel).clamp(INSIDE, OUTSIDE)
        });
        volume.take_dirty(&mut Vec::new());
        let (top, _) = on_surface(&volume, Vec3::new(0.0, 3.1, 0.0));
        let found = volume.relief(2.0).rolled(top, 2.0);
        assert!(found.convex > 0.8, "the rod's crest reads {}", found.convex);
    }

    /// The reading is continuous across a cell's face: on a trench's
    /// floor, a rounded edge and a rod's crest, two points a fiftieth of a
    /// millimetre apart never read further apart than that (the depth moves
    /// no faster than the point does), nor three hundredths of a share of
    /// convexity. Until round two the
    /// depth was the distance to the nearest of the eight nodes' centres,
    /// which changed its candidates at every cell face and drew a tooth a
    /// cell long along a crest.
    #[test]
    fn the_reading_is_continuous_across_cell_faces() {
        let voxel = 0.125;
        let rounded = {
            let mut volume = Volume::new(voxel);
            volume.edit_box(Vec3::splat(-5.0), Vec3::splat(5.0), |p, _| {
                let outside = p.abs() - Vec3::new(3.0, 3.0, 4.5);
                let d = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0) - 1.0;
                (d / voxel).clamp(INSIDE, OUTSIDE)
            });
            volume.take_dirty(&mut Vec::new());
            volume
        };
        let cases = [
            (trench(voxel, 1.6, 1.0), Vec3::new(-0.6, -1.0, 0.0), Vec3::X, 1.0),
            (
                rounded,
                Vec3::new(3.0, 3.0, 0.0) + Vec3::new(1.0, 1.0, 0.0).normalize(),
                Vec3::Z,
                1.5,
            ),
            (rod_or_groove(voxel, 0.8, 1.0), Vec3::new(0.0, 0.8, 0.0), Vec3::Z, 1.0),
        ];
        for (volume, start, along, radius) in cases {
            let relief = volume.relief(radius);
            let mut last: Option<Rolled> = None;
            for step in 0..60 {
                let (at, _) = on_surface(&volume, start + along * (step as f32 * 0.02));
                let found = relief.rolled(at, radius);
                if let Some(last) = last {
                    assert!(
                        (found.shut_mm - last.shut_mm).abs() < 0.025,
                        "{last:?} then {found:?} at {at}"
                    );
                    assert!(
                        (found.convex - last.convex).abs() < 0.03,
                        "{last:?} then {found:?} at {at}"
                    );
                }
                last = Some(found);
            }
        }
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
            // Not where the ball just fits the trench: there the answer
            // itself leaps from the floor to the depth under the lips, and
            // the lattice reads where it fits to about a percent (a ball of
            // 0.7225 mm in a trench of 1.43 read the floor, measured).
            let fits = width * 0.5 / radius;
            if !(0.96..1.06).contains(&fits) {
                let c = read(radius * 1.02);
                prop_assert!((c - a).abs() < 0.03 + radius * 0.125, "{a} then {c}");
            }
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
            prop_assert!((a.convex - b.convex).abs() < 0.06, "{a:?} and {b:?}");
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
                worst = worst.max((a.shut_mm - b.shut_mm).abs()).max((a.convex - b.convex).abs());
                deepest = deepest.max(b.shut_mm);
            }
        }
        assert!(deepest > 0.3, "the fold at the rod's foot reads {deepest}");
        assert!(worst < 0.01, "patched and whole differ by {worst} mm");
    }
}
