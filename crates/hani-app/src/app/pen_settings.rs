// SPDX-License-Identifier: AGPL-3.0-only

//! How the pen is read: whether its pressure is, on what curve, and whether
//! its lean steers a stroke. The pen's and not a brush's (issue 445), so they
//! are kept with what its buttons do, in `pen.conf` on the settings store
//! (`settings/registry.rs`), and a brush taken up leaves them alone. Their
//! controls are in PEN, in Preferences.
//!
//! What a stroke reads is `Hani::pressure_enabled` and the two beside it, and
//! not the store: a stroke drawn as a shape lends the pen's hand for as long
//! as it is laid (`app/sketch_stroke.rs`), which is nobody's choice and is
//! not kept.
use iced::widget::{button, checkbox, column, row, text};
use iced::{Alignment, Element};

use super::Hani;
use crate::message::Message;
use crate::settings::{Described, PEN_CURVE, PEN_PRESSURE, PEN_TILT};
use crate::tablet::Diagnosis;
use crate::theme;
use crate::ui::Spec;

/// What the curve can be: its setting's range.
pub(super) fn curve_spec() -> Spec {
    Spec::share(PEN_CURVE.range().clone())
}

/// How the pen is read, from PEN in Preferences.
#[derive(Debug, Clone, PartialEq)]
pub enum PenMessage {
    /// Whether its pressure is read.
    Pressure(bool),
    /// The pressure's curve, as the number is dragged or typed: set, and
    /// owed a write.
    Curve(f32),
    /// The curve's number let go, or entered: the setting written.
    CurveKept,
    /// Whether its lean steers a stroke.
    Tilt(bool),
    /// The hardest press of the readout, begun again.
    PeakReset,
}

impl Hani {
    /// The pen as the settings have it: at the start.
    pub(super) fn pen_as_kept(&mut self) {
        self.pressure_enabled = self.settings.get(&PEN_PRESSURE);
        self.pressure_curve = self.settings.get(&PEN_CURVE);
        self.tilt_enabled = self.settings.get(&PEN_TILT);
        self.pen_buttons.bindings = crate::pen::PenButtons::of(&self.settings);
    }

    /// One message of the pen's controls.
    pub(super) fn pen_changed(&mut self, message: PenMessage) {
        match message {
            PenMessage::Pressure(on) => {
                self.pressure_enabled = on;
                self.settings.set(&PEN_PRESSURE, on);
                self.keep_settings();
            }
            // Owed, and written when the number is let go or entered.
            PenMessage::Curve(curve) => {
                self.settings.set(&PEN_CURVE, curve);
                self.pressure_curve = self.settings.get(&PEN_CURVE);
            }
            PenMessage::CurveKept => {
                self.keep_settings();
            }
            PenMessage::Tilt(on) => {
                self.tilt_enabled = on;
                self.settings.set(&PEN_TILT, on);
                self.keep_settings();
            }
            PenMessage::PeakReset => self.tablet.reset_peak(),
        }
    }
}

impl Hani {
    /// The pen as the readout below shows it: which end, how hard, the peak
    /// and the lean, or that it is away. Its own function so that a test can
    /// read what is shown (`app/redraw_tests.rs`).
    pub(super) fn pen_readout(&self) -> String {
        let pen = self.tablet.state();
        if pen.in_proximity {
            format!(
                "{} {:.2}  peak {:.2}\ntilt {:+.2} {:+.2}",
                if pen.eraser { "eraser" } else { "tip   " },
                pen.pressure,
                self.tablet.peak(),
                pen.tilt.x,
                pen.tilt.y
            )
        } else {
            format!("pen away   peak {:.2}", self.tablet.peak())
        }
    }

    /// Pen controls, plus enough of a live readout that a user can tell whether
    /// their tablet is being seen at all.
    ///
    /// Without this, a tablet that is connected but unreadable looks exactly
    /// like a mouse: strokes work, they just never vary. The device name, the
    /// device's own pressure range and a live peak turn that into something
    /// answerable in a few seconds.
    pub(super) fn pen_panel(&self) -> Element<'_, Message> {
        let devices = self.tablet.devices();
        let diagnosis = self.tablet.diagnosis();
        let status: Element<'_, Message> = match devices.first() {
            Some(device) => {
                let mut lines =
                    column![text(device.name.clone()).size(theme::LABEL_SIZE).color(theme::OK)]
                        .spacing(1);
                // A tablet the compositor lists does not say what it counts
                // pressure in. See `pen.rs`.
                if device.pressure_max > 0 {
                    lines = lines.push(
                        text(format!("{} levels", device.pressure_max))
                            .size(theme::LABEL_SIZE)
                            .color(theme::TEXT_MUTE),
                    );
                }
                // **A named device over a silent pipe is the one state this
                // panel must not leave unsaid.** The name and the level count
                // come from the descriptor and are true whether or not a
                // report ever arrives; "found, nothing received" and "the
                // pipe failed" are what tell a user whose pen does nothing
                // where to look. Reading, the two lines above are the whole
                // story and this adds nothing.
                if diagnosis != Diagnosis::Listening {
                    lines = lines.push(
                        text(self.tablet.describe()).size(theme::LABEL_SIZE).color(theme::WARN),
                    );
                }
                lines.into()
            }
            None => text(self.tablet.describe())
                .size(theme::LABEL_SIZE)
                .color(match diagnosis {
                    Diagnosis::PermissionDenied | Diagnosis::PipeFailed => theme::WARN,
                    _ => theme::TEXT_MUTE,
                })
                .into(),
        };

        let live = self.pen_readout();

        let capabilities = devices.first().map(|device| {
            let mut parts = Vec::new();
            if device.has_tilt {
                parts.push("tilt");
            }
            if device.has_eraser {
                parts.push("eraser");
            }
            if parts.is_empty() { "pressure only".to_string() } else { parts.join(", ") }
        });

        column![
            status,
            checkbox(self.pressure_enabled)
                .label("Pressure")
                .on_toggle(|on| Message::Pen(PenMessage::Pressure(on)))
                .text_size(theme::LABEL_SIZE),
            crate::ui::number(
                &self.drafts,
                PEN_CURVE.key(),
                "Curve",
                self.pressure_curve,
                super::pen_settings::curve_spec(),
                |curve| Message::Pen(PenMessage::Curve(curve))
            )
            .on_release(Message::Pen(PenMessage::CurveKept)),
            // What the curve does to a press, drawn: pressure along, the
            // strength a stroke is given up. See `curve.rs` and issue 76.
            crate::curve::curve(crate::curve::response(|raw| crate::tablet::shape(
                raw,
                self.pressure_curve
            ))),
            checkbox(self.tilt_enabled)
                .label("Tilt steers stroke")
                .on_toggle(|on| Message::Pen(PenMessage::Tilt(on)))
                .text_size(theme::LABEL_SIZE),
            text(capabilities.unwrap_or_default()).size(theme::LABEL_SIZE).color(theme::TEXT_MUTE),
            row![
                text(live).size(theme::LABEL_SIZE).font(theme::MONO).color(theme::TEXT_DIM),
                crate::ui::tip(
                    button(text("reset").size(theme::LABEL_SIZE))
                        .style(theme::tool_button)
                        .on_press(Message::Pen(PenMessage::PeakReset)),
                    "The hardest press seen so far",
                ),
            ]
            .spacing(theme::S2)
            .align_y(Alignment::Center),
            // What each of the pen's buttons and the tablet's does was here,
            // and is TABLET BUTTONS, a panel of its own (issue 270, piece
            // 5): see `app/preferences.rs`.
        ]
        .spacing(theme::S2)
        .into()
    }
}
