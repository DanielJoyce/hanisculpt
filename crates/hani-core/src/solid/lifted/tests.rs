// SPDX-License-Identifier: AGPL-3.0-only

//! What a map lifted off a body is held to: the rules of the module's
//! documentation, counted voxel by voxel, and how far the surface of the
//! union is from the surface the drag showed, measured along lines
//! (`apart`), for the three maps that come with the application, for a
//! low plateau on a flat face along the grid, and for maps drawn at
//! random.

use std::collections::BTreeSet;

use glam::{IVec3, Mat3, Vec3};
use proptest::prelude::*;
use proptest::test_runner::TestCaseResult;

use super::*;
use crate::solid::{BuiltInMap, Draped, Heights, Join, Relief, VectorMap};
use crate::testing::same_brick;

const CENTRE: Vec3 = Vec3::splat(64.0);
const RADIUS: f32 = 40.0;

fn ball() -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(CENTRE, RADIUS);
    volume.take_dirty(&mut Vec::new());
    volume
}

/// Where a stamp is set down on the fixture ball.
#[derive(Debug, Clone, Copy)]
struct Seat {
    centre: Vec3,
    frame: Mat3,
    half: f32,
}

impl Seat {
    /// On the ball where `out` leaves it from its middle, with the top of
    /// the square toward `toward`, `half` voxels from its middle to its
    /// edge.
    fn on(out: Vec3, toward: Vec3, half: f32) -> Self {
        let out = out.normalize();
        let lying = toward - out * toward.dot(out);
        let up = lying.try_normalize().unwrap_or_else(|| out.any_orthonormal_vector());
        Self { centre: CENTRE + out * RADIUS, frame: Mat3::from_cols(up.cross(out), up, out), half }
    }

    /// On top of the ball: across along X, up the square along -Z.
    fn on_top(half: f32) -> Self {
        Self::on(Vec3::Y, -Vec3::Z, half)
    }

    /// Its mirror across the plane through the ball's middle that faces
    /// along X: a frame with its hand changed, as a stamp's twin has.
    fn mirrored(self) -> Self {
        let flip = Vec3::new(-1.0, 1.0, 1.0);
        Self {
            centre: CENTRE + (self.centre - CENTRE) * flip,
            frame: Mat3::from_cols(
                self.frame.x_axis * flip,
                self.frame.y_axis * flip,
                self.frame.z_axis * flip,
            ),
            half: self.half,
        }
    }
}

/// A block from 8 to 120 voxels across and along, with its top face at
/// `top`: a flat face that lies along the grid, wherever between two
/// planes of voxels `top` puts it.
fn block(top: f32) -> Volume {
    let (lo, hi) = (Vec3::new(8.0, 8.0, 8.0), Vec3::new(120.0, top, 120.0));
    let mut volume = Volume::new(1.0);
    volume.edit_box(lo - Vec3::splat(6.0), hi + Vec3::splat(6.0), move |position, _| {
        let outside = (position - (lo + hi) * 0.5).abs() - (hi - lo) * 0.5;
        let distance = outside.max(Vec3::ZERO).length() + outside.max_element().min(0.0);
        distance.clamp(INSIDE, OUTSIDE)
    });
    volume.take_dirty(&mut Vec::new());
    volume
}

/// The fixture ball as it was, the ball with `relief` stamped at each of
/// `seats`, which is what a drag shows, and what [`lifted`] makes of that
/// stroke.
fn lift_of(relief: &Relief, seats: &[Seat], turned: bool, lift: Lift) -> (Volume, Volume, Volume) {
    lift_on(&ball(), relief, seats, turned, lift)
}

/// [`lift_of`] on a body of the caller's making. The body before and the
/// body shown are copies of it, which share every brick the drag left
/// alone.
fn lift_on(
    body: &Volume,
    relief: &Relief,
    seats: &[Seat],
    turned: bool,
    lift: Lift,
) -> (Volume, Volume, Volume) {
    let (before, mut shown) = (body.shape_only(), body.shape_only());
    let mut join = Join::new();
    shown.begin_stroke();
    for seat in seats {
        let heights = Heights::under(&shown, relief, seat.centre, seat.frame, seat.half);
        let stamp = Draped::on(relief, &heights, seat.centre, seat.frame, seat.half, 1.0, turned)
            .expect("a stamp");
        join.stamp(&mut shown, &stamp).expect("a stamp this size fits");
    }
    let made = lifted(&shown, lift);
    drop(shown.end_stroke());
    (before, shown, made)
}

/// What a lifted body is judged by. Each count is of voxels but the last
/// two, and each but the first two and the last two is to be nought.
#[derive(Debug, Default)]
struct Judged {
    /// Voxels inside the lifted body.
    inside: usize,
    /// Pieces of it: voxels inside it that reach each other through
    /// neighbours across a face.
    pieces: usize,
    /// Voxels inside it further than three voxels from every place where
    /// the body before and the body shown differ by more than half a
    /// voxel: a plate, where the map did nothing.
    plate: usize,
    /// Voxels inside it that are outside the body shown by a voxel or
    /// more.
    outside: usize,
    /// Voxels the stroke raised, outside the body before and more than a
    /// voxel inside the body shown, that are not inside it. Nought by the
    /// body's own rule, which keeps any piece with such a voxel in it (the
    /// review of pull request 280 said so of the rule before this one, and
    /// it is so of this one): it holds the bookkeeping across bricks, and
    /// what can fail is `apart`.
    missing: usize,
    /// Pieces of it with no voxel where the stroke raised the surface by
    /// more than a voxel, read either way [`PROUD`] says: the body's own
    /// rule, read back from the bodies.
    specks: usize,
    /// Edges of its mesh that only one triangle uses.
    open_edges: usize,
    /// **The measure that can fail**, where every count above is of
    /// voxels the body's own rules pick out: the furthest, in voxels, that
    /// any point of the surface the drag showed is from the body before
    /// united with what was lifted (or with the cutter taken out of it),
    /// at the points where lines out of each seat's square meet that
    /// surface, wherever the stamp raised it (or lowered it). See
    /// [`apart`].
    apart: f32,
    /// How many lines that was measured on.
    lines: usize,
}

/// Where a field first goes negative along a line from `foot`, going from
/// `from` to `to` along `out`: found an eighth of a voxel at a time and
/// then by halving. Nothing where it never does, or is negative already
/// at `from`.
fn crossing(field: &dyn Fn(Vec3) -> f32, foot: Vec3, out: Vec3, from: f32, to: f32) -> Option<f32> {
    if field(foot + out * from) < 0.0 {
        return None;
    }
    let steps = ((to - from).abs() / 0.125).ceil().max(1.0) as usize;
    let mut last = from;
    for step in 1..=steps {
        let along = from + (to - from) * step as f32 / steps as f32;
        if field(foot + out * along) < 0.0 {
            let (mut outside, mut inside) = (last, along);
            for _ in 0..10 {
                let middle = (outside + inside) * 0.5;
                if field(foot + out * middle) < 0.0 {
                    inside = middle;
                } else {
                    outside = middle;
                }
            }
            return Some((outside + inside) * 0.5);
        }
        last = along;
    }
    None
}

/// How far a point may be from the union and still be measured, in voxels:
/// past this it is counted as far as can be.
const FAR_APART: f32 = 4.0;

/// The furthest that the surface the drag showed is from the body before
/// united with `made`, in voxels, and at how many points that was
/// measured: where each of 33 by 33 lines along a seat's normal, over its
/// square and a fifth past it each way, first meets the surface shown,
/// coming from well over the stamp's highest down into the body (or, for a
/// cutter, from well inside the body out, with every field read inside
/// out).
///
/// **How far a point is from the union is the least over twenty-nine ways
/// of going to it**: the twenty-six to a voxel's neighbours, on down the
/// line, and into the surface shown and into the body before along their
/// own normals. Not how far down the line alone, which is what the review
/// of pull request 280 measured and what was measured here first. At the
/// foot of a steep side that measures the side's height: a side half a
/// voxel out of place across is half a voxel off, and the line beside it
/// finds the top of the side in one body and the ground in the other.
/// Down the line a Shingle set aslant was 1.97 voxels off and a Horn 1.45,
/// where this finds them 0.53 and 0.47. The least over a set of ways is
/// never less than how far the point really is, so what is asserted of it
/// holds of the true distance.
///
/// **And where those put a point past [`MOST_APART`], over 4,096 more**
/// ([`nearer`]). Twenty-nine ways can all miss the near side of a body:
/// on a map turned inside out and lifted as a cutter, at the cliff of its
/// rim, they put a point 1.0067 voxels from the union where 20,000 ways
/// found it 0.3376 away (issue 306, the third seed). Only those points
/// are looked at again, so the figures under the bound are as they were.
///
/// Only where the stamp raised the surface by a third of a voxel or more
/// along the line: what a stamp lowers is not in what it added, and a line
/// on which nothing moved says nothing.
fn apart(
    before: &Volume,
    shown: &Volume,
    made: &Volume,
    seats: &[Seat],
    lift: Lift,
) -> (f32, usize) {
    let sign = lift.sign();
    let now = |at: Vec3| sign * shown.sample_world(at);
    let was = |at: Vec3| sign * before.sample_world(at);
    let united = |at: Vec3| (sign * before.sample_world(at)).min(made.sample_world(at));
    let mut ways: Vec<Vec3> = (0..27)
        .filter(|index| *index != 13)
        .map(|index| (IVec3::new(index % 3, index / 3 % 3, index / 9) - IVec3::ONE).as_vec3())
        .map(Vec3::normalize)
        .collect();
    let (mut worst, mut lines) = (0.0_f32, 0);
    for seat in seats {
        let reach = seat.half * 1.3 + 8.0;
        let (from, to) = (sign * reach, -sign * reach);
        let out = seat.frame.z_axis;
        for index in 0..33 * 33 {
            let (u, v) =
                ((index % 33) as f32 / 16.0 * 1.2 - 1.2, (index / 33) as f32 / 16.0 * 1.2 - 1.2);
            let foot = seat.centre + (seat.frame.x_axis * u + seat.frame.y_axis * v) * seat.half;
            let Some(met) = crossing(&now, foot, out, from, to) else {
                continue;
            };
            let ground = crossing(&was, foot, out, from, to);
            if ground.is_some_and(|ground| (ground - from).abs() < (met - from).abs() + 0.33) {
                continue;
            }
            let point = foot + out * met;
            ways.truncate(26);
            ways.push(-out * sign);
            ways.extend((-shown.gradient_world(point) * sign).try_normalize());
            ways.extend((-before.gradient_world(point) * sign).try_normalize());
            // A point of the union already is no way off it.
            let nearest = if united(point) < 0.0 {
                0.0
            } else {
                ways.iter()
                    .filter_map(|way| crossing(&united, point, *way, 0.0, FAR_APART))
                    .fold(f32::INFINITY, f32::min)
            };
            let nearest =
                if nearest > MOST_APART { nearer(&united, point, nearest) } else { nearest };
            lines += 1;
            worst = worst.max(nearest);
        }
    }
    (worst, lines)
}

/// How far `point` is from the union, as the least of `nearest` and of
/// where each of [`SPREAD`] ways spread evenly over the sphere (a
/// Fibonacci sphere) first meets it. Like the twenty-nine ways of
/// [`apart`], never less than how far it really is.
fn nearer(united: &dyn Fn(Vec3) -> f32, point: Vec3, nearest: f32) -> f32 {
    // The golden angle, in radians: pi times (3 less the root of 5).
    const TURN: f32 = 2.399_963;
    (0..SPREAD).fold(nearest, |nearest, index| {
        let z = 1.0 - 2.0 * (index as f32 + 0.5) / SPREAD as f32;
        let (across, turn) = ((1.0 - z * z).sqrt(), index as f32 * TURN);
        let way = Vec3::new(across * turn.cos(), across * turn.sin(), z);
        crossing(united, point, way, 0.0, nearest.min(FAR_APART))
            .map_or(nearest, |found| found.min(nearest))
    })
}

/// How many ways [`nearer`] looks.
const SPREAD: usize = 4096;

/// Judge `made` against the body `before` and the body `shown`, and along
/// lines out of each of `seats`. For [`Lift::Taken`] the two bodies are read
/// inside out, where taking is adding.
///
/// Every voxel is judged of every brick that `made` has or that is not the
/// same in the two bodies. In any other brick `made` is outside and the two
/// bodies are one, so nothing there is inside, missing or differs, which is
/// all that is counted.
fn judge(before: &Volume, shown: &Volume, made: &Volume, seats: &[Seat], lift: Lift) -> Judged {
    let sign = lift.sign();
    let touched: BTreeSet<BrickCoord> = [before, shown, made]
        .into_iter()
        .flat_map(Volume::brick_coords)
        .filter(|coord| {
            made.brick(*coord).is_some() || !same_brick(before.brick(*coord), shown.brick(*coord))
        })
        .collect();
    // As far round them as a voxel is asked for, which is three.
    let lo = touched.iter().map(|coord| coord.origin() - 4).reduce(IVec3::min);
    let hi = touched.iter().map(|coord| coord.max_voxel() + 4).reduce(IVec3::max);
    let (lo, hi) = (lo.unwrap_or(IVec3::ZERO), hi.unwrap_or(IVec3::NEG_ONE));
    let size = hi - lo + IVec3::ONE;
    let cells = (size.x * size.y * size.z) as usize;
    let at = |index: usize| {
        let index = index as i32;
        lo + IVec3::new(index % size.x, index / size.x % size.y, index / (size.x * size.y))
    };
    let index_of = |voxel: IVec3| {
        let local = voxel - lo;
        (local.cmpge(IVec3::ZERO).all() && local.cmplt(size).all())
            .then(|| (local.x + local.y * size.x + local.z * size.x * size.y) as usize)
    };
    let mut judged = Judged::default();
    let (mut differs, mut inside, mut proud) =
        (vec![false; cells], vec![false; cells], vec![false; cells]);
    let fields =
        |voxel: IVec3| (sign * before.sample_voxel(voxel), sign * shown.sample_voxel(voxel));
    let voxels = touched.iter().flat_map(|coord| {
        let bricks = [before, shown, made].map(|volume| volume.brick(*coord));
        (0..BRICK_VOXELS).map(move |index| {
            let (x, y, z) =
                (index % BRICK_DIM, index / BRICK_DIM % BRICK_DIM, index / (BRICK_DIM * BRICK_DIM));
            let read = bricks.map(|brick| brick.map_or(OUTSIDE, |brick| brick.get(x, y, z)));
            (coord.origin() + IVec3::new(x as i32, y as i32, z as i32), read)
        })
    });
    for (voxel, [was, is, own]) in voxels {
        // Neither changed nor lifted: nothing below counts it.
        if own >= 0.0 && was == is {
            continue;
        }
        let (was, is) = (sign * was, sign * is);
        let index = index_of(voxel).expect("a voxel of a brick touched");
        differs[index] = (is - was).abs() > 0.5;
        inside[index] = own < 0.0;
        // How far the surface rose, read at the voxel, or where the surface
        // shown crosses the edge to a neighbour outside it, as the field
        // before there over how steep it is at the voxel, never less than
        // one.
        let steep = || {
            let across =
                |step: IVec3| before.sample_voxel(voxel + step) - before.sample_voxel(voxel - step);
            let steep = Vec3::new(across(IVec3::X), across(IVec3::Y), across(IVec3::Z)).length();
            (steep * 0.5).max(1.0)
        };
        proud[index] = own < 0.0
            && (was - is > PROUD
                || is > INSIDE
                    && [IVec3::X, -IVec3::X, IVec3::Y, -IVec3::Y, IVec3::Z, -IVec3::Z].iter().any(
                        |step| {
                            let (was_beside, is_beside) = fields(voxel + *step);
                            is_beside >= 0.0
                                && (was + (was_beside - was) * is / (is - is_beside)) / steep()
                                    > PROUD
                        },
                    ));
        if was >= 0.0 && is < -1.0 && own >= 0.0 {
            judged.missing += 1;
        }
        if own < 0.0 {
            judged.inside += 1;
            if is >= 1.0 {
                judged.outside += 1;
            }
        }
    }
    for index in (0..cells).filter(|index| inside[*index]) {
        let voxel = at(index);
        let near = (-3..=3).any(|z| {
            (-3..=3).any(|y| {
                (-3..=3).any(|x| {
                    let off = IVec3::new(x, y, z);
                    off.length_squared() <= 9
                        && index_of(voxel + off).is_some_and(|index| differs[index])
                })
            })
        });
        if !near {
            judged.plate += 1;
        }
    }
    // The pieces, each gone through once from its first voxel.
    let mut seen = vec![false; cells];
    let mut reached = Vec::new();
    for start in 0..cells {
        if !inside[start] || seen[start] {
            continue;
        }
        judged.pieces += 1;
        let mut stands = false;
        seen[start] = true;
        reached.push(start);
        while let Some(index) = reached.pop() {
            stands |= proud[index];
            for step in [IVec3::X, -IVec3::X, IVec3::Y, -IVec3::Y, IVec3::Z, -IVec3::Z] {
                if let Some(next) = index_of(at(index) + step)
                    && inside[next]
                    && !seen[next]
                {
                    seen[next] = true;
                    reached.push(next);
                }
            }
        }
        if !stands {
            judged.specks += 1;
        }
    }
    judged.open_edges = made.export_mesh().1.boundary_edges;
    (judged.apart, judged.lines) = apart(before, shown, made, seats, lift);
    judged
}

/// The most the surface the drag showed and the surface of the union may
/// be apart along a line, in voxels. See [`sound`].
///
/// Two voxels, from 2026-12-09. It was one, and the property test then
/// failed on a draw whose surface stood a hundredth of a voxel past it, at
/// a top that falls between the voxels and the edges the lift reads (issue
/// 306). The maintainer, of that: *"Okay that seems rather stringent for
/// what is a prop test fed random inputs. I ain't gonna be mad if you set
/// the delta to 2 voxels or something"*. So what this bound holds is that
/// the surface is nowhere two voxels out, and a surface between one and
/// two voxels out is not seen by it. The made surface moved 2.5 voxels out
/// or in still fails seven of the eight tests here, the property test with
/// them, by the voxels outside the body shown or missing from it. What is
/// kept or dropped near one voxel is held by the named tests:
/// `a_relief_that_rises_a_voxel_between_voxels_is_kept`,
/// `a_relief_under_a_voxel_high_leaves_nothing`,
/// `a_relief_under_a_voxel_high_on_a_stamped_body_leaves_nothing` and
/// `a_low_relief_on_a_flat_face_is_kept_wherever_the_face_lies`.
const MOST_APART: f32 = 2.0;

/// The rules every lifted body keeps, whatever was stamped.
fn sound(judged: &Judged) -> Result<(), String> {
    let faults = [
        (judged.plate, "voxels of a plate where the map did nothing"),
        (judged.outside, "voxels outside the body the drag showed"),
        (judged.missing, "voxels the map raised by more than a voxel are missing"),
        (judged.specks, "pieces the map nowhere raised by more than a voxel"),
        (judged.open_edges, "open edges in its mesh"),
    ];
    if let Some((count, what)) = faults.iter().find(|(count, _)| *count > 0) {
        return Err(format!("{count} {what}: {judged:?}"));
    }
    if judged.apart > MOST_APART {
        return Err(format!(
            "the union's surface is {} voxels from the surface the drag showed: {judged:?}",
            judged.apart
        ));
    }
    Ok(())
}

/// Each of the three maps that come with the application, set down on top
/// of the ball at two sizes, aslant on it, and with a twin that overlaps
/// it, and lifted: what it added is one piece (two with a twin apart from
/// it), with no plate under it, nowhere outside what the drag showed, with
/// all of what the map raised in it, a mesh with no open edge, and united
/// with the ball a surface nowhere more than [`MOST_APART`] from the one
/// the drag showed. Turned inside out with the invert key, what it took is
/// the cutter, held to the same.
#[test]
fn a_map_lifted_is_what_it_added_and_no_plate() {
    let aslant = Seat::on(Vec3::new(0.3, 0.8, -0.5), Vec3::new(1.0, 0.2, 0.4), 27.3);
    let beside = Seat::on(Vec3::new(0.12, 0.9, 0.2), Vec3::X, 30.0);
    let cases: [(&str, Vec<Seat>, bool); 4] = [
        ("on top, 20 voxels", vec![Seat::on_top(20.0)], true),
        ("on top, 32 voxels", vec![Seat::on_top(32.0)], true),
        ("aslant, 27.3 voxels", vec![aslant], true),
        ("with a twin over it, 30 voxels", vec![beside, beside.mirrored()], false),
    ];
    let mut found = Vec::new();
    for kind in BuiltInMap::ALL {
        let relief = Relief::for_small_stamps(&kind.map()).expect("a shape");
        for (name, seats, one_piece) in &cases {
            for (turned, lift) in [(false, Lift::Added), (true, Lift::Taken)] {
                let (before, shown, made) = lift_of(&relief, seats, turned, lift);
                let judged = judge(&before, &shown, &made, seats, lift);
                let said = format!("{kind:?}, {name}, {lift:?}");
                eprintln!(
                    "{said}: {} voxels in {} pieces, {:.2} voxels apart at worst on {} lines",
                    judged.inside, judged.pieces, judged.apart, judged.lines
                );
                found.push((said, judged, *one_piece));
            }
        }
    }
    // Each is measured before any is judged, so that a run says what all
    // of them came to.
    for (said, judged, one_piece) in found {
        assert!(judged.inside > 400, "{said}: a body of {} voxels", judged.inside);
        assert!(judged.lines > 30, "{said}: measured on only {} lines", judged.lines);
        assert!(!one_piece || judged.pieces == 1, "{said}: {judged:?}");
        if let Err(fault) = sound(&judged) {
            panic!("{said}: {fault}");
        }
    }
}

/// A plateau flat out to half the square's half-width and down to nothing
/// at seven tenths of it, `high` half-widths high: the review's fixture.
fn plateau(high: f32) -> Relief {
    let map = VectorMap::from_fn(65, move |u, v| {
        let share = ((0.7 - (u * u + v * v).sqrt()) / 0.2).clamp(0.0, 1.0);
        Vec3::new(0.0, 0.0, high * share * share * (3.0 - 2.0 * share))
    });
    Relief::for_small_stamps(&map).expect("a shape")
}

/// A low relief is kept or not by how high it is, and not by where the
/// surface under it lies between two planes of voxels. A plateau from 1.2
/// to 2.6 voxels high on a flat face along the grid, the face at five
/// places between two planes: each is one piece, and united with the block
/// its surface is within [`MOST_APART`] of the one the drag showed. One of
/// 0.8 of a voxel leaves nothing, at each of the five.
///
/// Found by the review of pull request 280. A piece was kept if it held a
/// voxel that had been outside the body and was more than a voxel inside
/// it, which asks for a rise of a voxel and as much again as the lowest
/// voxels outside the face are over it: a plateau 1.8 voxels high with
/// those 0.9 over the face was 441 voxels raised and a body with no brick,
/// and so were eight of the fifteen here that are 1.2, 1.5 and 1.8 high.
#[test]
fn a_low_relief_on_a_flat_face_is_kept_wherever_the_face_lies() {
    let half = 20.0;
    let blocks = [0.1_f32, 0.3, 0.5, 0.7, 0.9].map(|offset| (offset, block(40.0 + offset)));
    let mut found = Vec::new();
    for high in [0.8_f32, 1.2, 1.5, 1.8, 1.95, 2.2, 2.6] {
        let relief = plateau(high / half);
        for (offset, block) in &blocks {
            let seat = Seat {
                centre: Vec3::new(64.0, 40.0 + offset, 64.0),
                frame: Mat3::from_cols(Vec3::X, -Vec3::Z, Vec3::Y),
                half,
            };
            let (before, shown, made) = lift_on(block, &relief, &[seat], false, Lift::Added);
            let judged = judge(&before, &shown, &made, &[seat], Lift::Added);
            eprintln!(
                "a plateau {high} voxels high, the face {offset} over a plane of voxels: {} \
                 voxels in {} pieces, {:.2} voxels apart at worst on {} lines",
                judged.inside, judged.pieces, judged.apart, judged.lines
            );
            found.push((high, offset, judged, made.brick_count()));
        }
    }
    for (high, offset, judged, bricks) in found {
        let said = format!("a plateau {high} voxels high, the face {offset} over a plane");
        if high < PROUD {
            assert_eq!(bricks, 0, "{said}: a relief under a voxel high left a body: {judged:?}");
            continue;
        }
        assert_eq!(judged.pieces, 1, "{said}: {judged:?}");
        assert!(judged.lines > 200, "{said}: measured on only {} lines", judged.lines);
        if let Err(fault) = sound(&judged) {
            panic!("{said}: {fault}");
        }
    }
}

/// The underside of what was added is a root in the body it stands on:
/// united with that body, the middle of the join is well inside, where the
/// two surfaces said twice came to nought. And the other way round, a map
/// that raises takes nothing and one that digs adds nothing: an empty
/// body, with no brick in it.
#[test]
fn what_was_added_has_a_root_and_what_was_not_is_nothing() {
    let relief = Relief::for_small_stamps(&BuiltInMap::Stud.map()).expect("a shape");
    let seat = Seat::on_top(32.0);
    let (before, _, made) = lift_of(&relief, &[seat], false, Lift::Added);
    // Under the stud's stem, on the ball's surface as it was and a voxel
    // either side of it.
    for along in [-1.0, 0.0, 1.0] {
        let point = seat.centre + Vec3::Y * along;
        let united = before.sample_world(point).min(made.sample_world(point));
        assert!(united < -0.9, "{along} voxels off the join the union is at {united}");
    }
    // And as deep as its root, which is a voxel and a half, and no deeper.
    let under = made.sample_world(seat.centre - Vec3::Y * 2.0);
    assert!((under - 0.5).abs() < 0.2, "two voxels down it is {under}, and the root ends at 1.5");

    let (_, _, nothing) = lift_of(&relief, &[seat], false, Lift::Taken);
    assert_eq!(nothing.brick_count(), 0, "a stud took something out of the ball");
    let pit = VectorMap::from_fn(65, |u, v| {
        Vec3::new(0.0, 0.0, -0.2 * (1.0 - (u * u + v * v) / 0.36).max(0.0))
    });
    let pit = Relief::for_small_stamps(&pit).expect("a shape");
    let (_, _, nothing) = lift_of(&pit, &[seat], false, Lift::Added);
    assert_eq!(nothing.brick_count(), 0, "a pit added something to the ball");
    let (before, shown, cutter) = lift_of(&pit, &[seat], false, Lift::Taken);
    let judged = judge(&before, &shown, &cutter, &[seat], Lift::Taken);
    assert!(judged.inside > 400 && judged.pieces == 1 && judged.lines > 30, "{judged:?}");
    sound(&judged).expect("a pit's cutter");
}

/// A relief that nowhere raises the surface by a voxel leaves nothing: no
/// film over the square, and no crumbs.
#[test]
fn a_relief_under_a_voxel_high_leaves_nothing() {
    // Three quarters of a voxel at 20 voxels from the middle to the edge.
    let film = VectorMap::from_fn(65, |u, v| {
        Vec3::new(0.0, 0.0, 0.0375 * (1.0 - (u * u + v * v) / 0.64).max(0.0))
    });
    let relief = Relief::for_small_stamps(&film).expect("a shape");
    let (before, shown, made) = lift_of(&relief, &[Seat::on_top(20.0)], false, Lift::Added);
    let raised = (0..170 * 170 * 170)
        .filter(|index| {
            let voxel = IVec3::new(index % 170, index / 170 % 170, index / (170 * 170));
            before.sample_voxel(voxel) > 0.0 && shown.sample_voxel(voxel) < 0.0
        })
        .count();
    assert!(raised > 50, "the fixture's film raised only {raised} voxels");
    assert_eq!(made.brick_count(), 0, "a film under a voxel high left a body");
}

/// A relief is kept by how far its surface rose read at the surface, and
/// not at the voxels under it alone. Issue 306: one low bump leaning far over,
/// the draw the property test below failed on in CI. Its top rose 1.05
/// voxels off the ball (the nearest point of the ball, by 20,000 ways and
/// by a grid a fiftieth of a voxel fine, from the worst of the lines).
/// Under that top the field the stamp left is not a distance: it falls
/// 0.76 over the first voxel down, so the two fields differ by 1.05 at
/// the surface and 0.82 a voxel under it, and the most they differ by at
/// a voxel inside the body shown was 0.98. Kept by that, the bump left an
/// empty body, 1.05 voxels from what the drag showed.
#[test]
fn a_relief_that_rises_a_voxel_between_voxels_is_kept() {
    let bump = Bump {
        at: (-0.240_970_25, 0.0),
        wide: 0.379_551_2,
        high: 0.070_363,
        lean: (-0.311_152_9, -0.341_104_9),
    };
    let relief = Relief::for_small_stamps(&map_of(&[bump], 0.0)).expect("a shape");
    let seat = Seat::on(
        Vec3::new(0.174_201_98, 0.787_380_9, -0.462_736_52),
        Vec3::new(0.0, 0.072_465_93, -0.464_330_8),
        18.259_497,
    );
    let (before, shown, made) = lift_of(&relief, &[seat], false, Lift::Added);
    let judged = judge(&before, &shown, &made, &[seat], Lift::Added);
    eprintln!("{judged:?}");
    assert_eq!(judged.pieces, 1, "{judged:?}");
    sound(&judged).expect("a bump a voxel high");
}

/// The fixture ball with a round bump stamped on its top, `high` voxels
/// high at 20 voxels from the middle of the square to its edge, and the
/// stroke ended: under that bump the field is steeper than a distance.
fn stamped(high: f32) -> Volume {
    stamped_as(high, 0.6, false)
}

/// The fixture ball with a round bump `high` voxels high and `wide` of the
/// square across stamped on its top, or turned inside out (a pit), and the
/// stroke ended.
fn stamped_as(high: f32, wide: f32, turned: bool) -> Volume {
    let mut volume = ball();
    let bump = Bump { at: (0.0, 0.0), wide, high: high / 20.0, lean: (0.0, 0.0) };
    let relief = Relief::for_small_stamps(&map_of(&[bump], 0.0)).expect("a shape");
    let seat = Seat::on_top(20.0);
    volume.begin_stroke();
    let heights = Heights::under(&volume, &relief, seat.centre, seat.frame, seat.half);
    let stamp = Draped::on(&relief, &heights, seat.centre, seat.frame, seat.half, 1.0, turned)
        .expect("a stamp");
    Join::new().stamp(&mut volume, &stamp).expect("a stamp this size fits");
    drop(volume.end_stroke());
    volume.take_dirty(&mut Vec::new());
    volume
}

/// A relief that nowhere raises the surface by a voxel leaves nothing on a
/// body a map was stamped on before, and one that does is kept. The review
/// of pull request 311: on a bump 1.5 voxels high a plateau 0.9 of a voxel
/// high was kept, 1,015 voxels in one piece, because the field before is
/// steeper than a distance there and its reading at the crossing was 1.008.
/// How high each plateau truly stands is the test's own measure with
/// nothing lifted: how far the surface the drag showed is from the body
/// before.
#[test]
fn a_relief_under_a_voxel_high_on_a_stamped_body_leaves_nothing() {
    let seats = [
        ("on top", Seat::on_top(20.0)),
        ("aslant", Seat::on(Vec3::new(0.05, 1.0, 0.03), Vec3::new(1.0, 0.2, 0.4), 20.0)),
    ];
    let body = stamped(1.5);
    let mut found = Vec::new();
    for high in [0.9_f32, 0.95, 1.15] {
        let relief = plateau(high / 20.0);
        for (name, seat) in seats {
            let (before, shown, made) = lift_on(&body, &relief, &[seat], false, Lift::Added);
            let rise = apart(&before, &shown, &Volume::new(1.0), &[seat], Lift::Added).0;
            let judged = judge(&before, &shown, &made, &[seat], Lift::Added);
            eprintln!(
                "a plateau {high} voxels high {name}, {rise:.3} off the stamped body: {} voxels \
                 in {} pieces in {} bricks",
                judged.inside,
                judged.pieces,
                made.brick_count()
            );
            found.push((format!("a plateau {high} voxels high {name}"), high, rise, made, judged));
        }
    }
    for (said, high, rise, made, judged) in found {
        assert!((rise - high).abs() < 0.05, "{said} stands {rise} off the body");
        if high < PROUD {
            assert_eq!(made.brick_count(), 0, "{said} left a body: {judged:?}");
            continue;
        }
        assert_eq!(judged.pieces, 1, "{said}: {judged:?}");
        if let Err(fault) = sound(&judged) {
            panic!("{said}: {fault}");
        }
    }
}

/// A relief that nowhere raises the surface by a voxel leaves nothing over
/// a narrow pit or a narrow bump, where the field before is flatter than a
/// distance, and one that does is kept. The review of pull request 311 at
/// 2285aa6: divided by a steepness under one, the reading at the crossing of a
/// plateau 0.75 of a voxel high, taken out of the ball aslant over a pit 6
/// voxels deep, was 1.013, and 904 voxels were kept where the surface rose
/// 0.923 at the most. How high each stands is the test's own measure with
/// nothing lifted.
#[test]
fn a_relief_under_a_voxel_high_over_a_narrow_pit_leaves_nothing() {
    let aslant = Seat::on(Vec3::new(0.05, 1.0, 0.03), Vec3::new(1.0, 0.2, 0.4), 20.0);
    let cases = [
        ("over a pit 6 deep", 6.0, 0.12, true, 0.75_f32, Lift::Taken),
        ("over a pit 6 deep", 6.0, 0.12, true, 1.15, Lift::Taken),
        ("on a bump 3 high", 3.0, 0.15, false, 0.9, Lift::Taken),
    ];
    for (body, deep, wide, turned, high, lift) in cases {
        let said = format!("a plateau {high} voxels high {body}, {lift:?}");
        let body = stamped_as(deep, wide, turned);
        let (before, shown, made) = lift_on(&body, &plateau(high / 20.0), &[aslant], true, lift);
        let rise = apart(&before, &shown, &Volume::new(1.0), &[aslant], lift).0;
        let judged = judge(&before, &shown, &made, &[aslant], lift);
        eprintln!("{said} stands {rise:.3} off the body: {judged:?}");
        if high < PROUD {
            assert!(rise < PROUD, "{said} stands {rise} off the body");
            assert_eq!(made.brick_count(), 0, "{said} left a body: {judged:?}");
            continue;
        }
        assert!(rise > PROUD, "{said} stands {rise} off the body");
        assert_eq!(judged.pieces, 1, "{said}: {judged:?}");
        if let Err(fault) = sound(&judged) {
            panic!("{said}: {fault}");
        }
    }
}

/// A field before that is a distance from a plane, and a field now a
/// quarter as steep (0.24) with its nought `rise` voxels out from that
/// plane, between the planes of voxels at 31 and 32 along Y, which are in
/// two bricks: written the way round that `lift` reads as an adding, the
/// stroke still open. Where the surface now crosses, the field before is
/// `rise`; at the voxels under it the fields differ by `rise - 0.38` at
/// most.
fn planes(rise: f32, lift: Lift) -> Volume {
    let (top, slope, sign) = (31.5, 0.24, lift.sign());
    let (lo, hi) = (IVec3::new(8, 24, 8), IVec3::new(24, 40, 24));
    let mut volume = Volume::new(1.0);
    volume.edit_voxels(lo, hi, |voxel, _, _| {
        sign * (voxel.y as f32 - (top - rise)).clamp(INSIDE, OUTSIDE)
    });
    volume.take_dirty(&mut Vec::new());
    volume.begin_stroke();
    volume.edit_voxels(lo, hi, |voxel, _, _| sign * slope * (voxel.y as f32 - top));
    volume
}

/// A stroke still open that took a body from `was` to `is`, each a
/// distance in voxels at a voxel, from `lo` to `hi`.
fn stroke(
    (lo, hi): (IVec3, IVec3),
    was: impl Fn(Vec3) -> f32 + Sync,
    is: impl Fn(Vec3) -> f32 + Sync,
) -> Volume {
    let mut volume = Volume::new(1.0);
    volume.edit_voxels(lo, hi, |_, at, _| was(at).clamp(INSIDE, OUTSIDE));
    volume.take_dirty(&mut Vec::new());
    volume.begin_stroke();
    volume.edit_voxels(lo, hi, |_, at, _| is(at).clamp(INSIDE, OUTSIDE));
    volume
}

/// A piece is one piece across the faces of bricks, whichever of the six it
/// crosses. A flat face raised by two voxels up to the last voxel of a brick
/// and by 0.8 past it: the low part stands on the high one's account, and is
/// in the brick beside. And
/// the band round a piece goes on past the face its top is under. And where
/// a stroke adds more than a brick through, the brick within is solid.
#[test]
fn a_piece_is_whole_across_the_faces_of_its_bricks() {
    let (ground, step) = (29.2, 31.5);
    for (axis, turned) in (0..3).flat_map(|axis| [(axis, false), (axis, true)]) {
        // The step is along `axis`, the other way about if `turned`, and the
        // face looks along the axis after it.
        let across = |at: Vec3| if turned { 2.0 * step - at[axis] } else { at[axis] };
        let was = |at: Vec3| at[(axis + 1) % 3] - ground;
        let raised = |at: Vec3| was(at) - if across(at) < step { 2.0 } else { 0.8 };
        let place = |along: i32, up: i32, beside: i32| {
            let mut at = IVec3::ZERO;
            at[axis] = if turned { 63 - along } else { along };
            at[(axis + 1) % 3] = up;
            at[(axis + 2) % 3] = beside;
            at
        };
        let (one, other) = (place(20, 20, 8), place(44, 40, 24));
        let made = lifted(&stroke((one.min(other), one.max(other)), was, raised), Lift::Added);
        let what = format!("along {axis}, turned {turned}");
        let low = made.sample_voxel(place(40, 29, 16));
        assert!(low < 0.0, "{what}: the low part of the piece was dropped: {low}");
        let over = made.sample_voxel(place(24, 32, 16));
        assert!((over - 0.8).abs() < 1e-4, "{what}: over the top, in the brick above: {over}");
    }

    for (lift, none) in [(Lift::Added, OUTSIDE), (Lift::Taken, INSIDE)] {
        let ball = |at: Vec3| lift.sign() * (at.distance(Vec3::splat(15.5)) - 32.0);
        let made = lifted(&stroke((IVec3::splat(-20), IVec3::splat(52)), |_| none, ball), lift);
        assert_eq!(made.sample_voxel(IVec3::splat(16)), INSIDE, "{lift:?}: a ball is hollow");
        // And where the brick within is held as one value before and after,
        // as a field is once it has been made a distance again: what is
        // drawn is half as steep as one, so that it has to be.
        let mut drawn = Volume::new(1.0);
        let (lo, hi) = (IVec3::splat(-20), IVec3::splat(52));
        if lift == Lift::Taken {
            let body = |at: Vec3| 0.5 * (at.distance(Vec3::splat(15.5)) - 34.0);
            drawn.edit_voxels(lo, hi, |_, at, _| body(at).clamp(INSIDE, OUTSIDE));
            drawn.redistance();
        }
        let within = crate::BrickCoord::new(0, 0, 0);
        assert_eq!(one_value(drawn.brick(within)), Some(none), "{lift:?}: not a tile before");
        drawn.begin_stroke();
        drawn.edit_voxels(lo, hi, |_, at, _| (0.5 * ball(at)).clamp(INSIDE, OUTSIDE));
        drawn.redistance();
        assert_eq!(one_value(drawn.brick(within)), Some(-none), "{lift:?}: not a tile after");
        let made = lifted(&drawn, lift);
        assert_eq!(made.sample_voxel(IVec3::splat(16)), INSIDE, "{lift:?}: hollow of tiles");
    }
}

/// The band round a piece is whole where it is in bricks the piece itself is
/// not in: beside its brick across a face, an edge and a corner. A cube a
/// voxel in from every side of its brick, put where there was
/// nothing or cut out of what was solid, comes back as it was drawn.
#[test]
fn the_band_round_a_piece_is_whole_in_the_bricks_beside_it() {
    let side = BRICK_DIM as f32;
    let cube = |at: Vec3| {
        let out =
            (at - Vec3::splat(side * 1.5 - 0.5)).abs() - Vec3::splat((side - 1.0) / 2.0 - 0.5);
        out.max(Vec3::ZERO).length() + out.max_element().min(0.0)
    };
    let (lo, hi) = (IVec3::splat(BRICK_DIM as i32 - 4), IVec3::splat(2 * BRICK_DIM as i32 + 3));
    for (lift, none) in [(Lift::Added, OUTSIDE), (Lift::Taken, INSIDE)] {
        let made = lifted(&stroke((lo, hi), |_| none, |at| lift.sign() * cube(at)), lift);
        for at in 0..40 * 40 * 40 {
            let voxel = lo + IVec3::new(at % 40, at / 40 % 40, at / 1600);
            let (held, drawn) = (made.sample_voxel(voxel), cube(voxel.as_vec3()));
            // Less than [`DIFFERS`] of a change is no part of what was added.
            let off = (held - drawn.clamp(INSIDE, OUTSIDE)).abs();
            assert!(off <= DIFFERS, "{lift:?} at {voxel}: {held}, and drawn {drawn}");
        }
    }
}

/// The reading at the surface is read the way round that adds where the
/// crossing is across the face of a brick, and for what was taken as well
/// as what was added: a rise of 1.05 voxels that only a crossing between
/// two bricks shows is kept, and one of 0.95 leaves nothing. The review of
/// pull request 311 read across a brick face without turning the fields
/// round and every other test passed.
#[test]
fn a_rise_read_across_a_brick_face_is_read_the_way_round_that_adds() {
    for lift in [Lift::Added, Lift::Taken] {
        let kept = lifted(&planes(1.05, lift), lift);
        assert!(kept.brick_count() > 0, "{lift:?}: a rise of 1.05 voxels left nothing");
        assert!(kept.sample_voxel(IVec3::new(16, 31, 16)) < 0.0, "{lift:?}: not under the rise");
        let dropped = lifted(&planes(0.95, lift), lift);
        assert_eq!(dropped.brick_count(), 0, "{lift:?}: a rise of 0.95 voxels left a body");
    }
}

/// A map that leans thickly past its square, lifted, is what the drag showed
/// there too, solid and in one piece; with the map turned inside out what was
/// taken stops at the square, as what was shown does. The bump is nearly that
/// of issue 670, which was hollow past the square and lifted so.
#[test]
fn a_map_that_leans_past_its_square_is_lifted_solid() {
    let bump = Bump { at: (0.7, 0.0), wide: 0.9, high: 0.9, lean: (0.9, 0.0) };
    let relief = Relief::for_small_stamps(&map_of(&[bump], 0.0)).expect("a shape");
    let seat = Seat::on_top(32.0);
    for (turned, lift) in [(false, Lift::Added), (true, Lift::Taken)] {
        let (before, shown, made) = lift_of(&relief, &[seat], turned, lift);
        let judged = judge(&before, &shown, &made, &[seat], lift);
        assert_eq!(judged.pieces, 1, "{lift:?}: {judged:?}");
        if let Err(fault) = sound(&judged) {
            panic!("{lift:?}: {fault}");
        }
        // Up from the ball through the thick of the lean, a tenth of the
        // square past its edge.
        let foot = seat.centre + seat.frame.x_axis * (1.1 * seat.half);
        let solid: Vec<bool> = (-40..40)
            .map(|along| made.sample_world(foot + seat.frame.z_axis * along as f32) < 0.0)
            .collect();
        let runs = solid.chunk_by(|a, b| a == b).filter(|run| run[0]);
        let thick: Vec<usize> = runs.map(<[bool]>::len).collect();
        if turned {
            assert!(thick.is_empty(), "{lift:?} past the square: {thick:?}");
        } else {
            assert!(thick.len() == 1 && thick[0] > 15, "{lift:?} is hollow: {thick:?}");
        }
    }
}

/// A bump of a map: where its middle is on the square, how far it reaches,
/// how high it stands (or how deep it digs), and how far it leans.
#[derive(Debug, Clone, Copy)]
struct Bump {
    at: (f32, f32),
    wide: f32,
    high: f32,
    lean: (f32, f32),
}

fn bump() -> impl Strategy<Value = Bump> {
    (
        (-0.6_f32..0.6, -0.6_f32..0.6),
        crate::testing::float_in(0.12..0.5),
        prop_oneof![crate::testing::float_in(0.06..0.6), -0.4_f32..-0.06],
        (-0.35_f32..0.35, -0.35_f32..0.35),
    )
        .prop_map(|(at, wide, high, lean)| Bump { at, wide, high, lean })
}

/// A map of bumps, on a square that is `rim` high all over: with a rim
/// that is not nought the map is not nought at the edge of its square.
fn map_of(bumps: &[Bump], rim: f32) -> VectorMap {
    VectorMap::from_fn(65, |u, v| {
        bumps.iter().fold(Vec3::new(0.0, 0.0, rim), |moved, bump| {
            let off = ((u - bump.at.0).powi(2) + (v - bump.at.1).powi(2)) / bump.wide.powi(2);
            let share = (1.0 - off).max(0.0).powi(2);
            moved + Vec3::new(bump.lean.0, bump.lean.1, bump.high) * share
        })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(14))]

    /// Whatever the map, wherever on the ball it is set down, however big,
    /// with a twin in the mirror or without, the right way out or turned
    /// inside out, and whichever of what it added and what it took is
    /// lifted: no plate, nothing outside what the drag showed, no piece
    /// that the map nowhere raised by more than a voxel, a mesh with no
    /// open edge, and united with the ball a surface nowhere more than
    /// [`MOST_APART`] from the one the drag showed.
    #[test]
    fn whatever_the_map_what_is_lifted_is_what_it_added(
        bumps in proptest::collection::vec(bump(), 1..4),
        rim in prop_oneof![Just(0.0_f32), crate::testing::float_in(0.04..0.2), -0.2_f32..-0.04],
        out in (-1.0_f32..1.0, 0.25_f32..1.0, -1.0_f32..1.0),
        toward in (-1.0_f32..1.0, -1.0_f32..1.0, -1.0_f32..1.0),
        half in 12.0_f32..34.0,
        twin in any::<bool>(),
        turned in any::<bool>(),
        taken in any::<bool>(),
    ) {
        lifts_what_it_added(&Lifting { bumps, rim, out, toward, half, twin, turned, taken })?;
    }
}

/// What [`whatever_the_map_what_is_lifted_is_what_it_added`] draws: the
/// map's bumps and rim, the seat's way out, its turn and half size, and
/// whether it has a twin, is turned inside out and lifts what it took.
#[derive(Debug, Clone)]
struct Lifting {
    bumps: Vec<Bump>,
    rim: f32,
    out: (f32, f32, f32),
    toward: (f32, f32, f32),
    half: f32,
    twin: bool,
    turned: bool,
    taken: bool,
}

/// [`whatever_the_map_what_is_lifted_is_what_it_added`] for one map and
/// seat.
fn lifts_what_it_added(case: &Lifting) -> TestCaseResult {
    let relief = Relief::for_small_stamps(&map_of(&case.bumps, case.rim));
    prop_assume!(relief.is_ok());
    let relief = relief.expect("a shape");
    let seat = Seat::on(Vec3::from(case.out), Vec3::from(case.toward), case.half);
    let seats = if case.twin { vec![seat, seat.mirrored()] } else { vec![seat] };
    let lift = if case.taken { Lift::Taken } else { Lift::Added };
    let (before, shown, made) = lift_of(&relief, &seats, case.turned, lift);
    let judged = judge(&before, &shown, &made, &seats, lift);
    if let Err(fault) = sound(&judged) {
        return Err(TestCaseError::fail(fault));
    }
    Ok(())
}

/// The maps and seats [`whatever_the_map_what_is_lifted_is_what_it_added`]
/// failed on, as they shrank: the first two when maps were held at their
/// largest and a map's own body was lifted without its plate (pull request
/// 280), the last three while a relief a voxel high came to be read at its
/// surface (pull request 311), when the two surfaces were held to one voxel.
/// They are held to two now ([`MOST_APART`]), and none of the last three
/// fails for a relief read at the voxels alone: a bump a voxel high that is
/// lost leaves the surface a voxel out. The first of those three is the bump of
/// [`a_relief_that_rises_a_voxel_between_voxels_is_kept`], which holds that
/// rule by asking for the body.
///
/// Their seeds drew them from the strategy before `float_in`, which draws
/// others from the same seeds (issue 534).
#[test]
fn the_maps_once_lifted_wrong_lift_what_they_added() {
    for case in [
        Lifting {
            bumps: vec![Bump { at: (0.0, 0.0), wide: 0.12, high: 0.06, lean: (0.0, 0.0) }],
            rim: -0.15479329,
            out: (0.0, 0.25, 0.0),
            toward: (0.0, 0.0, 0.0),
            half: 12.0,
            twin: false,
            turned: false,
            taken: true,
        },
        Lifting {
            bumps: vec![Bump {
                at: (0.0, 0.14244318),
                wide: 0.23257145,
                high: -0.31899694,
                lean: (0.24868634, 0.0),
            }],
            rim: 0.1342303,
            out: (0.0, 0.69382197, -0.2649837),
            toward: (0.0, 0.0, 0.97381574),
            half: 12.0,
            twin: false,
            turned: true,
            taken: false,
        },
        Lifting {
            bumps: vec![Bump {
                at: (-0.24097025, 0.0),
                wide: 0.3795512,
                high: 0.070363,
                lean: (-0.3111529, -0.3411049),
            }],
            rim: 0.0,
            out: (0.17420198, 0.7873809, -0.46273652),
            toward: (0.0, 0.07246593, -0.4643308),
            half: 18.259497,
            twin: false,
            turned: false,
            taken: false,
        },
        Lifting {
            bumps: vec![Bump { at: (0.0, 0.0), wide: 0.12, high: 0.30075404, lean: (0.0, 0.0) }],
            rim: -0.04,
            out: (0.2370748, 0.25, 0.0),
            toward: (0.0, -0.42519382, 0.8140238),
            half: 31.600716,
            twin: false,
            turned: true,
            taken: false,
        },
        Lifting {
            bumps: vec![Bump { at: (0.0, 0.0), wide: 0.12, high: 0.06, lean: (0.0, 0.0) }],
            rim: 0.07036326,
            out: (0.67893547, 0.6538671, -0.4878933),
            toward: (0.8373795, -0.7721863, 0.7825979),
            half: 32.2992,
            twin: false,
            turned: true,
            taken: true,
        },
    ] {
        lifts_what_it_added(&case).unwrap();
    }
}
