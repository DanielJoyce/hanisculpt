// SPDX-License-Identifier: AGPL-3.0-only

//! The pen's and the tablet's buttons, to the application: what a press of
//! one set to something other than a mouse button does, and its row in
//! Preferences, lit while it is held there ([`button_row_label`], which the
//! SpaceMouse's rows use as well). Issue 222.
//!
//! [`crate::pen`] makes a button set to the right or the middle the mouse
//! button it is, and hands every other one here as itself
//! ([`PenButtonMessage::Pressed`]), as it does every button at all while
//! Preferences is up. So what arrives here is one of three things:
//!
//! - **With Preferences up, as it is pressed or by the time it is handled, a
//!   press says which button it is**: its row is
//!   lit for as long as it is held, and for [`super::BUTTON_LIT`] from the
//!   press at the least, so that a tap is seen; it is not acted on, and it is
//!   not kept to be acted on once the card has closed. Asked for by the
//!   maintainer on 2026-11-28: "the matching button should light up when you
//!   press its counterpart on the tablet so you can easily see which is
//!   which. The action its mapped to though should not happen of course".
//! - **A press set to one of the SpaceMouse's presses** runs it, through
//!   [`Hani::run_puck_button`], the code the SpaceMouse's buttons run: undo,
//!   redo, frame the model, reset the view, the mirror. Not under another
//!   card, as no shortcut is.
//! - **A press set to the tool's menu** opens it at the pen, as Space opens
//!   it at the pointer (`app/at_pointer.rs`); a right click opens nothing
//!   now (issue 240), so this is how a pen has it.
//! - **A press set to smooth, or to carve**, holds that until its release,
//!   as Shift held does and as Ctrl or Alt held does: [`Hani::smoothing`]
//!   and [`Hani::inverting`] are what a stroke asks.
//!
//! A release ends what its press began, whatever is up by then and whatever
//! the button has been set to since.
use iced::widget::{column, pick_list, text};
use iced::{Element, Length};
use web_time::Instant;

use super::Hani;
use super::status::Status;
use super::top_card::Page;
use crate::message::Message;
use crate::pen::{DeviceButtons, PenAction, PenButton, PenPress};
use crate::theme;

/// What a press here began.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Doing {
    /// Pressed with Preferences up: it lights its row.
    Lit,
    Smooth,
    Invert,
    /// Its action ran at the press, or there was none.
    Nothing,
}

/// What the buttons are set to, and what is held.
#[derive(Debug, Default)]
pub(super) struct PenButtonsState {
    /// What each is set to, as the settings store has it. See
    /// `pen/buttons.rs`.
    pub bindings: crate::pen::PenButtons,
    /// The buttons down, each with what its press began.
    held: Vec<(PenButton, Doing)>,
    /// When each button was last pressed with Preferences up.
    tried: Vec<(PenButton, Instant)>,
    /// A third button on the pen has been heard of: a pen that has one shows
    /// its row.
    third_heard: bool,
    /// One past the highest of the tablet's buttons heard of, for a tablet
    /// whose count the compositor has not given.
    pads_heard: u32,
}

impl PenButtonsState {
    fn holding(&self, doing: Doing) -> bool {
        self.held.iter().any(|(_, held)| *held == doing)
    }

    fn heard(&mut self, button: PenButton) {
        match button {
            PenButton::Third => self.third_heard = true,
            PenButton::Pad(index) => {
                self.pads_heard = self.pads_heard.max(index.saturating_add(1));
            }
            PenButton::Lower | PenButton::Upper => {}
        }
    }
}

/// A button of the pen or of the tablet: pressed or let go, or set in Preferences.
#[derive(Debug, Clone)]
pub enum PenButtonMessage {
    /// A button of the pen or of the tablet pressed or let go, that is not a
    /// mouse button: set to something else, or pressed with
    /// Preferences up. See `pen/buttons.rs`.
    Pressed(crate::pen::PenButton, crate::pen::PenPress),
    /// What a button of the pen or the tablet is set to, from its row in
    /// Preferences.
    Set(crate::pen::PenButton, crate::pen::PenAction),
}

impl Hani {
    /// What a message of the pen's buttons does.
    pub(super) fn pen_button_changed(&mut self, message: PenButtonMessage) {
        match message {
            PenButtonMessage::Pressed(button, press) => self.pen_button(button, press),
            PenButtonMessage::Set(button, action) => self.pen_button_set(button, action),
        }
    }

    /// What the pen's steps make of its buttons, for [`crate::pen::layer()`].
    pub(super) fn pen_routing(&self) -> crate::pen::Routing {
        crate::pen::Routing { buttons: self.pen_buttons.bindings, does: self.device_buttons() }
    }

    /// Shift is held, or a button of the pen set to smooth: what a press
    /// now would take its smoothing from. A stroke under way asks what it
    /// took at its press, `Hani::smoothing` (`app/shift_smooths.rs`).
    pub(super) fn smooth_held(&self) -> bool {
        self.shift || self.pen_buttons.holding(Doing::Smooth)
    }

    /// Every stroke carves, erases paint or unmasks: Ctrl or Alt is held, or
    /// a button of the pen set to. Either, and never twice over.
    pub(super) fn inverting(&self) -> bool {
        self.control || self.alt || self.pen_buttons.holding(Doing::Invert)
    }

    /// Whether `button`, pressed or let go, changes only what a press would
    /// take from the keys: held as Smooth or Invert, or, not held, set to
    /// one of them. Asked by `Hani::moves_wait_for`.
    pub(super) fn pen_button_is_a_key(&self, button: PenButton) -> bool {
        match self.pen_buttons.held.iter().find(|(down, _)| *down == button) {
            Some((_, doing)) => matches!(doing, Doing::Smooth | Doing::Invert),
            None => matches!(
                self.pen_buttons.bindings.get(button),
                PenAction::Smooth | PenAction::Invert
            ),
        }
    }

    /// A button of the pen or the tablet pressed or let go. See the top of
    /// this file.
    pub(super) fn pen_button(&mut self, button: PenButton, press: PenPress) {
        // What the pointer did before this, it did with the button as it
        // was, unless a stroke under way reads no button until its release
        // (`Hani::moves_wait_for`).
        if !self.moves_wait_for(&Message::PenButton(PenButtonMessage::Pressed(button, press))) {
            self.handle_moves();
        }
        self.pen_buttons.heard(button);
        let held = self.pen_buttons.held.iter().position(|(down, _)| *down == button);
        let doing = match (press != PenPress::Up, held) {
            (true, None) => {
                let mut menu = false;
                let does = match press {
                    PenPress::Under(does) => does,
                    PenPress::Down | PenPress::Up => self.device_buttons(),
                };
                let (doing, run) = if does == DeviceButtons::Light {
                    let tried = &mut self.pen_buttons.tried;
                    tried.retain(|(other, _)| *other != button);
                    tried.push((button, Instant::now()));
                    (Doing::Lit, None)
                } else if does == DeviceButtons::Nothing {
                    (Doing::Nothing, None)
                } else {
                    match self.pen_buttons.bindings.get(button) {
                        PenAction::Smooth => (Doing::Smooth, None),
                        PenAction::Invert => (Doing::Invert, None),
                        PenAction::Run(action) => (Doing::Nothing, Some(action)),
                        // The tool's card at the pen. See `app/at_pointer.rs`.
                        PenAction::Menu => {
                            menu = true;
                            (Doing::Nothing, None)
                        }
                        // A mouse button is the pen's to press; one heard here
                        // was set to something else as it was pressed.
                        PenAction::Right | PenAction::Middle => (Doing::Nothing, None),
                    }
                };
                self.pen_buttons.held.push((button, doing));
                if let Some(action) = run {
                    self.run_puck_button(action);
                }
                if menu {
                    self.menu_at_the_pen();
                }
                doing
            }
            (false, Some(at)) => self.pen_buttons.held.remove(at).1,
            // Pressed again while down, or let go and never heard pressed:
            // a button held as the window was entered.
            _ => return,
        };
        // Both change what a press would do, so the ring says so ahead of
        // the press, as it does for the keys.
        if matches!(doing, Doing::Smooth | Doing::Invert) {
            self.refresh_overlay();
        }
    }

    /// When the next row lit by a press, and still lit at `now`, goes out:
    /// when a window drawing nothing must draw again (`app/redraw.rs`). The
    /// earliest of those still to come, and not the latest: two rows lit
    /// apart go out apart (the review of pull request 259).
    ///
    /// Only while TABLET BUTTONS is open and up: a row not drawn needs no
    /// frame to go out (issue 270, piece 5). One lit while the panel was
    /// shut and still lit when it is opened is set on the clock then, as
    /// the subscription is made again after every message.
    pub(super) fn next_pen_row_out(&self, now: Instant) -> Option<Instant> {
        if !self.preference_shown(super::PreferencesPanel::TabletButtons) {
            return None;
        }
        self.pen_buttons
            .tried
            .iter()
            .map(|(_, at)| *at + super::BUTTON_LIT)
            .filter(|out| *out > now)
            .min()
    }

    /// Whether a button's row in Preferences is lit: it is held there, or
    /// was pressed there a moment ago.
    pub(super) fn pen_button_lit(&self, button: PenButton) -> bool {
        let state = &self.pen_buttons;
        self.page == Some(Page::Preferences)
            && (state.held.contains(&(button, Doing::Lit))
                || state.tried.iter().any(|(tried, at)| *tried == button && super::lit_since(*at)))
    }

    /// A row's choice: kept at once.
    pub(super) fn pen_button_set(&mut self, button: PenButton, action: PenAction) {
        self.pen_buttons.bindings.set_in(&mut self.settings, button, action);
        self.keep_settings();
        self.status = Status::told(format!("{}: {}", button.label(), action.label()));
    }

    /// The buttons with a row: the two on every pen, a third once one has
    /// been heard of or is set, and each of the tablet's that the compositor
    /// counts, has been heard of, or is set.
    pub(super) fn pen_button_rows(&self) -> Vec<PenButton> {
        let state = &self.pen_buttons;
        let mut rows = vec![PenButton::Lower, PenButton::Upper];
        if state.third_heard || state.bindings.third != PenAction::NOTHING {
            rows.push(PenButton::Third);
        }
        let pads = self
            .tablet
            .pad_buttons()
            .max(state.pads_heard)
            .max(state.bindings.pad_set())
            .min(crate::pen::buttons::PAD_MOST as u32);
        rows.extend((0..pads).map(PenButton::Pad));
        rows
    }

    /// The rows of the pen's and the tablet's buttons: TABLET BUTTONS in
    /// Preferences (`app/preferences.rs`).
    pub(super) fn pen_buttons_block(&self) -> Element<'_, Message> {
        self.pen_button_rows()
            .into_iter()
            .fold(column![].spacing(theme::S2), |rows, button| {
                rows.push(
                    column![
                        button_row_label(button.label(), self.pen_button_lit(button)),
                        pick_list(
                            PenAction::ALL,
                            Some(self.pen_buttons.bindings.get(button)),
                            move |action| Message::PenButton(PenButtonMessage::Set(button, action)),
                        )
                        .text_size(theme::LABEL_SIZE)
                        .width(Length::Fill),
                    ]
                    .spacing(theme::S1),
                )
            })
            .into()
    }
}

/// The label over a button's row in Preferences, in the accent colour while
/// the button itself is pressed, so that which is which is seen: the
/// SpaceMouse's, the pen's and the tablet's.
pub(super) fn button_row_label<'a>(words: String, lit: bool) -> iced::widget::Text<'a> {
    text(words).size(theme::LABEL_SIZE).color(if lit { theme::ACCENT } else { theme::TEXT_DIM })
}

#[cfg(test)]
mod tests {
    use super::super::at_pointer::OpenMenu;
    use super::super::test_support::*;
    use super::*;
    use crate::app::{BrushMessage, PreferencesMessage, ShortcutsMessage};
    use crate::spacemouse::ButtonAction;
    use hani_core::{BrushDirection, BrushKind, MirrorAxis};
    use proptest::prelude::*;

    fn set(app: &mut Hani, button: PenButton, action: PenAction) {
        update(app, Message::PenButton(PenButtonMessage::Set(button, action)));
    }

    fn pen(app: &mut Hani, button: PenButton, pressed: bool) {
        update(app, Message::PenButton(PenButtonMessage::Pressed(button, PenPress::of(pressed))));
    }

    fn mirrored(app: &Hani) -> bool {
        app.symmetry_settings().axis(MirrorAxis::X)
    }

    /// The mirror on, off and on: three things to undo.
    fn three_toggles(app: &mut Hani) {
        for _ in 0..3 {
            app.run_puck_button(ButtonAction::ToggleSymmetry);
        }
        assert!(mirrored(app), "the fixture did not turn the mirror on");
    }

    #[test]
    fn a_button_set_to_undo_undoes_once() {
        let mut app = app();
        three_toggles(&mut app);
        set(&mut app, PenButton::Lower, PenAction::Run(ButtonAction::Undo));
        pen(&mut app, PenButton::Lower, true);
        assert!(!mirrored(&app), "the press did not undo");
        // Held, and said pressed again by a compositor that said so twice.
        pen(&mut app, PenButton::Lower, true);
        pen(&mut app, PenButton::Lower, false);
        assert!(!mirrored(&app), "one press undid twice, or the release undid");
        pen(&mut app, PenButton::Lower, true);
        pen(&mut app, PenButton::Lower, false);
        assert!(mirrored(&app), "a second press did not undo again");
    }

    #[test]
    fn a_tablet_button_runs_what_it_is_set_to() {
        let mut app = app();
        set(&mut app, PenButton::Pad(3), PenAction::Run(ButtonAction::ToggleSymmetry));
        pen(&mut app, PenButton::Pad(3), true);
        pen(&mut app, PenButton::Pad(3), false);
        assert!(mirrored(&app));
        // One set to nothing does nothing.
        pen(&mut app, PenButton::Pad(2), true);
        pen(&mut app, PenButton::Pad(2), false);
        assert!(mirrored(&app));
    }

    /// A button of the pen set to the tool's menu opens it at the pen, which
    /// is where the pointer last was over the viewport, and with Preferences
    /// up does not. A right click no longer opens it (issue 240).
    #[test]
    fn a_button_set_to_the_menu_opens_it_at_the_pen() {
        let mut app = app();
        app.on_pointer(crate::message::PointerEvent::Moved {
            position: iced::Vector::new(120.0, 90.0),
            size: iced::Vector::new(640.0, 620.0),
        });
        set(&mut app, PenButton::Lower, PenAction::Menu);
        update(&mut app, Message::Preferences(PreferencesMessage::Opened));
        pen(&mut app, PenButton::Lower, true);
        pen(&mut app, PenButton::Lower, false);
        assert!(app.menu.is_none(), "a press with Preferences up opened it");
        update(&mut app, Message::Preferences(PreferencesMessage::Closed));
        pen(&mut app, PenButton::Lower, true);
        assert_eq!(app.menu, Some(OpenMenu::Tool(glam::Vec2::new(120.0, 90.0))));
        pen(&mut app, PenButton::Lower, false);
        assert!(app.menu.is_some(), "the release put it away");
    }

    #[test]
    fn a_button_set_to_smooth_smooths_while_it_is_held() {
        let mut app = app();
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
        set(&mut app, PenButton::Upper, PenAction::Smooth);
        pen(&mut app, PenButton::Upper, true);
        assert_eq!(app.effective_brush().kind, BrushKind::Smooth);
        assert_eq!(app.brush.kind, BrushKind::Draw, "the brush in hand is not changed");
        pen(&mut app, PenButton::Upper, false);
        assert_eq!(app.effective_brush().kind, BrushKind::Draw);
    }

    #[test]
    fn a_button_set_to_carve_carves_while_it_is_held() {
        let mut app = app();
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
        set(&mut app, PenButton::Lower, PenAction::Invert);
        assert_eq!(app.stroke_direction(), BrushDirection::Add);
        pen(&mut app, PenButton::Lower, true);
        assert_eq!(app.stroke_direction(), BrushDirection::Subtract);
        // Set to something else while it is held: its release still ends it.
        set(&mut app, PenButton::Lower, PenAction::Right);
        pen(&mut app, PenButton::Lower, false);
        assert_eq!(app.stroke_direction(), BrushDirection::Add);
    }

    /// Asked for by the maintainer on 2026-11-28: "the matching button
    /// should light up when you press its counterpart ... The action its
    /// mapped to though should not happen of course".
    #[test]
    fn with_preferences_up_a_press_lights_its_row_and_is_not_acted_on() {
        let mut app = app();
        update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
        set(&mut app, PenButton::Lower, PenAction::Run(ButtonAction::ToggleSymmetry));
        set(&mut app, PenButton::Upper, PenAction::Smooth);
        set(&mut app, PenButton::Pad(0), PenAction::Invert);
        update(&mut app, Message::Preferences(PreferencesMessage::Opened));
        let camera = format!("{:?}", app.camera);

        for button in [PenButton::Lower, PenButton::Upper, PenButton::Pad(0)] {
            pen(&mut app, button, true);
            assert!(app.pen_button_lit(button), "{button:?} pressed and its row not lit");
        }
        assert!(!app.pen_button_lit(PenButton::Third), "a row not pressed is lit");
        assert!(!mirrored(&app), "a button tried in Preferences did what it is set to");
        assert_eq!(app.effective_brush().kind, BrushKind::Draw, "tried, and it smooths");
        assert_eq!(app.stroke_direction(), BrushDirection::Add, "tried, and it carves");
        assert_eq!(format!("{:?}", app.camera), camera);
        // The card drawn with its rows lit, the tablet's among them.
        assert!(app.pen_button_rows().contains(&PenButton::Pad(0)));
        drop(app.view());

        // Dark on release, once the moment a tap is lit for has passed.
        let long_ago = hani_core::testing::ago(super::super::BUTTON_LIT * 2);
        for tried in &mut app.pen_buttons.tried {
            tried.1 = long_ago;
        }
        assert!(app.pen_button_lit(PenButton::Lower), "held, and dark");
        pen(&mut app, PenButton::Lower, false);
        assert!(!app.pen_button_lit(PenButton::Lower), "let go, and still lit");

        // Closed: nothing is lit, nothing tried is done now, and what was
        // held is let go of without being done.
        update(&mut app, Message::Preferences(PreferencesMessage::Closed));
        pen(&mut app, PenButton::Upper, false);
        pen(&mut app, PenButton::Pad(0), false);
        assert!(!app.pen_button_lit(PenButton::Upper));
        assert!(!mirrored(&app), "a press in Preferences was kept and done");
        assert_eq!(app.effective_brush().kind, BrushKind::Draw);
        assert_eq!(app.stroke_direction(), BrushDirection::Add);

        // And a press does what it is set to again.
        pen(&mut app, PenButton::Lower, true);
        assert!(mirrored(&app), "a button stopped working after Preferences");
    }

    /// A press made with Preferences up is not acted on, though the Escape
    /// that closed the card is handled first: both come in one frame, and the
    /// pen's steps were read with the card still up (issue 235).
    #[test]
    fn a_press_in_the_frame_that_closes_preferences_is_not_acted_on() {
        for action in [
            PenAction::Run(ButtonAction::ToggleSymmetry),
            PenAction::Smooth,
            PenAction::Invert,
            PenAction::Menu,
        ] {
            let mut app = app();
            // Where the pen's menu would open.
            app.on_pointer(crate::message::PointerEvent::Moved {
                position: centre_of_viewport(),
                size: SIZE,
            });
            set(&mut app, PenButton::Lower, action);
            update(&mut app, Message::Preferences(PreferencesMessage::Opened));
            let press = PenPress::made(app.pen_routing().does);
            assert_eq!(press, PenPress::Under(DeviceButtons::Light));
            escape(&mut app);
            assert_eq!(app.page, None, "Escape did not close the card");
            update(
                &mut app,
                Message::PenButton(PenButtonMessage::Pressed(PenButton::Lower, press)),
            );
            assert!(!mirrored(&app), "{action:?}: it was acted on");
            assert!(!app.smooth_held() && !app.inverting(), "{action:?}: it is held");
            assert!(app.menu.is_none(), "{action:?}: the card came up");
            pen(&mut app, PenButton::Lower, false);
            // The next press is a press.
            pen(&mut app, PenButton::Lower, true);
            let acted =
                mirrored(&app) || app.smooth_held() || app.inverting() || app.menu.is_some();
            assert!(acted, "{action:?}: the button is dead");
        }
    }

    /// The puck's buttons and the pen's do one thing under a card, whichever
    /// it is: nothing. Nor is a press kept for when the card has gone, though
    /// no frame came between it and the message that closed the card (issue
    /// 655).
    #[test]
    fn no_button_acts_behind_a_card() {
        type Card = (&'static str, fn() -> Message, fn() -> Message);
        let cards: [Card; 4] = [
            (
                "Preferences",
                || Message::Preferences(PreferencesMessage::Opened),
                || Message::Preferences(PreferencesMessage::Closed),
            ),
            ("Shortcuts", || Message::Shortcuts(ShortcutsMessage::Opened), escape_key),
            ("Help", || Message::Help(crate::app::HelpMessage::Opened), escape_key),
            ("About", || Message::About(true), || Message::About(false)),
        ];
        for (card, open, close) in cards {
            let mut app = app();
            set(&mut app, PenButton::Lower, PenAction::Run(ButtonAction::ToggleSymmetry));
            update(&mut app, open());
            assert!(app.modal_open(), "{card} is not up");
            press_the_puck(&mut app, ButtonAction::ToggleSymmetry);
            assert!(!mirrored(&app), "the puck acted behind {card}");
            pen(&mut app, PenButton::Lower, true);
            pen(&mut app, PenButton::Lower, false);
            assert!(!mirrored(&app), "the pen acted behind {card}");
            assert_eq!(app.puck_pressed[0].is_some(), card == "Preferences", "{card}: its row");

            // The pen's steps are read with the card still up, and handled
            // after what closes it.
            app.spacemouse.simulate_press(0);
            let press = PenPress::made(app.pen_routing().does);
            update(&mut app, close());
            assert!(!app.modal_open(), "{card} is still up");
            update(
                &mut app,
                Message::PenButton(PenButtonMessage::Pressed(PenButton::Lower, press)),
            );
            assert!(!mirrored(&app), "the pen's press behind {card} was done as it closed");
            pen(&mut app, PenButton::Lower, false);
            update(&mut app, Message::Frame);
            assert!(!mirrored(&app), "a press behind {card} was done as it closed");
            press_the_puck(&mut app, ButtonAction::ToggleSymmetry);
            assert!(mirrored(&app), "the puck is dead after {card}");
            pen(&mut app, PenButton::Lower, true);
            assert!(!mirrored(&app), "the pen is dead after {card}");
        }
    }

    /// A tap is seen: lit for a moment from the press, however short.
    #[test]
    fn a_tap_in_preferences_is_lit_for_a_moment() {
        let mut app = app();
        update(&mut app, Message::Preferences(PreferencesMessage::Opened));
        pen(&mut app, PenButton::Upper, true);
        pen(&mut app, PenButton::Upper, false);
        assert!(app.pen_button_lit(PenButton::Upper));
    }

    #[test]
    fn a_third_button_and_the_tablets_have_rows_once_heard_of() {
        let mut app = app();
        assert_eq!(app.pen_button_rows(), [PenButton::Lower, PenButton::Upper]);
        update(&mut app, Message::Preferences(PreferencesMessage::Opened));
        pen(&mut app, PenButton::Third, true);
        pen(&mut app, PenButton::Pad(1), true);
        assert_eq!(
            app.pen_button_rows(),
            [
                PenButton::Lower,
                PenButton::Upper,
                PenButton::Third,
                PenButton::Pad(0),
                PenButton::Pad(1)
            ]
        );
        // And as many as the compositor counts.
        app.tablet.seat_pads(4);
        assert_eq!(app.pen_button_rows().len(), 7);
        drop(app.view());
    }

    /// Every row of the card is its control: chosen, it is what the button
    /// is set to.
    #[test]
    fn a_rows_choice_is_what_its_button_is_set_to() {
        let mut app = app();
        set(&mut app, PenButton::Pad(5), PenAction::Run(ButtonAction::Redo));
        assert_eq!(
            app.pen_buttons.bindings.get(PenButton::Pad(5)),
            PenAction::Run(ButtonAction::Redo)
        );
        assert_eq!(app.pen_routing().buttons, app.pen_buttons.bindings);
        assert!(app.pen_button_rows().contains(&PenButton::Pad(5)), "a set button has no row");
        assert!(app.status.contains("Tablet button 6"), "{}", app.status);
        assert!(!app.status.is_a_refusal(), "{}", app.status);
        update(&mut app, Message::Preferences(PreferencesMessage::Opened));
        assert_eq!(app.pen_routing().does, DeviceButtons::Light);
        drop(app.view());
    }

    /// A button set that could not be kept does what it was set to in this
    /// run, and is shown not to be kept.
    #[test]
    fn a_choice_that_is_not_kept_is_said_to_be_so() {
        let places = app_of_its_own().places.clone();
        let file = places.config_file("pen.conf").expect("a settings folder");
        std::fs::create_dir_all(file.parent().expect("a file is in a folder")).expect("it is made");
        std::fs::write(&file, "format = 2\n").expect("a newer build's file");
        let mut app = app_over(places);
        set(&mut app, PenButton::Lower, PenAction::Smooth);
        let said = app.not_kept().unwrap_or_default();
        assert!(said.contains("pen.conf"), "{said:?}");
        assert!(app.status.contains("Smooth"), "{}", app.status);
    }

    fn any_button() -> impl Strategy<Value = PenButton> {
        prop_oneof![
            Just(PenButton::Lower),
            Just(PenButton::Upper),
            Just(PenButton::Third),
            (0u32..4).prop_map(PenButton::Pad),
        ]
    }

    fn any_action() -> impl Strategy<Value = PenAction> {
        proptest::sample::select(PenAction::ALL.to_vec())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]

        /// Whatever the buttons are set to, any presses and releases of any
        /// of them with Preferences up run nothing, and leave nothing held
        /// once they are all let go: no undo, no mirror, no view moved, no
        /// smoothing and no carving, and nothing done when the card closes.
        #[test]
        fn with_preferences_up_no_press_is_acted_on(
            actions in proptest::collection::vec((any_button(), any_action()), 0..6),
            presses in proptest::collection::vec((any_button(), any::<bool>()), 0..24),
        ) {
            let mut app = app();
            update(&mut app, Message::Brush(BrushMessage::Kind(BrushKind::Draw)));
            for (button, action) in actions {
                set(&mut app, button, action);
            }
            three_toggles(&mut app);
            update(&mut app, Message::Preferences(PreferencesMessage::Opened));
            let camera = format!("{:?}", app.camera);
            for (button, pressed) in presses {
                pen(&mut app, button, pressed);
                prop_assert!(mirrored(&app), "undone or toggled behind the card");
                prop_assert_eq!(app.effective_brush().kind, BrushKind::Draw);
                prop_assert_eq!(app.stroke_direction(), BrushDirection::Add);
            }
            update(&mut app, Message::Preferences(PreferencesMessage::Closed));
            for button in [PenButton::Lower, PenButton::Upper, PenButton::Third] {
                pen(&mut app, button, false);
            }
            for index in 0..4 {
                pen(&mut app, PenButton::Pad(index), false);
            }
            prop_assert!(app.pen_buttons.held.is_empty(), "held: {:?}", app.pen_buttons.held);
            prop_assert!(mirrored(&app));
            prop_assert_eq!(format!("{:?}", app.camera), camera);
            prop_assert!(!app.smoothing() && !app.inverting());
        }
    }
}
