// SPDX-License-Identifier: AGPL-3.0-only

//! The pen, from the compositor.
//!
//! Asked for by the maintainer on 2026-11-27: "please fix tablet handling
//! using the octotablet crate, iced filters the events out."
//!
//! # What was wrong
//!
//! Nothing in iced or winit carries a pen. [`crate::tablet`] went round them
//! and read the kernel's event nodes, which wants the user in the `input`
//! group: on a desktop that does not put them there the pen had no pressure
//! and the panel said to change the system. And where the pen went was left
//! to the compositor turning it into a mouse, which KWin and wlroots do for
//! a window that does not speak the tablet protocol and GNOME does not do at
//! all, so there a pen over the window did nothing.
//!
//! # What this does
//!
//! On Wayland the compositor has the pen and will say everything about it to
//! a window that asks: where it is, how hard it presses, how it leans, which
//! end is down, which button is held. `octotablet` asks, over the connection
//! the window already has ([`seat`]). No device is opened and no group is
//! needed.
//!
//! **A window that asks is no longer sent a mouse for the pen.** That is the
//! protocol, on every compositor: the pen arrives as a pen or as a mouse,
//! never both. iced knows only the mouse, so the pen is made one here, for
//! the whole interface and not only the viewport: [`layer`] is a widget
//! around everything that hands the pen's steps to what is inside it as
//! pointer events, at the pen's place. Every button, slider and menu then
//! takes a pen as it takes a mouse, and the viewport sculpts with it by the
//! path it already had.
//!
//! # How a sample keeps its pressure
//!
//! A pen reports some two hundred times a second and a frame is drawn sixty:
//! several samples come in together. Each is handed on with
//! [`PenInput::state`] published ahead of the pointer event it belongs to,
//! and the application keeps that beside the move it queues
//! (`app/pen.rs`), so a stamp is pressed as hard as the pen was when it was
//! there, and not as hard as it was at the end of the frame.
//!
//! # Where it does not reach
//!
//! X11, where octotablet 0.1 has nothing: the X server makes the pen a mouse
//! itself and the kernel reader still supplies the pressure, as before.
//! Windows and macOS, which keep the readers they had. A browser.

use std::cell::RefCell;

use glam::Vec2;
use iced::mouse;

use crate::tablet::PenState;

pub mod buttons;
pub mod layer;
#[cfg(target_os = "linux")]
mod seat;

pub use buttons::{PenAction, PenButton, PenButtons, Routing};
pub use layer::layer;

/// How far a pen leans at the most this takes it to lean: the tilt at which
/// [`PenState::tilt`] reads 1. Wacom's pens stop at about this, and the
/// kernel reader's own scale ends at the device's limit, which is the same
/// place.
const FULL_LEAN: f32 = 60.0 * std::f32::consts::PI / 180.0;

/// The kernel's names for what a pen and a tablet's mouse have under the
/// finger, which is what the tablet protocol sends for a button.
mod code {
    pub const LEFT: u32 = 0x110;
    pub const RIGHT: u32 = 0x111;
    pub const MIDDLE: u32 = 0x112;
    pub const STYLUS: u32 = 0x14b;
    pub const STYLUS2: u32 = 0x14c;
    pub const STYLUS3: u32 = 0x149;
}

/// One thing the compositor said of the pen, in no library's words, so that
/// what is made of it can be tested without a compositor.
// Said only by the seat, which only Linux has: elsewhere nothing makes one,
// and the translator and the widget that take them are compiled and tested
// all the same, so that the day another platform has a seat it has only to
// say these.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Raw {
    /// The pen came into range over the window.
    In { eraser: bool },
    /// It left: lifted away, or moved off the window.
    Out,
    /// The tip touched.
    Down,
    /// The tip lifted.
    Up,
    /// Where the pen is and how it is held. `at` is in the window's own
    /// pixels, before the interface's scale; `tilt` is in radians from
    /// upright; a pen with no pressure to report says `None`.
    Pose { at: Vec2, pressure: Option<f32>, tilt: Option<Vec2> },
    /// A button on the pen, by the kernel's code for it.
    Button { code: u32, pressed: bool },
    /// A button of the tablet itself, counted from zero over every pad it
    /// has. Said as it happens: the protocol puts a pad's buttons in no
    /// frame.
    Pad { index: u32, pressed: bool },
    /// Everything since the last of these happened at once.
    Frame,
}

/// What a step of the pen is to the interface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Moved,
    Pressed(mouse::Button),
    Released(mouse::Button),
    /// Out of range. The pointer is nowhere until something moves.
    Left,
    /// A button that is not a mouse's: set to something else, or pressed
    /// while Preferences is up, where it says which it is and does nothing.
    /// Handed to the application as itself and not as a pointer event.
    Bound(PenButton, bool),
}

/// One step of the pen: what it did, where, and how it was held as it did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PenInput {
    pub state: PenState,
    /// In the window's own pixels. `None` once it has left.
    pub at: Option<Vec2>,
    pub action: Action,
}

/// What came in one frame of the pen's, held until the frame is closed.
#[derive(Debug, Default)]
struct Frame {
    entered: Option<bool>,
    left: bool,
    down: bool,
    up: bool,
    pose: Option<(Vec2, Option<f32>, Option<Vec2>)>,
    buttons: Vec<(u32, bool)>,
}

/// Makes pointer steps of what the compositor says.
///
/// The compositor groups what it says into frames, each a moment, in no
/// promised order within one. They are put in the order a hand does them:
/// the pen arrives, is somewhere, touches, lifts, leaves. So a touch lands
/// where the pen is in that frame and as hard as it pressed in it, and not
/// where it hovered the frame before at no pressure at all.
#[derive(Debug, Default)]
pub struct Translator {
    in_range: bool,
    eraser: bool,
    down: bool,
    at: Option<Vec2>,
    pressure: Option<f32>,
    tilt: Vec2,
    /// The buttons held, each with what its press was made: what it was
    /// set to then, so that its release lets go of that, whatever it is set
    /// to by the time it comes up.
    held: Vec<(Source, Became)>,
    /// What the buttons are set to, and whether Preferences is up.
    routing: Routing,
    frame: Frame,
}

/// What was pressed: a button of the pen by its code, or one of the tablet's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Code(u32),
    Pad(u32),
}

/// What a press was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Became {
    Mouse(mouse::Button),
    Bound(PenButton),
    Nothing,
}

impl Translator {
    pub fn take(&mut self, raw: Raw, out: &mut Vec<PenInput>) {
        match raw {
            Raw::In { eraser } => self.frame.entered = Some(eraser),
            Raw::Out => self.frame.left = true,
            Raw::Down => self.frame.down = true,
            Raw::Up => self.frame.up = true,
            Raw::Pose { at, pressure, tilt } => self.frame.pose = Some((at, pressure, tilt)),
            // The button under the forefinger of a tablet's mouse is its tip.
            Raw::Button { code: code::LEFT, pressed: true } => self.frame.down = true,
            Raw::Button { code: code::LEFT, pressed: false } => self.frame.up = true,
            Raw::Button { code, pressed } => self.frame.buttons.push((code, pressed)),
            Raw::Pad { index, pressed } => self.button(Source::Pad(index), pressed, out),
            Raw::Frame => self.close_frame(out),
        }
    }

    /// What the buttons are made from here on. A button held keeps what its
    /// press was made.
    pub fn route(&mut self, routing: Routing) {
        self.routing = routing;
    }

    fn close_frame(&mut self, out: &mut Vec<PenInput>) {
        let frame = std::mem::take(&mut self.frame);
        if let Some(eraser) = frame.entered {
            self.in_range = true;
            self.eraser = eraser;
        }
        // A compositor may say where a pen is, or that it touched, in the
        // frame it should have said it came: one change of state is all a
        // frame of the protocol holds. A pen that is somewhere is in range.
        if frame.pose.is_some() || frame.down {
            self.in_range = true;
        }
        if let Some((at, pressure, tilt)) = frame.pose {
            self.at = Some(at);
            self.pressure = pressure;
            if let Some(tilt) = tilt {
                self.tilt = (tilt / FULL_LEAN).clamp(Vec2::NEG_ONE, Vec2::ONE);
            }
            self.say(Action::Moved, out);
        }
        if frame.down && !self.down {
            self.down = true;
            self.say(Action::Pressed(mouse::Button::Left), out);
        }
        for (code, pressed) in frame.buttons {
            self.button(Source::Code(code), pressed, out);
        }
        if frame.up && self.down {
            self.down = false;
            self.say(Action::Released(mouse::Button::Left), out);
        }
        if frame.left {
            self.leave(out);
        }
    }

    /// The pen is gone. Whatever it held is let go first: a compositor takes
    /// a pen away with its tip still down when the window loses it, and a
    /// stroke left open would follow the mouse.
    fn leave(&mut self, out: &mut Vec<PenInput>) {
        if !self.in_range {
            return;
        }
        if self.down {
            self.down = false;
            self.say(Action::Released(mouse::Button::Left), out);
        }
        // The pen's own. The tablet's buttons are not on the pen, and come up
        // when they are let go.
        let pens: Vec<Source> = self
            .held
            .iter()
            .map(|(source, _)| *source)
            .filter(|source| matches!(source, Source::Code(_)))
            .collect();
        for source in pens {
            self.button(source, false, out);
        }
        self.in_range = false;
        self.pressure = None;
        self.tilt = Vec2::ZERO;
        self.at = None;
        self.say(Action::Left, out);
    }

    /// A button pressed or let go.
    ///
    /// Pressed, it is made what it is set to; let go, what its press was
    /// made is let go. Two buttons that are the same mouse button press it
    /// once and let it go when the second comes up. A press of a button
    /// already down, or a release of one that is not, is nothing: the
    /// compositor says each once, and a button held as the window was
    /// entered is first heard of at its release.
    fn button(&mut self, source: Source, pressed: bool, out: &mut Vec<PenInput>) {
        let at = self.held.iter().position(|(held, _)| *held == source);
        match (pressed, at) {
            (true, None) => {
                let Some(became) = self.becomes(source) else {
                    return;
                };
                match became {
                    Became::Mouse(button) if !self.mouse_held(button) => {
                        self.say(Action::Pressed(button), out);
                    }
                    Became::Bound(button) => self.say(Action::Bound(button, true), out),
                    Became::Mouse(_) | Became::Nothing => {}
                }
                self.held.push((source, became));
            }
            (false, Some(at)) => {
                let (_, became) = self.held.remove(at);
                match became {
                    Became::Mouse(button) if !self.mouse_held(button) => {
                        self.say(Action::Released(button), out);
                    }
                    Became::Bound(button) => self.say(Action::Bound(button, false), out),
                    Became::Mouse(_) | Became::Nothing => {}
                }
            }
            _ => {}
        }
    }

    fn mouse_held(&self, button: mouse::Button) -> bool {
        self.held.iter().any(|(_, became)| *became == Became::Mouse(button))
    }

    /// What a press is made, or `None` for a button this has no meaning for.
    ///
    /// The buttons of a tablet's mouse are that mouse's, and are not set.
    /// A button of the pen or of the tablet is what it is set to, or, while
    /// Preferences is up, only itself.
    fn becomes(&self, source: Source) -> Option<Became> {
        let button = match source {
            Source::Code(code::RIGHT) => return Some(Became::Mouse(mouse::Button::Right)),
            Source::Code(code::MIDDLE) => return Some(Became::Mouse(mouse::Button::Middle)),
            Source::Code(code) => pen_button_of(code)?,
            // As many of the tablet's as a setting is kept for; past those,
            // none is anything.
            Source::Pad(index) if (index as usize) < buttons::PAD_MOST => PenButton::Pad(index),
            Source::Pad(_) => return None,
        };
        if self.routing.trying {
            return Some(Became::Bound(button));
        }
        let action = self.routing.buttons.get(button);
        Some(match action.mouse() {
            Some(mouse) => Became::Mouse(mouse),
            None if action == PenAction::NOTHING => Became::Nothing,
            None => Became::Bound(button),
        })
    }

    fn say(&self, action: Action, out: &mut Vec<PenInput>) {
        out.push(PenInput { state: self.state(), at: self.at, action });
    }

    fn state(&self) -> PenState {
        if !self.in_range {
            return PenState::NONE;
        }
        // A tool that reports no pressure, a tablet's mouse, presses fully
        // while it is down, as any mouse does.
        let pressure = self.pressure.unwrap_or(if self.down { 1.0 } else { 0.0 });
        PenState {
            in_proximity: true,
            pressure: pressure.clamp(0.0, 1.0),
            eraser: self.eraser,
            tilt: self.tilt,
        }
    }
}

/// Which button of the pen a code of the kernel's is. What each is set to
/// is [`PenButtons`]: to start with, the lower one on the barrel the right,
/// the upper the middle, as GTK and Qt read them.
fn pen_button_of(code: u32) -> Option<PenButton> {
    match code {
        code::STYLUS => Some(PenButton::Lower),
        code::STYLUS2 => Some(PenButton::Upper),
        code::STYLUS3 => Some(PenButton::Third),
        _ => None,
    }
}

/// A step that [`layer`]'s overlay has taken, kept for what is under it.
#[derive(Debug, Clone, Copy)]
struct Step {
    input: PenInput,
    /// The overlay has published the state and been handed the event.
    heard: bool,
    /// And took it, so what is under does not get it.
    captured: bool,
    /// The pen was over the overlay, so what is under has no pointer.
    over: bool,
}

/// Everything about the pen that outlives one building of the interface.
///
/// A thread's own, and the interface's thread is the only one that touches
/// it: the seat is made there and may not leave, and the widget is updated
/// and drawn there.
#[derive(Default)]
struct Port {
    #[cfg(target_os = "linux")]
    seat: Option<seat::Seat>,
    translator: Translator,
    raw: Vec<Raw>,
    /// The pen moved after the mouse did, so the pointer is the pen's.
    pen_leads: bool,
    /// Where the pen is, in the window's own pixels, while it is in range.
    at: Option<Vec2>,
    /// The pen is over an overlay: what is under has no pointer.
    over_overlay: bool,
    /// What the overlay took this frame, for what is under it.
    for_base: Option<Vec<Step>>,
    /// The redraw the pen was last asked at. See [`first_pass`].
    asked_at: Option<iced::time::Instant>,
}

thread_local! {
    static PORT: RefCell<Port> = RefCell::default();
}

/// How long the pen may wait to be read while it is away from the window
/// and the window draws nothing else. What it says waits on the
/// connection, and nothing of it is lost by waiting: a pen brought into
/// range is a tenth of a second late at most in being seen, and its first
/// steps are handed on in order when it is.
pub const WATCH: std::time::Duration = std::time::Duration::from_millis(100);

/// How often the pen is to be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watch {
    /// There is no pen to read from the compositor: none asked for, none
    /// there, or the connection failed. The pen is then a mouse, or read
    /// from the kernel, and either wakes the window itself.
    Not,
    /// Every [`WATCH`]: there is a tablet, and the pen is away.
    Slowly,
    /// Every frame: the pen is in range, or something it said is not yet
    /// handed on.
    EveryFrame,
}

/// How often the pen is to be read now.
///
/// **Why the pen asks for redraws of its own** (issue 50). The compositor's
/// news of the pen waits on the window's connection until something reads
/// it, and what reads it is a redraw ([`layer`], once a frame). While
/// every display refresh was a frame that was always soon. Now a window
/// with nothing moving draws nothing, and a pen brought to it says nothing
/// iced hears: no mouse is sent for a pen to a window that asked for the
/// pen. So the pen's widget asks for the redraws it needs itself.
pub fn watch() -> Watch {
    PORT.with_borrow(|port| {
        #[cfg(target_os = "linux")]
        let tablets = port.seat.as_ref().is_some_and(seat::Seat::has_tablets);
        #[cfg(not(target_os = "linux"))]
        let tablets = false;
        watch_for(tablets, port.at.is_some(), !port.raw.is_empty())
    })
}

/// [`watch`], from whether the compositor has said there is a tablet,
/// whether the pen is in range, and whether something it said is unread.
fn watch_for(tablets: bool, in_range: bool, unread: bool) -> Watch {
    match (tablets, in_range || unread) {
        (false, _) => Watch::Not,
        (true, true) => Watch::EveryFrame,
        (true, false) => Watch::Slowly,
    }
}

/// Begin asking the compositor for the pen, once there is a window.
///
/// Says in the log what came of it and nothing to the user: a window on X11
/// is refused here, and is no fault.
#[cfg(target_os = "linux")]
pub fn attach(window: &dyn iced::window::Window, tablet: &crate::tablet::Tablet) {
    PORT.with_borrow_mut(|port| {
        if port.seat.is_some() {
            return;
        }
        match seat::Seat::open(window, tablet.clone()) {
            Ok(seat) => {
                log::info!("pen: asking the compositor for the tablet");
                port.seat = Some(seat);
            }
            Err(why) => log::info!("pen: not from the compositor ({why}), from the kernel"),
        }
    });
}

/// What the pen has done since this was last asked, as steps, its buttons
/// made as `routing` says.
fn pump(routing: Routing) -> Vec<PenInput> {
    PORT.with_borrow_mut(|port| {
        let Port { translator, raw, .. } = port;
        #[cfg(target_os = "linux")]
        if let Some(seat) = &mut port.seat {
            seat.pump(raw);
        }
        translator.route(routing);
        let mut steps = Vec::new();
        for said in raw.drain(..) {
            translator.take(said, &mut steps);
        }
        // A button that is not a mouse's moves no pointer: a tablet's,
        // pressed with the pen away and the mouse in hand, must not take the
        // pointer from the mouse.
        if let Some(last) =
            steps.iter().rev().find(|step| !matches!(step.action, Action::Bound(..)))
        {
            port.pen_leads = true;
            port.at = last.at;
        }
        // `RUST_LOG=hanisculpt::pen=debug` says each step as it is taken:
        // what `scripts/drive.py`'s pen is checked against.
        for step in &steps {
            log::debug!(
                "pen: {:?} at {:?} pressure {:.3} tilt {:+.2} {:+.2}{}",
                step.action,
                step.at.map(|at| (at.x, at.y)),
                step.state.pressure,
                step.state.tilt.x,
                step.state.tilt.y,
                if step.state.eraser { " eraser" } else { "" },
            );
        }
        steps
    })
}

/// Whether this is the first time the interface is updated for the redraw
/// at `at`, which is when the pen is asked.
///
/// **Once a frame, and iced updates for one redraw up to three times.** When
/// an update for a redraw publishes anything, iced acts on it, builds the
/// interface again and updates for the same redraw again, to see whether
/// that settled it, and gives up after the third with a warning in the log
/// (`iced_winit`'s "More than 3 consecutive RedrawRequested events produced
/// layout invalidation"). Asked on every pass, a pen in the middle of a
/// stroke had more to say on each: drawing the frame reads the connection,
/// and the pen has moved since. Twenty of those warnings were in the log of
/// the first stroke drawn with a real pen, on 2026-11-27, each a frame whose
/// interface was built three times over. The passes of one redraw are handed
/// the same instant, which is how they are told from the next frame's.
fn first_pass(at: iced::time::Instant) -> bool {
    PORT.with_borrow_mut(|port| {
        let first = port.asked_at != Some(at);
        port.asked_at = Some(at);
        first
    })
}

/// The steps for what is under the overlay: the ones the overlay kept, or,
/// with no overlay up, the pen's news itself.
fn steps_for_base(at: iced::time::Instant, routing: Routing) -> Vec<Step> {
    let kept = PORT.with_borrow_mut(|port| port.for_base.take());
    if let Some(kept) = kept {
        return kept;
    }
    if !first_pass(at) {
        return Vec::new();
    }
    pump(routing)
        .into_iter()
        .map(|input| Step { input, heard: false, captured: false, over: false })
        .collect()
}

/// The mouse, or a finger, moved: the pointer is its again.
fn mouse_leads() {
    PORT.with_borrow_mut(|port| port.pen_leads = false);
}

/// The pointer to draw and to act by: the one given, which is the mouse's,
/// unless the pen moved last.
fn pointer(given: mouse::Cursor, scale: f32, under_overlay: bool) -> mouse::Cursor {
    PORT.with_borrow(|port| {
        if !port.pen_leads {
            return given;
        }
        match port.at {
            Some(at) if !(under_overlay && port.over_overlay) => {
                mouse::Cursor::Available(point(at, scale))
            }
            _ => mouse::Cursor::Unavailable,
        }
    })
}

/// A place in the window's own pixels, in the interface's.
fn point(at: Vec2, scale: f32) -> iced::Point {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    iced::Point::new(at.x / scale, at.y / scale)
}

/// Something for `--tablets` to say of the session, when the kernel's
/// devices are not how the pen is read in it.
pub fn session_note() -> Option<&'static str> {
    let wayland = cfg!(target_os = "linux")
        && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty());
    wayland.then_some(
        "This is a Wayland session. The application reads the pen from the compositor \
         there,\nand needs no access to /dev/input: what is above is the other way, used \
         under X11.",
    )
}

/// Say something of the pen as the compositor would, in a test. (Only
/// `pen/layer.rs` asks, and its tests need debug assertions.)
#[cfg(all(test, debug_assertions))]
pub(crate) fn say(raw: Raw) {
    PORT.with_borrow_mut(|port| port.raw.push(raw));
}

/// A pen that has never been, for a test that shares its thread.
#[cfg(all(test, debug_assertions))]
pub(crate) fn forget() {
    PORT.with_borrow_mut(|port| *port = Port::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(said: &[Raw]) -> Vec<PenInput> {
        let mut translator = Translator::default();
        let mut out = Vec::new();
        for raw in said {
            translator.take(*raw, &mut out);
        }
        out
    }

    fn pose(x: f32, y: f32, pressure: f32) -> Raw {
        Raw::Pose { at: Vec2::new(x, y), pressure: Some(pressure), tilt: None }
    }

    /// The fault the frame is put in order for: the compositor says the tip
    /// is down ahead of where the pen is in that same moment.
    #[test]
    fn a_touch_lands_where_the_pen_is_in_that_frame_and_as_hard() {
        let out = steps(&[
            Raw::In { eraser: false },
            pose(10.0, 10.0, 0.0),
            Raw::Frame,
            Raw::Down,
            pose(40.0, 30.0, 0.5),
            Raw::Frame,
        ]);
        let actions: Vec<Action> = out.iter().map(|step| step.action).collect();
        assert_eq!(
            actions,
            [Action::Moved, Action::Moved, Action::Pressed(mouse::Button::Left)],
            "the move of the frame comes ahead of its press"
        );
        let press = out[2];
        assert_eq!(press.at, Some(Vec2::new(40.0, 30.0)));
        assert_eq!(press.state.pressure, 0.5);
        assert!(press.state.in_proximity);
    }

    #[test]
    fn every_sample_of_a_stroke_keeps_its_own_pressure() {
        let out = steps(&[
            Raw::In { eraser: false },
            Raw::Down,
            pose(0.0, 0.0, 0.2),
            Raw::Frame,
            pose(1.0, 0.0, 0.4),
            Raw::Frame,
            pose(2.0, 0.0, 0.9),
            Raw::Frame,
            Raw::Up,
            pose(2.0, 0.0, 0.0),
            Raw::Frame,
        ]);
        let moves: Vec<f32> = out
            .iter()
            .filter(|step| step.action == Action::Moved)
            .map(|step| step.state.pressure)
            .collect();
        assert_eq!(moves, [0.2, 0.4, 0.9, 0.0]);
        assert_eq!(out.last().map(|step| step.action), Some(Action::Released(mouse::Button::Left)));
    }

    #[test]
    fn a_pen_taken_away_with_its_tip_down_lets_go_first() {
        let out = steps(&[
            Raw::In { eraser: false },
            Raw::Down,
            pose(5.0, 5.0, 0.7),
            Raw::Button { code: code::STYLUS, pressed: true },
            Raw::Frame,
            Raw::Out,
            Raw::Frame,
        ]);
        let tail: Vec<Action> = out.iter().skip(3).map(|step| step.action).collect();
        assert_eq!(
            tail,
            [
                Action::Released(mouse::Button::Left),
                Action::Released(mouse::Button::Right),
                Action::Left
            ]
        );
        let last = out.last().expect("a pen that left says so");
        assert_eq!(last.state, PenState::NONE, "a pen away is no pen: a mouse is at full strength");
        assert_eq!(last.at, None);
    }

    #[test]
    fn the_barrel_buttons_are_the_right_and_the_middle() {
        let out = steps(&[
            Raw::In { eraser: false },
            pose(1.0, 1.0, 0.0),
            Raw::Button { code: code::STYLUS, pressed: true },
            Raw::Frame,
            Raw::Button { code: code::STYLUS, pressed: false },
            Raw::Button { code: code::STYLUS2, pressed: true },
            Raw::Frame,
            // The third, which is nothing until it is set to something.
            Raw::Button { code: code::STYLUS3, pressed: true },
            Raw::Frame,
            // And one this has no meaning for at all.
            Raw::Button { code: 0x150, pressed: true },
            Raw::Frame,
        ]);
        let buttons: Vec<Action> =
            out.iter().map(|step| step.action).filter(|action| *action != Action::Moved).collect();
        assert_eq!(
            buttons,
            [
                Action::Pressed(mouse::Button::Right),
                Action::Released(mouse::Button::Right),
                Action::Pressed(mouse::Button::Middle),
            ]
        );
    }

    #[test]
    fn the_eraser_end_is_told_from_the_tip() {
        let out = steps(&[Raw::In { eraser: true }, pose(1.0, 1.0, 0.3), Raw::Frame]);
        assert!(out[0].state.eraser);
        let out = steps(&[Raw::In { eraser: false }, pose(1.0, 1.0, 0.3), Raw::Frame]);
        assert!(!out[0].state.eraser);
    }

    /// A tablet's mouse has a button and no pressure, and must not sculpt at
    /// nothing.
    #[test]
    fn a_tool_with_no_pressure_presses_fully_while_it_is_down() {
        let at = Vec2::new(3.0, 3.0);
        let out = steps(&[
            Raw::In { eraser: false },
            Raw::Pose { at, pressure: None, tilt: None },
            Raw::Frame,
            Raw::Button { code: code::LEFT, pressed: true },
            Raw::Frame,
            Raw::Button { code: code::LEFT, pressed: false },
            Raw::Frame,
        ]);
        assert_eq!(out[0].state.pressure, 0.0, "hovering");
        assert_eq!(out[1].action, Action::Pressed(mouse::Button::Left));
        assert_eq!(out[1].state.pressure, 1.0);
        assert_eq!(out[2].action, Action::Released(mouse::Button::Left));
    }

    #[test]
    fn a_lean_is_a_share_of_the_most_a_pen_leans_and_no_more() {
        let lean = |degrees: f32| {
            let tilt = Some(Vec2::new(degrees.to_radians(), -degrees.to_radians()));
            steps(&[Raw::Pose { at: Vec2::ZERO, pressure: Some(0.1), tilt }, Raw::Frame])[0]
                .state
                .tilt
        };
        assert!((lean(30.0) - Vec2::new(0.5, -0.5)).length() < 1e-5);
        assert_eq!(lean(80.0), Vec2::new(1.0, -1.0));
        assert_eq!(lean(0.0), Vec2::ZERO);
    }

    /// One change of state is all a frame of the protocol holds, so a pen
    /// that came and touched at once is only said to have touched.
    #[test]
    fn a_pen_never_said_to_have_come_is_in_range_once_it_is_somewhere() {
        let out = steps(&[Raw::Down, pose(2.0, 2.0, 0.6), Raw::Frame]);
        assert!(out.iter().all(|step| step.state.in_proximity));
        assert_eq!(out[1].action, Action::Pressed(mouse::Button::Left));
    }

    #[test]
    fn a_place_is_scaled_into_the_interfaces_pixels() {
        assert_eq!(point(Vec2::new(300.0, 150.0), 1.5), iced::Point::new(200.0, 100.0));
        assert_eq!(point(Vec2::new(300.0, 150.0), 0.0), iced::Point::new(300.0, 150.0));
    }

    // The buttons, set to what they do. Issue 222.

    fn routed_steps(routing: Routing, said: &[Raw]) -> Vec<PenInput> {
        let mut translator = Translator::default();
        translator.route(routing);
        let mut out = Vec::new();
        for raw in said {
            translator.take(*raw, &mut out);
        }
        out
    }

    fn actions(out: &[PenInput]) -> Vec<Action> {
        out.iter().map(|step| step.action).filter(|action| *action != Action::Moved).collect()
    }

    #[test]
    fn the_third_button_and_the_tablets_are_what_they_are_set_to() {
        let mut buttons = PenButtons { third: PenAction::Middle, ..PenButtons::default() };
        buttons.pad[1] = PenAction::Run(crate::spacemouse::ButtonAction::Redo);
        let out = routed_steps(
            Routing { buttons, trying: false },
            &[
                Raw::Button { code: code::STYLUS3, pressed: true },
                Raw::Frame,
                Raw::Pad { index: 1, pressed: true },
                Raw::Pad { index: 0, pressed: true },
                Raw::Pad { index: 1, pressed: false },
                Raw::Button { code: code::STYLUS3, pressed: false },
                Raw::Frame,
            ],
        );
        assert_eq!(
            actions(&out),
            [
                Action::Pressed(mouse::Button::Middle),
                Action::Bound(PenButton::Pad(1), true),
                Action::Bound(PenButton::Pad(1), false),
                Action::Released(mouse::Button::Middle),
            ]
        );
    }

    /// A tablet's button past those a setting is kept for is nothing, even
    /// with Preferences up, where it would have no row to light.
    #[test]
    fn a_tablet_button_past_the_most_kept_is_nothing() {
        let index = buttons::PAD_MOST as u32;
        let out = routed_steps(
            Routing { buttons: PenButtons::default(), trying: true },
            &[
                Raw::Pad { index, pressed: true },
                Raw::Pad { index: u32::MAX, pressed: true },
                Raw::Pad { index, pressed: false },
            ],
        );
        assert_eq!(actions(&out), []);
    }

    /// Both barrel buttons set to the right: one press of it, let go when
    /// the second comes up.
    #[test]
    fn two_buttons_that_are_one_mouse_button_press_it_once() {
        let buttons = PenButtons { upper: PenAction::Right, ..PenButtons::default() };
        let out = routed_steps(
            Routing { buttons, trying: false },
            &[
                Raw::Button { code: code::STYLUS, pressed: true },
                Raw::Button { code: code::STYLUS2, pressed: true },
                Raw::Frame,
                Raw::Button { code: code::STYLUS, pressed: false },
                Raw::Frame,
                Raw::Button { code: code::STYLUS2, pressed: false },
                Raw::Frame,
            ],
        );
        assert_eq!(
            actions(&out),
            [Action::Pressed(mouse::Button::Right), Action::Released(mouse::Button::Right)]
        );
    }

    /// The pen taken away lets go of its own buttons, as it lets go of its
    /// tip, and not of the tablet's, which are not on it.
    #[test]
    fn a_pen_that_leaves_lets_go_of_its_buttons_and_not_the_tablets() {
        let routing = Routing { buttons: PenButtons::default(), trying: true };
        let out = routed_steps(
            routing,
            &[
                Raw::In { eraser: false },
                pose(1.0, 1.0, 0.0),
                Raw::Button { code: code::STYLUS2, pressed: true },
                Raw::Frame,
                Raw::Pad { index: 3, pressed: true },
                Raw::Out,
                Raw::Frame,
            ],
        );
        assert_eq!(
            actions(&out),
            [
                Action::Bound(PenButton::Upper, true),
                Action::Bound(PenButton::Pad(3), true),
                Action::Bound(PenButton::Upper, false),
                Action::Left,
            ]
        );
    }

    use proptest::prelude::*;

    /// Something the compositor might say of the buttons, or of the pen
    /// coming and going, or of what they are set to changing between.
    #[derive(Debug, Clone, Copy)]
    enum Said {
        Raw(Raw),
        Route(Routing),
    }

    fn any_action() -> impl Strategy<Value = PenAction> {
        proptest::sample::select(PenAction::ALL.to_vec())
    }

    fn any_routing() -> impl Strategy<Value = Routing> {
        (any_action(), any_action(), any_action(), any_action(), any::<bool>()).prop_map(
            |(lower, upper, third, pad, trying)| {
                let mut buttons = PenButtons { lower, upper, third, ..PenButtons::default() };
                buttons.pad[0] = pad;
                Routing { buttons, trying }
            },
        )
    }

    fn any_said() -> impl Strategy<Value = Said> {
        let code = proptest::sample::select(vec![
            code::STYLUS,
            code::STYLUS2,
            code::STYLUS3,
            code::RIGHT,
            code::MIDDLE,
            0x150,
        ]);
        prop_oneof![
            4 => (code, any::<bool>())
                .prop_map(|(code, pressed)| Said::Raw(Raw::Button { code, pressed })),
            3 => (0u32..3, any::<bool>())
                .prop_map(|(index, pressed)| Said::Raw(Raw::Pad { index, pressed })),
            3 => Just(Said::Raw(Raw::Frame)),
            1 => Just(Said::Raw(Raw::In { eraser: false })),
            1 => Just(Said::Raw(Raw::Out)),
            1 => Just(Said::Raw(Raw::Down)),
            1 => Just(Said::Raw(Raw::Up)),
            1 => any_routing().prop_map(Said::Route),
        ]
    }

    /// Every mouse button pressed is let go, and every button said pressed
    /// is said let go, once each, by the time the pen has left and the
    /// tablet's buttons are up: whatever was said, in whatever order, and
    /// whatever the buttons were set to on the way. A button left down is
    /// an orbit that never ends.
    fn balanced(said: &[Said]) -> Result<(), TestCaseError> {
        let mut translator = Translator::default();
        let mut out = Vec::new();
        let take = |translator: &mut Translator, said: Said, out: &mut Vec<PenInput>| match said {
            Said::Raw(raw) => translator.take(raw, out),
            Said::Route(routing) => translator.route(routing),
        };
        for said in said {
            take(&mut translator, *said, &mut out);
        }
        for raw in [Raw::In { eraser: false }, Raw::Frame, Raw::Out, Raw::Frame] {
            take(&mut translator, Said::Raw(raw), &mut out);
        }
        for index in 0..3 {
            take(&mut translator, Said::Raw(Raw::Pad { index, pressed: false }), &mut out);
        }
        prop_assert!(translator.held.is_empty(), "held at the end: {:?}", translator.held);
        let mut down: Vec<String> = Vec::new();
        for step in &out {
            let (key, pressed) = match step.action {
                Action::Pressed(button) => (format!("{button:?}"), true),
                Action::Released(button) => (format!("{button:?}"), false),
                Action::Bound(button, pressed) => (format!("{button:?}"), pressed),
                Action::Moved | Action::Left => continue,
            };
            if pressed {
                prop_assert!(!down.contains(&key), "{key} pressed twice: {out:?}");
                down.push(key);
            } else {
                prop_assert!(down.contains(&key), "{key} let go and never pressed: {out:?}");
                down.retain(|held| *held != key);
            }
        }
        prop_assert!(down.is_empty(), "left down: {down:?}");
        Ok(())
    }

    proptest! {
        #[test]
        fn every_button_pressed_is_let_go(said in proptest::collection::vec(any_said(), 0..40)) {
            balanced(&said)?;
        }

        /// With Preferences up from the first, no button of the pen's or
        /// the tablet's is a mouse's, whatever it is set to: a right or a
        /// middle press is the only kind that is, and a tablet's mouse is
        /// the only thing that makes one.
        #[test]
        fn with_preferences_up_no_set_button_is_a_mouses(
            routing in any_routing(),
            said in proptest::collection::vec(any_said(), 0..40),
        ) {
            let mut translator = Translator::default();
            translator.route(Routing { trying: true, ..routing });
            let mut out = Vec::new();
            for said in &said {
                if let Said::Raw(raw) = said {
                    // A tablet's mouse is a mouse whatever is up.
                    if matches!(raw, Raw::Button { code: code::RIGHT | code::MIDDLE, .. }) {
                        continue;
                    }
                    translator.take(*raw, &mut out);
                }
            }
            for step in &out {
                prop_assert!(
                    !matches!(
                        step.action,
                        Action::Pressed(mouse::Button::Right | mouse::Button::Middle)
                            | Action::Released(mouse::Button::Right | mouse::Button::Middle)
                    ),
                    "a mouse button with Preferences up: {:?}",
                    step.action
                );
            }
        }
    }

    /// The pen is read every frame in range, a few times a second away,
    /// and not at all where the compositor has no tablet to say of: a
    /// window drawing nothing would otherwise never hear a pen brought to
    /// it (issue 50). A pen with no compositor behind it in this test, so
    /// the whole of it is the decision; the redraws it asks for are
    /// `layer`'s and want a compositor to see.
    #[test]
    fn the_pen_is_watched_by_how_near_it_is() {
        assert_eq!(watch_for(false, true, true), Watch::Not);
        assert_eq!(watch_for(true, false, false), Watch::Slowly);
        assert_eq!(watch_for(true, true, false), Watch::EveryFrame);
        assert_eq!(watch_for(true, false, true), Watch::EveryFrame);
        assert_eq!(watch(), Watch::Not, "a pen with no seat is watched");
        assert!(WATCH <= std::time::Duration::from_millis(100));
    }
}
