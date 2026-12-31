// SPDX-License-Identifier: AGPL-3.0-only

//! The mask's shapes (stage K3 of `docs/SKETCH.md`, issue 388): a Line, a
//! Polyline, a Curve or a Freehand loop that masks its side or its inside.
//!
//! With the mask in hand the bar has a strip, Brush and the four shapes.
//! Brush is the mask as it always was. A shape is the cut's sketch: the
//! same state machine, layer, keys and Edit (`app/sketching.rs`), begun as
//! `CutDrag::Mask` and offered every shape (`sketch::MASK`). Its region is
//! built as the cut's is (`apply_sketch` in `app/cutting.rs`), mirror twins
//! included, and is then laid onto the mask of every drawn body by
//! `Volume::lay_mask_region`: added; taken away with Ctrl, Alt or the
//! pen's eraser; or softened with Shift or the pen's Smooth, as the brush
//! reads them. Its edge fades by *Feather* on the bar, kept as
//! `settings::MASK_FEATHER`, which starts at the two voxels a cut's mask
//! under Ctrl has (issue 407). One apply is one undo entry, of the bricks of
//! mask it changed, and the mask stays in hand.
//!
//! Brush has a Through of its own (issue 695): on, as it always was, a stamp
//! masks both sides of a thin part, and off only the side it is pressed on
//! (`hani_core::mask_stroke::MaskReach`). A stroke has the one it was pressed
//! with. Kept as `settings::MASK_THROUGH`; a shape's Through is another
//! choice, how deep a closed one goes, and has its own.
//!
//! Where the mask's keys meet the sketch's, the mask's win: Shift softens,
//! so the mask's Line is not held to steps of 15 degrees as the cut's is.
//! Ctrl unmasks, where with the cut it masks.

use crate::ui::Spec;
use hani_core::mask_stroke::MaskReach;
use hani_core::volume::RegionOp;
use hani_core::{Change, Entry, MaskOp, NodeId};
use iced::Element;
use iced::Length;
use iced::widget::container;

use super::cutting::Depth;
use super::shift_smooths::Begun;
use super::sketching::{STRIP_WIDTH, bar_toggle, shape_tip};
use super::status::Status;
use super::takes::Greyable;
use super::{BodyInHand, Hani, Tool};
use crate::app::SketchMessage;
use crate::message::Message;
use crate::settings::{Described, MASK_FEATHER, MASK_THROUGH};
use crate::sketch::Shape;

/// What the feather can be: its setting's range, by halves of a voxel, since
/// it is voxels that show it.
fn feather_spec() -> Spec {
    Spec::whole(MASK_FEATHER.range().clone()).step(0.5, 1).unit(" voxels")
}

/// How wide the mask's strip is on the bar: Brush besides the cut's four.
const MASK_STRIP_WIDTH: f32 = STRIP_WIDTH * 5.0 / 4.0;

impl Hani {
    /// Whether the mask in hand draws a shape rather than brushing.
    pub(super) fn mask_sketches(&self) -> bool {
        self.tool == Tool::Mask && self.sketch_settings().mask_shape.is_some()
    }

    /// Whether the mask's Through can be pressed: greyed for a Line and
    /// with Flip on, as the cut's is (`through_is_live`).
    pub(super) fn mask_through_is_live(&self) -> bool {
        self.sketch_settings().mask_shape != Some(Shape::Line) && !self.sketch.mask_flip
    }

    /// How far a stroke of the mask's brush begun now goes into the model.
    pub(super) fn mask_reach(&self) -> MaskReach {
        if self.settings.get(&MASK_THROUGH) { MaskReach::Through } else { MaskReach::OneSide }
    }

    /// What the mask's shape does, read as the brush reads its modifiers
    /// ([`Begun::mask_op`]), as the Apply was `begun` (`Hani::sketch_event`).
    pub(super) fn mask_sketch_op(begun: Begun) -> RegionOp {
        match begun.mask_op() {
            MaskOp::Raise => RegionOp::Add,
            MaskOp::Lower => RegionOp::Erase,
            MaskOp::Blur => RegionOp::Soften,
        }
    }

    /// The mask's sketch applied: `cutters` (the one drawn and its twins)
    /// laid onto the mask of every drawn body by `op`, as one undo entry.
    ///
    /// `region` names what was drawn ("inside the Curve"), and is `None`
    /// for a Line. `depth`, `mirrored` and `name` are for the status line.
    pub(super) fn mask_sketch_applied(
        &mut self,
        op: RegionOp,
        cutters: &[hani_core::Cutter],
        region: Option<&str>,
        depth: Depth,
        mirrored: &str,
        name: &str,
    ) {
        let feather_mm = self.settings.get(&MASK_FEATHER) * self.doc.voxel_size();
        let drawn = self.drawn_nodes();
        let bodies: Vec<NodeId> = self
            .doc
            .nodes()
            .iter()
            .enumerate()
            .filter(|(index, _)| drawn.get(*index).copied().unwrap_or(false))
            .map(|(_, node)| node.id)
            .collect();
        let mut changes = Vec::new();
        let mut reached = 0usize;
        let mut only: Option<NodeId> = None;
        for body in bodies {
            let Some(volume) = self.doc.volume_mut(body) else {
                continue;
            };
            let laid = volume.cutters_mask(cutters, feather_mm);
            if laid.is_free() {
                continue;
            }
            reached += 1;
            let Some(edit) = volume.lay_mask_region(&laid, op) else {
                continue;
            };
            changes.push(Change::Bricks { body, edit });
            self.thumbs.geometry_changed(body);
            only = (changes.len() == 1).then_some(body);
        }

        let where_ = region.map_or_else(|| format!("beside the {name}"), str::to_string);
        if changes.is_empty() {
            self.status = match (reached, op) {
                (0, _) => Status::refused("the mask gesture missed the model"),
                (_, RegionOp::Add) => Status::told(format!("already masked {where_}")),
                (_, RegionOp::Erase) => Status::refused(format!("nothing to unmask {where_}")),
                (_, RegionOp::Soften) => {
                    Status::refused(format!("no edge of the mask to soften {where_}"))
                }
            };
            return;
        }
        let touched = changes.len();
        self.remesh_dirty();
        let verb = match op {
            RegionOp::Add => "masked",
            RegionOp::Erase => "unmasked",
            RegionOp::Soften => "softened the mask",
        };
        let on = match only {
            Some(body) => self.body_name(body),
            None => format!("{touched} bodies"),
        };
        // An open line always goes through and has no depth to give, so
        // only a closed shape says how deep.
        let how_deep = if region.is_some() { depth.words() } else { String::new() };
        self.commit(Entry::new(changes), BodyInHand::Stays, format!("{verb} {where_} on {on}"));
        self.status = Status::told(format!("{verb} {where_} on {on}{mirrored}{how_deep}"));
    }

    /// The mask's controls on the bar: the strip, with Brush chosen its
    /// Through, and with a shape its Edit, Flip, Through and Feather.
    pub(super) fn mask_sketch_bar(&self) -> Vec<Element<'_, Message>> {
        let settings = self.sketch_settings();
        let mut controls: Vec<Element<'_, Message>> = vec![
            container(crate::ui::segmented_tips(
                std::iter::once((None, "Brush", "Paint the mask with the brush")).chain(
                    Shape::ALL.map(|shape| (Some(shape), shape.name(), mask_shape_tip(shape))),
                ),
                settings.mask_shape,
                |shape| Message::Sketch(SketchMessage::MaskShape(shape)),
            ))
            .width(Length::Fixed(MASK_STRIP_WIDTH))
            .into(),
        ];
        if settings.mask_shape.is_none() {
            let through = self.settings.get(&MASK_THROUGH);
            controls.push(bar_toggle(
                "Through",
                through,
                Message::Sketch(SketchMessage::MaskBrushThrough(!through)),
                "Mask both sides of a thin part. Off: only the side the brush is on",
                None,
            ));
            return controls;
        }
        controls.push(bar_toggle(
            "Edit",
            settings.mask_edit,
            Message::Sketch(SketchMessage::MaskEdit(!settings.mask_edit)),
            "Keep the finished line up to move its points before it masks",
            None,
        ));
        let flip = self.sketch.mask_flip;
        controls.push(bar_toggle(
            "Flip",
            flip,
            Message::Sketch(SketchMessage::MaskFlip(!flip)),
            "Mask the other side of the line",
            None,
        ));
        controls.push(bar_toggle(
            "Through",
            settings.mask_through,
            Message::Sketch(SketchMessage::MaskThrough(!settings.mask_through)),
            "A closed shape masks all the way through, not only to behind what it circles",
            self.greyed_why(!self.mask_through_is_live(), Greyable::Through),
        ));
        let feather = self.settings.get(&MASK_FEATHER);
        controls.push(
            crate::ui::number(
                &self.drafts,
                MASK_FEATHER.key(),
                "Feather",
                feather,
                feather_spec(),
                |voxels| Message::Sketch(SketchMessage::MaskFeather(voxels)),
            )
            .on_release(Message::Sketch(SketchMessage::MaskFeatherKept))
            .tip("How far the mask fades, either side of the line")
            .inline()
            .into(),
        );
        controls
    }
}

/// What a shape on the mask's strip is, for its tip: the cut's, but for
/// the Line, whose tip says what goes.
fn mask_shape_tip(shape: Shape) -> &'static str {
    match shape {
        Shape::Line => {
            "A straight line from the press to the release; what is left of it is masked"
        }
        other => shape_tip(other),
    }
}
