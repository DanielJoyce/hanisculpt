// SPDX-License-Identifier: AGPL-3.0-only

//! The SpaceMouse's controls, in Preferences. What reads the puck is
//! `crate::spacemouse`.

use iced::widget::{button, checkbox, column, pick_list, row, text};
use iced::{Alignment, Element, Length};

use super::Hani;
use super::pen_buttons::button_row_label;
use crate::message::Message;
use crate::spacemouse::{self, Action, Axis, AxisBinding, ButtonAction, Config, Mode};
use crate::theme;

/// One change to the SpaceMouse settings.
///
/// Gathered into one message rather than a variant each, because there are
/// twelve of them and they all do the same thing: patch the config and, for
/// the ones that are not mid drag, write it out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpaceMouseSetting {
    Mode(Mode),
    Deadzone(f32),
    PanSpeed(f32),
    ZoomSpeed(f32),
    OrbitSpeed(f32),
    /// How long a still puck is taken to be still, in milliseconds.
    StaleMs(f32),
    /// Which raw axis drives an action.
    Binding(Action, Axis),
    Invert(Action, bool),
    Button(usize, ButtonAction),
    /// Flip every axis at once.
    InvertAll,
    /// Back to the built in defaults.
    Reset,
    /// Persist the current settings. Sent when a slider is released rather
    /// than on every step of a drag, which would rewrite the file sixty times
    /// a second.
    Save,
}

impl Hani {
    pub(super) fn configure_spacemouse(&mut self, setting: SpaceMouseSetting) {
        let config = &mut self.spacemouse.config;
        // Whether this change is finished as it is made (`app/still.rs`). A
        // slider's step is not: `Save` follows on its release.
        let mut persist = true;
        let speed = |value| spacemouse::SPEED_SPEC.held(value);
        match setting {
            SpaceMouseSetting::Mode(mode) => config.mode = mode,
            SpaceMouseSetting::Deadzone(value) => {
                config.deadzone = spacemouse::DEADZONE_SPEC.held(value);
                persist = false;
            }
            SpaceMouseSetting::PanSpeed(value) => {
                config.pan_speed = speed(value);
                persist = false;
            }
            SpaceMouseSetting::ZoomSpeed(value) => {
                config.zoom_speed = speed(value);
                persist = false;
            }
            SpaceMouseSetting::StaleMs(value) => {
                config.stale_ms = spacemouse::STALE_SPEC.held(value) as u64;
                persist = false;
            }
            SpaceMouseSetting::OrbitSpeed(value) => {
                config.orbit_speed = speed(value);
                persist = false;
            }
            SpaceMouseSetting::Binding(action, source) => {
                let invert = config.binding(action).invert;
                config.set_binding(action, AxisBinding { source, invert });
            }
            SpaceMouseSetting::Invert(action, invert) => {
                let source = config.binding(action).source;
                config.set_binding(action, AxisBinding { source, invert });
            }
            SpaceMouseSetting::Button(index, action) => {
                if let Some(slot) = config.buttons.get_mut(index) {
                    *slot = action;
                }
            }
            SpaceMouseSetting::InvertAll => config.invert_all(),
            SpaceMouseSetting::Reset => {
                *config = Config::default();
                self.settings.reset(crate::settings::SPACEMOUSE);
            }
            SpaceMouseSetting::Save => {}
        }
        self.spacemouse.config.set_in(&mut self.settings);
        if persist {
            self.keep_settings();
        }
    }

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
            Action::ALL.into_iter().fold(column![].spacing(theme::S2), |assembled, action| {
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
    /// Rotate speeds. Each keeps the settings when it is let go or
    /// entered (`SpaceMouseSetting::Save`).
    pub(super) fn spacemouse_numbers(&self) -> [crate::ui::Number<'_>; 5] {
        let config = &self.spacemouse.config;
        let speed = |label: &'static str, value: f32, make: fn(f32) -> SpaceMouseSetting| {
            // The label is the key: there is one of each.
            crate::ui::number(
                &self.drafts,
                label,
                label,
                value,
                spacemouse::SPEED_SPEC,
                move |value| Message::SpaceMouse(make(value)),
            )
            .on_release(Message::SpaceMouse(SpaceMouseSetting::Save))
        };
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
            speed("Pan", config.pan_speed, SpaceMouseSetting::PanSpeed),
            speed("Zoom", config.zoom_speed, SpaceMouseSetting::ZoomSpeed),
            speed("Rotate", config.orbit_speed, SpaceMouseSetting::OrbitSpeed),
        ]
    }
}
