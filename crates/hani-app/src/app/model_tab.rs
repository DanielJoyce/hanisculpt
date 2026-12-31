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
//! - RESHAPE is not in Print, where neither FORM nor DEFORM was.
//!
//! STRUCTURE is in Sculpt too, every verb with it, and shut there until it
//! is opened (issue 345). A body added in Sculpt keeps the tool in hand,
//! whose rail has no Transform; the body is moved in Transform.
//! `PrimitiveAdded` (`app/outliner.rs`) arms the gizmo only outside Sculpt. Its arm
//! is refused with no folder in hand (its note says why) and goes through
//! onto the folder with one, so in Sculpt with a folder in hand that
//! condition is what keeps the brush in hand. In Transform with the gizmo
//! up, the new body comes under it by the re-arm after every message.
//!
//! While a combining folder's chip asks for them, SOFT JOINS stands first,
//! on this tab in every workspace (Layers in Paint).

use iced::Element;
use iced::widget::{column, row};

use super::Hani;
use super::folds::Panel;
use crate::app::OutlinerMessage;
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
                self.structure_section(),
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
                    Message::Outliner(OutlinerMessage::Grouped),
                    "In a new folder  Ctrl G in Transform"
                ),
                verb(
                    "Ungroup",
                    Message::Outliner(OutlinerMessage::Ungrouped),
                    "The folder this body is in  Ctrl Shift G in Transform"
                ),
                verb(
                    "Show all",
                    Message::Outliner(OutlinerMessage::EveryBodyShown),
                    "Every body's eye on  Ctrl Alt ,"
                ),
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
    use super::super::Tool;
    use super::*;
    use crate::app::OutlinerMessage;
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
            (
                Workspace::Sculpt,
                &[Structure, Combine, Reshape, HollowAndExtract, Resolution, SizeAndFacing],
            ),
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
        update(
            &mut app,
            Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
        );
        update(&mut app, Message::WorkspaceChosen(Workspace::Print));
        assert_eq!(panels(&app)[0], PanelSection::Structure);
        let nodes = app.doc.nodes().len();
        update(&mut app, Message::Outliner(OutlinerMessage::Grouped));
        assert_eq!(app.doc.nodes().len(), nodes + 1, "Group made no folder in Print");
        update(&mut app, Message::Outliner(OutlinerMessage::Ungrouped));
        assert_eq!(app.doc.nodes().len(), nodes, "Ungroup left the folder in Print");

        let active = app.doc.active();
        update(&mut app, Message::Outliner(OutlinerMessage::VisibilityToggled(active)));
        assert!(app.doc.nodes().iter().any(|node| !node.visible), "nothing was hidden");
        update(&mut app, Message::Outliner(OutlinerMessage::EveryBodyShown));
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
        update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveMenuToggled));
        update(
            &mut app,
            Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Sphere)),
        );
        assert_eq!(app.doc.body_count(), before + 1, "no body was added in Print");
        assert!(
            Workspace::Print.tools().contains(&app.rail_lit()),
            "adding a body in Print lit {:?}",
            app.rail_lit()
        );
        assert!(app.gizmo.is_none(), "a gizmo was armed in Print");
    }

    /// A body added in Transform from STRUCTURE, pressed on the dock, comes
    /// under the gizmo, as before issue 345 (the re-arm in `update_once`);
    /// with a part in hand the part stays in hand. No test pinned this
    /// before; it is here so that the mend for Sculpt cannot reach
    /// Transform unseen.
    #[test]
    fn a_body_added_in_transform_comes_under_the_gizmo() {
        if super::super::pressing::stands_down("a body added in Transform") {
            return;
        }
        let shapes = Workspace::Transform.palette_places().expect("the Add group").start;
        for part in [false, true] {
            let mut app = structure_open_in(Workspace::Transform);
            if part {
                update(
                    &mut app,
                    Message::Studio(crate::message::StudioMessage::PresetChosen(shapes)),
                );
                assert!(app.holding_a_part(), "no part in hand");
            }
            let before = app.doc.body_count();
            for message in press_tip(&app, "Add a body") {
                update(&mut app, message);
            }
            for message in press(&app, "Cube") {
                update(&mut app, message);
            }
            assert_eq!(app.doc.body_count(), before + 1, "no body was added, part {part}");
            assert!(Workspace::Transform.tools().contains(&app.rail_lit()));
            if part {
                // The part stays in hand, so Transform keeps Sculpt's tool
                // under it (`keep_to_the_mode`), as it did before.
                assert!(app.holding_a_part(), "the add put the part down");
            } else {
                assert_eq!(app.tool, Tool::Transform);
                assert!(app.gizmo.is_some(), "the new body has no gizmo");
            }
        }
    }

    /// The Model tab of `now`, with STRUCTURE open.
    fn structure_open_in(now: Workspace) -> Hani {
        let mut app = app();
        update(&mut app, Message::WorkspaceChosen(now));
        update(&mut app, Message::DockTabChosen(DockTab::Model));
        if !app.expanded[PanelSection::Structure as usize] {
            update(&mut app, Message::SectionToggled(PanelSection::Structure));
        }
        app
    }

    /// What pressing the words `label` on the dock sends.
    fn press(app: &Hani, label: &str) -> Vec<Message> {
        super::super::pressing::Screen::of(app.dock()).press(label)
    }

    /// What pressing the icon whose tip is `tip` on the dock sends.
    fn press_tip(app: &Hani, tip: &str) -> Vec<Message> {
        super::super::pressing::Screen::of(app.dock()).press_tip(tip)
    }

    /// Each of STRUCTURE's verbs, pressed on the dock as drawn, sends its
    /// own message and no other, in every workspace that has it: the icons
    /// found by their tips, the words by their words, never by where they
    /// stand in the row. Delete is greyed with one body and sends nothing,
    /// and is live with two. The fault the reviewer of pull request 344
    /// made by hand (Group wired to Ungroup) is what this is for.
    #[test]
    fn each_of_structures_verbs_sends_its_own() {
        if super::super::pressing::stands_down("STRUCTURE's verbs") {
            return;
        }
        use hani_core::PrimitiveKind;
        for now in [Workspace::Sculpt, Workspace::Transform, Workspace::Print] {
            let mut app = structure_open_in(now);
            assert_eq!(app.doc.body_count(), 1, "{now:?}");
            let said = |app: &Hani, tip: &str| press_tip(app, tip);
            // On one screen, a live press before the greyed one, so that
            // Delete's nothing is its greying and not a press that reached
            // nothing (the review of pull request 362, T2).
            let mut screen = super::super::pressing::Screen::of(app.dock());
            assert!(matches!(
                screen.press_tip("Add a body")[..],
                [Message::Outliner(OutlinerMessage::PrimitiveMenuToggled)]
            ));
            let delete = screen.press_tip("Delete this body");
            assert!(delete.is_empty(), "{now:?}: Delete of the last body sent {delete:?}");
            drop(screen);
            assert!(
                matches!(
                    said(&app, "Duplicate")[..],
                    [Message::Outliner(OutlinerMessage::Duplicated)]
                ),
                "{now:?}"
            );
            let merge = said(&app, "Merge into the body below");
            assert!(
                matches!(merge[..], [Message::Outliner(OutlinerMessage::MergedDown)]),
                "{now:?}: {merge:?}"
            );
            let split = said(&app, "Split into its separate pieces");
            assert!(
                matches!(split[..], [Message::Outliner(OutlinerMessage::Split)]),
                "{now:?}: {split:?}"
            );
            assert!(
                matches!(press(&app, "Group")[..], [Message::Outliner(OutlinerMessage::Grouped)]),
                "{now:?}"
            );
            assert!(
                matches!(
                    press(&app, "Ungroup")[..],
                    [Message::Outliner(OutlinerMessage::Ungrouped)]
                ),
                "{now:?}"
            );
            assert!(
                matches!(
                    press(&app, "Show all")[..],
                    [Message::Outliner(OutlinerMessage::EveryBodyShown)]
                ),
                "{now:?}"
            );

            update(&mut app, Message::Outliner(OutlinerMessage::PrimitiveMenuToggled));
            for kind in PrimitiveKind::ALL {
                let added = press(&app, kind.label());
                assert!(
                    matches!(added[..], [Message::Outliner(OutlinerMessage::PrimitiveAdded(sent))] if sent == kind),
                    "{now:?}: {} sent {added:?}",
                    kind.label()
                );
            }
            update(&mut app, Message::Outliner(OutlinerMessage::Duplicated));
            assert_eq!(app.doc.body_count(), 2, "{now:?}");
            assert!(
                matches!(
                    said(&app, "Delete this body")[..],
                    [Message::Outliner(OutlinerMessage::Deleted)]
                ),
                "{now:?}"
            );
        }
    }

    /// STRUCTURE is shut in Sculpt until it is opened, and open in
    /// Transform (the lead's decision on issue 345).
    #[test]
    fn structure_starts_shut_in_sculpt() {
        let shut = |now: Workspace| {
            let mut app = app();
            update(&mut app, Message::WorkspaceChosen(now));
            let panels = app.model_tab(now);
            let structure = panels
                .iter()
                .find(|panel| panel.which == PanelSection::Structure)
                .expect("STRUCTURE is on the tab");
            !structure.open
        };
        assert!(shut(Workspace::Sculpt), "STRUCTURE starts open in Sculpt");
        assert!(!shut(Workspace::Transform), "STRUCTURE starts shut in Transform");
    }

    /// A body added in Sculpt from STRUCTURE, pressed on the dock, keeps
    /// the brush in hand: no gizmo, no Transform tool lit on a rail that
    /// has none, and BODIES opens on it. So too with the mask, the cut, or
    /// a shape to bake in in hand, which stays in hand. The maintainer, of
    /// issue 345: "they will need to switch to transform to move it
    /// around."
    ///
    /// And so with a folder in hand, made and taken up by presses on the
    /// dock (Group on STRUCTURE, then the folder's row in BODIES; the
    /// review of pull request 362, H1).
    #[test]
    fn a_body_added_in_sculpt_keeps_the_tool_in_hand() {
        if super::super::pressing::stands_down("a body added in Sculpt") {
            return;
        }
        let shapes = Workspace::Transform.palette_places().expect("the Add group").start;
        let mut cases = Vec::new();
        for tool in [Tool::Sculpt, Tool::Mask, Tool::Cut] {
            cases.push((tool, false, false));
            cases.push((tool, false, true));
        }
        cases.push((Tool::Sculpt, true, false));
        for (tool, part, folder) in cases {
            let mut app = structure_open_in(Workspace::Sculpt);
            if folder {
                take_up_a_new_folder(&mut app);
            }
            update(&mut app, Message::ToolChanged(tool));
            assert_eq!(
                app.group_gizmo.folder_in_hand.is_some(),
                folder,
                "{tool:?}: the folder in hand, {folder}, was not as made"
            );
            if part {
                update(
                    &mut app,
                    Message::Studio(crate::message::StudioMessage::PresetChosen(shapes)),
                );
                assert!(app.holding_a_part(), "no shape to bake in in hand");
            }
            assert_eq!(app.tool, tool);
            if app.expanded[PanelSection::Bodies as usize] {
                update(&mut app, Message::SectionToggled(PanelSection::Bodies));
            }
            let lit = app.rail_lit();
            let before = app.doc.body_count();
            for message in press_tip(&app, "Add a body") {
                update(&mut app, message);
            }
            for message in press(&app, "Sphere") {
                update(&mut app, message);
            }
            let case = format!("{tool:?}, folder {folder}");
            assert_eq!(app.doc.body_count(), before + 1, "no body was added, {case}");
            assert_eq!(app.tool, tool, "adding a body in Sculpt put down the tool, {case}");
            assert_eq!(app.rail_lit(), lit, "adding a body lit {:?}, {case}", app.rail_lit());
            assert!(Workspace::Sculpt.tools().contains(&app.rail_lit()));
            assert!(app.gizmo.is_none(), "a gizmo was armed in Sculpt, {case}");
            assert!(app.expanded[PanelSection::Bodies as usize], "BODIES stayed shut, {case}");
            assert_eq!(app.holding_a_part(), part, "the shape in hand, {part}, was not kept");
        }
    }

    /// Group pressed on STRUCTURE, then the new folder's row pressed in
    /// BODIES on the same tab, so that the folder is in hand as a user
    /// takes it up. BODIES is left as it was found.
    fn take_up_a_new_folder(app: &mut Hani) {
        let said = press(app, "Group");
        assert!(
            matches!(said[..], [Message::Outliner(OutlinerMessage::Grouped)]),
            "Group sent {said:?}"
        );
        for message in said {
            update(app, message);
        }
        let name =
            app.doc.nodes().iter().find(|node| !node.is_body()).map(|node| node.name.clone());
        let name = name.expect("Group made no folder");
        let was_open = app.expanded[PanelSection::Bodies as usize];
        if !was_open {
            update(app, Message::SectionToggled(PanelSection::Bodies));
        }
        let said = press(app, &name);
        assert!(
            matches!(said[..], [Message::Outliner(OutlinerMessage::Selected(_))]),
            "the row {name:?} sent {said:?}"
        );
        for message in said {
            update(app, message);
        }
        if !was_open {
            update(app, Message::SectionToggled(PanelSection::Bodies));
        }
        assert!(app.group_gizmo.folder_in_hand.is_some(), "the folder's row put no folder in hand");
    }
}
