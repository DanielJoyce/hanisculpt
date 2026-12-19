// SPDX-License-Identifier: AGPL-3.0-only

//! The roads that walk a symmetry's twins and whose one-twin step is public,
//! each held to the loop they walked before issue 438
//! (`symmetry_tests::old_twins`): the classic brushes, a compound brush,
//! the mask's Raise, Lower and Blur, and a cut's twins. Under one mirror,
//! three, and six round Y, where nothing repeated, each is the old loop to
//! the bit. Under sixteen round Y with three mirrors, where each place was
//! walked twice (issue 287), each is the old loop's first half, and where a
//! second stamp in one place changed what was left, it is no longer that.
//! The roads whose step is private are held the same way in their own
//! tests: a layer (`compound/layer.rs`), Move (`move_tests.rs`), a stamp
//! pressed in (`stamp.rs`) and paint (`paint/stroke.rs`).

use glam::{IVec3, Vec3};

use super::compound::{Actions, Compound, Profile};
use super::symmetry_frames::symmetry_tests::{old_stamps, roads_symmetries};
use crate::brick::BRICK_DIM;
use crate::pattern::Pattern;
use crate::testing::assert_same_bits;
use crate::{Brush, BrushDirection, BrushKind, BrushScratch, MaskOp, Stamp, Symmetry, Volume};
use crate::{ClipPlane, Cutter};

/// The ball's middle, which the planes and the axis go through, so that
/// every twin lands on the ball.
const CENTRE: Vec3 = Vec3::splat(48.0);
const RADIUS: f32 = 30.0;

fn ball() -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(CENTRE, RADIUS);
    volume.take_dirty(&mut Vec::new());
    volume.begin_stroke();
    volume
}

/// Two stamps on the ball, out along a way no plane or turn maps to itself,
/// so that no two twins of one stamp are near.
fn stamps() -> [Stamp; 2] {
    [Vec3::new(0.48, 0.6, 0.64), Vec3::new(0.52, 0.58, 0.62)].map(|towards| {
        let towards = towards.normalize();
        Stamp::new(CENTRE + towards * RADIUS, towards, BrushDirection::Add)
            .with_tangent(towards.cross(Vec3::Y).normalize())
    })
}

/// How many places the symmetry has, and the old loop's twins of each
/// stamp: all of them, and as many as there are places.
fn old_of(symmetry: Symmetry, stamp: &Stamp, name: &str) -> (Vec<Stamp>, Vec<Stamp>) {
    let places = symmetry.twins(CENTRE).len();
    let all: Vec<Stamp> =
        old_stamps(symmetry, CENTRE, stamp).into_iter().map(|(_, twin)| twin).collect();
    if !repeats(name) {
        assert_eq!(all.len(), places, "{name}: the old loop repeated where nothing does");
    }
    let kept = all[..places].to_vec();
    (all, kept)
}

/// The one of [`roads_symmetries`] whose places the old loop walked twice.
fn repeats(name: &str) -> bool {
    name.contains("sixteen")
}

/// Whether two volumes hold the same mask, voxel for voxel.
fn same_mask(a: &Volume, b: &Volume) -> bool {
    let coords = a.mask().brick_coords().chain(b.mask().brick_coords());
    coords.into_iter().all(|coord| {
        let origin = coord.origin();
        (0..BRICK_DIM as i32).all(|z| {
            (0..BRICK_DIM as i32).all(|y| {
                (0..BRICK_DIM as i32).all(|x| {
                    let cell = origin + IVec3::new(x, y, z);
                    a.mask().at(cell) == b.mask().at(cell)
                })
            })
        })
    })
}

/// A road over two stamps against the same road taking each of the old
/// loop's twins on its own, with symmetry off: to the bit where nothing
/// repeated, and the first half where it did; and `doubled_differs` says
/// whether the whole of the old loop, each place twice, left another field.
fn held_to_the_old_loop(
    what: &str,
    road: &dyn Fn(&mut Volume, &Stamp, Symmetry),
    doubled_differs: bool,
) {
    for (name, symmetry) in roads_symmetries() {
        let said = format!("{what}, {name}");
        let mut now = ball();
        let mut kept = ball();
        let mut all = ball();
        for stamp in stamps() {
            road(&mut now, &stamp, symmetry);
            let (every, first) = old_of(symmetry, &stamp, &said);
            for twin in &first {
                road(&mut kept, twin, Symmetry::OFF);
            }
            for twin in &every {
                road(&mut all, twin, Symmetry::OFF);
            }
        }
        assert_same_bits(&now, &kept, &said);
        if repeats(name) {
            assert_eq!(
                !crate::testing::same_field(&now, &all),
                doubled_differs,
                "{said}: whether the doubled twins left a different field"
            );
        }
    }
}

#[test]
fn a_classic_brush_walks_each_place_once() {
    for kind in [BrushKind::Draw, BrushKind::Smooth] {
        let brush = Brush { kind, radius: 6.0, strength: 0.5, ..Brush::default() };
        held_to_the_old_loop(
            &format!("{kind:?}"),
            &|volume, stamp, symmetry| {
                brush.apply_symmetric(volume, stamp, symmetry, CENTRE, &mut BrushScratch::new())
            },
            true,
        );
    }
}

#[test]
fn a_compound_brush_walks_each_place_once() {
    let compound = Compound {
        actions: Actions::of(BrushKind::Draw).expect("Draw is a mix of actions"),
        radius: 6.0,
        strength: 0.5,
        profile: Profile::default(),
        pattern: Pattern::default(),
    };
    held_to_the_old_loop(
        "compound Draw",
        &|volume, stamp, symmetry| {
            compound.apply_symmetric(
                volume,
                stamp,
                None,
                symmetry,
                CENTRE,
                &mut BrushScratch::new(),
            )
        },
        true,
    );
}

/// Raise and Lower hold the most each voxel was given in a stroke, so a
/// second stamp in one place gave nothing more; Blur blurred again.
#[test]
fn the_mask_walks_each_place_once() {
    let brush = Brush { kind: BrushKind::Draw, radius: 6.0, strength: 0.5, ..Brush::default() };
    for (op, doubled_differs) in [(MaskOp::Raise, false), (MaskOp::Blur, true)] {
        for (name, symmetry) in roads_symmetries() {
            let said = format!("{op:?}, {name}");
            let start = || {
                let mut volume = ball();
                if op == MaskOp::Blur {
                    // Something to blur: the stamps raised with no symmetry.
                    let mut stroke = crate::mask::stroke::MaskStroke::new();
                    for stamp in stamps() {
                        for (_, twin) in old_stamps(symmetry, CENTRE, &stamp) {
                            let mut scratch = BrushScratch::new();
                            let s = Symmetry::OFF;
                            stroke.stamp(
                                &brush,
                                &mut volume,
                                &twin,
                                MaskOp::Raise,
                                s,
                                CENTRE,
                                &mut scratch,
                            );
                        }
                    }
                }
                volume
            };
            let run = |volume: &mut Volume, twins: &dyn Fn(&Stamp) -> Vec<(Stamp, Symmetry)>| {
                let mut stroke = crate::mask::stroke::MaskStroke::new();
                let mut scratch = BrushScratch::new();
                for stamp in stamps() {
                    for (twin, symmetry) in twins(&stamp) {
                        stroke.stamp(&brush, volume, &twin, op, symmetry, CENTRE, &mut scratch);
                    }
                }
            };
            let (mut now, mut kept, mut all) = (start(), start(), start());
            run(&mut now, &|stamp| vec![(*stamp, symmetry)]);
            run(&mut kept, &|stamp| {
                old_of(symmetry, stamp, &said)
                    .1
                    .into_iter()
                    .map(|twin| (twin, Symmetry::OFF))
                    .collect()
            });
            run(&mut all, &|stamp| {
                old_of(symmetry, stamp, &said)
                    .0
                    .into_iter()
                    .map(|twin| (twin, Symmetry::OFF))
                    .collect()
            });
            assert!(same_mask(&now, &kept), "{said}: not the old loop's mask");
            assert!(now.mask().brick_coords().next().is_some(), "{said}: nothing was masked");
            if repeats(name) {
                assert_eq!(!same_mask(&now, &all), doubled_differs, "{said}: the doubled twins");
            }
        }
    }
}

/// A cut's twins are the old loop's but for the cut itself, in its order.
#[test]
fn a_cut_has_a_twin_at_each_place_once() {
    let plane = ClipPlane::new(Vec3::new(60.0, 51.0, 47.0), Vec3::new(0.3, 0.9, 0.1).normalize())
        .expect("a plane");
    let cutter = Cutter::Planes(vec![plane]);
    for (name, symmetry) in roads_symmetries() {
        let now: Vec<String> = symmetry
            .mirrored_cutters(&cutter, CENTRE)
            .iter()
            .map(|twin| format!("{twin:?}"))
            .collect();
        let old = super::symmetry_frames::symmetry_tests::old_twins(symmetry, CENTRE);
        let places = symmetry.twins(CENTRE).len();
        if !repeats(name) {
            assert_eq!(old.len(), places, "{name}");
        }
        let kept: Vec<String> =
            old[1..places].iter().map(|flip| format!("{:?}", cutter.mirrored(*flip))).collect();
        assert_eq!(now, kept, "{name}: not the old loop's cutters");
    }
}

mod timing {
    use super::*;
    use web_time::Instant;

    /// What a stroke costs under sixteen round Y with three mirrors, walked
    /// as the old loop walked it (each place twice) and as it is walked now.
    /// Run by hand, in release:
    /// `cargo test --release -p hani-core --lib what_the_doubled_twins_cost -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement, not a claim: run by hand, in release"]
    fn what_the_doubled_twins_cost() {
        let (_, symmetry) = roads_symmetries()[3];
        for kind in [BrushKind::Draw, BrushKind::Smooth] {
            for radius in [3.0_f32, 6.0] {
                let brush = Brush { kind, radius, strength: 0.3, ..Brush::default() };
                let timed = |old: bool| {
                    let mut best = f64::MAX;
                    for _ in 0..5 {
                        let mut volume = ball();
                        let mut scratch = BrushScratch::new();
                        let started = Instant::now();
                        for stamp in stamps() {
                            if old {
                                for (_, twin) in old_stamps(symmetry, CENTRE, &stamp) {
                                    brush.apply(&mut volume, &twin, &mut scratch);
                                }
                            } else {
                                let s = &mut scratch;
                                brush.apply_symmetric(&mut volume, &stamp, symmetry, CENTRE, s);
                            }
                        }
                        best = best.min(started.elapsed().as_secs_f64() * 1000.0 / 2.0);
                        volume.end_stroke();
                    }
                    best
                };
                let (old, now) = (timed(true), timed(false));
                println!(
                    "{kind:?} at {radius} voxels under {} places: the old loop {old:.3} ms a \
                     stamp, now {now:.3} ms, {:+.0}%",
                    symmetry.twins(CENTRE).len(),
                    (now / old - 1.0) * 100.0
                );
            }
        }
    }
}
