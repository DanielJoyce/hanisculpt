// SPDX-License-Identifier: AGPL-3.0-only

//! What holds of Smooth whatever its blur is tuned to (issue 938): a flat
//! face stays where it is, nothing outside the circle moves, the strength
//! and the mask say how much and never how far, and a large brush takes away
//! larger forms than a small one. And of a press of it all over, that its
//! pieces are one blur of one body.

use glam::{IVec3, Vec3};

use super::blur::{BlurScratch, Of, blurred};
use super::press::{PRESS_BRUSH, share};
use super::{Brush, BrushDirection, BrushKind, BrushScratch, Stamp};
use crate::brick::{INSIDE, OUTSIDE};
use crate::mask::PROTECTED;
use crate::testing::mask_where;
use crate::volume::Volume;

/// Voxels of a millimetre: a length is a count of them.
const VOXEL: f32 = 1.0;

/// A body 72 voxels deep whose top stands at `height(x, z)`.
fn ground(half: i32, height: impl Fn(f32, f32) -> f32 + Sync) -> Volume {
    let mut volume = Volume::new(VOXEL);
    let (lo, hi) = (IVec3::new(-half, -72, -half), IVec3::new(half, 24, half));
    volume.edit_voxels(lo, hi, |_, at, _| {
        (at.y - height(at.x, at.z)).max(-72.0 + 4.0 - at.y).clamp(INSIDE, OUTSIDE)
    });
    volume.take_dirty(&mut Vec::new());
    volume
}

fn smooth(radius: f32, strength: f32) -> Brush {
    Brush { kind: BrushKind::Smooth, radius, strength, ..Brush::default() }
}

fn touch(volume: &mut Volume, brush: &Brush, at: Vec3, times: usize) {
    let stamp = Stamp::new(at, Vec3::Y, BrushDirection::Add);
    let mut scratch = BrushScratch::new();
    for _ in 0..times {
        brush.apply(volume, &stamp, &mut scratch);
    }
}

/// How high the top stands over `(x, z)`, in voxels.
fn top(volume: &Volume, x: f32, z: f32) -> f32 {
    let (mut inside, mut outside) = (-40.0_f32, 20.0_f32);
    for _ in 0..40 {
        let middle = 0.5 * (inside + outside);
        if volume.sample_world(Vec3::new(x, middle, z)) > 0.0 {
            outside = middle;
        } else {
            inside = middle;
        }
    }
    inside
}

/// A hundred stamps in one place, on a face along the lattice and on one
/// askew to it, by a small brush and by two large enough that their blurs
/// read one row of voxels in three. Measured: the face moves 0.011 of a voxel
/// at most under the small one, 0.088 under 44 and 0.138 under 60. The body
/// is deep enough that its floor is out of the blur's reach.
#[test]
fn a_flat_face_stays_and_stays_a_distance_under_a_hundred_stamps() {
    for (slope, radius, most) in [
        (0.0, 6.0, 0.1),
        (0.0, 44.0, 0.1),
        (0.0, 60.0, 0.15),
        (0.3, 6.0, 0.1),
        (0.3, 44.0, 0.1),
        (0.3, 60.0, 0.15),
    ] {
        let steep = (1.0_f32 + slope * slope).sqrt();
        let mut volume = ground(radius as i32 + 50, |x, _| 0.4 + slope * x);
        let was = volume.duplicated(IVec3::ZERO);
        let at = Vec3::new(0.0, 0.4, 0.0);
        touch(&mut volume, &smooth(radius, 1.0), at, 100);
        let (mut moved, mut slopes) = (0.0_f32, [f32::INFINITY, 0.0_f32]);
        for step in -8..=8 {
            let x = step as f32 * radius / 8.0;
            let height = 0.4 + slope * x;
            moved = moved.max((top(&volume, x, 0.0) - height).abs() / steep);
            for out in [-1.5, 0.0, 1.5] {
                let along = Vec3::new(-slope, 1.0, 0.0) / steep;
                let on = Vec3::new(x, height, 0.0) + along * out;
                let [near, far] = [-0.5, 0.5].map(|by| volume.sample_world(on + along * by));
                slopes = [slopes[0].min(far - near), slopes[1].max(far - near)];
            }
        }
        let what = format!("a slope of {slope} under a brush of {radius}");
        assert!(moved < most, "{what} moved {moved} voxels");
        assert!(slopes[0] > 0.85 && slopes[1] < 1.15, "{what}: a voxel out is {slopes:?}");
        let (lo, hi) = volume.voxel_bounds(at - radius - 8.0, at + radius + 8.0);
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let voxel = IVec3::new(x, y, z);
                    let out = voxel.as_vec3().distance(at);
                    assert!(
                        out < radius || volume.sample_voxel(voxel) == was.sample_voxel(voxel),
                        "{what}: {voxel}, {out} from its middle, moved"
                    );
                }
            }
        }
    }
}

/// A voxel goes a share of the way a full stamp takes it: the strength's, and
/// what the mask leaves. So a light touch is light, and a strong one reaches
/// no further. Where the blur is past the end of the band, and a full stamp
/// stops at that end, a part of it goes its share of the way to the blur, and
/// so at least as far as its share of the way to the end.
#[test]
fn the_strength_and_the_mask_say_how_much_and_never_how_far() {
    let body = || ground(40, |x, z| 4.0 * (-(x * x + z * z) / 50.0).exp());
    let at = Vec3::Y * 4.0;
    let after = |strength: f32, protection: u8| {
        let mut volume = body();
        if protection > 0 {
            volume.edit_mask(IVec3::splat(-40), IVec3::splat(40), |_, _, _| protection);
        }
        touch(&mut volume, &smooth(18.0, strength), at, 1);
        volume
    };
    let (was, full) = (body(), after(1.0, 0));
    let half = 1.0 - f32::from(PROTECTED / 2) / f32::from(PROTECTED);
    for (volume, share, what) in [
        (after(0.1, 0), 0.1, "a tenth of the strength"),
        (after(0.5, 0), 0.5, "half the strength"),
        (after(1.0, PROTECTED / 2), half, "a half mask"),
        (after(1.0, PROTECTED), 0.0, "a full mask"),
    ] {
        let mut moved = 0;
        for z in -20..=20 {
            for y in -20..=24 {
                for x in -20..=20 {
                    let voxel = IVec3::new(x, y, z);
                    let [was, full, now] =
                        [&was, &full, &volume].map(|volume| volume.sample_voxel(voxel));
                    let to = was + (full - was) * share;
                    let past = share > 0.0 && full.abs() > OUTSIDE - 1e-3;
                    let off = if past { (to - now) * full.signum() } else { (now - to).abs() };
                    assert!(off < 2e-3, "{what}: {voxel} holds {now} and not {to}");
                    moved += usize::from((full - was).abs() > 0.1);
                }
            }
        }
        assert!(moved > 500, "a full stamp moved {moved} voxels");
    }
    // A bump about a third of the brush across loses over half its height in
    // two full touches: measured, 0.44 of it is left.
    let mut volume = body();
    touch(&mut volume, &smooth(18.0, 1.0), at, 2);
    let left = top(&volume, 0.0, 0.0) / top(&was, 0.0, 0.0);
    assert!(left < 0.5, "{left} of the bump is left by two full touches");
}

/// Waves as long as the small brush is across: it leaves them, and one three
/// times its size takes them away.
#[test]
fn a_large_brush_takes_away_larger_forms_than_a_small_one() {
    let left = |radius: f32| {
        let mut volume = ground(60, |x, _| 1.5 * (x * std::f32::consts::TAU / 24.0).cos());
        touch(&mut volume, &smooth(radius, 1.0), Vec3::ZERO, 3);
        (top(&volume, 0.0, 0.0) - top(&volume, 12.0, 0.0)) / 3.0
    };
    let (small, large) = (left(12.0), left(36.0));
    assert!(large < 0.2 && small > 2.0 * large, "{small} left by the small, {large} by the large");
}

/// A press goes a piece of the body at a time: every voxel, those of the
/// seams among them, goes the same share of the way to one blur of the whole
/// of it. What the mask protects stays.
#[test]
fn a_press_is_one_blur_of_the_body_whatever_its_pieces() {
    // A lump over the corner eight pieces share, half a millimetre a voxel.
    let mut volume = Volume::new(0.5);
    volume.seed_sphere(Vec3::splat(2.0), 16.0);
    let bumps = |at: Vec3| (at.x * 1.1).sin() * (at.y * 0.9).cos() * (at.z * 1.3).sin();
    let (lo, hi) = (IVec3::splat(-40), IVec3::splat(48));
    volume.edit_voxels(lo, hi, |_, at, value| (value + bumps(at)).clamp(INSIDE, OUTSIDE));
    mask_where(&mut volume, |at| at.x > 8.0);
    let was = volume.duplicated(IVec3::ZERO);
    let mut scratch = BlurScratch::default();
    let blur = blurred(&was, Of::Now, IVec3::ZERO, (lo, hi), PRESS_BRUSH / 0.5, &mut scratch);

    let did = volume.smooth_all_over(0.3);
    assert!(did.pieces >= 8, "{} pieces", did.pieces);
    let share = share(0.3);
    let mut moved = 0;
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let voxel = IVec3::new(x, y, z);
                let (held, now) = (was.sample_voxel(voxel), volume.sample_voxel(voxel));
                let share = if was.mask().at(voxel) == PROTECTED { 0.0 } else { share };
                let to = (held + (blur.at(voxel) - held) * share).clamp(INSIDE, OUTSIDE);
                assert!((now - to).abs() < 1e-3, "{voxel} went from {held} to {now} and not {to}");
                moved += usize::from((now - held).abs() > 0.05);
            }
        }
    }
    assert!(moved > 5000, "{moved} voxels moved");
}
