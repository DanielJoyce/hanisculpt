// SPDX-License-Identifier: AGPL-3.0-only

//! What a brush can do, each thing by itself and at its full amount: the
//! [`Actions`] every brush on the field is made of. A stamp of each, on a body
//! with no paint, so that it is the action that is measured and not what the
//! paint costs.

use super::samples::{Coat, Shape, VOXEL, sample};
use super::{Case, RADII};
use crate::brush::BrushScratch;
use crate::brush::compound::{Actions, Compound, Profile, Side};
use crate::pattern::Pattern;

/// A brush of these amounts alone, `voxels` in radius.
pub(super) fn brush(actions: Actions, voxels: f32) -> Compound {
    Compound {
        actions,
        radius: voxels * VOXEL,
        strength: 0.5,
        profile: Profile::default(),
        pattern: Pattern::default(),
    }
}

pub(super) fn cases() -> Vec<Case> {
    let nothing = Actions::default();
    let actions = [
        ("push", Actions::DRAW),
        ("inflate", Actions::INFLATE),
        ("pinch", Actions::PINCH),
        ("gather", Actions::GATHER),
        ("smooth", Actions::SMOOTH),
        ("level", Actions::FLATTEN),
        ("fill", Actions { level: 1.0, side: Side::Fill, ..nothing }),
        ("cut", Actions { level: 1.0, side: Side::Cut, ..nothing }),
    ];
    let mut cases = Vec::new();
    for (name, actions) in actions {
        for voxels in RADII {
            let brush = brush(actions, voxels);
            cases.push(Case::new(
                format!("action/{name}/bumpy/{voxels}"),
                move || {
                    let mut volume = sample(Shape::Bumpy, Coat::Bare);
                    volume.begin_stroke();
                    (volume, BrushScratch::new())
                },
                move |(volume, scratch)| {
                    brush.apply(volume, &Shape::Bumpy.stamp(0.0), None, scratch);
                    // A stamp of Smooth may be kept back for the next.
                    scratch.settle(volume);
                    volume.take_dirty(&mut Vec::new());
                },
            ));
        }
    }
    cases
}
