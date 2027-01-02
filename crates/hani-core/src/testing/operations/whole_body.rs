// SPDX-License-Identifier: AGPL-3.0-only

//! What is done to a whole body, and its copies.
//!
//! One size each, as a body has no brush. Most of these visit every voxel near
//! the surface several times, so they are done to the ball at four times the
//! voxel, 34 voxels in radius. What is quick is done to the block.
//! What rebuilds a body takes its paint along in a loop of its own, so the
//! turn is here with paint and without.

use std::sync::OnceLock;

use glam::{Quat, Vec2, Vec3};

use super::Case;
use super::samples::{Coat, Shape, VOXEL, sample};
use crate::deform::{Axis, DeformKind, Deformation};
use crate::form::level_for;
use crate::paint::coats::Spongechop;
use crate::paint::stroke::Pigment;
use crate::pyramid::FormPyramid;
use crate::revolve::{Revolve, revolve};
use crate::similarity::Similarity;
use crate::volume::Volume;

/// Millimetres a voxel of the small ball. What the application gives in
/// millimetres is as many voxels here as there.
const COARSE: f32 = 4.0 * VOXEL;

/// The small ball, its voxels shared with the one that is kept.
fn small(coat: Coat) -> Volume {
    static KEPT: [OnceLock<Volume>; 3] = [const { OnceLock::new() }; 3];
    let kept = KEPT[coat as usize].get_or_init(|| {
        let mut ball = sample(Shape::Ball, coat).resampled(COARSE);
        ball.redistance();
        ball.finish_films();
        ball.take_dirty(&mut Vec::new());
        ball
    });
    kept.to_write_aside()
}

/// A body and what is made of it.
struct Made<T> {
    of: Volume,
    made: Option<T>,
}

/// A case that reads a body and makes something of it, which is kept until the
/// clock has stopped.
fn made<T: Send + 'static>(
    what: &str,
    coat: Coat,
    make: impl Fn(&Volume) -> T + Send + Sync + 'static,
) -> Case {
    Case::new(
        format!("body/{what}/ball/{}", coat.name()),
        move || Made { of: small(coat), made: None },
        move |body| body.made = Some(make(&body.of)),
    )
}

/// A turn that is on no axis, so that every voxel is read from between others.
fn leaning() -> Similarity {
    Similarity::about(Vec3::ZERO, Quat::from_rotation_y(0.3), Vec3::ONE, Vec3::ZERO)
}

/// The form without detail finer than the application's 2 mm.
fn form(of: &Volume) -> FormPyramid {
    FormPyramid::build(of, level_for(VOXEL, 2.0) + 1)
}

fn bulk() -> Case {
    Case::new(
        "body/bulk/ball/bare",
        || {
            let body = small(Coat::Bare);
            let form = form(&body);
            (body, form, None)
        },
        |(body, form, bulked)| {
            let level = form.level_count() - 1;
            *bulked = Some(body.bulked(form, level, 2.0 * COARSE).expect("a form to go by"));
        },
    )
}

/// Half the detail taken off, which smooths the form again to see how far that
/// moves it (`form.rs`).
fn gain() -> Case {
    Case::new(
        "body/gain/ball/bare",
        || {
            let body = small(Coat::Bare);
            let form = form(&body);
            (body, form, None)
        },
        |(body, form, flatter)| {
            let level = form.level_count() - 1;
            *flatter = Some(body.with_detail_gain(form, level, 0.5).expect("a form to go by"));
        },
    )
}

/// The distances put right after a turn, which leaves them wrong at the edge
/// of the band.
fn redistance() -> Case {
    static TURNED: OnceLock<Volume> = OnceLock::new();
    Case::new(
        "body/redistance/ball/bare",
        || {
            TURNED
                .get_or_init(|| {
                    let mut turned = small(Coat::Bare).warped(leaning());
                    turned.take_dirty(&mut Vec::new());
                    turned
                })
                .to_write_aside()
        },
        |body| {
            body.redistance().expect("a turned body is to be put right");
            body.take_dirty(&mut Vec::new());
        },
    )
}

fn smooth() -> Case {
    Case::new(
        "body/smooth/ball/bare",
        || (small(Coat::Bare), None),
        |(body, smoothed)| {
            *smoothed = Some(body.smooth_all_over(0.5));
            body.take_dirty(&mut Vec::new());
        },
    )
}

/// A vase of 64 points, about 22 mm across and 24 tall.
fn vase() -> Case {
    let profile = (0..64)
        .map(|step| {
            let along = -12.0 + 24.0 * step as f32 / 63.0;
            Vec2::new(8.0 + 3.0 * (along * 0.4).sin(), along)
        })
        .collect();
    let how = Revolve { origin: Vec3::ZERO, axis: Vec3::Y, profile, closed: false };
    Case::new(
        "body/revolve/vase",
        || None,
        move |spun| *spun = Some(revolve(VOXEL, &how).expect("a vase")),
    )
}

fn coat() -> Case {
    Case::new(
        "body/coat/bumpy/painted",
        || {
            let mut body = sample(Shape::Bumpy, Coat::Painted);
            body.begin_stroke();
            body
        },
        |body| {
            body.coat(Pigment { colour: [200, 30, 20], opacity: 0.8, ..Pigment::PLAIN });
            body.take_dirty(&mut Vec::new());
        },
    )
}

/// A coat laid by the shape: the whole of it read, and a layer each for the
/// dark, the middle and the light.
fn spongechop() -> Case {
    Case::new(
        "body/spongechop/ball/bare",
        || small(Coat::Bare),
        |body| {
            assert!(body.spongechop(&Spongechop::default()), "no room for its layers");
            body.take_dirty(&mut Vec::new());
        },
    )
}

/// A copy to be written beside the body: no voxel of it is copied.
fn copy() -> Case {
    Case::new(
        "body/copy/bumpy/layered",
        || (sample(Shape::Bumpy, Coat::Layered), None),
        |(body, copy)| *copy = Some(body.to_write_aside()),
    )
}

/// Every voxel near the surface of a copy moved a little, and so every brick
/// that is held in full parted from the body it was copied from.
fn first_write() -> Case {
    Case::new(
        "body/first_write/bumpy/bare",
        || sample(Shape::Bumpy, Coat::Bare),
        |body| {
            let (low, high) = body.world_bounds().expect("a body");
            body.edit_box(low, high, |_, was| if was.abs() < 2.0 { was - 0.01 } else { was });
            body.take_dirty(&mut Vec::new());
        },
    )
}

pub(super) fn cases() -> Vec<Case> {
    let bare = Coat::Bare;
    let twist = Deformation { kind: DeformKind::Twist, axis: Axis::Y, amount: 45.0 };
    vec![
        made("finer", bare, |body| body.resampled(COARSE * 0.8)),
        made("coarser", bare, |body| body.resampled(COARSE * 2.0)),
        made("turn", bare, |body| body.warped(leaning())),
        made("turn", Coat::Painted, |body| body.warped(leaning())),
        made("deform", bare, move |body| body.deformed(twist).expect("a twisted body")),
        redistance(),
        made("form", bare, form),
        bulk(),
        gain(),
        smooth(),
        made("shell", bare, |body| body.shelled(6.0 * COARSE).expect("a shell")),
        vase(),
        coat(),
        spongechop(),
        copy(),
        first_write(),
    ]
}
