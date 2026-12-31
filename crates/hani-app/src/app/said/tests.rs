// SPDX-License-Identifier: AGPL-3.0-only

//! What an action said wins over the prompt until the next press. Issue
//! 283, by the application's messages and pointer events.

use super::*;
use crate::app::adding::{
    AT_ITS_LARGEST, DRAG_FURTHER, OFF_THE_MODEL, ONLY_LOWERS, PLACED, TOO_SLIGHT,
    TURNED_ONLY_RAISES,
};
use crate::app::maps::{self, MapOf};
use crate::app::test_support::{charged, with_ceiling};
use crate::app::{
    AddMessage, BrushMessage, DecalMessage, DocumentMessage, ImportPayload, MapsMessage,
    MaskMessage, MeasureMessage, ModelsMessage, ReferenceMessage, ShelfMessage, SizeMessage,
    SketchMessage, SmoothBodyMessage, SnipMessage, StudioMessage, ViewMessage, WorkspaceMessage,
};
use crate::app::{KeepMessage, PrintMessage};
use crate::message::{PointerButton, PointerEvent};
use hani_core::solid::{BuiltInMap, Form};
use iced::Vector;
use proptest::prelude::*;

const SIZE: Vector = Vector { x: 800.0, y: 600.0 };
const MIDDLE: Vector = Vector { x: 400.0, y: 300.0 };

fn app() -> Hani {
    Hani::with_tablet(crate::tablet::Tablet::inert())
}

/// A message, and a frame after it, which is where moves are taken.
fn update(app: &mut Hani, message: Message) {
    drop(app.update(message));
    drop(app.update(Message::Frame));
}

fn press(app: &mut Hani, at: Vector) {
    let event = PointerEvent::Pressed { button: PointerButton::Left, position: at, size: SIZE };
    update(app, Message::Pointer(event));
}

fn move_to(app: &mut Hani, at: Vector) {
    update(app, Message::Pointer(PointerEvent::Moved { position: at, size: SIZE }));
}

fn release(app: &mut Hani) {
    update(app, Message::Pointer(PointerEvent::Released { button: PointerButton::Left }));
}

/// A drag of `by` pixels from the middle of the view, in a dozen moves.
fn drag(app: &mut Hani, by: Vector) {
    move_to(app, MIDDLE);
    press(app, MIDDLE);
    for step in 1..=12 {
        move_to(app, MIDDLE + by * (step as f32 / 12.0));
    }
    release(app);
}

/// A press and its release where the pointer is.
fn click(app: &mut Hani, at: Vector) {
    move_to(app, at);
    press(app, at);
    release(app);
}

fn choose(app: &mut Hani, what: Insert) {
    update(app, Message::Add(AddMessage::Chosen(Some(what))));
}

/// What the status bar shows.
fn shown(app: &Hani) -> String {
    app.status_shown().0.to_string()
}

/// The ticket: a small map released in Transform leaves nothing, and the
/// status bar says so, where it showed the prompt and the map simply
/// vanished.
#[test]
fn a_small_map_released_in_transform_says_it_left_nothing() {
    for kind in BuiltInMap::ALL {
        let mut app = app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        choose(&mut app, Insert::Map(MapOf::BuiltIn(kind)));
        let bodies = app.doc.body_count();
        drag(&mut app, Vector::new(3.0, 0.0));
        assert_eq!(app.doc.body_count(), bodies, "{kind:?}: a body was set down");
        assert!(app.status.starts_with("nothing was set down"), "{kind:?}: {}", app.status);
        assert_eq!(shown(&app), app.status, "{kind:?}: the bar shows the prompt");
    }
}

/// A shape set down in Transform says so over the prompt, which stays
/// said as the pointer moves and the frames go by, and the next press on
/// the view brings the prompt back.
#[test]
fn a_body_set_down_says_so_until_the_next_press() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    choose(&mut app, Insert::Shape(Form::Ball));
    let prompt = app.prompt().expect("an insert in hand has a prompt");
    let bodies = app.doc.body_count();
    drag(&mut app, Vector::new(60.0, 0.0));
    assert_eq!(app.doc.body_count(), bodies + 1, "no body was set down");
    assert_eq!(app.status, "Ball added as a body of its own");
    assert_eq!(shown(&app), app.status, "the bar shows the prompt");
    assert_eq!(app.prompt(), Some(prompt));

    // Moving the pointer, over the model and off it, and frames.
    for step in 0..6 {
        move_to(&mut app, Vector::new(40.0 + 120.0 * step as f32, 290.0));
    }
    update(&mut app, Message::Frame);
    assert_eq!(shown(&app), "Ball added as a body of its own", "moving brought the prompt back");

    // A press beside the model: the prompt, until it is let go of with
    // nothing set down. (One on the ball just set down selects it, and says
    // so.)
    let off = Vector::new(30.0, 30.0);
    move_to(&mut app, off);
    press(&mut app, off);
    assert_eq!(shown(&app), prompt, "a press left the status line over the prompt");
    release(&mut app);
    assert_eq!(shown(&app), OFF_THE_MODEL);
}

/// A shape placed in Sculpt says so over the prompt of a placed shape,
/// which is true of Sculpt (issue 269): nothing there moves it, and the
/// next one or another brush joins it.
#[test]
fn a_shape_placed_in_sculpt_says_so_and_how_it_is_joined() {
    let mut app = app();
    assert_eq!(app.desk.now, Workspace::Sculpt);
    choose(&mut app, Insert::Shape(Form::Ball));
    drag(&mut app, Vector::new(60.0, 0.0));
    assert!(app.waiting_shape().is_some(), "the shape was not placed");
    assert_eq!(app.status, "Ball placed, adding: joined when done");
    assert_eq!(shown(&app), app.status);
    assert_eq!(app.prompt(), Some(PLACED));
    assert!(!PLACED.contains("Transform"), "{PLACED}");
}

/// What brings the prompt back besides a press: another part, a tool
/// taken up and put down again, measuring armed. Each is something new in
/// hand, whose prompt is what the bar is for.
#[test]
fn a_change_of_what_is_in_hand_brings_the_prompt_back() {
    let placed = || {
        let mut app = app();
        choose(&mut app, Insert::Shape(Form::Ball));
        drag(&mut app, Vector::new(60.0, 0.0));
        assert_eq!(shown(&app), "Ball placed, adding: joined when done");
        app
    };

    let mut part = placed();
    choose(&mut part, Insert::Shape(Form::Box));
    assert_eq!(part.prompt(), Some(PLACED));
    assert_eq!(shown(&part), PLACED, "another part");

    let mut tool = placed();
    update(&mut tool, Message::ToolChanged(Tool::Mask));
    update(&mut tool, Message::ToolChanged(Tool::Sculpt));
    assert_eq!(tool.inserts.what, Some(Insert::Shape(Form::Ball)), "the fixture's insert went");
    assert_eq!(shown(&tool), tool.prompt().expect("a prompt"), "a tool taken up and put down");

    let mut measuring = placed();
    update(&mut measuring, Message::Measure(MeasureMessage::Armed(true)));
    assert_eq!(shown(&measuring), "Click two points on the model", "measuring armed");
}

/// A change of workspace puts away the insert and measuring (pull request
/// 331), and what that writes is not what an action said: nothing of it
/// is kept, and in the new workspace a prompt is shown as soon as there is
/// one.
#[test]
fn a_change_of_workspace_keeps_nothing_said_before_it() {
    let mut app = app();
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    click(&mut app, Vector::new(330.0, 260.0));
    assert_eq!(app.status, "measure: and the second point");
    assert_eq!(shown(&app), app.status);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    assert!(!app.measure.armed, "measuring was not put away");
    assert!(app.said.words.is_none(), "kept: {:?}", app.said.words);
    assert_eq!(app.prompt(), None);
    assert_eq!(shown(&app), app.status);

    choose(&mut app, Insert::Map(MapOf::BuiltIn(BuiltInMap::Stud)));
    assert_eq!(shown(&app), app.prompt().expect("a prompt"));

    // The other way, with an insert in hand and what its release said.
    drag(&mut app, Vector::new(3.0, 0.0));
    assert_eq!(shown(&app), DRAG_FURTHER);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    assert_eq!(app.inserts.what, None, "the insert was not put away");
    assert!(app.said.words.is_none(), "kept: {:?}", app.said.words);
    // Sculpt was left with measuring lit on its rail, and takes it up
    // again: its prompt, over the name of the workspace.
    assert!(app.measure.armed, "the fixture's rail did not take measuring up again");
    assert_eq!(app.status, "Sculpt workspace");
    assert_eq!(shown(&app), "Click two points on the model");
}

/// Measuring over an insert in hand: a press off the model, the first
/// point, and the measurement taken are each seen, and the last over the
/// insert's prompt that comes back as measuring is put away.
#[test]
fn what_measuring_says_is_seen_over_the_prompts() {
    let mut app = app();
    choose(&mut app, Insert::Shape(Form::Ball));
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    assert_eq!(shown(&app), "Click two points on the model");

    click(&mut app, Vector::new(3.0, 3.0));
    assert_eq!(app.status, "measure: that is not on the model");
    assert_eq!(shown(&app), app.status, "a press off the model");

    click(&mut app, Vector::new(330.0, 260.0));
    assert_eq!(shown(&app), "measure: and the second point");

    click(&mut app, Vector::new(480.0, 350.0));
    assert!(!app.measure.armed);
    assert!(app.status.starts_with("measured "), "{}", app.status);
    assert!(app.prompt().is_some(), "the insert's prompt is not back to be covered");
    assert_eq!(shown(&app), app.status, "the measurement taken");

    // The next press is the insert's.
    move_to(&mut app, MIDDLE);
    press(&mut app, MIDDLE);
    assert_eq!(shown(&app), app.prompt().expect("a prompt"));
    release(&mut app);
}

/// What a frame writes is not an action's: the progress of a smoothing,
/// written each frame, does not win over measuring's prompt, though what
/// the button that began it said does, until then.
#[test]
fn what_a_frame_writes_does_not_win_over_a_prompt() {
    let mut app = app();
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    drop(app.update(Message::SmoothBody(SmoothBodyMessage::Applied)));
    assert!(app.status.starts_with("smoothing "), "{}", app.status);
    assert_eq!(shown(&app), app.status, "what the button said");
    // One frame: the progress, or the smoothing in. Either is the frame's.
    drop(app.update(Message::Frame));
    assert!(app.status.starts_with("smooth"), "{}", app.status);
    assert_eq!(shown(&app), "Click two points on the model", "{}", app.status);
    settle(&mut app);
    assert_eq!(shown(&app), "Click two points on the model", "{}", app.status);
}

/// Frames until a smoothing is in. Decided by the smoothing, not by the
/// clock: the sleep only lets its thread run.
fn settle(app: &mut Hani) {
    let patience = hani_core::testing::Patience::with("the smoothing");
    loop {
        if !app.smooth_body.is_running() {
            return;
        }
        drop(app.update(Message::Frame));
        patience.wait();
    }
}

/// Measuring armed and its first point taken: what that press said is
/// shown over measuring's prompt. The line every test of issue 488 starts
/// from.
fn with_measuring_said() -> Hani {
    let mut app = app();
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    click(&mut app, Vector::new(330.0, 260.0));
    assert_eq!(shown(&app), MEASURING_SAID);
    assert!(app.prompt().is_some_and(|prompt| prompt != MEASURING_SAID), "no prompt to cover");
    app
}

const MEASURING_SAID: &str = "measure: and the second point";

/// Issue 488: a background job that ends while the person is measuring,
/// and says nothing, leaves what their last press said where it is,
/// through the wake after it. Each reply of the ticket that has an outcome
/// which says nothing, and the two more that come back from a task in the
/// same way (a stamp's picture, a picture of the window); the rest always
/// say something.
///
/// This pins what is so and was so before the ticket: it passes with
/// every reply made by-itself, since what is not an action is never
/// judged, and as an action, since one that writes nothing and keeps the
/// hand changes nothing. The ticket's premise, that a silent job took the
/// line down, was not so.
#[test]
fn a_job_that_says_nothing_leaves_what_an_action_said() {
    let jobs = [
        Message::Document(DocumentMessage::ImportLoaded(ImportPayload(std::sync::Arc::new(
            std::sync::Mutex::new(None),
        )))),
        Message::Shelf(ShelfMessage::Listed(Ok(Vec::new()))),
        Message::Maps(MapsMessage::Taken(None)),
        Message::Decal(DecalMessage::TakenIn(None)),
        Message::Models(ModelsMessage::FileTaken(None)),
        Message::Reference(ReferenceMessage::Loaded(hani_core::reference::Plane::Front, None)),
        Message::Studio(StudioMessage::BrushImported(None)),
        Message::Studio(StudioMessage::StampImageLoaded(None)),
        // Not waiting for one: a picture that comes late is dropped.
        Message::Snip(SnipMessage::Captured(iced::window::Screenshot::new(
            vec![0; 4],
            iced::Size::new(1, 1),
            1.0,
        ))),
    ];
    for job in jobs {
        let name = format!("{job:?}");
        let mut app = with_measuring_said();
        update(&mut app, job);
        update(&mut app, Message::Wake);
        assert_eq!(app.status, MEASURING_SAID, "{name} wrote");
        assert_eq!(shown(&app), MEASURING_SAID, "{name} took the line down");
    }
}

/// A job's own line, on success and on failure, is seen over the prompt:
/// what a printer answered, or why it could not be reached. A reply to
/// something a person asked is an action, and what it writes wins as its
/// asking's would; one made by-itself writes under the prompt. Two jobs
/// that end in one frame: what the last to say something said is shown,
/// and one that says nothing after it leaves it.
#[test]
fn what_a_job_says_of_its_own_is_seen_over_a_prompt() {
    let answered = Message::Print(PrintMessage::Answered(Ok("idle, nozzle 24 C".to_string())));
    let unreached = Message::Print(PrintMessage::Answered(Err("connection refused".to_string())));
    for (job, says) in [
        (answered, "idle, nozzle 24 C"),
        (unreached, "could not reach the printer: connection refused"),
    ] {
        let mut app = with_measuring_said();
        update(&mut app, job);
        assert_eq!(app.status, says);
        assert_eq!(shown(&app), says, "under the prompt");
        update(&mut app, Message::Wake);
        assert_eq!(shown(&app), says, "taken down by a wake");
    }

    let mut app = with_measuring_said();
    drop(app.update(Message::Print(PrintMessage::Answered(Ok("idle".to_string())))));
    drop(app.update(Message::Decal(DecalMessage::TakenIn(Some(Err("not a PNG".to_string()))))));
    drop(app.update(Message::Decal(DecalMessage::TakenIn(None))));
    drop(app.update(Message::Frame));
    assert_eq!(shown(&app), "could not read the picture: not a PNG");
}

/// A file dialog's answer is an action, the end of the person's own: what
/// it says is seen over the prompt in place of what was said before, and
/// a dialog shut with nothing picked says nothing and leaves it.
#[test]
fn a_file_dialogs_answer_says_its_line_as_an_action() {
    let mut app = with_measuring_said();
    update(&mut app, Message::Document(DocumentMessage::OpenChosen(None)));
    assert_eq!(shown(&app), MEASURING_SAID, "a dialog shut took the line down");

    let directory = hani_core::testing::Scratch::new("issue-488");
    let missing = directory.join("there-is-no-such-sculpt.hani");
    update(&mut app, Message::Document(DocumentMessage::OpenChosen(Some(missing))));
    assert!(app.status.starts_with("could not open "), "{}", app.status);
    assert_eq!(shown(&app), app.status, "under the prompt");
}

/// The rebuild banner's button pressed while measuring: what it says is
/// seen over the prompt, through the wake after it. The press is
/// somebody's action (issue 488); before, it was classed with the frame
/// and its line was written under measuring's prompt.
#[test]
fn the_rebuild_button_says_its_line_over_a_prompt() {
    let mut app = with_measuring_said();
    update(&mut app, Message::View(ViewMessage::Rebuilt));
    assert_eq!(app.status, "rebuilt the view; the pool is packed again");
    assert_eq!(shown(&app), app.status, "under the prompt");
    update(&mut app, Message::Wake);
    assert_eq!(shown(&app), app.status, "taken down by a wake");
}

/// The same words said by two releases in a row, or by two presses, are
/// seen both times: the press between them brought the prompt back.
#[test]
fn the_same_words_said_again_are_seen_again() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    choose(&mut app, Insert::Map(MapOf::BuiltIn(BuiltInMap::Stud)));
    let prompt = app.prompt().expect("a prompt");
    drag(&mut app, Vector::new(3.0, 0.0));
    assert_eq!(shown(&app), DRAG_FURTHER);
    move_to(&mut app, MIDDLE);
    press(&mut app, MIDDLE);
    assert_eq!(shown(&app), prompt);
    move_to(&mut app, MIDDLE + Vector::new(3.0, 0.0));
    release(&mut app);
    assert_eq!(app.status, DRAG_FURTHER);
    assert_eq!(shown(&app), DRAG_FURTHER, "said again and not seen");

    // Said again by the press itself, over the same words: measuring's
    // click off the model, twice.
    let mut app = self::app();
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    let off = Vector::new(30.0, 30.0);
    for click_at in 0..2 {
        move_to(&mut app, off);
        press(&mut app, off);
        assert_eq!(app.status, "measure: that is not on the model", "click {click_at}");
        assert_eq!(shown(&app), app.status, "click {click_at}: said again and not seen");
        release(&mut app);
    }
}

/// An OpenEXR vector map of `size` square, its height at each pixel from
/// `height` of where it is, -1 to 1 across: a file as one is taken in from.
fn exr_of(size: usize, height: impl Fn(f32, f32) -> f32 + Sync) -> Vec<u8> {
    use exr::prelude::WritableImage;
    let half = (size / 2) as f32;
    let image = exr::prelude::Image::from_channels(
        (size, size),
        exr::prelude::SpecificChannels::rgb(|at: exr::math::Vec2<usize>| {
            (0.0_f32, 0.0_f32, height(at.x() as f32 / half - 1.0, at.y() as f32 / half - 1.0))
        }),
    );
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write().non_parallel().to_buffered(&mut bytes).expect("writing");
    bytes.into_inner()
}

/// A map that only lowers the surface, dragged out in Transform, sets
/// nothing down however far, and says why; with the invert key held it is
/// turned inside out, only raises, and sets nothing down either, which is
/// why the words do not send the user to that key (the lead asked for
/// them to, and the key was tried here first). A map that raises, the
/// stud, sets a body down both ways.
#[test]
fn a_map_that_only_lowers_says_so() {
    let dent = exr_of(33, |u, v| -0.25 * (1.0 - (u * u + v * v) / 0.5).max(0.0));
    let name = maps::take_in("issue 283 dent.exr", &dent).expect("a map taken in");
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    choose(&mut app, Insert::Map(MapOf::Named(name)));
    let bodies = app.doc.body_count();
    drag(&mut app, Vector::new(80.0, 0.0));
    assert_eq!(app.doc.body_count(), bodies, "a dent set a body down");
    assert_eq!(app.status, ONLY_LOWERS);
    assert_eq!(shown(&app), ONLY_LOWERS);

    drag(&mut app, Vector::new(200.0, 0.0));
    assert_eq!(app.doc.body_count(), bodies, "a dent dragged further set a body down");
    assert_eq!(shown(&app), ONLY_LOWERS);

    let inverted = |app: &mut Hani, held: bool| {
        let keys = PointerEvent::Modifiers { shift: false, control: held, alt: false };
        update(app, Message::Pointer(keys));
    };
    inverted(&mut app, true);
    drag(&mut app, Vector::new(80.0, 0.0));
    inverted(&mut app, false);
    assert_eq!(app.doc.body_count(), bodies, "a dent turned inside out set a body down");
    assert_eq!(shown(&app), TURNED_ONLY_RAISES);

    // The stud, which raises, both ways.
    choose(&mut app, Insert::Map(MapOf::BuiltIn(BuiltInMap::Stud)));
    drag(&mut app, Vector::new(80.0, 0.0));
    assert_eq!(app.doc.body_count(), bodies + 1, "the stud: {}", app.status);
    inverted(&mut app, true);
    move_to(&mut app, Vector::new(250.0, 300.0));
    press(&mut app, Vector::new(250.0, 300.0));
    move_to(&mut app, Vector::new(330.0, 300.0));
    release(&mut app);
    inverted(&mut app, false);
    assert_eq!(app.doc.body_count(), bodies + 2, "the stud turned inside out: {}", app.status);
}

/// A drag held at its largest says so over what the press that began it
/// said: here the shape placed before it, baked by the press.
#[test]
fn a_drag_held_at_its_largest_is_shown_over_what_its_press_said() {
    let mut app = app();
    choose(&mut app, Insert::Shape(Form::Ball));
    drag(&mut app, Vector::new(60.0, 0.0));
    assert!(app.waiting_shape().is_some(), "the shape was not placed");
    choose(&mut app, Insert::Map(MapOf::BuiltIn(BuiltInMap::Stud)));
    let from = Vector::new(550.0, 300.0);
    move_to(&mut app, from);
    press(&mut app, from);
    assert!(app.status.starts_with("baked "), "the fixture's press said {}", app.status);
    move_to(&mut app, Vector::new(-3000.0, 300.0));
    assert_eq!(app.prompt(), Some(AT_ITS_LARGEST), "the fixture's drag is not held");
    assert_eq!(shown(&app), AT_ITS_LARGEST);
    release(&mut app);
    assert_ne!(shown(&app), AT_ITS_LARGEST, "said after the release");
}

/// A stamp in hand: what an action said wins over its prompt (here the
/// button that smooths the body).
#[test]
fn a_stamp_prompt_gives_way_as_the_others_do() {
    let mut app = app();
    update(&mut app, Message::Studio(StudioMessage::StampToggled(true)));
    let prompt = app.prompt().expect("a stamp in hand has a prompt");
    drag(&mut app, Vector::new(40.0, 0.0));
    assert_eq!(shown(&app), prompt, "a stamp's release said {}", app.status);
    drop(app.update(Message::SmoothBody(SmoothBodyMessage::Applied)));
    assert!(app.status.starts_with("smoothing "), "{}", app.status);
    assert_eq!(shown(&app), app.status, "what the button said");
    settle(&mut app);
    move_to(&mut app, MIDDLE);
    press(&mut app, MIDDLE);
    assert_eq!(shown(&app), prompt);
    release(&mut app);
}

/// A button of the puck is taken on the frame and not as a message of its
/// own: what it says is what an action said all the same. Run here as
/// `drive_from_spacemouse` runs it, since a test has no puck to press.
#[test]
fn what_a_puck_button_says_is_seen_over_a_prompt() {
    let mut app = app();
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    let prompt = app.prompt().expect("measuring has a prompt");
    app.as_an_action(|app| app.run_puck_button(crate::spacemouse::ButtonAction::ResetView));
    update(&mut app, Message::Frame);
    assert_eq!(shown(&app), "reset the view");
    let at = Vector::new(30.0, 30.0);
    move_to(&mut app, at);
    press(&mut app, at);
    assert_ne!(shown(&app), "reset the view", "a press left it over {prompt:?}");
}

/// A press of the right or the middle button turns or slides the view and
/// begins nothing: what was said stays over the prompt (the review of pull
/// request 335). The left button's press brings the prompt back.
#[test]
fn turning_or_sliding_the_view_leaves_what_was_said() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    choose(&mut app, Insert::Map(MapOf::BuiltIn(BuiltInMap::Stud)));
    let prompt = app.prompt().expect("a prompt");
    drag(&mut app, Vector::new(3.0, 0.0));
    assert_eq!(shown(&app), DRAG_FURTHER);
    let at = Vector::new(30.0, 30.0);
    for (button, shift) in [
        (PointerButton::Right, false),
        (PointerButton::Middle, false),
        (PointerButton::Right, true),
    ] {
        let keys = PointerEvent::Modifiers { shift, control: false, alt: false };
        update(&mut app, Message::Pointer(keys));
        move_to(&mut app, at);
        update(
            &mut app,
            Message::Pointer(PointerEvent::Pressed { button, position: at, size: SIZE }),
        );
        move_to(&mut app, at + Vector::new(40.0, 25.0));
        assert_eq!(shown(&app), DRAG_FURTHER, "{button:?}, shift {shift}: while it turns");
        update(&mut app, Message::Pointer(PointerEvent::Released { button }));
        assert_eq!(shown(&app), DRAG_FURTHER, "{button:?}, shift {shift}");
    }
    let keys = PointerEvent::Modifiers { shift: false, control: false, alt: false };
    update(&mut app, Message::Pointer(keys));
    move_to(&mut app, at);
    press(&mut app, at);
    assert_eq!(shown(&app), prompt);
}

/// A press takes what the status line says off the bar and does not erase
/// it: the status line before a press that said nothing is still the
/// status line after it, under the prompt while the part or the stamp is
/// in hand, and on the bar once the part is put away (the reviewer's probe
/// `p8`, where the bar was left empty).
#[test]
fn a_press_takes_the_status_line_off_the_bar_and_does_not_erase_it() {
    let refused = |app: &mut Hani| {
        update(app, Message::Size(SizeMessage::Longest(0.0)));
        assert!(!app.status.is_empty(), "the fixture's refusal said nothing");
        app.status.clone()
    };
    // A turn of the view, under the prompt of a part.
    let mut app = app();
    choose(&mut app, Insert::Shape(Form::Ball));
    let before = refused(&mut app);
    let at = Vector::new(30.0, 30.0);
    move_to(&mut app, at);
    let right = PointerEvent::Pressed { button: PointerButton::Right, position: at, size: SIZE };
    update(&mut app, Message::Pointer(right));
    update(&mut app, Message::Pointer(PointerEvent::Released { button: PointerButton::Right }));
    update(&mut app, Message::Add(AddMessage::Chosen(None)));
    assert_eq!(app.prompt(), None);
    assert_eq!(app.status, before);
    assert_eq!(shown(&app), before);

    // A left press that begins a stroke of a stamp off the model, which
    // says nothing.
    let mut app = self::app();
    update(&mut app, Message::Studio(StudioMessage::StampToggled(true)));
    let prompt = app.prompt().expect("a stamp in hand has a prompt");
    let before = refused(&mut app);
    assert_eq!(shown(&app), before, "the fixture's refusal");
    move_to(&mut app, at);
    press(&mut app, at);
    assert_eq!(shown(&app), prompt);
    move_to(&mut app, at + Vector::new(20.0, 0.0));
    release(&mut app);
    assert_eq!(app.status, before, "the press erased it");
    assert_eq!(shown(&app), prompt);
}

/// Undo and redo let go of what was said: after an undo there is no body
/// to say was added (the reviewer's probe `p3`). What they did themselves is
/// said in its place, over the prompt (issue 353).
#[test]
fn undo_and_redo_let_go_of_what_was_said() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    choose(&mut app, Insert::Shape(Form::Ball));
    let prompt = app.prompt().expect("a prompt");
    let bodies = app.doc.body_count();
    drag(&mut app, Vector::new(60.0, 0.0));
    assert_eq!(shown(&app), "Ball added as a body of its own");
    update(&mut app, Message::Undo);
    assert_eq!(app.doc.body_count(), bodies, "the fixture's undo");
    assert_eq!(app.prompt(), Some(prompt));
    assert_eq!(shown(&app), "undid: added Ball");
    drag(&mut app, Vector::new(60.0, 0.0));
    update(&mut app, Message::Undo);
    update(&mut app, Message::Redo);
    assert_eq!(app.doc.body_count(), bodies + 1, "the fixture's redo");
    assert_eq!(shown(&app), "redid: added Ball");
}

/// Another brush taken up from the palette, of the same kind, brings its
/// own prompt back (the review of pull request 335: Rivets and then Rivet
/// row, both Draw, left "brush: Rivet row" over the row's prompt). Saving
/// the brush in hand under a new name is the same brush, and what Save as
/// new said is seen.
#[test]
fn another_brush_of_the_same_kind_brings_its_prompt_back() {
    let take_up = |app: &mut Hani, name: &str| {
        let at = app
            .studio
            .presets
            .palette()
            .iter()
            .position(|(preset, _)| preset.name == name)
            .unwrap_or_else(|| panic!("the palette has {name}"));
        update(app, Message::Studio(StudioMessage::PresetChosen(at)));
        assert_eq!(app.status, format!("brush: {name}"));
    };
    let mut app = app();
    take_up(&mut app, "Rivets");
    let stamp = app.prompt().expect("a stamp in hand has a prompt");
    let kind = app.brush.kind;
    assert_eq!(shown(&app), stamp);
    take_up(&mut app, "Rivet row");
    assert_eq!(app.brush.kind, kind, "the fixture's brushes are of two kinds");
    let row = app.prompt().expect("a row in hand has a prompt");
    assert_ne!(row, stamp, "the fixture's brushes have one prompt");
    assert_eq!(shown(&app), row);

    // Words said, and then the same brush taken up again: its prompt.
    drop(app.update(Message::SmoothBody(SmoothBodyMessage::Applied)));
    assert_eq!(shown(&app), app.status);
    settle(&mut app);
    take_up(&mut app, "Rivet row");
    assert_eq!(shown(&app), row);

    update(&mut app, Message::Keep(KeepMessage::SaveAsOpened));
    let named = "issue 283 rivet row".to_string();
    update(&mut app, Message::Keep(KeepMessage::SaveAsNamed(named.clone())));
    update(&mut app, Message::Keep(KeepMessage::SaveAsKept));
    assert_eq!(app.kept_as.from.as_deref(), Some(named.as_str()), "{}", app.status);
    assert_eq!(shown(&app), app.status);
    assert!(shown(&app).contains(&named), "{}", shown(&app));
}

/// What the status bar draws (its line, through [`Hani::status_line`]):
/// what an action said, over the prompt, until the next press. The bar
/// itself is laid out by the graphics card's renderer, which a test here
/// does not have, so it is read from what it draws from.
#[test]
fn the_bar_draws_what_an_action_said_over_a_prompt() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    choose(&mut app, Insert::Map(MapOf::BuiltIn(BuiltInMap::Stud)));
    let prompt = app.prompt().expect("a prompt");
    drag(&mut app, Vector::new(3.0, 0.0));
    assert_eq!(app.status_line(), (DRAG_FURTHER, true), "nothing was set down");
    move_to(&mut app, MIDDLE);
    press(&mut app, MIDDLE);
    assert_eq!(app.status_line(), (prompt, false));
}

/// A row held at its largest says so over what the press that began it
/// said, as one stamp held does: here that the mask protects where it was
/// pressed.
#[test]
fn a_row_held_at_its_largest_is_shown_over_what_its_press_said() {
    use crate::app::rows::ROW_AT_ITS_LARGEST;
    let mut app = app();
    update(&mut app, Message::Studio(StudioMessage::StampToggled(true)));
    update(&mut app, Message::Studio(StudioMessage::StampHeightChanged(1.0)));
    update(&mut app, Message::Studio(StudioMessage::StampAlongChanged(0.25)));
    let voxel = app.doc.voxel_size();
    update(&mut app, Message::Brush(BrushMessage::Radius(60.0 * voxel)));
    update(&mut app, Message::Mask(MaskMessage::AllApplied));
    let from = Vector::new(300.0, 300.0);
    move_to(&mut app, from);
    press(&mut app, from);
    assert!(app.status.contains("wholly masked"), "the fixture's press said {}", app.status);
    assert_eq!(shown(&app), app.status, "the fixture's press said nothing over the prompt");
    for step in 1..=20 {
        move_to(&mut app, from + Vector::new(10.0 * step as f32, 0.0));
    }
    assert_eq!(app.prompt(), Some(ROW_AT_ITS_LARGEST), "the fixture's row is not held");
    assert_eq!(shown(&app), ROW_AT_ITS_LARGEST);
    release(&mut app);
    assert_ne!(shown(&app), ROW_AT_ITS_LARGEST, "said after the release");
}

/// A map with heights both below and above zero, a groove with a low lip
/// round it (the review of pull request 335), dragged small: nothing is
/// set down, and it is not a map that only lowers, or only raises turned
/// inside out, so the words send the user further, both ways. Dragged
/// further it sets a body down.
#[test]
fn a_map_that_lowers_and_raises_is_sent_further() {
    let mixed = exr_of(65, |u, v| {
        let r = (u * u + v * v).sqrt();
        if r < 0.35 {
            -0.3 * (1.0 - (r / 0.35).powi(2))
        } else if r > 0.55 && r < 0.9 {
            0.06 * (1.0 - ((r - 0.725) / 0.175).powi(2))
        } else {
            0.0
        }
    });
    let name = maps::take_in("issue 283 groove and lip.exr", &mixed).expect("a map taken in");
    for inverted in [false, true] {
        let mut app = app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        choose(&mut app, Insert::Map(MapOf::Named(name)));
        let bodies = app.doc.body_count();
        let keys = PointerEvent::Modifiers { shift: false, control: inverted, alt: false };
        update(&mut app, Message::Pointer(keys));
        drag(&mut app, Vector::new(20.0, 0.0));
        assert_eq!(app.doc.body_count(), bodies, "inverted {inverted}: the fixture set a body");
        assert_eq!(shown(&app), DRAG_FURTHER, "inverted {inverted}");
    }
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    choose(&mut app, Insert::Map(MapOf::Named(name)));
    let bodies = app.doc.body_count();
    drag(&mut app, Vector::new(80.0, 0.0));
    assert_eq!(app.doc.body_count(), bodies + 1, "dragged further: {}", app.status);
}

/// A map barely raised, let go of while it is held at its largest: no drag is
/// further, and it was told to drag further (issue 336). Dragged a little it
/// is told so, since it is not at its largest yet.
#[test]
fn a_map_too_slight_at_its_largest_is_not_sent_further() {
    let slight = exr_of(65, |u, v| {
        if (u * u + v * v).sqrt() < 0.5 { 0.002 } else { -0.2 * (1.0 - u.abs().max(v.abs())) }
    });
    let name = maps::take_in("issue 336 slight.exr", &slight).expect("a map taken in");
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    choose(&mut app, Insert::Map(MapOf::Named(name)));
    let bodies = app.doc.body_count();
    drag(&mut app, Vector::new(20.0, 0.0));
    assert_eq!(shown(&app), DRAG_FURTHER);
    move_to(&mut app, MIDDLE);
    press(&mut app, MIDDLE);
    move_to(&mut app, Vector::new(3000.0, 300.0));
    assert_eq!(app.prompt(), Some(AT_ITS_LARGEST), "the fixture's drag is not held");
    release(&mut app);
    assert_eq!(app.doc.body_count(), bodies, "the fixture set a body down");
    assert_eq!(shown(&app), TOO_SLIGHT);

    // Held by the memory there is, and not by how big a stamp may be.
    let mut app = self::app();
    let bytes = charged(&app);
    with_ceiling(&mut app, bytes);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    choose(&mut app, Insert::Map(MapOf::Named(name)));
    move_to(&mut app, MIDDLE);
    press(&mut app, MIDDLE);
    move_to(&mut app, Vector::new(3000.0, 300.0));
    assert_eq!(shown(&app), AT_ITS_LARGEST, "held by the memory");
    release(&mut app);
    assert_eq!(shown(&app), TOO_SLIGHT, "held by the memory");
}

/// A stamp made a row, by Along, brings the row's prompt over what was said
/// (issue 336).
#[test]
fn a_stamp_made_a_row_brings_its_prompt_back() {
    let mut app = app();
    update(&mut app, Message::Studio(StudioMessage::StampToggled(true)));
    let one = app.prompt().expect("a prompt");
    update(&mut app, Message::Size(SizeMessage::Longest(0.0)));
    assert_eq!(shown(&app), app.status, "the fixture's refusal");
    update(&mut app, Message::Studio(StudioMessage::StampAlongChanged(1.0)));
    let row = app.prompt().expect("a prompt");
    assert_ne!(row, one);
    assert_eq!(shown(&app), row);
}

/// A part put away leaves nothing of its instruction in the status bar, in
/// either workspace (issue 336), and one taken up again shows it again.
#[test]
fn a_part_put_away_takes_its_instruction_with_it() {
    for space in [Workspace::Sculpt, Workspace::Transform] {
        for what in [Insert::Shape(Form::Ball), Insert::Hung, Insert::Laid] {
            let mut app = app();
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(space)));
            choose(&mut app, what);
            let prompt = app.prompt().expect("a prompt");
            update(&mut app, Message::Size(SizeMessage::Longest(0.0)));
            let refusal = shown(&app);
            assert_ne!(refusal, prompt, "the fixture's refusal");
            choose(&mut app, what);
            assert_eq!(shown(&app), prompt, "{what:?} in {space:?}, taken up again");
            update(&mut app, Message::Add(AddMessage::Chosen(None)));
            assert_eq!(app.prompt(), None);
            assert_ne!(shown(&app), prompt, "{what:?} in {space:?}");
            assert_ne!(shown(&app), refusal, "{what:?} in {space:?}: said before it");
        }
    }
}

/// Measuring put away takes its instruction with it, by its button and by a
/// part taken up over it, which showed it with the mask in hand (the second
/// review of pull request 854).
#[test]
fn measuring_put_away_takes_its_instruction_with_it() {
    let arm = |app: &mut Hani, on| update(app, Message::Measure(MeasureMessage::Armed(on)));
    let mut app = app();
    arm(&mut app, true);
    let prompt = app.prompt().expect("measuring has a prompt");
    assert_eq!(shown(&app), prompt);
    arm(&mut app, false);
    assert_eq!(shown(&app), "");
    arm(&mut app, true);
    choose(&mut app, Insert::Shape(Form::Ball));
    app.tool = Tool::Mask;
    assert_eq!((app.prompt(), shown(&app).as_str()), (None, ""));
}

/// The key of the brush in hand takes it up again, and the prompt is back:
/// the kind is the same, and measuring is armed still.
#[test]
fn the_same_kind_taken_up_again_brings_the_prompt_back() {
    let mut app = app();
    update(&mut app, Message::Measure(MeasureMessage::Armed(true)));
    update(&mut app, Message::Size(SizeMessage::Longest(0.0)));
    assert_eq!(shown(&app), app.status, "the fixture's refusal");
    let kind = app.brush.kind;
    update(&mut app, Message::Brush(BrushMessage::Kind(kind)));
    assert_eq!(Some(shown(&app).as_str()), app.prompt());
}

/// Undo and redo while a part is dragged out give the drag up, say nothing,
/// and let go of what its press said.
#[test]
fn a_history_step_that_gives_a_drag_up_brings_the_prompt_back() {
    for step in [Message::Undo, Message::Redo] {
        let mut app = app();
        choose(&mut app, Insert::Shape(Form::Ball));
        drag(&mut app, Vector::new(40.0, 0.0));
        let from = Vector::new(550.0, 300.0);
        move_to(&mut app, from);
        press(&mut app, from);
        assert!(shown(&app).starts_with("baked "), "the fixture's press: {}", shown(&app));
        drop(app.update(step.clone()));
        assert_eq!(Some(shown(&app).as_str()), app.prompt(), "{step:?}");
    }
}

/// A press of the left button on the navigation cube turns the view and
/// begins nothing: what was said stays, as Help says.
#[test]
fn a_press_on_the_cube_leaves_what_was_said() {
    let mut app = app();
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    choose(&mut app, Insert::Map(MapOf::BuiltIn(BuiltInMap::Stud)));
    drag(&mut app, Vector::new(3.0, 0.0));
    assert_eq!(shown(&app), DRAG_FURTHER);
    let (corner, size) = crate::navcube::corner_rect(glam::Vec2::new(SIZE.x, SIZE.y));
    let middle = corner + size * 0.5;
    let at = Vector::new(middle.x, middle.y);
    move_to(&mut app, at);
    press(&mut app, at);
    assert!(app.flight.is_some(), "the fixture's press is not on the cube");
    assert_eq!(shown(&app), DRAG_FURTHER);
    release(&mut app);
    assert_eq!(shown(&app), DRAG_FURTHER);
}

/// One step of a random session: what the property below does.
#[derive(Debug, Clone)]
enum Step {
    Workspace(Workspace),
    Part(Option<Insert>),
    Tool(Tool),
    Stamp(bool),
    Measure(bool),
    /// A left drag from one point by so many pixels.
    Drag(Vector, Vector),
    /// A click of the left button.
    Click(Vector),
    Move(Vector),
    Frame,
}

fn any_point() -> impl Strategy<Value = Vector> {
    (0.0_f32..800.0, 0.0_f32..600.0).prop_map(|(x, y)| Vector::new(x, y))
}

fn any_step() -> impl Strategy<Value = Step> {
    prop_oneof![
        proptest::sample::select(vec![Workspace::Sculpt, Workspace::Transform])
            .prop_map(Step::Workspace),
        proptest::sample::select(vec![
            None,
            Some(Insert::Shape(Form::Ball)),
            Some(Insert::Map(MapOf::BuiltIn(BuiltInMap::Stud))),
        ])
        .prop_map(Step::Part),
        proptest::sample::select(vec![Tool::Sculpt, Tool::Mask]).prop_map(Step::Tool),
        any::<bool>().prop_map(Step::Stamp),
        any::<bool>().prop_map(Step::Measure),
        (any_point(), (-120.0_f32..120.0, -120.0_f32..120.0))
            .prop_map(|(from, (x, y))| Step::Drag(from, Vector::new(x, y))),
        any_point().prop_map(Step::Click),
        any_point().prop_map(Step::Move),
        Just(Step::Frame),
    ]
}

fn take(app: &mut Hani, step: &Step) {
    match step {
        Step::Workspace(workspace) => {
            update(app, Message::Workspace(WorkspaceMessage::Chosen(*workspace)))
        }
        Step::Part(part) => update(app, Message::Add(AddMessage::Chosen(*part))),
        Step::Tool(tool) => update(app, Message::ToolChanged(*tool)),
        Step::Stamp(on) => update(app, Message::Studio(StudioMessage::StampToggled(*on))),
        Step::Measure(on) => update(app, Message::Measure(MeasureMessage::Armed(*on))),
        Step::Drag(from, by) => {
            move_to(app, *from);
            press(app, *from);
            for step in 1..=4 {
                move_to(app, *from + *by * (step as f32 / 4.0));
            }
            release(app);
        }
        Step::Click(at) => click(app, *at),
        Step::Move(to) => move_to(app, *to),
        Step::Frame => update(app, Message::Frame),
    }
}

/// The drag the property below is kept from drawing at its worst: from beside
/// the middle of the scale handle as far as it draws. Under the room that
/// test gives, the body is no more than about twice its size after it.
#[test]
fn a_drag_of_the_scale_handle_in_a_small_document_is_a_small_job() {
    let mut app = app();
    let room = 4 * charged(&app);
    with_ceiling(&mut app, room);
    update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
    let gizmo = app.gizmo.expect("Transform puts the handles up");
    assert!(gizmo.max_scale > 1.0 && gizmo.max_scale < 2.0, "{}", gizmo.max_scale);
    let from = MIDDLE + Vector::new(3.0, 0.0);
    take(&mut app, &Step::Drag(from, Vector::new(120.0, 120.0)));
    let scale = app.gizmo.expect("still up").placement.scale.max_element();
    assert!(scale > 1.0, "the drag did not catch the handle that scales: {}", app.status);
    assert!(scale <= gizmo.max_scale + 1.0e-3, "scaled to {scale}");
    assert!(charged(&app) <= room, "the document came to {} of {room}", charged(&app));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Whatever was done before: the pointer moving and the frames never
    /// take the bar from a prompt to the status line; words said stay over
    /// a prompt through a press of the right button, which turns the view
    /// and begins nothing; and no words said before a press of the left
    /// button stay over a prompt past it.
    #[test]
    fn no_status_line_stays_over_a_prompt_past_a_press(
        steps in proptest::collection::vec(any_step(), 0..10),
    ) {
        let mut app = app();
        // Room for four of the starting ball. A drag drawn in Transform may
        // catch the handle that scales the body, which is let go as far as
        // the document has room for, up to twenty times, and that is minutes
        // of work and nothing this test asks about. So it is a small document
        // the steps are drawn over, and not the drags that are cut short
        // (issue 666).
        let room = 4 * charged(&app);
        with_ceiling(&mut app, room);
        for step in &steps {
            let prompted = app.prompt().is_some() && !app.status_shown().1;
            take(&mut app, step);
            if prompted && matches!(step, Step::Move(_) | Step::Frame) {
                prop_assert!(
                    !app.status_shown().1 || app.prompt().is_none(),
                    "{:?} put {:?} over {:?}", step, app.status, app.prompt()
                );
            }
        }
        const SAID: &str = "said before the press";
        app.say(Status::told(SAID));
        prop_assert_eq!(shown(&app), SAID);
        let at = Vector::new(30.0, 30.0);
        move_to(&mut app, at);
        let right = PointerEvent::Pressed { button: PointerButton::Right, position: at, size: SIZE };
        update(&mut app, Message::Pointer(right));
        update(&mut app, Message::Pointer(PointerEvent::Released { button: PointerButton::Right }));
        prop_assert_eq!(shown(&app), SAID, "a turn of the view let it go");
        press(&mut app, at);
        if app.prompt().is_some() {
            prop_assert_ne!(shown(&app), SAID, "a press left it over {:?}", app.prompt());
        }
        release(&mut app);
    }
}

/// **A cable's prompt is the gesture that lays it** (issue 591): with a
/// shape on the Stroke strip a line is drawn, with Drawn the drag, whichever
/// of the two was chosen first. A change of shape brings the prompt back
/// over what an Apply said.
#[test]
fn a_cable_s_prompt_follows_the_stroke_strip() {
    use crate::sketch::Shape;
    const LINE: &str = "Draw the line for the cable to follow";
    let shape = |app: &mut Hani, shape| {
        update(app, Message::Sketch(SketchMessage::StrokeShape(shape)));
    };
    for (cable, by_a_drag) in [
        (Insert::Laid, "Drag along the model; the brush's radius is its thickness"),
        (Insert::Hung, "Press at one end, drag to the other"),
    ] {
        let mut app = app();
        choose(&mut app, cable);
        assert_eq!(shown(&app), by_a_drag);
        for chosen in Shape::ALL {
            shape(&mut app, Some(chosen));
            assert_eq!(shown(&app), LINE, "{cable:?}, {chosen:?}");
        }
        shape(&mut app, None);
        assert_eq!(shown(&app), by_a_drag, "{cable:?}: back to Drawn");

        // The shape first.
        choose(&mut app, Insert::Shape(Form::Ball));
        shape(&mut app, Some(Shape::Line));
        choose(&mut app, cable);
        assert_eq!(shown(&app), LINE, "{cable:?}: the shape was chosen first");

        // After an Apply, and one with Shift, which smooths, the prompt says
        // what the next press does.
        shape(&mut app, Some(Shape::Line));
        update(&mut app, Message::Brush(BrushMessage::Radius(2.0)));
        for smooths in [false, true] {
            let entries = app.history.stats().undo_entries;
            let keys = |shift| PointerEvent::Modifiers { shift, control: false, alt: false };
            update(&mut app, Message::Pointer(keys(smooths)));
            drag(&mut app, Vector::new(60.0, 0.0));
            update(&mut app, Message::Pointer(keys(false)));
            app.finish_owed_rows();
            assert_eq!(app.history.stats().undo_entries, entries + 1, "{cable:?}, {smooths}");
            // A hung cable is placed, and that is said.
            let placed = cable == Insert::Hung && !smooths;
            let wanted = if placed { "Cable placed, adding: joined when done" } else { LINE };
            assert_eq!(shown(&app), wanted, "{cable:?}, {smooths}");
            // Joined, for what follows.
            app.finish_placed();
        }
        // What a refusal says stands over the prompt, until another shape.
        click(&mut app, MIDDLE);
        assert_eq!(shown(&app), "no cable: draw a longer line", "{cable:?}");
        shape(&mut app, Some(Shape::Polyline));
        assert_eq!(shown(&app), LINE, "{cable:?}: another shape");
    }
}

/// So does a row of stamps's.
#[test]
fn a_row_of_stamps_prompt_follows_the_stroke_strip() {
    let mut app = app();
    update(&mut app, Message::Studio(StudioMessage::StampToggled(true)));
    update(&mut app, Message::Studio(StudioMessage::StampAlongChanged(1.0)));
    let dragged = shown(&app);
    assert!(dragged.starts_with("Drag to lay a row"), "{dragged}");
    update(&mut app, Message::Sketch(SketchMessage::StrokeShape(Some(crate::sketch::Shape::Line))));
    assert_eq!(shown(&app), "Draw the line for the row to follow");
    update(&mut app, Message::Sketch(SketchMessage::StrokeShape(None)));
    assert_eq!(shown(&app), dragged);
}

/// Issue 336: a press beside the model with something to add in hand, and a
/// cable let go of there, set nothing down and said nothing. A cable not
/// drawn along at all is the same. In Sculpt as in Transform.
#[test]
fn what_sets_nothing_down_says_so_wherever_it_was_let_go() {
    let beside = Vector::new(30.0, 300.0);
    let map = Insert::Map(MapOf::BuiltIn(BuiltInMap::Stud));
    for space in [Workspace::Sculpt, Workspace::Transform] {
        for what in [map, Insert::Shape(Form::Ball), Insert::Laid, Insert::Hung] {
            let mut app = app();
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(space)));
            choose(&mut app, what);
            let nodes = app.doc.node_count();
            move_to(&mut app, beside);
            press(&mut app, beside);
            assert_eq!(Some(shown(&app).as_str()), app.prompt(), "{what:?} in {space:?}, held");
            move_to(&mut app, MIDDLE);
            release(&mut app);
            assert_eq!(shown(&app), OFF_THE_MODEL, "{what:?} in {space:?}");
            assert_eq!(app.doc.node_count(), nodes);
        }
        for what in [Insert::Laid, Insert::Hung] {
            let mut app = app();
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(space)));
            choose(&mut app, what);
            move_to(&mut app, MIDDLE);
            press(&mut app, MIDDLE);
            move_to(&mut app, beside);
            release(&mut app);
            assert_eq!(shown(&app), OFF_THE_MODEL, "{what:?} in {space:?}, let go of beside it");
        }
        let mut app = app();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(space)));
        choose(&mut app, Insert::Laid);
        click(&mut app, MIDDLE);
        assert_eq!(shown(&app), DRAG_FURTHER, "a cable clicked in {space:?}");
    }
}

/// A press beside the model joins the shape that waits, and says that.
#[test]
fn a_press_beside_the_model_that_joins_says_it_joined() {
    let mut app = app();
    choose(&mut app, Insert::Shape(Form::Ball));
    drag(&mut app, Vector::new(40.0, 0.0));
    let beside = Vector::new(30.0, 300.0);
    move_to(&mut app, beside);
    press(&mut app, beside);
    release(&mut app);
    assert!(shown(&app).starts_with("baked "), "{}", shown(&app));
}
