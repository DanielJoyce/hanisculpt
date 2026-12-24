// SPDX-License-Identifier: AGPL-3.0-only

//! A stroke under a symmetry carries the image of its pattern to each
//! twin (issue 432): on a body the symmetry maps to itself, what every
//! writer that honours a pattern leaves is its own image under every copy
//! of the symmetry. Mirrors, turns, and both together.
//!
//! The writers: the classic brushes (with a held Smooth's frame), a brush
//! of actions, a layer, the mask's Raise and Blur, and paint. Move and a
//! picture pressed in take no pattern.

use glam::{IVec3, Vec3};

use super::compound::{Actions, Compound, Layer, Profile};
use crate::mask::stroke::MaskStroke;
use crate::paint::stroke::{Lay, Lays, Mode, PaintStroke, Pigment};
use crate::pattern::{Pattern, PatternKind};
use crate::testing::float_in;
use crate::{Brush, BrushDirection, BrushKind, BrushScratch, MaskOp, MirrorAxis, Stamp, Symmetry};
use crate::{Flip, Volume};

/// The ball's middle, which every plane and axis goes through. On the
/// lattice, a voxel a millimetre, so that each copy takes a voxel to a
/// voxel.
const CENTRE: Vec3 = Vec3::splat(48.0);
const BALL: f32 = 30.0;
const RADIUS: f32 = 5.0;

fn ball() -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(CENTRE, BALL);
    volume.take_dirty(&mut Vec::new());
    volume
}

/// What a stroke is laid by.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Writer {
    Classic(BrushKind),
    /// A Smooth whose frame is ended by the caller, as the studio's are.
    HeldSmooth,
    Actions,
    Layer,
    Mask(MaskOp),
    Paint,
}

const WRITERS: [Writer; 9] = [
    Writer::Classic(BrushKind::Draw),
    Writer::Classic(BrushKind::Inflate),
    Writer::Classic(BrushKind::Clay),
    Writer::HeldSmooth,
    Writer::Actions,
    Writer::Layer,
    Writer::Mask(MaskOp::Raise),
    Writer::Mask(MaskOp::Blur),
    Writer::Paint,
];

/// A short stroke on the ball, out along `towards`: three stamps, about
/// two voxels from first to last.
fn stroke(towards: Vec3) -> Vec<Stamp> {
    let side = towards.cross(Vec3::new(0.3, 1.0, -0.2)).normalize();
    (0..3)
        .map(|step| {
            let out = (towards + side * (step as f32 * 0.03)).normalize();
            Stamp::new(CENTRE + out * BALL, out, BrushDirection::Add).with_tangent(side)
        })
        .collect()
}

/// A mask the symmetries all map to itself, for Blur to blur: shells of
/// protection by the sum of the distances along the axes.
fn shells(volume: &mut Volume) {
    volume.edit_mask(IVec3::ZERO, IVec3::splat(96), |voxel, _, _| {
        let apart = (voxel - IVec3::splat(48)).abs();
        if (apart.x + apart.y + apart.z) % 6 < 3 { crate::mask::PROTECTED } else { 0 }
    });
}

/// `stamps` laid by `writer` with `pattern` under `symmetry`.
fn laid(writer: Writer, pattern: Pattern, symmetry: Symmetry, stamps: &[Stamp]) -> Volume {
    let mut volume = ball();
    if writer == Writer::Mask(MaskOp::Blur) {
        shells(&mut volume);
    }
    volume.begin_stroke();
    let mut scratch = BrushScratch::new();
    let classic = |kind| Brush { kind, radius: RADIUS, strength: 0.6, pattern, ..Brush::default() };
    let compound = Compound {
        actions: Actions::of(BrushKind::Draw).expect("Draw is a mix of actions"),
        radius: RADIUS,
        strength: 0.6,
        profile: Profile::default(),
        pattern,
    };
    let mut layer = Layer::new();
    layer.begin(false);
    let mut mask = match writer {
        Writer::Mask(op) => Some(MaskStroke::new(op)),
        _ => None,
    };
    let mut paint = PaintStroke::new();
    paint.begin();
    let red = Pigment { lays: Lays::Colour([200, 30, 20]), opacity: 1.0, mode: Mode::Paint };
    if writer == Writer::HeldSmooth {
        scratch.smooth_by_frames(true);
    }
    for stamp in stamps {
        match writer {
            Writer::Classic(kind) => {
                classic(kind).apply_symmetric(&mut volume, stamp, symmetry, CENTRE, &mut scratch)
            }
            Writer::HeldSmooth => classic(BrushKind::Smooth).apply_symmetric(
                &mut volume,
                stamp,
                symmetry,
                CENTRE,
                &mut scratch,
            ),
            Writer::Actions => {
                compound.apply_symmetric(&mut volume, stamp, None, symmetry, CENTRE, &mut scratch)
            }
            Writer::Layer => compound.lay_symmetric(
                &mut volume,
                stamp,
                None,
                symmetry,
                CENTRE,
                &mut layer,
                &mut scratch,
            ),
            Writer::Mask(_) => mask.as_mut().expect("made above").stamp(
                &classic(BrushKind::Draw),
                &mut volume,
                stamp,
                symmetry,
                CENTRE,
                &mut scratch,
            ),
            Writer::Paint => paint.stamp_symmetric(
                &mut volume,
                &classic(BrushKind::Paint),
                stamp,
                &Lay::loaded(red),
                symmetry,
                CENTRE,
            ),
        }
    }
    scratch.finish_frame(&mut volume);
    let _ = volume.end_stroke();
    volume
}

/// What `writer` wrote at a voxel, as a number.
fn reading(writer: Writer, volume: &Volume, voxel: IVec3) -> f32 {
    match writer {
        Writer::Mask(_) => f32::from(volume.mask().at(voxel)),
        Writer::Paint => f32::from(volume.paint().at(voxel)[3]),
        _ => volume.sample_voxel(voxel),
    }
}

/// The voxel a copy takes `voxel` to. Every copy here takes the lattice to
/// itself, to within the rounding of a turn's sine.
fn image(flip: Flip, voxel: IVec3) -> IVec3 {
    let to = flip.point(voxel.as_vec3());
    let near = to.round();
    assert!((to - near).abs().max_element() < 1.0e-3, "{flip:?} took {voxel} off the lattice");
    near.as_ivec3()
}

/// How far what `writer` left is from its own image: over the voxels
/// round each stamp of the stroke, under every copy of the symmetry, how
/// many differ by more than `tolerance`, and by how much at most.
fn off_its_image(
    writer: Writer,
    volume: &Volume,
    symmetry: Symmetry,
    stamps: &[Stamp],
    tolerance: f32,
) -> (usize, f32) {
    let twins = symmetry.twins(CENTRE);
    let reach = RADIUS.ceil() as i32 + 3;
    let (mut count, mut most) = (0, 0.0_f32);
    for stamp in stamps {
        let middle = stamp.centre.round().as_ivec3();
        for z in -reach..=reach {
            for y in -reach..=reach {
                for x in -reach..=reach {
                    let voxel = middle + IVec3::new(x, y, z);
                    let here = reading(writer, volume, voxel);
                    for flip in twins.copies() {
                        let there = reading(writer, volume, image(*flip, voxel));
                        let apart = (here - there).abs();
                        count += usize::from(apart > tolerance);
                        most = most.max(apart);
                    }
                }
            }
        }
    }
    (count, most)
}

/// How near any copy of the stroke comes to the stroke itself.
///
/// Where a copy overlaps the stamp it was made from, which is what a stamp
/// on a mirror plane of the group does (issue 287 applies both on
/// purpose), the two are laid one after the other, and the image of "this,
/// then its mirror" is "the mirror, then this". A writer that does not
/// commute with itself, as Clay's one-sided blend does not, then leaves a
/// field that is not quite its own image, pattern or no pattern. That is
/// the order of the copies, not the pattern this file is about, so the
/// property is asked only of a stroke whose copies stay clear of it.
fn nearest_copy(symmetry: Symmetry, stamps: &[Stamp]) -> f32 {
    let twins = symmetry.twins(CENTRE);
    let mut nearest = f32::INFINITY;
    for flip in twins.copies() {
        for one in stamps {
            for other in stamps {
                nearest = nearest.min(one.centre.distance(flip.point(other.centre)));
            }
        }
    }
    nearest
}

/// Far enough apart that no voxel one copy writes or reads is written by
/// another: two radii, and the reach of Smooth and Blur past them.
const CLEAR: f32 = 2.0 * RADIUS + 4.0;

/// How many voxels round the stamps two volumes differ at, by more than
/// `writer`'s tolerance.
fn differs(writer: Writer, one: &Volume, other: &Volume, stamps: &[Stamp]) -> usize {
    let reach = RADIUS.ceil() as i32 + 3;
    let mut count = 0;
    for stamp in stamps {
        let middle = stamp.centre.round().as_ivec3();
        for z in -reach..=reach {
            for y in -reach..=reach {
                for x in -reach..=reach {
                    let voxel = middle + IVec3::new(x, y, z);
                    let apart = reading(writer, one, voxel) - reading(writer, other, voxel);
                    count += usize::from(apart.abs() > tolerance(writer));
                }
            }
        }
    }
    count
}

/// What each writer's image may be off by: the rounding of a twin's
/// centre, carried to the mirror's place (`2 * CENTRE - c` is not exact),
/// moves what is laid by a few millionths of a voxel. The mask and paint
/// are bytes, and a weight on a byte's rounding edge goes either way.
fn tolerance(writer: Writer) -> f32 {
    match writer {
        Writer::Mask(_) | Writer::Paint => 1.0,
        _ => 1.0e-3,
    }
}

fn mirrors(x: bool, y: bool, z: bool) -> Symmetry {
    Symmetry::OFF
        .with_axis(MirrorAxis::X, x)
        .with_axis(MirrorAxis::Y, y)
        .with_axis(MirrorAxis::Z, z)
}

/// Every set of planes, and turns on their own and with planes, on each
/// axis. Only the turns that take the lattice to itself: two and four.
fn symmetries() -> Vec<(String, Symmetry)> {
    let mut all = Vec::new();
    for set in 1..8 {
        let symmetry = mirrors(set & 1 != 0, set & 2 != 0, set & 4 != 0);
        all.push((symmetry.label(), symmetry));
    }
    for axis in MirrorAxis::ALL {
        for copies in [2, 4] {
            for planes in [mirrors(false, false, false), mirrors(true, false, false)] {
                let symmetry = planes.with_radial(copies, axis);
                all.push((symmetry.label(), symmetry));
            }
        }
    }
    all
}

/// Asymmetric under every plane and turn: the patterns that read the
/// world in three dimensions, in a plane, and along the stroke.
const KINDS: [PatternKind; 5] = [
    PatternKind::Noise,
    PatternKind::Scales,
    PatternKind::Hair,
    PatternKind::Weave,
    PatternKind::Cracks,
];

/// Under one plane, X, the pattern of each kind is carried to the twin as
/// its mirror image by every writer; and the stroke left with no pattern
/// is its own image too, which is what says the fixture is fair.
#[test]
fn a_mirrored_stroke_carries_the_mirror_image_of_its_pattern() {
    let stamps = stroke(Vec3::new(0.62, 0.5, 0.6).normalize());
    let symmetry = Symmetry::X;
    assert!(nearest_copy(symmetry, &stamps) > CLEAR, "the fixture's copies overlap");
    let mut wrong = Vec::new();
    for writer in WRITERS {
        let plain = laid(writer, Pattern::default(), symmetry, &stamps);
        let (count, most) = off_its_image(writer, &plain, symmetry, &stamps, tolerance(writer));
        assert_eq!(count, 0, "{writer:?} with no pattern is off its image by {most}");
        for kind in KINDS {
            let pattern = Pattern { kind, scale_mm: 4.0, depth: 1.0 };
            let volume = laid(writer, pattern, symmetry, &stamps);
            // Control: the pattern did something here.
            assert!(
                differs(writer, &volume, &plain, &stamps) > 20,
                "{writer:?} {kind}: the pattern changed nothing"
            );
            let (count, most) =
                off_its_image(writer, &volume, symmetry, &stamps, tolerance(writer));
            if count > 0 {
                wrong.push(format!("{writer:?} {kind}: {count} voxels, by {most} at most"));
            }
        }
    }
    assert!(wrong.is_empty(), "off the mirror image:\n{}", wrong.join("\n"));
}

/// Every writer under every symmetry, the patterns taken in turn. The
/// property below draws its stroke at random, and a plane and four turns
/// together (planes 45 degrees apart) leave it so little room clear of
/// its copies that it seldom draws one; here a stroke is found for each.
#[test]
fn every_writer_under_every_symmetry_carries_the_image_of_its_pattern() {
    // Its permutations: off every plane of every symmetry here by at
    // least a third of the ball's radius, for one of them or another.
    let (a, b, c) = (0.85, 0.5, 0.35);
    let ways = [(a, b, c), (a, c, b), (b, a, c), (b, c, a), (c, a, b), (c, b, a)];
    let mut wrong = Vec::new();
    for (index, (name, symmetry)) in symmetries().into_iter().enumerate() {
        let stamps = ways
            .iter()
            .map(|&(x, y, z)| stroke(Vec3::new(x, y, z).normalize()))
            .find(|stamps| nearest_copy(symmetry, stamps) > CLEAR)
            .unwrap_or_else(|| panic!("no stroke clear of its copies under {name}"));
        for (turn, writer) in WRITERS.into_iter().enumerate() {
            let kind = KINDS[(index + turn) % KINDS.len()];
            // Not a scale that divides the lattice. At 5.0 a weave cell's
            // edge falls exactly on a voxel (50 / 5 = 10.0), and a turn's
            // rounding (a quarter turn's cosine is -4.4e-8 in f32, not 0)
            // reads 49.99999 there and floors it into the cell before: an
            // edge one voxel off on a turned copy, measured at up to 936
            // voxel pairs. The rounding of the turn, not the image.
            let pattern = Pattern { kind, scale_mm: 4.7, depth: 0.8 };
            let volume = laid(writer, pattern, symmetry, &stamps);
            let (count, most) =
                off_its_image(writer, &volume, symmetry, &stamps, tolerance(writer));
            if count > 0 {
                wrong.push(format!("{writer:?} {kind} under {name}: {count} voxels, by {most}"));
            }
        }
    }
    assert!(wrong.is_empty(), "off the image:\n{}", wrong.join("\n"));
}

/// A pattern with a feature size of 0 or less is off (`Pattern::is_off`):
/// every writer lays with it, mirrored or not, exactly what it lays with
/// no pattern at all, as each writer's own check did before the twin was
/// carried into `Pattern::prepare`.
#[test]
fn a_pattern_with_no_feature_size_lays_what_no_pattern_lays() {
    let stamps = stroke(Vec3::new(0.62, 0.5, 0.6).normalize());
    let mut wrong = Vec::new();
    for symmetry in [Symmetry::OFF, Symmetry::X] {
        for writer in WRITERS {
            let plain = laid(writer, Pattern::default(), symmetry, &stamps);
            for scale_mm in [0.0, -1.0] {
                for kind in [PatternKind::Hair, PatternKind::Weave] {
                    let pattern = Pattern { kind, scale_mm, depth: 1.0 };
                    assert!(pattern.is_off());
                    let volume = laid(writer, pattern, symmetry, &stamps);
                    let reach = RADIUS.ceil() as i32 + 3;
                    let mut count = 0;
                    for flip in symmetry.twins(CENTRE).iter() {
                        for stamp in &stamps {
                            let middle = flip.point(stamp.centre).round().as_ivec3();
                            for z in -reach..=reach {
                                for y in -reach..=reach {
                                    for x in -reach..=reach {
                                        let voxel = middle + IVec3::new(x, y, z);
                                        let one = reading(writer, &volume, voxel);
                                        let other = reading(writer, &plain, voxel);
                                        count += usize::from(one.to_bits() != other.to_bits());
                                    }
                                }
                            }
                        }
                    }
                    if count > 0 {
                        wrong.push(format!(
                            "{writer:?} {kind} at {scale_mm} mm, {}: {count} voxels",
                            symmetry.label()
                        ));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "laid a pattern that is off:\n{}", wrong.join("\n"));
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(48))]

    /// Any writer, any pattern, any of the symmetries, a stroke anywhere
    /// its copies stay clear of it ([`nearest_copy`]): what is left is its
    /// own image under every copy.
    #[test]
    fn a_stroke_under_any_symmetry_carries_the_image_of_its_pattern(
        writer in 0..WRITERS.len(),
        kind in 0..KINDS.len(),
        scale in float_in(4.0..=9.0),
        depth in float_in(0.3..=1.0),
        which in 0..symmetries().len(),
        towards in proptest::array::uniform3(float_in(0.1..=1.0)),
    ) {
        let (writer, kind) = (WRITERS[writer], KINDS[kind]);
        let (name, symmetry) = &symmetries()[which];
        let stamps = stroke(Vec3::from(towards).normalize());
        proptest::prop_assume!(nearest_copy(*symmetry, &stamps) > CLEAR);
        let pattern = Pattern { kind, scale_mm: scale, depth };
        let volume = laid(writer, pattern, *symmetry, &stamps);
        let (count, most) = off_its_image(writer, &volume, *symmetry, &stamps, tolerance(writer));
        proptest::prop_assert_eq!(
            count, 0, "{:?} {} under {}: off its image by {} at most", writer, kind, name, most
        );
    }
}
