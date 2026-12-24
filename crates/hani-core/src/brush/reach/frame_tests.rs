// SPDX-License-Identifier: AGPL-3.0-only

//! What the review of pull request 250 found of the copy and the frames,
//! held: a copy is of the field a run of Smooth's own stamps left, and of
//! nothing else; a frame's kept stamps have their wider move made before
//! anything else writes, and a few at a time; and how far a stroke by frames
//! is from the same stroke stamp by stamp. The helpers are the review's.

use super::*;
use crate::brush::{Brush, BrushDirection, BrushKind, BrushScratch, Stamp, Symmetry};

/// A ball of `radius` round a point off the lattice, with a bump `across`
/// voxels wide on its top, if any.
pub(super) fn ball(radius: f32, across: Option<f32>) -> (Volume, Vec3) {
    let mut volume = Volume::new(1.0);
    let centre = Vec3::new(64.37, 64.21, 64.43);
    volume.seed_sphere(centre, radius);
    if let Some(across) = across {
        let top = centre + Vec3::Y * radius;
        let half = across * 0.5;
        let (lo, hi) =
            volume.voxel_bounds(top - Vec3::splat(half + 4.0), top + Vec3::splat(half + 4.0));
        volume.edit_voxels(lo, hi, |_, position, value| value.min(position.distance(top) - half));
    }
    volume.take_dirty(&mut Vec::new());
    (volume, centre)
}

/// How far out from `centre` the surface is, `towards`.
pub(super) fn out_along(volume: &Volume, centre: Vec3, towards: Vec3) -> f32 {
    let at = |t: f32| volume.sample_world(centre + towards * t);
    let mut outer = 1.0;
    while at(outer) <= 0.0 || (0..8).any(|k| at(outer + k as f32) <= 0.0) {
        outer += 1.0;
        if outer > 400.0 {
            return f32::NAN;
        }
    }
    let (mut lo, mut hi) = (outer - 1.0, outer);
    while at(lo) > 0.0 {
        lo -= 1.0;
        if lo < -400.0 {
            return f32::NAN;
        }
    }
    for _ in 0..40 {
        let middle = 0.5 * (lo + hi);
        if at(middle) > 0.0 { hi = middle } else { lo = middle }
    }
    0.5 * (lo + hi)
}

pub(super) fn smooth(radius: f32, strength: f32) -> Brush {
    Brush { kind: BrushKind::Smooth, radius, strength, ..Brush::default() }
}

pub(super) fn draw() -> Brush {
    Brush { kind: BrushKind::Draw, radius: 8.0, strength: 1.0, ..Brush::default() }
}

/// The band in a box: (voxels in it, |grad| off one by more than a half,
/// neighbours more than 1.5 apart, of those across a brick's face, voxels
/// under a half with no neighbour of the other sign).
pub(super) fn health(volume: &Volume, lo: IVec3, hi: IVec3) -> (usize, usize, usize, usize, usize) {
    let (mut band, mut off, mut jumps, mut seam, mut ghosts) = (0, 0, 0, 0, 0);
    let sides = [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z];
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let at = IVec3::new(x, y, z);
                let v = volume.sample_voxel(at);
                for axis in [IVec3::X, IVec3::Y, IVec3::Z] {
                    let n = volume.sample_voxel(at + axis);
                    if (n - v).abs() > 1.5 {
                        jumps += 1;
                        if (at + axis).dot(axis).rem_euclid(BRICK_DIM as i32) == 0 {
                            seam += 1;
                        }
                    }
                }
                if v.abs() < 0.5 {
                    let opposite = sides.iter().any(|&d| {
                        let n = volume.sample_voxel(at + d);
                        (n > 0.0) != (v > 0.0) || n == 0.0
                    });
                    if !opposite {
                        ghosts += 1;
                    }
                }
                if v.abs() < NARROW_BAND - 1.0 {
                    let d = |axis: IVec3| {
                        (volume.sample_voxel(at + axis) - volume.sample_voxel(at - axis)) * 0.5
                    };
                    let length = Vec3::new(d(IVec3::X), d(IVec3::Y), d(IVec3::Z)).length();
                    band += 1;
                    off += usize::from((length - 1.0).abs() > 0.5);
                }
            }
        }
    }
    (band, off, jumps, seam, ghosts)
}

/// How many voxels of a box differ to the bit, and by how much at most.
pub(super) fn differ(a: &Volume, b: &Volume, lo: IVec3, hi: IVec3) -> (usize, f32) {
    let (mut count, mut most) = (0, 0.0_f32);
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let p = IVec3::new(x, y, z);
                let (u, v) = (a.sample_voxel(p), b.sample_voxel(p));
                if u.to_bits() != v.to_bits() {
                    count += 1;
                    most = most.max((u - v).abs());
                }
            }
        }
    }
    (count, most)
}

/// The furthest the surfaces of two balls are apart, over rays round the top.
fn apart(one: &Volume, other: &Volume, centre: Vec3) -> f32 {
    let mut most: f32 = 0.0;
    for i in -12..=12 {
        for k in -12..=12 {
            let towards = Vec3::new(i as f32 * 0.04, 1.0, k as f32 * 0.04).normalize();
            most = most
                .max((out_along(one, centre, towards) - out_along(other, centre, towards)).abs());
        }
    }
    most
}

/// A stroke over the top of the ball as the application lays one, in
/// frames of `frame` stamps (`None`: stamp by stamp).
fn stroke(
    volume: &mut Volume,
    centre: Vec3,
    brush: &Brush,
    frame: Option<usize>,
    scratch: &mut BrushScratch,
) {
    scratch.smooth_by_frames(frame.is_some());
    let spacing = brush.spacing(1.0);
    let half_length = 2.0 * brush.radius;
    let steps = (2.0 * half_length / spacing).round() as i32;
    for step in 0..=steps {
        let angle = (-half_length + step as f32 * spacing) / 60.0;
        let towards = Vec3::new(0.0, angle.cos(), angle.sin()).normalize();
        let point = centre + towards * out_along(volume, centre, towards);
        let stamp = Stamp::new(point, volume.gradient_world(point), BrushDirection::Add);
        brush.apply_symmetric(volume, &stamp, Symmetry::OFF, centre, scratch);
        if let Some(frame) = frame
            && ((step as usize + 1).is_multiple_of(frame) || step == steps)
        {
            scratch.finish_frame(volume);
        }
    }
}

/// The box round the ball's top that a test compares.
pub(super) fn round_top(centre: Vec3, reach: f32) -> (IVec3, IVec3) {
    let top = (centre + Vec3::Y * 60.0).as_ivec3();
    (top - IVec3::splat(reach as i32), top + IVec3::splat(reach as i32))
}

/// A stroke of Smooth, eight Draw stamps where it ended, and a stamp of
/// Smooth there: with the scratch the first stroke used, it is what a fresh
/// scratch makes, to the bit, stamp by stamp and by frames. Every brush
/// once told the copy it was current, and the last stamp moved toward a
/// copy of the field before the Draw: up to 1.586 voxels in the application
/// (the review of pull request 250).
#[test]
fn smooth_after_another_brush_is_what_a_fresh_scratch_makes() {
    let (start, centre) = ball(60.0, Some(10.0));
    let top = centre + Vec3::Y * out_along(&start, centre, Vec3::Y);
    let brush = smooth(15.0, 0.8);
    for frames in [false, true] {
        let run = |shared: bool| {
            let mut volume = start.shape_only();
            let mut scratch = BrushScratch::new();
            stroke(&mut volume, centre, &brush, frames.then_some(2), &mut scratch);
            for _ in 0..8 {
                let normal = volume.gradient_world(top);
                draw().apply(
                    &mut volume,
                    &Stamp::new(top, normal, BrushDirection::Add),
                    &mut scratch,
                );
            }
            let mut fresh = BrushScratch::new();
            fresh.smooth_by_frames(frames);
            let last = if shared { &mut scratch } else { &mut fresh };
            let normal = volume.gradient_world(top);
            brush.apply(&mut volume, &Stamp::new(top, normal, BrushDirection::Add), last);
            last.finish_frame(&mut volume);
            volume
        };
        let (lo, hi) = round_top(centre, 50.0);
        let (count, most) = differ(&run(true), &run(false), lo, hi);
        assert_eq!(count, 0, "by frames {frames}: {count} voxels differ, by up to {most}");
    }
}

/// Shift let go of in a frame: a Draw stamp among a frame's kept stamps of
/// Smooth has their wider move made first, so the frame is what it is
/// with the frame ended before the Draw, to the bit; and the Smooth after
/// it is the first of a frame.
#[test]
fn a_draw_stamp_in_a_frame_ends_the_frame_first() {
    let (start, centre) = ball(60.0, Some(10.0));
    let brush = smooth(15.0, 0.8);
    let run = |ended: bool| {
        let mut volume = start.shape_only();
        let mut scratch = BrushScratch::new();
        scratch.smooth_by_frames(true);
        for step in -6_i32..=6 {
            let towards = Vec3::new(0.0, 1.0, step as f32 * 0.04).normalize();
            let point = centre + towards * out_along(&volume, centre, towards);
            let stamp = Stamp::new(point, volume.gradient_world(point), BrushDirection::Add);
            let held = step.rem_euclid(5) == 3;
            if held && ended {
                scratch.finish_frame(&mut volume);
            }
            let kind = if held { draw() } else { brush };
            kind.apply(&mut volume, &stamp, &mut scratch);
        }
        scratch.finish_frame(&mut volume);
        volume
    };
    let (lo, hi) = round_top(centre, 50.0);
    let (count, most) = differ(&run(true), &run(false), lo, hi);
    assert_eq!(count, 0, "{count} voxels differ, by up to {most}");
}

/// A frame of more stamps than a group holds is ended when the group is
/// full: seven stamps in one frame are what they are with the frame ended
/// after every third, to the bit.
#[test]
fn a_long_frame_is_ended_whenever_its_group_is_full() {
    let (start, centre) = ball(60.0, Some(10.0));
    let brush = smooth(15.0, 0.8);
    let run = |every: usize| {
        let mut volume = start.shape_only();
        let mut scratch = BrushScratch::new();
        scratch.smooth_by_frames(true);
        for step in 1..=7 {
            let towards = Vec3::new(0.0, 1.0, step as f32 * 0.04 - 0.16).normalize();
            let point = centre + towards * out_along(&start, centre, towards);
            brush.apply(
                &mut volume,
                &Stamp::new(point, towards, BrushDirection::Add),
                &mut scratch,
            );
            if step % every == 0 {
                scratch.finish_frame(&mut volume);
            }
        }
        scratch.finish_frame(&mut volume);
        volume
    };
    let (lo, hi) = round_top(centre, 50.0);
    let in_one = run(7);
    let (count, most) = differ(&in_one, &run(frame::MOST_KEPT), lo, hi);
    assert_eq!(count, 0, "{count} voxels differ, by up to {most}");
    let (count, _) = differ(&in_one, &run(2), lo, hi);
    assert!(count > 0, "a frame ended anywhere is the same, and this tests nothing");
}

/// A stroke of Smooth, a stroke of Draw, an undo of it, and a stroke of
/// Smooth: the last with the first's scratch is what a fresh scratch makes,
/// to the bit. The undo puts the field back as it was, but it is a write
/// the copy did not see.
#[test]
fn an_undo_between_two_strokes_of_smooth() {
    let (start, centre) = ball(60.0, Some(10.0));
    let brush = smooth(15.0, 0.8);
    for frames in [None, Some(2)] {
        let run = |shared: bool| {
            let mut volume = start.shape_only();
            let mut scratch = BrushScratch::new();
            volume.begin_stroke();
            stroke(&mut volume, centre, &brush, frames, &mut scratch);
            drop(volume.end_stroke());
            volume.begin_stroke();
            stroke(&mut volume, centre, &draw(), frames, &mut scratch);
            let edit = volume.end_stroke().expect("the Draw stroke wrote");
            drop(volume.apply_edit(edit));
            let mut fresh = BrushScratch::new();
            let last = if shared { &mut scratch } else { &mut fresh };
            stroke(&mut volume, centre, &brush, frames, last);
            volume
        };
        let (lo, hi) = round_top(centre, 50.0);
        let (count, most) = differ(&run(true), &run(false), lo, hi);
        assert_eq!(count, 0, "by frames {frames:?}: {count} voxels differ, by up to {most}");
    }
}

/// A plate two voxels thick, and three passes of Smooth over it, 99 stamps,
/// in one frame: the band stays whole. With every stamp of the frame kept,
/// 217 neighbours came out more than 1.5 apart and 277 voxels near nought
/// had no crossing beside them (the review of pull request 250); a group
/// now holds [`frame::MOST_KEPT`] stamps at most.
#[test]
fn a_plate_under_many_stamps_in_one_frame_keeps_its_band() {
    let mut start = Volume::new(1.0);
    let c = Vec3::new(64.3, 64.2, 64.4);
    let (lo, hi) = start.voxel_bounds(c - Vec3::splat(30.0), c + Vec3::splat(30.0));
    start.edit_voxels(lo, hi, |_, p, _| {
        let d = p - c;
        (d.y.abs() - 1.0).max(d.x.abs() - 20.0).max(d.z.abs() - 20.0).clamp(INSIDE, OUTSIDE)
    });
    start.take_dirty(&mut Vec::new());
    let (lo, hi) = (c.as_ivec3() - IVec3::splat(36), c.as_ivec3() + IVec3::splat(36));
    let run = |frames: bool| {
        let mut volume = start.shape_only();
        let mut scratch = BrushScratch::new();
        scratch.smooth_by_frames(frames);
        let brush = smooth(20.0, 0.8);
        for pass in 0..3 {
            for step in -16..=16 {
                let side = if pass % 2 == 0 { 1.0 } else { -1.0 };
                let p = c + Vec3::new(step as f32 * 1.25, side, 0.3);
                let n = volume.gradient_world(p);
                let n = if n.length() > 0.0 { n } else { Vec3::Y };
                brush.apply(&mut volume, &Stamp::new(p, n, BrushDirection::Add), &mut scratch);
            }
        }
        scratch.finish_frame(&mut volume);
        health(&volume, lo, hi)
    };
    let (by_stamps, in_one) = (run(false), run(true));
    assert_eq!(in_one.2, 0, "neighbours more than 1.5 apart: {in_one:?}");
    assert!(
        in_one.4 <= by_stamps.4,
        "voxels near nought with no crossing: {} in one frame, {} stamp by stamp",
        in_one.4,
        by_stamps.4
    );
}

/// How far a stroke by frames is from the same stroke stamp by stamp, of
/// how far it moved the bump's top, at Smooth's default (a 15-voxel brush
/// at 0.4 over a 10-voxel bump) and at 0.8: within 0.15 of it, for frames of
/// 2, 8 and 30 stamps. Measured, 2026-12-24: 0.039 at the most at 0.4 (0.14
/// voxels of 3.61), and 0.127 at 0.8 (0.54 of 4.24, by frames of two). It was
/// a tenth, and 0.052 measured, until issue 274: a group of kept stamps makes
/// its first step for them all and then up to [`frame::FURTHER`] more, where
/// each stamp by itself makes as many of its own.
#[test]
fn a_stroke_by_frames_is_near_the_stroke_stamp_by_stamp() {
    for strength in [0.4, 0.8] {
        let (start, centre) = ball(60.0, Some(10.0));
        let brush = smooth(15.0, strength);
        let run = |frame: Option<usize>| {
            let mut volume = start.shape_only();
            let mut scratch = BrushScratch::new();
            for _ in 0..2 {
                stroke(&mut volume, centre, &brush, frame, &mut scratch);
            }
            volume
        };
        let base = run(None);
        let moved = apart(&start, &base, centre);
        for frame in [2, 8, 30] {
            let off = apart(&base, &run(Some(frame)), centre);
            assert!(
                off < 0.15 * moved,
                "at {strength}, by frames of {frame}: {off} voxels off of {moved} moved"
            );
        }
    }
}

/// Not a test: the table the number of kept stamps a group holds was
/// chosen by, with [`frame::MOST_KEPT`] set by hand: `cargo test --release -p hani-core --lib
/// frames_table -- --ignored --nocapture`.
#[test]
#[ignore]
fn frames_table() {
    for (across, radius, strength) in [(10.0, 15.0, 0.4), (10.0, 15.0, 0.8), (10.0, 40.0, 0.8)] {
        let (start, centre) = ball(60.0, Some(across));
        let brush = smooth(radius, strength);
        let run = |frame: Option<usize>| {
            let mut volume = start.shape_only();
            let mut scratch = BrushScratch::new();
            for _ in 0..2 {
                stroke(&mut volume, centre, &brush, frame, &mut scratch);
            }
            volume
        };
        let base = run(None);
        let moved = apart(&start, &base, centre);
        let (lo, hi) = round_top(centre, 2.0 * radius + 8.0);
        let mut line =
            format!("TABLE bump {across} brush {radius} at {strength}: moved {moved:.3}");
        for frame in [2, 4, 8, 30, 1000] {
            let framed = run(Some(frame));
            let off = apart(&base, &framed, centre);
            let h = health(&framed, lo, hi);
            line += &format!(" | f{frame} {off:.3} ({:.3}) j{} g{}", off / moved, h.2, h.4);
        }
        eprintln!("{line}");
    }
}

/// A copy does not outlive its stroke: every click of Smooth on one place
/// takes something. Served by the last click's copy, a click found the
/// surface where that copy put it and moved nothing, four clicks in five
/// (0.292, 0.001, 0, 0, 0, 0.280 voxels: the review of pull request 273).
/// Now 0.293, 0.206, 0.166, 0.143, 0.133 and 0.125 (measured, 2026-12-24): less each
/// time, as the place flattens.
#[test]
fn every_click_on_one_place_smooths() {
    for frames in [false, true] {
        let (mut volume, centre) = ball(40.0, None);
        let brush = smooth(15.0, 1.0);
        let mut scratch = BrushScratch::new();
        scratch.smooth_by_frames(frames);
        let mut was = out_along(&volume, centre, Vec3::Y);
        let mut takes = Vec::new();
        for _ in 0..6 {
            volume.begin_stroke();
            let point = centre + Vec3::Y * was;
            brush.apply(
                &mut volume,
                &Stamp::new(point, Vec3::Y, BrushDirection::Add),
                &mut scratch,
            );
            scratch.finish_frame(&mut volume);
            drop(volume.end_stroke());
            let now = out_along(&volume, centre, Vec3::Y);
            takes.push(was - now);
            was = now;
        }
        for (click, take) in takes.iter().enumerate() {
            assert!(
                *take > 0.25 * takes[0] && takes[0] > 0.1,
                "frames {frames}: click {click} took {take}, of {takes:?}"
            );
        }
    }
}

/// A ball of `radius` voxels at a voxel of 0.25 mm with a bump `across`
/// voxels wide on its top, as `examples/smooth_reach.rs` makes one.
fn quarter_ball(radius: f32, across: Option<f32>) -> (Volume, Vec3) {
    let voxel = 0.25;
    let mut volume = Volume::new(voxel);
    let centre = Vec3::splat(0.37 * voxel);
    volume.seed_sphere(centre, radius * voxel);
    if let Some(across) = across {
        let top = centre + Vec3::Y * radius * voxel;
        let half = across * 0.5 * voxel;
        let (lo, hi) = volume.voxel_bounds(
            top - Vec3::splat(half + 4.0 * voxel),
            top + Vec3::splat(half + 4.0 * voxel),
        );
        volume.edit_voxels(lo, hi, |_, position, value| {
            value.min((position.distance(top) - half) / voxel)
        });
    }
    volume.take_dirty(&mut Vec::new());
    (volume, centre)
}

/// How far the bump stands above the plain ball, in voxels.
fn standing(bumped: &Volume, plain: &Volume, centre: Vec3) -> f32 {
    let top = |volume: &Volume| out_along_scaled(volume, centre, Vec3::Y, 0.25);
    top(bumped) - top(plain)
}

/// How far out from `centre` the surface is `towards`, in voxels of `voxel`
/// world units: its outermost crossing.
fn out_along_scaled(volume: &Volume, centre: Vec3, towards: Vec3, voxel: f32) -> f32 {
    let at = |t: f32| volume.sample_world(centre + towards * t * voxel);
    let (mut lo, mut hi) = (40.0_f32, 80.0_f32);
    while at(hi) <= 0.0 {
        hi += 10.0;
    }
    for _ in 0..40 {
        let middle = 0.5 * (lo + hi);
        if at(middle) > 0.0 && (1..12).all(|k| at(middle + k as f32) > 0.0) {
            hi = middle
        } else {
            lo = middle
        }
    }
    0.5 * (lo + hi)
}

/// A pass of the Smooth brush as it opens (3 mm, 12 voxels) over the top of
/// the ball, a stamp each quarter radius on the surface.
fn pass_of_the_brush(volume: &mut Volume, centre: Vec3, strength: f32) {
    let brush = Brush { kind: BrushKind::Smooth, radius: 3.0, strength, ..Brush::default() };
    let mut scratch = BrushScratch::new();
    let (ball, voxel) = (48.0_f32, 0.25_f32);
    let spacing = brush.spacing(voxel) / voxel;
    let half_length = 2.0 * brush.radius / voxel;
    let steps = (2.0 * half_length / spacing).round() as i32;
    for step in 0..=steps {
        let angle = (-half_length + step as f32 * spacing) / ball;
        let towards = Vec3::new(angle.sin(), angle.cos(), 0.0);
        let point = centre + towards * out_along_scaled(volume, centre, towards, voxel) * voxel;
        let normal = volume.gradient_world(point);
        brush.apply(volume, &Stamp::new(point, normal, BrushDirection::Add), &mut scratch);
    }
}

/// Passes of the brush, or presses, to halve a bump of each width, all of
/// them against one plain ball that is smoothed beside them.
fn to_halve<const N: usize>(across: [f32; N], strength: f32, press: bool) -> [usize; N] {
    let smoothed = |volume: &mut Volume, centre| {
        if press {
            drop(volume.smooth_all_over(strength));
        } else {
            pass_of_the_brush(volume, centre, strength);
        }
    };
    let (mut plain, centre) = quarter_ball(48.0, None);
    let mut bumps = across.map(|across| {
        let (bumped, _) = quarter_ball(48.0, Some(across));
        let first = standing(&bumped, &plain, centre);
        (bumped, first, None)
    });
    for count in 0..=20 {
        for (bumped, first, halved) in &mut bumps {
            if halved.is_none() && (standing(bumped, &plain, centre) <= 0.5 * *first || count == 20)
            {
                *halved = Some(count);
            }
        }
        if bumps.iter().all(|(_, _, halved)| halved.is_some()) {
            break;
        }
        smoothed(&mut plain, centre);
        for (bumped, _, _) in bumps.iter_mut().filter(|(_, _, halved)| halved.is_none()) {
            smoothed(bumped, centre);
        }
    }
    bumps.map(|(_, _, halved)| halved.expect("twenty at the most"))
}

/// A press of the whole-body Smooth at a strength halves a bump in about as
/// many presses as a pass of the brush at that strength does in passes:
/// within one, for bumps of 5 and 10 voxels at 0.5 and 1.0. A press was one
/// stamp of a brush, and at 0.5 a 10-voxel bump took six presses to three
/// passes (`examples/smooth_reach.rs presses`).
#[test]
fn a_press_does_what_a_pass_of_the_brush_does() {
    let widths = [5.0, 10.0];
    for strength in [0.5, 1.0] {
        let (passes, presses) =
            (to_halve(widths, strength, false), to_halve(widths, strength, true));
        for ((across, passes), presses) in widths.into_iter().zip(passes).zip(presses) {
            assert!(
                passes.abs_diff(presses) <= 1,
                "a {across}-voxel bump at {strength}: {passes} passes, {presses} presses"
            );
        }
    }
}

/// Thin things at a voxel of one: a plate two voxels thick, a rod three
/// across, a ball four across and a cone.
fn thin(which: usize) -> (Volume, Vec3) {
    let mut volume = Volume::new(1.0);
    let c = Vec3::new(64.3, 64.2, 64.4);
    let (lo, hi) = volume.voxel_bounds(c - Vec3::splat(30.0), c + Vec3::splat(30.0));
    volume.edit_voxels(lo, hi, |_, p, _| {
        let d = p - c;
        let sd = match which {
            0 => (d.y.abs() - 1.0).max(d.x.abs() - 20.0).max(d.z.abs() - 20.0),
            1 => (Vec3::new(d.x, 0.0, d.z).length() - 1.5).max(d.y.abs() - 20.0),
            2 => d.length() - 2.0,
            _ => {
                let q = Vec3::new(d.x, 0.0, d.z).length();
                let y = d.y + 5.0;
                let slope = 0.5;
                ((q - (20.0 - y) * slope) / (1.0_f32 + slope * slope).sqrt()).max(-y).max(y - 20.0)
            }
        };
        sd.clamp(INSIDE, OUTSIDE)
    });
    volume.take_dirty(&mut Vec::new());
    (volume, c)
}

/// Four presses at full strength leave no more voxels near nought with no
/// crossing beside them than three passes of a brush of 20 voxels at 0.8
/// do, on the plate, the rod, the small ball and the cone. They left 1,175,
/// 267, 11 and 17 where the brush left 226, 14, 0 and 304 (the review of
/// pull request 250); now a press takes each such voxel to its side.
#[test]
fn presses_leave_no_more_ghosts_than_the_brush() {
    for which in 0..4 {
        let (start, c) = thin(which);
        let (lo, hi) = (c.as_ivec3() - IVec3::splat(36), c.as_ivec3() + IVec3::splat(36));
        let mut brushed = start.shape_only();
        let mut scratch = BrushScratch::new();
        let brush = smooth(20.0, 0.8);
        for pass in 0..3 {
            for step in -16..=16 {
                let side = if pass % 2 == 0 { 1.0 } else { -1.0 };
                let p = c + Vec3::new(step as f32 * 1.25, side, 0.3);
                let n = brushed.gradient_world(p);
                let n = if n.length() > 0.0 { n } else { Vec3::Y };
                brush.apply(&mut brushed, &Stamp::new(p, n, BrushDirection::Add), &mut scratch);
            }
        }
        let mut pressed = start.shape_only();
        for _ in 0..4 {
            drop(pressed.smooth_all_over(1.0));
        }
        let (by_brush, by_press) = (health(&brushed, lo, hi), health(&pressed, lo, hi));
        assert!(
            by_press.4 <= by_brush.4,
            "shape {which}: {} by the presses, {} by the brush",
            by_press.4,
            by_brush.4
        );
    }
}
