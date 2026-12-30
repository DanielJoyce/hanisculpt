// SPDX-License-Identifier: AGPL-3.0-only

//! What a stamp of Smooth does to paint: on a small ball, a voxel at half a
//! millimetre, with the brush at the front of it.

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::*;
use crate::brush::{BrushDirection, BrushKind};
use crate::mask::PROTECTED;
use crate::paint::field::BARE;
use crate::paint::layers::Blend;
use crate::paint::stroke::PaintStroke;
use crate::pattern::{Pattern, PatternKind};
use crate::testing::{assert_same_bits, float_in};

const VOXEL: f32 = 0.5;
const RADIUS: f32 = 8.0;
const FRONT: Vec3 = Vec3::new(0.0, 0.0, RADIUS);

const RED: Rgba = [200, 30, 20, 255];
const BLUE: Rgba = [20, 40, 210, 255];

/// A ball whose paint is what `paint` says for each voxel of its band, with
/// an undo stroke open for what follows.
fn ball(radius: f32, paint: impl Fn(IVec3) -> Rgba + Sync) -> Volume {
    let mut volume = Volume::new(VOXEL);
    volume.seed_sphere(Vec3::ZERO, radius);
    painted(&mut volume, paint);
    volume
}

fn painted(volume: &mut Volume, paint: impl Fn(IVec3) -> Rgba + Sync) {
    let reach = IVec3::splat(24);
    volume.begin_stroke();
    volume.edit_paint(-reach, reach, |voxel, _, _, _| paint(voxel));
    volume.end_stroke();
    volume.begin_stroke();
}

fn brush(radius: f32, strength: f32) -> Brush {
    Brush { kind: BrushKind::Paint, radius, strength, ..Brush::default() }
}

fn at(centre: Vec3) -> Stamp {
    Stamp::new(centre, centre.normalize(), BrushDirection::Add)
}

fn smooth(volume: &mut Volume, brush: &Brush, stamp: &Stamp) {
    PaintStroke::new().smooth_symmetric(volume, brush, stamp, Symmetry::OFF, Vec3::ZERO);
}

/// Every voxel of the box the balls here are in.
fn voxels() -> impl Iterator<Item = IVec3> {
    let side = -22..=22;
    side.clone().flat_map(move |z| {
        let side = side.clone();
        side.clone().flat_map(move |y| side.clone().map(move |x| IVec3::new(x, y, z)))
    })
}

fn paint_of(volume: &Volume) -> Vec<Rgba> {
    voxels().map(|voxel| volume.paint().at(voxel)).collect()
}

/// Red and blue either side of the middle: what was two paints is blended
/// where they meet and is still what it was out of the brush, and not a bit
/// of the shape is different.
#[test]
fn two_paints_blend_where_they_meet() {
    let two = |voxel: IVec3| if voxel.x < 0 { RED } else { BLUE };
    let mut volume = ball(RADIUS, two);
    let before = ball(RADIUS, two);
    smooth(&mut volume, &brush(4.0, 1.0), &at(FRONT));
    assert_same_bits(&volume, &before, "smoothing paint");
    let on_it = IVec3::new(1, 0, 16);
    let [r, g, b, a] = volume.paint().at(on_it);
    assert!(r > 100 && b > 100 && b < 200 && a == 255, "not a blend: {:?}", [r, g, b, a]);
    let mut changed = 0;
    for voxel in voxels() {
        let (was, is) = (before.paint().at(voxel), volume.paint().at(voxel));
        if voxel.as_vec3().truncate().length() * VOXEL > 4.1 || voxel.z < 0 {
            assert_eq!(is, was, "{voxel} is out of the brush");
        }
        changed += usize::from(was != is);
    }
    assert!(changed > 200, "{changed} voxels changed");
    // And as one step of undo.
    let edit = volume.end_stroke().expect("the stroke changed something");
    volume.apply_edit(edit);
    assert!(paint_of(&volume) == paint_of(&before));
}

/// The bareness under the brush counts, as coverage of nought: the edge of
/// a paint goes soft, and in its own colour.
#[test]
fn an_edge_of_paint_goes_soft_in_its_own_colour() {
    let mut volume = ball(RADIUS, |voxel| if voxel.x < 0 { RED } else { BARE });
    smooth(&mut volume, &brush(4.0, 0.6), &at(FRONT));
    let (inside, outside) =
        (volume.paint().at(IVec3::new(-1, 0, 16)), volume.paint().at(IVec3::new(1, 0, 16)));
    for (rgba, range) in [(inside, 150..250), (outside, 40..160)] {
        assert!(range.contains(&rgba[3]), "{inside:?} and {outside:?}");
        assert_eq!(rgba[..3], RED[..3], "another colour came in");
    }
}

/// A layer of one paint, or of none, is left to the bit, on a layer of
/// colour and on one of varnish.
#[test]
fn one_paint_all_over_is_left_as_it_is() {
    let plain = [RED, BLUE, [1, 254, 128, 3], [255, 255, 255, 1], [90, 7, 200, 100], BARE];
    let coats = [Finish::Gloss.coat(255), Finish::Chrome.coat(9)];
    for (rgba, varnish) in
        plain.map(|rgba| (rgba, false)).into_iter().chain(coats.map(|rgba| (rgba, true)))
    {
        let mut volume = Volume::new(VOXEL);
        volume.seed_sphere(Vec3::ZERO, RADIUS);
        if varnish {
            volume.add_layer("Varnish", Blend::Varnish).expect("room");
        }
        painted(&mut volume, |_| rgba);
        let before = paint_of(&volume);
        for strength in [0.1, 0.37, 1.0] {
            smooth(&mut volume, &brush(5.0, strength), &at(FRONT));
        }
        assert!(paint_of(&volume) == before, "{rgba:?} changed");
    }
}

/// No strength, or no pressure, is no change.
#[test]
fn nothing_pressed_is_nothing_done() {
    let mut volume = ball(RADIUS, |voxel| if voxel.x < 0 { RED } else { BLUE });
    let before = paint_of(&volume);
    smooth(&mut volume, &brush(4.0, 0.0), &at(FRONT));
    smooth(&mut volume, &brush(4.0, 1.0), &Stamp { pressure: 0.0, ..at(FRONT) });
    assert!(paint_of(&volume) == before);
}

/// Pressure counts once: half the pressure is half the strength.
#[test]
fn half_the_pressure_is_half_the_strength() {
    let two = |voxel: IVec3| if voxel.x < 0 { RED } else { BLUE };
    let (mut pressed, mut set) = (ball(RADIUS, two), ball(RADIUS, two));
    smooth(&mut pressed, &brush(4.0, 0.8), &Stamp { pressure: 0.5, ..at(FRONT) });
    smooth(&mut set, &brush(4.0, 0.4), &at(FRONT));
    assert!(paint_of(&pressed) == paint_of(&set));
}

/// Masked paint is neither written nor read: beside it, a paint of one
/// colour stays that colour. By either polarity of the mask.
#[test]
fn masked_paint_is_neither_written_nor_read() {
    for inverted in [false, true] {
        let mut volume = ball(RADIUS, |voxel| if voxel.x < 0 { RED } else { BLUE });
        let mask = volume.mask_mut_unrecorded();
        for voxel in voxels().filter(|voxel| (voxel.x < 0) != inverted) {
            mask.write(voxel, PROTECTED);
        }
        mask.set_inverted(inverted);
        let before = paint_of(&volume);
        smooth(&mut volume, &brush(4.0, 1.0), &at(FRONT));
        assert!(paint_of(&volume) == before, "inverted: {inverted}");
        assert!(before.contains(&RED) && before.contains(&BLUE));
    }
}

/// Under a mask that is partial all over, a stamp goes the share of the way
/// the mask leaves free: the mean is what it was.
#[test]
fn a_partial_mask_lets_its_share_through() {
    let two = |voxel: IVec3| if voxel.x < 0 { RED } else { BLUE };
    let (mut masked, mut weaker) = (ball(RADIUS, two), ball(RADIUS, two));
    for voxel in voxels() {
        masked.mask_mut_unrecorded().write(voxel, 153);
    }
    smooth(&mut masked, &brush(4.0, 1.0), &at(FRONT));
    smooth(&mut weaker, &brush(4.0, free(153)), &at(FRONT));
    assert!(paint_of(&masked) == paint_of(&weaker));
    assert!(paint_of(&masked) != paint_of(&ball(RADIUS, two)));
}

/// The far side of a thin wall is not mixed into the near one: a ball
/// smaller than the brush, of one paint in front and another behind.
#[test]
fn paint_facing_away_is_not_read() {
    let mut volume = ball(2.0, |voxel| if voxel.z >= 0 { RED } else { BLUE });
    smooth(&mut volume, &brush(6.0, 1.0), &at(Vec3::new(0.0, 0.0, 2.0)));
    for voxel in voxels().filter(|voxel| voxel.z >= 0) {
        let held = volume.paint().at(voxel);
        assert!(held == RED || held == BARE, "{voxel} took {held:?} from behind");
    }
}

/// A mirrored stamp leaves the mirror image, and of a paint that is its own
/// mirror image, across the plane where the two overlap as well.
#[test]
fn a_mirrored_stamp_leaves_the_mirror_image() {
    let stripes = |voxel: IVec3| if voxel.x.abs() % 5 < 2 { RED } else { BLUE };
    for x in [5.0_f32, 1.0] {
        let mut volume = ball(RADIUS, stripes);
        let stamp = at(Vec3::new(x, 1.0, 6.0).normalize() * RADIUS);
        PaintStroke::new().smooth_symmetric(
            &mut volume,
            &brush(3.0, 0.7),
            &stamp,
            Symmetry::X,
            Vec3::ZERO,
        );
        let mut changed = 0;
        for voxel in voxels() {
            let here = volume.paint().at(voxel);
            let twin = volume.paint().at(IVec3::new(-voxel.x, voxel.y, voxel.z));
            assert_eq!(here, twin, "{voxel}, with the stamp {x} from the plane");
            if voxel.x > 0 && here != BARE && here != stripes(voxel) {
                changed += 1;
            }
        }
        assert!(changed > 50, "{changed} voxels changed on one side");
    }
}

/// Each twin goes to what is under itself: a side that is all of one paint
/// takes nothing of the other side's.
#[test]
fn a_twin_mixes_what_is_under_it_and_not_what_is_under_the_other() {
    let mut volume = ball(RADIUS, |voxel| if voxel.x < 0 { RED } else { BLUE });
    let before = paint_of(&volume);
    let stamp = at(Vec3::new(5.0, 1.0, 6.0).normalize() * RADIUS);
    PaintStroke::new().smooth_symmetric(
        &mut volume,
        &brush(3.0, 0.7),
        &stamp,
        Symmetry::X,
        Vec3::ZERO,
    );
    assert!(paint_of(&volume) == before);
}

/// The brush's pattern is in the blend as it is in every other stroke:
/// where it is nought the paint stays, though the brush went over it.
#[test]
fn the_brush_pattern_shapes_the_blend() {
    let two = |voxel: IVec3| if voxel.x < 0 { RED } else { BLUE };
    let (mut plain, mut cut) = (ball(RADIUS, two), ball(RADIUS, two));
    let scales = Pattern { kind: PatternKind::Scales, scale_mm: 2.0, depth: 1.0 };
    let patterned = Brush { pattern: scales, ..brush(4.0, 0.5) };
    smooth(&mut plain, &brush(4.0, 0.5), &at(FRONT));
    smooth(&mut cut, &patterned, &at(FRONT));
    let weight = scales.prepare(VOXEL, &at(FRONT));
    let mut kept = 0;
    for voxel in voxels().filter(|voxel| plain.paint().at(*voxel) != two(*voxel)) {
        if plain.paint().at(voxel) != BARE && weight.weight(voxel.as_vec3() * VOXEL) == 0.0 {
            assert_eq!(cut.paint().at(voxel), two(voxel), "{voxel}");
            kept += 1;
        }
    }
    assert!(kept > 5, "the pattern was nought at {kept} voxels under the brush");
}

/// Two finishes meeting make no third one: the edge between them may move,
/// and their coverage blends.
#[test]
fn a_varnish_never_gets_a_finish_nobody_laid() {
    let (gloss, metal) = (Finish::Gloss, Finish::Metallic);
    for strength in [0.4, 0.7, 1.0] {
        let mut volume = Volume::new(VOXEL);
        volume.seed_sphere(Vec3::ZERO, RADIUS);
        volume.add_layer("Varnish", Blend::Varnish).expect("room");
        // Gloss has the middle and most of what is under the brush.
        painted(&mut volume, |voxel| if voxel.x < 3 { gloss.coat(255) } else { metal.coat(120) });
        smooth(&mut volume, &brush(4.0, strength), &at(FRONT));
        let mut between = 0;
        for voxel in voxels() {
            let held = volume.paint().at(voxel);
            let finish = Finish::held(held);
            assert!(
                finish.is_none_or(|finish| finish == gloss || finish == metal),
                "{voxel} holds {held:?}"
            );
            between += usize::from((121..255).contains(&held[3]));
        }
        assert!(between > 50, "the coverage did not blend: {between} voxels");
        // At the middle line of the brush a voxel of the metal takes the
        // gloss when more of it comes in than of its own is kept.
        let over_the_edge = Finish::held(volume.paint().at(IVec3::new(3, 0, 16)));
        let expected = if strength > 0.5 { gloss } else { metal };
        assert_eq!(over_the_edge, Some(expected), "at a strength of {strength}");
    }
}

/// Only the active layer is changed.
#[test]
fn the_layers_under_it_are_left_alone() {
    let two = |voxel: IVec3| if voxel.x < 0 { RED } else { BLUE };
    let mut volume = ball(RADIUS, two);
    volume.end_stroke();
    volume.add_layer("Over", Blend::Normal).expect("room");
    volume.begin_stroke();
    // The layer in hand is bare: nothing to blend, and what is under it
    // stays.
    smooth(&mut volume, &brush(4.0, 1.0), &at(FRONT));
    assert!(volume.paint().is_empty());
    volume.end_stroke();
    volume.set_active_layer(0);
    assert!(paint_of(&volume) == paint_of(&ball(RADIUS, two)));
}

fn rgba() -> impl Strategy<Value = Rgba> {
    any::<[u8; 4]>().prop_map(stored)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Whatever a voxel holds and whatever the mean is, it ends between the
    /// two, in coverage and in each channel of its colour.
    #[test]
    fn a_voxel_ends_between_what_it_was_and_the_mean(
        own in rgba(), mean in rgba(), share in float_in(0.0..=1.0),
    ) {
        let next = Film::of(own, false).toward(&Film::of(mean, false), share).held(false);
        let between = |channel: usize| {
            let (low, high) = (own[channel].min(mean[channel]), own[channel].max(mean[channel]));
            (low.saturating_sub(1)..=high.saturating_add(1)).contains(&next[channel])
        };
        prop_assert!(between(3), "{own:?} and {mean:?} by {share}: {next:?}");
        if own[3] > 0 && mean[3] > 0 && next[3] > 0 {
            prop_assert!((0..3).all(between), "{own:?} and {mean:?} by {share}: {next:?}");
        }
        // Between a paint and nothing, the paint's own colour stays.
        if own[3] > 0 && mean[3] == 0 && next[3] > 0 {
            prop_assert_eq!(&next[..3], &own[..3]);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    /// A stamp anywhere, at any strength, over any scatter of three paints
    /// brings in nothing that was not there: every channel stays inside
    /// what the ball held.
    #[test]
    fn a_stamp_stays_inside_the_paint_it_was_over(
        paints in prop::array::uniform3(rgba()),
        towards in (float_in(-1.0..=1.0), float_in(-1.0..=1.0), float_in(0.2..=1.0)),
        radius in float_in(1.0..=8.0),
        strength in float_in(0.0..=1.0),
    ) {
        let paints = paints.map(|[r, g, b, a]| [r, g, b, a.max(20)]);
        let mut volume =
            ball(4.0, |voxel| paints[(voxel.x + 2 * voxel.y + voxel.z).rem_euclid(3) as usize]);
        let centre = Vec3::from(towards).normalize() * 4.0;
        smooth(&mut volume, &brush(radius, strength), &at(centre));
        for voxel in voxels() {
            let held = volume.paint().at(voxel);
            if held == BARE {
                continue;
            }
            for channel in 0..4 {
                let of = paints.map(|paint| paint[channel]);
                let low = of.iter().min().expect("three").saturating_sub(1);
                let high = of.iter().max().expect("three").saturating_add(1);
                prop_assert!((low..=high).contains(&held[channel]), "{voxel}: {held:?} of {paints:?}");
            }
        }
    }
}

/// What a stamp costs, beside a stamp of the loaded brush over the same
/// paint: `what_a_stamp_of_paint_costs` is the instrument for the rest.
#[test]
#[ignore = "a measurement, not a claim: run by hand, in release"]
fn what_a_stamp_of_smooth_costs() {
    use crate::paint::stroke::{Lay, Mode, PaintStroke, Pigment};
    for (voxel, radius) in [(0.25_f32, 3.0_f32), (0.25, 12.0), (0.1, 10.0)] {
        let mut volume = Volume::new(voxel);
        volume.seed_sphere(Vec3::ZERO, 30.0);
        volume.begin_stroke();
        let reach = (radius * 1.5 / voxel) as i32;
        let middle = (Vec3::new(0.0, 0.0, 30.0) / voxel).as_ivec3();
        let stripes = |voxel: IVec3| if voxel.x.rem_euclid(9) < 4 { RED } else { BLUE };
        volume.edit_paint(middle - reach, middle + reach, |voxel, _, _, _| stripes(voxel));
        let brush = brush(radius, 0.1);
        let stamp = at(Vec3::new(0.0, 0.0, 30.0));
        let time_of = |volume: &mut Volume, stamp_it: &mut dyn FnMut(&mut Volume)| {
            let mut times: Vec<f64> = (0..21)
                .map(|_| {
                    let started = web_time::Instant::now();
                    stamp_it(volume);
                    started.elapsed().as_secs_f64() * 1000.0
                })
                .collect();
            times.sort_by(f64::total_cmp);
            times[10]
        };
        let one = time_of(&mut volume, &mut |volume| {
            PaintStroke::new().smooth_symmetric(volume, &brush, &stamp, Symmetry::OFF, Vec3::ZERO);
        });
        let mirrored = time_of(&mut volume, &mut |volume| {
            PaintStroke::new().smooth_symmetric(volume, &brush, &stamp, Symmetry::X, Vec3::ZERO);
        });
        let loaded = time_of(&mut volume, &mut |volume| {
            let lay = Lay::loaded(Pigment {
                colour: [200, 30, 20],
                opacity: 0.8,
                mode: Mode::Paint,
                ..Pigment::PLAIN
            });
            PaintStroke::new().stamp(volume, &brush, &stamp, &lay);
        });
        eprintln!(
            "{:.0} voxels of radius at {voxel} mm, the middle of 21: smooth {one:.2} ms, with a \
             twin on top of it {mirrored:.2}, a loaded stamp {loaded:.2}",
            radius / voxel
        );
    }
}

/// The mean under a twin is the mean under the stamp, to the bit, where the
/// two sides are the same: on a lattice whose places are rounded, a twin
/// that weighed each voxel from its own place would be off.
#[test]
fn the_mean_under_a_twin_is_the_mean_under_the_stamp() {
    let voxel = 0.3;
    let about = Vec3::X * 3.0;
    let volume = crate::paint::mirror_tests::rough(voxel, about, Vec3::X);
    let brush = Brush { radius: 3.0, ..Brush::default() };
    for step in 0..240 {
        let beside =
            Vec3::new(1.0 + (step % 24) as f32 * 0.2, (step / 24) as f32 * 0.7 - 3.0, 14.0);
        let from = about * voxel + beside;
        let at = crate::raycast(&volume, from, -Vec3::Z, 30.0).expect("a hit").position;
        let normal = volume.gradient_world(at);
        let stamp = Stamp::new(at, normal, crate::brush::BrushDirection::Add);
        let means: Vec<Film> = Symmetry::X
            .twins(about * voxel)
            .stamps(&stamp)
            .map(|(flip, twin)| {
                let asks = Asks::of(&stamp, &twin, flip, voxel);
                let pressed = Pressed::new(&volume, &brush, &twin, &asks, &mut Default::default());
                volume.mean_paint_under(&brush, &twin, &asks, &pressed, false).expect("paint")
            })
            .collect();
        assert_eq!(means.len(), 2);
        assert_eq!(means[0].coverage, means[1].coverage, "{beside}");
        assert_eq!(means[0].light, means[1].light, "{beside}");
    }
}
