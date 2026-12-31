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

use std::path::PathBuf;
use std::sync::LazyLock;

use hani_core::brush::compound::Shape;

use crate::app::tool_own::{Owner, Sizes};
use crate::app::window_place::WindowPlace;
use crate::paths::Places;

use super::backend::File;
use super::value::{FreeLetter, Most, Value};
use crate::pen::{PadActions, PenAction};
use crate::ui::Spec;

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
}

impl<T: Value> Described for Setting<T> {
    fn file(&self) -> File {
        self.file
    }

    fn key(&self) -> &'static str {
        self.key
    }

    fn read(&self, text: &str) -> String {
        T::parsed(text).unwrap_or_else(|| self.default.clone()).held(&self.range).written()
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

    /// The size each tool was left at, in millimetres, with the sculpt they
    /// were set on. `app/tool_own/between_runs.rs`.
    TOOL_SIZES: Sizes = {
        file: TOOLS,
        key: "sizes",
        default: Sizes::NONE,
        range: Spec::millimetres(crate::app::MIN_RADIUS_MM..=crate::app::MAX_RADIUS_MM),
    }
}
