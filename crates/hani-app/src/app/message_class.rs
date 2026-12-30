// SPDX-License-Identifier: AGPL-3.0-only

//! What `update` needs to know of a message before it does what the
//! message says: [`Message::class`] (issue 426).
//!
//! Before it, eleven guards each kept a list of their own, most with a
//! default arm, so a message added to [`Message`] was never asked about:
//! the shelf's saves were left out of what leaves the workbench, and
//! saved the test piece under the document's name. Here every variant is
//! named in one `match` with no wildcard, and every arm spells out every
//! fact, so a new message does not compile until each guard has an
//! answer for it, and a new fact does not compile until each message has.
//!
//! The guards themselves stay where they are used, each a reader of one
//! fact with its reasons beside it: `keeps_the_gizmo_armed`,
//! `dismisses_the_welcome`, `closes_the_file_menu` and
//! `keeps_the_rename_open` in `app.rs`, `said::is_an_action` and
//! `said::is_a_press_or_release`, `flush::done_by_a_person`,
//! `rows::lets_rows_wait`, `shape_reading::lets_stamps_wait` and
//! `shape_reading::reads_the_films`, `workbench::leaves_the_bench`,
//! `folds::may_add_rows`, `dropped_drag::lets_a_stroke_go_on` and
//! `saving::waits_for_a_save`. `app/message_class_tests.rs` pins what each
//! answers for every message.
//!
//! Being an action is what lets the line a message writes win over the
//! prompt of the tool in hand (`app/said.rs`). So the reply to something a
//! person asked for, a file picked, a download or a printer's answer, is
//! one, and so is a press of the rebuild banner's button; a reply that
//! writes nothing leaves the line as it was (issue 488).
//!
//! A message that carries a message of its own is matched inside where
//! the answers differ there (the pointer's events, a finger's phases, the
//! shelf's messages, an answer that comes back among a feature's
//! messages), and whole where every message inside answers alike. A key
//! is asked whether it waits for the next key ([`waits_for_the_next_key`]),
//! and whether it does nothing itself ([`does_nothing_itself`]).

use crate::message::{
    AfterFetch, ConfirmChoice, CoresMessage, DecalMessage, MapsMessage, Message, ModelsMessage,
    PointerEvent, ReferenceMessage, ScaleMessage, ShelfMessage, SnipMessage, StudioMessage,
    TouchPhase, TurnMessage,
};

/// The facts about one message that the guards of `update` ask. Each is
/// read by the guard of the same name; see the module documentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Class {
    pub(super) keeps_the_gizmo_armed: bool,
    pub(super) dismisses_the_welcome: bool,
    pub(super) closes_the_file_menu: bool,
    pub(super) keeps_the_rename_open: bool,
    pub(super) is_an_action: bool,
    pub(super) done_by_a_person: bool,
    pub(super) is_a_press_or_release: bool,
    pub(super) lets_rows_wait: bool,
    pub(super) lets_stamps_wait: bool,
    pub(super) reads_the_films: bool,
    pub(super) leaves_the_bench: bool,
    pub(super) may_add_rows: bool,
    pub(super) lets_a_stroke_go_on: bool,
    pub(super) waits_for_a_save: bool,
}

/// Most messages: somebody's action, which may add a row, and asks
/// nothing else of the guards. A held gesture is finished first, a stroke
/// among them, a rename is committed, owed rows and stamps are laid.
const ACTION: Class = Class {
    keeps_the_gizmo_armed: false,
    dismisses_the_welcome: false,
    closes_the_file_menu: false,
    keeps_the_rename_open: false,
    is_an_action: true,
    done_by_a_person: true,
    is_a_press_or_release: false,
    lets_rows_wait: false,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: false,
    may_add_rows: true,
    lets_a_stroke_go_on: false,
    waits_for_a_save: false,
};

/// An answer that came back by itself, a wake of the clock or a device, or
/// the pointer over a picture: no one's action, and nothing held is let go
/// for it. None reads or changes the body.
const BY_ITSELF: Class = Class {
    keeps_the_gizmo_armed: false,
    dismisses_the_welcome: false,
    closes_the_file_menu: false,
    keeps_the_rename_open: false,
    is_an_action: false,
    done_by_a_person: false,
    is_a_press_or_release: false,
    lets_rows_wait: true,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: false,
    may_add_rows: true,
    lets_a_stroke_go_on: true,
    waits_for_a_save: false,
};

/// The answer to something a person asked for: a file picked, a download
/// or a printer's reply, a timing, what a browser keeps. An action, whose
/// status line wins over a prompt as its asking's would; but it comes when
/// it comes, and is not done by anyone now, so it pays no number its
/// release (issue 496).
const ANSWER: Class = Class {
    keeps_the_gizmo_armed: false,
    dismisses_the_welcome: false,
    closes_the_file_menu: false,
    keeps_the_rename_open: false,
    is_an_action: true,
    done_by_a_person: false,
    is_a_press_or_release: false,
    lets_rows_wait: false,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: false,
    may_add_rows: true,
    lets_a_stroke_go_on: true,
    waits_for_a_save: false,
};

/// What a person does in the middle of a stroke and goes on with it: an
/// action, with the stroke's button still down.
const IN_A_STROKE: Class = Class {
    keeps_the_gizmo_armed: false,
    dismisses_the_welcome: false,
    closes_the_file_menu: false,
    keeps_the_rename_open: false,
    is_an_action: true,
    done_by_a_person: true,
    is_a_press_or_release: false,
    lets_rows_wait: false,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: false,
    may_add_rows: true,
    lets_a_stroke_go_on: true,
    waits_for_a_save: false,
};

/// The answer that takes what a person picked in hand: a brush, a map, a
/// model, a decal, a stamp's picture. An answer, and a change of what is in
/// hand.
const TAKEN_IN_HAND: Class = Class {
    keeps_the_gizmo_armed: false,
    dismisses_the_welcome: false,
    closes_the_file_menu: false,
    keeps_the_rename_open: false,
    is_an_action: true,
    done_by_a_person: false,
    is_a_press_or_release: false,
    lets_rows_wait: false,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: false,
    may_add_rows: true,
    lets_a_stroke_go_on: false,
    waits_for_a_save: false,
};

/// A key, a menu shut, the end of a sizing or a peek: what happens round
/// a gesture without ending it.
const ROUND_A_GESTURE: Class = Class {
    keeps_the_gizmo_armed: true,
    dismisses_the_welcome: false,
    closes_the_file_menu: false,
    keeps_the_rename_open: true,
    is_an_action: true,
    done_by_a_person: true,
    is_a_press_or_release: false,
    lets_rows_wait: false,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: false,
    may_add_rows: true,
    lets_a_stroke_go_on: true,
    waits_for_a_save: false,
};

/// What the welcome card and the File menu both offer, and what opens
/// another document in this one's place.
const OPENS_ANOTHER: Class = Class {
    keeps_the_gizmo_armed: false,
    dismisses_the_welcome: true,
    closes_the_file_menu: true,
    keeps_the_rename_open: false,
    is_an_action: true,
    done_by_a_person: true,
    is_a_press_or_release: false,
    lets_rows_wait: false,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: true,
    may_add_rows: true,
    lets_a_stroke_go_on: false,
    waits_for_a_save: true,
};

/// Keeping the document, or replacing or closing it: a request that may
/// stop to ask about unsaved work (closing the window, installing an
/// update, saving from the shelf), or the step that comes
/// after a choice or a question. About the document, so it leaves the
/// workbench first.
const ABOUT_THE_DOCUMENT: Class = Class {
    keeps_the_gizmo_armed: false,
    dismisses_the_welcome: false,
    closes_the_file_menu: false,
    keeps_the_rename_open: false,
    is_an_action: true,
    done_by_a_person: true,
    is_a_press_or_release: false,
    lets_rows_wait: false,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: true,
    may_add_rows: true,
    lets_a_stroke_go_on: false,
    waits_for_a_save: false,
};

/// Letting the document go, by closing the window, by a start again or for a
/// sculpt off the shelf: about the document as the ones above, and it waits for a save under way, so
/// that what is let go is known to be in its file or is asked about.
const LETS_THE_DOCUMENT_GO: Class = Class {
    keeps_the_gizmo_armed: false,
    dismisses_the_welcome: false,
    closes_the_file_menu: false,
    keeps_the_rename_open: false,
    is_an_action: true,
    done_by_a_person: true,
    is_a_press_or_release: false,
    lets_rows_wait: false,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: true,
    may_add_rows: true,
    lets_a_stroke_go_on: false,
    waits_for_a_save: true,
};

impl Message {
    /// What the guards of `update` need to know of this message.
    pub(super) fn class(&self) -> Class {
        match self {
            // The frame and the pointer moving: nobody's action, most of
            // the messages there are, and what every held thing waits
            // through. Every event of the pointer keeps a gizmo armed: the
            // gesture itself, and the camera moves made round it.
            Message::Frame | Message::Pointer(PointerEvent::Moved { .. } | PointerEvent::Left | PointerEvent::Entered) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                is_an_action: false,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: true,
                lets_stamps_wait: true,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: false,
                lets_a_stroke_go_on: true,
                waits_for_a_save: false,
            },
            Message::Pointer(PointerEvent::Pressed { .. }) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: true,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: true,
                waits_for_a_save: false,
            },
            Message::Pointer(PointerEvent::Released { .. }) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: true,
                lets_rows_wait: true,
                lets_stamps_wait: true,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: true,
                waits_for_a_save: false,
            },
            Message::Pointer(PointerEvent::Scrolled { .. }) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                is_an_action: false,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: true,
                waits_for_a_save: false,
            },
            Message::Pointer(PointerEvent::Modifiers { .. }) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                is_an_action: false,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: true,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: true,
                waits_for_a_save: false,
            },
            Message::Pointer(PointerEvent::Touch { phase: TouchPhase::Moved, .. }) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                is_an_action: false,
                done_by_a_person: false,
                is_a_press_or_release: true,
                lets_rows_wait: true,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: true,
                waits_for_a_save: false,
            },
            Message::Pointer(PointerEvent::Touch { phase: TouchPhase::Down, .. }) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: true,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: true,
                waits_for_a_save: false,
            },
            // Lifted, a finger is the button coming up. One that began
            // nothing is a click, whose press finishes what is owed itself
            // (`Hani::on_pointer`).
            Message::Pointer(PointerEvent::Touch { phase: TouchPhase::Up, .. }) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: true,
                lets_rows_wait: true,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: true,
                waits_for_a_save: false,
            },
            // A pen's sample is taken at the top of `update`, before the
            // guards; its stamps wait as the pointer's do.
            Message::PenSample(_) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                is_an_action: false,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: true,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: true,
                waits_for_a_save: false,
            },
            // The SpaceMouse and the kernel's pen send a wake, and their
            // moves are taken on the frame. The window measured (its
            // screen's height, the system's factor) and the pointer over
            // the turn picture are nobody's doing either: a hover is the
            // pointer moving, and writes nothing.
            Message::Wake
            | Message::CardLost
            | Message::PageHidden
            | Message::CardBack
            | Message::UpdateChecked(_)
            | Message::GraphicsNamed(_)
            | Message::Scale(ScaleMessage::MonitorMeasured(_) | ScaleMessage::SystemMeasured(_))
            | Message::Turn(TurnMessage::Moved(_) | TurnMessage::Left) => BY_ITSELF,
            // The brush's size and strength set, by a key or a number: the
            // stroke goes on with them. The keys that show the mask, throw
            // the lens (which ends what is drawn through it,
            // `Hani::project`) and set the mirror; undo and redo, and a
            // button of the pen that is set to one, which end the stroke
            // themselves (`Hani::settled_for_a_history_step`); and the
            // pointer coming up over the turn picture, which the stroke's
            // own release follows.
            Message::SizingStarted(..)
            | Message::BrushRadiusScaled(..)
            | Message::BrushRadiusChanged(..)
            | Message::BrushStrengthChanged(..)
            | Message::MaskPeekStarted
            | Message::Lens(..)
            | Message::SymmetryAxisToggled(..)
            | Message::PenButton(..)
            | Message::Undo
            | Message::Redo
            | Message::Turn(..) => IN_A_STROKE,
            // A modifier or a lock pressed alone is held round a gesture
            // (Shift for a slider's fine step, Ctrl before the wheel, AltGr
            // on the way to a character), and a dead key or Compose is on
            // the way to a character: nobody's action yet, so it does not
            // pay a number its release mid-drag
            // (`Hani::pay_what_others_owe`).
            Message::KeyPressed { key, .. } if waits_for_the_next_key(key) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                is_an_action: false,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: true,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: true,
                waits_for_a_save: false,
            },
            // A letter does nothing itself: what it asks for is a message of
            // its own, sent after it, and that one is asked whether a row
            // waits. A letter that asks for nothing changes nothing.
            Message::KeyPressed { key, .. } if does_nothing_itself(key) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: true,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: true,
                waits_for_a_save: false,
            },
            Message::Studio(
                StudioMessage::BrushImported(_) | StudioMessage::StampImageLoaded(_),
            )
            | Message::Models(ModelsMessage::FileTaken(_))
            | Message::Maps(MapsMessage::Taken(_))
            | Message::Decal(DecalMessage::TakenIn(_)) => TAKEN_IN_HAND,
            // Answers: a file picked, a download, a printer, a timing, what
            // a browser keeps, a picture of the window taken.
            Message::PrinterAnswered(..)
            | Message::PaletteSynced(..)
            | Message::UpdateDownloaded(..)
            | Message::UpdateInstalled(_, Err(_))
            | Message::FitTestChosen(..)
            | Message::LinkUnopened(..)
            | Message::Cores(CoresMessage::Measured(_))
            | Message::Reference(ReferenceMessage::Loaded(..))
            | Message::Snip(SnipMessage::Captured(_) | SnipMessage::SaveChosen(_))
            | Message::Shelf(
                ShelfMessage::Listed(_)
                | ShelfMessage::Fetched { then: AfterFetch::Download, .. }
                | ShelfMessage::Deleted { .. },
            ) => ANSWER,
            // The end of an update asks about the document and closes the
            // window, as a close does, and waits for a save under way.
            Message::UpdateInstalled(_, Ok(_)) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: true,
                may_add_rows: true,
                lets_a_stroke_go_on: true,
                waits_for_a_save: true,
            },
            // A save or an autosave is down, or is not, in a file or in a
            // browser. Its line is said over a prompt, and it comes in the
            // middle of whatever is being done, which goes on.
            Message::SaveAnswered | Message::Shelf(ShelfMessage::Saved { .. }) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                is_an_action: true,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: true,
                lets_stamps_wait: true,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: true,
                waits_for_a_save: false,
            },
            // The answers that keep the document or put another in its
            // place: about the document, as their asking was.
            Message::SaveChosen(_)
            | Message::SavedThenContinue(_)
            | Message::ImportChosen(_) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: true,
                may_add_rows: true,
                lets_a_stroke_go_on: false,
                waits_for_a_save: false,
            },
            // And the ones that put another document in this one's place: a
            // file chosen, a mesh read, a sculpt a browser kept.
            Message::OpenChosen(_)
            | Message::ImportLoaded(_)
            | Message::Shelf(ShelfMessage::Fetched { then: AfterFetch::Open { .. }, .. }) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: true,
                may_add_rows: true,
                lets_a_stroke_go_on: false,
                waits_for_a_save: true,
            },
            Message::KeyPressed { .. }
            | Message::MenuClosed
            | Message::SizingEnded(_)
            | Message::MaskPeekEnded => ROUND_A_GESTURE,
            // Framing the active body is how a user gets back to what they
            // are placing, and changes no document state at all: a stroke
            // goes on through it as through the other moves of the camera.
            Message::CameraFramedOnActive => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: true,
                waits_for_a_save: false,
            },
            // Changing the tool keeps a placement going, and ends a stroke
            // of the tool put down.
            Message::ToolChanged(_) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: false,
                waits_for_a_save: false,
            },
            Message::BodyRenameEdited(_) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: false,
                waits_for_a_save: false,
            },
            Message::WelcomeClosed => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: true,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: false,
                waits_for_a_save: false,
            },
            // The sculpts a browser keeps (`app/shelf.rs`): offered by the
            // welcome card, and about the document, whose name the card
            // offers to save under.
            Message::Shelf(ShelfMessage::Opened) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: true,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: true,
                may_add_rows: true,
                lets_a_stroke_go_on: false,
                waits_for_a_save: false,
            },
            Message::NewSculpt
            | Message::OpenRequested
            | Message::ImportRequested
            | Message::OpenRecent(_) => OPENS_ANOTHER,
            // The File menu's entries that ask after the printer, or take
            // away a crash net unopened, and nothing of the document. The
            // net is taken away once no thread writes, which a save does.
            Message::DiscardAutosave => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: true,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: false,
                waits_for_a_save: true,
            },
            Message::PrinterChecked => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: true,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: false,
                waits_for_a_save: false,
            },
            // The File menu's entry that puts the crash net in the
            // document's place, and the ones that keep the document.
            Message::RecoverAutosave => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: true,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: true,
                may_add_rows: true,
                lets_a_stroke_go_on: false,
                waits_for_a_save: true,
            },
            Message::SaveRequested
            | Message::SaveAsRequested
            | Message::Shelf(ShelfMessage::ToComputer) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: true,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: true,
                may_add_rows: true,
                lets_a_stroke_go_on: false,
                waits_for_a_save: false,
            },
            // An export, and the 3MF a slicer is handed, bake the colours
            // the films are put together into, so they are finished first.
            Message::ExportRequested(_) | Message::OpenInSlicer => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: true,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: true,
                leaves_the_bench: true,
                may_add_rows: true,
                lets_a_stroke_go_on: false,
                waits_for_a_save: false,
            },
            // The file an export is written to: an answer, about the
            // document.
            Message::ExportChosen(..) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: true,
                leaves_the_bench: true,
                may_add_rows: true,
                lets_a_stroke_go_on: false,
                waits_for_a_save: false,
            },
            Message::Export(_)
            | Message::FitTestRequested
            | Message::Shelf(ShelfMessage::SaveHere | ShelfMessage::ReplaceTaken) => {
                ABOUT_THE_DOCUMENT
            }
            Message::ResetSphere
            | Message::CloseRequested(_)
            | Message::Shelf(ShelfMessage::Open(_))
            // Installing an update closes the window, as closing it does.
            | Message::UpdateInstallRequested(_) => LETS_THE_DOCUMENT_GO,
            // Asks only for the window's own close, which waits.
            Message::WindowClose => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: true,
                may_add_rows: true,
                lets_a_stroke_go_on: false,
                waits_for_a_save: false,
            },
            // The prompt answered with what lets the work go, which waits to
            // hear whether it is saved.
            Message::ConfirmAnswered(ConfirmChoice::Discard) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                is_an_action: true,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
                lets_a_stroke_go_on: false,
                waits_for_a_save: true,
            },
            Message::Shelf(
                ShelfMessage::Closed
                | ShelfMessage::NameTyped(_)
                | ShelfMessage::NameAgain
                | ShelfMessage::Download(_)
                | ShelfMessage::Delete(_),
            ) => ACTION,
            Message::PaletteSyncRequested
            | Message::BugReportOpened
            | Message::BugReportEdited(..)
            | Message::BugReportDetailToggled(..)
            | Message::BugReportSubmitted
            | Message::BugReportCopied
            | Message::BugReportDismissed
            | Message::BrushKindChanged(..)
            | Message::FalloffChanged(..)
            | Message::PatternChanged(..)
            | Message::PatternScaleChanged(..)
            | Message::PatternDepthChanged(..)
            | Message::Radial(..)
            | Message::DynamicRadiusToggled(..)
            | Message::PressedNothing
            | Message::OrientFace(..)
            | Message::Facing(..)
            | Message::OrientPromptAnswered(..)
            | Message::TopMenuToggled(..)
            | Message::DiagnosticsCopied
            | Message::IssueOpened
            | Message::FieldEdited(..)
            | Message::FieldSet(..)
            | Message::FieldReleased(..)
            | Message::FieldDropped(..)
            | Message::RailChosen(..)
            | Message::WorkspaceChosen(..)
            | Message::WorkspaceBack
            | Message::DockTabChosen(..)
            | Message::LibraryKey(..)
            | Message::KeyMenuOpened(..)
            | Message::KeyPut(..)
            | Message::KeyMenuClosed
            | Message::PressedElsewhere
            | Message::PreferencesOpened
            | Message::PreferencesClosed
            | Message::ShortcutsOpened
            | Message::ShortcutsClosed
            | Message::LongWorkStopped
            | Message::Help(..)
            | Message::About(..)
            | Message::Boolean(..)
            | Message::Kept(..)
            | Message::Lighting(..)
            | Message::Snip(..)
            | Message::PenButtonSet(..)
            | Message::PressureToggled(..)
            | Message::PressureCurveChanged(..)
            | Message::TiltToggled(..)
            | Message::ResetPressurePeak
            | Message::RecentCleared
            | Message::WelcomeOpened
            | Message::UpdateDownloadRequested
            | Message::UpdateRevertRequested
            | Message::UpdateInstallPressed
            | Message::UpdateCheckSet(..)
            | Message::LinkOpened(..)
            | Message::WelcomeOnStartupSet(..)
            | Message::Resample(..)
            | Message::WorkingSize(..)
            | Message::WorkingSizeSet
            | Message::TitleBarDragged
            | Message::TitleBarDoubleClicked
            | Message::WindowMinimise
            | Message::ResizeStarted(..)
            | Message::ConfirmAnswered(ConfirmChoice::Save | ConfirmChoice::Cancel)
            | Message::CloseAnswered(_)
            | Message::SpaceMouse(..)
            | Message::SectionToggled(..)
            | Message::PreferencesFolded(..)
            | Message::StatsToggled
            // The rebuild banner's button, pressed (issue 488).
            | Message::ViewRebuilt
            | Message::BodySelected(..)
            | Message::BodyVisibilityToggled(..)
            | Message::ActiveBodyVisibilityToggled
            | Message::EveryBodyShown
            | Message::PrimitiveMenuToggled
            | Message::PrimitiveAdded(..)
            | Message::BodyDeleted
            | Message::BodyDeleteConfirmed
            | Message::BodyDeleteCancelled
            | Message::BodyRenameBegan(..)
            | Message::BodyRenameSubmitted
            | Message::BodyDuplicated
            | Message::BodyMergedDown
            | Message::BodyMergeConfirmed
            | Message::BodyMergeCancelled
            | Message::BodySplit
            | Message::BodySplitConfirmed
            | Message::BodySplitCancelled
            | Message::BodyGrouped
            | Message::BodyUngrouped
            | Message::BodyRowDragged { .. }
            | Message::FolderCollapseToggled(..)
            | Message::FolderDeleted(..)
            | Message::SoloEntered(..)
            | Message::SoloExited
            | Message::ExplodeToggled
            | Message::SoloActiveToggled
            | Message::OthersSeeThroughToggled
            | Message::ThumbnailsToggled
            | Message::ShowMaskToggled
            | Message::MaskTintChanged(..)
            | Message::Studio(..)
            | Message::Form(..)
            | Message::Hollow(..)
            | Message::Deform(..)
            | Message::SmoothBody(..)
            | Message::Reference(..)
            | Message::Keep(..)
            | Message::Scale(..)
            | Message::Ceiling(..)
            | Message::DockWidth(..)
            | Message::Revolve(..)
            | Message::Add(..)
            | Message::Models(..)
            | Message::Maps(..)
            | Message::Workbench(..)
            | Message::Measure(..)
            | Message::TextureSizeChanged(..)
            | Message::FlatPaintToggled
            | Message::ShowPaintToggled
            | Message::ShowCavityToggled
            | Message::ExportDetailChanged(..)
            | Message::KeySettingChanged(..)
            | Message::Overhang(..)
            | Message::Painting(..)
            | Message::Layers(..)
            | Message::Rack(..)
            | Message::Designer(..)
            | Message::Cores(..)
            | Message::Ring(..)
            | Message::Sketch(..)
            | Message::Airbrush(..)
            | Message::Coats(..)
            | Message::Decal(..)
            | Message::PaintTouchChosen(..)
            | Message::PaintTouchChanged(..)
            | Message::MaskCleared
            | Message::MaskInverted
            | Message::MaskAllApplied
            | Message::MaskFilterChosen(..)
            | Message::MaskAmountChanged(..)
            | Message::MaskAmountReleased
            | Message::MaskGenerated(..)
            | Message::MaskFeatureChanged(..)
            | Message::MaskThicknessChanged(..)
            | Message::BodySplitMasked => ACTION,
        }
    }
}

/// Whether `key`, pressed alone, waits for the key after it and is not yet
/// anything done:
/// - one of the toolkit's modifier and lock keys, the first section of
///   iced's `key::Named`, which is the W3C's list of modifier keys;
/// - Compose, which starts a character made of the keys after it;
/// - `Unidentified`, which is what iced_winit 0.14 makes of a dead key (an
///   accent on a French, German or US International layout). No shortcut
///   reads it (`Hani::on_key` does nothing with it).
pub(super) fn waits_for_the_next_key(key: &iced::keyboard::Key) -> bool {
    use iced::keyboard::key::Named;
    matches!(
        key,
        iced::keyboard::Key::Unidentified
            | iced::keyboard::Key::Named(Named::Compose)
            | iced::keyboard::Key::Named(
                Named::Alt
                    | Named::AltGraph
                    | Named::CapsLock
                    | Named::Control
                    | Named::Fn
                    | Named::FnLock
                    | Named::NumLock
                    | Named::ScrollLock
                    | Named::Shift
                    | Named::Symbol
                    | Named::SymbolLock
                    | Named::Meta
                    | Named::Hyper
                    | Named::Super
            )
    )
}

/// Whether `Hani::on_key` does nothing with `key` but send on the message a
/// shortcut's letter stands for, which has a class of its own. Of the named
/// keys, it acts on five.
pub(super) fn does_nothing_itself(key: &iced::keyboard::Key) -> bool {
    use iced::keyboard::{Key, key::Named};
    !matches!(
        key,
        Key::Named(Named::Escape | Named::Tab | Named::Enter | Named::Backspace | Named::Space)
    )
}
