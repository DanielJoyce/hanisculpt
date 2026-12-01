// SPDX-License-Identifier: AGPL-3.0-only

//! What the reading of high ground must also not do: the shapes the third
//! round of the review of pull request 256 found it wrong on (issue 240),
//! each at a tenth and a quarter of a millimetre a voxel. Hollows are no
//! tops; a long top is as much a top as its narrow width; a top's middle
//! runs on to its rim without a dip; the panels between lines are no tops;
//! a film thins a sharp crest at any reach; the floor beside a groove's
//! wall pools as deep as it did.

use glam::{IVec3, Vec3};

use crate::Volume;
use crate::brick::{INSIDE, OUTSIDE};
use crate::paint::ball::Relief;
use crate::paint::touch::{Drybrush, ball_for, raised};

/// Half the plate's side and its depth, millimetres.
const HALF: f32 = 7.0;
const DEPTH: f32 = 5.0;

/// The voxel sizes every shape is read at.
const VOXELS: [f32; 2] = [0.1, 0.25];

/// A shape on the plate: its signed distance at a point, given the plate's.
type Shape = fn(Vec3, f32) -> f32;

/// A square plate whose top is y = 0, its signed distance `shape` adds to.
fn body(voxel: f32, shape: impl Fn(Vec3, f32) -> f32 + Sync) -> Volume {
    let mut volume = Volume::new(voxel);
    volume.edit_box(
        Vec3::new(-HALF - 1.0, -DEPTH - 1.0, -HALF - 1.0),
        Vec3::new(HALF + 1.0, 4.0, HALF + 1.0),
        move |p, _| {
            let slab = p.y.max(-DEPTH - p.y).max(p.x.abs() - HALF).max(p.z.abs() - HALF);
            (shape(p, slab) / voxel).clamp(INSIDE, OUTSIDE)
        },
    );
    volume.take_dirty(&mut Vec::new());
    volume
}

/// The voxel of the surface over (x, z), from above.
fn down(volume: &Volume, x: f32, z: f32) -> IVec3 {
    let voxel = volume.voxel_size();
    let mut y = 4.0;
    while y > -DEPTH && volume.sample_world(Vec3::new(x, y - voxel, z)) >= 0.0 {
        y -= voxel;
    }
    let (a, b) = (Vec3::new(x, y, z), Vec3::new(x, y - voxel, z));
    let at = if volume.sample_world(a).abs() < volume.sample_world(b).abs() { a } else { b };
    (at / voxel).round().as_ivec3()
}

/// What a drybrush of `catch` lays over (x, z), with no direction of travel
/// and the bristles' middle.
fn laid(volume: &Volume, relief: &Relief, ball: f32, x: f32, z: f32, catch: f32) -> f32 {
    let dry = Drybrush { catch, streak: 0.0, ..Drybrush::default() };
    dry.amount(raised(volume.rolled_at(relief, down(volume, x, z), ball)), 0.5, 0.5, 1.0)
}

/// A flat top `h` tall, `hx` by `hz` from its middle to its sides.
fn boxy(p: Vec3, hx: f32, hz: f32, h: f32) -> f32 {
    (p.x.abs() - hx).max(p.z.abs() - hz).max(p.y - h).max(-p.y - 1.0)
}

/// A round flat top `diameter` across and `h` tall.
fn round_top(p: Vec3, diameter: f32, h: f32) -> f32 {
    (Vec3::new(p.x, 0.0, p.z).length() - diameter * 0.5).max(p.y - h).max(-p.y - 1.0)
}

/// The inside of a bowl is no top: a dish cut into the flat (round 3 mm and
/// 1.5 deep; round 5 mm and 1 deep) and a crater in a ball. Their floors and
/// sides take what main lays there, nothing, at every brush and catch. The
/// reading of a top subtracted the curve the surface is on, and in a bowl
/// that curve is a hollow's: a parabola carried past the lip rose on where
/// the plate lay level, and read the plate a step below it, so the floor
/// of the 3 mm dish read 0.98 of a top and a default drybrush laid 0.75
/// there (the review's probe).
#[test]
fn a_hollow_is_no_top() {
    let shapes: [(&str, Shape, [f32; 3]); 3] = [
        (
            "dish 3 mm round",
            |p, s| s.max(-((p - Vec3::new(0.0, 1.5, 0.0)).length() - 3.0)),
            [0.0, 1.0, 2.0],
        ),
        (
            "dish 5 mm round",
            |p, s| s.max(-((p - Vec3::new(0.0, 4.0, 0.0)).length() - 5.0)),
            [0.0, 1.5, 2.5],
        ),
        (
            "crater in a ball",
            |p, s| {
                let ball = (p - Vec3::new(0.0, -4.0, 0.0)).length() - 6.0;
                s.min(ball).max(-((p - Vec3::new(0.0, 3.2, 0.0)).length() - 2.0))
            },
            [0.0, 0.5, 0.8],
        ),
    ];
    for (name, shape, points) in shapes {
        for voxel in VOXELS {
            let volume = body(voxel, shape);
            for radius in [1.0_f32, 2.0, 4.0] {
                let ball = ball_for(voxel, radius);
                let relief = volume.relief(ball);
                for x in points {
                    let rolled = volume.rolled_at(&relief, down(&volume, x, 0.0), ball);
                    assert!(
                        rolled.stands < 0.05,
                        "{name} at {voxel} mm, {radius} mm brush, {x} off: {rolled:?}"
                    );
                    for catch in [0.6, 0.8] {
                        let amount = laid(&volume, &relief, ball, x, 0.0, catch);
                        assert_eq!(
                            amount, 0.0,
                            "{name} at {voxel} mm, {radius} mm brush, {x} off, catch {catch}"
                        );
                    }
                }
            }
        }
    }
}

/// A long top is as much a top as its narrow width makes it: an oblong 2 by
/// 8 mm, a ridge 3 mm wide and 14 long and a strap 2 mm wide round a
/// cylinder take in their middles, under a 4 mm drybrush at the default
/// catch, what a round top as wide takes in its own, within a tenth. Along
/// its length a long top has no rim within the brush's radius, and with the
/// lines across a point taken together on average it read three quarters
/// of a top at most: the oblong took 0.16 where main laid 0.70 (the
/// review's probe, at a quarter of a millimetre).
#[test]
fn a_long_top_is_as_much_a_top_as_its_width() {
    let radius = 4.0;
    let shapes: [(&str, Shape, Vec3, f32); 3] = [
        ("oblong 2 by 8", |p, s| s.min(boxy(p, 1.0, 4.0, 0.5)), Vec3::new(0.0, 0.5, 1.5), 2.0),
        ("ridge 3 wide", |p, s| s.min(boxy(p, 1.5, 6.5, 0.5)), Vec3::new(0.0, 0.5, 2.0), 3.0),
        (
            "strap round a cylinder",
            |p, s| {
                let across = Vec3::new(0.0, p.y, p.z).length();
                let cylinder = (across - 3.0).max(p.x.abs() - 6.0);
                let strap = (across - 3.4).max(p.x.abs() - 1.0);
                s.min(cylinder).min(strap)
            },
            Vec3::new(0.0, 3.4, 0.0),
            2.0,
        ),
    ];
    for (name, shape, middle, width) in shapes {
        for voxel in VOXELS {
            let ball = ball_for(voxel, radius);
            let round = body(voxel, move |p, s| s.min(round_top(p, width, 0.5)));
            let round_relief = round.relief(ball);
            let round_laid = laid(&round, &round_relief, ball, 0.0, 0.0, 0.6);
            let volume = body(voxel, shape);
            let relief = volume.relief(ball);
            let along = laid(&volume, &relief, ball, middle.x, middle.z, 0.6);
            assert!(round_laid > 0.6, "the round top {width} mm at {voxel} mm took {round_laid}");
            // At least: the strap is convex along its length as well, round
            // the cylinder, and is caught as an edge is where it is.
            assert!(
                along >= round_laid - 0.1,
                "{name} at {voxel} mm took {along} where a round top as wide took {round_laid}"
            );
            if name != "strap round a cylinder" {
                assert!(along <= round_laid + 0.1, "{name} at {voxel} mm took {along}");
            }
        }
    }
}

/// A long top lying off the lattice's axes is caught all across, as one on
/// them is: an oblong 2 by 6 mm set 0.25, 1.5 and 3.5 mm off, under a 4 mm
/// drybrush at the default catch, takes 0.7 of a full touch or more
/// everywhere within 0.8 mm of its middle line. The fixtures above lie on
/// the axes; the paint chart's oblong, 3.5 mm off, showed a bare slit down
/// its middle after round three of the review. Its nodes a third of a
/// millimetre inside a rim read the rim's corner a little way down on one
/// side and the flat top on the other, took the mean of the two for the
/// curve the top was on, and with it read no rim: 0.25 of a top, and
/// nothing laid. A quarter of a millimetre off, the lattice's normal leaned
/// enough to read 0.62 of a top, and a drybrush laid 0.07.
#[test]
fn a_long_top_off_the_lattice_is_caught_all_across() {
    let radius = 4.0;
    for voxel in VOXELS {
        let ball = ball_for(voxel, radius);
        for off in [0.25_f32, 1.5, 3.5] {
            let volume =
                body(voxel, move |p, s| s.min(boxy(p - Vec3::new(off, 0.0, 0.0), 1.0, 3.0, 0.5)));
            let relief = volume.relief(ball);
            for z in [-1.5_f32, 0.0, 1.5] {
                for step in -8..=8 {
                    let x = off + step as f32 * 0.1;
                    let took = laid(&volume, &relief, ball, x, z, 0.6);
                    assert!(
                        took >= 0.7,
                        "the oblong {off} mm off at {voxel} mm: {took} at ({x}, {z})"
                    );
                }
            }
        }
    }
}

/// From a top's middle to its rim a default drybrush lays no less than in
/// the middle, less a tenth, on round and square tops 1, 2, 3, 4 and 6 mm
/// across under a 4 mm brush; and those up to the brush's radius take a
/// full coat's three quarters in the middle. The nodes over a rim read the
/// lattice's gradient, which leans between the top face and the side a
/// cell from the corner, and read no top along that leaning plane: a round
/// top 3 mm across laid 0.45 inside its rim where it laid 0.75 in its
/// middle (the review's probe, at a tenth of a millimetre).
#[test]
fn round_and_square_tops_run_on_to_their_rims_without_a_dip() {
    let radius = 4.0;
    for voxel in VOXELS {
        let ball = ball_for(voxel, radius);
        for width in [1.0_f32, 2.0, 3.0, 4.0, 6.0] {
            let round = body(voxel, move |p, s| s.min(round_top(p, width, 0.5)));
            let square = body(voxel, move |p, s| s.min(boxy(p, width * 0.5, width * 0.5, 0.5)));
            for (name, volume, way) in [
                ("round", &round, Vec3::X),
                ("square", &square, Vec3::X),
                ("square, to its corner", &square, Vec3::new(1.0, 0.0, 1.0)),
            ] {
                let relief = volume.relief(ball);
                let middle = laid(volume, &relief, ball, 0.0, 0.0, 0.6);
                if width <= radius {
                    assert!(middle > 0.7, "the {width} mm {name} top at {voxel} mm: {middle}");
                }
                let out = width * 0.5 * way.x.max(way.z) - voxel;
                let steps = (out / voxel).floor() as i32;
                for step in 1..=steps {
                    let at = way * (step as f32 * voxel);
                    let here = laid(volume, &relief, ball, at.x, at.z, 0.6);
                    assert!(
                        here >= middle - 0.1,
                        "the {width} mm {name} top at {voxel} mm: {here} at {at}, {middle} in \
                         the middle"
                    );
                }
            }
        }
    }
}

/// The panels between engraved lines are no tops: lines 0.3, 0.5 and 0.7
/// mm wide and 0.3 deep every 3 mm, under a 4 mm drybrush, leave a panel's
/// middle what main leaves it, nothing, at both voxel sizes alike. A line
/// narrower than a quarter of the brush's radius is bridged by it; read as
/// a rim, a line 0.5 mm wide made each panel a top at a quarter of a
/// millimetre and not at a tenth (the review's probe: 0.47 and 0).
#[test]
fn panels_between_lines_are_no_tops() {
    let radius = 4.0;
    for width in [0.3_f32, 0.5, 0.7] {
        let mut read = Vec::new();
        for voxel in VOXELS {
            let volume = body(voxel, move |p, s| {
                let fx = p.x - (p.x / 3.0).round() * 3.0;
                let fz = p.z - (p.z / 3.0).round() * 3.0;
                let gx = (fx.abs() - width * 0.5).max(-0.3 - p.y);
                let gz = (fz.abs() - width * 0.5).max(-0.3 - p.y);
                s.max(-gx).max(-gz)
            });
            let ball = ball_for(voxel, radius);
            let relief = volume.relief(ball);
            let rolled = volume.rolled_at(&relief, down(&volume, 1.5, 1.5), ball);
            let amount = laid(&volume, &relief, ball, 1.5, 1.5, 0.6);
            assert!(rolled.stands < 0.1, "lines {width} wide at {voxel} mm: {rolled:?}");
            assert_eq!(amount, 0.0, "lines {width} wide at {voxel} mm");
            read.push(rolled.stands);
        }
        assert!((read[0] - read[1]).abs() <= 0.1, "lines {width} wide: {read:?}");
    }
}

/// A film thins a crest sharper than a millimetre at any *Pooling reach*
/// as it does at a millimetre, within a fifth, and the top of a gentle dome
/// no more than a flat's own share of it. The film's edge was read as the
/// reach's ball's convexity in proportion to the ball, true of a form
/// broader than the ball; a ridge 0.5 mm wide is read as little by a large
/// ball as anything small is, and thinned a film at 4 mm by an eighth of
/// what it did at 1 mm (the review's probe: crease -0.095 against -0.716).
#[test]
fn a_film_thins_a_sharp_crest_at_any_reach() {
    let voxel = 0.1;
    let mut ridge = body(voxel, |p, s| s.min(boxy(p, 0.25, 6.0, 0.5)));
    let crest = down(&ridge, 0.0, 0.0);
    let at = |volume: &mut Volume, reach: f32| {
        volume.set_pooling_reach(reach);
        volume.crease_at(crest)
    };
    let usual = at(&mut ridge, 1.0);
    assert!(usual < -0.5, "the crest at 1 mm: {usual}");
    for reach in [2.0_f32, 4.0] {
        let far = at(&mut ridge, reach);
        assert!(far <= usual * 0.8, "the crest at a reach of {reach} mm: {far}, at 1 mm {usual}");
    }
    let mut dome = body(voxel, |p, s| s.min((p - Vec3::new(0.0, -8.0, 0.0)).length() - 10.0));
    let top = down(&dome, 0.0, 0.0);
    dome.set_pooling_reach(4.0);
    let crease = dome.crease_at(top);
    assert!(crease > -0.15, "the dome's top at a reach of 4 mm: {crease}");
}

/// The floor of a groove beside its wall pools as deep as on main, within a
/// twentieth of a crease: a groove 1 mm wide and 0.2 deep at a *Pooling
/// reach* of 4 mm. Taking the depth to nought where the ball over a node
/// rested free let the cell's upper nodes, over the plate beside the
/// groove, take the floor's depth with them: 0.437 of a crease where main
/// read 0.577 (the review's probe).
#[test]
fn the_floor_beside_a_wall_pools_as_on_main() {
    let voxel = 0.1;
    let mut volume = body(voxel, |p, s| s.max(-((p.x.abs() - 0.5).max(-0.2 - p.y))));
    volume.set_pooling_reach(4.0);
    let by_wall = volume.crease_at(down(&volume, 0.5 - voxel, 0.0));
    assert!(by_wall > 0.577 - 0.05, "the floor beside the wall: {by_wall}");
}

/// A plain ball is no top anywhere near its pole: balls 3 and 6 mm round,
/// under brushes of 1, 2 and 4 mm. Its own fall is the curve it is on.
/// Read half a place out, the distance's error was as large as what the
/// ball falls there, the flatter side read the ball flat, and its own fall
/// read as two rims: a 1 mm brush took 0.75 of a full touch round the pole
/// of the 6 mm ball, where main lays nothing (round three of the review).
#[test]
fn a_ball_is_no_top() {
    for (round, centre) in [(3.0_f32, 0.0_f32), (6.0, -2.0)] {
        for voxel in VOXELS {
            let volume =
                body(voxel, move |p, s| s.min((p - Vec3::new(0.0, centre, 0.0)).length() - round));
            for radius in [1.0_f32, 2.0, 4.0] {
                let ball = ball_for(voxel, radius);
                let relief = volume.relief(ball);
                for i in -4..=4 {
                    for j in -4..=4 {
                        let (x, z) = (i as f32 * 0.25, j as f32 * 0.25);
                        let rolled = volume.rolled_at(&relief, down(&volume, x, z), ball);
                        assert!(
                            rolled.stands < 0.1,
                            "the ball {round} mm round at {voxel} mm, {radius} mm brush, ({x}, \
                             {z}): {rolled:?}"
                        );
                    }
                }
            }
        }
    }
}
