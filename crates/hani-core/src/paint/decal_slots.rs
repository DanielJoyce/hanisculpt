// SPDX-License-Identifier: AGPL-3.0-only

//! A decal as a few flat colours, each a slot that a paint can be put in:
//! issue 216, stage 1. Asked for by the maintainer on 2026-11-28: "Decals
//! should maybe support some kind of indexed color system so they can be
//! recolored as necessary?", and then "Decals can stamp metallics, recolor
//! before dab, 8 is a good place to start."
//!
//! # What a picture is read as
//!
//! Up to [`MAX_SLOTS`] colours, the slots, and for each pixel which slot it
//! is, how much of it there is (the picture's alpha), and, on a soft edge
//! between two colours, which other slot it runs into and how far. So a
//! soft edge stays soft whatever its two sides are given, and a picture of
//! a few flat colours laid in the colours the file gave them is the
//! picture as it was, to a level or so a channel.
//!
//! # How the slots are found
//!
//! Every colour of the picture is weighed by its alpha, in whole levels.
//! The colours are sorted into boxes of 8 levels a channel, and the most
//! common colour of each of the 48 heaviest boxes (`CANDIDATES`) is a
//! candidate: so a flat colour, which is most of its box, is a candidate
//! exactly as the file has it. A candidate that is not a flat colour of
//! the picture and is within [`FLAT_OFF`] of one (a colour of the soft edge
//! beside it, which is the most common of a box of its own) is every flat
//! colour within [`FLAT_OFF`] of it instead: see [`candidates_of`], and
//! issue 301 for what was read without it. So a slot is a flat colour of
//! the picture exactly, or is beside none. The slots are then taken from
//! the candidates one at a time, each time the one that leaves the picture
//! nearest to being stood for (each colour's distance from it, no more
//! than [`OFF`], weighed by how much of the picture it is), until a slot
//! would stand for less than [`LEAST_GAIN`] of the picture more, or there
//! are eight.
//!
//! A colour is stood for when the nearest mix of two slots (or one slot
//! alone) is within [`OFF`] of it in Oklab, a perceptual space; the mix is
//! found in sRGB values, which are what the dab mixes and what a picture's
//! soft edges were drawn in. A *flat* colour, with patches of the picture
//! in it (see [`FLAT`]), must be within [`FLAT_OFF`] of one slot alone: a
//! purple band between a red and a blue is a slot of its own and not half
//! of each, where the soft edge between the red and the blue is a mix. And it
//! is laid as that slot alone, though a mix may be nearer it in sRGB: a
//! brown whose slot is another brown got a little of a teal (issue 305).
//!
//! Which colours are flat is asked of each pixel's four neighbours, and the
//! rest is a function of how much of each colour the picture has, taken in
//! the order of the colours themselves: so the slots are the same whatever
//! order the pixels are visited in, and the same every time.
//!
//! # A picture eight colours cannot stand for
//!
//! A photograph, a painting, a picture shaded in many hues: more than
//! [`MOST_OFF`] of it (by alpha) is not stood for by its slots. Such a
//! picture is not slotted: it is dabbed in its own colours, as before. The
//! measure and its threshold were set from test pictures (`how_pictures_fit`
//! in `paint/decal_slot_tests.rs`); the numbers are in `docs/PAINT-RACK.md`,
//! section 6.

use contracts::{debug_ensures, debug_requires};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

use super::decal::Picture;
use super::layers::LayerId;

/// The most slots a picture is read as.
pub const MAX_SLOTS: usize = 8;

/// How far, in Oklab, a pixel may be from the nearest mix of its slots
/// and still be stood for by them. About two and a half of the least
/// difference an eye sees side by side (Oklab's is near 0.02).
pub const OFF: f32 = 0.05;

/// How much of a picture, by alpha, may be not stood for by its slots
/// before it is taken as one that eight flat colours cannot stand for.
/// Set between the test pictures: of those slotted, the most off was a
/// JPEG at quality 60 (1.7%) and a smooth illustration (1.9%); of those
/// not, the least off were a cartoon shaded in gradients (2.6%), another
/// illustration (3.2%) and the photographs (4.3% to 36%; ImageMagick's
/// rose 5.4%).
pub const MOST_OFF: f32 = 0.025;

/// The least share of a picture a slot must stand for that the slots
/// before it did not, to be a slot.
pub const LEAST_GAIN: f32 = 0.002;

/// How much of a picture, by alpha, a colour's steady pixels must be for
/// it to be a flat colour of it, which a slot must stand for alone, and
/// not a soft edge, which may be a mix of two: so a purple beside a red
/// and a blue is a slot of its own, and not half of each. A pixel is
/// steady when its four neighbours are its colour: inside a patch of it,
/// where a soft edge's pixels are each beside others.
pub const FLAT: f32 = 0.002;

/// How far, in Oklab, a flat colour may be from one slot alone and still
/// be stood for by it: near the least difference an eye sees side by side.
/// So two flat colours a little apart are two slots, as the eye's pupil
/// and its lid line are (0.034 apart).
pub const FLAT_OFF: f32 = 0.02;

/// Colours sorted into boxes this many bits a channel.
const BOX_BITS: u32 = 5;

/// The most candidates the slots are chosen from: the heaviest boxes.
const CANDIDATES: usize = 48;

/// The most distinct colours the fit is asked of one by one; a picture
/// of more is asked by its boxes, each at its mean.
const EXACT_POINTS: usize = 8192;

/// One pixel of a slotted picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SlotPixel {
    /// The slot it is most of.
    pub slot: u8,
    /// The slot a soft edge runs into, the same as `slot` where there is
    /// none.
    pub other: u8,
    /// How much of `other` it is, 0..=128 of 255.
    pub mix: u8,
    /// How much of it there is: the picture's alpha.
    pub alpha: u8,
}

/// How well a picture's slots stand for it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Fit {
    /// The share of the picture, by alpha, further than [`OFF`] from the
    /// nearest mix of its slots.
    pub off: f32,
    /// How far from it the picture is on average, by alpha, in Oklab.
    pub mean: f32,
    /// How many slots were found.
    pub slots: usize,
}

impl Fit {
    /// Whether eight flat colours stand for the picture.
    pub fn stands(&self) -> bool {
        self.slots > 0 && self.off <= MOST_OFF
    }
}

/// A picture read as slots of flat colour. See the module's notes.
#[derive(Debug, Clone, PartialEq)]
pub struct Slots {
    pub width: usize,
    pub height: usize,
    /// The colour the file gave each slot, sRGB, the slot that is most of
    /// the picture first.
    pub colours: Vec<[u8; 3]>,
    /// Row by row from the top, as the picture's.
    pub pixels: Vec<SlotPixel>,
    /// How well they stand for it.
    pub fit: Fit,
}

/// What a slot is laid in: a colour, and the layer it goes on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotInk {
    /// sRGB.
    pub colour: [u8; 3],
    pub layer: LayerId,
}

/// A colour weighed by how much of the picture it is.
#[derive(Debug, Clone, Copy)]
struct Point {
    /// sRGB, 0..=1.
    rgb: [f32; 3],
    lab: [f32; 3],
    /// How much of the picture it is, by alpha, in levels of 255.
    weight: f32,
    /// Whether it is so much of the picture that it is a colour of it, and
    /// not a soft edge between two: see [`FLAT`].
    flat: bool,
}

impl Point {
    fn of(levels: [u8; 3], weight: u64, flat: bool) -> Self {
        let rgb = levels.map(|c| f32::from(c) / 255.0);
        Self { rgb, lab: oklab_of_levels(levels), weight: weight as f32, flat }
    }
}

/// The colours of a picture sorted into boxes of [`BOX_BITS`] a channel:
/// one box's, each weighed by alpha in levels of 255.
#[derive(Debug, Clone, Copy, Default)]
struct ColourBox {
    weight: u64,
    /// Each channel times its weight, summed.
    sum: [u64; 3],
    /// The most common colour in it, and its weight.
    mode: [u8; 3],
    mode_weight: u64,
    /// How much of it is steady: see [`FLAT`].
    steady: u64,
}

/// How much of each colour of `picture` is steady, by alpha: a pixel whose
/// four neighbours in the picture are its colour and not clear.
pub(super) fn steady_weights(picture: &Picture) -> FxHashMap<[u8; 3], u64> {
    let (width, height) = (picture.width, picture.height);
    let mut steady: FxHashMap<[u8; 3], u64> = FxHashMap::default();
    let rgb = |pixel: [u8; 4]| [pixel[0], pixel[1], pixel[2]];
    for y in 0..height {
        for x in 0..width {
            let pixel = picture.rgba[y * width + x];
            if pixel[3] == 0 {
                continue;
            }
            let same = |nx: Option<usize>, ny: Option<usize>| match (nx, ny) {
                (Some(nx), Some(ny)) if nx < width && ny < height => {
                    let other = picture.rgba[ny * width + nx];
                    other[3] > 0 && rgb(other) == rgb(pixel)
                }
                // Off the picture: as the pixel is.
                _ => true,
            };
            if same(x.checked_sub(1), Some(y))
                && same(Some(x + 1), Some(y))
                && same(Some(x), y.checked_sub(1))
                && same(Some(x), Some(y + 1))
            {
                *steady.entry(rgb(pixel)).or_default() += u64::from(pixel[3]);
            }
        }
    }
    steady
}

/// The flat colours of a picture, in the colours' own order: each one whose
/// steady pixels are at least [`FLAT`] of the picture, `whole` being all of
/// the picture's alpha in levels and `steady` from [`steady_weights`].
fn flat_colours(steady: &FxHashMap<[u8; 3], u64>, whole: u64) -> Vec<[u8; 3]> {
    let least = (FLAT * whole as f32).ceil() as u64;
    let mut flats: Vec<[u8; 3]> =
        steady.iter().filter(|(_, weight)| **weight >= least).map(|(rgb, _)| *rgb).collect();
    flats.sort_unstable();
    flats
}

/// The flat colour of `flats` nearest `rgb` in Oklab and within
/// [`FLAT_OFF`] of it, the first in their order on a tie: the flat colour a
/// slot of `rgb` would stand for alone.
fn flat_colour_beside(flats: &[[u8; 3]], rgb: [u8; 3]) -> Option<[u8; 3]> {
    flats_beside(flats, rgb).first().copied()
}

/// What the slots are chosen from: `modes`, the most common colour of each
/// of the heaviest boxes, heaviest first, with each that is not a flat
/// colour of the picture and is within [`FLAT_OFF`] of one or more made
/// every flat colour within [`FLAT_OFF`] of it, nearest first, and each
/// colour once.
///
/// Without this a slot could be a colour of a soft edge and not the flat
/// colour beside it (issue 301: a green of 258 pixels, `[0, 255, 0]`, read
/// as `[9, 255, 9]`, which one pixel of its edge towards a white had). A
/// slot is scored when it is taken, and until the colour on the far side
/// of a soft edge is a slot too, the edge's pixels are each scored by how
/// far they are from the slot alone: a colour a little way along the edge
/// is nearer them, and that could count for more than the flat colour's
/// own pixels being 0.0014 from it, a thirty-fifth of [`OFF`]. The slot
/// then stood for the flat colour alone, within [`FLAT_OFF`], so the flat
/// colour never became a slot itself, and the decal was laid a few levels
/// off the colour its file has.
///
/// Every flat colour within [`FLAT_OFF`] of the mode, and not only the
/// nearest, because the mode of a box can be the candidate that stood for
/// more than one flat colour of that box. Three browns of a picture,
/// `[85, 68, 0]`, `[86, 71, 0]` and `[83, 65, 6]`, have as their box's most
/// common colour `[80, 71, 13]`, of their soft edges, within 0.0176 of all
/// three. Made the nearest brown alone, `[86, 71, 0]`, it is 0.0205 from
/// `[83, 65, 6]`, which then has no candidate within [`FLAT_OFF`], and the
/// picture was refused where `[80, 71, 13]` had been taken as a slot.
#[debug_ensures(ret.iter().all(|rgb| flats.contains(rgb) || flat_colour_beside(flats, *rgb).is_none()), "a candidate is a flat colour, or beside none")]
#[debug_ensures(ret.iter().all(|rgb| modes.contains(rgb) || modes.iter().any(|mode| flats_beside(flats, *mode).contains(rgb))), "a candidate is a mode, or a flat colour beside one")]
#[debug_ensures(modes.iter().all(|mode| {
    let beside = flats_beside(flats, *mode);
    if flats.contains(mode) || beside.is_empty() {
        ret.contains(mode)
    } else {
        beside.iter().all(|flat| ret.contains(flat))
    }
}), "a mode is a candidate, or every flat colour beside it is")]
#[debug_ensures(ret.iter().enumerate().all(|(at, rgb)| !ret[..at].contains(rgb)), "each colour once")]
#[debug_ensures(ret.len() <= modes.len() + flats.len())]
pub(super) fn candidates_of(modes: &[[u8; 3]], flats: &[[u8; 3]]) -> Vec<[u8; 3]> {
    let mut candidates: Vec<[u8; 3]> = Vec::with_capacity(modes.len());
    let mut take = |candidate: [u8; 3]| {
        if !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    };
    for mode in modes {
        if flats.binary_search(mode).is_ok() {
            take(*mode);
            continue;
        }
        let beside = flats_beside(flats, *mode);
        if beside.is_empty() {
            take(*mode);
        }
        beside.into_iter().for_each(&mut take);
    }
    candidates
}

/// Every flat colour of `flats` within [`FLAT_OFF`] of `rgb` in Oklab,
/// nearest first, and in their order on a tie.
fn flats_beside(flats: &[[u8; 3]], rgb: [u8; 3]) -> Vec<[u8; 3]> {
    let lab = oklab_of_levels(rgb);
    let mut beside: Vec<([u8; 3], f32)> = flats
        .iter()
        .map(|flat| (*flat, distance(lab, oklab_of_levels(*flat))))
        .filter(|(_, d)| *d <= FLAT_OFF)
        .collect();
    beside.sort_by(|a, b| a.1.total_cmp(&b.1));
    beside.into_iter().map(|(flat, _)| flat).collect()
}

/// Whether no slot of `slots` is a colour beside a flat colour of
/// `picture` and not that colour: what [`Slots::read`] promises of a
/// picture's flat colours. See [`candidates_of`].
fn flat_colours_are_kept(picture: &Picture, slots: &[[u8; 3]]) -> bool {
    let whole: u64 = picture.rgba.iter().map(|pixel| u64::from(pixel[3])).sum();
    let flats = flat_colours(&steady_weights(picture), whole);
    slots.iter().all(|rgb| flats.contains(rgb) || flat_colour_beside(&flats, *rgb).is_none())
}

/// How near a colour is to the slots so far.
#[derive(Debug, Clone, Copy)]
struct Near {
    /// To the nearest mix of two of them, or one alone, in sRGB, squared:
    /// what chooses the mix.
    d2: f32,
    /// To that mix, in Oklab.
    mix: f32,
    /// To the nearest one alone, in Oklab.
    alone: f32,
}

impl Near {
    const NONE: Near = Near { d2: f32::INFINITY, mix: f32::INFINITY, alone: f32::INFINITY };

    /// How far `point` is from being stood for, in Oklab, and whether it
    /// is off: a flat colour by one slot alone within [`FLAT_OFF`], any
    /// other by a mix within [`OFF`].
    fn of(self, point: &Point) -> (f32, bool) {
        if point.flat {
            (self.alone, self.alone > FLAT_OFF)
        } else {
            let error = self.mix.min(self.alone);
            (error, error > OFF)
        }
    }

    /// What it costs the choice of a slot: how far it is from being stood
    /// for, and no more than [`OFF`] where it is off, so that a colour
    /// that is far off counts as one that is a little.
    fn cost(self, point: &Point) -> f32 {
        let (error, off) = self.of(point);
        point.weight * if off { OFF } else { error }
    }
}

impl Slots {
    /// Read a picture as slots, or say how far it is from being one.
    /// `Err` is a picture eight flat colours cannot stand for, or one with
    /// nothing in it.
    #[debug_ensures(ret.as_ref().is_ok() == ret.as_ref().map_or_else(|fit| fit.stands(), |slots| slots.fit.stands()))]
    #[debug_ensures(ret.as_ref().is_err() || ret.as_ref().is_ok_and(|slots| slots.pixels.len() == picture.rgba.len() && (1..=MAX_SLOTS).contains(&slots.colours.len())))]
    #[debug_ensures(ret.as_ref().is_err() || ret.as_ref().is_ok_and(|slots| flat_colours_are_kept(picture, &slots.colours)), "a slot is a flat colour of the picture, or beside none")]
    pub fn read(picture: &Picture) -> Result<Slots, Fit> {
        // How much of each colour there is, by alpha, in the colours' own
        // order: in whole levels, so that the sums are the same whatever
        // order the pixels come in.
        let mut weights: FxHashMap<[u8; 3], u64> = FxHashMap::default();
        for pixel in &picture.rgba {
            if pixel[3] > 0 {
                *weights.entry([pixel[0], pixel[1], pixel[2]]).or_default() += u64::from(pixel[3]);
            }
        }
        let mut colours: Vec<([u8; 3], u64)> = weights.into_iter().collect();
        colours.sort_unstable_by_key(|(rgb, _)| *rgb);
        let whole: u64 = colours.iter().map(|(_, weight)| weight).sum();
        if whole == 0 {
            return Err(Fit::default());
        }
        let total = whole as f32;
        let flat = (FLAT * total).ceil() as u64;
        let steady = steady_weights(picture);
        let flats = flat_colours(&steady, whole);
        let is_flat = |rgb: &[u8; 3]| flats.binary_search(rgb).is_ok();

        // Boxes: each one's weight, its colours summed, its most common
        // colour (the first in the colours' order on a tie), and its steady
        // weight.
        let box_of = |rgb: [u8; 3]| -> u32 {
            let shift = 8 - BOX_BITS;
            (u32::from(rgb[0] >> shift) << (2 * BOX_BITS))
                | (u32::from(rgb[1] >> shift) << BOX_BITS)
                | u32::from(rgb[2] >> shift)
        };
        let mut boxes: FxHashMap<u32, ColourBox> = FxHashMap::default();
        for (rgb, weight) in &colours {
            let held = boxes
                .entry(box_of(*rgb))
                .or_insert(ColourBox { mode: *rgb, ..ColourBox::default() });
            held.weight += weight;
            for (sum, channel) in held.sum.iter_mut().zip(rgb) {
                *sum += weight * u64::from(*channel);
            }
            if *weight > held.mode_weight {
                held.mode = *rgb;
                held.mode_weight = *weight;
            }
            held.steady += steady.get(rgb).copied().unwrap_or(0);
        }
        let mut boxes: Vec<(u32, ColourBox)> = boxes.into_iter().collect();
        boxes.sort_unstable_by_key(|(key, _)| *key);
        let points: Vec<Point> = if colours.len() <= EXACT_POINTS {
            colours.iter().map(|(rgb, weight)| Point::of(*rgb, *weight, is_flat(rgb))).collect()
        } else {
            boxes
                .iter()
                .map(|(_, held)| {
                    let mean = held
                        .sum
                        .map(|channel| ((channel + held.weight / 2) / held.weight).min(255) as u8);
                    Point::of(mean, held.weight, held.steady >= flat)
                })
                .collect()
        };
        let mut heaviest: Vec<&(u32, ColourBox)> = boxes.iter().collect();
        heaviest.sort_by(|a, b| b.1.weight.cmp(&a.1.weight).then(a.0.cmp(&b.0)));
        let modes: Vec<[u8; 3]> =
            heaviest.iter().take(CANDIDATES).map(|(_, held)| held.mode).collect();
        // Only its colour is asked of a candidate, so it is given no weight.
        let candidates: Vec<Point> = candidates_of(&modes, &flats)
            .into_iter()
            .map(|rgb| Point::of(rgb, 0, is_flat(&rgb)))
            .collect();

        // The slots, one at a time: each the candidate that leaves the
        // picture nearest to being stood for, until one more would stand
        // for too little more of it.
        let mut chosen: Vec<usize> = Vec::new();
        let mut best = vec![Near::NONE; points.len()];
        let mut off = total;
        while chosen.len() < MAX_SLOTS && (chosen.is_empty() || off > 0.0) {
            let tried: Vec<(usize, f32, f32)> = (0..candidates.len())
                .into_par_iter()
                .filter(|at| !chosen.contains(at))
                .map(|at| {
                    let (cost, left_off) = Self::with(&points, &best, &candidates, &chosen, at)
                        .fold((0.0, 0.0), |(cost, off), (point, near)| {
                            let is_off = near.of(point).1;
                            (cost + near.cost(point), off + if is_off { point.weight } else { 0.0 })
                        });
                    (at, cost, left_off)
                })
                .collect();
            let Some(&(at, _, left_off)) = tried
                .iter()
                .min_by(|a, b| a.1.total_cmp(&b.1).then(a.2.total_cmp(&b.2)).then(a.0.cmp(&b.0)))
            else {
                break;
            };
            if !chosen.is_empty() && off - left_off < LEAST_GAIN * total {
                break;
            }
            best = Self::with(&points, &best, &candidates, &chosen, at)
                .map(|(_, near)| near)
                .collect();
            chosen.push(at);
            off = left_off;
        }
        let mean = points
            .iter()
            .zip(&best)
            .map(|(point, near)| point.weight * near.of(point).0)
            .sum::<f32>()
            / total;
        let fit = Fit { off: off / total, mean, slots: chosen.len() };
        if !fit.stands() {
            return Err(fit);
        }

        // Every colour of the picture as a mix of the slots, and the slots
        // put in order of how much of the picture each is.
        let found: Vec<[f32; 3]> = chosen.iter().map(|at| candidates[*at].rgb).collect();
        let labs: Vec<[f32; 3]> = chosen.iter().map(|at| candidates[*at].lab).collect();
        let mixes: FxHashMap<[u8; 3], (u8, u8, u8)> = colours
            .par_iter()
            .map(|(rgb, _)| {
                let levels = rgb.map(|c| f32::from(c) / 255.0);
                let own =
                    if is_flat(rgb) { slot_alone(&labs, oklab_of_levels(*rgb)) } else { None };
                (*rgb, own.map_or_else(|| nearest_mix(&found, levels), |slot| (slot, slot, 0)))
            })
            .collect();
        let mut shares = vec![0_u64; found.len()];
        for (rgb, weight) in &colours {
            shares[usize::from(mixes[rgb].0)] += weight;
        }
        let file: Vec<[u8; 3]> =
            found.iter().map(|rgb| rgb.map(|c| (c * 255.0).round() as u8)).collect();
        let mut order: Vec<usize> = (0..found.len()).collect();
        order.sort_by(|a, b| shares[*b].cmp(&shares[*a]).then(file[*a].cmp(&file[*b])));
        let mut place = vec![0_u8; found.len()];
        for (to, from) in order.iter().enumerate() {
            place[*from] = to as u8;
        }
        let pixels = picture
            .rgba
            .iter()
            .map(|pixel| {
                if pixel[3] == 0 {
                    return SlotPixel::default();
                }
                let (slot, other, mix) = mixes[&[pixel[0], pixel[1], pixel[2]]];
                SlotPixel {
                    slot: place[usize::from(slot)],
                    other: place[usize::from(other)],
                    mix,
                    alpha: pixel[3],
                }
            })
            .collect();
        Ok(Slots {
            width: picture.width,
            height: picture.height,
            colours: order.iter().map(|at| file[*at]).collect(),
            pixels,
            fit,
        })
    }

    /// Each point's nearest mix with candidate `at` added to `chosen`: its
    /// distance squared in sRGB, which chooses the mix, and in Oklab, which
    /// says whether it is stood for.
    fn with<'a>(
        points: &'a [Point],
        best: &'a [Near],
        candidates: &'a [Point],
        chosen: &'a [usize],
        at: usize,
    ) -> impl Iterator<Item = (&'a Point, Near)> + 'a {
        let new = candidates[at];
        points.iter().zip(best).map(move |(point, was)| {
            let to_new = distance(point.lab, new.lab);
            let alone = to_new.min(was.alone);
            let mut near = (distance2(point.rgb, new.rgb), None);
            for other in chosen {
                let (d2, at) = on_segment(candidates[*other].rgb, new.rgb, point.rgb);
                if d2 < near.0 {
                    near = (d2, Some(at));
                }
            }
            if near.0 < was.d2 {
                // The mix as the dab lays it, in whole levels.
                let mix = near.1.map_or(to_new, |at| {
                    distance(point.lab, oklab_of_levels(at.map(|c| (c * 255.0).round() as u8)))
                });
                (point, Near { d2: near.0, mix, alone })
            } else {
                (point, Near { alone, ..*was })
            }
        })
    }

    /// How tall it is for each unit wide.
    pub fn aspect(&self) -> f32 {
        if self.width == 0 { 1.0 } else { self.height as f32 / self.width as f32 }
    }

    /// How much of each slot there is at (u, v), each 0..1 across and down
    /// from the top left, blended from the four pixels round it: the
    /// picture's alpha shared between the slots it is.
    #[debug_ensures(ret.iter().all(|w| *w >= 0.0) && ret.iter().sum::<f32>() <= 1.0 + 1e-4)]
    pub fn sample(&self, u: f32, v: f32) -> [f32; MAX_SLOTS] {
        let mut weights = [0.0; MAX_SLOTS];
        if self.width == 0 || self.height == 0 {
            return weights;
        }
        let x = (u * self.width as f32 - 0.5).clamp(0.0, (self.width - 1) as f32);
        let y = (v * self.height as f32 - 0.5).clamp(0.0, (self.height - 1) as f32);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        for (px, py, share) in [
            (x0, y0, (1.0 - fx) * (1.0 - fy)),
            (x1, y0, fx * (1.0 - fy)),
            (x0, y1, (1.0 - fx) * fy),
            (x1, y1, fx * fy),
        ] {
            let pixel = self.pixels[py * self.width + px];
            let alpha = f32::from(pixel.alpha) / 255.0 * share;
            let other = f32::from(pixel.mix) / 255.0;
            weights[usize::from(pixel.slot)] += alpha * (1.0 - other);
            weights[usize::from(pixel.other)] += alpha * other;
        }
        weights
    }

    /// The picture as it is laid with each slot in `colours`.
    #[debug_requires(colours.len() >= self.colours.len())]
    pub fn as_picture(&self, colours: &[[u8; 3]]) -> Picture {
        let rgba = self
            .pixels
            .iter()
            .map(|pixel| {
                let (a, b) = (colours[usize::from(pixel.slot)], colours[usize::from(pixel.other)]);
                let t = f32::from(pixel.mix) / 255.0;
                let mixed: [u8; 3] = std::array::from_fn(|c| {
                    (f32::from(a[c]) + (f32::from(b[c]) - f32::from(a[c])) * t).round() as u8
                });
                [mixed[0], mixed[1], mixed[2], pixel.alpha]
            })
            .collect();
        Picture { width: self.width, height: self.height, rgba }
    }
}

/// The slot that stands for a flat colour alone, both in Oklab: the nearest
/// of `slots`, where it is within [`FLAT_OFF`].
#[debug_ensures(ret.is_none_or(|slot| usize::from(slot) < slots.len()))]
fn slot_alone(slots: &[[f32; 3]], lab: [f32; 3]) -> Option<u8> {
    (0_u8..)
        .zip(slots)
        .map(|(at, slot)| (at, distance(lab, *slot)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, off)| *off <= FLAT_OFF)
        .map(|(at, _)| at)
}

/// The nearest mix of two of `slots`, or of one alone, to `rgb`, all sRGB
/// 0..=1: the slot it is most of, the other, and how much of the other
/// (0..=128).
#[debug_requires(!slots.is_empty() && slots.len() <= MAX_SLOTS)]
#[debug_ensures(usize::from(ret.0) < slots.len() && usize::from(ret.1) < slots.len() && ret.2 <= 128)]
fn nearest_mix(slots: &[[f32; 3]], rgb: [f32; 3]) -> (u8, u8, u8) {
    let mut best = (f32::INFINITY, 0_u8, 0_u8, 0.0_f32);
    for (i, a) in slots.iter().enumerate() {
        let alone = distance2(rgb, *a);
        if alone < best.0 {
            best = (alone, i as u8, i as u8, 0.0);
        }
        for (j, b) in slots.iter().enumerate().skip(i + 1) {
            let t = along(*a, *b, rgb);
            let d2 = distance2(rgb, lerp(*a, *b, t));
            if d2 < best.0 {
                best = (d2, i as u8, j as u8, t);
            }
        }
    }
    let (_, i, j, t) = best;
    let (slot, other, t) = if t > 0.5 { (j, i, 1.0 - t) } else { (i, j, t) };
    let mix = (t * 255.0).round() as u8;
    if mix == 0 { (slot, slot, 0) } else { (slot, other, mix) }
}

/// How far along a to b the point of the segment nearest `p` is, 0..=1.
fn along(a: [f32; 3], b: [f32; 3], p: [f32; 3]) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let length2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    if length2 <= 0.0 {
        return 0.0;
    }
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / length2).clamp(0.0, 1.0)
}

/// The point of the segment a to b nearest `p`, and its distance squared.
fn on_segment(a: [f32; 3], b: [f32; 3], p: [f32; 3]) -> (f32, [f32; 3]) {
    let at = lerp(a, b, along(a, b, p));
    (distance2(p, at), at)
}

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t)
}

fn distance2(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|c| (a[c] - b[c]) * (a[c] - b[c])).sum()
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    distance2(a, b).sqrt()
}

/// sRGB, 0..=1, in Oklab (Björn Ottosson's, 2020).
#[cfg(test)]
pub(crate) fn oklab(rgb: [f32; 3]) -> [f32; 3] {
    oklab_of_light(rgb.map(|c| {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    }))
}

/// [`oklab`] of a colour in whole levels, its light from a table: the fit
/// asks it of millions of mixes.
fn oklab_of_levels(rgb: [u8; 3]) -> [f32; 3] {
    static LIGHT: std::sync::LazyLock<[f32; 256]> = std::sync::LazyLock::new(|| {
        std::array::from_fn(|level| {
            let c = level as f32 / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        })
    });
    oklab_of_light(rgb.map(|level| LIGHT[usize::from(level)]))
}

/// Linear light in Oklab.
fn oklab_of_light([r, g, b]: [f32; 3]) -> [f32; 3] {
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}
