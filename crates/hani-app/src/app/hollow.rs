// SPDX-License-Identifier: AGPL-3.0-only

//! Shell and Extract: hollowing a body to a wall, and thickening the masked
//! part of its surface into a body of its own.
//!
//! `hani_core::shell` and `hani_core::extract` have the geometry. Here
//! are the rows that reach them: a *Shell* row and *Extract* under it, in
//! HOLLOW AND EXTRACT on the Model tab of Sculpt, Transform and Print
//! (issue 270, piece 2; FORM and EXTRACT in Sculpt before). Extract takes
//! the document's mask, which is painted in Sculpt and Paint.
//!
//! A shell is one undo entry holding the body as it was. An extract adds
//! the plate as a new row directly below the body and makes it the active
//! body. As a *New part* it leaves the body alone; *Peel off*, asked for by
//! the maintainer on 2026-11-26 beside the new part, also takes the plate's
//! material out of the body (`Volume::without`), so the two fit together.
//! Either is one undo entry.

use crate::ui::Spec;
use web_time::Instant;

use hani_core::extract::Extraction;
use hani_core::{Change, NodeId, Volume};
use iced::Element;
use iced::widget::{column, row};

use super::refused_tools;
use super::status::Status;
use super::{BodyInHand, Hani};
use crate::message::Message;
use crate::theme;

pub(super) const WALL_SPEC: Spec = Spec::millimetres(0.2..=20.0);
pub(super) const THICKNESS_SPEC: Spec = Spec::millimetres(0.1..=20.0);
/// How much of an extraction's thickness goes inward.
pub(super) const INWARD_SPEC: Spec = Spec::percent(0.0..=1.0);
pub(super) const OFFSET_SPEC: Spec = Spec::millimetres(-10.0..=10.0).signed();

/// What the application remembers for the two tools.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct HollowState {
    /// A shell's wall, in millimetres.
    pub wall_mm: f32,
    /// An extracted plate.
    pub extract: Extraction,
    /// Whether the plate is taken out of the body. Off by default: a new
    /// part and the body left as it was.
    pub peel: bool,
}

impl Default for HollowState {
    fn default() -> Self {
        Self {
            wall_mm: 1.5,
            extract: Extraction { thickness_mm: 1.0, inward: 0.0, offset_mm: 0.0, feathered: true },
            peel: false,
        }
    }
}

/// The shell and extract controls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HollowMessage {
    /// A shell's wall, in millimetres.
    WallChanged(f32),
    ShellApplied,
    /// An extracted plate's thickness, in millimetres.
    ThicknessChanged(f32),
    /// The share of the thickness that goes into the body, nought to one.
    InwardChanged(f32),
    /// How far the plate is moved out along the normal, in millimetres.
    OffsetChanged(f32),
    /// Whether the plate is taken out of the body (peeled off) or the body
    /// is left as it is.
    PeelChosen(bool),
    /// Whether the plate's thickness follows the mask.
    FeatheredChosen(bool),
    ExtractApplied,
}

impl Hani {
    pub(super) fn hollow_changed(&mut self, message: HollowMessage) {
        match message {
            HollowMessage::WallChanged(mm) => self.hollow.wall_mm = WALL_SPEC.held(mm),
            HollowMessage::ShellApplied => self.shell_active(),
            HollowMessage::ThicknessChanged(mm) => {
                self.hollow.extract.thickness_mm = THICKNESS_SPEC.held(mm);
            }
            HollowMessage::InwardChanged(share) => {
                self.hollow.extract.inward = INWARD_SPEC.held(share);
            }
            HollowMessage::OffsetChanged(mm) => {
                self.hollow.extract.offset_mm = OFFSET_SPEC.held(mm);
            }
            HollowMessage::PeelChosen(peel) => self.hollow.peel = peel,
            HollowMessage::FeatheredChosen(on) => self.hollow.extract.feathered = on,
            HollowMessage::ExtractApplied => self.extract_active(),
        }
    }

    /// Hollow the active body, as one undo entry, or say why not.
    fn shell_active(&mut self) {
        let started = Instant::now();
        let body = self.doc.active();
        let name = self.active_body_name();
        let wall = self.hollow.wall_mm;
        let shelled = match self.doc.active_volume().shelled(wall) {
            Ok(shelled) => shelled,
            Err(why) => {
                self.status =
                    Status::refused(format!("{name} not hollowed: {}", refused_tools::shell(why)));
                return;
            }
        };
        if self.swap_in(body, shelled, format!("hollowed {name}")) {
            self.status = Status::told(format!(
                "hollowed {name} to a {wall:.2} mm wall ({:.0} ms)",
                started.elapsed().as_secs_f64() * 1000.0
            ));
        }
    }

    /// Thicken the masked part of the active body into a new body.
    fn extract_active(&mut self) {
        let started = Instant::now();
        let source = self.doc.active();
        let name = self.active_body_name();
        let plate = match self.doc.active_volume().extracted(self.hollow.extract) {
            Ok(plate) => plate,
            Err(why) => {
                self.status = Status::refused(format!(
                    "nothing extracted from {name}: {}",
                    refused_tools::extract(why)
                ));
                return;
            }
        };
        let plate_name = hani_core::name_that_fits(&format!("{name} plate")).to_string();
        // Peeled off: the body loses what the plate took.
        let rest = self.hollow.peel.then(|| self.doc.active_volume().without(&plate));
        let took = started.elapsed().as_secs_f64() * 1000.0;
        let note = format!(
            "{} a {:.2} mm plate from {name} as {plate_name} ({took:.0} ms)",
            if self.hollow.peel { "peeled" } else { "extracted" },
            self.hollow.extract.thickness_mm
        );
        self.add_made_body_after(Some((source, rest)), plate_name, plate, note, true);
    }

    /// Add a body made by a tool, the revolve's (`revolve.rs`), at the end, as
    /// one undo entry, and make it active if it is `chosen`. Refused, with the
    /// reason on the status line, when the document is full or the memory
    /// ceiling has no room for it.
    pub(super) fn add_made_body(
        &mut self,
        name: String,
        volume: Volume,
        note: String,
        chosen: bool,
    ) -> Option<NodeId> {
        self.add_made_body_after(None, name, volume, note, chosen)
    }

    /// Whether the document is full, so that `name` cannot be added to it, and
    /// if so says so on the status line.
    pub(super) fn has_no_room_for(&mut self, name: &str) -> bool {
        let (held, what) = if self.doc.body_count() >= hani_core::MAX_BODIES {
            (self.doc.body_count(), "bodies")
        } else if self.doc.node_count() >= hani_core::MAX_NODES {
            (self.doc.node_count(), "rows")
        } else {
            return false;
        };
        self.status = Status::refused(format!(
            "could not add {name}: this document holds {held} {what}, which is the limit"
        ));
        true
    }

    /// [`Self::add_made_body`], directly below the body it was made from and at
    /// its depth when there is one, with what is left of that body where it
    /// changes, in the same undo entry. All that can refuse it is asked before
    /// anything is changed.
    fn add_made_body_after(
        &mut self,
        from: Option<(NodeId, Option<Volume>)>,
        name: String,
        volume: Volume,
        note: String,
        chosen: bool,
    ) -> Option<NodeId> {
        if self.has_no_room_for(&name) {
            return None;
        }
        let (beside, rest) = from.map_or((None, None), |(id, rest)| (Some(id), rest));
        let charged = |volume| hani_core::project::charged_body(volume).total();
        let becomes = charged(&volume) + rest.as_ref().map_or(0, charged);
        let was = beside.filter(|_| rest.is_some()).and_then(|id| self.doc.volume(id));
        let growth = becomes.saturating_sub(was.map_or(0, charged));
        if let Some(past) = self.room().past_the_ceiling(growth) {
            self.status = Status::refused(super::ceiling::past_words(&name, past));
            return None;
        }
        self.make_room_to_change(growth);
        let mut changes = Vec::new();
        if let (Some(source), Some(rest)) = (beside, rest) {
            let previous = self.doc.replace_volume(source, rest)?;
            let stale: Vec<hani_core::BrickCoord> = previous.brick_coords().collect();
            if let Some(landed) = self.doc.volume_mut(source) {
                landed.mark_where_it_was(stale);
            }
            self.thumbs.geometry_changed(source);
            changes.push(Change::WholeVolume { body: source, volume: Box::new(previous) });
        }
        let placed = beside.and_then(|id| {
            let at = self.doc.index_of(id)?;
            let depth = self.doc.node(id)?.depth();
            Some((at + 1, depth))
        });
        let (at, id) = match placed {
            Some((at, depth)) => (at, self.doc.insert_body(at, depth, name, volume)),
            None => {
                let id = self.doc.add_body(name, volume);
                (self.doc.node_count() - 1, id)
            }
        };
        // The source's planes, or its own middle. See `app/symmetry_frame.rs`.
        match beside {
            Some(source) => self.frame_from(id, source),
            None => self.frame_at_middle(id),
        }
        changes.push(Change::NodeAdded { at, id });
        let in_hand = self.doc.active();
        if chosen {
            self.body_picked();
            self.select_body_saying(id, note);
        } else {
            self.status = Status::told(note);
        }
        let name = format!("added {}", self.body_name(id));
        self.commit(hani_core::Entry::new(changes), BodyInHand::Was(in_hand), name);
        self.remesh_dirty();
        self.refresh_overlay();
        Some(id)
    }

    /// The shell's row, at the head of HOLLOW AND EXTRACT.
    pub(super) fn shell_row(&self) -> Element<'_, Message> {
        let changed = Message::Hollow;
        crate::ui::number(
            &self.drafts,
            "hollow.wall",
            "Shell",
            self.hollow.wall_mm,
            WALL_SPEC,
            move |mm| changed(HollowMessage::WallChanged(mm)),
        )
        .trailing(crate::ui::button_secondary("Apply", Some(changed(HollowMessage::ShellApplied))))
        .into()
    }

    /// The EXTRACT block.
    pub(super) fn extract_panel(&self) -> Element<'_, Message> {
        let changed = Message::Hollow;
        let how = self.hollow.extract;
        column![
            crate::ui::number(
                &self.drafts,
                "extract.thickness",
                "Thickness",
                how.thickness_mm,
                THICKNESS_SPEC,
                move |mm| changed(HollowMessage::ThicknessChanged(mm)),
            ),
            crate::ui::number(
                &self.drafts,
                "extract.inward",
                "Inward",
                how.inward,
                INWARD_SPEC,
                move |share| changed(HollowMessage::InwardChanged(share)),
            ),
            crate::ui::number(
                &self.drafts,
                "extract.offset",
                "Offset",
                how.offset_mm,
                OFFSET_SPEC,
                move |mm| changed(HollowMessage::OffsetChanged(mm)),
            ),
            crate::ui::tip(
                iced::widget::checkbox(how.feathered)
                    .label("Feather by mask")
                    .on_toggle(move |on| changed(HollowMessage::FeatheredChosen(on)))
                    .text_size(theme::LABEL_SIZE),
                "As thick as the mask is full: tapering to nothing where the mask fades",
            ),
            crate::ui::segmented_tips(
                [
                    (false, "New part", "Make the plate a new part and keep the body whole"),
                    (true, "Peel off", "Take the plate off the body as a part of its own"),
                ],
                self.hollow.peel,
                move |peel| changed(HollowMessage::PeelChosen(peel)),
            ),
            row![crate::ui::button_secondary(
                "Extract",
                Some(changed(HollowMessage::ExtractApplied))
            )],
        ]
        .spacing(theme::S2)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    /// A 10 mm ball: a wall, a cap and a plate are measured from the surface
    /// these find, whatever its size (issue 195).
    fn app() -> Hani {
        crate::app::test_support::with_ball(10.0)
    }

    /// How far out the surface is along a direction from the middle of the
    /// active body, crossing in from outside.
    fn outer_radius(volume: &Volume, direction: Vec3) -> f32 {
        let mut radius = 60.0;
        while radius > 0.0 && volume.sample_world(direction * radius) >= 0.0 {
            radius -= 0.05;
        }
        radius
    }

    #[test]
    fn shell_hollows_the_active_body_and_undo_fills_it() {
        let mut app = app();
        let outer = outer_radius(app.doc.active_volume(), Vec3::X);
        assert!(app.doc.active_volume().sample_world(Vec3::ZERO) < 0.0, "starts solid");
        update(&mut app, Message::Hollow(HollowMessage::WallChanged(2.0)));
        update(&mut app, Message::Hollow(HollowMessage::ShellApplied));
        let volume = app.doc.active_volume();
        assert!(volume.sample_world(Vec3::ZERO) > 0.0, "{}", app.status);
        assert!(volume.sample_world(Vec3::X * (outer - 1.0)) < 0.0, "the wall is there");
        assert!(volume.sample_world(Vec3::X * (outer - 3.0)) > 0.0, "and two millimetres thick");
        assert!((outer_radius(volume, Vec3::X) - outer).abs() < 0.05, "outside unchanged");
        update(&mut app, Message::Undo);
        assert!(app.doc.active_volume().sample_world(Vec3::ZERO) < 0.0, "undo fills it");
    }

    #[test]
    fn extract_makes_the_masked_cap_a_new_body_below_it() {
        let mut app = app();
        let source = app.doc.active();
        let outer = outer_radius(app.doc.active_volume(), Vec3::Y);
        let cap = outer * 0.7;
        hani_core::testing::mask_where(app.doc.active_volume_mut(), |world| world.y > cap);
        let bodies = app.doc.body_count();
        update(&mut app, Message::Hollow(HollowMessage::ThicknessChanged(1.0)));
        update(&mut app, Message::Hollow(HollowMessage::InwardChanged(0.0)));
        update(&mut app, Message::Hollow(HollowMessage::ExtractApplied));
        assert_eq!(app.doc.body_count(), bodies + 1, "{}", app.status);
        let plate = app.doc.active();
        assert_ne!(plate, source, "the plate is made active");
        assert_eq!(app.doc.index_of(plate), app.doc.index_of(source).map(|at| at + 1));
        let volume = app.doc.volume(plate).expect("a body");
        assert!(volume.sample_world(Vec3::Y * (outer + 0.5)) < 0.0, "the plate sits on the cap");
        assert!(volume.sample_world(Vec3::Y * (outer - 0.5)) > 0.0, "all of it outward");
        assert!(volume.sample_world(-Vec3::Y * outer) > 0.0, "the unmasked side is not in it");
        update(&mut app, Message::Undo);
        assert_eq!(app.doc.body_count(), bodies, "undo takes the plate away");
    }

    /// A new part leaves the body as it was; peeled off, the body loses what
    /// the plate took, and one undo puts the body back and takes the plate.
    #[test]
    fn peeling_takes_the_plate_out_of_the_body_and_one_undo_puts_it_back() {
        let mut app = app();
        let source = app.doc.active();
        let outer = outer_radius(app.doc.active_volume(), Vec3::Y);
        hani_core::testing::mask_where(app.doc.active_volume_mut(), |world| world.y > outer * 0.7);
        let inside = Vec3::Y * (outer - 0.4);
        let body_at = |app: &Hani| app.doc.volume(source).expect("body").sample_world(inside);
        update(&mut app, Message::Hollow(HollowMessage::ThicknessChanged(1.0)));
        update(&mut app, Message::Hollow(HollowMessage::InwardChanged(1.0)));

        // A new part: the body keeps its material.
        update(&mut app, Message::Hollow(HollowMessage::ExtractApplied));
        assert!(body_at(&app) < 0.0, "a new part changed the body");
        update(&mut app, Message::Undo);

        let bodies = app.doc.body_count();
        let undo = app.history.stats().undo_entries;
        update(&mut app, Message::Hollow(HollowMessage::PeelChosen(true)));
        app.select_body(source);
        update(&mut app, Message::Hollow(HollowMessage::ExtractApplied));
        assert!(app.status.starts_with("peeled"), "{}", app.status);
        assert_eq!(app.doc.body_count(), bodies + 1);
        assert_eq!(app.history.stats().undo_entries, undo + 1, "not one entry");
        let plate = app.doc.active();
        assert!(app.doc.volume(plate).expect("plate").sample_world(inside) < 0.0, "not plate");
        assert!(body_at(&app) > 0.0, "the plate's material is still in the body");

        update(&mut app, Message::Undo);
        assert_eq!(app.doc.body_count(), bodies, "undo left the plate");
        assert!(body_at(&app) < 0.0, "undo did not put the body back");
        drop(app.extract_panel());
    }

    #[test]
    fn extract_with_nothing_masked_says_so_and_adds_nothing() {
        let mut app = app();
        let bodies = app.doc.body_count();
        update(&mut app, Message::Hollow(HollowMessage::ExtractApplied));
        assert_eq!(app.doc.body_count(), bodies);
        assert!(app.status.contains("nothing is masked"), "{}", app.status);
        drop(app.extract_panel());
        drop(app.shell_row());
    }
}
