// SPDX-License-Identifier: AGPL-3.0-only

//! What Smooth's wider move leaves alone (issue 274, the review of pull
//! request 712): what is not joined to the ground under the brush, or is
//! only past the move's reach, and the air on the far side of material. A
//! shelf over the ground, an arm beside a trunk and the gap under a plate,
//! by the review's own sizes, with what the law before issue 274 left of
//! each; and what is joined after all, a mushroom's cap by its stem.

use super::frame_tests::{health, out_along, smooth};
use super::*;
use crate::brush::{Brush, BrushDirection, BrushScratch, Stamp, Symmetry};

/// Where the middle of a fixture is: off the lattice.
const MIDDLE: Vec3 = Vec3::new(0.37, 0.21, 0.43);

/// A body by its signed distance from [`MIDDLE`], in the box `lo` to `hi`.
fn body(lo: Vec3, hi: Vec3, distance: impl Fn(Vec3) -> f32 + Sync) -> Volume {
    let mut volume = Volume::new(1.0);
    let (lo, hi) = volume.voxel_bounds(MIDDLE + lo, MIDDLE + hi);
    volume.edit_voxels(lo, hi, |_, at, _| distance(at - MIDDLE).clamp(-NARROW_BAND, NARROW_BAND));
    volume.take_dirty(&mut Vec::new());
    volume
}

fn slab(at: Vec3, half: Vec3) -> f32 {
    let q = at.abs() - half;
    q.max(Vec3::ZERO).length() + q.max_element().min(0.0)
}

/// A rod from `a` to `b`, `foot` in radius at the one and `tip` at the other.
fn rod(at: Vec3, (a, foot): (Vec3, f32), (b, tip): (Vec3, f32)) -> f32 {
    let t = ((at - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
    at.distance(a + (b - a) * t) - foot - (tip - foot) * t
}

/// Ground 24 thick and `half` to each side, its top at nought.
fn ground(at: Vec3, half: f32) -> f32 {
    slab(at + Vec3::Y * 12.0, Vec3::new(half, 12.0, half))
}

/// How many voxels of a box hold material.
fn solid(volume: &Volume, lo: IVec3, hi: IVec3) -> usize {
    let mut count = 0;
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                count += usize::from(volume.sample_voxel(IVec3::new(x, y, z)) < 0.0);
            }
        }
    }
    count
}

/// How high the surface is over a place on the ground, from above.
fn height(volume: &Volume, x: f32, z: f32) -> f32 {
    out_along(volume, MIDDLE + Vec3::new(x, -10.0, z), Vec3::Y) - 10.0
}

fn by_frames() -> BrushScratch {
    let mut scratch = BrushScratch::new();
    scratch.smooth_by_frames(true);
    scratch
}

/// A stamp of `brush` at each of `places`, from [`MIDDLE`], in frames of
/// `frame` stamps. A place is asked for when its stamp is laid.
fn lay(
    volume: &mut Volume,
    scratch: &mut BrushScratch,
    brush: &Brush,
    frame: usize,
    places: impl Iterator<Item = f32>,
    place: impl Fn(&Volume, f32) -> (Vec3, Vec3),
) {
    for (laid, along) in places.enumerate() {
        let (at, facing) = place(volume, along);
        brush.apply(volume, &Stamp::new(MIDDLE + at, facing, BrushDirection::Add), scratch);
        if (laid + 1).is_multiple_of(frame) {
            scratch.finish_frame(volume);
        }
    }
    scratch.finish_frame(volume);
}

/// The stamps of a line from `from`, `long` voxels on.
fn line(brush: &Brush, from: f32, long: f32) -> impl Iterator<Item = f32> + use<> {
    let spacing = brush.spacing(1.0);
    (0..=(long / spacing) as i32).map(move |step| from + step as f32 * spacing)
}

/// A shelf held at one end by a wall, over ground that is stroked under it:
/// thick, how far up its underside is, the brush, how many stamps a frame,
/// and what the law before issue 274 left of its middle after each of three
/// passes at 0.4, in a hundred (the review's table). Pull request 712 left
/// 10 to 13 of the first after one pass, and nothing of the last after two.
#[test]
fn a_shelf_over_stroked_ground_keeps_what_it_kept() {
    let shelves: [(f32, f32, f32, usize, [f32; 3]); 3] = [
        (4.0, 14.0, 20.0, 1, [100.0; 3]),
        (6.0, 6.0, 20.0, 2, [99.0, 105.0, 102.0]),
        (8.0, 20.0, 30.0, 2, [100.0, 100.0, 99.0]),
    ];
    for (thick, under, radius, frame, before) in shelves {
        let what = format!("shelf {thick} thick, {under} up, brush {radius}, {frame} a frame");
        let mut volume = body(Vec3::new(-56.0, -30.0, -56.0), Vec3::new(56.0, 44.0, 56.0), |at| {
            let middle = Vec3::new(0.0, under + 0.5 * thick, 0.0);
            let shelf = slab(at - middle, Vec3::new(18.0, 0.5 * thick, 48.0));
            let high = 0.5 * (under + thick);
            let wall = slab(at - Vec3::new(0.0, high, -46.0), Vec3::new(18.0, high, 3.0));
            ground(at, 50.0).min(shelf).min(wall)
        });
        let left = |volume: &Volume| {
            solid(volume, IVec3::new(-18, under as i32 - 1, -10), IVec3::new(18, 42, 10)) as f32
        };
        let first = left(&volume);
        let brush = smooth(radius, 0.4);
        let mut scratch = by_frames();
        for (pass, before) in before.into_iter().enumerate() {
            lay(&mut volume, &mut scratch, &brush, frame, line(&brush, -10.0, 40.0), |_, z| {
                (Vec3::Z * z, Vec3::Y)
            });
            let kept = 100.0 * left(&volume) / first;
            println!("{what}: pass {}: {kept:.0} in a hundred, {before} before", pass + 1);
            // A voxel off its underside.
            let room = 100.0 / thick;
            assert!(kept >= before - room, "{what}: pass {}: {kept} of {before}", pass + 1);
        }
    }
}

/// A shelf 8 thick and 20 up, its wall 8 from the stroke, under a brush of 30:
/// the way round by the wall is shorter than twice the radius, and is not the
/// way up a lump. The law before issue 274 left the whole of it after each of
/// two passes at 0.4; with only the way's length asked there was none after
/// one (the second review of pull request 712).
#[test]
fn a_shelf_whose_wall_is_beside_the_stroke_keeps_what_it_kept() {
    let mut volume = body(Vec3::new(-46.0, -30.0, -36.0), Vec3::new(46.0, 34.0, 46.0), |at| {
        let shelf = slab(at - Vec3::new(0.0, 24.0, 2.0), Vec3::new(40.0, 4.0, 10.0));
        let wall = slab(at - Vec3::new(0.0, 14.0, -12.0), Vec3::new(40.0, 14.0, 4.0));
        ground(at, 40.0).min(shelf).min(wall)
    });
    let left =
        |volume: &Volume| solid(volume, IVec3::new(-10, 19, -6), IVec3::new(10, 33, 14)) as f32;
    let first = left(&volume);
    let brush = smooth(30.0, 0.4);
    let mut scratch = by_frames();
    for pass in 1..=2 {
        lay(&mut volume, &mut scratch, &brush, 2, line(&brush, -20.0, 40.0), |_, x| {
            (Vec3::X * x, Vec3::Y)
        });
        let kept = 100.0 * left(&volume) / first;
        println!("a shelf by its wall: pass {pass}: {kept:.0} in a hundred");
        // A voxel off its underside.
        assert!(kept >= 100.0 - 100.0 / 8.0, "pass {pass}: {kept} in a hundred left");
    }
}

/// An arm beside a trunk of 18, joined to it well over the stroke, the trunk
/// stroked up its front 45 degrees round to the arm: the arm's radius, the
/// gap, the brush, its strength, how many stamps a frame, and what the law
/// before issue 274 left of the arm (the review's table). Pull request 712
/// left 60 and 58 in a hundred after the first pass, and 4 after the fourth.
#[test]
fn an_arm_beside_a_stroked_trunk_keeps_what_it_kept() {
    let arms: [(f32, f32, f32, f32, usize, [f32; 4]); 2] = [
        (5.0, 8.0, 20.0, 0.4, 2, [100.0, 100.0, 100.0, 99.0]),
        (5.0, 4.0, 20.0, 0.8, 1, [97.0, 96.0, 93.0, 92.0]),
    ];
    for (thick, gap, radius, strength, frame, before) in arms {
        let what = format!("arm {thick}, gap {gap}, brush {radius} at {strength}, {frame} a frame");
        let x = 18.0 + gap + thick;
        let mut volume = body(Vec3::new(-26.0, -56.0, -26.0), Vec3::new(56.0, 56.0, 26.0), |at| {
            let along = |a, b, thick| rod(at, (a, thick), (b, thick));
            along(Vec3::Y * -28.0, Vec3::Y * 28.0, 18.0)
                .min(along(Vec3::new(x, -28.0, 0.0), Vec3::new(x, 34.0, 0.0), thick))
                .min(along(Vec3::Y * 34.0, Vec3::new(x, 34.0, 0.0), thick))
        });
        let near = (18.0 + 0.5 * gap) as i32;
        let left = |volume: &Volume| {
            solid(volume, IVec3::new(near, -22, -24), IVec3::new(54, 12, 24)) as f32
        };
        let first = left(&volume);
        let brush = smooth(radius, strength);
        let way = Vec3::new(1.0, 0.0, 1.0).normalize();
        let mut scratch = by_frames();
        for (pass, before) in before.into_iter().enumerate() {
            let places = line(&brush, -20.0, 30.0);
            lay(&mut volume, &mut scratch, &brush, frame, places, |volume, y| {
                let y = if pass % 2 == 1 { -10.0 - y } else { y };
                // The trunk's own surface: the gap is too narrow to be told
                // from outside.
                let mut out = 24.0;
                let at = |out: f32| volume.sample_world(MIDDLE + Vec3::Y * y + way * out);
                while at(out) > 0.0 {
                    out -= 0.25;
                }
                (Vec3::Y * y + way * out, way)
            });
            let kept = 100.0 * left(&volume) / first;
            println!("{what}: pass {}: {kept:.0} in a hundred, {before} before", pass + 1);
            // A voxel off its near side, of a round of its radius.
            let room = 100.0 * 2.0 / (std::f32::consts::PI * thick);
            assert!(kept >= before - room, "{what}: pass {}: {kept} of {before}", pass + 1);
        }
    }
}

/// A plate over the ground, stroked on its top: thick, how wide the gap
/// under it is, the brush, and how many voxels under the stroke the law
/// before issue 274 filled, three passes at 0.4 (the review's table). Pull
/// request 712 filled 840 of the first and 3471 to 4013 of the second.
#[test]
fn a_gap_under_a_stroked_plate_is_not_filled() {
    let plates: [(f32, f32, f32, [usize; 3]); 2] =
        [(14.0, 4.0, 12.0, [0; 3]), (14.0, 6.0, 20.0, [126, 294, 378])];
    for (thick, gap, radius, before) in plates {
        let what = format!("plate {thick} thick, gap {gap}, brush {radius}");
        let mut volume = body(Vec3::new(-56.0, -30.0, -56.0), Vec3::new(56.0, 44.0, 56.0), |at| {
            let middle = Vec3::new(0.0, gap + 0.5 * thick, 0.0);
            ground(at, 50.0).min(slab(at - middle, Vec3::new(44.0, 0.5 * thick, 44.0)))
        });
        let brush = smooth(radius, 0.4);
        let mut scratch = by_frames();
        for (pass, before) in before.into_iter().enumerate() {
            lay(&mut volume, &mut scratch, &brush, 2, line(&brush, -25.0, 50.0), |volume, x| {
                (Vec3::new(x, height(volume, x, 0.0), 0.0), Vec3::Y)
            });
            let lo = IVec3::new(-10, 1, -30);
            let filled = solid(&volume, lo, IVec3::new(10, gap as i32, 30));
            println!("{what}: pass {}: {filled} filled, {before} before", pass + 1);
            // One row of voxels, as long as what is counted.
            assert!(filled <= before + 61, "{what}: pass {}: {filled} of {before}", pass + 1);
        }
    }
}

/// How many voxels of material are joined to nothing under them, in the box
/// `half` to each side of the middle that stands on the ground.
fn loose(volume: &Volume, half: i32) -> usize {
    let (lo, hi) = (IVec3::new(-half, -4, -half), IVec3::new(half, 34, half));
    let dims = hi - lo + IVec3::ONE;
    let index = |at: IVec3| {
        let at = at - lo;
        (at.x + dims.x * (at.y + dims.y * at.z)) as usize
    };
    let mut material = vec![false; dims.element_product() as usize];
    let mut waiting = Vec::new();
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let at = IVec3::new(x, y, z);
                let here = volume.sample_voxel(at) < 0.0;
                material[index(at)] = here && y > lo.y;
                if here && y == lo.y {
                    waiting.push(at);
                }
            }
        }
    }
    while let Some(at) = waiting.pop() {
        for side in [IVec3::X, IVec3::Y, IVec3::Z] {
            for beside in [at + side, at - side] {
                let within = beside.cmpge(lo).all() && beside.cmple(hi).all();
                if within && std::mem::take(&mut material[index(beside)]) {
                    waiting.push(beside);
                }
            }
        }
    }
    material.into_iter().filter(|&loose| loose).count()
}

/// A mushroom, a cap of 10 on a stem of 5, stroked across the ground it is
/// on, wherever the stroke's stamps fall: it comes down with the ground, and
/// none of it is left hanging. A strong small brush does cut the stem on its
/// second pass, as it did before pull request 712, which left the cap of 330
/// to 397 voxels in the air for good. Cut off, the cap is a scrap and goes
/// with the ground: 13 voxels of it at most are over after the pass that cut
/// it, and none after the next (measured, 2026-12-24). The first row is the
/// slowest of twenty that were tried, five brushes at four places: 3.0 high
/// after four passes, where the others are 0.7 to 2.0. That a scrap goes at
/// all is held by `only_a_scrap_is_moved_loose`, and not by this.
#[test]
fn a_mushroom_comes_down_whole() {
    for (radius, strength, eighths) in [(12.0, 0.4, 1.0), (12.0, 0.8, 0.0), (20.0, 0.8, 3.0)] {
        let brush = smooth(radius, strength);
        let what = format!("mushroom, brush {radius} at {strength}, {eighths} eighths on");
        let mut volume = body(Vec3::new(-46.0, -30.0, -46.0), Vec3::new(46.0, 34.0, 46.0), |at| {
            let stem = rod(at, (Vec3::ZERO, 2.5), (Vec3::Y * 5.5, 2.5));
            ground(at, 40.0).min(stem).min(at.distance(Vec3::Y * 9.0) - 5.0)
        });
        let mut scratch = by_frames();
        let from = -30.0 + eighths / 8.0 * brush.spacing(1.0);
        for pass in 1..=4 {
            lay(&mut volume, &mut scratch, &brush, 2, line(&brush, from, 60.0), |_, x| {
                (Vec3::X * x, Vec3::Y)
            });
            let (_, _, torn, _, films) =
                health(&volume, IVec3::new(-34, -6, -20), IVec3::new(34, 24, 20));
            let (loose, high) = (loose(&volume, 34), height(&volume, 0.0, 0.0));
            println!("{what}: pass {pass}: {high:.2} high, {loose} loose, {films} of a film");
            let most = if pass == 2 { (16, 6) } else { (0, 0) };
            assert!(
                loose <= most.0 && films <= most.1 && torn == 0,
                "{what}: pass {pass}: {loose} loose, {films} of a film, {torn} torn"
            );
            assert!(pass < 4 || high < 4.0, "{what}: {high} high after four passes");
        }
    }
}

/// A lump half as tall again as the brush's radius, as far as a stamp under it
/// reaches, stroked across the ground it is on: it comes down with its top,
/// and no needle of it is left standing. The way to its top is along the
/// ground and then up it, so longer than the line for every stamp not right
/// under it. Carried a quarter of the radius less, it left the top to those,
/// and one pass a needle 28 high.
#[test]
fn a_lump_as_tall_as_the_reach_leaves_no_needle() {
    let brush = smooth(20.0, 0.4);
    let mut volume = body(Vec3::new(-46.0, -30.0, -46.0), Vec3::new(46.0, 40.0, 46.0), |at| {
        ground(at, 40.0).min(rod(at, (Vec3::ZERO, 5.0), (Vec3::Y * 27.0, 3.0)))
    });
    let mut scratch = by_frames();
    for (pass, most) in [22.0, 10.0, 6.0].into_iter().enumerate() {
        lay(&mut volume, &mut scratch, &brush, 2, line(&brush, -30.0, 60.0), |_, x| {
            (Vec3::X * x, Vec3::Y)
        });
        let (high, loose) = (height(&volume, 0.0, 0.0), loose(&volume, 34));
        println!("a lump 30 high: pass {}: {high:.2} high, {loose} loose", pass + 1);
        assert!(high < most && loose == 0, "pass {}: {high} high, {loose} loose", pass + 1);
    }
}

/// A stamp at the foot of a post that stands out of its ball: what it moves
/// is no further apart between a voxel in the ball and its neighbour past it
/// than between any two in it.
#[test]
fn nothing_jumps_at_the_balls_edge() {
    let (radius, strength) = (12.0, 0.8);
    let fixture = || {
        body(Vec3::new(-46.0, -30.0, -46.0), Vec3::new(46.0, 34.0, 46.0), |at| {
            ground(at, 40.0).min(rod(at, (Vec3::ZERO, 4.0), (Vec3::Y * 16.0, 2.5)))
        })
    };
    let (before, mut after) = (fixture(), fixture());
    let mut scratch = by_frames();
    lay(&mut after, &mut scratch, &smooth(radius, strength), 1, std::iter::once(0.0), |_, _| {
        (Vec3::ZERO, Vec3::Y)
    });
    let moved = |at: IVec3| {
        let was = before.sample_voxel(at);
        (was.abs() < 1.5).then(|| after.sample_voxel(at) - was)
    };
    let (mut across, mut within, mut past) = (0.0_f32, 0.0_f32, 0.0_f32);
    for z in -20..=20 {
        for y in -4..=24 {
            for x in -20..=20 {
                let at = IVec3::new(x, y, z);
                for beside in [at + IVec3::X, at + IVec3::Y, at + IVec3::Z] {
                    let (Some(one), Some(other)) = (moved(at), moved(beside)) else {
                        continue;
                    };
                    let inside = |at: IVec3| at.as_vec3().distance(MIDDLE) < radius;
                    if inside(at) != inside(beside) {
                        across = across.max((one - other).abs());
                        past = past.max(one.abs().min(other.abs()));
                    } else if inside(at) {
                        within = within.max((one - other).abs());
                    }
                }
            }
        }
    }
    println!("{across} at the edge, {within} within, both sides moved {past}");
    assert!(past > 0.5, "nothing past the ball moved: {past}");
    assert!(across < within && across < 0.35, "{across} at the edge, {within} within");
}

/// A mirrored stroke beside the mirror's plane, two stamps a frame and three:
/// the sides come out alike. A stamp's twin is of its own frame, however
/// many the frame has: counted for themselves, twins whose balls meet were
/// parted, and a horn of 10 voxels stood 1.06 higher on the one side.
#[test]
fn a_mirrored_stroke_near_its_plane_moves_both_sides_alike() {
    let (radius, aside) = (20.0, 14.0);
    let plane = Vec3::new(0.5, MIDDLE.y, MIDDLE.z);
    for frame in [2, 3] {
        let mut volume = Volume::new(1.0);
        let reach = Vec3::new(66.0, 30.0, 66.0);
        let (lo, hi) = volume.voxel_bounds(MIDDLE - reach, MIDDLE + reach);
        volume.edit_voxels(lo, hi, |_, at, _| {
            let at = at - plane;
            let at = Vec3::new(at.x.abs() - aside, at.y, at.z);
            let slab = slab(at + Vec3::Y * 12.0, Vec3::new(60.0, 12.0, 60.0));
            let horn = rod(at, (Vec3::ZERO, 4.0), (Vec3::Y * 8.5, 1.5));
            slab.min(horn).clamp(-NARROW_BAND, NARROW_BAND)
        });
        volume.take_dirty(&mut Vec::new());
        let brush = smooth(radius, 0.8);
        let mut scratch = by_frames();
        for pass in 1..=3 {
            for (laid, z) in line(&brush, -25.0, 50.0).enumerate() {
                let at = plane + Vec3::new(aside, 0.0, z);
                let stamp = Stamp::new(at, Vec3::Y, BrushDirection::Add);
                brush.apply_symmetric(&mut volume, &stamp, Symmetry::X, plane, &mut scratch);
                if (laid + 1).is_multiple_of(frame) {
                    scratch.finish_frame(&mut volume);
                }
            }
            scratch.finish_frame(&mut volume);
            let mut apart = 0.0_f32;
            for z in -30..=30 {
                for x in 0..=36 {
                    let from =
                        |x: f32| out_along(&volume, plane + Vec3::new(x, -10.0, z as f32), Vec3::Y);
                    apart = apart.max((from(x as f32) - from(-x as f32)).abs());
                }
            }
            println!("{frame} a frame, pass {pass}: the sides {apart} apart");
            assert!(apart < 0.15, "{frame} a frame, pass {pass}: the sides are {apart} apart");
        }
    }
}
