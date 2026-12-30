// SPDX-License-Identifier: AGPL-3.0-only

//! Smoothing paint: the paint under the brush is blended together and the
//! shape is not touched (issue 575). The maintainer, 2026-12-21: *"Smooth in
//! paint should be blend instead. I mean you can still call it smooth but it
//! should blend."*
//!
//! At each place the brush is set down, the stamp and each twin of the
//! symmetry, two steps:
//!
//! 1. The mean of the active layer's paint under the brush, colour as light
//!    weighed by its coverage, and the coverage itself. A voxel counts by
//!    how far the brush reaches it (`stroke::Pressed`), by what the mask
//!    leaves free of it ([`free`]), and by whether the surface there faces
//!    the stamp and is not behind its side (`Pressed::before`), so that the
//!    far side of a thin wall, the back of a fold and masked paint are not
//!    mixed in.
//! 2. Each voxel under the brush goes some of the way to that mean: by the
//!    brush's reach, its strength and pressure ([`crate::brush::gain`]), its
//!    pattern, and what the mask leaves free, and not at all where the
//!    surface is not on the side the stamp is on (`brush/behind.rs`).
//!
//! So a stamp never adds a colour the brush was not over, stamps converge
//! on the mean and do not overshoot it, and a layer of one paint, or of
//! none, is left as it is to the bit. The bareness under the brush counts as
//! coverage of nought: an edge of paint goes soft, and reaches a little on
//! to the bare model beside it. The amount of paint does not grow and the
//! area it is on does: one stroke along an edge took 566 painted voxels to
//! 732 (measured in the review of pull request 646).
//!
//! The mean and not a local blur of each voxel's neighbourhood: one number
//! a stamp, which costs one pass over what the brush covers whatever its
//! size. What it does not do is keep a broad gradient under a wide brush.
//!
//! Every twin's mean is taken before any is written, and what a voxel takes
//! of several is rounded to bytes once. A mirrored pair of stamps that
//! overlap on the plane leaves the same paint on both sides of it only where
//! the paint was its own mirror image: a voxel goes toward one mean and then
//! the other, and which is second differs between the sides. On other paint
//! the two sides came out up to 63 levels of 255 apart at a strength of 1
//! (measured in the same review).

use contracts::*;
use glam::{IVec3, Vec3};
use rayon::prelude::*;

use super::Finish;
use super::field::{PaintField, PaintSlab, Rgba, stored};
use super::layers::Holds;
use super::mirror::Asks;
use super::stroke::{PaintStroke, Pressed, dab_box, dab_bricks, encode, light};
use crate::brick::{Brick, BrickCoord, brick_index};
use crate::brush::facing::{on_its_side, speaks};
use crate::brush::{Brush, Stamp, Symmetry, gain};
use crate::mask::free;
use crate::volume::Volume;
use crate::volume::plan::Visit;

/// What a voxel holds, as amounts that can be mixed: its coverage, its
/// colour as light times that coverage, and on a Varnish layer its finish,
/// which cannot be mixed and is one of them or another. What has gathered of
/// a second finish (`varnish.rs`) is not kept where Smooth changes a voxel.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Film {
    coverage: f32,
    light: [f32; 3],
    finish: Option<Finish>,
}

impl Film {
    /// What `held` is, on a Varnish layer or on one of colour.
    fn of(held: Rgba, varnish: bool) -> Self {
        let coverage = f32::from(held[3]) / 255.0;
        if varnish {
            return Self { coverage, light: [0.0; 3], finish: Finish::held(held) };
        }
        let light = std::array::from_fn(|channel| light(held[channel]) * coverage);
        Self { coverage, light, finish: None }
    }

    /// Some of the way to `mean`: `share` of it and the rest of this.
    ///
    /// A finish is one or another, by [`super::stroke::laid`]'s rule: the
    /// voxel keeps its own where it keeps more coverage than comes in, and
    /// takes the mean's otherwise.
    #[debug_requires((0.0..=1.0).contains(&share), "a share is a share")]
    fn toward(self, mean: &Film, share: f32) -> Self {
        let mix = |own: f32, theirs: f32| own + (theirs - own) * share;
        let keeps = self.coverage * (1.0 - share) > mean.coverage * share;
        Self {
            coverage: mix(self.coverage, mean.coverage),
            light: std::array::from_fn(|channel| mix(self.light[channel], mean.light[channel])),
            finish: if keeps { self.finish } else { mean.finish.or(self.finish) },
        }
    }

    /// As a voxel holds it.
    fn held(self, varnish: bool) -> Rgba {
        let alpha = (self.coverage.clamp(0.0, 1.0) * 255.0).round() as u8;
        if alpha == 0 {
            return super::field::BARE;
        }
        if varnish {
            return self.finish.map_or(super::field::BARE, |finish| finish.coat(alpha));
        }
        let [r, g, b] = encode(self.light.map(|c| c / self.coverage));
        stored([r, g, b, alpha])
    }
}

/// Sums toward a mean, in `f64`: a wide brush adds up a hundred thousand
/// voxels, and a layer of one paint has to come out as that paint.
#[derive(Debug, Clone, Copy, Default)]
struct Sums {
    weight: f64,
    coverage: f64,
    light: [f64; 3],
    /// The coverage of each finish, by its place in [`Finish::ALL`].
    finishes: [f64; Finish::ALL.len()],
}

impl Sums {
    fn add(&mut self, film: &Film, weight: f32) {
        let weight = f64::from(weight);
        self.weight += weight;
        self.coverage += weight * f64::from(film.coverage);
        for (sum, light) in self.light.iter_mut().zip(film.light) {
            *sum += weight * f64::from(light);
        }
        if let Some(finish) = film.finish {
            self.finishes[usize::from(finish.byte())] += weight * f64::from(film.coverage);
        }
    }

    fn and(mut self, other: &Self) -> Self {
        self.weight += other.weight;
        self.coverage += other.coverage;
        for (sum, more) in self.light.iter_mut().zip(other.light) {
            *sum += more;
        }
        for (sum, more) in self.finishes.iter_mut().zip(other.finishes) {
            *sum += more;
        }
        self
    }

    /// The mean, or `None` where nothing was weighed. Its finish is the one
    /// with the most coverage, the first of them on a tie.
    fn mean(&self) -> Option<Film> {
        if self.weight <= 0.0 {
            return None;
        }
        let mut finish = None;
        let mut most = 0.0;
        for (one, coverage) in Finish::ALL.into_iter().zip(self.finishes) {
            if coverage > most {
                (finish, most) = (Some(one), coverage);
            }
        }
        Some(Film {
            coverage: (self.coverage / self.weight) as f32,
            light: self.light.map(|sum| (sum / self.weight) as f32),
            finish,
        })
    }
}

impl Volume {
    /// The mean of the active layer's paint under one stamp of `brush`, or
    /// `None` where it reaches nothing that counts. The bricks are read
    /// across every core and added up in one order, so that the same stamp
    /// has the same mean every time.
    ///
    /// The brush is asked as `asks` says, over the bricks `stamp` is on.
    fn mean_paint_under(
        &self,
        brush: &Brush,
        stamp: &Stamp,
        asks: &Asks,
        pressed: &Pressed,
        varnish: bool,
    ) -> Option<Film> {
        let towards = stamp.normal.normalize_or_zero();
        let voxel_size = self.voxel_size();
        let sums: Vec<Sums> = dab_bricks(self, brush, stamp, asks)
            .into_par_iter()
            .filter_map(|(coord, lo, hi)| {
                let field = match self.brick(coord)? {
                    Brick::Uniform(value) if !PaintField::paintable(*value) => return None,
                    field => field,
                };
                let paint = self.paint().slab(coord);
                let mask = self.mask().slab(coord);
                let origin = coord.origin();
                let mut sums = Sums::default();
                for z in lo.z..=hi.z {
                    for y in lo.y..=hi.y {
                        for x in lo.x..=hi.x {
                            let voxel = IVec3::new(x, y, z);
                            let local = voxel - origin;
                            let index =
                                brick_index(local.x as usize, local.y as usize, local.z as usize);
                            let distance = match field {
                                Brick::Uniform(value) => *value,
                                Brick::Dense(values) => values[index],
                            };
                            if !PaintField::paintable(distance) {
                                continue;
                            }
                            let position = voxel.as_vec3() * voxel_size;
                            let weight = pressed.reach(asks.position(voxel, position, voxel_size))
                                * free(self.mask().resolve(mask.byte_at(index)));
                            if weight <= 0.0 {
                                continue;
                            }
                            // The dearest of the three, so asked last.
                            let weight = weight
                                * speaks(self.surface_at(voxel).normal, towards)
                                * pressed.before(voxel);
                            if weight <= 0.0 {
                                continue;
                            }
                            let held = match &paint {
                                PaintSlab::Bare => super::field::BARE,
                                PaintSlab::Uniform(rgba) => *rgba,
                                PaintSlab::Dense(data) => data[index],
                            };
                            sums.add(&Film::of(held, varnish), weight);
                        }
                    }
                }
                Some(sums)
            })
            .collect();
        sums.iter().fold(Sums::default(), Sums::and).mean()
    }
}

/// The places that reach a brick, and room for what each of them gives one
/// voxel: kept with the brick, since there may be [`Symmetry::MAX_TWINS`].
#[derive(Debug, Default)]
struct Reached {
    places: Vec<usize>,
    shares: Vec<(f32, usize)>,
}

/// One place the brush is set down: what it lays where, and the mean there.
struct Place<P> {
    asks: Asks,
    /// Its own voxels: a brick two places reach is walked over the box round
    /// both, and where the bricks lie is not the same either side of a mirror.
    within: (IVec3, IVec3),
    pressed: Pressed,
    pattern: P,
    mean: Film,
}

impl PaintStroke {
    /// Blend the active layer's paint together under one stamp, plus its
    /// twins where symmetry is on. The shape, the mask and every other layer
    /// are left as they are.
    ///
    /// The brush's radius, falloff, strength and pattern and the stamp's
    /// pressure act as they do for a sculpting brush: a stroke builds up
    /// stamp by stamp. A step too small to change a byte changes nothing, so
    /// the last level or two of a difference stay, as they do under the
    /// mask's Blur.
    ///
    /// Of what a stroke holds it reads only where the model is its own mirror
    /// image, which is found once and kept.
    #[debug_requires(
        volume.is_recording(),
        "paint is smoothed inside an undo stroke: that is where what was there is kept"
    )]
    pub fn smooth_symmetric(
        &mut self,
        volume: &mut Volume,
        brush: &Brush,
        stamp: &Stamp,
        symmetry: Symmetry,
        centre: Vec3,
    ) {
        let gain = gain(brush.strength, stamp.pressure);
        if brush.radius <= 0.0 || gain <= 0.0 || volume.paint().is_empty() {
            return;
        }
        let varnish = volume.layers().active_holds() == Holds::Finish;
        // Pressure is in the gain, once, and not in the reach as well.
        let stamp = on_its_side(volume, &Stamp { pressure: 1.0, ..*stamp }, brush.radius);
        let voxel_size = volume.voxel_size();

        // Every mean before any of them is written.
        let mut places = Vec::new();
        let mut visits: Vec<Visit<Reached>> = Vec::new();
        let mut visit_of: rustc_hash::FxHashMap<BrickCoord, usize> = Default::default();
        self.twins.start();
        for (flip, twin) in symmetry.twins(centre).stamps(&stamp) {
            let asks = Asks::of(&stamp, &twin, flip, voxel_size);
            let pressed = Pressed::new(volume, brush, &twin, &asks, &mut self.twins);
            let Some(mean) = volume.mean_paint_under(brush, &twin, &asks, &pressed, varnish) else {
                continue;
            };
            for (coord, lo, hi) in dab_bricks(volume, brush, &twin, &asks) {
                let at = *visit_of.entry(coord).or_insert_with(|| {
                    visits.push(Visit { coord, lo, hi, state: Reached::default() });
                    visits.len() - 1
                });
                let visit = &mut visits[at];
                (visit.lo, visit.hi) = (visit.lo.min(lo), visit.hi.max(hi));
                visit.state.places.push(places.len());
            }
            places.push(Place {
                asks,
                within: dab_box(volume, brush, &asks),
                pressed,
                pattern: brush.pattern.prepare(voxel_size, &asks.stamp),
                mean,
            });
        }

        volume.edit_paint_by_slope(
            &mut visits,
            |reached, voxel, _, position, held, _, protection, slope| {
                let free = free(protection) * gain;
                if free <= 0.0 {
                    return held;
                }
                let share_of = |place: usize| {
                    let place = &places[place];
                    let (lo, hi) = place.within;
                    if voxel.cmplt(lo).any() || voxel.cmpgt(hi).any() {
                        return None;
                    }
                    let position = place.asks.position(voxel, position, voxel_size);
                    let slope = || place.asks.slope(slope.read());
                    let share = place.pressed.lays(voxel, position, slope) * free;
                    (share > 0.0).then(|| (share * place.pattern.weight(position)).clamp(0.0, 1.0))
                };
                let mut film = None;
                let mut blend = |share: f32, place: usize| {
                    let own = film.unwrap_or_else(|| Film::of(held, varnish));
                    film = Some(own.toward(&places[place].mean, share));
                };
                if let [place] = reached.places[..] {
                    if let Some(share) = share_of(place) {
                        blend(share, place);
                    }
                } else {
                    // The places that take the most first, and not in the order
                    // of the copies: beside a mirror's plane two places reach a
                    // voxel, and its image by the same two shares the other way
                    // about.
                    let Reached { places, shares } = reached;
                    shares.clear();
                    shares.extend(
                        places.iter().filter_map(|place| Some((share_of(*place)?, *place))),
                    );
                    shares.sort_by(|one, other| other.0.total_cmp(&one.0));
                    shares.iter().for_each(|(share, place)| blend(*share, *place));
                }
                film.map_or(held, |film| film.held(varnish))
            },
        );
    }
}

#[cfg(test)]
#[path = "smooth_tests.rs"]
mod tests;
