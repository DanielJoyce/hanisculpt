// SPDX-License-Identifier: AGPL-3.0-only

//! A press on what a view draws, for the tests (issue 345).
//!
//! A test that sends a message straight to `Hani::update` says what the
//! message does, and nothing of whether the button sends it: the reviewer
//! of pull request 344 wired STRUCTURE's Group to `BodyUngrouped` and
//! DISPLAY's Creases to `ShowPaintToggled`, and eighteen tests passed.
//! This module puts a view's `Element` through iced's own loop with no
//! window (`iced_runtime::UserInterface`, as `pen/layer.rs` and
//! `app/at_pointer.rs` do), with the application's own renderer made off
//! screen and its own faces loaded, so the layout is the one a screen gets.
//! It finds a control by the words it shows, moves the pointer to them,
//! presses and lets go, and hands back what the view sent.
//!
//! # How to use it
//!
//! ```ignore
//! let said = Screen::of(app.dock()).press("Group");
//! assert!(matches!(said[..], [Message::BodyGrouped]), "{said:?}");
//! ```
//!
//! - Build what is to be pressed from the application as it stands, press,
//!   then drop the screen and give the messages to `Hani::update` if the
//!   test goes on. A screen borrows the application, so the two cannot be
//!   held at once.
//! - [`Screen::press`] finds the words by what they say, never by where
//!   they come in a list, and panics, listing what is drawn, where they are
//!   not drawn or are drawn more than once. Where the same words are drawn
//!   twice (a falloff's "Smooth" on the dock and the bar), build the
//!   smaller element that holds the one meant: a panel, the bar, the card.
//! - A press on a greyed control sends nothing: an empty `Vec` is greyed,
//!   or words that are no control. [`Screen::shows`] says whether words are
//!   drawn at all, so a test can tell a control greyed from one not drawn.
//! - Words are a `text`, a button's label, or a checkbox's label: what
//!   iced's widgets give an operation (`Operation::text`). A pick list's
//!   choice is not found by this.
//! - A button that shows only an icon is found by its tip:
//!   [`Screen::press_tip`] and [`Screen::has_tip`], with the whole tip as
//!   `ui::tip` was given it. `ui::tip` and `ui::side_tip` tell an
//!   operation their words (`ui/named.rs`); a tooltip made by hand does
//!   not, and is not found.
//! - A screen is [`HEIGHT`] tall so that the whole of a dock fits without
//!   scrolling: words drawn past the bottom of a scrolled pane would be
//!   found and the press would land on nothing, and the test would fail
//!   saying so.
//!
//! # What it needs
//!
//! A graphics adapter, as the offscreen tests of `hani-gpu` do: the
//! renderer that lays text out is iced's `wgpu` one, made with iced's own
//! `Headless::new`. CI has lavapipe. Where there is none, the test fails
//! saying so; it does not pass having pressed nothing. The renderer is
//! made once and shared behind a lock, so the tests that press take turns.

use std::any::Any;
use std::borrow::Cow;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use iced::advanced::renderer::Headless;
use iced::advanced::widget::{Id, Operation};
use iced::{Element, Event, Point, Rectangle, Size, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

use crate::message::Message;
use crate::ui::named::Tip;

/// How wide a screen is: the dock's width and the room either side.
pub(super) const WIDTH: f32 = 1600.0;
/// How tall: more than any dock is, open in full.
pub(super) const HEIGHT: f32 = 6000.0;

/// The application's renderer, made once, off screen.
fn renderer() -> MutexGuard<'static, iced::Renderer> {
    static ONE: OnceLock<Mutex<iced::Renderer>> = OnceLock::new();
    ONE.get_or_init(|| {
        // The faces `main.rs` gives iced, so that a word is as wide here
        // as on a screen.
        {
            let mut fonts = iced::advanced::graphics::text::font_system()
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            for bytes in [
                include_bytes!("../../../../assets/fonts/Inter-Regular.otf").as_slice(),
                include_bytes!("../../../../assets/fonts/Inter-SemiBold.otf").as_slice(),
                include_bytes!("../../../../assets/fonts/Inter-Italic.otf").as_slice(),
            ] {
                fonts.load_font(Cow::Borrowed(bytes));
            }
        }
        let renderer = pollster::block_on(<iced::Renderer as Headless>::new(
            crate::theme::FONT,
            iced::Settings::default().default_text_size,
            None,
        ))
        .expect("no graphics adapter, so nothing can be laid out to press");
        Mutex::new(renderer)
    })
    .lock()
    .unwrap_or_else(PoisonError::into_inner)
}

/// A view laid out with no window, to be pressed.
pub(super) struct Screen<'a> {
    // Dropped before the lock on the renderer it was laid out with.
    interface: UserInterface<'a, Message, iced::Theme, iced::Renderer>,
    renderer: MutexGuard<'static, iced::Renderer>,
}

impl<'a> Screen<'a> {
    /// `view` laid out on a screen [`WIDTH`] by [`HEIGHT`].
    pub(super) fn of(view: impl Into<Element<'a, Message>>) -> Self {
        let mut renderer = renderer();
        let interface =
            UserInterface::build(view, Size::new(WIDTH, HEIGHT), Cache::default(), &mut renderer);
        Self { interface, renderer }
    }

    /// Every word drawn, in the order the view lays them out, and where.
    pub(super) fn words(&mut self) -> Vec<(String, Rectangle)> {
        self.walk().words
    }

    /// How many times `label` is drawn, whole.
    pub(super) fn count(&mut self, label: &str) -> usize {
        self.words().iter().filter(|(words, _)| words == label).count()
    }

    /// Whether `label` is drawn.
    pub(super) fn shows(&mut self, label: &str) -> bool {
        self.count(label) > 0
    }

    /// Press `label` with the left button and let go, the pointer on the
    /// middle of the words, and hand back what the view sent. Empty for a
    /// greyed control. Panics where `label` is not drawn exactly once.
    pub(super) fn press(&mut self, label: &str) -> Vec<Message> {
        let words = self.walk().words;
        self.press_one(label, &words, "drawn")
    }

    /// Every tip, in the order the view lays them out, over what it is the
    /// tip of.
    pub(super) fn tips(&mut self) -> Vec<(String, Rectangle)> {
        self.walk().tips
    }

    /// Whether a control whose tip is `tip` is drawn.
    pub(super) fn has_tip(&mut self, tip: &str) -> bool {
        self.tips().iter().any(|(said, _)| said == tip)
    }

    /// Press the control whose tip is `tip`, as [`Screen::press`] presses
    /// words: for a button that shows only an icon. `tip` is the whole tip,
    /// as `ui::tip` was given it.
    pub(super) fn press_tip(&mut self, tip: &str) -> Vec<Message> {
        let tips = self.tips();
        self.press_one(tip, &tips, "a tip")
    }

    fn walk(&mut self) -> Words {
        let mut found = Words::default();
        self.interface.operate(&self.renderer, &mut found);
        found
    }

    fn press_one(
        &mut self,
        wanted: &str,
        among: &[(String, Rectangle)],
        what: &str,
    ) -> Vec<Message> {
        let at: Vec<Rectangle> =
            among.iter().filter(|(found, _)| found == wanted).map(|(_, bounds)| *bounds).collect();
        let [bounds] = at[..] else {
            let found: Vec<&str> = among.iter().map(|(found, _)| found.as_str()).collect();
            panic!("{wanted:?} is {what} {} times, not once, among {found:?}", at.len());
        };
        let middle = bounds.center();
        assert!(
            Rectangle::with_size(Size::new(WIDTH, HEIGHT)).contains(middle),
            "{wanted:?} is off the screen, at {middle:?}"
        );
        self.press_at(middle)
    }

    /// A left press and release at `at`, and what the view sent.
    fn press_at(&mut self, at: Point) -> Vec<Message> {
        let left = mouse::Button::Left;
        let events = [
            Event::Mouse(mouse::Event::CursorMoved { position: at }),
            Event::Mouse(mouse::Event::ButtonPressed(left)),
            Event::Mouse(mouse::Event::ButtonReleased(left)),
        ];
        let mut said = Vec::new();
        let _ = self.interface.update(
            &events,
            mouse::Cursor::Available(at),
            &mut self.renderer,
            &mut iced::advanced::clipboard::Null,
            &mut said,
        );
        said
    }
}

/// The operation that gathers the words, and the tips.
#[derive(Default)]
struct Words {
    words: Vec<(String, Rectangle)>,
    tips: Vec<(String, Rectangle)>,
}

impl Operation for Words {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &str) {
        self.words.push((text.to_string(), bounds));
    }

    fn custom(&mut self, _id: Option<&Id>, bounds: Rectangle, state: &mut dyn Any) {
        if let Some(Tip(said)) = state.downcast_ref::<Tip>() {
            self.tips.push((said.clone(), bounds));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::{button, checkbox, column, text};

    /// The helper on a view of its own making: each button sends its own,
    /// a greyed one nothing, a label nothing, and words drawn twice or not
    /// at all are refused rather than guessed at.
    #[test]
    fn a_press_reaches_the_button_it_names_and_no_other() {
        let view: Element<'_, Message> = column![
            button(text("First")).on_press(Message::BodyGrouped),
            text("A label"),
            button(text("Greyed")),
            button(text("Second")).on_press(Message::BodyUngrouped),
            checkbox(false).label("Ticked").on_toggle(|_| Message::ShowCavityToggled),
        ]
        .into();
        let mut screen = Screen::of(view);
        assert!(matches!(screen.press("Second")[..], [Message::BodyUngrouped]));
        assert!(matches!(screen.press("First")[..], [Message::BodyGrouped]));
        assert!(matches!(screen.press("Ticked")[..], [Message::ShowCavityToggled]));
        assert!(screen.press("Greyed").is_empty(), "a greyed button sent something");
        assert!(screen.press("A label").is_empty());
        assert!(screen.shows("Greyed"));
        assert!(!screen.shows("Third"));
    }

    /// An icon button is found by its tip, and a greyed one sends nothing.
    #[test]
    fn an_icon_is_pressed_by_its_tip() {
        use crate::icon::IconName;
        use crate::ui::icon_button;
        let view: Element<'_, Message> = column![
            icon_button(IconName::Plus, "Add").on_press(Message::BodyGrouped),
            icon_button(IconName::Trash, "Take away"),
            icon_button(IconName::Copy, "Copy").on_press(Message::BodyUngrouped),
        ]
        .into();
        let mut screen = Screen::of(view);
        assert!(matches!(screen.press_tip("Copy")[..], [Message::BodyUngrouped]));
        assert!(matches!(screen.press_tip("Add")[..], [Message::BodyGrouped]));
        assert!(screen.press_tip("Take away").is_empty(), "a greyed icon sent something");
        assert!(screen.has_tip("Take away"));
        assert!(!screen.has_tip("Split"));
    }

    #[test]
    #[should_panic(expected = "is drawn 2 times")]
    fn words_drawn_twice_are_refused() {
        let view: Element<'_, Message> = column![
            button(text("Twice")).on_press(Message::BodyGrouped),
            button(text("Twice")).on_press(Message::BodyUngrouped),
        ]
        .into();
        let _ = Screen::of(view).press("Twice");
    }

    #[test]
    #[should_panic(expected = "is drawn 0 times")]
    fn words_not_drawn_are_refused() {
        let view: Element<'_, Message> = column![text("Here")].into();
        let _ = Screen::of(view).press("Elsewhere");
    }
}
