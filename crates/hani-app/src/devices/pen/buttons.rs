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
//! On the settings store (`settings/registry.rs`), in `pen.conf` with the
//! pen's other settings: a line for each of the pen's three, and one for all
//! of the tablet's, in their order up to the last that is set to something:
//!
//! ```text
//! button.lower = right
//! button.upper = middle
//! buttons.tablet = undo, none, smooth
//! ```
//!
//! One that says something this does not know is the button's default, and
//! costs its neighbours in the list nothing.

use iced::mouse;

use crate::settings::{PAD_BUTTONS, PEN_LOWER, PEN_THIRD, PEN_UPPER, Settings, Value};
use crate::spacemouse::ButtonAction;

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

impl Value for PenAction {
    type Range = ();

    fn parsed(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.key() == text)
    }

    fn written(&self) -> String {
        self.key().to_string()
    }

    fn held(self, (): &Self::Range) -> Self {
        self
    }

    #[cfg(test)]
    fn ends((): &Self::Range) -> Option<(f32, f32)> {
        None
    }
}

/// What each of the tablet's own buttons is set to, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PadActions([PenAction; PAD_MOST]);

impl PadActions {
    /// None of them anything.
    pub const NOTHING: PadActions = PadActions([PenAction::NOTHING; PAD_MOST]);

    /// How many are set to something: one past the last that is.
    fn set(&self) -> usize {
        self.0.iter().rposition(|action| *action != PenAction::NOTHING).map_or(0, |at| at + 1)
    }
}

/// A list with commas between, which is a value if any of it is.
impl Value for PadActions {
    type Range = ();

    fn parsed(text: &str) -> Option<Self> {
        let said: Vec<Option<PenAction>> =
            text.split(',').map(|one| PenAction::parsed(one.trim())).collect();
        said.iter().any(Option::is_some).then(|| {
            let mut pads = Self::NOTHING;
            for (slot, action) in pads.0.iter_mut().zip(said) {
                *slot = action.unwrap_or(PenAction::NOTHING);
            }
            pads
        })
    }

    fn written(&self) -> String {
        // The first at the least, so that a list of nothing is a value.
        let said: Vec<&str> =
            self.0[..self.set().max(1)].iter().map(|action| action.key()).collect();
        said.join(", ")
    }

    fn held(self, (): &Self::Range) -> Self {
        self
    }

    #[cfg(test)]
    fn ends((): &Self::Range) -> Option<(f32, f32)> {
        None
    }
}

/// What every button is set to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PenButtons {
    pub lower: PenAction,
    pub upper: PenAction,
    pub third: PenAction,
    pub pad: PadActions,
}

impl Default for PenButtons {
    /// As the pen was before any of this: the lower button the right, the
    /// upper the middle, and nothing else anything.
    fn default() -> Self {
        Self {
            lower: *PEN_LOWER.default(),
            upper: *PEN_UPPER.default(),
            third: *PEN_THIRD.default(),
            pad: *PAD_BUTTONS.default(),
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
                self.pad.0.get(index as usize).copied().unwrap_or(PenAction::NOTHING)
            }
        }
    }

    pub fn set(&mut self, button: PenButton, action: PenAction) {
        match button {
            PenButton::Lower => self.lower = action,
            PenButton::Upper => self.upper = action,
            PenButton::Third => self.third = action,
            PenButton::Pad(index) => {
                if let Some(slot) = self.pad.0.get_mut(index as usize) {
                    *slot = action;
                }
            }
        }
    }

    /// How many of the tablet's buttons are set to something: one past the
    /// last that is.
    pub fn pad_set(&self) -> u32 {
        self.pad.set() as u32
    }

    /// The buttons as `settings` has them.
    pub fn of(settings: &Settings) -> Self {
        Self {
            lower: settings.get(&PEN_LOWER),
            upper: settings.get(&PEN_UPPER),
            third: settings.get(&PEN_THIRD),
            pad: settings.get(&PAD_BUTTONS),
        }
    }

    /// `button` set to `action`, here and in `settings`, which owe it a
    /// write.
    pub fn set_in(&mut self, settings: &mut Settings, button: PenButton, action: PenAction) {
        self.set(button, action);
        match button {
            PenButton::Lower => settings.set(&PEN_LOWER, self.lower),
            PenButton::Upper => settings.set(&PEN_UPPER, self.upper),
            PenButton::Third => settings.set(&PEN_THIRD, self.third),
            PenButton::Pad(_) => settings.set(&PAD_BUTTONS, self.pad),
        }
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

/// What a button that is not a mouse's did, as [`super::layer()`] says it.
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
    fn every_action_is_its_own_word_and_reads_back_as_itself() {
        for action in PenAction::ALL {
            assert_eq!(PenAction::parsed(&action.written()), Some(action));
            let mut buttons = PenButtons::default();
            buttons.set(PenButton::Pad(PAD_MOST as u32 - 1), action);
            buttons.set(PenButton::Pad(3), action);
            assert_eq!(PadActions::parsed(&buttons.pad.written()), Some(buttons.pad), "{action:?}");
        }
        let keys: std::collections::HashSet<&str> =
            PenAction::ALL.into_iter().map(PenAction::key).collect();
        assert_eq!(keys.len(), PenAction::ALL.len(), "two actions share a key");
    }

    /// A word of the list that says nothing is nothing for that button and no
    /// other; a list of them alone, and one with nothing in it, are none; and
    /// the buttons past the most are not kept.
    #[test]
    fn one_word_of_the_list_that_says_nothing_costs_its_neighbours_nothing() {
        let pads = PadActions::parsed("undo, paint the town,smooth ,").expect("a list");
        assert_eq!(pads.written(), "undo, none, smooth");
        assert_eq!(PadActions::parsed("paint the town, "), None);
        assert_eq!(PadActions::parsed(""), None);
        assert_eq!(PadActions::NOTHING.written(), "none");
        let long = vec!["redo"; PAD_MOST + 5].join(",");
        let most = PadActions::parsed(&long).expect("a list");
        assert_eq!(most.set(), PAD_MOST);
    }
}
