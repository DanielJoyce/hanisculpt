// SPDX-License-Identifier: AGPL-3.0-only

//! The field a number is typed in (issue 459): iced's text field, with what
//! *Enter* and *Escape* do in it.
//!
//! iced's field is given the message *Enter* sends when it is drawn, so an
//! *Enter* that comes with the digits before it, between one frame and the
//! next, sent the number as it was before them, and they were lost. And it
//! takes *Escape* for itself, to give the keyboard up, and says nothing of
//! it. [`Entry`] hears what the field sends and which key it was given: it
//! makes *Enter*'s message of what is typed by then, and lets the draft go
//! at an *Escape* pressed while the field has the keyboard. The tree is the
//! field's own, handed straight through, as `ui/named.rs`'s is.

use std::cell::RefCell;

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{self, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, renderer, text};
use iced::keyboard::{self, key};
use iced::widget::{TextInput, text_input};
use iced::{Element, Event, Rectangle, Size, mouse};

use super::Field;
use crate::app::FieldMessage;
use crate::message::Message;

type Paragraph = <iced::Renderer as text::Renderer>::Paragraph;

/// What *Enter* sends, given what is typed in the field, if anything is.
type Entered<'a> = Box<dyn Fn(Option<&str>) -> Message + 'a>;

pub(super) struct Entry<'a> {
    /// The text field. Its `on_submit` stands in for `entered`.
    input: TextInput<'a, Message>,
    field: Field,
    entered: Entered<'a>,
    /// What is typed by now and neither entered nor let go.
    typed: Option<String>,
}

impl<'a> Entry<'a> {
    pub(super) fn new(
        input: TextInput<'a, Message>,
        field: Field,
        typed: Option<String>,
        entered: impl Fn(Option<&str>) -> Message + 'a,
    ) -> Self {
        let input = input.on_submit(Message::Field(FieldMessage::Dropped(field)));
        Self { input, field, entered: Box::new(entered), typed }
    }
}

impl Widget<Message, iced::Theme, iced::Renderer> for Entry<'_> {
    fn tag(&self) -> tree::Tag {
        widget::Widget::<Message, iced::Theme, iced::Renderer>::tag(&self.input)
    }

    fn state(&self) -> tree::State {
        widget::Widget::<Message, iced::Theme, iced::Renderer>::state(&self.input)
    }

    fn diff(&self, tree: &mut Tree) {
        widget::Widget::<Message, iced::Theme, iced::Renderer>::diff(&self.input, tree);
    }

    fn size(&self) -> Size<iced::Length> {
        widget::Widget::<Message, iced::Theme, iced::Renderer>::size(&self.input)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        widget::Widget::<Message, iced::Theme, iced::Renderer>::layout(
            &mut self.input,
            tree,
            renderer,
            limits,
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.input.operate(tree, layout, renderer, operation);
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
        let escape = matches!(
            event,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(key::Named::Escape),
                ..
            })
        );
        let left = escape && tree.state.downcast_ref::<text_input::State<Paragraph>>().is_focused();

        let mut said = Vec::new();
        let mut heard = Shell::new(&mut said);
        self.input.update(tree, event, layout, cursor, renderer, clipboard, &mut heard, viewport);
        let typed = RefCell::new(self.typed.take());
        shell.merge(heard, |message| match message {
            Message::Field(FieldMessage::Edited(field, draft)) => {
                *typed.borrow_mut() = Some(draft.typed.clone());
                Message::Field(FieldMessage::Edited(field, draft))
            }
            Message::Field(FieldMessage::Dropped(_)) => (self.entered)(typed.take().as_deref()),
            message => message,
        });
        self.typed = typed.into_inner();
        if left {
            self.typed = None;
            shell.publish(Message::Field(FieldMessage::Dropped(self.field)));
        }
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
        widget::Widget::draw(&self.input, tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        widget::Widget::<Message, iced::Theme, iced::Renderer>::mouse_interaction(
            &self.input,
            tree,
            layout,
            cursor,
            viewport,
            renderer,
        )
    }
}

impl<'a> From<Entry<'a>> for Element<'a, Message> {
    fn from(entry: Entry<'a>) -> Self {
        Element::new(entry)
    }
}
