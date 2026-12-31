// SPDX-License-Identifier: AGPL-3.0-only

//! How big the interface is drawn: by the screen, or as chosen.
//!
//! Asked for by the maintainer on 2026-11-27: "some buttons are really
//! small (like the little buttons by hierarchy) so I think we need some
//! kind of UI scaling based on screen size and density. We should use
//! rem/logical pixels to set size and provide preview of button sizes".
//!
//! # Logical pixels already, and one factor over them
//!
//! Every size in this application (`theme.rs`'s text sizes, spacing,
//! paddings and icon sizes, and every literal at a call site) is in iced's
//! logical pixels, which the operating system's own density factor turns
//! into physical ones. That is the "rem" asked for: a size relative to a
//! base the system sets. What was missing is a factor of the
//! application's own over it, for the screen whose system says 1.0 and is
//! a 27 inch 4K panel. iced multiplies its scale factor by the system's,
//! so this is that factor ([`Hani::interface_scale`], given to
//! `iced::application` in `main.rs`).
//!
//! # Auto
//!
//! The interface was laid out for a window of about 1280 by 900 logical
//! pixels on a 1080-line screen. *Auto* asks the monitor the window is on
//! how many lines it has at the system's own density, and draws at that
//! over 1080, in eighths, never smaller than 1 and never larger than 2: a
//! 4K screen at a system factor of 1 is drawn at 2, a 1440-line one at
//! 1.375, and one whose system already doubles is left as it is.
//!
//! # Choosing, and seeing before choosing
//!
//! A size chosen by hand is applied only with *Apply*. Until then the
//! *Preview* beside the slider draws a few of the application's controls
//! at the size chosen, so dragging the slider does not redraw the whole
//! window under the pointer that is dragging it. The choice is a setting
//! (`settings::INTERFACE_SCALE`), whose range is the slider's.

use iced::widget::{button, checkbox, column, container, row, slider, text};
use iced::{Alignment, Element, Length, Task};

use super::Hani;
use super::status::Status;
use crate::icon;
use crate::message::Message;
use crate::settings::INTERFACE_SCALE;
use crate::theme;

/// The lines of the screen the interface was laid out on.
const DESIGNED_LINES: f32 = 1080.0;

/// The interface's size: chosen, or by the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct UiScale {
    pub auto: bool,
    /// The factor chosen by hand, used when `auto` is off.
    pub chosen: f32,
    /// What the slider shows before Apply.
    pub pending: f32,
    /// The lines of the monitor the window is on, at the system's density,
    /// once it has been asked.
    pub lines: Option<f32>,
    /// Whether the monitor has been asked.
    pub asked: bool,
    /// The system's own factor for the window, which iced multiplies this
    /// application's by: 1 until it is heard.
    pub system: f32,
    /// The pixels to a logical pixel that the pictures kept were made at.
    pub pictures_at: f32,
}

impl Default for UiScale {
    fn default() -> Self {
        Self {
            auto: true,
            chosen: 1.0,
            pending: 1.0,
            lines: None,
            asked: false,
            system: 1.0,
            pictures_at: 1.0,
        }
    }
}

/// The factor for a monitor of `lines` lines: in eighths, 1 to 2.
pub fn auto_for(lines: f32) -> f32 {
    if !lines.is_finite() || lines <= 0.0 {
        return 1.0;
    }
    ((lines / DESIGNED_LINES * 8.0).round() / 8.0).clamp(1.0, 2.0)
}

impl UiScale {
    /// The factor the interface is drawn at.
    pub fn factor(&self) -> f32 {
        if self.auto { self.lines.map_or(1.0, auto_for) } else { self.chosen }
    }

    /// The size the setting says: a factor chosen, or none for Auto.
    pub fn of(setting: Option<f32>) -> Self {
        let mut scale = Self::default();
        scale.follow(setting);
        scale.pending = scale.chosen;
        scale
    }

    /// Take the setting as it now is: a factor chosen, or none for Auto,
    /// which leaves the last factor chosen for the slider to start from.
    fn follow(&mut self, setting: Option<f32>) {
        self.auto = setting.is_none();
        if let Some(factor) = setting {
            self.chosen = factor;
        }
    }
}

/// How big the interface is drawn.
#[derive(Debug, Clone, PartialEq)]
pub enum ScaleMessage {
    /// The monitor's height in logical pixels, as iced gives it, or none.
    MonitorMeasured(Option<f32>),
    /// The system's own factor for the window: pixels to a logical pixel,
    /// before this application's, as the window was asked or was rescaled.
    SystemMeasured(f32),
    AutoToggled(bool),
    /// The slider moved: shown in the preview, not yet applied.
    Previewed(f32),
    Applied,
    /// Back to Auto.
    Reset,
}

impl Hani {
    /// The factor iced draws the interface at, over the system's own.
    pub fn interface_scale(&self) -> f32 {
        self.ui_scale.factor()
    }

    /// The pixels a picture of `logical` logical pixels is made at to be one
    /// to one with the screen: iced stretches a texture and does not make it
    /// again, and it multiplies the interface's factor by the system's, so a
    /// picture made at the interface's alone is soft wherever the system's is
    /// not 1. The system's is heard when the window is asked and when it is
    /// rescaled; until then it is 1.
    pub fn picture_pixels(&self, logical: usize) -> usize {
        let per = self.ui_scale.factor() * self.ui_scale.system;
        (logical as f32 * per).ceil().max(1.0) as usize
    }

    /// Ask the monitor its size, once, when there is a window to ask about.
    pub(super) fn ask_the_monitor(&mut self) -> Task<Message> {
        if self.ui_scale.asked {
            return Task::none();
        }
        self.ui_scale.asked = true;
        Task::batch([
            iced::window::latest().and_then(iced::window::monitor_size).map(|size| {
                Message::Scale(ScaleMessage::MonitorMeasured(size.map(|size| size.height)))
            }),
            iced::window::latest()
                .and_then(iced::window::scale_factor)
                .map(|factor| Message::Scale(ScaleMessage::SystemMeasured(factor))),
        ])
    }

    pub(super) fn scale_changed(&mut self, message: ScaleMessage) {
        let scale = &mut self.ui_scale;
        match message {
            // iced gives the monitor in logical pixels at the factor the
            // window is drawn at, which includes this one: undone here, so
            // Auto does not chase its own tail.
            ScaleMessage::MonitorMeasured(height) => {
                let drawn_at = scale.factor();
                scale.lines = height.map(|height| height * drawn_at);
                if scale.auto {
                    scale.pending = scale.factor();
                }
            }
            ScaleMessage::SystemMeasured(factor) => {
                if factor.is_finite() && factor > 0.0 {
                    scale.system = factor;
                }
            }
            ScaleMessage::AutoToggled(on) => {
                let chosen = (!on).then(|| scale.factor());
                if let Some(factor) = chosen {
                    scale.pending = factor;
                }
                self.keep_scale(chosen);
            }
            ScaleMessage::Previewed(factor) => {
                scale.pending = (factor * 20.0).round() / 20.0;
            }
            ScaleMessage::Applied => {
                let pending = scale.pending;
                self.keep_scale(Some(pending));
            }
            ScaleMessage::Reset => {
                *scale = UiScale {
                    lines: scale.lines,
                    asked: scale.asked,
                    system: scale.system,
                    pictures_at: scale.pictures_at,
                    ..UiScale::default()
                };
                scale.pending = scale.factor();
                self.keep_scale(None);
            }
        }
        // The pictures kept were made for the pixels there were: when those
        // change they are of no use at the new ones, and are let go.
        let per = self.ui_scale.factor() * self.ui_scale.system;
        if (per - self.ui_scale.pictures_at).abs() > 1e-3 {
            self.ui_scale.pictures_at = per;
            self.pictures.paints.forget();
        }
    }

    /// Make the setting `chosen` (none for Auto), draw at what the store
    /// then holds, which is `chosen` held to the setting's range, and write
    /// it.
    fn keep_scale(&mut self, chosen: Option<f32>) {
        self.settings.set(&INTERFACE_SCALE, chosen);
        self.ui_scale.follow(self.settings.get(&INTERFACE_SCALE));
        self.keep_settings();
        let factor = self.ui_scale.factor();
        self.status = Status::told(if self.ui_scale.auto {
            format!("interface size: auto, {:.0}%", factor * 100.0)
        } else {
            format!("interface size: {:.0}%", factor * 100.0)
        });
    }

    /// The Preferences block: Auto, the slider, Apply, and the preview.
    pub(super) fn scale_block(&self) -> Element<'_, Message> {
        let scale = &self.ui_scale;
        let send = |message: ScaleMessage| Message::Scale(message);
        let auto_label = match scale.lines {
            Some(lines) => format!("Auto, by the screen ({:.0}%)", auto_for(lines) * 100.0),
            None => "Auto, by the screen".to_string(),
        };
        let pending = scale.pending;
        let applied = scale.factor();
        let differs = (pending - applied).abs() > 0.001;
        column![
            checkbox(scale.auto)
                .label(auto_label)
                .on_toggle(move |on| send(ScaleMessage::AutoToggled(on)))
                .text_size(theme::LABEL_SIZE),
            row![
                text("Size").size(theme::LABEL_SIZE).color(theme::TEXT_DIM),
                slider(INTERFACE_SCALE.range().clone(), pending, move |factor| {
                    send(ScaleMessage::Previewed(factor))
                })
                .step(0.05_f32)
                .width(Length::Fill),
                text(format!("{:.0}%", pending * 100.0))
                    .size(theme::LABEL_SIZE)
                    .width(Length::Fixed(40.0)),
            ]
            .spacing(theme::S2)
            .align_y(Alignment::Center),
            preview(pending / applied.max(0.01)),
            row![
                crate::ui::button_secondary(
                    "Apply",
                    differs.then_some(send(ScaleMessage::Applied))
                ),
                crate::ui::button_secondary("Reset to auto", Some(send(ScaleMessage::Reset))),
            ]
            .spacing(theme::S2),
        ]
        .spacing(theme::S2)
        .into()
    }
}

/// A few of the application's controls drawn `relative` times the size
/// the interface is drawn at now: what they will look like at the size on
/// the slider.
fn preview<'a>(relative: f32) -> Element<'a, Message> {
    let at = |size: f32| size * relative;
    let pad = |padding: iced::Padding| iced::Padding {
        top: padding.top * relative,
        right: padding.right * relative,
        bottom: padding.bottom * relative,
        left: padding.left * relative,
    };
    // The hierarchy's own buttons, made by what makes them (`ui.rs`), so
    // that the preview cannot draw them another way: it did, and its icons
    // were smaller than the interface's at every size.
    let icon_button =
        |name: icon::IconName, lit: bool, tip: &'static str| -> Element<'static, Message> {
            crate::ui::icon_button(name, tip).lit(lit).scale(relative).into()
        };
    let sample = column![
        text("Preview").size(at(theme::HEADING_SIZE)).color(theme::TEXT_MUTE),
        row![
            icon_button(icon::IconName::Explode, false, "Explode, as it will look"),
            icon_button(icon::IconName::Solo, true, "Show only the active body, as it will look"),
            icon_button(icon::IconName::SeeThrough, false, "See-through, as it will look"),
            crate::ui::tip(
                button(text("Save as new…").size(at(theme::LABEL_SIZE)))
                    .padding(pad(theme::PAD_BUTTON))
                    .style(theme::tool_button),
                "Save as new, as it will look"
            ),
        ]
        .spacing(at(theme::S2))
        .align_y(Alignment::Center),
        row![
            text("Radius").size(at(theme::LABEL_SIZE)).color(theme::TEXT_DIM),
            container(text("3.00 mm").size(at(theme::LABEL_SIZE)))
                .padding(pad(theme::PAD_FIELD))
                .style(theme::panel),
        ]
        .spacing(at(theme::S2))
        .align_y(Alignment::Center),
    ]
    .spacing(at(theme::S2));
    container(sample).padding(theme::S3).width(Length::Fill).style(theme::panel).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::{app_of_its_own, app_over};

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn app() -> Hani {
        Hani::with_tablet(crate::tablet::Tablet::inert())
    }

    #[test]
    fn auto_draws_a_big_screen_bigger_in_eighths_and_never_smaller() {
        for (lines, factor) in [
            (720.0, 1.0),
            (1080.0, 1.0),
            (1440.0, 1.375),
            (1600.0, 1.5),
            (2160.0, 2.0),
            (2880.0, 2.0),
            (f32::NAN, 1.0),
            (0.0, 1.0),
        ] {
            assert_eq!(auto_for(lines), factor, "{lines} lines");
        }
    }

    #[test]
    fn auto_is_not_fooled_by_its_own_factor() {
        let mut app = app();
        update(&mut app, Message::Scale(ScaleMessage::MonitorMeasured(Some(2160.0))));
        assert_eq!(app.interface_scale(), 2.0);
        // Asked again with the window now drawn at 2, the same monitor
        // reads 1080 logical lines: still a 2160-line screen.
        update(&mut app, Message::Scale(ScaleMessage::MonitorMeasured(Some(1080.0))));
        assert_eq!(app.interface_scale(), 2.0);
    }

    #[test]
    fn a_size_is_only_applied_with_apply_and_reset_goes_back_to_auto() {
        let mut app = app();
        update(&mut app, Message::Scale(ScaleMessage::MonitorMeasured(Some(1080.0))));
        update(&mut app, Message::Scale(ScaleMessage::AutoToggled(false)));
        update(&mut app, Message::Scale(ScaleMessage::Previewed(1.52)));
        assert_eq!(app.interface_scale(), 1.0, "the slider resized the window before Apply");
        assert_eq!(app.ui_scale.pending, 1.5, "the slider is not held to twentieths");
        drop(app.scale_block());
        update(&mut app, Message::Scale(ScaleMessage::Applied));
        assert_eq!(app.interface_scale(), 1.5);
        assert!(app.status.contains("150%"), "{}", app.status);
        update(&mut app, Message::Scale(ScaleMessage::Reset));
        assert!(app.ui_scale.auto);
        assert_eq!(app.interface_scale(), 1.0);
    }

    /// A size applied is the size the application starts at the next time,
    /// Auto chosen again is Auto the next time, and a fresh folder is Auto.
    #[test]
    fn a_size_applied_is_the_size_at_the_next_start() {
        let mut app = app_of_its_own();
        assert!(app.ui_scale.auto, "a fresh folder is not Auto");
        update(&mut app, Message::Scale(ScaleMessage::Previewed(1.25)));
        update(&mut app, Message::Scale(ScaleMessage::Applied));
        let places = app.places.clone();
        drop(app);
        let mut app = app_over(places.clone());
        assert!(!app.ui_scale.auto);
        assert_eq!(app.interface_scale(), 1.25);
        assert_eq!(app.ui_scale.pending, 1.25, "the slider does not start at the size kept");
        update(&mut app, Message::Scale(ScaleMessage::AutoToggled(true)));
        drop(app);
        assert!(app_over(places).ui_scale.auto, "Auto was not kept");
    }

    /// A size beyond the slider's ends is held to them when it is applied,
    /// by the one range the setting has.
    #[test]
    fn a_size_applied_is_held_to_the_sliders_range() {
        let mut app = app();
        app.ui_scale.pending = 9.0;
        update(&mut app, Message::Scale(ScaleMessage::Applied));
        assert_eq!(app.interface_scale(), *INTERFACE_SCALE.range().end());
    }

    /// A picture of our own is made at the pixels the screen has: the
    /// interface's factor times the system's, which iced multiplies together
    /// (the factor alone was soft wherever the system's was not 1); and when
    /// those change the pictures kept are let go and made again, so a size
    /// chosen over and over does not keep a set of every paint for each.
    #[test]
    fn pictures_are_made_at_the_screens_pixels_and_made_again_when_they_change() {
        use crate::paint_index::Kind;
        let mut app = app();
        assert_eq!(app.picture_pixels(22), 22, "a system factor of 1 until it is heard");
        update(&mut app, Message::Scale(ScaleMessage::SystemMeasured(2.0)));
        assert_eq!(app.picture_pixels(22), 44);
        update(&mut app, Message::Scale(ScaleMessage::SystemMeasured(0.0)));
        assert_eq!(app.picture_pixels(22), 44, "nonsense is not heard");
        // A picture kept at 44, and the size taken to 1.5 (66 pixels) and
        // back: the same size again is made afresh, not the one kept before.
        let made = |app: &Hani| {
            let gloss = hani_core::paint::Finish::Gloss;
            app.pictures.paints.of_paint([10, 20, 30], Kind::Paint, false, gloss, 44, 0.0)
        };
        let before = made(&app);
        assert_eq!(made(&app).id(), before.id(), "it was not kept");
        update(&mut app, Message::Scale(ScaleMessage::AutoToggled(false)));
        update(&mut app, Message::Scale(ScaleMessage::Previewed(1.5)));
        update(&mut app, Message::Scale(ScaleMessage::Applied));
        assert_eq!(app.picture_pixels(22), 66, "1.5 times 2");
        update(&mut app, Message::Scale(ScaleMessage::Previewed(1.0)));
        update(&mut app, Message::Scale(ScaleMessage::Applied));
        assert_eq!(app.picture_pixels(22), 44);
        let after = made(&app);
        assert_ne!(after.id(), before.id(), "the pictures were not let go");
    }

    /// A brush's tile, a model on an insert brush's button and the paint
    /// designer's preview are each made at the pixels they have on the
    /// screen, and again when those change; asked for again at the same, they
    /// are not (issue 258). They were made at one size and stretched.
    #[test]
    fn tiles_models_and_the_designer_are_pictured_at_the_screens_pixels() {
        use super::super::insert_brushes::{PICTURE_HEIGHT, PICTURE_WIDTH};
        use super::super::models::simple_shapes;
        use super::super::{designer, studio::SWATCH_HEIGHT, swatch};
        use iced::widget::image::Handle;
        let of = |handle: Handle| match handle {
            Handle::Rgba { width, height, .. } => (width as usize, height as usize),
            other => panic!("not pixels: {other:?}"),
        };
        let mut app = app();
        update(&mut app, Message::Designer(crate::app::DesignerMessage::New));
        let preset = super::super::presets::core()[0].clone();
        let model = simple_shapes()[0];
        let mut before = None;
        for (chosen, system, per) in [(1.0, 1.0, 1.0), (1.5, 1.0, 1.5), (1.0, 2.0, 2.0)] {
            update(&mut app, Message::Scale(ScaleMessage::AutoToggled(false)));
            update(&mut app, Message::Scale(ScaleMessage::Previewed(chosen)));
            update(&mut app, Message::Scale(ScaleMessage::Applied));
            update(&mut app, Message::Scale(ScaleMessage::SystemMeasured(system)));
            let at = |logical: usize| (logical as f32 * per).ceil() as usize;
            let designed = app.painting.designer.as_ref().expect("open");
            let tile = app.tile_picture(&preset).handle;
            assert_eq!(of(tile.clone()), swatch::size(at(SWATCH_HEIGHT)), "a tile at {per}");
            assert_eq!(of(tile.clone()).1, at(SWATCH_HEIGHT));
            let button = of(app.model_picture(model).expect("a picture"));
            assert_eq!(button, (at(PICTURE_WIDTH), at(PICTURE_HEIGHT)), "a model at {per}");
            let across = at(designer::PICTURE);
            assert_eq!(of(app.designed_picture(designed)), (across, across), "designer at {per}");
            let again = app.tile_picture(&preset).handle;
            assert_eq!(again.id(), tile.id(), "a tile made again at {per}");
            assert_ne!(before, Some(tile.id()));
            before = Some(tile.id());
        }
    }
}
