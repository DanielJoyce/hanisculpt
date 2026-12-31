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
//!   The paints' swatches (`app/paint_preview.rs`: the rack's, and the colour
//!   in hand's on a Varnish layer) are made at `Hani::picture_pixels`, the
//!   interface's factor times the system's, which iced multiplies together,
//!   and are let go when that changes.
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
//! What is typed is held as a draft of that field ([`drafts`]) until it is
//! submitted with enter; a submit that does not read as a number drops the
//! draft and leaves the value where it was. Both the slider and a submit
//! send [`Message::FieldSet`], which clears the draft before the message it
//! carries is acted on, and a number changed by any other road has no
//! draft, so none outlives the value it was typed against. `Hani::update`
//! unwraps that message first, before any of the guards that look at what a
//! message is, so the carried message meets them exactly as it would have
//! without the wrapper.
//!
//! A number given an [`Number::on_release`] (one undo entry for a drag, or
//! one write of a settings file) ends the same way whether it was dragged
//! or typed (issue 425). `FieldSet` says what its change owes ([`Release`]):
//! a step of the slider leaves the release owed until the slider is let go
//! ([`Message::FieldReleased`]), and a value entered in the field is let go
//! of at once, after it is set. The Up and Down keys over a slider, and
//! Ctrl and the wheel, step it with no release, so what a number owes is
//! paid as well by the next thing done that is not that number's (done by
//! a person: `Class::done_by_a_person`; the frame, the pointer moving and
//! a modifier key are not), and by a swap of the document or the window closing
//! (`app/flush.rs`). A slider pressed and let go without moving owes
//! nothing and sends nothing.
//!
//! A number can be greyed ([`Number::greyed`]): shown where it always is,
//! with its value, and taking nothing. Its label and field are drawn as a
//! button with nothing to do is (`theme::tool_button`, disabled), and in
//! place of the slider, which iced 0.14 draws with no disabled look and
//! cannot be built without a message to send, a bar as long, filled to
//! the value, that takes no event. [`segmented_greyed`] is the same for
//! a choice of a few (issue 333). A control greyed says on hover why it
//! is, in place of what it does: the reason is given with the greying
//! (`Number::greyed`, [`tip_greyed`]), and a greyed control has
//! no form without one (issue 443).

use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::rc::Rc;

use iced::widget::{
    Space, button, column, container, progress_bar, row, slider, text, text_input, tooltip,
};
use iced::{Alignment, Element, Length};

use crate::icon::{self, IconName};
use crate::message::Message;
use crate::theme;

// A control's tip, told to whatever walks the widgets. See `ui/named.rs`.
pub mod named;

// What is typed into the numbers and not entered. See `ui/drafts.rs`.
pub mod drafts;
// The field a number is typed in. See `ui/entry.rs`.
mod entry;
// A press anywhere but on a card that is up. See `ui/presses.rs`.
pub mod presses;

pub use drafts::{Draft, Drafts, Field, Surface};

/// What the numbers whose slider is held owe when it is let go, by field: the
/// `on_release` of each. See [`Release`].
pub type Owed = BTreeMap<Field, Message>;

/// What a number's change owes when the hand lets go of it: its
/// [`Number::on_release`], if it was given one (issue 425).
#[derive(Debug, Clone)]
pub enum Release {
    /// Nothing: the number has no `on_release`, or what was typed was not a
    /// number and changed nothing.
    Nothing,
    /// A step of the slider: owed until the slider is let go, or something
    /// else is done (`Hani::pay_what_others_owe`).
    Owed(Box<Message>),
    /// Entered from the field: let go of at once, after the value is set.
    Now(Box<Message>),
}

/// The width of a number's typed field.
const FIELD_WIDTH: f32 = 68.0;

/// The width of an inline number's slider.
const INLINE_SLIDER: f32 = 76.0;

/// How thick a greyed number's bar is: the slider's rail, iced's default.
const GREYED_RAIL: f32 = 4.0;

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

/// A button in a line of captions, no higher than the words beside it, so that
/// the line does not move when it comes and goes.
pub fn button_in_a_caption<'a>(
    label: impl text::IntoFragment<'a>,
    on_press: Message,
) -> iced::widget::Button<'a, Message> {
    button(text(label).size(theme::CAPTION_SIZE))
        .padding(iced::Padding::ZERO.horizontal(theme::S3))
        .style(theme::tool_button)
        .on_press(on_press)
}

/// The Close of a card or a page that opens over another (Help, About,
/// the shortcuts, Preferences, the browser's shelf).
pub fn close_button<'a>(on_press: Message) -> Element<'a, Message> {
    button_secondary("Close", Some(on_press)).into()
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

/// [`toggle`] greyed (issue 333): drawn where it is, lit or not as it is
/// set, and taking no press. Lit, it is filled with the accent dimmed
/// (`theme::tool_button_lit_greyed`): `theme::tool_button_active` disabled
/// is drawn as live.
pub fn toggle_greyed<'a>(
    label: impl text::IntoFragment<'a>,
    selected: bool,
) -> iced::widget::Button<'a, Message> {
    button(text(label).size(theme::LABEL_SIZE).align_x(Alignment::Center).width(Length::Fill))
        .padding(theme::PAD_CHOICE)
        .style(if selected { theme::tool_button_lit_greyed } else { theme::tool_button })
}

/// [`toggle`] with its tip, or [`toggle_greyed`] saying why on hover
/// when `greyed` gives a reason.
pub fn toggle_unless<'a>(
    label: impl text::IntoFragment<'a>,
    selected: bool,
    on_press: Message,
    greyed: Option<&'static str>,
    said_on_hover: impl text::IntoFragment<'a>,
) -> Element<'a, Message> {
    if let Some(why) = greyed {
        tip_greyed(toggle_greyed(label, selected), said_on_hover, why)
    } else {
        tip(toggle(label, selected, on_press), said_on_hover)
    }
}

/// A choice of a few, side by side, one of them lit, each with what it
/// does shown on hover. See `app/tips.rs`.
///
/// For two to five choices. More than that wants a grid of tiles or a
/// drop-down list. Where the words say all there is to say, [`segmented`].
pub fn segmented_tips<'a, T: Copy + PartialEq + 'a, W: text::IntoFragment<'a> + 'a>(
    choices: impl IntoIterator<Item = (T, &'a str, W)>,
    selected: T,
    on_choose: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    let tipped = choices.into_iter().map(|(value, name, what)| {
        (name, tip(toggle(name, value == selected, on_choose(value)), what))
    });
    in_shares(tipped)
}

/// [`segmented_tips`] with no tips, for words that need none.
pub fn segmented<'a, T: Copy + PartialEq + 'a>(
    choices: impl IntoIterator<Item = (T, &'a str)>,
    selected: T,
    on_choose: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    let buttons = choices
        .into_iter()
        .map(|(value, name)| (name, toggle(name, value == selected, on_choose(value)).into()));
    in_shares(buttons)
}

/// The buttons of a choice in one row, each as wide as its name wants.
fn in_shares<'a>(
    buttons: impl Iterator<Item = (&'a str, Element<'a, Message>)>,
) -> Element<'a, Message> {
    buttons
        .fold(row![].spacing(theme::S1), |assembled, (name, button)| {
            // A share of the row for each letter and two for the padding:
            // in equal shares, seen on a screen, "Smooth" ran past the edges
            // of its button where "Wide" had room to spare.
            let share = name.len() as u16 + 2;
            assembled.push(container(button).width(Length::FillPortion(share)))
        })
        .into()
}

/// [`segmented_tips`] greyed: the same buttons in the same shares, none
/// taking a press, each saying `why` on hover. The chosen one is filled
/// with the accent dimmed (`theme::tool_button_lit_greyed`), the others
/// drawn as a button with nothing to do is (issue 333).
pub fn segmented_greyed<'a, T: Copy + PartialEq + 'a, W: text::IntoFragment<'a> + 'a>(
    choices: impl IntoIterator<Item = (T, &'a str, W)>,
    selected: T,
    why: &'static str,
) -> Element<'a, Message> {
    let greyed = choices.into_iter().map(|(value, name, what)| {
        (name, tip_greyed(toggle_greyed(name, value == selected), what, why))
    });
    in_shares(greyed)
}

/// [`segmented_tips`], or [`segmented_greyed`] when `greyed` gives a
/// reason.
pub fn segmented_unless<'a, T: Copy + PartialEq + 'a, W: text::IntoFragment<'a> + 'a>(
    choices: impl IntoIterator<Item = (T, &'a str, W)>,
    selected: T,
    on_choose: impl Fn(T) -> Message + 'a,
    greyed: Option<&'static str>,
) -> Element<'a, Message> {
    if let Some(why) = greyed {
        segmented_greyed(choices, selected, why)
    } else {
        segmented_tips(choices, selected, on_choose)
    }
}

/// A control drawn greyed, as [`tip_greyed`] was given it: its own tip,
/// by which a test finds it, and the reason it says on hover. Only in a
/// test build.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Greyed {
    pub(crate) name: String,
    pub(crate) why: &'static str,
}

#[cfg(test)]
thread_local! {
    /// The controls drawn greyed on this thread, in order. Only in a test
    /// build.
    static DRAWN_GREYED: std::cell::RefCell<Vec<Greyed>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// A control drawn greyed, saying `why` on hover in place of `name`, its
/// own tip, as a greyed number does (`Number::greyed`). It is
/// still found by `name`: what walks the widgets is told it
/// (`named::Named`), and a test build records it among the tips drawn and
/// among the greyed (`greyed_tips_drawn_by`).
pub fn tip_greyed<'a>(
    content: impl Into<Element<'a, Message>>,
    name: impl text::IntoFragment<'a>,
    why: &'static str,
) -> Element<'a, Message> {
    let name = name.into_fragment().to_string();
    #[cfg(test)]
    {
        DRAWN_TIPS.with(|tips| tips.borrow_mut().push(name.clone()));
        DRAWN_GREYED.with(|greyed| greyed.borrow_mut().push(Greyed { name: name.clone(), why }));
    }
    shown_on_hover(content, why, name)
}

/// The controls `draw` makes greyed, in the order made.
#[cfg(test)]
pub(crate) fn greyed_tips_drawn_by<T>(draw: impl FnOnce() -> T) -> Vec<Greyed> {
    DRAWN_GREYED.with(|greyed| greyed.borrow_mut().clear());
    drop(draw());
    DRAWN_GREYED.with(|greyed| greyed.take())
}

#[cfg(test)]
thread_local! {
    /// What every [`tip`] and [`side_tip`] made on this thread says, in order, for the tests
    /// that say where a control is drawn. Only in a test build.
    pub(crate) static DRAWN_TIPS: std::cell::RefCell<Vec<String>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// What the tips `draw` makes say, in the order made. A tip made and then
/// dropped is counted, so a view makes a control only where it lays it out.
#[cfg(test)]
pub(crate) fn tips_drawn_by<T>(draw: impl FnOnce() -> T) -> Vec<String> {
    DRAWN_TIPS.with(|tips| tips.borrow_mut().clear());
    drop(draw());
    DRAWN_TIPS.with(|tips| tips.take())
}

/// What a control does not say on the screen, shown when the pointer rests on
/// `content`: a phrase, with the key that does the same after two spaces.
///
/// A control with no word on it, or with an abbreviation (`says_nothing`),
/// has one; elsewhere it is for what the label, the icon and the place do not
/// say, and one that says its label again is refused (`repeats`):
/// `app/tips_tests.rs` asks both of what is drawn (issue 206).
pub fn tip<'a>(
    content: impl Into<Element<'a, Message>>,
    name: impl text::IntoFragment<'a>,
) -> Element<'a, Message> {
    let name = name.into_fragment();
    #[cfg(test)]
    DRAWN_TIPS.with(|tips| tips.borrow_mut().push(name.to_string()));
    let said = name.to_string();
    shown_on_hover(content, name, said)
}

/// [`tip`], or [`tip_greyed`] where `greyed` gives a reason: for a
/// control whose press its caller takes away when it is greyed.
pub fn tip_unless<'a>(
    content: impl Into<Element<'a, Message>>,
    name: impl text::IntoFragment<'a>,
    greyed: Option<&'static str>,
) -> Element<'a, Message> {
    match greyed {
        Some(why) => tip_greyed(content, name, why),
        None => tip(content, name),
    }
}

/// [`tip`] where there is something to say, for a row of controls of which some
/// need none.
pub fn tip_maybe<'a>(
    content: impl Into<Element<'a, Message>>,
    said: Option<&'static str>,
) -> Element<'a, Message> {
    match said {
        Some(said) => tip(content, said),
        None => content.into(),
    }
}

/// [`tip_maybe`] of a [`side_tip`].
pub fn side_tip_maybe<'a>(
    content: impl Into<Element<'a, Message>>,
    said: Option<&'static str>,
) -> Element<'a, Message> {
    match said {
        Some(said) => side_tip(content, said),
        None => content.into(),
    }
}

/// `content`, whose label says all there is to say, and [`tip_greyed`] where
/// `greyed` gives a reason. `name` is what a test finds it by then.
pub fn tip_if_greyed<'a>(
    content: impl Into<Element<'a, Message>>,
    name: impl text::IntoFragment<'a>,
    greyed: Option<&'static str>,
) -> Element<'a, Message> {
    match greyed {
        Some(why) => tip_greyed(content, name, why),
        None => content.into(),
    }
}

/// What a button may be labelled that is short for something else, or says
/// how a tool stands and not which it is: a tip says the rest. As it is drawn:
/// the rail's "on" stands where a tool's name was, and a light's *On* is a
/// checkbox under the light.
#[cfg(test)]
const ABBREVIATIONS: [&str; 10] =
    ["STL", "OBJ", "3MF", "PLY", "OBJ+PNG", "GLB", "on", "armed", "snap", "free"];

/// Whether a button labelled so tells nobody what it is, and wants a tip: no
/// label, no two letters together (a sign, a number, an axis), or an
/// abbreviation.
#[cfg(test)]
pub(crate) fn says_nothing(label: &str) -> bool {
    let letters: Vec<bool> = label.chars().map(char::is_alphabetic).collect();
    !letters.windows(2).any(|two| two[0] && two[1]) || ABBREVIATIONS.contains(&label)
}

/// Whether `tip` says only what `label` does: no word in it that is not in
/// the label, but for endings and small words, or the label itself and a
/// colon before the rest.
#[cfg(test)]
pub(crate) fn repeats(label: &str, tip: &str) -> bool {
    const SMALL: [&str; 10] = ["a", "an", "the", "this", "it", "its", "of", "to", "in", "for"];
    let words = |said: &str| -> Vec<String> {
        said.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty() && !SMALL.contains(word))
            .map(|word| {
                let ending = ["ing", "es", "ed", "s", "e"]
                    .iter()
                    .find_map(|end| word.strip_suffix(end).filter(|stem| stem.chars().count() > 2));
                ending.unwrap_or(word).to_string()
            })
            .collect()
    };
    let (of_label, of_tip) = (words(label), words(tip));
    let again = tip.to_lowercase().starts_with(&format!("{}:", label.to_lowercase()));
    !of_label.is_empty() && (again || of_tip.iter().all(|word| of_label.contains(word)))
}

/// `content` with `shown` in a tip under it, telling what walks the
/// widgets that it is `named`: [`tip`]'s and [`tip_greyed`]'s one build.
fn shown_on_hover<'a>(
    content: impl Into<Element<'a, Message>>,
    shown: impl text::IntoFragment<'a>,
    named: String,
) -> Element<'a, Message> {
    named::Named::new(
        tooltip(
            content,
            container(text(shown).size(theme::LABEL_SIZE).color(theme::TEXT))
                .padding(theme::PAD_TIP)
                .style(theme::menu_card),
            tooltip::Position::Bottom,
        )
        .gap(theme::S1)
        .snap_within_viewport(true),
        named,
    )
    .into()
}

/// The one way to put an icon, or a small picture, in a button. See the notes
/// at the head of this file for what iced does and does not scale, and why
/// this is a component.
///
/// Built by [`icon_button`] (an icon), [`picture_button`] (a picture of the
/// application's own making) or [`swatch_button`] (a patch of one colour):
/// what is drawn, and what the button says on hover, which is not optional
/// but for one with its word under it ([`captioned_button`]).
/// Then what the site needs of it, and nothing it needs can make the drawing
/// smaller than it asked for. **The calls can be made in any order**: they set
/// what is wanted, and [`IconButton::measures`] works out the one shape from
/// all of it; a pair that contradicts (`across` and `dense`, say) is named by
/// [`IconButton::conflict`] and is a `debug_assert!` where it is built.
///
/// - **Shape.** A square of [`theme::HIT`] by default; [`IconButton::dense`]
///   for a row short of room; [`IconButton::across`] for a button that takes
///   the width it is given, [`theme::HIT`] high (a row of equal choices);
///   [`IconButton::fitted`] for one that is the drawing and a padding, which
///   is what the hierarchy's rows and the title bar had; [`IconButton::share`]
///   for a share of a row. With a word, [`IconButton::fitted`] says the
///   padding and the rest is as given.
/// - **Drawing.** [`Drawing`]: the size an icon is asked for, by name, from
///   `theme.rs`'s table of them.
/// - **Look.** Lit or not, as the chosen one of a set or a switch that is
///   on; [`IconButton::quiet`], with no background until the pointer is on
///   it, for a mark among text; [`IconButton::window`] and
///   [`IconButton::window_close`] for the title bar's. The ink follows the
///   look and the lit state (an icon cannot follow the button's foreground
///   as text does, see `icon.rs`), and [`IconButton::ink`] says another where
///   the state is the site's own.
/// - **A word.** [`IconButton::label`] beside the drawing, or under it by
///   [`captioned_button`], for a button that has both.
/// - **Scale.** [`IconButton::scale`] times the size the interface is drawn
///   at, which is 1 everywhere but in the preview of another interface size
///   (`app/ui_scale.rs`). The drawing, the side, the padding, the word's size
///   and the gap all take it, and [`IconButton::measures`] is what the
///   button is built from, so a test that holds it holds the button.
pub struct IconButton<'a> {
    face: Face,
    /// None only for one with a word ([`captioned_button`]).
    said_on_hover: Option<std::borrow::Cow<'a, str>>,
    lit: bool,
    scale: f32,
    // What was asked for, in any order.
    dense: bool,
    across: bool,
    fit: Option<iced::Padding>,
    portion: Option<u16>,
    word: Option<(Word, std::borrow::Cow<'a, str>)>,
    drawing: Option<Drawing>,
    look: Look,
    ink: Option<iced::Color>,
    on_press: Option<Message>,
    /// Greyed, saying why on hover.
    greyed: Option<&'static str>,
}

/// What is drawn in it.
#[derive(Debug, Clone)]
enum Face {
    /// An icon, at the size of its [`Drawing`].
    Icon(IconName),
    /// A picture of the application's own making (a swatch of a paint), this
    /// many logical pixels. It is the caller's to make it at the pixels the
    /// screen has (see `Hani::picture_pixels`), as iced stretches a texture
    /// and does not make it again.
    Picture(iced::widget::image::Handle, Size),
    /// A patch of one colour, this many logical pixels.
    Swatch(iced::Color, Size),
}

/// A width and a height, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

/// How big the button is, once everything asked for is read.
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
/// the pixels the layout is in. The button is built from these and from
/// nothing else.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measures {
    /// The size of the drawing: a square for an icon.
    pub drawing: Size,
    /// The side of a square button, or the height of one that is across.
    pub side: Option<f32>,
    /// The padding.
    pub padding: iced::Padding,
    /// The size of the word, if there is one.
    pub word: Option<f32>,
    /// The gap between the drawing and a word beside it.
    pub gap: f32,
}

/// An icon with its word under it, which says what it is; what else there is
/// to say, by [`IconButton::tip`].
pub fn captioned_button<'a>(
    name: IconName,
    word: impl Into<std::borrow::Cow<'a, str>>,
) -> IconButton<'a> {
    let word = word.into();
    debug_assert!(!word.trim().is_empty(), "{name:?} has no word under it");
    let mut made = IconButton::of(Face::Icon(name), None);
    made.word = Some((Word::Under, word));
    made
}

/// An icon button: see [`IconButton`].
pub fn icon_button<'a>(
    name: IconName,
    said_on_hover: impl Into<std::borrow::Cow<'a, str>>,
) -> IconButton<'a> {
    IconButton::of(Face::Icon(name), Some(said_on_hover.into()))
}

/// A button that is a picture of the application's own making, `width` by
/// `height` logical pixels, named on hover: a swatch of a paint. The same
/// component as [`icon_button`], so the shape, the look, the hit area and the
/// tip are the same.
pub fn picture_button<'a>(
    picture: iced::widget::image::Handle,
    width: f32,
    height: f32,
    said_on_hover: impl Into<std::borrow::Cow<'a, str>>,
) -> IconButton<'a> {
    let mut made =
        IconButton::of(Face::Picture(picture, Size { width, height }), Some(said_on_hover.into()));
    made.fit = Some(iced::Padding::new(1.0));
    made
}

/// A button that is a patch of one colour, `width` by `height` logical
/// pixels, named on hover.
pub fn swatch_button<'a>(
    colour: iced::Color,
    width: f32,
    height: f32,
    said_on_hover: impl Into<std::borrow::Cow<'a, str>>,
) -> IconButton<'a> {
    let mut made =
        IconButton::of(Face::Swatch(colour, Size { width, height }), Some(said_on_hover.into()));
    made.fit = Some(iced::Padding::new(1.0));
    made
}

impl<'a> IconButton<'a> {
    fn of(face: Face, said_on_hover: Option<std::borrow::Cow<'a, str>>) -> Self {
        Self {
            face,
            said_on_hover,
            lit: false,
            scale: 1.0,
            dense: false,
            across: false,
            fit: None,
            portion: None,
            word: None,
            drawing: None,
            look: Look::Tool,
            ink: None,
            on_press: None,
            greyed: None,
        }
    }

    /// Greyed (issue 333) when given a reason: drawn where it is, lit or
    /// not, taking no press whatever `on_press` was given, and saying the
    /// reason on hover ([`tip_greyed`]). Lit, it is filled with the accent
    /// dimmed (`theme::tool_button_lit_greyed`).
    pub fn greyed(mut self, why: Option<&'static str>) -> Self {
        self.greyed = why;
        self
    }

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
        self.across = true;
        self
    }

    /// A smaller square, with the small drawing, for a row short of room.
    pub fn dense(mut self) -> Self {
        self.dense = true;
        self
    }

    /// The drawing and this padding and nothing else: the width is the
    /// content's, so nothing can squeeze the drawing. With a word or a share,
    /// the padding it has.
    pub fn fitted(mut self, padding: impl Into<iced::Padding>) -> Self {
        self.fit = Some(padding.into());
        self
    }

    /// A share of the width of a row, the drawing in the middle of it: for a
    /// row of buttons some of which have words.
    pub fn share(mut self, portion: u16) -> Self {
        self.portion = Some(portion);
        self
    }

    /// The size of an icon, by where it is.
    pub fn drawing(mut self, drawing: Drawing) -> Self {
        self.drawing = Some(drawing);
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
        self
    }

    /// What it says on hover, for one whose word does not say it all.
    pub fn tip(mut self, said: impl Into<std::borrow::Cow<'a, str>>) -> Self {
        self.said_on_hover = Some(said.into());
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

    /// What was asked for that cannot all be had, if anything: two shapes at
    /// once, or a word on a button that is a fixed square or height.
    pub fn conflict(&self) -> Option<&'static str> {
        let shapes = [self.across, self.dense, self.portion.is_some(), self.word.is_some()]
            .into_iter()
            .filter(|asked| *asked)
            .count();
        if shapes > 1 {
            return Some("two of across, dense, share and a word are two shapes");
        }
        if self.fit.is_some() && (self.across || self.dense) {
            return Some("fitted is a shape of its own: not across or dense");
        }
        if self.dense && !matches!(self.face, Face::Icon(_)) {
            return Some("dense is a size for an icon");
        }
        if self.drawing.is_some() && !matches!(self.face, Face::Icon(_)) {
            return Some("a drawing's size is for an icon");
        }
        None
    }

    /// The one shape, from everything asked for.
    fn shape(&self) -> Shape {
        if let Some((word, _)) = &self.word {
            let padding = match word {
                Word::Beside => theme::PAD_BUTTON,
                Word::Under => theme::PAD_ICON_BUTTON,
            };
            Shape::Fitted(self.fit.unwrap_or(padding))
        } else if self.portion.is_some() {
            Shape::Fitted(self.fit.unwrap_or(theme::PAD_CHOICE))
        } else if self.across {
            Shape::Across
        } else if let Some(padding) = self.fit {
            Shape::Fitted(padding)
        } else if self.dense {
            Shape::Square(theme::HIT_DENSE)
        } else {
            Shape::Square(theme::HIT)
        }
    }

    /// What this asks of the layout, in the pixels it is in: what the button
    /// is built from, and what a test holds to the one factor every size is
    /// read from.
    pub fn measures(&self) -> Measures {
        debug_assert!(self.conflict().is_none(), "{:?}", self.conflict());
        let scale = self.scale;
        let (side, padding) = match self.shape() {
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
            Face::Icon(_) => {
                let px = self
                    .drawing
                    .unwrap_or(if self.dense { Drawing::Inline } else { Drawing::Button })
                    .px();
                Size { width: px * scale, height: px * scale }
            }
            Face::Picture(_, size) | Face::Swatch(_, size) => {
                Size { width: size.width * scale, height: size.height * scale }
            }
        };
        let word = self.word.as_ref().map(|(place, _)| {
            scale
                * match place {
                    Word::Beside => theme::LABEL_SIZE,
                    Word::Under => theme::CAPTION_SIZE,
                }
        });
        Measures { drawing, side, padding, word, gap: theme::S2 * scale }
    }

    fn style_and_ink(&self) -> (theme::ButtonStyle, iced::Color) {
        if self.greyed.is_some() {
            let style: theme::ButtonStyle =
                if self.lit { theme::tool_button_lit_greyed } else { theme::tool_button };
            return (style, theme::TEXT_MUTE);
        }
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
        let shape = this.shape();
        let (style, ink) = this.style_and_ink();
        let ink = this.ink.unwrap_or(ink);
        let drawing: Element<'a, Message> = match &this.face {
            Face::Icon(name) => icon::icon(*name, measures.drawing.width, ink),
            Face::Picture(handle, _) => iced::widget::image(handle.clone())
                .width(Length::Fixed(measures.drawing.width))
                .height(Length::Fixed(measures.drawing.height))
                .into(),
            Face::Swatch(colour, _) => container(text(""))
                .width(Length::Fixed(measures.drawing.width))
                .height(Length::Fixed(measures.drawing.height))
                .style(theme::swatch(*colour))
                .into(),
        };
        let content: Element<'a, Message> = match (&this.word, measures.word) {
            (Some((Word::Beside, word)), Some(size)) => container(
                row![drawing, text(word.clone()).size(size)]
                    .spacing(measures.gap)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .align_x(Alignment::Center)
            .into(),
            (Some((Word::Under, word)), Some(size)) => {
                column![drawing, text(word.clone()).size(size)]
                    .width(Length::Fill)
                    .spacing(0)
                    .align_x(Alignment::Center)
                    .into()
            }
            _ => match shape {
                Shape::Fitted(_) if this.portion.is_some() => {
                    container(drawing).center_x(Length::Fill).into()
                }
                Shape::Fitted(_) => drawing,
                Shape::Square(_) | Shape::Across => container(drawing).center(Length::Fill).into(),
            },
        };
        let pressed = button(content).padding(measures.padding).style(style);
        let side = Length::Fixed(measures.side.unwrap_or_default());
        let pressed = match shape {
            Shape::Fitted(_) => match this.portion {
                Some(portion) => pressed.width(Length::FillPortion(portion)),
                // The content's height, so a word is never cut.
                None if this.word.is_some() => pressed.width(Length::Fill),
                None => pressed,
            },
            Shape::Across => pressed.width(Length::Fill).height(side),
            Shape::Square(_) => pressed.width(side).height(side),
        };
        if let Some(why) = this.greyed {
            return tip_greyed(pressed, this.said_on_hover.unwrap_or_default(), why);
        }
        let pressed = pressed.on_press_maybe(this.on_press);
        match this.said_on_hover {
            Some(said) => tip(pressed, said),
            None => pressed.into(),
        }
    }
}

/// [`tip`], shown to the right of `content` rather than under it: for the
/// menu bar and the menus, where a tip underneath covered the menu that
/// opens there (seen on a screen, 2026-11-28: Edit's tip over Undo).
pub fn side_tip<'a>(
    content: impl Into<Element<'a, Message>>,
    name: impl text::IntoFragment<'a>,
) -> Element<'a, Message> {
    let name = name.into_fragment();
    #[cfg(test)]
    DRAWN_TIPS.with(|tips| tips.borrow_mut().push(name.to_string()));
    let said = name.to_string();
    named::Named::new(
        tooltip(
            content,
            container(text(name).size(theme::LABEL_SIZE).color(theme::TEXT))
                .padding(theme::PAD_TIP)
                .style(theme::menu_card),
            tooltip::Position::Right,
        )
        .gap(theme::S2)
        .snap_within_viewport(true),
        said,
    )
    .into()
}

/// A number: a label, a field that takes typing, and a slider.
///
/// Built with [`number`] and given to a column like any element. `key` names
/// the number for its draft, and must be unique among the numbers of one
/// surface ([`Surface`]) at once: a [`Field::of`] where the field shows a
/// number of one thing of several.
pub struct Number<'a> {
    drafts: &'a Drafts,
    field: Field,
    label: String,
    value: f32,
    range: RangeInclusive<f32>,
    step: f32,
    shown: Option<String>,
    unit: Unit,
    trailing: Option<Element<'a, Message>>,
    on_release: Option<Message>,
    tip: Option<&'static str>,
    inline: bool,
    slider: bool,
    greyed: Option<&'static str>,
    on_change: Rc<dyn Fn(f32) -> Message + 'a>,
}

/// Start a [`Number`].
pub fn number<'a>(
    drafts: &'a Drafts,
    key: impl Into<Field>,
    label: impl Into<String>,
    value: f32,
    range: RangeInclusive<f32>,
    on_change: impl Fn(f32) -> Message + 'a,
) -> Number<'a> {
    Number {
        drafts,
        field: key.into().on(drafts.surface()),
        label: label.into(),
        value,
        range,
        step: 0.01,
        shown: None,
        unit: Unit::NONE,
        trailing: None,
        on_release: None,
        tip: None,
        inline: false,
        slider: true,
        greyed: None,
        on_change: Rc::new(on_change),
    }
}

impl<'a> Number<'a> {
    /// The slider's step. Typing is not held to it.
    pub fn step(mut self, step: f32) -> Self {
        self.step = step;
        self
    }

    /// How the value is written in its field, without its unit
    /// ([`Number::unit`]), or a word for it. Two places of decimals if this
    /// is not given.
    pub fn shown(mut self, shown: impl Into<String>) -> Self {
        self.shown = Some(shown.into());
        self
    }

    /// The unit the field shows after the number and reads after one typed,
    /// with the space before it if it has one: `" mm"`, `"%"`.
    pub fn unit(mut self, after: &'static str) -> Self {
        self.unit = Unit { after, ..Unit::NONE };
        self
    }

    /// A number of times, shown as `x 1.50`, and read with the sign or
    /// without.
    pub fn times(mut self) -> Self {
        self.unit = Unit { before: "x ", ..Unit::NONE };
        self
    }

    /// A share of one, shown and read in hundredths, to the whole one: 0.5
    /// is `50%`, and "50" typed is 0.5.
    pub fn percent(mut self) -> Self {
        self.unit = Unit::PERCENT;
        self.shown = Some(format!("{:.0}", self.value * Unit::PERCENT.per));
        self
    }

    /// What is sent when the slider is let go after it moved, or a value is
    /// entered in the field, for a number whose change is one undo entry or
    /// one save. See [`Release`].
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

    /// The label and the field alone, for a number that is entered and not
    /// dragged.
    pub fn typed_only(mut self) -> Self {
        self.slider = false;
        self
    }

    /// Greyed (issue 333) when given a reason: shown where it is, with its
    /// value, taking nothing, no typing, no drag and no message, and saying
    /// the reason on hover in place of its own tip, as every other greyed
    /// control does ([`tip_greyed`]).
    pub fn greyed(mut self, why: Option<&'static str>) -> Self {
        self.greyed = why;
        self
    }

    /// Something beside the field, such as an Apply button.
    pub fn trailing(mut self, trailing: impl Into<Element<'a, Message>>) -> Self {
        self.trailing = Some(trailing.into());
        self
    }
}

impl Number<'_> {
    /// Whether it is drawn greyed, taking nothing (`Number::greyed`).
    pub fn is_greyed(&self) -> bool {
        self.greyed.is_some()
    }

    /// The name its draft is kept under (`Message::FieldEdited`).
    pub fn key(&self) -> &'static str {
        self.field.name
    }

    /// What typing `typed` in the field sends.
    #[cfg(test)]
    pub(crate) fn typing(&self, typed: &str) -> Message {
        let typed = Draft { typed: typed.to_string(), over: self.value };
        Message::FieldEdited(self.field, typed)
    }

    /// What pressing enter in the field sends: what is typed, held to the
    /// range, through the same message the slider sends, and then what
    /// letting go of the slider sends; or, when what is typed is not a
    /// number, the draft let go and the value left alone.
    ///
    /// On the screen it is what is typed when *Enter* is pressed, which may
    /// be more than was when the field was drawn (`ui/entry.rs`).
    pub fn submitted(&self) -> Message {
        let typed = self.drafts.over(self.field, self.value);
        entered(
            self.field,
            typed.and_then(|typed| parse_number(typed, self.unit)),
            &self.range,
            &*self.on_change,
            self.on_release.as_ref(),
        )
    }
}

/// What *Enter* sends with `typed` read from the field:
/// [`Number::submitted`].
fn entered(
    field: Field,
    typed: Option<f32>,
    range: &RangeInclusive<f32>,
    on_change: &dyn Fn(f32) -> Message,
    on_release: Option<&Message>,
) -> Message {
    let Some(typed) = typed else {
        return Message::FieldSet(field, Box::new(Message::FieldDropped(field)), Release::Nothing);
    };
    let release = match on_release {
        Some(released) => Release::Now(Box::new(released.clone())),
        None => Release::Nothing,
    };
    let carried = on_change(typed.clamp(*range.start(), *range.end()));
    Message::FieldSet(field, Box::new(carried), release)
}

/// A number as it was made an element: its draft key, the range its slider
/// spans, whether it was greyed, what it says on hover and whether a step of
/// it owes a release. Only in a test build.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Drawn {
    pub(crate) key: &'static str,
    pub(crate) field: Field,
    pub(crate) range: RangeInclusive<f32>,
    pub(crate) greyed: bool,
    pub(crate) said: Option<&'static str>,
    pub(crate) owes: bool,
}

#[cfg(test)]
thread_local! {
    /// Every number made an element on this thread, in order, for the
    /// tests that say where a field is drawn, that none is drawn twice, and
    /// what range it is drawn with. Only in a test build.
    static DRAWN_NUMBERS: std::cell::RefCell<Vec<Drawn>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// The numbers `draw` makes elements of, in the order made. One made and
/// then dropped is counted, as [`tips_drawn_by`] counts a tip.
#[cfg(test)]
pub(crate) fn numbers_drawn_by<T>(draw: impl FnOnce() -> T) -> Vec<Drawn> {
    DRAWN_NUMBERS.with(|drawn| drawn.borrow_mut().clear());
    drop(draw());
    DRAWN_NUMBERS.with(|drawn| drawn.take())
}

impl<'a> From<Number<'a>> for Element<'a, Message> {
    fn from(number: Number<'a>) -> Self {
        #[cfg(test)]
        DRAWN_NUMBERS.with(|drawn| {
            drawn.borrow_mut().push(Drawn {
                key: number.field.name,
                field: number.field,
                range: number.range.clone(),
                greyed: number.greyed.is_some(),
                said: number.greyed.or(number.tip),
                owes: number.on_release.is_some(),
            })
        });
        let Number {
            drafts,
            field: at,
            label,
            value,
            range,
            step,
            shown,
            unit,
            trailing,
            on_release,
            tip: hover,
            inline,
            slider: with_slider,
            greyed,
            on_change,
        } = number;
        let why = greyed;
        let greyed = why.is_some();
        // A live number's tip is on its label, clear of the field and the
        // slider that are being used; a greyed one's reason is on all of it,
        // as on any other greyed control, but what trails it, which has a tip
        // of its own.
        let whole = |number: Element<'a, Message>| match why {
            Some(why) => tip(number, why),
            None => number,
        };
        let shown = shown.unwrap_or_else(|| format!("{value:.2}"));
        // A word in the place of a number ("none") has no unit.
        let shown = match parse_number(&shown, Unit::NONE) {
            Some(_) => format!("{}{shown}{}", unit.before, unit.after),
            None => shown,
        };
        #[cfg(test)]
        tests::reads_back(at.name, &shown, unit, value);
        let draft = drafts.over(at, value).filter(|_| !greyed);
        if draft.is_some() {
            drafts.drew(at);
        }
        let field = text_input("", draft.unwrap_or(&shown))
            .size(theme::LABEL_SIZE)
            .padding(theme::PAD_FIELD)
            .align_x(Alignment::End)
            .width(Length::Fixed(FIELD_WIDTH));
        // A field with nothing to send on input is drawn disabled and takes
        // no typing.
        let field: Element<'a, Message> = if greyed {
            field.into()
        } else {
            let held = draft.map(str::to_string);
            let (range, release) = (range.clone(), on_release.clone());
            let on_change = Rc::clone(&on_change);
            let field =
                field.on_input(move |typed| Message::FieldEdited(at, Draft { typed, over: value }));
            entry::Entry::new(field, at, held, move |typed| {
                let typed = typed.and_then(|typed| parse_number(typed, unit));
                entered(at, typed, &range, &*on_change, release.as_ref())
            })
            .into()
        };
        let label: Element<'a, Message> = {
            let colour = if greyed { theme::TEXT_MUTE } else { theme::TEXT_DIM };
            let label = text(label).size(theme::LABEL_SIZE).color(colour);
            match hover {
                Some(hover) if !greyed => tip(label, hover),
                _ => label.into(),
            }
        };
        let length = if inline { Length::Fixed(INLINE_SLIDER) } else { Length::Fill };
        let slide: Element<'a, Message> = if greyed {
            // As tall as the slider, its rail as thick, and no handle.
            container(
                progress_bar(range, value)
                    .length(length)
                    .girth(GREYED_RAIL)
                    .style(theme::greyed_rail),
            )
            .height(Length::Fixed(slider::Slider::<f32, Message>::DEFAULT_HEIGHT))
            .center_y(Length::Fixed(slider::Slider::<f32, Message>::DEFAULT_HEIGHT))
            .into()
        } else {
            // The release is owed by each step and paid when the slider is
            // let go, so a press that moves nothing sends nothing.
            let held = on_release.is_some();
            let owed = move || match &on_release {
                Some(released) => Release::Owed(Box::new(released.clone())),
                None => Release::Nothing,
            };
            let mut slide = slider(range, value, move |moved| {
                Message::FieldSet(at, Box::new(on_change(moved)), owed())
            })
            .step(step)
            .width(length);
            if held {
                slide = slide.on_release(Message::FieldReleased(at));
            }
            slide.into()
        };
        if inline {
            let line = row![label, slide, field].spacing(theme::S2).align_y(Alignment::Center);
            return trailed(whole(line.into()), trailing);
        }
        let top = row![label, Space::new().width(Length::Fill), field]
            .align_y(Alignment::Center)
            .spacing(theme::S2);
        match (with_slider, trailing) {
            (false, trailing) => trailed(whole(top.into()), trailing),
            (true, None) => whole(column![top, slide].spacing(theme::S1).into()),
            // The slider is under both, so it says the reason by itself.
            (true, trailing) => column![trailed(whole(top.into()), trailing), whole(slide)]
                .spacing(theme::S1)
                .into(),
        }
    }
}

/// `number` with `trailing` beside it, where there is one.
fn trailed<'a>(
    number: Element<'a, Message>,
    trailing: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    match trailing {
        Some(trailing) => {
            row![number, trailing].spacing(theme::S2).align_y(Alignment::Center).into()
        }
        None => number,
    }
}

/// What a number's field writes round the number, and takes round one
/// typed: written once, so that a field reads what it shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unit {
    before: &'static str,
    after: &'static str,
    /// How many of what is shown make one of the value.
    per: f32,
}

impl Unit {
    /// A number and nothing else.
    pub const NONE: Self = Self { before: "", after: "", per: 1.0 };
    const PERCENT: Self = Self { before: "", after: "%", per: 100.0 };
}

/// The number in what was typed into a field: the digits, with a sign or
/// without, and then nothing or the field's own `unit`, with a space or
/// without. `None` for anything else, and the value is left as it is: a
/// unit that is not the field's ("12 cm" in millimetres would be 12 mm), a
/// decimal comma ("80,5" would be 80), and what is no number.
pub fn parse_number(typed: &str, unit: Unit) -> Option<f32> {
    let typed = typed.trim();
    let (before, after) = (unit.before.trim(), unit.after.trim());
    let typed = match typed.split_at_checked(before.len()) {
        Some((sign, rest)) if sign.eq_ignore_ascii_case(before) => rest.trim_start(),
        _ => typed,
    };
    let digits = typed.len().saturating_sub(after.len());
    let typed = match typed.split_at_checked(digits) {
        Some((rest, own)) if own.eq_ignore_ascii_case(after) => rest.trim_end(),
        _ => typed,
    };
    // `f32` reads "inf" and "1e9" too, which nobody means to type here.
    let plain = typed.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+'));
    typed
        .parse::<f32>()
        .ok()
        .filter(|value| plain && value.is_finite())
        .map(|shown| shown / unit.per)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use proptest::prelude::*;

    /// Every number any test draws reads back as the value it stands for,
    /// to the places it is shown to: a field that shows another unit than
    /// its value is in takes what is typed for something else.
    pub(super) fn reads_back(key: &str, shown: &str, unit: Unit, value: f32) {
        let digits = shown.contains(|c: char| c.is_ascii_digit());
        let Some(read) = parse_number(shown, unit) else {
            assert!(!digits, "{key} shows {shown:?} and does not read it, by {unit:?}");
            return;
        };
        let after = |shown: &str| shown.chars().take_while(char::is_ascii_digit).count();
        let places = shown.split_once('.').map_or(0, |(_, rest)| after(rest));
        let half = 0.501 * 10.0_f32.powi(-(places as i32)) / unit.per + value.abs() * 1.0e-5;
        assert!((read - value).abs() <= half, "{key} shows {shown:?} for {value}");
    }

    #[test]
    fn a_number_is_read_with_its_own_unit_or_none() {
        let mm = Unit { after: " mm", ..Unit::NONE };
        let times = Unit { before: "x ", ..Unit::NONE };
        for typed in ["3", "3.00", " 3 mm", "3mm", "3 MM ", "+3 mm", "3."] {
            assert_eq!(parse_number(typed, mm), Some(3.0), "{typed:?}");
        }
        assert_eq!(parse_number("-0.5", mm), Some(-0.5));
        assert_eq!(parse_number(".25", Unit::NONE), Some(0.25));
        assert_eq!(parse_number("100%", Unit::PERCENT), Some(1.0));
        assert_eq!(parse_number("50 %", Unit::PERCENT), Some(0.5));
        assert_eq!(parse_number("x 1.50", times), Some(1.5));
        assert_eq!(parse_number("1.5", times), Some(1.5));
        assert_eq!(parse_number("45 °", Unit { after: "°", ..Unit::NONE }), Some(45.0));
    }

    /// Read as the digits it begins with, "12 cm" typed as Print size made
    /// the whole model 12 mm, and "80,5" made it 80.
    #[test]
    fn a_number_with_another_unit_or_a_comma_is_refused() {
        let mm = Unit { after: " mm", ..Unit::NONE };
        for typed in [
            "12 cm", "12 m", "12 in", "12\"", "80,5", "80,5 mm", "1,000", "12 mm mm", "12 mm.",
            "3 4", "1.2.3", "x 2", "off", "", "-", "mm", "%", "5%", "1e3", "inf", "NaN", "5°", "٣",
        ] {
            assert_eq!(parse_number(typed, mm), None, "{typed:?}");
        }
        assert_eq!(parse_number("12 mm", Unit::NONE), None);
        assert_eq!(parse_number("12 mm", Unit { after: " vx", ..Unit::NONE }), None);
    }

    /// Every source file of the application as the code the interface is made
    /// of: comments gone (line, block and nested, read in the same pass that
    /// knows strings and characters, so a `//` in `"https://.."` is not a
    /// comment and a `}` in a comment is not a bracket), and the bodies of test
    /// modules gone. A test module is any `mod` after a `#[cfg(..)]` that holds
    /// `test` (`#[cfg(test)]`, `#[cfg(all(test, target_os = "linux"))]`), with
    /// other attributes between and any visibility (`pub(super) mod tests`),
    /// inline or declared; and every file that is one, by the declaration, by
    /// being called `tests`, or by being in a folder of that name. The
    /// scans used to stop at the first `#[cfg(test)]\nmod `, and in `app.rs`
    /// that is a declaration, `mod paint_charts;`, at line 65: about 4,000
    /// lines were read by neither.
    ///
    /// What it cannot do: follow an import under another name (`use
    /// iced::widget::button as b`, then `b(..)`), or a macro that makes a
    /// button.
    pub(crate) fn application_code() -> Vec<(std::path::PathBuf, String)> {
        code_under(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"))
    }

    /// [`application_code`], of the crate whose sources are under `src`.
    pub(crate) fn code_under(src: &std::path::Path) -> Vec<(std::path::PathBuf, String)> {
        let files = rust_files(src);
        let read = |path: &std::path::PathBuf| {
            without_comments(
                &std::fs::read_to_string(path).expect("a source file reads").replace("\r\n", "\n"),
            )
        };
        // The modules that are only tests, by name.
        let test_modules: std::collections::HashSet<String> =
            files.iter().flat_map(|path| split_off_tests(&read(path)).1).collect();
        files
            .into_iter()
            .filter(|path| {
                let stem = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or_default();
                // And what is in the folder of such a module.
                let within = path.strip_prefix(src).unwrap_or(path);
                let of_tests = |name: &str| name == "tests" || test_modules.contains(name);
                !(of_tests(stem)
                    || within
                        .components()
                        .any(|part| part.as_os_str().to_str().is_some_and(of_tests)))
            })
            .map(|path| {
                let code = split_off_tests(&read(&path)).0;
                (path, code)
            })
            .collect()
    }

    /// The strings of `code` (comments gone), as written between their quotes.
    pub(crate) fn strings_in(code: &str) -> Vec<&str> {
        let bytes = code.as_bytes();
        let mut found = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            if (bytes[at] == b'"' || bytes[at] == b'\'')
                && let Some(end) = literal_end(code, at)
            {
                if bytes[at] == b'"' && end > at {
                    found.push(&code[at + 1..end]);
                }
                at = end;
            }
            at += 1;
        }
        found
    }

    /// If a string, a raw string or a character starts at `at` (on its opening
    /// quote), the index of its closing quote; none for a lifetime or a label.
    fn literal_end(text: &str, at: usize) -> Option<usize> {
        let bytes = text.as_bytes();
        match bytes[at] {
            b'"' => {
                // A raw string, if the quote has an `r` and some `#`s in front
                // of it; otherwise a string with escapes.
                let mut hashes = 0;
                let mut back = at;
                while back > 0 && bytes[back - 1] == b'#' {
                    hashes += 1;
                    back -= 1;
                }
                if back > 0 && bytes[back - 1] == b'r' {
                    let end = format!("\"{}", "#".repeat(hashes));
                    return Some(
                        text[at + 1..]
                            .find(&end)
                            .map_or(bytes.len() - 1, |far| at + 1 + far + end.len() - 1),
                    );
                }
                let mut i = at + 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                Some(i.min(bytes.len() - 1))
            }
            b'\'' => {
                if bytes.get(at + 1) == Some(&b'\\') {
                    // `'\n'`, `'\''`, `'\u{7b}'`.
                    let mut i = at + 3;
                    while i < bytes.len() && i < at + 12 && bytes[i] != b'\'' {
                        i += 1;
                    }
                    (bytes.get(i) == Some(&b'\'')).then_some(i)
                } else {
                    let width = text[at + 1..].chars().next()?.len_utf8();
                    (bytes.get(at + 1 + width) == Some(&b'\'')).then_some(at + 1 + width)
                }
            }
            _ => None,
        }
    }

    /// Every `.rs` file under `dir`, at any depth, but in a build folder
    /// (`target`). The one walker of the source scans: `application_code`
    /// here, and the scan of the temporary directory (`app/scratch_tests.rs`).
    pub(crate) fn rust_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        fn walk(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("the source directory reads") {
                let path = entry.expect("an entry reads").path();
                if path.is_dir() {
                    if path.file_name().is_some_and(|name| name != "target") {
                        walk(&path, found);
                    }
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    found.push(path);
                }
            }
        }
        let mut found = Vec::new();
        walk(dir, &mut found);
        found
    }

    /// `source` without its comments, line and block, the block ones nested as
    /// Rust's are; strings and characters are copied through whole.
    pub(crate) fn without_comments(source: &str) -> String {
        let bytes = source.as_bytes();
        let mut out = String::with_capacity(source.len());
        let mut at = 0;
        while at < bytes.len() {
            if (bytes[at] == b'"' || bytes[at] == b'\'')
                && let Some(end) = literal_end(source, at)
            {
                out.push_str(&source[at..=end]);
                at = end + 1;
            } else if source[at..].starts_with("//") {
                while at < bytes.len() && bytes[at] != b'\n' {
                    at += 1;
                }
            } else if source[at..].starts_with("/*") {
                let mut depth = 0;
                while at < bytes.len() {
                    if source[at..].starts_with("/*") {
                        depth += 1;
                        at += 2;
                    } else if source[at..].starts_with("*/") {
                        depth -= 1;
                        at += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        at += 1;
                    }
                }
                out.push(' ');
            } else {
                let c = source[at..].chars().next().unwrap_or(' ');
                out.push(c);
                at += c.len_utf8();
            }
        }
        out
    }

    /// `code` (comments gone) without the bodies of its inline test modules
    /// and the declarations of the ones that are files, and the names of those
    /// that are files.
    fn split_off_tests(code: &str) -> (String, Vec<String>) {
        let mut kept = String::new();
        let mut files = Vec::new();
        let mut rest = code;
        while let Some(at) = rest.find("#[cfg(") {
            let attribute_end = matching(rest, at + 1).unwrap_or(rest.len() - 1);
            let attribute = &rest[at..=attribute_end];
            let is_test = attribute
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .any(|word| word == "test")
                && !attribute.contains("not(test");
            let after = &rest[attribute_end + 1..];
            if !is_test {
                kept.push_str(&rest[..=attribute_end]);
                rest = after;
                continue;
            }
            // Past other attributes, and a visibility, to the `mod`.
            let mut tail = after.trim_start();
            while tail.starts_with("#[") {
                let close = matching(tail, 1).unwrap_or(tail.len() - 1);
                tail = tail[close + 1..].trim_start();
            }
            if let Some(visible) = tail.strip_prefix("pub") {
                tail = visible.trim_start();
                if tail.starts_with('(') {
                    let close = matching(tail, 0).unwrap_or(tail.len() - 1);
                    tail = tail[close + 1..].trim_start();
                }
            }
            let Some(declared) = tail.strip_prefix("mod ") else {
                // Not a module: a helper for tests, left in.
                kept.push_str(&rest[..=attribute_end]);
                rest = after;
                continue;
            };
            kept.push_str(&rest[..at]);
            match declared.find([';', '{']) {
                Some(end) if declared[end..].starts_with(';') => {
                    files.push(declared[..end].trim().to_string());
                    rest = &declared[end + 1..];
                }
                Some(end) => {
                    rest = match matching(declared, end) {
                        Some(close) => &declared[close + 1..],
                        None => "",
                    };
                }
                None => rest = "",
            }
        }
        kept.push_str(rest);
        (kept, files)
    }

    /// The index of the bracket that closes the one at `open` in `text`,
    /// reading past strings, raw strings and characters, which may hold
    /// brackets of their own.
    fn matching(text: &str, open: usize) -> Option<usize> {
        let bytes = text.as_bytes();
        let (up, down) = match bytes[open] {
            b'(' => (b'(', b')'),
            b'{' => (b'{', b'}'),
            b'[' => (b'[', b']'),
            _ => return None,
        };
        let mut depth = 0_usize;
        let mut at = open;
        while at < bytes.len() {
            if (bytes[at] == b'"' || bytes[at] == b'\'')
                && let Some(end) = literal_end(text, at)
            {
                at = end;
            } else if bytes[at] == up {
                depth += 1;
            } else if bytes[at] == down {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            at += 1;
        }
        None
    }

    /// The buttons of `code`: where each is called, by its path, and what it
    /// holds. A `button(` and an `iced::widget::Button::new(`, however it is
    /// written and over however many lines.
    fn buttons_in(code: &str) -> Vec<(String, String, String)> {
        let squeezed: String = code.split_whitespace().collect();
        let mut found = Vec::new();
        for (open, _) in squeezed.match_indices('(') {
            let before = &squeezed[..open];
            let start = before
                .rfind(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':'))
                .map_or(0, |at| at + 1);
            let path_called = &before[start..];
            let leading = &before[..start];
            if leading.ends_with("fn") || leading.ends_with('.') {
                continue;
            }
            let name = path_called.rsplit("::").next().unwrap_or_default();
            let is_button = matches!(name, "button" | "button_secondary" | "toggle")
                || path_called.ends_with("Button::new");
            if !is_button || path_called.starts_with("raw_input") {
                continue;
            }
            let inside = matching(&squeezed, open)
                .map(|close| squeezed[open + 1..close].to_string())
                .unwrap_or_default();
            // What it sits in: the call before, which is `tip(` or `tooltip(`
            // for a button that says what it does.
            found.push((path_called.to_string(), leading.to_string(), inside));
        }
        found
    }

    /// A button with no word made by hand (a swatch: `text("")` or a space, with a
    /// colour behind it) is in a tip, wherever it is made: read from the source
    /// (`application_code`), for the screens that `app/tips_tests.rs` does not
    /// put up. An icon and a picture cannot be drawn without one
    /// (`no_icon_is_drawn_outside_the_component`).
    #[test]
    fn a_button_with_no_word_made_by_hand_has_a_tip() {
        let mut untipped = Vec::new();
        for (path, code) in application_code().iter().filter(|(path, _)| !path.ends_with("ui.rs")) {
            for (called, leading, inside) in buttons_in(code) {
                let bare =
                    ["space(", "space::", "Space::"].iter().any(|empty| inside.contains(empty));
                let wordless = inside.contains("text(\"\")") || bare && !inside.contains("text(");
                let tips = ["tip(", "tip_greyed(", "tip_unless("];
                if wordless && !tips.iter().any(|tip| leading.ends_with(tip)) {
                    let shown: String = inside.chars().take(60).collect();
                    untipped.push(format!("{}: {called}({shown}", path.display()));
                }
            }
        }
        assert!(untipped.is_empty(), "buttons with no word and no tip:\n{}", untipped.join("\n"));
    }

    #[test]
    fn a_label_says_something_by_a_word_and_a_tip_repeats_it_by_its_words() {
        for label in ["", "+", "1", "X", "-X", "STL", "3MF", "armed"] {
            assert!(says_nothing(label), "{label:?}");
        }
        for label in ["Cut", "Up", "+ Add a brush", "3 lights"] {
            assert!(!says_nothing(label), "{label:?}");
        }
        for (label, tip) in [
            ("Cut", "Cut: drag a line"),
            ("Remove last", "Removes the last"),
            ("Open…", "Open it"),
            ("Paint", "Paint"),
        ] {
            assert!(repeats(label, tip), "{label:?}, {tip:?}");
        }
        for (label, tip) in [
            ("Gizmo", "Move, turn and scale the body  W"),
            ("on", "Mask: protects what it covers  M"),
            ("", "Delete layer"),
            ("Paint", "Covers what is under it, on a Normal layer"),
        ] {
            assert!(!repeats(label, tip), "{label:?}, {tip:?}");
        }
    }

    /// **No icon is drawn outside the component** (issue 240, the third report
    /// of an icon the wrong size, and the maintainer's word: "we likely need
    /// our own components"). Read from the source, as
    /// `a_button_with_no_word_made_by_hand_has_a_tip` is: outside this file, the
    /// icon module's own and the tests, there is no call of `icon::icon(` (the
    /// one function that draws an icon), and no button, however made, with an
    /// icon, a picture, a canvas or an svg anywhere in what it holds.
    ///
    /// What it cannot see: a picture made in one place and handed to
    /// `button(face)` from a variable, which is how the palette's tiles and
    /// the insert brushes' models are made (a tile with a picture and a
    /// caption is not an icon button, and its size is in logical pixels, so it
    /// follows the interface; its texture does not, see the head of this
    /// file); an icon drawn by building `IconProgram` by some other road
    /// (nothing outside `icon.rs` can name it); a canvas that is not in a
    /// button; an import under another name; and an icon button given a wrong
    /// `Drawing` for where it is. And the headings, which are made here with
    /// a caret and a title, are not icon buttons and are left to this file.
    #[test]
    fn no_icon_is_drawn_outside_the_component() {
        let mut by_hand = Vec::new();
        for (path, code) in application_code()
            .iter()
            .filter(|(path, _)| !path.ends_with("ui.rs") && !path.ends_with("icon.rs"))
        {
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
    /// picture, a canvas or an svg anywhere inside a button.
    fn made_by_hand(code: &str) -> Vec<String> {
        let mut found = Vec::new();
        let squeezed: String = code.split_whitespace().collect();
        let loose = |at: usize| {
            // A name that merely ends in it (`my_icon::icon(`).
            !squeezed[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_')
        };
        for (at, _) in squeezed.match_indices("icon::icon(") {
            if loose(at) {
                found.push("icon::icon(".to_string());
            }
        }
        for (called, _, inside) in buttons_in(code) {
            for needle in ["image(", "canvas(", "svg(", "Image::new(", "icon::icon("] {
                for (at, _) in inside.match_indices(needle) {
                    let before = inside[..at].chars().next_back();
                    if !before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        found.push(format!("{called}( .. {needle}"));
                    }
                }
            }
        }
        found
    }

    /// The scans find what they are for: a button made as the hierarchy's
    /// was, by hand, however it is spread over lines or wrapped; a button
    /// made with `Button::new`; one that holds a picture in a container; the
    /// code after a test module's declaration; and not the code in a test
    /// module's body, a comment, a name that only ends the same way, or the
    /// component.
    #[test]
    fn the_scans_find_a_hand_made_button_and_a_button_with_no_tip() {
        let by_hand = "crate::ui::tip(\n    button(\n        icon::icon(name, 14.0, ink)\n    ).padding(3), \"x\")";
        assert_eq!(made_by_hand(by_hand), ["icon::icon(", "button( .. icon::icon("]);
        assert_eq!(
            made_by_hand("let a = button(\n  container(iced::widget::image(h))).width(2);"),
            ["button( .. image("]
        );
        assert_eq!(
            made_by_hand("tip(iced::widget::Button::new(image(h)), \"x\")"),
            ["iced::widget::Button::new( .. image("]
        );
        assert!(made_by_hand("let b = my_icon::icon(x);").is_empty());
        assert!(made_by_hand("crate::ui::icon_button(IconName::Plus, \"New\").into()").is_empty());
        // The tip scan: a button inside a tip, and one that is not.
        let tipped = buttons_in("crate::ui::tip(button(text(\"a (b)\")).on_press(m), \"x\")");
        assert_eq!(tipped.len(), 1);
        assert!(tipped[0].1.ends_with("tip("));
        let bare = buttons_in("let b = iced::widget::Button::new(text(\"a\"));");
        assert_eq!(bare.len(), 1);
        assert!(!bare[0].1.ends_with("tip("), "{bare:?}");
        // What is read: a declaration of a test file, then code, then an
        // inline test module whose body has braces in strings.
        let read = |source: &str| split_off_tests(&without_comments(source)).0;
        let code = "#[cfg(test)]\nmod paint_charts;\nfn a() { button(icon::icon(x)) }\n#[cfg(test)]\nmod tests {\n    fn t() { let s = \"}\"; button(icon::icon(y)); }\n}\nfn b() {}";
        let kept = read(code);
        assert!(kept.contains("fn a()") && kept.contains("fn b()"), "{kept}");
        assert!(!kept.contains("fn t()") && !kept.contains("paint_charts"), "{kept}");
        // A `//` in a string is not a comment (it cut the string in half and
        // hid what followed), nor is a `}` in a comment a bracket.
        let hidden = "#[cfg(test)]\nmod tests {\n  fn t() { open(\"https://x/\"); }\n}\nfn real() { button(icon::icon(a)) }";
        let kept = read(hidden);
        assert!(kept.contains("fn real()") && !kept.contains("fn t()"), "{kept}");
        let block = "#[cfg(test)]\nmod tests { /* } */ fn t() {} }\nfn real() {}";
        let kept = read(block);
        assert!(kept.contains("fn real()") && !kept.contains("fn t()"), "{kept}");
        // Any visibility, other attributes between, `cfg(all(test, ..))`.
        for header in [
            "#[cfg(test)]\npub(super) mod tests",
            "#[cfg(all(test, target_os = \"linux\"))]\nmod uinput",
            "#[cfg(test)]\n#[allow(dead_code)]\nmod tests",
        ] {
            let kept = read(&format!("{header} {{ fn t() {{}} }}\nfn real() {{}}"));
            assert!(kept.contains("fn real()") && !kept.contains("fn t()"), "{header}: {kept}");
        }
        assert!(read("#[cfg(not(test))]\nmod real { fn k() {} }").contains("fn k()"));
        // What a button holds is read whole when it holds a string with `//`.
        let held = buttons_in(&read(
            "fn f() { tip(button(text(s.trim_start_matches(\"https://\"))), \"x\") }",
        ));
        assert_eq!(held.len(), 1);
        assert!(held[0].2.contains("https://"), "{held:?}");
    }

    /// The scans read what they should: the whole of `app.rs` (past the
    /// `mod paint_charts;` at its line 65 that they used to stop at), and
    /// nothing from a test module, in a file of its own or inline; and they see
    /// as many buttons as there are, which a silent break would drop to none.
    #[test]
    fn the_scans_read_the_whole_application_and_none_of_its_tests() {
        let code = application_code();
        let of = |name: &str| {
            code.iter()
                .find(|(path, _)| path.ends_with(name))
                .map(|(_, code)| code.as_str())
                .unwrap_or_else(|| panic!("{name} was not read"))
        };
        let app = of("app.rs");
        assert!(app.contains("fn key_event("), "the end of app.rs was not read");
        assert!(of("panel.rs").contains("fn build_view"));
        assert!(!of("at_pointer.rs").contains("fn a_held_space_does_not_strobe_the_card"));
        for tests in ["camera_tests.rs", "test_support.rs", "prompt_tests.rs"] {
            assert!(
                !code.iter().any(|(path, _)| path.ends_with(tests)),
                "{tests} is a test module and was read"
            );
        }
        // For every file, nothing that is a test is in what is read.
        for (path, code) in &code {
            assert!(
                !code.contains("#[test]") && !code.contains("proptest!"),
                "{} is read with a test in it",
                path.display()
            );
        }
        let buttons: usize = code.iter().map(|(_, code)| buttons_in(code).len()).sum();
        assert!(buttons > 100, "the scans see {buttons} buttons");
        eprintln!("the scans read {} files and see {buttons} buttons", code.len());
    }

    /// Changing the interface's size changes nothing an icon button asks for
    /// in logical pixels: iced multiplies the whole interface by the one
    /// factor (`Hani::interface_scale`), so a button that asked for its own
    /// would be counted twice. The factor reaches the component only where it
    /// is told (the preview of another size), and then everything
    /// [`IconButton::measures`] gives takes it, in every shape: the drawing,
    /// the side, the padding, the word and the gap.
    ///
    /// What this holds is `measures`, and the button is built from nothing
    /// else (`From<IconButton>` reads its numbers from it and from no
    /// constant); it does not lay the built button out, which needs iced's real
    /// renderer, so a number written into the builder past `measures` would not
    /// be seen by it.
    #[test]
    fn what_an_icon_button_asks_for_follows_the_factor_in_every_shape() {
        let swatch = || iced::widget::image::Handle::from_rgba(1, 1, vec![0; 4]);
        let shapes = |scale: f32| {
            vec![
                icon_button(IconName::Plus, "x").scale(scale),
                icon_button(IconName::Plus, "x").scale(scale).dense(),
                icon_button(IconName::Plus, "x").scale(scale).across(),
                icon_button(IconName::Plus, "x").scale(scale).fitted(theme::PAD_BUTTON),
                icon_button(IconName::Plus, "x").scale(scale).label("Word"),
                captioned_button(IconName::Plus, "Word").scale(scale),
                icon_button(IconName::Plus, "x").scale(scale).share(2),
                icon_button(IconName::Plus, "x").scale(scale).share(2).fitted(3.0),
                icon_button(IconName::Plus, "x").scale(scale).drawing(Drawing::Tool),
                icon_button(IconName::Plus, "x").scale(scale).dense().drawing(Drawing::Chrome),
                picture_button(swatch(), 28.0, 18.0, "x").scale(scale),
                swatch_button(iced::Color::WHITE, 28.0, 18.0, "x").scale(scale),
            ]
        };
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        for scale in [0.75_f32, 1.5, 2.0] {
            for (at_scale, at_one) in shapes(scale).into_iter().zip(shapes(1.0)) {
                let (scaled, one) = (at_scale.measures(), at_one.measures());
                assert!(near(scaled.drawing.width, one.drawing.width * scale));
                assert!(near(scaled.drawing.height, one.drawing.height * scale));
                assert_eq!(
                    scaled.side.map(|side| side / scale).map(|side| (side * 1e3).round()),
                    one.side.map(|side| (side * 1e3).round())
                );
                for (a, b) in [
                    (scaled.padding.left, one.padding.left),
                    (scaled.padding.right, one.padding.right),
                    (scaled.padding.top, one.padding.top),
                    (scaled.padding.bottom, one.padding.bottom),
                    (scaled.gap, one.gap),
                ] {
                    assert!(near(a, b * scale), "{a} against {b} at {scale}");
                }
                assert_eq!(scaled.word.map(|word| word / scale), one.word);
            }
        }
    }

    /// The builder does not depend on the order of its calls, and a
    /// contradictory pair is named.
    #[test]
    fn the_builder_is_the_same_in_any_order_and_names_a_contradiction() {
        let one = icon_button(IconName::Plus, "x").dense().drawing(Drawing::Chrome).measures();
        let other = icon_button(IconName::Plus, "x").drawing(Drawing::Chrome).dense().measures();
        assert_eq!(one, other);
        let one = icon_button(IconName::Plus, "x").share(2).fitted(3.0).measures();
        let other = icon_button(IconName::Plus, "x").fitted(3.0).share(2).measures();
        assert_eq!(one, other);
        let one = icon_button(IconName::Plus, "x").label("a").lit(true).scale(2.0).measures();
        let other = icon_button(IconName::Plus, "x").scale(2.0).lit(true).label("a").measures();
        assert_eq!(one, other);
        // A share is not lost to an `across` that comes after: it is a
        // contradiction, said.
        assert!(icon_button(IconName::Plus, "x").share(2).across().conflict().is_some());
        assert!(icon_button(IconName::Plus, "x").across().share(2).conflict().is_some());
        assert!(icon_button(IconName::Plus, "x").dense().across().conflict().is_some());
        assert!(icon_button(IconName::Plus, "x").label("a").across().conflict().is_some());
        assert!(captioned_button(IconName::Plus, "a").across().conflict().is_some());
        assert!(icon_button(IconName::Plus, "x").across().fitted(2.0).conflict().is_some());
        assert!(icon_button(IconName::Plus, "x").label("a").fitted(2.0).conflict().is_none());
        assert!(
            icon_button(IconName::Plus, "x").dense().drawing(Drawing::Tool).conflict().is_none()
        );
    }

    /// An icon button leaves its drawing room, at every size and in every
    /// shape of a square, and follows the one factor it is given. The card's
    /// six patterns were a drawing of 14 in about 7.7 pixels of room: a share of
    /// a row of the falloff's width, less iced's padding of 10 each side.
    #[test]
    fn an_icon_button_leaves_its_drawing_room_and_follows_the_factor() {
        for scale in [0.75_f32, 1.0, 1.25, 2.0] {
            for dense in [false, true] {
                let mut button_of = icon_button(IconName::Explode, "x").scale(scale);
                if dense {
                    button_of = button_of.dense();
                }
                let measures = button_of.measures();
                let (hit, drawing) = (measures.side.unwrap_or_default(), measures.drawing.width);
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
                number(drafts, "k", "Radius", 1.0, 0.5..=20.0, Message::BrushRadiusChanged)
                    .unit(" mm");
            match number.submitted() {
                Message::FieldSet(_, carried, Release::Nothing) => format!("{carried:?}"),
                other => panic!("not a FieldSet under its own key, owing nothing: {other:?}"),
            }
        };
        let mut drafts = Drafts::default();
        assert_eq!(carried(&drafts), format!("{:?}", Message::FieldDropped("k".into())));
        drafts.typed("k".into(), Draft { typed: "4.5 mm".into(), over: 1.0 });
        assert_eq!(carried(&drafts), format!("{:?}", Message::BrushRadiusChanged(4.5)));
        drafts.typed("k".into(), Draft { typed: "400".into(), over: 1.0 });
        assert_eq!(carried(&drafts), format!("{:?}", Message::BrushRadiusChanged(20.0)));
        for refused in ["big", "12 cm", "4,5"] {
            drafts.typed("k".into(), Draft { typed: refused.into(), over: 1.0 });
            assert_eq!(carried(&drafts), format!("{:?}", Message::FieldDropped("k".into())));
        }
    }

    /// A number given an `on_release` sends it when a value is entered, as
    /// letting go of its slider does, and only when what was typed set
    /// something (issue 425).
    #[test]
    fn an_entered_number_is_let_go_of() {
        let released = |drafts: &Drafts| {
            let number = number(drafts, "k", "Amount", 0.0, 0.0..=1.0, Message::MaskAmountChanged)
                .on_release(Message::MaskAmountReleased);
            match number.submitted() {
                Message::FieldSet(_, carried, release) => {
                    let release = match release {
                        Release::Nothing => None,
                        Release::Now(released) => Some(format!("{released:?}")),
                        Release::Owed(owed) => panic!("owed, not let go of: {owed:?}"),
                    };
                    (format!("{carried:?}"), release)
                }
                other => panic!("not a FieldSet under its own key: {other:?}"),
            }
        };
        let mut drafts = Drafts::default();
        drafts.typed("k".into(), Draft { typed: "0.4".into(), over: 0.0 });
        assert_eq!(
            released(&drafts),
            (
                format!("{:?}", Message::MaskAmountChanged(0.4)),
                Some(format!("{:?}", Message::MaskAmountReleased))
            )
        );
        drafts.typed("k".into(), Draft { typed: "none".into(), over: 0.0 });
        assert_eq!(released(&drafts), (format!("{:?}", Message::FieldDropped("k".into())), None));
    }

    proptest! {
        /// Whatever a field shows, with two places and a unit, reads back as
        /// the value it shows: so pressing enter on a field nobody changed
        /// sets what was already there.
        #[test]
        fn what_a_field_shows_reads_back(
            value in -1000.0_f32..1000.0,
            after in proptest::sample::select(vec!["", " mm", "%", "°", " vx"]),
        ) {
            let shown = format!("{value:.2}{after}");
            let read = parse_number(&shown, Unit { after, ..Unit::NONE }).expect("a shown number reads");
            let rounded: f32 = format!("{value:.2}").parse().unwrap();
            prop_assert_eq!(read, rounded);
        }
    }
}
