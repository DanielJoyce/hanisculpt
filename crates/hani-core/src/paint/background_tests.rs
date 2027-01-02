// SPDX-License-Identifier: AGPL-3.0-only

//! The relief worked out in the background (round three of the rolling
//! ball): a stroke lays the same paint whether its relief was ready or
//! waited for, a film lies flat until its relief arrives and then pools as
//! it would have at once, and the end of a stroke that changed the field
//! works nothing out itself.

use glam::{IVec3, Vec3};

use crate::brick::{BrickCoord, INSIDE, OUTSIDE};
use crate::brush::{
    Brush, BrushDirection, BrushKind, BrushScratch, FalloffCurve, MoveStroke, Stamp, Symmetry,
};
use crate::mesh::{BrickMesh, MeshScratch};
use crate::paint::ball::{MOST_BALLS, Relief, relief_in_background, set_relief_in_background};
use crate::paint::catch::{Drybrush, Sponge};
use crate::paint::field::Rgba;
use crate::paint::layers::Blend;
use crate::paint::stroke::{Catch, Lay, Mode, PaintStroke, Pigment, WaitingStamp};
use crate::testing::Patience;
use crate::volume::Volume;

pub(super) const VOXEL: f32 = 0.1;

/// The box the fixture lies in: along Z the strokes and the places read, and
/// the brush's ball past them.
pub(super) const LOW: Vec3 = Vec3::new(-5.0, -2.0, -2.4);
pub(super) const HIGH: Vec3 = Vec3::new(5.0, 2.5, 2.4);

/// A slab with rods on it, one thinner than the other, and a groove: crests
/// a drybrush catches, a fold a film pools in.
pub(super) fn rods() -> Volume {
    let mut volume = Volume::new(VOXEL);
    volume.edit_box(LOW, HIGH, |p, _| {
        let thin = Vec3::new(p.x + 2.0, p.y, 0.0).length() - 0.6;
        let thick = Vec3::new(p.x - 1.5, p.y, 0.0).length() - 1.1;
        let groove = (p.x.abs() - 0.15).max(-0.5 - p.y);
        (p.y.max(-groove).min(thin).min(thick) / VOXEL).clamp(INSIDE, OUTSIDE)
    });
    volume.take_dirty(&mut Vec::new());
    volume
}

/// Every voxel's paint, as shown, over the fixture, whatever size it is now.
pub(super) fn shown(volume: &Volume) -> Vec<Rgba> {
    let (lo, hi) = Volume::new(VOXEL).voxel_bounds(LOW, HIGH);
    let mut out = Vec::new();
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                out.push(volume.display_paint().at(IVec3::new(x, y, z)));
            }
        }
    }
    out
}

/// Set the relief to the background on this thread for `work`, and back.
pub(super) fn in_background<T>(work: impl FnOnce() -> T) -> T {
    set_relief_in_background(true);
    let out = work();
    set_relief_in_background(false);
    out
}

/// A dark wash over a light ground, all over the fixture.
fn wash(volume: &mut Volume) {
    let (lo, hi) = volume.voxel_bounds(LOW, HIGH);
    volume.edit_paint(lo, hi, |_, _, _, _| [230, 225, 215, 255]);
    volume.add_layer("Wash", Blend::Wash).expect("room");
    volume.edit_paint(lo, hi, |_, _, _, _| [40, 30, 20, 255]);
    volume.take_dirty(&mut Vec::new());
}

/// Pump the relief, as frames do, until nothing waits.
fn settle(volume: &mut Volume) {
    let mut dirty = Vec::new();
    let patience = Patience::with("the relief");
    loop {
        let news = volume.pump_relief(1);
        volume.take_dirty(&mut dirty);
        if !news.waiting {
            return;
        }
        patience.wait();
    }
}

/// A drybrush stroke over the rods, with a touch of `catch`: each stamp
/// laid as soon as it can be, the relief pumped between, as frames do.
fn stroke(volume: &mut Volume, catch: Catch) {
    let brush = Brush { kind: BrushKind::Paint, radius: 1.2, ..Brush::default() };
    let pigment =
        Pigment { colour: [240, 230, 210], opacity: 1.0, mode: Mode::Paint, ..Pigment::PLAIN };
    let lay = Lay { catch, seed: 3, ..Lay::loaded(pigment) };
    let mut stroke = PaintStroke::new();
    volume.begin_stroke();
    stroke.begin();
    for step in 0..12 {
        let at = Vec3::new(-4.0 + step as f32 * 0.66, 1.3, -0.5 + step as f32 * 0.08);
        let stamp = Stamp::new(at, Vec3::Y, BrushDirection::Add).with_tangent(Vec3::X);
        let patience = Patience::with("the relief under a stamp");
        let next = WaitingStamp { brush, stamp, lay, symmetry: Symmetry::OFF, centre: Vec3::ZERO };
        while !stroke.ready_to_lay(volume, &next) {
            volume.pump_relief(1);
            patience.wait();
        }
        stroke.lay(volume, &next);
    }
    drop(volume.end_stroke());
    volume.take_dirty(&mut Vec::new());
}

/// A mirrored stroke waits for the relief under each side's own sweep, and
/// for none of what lies between the two: with it worked out at both ends of
/// a bar alone, a stamp at one end is ready.
#[test]
fn a_mirrored_stroke_waits_for_no_relief_between_its_sides() {
    let brush = Brush { kind: BrushKind::Paint, radius: 0.4, ..Brush::default() };
    let pigment = Pigment { opacity: 1.0, mode: Mode::Paint, ..Pigment::PLAIN };
    let lay = Lay { catch: Catch::Raised(Drybrush::default()), ..Lay::loaded(pigment) };
    let stamp = Stamp::new(Vec3::new(15.0, 0.0, 0.0), Vec3::Y, BrushDirection::Add);
    let ball = crate::paint::catch::ball_for(VOXEL, brush.radius);
    let mut volume = Volume::new(VOXEL);
    volume.edit_box(Vec3::new(-16.0, -1.0, -1.0), Vec3::new(16.0, 0.5, 1.0), |p, _| {
        (p.y / VOXEL).clamp(INSIDE, OUTSIDE)
    });
    in_background(|| {
        let ready_at = |volume: &Volume, x: f32| {
            let at = Vec3::new(x, 0.0, 0.0);
            volume.relief_ready(ball, at - 0.8, at + 0.8)
        };
        let patience = Patience::with("the relief under a stamp and its mirror");
        while !(ready_at(&volume, 15.0) & ready_at(&volume, -15.0)) {
            volume.pump_relief(1);
            patience.wait();
        }
        let stroke = PaintStroke::new();
        let ready = stroke.ready_to_lay(
            &volume,
            &WaitingStamp { brush, stamp, lay, symmetry: Symmetry::X, centre: Vec3::ZERO },
        );
        assert!(ready, "it waits for more than its two sides");
        assert!(!ready_at(&volume, 0.0), "the fixture's middle was worked out too");
    });
}

/// The same drybrush and sponge strokes leave the same paint, voxel for
/// voxel, with the relief worked out beforehand over the whole body, worked
/// out on this thread as each stamp asks, and worked out in the background
/// while the stamps wait: what a chunk holds does not depend on which
/// others it was worked out with, nor when.
#[test]
fn a_stroke_lays_the_same_paint_whether_its_relief_waited_or_not() {
    // As it is before any stroke: what a stroke is told from.
    let bare = shown(&rods());
    for catch in [
        Catch::Raised(Drybrush { streak: 0.0, ..Drybrush::default() }),
        Catch::Specks(Sponge::default()),
    ] {
        let mut ready = rods();
        let ball = crate::paint::catch::ball_for(VOXEL, 1.2);
        drop(ready.relief(ball));
        stroke(&mut ready, catch);
        let mut asked = rods();
        stroke(&mut asked, catch);
        let mut waited = rods();
        in_background(|| stroke(&mut waited, catch));
        let (ready, asked, waited) = (shown(&ready), shown(&asked), shown(&waited));
        let laid = ready.iter().zip(&bare).filter(|(a, b)| a != b).count();
        assert!(laid > 200, "{catch:?} laid only {laid} voxels");
        let differ = |a: &[Rgba], b: &[Rgba]| a.iter().zip(b).filter(|(a, b)| a != b).count();
        assert_eq!(differ(&ready, &asked), 0, "{catch:?}: built whole and built as asked differ");
        assert_eq!(differ(&ready, &waited), 0, "{catch:?}: built whole and waited for differ");
    }
}

/// A wash put together before its relief is worked out lies flat: no voxel
/// is darker for lying in the groove. When the relief arrives it is put
/// together again, and is then what it is put together at once.
#[test]
fn a_film_lies_flat_until_its_relief_arrives_and_then_pools() {
    let tone = |volume: &Volume, at: Vec3| {
        let rgba = volume.display_paint().at((at / VOXEL).round().as_ivec3());
        u32::from(rgba[0]) + u32::from(rgba[1]) + u32::from(rgba[2])
    };
    let (floor, flat) = (Vec3::new(0.0, -0.45, 0.0), Vec3::new(-3.6, -0.05, 1.2));
    let mut at_once = rods();
    wash(&mut at_once);
    let mut later = rods();
    in_background(|| {
        wash(&mut later);
        assert!(later.relief_busy(), "nothing was asked for");
        assert_eq!(
            tone(&later, floor),
            tone(&later, flat),
            "the wash pooled before its relief was worked out"
        );
        settle(&mut later);
    });
    assert!(tone(&at_once, floor) + 30 < tone(&at_once, flat), "the groove does not pool");
    assert!(shown(&at_once) == shown(&later), "pooled late and pooled at once differ");
}

/// The end of a sculpt stroke over a wash works none of the relief out:
/// the chunks near it are read as they were and sent off, and come back as
/// a relief worked out whole from the edited field.
#[test]
fn the_end_of_a_sculpt_stroke_sends_its_relief_off_and_it_comes_back_fresh() {
    let mut volume = rods();
    in_background(|| {
        drop(volume.relief(1.0));
        let draw = Brush {
            kind: BrushKind::Draw,
            radius: 0.8,
            strength: 0.4,
            falloff: FalloffCurve::Smooth,
            ..Brush::default()
        };
        volume.begin_stroke();
        let stamp = Stamp::new(Vec3::new(3.5, 0.0, 1.0), Vec3::Y, BrushDirection::Add);
        draw.apply(&mut volume, &stamp, &mut BrushScratch::new());
        drop(volume.end_stroke());
        assert!(volume.relief_busy(), "the stroke's end sent nothing off");
        settle(&mut volume);
    });
    let whole = Relief::build(&volume, 1.0);
    let kept = volume.relief(1.0);
    let mut worst: f32 = 0.0;
    for x in -40..=40 {
        for z in [0.4_f32, 1.0, 1.6] {
            let at = Vec3::new(x as f32 * 0.1, 0.6, z);
            let at = at - volume.gradient_world(at) * volume.sample_world(at) * VOXEL;
            let (a, b) = (kept.rolled(at, 1.0), whole.rolled(at, 1.0));
            worst = worst.max((a.shut_mm - b.shut_mm).abs()).max((a.convex - b.convex).abs());
        }
    }
    assert_eq!(worst, 0.0, "sent off and worked out whole differ by {worst}");
}

/// Every colour and finish drawn of `volume`, a brick at a time.
fn drawn(volume: &Volume) -> Vec<(BrickCoord, Vec<Rgba>, Vec<Rgba>)> {
    let (mut scratch, mut mesh) = (MeshScratch::new(), BrickMesh::default());
    let mut coords: Vec<BrickCoord> = volume.brick_coords().collect();
    coords.sort_unstable();
    let of = |coord: BrickCoord| {
        volume.mesh_brick(coord, &mut scratch, &mut mesh);
        (coord, mesh.paint.clone(), mesh.finish.clone())
    };
    coords.into_iter().map(of).collect()
}

/// While a sculpt stroke is down a film is put together where a mesh reads it
/// and no further, and what is drawn after every stamp is what is drawn of the
/// whole of it; and once the stroke has ended and its relief is back, the whole
/// of it is what it would have been at once (issue 238).
#[test]
fn a_film_under_a_stroke_is_drawn_as_the_whole_of_it_is_and_ends_so() {
    let brush = |kind| Brush {
        kind,
        radius: 0.9,
        strength: 0.7,
        falloff: FalloffCurve::Smooth,
        ..Brush::default()
    };
    // Each stamp's drawing and what is kept after it, the stack put together
    // whole before each or left as the stroke has it; then what it ends as.
    let sculpt = |whole: bool| {
        let mut volume = rods();
        wash(&mut volume);
        let (lo, hi) = volume.voxel_bounds(LOW, HIGH);
        volume.add_layer("Gloss", Blend::Varnish).expect("room");
        let gloss = [crate::paint::Finish::Gloss.code(), 0, 0, 255];
        volume.edit_paint(lo, hi, |at, _, _, _| if at.x > 0 { gloss } else { [0; 4] });
        in_background(|| {
            volume.restack();
            volume.take_dirty(&mut Vec::new());
            settle(&mut volume);
            let mut seen = Vec::new();
            let mut scratch = BrushScratch::new();
            for (stroke, kind) in [BrushKind::Draw, BrushKind::Smooth].into_iter().enumerate() {
                volume.begin_stroke();
                for step in 0..6 {
                    let at = Vec3::new(-2.4 + step as f32 * 0.8, 0.6, 0.3 * stroke as f32);
                    let way =
                        if step % 3 == 2 { BrushDirection::Subtract } else { BrushDirection::Add };
                    brush(kind).apply(&mut volume, &Stamp::new(at, Vec3::Y, way), &mut scratch);
                    scratch.finish_frame(&mut volume);
                    if whole {
                        volume.restack();
                    }
                    volume.take_dirty(&mut Vec::new());
                    seen.push((drawn(&volume), shown(&volume)));
                }
                drop(volume.end_stroke());
                volume.take_dirty(&mut Vec::new());
                settle(&mut volume);
            }
            let ended = (shown(&volume), volume.layers().finish().bricks().clone());
            volume.restack();
            volume.take_dirty(&mut Vec::new());
            let afresh = (shown(&volume), volume.layers().finish().bricks().clone());
            assert!(ended == afresh, "what a stroke ends as is not the stack put together");
            (seen, ended)
        })
    };
    let ((left, left_end), (whole, whole_end)) = (sculpt(false), sculpt(true));
    for (at, (left, whole)) in left.iter().zip(&whole).enumerate() {
        assert!(left.0 == whole.0, "stamp {at} is drawn as another film");
        let bare = left.1.iter().zip(&whole.1).filter(|(left, whole)| left[3] != whole[3]);
        assert_eq!(bare.count(), 0, "stamp {at} leaves a voxel bare, or paint where there is none");
    }
    assert!(left.iter().zip(&whole).any(|(left, whole)| left.1 != whole.1), "nothing was left");
    assert!(left_end == whole_end, "the two strokes end as two films");
}

/// A film whose relief comes back while a stroke is down elsewhere is put
/// together whole, there and then: the end of the stroke has nothing to do
/// with it (issue 238).
#[test]
fn a_film_away_from_a_stroke_is_put_together_whole_while_it_is_down() {
    let mut volume = rods();
    // The bricks from x nought up, which are not beside the one written.
    let away = |volume: &Volume| {
        let (_, hi) = volume.voxel_bounds(LOW, HIGH);
        let within = |coord: &BrickCoord| coord.0.x >= 0 && coord.origin().x <= hi.x;
        let mut bricks: Vec<_> = volume.layers().composite().bricks().iter().collect();
        bricks.retain(|(coord, _)| within(coord));
        bricks.sort_unstable_by_key(|(coord, _)| **coord);
        bricks.into_iter().map(|(coord, brick)| (*coord, brick.clone())).collect::<Vec<_>>()
    };
    in_background(|| {
        // Flat, and waiting.
        wash(&mut volume);
        let flat = away(&volume);
        volume.begin_stroke();
        let at = Vec3::new(-4.4, 0.0, 0.0);
        volume.edit_box(at - 0.3, at + 0.3, |_, was| was + 0.5);
        volume.take_dirty(&mut Vec::new());
        settle(&mut volume);
        let pooled = away(&volume);
        assert!(flat != pooled, "the fixture: the film away from the stroke did not wait");
        drop(volume.end_stroke());
        settle(&mut volume);
        volume.restack();
        volume.take_dirty(&mut Vec::new());
        assert!(pooled == away(&volume), "the film away from the stroke was left");
    });
}

/// A stroke of Move that carries the last of a film out of a brick leaves
/// nothing of it there, where no mesh reads it either: nothing waits for a
/// relief in a brick with no film (issue 238).
#[test]
fn a_film_carried_out_of_a_brick_is_gone_from_it() {
    let mut volume = rods();
    let (lo, hi) = volume.voxel_bounds(LOW, HIGH);
    volume.edit_paint(lo, hi, |_, _, _, _| [230, 225, 215, 255]);
    volume.add_layer("Wash", Blend::Wash).expect("room");
    // A patch just over the border of a brick, which is at 32.
    let (lo, hi) = (IVec3::new(32, -4, -5), IVec3::new(34, 4, 5));
    volume.edit_paint(lo, hi, |_, _, _, _| [40, 30, 20, 255]);
    let brush = Brush { kind: BrushKind::Move, radius: 2.0, strength: 1.0, ..Brush::default() };
    let from = Vec3::new(3.4, 0.0, 0.0);
    let (mut scratch, mut stroke) = (BrushScratch::new(), MoveStroke::new());
    in_background(|| {
        volume.take_dirty(&mut Vec::new());
        settle(&mut volume);
        volume.begin_stroke();
        stroke.begin(scratch.settle(&mut volume), &brush, from, Symmetry::OFF, Vec3::ZERO);
        for step in 1..=6 {
            let to = from - Vec3::X * 0.1 * step as f32;
            stroke.drag_to(scratch.settle(&mut volume), to, 1.0);
            volume.take_dirty(&mut Vec::new());
        }
        stroke.carry_paint(scratch.settle(&mut volume));
        stroke.end(&mut volume);
        drop(volume.end_stroke());
        volume.take_dirty(&mut Vec::new());
        settle(&mut volume);
        let films = volume.layers().pooled_bricks(volume.paint());
        assert!(films.iter().all(|coord| coord.0.x < 1), "the fixture: some of it stayed");
        let ended = shown(&volume);
        volume.restack();
        volume.take_dirty(&mut Vec::new());
        assert!(ended == shown(&volume), "the brick the film left shows some of it still");
    });
}

/// Twelve brush sizes, one a tenth larger than the last, and the fixture's
/// middle, where each is read.
fn sizes() -> impl Iterator<Item = f32> {
    (0..12).map(|step| 0.3 * 1.1_f32.powi(step))
}
const MIDDLE: (Vec3, Vec3) = (Vec3::splat(-0.2), Vec3::splat(0.2));

/// Read by a ball of `radius` as a stamp does in the background: asked, and
/// asked again each frame until it is ready.
fn wait_for(volume: &mut Volume, radius: f32) {
    let patience = Patience::with("the relief of one ball");
    while !volume.relief_ready(radius, MIDDLE.0, MIDDLE.1) {
        volume.pump_relief(1);
        patience.wait();
    }
}

/// A brush size dragged from end to end keeps the closings of the last few
/// balls beside the pooling's, on either road, and the last of them can be
/// read (issue 557: each size of the drag kept one of its own for as long as
/// the shape did not change).
#[test]
fn a_sweep_of_the_brush_size_keeps_the_last_few_balls() {
    let last = sizes().last().expect("twelve");
    let mut at_once = rods();
    wash(&mut at_once);
    for radius in sizes() {
        drop(at_once.relief_near(radius, MIDDLE.0, MIDDLE.1));
        assert!(at_once.balls_kept() <= MOST_BALLS + 1, "{} balls kept", at_once.balls_kept());
    }
    assert!(at_once.relief_near(last, MIDDLE.0, MIDDLE.1).covers(last, MIDDLE.0, MIDDLE.1));

    let mut volume = rods();
    wash(&mut volume);
    in_background(|| {
        for radius in sizes() {
            wait_for(&mut volume, radius);
            // The one asked for has its place before the oldest is let go.
            assert!(volume.balls_kept() <= MOST_BALLS + 2, "{} balls kept", volume.balls_kept());
        }
        settle(&mut volume);
        volume.finish_relief();
        assert!(volume.balls_kept() <= MOST_BALLS + 1, "{} balls kept", volume.balls_kept());
        assert!(volume.relief_ready(last, MIDDLE.0, MIDDLE.1), "the last was let go");
    });
}

/// Entering Paint asks ahead for the whole body by every ball remembered and
/// by the pooling's, and keeps the ball in the hand: its first stamp finds it
/// ready, wherever it is laid.
#[test]
fn the_ball_in_the_hand_is_ready_once_all_that_was_asked_ahead_is() {
    let mut volume = rods();
    wash(&mut volume);
    in_background(|| {
        for radius in sizes().take(MOST_BALLS) {
            wait_for(&mut volume, radius);
        }
        let hand = sizes().nth(MOST_BALLS - 1).expect("one of the twelve");
        // The pooling's ball is a new one, to be worked out with the rest.
        volume.set_pooling_reach(0.7);
        volume.ask_relief_ahead();
        settle(&mut volume);
        assert!(volume.relief_ready(hand, LOW, HIGH), "the first stamp waits");
    });
}

/// A light ground all over the fixture, and a dark wash at one end of it.
fn washed(volume: &mut Volume) {
    washed_at(volume, 1.0);
}

/// [`washed`], of the fixture at `size` times its own size.
fn washed_at(volume: &mut Volume, size: f32) {
    let (lo, hi) = volume.voxel_bounds(LOW * size, HIGH * size);
    volume.edit_paint(lo, hi, |_, _, _, _| [230, 225, 215, 255]);
    volume.add_layer("Wash", Blend::Wash).expect("room");
    let (lo, hi) = volume.voxel_bounds(LOW * size, Vec3::new(-2.0, HIGH.y, HIGH.z) * size);
    volume.edit_paint(lo, hi, |_, _, _, _| [40, 30, 20, 255]);
}

/// A change to the shape where only the ground coat lies leaves nothing
/// waiting for the relief, which no picture asks for there: it was waited
/// for without end, and the window drawn meanwhile. One under the wash is
/// waited for, and comes.
#[test]
fn a_stroke_away_from_every_film_waits_for_nothing() {
    use web_time::{Duration, Instant};
    in_background(|| {
        for (at, waits) in [(4.5, false), (-4.0, true)] {
            let mut volume = rods();
            washed(&mut volume);
            volume.set_pooling_reach(0.5);
            volume.read_the_shape_for_films(Instant::now() + Duration::from_secs(600));
            settle(&mut volume);
            let at = Vec3::new(at, 0.0, 0.0);
            volume.begin_stroke();
            volume
                .edit_box(at - 0.3, at + 0.3, move |p, d| d.min(((p - at).length() - 0.3) / VOXEL));
            volume.take_dirty(&mut Vec::new());
            assert!(volume.end_stroke().is_some(), "nothing was changed");
            volume.take_dirty(&mut Vec::new());
            assert_eq!(volume.films_wait_for_relief(), waits, "a change at {at}");
            settle(&mut volume);
            assert!(!volume.films_wait_for_relief(), "a change at {at} is waited for still");
        }
    });
}

/// The relief under a film, worked out before the first picture of a body
/// opened (issue 800): with time enough the film is put together right at
/// once, as one worked out in one flood is, and nothing is worked out where
/// only the ground coat lies; with none, nothing is, and the film waits.
#[test]
fn a_film_is_right_in_the_first_picture_if_there_is_time() {
    use web_time::{Duration, Instant};
    let mut at_once = rods();
    washed(&mut at_once);
    at_once.take_dirty(&mut Vec::new());
    in_background(|| {
        let mut hurried = rods();
        washed(&mut hurried);
        assert!(!hurried.read_the_shape_for_films(Instant::now()), "all done in no time");
        hurried.take_dirty(&mut Vec::new());
        assert!(hurried.films_wait_for_relief(), "the film does not wait for its relief");

        let mut opened = rods();
        washed(&mut opened);
        let until = Instant::now() + Duration::from_secs(600);
        assert!(opened.read_the_shape_for_films(until), "not all done in ten minutes");
        opened.take_dirty(&mut Vec::new());
        assert!(!opened.films_wait_for_relief(), "the film waits");
        assert!(shown(&opened) == shown(&at_once), "in batches and in one flood differ");
        let reach = opened.pooling_reach();
        let far = Vec3::new(4.5, 0.0, 0.0);
        let relief = opened.relief_as_kept();
        assert!(!relief.covers(reach, far, far), "worked out where no film lies");
    });
}

/// A body scaled shows its films as one that was always that size does, and
/// not by the relief of the size it was (issue 806).
#[test]
fn a_body_scaled_pools_by_its_new_size() {
    let mut first = rods();
    washed(&mut first);
    first.take_dirty(&mut Vec::new());
    let before = shown(&first);
    for factor in [0.5, 2.0] {
        let mut always = rods();
        always.rescale(factor);
        washed_at(&mut always, factor);
        always.take_dirty(&mut Vec::new());

        let mut scaled = rods();
        washed(&mut scaled);
        scaled.take_dirty(&mut Vec::new());
        scaled.rescale(factor);
        scaled.mark_everything_dirty();
        scaled.take_dirty(&mut Vec::new());
        assert!(shown(&scaled) == shown(&always), "scaled by {factor}, it shows its old size");
        assert!(shown(&scaled) != before, "nothing of its films hangs on its size, {factor}");
    }
}

/// Everything asked for is worked out here and now by `finish_relief`,
/// which is what finishing a part of it is held to.
#[test]
fn finishing_works_out_everything_asked() {
    let mut volume = rods();
    in_background(|| {
        let ball = 0.6;
        let (lo, hi) = (Vec3::new(-3.0, -0.5, -1.0), Vec3::new(3.0, 1.5, 1.0));
        assert!(!volume.relief_ready(ball, lo, hi), "ready before anything was worked out");
        volume.finish_relief();
        assert!(volume.relief_ready(ball, lo, hi), "not ready once finished");
        assert!(relief_in_background());

        // What it was worked out from has changed under it, and nothing has
        // asked for it again: it is the field's as it is now.
        let near = volume.voxel_bounds(Vec3::new(3.0, -0.5, -0.5), Vec3::new(4.0, 0.5, 0.5));
        volume.edit_voxels(near.0, near.1, |_, _, value| (value - 1.0).max(INSIDE));
        volume.finish_relief();
        assert!(volume.relief_ready(ball, lo, hi), "stale once finished");
    });

    // And a film put together before its relief was is put together again,
    // and pools as one put together at once does.
    let mut at_once = rods();
    wash(&mut at_once);
    let mut later = rods();
    in_background(|| {
        wash(&mut later);
        assert!(later.films_wait_for_relief(), "the film did not wait");
        assert!(shown(&at_once) != shown(&later), "the film pooled before it could");
        later.finish_relief();
        assert!(!later.films_wait_for_relief(), "the film waits once finished");
        later.take_dirty(&mut Vec::new());
    });
    assert!(shown(&at_once) == shown(&later), "finished and pooled at once differ");
}
