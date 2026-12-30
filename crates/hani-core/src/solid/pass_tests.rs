// SPDX-License-Identifier: AGPL-3.0-only

//! Many solids joined in one pass are what each of them in turn is, to the
//! bit, whatever the mask, and the shortcuts of the pass leave out nothing.

use super::*;
use crate::brush::Flip;
use crate::solid::{End, Form, How, Lent, MOST_BLEND, Mirrored, Placed, Step, body};
use crate::testing::{Noise, assert_same_bits};
use crate::volume::BrickVerdict;

const CENTRE: Vec3 = Vec3::splat(48.0);
const RADIUS: f32 = 22.0;

/// A ball under a mask of every strength: free on one side, protected on the
/// other, and between the two in grades, over and beside the ball. `inverted`
/// turns it over.
fn masked_ball(masked: bool, inverted: bool) -> Volume {
    let mut volume = Volume::new(1.0);
    volume.seed_sphere(CENTRE, RADIUS);
    if masked {
        let (lo, hi) = (IVec3::splat(8), IVec3::splat(88));
        volume.edit_mask(lo, hi, |voxel, _, _| ((voxel.x - 30) * 9).clamp(0, 255) as u8);
        volume.mask_mut_unrecorded().set_inverted(inverted);
    }
    volume
}

/// A way to join solids to a body.
type Joined<'a> = &'a dyn Fn(&mut Volume, &[&dyn Solid], How);

/// Each solid in turn, and of each every voxel of its box in turn: the rule
/// itself, with nothing left out.
fn one_after_another(volume: &mut Volume, solids: &[&dyn Solid], how: How) {
    let blend = width_of(how).min(wide::NARROW);
    let reach = OUTSIDE + blend;
    let every = |_: &crate::BrickPreview| BrickVerdict::Whole;
    let write = |volume: &mut Volume, lo, hi, joined: &(dyn Fn(IVec3, f32) -> f32 + Sync)| {
        volume.edit_voxels_where(
            lo,
            hi,
            0,
            true,
            crate::Settled::NONE,
            every,
            |voxel, _, value, free| {
                let joined = joined(voxel, value).clamp(INSIDE, OUTSIDE);
                value + (joined - value) * free
            },
        );
    };
    for solid in solids {
        let pad = Vec3::splat(reach + 1.0);
        let (low, high) = solid.bounds();
        let (lo, hi) = volume.voxel_bounds(low - pad, high + pad);
        let mut before = crate::FieldRegion::new();
        volume.snapshot_before(lo, hi, &mut before);
        write(volume, lo, hi, &|voxel, value| {
            let off = solid.distance(voxel.as_vec3());
            if off >= reach || (off >= solid.sure() && off < OUTSIDE) {
                value
            } else if how.cut {
                taken_out(value, before.get(voxel), off, blend)
            } else {
                value.min(nearer(before.get(voxel), off, blend))
            }
        });
        let reached = wide_part(how)
            .and_then(|width| wide::Spreads::default().reaches(volume, *solid, how.cut, width));
        if let Some(reached) = reached {
            let (lo, hi) = reached.span();
            write(volume, lo, hi, &|voxel, value| match reached.at(voxel) {
                Some(reached) if how.cut => value.max(reached),
                Some(reached) => value.min(reached),
                None => value,
            });
        }
    }
}

/// A cable that crosses itself and leaves the ball, with its ends, and a few
/// of each other kind of solid, every other one in a mirror.
fn with_solids(random: &mut Noise, then: impl FnOnce(&[&dyn Solid])) {
    let mut unit = || random.below(2001) as f32 / 1000.0 - 1.0;
    let lender =
        body(1.0, &[&Placed::on(Form::Box, CENTRE, Vec3::Y, Vec3::X, 9.0, 0.0).expect("a box")]);
    let extent = lender.surface_bounds().expect("a body with a surface");
    let radius = 1.0 + unit().abs() * 2.0;
    let (turns, tilt) = (1.5 + unit(), unit());
    let points: Vec<Vec3> = (0..=24)
        .map(|step| {
            let along = step as f32 / 24.0;
            let turn = along * turns * std::f32::consts::TAU;
            let (sin, cos) = turn.sin_cos();
            let out = Vec3::new(cos, sin * tilt.cos(), sin * tilt.sin() + along * 0.6);
            CENTRE + out.normalize() * (RADIUS + along * 9.0)
        })
        .collect();
    let steps: Vec<Step> =
        points.windows(2).map(|run| Step { from: run[0], to: run[1], radius }).collect();
    let end = End::Ball.piece(points[24], points[24] - points[23], radius);
    let towards = Vec3::new(unit(), unit(), unit()).normalize();
    let at = CENTRE + towards * RADIUS;
    let placed: Vec<Placed> = Form::ALL
        .iter()
        .filter_map(|form| {
            Placed::on(*form, at, towards, Vec3::X, 5.0 + 6.0 * unit().abs(), unit() * 0.4)
        })
        .collect();
    let lent = Lent::on(&lender, extent, at, towards, Vec3::Z, 4.0 + 4.0 * unit().abs(), 0.0);
    let mut solids: Vec<&dyn Solid> = steps.iter().map(|step| step as &dyn Solid).collect();
    solids.extend(end.iter().map(|end| end as &dyn Solid));
    solids.extend(placed.iter().map(|placed| placed as &dyn Solid));
    solids.extend(lent.iter().map(|lent| lent as &dyn Solid));
    let flip = Flip::mirror(Vec3::new(1.0, -1.0, 1.0), CENTRE);
    let twins: Vec<Mirrored<'_>> = solids.iter().map(|of| Mirrored { of: *of, flip }).collect();
    let all: Vec<&dyn Solid> = solids
        .iter()
        .zip(&twins)
        .enumerate()
        .flat_map(|(at, (solid, twin))| {
            [Some(*solid), (at % 2 == 1).then_some(twin as &dyn Solid)].into_iter().flatten()
        })
        .collect();
    then(&all);
}

/// One pass over many solids leaves what each in turn leaves, every voxel
/// asked, and the same undo: a cable that crosses itself, each form, a body
/// lent, some mirrored; added and cut, at every width of join; free, and
/// under a mask of every strength either way up; and again after a stroke has
/// already added something.
#[test]
fn many_solids_in_one_pass_are_what_each_in_turn_is() {
    let mut random = Noise::seeded(586);
    for round in 0..15 {
        let how = How { cut: round % 2 == 1, blend: [0.0, 1.0, 2.0, 3.5, MOST_BLEND][round % 5] };
        let (masked, inverted) = (round % 3 > 0, round % 3 == 2);
        with_solids(&mut random, |solids| {
            let what = format!("round {round}, {how:?}, masked {masked}, inverted {inverted}");
            let run = |join: Joined| {
                let mut volume = masked_ball(masked, inverted);
                volume.begin_stroke();
                // The first of them the other way about, so that the stroke
                // has something of its own in it.
                join(&mut volume, &solids[..3], How { cut: !how.cut, ..how });
                join(&mut volume, solids, how);
                volume.end_stroke().expect("an edit");
                volume
            };
            let pass = run(&|volume, solids, how| Join::new().add_all(volume, solids, how));
            let rule = run(&one_after_another);
            assert_same_bits(&pass, &rule, &what);
            let each = |volume: &mut Volume, solids: &[&dyn Solid], how| {
                solids.iter().for_each(|solid| Join::new().add(volume, *solid, how));
            };
            let each = run(&each);
            assert_same_bits(&pass, &each, &what);
            assert!(
                !crate::testing::same_field(&pass, &masked_ball(masked, inverted)),
                "{what}: nothing"
            );
        });
    }
}

/// What a block of voxels is said to be is true of each of its voxels: one
/// left alone has every voxel out of the solid's reach, and a sunk one's are
/// all past the end of the band. Of the steepest solid there may be, faced
/// along the block's diagonal, and slid a fiftieth of a voxel at a time so
/// that some block's nearest corner is only just out of it.
#[test]
fn what_a_block_is_said_to_be_is_true_of_every_voxel_of_it() {
    struct Slope(f32);
    impl Solid for Slope {
        fn distance(&self, point: Vec3) -> f32 {
            (point.element_sum() / 3.0_f32.sqrt() - self.0) * STEEPEST
        }
        fn bounds(&self) -> (Vec3, Vec3) {
            (Vec3::ZERO, Vec3::splat(BRICK_DIM as f32 - 1.0))
        }
        fn steady(&self) -> bool {
            true
        }
    }
    let rules = Rules::of(How { cut: false, blend: 1.0 }, 1.0);
    let mut said = [0; 2];
    for step in 0..100 {
        let solid = Slope(25.0 + step as f32 * 0.02);
        for index in 0..IN_A_BRICK as i32 {
            let across = BLOCKS as i32;
            let block =
                IVec3::new(index % across, index / across % across, index / (across * across));
            // The steepest way is the diagonal, so these two of its voxels
            // are the nearest and the furthest.
            let low = block << BLOCK_SHIFT;
            let nearest = solid.distance(low.as_vec3());
            let furthest = solid.distance((low + (BLOCK as i32 - 1)).as_vec3());
            let kind = rules.of_block(&solid, low);
            match kind {
                None => assert!(nearest >= rules.reach - 1.0e-3, "{block} is far, {nearest} off"),
                Some(Kind::Sunk) => {
                    assert!(furthest <= INSIDE + 1.0e-3, "{block} is sunk, at {furthest}");
                }
                Some(_) => continue,
            }
            said[usize::from(kind.is_some())] += 1;
        }
    }
    assert!(said[0] > 1000 && said[1] > 1000, "far and sunk: {said:?}");
}

/// Solids joined as a body are told a step each, however they are shared out,
/// and stopped on the way they are no body.
#[test]
fn a_body_of_many_solids_tells_how_far_it_is_and_stops() {
    use crate::progress::Progress;
    let steps: Vec<Step> = (0..200)
        .map(|at| {
            let from = Vec3::new(at as f32, (at as f32 * 0.2).sin() * 30.0, 0.0);
            Step { from, to: from + Vec3::ONE, radius: 2.0 }
        })
        .collect();
    let solids: Vec<&dyn Solid> = steps.iter().map(|step| step as &dyn Solid).collect();
    let whole = Progress::default();
    let made = crate::solid::body_telling(1.0, &solids, whole.whole()).expect("not stopped");
    assert_eq!(whole.thousandths(), 1000, "not all of it was told");
    assert!(made.brick_count() > 10);
    let stopped = Progress::that_stops_at(300);
    assert!(crate::solid::body_telling(1.0, &solids, stopped.whole()).is_none());
    assert!(stopped.thousandths() < 1000, "stopped, and all of it was done");
}
