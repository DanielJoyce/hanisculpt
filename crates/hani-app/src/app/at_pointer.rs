// SPDX-License-Identifier: AGPL-3.0-only

//! A card that comes up at the pointer; the tool's, `Hani::tool_menu`; and the
//! key that raises it.
//!
//! Issue 240, the maintainer, 2026-11-30: "Right clicking brings up menu,
//! icons inside don't respond to ui scale size. popup window always
//! appears towards top of screen, not under mouse pointer. Lets swap right
//! click for context menu and use space bar like zbrush does to bring it
//! up."
//!
//! # Why the card came up at the top
//!
//! `Hani::tool_menu` kept the card on screen with a guess of its height:
//! `top = y.min((viewport_height - 660).max(0))`, where 660 was the tallest
//! the card could ever be, sized for the mask's block. A viewport is about
//! 620 high in a 1024 by 768 window, so `viewport_height - 660` is negative,
//! `.max(0)` made it 0 and `y.min(0)` is 0: **at every pointer the card's top
//! was the viewport's top**, and only its x, which had a width that was
//! right, came from the pointer. (The cube's card had the same sum with 250.)
//! Even in a taller window the card was pulled up by what it might have been
//! rather than what it was, 660 for a card that is 230 high with Draw.
//!
//! The height of a card is not known until it is laid out, so a constant
//! cannot be right. [`AtPointer`] is a widget that lays its content out and
//! then places it, by [`corner`], from the size it came out at.
//!
//! # The key
//!
//! Space brings the card up at the pointer, over the viewport, as it does in
//! ZBrush; Space again, Escape or a press outside puts it away. A right
//! click no longer does: a right drag orbits as before and a right click on
//! the navigation cube opens the cube's own menu. Space is not bound in any
//! file: the keys of `viewport::shortcut` are fixed and are listed on the
//! shortcuts card (`app/cards.rs`) and in `docs/help/getting-around.md`, and
//! `keys.conf` is which brush each number picks. So there is no setting to
//! give a control to.
//!
//! Space acts on the press and never on a repeat of it, as most keys do
//! (`viewport::acts_while_held`: held, it would otherwise open and shut the
//! card at the repeat rate); only bare, with no modifier held; and not while
//! a gesture is under way (`gesture_under_way`).
//!
//! # A card taller than the view
//!
//! [`card`] puts the content in a scroll pane held to the view's height and
//! width, so a card that does not fit (the mask's is about 660 high, and at
//! interface size 2 in a 1024-wide window the view is about 140 logical pixels
//! wide) has every control reachable and none crushed: a column laid out in
//! a bounded height gives each child what is left, and the last ones are
//! squeezed until they cannot be pressed. A press anywhere on the card keeps
//! it up (the card is `opaque`: it takes the press, and the viewport under it
//! never sees one); a press in the view outside it puts it away and does
//! nothing else; a press on the dock, the bars or a button over the view puts
//! it away too, and the control pressed acts (`ui/presses.rs`).
//!
//! Space was nobody's before this: the application's key handler
//! (`Hani::on_key`) ignored every named key but Escape and Tab, and no
//! widget takes Space (a button is pressed by the pointer here, as iced's
//! buttons are). A text field that has the caret captures Space as the
//! character it is (`text_input`'s own key handling), and a captured event
//! never reaches `on_key` (`key_event` in `app.rs`), so typing a space in a
//! field, and in a number's, types one.
use glam::Vec2;
use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::{self, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget};
use iced::widget::{column, container, text};
use iced::{Element, Event, Length, Point, Rectangle, Size, Task, Vector, keyboard, mouse};

use super::{CubeMenu, Hani};
use crate::app::TopMenu;
use crate::message::Message;
use crate::theme;

/// Where the top left corner of a card of `card` goes, for a pointer at
/// `at`, in a window of `window`.
///
/// The corner is the pointer's. At the right and the bottom edge, where the
/// card would run out of the window, the card goes to the other side of the
/// pointer, so its right or its bottom edge is at the pointer, and either
/// way it touches the pointer. A card with room on neither side, or one
/// larger than the window, is held inside the window as far as it can be
/// and no longer touches the pointer: the window's edge forbids it.
pub fn corner(at: Point, card: Size, window: Size) -> Point {
    // A pointer outside the window is taken to the nearest place inside it.
    let at = Point::new(at.x.clamp(0.0, window.width), at.y.clamp(0.0, window.height));
    Point::new(along(at.x, card.width, window.width), along(at.y, card.height, window.height))
}

/// One axis of [`corner`].
fn along(at: f32, card: f32, room: f32) -> f32 {
    if at + card <= room {
        at
    } else if at - card >= 0.0 {
        at - card
    } else {
        (room - card).max(0.0)
    }
}

/// `content`, placed where it fits best against a pointer. See [`corner`].
pub struct AtPointer<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    at: Point,
    /// Where the card goes, given the pointer, its size and the room.
    place: Place,
}

type Place = fn(Point, Size, Size) -> Point;

/// Where the corner of `card` goes for its middle to be at the pointer, held
/// inside `window`: the palette's, whose tiles are each a short move away.
/// One larger than the window starts at its top left.
pub fn centred(at: Point, card: Size, window: Size) -> Point {
    let along = |at: f32, card: f32, room: f32| (at - card / 2.0).min(room - card).max(0.0);
    Point::new(along(at.x, card.width, window.width), along(at.y, card.height, window.height))
}

/// `content` at `at`, inside whatever it is laid out in.
pub fn at_pointer<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
    at: Point,
    place: Place,
) -> AtPointer<'a, Message, Theme, Renderer> {
    AtPointer { content: content.into(), at, place }
}

/// A card at the pointer: `content` in a scroll pane that is never larger
/// than the view, that takes every press on it, placed by `place`: [`corner`]
/// or [`centred`]. A press on it leaves it up, which `kept` is told
/// (`ui/presses.rs`). See the head of this file.
pub fn card<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
    at: Point,
    place: Place,
    kept: &'a std::cell::Cell<bool>,
) -> Element<'a, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: iced::widget::scrollable::Catalog + 'a,
    Renderer: iced::advanced::text::Renderer + 'a,
{
    use iced::widget::scrollable::{Direction, Scrollbar};
    let scrolling = iced::widget::scrollable(content).direction(Direction::Both {
        vertical: Scrollbar::default(),
        horizontal: Scrollbar::default(),
    });
    at_pointer(crate::ui::presses::keeps(iced::widget::opaque(scrolling), kept), at, place).into()
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for AtPointer<'_, Message, Theme, Renderer>
where
    Renderer: renderer::Renderer,
{
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let window = limits.max();
        let node = self.content.as_widget_mut().layout(
            tree,
            renderer,
            &layout::Limits::new(Size::ZERO, window),
        );
        let place = (self.place)(self.at, node.size(), window);
        layout::Node::with_children(window, vec![node.move_to(place)])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        if let Some(inside) = layout.children().next() {
            self.content.as_widget_mut().operate(tree, inside, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Some(inside) = layout.children().next() {
            self.content
                .as_widget_mut()
                .update(tree, event, inside, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        layout.children().next().map_or(mouse::Interaction::None, |inside| {
            self.content.as_widget().mouse_interaction(tree, inside, cursor, viewport, renderer)
        })
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if let Some(inside) = layout.children().next() {
            self.content.as_widget().draw(tree, renderer, theme, style, inside, cursor, viewport);
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let inside = layout.children().next()?;
        self.content.as_widget_mut().overlay(tree, inside, renderer, viewport, translation)
    }
}

impl<'a, Message, Theme, Renderer> From<AtPointer<'a, Message, Theme, Renderer>>
    for Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: renderer::Renderer + 'a,
{
    fn from(card: AtPointer<'a, Message, Theme, Renderer>) -> Self {
        Element::new(card)
    }
}

/// What is up over the interface and is not a card, one at a time. A press on
/// the view puts it away, and does nothing else.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum OpenMenu {
    /// One of the title bar's.
    Title(TopMenu),
    /// The tool's card, at the pointer in widget pixels: Space, or a button of
    /// the pen set to it.
    Tool(Vec2),
    /// The navigation cube's.
    Cube(CubeMenu),
    /// The palette of brushes, at the pointer in pixels of the viewport. See
    /// `app/studio.rs`.
    Palette(Vec2),
}

impl Hani {
    /// The palette put away, if it is what is up: a brush, a part or a paint
    /// chosen is what it was up for.
    pub(super) fn close_palette(&mut self) {
        if matches!(self.menu, Some(OpenMenu::Palette(_))) {
            self.menu = None;
        }
    }

    /// What Space does: the tool's card at the pointer, or away if it is up.
    ///
    /// Only with the pointer over the viewport, which is where it was last
    /// heard of, and never under a card that is asking something (the caller
    /// holds that guard, as for every key).
    pub(super) fn space_pressed(&mut self) {
        if matches!(self.menu, Some(OpenMenu::Tool(_))) {
            self.menu = None;
            return;
        }
        // A card that came up under a stroke, a drag of the gizmo or of a
        // size would take the pointer and stall it.
        if self.gesture_under_way() {
            return;
        }
        let Some(at) = self.cursor else { return };
        let size = self.viewport_size;
        if at.x < 0.0 || at.y < 0.0 || at.x > size.x || at.y > size.y {
            return;
        }
        self.menu = Some(OpenMenu::Tool(at));
    }

    /// The tool's card at the pen, for a button of the pen set to it: where
    /// the pen last was over the viewport, or the middle of it.
    pub(super) fn menu_at_the_pen(&mut self) {
        if self.gesture_under_way() {
            return;
        }
        let size = self.viewport_size;
        let at = self
            .cursor
            .filter(|at| at.x >= 0.0 && at.y >= 0.0 && at.x <= size.x && at.y <= size.y)
            .unwrap_or(size * 0.5);
        self.menu = Some(OpenMenu::Tool(at));
    }

    /// Whether the pointer is in the middle of something a card would take it
    /// from: a button held down on the view (a stroke, a drag of the gizmo, an
    /// orbit, a pan), a size or a strength being dragged with S or U, a cut
    /// or a Revolve profile being drawn (both sketches, which set `drag`
    /// while the button is down and stay up after it in Edit), or a finger
    /// down (a touch
    /// gesture keeps its own state, `app/touch.rs`, and a one-finger tool
    /// stroke sets `drag` but a waiting finger or two fingers do not).
    ///
    /// The others looked at and not needed: the measure is two clicks and
    /// holds nothing between them; a snip is a modal, so Space is inert already;
    /// the insert turn and a row dragged are with the pointer off the view; the
    /// gizmo, the group gizmo, the ring cut, a pen stroke, the mask and an insert
    /// dragged out all set `drag`. S or U held under a tool that refuses it
    /// moves nothing, so it is asked as heeded (`Hani::sizing_heeded`), not
    /// as held.
    fn gesture_under_way(&self) -> bool {
        self.drag.is_some()
            || self.sizing_heeded()
            || self.sketch.sketcher.is_up()
            || self.touches.any()
    }

    /// A key press that is Space, for [`Hani::on_key`]. Only bare: with any
    /// modifier held, Shift, Ctrl, Alt or the logo key, on any platform, it is
    /// another key and this does nothing. (It is not `modifiers.command()`,
    /// which is Ctrl on Linux and Windows and the logo key on macOS.)
    pub(super) fn on_space(&mut self, modifiers: keyboard::Modifiers) -> Task<Message> {
        if !self.modal_open() && modifiers.is_empty() {
            self.space_pressed();
        }
        Task::none()
    }
}

impl Hani {
    /// The current tool's own controls, at the cursor.
    ///
    /// This is ZBrush's QuickMenu: the documented point of it there is reaching
    /// the brush numbers without moving the cursor to the edge of the screen,
    /// and that is the point of it here. Nomad reaches the same place from the
    /// other direction -- it has no radial menu at all, and its answer is a
    /// bound key plus a drag, which is the `s` and `u` gesture.
    ///
    /// Radius and strength get a typed field as well as a slider, because that
    /// is the thing a slider genuinely cannot do: name an exact 2.5 mm.
    ///
    /// What it draws, and whether live or greyed, is what [`Hani::takes`]
    /// says of the card: the bar's controls in Sculpt and Paint, greyed as
    /// the bar greys them, and in Transform and Print none of the brush's
    /// but a cable's thickness on Place (issues 333, 350 and 443).
    pub(super) fn tool_menu(&self, at: Vec2) -> Element<'_, Message> {
        // As wide as the falloff's five choices are on the bar, and the
        // card's padding either side. It was 210, which left those five 186
        // and made "Smooth" run past its button (seen on a screen, issue 240).
        const WIDTH: f32 = super::FALLOFF_WIDTH + 2.0 * theme::S4;

        let takes = self.takes();
        // The same controls as the context bar over the viewport, built by
        // the same functions, so the two cannot drift: see `app/context.rs`.
        let mut body =
            column![text(self.live_tool_label()).size(theme::LABEL_SIZE).color(theme::TEXT_MUTE),]
                .push(self.radius_number(false, takes.radius.number.on.card))
                .spacing(theme::S3);
        // The same substitution the panel makes: while painting the thing to
        // offer beside the size is what is laid, which carries its own
        // opacity. A menu that listed a strength under PAINT contradicted
        // the panel beside it.
        let weight = takes.weight.number.on.card;
        if self.painting_now() && weight != super::takes::State::Absent {
            body = body.push(self.colour_picker(weight));
        } else {
            body = body.push(self.weight_number(false, weight));
        }
        if let Some(falloff) = self.falloff_choice(takes.falloff.offers, takes.falloff.on.card) {
            body = body.push(crate::ui::sub_label("Falloff")).push(falloff);
        }
        // The mask's block in the pattern's place: it carries a readout of
        // the pattern. See `mask_block`.
        if takes.mask.on.card != super::takes::State::Absent {
            body = body.push(self.mask_block());
        }
        body = body.push(self.pattern_card());

        // At the pointer, turned about it where it would run out of the
        // viewport, by the size it comes out at: the head of this file
        // says why a guess of that size put it at the top every time.
        card(
            container(body).padding(theme::S4).width(Length::Fixed(WIDTH)).style(theme::menu_card),
            iced::Point::new(at.x, at.y),
            corner,
            &self.press_kept,
        )
    }
}

// Four of these lay a widget out with iced's renderer of nothing, `()`, which
// iced has only where debug assertions are on. They are marked so, or the
// tests would not build with `--release`, which is how `what_a_stroke_costs`
// is run.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::*;
    use crate::app::top_card::Page;
    use crate::app::{BrushMessage, FieldMessage};
    use crate::message::{PointerButton, PointerEvent};
    use proptest::prelude::*;

    const SIZE: Vector = Vector::new(640.0, 620.0);

    fn app() -> Hani {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        app.page = None;
        app
    }

    fn space() -> Message {
        Message::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Space),
            modifiers: keyboard::Modifiers::empty(),
        }
    }

    fn move_to(app: &mut Hani, x: f32, y: f32) {
        app.on_pointer(PointerEvent::Moved { position: Vector::new(x, y), size: SIZE });
    }

    proptest! {
        /// For a pointer anywhere in the window and a card of any size that
        /// fits, the card is inside the window and touches the pointer: its
        /// corner is the pointer's, or the pointer is on the edge the card
        /// was turned about.
        #[test]
        fn the_card_is_inside_the_window_and_touches_the_pointer(
            x in 0.0f32..1600.0, y in 0.0f32..1200.0,
            w in 1.0f32..400.0, h in 1.0f32..700.0,
            window_w in 400.0f32..1600.0, window_h in 700.0f32..1200.0,
        ) {
            let window = Size::new(window_w, window_h);
            let at = Point::new(x.min(window_w), y.min(window_h));
            let card = Size::new(w, h);
            let place = corner(at, card, window);
            prop_assert!(place.x >= 0.0 && place.y >= 0.0);
            prop_assert!(place.x + w <= window_w + 0.001, "out at the right: {place:?}");
            prop_assert!(place.y + h <= window_h + 0.001, "out at the foot: {place:?}");
            // Touching: the corner is at the pointer, or the opposite edge is,
            // unless the card has room on neither side of it, which is the
            // window's edge forbidding it.
            if at.x + w <= window_w || at.x - w >= 0.0 {
                prop_assert!(
                    place.x == at.x || (place.x + w - at.x).abs() < 0.001,
                    "the card's sides are not at the pointer's x: {place:?} for {at:?}"
                );
            }
            if at.y + h <= window_h || at.y - h >= 0.0 {
                prop_assert!(
                    place.y == at.y || (place.y + h - at.y).abs() < 0.001,
                    "the card's top and foot are not at the pointer's y: {place:?} for {at:?}"
                );
            }
            // And it turns only where it must: with room below and to the
            // right the corner is the pointer's.
            if at.x + w <= window_w {
                prop_assert_eq!(place.x, at.x);
            }
            if at.y + h <= window_h {
                prop_assert_eq!(place.y, at.y);
            }
        }
    }

    /// The maintainer's picture, in numbers: a viewport 620 high, a pointer
    /// low on the model at y = 442 (550 less the 108 of the bar), and a card
    /// 230 high. The card was at the top, 0, where the sum gave 0. With room
    /// below it is at the pointer; at 442 there is none (442 + 230 is 672 of
    /// 620) and it is above, with its foot at the pointer.
    #[test]
    fn a_pointer_low_in_the_viewport_does_not_send_the_card_to_the_top() {
        let window = Size::new(SIZE.x, SIZE.y);
        let card = Size::new(260.0, 230.0);
        let place = corner(Point::new(292.0, 300.0), card, window);
        assert_eq!(place.x, 292.0);
        assert_eq!(place.y, 300.0, "there is room under the pointer for 230 of 620");
        let place = corner(Point::new(292.0, 442.0), card, window);
        assert_eq!(place.y, 442.0 - 230.0, "no room below: the foot is at the pointer");
        let place = corner(Point::new(292.0, 600.0), card, window);
        assert_eq!(place.y, 600.0 - 230.0, "no room below: the foot is at the pointer");
        let place = corner(Point::new(600.0, 100.0), card, window);
        assert_eq!(place.x, 600.0 - 260.0, "no room at the right: the right edge is at it");
    }

    /// A card larger than the window is held inside as far as it can be.
    #[test]
    fn a_card_taller_than_the_window_is_held_at_the_top() {
        let place =
            corner(Point::new(10.0, 300.0), Size::new(100.0, 900.0), Size::new(640.0, 620.0));
        assert_eq!(place.y, 0.0);
    }

    /// The widget places what it holds by the size it laid out at, which is
    /// the fault: the card was placed by a guess of that size.
    #[cfg(debug_assertions)]
    #[test]
    fn the_widget_places_its_content_by_the_size_it_came_out_at() {
        use iced::widget::{container, space};
        let window = Size::new(640.0, 620.0);
        let limits = layout::Limits::new(Size::ZERO, window);
        for (at, want) in [
            (Point::new(100.0, 100.0), Point::new(100.0, 100.0)),
            (Point::new(100.0, 500.0), Point::new(100.0, 500.0 - 230.0)),
            (Point::new(600.0, 500.0), Point::new(600.0 - 260.0, 500.0 - 230.0)),
        ] {
            let card = container(space().width(260.0).height(230.0));
            let mut element: Element<'_, (), iced::Theme, ()> = at_pointer(card, at, corner).into();
            let mut tree = Tree::new(element.as_widget());
            let node = element.as_widget_mut().layout(&mut tree, &(), &limits);
            let inside = &node.children()[0];
            assert_eq!(inside.size(), Size::new(260.0, 230.0));
            assert_eq!(inside.bounds().position(), want, "for a pointer at {at:?}");
            assert_eq!(node.size(), window, "the widget covers the viewport, and takes nothing");
        }
    }

    fn open_with_space_at(app: &mut Hani, x: f32, y: f32) {
        move_to(app, x, y);
        update(app, space());
    }

    /// Space over the viewport opens the card at the pointer, and Space
    /// again, Escape and a press outside put it away.
    #[test]
    fn space_opens_the_card_at_the_pointer_and_puts_it_away() {
        let mut app = app();
        open_with_space_at(&mut app, 200.0, 440.0);
        assert_eq!(app.menu, Some(OpenMenu::Tool(Vec2::new(200.0, 440.0))), "not at the pointer");

        update(&mut app, space());
        assert!(app.menu.is_none(), "Space again did not put it away");

        open_with_space_at(&mut app, 300.0, 100.0);
        assert!(app.menu.is_some());
        update(&mut app, escape_key());
        assert!(app.menu.is_none(), "Escape did not close it");

        open_with_space_at(&mut app, 300.0, 100.0);
        app.on_pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: Vector::new(50.0, 50.0),
            size: SIZE,
        });
        assert!(app.menu.is_none(), "a press outside did not close it");
    }

    /// A right click opens nothing now; a right drag still turns the camera;
    /// a right click on the cube opens the cube's own menu.
    #[test]
    fn a_right_click_no_longer_opens_it_and_a_right_drag_still_orbits() {
        let mut app = app();
        let centre = Vector::new(SIZE.x / 2.0, SIZE.y / 2.0);
        app.on_pointer(PointerEvent::Pressed {
            button: PointerButton::Right,
            position: centre,
            size: SIZE,
        });
        app.on_pointer(PointerEvent::Released { button: PointerButton::Right });
        assert!(app.menu.is_none(), "a right click opened the card");

        let before = app.camera.yaw;
        app.on_pointer(PointerEvent::Pressed {
            button: PointerButton::Right,
            position: centre,
            size: SIZE,
        });
        app.on_pointer(PointerEvent::Moved {
            position: centre + Vector::new(60.0, 0.0),
            size: SIZE,
        });
        app.on_pointer(PointerEvent::Released { button: PointerButton::Right });
        assert!(app.menu.is_none());
        assert_ne!(app.camera.yaw, before, "the drag did not orbit");
    }

    /// Space over a card that asks something, with the pointer off the
    /// viewport, or with a modifier held, opens nothing.
    #[test]
    fn space_is_left_alone_where_it_would_surprise() {
        let mut app = app();
        // The pointer off the viewport, over a panel.
        open_with_space_at(&mut app, SIZE.x + 80.0, 40.0);
        assert!(app.menu.is_none(), "opened with the pointer off the viewport");
        // Never heard of: no pointer.
        let mut fresh = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(&mut fresh, space());
        assert!(fresh.menu.is_none());
        // A modifier makes it another key.
        move_to(&mut app, 100.0, 100.0);
        update(
            &mut app,
            Message::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Space),
                modifiers: keyboard::Modifiers::SHIFT | keyboard::Modifiers::ALT,
            },
        );
        assert!(app.menu.is_none());
        // Under a card that is asking.
        app.page = Some(Page::Shortcuts);
        update(&mut app, space());
        assert!(app.menu.is_none(), "opened under a card");
    }

    /// S held where it sizes is a gesture, and Space opens no card under
    /// it. Held under a tool that refuses it (the cut taken up with S down,
    /// or S pressed with the cut in hand) it moves nothing, and Space opens
    /// the card. Until round three of pull request 537, S held then `c`
    /// left Space dead until S came up.
    #[test]
    fn space_opens_the_card_under_a_refused_s_and_not_under_a_heeded_one() {
        let (x, y) = (200.0, 200.0);

        let mut heeded = app();
        move_to(&mut heeded, x, y);
        key_down(&mut heeded, "s");
        assert!(heeded.sizing_heeded(), "S held nothing in Sculpt");
        update(&mut heeded, space());
        assert!(heeded.menu.is_none(), "the card came up under a heeded S");

        let mut cut_first = app();
        move_to(&mut cut_first, x, y);
        key_down(&mut cut_first, "c");
        key_down(&mut cut_first, "s");
        update(&mut cut_first, space());
        assert!(cut_first.menu.is_some(), "with the cut in hand, S held kept the card down");

        let mut s_first = app();
        move_to(&mut s_first, x, y);
        key_down(&mut s_first, "s");
        move_to(&mut s_first, x - 12.0, y);
        key_down(&mut s_first, "c");
        assert!(s_first.sizing.is_some(), "S is no longer held, so nothing here is tried");
        assert!(!s_first.sizing_heeded(), "the cut heeded S");
        update(&mut s_first, space());
        assert!(s_first.menu.is_some(), "S held, then the cut taken up, kept the card down");
    }

    /// A text field that has the caret takes Space as a space, and the
    /// application's key handler never hears of it: through iced's own loop,
    /// with a real `text_input`, and then `key_event`, the function that
    /// turns what iced did not take into a message.
    #[cfg(debug_assertions)]
    #[test]
    fn space_in_a_text_field_types_a_space() {
        use iced::widget::text_input;
        use iced_runtime::user_interface::{Cache, UserInterface};

        let mut renderer = ();
        let mut said: Vec<Message> = Vec::new();
        let field: Element<'_, Message, iced::Theme, ()> = text_input("name", "ab")
            .on_input(|typed| crate::app::test_support::typed_in("probe", &typed, 0.0))
            .into();
        let bounds = Size::new(200.0, 40.0);
        let mut interface = UserInterface::build(field, bounds, Cache::default(), &mut renderer);
        let inside = mouse::Cursor::Available(Point::new(20.0, 10.0));
        let click = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let (_, _) = interface.update(
            &[click],
            inside,
            &mut renderer,
            &mut iced::advanced::clipboard::Null,
            &mut said,
        );
        let press = Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Space),
            modified_key: keyboard::Key::Named(keyboard::key::Named::Space),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: Some(" ".into()),
            repeat: false,
        });
        let (_, statuses) = interface.update(
            std::slice::from_ref(&press),
            inside,
            &mut renderer,
            &mut iced::advanced::clipboard::Null,
            &mut said,
        );
        assert_eq!(statuses, [iced::event::Status::Captured], "the field did not take Space");
        assert!(
            said.iter().any(
                |message| matches!(message, Message::Field(FieldMessage::Edited(_, draft)) if draft.typed.contains(' '))
            ),
            "the field did not type a space: {said:?}"
        );
        // And what was captured never becomes a key press.
        assert!(super::super::key_event(press, statuses[0], iced::window::Id::unique()).is_none());
    }

    fn space_event(repeat: bool) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Space),
            modified_key: keyboard::Key::Named(keyboard::key::Named::Space),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: Some(" ".into()),
            repeat,
        })
    }

    /// Holding Space repeats it, and a repeat acts as a second press: open,
    /// shut, open, shut. Space acts on the press only, as every key does that
    /// `viewport::acts_while_held` does not name.
    #[test]
    fn a_held_space_does_not_strobe_the_card() {
        let window = iced::window::Id::unique();
        let status = iced::event::Status::Ignored;
        let mut app = app();
        move_to(&mut app, 200.0, 200.0);
        let mut said = Vec::new();
        for repeat in [false, true, true, true] {
            said.extend(super::super::key_event(space_event(repeat), status, window));
        }
        assert_eq!(said.len(), 1, "the repeats were passed on: {said:?}");
        for message in said {
            update(&mut app, message);
        }
        assert!(app.menu.is_some(), "one press and three repeats left it shut");
    }

    /// Not in the middle of a stroke, a drag of the gizmo, an orbit, a size
    /// being dragged or a cut being drawn: a card that came up would take the
    /// pointer and stall it.
    #[test]
    fn space_is_inert_while_a_gesture_is_under_way() {
        // A button held on the view.
        let mut held = app();
        held.on_pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: Vector::new(300.0, 300.0),
            size: SIZE,
        });
        assert!(held.drag.is_some(), "the fixture holds no drag");
        update(&mut held, space());
        assert!(held.menu.is_none(), "it came up under a drag");
        assert!(held.drag.is_some(), "and the drag was stalled");
        // A right drag, an orbit.
        let mut orbit = app();
        orbit.on_pointer(PointerEvent::Pressed {
            button: PointerButton::Right,
            position: Vector::new(300.0, 300.0),
            size: SIZE,
        });
        update(&mut orbit, space());
        assert!(orbit.menu.is_none(), "it came up under an orbit");
        // A size dragged with S.
        let mut sizing = app();
        move_to(&mut sizing, 300.0, 300.0);
        update(
            &mut sizing,
            Message::Brush(BrushMessage::SizingStarted(crate::app::SizingTarget::Radius)),
        );
        assert!(sizing.sizing.is_some(), "the fixture holds no size");
        update(&mut sizing, space());
        assert!(sizing.menu.is_none(), "it came up under a size");
        // A cut being drawn.
        let mut cutting = app();
        move_to(&mut cutting, 300.0, 300.0);
        update(&mut cutting, Message::ToolChanged(crate::app::Tool::Cut));
        cutting.sketch_pressed(Vec2::new(300.0, 300.0), crate::app::part_tool::CutDrag::Carve);
        update(&mut cutting, space());
        assert!(cutting.menu.is_none(), "it came up under a cut");
        // And with the gesture over, it comes up.
        held.on_pointer(PointerEvent::Released { button: PointerButton::Left });
        update(&mut held, space());
        assert!(held.menu.is_some());
        // A pen's button is the same.
        let mut pen = app();
        move_to(&mut pen, 300.0, 300.0);
        pen.on_pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: Vector::new(300.0, 300.0),
            size: SIZE,
        });
        pen.menu_at_the_pen();
        assert!(pen.menu.is_none(), "the pen's button opened it under a stroke");
    }

    /// Bare Space only. With any one modifier held, on any platform, it does
    /// nothing: not Shift, not Ctrl, not Alt, not the logo key.
    #[test]
    fn space_is_inert_with_any_modifier_held() {
        for modifiers in [
            keyboard::Modifiers::SHIFT,
            keyboard::Modifiers::CTRL,
            keyboard::Modifiers::ALT,
            keyboard::Modifiers::LOGO,
        ] {
            let mut app = app();
            move_to(&mut app, 100.0, 100.0);
            update(
                &mut app,
                Message::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Space),
                    modifiers,
                },
            );
            assert!(app.menu.is_none(), "it opened with {modifiers:?} held");
        }
    }

    /// A card taller than the view scrolls inside itself and no row is
    /// crushed: ten rows of 66 in a view 620 high were squeezed until the last
    /// could not be pressed. And a card wider than the view is held to it.
    #[cfg(debug_assertions)]
    #[test]
    fn a_card_taller_than_the_view_scrolls_and_no_row_is_crushed() {
        use iced::widget::{column, container, space};
        let rows = |width: f32| -> Element<'_, (), iced::Theme, ()> {
            container(column((0..10).map(|_| space().width(width).height(66.0).into())))
                .width(width)
                .into()
        };
        for (window, content_width) in
            [(Size::new(640.0, 620.0), 260.0), (Size::new(140.0, 620.0), 260.0)]
        {
            let limits = layout::Limits::new(Size::ZERO, window);
            let kept = std::cell::Cell::new(false);
            let mut element: Element<'_, (), iced::Theme, ()> =
                card(rows(content_width), Point::new(10.0, 10.0), corner, &kept);
            let mut tree = Tree::new(element.as_widget());
            let node = element.as_widget_mut().layout(&mut tree, &(), &limits);
            // The widget's node holds the card; the card is the scroll pane.
            let pane = &node.children()[0];
            assert!(pane.size().height <= window.height + 0.01, "taller than the view");
            assert!(pane.size().width <= window.width + 0.01, "wider than the view");
            // The pane holds the content as it is: every row its own 66.
            fn leaves(node: &layout::Node, found: &mut Vec<f32>) {
                if node.children().is_empty() {
                    found.push(node.size().height);
                }
                for child in node.children() {
                    leaves(child, found);
                }
            }
            let mut found = Vec::new();
            leaves(pane, &mut found);
            assert_eq!(found.len(), 10);
            assert!(found.iter().all(|height| *height == 66.0), "a row was crushed: {found:?}");
        }
    }

    /// A press on the card, anywhere on it, is the card's and keeps it up; a
    /// press in the view outside it is not taken, so the viewport puts it away.
    #[cfg(debug_assertions)]
    #[test]
    fn a_press_on_the_card_is_taken_and_a_press_beside_it_is_not() {
        use iced::widget::{container, space};
        use iced_runtime::user_interface::{Cache, UserInterface};
        let mut renderer = ();
        let content: Element<'_, (), iced::Theme, ()> =
            container(space().width(100.0).height(80.0)).width(100.0).height(80.0).into();
        let kept = std::cell::Cell::new(false);
        let element = card(content, Point::new(50.0, 50.0), corner, &kept);
        let mut interface =
            UserInterface::build(element, Size::new(400.0, 300.0), Cache::default(), &mut renderer);
        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let mut said: Vec<()> = Vec::new();
        let mut status_at = |at: Point| {
            interface
                .update(
                    std::slice::from_ref(&press),
                    mouse::Cursor::Available(at),
                    &mut renderer,
                    &mut iced::advanced::clipboard::Null,
                    &mut said,
                )
                .1[0]
        };
        assert_eq!(
            status_at(Point::new(100.0, 90.0)),
            iced::event::Status::Captured,
            "on the card"
        );
        assert_eq!(status_at(Point::new(60.0, 60.0)), iced::event::Status::Captured, "on its edge");
        assert_eq!(status_at(Point::new(300.0, 200.0)), iced::event::Status::Ignored, "beside it");
    }

    /// Not while a Revolve profile is being drawn: it once kept its own flag
    /// and set no `drag`, so a card that came up took the pointer and the
    /// line stalled (found by review, by arming Revolve, pressing in the view
    /// and pressing Space). Since issue 389 it is a sketch. Nor with a finger
    /// down.
    #[test]
    fn space_is_inert_while_a_revolve_profile_is_drawn_or_a_finger_is_down() {
        let mut app = app();
        update(&mut app, Message::Revolve(crate::app::RevolveMessage::Armed(true)));
        move_to(&mut app, 300.0, 300.0);
        app.on_pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: Vector::new(300.0, 300.0),
            size: SIZE,
        });
        assert!(app.sketch.sketcher.is_up(), "the fixture is not drawing a profile");
        update(&mut app, space());
        assert!(app.menu.is_none(), "it came up under a Revolve profile");
        assert!(app.sketch.sketcher.is_up(), "and the line was stalled");
        // A dot: refused at the release, and nothing is left up.
        app.on_pointer(PointerEvent::Released { button: PointerButton::Left });
        assert!(!app.sketch.sketcher.is_up(), "a dot was kept as a profile");
        update(&mut app, space());
        assert!(app.menu.is_some(), "it did not come up once the line was done");

        // A finger down.
        let mut touched = self::app();
        move_to(&mut touched, 300.0, 300.0);
        touched.on_pointer(PointerEvent::Touch {
            finger: 1,
            phase: crate::message::TouchPhase::Down,
            position: Vector::new(300.0, 300.0),
            size: SIZE,
        });
        update(&mut touched, space());
        assert!(touched.menu.is_none(), "it came up under a finger");
        touched.on_pointer(PointerEvent::Touch {
            finger: 1,
            phase: crate::message::TouchPhase::Up,
            position: Vector::new(300.0, 300.0),
            size: SIZE,
        });
        update(&mut touched, space());
        assert!(touched.menu.is_some(), "it did not come up with the finger lifted");
    }
}
