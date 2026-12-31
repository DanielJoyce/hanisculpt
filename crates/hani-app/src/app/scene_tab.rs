// SPDX-License-Identifier: AGPL-3.0-only

//! The dock's Scene tab, in every workspace (issue 270, piece 2): how the
//! model is lit and shown, none of which is the model.
//!
//! - LIGHTING, which was first in the Inspector of every workspace
//!   (`app/lighting.rs`);
//! - UNPAINTED MATERIAL, taken out of LIGHTING's foot;
//! - REFERENCES, which was in Sculpt's and Transform's Inspector and is in
//!   Paint and Print now too (`app/references.rs`);
//! - DISPLAY, the View menu's switches as controls. The menu keeps them:
//!   each control here sends the message its switch there sends, and reads
//!   the same state, so the two cannot disagree.
//!
//! The View menu's *Lighting* switch is not in DISPLAY: it shows a panel,
//! LIGHTING above it, rather than setting how the model is drawn.

use iced::Element;
use iced::widget::{checkbox, column};

use super::Hani;
use super::folds::Panel;
use crate::app::{MaskMessage, OutlinerMessage, OverhangMessage, PanelSection, ViewMessage};
use crate::message::Message;
use crate::theme;

impl Hani {
    /// What is on the Scene tab, in order, BODIES under it aside.
    pub(super) fn scene_tab(&self) -> Vec<Panel<'_>> {
        vec![
            self.lighting_section(),
            self.unpainted_material_section(),
            // See `references.rs`.
            self.section(PanelSection::References, || self.references_panel()),
            self.section(PanelSection::Display, || self.display_panel()),
        ]
    }

    /// DISPLAY: what the View menu switches, as controls.
    fn display_panel(&self) -> Element<'_, Message> {
        let switch =
            |label: &'static str, on: bool, message: Message, tip: Option<&'static str>| {
                crate::ui::tip_maybe(
                    checkbox(on)
                        .label(label)
                        .on_toggle(move |_| message.clone())
                        .text_size(theme::LABEL_SIZE),
                    tip,
                )
            };
        column![
            switch(
                "Paint",
                self.show_paint,
                Message::View(ViewMessage::PaintToggled),
                Some("Draw the paint, or the bare material")
            ),
            switch(
                "Creases",
                self.show_cavity,
                Message::View(ViewMessage::CavityToggled),
                Some("Darken the creases and hollows")
            ),
            switch(
                "Overhangs",
                self.overhang.shown,
                Message::Overhang(OverhangMessage::Shown(!self.overhang.shown)),
                Some("Mark what would print over air")
            ),
            switch("Mask", self.show_mask, Message::Mask(MaskMessage::ShownToggled), None),
            switch(
                "Pictures in the bodies list",
                self.thumbnails,
                Message::Outliner(OutlinerMessage::ThumbnailsToggled),
                None
            ),
            switch(
                "Frame stats",
                self.stats_open,
                Message::View(ViewMessage::StatsToggled),
                Some("How long each frame takes to draw")
            ),
        ]
        .spacing(theme::S2)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{DockTab, MaskMessage, OutlinerMessage, Workspace, WorkspaceMessage};

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn app() -> Hani {
        Hani::with_tablet(crate::tablet::Tablet::inert())
    }

    /// The Scene tab is in every workspace, with the same four panels in
    /// the same order.
    #[test]
    fn every_workspace_has_the_same_scene() {
        for now in Workspace::ALL {
            let mut app = app();
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(now)));
            assert!(DockTab::of(now).contains(&DockTab::Scene), "{now:?} has no Scene tab");
            let panels: Vec<_> = app.scene_tab().iter().map(|panel| panel.which).collect();
            assert_eq!(
                panels,
                [
                    PanelSection::Lighting,
                    PanelSection::UnpaintedMaterial,
                    PanelSection::References,
                    PanelSection::Display
                ],
                "{now:?}"
            );
        }
    }

    /// Each of DISPLAY's switches, pressed on the dock as drawn, sends its
    /// own message and no other, in every workspace, found by its label and
    /// never by where it stands. Overhangs sends the state it turns to, so
    /// it is pressed both ways. The fault the reviewer of pull request 344
    /// made by hand (Creases wired to Paint's switch) is what this is for.
    #[test]
    fn each_of_displays_switches_sends_its_own() {
        if super::super::pressing::stands_down("DISPLAY's switches") {
            return;
        }
        for now in Workspace::ALL {
            let mut app = app();
            update(&mut app, Message::Workspace(WorkspaceMessage::Chosen(now)));
            update(&mut app, Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Scene)));
            if !app.expanded[PanelSection::Display as usize] {
                update(&mut app, Message::SectionToggled(PanelSection::Display));
            }
            let press = |app: &Hani, label: &str| {
                super::super::pressing::Screen::of(app.dock()).press(label)
            };
            let said = press(&app, "Paint");
            assert!(
                matches!(said[..], [Message::View(ViewMessage::PaintToggled)]),
                "{now:?}: Paint {said:?}"
            );
            let said = press(&app, "Creases");
            assert!(
                matches!(said[..], [Message::View(ViewMessage::CavityToggled)]),
                "{now:?}: Creases {said:?}"
            );
            let said = press(&app, "Mask");
            assert!(
                matches!(said[..], [Message::Mask(MaskMessage::ShownToggled)]),
                "{now:?}: Mask {said:?}"
            );
            let said = press(&app, "Pictures in the bodies list");
            assert!(
                matches!(said[..], [Message::Outliner(OutlinerMessage::ThumbnailsToggled)]),
                "{now:?}: Pictures {said:?}"
            );
            let said = press(&app, "Frame stats");
            assert!(
                matches!(said[..], [Message::View(ViewMessage::StatsToggled)]),
                "{now:?}: Frame stats {said:?}"
            );
            for _ in 0..2 {
                let shown = app.overhang.shown;
                let said = press(&app, "Overhangs");
                assert!(
                    matches!(said[..], [Message::Overhang(OverhangMessage::Shown(to))] if to != shown),
                    "{now:?}: Overhangs {said:?} with them shown {shown}"
                );
                for message in said {
                    update(&mut app, message);
                }
                assert_ne!(app.overhang.shown, shown, "{now:?}: Overhangs did not turn");
            }
        }
    }
}
