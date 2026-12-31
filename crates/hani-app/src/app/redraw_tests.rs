// SPDX-License-Identifier: AGPL-3.0-only

//! The list of why the window asks for frames, held term by term (issue 50).
//!
//! Each test drives the application by its messages and asks its
//! subscription, handed a redraw as `iced_winit` hands it one, whether it
//! answers with a frame. So what is held is the subscription the window
//! runs, and not only the list it is made from.

use std::time::Duration;

use glam::Vec3;
use iced::Vector;
use iced::advanced::subscription::{self, Event};
use iced::futures::stream::BoxStream;
use iced::futures::{FutureExt, StreamExt};

use hani_core::testing::Patience;

use super::super::test_support::{
    SIZE, answers_of, app, app_with_unsaved_work, centre_of_viewport, coverage, update,
};
use super::*;
use crate::app::PreferencesMessage;
use crate::app::{
    BrushMessage, ExplodeMessage, PaintTouch, PaintTouchMessage, SaveMessage, ViewMessage,
};
use crate::message::{PointerButton, PointerEvent, TouchPhase};

/// A redraw of the window, as `iced_winit` broadcasts it to the
/// subscriptions after drawing.
fn redraw() -> Event {
    Event::Interaction {
        window: iced::window::Id::unique(),
        event: iced::Event::Window(
            iced::window::Event::RedrawRequested(iced::time::Instant::now()),
        ),
        status: iced::event::Status::Ignored,
    }
}

/// Whether the application's subscription answers a redraw with a frame.
fn asks_for_frames(app: &Hani) -> bool {
    subscription::into_recipes(app.subscription()).into_iter().any(|recipe| {
        let mut out = recipe.stream(iced::futures::stream::iter([redraw()]).boxed());
        matches!(out.next().now_or_never(), Some(Some(Message::Frame)))
    })
}

/// The subscription's streams, begun, with nothing coming in to them: what
/// wakes the window of its own accord.
fn begun(app: &Hani) -> Vec<BoxStream<'static, Message>> {
    subscription::into_recipes(app.subscription())
        .into_iter()
        .map(|recipe| recipe.stream(iced::futures::stream::pending().boxed()))
        .collect()
}

/// Whether one of `streams` has something to say now.
fn wakes(streams: &mut [BoxStream<'static, Message>]) -> bool {
    streams.iter_mut().any(|stream| {
        let Some(Some(message)) = stream.next().now_or_never() else {
            return false;
        };
        assert!(matches!(message, Message::Wake), "woken by {message:?}");
        true
    })
}

/// Wait until one of `streams` wakes the window, for `what`.
#[track_caller]
fn woken_by(what: &'static str, streams: &mut [BoxStream<'static, Message>]) {
    let patience = Patience::with(what);
    while !wakes(streams) {
        patience.wait();
    }
}

/// The application with the bodies' pictures off, which wait by the clock
/// and are held by a test of their own.
fn quiet() -> Hani {
    let mut app = app();
    app.thumbnails = false;
    app
}

/// Frames as the window would have them, while it asks, standing in for
/// the viewport's `prepare` where a picture of a body is drawn. How many
/// it took; a panic if it never stops asking.
fn settle(app: &mut Hani) -> usize {
    let patience = Patience::with("the window at rest");
    let mut frames = 0;
    while asks_for_frames(app) {
        update(app, Message::Frame);
        let _ = app.shared.take_thumbnail_for_tests();
        frames += 1;
        patience.wait();
    }
    frames
}

fn press(app: &mut Hani, at: Vector) {
    update(
        app,
        Message::Pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: at,
            size: SIZE,
        }),
    );
}

fn release(app: &mut Hani) {
    update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
}

fn moved(app: &mut Hani, to: Vector) {
    update(app, Message::Pointer(PointerEvent::Moved { position: to, size: SIZE }));
}

/// The done-when of issue 50: with the window open and nothing moving, no
/// frames. Before, the subscription asked for one at every refresh,
/// whatever the application was doing, and this failed at its last line.
#[test]
fn an_idle_window_asks_for_no_frames() {
    let mut app = quiet();
    assert!(asks_for_frames(&app), "a new window did not ask for its first frame");
    assert_eq!(app.why_frames(), Some(Why::FirstFrame));
    let frames = settle(&mut app);
    assert!(frames <= 2, "a new window took {frames} frames to come to rest");
    assert_eq!(app.why_frames(), None);
    assert!(!asks_for_frames(&app), "an idle window asked for frames");
}

/// One second of a 60 Hz display with nobody touching the model, stepped
/// as `iced_winit` steps it: at each refresh a redraw, if one was asked
/// for, is drawn and broadcast to the subscription; a frame from it is
/// handled as a message, after which iced builds the interface again
/// (`view()`) and asks for another redraw. Counts the interfaces built and
/// the redraws drawn, and every redraw is one `prepare` of the viewport.
///
/// A model of the event loop, not a window: `--nocapture` prints the two
/// counts. Before this change both were 60 a second, one a refresh, by
/// this same stepping (run on `origin/main` before the change).
#[test]
fn an_idle_second_builds_nothing_and_draws_nothing() {
    let mut app = quiet();
    settle(&mut app);
    let (mut views, mut draws) = (0, 0);
    // The last frame of `settle` was a message, so iced asked for one
    // redraw after it.
    let mut redraw_asked = true;
    for _refresh in 0..60 {
        if !redraw_asked {
            continue;
        }
        draws += 1;
        redraw_asked = false;
        if asks_for_frames(&app) {
            update(&mut app, Message::Frame);
            drop(app.view());
            views += 1;
            redraw_asked = true;
        }
    }
    println!("an idle second at 60 Hz: {views} views built, {draws} redraws drawn");
    assert_eq!(views, 0, "an idle second built the interface");
    assert!(draws <= 1, "an idle second drew {draws} redraws");
}

/// Any message is owed one frame after it, for what the frame does after
/// any change, and no more.
#[test]
fn every_message_is_owed_one_frame_and_no_more() {
    let mut app = quiet();
    settle(&mut app);
    update(&mut app, Message::View(ViewMessage::StatsToggled));
    assert_eq!(app.why_frames(), Some(Why::Owed));
    assert!(asks_for_frames(&app));
    update(&mut app, Message::Frame);
    assert!(!asks_for_frames(&app), "the owed frame was followed by another");
}

/// A pointer moved over the model is handled on the frame after it: the
/// ring follows the pointer with no other reason for frames.
#[test]
fn a_move_of_the_pointer_is_handled_on_the_frame_it_is_owed() {
    let mut app = quiet();
    settle(&mut app);
    moved(&mut app, centre_of_viewport());
    assert!(!app.moves.is_empty(), "the move was not kept for the frame");
    assert!(asks_for_frames(&app), "a kept move asked for no frame");
    update(&mut app, Message::Frame);
    assert!(app.moves.is_empty(), "the frame did not handle the move");
    assert!(app.hover.is_some(), "the pointer over the model found no surface");
    assert!(!asks_for_frames(&app));
}

/// A stroke gets a frame at every refresh while it is down, moving or not,
/// and the frame rate readout counts them; let go, the window comes to
/// rest and the readout says it is idle.
#[test]
fn a_stroke_gets_a_frame_every_refresh_and_the_readout_says_idle_after() {
    let mut app = quiet();
    settle(&mut app);
    assert_eq!(app.frame_rate_said(), "idle");
    press(&mut app, centre_of_viewport());
    for step in 0..10 {
        if step % 3 == 0 {
            moved(&mut app, centre_of_viewport() + Vector::new(step as f32, 0.0));
        }
        assert!(asks_for_frames(&app), "a stroke down went {step} frames and asked for no more");
        update(&mut app, Message::Frame);
        assert!(app.frames_for(Why::Gesture));
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(app.frame_rate_said().contains("fps"), "the readout said {}", app.frame_rate_said());
    release(&mut app);
    let frames = settle(&mut app);
    assert!(frames <= 2, "a stroke let go took {frames} frames to come to rest");
    assert_eq!(app.frame_rate_said(), "idle");
    assert_eq!(app.phases.worst().interval_ms, 0.0, "the worst of the stroke is still shown");
    assert!(app.unsaved, "the stroke did nothing");
}

/// A flight to a face of the cube gets a frame every refresh until it
/// lands, and lands where it was sent.
#[test]
fn a_camera_flight_gets_frames_until_it_lands() {
    let mut app = quiet();
    settle(&mut app);
    // What a press on the cube does. See `Hani::on_pointer`.
    app.fly_to(crate::navcube::Part { direction: Vec3::X, extremes: 1 });
    assert!(app.frames_for(Why::Flight));
    let frames = settle(&mut app);
    assert!(frames > 3, "the flight took {frames} frames");
    assert!(app.flight.is_none(), "the flight stopped short");
}

/// Explode's parts travel apart, and back, by frames, and stop.
#[test]
fn the_parts_of_explode_travel_by_frames_and_stop() {
    let mut app = quiet();
    // The viewport's size, which framing the parts apart reads.
    moved(&mut app, Vector::new(1.0, 1.0));
    let bead = {
        let ball = app.doc.active();
        let (min, max) = app.doc.node(ball).and_then(|node| node.bounds()).expect("the ball");
        let radius = (max.x - min.x) * 0.15;
        let mut bead = hani_core::Volume::new(app.doc.voxel_size());
        bead.seed_sphere(Vec3::new(max.x - radius * 0.5, 0.0, 0.0), radius);
        bead.mark_everything_dirty();
        bead
    };
    app.doc.add_body("Bead", bead);
    app.publish_visibility();
    app.remesh_dirty();
    settle(&mut app);
    update(&mut app, Message::Explode(ExplodeMessage::Toggled));
    assert!(app.explode.on, "the parts did not come apart: {}", app.status);
    assert!(app.frames_for(Why::Explode));
    assert!(settle(&mut app) > 1);
    assert_eq!(app.explode.apart, 1.0, "the parts stopped short of apart");
    update(&mut app, Message::Explode(ExplodeMessage::Toggled));
    assert!(settle(&mut app) > 1);
    assert_eq!(app.explode.apart, 0.0, "the parts stopped short of together");
}

/// A finger held still on the model becomes a stroke by the clock, with no
/// move to wake the window: the finger down is a reason for frames.
#[test]
fn a_finger_held_still_becomes_a_stroke_by_frames() {
    let mut app = quiet();
    settle(&mut app);
    update(
        &mut app,
        Message::Pointer(PointerEvent::Touch {
            finger: 1,
            phase: TouchPhase::Down,
            position: centre_of_viewport(),
            size: SIZE,
        }),
    );
    assert!(app.frames_for(Why::Touch));
    let patience = Patience::with("the finger held to become a stroke");
    while app.drag.is_none() {
        assert!(asks_for_frames(&app), "a finger held down asked for no frames");
        update(&mut app, Message::Frame);
        patience.wait();
    }
    update(
        &mut app,
        Message::Pointer(PointerEvent::Touch {
            finger: 1,
            phase: TouchPhase::Up,
            position: centre_of_viewport(),
            size: SIZE,
        }),
    );
    settle(&mut app);
    assert!(app.unsaved, "the held finger laid nothing");
}

/// The airbrush held still lays more paint as the frames it asks for go
/// by, with no pointer event, and none once let go. The frames here come
/// only when the subscription answers a redraw with one, as in the window.
#[test]
fn the_airbrush_held_still_lays_paint_by_the_frames_it_asks_for() {
    let mut app = quiet();
    update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Paint)));
    update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Airbrush)));
    settle(&mut app);
    press(&mut app, centre_of_viewport());
    for _ in 0..3 {
        let laid = coverage(&app);
        let patience = Patience::with("more paint of an airbrush held still");
        while coverage(&app) <= laid {
            assert!(asks_for_frames(&app), "the airbrush held asked for no frames");
            patience.wait();
            update(&mut app, Message::Frame);
        }
    }
    assert!(app.frames_for(Why::Airbrush), "the airbrush pressed is not held");
    release(&mut app);
    settle(&mut app);
    let held = coverage(&app);
    std::thread::sleep(Duration::from_millis(50));
    settle(&mut app);
    assert_eq!(coverage(&app), held, "it sprayed after it was let go");
    assert!(!app.frames_for(Why::Airbrush), "the airbrush let go is still held");
}

/// The puck pushed is looked at every frame until it goes quiet, and a
/// press of it until it is taken.
#[test]
fn the_puck_gets_frames_while_it_moves_and_until_a_press_is_taken() {
    let mut app = quiet();
    settle(&mut app);
    let yaw = app.camera.yaw;
    // Held over, however long the frames take: a puck says it again and again.
    app.spacemouse.config.stale_ms = u64::MAX;
    app.spacemouse.simulate([0, 0, 0, 0, 0, 300]);
    assert!(asks_for_frames(&app), "the puck pushed asked for no frames");
    assert_eq!(app.why_frames(), Some(Why::Puck));
    update(&mut app, Message::Frame);
    std::thread::sleep(Duration::from_millis(5));
    update(&mut app, Message::Frame);
    assert_ne!(app.camera.yaw, yaw, "the puck turned nothing");
    // Let go: the kernel says nothing, and the puck goes stale.
    app.spacemouse.config.stale_ms = 1;
    std::thread::sleep(Duration::from_millis(5));
    settle(&mut app);
    app.spacemouse.simulate_press(0);
    assert_eq!(app.why_frames(), Some(Why::Puck));
    update(&mut app, Message::Frame);
    assert!(!app.spacemouse.presses_pending(), "the frame did not take the press");
    // What the button did is said, "nothing to undo", and owed one frame.
    update(&mut app, Message::Frame);
    assert!(!asks_for_frames(&app));
}

/// A window drawing nothing is woken by the puck, whose reader says nothing
/// to iced; the frame owed takes the press.
#[test]
fn the_puck_wakes_a_window_that_draws_nothing() {
    let mut app = quiet();
    settle(&mut app);
    let mut streams = begun(&app);
    assert!(!wakes(&mut streams), "something woke an idle window");
    app.spacemouse.simulate_press(1);
    woken_by("the puck", &mut streams);
    update(&mut app, Message::Wake);
    assert!(asks_for_frames(&app), "woken, the window asked for no frame");
    update(&mut app, Message::Frame);
    assert!(!app.spacemouse.presses_pending(), "the press was not taken");
    // What the button did is said, "nothing to undo", and owed one frame.
    update(&mut app, Message::Frame);
    assert!(!asks_for_frames(&app));
}

/// A body's picture waits by the clock for the geometry to settle, with no
/// frames; the timer wakes the window; the picture is asked for and drawn
/// by frames; and then nothing.
#[test]
fn a_bodys_picture_is_asked_for_by_the_timer_and_drawn_by_frames() {
    let mut app = app();
    assert!(app.thumbnails, "the pictures are off by default");
    settle(&mut app);
    let body = app.doc.active();
    app.thumbs.geometry_changed(body);
    // Not while the test looks at it.
    app.thumbs.settles_in(Duration::from_secs(3600));
    assert!(!app.thumbs.settled());
    assert!(!asks_for_frames(&app), "a picture waiting to settle asked for frames");
    assert!(app.next_due().is_some(), "a picture waiting to settle set no timer");
    app.thumbs.settles_in(Duration::from_millis(1));
    let mut streams = begun(&app);
    woken_by("the timer", &mut streams);
    drop(streams);
    update(&mut app, Message::Wake);
    update(&mut app, Message::Frame);
    assert!(app.shared.thumbnail_pending(), "the settled body's picture was not asked for");
    assert_eq!(app.why_frames(), Some(Why::Thumbnail));
    // The viewport's `prepare` draws it.
    assert!(app.shared.take_thumbnail_for_tests().is_some());
    assert!(!asks_for_frames(&app), "a picture drawn left the window asking");
    assert_eq!(app.next_due(), None);
}

/// The shape read for paint on other threads is taken by frames asked for
/// by it alone, and the stamps that waited on it are laid.
#[test]
fn the_shape_read_on_other_threads_is_taken_with_no_other_reason_for_frames() {
    use hani_core::paint::ball::set_relief_in_background;
    let mut app = quiet();
    update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Paint)));
    update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Sponge)));
    settle(&mut app);
    set_relief_in_background(true);
    press(&mut app, centre_of_viewport());
    for step in [20.0, 40.0, 60.0, 40.0, 20.0] {
        moved(&mut app, centre_of_viewport() + Vector::new(step, step * 0.3));
    }
    release(&mut app);
    assert!(!app.painting.waiting.is_empty(), "no stamp waited for the shape");
    // The frame the release is owed.
    update(&mut app, Message::Frame);
    let patience = Patience::with("the shape");
    while asks_for_frames(&app) {
        assert_eq!(app.why_frames(), Some(Why::ShapeReading));
        update(&mut app, Message::Frame);
        patience.wait();
    }
    set_relief_in_background(false);
    assert!(app.painting.waiting.is_empty(), "stamps still wait, and no frame is asked for");
    assert!(!app.doc.active_volume().relief_busy(), "the relief is still being read");
}

/// What a stroke of the mask leaves in undo is packed by frames asked for by
/// that alone, and the readout's counters go down with it.
#[test]
fn undo_is_packed_with_no_other_reason_for_frames() {
    let mut app = quiet();
    update(&mut app, Message::ToolChanged(crate::app::Tool::Mask));
    settle(&mut app);
    // Twice over the same place, so that the second finds a mask there.
    for _ in 0..2 {
        press(&mut app, centre_of_viewport());
        moved(&mut app, centre_of_viewport() + Vector::new(40.0, 12.0));
        release(&mut app);
    }
    assert!(app.history.is_packing(), "the strokes left nothing to pack");
    let loose = app.history.stats().bytes;
    let mut packing = 0;
    for _ in 0..20_000 {
        if !asks_for_frames(&app) {
            break;
        }
        packing += usize::from(app.why_frames() == Some(Why::Packing));
        update(&mut app, Message::Frame);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(packing > 0, "no frame was asked for by the packing alone");
    assert!(!app.history.is_packing(), "undo is not packed, and no frame is asked for");
    assert!(app.history.stats().bytes < loose, "{loose} bytes stayed as many");
    assert_eq!(app.history.stats().bytes, app.history.stats().bytes);
}

/// The crash net is begun by the timer and written with no frame asked for:
/// the thread that writes it says when it is down, by the task it was begun
/// with.
#[test]
fn the_crash_net_is_begun_by_the_timer_and_written_with_no_frames() {
    let mut app = app_with_unsaved_work();
    app.thumbnails = false;
    settle(&mut app);
    let path = app.net.written().expect("the tests' crash net").to_path_buf();
    std::fs::remove_file(&path).ok();
    // Due a while ago.
    let long_ago = hani_core::testing::ago(Duration::from_secs(600));
    app.last_autosave = long_ago;
    app.last_activity = long_ago;
    assert!(!asks_for_frames(&app), "a crash net due asked for frames");
    let mut streams = begun(&app);
    woken_by("the timer", &mut streams);
    drop(streams);
    let word = app.update(Message::Wake);
    assert!(app.autosave.in_flight(), "the timer began no crash net");
    // The frame the wake is owed, and no other.
    update(&mut app, Message::Frame);
    assert_eq!(app.why_frames(), None, "frames are asked for while it is written");
    let Some(iced_runtime::Action::Output(said @ Message::Save(SaveMessage::Answered))) =
        answers_of(word).pop()
    else {
        panic!("the thread said nothing");
    };
    update(&mut app, said);
    assert!(!app.autosave.in_flight(), "what it came to was not heard");
    update(&mut app, Message::Frame);
    assert!(path.exists(), "the crash net was not written");
    assert!(!asks_for_frames(&app));
    // And the next is two minutes off, not now.
    assert!(app.next_due().is_some_and(|due| due > Instant::now() + Duration::from_secs(60)));
    std::fs::remove_file(&path).ok();
}

/// The lights are kept by the timer once still, with no frames.
#[test]
fn the_lights_are_kept_by_the_timer_once_still() {
    // Folders of its own: the lights are written.
    let mut app = crate::app::test_support::app_of_its_own();
    app.thumbnails = false;
    settle(&mut app);
    update(&mut app, Message::Lighting(super::super::lighting::LightingMessage::Global(0.7)));
    settle(&mut app);
    assert!(app.lighting_kept_at().is_some(), "the change was not noted to be kept");
    assert!(!asks_for_frames(&app));
    let mut streams = begun(&app);
    woken_by("the timer", &mut streams);
    drop(streams);
    update(&mut app, Message::Wake);
    assert_eq!(app.lighting_kept_at(), None, "the lights were not kept");
    let kept = super::super::lighting::LightingState::kept(&app.places);
    assert_eq!(kept.setting, app.lighting.setting, "the lights kept are not the lights changed");
}

/// Rows of Preferences lit by presses of the puck go out each at its own
/// time and not with the other: of two lit 400 ms apart, the first went out
/// 400 ms late before the review of pull request 259, with the second.
///
/// The rule is asked at instants the test chooses, with no clock and no
/// waiting (issue 288: the test this replaces pressed the rows 400 ms apart
/// by the wall clock and waited for each ring). What is held: which rows are
/// lit and which is due next at each instant, here; that the next row's
/// time reaches the clock, by the test after this; that the clock does not
/// ring early and that a deadline past rings, by the tests of `Clock`. What
/// is not held anywhere: how late a ring may come, which would be a test by
/// the wall clock.
#[test]
fn each_lit_row_goes_out_when_its_own_time_comes() {
    let lit = super::super::BUTTON_LIT;
    let mut app = quiet();
    update(&mut app, Message::Preferences(PreferencesMessage::Opened));
    settle(&mut app);
    app.spacemouse.simulate_press(0);
    app.spacemouse.simulate_press(1);
    update(&mut app, Message::Frame);
    settle(&mut app);
    for row in [0, 1] {
        let pressed = app.puck_pressed[row].expect("a press lit no row");
        assert!(app.puck_button_lit_at(row, pressed), "row {row} was not lit by its press");
    }
    assert!(!asks_for_frames(&app), "lit rows asked for frames");
    // The presses 400 ms apart, at instants of the test's.
    let first = app.puck_pressed[0].expect("a row pressed");
    let second = first + Duration::from_millis(400);
    app.puck_pressed[1] = Some(second);
    let (out_first, out_second) = (first + lit, second + lit);
    let before = first + Duration::from_millis(100);
    assert!(app.puck_button_lit_at(0, before) && app.puck_button_lit_at(1, before));
    assert_eq!(app.next_due_at(before), Some(out_first), "row 0 is not set to go out at its time");
    // At the first row's time it is out, and the second is lit and next.
    assert!(!app.puck_button_lit_at(0, out_first), "row 0 is still lit");
    assert!(app.puck_button_lit_at(1, out_first), "the second row went out with the first");
    assert_eq!(
        app.next_due_at(out_first),
        Some(out_second),
        "the second row is not set to go out at its time"
    );
    // At the second's, both are out and nothing is due.
    assert!(!app.puck_button_lit_at(0, out_second) && !app.puck_button_lit_at(1, out_second));
    assert_eq!(app.next_due_at(out_second), None);
}

/// The time of the next lit row to go out is what the subscription sets
/// the clock to, and once that row is out, the next one's. The rows are set
/// minutes off, so that nothing short of a stall of minutes changes what
/// is due; the clock is read, not waited for.
#[test]
fn the_next_lit_row_s_time_is_set_on_the_clock() {
    let lit = super::super::BUTTON_LIT;
    let mut app = quiet();
    update(&mut app, Message::Preferences(PreferencesMessage::Opened));
    settle(&mut app);
    let first = Instant::now() + Duration::from_secs(300);
    let second = first + Duration::from_secs(300);
    let (out_first, out_second) = (first + lit, second + lit);
    app.puck_pressed = [Some(first), Some(second)];
    drop(app.subscription());
    assert_eq!(app.redraw.clock.due(), Some(out_first), "the first row's time is not on the clock");
    // The first row gone out long ago: the second's time is next.
    app.puck_pressed[0] = Some(hani_core::testing::ago(lit * 2));
    drop(app.subscription());
    assert_eq!(
        app.redraw.clock.due(),
        Some(out_second),
        "the second row's time is not on the clock"
    );
    app.puck_pressed[1] = None;
    drop(app.subscription());
    assert_eq!(app.redraw.clock.due(), None, "a time is on the clock with no row lit");
}

/// With SPACEMOUSE shut a row lit by the puck sets nothing on the clock,
/// as its row is not drawn; opened, its time is set (issue 270, piece 5).
/// Minutes off, as above.
#[test]
fn a_lit_row_of_a_shut_spacemouse_panel_sets_no_clock() {
    use super::super::PreferencesPanel;
    let lit = super::super::BUTTON_LIT;
    let mut app = quiet();
    update(&mut app, Message::Preferences(PreferencesMessage::Opened));
    update(
        &mut app,
        Message::Preferences(PreferencesMessage::Folded(PreferencesPanel::SpaceMouse)),
    );
    settle(&mut app);
    let pressed = Instant::now() + Duration::from_secs(300);
    let out = pressed + lit;
    app.puck_pressed[0] = Some(pressed);
    drop(app.subscription());
    assert_eq!(app.redraw.clock.due(), None, "a row not drawn set the clock");
    update(
        &mut app,
        Message::Preferences(PreferencesMessage::Folded(PreferencesPanel::SpaceMouse)),
    );
    drop(app.subscription());
    assert_eq!(app.redraw.clock.due(), Some(out), "the row drawn again is not on the clock");
}

/// The timer is one thread for the window's life, and its subscription
/// does not change while the pointer moves with work unsaved and frames come
/// and go: before the review of pull request 259 each batch of messages made
/// a thread (ten moves, ten threads). The identities are the subscription's
/// as iced tracks them.
#[test]
fn moving_the_pointer_starts_no_timer_threads() {
    use std::hash::Hasher;
    let identities = |app: &Hani| -> std::collections::BTreeSet<u64> {
        subscription::into_recipes(app.subscription())
            .into_iter()
            .map(|recipe| {
                let mut hasher = subscription::Hasher::default();
                recipe.hash(&mut hasher);
                hasher.finish()
            })
            .collect()
    };
    let mut app = app_with_unsaved_work();
    app.thumbnails = false;
    settle(&mut app);
    assert!(app.next_due().is_some(), "unsaved work set no timer");
    let idle = identities(&app);
    let mut seen = idle.clone();
    for step in 0..10 {
        moved(&mut app, centre_of_viewport() + Vector::new(step as f32 * 3.0, 0.0));
        seen.extend(identities(&app));
        let _ = asks_for_frames(&app);
        update(&mut app, Message::Frame);
        seen.extend(identities(&app));
        let _ = asks_for_frames(&app);
    }
    assert_eq!(identities(&app), idle, "the subscription idle is not what it was");
    assert_eq!(seen.len(), idle.len() + 1, "more came and went than the frames");
    assert_eq!(app.timer_threads(), 1, "the timer started more than one thread");
}

/// The pen read from the kernel, with Preferences up, wakes a window that
/// draws nothing, and its readout is drawn by frames while it is in range;
/// with Preferences down it wakes nothing. The review of pull request 259
/// found the readout frozen.
#[test]
fn the_kernel_pen_keeps_the_readout_in_preferences_live() {
    use crate::tablet::PenState;
    let held = PenState { in_proximity: true, pressure: 0.7, ..PenState::NONE };
    let mut app = quiet();
    settle(&mut app);
    let mut streams = begun(&app);
    app.tablet.simulate(held);
    std::thread::sleep(Duration::from_millis(100));
    assert!(!wakes(&mut streams), "woken with no readout up");
    drop(streams);
    app.tablet.simulate(PenState::NONE);
    update(&mut app, Message::Preferences(PreferencesMessage::Opened));
    settle(&mut app);
    // What Preferences shows, built as iced builds it: after each message.
    let mut shown = vec![app.pen_readout()];
    let mut streams = begun(&app);
    app.tablet.simulate(held);
    woken_by("the pen", &mut streams);
    drop(streams);
    update(&mut app, Message::Wake);
    shown.push(app.pen_readout());
    // The pen pressed harder and lighter, held still: no pointer event,
    // only the frames the subscription asks for.
    for pressure in [0.4, 0.9] {
        app.tablet.simulate(PenState { pressure, ..held });
        for _ in 0..3 {
            if asks_for_frames(&app) {
                update(&mut app, Message::Frame);
                shown.push(app.pen_readout());
            }
        }
    }
    assert_eq!(app.why_frames(), Some(Why::PenReadout));
    for pressure in ["0.70", "0.40", "0.90"] {
        assert!(
            shown.iter().any(|line| line.contains(&format!("tip    {pressure}"))),
            "the readout never showed {pressure}: {shown:?}"
        );
    }
    app.tablet.simulate(PenState::NONE);
    settle(&mut app);
    assert!(app.pen_readout().starts_with("pen away"));
    assert!(!asks_for_frames(&app), "the pen away left the window asking");
}

/// With PEN shut the pen in range asks for no frames and the window does
/// not listen for it: its readout is not drawn (issue 270, piece 5).
/// Opened again, it asks and listens. Read from the subscription as it is
/// made, with no waiting.
#[test]
fn a_shut_pen_panel_asks_no_frames_for_the_readout() {
    use super::super::PreferencesPanel;
    use crate::tablet::PenState;
    let held = PenState { in_proximity: true, pressure: 0.7, ..PenState::NONE };
    let mut app = quiet();
    update(&mut app, Message::Preferences(PreferencesMessage::Opened));
    update(&mut app, Message::Preferences(PreferencesMessage::Folded(PreferencesPanel::Pen)));
    settle(&mut app);
    drop(app.subscription());
    assert!(!app.tablet.listening(), "listening for a pen whose readout is shut");
    app.tablet.simulate(held);
    assert!(!app.frames_for(Why::PenReadout), "frames for a readout not drawn");
    assert!(!asks_for_frames(&app), "frames with PEN shut: {:?}", app.why_frames());
    update(&mut app, Message::Preferences(PreferencesMessage::Folded(PreferencesPanel::Pen)));
    assert!(app.frames_for(Why::PenReadout), "PEN open again asks for none");
    app.tablet.simulate(PenState::NONE);
    settle(&mut app);
    drop(app.subscription());
    assert!(app.tablet.listening(), "not listening with PEN open");
}

/// A replayed stroke is played a frame line a frame, to its end.
#[test]
fn a_replay_is_played_by_frames_to_its_end() {
    let mut app = quiet();
    settle(&mut app);
    let points: Vec<[f32; 2]> = (0..20).map(|step| [380.0 + step as f32 * 2.0, 300.0]).collect();
    app.begin_replay(super::super::replay::Recording::drag(&points, [SIZE.x, SIZE.y], 2), 0, false);
    assert_eq!(app.why_frames(), Some(Why::Replay));
    let frames = settle(&mut app);
    assert!(frames >= 10, "a replay of ten frame lines took {frames} frames");
    assert!(!app.replay.wants_frames(), "the replay did not end");
    assert!(app.unsaved, "the replay laid nothing");
}

/// A body smoothed all over on a thread of its own is put in place by
/// frames asked for by it alone, the status line saying how far it is
/// meanwhile: before, its worker was looked for on a frame no one asked
/// for, and the smoothed body came in at the next input.
#[test]
fn a_body_smoothed_all_over_is_taken_with_no_other_reason_for_frames() {
    let mut app = quiet();
    settle(&mut app);
    let entries = app.history.stats();
    update(&mut app, Message::SmoothBody(crate::app::SmoothBodyMessage::Applied));
    assert!(app.smooth_body.is_running(), "no smoothing was begun: {}", app.status);
    // The frame the click is owed.
    update(&mut app, Message::Frame);
    let patience = Patience::with("the smoothing");
    while asks_for_frames(&app) {
        assert_eq!(app.why_frames(), Some(Why::SmoothBody));
        // How far it is, on the status line, while it runs.
        assert!(app.status.starts_with("smoothing"), "{}", app.status);
        update(&mut app, Message::Frame);
        patience.wait();
    }
    assert!(!app.smooth_body.is_running(), "the smoothing still runs, and no frame is asked for");
    assert_ne!(app.history.stats(), entries, "the smoothing was not put in place: {}", app.status);
}
