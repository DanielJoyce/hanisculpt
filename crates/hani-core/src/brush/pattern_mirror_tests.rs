// SPDX-License-Identifier: AGPL-3.0-only

//! A stroke under a symmetry carries the image of its pattern (issue 432)
//! and of the picture on its tip (issue 593) to each twin: on a body the
//! symmetry maps to itself, what every writer that honours them leaves is
//! its own image under every copy of the symmetry. Mirrors, turns, and both
//! together, and from the stroke's first stamp, which has no tangent.
//!
//! The writers: the classic brushes (with a held Smooth's frame), a brush
//! of actions (with a held Smooth's frame), a layer, the mask's Raise and
//! Blur, and paint. Move and a picture pressed in take no pattern, and only
//! a brush of actions has a tip.

use glam::{IVec3, Vec3};

use super::alpha::Alpha;
use super::compound::{Actions, Compound, Layer, Profile};
use crate::mask::stroke::MaskStroke;
use crate::paint::mirror::VoxelFlip;
use crate::paint::stroke::{Lay, Mode, PaintStroke, Pigment};
use crate::pattern::{Pattern, PatternKind};
use crate::symmetry_frames::SymmetryFrame;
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
    /// A brush of the one action Smooth, its frame ended by the caller: its
    /// stamps are kept, tip and all, and laid when the frame ends.
    HeldActions,
    Layer,
    Mask(MaskOp),
    Paint,
}

/// The writers that a tip's picture is laid by.
const TIPPED: [Writer; 3] = [Writer::Actions, Writer::HeldActions, Writer::Layer];

const WRITERS: [Writer; 10] = [
    Writer::Classic(BrushKind::Draw),
    Writer::Classic(BrushKind::Inflate),
    Writer::Classic(BrushKind::Clay),
    Writer::HeldSmooth,
    Writer::Actions,
    Writer::HeldActions,
    Writer::Layer,
    Writer::Mask(MaskOp::Raise),
    Writer::Mask(MaskOp::Blur),
    Writer::Paint,
];

/// A short stroke on the ball, out along `towards`: three stamps, about
/// two voxels from first to last. The first has not travelled, and has no
/// tangent.
fn stroke(towards: Vec3) -> Vec<Stamp> {
    stroke_along(towards, towards.cross(Vec3::new(0.3, 1.0, -0.2)).normalize())
}

/// [`stroke`], drawn towards `side`.
fn stroke_along(towards: Vec3, side: Vec3) -> Vec<Stamp> {
    (0..3)
        .map(|step| {
            let out = (towards + side * (step as f32 * 0.03)).normalize();
            let stamp = Stamp::new(CENTRE + out * BALL, out, BrushDirection::Add);
            if step == 0 { stamp } else { stamp.with_tangent(side) }
        })
        .collect()
}

/// A picture that is its own image under no reflection and no turn: higher
/// to the right than to the left, and to the top than to the bottom, by
/// different amounts.
fn lopsided() -> Alpha {
    const SIZE: usize = 24;
    let heights: Vec<f32> = (0..SIZE * SIZE)
        .map(|index| {
            let (column, row) = ((index % SIZE) as f32, (index / SIZE) as f32);
            0.1 + (0.6 * column + 0.25 * (SIZE as f32 - row)) / SIZE as f32
        })
        .collect();
    Alpha::from_heights(SIZE, SIZE, &heights).expect("a square of finite heights")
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
    laid_with(writer, pattern, None, symmetry, stamps)
}

/// [`laid`], with a picture on the tip of a writer that takes one.
fn laid_with(
    writer: Writer,
    pattern: Pattern,
    tip: Option<&Alpha>,
    symmetry: Symmetry,
    stamps: &[Stamp],
) -> Volume {
    assert!(tip.is_none() || TIPPED.contains(&writer), "{writer:?} takes no tip");
    let mut volume = ball();
    if writer == Writer::Mask(MaskOp::Blur) {
        shells(&mut volume);
    }
    volume.begin_stroke();
    let mut scratch = BrushScratch::new();
    let classic = |kind| Brush { kind, radius: RADIUS, strength: 0.6, pattern, ..Brush::default() };
    let made_of = if writer == Writer::HeldActions { BrushKind::Smooth } else { BrushKind::Draw };
    let compound = Compound {
        actions: Actions::of(made_of).expect("a mix of actions"),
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
    let red = Pigment { colour: [200, 30, 20], opacity: 1.0, mode: Mode::Paint, ..Pigment::PLAIN };
    if matches!(writer, Writer::HeldSmooth | Writer::HeldActions) {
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
            Writer::Actions | Writer::HeldActions => {
                compound.apply_symmetric(&mut volume, stamp, tip, symmetry, CENTRE, &mut scratch)
            }
            Writer::Layer => compound.lay_symmetric(
                &mut volume,
                stamp,
                tip,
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
            // A scale that divides the lattice: a weave cell's edge falls
            // exactly on a voxel (50 / 5 = 10.0), and is on its image only if
            // the voxel is read at its very place (issue 605). By a quarter
            // turn's cosine of -4.4e-8 it was read at 49.99999, in the cell
            // before: up to 936 voxel pairs were off by a voxel at that edge.
            let pattern = Pattern { kind, scale_mm: 5.0, depth: 0.8 };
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

/// And in a body's own frame, wherever the gizmo has carried it and whatever
/// the voxel's size: a copy reads each voxel's pattern as the voxel it is the
/// image of does, to the bit. The frame's origin is a rounding off the
/// lattice after a turn about a pivot that is not it, so an edge of the weave
/// was read a cell over in one turn in seven (found in review of issue 605).
#[test]
fn a_frame_the_gizmo_carried_reads_the_pattern_voxel_for_voxel() {
    use crate::similarity::Similarity;
    let pattern = Pattern { kind: PatternKind::Weave, scale_mm: 1.25, depth: 0.8 };
    let (mut read, mut beside, mut wrong) = (0, 0, Vec::new());
    for size in [0.25, 0.3, 0.1] {
        for step in 0..60_i32 {
            let place = |by: [i32; 3]| (IVec3::from_array(by) * step % 200 - 100).as_vec3() * size;
            let (middle, pivot) = (place([37, 53, 71]), place([29, 11, 47]));
            let turn = glam::Quat::from_axis_angle(
                [Vec3::X, Vec3::Y, Vec3::Z][step as usize % 3],
                std::f32::consts::FRAC_PI_2,
            );
            let frame = SymmetryFrame::IDENTITY
                .moved(Similarity::moving(middle))
                .moved(Similarity::about(pivot, turn, Vec3::ONE, Vec3::ZERO));
            for symmetry in [Symmetry::X, Symmetry::OFF.with_radial(4, MirrorAxis::Y)] {
                let normal = Vec3::new(0.62, 0.5, 0.6).normalize();
                let stamp = Stamp::new(frame.origin + normal * 7.0, normal, BrushDirection::Add);
                let own = pattern.prepare(size, &stamp);
                let near = (stamp.centre / size).round().as_ivec3();
                for twin in symmetry.in_frame(frame).twins(Vec3::ZERO).stamps(&stamp).skip(1) {
                    let flip = VoxelFlip::of(twin.twin, size).expect("voxels to voxels");
                    let copied = pattern.prepare(size, &twin);
                    for along in 0..60 {
                        let voxel = near + IVec3::new(along % 5, along / 5, along % 7);
                        let there = flip.image(voxel).as_vec3() * size;
                        let voxel = voxel.as_vec3() * size;
                        read += 1;
                        beside += usize::from(twin.twin.inverse().point(there) != voxel);
                        if own.weight(voxel).to_bits() != copied.weight(there).to_bits() {
                            wrong.push((size, step, voxel));
                        }
                    }
                }
            }
        }
    }
    // Control: by the map alone, many are read beside their voxel.
    assert!(beside > read / 10, "{beside} of {read} read beside their voxel");
    assert!(wrong.is_empty(), "{} of {read}, the first {:?}", wrong.len(), wrong[0]);
}

/// The picture on a tip lies on each copy as its image there, under every
/// symmetry, alone and together with a pattern (issue 593). The frame it is
/// read by was made of the copy's own normal and tangent by a cross product,
/// which a reflection turns over: under X alone, 1458 voxels of this stroke
/// by a brush of actions were off their image, by up to 0.21 of a voxel.
#[test]
fn every_tip_under_every_symmetry_is_carried_as_its_image() {
    let picture = lopsided();
    let (a, b, c) = (0.85, 0.5, 0.35);
    let ways = [(a, b, c), (a, c, b), (b, a, c), (b, c, a), (c, a, b), (c, b, a)];
    let mut wrong = Vec::new();
    for (name, symmetry) in symmetries() {
        let stamps = ways
            .iter()
            .map(|&(x, y, z)| stroke(Vec3::new(x, y, z).normalize()))
            .find(|stamps| nearest_copy(symmetry, stamps) > CLEAR)
            .unwrap_or_else(|| panic!("no stroke clear of its copies under {name}"));
        for writer in TIPPED {
            for pattern in
                [Pattern::default(), Pattern { kind: PatternKind::Hair, scale_mm: 4.7, depth: 0.8 }]
            {
                let volume = laid_with(writer, pattern, Some(&picture), symmetry, &stamps);
                // Control: the picture did something here.
                let plain = laid(writer, pattern, symmetry, &stamps);
                assert!(
                    differs(writer, &volume, &plain, &stamps) > 20,
                    "{writer:?} under {name}: the picture changed nothing"
                );
                let (count, most) =
                    off_its_image(writer, &volume, symmetry, &stamps, tolerance(writer));
                if count > 0 {
                    let kind = pattern.kind;
                    wrong.push(format!("{writer:?} {kind} under {name}: {count}, by {most}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "off the image:\n{}", wrong.join("\n"));
}

/// The first stamp of a stroke has no tangent, and which way round its
/// picture lies is a choice: the same choice, carried, on every copy.
#[test]
fn a_tip_that_has_not_travelled_is_carried_as_its_image() {
    let picture = lopsided();
    let mut wrong = Vec::new();
    for axis in MirrorAxis::ALL {
        let symmetry = Symmetry::OFF.with_axis(axis, true);
        let first = &stroke(Vec3::new(0.62, 0.5, 0.6).normalize())[..1];
        assert_eq!(first[0].tangent, Vec3::ZERO);
        for writer in TIPPED {
            let volume = laid_with(writer, Pattern::default(), Some(&picture), symmetry, first);
            let (count, most) = off_its_image(writer, &volume, symmetry, first, tolerance(writer));
            if count > 0 {
                wrong.push(format!("{writer:?} across {}: {count}, by {most}", axis.label()));
            }
        }
    }
    assert!(wrong.is_empty(), "off the image:\n{}", wrong.join("\n"));
}

/// A stroke on the plane itself: the stamp and its copy lie one over the
/// other, and what the two leave is its own image across the plane, to
/// within what the order of the two makes of it with no picture at all
/// ([`nearest_copy`]; nothing for a stroke along the plane, and at most
/// 0.018 of a voxel here for one drawn off it).
#[test]
fn a_tip_on_the_plane_leaves_its_own_image() {
    let picture = lopsided();
    let mut wrong = Vec::new();
    for axis in MirrorAxis::ALL {
        let symmetry = Symmetry::OFF.with_axis(axis, true);
        let off = match axis {
            MirrorAxis::X => Vec3::X,
            MirrorAxis::Y => Vec3::Y,
            MirrorAxis::Z => Vec3::Z,
        };
        // Out along the plane, and drawn along it and then across it.
        let towards = (Vec3::new(0.62, 0.5, 0.6) * (Vec3::ONE - off)).normalize();
        for side in [towards.cross(off), off] {
            let stamps = stroke_along(towards, side);
            for writer in TIPPED {
                let plain = laid(writer, Pattern::default(), symmetry, &stamps);
                let (_, order) =
                    off_its_image(writer, &plain, symmetry, &stamps, tolerance(writer));
                let volume =
                    laid_with(writer, Pattern::default(), Some(&picture), symmetry, &stamps);
                let allowed = tolerance(writer) + order;
                let (count, most) = off_its_image(writer, &volume, symmetry, &stamps, allowed);
                if count > 0 {
                    wrong.push(format!(
                        "{writer:?} across {} drawn {side}: {count}, by {most} (plain {order})",
                        axis.label()
                    ));
                }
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

    /// The same of the picture on a tip, with a pattern beside it and
    /// without, and of a stroke drawn any way across the ball.
    #[test]
    fn a_tip_under_any_symmetry_is_carried_as_its_image(
        writer in 0..TIPPED.len(),
        depth in proptest::option::of(float_in(0.3..=1.0)),
        which in 0..symmetries().len(),
        towards in proptest::array::uniform3(float_in(0.1..=1.0)),
        turned in float_in(0.0..=std::f32::consts::TAU),
    ) {
        let writer = TIPPED[writer];
        let (name, symmetry) = &symmetries()[which];
        let towards = Vec3::from(towards).normalize();
        let side = glam::Quat::from_axis_angle(towards, turned) * towards.any_orthonormal_vector();
        let stamps = stroke_along(towards, side);
        proptest::prop_assume!(nearest_copy(*symmetry, &stamps) > CLEAR);
        let pattern = match depth {
            Some(depth) => Pattern { kind: PatternKind::Hair, scale_mm: 4.7, depth },
            None => Pattern::default(),
        };
        let volume = laid_with(writer, pattern, Some(&lopsided()), *symmetry, &stamps);
        let (count, most) = off_its_image(writer, &volume, *symmetry, &stamps, tolerance(writer));
        proptest::prop_assert_eq!(
            count, 0, "{:?} {} under {}: off its image by {} at most", writer, pattern.kind, name, most
        );
    }
}
