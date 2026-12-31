// SPDX-License-Identifier: AGPL-3.0-only

//! What `update` needs to know of a message before it does what the
//! message says: [`Message::class`] (issue 426).
//!
//! Before it, eleven guards each kept a list of their own, most with a
//! default arm, so a message added to [`Message`] was never asked about:
//! the shelf's saves were left out of what leaves the workbench, and
//! saved the test piece under the document's name. Here every variant is
//! named in one `match` with no wildcard, so a new message does not compile
//! until it is said what kind it is. A kind is one variant of [`Class`],
//! and what a guard asks is a method of it, which lists the kinds it is
//! true of; so a message is given a kind and not fourteen answers, and
//! there is no message that is, say, a press of no pointer (issue 491).
//! A new kind is asked of each method by hand.
//!
//! The guards themselves stay where they are used, each a reader of one
//! method with its reasons beside it: `keeps_the_gizmo_armed`,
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
//! shelf's messages, the outliner's, the mask's, the document's, its saves'
//! and its exports', the fit test's, the brush's, the keys', the pen's
//! buttons', the workspaces', the view's, the turn's from the cube, the paint
//! touch's, the bug report's, a link's, the updater's, the title bar's, a
//! number's field's, the slicer's and the printer's, the welcome screen's, an
//! answer that comes back among a feature's messages): there every message
//! inside is named, so that a new one is asked. The others are matched
//! whole, for these reasons:
//!
//! * `Window`: every one is [`Class::ByItself`], what the window itself says.
//! * `Lens`: every one is [`Class::Framing`], a change of the view.
//! * `Explode`, `Size`, `Radial`, `Facing`, `Boolean`, `Kept`, `Lighting`,
//!   `Form`, `Hollow`, `Deform`, `SmoothBody`, `Keep`, `DockWidth`,
//!   `Revolve`, `Add`, `Workbench`, `Measure`, `Overhang`, `Painting`,
//!   `Layers`, `Rack`, `Designer`, `Ceiling`, `Navigation`, `Autosave`,
//!   `Ring`, `Sketch`, `Airbrush`, `Coats`, `Pen`, `SpaceMouse`: every one is
//!   a control of one panel or bar, used by a person now.
//! * `Help`, `Preferences` and `Shortcuts`: the same, of a card.
//!
//! An answer that comes back later, put inside one of them, is what splits
//! it. A key is asked whether it waits for the next key
//! ([`waits_for_the_next_key`]), and whether it does nothing itself
//! ([`does_nothing_itself`]).

use crate::app::{
    AfterFetch, BrushMessage, BugReportMessage, ConfirmChoice, CoresMessage, DecalMessage,
    DocumentMessage, ExportMessage, FieldMessage, FitTestMessage, KeysMessage, LinkMessage,
    MapsMessage, MaskMessage, ModelsMessage, OrientMessage, OutlinerMessage, PaintTouchMessage,
    PenButtonMessage, PrintMessage, ReferenceMessage, SaveMessage, ScaleMessage, ShelfMessage,
    SnipMessage, StudioMessage, TitleBarMessage, TurnMessage, UpdateMessage, ViewMessage,
    WelcomeMessage, WorkspaceMessage,
};
use crate::message::{Message, PointerEvent, TouchPhase};

/// What kind of message one is, for the guards of `update`: every kind that
/// some guard answers in a way of its own. What the guards ask is the
/// methods, each read by the guard of the same name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Class {
    /// Most messages: somebody's action, which may add a row, and asks
    /// nothing else of the guards. A held gesture is finished first, a stroke
    /// among them, a rename is committed, owed rows and stamps are laid.
    Action,
    /// An answer that came back by itself, a wake of the clock or a device, or
    /// the pointer over a picture: no one's action, and nothing held is let go
    /// for it. None reads or changes the body.
    ByItself,
    /// The answer to something a person asked for: a file picked, a download
    /// or a printer's reply, a timing, what a browser keeps. An action, whose
    /// status line wins over a prompt as its asking's would; but it comes when
    /// it comes, and is not done by anyone now, so it pays no number its
    /// release (issue 496).
    Answer,
    /// What a person does in the middle of a stroke and goes on with it: an
    /// action, with the stroke's button still down.
    InAStroke,
    /// The answer that takes what a person picked in hand: a brush, a map, a
    /// model, a decal, a stamp's picture. An answer, and a change of what is in
    /// hand.
    TakenInHand,
    /// A key, a menu shut, the end of a sizing or a peek: what happens round
    /// a gesture without ending it.
    RoundAGesture,
    /// What the welcome card and the File menu both offer, and what opens
    /// another document in this one's place.
    OpensAnother,
    /// Keeping the document, or replacing or closing it: a request that may
    /// stop to ask about unsaved work, or the step that comes after a choice
    /// or a question. About the document, so it leaves the workbench first.
    AboutTheDocument,
    /// Letting the document go, by closing the window, by a start again or
    /// for a sculpt off the shelf: about the document as the ones above, and
    /// it waits for a save under way, so that what is let go is known to be
    /// in its file or is asked about.
    LetsTheDocumentGo,
    /// The frame, and the pointer moving.
    Moving,
    /// A button of the pointer going down.
    Press,
    /// A button of the pointer coming up.
    Release,
    /// The wheel over the view.
    Wheel,
    /// A modifier or a lock, or a key on the way to a character.
    HeldKey,
    /// A finger moving.
    FingerMoved,
    /// A finger put down.
    FingerDown,
    /// A finger lifted.
    FingerUp,
    /// How a pen is held.
    PenSample,
    /// A key that does nothing itself.
    Letter,
    /// The end of an update, which closes the window.
    UpdateInPlace,
    /// A save or an autosave is down, or is not.
    SaveIsDown,
    /// An answer that keeps the document or adds to it.
    AnswerKeeps,
    /// An answer that puts another document in this one's place.
    AnswerOpensAnother,
    /// The view framed on the active body, or its lens changed.
    Framing,
    /// Another tool taken up.
    ToolChange,
    /// A letter of a rename.
    Renaming,
    /// The welcome card closed.
    WelcomeShut,
    /// The sculpts a browser keeps, asked for.
    ShelfOpened,
    /// A crash net thrown away.
    NetDiscarded,
    /// An entry of the File menu that is not about the document.
    FromTheMenu,
    /// A crash net put in the document's place.
    NetRecovered,
    /// An entry of the File menu that keeps the document.
    MenuKeeps,
    /// An export, or a slicer handed the document.
    MenuExports,
    /// The file an export is written to.
    ExportTo,
    /// The prompt answered with what lets the work go.
    Discards,
}

impl Class {
    pub(super) fn keeps_the_gizmo_armed(self) -> bool {
        matches!(
            self,
            Self::RoundAGesture
                | Self::Moving
                | Self::Press
                | Self::Release
                | Self::Wheel
                | Self::HeldKey
                | Self::FingerMoved
                | Self::FingerDown
                | Self::FingerUp
                | Self::Letter
                | Self::SaveIsDown
                | Self::Framing
                | Self::ToolChange
        )
    }

    pub(super) fn dismisses_the_welcome(self) -> bool {
        matches!(self, Self::OpensAnother | Self::WelcomeShut | Self::ShelfOpened)
    }

    pub(super) fn closes_the_file_menu(self) -> bool {
        matches!(
            self,
            Self::OpensAnother
                | Self::NetDiscarded
                | Self::FromTheMenu
                | Self::NetRecovered
                | Self::MenuKeeps
                | Self::MenuExports
        )
    }

    pub(super) fn keeps_the_rename_open(self) -> bool {
        matches!(
            self,
            Self::RoundAGesture
                | Self::Moving
                | Self::Release
                | Self::Wheel
                | Self::HeldKey
                | Self::FingerMoved
                | Self::FingerDown
                | Self::FingerUp
                | Self::Letter
                | Self::SaveIsDown
                | Self::Renaming
        )
    }

    pub(super) fn is_an_action(self) -> bool {
        !matches!(
            self,
            Self::ByItself
                | Self::Moving
                | Self::Wheel
                | Self::HeldKey
                | Self::FingerMoved
                | Self::PenSample
        )
    }

    pub(super) fn done_by_a_person(self) -> bool {
        !matches!(
            self,
            Self::ByItself
                | Self::Answer
                | Self::TakenInHand
                | Self::Moving
                | Self::Wheel
                | Self::HeldKey
                | Self::FingerMoved
                | Self::PenSample
                | Self::UpdateInPlace
                | Self::SaveIsDown
                | Self::AnswerKeeps
                | Self::AnswerOpensAnother
                | Self::ExportTo
        )
    }

    pub(super) fn is_a_press_or_release(self) -> bool {
        matches!(
            self,
            Self::Press | Self::Release | Self::FingerMoved | Self::FingerDown | Self::FingerUp
        )
    }

    /// Whether the tools' own numbers may be written after it, if it changed
    /// one: `app/tool_own/between_runs.rs`.
    pub(super) fn keeps_the_tools(self) -> bool {
        self.done_by_a_person() && !self.is_a_press_or_release() && !matches!(self, Self::Letter)
    }

    pub(super) fn lets_rows_wait(self) -> bool {
        matches!(
            self,
            Self::ByItself
                | Self::Moving
                | Self::Release
                | Self::Wheel
                | Self::HeldKey
                | Self::FingerMoved
                | Self::FingerDown
                | Self::FingerUp
                | Self::Letter
                | Self::SaveIsDown
        )
    }

    pub(super) fn lets_stamps_wait(self) -> bool {
        matches!(self, Self::Moving | Self::Release | Self::PenSample | Self::SaveIsDown)
    }

    pub(super) fn reads_the_films(self) -> bool {
        matches!(self, Self::MenuExports | Self::ExportTo)
    }

    pub(super) fn leaves_the_bench(self) -> bool {
        matches!(
            self,
            Self::OpensAnother
                | Self::AboutTheDocument
                | Self::LetsTheDocumentGo
                | Self::UpdateInPlace
                | Self::AnswerKeeps
                | Self::AnswerOpensAnother
                | Self::ShelfOpened
                | Self::NetRecovered
                | Self::MenuKeeps
                | Self::MenuExports
                | Self::ExportTo
        )
    }

    pub(super) fn may_add_rows(self) -> bool {
        !matches!(self, Self::Moving)
    }

    pub(super) fn lets_a_stroke_go_on(self) -> bool {
        matches!(
            self,
            Self::ByItself
                | Self::Answer
                | Self::InAStroke
                | Self::RoundAGesture
                | Self::Moving
                | Self::Press
                | Self::Release
                | Self::Wheel
                | Self::HeldKey
                | Self::FingerMoved
                | Self::FingerDown
                | Self::FingerUp
                | Self::PenSample
                | Self::Letter
                | Self::UpdateInPlace
                | Self::SaveIsDown
                | Self::Framing
        )
    }

    pub(super) fn waits_for_a_save(self) -> bool {
        matches!(
            self,
            Self::OpensAnother
                | Self::LetsTheDocumentGo
                | Self::UpdateInPlace
                | Self::AnswerOpensAnother
                | Self::NetDiscarded
                | Self::NetRecovered
                | Self::Discards
        )
    }
}

impl Message {
    /// What the guards of `update` need to know of this message.
    pub(super) fn class(&self) -> Class {
        match self {
            // The frame and the pointer moving: nobody's action, most of
            // the messages there are, and what every held thing waits
            // through. Every event of the pointer keeps a gizmo armed: the
            // gesture itself, and the camera moves made round it.
            Message::Frame | Message::Pointer(PointerEvent::Moved { .. } | PointerEvent::Left | PointerEvent::Entered) => Class::Moving,
            Message::Pointer(PointerEvent::Pressed { .. }) => Class::Press,
            Message::Pointer(PointerEvent::Released { .. }) => Class::Release,
            Message::Pointer(PointerEvent::Scrolled { .. }) => Class::Wheel,
            Message::Pointer(PointerEvent::Modifiers { .. }) => Class::HeldKey,
            Message::Pointer(PointerEvent::Touch { phase: TouchPhase::Moved, .. }) => Class::FingerMoved,
            Message::Pointer(PointerEvent::Touch { phase: TouchPhase::Down, .. }) => Class::FingerDown,
            // Lifted, a finger is the button coming up. One that began
            // nothing is a click, whose press finishes what is owed itself
            // (`Hani::on_pointer`).
            Message::Pointer(PointerEvent::Touch { phase: TouchPhase::Up, .. }) => Class::FingerUp,
            // A pen's sample is taken at the top of `update`, before the
            // guards; its stamps wait as the pointer's do.
            Message::PenSample(_) => Class::PenSample,
            // The SpaceMouse and the kernel's pen send a wake, and their
            // moves are taken on the frame. The window measured (its
            // screen's height, the system's factor) and the pointer over
            // the turn picture are nobody's doing either: a hover is the
            // pointer moving, and writes nothing.
            Message::Wake
            | Message::CardLost
            | Message::PageHidden
            | Message::CardBack
            | Message::Update(UpdateMessage::Checked(_))
            | Message::GraphicsNamed(_)
            // A picture's place seen, and a model made ready: `app/making.rs`.
            | Message::Models(ModelsMessage::PictureWanted(_) | ModelsMessage::Made { .. })
            | Message::Window(..)
            | Message::Scale(ScaleMessage::MonitorMeasured(_) | ScaleMessage::SystemMeasured(_))
            | Message::Turn(TurnMessage::Moved(_) | TurnMessage::Left) => Class::ByItself,
            // The brush's size and strength set, by a key or a number: the
            // stroke goes on with them. The keys that show the mask and
            // set the mirror; undo and redo, and a button of the pen that is
            // set to one, which end the stroke themselves
            // (`Hani::settled_for_a_history_step`); and the pointer coming
            // up over the turn picture, which the stroke's own release
            // follows.
            Message::Brush(BrushMessage::SizingStarted(..))
            | Message::Brush(BrushMessage::RadiusScaled(..))
            | Message::Brush(BrushMessage::Radius(..))
            | Message::Brush(BrushMessage::Strength(..))
            | Message::Mask(MaskMessage::PeekStarted)
            | Message::SymmetryAxisToggled(..)
            | Message::PenButton(PenButtonMessage::Pressed(..))
            | Message::Undo
            | Message::Redo
            | Message::Turn(TurnMessage::Pressed { .. } | TurnMessage::Released | TurnMessage::Stood(..) | TurnMessage::Reset) => Class::InAStroke,
            // A modifier or a lock pressed alone is held round a gesture
            // (Shift for a slider's fine step, Ctrl before the wheel, AltGr
            // on the way to a character), and a dead key or Compose is on
            // the way to a character: nobody's action yet, so it does not
            // pay a number its release mid-drag
            // (`Hani::pay_what_others_owe`).
            Message::KeyPressed { key, .. } if waits_for_the_next_key(key) => Class::HeldKey,
            // A letter does nothing itself: what it asks for is a message of
            // its own, sent after it, and that one is asked whether a row
            // waits. A letter that asks for nothing changes nothing.
            Message::KeyPressed { key, .. } if does_nothing_itself(key) => Class::Letter,
            Message::Studio(
                StudioMessage::BrushImported(_) | StudioMessage::StampImageLoaded(_),
            )
            | Message::Models(ModelsMessage::FileTaken(_))
            | Message::Maps(MapsMessage::Taken(_))
            | Message::Decal(DecalMessage::TakenIn(_)) => Class::TakenInHand,
            // Answers: a file picked, a download, a printer, a timing, what
            // a browser keeps, a picture of the window taken.
            Message::Print(PrintMessage::Answered(..))
            | Message::Print(PrintMessage::PaletteSynced(..))
            | Message::Update(UpdateMessage::Downloaded(..))
            | Message::Update(UpdateMessage::Installed(_, Err(_)))
            | Message::FitTest(FitTestMessage::Chosen(..))
            | Message::Link(LinkMessage::Unopened(..))
            | Message::Cores(CoresMessage::Measured(_))
            | Message::Reference(ReferenceMessage::Loaded(..))
            | Message::Snip(SnipMessage::Captured(_) | SnipMessage::SaveChosen(_))
            | Message::Shelf(
                ShelfMessage::Listed(_)
                | ShelfMessage::Fetched { then: AfterFetch::Download, .. }
                | ShelfMessage::Deleted { .. },
            ) => Class::Answer,
            // The end of an update asks about the document and closes the
            // window, as a close does, and waits for a save under way.
            Message::Update(UpdateMessage::Installed(_, Ok(_))) => Class::UpdateInPlace,
            // A save or an autosave is down, or is not, in a file or in a
            // browser. Its line is said over a prompt, and it comes in the
            // middle of whatever is being done, which goes on.
            Message::Save(SaveMessage::Answered) | Message::Shelf(ShelfMessage::Saved { .. }) => Class::SaveIsDown,
            // The answers that keep the document or put another in its
            // place: about the document, as their asking was.
            Message::Save(SaveMessage::Chosen(_))
            | Message::Save(SaveMessage::ThenContinue(_))
            | Message::Document(DocumentMessage::ImportChosen(_)) => Class::AnswerKeeps,
            // And the ones that put another document in this one's place: a
            // file chosen, a mesh read, a sculpt a browser kept.
            Message::Document(DocumentMessage::OpenChosen(_))
            | Message::Document(DocumentMessage::ImportLoaded(_))
            | Message::Shelf(ShelfMessage::Fetched { then: AfterFetch::Open { .. }, .. }) => Class::AnswerOpensAnother,
            Message::KeyPressed { .. }
            | Message::Brush(BrushMessage::SizingEnded(_))
            | Message::Mask(MaskMessage::PeekEnded) => Class::RoundAGesture,
            // Framing the active body is how a user gets back to what they
            // are placing, and changes no document state at all: a stroke
            // goes on through it as through the other moves of the camera.
            // The lens changed does no more; what is drawn through it ends
            // (`Hani::project`), and the gizmo stays (issue 420).
            Message::View(ViewMessage::FramedOnActive) | Message::Lens(..) => Class::Framing,
            // Changing the tool keeps a placement going, and ends a stroke
            // of the tool put down.
            Message::ToolChanged(_) => Class::ToolChange,
            Message::Outliner(OutlinerMessage::RenameEdited(_)) => Class::Renaming,
            Message::Welcome(WelcomeMessage::Closed) => Class::WelcomeShut,
            // The sculpts a browser keeps (`app/shelf.rs`): offered by the
            // welcome card, and about the document, whose name the card
            // offers to save under.
            Message::Shelf(ShelfMessage::Opened) => Class::ShelfOpened,
            Message::Document(DocumentMessage::NewSculpt)
            | Message::Document(DocumentMessage::OpenRequested)
            | Message::Document(DocumentMessage::ImportRequested)
            | Message::Document(DocumentMessage::OpenRecent(_)) => Class::OpensAnother,
            // The File menu's entries that ask after the printer, or take
            // away a crash net unopened, and nothing of the document. The
            // net is taken away once no thread writes, which a save does.
            Message::Document(DocumentMessage::DiscardAutosave) => Class::NetDiscarded,
            Message::Print(PrintMessage::Checked) => Class::FromTheMenu,
            // The File menu's entry that puts the crash net in the
            // document's place, and the ones that keep the document.
            Message::Document(DocumentMessage::RecoverAutosave) => Class::NetRecovered,
            Message::Save(SaveMessage::Requested)
            | Message::Save(SaveMessage::AsRequested)
            | Message::Shelf(ShelfMessage::ToComputer) => Class::MenuKeeps,
            // An export, and the 3MF a slicer is handed, bake the colours
            // the films are put together into, so they are finished first.
            Message::Export(ExportMessage::Requested(_)) | Message::Print(PrintMessage::SlicerOpened) => Class::MenuExports,
            // The file an export is written to: an answer, about the
            // document.
            Message::Export(ExportMessage::Chosen(..)) => Class::ExportTo,
            Message::Export(ExportMessage::Pressed(_))
            | Message::FitTest(FitTestMessage::Requested)
            | Message::Shelf(ShelfMessage::SaveHere | ShelfMessage::ReplaceTaken) => {
                Class::AboutTheDocument
            }
            Message::Document(DocumentMessage::ResetSphere)
            | Message::TitleBar(TitleBarMessage::CloseRequested(_))
            | Message::Shelf(ShelfMessage::Open(_))
            // Installing an update closes the window, as closing it does.
            | Message::Update(UpdateMessage::InstallRequested(_)) => Class::LetsTheDocumentGo,
            // Asks only for the window's own close, which waits.
            Message::TitleBar(TitleBarMessage::Close) => Class::AboutTheDocument,
            // The prompt answered with what lets the work go, which waits to
            // hear whether it is saved.
            Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)) => Class::Discards,
            Message::Shelf(
                ShelfMessage::Closed
                | ShelfMessage::NameTyped(_)
                | ShelfMessage::NameAgain
                | ShelfMessage::Download(_)
                | ShelfMessage::Delete(_),
            ) => Class::Action,
            Message::Print(PrintMessage::PaletteSyncRequested)
            | Message::BugReport(BugReportMessage::Opened)
            | Message::BugReport(BugReportMessage::Edited(..))
            | Message::BugReport(BugReportMessage::DetailToggled(..))
            | Message::BugReport(BugReportMessage::Submitted)
            | Message::BugReport(BugReportMessage::Copied)
            | Message::BugReport(BugReportMessage::Dismissed)
            | Message::Brush(BrushMessage::Kind(..))
            | Message::Brush(BrushMessage::Falloff(..))
            | Message::Brush(BrushMessage::Pattern(..))
            | Message::Brush(BrushMessage::PatternScale(..))
            | Message::Brush(BrushMessage::PatternDepth(..))
            | Message::Radial(..)
            | Message::Brush(BrushMessage::DynamicRadius(..))
            | Message::PressedNothing
            | Message::Orient(OrientMessage::Face(..))
            | Message::Facing(..)
            | Message::Orient(OrientMessage::PromptAnswered(..))
            | Message::TopMenuToggled(..)
            | Message::BugReport(BugReportMessage::DiagnosticsCopied)
            | Message::Link(LinkMessage::Issues)
            | Message::Field(FieldMessage::Edited(..))
            | Message::Field(FieldMessage::Set(..))
            | Message::Field(FieldMessage::Released(..))
            | Message::Field(FieldMessage::Dropped(..))
            | Message::RailChosen(..)
            | Message::Workspace(WorkspaceMessage::Chosen(..))
            | Message::Workspace(WorkspaceMessage::Back)
            | Message::Workspace(WorkspaceMessage::TabChosen(..))
            | Message::Keys(KeysMessage::Library(..))
            | Message::Keys(KeysMessage::MenuOpened(..))
            | Message::Keys(KeysMessage::Put(..))
            | Message::Keys(KeysMessage::MenuClosed)
            | Message::Keys(KeysMessage::Cleared)
            | Message::Keys(KeysMessage::Reset)
            | Message::PressedElsewhere
            | Message::Preferences(..)
            | Message::Shortcuts(..)
            | Message::LongWorkStopped
            | Message::Help(..)
            | Message::About(..)
            | Message::Licence(..)
            | Message::Boolean(..)
            | Message::Kept(..)
            | Message::Lighting(..)
            | Message::Snip(SnipMessage::Started | SnipMessage::Corner(..) | SnipMessage::Dragged(..) | SnipMessage::Chosen | SnipMessage::Ink(..) | SnipMessage::StrokeBegun(..) | SnipMessage::StrokeMoved(..) | SnipMessage::StrokeEnded | SnipMessage::Undone | SnipMessage::TitleTyped(..) | SnipMessage::Commented(..) | SnipMessage::PictureCopied | SnipMessage::PictureSaved | SnipMessage::IssueOpened | SnipMessage::Closed)
            | Message::PenButton(PenButtonMessage::Set(..))
            | Message::Pen(..)
            | Message::Document(DocumentMessage::RecentCleared)
            | Message::Document(DocumentMessage::RecentForgotten(..))
            | Message::Welcome(WelcomeMessage::Opened)
            | Message::Update(UpdateMessage::DownloadRequested)
            | Message::Update(UpdateMessage::RevertRequested)
            | Message::Update(UpdateMessage::InstallPressed)
            | Message::Update(UpdateMessage::CheckSet(..))
            | Message::Link(LinkMessage::Opened(..))
            | Message::Welcome(WelcomeMessage::OnStartupSet(..))
            | Message::Size(..)
            | Message::TitleBar(TitleBarMessage::Dragged)
            | Message::TitleBar(TitleBarMessage::DoubleClicked)
            | Message::TitleBar(TitleBarMessage::Minimise)
            | Message::TitleBar(TitleBarMessage::ResizeStarted(..))
            | Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Save | ConfirmChoice::Cancel))
            | Message::Save(SaveMessage::WaitAnswered(_))
            | Message::SpaceMouse(..)
            | Message::SectionToggled(..)
            | Message::View(ViewMessage::StatsToggled)
            // The rebuild banner's button, pressed (issue 488).
            | Message::View(ViewMessage::Rebuilt)
            | Message::Outliner(OutlinerMessage::Selected(..))
            | Message::Outliner(OutlinerMessage::VisibilityToggled(..))
            | Message::Outliner(OutlinerMessage::ActiveVisibilityToggled)
            | Message::Outliner(OutlinerMessage::EveryBodyShown)
            | Message::Outliner(OutlinerMessage::PrimitiveMenuToggled)
            | Message::Outliner(OutlinerMessage::PrimitiveAdded(..))
            | Message::Outliner(OutlinerMessage::Deleted)
            | Message::Outliner(OutlinerMessage::DeleteConfirmed)
            | Message::Outliner(OutlinerMessage::DeleteCancelled)
            | Message::Outliner(OutlinerMessage::RenameBegan(..))
            | Message::Outliner(OutlinerMessage::RenameSubmitted)
            | Message::Outliner(OutlinerMessage::Duplicated)
            | Message::Outliner(OutlinerMessage::MergedDown)
            | Message::Outliner(OutlinerMessage::MergeConfirmed)
            | Message::Outliner(OutlinerMessage::MergeCancelled)
            | Message::Outliner(OutlinerMessage::Split)
            | Message::Outliner(OutlinerMessage::SplitConfirmed)
            | Message::Outliner(OutlinerMessage::SplitCancelled)
            | Message::Outliner(OutlinerMessage::Grouped)
            | Message::Outliner(OutlinerMessage::Ungrouped)
            | Message::Outliner(OutlinerMessage::RowDragged { .. })
            | Message::Outliner(OutlinerMessage::FolderCollapseToggled(..))
            | Message::Outliner(OutlinerMessage::FolderDeleted(..))
            | Message::Outliner(OutlinerMessage::SoloEntered(..))
            | Message::Outliner(OutlinerMessage::SoloExited)
            | Message::Explode(..)
            | Message::Outliner(OutlinerMessage::ThumbnailsToggled)
            | Message::Mask(MaskMessage::ShownToggled)
            | Message::Mask(MaskMessage::TintChanged(..))
            | Message::Studio(StudioMessage::ActionsChosen(..) | StudioMessage::RoundChosen | StudioMessage::PlateauChanged(..) | StudioMessage::PaletteToggled | StudioMessage::BrushImportRequested | StudioMessage::BrushesReloaded | StudioMessage::TipToggled(..) | StudioMessage::BuildUpToggled(..) | StudioMessage::DabsChanged(..) | StudioMessage::LazyChanged(..) | StudioMessage::SizeFromPressureChanged(..) | StudioMessage::StampToggled(..) | StudioMessage::StampChosen(..) | StudioMessage::StampHeightChanged(..) | StudioMessage::StampAlongChanged(..) | StudioMessage::StampImageRequested | StudioMessage::OwnPictureChosen(..) | StudioMessage::PresetChosen(..) | StudioMessage::AddToggled | StudioMessage::PresetNamed(..) | StudioMessage::PresetSaved | StudioMessage::PresetRemoved(..))
            | Message::Form(..)
            | Message::Hollow(..)
            | Message::Deform(..)
            | Message::SmoothBody(..)
            | Message::Reference(ReferenceMessage::Editing(..) | ReferenceMessage::Load | ReferenceMessage::Remove | ReferenceMessage::Shown(..) | ReferenceMessage::Flipped(..) | ReferenceMessage::Opacity(..) | ReferenceMessage::Width(..) | ReferenceMessage::Across(..) | ReferenceMessage::Up(..) | ReferenceMessage::Depth(..) | ReferenceMessage::Floor(..))
            | Message::Keep(..)
            | Message::Scale(ScaleMessage::AutoToggled(..) | ScaleMessage::Previewed(..) | ScaleMessage::Applied | ScaleMessage::Reset)
            | Message::Ceiling(..)
            | Message::Navigation(..)
            | Message::Autosave(..)
            | Message::DockWidth(..)
            | Message::Revolve(..)
            | Message::Add(..)
            | Message::Models(ModelsMessage::Chosen(..) | ModelsMessage::NewBrush | ModelsMessage::BodyAdded | ModelsMessage::FileRequested | ModelsMessage::Removed | ModelsMessage::Named(..) | ModelsMessage::Renamed)
            | Message::Maps(MapsMessage::Requested)
            | Message::Workbench(..)
            | Message::Measure(..)
            | Message::Export(ExportMessage::TextureSize(..))
            | Message::View(ViewMessage::FlatPaintToggled)
            | Message::View(ViewMessage::PaintToggled)
            | Message::View(ViewMessage::CavityToggled)
            | Message::Export(ExportMessage::DetailChanged(..))
            | Message::KeySettingChanged(..)
            | Message::Overhang(..)
            | Message::Painting(..)
            | Message::Layers(..)
            | Message::Rack(..)
            | Message::Designer(..)
            | Message::Cores(CoresMessage::Chosen(..) | CoresMessage::Measure)
            | Message::Ring(..)
            | Message::Sketch(..)
            | Message::Airbrush(..)
            | Message::Coats(..)
            | Message::Decal(DecalMessage::Chosen(..) | DecalMessage::AsStamp(..) | DecalMessage::Soft(..) | DecalMessage::TakeIn | DecalMessage::SlotGiven(..) | DecalMessage::SlotsReset | DecalMessage::NameTyped(..) | DecalMessage::Renamed | DecalMessage::Removed)
            | Message::PaintTouch(PaintTouchMessage::Chosen(..))
            | Message::PaintTouch(PaintTouchMessage::Changed(..))
            | Message::Mask(MaskMessage::Cleared)
            | Message::Mask(MaskMessage::Inverted)
            | Message::Mask(MaskMessage::AllApplied)
            | Message::Mask(MaskMessage::FilterChosen(..))
            | Message::Mask(MaskMessage::AmountChanged(..))
            | Message::Mask(MaskMessage::AmountReleased)
            | Message::Brush(BrushMessage::NumberReleased)
            | Message::Mask(MaskMessage::Generated(..))
            | Message::Mask(MaskMessage::FeatureChanged(..))
            | Message::Mask(MaskMessage::ThicknessChanged(..))
            | Message::Mask(MaskMessage::SplitOff) => Class::Action,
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
