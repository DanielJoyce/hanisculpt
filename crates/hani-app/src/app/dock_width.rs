// SPDX-License-Identifier: AGPL-3.0-only

//! How wide the dock is: set by dragging the handle between it and the
//! viewport.
//!
//! Asked for by the maintainer on 2026-12-12 (issue 377): "can we make the
//! width of the side bar adjustable too?" The dock was 276 wide, fixed
//! ([`DOCK_WIDTH`]), which cuts a long name of a layer or a paint short and
//! gives a wide window no more room for them.
//!
//! # The handle
//!
//! The room between the viewport and the dock, [`HANDLE`] wide, which was
//! the row's spacing there and is now a `mouse_area`: the pointer over it is
//! the one that says "sideways", a press takes hold, and a double press puts
//! the dock back to the width it came at. It draws nothing until it is
//! held, and then a line of the accent.
//!
//! # The drag
//!
//! A handle eight wide cannot follow a drag itself: the pointer is off it
//! at the first move. So while it is held a layer lies over the whole
//! window ([`Hani::dock_drag_layer`]) that says where the pointer is and
//! when the button comes up. The first place it says is where the drag is
//! measured from, and `mouse_area` says it at the first event it sees
//! (`iced_widget-0.14.2/src/mouse_area.rs`, where a place that differs from
//! the one it remembers is published, and it remembers none at first), so
//! that is the place of the press and not of the first move after it.
//!
//! A button let go outside the window is not over the layer, and the layer
//! says nothing of it. The viewport says every release wherever the pointer
//! is (`viewport::route_pointer`), so `Hani::update_once` lets go on that
//! too.
//!
//! # The limits
//!
//! No narrower than it came, which is what every block in it was laid out
//! for, and no wider than the setting's range ends (`settings::DOCK_WIDTH`),
//! which is where the two are written. The application does not know its
//! window's width, so a window narrower than the dock and the rail together
//! gives the viewport nothing; the handle is still there to drag back.
//!
//! # Kept
//!
//! A setting, written when the handle is let go at a width it was not
//! taken up at, when it is put back, and when the window is closed with it
//! held at a width it was not taken up at (`app/flush.rs`). The handle is
//! the setting's control. A browser keeps no settings file: there the width
//! is as dragged until the page is left, and nothing is said of it.

use iced::widget::{container, mouse_area, space};
use iced::{Element, Length};

use super::Hani;
use crate::message::Message;
use crate::settings::{DOCK_WIDTH as SETTING, Value as _};
use crate::theme;

/// How wide the dock comes, which is the narrowest it is dragged to: the
/// setting's default.
const DOCK_WIDTH: f32 = *SETTING.default();

/// How wide the handle is: the room there was between the viewport and
/// the dock.
pub(super) const HANDLE: f32 = theme::S3;

/// The dock's width, and the drag that is changing it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct DockWidth {
    /// As drawn now.
    pub width: f32,
    drag: Option<Drag>,
}

/// The handle held.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Drag {
    /// Where the pointer was when the layer first said, across the window.
    from: Option<f32>,
    /// How wide the dock was when the handle was taken up.
    width: f32,
}

impl Default for DockWidth {
    fn default() -> Self {
        Self { width: DOCK_WIDTH, drag: None }
    }
}

/// `width` as a width the dock can have: whole, and within the limits.
/// What is no number is the width it came at.
pub(super) fn within(width: f32) -> f32 {
    if !width.is_finite() {
        return DOCK_WIDTH;
    }
    width.round().held(SETTING.range())
}

impl DockWidth {
    /// Whether the handle is held.
    pub(super) fn held(&self) -> bool {
        self.drag.is_some()
    }

    /// A dock as wide as the setting says, to the whole pixel.
    pub(super) fn of(setting: f32) -> Self {
        Self { width: within(setting), drag: None }
    }
}

/// How wide the dock is.
#[derive(Debug, Clone, PartialEq)]
pub enum DockWidthMessage {
    /// The handle between the viewport and the dock pressed.
    Grabbed,
    /// Where the pointer is across the window, with the handle held.
    Dragged(f32),
    /// The button up.
    Dropped,
    /// Back to the width the dock came at.
    Reset,
}

impl Hani {
    /// How wide the dock is drawn.
    pub(super) fn dock_width(&self) -> f32 {
        self.dock_width.width
    }

    pub(super) fn dock_width_changed(&mut self, message: DockWidthMessage) {
        match message {
            DockWidthMessage::Grabbed => {
                self.dock_width.drag = Some(Drag { from: None, width: self.dock_width.width });
            }
            DockWidthMessage::Dragged(at) => {
                let Some(drag) = &mut self.dock_width.drag else {
                    return;
                };
                if !at.is_finite() {
                    return;
                }
                // The dock is on the right: the pointer going left widens it.
                let from = *drag.from.get_or_insert(at);
                self.dock_width.width = within(drag.width - (at - from));
            }
            DockWidthMessage::Dropped => self.dock_let_go(),
            DockWidthMessage::Reset => {
                self.dock_width.drag = None;
                if self.dock_width.width != DOCK_WIDTH {
                    self.dock_width.width = DOCK_WIDTH;
                    self.keep_dock_width();
                }
            }
        }
    }

    /// The handle let go, if it was held: the width it was left at is kept.
    pub(super) fn dock_let_go(&mut self) {
        let Some(drag) = self.dock_width.drag.take() else {
            return;
        };
        if drag.width != self.dock_width.width {
            self.keep_dock_width();
        }
    }

    /// With the handle still held, the width it is at kept, if it is not the
    /// width it was taken up at: for a close in the middle of a drag (issue
    /// 374). The handle stays held. See `app/flush.rs`.
    pub(super) fn keep_held_dock_width(&mut self) {
        let Some(drag) = self.dock_width.drag else {
            return;
        };
        if drag.width != self.dock_width.width {
            self.keep_dock_width();
        }
    }

    fn keep_dock_width(&mut self) {
        self.settings.set(&SETTING, self.dock_width.width);
        self.keep_settings();
    }

    /// The handle, between the viewport and the dock.
    pub(super) fn dock_handle(&self) -> Element<'_, Message> {
        let held = self.dock_width.held();
        let line = container(space().width(Length::Fixed(2.0)).height(Length::Fill)).style(
            move |_: &iced::Theme| iced::widget::container::Style {
                background: held.then(|| theme::ACCENT.into()),
                border: iced::Border { radius: 1.0.into(), ..Default::default() },
                ..Default::default()
            },
        );
        mouse_area(container(line).center_x(Length::Fixed(HANDLE)).height(Length::Fill))
            .interaction(iced::mouse::Interaction::ResizingHorizontally)
            .on_press(Message::DockWidth(DockWidthMessage::Grabbed))
            .on_double_click(Message::DockWidth(DockWidthMessage::Reset))
            .into()
    }

    /// What lies over the whole window while the handle is held, and says
    /// where the pointer is and when the button comes up.
    pub(super) fn dock_drag_layer(&self) -> Option<Element<'_, Message>> {
        if !self.dock_width.held() {
            return None;
        }
        Some(
            mouse_area(space().width(Length::Fill).height(Length::Fill))
                .interaction(iced::mouse::Interaction::ResizingHorizontally)
                .on_move(|at| Message::DockWidth(DockWidthMessage::Dragged(at.x)))
                .on_release(Message::DockWidth(DockWidthMessage::Dropped))
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The widest the dock is dragged to: the end of the setting's range.
    const WIDEST: f32 = *SETTING.range().end();

    /// Folders of its own: a drag let go writes the setting, which an
    /// application built after it on the thread would otherwise read.
    fn app() -> Hani {
        let mut app = crate::app::test_support::app_of_its_own();
        app.page = None;
        app
    }

    fn say(app: &mut Hani, message: DockWidthMessage) {
        let _ = app.update(Message::DockWidth(message));
    }

    /// The handle dragged left widens the dock by as far as the pointer
    /// went from where it was first said to be, and right narrows it; let
    /// go, the width stays, and a move after that changes nothing.
    #[test]
    fn a_drag_of_the_handle_sets_the_width() {
        let mut app = app();
        assert_eq!(app.dock_width(), DOCK_WIDTH);
        say(&mut app, DockWidthMessage::Dragged(100.0));
        assert_eq!(app.dock_width(), DOCK_WIDTH, "a move with the handle not held moved it");

        say(&mut app, DockWidthMessage::Grabbed);
        assert!(app.dock_width.held());
        say(&mut app, DockWidthMessage::Dragged(1000.0));
        assert_eq!(app.dock_width(), DOCK_WIDTH, "the first place said is where it starts");
        say(&mut app, DockWidthMessage::Dragged(940.0));
        assert_eq!(app.dock_width(), DOCK_WIDTH + 60.0);
        say(&mut app, DockWidthMessage::Dragged(960.5));
        assert_eq!(app.dock_width(), (DOCK_WIDTH + 39.5).round());
        say(&mut app, DockWidthMessage::Dropped);
        assert!(!app.dock_width.held());
        say(&mut app, DockWidthMessage::Dragged(500.0));
        assert_eq!(app.dock_width(), (DOCK_WIDTH + 39.5).round());

        // Taken up again, it goes on from where it was left.
        say(&mut app, DockWidthMessage::Grabbed);
        say(&mut app, DockWidthMessage::Dragged(700.0));
        say(&mut app, DockWidthMessage::Dragged(690.0));
        assert_eq!(app.dock_width(), (DOCK_WIDTH + 39.5).round() + 10.0);
    }

    /// The limits, a double press, and a button let go where the layer
    /// does not hear it.
    #[test]
    fn the_width_keeps_to_its_limits_and_goes_back() {
        let mut app = app();
        say(&mut app, DockWidthMessage::Grabbed);
        say(&mut app, DockWidthMessage::Dragged(1000.0));
        say(&mut app, DockWidthMessage::Dragged(-5000.0));
        assert_eq!(app.dock_width(), WIDEST);
        say(&mut app, DockWidthMessage::Dragged(5000.0));
        assert_eq!(app.dock_width(), DOCK_WIDTH);
        say(&mut app, DockWidthMessage::Dragged(f32::NAN));
        assert_eq!(app.dock_width(), DOCK_WIDTH);
        say(&mut app, DockWidthMessage::Dragged(900.0));
        assert_eq!(app.dock_width(), DOCK_WIDTH + 100.0);

        // The button comes up off the window: the viewport says so.
        let _ = app.update(Message::Pointer(crate::message::PointerEvent::Released {
            button: crate::message::PointerButton::Left,
        }));
        assert!(!app.dock_width.held(), "a release the layer did not hear left it held");
        assert_eq!(app.dock_width(), DOCK_WIDTH + 100.0);

        // A double press: the second is a press and then the double.
        say(&mut app, DockWidthMessage::Grabbed);
        say(&mut app, DockWidthMessage::Reset);
        assert!(!app.dock_width.held());
        assert_eq!(app.dock_width(), DOCK_WIDTH);
    }

    /// A release off the window that no one heard is one when the pointer
    /// comes back (issue 398); a drag seen out there goes on.
    #[test]
    fn the_handle_is_let_go_by_a_release_not_heard() {
        use crate::message::PointerEvent::{Entered, Left, Moved};
        let mut app = app();
        say(&mut app, DockWidthMessage::Grabbed);
        let _ = app.update(Message::Pointer(Left));
        let at = iced::Vector::new(900.0, 300.0);
        let _ = app.update(Message::Pointer(Moved { position: at, size: at }));
        let _ = app.update(Message::Pointer(Entered));
        assert!(app.dock_width.held(), "it was seen out there, and let go");
        let _ = app.update(Message::Pointer(Left));
        let _ = app.update(Message::Pointer(Entered));
        assert!(!app.dock_width.held(), "held with no button down");
    }

    /// The width the handle is let go at is the width of the dock the next
    /// time the application starts, and a width put back is put back then
    /// too. A fresh folder is the width the dock comes at.
    #[test]
    fn the_width_let_go_at_is_the_width_at_the_next_start() {
        let mut app = app();
        assert_eq!(app.dock_width(), DOCK_WIDTH, "a fresh folder");
        say(&mut app, DockWidthMessage::Grabbed);
        say(&mut app, DockWidthMessage::Dragged(1000.0));
        say(&mut app, DockWidthMessage::Dragged(864.0));
        say(&mut app, DockWidthMessage::Dropped);
        let places = app.places.clone();
        drop(app);
        let mut app = crate::app::test_support::app_over(places.clone());
        assert_eq!(app.dock_width(), DOCK_WIDTH + 136.0);
        say(&mut app, DockWidthMessage::Reset);
        drop(app);
        assert_eq!(crate::app::test_support::app_over(places).dock_width(), DOCK_WIDTH);
    }

    /// A width kept that is not whole is drawn whole: the store holds it to
    /// the range, and the dock to the pixel.
    #[test]
    fn a_width_kept_between_pixels_is_drawn_whole() {
        let places = app().places.clone();
        let mut settings = crate::settings::Settings::load(&places);
        settings.set(&SETTING, 300.4);
        settings.keep().expect("kept");
        assert_eq!(crate::app::test_support::app_over(places).dock_width(), 300.0);
    }

    /// The handle is where the room between the viewport and the dock is,
    /// takes a press there, and the dock is laid out as wide as it is set:
    /// what is in it starts that much further left.
    #[test]
    fn the_handle_is_pressed_and_the_dock_is_laid_out_at_its_width() {
        use super::super::pressing::{Screen, WIDTH, stands_down};
        if stands_down("dock's handle") {
            return;
        }
        let mut app = app();
        let place_of_bodies = |app: &Hani| {
            let words = Screen::of(app.view()).words();
            let found: Vec<_> = words.iter().filter(|(word, _)| word == "BODIES").collect();
            assert_eq!(found.len(), 1, "BODIES is drawn {} times", found.len());
            found[0].1.x
        };
        let before = place_of_bodies(&app);
        // The window's own padding, the dock, and half the handle.
        let handle = iced::Point::new(WIDTH - theme::S3 - DOCK_WIDTH - HANDLE / 2.0, 400.0);
        let said = Screen::of(app.view()).press_at(handle);
        assert!(
            said.iter()
                .any(|message| matches!(message, Message::DockWidth(DockWidthMessage::Grabbed))),
            "{said:?}"
        );
        // Beside the handle, on the dock, is not the handle.
        let beside = iced::Point::new(handle.x + HANDLE, handle.y);
        let said = Screen::of(app.view()).press_at(beside);
        assert!(!said.iter().any(|message| matches!(message, Message::DockWidth(_))), "{said:?}");

        say(&mut app, DockWidthMessage::Grabbed);
        say(&mut app, DockWidthMessage::Dragged(1000.0));
        say(&mut app, DockWidthMessage::Dragged(880.0));
        // Held, the layer over the window says where the pointer is.
        let said = Screen::of(app.view()).press_at(iced::Point::new(300.0, 300.0));
        assert!(
            said.iter().any(|message| matches!(
                message,
                Message::DockWidth(DockWidthMessage::Dragged(at)) if *at == 300.0
            )),
            "{said:?}"
        );
        assert!(
            said.iter()
                .any(|message| matches!(message, Message::DockWidth(DockWidthMessage::Dropped))),
            "{said:?}"
        );
        say(&mut app, DockWidthMessage::Dropped);
        assert_eq!(app.dock_width(), DOCK_WIDTH + 120.0);
        assert_eq!(place_of_bodies(&app), before - 120.0);
    }

    /// A double press on the handle puts the dock back to the width it
    /// came at, through the whole window with its widgets' state carried
    /// from press to press as the running application carries it. It did
    /// not when the layer over the window was wrapped round the interface
    /// only while the handle was held: the tree was another shape at the
    /// press and at the release, every widget began again, and the handle
    /// never knew its last press (seen on the screen, 2026-12-12).
    #[test]
    fn a_double_press_on_the_handle_puts_the_width_back() {
        use super::super::pressing::{Window, stands_down};
        if stands_down("dock's handle") {
            return;
        }
        let mut app = app();
        say(&mut app, DockWidthMessage::Grabbed);
        say(&mut app, DockWidthMessage::Dragged(1000.0));
        say(&mut app, DockWidthMessage::Dragged(900.0));
        say(&mut app, DockWidthMessage::Dropped);
        assert_eq!(app.dock_width(), DOCK_WIDTH + 100.0);

        let size = iced::Size::new(1400.0, 900.0);
        let handle =
            iced::Point::new(size.width - theme::S3 - app.dock_width() - HANDLE / 2.0, 400.0);
        let update = |app: &mut Hani, message: Message| {
            let _ = app.update(message);
        };
        let mut window = Window::new(size);
        let once = window.press_at(&mut app, |app| app.view(), update, handle);
        assert!(
            once.iter()
                .any(|message| matches!(message, Message::DockWidth(DockWidthMessage::Dropped))),
            "the layer over the window did not hear the button come up: {once:?}"
        );
        assert_eq!(app.dock_width(), DOCK_WIDTH + 100.0, "one press moved it: {once:?}");
        assert!(!app.dock_width.held());
        let twice = window.press_at(&mut app, |app| app.view(), update, handle);
        assert_eq!(app.dock_width(), DOCK_WIDTH, "{twice:?}");
        assert!(!app.dock_width.held());
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// Whatever is dragged, in whatever order, the width is whole and
        /// within its limits.
        #[test]
        fn any_drag_keeps_the_width_within(
            steps in proptest::collection::vec((0u8..4, -4000.0f32..4000.0), 0..40)
        ) {
            let mut app = app();
            for (what, at) in steps {
                say(&mut app, match what {
                    0 => DockWidthMessage::Grabbed,
                    1 => DockWidthMessage::Dropped,
                    2 => DockWidthMessage::Reset,
                    _ => DockWidthMessage::Dragged(at),
                });
                let width = app.dock_width();
                prop_assert!((DOCK_WIDTH..=WIDEST).contains(&width), "{width}");
                prop_assert_eq!(width, width.round());
            }
        }
    }
}
