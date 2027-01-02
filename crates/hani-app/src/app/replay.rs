// SPDX-License-Identifier: AGPL-3.0-only

//! A stroke kept in a file and played back, for a table of what it cost.
//!
//! The build machine this was written on has no graphics card: it draws on a
//! CPU. So nothing about a frame on real hardware can be measured there, and
//! "it feels slow on my model" cannot be handed over as anything but words.
//! This is how it is handed over. Record the pointer on the machine and the
//! model where it is slow, and the same events can be played back there, or
//! after a change, with no hand on the mouse, and the time read off by
//! phase. See `phases.rs` for the phases.
//!
//! ```text
//! HANI_RECORD=stroke.txt hanisculpt          # sculpt, then quit
//! HANI_REPLAY=stroke.txt hanisculpt          # plays, prints, quits
//! HANI_REPLAY=stroke.txt HANI_REPLAY_PROJECT=big.hani hanisculpt
//! ```
//!
//! **What a recording holds**: the pointer events of the viewport, where the
//! frames fell between them, and at every press of the left button, and of a
//! finger with no other down, the camera, its lens among it, and the brush in
//! hand by its name, its size and its strength. So a stroke is played as it
//! was made whatever *Scale with model* and the speeds of orbit and zoom are
//! where it is played (issue 454).
//! Events a frame are kept as they were, because how many events arrive
//! between two frames is part of what is being measured.
//!
//! **What it does not hold**: the keyboard, the panel, the pen's pressure,
//! or the document. A replay is against the project named beside it, or
//! against the ball the application opens with. A brush with settings of its
//! own that is not on the palette comes back as the brush it goes by.
//!
//! The file is lines of text so that one can be written or trimmed by hand.

use std::io::Write;
use std::path::{Path, PathBuf};
use web_time::Instant;

use glam::Vec3;
use hani_core::BrushKind;
use iced::{Task, Vector};

use super::phases::{self, Frame};
use super::status::Status;
use super::{DragKind, Hani};
use crate::app::{BrushMessage, StudioMessage};
use crate::camera::Lens;
use crate::message::{Message, PointerButton, PointerEvent};

/// The first line of a recording.
const HEADING: &str = "hani-stroke 2";

/// Frames drawn before a replay begins, so that the model it plays on has
/// been meshed, taken in by the renderer and drawn.
const SETTLE_FRAMES: u32 = 90;

/// One line of a recording.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Step {
    /// A frame was drawn here.
    Frame,
    Pointer(Pointed),
    /// The camera at a press.
    Camera {
        target: Vec3,
        distance: f32,
        yaw: f32,
        pitch: f32,
        roll: f32,
        lens: Lens,
    },
    /// The brush in hand at a press.
    Brush {
        radius: f32,
        strength: f32,
        name: String,
    },
}

/// A pointer event, as [`PointerEvent`] with something to compare.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Pointed {
    Moved {
        at: [f32; 2],
        size: [f32; 2],
    },
    Pressed {
        button: PointerButton,
        at: [f32; 2],
        size: [f32; 2],
    },
    Released {
        button: PointerButton,
    },
    Scrolled {
        amount: f32,
        at: [f32; 2],
        size: [f32; 2],
    },
    Modifiers {
        shift: bool,
        control: bool,
        alt: bool,
    },
    /// The pointer out of the window, and in: `app/dropped_drag.rs`.
    Left,
    Entered,
    /// A finger: `app/touch.rs`.
    Touch {
        finger: u64,
        phase: crate::message::TouchPhase,
        at: [f32; 2],
        size: [f32; 2],
    },
}

impl From<PointerEvent> for Pointed {
    fn from(event: PointerEvent) -> Self {
        let pair = |vector: Vector| [vector.x, vector.y];
        match event {
            PointerEvent::Moved { position, size } => {
                Pointed::Moved { at: pair(position), size: pair(size) }
            }
            PointerEvent::Pressed { button, position, size } => {
                Pointed::Pressed { button, at: pair(position), size: pair(size) }
            }
            PointerEvent::Released { button } => Pointed::Released { button },
            PointerEvent::Scrolled { amount, position, size } => {
                Pointed::Scrolled { amount, at: pair(position), size: pair(size) }
            }
            PointerEvent::Modifiers { shift, control, alt } => {
                Pointed::Modifiers { shift, control, alt }
            }
            PointerEvent::Left => Pointed::Left,
            PointerEvent::Entered => Pointed::Entered,
            PointerEvent::Touch { finger, phase, position, size } => {
                Pointed::Touch { finger, phase, at: pair(position), size: pair(size) }
            }
        }
    }
}

impl From<Pointed> for PointerEvent {
    fn from(pointed: Pointed) -> Self {
        let vector = |pair: [f32; 2]| Vector::new(pair[0], pair[1]);
        match pointed {
            Pointed::Moved { at, size } => {
                PointerEvent::Moved { position: vector(at), size: vector(size) }
            }
            Pointed::Pressed { button, at, size } => {
                PointerEvent::Pressed { button, position: vector(at), size: vector(size) }
            }
            Pointed::Released { button } => PointerEvent::Released { button },
            Pointed::Scrolled { amount, at, size } => {
                PointerEvent::Scrolled { amount, position: vector(at), size: vector(size) }
            }
            Pointed::Modifiers { shift, control, alt } => {
                PointerEvent::Modifiers { shift, control, alt }
            }
            Pointed::Left => PointerEvent::Left,
            Pointed::Entered => PointerEvent::Entered,
            Pointed::Touch { finger, phase, at, size } => {
                PointerEvent::Touch { finger, phase, position: vector(at), size: vector(size) }
            }
        }
    }
}

fn button_name(button: PointerButton) -> &'static str {
    match button {
        PointerButton::Left => "left",
        PointerButton::Right => "right",
        PointerButton::Middle => "middle",
    }
}

fn button_named(name: &str) -> Option<PointerButton> {
    match name {
        "left" => Some(PointerButton::Left),
        "right" => Some(PointerButton::Right),
        "middle" => Some(PointerButton::Middle),
        _ => None,
    }
}

impl Step {
    /// The step as one line of a recording.
    fn line(&self) -> String {
        let flag = |on: bool| u8::from(on);
        match self {
            Step::Frame => "frame".to_string(),
            Step::Pointer(Pointed::Moved { at, size }) => {
                format!("move {} {} {} {}", at[0], at[1], size[0], size[1])
            }
            Step::Pointer(Pointed::Pressed { button, at, size }) => format!(
                "press {} {} {} {} {}",
                button_name(*button),
                at[0],
                at[1],
                size[0],
                size[1]
            ),
            Step::Pointer(Pointed::Released { button }) => {
                format!("release {}", button_name(*button))
            }
            Step::Pointer(Pointed::Scrolled { amount, at, size }) => {
                format!("scroll {amount} {} {} {} {}", at[0], at[1], size[0], size[1])
            }
            Step::Pointer(Pointed::Modifiers { shift, control, alt }) => {
                format!("keys {} {} {}", flag(*shift), flag(*control), flag(*alt))
            }
            Step::Pointer(Pointed::Left) => "left".to_string(),
            Step::Pointer(Pointed::Entered) => "entered".to_string(),
            Step::Pointer(Pointed::Touch { finger, phase, at, size }) => format!(
                "touch {finger} {} {} {} {} {}",
                match phase {
                    crate::message::TouchPhase::Down => "down",
                    crate::message::TouchPhase::Moved => "moved",
                    crate::message::TouchPhase::Up => "up",
                },
                at[0],
                at[1],
                size[0],
                size[1]
            ),
            Step::Camera { target, distance, yaw, pitch, roll, lens } => format!(
                "camera {} {} {} {distance} {yaw} {pitch} {roll} {} {}",
                target.x,
                target.y,
                target.z,
                lens.fov_y,
                flag(lens.orthographic)
            ),
            Step::Brush { radius, strength, name } => format!("brush {radius} {strength} {name}"),
        }
    }

    /// Read one line. `None` for a line that is not a step.
    fn parse(line: &str) -> Option<Step> {
        let mut words = line.split_whitespace();
        let word = words.next()?;
        // The numbers that follow, as many as are asked for.
        fn numbers<'a, const N: usize>(
            words: &mut impl Iterator<Item = &'a str>,
        ) -> Option<[f32; N]> {
            let mut read = [0.0f32; N];
            for slot in &mut read {
                *slot = words.next()?.parse().ok().filter(|value: &f32| value.is_finite())?;
            }
            Some(read)
        }
        Some(match word {
            "frame" => Step::Frame,
            "move" => {
                let [x, y, w, h] = numbers(&mut words)?;
                Step::Pointer(Pointed::Moved { at: [x, y], size: [w, h] })
            }
            "press" => {
                let button = button_named(words.next()?)?;
                let [x, y, w, h] = numbers(&mut words)?;
                Step::Pointer(Pointed::Pressed { button, at: [x, y], size: [w, h] })
            }
            "release" => Step::Pointer(Pointed::Released { button: button_named(words.next()?)? }),
            "scroll" => {
                let [amount, x, y, w, h] = numbers(&mut words)?;
                Step::Pointer(Pointed::Scrolled { amount, at: [x, y], size: [w, h] })
            }
            "keys" => {
                let [shift, control, alt] = numbers(&mut words)?;
                Step::Pointer(Pointed::Modifiers {
                    shift: shift != 0.0,
                    control: control != 0.0,
                    alt: alt != 0.0,
                })
            }
            "left" => Step::Pointer(Pointed::Left),
            "entered" => Step::Pointer(Pointed::Entered),
            "touch" => {
                let finger = words.next()?.parse().ok()?;
                let phase = match words.next()? {
                    "down" => crate::message::TouchPhase::Down,
                    "moved" => crate::message::TouchPhase::Moved,
                    "up" => crate::message::TouchPhase::Up,
                    _ => return None,
                };
                let [x, y, w, h] = numbers(&mut words)?;
                Step::Pointer(Pointed::Touch { finger, phase, at: [x, y], size: [w, h] })
            }
            "camera" => {
                let [x, y, z, distance, yaw, pitch, roll, fov_y, orthographic] =
                    numbers(&mut words)?;
                Step::Camera {
                    target: Vec3::new(x, y, z),
                    distance,
                    yaw,
                    pitch,
                    roll,
                    lens: Lens { fov_y, orthographic: orthographic != 0.0 },
                }
            }
            "brush" => {
                let [radius, strength] = numbers(&mut words)?;
                Step::Brush { radius, strength, name: words.collect::<Vec<_>>().join(" ") }
            }
            _ => return None,
        })
    }
}

/// A recording read whole.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Recording {
    pub steps: Vec<Step>,
}

impl Recording {
    /// Read a recording's text. Lines that begin with `#` and empty lines
    /// are passed over; any other line that cannot be read is an error that
    /// says which.
    pub(super) fn parse(text: &str) -> Result<Recording, String> {
        let mut lines = text.lines().enumerate();
        match lines.next() {
            Some((_, first)) if first.trim() == HEADING => {}
            _ => return Err(format!("not a recording: the first line is not \"{HEADING}\"")),
        }
        let mut steps = Vec::new();
        for (index, line) in lines {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let step = Step::parse(line)
                .ok_or_else(|| format!("line {} cannot be read: {line}", index + 1))?;
            steps.push(step);
        }
        Ok(Recording { steps })
    }

    #[cfg(test)]
    pub(super) fn text(&self) -> String {
        let mut text = String::from(HEADING);
        text.push('\n');
        for step in &self.steps {
            text.push_str(&step.line());
            text.push('\n');
        }
        text
    }

    /// One drag of the left button through `points`, `per_frame` moves to a
    /// frame, in a viewport of `size`. For a measurement that needs no hand.
    #[cfg(test)]
    pub(super) fn drag(points: &[[f32; 2]], size: [f32; 2], per_frame: usize) -> Recording {
        let mut steps = Vec::new();
        let Some((first, rest)) = points.split_first() else {
            return Recording::default();
        };
        steps.push(Step::Pointer(Pointed::Moved { at: *first, size }));
        steps.push(Step::Frame);
        steps.push(Step::Pointer(Pointed::Pressed {
            button: PointerButton::Left,
            at: *first,
            size,
        }));
        steps.push(Step::Frame);
        for moves in rest.chunks(per_frame.max(1)) {
            for at in moves {
                steps.push(Step::Pointer(Pointed::Moved { at: *at, size }));
            }
            steps.push(Step::Frame);
        }
        steps.push(Step::Pointer(Pointed::Released { button: PointerButton::Left }));
        steps.push(Step::Frame);
        Recording { steps }
    }
}

/// A recording being written.
#[derive(Debug)]
pub(super) struct Recorder {
    file: std::io::BufWriter<std::fs::File>,
    /// Whether anything has been written since the last frame line, so that
    /// an idle minute is one line and not three thousand.
    since_frame: bool,
}

impl Recorder {
    fn create(path: &Path) -> std::io::Result<Recorder> {
        let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
        writeln!(file, "{HEADING}")?;
        Ok(Recorder { file, since_frame: false })
    }

    fn write(&mut self, step: &Step) {
        if *step == Step::Frame {
            if !self.since_frame {
                return;
            }
            self.since_frame = false;
            // A frame line is where a stroke's worth is safe to lose no more
            // than: the application may be closed at any time.
            let _ = writeln!(self.file, "{}", step.line());
            let _ = self.file.flush();
            return;
        }
        self.since_frame = true;
        let _ = writeln!(self.file, "{}", step.line());
    }
}

/// A recording being played.
#[derive(Debug)]
pub(super) struct Player {
    steps: std::vec::IntoIter<Step>,
    /// Frames still to draw before the first step.
    settle: u32,
    began: Option<Instant>,
    /// Close the application when it is over: a replay asked for at launch.
    then_quit: bool,
}

/// The recorder and the player, either of which may be there.
#[derive(Debug, Default)]
pub(super) struct Replay {
    recorder: Option<Recorder>,
    player: Option<Player>,
    /// The frames of the replay that last ended.
    finished: Vec<Frame>,
}

impl Replay {
    /// Whether a replay is being played.
    pub(super) fn playing(&self) -> bool {
        self.player.is_some()
    }

    /// Whether a stroke is being recorded or played: a replay is played a
    /// frame line a frame, and a recording keeps a line for every frame, as
    /// it did when every refresh was one (`app/redraw.rs`).
    pub(super) fn wants_frames(&self) -> bool {
        self.player.is_some() || self.recorder.is_some()
    }
}

/// The recording to be played, if the environment asks for one.
fn asked_for() -> Option<PathBuf> {
    std::env::var_os("HANI_REPLAY").map(PathBuf::from)
}

/// Whether the environment, `asked`, wants a recording played or made.
///
/// A recording says the size and the strength of the brush at each press and
/// neither its falloff nor its flat middle, so that both are to start from the
/// brushes as the palette has them (issue 588).
pub(super) fn is_asked_for(asked: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    ["HANI_REPLAY", "HANI_RECORD"].into_iter().any(|key| asked(key).is_some())
}

impl Hani {
    /// What the environment asked for at launch. See the module's heading.
    pub(super) fn replay_from_environment(&mut self) {
        let path = |key: &str| std::env::var_os(key).map(PathBuf::from);
        if let Some(log) = path("HANI_PHASE_LOG") {
            match self.phases.log_to(&log) {
                Ok(()) => log::info!("a line a frame of a stroke goes to {}", log.display()),
                Err(why) => log::warn!("no phase log at {}: {why}", log.display()),
            }
        }
        if let Some(to) = path("HANI_RECORD") {
            match Recorder::create(&to) {
                Ok(recorder) => {
                    log::info!("recording the pointer to {}", to.display());
                    self.replay.recorder = Some(recorder);
                }
                Err(why) => log::warn!("no recording at {}: {why}", to.display()),
            }
        }
        if let Some(from) = asked_for() {
            let read = std::fs::read_to_string(&from)
                .map_err(|why| why.to_string())
                .and_then(|text| Recording::parse(&text));
            match read {
                Ok(recording) => {
                    // Nothing is in the way of a replay: not the welcome, and
                    // not a card over the model.
                    self.page = None;
                    if let Some(project) = path("HANI_REPLAY_PROJECT") {
                        self.open_project(&project);
                    }
                    log::info!("replaying {} steps of {}", recording.steps.len(), from.display());
                    self.begin_replay(recording, SETTLE_FRAMES, true);
                }
                Err(why) => log::error!("no replay of {}: {why}", from.display()),
            }
        }
    }

    pub(super) fn begin_replay(&mut self, recording: Recording, settle: u32, then_quit: bool) {
        self.replay.player =
            Some(Player { steps: recording.steps.into_iter(), settle, began: None, then_quit });
    }

    /// Whether `event` is a press that a stroke may come of.
    fn may_begin_a_stroke(&self, event: PointerEvent) -> bool {
        match event {
            PointerEvent::Pressed { button, .. } => button == PointerButton::Left,
            PointerEvent::Touch { phase, .. } => {
                phase == crate::message::TouchPhase::Down && !self.touches.any()
            }
            _ => false,
        }
    }

    /// A pointer event came in: into the recording, if there is one.
    pub(super) fn record_pointer(&mut self, event: PointerEvent) {
        if self.replay.recorder.is_none() {
            return;
        }
        // What a press is made with, so that a replay makes it with the same.
        let before: Vec<Step> = if self.may_begin_a_stroke(event) {
            vec![
                Step::Camera {
                    target: self.camera.target,
                    distance: self.camera.distance,
                    yaw: self.camera.yaw,
                    pitch: self.camera.pitch,
                    roll: self.camera.roll,
                    lens: self.camera.lens(),
                },
                Step::Brush {
                    radius: self.brush.radius,
                    strength: self.brush.strength,
                    name: self.live_brush_name(),
                },
            ]
        } else {
            Vec::new()
        };
        if let Some(recorder) = &mut self.replay.recorder {
            for step in &before {
                recorder.write(step);
            }
            recorder.write(&Step::Pointer(event.into()));
        }
    }

    /// A frame was drawn: into the recording, and the next frame's worth of a
    /// replay out of it. Returns the task that closes the application when a
    /// replay asked for at launch is over.
    pub(super) fn replay_frame(&mut self) -> Task<Message> {
        if let Some(recorder) = &mut self.replay.recorder {
            recorder.write(&Step::Frame);
        }
        let Some(player) = &mut self.replay.player else {
            return Task::none();
        };
        if player.settle > 0 {
            player.settle -= 1;
            return Task::none();
        }
        if player.began.is_none() {
            player.began = Some(Instant::now());
            self.phases.begin_run();
        }
        // Up to the next frame line, or to the end.
        let mut steps = Vec::new();
        let mut over = true;
        if let Some(player) = &mut self.replay.player {
            for step in player.steps.by_ref() {
                if step == Step::Frame {
                    over = false;
                    break;
                }
                steps.push(step);
            }
        }
        for step in steps {
            self.play(step);
        }
        if !over {
            return Task::none();
        }
        // A stroke left down by a recording that was cut short is ended, so
        // that its undo entry is in the table and the document is whole.
        if self.drag.is_some_and(|drag| matches!(drag.kind, DragKind::Sculpt(..))) {
            self.pointer_in(PointerEvent::Released { button: PointerButton::Left });
        }
        // And the replay is not over while a row of stamps is owed any: it
        // is laid a frame's worth to a frame, as it is under a hand, so
        // that each of those frames is in the table and the row is whole
        // before the table is made or the application closed. (Laid all at
        // once here, as it was at first, the row was whole and its last
        // stamps in no frame of the table: a test of the table found it.)
        // See `app/rows.rs`.
        if self.rows_owed() {
            return Task::none();
        }
        let Some(player) = self.replay.player.take() else {
            return Task::none();
        };
        let frames = self.phases.end_run();
        let seconds = player.began.map_or(0.0, |began| began.elapsed().as_secs_f32());
        let report = format!(
            "replay over in {seconds:.2} s on {}\n{}",
            self.shared.adapter_summary(),
            phases::table(&frames)
        );
        log::info!("{report}");
        #[expect(
            clippy::print_stdout,
            reason = "whatever the log's level: it is what the replay was run for"
        )]
        if player.then_quit {
            println!("{report}");
        }
        self.phases.flush();
        self.replay.finished = frames;
        self.status = Status::told("the replay is over: its table is on the terminal");
        if !player.then_quit {
            return Task::none();
        }
        // A replay acts as a user does (it takes up brushes and sizes by
        // their messages), so it leaves by the door a close goes through:
        // what is owed is paid and the settings not yet kept are kept
        // (`app/flush.rs`). Not through `guard`, which would stop to ask
        // about the stroke it played. A save pressed meanwhile is waited
        // for (`app/saving.rs`).
        drop(self.settle_saves());
        self.leave_the_export();
        self.flush_settings().chain(iced::exit())
    }

    /// Do one step of a recording.
    fn play(&mut self, step: Step) {
        match step {
            Step::Frame => {}
            Step::Pointer(pointed) => self.pointer_in(pointed.into()),
            Step::Camera { target, distance, yaw, pitch, roll, lens } => {
                self.flight = None;
                // Before the distance, which a change of angle moves.
                self.camera.set_lens(lens);
                self.camera.target = target;
                self.camera.distance = distance;
                self.camera.yaw = yaw;
                self.camera.pitch = pitch;
                self.camera.roll = roll;
                self.publish_camera();
            }
            Step::Brush { radius, strength, name } => {
                self.take_up_by_name(&name, radius, strength);
            }
        }
    }

    /// Take a brush up by the name the panel's heading gave it, and whether
    /// there is one of that name.
    fn take_up_by_name(&mut self, name: &str, radius: f32, strength: f32) -> bool {
        let on_palette = self
            .studio
            .presets
            .palette()
            .iter()
            .position(|(preset, _)| preset.name.eq_ignore_ascii_case(name));
        let classic =
            BrushKind::ALL.into_iter().find(|kind| kind.label().eq_ignore_ascii_case(name));
        let chosen = match (on_palette, classic) {
            (Some(index), _) => Some(Message::Studio(StudioMessage::PresetChosen(index))),
            (None, Some(kind)) => Some(Message::Brush(BrushMessage::Kind(kind))),
            (None, None) => {
                log::warn!("the recording's brush \"{name}\" is not one of this palette's");
                None
            }
        };
        let known = chosen.is_some();
        for message in chosen.into_iter().chain([
            Message::Brush(BrushMessage::Radius(radius)),
            Message::Brush(BrushMessage::Strength(strength)),
        ]) {
            drop(self.update(message));
        }
        known
    }

    /// Play a recording to its end with no window, a frame tick at each of
    /// its frame lines, and return what each frame cost. For tests and for
    /// measuring on a machine with nothing to draw on.
    #[cfg(test)]
    pub(super) fn replay_now(&mut self, recording: Recording) -> Vec<Frame> {
        self.begin_replay(recording, 0, false);
        while self.replay.playing() {
            drop(self.update(Message::Frame));
        }
        std::mem::take(&mut self.replay.finished)
    }
}

#[cfg(test)]
mod tests {
    use super::super::phases::Phase;
    use super::*;
    use crate::app::{
        AddMessage, LayersMessage, NavigationMessage, PaintingMessage, ViewMessage,
        WorkspaceMessage,
    };
    use crate::tablet::Tablet;
    use hani_core::testing::tally;

    const SIZE: [f32; 2] = [800.0, 600.0];

    fn app() -> Hani {
        Hani::with_tablet(Tablet::inert())
    }

    /// A ring of points about the middle of the viewport, over the ball.
    fn ring(points: usize, radius: f32) -> Vec<[f32; 2]> {
        (0..=points)
            .map(|index| {
                let turn = index as f32 / points as f32 * std::f32::consts::TAU;
                [SIZE[0] / 2.0 + radius * turn.cos(), SIZE[1] / 2.0 + radius * turn.sin()]
            })
            .collect()
    }

    #[test]
    fn a_recording_reads_back_as_it_was_written() {
        let recording = Recording {
            steps: vec![
                Step::Camera {
                    target: Vec3::new(1.5, -2.25, 0.125),
                    distance: 80.0,
                    yaw: 0.5,
                    pitch: -0.25,
                    roll: 0.0,
                    lens: Lens::of_degrees(30.0).orthographic(true),
                },
                Step::Brush { radius: 3.5, strength: 0.25, name: "CLAY STRIPS".to_string() },
                Step::Pointer(Pointed::Modifiers { shift: true, control: false, alt: true }),
                Step::Pointer(Pointed::Pressed {
                    button: PointerButton::Left,
                    at: [400.5, 300.25],
                    size: SIZE,
                }),
                Step::Frame,
                Step::Pointer(Pointed::Moved { at: [410.0, 300.0], size: SIZE }),
                Step::Pointer(Pointed::Scrolled { amount: -1.5, at: [1.0, 2.0], size: SIZE }),
                Step::Frame,
                Step::Pointer(Pointed::Left),
                Step::Pointer(Pointed::Entered),
                Step::Pointer(Pointed::Released { button: PointerButton::Left }),
            ],
        };
        assert_eq!(Recording::parse(&recording.text()), Ok(recording));
    }

    #[test]
    fn a_line_that_cannot_be_read_is_named() {
        let text = format!("{HEADING}\n# a note\n\nmove 1 2 800 600\nmove 1 two 800 600\n");
        let why = Recording::parse(&text).expect_err("a word where a number goes");
        assert!(why.contains("line 5"), "{why}");
        assert!(Recording::parse("move 1 2 3 4\n").is_err(), "no heading and it was read");
    }

    /// The pointer is recorded as it comes in, with the camera and the brush
    /// at the press, and a run of idle frames is one line.
    #[test]
    fn what_is_recorded_is_what_came_in() {
        let directory = hani_core::testing::Scratch::new("replay");
        let path = directory.join("stroke.txt");
        let played = Recording::drag(&ring(12, 40.0), SIZE, 3);

        let mut app = app();
        app.replay.recorder = Some(Recorder::create(&path).unwrap());
        for _ in 0..5 {
            drop(app.update(Message::Frame));
        }
        for step in &played.steps {
            match step {
                Step::Frame => drop(app.update(Message::Frame)),
                Step::Pointer(pointed) => drop(app.update(Message::Pointer((*pointed).into()))),
                _ => unreachable!("a drag is pointer events and frames"),
            }
        }
        app.replay.recorder = None;

        let kept = Recording::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let pointer_and_frames: Vec<Step> = kept
            .steps
            .iter()
            .filter(|step| matches!(step, Step::Frame | Step::Pointer(_)))
            .cloned()
            .collect();
        assert_eq!(pointer_and_frames, played.steps, "the idle frames at the start were kept");
        let press = kept
            .steps
            .iter()
            .position(|step| matches!(step, Step::Pointer(Pointed::Pressed { .. })))
            .expect("a press");
        assert!(matches!(kept.steps[press - 2], Step::Camera { .. }), "{:?}", kept.steps);
        assert!(
            matches!(&kept.steps[press - 1], Step::Brush { name, .. } if name == "DRAW"),
            "{:?}",
            kept.steps
        );
    }

    /// Strokes recorded with *Scale with model* on, after the first of which
    /// the model is measured larger than before it, with the view zoomed
    /// between them, by the mouse and by a finger: played with it off and at
    /// another speed of zoom, they leave the same field.
    #[test]
    fn a_replay_does_not_go_by_the_settings_of_where_it_is_played() {
        use crate::message::TouchPhase;
        let size = SIZE;
        let points = [[400.0, 300.0], [412.0, 300.0], [430.0, 306.0], [448.0, 312.0]];
        let by_mouse = || {
            let mut steps = Recording::drag(&points, size, 1).steps;
            steps.push(Step::Pointer(Pointed::Scrolled { amount: 2.0, at: points[0], size }));
            steps.push(Step::Frame);
            steps
        };
        let touch = |finger, phase, at| Step::Pointer(Pointed::Touch { finger, phase, at, size });
        let by_finger = || {
            let mut steps = vec![touch(1, TouchPhase::Down, points[0])];
            steps.extend(points[1..].iter().map(|at| touch(1, TouchPhase::Moved, *at)));
            steps.extend([touch(1, TouchPhase::Up, points[3]), Step::Frame]);
            // Two fingers drawn apart.
            steps.extend([
                touch(1, TouchPhase::Down, [380.0, 300.0]),
                touch(2, TouchPhase::Down, [420.0, 300.0]),
                touch(2, TouchPhase::Moved, [470.0, 300.0]),
                touch(2, TouchPhase::Up, [470.0, 300.0]),
                touch(1, TouchPhase::Up, [380.0, 300.0]),
                Step::Frame,
            ]);
            steps
        };
        // A finger is put down on a clear screen twice in a round, for the
        // stroke and for the first of the two.
        for (hand, once, presses) in [("mouse", by_mouse(), 1), ("finger", by_finger(), 2)] {
            let directory = hani_core::testing::Scratch::new("replay-settings");
            let path = directory.join("strokes.txt");
            let mut made = app();
            for message in [
                Message::Brush(BrushMessage::DynamicRadius(true)),
                Message::Navigation(NavigationMessage::ZoomSpeed(2.0)),
                Message::Brush(BrushMessage::Radius(9.0)),
                Message::Brush(BrushMessage::Strength(1.0)),
            ] {
                drop(made.update(message));
            }
            // The bounds are whole bricks, which so few stamps do not add to.
            made.model_radius = 40.0;
            made.replay.recorder = Some(Recorder::create(&path).unwrap());
            let mut sizes = Vec::new();
            for step in once.iter().chain(&once).chain(&once) {
                match step {
                    Step::Frame => drop(made.update(Message::Frame)),
                    Step::Pointer(pointed) => {
                        drop(made.update(Message::Pointer((*pointed).into())));
                    }
                    _ => unreachable!("strokes are pointer events and frames"),
                }
                sizes.push(made.brush.radius);
            }
            made.replay.recorder = None;
            let (first, last) = (sizes[0], made.brush.radius);
            assert!(
                last > first * 1.01,
                "{hand}: the size did not go with the model, {first} to {last}"
            );

            let recording = Recording::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let views = recording.steps.iter().filter(|step| matches!(step, Step::Camera { .. }));
            assert_eq!(views.count(), 3 * presses, "{hand}: a view for each press, and no other");
            let mut played = app();
            drop(played.replay_now(recording));
            let (differing, near) = fields_differ(&made, &played);
            assert!(near > 1000, "{hand}: the points compared miss the surface");
            assert_eq!(differing, 0, "{hand}: a replay left a different field");
        }
    }

    /// A replay does to the document what the hand did: the same field, to
    /// the bit, from the same events.
    #[test]
    fn a_replay_does_what_the_hand_did() {
        let recording = Recording::drag(&ring(24, 60.0), SIZE, 2);

        let mut by_hand = app();
        for step in &recording.steps {
            match step {
                Step::Frame => drop(by_hand.update(Message::Frame)),
                Step::Pointer(pointed) => by_hand.on_pointer((*pointed).into()),
                _ => unreachable!(),
            }
        }

        let mut replayed = app();
        let frames = replayed.replay_now(recording.clone());
        let (one, other) = (by_hand.doc.active_volume(), replayed.doc.active_volume());
        let mut differing = 0;
        let mut carved = 0;
        for index in 0..60 * 60 * 60 {
            let cell = glam::IVec3::new(index % 60, index / 60 % 60, index / 3600);
            let point = (cell.as_vec3() - 30.0) * 0.8;
            let (a, b) = (one.sample_world(point), other.sample_world(point));
            differing += usize::from(a.to_bits() != b.to_bits());
            carved += usize::from(a.abs() < 2.5);
        }
        assert!(carved > 1000, "the points compared miss the surface: {carved} are near it");
        assert_eq!(differing, 0, "a replayed stroke left a different field");
        assert!(replayed.history.stats().undo_entries > 0, "the replay carved nothing");

        // One frame for each frame line, and the time is where it was spent.
        let lines = recording.steps.iter().filter(|step| **step == Step::Frame).count();
        assert_eq!(frames.len(), lines, "a frame for each frame line");
        let down = frames.iter().filter(|frame| frame.stroke).count();
        assert!(down >= 12, "only {down} frames had a stroke down");
        let total = |phase: Phase| frames.iter().map(|frame| frame.of(phase)).sum::<f32>();
        for phase in [Phase::Pick, Phase::Edit, Phase::Remesh, Phase::Overlay, Phase::Finish] {
            assert!(total(phase) > 0.0, "nothing was timed as {}", phase.label());
        }
        let stamps: u32 = frames.iter().map(|frame| frame.stamps).sum();
        let meshed: u32 = frames.iter().map(|frame| frame.meshed).sum();
        assert!(stamps > 20 && meshed > 20, "{stamps} stamps and {meshed} bricks meshed");
    }

    /// How many points of a grid through the ball two applications hold
    /// different values at, and how many of those points are near a surface.
    fn fields_differ(one: &Hani, other: &Hani) -> (usize, usize) {
        let (differing, near, _) = fields_compared(one, other);
        (differing, near)
    }

    /// The same, and the most that they differ by, in millimetres.
    fn fields_compared(one: &Hani, other: &Hani) -> (usize, usize, f32) {
        let (one, other) = (one.doc.active_volume(), other.doc.active_volume());
        let (mut differing, mut near, mut most) = (0, 0, 0.0_f32);
        for index in 0..60 * 60 * 60 {
            let cell = glam::IVec3::new(index % 60, index / 60 % 60, index / 3600);
            let point = (cell.as_vec3() - 30.0) * 0.8;
            let (a, b) = (one.sample_world(point), other.sample_world(point));
            differing += usize::from(a.to_bits() != b.to_bits());
            near += usize::from(a.abs() < 2.5);
            most = most.max((a - b).abs());
        }
        (differing, near, most)
    }

    /// Moves that arrive between two frames are handled together: the field
    /// is what one move a frame leaves, to the bit, with the same stamps, and
    /// the bricks are meshed once for the lot.
    #[test]
    fn moves_between_two_frames_are_handled_together() {
        let points = ring(96, 70.0);
        let mut one_a_frame = app();
        let slow = one_a_frame.replay_now(Recording::drag(&points, SIZE, 1));
        let mut twelve_a_frame = app();
        let fast = twelve_a_frame.replay_now(Recording::drag(&points, SIZE, 12));

        let (differing, near) = fields_differ(&one_a_frame, &twelve_a_frame);
        assert!(near > 1000, "the points compared miss the surface");
        assert_eq!(differing, 0, "moves handled together left a different field");
        let sum = |frames: &[Frame], of: fn(&Frame) -> u32| frames.iter().map(of).sum::<u32>();
        assert_eq!(sum(&slow, |frame| frame.stamps), sum(&fast, |frame| frame.stamps));
        assert_eq!(sum(&slow, |frame| frame.events), sum(&fast, |frame| frame.events));
        let (slow_meshed, fast_meshed) =
            (sum(&slow, |frame| frame.meshed), sum(&fast, |frame| frame.meshed));
        assert!(
            fast_meshed * 2 < slow_meshed,
            "{fast_meshed} bricks meshed for twelve moves a frame, {slow_meshed} for one"
        );
        assert_eq!(
            one_a_frame.history.stats().undo_entries,
            twelve_a_frame.history.stats().undo_entries,
            "a stroke is one undo entry however its moves arrive"
        );
    }

    /// A Move lays its whole drag anew at each move, so of the moves of one
    /// frame only the last is laid, and any that uses its lock up, from which
    /// the next is taken. What it leaves is what a move a frame does, but for
    /// rounding: the warp that stands was laid from another one's.
    #[test]
    fn a_move_lays_the_last_drag_of_a_frame() {
        // Out and round, in steps far under what a lock can be dragged.
        let points: Vec<_> = (0..=48)
            .map(|step| (step as f32, (step as f32 * 0.13).sin()))
            .map(|(step, across)| [SIZE[0] / 2.0 + step * 1.5, SIZE[1] / 2.0 + across * 30.0])
            .collect();
        let dragged = |per_frame| {
            let mut app = app();
            drop(app.update(Message::Brush(BrushMessage::Kind(BrushKind::Move))));
            drop(app.update(Message::Brush(BrushMessage::Radius(6.0))));
            let frames = app.replay_now(Recording::drag(&points, SIZE, per_frame));
            (app, frames.iter().map(|frame| frame.stamps).sum::<u32>())
        };
        let (one_a_frame, each) = dragged(1);
        let (four_a_frame, fewer) = dragged(4);
        let (differing, near, most) = fields_compared(&one_a_frame, &four_a_frame);
        assert!(near > 1000, "the points compared miss the surface");
        // 332 of the 11087 points near the surface differ, by up to 0.00002 mm
        // (measured, 2026-12-30), on a lattice of 0.25.
        assert!(most < 1.0e-4, "{differing} points differ, by up to {most} mm");
        assert!(fewer * 2 < each, "{fewer} drags laid for four moves a frame, {each} for one");
        let (untouched, _) = fields_differ(&one_a_frame, &app());
        assert!(untouched > 100, "the drag moved nothing");
        assert_eq!(four_a_frame.history.stats().undo_entries, 1);
    }

    /// A drag left to a later move of its frame is laid at the frame's end
    /// when no later one is taken, and at the stroke's when that is first.
    #[test]
    fn a_drag_left_to_a_later_move_is_not_lost() {
        let on = |x: f32| PointerEvent::from(Pointed::Moved { at: [x, 300.0], size: SIZE });
        let button = PointerButton::Left;
        let moved = |left: bool| {
            let mut app = app();
            drop(app.update(Message::Brush(BrushMessage::Kind(BrushKind::Move))));
            drop(app.update(Message::Brush(BrushMessage::Radius(6.0))));
            app.on_pointer(on(400.0));
            app.on_pointer(Pointed::Pressed { button, at: [400.0, 300.0], size: SIZE }.into());
            app.batching = left;
            app.on_pointer(on(412.0));
            app.batching = false;
            app
        };
        let laid = moved(false);
        assert!(fields_differ(&laid, &app()).0 > 100, "the drag moved nothing");
        let mut left = moved(true);
        assert!(fields_differ(&left, &laid).0 > 100, "the fixture: it was laid at once");
        left.end_the_frame();
        assert_eq!(fields_differ(&left, &laid).0, 0, "the frame's end lost a drag");
        let mut left = moved(true);
        left.on_pointer(PointerEvent::Released { button });
        assert_eq!(fields_differ(&left, &laid).0, 0, "the stroke's end lost a drag");
    }

    /// Moves that are waiting for a frame come before whatever arrives
    /// next: a release with no frame since the press ends the stroke those
    /// moves drew, and does not lose them.
    #[test]
    fn a_release_handles_the_moves_before_it() {
        let recording = Recording::drag(&ring(24, 60.0), SIZE, 1);
        let mut with_frames = app();
        let _ = with_frames.replay_now(recording.clone());

        let mut without = app();
        for step in &recording.steps {
            if let Step::Pointer(pointed) = step {
                drop(without.update(Message::Pointer((*pointed).into())));
            }
        }
        assert!(without.moves.is_empty(), "moves were left waiting after the release");
        let (differing, _) = fields_differ(&with_frames, &without);
        assert_eq!(differing, 0, "a stroke with no frame in it lost its moves");
        assert_eq!(without.history.stats().undo_entries, with_frames.history.stats().undo_entries);
    }

    /// The camera and the brush of a recording are taken up before its press.
    #[test]
    fn a_replay_takes_up_the_camera_and_the_brush() {
        let lens = Lens::of_degrees(30.0).orthographic(true);
        let mut recording = Recording::drag(&ring(4, 30.0), SIZE, 1);
        let press = recording
            .steps
            .iter()
            .position(|step| matches!(step, Step::Pointer(Pointed::Pressed { .. })))
            .unwrap();
        recording.steps.splice(
            press..press,
            [
                Step::Camera {
                    target: Vec3::ZERO,
                    distance: 70.0,
                    yaw: 0.75,
                    pitch: 0.25,
                    roll: 0.0,
                    lens,
                },
                Step::Brush { radius: 4.5, strength: 0.25, name: "INFLATE".to_string() },
            ],
        );
        let mut app = app();
        let _ = app.replay_now(recording);
        assert_eq!(app.camera.yaw, 0.75);
        assert_eq!(app.camera.distance, 70.0);
        assert_eq!(app.camera.lens(), lens);
        assert_eq!(app.brush.kind, BrushKind::Inflate);
        assert_eq!(app.brush.radius, 4.5);
        assert_eq!(app.brush.strength, 0.25);
    }

    /// What setting a shape down by a drag costs, with a move to a frame and
    /// with eight. Printed, not asserted.
    ///
    /// ```text
    /// cargo test --release -p hani-app -- --ignored --nocapture what_setting_a_shape_down_costs
    /// ```
    #[test]
    #[ignore = "a measurement, not a test"]
    fn what_setting_a_shape_down_costs() {
        use super::super::adding::Insert;
        let points: Vec<[f32; 2]> = (0..=48)
            .map(|step| [SIZE[0] / 2.0 + step as f32 * 2.5, SIZE[1] / 2.0 + step as f32 * 0.5])
            .collect();
        for per_frame in [1, 8] {
            let mut app = app();
            crate::app::test_support::resampled_to(&mut app, super::super::VOXEL_SIZE_MM / 2.0);
            let ball = Insert::Shape(hani_core::solid::Form::Ball);
            drop(app.update(Message::Add(AddMessage::Chosen(Some(ball)))));
            drop(app.update(Message::Frame));
            let frames = app.replay_now(Recording::drag(&points, SIZE, per_frame));
            println!(
                "\n== a ball set down by a drag of 48 moves, {per_frame} to a frame ==\n{}",
                phases::table(&frames)
            );
        }
    }

    /// What a stroke costs by phase, on a model of a size worth asking
    /// about. Printed, not asserted: run it before and after a change.
    ///
    /// ```text
    /// cargo test --release -p hani-app -- --ignored --nocapture what_a_stroke_costs
    /// ```
    ///
    /// No window and no graphics card are involved, so the upload and encode
    /// rows are empty: those want a replay in the running application.
    #[test]
    #[ignore = "a measurement, not a test"]
    fn what_a_stroke_costs() {
        for (label, voxel, radius, per_frame) in [
            ("the ball it opens with, 3 mm brush", super::super::VOXEL_SIZE_MM, 3.0, 2),
            ("four times the voxels across, 3 mm brush", super::super::VOXEL_SIZE_MM / 4.0, 3.0, 2),
            (
                "four times the voxels across, 3 mm, 8 events a frame",
                super::super::VOXEL_SIZE_MM / 4.0,
                3.0,
                8,
            ),
            ("four times the voxels across, 8 mm brush", super::super::VOXEL_SIZE_MM / 4.0, 8.0, 2),
        ] {
            // Draw, which this has always measured, and Smooth, which reaches
            // further than its neighbours (`hani_core::brush::reach`), each
            // with Creases off and on, whose shading is meshed with the rest
            // and reaches a voxel further (`hani_core::mesh::MESH_REACH`); and
            // Draw over a partial mask, which reads a mask byte a voxel, with
            // Creases off alone, as it is there to watch the mask's cost; and
            // Move, which carries the mask and the paint with the field, over
            // each of the two (issue 503). The ball is not painted.
            for (kind, masked, creases) in [
                (hani_core::BrushKind::Draw, false, false),
                (hani_core::BrushKind::Draw, false, true),
                (hani_core::BrushKind::Smooth, false, false),
                (hani_core::BrushKind::Smooth, false, true),
                (hani_core::BrushKind::Draw, true, false),
                (hani_core::BrushKind::Move, false, false),
                (hani_core::BrushKind::Move, true, false),
            ] {
                let mut app = app();
                if voxel != super::super::VOXEL_SIZE_MM {
                    crate::app::test_support::resampled_to(&mut app, voxel);
                }
                if creases != app.show_cavity {
                    drop(app.update(Message::View(ViewMessage::CavityToggled)));
                }
                drop(app.update(Message::Brush(BrushMessage::Kind(kind))));
                drop(app.update(Message::Brush(BrushMessage::Radius(radius))));
                drop(app.update(Message::Brush(BrushMessage::Strength(0.5))));
                if masked {
                    feather_a_mask(app.doc.active_volume_mut());
                }
                drop(app.update(Message::Frame));
                let stats = app.doc.totals();
                let frames = app.replay_now(Recording::drag(&ring(240, 120.0), SIZE, per_frame));
                let over = if masked { " over a partial mask" } else { "" };
                // Named only when on, so that every row measured before
                // Creases had rows of its own keeps its name.
                let shading = if creases { ", creases on" } else { "" };
                println!(
                    "\n== {kind}{over}, {label}{shading}: {} dense bricks, voxel {voxel} mm ==\n{}",
                    stats.dense_bricks,
                    phases::table(&frames)
                );
            }
        }
    }

    /// A mask over every brick of `volume` that is partial everywhere and
    /// changes smoothly, as `paint_a_mask` of the core's budget bench lays
    /// it: no brick of it is uniform, so a stroke reads a byte a voxel, and
    /// none is wholly protected, so no brick is skipped.
    fn feather_a_mask(volume: &mut hani_core::Volume) {
        let voxel = volume.voxel_size();
        let coords: Vec<_> = volume.brick_coords().collect();
        // In a stroke, whose end adds the mask up: outside one the mask's card
        // would read all of it at every event.
        volume.begin_stroke();
        for coord in coords {
            volume.edit_mask(coord.origin(), coord.max_voxel(), |cell, _, _| {
                let across = (cell.as_vec3() * voxel).dot(Vec3::ONE) * 0.02;
                ((0.5 + 0.45 * across.sin()) * f32::from(u8::MAX)) as u8
            });
        }
        volume.end_stroke();
    }

    /// One frame of a stroke played a step at a time, with what the engine's
    /// clock says of it.
    struct Costed {
        frame: Frame,
        /// From the frame before to the end of this one's tick: its moves
        /// and the tick, whole.
        whole_ms: f32,
        spent: tally::Spent,
    }

    /// Play `recording` as the application takes it, a message a step, and
    /// keep what each frame cost by its parts. `replay_now`, with the
    /// engine's clock ([`tally::clock`]) read at every frame.
    fn costed(app: &mut Hani, recording: &Recording) -> Vec<Costed> {
        // As the application has it for its window: a row is laid a
        // frame's worth to a frame. See `app/rows.rs`.
        app.studio.rows.budget = Some(super::super::rows::A_FRAMES_WORTH);
        let mut frames = Vec::new();
        tally::clock(true);
        let mut began = Instant::now();
        let mut frame = |app: &mut Hani| {
            drop(app.update(Message::Frame));
            frames.push(Costed {
                frame: app.phases.last(),
                whole_ms: began.elapsed().as_secs_f32() * 1000.0,
                spent: tally::spent(),
            });
            began = Instant::now();
        };
        for step in &recording.steps {
            match step {
                Step::Pointer(pointed) => drop(app.update(Message::Pointer((*pointed).into()))),
                Step::Frame => frame(app),
                _ => unreachable!("a drag is pointer events and frames"),
            }
        }
        // And the frames after the release that lay what a row still owes.
        while app.rows_owed() {
            frame(app);
        }
        tally::clock(false);
        frames
    }

    /// A table of a costed stroke: by part, over the frames that laid a
    /// stamp, the total, the middle, the ninety-fifth in a hundred and the
    /// worst; then the longest frame of all.
    fn costed_table(frames: &[Costed]) -> String {
        fn ms(time: std::time::Duration) -> f32 {
            time.as_secs_f32() * 1000.0
        }
        fn visiting(costed: &Costed) -> f32 {
            ms(costed.spent.visiting.iter().sum())
        }
        fn parts(costed: &Costed) -> f32 {
            ms(costed.spent.all().saturating_sub(costed.spent.meshing))
        }
        type Part = fn(&Costed) -> f32;
        let rows: [(&str, Part); 11] = [
            ("pick", |costed| costed.frame.of(Phase::Pick)),
            // Carried by the edit, or put together for the picture.
            ("all on paint", |costed| ms(costed.spent.visiting[tally::Grid::Paint as usize])),
            ("planning", |costed| ms(costed.spent.planning)),
            ("copying", |costed| ms(costed.spent.copying)),
            ("visiting", visiting),
            ("scanning", |costed| ms(costed.spent.scanning)),
            ("marking", |costed| ms(costed.spent.marking)),
            ("edit, the rest", |costed| (costed.frame.of(Phase::Edit) - parts(costed)).max(0.0)),
            ("remesh", |costed| costed.frame.of(Phase::Remesh)),
            ("finish", |costed| costed.frame.of(Phase::Finish)),
            ("frame, whole", |costed| costed.whole_ms),
        ];
        let down = frames.iter().filter(|costed| costed.frame.stroke).count();
        let laid: Vec<&Costed> = frames.iter().filter(|costed| costed.frame.stamps > 0).collect();
        let stamps: u32 = laid.iter().map(|costed| costed.frame.stamps).sum();
        let most = laid.iter().map(|costed| costed.frame.stamps).max().unwrap_or(0);
        let mut text = format!(
            "{down} frames with the stroke down, {} of them laid stamps: {stamps} stamps, the \
             most in a frame {most}\n",
            laid.len()
        );
        text.push_str(&format!(
            "{:<16}{:>11}{:>10}{:>10}{:>10}\n",
            "part", "total ms", "median", "95th", "worst"
        ));
        for (label, of) in rows {
            let mut values: Vec<f32> = laid.iter().map(|costed| of(costed)).collect();
            if values.is_empty() {
                continue;
            }
            values.sort_by(f32::total_cmp);
            let at = |part: f32| values[((values.len() - 1) as f32 * part).round() as usize];
            text.push_str(&format!(
                "{label:<16}{:>11.1}{:>10.3}{:>10.3}{:>10.3}\n",
                values.iter().sum::<f32>(),
                at(0.5),
                at(0.95),
                values[values.len() - 1]
            ));
        }
        if let Some(longest) =
            frames.iter().max_by(|one, other| one.whole_ms.total_cmp(&other.whole_ms))
        {
            text.push_str(&format!(
                "the longest frame: {:.1} ms, with {} stamps laid in it\n",
                longest.whole_ms, longest.frame.stamps
            ));
        }
        let finish = frames.iter().map(|costed| costed.frame.of(Phase::Finish)).sum::<f32>();
        text.push_str(&format!("the stroke's end, its undo entry: {finish:.1} ms\n"));
        // What "nothing is shown" is: a stamp laid in a frame that meshed
        // nothing is not on the screen after it.
        let unmeshed = laid.iter().filter(|costed| costed.frame.meshed == 0).count();
        let after = frames
            .iter()
            .rev()
            .take_while(|costed| costed.frame.events == 0)
            .filter(|costed| costed.frame.stamps > 0)
            .count();
        text.push_str(&format!(
            "frames that laid stamps and meshed none of them: {unmeshed}; frames that laid \
             stamps after the release: {after}\n"
        ));
        text
    }

    /// The brushes of a list such as "Clay strips:12,Inflate:8.5", each a name
    /// that `take_up_by_name` knows and a radius in millimetres.
    fn sized_brushes(list: &str) -> Vec<(&str, f32)> {
        let brushes = list.split(',').map(|brush| {
            let (name, radius) = brush.rsplit_once(':').expect("a name, a colon and a radius");
            (name.trim(), radius.trim().parse().expect("a radius in millimetres"))
        });
        brushes.collect()
    }

    /// What sculpting on a painted model costs, beside the same model with
    /// less of its paint, and beside a plain ball of its voxel size: a frame
    /// of the stroke by its parts, and the frames after it until every film
    /// is right again. Printed, not asserted.
    ///
    /// ```text
    /// HANI_COST_PROJECT=model.hani \
    ///   cargo test --release -p hani-app -- --ignored --nocapture what_a_stroke_on_paint_costs
    /// ```
    ///
    /// The project is read and never written. With none named it is a figure
    /// of 75 mm at 0.25 mm a voxel under a coat, two washes and a glaze.
    /// `HANI_COST_BRUSHES="Clay strips:12,Inflate:12"` has it done with those
    /// brushes of the palette or the panel, each at its radius in millimetres,
    /// in place of Draw and Smooth at 3: what a large brush costs is another
    /// thing (issue 935).
    #[test]
    #[ignore = "a measurement, not a test"]
    fn what_a_stroke_on_paint_costs() {
        use hani_core::paint::ball::set_relief_in_background;
        use hani_core::paint::layers::Blend;
        let path = std::env::var_os("HANI_COST_PROJECT");
        let opened = || {
            let mut app = app();
            drop(app.update(Message::Painting(PaintingMessage::PoolingReach(2.9))));
            let Some(path) = &path else {
                let figure = hani_core::testing::painted_figure(75.0, 0.25);
                crate::app::test_support::with_field(&mut app, figure);
                // Drawn once, as a project that was opened is.
                app.remesh_dirty();
                return app;
            };
            app.open_project(std::path::Path::new(path));
            assert!(app.status.starts_with("opened"), "{}", app.status);
            app
        };
        let hide = |app: &mut Hani, films_alone: bool| {
            let stack = app.doc.active_volume().layer_stack();
            let shown: Vec<usize> = (0..stack.len())
                .filter(|at| stack[*at].0.visible)
                .filter(|at| {
                    !films_alone
                        || matches!(
                            stack[*at].0.blend,
                            Blend::Wash | Blend::Glaze | Blend::Contrast
                        )
                })
                .collect();
            for at in shown {
                drop(app.update(Message::Layers(LayersMessage::Shown(at))));
            }
        };
        set_relief_in_background(true);
        let brushes = std::env::var("HANI_COST_BRUSHES");
        for (name, radius) in sized_brushes(brushes.as_deref().unwrap_or("Draw:3,Smooth:3")) {
            for what in ["as it is", "its films hidden", "its paint gone", "a plain ball"] {
                let mut app = opened();
                match what {
                    "its films hidden" => hide(&mut app, true),
                    "its paint gone" => {
                        let volume = app.doc.active_volume_mut();
                        volume.flatten_layers().expect("layers enough");
                        *volume.paint_mut() = Default::default();
                        app.doc.mark_everything_dirty();
                    }
                    "a plain ball" => {
                        let voxel = app.doc.active_volume().voxel_size();
                        app = self::app();
                        if voxel != super::super::VOXEL_SIZE_MM {
                            crate::app::test_support::resampled_to(&mut app, voxel);
                        }
                    }
                    _ => {}
                }
                // A project comes back in the workspace and the view it was
                // saved in.
                let sculpt = crate::app::Workspace::Sculpt;
                drop(app.update(Message::Workspace(WorkspaceMessage::Chosen(sculpt))));
                drop(app.update(Message::View(ViewMessage::FramedOnActive)));
                assert!(app.take_up_by_name(name, radius, 0.5), "no brush is called {name}");
                let settle = |app: &mut Hani| {
                    let mut frames = Vec::new();
                    loop {
                        let began = Instant::now();
                        drop(app.update(Message::Frame));
                        frames.push(began.elapsed().as_secs_f32() * 1000.0);
                        let volume = app.doc.active_volume();
                        if !volume.relief_busy() && !volume.films_wait_for_relief() {
                            return frames;
                        }
                        let frame = std::time::Duration::from_micros(16_667);
                        std::thread::sleep(frame.saturating_sub(began.elapsed()));
                    }
                };
                settle(&mut app);
                let stats = app.doc.totals();
                let frames = costed(&mut app, &Recording::drag(&ring(240, 90.0), SIZE, 2));
                let meshed: u32 = frames.iter().map(|costed| costed.frame.meshed).sum();
                assert!(meshed > 0, "the stroke missed the model");
                let mut after = settle(&mut app);
                println!(
                    "\n== {name}, {radius} mm, {what}: {} dense bricks, {meshed} meshed ==\n{}",
                    stats.dense_bricks,
                    costed_table(&frames)
                );
                after.sort_by(f32::total_cmp);
                println!(
                    "after it: {} frames until all is right, median {:.1} ms, worst {:.1} ms",
                    after.len(),
                    after[after.len() / 2],
                    after[after.len() - 1]
                );
            }
        }
        set_relief_in_background(false);
    }

    /// Take a brush of the palette up by its name, at `times` its own size.
    fn take_up(app: &mut Hani, name: &str, times: f32) {
        let index = app
            .studio
            .presets
            .palette()
            .iter()
            .position(|(preset, _)| preset.name == name)
            .expect("a brush of that name on the palette");
        drop(app.update(Message::Studio(StudioMessage::PresetChosen(index))));
        let radius = app.brush.radius * times;
        drop(app.update(Message::Brush(BrushMessage::Radius(radius))));
    }

    /// What a row of stamps costs (issue 279): "Rivet row" round the ball,
    /// by pointer events a frame at a time as the application takes them,
    /// at the voxel the application opens with and at a quarter of it, at
    /// the brush's own size and at four times it, two moves to a frame and
    /// twenty-four; and "Stitches" beside it, which also repeats along a
    /// stroke and keeps up. Printed, not asserted: run it before and after
    /// a change.
    ///
    /// ```text
    /// cargo test --release -p hani-app -- --ignored --nocapture what_a_row_of_stamps_costs
    /// ```
    #[test]
    #[ignore = "a measurement, not a test"]
    fn what_a_row_of_stamps_costs() {
        let own = super::super::VOXEL_SIZE_MM;
        for voxel in [own, own / 4.0] {
            for (name, times, per_frame) in [
                ("Rivet row", 1.0, 2),
                ("Rivet row", 4.0, 2),
                ("Rivet row", 1.0, 24),
                ("Rivet row", 4.0, 24),
                ("Stitches", 1.0, 2),
                ("Stitches", 4.0, 2),
            ] {
                let mut app = app();
                if voxel != own {
                    crate::app::test_support::resampled_to(&mut app, voxel);
                }
                take_up(&mut app, name, times);
                drop(app.update(Message::Frame));
                let stats = app.doc.totals();
                let radius = app.brush.radius;
                let frames = costed(&mut app, &Recording::drag(&ring(240, 120.0), SIZE, per_frame));
                println!(
                    "\n== {name}, a brush of {radius} mm ({:.0} voxels), voxel {voxel} mm, \
                     {per_frame} moves a frame: {} dense bricks ==\n{}",
                    radius / voxel,
                    stats.dense_bricks,
                    costed_table(&frames)
                );
            }
        }
    }
}
