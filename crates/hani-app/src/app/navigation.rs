// SPDX-License-Identifier: AGPL-3.0-only

//! How fast a drag turns the view and a wheel zooms it, and which way each
//! goes: four settings (issue 454), with their controls in Preferences'
//! NAVIGATION.
//!
//! What a drag or a notch comes to is `camera.rs`'s; it is multiplied here,
//! in [`Hani::orbit_as_set`] and [`Hani::zoom_as_set`], which every road
//! that turns or zooms by hand asks: the mouse, the wheel, a finger that
//! turns the view and two that pinch it. The SpaceMouse has speeds and
//! directions of its own (`devices/spacemouse.rs`), and a flight from the
//! navigation cube is no drag.

use glam::Vec2;
use iced::Element;
use iced::widget::{checkbox, column};

use super::Hani;
use crate::message::Message;
use crate::settings::{Described, ORBIT_REVERSED, ORBIT_SPEED, Setting, ZOOM_REVERSED, ZOOM_SPEED};
use crate::theme;
use crate::ui::Spec;

/// What the speed kept in `setting` can be: the setting's range.
pub(super) fn speed_spec(setting: &Setting<f32>) -> Spec {
    Spec::times(setting.range().clone())
}

/// How the view is turned and zoomed by hand, in Preferences.
#[derive(Debug, Clone, PartialEq)]
pub enum NavigationMessage {
    /// A speed, over the one it comes at, as the number is dragged or typed:
    /// set, used at once, and owed a write.
    OrbitSpeed(f32),
    ZoomSpeed(f32),
    /// Either let go, or entered: the settings written.
    SpeedKept,
    OrbitReversed(bool),
    ZoomReversed(bool),
}

impl Hani {
    /// A drag of `delta` pixels, as the settings have it turn the view.
    pub(super) fn orbit_as_set(&self, delta: Vec2) -> Vec2 {
        delta * self.signed(&ORBIT_SPEED, &ORBIT_REVERSED)
    }

    /// The distance made `factor` of itself, as the settings have it: twice
    /// the speed is the factor twice over, and the other way round is one
    /// over it.
    pub(super) fn zoom_as_set(&self, factor: f32) -> f32 {
        factor.powf(self.signed(&ZOOM_SPEED, &ZOOM_REVERSED))
    }

    fn signed(&self, speed: &Setting<f32>, reversed: &Setting<bool>) -> f32 {
        let speed = self.settings.get(speed);
        if self.settings.get(reversed) { -speed } else { speed }
    }

    /// One message of NAVIGATION's controls.
    pub(super) fn navigation_changed(&mut self, message: NavigationMessage) {
        match message {
            // Owed, and written when the number is let go or entered.
            NavigationMessage::OrbitSpeed(speed) => {
                self.settings.set(&ORBIT_SPEED, speed_spec(&ORBIT_SPEED).held(speed));
                return;
            }
            NavigationMessage::ZoomSpeed(speed) => {
                self.settings.set(&ZOOM_SPEED, speed_spec(&ZOOM_SPEED).held(speed));
                return;
            }
            NavigationMessage::SpeedKept => {}
            NavigationMessage::OrbitReversed(on) => self.settings.set(&ORBIT_REVERSED, on),
            NavigationMessage::ZoomReversed(on) => self.settings.set(&ZOOM_REVERSED, on),
        }
        self.keep_settings();
    }

    /// NAVIGATION, in Preferences.
    pub(super) fn navigation_block(&self) -> Element<'_, Message> {
        let speed = |label, setting: &'static Setting<f32>, set: fn(f32) -> NavigationMessage| {
            let now = self.settings.get(setting);
            crate::ui::number(
                &self.drafts,
                setting.key(),
                label,
                now,
                speed_spec(setting),
                move |speed| Message::Navigation(set(speed)),
            )
            .on_release(Message::Navigation(NavigationMessage::SpeedKept))
        };
        let reversed = |label, setting: &Setting<bool>, set: fn(bool) -> NavigationMessage| {
            checkbox(self.settings.get(setting))
                .label(label)
                .on_toggle(move |on| Message::Navigation(set(on)))
                .text_size(theme::LABEL_SIZE)
        };
        column![
            speed("Orbit speed", &ORBIT_SPEED, NavigationMessage::OrbitSpeed),
            reversed("Reverse orbit", &ORBIT_REVERSED, NavigationMessage::OrbitReversed),
            speed("Zoom speed", &ZOOM_SPEED, NavigationMessage::ZoomSpeed),
            reversed("Reverse zoom", &ZOOM_REVERSED, NavigationMessage::ZoomReversed),
        ]
        .spacing(theme::S2)
        .into()
    }
}

#[cfg(test)]
#[path = "navigation_tests.rs"]
mod navigation_tests;
