// SPDX-License-Identifier: AGPL-3.0-only

//! What a stamp on the shape goes through whatever its brush does, each step
//! by itself: choosing the bricks, the copy it reads from, the write, the
//! stroke's record, that record put back, and the meshes.
//!
//! The write is a later stamp's, whose bricks the stroke has copied already:
//! what a first one costs beside it is in `step/record`.

use glam::{IVec3, Vec3};

use super::samples::{Coat, Shape, VOXEL, sample};
use super::{Case, RADII, actions};
use crate::body::Document;
use crate::brick::{INSIDE, OUTSIDE};
use crate::brush::compound::Actions;
use crate::brush::{Brush, BrushKind, BrushScratch, Stamp, Symmetry};
use crate::mask_stroke::{MaskOp, MaskStroke};
use crate::mesh::BrickMesh;
use crate::region::FieldRegion;
use crate::undo::{Entry, History};
use crate::volume::{BrickPreview, BrickVerdict, Planned, Settled, Volume};

/// Most strokes, and a large brush. The third of [`RADII`] is for what grows
/// with the brush's box and not with the surface in it.
const USUAL: [f32; 2] = [RADII[0], RADII[1]];

/// How far past a voxel the edit is said to read: a voxel each way, the least
/// that a brush which reads its neighbours does.
const READS: i32 = 1;

/// A stamp with no brush in it: its ball, and nothing worked out for a voxel.
#[derive(Clone, Copy)]
struct Bare {
    centre: Vec3,
    radius: f32,
}

impl Bare {
    fn of(voxels: f32) -> Self {
        Self { centre: Shape::Bumpy.stamp(0.0).centre, radius: voxels * VOXEL }
    }

    fn bounds(self, volume: &Volume) -> (IVec3, IVec3) {
        let extent = Vec3::splat(self.radius);
        volume.voxel_bounds(self.centre - extent, self.centre + extent)
    }

    /// What a brush that leaves both ends of the band alone says of a brick.
    /// The brushes' own is `brush/skip.rs`, which is theirs alone to ask.
    fn verdict(self, brick: &BrickPreview) -> BrickVerdict {
        let (lo, hi) = (brick.lo.as_vec3() * VOXEL, brick.hi.as_vec3() * VOXEL);
        if self.centre.clamp(lo, hi).distance(self.centre) >= self.radius + VOXEL {
            return BrickVerdict::Skip;
        }
        match brick.uniform {
            Some(INSIDE | OUTSIDE) => BrickVerdict::OnlyNearDifferentNeighbours,
            _ => BrickVerdict::Whole,
        }
    }

    fn planned(self, volume: &mut Volume) -> Planned {
        let (lo, hi) = self.bounds(volume);
        volume.plan_edit(lo, hi, READS, true, |brick| self.verdict(brick))
    }

    /// The surface out by a tenth of a voxel, and no more worked out than that.
    fn write(self, volume: &mut Volume) {
        let (lo, hi) = self.bounds(volume);
        volume.edit_voxels_where(
            lo,
            hi,
            READS,
            true,
            Settled::ends(true, true).inside_ball(self.centre, self.radius),
            |brick| self.verdict(brick),
            |_, _, value, free| match value {
                INSIDE | OUTSIDE => value,
                _ => value - 0.1 * free,
            },
        );
    }

    /// A body in the middle of a stroke that has been here once, so that every
    /// brick is the stroke's own and the working space is made.
    fn begun(self, mut volume: Volume) -> Volume {
        volume.begin_stroke();
        self.write(&mut volume);
        volume.take_dirty(&mut Vec::new());
        volume
    }
}

fn bumpy() -> Volume {
    sample(Shape::Bumpy, Coat::Bare)
}

/// The sample under a mask that falls off across the whole of the stamp, so
/// that no brick of it is all free or all protected.
fn half_masked(voxels: f32) -> Volume {
    let mut volume = bumpy();
    let brush =
        Brush { kind: BrushKind::Draw, radius: voxels * VOXEL, strength: 0.5, ..Brush::default() };
    let stamp: Stamp = Shape::Bumpy.stamp(0.0);
    MaskStroke::new(MaskOp::Raise).stamp(
        &brush,
        &mut volume,
        &stamp,
        Symmetry::default(),
        Vec3::ZERO,
        &mut BrushScratch::new(),
    );
    volume
}

/// A document whose body has had one stamp of Draw, with the stroke's entry in
/// its history and its bricks still to be meshed.
fn stroked(voxels: f32) -> (Document, History) {
    let mut volume = bumpy();
    volume.begin_stroke();
    actions::brush(Actions::DRAW, voxels).apply(
        &mut volume,
        &Shape::Bumpy.stamp(0.0),
        None,
        &mut BrushScratch::new(),
    );
    let edit = volume.end_stroke().expect("a stamp of Draw changes the body");
    let doc = Document::from_volume(volume);
    let mut history = History::default();
    history.push(Entry::stroke(doc.active(), edit));
    (doc, history)
}

pub(super) fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for voxels in RADII {
        let stamp = Bare::of(voxels);
        cases.push(Case::new(
            format!("step/copy/bumpy/{voxels}"),
            move || {
                let mut volume = stamp.begun(bumpy());
                let planned = stamp.planned(&mut volume);
                (volume, planned, FieldRegion::new())
            },
            move |(volume, planned, region)| {
                let (lo, hi) = stamp.bounds(volume);
                volume.snapshot_for(planned, lo, hi, READS, region);
            },
        ));
        cases.push(Case::new(
            format!("step/write/bumpy/{voxels}"),
            move || stamp.begun(bumpy()),
            move |volume| {
                stamp.write(volume);
                volume.take_dirty(&mut Vec::new());
            },
        ));
    }
    for voxels in USUAL {
        let stamp = Bare::of(voxels);
        cases.push(Case::new(
            format!("step/choose/bumpy/{voxels}"),
            move || (stamp.begun(bumpy()), None),
            move |(volume, planned)| *planned = Some(stamp.planned(volume)),
        ));
        cases.push(Case::new(
            format!("step/write_masked/bumpy/{voxels}"),
            move || stamp.begun(half_masked(voxels)),
            move |volume| {
                stamp.write(volume);
                volume.take_dirty(&mut Vec::new());
            },
        ));
        cases.push(Case::new(
            format!("step/record/bumpy/{voxels}"),
            move || (bumpy(), None),
            move |(volume, edit)| {
                volume.begin_stroke();
                stamp.write(volume);
                *edit = volume.end_stroke();
                volume.take_dirty(&mut Vec::new());
            },
        ));
        cases.push(Case::new(
            format!("step/undo/bumpy/{voxels}"),
            move || {
                let (mut doc, history) = stroked(voxels);
                doc.take_dirty(&mut Vec::new());
                (doc, history)
            },
            |(doc, history)| {
                history.undo(doc);
                doc.take_dirty(&mut Vec::new());
            },
        ));
        cases.push(Case::new(
            format!("step/mesh/bumpy/{voxels}"),
            move || {
                let (mut doc, _) = stroked(voxels);
                let mut marked = Vec::new();
                doc.take_dirty(&mut marked);
                let mut meshes: Vec<BrickMesh> = Vec::new();
                meshes.resize_with(marked.len(), BrickMesh::default);
                // Once, for the room in them: the application keeps its own.
                doc.mesh_dirty(&marked, &mut meshes);
                meshes.iter_mut().for_each(BrickMesh::clear);
                (doc, marked, meshes)
            },
            |(doc, marked, meshes)| {
                doc.mesh_dirty(marked, meshes);
                assert!(meshes.iter().any(|mesh| !mesh.indices.is_empty()), "no surface is meshed");
            },
        ));
    }
    cases
}
