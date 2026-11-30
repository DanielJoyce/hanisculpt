// SPDX-License-Identifier: AGPL-3.0-only

//! The controls every panel is built from.
//!
//! One function a kind of control, so that a section heading, a number, a
//! choice of a few and a button look and behave the same wherever they are.
//! Before this the panels had five ways of laying out a slider, two kinds of
//! heading that looked alike and only one of which folded, and buttons in
//! three text sizes. `docs/WORKSPACES.md` is the design this follows.
//!
//! # What iced scales, and what it does not (issue 240, 2026-11-30)
//!
//! The whole interface is drawn through one factor, [`crate::app::Hani`]'s
//! `interface_scale` (`app/ui_scale.rs`), which `main.rs` gives to
//! `iced::application` and iced multiplies by the system's own. So **a size in
//! logical pixels follows the interface's size with nothing to do**, and a
//! site that asks for one cannot be the reason an icon is the wrong size. What
//! was found, by reading iced 0.14 and the call sites:
//!
//! - *Text*: laid out and drawn at the scaled size. Follows.
//! - *`canvas` drawings*, which is what every icon is (`icon::icon`, a grid of
//!   24 units drawn as paths): geometry in logical pixels, scaled by the
//!   renderer, and so sharp at any size. Follows.
//! - *`image` handles made from pixels of our own* (`app/swatch.rs`,
//!   `app/brush_pictures.rs`, `app/paint_preview.rs`, `app/insert_turn.rs`):
//!   the widget's size is in logical pixels and follows, but the texture is
//!   made once at a fixed pixel count and iced stretches it. `swatch.rs`
//!   makes 72 by 28 and shows it contained in a height of 24 (about 62 by
//!   24), and is kept by preset name for the session: it is **not made again
//!   when the factor changes**, so at 2 it is 72 texels over 124 physical
//!   pixels, soft and not small. Arithmetic, not a measurement of a screen.
//!   Not changed here: a picture that is sharp at every size needs the stroke
//!   rendered again at the factor, which the brush engine does at a cost.
//! - *`svg`*: not used by the application.
//! - *The `shader` viewport* and what is drawn over it: the viewport's bounds
//!   are in logical pixels and the pointer's events too (`widget_local`), and
//!   the overlay is drawn by the application's own pipeline in physical ones;
//!   neither is an icon.
//!
//! So the one way an icon came to be the wrong size is **the room it was
//! given, not the size it asked for**: a drawing of 14 inside a button that
//! still had iced's default padding (5 above and below, 10 each side), with a
//! width the layout had already chosen. The hierarchy's buttons (2026-11-27),
//! the Preferences preview (2026-11-28) and the tool's card (2026-11-30) are
//! the same fault. [`icon_button`] is the one place an icon goes into a
//! button, and a test (`no_icon_is_drawn_outside_the_component`) fails a
//! drawing made anywhere else. What it cannot see is in that test.
//!
//! # A number
//!
//! [`number`] is a label, a field that takes typing and a slider under them.
//! What is typed is held as a draft, by a key the caller names, until it is
//! submitted with enter; a submit that does not read as a number drops the
//! draft and leaves the value where it was. Both the slider and a submit
//! send [`Message::FieldSet`], which clears the draft before the message it
//! carries is acted on, so a draft never outlives the value it was typed
//! against. `Hani::update` unwraps that message first, before any of the
//! guards that look at what a message is, so the carried message meets them
//! exactly as it would have without the wrapper.

use std::collections::HashMap;
use std::ops::RangeInclusive;

use iced::widget::{Space, button, column, container, row, slider, text, text_input, tooltip};
use iced::{Alignment, Element, Length};

use crate::icon::{self, IconName};
use crate::message::Message;
use crate::theme;

/// What is being typed into number fields, by key.
pub type Drafts = HashMap<&'static str, String>;

/// The width of a number's typed field.
const FIELD_WIDTH: f32 = 68.0;

/// The width of an inline number's slider.
const INLINE_SLIDER: f32 = 76.0;

/// A label inside a section, above a group of controls.
pub fn sub_label<'a>(label: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(label).size(theme::LABEL_SIZE).color(theme::TEXT_MUTE)
}

/// A section's heading: a caret and a title, which folds the section.
///
/// Every heading in a panel is one of these, and every one folds. `extra`
/// is drawn beside it and not inside it, so pressing it does not fold the
/// section (the Bodies heading's SOLO badge is one).
pub fn heading<'a>(
    title: &'a str,
    open: bool,
    on_toggle: Message,
    extra: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let heading = button(
        row![
            icon::icon(
                if open { IconName::CaretDown } else { IconName::CaretRight },
                theme::ICON_INLINE,
                theme::TEXT_MUTE,
            ),
            text(title).size(theme::HEADING_SIZE).color(theme::TEXT_MUTE),
        ]
        .align_y(Alignment::Center)
        .spacing(theme::S2),
    )
    .width(Length::Fill)
    .padding(0)
    .style(theme::section_heading)
    .on_press(on_toggle);
    match extra {
        Some(extra) => row![heading, extra].align_y(Alignment::Center).spacing(theme::S2).into(),
        None => heading.into(),
    }
}

/// A smaller fold inside a section, for a block most people leave shut.
pub fn disclosure<'a>(title: &'a str, open: bool, on_toggle: Message) -> Element<'a, Message> {
    button(
        row![
            icon::icon(
                if open { IconName::CaretDown } else { IconName::CaretRight },
                theme::ICON_INLINE,
                theme::TEXT_DIM,
            ),
            text(title).size(theme::LABEL_SIZE).color(theme::TEXT_DIM),
        ]
        .align_y(Alignment::Center)
        .spacing(theme::S2),
    )
    .padding(0)
    .style(theme::section_heading)
    .on_press(on_toggle)
    .into()
}

/// A button of the ordinary weight.
pub fn button_secondary<'a>(
    label: impl text::IntoFragment<'a>,
    on_press: Option<Message>,
) -> iced::widget::Button<'a, Message> {
    button(text(label).size(theme::LABEL_SIZE))
        .padding(theme::PAD_BUTTON)
        .style(theme::tool_button)
        .on_press_maybe(on_press)
}

/// A button that is one of a set, lit when it is the chosen one.
pub fn toggle<'a>(
    label: impl text::IntoFragment<'a>,
    selected: bool,
    on_press: Message,
) -> iced::widget::Button<'a, Message> {
    let (style, _) = theme::tool_toggle(selected);
    button(text(label).size(theme::LABEL_SIZE).align_x(Alignment::Center).width(Length::Fill))
        .padding(theme::PAD_CHOICE)
        .style(style)
        .on_press(on_press)
}

/// A choice of a few, side by side, one of them lit, each with what it
/// does shown on hover. See `app/tips.rs`.
///
/// For two to five choices. More than that wants a grid of tiles or a
/// drop-down list. There is no form of it without the tips: every button
/// says what it does (`every_button_says_what_it_does_on_hover`).
pub fn segmented_tips<'a, T: Copy + PartialEq + 'a, W: text::IntoFragment<'a> + 'a>(
    choices: impl IntoIterator<Item = (T, &'a str, W)>,
    selected: T,
    on_choose: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    choices
        .into_iter()
        .fold(row![].spacing(theme::S1), |assembled, (value, name, what)| {
            // A share of the row for each letter and two for the padding:
            // in equal shares, seen on a screen, "Smooth" ran past the edges
            // of its button where "Wide" had room to spare.
            let share = name.len() as u16 + 2;
            assembled.push(
                container(tip(toggle(name, value == selected, on_choose(value)), what))
                    .width(Length::FillPortion(share)),
            )
        })
        .into()
}

/// A name shown when the pointer rests on `content`.
///
/// Every button that shows only an icon has one: a test in this module
/// fails on one that does not.
pub fn tip<'a>(
    content: impl Into<Element<'a, Message>>,
    name: impl text::IntoFragment<'a>,
) -> Element<'a, Message> {
    tooltip(
        content,
        container(text(name).size(theme::LABEL_SIZE).color(theme::TEXT))
            .padding(theme::PAD_TIP)
            .style(theme::menu_card),
        tooltip::Position::Bottom,
    )
    .gap(theme::S1)
    .snap_within_viewport(true)
    .into()
}

/// The one way to put an icon in a button. See the notes at the head of this
/// file for what iced does and does not scale, and why this is a component.
///
/// Built by [`icon_button`]: the icon, and what the button says on hover,
/// which is not optional. Then what the site needs of it, and nothing it
/// needs can make the drawing smaller than it asked for:
///
/// - **Shape.** A square of [`theme::HIT`] by default; [`IconButton::dense`]
///   for a row short of room; [`IconButton::across`] for a button that takes
///   the width it is given, [`theme::HIT`] high (a row of equal choices);
///   [`IconButton::fitted`] for one that is the drawing and a padding, which
///   is what the hierarchy's rows and the title bar had.
/// - **Drawing.** [`Drawing`]: the size the icon is asked for, by name, from
///   `theme.rs`'s table of them.
/// - **Look.** Lit or not, as the chosen one of a set or a switch that is
///   on; [`IconButton::quiet`], with no background until the pointer is on
///   it, for a mark among text; [`IconButton::window`] and
///   [`IconButton::window_close`] for the title bar's. The ink follows the
///   look and the lit state (an icon cannot follow the button's foreground
///   as text does, see `icon.rs`), and [`IconButton::ink`] says another where
///   the state is the site's own.
/// - **A word.** [`IconButton::label`] beside the drawing, or
///   [`IconButton::caption`] under it, for a button that has both.
/// - **Scale.** [`IconButton::scale`] times the size the interface is drawn
///   at, which is 1 everywhere but in the preview of another interface size
///   (`app/ui_scale.rs`). The drawing, the side and the padding all take it.
pub struct IconButton<'a> {
    face: Face,
    said_on_hover: std::borrow::Cow<'a, str>,
    lit: bool,
    scale: f32,
    shape: Shape,
    /// Takes the width it is given, whatever its shape.
    wide: bool,
    /// Takes this share of the width of a row.
    portion: Option<u16>,
    drawing: Drawing,
    look: Look,
    ink: Option<iced::Color>,
    word: Option<(Word, std::borrow::Cow<'a, str>)>,
    on_press: Option<Message>,
}

/// What is drawn in it.
#[derive(Debug, Clone)]
enum Face {
    /// An icon, at the size of its [`Drawing`].
    Icon(IconName),
    /// A picture of the application's own making (a swatch of a paint), this
    /// many logical pixels square. It is the caller's to make it at the
    /// pixels the screen has (`Hani::interface_scale` times the side), as iced
    /// stretches a texture and does not make it again.
    Picture(iced::widget::image::Handle, f32),
}

/// How big the button is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    /// A square of this side, before the interface's scale.
    Square(f32),
    /// The width it is given, [`theme::HIT`] high.
    Across,
    /// The drawing and this padding, before the interface's scale.
    Fitted(iced::Padding),
}

/// The size an icon is asked for, by where it is. The values are in
/// `theme.rs`, in logical pixels, and are the only ones a site can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Drawing {
    /// Beside a line of text, or in a row of small verbs ([`theme::ICON_INLINE`]).
    Inline,
    /// On the window's chrome ([`theme::ICON_CHROME`]).
    Chrome,
    /// Standing on its own ([`theme::ICON_BUTTON`]): the default.
    Button,
    /// On the rail of tools ([`theme::ICON_TOOL`]).
    Tool,
}

impl Drawing {
    fn px(self) -> f32 {
        match self {
            Drawing::Inline => theme::ICON_INLINE,
            Drawing::Chrome => theme::ICON_CHROME,
            Drawing::Button => theme::ICON_BUTTON,
            Drawing::Tool => theme::ICON_TOOL,
        }
    }
}

/// How the button is dressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    /// A raised button, orange when lit.
    Tool,
    /// No background until the pointer is on it; orange when lit.
    Quiet,
    /// The title bar's.
    Window,
    /// The title bar's close.
    WindowClose,
}

/// Where a word goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Word {
    Beside,
    Under,
}

/// The measures of an icon button at the interface size it is asked at, in
/// the pixels the layout is in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measures {
    /// The side of the drawing.
    pub drawing: f32,
    /// The side of a square button, or the height of one that is across.
    pub side: Option<f32>,
    /// The padding of a fitted one.
    pub padding: iced::Padding,
}

/// An icon button: see [`IconButton`].
pub fn icon_button<'a>(
    name: IconName,
    said_on_hover: impl Into<std::borrow::Cow<'a, str>>,
) -> IconButton<'a> {
    IconButton {
        face: Face::Icon(name),
        said_on_hover: said_on_hover.into(),
        lit: false,
        scale: 1.0,
        shape: Shape::Square(theme::HIT),
        wide: false,
        portion: None,
        drawing: Drawing::Button,
        look: Look::Tool,
        ink: None,
        word: None,
        on_press: None,
    }
}

/// A button that is a picture of the application's own making, `side`
/// logical pixels square, named on hover: a swatch of a paint. The same
/// component as [`icon_button`], so the shape, the look, the hit area and the
/// tip are the same; see [`Face::Picture`] for what the picture is.
pub fn picture_button<'a>(
    picture: iced::widget::image::Handle,
    side: f32,
    said_on_hover: impl Into<std::borrow::Cow<'a, str>>,
) -> IconButton<'a> {
    let mut made = icon_button(IconName::Plus, said_on_hover);
    made.face = Face::Picture(picture, side);
    made.shape = Shape::Fitted(iced::Padding::new(1.0));
    made
}

impl<'a> IconButton<'a> {
    /// Lit, as the chosen one of a set or a switch that is on.
    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }

    /// Drawn `scale` times the size the interface is drawn at.
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// As wide as the room it is given, [`theme::HIT`] high.
    pub fn across(mut self) -> Self {
        self.shape = Shape::Across;
        self.wide = true;
        self
    }

    /// A smaller square, with the small drawing, for a row short of room.
    pub fn dense(mut self) -> Self {
        self.shape = Shape::Square(theme::HIT_DENSE);
        self.drawing = Drawing::Inline;
        self
    }

    /// The drawing and this padding and nothing else: the width is the
    /// content's, so nothing can squeeze the drawing.
    pub fn fitted(mut self, padding: impl Into<iced::Padding>) -> Self {
        self.shape = Shape::Fitted(padding.into());
        self
    }

    /// A share of the width of a row, the drawing in the middle of it: for a
    /// row of buttons some of which have words.
    pub fn share(mut self, portion: u16) -> Self {
        self.shape = Shape::Fitted(theme::PAD_CHOICE);
        self.portion = Some(portion);
        self
    }

    /// The size of the drawing, by where it is.
    pub fn drawing(mut self, drawing: Drawing) -> Self {
        self.drawing = drawing;
        self
    }

    /// No background until the pointer is on it.
    pub fn quiet(mut self) -> Self {
        self.look = Look::Quiet;
        self
    }

    /// The title bar's own.
    pub fn window(mut self) -> Self {
        self.look = Look::Window;
        self
    }

    /// The title bar's close.
    pub fn window_close(mut self) -> Self {
        self.look = Look::WindowClose;
        self
    }

    /// The drawing's ink where the state it shows is the site's own (an eye
    /// that is dim when the body is not drawn); the look's otherwise.
    pub fn ink(mut self, ink: iced::Color) -> Self {
        self.ink = Some(ink);
        self
    }

    /// A word beside the drawing. The button takes the width it is given.
    pub fn label(mut self, word: impl Into<std::borrow::Cow<'a, str>>) -> Self {
        self.word = Some((Word::Beside, word.into()));
        self.shape = Shape::Fitted(theme::PAD_BUTTON);
        self.wide = true;
        self
    }

    /// A word under the drawing. The button takes the width it is given.
    pub fn caption(mut self, word: impl Into<std::borrow::Cow<'a, str>>) -> Self {
        self.word = Some((Word::Under, word.into()));
        self.shape = Shape::Fitted(theme::PAD_ICON_BUTTON);
        self.wide = true;
        self
    }

    /// What it does when pressed.
    pub fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }

    /// What it does when pressed, if anything: a button that cannot be
    /// pressed is drawn as one.
    pub fn on_press_maybe(mut self, message: Option<Message>) -> Self {
        self.on_press = message;
        self
    }

    /// What this asks of the layout, in the pixels it is in: what a test
    /// holds to the one factor every size is read from.
    pub fn measures(&self) -> Measures {
        let scale = self.scale;
        let (side, padding) = match self.shape {
            Shape::Square(side) => (Some(side * scale), iced::Padding::ZERO),
            Shape::Across => (Some(theme::HIT * scale), iced::Padding::ZERO),
            Shape::Fitted(padding) => (
                None,
                iced::Padding {
                    top: padding.top * scale,
                    right: padding.right * scale,
                    bottom: padding.bottom * scale,
                    left: padding.left * scale,
                },
            ),
        };
        let drawing = match self.face {
            Face::Icon(_) => self.drawing.px(),
            Face::Picture(_, side) => side,
        };
        Measures { drawing: drawing * scale, side, padding }
    }

    fn style_and_ink(&self) -> (theme::ButtonStyle, iced::Color) {
        match (self.look, self.lit) {
            (Look::Tool, lit) => theme::tool_toggle(lit),
            (Look::Quiet, true) => theme::tool_toggle(true),
            (Look::Quiet, false) => (theme::section_heading, theme::TEXT_MUTE),
            (Look::Window, _) => (theme::window_control, theme::TEXT_DIM),
            (Look::WindowClose, _) => (theme::window_control_close, theme::TEXT_DIM),
        }
    }
}

impl<'a> From<IconButton<'a>> for Element<'a, Message> {
    fn from(this: IconButton<'a>) -> Self {
        let measures = this.measures();
        let (style, ink) = this.style_and_ink();
        let ink = this.ink.unwrap_or(ink);
        let drawing: Element<'a, Message> = match this.face {
            Face::Icon(name) => icon::icon(name, measures.drawing, ink),
            Face::Picture(handle, _) => iced::widget::image(handle)
                .width(Length::Fixed(measures.drawing))
                .height(Length::Fixed(measures.drawing))
                .into(),
        };
        let content: Element<'a, Message> = match this.word {
            None => match this.shape {
                Shape::Fitted(_) if this.portion.is_some() => {
                    container(drawing).center_x(Length::Fill).into()
                }
                Shape::Fitted(_) => drawing,
                Shape::Square(_) | Shape::Across => container(drawing).center(Length::Fill).into(),
            },
            Some((Word::Beside, word)) => container(
                row![drawing, text(word).size(theme::LABEL_SIZE)]
                    .spacing(theme::S2 * this.scale)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .align_x(Alignment::Center)
            .into(),
            Some((Word::Under, word)) => column![drawing, text(word).size(theme::CAPTION_SIZE)]
                .width(Length::Fill)
                .spacing(0)
                .align_x(Alignment::Center)
                .into(),
        };
        let pressed = button(content).padding(measures.padding).style(style);
        let pressed = match this.shape {
            // The content's height, so a word is never cut.
            Shape::Fitted(_) if this.portion.is_some() => {
                pressed.width(Length::FillPortion(this.portion.unwrap_or(1)))
            }
            Shape::Fitted(_) if this.wide => pressed.width(Length::Fill),
            Shape::Fitted(_) => pressed,
            Shape::Across => {
                pressed.width(Length::Fill).height(Length::Fixed(measures.side.unwrap_or_default()))
            }
            Shape::Square(_) => {
                let side = Length::Fixed(measures.side.unwrap_or_default());
                pressed.width(side).height(side)
            }
        };
        tip(pressed.on_press_maybe(this.on_press), this.said_on_hover)
    }
}

/// [`tip`], shown to the right of `content` rather than under it: for the
/// menu bar and the menus, where a tip underneath covered the menu that
/// opens there (seen on a screen, 2026-11-28: Edit's tip over Undo).
pub fn side_tip<'a>(
    content: impl Into<Element<'a, Message>>,
    name: impl text::IntoFragment<'a>,
) -> Element<'a, Message> {
    tooltip(
        content,
        container(text(name).size(theme::LABEL_SIZE).color(theme::TEXT))
            .padding(theme::PAD_TIP)
            .style(theme::menu_card),
        tooltip::Position::Right,
    )
    .gap(theme::S2)
    .snap_within_viewport(true)
    .into()
}

/// A number: a label, a field that takes typing, and a slider.
///
/// Built with [`number`] and given to a column like any element. `key` names
/// the number for its draft, and must be unique among the numbers on screen
/// at once.
pub struct Number<'a> {
    drafts: &'a Drafts,
    key: &'static str,
    label: String,
    value: f32,
    range: RangeInclusive<f32>,
    step: f32,
    shown: Option<String>,
    trailing: Option<Element<'a, Message>>,
    on_release: Option<Message>,
    tip: Option<&'static str>,
    inline: bool,
    on_change: Box<dyn Fn(f32) -> Message + 'a>,
}

/// Start a [`Number`].
pub fn number<'a>(
    drafts: &'a Drafts,
    key: &'static str,
    label: impl Into<String>,
    value: f32,
    range: RangeInclusive<f32>,
    on_change: impl Fn(f32) -> Message + 'a,
) -> Number<'a> {
    Number {
        drafts,
        key,
        label: label.into(),
        value,
        range,
        step: 0.01,
        shown: None,
        trailing: None,
        on_release: None,
        tip: None,
        inline: false,
        on_change: Box::new(on_change),
    }
}

impl<'a> Number<'a> {
    /// The slider's step. Typing is not held to it.
    pub fn step(mut self, step: f32) -> Self {
        self.step = step;
        self
    }

    /// How the value is written in its field, with its unit. Two places of
    /// decimals and no unit if this is not given.
    pub fn shown(mut self, shown: impl Into<String>) -> Self {
        self.shown = Some(shown.into());
        self
    }

    /// What is sent when the slider is let go, for a number whose drag is
    /// one undo entry or one save.
    pub fn on_release(mut self, message: Message) -> Self {
        self.on_release = Some(message);
        self
    }

    /// What the number's label says on hover: a key that sets it from the
    /// viewport, or what it works on.
    pub fn tip(mut self, tip: &'static str) -> Self {
        self.tip = Some(tip);
        self
    }

    /// Label, a short slider and the field on one line, for the context
    /// bar over the viewport, where there is width and no height.
    pub fn inline(mut self) -> Self {
        self.inline = true;
        self
    }

    /// Something beside the field, such as an Apply button.
    pub fn trailing(mut self, trailing: impl Into<Element<'a, Message>>) -> Self {
        self.trailing = Some(trailing.into());
        self
    }
}

impl Number<'_> {
    /// What pressing enter in the field sends: what is typed, held to the
    /// range, through the same message the slider sends; or, when what is
    /// typed is not a number, the draft let go and the value left alone.
    pub fn submitted(&self) -> Message {
        let carried = self
            .drafts
            .get(self.key)
            .and_then(|typed| parse_number(typed))
            .map(|typed| (self.on_change)(typed.clamp(*self.range.start(), *self.range.end())))
            .unwrap_or(Message::FieldDropped(self.key));
        Message::FieldSet(self.key, Box::new(carried))
    }
}

impl<'a> From<Number<'a>> for Element<'a, Message> {
    fn from(number: Number<'a>) -> Self {
        let submit = number.submitted();
        let Number {
            drafts,
            key,
            label,
            value,
            range,
            step,
            shown,
            trailing,
            on_release,
            tip: hover,
            inline,
            on_change,
        } = number;
        let shown = shown.unwrap_or_else(|| format!("{value:.2}"));
        let draft = drafts.get(key);
        let field = text_input("", draft.map_or(shown.as_str(), String::as_str))
            .on_input(move |typed| Message::FieldEdited(key, typed))
            .on_submit(submit)
            .size(theme::LABEL_SIZE)
            .padding(theme::PAD_FIELD)
            .align_x(Alignment::End)
            .width(Length::Fixed(FIELD_WIDTH));
        let label: Element<'a, Message> = {
            let label = text(label).size(theme::LABEL_SIZE).color(theme::TEXT_DIM);
            match hover {
                Some(hover) => tip(label, hover),
                None => label.into(),
            }
        };
        let mut slide =
            slider(range, value, move |moved| Message::FieldSet(key, Box::new(on_change(moved))))
                .step(step);
        if let Some(released) = on_release {
            slide = slide.on_release(released);
        }
        if inline {
            let mut line = row![label, slide.width(Length::Fixed(INLINE_SLIDER)), field]
                .spacing(theme::S2)
                .align_y(Alignment::Center);
            if let Some(trailing) = trailing {
                line = line.push(trailing);
            }
            return line.into();
        }
        let mut top = row![label, Space::new().width(Length::Fill), field]
            .align_y(Alignment::Center)
            .spacing(theme::S2);
        if let Some(trailing) = trailing {
            top = top.push(trailing);
        }
        column![top, slide].spacing(theme::S1).into()
    }
}

/// The number in what was typed into a field: the first run of characters
/// that can make one, so that a unit typed after it or a sign before it does
/// no harm. `None` when there is none.
pub fn parse_number(typed: &str) -> Option<f32> {
    let start = typed.find(|c: char| c.is_ascii_digit() || c == '-' || c == '+' || c == '.')?;
    let run: String = typed[start..]
        .chars()
        .enumerate()
        .take_while(|&(at, c)| {
            c.is_ascii_digit() || c == '.' || (at == 0 && (c == '-' || c == '+'))
        })
        .map(|(_, c)| c)
        .collect();
    run.parse::<f32>().ok().filter(|value| value.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_number_is_read_past_its_unit_and_its_label() {
        assert_eq!(parse_number("3.00 mm"), Some(3.0));
        assert_eq!(parse_number("x 1.50"), Some(1.5));
        assert_eq!(parse_number("-0.5"), Some(-0.5));
        assert_eq!(parse_number("+0.50 mm"), Some(0.5));
        assert_eq!(parse_number(".25"), Some(0.25));
        assert_eq!(parse_number("100%"), Some(100.0));
        assert_eq!(parse_number("off"), None);
        assert_eq!(parse_number(""), None);
        assert_eq!(parse_number("-"), None);
    }

    /// Every button says what it does when the pointer rests on it, which
    /// it can do only through [`tip`]. Asked for by the maintainer on
    /// 2026-11-28: tooltips on every button, held by a test.
    ///
    /// Read from the source: in each file but this one, outside its tests,
    /// every call of `button`, `button_secondary` or `toggle` is the first
    /// argument of a `tip(` (or a `tooltip(`), and `segmented` is not
    /// called at all, [`segmented_tips`] being the one with a tip a choice.
    /// The folding headings made here, [`section`] and [`disclosure`], are
    /// left out: their caret says what they do.
    #[test]
    fn every_button_says_what_it_does_on_hover() {
        fn rust_files(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("the source directory reads") {
                let path = entry.expect("an entry reads").path();
                if path.is_dir() {
                    rust_files(&path, found);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    found.push(path);
                }
            }
        }
        let mut files = Vec::new();
        rust_files(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        let mut untipped = Vec::new();
        for path in files.iter().filter(|path| !path.ends_with("ui.rs")) {
            let source = std::fs::read_to_string(path).expect("a source file reads");
            // As it is on Linux: a checkout on Windows ends its lines with a
            // carriage return too, the cut below then found no test module
            // to stop at, and a button in a test was read as one of the
            // interface's (`pen/layer.rs`, on the Windows runner alone).
            let source = source.replace("\r\n", "\n");
            // The code, not its tests, and not its comments. Cut at the first
            // test module and not the first `cfg(test)`, which can mark one
            // helper above the views.
            let code = source.split("#[cfg(test)]\nmod ").next().unwrap_or_default();
            let code: String = code
                .lines()
                .map(|line| line.split("//").next().unwrap_or_default())
                .collect::<Vec<_>>()
                .join("\n");
            let squeezed: String = code.split_whitespace().collect();
            for (open, _) in squeezed.match_indices('(') {
                let before = &squeezed[..open];
                let start = before
                    .rfind(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':'))
                    .map_or(0, |at| at + 1);
                let path_called = &before[start..];
                let name = path_called.rsplit("::").next().unwrap_or_default();
                let leading = &before[..start];
                let called = match name {
                    // A definition, or a method of the same name, or the
                    // tablet's reading of a pen's button.
                    _ if leading.ends_with("fn") || leading.ends_with('.') => continue,
                    _ if path_called.starts_with("raw_input") => continue,
                    "segmented" => false,
                    "button" | "button_secondary" | "toggle" => {
                        leading.ends_with("tip(") || leading.ends_with("tooltip(")
                    }
                    _ => continue,
                };
                if !called {
                    let end = (open + 60).min(squeezed.len());
                    let shown = squeezed[start..end].to_string();
                    untipped.push(format!("{}: {shown}", path.display()));
                }
            }
        }
        assert!(untipped.is_empty(), "buttons with no tip:\n{}", untipped.join("\n"));
    }

    /// **No icon is drawn outside the component** (issue 240, the third report
    /// of an icon the wrong size, and the maintainer's word: "we likely need
    /// our own components"). Read from the source, as
    /// `every_button_says_what_it_does_on_hover` is: outside this file, the
    /// icon module's own and the tests, there is no call of `icon::icon(` (the
    /// one function that draws an icon), and no `button(` whose first
    /// argument is a picture or a canvas (`image(`, `canvas(`, `svg(`).
    ///
    /// What it cannot see: a picture made in one place and handed to
    /// `button(face)` from a variable, which is how the palette's tiles and
    /// the insert brushes' models are made (a tile with a picture and a
    /// caption is not an icon button, and its size is in logical pixels, so it
    /// follows the interface; its texture does not, see the head of this
    /// file); an icon drawn by building `IconProgram` by some other road
    /// (nothing outside `icon.rs` can name it); a canvas that is not in a
    /// button; and an icon button given a wrong `Drawing` for where it is. And
    /// the headings, which are made here with a caret and a title, are not
    /// icon buttons and are left to this file.
    #[test]
    fn no_icon_is_drawn_outside_the_component() {
        fn rust_files(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("the source directory reads") {
                let path = entry.expect("an entry reads").path();
                if path.is_dir() {
                    rust_files(&path, found);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    found.push(path);
                }
            }
        }
        let mut files = Vec::new();
        rust_files(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        let mut by_hand = Vec::new();
        for path in
            files.iter().filter(|path| !path.ends_with("ui.rs") && !path.ends_with("icon.rs"))
        {
            let source = std::fs::read_to_string(path).expect("a source file reads");
            // As it is on Linux, and the code and not its tests.
            let source = source.replace("\r\n", "\n");
            let code = source.split("#[cfg(test)]\nmod ").next().unwrap_or_default();
            for found in made_by_hand(code) {
                by_hand.push(format!("{}: {found}", path.display()));
            }
        }
        assert!(
            by_hand.is_empty(),
            "an icon or a picture put in a button by hand; use `ui::icon_button`:\n{}",
            by_hand.join("\n")
        );
    }

    /// What the scan looks for: the one function that draws an icon, and a
    /// button whose first argument is a picture or a canvas.
    fn made_by_hand(code: &str) -> Vec<&'static str> {
        let code: String = code
            .lines()
            .map(|line| line.split("//").next().unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\n");
        let squeezed: String = code.split_whitespace().collect();
        let mut found = Vec::new();
        for needle in [
            "icon::icon(",
            "button(image(",
            "button(iced::widget::image(",
            "button(canvas(",
            "button(iced::widget::canvas(",
            "button(svg(",
            "button(iced::widget::svg(",
        ] {
            for (at, _) in squeezed.match_indices(needle) {
                // A name that merely ends in it (`my_icon::icon(`).
                let before = squeezed[..at].chars().next_back();
                if !before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    found.push(needle);
                }
            }
        }
        found
    }

    /// The scan finds what it is for: a button made as the hierarchy's was,
    /// by hand, however it is spread over lines; and not a comment, a name
    /// that only ends the same way, or the component itself.
    #[test]
    fn the_scan_for_hand_made_icons_finds_one() {
        let by_hand = "crate::ui::tip(\n    button(\n        icon::icon(name, 14.0, ink)\n    ).padding(3), \"x\")";
        assert_eq!(made_by_hand(by_hand), ["icon::icon("]);
        assert_eq!(
            made_by_hand("let a = button(\n  iced::widget::image(h)).width(2);"),
            ["button(iced::widget::image("]
        );
        assert!(
            made_by_hand("// button(icon::icon(a, 1.0, c))\nlet b = my_icon::icon(x);").is_empty()
        );
        assert!(made_by_hand("crate::ui::icon_button(IconName::Plus, \"New\").into()").is_empty());
    }

    /// Changing the interface's size changes nothing an icon button asks for
    /// in logical pixels: iced multiplies the whole interface by the one
    /// factor (`Hani::interface_scale`), so a button that asked for its own
    /// would be counted twice. The factor reaches the component only where it
    /// is told (the preview of another size), and then everything it asks for
    /// takes it, in every shape.
    #[test]
    fn what_an_icon_button_asks_for_follows_the_factor_in_every_shape() {
        let shapes = |scale: f32| {
            vec![
                icon_button(IconName::Plus, "x").scale(scale),
                icon_button(IconName::Plus, "x").scale(scale).dense(),
                icon_button(IconName::Plus, "x").scale(scale).across(),
                icon_button(IconName::Plus, "x").scale(scale).fitted(theme::PAD_BUTTON),
                icon_button(IconName::Plus, "x").scale(scale).label("Word"),
                icon_button(IconName::Plus, "x").scale(scale).caption("Word"),
                icon_button(IconName::Plus, "x").scale(scale).share(2),
                icon_button(IconName::Plus, "x").scale(scale).drawing(Drawing::Tool),
                picture_button(iced::widget::image::Handle::from_rgba(1, 1, vec![0; 4]), 22.0, "x")
                    .scale(scale),
            ]
        };
        for scale in [0.75_f32, 1.5, 2.0] {
            for (at_scale, at_one) in shapes(scale).into_iter().zip(shapes(1.0)) {
                let (scaled, one) = (at_scale.measures(), at_one.measures());
                assert!((scaled.drawing - one.drawing * scale).abs() < 1e-4);
                assert_eq!(scaled.side.map(|side| side / scale), one.side);
                assert!((scaled.padding.left - one.padding.left * scale).abs() < 1e-4);
                assert!((scaled.padding.top - one.padding.top * scale).abs() < 1e-4);
            }
        }
    }

    /// An icon button leaves its drawing room, at every size and in every
    /// shape, and follows the one factor it is given. The card's six
    /// patterns were a drawing of 14 in 6 pixels of room: a share of a row
    /// of the falloff's width, less iced's padding of 10 each side.
    #[test]
    fn an_icon_button_leaves_its_drawing_room_and_follows_the_factor() {
        for scale in [0.75_f32, 1.0, 1.25, 2.0] {
            for dense in [false, true] {
                let mut button_of = icon_button(IconName::Explode, "x").scale(scale);
                if dense {
                    button_of = button_of.dense();
                }
                let measures = button_of.measures();
                let (hit, drawing) = (measures.side.unwrap_or_default(), measures.drawing);
                let (hit_1, drawing_1) = if dense {
                    (theme::HIT_DENSE, theme::ICON_INLINE)
                } else {
                    (theme::HIT, theme::ICON_BUTTON)
                };
                assert_eq!(hit, hit_1 * scale);
                assert_eq!(drawing, drawing_1 * scale);
                assert!(hit - drawing >= 8.0 * scale, "{hit} leaves {drawing} no margin");
            }
        }
        // The card's row: six across in the falloff's width, at the interface
        // size 1, each with the whole of its drawing and a margin.
        let each = (crate::app::FALLOFF_WIDTH - 5.0 * theme::S1) / 6.0;
        assert!(
            each - theme::ICON_BUTTON >= 8.0,
            "{each} wide for a drawing of {}",
            theme::ICON_BUTTON
        );
    }

    /// Pressing enter sends what the slider would send for the number typed,
    /// held to the range; a field nobody typed in, or typed nonsense into,
    /// lets the draft go and sends nothing else.
    #[test]
    fn a_typed_number_is_what_the_slider_would_send() {
        let carried = |drafts: &Drafts| {
            let number =
                number(drafts, "k", "Radius", 1.0, 0.5..=20.0, Message::BrushRadiusChanged);
            match number.submitted() {
                Message::FieldSet("k", carried) => format!("{carried:?}"),
                other => panic!("not a FieldSet under its own key: {other:?}"),
            }
        };
        let mut drafts = Drafts::new();
        assert_eq!(carried(&drafts), format!("{:?}", Message::FieldDropped("k")));
        drafts.insert("k", "4.5 mm".into());
        assert_eq!(carried(&drafts), format!("{:?}", Message::BrushRadiusChanged(4.5)));
        drafts.insert("k", "400".into());
        assert_eq!(carried(&drafts), format!("{:?}", Message::BrushRadiusChanged(20.0)));
        drafts.insert("k", "big".into());
        assert_eq!(carried(&drafts), format!("{:?}", Message::FieldDropped("k")));
    }

    proptest! {
        /// Whatever a field shows, with two places and a unit, reads back as
        /// the value it shows: so pressing enter on a field nobody changed
        /// sets what was already there.
        #[test]
        fn what_a_field_shows_reads_back(value in -1000.0_f32..1000.0, unit in "( mm| %|°|)") {
            let shown = format!("{value:.2}{unit}");
            let read = parse_number(&shown).expect("a shown number reads");
            let rounded: f32 = format!("{value:.2}").parse().unwrap();
            prop_assert_eq!(read, rounded);
        }
    }
}
