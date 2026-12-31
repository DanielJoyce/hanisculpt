// SPDX-License-Identifier: AGPL-3.0-only

//! The one verdict on a brick (`brush/skip.rs`), held to its oracle on each
//! of the three roads that ask it: a stroke with the skipping on leaves the
//! field, to the bit, that the same stroke leaves with [`Skipping::Off`],
//! which takes every brick whole. Under four symmetries, four masks, the
//! ten mixes of actions of a compound brush, and strokes whose stamps sit
//! on brick borders, where the verdict's reach is decided. Lifted from the
//! review of pull request 552, whose probe found the compound and the layer
//! held to nothing but their own count of bricks skipped.

use glam::{IVec3, Vec3};
use proptest::prelude::*;

use super::compound::{Actions, Compound, Layer, Profile};
use super::skip::Skipping;
use crate::brick::BRICK_DIM;
use crate::mask::PROTECTED;
use crate::pattern::Pattern;
use crate::testing::{Noise, float_in, same_field, voxels_that_differ};
use crate::{
    Brush, BrushDirection, BrushKind, BrushScratch, FalloffCurve, MirrorAxis, Stamp, Symmetry,
    Volume,
};

/// The ball's middle, which the planes and the axis go through.
const CENTRE: Vec3 = Vec3::splat(48.0);
const RADIUS: f32 = 30.0;

/// Strokes for `road` under each symmetry and mask, none of them drawn twice.
/// Enough that each road fails with the verdict's reach cut to 0.8 of
/// itself. A layer's stroke costs six of a classic brush's.
fn strokes(road: Road) -> u64 {
    if road == Road::Layer { 1 } else { 3 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Road {
    Classic,
    Compound,
    Layer,
}

/// The mixes of actions a compound brush and a layer are drawn from: the
/// five that are a classic brush, a gather, and four that mix.
fn actions() -> [Actions; 10] {
    [
        Actions::DRAW,
        Actions::CLAY,
        Actions::SMOOTH,
        Actions::INFLATE,
        Actions::FLATTEN,
        Actions::PINCH,
        Actions::GATHER,
        Actions { smooth: 0.5, ..Actions::DRAW },
        Actions { inflate: -0.5, ..Actions::default() },
        Actions { level: 0.5, inflate: 0.3, ..Actions::default() },
    ]
}

/// The ball, under one of four masks: none; a checker of whole bricks
/// protected; a feathered ramp with noise in it; and all of it protected
/// but a ball by the surface.
fn ball(masking: usize) -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(CENTRE, RADIUS);
    let mut noise = Noise::seeded(7);
    let hole = CENTRE + Vec3::new(RADIUS, 0.0, 0.0);
    if masking > 0 {
        for z in 8..88 {
            for y in 8..88 {
                for x in 8..88 {
                    let cell = IVec3::new(x, y, z);
                    let brick = cell.div_euclid(IVec3::splat(BRICK_DIM as i32));
                    let value = match masking {
                        1 if (brick.x + brick.y + brick.z) % 2 == 0 => PROTECTED,
                        1 => 0,
                        2 => ((x * 3 + y * 5 + z * 7) % 256) as u8 ^ (noise.byte() & 0x0f),
                        _ if (cell.as_vec3() - hole).length() < 14.0 => 0,
                        _ => PROTECTED,
                    };
                    if value != 0 {
                        volume.mask_mut_unrecorded().write(cell, value);
                    }
                }
            }
        }
    }
    volume.take_dirty(&mut Vec::new());
    volume
}

/// Off; one mirror; six round Y with both mirrors through the axis, where
/// each place is reached once of two ways (issue 287); five round Y with
/// all three mirrors, about a centre off the ball's.
///
/// With each, the stamps of a stroke under it: fewer where each is set down
/// in more places, up to forty, since every place is a stamp to the verdict.
/// The six take eight, since with seven a reach of 0.92 of the right one was
/// not seen (the review of pull request 689); a layer, the dearest, keeps
/// five, since it does not see that with eight either.
fn symmetries(road: Road) -> [(&'static str, Symmetry, Vec3, usize); 4] {
    [
        ("off", Symmetry::OFF, Vec3::ZERO, 10),
        ("X", Symmetry::OFF.with_axis(MirrorAxis::X, true), CENTRE, 10),
        (
            "6 round Y with X and Z",
            Symmetry::OFF
                .with_radial(6, MirrorAxis::Y)
                .with_axis(MirrorAxis::X, true)
                .with_axis(MirrorAxis::Z, true),
            CENTRE,
            if road == Road::Layer { 5 } else { 8 },
        ),
        (
            "5 round Y with X, Y and Z",
            Symmetry::OFF
                .with_radial(5, MirrorAxis::Y)
                .with_axis(MirrorAxis::X, true)
                .with_axis(MirrorAxis::Y, true)
                .with_axis(MirrorAxis::Z, true),
            CENTRE + Vec3::new(1.5, -2.0, 0.5),
            4,
        ),
    ]
}

/// `stamps` stamps over the ball, each with one coordinate put on a brick border
/// or within half a voxel of one. The step between them is drawn too, so
/// that a layer's line starts some way from where each stamp is; and so are
/// how hard each presses and how far it leans off the surface, as a pen's
/// do, so that a weak stamp comes after a strong one and the other way about.
fn path(noise: &mut Noise, direction: BrushDirection, stamps: usize) -> Vec<Stamp> {
    let theta = noise.below(628) as f32 / 100.0;
    let phi = noise.below(300) as f32 / 100.0 - 1.5;
    let step = [0.03, 0.07, 0.15][noise.below(3)];
    (0..stamps)
        .map(|at| {
            let theta = theta + at as f32 * step;
            let phi = phi + at as f32 * step * 0.4;
            let towards = Vec3::new(phi.cos() * theta.cos(), phi.sin(), phi.cos() * theta.sin());
            let mut centre = CENTRE + towards * RADIUS;
            let axis = noise.below(3);
            let border = (centre[axis] / BRICK_DIM as f32).round() * BRICK_DIM as f32;
            centre[axis] = border + [-0.5, -0.01, 0.0, 0.01, 0.5][noise.below(5)];
            let mut lean = || noise.below(81) as f32 / 100.0 - 0.4;
            let normal = (towards + Vec3::new(lean(), lean(), lean())).normalize();
            let mut stamp = Stamp::new(centre, normal, direction)
                .with_tangent(normal.cross(Vec3::Y).normalize_or(Vec3::X));
            stamp.pressure = [0.1, 0.3, 0.6, 1.0][noise.below(4)];
            stamp
        })
        .collect()
}

/// One stroke down `road`, drawn from `seed`, on a copy of `ball`: the field
/// it leaves, and how many bricks its stamps skipped. `actions` is what a
/// compound brush or a layer does.
fn stroke(
    road: Road,
    ball: &Volume,
    seed: u64,
    actions: Actions,
    (symmetry, centre, stamps): (Symmetry, Vec3, usize),
    skipping: Skipping,
) -> (Volume, usize) {
    let mut volume = ball.duplicated(IVec3::ZERO);
    volume.take_dirty(&mut Vec::new());
    let mut noise = Noise::seeded(seed);
    let direction =
        if noise.below(2) == 0 { BrushDirection::Add } else { BrushDirection::Subtract };
    let radius = 3.0 + noise.below(12) as f32;
    let stamps = path(&mut noise, direction, stamps);
    // As the application has it, Smooth's wider move made for many stamps
    // together: made for each it was most of this test's time (issue 274).
    let mut scratch = BrushScratch::new();
    scratch.smooth_by_frames(true);
    let mut skipped = 0;
    volume.begin_stroke();
    match road {
        Road::Classic => {
            let kinds: Vec<BrushKind> =
                BrushKind::ALL.into_iter().filter(|kind| kind.stamps()).collect();
            let brush = Brush {
                kind: kinds[noise.below(kinds.len())],
                radius,
                strength: 0.6,
                falloff: FalloffCurve::ALL[0],
                pattern: Pattern::default(),
            };
            for stamp in &stamps {
                brush.apply_symmetric_where(
                    &mut volume,
                    stamp,
                    symmetry,
                    centre,
                    &mut scratch,
                    skipping,
                );
                skipped += volume.last_plan().bricks_skipped;
            }
        }
        Road::Compound | Road::Layer => {
            let compound = Compound {
                actions,
                radius,
                strength: 0.6,
                profile: Profile::default(),
                pattern: Pattern::default(),
            };
            let mut layer = Layer::new();
            layer.begin(true);
            for stamp in &stamps {
                if road == Road::Compound {
                    compound.apply_symmetric_where(
                        &mut volume,
                        stamp,
                        None,
                        symmetry,
                        centre,
                        &mut scratch,
                        skipping,
                    );
                } else {
                    compound.lay_symmetric_where(
                        &mut volume,
                        stamp,
                        None,
                        symmetry,
                        centre,
                        &mut layer,
                        &mut scratch,
                        skipping,
                    );
                }
                skipped += volume.last_plan().bricks_skipped;
            }
        }
    }
    scratch.finish_frame(&mut volume);
    volume.end_stroke();
    (volume, skipped)
}

/// A road's strokes, with the skipping on and off, leave the same field to
/// the bit; and the skipping skipped something, or this would hold nothing
/// to anything. A test for each road, so that they run beside each other
/// (issue 195).
fn the_verdict_leaves_the_field_its_oracle_leaves(road: Road) {
    let mut differ = Vec::new();
    let mut skipped = 0;
    // Each mix in turn, so that a road's strokes meet all of them.
    let mut mixes = actions().into_iter().cycle();
    // Made once: masking a ball is half a million writes.
    let balls: [Volume; 4] = std::array::from_fn(ball);
    for (way, (name, symmetry, centre, stamps)) in symmetries(road).into_iter().enumerate() {
        for (masking, ball) in balls.iter().enumerate() {
            for case in 0..strokes(road) {
                let seed = (case + way as u64 * strokes(road)) * 7919 + masking as u64 * 31 + 1;
                let under = (symmetry, centre, stamps);
                let actions = mixes.next().expect("a cycle has no end");
                let on = stroke(road, ball, seed, actions, under, Skipping::On);
                let off = stroke(road, ball, seed, actions, under, Skipping::Off);
                skipped += on.1;
                if !same_field(&on.0, &off.0) {
                    differ.push(format!(
                        "{road:?}, {name}, mask {masking}, seed {seed}, {actions:?}"
                    ));
                }
            }
        }
    }
    assert!(skipped > 0, "{road:?} skipped no brick, so nothing was held");
    assert!(
        differ.is_empty(),
        "{} strokes left a different field with the skipping on:\n{}",
        differ.len(),
        differ.join("\n")
    );
}

#[test]
fn the_verdict_leaves_the_field_its_oracle_leaves_under_a_classic_brush() {
    the_verdict_leaves_the_field_its_oracle_leaves(Road::Classic);
}

#[test]
fn the_verdict_leaves_the_field_its_oracle_leaves_under_a_compound() {
    the_verdict_leaves_the_field_its_oracle_leaves(Road::Compound);
}

#[test]
fn the_verdict_leaves_the_field_its_oracle_leaves_under_a_layer() {
    the_verdict_leaves_the_field_its_oracle_leaves(Road::Layer);
}

/// Stamps of a compound brush and of its layer by a flat surface with bricks
/// of one value on either side of it, leaning any way, light and hard, under
/// a brush of up to forty voxels: the ball above has hardly a brick that is
/// all of one value and near enough to a stamp to be done in part.
#[test]
fn the_verdict_leaves_the_field_its_oracle_leaves_by_a_flat_surface() {
    use super::classic::skipping_tests::slab;

    let press = |road: Road, actions: Actions, seed: u64, skipping: Skipping| {
        let mut noise = Noise::seeded(seed);
        // The surface within the band of a brick's face, on either side.
        let surface = 3.0 * BRICK_DIM as f32 + noise.below(60) as f32 / 10.0 - 3.0;
        let mut volume = slab(surface);
        let direction =
            if noise.below(2) == 0 { BrushDirection::Add } else { BrushDirection::Subtract };
        let compound = Compound {
            actions,
            radius: 10.0 + noise.below(31) as f32,
            strength: 1.0,
            profile: Profile { plateau: noise.below(2) as f32 * 0.6, ..Profile::default() },
            pattern: Pattern::default(),
        };
        let mut layer = Layer::new();
        layer.begin(noise.below(2) == 0);
        layer.up_to(compound.radius);
        let mut scratch = BrushScratch::new();
        let mut skipped = 0;
        volume.begin_stroke();
        for _ in 0..3 {
            let mut lean = || noise.below(201) as f32 / 100.0 - 1.0;
            let normal = Vec3::new(lean(), lean(), lean()).normalize_or(Vec3::X);
            let centre = Vec3::new(surface, 112.0 + lean() * 6.0, 112.0 + lean() * 6.0);
            let mut stamp =
                Stamp::new(centre, normal, direction).with_tangent(normal.any_orthonormal_vector());
            stamp.pressure = [0.1, 0.25, 0.5, 1.0][noise.below(4)];
            // A pen can say how wide each stamp is as well.
            let share = [0.4, 1.0, 1.0, 1.0][noise.below(4)];
            let compound = Compound { radius: compound.radius * share, ..compound };
            let (off, middle) = (Symmetry::OFF, Vec3::ZERO);
            if road == Road::Layer {
                compound.lay_symmetric_where(
                    &mut volume,
                    &stamp,
                    None,
                    off,
                    middle,
                    &mut layer,
                    &mut scratch,
                    skipping,
                );
            } else {
                compound.apply_symmetric_where(
                    &mut volume,
                    &stamp,
                    None,
                    off,
                    middle,
                    &mut scratch,
                    skipping,
                );
            }
            skipped += volume.last_plan().bricks_skipped;
        }
        scratch.finish_frame(&mut volume);
        volume.end_stroke();
        (volume, skipped)
    };
    let mut differ = Vec::new();
    let mut skipped = 0;
    for road in [Road::Compound, Road::Layer] {
        for (mix, actions) in actions().into_iter().enumerate() {
            let seed = 1 + mix as u64 * 7919;
            let on = press(road, actions, seed, Skipping::On);
            let off = press(road, actions, seed, Skipping::Off);
            skipped += on.1;
            if !same_field(&on.0, &off.0) {
                differ.push(format!("{road:?}, {actions:?}, seed {seed}"));
            }
        }
    }
    assert!(skipped > 0, "no brick was skipped, so nothing was held");
    assert!(
        differ.is_empty(),
        "{} strokes left a different field with the skipping on:\n{}",
        differ.len(),
        differ.join("\n")
    );
}

/// The bricks a slab's surface is in, for a brush of a hundred voxels to have
/// solid as far under it as it reads.
const SLAB: f32 = 4.0 * BRICK_DIM as f32;

/// What `dabs` leave of a slab with its surface `surface` voxels up, each given
/// as its size, its pressure and how far it leans.
fn dabbed(
    road: Road,
    surface: f32,
    compound: &Compound,
    direction: BrushDirection,
    dabs: &[(f32, f32, f32)],
    skipping: Skipping,
) -> Volume {
    let mut volume = super::classic::skipping_tests::slab(surface);
    let (mut layer, mut scratch) = (Layer::new(), BrushScratch::new());
    layer.begin(false);
    layer.up_to(compound.radius);
    let (off, middle) = (Symmetry::OFF, Vec3::ZERO);
    volume.begin_stroke();
    for (at, (share, pressure, lean)) in dabs.iter().enumerate() {
        let compound = Compound { radius: compound.radius * share, ..*compound };
        let normal = Vec3::new(1.0, *lean, 0.5 * lean).normalize();
        let centre = Vec3::new(surface, 112.0 + 12.0 * at as f32, 112.0);
        let mut stamp =
            Stamp::new(centre, normal, direction).with_tangent(normal.any_orthonormal_vector());
        stamp.pressure = *pressure;
        let (volume, scratch) = (&mut volume, &mut scratch);
        if road == Road::Layer {
            let layer = &mut layer;
            compound
                .lay_symmetric_where(volume, &stamp, None, off, middle, layer, scratch, skipping);
        } else {
            compound.apply_symmetric_where(volume, &stamp, None, off, middle, scratch, skipping);
        }
    }
    scratch.finish_frame(&mut volume);
    volume.end_stroke();
    volume
}

/// One dab of the largest and strongest brush the application has, 100 voxels
/// at 0.8, with the surface where the bricks it reads across are of one value: a
/// layer pushes half the size times the strength, 40 voxels, and a brick that
/// something two bricks off reached into was left as it was (issue 874).
#[test]
fn the_largest_dab_leaves_the_field_its_oracle_leaves() {
    let compound = Compound {
        actions: Actions::DRAW,
        radius: 100.0,
        strength: 0.8,
        profile: Profile::default(),
        pattern: Pattern::default(),
    };
    let (add, surface) = (BrushDirection::Add, SLAB + 28.0);
    let lay = |skipping| dabbed(Road::Layer, surface, &compound, add, &[(1.0, 1.0, 0.0)], skipping);
    assert_eq!(voxels_that_differ(&lay(Skipping::On), &lay(Skipping::Off)), (0, 0.0));
}

/// Smooth by itself, by a pen that presses harder and then lets go, its size
/// going with the pressure: nothing is left out inside the circle of any of
/// its dabs. Asked about a brick away and no more, as it was, half a voxel of
/// the surface was (issue 887).
#[test]
fn a_smooth_a_pen_swells_leaves_the_field_its_oracle_leaves() {
    let compound = Compound {
        actions: Actions::SMOOTH,
        radius: 100.0,
        strength: 0.8,
        profile: Profile::default(),
        pattern: Pattern::default(),
    };
    let (add, surface) = (BrushDirection::Add, SLAB + 4.0);
    let dabs = [0.35, 0.7, 1.0, 0.7, 0.35].map(|share| (share, share, 0.4));
    let lay = |skipping| dabbed(Road::Layer, surface, &compound, add, &dabs, skipping);
    assert_eq!(voxels_that_differ(&lay(Skipping::On), &lay(Skipping::Off)), (0, 0.0));
}

proptest! {
    // Each is dabs of up to a hundred voxels, made twice, and the second time
    // over all of the box: a second or two each on CI. `PROPTEST_CASES` asks
    // for more.
    #![proptest_config(ProptestConfig::with_cases(2))]

    /// The same of any brush of a size and strength the application allows,
    /// wherever the surface is in its brick, and of dabs a pen sizes. But a
    /// layer of Smooth by itself has its dabs of one size here: where two differ,
    /// the last to blur a voxel says how widely, and how far round a dab that is
    /// done goes by the bricks it wrote, which are more with nothing left out
    /// (`brush/skip.rs`). Two strokes in a thousand differed so, by up to 0.1
    /// of a voxel, and none of them for a brick left out.
    #[test]
    fn dabs_of_any_size_leave_the_field_their_oracle_leaves(
        layered in prop::bool::weighted(0.9),
        actions in prop::sample::select(actions().to_vec()),
        radius in prop_oneof![Just(100.0_f32), float_in(40.0..=100.0)],
        strength in prop_oneof![Just(0.8_f32), float_in(0.05..=0.8)],
        plateau in prop_oneof![Just(0.0_f32), Just(0.6)],
        subtract in any::<bool>(),
        surface in float_in(0.0..32.0),
        dabs in prop::collection::vec((float_in(0.4..=1.0), float_in(0.3..=1.0), float_in(-0.5..0.5)), 1..3),
    ) {
        let mut dabs = dabs;
        if layered && actions == Actions::SMOOTH {
            let share = dabs[0].0;
            dabs.iter_mut().for_each(|dab| dab.0 = share);
        }
        let road = if layered { Road::Layer } else { Road::Compound };
        let direction = if subtract { BrushDirection::Subtract } else { BrushDirection::Add };
        let profile = Profile { plateau, ..Profile::default() };
        let compound =
            Compound { actions, radius, strength, profile, pattern: Pattern::default() };
        let lay = |skipping| {
            dabbed(road, SLAB + surface, &compound, direction, &dabs, skipping)
        };
        let (count, most) = voxels_that_differ(&lay(Skipping::On), &lay(Skipping::Off));
        prop_assert_eq!(count, 0, "{} voxels, {} at most", count, most);
    }
}

/// Two dabs of a layer that levels, by a flat surface with empty bricks
/// beyond it: one square to the surface at full pressure, then one tilted,
/// at half. The first dab's plane lies beyond the empty brick past the
/// surface, and with the plane rule a layer left that brick out, and so out
/// of the most any stamp had given its voxels; the second, weaker, its
/// plane tilted into the brick, then wrote there what the stroke with
/// nothing left out does not. Found by a probe in the review of pull
/// request 552: 366 of 1,152 such strokes.
#[test]
fn a_layer_that_levels_leaves_the_field_its_oracle_leaves_by_a_flat_surface() {
    use super::classic::skipping_tests::slab;
    use super::compound::Side;

    // The surface four voxels short of a brick's face, so the brick past
    // that face is empty and within the dabs' reach.
    const SURFACE: f32 = 3.0 * BRICK_DIM as f32 - 4.0;
    let lay = |actions: Actions, direction: BrushDirection, tilt: f32, skipping: Skipping| {
        let mut volume = slab(SURFACE);
        let compound = Compound {
            actions,
            radius: 20.0,
            strength: 1.0,
            profile: Profile::default(),
            pattern: Pattern::default(),
        };
        let mut layer = Layer::new();
        layer.begin(false);
        let mut scratch = BrushScratch::new();
        let mut skipped = 0;
        volume.begin_stroke();
        for (tilt, pressure) in [(0.0_f32, 1.0), (tilt, 0.5)] {
            let normal = Vec3::new(tilt.cos(), tilt.sin(), 0.0);
            let mut stamp = Stamp::new(Vec3::new(SURFACE, 112.0, 112.0), normal, direction)
                .with_tangent(normal.cross(Vec3::Z).normalize_or(Vec3::Y));
            stamp.pressure = pressure;
            compound.lay_symmetric_where(
                &mut volume,
                &stamp,
                None,
                Symmetry::OFF,
                Vec3::ZERO,
                &mut layer,
                &mut scratch,
                skipping,
            );
            skipped += volume.last_plan().bricks_skipped;
        }
        volume.end_stroke();
        (volume, skipped)
    };
    let levels = [
        ("flatten", Actions::FLATTEN),
        ("level both", Actions { level: 1.0, plane: -0.3, side: Side::Both, ..Actions::default() }),
        ("level cut", Actions { level: 1.0, side: Side::Cut, ..Actions::default() }),
    ];
    let mut differ = Vec::new();
    let mut skipped = 0;
    for (name, actions) in levels {
        for direction in [BrushDirection::Add, BrushDirection::Subtract] {
            for tilt in [0.4, -0.4] {
                let on = lay(actions, direction, tilt, Skipping::On);
                let off = lay(actions, direction, tilt, Skipping::Off);
                skipped += on.1;
                if !same_field(&on.0, &off.0) {
                    differ.push(format!("{name}, {direction:?}, tilted {tilt}"));
                }
            }
        }
    }
    assert!(skipped > 0, "no brick was skipped, so nothing was held");
    assert!(
        differ.is_empty(),
        "{} layers left a different field with the skipping on:\n{}",
        differ.len(),
        differ.join("\n")
    );
}

/// A stamp of a layer wider than the one before it, as a pen that sizes its
/// stamps by the pressure sets them down: the brick past the surface is
/// empty, and the narrow stamp left out what was too far into it for it to
/// reach. The wide one reads from further, and wrote there under the weight
/// the narrow one had given.
#[test]
fn a_layer_whose_stamps_grow_leaves_the_field_its_oracle_leaves() {
    use super::classic::skipping_tests::slab;

    const SURFACE: f32 = 3.0 * BRICK_DIM as f32 - 3.5;
    let lay = |actions: Actions, apart: f32, skipping: Skipping| {
        let mut volume = slab(SURFACE);
        let mut layer = Layer::new();
        layer.begin(false);
        layer.up_to(40.0);
        let mut scratch = BrushScratch::new();
        let mut skipped = 0;
        volume.begin_stroke();
        for (radius, pressure, off) in [(10.0, 0.5, 0.0), (40.0, 1.0, apart)] {
            let compound = Compound {
                actions,
                radius,
                strength: 1.0,
                profile: Profile::default(),
                pattern: Pattern::default(),
            };
            let centre = Vec3::new(SURFACE, 112.0 + off, 112.0);
            let mut stamp = Stamp::new(centre, Vec3::X, BrushDirection::Add).with_tangent(Vec3::Y);
            stamp.pressure = pressure;
            compound.lay_symmetric_where(
                &mut volume,
                &stamp,
                None,
                Symmetry::OFF,
                Vec3::ZERO,
                &mut layer,
                &mut scratch,
                skipping,
            );
            skipped += volume.last_plan().bricks_skipped;
        }
        volume.end_stroke();
        (volume, skipped)
    };
    for (name, actions) in
        [("draw", Actions::DRAW), ("smooth draw", Actions { smooth: 0.5, ..Actions::DRAW })]
    {
        for apart in [18.0, 22.0, 26.0] {
            let on = lay(actions, apart, Skipping::On);
            let off = lay(actions, apart, Skipping::Off);
            assert!(on.1 > 0, "no brick was skipped, so nothing was held");
            assert!(same_field(&on.0, &off.0), "{name}, {apart} voxels apart");
        }
    }
}
