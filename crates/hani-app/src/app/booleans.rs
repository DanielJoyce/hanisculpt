// SPDX-License-Identifier: AGPL-3.0-only

//! Boolean groups in the bodies list and on the model.
//!
//! Asked for by the maintainer on 2026-11-28: groups that combine their
//! children by boolean operations, in an order that matters and is shown,
//! transformed as one and baked into one body. `docs/BOOLEANS.md` is the
//! design and `hani_core::combine` the fields.
//!
//! In the list:
//! - a folder row has a chip that makes it combine its children, or stop;
//!   while it combines the chip's tooltip spells the fold out with every
//!   bracket, as `((Body 1 − Hole) + Boss)`;
//! - each row inside a combining folder has a chip with its operation, the
//!   first one "Base", pressed in turn through add, cut and keep;
//! - a folder that combines has a second chip, for the soft joins of its
//!   rows: a number a row, first on the Model tab (Layers in Paint) while
//!   it is up;
//! - in COMBINE, on the Model tab of Sculpt, Transform and Print, three
//!   buttons make the body in hand and the one below it a combining
//!   folder, the body in hand added, cut or
//!   kept, and Bake collapses the folder the body in hand is in.
//!
//! On the model the folder's result is drawn in place of its operands, and
//! while the body in hand is inside it the rows that cut or keep are drawn
//! see-through, so that what does the cutting can be seen and sculpted.

use crate::ui::Spec;
use hani_core::NodeId;
use hani_core::combine::{BakeRefusal, BoolOp, BoolState, MOST_BLEND_HALVES};
use hani_core::paint::flatten::TooManyLayers;
use hani_core::paint::layers::MAX_LAYERS;
use iced::Element;
use iced::widget::{button, row, text};

use super::status::Status;
use super::{BodyInHand, Hani};
use crate::app::{DockTab, PanelSection};
use crate::message::Message;
use crate::ui::Field;
use crate::{icon, theme};

/// How far a row's join is rounded, in voxels. By halves, which is what the
/// engine keeps it in.
const SOFT_SPEC: Spec = Spec::whole(0.0..=MOST_BLEND_HALVES as f32 * 0.5).step(0.5, 1).unit(" vx");

/// `voxels` of rounding as the engine keeps it, held to what a join can have.
pub(super) fn in_halves(voxels: f32) -> u8 {
    (SOFT_SPEC.held(voxels) * 2.0).round() as u8
}

/// What the boolean controls ask for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BooleanMessage {
    /// A row's soft join, in voxels, as its slider moves.
    Soft(NodeId, f32),
    /// The slider let go: one undo entry for the whole drag.
    SoftDone,
    /// The soft joins of a combining folder's rows, brought into view in
    /// the Model tab (Layers in Paint), or put away.
    Joins(NodeId),
    /// A folder combines its children, or stops.
    Combine(NodeId),
    /// A row's operation, to the next one.
    Op(NodeId),
    /// The body in hand and the one below, made a combining folder, the
    /// body in hand joining it by this operation.
    WithBelow(BoolOp),
    /// The combining folder the body in hand is in, collapsed into one body.
    Bake,
}

/// What the soft join's slider was before its drag, for the one entry the
/// drag makes; and the folder whose rows' soft joins are up.
#[derive(Debug, Default)]
pub(super) struct SoftDrag {
    before: Option<(NodeId, BoolState)>,
    /// The combining folder whose chip asked for its rows' soft joins. See
    /// [`Hani::joins_block`].
    shown: Option<NodeId>,
}

impl SoftDrag {
    /// The joins shown, put away.
    pub(super) fn put_the_joins_away(&mut self) {
        self.shown = None;
    }
}

/// The field a row's soft join is typed in: the row's own, whatever place
/// the list has it in.
pub(super) fn soft_field(row: NodeId) -> Field {
    Field::of("boolean.soft", row.0.into())
}

/// How see-through a row that cuts or keeps is drawn: as the Others button
/// draws the rest. See `app/explode.rs`.
const GHOST: f32 = 0.7;

impl Hani {
    pub(super) fn boolean_changed(&mut self, message: BooleanMessage) {
        // A bake may take the body in hand into another.
        let in_hand = self.doc.active();
        let name = match message {
            BooleanMessage::Combine(folder) => {
                let verb = if self.doc.bool_state(folder).combines { "parted" } else { "combined" };
                format!("{verb} the rows of {}", self.name_of(folder))
            }
            BooleanMessage::Op(id) => format!("changed how {} joins", self.name_of(id)),
            BooleanMessage::WithBelow(_) => {
                format!("combined {} with the body below", self.active_body_name())
            }
            BooleanMessage::Bake => self
                .folder_in_hand()
                .map_or_else(String::new, |folder| format!("baked {}", self.name_of(folder))),
            BooleanMessage::Soft(..) | BooleanMessage::SoftDone | BooleanMessage::Joins(_) => {
                "changed a soft join".to_string()
            }
        };
        let changes = match message {
            BooleanMessage::Combine(folder) => {
                let state = self.doc.bool_state(folder);
                let on = !state.combines;
                let change = self.doc.set_bool_state(folder, BoolState { combines: on, ..state });
                self.status = match (&change, on) {
                    (None, _) => Status::refused("only a folder can combine its rows"),
                    (Some(_), true) => Status::told("the folder combines its rows, top to bottom"),
                    (Some(_), false) => Status::told("the folder is a plain folder again"),
                };
                change.into_iter().collect()
            }
            BooleanMessage::Op(id) => {
                let state = self.doc.bool_state(id);
                let op = state.op.next();
                let change = self.doc.set_bool_state(id, BoolState { op, ..state });
                if change.is_some() {
                    self.status = Status::told(format!(
                        "{}: {}",
                        self.name_of(id),
                        op.label().to_lowercase()
                    ));
                }
                change.into_iter().collect()
            }
            BooleanMessage::WithBelow(op) => self.combine_with_below(op),
            BooleanMessage::Joins(folder) => {
                // Pressed with them in view, they are put away. Pressed
                // with the dock on its other tab, they are brought into
                // view, which is what a press on the chip is for, and so is
                // their block when it was left shut (issue 270). They stand
                // first on the Model tab, which is Layers in Paint.
                let now = self.desk.now as usize;
                let joins = PanelSection::Joins as usize;
                let memory = &mut self.desk.memory[now];
                let in_view = self.soft_drag.shown == Some(folder)
                    && memory.tab == DockTab::Model
                    && self.expanded[joins];
                self.soft_drag.shown = (!in_view).then_some(folder);
                if !in_view {
                    memory.tab = DockTab::Model;
                    self.expanded[joins] = true;
                }
                Vec::new()
            }
            BooleanMessage::Soft(id, voxels) => {
                let state = self.doc.bool_state(id);
                let blend = in_halves(voxels);
                if let Some(hani_core::Change::Boolean { state: before, .. }) =
                    self.doc.set_bool_state(id, BoolState { blend, ..state })
                    && self.soft_drag.before.is_none()
                {
                    self.soft_drag.before = Some((id, before));
                }
                self.unsaved = true;
                self.remesh_dirty();
                Vec::new()
            }
            BooleanMessage::SoftDone => match self.soft_drag.before.take() {
                Some((id, before)) if self.doc.bool_state(id) != before => {
                    vec![hani_core::Change::Boolean { id, state: before }]
                }
                _ => Vec::new(),
            },
            BooleanMessage::Bake => self.bake_boolean(),
        };
        if changes.is_empty() {
            return;
        }
        self.commit(hani_core::Entry::new(changes), BodyInHand::Was(in_hand), name);
        self.remesh_dirty();
    }

    fn name_of(&self, id: NodeId) -> String {
        self.doc.node(id).map_or_else(String::new, |node| node.name.clone())
    }

    /// The body in hand and the body below it, in a new folder that
    /// combines: the one below the base, the one in hand joining it by `op`.
    fn combine_with_below(&mut self, op: BoolOp) -> Vec<hani_core::Change> {
        let source = self.doc.active();
        let hani_core::MergeTarget::Body(below) = self.doc.merge_target(source) else {
            self.status = Status::refused("nothing to combine with: the row below is not a body");
            return Vec::new();
        };
        if self.doc.node_count() >= hani_core::MAX_NODES {
            self.status =
                Status::refused("could not combine: the document holds as many rows as it can");
            return Vec::new();
        }
        let name = self.next_group_name();
        let Some((folder, mut changes)) = self.doc.group(below, name.clone()) else {
            self.status = Status::refused(format!(
                "could not combine: {} folders deep is as far as the panel goes",
                hani_core::MAX_DEPTH
            ));
            return Vec::new();
        };
        if let Some(moved) = self.doc.move_to_folder(source, Some(folder)) {
            changes.extend(moved);
        }
        changes.extend(
            self.doc
                .set_bool_state(folder, BoolState { combines: true, op: BoolOp::Add, blend: 0 }),
        );
        changes
            .extend(self.doc.set_bool_state(source, BoolState { combines: false, op, blend: 0 }));
        self.status = Status::told(format!(
            "{name}: {} {} {}",
            self.name_of(below),
            op.symbol(),
            self.name_of(source)
        ));
        changes
    }

    /// The combining folder nearest above the body in hand.
    fn folder_in_hand(&self) -> Option<NodeId> {
        self.doc.combining_ancestors(self.doc.active()).first().copied()
    }

    fn bake_boolean(&mut self) -> Vec<hani_core::Change> {
        let Some(folder) = self.folder_in_hand() else {
            self.status =
                Status::refused("nothing to bake: the body in hand is in no combining folder");
            return Vec::new();
        };
        self.bake_folder(folder)
    }

    /// Bake a combining folder, telling the renderer of the rows it took
    /// away; the changes, or none with the status saying why.
    pub(super) fn bake_folder(&mut self, folder: NodeId) -> Vec<hani_core::Change> {
        let name = self.name_of(folder);
        // Every row under the folder but the one that becomes the result
        // leaves the document, and the renderer has to be told, as a merge
        // tells it.
        let under: Vec<NodeId> = self
            .doc
            .subtree_of(folder)
            .map(|range| self.doc.nodes()[range].iter().map(|node| node.id).collect())
            .unwrap_or_default();
        match self.doc.bake_boolean(folder) {
            Ok(changes) => {
                let gone: Vec<NodeId> =
                    under.into_iter().filter(|id| self.doc.node(*id).is_none()).collect();
                self.let_go_of(gone);
                self.status = Status::told(format!("baked {name} into one body"));
                changes
            }
            Err(BakeRefusal::Hidden) => {
                self.status = Status::refused(format!(
                    "not baked: a row in {name} is hidden; show it or delete it"
                ));
                Vec::new()
            }
            Err(BakeRefusal::Layers(TooManyLayers(needed))) => {
                self.status = Status::refused(format!(
                    "not baked: a body of {name} may need {needed} layers of paint, more than \
                     {MAX_LAYERS}; flatten its layers or merge some first"
                ));
                Vec::new()
            }
            Err(BakeRefusal::Empty | BakeRefusal::NotBoolean) => {
                self.status =
                    Status::refused(format!("not baked: {name} holds nothing to combine"));
                Vec::new()
            }
        }
    }

    /// The chip a row of the list carries: on a folder, whether it
    /// combines; on a row inside a combining folder, its operation.
    pub(super) fn boolean_chip(&self, node: &hani_core::Node) -> Option<Element<'_, Message>> {
        let chip = |label: String, lit: bool, message: BooleanMessage, tip: String| {
            crate::ui::tip(
                button(text(label).size(theme::LABEL_SIZE))
                    .padding(iced::Padding { top: 0.0, bottom: 0.0, left: 4.0, right: 4.0 })
                    .style(if lit { theme::tool_button_active } else { theme::section_heading })
                    .on_press(Message::Boolean(message)),
                tip,
            )
        };
        if !node.is_body() {
            let combines = self.doc.combines(node.id);
            let tip = match self.doc.boolean_formula(node.id) {
                Some(formula) => format!("Combines, top to bottom: {formula}"),
                None => "Combine the rows in this folder, top to bottom".to_string(),
            };
            let combine =
                chip("\u{222a}".to_string(), combines, BooleanMessage::Combine(node.id), tip);
            // The soft joins of its rows, where it has a row that joins.
            // On the folder, and not under the list for the row in hand:
            // see `Hani::joins_block`.
            if !combines || self.doc.operands(node.id).len() < 2 {
                return Some(combine);
            }
            let up = self.joins_shown() == Some(node.id);
            let joins = crate::ui::icon_button(
                icon::IconName::Fillet,
                "The soft joins of this folder's rows",
            )
            .drawing(crate::ui::Drawing::Inline)
            .fitted(iced::Padding { top: 1.0, bottom: 1.0, left: 3.0, right: 3.0 })
            .quiet()
            .lit(up)
            // As it was drawn: a quiet button's own ink is dimmer.
            .ink(if up { theme::TEXT } else { theme::TEXT_DIM })
            .on_press(Message::Boolean(BooleanMessage::Joins(node.id)));
            return Some(row![combine, joins].spacing(2).align_y(iced::Alignment::Center).into());
        }
        let parent = self.doc.combining_parent(node.id)?;
        let first = self.doc.operands(parent).first().map(|(id, _)| *id) == Some(node.id);
        if first {
            return Some(crate::ui::tip(
                text("Base").size(theme::LABEL_SIZE).color(theme::TEXT_MUTE),
                "The first row: what the rows under it add to, cut or keep",
            ));
        }
        let op = self.doc.bool_state(node.id).op;
        let tip = match op {
            BoolOp::Add => "Added to the rows above; press for cut",
            BoolOp::Cut => "Cut from the rows above; press for keep",
            BoolOp::Keep => "Keeps only what the rows above share with it; press for add",
        };
        Some(chip(
            op.symbol().to_string(),
            op != BoolOp::Add,
            BooleanMessage::Op(node.id),
            tip.to_string(),
        ))
    }

    /// The boolean verbs, under the list in Transform.
    pub(super) fn boolean_verbs(&self) -> Element<'_, Message> {
        let verb = |label: &'static str, tip: &'static str, message: BooleanMessage| {
            crate::ui::tip(
                button(text(label).size(theme::LABEL_SIZE))
                    .padding(theme::PAD_BUTTON)
                    .style(theme::tool_button)
                    .on_press(Message::Boolean(message)),
                tip,
            )
        };
        let mut verbs = row![
            verb(
                "+",
                "Add this body to the body below, in a folder that combines them",
                BooleanMessage::WithBelow(BoolOp::Add)
            ),
            verb(
                "\u{2212}",
                "Cut this body from the body below, in a folder that combines them",
                BooleanMessage::WithBelow(BoolOp::Cut)
            ),
            verb(
                "\u{2229}",
                "Keep where this body and the body below meet, in a folder that combines them",
                BooleanMessage::WithBelow(BoolOp::Keep)
            ),
        ]
        .spacing(theme::S2);
        if self.folder_in_hand().is_some() {
            verbs = verbs.push(verb(
                "Bake",
                "Collapse the combining folder this body is in into one body",
                BooleanMessage::Bake,
            ));
        }
        // One line, whatever is in hand. The soft join of the body in hand
        // was a second line here, under the verbs, wherever that body
        // joined a combining folder and was not its base: so the foot of
        // the dock was a line taller for one row than for the next, and
        // the list above it moved up and down under the pointer with each
        // row chosen. Found by the maintainer on 2026-11-28. The soft
        // joins are on the folder's chip now: `Hani::joins_block`.
        verbs.into()
    }

    /// The combining folder whose rows' soft joins are up, while it still
    /// combines.
    pub(super) fn joins_shown(&self) -> Option<NodeId> {
        self.soft_drag.shown.filter(|folder| self.doc.combines(*folder))
    }

    /// The soft joins of the rows of the folder whose chip asked for them:
    /// a number a row that joins, under the row's name. First on the Model
    /// tab of every mode while it is up (`app/model_tab.rs`), which
    /// scrolls and is over the list, so that nothing it does moves the
    /// list. The maintainer, of the line it replaces: "I think it needs a
    /// scrollpane and some other way to handle that setting, maybe a icon
    /// on the group?"
    ///
    /// Its heading folds (issue 270), with the folder's name beside it.
    pub(super) fn joins_block(&self) -> Option<super::folds::Panel<'_>> {
        let folder = self.joins_shown()?;
        let name = text(self.name_of(folder)).size(theme::LABEL_SIZE).color(theme::TEXT_DIM);
        Some(
            self.section_with(PanelSection::Joins, Some(name.into()), move || {
                self.soft_joins(folder)
            }),
        )
    }

    /// A number for each row of `folder` that joins: how soft.
    fn soft_joins(&self, folder: NodeId) -> Element<'_, Message> {
        let mut block = iced::widget::column![].spacing(theme::S2);
        // Every row but the base, which joins nothing.
        for (id, _) in self.doc.operands(folder).into_iter().skip(1) {
            let soft = self.doc.bool_state(id).blend_voxels();
            block = block.push(
                crate::ui::number(
                    &self.drafts,
                    soft_field(id),
                    self.name_of(id),
                    soft,
                    SOFT_SPEC,
                    move |voxels| Message::Boolean(BooleanMessage::Soft(id, voxels)),
                )
                .on_release(Message::Boolean(BooleanMessage::SoftDone))
                .tip("How far the join to the rows above is rounded, in voxels; shapes nearer than this are drawn together"),
            );
        }
        block.into()
    }

    /// The rows the renderer must not draw because a combining folder's
    /// result stands for them, and the results of folders that are not
    /// shown. Added to the hidden list by `publish_visibility`.
    pub(super) fn hide_boolean_rows(&mut self) {
        let ghosts = self.boolean_ghosts();
        for (node, shown) in self.doc.nodes().iter().zip(&self.shown) {
            if !node.is_body() {
                if self.doc.combines(node.id) && !shown {
                    self.hidden_bodies.push(node.id);
                }
                continue;
            }
            if *shown
                && self.doc.inside_boolean(node.id)
                && !ghosts.iter().any(|(ghost, _)| *ghost == node.id)
            {
                self.hidden_bodies.push(node.id);
            }
        }
    }

    /// The rows drawn see-through: those that cut or keep in the combining
    /// folder the body in hand is in, and the body in hand itself when it
    /// is one of them.
    fn boolean_ghosts(&self) -> Vec<(NodeId, BoolOp)> {
        let Some(folder) = self.folder_in_hand() else {
            return Vec::new();
        };
        self.doc
            .operands(folder)
            .into_iter()
            .skip(1)
            .filter(|(id, op)| {
                *op != BoolOp::Add && self.doc.node(*id).is_some_and(|node| node.is_body())
            })
            .collect()
    }

    /// Add the ghosts to what the spread draws. Called by `publish_spread`.
    pub(super) fn add_boolean_ghosts(&mut self) {
        for (id, op) in self.boolean_ghosts() {
            // Tinted by what the row does. See `hani_gpu::tint`.
            let tint = if op == BoolOp::Cut { hani_gpu::tint::CUT } else { hani_gpu::tint::KEEP };
            let w = hani_gpu::tint::screened_and_tinted(GHOST, tint);
            if let Some(drawn) = self.explode.drawn.iter_mut().find(|(drawn, _)| *drawn == id) {
                drawn.1.w = w;
            } else {
                self.explode.drawn.push((id, glam::Vec4::new(0.0, 0.0, 0.0, w)));
            }
        }
    }

    /// Build the results again when the arrangement changed without any
    /// brick changing: a chip pressed, a row moved, an eye closed, an undo.
    /// Called on every message, from `publish_visibility`; nothing to do
    /// costs one hash of the rows.
    pub(super) fn refresh_booleans(&mut self) {
        if self.doc.booleans_stale() {
            self.remesh_dirty();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{
        FieldMessage, OutlinerMessage, TitleBarMessage, WorkbenchMessage, Workspace,
        WorkspaceMessage,
    };

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    /// The first body and a cube added below it, the first in hand.
    fn two() -> (Hani, NodeId, NodeId) {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(
            &mut app,
            Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
        );
        let cube = app.doc.active();
        let first = app.doc.nodes()[0].id;
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(first)));
        (app, first, cube)
    }

    /// Cut from the body below: a folder that combines, the one below the
    /// base and the one in hand cutting; each chip press turns the
    /// operation on; one undo puts the rows back as they were.
    #[test]
    fn a_body_is_cut_from_the_one_below_and_the_cut_is_undone() {
        let (mut app, first, cube) = two();
        update(&mut app, Message::Boolean(BooleanMessage::WithBelow(BoolOp::Cut)));
        let folder = app.doc.nodes()[0].id;
        assert!(app.doc.combines(folder));
        let order: Vec<NodeId> = app.doc.children_of(folder);
        assert_eq!(order, [cube, first], "the one below is the base");
        assert_eq!(app.doc.bool_state(first).op, BoolOp::Cut);
        update(&mut app, Message::Boolean(BooleanMessage::Op(first)));
        assert_eq!(app.doc.bool_state(first).op, BoolOp::Keep);
        update(&mut app, Message::Undo);
        assert_eq!(app.doc.bool_state(first).op, BoolOp::Cut);
        update(&mut app, Message::Undo);
        let rows: Vec<NodeId> = app.doc.nodes().iter().map(|node| node.id).collect();
        assert_eq!(rows, [first, cube], "the folder is gone and the order is back");
        assert!(!app.doc.combines(folder));
    }

    /// The base is drawn through the folder's result and not on its own;
    /// the row that cuts, in hand, is drawn see-through.
    #[test]
    fn operands_are_drawn_through_the_result_and_a_cutter_as_a_ghost() {
        let (mut app, first, cube) = two();
        update(&mut app, Message::Boolean(BooleanMessage::WithBelow(BoolOp::Cut)));
        let folder = app.doc.nodes()[0].id;
        assert!(app.doc.boolean_result(folder).is_some_and(|result| result.brick_count() > 0));
        assert!(app.hidden_bodies.contains(&cube), "the base is drawn as well as the result");
        assert!(!app.hidden_bodies.contains(&first), "the cutter in hand is not drawn");
        assert!(
            app.explode.drawn.iter().any(|(id, at)| *id == first && at.w > 0.0),
            "the cutter is not see-through"
        );
        let drawn = app.explode.drawn.iter().find(|(id, _)| *id == first).expect("drawn");
        let (share, tint) = hani_gpu::tint::untinted(drawn.1.w);
        assert_eq!(tint, hani_gpu::tint::CUT, "the cutter is not tinted as one");
        assert!((share - GHOST).abs() < 1.0e-6, "the tint changed how much is screened");
        // With the cube in hand the cutter is still drawn see-through.
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(cube)));
        assert!(app.explode.drawn.iter().any(|(id, _)| *id == first));
        // Hidden, the folder's result is not drawn. (The eye refuses to
        // hide the last bodies shown, so it is closed here directly.)
        let mut meta = app.doc.meta(folder).expect("the folder");
        meta.visible = false;
        app.doc.set_meta(&meta);
        app.publish_visibility();
        assert!(app.hidden_bodies.contains(&folder));
    }

    /// A soft join stepped on the workbench and the window closed with its
    /// release owed: the drag ends on the piece. Before, the close paid it
    /// onto the model, as a step of the model's body that has the piece's
    /// id: an entry nobody made, on a saved sculpt that was then asked
    /// about (the review of pull request 495, H1).
    #[test]
    fn a_soft_join_owed_on_the_bench_does_not_cross() {
        use crate::app::workbench::Piece;
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        app.unsaved = false;
        let entries = app.history.stats().undo_entries;
        let model = app.doc.nodes()[0].id;
        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        update(
            &mut app,
            Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
        );
        let first = app.doc.nodes()[0].id;
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(first)));
        update(&mut app, Message::Boolean(BooleanMessage::WithBelow(BoolOp::Cut)));
        // What the soft join's slider sends for a step (`ui.rs`).
        update(
            &mut app,
            Message::Field(FieldMessage::Set(
                soft_field(first),
                Box::new(Message::Boolean(BooleanMessage::Soft(first, 2.0))),
                crate::ui::Release::Owed(Box::new(Message::Boolean(BooleanMessage::SoftDone))),
            )),
        );
        update(
            &mut app,
            Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())),
        );
        assert!(!app.on_the_bench());
        assert_eq!(app.history.stats().undo_entries, entries, "an entry crossed");
        assert!(!app.unsaved, "the close marked a saved sculpt unsaved");
        assert_eq!(app.confirm, None, "the close asked about a saved sculpt");
        assert_eq!(app.doc.bool_state(model), BoolState::default());
    }

    /// The soft join's slider sets the body in hand's join, and a drag of it
    /// is one undo entry.
    #[test]
    fn the_soft_join_is_set_by_its_slider_in_one_entry() {
        let (mut app, first, _) = two();
        update(&mut app, Message::Boolean(BooleanMessage::WithBelow(BoolOp::Cut)));
        let entries = app.history.stats().undo_entries;
        update(&mut app, Message::Boolean(BooleanMessage::Soft(first, 1.0)));
        update(&mut app, Message::Boolean(BooleanMessage::Soft(first, 2.5)));
        update(&mut app, Message::Boolean(BooleanMessage::SoftDone));
        assert_eq!(app.doc.bool_state(first).blend, 5);
        assert_eq!(app.history.stats().undo_entries, entries + 1, "not one entry for the drag");
        update(&mut app, Message::Undo);
        assert_eq!(app.doc.bool_state(first).blend, 0);
        assert_eq!(app.doc.bool_state(first).op, BoolOp::Cut, "the undo took the cut as well");
    }

    /// The soft joins are asked for on the folder's chip, and choosing a row
    /// neither brings them up nor puts them away. Found by the maintainer
    /// on 2026-11-28: with the soft join of the body in hand a line under
    /// the list, shown for a row that joins and not for the base, the list
    /// "jumps up and down" as rows of a combining folder are chosen.
    #[test]
    fn the_soft_joins_are_on_the_folders_chip_and_not_on_what_is_in_hand() {
        let (mut app, first, cube) = two();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        update(&mut app, Message::Boolean(BooleanMessage::WithBelow(BoolOp::Cut)));
        let folder = app.doc.nodes()[0].id;
        let tab = |app: &Hani| app.desk.memory[app.desk.now as usize].tab;

        // Nothing is up, whichever row is in hand: the base, the row that
        // cuts, the folder's own.
        update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Pick)));
        for row in [cube, first, cube, first] {
            update(&mut app, Message::Outliner(OutlinerMessage::Selected(row)));
            assert!(app.joins_block().is_none(), "choosing a row brought the soft joins up");
            assert_eq!(tab(&app), DockTab::Pick, "choosing a row changed the dock's tab");
            drop(app.view());
        }

        // The chip brings them up, on the Model tab, and choosing a row
        // leaves them up.
        update(&mut app, Message::Boolean(BooleanMessage::Joins(folder)));
        assert_eq!(app.joins_shown(), Some(folder));
        assert_eq!(tab(&app), DockTab::Model);
        for row in [cube, first, cube] {
            update(&mut app, Message::Outliner(OutlinerMessage::Selected(row)));
            assert!(app.joins_block().is_some(), "choosing a row put the soft joins away");
            drop(app.view());
        }

        // A row's join is set there whatever is in hand: the base is, here.
        assert_eq!(app.doc.active(), cube);
        update(&mut app, Message::Boolean(BooleanMessage::Soft(first, 1.5)));
        update(&mut app, Message::Boolean(BooleanMessage::SoftDone));
        assert_eq!(app.doc.bool_state(first).blend, 3);
        assert_eq!(app.doc.bool_state(cube).blend, 0, "the base took the join");
        assert_eq!(app.doc.active(), cube, "setting a join changed what is in hand");

        // With the dock on its other tab the chip brings them back into
        // view; pressed with them in view it puts them away.
        update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Pick)));
        update(&mut app, Message::Boolean(BooleanMessage::Joins(folder)));
        assert_eq!((app.joins_shown(), tab(&app)), (Some(folder), DockTab::Model));
        update(&mut app, Message::Boolean(BooleanMessage::Joins(folder)));
        assert_eq!(app.joins_shown(), None);
        assert!(app.joins_block().is_none());

        // A folder that stops combining has no joins to show.
        update(&mut app, Message::Boolean(BooleanMessage::Joins(folder)));
        update(&mut app, Message::Boolean(BooleanMessage::Combine(folder)));
        assert_eq!(app.joins_shown(), None);
        drop(app.view());
    }

    /// Brought up, the soft joins are brought into view: the dock's pane
    /// is sent to its head, where they are. Put away, nothing is asked of
    /// the pane.
    ///
    /// Seen on a screen on 2026-11-30: the dock's tabs are one pane that
    /// scrolls, so the Inspector (now the Model tab) came forward as far
    /// down as the brushes had been scrolled, and the chip's SOFT JOINS,
    /// first on it, was above the pane's top. No test lays the interface out,
    /// so what is held here is that the request to scroll is made.
    #[test]
    fn the_soft_joins_come_up_in_view() {
        let (mut app, _first, _cube) = two();
        update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Transform)));
        update(&mut app, Message::Boolean(BooleanMessage::WithBelow(BoolOp::Cut)));
        let folder = app.doc.nodes()[0].id;
        let asked =
            |app: &mut Hani, message: BooleanMessage| app.update(Message::Boolean(message)).units();
        update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Pick)));
        assert_eq!(asked(&mut app, BooleanMessage::Joins(folder)), 1, "brought up out of view");
        assert_eq!(app.joins_shown(), Some(folder));
        assert_eq!(asked(&mut app, BooleanMessage::Joins(folder)), 0, "put away");
        assert_eq!(app.joins_shown(), None);
        // From the Model tab itself, scrolled wherever it is.
        assert_eq!(asked(&mut app, BooleanMessage::Joins(folder)), 1);
        // And nothing else of the folder's moves the pane.
        assert_eq!(asked(&mut app, BooleanMessage::Soft(folder, 1.0)), 0);
        assert_eq!(asked(&mut app, BooleanMessage::SoftDone), 0);
    }

    /// Baked: one body under the folder's name; one undo brings the folder
    /// and both rows back.
    #[test]
    fn a_bake_leaves_one_body_and_is_undone() {
        let (mut app, first, cube) = two();
        update(&mut app, Message::Boolean(BooleanMessage::WithBelow(BoolOp::Cut)));
        let folder = app.doc.nodes()[0].id;
        let name = app.doc.node(folder).expect("folder").name.clone();
        update(&mut app, Message::Boolean(BooleanMessage::Bake));
        assert_eq!(app.doc.node_count(), 1);
        assert_eq!(app.doc.nodes()[0].name, name);
        assert_eq!(app.doc.nodes()[0].id, cube, "the base holds the result");
        update(&mut app, Message::Undo);
        let rows: Vec<NodeId> = app.doc.nodes().iter().map(|node| node.id).collect();
        assert_eq!(rows, [folder, cube, first]);
        assert!(app.doc.combines(folder));
    }
}
