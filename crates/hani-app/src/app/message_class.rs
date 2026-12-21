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
//! `said::ends_a_job` (both of [`Whose`]) and
//! `said::is_a_press_or_release`, `flush::done_by_a_person`,
//! `rows::lets_rows_wait`, `shape_reading::lets_stamps_wait` and
//! `shape_reading::reads_the_films`, `workbench::leaves_the_bench` and
//! `folds::may_add_rows`. `app/message_class_tests.rs` pins what each
//! answers for every message.
//!
//! A message that carries a message of its own is matched inside where
//! the answers differ there (the pointer's events, a finger's phases, the
//! shelf's messages, an answer that comes back among a feature's
//! messages), and whole where every message inside answers alike. A key
//! is asked whether it waits for the next key ([`waits_for_the_next_key`]).

use crate::message::{
    CoresMessage, DecalMessage, MapsMessage, Message, ModelsMessage, PointerEvent,
    ReferenceMessage, ScaleMessage, ShelfMessage, SnipMessage, StudioMessage, TouchPhase,
    TurnMessage,
};

/// The facts about one message that the guards of `update` ask. Each is
/// read by the guard of the same name; see the module documentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Class {
    pub(super) keeps_the_gizmo_armed: bool,
    pub(super) dismisses_the_welcome: bool,
    pub(super) closes_the_file_menu: bool,
    pub(super) keeps_the_rename_open: bool,
    pub(super) whose: Whose,
    pub(super) done_by_a_person: bool,
    pub(super) is_a_press_or_release: bool,
    pub(super) lets_rows_wait: bool,
    pub(super) lets_stamps_wait: bool,
    pub(super) reads_the_films: bool,
    pub(super) leaves_the_bench: bool,
    pub(super) may_add_rows: bool,
}

/// Whose doing a message is, as the status line asks it (`app/said.rs`):
/// whether what it writes wins over the prompt of the tool in hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Whose {
    /// Somebody's action: a press, a key, a button, and a file dialog's
    /// answer, which ends the person's own action. What it writes is what
    /// an action said, and wins over the prompt; what it changes in hand
    /// brings the prompt back.
    Action,
    /// The end of a background job: a download, a printer's answer, a
    /// picture or a list read, a timing. Not an action (decided by the
    /// maintainer on 2026-12-20, issue 488), but what it writes is judged
    /// as an action's is, so that its own line, or why it failed, wins
    /// over a prompt; what it does not write leaves what was said.
    Job,
    /// Nobody's: the frame, a wake, the pointer moving, the wheel, a pen's
    /// sample, a modifier alone, a hover, the window measured, an update
    /// offered. What it writes never wins over a prompt.
    Nobody,
}

/// Most messages: somebody's action, which may add a row, and asks
/// nothing else of the guards. A held gesture is finished first, a rename
/// is committed, owed rows and stamps are laid.
const ACTION: Class = Class {
    keeps_the_gizmo_armed: false,
    dismisses_the_welcome: false,
    closes_the_file_menu: false,
    keeps_the_rename_open: false,
    whose: Whose::Action,
    done_by_a_person: true,
    is_a_press_or_release: false,
    lets_rows_wait: false,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: false,
    may_add_rows: true,
};

/// An answer that came back by itself, a wake of the clock or a device, or
/// the pointer over a picture: no one's action, and nothing held is let go
/// for it.
const BY_ITSELF: Class = Class {
    keeps_the_gizmo_armed: false,
    dismisses_the_welcome: false,
    closes_the_file_menu: false,
    keeps_the_rename_open: false,
    whose: Whose::Nobody,
    done_by_a_person: false,
    is_a_press_or_release: false,
    lets_rows_wait: false,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: false,
    may_add_rows: true,
};

/// The end of a job a person began: a download or a printer's reply, a
/// timing, what a browser keeps, a picture or a file read in, a picture
/// of the window taken ([`Whose::Job`]). It comes when it comes,
/// and is not done by anyone now, so it pays no number its release (issue
/// 496). Every other fact is the file dialog's answer's ([`ANSWER`]).
const JOB_ENDED: Class = Class {
    keeps_the_gizmo_armed: false,
    dismisses_the_welcome: false,
    closes_the_file_menu: false,
    keeps_the_rename_open: false,
    whose: Whose::Job,
    done_by_a_person: false,
    is_a_press_or_release: false,
    lets_rows_wait: false,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: false,
    may_add_rows: true,
};

/// A file dialog's answer: the file picked, or none. It ends the person's
/// own action, and so is an action, whose status line wins over a prompt
/// as its asking's would; but it comes when it comes, and is not done by
/// anyone now, so it pays no number its release (issue 496).
const ANSWER: Class = Class {
    keeps_the_gizmo_armed: false,
    dismisses_the_welcome: false,
    closes_the_file_menu: false,
    keeps_the_rename_open: false,
    whose: Whose::Action,
    done_by_a_person: false,
    is_a_press_or_release: false,
    lets_rows_wait: false,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: false,
    may_add_rows: true,
};

/// A key, a menu shut, the end of a sizing or a peek: what happens round
/// a gesture without ending it.
const ROUND_A_GESTURE: Class = Class {
    keeps_the_gizmo_armed: true,
    dismisses_the_welcome: false,
    closes_the_file_menu: false,
    keeps_the_rename_open: true,
    whose: Whose::Action,
    done_by_a_person: true,
    is_a_press_or_release: false,
    lets_rows_wait: false,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: false,
    may_add_rows: true,
};

/// What the welcome card and the File menu both offer, and what opens
/// another document in this one's place.
const OPENS_ANOTHER: Class = Class {
    keeps_the_gizmo_armed: false,
    dismisses_the_welcome: true,
    closes_the_file_menu: true,
    keeps_the_rename_open: false,
    whose: Whose::Action,
    done_by_a_person: true,
    is_a_press_or_release: false,
    lets_rows_wait: false,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: true,
    may_add_rows: true,
};

/// Keeping the document, or replacing or closing it: a request that may
/// stop to ask about unsaved work (closing the window, installing an
/// update, saving or opening from the shelf), or the step that comes
/// after a choice or a question. About the document, so it leaves the
/// workbench first.
const ABOUT_THE_DOCUMENT: Class = Class {
    keeps_the_gizmo_armed: false,
    dismisses_the_welcome: false,
    closes_the_file_menu: false,
    keeps_the_rename_open: false,
    whose: Whose::Action,
    done_by_a_person: true,
    is_a_press_or_release: false,
    lets_rows_wait: false,
    lets_stamps_wait: false,
    reads_the_films: false,
    leaves_the_bench: true,
    may_add_rows: true,
};

impl Message {
    /// What the guards of `update` need to know of this message.
    pub(super) fn class(&self) -> Class {
        match self {
            // The frame and the pointer moving: nobody's action, most of
            // the messages there are, and what every held thing waits
            // through. Every event of the pointer keeps a gizmo armed: the
            // gesture itself, and the camera moves made round it.
            Message::Frame | Message::Pointer(PointerEvent::Moved { .. }) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                whose: Whose::Nobody,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: true,
                lets_stamps_wait: true,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: false,
            },
            Message::Pointer(PointerEvent::Pressed { .. }) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                whose: Whose::Action,
                done_by_a_person: true,
                is_a_press_or_release: true,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
            },
            Message::Pointer(PointerEvent::Released { .. }) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                whose: Whose::Action,
                done_by_a_person: true,
                is_a_press_or_release: true,
                lets_rows_wait: true,
                lets_stamps_wait: true,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
            },
            Message::Pointer(PointerEvent::Scrolled { .. }) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                whose: Whose::Nobody,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
            },
            Message::Pointer(PointerEvent::Modifiers { .. }) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                whose: Whose::Nobody,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: true,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
            },
            Message::Pointer(PointerEvent::Touch { phase: TouchPhase::Moved, .. }) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                whose: Whose::Nobody,
                done_by_a_person: false,
                is_a_press_or_release: true,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
            },
            Message::Pointer(PointerEvent::Touch {
                phase: TouchPhase::Down | TouchPhase::Up,
                ..
            }) => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                whose: Whose::Action,
                done_by_a_person: true,
                is_a_press_or_release: true,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
            },
            // A pen's sample is taken at the top of `update`, before the
            // guards; its stamps wait as the pointer's do.
            Message::PenSample(_) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                whose: Whose::Nobody,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: true,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
            },
            // The SpaceMouse and the kernel's pen send a wake, and their
            // moves are taken on the frame. The window measured (its
            // screen's height, the system's factor) and the pointer over
            // the turn picture are nobody's doing either: a hover is the
            // pointer moving, and writes nothing.
            Message::Wake
            | Message::UpdateChecked(_)
            | Message::GraphicsNamed(_)
            | Message::ViewRebuilt
            | Message::Scale(ScaleMessage::MonitorMeasured(_) | ScaleMessage::SystemMeasured(_))
            | Message::Turn(TurnMessage::Moved(_) | TurnMessage::Left) => BY_ITSELF,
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
                whose: Whose::Nobody,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
            },
            // The ends of background jobs: a printer, a download, an install
            // that refused, a timing, what a browser keeps, a picture or a
            // file read in after its dialog (the dialog's answer and the
            // reading come back as one), a picture of the window taken.
            Message::PrinterAnswered(..)
            | Message::PaletteSynced(..)
            | Message::UpdateDownloaded(..)
            | Message::UpdateInstalled(..)
            | Message::Cores(CoresMessage::Measured(_))
            | Message::Studio(
                StudioMessage::BrushImported(_) | StudioMessage::StampImageLoaded(_),
            )
            | Message::Models(ModelsMessage::FileTaken(_))
            | Message::Maps(MapsMessage::Taken(_))
            | Message::Decal(DecalMessage::TakenIn(_))
            | Message::Reference(ReferenceMessage::Loaded(..))
            | Message::Snip(SnipMessage::Captured(_))
            | Message::Shelf(
                ShelfMessage::Listed(_)
                | ShelfMessage::Saved { .. }
                | ShelfMessage::Fetched { .. }
                | ShelfMessage::Deleted { .. },
            ) => JOB_ENDED,
            // The file a dialog gave for a fit test or a snip.
            Message::FitTestChosen(..) | Message::Snip(SnipMessage::SaveChosen(_)) => ANSWER,
            // The dialogs' answers that keep the document or put another in
            // its place: about the document, as their asking was.
            Message::SaveChosen(_)
            | Message::SavedThenContinue(_)
            | Message::OpenChosen(_)
            | Message::ImportChosen(_) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                whose: Whose::Action,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: true,
                may_add_rows: true,
            },
            // The mesh an import read, about the document as its dialog's
            // answer was, and the end of a job: it says what it took in,
            // or why not.
            Message::ImportLoaded(_) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                whose: Whose::Job,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: true,
                may_add_rows: true,
            },
            Message::KeyPressed { .. }
            | Message::MenuClosed
            | Message::SizingEnded
            | Message::MaskPeekEnded => ROUND_A_GESTURE,
            // Changing the tool keeps a placement going; framing the
            // active body is how a user gets back to what they are
            // placing, and changes no document state at all.
            Message::ToolChanged(_) | Message::CameraFramedOnActive => Class {
                keeps_the_gizmo_armed: true,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                whose: Whose::Action,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
            },
            Message::BodyRenameEdited(_) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: true,
                whose: Whose::Action,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
            },
            Message::WelcomeClosed => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: true,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                whose: Whose::Action,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
            },
            // The sculpts a browser keeps (`app/shelf.rs`): offered by the
            // welcome card, and about the document, whose name the card
            // offers to save under.
            Message::Shelf(ShelfMessage::Opened) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: true,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                whose: Whose::Action,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: true,
                may_add_rows: true,
            },
            Message::NewSculpt
            | Message::OpenRequested
            | Message::ImportRequested
            | Message::OpenRecent(_) => OPENS_ANOTHER,
            // The File menu's entry that asks after the printer, and
            // nothing of the document.
            Message::PrinterChecked => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: true,
                keeps_the_rename_open: false,
                whose: Whose::Action,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: false,
                may_add_rows: true,
            },
            // The File menu's entries that keep the document or put
            // another in its place.
            Message::SaveRequested
            | Message::SaveAsRequested
            | Message::RecoverAutosave
            | Message::Shelf(ShelfMessage::ToComputer) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: true,
                keeps_the_rename_open: false,
                whose: Whose::Action,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: false,
                leaves_the_bench: true,
                may_add_rows: true,
            },
            // An export, and the 3MF a slicer is handed, bake the colours
            // the films are put together into, so they are finished first.
            Message::ExportRequested(_) | Message::OpenInSlicer => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: true,
                keeps_the_rename_open: false,
                whose: Whose::Action,
                done_by_a_person: true,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: true,
                leaves_the_bench: true,
                may_add_rows: true,
            },
            // The file an export is written to: an answer, about the
            // document.
            Message::ExportChosen(..) => Class {
                keeps_the_gizmo_armed: false,
                dismisses_the_welcome: false,
                closes_the_file_menu: false,
                keeps_the_rename_open: false,
                whose: Whose::Action,
                done_by_a_person: false,
                is_a_press_or_release: false,
                lets_rows_wait: false,
                lets_stamps_wait: false,
                reads_the_films: true,
                leaves_the_bench: true,
                may_add_rows: true,
            },
            Message::Export(_)
            | Message::FitTestRequested
            | Message::ResetSphere
            | Message::WindowClose
            | Message::CloseRequested(_)
            // Installing an update closes the window, as closing it does.
            | Message::UpdateInstallRequested(_)
            | Message::Shelf(ShelfMessage::SaveHere | ShelfMessage::Open(_)) => ABOUT_THE_DOCUMENT,
            Message::Shelf(
                ShelfMessage::Closed
                | ShelfMessage::NameTyped(_)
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
            | Message::BrushRadiusChanged(..)
            | Message::BrushStrengthChanged(..)
            | Message::FalloffChanged(..)
            | Message::PatternChanged(..)
            | Message::PatternScaleChanged(..)
            | Message::PatternDepthChanged(..)
            | Message::SymmetryAxisToggled(..)
            | Message::Radial(..)
            | Message::BrushRadiusScaled(..)
            | Message::SizingStarted(..)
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
            | Message::PreferencesOpened
            | Message::PreferencesClosed
            | Message::ShortcutsOpened
            | Message::ShortcutsClosed
            | Message::Help(..)
            | Message::About(..)
            | Message::Boolean(..)
            | Message::Kept(..)
            | Message::Lighting(..)
            | Message::Snip(..)
            | Message::PenButton(..)
            | Message::PenButtonSet(..)
            | Message::PressureToggled(..)
            | Message::PressureCurveChanged(..)
            | Message::TiltToggled(..)
            | Message::ResetPressurePeak
            | Message::Undo
            | Message::Redo
            | Message::RecentCleared
            | Message::WelcomeOpened
            | Message::UpdateDownloadRequested
            | Message::UpdateRevertRequested
            | Message::UpdateInstallPressed
            | Message::UpdateCheckSet(..)
            | Message::LinkOpened(..)
            | Message::WelcomeOnStartupSet(..)
            | Message::Resample(..)
            | Message::WorkingSizeTyped(..)
            | Message::WorkingSizeCommitted
            | Message::TitleBarDragged
            | Message::TitleBarDoubleClicked
            | Message::WindowMinimise
            | Message::ResizeStarted(..)
            | Message::ConfirmAnswered(..)
            | Message::SpaceMouse(..)
            | Message::SectionToggled(..)
            | Message::PreferencesFolded(..)
            | Message::StatsToggled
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
            | Message::MaskPeekStarted
            | Message::Studio(..)
            | Message::Form(..)
            | Message::Hollow(..)
            | Message::Deform(..)
            | Message::SmoothBody(..)
            | Message::Reference(..)
            | Message::Keep(..)
            | Message::Scale(..)
            | Message::Lens(..)
            | Message::DockWidth(..)
            | Message::Turn(..)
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
