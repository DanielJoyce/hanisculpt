// SPDX-License-Identifier: AGPL-3.0-only

//! What a change to paint would add, asked before it is made, errs late and
//! not early where the mask holds a brick whole (issue 557): every paint
//! tool leaves such a brick as it was (`mask_share_tests.rs`), so the
//! estimate does not count it.

use glam::Vec3;

use super::growth::PaintChange;
use super::layers::LayerMeta;
use crate::brick::BrickCoord;
use crate::volume::Volume;

/// A 12 mm ball at a millimetre a voxel, coated red on its one layer.
fn coated() -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::ZERO, 12.0);
    assert!(volume.base_coat([200, 0, 0]), "the coat laid nothing");
    volume
}

/// What a coat on a new layer over the whole surface would add, less what
/// the empty layer alone would: the bricks the coat lays in.
fn the_coat_s_bricks(volume: &Volume) -> u64 {
    let laid: Vec<BrickCoord> = volume.paintable_bricks().collect();
    let layer = || vec![LayerMeta::plain(0, "Coat")];
    let coat = volume.paint_growth(&PaintChange::Added { metas: layer(), laid });
    let empty = volume.paint_growth(&PaintChange::Added { metas: layer(), laid: Vec::new() });
    coat - empty
}

/// Under Mask All a coat lays in no brick, and is counted none; with the
/// mask cleared it lays in every brick it covers, and is counted each.
#[test]
fn a_brick_wholly_under_the_mask_is_not_counted() {
    let mut volume = coated();
    let open = the_coat_s_bricks(&volume);
    assert!(open > 0, "a coat over the open surface was counted nothing");

    volume.mask_mut_unrecorded().set_inverted(true);
    assert!(volume.mask().protects_everything(), "this is not Mask All");
    assert_eq!(the_coat_s_bricks(&volume), 0, "a coat under Mask All was counted");
    volume.add_layer("Coat", super::layers::Blend::Normal).expect("room");
    let laid: Vec<BrickCoord> = volume.paintable_bricks().collect();
    assert_eq!(
        volume.paint_growth(&PaintChange::Laid(laid)),
        0,
        "paint laid on an empty layer under Mask All was counted"
    );
}

/// What each ask of the memory ceiling costs before a write (issue 557):
/// the press's census, a coat's, an empty layer's, a whole-surface Fill's
/// and a coat's under Mask All, on the ball a new document opens with at
/// three voxel sizes. An instrument, cited by `docs/PERFORMANCE.md`;
/// `cargo test --release -p hani-core --lib what_the_ceiling_asks_cost --
/// --ignored --nocapture`.
#[test]
#[ignore = "an instrument: docs/PERFORMANCE.md, issue 557"]
fn what_the_ceiling_asks_cost() {
    fn each(mut f: impl FnMut()) -> (f64, u32) {
        let start = web_time::Instant::now();
        let mut n = 0;
        while start.elapsed().as_millis() < 500 {
            f();
            n += 1;
        }
        (start.elapsed().as_secs_f64() * 1000.0 / f64::from(n), n)
    }
    for voxel in [0.25_f32, 0.125, 0.0625] {
        let mut volume = crate::volume::Volume::new(voxel);
        volume.seed_sphere(Vec3::ZERO, 30.0);
        volume.base_coat([200, 20, 20]);
        volume.add_layer("Two", super::layers::Blend::Normal).expect("room");
        let doc = crate::body::Document::from_volume(volume);
        let paintable: Vec<BrickCoord> = doc.active_volume().paintable_bricks().collect();
        // A Fill over the whole surface: one brick for each voxel it
        // reaches, about 128 a brick (8 by 8 by a band of 2).
        let reached: Vec<BrickCoord> =
            paintable.iter().flat_map(|coord| std::iter::repeat_n(*coord, 128)).collect();
        let guard = doc.growth_guard(0, crate::project::MAX_DOCUMENT_BYTES);
        let (press, n0) = each(|| {
            std::hint::black_box(
                doc.growth_guard(0, crate::project::MAX_DOCUMENT_BYTES).already_past(),
            );
        });
        let (coat, n1) = each(|| {
            let bricks: Vec<BrickCoord> = doc.active_volume().paintable_bricks().collect();
            let growth = doc.active_volume().paint_growth(&PaintChange::Laid(bricks));
            std::hint::black_box(
                doc.growth_guard(0, crate::project::MAX_DOCUMENT_BYTES).past_the_ceiling(growth),
            );
        });
        let meta = doc.active_volume().layers().metas()[0].clone();
        let (layer, n2) = each(|| {
            let change = PaintChange::Added { metas: vec![meta.clone()], laid: Vec::new() };
            std::hint::black_box(guard.past_the_ceiling(doc.active_volume().paint_growth(&change)));
        });
        let (fill, n3) = each(|| {
            let growth = doc.active_volume().paint_growth(&PaintChange::Laid(reached.clone()));
            std::hint::black_box(guard.past_the_ceiling(growth));
        });
        let mut masked = crate::volume::Volume::new(voxel);
        masked.seed_sphere(Vec3::ZERO, 30.0);
        masked.base_coat([200, 20, 20]);
        masked.mask_mut_unrecorded().set_inverted(true);
        let (masked_coat, n4) = each(|| {
            let bricks: Vec<BrickCoord> = masked.paintable_bricks().collect();
            std::hint::black_box(masked.paint_growth(&PaintChange::Laid(bricks)));
        });
        println!("voxel {voxel}: coat under Mask All {masked_coat:.3} ms ({n4})");
        // What the sponge's coat is asked against what it lays, and what
        // laying it costs beside a base coat's: to say which bricks the
        // sponge lays before it is laid is to run its catch over every
        // paintable voxel of its two speckled layers.
        let mut bare = crate::volume::Volume::new(voxel);
        bare.seed_sphere(Vec3::ZERO, 30.0);
        bare.base_coat([200, 20, 20]);
        let laid: Vec<BrickCoord> = bare.paintable_bricks().collect();
        let three = vec![LayerMeta::plain(0, "Sponge"); 3];
        let asked = bare.paint_growth(&PaintChange::Added { metas: three, laid });
        let lay = |coat: &dyn Fn(&mut Volume)| {
            let mut copy = crate::body::Document::from_volume(bare.duplicated(glam::IVec3::ZERO));
            let before = crate::project::charged(&copy);
            let start = web_time::Instant::now();
            coat(copy.active_volume_mut());
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            (ms, crate::project::charged(&copy) - before)
        };
        let (sponge_ms, sponge) = lay(&|volume| {
            volume.spongechop(&super::coats::Spongechop::default());
        });
        let (base_ms, _) = lay(&|volume| {
            volume.base_coat([20, 200, 20]);
        });
        println!(
            "voxel {voxel}: spongechop asked {asked} B, laid {sponge} B, early by {:.1}%; \
             spongechop {sponge_ms:.1} ms, base coat {base_ms:.1} ms",
            (asked as f64 / sponge as f64 - 1.0) * 100.0
        );
        println!(
            "voxel {voxel}: {} bricks, {} paintable, two layers, {} B: press {press:.3} ms ({n0}), \
             coat {coat:.3} ms ({n1}), empty layer {layer:.3} ms ({n2}), whole-surface fill \
             ({} bricks named) {fill:.3} ms ({n3})",
            doc.active_volume().brick_coords().count(),
            paintable.len(),
            crate::project::charged(&doc),
            reached.len(),
        );
    }
}
