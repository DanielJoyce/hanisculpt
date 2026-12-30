// SPDX-License-Identifier: AGPL-3.0-only

//! PLACE and MODELS (issue 270, piece 3b): what was ADD on the Tool tab,
//! split by job, and drawn only while a part is in hand.
//!
//! ADD held the controls of two jobs. Each has one home now:
//!
//! - **PLACE**, how the part in hand goes on: Save, Save as new and Revert
//!   (`app/keeping.rs`), first as they were in ADD; which way up it goes on
//!   and the surface it goes into (`app/insert_turn.rs`), while it has a
//!   picture; *Soft join* and *Held off*, built by [`Hani::placing_numbers`],
//!   the function that built them on the bar over the view, where they are
//!   no longer; for a cable, where it starts and where it ends; for a hung
//!   cable, its sag. For a map, which has no join and nothing to hold off,
//!   the keeping row alone, as ADD had.
//! - **MODELS**, the models of the insert brush in hand (`app/insert_brushes.rs`):
//!   the row to choose one from, and for one of the user's own, *Add body*,
//!   *Add file…*, *Remove* and the name of the one in hand. Drawn while the
//!   part in hand is one of an insert brush's (`InsertState::group_in_hand`),
//!   as that block was inside ADD.
//!
//! Both are drawn in Transform while Place is in hand, and in Sculpt while
//! a shape to bake in is the brush in hand: [`Hani::holding_a_part`], the
//! rule ADD was drawn by in Sculpt. Neither is drawn with nothing in hand,
//! so the gizmo has no empty panel over it.

use iced::Element;
use iced::widget::{button, column, row, text};

use hani_core::solid::End;

use super::adding::{Insert, LIFT_RANGE, MOST_BLEND, SAG_RANGE, SOFT_JOIN_TIP};
use super::folds::Panel;
use super::{Hani, Tool};
use crate::message::{AddMessage, Message, PanelSection};
use crate::theme;

impl Hani {
    /// Whether a part is in hand over the brush, to be set down by the next
    /// drag: a shape, a cable, a map, a body's copy or a model. In Sculpt
    /// the rail stays on Brush with it; in Transform it is Place
    /// (`Hani::rail_lit`). The mask or the cut taken up over it leaves it
    /// held and is not this.
    pub(super) fn holding_a_part(&self) -> bool {
        self.inserting() && self.tool == Tool::Sculpt
    }

    /// Whether a cable is in hand on Transform's Place: as thick as the
    /// brush's radius (`Hani::cable_point`), which Place's bar and the Space
    /// card show live there (`Hani::takes`).
    pub(super) fn placing_a_cable(&self) -> bool {
        self.rail_lit() == crate::message::Rail::Place
            && self.inserts.what.is_some_and(Insert::is_cable)
    }

    /// PLACE, and MODELS while the part is an insert brush's: on the Tool
    /// tab while a part is in hand, and nothing otherwise.
    pub(super) fn place_panels(&self) -> Vec<Panel<'_>> {
        if !self.holding_a_part() {
            return Vec::new();
        }
        let mut panels = Vec::new();
        // The keeping row is always up for a part, so PLACE always has it,
        // and a map has it alone.
        panels.push(self.section_of(PanelSection::Place, theme::S1, || self.place_controls()));
        if self.inserts.group_in_hand().is_some() {
            panels.push(self.section(PanelSection::Models, || {
                self.models_block().unwrap_or_else(|| column![].into())
            }));
        }
        panels
    }

    /// What PLACE lays out, in order. Empty with nothing in hand.
    pub(super) fn place_controls(&self) -> Vec<Element<'_, Message>> {
        let changed = |message: AddMessage| Message::Add(message);
        let reading =
            |label: &'static str| text(label).size(theme::LABEL_SIZE).color(theme::TEXT_DIM);
        let state = &self.inserts;
        let mut controls = Vec::new();
        let Some(what) = state.what else {
            return controls;
        };
        // Save, Save as new and Revert, the first and last pressable while
        // it has changed. See `app/keeping.rs`.
        controls.extend(self.keeping_bar());
        // Baked in or a body of its own is the workspace's to say, not a
        // toggle. See `app/workspace.rs`. A map has no join to soften and
        // nothing to be held off by: it meets the surface where its
        // displacement comes to nothing.
        if matches!(what, Insert::Map(_)) {
            return controls;
        }
        // Which way up it goes on, and the surface it goes into. See
        // `app/insert_turn.rs`.
        controls.extend(self.turn_block());
        controls.extend(self.placing_numbers());
        if what.is_cable() {
            let ends = |live: End, chosen: fn(End) -> AddMessage| {
                End::ALL.into_iter().fold(row![].spacing(theme::S1), |assembled, end| {
                    assembled.push(crate::ui::tip(
                        button(
                            text(end.label())
                                .size(theme::LABEL_SIZE)
                                .width(iced::Length::Fill)
                                .center(),
                        )
                        .width(iced::Length::Fill)
                        .padding(theme::PAD_CHOICE)
                        .style(if end == live {
                            theme::tool_button_active
                        } else {
                            theme::tool_button
                        })
                        .on_press(changed(chosen(end))),
                        super::tips::cable_end(end),
                    ))
                })
            };
            controls.push(reading("Where it starts").into());
            controls.push(ends(state.start, AddMessage::StartChosen).into());
            controls.push(reading("Where it ends").into());
            controls.push(ends(state.end, AddMessage::EndChosen).into());
        }
        if what == Insert::Hung {
            controls.push(
                crate::ui::number(
                    &self.drafts,
                    "add.sag",
                    "Sag, of its span",
                    state.sag,
                    SAG_RANGE,
                    move |sag| changed(AddMessage::SagChanged(sag)),
                )
                .step(0.02)
                .shown(if state.sag > 0.0 {
                    format!("{:.2}", state.sag)
                } else {
                    "none".to_string()
                })
                .into(),
            );
        }
        controls
    }

    /// How what is being added meets the surface: the soft join and how far
    /// it is held off, under the keys they had on the bar over the view and
    /// in ADD, which drew each twice on screen with Place in hand. The bar
    /// no longer has them: PLACE is their one home (issue 270, piece 3b). A
    /// map has neither.
    pub(super) fn placing_numbers(&self) -> Vec<Element<'_, Message>> {
        let state = &self.inserts;
        let Some(what) = state.what else {
            return Vec::new();
        };
        if matches!(what, Insert::Map(_)) {
            return Vec::new();
        }
        let voxel_size = self.doc.voxel_size();
        vec![
            crate::ui::number(
                &self.drafts,
                "add.blend",
                "Soft join",
                // In the millimetres it is shown in: kept in voxels, it took
                // "0.40 mm" typed for 0.40 of a voxel.
                state.blend * voxel_size,
                0.0..=MOST_BLEND * voxel_size,
                move |mm| Message::Add(AddMessage::BlendChanged(mm / voxel_size)),
            )
            .step(0.25 * voxel_size)
            .shown(if state.separate || state.blend <= 0.0 {
                "none".to_string()
            } else {
                format!("{:.2}", state.blend * voxel_size)
            })
            .unit(" mm")
            .tip(SOFT_JOIN_TIP)
            .into(),
            crate::ui::number(
                &self.drafts,
                "add.lift",
                "Held off",
                state.lift,
                LIFT_RANGE,
                |lift| Message::Add(AddMessage::LiftChanged(lift)),
            )
            .step(0.05)
            .shown(format!("{:+.2}", state.lift))
            .tip(if what.is_cable() {
                "How far above the surface it is held, or below it, as a share of its radius"
            } else {
                "How far above the surface it is held, or below it, as a share of its size"
            })
            .into(),
        ]
    }
}

#[cfg(test)]
mod tests;
