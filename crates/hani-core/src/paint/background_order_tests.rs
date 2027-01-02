// SPDX-License-Identifier: AGPL-3.0-only

//! The relief worked out in the background, whatever comes while it is: a
//! change to the shape, to the stack of layers or to how far a wash pools
//! leaves no film waiting for what nobody works out (issue 812), and no
//! film put together from the shape as it was (issue 813).

use glam::Vec3;
use proptest::prelude::*;

use super::background_tests::{HIGH, LOW, VOXEL, in_background, rods, shown};
use crate::brick::BrickCoord;
use crate::paint::ball::STROKES_AHEAD;
use crate::paint::far_field::Region;
use crate::paint::field::PaintBrick;
use crate::paint::layers::Blend;
use crate::testing::{Patience, float_in};
use crate::undo::StrokeEdit;
use crate::volume::Volume;

/// What is done to a body between two frames.
#[derive(Debug, Clone, Copy)]
enum Step {
    /// This many frames, whatever has arrived.
    Frames(usize),
    /// Frames until all that is asked for is being worked out.
    SendOff,
    /// A stroke that adds a ball of clay here, or takes one away.
    Sculpt {
        at: Vec3,
        radius: f32,
        adds: bool,
    },
    /// The last stroke not yet undone put back as it was, with no frame
    /// between it and what comes next.
    Undo,
    /// Paint laid on the active layer over a box round here.
    Paint {
        at: Vec3,
        tone: u8,
    },
    Add(Blend),
    Show {
        layer: usize,
        shown: bool,
    },
    MergeDown(usize),
    Flatten,
    Delete(usize),
    Reorder {
        from: usize,
        to: usize,
    },
    Reach(f32),
    Pooling(f32),
    /// A brush asks for the shape under a ball this size here.
    Ask {
        at: Vec3,
        ball: f32,
    },
    /// The whole body asked for ahead of need.
    Ahead,
    /// Everything asked for is worked out here and now.
    Finish,
    /// What a ball this size and the films read here is, and no more: a
    /// press while a stamp waits.
    FinishHere {
        at: Vec3,
        ball: f32,
    },
}

impl Step {
    /// Taken on `volume`; `strokes` holds the strokes an undo can take back.
    fn take(self, volume: &mut Volume, strokes: &mut Vec<StrokeEdit>) {
        let layers = volume.layers().metas().len();
        match self {
            Step::Frames(turns) => {
                for _ in 0..turns {
                    frame(volume);
                }
            }
            Step::SendOff => send_off(volume),
            Step::Sculpt { at, radius, adds } => {
                strokes.extend(sculpt(volume, at, radius, adds));
            }
            Step::Undo => {
                if let Some(stroke) = strokes.pop() {
                    volume.apply_edit(stroke);
                }
            }
            Step::Paint { at, tone } => {
                let (lo, hi) = volume.voxel_bounds(at - 1.2, at + 1.2);
                volume.edit_paint(lo, hi, |_, _, _, _| [tone, 255 - tone, 90, 255]);
            }
            Step::Add(blend) => {
                volume.add_layer("Film", blend);
            }
            Step::Show { layer, shown } => show(volume, layer % layers, shown),
            Step::MergeDown(layer) => {
                let _ = volume.merge_layer_down(layer % layers);
            }
            Step::Flatten => drop(volume.flatten_layers()),
            Step::Delete(layer) => volume.delete_layer(layer % layers),
            Step::Reorder { from, to } => volume.reorder_layer(from % layers, to % layers),
            Step::Reach(reach) => volume.set_pooling_reach(reach),
            Step::Pooling(pooling) => volume.set_pooling(pooling),
            Step::Ask { at, ball } => {
                volume.relief_ready(ball, at - 0.6, at + 0.6);
            }
            Step::Ahead => volume.ask_relief_ahead(),
            Step::Finish => volume.finish_relief(),
            Step::FinishHere { at, ball } => {
                let here = [Region { lo: at - 0.6, hi: at + 0.6 }];
                volume.finish_relief_over(ball, &here);
                volume.finish_films_over(&here);
            }
        }
    }
}

/// One frame: the relief's turn, and the films put together.
fn frame(volume: &mut Volume) {
    volume.pump_relief(1);
    volume.take_dirty(&mut Vec::new());
}

/// Frames until all that is asked for is being worked out, or nothing is
/// asked for. What is worked out is then filed by the next frame at the
/// soonest.
fn send_off(volume: &mut Volume) {
    volume.take_dirty(&mut Vec::new());
    let patience = Patience::with("the relief sent off");
    while volume.relief_busy() && !volume.relief_all_sent_off() {
        volume.pump_relief(1);
        volume.take_dirty(&mut Vec::new());
        patience.wait();
    }
}

fn sculpt(volume: &mut Volume, at: Vec3, radius: f32, adds: bool) -> Option<StrokeEdit> {
    volume.begin_stroke();
    let grown = Vec3::splat(radius + 0.4);
    volume.edit_box(at - grown, at + grown, move |p, old| {
        let ball = ((p - at).length() - radius) / VOXEL;
        if adds { old.min(ball) } else { old.max(-ball) }
    });
    let stroke = volume.end_stroke();
    volume.take_dirty(&mut Vec::new());
    stroke
}

fn show(volume: &mut Volume, layer: usize, shown: bool) {
    let mut meta = volume.layers().metas()[layer].clone();
    meta.visible = shown;
    volume.set_layer_meta(layer, meta);
}

/// Frames until nothing waits; `false` if a film waits and nobody works
/// anything out for it. Decided by what a frame does and not by a clock: with
/// nothing asked for or being worked out, before it or after, every frame puts
/// a brick together again or none ever will.
fn settles(volume: &mut Volume) -> bool {
    volume.take_dirty(&mut Vec::new());
    let patience = Patience::with("the relief");
    loop {
        let idle = !volume.relief_busy();
        let news = volume.pump_relief(1);
        volume.take_dirty(&mut Vec::new());
        if !news.waiting && !volume.relief_busy() && !volume.films_wait_for_relief() {
            return true;
        }
        if idle && !volume.relief_busy() && news.films == 0 {
            return false;
        }
        patience.wait();
    }
}

/// A light ground and a dark wash over the whole fixture.
fn washed() -> Volume {
    let mut volume = rods();
    let (lo, hi) = volume.voxel_bounds(LOW, HIGH);
    volume.edit_paint(lo, hi, |_, _, _, _| [230, 225, 215, 255]);
    volume.add_layer("Wash", Blend::Wash).expect("room");
    volume.edit_paint(lo, hi, |_, _, _, _| [40, 30, 20, 255]);
    volume
}

/// How many voxels show other paint than when `steps` are taken with the
/// relief worked out as it is asked for, and the most any differs by; or
/// `None` if a film waits for ever.
fn differ(steps: &[Step]) -> Option<(usize, u8)> {
    let mut at_once = washed();
    at_once.take_dirty(&mut Vec::new());
    let mut strokes = Vec::new();
    for step in steps {
        step.take(&mut at_once, &mut strokes);
        at_once.take_dirty(&mut Vec::new());
    }
    let mut later = washed();
    let settled = in_background(|| {
        let mut strokes = Vec::new();
        for step in steps {
            step.take(&mut later, &mut strokes);
        }
        settles(&mut later)
    });
    if !settled {
        return None;
    }
    let (a, b) = (shown(&at_once), shown(&later));
    let far = |(a, b): (&[u8; 4], &[u8; 4])| {
        a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0)
    };
    let off: Vec<u8> = a.iter().zip(&b).map(far).filter(|far| *far > 0).collect();
    Some((off.len(), off.iter().copied().max().unwrap_or(0)))
}

/// Where the thin rod meets the slab, and beside the groove.
const FOOT: Vec3 = Vec3::new(-2.9, 0.1, 0.0);

/// Clay added while the relief under it is being worked out for the first
/// time: what comes back was read from the shape as it was, and is worked
/// out again (issue 813). It was filed as fresh, as the chunk was not held
/// when the shape changed and so was not marked.
#[test]
fn a_shape_changed_while_it_is_read_is_read_again() {
    let clay = Step::Sculpt { at: FOOT, radius: 0.7, adds: true };
    assert_eq!(differ(&[Step::SendOff, clay]), Some((0, 0)));
}

/// The same where the ball it is read by is let go while its chunks are
/// being worked out, and asked for again: a brush's ball, of which the last
/// two are kept, or the pooling's, once it is another.
#[test]
fn a_ball_let_go_while_it_is_read_is_read_again() {
    let clay = |x: f32| Step::Sculpt { at: Vec3::new(x, 0.1, 0.0), radius: 0.7, adds: true };
    let ask = |ball: f32| Step::Ask { at: Vec3::new(3.5, 0.0, 0.0), ball };
    let steps = [
        Step::SendOff,
        // Asked for at another reach, and at three more balls after it.
        Step::Reach(0.5),
        ask(0.3),
        ask(0.7),
        ask(1.4),
        // Changed there: the first ball's is let go with its count.
        clay(-2.9),
        Step::Reach(crate::paint::occlusion::POOLING_REACH),
    ];
    assert_eq!(differ(&steps), Some((0, 0)));
}

/// A stroke undone, a brush that asks for the shape before any frame, and
/// another stroke: the brush found the relief out of date and began an empty
/// one, so that no chunk near the second stroke was held to be marked, and
/// the films there waited for what nobody worked out.
#[test]
fn a_stroke_undone_and_a_brush_that_asks_leave_no_film_waiting() {
    let carve = |x: f32| Step::Sculpt { at: Vec3::new(x, 0.1, 0.0), radius: 0.6, adds: false };
    let ask = Step::Ask { at: Vec3::ZERO, ball: 0.7 };
    let (read, drawn) = (Step::Finish, Step::Frames(2));
    // Nothing waits before the undo, which is what a first stroke that is
    // still being read would hide.
    let steps = [read, drawn, carve(1.0), read, drawn, Step::Undo, ask, carve(3.0)];
    assert_eq!(differ(&steps), Some((0, 0)));
}

/// The bricks of `volume`, and what each shows.
fn bricks_shown(volume: &Volume) -> Vec<(BrickCoord, Option<PaintBrick>)> {
    let seen = volume.display_paint();
    volume.brick_coords().map(|coord| (coord, seen.brick(coord).cloned())).collect()
}

/// *Pooling* moved in every frame, and no frame between two of its steps, puts
/// every film right in turn: a brick marked anew keeps the turn it had.
#[test]
fn a_slider_dragged_without_a_stop_starves_no_film() {
    let drag = |volume: &mut Volume, step: f32| volume.set_pooling(0.3 + step * 0.01);
    // Which bricks a drag changes at all: those with a crease in them.
    let mut volume = washed();
    drag(&mut volume, 0.0);
    volume.take_dirty(&mut Vec::new());
    let first = bricks_shown(&volume);
    drag(&mut volume, 30.0);
    volume.take_dirty(&mut Vec::new());
    let changed = bricks_shown(&volume).into_iter().zip(&first).filter(|(now, was)| now != *was);
    let mut left: Vec<BrickCoord> = changed.map(|((coord, _), _)| coord).collect();
    assert!(left.len() > 2, "{} bricks, too few to starve one", left.len());

    drag(&mut volume, 0.0);
    volume.take_dirty(&mut Vec::new());
    in_background(|| {
        drag(&mut volume, 15.0);
        // One a frame, so that each has had its turn in as many frames as wait.
        for step in 0..volume.films_waiting() {
            drag(&mut volume, 15.0 + (step % 16) as f32);
            frame(&mut volume);
            let now = bricks_shown(&volume);
            let same = |coord: &BrickCoord| {
                let at = now.iter().position(|(other, _)| other == coord).expect("a brick");
                now[at] == first[at]
            };
            left.retain(same);
        }
    });
    assert!(left.is_empty(), "never put right: {left:?}");
}

/// A body whose films all wait after a step of *Pooling*, its relief read, with
/// a stroke at its end just done and that read too; and the stroke's bricks.
fn a_stroke_among_waiting_films() -> (Volume, Vec<BrickCoord>) {
    let bricks_of_a_stroke = |pooling: Option<f32>| {
        let mut volume = washed();
        assert!(settles(&mut volume));
        if let Some(pooling) = pooling {
            volume.set_pooling(pooling);
        }
        stroke_at_the_end(&mut volume, true);
        let waiting = volume.films_to_put_right();
        (volume, waiting)
    };
    let (_, of_the_stroke) = bricks_of_a_stroke(None);
    let (volume, all) = bricks_of_a_stroke(Some(0.5));
    let (some, all) = (of_the_stroke.len(), all.len());
    assert!(some > 1 && some <= STROKES_AHEAD && some < all, "{some} of {all}: the fixture");
    (volume, of_the_stroke)
}

/// A stroke at one end of the fixture, and the shape read after it, with no
/// film put right meanwhile.
fn stroke_at_the_end(volume: &mut Volume, adds: bool) {
    sculpt(volume, Vec3::new(4.6, 0.1, 0.0), 0.5, adds);
    let patience = Patience::with("the shape after a stroke");
    while volume.pump_relief(0).arrived || volume.relief_busy() {
        patience.wait();
    }
}

/// What a stroke has just touched is put right before what a slider left
/// waiting: it shows the shape as it was, where someone is looking.
#[test]
fn a_strokes_films_go_ahead_of_a_sliders() {
    in_background(|| {
        let (mut volume, of_the_stroke) = a_stroke_among_waiting_films();
        for _ in 0..of_the_stroke.len() {
            frame(&mut volume);
        }
        let mut late = volume.films_to_put_right();
        late.retain(|coord| of_the_stroke.contains(coord));
        assert!(late.is_empty(), "behind the slider's: {late:?}");
    });
}

/// And strokes that go on and on, each bringing its bricks back before they are
/// all put right, hold up no other for ever: nor do they with a press of paint
/// between them, which puts all the films under it right at once.
#[test]
fn strokes_that_never_stop_starve_no_film() {
    in_background(|| {
        for presses in [false, true] {
            let (mut volume, of_the_stroke) = a_stroke_among_waiting_films();
            let others = |volume: &Volume| {
                let waiting = volume.films_to_put_right();
                waiting.iter().filter(|coord| !of_the_stroke.contains(coord)).count()
            };
            let before = others(&volume);
            for step in 0..=STROKES_AHEAD {
                frame(&mut volume);
                if presses {
                    let at = Vec3::new(4.6, 0.1, 0.0);
                    volume.finish_films_over(&[Region { lo: at - 0.05, hi: at + 0.05 }]);
                }
                // Clay off and on by turns: the same again would change nothing.
                stroke_at_the_end(&mut volume, step % 2 == 1);
                let waiting = volume.films_to_put_right();
                let back = of_the_stroke.iter().all(|coord| waiting.contains(coord));
                assert!(back, "stroke {step} brought its bricks back");
            }
            assert!(others(&volume) < before, "with presses {presses}: none had its turn");
        }
    });
}

/// A reach that is being read for the films is read to its end though the
/// setting has moved on, and the films go by it before they go by the setting:
/// begun afresh at each step, a drag would show none of them until it stopped.
#[test]
fn a_reach_is_read_to_its_end_though_the_setting_moves_on() {
    let mut volume = washed();
    volume.set_pooling_reach(1.0);
    volume.take_dirty(&mut Vec::new());
    in_background(|| {
        volume.set_pooling_reach(0.7);
        frame(&mut volume);
        volume.set_pooling_reach(0.5);
        let mut drawn_by = vec![volume.film_ball()];
        let patience = Patience::with("the films by the setting");
        while drawn_by.last() != Some(&0.5) {
            frame(&mut volume);
            drawn_by.push(volume.film_ball());
            patience.wait();
        }
        drawn_by.dedup();
        assert_eq!(drawn_by, [1.0, 0.7, 0.5]);
    });
}

/// Films that wait for their turn and are put together whole for another
/// reason, as all of a body just opened are, wait no more: nothing is put
/// together again that is right.
#[test]
fn a_film_put_together_meanwhile_waits_no_more() {
    let mut volume = washed();
    volume.take_dirty(&mut Vec::new());
    in_background(|| {
        volume.set_pooling(0.5);
        assert!(volume.films_waiting() > 0, "a step of Pooling put them all together at once");
        volume.restack();
        volume.take_dirty(&mut Vec::new());
        assert_eq!(volume.films_waiting(), 0);
    });
}

/// A film hidden while it waits, and the pooling's reach changed: nobody
/// asks for the relief at the new reach, and nothing waits for it (issue
/// 812). Shown again, it pools at the new reach.
#[test]
fn a_film_hidden_while_it_waits_waits_no_more() {
    let clay = Step::Sculpt { at: FOOT, radius: 0.7, adds: true };
    let hide = Step::Show { layer: 1, shown: false };
    let show = Step::Show { layer: 1, shown: true };
    assert_eq!(differ(&[clay, hide, Step::SendOff, Step::Reach(0.5)]), Some((0, 0)));
    assert_eq!(differ(&[clay, hide, Step::SendOff, Step::Reach(0.5), show]), Some((0, 0)));
}

/// And it is let go by the next frame, not once the shape has been read for
/// nobody.
#[test]
fn a_hidden_film_is_let_go_by_the_next_frame() {
    let mut volume = washed();
    in_background(|| {
        volume.take_dirty(&mut Vec::new());
        assert!(volume.films_wait_for_relief(), "nothing to let go");
        show(&mut volume, 1, false);
        volume.pump_relief(1);
        assert_eq!(volume.films_waiting(), 0, "bricks wait for a film nobody sees");
    });
}

/// A film that is still shown asks again, at the new reach.
#[test]
fn a_film_whose_reach_changes_while_it_waits_is_read_at_the_new_one() {
    let clay = Step::Sculpt { at: FOOT, radius: 0.7, adds: true };
    assert_eq!(differ(&[clay, Step::SendOff, Step::Reach(0.5)]), Some((0, 0)));
    assert_eq!(differ(&[Step::SendOff, Step::Reach(0.5), clay]), Some((0, 0)));
}

/// Asked for ahead of need where the relief is worked out as it is needed,
/// nothing is: nobody would ever work it out, and it would be said to be
/// worked out for ever.
#[test]
fn nothing_is_asked_for_ahead_where_nobody_works_ahead() {
    let mut volume = washed();
    volume.take_dirty(&mut Vec::new());
    assert!(volume.relief_ready(0.7, FOOT, FOOT), "worked out at once");
    volume.ask_relief_ahead();
    assert!(!volume.relief_busy(), "asked for, and nobody to work it out");
}

/// Everything finished (`finish_relief`) while the field is being copied for what is to be sent
/// off, which takes a big body several frames: all of it is worked out
/// there and then, and nothing is left marked as being worked out. (Left
/// so, the status line read the shape for ever, and nothing could ask for
/// those chunks again: the third road of issue 812.)
#[test]
fn what_is_being_copied_when_all_is_finished_is_worked_out() {
    let mut volume = washed();
    in_background(|| {
        volume.take_dirty(&mut Vec::new());
        volume.start_copying();
        assert!(volume.relief_busy() && volume.films_wait_for_relief());
        volume.finish_relief();
        assert!(!volume.relief_busy(), "still said to be worked out");
        assert!(!volume.films_wait_for_relief(), "a film still waits");
        volume.take_dirty(&mut Vec::new());
    });
    let mut at_once = washed();
    at_once.take_dirty(&mut Vec::new());
    assert!(shown(&volume) == shown(&at_once), "not the paint worked out at once");
}

/// The two other sequences the ticket names, where the film is baked into the
/// paint under it while it waits: a lone wash flattened, and one merged down
/// before a new glaze is laid. The pooling's reach changed or not.
#[test]
fn a_lone_film_flattened_while_it_waits_waits_no_more() {
    let clay = Step::Sculpt { at: FOOT, radius: 0.7, adds: true };
    for reach in [Step::Frames(1), Step::Reach(0.5)] {
        let steps = [clay, Step::Delete(0), Step::Flatten, Step::SendOff, reach];
        assert_eq!(differ(&steps), Some((0, 0)), "{steps:?}");
    }
}

#[test]
fn a_film_merged_while_it_waits_waits_no_more_under_a_new_glaze() {
    let clay = Step::Sculpt { at: FOOT, radius: 0.7, adds: true };
    let glaze = [Step::Add(Blend::Glaze), Step::Paint { at: -FOOT, tone: 60 }];
    for reach in [Step::Frames(1), Step::Reach(0.5)] {
        let steps = [clay, Step::MergeDown(1), Step::SendOff, reach, glaze[0], glaze[1]];
        assert_eq!(differ(&steps), Some((0, 0)), "{steps:?}");
    }
}

fn step() -> impl Strategy<Value = Step> {
    let at = || (-4.0f32..4.0, -0.5f32..1.0, -1.5f32..1.5).prop_map(|(x, y, z)| Vec3::new(x, y, z));
    let reach = prop::sample::select(vec![0.3f32, 0.5, 1.0, 1.6]);
    prop_oneof![
        3 => (1usize..5).prop_map(Step::Frames),
        3 => Just(Step::SendOff),
        4 => (at(), 0.3f32..0.9, any::<bool>())
            .prop_map(|(at, radius, adds)| Step::Sculpt { at, radius, adds }),
        2 => Just(Step::Undo),
        2 => (at(), any::<u8>()).prop_map(|(at, tone)| Step::Paint { at, tone }),
        2 => prop::sample::select(vec![Blend::Normal, Blend::Wash, Blend::Glaze, Blend::Contrast])
            .prop_map(Step::Add),
        2 => (0usize..4, any::<bool>()).prop_map(|(layer, shown)| Step::Show { layer, shown }),
        1 => (0usize..4).prop_map(Step::MergeDown),
        1 => Just(Step::Flatten),
        1 => (0usize..4).prop_map(Step::Delete),
        1 => (0usize..4, 0usize..4).prop_map(|(from, to)| Step::Reorder { from, to }),
        2 => reach.prop_map(Step::Reach),
        1 => (0.0f32..1.0).prop_map(Step::Pooling),
        2 => (at(), float_in(0.3..1.6)).prop_map(|(at, ball)| Step::Ask { at, ball }),
        1 => Just(Step::Ahead),
        1 => Just(Step::Finish),
        2 => (at(), float_in(0.3..1.6)).prop_map(|(at, ball)| Step::FinishHere { at, ball }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Whatever is done while the relief is worked out, the frames after it
    /// come to an end, with the paint shown that is shown when every relief
    /// is worked out as it is asked for: to one unit of 255, which a few
    /// voxels in a few of a thousand sequences are off by. There it is the
    /// kept relief that differs and not how far the films are put together
    /// again: from a relief worked out anew they are the same. Why it
    /// differs is not known.
    #[test]
    fn whatever_comes_while_the_shape_is_read_the_films_end_right(
        steps in prop::collection::vec(step(), 1..10),
    ) {
        let off = differ(&steps);
        prop_assert!(off.is_some_and(|(_, by)| by <= 1), "{:?}", off);
    }
}

/// The two sequences this found while it was written (pull request 835): a
/// relief asked for again after frames, for a stroke that carves and for a reach.
#[test]
fn what_changes_the_shape_after_a_frame_leaves_the_films_right() {
    let carved = [Step::Frames(2), Step::Sculpt { at: Vec3::ZERO, radius: 0.3, adds: false }];
    let hidden = [Step::Frames(1), Step::Show { layer: 1, shown: false }, Step::Reach(0.3)];
    for steps in [&carved[..], &hidden] {
        let off = differ(steps);
        assert!(off.is_some_and(|(_, by)| by <= 1), "{steps:?}: {off:?}");
    }
}

/// The same with a count, for a round of thousands: how many of
/// `HANI_ORDERS` sequences (1500) end with a film waiting for ever, and how
/// many in other paint.
#[test]
#[ignore = "a count, minutes long"]
fn how_many_orders_go_wrong() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
    let orders = std::env::var("HANI_ORDERS").ok().and_then(|n| n.parse().ok()).unwrap_or(1500);
    let rng = TestRng::from_seed(RngAlgorithm::ChaCha, &[7; 32]);
    let mut runner = TestRunner::new_with_rng(Config::default(), rng);
    let sequence = prop::collection::vec(step(), 1..10);
    let (mut stuck, mut busy, mut other) = (0, 0, 0);
    for order in 0..orders {
        let steps = sequence.new_tree(&mut runner).expect("a sequence").current();
        match std::panic::catch_unwind(|| differ(&steps)) {
            Err(_) => {
                busy += 1;
                println!("{order}: said to be worked out for ever: {steps:?}");
            }
            Ok(Some((0, _))) => {}
            Ok(Some((voxels, by))) => {
                other += 1;
                println!("{order}: {voxels} voxels, by up to {by}: {steps:?}");
            }
            Ok(None) => {
                stuck += 1;
                println!("{order}: waits for ever: {steps:?}");
            }
        }
    }
    println!(
        "of {orders} sequences {stuck} wait for ever, {busy} are busy for ever and {other} end in \
         other paint"
    );
}
