// SPDX-License-Identifier: AGPL-3.0-only

//! What a stroke of Smooth writes past its brush's ball (issue 274): what
//! stands on a foot under the brush comes down whole, so voxels outside the
//! ball move, and every one of them is marked for the remesh and is in the
//! stroke's one undo entry, with a mask over a part of the body and paint
//! on it. And that the move is weighed by the whole of a brush of actions
//! that only smooths: the picture across its tip, its profile
//! and its pattern.

use super::frame_tests::{ball, out_along, smooth};
use super::*;
use crate::brush::alpha::Alpha;
use crate::brush::compound::{Actions, Compound, Profile};
use crate::brush::{BrushDirection, BrushScratch, MirrorAxis, Stamp, Symmetry};
use crate::mask::{PROTECTED, UNMASKED};
use crate::pattern::{Pattern, PatternKind};
use crate::testing::{
    assert_marked_where_drawn_differently, assert_same_bits, mask_bytes, meshes, painted_cells,
};

/// The middle of the ball: off the lattice.
const MIDDLE: Vec3 = Vec3::new(40.37, 32.21, 40.43);
/// The ball's radius, in voxels.
const BALL: f32 = 20.0;

/// A ball with a post four voxels thick and `high` tall on its top, a
/// checker of paint through it all, and a band across the post half held by
/// the mask with the ground behind it held in full.
fn post(high: f32) -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(MIDDLE, BALL);
    let foot = MIDDLE + Vec3::Y * (BALL - 3.0);
    let (lo, hi) =
        volume.voxel_bounds(foot - Vec3::splat(8.0), foot + Vec3::new(8.0, high + 11.0, 8.0));
    volume.edit_voxels(lo, hi, |_, at, value| {
        let up = (at.y - foot.y).clamp(0.0, high + 3.0);
        value.min(at.distance(foot + Vec3::Y * up) - 2.0)
    });
    let (low, top) = volume.world_bounds().expect("a body");
    let (lo, hi) = volume.voxel_bounds(low, top);
    volume.edit_paint(lo, hi, |cell, _, _, _| {
        [40 + 90 * ((cell.element_sum() & 1) as u8), 7, 9, 255]
    });
    volume.edit_mask(lo, hi, |_, at, _| match at.z - MIDDLE.z {
        z if z > 6.0 => PROTECTED,
        z if z > 1.0 => 128,
        _ => UNMASKED,
    });
    volume.take_dirty(&mut Vec::new());
    volume
}

/// Three frames of two stamps beside the post, mirrored and not: after each
/// frame every brick drawn differently was marked, voxels past every ball
/// moved, none that the mask holds did, and the stroke's one record puts the
/// field, the mask and the paint back to the bit.
#[test]
fn what_moves_past_the_ball_is_marked_and_undone() {
    let brush = smooth(9.0, 0.8);
    for (high, mirrored) in [(9.0, false), (13.0, false), (13.0, true), (17.0, false)] {
        let what = format!("a post {high} high, mirrored {mirrored}");
        let symmetry = Symmetry::OFF.with_axis(MirrorAxis::X, mirrored);
        let start = post(high);
        let mut volume = start.duplicated(IVec3::ZERO);
        let mut scratch = BrushScratch::new();
        scratch.smooth_by_frames(true);
        volume.begin_stroke();
        let mut past = 0;
        let mut drawn = meshes(&volume);
        for frame in 0..3 {
            let was = volume.duplicated(IVec3::ZERO);
            let mut centres = Vec::new();
            for stamp in 0..2 {
                let along = (frame * 2 + stamp) as f32 * 2.0 - 5.0;
                let towards = Vec3::new(4.0, BALL, along).normalize();
                let at = MIDDLE + towards * BALL;
                centres.push(at);
                centres.push(Vec3::new(2.0 * MIDDLE.x - at.x, at.y, at.z));
                let stamp = Stamp::new(at, towards, BrushDirection::Add);
                brush.apply_symmetric(&mut volume, &stamp, symmetry, MIDDLE, &mut scratch);
            }
            scratch.finish_frame(&mut volume);
            let mut marked = Vec::new();
            volume.take_dirty(&mut marked);
            let now = meshes(&volume);
            assert_marked_where_drawn_differently(
                &drawn,
                &now,
                &marked,
                &format!("{what}, frame {frame}"),
            );
            drawn = now;
            let (low, top) = start.world_bounds().expect("a body");
            let (lo, hi) = volume.voxel_bounds(low, top);
            for z in lo.z..=hi.z {
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        let cell = IVec3::new(x, y, z);
                        if volume.sample_voxel(cell).to_bits() == was.sample_voxel(cell).to_bits() {
                            continue;
                        }
                        let at = volume.voxel_position(cell);
                        assert!(at.z <= MIDDLE.z + 6.0, "{what}: held by the mask, {cell:?} moved");
                        past += usize::from(centres.iter().all(|c| c.distance(at) > 10.0));
                    }
                }
            }
        }
        assert!(past > 20, "{what}: {past} voxels moved past the ball, and this tests nothing");
        let edit = volume.end_stroke().expect("a stroke that wrote");
        assert!(volume.end_stroke().is_none(), "{what}: a second entry");
        drop(volume.apply_edit(edit));
        assert_same_bits(&volume, &start, &format!("{what}, undone"));
        assert!(mask_bytes(&volume) == mask_bytes(&start), "{what}: the mask is not back");
        assert!(
            painted_cells(&volume, volume.paint()) == painted_cells(&start, start.paint()),
            "{what}: the paint is not back"
        );
    }
}

/// A brush of actions that only smooths has the wider move by its own tip,
/// its own profile and its own pattern: off an image across its tip and
/// where a pattern lets nothing through it moves nothing, and where a
/// plateau weighs more than the falloff it moves more.
#[test]
fn a_brush_that_only_smooths_moves_by_its_tip_its_profile_and_its_pattern() {
    // A bar across the middle of the image: rows of full height from a
    // quarter to three quarters of the way down.
    let size = 32;
    let heights: Vec<f32> = (0..size * size)
        .map(|texel| f32::from((size / 4..size * 3 / 4).contains(&(texel / size))))
        .collect();
    let bar = Alpha::from_heights(size, size, &heights).expect("a bar");
    let (start, centre) = ball(40.0, None);
    let at = centre + Vec3::Y * 40.0;
    let stamp = Stamp::new(at, Vec3::Y, BrushDirection::Add).with_tangent(Vec3::X);
    let smoothed = |plateau: f32, tip: Option<&Alpha>, pattern: Pattern| {
        let brush = Compound {
            actions: Actions { smooth: 1.0, ..Actions::default() },
            radius: 16.0,
            strength: 0.8,
            profile: Profile { plateau, ..Profile::default() },
            pattern,
        };
        let mut volume = start.duplicated(IVec3::ZERO);
        let mut scratch = BrushScratch::new();
        scratch.smooth_by_frames(true);
        brush.apply(&mut volume, &stamp, tip, &mut scratch);
        scratch.finish_frame(&mut volume);
        volume
    };
    let fell = |volume: &Volume, offset: Vec3| {
        let towards = (at + offset - centre).normalize();
        out_along(&start, centre, towards) - out_along(volume, centre, towards)
    };
    let (along, aside) = (Vec3::X * 11.0, Vec3::Z * 11.0);
    let wide = smoothed(0.9, None, Pattern::default());
    let round = fell(&smoothed(0.0, None, Pattern::default()), along);
    let plain = fell(&wide, along);
    assert!(round > 0.01, "nothing to tell the profiles by: {round}");
    assert!(plain > 2.0 * round, "a plateau moved {plain} where the falloff moved {round}");
    let barred = smoothed(0.9, Some(&bar), Pattern::default());
    let (off, on) = (fell(&barred, along), fell(&barred, aside));
    assert!(off.abs() < 1.0e-4, "off the image the surface moved {off}");
    assert!(on > 0.5 * plain, "along the image it moved {on}, and {plain} with none");

    // Scales as large as they come, with bare ground between them.
    let scales = Pattern { kind: PatternKind::Scales, scale_mm: 12.0, depth: 1.0 };
    let patterned = smoothed(0.9, None, scales);
    let weight = scales.prepare(1.0, &stamp);
    let (mut bare, mut bare_plain, mut held) = (0.0, 0.0, 0);
    for x in -8..=8 {
        for z in -8..=8 {
            let offset = Vec3::new(x as f32, 0.0, z as f32);
            let towards = (at + offset - centre).normalize();
            let on = centre + towards * out_along(&start, centre, towards);
            let round = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z, Vec3::ZERO];
            if round.iter().all(|&side| weight.weight(on + side) == 0.0) {
                bare += fell(&patterned, offset);
                bare_plain += fell(&wide, offset);
                held += 1;
            }
        }
    }
    assert!(held > 3 && bare < 0.1 * bare_plain, "{bare} of {bare_plain} over {held} places");
}
