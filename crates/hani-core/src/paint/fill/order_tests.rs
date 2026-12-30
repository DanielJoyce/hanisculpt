// SPDX-License-Identifier: AGPL-3.0-only

//! A fill is the same paint every time (issue 686): what its walk through
//! the band takes is a rule of the field, whatever order it is walked in.
//!
//! On a true distance the walk gave one paint in any order even before; a
//! field with a grain on it, as sculpting leaves one, is what told the
//! orders apart. So every body here is a ball with noise on its distance.

use proptest::prelude::*;

use super::*;
use crate::brick::{INSIDE, OUTSIDE};
use crate::mask::PROTECTED;
use crate::paint::field::BARE;
use crate::paint::layers::Blend;
use crate::paint::stroke::Mode;
use crate::testing::{Noise, float_in, painted_cells};

const VOXEL: f32 = 0.5;
const RADIUS: f32 = 3.0;
/// The box every body here is in, in voxels either side of the origin.
const BOX: i32 = 13;

/// A ball whose distance is `scale` times what it was, with up to `rough`
/// voxels of noise on it, and `holes` balls of full mask over it.
fn rough_ball(seed: u64, rough: f32, scale: f32, holes: usize) -> Volume {
    let mut noise = Noise::seeded(seed);
    let across = (2 * BOX + 1) as usize;
    let grain: Vec<f32> =
        (0..across.pow(3)).map(|_| (noise.below(2001) as f32 / 1000.0 - 1.0) * rough).collect();
    let centre = Vec3::new(0.13, 0.31, 0.07);
    let mut volume = Volume::new(VOXEL);
    let reach = Vec3::splat(BOX as f32 * VOXEL);
    volume.edit_box(-reach, reach, move |at, _| {
        let place = (at / VOXEL).round().as_ivec3() + IVec3::splat(BOX);
        let index = place.x as usize + across * (place.y as usize + across * place.z as usize);
        ((at.distance(centre) - RADIUS) * scale / VOXEL + grain[index]).clamp(INSIDE, OUTSIDE)
    });
    let mut coordinate = || (noise.below(1001) as f32 / 500.0 - 1.0) * RADIUS;
    let holes: Vec<Vec3> =
        (0..holes).map(|_| Vec3::new(coordinate(), coordinate(), coordinate())).collect();
    volume.edit_mask(IVec3::splat(-BOX), IVec3::splat(BOX), |_, at, _| {
        if holes.iter().any(|hole| hole.distance(at) < 0.8) { PROTECTED } else { 0 }
    });
    volume
}

/// Every voxel of the box, in order.
fn voxels() -> impl Iterator<Item = IVec3> {
    (-BOX..=BOX).flat_map(|z| {
        (-BOX..=BOX).flat_map(move |y| (-BOX..=BOX).map(move |x| IVec3::new(x, y, z)))
    })
}

/// A fill that stops at creases and edges of `line`, or at nothing.
fn stopping_at(line: Option<f32>) -> Fill {
    Fill {
        stop_at_creases: line,
        stop_at_edges: line,
        crease_gain: 1.0,
        limit: usize::MAX,
        into_the_line: INTO_THE_LINE,
        room: GrowthGuard::of(0.0, 0.0),
    }
}

/// A voxel a fill of `volume` can begin on: the nearest of the shell to the
/// top of the ball. (Not the topmost, which in the heavier grain is a speck
/// in the air: a fill begun there took nine voxels.)
fn on_the_shell(volume: &Volume) -> Option<IVec3> {
    let top = (Vec3::new(0.13, 0.31, 0.07) + Vec3::Z * RADIUS) / VOXEL;
    voxels()
        .filter(|at| volume.sample_voxel(*at).abs() <= SHELL && !masked(volume.mask().at(*at)))
        .min_by(|a, b| {
            let off = |at: &IVec3| at.as_vec3().distance_squared(top);
            off(a).total_cmp(&off(b))
        })
}

/// `shell` in six orders: sorted, that reversed, and four shuffles.
fn orders(mut shell: Vec<IVec3>, noise: &mut Noise) -> Vec<Vec<IVec3>> {
    shell.sort_unstable_by_key(IVec3::to_array);
    let mut orders = vec![shell.clone()];
    shell.reverse();
    orders.push(shell.clone());
    for _ in 0..4 {
        for at in (1..shell.len()).rev() {
            shell.swap(at, noise.below(at + 1));
        }
        orders.push(shell.clone());
    }
    orders
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

    /// The walk through the band takes the same voxels in whatever order it
    /// is given the shell, and they are the ones the rule says: a voxel off
    /// the shell is painted when any of the neighbours nearest the surface
    /// is, and at no other time. With the walk of before issue 686, which
    /// asked across faces alone, the first assertion fails.
    #[test]
    fn a_fill_takes_the_same_band_in_any_order(
        seed in any::<u64>(),
        rough in float_in(0.05..1.0),
        scale in float_in(0.5..1.8),
        holes in 0_usize..12,
        lines in any::<bool>(),
    ) {
        let volume = rough_ball(seed, rough, scale, holes);
        let Some(begin) = on_the_shell(&volume) else {
            return Ok(());
        };
        let fill = stopping_at(lines.then_some(0.3));
        let any_paint = |_: &Volume, _: IVec3| true;
        let flood = volume.flooded(begin, fill, &any_paint);
        let taken = flood.map_err(|_| TestCaseError::fail("nothing was filled"))?.reached;
        let depth = |at: IVec3| volume.sample_voxel(at).abs();
        let shell: Vec<IVec3> = taken.iter().copied().filter(|at| depth(*at) <= SHELL).collect();
        let judge = Judge {
            volume: &volume, fill, same: &any_paint, normals: FxHashMap::default(),
        };
        for (which, order) in orders(shell, &mut Noise::seeded(seed)).into_iter().enumerate() {
            let mut reached: FxHashSet<IVec3> = order.iter().copied().collect();
            through_the_band(&judge, &mut reached, order);
            prop_assert!(reached == taken, "order {} took other voxels", which);
        }
        for at in voxels().filter(|at| depth(*at) > SHELL) {
            let nearest = around().map(|(_, step)| depth(at + step)).fold(f32::INFINITY, f32::min);
            let led_down = nearest < depth(at)
                && around().any(|(_, step)| {
                    depth(at + step) <= nearest + AS_NEAR && taken.contains(&(at + step))
                });
            prop_assert_eq!(taken.contains(&at), judge.takes(at) && led_down, "at {}", at);
        }
    }
}

/// Issue 686's own complaint, by the door the application pours through:
/// the same fill of the same body, on the second of two layers and round a
/// mask, is the same paint each time, and so it is poured again after an
/// undo, and by a redo. On bodies of two grains, the ones the old walk gave
/// the most paints on. It does not hold the walk to its rule: the engine's
/// hash sets have one order, and with them a walk that asks across faces
/// alone passes here. The property test above is what finds that one.
#[test]
fn the_same_fill_of_the_same_body_is_the_same_paint() {
    for (seed, rough) in [(11, 0.05), (11, 1.0), (12, 1.0)] {
        let mut body = rough_ball(seed, rough, 1.0, 6);
        body.add_layer("second", Blend::Normal);
        let begin = on_the_shell(&body).expect("a shell").as_vec3() * VOXEL;
        let pigment =
            Pigment { colour: [200, 30, 20], opacity: 1.0, mode: Mode::Paint, ..Pigment::PLAIN };
        let shown = |volume: &Volume| painted_cells(volume, volume.paint());
        let pour = |volume: &mut Volume| {
            volume.begin_stroke();
            let filled = volume.fill_colour(begin, pigment, 0, stopping_at(None));
            assert!(filled.voxels > 1500, "{filled:?}");
            volume.end_stroke().expect("the fill is recorded")
        };
        let mut first = body.duplicated(IVec3::ZERO);
        let edit = pour(&mut first);
        let once = shown(&first);
        for again in 0..6 {
            let mut copy = body.duplicated(IVec3::ZERO);
            pour(&mut copy);
            assert!(shown(&copy) == once, "grain {rough}: fill {again} is another paint");
        }
        let redo = first.apply_edit(edit);
        assert!(shown(&first).iter().all(|(_, held)| *held == BARE), "the undo left paint");
        let undo = first.apply_edit(redo);
        assert!(shown(&first) == once, "the redo is another paint");
        first.apply_edit(undo);
        pour(&mut first);
        assert!(shown(&first) == once, "poured again after an undo, another paint");
    }
}
