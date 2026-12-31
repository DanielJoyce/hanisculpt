// SPDX-License-Identifier: AGPL-3.0-only

//! That `update` holds a number to its spec whoever sends it (issue 444).
//! The brush's own numbers are asked for every tool in `takes_tests.rs`;
//! a reference picture's in `references.rs`; these are the rest that were kept
//! as they came, or held to a range written a second time.

use super::Hani;
use super::test_support::{app, update};
use crate::app::{KeySetting, MaskMessage};
use crate::message::{AutosaveMessage, Message, NavigationMessage, SpaceMouseSetting};
use crate::settings::{AUTOSAVE_EVERY, AUTOSAVE_PAUSE, ORBIT_SPEED, ZOOM_SPEED};
use crate::spacemouse::{DEADZONE_SPEC, SPEED_SPEC, STALE_SPEC};
use crate::ui::Spec;

type Sent = (Spec, fn(f32) -> Message, fn(&Hani) -> f32);

#[test]
fn update_holds_a_number_to_its_spec() {
    let usual = crate::spacemouse::Config::default();
    let sent: [Sent; 14] = [
        (
            DEADZONE_SPEC,
            |v| Message::SpaceMouse(SpaceMouseSetting::Deadzone(v)),
            |app| app.spacemouse.config.deadzone,
        ),
        (
            STALE_SPEC,
            |v| Message::SpaceMouse(SpaceMouseSetting::StaleMs(v)),
            |app| app.spacemouse.config.stale_ms as f32,
        ),
        (
            SPEED_SPEC.scaled(usual.pan_sens),
            |v| Message::SpaceMouse(SpaceMouseSetting::PanSens(v)),
            |app| app.spacemouse.config.pan_sens,
        ),
        (
            SPEED_SPEC.scaled(usual.zoom_sens),
            |v| Message::SpaceMouse(SpaceMouseSetting::ZoomSens(v)),
            |app| app.spacemouse.config.zoom_sens,
        ),
        (
            SPEED_SPEC.scaled(usual.orbit_sens),
            |v| Message::SpaceMouse(SpaceMouseSetting::OrbitSens(v)),
            |app| app.spacemouse.config.orbit_sens,
        ),
        (
            super::part_tool::KEY_RADIUS_SPEC,
            |v| Message::KeySettingChanged(KeySetting::Radius(v)),
            |app| app.key_spec.radius_mm,
        ),
        (
            super::part_tool::KEY_DEPTH_SPEC,
            |v| Message::KeySettingChanged(KeySetting::Depth(v)),
            |app| app.key_spec.depth_mm,
        ),
        (
            super::part_tool::KEY_CLEARANCE_SPEC,
            |v| Message::KeySettingChanged(KeySetting::Clearance(v)),
            |app| app.key_spec.clearance_mm,
        ),
        (
            super::mask_ops::TINT_SPEC,
            |tint| Message::Mask(MaskMessage::TintChanged(tint)),
            |app| app.mask_tint,
        ),
        (
            super::mask_ops::THINNER_SPEC,
            |voxels| Message::Mask(MaskMessage::ThicknessChanged(voxels)),
            |app| app.mask_thickness_voxels as f32,
        ),
        (
            super::navigation::speed_spec(&ORBIT_SPEED),
            |v| Message::Navigation(NavigationMessage::OrbitSpeed(v)),
            |app| app.settings.get(&ORBIT_SPEED),
        ),
        (
            super::navigation::speed_spec(&ZOOM_SPEED),
            |v| Message::Navigation(NavigationMessage::ZoomSpeed(v)),
            |app| app.settings.get(&ZOOM_SPEED),
        ),
        (
            super::autosave::every_spec(),
            |v| Message::Autosave(AutosaveMessage::Every(v)),
            |app| app.settings.get(&AUTOSAVE_EVERY),
        ),
        (
            super::autosave::pause_spec(),
            |v| Message::Autosave(AutosaveMessage::Pause(v)),
            |app| app.settings.get(&AUTOSAVE_PAUSE),
        ),
    ];
    let mut app = app();
    for (spec, message, now) in sent {
        for (value, held) in
            [(1.0e6, spec.most()), (-1.0e6, spec.least()), (f32::NAN, spec.held(0.0))]
        {
            update(&mut app, message(value));
            assert_eq!(now(&app), held, "{:?}", message(value));
        }
    }
}
