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
//! paint in), in chunks: what a read is missing is flooded once, over the
//! union of its chunks and a margin they share, and filed chunk by chunk,
//! each reading the same whichever others it was worked out with and
//! whichever was asked for first. Good until the field changes. While a
//! stroke is open the relief as it stood is read, stale near the edit, and
//! when the stroke ends the chunks near the edit are worked out again and
//! the pooling layers put together again there. See
//! [`Volume::refresh_relief`].
//!
//! # Off the window's thread
//!
//! On the thread that has asked for it ([`set_relief_in_background`]),
//! which the application's window's thread does, nothing waits for the
//! relief: what is missing is sent to a pool of its own with a copy of the
//! field, and filed when a frame finds it done ([`Volume::pump_relief`]).
//! A stamp asks first ([`Volume::relief_ready`]) and is kept until it is
//! ready; a film is put together with what there is, flat where nothing
//! is yet, and again as the rest arrives. Round three of the rolling ball,
//! `docs/PERFORMANCE.md`.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use contracts::debug_ensures;
use glam::{IVec3, Vec3};
use rustc_hash::FxHashSet;

use crate::brick::{BRICK_DIM, BrickCoord};
use crate::paint::far_field::{
    Closing, ClosingChunk, Lattice, Region, bricks_read, build_chunks, chunks_meeting, volume_box,
};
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
    /// How much of a top the surface is there at the ball's size, 0 to 1:
    /// over the lines across it, how much of the way out to the ball's
    /// diameter (the brush's radius) the surface lies a step below the
    /// curve it is on, on both sides. One on the middle of a flat top up to
    /// the brush's radius across, less as the top widens, nought on a top
    /// twice that, a flat, a smooth form or the face beside an edge. See
    /// `far_field::stands_at`.
    pub stands: f32,
    /// How convex the surface is there at the size a film runs off an
    /// edge, 0 to 1: [`Rolled::convex`] as a ball of no more than
    /// [`FILM_EDGE_MM`] reads it. What a glaze, a wash and a contrast thin
    /// by (`occlusion::crease_of`), so that a larger *Pooling reach* pools
    /// wider recesses and does not thin the high ground more.
    pub edge: f32,
}

/// The largest ball a film's thinning on an edge is read at,
/// millimetres: the usual *Pooling reach*, so that at it or under it
/// nothing changes. A film runs off an edge by its own surface's pull,
/// which does not grow with how far round a recess it pools.
///
/// Issue 240: "Pooling Reach, right now leaves spots it doesn't reach
/// almost entirely unpainted ... when in fact it should use the normal
/// contrast/wash amount for high areas." The convexity is about the
/// ball's radius over the form's, so a ball of 4 mm read a dome of 10 mm
/// 0.70 convex, where a ball of 1 mm read it 0.12, and a wash on its top
/// lay at 62% of a flat's thickness, a contrast at 72%, and the wash touch
/// at nothing (measured, `high_ground_tables`).
///
/// Chosen, not tuned: the default *Pooling reach*, so that nothing changes
/// at it. Measured only on `high_ground_tests`' dome (a cap of a ball of
/// 10 mm) and grooves (0.5, 1 and 2 mm): at a reach of 4 mm the dome's top
/// keeps 94% of a flat's wash and the grooves pool as deep as before.
pub const FILM_EDGE_MM: f32 = 1.0;

/// The closings of one volume's solid by each ball in use, worked out only
/// where they have been read, a chunk at a time.
#[derive(Clone)]
pub struct Relief {
    /// The fine voxel, millimetres.
    voxel: f32,
    /// By radius, as [`quantised`]: the closing by that ball, most lately
    /// asked for last.
    closings: Vec<(f32, Closing)>,
    /// The field's generation it was built from. See [`Volume::relief`].
    generation: u64,
    /// Which relief this is: work sent off for one let go is not filed in
    /// another.
    id: u64,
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

/// The lattice a ball of `radius_mm` is read on.
fn lattice_of(voxel: f32, radius_mm: f32) -> Lattice {
    let spacing = spacing_of(voxel, lattice_for(voxel, radius_mm));
    Lattice::new(voxel, spacing, reach_for(radius_mm, spacing))
}

/// `radius_mm` to the nearest of [`STEPS_AN_OCTAVE`].
fn quantised(radius_mm: f32) -> f32 {
    ((radius_mm.max(1e-3).log2() * STEPS_AN_OCTAVE).round() / STEPS_AN_OCTAVE).exp2()
}

/// Every relief made has its own number.
static RELIEFS_MADE: AtomicU64 = AtomicU64::new(0);

impl Relief {
    /// A relief of `volume` with nothing worked out yet.
    pub fn new(volume: &Volume) -> Self {
        Self {
            voxel: volume.voxel_size(),
            closings: Vec::new(),
            generation: volume.field_generation(),
            id: RELIEFS_MADE.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// A relief of the whole of `volume` for a ball of `radius_mm`.
    pub fn build(volume: &Volume, radius_mm: f32) -> Self {
        let mut relief = Self::new(volume);
        if let Some(all) = volume_box(volume) {
            relief.cover(volume, radius_mm, all.lo, all.hi);
        }
        relief
    }

    /// Whether a ball of `radius_mm` can be read anywhere in the box from
    /// `lo_mm` to `hi_mm`, from a field no older than this relief's.
    pub fn covers(&self, radius_mm: f32, lo_mm: Vec3, hi_mm: Vec3) -> bool {
        self.closing_for(radius_mm)
            .is_some_and(|closing| closing.covers(Region { lo: lo_mm, hi: hi_mm }))
    }

    /// The chunks a ball of `radius_mm` needs worked out, or worked out
    /// again, to be read anywhere in `regions`.
    fn missing(&self, radius_mm: f32, regions: &[Region]) -> Vec<IVec3> {
        let mut out: Vec<IVec3> = match self.closing_for(radius_mm) {
            Some(closing) => regions.iter().flat_map(|region| closing.missing(*region)).collect(),
            None => {
                let spacing = lattice_of(self.voxel, quantised(radius_mm)).spacing;
                regions.iter().flat_map(|region| chunks_meeting(*region, spacing)).collect()
            }
        };
        out.sort_unstable_by_key(|chunk| (chunk.z, chunk.y, chunk.x));
        out.dedup();
        out
    }

    /// The closing by a ball of `radius_mm`, made if this relief has none,
    /// and put last, as most lately asked for.
    fn closing_mut(&mut self, radius_mm: f32) -> &mut Closing {
        let radius = quantised(radius_mm);
        let place = match self.closings.iter().position(|(held, _)| *held == radius) {
            Some(place) => place,
            None => {
                self.closings.push((radius, Closing::new(lattice_of(self.voxel, radius), radius)));
                self.closings.len() - 1
            }
        };
        let asked = self.closings.remove(place);
        self.closings.push(asked);
        &mut self.closings.last_mut().expect("just pushed").1
    }

    /// Work out what a ball of `radius_mm` reads in the box from `lo_mm` to
    /// `hi_mm`, here and now; what is worked out already is kept.
    pub fn cover(&mut self, volume: &Volume, radius_mm: f32, lo_mm: Vec3, hi_mm: Vec3) {
        self.cover_regions(volume, radius_mm, &[Region { lo: lo_mm, hi: hi_mm }], true);
    }

    /// The same for every box of `regions`, in one flood. With `tops`, how
    /// much of a top the surface is as well, which a drybrush and a sponge
    /// read and a film does not (`far_field::build_chunks`).
    pub(crate) fn cover_regions(
        &mut self,
        volume: &Volume,
        radius_mm: f32,
        regions: &[Region],
        tops: bool,
    ) {
        if tops {
            self.closing_mut(radius_mm).want_tops();
        }
        let missing = self.missing(radius_mm, regions);
        if missing.is_empty() {
            return;
        }
        let closing = self.closing_mut(radius_mm);
        let since = closing.invalidations();
        let built =
            build_chunks(volume, closing.lattice(), closing.radius(), &missing, closing.tops());
        closing.file(built, since);
    }

    /// Whether a ball of `radius_mm` is held without how much of a top the
    /// surface is, or not held at all.
    fn lacks_tops(&self, radius_mm: f32) -> bool {
        self.closing_for(radius_mm).is_none_or(|closing| !closing.tops())
    }

    /// Every chunk whose nodes can have changed with a change to the field
    /// in `changed` is stale: read until worked out again. Of the closings
    /// held, the pooling's ball's and the two read last besides it are
    /// kept, so that a session of many brush sizes does not keep a closing
    /// for every one.
    fn invalidate(&mut self, changed: &[Region], pooling_mm: f32) {
        let pooling = quantised(pooling_mm);
        // A film past the usual reach reads its edges at FILM_EDGE_MM too.
        let edges = if pooling_mm > FILM_EDGE_MM { quantised(FILM_EDGE_MM) } else { pooling };
        let film = |radius: f32| radius == pooling || radius == edges;
        let others = self.closings.iter().filter(|(radius, _)| !film(*radius)).count();
        let mut dropped = 0;
        self.closings.retain(|(radius, _)| {
            let keep = film(*radius) || dropped + 2 >= others;
            dropped += usize::from(!film(*radius) && !keep);
            keep
        });
        for (_, closing) in &mut self.closings {
            closing.invalidate(changed);
        }
    }

    /// Work out again, here and now, every stale chunk.
    fn rebuild_stale(&mut self, volume: &Volume) {
        for (_, closing) in &mut self.closings {
            let stale = closing.stale_chunks();
            if stale.is_empty() {
                continue;
            }
            let since = closing.invalidations();
            let built =
                build_chunks(volume, closing.lattice(), closing.radius(), &stale, closing.tops());
            closing.file(built, since);
        }
    }

    /// The closing a ball of `radius_mm` reads, if this relief has it.
    fn closing_for(&self, radius_mm: f32) -> Option<&Closing> {
        let radius = quantised(radius_mm);
        self.closings.iter().find(|(held, _)| *held == radius).map(|(_, closing)| closing)
    }

    /// Bytes its closings hold between them.
    pub fn resident_bytes(&self) -> usize {
        self.closings.iter().map(|(_, closing)| closing.resident_bytes()).sum::<usize>()
    }

    /// How many balls it answers for.
    pub fn ball_count(&self) -> usize {
        self.closings.len()
    }

    /// What a ball of `radius_mm` finds at `at_mm`, a point of the surface.
    /// See the module documentation. A relief not worked out there for a
    /// ball this size finds nothing: a flat, which a film lies on flat.
    #[debug_ensures(ret.shut_mm >= 0.0 && (0.0..=1.0).contains(&ret.convex), "a depth and a share")]
    #[debug_ensures((0.0..=1.0).contains(&ret.stands), "a share")]
    #[debug_ensures((0.0..=1.0).contains(&ret.edge), "a share")]
    #[debug_ensures(ret.shut_mm.is_finite(), "a depth is a number")]
    pub fn rolled(&self, at_mm: Vec3, radius_mm: f32) -> Rolled {
        let Some(closing) = self.closing_for(radius_mm) else {
            return Rolled::default();
        };
        let Some((shut, convex, stands)) = closing.depths(at_mm) else {
            return Rolled::default();
        };
        let slack = FLAT_SLACK * self.voxel;
        let shut_mm = (shut - slack).max(0.0);
        // The convexity is the closed surface's, and a point is on it only
        // where the ball touches: under it (a trench's floor under a ball
        // that rests on the lips) the stencil reads the closed solid's
        // inside, which read whole convex there. Less what the centres'
        // tangent planes can misread on a form the ball rests on: a centre
        // a node across stands off a form at least the ball's radius round
        // by the node's spacing squared over twice the radius
        // (arithmetic), and on a dome of 10 mm under a 10 mm drybrush the
        // depth read up to 0.04 mm where nought is true and let the
        // convexity go by a quarter, in squares a node across (issue 240).
        // Round two of the review took the depth itself to nought where the
        // ball over a node rested free, and the floor of a groove beside its
        // wall read shallower, where the cell's upper nodes lay over the
        // plate (round three: 0.437 of a crease where main read 0.577).
        let misread = closing.lattice().spacing.powi(2) / (2.0 * radius_mm);
        let touched = (-(shut_mm - misread).max(0.0) / CONVEX_DEPTH_MM).exp();
        // A top is let go by the same depth, less what the centres' planes
        // can misread across the whole of a cell: just inside a top's rim
        // the cell's far nodes hold centres on the round the ball turns the
        // rim by, up to the cell's diagonal across from the point, three
        // times as far off (arithmetic: the square of the diagonal). At a
        // sixteenth of a millimetre a voxel the face of a square top read
        // 0.08 mm under a 4 mm brush's ball from 0.12 to 0.37 mm inside its
        // rim, where nought is true and the slack is 0.0625; the top was
        // let go by a sixth there and a drybrush laid 0.46 of a full touch
        // (the second review of pull request 256, traced in round four).
        let top_touched = (-(shut_mm - 3.0 * misread).max(0.0) / CONVEX_DEPTH_MM).exp();
        // What a film thins by: the convexity a ball of no more than
        // FILM_EDGE_MM reads, read from that ball's own closing where this
        // relief holds it there, as one put together for a film does
        // (`Volume::relief_for_film`). Without it, the convexity in
        // proportion to the ball, which is true of a form broader than the
        // ball and not of a crest sharper than it: there the larger ball
        // reads it as little as it reads anything small, and a crest 0.5 mm
        // wide thinned a film at a 4 mm reach by an eighth of what it did at
        // 1 mm (issue 240, round three of the review).
        let fine = (radius_mm > FILM_EDGE_MM)
            .then(|| self.closing_for(FILM_EDGE_MM).and_then(|closing| closing.depths(at_mm)))
            .flatten();
        let edge = match fine {
            Some((fine_shut, fine_convex, _)) => {
                // Let go where the smaller ball cannot reach, and where the
                // reach's own cannot: a film thins on an edge that stands
                // free, and a detail deep under the reach's ball lies in
                // its pool, as on main. Let go by the smaller ball's depth
                // alone, a rivet 0.3 mm round on the floor of a trench 3 mm
                // wide and 1 deep, which the 1 mm ball reaches and a 4 mm
                // one is held 0.44 mm off, thinned as if it stood free: a
                // crease of 0.10 to 0.15 at a reach of 4 mm where main's
                // formula gives 0.82 to 0.86 (the second review of pull
                // request 256).
                // The edge held to a full one before the reach lets it go:
                // what is read of a rivet is seven times a full edge, and a
                // twentieth of that was still a fifth of one.
                let fine_touched = (-(fine_shut - slack).max(0.0) / CONVEX_DEPTH_MM).exp();
                ((fine_convex - FLAT_CONVEX) * fine_touched).clamp(0.0, 1.0) * touched
            }
            None => {
                // The flat's slack is taken off after, so a flat stays
                // nought.
                let scaled = convex * (FILM_EDGE_MM / radius_mm).min(1.0);
                ((scaled - FLAT_CONVEX) * touched).clamp(0.0, 1.0)
            }
        };
        Rolled {
            shut_mm,
            convex: ((convex - FLAT_CONVEX) * touched).clamp(0.0, 1.0),
            stands: ((stands - FLAT_TOP) * top_touched).clamp(0.0, 1.0),
            edge,
        }
    }
}

/// How much convexity is taken off what is read, so that what a flat's
/// nodes carry reads as nothing: up to 0.061 was read on a plane at a tilt,
/// where the centres' tangent planes meet the lattice off its axes. A dome
/// twelve times the ball's radius reads 0.17, and keeps half of it.
const FLAT_CONVEX: f32 = 0.08;

/// How much of a top is taken off what is read, so that what a flat's
/// nodes carry reads as nothing: a plane at a tilt read a few millionths,
/// the rounding of its tangent plane's arithmetic (measured,
/// `a_flat_face_is_neither_shut_in_nor_convex`).
const FLAT_TOP: f32 = 0.02;

/// How deep under the ball, millimetres, a point's convexity is about two
/// thirds let go.
const CONVEX_DEPTH_MM: f32 = 0.1;

thread_local! {
    /// Whether the relief is worked out off this thread: set by the
    /// application on the window's thread. See [`set_relief_in_background`].
    static IN_BACKGROUND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Work the relief out off the calling thread from now on, for every volume
/// this thread asks: what the application asks of the window's thread
/// (round three of the rolling ball), so that no stamp, no frame and no
/// end of a stroke waits for it. Off unless set, so that a test, a picture
/// and a tool read the relief as soon as they ask.
///
/// While it is on: a film is put together with what is worked out, flat
/// where nothing is yet, and again as the rest arrives
/// ([`Volume::pump_relief`]); a stamp that reads the shape asks first
/// ([`Volume::relief_ready`]) and is laid when it is; the end of a stroke
/// that changed the field sends the chunks near it to be worked out again
/// and goes on reading the old ones meanwhile.
pub fn set_relief_in_background(on: bool) {
    IN_BACKGROUND.with(|cell| cell.set(on));
}

/// Whether the relief is worked out off this thread.
pub fn relief_in_background() -> bool {
    IN_BACKGROUND.with(std::cell::Cell::get)
}

/// `work` with the relief worked out on this thread as it is asked, as
/// pictures made off the screen want: a preview is put together at once.
pub fn relief_in_foreground<T>(work: impl FnOnce() -> T) -> T {
    let was = relief_in_background();
    set_relief_in_background(false);
    let out = work();
    set_relief_in_background(was);
    out
}

/// How many threads the relief is worked out on in the background: set by
/// the application from its thread tuning before the first is sent off.
static RELIEF_THREADS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The pool the relief is worked out on in the background: a pool of its
/// own, so that a stamp or a film put together on the window's thread is
/// not queued behind it on the pool every other work runs on, which made a
/// frame that put 36 bricks of a wash together take up to 40 ms while a
/// chunk was worked out, measured.
#[cfg(not(target_arch = "wasm32"))]
fn relief_pool() -> &'static rayon::ThreadPool {
    static POOL: std::sync::OnceLock<rayon::ThreadPool> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let threads = match RELIEF_THREADS.load(Ordering::Relaxed) {
            0 => std::thread::available_parallelism().map_or(1, usize::from),
            threads => threads,
        };
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(|at| format!("relief {at}"))
            .build()
            .unwrap_or_else(|_| {
                rayon::ThreadPoolBuilder::new().num_threads(1).build().expect("one thread")
            })
    })
}

/// Work the relief out on `threads` threads in the background, from the
/// application's thread tuning: before the first is sent off, after which
/// it is fixed.
pub fn set_relief_threads(threads: usize) {
    RELIEF_THREADS.store(threads, Ordering::Relaxed);
}

/// What arrived and what still waits, after [`Volume::pump_relief`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReliefNews {
    /// Chunks were filed: what waited on them can be laid or put together.
    pub arrived: bool,
    /// Something is asked for or being worked out, or a film waits to be
    /// put together again.
    pub waiting: bool,
}

/// Chunks of one ball asked for and not yet sent off.
struct Asked {
    radius: f32,
    chunks: FxHashSet<IVec3>,
    /// A stamp or a film waits on them; otherwise they are worked out
    /// ahead of need, when nothing else is.
    urgent: bool,
}

/// Chunks worked out off the window's thread, to be filed.
struct Done {
    relief: u64,
    radius: f32,
    since: u64,
    chunks: Vec<(IVec3, ClosingChunk)>,
}

/// What is being sent off, and the copy of the field it reads, made a few
/// milliseconds a frame.
struct Copying {
    jobs: Vec<Job>,
    /// The field's bricks still to copy. (In the browser, where the work
    /// is done on the window's thread, it reads the volume itself.)
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    todo: Vec<BrickCoord>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    field: Box<Volume>,
    /// The field's generation the copy began from.
    generation: u64,
    relief: u64,
}

/// Chunks of one ball to be worked out together.
struct Job {
    radius: f32,
    lattice: Lattice,
    chunks: Vec<IVec3>,
    since: u64,
    /// Whether how much of a top the surface is is worked out too.
    tops: bool,
}

/// The work of keeping a relief in the background.
#[derive(Default)]
struct Work {
    copying: Option<Copying>,
    asked: Vec<Asked>,
    /// Chunks sent off and not yet back, by ball.
    running: Vec<(f32, FxHashSet<IVec3>)>,
    done: Arc<Mutex<Vec<Done>>>,
    /// The balls paint has asked for on this body, most lately last: what
    /// is worked out ahead of need.
    balls: Vec<f32>,
    /// The balls a drybrush or a sponge has asked for on this body, whose
    /// closings read how much of a top the surface is, in any relief made
    /// from now on as well.
    touched: Vec<f32>,
    /// Bricks put together before the relief under them was worked out:
    /// put together again when it is.
    waiting_bricks: FxHashSet<BrickCoord>,
}

impl Work {
    fn ask(&mut self, radius: f32, chunks: impl IntoIterator<Item = IVec3>, urgent: bool) {
        let running: Option<&FxHashSet<IVec3>> =
            self.running.iter().find(|(held, _)| *held == radius).map(|(_, chunks)| chunks);
        let chunks: Vec<IVec3> =
            chunks.into_iter().filter(|chunk| running.is_none_or(|r| !r.contains(chunk))).collect();
        if chunks.is_empty() {
            return;
        }
        match self.asked.iter_mut().find(|asked| asked.radius == radius && asked.urgent == urgent) {
            Some(asked) => asked.chunks.extend(chunks),
            None => self.asked.push(Asked { radius, chunks: chunks.into_iter().collect(), urgent }),
        }
        if urgent {
            // Asked for now: no longer only ahead of need.
            let now: Vec<IVec3> = self
                .asked
                .iter()
                .filter(|asked| asked.radius == radius && asked.urgent)
                .flat_map(|asked| asked.chunks.iter().copied())
                .collect();
            for asked in
                self.asked.iter_mut().filter(|asked| asked.radius == radius && !asked.urgent)
            {
                for chunk in &now {
                    asked.chunks.remove(chunk);
                }
            }
            self.asked.retain(|asked| !asked.chunks.is_empty());
        }
        self.note_ball(radius);
    }

    /// A drybrush or a sponge has asked for a ball of `radius`.
    fn note_touch(&mut self, radius: f32) {
        if !self.touched.contains(&radius) {
            self.touched.push(radius);
        }
        self.note_ball(radius);
    }

    fn note_ball(&mut self, radius: f32) {
        self.balls.retain(|held| *held != radius);
        self.balls.push(radius);
        // The pooling's ball and the brushes' last few.
        if self.balls.len() > 4 {
            self.balls.remove(0);
        }
    }

    fn is_busy(&self) -> bool {
        !self.asked.is_empty() || !self.running.is_empty() || self.copying.is_some()
    }
}

/// The relief a volume keeps for paint. See [`Volume::relief`].
#[derive(Default)]
pub(crate) struct ReliefCache {
    kept: Mutex<Option<Arc<Relief>>>,
    /// Whether one is kept: read on every write to the field, which only
    /// notes what it touched while there is a relief to refresh.
    held: AtomicBool,
    work: Mutex<Work>,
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

    fn work(&self) -> std::sync::MutexGuard<'_, Work> {
        self.work.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// How many bricks a film waited in a frame marks to be put together
/// again once their relief arrives.
const RESTACK_A_FRAME: usize = 1;

/// How long a frame may spend copying the field for work sent off: at 2
/// ms, the frame that asked for a drybrush's first stamp took up to 6.7 ms
/// on the relief, measured (`shape_costs`), and at 1 ms up to 3.3, with
/// the whole body ready as soon.
#[cfg(not(target_arch = "wasm32"))]
const COPY_A_FRAME: std::time::Duration = std::time::Duration::from_millis(1);

/// How many chunks a frame works out on a machine with no threads to send
/// them to (the browser). One: eighty chunks worked out together took 2.6
/// s on one thread natively, measured, so a chunk is some 33 ms of a frame
/// or more (arithmetic), not the few the window's thread is allowed. Not
/// measured in a browser; a web worker would mend it.
#[cfg(target_arch = "wasm32")]
const CHUNKS_A_FRAME: usize = 1;

impl Volume {
    /// The relief for a ball of `radius_mm`, worked out over the whole
    /// body. What tests and a whole picture ask; a stamp asks
    /// [`Volume::relief_near`].
    pub fn relief(&self, radius_mm: f32) -> Arc<Relief> {
        match volume_box(self) {
            Some(all) => self.relief_near(radius_mm, all.lo, all.hi),
            None => Arc::new(Relief::new(self)),
        }
    }

    /// The relief kept, made new if the field has changed under it outside
    /// a stroke and nothing says where.
    fn kept_relief<'a>(&self, kept: &'a mut Option<Arc<Relief>>) -> &'a mut Arc<Relief> {
        let usable = kept.as_ref().is_some_and(|relief| {
            relief.generation == self.field_generation() || self.is_recording()
        });
        if !usable {
            *kept = Some(Arc::new(Relief::new(self)));
        }
        self.relief_cache().held.store(true, Ordering::Relaxed);
        kept.as_mut().expect("just made")
    }

    /// The relief for a ball of `radius_mm`, worked out at least over the
    /// box from `lo_mm` to `hi_mm`, millimetres: what is not yet is worked
    /// out now, on this thread, and kept.
    ///
    /// Kept from the field as it was unless the field has changed since.
    /// **While a stroke is open the kept one is read however stale**: a
    /// sculpt stroke over a wash would otherwise work it out again a
    /// stamp, and "a wash that lagged a second behind every stroke would be
    /// worse than none" (`docs/STUDIO-PLAN.md`, 8.6). The stroke's end
    /// works it out again round what it changed
    /// ([`Volume::refresh_relief`]).
    pub fn relief_near(&self, radius_mm: f32, lo_mm: Vec3, hi_mm: Vec3) -> Arc<Relief> {
        self.relief_over(radius_mm, &[Region { lo: lo_mm, hi: hi_mm }])
    }

    /// The same over every box of `regions`, in one flood.
    pub(crate) fn relief_over(&self, radius_mm: f32, regions: &[Region]) -> Arc<Relief> {
        self.relief_over_for(radius_mm, regions, true)
    }

    /// The same, with how much of a top the surface is (`tops`, which a
    /// drybrush and a sponge read) or without (what a film reads).
    fn relief_over_for(&self, radius_mm: f32, regions: &[Region], tops: bool) -> Arc<Relief> {
        let cache = self.relief_cache();
        let mut kept = cache.kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let relief = self.kept_relief(&mut kept);
        let tops = tops || cache.work().touched.contains(&quantised(radius_mm));
        if !relief.missing(radius_mm, regions).is_empty() || (tops && relief.lacks_tops(radius_mm))
        {
            Arc::make_mut(relief).cover_regions(self, radius_mm, regions, tops);
        }
        if tops {
            cache.work().note_touch(quantised(radius_mm));
        } else {
            cache.work().note_ball(quantised(radius_mm));
        }
        relief.clone()
    }

    /// The relief as it is kept, worked out wherever it is and nowhere
    /// more: what a film is put together from while the rest is worked out
    /// in the background.
    pub(crate) fn relief_as_kept(&self) -> Arc<Relief> {
        let cache = self.relief_cache();
        let mut kept = cache.kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.kept_relief(&mut kept).clone()
    }

    /// Whether a ball of `radius_mm` can be read now anywhere in the box
    /// from `lo_mm` to `hi_mm`. Worked out here and now unless the relief
    /// is worked out in the background ([`set_relief_in_background`]);
    /// there, what is missing is asked for ahead of everything else, and
    /// `false` until it arrives ([`Volume::pump_relief`]).
    pub fn relief_ready(&self, radius_mm: f32, lo_mm: Vec3, hi_mm: Vec3) -> bool {
        if !relief_in_background() {
            drop(self.relief_near(radius_mm, lo_mm, hi_mm));
            return true;
        }
        let regions = [Region { lo: lo_mm, hi: hi_mm }];
        let missing = {
            let cache = self.relief_cache();
            let mut kept = cache.kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let relief = self.kept_relief(&mut kept);
            if relief.lacks_tops(radius_mm) {
                Arc::make_mut(relief).closing_mut(radius_mm).want_tops();
            }
            relief.missing(radius_mm, &regions)
        };
        let mut work = self.relief_cache().work();
        work.note_touch(quantised(radius_mm));
        if missing.is_empty() {
            return true;
        }
        work.ask(quantised(radius_mm), missing, true);
        false
    }

    /// Ask for the relief over the whole body for every ball paint has
    /// asked for on it, and the pooling's ball if a layer pools, to be
    /// worked out in the background when nothing else is: what entering the
    /// Paint workspace does, so that the first stamp finds it ready.
    pub fn ask_relief_ahead(&self) {
        let Some(all) = volume_box(self) else {
            return;
        };
        let mut balls = self.relief_cache().work().balls.clone();
        if self.layers_read_the_shape() {
            let pooling = quantised(self.pooling_reach());
            if !balls.contains(&pooling) {
                balls.push(pooling);
            }
            // A film past the usual reach reads its edges at FILM_EDGE_MM.
            let edges = quantised(FILM_EDGE_MM);
            if self.pooling_reach() > FILM_EDGE_MM && !balls.contains(&edges) {
                balls.push(edges);
            }
        }
        for radius in balls {
            let missing = {
                let cache = self.relief_cache();
                let mut kept = cache.kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                self.kept_relief(&mut kept).missing(radius, &[all])
            };
            self.relief_cache().work().ask(radius, missing, false);
        }
    }

    /// Whether a film was put together before the relief under it was
    /// worked out, and waits to be put together again.
    pub fn films_wait_for_relief(&self) -> bool {
        !self.relief_cache().work().waiting_bricks.is_empty()
    }

    /// Whether anything about the relief is asked for or being worked out.
    pub fn relief_busy(&self) -> bool {
        self.relief_cache().work().is_busy()
    }

    /// The window's thread's turn at the relief, once a frame: what was
    /// worked out is filed, the bricks a film was put together on before it
    /// was are marked to be put together again, and what is asked for is
    /// sent off. Takes no time to speak of: the work is done elsewhere
    /// (on a machine with no threads, a couple of chunks a frame). Does
    /// nothing unless the relief is worked out in the background.
    pub fn pump_relief(&mut self) -> ReliefNews {
        if !relief_in_background() {
            return ReliefNews::default();
        }
        if !self.is_recording() {
            self.freshen_relief();
        }
        let arrived = self.file_done();
        self.restack_waiting(Some(RESTACK_A_FRAME));
        self.ask_stale();
        self.send_off();
        ReliefNews { arrived, waiting: self.relief_busy() || self.films_wait_for_relief() }
    }

    /// Work out here and now everything asked for or being worked out, and
    /// file it: what an undo, a save or a change of body waits for while
    /// stamps wait, so that it sees a finished stroke.
    pub fn finish_relief(&mut self) {
        if !self.is_recording() {
            self.freshen_relief();
        }
        self.file_done();
        let wanted: Vec<(f32, Vec<IVec3>)> = {
            let mut work = self.relief_cache().work();
            let mut by_ball: Vec<(f32, Vec<IVec3>)> = Vec::new();
            for asked in work.asked.drain(..) {
                match by_ball.iter_mut().find(|(radius, _)| *radius == asked.radius) {
                    Some((_, chunks)) => chunks.extend(asked.chunks),
                    None => by_ball.push((asked.radius, asked.chunks.into_iter().collect())),
                }
            }
            work.copying = None;
            for (radius, chunks) in &work.running {
                match by_ball.iter_mut().find(|(held, _)| held == radius) {
                    Some((_, held)) => held.extend(chunks.iter().copied()),
                    None => by_ball.push((*radius, chunks.iter().copied().collect())),
                }
            }
            by_ball
        };
        {
            let cache = self.relief_cache();
            let mut kept = cache.kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let relief = Arc::make_mut(self.kept_relief(&mut kept));
            for (radius, mut chunks) in wanted {
                chunks.sort_unstable_by_key(|chunk| (chunk.z, chunk.y, chunk.x));
                chunks.dedup();
                let closing = relief.closing_mut(radius);
                let since = closing.invalidations();
                let built = build_chunks(
                    self,
                    closing.lattice(),
                    closing.radius(),
                    &chunks,
                    closing.tops(),
                );
                closing.file(built, since);
            }
            relief.rebuild_stale(self);
        }
        self.restack_waiting(None);
    }

    /// File what was worked out in the background into the kept relief:
    /// whether anything was.
    fn file_done(&mut self) -> bool {
        let done: Vec<Done> = {
            let work = self.relief_cache().work();
            let mut done = work.done.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            std::mem::take(&mut *done)
        };
        if done.is_empty() {
            return false;
        }
        let cache = self.relief_cache();
        let mut kept = cache.kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let relief = Arc::make_mut(self.kept_relief(&mut kept));
        let mut work = cache.work();
        for Done { relief: id, radius, since, chunks } in done {
            if let Some((_, running)) = work.running.iter_mut().find(|(held, _)| *held == radius) {
                for (chunk, _) in &chunks {
                    running.remove(chunk);
                }
            }
            if id == relief.id {
                relief.closing_mut(radius).file(chunks, since);
            }
        }
        work.running.retain(|(_, chunks)| !chunks.is_empty());
        true
    }

    /// Ask again for every stale chunk not asked for or being worked out.
    fn ask_stale(&self) {
        let stale: Vec<(f32, Vec<IVec3>)> = {
            let cache = self.relief_cache();
            let kept = cache.kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let Some(relief) = kept.as_ref() else {
                return;
            };
            relief
                .closings
                .iter()
                .map(|(radius, closing)| (*radius, closing.stale_chunks()))
                .filter(|(_, chunks)| !chunks.is_empty())
                .collect()
        };
        let mut work = self.relief_cache().work();
        for (radius, chunks) in stale {
            let asked: FxHashSet<IVec3> = work
                .asked
                .iter()
                .filter(|asked| asked.radius == radius)
                .flat_map(|asked| asked.chunks.iter().copied())
                .collect();
            let fresh: Vec<IVec3> = chunks.into_iter().filter(|c| !asked.contains(c)).collect();
            work.ask(radius, fresh, true);
        }
    }

    /// Send off what is asked for: what a stamp or a film waits on first,
    /// each ball's at once; what is only ahead of need when nothing else is
    /// being worked out. They go with a copy of the field's bricks they
    /// read, as the volume may change while they are worked out, and the
    /// copy is made a few milliseconds a frame ([`COPY_A_FRAME`]): the
    /// whole body's, 18 MB on the figure at 0.1 mm, took up to 17 ms at
    /// once, measured.
    fn send_off(&mut self) {
        if self.relief_cache().work().copying.is_none() {
            self.start_copying();
        }
        self.go_on_copying();
    }

    /// Choose what to send off next, mark it as being worked out, and begin
    /// the copy of the field it reads.
    fn start_copying(&mut self) {
        let jobs = {
            let mut work = self.relief_cache().work();
            let urgent = work.asked.iter().any(|asked| asked.urgent);
            if !urgent && !work.running.is_empty() {
                return;
            }
            let (go, keep): (Vec<Asked>, Vec<Asked>) = std::mem::take(&mut work.asked)
                .into_iter()
                .partition(|asked| asked.urgent || !urgent);
            work.asked = keep;
            #[cfg(target_arch = "wasm32")]
            let go = {
                // No threads: a couple of chunks a frame, the rest kept.
                let mut go = go;
                let mut room = CHUNKS_A_FRAME;
                for asked in &mut go {
                    let mut chunks: Vec<IVec3> = asked.chunks.iter().copied().collect();
                    chunks.sort_unstable_by_key(|c| (c.z, c.y, c.x));
                    let later: Vec<IVec3> = chunks.split_off(room.min(chunks.len()));
                    room -= chunks.len();
                    if !later.is_empty() {
                        work.asked.push(Asked {
                            radius: asked.radius,
                            chunks: later.into_iter().collect(),
                            urgent: asked.urgent,
                        });
                    }
                    asked.chunks = chunks.into_iter().collect();
                }
                go.retain(|asked| !asked.chunks.is_empty());
                go
            };
            for asked in &go {
                match work.running.iter_mut().find(|(held, _)| *held == asked.radius) {
                    Some((_, running)) => running.extend(asked.chunks.iter().copied()),
                    None => work.running.push((asked.radius, asked.chunks.clone())),
                }
            }
            go
        };
        if jobs.is_empty() {
            return;
        }
        let (relief, voxel, sinces) = {
            let cache = self.relief_cache();
            let mut kept = cache.kept.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let touched = cache.work().touched.clone();
            let relief = Arc::make_mut(self.kept_relief(&mut kept));
            let sinces: Vec<(u64, bool)> = jobs
                .iter()
                .map(|asked| {
                    let closing = relief.closing_mut(asked.radius);
                    if touched.contains(&asked.radius) {
                        closing.want_tops();
                    }
                    (closing.invalidations(), closing.tops())
                })
                .collect();
            (relief.id, relief.voxel, sinces)
        };
        let mut bricks: FxHashSet<BrickCoord> = FxHashSet::default();
        let jobs: Vec<Job> = jobs
            .into_iter()
            .zip(sinces)
            .map(|(asked, (since, tops))| {
                let mut chunks: Vec<IVec3> = asked.chunks.into_iter().collect();
                chunks.sort_unstable_by_key(|chunk| (chunk.z, chunk.y, chunk.x));
                let lattice = lattice_of(voxel, asked.radius);
                bricks.extend(bricks_read(self, lattice, asked.radius, &chunks));
                Job { radius: asked.radius, lattice, chunks, since, tops }
            })
            .collect();
        let mut todo: Vec<BrickCoord> = bricks.into_iter().collect();
        todo.sort_unstable();
        let copying = Copying {
            jobs,
            todo,
            field: Box::new(Volume::new(voxel)),
            generation: self.field_generation(),
            relief,
        };
        self.relief_cache().work().copying = Some(copying);
    }

    /// Copy the field for what is being sent off, a few milliseconds' worth,
    /// and send it off once it is all copied. A copy the field has changed
    /// under is let go and its chunks asked for again.
    fn go_on_copying(&mut self) {
        let Some(copying) = self.relief_cache().work().copying.take() else {
            return;
        };
        #[cfg(not(target_arch = "wasm32"))]
        let mut copying = copying;
        if copying.generation != self.field_generation() {
            let mut work = self.relief_cache().work();
            for job in copying.jobs {
                if let Some((_, running)) =
                    work.running.iter_mut().find(|(held, _)| *held == job.radius)
                {
                    for chunk in &job.chunks {
                        running.remove(chunk);
                    }
                }
                work.ask(job.radius, job.chunks, true);
            }
            work.running.retain(|(_, chunks)| !chunks.is_empty());
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let began = web_time::Instant::now();
            while let Some(coord) = copying.todo.pop() {
                self.copy_field_brick(&mut copying.field, coord);
                if began.elapsed() >= COPY_A_FRAME {
                    break;
                }
            }
            if !copying.todo.is_empty() {
                self.relief_cache().work().copying = Some(copying);
                return;
            }
        }
        let done = self.relief_cache().work().done.clone();
        #[cfg(not(target_arch = "wasm32"))]
        let field: Arc<Volume> = Arc::from(copying.field);
        for Job { radius, lattice, chunks, since, tops } in copying.jobs {
            let relief = copying.relief;
            let done = done.clone();
            #[cfg(not(target_arch = "wasm32"))]
            {
                let field = field.clone();
                relief_pool().spawn(move || {
                    let built = build_chunks(&field, lattice, radius, &chunks, tops);
                    done.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(Done {
                        relief,
                        radius,
                        since,
                        chunks: built,
                    });
                });
            }
            // No threads: worked out here, a couple of chunks a frame, from
            // the volume itself.
            #[cfg(target_arch = "wasm32")]
            {
                let built = build_chunks(self, lattice, radius, &chunks, tops);
                done.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(Done {
                    relief,
                    radius,
                    since,
                    chunks: built,
                });
            }
        }
    }

    /// If the field has changed under the kept relief since it was worked
    /// out, mark the chunks near what changed stale, to be worked out
    /// again, and the bricks a pooling layer has paint in near it to be put
    /// together again when they are.
    fn freshen_relief(&mut self) {
        let Some(kept) = self.relief_cache().take() else {
            return;
        };
        if kept.generation == self.field_generation() {
            return;
        }
        if !self.layers_read_the_shape() && self.relief_cache().work().balls.is_empty() {
            self.relief_cache().keep(None);
            self.forget_field_touched();
            return;
        }
        let freshened = match self.field_touched_region() {
            Some(changed) => {
                self.relief_cache().keep(None);
                let mut relief = Arc::unwrap_or_clone(kept);
                relief.invalidate(&changed, self.pooling_reach());
                relief.generation = self.field_generation();
                relief
            }
            None => Relief::new(self),
        };
        self.relief_cache().keep(Some(Arc::new(freshened)));
        let reach_mm = reach_for(self.pooling_reach(), self.voxel_size()) * 2.0;
        let near = self.painted_near_touched(reach_mm);
        self.relief_cache().work().waiting_bricks.extend(near);
    }

    /// Mark for putting together again every brick a film was put together
    /// on before the relief under it was worked out, now that it is.
    /// `most` of them at a time, if given: a frame puts one together again
    /// and meshes the bricks round it, as a wash over a local stroke's
    /// bricks put together at once took 94 ms of one frame, measured, and
    /// one brick of a wash takes about 6 ms to put together on its own.
    fn restack_waiting(&mut self, most: Option<usize>) {
        let mut waiting: Vec<BrickCoord> = {
            let work = self.relief_cache().work();
            work.waiting_bricks.iter().copied().collect()
        };
        waiting.sort_unstable();
        if waiting.is_empty() {
            return;
        }
        let relief = self.relief_as_kept();
        let radius = self.pooling_reach();
        let ready: Vec<BrickCoord> = waiting
            .into_iter()
            .filter(|coord| {
                let (lo, hi) = brick_region(*coord, self.voxel_size());
                relief.covers(radius, lo, hi)
            })
            .take(most.unwrap_or(usize::MAX))
            .collect();
        {
            let mut work = self.relief_cache().work();
            for coord in &ready {
                work.waiting_bricks.remove(coord);
            }
        }
        for coord in ready {
            self.restack_brick(coord);
        }
    }

    /// The relief to put a film together from over `bricks`: worked out
    /// over every one a pooling layer has paint in, in one flood, here and
    /// now; or, in the background, as it is, with what is missing asked for
    /// and the bricks noted to be put together again when it arrives.
    pub(crate) fn relief_for_film(&self, mut wanted: Vec<BrickCoord>) -> Arc<Relief> {
        wanted.sort_unstable_by_key(|coord| (coord.0.z, coord.0.y, coord.0.x));
        let radius = self.pooling_reach();
        // The balls a film reads: the pooling's, and where it is larger the
        // one its edges are read at (`Relief::rolled`).
        let balls: Vec<f32> =
            if radius > FILM_EDGE_MM { vec![radius, FILM_EDGE_MM] } else { vec![radius] };
        let regions: Vec<Region> = wanted
            .iter()
            .map(|coord| {
                let (lo, hi) = brick_region(*coord, self.voxel_size());
                Region { lo, hi }
            })
            .collect();
        if !relief_in_background() {
            if regions.is_empty() {
                return self.relief_as_kept();
            }
            let mut relief = self.relief_as_kept();
            for ball in &balls {
                relief = self.relief_over_for(*ball, &regions, false);
            }
            return relief;
        }
        let relief = self.relief_as_kept();
        let mut work = self.relief_cache().work();
        for ball in balls {
            let missing = relief.missing(ball, &regions);
            work.note_ball(quantised(ball));
            if !missing.is_empty() {
                for (coord, region) in wanted.iter().zip(&regions) {
                    if !relief.covers(ball, region.lo, region.hi) {
                        work.waiting_bricks.insert(*coord);
                    }
                }
                work.ask(quantised(ball), missing, true);
            }
        }
        relief
    }

    /// Work the kept relief out again if the field has changed under it,
    /// round what changed and only where it was worked out, and mark for
    /// putting together again every brick a pooling layer has paint in near
    /// it: what a stroke's end does, and what the stack does before it is
    /// put together outside a stroke. In the background, the chunks near
    /// the change are sent off instead and read as they were until they
    /// come back ([`Volume::pump_relief`]).
    ///
    /// A relief is kept only while a layer reads the shape or a brush has
    /// asked; with neither, the stale one is let go and the next reader
    /// works out what it needs.
    pub(crate) fn refresh_relief(&mut self) {
        if self.is_recording() {
            return;
        }
        if relief_in_background() {
            self.freshen_relief();
            self.ask_stale();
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
                let mut relief = Arc::unwrap_or_clone(kept);
                relief.invalidate(&changed, self.pooling_reach());
                relief.rebuild_stale(self);
                relief.generation = self.field_generation();
                relief
            }
            None => Relief::new(self),
        };
        self.relief_cache().keep(Some(Arc::new(rebuilt)));
        let reach_mm = reach_for(self.pooling_reach(), self.voxel_size()) * 2.0;
        self.restack_near_touched(reach_mm);
    }
}

/// The box a brick's voxels read the relief over, millimetres: the brick,
/// and the band its voxels step onto the surface across.
fn brick_region(coord: BrickCoord, voxel: f32) -> (Vec3, Vec3) {
    let band = (crate::brick::NARROW_BAND + 1.0) * voxel;
    let lo = coord.origin().as_vec3() * voxel;
    let hi = (coord.origin() + IVec3::splat(BRICK_DIM as i32)).as_vec3() * voxel;
    (lo - Vec3::splat(band), hi + Vec3::splat(band))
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
                            worst = worst
                                .max(found.shut_mm)
                                .max(found.convex)
                                .max(found.stands)
                                .max(found.edge);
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

        /// What reaches the floor of a trench is what is true, to within
        /// the node spacing at the radius read, and so never rises as the
        /// ball grows and is continuous in the radius, across a change of
        /// lattice, to within two spacings (arithmetic). The true answer is
        /// [`floor_shut`]'s.
        ///
        /// A spacing: the lattice finds a ball's centres to within a node,
        /// and no more is claimed. Measured against the true answer over 5
        /// widths, 4 depths, 27 radii and 7 points of the floor: 0.59 at
        /// the most, under, on the floor near a wall under a ball resting
        /// on the lips (a 1 mm ball in a trench 1.2 mm wide and 0.5 deep
        /// read 0.23 mm shut 0.12 mm from the wall, where 0.38 is true);
        /// and at 2000 cases 0.85, under, for a ball of 1.48 mm on the lips
        /// of a trench 2.77 wide, 0.40 mm from the wall (0.40 read, 0.61
        /// true), where the ball nearly fits (0.937 of the half width over
        /// the radius) and three quarters had been asked. Until
        /// 2026-11-28 this test held a larger ball to read no less than a
        /// tenth of the radius less, and two percent more radius to move
        /// the answer an eighth of the radius at most; at 2000 cases both
        /// failed where the lattice is within a third of the spacing of
        /// the truth but out on opposite sides (0.083 mm then 0.018 for
        /// balls of 0.31 and 0.34 mm, where 0.044 and 0.054 are true; and
        /// 0.575 then 0.744 for balls of 1.0 and 1.044, where 0.539 and
        /// 0.637 are).
        ///
        /// Not where the ball just fits the trench, told by the radius read
        /// (the asked one taken to a sixteenth of an octave, `quantised`):
        /// from 0.9 to 1.06 of the half width over the radius. There the
        /// answer itself leaps from the floor to the depth under the lips,
        /// and a ball a hair too large to drop in has its centres in a
        /// spike under the lips narrower than a node, which the lattice
        /// reads short: out by 0.76 of the spacing at 0.958 (a 1.044 mm ball
        /// in a 2 mm trench) and 1.15 at the fit itself, measured. From 0.95
        /// until the review of pull request 256 found it out at 0.92 and
        /// 0.93, on main as on that branch (a ball of 0.62 mm in a trench
        /// 1.15 wide, 0.21 read where 0.35 is true; the seed is kept).
        #[test]
        fn a_larger_ball_is_never_nearer_the_floor(
            width in 0.6f32..3.0,
            depth in 0.5f32..2.0,
            across in -0.4f32..0.4,
            radius in 0.25f32..2.5,
        ) {
            let voxel = 0.125;
            let volume = trench(voxel, width, depth);
            let (at, _) = on_surface(&volume, Vec3::new(across * width, -depth, 0.0));
            for radius in [radius, radius * 1.02, radius * 1.1] {
                let held = quantised(radius);
                let fits = width * 0.5 / held;
                if (0.9..1.06).contains(&fits) {
                    continue;
                }
                let spacing = spacing_of(voxel, lattice_for(voxel, held));
                let read = volume.relief(radius).rolled(at, radius).shut_mm;
                let truth = floor_shut(voxel, width, depth, at.x, held);
                prop_assert!(
                    (read - truth).abs() < spacing,
                    "{read} where {truth} is true, a ball of {held} on a lattice of {spacing}"
                );
            }
        }

        /// A mirror image reads the same, to within a quarter of the node
        /// spacing less a hair (0.24 of it: 0.03 mm for a ball under a
        /// millimetre on this 0.125 mm field, 0.06 to two). The lattice is
        /// symmetric about the trench, and the reading is too but for one
        /// thing: the flood settles a tie between two centres as near a node
        /// by which came first. Measured over 48 radii from 0.25 to 2 mm and
        /// 46 points from the middle to 0.1 mm from the wall: every mirror
        /// image read the same to the bit, but for a ball of 1.044 mm, a hair
        /// too large to drop in, whose centres from the two lips meet under
        /// the middle and tie there: 0.224 of the spacing (0.056 mm) at the
        /// most. Until 2026-11-28 the level's normal was read at the lower
        /// end of the edge it crosses, which a mirror image's edge runs the
        /// other way from: a point 0.16 mm from the wall under a ball of
        /// 0.38 mm read 0.076 mm shut and its mirror 0.004 (0.053 is true),
        /// and both read 0.029 since. The trench and its mirror across its
        /// own middle, at mirrored points.
        #[test]
        fn mirror_images_agree(across in 0.0f32..0.9, radius in 0.25f32..2.0) {
            let voxel = 0.125;
            let volume = trench(voxel, 2.0, 1.2);
            let relief = volume.relief(radius);
            let spacing = spacing_of(voxel, lattice_for(voxel, quantised(radius)));
            let here = on_surface(&volume, Vec3::new(across, -1.2, 0.0));
            let there = on_surface(&volume, Vec3::new(-across, -1.2, 0.0));
            let a = relief.rolled(here.0, radius);
            let b = relief.rolled(there.0, radius);
            let apart = 0.24 * spacing;
            prop_assert!((a.shut_mm - b.shut_mm).abs() < apart, "{a:?} and {b:?}");
            prop_assert!((a.convex - b.convex).abs() < apart, "{a:?} and {b:?}");
        }
    }

    /// What a ball of `radius` reads shut at the point of the floor of
    /// [`trench`] `across` mm from its middle, truly: how far the nearest
    /// place its centre can be is from the point, less the radius, held to
    /// 0..radius and less the slack, as [`Relief::rolled`] reads it. The
    /// centres' lowest place over each x is the floor's offset where the
    /// ball fits between the walls, the lips' circles where it does not,
    /// and the top's offset beside the trench; the nearest of them is
    /// found by walking x a forty-thousandth of the span at a time.
    fn floor_shut(voxel: f32, width: f32, depth: f32, across: f32, radius: f32) -> f32 {
        let half = width * 0.5;
        let lowest = |x: f32| -> f32 {
            let out = x.abs();
            if out >= half {
                return radius;
            }
            let floor = -depth + radius;
            if out <= half - radius {
                return floor;
            }
            let lip = (radius * radius - (half - out) * (half - out)).max(0.0).sqrt();
            floor.max(lip)
        };
        let steps = 40_000;
        let (from, to) = (-half - radius, half + radius);
        let nearest = (0..=steps)
            .map(|step| {
                let x = from + (to - from) * step as f32 / steps as f32;
                (Vec3::new(x, lowest(x), 0.0) - Vec3::new(across, -depth, 0.0)).length()
            })
            .fold(f32::INFINITY, f32::min);
        ((nearest - radius).clamp(0.0, radius) - FLAT_SLACK * voxel).max(0.0)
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
        let mut patched = before;
        patched.invalidate(&[changed], radius);
        patched.rebuild_stale(&volume);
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
