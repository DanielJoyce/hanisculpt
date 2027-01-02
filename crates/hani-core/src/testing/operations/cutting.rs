// SPDX-License-Identifier: AGPL-3.0-only

//! A body cut and taken apart, each in one go as the application has it done
//! on a thread of its own: the cut and its crumbs, the pieces looked for, and
//! each of the four ways one body becomes two. And a ring fitted to what it is
//! round, which is done as it is dragged.

use std::f32::consts::TAU;
use std::sync::OnceLock;

use glam::{Vec2, Vec3};

use super::samples::{Coat, Shape, VOXEL, sample};
use super::{Case, RADII};
use crate::apart::{Division, TakingApart};
use crate::body::Document;
use crate::clip::ClipPlane;
use crate::part::KeySpec;
use crate::progress::{Progress, Stretch};
use crate::sever::Disc;
use crate::split::SplitPlan;
use crate::sweep::{Cutter, Frame, Projection, Side, Sweep};
use crate::volume::Volume;

fn document(shape: Shape) -> Document {
    Document::from_volume(sample(shape, Coat::Bare))
}

/// A plane through the middle, square to no axis, so that the cut has steps.
fn slant() -> ClipPlane {
    ClipPlane::new(Vec3::ZERO, Vec3::new(1.0, 0.4, 0.2)).expect("a plane")
}

/// A wavy line drawn round the middle of the block by an eye over it, or swept
/// straight down through it, whose distances are another loop.
fn outline(voxels: f32, projection: Projection) -> Cutter {
    let far = 60.0;
    let eye = Shape::Bumpy.stamp(0.0).centre + Vec3::Y * far;
    // What the eye sees is by the millimetre of depth.
    let depth = if projection == Projection::FromEye { far } else { 1.0 };
    let points: Vec<Vec2> = (0..64)
        .map(|at| {
            let turn = at as f32 / 64.0 * TAU;
            Vec2::from_angle(turn) * (voxels * VOXEL / depth) * (1.0 + 0.15 * (5.0 * turn).sin())
        })
        .collect();
    let frame = Frame::new(eye, [Vec3::X, Vec3::Z, Vec3::NEG_Y]).expect("a frame");
    let sweep = Sweep::new(&points, frame, projection, Side::Inside, None);
    Cutter::Sweep(sweep.expect("an outline with an inside"))
}

fn cut(name: String, cutter: Cutter) -> Case {
    Case::new(
        name,
        || document(Shape::Bumpy),
        move |doc| {
            let outcome = doc.clip_cutters(std::slice::from_ref(&cutter), &[true]);
            assert!(outcome.entry.is_some(), "the cut took nothing");
            doc.take_dirty(&mut Vec::new());
        },
    )
}

/// The block with a gap across it, two pieces in one body.
fn in_two() -> Document {
    static KEPT: OnceLock<Volume> = OnceLock::new();
    let kept = KEPT.get_or_init(|| {
        let mut doc = document(Shape::Bumpy);
        let side = |normal: Vec3| ClipPlane::new(normal * -2.0, normal).expect("a plane");
        doc.clip_cutters(&[Cutter::Planes(vec![side(Vec3::X), side(Vec3::NEG_X)])], &[true]);
        let mut volume = doc.active_volume().duplicated_to_go_on(true);
        volume.take_dirty(&mut Vec::new());
        volume
    });
    Document::from_volume(kept.duplicated_to_go_on(true))
}

fn pieces(doc: &Document) -> SplitPlan {
    let plan = doc.split_plan(doc.active()).expect("a body");
    assert!(!plan.is_one_piece(), "the gap does not go through");
    plan
}

/// The body in hand made two, from its copy to the two in its place.
fn divide(doc: &mut Document, by: impl FnOnce(TakingApart, Stretch<'_>) -> Option<Division>) {
    let taking = doc.taking_apart(doc.active()).expect("a body");
    let parts = by(taking, Progress::default().whole()).expect("nobody stopped it");
    let apart = doc.take_apart(parts.expect("it divides")).expect("room for two");
    assert_eq!(apart.bodies.len(), 2);
}

/// A ring round the cap of the ball that is `voxels` in radius, drawn a little
/// wide of it.
fn ring(volume: &Volume, voxels: f32) -> Disc {
    let (low, high) = volume.surface_bounds().expect("a surface");
    let (ball, cap) = ((high.y - low.y) * 0.5, voxels * VOXEL);
    Disc::round(Vec3::Y * (ball * ball - cap * cap).sqrt(), Vec3::Y, cap * 1.2)
}

pub(super) fn cases() -> Vec<Case> {
    let whole = |what: &str| format!("cut/{what}/bumpy/whole");
    let size = RADII[1];
    vec![
        cut(whole("plane"), Cutter::Planes(vec![slant()])),
        cut(format!("cut/outline/bumpy/{size}"), outline(size, Projection::FromEye)),
        cut(format!("cut/outline-swept/bumpy/{size}"), outline(size, Projection::Swept)),
        Case::new(whole("find-pieces"), in_two, |doc| drop(pieces(doc))),
        Case::new(
            whole("split-pieces"),
            || {
                let doc = in_two();
                let plan = pieces(&doc);
                (doc, plan)
            },
            |(doc, plan)| divide(doc, |taking, telling| taking.by_plan(plan, telling)),
        ),
        Case::new(
            whole("split-plane"),
            || {
                let doc = document(Shape::Bumpy);
                let plan = doc.active_volume().part_plan(slant(), KeySpec::peg());
                assert!(!plan.keys.is_empty(), "no room for a key");
                (doc, plan)
            },
            |(doc, plan)| divide(doc, |taking, telling| taking.by_plane(plan, telling)),
        ),
        Case::new(
            whole("split-mask"),
            || {
                let mut doc = document(Shape::Bumpy);
                let volume = doc.active_volume_mut();
                let mask = volume.cutter_mask(&[slant()], 0.0);
                volume.replace_mask(mask);
                doc
            },
            |doc| divide(doc, TakingApart::by_mask),
        ),
        Case::new(
            format!("cut/split-ring/ball/{size}"),
            move || {
                let doc = document(Shape::Ball);
                let volume = doc.active_volume();
                let disc = volume.fit_to_islands(&ring(volume, size)).expect("the cap is cut");
                (doc, disc)
            },
            |(doc, disc)| divide(doc, |taking, telling| taking.by_disc(disc, &[], telling)),
        ),
        Case::new(
            format!("cut/fit-ring/ball/{size}"),
            move || {
                let volume = sample(Shape::Ball, Coat::Bare);
                let ring = ring(&volume, size);
                (volume, ring)
            },
            |(volume, ring)| {
                assert!(volume.fit_to_islands(ring).is_some(), "the ring is round nothing");
            },
        ),
    ]
}
