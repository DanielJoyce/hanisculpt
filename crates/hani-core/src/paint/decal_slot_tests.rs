// SPDX-License-Identifier: AGPL-3.0-only

//! Tests of a decal read as slots of flat colour, and dabbed in them:
//! `paint/decal_slots.rs`, and [`Volume::dab_slots`] in `paint/decal.rs`.

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::decal::{BuiltInPicture, Dab, Picture};
use super::decal_slots::{MAX_SLOTS, MOST_OFF, OFF, SlotInk, Slots, oklab};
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
        stamp: None,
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
    plain.dab(&picture, &front(12.0), None);
    let mut slotted = ball();
    let layer = slotted.layers().active_id();
    slotted.begin_stroke();
    slotted.dab_slots(&slots, &as_filed(&slots, layer), &front(12.0));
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
    volume.dab_slots(&slots, &inks, &front(8.0));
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

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// A picture of N flat colours, N from one to eight, with any soft edge
    /// between them, comes back as exactly N slots holding those colours;
    /// laid in them it is the picture to a level or two; and each pixel's
    /// coverage is the picture's alpha.
    #[test]
    fn flat_colours_come_back_as_their_slots(
        chosen in prop::sample::subsequence(PALETTE.to_vec(), 1..=MAX_SLOTS).prop_shuffle(),
        jitter in prop::collection::vec(-6i16..=6, 24),
        angle in 0.0f32..std::f32::consts::PI,
        soft in 0.0f32..3.0,
        rim in any::<bool>(),
    ) {
        let colours: Vec<[u8; 3]> = chosen
            .iter()
            .enumerate()
            .map(|(at, colour)| std::array::from_fn(|c| (i16::from(colour[c]) + jitter[at * 3 + c]).clamp(0, 255) as u8))
            .collect();
        let picture = bands(&colours, angle, soft, rim);
        let slots = Slots::read(&picture).map_err(|fit| TestCaseError::fail(format!("not slotted: {fit:?}")))?;
        let mut found = slots.colours.clone();
        let mut wanted = colours.clone();
        found.sort_unstable();
        wanted.sort_unstable();
        prop_assert_eq!(found, wanted);
        within(&slots.as_picture(&slots.colours), &picture, 2).map_err(TestCaseError::fail)?;
        for (pixel, original) in slots.pixels.iter().zip(&picture.rgba) {
            prop_assert_eq!(pixel.alpha, original[3]);
        }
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
