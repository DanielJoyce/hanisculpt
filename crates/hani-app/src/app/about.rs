// SPDX-License-Identifier: AGPL-3.0-only

//! About: what this build is, where it runs and what it was built with.
//!
//! Asked for by the maintainer on 2026-11-27: "add an about screen, move
//! build and platform and feature flags compiled with to that, all
//! non-help info goes there, and in help and about, use the logo. You can
//! use the simple icon logo in help, use the full logo with HaniSculpt in
//! the about screen". The version, the build and the licence were lines
//! at the foot of the Help menu, under its actions; they are here now,
//! with the platform, the profile and the features it was compiled with,
//! under the lockup. Opened from the Help menu, closed by its button or
//! Escape. The licence is read from it, on a page of its own
//! (`app/licence.rs`), and the crates' licences are a link beside that.

use iced::widget::{button, column, container, row, space, text};
use iced::{Alignment, Element, Length};

use super::Hani;
use super::top_card::Page;
use crate::app::LinkMessage;
use crate::message::Message;
use crate::theme;

/// What the Graphics line says while the adapter is being asked for.
const ASKING: &str = "asking…";

/// The Updates line: the build on offer, or that there is none.
pub(super) fn updates_line(offer: Option<&crate::update::Offer>) -> String {
    offer
        .map_or_else(|| "None available".to_string(), |offer| format!("{} available", offer.name()))
}

/// Where this build runs: the operating system and the processor, or a
/// browser.
pub(super) fn platform() -> String {
    if cfg!(target_arch = "wasm32") {
        "a web browser (WebAssembly)".to_string()
    } else {
        format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
    }
}

/// How it was compiled: the profile, and each of the application's own
/// features with whether it is in.
pub(super) fn compiled_with() -> Vec<(&'static str, bool)> {
    vec![("debug assertions", cfg!(debug_assertions)), ("uinput", cfg!(feature = "uinput"))]
}

impl Hani {
    /// About opened or closed. The first time it opens, iced is asked which
    /// adapter the window is drawn with (`app/adapter.rs`).
    pub(super) fn about_changed(&mut self, open: bool) -> iced::Task<Message> {
        match open {
            true => self.open_page(Page::About),
            false => self.close_page(Page::About),
        }
        if open && self.graphics.is_none() {
            // Asked once: while the answer is on its way the line says so,
            // and a second opening does not ask again.
            self.graphics = Some(ASKING.to_string());
            return super::adapter::asked();
        }
        iced::Task::none()
    }

    /// The card, over everything below it.
    pub(super) fn about_card(&self) -> Element<'_, Message> {
        let label = |label: &'static str| {
            text(label).size(theme::LABEL_SIZE).color(theme::TEXT_DIM).width(Length::Fixed(140.0))
        };
        let line = |of: &'static str, value: String| {
            row![label(of), text(value).size(theme::LABEL_SIZE).color(theme::TEXT)]
                .spacing(theme::S3)
        };
        let link = |words: &'static str, pressed: Message, tip: &'static str| {
            crate::ui::tip(
                button(text(words).size(theme::LABEL_SIZE).color(theme::ACCENT_HOT))
                    .padding(0)
                    .style(theme::section_heading)
                    .on_press(pressed),
                tip,
            )
        };
        let features = compiled_with()
            .into_iter()
            .map(|(name, on)| format!("{name} {}", if on { "on" } else { "off" }))
            .collect::<Vec<_>>()
            .join(", ");
        let mut facts = column![
            line("Version", env!("CARGO_PKG_VERSION").to_string()),
            line("Build", super::build_label()),
            line("Platform", platform()),
            crate::ui::tip(
                line("Graphics", self.graphics.clone().unwrap_or_else(|| ASKING.to_string())),
                "The adapter the window is drawn with, and its backend",
            ),
            line("Compiled with", features),
            row![
                label("Licence"),
                link("AGPL-3.0-only", Message::Licence(true), "Read the licence"),
                link(
                    "Third-party notices",
                    Message::Link(LinkMessage::Opened(crate::links::NOTICES.to_string())),
                    "The licences of the crates, the fonts and the paint index, in the repository",
                ),
            ]
            .spacing(theme::S3),
        ]
        .spacing(theme::S2);
        // Asked for by the maintainer on 2026-11-28: "Updates should just
        // say None Available". How fresh the last check is stays in the
        // diagnostics (`update::outcome_line`).
        facts = facts.push(line("Updates", updates_line(self.offer.as_ref())));
        let card = container(
            column![
                row![space().width(Length::Fill), crate::ui::close_button(Message::About(false))],
                container(crate::logo::lockup(120.0)).center_x(Length::Fill),
                facts,
                link(
                    crate::links::REPOSITORY.trim_start_matches("https://"),
                    Message::Link(LinkMessage::Opened(crate::links::REPOSITORY.to_string())),
                    "The source, the releases and the issues",
                ),
            ]
            .spacing(theme::S4)
            .align_x(Alignment::Start),
        )
        .padding(theme::S5)
        .max_width(560.0)
        .style(theme::menu_card);
        super::cards::modal_layer(card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::{escape, update};

    /// Opened from the Help menu's message and closed by its own; Escape
    /// closes it too; the card is drawn while it is open.
    #[test]
    fn about_opens_closes_and_escapes() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        app.page = None;
        update(&mut app, Message::About(true));
        assert_eq!(app.page, Some(Page::About));
        drop(app.about_card());
        update(&mut app, Message::About(false));
        assert_eq!(app.page, None);
        update(&mut app, Message::About(true));
        escape(&mut app);
        assert_eq!(app.page, None);
    }

    /// With nothing on offer the Updates line says so and nothing more.
    #[test]
    fn with_no_update_the_line_says_none_available() {
        assert_eq!(updates_line(None), "None available");
    }

    /// The first opening asks for the adapter and says so on the card until
    /// it is named; a second opening does not ask again.
    #[test]
    fn about_asks_for_the_adapter_once() {
        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        assert_eq!(app.graphics, None);
        update(&mut app, Message::About(true));
        assert_eq!(app.graphics.as_deref(), Some(ASKING));
        update(&mut app, Message::GraphicsNamed("Radeon RX 7600 (Vulkan)".to_string()));
        drop(app.about_card());
        update(&mut app, Message::About(false));
        update(&mut app, Message::About(true));
        assert_eq!(app.graphics.as_deref(), Some("Radeon RX 7600 (Vulkan)"));
    }

    /// Opening About asks iced which adapter the window is drawn with, and
    /// asks nothing else: no task of its own makes an instance to ask again
    /// (issue 507). What iced answers names the line.
    #[test]
    fn opening_about_asks_iced_for_the_windows_adapter() {
        use iced_runtime::Action;
        use iced_runtime::futures::futures::StreamExt;
        use iced_runtime::system::{Action as System, Information};

        let mut app = Hani::with_tablet(crate::tablet::Tablet::inert());
        let asked = app.update(Message::About(true));
        let mut actions =
            iced_runtime::task::into_stream(asked).expect("opening About asked for nothing");
        let Some(Action::System(System::GetInformation(answer))) =
            pollster::block_on(actions.next())
        else {
            panic!("opening About did something other than ask iced for the window's adapter");
        };
        let information = Information {
            system_name: None,
            system_kernel: None,
            system_version: None,
            system_short_version: None,
            cpu_brand: String::new(),
            cpu_cores: None,
            memory_total: 0,
            memory_used: None,
            graphics_backend: "Vulkan".to_string(),
            graphics_adapter: "Radeon RX 7600".to_string(),
        };
        assert!(answer.send(information).is_ok(), "the question was dropped");
        let Some(Action::Output(named)) = pollster::block_on(actions.next()) else {
            panic!("iced's answer named nothing");
        };
        assert!(pollster::block_on(actions.next()).is_none(), "opening About asked more");
        update(&mut app, named);
        assert_eq!(app.graphics.as_deref(), Some("Radeon RX 7600 (Vulkan)"));
    }

    /// The platform names this machine's system, and the features name the
    /// application's own.
    #[test]
    fn the_platform_and_the_features_are_this_builds() {
        assert!(platform().contains(std::env::consts::OS));
        let features: Vec<&str> = compiled_with().into_iter().map(|(name, _)| name).collect();
        assert!(features.contains(&"uinput"));
        assert_eq!(
            compiled_with().into_iter().find(|(name, _)| *name == "debug assertions"),
            Some(("debug assertions", cfg!(debug_assertions)))
        );
    }
}
