// SPDX-License-Identifier: AGPL-3.0-only

//! The dock's Model tab (issue 270, piece 2): what is done to the bodies
//! themselves, in Sculpt, Transform and Print. Paint has its Layers tab in
//! the same place: LAYERS, FILM, COATS and VARNISH, in that order (issue
//! 270, piece 4). FILM is Pooling, Pooling reach and Sparkle, out of LAYERS
//! (`app/pooling.rs`); VARNISH is COATS' varnish, a panel of its own
//! (`app/coats.rs`).
//!
//! The six panels, in this order, and what each was made from:
//!
//! 1. STRUCTURE: BODIES' foot's verbs (add a body with its menu of shapes,
//!    delete, duplicate, merge down, split), and Group, Ungroup and Show
//!    all, each sending the message its key sends.
//! 2. COMBINE: BODIES' foot's boolean buttons (`app/booleans.rs`).
//! 3. RESHAPE: FORM's bulk and detail gain, and DEFORM under them.
//! 4. HOLLOW AND EXTRACT: FORM's shell, and EXTRACT under it.
//! 5. RESOLUTION: DETAIL's voxel.
//! 6. SIZE AND FACING: DETAIL's print size, and the facing
//!    (`app/facing.rs`), which was only on the cube's right click.
//!
//! WORKBENCH stood seventh, in Sculpt, until piece 3a took it to Sculpt's
//! Tool tab, beside the brush it tries (`app/tool_tab.rs`).
//!
//! A panel is on the tab in a workspace only where everything in it does
//! there what it does elsewhere (the lead's fifth decision); where not, it
//! is left out of that workspace rather than changed to fit:
//!
//! - STRUCTURE is not in Sculpt. *Add a body* arms the gizmo and lights the
//!   Transform tool when the tool in hand is Sculpt's (`PrimitiveAdded` in
//!   `app.rs`), and Sculpt's rail has no Transform. Until this piece the
//!   verbs were Transform's alone, so Sculpt loses nothing.
//! - RESHAPE is not in Print, where neither FORM nor DEFORM was.
//!
//! While a combining folder's chip asks for them, SOFT JOINS stands first,
//! on this tab in every workspace (Layers in Paint).

use iced::Element;
use iced::widget::{column, row};

use super::Hani;
use super::folds::Panel;
use crate::message::{Message, PanelSection, Workspace};
use crate::theme;

impl Hani {
    /// What is on the Model tab (Layers in Paint), in order, BODIES under
    /// it aside.
    pub(super) fn model_tab(&self, now: Workspace) -> Vec<Panel<'_>> {
        let mut panels = match now {
            Workspace::Paint => vec![
                // Which layer a stroke goes to is chosen here. See
                // `app/layers.rs`.
                self.layers_block(),
                // How films pool and flakes sparkle. See `app/pooling.rs`.
                self.film_block(),
                // The one-click coats, and the varnish coat after them. See
                // `app/coats.rs`.
                self.coats_block(),
                self.varnish_block(),
            ],
            Workspace::Sculpt => vec![
                self.combine_section(),
                self.reshape_section(),
                self.hollow_and_extract_section(),
                self.resolution_section(),
                self.size_and_facing_section(),
            ],
            Workspace::Transform => vec![
                self.structure_section(),
                self.combine_section(),
                self.reshape_section(),
                self.hollow_and_extract_section(),
                self.resolution_section(),
                self.size_and_facing_section(),
            ],
            Workspace::Print => vec![
                self.structure_section(),
                self.combine_section(),
                self.hollow_and_extract_section(),
                self.resolution_section(),
                self.size_and_facing_section(),
            ],
        };
        // Over them, while a combining folder's chip has asked: the soft
        // joins of its rows. See `app/booleans.rs`.
        if let Some(joins) = self.joins_block() {
            panels.insert(0, joins);
        }
        panels
    }

    fn structure_section(&self) -> Panel<'_> {
        self.section(PanelSection::Structure, || self.structure_panel())
    }

    fn combine_section(&self) -> Panel<'_> {
        // See `app/booleans.rs`.
        self.section(PanelSection::Combine, || self.boolean_verbs())
    }

    fn reshape_section(&self) -> Panel<'_> {
        self.section(PanelSection::Reshape, || {
            column![
                // See `form.rs`.
                self.form_panel(),
                crate::ui::sub_label("Deform"),
                // See `deform.rs`.
                self.deform_panel(),
            ]
            .spacing(theme::S2)
            .into()
        })
    }

    fn hollow_and_extract_section(&self) -> Panel<'_> {
        self.section(PanelSection::HollowAndExtract, || {
            column![
                // See `hollow.rs`.
                self.shell_row(),
                crate::ui::sub_label("Extract"),
                self.extract_panel(),
            ]
            .spacing(theme::S2)
            .into()
        })
    }

    fn resolution_section(&self) -> Panel<'_> {
        self.section(PanelSection::Resolution, || self.resolution_panel())
    }

    fn size_and_facing_section(&self) -> Panel<'_> {
        self.section(PanelSection::SizeAndFacing, || {
            column![
                self.print_size_panel(),
                // See `facing.rs`.
                self.facing_row(),
            ]
            .spacing(theme::S2)
            .into()
        })
    }

    /// STRUCTURE: the verbs on the active body, the folder's and the eyes',
    /// and the shapes `+` offers while its menu is open.
    fn structure_panel(&self) -> Element<'_, Message> {
        let verb = |label: &'static str, message: Message, tip: &'static str| {
            crate::ui::tip(crate::ui::button_secondary(label, Some(message)), tip)
        };
        let mut panel = column![
            self.body_verbs(),
            row![
                verb(
                    "Group",
                    Message::BodyGrouped,
                    "Put this body in a new folder (Ctrl G in Transform)"
                ),
                verb(
                    "Ungroup",
                    Message::BodyUngrouped,
                    "Dissolve the folder this body is in (Ctrl Shift G in Transform)"
                ),
                verb("Show all", Message::EveryBodyShown, "Every body's eye on (Ctrl Alt ,)"),
            ]
            .spacing(theme::S2),
        ]
        .spacing(theme::S2);
        if self.adding {
            panel = panel.push(self.primitive_choices());
        }
        panel.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::DockTab;

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn app() -> Hani {
        Hani::with_tablet(crate::tablet::Tablet::inert())
    }

    fn panels(app: &Hani) -> Vec<PanelSection> {
        app.model_tab(app.desk.now).iter().map(|panel| panel.which).collect()
    }

    /// Each workspace's Model tab, in the brief's order, less what is left
    /// out of it and said why in the module's head.
    #[test]
    fn each_workspace_has_its_model_panels_in_order() {
        use PanelSection::*;
        let wanted: [(Workspace, &[PanelSection]); 4] = [
            (Workspace::Sculpt, &[Combine, Reshape, HollowAndExtract, Resolution, SizeAndFacing]),
            (
                Workspace::Transform,
                &[Structure, Combine, Reshape, HollowAndExtract, Resolution, SizeAndFacing],
            ),
            // LAYERS and COATS until issue 270, piece 4; FILM and VARNISH
            // are made from them (LAYERS' pooling and sparkle, COATS'
            // varnish), each after the one it came out of.
            (Workspace::Paint, &[Layers, Film, Coats, Varnish]),
            (Workspace::Print, &[Structure, Combine, HollowAndExtract, Resolution, SizeAndFacing]),
        ];
        for (now, wanted) in wanted {
            let mut app = app();
            update(&mut app, Message::WorkspaceChosen(now));
            assert_eq!(panels(&app), wanted, "{now:?}");
            assert!(DockTab::of(now).contains(&DockTab::Model), "{now:?} has no Model tab");
        }
    }

    /// The messages STRUCTURE's Group, Ungroup and Show all send act in
    /// Print, where the keys for grouping are not let through
    /// (`Workspace::allows`): Group then Ungroup leaves the bodies as they
    /// were, and Show all turns every eye on. The messages are sent
    /// directly; that the buttons send them is not pressed here.
    #[test]
    fn group_ungroup_and_show_all_act_in_print() {
        let mut app = app();
        update(&mut app, Message::PrimitiveAdded(hani_core::PrimitiveKind::Cube));
        update(&mut app, Message::WorkspaceChosen(Workspace::Print));
        assert_eq!(panels(&app)[0], PanelSection::Structure);
        let nodes = app.doc.nodes().len();
        update(&mut app, Message::BodyGrouped);
        assert_eq!(app.doc.nodes().len(), nodes + 1, "Group made no folder in Print");
        update(&mut app, Message::BodyUngrouped);
        assert_eq!(app.doc.nodes().len(), nodes, "Ungroup left the folder in Print");

        let active = app.doc.active();
        update(&mut app, Message::BodyVisibilityToggled(active));
        assert!(app.doc.nodes().iter().any(|node| !node.visible), "nothing was hidden");
        update(&mut app, Message::EveryBodyShown);
        assert!(app.doc.nodes().iter().all(|node| node.visible), "Show all left one hidden");
    }

    /// A body added from STRUCTURE in Print stays in Print's tools. What
    /// holds Print's rail is `Hani::keep_to_the_mode` (`app/workspace.rs`,
    /// on `main` before this piece), which after every message takes up
    /// the mode's own first tool when the one lit is not the mode's; and
    /// the gizmo is armed only from Sculpt's tool. Nothing here is new: the
    /// test pins that rule for the new road to adding a body in Print.
    #[test]
    fn a_body_added_in_print_keeps_prints_rail() {
        let mut app = app();
        update(&mut app, Message::WorkspaceChosen(Workspace::Print));
        let before = app.doc.body_count();
        update(&mut app, Message::PrimitiveMenuToggled);
        update(&mut app, Message::PrimitiveAdded(hani_core::PrimitiveKind::Sphere));
        assert_eq!(app.doc.body_count(), before + 1, "no body was added in Print");
        assert!(
            Workspace::Print.tools().contains(&app.rail_lit()),
            "adding a body in Print lit {:?}",
            app.rail_lit()
        );
        assert!(app.gizmo.is_none(), "a gizmo was armed in Print");
    }
}
