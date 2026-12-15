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
//! Kept in `view.conf`, as the interface's size and the sketch's settings
//! are kept: a project file keeps where the camera is and which way it
//! looks, and nothing of how the view is projected. What it keeps of the
//! distance is the reference lens's (`OrbitCamera::reference_distance`),
//! so a file opens the same size at its target under any field of view.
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
//! one that was left. What is half drawn when it is thrown is ended as a
//! change of workspace ends it (`Hani::end_an_open_stroke`): a stroke is
//! finished as letting go finishes it, a line of a cut or of Part is
//! dropped, since its points were taken through the other projection. A
//! drag of the gizmo goes on, pinned again to where the pointer is
//! (`Hani::publish_camera`); a turn or a pan goes on as it was.

use iced::Element;

use super::{Hani, MODEL_RADIUS_MM};
use crate::camera::{FOV_DEGREES, Lens, OrbitCamera};
use crate::message::{LensMessage, Message};

/// The setting's file.
const FILE: &str = "view.conf";

/// The lens as kept, or the default: 45 degrees, in perspective.
pub(super) fn kept() -> Lens {
    if cfg!(test) {
        return Lens::default();
    }
    let text = crate::paths::config_file(FILE).and_then(|path| std::fs::read_to_string(path).ok());
    from_setting(text.as_deref().unwrap_or(""))
}

/// Read from the file's text. What is not understood is the default:
/// nonsense in the file does not stop the application.
pub(super) fn from_setting(text: &str) -> Lens {
    let mut lens = Lens::default();
    for (key, value) in crate::paths::entries(text) {
        if key == "field_of_view"
            && let Ok(degrees) = value.parse::<f32>()
        {
            lens.fov_y = Lens::of_degrees(degrees).fov_y;
        }
        if key == "perspective"
            && let Ok(on) = value.parse::<bool>()
        {
            lens.orthographic = !on;
        }
    }
    lens
}

/// The file's text for `lens`.
pub(super) fn setting(lens: &Lens) -> String {
    format!("field_of_view = {}\nperspective = {}\n", lens.degrees().round(), !lens.orthographic)
}

#[cfg(test)]
thread_local! {
    /// What [`keep`] would have written to the file, in a test, which
    /// writes none of the user's files.
    static WRITTEN: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

fn keep(lens: &Lens) -> Result<(), String> {
    #[cfg(test)]
    WRITTEN.with(|written| *written.borrow_mut() = Some(setting(lens)));
    if cfg!(test) || cfg!(target_arch = "wasm32") {
        return Ok(());
    }
    let path = crate::paths::config_file(FILE).ok_or("no settings directory")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|why| why.to_string())?;
    }
    std::fs::write(path, setting(lens)).map_err(|why| why.to_string())
}

/// The switch's tip.
pub(super) const PERSPECTIVE_TIP: &str =
    "Farther things drawn smaller. Off: orthographic, every depth drawn the same size (O)";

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
                self.publish_camera();
                self.refresh_overlay();
                // Kept at every change: typed and entered, the number sends
                // this and nothing after it. Dragged, it is sent once a
                // whole degree, 81 at most from end to end.
                self.keep_the_lens();
            }
            LensMessage::Perspective(on) => self.project(!on),
            LensMessage::Flipped => self.project(!self.camera.orthographic),
        }
    }

    /// The application opening under the kept `lens`: its angle and its
    /// projection, with the starting ball framed through it.
    pub(super) fn open_under(&mut self, lens: Lens) {
        self.camera.distance =
            OrbitCamera::framing_through(self.camera.target, MODEL_RADIUS_MM, lens).distance;
        self.camera.fov_y = lens.fov_y;
        self.camera.orthographic = lens.orthographic;
        self.publish_camera();
    }

    fn keep_the_lens(&mut self) {
        if let Err(why) = keep(&self.camera.lens()) {
            self.status = format!("the view's lens until the application closes: {why}");
        }
    }

    /// Orthographic or not. What is half drawn is ended first, while the
    /// camera is still the one it was drawn through.
    fn project(&mut self, orthographic: bool) {
        if orthographic == self.camera.orthographic {
            return;
        }
        self.end_an_open_stroke();
        self.camera.set_lens(self.camera.lens().orthographic(orthographic));
        self.publish_camera();
        self.refresh_overlay();
        self.keep_the_lens();
    }

    /// The View menu's lens: the switch, and the field of view in degrees,
    /// greyed while the view is orthographic.
    pub(super) fn lens_controls(&self) -> Element<'_, Message> {
        let lens = self.camera.lens();
        let switch = crate::ui::tip(
            iced::widget::checkbox(!lens.orthographic)
                .label("Perspective")
                .on_toggle(|on| Message::Lens(LensMessage::Perspective(on)))
                .text_size(crate::theme::TEXT_SIZE_SMALL),
            PERSPECTIVE_TIP,
        );
        iced::widget::column![switch, self.lens_angle()].spacing(crate::theme::S2).into()
    }

    /// The field of view's number, greyed while the view is orthographic:
    /// it can be live again in this workspace (issue 333).
    pub(super) fn lens_angle(&self) -> crate::ui::Number<'_> {
        let lens = self.camera.lens();
        let degrees = lens.degrees();
        crate::ui::number(
            &self.drafts,
            "view.field_of_view",
            "Field of view",
            degrees,
            FOV_DEGREES,
            |degrees| Message::Lens(LensMessage::FieldOfView(degrees)),
        )
        .step(1.0)
        .shown(format!("{degrees:.0}\u{b0}"))
        .tip("How wide the view looks, top to bottom: wider looms more, narrower flattens")
        .greyed(lens.orthographic)
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;
    use glam::Vec2;

    /// What the file keeps is what is read back; nonsense and what is out
    /// of range are the default and the nearest end.
    #[test]
    fn the_setting_reads_back_and_holds_to_its_range() {
        for degrees in [10.0_f32, 30.0, 45.0, 72.0, 90.0] {
            let lens = Lens::of_degrees(degrees);
            let read = from_setting(&setting(&lens));
            assert!((read.degrees() - degrees).abs() < 1.0e-3, "{degrees} read as {read:?}");
        }
        assert_eq!(from_setting(""), Lens::default());
        assert_eq!(from_setting("field_of_view = wide\n"), Lens::default());
        assert!((from_setting("field_of_view = 5\n").degrees() - 10.0).abs() < 1.0e-3);
        assert!((from_setting("field_of_view = 170\n").degrees() - 90.0).abs() < 1.0e-3);
        assert_eq!(Lens::of_degrees(f32::NAN), Lens::default());
        for degrees in [10.0_f32, 45.0, 90.0] {
            let lens = Lens::of_degrees(degrees).orthographic(true);
            assert_eq!(from_setting(&setting(&lens)), lens);
        }
        assert!(!from_setting("perspective = maybe\n").orthographic);
        assert!(from_setting("perspective = false\n").orthographic);
    }

    /// The application opens under the lens it kept: its angle, its
    /// projection, and the starting ball framed through it, the same
    /// height at its target orthographic as in perspective.
    #[test]
    fn the_application_opens_under_the_kept_lens() {
        for orthographic in [false, true] {
            let lens = Lens::of_degrees(30.0).orthographic(orthographic);
            let mut app = app();
            app.open_under(lens);
            assert_eq!(app.camera.lens(), lens);
            let framed = OrbitCamera::framing_through(app.camera.target, MODEL_RADIUS_MM, lens);
            assert_eq!(app.camera.distance, framed.distance, "orthographic {orthographic}");
        }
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
        assert_eq!(app.camera.half_height(), height);
        assert!(matches!(
            crate::viewport::shortcut("o", false, false, false),
            Some(Message::Lens(LensMessage::Flipped))
        ));
        update(&mut app, Message::Lens(LensMessage::Flipped));
        assert!(!app.camera.orthographic);
        assert_eq!(app.camera.view_projection(1.5), before);
        update(&mut app, Message::Lens(LensMessage::Flipped));
        assert!(app.camera.orthographic);
        assert!((app.camera.lens().degrees() - 30.0).abs() < 1.0e-3, "the angle was lost");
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

    /// The View menu draws the number, with a tip, and its release keeps
    /// it.
    #[test]
    fn the_view_menu_has_the_field_of_view() {
        let mut app = app();
        crate::ui::DRAWN_TIPS.with(|tips| tips.borrow_mut().clear());
        drop(app.top_menu_panel_in(crate::message::TopMenu::View, false));
        let tips = crate::ui::DRAWN_TIPS.with(|tips| tips.take());
        assert!(
            tips.iter().any(|tip| tip.starts_with("How wide the view looks")),
            "no field of view in the View menu: {tips:?}"
        );
        assert!(tips.iter().any(|tip| *tip == PERSPECTIVE_TIP), "no Perspective switch: {tips:?}");
        update(&mut app, Message::Lens(LensMessage::FieldOfView(30.0)));
        assert!(!app.status.contains("until the application closes"), "{}", app.status);
    }

    /// An angle typed into the field and entered is kept, as the slider's
    /// and the switch's are: what the file would hold reads back as it
    /// (review of pull request 417, T2).
    #[test]
    fn an_angle_typed_and_entered_is_kept() {
        let mut app = app();
        WRITTEN.with(|written| written.borrow_mut().take());
        update(&mut app, Message::FieldEdited("view.field_of_view", "30".to_string()));
        let entered = app.lens_angle().submitted();
        update(&mut app, entered);
        assert!((app.camera.lens().degrees() - 30.0).abs() < 1.0e-3, "{:?}", app.camera.lens());
        let written = WRITTEN.with(|written| written.borrow_mut().take()).expect("nothing kept");
        assert_eq!(from_setting(&written), app.camera.lens(), "{written}");
        update(&mut app, Message::Lens(LensMessage::Perspective(false)));
        let written = WRITTEN.with(|written| written.borrow_mut().take()).expect("nothing kept");
        assert_eq!(from_setting(&written), Lens::of_degrees(30.0).orthographic(true), "{written}");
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
