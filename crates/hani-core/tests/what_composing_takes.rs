// SPDX-License-Identifier: AGPL-3.0-only

//! What putting a stack of layers together leaves in the memory, its picture,
//! its finish and the relief its washes pool by, against what the document is
//! charged for it before it is made (issue 557); and what a copy of it to be
//! written on another thread keeps besides (issue 679).
//!
//! Counted at the allocator. One test, in a binary of its own, since the
//! allocator is the whole process's.

mod counting;

use counting::counted;
use glam::Vec3;
use hani_core::Volume;
use hani_core::paint::Finish;
use hani_core::paint::layers::{Blend, LayerMeta};
use hani_core::project::charged_body;

const RADIUS: f32 = 6.0;

/// One layer over the last: its blend, whether it is metal, and its paint.
type Over = (Blend, bool, [u8; 4]);

const COLOUR: Over = (Blend::Multiply, false, [150, 120, 90, 120]);
const METAL: Over = (Blend::Normal, true, [200, 160, 40, 255]);
const WASH: Over = (Blend::Wash, false, [40, 30, 20, 255]);
const CONTRAST: Over = (Blend::Contrast, false, [90, 30, 20, 200]);

fn ball() -> Volume {
    let mut volume = Volume::new(0.1);
    volume.seed_sphere(Vec3::ZERO, RADIUS);
    // The reach at which a relief keeps the most (`docs/PERFORMANCE.md`).
    volume.set_pooling_reach(0.5);
    volume
}

fn lay(volume: &mut Volume, paint: [u8; 4]) {
    let reach = Vec3::splat(RADIUS + 1.0);
    let (lo, hi) = volume.voxel_bounds(-reach, reach);
    volume.edit_paint(lo, hi, |_, _, _, _| paint);
}

#[test]
fn a_stack_put_together_keeps_no_more_than_it_is_charged() {
    let varnish: Over = (Blend::Varnish, false, [Finish::Gloss.code(), 0, 0, 255]);
    let stacks: [(&str, &[Over]); 5] = [
        ("colour", &[COLOUR]),
        ("varnish", &[varnish]),
        ("metal", &[METAL]),
        ("a wash", &[WASH]),
        ("all of them", &[METAL, COLOUR, WASH, CONTRAST, varnish]),
    ];
    let mut dirty = Vec::with_capacity(1 << 16);
    for (what, over) in stacks {
        let mut volume = ball();
        volume.take_dirty(&mut dirty);
        let ((), laid) = counted(|| {
            lay(&mut volume, [230, 225, 215, 255]);
            for &(blend, metal, paint) in over {
                volume.add_layer("Over", blend).expect("room for a layer");
                let at = volume.layers().active();
                let meta = volume.layers().metas()[at].clone();
                volume.set_layer_meta(at, LayerMeta { metal, ..meta });
                lay(&mut volume, paint);
            }
        });
        let charge = charged_body(&volume).paint;
        let ((), took) = counted(|| volume.take_dirty(&mut dirty));
        assert!(!dirty.is_empty(), "{what}: nothing was put together");
        // The layers are held already: what is left of the charge is what
        // putting them together may keep.
        let left = charge.saturating_sub(laid.kept);
        println!(
            "{what}: {charge} charged, {} of it laid; {} kept of the {left} left, and {} at most",
            laid.kept, took.kept, took.most
        );
        assert!(took.kept as f64 <= left as f64 * 1.01, "{what}: {} kept of {left}", took.kept);

        // A copy to be written on another thread is made in the press, is held
        // until the work is done, and is counted nowhere: it is handles alone.
        let (copy, copied) = counted(|| volume.to_write_aside());
        println!("{what}: a copy to write keeps {}, {} at most", copied.kept, copied.most);
        assert!(copied.most * 20 < took.kept, "{what}: a copy keeps {}", copied.kept);
        drop(copy);
    }
}
