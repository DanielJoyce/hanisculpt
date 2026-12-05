// SPDX-License-Identifier: AGPL-3.0-only

//! What a map lifted off a body is held to: the rules of the module's
//! documentation, counted voxel by voxel, for the three maps that come
//! with the application and for maps drawn at random.

use glam::{IVec3, Mat3, Vec3};
use proptest::prelude::*;

use super::*;
use crate::solid::{BuiltInMap, Draped, Heights, Join, Relief, VectorMap};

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

/// The fixture ball as it was, the ball with `relief` stamped at each of
/// `seats`, which is what a drag shows, and what [`lifted`] makes of that
/// stroke.
fn lift_of(relief: &Relief, seats: &[Seat], turned: bool, lift: Lift) -> (Volume, Volume, Volume) {
    let before = ball();
    let mut shown = ball();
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

/// What a lifted body is judged by. Each count is of voxels, and each but
/// the first two is to be nought.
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
    /// voxel inside the body shown, that are not inside it.
    missing: usize,
    /// Pieces of it with no voxel that stands a voxel proud.
    specks: usize,
    /// Edges of its mesh that only one triangle uses.
    open_edges: usize,
}

/// Judge `made` against the body `before` and the body `shown`, over the
/// whole of the fixture and of `made`. For [`Lift::Taken`] the two bodies
/// are read inside out, where taking is adding.
fn judge(before: &Volume, shown: &Volume, made: &Volume, lift: Lift) -> Judged {
    let sign = lift.sign();
    let reach = (RADIUS * 2.2) as i32;
    let (mut lo, mut hi) =
        (CENTRE.as_ivec3() - IVec3::splat(reach), CENTRE.as_ivec3() + IVec3::splat(reach));
    if let Some((low, high)) = made.world_bounds() {
        let (low, high) = made.voxel_bounds(low, high);
        (lo, hi) = (lo.min(low), hi.max(high));
    }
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
    for index in 0..cells {
        let voxel = at(index);
        let (was, is, own) = (
            sign * before.sample_voxel(voxel),
            sign * shown.sample_voxel(voxel),
            made.sample_voxel(voxel),
        );
        differs[index] = (is - was).abs() > 0.5;
        inside[index] = own < 0.0;
        proud[index] = was > 0.0 && is < -1.0;
        if proud[index] && own >= 0.0 {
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
    judged
}

/// The rules every lifted body keeps, whatever was stamped.
fn sound(judged: &Judged) -> Result<(), String> {
    let faults = [
        (judged.plate, "voxels of a plate where the map did nothing"),
        (judged.outside, "voxels outside the body the drag showed"),
        (judged.missing, "voxels the map raised by more than a voxel are missing"),
        (judged.specks, "pieces that nowhere stand a voxel proud"),
        (judged.open_edges, "open edges in its mesh"),
    ];
    match faults.iter().find(|(count, _)| *count > 0) {
        Some((count, what)) => Err(format!("{count} {what}: {judged:?}")),
        None => Ok(()),
    }
}

/// Each of the three maps that come with the application, set down on top
/// of the ball at two sizes and lifted: what it added is one piece, with
/// no plate under it, nowhere outside what the drag showed, with all of
/// what the map raised in it, and a mesh with no open edge. Turned inside
/// out with the invert key, what it took is the cutter, held to the same.
#[test]
fn a_map_lifted_is_what_it_added_and_no_plate() {
    for kind in BuiltInMap::ALL {
        let relief = Relief::of(&kind.map()).expect("a shape");
        for half in [20.0, 32.0] {
            for (turned, lift) in [(false, Lift::Added), (true, Lift::Taken)] {
                let (before, shown, made) = lift_of(&relief, &[Seat::on_top(half)], turned, lift);
                let judged = judge(&before, &shown, &made, lift);
                let said = format!("{kind:?}, {half} voxels, {lift:?}");
                assert!(judged.inside > 400, "{said}: a body of {} voxels", judged.inside);
                assert_eq!(judged.pieces, 1, "{said}: {judged:?}");
                if let Err(fault) = sound(&judged) {
                    panic!("{said}: {fault}");
                }
            }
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
    let relief = Relief::of(&BuiltInMap::Stud.map()).expect("a shape");
    let seat = Seat::on_top(32.0);
    let (before, _, made) = lift_of(&relief, &[seat], false, Lift::Added);
    // Under the stud's stem, on the ball's surface as it was and a voxel
    // either side of it.
    for along in [-1.0, 0.0, 1.0] {
        let point = seat.centre + Vec3::Y * along;
        let united = before.sample_world(point).min(made.sample_world(point));
        assert!(united < -0.9, "{along} voxels off the join the union is at {united}");
    }
    // And no deeper than its root.
    assert!(made.sample_world(seat.centre - Vec3::Y * (ROOT + 1.0)) > 0.0, "the root goes on down");

    let (_, _, nothing) = lift_of(&relief, &[seat], false, Lift::Taken);
    assert_eq!(nothing.brick_count(), 0, "a stud took something out of the ball");
    let pit = VectorMap::from_fn(65, |u, v| {
        Vec3::new(0.0, 0.0, -0.2 * (1.0 - (u * u + v * v) / 0.36).max(0.0))
    });
    let pit = Relief::of(&pit).expect("a shape");
    let (_, _, nothing) = lift_of(&pit, &[seat], false, Lift::Added);
    assert_eq!(nothing.brick_count(), 0, "a pit added something to the ball");
    let (before, shown, cutter) = lift_of(&pit, &[seat], false, Lift::Taken);
    let judged = judge(&before, &shown, &cutter, Lift::Taken);
    assert!(judged.inside > 400 && judged.pieces == 1, "{judged:?}");
    sound(&judged).expect("a pit's cutter");
}

/// A relief that is nowhere a voxel high leaves nothing: no film over the
/// square, and no crumbs.
#[test]
fn a_relief_under_a_voxel_high_leaves_nothing() {
    // Three quarters of a voxel at 20 voxels from the middle to the edge.
    let film = VectorMap::from_fn(65, |u, v| {
        Vec3::new(0.0, 0.0, 0.0375 * (1.0 - (u * u + v * v) / 0.64).max(0.0))
    });
    let relief = Relief::of(&film).expect("a shape");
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
        0.12_f32..0.5,
        prop_oneof![0.06_f32..0.6, -0.4_f32..-0.06],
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
    #![proptest_config(ProptestConfig::with_cases(20))]

    /// Whatever the map, wherever on the ball it is set down, however big,
    /// with a twin in the mirror or without, the right way out or turned
    /// inside out, and whichever of what it added and what it took is
    /// lifted: no plate, nothing outside what the drag showed, all of what
    /// was raised by more than a voxel, no piece that nowhere stands a
    /// voxel proud, and a mesh with no open edge.
    #[test]
    fn whatever_the_map_what_is_lifted_is_what_it_added(
        bumps in proptest::collection::vec(bump(), 1..4),
        rim in prop_oneof![Just(0.0_f32), 0.04_f32..0.2, -0.2_f32..-0.04],
        out in (-1.0_f32..1.0, 0.25_f32..1.0, -1.0_f32..1.0),
        toward in (-1.0_f32..1.0, -1.0_f32..1.0, -1.0_f32..1.0),
        half in 12.0_f32..34.0,
        twin in any::<bool>(),
        turned in any::<bool>(),
        taken in any::<bool>(),
    ) {
        let relief = Relief::of(&map_of(&bumps, rim));
        prop_assume!(relief.is_ok());
        let relief = relief.expect("a shape");
        let seat = Seat::on(Vec3::from(out), Vec3::from(toward), half);
        let seats = if twin { vec![seat, seat.mirrored()] } else { vec![seat] };
        let lift = if taken { Lift::Taken } else { Lift::Added };
        let (before, shown, made) = lift_of(&relief, &seats, turned, lift);
        let judged = judge(&before, &shown, &made, lift);
        if let Err(fault) = sound(&judged) {
            return Err(TestCaseError::fail(fault));
        }
    }
}
