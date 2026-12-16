// SPDX-License-Identifier: AGPL-3.0-only

//! What a close owes, and the releases of the numbers (issues 425, 374).
//!
//! Some settings are written a while after they change: what a number's
//! slider steps owe is written when the slider is let go (pooling, the
//! puck's numbers; and the mask amount, Soft joins and Radial copies make
//! their undo entry then), the lights once they have been still for half a
//! second (`app/lighting.rs`), and the dock's width when its handle is let
//! go (`app/dock_width.rs`). A window closed in between lost the change.
//!
//! **The releases.** A slider's step is sent inside `Message::FieldSet` with
//! `Release::Owed`, and what it owes is held in `Hani::owed` under the
//! number's key until `Message::FieldReleased` pays it. A number entered
//! sends `Release::Now`, which pays its release after the value: so an
//! entered number is written, and makes its one undo entry, as a dragged
//! one does. A slider pressed and let go without moving owes nothing and
//! sends nothing. See `crate::ui`.
//!
//! **The close.** [`Hani::flush_settings`] pays whatever is still owed when
//! the window is asked to close, before the question of unsaved work is
//! asked (so an undo entry a release makes is asked about too): every
//! release owed, the lights if they changed and have not been kept, and the
//! dock's width if its handle is held at a width it was not taken up at.
//! With nothing owed it writes nothing. It is asked by `Hani::guard`, for
//! the two actions that close the window (`PendingAction::closes_the_window`).
//!
//! **A gesture ends on the document it was made on.** Crossing between the
//! model and the workbench, either way, first ends every gesture in
//! progress on the side being left ([`Hani::end_gestures`]): what is owed
//! is paid there, and a gesture held with nothing owed (a mask amount
//! stepped by the keys, a drag whose release is sent straight) is ended as
//! its release would end it. So nothing owed crosses, and a bench gesture
//! never becomes an undo entry of the model, nor a model gesture one of the
//! bench. A close pays the same way, before it asks.
//!
//! **In the browser** nothing is kept but saved sculpts: every directory is
//! `None` (`paths.rs`), so the flush pays the releases and writes no file.
//! A page hidden or unloaded closes nothing this code is told of, and has
//! nothing to write.

use iced::Task;

use super::{Hani, PendingAction};
use crate::message::Message;
use crate::ui::Release;

impl PendingAction {
    /// Whether carrying it out closes the window, so that what a close owes
    /// is paid first. A match and not a list, so a new action is asked.
    pub(super) fn closes_the_window(&self) -> bool {
        match self {
            PendingAction::Quit(_) | PendingAction::Restart(_) => true,
            PendingAction::NewSculpt
            | PendingAction::Open
            | PendingAction::OpenRecent(_)
            | PendingAction::OpenStored(_)
            | PendingAction::RecoverAutosave
            | PendingAction::Import => false,
        }
    }
}

impl Hani {
    /// A number set under `key`: its draft let go, and what its release
    /// owes held for later or handed back to be paid now.
    pub(super) fn field_set(&mut self, key: &'static str, release: Release) -> Option<Message> {
        self.drafts.remove(key);
        match release {
            Release::Nothing => None,
            Release::Owed(released) => {
                self.owed.insert(key, *released);
                None
            }
            Release::Now(released) => {
                // Entered in the middle of a drag of its slider: the release
                // the drag owed is this one.
                self.owed.remove(key);
                Some(*released)
            }
        }
    }

    /// Write whatever a release or a debounce still owes: at a close.
    /// Writes nothing when nothing is owed.
    pub(super) fn flush_settings(&mut self) -> Task<Message> {
        let paid = self.end_gestures();
        self.keep_lighting();
        self.keep_held_dock_width();
        paid
    }

    /// End every gesture in progress on the document in place, as letting
    /// go would: before that document is left, or the window closed. Every
    /// release owed is paid, and then each kind of gesture is ended by
    /// name, for one held with nothing owed. Afterwards nothing is owed and
    /// no gesture is held.
    pub(super) fn end_gestures(&mut self) -> Task<Message> {
        let owed = std::mem::take(&mut self.owed);
        let paid: Vec<Task<Message>> =
            owed.into_values().map(|released| self.dispatch(released)).collect();
        // Every kind of gesture that makes its undo entry when it ends, one
        // line each; the next kind goes here. Each does nothing when none is
        // held.
        if self.mask_grab.is_some() {
            // `app/mask_ops.rs`
            self.mask_amount_released();
        }
        // `app/booleans.rs`
        self.boolean_changed(super::BooleanMessage::SoftDone);
        // `app/symmetry_frame.rs`
        self.finish_symmetry_drag();
        Task::batch(paid)
    }
}

#[cfg(test)]
#[path = "flush_tests.rs"]
mod flush_tests;
