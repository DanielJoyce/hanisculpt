// SPDX-License-Identifier: AGPL-3.0-only

//! The registry: every setting on the store, each written once. See
//! `settings.rs`.
//!
//! A setting is added as a row of the table at the foot of this file and
//! nowhere else: a [`Setting`] cannot be made outside this module (a test
//! can ask a row for itself with another range, `Setting::ranged`), and
//! the table makes the constant a feature asks by and its place in [`ALL`]
//! in one go, so there is no second list to remember.
//!
//! One family of rows is not in the table: the falloff, the flat middle and
//! the strength of each tool, a row to each a control sets ([`tool_rows`]),
//! whose keys and ranges are the tools' own (`app/tool_own/written.rs`).
//! [`every`] walks both.

use std::num::NonZeroU16;
use std::path::PathBuf;
use std::sync::LazyLock;

use hani_core::brush::compound::Shape;

use crate::app::tool_own::{Owner, Sizes};
use crate::app::window_place::WindowPlace;
use crate::paths::Places;

use super::backend::File;
use super::value::{FreeLetter, Most, Value};
use crate::pen::{PadActions, PenAction};
use crate::printer::Host;
use crate::sketch;
use crate::spacemouse::{self, Axis, AxisBinding, ButtonAction, Mode};
use crate::ui::Spec;
use hani_core::paint::occlusion;
use hani_gpu::lights;

/// The settings a person chooses, in the configuration directory: one
/// file, a line a setting, each key headed by what it belongs to.
///
/// **One file and not one a concern.** A person who looks in the folder
/// finds one file to read, to copy to another machine or to delete, and
/// each line says what it is. And the policy for when to write (issue 451)
/// has one file to owe a write to: a drag of the field of view and then of
/// the dock is one write and one sync, where a file a concern is one each.
/// What is a list or a table and not a line (the lights, the key bindings,
/// the filament slots) would bury the lines and can be a file of its own
/// on the same store: a setting names its file.
pub const SETTINGS: File = File { path: Places::config_file, name: "settings.conf" };

/// How the pen is read and what its buttons do: a file of its own, since a
/// button of the tablet is one of a list and the pen goes with the desk it
/// is on, not with the rest of the settings.
pub const PEN: File = File { path: Places::config_file, name: "pen.conf" };

/// How the SpaceMouse moves the view and what its buttons do: a file of its
/// own, as the pen's is.
pub const SPACEMOUSE: File = File { path: Places::config_file, name: "spacemouse.conf" };

/// The numbers each tool was left at: a file of its own, since it is a table
/// of tools, written each time one of them is changed, and would bury the
/// lines a person chose once.
pub const TOOLS: File = File { path: Places::config_file, name: "tools.conf" };

/// One setting: everything that is said of it, said once.
///
/// Which control changes it is said in a test and not here
/// (`app/kept_controls_tests.rs`, issue 452): it works the control on a
/// screen and reads the key back out of the file.
pub struct Setting<T: Value> {
    file: File,
    key: &'static str,
    default: T,
    range: T::Range,
}

impl<T: Value> Setting<T> {
    /// What it is in a folder that keeps nothing yet.
    pub const fn default(&self) -> &T {
        &self.default
    }

    /// What holds it to what its control can show: what the control is
    /// given, and what a value read or set is held to.
    pub const fn range(&self) -> &T::Range {
        &self.range
    }

    /// What `text` is, as a file would have it: held to the range if it is a
    /// value, the default if it is not. A comment after a value is no part of
    /// it, unless a value may have a `#` in it ([`Value::HAS_A_HASH`]).
    pub(super) fn value(&self, text: &str) -> T {
        let text = if T::HAS_A_HASH { text } else { super::before_a_comment(text) };
        T::parsed(text).unwrap_or_else(|| self.default.clone()).held(&self.range)
    }

    /// This setting with another range: for a test of what asks a row for
    /// its range, which has no other way to a row whose range is not the
    /// one it has on this machine.
    #[cfg(test)]
    pub fn ranged(&self, range: T::Range) -> Self {
        Self { file: self.file, key: self.key, default: self.default.clone(), range }
    }
}

/// A setting of whatever type, as the store and a walk of the registry ask
/// of it.
pub trait Described {
    /// The file it is kept in.
    fn file(&self) -> File;

    /// Its key there.
    fn key(&self) -> &'static str;

    /// What `text` is read as, as a file would have it: held to the range
    /// if it is a value, the default if it is not.
    fn read(&self, text: &str) -> String;

    /// The default, as a file would have it.
    fn default_text(&self) -> String;

    /// The least and the most it can be, as numbers, where it has them.
    #[cfg(test)]
    fn ends(&self) -> Option<(f32, f32)>;

    /// Whether the whole line is its value, a `#` in it and all.
    #[cfg(test)]
    fn has_a_hash(&self) -> bool;
}

impl<T: Value> Described for Setting<T> {
    fn file(&self) -> File {
        self.file
    }

    fn key(&self) -> &'static str {
        self.key
    }

    fn read(&self, text: &str) -> String {
        self.value(text).written()
    }

    #[cfg(test)]
    fn has_a_hash(&self) -> bool {
        T::HAS_A_HASH
    }

    /// Held to the range, as what is read is: a default can be beyond the
    /// most of a machine (the memory ceiling's 6 GB on a smaller one).
    fn default_text(&self) -> String {
        self.default.clone().held(&self.range).written()
    }

    #[cfg(test)]
    fn ends(&self) -> Option<(f32, f32)> {
        T::ends(&self.range)
    }
}

/// How wide the dock comes, and the narrowest it is dragged to
/// (`app/dock_width.rs`, issue 377). The panel it replaced was 258; the
/// inspector's numbers and the five shapes of a profile were tight in that,
/// seen on the screen. The four tabs fit it with 53.6 to spare: the widest
/// row, Sculpt's, is 190.4 of the 244 inside the padding, by Inter's
/// advances at 11 (the arithmetic is in `docs/WORKSPACES.md`, "The tabs").
const DOCK_COMES: f32 = 276.0;

/// What one tool was left at, its size aside: a row a value, each `auto` for a
/// tool never set, and none for a value no control of that tool sets.
pub struct ToolRows {
    pub owner: Owner,
    pub falloff: Option<Setting<Option<Shape>>>,
    pub plateau: Option<Setting<Option<f32>>>,
    pub strength: Option<Setting<Option<f32>>>,
}

impl ToolRows {
    fn of(owner: Owner) -> Self {
        fn row<T: Value>(owner: Owner, value: &str, range: T::Range) -> Setting<Option<T>> {
            // Once for each of the rows there are: `TOOL_ROWS`.
            let key = format!("{}.{value}", owner.name()).leak();
            Setting { file: TOOLS, key, default: None, range }
        }
        let plateau = || row(owner, "plateau", owner.plateau_spec().range());
        let strength = || row(owner, "strength", owner.strength_spec().range());
        Self {
            owner,
            falloff: owner.has_a_falloff().then(|| row(owner, "falloff", ())),
            plateau: owner.has_a_flat_middle().then(plateau),
            strength: owner.has_a_strength().then(strength),
        }
    }

    /// Those it has.
    pub fn every(&self) -> impl Iterator<Item = &dyn Described> {
        let falloff = self.falloff.as_ref().map(|row| row as &dyn Described);
        let plateau = self.plateau.as_ref().map(|row| row as &dyn Described);
        let strength = self.strength.as_ref().map(|row| row as &dyn Described);
        [falloff, plateau, strength].into_iter().flatten()
    }

    /// Whether `lines` have one of them.
    pub fn are_in(&self, lines: &super::Lines<'_>) -> bool {
        self.every().any(|row| lines.has(row))
    }
}

static TOOL_ROWS: LazyLock<Vec<ToolRows>> =
    LazyLock::new(|| Owner::every().map(ToolRows::of).collect());

/// The rows of every tool.
pub fn tool_rows() -> &'static [ToolRows] {
    &TOOL_ROWS
}

/// Every setting on the store: the table's, and then the tools'.
pub fn every() -> impl Iterator<Item = &'static dyn Described> {
    let tools = tool_rows().iter().flat_map(ToolRows::every);
    ALL.iter().copied().chain(tools)
}

/// The files the registry has settings in, each once, in the order they
/// first come.
pub(super) fn files() -> Vec<File> {
    let mut files: Vec<File> = Vec::new();
    for setting in every() {
        if files.iter().all(|file| file.name != setting.file().name) {
            files.push(setting.file());
        }
    }
    files
}

/// The settings kept in `file`, in the order it has them.
pub(super) fn of(file: File) -> impl Iterator<Item = &'static dyn Described> {
    every().filter(move |setting| setting.file().name == file.name)
}

/// The table: each row a constant of its name, and its place in [`ALL`].
macro_rules! registry {
    ($(
        $(#[$about:meta])*
        $name:ident: $kind:ty = {
            file: $file:expr,
            key: $key:literal,
            default: $default:expr,
            range: $range:expr $(,)?
        }
    )*) => {
        $(
            $(#[$about])*
            pub const $name: Setting<$kind> = Setting {
                file: $file,
                key: $key,
                default: $default,
                range: $range,
            };
        )*

        /// Every setting of the table, in the order its file has them.
        const ALL: &[&dyn Described] = &[$(&$name),*];
    };
}

registry! {
    /// How many worker threads the pool has, or `auto` for one to each
    /// thread of the machine. `app/cores.rs`.
    WORKER_THREADS: Option<usize> = {
        file: SETTINGS,
        key: "cores.threads",
        default: None,
        range: Most { least: 1, most: crate::app::cores::available },
    }

    /// The most a document may cost in memory, bodies and paint together,
    /// in whole gibibytes: from the least a new ball is made and saved in
    /// to what the machine has. `app/ceiling.rs`.
    MEMORY_CEILING: usize = {
        file: SETTINGS,
        key: "memory.ceiling",
        default: crate::app::ceiling::SHIPPED,
        range: Most { least: crate::app::ceiling::FLOOR, most: crate::app::ceiling::machine },
    }

    /// How wide the dock is, in logical pixels: from the width it comes at
    /// to the widest it can be dragged. `app/dock_width.rs`.
    DOCK_WIDTH: f32 = {
        file: SETTINGS,
        key: "dock.width",
        default: DOCK_COMES,
        range: DOCK_COMES..=640.0,
    }

    /// How big the interface is drawn, as a factor, or `auto` for one
    /// worked out from the monitor. `app/ui_scale.rs`.
    INTERFACE_SCALE: Option<f32> = {
        file: SETTINGS,
        key: "interface.scale",
        default: None,
        range: 0.75..=2.0,
    }

    /// The view's field of view, in degrees. `app/view_lens.rs`.
    FIELD_OF_VIEW: f32 = {
        file: SETTINGS,
        key: "view.field_of_view",
        default: crate::camera::REFERENCE_FOV_DEGREES,
        range: crate::camera::FOV_DEGREES,
    }

    /// How far a mask drawn as a shape fades either side of its edge, in
    /// voxels. `app/sketch_mask.rs`.
    MASK_FEATHER: f32 = {
        file: SETTINGS,
        key: "mask.feather",
        default: crate::app::HALFSPACE_FEATHER_VOXELS,
        // From one, under which the core makes no narrower an edge.
        range: 1.0..=20.0,
    }

    /// Whether the mask's brush goes through thin parts, and not only over the
    /// side it is pressed on. `app/sketch_mask.rs`.
    MASK_THROUGH: bool = {
        file: SETTINGS,
        key: "mask.through",
        default: true,
        range: (),
    }

    /// The key that switches the view's projection. O for orthographic, as
    /// Blender's numpad 5 is no key a laptop has. `app/view_lens.rs`.
    PERSPECTIVE_KEY: FreeLetter = {
        file: SETTINGS,
        key: "view.perspective_key",
        default: FreeLetter::O,
        range: (),
    }

    /// Whether the view is in perspective, and not orthographic.
    /// `app/view_lens.rs`.
    PERSPECTIVE: bool = {
        file: SETTINGS,
        key: "view.perspective",
        default: true,
        range: (),
    }

    /// How fast a drag turns the view, over the speed it comes at.
    /// `app/navigation.rs`, as the three after it.
    ORBIT_SPEED: f32 = {
        file: SETTINGS,
        key: "orbit.speed",
        default: 1.0,
        range: 0.25..=4.0,
    }

    /// Whether a drag turns the view the other way round.
    ORBIT_REVERSED: bool = {
        file: SETTINGS,
        key: "orbit.reversed",
        default: false,
        range: (),
    }

    /// How fast the wheel and a pinch zoom, over the speed they come at.
    ZOOM_SPEED: f32 = {
        file: SETTINGS,
        key: "zoom.speed",
        default: 1.0,
        range: 0.25..=4.0,
    }

    /// Whether they zoom the other way round.
    ZOOM_REVERSED: bool = {
        file: SETTINGS,
        key: "zoom.reversed",
        default: false,
        range: (),
    }

    /// How long between one crash net and the next, in seconds.
    ///
    /// Two minutes was a compromise against the write itself, when the write
    /// was on the thread that draws. That thread pays only for a copy now,
    /// and the hand need not stop for the write (`app/autosave.rs`), so what
    /// a shorter one costs is the disk: the whole file each time.
    AUTOSAVE_EVERY: f32 = {
        file: SETTINGS,
        key: "autosave.every",
        default: 120.0,
        range: 30.0..=1800.0,
    }

    /// How long the pointer must have been still before the crash net is
    /// begun, in seconds.
    ///
    /// This was here to hide a hitch: the write was on the thread that
    /// draws, measured at **1.55 GB/s**, so a 159 MB model took 100 ms and the
    /// 671 MB autosave seen from a real scan session about 430 ms -- some
    /// twenty six dropped frames, every two minutes, in the middle of
    /// sculpting. Waiting for a pause put the hitch where it was not seen.
    ///
    /// There is next to no hitch to hide now: a copy of the document, 2.5 to
    /// 3.6 ms for a file of 350 MB (measured, `docs/PERFORMANCE.md`), and the
    /// rest is another thread's (`app/autosave.rs`). The pause is kept, and
    /// with it that a net is of work the hand had finished. What is done after
    /// it began no longer gives it up.
    AUTOSAVE_PAUSE: f32 = {
        file: SETTINGS,
        key: "autosave.pause",
        default: 3.0,
        range: 1.0..=60.0,
    }

    /// Whether the brush's radius is scaled with the model's size.
    /// `Hani::rescale_radius`.
    DYNAMIC_RADIUS: bool = {
        file: SETTINGS,
        key: "brush.scale_with_model",
        default: false,
        range: (),
    }

    /// Whether LIGHTING was last on the screen. `app/lighting.rs`.
    LIGHTING_SHOWN: bool = {
        file: SETTINGS,
        key: "view.lighting",
        default: false,
        range: (),
    }

    /// Where the window was left, how large, and whether it was maximised; or
    /// `auto`, for where the system puts it. `app/window_place.rs`.
    WINDOW: Option<WindowPlace> = {
        file: SETTINGS,
        key: "window",
        default: None,
        range: (),
    }

    /// The folder a file was last opened from or saved to, or `auto` for
    /// none. `last_folder.rs`.
    LAST_FOLDER: Option<PathBuf> = {
        file: SETTINGS,
        key: "files.folder",
        default: None,
        range: (),
    }

    /// Whether how hard the pen is pressed is read. `app/pen_settings.rs`.
    PEN_PRESSURE: bool = {
        file: PEN,
        key: "pressure.on",
        default: true,
        range: (),
    }

    /// The curve a press is given up on: under one a light touch bites
    /// harder. `app/pen_settings.rs`, and `tablet::shape`.
    PEN_CURVE: f32 = {
        file: PEN,
        key: "pressure.curve",
        default: 1.0,
        range: 0.30..=3.00,
    }

    /// Whether a stroke is steered by how the pen leans.
    /// `app/pen_settings.rs`.
    PEN_TILT: bool = {
        file: PEN,
        key: "tilt.on",
        default: true,
        range: (),
    }

    /// What the lower button of the pen does: to start with the right mouse
    /// button, as GTK and Qt read it. `app/pen_buttons.rs`, as the three
    /// after it.
    PEN_LOWER: PenAction = {
        file: PEN,
        key: "button.lower",
        default: PenAction::Right,
        range: (),
    }

    /// What its upper button does: the middle mouse button to start with.
    PEN_UPPER: PenAction = {
        file: PEN,
        key: "button.upper",
        default: PenAction::Middle,
        range: (),
    }

    /// What its third button does, on a pen that has one.
    PEN_THIRD: PenAction = {
        file: PEN,
        key: "button.third",
        default: PenAction::NOTHING,
        range: (),
    }

    /// What each of the tablet's own buttons does, in their order.
    PAD_BUTTONS: PadActions = {
        file: PEN,
        key: "buttons.tablet",
        default: PadActions::NOTHING,
        range: (),
    }

    /// How strongly washes and contrasts pool, on every body.
    /// `app/pooling.rs`, as the two after it.
    FILM_POOLING: f32 = {
        file: SETTINGS,
        key: "film.pooling",
        default: occlusion::POOLING,
        range: occlusion::POOLING_RANGE,
    }

    /// How far they pool: the radius of the ball they pool under, in
    /// millimetres.
    FILM_REACH: f32 = {
        file: SETTINGS,
        key: "film.reach",
        default: occlusion::POOLING_REACH,
        range: occlusion::POOLING_REACH_RANGE,
    }

    /// How big a metallic paint's flakes are drawn, in millimetres.
    FILM_SPARKLE: f32 = {
        file: SETTINGS,
        key: "film.sparkle",
        default: lights::FLAKE_SIZE,
        range: lights::FLAKE_SIZE_RANGE,
    }

    /// The shape the cut is drawn as: a Line to start with, the lead's
    /// decision on issue 387. `app/sketching.rs`, as the nine after it.
    CUT_SHAPE: sketch::Shape = {
        file: SETTINGS,
        key: "cut.shape",
        default: sketch::Shape::Line,
        range: (),
    }

    /// The cut's Edit.
    CUT_EDIT: bool = {
        file: SETTINGS,
        key: "cut.edit",
        default: false,
        range: (),
    }

    /// The cut's Through. The maintainer, on 2026-12-14: "A closed shape
    /// should be a "cylinder" that punches through."
    CUT_THROUGH: bool = {
        file: SETTINGS,
        key: "cut.through",
        default: true,
        range: (),
    }

    /// Part's Edit.
    PART_EDIT: bool = {
        file: SETTINGS,
        key: "part.edit",
        default: false,
        range: (),
    }

    /// What the mask is laid by: its brush to start with, the mask as it
    /// always was, or one of the shapes (issue 388).
    MASK_SHAPE: sketch::MaskShape = {
        file: SETTINGS,
        key: "mask.shape",
        default: sketch::MaskShape(None),
        range: (),
    }

    /// The Edit of the mask's shapes.
    MASK_EDIT: bool = {
        file: SETTINGS,
        key: "mask.edit",
        default: false,
        range: (),
    }

    /// The Through of the mask's shapes; its brush's is [`MASK_THROUGH`].
    MASK_SHAPE_THROUGH: bool = {
        file: SETTINGS,
        key: "mask.shape_through",
        default: true,
        range: (),
    }

    /// The shape the revolve's profile is drawn as: the lead's decision on
    /// issue 389, as its Edit is.
    REVOLVE_SHAPE: sketch::Shape = {
        file: SETTINGS,
        key: "revolve.shape",
        default: sketch::Shape::Freehand,
        range: (),
    }

    /// The revolve's Edit.
    REVOLVE_EDIT: bool = {
        file: SETTINGS,
        key: "revolve.edit",
        default: true,
        range: (),
    }

    /// The Edit beside the brush's Stroke strip (issue 390). The strip itself
    /// is not kept: it is Drawn at each start.
    STROKE_EDIT: bool = {
        file: SETTINGS,
        key: "stroke.edit",
        default: false,
        range: (),
    }

    /// Whether the welcome screen opens as the application starts. It does
    /// where nothing is kept: the screen a first run most needs is this one,
    /// and one hidden from who never asked is a fault nobody sees.
    WELCOME_SHOWN: bool = {
        file: SETTINGS,
        key: "welcome.show",
        default: true,
        range: (),
    }

    /// Whether each start asks for a newer build. On, settled 2026-08-30: who
    /// most needs to hear that their build is stale is who turned the welcome
    /// screen off. `update::settings` is what stands, a packager's word over
    /// this.
    UPDATE_CHECK: bool = {
        file: SETTINGS,
        key: "update.check",
        default: true,
        range: (),
    }

    /// The build that was declined, or `auto` for none. A newer one is still
    /// offered.
    UPDATE_SKIP: Option<u64> = {
        file: SETTINGS,
        key: "update.skip",
        default: None,
        range: (),
    }

    /// The printer's host name or address, or `auto` for no printer. There is
    /// no discovery. `printer.rs`.
    PRINTER_HOST: Option<Host> = {
        file: SETTINGS,
        key: "printer.host",
        default: None,
        range: (),
    }

    /// The port its Moonraker listens on.
    PRINTER_PORT: NonZeroU16 = {
        file: SETTINGS,
        key: "printer.port",
        default: NonZeroU16::new(crate::printer::MOONRAKER_PORT).expect("a port"),
        range: (),
    }

    /// The folder of the slicer's presets, or `auto` for one that is looked
    /// for. `slicer.rs`.
    SLICER_PRESETS: Option<PathBuf> = {
        file: SETTINGS,
        key: "slicer.presets",
        default: None,
        range: (),
    }

    /// The name of the rack in hand. One that no rack has is the first.
    /// `app/rack.rs`.
    RACK_IN_HAND: String = {
        file: SETTINGS,
        key: "rack.in_hand",
        default: String::new(),
        range: (),
    }

    /// Whether the puck moves the model or the camera. `devices/spacemouse.rs`,
    /// as all of its file. The deadzone, the time and the speeds a puck comes
    /// with are SindriCAD's, tuned against the same SpaceNavigator.
    PUCK_MODE: Mode = {
        file: SPACEMOUSE,
        key: "mode",
        default: Mode::Object,
        range: (),
    }

    /// The counts an axis is still under. The cap does not sit perfectly
    /// still, and its rest reading wanders by a few.
    PUCK_DEADZONE: f32 = {
        file: SPACEMOUSE,
        key: "deadzone",
        default: 24.0,
        range: spacemouse::DEADZONE_SPEC.range(),
    }

    /// How long the puck reports nothing before it is taken to be let go, in
    /// milliseconds.
    PUCK_STILL_AFTER: f32 = {
        file: SPACEMOUSE,
        key: "still_after",
        default: 120.0,
        range: spacemouse::STALE_SPEC.range(),
    }

    /// How fast it pans, over the speed it comes at.
    PUCK_PAN_SPEED: f32 = {
        file: SPACEMOUSE,
        key: "speed.pan",
        default: 1.0,
        range: spacemouse::SPEED_SPEC.range(),
    }

    /// How fast it zooms.
    PUCK_ZOOM_SPEED: f32 = {
        file: SPACEMOUSE,
        key: "speed.zoom",
        default: 1.0,
        range: spacemouse::SPEED_SPEC.range(),
    }

    /// How fast it turns the view.
    PUCK_ORBIT_SPEED: f32 = {
        file: SPACEMOUSE,
        key: "speed.orbit",
        default: 1.0,
        range: spacemouse::SPEED_SPEC.range(),
    }

    /// Which axis of the puck pans across, written `tx`, or `-tx` the other
    /// way round.
    ///
    /// Which axis drives what is SindriCAD's map, verbatim. The signs, here and
    /// in the five after it, are NOT: every one of them is the opposite of
    /// SindriCAD's, and deliberately so. SindriCAD drives `camera-controls`,
    /// whose `truck` and `tumble` move the camera and leave it to the caller to
    /// negate for object-style motion. `OrbitCamera` already bakes that
    /// negation in, because a mouse drag has to carry the model with the
    /// cursor. The sign convention ported verbatim on top of that negates
    /// twice, and every axis comes out backwards on the real device.
    ///
    /// These are a starting point to tune from: the two conventions differ per
    /// axis rather than uniformly. Flip them in Preferences, and the lines of
    /// the file are what to put here.
    PUCK_PAN_X: AxisBinding = {
        file: SPACEMOUSE,
        key: "axis.pan_x",
        default: AxisBinding { source: Axis::Tx, invert: true },
        range: (),
    }

    /// Which pans up and down.
    PUCK_PAN_Y: AxisBinding = {
        file: SPACEMOUSE,
        key: "axis.pan_y",
        default: AxisBinding { source: Axis::Tz, invert: true },
        range: (),
    }

    /// Which zooms.
    PUCK_ZOOM: AxisBinding = {
        file: SPACEMOUSE,
        key: "axis.zoom",
        default: AxisBinding { source: Axis::Ty, invert: true },
        range: (),
    }

    /// Which turns the view round.
    PUCK_ORBIT_AZ: AxisBinding = {
        file: SPACEMOUSE,
        key: "axis.orbit_az",
        default: AxisBinding { source: Axis::Rz, invert: false },
        range: (),
    }

    /// Which tips it.
    PUCK_ORBIT_POLAR: AxisBinding = {
        file: SPACEMOUSE,
        key: "axis.orbit_polar",
        default: AxisBinding { source: Axis::Rx, invert: true },
        range: (),
    }

    /// Which rolls it.
    PUCK_ROLL: AxisBinding = {
        file: SPACEMOUSE,
        key: "axis.roll",
        default: AxisBinding { source: Axis::Ry, invert: true },
        range: (),
    }

    /// What the puck's first button does.
    PUCK_BUTTON_1: ButtonAction = {
        file: SPACEMOUSE,
        key: "button.1",
        default: ButtonAction::Undo,
        range: (),
    }

    /// And its second.
    PUCK_BUTTON_2: ButtonAction = {
        file: SPACEMOUSE,
        key: "button.2",
        default: ButtonAction::Redo,
        range: (),
    }

    /// The size each tool was left at, in millimetres, with the sculpt they
    /// were set on. `app/tool_own/between_runs.rs`.
    TOOL_SIZES: Sizes = {
        file: TOOLS,
        key: "sizes",
        default: Sizes::NONE,
        range: Spec::millimetres(crate::app::MIN_RADIUS_MM..=crate::app::MAX_RADIUS_MM),
    }
}
