// SPDX-License-Identifier: AGPL-3.0-only

//! What each of the pen's buttons, and each of the tablet's own, is set to
//! do. Issue 222.
//!
//! Asked for by the maintainer on 2026-11-28, of Preferences: "where you
//! select what a button does the matching button should light up when you
//! press its counterpart on the tablet so you can easily see which is which.
//! The action its mapped to though should not happen of course", and then
//! "I meant the pen and tablet buttons".
//!
//! # What a button can be
//!
//! The lower button on the barrel was the right mouse button and the upper
//! the middle, fixed, as GTK and Qt read them; they still start as that, so
//! nothing changes until a choice is made. Each can also be nothing, one of
//! the presses the SpaceMouse's buttons choose from (run by the same code,
//! `run_puck_button`), or one of two that last as long as the button is
//! held: smoothing, as Shift held does, and carving, erasing paint or
//! unmasking, as Ctrl or Alt held does.
//!
//! The tablet's own buttons (its pad, its express keys) choose from the same
//! list and start as nothing.
//!
//! # Where it is kept
//!
//! `pen.conf` in the settings directory, a line a button:
//!
//! ```text
//! lower_button = right
//! upper_button = middle
//! third_button = none
//! pad_button_1 = undo
//! ```
//!
//! A line that is missing, or that says something this does not know, is the
//! default for that button, so a file from before this, or one from a later
//! build, reads as right and middle and nothing else is lost.

use iced::mouse;

use crate::spacemouse::ButtonAction;

/// The settings file.
const FILE: &str = "pen.conf";

/// How many of a tablet's own buttons a setting is kept for. Wacom's
/// ExpressKey Remote, the most buttons of any, has seventeen.
pub const PAD_MOST: usize = 32;

/// A button of the pen or of its tablet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PenButton {
    /// The lower on the barrel, the one nearer the tip: the kernel's
    /// `BTN_STYLUS`.
    Lower,
    /// The upper: `BTN_STYLUS2`.
    Upper,
    /// A third, which a few pens have: `BTN_STYLUS3`.
    Third,
    /// One of the tablet's own, counted from zero over every pad it has.
    Pad(u32),
}

impl PenButton {
    pub fn label(self) -> String {
        match self {
            PenButton::Lower => "Lower button".to_string(),
            PenButton::Upper => "Upper button".to_string(),
            PenButton::Third => "Third button".to_string(),
            PenButton::Pad(index) => format!("Tablet button {}", u64::from(index) + 1),
        }
    }

    /// The key of its line in the file.
    fn key(self) -> String {
        match self {
            PenButton::Lower => "lower_button".to_string(),
            PenButton::Upper => "upper_button".to_string(),
            PenButton::Third => "third_button".to_string(),
            PenButton::Pad(index) => format!("pad_button_{}", u64::from(index) + 1),
        }
    }

    /// The button a line of the file is about.
    fn of_key(key: &str) -> Option<PenButton> {
        match key {
            "lower_button" => Some(PenButton::Lower),
            "upper_button" => Some(PenButton::Upper),
            "third_button" => Some(PenButton::Third),
            _ => {
                let number: u32 = key.strip_prefix("pad_button_")?.parse().ok()?;
                // The file counts from one, the buttons from zero.
                let index = number.checked_sub(1)?;
                ((index as usize) < PAD_MOST).then_some(PenButton::Pad(index))
            }
        }
    }
}

/// What a button of the pen or the tablet does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PenAction {
    /// The right mouse button: turns the view. (It opened the tool's menu on a
    /// click until issue 240: that is Space's now, and [`PenAction::Menu`]
    /// for a button of the pen.)
    Right,
    /// The middle mouse button: turns the view.
    Middle,
    /// A press does what a SpaceMouse button set to this does, and
    /// [`ButtonAction::None`] is nothing at all.
    Run(ButtonAction),
    /// Every stroke smooths while it is held, as with Shift held.
    Smooth,
    /// Every stroke carves, erases paint or unmasks while it is held, as with
    /// Ctrl or Alt held.
    Invert,
    /// The tool's card, at the pen, as Space opens it at the pointer.
    Menu,
}

impl PenAction {
    /// The list a row chooses from, in the order it is shown.
    pub const ALL: [PenAction; 11] = [
        PenAction::Right,
        PenAction::Middle,
        PenAction::Run(ButtonAction::None),
        PenAction::Run(ButtonAction::Undo),
        PenAction::Run(ButtonAction::Redo),
        PenAction::Run(ButtonAction::FrameModel),
        PenAction::Run(ButtonAction::ResetView),
        PenAction::Run(ButtonAction::ToggleSymmetry),
        PenAction::Smooth,
        PenAction::Invert,
        PenAction::Menu,
    ];

    /// Nothing at all.
    pub const NOTHING: PenAction = PenAction::Run(ButtonAction::None);

    pub fn key(self) -> &'static str {
        match self {
            PenAction::Right => "right",
            PenAction::Middle => "middle",
            PenAction::Run(action) => action.key(),
            PenAction::Smooth => "smooth",
            PenAction::Invert => "invert",
            PenAction::Menu => "menu",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PenAction::Right => "Right button",
            PenAction::Middle => "Middle button",
            PenAction::Run(action) => action.label(),
            PenAction::Smooth => "Smooth while held",
            PenAction::Invert => "Carve or erase while held",
            PenAction::Menu => "The tool's menu",
        }
    }

    fn parse(text: &str) -> Option<PenAction> {
        PenAction::ALL.into_iter().find(|action| action.key() == text)
    }

    /// The mouse button this is, if it is one.
    pub fn mouse(self) -> Option<mouse::Button> {
        match self {
            PenAction::Right => Some(mouse::Button::Right),
            PenAction::Middle => Some(mouse::Button::Middle),
            _ => None,
        }
    }
}

impl std::fmt::Display for PenAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

/// What every button is set to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PenButtons {
    pub lower: PenAction,
    pub upper: PenAction,
    pub third: PenAction,
    pub pad: [PenAction; PAD_MOST],
}

impl Default for PenButtons {
    /// As the pen was before any of this: the lower button the right, the
    /// upper the middle, and nothing else anything.
    fn default() -> Self {
        Self {
            lower: PenAction::Right,
            upper: PenAction::Middle,
            third: PenAction::NOTHING,
            pad: [PenAction::NOTHING; PAD_MOST],
        }
    }
}

impl PenButtons {
    pub fn get(&self, button: PenButton) -> PenAction {
        match button {
            PenButton::Lower => self.lower,
            PenButton::Upper => self.upper,
            PenButton::Third => self.third,
            PenButton::Pad(index) => {
                self.pad.get(index as usize).copied().unwrap_or(PenAction::NOTHING)
            }
        }
    }

    pub fn set(&mut self, button: PenButton, action: PenAction) {
        match button {
            PenButton::Lower => self.lower = action,
            PenButton::Upper => self.upper = action,
            PenButton::Third => self.third = action,
            PenButton::Pad(index) => {
                if let Some(slot) = self.pad.get_mut(index as usize) {
                    *slot = action;
                }
            }
        }
    }

    /// How many of the tablet's buttons are set to something: one past the
    /// last that is.
    pub fn pad_set(&self) -> u32 {
        self.pad
            .iter()
            .rposition(|action| *action != PenAction::NOTHING)
            .map_or(0, |at| at as u32 + 1)
    }

    /// The settings a file holds, each line that cannot be read left at its
    /// default.
    pub fn from_text(text: &str) -> Self {
        let mut buttons = Self::default();
        for (key, value) in crate::paths::entries(text) {
            if let (Some(button), Some(action)) = (PenButton::of_key(key), PenAction::parse(value))
            {
                buttons.set(button, action);
            }
        }
        buttons
    }

    pub fn to_text(self) -> String {
        use std::fmt::Write;
        let mut out = String::from("# HaniSculpt pen settings: what each button does.\n\n");
        for button in [PenButton::Lower, PenButton::Upper, PenButton::Third] {
            let _ = writeln!(out, "{} = {}", button.key(), self.get(button).key());
        }
        // The tablet's buttons that are set to something; the rest are
        // nothing, as a line that is not there is.
        for index in 0..self.pad_set() {
            let button = PenButton::Pad(index);
            let _ = writeln!(out, "{} = {}", button.key(), self.get(button).key());
        }
        out
    }

    /// The settings as kept, or the defaults. The defaults in a test, which
    /// must not read the user's files.
    pub fn kept() -> Self {
        if cfg!(test) {
            return Self::default();
        }
        Self::read_from(crate::paths::config_file(FILE).as_deref())
    }

    fn read_from(path: Option<&std::path::Path>) -> Self {
        path.and_then(|path| std::fs::read_to_string(path).ok())
            .map_or_else(Self::default, |text| Self::from_text(&text))
    }

    /// Write the settings out. Nothing in a test.
    pub fn keep(&self) -> Result<(), String> {
        if cfg!(test) {
            return Ok(());
        }
        self.write_to(crate::paths::config_file(FILE).as_deref())
    }

    fn write_to(&self, path: Option<&std::path::Path>) -> Result<(), String> {
        let path = path.ok_or("no settings directory")?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|why| why.to_string())?;
        }
        std::fs::write(path, self.to_text()).map_err(|why| why.to_string())
    }
}

/// What a press of a button on the puck, the pen or the tablet does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DeviceButtons {
    /// What it is set to.
    #[default]
    Act,
    /// It lights its row in Preferences, which is up.
    Light,
    /// Nothing: another card is up.
    Nothing,
}

/// What a button that is not a mouse's did, as [`super::layer`] says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PenPress {
    /// Pressed with no card up, to do what it is set to.
    Down,
    /// Pressed under a card, and what a press does there: never what it is
    /// set to, though the card has closed by the time the press is handled
    /// (issue 235).
    Under(DeviceButtons),
    Up,
}

impl PenPress {
    /// A press, made where a press does what `does` says.
    pub fn made(does: DeviceButtons) -> Self {
        match does {
            DeviceButtons::Act => Self::Down,
            DeviceButtons::Light | DeviceButtons::Nothing => Self::Under(does),
        }
    }
}

#[cfg(test)]
impl PenPress {
    /// Pressed with nothing up, or let go.
    pub fn of(down: bool) -> Self {
        if down { Self::Down } else { Self::Up }
    }
}

/// What the pen's steps are made of a button by: what each is set to, and
/// what a press does now. With Preferences up a press says which button it
/// is, a button set to a mouse's too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Routing {
    pub buttons: PenButtons,
    pub does: DeviceButtons,
}

#[cfg(test)]
mod tests {
    use super::*;
    use hani_core::testing::Scratch;

    #[test]
    fn the_buttons_start_as_the_right_and_the_middle_and_nothing_else() {
        let buttons = PenButtons::default();
        assert_eq!(buttons.get(PenButton::Lower), PenAction::Right);
        assert_eq!(buttons.get(PenButton::Upper), PenAction::Middle);
        assert_eq!(buttons.get(PenButton::Third), PenAction::NOTHING);
        for index in 0..PAD_MOST as u32 + 3 {
            assert_eq!(buttons.get(PenButton::Pad(index)), PenAction::NOTHING);
        }
    }

    #[test]
    fn the_buttons_survive_their_file() {
        let folder = Scratch::new("pen-buttons");
        let path = folder.join("pen.conf");
        let mut buttons = PenButtons::default();
        buttons.set(PenButton::Lower, PenAction::Run(ButtonAction::Undo));
        buttons.set(PenButton::Upper, PenAction::Smooth);
        buttons.set(PenButton::Third, PenAction::Invert);
        buttons.set(PenButton::Pad(0), PenAction::Run(ButtonAction::Redo));
        buttons.set(PenButton::Pad(5), PenAction::Middle);
        buttons.write_to(Some(&path)).expect("the scratch file writes");
        assert_eq!(PenButtons::read_from(Some(&path)), buttons);
    }

    #[test]
    fn every_action_is_its_own_line_and_reads_back_as_itself() {
        for action in PenAction::ALL {
            let mut buttons = PenButtons::default();
            buttons.set(PenButton::Pad(PAD_MOST as u32 - 1), action);
            buttons.set(PenButton::Upper, action);
            assert_eq!(PenButtons::from_text(&buttons.to_text()), buttons, "{action:?}");
        }
        let keys: std::collections::HashSet<&str> =
            PenAction::ALL.into_iter().map(PenAction::key).collect();
        assert_eq!(keys.len(), PenAction::ALL.len(), "two actions share a key");
    }

    /// A file from before this had no buttons in it, and there was no file:
    /// the right and the middle, as they were.
    #[test]
    fn no_file_and_an_old_file_read_as_the_defaults() {
        assert_eq!(PenButtons::read_from(None), PenButtons::default());
        let folder = Scratch::new("pen-buttons-never");
        assert_eq!(
            PenButtons::read_from(Some(&folder.join("never-written.conf"))),
            PenButtons::default()
        );
        assert_eq!(PenButtons::from_text("# a comment\n\n"), PenButtons::default());
    }

    #[test]
    fn what_cannot_be_read_is_the_default_and_the_rest_is_read() {
        let buttons = PenButtons::from_text(
            "lower_button = undo\n\
             upper_button = paint the town\n\
             third_button\n\
             pad_button_0 = redo\n\
             pad_button_2 = smooth\n\
             pad_button_999 = redo\n\
             pad_button_x = redo\n\
             elbow = undo\n",
        );
        let mut expected = PenButtons::default();
        expected.set(PenButton::Lower, PenAction::Run(ButtonAction::Undo));
        expected.set(PenButton::Pad(1), PenAction::Smooth);
        assert_eq!(buttons, expected);
    }

    #[test]
    fn only_the_tablets_buttons_that_are_set_are_written() {
        let text = PenButtons::default().to_text();
        assert!(text.contains("lower_button = right"), "{text}");
        assert!(text.contains("upper_button = middle"), "{text}");
        assert!(text.contains("third_button = none"), "{text}");
        assert!(!text.contains("pad_button"), "{text}");
        let mut buttons = PenButtons::default();
        buttons.set(PenButton::Pad(2), PenAction::Run(ButtonAction::FrameModel));
        let text = buttons.to_text();
        assert!(text.contains("pad_button_1 = none"), "{text}");
        assert!(text.contains("pad_button_3 = frame"), "{text}");
        assert!(!text.contains("pad_button_4"), "{text}");
    }
}
