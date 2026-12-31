// SPDX-License-Identifier: AGPL-3.0-only

//! The memory ceiling: what a document may cost, bodies and paint
//! together, set in Preferences (issue 557).
//!
//! Decided by the maintainer on 2026-12-20: "A Preference, default 6 GiB".
//! One number, `Hani::ceiling`, read from `settings::MEMORY_CEILING` as the
//! application starts and again as the number is set. What the document is
//! charged is held to it by Save, the autosave, Open, Recover, a model of
//! the library, a body added or copied, and every road of paint that adds
//! a layer, changes one or pours, each through the one asker
//! (`GrowthGuard::past_the_ceiling`).
//!
//! The other doors hold to it by the same charge ([`Hani::charged`], issue
//! 607), each by a sum of its own over the bodies it is about, and answer with
//! a lever (a coarser voxel, a smaller scale, the finest size that fits) that
//! the asker cannot give: the gizmo's bake and its largest scale
//! (`gizmo_ops.rs`), a folder's gizmo (`group_gizmo.rs`), how far an insert is
//! dragged (`placed.rs`; what it comes to in every mirror is asked as it is set
//! down, `adding.rs`), a resample (`working_size.rs`), a cut into pieces
//! (`apart.rs`), a hollowing (`hollow.rs`), a mask's filter and generator
//! (`mask_ops.rs`), and an import, which is made as fine as it has room for
//! (`document_io.rs`). What a resample or an import comes to is measured again
//! once it is made, and before anything is replaced or the history cleared.
//!
//! # The reference pictures
//!
//! They are the document's, up to 240 MB of three of them (arithmetic: a file
//! of 64 MB and 2048 texels a side, each), so each door counts them beside
//! the bodies: their files as they were taken in, and their texels
//! (`Hani::pictures_held`, `app/references.rs`). One that has no room is refused
//! as it is taken in. Save, the autosave and Open hold the bodies alone to
//! the ceiling, so that a document once let past by its pictures (the
//! ceiling set lower, a file of a person who allows more) is still saved
//! and still opens.
//!
//! # What is asked, and when
//!
//! The charge is the writer's census (`hani_core::project::charged`), the
//! bytes Save would refuse at. A road of paint asks, before it writes, what
//! its change would add (`Volume::paint_growth`) and is refused when it
//! adds something and that would take the document past the ceiling, with
//! one status line of both numbers. Nothing is written and no undo entry is
//! made. A change that adds nothing (a layer's opacity, its blend over a
//! stack already put together, a coat over the coat) is never refused.
//!
//! A stroke is asked at its press, before what it lays is known: a stroke
//! of paint (the brush, the airbrush, a decal's dab, the sponge) and a
//! stroke of a sculpt brush, which grows the body and the mask and carries
//! paint onto what it raises. One is refused when the document is already
//! past, Erase and Smooth too. So a stroke admitted at its press can take
//! the document past by what it lays, and Save then says so; issue 557
//! holds the guard a stamp at a time.
//!
//! # The copies being written
//!
//! A save and the autosave are written from a copy of the document, which
//! shares its bricks until one is changed. So before a change what the
//! document has come to, what the change adds where that is known, and the
//! copies are held to the ceiling together ([`Hani::make_room_to_change`],
//! issue 702): past it the autosave is given up, and if that is not enough
//! the change waits until enough of the saves' copies are let go, and not for
//! what the disk still has to do then (issue 747), unless there is no room for
//! the bytes of the saves that wait behind another. It waits and is not
//! refused: most of what changes the document asks for no room, and has no
//! words to be refused with. What a change adds is known, and said, for paint, a body added,
//! copied or set down, a resample, a gizmo's bake and a whole mask; what any
//! other adds is seen by the next one.
//!
//! # What is opened
//!
//! The ceiling is what a person allows and says nothing of what the machine
//! has left. So a project read whole is held to what can be spared at that
//! moment too, by one door every road of opening goes through
//! (`app/read_room.rs`, issue 757). How many bricks a document has is asked
//! by nobody: what a brick costs is charged, and what is under the ceiling
//! in memory is saved and opened again (issue 666).
//!
//! # A ceiling set under the document in hand
//!
//! Nothing is lost: the document stays as it is. What would add to it and
//! every stroke are refused, and Save and the autosave refuse with both
//! numbers and name the Preference, until it is smaller or the ceiling
//! higher; raising it lets Save through at once. Undo, deleting or merging
//! a layer and the layer's switches still work. The status line says so
//! when the number is let go.
//!
//! # The range
//!
//! From [`FLOOR`] to what the machine has (`machine`), in whole gibibytes.
//! A new ball at the size a document starts at is charged 42 MB, and 126 MB
//! with one coat (measured, `docs/PERFORMANCE.md`), so one gibibyte makes
//! and saves it with room over. Where the platform does not say what it
//! has, the most is the shipped ceiling; in a browser it is the four
//! gibibytes a 32-bit address space holds.

use crate::ui::Spec;
use hani_core::paint::growth::PaintChange;
use hani_core::{GrowthGuard, PastCeiling};
use iced::Element;

use super::Hani;
use super::gigabytes::Gigabytes;
use super::status::Status;
use crate::app::PaintTouch;
use crate::message::Message;
use crate::settings::{Described, MEMORY_CEILING};

/// Bytes in a gibibyte, the ceiling's unit.
pub(crate) const GIBIBYTE: u64 = 1 << 30;

/// The ceiling a build ships with, in gibibytes: the engine's.
pub(crate) const SHIPPED: usize = (hani_core::project::MAX_DOCUMENT_BYTES / GIBIBYTE) as usize;

/// The least the ceiling can be set to, in gibibytes.
pub(crate) const FLOOR: usize = 1;

/// The most the ceiling can be set to here, in gibibytes: what the machine
/// has (`web::memory`, the seam between the desktop and the browser),
/// rounded down. The shipped ceiling where the platform does not say.
pub(crate) fn machine() -> usize {
    match crate::web::memory().map(|has| (has / GIBIBYTE) as usize) {
        None | Some(0) => SHIPPED,
        Some(has) => has,
    }
}

/// The most the ceiling can be set to here, in bytes.
pub(crate) fn most() -> u64 {
    bytes(machine().max(FLOOR))
}

/// What a person can do about a document past a ceiling of `ceiling` bytes
/// besides making it smaller, said after "until it is smaller": raise it,
/// unless it is as high as it goes here, as a browser's is until it is set
/// lower.
pub(crate) fn or_raised(ceiling: u64) -> &'static str {
    if ceiling < most() { " or the ceiling raised in Preferences" } else { "" }
}

/// The ceiling of `gibibytes`, in bytes.
pub(crate) const fn bytes(gibibytes: usize) -> u64 {
    gibibytes as u64 * GIBIBYTE
}

/// The words for a change refused at the ceiling: `what` is what was
/// refused, as "no room for" finishes it, and what can be done about it comes
/// last, as at the press of a brush.
pub(crate) fn past_words(what: &str, past: PastCeiling) -> String {
    format!(
        "no room for {what}: the document would come to about {}, past the {:.0} memory ceiling, \
         until it is smaller{}",
        Gigabytes::rounded_up(past.bytes as f64),
        Gigabytes(past.ceiling as f64),
        or_raised(past.ceiling)
    )
}

/// The memory ceiling's number, in Preferences.
#[derive(Debug, Clone, PartialEq)]
pub enum CeilingMessage {
    /// The ceiling, in gibibytes, as the number is dragged or typed: set,
    /// asked at once, and owed a write.
    Set(f32),
    /// The number let go, or entered: the setting written.
    Kept,
}

impl Hani {
    /// What the document is charged, its bodies ([`Hani::bodies_charged`])
    /// and its reference pictures: what every door holds to the ceiling.
    pub(super) fn charged(&self) -> u64 {
        self.bodies_charged().saturating_add(self.pictures_held())
    }

    /// What the document's bodies are charged: what Save would refuse it by.
    pub(super) fn bodies_charged(&self) -> u64 {
        hani_core::project::charged(&self.doc)
    }

    /// What the document is charged, against the ceiling.
    pub(super) fn room(&self) -> GrowthGuard {
        self.room_with(0)
    }

    /// [`Hani::room`], with room for `pool_headroom` vertices in the mesh pool:
    /// what a body added or copied is asked of.
    pub(super) fn room_with(&self, pool_headroom: u64) -> GrowthGuard {
        self.room_under(pool_headroom, self.ceiling)
    }

    /// The one place the pictures are put beside the bodies in a guard.
    fn room_under(&self, pool_headroom: u64, ceiling: u64) -> GrowthGuard {
        self.doc.growth_guard(pool_headroom, ceiling).beside(self.pictures_held())
    }

    /// The document is about to change, and to grow by about `growth` bytes
    /// where that is known. Where the memory ceiling has no room for that
    /// beside the copies being written, the autosave is given up, and then the
    /// saves, which are never given up, are waited for until enough of their
    /// copies are let go ([`Hani::let_a_copy_go`]).
    ///
    /// The autosave's thread may be some moments yet at the copy it was told
    /// to leave, and is not waited for: what is changed in that time is there
    /// twice.
    pub(super) fn make_room_to_change(&mut self, growth: u64) {
        if self.has_room_to_change(growth) {
            return;
        }
        if self.autosave.copy_held() > 0 {
            self.give_up_autosave();
        }
        while !self.has_room_to_change(growth) && self.let_a_copy_go(growth) {}
    }

    /// What the copies being written may come to hold of their own.
    fn copies_held(&self) -> u64 {
        self.autosave.copy_held().saturating_add(self.saves.copies_held())
    }

    /// The room beside the copies being written, for what learns only as it
    /// goes what it adds: a pour refused by this lays nothing, and is poured
    /// again once there is room made for it ([`Hani::make_room_to_change`]).
    pub(super) fn room_beside_the_copies(&self) -> GrowthGuard {
        self.room_under(0, self.ceiling.saturating_sub(self.copies_held()))
    }

    /// Whether the document, `growth` bytes larger, and the copies being
    /// written keep to the ceiling, each copy at its full size. With no copy
    /// there is nothing to make room for: a change is held to the ceiling by
    /// its own door.
    fn has_room_to_change(&self, growth: u64) -> bool {
        let copies = self.copies_held();
        let grown = || self.charged().saturating_add(growth);
        copies == 0 || grown().saturating_add(copies) <= self.ceiling
    }

    /// Whether `change` to the active body's paint is refused at the
    /// ceiling, saying so on the status line when it is. `what` is what
    /// "no room for" is finished by.
    pub(super) fn no_room_to_paint(&mut self, what: &str, change: &PaintChange) -> bool {
        let growth = self.doc.active_volume().paint_growth(change);
        match self.room().past_the_ceiling(growth) {
            Some(past) => {
                self.status = Status::refused(past_words(what, past));
                true
            }
            None => {
                self.make_room_to_change(growth);
                false
            }
        }
    }

    /// Whether a press of the brush is refused because the document is
    /// already past the ceiling, saying so when it is: a stroke of paint (the
    /// brush, the airbrush, a decal, a drybrush or a sponge), and a stroke of
    /// a sculpt brush, which grows the body and the mask and carries paint
    /// onto the surface it makes (`app/paint_carry.rs`). The eyedropper
    /// takes nothing and a Fill asks for each pour, so neither is asked here.
    ///
    /// Every tool that writes is refused, Erase and Smooth too: what a
    /// stroke lays is not known at its press, and both can turn a uniform
    /// brick dense (the lead's default for issue 557; the maintainer may
    /// want those two let through).
    pub(super) fn no_room_for_a_stroke(&mut self) -> bool {
        let paint = self.effective_brush().kind == hani_core::BrushKind::Paint;
        if paint && (self.painting.picking || self.stroke_touch() == PaintTouch::Fill) {
            return false;
        }
        match self.room().already_past() {
            Some(past) => {
                self.status = Status::refused(format!(
                    "no stroke is taken: the document comes to about {}, past the {:.0} memory \
                     ceiling, until it is smaller{}",
                    Gigabytes::rounded_up(past.bytes as f64),
                    Gigabytes(past.ceiling as f64),
                    or_raised(past.ceiling)
                ));
                true
            }
            None => false,
        }
    }

    /// Every brick of the active body that can hold paint: what a coat is
    /// laid in.
    pub(super) fn paintable(&self) -> Vec<hani_core::BrickCoord> {
        self.doc.active_volume().paintable_bricks().collect()
    }

    /// One message of the ceiling's number in Preferences.
    pub(super) fn ceiling_changed(&mut self, message: CeilingMessage) {
        match message {
            CeilingMessage::Set(gibibytes) => {
                self.settings.set(&MEMORY_CEILING, gibibytes.round().max(0.0) as usize);
                self.ceiling = bytes(self.settings.get(&MEMORY_CEILING));
            }
            CeilingMessage::Kept => {
                self.keep_settings();
                if let Some(past) = self.room().already_past() {
                    // Save writes the bodies, and the pictures as the files
                    // they were: they are not what it is refused by.
                    let refused = if self.bodies_charged() > self.ceiling {
                        "what adds to it, a stroke and Save"
                    } else {
                        "what adds to it and a stroke"
                    };
                    self.status = Status::refused(format!(
                        "the document comes to about {}, past the {:.0} memory ceiling: {refused} \
                         are refused until it is smaller{}",
                        Gigabytes::rounded_up(past.bytes as f64),
                        Gigabytes(past.ceiling as f64),
                        or_raised(past.ceiling)
                    ));
                }
            }
        }
    }

    /// The ceiling's number in Preferences, in gibibytes.
    pub(super) fn ceiling_row(&self) -> Element<'_, Message> {
        let gibibytes = self.settings.get(&MEMORY_CEILING);
        let counts = MEMORY_CEILING.range().counts();
        crate::ui::number(
            &self.drafts,
            MEMORY_CEILING.key(),
            "Memory ceiling",
            gibibytes as f32,
            Spec::whole(*counts.start() as f32..=*counts.end() as f32).unit(" GB"),
            |gibibytes| Message::Ceiling(CeilingMessage::Set(gibibytes)),
        )
        .on_release(Message::Ceiling(CeilingMessage::Kept))
        .tip("For bodies and paint together; what would take it past is refused")
        .into()
    }
}
