// SPDX-License-Identifier: AGPL-3.0-only

//! How hard a stamp bites is one rule, [`gain`] (issue 430): strength times
//! pressure, held to `0..=1`, on the classic path, a brush of several
//! actions, a layer, Move and the mask alike. Until then they had four
//! rules and Move a fifth (none, none, at most 1, 0 to 1, and at least 0),
//! so a strength past 1 bit harder on three of them and not on the others.

use glam::{IVec3, Vec3};

use super::compound::{Actions, Compound, Layer, Profile};
use super::*;
use crate::mask::stroke::MaskStroke;
use crate::testing::assert_same_bits;

#[test]
fn a_gain_is_strength_times_pressure_held_to_nothing_and_all() {
    assert_eq!(gain(0.5, 0.5), 0.25);
    assert_eq!(gain(0.8, 1.0), 0.8);
    assert_eq!(gain(1.0, 1.0), 1.0);
    assert_eq!(gain(1.5, 1.0), 1.0, "past all of it");
    assert_eq!(gain(f32::INFINITY, 1.0), 1.0);
    assert_eq!(gain(0.8, 0.0), 0.0);
    assert_eq!(gain(-0.5, 1.0), 0.0, "short of nothing");
    assert_eq!(gain(f32::NAN, 1.0), 0.0, "not a number is nothing");
}

/// A ball of 30 at one voxel a millimetre, and a stamp at its top.
fn ball() -> (Volume, Stamp) {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::ZERO, 30.0);
    (volume, Stamp::new(Vec3::new(0.0, 0.0, 30.0), Vec3::Z, BrushDirection::Add))
}

fn draw(strength: f32) -> Compound {
    Compound {
        actions: Actions::DRAW,
        radius: 8.0,
        strength,
        profile: Profile::default(),
        pattern: Pattern::default(),
    }
}

/// One stamp of Draw at `strength` on the classic path.
fn classic(strength: f32) -> Volume {
    let (mut volume, stamp) = ball();
    let brush = Brush { kind: BrushKind::Draw, radius: 8.0, strength, ..Brush::default() };
    brush.apply(&mut volume, &stamp, &mut BrushScratch::new());
    volume
}

/// One stamp of Draw at `strength` as a brush of actions, build-up on.
fn compound(strength: f32) -> Volume {
    let (mut volume, stamp) = ball();
    draw(strength).apply(&mut volume, &stamp, None, &mut BrushScratch::new());
    volume
}

/// One stamp of Draw at `strength` as a layer, build-up off.
fn layer(strength: f32) -> Volume {
    let (mut volume, stamp) = ball();
    let mut layer = Layer::new();
    layer.begin(false);
    volume.begin_stroke();
    draw(strength).lay(&mut volume, &stamp, None, &mut layer, &mut BrushScratch::new());
    drop(volume.end_stroke());
    volume
}

/// A drag of Move at `strength`, three voxels across the top of the ball.
fn moved(strength: f32) -> Volume {
    let (mut volume, stamp) = ball();
    let brush = Brush { kind: BrushKind::Move, radius: 8.0, strength, ..Brush::default() };
    let mut scratch = BrushScratch::new();
    let mut drag = MoveStroke::new();
    drag.begin(scratch.settle(&mut volume), &brush, stamp.centre, Symmetry::OFF, Vec3::ZERO);
    drag.drag_to(scratch.settle(&mut volume), stamp.centre + Vec3::X * 3.0, 1.0);
    drag.end();
    volume
}

/// One stamp of the mask at `strength` and, with `blur`, one of Blur after
/// it at `strength`: the protection across the top of the ball.
fn mask(strength: f32, blur: bool) -> Vec<u8> {
    let (mut volume, stamp) = ball();
    let mut stroke = MaskStroke::new();
    let mut scratch = BrushScratch::new();
    let brush =
        |strength| Brush { kind: BrushKind::Draw, radius: 8.0, strength, ..Brush::default() };
    stroke.begin();
    let (first, then) = if blur { (0.6, Some(strength)) } else { (strength, None) };
    let off = Vec3::new(4.0, 0.0, 0.0);
    let to = Stamp { centre: stamp.centre + off, ..stamp };
    stroke.stamp(
        &brush(first),
        &mut volume,
        &to,
        MaskOp::Raise,
        Symmetry::OFF,
        Vec3::ZERO,
        &mut scratch,
    );
    if let Some(strength) = then {
        stroke.stamp(
            &brush(strength),
            &mut volume,
            &stamp,
            MaskOp::Blur,
            Symmetry::OFF,
            Vec3::ZERO,
            &mut scratch,
        );
    }
    let mut across = Vec::new();
    for x in -12..=12 {
        for y in -12..=12 {
            for z in 26..=31 {
                across.push(volume.mask().at(IVec3::new(x, y, z)));
            }
        }
    }
    across
}

/// Past a strength of 1 a stamp is a stamp at 1, to the bit, on every path,
/// and 1 is not held lower: it is not the stamp at 0.9.
#[test]
fn past_all_of_its_strength_a_stamp_bites_as_at_all_of_it_on_every_path() {
    for (path, at) in [
        ("the classic path", classic as fn(f32) -> Volume),
        ("a brush of actions", compound),
        ("a layer", layer),
        ("Move", moved),
    ] {
        assert_same_bits(&at(1.5), &at(1.0), path);
        assert!(!crate::testing::same_field(&at(1.0), &at(0.9)), "{path}: 1 is held lower");
    }
    for (path, blur) in [("the mask", false), ("Blur", true)] {
        assert_eq!(mask(1.5, blur), mask(1.0, blur), "{path}");
        assert_ne!(mask(1.0, blur), mask(0.9, blur), "{path}: 1 is held lower");
    }
}
