// SPDX-License-Identifier: AGPL-3.0-only

//! What lays paint or mask: each loop by itself, as the first touch of a
//! stroke, on a body with one layer so that no stack is put together. And
//! what is asked or done of paint and mask beside a stroke.
//!
//! Erase and Lower walk as Lay and Raise do and end in other arithmetic, so
//! they are here at one size. What only reads, the preview and the growth, is
//! counted by nothing in `tally.rs` yet: it is timed, and says that it found
//! something.

use glam::{IVec3, Vec2, Vec3};

use super::samples::{Coat, Shape, VOXEL, sample};
use super::{Case, RADII};
use crate::brush::compound::Profile;
use crate::brush::{Brush, BrushKind, BrushScratch, MaskOp, Symmetry};
use crate::cut::sweep::{Cutter, Frame, Projection, Side, Sweep};
use crate::mask::MaskField;
use crate::mask::stroke::{MaskReach, MaskStroke};
use crate::paint::catch::{self, CatchScratch, Drybrush, Sponge};
use crate::paint::decal::{BuiltInPicture, Dab, DabPaint};
use crate::paint::growth::PaintChange;
use crate::paint::layers::{Blend, LayerMeta};
use crate::paint::spray::{Puff, Spray};
use crate::paint::stroke::{Catch, Lay, Mode, PaintStroke, Pigment, WaitingStamp};
use crate::volume::{RegionOp, Volume};

const SMALL: f32 = RADII[0];
const LARGE: f32 = RADII[1];

/// Another colour than the sample's, and not whole, so that every voxel under
/// it is mixed.
const RED: Pigment = Pigment { colour: [200, 30, 20], opacity: 0.8, ..Pigment::PLAIN };

fn brush(voxels: f32) -> Brush {
    Brush { kind: BrushKind::Paint, radius: voxels * VOXEL, strength: 0.5, ..Brush::default() }
}

/// The box round the top that a brush of `voxels` can reach any of.
fn round(shape: Shape, voxels: f32) -> (IVec3, IVec3) {
    let (at, reach) = (shape.stamp(0.0).centre / VOXEL, Vec3::splat(voxels * 1.5 + 4.0));
    ((at - reach).as_ivec3(), (at + reach).as_ivec3())
}

/// Which of two a voxel has, by turns six voxels wide: something to blend.
fn by_turns<T>(at: IVec3, one: T, other: T) -> T {
    if (at.x.div_euclid(6) + at.z.div_euclid(6)) % 2 == 0 { one } else { other }
}

/// A touch of the paint brush.
fn touch(name: &str, catch: Catch, mode: Mode, voxels: f32) -> Case {
    let next = WaitingStamp {
        brush: brush(voxels),
        stamp: Shape::Bumpy.stamp(0.0),
        lay: Lay { catch, seed: 1, ..Lay::loaded(Pigment { mode, ..RED }) },
        symmetry: Symmetry::OFF,
        centre: Vec3::ZERO,
    };
    Case::new(
        format!("paint/{name}/bumpy/{voxels}"),
        move || {
            let mut volume = sample(Shape::Bumpy, Coat::Painted);
            volume.begin_stroke();
            let stroke = PaintStroke::new();
            // The shape a dry brush and a sponge read, which is a step of its own.
            assert!(stroke.ready_to_lay(&volume, &next), "worked out here and now");
            (volume, stroke)
        },
        move |(volume, stroke)| {
            stroke.lay(volume, &next);
            volume.take_dirty(&mut Vec::new());
        },
    )
}

/// Smooth in Paint.
fn blend(voxels: f32) -> Case {
    let brush = brush(voxels);
    Case::new(
        format!("paint/blend/bumpy/{voxels}"),
        move || {
            let mut volume = sample(Shape::Bumpy, Coat::Painted);
            let (lo, hi) = round(Shape::Bumpy, voxels);
            volume.edit_paint(lo, hi, |at, _, was, _| by_turns(at, was, [60, 90, 160, 255]));
            volume.take_dirty(&mut Vec::new());
            volume.begin_stroke();
            (volume, PaintStroke::new())
        },
        move |(volume, stroke)| {
            let stamp = Shape::Bumpy.stamp(0.0);
            stroke.smooth_symmetric(volume, &brush, &stamp, Symmetry::OFF, Vec3::ZERO);
            volume.take_dirty(&mut Vec::new());
        },
    )
}

/// The airbrush, held still for a frame.
fn spray(voxels: f32) -> Case {
    let spray = Spray { pigment: RED, radius: voxels * VOXEL, overspray: false };
    Case::new(
        format!("paint/spray/bumpy/{voxels}"),
        || {
            let mut volume = sample(Shape::Bumpy, Coat::Painted);
            volume.begin_stroke();
            volume
        },
        move |volume| {
            let stamp = Shape::Bumpy.stamp(0.0);
            let puff =
                Puff { at: stamp.centre, direction: -stamp.normal, spread: 1.0, amount: 0.3 };
            volume.spray(&[puff], &spray, Symmetry::OFF, Vec3::ZERO);
            volume.take_dirty(&mut Vec::new());
        },
    )
}

/// A picture put down, as wide as a brush of `voxels`.
fn decal(voxels: f32) -> Case {
    Case::new(
        format!("paint/decal/bumpy/{voxels}"),
        || {
            let mut volume = sample(Shape::Bumpy, Coat::Painted);
            volume.begin_stroke();
            (volume, BuiltInPicture::Roundel.picture())
        },
        move |(volume, picture)| {
            let stamp = Shape::Bumpy.stamp(0.0);
            let dab = Dab {
                at: stamp.centre,
                along: -stamp.normal,
                right: Vec3::X,
                up: Vec3::NEG_Z,
                size: 2.0 * voxels * VOXEL,
                turn: 0.0,
                soft: 0.0,
                paint: DabPaint::OWN,
            };
            volume.dab(picture, &[dab], None);
            volume.take_dirty(&mut Vec::new());
        },
    )
}

/// A touch of the mask brush, of the side pressed, as it is set at first.
fn mask(op: MaskOp, shape: Shape, voxels: f32) -> Case {
    let (name, before): (_, fn(IVec3) -> u8) = match op {
        MaskOp::Raise => ("raise", |_| 0),
        MaskOp::Lower => ("lower", |_| 255),
        MaskOp::Blur => ("blur", |at| by_turns(at, 0, 255)),
    };
    let brush = brush(voxels);
    Case::new(
        format!("mask/{name}/{}/{voxels}", shape.name()),
        move || {
            let mut volume: Volume = sample(shape, Coat::Bare);
            let (lo, hi) = round(shape, voxels);
            volume.edit_mask(lo, hi, |at, _, _| before(at));
            volume.take_dirty(&mut Vec::new());
            volume.begin_stroke();
            (volume, MaskStroke::new(op).reaching(MaskReach::OneSide), BrushScratch::new())
        },
        move |(volume, stroke, scratch)| {
            let (stamp, profile) = (shape.stamp(0.0), Profile::of(brush.falloff));
            let off = Symmetry::OFF;
            stroke.stamp_shaped(&brush, profile, volume, &stamp, off, Vec3::ZERO, scratch);
            volume.take_dirty(&mut Vec::new());
        },
    )
}

/// What a dry brush held over the body is shown to catch, asked at each move of
/// the pointer: the sponge's is the same walk.
fn preview(voxels: f32) -> Case {
    let dry = Drybrush { catch: 0.9, ..Drybrush::default() };
    let brush = brush(voxels);
    Case::new(
        format!("paint/preview/bumpy/{voxels}"),
        move || {
            let volume = sample(Shape::Bumpy, Coat::Painted);
            let stamp = Shape::Bumpy.stamp(0.0);
            let (symmetry, centre) = (Symmetry::OFF, Vec3::ZERO);
            let dab = catch::Dab { brush, stamp, pigment: RED, symmetry, centre };
            let mut scratch = CatchScratch::new();
            // Once before, as a pointer that moves has: the shape is read.
            volume.drybrush_would_catch(&dab, dry, &mut scratch);
            (volume, dab, scratch)
        },
        move |(volume, dab, scratch)| {
            let caught = volume.drybrush_would_catch(dab, dry, scratch);
            assert!(!caught.is_empty(), "nothing is shown");
        },
    )
}

/// A stack made one layer, on the body with the least of it: all of it is put
/// together, whatever its shape.
fn flatten() -> Case {
    Case::new(
        "paint/flatten/plate/all",
        || sample(Shape::Plate, Coat::Layered),
        |volume| {
            volume.flatten_layers().expect("room for what is kept over it");
            volume.take_dirty(&mut Vec::new());
        },
    )
}

/// What a coat would add to the document, asked before it is laid.
fn growth() -> Case {
    Case::new(
        "paint/growth/bumpy/all",
        || sample(Shape::Bumpy, Coat::Layered),
        |volume| {
            let meta = LayerMeta { blend: Blend::Normal, ..LayerMeta::plain(0, "Coat") };
            let laid = volume.paintable_bricks().collect();
            let more = volume.paint_growth(&PaintChange::Added { metas: vec![meta], laid });
            assert!(more > 0, "a coat adds nothing");
        },
    )
}

/// A ring drawn from above, `voxels` in radius, and taken down through the
/// body: thirty-two points, as a curve is made of.
fn ring(voxels: f32) -> Cutter {
    let points: Vec<Vec2> = (0..32)
        .map(|at| Vec2::from_angle(at as f32 / 32.0 * std::f32::consts::TAU) * voxels * VOXEL)
        .collect();
    let frame = Frame::new(Vec3::ZERO, [Vec3::X, Vec3::Z, Vec3::NEG_Y]).expect("axes");
    let sweep = Sweep::new(&points, frame, Projection::Swept, Side::Inside, None);
    Cutter::Sweep(sweep.expect("a ring encloses something"))
}

fn inside(volume: &Volume, voxels: f32) -> MaskField {
    volume.cutters_mask(&[ring(voxels)], 2.0 * VOXEL)
}

/// A mask worked out from an outline.
fn outline(voxels: f32) -> Case {
    Case::new(
        format!("mask/outline/bumpy/{voxels}"),
        || sample(Shape::Bumpy, Coat::Bare),
        move |volume| assert!(!inside(volume, voxels).is_free(), "nothing is inside"),
    )
}

/// That mask laid on the body's own, with its undo entry.
fn region(voxels: f32) -> Case {
    Case::new(
        format!("mask/region/bumpy/{voxels}"),
        move || {
            let volume = sample(Shape::Bumpy, Coat::Bare);
            let region = inside(&volume, voxels);
            (volume, region)
        },
        |(volume, region)| {
            volume.lay_mask_region(region, RegionOp::Add).expect("it was not masked");
            volume.take_dirty(&mut Vec::new());
        },
    )
}

pub(super) fn cases() -> Vec<Case> {
    // At the catch it begins with, the large one finds nothing raised on bumps
    // so small beside it, and lays nothing.
    let dry = Catch::Raised(Drybrush { catch: 0.9, ..Drybrush::default() });
    let sponge = Catch::Specks(Sponge::default());
    vec![
        touch("lay", Catch::All, Mode::Paint, SMALL),
        touch("lay", Catch::All, Mode::Paint, LARGE),
        touch("erase", Catch::All, Mode::Erase, LARGE),
        touch("drybrush", dry, Mode::Paint, SMALL),
        touch("drybrush", dry, Mode::Paint, LARGE),
        touch("sponge", sponge, Mode::Paint, LARGE),
        blend(SMALL),
        blend(LARGE),
        spray(SMALL),
        spray(LARGE),
        decal(LARGE),
        mask(MaskOp::Raise, Shape::Bumpy, SMALL),
        mask(MaskOp::Raise, Shape::Bumpy, LARGE),
        mask(MaskOp::Lower, Shape::Bumpy, LARGE),
        mask(MaskOp::Blur, Shape::Bumpy, SMALL),
        mask(MaskOp::Blur, Shape::Bumpy, LARGE),
        // Both of whose sides the brush reaches, and one of which it leaves.
        mask(MaskOp::Raise, Shape::Plate, LARGE),
        preview(LARGE),
        flatten(),
        growth(),
        outline(LARGE),
        region(LARGE),
    ]
}
