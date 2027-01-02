// SPDX-License-Identifier: AGPL-3.0-only

//! What a stack of paint costs a brush that changes the shape under it, a step
//! at a time: its paint carried onto the new surface, the shape read for its
//! films, and its layers put together. On the bumpy block, in whose hollows
//! the films pool.

use glam::{IVec3, Vec3};

use super::actions::brush;
use super::samples::{Coat, Shape, VOXEL, sample};
use super::{Case, RADII};
use crate::brick::BrickCoord;
use crate::brush::BrushScratch;
use crate::brush::compound::Actions;
use crate::paint::Finish;
use crate::paint::layers::LayerMeta;
use crate::paint::occlusion::{POOLING, POOLING_REACH};
use crate::surface::FOOT_REACH;
use crate::volume::Volume;

/// The corners of the box round a stamp of `voxels` in radius, millimetres:
/// where the application carries paint after it (`app/paint_carry.rs`).
fn round(voxels: f32) -> (Vec3, Vec3) {
    let (at, reach) = (Shape::Bumpy.stamp(0.0).centre, Vec3::splat(voxels * VOXEL));
    (at - reach, at + reach)
}

/// A body with a stroke of Inflate open on it, one stamp in.
fn inflated(coat: Coat, voxels: f32) -> Volume {
    let mut volume = sample(Shape::Bumpy, coat);
    let mut scratch = BrushScratch::new();
    volume.begin_stroke();
    brush(Actions::INFLATE, voxels).apply(
        &mut volume,
        &Shape::Bumpy.stamp(0.0),
        None,
        &mut scratch,
    );
    scratch.settle(&mut volume);
    volume
}

fn carry(volume: &mut Volume, voxels: f32) {
    let (low, high) = round(voxels);
    let (lo, hi) = volume.voxel_bounds(low, high);
    let carried = volume.carry_paint_onto_new_surface(lo, hi);
    assert!(carried > 0, "the stamp made no surface to carry paint onto");
}

/// What is drawn of the stack, put together wherever it is marked. There is no
/// door to that alone: it is how the marks are taken.
fn put_together(volume: &mut Volume) {
    volume.take_dirty(&mut Vec::new());
}

pub(super) fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for coat in [Coat::Painted, Coat::Layered] {
        // The largest with a stack alone: that is what was slow (issue 934).
        let sizes = if coat == Coat::Layered { &RADII[..] } else { &RADII[..2] };
        for &voxels in sizes {
            cases.push(Case::new(
                format!("stack/carry/{}/{voxels}", coat.name()),
                move || inflated(coat, voxels),
                move |volume| carry(volume, voxels),
            ));
        }
    }
    for voxels in [RADII[0], RADII[1]] {
        // From nothing, on a body that no film has had read yet.
        cases.push(Case::new(
            format!("stack/shape/bare/{voxels}"),
            || sample(Shape::Bumpy, Coat::Bare),
            move |volume| {
                let (low, high) = round(voxels);
                drop(volume.relief_near(POOLING_REACH, low, high));
            },
        ));
        cases.push(Case::new(
            format!("stack/together/layered/{voxels}"),
            move || {
                let mut volume = inflated(Coat::Layered, voxels);
                carry(&mut volume, voxels);
                volume
            },
            put_together,
        ));
    }
    cases.push(Case::new(
        "stack/together/layered/brick",
        || {
            let mut volume = sample(Shape::Bumpy, Coat::Layered);
            let top = (Shape::Bumpy.stamp(0.0).centre / VOXEL).as_ivec3();
            let brick = BrickCoord::containing(top);
            // As far in as the paint round a change is put together again, so
            // that it is this brick from side to side and none beside it.
            let inset = IVec3::splat(FOOT_REACH);
            let (lo, hi) = (brick.origin() + inset, brick.max_voxel() - inset);
            volume.edit_paint(lo, hi, |_, _, _, _| [90, 30, 40, 200]);
            volume
        },
        put_together,
    ));
    // A metal and a varnish over it: the finish is put together beside the
    // colour, which no other stack here has.
    cases.push(Case::new(
        "stack/together/finished/whole",
        || {
            let mut volume = sample(Shape::Bumpy, Coat::Painted);
            let painted = volume.layers().active();
            let meta = volume.layers().metas()[painted].clone();
            volume.set_layer_meta(painted, LayerMeta { metal: true, ..meta });
            assert!(volume.varnish_coat(Finish::Gloss), "no room for a varnish");
            put_together(&mut volume);
            volume.restack();
            volume
        },
        put_together,
    ));
    // What a stroke leaves for its end: the shape under it read again, and every
    // film near it put together as it will stay.
    cases.push(Case::new(
        format!("stack/after/layered/{}", RADII[1]),
        || {
            let mut volume = inflated(Coat::Layered, RADII[1]);
            carry(&mut volume, RADII[1]);
            put_together(&mut volume);
            volume
        },
        |volume| {
            assert!(volume.end_stroke().is_some(), "the stroke changed nothing");
            put_together(volume);
        },
    ));
    // A step of each slider, over the whole body as it is in the application.
    let layered = || sample(Shape::Bumpy, Coat::Layered);
    cases.push(Case::new("stack/pooling/layered/whole", layered, |volume| {
        volume.set_pooling(POOLING / 2.0);
        put_together(volume);
    }));
    cases.push(Case::new("stack/reach/layered/whole", layered, |volume| {
        // To a larger ball, which a coarser lattice reads: a smaller step up
        // takes the same road and four times as long.
        volume.set_pooling_reach(POOLING_REACH * 2.0);
        put_together(volume);
    }));
    cases
}
