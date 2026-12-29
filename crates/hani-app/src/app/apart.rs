// SPDX-License-Identifier: AGPL-3.0-only

//! A body taken apart into several, beside the window: a split into its loose
//! parts (`app/outliner.rs`), a split along its mask and a parting with keys
//! (`app/mask_ops.rs`), and a ring cut (`app/ring_cut.rs`). Each says how the
//! body is divided and what the status line says of it; what is the same for
//! all of them is here, over [`hani_core::apart`] and `app/long_work.rs`.

use hani_core::progress::Stretch;
use hani_core::{NodeId, TakenApart, TakingApart};

use super::Hani;
use super::long_work::{Of, Words, made_then_meshed};

/// How much of it, in thousandths, is the dividing: the rest is the meshes. By
/// `what_the_operations_take` (`app/engine_profile.rs`).
const DIVIDING: u32 = 800;

/// A body divided, and what the status line says of it once it is in place; or
/// what it says of a body left whole.
pub(super) type Divided = Result<(TakenApart, String), String>;

impl Hani {
    /// Have `source` divided by `divide`, on a copy of it, and what comes of it
    /// put in its place. The caller has asked [`Hani::still_at_long_work`],
    /// and whether there is room for the parts.
    pub(super) fn begin_taking_apart(
        &mut self,
        source: NodeId,
        words: Words,
        divide: impl FnOnce(TakingApart, Stretch<'_>) -> Option<Divided> + Send + 'static,
    ) {
        let Some(taking) = self.doc.taking_apart(source) else {
            return;
        };
        let ahead = self.meshing_ahead();
        let not_done = words.not_done.clone();
        let in_hand = self.doc.active();
        self.begin_long_work(words, Of::Document, move |progress| {
            let (dividing, meshing) = made_then_meshed(ahead, DIVIDING);
            let divided = match divide(taking, progress.stretch(dividing))? {
                Ok((apart, says)) => Ok((apart.meshed(ahead, progress.stretch(meshing))?, says)),
                Err(why) => Err(why),
            };
            let holds = divided.as_ref().map_or(0, |(apart, _)| apart.resident_bytes() as u64);
            Some(Box::new(move |app: &mut Hani, _| match divided {
                Ok((apart, says)) => {
                    app.make_room_to_change(holds);
                    app.put_apart_in_place(source, apart, says, &not_done, in_hand);
                }
                Err(why) => app.status = why,
            }))
        });
    }

    /// Put the parts of a body in its place, as one undo entry, and the
    /// renderer back in step with them.
    ///
    /// The source stops existing, and [`Hani::let_go_of`] is what releases its
    /// meshes. The first part is in hand, unless another body than the one
    /// that was in hand at the press has been taken up since.
    ///
    /// **Not `rebuild_everything`**, for the reason `put_merged_in_place`
    /// gives: a rebuild clears solo, and a split is not a whole-document swap.
    /// Solo is dropped anyway when it named the source, but that happens in
    /// `Hani::forget_a_vanished_solo`, which rides the visibility pass and
    /// therefore covers every route a row can vanish by.
    fn put_apart_in_place(
        &mut self,
        source: NodeId,
        apart: TakenApart,
        says: String,
        not_done: &str,
        in_hand: NodeId,
    ) {
        let before_it = self.doc.active();
        let Some(apart) = self.doc.take_apart(apart) else {
            self.status = format!("{not_done}: there is no room for its parts any more");
            return;
        };
        if before_it == in_hand {
            self.doc.set_active(apart.bodies[0]);
        }
        self.let_go_of([source]);

        let before = self.history.stats();
        self.history.push(apart.entry.with_hand_from(before_it, &self.doc));
        self.unsaved = true;
        self.status = says;
        // After the split's own line, so an eviction wins the status.
        self.record_history(before);

        // Part with a ring proposed on the body, and the ring goes with it
        // (`Hani::drop_the_ring`).
        if self.ring_cut.proposal.as_ref().is_some_and(|proposal| proposal.body == source) {
            self.put_part_down();
        }
        self.refresh_model_radius();
        if let Some(drawn) = apart.drawn {
            self.publish_meshed(drawn);
        }
        self.remesh_dirty();
        self.refresh_overlay();
    }
}
