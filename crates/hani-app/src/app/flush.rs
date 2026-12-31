// SPDX-License-Identifier: AGPL-3.0-only

//! What a close owes, and the releases of the numbers (issues 425, 374,
//! 496).
//!
//! Some settings are written a while after they change: what a number's
//! slider steps owe is written when the slider is let go (pooling, the
//! puck's numbers; and the mask amount, Soft joins and Radial copies make
//! their undo entry then), the dock's width when its handle is let go
//! (`app/dock_width.rs`), and what the settings store holds and the lights
//! once they have been still for half a second (`app/still.rs`, the one rule
//! for when a setting is written). A window closed in between lost the
//! change.
//!
//! **The settings store.** What is on the store (`settings.rs`) is set
//! there when it changes and written by [`Hani::keep_settings`], the one
//! place that asks the store to write; that a write failed is on the status
//! bar ([`Hani::not_kept`]). The store knows what it is owed, so the close asks it and no
//! feature on it needs a line here.
//!
//! **The releases.** A slider's step is sent inside `FieldMessage::Set` with
//! `Release::Owed`, and what it owes is held in `Hani::owed` under the
//! number's key until `FieldMessage::Released` pays it. A number entered
//! sends `Release::Now`, which pays its release after the value: so an
//! entered number is written, and makes its one undo entry, as a dragged
//! one does. A slider pressed and let go without moving owes nothing and
//! sends nothing. See `crate::ui`.
//!
//! **The next thing done.** The Up and Down keys over a slider, and Ctrl
//! and the wheel, step it and send no release. So what a number owes is
//! paid as well when a person does something that is not that number's
//! ([`Hani::pay_what_others_owe`], asked by `update_once` before anything
//! else of the message): a run of steps is written, or made one undo entry,
//! at the next press, key, control or menu item, and at a button of the
//! puck, which comes on the frame
//! ([`Hani::pay_what_is_owed_for_a_button`]). What nobody does now pays
//! nothing: the frame, the pointer moving or over a picture, the wheel, a
//! modifier, lock or dead key pressed alone, the SpaceMouse's motion and
//! the pen (a wake, a sample), and an answer that comes back (a
//! file picked, a download, a printer's reply). So a drag held across them
//! stays one gesture, and a number's own next step or release keeps its
//! own owed. One rule, read off `Class::done_by_a_person`
//! ([`done_by_a_person`]), in place of a list of the messages that pay.
//! It is narrower than `Class::is_an_action`, which an answer is, so that
//! what it says wins over a prompt as its asking's would.
//!
//! **The close.** [`Hani::flush_settings`] pays whatever is still owed when
//! the window is asked to close, before the question of unsaved work is
//! asked (so an undo entry a release makes is asked about too): every
//! release owed, the lights if they changed and have not been kept, the
//! dock's width if its handle is held at a width it was not taken up at, the
//! tools' own numbers if they are other than was kept, and whatever the
//! settings store and the racks (`app/rack.rs`) are still owed (a write that
//! failed earlier is tried once more).
//! With nothing owed it writes nothing. It is asked by `Hani::guard`, for
//! the two actions that close the window (`PendingAction::closes`),
//! by the restart once an update is installed, and by a replay that quits.
//!
//! **A gesture ends on the document it was made on.** Every swap of the
//! whole document goes through one door, [`Hani::replace_document`]: a new
//! sculpt, an open (a file, the recent list, the autosave, the browser's
//! shelf, a replay's project), an import, and the workbench either way. It
//! first ends every gesture in progress on the document being left
//! ([`Hani::end_gestures`]): what is owed is paid there, and a gesture held
//! with nothing owed (a drag whose release is sent straight) is ended as
//! its release would end it. So nothing owed crosses, and a gesture never
//! becomes an undo entry of the next document. A close pays the same way,
//! before it asks.
//!
//! **In the browser** nothing is kept but saved sculpts: every directory is
//! `None` (`paths.rs`), so the flush pays the releases and writes no file;
//! the settings store there is over memory, and a write of it is kept for
//! as long as the page is.
//! **A page that is hidden** may never be shown again, and is given no frames
//! while it is not: what a stroke still owes would be laid in none, and the
//! document marked unsaved only at the stroke's end. So it pays what a close
//! pays ([`Hani::page_hidden`], issue 669), and the browser is asked to warn
//! before a page with a stroke in hand is left (`app/shelf.rs`). One that is
//! unloaded tells this code nothing.

use iced::Task;

use super::dropped_drag::Ending;
use super::lost_card::Lendable;
use super::status::Status;
use super::tool_own::Comes;
use super::{Document, DragKind, Hani, PendingAction};
use crate::message::Message;
use crate::ui::{Field, Release};

/// Whether a person did `message` now, so that it pays what the numbers
/// other than its own owe: a press, a key that is not a modifier, a
/// control, a menu item. Not the frame, the pointer moving or over a
/// picture, the wheel, a modifier or lock key alone, a device's wake or
/// sample, or an answer that came back.
pub(super) fn done_by_a_person(message: &Message) -> bool {
    message.class().done_by_a_person()
}

impl PendingAction {
    /// The window that carrying it out closes, if it does: what a close owes
    /// is paid first. A match and not a list, so a new action is asked.
    pub(super) fn closes(&self) -> Option<iced::window::Id> {
        match self {
            PendingAction::Quit(id) | PendingAction::Restart(id) => Some(*id),
            PendingAction::NewSculpt
            | PendingAction::Open
            | PendingAction::OpenRecent(_)
            | PendingAction::OpenStored(_)
            | PendingAction::OpenFetched { .. }
            | PendingAction::RecoverAutosave
            | PendingAction::Import
            | PendingAction::ImportRead(_) => None,
        }
    }
}

/// A number's field and its slider, as `ui::number` makes them.
#[derive(Debug, Clone)]
pub enum FieldMessage {
    /// Typing in a number's field, by the field `ui::number` made. Held
    /// as a draft until it is submitted. See `ui.rs`.
    Edited(crate::ui::Field, crate::ui::Draft),
    /// A number's slider moved or its field was submitted: the draft under
    /// the key goes, and then the message carried is acted on as if it had
    /// come alone, and then what its release owes is owed or paid.
    /// `Hani::update` unwraps it before anything else. See `ui.rs`.
    Set(crate::ui::Field, Box<Message>, crate::ui::Release),
    /// A number's slider let go: what its steps owe under the key is paid,
    /// and nothing is done if they owe nothing. See `app/flush.rs`.
    Released(crate::ui::Field),
    /// A field's draft is let go: it did not read as a number, or *Escape*
    /// was pressed in the field.
    Dropped(crate::ui::Field),
}

impl Hani {
    /// What a message of a number's field does.
    pub(super) fn field_changed(&mut self, message: FieldMessage) -> Task<Message> {
        match message {
            FieldMessage::Edited(key, typed) => {
                self.drafts.typed(key, typed);
            }
            FieldMessage::Dropped(key) => {
                self.drafts.drop_draft(key);
            }
            // Unwrapped in `update` before it reaches here. Kept as arms
            // rather than `unreachable!`, so a test that dispatches one
            // directly still sees the message it carries acted on, and what
            // its release owes paid or owed as `update` would.
            FieldMessage::Set(key, carried, release) => {
                let then = self.field_set(key, release);
                let task = self.dispatch(*carried);
                return match then {
                    Some(released) => Task::batch([task, self.dispatch(released)]),
                    None => task,
                };
            }
            FieldMessage::Released(key) => {
                if let Some(owed) = self.owed.remove(&key) {
                    return self.dispatch(owed);
                }
            }
        }
        Task::none()
    }

    /// A number set under `key`: its draft let go, and what its release
    /// owes held for later or handed back to be paid now.
    pub(super) fn field_set(&mut self, key: Field, release: Release) -> Option<Message> {
        self.drafts.drop_draft(key);
        match release {
            Release::Nothing => None,
            Release::Owed(released) => {
                self.owed.insert(key, *released);
                None
            }
            Release::Now(released) => {
                // Entered in the middle of a drag of its slider: the release
                // the drag owed is this one.
                self.owed.remove(&key);
                Some(*released)
            }
        }
    }

    /// The folder a file was last opened from or saved to, kept if it is
    /// another. See `last_folder.rs`.
    pub(super) fn keep_the_folder(&mut self) {
        let gives_back = |folder: &std::path::PathBuf| {
            folder.to_str().is_some_and(|text| {
                crate::settings::Value::parsed(text.lines().next().unwrap_or("").trim())
                    == Some(folder.clone())
            })
        };
        if let Some(folder) = self.last_folder.news().filter(gives_back) {
            self.settings.set(&crate::settings::LAST_FOLDER, Some(folder));
            self.keep_settings();
        }
    }

    /// Write whatever a release or a debounce still owes: at a close.
    /// Writes nothing when nothing is owed.
    pub(super) fn flush_settings(&mut self) -> Task<Message> {
        let paid = self.end_gestures();
        self.keep_lighting();
        self.keep_held_dock_width();
        // What the tools have that was not set, and a sculpt opened since:
        // see `app/tool_own/between_runs.rs`.
        self.set_what_tools_have();
        // Nothing owed is nothing written: the store's rule, not this one's.
        self.keep_settings();
        if let Some(kept) = self.painting.rack.write_if_owed() {
            self.say_whether_the_racks_are_kept(kept);
        }
        paid
    }

    /// Keep what changed since a close was paid for
    /// ([`Hani::flush_settings`]), while its question was up or its save was
    /// written: the window moved, the folder of that save, and the sculpt the
    /// tools' sizes are of, which has a name since. Each file once, and none
    /// where nothing changed.
    pub(super) fn keep_what_changed_since(&mut self) {
        self.set_what_tools_have();
        self.keep_the_folder();
        self.keep_settings();
    }

    /// The page is out of sight in its browser. See the module documentation.
    pub(super) fn page_hidden(&mut self) -> Task<Message> {
        let paid = self.flush_settings();
        self.warn_if_unsaved();
        // This message ends here (`Hani::update_once`).
        self.say_a_body_went();
        paid
    }

    /// Write what the settings store is owed (`settings.rs`). Whether all of
    /// it was kept. What was not is on the status bar for as long as that is
    /// so ([`Hani::not_kept`]), and nothing is written on the line for it. A
    /// file that the write set aside is said there, after what it says.
    ///
    /// Asked where a change is finished, once one has been still, and at a
    /// close: `app/still.rs` has the rule.
    pub(super) fn keep_settings(&mut self) -> bool {
        let kept = self.settings.keep().is_ok();
        self.settings_tried(kept);
        let aside = self.settings.take_said();
        if !aside.is_empty() {
            self.say(Status::joined([self.status.clone(), Status::refused(aside.join("; "))]));
        }
        kept
    }

    /// Pay what the numbers other than `message`'s own owe, when `message`
    /// is done by a person now ([`done_by_a_person`]): a run of steps with
    /// no release of its own (the Up and Down keys, Ctrl and the wheel) is
    /// written, and makes its one undo entry, at the next thing done that
    /// is not that number's. See the module documentation for what is not.
    pub(super) fn pay_what_others_owe(&mut self, message: &Message) -> Task<Message> {
        if self.owed.is_empty() || !done_by_a_person(message) {
            return Task::none();
        }
        let own = match message {
            Message::Field(FieldMessage::Set(key, ..))
            | Message::Field(FieldMessage::Released(key))
            | Message::Field(FieldMessage::Edited(key, _))
            | Message::Field(FieldMessage::Dropped(key)) => Some(*key),
            _ => None,
        };
        self.pay_what_is_owed_but(own)
    }

    /// [`Self::pay_what_others_owe`] for a deed that comes on the frame and
    /// not as a message: a button of the puck, or of the pen set to one of
    /// the puck's actions. It is no number's, so every release owed is
    /// paid, and a grab held ends with its release, before the button's
    /// action runs: the puck's Undo takes back the change in hand, as
    /// Ctrl+Z does, and not the entry before it. A release asks nothing of
    /// the runtime (see [`Self::put_document`]), so there is no task to
    /// hand on.
    pub(super) fn pay_what_is_owed_for_a_button(&mut self) {
        let paid = self.pay_what_is_owed_but(None);
        debug_assert_eq!(paid.units(), 0, "a release paid at a button asked for a task");
    }

    /// Pay every release owed but `own`'s.
    fn pay_what_is_owed_but(&mut self, own: Option<Field>) -> Task<Message> {
        let mut others = std::mem::take(&mut self.owed);
        if let Some(own) = own
            && let Some(still) = others.remove(&own)
        {
            self.owed.insert(own, still);
        }
        let paid: Vec<Task<Message>> =
            others.into_values().map(|released| self.dispatch(released)).collect();
        Task::batch(paid)
    }

    /// The one door every swap of the whole document goes through: a new
    /// sculpt, an open (from a file, the recent list, the autosave, the
    /// browser's shelf, a replay), an import, and the workbench either way.
    /// The drag and every gesture in progress end on the document in place
    /// first ([`Self::end_gestures`]), so none becomes an undo entry of the
    /// next one; then the document `next` makes of what is in place then is
    /// put there, and what named a body or a point of the one that went goes
    /// with it. Hands back the document put aside, and what the ending paid.
    pub(super) fn replace_document(
        &mut self,
        next: impl FnOnce(&Self) -> Lendable,
    ) -> (Lendable, Task<Message>) {
        let paid = self.end_gestures();
        // The view the parts apart were framed by is not the next one's.
        self.together_at_once();
        let doc = next(self);
        let gone = std::mem::replace(&mut self.doc, doc);
        self.documents = self.documents.wrapping_add(1);
        self.document = self.documents;
        // A failure said of the crash net was of the document that went;
        // one of this document is said anew. See `app/autosave.rs`.
        self.autosave.next_failure_is_news();
        // A ring proposed, or being dragged, names a body of the document
        // that went: Split on it was refused with "the ring does not go all
        // the way round" (the review of pull request 352, T1).
        self.drop_the_ring();
        // A sketch up was drawn over the document that went. See
        // `app/sketching.rs`.
        self.drop_the_sketch();
        self.let_go_of_what_it_named();
        (gone, paid)
    }

    /// What is kept from one message to the next and names a row, a layer or
    /// a point of a document, let go: the rows of every document are numbered
    /// from one, so a name kept is a row of the next one (issue 360). A new
    /// field that keeps one gets a line here, and a line in
    /// `app/names_that_outlive_tests.rs`.
    fn let_go_of_what_it_named(&mut self) {
        // The shapes placed in Sculpt, and a body lent as a shape: in hand,
        // whose brush under it comes back, or kept for a workspace's way back
        // in or for the rail's. A form, a model or a map is no part of a
        // document, and stays.
        self.inserts.placed.clear();
        let lent = |what: &super::Insert| matches!(what, super::Insert::Body(_));
        if self.inserts.what.as_ref().is_some_and(lent) {
            self.put_the_part_away();
        }
        for memory in &mut self.desk.memory {
            memory.insert = memory.insert.filter(|what| !lent(what));
        }
        let part = &mut self.rail_last_brush.1;
        *part = part.filter(|what| !lent(what));
        // The folder in hand, the row held to be dragged, and the folder
        // whose soft joins are up.
        self.body_picked();
        self.row_drag = None;
        self.soft_drag.put_the_joins_away();
        // What was typed for a number of it.
        self.drafts.drop_all();
        // The setting of a layer that further messages would join.
        self.painting.layers = super::layers::LayersHeld::default();
        // The mask card is keyed on `(body, mask revision)`, and a mask read
        // from a file has the revision the READER left on it -- which counts
        // the bricks it inserted. Two projects whose active body shares an id
        // and a mask brick count would then hit each other's cache and the
        // card would stand there naming the wrong percentage.
        self.mask_card = None;
        // So is the overhang view's plate, on the history's count and the
        // bounds: the workbench's history counts from nothing as this one
        // did, and the bounds are to a whole brick.
        self.overhang.plate = None;
        // The ring's point on the surface, and the body it was on: the next
        // move of the pointer finds them again.
        self.hover = None;
        self.hover_body = None;
        // The points measured; whether the model that lay down is to be
        // stood up; and the turn that was made of it (issue 346).
        self.measure.forget_the_points();
        // What is asked about a body of the document that went, by an id that
        // the next one has as well (issue 804), and which way up it goes.
        self.question = None;
        self.facing.spent = false;
        // Another document's layer is another layer, whatever its number: a
        // varnish is in hand on a Varnish layer and on no other (issue 339).
        self.painting.varnish = self.on_a_varnish_layer();
        // A row's picture is kept by the row's number as well, and is marked
        // by the remesh of the whole document that follows every swap.
    }

    /// [`Self::replace_document`] where the document that went is thrown
    /// away, for the callers that hand back no task. A release asks nothing
    /// of the runtime (each writes a file or makes an undo entry, and
    /// returns no task), so there is nothing to hand on; the assertion says
    /// so, for the day one does.
    ///
    /// What `comes` is decides which size each tool has over it
    /// (`app/tool_own/between_runs.rs`): whether the tool in hand has one of
    /// its own there, and not the one in hand.
    pub(super) fn put_document(&mut self, doc: Document, comes: Comes<'_>) -> bool {
        let sizes = self.sizes_for(comes);
        // Nobody wants a crash net of what goes. See `app/autosave.rs`.
        self.give_up_autosave();
        // Nor the rest of a drag on it. See `app/rows.rs`.
        self.drop_the_drag_owed();
        let (_, paid) = self.replace_document(|_| doc.into());
        // An answer that let the document go was about the one that went.
        self.let_go = None;
        // A deleted body the gesture just ended let go was that one's too.
        self.let_a_body_go = false;
        // And so was what it is kept as, and a question about its name.
        self.shelf.another_document();
        debug_assert_eq!(paid.units(), 0, "a release paid at a swap asked for a task");
        // And the sizes the tools were left at were for it. Not in
        // `replace_document`: a visit to the workbench is to set brushes up,
        // and what is set there is for the document that waits.
        self.tools_go_on(sizes)
    }

    /// Whether a gesture that writes a body, or is about to, is in
    /// progress: a stroke, let go or not, that is not all laid, or a drag
    /// of the brush, the mask, a cut or a gizmo's handle. A body is not
    /// exchanged under one (`app/long_work.rs`). Turning the view is none,
    /// nor is a slider held, whose release acts on whatever body is there.
    pub(super) fn has_a_body_in_hand(&self) -> bool {
        let dragged = self.drag.is_some_and(|drag| match drag.kind {
            DragKind::Sculpt(..)
            | DragKind::Cutting(..)
            | DragKind::Masking(..)
            | DragKind::Transforming(..) => true,
            DragKind::Orbit
            | DragKind::Pan
            | DragKind::Sizing
            | DragKind::Selecting
            | DragKind::Refused => false,
        });
        dragged
            || self.rows_owed()
            || !self.painting.waiting.is_empty()
            || self.doc.bodies().any(|(_, volume)| volume.is_recording())
    }

    /// End every gesture in progress on the document in place, as letting
    /// go would: before that document is left, or the window closed. Every
    /// release owed is paid, and then each kind of gesture is ended by
    /// name, for one held with nothing owed. Afterwards nothing is owed and
    /// no gesture is held.
    pub(super) fn end_gestures(&mut self) -> Task<Message> {
        // The drag first, a stroke or any other: see `app/dropped_drag.rs`.
        self.end_the_drag(Ending::Dropped);
        // A stroke let go, or laid along a sketch, that is still being laid:
        // `app/shape_reading.rs`, `app/rows.rs`.
        self.finish_waiting_stamps();
        self.finish_owed_rows();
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
        // S or U held: the number it moved is the brush's, and is nothing
        // of the document, but its anchor is. `app/sizing.rs`
        self.sizing = None;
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
