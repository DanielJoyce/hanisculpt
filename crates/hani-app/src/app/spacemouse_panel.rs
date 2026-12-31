// SPDX-License-Identifier: AGPL-3.0-only

//! The SpaceMouse's controls, in Preferences. What reads the puck is
//! `crate::spacemouse`.

use iced::widget::{button, checkbox, column, pick_list, row, text};
use iced::{Alignment, Element, Length};

use super::pen_buttons::button_row_label;
use super::{Hani, PuckAction, SpaceMouseConfig, SpaceMouseSetting};
use crate::message::Message;
use crate::spacemouse::{self, ButtonAction};
use crate::theme;

impl Hani {
    /// SpaceMouse settings, plus the live readout.
    ///
    /// The readout is the point of this panel as much as the bindings are: a
    /// puck that is connected but silent, or one whose axes are not where the
    /// labels claim, is otherwise undiagnosable from inside the application.
    /// The pen panel exists for the same reason.
    pub(super) fn spacemouse_panel(&self) -> Element<'_, Message> {
        let config = &self.spacemouse.config;
        let motion = self.spacemouse.motion();
        let full_scale = self.spacemouse.full_scale();

        let status = self.spacemouse.diagnosis();
        let header: Element<'_, Message> = match self.spacemouse.devices().first() {
            Some(device) => {
                text(device.name.clone()).size(theme::LABEL_SIZE).color(theme::TEXT_DIM).into()
            }
            None => crate::ui::tip(
                text(status.short()).size(theme::LABEL_SIZE).color(
                    if status == spacemouse::Diagnosis::NoDevice {
                        theme::TEXT_MUTE
                    } else {
                        theme::WARN
                    },
                ),
                status.explain(),
            ),
        };

        // One line per raw axis: name, a bar, and the number. Scaled against
        // the largest push seen, because a relative axis carries no range to
        // read from the device.
        let readout = spacemouse::Axis::ALL.into_iter().fold(
            column![].spacing(theme::S1),
            |assembled, axis| {
                let value = motion.axis(axis);
                let past_deadzone = value.abs() >= config.deadzone;
                assembled.push(
                    row![
                        text(axis.label())
                            .size(theme::LABEL_SIZE)
                            .color(theme::TEXT_MUTE)
                            .width(Length::Fixed(84.0)),
                        text(format!("{value:>6.0}"))
                            .size(theme::LABEL_SIZE)
                            .color(if past_deadzone { theme::ACCENT } else { theme::TEXT_MUTE }),
                        text(format!("{:>4.0}%", value / full_scale.max(1.0) * 100.0))
                            .size(theme::LABEL_SIZE)
                            .color(theme::TEXT_MUTE),
                    ]
                    .spacing(theme::S2),
                )
            },
        );

        // One row per action: which axis drives it, and whether it is flipped.
        let bindings =
            PuckAction::ALL.into_iter().fold(column![].spacing(theme::S2), |assembled, action| {
                let binding = config.binding(action);
                assembled.push(
                    column![
                        text(action.label()).size(theme::LABEL_SIZE).color(theme::TEXT_DIM),
                        row![
                            pick_list(spacemouse::Axis::ALL, Some(binding.source), move |axis| {
                                Message::SpaceMouse(SpaceMouseSetting::Binding(action, axis))
                            })
                            .text_size(theme::LABEL_SIZE)
                            // Portioned rather than Fill, or the picker eats
                            // the row and clips the flip label off the edge.
                            .width(Length::FillPortion(2)),
                            checkbox(binding.invert)
                                .label("flip")
                                .on_toggle(move |invert| Message::SpaceMouse(
                                    SpaceMouseSetting::Invert(action, invert)
                                ))
                                .text_size(theme::LABEL_SIZE)
                                .width(Length::FillPortion(1)),
                        ]
                        .spacing(theme::S2)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(theme::S1),
                )
            });

        let buttons = (0..self.spacemouse.config.buttons.len()).fold(
            column![].spacing(theme::S2),
            |assembled, index| {
                assembled.push(
                    column![
                        // Lit for a moment after the button itself is
                        // pressed, so which is which is seen.
                        button_row_label(
                            format!("Button {}", index + 1),
                            self.puck_button_lit(index)
                        ),
                        pick_list(
                            ButtonAction::ALL,
                            Some(self.spacemouse.config.buttons[index]),
                            move |action| Message::SpaceMouse(SpaceMouseSetting::Button(
                                index, action
                            ))
                        )
                        .text_size(theme::LABEL_SIZE)
                        .width(Length::Fill),
                    ]
                    .spacing(theme::S1),
                )
            },
        );

        let [deadzone, still, pan, zoom, rotate] = self.spacemouse_numbers();

        column![
            header,
            readout,
            row![
                button(text("Invert all").size(theme::LABEL_SIZE))
                    .width(Length::Fill)
                    .style(theme::tool_button)
                    .on_press(Message::SpaceMouse(SpaceMouseSetting::InvertAll)),
                crate::ui::tip(
                    button(text("Reset").size(theme::LABEL_SIZE))
                        .width(Length::Fill)
                        .style(theme::tool_button)
                        .on_press(Message::SpaceMouse(SpaceMouseSetting::Reset)),
                    "Every SpaceMouse setting",
                ),
            ]
            .spacing(theme::S2),
            row![
                text("Mode").size(theme::LABEL_SIZE).color(theme::TEXT_DIM),
                pick_list(
                    [spacemouse::Mode::Object, spacemouse::Mode::Camera],
                    Some(config.mode),
                    |mode| Message::SpaceMouse(SpaceMouseSetting::Mode(mode))
                )
                .text_size(theme::LABEL_SIZE)
                .width(Length::Fill),
            ]
            .spacing(theme::S2)
            .align_y(Alignment::Center),
            column![deadzone, still].spacing(theme::S1),
            pan,
            zoom,
            rotate,
            bindings,
            buttons,
        ]
        .spacing(theme::S2)
        .into()
    }

    /// The puck's numbers: Deadzone, Still after, and the Pan, Zoom and
    /// Rotate sensitivities. Each keeps the settings when it is let go or
    /// entered (`SpaceMouseSetting::Save`).
    pub(super) fn spacemouse_numbers(&self) -> [crate::ui::Number<'_>; 5] {
        let config = &self.spacemouse.config;
        // Sensitivities are shown as a multiple of the ported default rather
        // than as 6e-7, which is a number nobody can reason about.
        let sensitivity =
            |label: &'static str, value: f32, default: f32, make: fn(f32) -> SpaceMouseSetting| {
                let multiple = value / default;
                // The label is the key: there is one of each.
                crate::ui::number(
                    &self.drafts,
                    label,
                    label,
                    multiple,
                    spacemouse::SPEED_SPEC,
                    move |m| Message::SpaceMouse(make(m * default)),
                )
                .on_release(Message::SpaceMouse(SpaceMouseSetting::Save))
            };
        let defaults = SpaceMouseConfig::default();
        [
            crate::ui::number(
                &self.drafts,
                "spacemouse.deadzone",
                "Deadzone",
                config.deadzone,
                spacemouse::DEADZONE_SPEC,
                |value| Message::SpaceMouse(SpaceMouseSetting::Deadzone(value)),
            )
            .on_release(Message::SpaceMouse(SpaceMouseSetting::Save)),
            // Kept in `spacemouse.conf` and had no control: the
            // settings rule of 2026-11-28 (`app/kept_settings.rs`).
            crate::ui::number(
                &self.drafts,
                "spacemouse.stale_ms",
                "Still after",
                config.stale_ms as f32,
                spacemouse::STALE_SPEC,
                |value| Message::SpaceMouse(SpaceMouseSetting::StaleMs(value)),
            )
            .tip("How long the puck reports nothing before it is taken to be let go")
            .on_release(Message::SpaceMouse(SpaceMouseSetting::Save)),
            sensitivity("Pan", config.pan_sens, defaults.pan_sens, SpaceMouseSetting::PanSens),
            sensitivity("Zoom", config.zoom_sens, defaults.zoom_sens, SpaceMouseSetting::ZoomSens),
            sensitivity(
                "Rotate",
                config.orbit_sens,
                defaults.orbit_sens,
                SpaceMouseSetting::OrbitSens,
            ),
        ]
    }
}
