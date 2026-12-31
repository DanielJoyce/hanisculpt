// SPDX-License-Identifier: AGPL-3.0-only

//! What Escape puts away with no card up: one thing a press. The cards are
//! [`Hani::escaped`]'s, in `app/top_card.rs`.
//!
//! The order is what is drawn on top, then a drag under way, then what costs
//! least to leave:
//!
//! - **A menu** is drawn over all the rest, so it is what the press is for.
//!   With one open over the gizmo, Escape threw the placement away and left the
//!   menu (issue 455).
//! - **A name being typed**, and what is up in the dock for one choice.
//! - **A drag of the gizmo.** Escape in the middle of one means "not that one",
//!   not "not any of it": the drag goes, and the gizmo and the mode it was made
//!   in stay. Under solo it left solo, and the drag went on.
//! - **Modes that only show**, whose exit changes not a byte: measure and the
//!   revolve's axis, the bodies apart, solo, the others see-through. Leaving
//!   solo by `ctrl+alt+comma` turns every eye on as well, and leaving a mode
//!   must not be an edit: that is why solo is here.
//! - **A line drawn, or a ring**, which cost some work, and the tool stays in
//!   hand. After solo and not before it: a line kept from a body that solo
//!   hides is laid once solo is left, and the status line says so.
//! - **The tool in hand**, if it is one that is armed: the gizmo, whose
//!   placement is given up where another tool taken up would keep it, the cut
//!   and Part. **Never the mask.** It is neither pending nor destructive but
//!   work that cost a good deal, and Escape is also the key that puts a menu
//!   away.

use super::*;

impl Hani {
    /// Escape, with no card up.
    pub(super) fn escaped_under_the_cards(&mut self) {
        if self.menu.take().is_some() {
            return;
        }
        // "Keep the old name". This is the second press and not the first: a
        // field with the caret takes Escape itself and lets go of the caret, so
        // the first is never heard of here, and the field is left open with
        // what was typed in it.
        if self.renaming.is_some() {
            self.cancel_rename();
            return;
        }
        // The shapes to add, and the row that puts a brush on a key.
        if std::mem::take(&mut self.adding) || self.key_menu.take().is_some() {
            return;
        }
        // Undone by throwing it away and not by turning it back: `pinned` is
        // the placement as it was before the button went down.
        if self.drag.is_some_and(|drag| matches!(drag.kind, DragKind::Transforming(_))) {
            self.end_the_drag(dropped_drag::Ending::Abandoned);
            return;
        }
        if self.measure_escaped() || self.revolve_escaped() {
            return;
        }
        if self.exploded() {
            self.unexplode();
            return;
        }
        if self.solo.is_some() {
            self.exit_solo();
            return;
        }
        if self.see_through_escaped()
            || self.sketch_escaped()
            || (self.tool == Tool::Part && self.ring_escaped())
        {
            return;
        }
        match self.tool {
            Tool::Transform => {
                self.disarm_gizmo(false);
                self.tool = Tool::Sculpt;
            }
            Tool::Cut | Tool::Part => self.tool = Tool::Sculpt,
            _ => {}
        }
    }
}
