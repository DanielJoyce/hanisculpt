// SPDX-License-Identifier: AGPL-3.0-only

//! A press on what a view draws, for the tests (issue 345).
//!
//! A test that sends a message straight to `Hani::update` says what the
//! message does, and nothing of whether the button sends it: the reviewer
//! of pull request 344 wired STRUCTURE's Group to `Ungrouped` and
//! DISPLAY's Creases to `ViewMessage::PaintToggled`, and eighteen tests passed.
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
//! if pressing::stands_down("STRUCTURE's Group") {
//!     return;
//! }
//! let said = Screen::of(app.dock()).press("Group");
//! assert!(matches!(said[..], [Message::Outliner(OutlinerMessage::Grouped)]), "{said:?}");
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
//! - Words that are drawn where no press can reach them are refused:
//!   clipped to nothing, or scrolled out of a pane that scrolls (a screen
//!   is taken as never scrolled). What is left: words under something
//!   that takes the press first, an opaque layer or an overlay, are found
//!   and pressed, and the press sends nothing, as a greyed control's does.
//!   So a test that asserts a press sends nothing first presses a control
//!   that is live on the same screen, in the same state, and sees it send.
//! - Words are a `text`, a button's label, or a checkbox's label: what
//!   iced's widgets give an operation (`Operation::text`). A pick list's
//!   choice is not found by this.
//! - A button that shows only an icon is found by its tip:
//!   [`Screen::press_tip`] and [`Screen::has_tip`], with the whole tip as
//!   `ui::tip` was given it. `ui::tip` and `ui::side_tip` tell an
//!   operation their words (`ui/named.rs`); a tooltip made by hand does
//!   not, and is not found.
//! - A screen is [`HEIGHT`] tall so that the whole of a dock fits in its
//!   pane without scrolling; words past the bottom of it are refused, as
//!   above, and the test fails saying so.
//! - One screen at a time on a thread: a screen holds the one renderer
//!   until it is dropped, and a second made while the first is alive is
//!   refused, saying so, where it would wait for ever.
//!
//! # What it needs
//!
//! A graphics adapter, as the offscreen tests of `hani-gpu` do: the
//! renderer that lays text out is iced's `wgpu` one, made with iced's own
//! `Headless::new`. A test that presses begins with [`stands_down`], which
//! on a machine with no adapter says so and has the test return, as
//! `hani-gpu`'s do, and where an adapter is required (CI and the gate, by
//! `hani_gpu::testing::REQUIRE_ADAPTER`) fails instead, so that no test
//! passes there having pressed nothing. The renderer is made once and
//! shared behind a lock, so the tests that press take turns.

use std::any::Any;
use std::borrow::Cow;
use std::cell::Cell;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use iced::advanced::renderer::Headless;
use iced::advanced::widget::operation::Scrollable;
use iced::advanced::widget::{Id, Operation};
use iced::{Element, Event, Point, Rectangle, Size, Vector, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

use crate::message::Message;
use crate::ui::named::{Tip, TipEnds};

/// How wide a screen is: the dock's width and the room either side.
pub(super) const WIDTH: f32 = 1600.0;
/// How tall: more than any dock is, open in full.
pub(super) const HEIGHT: f32 = 6000.0;

thread_local! {
    /// Whether a [`Screen`] is alive on this thread, holding the renderer.
    static HOLDING: Cell<bool> = const { Cell::new(false) };
}

/// Whether a test that presses must stand down, saying so: `true` on a
/// machine with no graphics adapter, where the test returns at once, as
/// `hani-gpu`'s offscreen tests do. Where an adapter is required (CI and
/// the gate) it fails instead, by the renderer's one rule
/// (`hani_gpu::testing::no_adapter`), so that no test there passes having
/// pressed nothing. A test that presses begins
///
/// ```ignore
/// if pressing::stands_down("falloff over a part") {
///     return;
/// }
/// ```
pub(super) fn stands_down(what: &str) -> bool {
    hani_gpu::testing::no_adapter(shared().is_some(), what)
}

/// The application's renderer, held for one screen, and [`HOLDING`] for as
/// long: let go of with it, by a panic too, while a view is being laid out or
/// after.
struct Held(MutexGuard<'static, iced::Renderer>);

impl Drop for Held {
    fn drop(&mut self) {
        // The lock itself goes with the field, just after.
        HOLDING.set(false);
    }
}

impl std::ops::Deref for Held {
    type Target = iced::Renderer;

    fn deref(&self) -> &iced::Renderer {
        &self.0
    }
}

impl std::ops::DerefMut for Held {
    fn deref_mut(&mut self) -> &mut iced::Renderer {
        &mut self.0
    }
}

/// The application's renderer, held for one screen.
fn renderer() -> Held {
    assert!(
        !HOLDING.get(),
        "a second Screen made on this thread while the first is alive: a Screen holds \
         the one renderer until it is dropped, so drop the first before making the next"
    );
    let shared = shared().expect(
        "no graphics adapter, so nothing can be laid out to press: a test that presses \
         begins with `pressing::stands_down`",
    );
    let held = shared.lock().unwrap_or_else(PoisonError::into_inner);
    HOLDING.set(true);
    Held(held)
}

/// The application's renderer, made once, off screen, or none on a
/// machine with no graphics adapter.
fn shared() -> Option<&'static Mutex<iced::Renderer>> {
    static ONE: OnceLock<Option<Mutex<iced::Renderer>>> = OnceLock::new();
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
        pollster::block_on(<iced::Renderer as Headless>::new(
            crate::theme::FONT,
            iced::Settings::default().default_text_size,
            None,
        ))
        .map(Mutex::new)
    })
    .as_ref()
}

/// A view laid out with no window, to be pressed.
pub(super) struct Screen<'a> {
    // Dropped before the lock on the renderer it was laid out with.
    interface: UserInterface<'a, Message, iced::Theme, iced::Renderer>,
    renderer: Held,
}

impl<'a> Screen<'a> {
    /// `view` laid out on a screen [`WIDTH`] by [`HEIGHT`].
    pub(super) fn of(view: impl Into<Element<'a, Message>>) -> Self {
        Self::sized(view, Size::new(WIDTH, HEIGHT))
    }

    /// `view` laid out in a window of `size`, for where things are in it.
    pub(super) fn sized(view: impl Into<Element<'a, Message>>, size: Size) -> Self {
        let mut renderer = renderer();
        let interface = UserInterface::build(view, size, Cache::default(), &mut renderer);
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

    /// Every control that has a tip, with the words in it, and every word
    /// that is in none.
    pub(super) fn controls(&mut self) -> Vec<Control> {
        self.walk().controls
    }

    /// Every word and every tip drawn: what a control is found by, whether it
    /// has the one, the other or both.
    pub(super) fn says(&mut self) -> Vec<String> {
        let Words { words, tips, .. } = self.walk();
        words.into_iter().chain(tips).map(|(said, _)| said).collect()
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
        assert!(
            bounds.width > 0.0 && bounds.height > 0.0,
            "{wanted:?} is drawn where no press can reach it, with no room left of it at \
             {bounds:?} (clipped to nothing, or outside the pane that scrolls round it), \
             so a press would send nothing for a reason that is not greying"
        );
        let middle = bounds.center();
        assert!(
            Rectangle::with_size(Size::new(WIDTH, HEIGHT)).contains(middle),
            "{wanted:?} is off the screen, at {middle:?}"
        );
        self.press_at(middle)
    }

    /// A left press and release at `at`, and what the view sent.
    pub(super) fn press_at(&mut self, at: Point) -> Vec<Message> {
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

    /// The keys `keys` pressed one after another between two frames, with
    /// `modifiers` held, and what the view sent.
    pub(super) fn type_keys(
        &mut self,
        keys: &[iced::keyboard::Key],
        modifiers: iced::keyboard::Modifiers,
    ) -> Vec<Message> {
        let held = Event::Keyboard(iced::keyboard::Event::ModifiersChanged(modifiers));
        let presses = keys.iter().map(|key| {
            let mut event = super::test_support::key_window_event("x", modifiers);
            if let Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key: pressed,
                modified_key,
                text,
                ..
            }) = &mut event
            {
                (*pressed, *modified_key) = (key.clone(), key.clone());
                *text = match key {
                    iced::keyboard::Key::Character(typed) => Some(typed.clone()),
                    _ => None,
                };
            }
            event
        });
        let events: Vec<Event> = std::iter::once(held).chain(presses).collect();
        let mut said = Vec::new();
        let _ = self.interface.update(
            &events,
            mouse::Cursor::Unavailable,
            &mut self.renderer,
            &mut iced::advanced::clipboard::Null,
            &mut said,
        );
        said
    }
}

/// A press as the running application gets one: the pointer moved onto
/// `label`, the button down, the button up, each in a pass of its own
/// through iced's loop, with what each pass sent given to `update` and the
/// view built again before the next, its widgets' state carried over.
/// Hands back everything sent.
pub(super) fn press_in_passes<A>(
    app: &mut A,
    view: impl for<'a> Fn(&'a A) -> Element<'a, Message>,
    update: impl FnMut(&mut A, Message),
    size: Size,
    label: &str,
) -> Vec<Message> {
    let mut window = Window::new(size);
    let at = {
        let mut renderer = renderer();
        let mut interface = UserInterface::build(view(app), size, window.take(), &mut renderer);
        let mut found = Words::default();
        interface.operate(&renderer, &mut found);
        let at: Vec<Rectangle> = found
            .words
            .iter()
            .filter(|(words, _)| words == label)
            .map(|(_, bounds)| *bounds)
            .collect();
        window.cache = Some(interface.into_cache());
        let [bounds] = at[..] else {
            panic!("{label:?} is drawn {} times, not once", at.len());
        };
        bounds.center()
    };
    window.press_at(app, view, update, at)
}

/// A window whose widgets keep their state from one press to the next, as
/// the running application's do: what a second press finds (a double
/// press, a field in focus, a pane scrolled) is what the first left.
pub(super) struct Window {
    size: Size,
    cache: Option<Cache>,
}

impl Window {
    pub(super) fn new(size: Size) -> Self {
        Self { size, cache: None }
    }

    fn take(&mut self) -> Cache {
        self.cache.take().unwrap_or_default()
    }

    /// The pointer moved to `at`, the left button down, and up, each in a
    /// pass of its own through iced's loop, with what each pass sent given
    /// to `update` and the view built again before the next. Hands back
    /// everything sent.
    pub(super) fn press_at<A>(
        &mut self,
        app: &mut A,
        view: impl for<'a> Fn(&'a A) -> Element<'a, Message>,
        update: impl FnMut(&mut A, Message),
        at: Point,
    ) -> Vec<Message> {
        let left = mouse::Button::Left;
        let events = [
            Event::Mouse(mouse::Event::CursorMoved { position: at }),
            Event::Mouse(mouse::Event::ButtonPressed(left)),
            Event::Mouse(mouse::Event::ButtonReleased(left)),
        ];
        self.passes(app, view, update, events, at)
    }

    /// A finger put down at `at` and lifted, as [`Self::press_at`].
    pub(super) fn touch_at<A>(
        &mut self,
        app: &mut A,
        view: impl for<'a> Fn(&'a A) -> Element<'a, Message>,
        update: impl FnMut(&mut A, Message),
        at: Point,
    ) -> Vec<Message> {
        let (id, position) = (iced::touch::Finger(1), at);
        let events = [
            Event::Touch(iced::touch::Event::FingerPressed { id, position }),
            Event::Touch(iced::touch::Event::FingerLifted { id, position }),
        ];
        self.passes(app, view, update, events, at)
    }

    /// A finger put down at `from`, moved to `to` and lifted there.
    pub(super) fn drag_a_finger<A>(
        &mut self,
        app: &mut A,
        view: impl for<'a> Fn(&'a A) -> Element<'a, Message>,
        update: impl FnMut(&mut A, Message),
        from: Point,
        to: Point,
    ) -> Vec<Message> {
        let id = iced::touch::Finger(1);
        let events = [
            Event::Touch(iced::touch::Event::FingerPressed { id, position: from }),
            Event::Touch(iced::touch::Event::FingerMoved { id, position: to }),
            Event::Touch(iced::touch::Event::FingerLifted { id, position: to }),
        ];
        self.passes(app, view, update, events, from)
    }

    /// Each of `events`, with the pointer at `at`, in a pass of its own.
    fn passes<A>(
        &mut self,
        app: &mut A,
        view: impl for<'a> Fn(&'a A) -> Element<'a, Message>,
        mut update: impl FnMut(&mut A, Message),
        events: impl IntoIterator<Item = Event>,
        at: Point,
    ) -> Vec<Message> {
        let mut renderer = renderer();
        let mut all = Vec::new();
        for event in events {
            let mut said = Vec::new();
            let mut interface =
                UserInterface::build(view(app), self.size, self.take(), &mut renderer);
            let _ = interface.update(
                &[event],
                mouse::Cursor::Available(at),
                &mut renderer,
                &mut iced::advanced::clipboard::Null,
                &mut said,
            );
            self.cache = Some(interface.into_cache());
            for message in said {
                all.push(message.clone());
                update(app, message);
            }
        }
        all
    }
}

/// The operation that gathers the words, and the tips, each with as much
/// of it as the panes that scroll round it let be seen: none, a rectangle
/// of no room, for words scrolled out of their pane.
#[derive(Default)]
struct Words {
    words: Vec<(String, Rectangle)>,
    tips: Vec<(String, Rectangle)>,
    /// The panes that scroll round what is being walked, outermost first.
    panes: Vec<Rectangle>,
    /// A pane that scrolls, met and not yet gone into: iced's scrollable
    /// tells an operation of itself and then traverses its content.
    entering: Option<Rectangle>,
    /// What each tip is over, and what is under none, in the order met.
    controls: Vec<Control>,
    /// The tips being gone through, by their place in `controls`, outermost
    /// first.
    under: Vec<usize>,
}

/// The words of a control and its tip.
#[derive(Debug, Clone)]
pub(super) struct Control {
    /// Every word in it, or a word that is in no control with a tip.
    pub(super) words: Vec<String>,
    pub(super) tip: Option<String>,
    /// As much of it as is seen.
    pub(super) at: Rectangle,
}

impl Words {
    /// As much of `bounds` as every pane round it shows. Taken as never
    /// scrolled, as a screen just made is.
    fn seen(&self, bounds: Rectangle) -> Rectangle {
        self.panes
            .iter()
            .try_fold(bounds, |seen, pane| seen.intersection(pane))
            .unwrap_or(Rectangle::new(bounds.position(), Size::ZERO))
    }
}

impl Operation for Words {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        let pane = self.entering.take();
        if let Some(pane) = pane {
            self.panes.push(pane);
        }
        operate(self);
        if pane.is_some() {
            self.panes.pop();
        }
    }

    fn container(&mut self, _id: Option<&Id>, _bounds: Rectangle) {
        self.entering = None;
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        _content_bounds: Rectangle,
        _translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.entering = Some(bounds);
    }

    fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, text: &str) {
        let at = self.seen(bounds);
        self.words.push((text.to_string(), at));
        for control in &self.under {
            self.controls[*control].words.push(text.to_string());
        }
        if self.under.is_empty() {
            self.controls.push(Control { words: vec![text.to_string()], tip: None, at });
        }
    }

    fn custom(&mut self, _id: Option<&Id>, bounds: Rectangle, state: &mut dyn Any) {
        if let Some(Tip(said)) = state.downcast_ref::<Tip>() {
            let at = self.seen(bounds);
            self.tips.push((said.clone(), at));
            self.under.push(self.controls.len());
            self.controls.push(Control { words: Vec::new(), tip: Some(said.clone()), at });
        } else if state.is::<TipEnds>() {
            self.under.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{OutlinerMessage, ViewMessage};
    use iced::widget::{button, checkbox, column, container, scrollable, space, text};

    /// What a press that is refused says.
    fn refusal(press: impl FnOnce() + std::panic::UnwindSafe) -> String {
        let why = std::panic::catch_unwind(press).expect_err("the press was not refused");
        match why.downcast::<String>() {
            Ok(said) => *said,
            Err(why) => why.downcast_ref::<&str>().map(|said| said.to_string()).unwrap_or_default(),
        }
    }

    /// A test's own device can be had while iced's is alive, which it is
    /// from the first screen laid out to the end of the program. On Windows
    /// it could not: the two are one device there, and the asking took it
    /// away (issue 779).
    #[test]
    fn a_device_can_be_had_beside_iceds() {
        if stands_down("a device beside iced's") {
            return;
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "there is an adapter, iced's: with no device beside it this fails, \
                      where `device_or_skip` would skip"
        )]
        let beside = hani_gpu::testing::device();
        assert!(beside.is_some(), "no device beside iced's");
    }

    /// A value of `HANI_REQUIRE_ADAPTER` that says neither yes nor no is
    /// refused by a test that presses as by one that draws, with an adapter
    /// or without (issue 483): one of them, run by a harness of its own.
    #[test]
    fn a_wrong_value_of_the_variable_is_refused_by_a_test_that_presses() {
        let run = std::process::Command::new(std::env::current_exe().expect("the test binary"))
            .args([
                "--exact",
                "app::pressing::tests::a_press_reaches_the_button_it_names_and_no_other",
            ])
            .args(["--nocapture"])
            .env(hani_gpu::testing::REQUIRE_ADAPTER, "true")
            .output()
            .expect("the test binary runs");
        let said = String::from_utf8_lossy(&run.stderr);
        assert!(!run.status.success(), "it passed: {said}");
        assert!(said.contains("HANI_REQUIRE_ADAPTER is \"true\": set it to 1"), "{said}");
    }

    /// The helper on a view of its own making: each button sends its own,
    /// a greyed one nothing, a label nothing, and words drawn twice or not
    /// at all are refused rather than guessed at.
    #[test]
    fn a_press_reaches_the_button_it_names_and_no_other() {
        if stands_down("a press reaches the button it names") {
            return;
        }
        let view: Element<'_, Message> = column![
            button(text("First")).on_press(Message::Outliner(OutlinerMessage::Grouped)),
            text("A label"),
            button(text("Greyed")),
            button(text("Second")).on_press(Message::Outliner(OutlinerMessage::Ungrouped)),
            checkbox(false)
                .label("Ticked")
                .on_toggle(|_| Message::View(ViewMessage::CavityToggled)),
        ]
        .into();
        let mut screen = Screen::of(view);
        assert!(matches!(
            screen.press("Second")[..],
            [Message::Outliner(OutlinerMessage::Ungrouped)]
        ));
        assert!(matches!(screen.press("First")[..], [Message::Outliner(OutlinerMessage::Grouped)]));
        assert!(matches!(screen.press("Ticked")[..], [Message::View(ViewMessage::CavityToggled)]));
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
        if stands_down("an icon is pressed by its tip") {
            return;
        }
        let view: Element<'_, Message> = column![
            icon_button(IconName::Plus, "Add")
                .on_press(Message::Outliner(OutlinerMessage::Grouped)),
            icon_button(IconName::Trash, "Take away"),
            icon_button(IconName::Copy, "Copy")
                .on_press(Message::Outliner(OutlinerMessage::Ungrouped)),
        ]
        .into();
        let mut screen = Screen::of(view);
        assert!(matches!(
            screen.press_tip("Copy")[..],
            [Message::Outliner(OutlinerMessage::Ungrouped)]
        ));
        assert!(matches!(
            screen.press_tip("Add")[..],
            [Message::Outliner(OutlinerMessage::Grouped)]
        ));
        assert!(screen.press_tip("Take away").is_empty(), "a greyed icon sent something");
        assert!(screen.has_tip("Take away"));
        assert!(!screen.has_tip("Split"));
    }

    #[test]
    fn words_drawn_twice_are_refused() {
        if stands_down("words drawn twice are refused") {
            return;
        }
        let why = refusal(|| {
            let view: Element<'_, Message> = column![
                button(text("Twice")).on_press(Message::Outliner(OutlinerMessage::Grouped)),
                button(text("Twice")).on_press(Message::Outliner(OutlinerMessage::Ungrouped)),
            ]
            .into();
            let _ = Screen::of(view).press("Twice");
        });
        assert!(why.contains("is drawn 2 times"), "{why}");
    }

    #[test]
    fn words_not_drawn_are_refused() {
        if stands_down("words not drawn are refused") {
            return;
        }
        let why = refusal(|| {
            let view: Element<'_, Message> = column![text("Here")].into();
            let _ = Screen::of(view).press("Elsewhere");
        });
        assert!(why.contains("is drawn 0 times"), "{why}");
    }

    /// Words scrolled out of the pane that holds them, or clipped to
    /// nothing, are refused: a press there reaches nothing and would send
    /// nothing, as a greyed control does (the review of pull request 362,
    /// T2). Words partly in their pane are pressed where they show.
    #[test]
    fn words_out_of_reach_are_refused() {
        if stands_down("words out of reach are refused") {
            return;
        }
        let scrolled = || -> Element<'static, Message> {
            column![
                scrollable(column![
                    button(text("Half")).on_press(Message::Outliner(OutlinerMessage::Ungrouped)),
                    space().height(500),
                    button(text("Deep")).on_press(Message::Outliner(OutlinerMessage::Grouped)),
                ])
                .height(100),
                text("Below"),
            ]
            .into()
        };
        let why = refusal(|| {
            let _ = Screen::of(scrolled()).press("Deep");
        });
        assert!(why.contains("where no press can reach it"), "{why}");
        assert!(matches!(
            Screen::of(scrolled()).press("Half")[..],
            [Message::Outliner(OutlinerMessage::Ungrouped)]
        ));

        let why = refusal(|| {
            let view: Element<'_, Message> = column![
                container(column![
                    space().height(500),
                    button(text("Clipped")).on_press(Message::Outliner(OutlinerMessage::Grouped)),
                ])
                .height(100)
                .clip(true),
                text("Below"),
            ]
            .into();
            let _ = Screen::of(view).press("Clipped");
        });
        assert!(why.contains("where no press can reach it"), "{why}");
    }

    /// A second screen made on a thread while the first is alive is
    /// refused, naming the cause, where it would wait for ever on the
    /// renderer the first holds (the review of pull request 362, T3).
    #[test]
    fn a_second_screen_at_once_is_refused() {
        if stands_down("a second screen at once is refused") {
            return;
        }
        // On a thread of its own: not refused, it waits for ever, and the test
        // is to fail then and not hang.
        let (told, heard) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let why = refusal(|| {
                let first: Element<'_, Message> = text("A").into();
                let second: Element<'_, Message> = text("B").into();
                let _first = Screen::of(first);
                let _second = Screen::of(second);
            });
            // And the first, dropped as the refusal unwound, let go of it.
            let after: Element<'_, Message> = text("C").into();
            let _ = told.send((why, Screen::of(after).shows("C")));
        });
        let (why, after) = heard
            .recv_timeout(hani_core::testing::NOTHING_WILL_COME)
            .expect("the second screen was not refused, and waits, or the first was not let go");
        assert!(why.contains("a second Screen made on this thread"), "{why}");
        assert!(after);
    }

    /// A panic while a view is laid out lets go of the renderer, so that the
    /// next screen on the thread is made and not refused.
    #[test]
    fn a_panic_in_a_layout_leaves_the_next_screen_to_be_made() {
        if stands_down("a panic in a layout") {
            return;
        }
        let why = refusal(|| {
            let view: Element<'_, Message> =
                iced::widget::responsive(|_| panic!("no layout for this")).into();
            let _ = Screen::of(view);
        });
        assert!(why.contains("no layout for this"), "{why}");
        let after: Element<'_, Message> = text("C").into();
        assert!(Screen::of(after).shows("C"));
    }
}
