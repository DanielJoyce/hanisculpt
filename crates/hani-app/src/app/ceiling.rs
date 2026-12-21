// SPDX-License-Identifier: AGPL-3.0-only

//! The memory ceiling: what a document may cost, bodies and paint
//! together, set in Preferences (issue 557).
//!
//! Decided by the maintainer on 2026-12-20: "A Preference, default 6 GiB".
//! One number, `Hani::ceiling`, read from `settings::MEMORY_CEILING` as the
//! application starts and again as the number is set. Every door asks it:
//! Save, the autosave, Open, Recover, a model of the library, a body added,
//! split or moved, and every road of paint that adds a layer or pours.
//!
//! # What is asked, and when
//!
//! The charge is the writer's census (`hani_core::project::charged`), the
//! bytes Save would refuse at. A road of paint asks, before it writes, what
//! its change would add (`Volume::paint_growth`) and is refused when that
//! would take the document past the ceiling, with one status line of both
//! numbers. Nothing is written and no undo entry is made.
//!
//! A stroke is asked at its press, with nothing added: a stroke of paint
//! (the brush, the airbrush, a decal's dab, the sponge) and a stroke of a
//! sculpt brush, which grows the body and the mask and carries paint onto
//! what it raises. One is refused when the document is already past. So a
//! stroke admitted at its press can take the document past by what it
//! lays, and Save then says so; issue 557 holds the guard a stamp at a time.
//!
//! # A ceiling set under the document in hand
//!
//! Nothing is lost: the document stays as it is and can be edited. What
//! would grow it is refused, and Save and the autosave refuse with both
//! numbers, until it is smaller or the ceiling higher. The status line says
//! so when the number is let go.
//!
//! # The range
//!
//! From [`FLOOR`] to what the machine has (`machine`), in whole gibibytes.
//! A new ball at the size a document starts at is charged 42 MB, and 126 MB
//! with one coat (measured, `docs/PERFORMANCE.md`), so one gibibyte makes
//! and saves it with room over. Where the platform does not say what it
//! has, the most is the shipped ceiling; in a browser it is the four
//! gibibytes a 32-bit address space holds, where nothing is kept and the
//! control is not drawn.

use hani_core::paint::growth::PaintChange;
use hani_core::{Gigabytes, GrowthGuard, PastCeiling};
use iced::Element;

use super::Hani;
use crate::message::{CeilingMessage, Message};
use crate::settings::{Described, MEMORY_CEILING};

/// Bytes in a gibibyte, the ceiling's unit.
pub(crate) const GIBIBYTE: u64 = 1 << 30;

/// The ceiling a build ships with, in gibibytes: the engine's.
pub(crate) const SHIPPED: usize =
    (hani_core::project::MAX_DOCUMENT_BYTES / GIBIBYTE) as usize;

/// The least the ceiling can be set to, in gibibytes.
pub(crate) const FLOOR: usize = 1;

/// The most the ceiling can be set to here, in gibibytes: what the machine
/// has, read once, rounded down. The shipped ceiling where the platform
/// does not say.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn machine() -> usize {
    use std::sync::OnceLock;
    use sysinfo::{MemoryRefreshKind, RefreshKind, System};
    static HAS: OnceLock<usize> = OnceLock::new();
    *HAS.get_or_init(|| {
        let system = System::new_with_specifics(
            RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram()),
        );
        match (system.total_memory() / GIBIBYTE) as usize {
            0 => SHIPPED,
            has => has,
        }
    })
}

/// The most the ceiling can be in a browser, in gibibytes: what a 32-bit
/// address space holds, all of it, of which the document can have only a
/// part.
#[cfg(target_arch = "wasm32")]
pub(crate) fn machine() -> usize {
    4
}

/// The ceiling of `gibibytes`, in bytes.
pub(crate) const fn bytes(gibibytes: usize) -> u64 {
    gibibytes as u64 * GIBIBYTE
}

/// The words for a change refused at the ceiling: `what` is what was
/// refused, as "no room for" finishes it.
pub(crate) fn past_words(what: &str, past: PastCeiling) -> String {
    format!(
        "no room for {what}: the document would come to about {}, past the {:.0} memory ceiling",
        Gigabytes::rounded_up(past.bytes as f64),
        Gigabytes(past.ceiling as f64)
    )
}

impl Hani {
    /// What the document is charged, against the ceiling.
    pub(super) fn room(&self) -> GrowthGuard {
        self.doc.growth_guard(0, self.ceiling)
    }

    /// Whether `change` to the active body's paint is refused at the
    /// ceiling, saying so on the status line when it is. `what` is what
    /// "no room for" is finished by.
    pub(super) fn no_room_to_paint(&mut self, what: &str, change: &PaintChange) -> bool {
        let growth = self.doc.active_volume().paint_growth(change);
        match self.room().past_the_ceiling(growth) {
            Some(past) => {
                self.status = past_words(what, past);
                true
            }
            None => false,
        }
    }

    /// Whether a press of the brush is refused because the document is
    /// already past the ceiling, saying so when it is: a stroke of paint (the
    /// brush, the airbrush, a decal, a drybrush or a sponge), and a stroke of
    /// a sculpt brush, which grows the body and the mask and carries paint
    /// onto the surface it makes (`app/paint_carry.rs`). The eyedropper
    /// takes nothing and a Fill asks for each pour, so neither is asked here.
    pub(super) fn no_room_for_a_stroke(&mut self) -> bool {
        use crate::message::PaintTouch;
        let paint = self.effective_brush().kind == hani_core::BrushKind::Paint;
        if paint && (self.painting.picking || self.touch.kind == PaintTouch::Fill) {
            return false;
        }
        match self.room().past_the_ceiling(0) {
            Some(past) => {
                self.status = past_words(if paint { "more paint" } else { "the stroke" }, past);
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
                if !self.keep_settings() {
                    return;
                }
                if let Some(past) = self.room().past_the_ceiling(0) {
                    self.status = format!(
                        "the document comes to about {}, past the {:.0} memory ceiling: \
                         nothing more is added or saved until it is smaller or the ceiling higher",
                        Gigabytes::rounded_up(past.bytes as f64),
                        Gigabytes(past.ceiling as f64)
                    );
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
            *counts.start() as f32..=*counts.end() as f32,
            |gibibytes| Message::Ceiling(CeilingMessage::Set(gibibytes)),
        )
        .on_release(Message::Ceiling(CeilingMessage::Kept))
        .step(1.0)
        .shown(format!("{gibibytes} GB"))
        .tip(
            "The most a document may cost in memory, bodies and paint together: \
             what would take it past is refused, and so is a file that comes to more",
        )
        .into()
    }
}

#[cfg(test)]
#[path = "ceiling_preference_tests.rs"]
mod tests;
