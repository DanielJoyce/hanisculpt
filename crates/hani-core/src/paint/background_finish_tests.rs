// SPDX-License-Identifier: AGPL-3.0-only

//! A press, an undo or a change of brush while stamps wait for the relief:
//! what they and the films under them read is worked out there and then, and
//! nothing away from them, which goes on in the background. The paint is the
//! same to the bit as with all of it worked out there and then, which held
//! the window 15 to 26 seconds on a washed ball 60 mm across at 0.1 mm.

use glam::{IVec3, Vec3};

use super::background_tests::{VOXEL, in_background};
use crate::brick::{INSIDE, OUTSIDE};
use crate::brush::{Brush, BrushDirection, BrushKind, Stamp, Symmetry};
use crate::paint::ball::relief_in_background;
use crate::paint::catch::{Drybrush, ball_for};
use crate::paint::field::Rgba;
use crate::paint::layers::Blend;
use crate::paint::stroke::{Catch, Lay, Mode, PaintStroke, Pigment, WaitingStamp};
use crate::testing::tally::counted_here;
use crate::testing::{Patience, painted_cells};
use crate::volume::Volume;

/// The brush, whose ball is not the pooling's.
const RADIUS: f32 = 1.2;

/// A long slab with a rod across it every four millimetres and a wash all
/// over it, on a layer of its own under the one that is painted on.
fn long() -> Volume {
    let mut volume = Volume::new(VOXEL);
    let (lo, hi) = (Vec3::new(-20.0, -1.5, -2.0), Vec3::new(20.0, 1.5, 2.0));
    volume.edit_box(lo, hi, |p, _| {
        let along = (p.x + 20.0).rem_euclid(4.0) - 2.0;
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

/// A stroke of four stamps over the rod at x = -14, or at that and its
/// mirror across the middle.
fn stamps(symmetry: Symmetry) -> Vec<WaitingStamp> {
    let brush = Brush { kind: BrushKind::Paint, radius: RADIUS, ..Brush::default() };
    let pigment =
        Pigment { colour: [240, 230, 210], opacity: 1.0, mode: Mode::Paint, ..Pigment::PLAIN };
    let dry = Drybrush { streak: 0.0, ..Drybrush::default() };
    let lay = Lay { catch: Catch::Raised(dry), seed: 3, ..Lay::loaded(pigment) };
    (0..4)
        .map(|step| {
            let at = Vec3::new(-14.6 + step as f32 * 0.4, 0.8, 0.1 * step as f32);
            let stamp = Stamp::new(at, Vec3::Y, BrushDirection::Add).with_tangent(Vec3::X);
            WaitingStamp { brush, stamp, lay, symmetry, centre: Vec3::ZERO }
        })
        .collect()
}

/// The body with `stamps` waiting on it, and their stroke, which has laid
/// none of them.
fn waiting(before: Before, stamps: &[WaitingStamp]) -> (Volume, PaintStroke) {
    let mut volume = long();
    volume.take_dirty(&mut Vec::new());
    if before != Before::Nothing {
        let far = Vec3::new(14.0, 0.8, 0.0);
        let _ = volume.relief_ready(ball_for(VOXEL, RADIUS), far, far);
        volume.ask_relief_ahead();
    }
    match before {
        Before::Nothing | Before::Asked => {}
        Before::Copying => volume.start_copying(),
        Before::Running => {
            let patience = Patience::with("the relief sent off");
            while volume.relief_busy() && !volume.relief_all_sent_off() {
                volume.pump_relief();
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
    while volume.pump_relief().waiting {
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
    for (before, symmetry) in EVERY
        .into_iter()
        .map(|before| (before, Symmetry::OFF))
        .chain([(Before::Nothing, Symmetry::X)])
    {
        let stamps = stamps(symmetry);
        let case = format!("{before:?}, mirrored {}", symmetry == Symmetry::X);
        let (everything, here) = in_background(|| {
            let (mut everything, mut stroke) = waiting(before, &stamps);
            everything.finish_relief();
            for stamp in &stamps {
                stroke.lay(&mut everything, stamp);
            }
            drop(everything.end_stroke());
            everything.take_dirty(&mut Vec::new());

            let (mut here, mut stroke) = waiting(before, &stamps);
            stroke.lay_waiting(&mut here, &stamps);
            drop(here.end_stroke());
            here.take_dirty(&mut Vec::new());
            let laid = |volume: &Volume| painted_cells(volume, volume.paint());
            assert!(laid(&everything) == laid(&here), "{case}: other paint was laid");
            let mut under = 0;
            for ((at, a), (_, b)) in shown(&everything).into_iter().zip(shown(&here)) {
                let along = at.x as f32 * VOXEL;
                let near = (-15.0..-13.0).contains(&along)
                    || symmetry == Symmetry::X && (13.0..15.0).contains(&along);
                if near {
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
        assert!(shown(&everything) == shown(&here), "{case}: settled, it shows other paint");

        let (mut at_once, mut stroke) = waiting(Before::Nothing, &stamps);
        stroke.lay_waiting(&mut at_once, &stamps);
        drop(at_once.end_stroke());
        at_once.take_dirty(&mut Vec::new());
        assert!(shown(&at_once) == shown(&here), "{case}: not as laid at once");
    }
}

/// How many chunks of the relief a press waits for, with stamps waiting at
/// one end of a long body: those near them, whatever is asked for all over
/// it. And none of them is asked for still, to be worked out twice.
#[test]
fn finishing_the_stamps_works_nothing_out_away_from_them() {
    let ball = ball_for(VOXEL, RADIUS);
    let whole = {
        let volume = long();
        let read = |ball: f32| counted_here(|| drop(volume.relief(ball))).1.rolled;
        read(ball) + read(volume.pooling_reach())
    };
    for before in EVERY {
        let stamps = stamps(Symmetry::OFF);
        in_background(|| {
            let (mut volume, mut stroke) = waiting(before, &stamps);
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
            assert!(volume.relief_busy(), "{before:?}: the rest of the body was given up");
        });
    }
}

/// An export finishes the films, whose colours it bakes, and not what the
/// brushes' balls ask for ahead of need: it works out as much with a ball
/// asked for all over the body as with none.
#[test]
fn finishing_the_films_works_out_no_brush_s_ball() {
    let mut volume = long();
    volume.take_dirty(&mut Vec::new());
    let at_once = shown(&volume);
    in_background(|| {
        let [alone, beside_a_ball] = [Before::Nothing, Before::Asked].map(|before| {
            let (mut volume, _) = waiting(before, &[]);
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
