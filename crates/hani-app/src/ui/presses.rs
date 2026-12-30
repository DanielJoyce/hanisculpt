// SPDX-License-Identifier: AGPL-3.0-only

//! A press anywhere but on a card that is up (issue 323).
//!
//! A card at the pointer, or a menu of the title bar, goes at a press
//! outside it. The view hears of the presses that reach it and swallows the
//! one that closes a card; one on the dock, the rail, a bar, or a button
//! drawn over the view never reaches it, and left the card up. So the whole
//! interface is wrapped by [`whole`], which says that a press was elsewhere
//! once every widget has had it, and what a press may land on without that
//! is wrapped by [`keeps`]: a card, the view, which answers for itself, and
//! the buttons that open and close a menu, which would otherwise find it
//! shut and open it again. A control pressed elsewhere acts as it does with
//! no card up.
//!
//! The tree is the content's own, handed straight through, as
//! `ui/named.rs`'s is.

use std::cell::Cell;

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{self, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay, renderer};
use iced::{Element, Event, Rectangle, Size, Vector, mouse, touch};

enum Part<Message> {
    /// A press on it leaves the cards to it.
    Keeps,
    /// All there is, with what a press elsewhere sends, if a card is up.
    Whole(Option<Message>),
}

struct Presses<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    /// Whether the press being handed round landed on a part that keeps.
    kept: &'a Cell<bool>,
    part: Part<Message>,
}

/// `content`, a press on which leaves the cards that are up to it.
pub fn keeps<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
    kept: &'a Cell<bool>,
) -> Element<'a, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: 'a,
    Renderer: renderer::Renderer + 'a,
{
    Element::new(Presses { content: content.into(), kept, part: Part::Keeps })
}

/// `content`, the whole interface, sending `elsewhere` after a press that
/// landed on nothing that [`keeps`].
pub fn whole<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
    kept: &'a Cell<bool>,
    elsewhere: Option<Message>,
) -> Element<'a, Message, Theme, Renderer>
where
    Message: Clone + 'a,
    Theme: 'a,
    Renderer: renderer::Renderer + 'a,
{
    Element::new(Presses { content: content.into(), kept, part: Part::Whole(elsewhere) })
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for Presses<'_, Message, Theme, Renderer>
where
    Message: Clone,
    Renderer: renderer::Renderer,
{
    // The tree is the content's own, handed straight through: this widget is
    // not in it, as `pen::PenLayer` is not.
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

    fn size(&self) -> Size<iced::Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<iced::Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.content.as_widget_mut().operate(tree, layout, renderer, operation);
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
        let pressed = match event {
            Event::Mouse(mouse::Event::ButtonPressed(_)) => cursor.position(),
            Event::Touch(touch::Event::FingerPressed { position, .. }) => Some(*position),
            _ => None,
        };
        let outermost = matches!(self.part, Part::Whole(_));
        if pressed.is_some() && outermost {
            self.kept.set(false);
        }
        self.content
            .as_widget_mut()
            .update(tree, event, layout, cursor, renderer, clipboard, shell, viewport);
        let Some(at) = pressed else { return };
        match &self.part {
            Part::Keeps if layout.bounds().contains(at) => self.kept.set(true),
            Part::Whole(Some(elsewhere)) if !self.kept.get() => shell.publish(elsewhere.clone()),
            Part::Keeps | Part::Whole(_) => {}
        }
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
        self.content.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(tree, layout, renderer, viewport, translation)
    }
}
