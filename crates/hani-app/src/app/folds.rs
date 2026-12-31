// SPDX-License-Identifier: AGPL-3.0-only

//! Every block of the dock folds (issue 270, piece 1).
//!
//! Each block of the dock, on both tabs and in every workspace, is a
//! [`Panel`]: a heading that folds, drawn by `Hani::section_with`, and
//! under it what the block holds while it is open. Which are open is
//! `Hani::expanded`, a flag a [`PanelSection`], and each workspace keeps
//! its own (`workspace::Memory`). It is held for the session and not kept
//! in a file.
//!
//! A shut panel hides only what is drawn in the dock. What it holds is
//! still in hand if it was, still answers its key, and is still in the
//! palette at the pointer, the Space card and the bar, which do not fold.
//!
//! **One rule opens a shut panel from elsewhere: an action that adds a
//! row opens the panel that holds it, in the open workspace.** A body
//! added, a layer added, a brush of the user's kept, a map taken in, a
//! paint put on the rack: each opens BODIES, LAYERS, YOURS, DISPLACEMENT
//! MAPS or RACK, whichever control or key it came from. Choosing a row
//! does not: a body is chosen by every press on the model, and BODIES
//! would never stay shut. For the same reason a shape set down in Sculpt,
//! which is a folder and the shape until it is joined into the body, opens
//! nothing: every press with such a brush would open BODIES again. A
//! document put in place of another (a new sculpt, a file opened, an
//! import, the workbench) opens nothing and shuts nothing: what it holds
//! was not added by the user, and its ids start again, so its rows cannot
//! be set against the old one's. An undo or a redo opens nothing and shuts
//! nothing, whatever rows it puts back or takes away, by the Edit menu, the
//! keys, a pen's button or the SpaceMouse's (issue 343, the maintainer on
//! 2026-12-11: "Undo/redo shouldn't trigger trigger shutter/open."): the
//! rows it puts back were the user's once, but stepping the history is
//! not adding them. The folder's joins chip, whose point is to put
//! SOFT JOINS in front of the user, opens it if it was shut
//! (`booleans.rs`). The one find in the dock, the rack's, is inside
//! RACK, so its matches are under the field that was typed in.
use iced::widget::{column, row};
use iced::{Alignment, Element};

use super::Hani;
use crate::message::{Message, PanelSection};
use crate::theme;

/// A block of the dock: which it is, whether it is open, and what is
/// drawn, its heading and, open, what it holds. Which it is and whether it
/// is open are read by the walk of the dock in the tests, since a drawn
/// element cannot be looked into.
#[cfg_attr(not(test), allow(dead_code))]
pub(super) struct Panel<'a> {
    pub which: PanelSection,
    pub open: bool,
    /// How many controls the body laid out, for a panel whose body is a
    /// list of them (`Hani::section_of`), open; `None` for any other. The
    /// tests hold the Tool tab's MASK to the card's and CUT to the bar's
    /// by it.
    pub listed: Option<usize>,
    pub element: Element<'a, Message>,
}

impl<'a> From<Panel<'a>> for Element<'a, Message> {
    fn from(panel: Panel<'a>) -> Self {
        panel.element
    }
}

/// What a tab of the dock is made of: panels, and on the Library of
/// Sculpt and Transform the controls over and under the brushes that no
/// panel holds yet ("+ Add a brush" and what it opens, the row of keys,
/// and forgetting the brush that is lit). They are one panel, MANAGE, when
/// they move, which is a later piece of issue 270.
pub(super) enum Block<'a> {
    Panel(Panel<'a>),
    Control(Element<'a, Message>),
}

impl<'a> From<Panel<'a>> for Block<'a> {
    fn from(panel: Panel<'a>) -> Self {
        Block::Panel(panel)
    }
}

impl<'a> From<Block<'a>> for Element<'a, Message> {
    fn from(block: Block<'a>) -> Self {
        match block {
            Block::Panel(panel) => panel.element,
            Block::Control(element) => element,
        }
    }
}

/// How many rows each list that opens when one is added has: counted
/// before a message and after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Rows {
    /// Which document the rows are of (`Hani::documents`): a message that
    /// puts another in its place opens nothing.
    document: u64,
    /// How many undos and redos had been applied (`Hani::history_steps`):
    /// a message that steps the history opens nothing, whatever it took
    /// away or put back. Counted, not matched on the message, so that every
    /// road to an undo is the same: `Message::Undo` from the Edit menu,
    /// Ctrl Z as a key handed on to it, a pen's button set to Undo.
    steps: u64,
    /// The document's rows, but for those a shape placed in Sculpt is
    /// holding until it is joined.
    bodies: usize,
    /// The active body's layers, with which body that is: a layer count
    /// that changes with the body chosen is not a layer added.
    layers: (hani_core::NodeId, usize),
    /// The user's own brushes: not those kept under the name of one that
    /// came with the application, which stay in that one's group.
    own: usize,
    maps: usize,
    /// The rack in hand's paints, with which rack that is: its place, and
    /// of how many, since with one deleted the next has its place (issue
    /// 341).
    paints: ((usize, usize), usize),
}

impl Hani {
    /// The rows of the lists that open when one is added, as they are now.
    pub(super) fn rows(&self) -> Rows {
        let came = super::presets::core();
        let own = self
            .studio
            .presets
            .list
            .iter()
            .filter(|held| !came.iter().any(|core| core.name == held.name))
            .count();
        let rack = &self.painting.rack;
        // A shape set down in Sculpt is a folder round the body it was set
        // down on, with the shape in it, until it is joined (`app/placed.rs`):
        // two rows that are the shape on its way into the body, not rows the
        // user added to the list.
        let placed = self.rows_placed();
        Rows {
            document: self.documents,
            steps: self.history_steps,
            bodies: self.doc.node_count().saturating_sub(placed),
            layers: (self.doc.active(), self.doc.active_volume().layers().len()),
            own,
            maps: self.inserts.maps.len(),
            paints: ((rack.in_hand, rack.racks.len()), rack.rack().paints.len()),
        }
    }

    /// Open, in the open workspace, each panel a row was added to since
    /// `before`.
    pub(super) fn open_where_rows_were_added(&mut self, before: Rows) {
        let now = self.rows();
        // Another document is not rows added to this one: the panels stay
        // as they were left, whatever it holds.
        if now.document != before.document {
            return;
        }
        // Nor is a step of the history: a row an undo or a redo put back is
        // not one the user added (issue 343).
        if now.steps != before.steps {
            return;
        }
        for (added, which) in [
            (now.bodies > before.bodies, PanelSection::Bodies),
            (grew(before.layers, now.layers), PanelSection::Layers),
            (now.own > before.own, PanelSection::Yours),
            (now.maps > before.maps, PanelSection::Maps),
            (grew(before.paints, now.paints), PanelSection::Rack),
        ] {
            if added {
                self.expanded[which as usize] = true;
            }
        }
    }
}

/// Whether a list of whose rows `was` and `is` are the counts grew, the
/// same list: the first of each pair says which list it is.
fn grew<T: PartialEq>(was: (T, usize), is: (T, usize)) -> bool {
    was.0 == is.0 && is.1 > was.1
}

/// Whether a message can add a row: neither the frame nor the pointer
/// moving does, and they are most of the messages there are.
pub(super) fn may_add_rows(message: &Message) -> bool {
    message.class().may_add_rows()
}

impl Hani {
    /// A collapsible block: a clickable heading, and a body built only when it
    /// is open.
    ///
    /// The body is a closure rather than an `Element` so a closed section
    /// costs nothing to lay out: `view` runs every frame.
    ///
    /// The solo badge rides here rather than inside `bodies_panel` for one
    /// reason: it has to survive the section being collapsed. Soloing a body,
    /// folding the Bodies section away and forgetting is the same predicament as
    /// soloing and scrolling away, which is what the indicator exists for.
    pub(super) fn section<'a>(
        &'a self,
        which: PanelSection,
        body: impl FnOnce() -> Element<'a, Message>,
    ) -> super::folds::Panel<'a> {
        // The SOLO badge goes beside the heading and not inside it: inside,
        // a press on the word would fold the section away, which is not
        // what a status indicator should do. See `ui::heading`.
        self.section_with(which, self.solo_badge(which), body)
    }

    /// [`Self::section`] with something of the caller's beside the heading,
    /// such as the name of the brush in hand.
    ///
    /// Every block of the dock is made here, which is how one of them is
    /// told from another (`app/folds.rs`).
    pub(super) fn section_with<'a>(
        &'a self,
        which: PanelSection,
        extra: Option<Element<'a, Message>>,
        body: impl FnOnce() -> Element<'a, Message>,
    ) -> super::folds::Panel<'a> {
        self.fold(which, extra, None, body)
    }

    /// [`Self::section_with`] with buttons of their own after what is
    /// beside the heading, outside its hover line, so that each says what
    /// it does on hover and not what the section is for: BODIES' view
    /// buttons.
    pub(super) fn fold<'a>(
        &'a self,
        which: PanelSection,
        extra: Option<Element<'a, Message>>,
        buttons: Option<Element<'a, Message>>,
        body: impl FnOnce() -> Element<'a, Message>,
    ) -> super::folds::Panel<'a> {
        // The heading says what the section is for on hover, over the
        // heading and what is beside it, the brush's name or the folder's.
        // See `app/help.rs`.
        let open = self.expanded[which as usize];
        let mut heading: Element<'a, Message> = crate::ui::tip_maybe(
            crate::ui::heading(which.title(), open, Message::SectionToggled(which), extra),
            super::help::section_tip(which),
        );
        if let Some(buttons) = buttons {
            heading = row![heading, buttons].align_y(Alignment::Center).spacing(theme::S2).into();
        }
        let element =
            if open { column![heading, body()].spacing(theme::S2).into() } else { heading };
        super::folds::Panel { which, open, listed: None, element }
    }

    /// [`Self::section`] whose body is a column of `controls`, which says
    /// how many it laid out (`Panel::listed`).
    pub(super) fn section_of<'a>(
        &'a self,
        which: PanelSection,
        spacing: f32,
        controls: impl FnOnce() -> Vec<Element<'a, Message>>,
    ) -> super::folds::Panel<'a> {
        let mut listed = None;
        let mut panel = self.section(which, || {
            let controls = controls();
            listed = Some(controls.len());
            iced::widget::Column::with_children(controls).spacing(spacing).into()
        });
        panel.listed = listed;
        panel
    }
}

#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod tests;
