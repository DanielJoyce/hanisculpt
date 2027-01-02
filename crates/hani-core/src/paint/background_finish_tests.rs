// SPDX-License-Identifier: AGPL-3.0-only

//! A press, an undo or a change of brush while stamps wait for the relief:
//! what they and the films under them read is worked out there and then, and
//! nothing away from them, which goes on in the background. The paint is the
//! same to the bit as with all of it worked out there and then, which held
//! the window 15 to 19 seconds on a washed ball 60 mm across at 0.1 mm.

use std::collections::BTreeSet;

use glam::{IVec3, Vec3};

use super::background_tests::{VOXEL, in_background};
use crate::brick::{INSIDE, OUTSIDE};
use crate::brush::{Brush, BrushDirection, BrushKind, Stamp, Symmetry};
use crate::paint::ball::{quantised, relief_in_background};
use crate::paint::catch::{CatchScratch, Dab, Drybrush, ball_for};
use crate::paint::field::{PaintField, Rgba};
use crate::paint::layers::Blend;
use crate::paint::stroke::{Catch, Lay, Mode, PaintStroke, Pigment, WaitingStamp};
use crate::surface;
use crate::testing::tally::counted_here;
use crate::testing::{Patience, painted_cells};
use crate::volume::Volume;

/// The brush, whose ball is not the pooling's.
const RADIUS: f32 = 1.2;

/// Half the length of a body long enough that most of it is away from the
/// stamps, and of one that is only compared.
const LONG: f32 = 20.0;
const SHORT: f32 = 12.0;

/// How far from the middle the rod is that the stamps are laid over.
fn rod_of(half: f32) -> f32 {
    half - 6.0
}

/// A slab twice `half` long with a rod across it every four millimetres and a
/// wash all over it, on a layer of its own under the one that is painted on.
fn slab(half: f32) -> Volume {
    let mut volume = Volume::new(VOXEL);
    let (lo, hi) = (Vec3::new(-half, -1.5, -2.0), Vec3::new(half, 1.5, 2.0));
    volume.edit_box(lo, hi, |p, _| {
        let along = (p.x + half).rem_euclid(4.0) - 2.0;
        let rod = Vec3::new(along, p.y, 0.0).length() - 0.8;
        (p.y.min(rod) / VOXEL).clamp(INSIDE, OUTSIDE)
    });
    let (lo, hi) = volume.voxel_bounds(lo, hi);
    volume.edit_paint(lo, hi, |_, _, _, _| [230, 225, 215, 255]);
    volume.add_layer("Wash", Blend::Wash).expect("room");
    volume.edit_paint(lo, hi, |_, _, _, _| [40, 30, 20, 255]);
    volume.add_layer("Dust", Blend::Normal).expect("room");
    volume
}

/// What was done about the ball before the stamps came.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Before {
    /// Nothing: it was never used.
    Nothing,
    /// It was used elsewhere on the body, and is asked for all over it.
    Asked,
    /// The same, and the copy of the field for it is being made.
    Copying,
    /// The same, and it is being worked out.
    Running,
}

const EVERY: [Before; 4] = [Before::Nothing, Before::Asked, Before::Copying, Before::Running];

/// A stroke of four stamps over the rod at x = -`rod`, or at that and its
/// mirror across the middle.
fn stamps(rod: f32, symmetry: Symmetry) -> Vec<WaitingStamp> {
    let brush = Brush { kind: BrushKind::Paint, radius: RADIUS, ..Brush::default() };
    let pigment =
        Pigment { colour: [240, 230, 210], opacity: 1.0, mode: Mode::Paint, ..Pigment::PLAIN };
    let dry = Drybrush { streak: 0.0, ..Drybrush::default() };
    let lay = Lay { catch: Catch::Raised(dry), seed: 3, ..Lay::loaded(pigment) };
    (0..4)
        .map(|step| {
            let at = Vec3::new(-rod - 0.6 + step as f32 * 0.4, 0.8, 0.1 * step as f32);
            let stamp = Stamp::new(at, Vec3::Y, BrushDirection::Add).with_tangent(Vec3::X);
            WaitingStamp { brush, stamp, lay, symmetry, centre: Vec3::ZERO }
        })
        .collect()
}

/// `body`, a `slab`, with `stamps` waiting on it, and their stroke, which has
/// laid none of them. If the ball was used, it was over the rod at `rod`, and
/// they are at the other end.
fn waiting(
    (body, rod): (&Volume, f32),
    before: Before,
    stamps: &[WaitingStamp],
) -> (Volume, PaintStroke) {
    let mut volume = body.duplicated(IVec3::ZERO);
    volume.take_dirty(&mut Vec::new());
    if before != Before::Nothing {
        let far = Vec3::new(rod, 0.8, 0.0);
        let _ = volume.relief_ready(ball_for(VOXEL, RADIUS), far, far);
        volume.ask_relief_ahead();
    }
    match before {
        Before::Nothing | Before::Asked => {}
        Before::Copying => volume.start_copying(),
        Before::Running => {
            let patience = Patience::with("the relief sent off");
            while volume.relief_busy() && !volume.relief_all_sent_off() {
                volume.pump_relief(1);
                patience.wait();
            }
        }
    }
    let mut stroke = PaintStroke::new();
    volume.begin_stroke();
    stroke.begin();
    for stamp in stamps {
        let ready = stroke.ready_to_lay(&volume, stamp);
        assert!(!ready || before == Before::Running || !relief_in_background(), "{before:?}");
    }
    (volume, stroke)
}

/// Frames until nothing waits.
fn settle(volume: &mut Volume) {
    let patience = Patience::with("the relief");
    while volume.pump_relief(1).waiting {
        volume.take_dirty(&mut Vec::new());
        patience.wait();
    }
    volume.take_dirty(&mut Vec::new());
}

fn shown(volume: &Volume) -> Vec<(IVec3, Rgba)> {
    painted_cells(volume, volume.display_paint())
}

/// Finished as a press does, the stamps lay the same paint and the films
/// under them pool the same as with everything finished there and then, at
/// once; and once the background has come to its end, so does the whole body,
/// which is then as it is where nothing is worked out in the background.
#[test]
fn finishing_under_the_stamps_shows_what_finishing_everything_does() {
    let (body, rod) = (slab(SHORT), rod_of(SHORT));
    let laid_at_once = |symmetry| {
        let stamps = stamps(rod, symmetry);
        let (mut volume, mut stroke) = waiting((&body, rod), Before::Nothing, &stamps);
        stroke.lay_waiting(&mut volume, &stamps);
        drop(volume.end_stroke());
        volume.take_dirty(&mut Vec::new());
        shown(&volume)
    };
    let (plain, mirrored) = (laid_at_once(Symmetry::OFF), laid_at_once(Symmetry::X));
    for (before, symmetry) in EVERY
        .into_iter()
        .map(|before| (before, Symmetry::OFF))
        .chain([(Before::Nothing, Symmetry::X)])
    {
        let stamps = stamps(rod, symmetry);
        let case = format!("{before:?}, mirrored {}", symmetry == Symmetry::X);
        let at_once = if symmetry == Symmetry::X { &mirrored } else { &plain };
        let (everything, here) = in_background(|| {
            let (mut everything, mut stroke) = waiting((&body, rod), before, &stamps);
            everything.finish_relief();
            for stamp in &stamps {
                stroke.lay(&mut everything, stamp);
            }
            drop(everything.end_stroke());
            everything.take_dirty(&mut Vec::new());

            let (mut here, mut stroke) = waiting((&body, rod), before, &stamps);
            stroke.lay_waiting(&mut here, &stamps);
            drop(here.end_stroke());
            here.take_dirty(&mut Vec::new());
            let laid = |volume: &Volume| painted_cells(volume, volume.paint());
            assert!(laid(&everything) == laid(&here), "{case}: other paint was laid");
            let mut under = 0;
            for ((at, a), (_, b)) in shown(&everything).into_iter().zip(shown(&here)) {
                let along = at.x as f32 * VOXEL;
                let to_the_rod = if symmetry == Symmetry::X { along.abs() } else { -along } - rod;
                if to_the_rod.abs() < 1.0 {
                    assert_eq!(a, b, "{case}: shown at {at}, before any frame");
                    under += 1;
                }
            }
            assert!(under > 1000, "the fixture");
            settle(&mut here);
            assert!(!here.relief_busy(), "{case}: said to be worked out for ever");
            settle(&mut everything);
            (everything, here)
        });
        assert!(shown(&here) == *at_once, "{case}: settled, it is not as laid at once");
        assert!(shown(&everything) == *at_once, "{case}: finished whole, it is not either");
    }
}

/// How many chunks of the relief a press waits for, with stamps waiting at
/// one end of a long body: those near them, whatever is asked for all over
/// it. And none of them is asked for still, to be worked out twice.
#[test]
fn finishing_the_stamps_works_nothing_out_away_from_them() {
    let ball = ball_for(VOXEL, RADIUS);
    let body = slab(LONG);
    let whole = {
        let volume = body.duplicated(IVec3::ZERO);
        let read = |ball: f32| counted_here(|| drop(volume.relief(ball))).1.rolled;
        read(ball) + read(volume.pooling_reach())
    };
    for before in EVERY {
        let stamps = stamps(rod_of(LONG), Symmetry::OFF);
        in_background(|| {
            let (mut volume, mut stroke) = waiting((&body, rod_of(LONG)), before, &stamps);
            let ((), did) = counted_here(|| {
                stroke.lay_waiting(&mut volume, &stamps);
                drop(volume.end_stroke());
                volume.take_dirty(&mut Vec::new());
            });
            assert!(did.rolled * 3 < whole, "{before:?}: {} chunks of {whole}", did.rolled);
            if before != Before::Running {
                assert!(did.rolled > 0, "{before:?}: nothing was counted");
            }
            assert_eq!(volume.relief_asked_for_twice(), 0, "{before:?}");
            // What was all sent off may be done by now: that it was not given up
            // is the test above's, which reads the whole of it in the end.
            let may_be_done = before == Before::Running;
            assert!(volume.relief_busy() || may_be_done, "{before:?}: the rest was given up");
        });
    }
}

/// An export finishes the films, whose colours it bakes, and not what the
/// brushes' balls ask for ahead of need: it works out as much with a ball
/// asked for all over the body as with none.
#[test]
fn finishing_the_films_works_out_no_brush_s_ball() {
    let body = slab(SHORT);
    let mut volume = body.duplicated(IVec3::ZERO);
    volume.take_dirty(&mut Vec::new());
    let at_once = shown(&volume);
    in_background(|| {
        let [alone, beside_a_ball] = [Before::Nothing, Before::Asked].map(|before| {
            let (mut volume, _) = waiting((&body, rod_of(SHORT)), before, &[]);
            assert!(volume.films_wait_for_relief(), "the fixture");
            let ((), did) = counted_here(|| volume.finish_films());
            assert!(!volume.films_wait_for_relief(), "{before:?}: a film still waits");
            assert_eq!(volume.relief_busy(), before == Before::Asked, "{before:?}");
            volume.take_dirty(&mut Vec::new());
            assert!(shown(&volume) == at_once, "{before:?}: not as put together at once");
            did.rolled
        });
        assert!(alone > 0, "nothing was counted");
        assert_eq!(beside_a_ball, alone, "the ball was worked out as well");
    });
}

/// Each ball is worked out once for the stamps that wait, however the pen's
/// pressure went from one of them to the next: sizes that read by one kept
/// ball are one, two taken in turns are two, and more than a body keeps at
/// once are still one each. (The one more is the films' own.) And what is laid
/// is what the stamps lay one by one.
#[test]
fn every_ball_of_the_waiting_stamps_is_worked_out_once() {
    let (body, rod) = (slab(SHORT), rod_of(SHORT));
    let cases = [
        ("one size", [1.2, 1.2, 1.2, 1.2], 1),
        ("a hair apart", [1.2, 1.201, 1.202, 1.203], 1),
        ("to and fro", [1.2, 1.5, 1.2, 1.5], 2),
        ("pressing on", [1.2, 1.35, 1.5, 1.7], 4),
    ];
    for (case, sizes, balls) in cases {
        let mut stamps = stamps(rod, Symmetry::OFF);
        for (stamp, size) in stamps.iter_mut().zip(sizes) {
            stamp.brush.radius = size;
        }
        let kept: BTreeSet<u32> =
            sizes.iter().map(|size| quantised(ball_for(VOXEL, *size)).to_bits()).collect();
        assert_eq!(kept.len(), balls, "{case}: the fixture");
        let (mut one_by_one, mut stroke) = waiting((&body, rod), Before::Nothing, &stamps);
        for stamp in &stamps {
            stroke.lay(&mut one_by_one, stamp);
        }
        in_background(|| {
            let (mut volume, mut stroke) = waiting((&body, rod), Before::Nothing, &stamps);
            let ((), did) = counted_here(|| stroke.lay_waiting(&mut volume, &stamps));
            assert_eq!(did.times_rolled, balls as u64 + 1, "{case}");
            let laid = |volume: &Volume| painted_cells(volume, volume.paint());
            assert!(laid(&volume) == laid(&one_by_one), "{case}: other paint was laid");
        });
    }
}

/// What is asked for under a stamp and ahead of need all over the body is
/// asked for once, whichever was asked first: twice, it came home by the one
/// and was worked out again by the other.
#[test]
fn what_is_asked_for_now_is_not_asked_for_ahead_as_well() {
    let (body, rod) = (slab(SHORT), rod_of(SHORT));
    let stamps = stamps(rod, Symmetry::OFF);
    in_background(|| {
        let (volume, _) = waiting((&body, rod), Before::Asked, &stamps);
        assert_eq!(volume.relief_asked_for_twice(), 0, "ahead of need, and then now");
        let (volume, _) = waiting((&body, rod), Before::Nothing, &stamps);
        volume.ask_relief_ahead();
        assert_eq!(volume.relief_asked_for_twice(), 0, "now, and then ahead of need");
        assert!(volume.relief_busy(), "the fixture");
    });
}

/// A touch reads the ball at the surface a voxel is paint for, up to a band
/// from the voxel and so outside the box of the stamp. The ball is worked out
/// there as well: where it was not, what was read hung on what else had been.
/// Of a stamp laid, and of what is shown under the ring.
#[test]
fn a_touch_reads_the_ball_nowhere_that_it_was_not_worked_out() {
    let body = slab(6.0);
    let (mut outside, mut scratch) = (0, CatchScratch::default());
    for step in 0..30 {
        let radius = 0.6 + 0.01 * (step % 7) as f32;
        let ball = ball_for(VOXEL, radius);
        let at = Vec3::new(-3.0 + 0.19 * step as f32, 0.5, 0.07 * (step % 5) as f32);
        let mut stamp = stamps(0.0, Symmetry::OFF)[0];
        stamp.stamp.centre = at;
        stamp.brush.radius = radius;
        let mut laid = body.duplicated(IVec3::ZERO);
        laid.begin_stroke();
        PaintStroke::new().lay(&mut laid, &stamp);
        let shown = body.duplicated(IVec3::ZERO);
        let WaitingStamp { brush, stamp, lay, symmetry, centre } = stamp;
        let dab = Dab { brush, stamp, pigment: lay.pigment, symmetry, centre };
        drop(shown.drybrush_would_catch(&dab, Drybrush::default(), &mut scratch));
        let (lo, hi) = body.voxel_bounds(at - radius, at + radius);
        for (z, y, x) in (lo.z..=hi.z)
            .flat_map(|z| (lo.y..=hi.y).map(move |y| (z, y)))
            .flat_map(|(z, y)| (lo.x..=hi.x).map(move |x| (z, y, x)))
        {
            let voxel = IVec3::new(x, y, z);
            if !PaintField::paintable(body.sample_voxel(voxel)) {
                continue;
            }
            let Some(foot) = surface::foot(|voxel| body.sample_voxel(voxel), voxel) else {
                continue;
            };
            let off = foot.at.cmplt(lo.as_vec3()).any() || foot.at.cmpgt(hi.as_vec3()).any();
            outside += usize::from(off);
            let read = foot.at * VOXEL;
            for (which, volume) in [("laid", &laid), ("shown", &shown)] {
                let relief = volume.relief_as_kept();
                assert!(
                    relief.covers(ball, read, read),
                    "{which} at {at}, {radius} mm: {voxel} reads {} outside {lo} to {hi}",
                    foot.at
                );
            }
        }
    }
    assert!(outside > 100, "the fixture: {outside} read outside their stamp's box");
}
