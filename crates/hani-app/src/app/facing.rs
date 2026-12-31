// SPDX-License-Identifier: AGPL-3.0-only

//! SIZE AND FACING's turn of the model: a face, the way it is to look, and
//! a press (issue 270, piece 2).
//!
//! The model's facing had one control, the navigation cube's right click
//! (`OrientMessage::Face`, `Hani::cube_menu_card`), which a user who does
//! not know to right click the cube never finds. This is the same turn as a
//! control in the dock: the face the cube was right clicked on is chosen
//! here from a list, and where it is to look from another, and *Turn* does
//! what a choice on the cube's card does, `Hani::orient` with
//! `AxisRotation::taking(from, to)`. The cube keeps its right click, whose
//! card is here too.
//!
//! The two choices are held for the session and **not kept in a file**.
//! They start the same, Top to Top, so that *Turn* starts greyed: a turn
//! clears the undo history (turning back is its undo), and a press that
//! had not been chosen should not do that. A choice once turned is spent,
//! and *Turn* is greyed again until either list changes, the model is
//! turned some other way (`Hani::orient`) or another document takes its
//! place (issue 346): the cube's card is gone once a face is chosen on it,
//! and a second press would turn the model on from where the first left it
//! and clear the undo again.
use hani_core::Facing;
use iced::widget::{button, column, container, pick_list, row, space, text};
use iced::{Alignment, Element, Length};

use super::Hani;
use super::cards::{answer_button, modal_layer};
use crate::app::OrientMessage;
use crate::message::Message;
use crate::theme;

/// The face chosen, the way it is to look, and whether that choice has
/// been turned already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FacingChoice {
    pub from: Facing,
    pub to: Facing,
    /// The choice was turned, and the model stands as that left it, with
    /// neither list changed since: *Turn* is greyed and refused, as the
    /// cube's card is gone once a face is chosen on it. A second press would
    /// turn the model again, from where the first left it, and clear the
    /// undo again.
    pub spent: bool,
}

impl FacingChoice {
    /// Whether *Turn* would turn anything.
    fn turns(self) -> bool {
        self.from != self.to && !self.spent
    }
}

impl Default for FacingChoice {
    fn default() -> Self {
        Self { from: Facing::Up, to: Facing::Up, spent: false }
    }
}

/// A facing as a list shows it, by the cube's names for its faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Face(Facing);

impl std::fmt::Display for Face {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(crate::navcube::facing_label(self.0))
    }
}

/// SIZE AND FACING's turn of the model: a face, where it is to look, and
/// the press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacingMessage {
    From(hani_core::Facing),
    To(hani_core::Facing),
    Turned,
}

impl Hani {
    pub(super) fn facing_changed(&mut self, message: FacingMessage) {
        let choice = &mut self.facing;
        match message {
            FacingMessage::From(face) if face != choice.from => {
                choice.from = face;
                choice.spent = false;
            }
            FacingMessage::To(face) if face != choice.to => {
                choice.to = face;
                choice.spent = false;
            }
            FacingMessage::From(_) | FacingMessage::To(_) => {}
            FacingMessage::Turned => {
                if !choice.turns() {
                    return;
                }
                let FacingChoice { from, to, .. } = *choice;
                self.orient(hani_core::AxisRotation::taking(from, to));
                // After the turn, which makes any choice one to turn again.
                self.facing.spent = true;
            }
        }
    }

    /// The facing's line: the face, where it is to look, and *Turn*,
    /// greyed while they are the same or that choice has been turned.
    pub(super) fn facing_row(&self) -> Element<'_, Message> {
        let FacingChoice { from, to, .. } = self.facing;
        let faces = Facing::ALL.map(Face);
        row![
            text("Face").size(theme::LABEL_SIZE).color(theme::TEXT_DIM),
            crate::ui::tip(
                pick_list(faces, Some(Face(from)), |Face(face)| {
                    Message::Facing(FacingMessage::From(face))
                })
                .text_size(theme::LABEL_SIZE),
                "The face of the model to turn",
            ),
            text("to").size(theme::LABEL_SIZE).color(theme::TEXT_DIM),
            crate::ui::tip(
                pick_list(faces, Some(Face(to)), |Face(face)| {
                    Message::Facing(FacingMessage::To(face))
                })
                .text_size(theme::LABEL_SIZE),
                "Where that face is to look",
            ),
            space().width(Length::Fill),
            crate::ui::button_secondary(
                "Turn",
                self.facing.turns().then_some(Message::Facing(FacingMessage::Turned)),
            ),
        ]
        .spacing(theme::S1)
        .align_y(Alignment::Center)
        .into()
    }
}

impl Hani {
    /// What a face of the navigation cube should become, at the cursor.
    ///
    /// Fusion's ViewCube right-click menu. The difference worth stating is that
    /// this turns the MODEL, not the camera: a mesh that arrived lying down
    /// would still export lying down if all this did was re-aim the view, and
    /// landing upright on the plate is the whole reason it exists.
    pub(super) fn cube_menu_card(&self, menu: super::CubeMenu) -> Element<'_, Message> {
        const WIDTH: f32 = 190.0;

        let choices = hani_core::Facing::ALL.into_iter().fold(
            column![].spacing(theme::S1),
            |assembled, facing| {
                let current = facing == menu.facing;
                assembled.push(crate::ui::tip(
                    button(text(crate::navcube::facing_label(facing)).size(theme::CAPTION_SIZE))
                        .width(Length::Fill)
                        .style(if current { theme::tool_button_active } else { theme::tool_button })
                        // The face is already there, so there is nothing to do
                        // and a button that says so beats one that no-ops.
                        .on_press_maybe(
                            (!current).then_some(Message::Orient(OrientMessage::Face(facing))),
                        ),
                    format!(
                        "Turn the model so that this face looks {}",
                        crate::navcube::facing_label(facing).to_lowercase()
                    ),
                ))
            },
        );

        let body = column![
            text(format!("{} FACE", crate::navcube::facing_label(menu.facing).to_uppercase()))
                .size(theme::CAPTION_SIZE)
                .color(theme::TEXT_MUTE),
            choices,
        ]
        .spacing(theme::S3);

        // Kept on screen by the size it comes out at. The cube lives in the
        // top right corner, so this one opens against the right edge every
        // time and is turned about the pointer.
        super::at_pointer::card(
            container(body).padding(theme::S4).width(Length::Fixed(WIDTH)).style(theme::menu_card),
            iced::Point::new(menu.at.x, menu.at.y),
            super::at_pointer::corner,
            &self.press_kept,
        )
    }

    /// Offer to stand an imported model up.
    ///
    /// Modal, and on the same `modal_layer` as the unsaved-work prompt, for
    /// the reason documented there: a bare `stack!` layer in iced 0.14 lets
    /// clicks through to the sliders underneath.
    pub(super) fn orient_prompt_card(&self, up: hani_core::Facing) -> Element<'_, Message> {
        let card = container(
            column![
                text("This model came in lying down").size(theme::TEXT_SIZE).color(theme::TEXT),
                // Says what was observed, not just what it concluded. The
                // reader can then judge the guess instead of trusting it.
                text(format!(
                    "It stands on a flat base, and that base is now facing {}. \
                     Mesh files do not state which axis is up, and the model and \
                     printing worlds disagree, so this is a guess.",
                    crate::navcube::facing_label(up).to_lowercase()
                ))
                .size(theme::CAPTION_SIZE)
                .color(theme::TEXT_MUTE),
                row![
                    crate::ui::tip(
                        answer_button(
                            "Stand it up",
                            Some(Message::Orient(OrientMessage::PromptAnswered(true))),
                            theme::tool_button_active
                        ),
                        "Nothing is resampled, and the cube turns it back",
                    ),
                    answer_button(
                        "Leave it",
                        Some(Message::Orient(OrientMessage::PromptAnswered(false))),
                        theme::tool_button
                    ),
                ]
                .spacing(theme::S3),
            ]
            .spacing(theme::S4),
        )
        .padding(theme::S5)
        .width(Length::Fixed(420.0))
        .style(theme::menu_card);

        modal_layer(card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::at_pointer::OpenMenu;
    use crate::app::{OutlinerMessage, WorkspaceMessage};

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    use glam::Vec3;

    /// A ball above the origin, so that a turn shows: the fixture of
    /// `camera_tests::lopsided`.
    fn lopsided() -> Hani {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        let mut volume = hani_core::Volume::new(app.doc.voxel_size());
        volume.seed_sphere(Vec3::new(0.0, 30.0, 0.0), 8.0);
        volume.mark_everything_dirty();
        crate::app::test_support::with_field(&mut app, volume);
        app.remesh_dirty();
        app
    }

    const ABOVE: Vec3 = Vec3::new(0.0, 30.0, 0.0);
    const IN_FRONT: Vec3 = Vec3::new(0.0, 0.0, 30.0);

    fn face(app: &mut Hani, from: Facing, to: Facing) {
        update(app, Message::Facing(FacingMessage::From(from)));
        update(app, Message::Facing(FacingMessage::To(to)));
        update(app, Message::Facing(FacingMessage::Turned));
    }

    /// What the cube's card does for a face, the dock's line does, from any
    /// workspace: Top to Front brings the ball above the origin in front of
    /// it, as `OrientMessage::Face` from a card opened on Top does, and Front
    /// to Top brings it back.
    #[test]
    fn the_dock_turns_the_model_as_the_cube_does() {
        let mut by_cube = lopsided();
        by_cube.menu = Some(OpenMenu::Cube(super::super::CubeMenu {
            at: glam::Vec2::ZERO,
            facing: Facing::Up,
        }));
        update(&mut by_cube, Message::Orient(OrientMessage::Face(Facing::Front)));
        let cube_in_front = by_cube.doc.active_volume().sample_world(IN_FRONT);
        assert!(cube_in_front < 0.0, "the cube's turn is not the fixture's");

        for now in crate::app::Workspace::ALL {
            let mut app = lopsided();
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(now)));
            let before = app.doc.active_volume().sample_world(ABOVE);
            face(&mut app, Facing::Up, Facing::Front);
            assert_eq!(
                app.doc.active_volume().sample_world(IN_FRONT),
                cube_in_front,
                "the dock's turn in {now:?} is not the cube's"
            );
            assert!(app.doc.active_volume().sample_world(ABOVE) >= 0.0, "{now:?}: still above");
            assert!(!app.history.can_undo(), "{now:?}: history outlived the turn");
            face(&mut app, Facing::Front, Facing::Up);
            assert_eq!(
                app.doc.active_volume().sample_world(ABOVE),
                before,
                "{now:?}: turning back did not return the model"
            );
        }
    }

    /// A choice turned once is spent, as the cube's card is gone once a
    /// face is chosen on it: Turn pressed again leaves the model, the undo
    /// history and the saved mark as they were. A list changed makes it
    /// live again, and it turns.
    #[test]
    fn a_turn_is_spent_until_the_choice_changes() {
        let mut app = lopsided();
        update(
            &mut app,
            Message::Workspace(WorkspaceMessage::Chosen(crate::app::Workspace::Transform)),
        );
        let ball = app.doc.nodes()[0].id;
        face(&mut app, Facing::Up, Facing::Front);
        assert!(app.doc.active_volume().sample_world(IN_FRONT) < 0.0, "the first turn missed");
        // Something to undo after the turn, which a second turn would clear.
        update(
            &mut app,
            Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
        );
        update(&mut app, Message::Outliner(OutlinerMessage::Selected(ball)));
        assert!(app.history.can_undo(), "the fixture left nothing to undo");
        app.unsaved = false;
        let in_front = app.doc.active_volume().sample_world(IN_FRONT);
        let above = app.doc.active_volume().sample_world(ABOVE);

        assert!(!app.facing.turns(), "Turn is live after its turn");
        update(&mut app, Message::Facing(FacingMessage::Turned));
        assert_eq!(app.doc.active_volume().sample_world(IN_FRONT), in_front, "turned twice");
        assert_eq!(app.doc.active_volume().sample_world(ABOVE), above, "turned twice");
        assert!(app.history.can_undo(), "a spent Turn cleared the history");
        assert!(!app.unsaved, "a spent Turn marked the document dirty");

        // The same face chosen again changes nothing, and Turn stays spent.
        update(&mut app, Message::Facing(FacingMessage::To(Facing::Front)));
        assert!(!app.facing.turns(), "choosing the same face made Turn live");

        update(&mut app, Message::Facing(FacingMessage::To(Facing::Back)));
        assert!(app.facing.turns(), "a new choice left Turn greyed");
        update(&mut app, Message::Facing(FacingMessage::Turned));
        assert!(
            app.doc.active_volume().sample_world(IN_FRONT) >= 0.0,
            "a new choice did not turn the model"
        );
        assert!(!app.history.can_undo(), "the new turn left the history");

        // The face it turns from is half of the choice.
        assert!(!app.facing.turns());
        update(&mut app, Message::Facing(FacingMessage::From(Facing::Up)));
        assert!(!app.facing.turns(), "choosing the same face made Turn live");
        update(&mut app, Message::Facing(FacingMessage::From(Facing::Down)));
        assert!(app.facing.turns(), "another face to turn from left Turn greyed");
        assert!(app.doc.active_volume().sample_world(IN_FRONT) >= 0.0);
        update(&mut app, Message::Facing(FacingMessage::Turned));
        assert!(app.doc.active_volume().sample_world(IN_FRONT) < 0.0, "nothing turned");
    }

    /// The choices start the same, so *Turn* starts greyed; and pressed
    /// anyway, it turns nothing and dirties nothing.
    #[test]
    fn a_face_to_itself_turns_nothing() {
        let mut app = lopsided();
        app.unsaved = false;
        let before = app.doc.active_volume().sample_world(ABOVE);
        assert_eq!(app.facing.from, app.facing.to, "the choices do not start the same");
        update(&mut app, Message::Facing(FacingMessage::Turned));
        assert_eq!(app.doc.active_volume().sample_world(ABOVE), before);
        assert!(!app.unsaved, "a turn of nothing marked the document dirty");
    }
}
