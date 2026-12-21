// SPDX-License-Identifier: AGPL-3.0-only

//! What the tests of the application share: an application at the
//! viewport's size, a press and a release, a key as the window sends it,
//! a document with unsaved work, a scratch directory and an imported
//! mesh. Moved out of `app.rs`'s `mod tests` (issue 189).

use super::*;
use iced::Vector;

/// `update` returns a `Task` now. Tests do not run the iced runtime, so
/// there is nothing to hand it to and dropping it is correct, but it must
/// be dropped deliberately rather than by `#[allow]`, or a test that should
/// have driven a dialog would pass silently.
pub(super) fn update(app: &mut Hani, message: Message) {
    let task = app.update(message);
    drop(task);
}

/// Let the autosave's interval and the pause after the last action go by,
/// and send the frames a write takes, as a window idle that long would.
pub(super) fn wait_out_the_interval(app: &mut Hani) {
    app.last_autosave = std::time::Instant::now() - std::time::Duration::from_secs(600);
    app.last_activity = std::time::Instant::now() - std::time::Duration::from_secs(60);
    update(app, Message::Wake);
    while app.autosave.in_flight() {
        update(app, Message::Wake);
    }
    app.autosave.settle();
}

pub(super) const SIZE: Vector = Vector { x: 800.0, y: 600.0 };

pub(super) fn centre_of_viewport() -> Vector {
    Vector::new(SIZE.x / 2.0, SIZE.y / 2.0)
}

pub(super) fn app() -> Hani {
    Hani::with_tablet(crate::tablet::Tablet::inert())
}

/// An application whose files are kept in folders no other application of
/// the run is given, and empty: for a test that writes a settings file, so
/// that what it writes is not read by the next test to build an
/// application on its thread, as [`app`]'s folders are
/// (`Places::of_this_test`).
pub(super) fn app_of_its_own() -> Hani {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = crate::paths::test_root().join(format!("own-{next}"));
    let _ = std::fs::remove_dir_all(&root);
    app_over(crate::paths::Places::under(&root))
}

/// An application built over `places`, as the application started again
/// over the same folders would be.
pub(super) fn app_over(places: crate::paths::Places) -> Hani {
    let settings = crate::settings::Settings::load(&places);
    Hani::with_devices(crate::tablet::Tablet::inert(), SpaceMouse::inert(), places, settings)
}

/// An application whose document is a ball `radius_mm` across from its
/// middle, framed as the starting ball is, in place of the 30 mm one.
///
/// For a test that holds whatever the size of the body (issue 195): a
/// 10 mm ball is about a tenth of the starting ball's dense bricks
/// (arithmetic: the surface goes as the square of the radius), and every
/// redistance, bake and remesh over it a tenth of the work. Not for a test
/// that aims at pixels where the 30 mm ball is.
///
/// The document is swapped by `reset_sculpt_to` (`app/document_io.rs`),
/// the path File > New takes, so the camera, the history and the meshes are
/// this ball's. The application is built on the 30 mm ball first: a test
/// that builds it and asks one thing took 0.06 to 0.07 s in the dev
/// profile, measured with `/usr/bin/time` (issue 195).
pub(super) fn with_ball(radius_mm: f32) -> Hani {
    let mut app = app();
    app.reset_sculpt_to(radius_mm);
    app
}

/// Give `app` a memory ceiling of `bytes` in place of the document's
/// (`hani_core::project::MAX_DOCUMENT_BYTES`), for Save, the autosave, Open
/// and Recover alike: so that a test can take a small document past it
/// (issue 529).
pub(super) fn with_ceiling(app: &mut Hani, bytes: u64) {
    app.ceiling = bytes;
}

/// What the document of `app` is charged against the ceiling, to the byte:
/// the writer's census, asked by beginning a write under ceilings each as
/// high as the last refusal said it needed, until one is not refused.
pub(super) fn charged(app: &Hani) -> u64 {
    let mut ceiling = 0;
    loop {
        match hani_core::project::Pieces::begin(&app.doc, ceiling) {
            Ok(_) => return ceiling,
            Err(hani_core::ProjectError::TooMuchData { bytes, .. }) => ceiling = bytes,
            Err(other) => panic!("the census was refused for another reason: {other:?}"),
        }
    }
}

/// Whether two applications' active bodies hold the same field, to the bit,
/// however their bricks are kept: [`hani_core::testing::same_field`].
pub(super) fn same_field(one: &Hani, other: &Hani) -> bool {
    hani_core::testing::same_field(one.doc.active_volume(), other.doc.active_volume())
}

/// Every byte of the mask over every brick of the body, in order: what two
/// masks are compared by, bit for bit. Resolved, so a test that changes
/// the polarity compares that besides. Moved here from
/// `sketch_mask_tests.rs` for the Move's (issue 424).
pub(super) fn mask_bytes(app: &Hani) -> Vec<u8> {
    let volume = app.doc.active_volume();
    let mut coords: Vec<hani_core::BrickCoord> = volume.brick_coords().collect();
    coords.sort_by_key(|coord| (coord.0.z, coord.0.y, coord.0.x));
    let dim = hani_core::BRICK_DIM as i32;
    let mask = volume.mask();
    coords
        .into_iter()
        .flat_map(|coord| {
            let origin = coord.origin();
            (0..dim).flat_map(move |z| {
                (0..dim)
                    .flat_map(move |y| (0..dim).map(move |x| origin + glam::IVec3::new(x, y, z)))
            })
        })
        .map(|cell| mask.at(cell))
        .collect()
}

pub(super) fn press(app: &mut Hani, at: Vector) {
    app.on_pointer(PointerEvent::Pressed { button: PointerButton::Left, position: at, size: SIZE });
}

pub(super) fn release(app: &mut Hani) {
    app.on_pointer(PointerEvent::Released { button: PointerButton::Left });
}

// --- the keyboard, as the window sends it ---------------------------------

/// A window event carrying `character`, pressed or released.
///
/// The fields beyond `key` and `modifiers` are what a real winit press
/// fills in and `key_event` ignores; they are here because the literal
/// does not compile without them.
pub(super) fn key_window_event(
    character: &str,
    modifiers: iced::keyboard::Modifiers,
) -> iced::Event {
    iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
        key: iced::keyboard::Key::Character(character.into()),
        modified_key: iced::keyboard::Key::Character(character.into()),
        physical_key: iced::keyboard::key::Physical::Unidentified(
            iced::keyboard::key::NativeCode::Unidentified,
        ),
        location: iced::keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    })
}

pub(super) fn key_release_event(character: &str) -> iced::Event {
    iced::Event::Keyboard(iced::keyboard::Event::KeyReleased {
        key: iced::keyboard::Key::Character(character.into()),
        modified_key: iced::keyboard::Key::Character(character.into()),
        physical_key: iced::keyboard::key::Physical::Unidentified(
            iced::keyboard::key::NativeCode::Unidentified,
        ),
        location: iced::keyboard::Location::Standard,
        modifiers: iced::keyboard::Modifiers::empty(),
    })
}

/// `character` pressed with no modifier, as the window sends it: through
/// `key_event`'s decode and then `Hani::on_key`'s guard, as a person's
/// press goes.
pub(super) fn key_down(app: &mut Hani, character: &str) {
    let pressed = key_window_event(character, iced::keyboard::Modifiers::empty());
    window_key(app, pressed);
}

/// `character` let go, as the window sends it: through `key_event`.
pub(super) fn key_up(app: &mut Hani, character: &str) {
    window_key(app, key_release_event(character));
}

fn window_key(app: &mut Hani, event: iced::Event) {
    let unclaimed = iced::event::Status::Ignored;
    if let Some(message) = key_event(event, unclaimed, iced::window::Id::unique()) {
        update(app, message);
    }
}

// --- the S and U drags ---------------------------------------------------

/// A drag of S or U as a person makes it: the pointer over the middle of
/// the viewport, the key held, ten moves of the pointer 12 pixels to the
/// left, each taken in by a frame as on screen, and the key let go.
/// Moved here from `takes_tests.rs` for `sizing_tests.rs` (issue 442).
pub(super) fn drag_holding(app: &mut Hani, key: &str) {
    let middle = centre_of_viewport();
    let moved = |at: Vector| Message::Pointer(PointerEvent::Moved { position: at, size: SIZE });
    update(app, moved(middle));
    update(app, Message::Frame);
    key_down(app, key);
    for step in 1..=10 {
        update(app, moved(Vector::new(middle.x - step as f32 * 12.0, middle.y)));
        update(app, Message::Frame);
    }
    key_up(app, key);
}

// --- paint ---------------------------------------------------------------

/// Every painted voxel of the active body. Moved here from
/// `painting.rs`'s tests for `sizing_tests.rs` (issue 442).
pub(super) fn painted(app: &Hani) -> Vec<hani_core::paint::field::Rgba> {
    let volume = app.doc.active_volume();
    let mut paint = Vec::new();
    if volume.paint().is_empty() {
        return paint;
    }
    for coord in volume.brick_coords() {
        let origin = coord.origin();
        for index in 0..32 * 32 * 32 {
            let cell = origin + glam::IVec3::new(index % 32, (index / 32) % 32, index / 1024);
            let rgba = volume.paint().at(cell);
            if rgba != hani_core::paint::field::BARE {
                paint.push(rgba);
            }
        }
    }
    paint
}

/// How covered the most covered of `paint` is, out of 255.
pub(super) fn most_covered(paint: &[hani_core::paint::field::Rgba]) -> u8 {
    paint.iter().map(|rgba| rgba[3]).max().unwrap_or(0)
}

// --- the confirm-before-discard prompt -----------------------------------

/// An app with a stroke in it and nowhere to save it, which is the state
/// every one of these is about.
pub(super) fn app_with_unsaved_work() -> Hani {
    let mut app = app();
    press(&mut app, centre_of_viewport());
    release(&mut app);
    assert!(app.unsaved, "the fixture did not actually dirty the document");
    app
}

// --- the recent list and the crash net -----------------------------------

/// A scratch directory for one test's recent list and autosave, so nothing
/// here can reach the real ones.
pub(super) fn scratch(name: &str) -> std::path::PathBuf {
    let directory = std::env::temp_dir().join(format!("hani-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// A [`scratch`] directory taken away when the test ends, passed or failed:
/// what in it a test made unreadable or unwritable is opened up first, so
/// that a folder a test marked read-only is not left behind in the
/// temporary directory.
pub(super) struct Scratch(std::path::PathBuf);

impl Scratch {
    pub(super) fn new(name: &str) -> Self {
        let directory = std::env::temp_dir().join(format!("hani-{name}-{}", std::process::id()));
        Self::open_up(&directory);
        let _ = std::fs::remove_dir_all(&directory);
        Self(scratch(name))
    }

    /// The folders of an application started over this directory.
    pub(super) fn places(&self) -> crate::paths::Places {
        crate::paths::Places::under(&self.0)
    }

    fn open_up(path: &std::path::Path) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let Ok(data) = std::fs::symlink_metadata(path) else { return };
            if data.is_symlink() {
                return;
            }
            let mode = if data.is_dir() { 0o700 } else { 0o600 };
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
            if data.is_dir() {
                for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
                    Self::open_up(&entry.path());
                }
            }
        }
        #[cfg(not(unix))]
        let _ = path;
    }
}

impl std::ops::Deref for Scratch {
    type Target = std::path::Path;

    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        Self::open_up(&self.0);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Build what a finished import delivers, with a chosen guess about which
/// way the mesh's own up pointed.
pub(super) fn imported_with(resting_up: Option<hani_core::Facing>) -> crate::message::Imported {
    let mut volume = hani_core::Volume::new(0.5);
    volume.seed_sphere(Vec3::new(0.0, 20.0, 0.0), 6.0);
    volume.mark_everything_dirty();
    crate::message::Imported {
        volume,
        report: hani_core::voxelise::VoxeliseReport::default(),
        source: std::path::PathBuf::from("nightwing.obj"),
        elapsed_ms: 0.0,
        resting_up,
    }
}

/// Whether this session's own crash net is on disk: not one a previous
/// session left, which `Hani::offers_a_net` asks.
pub(super) fn wrote_a_net(app: &Hani) -> bool {
    app.net.written().is_some_and(std::path::Path::is_file)
}
