// SPDX-License-Identifier: AGPL-3.0-only

//! A control's tip, told to whatever walks the widgets (issue 345).
//!
//! iced's tooltip lays its words out only while the pointer is on it, and
//! gives nothing to an operation, so a button that shows only an icon says
//! nothing a walk of the tree can find. [`Named`] wraps what [`super::tip`]
//! and [`super::side_tip`] make and hands its words to an operation as a
//! [`Tip`], through `Operation::custom`, over the bounds of what it wraps.
//! Everything else it hands straight through: the tree is the content's own,
//! and its layout, events, drawing and overlay are the content's, so it
//! changes nothing on a screen. The tests' presses (`app/pressing.rs`) find
//! an icon button by it.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{self, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay, renderer};
use iced::{Element, Event, Rectangle, Size, Vector, mouse};

use crate::message::Message;

/// What an operation is given: a control's tip.
#[derive(Debug, Clone, PartialEq)]
pub struct Tip(pub String);

/// What an operation is given when all that a [`Tip`] is over has been told:
/// the words between the two are the control's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TipEnds;

/// `content`, telling an operation that it says `name` on hover.
pub struct Named<'a> {
    content: Element<'a, Message>,
    name: String,
}

impl<'a> Named<'a> {
    pub fn new(content: impl Into<Element<'a, Message>>, name: impl Into<String>) -> Self {
        Self { content: content.into(), name: name.into() }
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Named<'_> {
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
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        operation.custom(None, layout.bounds(), &mut Tip(self.name.clone()));
        self.content.as_widget_mut().operate(tree, layout, renderer, operation);
        operation.custom(None, layout.bounds(), &mut TipEnds);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget_mut()
            .update(tree, event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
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
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(tree, layout, renderer, viewport, translation)
    }
}

impl<'a> From<Named<'a>> for Element<'a, Message> {
    fn from(named: Named<'a>) -> Self {
        Element::new(named)
    }
}
