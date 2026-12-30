// SPDX-License-Identifier: AGPL-3.0-only

//! The optimisation that lets a large brush cost less than its bounding box:
//! bricks it can prove it would not change are never read, never made dense
//! and never written.
//!
//! Everything here is about that proof. An optimisation that changes the
//! sculpt is a bug, and this one would fail quietly if it were wrong -- a dent
//! that does not appear, on one brush, in one direction, only when the surface
//! happens to sit a couple of bricks away.

use super::*;
use crate::brick::{BRICK_DIM, Brick, BrickCoord, INSIDE, OUTSIDE, brick_index};
use crate::brush::FalloffCurve;
use crate::mask::PROTECTED;
use crate::testing::{
    Kept, assert_marked_no_more_than, assert_marked_where_drawn_differently, assert_same_field,
    meshes,
};

/// Every FIELD brush, both ways round the stroke, which is the grid the
/// claims in [`Brush::leaves_constant_alone`] are made over.
///
/// Paint is left out because it has no field path to make claims about:
/// `apply` refuses it (`a_paint_sent_to_the_stamp_road_is_refused`).
fn every_brush() -> impl Iterator<Item = (BrushKind, BrushDirection)> {
    BrushKind::ALL
        .into_iter()
        .filter(|kind| *kind != BrushKind::Paint)
        .flat_map(|kind| [BrushDirection::Add, BrushDirection::Subtract].map(move |d| (kind, d)))
}

/// A stamp with everything the directional brushes need filled in, so no
/// brush passes a test by declining to do anything.
fn stamp_at(centre: Vec3, normal: Vec3, direction: BrushDirection) -> Stamp {
    Stamp::new(centre, normal, direction).with_tangent(normal.cross(Vec3::Z).normalize_or(Vec3::Y))
}

/// A solid half space, `x <= surface`, over a block of bricks wide enough
/// that whole bricks of interior and whole bricks of empty space both sit
/// two bricks clear of the one the surface passes through.
///
/// A sphere small enough to test with quickly cannot arrange that. A brick
/// is 32 voxels and the halo disqualifies the brick next to the surface, so
/// a stamp has to reach two of them before it finds a constant it is
/// allowed to skip. The slab puts that within a radius the test can afford
/// to run, and every dense brick in it is the same brick, so building one
/// and cloning it costs nothing instead of a million evaluations.
pub(in crate::brush) fn slab(surface: f32) -> Volume {
    let mut volume = Volume::new(1.0);
    let span = -1..=7;
    let mut transition: Option<Brick> = None;

    for z in span.clone() {
        for y in span.clone() {
            for x in span.clone() {
                let coord = BrickCoord::new(x, y, z);
                let origin = coord.origin();
                let near = origin.x as f32 - surface;
                let far = (origin.x + BRICK_DIM as i32 - 1) as f32 - surface;
                if far <= INSIDE {
                    volume.insert_brick(coord, Brick::Uniform(INSIDE));
                } else if near >= OUTSIDE {
                    // Left absent, which already reads as OUTSIDE.
                } else {
                    let brick = transition.get_or_insert_with(|| {
                        let mut brick = Brick::dense_filled(0.0);
                        let data = brick.make_dense();
                        for vz in 0..BRICK_DIM {
                            for vy in 0..BRICK_DIM {
                                for vx in 0..BRICK_DIM {
                                    data[brick_index(vx, vy, vz)] = ((origin.x + vx as i32) as f32
                                        - surface)
                                        .clamp(INSIDE, OUTSIDE);
                                }
                            }
                        }
                        brick
                    });
                    volume.insert_brick(coord, brick.clone());
                }
            }
        }
    }
    volume.take_dirty(&mut Vec::new());
    volume
}

/// Where the surface sits in [`slab`], and the three places a stamp is put
/// against it: on the surface, two bricks into the solid, and two bricks
/// out into the empty side.
const SURFACE: f32 = 3.0 * BRICK_DIM as f32;
const STAND_OFF: f32 = 44.0;

/// How many bricks one stamp visits, with and without the skipping.
fn visits(brush: Brush, at: Vec3, direction: BrushDirection) -> (usize, usize) {
    let mut with = slab(SURFACE);
    brush.stamp_or_drag_where(
        &mut with,
        &stamp_at(at, Vec3::X, direction),
        &mut BrushScratch::new(),
        Skipping::On,
    );
    let mut without = slab(SURFACE);
    brush.stamp_or_drag_where(
        &mut without,
        &stamp_at(at, Vec3::X, direction),
        &mut BrushScratch::new(),
        Skipping::Off,
    );
    (with.last_visited_bricks(), without.last_visited_bricks())
}

#[test]
fn a_saturated_field_is_left_alone_by_every_brush_that_says_so() {
    // The claim under test, stated the other way round: wherever
    // `leaves_constant_alone` answers yes, running the stamp anyway must
    // change nothing at all. Checked with the skipping switched OFF, so it
    // is the brush arithmetic being measured and not the shortcut agreeing
    // with itself.
    let centre = Vec3::splat(BRICK_DIM as f32 * 2.5);
    let mut ever_changed = false;

    for value in [INSIDE, OUTSIDE] {
        for (kind, direction) in every_brush() {
            // A block of bricks all holding one value. OUTSIDE is what an
            // absent brick already reads as, so leaving them out is the
            // same field and covers the absent case as well.
            let build = || {
                let mut volume = Volume::new(1.0);
                if value != OUTSIDE {
                    for z in 0..5 {
                        for y in 0..5 {
                            for x in 0..5 {
                                volume
                                    .insert_brick(BrickCoord::new(x, y, z), Brick::Uniform(value));
                            }
                        }
                    }
                }
                volume
            };

            let mut volume = build();
            let brush = Brush { kind, radius: 12.0, strength: 0.9, ..Brush::default() };
            brush.stamp_or_drag_where(
                &mut volume,
                &stamp_at(centre, Vec3::X, direction),
                &mut BrushScratch::new(),
                Skipping::Off,
            );

            let untouched = build();
            let claim = brush.leaves_constant_alone(value, direction);
            if claim {
                assert_same_field(
                    &volume,
                    &untouched,
                    &format!("{kind} {direction:?} claims it leaves a field of {value} alone"),
                );
            } else {
                ever_changed |= volume.brick_count() != untouched.brick_count();
            }
        }
    }

    assert!(
        ever_changed,
        "no brush changed a saturated field at all, so this test cannot tell a mistake \
         from a pass"
    );
}

#[test]
fn skipping_leaves_the_same_field_and_the_same_undo_entry() {
    // Bit for bit, every brush, both directions.
    //
    // Two stamps against the slab. The first sits on the surface, where the
    // ball reaches two bricks into the solid and the deep ones are a
    // constant the resampling brushes can skip. The second stands off in
    // the empty side, where the far ones are a constant of the other sign.
    // Between them every branch of `leaves_constant_alone` is reached with
    // a real stamp behind it.
    let stamps = [
        Vec3::new(SURFACE, 100.0, 100.0),
        Vec3::new(SURFACE - STAND_OFF, 100.0, 100.0),
        Vec3::new(SURFACE + STAND_OFF, 100.0, 100.0),
    ];

    for (kind, direction) in every_brush() {
        let brush = Brush { kind, radius: 48.0, strength: 0.5, ..Brush::default() };

        let run = |skipping| {
            let mut volume = slab(SURFACE);
            volume.begin_stroke();
            let mut scratch = BrushScratch::new();
            // So that the bricks counted are each stamp's own: Smooth's
            // wider move plans its bricks from the field alone, whatever
            // `skipping` is, and is written at the frame's end.
            scratch.smooth_by_frames(true);
            let mut visited = 0;
            for at in stamps {
                brush.stamp_or_drag_where(
                    &mut volume,
                    &stamp_at(at, Vec3::X, direction),
                    &mut scratch,
                    skipping,
                );
                visited += volume.last_visited_bricks();
            }
            scratch.finish_frame(&mut volume);
            (volume, visited)
        };

        let (mut skipped, visited_when_skipping) = run(Skipping::On);
        let (mut whole, visited_when_not) = run(Skipping::Off);

        // Correctness first. Skipping that changes the sculpt is a bug;
        // skipping that saves nothing is only a missed optimisation, and
        // checking the cheap-but-less-important property first would hide
        // the expensive-but-vital one.
        assert_same_field(&skipped, &whole, &format!("{kind} {direction:?}"));
        assert!(
            visited_when_skipping < visited_when_not,
            "{kind} {direction:?} skipped nothing: {visited_when_skipping} bricks either way"
        );

        match (skipped.end_stroke(), whole.end_stroke()) {
            (Some(a), Some(b)) => {
                assert_eq!(a.len(), b.len(), "{kind} {direction:?} recorded a different undo");
                assert_eq!(a.bytes(), b.bytes(), "{kind} {direction:?} undo entry differs");
            }
            (None, None) => {}
            (a, b) => panic!(
                "{kind} {direction:?} recorded an undo entry one way and not the other: \
                 {} against {}",
                a.is_some(),
                b.is_some()
            ),
        }
    }
}

#[test]
fn a_stroke_of_overlapping_stamps_survives_the_skipping() {
    // The single stamp cases above cannot catch a brick that is safely
    // skipped once and then has to be picked up again when a later stamp
    // moves the surface into it. Cheap enough at a small radius to run as
    // a real stroke.
    for (kind, direction) in every_brush() {
        let brush = Brush { kind, radius: 9.0, strength: 0.8, ..Brush::default() };
        let run = |skipping| {
            let mut volume = Volume::new(1.0);
            volume.seed_sphere(Vec3::splat(48.0), 30.0);
            volume.take_dirty(&mut Vec::new());
            volume.begin_stroke();
            let mut scratch = BrushScratch::new();
            for step in 0..24 {
                let angle = step as f32 / 24.0 * std::f32::consts::TAU;
                let at = Vec3::splat(48.0) + Vec3::new(angle.cos(), angle.sin(), 0.35) * 30.0;
                let normal = volume.gradient_world(at);
                brush.stamp_or_drag_where(
                    &mut volume,
                    &stamp_at(at, normal, direction),
                    &mut scratch,
                    skipping,
                );
            }
            volume
        };

        let mut skipped = run(Skipping::On);
        let mut whole = run(Skipping::Off);
        assert_same_field(&skipped, &whole, &format!("{kind} {direction:?} over a stroke"));
        assert_eq!(
            skipped.end_stroke().map(|edit| (edit.len(), edit.bytes())),
            whole.end_stroke().map(|edit| (edit.len(), edit.bytes())),
            "{kind} {direction:?} recorded a different undo entry over a stroke"
        );
    }
}

/// The same over a stroke of stamps big enough to have bricks with
/// detail in them to settle voxels of (`volume/settled.rs`), which the
/// stroke above is too small for: a voxel settled for one stamp has to be
/// picked up again when a later stamp moves the surface towards it.
#[test]
fn a_stroke_of_big_overlapping_stamps_survives_the_settled_voxels() {
    let mut settled_some = 0;
    let ball = || {
        let mut volume = Volume::new(1.0);
        volume.seed_sphere(Vec3::splat(80.0), 60.0);
        volume
    };
    let drawn_before = meshes(&ball());
    let start = Kept::of(&ball());
    for (kind, direction) in every_brush() {
        let brush = Brush { kind, radius: 22.0, strength: 0.8, ..Brush::default() };
        let run = |skipping| {
            let mut volume = ball();
            volume.take_dirty(&mut Vec::new());
            volume.begin_stroke();
            let mut scratch = BrushScratch::new();
            let mut settled = 0;
            for step in 0..10 {
                let angle = step as f32 / 40.0 * std::f32::consts::TAU;
                let at = Vec3::splat(80.0) + Vec3::new(angle.cos(), angle.sin(), 0.35) * 60.0;
                let normal = volume.gradient_world(at);
                brush.stamp_or_drag_where(
                    &mut volume,
                    &stamp_at(at, normal, direction),
                    &mut scratch,
                    skipping,
                );
                settled += volume.last_plan().bricks_settled;
            }
            let mut dirty = Vec::new();
            volume.take_dirty(&mut dirty);
            dirty.sort_unstable();
            (volume, dirty, settled)
        };

        let (mut skipped, skipped_dirty, settled) = run(Skipping::On);
        let (mut whole, whole_dirty, none) = run(Skipping::Off);
        assert_eq!(none, 0, "{kind} {direction:?}: the comparison settled voxels too");
        assert_same_field(&skipped, &whole, &format!("{kind} {direction:?} over a big stroke"));
        assert_eq!(
            skipped.end_stroke().map(|edit| (edit.len(), edit.bytes())),
            whole.end_stroke().map(|edit| (edit.len(), edit.bytes())),
            "{kind} {direction:?} recorded a different undo entry over a big stroke"
        );
        assert_eq!(
            skipped_dirty, whole_dirty,
            "{kind} {direction:?} left different bricks to remesh"
        );
        // And what the marks are for: no brick is left with the mesh
        // it had that the stroke changed, the crease shading with the
        // rest; and none is meshed again that reads nothing it changed.
        let reached = start.boxes(&whole).reached();
        assert_marked_no_more_than(&reached, &whole_dirty, &format!("{kind} {direction:?}"));
        for (volume, dirty, way) in
            [(&skipped, &skipped_dirty, "skipping"), (&whole, &whole_dirty, "visiting")]
        {
            assert_marked_where_drawn_differently(
                &drawn_before,
                &meshes(volume),
                dirty,
                &format!("{kind} {direction:?} over a big stroke, {way}"),
            );
        }
        settled_some += usize::from(settled > 0);
    }
    assert!(settled_some >= 6, "only {settled_some} of the runs settled any voxel");
}

/// A brush a run of voxels at a time (`brush/runs.rs`) is that brush a
/// voxel at a time, to the bit: each of upstream's six, each falloff,
/// both ways, at a voxel size that is a power of two and at one that is
/// not, on a ball that is not on the lattice, with a brick under a mask
/// that lets half through and one under a mask that lets nothing
/// through, over a stroke of stamps that overlap. With the shortcuts off
/// no run is offered, and that is what it is compared with.
#[test]
fn every_brush_by_runs_is_that_brush() {
    let kinds = [
        BrushKind::Draw,
        BrushKind::Inflate,
        BrushKind::Smooth,
        BrushKind::Pinch,
        BrushKind::Flatten,
        BrushKind::Clay,
    ];
    // Each brush with each falloff, and the way and the voxel size
    // taking turns, so that every pair of them is met.
    for (turn, (kind, falloff)) in
        kinds.into_iter().flat_map(|kind| FalloffCurve::ALL.map(|curve| (kind, curve))).enumerate()
    {
        for half in 0..2 {
            let direction = match (turn + half) % 2 {
                0 => BrushDirection::Add,
                _ => BrushDirection::Subtract,
            };
            let (voxel_size, strength) = [(1.0f32, 0.9f32), (0.3, 0.35)][half];
            let middle = Vec3::new(41.3, 39.9, 44.6) * voxel_size;
            let ball = 31.7 * voxel_size;
            let brush =
                Brush { kind, radius: 19.4 * voxel_size, strength, falloff, ..Brush::default() };
            let run = |skipping| {
                let mut volume = Volume::new(voxel_size);
                volume.seed_sphere(middle, ball);
                // Half through over one brick the stroke crosses, and
                // nothing through over the one beside it.
                let side = BRICK_DIM as i32;
                for (brick, level) in [(IVec3::new(2, 1, 1), 128u8), (IVec3::new(2, 2, 1), 255)] {
                    let origin = BrickCoord(brick).origin();
                    for index in 0..side * side * side {
                        let cell =
                            IVec3::new(index % side, index / side % side, index / (side * side));
                        volume.mask_mut_unrecorded().write(origin + cell, level);
                    }
                }
                volume.mask_mut_unrecorded().collapse();
                volume.take_dirty(&mut Vec::new());
                volume.begin_stroke();
                let mut scratch = BrushScratch::new();
                for step in 0..9 {
                    let angle = step as f32 * 0.21;
                    let towards = Vec3::new(angle.cos(), angle.sin(), 0.3).normalize();
                    let at = middle + towards * ball;
                    brush.stamp_or_drag_where(
                        &mut volume,
                        &stamp_at(at, towards, direction),
                        &mut scratch,
                        skipping,
                    );
                }
                let undo = volume.end_stroke().map(|edit| (edit.len(), edit.bytes()));
                (volume, undo)
            };
            let what = format!("{kind} {falloff:?} {direction:?} at voxel {voxel_size}");
            let before = runs::DONE_BY_RUNS.get();
            let (by_runs, runs_undo) = run(Skipping::On);
            let taken = runs::DONE_BY_RUNS.get() - before;
            let (by_voxels, voxels_undo) = run(Skipping::Off);
            assert_eq!(
                runs::DONE_BY_RUNS.get() - before,
                taken,
                "{what}: the comparison took runs too"
            );
            crate::testing::assert_same_bits(&by_runs, &by_voxels, &what);
            assert_eq!(runs_undo, voxels_undo, "{what}: the undo entry differs");
            assert!(runs_undo.is_some(), "{what}: the stroke changed nothing");
            // The stamps are small enough to be made on this thread,
            // which is where the count is kept.
            #[cfg(target_arch = "x86_64")]
            assert!(taken > 0, "{what}: no voxel was done by a run");
        }
    }
}

#[test]
fn the_constant_skip_reaches_past_what_a_radius_cull_alone_would() {
    // Two things at once. That the constant skip is doing anything at all
    // -- a brush that uses it has to visit strictly fewer bricks than one
    // that cannot, at the same radius in the same place. And that
    // inflate's answer really does turn on the direction: it can leave
    // solid interior alone only while it is adding and empty space alone
    // only while it is carving, and getting that backwards would erode a
    // model from the inside where nobody looks.
    //
    // The control is inflate pushed the way it cannot skip, which is the
    // one brush and direction left with no constant test of any kind, so
    // what it visits is what the radius cull alone leaves behind. Flatten
    // used to serve as that control and no longer can: it proves its own
    // constants against the plane it blends toward. A control has to be
    // something that provably lacks the feature, not something that
    // happens not to have it yet.
    let brush = |kind| Brush { kind, radius: 48.0, strength: 0.5, ..Brush::default() };
    let deep = Vec3::new(SURFACE - STAND_OFF, 100.0, 100.0);
    let clear = Vec3::new(SURFACE + STAND_OFF, 100.0, 100.0);

    for (where_, at, saturating) in [
        ("into the solid", deep, BrushDirection::Add),
        ("out in the open", clear, BrushDirection::Subtract),
    ] {
        let (control, whole) = visits(brush(BrushKind::Inflate), at, saturating.inverted());
        assert!(control < whole, "the radius cull did nothing, so there is no control here");

        // Move is in here too. It proves its constants against the locked
        // copy rather than against the brick's neighbours -- see
        // `MoveStroke` -- but the property being asserted is the same one:
        // a brush that can leave a saturated region alone has to visit
        // strictly fewer bricks than the radius cull alone leaves behind.
        for kind in [
            BrushKind::Draw,
            BrushKind::Smooth,
            BrushKind::Pinch,
            BrushKind::Move,
            BrushKind::Clay,
            BrushKind::Flatten,
        ] {
            let (skipped, _) = visits(brush(kind), at, saturating);
            assert!(
                skipped < control,
                "{kind} {where_}: skipped {skipped} of {control}, so the constant test \
                 bought nothing over the radius cull"
            );
        }

        let (with_grain, _) = visits(brush(BrushKind::Inflate), at, saturating);
        assert!(
            with_grain < control,
            "inflate {where_} should leave a constant it can only push against the clamp \
             alone, and visit less than the same brush pushed the other way"
        );
    }
}

// ------------------------------------------------------- masked skipping

/// A sphere with enough curvature under the stamp that every one of the
/// seven brushes has something to do there.
///
/// [`slab`] cannot serve: its field is linear, so smooth's neighbour
/// average, flatten's plane and a tangential Move warp all hand a voxel its
/// own value straight back, and a control that asks "did the unmasked stamp
/// change anything" would fail on three brushes for reasons that have
/// nothing to do with masking.
fn ball() -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::splat(48.0), 30.0);
    volume.take_dirty(&mut Vec::new());
    volume
}

/// A point on [`ball`]'s surface, chosen off the axes so the stamp box
/// straddles brick boundaries in two dimensions.
const ON_THE_BALL: Vec3 = Vec3::new(66.0, 72.0, 48.0);

/// Every voxel of every brick the inclusive box touches, set to whatever
/// `protection` says for that voxel.
///
/// WHOLE bricks, and that is the point rather than convenience: a brick
/// protected only in part carries detail, so `MaskField::protection_fill`
/// answers `None` and the planner cannot see it at all. Painting whole
/// bricks is what lets one fixture put a mask the planner acts on and a
/// mask only the per voxel multiply can act on side by side.
fn paint_bricks(volume: &mut Volume, lo: IVec3, hi: IVec3, protection: impl Fn(IVec3) -> u8) {
    let b_lo = BrickCoord::containing(lo).0;
    let b_hi = BrickCoord::containing(hi).0;
    for bz in b_lo.z..=b_hi.z {
        for by in b_lo.y..=b_hi.y {
            for bx in b_lo.x..=b_hi.x {
                let origin = BrickCoord::new(bx, by, bz).origin();
                for z in 0..BRICK_DIM as i32 {
                    for y in 0..BRICK_DIM as i32 {
                        for x in 0..BRICK_DIM as i32 {
                            let cell = origin + IVec3::new(x, y, z);
                            volume.mask_mut_unrecorded().write(cell, protection(cell));
                        }
                    }
                }
            }
        }
    }
}

/// One protection value over whole bricks.
fn protect_bricks(volume: &mut Volume, lo: IVec3, hi: IVec3, value: u8) {
    paint_bricks(volume, lo, hi, |_| value);
}

/// A smooth ramp of protection, never 0 and never 255.
///
/// No brick collapses to a tile and none of them qualifies for the
/// planner's skip, which is what makes this the arm where the per voxel
/// multiply is the only thing doing any work. Smooth in WORLD space rather
/// than restarting per brick, because a ramp that restarts at a brick
/// boundary is a step, and a step is what the mask must never carry.
fn feathered(cell: IVec3) -> u8 {
    let across = cell.as_vec3().dot(Vec3::ONE) * 0.05;
    ((0.5 + 0.4 * across.sin()) * u8::MAX as f32) as u8
}

/// The largest difference between two fields over an inclusive voxel box.
///
/// The counterpart to [`assert_same_field`], for the controls: a test that
/// only ever asserts "nothing changed" passes just as well when the stamp
/// was never applied at all.
fn worst_difference(a: &Volume, b: &Volume, lo: IVec3, hi: IVec3) -> f32 {
    let mut worst = 0.0_f32;
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let voxel = IVec3::new(x, y, z);
                worst = worst.max((a.sample_voxel(voxel) - b.sample_voxel(voxel)).abs());
            }
        }
    }
    worst
}

/// Skipping leaves the same field and the same undo entry THROUGH A MASK
/// too, and visits fewer bricks than the same stroke unmasked.
///
/// This is the answer to the question the mask raised, put as a test
/// rather than as an argument: does a mask leave the uniform-brick skip
/// correct, merely conservative, or wrong?
///
/// Correct, and the reasoning is that every proof in the verdict
/// (`brush/skip.rs`) is quantified over ALL weights in `0..=1` rather than
/// over a particular one -- the radius cull is position-only, [`Brush::leaves_constant_alone`] argues
/// from the constant value "whatever the weight and wherever inside it the
/// read lands", the plane rule of `brush/skip.rs` states its premise as
/// "`weight` is somewhere in `0..=1`", and Move's verdict spans the
/// displacement box from zero outwards. A mask factor in `0..=1` turns a
/// legal weight into another legal weight, so all four survive verbatim.
///
/// It becomes conservative only in the sense that a fully protected brick
/// was already unchangeable and nothing told the planner, which is what the
/// new skip fixes. The third assertion is what pins that down: the masked
/// stroke visits STRICTLY FEWER bricks than the unmasked one. A stroke over
/// a masked region gets cheaper, not dearer.
///
/// Three arms INTERLEAVED brick by brick, and every part of that sentence
/// was arrived at by watching a weaker fixture stay green under a
/// deliberately broken skip.
///
/// The arms are fully protected tiles, which the planner skips outright;
/// HALF protected tiles, which it can see and must not skip; and a
/// feathered ramp, which it cannot see at all. Drop the middle one and a
/// skip written as "any uniform mask brick" or "any protection over half"
/// passes everything here, because a two-arm fixture holds no uniform brick
/// between the extremes for it to bite on. Interleaving them by brick
/// rather than laying them out in blocks is what puts a different arm in
/// every neighbouring brick, so a slab fetched for the wrong coordinate
/// lands on a different protection instead of the same one.
///
/// The radius is large rather than the 9 the tests above use, and that is
/// load-bearing too: at radius 9 only two bricks of the box are inside the
/// ball at all, so the radius cull reaches the rest before the mask does
/// and two of the three arms are never exercised.
#[test]
fn skipping_through_a_mask_leaves_the_same_field_and_visits_fewer_bricks() {
    let at = ON_THE_BALL;
    let radius = 24.0;
    let reach = Vec3::splat(radius + 2.0);
    let (lo, hi) = ball().voxel_bounds(at - reach, at + reach);
    let arm_of = |cell: IVec3| {
        let brick = BrickCoord::containing(cell).0;
        match (brick.x + brick.y + brick.z).rem_euclid(3) {
            0 => PROTECTED,
            1 => PROTECTED / 2,
            _ => feathered(cell),
        }
    };

    for (kind, direction) in every_brush() {
        let brush = Brush { kind, radius, strength: 0.8, ..Brush::default() };
        let normal = ball().gradient_world(at);
        let stamp = stamp_at(at, normal, direction);

        let run = |masked: bool, skipping: Skipping| {
            let mut volume = ball();
            if masked {
                paint_bricks(&mut volume, lo, hi, arm_of);
                // Only the two uniform arms collapse to tiles; the ramp
                // carries detail and stays dense, which is the point.
                volume.mask_mut_unrecorded().collapse();
            }
            volume.begin_stroke();
            // By a frame, so that the bricks counted are the stamp's own and
            // not those of Smooth's wider move.
            let mut scratch = BrushScratch::new();
            scratch.smooth_by_frames(true);
            brush.stamp_or_drag_where(&mut volume, &stamp, &mut scratch, skipping);
            let visited = volume.last_visited_bricks();
            scratch.finish_frame(&mut volume);
            (volume, visited)
        };

        let (mut skipped, visited_when_skipping) = run(true, Skipping::On);
        let (mut whole, visited_when_not) = run(true, Skipping::Off);
        let (_, visited_unmasked) = run(false, Skipping::On);

        assert_same_field(&skipped, &whole, &format!("{kind} {direction:?} through a mask"));
        match (skipped.end_stroke(), whole.end_stroke()) {
            (Some(a), Some(b)) => {
                assert_eq!(
                    (a.len(), a.bytes()),
                    (b.len(), b.bytes()),
                    "{kind} {direction:?} recorded a different undo entry through a mask"
                );
            }
            (None, None) => {}
            (a, b) => panic!(
                "{kind} {direction:?} recorded an undo entry one way and not the other \
                 through a mask: {} against {}",
                a.is_some(),
                b.is_some()
            ),
        }

        assert!(
            visited_when_skipping < visited_when_not,
            "{kind} {direction:?} skipped nothing through a mask: \
             {visited_when_skipping} bricks either way"
        );
        assert!(
            visited_when_skipping < visited_unmasked,
            "{kind} {direction:?} did not get CHEAPER for being masked: \
             {visited_when_skipping} bricks masked against {visited_unmasked} unmasked"
        );
    }
}

/// What shape the protection under the stamp is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Protection {
    /// Mask All: an empty map under inversion. O(1), the most-used masking
    /// state there is, and the one an "absent means free" reading of the
    /// mask sculpts straight through.
    Everything,
    /// Painted fully protected and then collapsed, the way end of stroke
    /// leaves it. Uniform tiles, so the planner can see it.
    Tiles,
    /// Painted fully protected and left dense. The planner cannot see it,
    /// so the per voxel multiply is the only thing standing between the
    /// brush and the material.
    Dense,
}

/// A fully masked block feels no brush at all, and a half masked one feels
/// half of it.
///
/// **The four skipping tests above pass under every mask bug, which is why
/// this exists.** `skipping_leaves_the_same_field_and_the_same_undo_entry`
/// compares On against Off through the SAME per voxel closure over fixtures
/// carrying no mask, so an inverted sense, a slab fetched for the wrong
/// brick, an off-by-one index or the mask ignored entirely all give
/// identical results on both sides of it; and
/// `the_constant_skip_reaches_past_what_a_radius_cull_alone_would` asserts
/// only that fewer bricks were visited, never that the field is right.
///
/// Three claims per brush and direction, and the third is the one that
/// keeps the first two honest.
///
/// - Fully protected: the field is bit identical to not stamping at all,
///   nothing was recorded for undo, and no brick was promoted to dense --
///   which is what [`assert_same_field`] compares the representation for.
/// - Fully protected as tiles: nothing was even visited, so the new skip
///   really is firing rather than the multiply quietly doing the work.
/// - Half protected: the field differs from BOTH the untouched fixture and
///   the unmasked stamp. Without it, a mask that protected everything
///   always would pass every assertion above.
#[test]
fn a_fully_masked_block_feels_no_brush_at_all() {
    let at = ON_THE_BALL;
    let radius = 9.0;
    // Everything the stamp can write, plus slack, in whole bricks.
    let reach = Vec3::splat(radius + 2.0);
    let (lo, hi) = ball().voxel_bounds(at - reach, at + reach);

    for (kind, direction) in every_brush() {
        let brush = Brush { kind, radius, strength: 0.8, ..Brush::default() };
        let untouched = ball();
        let normal = untouched.gradient_world(at);
        let stamp = stamp_at(at, normal, direction);

        // The control the other three rest on: this stamp does something.
        let mut plain = ball();
        brush.stamp_or_drag(&mut plain, &stamp, &mut BrushScratch::new());
        let moved = worst_difference(&plain, &untouched, lo, hi);
        assert!(
            moved > 1.0e-3,
            "{kind} {direction:?} changed nothing without a mask, so this test cannot tell \
             a mistake from a pass"
        );

        for protection in [Protection::Everything, Protection::Tiles, Protection::Dense] {
            let mut volume = ball();
            match protection {
                Protection::Everything => volume.mask_mut_unrecorded().set_inverted(true),
                Protection::Tiles => {
                    protect_bricks(&mut volume, lo, hi, PROTECTED);
                    volume.mask_mut_unrecorded().collapse();
                }
                Protection::Dense => protect_bricks(&mut volume, lo, hi, PROTECTED),
            }

            volume.begin_stroke();
            brush.stamp_or_drag(&mut volume, &stamp, &mut BrushScratch::new());
            let visited = volume.last_visited_bricks();

            assert_same_field(
                &volume,
                &untouched,
                &format!("{kind} {direction:?} through a {protection:?} mask"),
            );
            assert!(
                volume.end_stroke().is_none(),
                "{kind} {direction:?} recorded an undo entry for a stroke it was not \
                 allowed to make, through a {protection:?} mask"
            );

            match protection {
                // The mask kills the write, so there is nothing to visit.
                Protection::Everything | Protection::Tiles => assert_eq!(
                    visited, 0,
                    "{kind} {direction:?} visited {visited} bricks through a {protection:?} \
                     mask, so the skip is not firing"
                ),
                // The planner cannot see a dense mask, so the multiply is
                // the only thing protecting the material -- and this is the
                // arm that would catch it being dropped. Move does see it.
                Protection::Dense if kind == BrushKind::Move => assert_eq!(visited, 0),
                Protection::Dense => assert!(
                    visited > 0,
                    "{kind} {direction:?} skipped a dense mask, so the multiply was never \
                     exercised"
                ),
            }
        }

        // Half protected differs from both, which is what stops a mask that
        // protects everything from passing this whole test.
        let mut half = ball();
        protect_bricks(&mut half, lo, hi, PROTECTED / 2);
        half.mask_mut_unrecorded().collapse();
        brush.stamp_or_drag(&mut half, &stamp, &mut BrushScratch::new());
        let from_untouched = worst_difference(&half, &untouched, lo, hi);
        let from_plain = worst_difference(&half, &plain, lo, hi);
        assert!(
            from_untouched > 1.0e-3,
            "{kind} {direction:?} did nothing at all through a half mask"
        );
        assert!(
            from_plain > 1.0e-3,
            "{kind} {direction:?} ignored a half mask: it did exactly what it does unmasked"
        );
    }
}

/// **`admit` must hand back its target untouched at full freedom**, which
/// is the whole reason an unmasked Flatten or Clay stroke is unchanged by
/// the mask moving out of their weight.
///
/// `value + (target - value) * 1.0` is NOT `target` in binary floating
/// point whenever `target - value` rounds -- the same fact `clip::cut_voxel`
/// documents and branches on. An unmasked edit resolves `free` to exactly
/// 1.0 through `Freedom::OPEN`, so losing this arm would shift the last bit
/// of every voxel of every unmasked Flatten and Clay stroke in every model,
/// and no geometric assertion in this file would notice.
///
/// Verified once against the real thing rather than only here: stamping
/// both brushes unmasked, before and after this change, produced identical
/// checksums over the whole affected box for both directions.
#[test]
fn full_freedom_admits_the_target_to_the_bit() {
    let mut rng = crate::testing::Noise::seeded(0x5ee_d10);
    for _ in 0..200_000 {
        // Values across the band and a little past it, since `target`
        // arrives clamped but `value` is whatever the field held.
        let value = INSIDE + (rng.below(1_000_001) as f32 / 1_000_000.0) * (OUTSIDE - INSIDE);
        let target = INSIDE + (rng.below(1_000_001) as f32 / 1_000_000.0) * (OUTSIDE - INSIDE);
        assert_eq!(
            admit(value, target, 1.0).to_bits(),
            target.to_bits(),
            "admit({value}, {target}, 1.0) did not return the target unchanged"
        );
    }
    // And it really does interpolate below that, or the branch above would
    // be hiding a mask that does nothing.
    assert!((admit(-3.0, 3.0, 0.5) - 0.0).abs() < 1.0e-6);
    assert_eq!(admit(-3.0, 3.0, 0.0), -3.0);
}

/// **A half-protected voxel must get half the stroke, and for the two
/// brushes that blend toward a PLANE it did not.**
///
/// The mask enters as a factor on the brush weight, and for a lerp toward a
/// target that is the right place for it -- as long as the target is in
/// range. Flatten and Clay blend toward the signed distance to the stroke's
/// reference plane, in voxels, which is unbounded: a voxel near the edge of
/// a wide brush on a curved surface can be tens of voxels from that plane.
/// The blend then overshoots the narrow band by so much that halving it
/// still overshoots, and the clamp in `edit_voxels_where` puts both the
/// masked and the unmasked result on the same band edge. The mask does
/// nothing at all for those voxels.
///
/// Measured before the fix: 505 of 15,536 moved Flatten voxels and 2,783 of
/// 28,444 Clay voxels took the FULL unmasked effect through half
/// protection.
///
/// **`a_fully_masked_block_feels_no_brush_at_all` cannot see this.** Its
/// half-protected arm asserts only that the result differs from both the
/// untouched fixture and the unmasked stamp -- which is true of a result
/// that is 99% of the way to the unmasked one. This asserts the fraction.
///
/// Smooth has a bump on the ball to take away: a brush this big and this
/// strong reaches past the six neighbours (`brush::reach`), and over the
/// bare ball that leaves the surface where it is. Its rule is a looser one,
/// since issue 274: its wider move is made in up to five steps, the mask is
/// let in at each, and each asks afresh how far is left. So a voxel half
/// held goes half of the first step and then has more left to go than a
/// free one had, and comes out past half of the way, though well short of
/// the whole of it: at the worst here 0.43 voxels past half, of a free voxel's 2.14, and
/// 0.17 short of half where the voxel started from the band's end
/// (measured, 2026-12-24). Fully held it does not move, which
/// `nothing_past_the_reach_or_under_the_mask_moves` holds.
#[test]
fn a_half_masked_stroke_moves_a_voxel_half_way() {
    // A byte of 127 out of 255 leaves `1.0 - 127/255` of the stroke.
    const HELD: u8 = PROTECTED / 2;
    let free = 1.0 - HELD as f32 / 255.0;
    /// How many voxels past half of the way Smooth may take one.
    const PAST_HALF: f32 = 0.3;

    let at = ON_THE_BALL;
    // Wide enough that the reference plane is far from the voxels at the
    // rim, which is the only place the overshoot happens.
    let radius = 24.0;
    let reach = Vec3::splat(radius + 2.0);
    let (lo, hi) = ball().voxel_bounds(at - reach, at + reach);

    for kind in [BrushKind::Flatten, BrushKind::Clay, BrushKind::Smooth] {
        for direction in [BrushDirection::Add, BrushDirection::Subtract] {
            let brush = Brush { kind, radius, strength: 1.0, ..Brush::default() };
            let fixture = || {
                let mut volume = ball();
                if kind == BrushKind::Smooth {
                    let bump = Vec3::splat(9.0);
                    let (low, high) = volume.voxel_bounds(at - bump, at + bump);
                    volume.edit_voxels(low, high, |_, position, value| {
                        value.min(position.distance(at) - 6.0)
                    });
                    volume.take_dirty(&mut Vec::new());
                }
                volume
            };
            let untouched = fixture();
            let normal = untouched.gradient_world(at);
            let stamp = stamp_at(at, normal, direction);

            let mut unmasked = fixture();
            brush.apply(&mut unmasked, &stamp, &mut BrushScratch::new());

            let mut masked = fixture();
            paint_bricks(&mut masked, lo, hi, |_| HELD);
            brush.apply(&mut masked, &stamp, &mut BrushScratch::new());

            let mut moved = 0usize;
            let mut worst = 0.0f32;
            let mut worst_at = None;
            for z in lo.z..=hi.z {
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        let cell = IVec3::new(x, y, z);
                        let was = untouched.sample_voxel(cell);
                        let full = unmasked.sample_voxel(cell);
                        // Only voxels the stroke actually moved can say
                        // anything about what a fraction of it does.
                        if (full - was).abs() < 0.05 {
                            continue;
                        }
                        moved += 1;
                        let got = masked.sample_voxel(cell);
                        let want = was + (full - was) * free;
                        // Smooth may go past half, by less than half of what
                        // a mask that held nothing would.
                        let past = (got - want) * (full - was).signum();
                        let off = if kind == BrushKind::Smooth {
                            (-past).max(past - PAST_HALF)
                        } else {
                            past.abs()
                        };
                        if off > worst {
                            worst = off;
                            worst_at = Some((cell, was, full, got, want));
                        }
                    }
                }
            }

            assert!(moved > 100, "{kind} {direction:?} moved only {moved} voxels unmasked");
            assert!(
                worst < if kind == BrushKind::Smooth { 0.2 } else { 1.0e-3 },
                "{kind} {direction:?}: a half protected voxel is {worst} away from what \
                 half the stroke may leave, worst at {worst_at:?}"
            );
        }
    }
}

/// A ball small enough that one brush can empty whole bricks of it, sitting
/// on the brick lattice so that emptying it saturates bricks rather than
/// leaving every one of them straddling the surface.
fn small_ball() -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(Vec3::splat(16.0), 20.0);
    volume.take_dirty(&mut Vec::new());
    volume
}

/// A solid half space `x <= 0`, as a real distance field.
///
/// [`slab`] cannot serve here either, and for a second reason: it clones one
/// transition brick into every brick column that straddles the surface, so
/// its zero crossing is not where `surface` says it is. That is harmless to
/// the On-against-Off comparisons it was written for, which only ever ask
/// the two paths to agree, and fatal to anything that measures where the
/// surface actually ended up.
fn half_space() -> Volume {
    let mut volume = Volume::new(1.0);
    volume.edit_voxels(IVec3::new(-24, -40, -40), IVec3::new(32, 40, 40), |_, position, _| {
        position.x
    });
    volume.take_dirty(&mut Vec::new());
    volume
}

/// A masked carving stroke still saturates the bricks it is allowed to
/// carve, so they still qualify for the collapse that releases their
/// 128 KB.
///
/// The failure this rules out is a slow one rather than a wrong picture:
/// masking that leaves bricks dense and part way through the band where an
/// unmasked carve would have emptied them, so the allocations pile up over
/// a session and nothing ever releases them.
#[test]
fn a_masked_carving_stroke_still_leaves_bricks_is_collapsible_accepts() {
    let at = Vec3::splat(16.0);
    // Wide enough that whole bricks sit well inside the falloff, which is
    // what it takes to saturate one: a brick is 32 voxels across, so its
    // corners are 27.7 from its centre and a brush that only just covers it
    // leaves them at a weight that never fills the band.
    let brush = Brush { kind: BrushKind::Inflate, radius: 48.0, strength: 0.9, ..Brush::default() };

    let carve = |masked: bool| {
        let mut volume = small_ball();
        if masked {
            // The near half in X, so the stroke has both something it may
            // carve and something it may not.
            protect_bricks(&mut volume, IVec3::new(-8, -8, -8), IVec3::new(15, 40, 40), PROTECTED);
            volume.mask_mut_unrecorded().collapse();
        }
        let mut scratch = BrushScratch::new();
        for _ in 0..20 {
            brush.apply(
                &mut volume,
                &stamp_at(at, Vec3::X, BrushDirection::Subtract),
                &mut scratch,
            );
        }
        let collapsible = volume
            .brick_coords()
            .filter(|coord| match volume.brick(*coord) {
                Some(brick @ Brick::Dense(_)) => brick.is_collapsible().is_some(),
                _ => false,
            })
            .count();
        (collapsible, volume.stats().dense_bricks)
    };

    let (plain_collapsible, plain_dense) = carve(false);
    let (masked_collapsible, masked_dense) = carve(true);

    assert!(
        plain_collapsible > 0,
        "the unmasked carve saturated nothing, so this test cannot tell a mistake from a pass"
    );
    assert!(
        masked_collapsible > 0,
        "a masked carve left no dense brick the collapse would accept, against \
         {plain_collapsible} unmasked"
    );
    assert!(
        masked_dense <= plain_dense,
        "masking made MORE dense bricks than not masking at all: {masked_dense} against \
         {plain_dense}"
    );
}

/// Thirty overlapping stamps through a half mask move the surface about
/// half as far.
///
/// A QUANTITATIVE claim, which is the whole of its value: "the masked
/// result lies between the old surface and the new one" is satisfied by a
/// mask read at the wrong strength, a mask applied on the first stamp and
/// then forgotten, or a mask resolved from a neighbouring brick over a
/// stroke that walks across brick boundaries. All three move the ratio well
/// outside the window below, and the last of them is the reason this is
/// thirty stamps rather than one.
///
/// **It does NOT catch the comb-filter spelling of the multiply, and the
/// plan expected it to.** Measured this session: replacing the scaled
/// displacement with `value + (drawn - value) * free` leaves this ratio
/// unchanged to three figures, because a domain warp over a locally linear
/// field differs from a blend toward that same warp only to second order in
/// the shift, and Draw's shift is a fraction of a voxel. The blend IS
/// caught, by
/// `a_masked_move_gesture_ends_where_the_drag_ended_however_many_events_it_took`,
/// where a whole gesture's displacement compounds across events instead of
/// being recomputed from a locked copy -- also measured, at 0.33 against a
/// tolerance of 0.001.
#[test]
fn thirty_stamps_through_a_half_mask_move_the_surface_about_half_as_far() {
    let at = Vec3::ZERO;
    let radius = 12.0;
    let reach = Vec3::splat(radius + 2.0);
    let (lo, hi) = half_space().voxel_bounds(at - reach, at + reach);
    let brush = Brush { kind: BrushKind::Draw, radius, strength: 0.08, ..Brush::default() };

    // Where the surface sits along X at a point across the stamp, found by
    // marching rather than assumed, because the whole question is where the
    // surface ended up.
    let surface_x = |volume: &Volume, y: f32| {
        let mut last = -16.0_f32;
        for step in 0..4000 {
            let x = -16.0 + step as f32 * 0.01;
            if volume.sample_world(Vec3::new(x, y, 0.0)) >= 0.0 {
                return last;
            }
            last = x;
        }
        last
    };

    // Peak to trough of the profile across the stamp: the crest under the
    // brush against the untouched surface out past its rim.
    let peak_to_trough = |volume: &Volume| {
        let mut lowest = f32::MAX;
        let mut highest = f32::MIN;
        for step in -16..=16 {
            let height = surface_x(volume, step as f32);
            lowest = lowest.min(height);
            highest = highest.max(height);
        }
        highest - lowest
    };

    let stroke = |protection: Option<u8>| {
        let mut volume = half_space();
        if let Some(value) = protection {
            protect_bricks(&mut volume, lo, hi, value);
            volume.mask_mut_unrecorded().collapse();
        }
        let mut scratch = BrushScratch::new();
        for _ in 0..30 {
            brush.apply(&mut volume, &stamp_at(at, Vec3::X, BrushDirection::Add), &mut scratch);
        }
        peak_to_trough(&volume)
    };

    // 128 and not 127.5: protection is an integer, so the closest a half
    // mask gets to exactly half is one part in 255 away from it.
    const HALF: u8 = 128;
    let free = (u8::MAX - HALF) as f32 / u8::MAX as f32;

    let whole = stroke(None);
    let halved = stroke(Some(HALF));
    assert!(whole > 0.5, "the unmasked stroke barely moved the surface: {whole} voxels");

    // A few percent and not a rounding: measured at 0.520 against the 0.498
    // the mask asks for. The residual is the warp saturating, not the mask
    // being wrong -- the full strength stroke carries the surface far
    // enough that the falloff where it now sits has fallen away, so it
    // advances slightly less than linearly while the half strength one
    // stays in the linear regime. The strength is deliberately low for that
    // reason: at 0.3 the same measurement gives 0.61, which says more about
    // saturation than about the mask.
    let ratio = halved / whole;
    assert!(
        (ratio - free).abs() < 0.05,
        "thirty stamps through a mask leaving {free} of the brush moved the surface \
         {halved} voxels against {whole} unmasked, a ratio of {ratio}"
    );
}
