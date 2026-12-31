// SPDX-License-Identifier: AGPL-3.0-only

//! HaniSculpt: a voxel and SDF based 3D sculpting application.

// **No console window on Windows.** Without this the binary is built for the
// console subsystem, so double-clicking it opens a black terminal beside the
// application and leaves it there for the session. A Windows tester's first
// screenshot on 2026-08-30 had exactly that in it.
//
// Redirected output still works: the subsystem flag governs whether a console
// is ALLOCATED, not whether inherited handles are written to. So
// `hanisculpt.exe --version | grep ...` -- which is how `release.yml` reads
// the build ordinal back out of what it just built -- keeps working, because
// its stdout is a pipe. What is lost is running `--version` interactively in
// an existing `cmd` window, where the output goes nowhere: attaching to a
// parent console needs `AttachConsole` and is not worth it for a flag whose
// only consumer is CI.
//
// Release builds only. A debug build keeps its console, because that is where
// `env_logger` output goes while developing.
//
// If this is wrong, CI fails loudly at the readback rather than shipping
// something broken -- which is the safe direction for a change that cannot be
// tested from this machine.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// A moment less a length of time stops the program where the clock began
// later than that, as it does on Windows and macOS soon after they start
// (issue 309): `checked_sub`, and in a test `hani_core::testing::ago`.
#![deny(clippy::unchecked_time_subtraction)]
// What the application has to say goes to the log, or on the screen. What is
// printed all the same has an `expect` with its reason (issue 542).
#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]

mod app;
mod breadcrumbs;
mod camera;
mod card;
mod crash;
mod cursor;
mod curve;
mod desktop_entry;
// The pen, the tablet and the SpaceMouse, and what reads them on each
// platform. See `devices.rs`.
mod devices;
// A module that moved into `devices` keeps its old path here, so that nothing
// that names it had to change in the pull request that moved it. Issue 470
// rewrites the paths and takes these out.
#[cfg(target_os = "linux")]
use devices::input_watch;
#[cfg(target_os = "macos")]
use devices::raw_hid;
#[cfg(target_os = "windows")]
use devices::raw_input;
use devices::{pen, spacemouse, tablet};
mod files;
mod gizmo;
mod icon;
mod last_folder;
mod links;
mod logo;
#[cfg(test)]
mod mesh_truth;
// Vector displacement maps' OpenEXR files, read without the `exr` crate.
mod message;
mod openexr;
mod outside;
// The printer's and the updater's requests, without an HTTP library. Not in a
// browser, which makes neither.
mod navcube;
#[cfg(not(target_arch = "wasm32"))]
mod net;
mod paint_index;
mod palette;
mod paths;
mod printer;
mod recent;
mod report;
mod screens;
mod settings;
mod sha256;
mod sketch;
mod slicer;
mod theme;
mod thumbnails;
mod ui;
mod update;
mod viewport;
mod web;
mod welcome;

use app::Hani;

/// A named function rather than a closure: iced needs this to be callable for
/// any lifetime of the borrowed state, and a closure gets inferred at one
/// specific lifetime instead.
fn app_theme(_state: &Hani) -> iced::Theme {
    theme::theme()
}

/// How long `--tablets` runs the real pipe waiting for the pen to report.
///
/// Long enough to find the pen and press it after reading the instruction,
/// short enough that a redirected run does not look hung.
const TABLET_LISTEN: std::time::Duration = std::time::Duration::from_secs(8);

/// The window: no system title bar, Haniko's badge as its icon where the
/// system shows one (`logo.rs`), and on Linux the app id the desktop entry
/// is found by, which is how Wayland shows the badge (`desktop_entry.rs`).
/// The window, at the start and when it is opened again (`app/lost_card.rs`).
fn window_settings() -> iced::window::Settings {
    // Changed after it is made only on Linux.
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut settings = iced::window::Settings {
        // No compositor title bar: the application draws its own, the way
        // SindriCAD does, so there is one bar instead of two. `panel.rs`'s
        // `header` carries the move, maximise, minimise and close that the
        // decoration would have provided.
        decorations: false,
        icon: logo::window_icon(),
        // The close button must not end the process on its own: unsaved work
        // needs a prompt first. `Hani::subscription` picks the request up as
        // `TitleBarMessage::CloseRequested` and is the only thing that closes the
        // window from here on, so the two must be changed together.
        exit_on_close_request: false,
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    {
        settings.platform_specific.application_id = desktop_entry::APP_ID.to_string();
    }
    settings
}

/// A report asked for on the command line, and whether one was: printed, and
/// the process is then over.
#[expect(
    clippy::print_stdout,
    clippy::disallowed_methods,
    reason = "what a person, or CI, runs the command for"
)]
fn command_line_report() -> bool {
    // **The channel CI reads the build ordinal back out of.**
    //
    // `release.yml` stamps `HANI_BUILD` and then greps this output for it,
    // because the way that stamp goes wrong is silent: `build.rs` returns early
    // when `HANI_COMMIT` is set, and a cached build-script output would ship a
    // binary reporting the previous run's ordinal with nothing anywhere saying
    // so. Compiling proves nothing; asking the artefact does.
    //
    // Flat `key = value`, the same shape `paths::entries` parses, so the update
    // files, the signed manifest and this output all read alike.
    //
    // This is not the "hidden flag pointing the updater elsewhere" that the plan
    // forbids: it takes no argument, opens no socket and writes nothing. Before
    // `crash::install()`, like its two neighbours, so keep it to `option_env!`
    // reads and printing -- there is no panic handler installed yet. Printing
    // the commit is also the AGPL corresponding-source answer.
    if std::env::args().any(|argument| argument == "--version") {
        // Formatted in `update::version_report` rather than here, so it can be
        // unit tested: this crate is binary-only, so nothing in `main.rs` is
        // reachable from a test, and CI greps this exact output for the build
        // ordinal. A reworded line would break the release pipeline silently.
        print!("{}", update::version_report());
        return true;
    }
    // A tablet that does not work is hard to diagnose from inside a running
    // application, so the same detection logic is available without one.
    if std::env::args().any(|argument| argument == "--tablets") {
        use std::io::Write;
        print!("{}", tablet::report());
        // The scan says what is listed; only running the pipe says whether it
        // delivers, and a tablet in mouse mode is listed and silent. Flushed,
        // because the release binary's output is usually a redirect and the
        // instruction has to be readable before the wait, not after it.
        println!(
            "Press the pen to the tablet now: listening for {} seconds.",
            TABLET_LISTEN.as_secs()
        );
        let _ = std::io::stdout().flush();
        print!("{}", tablet::listen(TABLET_LISTEN));
        // Under Wayland none of the above is how the pen is read. See `pen.rs`.
        if let Some(note) = pen::session_note() {
            println!("{note}");
        }
        return true;
    }
    // Likewise for the puck: "it is plugged in and nothing happens" is
    // otherwise indistinguishable from "it was never found".
    if std::env::args().any(|argument| argument == "--spacemouse") {
        print!("{}", spacemouse::report());
        return true;
    }
    false
}

fn main() -> iced::Result {
    if command_line_report() {
        return Ok(());
    }

    // Before anything can panic, and before the window opens. A panic used to
    // take the window and leave nothing behind but a backtrace on a terminal
    // the user had not launched from.
    // In a browser, a panic's message to the console first, so the crash
    // report's hook below chains to it. See `web.rs`.
    web::console_panics();
    crash::install();
    // The settings, read once, here, and handed to the application: the
    // worker threads are wanted before there is one. See `settings.rs`.
    let places = paths::Places::of_user();
    let settings = settings::Settings::load(&places);
    let threads = settings.get(&settings::WORKER_THREADS);
    // The worker threads, sized before anything asks the pool for work. See
    // `app/cores.rs`.
    app::cores::start_pool(threads);
    // The rolling ball's relief is worked out on the pool, never on the
    // window's thread, which is this one. See `app/shape_reading.rs`.
    hani_core::paint::ball::set_relief_in_background(true);
    if let Some(threads) = threads {
        hani_core::paint::ball::set_relief_threads(threads);
    }

    // `hanisculpt`, not `hani_app`: env_logger filters on the MODULE PATH,
    // and the module path is the crate root name, which for a binary target is
    // the `[[bin]] name` rather than the package name. It read `hani_app`
    // until 2026-08-21, matched nothing, and so every `log::info!` in this
    // crate had been invisible since the day it was written -- which is why an
    // import or a resample left no trace in a log people were being told to
    // read. `hani_gpu` IS correct: that one is a library.
    //
    // Not in a browser: it stamps each line with the standard library's
    // clock, which panics there, and its output has nowhere to go.
    #[cfg(not(target_arch = "wasm32"))]
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("warn,hanisculpt=info,hani_gpu=info"),
    )
    .init();

    // The launcher's icon on Linux. See `desktop_entry.rs`.
    desktop_entry::install();

    let mut window = window_settings();
    app::window_place::as_kept(&settings, &mut window);
    let ran = iced::application(
        move || Hani::new(places.clone(), settings.clone()),
        Hani::update,
        Hani::view,
    )
    .title(Hani::title)
    .subscription(Hani::subscription)
    .theme(app_theme)
    // Inter, bundled, so the face does not depend on the machine. It was
    // named and not shipped, and fell back to whatever the system had.
    // The licence is beside the files, in `assets/fonts`.
    .font(include_bytes!("../../../assets/fonts/Inter-Regular.otf").as_slice())
    .font(include_bytes!("../../../assets/fonts/Inter-SemiBold.otf").as_slice())
    // For emphasis in the help pages. In a browser there is no other
    // face to fall back on, and shaping an italic with none panicked.
    .font(include_bytes!("../../../assets/fonts/Inter-Italic.otf").as_slice())
    .default_font(theme::FONT)
    // The interface's own size over the system's: `app/ui_scale.rs`.
    .scale_factor(Hani::interface_scale)
    .antialiasing(true)
    .window(window)
    .run();
    // The window closed while an update is put in place: `app/restart.rs`.
    app::wait_for_an_install(app::AT_THE_END);
    ran
}
