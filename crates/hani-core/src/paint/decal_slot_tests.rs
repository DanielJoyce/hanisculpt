// SPDX-License-Identifier: AGPL-3.0-only

//! Tests of a decal read as slots of flat colour, and dabbed in them:
//! `paint/decal_slots.rs`, and [`Volume::dab_slots`] in `paint/decal.rs`.

use glam::{IVec3, Vec2, Vec3};
use proptest::prelude::*;

use super::decal::{BuiltInPicture, Dab, DabPaint, Picture};
use super::decal_slots::{
    FLAT, FLAT_OFF, MAX_SLOTS, MOST_OFF, OFF, SlotInk, Slots, candidates_of, oklab, steady_weights,
};
use super::field::BARE;
use super::finish::FinishAmounts;
use super::layers::{Blend, LayerMeta};
use crate::volume::Volume;

/// Sixteen colours, each at least 0.15 from every other in Oklab, three
/// times [`OFF`]: what a picture of flat colours is made of here.
const PALETTE: [[u8; 3]; 16] = [
    [245, 245, 240],
    [15, 15, 18],
    [200, 30, 35],
    [30, 60, 170],
    [40, 150, 60],
    [240, 200, 40],
    [140, 60, 160],
    [240, 130, 30],
    [102, 170, 255],
    [255, 85, 255],
    [85, 68, 0],
    [0, 255, 0],
    [0, 221, 187],
    [85, 0, 85],
    [238, 170, 221],
    [68, 119, 153],
];

/// A small generator of numbers, so a test's pictures are the same every
/// run.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// A picture of `colours` in bands across it at `angle`, each edge between
/// two bands soft over `soft` pixels, in a disc whose rim fades over two
/// pixels when `rim`, or filling the square.
fn bands(colours: &[[u8; 3]], angle: f32, soft: f32, rim: bool) -> Picture {
    const SIZE: usize = 48;
    const ACROSS: f32 = 44.0;
    let n = colours.len() as f32;
    let (sin, cos) = angle.sin_cos();
    let mut rgba = Vec::with_capacity(SIZE * SIZE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (px, py) = (x as f32 + 0.5 - SIZE as f32 / 2.0, y as f32 + 0.5 - SIZE as f32 / 2.0);
            let s = ((px * cos + py * sin) / ACROSS + 0.5) * n;
            let band = (s.floor().max(0.0) as usize).min(colours.len() - 1);
            let boundary = s.round();
            let mut colour = colours[band];
            if boundary >= 1.0 && boundary <= n - 1.0 && soft > 0.0 {
                let d = (s - boundary) * ACROSS / n;
                if d.abs() < soft / 2.0 {
                    let t = 0.5 + d / soft;
                    let (a, b) = (colours[boundary as usize - 1], colours[boundary as usize]);
                    colour = std::array::from_fn(|c| {
                        (f32::from(a[c]) + (f32::from(b[c]) - f32::from(a[c])) * t).round() as u8
                    });
                }
            }
            let alpha = if rim {
                let r = (px * px + py * py).sqrt();
                ((22.0 - r) / 2.0).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let alpha = (alpha * 255.0).round() as u8;
            rgba.push([colour[0], colour[1], colour[2], alpha]);
        }
    }
    Picture { width: SIZE, height: SIZE, rgba }
}

/// Every pixel of a picture with something in it within `levels` of the
/// other's, colour and alpha.
fn within(a: &Picture, b: &Picture, levels: u8) -> Result<(), String> {
    for (at, (p, q)) in a.rgba.iter().zip(&b.rgba).enumerate() {
        if p[3] == 0 && q[3] == 0 {
            continue;
        }
        if p.iter().zip(q).any(|(x, y)| x.abs_diff(*y) > levels) {
            return Err(format!("pixel {at}: {p:?} and {q:?}"));
        }
    }
    Ok(())
}

/// A picture as a photograph is: every channel its own smooth wander, and
/// a grain over it.
fn photograph(seed: u64) -> Picture {
    photograph_of(seed, 64)
}

/// [`photograph`], `size` pixels square.
fn photograph_of(seed: u64, size: usize) -> Picture {
    let mut random = Seeded(seed);
    let waves: Vec<[f32; 4]> = (0..18)
        .map(|_| {
            [
                random.next() * 9.0 + 1.0,
                random.next() * 9.0 + 1.0,
                random.next() * std::f32::consts::TAU,
                random.next() * 0.3,
            ]
        })
        .collect();
    Picture::from_fn(size, size, |u, v| {
        let channel = |c: usize| {
            let wave: f32 = waves[c * 6..c * 6 + 6]
                .iter()
                .map(|[fu, fv, phase, amount]| amount * (fu * u + fv * v + phase).sin())
                .sum();
            let grain = ((u * 129.9 + v * 783.3 + c as f32 * 37.7).sin() * 43_758.547).fract();
            let value = 0.5 + wave + (grain.abs() - 0.5) * 0.06;
            (value.clamp(0.0, 1.0) * 255.0).round() as u8
        };
        [channel(0), channel(1), channel(2), 255]
    })
}

/// A ball, and the paint on its front.
fn ball() -> Volume {
    let mut volume = Volume::new(0.5);
    volume.seed_sphere(Vec3::ZERO, 10.0);
    volume
}

fn front(size: f32) -> Dab {
    Dab {
        at: Vec3::new(0.0, 0.0, 10.0),
        along: -Vec3::Z,
        right: Vec3::X,
        up: Vec3::Y,
        size,
        turn: 0.0,
        soft: 0.0,
        paint: DabPaint::OWN,
    }
}

/// Each slot in the colour the file gave it, on `layer`.
fn as_filed(slots: &Slots, layer: u32) -> Vec<SlotInk> {
    slots.colours.iter().map(|colour| SlotInk { colour: *colour, layer }).collect()
}

/// The palette is as far apart as it says.
#[test]
fn the_palette_is_far_apart() {
    for (i, a) in PALETTE.iter().enumerate() {
        for b in &PALETTE[i + 1..] {
            let (la, lb) =
                (oklab(a.map(|c| f32::from(c) / 255.0)), oklab(b.map(|c| f32::from(c) / 255.0)));
            let d = (0..3).map(|c| (la[c] - lb[c]).powi(2)).sum::<f32>().sqrt();
            assert!(d >= 3.0 * OFF, "{a:?} and {b:?} are {d:.3} apart");
        }
    }
}

/// The six pictures that come with the application are slotted, in the
/// colours they are drawn in.
#[test]
fn the_built_in_pictures_are_slotted_as_drawn() {
    let expect: [(BuiltInPicture, &[[u8; 3]]); 6] = [
        (BuiltInPicture::Star, &[[245, 245, 240], [15, 15, 18]]),
        (BuiltInPicture::Eye, &[[240, 235, 225], [60, 120, 50], [20, 12, 10], [8, 8, 10]]),
        (BuiltInPicture::Roundel, &[[25, 45, 110], [240, 240, 235], [190, 25, 30]]),
        (BuiltInPicture::Hazard, &[[0, 0, 0], [255, 255, 255]]),
        (BuiltInPicture::Camo, &[[0, 0, 0], [255, 255, 255]]),
        (BuiltInPicture::Dots, &[[0, 0, 0], [255, 255, 255]]),
    ];
    for (which, colours) in expect {
        let picture = which.picture();
        let slots = Slots::read(&picture).unwrap_or_else(|fit| panic!("{which:?}: {fit:?}"));
        let mut found = slots.colours.clone();
        let mut wanted = colours.to_vec();
        found.sort_unstable();
        wanted.sort_unstable();
        assert_eq!(found, wanted, "{which:?}");
        within(&slots.as_picture(&slots.colours), &picture, 1)
            .unwrap_or_else(|why| panic!("{which:?}: {why}"));
    }
}

/// A photograph is not slotted, and says by how much it is not.
#[test]
fn a_photograph_is_not_slotted() {
    for seed in [1, 2, 3] {
        let fit = Slots::read(&photograph(seed)).expect_err("a photograph was slotted");
        assert!(fit.off > MOST_OFF, "{fit:?}");
    }
}

/// A picture with nothing in it has no slots.
#[test]
fn an_empty_picture_has_no_slots() {
    assert!(Slots::read(&Picture::from_fn(4, 4, |_, _| [0, 0, 0, 0])).is_err());
}

/// The flat colours of a picture with a grain over it, as a JPEG has, are
/// still its slots, near enough.
#[test]
fn a_grainy_picture_of_flat_colours_is_slotted() {
    let colours = [PALETTE[2], PALETTE[0], PALETTE[3]];
    let mut picture = bands(&colours, 0.3, 2.0, true);
    let mut random = Seeded(7);
    for pixel in &mut picture.rgba {
        for channel in &mut pixel[..3] {
            *channel =
                (f32::from(*channel) + (random.next() - 0.5) * 8.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    let slots = Slots::read(&picture).expect("slotted");
    assert_eq!(slots.colours.len(), 3, "{:?}", slots.colours);
    for (found, wanted) in
        slots.colours.iter().zip([PALETTE[0], PALETTE[2], PALETTE[3]].iter().cycle())
    {
        let _ = (found, wanted);
    }
    for wanted in colours {
        assert!(
            slots
                .colours
                .iter()
                .any(|found| found.iter().zip(wanted).all(|(a, b)| a.abs_diff(b) <= 4)),
            "{wanted:?} is not among {:?}",
            slots.colours
        );
    }
}

/// A slot recoloured changes the pixels that are that slot, or run into
/// it at a soft edge, and no others.
#[test]
fn a_slot_recoloured_changes_its_pixels_and_no_others() {
    let picture = bands(&[PALETTE[2], PALETTE[0], PALETTE[3], PALETTE[4]], 0.7, 3.0, true);
    let slots = Slots::read(&picture).expect("slotted");
    let mut colours = slots.colours.clone();
    colours[1] = [255, 0, 255];
    let (was, now) = (slots.as_picture(&slots.colours), slots.as_picture(&colours));
    let mut changed = 0;
    for ((pixel, before), after) in slots.pixels.iter().zip(&was.rgba).zip(&now.rgba) {
        let its = pixel.slot == 1 || (pixel.other == 1 && pixel.mix > 0);
        if !its {
            assert_eq!(before, after, "{pixel:?} is not slot 1 and changed");
        } else if pixel.alpha > 0 && pixel.slot == 1 {
            assert_ne!(before, after, "{pixel:?} is slot 1 and did not change");
            changed += 1;
        }
    }
    assert!(changed > 0);
}

/// Laid in the colours the file gave its slots, a slotted picture is
/// dabbed as the picture is, to a level or two.
#[test]
fn laid_as_filed_a_slotted_dab_is_the_dab_of_the_picture() {
    let picture = bands(&[PALETTE[2], PALETTE[0], PALETTE[3]], 0.4, 2.0, true);
    let slots = Slots::read(&picture).expect("slotted");
    let mut plain = ball();
    plain.begin_stroke();
    plain.dab(&picture, &[front(12.0)], None);
    let mut slotted = ball();
    let layer = slotted.layers().active_id();
    slotted.begin_stroke();
    slotted.dab_slots(&slots, &as_filed(&slots, layer), &[front(12.0)]);
    let mut compared = 0;
    for z in 10..=22 {
        for y in -14..=14 {
            for x in -14..=14 {
                let voxel = IVec3::new(x, y, z);
                let (a, b) = (plain.paint().at(voxel), slotted.paint().at(voxel));
                assert!(
                    a.iter().zip(b).all(|(p, q)| p.abs_diff(q) <= 2),
                    "{voxel}: {a:?} and {b:?}"
                );
                compared += usize::from(a[3] > 0);
            }
        }
    }
    assert!(compared > 100, "the dab laid next to nothing: {compared}");
}

/// A slot given a metal layer lays its pixels there and the rest on the
/// decal's own: the finish is metal where that slot is and not elsewhere,
/// and one undo takes both back.
#[test]
fn a_metallic_slot_lays_metal_there_and_not_elsewhere() {
    // Red on the left half, white on the right.
    let picture =
        Picture::from_fn(
            16,
            16,
            |u, _| if u < 0.5 { [200, 30, 35, 255] } else { [245, 245, 240, 255] },
        );
    let slots = Slots::read(&picture).expect("slotted");
    let red = slots.colours.iter().position(|c| *c == [200, 30, 35]).expect("a red slot");
    let mut volume = ball();
    let own = volume.add_layer("Decal: test", Blend::Normal).expect("a layer");
    let metal = volume.add_layer("Decal: test, metallic", Blend::Normal).expect("a layer");
    let at = volume.layers().index_of(metal).expect("there");
    let meta = volume.layers().metas()[at].clone();
    volume.set_layer_meta(at, LayerMeta { metal: true, ..meta });
    volume.set_active_layer(volume.layers().index_of(own).expect("there"));
    let mut inks = as_filed(&slots, own);
    inks[red] = SlotInk { colour: [212, 175, 55], layer: metal };
    volume.begin_stroke();
    volume.dab_slots(&slots, &inks, &[front(8.0)]);
    let edit = volume.end_stroke().expect("a stroke");
    volume.drain_dirty(|_| {});
    let (left, right) = (IVec3::new(-4, 0, 19), IVec3::new(4, 0, 19));
    assert!(
        volume.finish_at(left).metal > 0.9,
        "the left is not metal: {:?}",
        volume.finish_at(left)
    );
    assert_eq!(volume.finish_at(right), FinishAmounts::NONE, "the right is metal");
    assert_eq!(volume.display_paint().at(left)[..3], [212, 175, 55]);
    assert_eq!(volume.display_paint().at(right)[..3], [245, 245, 240]);
    volume.apply_edit(edit);
    volume.drain_dirty(|_| {});
    assert_eq!(volume.display_paint().at(left), BARE);
    assert_eq!(volume.display_paint().at(right), BARE);
}

/// At half opacity, half of the picture is on the model, on whichever layer
/// each slot is and across the soft edge between two, and it is drawn so
/// before it is laid (issue 448).
#[test]
fn slots_at_half_opacity_are_half_the_picture_on_every_layer() {
    let picture = bands(&[PALETTE[2], PALETTE[0], PALETTE[3]], 0.4, 2.0, false);
    let slots = Slots::read(&picture).expect("slotted");
    let mut volume = ball();
    let own = volume.add_layer("Decal: test", Blend::Normal).expect("a layer");
    let over = volume.add_layer("Decal: test, over", Blend::Normal).expect("a layer");
    let mut inks = as_filed(&slots, own);
    inks[0].layer = over;
    volume.begin_stroke();
    let dab = Dab { paint: DabPaint::Own { opacity: 0.5 }, ..front(8.0) };
    volume.dab_slots(&slots, &inks, &[dab]);
    let _ = volume.end_stroke();
    volume.drain_dirty(|_| {});
    for x in -6..=6 {
        let laid = volume.display_paint().at(IVec3::new(x, 0, 19))[3];
        assert!(laid.abs_diff(128) <= 2, "{x}: {laid}");
    }
    let (_, shown) = dab.shows_slots(&slots, &inks, Vec2::splat(0.5));
    assert!((shown - 0.5).abs() < 0.01, "drawn at {shown}");
}

/// The palette's colours `chosen`, each channel moved by its own three of
/// `jitter`: what `flat_colours_come_back_as_their_slots` draws its
/// pictures in.
fn jittered(chosen: &[[u8; 3]], jitter: &[i16]) -> Vec<[u8; 3]> {
    chosen
        .iter()
        .enumerate()
        .map(|(at, colour)| {
            std::array::from_fn(|c| (i16::from(colour[c]) + jitter[at * 3 + c]).clamp(0, 255) as u8)
        })
        .collect()
}

/// What `flat_colours_come_back_as_their_slots` draws: up to eight of the
/// palette in any order, each channel moved by up to six levels, in bands
/// at any angle with an edge up to three pixels soft, in a disc or filling
/// the square.
fn bands_of_any_kind() -> impl Strategy<Value = (Vec<[u8; 3]>, Vec<i16>, f32, f32, bool)> {
    (
        prop::sample::subsequence(PALETTE.to_vec(), 1..=MAX_SLOTS).prop_shuffle(),
        prop::collection::vec(-6i16..=6, 24),
        0.0f32..std::f32::consts::PI,
        0.0f32..3.0,
        any::<bool>(),
    )
}

/// What `flat_colours_come_back_as_their_slots` asks of one picture of
/// bands: exactly its colours as its slots, itself to two levels when laid
/// in them, and its alpha as each pixel's coverage.
fn flat_colours_come_back(
    colours: &[[u8; 3]],
    angle: f32,
    soft: f32,
    rim: bool,
) -> Result<(), String> {
    let picture = bands(colours, angle, soft, rim);
    let slots = Slots::read(&picture).map_err(|fit| format!("not slotted: {fit:?}"))?;
    let mut found = slots.colours.clone();
    let mut wanted = colours.to_vec();
    found.sort_unstable();
    wanted.sort_unstable();
    if found != wanted {
        return Err(format!("the slots are {found:?} and the colours {wanted:?}"));
    }
    within(&slots.as_picture(&slots.colours), &picture, 2)?;
    for (at, (pixel, original)) in slots.pixels.iter().zip(&picture.rgba).enumerate() {
        if pixel.alpha != original[3] {
            return Err(format!("pixel {at}: coverage {} and alpha {}", pixel.alpha, original[3]));
        }
    }
    Ok(())
}

/// How many pixels of `picture` are exactly `colour`, with something there.
fn pixels_of(picture: &Picture, colour: [u8; 3]) -> usize {
    picture.rgba.iter().filter(|pixel| pixel[3] > 0 && pixel[..3] == colour).count()
}

/// Issue 301, the first of the two cases CI found on `main` (run
/// 47615386890, 2026-12-06): seven bands with edges 2.98 pixels soft. The
/// red, `[200, 30, 32]`, is 154 pixels of the picture and came back as
/// `[200, 32, 34]`, a colour of the soft edge between it and the white
/// that one pixel has.
#[test]
fn a_red_between_soft_edges_comes_back_as_it_is() {
    let chosen = [
        [0, 255, 0],
        [85, 68, 0],
        [255, 85, 255],
        [200, 30, 35],
        [245, 245, 240],
        [85, 0, 85],
        [140, 60, 160],
    ];
    let jitter = [0, 0, 0, -3, 0, 0, 0, 0, 0, 0, 0, -3, 0, 0, 0, -1, 0, 2, 0, 0, 0, 0, 0, 0];
    let colours = jittered(&chosen, &jitter);
    assert_eq!(colours[3], [200, 30, 32]);
    let picture = bands(&colours, 1.605_719_2, 2.980_303_3, false);
    assert_eq!(pixels_of(&picture, [200, 30, 32]), 154, "the picture is not the one CI drew");
    assert_eq!(pixels_of(&picture, [200, 32, 34]), 1, "the picture is not the one CI drew");
    flat_colours_come_back(&colours, 1.605_719_2, 2.980_303_3, false).unwrap();
}

/// Issue 301, the second (run 47607313756, 2026-12-06): seven bands with
/// edges 1.15 pixels soft and no jitter. The green, `[0, 255, 0]`, is 258
/// pixels of the picture and came back as `[9, 255, 9]`, a colour of the
/// soft edge between it and the white that one pixel has.
#[test]
fn a_green_between_soft_edges_comes_back_as_it_is() {
    let colours = [
        [85, 0, 85],
        [40, 150, 60],
        [85, 68, 0],
        [0, 221, 187],
        [240, 130, 30],
        [0, 255, 0],
        [245, 245, 240],
    ];
    let picture = bands(&colours, 1.261_502_5, 1.150_829_9, false);
    assert_eq!(pixels_of(&picture, [0, 255, 0]), 258, "the picture is not the one CI drew");
    assert_eq!(pixels_of(&picture, [9, 255, 9]), 1, "the picture is not the one CI drew");
    flat_colours_come_back(&colours, 1.261_502_5, 1.150_829_9, false).unwrap();
}

/// What the slots are chosen from, on the colours of the second case of
/// issue 301: the green's box, the boxes of two colours of its soft edge
/// towards the white, and a colour halfway along that edge. The two beside
/// the green (0.0014 and 0.0041 from it in Oklab, by arithmetic) are the
/// green, once; the one halfway is beside no flat colour and stays.
#[test]
fn a_colour_beside_a_flat_colour_is_not_chosen_from() {
    let (green, white) = ([0, 255, 0], [245, 245, 240]);
    let modes = [green, [9, 255, 9], white, [18, 254, 17], [123, 250, 120]];
    let mut flats = vec![green, white];
    flats.sort_unstable();
    assert_eq!(candidates_of(&modes, &flats), [green, white, [123, 250, 120]]);
    // With no flat colour every one stays. (A photograph can still have
    // flat colours, where a channel clips.)
    assert_eq!(candidates_of(&modes, &[]), modes);
}

/// How far apart two colours are in Oklab.
fn apart(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (la, lb) = (oklab(a.map(|c| f32::from(c) / 255.0)), oklab(b.map(|c| f32::from(c) / 255.0)));
    (0..3).map(|c| (la[c] - lb[c]).powi(2)).sum::<f32>().sqrt()
}

/// Three browns a few levels apart, as in
/// [`close_flat_colours_in_one_box_are_slotted`]: the most common colour
/// of their box, `[80, 71, 13]`, is within [`FLAT_OFF`] of all three, and
/// all three are candidates in its place, nearest first.
#[test]
fn a_colour_beside_several_flat_colours_is_each_of_them() {
    let browns = [[85, 68, 0], [86, 71, 0], [83, 65, 6]];
    let mode = [80, 71, 13];
    for brown in browns {
        assert!(
            apart(mode, brown) <= FLAT_OFF,
            "{brown:?} is {} from the mode",
            apart(mode, brown)
        );
    }
    assert!(apart(browns[1], browns[2]) > FLAT_OFF);
    let mut flats = browns.to_vec();
    flats.sort_unstable();
    assert_eq!(candidates_of(&[mode], &flats), [browns[1], browns[0], browns[2]]);
}

/// Ticket A of the review of pull request 303: three browns a few levels
/// apart, in bands with a teal between. The most common colour of the
/// browns' box is `[80, 71, 13]`, of their soft edges, within [`FLAT_OFF`]
/// of all three; `main` took it as the one slot of the three. Made the
/// nearest brown alone, `[86, 71, 0]`, it was 0.0205 from `[83, 65, 6]`,
/// which then had no candidate within [`FLAT_OFF`], and the picture was
/// refused with 0.229 of it off. With every brown a candidate, one of them,
/// `[85, 68, 0]`, stands for all three.
#[test]
fn close_flat_colours_in_one_box_are_slotted() {
    let colours = [[85, 68, 0], [86, 71, 0], [0, 221, 187], [83, 65, 6]];
    let picture = bands(&colours, 0.5, 1.0, false);
    let slots = Slots::read(&picture).unwrap_or_else(|fit| panic!("not slotted: {fit:?}"));
    for colour in colours {
        let nearest =
            slots.colours.iter().map(|slot| apart(*slot, colour)).fold(f32::INFINITY, f32::min);
        assert!(nearest <= FLAT_OFF, "{colour:?} is {nearest} from the slots {:?}", slots.colours);
    }
    // One brown stands for all three, and it is one of them exactly.
    assert!(slots.colours.iter().all(|slot| colours.contains(slot)), "{:?}", slots.colours);
    // And each is laid as that slot alone: `[83, 65, 6]` was `[84, 70, 2]`,
    // with a little of the teal in it (issue 305).
    let mut seen = 0;
    for (pixel, laid) in picture.rgba.iter().zip(&slots.pixels) {
        if pixel[3] > 0 && colours.contains(&[pixel[0], pixel[1], pixel[2]]) {
            assert_eq!((laid.other, laid.mix), (laid.slot, 0), "{pixel:?} is a mix");
            assert!(
                apart(slots.colours[usize::from(laid.slot)], [pixel[0], pixel[1], pixel[2]])
                    <= FLAT_OFF
            );
            seen += 1;
        }
    }
    assert!(seen > 1000, "{seen} pixels of the flat colours");
}

/// How often `flat_colours_come_back_as_their_slots` fails, counted over
/// `HANI_CASES` pictures (4800, a hundred runs of the test, if not set)
/// drawn from seeds of the moment; and then where it stops holding: the
/// same count over a twelfth as many pictures of seven bands and of eight,
/// by how soft their edges are, to past the three pixels the test draws,
/// with the least any band's colour has in steady pixels as a multiple of
/// what makes it a flat colour ([`FLAT`]). Run by hand:
/// `cargo test -p hani-core -- --ignored how_often_flat_colours_come_back --nocapture`.
#[test]
#[ignore = "a measurement, run by hand"]
fn how_often_flat_colours_come_back() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let cases: usize =
        std::env::var("HANI_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(4800);
    let mut runner = TestRunner::default();
    let strategy = bands_of_any_kind();
    let mut failed = 0;
    for _ in 0..cases {
        let (chosen, jitter, angle, soft, rim) =
            strategy.new_tree(&mut runner).expect("a picture").current();
        let colours = jittered(&chosen, &jitter);
        if let Err(why) = flat_colours_come_back(&colours, angle, soft, rim) {
            failed += 1;
            if failed <= 8 {
                eprintln!(
                    "{} colours, angle {angle}, soft {soft}, rim {rim}: {why}",
                    colours.len()
                );
            }
        }
    }
    eprintln!("{failed} of {cases} pictures did not come back as their colours");

    let softness =
        [(0.0, 2.0), (2.0, 2.5), (2.5, 2.9), (2.9, 3.0), (3.0, 3.1), (3.1, 3.3), (3.3, 3.5)];
    for (least_soft, most_soft) in softness {
        for bands_wanted in [7, 8] {
            let (mut drawn, mut failed, mut short) = (0, 0, 0);
            let mut least_steady = f32::INFINITY;
            while drawn < cases / 12 {
                let (chosen, jitter, angle, soft, rim) =
                    strategy.new_tree(&mut runner).expect("a picture").current();
                if chosen.len() != bands_wanted {
                    continue;
                }
                drawn += 1;
                let soft = least_soft + (most_soft - least_soft) * soft / 3.0;
                let colours = jittered(&chosen, &jitter);
                let picture = bands(&colours, angle, soft, rim);
                let whole: u64 = picture.rgba.iter().map(|pixel| u64::from(pixel[3])).sum();
                let asked = (FLAT * whole as f32).ceil();
                let steady = steady_weights(&picture);
                let least = colours
                    .iter()
                    .map(|colour| steady.get(colour).copied().unwrap_or(0) as f32 / asked)
                    .fold(f32::INFINITY, f32::min);
                least_steady = least_steady.min(least);
                short += usize::from(least < 1.0);
                failed += usize::from(flat_colours_come_back(&colours, angle, soft, rim).is_err());
            }
            eprintln!(
                "{bands_wanted} bands, edges {least_soft} to {most_soft} pixels soft: {failed} of \
                 {drawn} did not come back; {short} had a colour that is not flat; the least \
                 steady a colour was is {least_steady:.2} of what flat asks"
            );
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// A picture of N flat colours, N from one to eight, with any soft edge
    /// between them, comes back as exactly N slots holding those colours;
    /// laid in them it is the picture to a level or two; and each pixel's
    /// coverage is the picture's alpha.
    #[test]
    fn flat_colours_come_back_as_their_slots(
        (chosen, jitter, angle, soft, rim) in bands_of_any_kind(),
    ) {
        let colours = jittered(&chosen, &jitter);
        flat_colours_come_back(&colours, angle, soft, rim).map_err(TestCaseError::fail)?;
    }

    /// The slots are the same whatever order the pixels are visited in:
    /// the picture flipped, or turned a quarter, or both, which visits its
    /// pixels in another order and leaves each beside the same others, is
    /// the same slots, each pixel the same slot it was.
    #[test]
    fn the_slots_are_the_same_in_any_order(
        chosen in prop::sample::subsequence(PALETTE.to_vec(), 1..=MAX_SLOTS),
        angle in 0.0f32..std::f32::consts::PI,
        soft in 0.0f32..3.0,
        (across, down, swap) in (any::<bool>(), any::<bool>(), any::<bool>()),
    ) {
        let picture = bands(&chosen, angle, soft, true);
        let size = picture.width;
        let order: Vec<usize> = (0..size * size)
            .map(|at| {
                let (mut x, mut y) = (at % size, at / size);
                if swap {
                    (x, y) = (y, x);
                }
                if across {
                    x = size - 1 - x;
                }
                if down {
                    y = size - 1 - y;
                }
                y * size + x
            })
            .collect();
        let shuffled = Picture { rgba: order.iter().map(|at| picture.rgba[*at]).collect(), ..picture.clone() };
        let (one, other) = (Slots::read(&picture), Slots::read(&shuffled));
        let (one, other) = (one.expect("slotted"), other.expect("slotted"));
        prop_assert_eq!(&one.colours, &other.colours);
        for (to, from) in order.iter().enumerate() {
            prop_assert_eq!(other.pixels[to], one.pixels[*from]);
        }
    }
}

/// How each kind of test picture fits, printed: what [`OFF`] and
/// [`MOST_OFF`] were set from. Run by hand:
/// `cargo test --release -p hani-core -- --ignored how_pictures_fit --nocapture`.
#[test]
#[ignore = "a measurement, run by hand"]
fn how_pictures_fit() {
    let report = |name: &str, picture: &Picture| {
        let started = std::time::Instant::now();
        let read = Slots::read(picture);
        let took = started.elapsed().as_secs_f32() * 1000.0;
        match read {
            Ok(slots) => {
                eprintln!("{name}: slotted, {:?}, {took:.1} ms, {:?}", slots.fit, slots.colours)
            }
            Err(fit) => eprintln!("{name}: NOT slotted, {fit:?}, {took:.1} ms"),
        }
    };
    for which in BuiltInPicture::ALL {
        report(which.label(), &which.picture());
    }
    for n in 1..=8 {
        report(&format!("{n} bands, soft 3"), &bands(&PALETTE[..n], 0.5, 3.0, true));
    }
    for seed in 1..=4 {
        report(&format!("photograph {seed}"), &photograph(seed));
    }
    // What reading a large picture costs.
    report("photograph, 1024 square", &photograph_of(1, 1024));
    let roundel = |u: f32, v: f32| {
        let r = (u - 0.5).hypot(v - 0.5) * 2.0;
        match r {
            r if r > 1.0 => [0, 0, 0, 0],
            r if r > 0.66 => [25, 45, 110, 255],
            r if r > 0.36 => [240, 240, 235, 255],
            _ => [190, 25, 30, 255],
        }
    };
    report("a roundel, 1024 square", &Picture::from_fn(1024, 1024, roundel));
    // Pictures of any kind, as raw RGBA named `name_WIDTHxHEIGHT.rgba`, in
    // the directory `HANI_FIT_DIR` names: `magick in.png -depth 8 rgba:out.rgba`.
    let Ok(directory) = std::env::var("HANI_FIT_DIR") else { return };
    let mut paths: Vec<_> = std::fs::read_dir(directory)
        .expect("the directory")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "rgba"))
        .collect();
    paths.sort();
    for path in paths {
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        let Some((_, size)) = stem.rsplit_once('_') else { continue };
        let Some((width, height)) = size.split_once('x') else { continue };
        let (width, height) = (width.parse().unwrap(), height.parse().unwrap());
        let bytes = std::fs::read(&path).unwrap();
        let rgba = bytes.as_chunks::<4>().0.to_vec();
        report(&stem, &Picture { width, height, rgba });
    }
}

/// A purple that is half a red and half a blue, as a band of its own
/// between them, is a slot of its own, and not half of each.
#[test]
fn a_colour_between_two_others_is_a_slot_of_its_own() {
    let (red, blue) = ([200_u8, 30, 40], [40_u8, 30, 200]);
    let purple = [120, 30, 120];
    let slots = Slots::read(&bands(&[red, purple, blue], 0.0, 2.0, true)).expect("slotted");
    let mut found = slots.colours.clone();
    found.sort_unstable();
    let mut wanted = vec![red, purple, blue];
    wanted.sort_unstable();
    assert_eq!(found, wanted);
}
