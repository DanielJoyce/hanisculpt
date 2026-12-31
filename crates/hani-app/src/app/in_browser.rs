// SPDX-License-Identifier: AGPL-3.0-only

//! Which of Preferences' and Export's controls the browser build draws
//! (issue 270, piece 5).
//!
//! The ticket, as the maintainer agreed it: "what a browser cannot do is
//! not shown there". A control is drawn in the browser build only if it
//! does something there; a panel left with nothing in it is not drawn. The
//! choice is [`drawn`], one function that is told whether this is the
//! browser, so that a test on the desktop can ask it both ways; the
//! drawing asks it with [`BROWSER`].
//!
//! Each answer is read from the code, not from a list, and says why.

/// Whether this is the browser build. See `docs/WEB.md`.
pub(super) const BROWSER: bool = cfg!(target_arch = "wasm32");

/// A control, or a group of controls that stand or fall together, whose
/// place in the browser build is a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Control {
    /// PEN: the pen's state, *Pressure*, *Curve* and its picture, *Tilt
    /// steers stroke*, the readout and its reset.
    Pen,
    /// TABLET BUTTONS: what each of the pen's and the tablet's buttons do.
    TabletButtons,
    /// SPACEMOUSE, all of it.
    SpaceMouse,
    /// INTERFACE SIZE, all of it.
    InterfaceSize,
    /// *Check for updates*, and *Offer it again* while a build is skipped;
    /// the same tick on the welcome screen and in the Help menu, and the
    /// Help menu's offer of a build.
    CheckForUpdates,
    /// The Help menu's *Snip and report...*, and its key on the shortcuts
    /// card.
    Snip,
    /// *Welcome screen on startup*, and the welcome screen's own *Show this
    /// screen on startup*.
    WelcomeOnStartup,
    /// *Worker threads* and *Measure*.
    WorkerThreads,
    /// *Memory ceiling*.
    MemoryCeiling,
    /// *Autosave every* and *After a pause of*.
    Autosave,
    /// NAVIGATION, all of it.
    Navigation,
    /// SLICER AND PRINTER: *Host*, *Port*, *Presets*, *Check the printer*
    /// and *Open in OrcaSlicer*, with the File menu's two of the same names
    /// (`Hani::top_menu_panel_in`).
    SlicerAndPrinter,
    /// FILAMENTS' *Sync filaments from printer*.
    SyncFilaments,
    /// FILAMENTS' slots: a name, a colour and a material each.
    FilamentSlots,
}

impl Control {
    #[cfg(test)]
    pub(super) const ALL: [Control; 14] = [
        Control::Pen,
        Control::TabletButtons,
        Control::SpaceMouse,
        Control::InterfaceSize,
        Control::CheckForUpdates,
        Control::Snip,
        Control::WelcomeOnStartup,
        Control::WorkerThreads,
        Control::MemoryCeiling,
        Control::Autosave,
        Control::Navigation,
        Control::SlicerAndPrinter,
        Control::SyncFilaments,
        Control::FilamentSlots,
    ];
}

/// Whether `control` is drawn, in the browser build if `browser`.
///
/// On the desktop every one is. In the browser:
///
/// - **Pen** and **TabletButtons**: no. The pen reaches the application
///   from the compositor (`pen.rs`, Linux) or from the operating system's
///   own reader (`tablet.rs`, one `backend` each for Linux, Windows and
///   macOS); the browser build is none of those and gets the backend that
///   spawns nothing (`tablet.rs`, `SUPPORTED: false`), and iced passes no
///   pressure with a pointer or a touch. So the pen is never in range,
///   `Tablet::stamp_pressure` is always 1, a tilt is never read, and no
///   button press arrives: the pressure switch, the curve, the tilt switch
///   and every button's choice change nothing.
/// - **SpaceMouse**: no. `spacemouse.rs` has a reader for Linux, Windows
///   and macOS, and the browser build gets the one that spawns nothing.
/// - **InterfaceSize**: yes. The factor is iced's `scale_factor`, which the
///   browser build draws at as the desktop does; it is not kept there
///   (`paths.rs` gives no folders), so it lasts the session.
/// - **CheckForUpdates**: no. `update::check` is inert in a browser (the
///   page is the build, `docs/WEB.md`), so no build is offered and none is
///   skipped, and the switch is not kept.
/// - **Snip**: no. The picture is a screenshot, which iced reads back by
///   waiting on a mapped buffer, and WebGPU refuses that (`app/snip.rs`).
/// - **WelcomeOnStartup**: no. It is read once, as the application starts,
///   from `welcome.conf`, which the browser cannot keep: every start there
///   shows the welcome screen, whatever the switch said.
/// - **WorkerThreads**: no. The browser build has one core and no pool
///   (`docs/WEB.md`), and the count is read only at the next start, from
///   the settings, which are not kept there.
/// - **MemoryCeiling**: no. Nothing is kept there, so the number would be
///   lost at the next start, and the ceiling is the browser's fixed top,
///   four gibibytes (`app/ceiling.rs`).
/// - **Autosave**: no. There is no crash net there (`paths.rs` gives no
///   folders).
/// - **Navigation**: yes. The view is turned and zoomed there as here; as
///   the interface's size, it lasts the session.
/// - **SlicerAndPrinter** and **SyncFilaments**: no. A browser can start no
///   slicer and reach no printer (`printer.rs`'s `query` refuses there), and
///   `printer.conf` and `slicer.conf` are not kept.
/// - **FilamentSlots**: yes. What the slots hold is written into a 3MF
///   (`Palette::as_filaments`, `app/document_io.rs`), which the browser
///   exports as a download; Enter cannot keep them there.
pub(super) fn drawn(control: Control, browser: bool) -> bool {
    match control {
        Control::InterfaceSize | Control::Navigation | Control::FilamentSlots => true,
        Control::Pen
        | Control::TabletButtons
        | Control::SpaceMouse
        | Control::CheckForUpdates
        | Control::Snip
        | Control::WelcomeOnStartup
        | Control::WorkerThreads
        | Control::MemoryCeiling
        | Control::Autosave
        | Control::SlicerAndPrinter
        | Control::SyncFilaments => !browser,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The desktop draws every control; the browser only the interface's
    /// size, how the view is turned and zoomed, and the filament slots.
    #[test]
    fn the_browser_draws_only_what_does_something_there() {
        for control in Control::ALL {
            assert!(drawn(control, false), "{control:?} is not drawn on the desktop");
            assert_eq!(
                drawn(control, true),
                matches!(
                    control,
                    Control::InterfaceSize | Control::Navigation | Control::FilamentSlots
                ),
                "{control:?} in the browser"
            );
        }
        // The tests are built for the desktop.
        const { assert!(!BROWSER) };
    }
}
