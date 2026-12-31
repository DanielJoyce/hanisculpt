// SPDX-License-Identifier: AGPL-3.0-only

//! Messages exchanged between the widget tree and the application.

use hani_core::MirrorAxis;
use iced::Vector;

use crate::app::{KeySetting, PanelSection, Rail, SpaceMouseSetting, Tool, TopMenu};

/// Which pointer button an event refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    Left,
    Right,
    Middle,
}

/// Input from the viewport, in widget local pixels.
#[derive(Debug, Clone, Copy)]
pub enum PointerEvent {
    Moved {
        position: Vector,
        size: Vector,
    },
    Pressed {
        button: PointerButton,
        position: Vector,
        size: Vector,
    },
    Released {
        button: PointerButton,
    },
    /// Positive is a scroll toward the model.
    ///
    /// Carries where the pointer was, because the zoom is anchored on what is
    /// under it rather than on the camera's target. Legal to add without
    /// weakening the capture rule: the scroll arm already gates on
    /// `cursor.position_in(bounds)`, so there is no case where a scroll is
    /// routed here without a position to go with it.
    Scrolled {
        amount: f32,
        position: Vector,
        size: Vector,
    },
    Modifiers {
        shift: bool,
        control: bool,
        alt: bool,
    },
    /// The pointer left the window, or the window lost the keyboard: either
    /// may mean that nothing more is heard of it, a release among the rest.
    /// See `app/dropped_drag.rs`.
    Left,
    /// The pointer came into the window.
    Entered,
    /// A finger on a touch screen, or a Windows pen, which arrives as one:
    /// which finger, what it did, and where. See `app/touch.rs`.
    Touch {
        finger: u64,
        phase: TouchPhase,
        position: Vector,
        size: Vector,
    },
}

/// What a finger did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchPhase {
    Down,
    Moved,
    /// Lifted, or lost: the window lost it, or a pen left range.
    Up,
}

/// Not `Copy`: one variant carries the raw text of a numeric field being typed
/// into, which has to be owned so a half typed value survives.
#[derive(Debug, Clone)]
pub enum Message {
    Pointer(PointerEvent),
    /// One presented frame, asked for only while something moves or is owed
    /// one: what is on that list is `Hani::why_frames` (`app/redraw.rs`).
    Frame,
    /// Something kept for later came due (the crash net, the lights kept,
    /// a lit row going out), or the SpaceMouse was touched while the window
    /// was drawing nothing. Not the user's doing: it passes every guard of
    /// `Hani::update`. See `app/redraw.rs`.
    Wake,
    /// The graphics device is gone. See `app/lost_card.rs`.
    CardLost,
    /// The page is out of sight: another tab is shown, or it is being left.
    /// Only in a browser. See `web::hidings`.
    PageHidden,
    /// The window is open again, on a new device.
    CardBack,
    /// Flip one mirror plane. A toggle rather than an explicit on/off,
    /// because both the strip button and the keyboard act on what is currently
    /// set rather than knowing it.
    SymmetryAxisToggled(MirrorAxis),
    /// Radial symmetry's copies and axis. See `app/radial.rs`.
    Radial(crate::app::RadialMessage),
    /// A key was pressed and nothing in the widget tree wanted it.
    ///
    /// **Carries the key, not the message the key means.** The subscription
    /// that raises it cannot decide that itself: `iced::event::listen_with`
    /// takes a bare `fn` pointer (`iced_futures-0.14.0/src/event.rs:26`), so
    /// its callback captures nothing and can never see whether a modal card is
    /// up over the document. Decoding therefore happens in `Hani::on_key`,
    /// which can, and that is the one place the modal guard has to live.
    ///
    /// A press that spells nothing is still sent, and dropped there. The
    /// alternative, filtering in the subscription, would mean two places that
    /// know which keys exist.
    KeyPressed {
        key: iced::keyboard::Key,
        modifiers: iced::keyboard::Modifiers,
    },
    /// A left press that no widget in the tree wanted. **Nothing acts on it;
    /// it exists so that something arrives.**
    ///
    /// This is the application's only blur signal, and it is needed because
    /// `text_input` blurs itself without saying so: any left press that is not
    /// over its own bounds sets `state.is_focused = None`
    /// (`text_input.rs:723-735`) and does not capture, and no ancestor stops
    /// it -- `Row::update` forwards every event to every child regardless of
    /// capture (`row.rs:261-271`). The bodies list is a FIXED six or eight
    /// rows tall, so with a handful of bodies there is empty scrollable below
    /// the last row that belongs to no widget at all. A press there used to
    /// produce no message whatsoever, which left `Hani::renaming` set and
    /// the rename field DRAWN BUT DEAD: the user's next keystroke reached
    /// `key_event` as Ignored and fired a tool shortcut -- `s` starting a
    /// brush-radius drag, `x`/`y`/`z` flipping the mirror planes -- which is
    /// verbatim the class of bug `viewport::route_pointer`'s header records as
    /// fixed.
    ///
    /// Left button only, and that is not an oversight: `text_input` blurs on a
    /// LEFT press, so a right press leaves the field focused and must leave
    /// the rename alone. Presses that a widget did want never get here at all
    /// -- `key_event` drops captured events, and the field, a row's
    /// `mouse_area` and the viewport shader all capture their own.
    PressedNothing,
    /// SIZE AND FACING's turn of the model. See `app/facing.rs`.
    Facing(crate::app::FacingMessage),
    /// Open a top bar menu, or close it if it is the one already open.
    TopMenuToggled(TopMenu),
    /// A button of the tool rail. See `app/rail.rs`.
    RailChosen(Rail),
    /// A press that landed neither on the view nor on the card or menu that
    /// is up, which goes. See `ui/presses.rs`.
    PressedElsewhere,
    /// The Stop beside the progress of a long work. See `app/long_work.rs`.
    LongWorkStopped,
    /// Help: opened, a page, a search, a link in a page, closed. See
    /// `app/help.rs`.
    Help(crate::app::HelpMessage),
    /// The About card, opened or closed. See `app/about.rs`.
    About(bool),
    /// The licence, opened from the About card or closed back to it. See
    /// `app/licence.rs`.
    Licence(bool),
    /// A boolean group's controls. See `app/booleans.rs`.
    Boolean(crate::app::BooleanMessage),
    /// The graphics adapter's name, asked when About is first opened. See
    /// `app/adapter.rs`.
    GraphicsNamed(String),
    /// A setting kept in a file that had no control. See
    /// `app/kept_settings.rs`.
    Kept(crate::app::KeptMessage),
    /// The Lighting block. See `app/lighting.rs`.
    Lighting(crate::app::LightingMessage),
    /// Saving in a browser. See `app/shelf.rs`.
    Shelf(crate::app::ShelfMessage),
    /// Snip and report. See `app/snip.rs`.
    Snip(crate::app::SnipMessage),
    /// How the pen was held at the step whose pointer event comes next,
    /// from the compositor. See `pen.rs` and `app/pen.rs`.
    PenSample(crate::tablet::PenState),
    /// How the pen is read. See `app/pen_settings.rs`.
    Pen(crate::app::PenMessage),
    ResetPressurePeak,
    Undo,
    Redo,
    SpaceMouse(SpaceMouseSetting),
    /// Open or close one block of the properties panel.
    SectionToggled(PanelSection),
    /// Choose what a left drag does. Pressing the live tool goes back to
    /// [`crate::app::Tool::Sculpt`], so this covers arming AND disarming and
    /// the cut costs no second variant.
    ToolChanged(Tool),
    /// One of the studio brush controls. See `app/studio.rs`.
    Studio(crate::app::StudioMessage),
    /// One of the form tools' controls. See `app/form.rs`.
    Form(crate::app::FormMessage),
    /// Shell or extract. See `app/hollow.rs`.
    Hollow(crate::app::HollowMessage),
    /// Twist, bend or taper. See `app/deform.rs`.
    Deform(crate::app::DeformMessage),
    /// Smooth the whole body in hand. See `app/smooth_body.rs`.
    SmoothBody(crate::app::SmoothBodyMessage),
    /// The reference pictures and the floor. See `app/references.rs`.
    Reference(crate::app::ReferenceMessage),
    /// Save, Save as new or Revert the brush in hand. See `app/keeping.rs`.
    Keep(crate::app::KeepMessage),
    /// How big the interface is drawn. See `app/ui_scale.rs`.
    Scale(crate::app::ScaleMessage),
    /// The view's lens. See `app/view_lens.rs`.
    Lens(crate::app::LensMessage),
    /// How wide the dock is. See `app/dock_width.rs`.
    DockWidth(crate::app::DockWidthMessage),
    /// Which way up an insert goes on. See `app/insert_turn.rs`.
    Turn(crate::app::TurnMessage),
    /// The revolve's axis up or away. See `app/revolve.rs`.
    Revolve(crate::app::RevolveMessage),
    /// One of the controls of the brushes that add. See `app/adding.rs`.
    Add(crate::app::AddMessage),
    /// An insert brush's models: one chosen, added, taken out, renamed, or
    /// a new insert brush. See `app/insert_brushes.rs`.
    Models(crate::app::ModelsMessage),
    /// A vector displacement map asked for, taken in, or the maps read
    /// again. See `app/maps.rs`.
    Maps(crate::app::MapsMessage),
    /// The workbench: onto it, a fresh piece, or back. See
    /// `app/workbench.rs`.
    Workbench(crate::app::WorkbenchMessage),
    /// The measure: begin one, or clear what was measured. View state: it
    /// changes no voxel and is not saved. See `app/measure.rs`.
    Measure(crate::app::MeasureMessage),
    /// Change the key the next parting uses. It changes no voxel.
    KeySettingChanged(KeySetting),
    /// The overhang view's switch and its one setting.
    Overhang(crate::app::OverhangMessage),
    /// The colour brush's panel.
    Painting(crate::app::PaintingMessage),
    /// The active body's layers of paint. See `app/layers.rs`.
    Layers(crate::app::LayersMessage),
    /// The racks of paints. See `app/rack.rs`.
    Rack(crate::app::RackMessage),
    Designer(crate::app::DesignerMessage),
    Cores(crate::app::CoresMessage),
    /// The memory ceiling, in Preferences. See `app/ceiling.rs`.
    Ceiling(crate::app::CeilingMessage),
    /// The window moved, resized or come up. See `app/window_place.rs`.
    Window(crate::app::WindowMessage),
    /// How the view is turned and zoomed by hand. See `app/navigation.rs`.
    Navigation(crate::app::NavigationMessage),
    /// When the crash net is written. See `app/autosave.rs`.
    Autosave(crate::app::AutosaveMessage),
    Ring(crate::app::RingMessage),
    /// The sketch. See `app/sketching.rs`.
    Sketch(crate::app::SketchMessage),
    /// The airbrush. See `app/airbrush.rs`.
    Airbrush(crate::app::AirbrushMessage),
    /// The one-click coats. See `app/coats.rs`.
    Coats(crate::app::CoatsMessage),
    /// The Decal touch. See `app/decal.rs`.
    Decal(crate::app::DecalMessage),
    /// The bodies and their rows. See `app/outliner.rs`.
    Outliner(crate::app::OutlinerMessage),
    /// The hierarchy's three view buttons. See `app/explode.rs`.
    Explode(crate::app::ExplodeMessage),
    /// The mask: how it is drawn, its verbs, its filters and its
    /// generators. See `app/mask_ops.rs`.
    Mask(crate::app::MaskMessage),
    /// Another document in this one's place: new, opened, recovered,
    /// imported. See `app/document_io.rs`.
    Document(crate::app::DocumentMessage),
    /// A save, and the cards that ask about one. See `app/saving.rs`.
    Save(crate::app::SaveMessage),
    /// An export, and how finely it is meshed. See `app/exporting.rs`.
    Export(crate::app::ExportMessage),
    /// The fit test for the parting keys. See `app/fit_test.rs`.
    FitTest(crate::app::FitTestMessage),
    /// The voxel size and the size of the print. See `app/working_size.rs`.
    Size(crate::app::SizeMessage),
    /// The brush's kind, its numbers and its pattern. See `app/brush_setup.rs`.
    Brush(crate::app::BrushMessage),
    /// The number keys and the brushes on them. See `app/keys.rs`.
    Keys(crate::app::KeysMessage),
    /// The workspaces and the tabs of the dock. See `app/workspace.rs`.
    Workspace(crate::app::WorkspaceMessage),
    /// A button of the pen or of the tablet, pressed, or set. See
    /// `app/pen_buttons.rs`.
    PenButton(crate::app::PenButtonMessage),
    /// What the view shows, and what it is framed on. See `app/camera_ops.rs`.
    View(crate::app::ViewMessage),
    /// The model turned from the cube's menu, or on the import's prompt. See
    /// `app/camera_ops.rs`.
    Orient(crate::app::OrientMessage),
    /// How the paint brush touches the model. See `app/painting.rs`.
    PaintTouch(crate::app::PaintTouchMessage),
    /// The bug report, and the diagnostics copied. See `app/diagnostics.rs`.
    BugReport(crate::app::BugReportMessage),
    /// A link opened in the browser. See `app/help.rs`.
    Link(crate::app::LinkMessage),
    /// An update: looked for, downloaded, installed. See `app/updating.rs`.
    Update(crate::app::UpdateMessage),
    /// The bar, the buttons and the edges of the window, and its close. See
    /// `app/title_bar.rs`.
    TitleBar(crate::app::TitleBarMessage),
    /// A number's field and its slider. See `app/flush.rs`.
    Field(crate::app::FieldMessage),
    /// The Preferences page. See `app/preferences.rs`.
    Preferences(crate::app::PreferencesMessage),
    /// The welcome screen. See `app/welcome_card.rs`.
    Welcome(crate::app::WelcomeMessage),
    /// The slicer and the printer. See `app/printing.rs`.
    Print(crate::app::PrintMessage),
    /// The page of every key. See `app/cards.rs`.
    Shortcuts(crate::app::ShortcutsMessage),
}
