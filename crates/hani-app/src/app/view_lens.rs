// SPDX-License-Identifier: AGPL-3.0-only

//! The view's lens: the field of view the user sets, and the switch
//! between a perspective and an orthographic view (issue 416).
//!
//! Asked for by the maintainer on 2026-12-15: "We need a setting for
//! perspective adjustment, and a toggle to turn it on / off (
//! perspective/orthographic projection )".
//!
//! # A setting of the application, not of the document
//!
//! Two settings on the store (`settings::FIELD_OF_VIEW`,
//! `settings::PERSPECTIVE`), as the interface's size is: a project file
//! keeps where the camera is and which way it looks, and nothing of how the
//! view is projected. What it keeps of the distance is the reference
//! lens's (`OrbitCamera::reference_distance`), so a file opens the same
//! size at its target under any field of view.
//!
//! The angle is kept as the degrees it was set to, whole or not: 37.5 is
//! 37.5 at the next start. It is written when its number is let go or
//! entered, and not at each degree of a drag (a write is synced and renamed
//! into place: `docs/PERFORMANCE.md`, "A write of the settings"); the
//! switch and its key are written as they are thrown.
//!
//! # A change of angle is a dolly
//!
//! The camera moves along its axis by the ratio of the tangents of the half
//! angles, so what is at the target keeps its size on the screen and only
//! how much nearer things loom changes (`OrbitCamera::set_lens`).
//!
//! # Perspective off keeps the size at the target
//!
//! An orthographic view is as high as the perspective one is at its
//! target, and the camera does not move: turned back on, the view is the
//! one that was left. What is half drawn when it is thrown is taken out of
//! the hand (`app/dropped_drag.rs`): a stroke is finished as letting go
//! finishes it, a line of a cut or of Part is dropped, since its points
//! were taken through the other projection. A drag of the gizmo goes on,
//! pinned again to where the pointer is (`Hani::publish_camera`); a turn or
//! a pan goes on as it was.

use crate::ui::Spec;
use iced::Element;

use super::Hani;
use crate::camera::{Lens, OrbitCamera};
use crate::message::Message;
use crate::settings::{
    Described, FIELD_OF_VIEW, FreeLetter, PERSPECTIVE, PERSPECTIVE_KEY, Settings,
};

/// What the field of view can be: its setting's range.
fn degrees_spec() -> Spec {
    Spec::degrees(FIELD_OF_VIEW.range().clone())
}

/// The lens the settings hold.
pub(super) fn kept(settings: &Settings) -> Lens {
    Lens::of_degrees(settings.get(&FIELD_OF_VIEW)).orthographic(!settings.get(&PERSPECTIVE))
}

/// The switch's tip, before the key that throws it.
const PERSPECTIVE_TIP: &str =
    "Farther things drawn smaller. Off: orthographic, every depth drawn the same size";

/// Why the field of view is greyed in an orthographic view.
const NO_ANGLE: &str = "An orthographic view has no angle: turn Perspective on";

/// The view's lens, from the View menu.
#[derive(Debug, Clone, PartialEq)]
pub enum LensMessage {
    /// The field of view, in degrees, as the number is dragged or typed:
    /// set, and owed a write.
    FieldOfView(f32),
    /// The field of view's number let go, or entered: the setting written.
    Kept,
    /// The Perspective switch: on, a perspective view; off, orthographic.
    Perspective(bool),
    /// The key: the other projection.
    Flipped,
    /// The letter of that key, chosen.
    KeyChosen(crate::settings::FreeLetter),
}

impl Hani {
    /// One message of the View menu's lens.
    pub(super) fn lens_changed(&mut self, message: LensMessage) {
        match message {
            LensMessage::FieldOfView(degrees) => {
                let lens = Lens { fov_y: Lens::of_degrees(degrees).fov_y, ..self.camera.lens() };
                if lens == self.camera.lens() {
                    return;
                }
                self.camera.set_lens(lens);
                self.look_through_the_lens();
                // Owed, and written when the number is let go or entered
                // (`LensMessage::Kept`): dragged, this is sent once a whole
                // degree, 81 at most from end to end.
                self.settings.set(&FIELD_OF_VIEW, degrees);
            }
            LensMessage::Kept => {
                self.keep_settings();
            }
            LensMessage::Perspective(on) => self.project(!on),
            LensMessage::Flipped => self.project(!self.camera.orthographic),
            LensMessage::KeyChosen(letter) => {
                self.settings.set(&PERSPECTIVE_KEY, letter);
                self.keep_settings();
            }
        }
    }

    /// What the key `character` does to the lens: the other projection, for
    /// the letter chosen, bare or with Shift.
    pub(super) fn lens_key(
        &self,
        character: &str,
        modifiers: iced::keyboard::Modifiers,
    ) -> Option<Message> {
        let bare = !modifiers.command() && !modifiers.alt();
        (bare && self.settings.get(&PERSPECTIVE_KEY).is(character))
            .then_some(Message::Lens(LensMessage::Flipped))
    }

    /// The application opening under the kept `lens`: its angle and its
    /// projection, with the starting ball, `ball_mm` from its middle to its
    /// surface, framed through it.
    pub(super) fn open_under(&mut self, lens: Lens, ball_mm: f32) {
        // Before the distance, which a change of angle moves.
        self.camera.set_lens(lens);
        self.camera.distance =
            OrbitCamera::framing_through(self.camera.target, ball_mm, lens).distance;
        self.publish_camera();
    }

    /// Orthographic or not. What is half drawn is ended first, while the
    /// camera is still the one it was drawn through.
    fn project(&mut self, orthographic: bool) {
        if orthographic == self.camera.orthographic {
            return;
        }
        self.end_a_drag_through_the_lens();
        self.camera.set_lens(self.camera.lens().orthographic(orthographic));
        self.look_through_the_lens();
        self.settings.set(&PERSPECTIVE, !orthographic);
        self.keep_settings();
    }

    /// The camera has another lens. What is under a pointer that has not
    /// moved is not what was, away from the target, and the brush's ring
    /// and the next turn of the wheel go by it.
    fn look_through_the_lens(&mut self) {
        self.publish_camera();
        if let Some(at) = self.cursor {
            self.refresh_hover(at);
        }
        self.refresh_overlay();
    }

    /// The View menu's lens: the switch, and the field of view in degrees,
    /// greyed while the view is orthographic.
    pub(super) fn lens_controls(&self) -> Element<'_, Message> {
        let lens = self.camera.lens();
        let key = self.settings.get(&PERSPECTIVE_KEY);
        let switch = crate::ui::tip(
            iced::widget::checkbox(!lens.orthographic)
                .label("Perspective")
                .on_toggle(|on| Message::Lens(LensMessage::Perspective(on)))
                .text_size(crate::theme::TEXT_SIZE_SMALL),
            format!("{PERSPECTIVE_TIP} ({key})"),
        );
        let bound = iced::widget::row![
            iced::widget::text("Perspective key")
                .size(crate::theme::TEXT_SIZE_SMALL)
                .color(crate::theme::TEXT_DIM)
                .width(iced::Length::Fill),
            crate::ui::tip(
                iced::widget::pick_list(FreeLetter::all(), Some(key), |letter| {
                    Message::Lens(LensMessage::KeyChosen(letter))
                })
                .text_size(crate::theme::TEXT_SIZE_SMALL),
                "The key that switches Perspective, of the letters no other shortcut has",
            ),
        ]
        .align_y(iced::Alignment::Center);
        iced::widget::column![switch, bound, self.lens_angle()].spacing(crate::theme::S2).into()
    }

    /// The field of view's number, greyed while the view is orthographic:
    /// it can be live again in this workspace (issue 333).
    pub(super) fn lens_angle(&self) -> crate::ui::Number<'_> {
        let lens = self.camera.lens();
        let degrees = lens.degrees();
        crate::ui::number(
            &self.drafts,
            FIELD_OF_VIEW.key(),
            "Field of view",
            degrees,
            degrees_spec(),
            |degrees| Message::Lens(LensMessage::FieldOfView(degrees)),
        )
        .on_release(Message::Lens(LensMessage::Kept))
        .tip("How wide the view looks, top to bottom: wider looms more, narrower flattens")
        .greyed(lens.orthographic.then_some(NO_ANGLE))
    }
}

#[cfg(test)]
mod tests {
    use super::super::MODEL_RADIUS_MM;
    use super::super::test_support::*;
    use super::*;
    use glam::Vec2;

    /// The application opens under the lens it kept: its angle, its
    /// projection, and the starting ball framed through it. A fresh folder
    /// is the reference lens, in perspective.
    #[test]
    fn the_application_opens_under_the_kept_lens() {
        for orthographic in [false, true] {
            let mut app = app_of_its_own();
            assert_eq!(app.camera.lens(), Lens::default(), "a fresh folder");
            update(&mut app, Message::Lens(LensMessage::FieldOfView(30.0)));
            update(&mut app, Message::Lens(LensMessage::Kept));
            update(&mut app, Message::Lens(LensMessage::Perspective(!orthographic)));
            let places = app.places.clone();
            drop(app);
            let app = app_over(places);
            let lens = Lens::of_degrees(30.0).orthographic(orthographic);
            assert_eq!(app.camera.lens(), lens);
            let framed = OrbitCamera::framing_through(app.camera.target, MODEL_RADIUS_MM, lens);
            assert_eq!(app.camera.distance, framed.distance, "orthographic {orthographic}");
        }
    }

    /// An angle between two whole degrees is kept as it was set, and not
    /// rounded for the file: 37.5 came back 38.
    #[test]
    fn an_angle_between_degrees_is_kept_whole() {
        let mut app = app_of_its_own();
        update(&mut app, Message::Lens(LensMessage::FieldOfView(37.5)));
        update(&mut app, Message::Lens(LensMessage::Kept));
        let places = app.places.clone();
        drop(app);
        let app = app_over(places);
        assert_eq!(app.settings.get(&FIELD_OF_VIEW), 37.5);
        assert_eq!(app.camera.lens(), Lens::of_degrees(37.5));
    }

    /// A step of the number's slider owes the write and does not make it:
    /// the file is written when the slider is let go, once, and at a close
    /// with it still held.
    #[test]
    fn a_drag_of_the_angle_is_written_when_it_is_let_go() {
        let mut app = app_of_its_own();
        let on_disk = |app: &Hani| Settings::load(&app.places).get(&FIELD_OF_VIEW);
        for degrees in [46.0, 47.0, 48.0] {
            update(&mut app, Message::Lens(LensMessage::FieldOfView(degrees)));
        }
        assert_eq!(on_disk(&app), *FIELD_OF_VIEW.default(), "written at a step of the drag");
        assert!(app.settings.owes());
        update(&mut app, Message::Lens(LensMessage::Kept));
        assert_eq!(on_disk(&app), 48.0, "not written when the number was let go");
        update(&mut app, Message::Lens(LensMessage::FieldOfView(52.0)));
        drop(app.flush_settings());
        assert_eq!(on_disk(&app), 52.0, "a close with the angle owed did not write it");
    }

    /// The number is drawn under the setting's key and with its range.
    #[test]
    fn the_angles_number_is_the_settings() {
        let app = app();
        let drawn = crate::ui::numbers_drawn_by(|| drop(app.lens_controls()));
        let number = drawn
            .iter()
            .find(|number| number.key == FIELD_OF_VIEW.key())
            .expect("the field of view is not drawn under its setting's key");
        assert_eq!(number.spec.range(), *FIELD_OF_VIEW.range());
    }

    /// The switch and the key: Perspective off is an orthographic view the
    /// size the perspective one was at its target, with the number greyed;
    /// O turns it back on, and the view is the one that was left.
    #[test]
    fn perspective_off_and_on_by_the_switch_and_the_key() {
        let mut app = app();
        update(&mut app, Message::Lens(LensMessage::FieldOfView(30.0)));
        let (before, height) = (app.camera.view_projection(1.5), app.camera.half_height());
        assert!(!app.lens_angle().is_greyed());
        update(&mut app, Message::Lens(LensMessage::Perspective(false)));
        assert!(app.camera.orthographic && app.lens_angle().is_greyed());
        let drawn = crate::ui::numbers_drawn_by(|| app.lens_controls());
        assert_eq!(drawn[0].said, Some(NO_ANGLE), "greyed, it does not say why");
        assert_eq!(app.camera.half_height(), height);
        key_down(&mut app, "o");
        assert!(!app.camera.orthographic);
        assert_eq!(app.camera.view_projection(1.5), before);
        key_down(&mut app, "O");
        assert!(app.camera.orthographic);
        assert!((app.camera.lens().degrees() - 30.0).abs() < 1.0e-3, "the angle was lost");
    }

    /// The key is the user's to choose, of the letters no other shortcut
    /// has: the one chosen throws the switch and O no longer does, the tip
    /// and the card of shortcuts name it, and the next start has it. A
    /// chord of it throws nothing, and a file that names another
    /// shortcut's letter is O.
    #[test]
    fn the_key_that_throws_the_switch_can_be_chosen() {
        let mut app = app_of_its_own();
        let letters = FreeLetter::all();
        let named = |letter: &FreeLetter| letter.to_string();
        assert!(letters.iter().any(|letter| named(letter) == "O"), "{letters:?}");
        assert!(!letters.iter().any(|letter| named(letter) == "F"), "F frames: {letters:?}");
        let k = letters.into_iter().find(|letter| named(letter) == "K").expect("K is free");
        update(&mut app, Message::Lens(LensMessage::KeyChosen(k)));
        let mut app = app_over(app.places.clone());
        key_down(&mut app, "o");
        assert!(!app.camera.orthographic, "O still throws it");
        assert!(app.lens_key("k", iced::keyboard::Modifiers::COMMAND).is_none());
        key_down(&mut app, "K");
        assert!(app.camera.orthographic, "the key chosen throws nothing");
        crate::ui::DRAWN_TIPS.with(|tips| tips.borrow_mut().clear());
        drop(app.lens_controls());
        let tips = crate::ui::DRAWN_TIPS.with(|tips| tips.take());
        assert!(tips.iter().any(|tip| tip.ends_with("(K)")), "{tips:?}");
        assert!(
            app.shortcuts_in(false).iter().any(|(key, what)| key == "K" && what.contains("orthog"))
        );
        assert_eq!(PERSPECTIVE_KEY.read("f"), "o");
        assert_eq!(PERSPECTIVE_KEY.read("kk"), "o");
    }

    /// The switch thrown in the middle of a stroke finishes the stroke as
    /// letting go would: what comes after is not a stroke drawn through
    /// two projections.
    #[test]
    fn the_switch_thrown_mid_stroke_finishes_the_stroke() {
        let mut app = app();
        let middle = centre_of_viewport();
        press(&mut app, middle);
        app.on_pointer(crate::message::PointerEvent::Moved {
            position: iced::Vector::new(middle.x + 20.0, middle.y),
            size: SIZE,
        });
        assert!(app.drag.is_some(), "the press did not start a stroke");
        update(&mut app, Message::Lens(LensMessage::Perspective(false)));
        assert!(app.drag.is_none(), "the stroke went on through the other projection");
        assert!(app.unsaved, "the stroke was not finished");
        release(&mut app);
    }

    /// The View menu's number sets the field of view, and the camera
    /// dollies: the target stays where it is and the same size on the
    /// screen, and a point beside it a millimetre to the right is as many
    /// pixels from it as before.
    #[test]
    fn the_field_of_view_changes_and_the_target_keeps_its_size() {
        let mut app = app();
        let size = Vec2::new(SIZE.x, SIZE.y);
        let across = |app: &Hani| {
            let at = |point| {
                let clip =
                    app.camera.view_projection(size.x / size.y) * glam::Vec3::extend(point, 1.0);
                Vec2::new(clip.x, clip.y) / clip.w * size * 0.5
            };
            at(app.camera.target + app.camera.right() * 10.0) - at(app.camera.target)
        };
        let (before, target) = (across(&app), app.camera.target);
        for degrees in [10.0, 25.0, 60.0, 90.0, 45.0] {
            update(&mut app, Message::Lens(LensMessage::FieldOfView(degrees)));
            assert!((app.camera.lens().degrees() - degrees).abs() < 1.0e-3);
            assert_eq!(app.camera.target, target, "the target moved at {degrees} degrees");
            let now = across(&app);
            assert!(
                (now - before).length() < 1.0e-2,
                "10 mm at the target was {before} px and is {now} px at {degrees} degrees"
            );
        }
        // Out of range is held to it.
        update(&mut app, Message::Lens(LensMessage::FieldOfView(200.0)));
        assert!((app.camera.lens().degrees() - 90.0).abs() < 1.0e-3);
    }

    /// The closest the camera may come is the same view of a detail at
    /// every field of view: the height of the view at the target at the
    /// floor does not change with the angle.
    #[test]
    fn the_zoom_floor_and_ceiling_follow_the_angle() {
        let mut app = app();
        let reference = (app.camera.min_distance(), app.camera.max_distance());
        let at_reference = (
            reference.0 * (app.camera.fov_y * 0.5).tan(),
            reference.1 * (app.camera.fov_y * 0.5).tan(),
        );
        for degrees in [10.0, 30.0, 60.0, 90.0] {
            update(&mut app, Message::Lens(LensMessage::FieldOfView(degrees)));
            let tan = (app.camera.fov_y * 0.5).tan();
            let (floor, ceiling) =
                (app.camera.min_distance() * tan, app.camera.max_distance() * tan);
            assert!(
                (floor - at_reference.0).abs() < at_reference.0 * 1.0e-4,
                "the floor sees {floor} mm at {degrees} degrees and {} at 45",
                at_reference.0
            );
            assert!(
                (ceiling - at_reference.1).abs() < at_reference.1 * 1.0e-4,
                "the ceiling sees {ceiling} mm at {degrees} degrees and {} at 45",
                at_reference.1
            );
        }
    }

    /// The View menu draws the number and the switch, each with its tip.
    #[test]
    fn the_view_menu_has_the_field_of_view() {
        let app = app();
        crate::ui::DRAWN_TIPS.with(|tips| tips.borrow_mut().clear());
        drop(app.top_menu_panel_in(crate::app::TopMenu::View, false));
        let tips = crate::ui::DRAWN_TIPS.with(|tips| tips.take());
        assert!(
            tips.iter().any(|tip| tip.starts_with("How wide the view looks")),
            "no field of view in the View menu: {tips:?}"
        );
        assert!(
            tips.iter().any(|tip| *tip == format!("{PERSPECTIVE_TIP} (O)")),
            "no Perspective switch: {tips:?}"
        );
    }

    /// An angle typed into the field and entered is kept, as the slider's
    /// and the switch's are: what the file holds reads back as it (review
    /// of pull request 417, T2).
    #[test]
    fn an_angle_typed_and_entered_is_kept() {
        let mut app = app_of_its_own();
        let on_disk = |app: &Hani| kept(&Settings::load(&app.places));
        let typing = app.lens_angle().typing("30");
        update(&mut app, typing);
        let entered = app.lens_angle().submitted();
        update(&mut app, entered);
        assert!((app.camera.lens().degrees() - 30.0).abs() < 1.0e-3, "{:?}", app.camera.lens());
        assert_eq!(on_disk(&app), app.camera.lens(), "the angle entered was not written");
        update(&mut app, Message::Lens(LensMessage::Perspective(false)));
        assert_eq!(on_disk(&app), Lens::of_degrees(30.0).orthographic(true));
    }

    /// A project file keeps the distance the reference lens would stand
    /// at, so a file saved under one field of view opens the same size at
    /// its target under another.
    #[test]
    fn a_saved_view_opens_the_same_size_under_another_angle() {
        let mut app = app();
        update(&mut app, Message::Lens(LensMessage::FieldOfView(20.0)));
        app.camera.zoom_by(0.6);
        let (seen, view) = (app.camera.half_height(), app.current_view());
        update(&mut app, Message::Lens(LensMessage::FieldOfView(80.0)));
        app.apply_view(&view);
        let now = app.camera.half_height();
        assert!(
            (now - seen).abs() < seen * 1.0e-4,
            "the view was {seen} mm high at the target and opened {now} mm high"
        );
        assert!((app.camera.lens().degrees() - 80.0).abs() < 1.0e-3);
    }
}
