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

use super::Hani;
use crate::message::PenMessage;
use crate::settings::{PEN_CURVE, PEN_PRESSURE, PEN_TILT};
use crate::ui::Spec;

/// What the curve can be: its setting's range.
pub(super) fn curve_spec() -> Spec {
    Spec::share(PEN_CURVE.range().clone())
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
        }
    }
}
