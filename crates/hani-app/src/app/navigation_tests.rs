// SPDX-License-Identifier: AGPL-3.0-only

//! The four settings of how the view is turned and zoomed by hand, on every
//! road that does either, and with them the others of issue 454 at the next
//! start.

use iced::Vector;

use super::super::test_support::*;
use super::*;
use crate::app::lighting::LightingMessage;
use crate::app::{
    AutosaveMessage, BrushMessage, DockTab, PanelSection, TitleBarMessage, Workspace,
    WorkspaceMessage,
};
use crate::message::{PointerButton, PointerEvent, TouchPhase};
use crate::settings::{AUTOSAVE_EVERY, AUTOSAVE_PAUSE, DYNAMIC_RADIUS};

fn set(app: &mut Hani, message: NavigationMessage) {
    update(app, Message::Navigation(message));
}

/// The right button dragged off the model.
fn dragged(app: &mut Hani) {
    let at = |x| Vector::new(x, 20.0);
    app.on_pointer(PointerEvent::Moved { position: at(20.0), size: SIZE });
    let button = PointerButton::Right;
    app.on_pointer(PointerEvent::Pressed { button, position: at(20.0), size: SIZE });
    app.on_pointer(PointerEvent::Moved { position: at(40.0), size: SIZE });
    app.on_pointer(PointerEvent::Released { button });
}

fn touch(app: &mut Hani, finger: u64, phase: TouchPhase, x: f32, y: f32) {
    app.on_pointer(PointerEvent::Touch { finger, phase, position: Vector::new(x, y), size: SIZE });
}

/// One finger dragged off the model.
fn turned_by_a_finger(app: &mut Hani) {
    touch(app, 1, TouchPhase::Down, 20.0, 20.0);
    for x in [40.0, 60.0] {
        touch(app, 1, TouchPhase::Moved, x, 20.0);
    }
    touch(app, 1, TouchPhase::Up, 60.0, 20.0);
}

fn wheeled(app: &mut Hani) {
    app.on_pointer(PointerEvent::Scrolled {
        amount: 1.0,
        position: centre_of_viewport(),
        size: SIZE,
    });
}

/// Two fingers spread apart.
fn pinched(app: &mut Hani) {
    touch(app, 1, TouchPhase::Down, 380.0, 300.0);
    touch(app, 2, TouchPhase::Down, 420.0, 300.0);
    touch(app, 2, TouchPhase::Moved, 430.0, 300.0);
}

/// Each road turns or zooms twice as far at twice the speed, and the other
/// way when it is reversed; and neither setting touches the other's roads.
#[test]
fn every_road_that_turns_or_zooms_goes_as_fast_and_the_way_the_settings_say() {
    use NavigationMessage as N;
    let turn = |before: &Hani, after: &Hani| after.camera.yaw - before.camera.yaw;
    let zoom = |before: &Hani, after: &Hani| (after.camera.distance / before.camera.distance).ln();
    type Road = (&'static str, fn(&mut Hani), fn(&Hani, &Hani) -> f32);
    let measured = |(name, road, by): Road, told: &[N]| {
        let (still, mut app) = (app_of_its_own(), app_of_its_own());
        for message in told {
            set(&mut app, message.clone());
        }
        road(&mut app);
        let far = by(&still, &app);
        assert!(far.abs() > 1e-3, "{name} did nothing");
        far
    };
    let turns: [Road; 2] = [("a drag", dragged, turn), ("a finger", turned_by_a_finger, turn)];
    let zooms: [Road; 2] = [("the wheel", wheeled, zoom), ("a pinch", pinched, zoom)];
    let orbit = [N::OrbitSpeed(2.0), N::OrbitReversed(true)];
    let wheel = [N::ZoomSpeed(2.0), N::ZoomReversed(true)];
    for (roads, own, other) in [(turns, &orbit, &wheel), (zooms, &wheel, &orbit)] {
        for road in roads {
            let plain = measured(road, &[]);
            for (told, times) in
                [(&own[..1], 2.0), (&own[1..], -1.0), (&own[..], -2.0), (&other[..], 1.0)]
            {
                let far = measured(road, told);
                assert!(
                    (far - plain * times).abs() < 1e-4,
                    "{}: {far} and not {times} times {plain}, told {told:?}",
                    road.0
                );
            }
        }
    }
}

/// What issue 454 asks to be kept is there at the next start: the speeds and
/// the ways, the autosave's times, *scale with model*, and LIGHTING on the
/// screen; and LIGHTING put away by its heading, or by another of the dock's
/// tabs, is away at the next.
#[test]
fn the_view_the_autosave_and_lighting_are_as_they_were_at_the_next_start() {
    let mut app = app_of_its_own();
    set(&mut app, NavigationMessage::OrbitSpeed(1.5));
    set(&mut app, NavigationMessage::ZoomSpeed(0.5));
    set(&mut app, NavigationMessage::SpeedKept);
    set(&mut app, NavigationMessage::OrbitReversed(true));
    set(&mut app, NavigationMessage::ZoomReversed(true));
    update(&mut app, Message::Autosave(AutosaveMessage::Every(300.0)));
    update(&mut app, Message::Autosave(AutosaveMessage::Pause(5.0)));
    update(&mut app, Message::Autosave(AutosaveMessage::Kept));
    update(&mut app, Message::Brush(BrushMessage::DynamicRadius(true)));
    assert!(!app.lighting_shown());
    update(&mut app, Message::Lighting(LightingMessage::Shown(true)));
    update(
        &mut app,
        Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())),
    );

    let mut again = app_over(app.places.clone());
    assert_eq!(again.orbit_as_set(Vec2::X), Vec2::X * -1.5);
    assert!((again.zoom_as_set(4.0) - 0.5).abs() < 1e-6);
    let settings = &again.settings;
    assert_eq!((settings.get(&AUTOSAVE_EVERY), settings.get(&AUTOSAVE_PAUSE)), (300.0, 5.0));
    assert!(settings.get(&DYNAMIC_RADIUS));
    assert!(again.lighting_shown());

    // As the application closes, however it was put up or away.
    let next = |app: &mut Hani| {
        update(app, Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())));
        app_over(app.places.clone()).lighting_shown()
    };
    update(&mut again, Message::SectionToggled(PanelSection::Lighting));
    assert!(!next(&mut again));
    update(&mut again, Message::SectionToggled(PanelSection::Lighting));
    assert!(next(&mut again));
    update(&mut again, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Paint)));
    update(&mut again, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Tool)));
    update(&mut again, Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)));
    assert!(again.lighting_shown() && next(&mut again));
    update(&mut again, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Tool)));
    assert!(!next(&mut again));
}
