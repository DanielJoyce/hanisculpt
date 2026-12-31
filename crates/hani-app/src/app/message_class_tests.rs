// SPDX-License-Identifier: AGPL-3.0-only

//! What each guard of `update` answers for every message there is (issue
//! 426).
//!
//! `update_once` asks fourteen questions of a message before it does what
//! the message says: whether it keeps an armed gizmo, closes the welcome
//! card or the File menu, keeps a rename open, is somebody's action, is
//! done by a person now, is a press or a release, lets owed rows or
//! waiting stamps wait, lets a stroke in hand go on, reads the films,
//! leaves the workbench, may add a row. Each is pinned here, for every
//! variant of [`Message`], against what it is meant to answer.
//!
//! # Every variant, kept whole by the compiler
//!
//! [`walk!`] is given each variant once, as a pattern and a message that
//! matches it. Out of the one list it makes the messages the pins walk
//! and a `match` of the patterns with no wildcard. A variant added to
//! [`Message`] and not to the list is a `match` that does not compile;
//! one named twice is an unreachable pattern, which the gate's clippy
//! refuses. A message that does not match its own pattern is caught by
//! [`each_message_is_the_variant_it_stands_for`]. So the walk cannot lose
//! a variant the way a list kept by hand did.
//!
//! The pointer's events, a finger's phases, the shelf's messages, a
//! modifier key pressed alone, and the answers and hovers inside a
//! feature's messages are walked one by one, because the answers differ
//! inside them. Every other
//! message that carries a message of its own is walked once: each guard
//! answers the same for everything inside it.

use super::*;
use crate::message::{PointerButton, PointerEvent, TouchPhase};
use iced::Vector;

const AT: Vector = Vector { x: 400.0, y: 300.0 };
const SIZE: Vector = Vector { x: 800.0, y: 600.0 };

/// Each variant as a pattern and a message of it. Makes [`every_message`],
/// [`stands_for`] and [`named`].
macro_rules! walk {
    ($($pattern:pat => $message:expr,)*) => {
        /// One message of each variant, and of each event, phase and shelf
        /// message inside the ones that are walked one by one.
        fn every_message() -> Vec<Message> {
            vec![$($message),*]
        }

        /// Whether `message` matches the pattern `index` of the walk.
        fn stands_for(index: usize, message: &Message) -> bool {
            let patterns: &[fn(&Message) -> bool] = &[$(|message| matches!(message, $pattern)),*];
            patterns[index](message)
        }

        /// The compiler's half: every pattern of the walk, and no
        /// wildcard. Not called; it is here to be compiled.
        #[allow(dead_code)]
        fn named(message: &Message) {
            match message {
                $($pattern => {})*
            }
        }
    };
}

walk! {
    Message::Pointer(PointerEvent::Moved { .. }) =>
        Message::Pointer(PointerEvent::Moved { position: AT, size: SIZE }),
    Message::Pointer(PointerEvent::Pressed { .. }) =>
        Message::Pointer(PointerEvent::Pressed {
            button: PointerButton::Left,
            position: AT,
            size: SIZE,
        }),
    Message::Pointer(PointerEvent::Released { .. }) =>
        Message::Pointer(PointerEvent::Released { button: PointerButton::Left }),
    Message::Pointer(PointerEvent::Scrolled { .. }) =>
        Message::Pointer(PointerEvent::Scrolled { amount: 1.0, position: AT, size: SIZE }),
    Message::Pointer(PointerEvent::Modifiers { .. }) =>
        Message::Pointer(PointerEvent::Modifiers { shift: true, control: false, alt: false }),
    Message::Pointer(PointerEvent::Left) => Message::Pointer(PointerEvent::Left),
    Message::Pointer(PointerEvent::Entered) => Message::Pointer(PointerEvent::Entered),
    Message::Pointer(PointerEvent::Touch { phase: TouchPhase::Down, .. }) =>
        Message::Pointer(PointerEvent::Touch {
            finger: 1,
            phase: TouchPhase::Down,
            position: AT,
            size: SIZE,
        }),
    Message::Pointer(PointerEvent::Touch { phase: TouchPhase::Moved, .. }) =>
        Message::Pointer(PointerEvent::Touch {
            finger: 1,
            phase: TouchPhase::Moved,
            position: AT,
            size: SIZE,
        }),
    Message::Pointer(PointerEvent::Touch { phase: TouchPhase::Up, .. }) =>
        Message::Pointer(PointerEvent::Touch {
            finger: 1,
            phase: TouchPhase::Up,
            position: AT,
            size: SIZE,
        }),
    Message::Print(PrintMessage::SlicerOpened) => Message::Print(PrintMessage::SlicerOpened),
    Message::Print(PrintMessage::Checked) => Message::Print(PrintMessage::Checked),
    Message::Print(PrintMessage::Answered(_)) => Message::Print(PrintMessage::Answered(Ok(String::new()))),
    Message::Print(PrintMessage::PaletteSyncRequested) => Message::Print(PrintMessage::PaletteSyncRequested),
    Message::Print(PrintMessage::PaletteSynced(_)) => Message::Print(PrintMessage::PaletteSynced(Ok(None))),
    Message::BugReport(BugReportMessage::Opened) => Message::BugReport(BugReportMessage::Opened),
    Message::BugReport(BugReportMessage::Edited(_)) =>
        Message::BugReport(BugReportMessage::Edited(iced::widget::text_editor::Action::SelectAll)),
    Message::BugReport(BugReportMessage::DetailToggled(_)) => Message::BugReport(BugReportMessage::DetailToggled(true)),
    Message::BugReport(BugReportMessage::Submitted) => Message::BugReport(BugReportMessage::Submitted),
    Message::BugReport(BugReportMessage::Copied) => Message::BugReport(BugReportMessage::Copied),
    Message::BugReport(BugReportMessage::Dismissed) => Message::BugReport(BugReportMessage::Dismissed),
    Message::Frame => Message::Frame,
    Message::Wake => Message::Wake,
    Message::CardLost => Message::CardLost,
    Message::PageHidden => Message::PageHidden,
    Message::CardBack => Message::CardBack,
    Message::Brush(BrushMessage::Kind(_)) => Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Clay)),
    Message::Brush(BrushMessage::Radius(_)) => Message::Brush(BrushMessage::Radius(10.0)),
    Message::Brush(BrushMessage::Strength(_)) => Message::Brush(BrushMessage::Strength(0.5)),
    Message::Brush(BrushMessage::Falloff(_)) => Message::Brush(BrushMessage::Falloff(hani_core::FalloffCurve::Smooth)),
    Message::Brush(BrushMessage::Pattern(_)) => Message::Brush(BrushMessage::Pattern(hani_core::PatternKind::None)),
    Message::Brush(BrushMessage::PatternScale(_)) => Message::Brush(BrushMessage::PatternScale(1.0)),
    Message::Brush(BrushMessage::PatternDepth(_)) => Message::Brush(BrushMessage::PatternDepth(1.0)),
    Message::SymmetryAxisToggled(_) => Message::SymmetryAxisToggled(hani_core::MirrorAxis::X),
    Message::Radial(_) => Message::Radial(RadialMessage::Copies(4.0)),
    Message::Brush(BrushMessage::RadiusScaled(_)) => Message::Brush(BrushMessage::RadiusScaled(1.1)),
    Message::Brush(BrushMessage::SizingStarted(_)) => Message::Brush(BrushMessage::SizingStarted(SizingTarget::Radius)),
    Message::Brush(BrushMessage::SizingEnded(_)) => Message::Brush(BrushMessage::SizingEnded(crate::app::SizingTarget::Radius)),
    Message::Brush(BrushMessage::DynamicRadius(_)) => Message::Brush(BrushMessage::DynamicRadius(true)),
    Message::KeyPressed { key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Shift), .. } => Message::KeyPressed {
        key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Shift),
        modifiers: iced::keyboard::Modifiers::SHIFT,
    },
    Message::KeyPressed { key: iced::keyboard::Key::Named(iced::keyboard::key::Named::AltGraph), .. } => Message::KeyPressed {
        key: iced::keyboard::Key::Named(iced::keyboard::key::Named::AltGraph),
        modifiers: iced::keyboard::Modifiers::empty(),
    },
    Message::KeyPressed { key: iced::keyboard::Key::Unidentified, .. } => Message::KeyPressed {
        key: iced::keyboard::Key::Unidentified,
        modifiers: iced::keyboard::Modifiers::empty(),
    },
    Message::KeyPressed { .. } => Message::KeyPressed {
        key: iced::keyboard::Key::Character("a".into()),
        modifiers: iced::keyboard::Modifiers::empty(),
    },
    Message::PressedNothing => Message::PressedNothing,
    Message::Orient(OrientMessage::Face(_)) => Message::Orient(OrientMessage::Face(hani_core::Facing::Right)),
    Message::Facing(_) => Message::Facing(FacingMessage::From(hani_core::Facing::Right)),
    Message::Orient(OrientMessage::PromptAnswered(_)) => Message::Orient(OrientMessage::PromptAnswered(true)),
    Message::TopMenuToggled(_) => Message::TopMenuToggled(TopMenu::File),
    Message::BugReport(BugReportMessage::DiagnosticsCopied) => Message::BugReport(BugReportMessage::DiagnosticsCopied),
    Message::Link(LinkMessage::Issues) => Message::Link(LinkMessage::Issues),
    Message::Field(FieldMessage::Edited(..)) => Message::Field(FieldMessage::Edited("radius".into(), crate::ui::Draft { typed: String::new(), over: 0.0 })),
    Message::Field(FieldMessage::Set(..)) => Message::Field(FieldMessage::Set("radius".into(), Box::new(Message::Undo), crate::ui::Release::Nothing)),
    Message::Field(FieldMessage::Released(_)) => Message::Field(FieldMessage::Released("radius".into())),
    Message::Field(FieldMessage::Dropped(_)) => Message::Field(FieldMessage::Dropped("radius".into())),
    Message::RailChosen(_) => Message::RailChosen(Rail::Brush),
    Message::Workspace(WorkspaceMessage::Chosen(_)) => Message::Workspace(WorkspaceMessage::Chosen(Workspace::Sculpt)),
    Message::Workspace(WorkspaceMessage::Back) => Message::Workspace(WorkspaceMessage::Back),
    Message::Workspace(WorkspaceMessage::TabChosen(_)) => Message::Workspace(WorkspaceMessage::TabChosen(DockTab::Pick)),
    Message::Keys(KeysMessage::Library(_)) => Message::Keys(KeysMessage::Library(0)),
    Message::Keys(KeysMessage::MenuOpened(_)) => Message::Keys(KeysMessage::MenuOpened(0)),
    Message::Keys(KeysMessage::Put(_)) => Message::Keys(KeysMessage::Put(0)),
    Message::Keys(KeysMessage::MenuClosed) => Message::Keys(KeysMessage::MenuClosed),
    Message::Keys(KeysMessage::Cleared) => Message::Keys(KeysMessage::Cleared),
    Message::Keys(KeysMessage::Reset) => Message::Keys(KeysMessage::Reset),
    Message::PressedElsewhere => Message::PressedElsewhere,
    Message::Preferences(PreferencesMessage::Opened) => Message::Preferences(PreferencesMessage::Opened),
    Message::Preferences(PreferencesMessage::Closed) => Message::Preferences(PreferencesMessage::Closed),
    Message::Shortcuts(ShortcutsMessage::Opened) => Message::Shortcuts(ShortcutsMessage::Opened),
    Message::Shortcuts(ShortcutsMessage::Closed) => Message::Shortcuts(ShortcutsMessage::Closed),
    Message::LongWorkStopped => Message::LongWorkStopped,
    Message::Help(_) => Message::Help(HelpMessage::Opened),
    Message::About(_) => Message::About(true),
    Message::Licence(_) => Message::Licence(true),
    Message::Boolean(_) => Message::Boolean(BooleanMessage::SoftDone),
    Message::GraphicsNamed(_) => Message::GraphicsNamed(String::new()),
    Message::Kept(_) => Message::Kept(KeptMessage::Host(String::new())),
    Message::Lighting(_) => Message::Lighting(LightingMessage::Shown(true)),
    Message::Shelf(ShelfMessage::Opened) => Message::Shelf(ShelfMessage::Opened),
    Message::Shelf(ShelfMessage::Closed) => Message::Shelf(ShelfMessage::Closed),
    Message::Shelf(ShelfMessage::Listed(_)) => Message::Shelf(ShelfMessage::Listed(Ok(Vec::new()))),
    Message::Shelf(ShelfMessage::NameTyped(_)) =>
        Message::Shelf(ShelfMessage::NameTyped(String::new())),
    Message::Shelf(ShelfMessage::SaveHere) => Message::Shelf(ShelfMessage::SaveHere),
    Message::Shelf(ShelfMessage::Saved { .. }) => Message::Shelf(ShelfMessage::Saved {
        name: String::new(),
        result: Ok(crate::web::Stamp(0)),
    }),
    Message::Shelf(ShelfMessage::ReplaceTaken) => Message::Shelf(ShelfMessage::ReplaceTaken),
    Message::Shelf(ShelfMessage::NameAgain) => Message::Shelf(ShelfMessage::NameAgain),
    Message::Shelf(ShelfMessage::Open(_)) => Message::Shelf(ShelfMessage::Open(String::new())),
    Message::Shelf(ShelfMessage::Download(_)) =>
        Message::Shelf(ShelfMessage::Download(String::new())),
    Message::Shelf(ShelfMessage::Fetched { then: AfterFetch::Open { .. }, .. }) =>
        Message::Shelf(ShelfMessage::Fetched {
            name: String::new(),
            result: Ok(None),
            then: AfterFetch::Open { changes: 0 },
        }),
    Message::Shelf(ShelfMessage::Fetched { then: AfterFetch::Download, .. }) =>
        Message::Shelf(ShelfMessage::Fetched {
            name: String::new(),
            result: Ok(None),
            then: AfterFetch::Download,
        }),
    Message::Shelf(ShelfMessage::Delete(_)) => Message::Shelf(ShelfMessage::Delete(String::new())),
    Message::Shelf(ShelfMessage::Deleted { .. }) =>
        Message::Shelf(ShelfMessage::Deleted { name: String::new(), result: Ok(()) }),
    Message::Shelf(ShelfMessage::ToComputer) => Message::Shelf(ShelfMessage::ToComputer),
    Message::Snip(SnipMessage::Captured(_)) => Message::Snip(SnipMessage::Captured(
        iced::window::Screenshot::new(vec![0; 4], iced::Size::new(1, 1), 1.0),
    )),
    Message::Snip(SnipMessage::SaveChosen(_)) => Message::Snip(SnipMessage::SaveChosen(None)),
    Message::Snip(_) => Message::Snip(SnipMessage::Started),
    Message::PenSample(_) => Message::PenSample(crate::tablet::PenState {
        in_proximity: true,
        pressure: 0.5,
        eraser: false,
        tilt: glam::Vec2::ZERO,
    }),
    Message::PenButton(PenButtonMessage::Pressed(..)) => Message::PenButton(PenButtonMessage::Pressed(crate::pen::PenButton::Lower, crate::pen::PenPress::Down)),
    Message::PenButton(PenButtonMessage::Set(..)) =>
        Message::PenButton(PenButtonMessage::Set(crate::pen::PenButton::Lower, crate::pen::PenAction::Right)),
    Message::Pen(_) => Message::Pen(PenMessage::Tilt(true)),
    Message::ResetPressurePeak => Message::ResetPressurePeak,
    Message::Undo => Message::Undo,
    Message::Redo => Message::Redo,
    Message::Document(DocumentMessage::ResetSphere) => Message::Document(DocumentMessage::ResetSphere),
    Message::Export(ExportMessage::Pressed(_)) => Message::Export(ExportMessage::Pressed(ExportFormat::Stl)),
    Message::Document(DocumentMessage::NewSculpt) => Message::Document(DocumentMessage::NewSculpt),
    Message::Document(DocumentMessage::OpenRequested) => Message::Document(DocumentMessage::OpenRequested),
    Message::Document(DocumentMessage::OpenChosen(_)) => Message::Document(DocumentMessage::OpenChosen(None)),
    Message::Document(DocumentMessage::OpenRecent(_)) => Message::Document(DocumentMessage::OpenRecent(std::path::PathBuf::new())),
    Message::Document(DocumentMessage::RecentCleared) => Message::Document(DocumentMessage::RecentCleared),
    Message::Document(DocumentMessage::RecentForgotten(_)) => Message::Document(DocumentMessage::RecentForgotten(std::path::PathBuf::new())),
    Message::Document(DocumentMessage::RecoverAutosave) => Message::Document(DocumentMessage::RecoverAutosave),
    Message::Document(DocumentMessage::DiscardAutosave) => Message::Document(DocumentMessage::DiscardAutosave),
    Message::Welcome(WelcomeMessage::Opened) => Message::Welcome(WelcomeMessage::Opened),
    Message::Welcome(WelcomeMessage::Closed) => Message::Welcome(WelcomeMessage::Closed),
    Message::Update(UpdateMessage::Checked(_)) => Message::Update(UpdateMessage::Checked(None)),
    Message::Update(UpdateMessage::DownloadRequested) => Message::Update(UpdateMessage::DownloadRequested),
    Message::Update(UpdateMessage::RevertRequested) => Message::Update(UpdateMessage::RevertRequested),
    Message::Update(UpdateMessage::InstallPressed) => Message::Update(UpdateMessage::InstallPressed),
    Message::Update(UpdateMessage::InstallRequested(_)) =>
        Message::Update(UpdateMessage::InstallRequested(iced::window::Id::unique())),
    Message::Update(UpdateMessage::Installed(_, Ok(_))) =>
        Message::Update(UpdateMessage::Installed(iced::window::Id::unique(), Ok(1))),
    Message::Update(UpdateMessage::Installed(_, Err(_))) =>
        Message::Update(UpdateMessage::Installed(iced::window::Id::unique(), Err(String::new()))),
    Message::Update(UpdateMessage::Downloaded(_)) => Message::Update(UpdateMessage::Downloaded(Ok(std::path::PathBuf::new()))),
    Message::Update(UpdateMessage::CheckSet(_)) => Message::Update(UpdateMessage::CheckSet(true)),
    Message::Link(LinkMessage::Opened(_)) => Message::Link(LinkMessage::Opened(String::new())),
    Message::Welcome(WelcomeMessage::OnStartupSet(_)) => Message::Welcome(WelcomeMessage::OnStartupSet(true)),
    Message::Document(DocumentMessage::ImportRequested) => Message::Document(DocumentMessage::ImportRequested),
    Message::Document(DocumentMessage::ImportChosen(_)) => Message::Document(DocumentMessage::ImportChosen(None)),
    Message::Document(DocumentMessage::ImportLoaded(_)) => Message::Document(DocumentMessage::ImportLoaded(ImportPayload::new(Err(
        hani_core::import::ImportError::Empty,
    )))),
    Message::Save(SaveMessage::Requested) => Message::Save(SaveMessage::Requested),
    Message::Save(SaveMessage::AsRequested) => Message::Save(SaveMessage::AsRequested),
    Message::Save(SaveMessage::Chosen(_)) => Message::Save(SaveMessage::Chosen(None)),
    Message::Save(SaveMessage::Answered) => Message::Save(SaveMessage::Answered),
    Message::Export(ExportMessage::Requested(_)) => Message::Export(ExportMessage::Requested(ExportFormat::Stl)),
    Message::Export(ExportMessage::Chosen(..)) => Message::Export(ExportMessage::Chosen(ExportFormat::Stl, None)),
    Message::FitTest(FitTestMessage::Requested) => Message::FitTest(FitTestMessage::Requested),
    Message::FitTest(FitTestMessage::Chosen(_)) => Message::FitTest(FitTestMessage::Chosen(None)),
    Message::Link(LinkMessage::Unopened(_)) => Message::Link(LinkMessage::Unopened(String::new())),
    Message::Size(SizeMessage::Resample(_)) => Message::Size(SizeMessage::Resample(0.5)),
    Message::Size(SizeMessage::Longest(_)) => Message::Size(SizeMessage::Longest(30.0)),
    Message::Size(SizeMessage::LongestSet) => Message::Size(SizeMessage::LongestSet),
    Message::TitleBar(TitleBarMessage::Dragged) => Message::TitleBar(TitleBarMessage::Dragged),
    Message::TitleBar(TitleBarMessage::DoubleClicked) => Message::TitleBar(TitleBarMessage::DoubleClicked),
    Message::TitleBar(TitleBarMessage::Minimise) => Message::TitleBar(TitleBarMessage::Minimise),
    Message::TitleBar(TitleBarMessage::Close) => Message::TitleBar(TitleBarMessage::Close),
    Message::TitleBar(TitleBarMessage::ResizeStarted(_)) => Message::TitleBar(TitleBarMessage::ResizeStarted(iced::window::Direction::North)),
    Message::TitleBar(TitleBarMessage::CloseRequested(_)) => Message::TitleBar(TitleBarMessage::CloseRequested(iced::window::Id::unique())),
    Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)) =>
        Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard)),
    Message::Save(SaveMessage::ConfirmAnswered(_)) => Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Cancel)),
    Message::Save(SaveMessage::WaitAnswered(_)) => Message::Save(SaveMessage::WaitAnswered(WaitChoice::Wait)),
    Message::Save(SaveMessage::ThenContinue(_)) => Message::Save(SaveMessage::ThenContinue(None)),
    Message::SpaceMouse(_) => Message::SpaceMouse(SpaceMouseSetting::Deadzone(0.1)),
    Message::SectionToggled(_) => Message::SectionToggled(PanelSection::Bodies),
    Message::Preferences(PreferencesMessage::Folded(_)) => Message::Preferences(PreferencesMessage::Folded(PreferencesPanel::Pen)),
    Message::View(ViewMessage::StatsToggled) => Message::View(ViewMessage::StatsToggled),
    Message::View(ViewMessage::Rebuilt) => Message::View(ViewMessage::Rebuilt),
    Message::ToolChanged(_) => Message::ToolChanged(Tool::Sculpt),
    Message::Outliner(OutlinerMessage::Selected(_)) => Message::Outliner(OutlinerMessage::Selected(hani_core::NodeId(1))),
    Message::Outliner(OutlinerMessage::VisibilityToggled(_)) => Message::Outliner(OutlinerMessage::VisibilityToggled(hani_core::NodeId(1))),
    Message::Outliner(OutlinerMessage::ActiveVisibilityToggled) => Message::Outliner(OutlinerMessage::ActiveVisibilityToggled),
    Message::Outliner(OutlinerMessage::EveryBodyShown) => Message::Outliner(OutlinerMessage::EveryBodyShown),
    Message::Outliner(OutlinerMessage::PrimitiveMenuToggled) => Message::Outliner(OutlinerMessage::PrimitiveMenuToggled),
    Message::Outliner(OutlinerMessage::PrimitiveAdded(_)) => Message::Outliner(OutlinerMessage::PrimitiveAdded(hani_core::PrimitiveKind::Cube)),
    Message::Outliner(OutlinerMessage::Deleted) => Message::Outliner(OutlinerMessage::Deleted),
    Message::Outliner(OutlinerMessage::DeleteConfirmed) => Message::Outliner(OutlinerMessage::DeleteConfirmed),
    Message::Outliner(OutlinerMessage::DeleteCancelled) => Message::Outliner(OutlinerMessage::DeleteCancelled),
    Message::Outliner(OutlinerMessage::RenameBegan(_)) => Message::Outliner(OutlinerMessage::RenameBegan(hani_core::NodeId(1))),
    Message::Outliner(OutlinerMessage::RenameEdited(_)) => Message::Outliner(OutlinerMessage::RenameEdited(String::new())),
    Message::Outliner(OutlinerMessage::RenameSubmitted) => Message::Outliner(OutlinerMessage::RenameSubmitted),
    Message::Outliner(OutlinerMessage::Duplicated) => Message::Outliner(OutlinerMessage::Duplicated),
    Message::Outliner(OutlinerMessage::MergedDown) => Message::Outliner(OutlinerMessage::MergedDown),
    Message::Outliner(OutlinerMessage::MergeConfirmed) => Message::Outliner(OutlinerMessage::MergeConfirmed),
    Message::Outliner(OutlinerMessage::MergeCancelled) => Message::Outliner(OutlinerMessage::MergeCancelled),
    Message::Outliner(OutlinerMessage::Split) => Message::Outliner(OutlinerMessage::Split),
    Message::Outliner(OutlinerMessage::SplitConfirmed) => Message::Outliner(OutlinerMessage::SplitConfirmed),
    Message::Outliner(OutlinerMessage::SplitCancelled) => Message::Outliner(OutlinerMessage::SplitCancelled),
    Message::Outliner(OutlinerMessage::Grouped) => Message::Outliner(OutlinerMessage::Grouped),
    Message::Outliner(OutlinerMessage::Ungrouped) => Message::Outliner(OutlinerMessage::Ungrouped),
    Message::Outliner(OutlinerMessage::RowDragged { .. }) => Message::Outliner(OutlinerMessage::RowDragged { over: 0, fraction: 0.5 }),
    Message::Outliner(OutlinerMessage::FolderCollapseToggled(_)) => Message::Outliner(OutlinerMessage::FolderCollapseToggled(hani_core::NodeId(1))),
    Message::Outliner(OutlinerMessage::FolderDeleted(_)) => Message::Outliner(OutlinerMessage::FolderDeleted(hani_core::NodeId(1))),
    Message::Outliner(OutlinerMessage::SoloEntered(_)) => Message::Outliner(OutlinerMessage::SoloEntered(hani_core::NodeId(1))),
    Message::Outliner(OutlinerMessage::SoloExited) => Message::Outliner(OutlinerMessage::SoloExited),
    Message::Explode(ExplodeMessage::Toggled) => Message::Explode(ExplodeMessage::Toggled),
    Message::Explode(ExplodeMessage::SoloActiveToggled) => Message::Explode(ExplodeMessage::SoloActiveToggled),
    Message::Explode(ExplodeMessage::OthersSeeThroughToggled) => Message::Explode(ExplodeMessage::OthersSeeThroughToggled),
    Message::Outliner(OutlinerMessage::ThumbnailsToggled) => Message::Outliner(OutlinerMessage::ThumbnailsToggled),
    Message::Mask(MaskMessage::ShownToggled) => Message::Mask(MaskMessage::ShownToggled),
    Message::Mask(MaskMessage::TintChanged(_)) => Message::Mask(MaskMessage::TintChanged(0.5)),
    Message::Mask(MaskMessage::PeekStarted) => Message::Mask(MaskMessage::PeekStarted),
    Message::Mask(MaskMessage::PeekEnded) => Message::Mask(MaskMessage::PeekEnded),
    Message::Studio(StudioMessage::BrushImported(_)) =>
        Message::Studio(StudioMessage::BrushImported(None)),
    Message::Studio(StudioMessage::StampImageLoaded(_)) =>
        Message::Studio(StudioMessage::StampImageLoaded(None)),
    Message::Studio(_) => Message::Studio(StudioMessage::RoundChosen),
    Message::Form(_) => Message::Form(FormMessage::DetailSizeChanged(1.0)),
    Message::Hollow(_) => Message::Hollow(HollowMessage::WallChanged(1.0)),
    Message::Deform(_) => Message::Deform(DeformMessage::Applied),
    Message::SmoothBody(_) => Message::SmoothBody(SmoothBodyMessage::Strength(0.5)),
    Message::Reference(ReferenceMessage::Loaded(..)) =>
        Message::Reference(ReferenceMessage::Loaded(hani_core::reference::Plane::Front, None)),
    Message::Reference(_) => Message::Reference(ReferenceMessage::Load),
    Message::Keep(_) => Message::Keep(KeepMessage::Save),
    Message::Scale(ScaleMessage::MonitorMeasured(_)) =>
        Message::Scale(ScaleMessage::MonitorMeasured(None)),
    Message::Scale(ScaleMessage::SystemMeasured(_)) =>
        Message::Scale(ScaleMessage::SystemMeasured(1.0)),
    Message::Scale(_) => Message::Scale(ScaleMessage::Applied),
    Message::Lens(_) => Message::Lens(LensMessage::FieldOfView(40.0)),
    Message::Ceiling(_) => Message::Ceiling(CeilingMessage::Set(4.0)),
    Message::Window(_) =>
        Message::Window(WindowMessage::Changed(iced::window::Id::unique())),
    Message::Navigation(_) => Message::Navigation(NavigationMessage::SpeedKept),
    Message::Autosave(_) => Message::Autosave(AutosaveMessage::Kept),
    Message::DockWidth(_) => Message::DockWidth(DockWidthMessage::Grabbed),
    Message::Turn(TurnMessage::Moved(_)) =>
        Message::Turn(TurnMessage::Moved(iced::Point::new(1.0, 1.0))),
    Message::Turn(TurnMessage::Left) => Message::Turn(TurnMessage::Left),
    Message::Turn(_) => Message::Turn(TurnMessage::Reset),
    Message::Revolve(_) => Message::Revolve(RevolveMessage::Armed(true)),
    Message::Add(_) => Message::Add(AddMessage::Chosen(None)),
    Message::Models(ModelsMessage::FileTaken(_)) => Message::Models(ModelsMessage::FileTaken(None)),
    Message::Models(_) => Message::Models(ModelsMessage::NewBrush),
    Message::Maps(MapsMessage::Taken(_)) => Message::Maps(MapsMessage::Taken(None)),
    Message::Maps(_) => Message::Maps(MapsMessage::Requested),
    Message::Workbench(_) => Message::Workbench(WorkbenchMessage::Fresh),
    Message::Measure(_) => Message::Measure(MeasureMessage::Armed(true)),
    Message::Export(ExportMessage::TextureSize(_)) => Message::Export(ExportMessage::TextureSize(1024)),
    Message::View(ViewMessage::FlatPaintToggled) => Message::View(ViewMessage::FlatPaintToggled),
    Message::View(ViewMessage::PaintToggled) => Message::View(ViewMessage::PaintToggled),
    Message::View(ViewMessage::CavityToggled) => Message::View(ViewMessage::CavityToggled),
    Message::Export(ExportMessage::DetailChanged(_)) => Message::Export(ExportMessage::DetailChanged(ExportDetail::Full)),
    Message::KeySettingChanged(_) => Message::KeySettingChanged(KeySetting::Radius(1.0)),
    Message::Overhang(_) => Message::Overhang(OverhangMessage::Shown(true)),
    Message::Painting(_) => Message::Painting(PaintingMessage::Colour([1, 2, 3])),
    Message::Layers(_) => Message::Layers(LayersMessage::Added),
    Message::Rack(_) => Message::Rack(RackMessage::New),
    Message::Designer(_) => Message::Designer(DesignerMessage::New),
    Message::Cores(CoresMessage::Measured(_)) => Message::Cores(CoresMessage::Measured(Vec::new())),
    Message::Cores(_) => Message::Cores(CoresMessage::Measure),
    Message::Ring(_) => Message::Ring(RingMessage::Split),
    Message::Sketch(_) => Message::Sketch(SketchMessage::Edit(true)),
    Message::Airbrush(_) => Message::Airbrush(AirbrushMessage::Flow(0.5)),
    Message::Coats(_) => Message::Coats(CoatsMessage::Above),
    Message::Decal(DecalMessage::TakenIn(_)) => Message::Decal(DecalMessage::TakenIn(None)),
    Message::Decal(_) => Message::Decal(DecalMessage::AsStamp(true)),
    Message::PaintTouch(PaintTouchMessage::Chosen(_)) => Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Loaded)),
    Message::PaintTouch(PaintTouchMessage::Changed(_)) => Message::PaintTouch(PaintTouchMessage::Changed(TouchSetting::DryCatch(0.5))),
    Message::View(ViewMessage::FramedOnActive) => Message::View(ViewMessage::FramedOnActive),
    Message::Mask(MaskMessage::Cleared) => Message::Mask(MaskMessage::Cleared),
    Message::Mask(MaskMessage::Inverted) => Message::Mask(MaskMessage::Inverted),
    Message::Mask(MaskMessage::AllApplied) => Message::Mask(MaskMessage::AllApplied),
    Message::Mask(MaskMessage::FilterChosen(_)) => Message::Mask(MaskMessage::FilterChosen(hani_core::MaskFilter::Blur)),
    Message::Mask(MaskMessage::AmountChanged(_)) => Message::Mask(MaskMessage::AmountChanged(0.5)),
    Message::Mask(MaskMessage::AmountReleased) => Message::Mask(MaskMessage::AmountReleased),
    Message::Brush(BrushMessage::NumberReleased) => Message::Brush(BrushMessage::NumberReleased),
    Message::Mask(MaskMessage::Generated(_)) => Message::Mask(MaskMessage::Generated(MaskGenerator::Cavity)),
    Message::Mask(MaskMessage::FeatureChanged(_)) => Message::Mask(MaskMessage::FeatureChanged(1.0)),
    Message::Mask(MaskMessage::ThicknessChanged(_)) => Message::Mask(MaskMessage::ThicknessChanged(1.0)),
    Message::Mask(MaskMessage::SplitOff) => Message::Mask(MaskMessage::SplitOff),
}

/// Each message of the walk matches the pattern it was given with, so
/// that a pattern cannot stand in the `match` for a variant the walk
/// never sends.
#[test]
fn each_message_is_the_variant_it_stands_for() {
    for (index, message) in every_message().iter().enumerate() {
        assert!(stands_for(index, message), "entry {index} of the walk is {message:?}");
    }
}

/// The messages of the walk for which `asked` is not `meant`, by name.
fn wrong(asked: fn(&Message) -> bool, meant: fn(&Message) -> bool) -> Vec<String> {
    every_message()
        .iter()
        .filter(|message| asked(message) != meant(message))
        .map(|message| format!("{message:?}: answered {}", asked(message)))
        .collect()
}

/// Asserts that a guard answers, for every message, what it is meant to.
fn pin(guard: &str, asked: fn(&Message) -> bool, meant: fn(&Message) -> bool) {
    let wrong = wrong(asked, meant);
    assert!(wrong.is_empty(), "{guard} answers otherwise than meant for:\n{}", wrong.join("\n"));
}

#[test]
fn what_keeps_the_gizmo_armed() {
    pin("keeps_the_gizmo_armed", keeps_the_gizmo_armed, |message| {
        matches!(
            message,
            Message::Pointer(_)
                | Message::Frame
                | Message::KeyPressed { .. }
                | Message::ToolChanged(_)
                | Message::Brush(BrushMessage::SizingEnded(_))
                | Message::Mask(MaskMessage::PeekEnded)
                | Message::View(ViewMessage::FramedOnActive)
                | Message::Lens(_)
                | Message::Save(SaveMessage::Answered)
                | Message::Shelf(ShelfMessage::Saved { .. })
        )
    });
}

#[test]
fn what_dismisses_the_welcome() {
    pin("dismisses_the_welcome", dismisses_the_welcome, |message| {
        matches!(
            message,
            Message::Welcome(WelcomeMessage::Closed)
                | Message::Document(DocumentMessage::NewSculpt)
                | Message::Document(DocumentMessage::OpenRequested)
                | Message::Document(DocumentMessage::ImportRequested)
                | Message::Document(DocumentMessage::OpenRecent(_))
                | Message::Shelf(ShelfMessage::Opened)
        )
    });
}

#[test]
fn what_closes_the_file_menu() {
    pin("closes_the_file_menu", closes_the_file_menu, |message| {
        matches!(
            message,
            Message::Document(DocumentMessage::NewSculpt)
                | Message::Document(DocumentMessage::OpenRequested)
                | Message::Document(DocumentMessage::ImportRequested)
                | Message::Document(DocumentMessage::OpenRecent(_))
                | Message::Document(DocumentMessage::RecoverAutosave)
                | Message::Document(DocumentMessage::DiscardAutosave)
                | Message::Save(SaveMessage::Requested)
                | Message::Save(SaveMessage::AsRequested)
                | Message::Export(ExportMessage::Requested(_))
                | Message::Print(PrintMessage::SlicerOpened)
                | Message::Print(PrintMessage::Checked)
                | Message::Shelf(ShelfMessage::ToComputer)
        )
    });
}

#[test]
fn what_keeps_the_rename_open() {
    pin("keeps_the_rename_open", keeps_the_rename_open, |message| {
        matches!(
            message,
            Message::Outliner(OutlinerMessage::RenameEdited(_))
                | Message::KeyPressed { .. }
                | Message::Brush(BrushMessage::SizingEnded(_))
                | Message::Mask(MaskMessage::PeekEnded)
                | Message::Save(SaveMessage::Answered)
                | Message::Shelf(ShelfMessage::Saved { .. })
                | Message::Frame
                | Message::Pointer(
                    PointerEvent::Moved { .. }
                        | PointerEvent::Left
                        | PointerEvent::Entered
                        | PointerEvent::Released { .. }
                        | PointerEvent::Scrolled { .. }
                        | PointerEvent::Modifiers { .. }
                        | PointerEvent::Touch { .. }
                )
        )
    });
}

/// What is not anyone's action: the frame, a wake, the pointer moving or
/// over the turn picture, the wheel, a modifier or a dead key alone, a
/// pen's sample, the window measured, and the answers that come back by
/// themselves.
fn by_itself(message: &Message) -> bool {
    use iced::keyboard::{Key, key::Named};
    matches!(
        message,
        Message::Frame
            | Message::Wake
            | Message::CardLost
            | Message::PageHidden
            | Message::CardBack
            | Message::PenSample(_)
            | Message::Update(UpdateMessage::Checked(_))
            | Message::GraphicsNamed(_)
            | Message::Window(_)
            | Message::Scale(ScaleMessage::MonitorMeasured(_) | ScaleMessage::SystemMeasured(_))
            | Message::Turn(TurnMessage::Moved(_) | TurnMessage::Left)
            | Message::KeyPressed {
                key: Key::Named(Named::Shift | Named::AltGraph) | Key::Unidentified,
                ..
            }
            | Message::Pointer(
                PointerEvent::Moved { .. }
                    | PointerEvent::Left
                    | PointerEvent::Entered
                    | PointerEvent::Scrolled { .. }
                    | PointerEvent::Modifiers { .. }
                    | PointerEvent::Touch { phase: TouchPhase::Moved, .. }
            )
    )
}

#[test]
fn what_is_an_action() {
    pin("is_an_action", said::is_an_action, |message| !by_itself(message));
}

/// What pays what other numbers owe (issue 496): everything that is an
/// action but the answers to what a person asked for, which come when they
/// come.
#[test]
fn what_is_done_by_a_person() {
    pin("done_by_a_person", flush::done_by_a_person, |message| {
        !by_itself(message)
            && !matches!(
                message,
                Message::Print(PrintMessage::Answered(_))
                    | Message::Print(PrintMessage::PaletteSynced(_))
                    | Message::Update(UpdateMessage::Downloaded(_))
                    | Message::Update(UpdateMessage::Installed(..))
                    | Message::FitTest(FitTestMessage::Chosen(_))
                    | Message::Link(LinkMessage::Unopened(_))
                    | Message::Save(SaveMessage::Chosen(_))
                    | Message::Save(SaveMessage::Answered)
                    | Message::Save(SaveMessage::ThenContinue(_))
                    | Message::Document(DocumentMessage::OpenChosen(_))
                    | Message::Document(DocumentMessage::ImportChosen(_))
                    | Message::Document(DocumentMessage::ImportLoaded(_))
                    | Message::Export(ExportMessage::Chosen(..))
                    | Message::Cores(CoresMessage::Measured(_))
                    | Message::Studio(
                        StudioMessage::BrushImported(_) | StudioMessage::StampImageLoaded(_)
                    )
                    | Message::Models(ModelsMessage::FileTaken(_))
                    | Message::Maps(MapsMessage::Taken(_))
                    | Message::Decal(DecalMessage::TakenIn(_))
                    | Message::Reference(ReferenceMessage::Loaded(..))
                    | Message::Snip(SnipMessage::Captured(_) | SnipMessage::SaveChosen(_))
                    | Message::Shelf(
                        ShelfMessage::Listed(_)
                            | ShelfMessage::Saved { .. }
                            | ShelfMessage::Fetched { .. }
                            | ShelfMessage::Deleted { .. }
                    )
            )
    });
}

/// Every one of the toolkit's modifier and lock keys, pressed alone, is
/// neither an action nor done by a person, and so splits no drag; so is a
/// dead key (iced_winit 0.14 makes it `Unidentified`) or Compose; a key
/// that is none of these is both (issue 496). The fourteen are the section
/// of iced's `key::Named` headed modifier keys, which ends before `Enter`.
/// The list is this test's own copy of `waits_for_the_next_key`'s, so it
/// catches a key taken out but not one iced adds later: iced 0.14 has no
/// list of its own to ask.
#[test]
fn a_modifier_or_lock_key_alone_is_nothing_done() {
    use iced::keyboard::{Key, Modifiers, key::Named};
    for key in [Key::Unidentified, Key::Named(Named::Compose)] {
        let key = Message::KeyPressed { key, modifiers: Modifiers::empty() };
        assert!(!said::is_an_action(&key), "{key:?} alone is an action");
        assert!(!flush::done_by_a_person(&key), "{key:?} alone is done by a person");
    }
    let modifiers = [
        Named::Alt,
        Named::AltGraph,
        Named::CapsLock,
        Named::Control,
        Named::Fn,
        Named::FnLock,
        Named::NumLock,
        Named::ScrollLock,
        Named::Shift,
        Named::Symbol,
        Named::SymbolLock,
        Named::Meta,
        Named::Hyper,
        Named::Super,
    ];
    for name in modifiers {
        let key = Message::KeyPressed { key: Key::Named(name), modifiers: Modifiers::empty() };
        assert!(!said::is_an_action(&key), "{name:?} alone is an action");
        assert!(!flush::done_by_a_person(&key), "{name:?} alone is done by a person");
    }
    for key in [Key::Named(Named::Enter), Key::Named(Named::ArrowUp), Key::Character("a".into())] {
        let key = Message::KeyPressed { key, modifiers: Modifiers::SHIFT };
        assert!(said::is_an_action(&key), "{key:?} is not an action");
        assert!(flush::done_by_a_person(&key), "{key:?} is not done by a person");
    }
}

#[test]
fn what_is_a_press_or_release() {
    pin("is_a_press_or_release", said::is_a_press_or_release, |message| {
        matches!(
            message,
            Message::Pointer(
                PointerEvent::Pressed { .. }
                    | PointerEvent::Released { .. }
                    | PointerEvent::Touch { .. }
            )
        )
    });
}

#[test]
fn what_lets_rows_wait() {
    pin("lets_rows_wait", rows::lets_rows_wait, |message| {
        matches!(
            message,
            Message::Frame
                | Message::Save(SaveMessage::Answered)
                | Message::Shelf(ShelfMessage::Saved { .. })
                | Message::Wake
                | Message::CardLost
                | Message::PageHidden
                | Message::CardBack
                | Message::Update(UpdateMessage::Checked(_))
                | Message::GraphicsNamed(_)
                | Message::Window(_)
                | Message::Scale(
                    ScaleMessage::MonitorMeasured(_) | ScaleMessage::SystemMeasured(_)
                )
                | Message::Turn(TurnMessage::Moved(_) | TurnMessage::Left)
                | Message::KeyPressed { .. }
                | Message::Pointer(
                    PointerEvent::Moved { .. }
                        | PointerEvent::Left
                        | PointerEvent::Entered
                        | PointerEvent::Released { .. }
                        | PointerEvent::Scrolled { .. }
                        | PointerEvent::Modifiers { .. }
                        | PointerEvent::Touch { .. }
                )
        )
    });
}

/// Of the keys, those `on_key` does something with itself have what is
/// owed laid first, since what they do may read the body or change it: an
/// Enter lays a line, Escape drops one, Tab, Space and Backspace. A letter
/// does not: the message it stands for is asked after it.
#[test]
fn a_key_that_does_something_itself_lets_nothing_wait() {
    use iced::keyboard::{Key, Modifiers, key::Named};
    let waits =
        |key: Key| rows::lets_rows_wait(&Message::KeyPressed { key, modifiers: Modifiers::CTRL });
    for name in [Named::Escape, Named::Tab, Named::Enter, Named::Backspace, Named::Space] {
        assert!(!waits(Key::Named(name)), "{name:?} lets a row wait");
    }
    for key in [Key::Character("z".into()), Key::Named(Named::ArrowUp), Key::Unidentified] {
        assert!(waits(key.clone()), "{key:?} has a row laid");
    }
}

#[test]
fn what_lets_stamps_wait() {
    pin("lets_stamps_wait", shape_reading::lets_stamps_wait, |message| {
        matches!(
            message,
            Message::Frame
                | Message::PenSample(_)
                | Message::Save(SaveMessage::Answered)
                | Message::Shelf(ShelfMessage::Saved { .. })
                | Message::Pointer(
                    PointerEvent::Moved { .. }
                        | PointerEvent::Left
                        | PointerEvent::Entered
                        | PointerEvent::Released { .. }
                )
        )
    });
}

#[test]
fn what_reads_the_films() {
    pin("reads_the_films", shape_reading::reads_the_films, |message| {
        matches!(
            message,
            Message::Export(ExportMessage::Requested(_))
                | Message::Export(ExportMessage::Chosen(..))
                | Message::Print(PrintMessage::SlicerOpened)
        )
    });
}

#[test]
fn what_leaves_the_bench() {
    pin("leaves_the_bench", workbench::leaves_the_bench, |message| {
        matches!(
            message,
            Message::Save(SaveMessage::Requested)
                | Message::Save(SaveMessage::AsRequested)
                | Message::Save(SaveMessage::Chosen(_))
                | Message::Save(SaveMessage::ThenContinue(_))
                | Message::Export(ExportMessage::Requested(_))
                | Message::Export(ExportMessage::Chosen(..))
                | Message::Export(ExportMessage::Pressed(_))
                | Message::Print(PrintMessage::SlicerOpened)
                | Message::FitTest(FitTestMessage::Requested)
                | Message::Document(DocumentMessage::NewSculpt)
                | Message::Document(DocumentMessage::ResetSphere)
                | Message::Document(DocumentMessage::OpenRequested)
                | Message::Document(DocumentMessage::OpenChosen(_))
                | Message::Document(DocumentMessage::OpenRecent(_))
                | Message::Document(DocumentMessage::ImportRequested)
                | Message::Document(DocumentMessage::ImportChosen(_))
                | Message::Document(DocumentMessage::ImportLoaded(_))
                | Message::Update(UpdateMessage::Installed(_, Ok(_)))
                | Message::TitleBar(TitleBarMessage::Close)
                | Message::TitleBar(TitleBarMessage::CloseRequested(_))
                | Message::Document(DocumentMessage::RecoverAutosave)
                | Message::Update(UpdateMessage::InstallRequested(_))
                | Message::Shelf(
                    ShelfMessage::Opened
                        | ShelfMessage::SaveHere
                        | ShelfMessage::ReplaceTaken
                        | ShelfMessage::ToComputer
                        | ShelfMessage::Open(_)
                        | ShelfMessage::Fetched { then: AfterFetch::Open { .. }, .. }
                )
        )
    });
}

#[test]
fn what_may_add_rows() {
    pin("may_add_rows", folds::may_add_rows, |message| {
        !matches!(
            message,
            Message::Frame
                | Message::Pointer(
                    PointerEvent::Moved { .. } | PointerEvent::Left | PointerEvent::Entered
                )
        )
    });
}

/// What lets the document go or puts another in its place, and so waits for
/// a save under way (issue 518); a prompt answered with Save or Cancel does
/// not, nor does a file to be picked, which asks when it is.
#[test]
fn what_waits_for_a_save() {
    pin("waits_for_a_save", saving::waits_for_a_save, |message| {
        matches!(
            message,
            Message::Document(DocumentMessage::NewSculpt)
                | Message::Document(DocumentMessage::ResetSphere)
                | Message::Document(DocumentMessage::OpenRequested)
                | Message::Document(DocumentMessage::OpenRecent(_))
                | Message::Document(DocumentMessage::OpenChosen(_))
                | Message::Document(DocumentMessage::ImportRequested)
                | Message::Document(DocumentMessage::ImportLoaded(_))
                | Message::Document(DocumentMessage::RecoverAutosave)
                | Message::Document(DocumentMessage::DiscardAutosave)
                | Message::TitleBar(TitleBarMessage::CloseRequested(_))
                | Message::Save(SaveMessage::ConfirmAnswered(ConfirmChoice::Discard))
                | Message::Update(UpdateMessage::InstallRequested(_))
                | Message::Update(UpdateMessage::Installed(_, Ok(_)))
                | Message::Shelf(
                    ShelfMessage::Open(_)
                        | ShelfMessage::Fetched { then: AfterFetch::Open { .. }, .. }
                )
        )
    });
}

/// What a stroke in hand goes on past. The tools, the brushes, the
/// workspaces and everything of the document end it; what is walked here is
/// what a hand does in the middle of one, and what no hand does.
#[test]
fn what_a_stroke_goes_on_past() {
    pin("lets_a_stroke_go_on", dropped_drag::lets_a_stroke_go_on, |message| {
        matches!(
            message,
            // The pointer, the pen and the keys round a gesture.
            Message::Pointer(_)
                | Message::PenSample(_)
                | Message::PenButton(PenButtonMessage::Pressed(..))
                // These two end the stroke themselves.
                | Message::Undo
                | Message::Redo
                | Message::Brush(BrushMessage::SizingStarted(_))
                | Message::Brush(BrushMessage::SizingEnded(_))
                | Message::Brush(BrushMessage::RadiusScaled(_))
                | Message::Brush(BrushMessage::Radius(_))
                | Message::Brush(BrushMessage::Strength(_))
                | Message::SymmetryAxisToggled(_)
                | Message::Mask(MaskMessage::PeekStarted)
                | Message::Mask(MaskMessage::PeekEnded)
                | Message::Lens(_)
                | Message::View(ViewMessage::FramedOnActive)
                | Message::Turn(_)
                // The clock, a device and the window.
                | Message::Frame
                | Message::Wake
                | Message::CardLost
                | Message::PageHidden
                | Message::CardBack
                | Message::GraphicsNamed(_)
                | Message::Window(_)
                | Message::Scale(ScaleMessage::MonitorMeasured(_) | ScaleMessage::SystemMeasured(_))
                // An answer that changes nothing in hand.
                | Message::Print(PrintMessage::Answered(_))
                | Message::Print(PrintMessage::PaletteSynced(_))
                | Message::Update(UpdateMessage::Checked(_))
                | Message::Save(SaveMessage::Answered)
                | Message::Update(UpdateMessage::Installed(..))
                | Message::Update(UpdateMessage::Downloaded(_))
                | Message::FitTest(FitTestMessage::Chosen(_))
                | Message::Link(LinkMessage::Unopened(_))
                | Message::Reference(ReferenceMessage::Loaded(..))
                | Message::Cores(CoresMessage::Measured(_))
                | Message::Snip(SnipMessage::Captured(_) | SnipMessage::SaveChosen(_))
                | Message::Shelf(
                    ShelfMessage::Listed(_)
                        | ShelfMessage::Saved { .. }
                        | ShelfMessage::Fetched { then: AfterFetch::Download, .. }
                        | ShelfMessage::Deleted { .. }
                )
                | Message::KeyPressed { .. }
        )
    });
}
