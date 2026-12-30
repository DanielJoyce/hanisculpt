// SPDX-License-Identifier: AGPL-3.0-only

//! The largest size a displacement map can be set down at, where a drag asks
//! for more.
//!
//! **Found from the map in hand on the surface under it, and not from a
//! table** (issue 277). A stamp's box may be only so big. The box is the map's
//! square, wider by as much as the map leans, by its height, and its height
//! takes in how far the surface under the square is from the square's plane:
//! as much as half the square where the square runs off the edge of the model.
//! So what fits turns on the map, on where it is, on which way the drag turns
//! it and on each mirror, and the bound on a drag
//! ([`Hani::largest_insert_mm`](super::Hani::largest_insert_mm)) knows none of
//! that. A mend that named the three maps that come with the application was
//! turned down by the maintainer: "But that doesn't help if a new map is
//! added." With symmetry on, what fits is what the stamps of every mirror come
//! to together.
//!
//! **The largest below which every size tried fits** (issue 282). Fitting is
//! not all one way: the surface is measured at points, and a hole narrower than
//! the space between them is met at some sizes and not at others. Halved toward
//! from what the drag asked for, the size held jumped by 23 voxels as the drag
//! went on by half of one. So the sizes tried are the same whatever is asked,
//! each [`RUNG`] of the last, and only the gap to the first that does not fit
//! is halved.
//!
//! **And that a size asked for fits does not settle it.** A smaller one may
//! not, and then the drag has been held on its way here: let go, the map would
//! jump, and *At its largest* come and go as the drag went on. So the sizes
//! below are asked too, each of what costs least first: of the worst ground
//! there can be, which measures nothing ([`Heights::worst`]); of the ground
//! where it is above the square, and the worst below
//! ([`Heights::under_at_worst`]); and only then of the ground there is.

use std::sync::atomic::{AtomicI64, Ordering};

use glam::{Mat3, Vec3};
use hani_core::region::MAX_SAMPLES;
use hani_core::solid::{Heights, Placed, Relief, Square};
use hani_core::{Flip, Volume};
use rayon::prelude::*;

/// How much larger each size tried is than the one before.
const RUNG: f32 = 1.02;

/// How many times the gap between a size that fits and the next that does not
/// is halved: to a part in three thousand of the size (arithmetic: a fiftieth
/// over two to the sixth), under a tenth of a voxel.
const STEPS: usize = 6;

/// Where one stamp of a map goes, in the gesture's own place or in a mirror,
/// and the surface under it there.
pub(super) struct Drape {
    pub centre: Vec3,
    pub frame: Mat3,
    pub half: f32,
    pub heights: Heights,
}

impl Drape {
    /// How many voxels of `volume` this stamp's box is. Nought for a stamp
    /// that is none.
    pub fn samples(&self, relief: &Relief, volume: &Volume, turned: bool) -> i64 {
        let size = volume.voxel_size();
        Square::on(relief, &self.heights, self.centre, self.frame, self.half, size, turned)
            .map_or(0, |square| square.samples(volume))
    }
}

/// A map being set down on a body, at whatever size.
pub(super) struct Fit<'a> {
    pub relief: &'a Relief,
    pub volume: &'a Volume,
    /// The gesture's own side and each mirror's.
    pub sides: Vec<Flip>,
    /// Inside out.
    pub turned: bool,
    pub seat: Placed,
}

impl Fit<'_> {
    /// A stamp for each side at `half` from its middle to its edge, on what
    /// `ground` says is under it. A side in a mirror has a frame with its axes
    /// the other way round, and is draped on the surface that is THERE, which
    /// need not be the mirror of the surface here.
    ///
    /// Nothing when all of them **together** are more than one stamp may be:
    /// their boxes, counted in voxels and summed, against [`MAX_SAMPLES`]. The
    /// map is in every mirror or in none. With symmetry each stamp could be as
    /// large as one may be and be set down, and was at first, for seconds a
    /// move (the review of pull request 280). What a move costs, held so, is
    /// in `docs/PERFORMANCE.md`, "A map dragged large".
    fn on(&self, half: f32, ground: impl Fn(Vec3, Mat3) -> Heights + Sync) -> Option<Vec<Drape>> {
        // None is measured once those that were are too many together. No box
        // is under nought, so it is the same answer whichever comes first.
        let samples = AtomicI64::new(0);
        (self.sides.par_iter())
            .map(|flip| {
                let centre = flip.point(self.seat.centre);
                let frame = Mat3::from_cols(
                    flip.direction(self.seat.frame.x_axis),
                    flip.direction(self.seat.frame.y_axis),
                    flip.direction(self.seat.frame.z_axis),
                );
                let drape = Drape { centre, frame, half, heights: ground(centre, frame) };
                let own = drape.samples(self.relief, self.volume, self.turned);
                let own = own.clamp(0, MAX_SAMPLES + 1);
                let together = samples.fetch_add(own, Ordering::Relaxed) + own;
                (together <= MAX_SAMPLES).then_some(drape)
            })
            .collect()
    }

    /// The stamps at `half` on the surface under them, the body **as it was
    /// before the stroke**, which is what a stamp is draped on however often
    /// it is set down again; or nothing where they are too big.
    pub fn at(&self, half: f32) -> Option<Vec<Drape>> {
        self.on(half, |centre, frame| Heights::under(self.volume, self.relief, centre, frame, half))
    }

    /// Whether the stamps at `half` fit whatever is under them.
    fn anywhere(&self, half: f32) -> bool {
        self.on(half, |_, _| Heights::worst(half / self.volume.voxel_size())).is_some()
    }

    /// Whether the stamps at `half` fit, asked first of what costs less.
    fn holds(&self, half: f32) -> bool {
        (self.on(half, |centre, frame| {
            Heights::under_at_worst(self.volume, self.relief, centre, frame, half)
        }))
        .is_some()
            || self.at(half).is_some()
    }

    /// The seat the drag asks for, or the same seat at the largest that can be
    /// set down, its stamps, and whether it was held. See the module's notes.
    pub fn held(&self) -> (Placed, Vec<Drape>, bool) {
        let asked = self.seat.half;
        let first = Some(self.volume.voxel_size());
        let rungs: Vec<f32> = std::iter::successors(first, |half| Some(half * RUNG))
            .take_while(|half| *half < asked)
            .collect();
        // On the worst ground a larger box is round a smaller one, so that is
        // one way and is halved toward. The rest are asked in turn.
        let anywhere = rungs.partition_point(|half| self.anywhere(*half));
        let count = (rungs[anywhere..].iter())
            .position(|half| !self.holds(*half))
            .map_or(rungs.len(), |more| anywhere + more);
        let mut fits = rungs[..count].last().copied().unwrap_or(0.0);
        // The first that does not fit, or what is asked for if all under it do.
        let mut too_big = rungs.get(count).copied().unwrap_or(asked);
        if too_big == asked
            && let Some(drapes) = self.at(asked)
        {
            return (self.seat, drapes, false);
        }
        for _ in 0..STEPS {
            let half = (fits + too_big) * 0.5;
            *(if self.holds(half) { &mut fits } else { &mut too_big }) = half;
        }
        (Placed { half: fits, ..self.seat }, self.at(fits).unwrap_or_default(), true)
    }
}

#[cfg(test)]
mod tests {
    use hani_core::solid::{BuiltInMap, Form};
    use hani_core::{MirrorAxis, Symmetry};

    use super::super::maps::{self, MapOf};
    use super::*;

    /// No symmetry, three mirrors, sixteen round an axis, and both.
    fn symmetries() -> [(&'static str, Symmetry); 4] {
        let all =
            MirrorAxis::ALL.into_iter().fold(Symmetry::OFF, |all, axis| all.with_axis(axis, true));
        [
            ("no symmetry", Symmetry::OFF),
            ("three mirrors", all),
            ("16 round", Symmetry::OFF.with_radial(16, MirrorAxis::Z)),
            ("16 round and three mirrors", all.with_radial(16, MirrorAxis::Z)),
        ]
    }

    fn ball() -> Volume {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::ZERO, 60.0);
        volume
    }

    fn seat(half: f32) -> Placed {
        let out = Vec3::new(0.48, 0.6, 0.64);
        let side = out.cross(Vec3::X).normalize();
        let frame = Mat3::from_cols(side, out.cross(side), out);
        Placed { form: Form::Ball, centre: out * 60.0, frame, half, deep: 1.0 }
    }

    fn fit<'a>(relief: &'a Relief, volume: &'a Volume, symmetry: Symmetry, half: f32) -> Fit<'a> {
        let sides = symmetry.twins(Vec3::ZERO).iter().copied().collect();
        Fit { relief, volume, sides, turned: false, seat: seat(half) }
    }

    /// The search as it is told: every size measured, the smallest first.
    fn one_at_a_time(fit: &Fit<'_>) -> (f32, bool) {
        let asked = fit.seat.half;
        let (mut fits, mut next) = (0.0, fit.volume.voxel_size());
        while next < asked && fit.at(next).is_some() {
            (fits, next) = (next, next * RUNG);
        }
        let mut too_big = next.min(asked);
        if too_big == asked && fit.at(asked).is_some() {
            return (asked, false);
        }
        for _ in 0..STEPS {
            let half = (fits + too_big) * 0.5;
            *(if fit.at(half).is_some() { &mut fits } else { &mut too_big }) = half;
        }
        (fits, true)
    }

    /// What is not measured and what is measured out of turn changes nothing
    /// of the size: it is that of the search one size at a time, to the bit.
    #[test]
    fn the_size_is_that_of_every_size_measured_in_turn() {
        // A ball, and a plate 3 voxels thick that the square runs off, which a
        // cutter is set down on too.
        let mut plate = Volume::new(1.0);
        let (lo, hi) = (glam::IVec3::new(-52, -52, -5), glam::IVec3::new(52, 52, 5));
        plate.edit_voxels(lo, hi, |_, at, _| {
            (at.abs() - Vec3::new(48.0, 48.0, 1.5)).max_element().clamp(-3.0, 3.0)
        });
        let on_top = Placed { centre: Vec3::Z * 1.5, frame: Mat3::IDENTITY, ..seat(0.0) };
        let bodies = [("ball", ball(), seat(0.0), false), ("plate", plate, on_top, true)];
        let (mut holds, mut tried) = (0, 0);
        for kind in BuiltInMap::ALL {
            let relief = maps::relief(MapOf::BuiltIn(kind)).expect("a shape");
            for (body, volume, seat, turned) in &bodies {
                for (name, symmetry) in symmetries() {
                    // Many stamps at many sizes are slow measured in turn.
                    let sizes: &[f32] = match name {
                        "no symmetry" => &[0.7, 64.0, 200.0],
                        "three mirrors" => &[40.0, 110.0],
                        _ => &[40.0],
                    };
                    for half in sizes {
                        let mut fit = fit(&relief, volume, symmetry, *half);
                        fit.seat = Placed { half: *half, ..*seat };
                        fit.turned = *turned;
                        let (found, stamps, held) = fit.held();
                        let in_turn = one_at_a_time(&fit);
                        let case = format!("{kind:?}, {body}, {name}, {half}");
                        assert_eq!((found.half, held), in_turn, "{case}");
                        assert_eq!(stamps.len(), fit.sides.len(), "{case}");
                        holds += usize::from(held);
                        tried += 1;
                    }
                }
            }
        }
        assert!(holds >= 6 && tried - holds >= 6, "{holds} of {tried} held");
    }

    /// What finding the size costs, beside the one measurement it was where
    /// what was asked for fits, and the twelve halvings it was where not. Run
    /// by hand, in a release build.
    #[test]
    #[ignore = "a measurement, run by hand"]
    fn what_finding_the_size_costs() {
        let volume = ball();
        let least = |work: &dyn Fn()| {
            let times = (0..5).map(|_| {
                let began = web_time::Instant::now();
                work();
                began.elapsed().as_secs_f64() * 1.0e3
            });
            times.fold(f64::INFINITY, f64::min)
        };
        for (name, symmetry) in symmetries() {
            for half in [32.0_f32, 64.0, 128.0, 200.0] {
                let mut line = format!("{name}, {half}:");
                for kind in BuiltInMap::ALL {
                    let relief = maps::relief(MapOf::BuiltIn(kind)).expect("a shape");
                    let fit = fit(&relief, &volume, symmetry, half);
                    let was = least(&|| {
                        if fit.at(half).is_none() {
                            let (mut fits, mut too_big) = (0.0, half);
                            for _ in 0..12 {
                                let half = (fits + too_big) * 0.5;
                                *(if fit.at(half).is_some() { &mut fits } else { &mut too_big }) =
                                    half;
                            }
                        }
                    });
                    let is = least(&|| {
                        std::hint::black_box(fit.held());
                    });
                    let held = if fit.held().2 { "held" } else { "fits" };
                    line += &format!(" {kind:?} {held} {was:.1} -> {is:.1},");
                }
                println!("{line}");
            }
        }
    }
}
