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
use crate::app::Workspace;
use crate::message::Message;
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

/// A block of the dock, with a heading that folds.
///
/// The panel has more in it than fits a 1080 high window, and a scrollable
/// alone left every settings section below the fold, including the SpaceMouse
/// bindings, which made a deliberately rebindable puck practically
/// unrebindable. Collapsing keeps every heading reachable without a scroll.
///
/// Every block of the dock is one of these, on both tabs and in every
/// workspace (issue 270), and each workspace has its own open and shut
/// (`app/workspace.rs`), held for the session and not kept in a file.
///
/// **A variant's place in `ALL` is its index** into what is open, by
/// `as usize`: `ALL` is in the order they are declared, which
/// `app/folds.rs` tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelSection {
    Bodies,
    Workbench,
    /// What was ADD, split in two by issue 270, piece 3b: how the part in
    /// hand goes on, and the models of the insert brush it is one of. See
    /// `app/place.rs`.
    Place,
    Models,
    /// BRUSH, split in five by issue 270, piece 3a: the brush's size and
    /// weight; its edge; what it does; the picture across its tip. Save,
    /// Save as new and Revert over them are a row of their own, not a
    /// panel. See `app/tool_tab.rs`.
    Size,
    Falloff,
    Effect,
    Tip,
    Stroke,
    /// The mirror planes and the radial copies. See `app/radial.rs`.
    Symmetry,
    /// FORM's bulk and detail gain, and DEFORM. See `app/form.rs` and
    /// `app/deform.rs`.
    Reshape,
    /// FORM's shell, and EXTRACT. See `app/hollow.rs`.
    HollowAndExtract,
    /// The button that puts the revolve's axis up, on Transform's Pick tab
    /// since issue 270, piece 3b. See `app/revolve.rs`.
    Revolve,
    References,
    Pattern,
    /// DETAIL's voxel size.
    Resolution,
    /// FILAMENTS since issue 270, piece 5: the printer's slots, for a 3MF
    /// in colour. See `app/export_panels.rs`.
    Filament,
    /// The lights. See `app/lighting.rs`.
    Lighting,
    /// The paint layers of the active body. See `app/layers.rs`.
    Layers,
    /// The one-press coats. See `app/coats.rs`.
    Coats,
    /// The soft joins of a combining folder's rows, while its chip has
    /// asked for them. See `app/booleans.rs`.
    Joins,
    /// The groups of the brush grid on the Library tab, as
    /// `app/offered.rs` gives them.
    SculptBrushes,
    LinesAndStamps,
    AddBakedIn,
    /// The user's own brushes, in Sculpt and in Transform.
    Yours,
    /// Transform's group of the palette: the shapes that add.
    ShapesAndCables,
    /// Transform's library beyond the palette. See `app/adding.rs`.
    BodyCopies,
    Maps,
    /// Paint's library. See `app/rack.rs` and `app/painting.rs`.
    Rack,
    PaintInHand,
    /// Print's library. See `app/export_panels.rs`.
    Files,
    WithThePaint,
    /// The Model tab's (issue 270, piece 2): BODIES' verbs, its booleans,
    /// and DETAIL's print size with the model's facing. See
    /// `app/model_tab.rs`.
    Structure,
    Combine,
    SizeAndFacing,
    /// The Scene tab's: the unpainted material, out of LIGHTING, and the
    /// View menu's switches. See `app/scene_tab.rs`.
    UnpaintedMaterial,
    Display,
    /// The Tool tab's, while the mask is in hand (issue 270, piece 3a).
    /// See `app/tool_tab.rs`.
    Mask,
    /// The Tool tab's in Transform, while Part is in hand (issue 270,
    /// piece 3c): the tool's own controls, and the key a parting uses,
    /// which was PARTING KEYS on Print's Export tab. See
    /// `app/part_tool.rs`.
    Part,
    PartingKey,
    /// Paint's Tool tab (issue 270, piece 4): the touch buttons and the
    /// chosen touch's settings, out of PAINT IN HAND. See `app/paints.rs`.
    Touch,
    /// Paint's Layers tab: Pooling, Pooling reach and Sparkle, out of
    /// LAYERS, the Wash and Contrast touches and Preferences. See
    /// `app/pooling.rs`.
    Film,
    /// Paint's Layers tab: the varnish coat, out of COATS. See
    /// `app/coats.rs`.
    Varnish,
    /// Print's Export tab (issue 270, piece 5): the overhang view's two
    /// controls, out of FILES. See `app/overhang.rs`.
    Check,
    /// Print's Export tab: the printer's address and the slicer's folder,
    /// out of Preferences, with the File menu's two printer items as
    /// buttons. Not drawn in the browser. See `app/kept_settings.rs`.
    SlicerAndPrinter,
}

impl PanelSection {
    /// Every one, in the order they are declared: each one's place here is
    /// its index into what is open.
    pub const ALL: [PanelSection; 45] = [
        PanelSection::Bodies,
        PanelSection::Workbench,
        PanelSection::Place,
        PanelSection::Models,
        PanelSection::Size,
        PanelSection::Falloff,
        PanelSection::Effect,
        PanelSection::Tip,
        PanelSection::Stroke,
        PanelSection::Symmetry,
        PanelSection::Reshape,
        PanelSection::HollowAndExtract,
        PanelSection::Revolve,
        PanelSection::References,
        PanelSection::Pattern,
        PanelSection::Resolution,
        PanelSection::Filament,
        PanelSection::Lighting,
        PanelSection::Layers,
        PanelSection::Coats,
        PanelSection::Joins,
        PanelSection::SculptBrushes,
        PanelSection::LinesAndStamps,
        PanelSection::AddBakedIn,
        PanelSection::Yours,
        PanelSection::ShapesAndCables,
        PanelSection::BodyCopies,
        PanelSection::Maps,
        PanelSection::Rack,
        PanelSection::PaintInHand,
        PanelSection::Files,
        PanelSection::WithThePaint,
        PanelSection::Structure,
        PanelSection::Combine,
        PanelSection::SizeAndFacing,
        PanelSection::UnpaintedMaterial,
        PanelSection::Display,
        PanelSection::Mask,
        PanelSection::Part,
        PanelSection::PartingKey,
        PanelSection::Touch,
        PanelSection::Film,
        PanelSection::Varnish,
        PanelSection::Check,
        PanelSection::SlicerAndPrinter,
    ];

    pub fn title(self) -> &'static str {
        match self {
            PanelSection::Bodies => "BODIES",
            PanelSection::Workbench => "WORKBENCH",
            PanelSection::Place => "PLACE",
            PanelSection::Models => "MODELS",
            PanelSection::Size => "SIZE",
            PanelSection::Falloff => "FALLOFF",
            PanelSection::Effect => "EFFECT",
            PanelSection::Tip => "TIP",
            PanelSection::Stroke => "STROKE",
            PanelSection::Symmetry => "SYMMETRY",
            PanelSection::Reshape => "RESHAPE",
            PanelSection::HollowAndExtract => "HOLLOW AND EXTRACT",
            PanelSection::Revolve => "A REVOLVED PROFILE",
            PanelSection::References => "REFERENCES",
            PanelSection::Pattern => "PATTERN",
            PanelSection::Resolution => "RESOLUTION",
            PanelSection::Filament => "FILAMENTS",
            PanelSection::Lighting => "LIGHTING",
            PanelSection::Layers => "LAYERS",
            PanelSection::Coats => "COATS",
            PanelSection::Joins => "SOFT JOINS",
            PanelSection::SculptBrushes => "SCULPT",
            PanelSection::LinesAndStamps => "LINES AND STAMPS",
            PanelSection::AddBakedIn => "ADD BAKED IN",
            PanelSection::Yours => "YOURS",
            PanelSection::ShapesAndCables => "SHAPES AND CABLES",
            PanelSection::BodyCopies => "A COPY OF A BODY",
            PanelSection::Maps => "DISPLACEMENT MAPS",
            PanelSection::Rack => "RACK",
            PanelSection::PaintInHand => "PAINT IN HAND",
            PanelSection::Files => "FILES",
            PanelSection::WithThePaint => "WITH THE PAINT",
            PanelSection::Structure => "STRUCTURE",
            PanelSection::Combine => "COMBINE",
            PanelSection::SizeAndFacing => "SIZE AND FACING",
            PanelSection::UnpaintedMaterial => "UNPAINTED MATERIAL",
            PanelSection::Display => "DISPLAY",
            PanelSection::Mask => "MASK",
            PanelSection::Part => "PART",
            PanelSection::PartingKey => "PARTING KEY",
            PanelSection::Touch => "TOUCH",
            PanelSection::Film => "FILM",
            PanelSection::Varnish => "VARNISH",
            PanelSection::Check => "CHECK",
            PanelSection::SlicerAndPrinter => "SLICER AND PRINTER",
        }
    }

    /// Whether it starts open in `workspace`. The long ones start closed so
    /// every heading is visible without scrolling: the old DETAIL, whose
    /// advice line fell below the fold of a 1080 high window, FILAMENTS, read
    /// at the moment somebody exports, and FORM, which works on the whole
    /// body now and then and not stroke by stroke. COATS starts closed since
    /// every block of the dock folds (issue 270). The other blocks that had
    /// no heading that folds start open, so that a first launch looks as it
    /// did.
    ///
    /// Since the tabs Model and Scene (issue 270, piece 2) it is a
    /// workspace's, and a panel made from one that started shut starts
    /// shut: RESHAPE (FORM, DEFORM), HOLLOW AND EXTRACT (FORM, EXTRACT),
    /// RESOLUTION (DETAIL), and SIZE AND FACING (DETAIL) but in Print, where
    /// the size is what is read. STRUCTURE and COMBINE, BODIES' verbs, are
    /// open in Transform, where they were drawn open under the list, and
    /// shut elsewhere. UNPAINTED MATERIAL (out of LIGHTING) and DISPLAY (the
    /// View menu's switches) start shut.
    ///
    /// Since the Tool tab (issue 270, piece 3a) SIZE and FALLOFF, made from
    /// what BRUSH showed, start open, as BRUSH did, and so does MASK.
    /// EFFECT, made from *What it does*, starts shut as that did. TIP
    /// starts open: *Picture across the tip* was in the open BRUSH.
    ///
    /// Since piece 3b PLACE and MODELS, made from the open ADD, start open,
    /// and so does A REVOLVED PROFILE, which was the open REVOLVE.
    ///
    /// Since piece 3c PART and PARTING KEY start open: PARTING KEYS, which
    /// the second was, was open on Print's Export tab, and the first is the
    /// controls the bar has, which are always out.
    ///
    /// Since piece 4 TOUCH, out of the open PAINT IN HAND, and FILM, out of
    /// the open LAYERS, start open; VARNISH, out of the shut COATS, starts
    /// shut.
    ///
    /// Since piece 5 CHECK and SLICER AND PRINTER start open, and FILAMENT,
    /// renamed FILAMENTS, still starts shut.
    pub fn open_by_default(self, workspace: Workspace) -> bool {
        match self {
            PanelSection::Structure | PanelSection::Combine => workspace == Workspace::Transform,
            PanelSection::SizeAndFacing => workspace == Workspace::Print,
            PanelSection::Effect
            | PanelSection::Resolution
            | PanelSection::Filament
            | PanelSection::Reshape
            | PanelSection::HollowAndExtract
            | PanelSection::References
            | PanelSection::Lighting
            | PanelSection::UnpaintedMaterial
            | PanelSection::Display
            | PanelSection::Coats
            | PanelSection::Varnish => false,
            _ => true,
        }
    }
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
    ) -> Panel<'a> {
        // The SOLO badge goes beside the heading and not inside it: inside,
        // a press on the word would fold the section away, which is not
        // what a status indicator should do. See `ui::heading`.
        self.section_with(which, self.solo_badge(which), body)
    }

    /// [`Self::section`] with something of the caller's beside the heading,
    /// such as the name of the brush in hand.
    ///
    /// Every block of the dock is made here, which is how one of them is
    /// told from another.
    pub(super) fn section_with<'a>(
        &'a self,
        which: PanelSection,
        extra: Option<Element<'a, Message>>,
        body: impl FnOnce() -> Element<'a, Message>,
    ) -> Panel<'a> {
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
    ) -> Panel<'a> {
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
        Panel { which, open, listed: None, element }
    }

    /// [`Self::section`] whose body is a column of `controls`, which says
    /// how many it laid out (`Panel::listed`).
    pub(super) fn section_of<'a>(
        &'a self,
        which: PanelSection,
        spacing: f32,
        controls: impl FnOnce() -> Vec<Element<'a, Message>>,
    ) -> Panel<'a> {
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
