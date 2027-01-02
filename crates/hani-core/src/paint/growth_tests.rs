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
