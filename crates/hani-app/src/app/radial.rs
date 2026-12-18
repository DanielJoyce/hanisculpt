// SPDX-License-Identifier: AGPL-3.0-only

//! Radial symmetry: a number of copies of every stroke turned evenly round
//! an axis, with the mirror planes in SYMMETRY in the panel.
//!
//! Asked for by the maintainer on 2026-11-28: "add radial symmetry with a
//! configurable number". The copies are made in the core
//! (`hani_core::Symmetry::flips`): every turn of every combination of the
//! mirror planes that are on, so X and six round Y gives twelve. The axis
//! goes through the symmetry's frame, which is the body's own (see
//! `app/symmetry_frame.rs`). Like the mirror planes it is the active body's
//! own setting, kept in a file with the body.

use hani_core::{MirrorAxis, Symmetry};
use iced::Element;
use iced::widget::{button, column, row, text};

use super::Hani;
use super::takes::State;
use crate::message::Message;
use crate::theme;

/// What the radial controls ask for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RadialMessage {
    /// How many copies, the stroke's own among them; one is off.
    Copies(f32),
    /// The axis they turn about.
    Axis(MirrorAxis),
    /// The copies' slider let go: the drag is one undo step.
    CopiesDone,
    /// The active body's planes back through the middle of the room. See
    /// `app/symmetry_frame.rs`.
    ResetFrame,
}

impl Hani {
    pub(super) fn radial_changed(&mut self, message: RadialMessage) {
        let settings = self.symmetry_settings();
        let (copies, axis) = (settings.radial(), settings.radial_axis());
        // Each a step, a drag of the copies one step. See
        // `app/symmetry_frame.rs`.
        let next = match message {
            RadialMessage::Copies(count) => {
                let count = count.round().clamp(1.0, f32::from(Symmetry::MAX_RADIAL)) as u8;
                settings.with_radial(count, axis)
            }
            RadialMessage::Axis(next) => settings.with_radial(copies, next),
            RadialMessage::ResetFrame => return self.reset_frame(),
            RadialMessage::CopiesDone => return self.finish_symmetry_drag(),
        };
        match message {
            RadialMessage::Copies(_) => self.set_symmetry_dragged(next),
            _ => self.set_symmetry_recorded(next),
        }
        self.status = format!("symmetry: {}", next.label());
        // Not round an axis that misses the body. See `app/symmetry_frame.rs`.
        self.refuse_radial_off_axis("refused");
        self.refresh_overlay();
    }

    /// SYMMETRY in the panel: the planes, as the context bar has them, the
    /// number of radial copies and the axis they turn about. The context
    /// bar had no room for the radial copies at a 1280 pixel window (seen
    /// on a screen: they were cut off after Z). All but Recentre greyed
    /// for a tool that mirrors nothing (`Hani::takes`, issue 443).
    pub(super) fn symmetry_panel(&self) -> Element<'_, Message> {
        let settings = self.symmetry_settings();
        let copies = settings.radial();
        let axis = settings.radial_axis();
        let greyed = self.takes().symmetry.on.dock == State::Greyed;
        // In Transform there is no stroke: what the mirrors and the copies
        // repeat is a part set down.
        let transforming = self.desk.now == crate::message::Workspace::Transform;
        let (mirror_tip, copies_tip) = if transforming {
            (
                "Mirror every part set down across this plane",
                "Copies of every part set down turned evenly round the axis; 1 is off",
            )
        } else {
            (
                "Mirror every stroke across this plane",
                "Copies of every stroke turned evenly round the axis; 1 is off",
            )
        };
        column![
            self.mirror_planes(greyed, |_| mirror_tip),
            crate::ui::number(
                &self.drafts,
                "symmetry.radial",
                "Radial copies",
                f32::from(copies),
                1.0..=f32::from(Symmetry::MAX_RADIAL),
                |count| Message::Radial(RadialMessage::Copies(count)),
            )
            .step(1.0)
            .shown(if copies == 1 { "off".to_string() } else { copies.to_string() })
            .on_release(Message::Radial(RadialMessage::CopiesDone))
            .greyed(greyed)
            .tip(if greyed { NOT_MIRRORED } else { copies_tip }),
            row![
                crate::ui::sub_label("Axis"),
                crate::ui::segmented_unless(
                    MirrorAxis::ALL.map(|each| (
                        each,
                        each.label(),
                        "The axis the radial copies turn about"
                    )),
                    axis,
                    |each| Message::Radial(RadialMessage::Axis(each)),
                    greyed,
                ),
            ]
            .spacing(theme::S2)
            .align_y(iced::Alignment::Center),
            // The body's own frame, moved with it by the gizmo. See
            // `app/symmetry_frame.rs`.
            crate::ui::tip(
                crate::ui::button_secondary(
                    "Recentre",
                    (!self.frame_is_the_rooms())
                        .then_some(Message::Radial(RadialMessage::ResetFrame)),
                ),
                "Put this body's planes and axis back through the middle of the room, unturned",
            ),
        ]
        .spacing(theme::S2)
        .into()
    }

    /// The three mirror planes, as letters that light: the bar's and
    /// SYMMETRY's, each with its own words on hover. Greyed, each shows
    /// whether it is on and takes no press.
    pub(super) fn mirror_planes(
        &self,
        greyed: bool,
        said: impl Fn(MirrorAxis) -> &'static str,
    ) -> Element<'_, Message> {
        let settings = self.symmetry_settings();
        MirrorAxis::ALL
            .into_iter()
            .fold(
                row![text("Mirror").size(theme::LABEL_SIZE).color(theme::TEXT_DIM)]
                    .spacing(theme::S1)
                    .align_y(iced::Alignment::Center),
                |assembled, plane| {
                    let on = settings.axis(plane);
                    let letter = text(plane.label()).size(theme::LABEL_SIZE);
                    if greyed {
                        let style: theme::ButtonStyle =
                            if on { theme::tool_button_lit_greyed } else { theme::tool_button };
                        return assembled.push(crate::ui::tip_greyed(
                            button(letter.color(theme::TEXT_MUTE))
                                .padding(theme::PAD_BUTTON)
                                .style(style),
                            said(plane),
                        ));
                    }
                    let (style, _) = theme::tool_toggle(on);
                    assembled.push(crate::ui::tip(
                        button(letter)
                            .padding(theme::PAD_BUTTON)
                            .style(style)
                            .on_press(Message::SymmetryAxisToggled(plane)),
                        said(plane),
                    ))
                },
            )
            .into()
    }
}

/// What the greyed copies say on hover. A greyed plane keeps its own words,
/// as a greyed choice does (`ui::segmented_greyed`).
const NOT_MIRRORED: &str = "The tool in hand is not mirrored";

#[cfg(test)]
mod tests {
    use super::*;

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    /// The count sets the copies, held to the most there can be, and the
    /// axis turns through X, Y and Z; a stroke with six copies round Y lays
    /// five twins.
    #[test]
    fn the_radial_copies_and_their_axis_are_set() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        assert_eq!(app.symmetry_settings().radial(), 1);
        update(&mut app, Message::Radial(RadialMessage::Copies(6.0)));
        assert_eq!(app.symmetry_settings().radial(), 6);
        assert_eq!(app.symmetry_settings().radial_axis(), MirrorAxis::Y);
        update(&mut app, Message::Radial(RadialMessage::Copies(99.0)));
        assert_eq!(app.symmetry_settings().radial(), Symmetry::MAX_RADIAL);
        update(&mut app, Message::Radial(RadialMessage::Copies(6.0)));
        update(&mut app, Message::Radial(RadialMessage::Axis(MirrorAxis::Z)));
        assert_eq!(app.symmetry_settings().radial_axis(), MirrorAxis::Z);
        assert_eq!(app.symmetry_settings().radial(), 6, "the axis took the copies with it");
        update(&mut app, Message::Radial(RadialMessage::Axis(MirrorAxis::Y)));
        let mut flips = [hani_core::Flip::IDENTITY; Symmetry::MAX_MIRRORS];
        assert_eq!(app.symmetry_settings().flips(glam::Vec3::ZERO, &mut flips), 5);
        update(&mut app, Message::Radial(RadialMessage::Copies(1.0)));
        assert!(app.symmetry_settings().is_off());
    }

    /// Radial copies stepped on the workbench and the window closed with
    /// the release owed: the drag ends on the piece, and the model keeps its
    /// own planes, history and saved state. Before, the close paid it onto
    /// the model as a step back to the piece's settings (the review of pull
    /// request 495, H1).
    #[test]
    fn copies_owed_on_the_bench_do_not_cross() {
        use crate::app::workbench::Piece;
        use crate::message::WorkbenchMessage;
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        update(&mut app, Message::SymmetryAxisToggled(MirrorAxis::X));
        let planes = app.symmetry_settings();
        assert!(!planes.is_off());
        app.unsaved = false;
        let entries = app.history_stats.undo_entries;
        update(&mut app, Message::Workbench(WorkbenchMessage::Opened(Piece::Ball)));
        // What the copies' slider sends for a step (`ui.rs`).
        update(
            &mut app,
            Message::FieldSet(
                "symmetry.radial",
                Box::new(Message::Radial(RadialMessage::Copies(6.0))),
                crate::ui::Release::Owed(Box::new(Message::Radial(RadialMessage::CopiesDone))),
            ),
        );
        update(&mut app, Message::CloseRequested(iced::window::Id::unique()));
        assert!(!app.on_the_bench());
        assert_eq!(app.history_stats.undo_entries, entries, "an entry crossed");
        assert!(!app.unsaved, "the close marked a saved sculpt unsaved");
        assert_eq!(app.confirm, None, "the close asked about a saved sculpt");
        assert_eq!(app.symmetry_settings(), planes);
        update(&mut app, Message::Undo);
        assert_eq!(app.symmetry_settings(), Symmetry::default(), "Undo is not the model's own");
    }

    /// What the copies' slider sends for a step held (`ui.rs`).
    fn copies_step(copies: f32) -> Message {
        Message::FieldSet(
            "symmetry.radial",
            Box::new(Message::Radial(RadialMessage::Copies(copies))),
            crate::ui::Release::Owed(Box::new(Message::Radial(RadialMessage::CopiesDone))),
        )
    }

    /// The pointer passing over the turn picture mid-drag of the copies is
    /// the pointer moving, and nobody's doing: the drag stays one entry,
    /// and ends at the count it was let go at (issue 496). Before, the
    /// hover was an action, paid the drag's release and split it in two.
    #[test]
    fn a_hover_over_the_turn_picture_does_not_split_a_drag_of_the_copies() {
        use crate::message::TurnMessage;
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        let entries = app.history_stats.undo_entries;
        update(&mut app, copies_step(3.0));
        update(&mut app, Message::Turn(TurnMessage::Moved(iced::Point::new(20.0, 20.0))));
        update(&mut app, Message::Turn(TurnMessage::Left));
        update(&mut app, copies_step(6.0));
        update(&mut app, Message::FieldReleased("symmetry.radial"));
        assert_eq!(app.history_stats.undo_entries, entries + 1, "the hover split the drag");
        assert_eq!(app.symmetry_settings().radial(), 6);
        update(&mut app, Message::Undo);
        assert!(app.symmetry_settings().is_off(), "Undo did not take the whole drag back");
    }
}
