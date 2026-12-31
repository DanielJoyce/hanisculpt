// SPDX-License-Identifier: AGPL-3.0-only

//! What the tests of the application share: an application at the
//! viewport's size, a press and a release, a key as the window sends it,
//! a document with unsaved work, a scratch directory and an imported
//! mesh. Moved out of `app.rs`'s `mod tests` (issue 189).

use super::*;
use hani_core::testing::NOTHING_WILL_COME;
use iced::Vector;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::RecvTimeoutError;

/// `update` returns a `Task` now. Tests do not run the iced runtime, so
/// there is nothing to hand it to and dropping it is correct, but it must
/// be dropped deliberately rather than by `#[allow]`, or a test that should
/// have driven a dialog would pass silently.
pub(super) fn update(app: &mut Hani, message: Message) {
    let task = app.update(message);
    drop(task);
}

/// Escape, as the window sends it.
pub(super) fn escape_key() -> Message {
    let key = iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape);
    Message::KeyPressed { key, modifiers: iced::keyboard::Modifiers::empty() }
}

/// Escape pressed.
pub(super) fn escape(app: &mut Hani) {
    update(app, escape_key());
}

/// Wait for the long work that runs beside the window, and send the frame
/// that puts its answer in place. It waits on the worker's answer, not on a
/// clock.
pub(super) fn settle_long_work(app: &mut Hani) {
    assert!(app.long_work.is_running(), "no long work was begun: {}", app.status);
    app.long_work.wait_for_the_answer();
    update(app, Message::Frame);
    assert!(!app.long_work.is_running(), "a frame left the answer waiting: {}", app.status);
}

/// Export to `path`, and wait until the file is there or was refused.
pub(super) fn export_to(app: &mut Hani, format: ExportFormat, path: &std::path::Path) {
    app.export(format, path);
    settle_long_work(app);
}

/// [`settle_long_work`] for a press that may have begun none, and with nothing
/// else a frame does but what follows every message.
pub(super) fn land_what_was_begun(app: &mut Hani) {
    if app.long_work.is_running() {
        app.long_work.wait_for_the_answer();
        app.long_work_frame();
        app.publish_visibility();
        assert!(!app.long_work.is_running(), "the answer waits: {}", app.status);
    }
}

/// Do `wait`, which waits for another thread, and hand back what it came to;
/// or fail, naming `what` was waited for, if it does not end.
#[track_caller]
pub(super) fn waited_for<T: Send + 'static>(
    what: &str,
    wait: impl FnOnce() -> T + Send + 'static,
) -> T {
    let (say, said) = std::sync::mpsc::channel();
    std::thread::spawn(move || say.send(wait()));
    match said.recv_timeout(NOTHING_WILL_COME) {
        Ok(came) => came,
        Err(RecvTimeoutError::Timeout) => panic!("{what}: nothing in {NOTHING_WILL_COME:?}"),
        Err(RecvTimeoutError::Disconnected) => panic!("{what}: the wait for it panicked"),
    }
}

/// The window there is, for a task that asks which it is.
pub(super) fn the_window() -> iced::window::Id {
    static ID: std::sync::OnceLock<iced::window::Id> = std::sync::OnceLock::new();
    *ID.get_or_init(iced::window::Id::unique)
}

/// Everything `task` answers with, to its end, as the window's runtime would
/// have it. Asked for the window, it answers with [`the_window`].
#[track_caller]
pub(super) fn answers_of(task: Task<Message>) -> Vec<iced_runtime::Action<Message>> {
    use iced_runtime::futures::futures::StreamExt;
    let Some(answers) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    let answers = answers.filter_map(async |action| match action {
        iced_runtime::Action::Window(iced_runtime::window::Action::GetLatest(asked)) => {
            let _ = asked.send(Some(the_window()));
            None
        }
        action => Some(action),
    });
    waited_for("a task's answers", move || pollster::block_on(answers.collect()))
}

/// The body in hand with `volume` for its field, as if it had always been.
pub(super) fn with_field(app: &mut Hani, volume: hani_core::Volume) {
    let body = app.doc.active();
    app.doc.replace_volume(body, volume).expect("a body in hand");
}

/// The Detail control pressed for `voxel_size`, and its answer in place.
pub(super) fn resampled_to(app: &mut Hani, voxel_size: f32) {
    update(app, Message::Size(SizeMessage::Resample(voxel_size)));
    settle_long_work(app);
    assert_eq!(app.doc.voxel_size(), voxel_size, "the resample was not taken: {}", app.status);
}

/// The starting ball, painted all over: the smaller document of the
/// measurements of a save, of syncing and of an autosave.
pub(super) fn painted_all_over() -> Hani {
    let mut app = app();
    update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Paint)));
    update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(crate::app::PaintTouch::Fill)));
    update(&mut app, Message::Painting(crate::app::PaintingMessage::FillLike(255)));
    press(&mut app, centre_of_viewport());
    release(&mut app);
    assert!(!app.doc.active_volume().paint().is_empty(), "the fill painted nothing");
    app
}

/// The autosave's interval, and the pause after the last action, are over.
pub(super) fn interval_and_pause_gone_by(app: &mut Hani) {
    let long_ago = hani_core::testing::ago(std::time::Duration::from_secs(600));
    app.last_autosave = long_ago;
    app.last_activity = long_ago;
}

/// Let the autosave's interval and the pause after the last action go by,
/// and hear what the write came to, as a window idle that long would.
pub(super) fn wait_out_the_interval(app: &mut Hani) {
    interval_and_pause_gone_by(app);
    update(app, Message::Wake);
    app.autosave.writer.settle_or_fail();
    update(app, Message::Save(SaveMessage::Answered));
}

/// The writing thread, kept busy until this is dropped, so that a save or an
/// autosave begun meanwhile stays under way for as long as a test wants it to.
pub(super) struct HeldBack {
    _until: std::sync::mpsc::Sender<()>,
}

impl HeldBack {
    pub(super) fn of(app: &Hani) -> Self {
        let (until, let_go) = std::sync::mpsc::channel::<()>();
        let _ = app.autosave.writer.start("held back", move || {
            let _ = let_go.recv();
        });
        Self { _until: until }
    }
}

/// A disk that takes the first bytes it is given and does not come back until
/// the test says so, which is a slow one with no clock in it.
pub(super) struct StuckDisk {
    reached: std::sync::mpsc::Sender<()>,
    let_go: std::sync::mpsc::Receiver<()>,
}

/// The test's hold on a [`StuckDisk`]: dropped, it lets the disk go.
pub(super) struct Stuck {
    reached: Option<std::sync::mpsc::Receiver<()>>,
    _until: std::sync::mpsc::Sender<()>,
}

impl StuckDisk {
    pub(super) fn new() -> (Self, Stuck) {
        let (reached, is_reached) = std::sync::mpsc::channel();
        let (until, let_go) = std::sync::mpsc::channel();
        (Self { reached, let_go }, Stuck { reached: Some(is_reached), _until: until })
    }
}

impl Stuck {
    /// Once the first bytes have come to the disk.
    pub(super) fn reached(mut self) -> Self {
        let reached = self.reached.take().expect("it is waited for once");
        waited_for("the first bytes", move || reached.recv()).expect("the disk was let go of");
        self
    }
}

impl std::io::Write for StuckDisk {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let _ = self.reached.send(());
        let _ = self.let_go.recv();
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Keep the writing thread busy until somebody begins to wait for it, so that
/// what has to wait for it can be seen to have waited: whether anybody has. A
/// caller that does not wait finds it busy for as long as it looks.
pub(super) fn busy_until_waited_for(app: &Hani) -> std::sync::Arc<AtomicBool> {
    let waited_for = std::sync::Arc::new(AtomicBool::new(false));
    let (until, let_go) = std::sync::mpsc::channel::<()>();
    let held = (waited_for.clone(), until);
    app.autosave.writer.until_waited_for.lock().expect("the writer").push(held);
    let _ = app.autosave.writer.start("until waited for", move || {
        // A wait the writer is not told of ends too, and is seen as none.
        let _ = let_go.recv_timeout(NOTHING_WILL_COME);
    });
    waited_for
}

pub(super) const SIZE: Vector = Vector { x: 800.0, y: 600.0 };

pub(super) fn centre_of_viewport() -> Vector {
    Vector::new(SIZE.x / 2.0, SIZE.y / 2.0)
}

pub(super) fn app() -> Hani {
    Hani::with_tablet(crate::tablet::Tablet::inert())
}

/// An application whose files are kept in folders no other application of
/// the run is given, empty, and gone with it (`Places::of_its_own`): for a
/// test that writes a settings file, so that what it writes is not read by the
/// next test to build an application on its thread, as [`app`]'s folders are
/// (`Places::of_this_test`).
pub(super) fn app_of_its_own() -> Hani {
    app_of_its_own_over(MODEL_RADIUS_MM)
}

/// [`app_of_its_own`], over a starting ball `radius_mm` from its middle to
/// its surface ([`with_ball`]).
pub(super) fn app_of_its_own_over(radius_mm: f32) -> Hani {
    window(crate::paths::Places::of_its_own("own"), radius_mm)
}

/// An application built over `places`, as the application started again
/// over the same folders would be.
pub(super) fn app_over(places: crate::paths::Places) -> Hani {
    window(places, MODEL_RADIUS_MM)
}

fn window(places: crate::paths::Places, radius_mm: f32) -> Hani {
    let settings = crate::settings::Settings::load(&places);
    let (tablet, puck) = (crate::tablet::Tablet::inert(), SpaceMouse::inert());
    Hani::with_devices(tablet, puck, places, settings, radius_mm)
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
/// The application starts on this ball, so the 30 mm one is not asked for.
pub(super) fn with_ball(radius_mm: f32) -> Hani {
    Hani::with_tablet_over(crate::tablet::Tablet::inert(), radius_mm)
}

/// The starting ball of `app` seen through the other projection or the same,
/// framed as an application that opened under it frames it. The lens is
/// kept, and the next [`app`] of the thread opens under it: with the
/// projection changed and no more, a view would be at the distance of
/// whichever test, or case of a property, went before.
pub(super) fn ball_seen(app: &mut Hani, orthographic: bool) {
    update(app, Message::Lens(crate::message::LensMessage::Perspective(!orthographic)));
    app.open_under(app.camera.lens(), MODEL_RADIUS_MM);
}

/// Give `app` a memory ceiling of `bytes` in place of the one set in
/// Preferences (`app/ceiling.rs`), for every door that asks it: Save, the
/// autosave, Open, Recover, a model, and every road that grows the
/// document. So that a test can take a small document past it (issues 529,
/// 557).
pub(super) fn with_ceiling(app: &mut Hani, bytes: u64) {
    app.ceiling = bytes;
}

/// Have `app`'s machine say that it can spare `memory` as a project is opened
/// (`app/read_room.rs`): `|| Some(1 << 30)`. A test's application is told
/// nothing until then.
pub(super) fn with_spare(app: &mut Hani, memory: super::read_room::Spare) {
    app.machine.spare = memory;
}

/// What the document of `app` is charged against the ceiling, to the byte:
/// the writer's census (`hani_core::project::charged`).
pub(super) fn charged(app: &Hani) -> u64 {
    hani_core::project::charged(&app.doc)
}

/// Whether two applications' active bodies hold the same field, to the bit,
/// however their bricks are kept: [`hani_core::testing::same_field`].
pub(super) fn same_field(one: &Hani, other: &Hani) -> bool {
    hani_core::testing::same_field(one.doc.active_volume(), other.doc.active_volume())
}

/// Every bit of the active body's field in one number, the bricks it stores
/// among it: [`hani_core::testing::field_digest`]. Two applications both at
/// hand are asked with [`same_field`], or with
/// [`hani_core::testing::same_bricks_and_field`], which hash nothing.
pub(super) fn digest(app: &Hani) -> u64 {
    hani_core::testing::field_digest(app.doc.active_volume())
}

/// Every byte of the active body's mask over every brick of the body, in
/// order, the polarity resolved: [`hani_core::testing::mask_bytes`].
pub(super) fn mask_bytes(app: &Hani) -> hani_core::testing::Bytes {
    hani_core::testing::mask_bytes(app.doc.active_volume())
}

/// Every brick the active body's mask stores, and the bytes in it:
/// [`hani_core::testing::stored_mask`].
pub(super) fn stored_mask(app: &Hani) -> Vec<(hani_core::BrickCoord, hani_core::testing::Bytes)> {
    hani_core::testing::stored_mask(app.doc.active_volume())
}

/// The field of the active body as it was, its bricks shared with the body
/// and not copied. Two are equal where their [`digest`]s are, which is asked
/// by comparing them: the digest is made only to print one.
#[derive(Clone)]
pub(super) struct FieldKept(std::sync::Arc<hani_core::Volume>);

impl PartialEq for FieldKept {
    fn eq(&self, other: &Self) -> bool {
        hani_core::testing::same_bricks_and_field(&self.0, &other.0)
    }
}

impl std::fmt::Debug for FieldKept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "a field of digest {:016x}", hani_core::testing::field_digest(&self.0))
    }
}

/// [`FieldKept`] of the active body.
pub(super) fn field_kept(app: &Hani) -> FieldKept {
    FieldKept(std::sync::Arc::new(app.doc.active_volume().shape_only()))
}

/// Everything a stroke can change of the active body: its field, where its
/// paint is and what it is, and its mask. Two are equal where the bodies
/// are, and one prints in a line.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct BodyBytes {
    pub(super) field: FieldKept,
    pub(super) paint: hani_core::testing::Bytes,
    pub(super) mask: hani_core::testing::Bytes,
}

pub(super) fn body_bytes(app: &Hani) -> BodyBytes {
    BodyBytes { field: field_kept(app), paint: paint_bytes(app), mask: mask_bytes(app) }
}

/// The puck's first button set to `action` and pressed, by the road a
/// press takes: the reader counts it, and the next frame runs it.
pub(super) fn press_the_puck(app: &mut Hani, action: crate::spacemouse::ButtonAction) {
    app.spacemouse.config.buttons[0] = action;
    app.spacemouse.simulate_press(0);
    update(app, Message::Frame);
}

/// How many voxels of the active body are inside it.
pub(super) fn solid_voxels(app: &Hani) -> usize {
    hani_core::testing::solid_voxels(app.doc.active_volume())
}

pub(super) fn press(app: &mut Hani, at: Vector) {
    app.on_pointer(PointerEvent::Pressed { button: PointerButton::Left, position: at, size: SIZE });
}

/// The button let go, and what that began beside the window, a cut, a
/// revolve or a model, in place.
pub(super) fn release(app: &mut Hani) {
    app.on_pointer(PointerEvent::Released { button: PointerButton::Left });
    land_what_was_begun(app);
}

/// A body deleted, and a history with room for no other: an allowance of one
/// byte, so that the next entry pushed evicts the delete while the stroke
/// budget is nowhere near its ceiling.
pub(super) fn with_a_deleted_body_next_to_go(app: &mut Hani) {
    use hani_core::{Change, Entry, History, Volume};
    let in_hand = app.doc.active();
    let mut second = Volume::new(app.doc.voxel_size());
    second.seed_sphere(glam::Vec3::new(60.0, 0.0, 0.0), 10.0);
    let doomed = app.doc.add_body("Body 2", second);
    app.remesh_dirty();
    app.history = History::with_budgets(hani_core::DEFAULT_HISTORY_BUDGET, 1);
    let at = app.doc.index_of(doomed).expect("the second body");
    let node = app.doc.remove(at);
    app.history.push(Entry::new(vec![Change::NodeRemoved { at, node: Box::new(node) }]));
    app.doc.set_active(in_hand);
}

/// Merge Down pressed, and what came of it in place: the merge, or nothing
/// where it asks first or is refused.
pub(super) fn merge_down(app: &mut Hani) {
    update(app, Message::Outliner(OutlinerMessage::MergedDown));
    land_what_was_begun(app);
}

/// Split's button pressed, and its card up if the body in hand is in parts.
pub(super) fn look_for_parts(app: &mut Hani) {
    update(app, Message::Outliner(OutlinerMessage::Split));
    land_what_was_begun(app);
}

/// The body in hand split into its loose parts, card and all.
pub(super) fn split_into_parts(app: &mut Hani) {
    look_for_parts(app);
    update(app, Message::Outliner(OutlinerMessage::SplitConfirmed));
    land_what_was_begun(app);
}

/// The body in hand split along its mask, and its halves in place.
pub(super) fn split_the_mask_off(app: &mut Hani) {
    update(app, Message::Mask(MaskMessage::SplitOff));
    land_what_was_begun(app);
}

/// What the mask's Amount slider sends for a step, held or by an arrow key
/// (which sends no release at all): the step, and its release owed.
pub(super) fn amount_step(amount: f32) -> Message {
    Message::Field(FieldMessage::Set(
        "mask.amount".into(),
        Box::new(Message::Mask(MaskMessage::AmountChanged(amount))),
        crate::ui::Release::Owed(Box::new(Message::Mask(MaskMessage::AmountReleased))),
    ))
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
    key_pressed_event(character, modifiers, false)
}

/// [`key_window_event`] as the keyboard repeats it while the key is held.
pub(super) fn key_repeat_event(
    character: &str,
    modifiers: iced::keyboard::Modifiers,
) -> iced::Event {
    key_pressed_event(character, modifiers, true)
}

fn key_pressed_event(
    character: &str,
    modifiers: iced::keyboard::Modifiers,
    repeat: bool,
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
        repeat,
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

/// Every painted voxel of the active body's active layer, and where it is:
/// [`hani_core::testing::painted_cells`].
pub(super) fn painted_cells(app: &Hani) -> Vec<(glam::IVec3, hani_core::paint::field::Rgba)> {
    let volume = app.doc.active_volume();
    hani_core::testing::painted_cells(volume, volume.paint())
}

/// [`painted_cells`] as bytes, for comparing: printed, it is a line.
pub(super) fn paint_bytes(app: &Hani) -> hani_core::testing::Bytes {
    let cells = painted_cells(app).into_iter();
    let bytes = cells.flat_map(|(cell, rgba)| {
        cell.to_array().into_iter().flat_map(i32::to_le_bytes).chain(rgba)
    });
    hani_core::testing::Bytes(bytes.collect())
}

/// The paint of every painted voxel of the active body, in order.
pub(super) fn painted(app: &Hani) -> Vec<hani_core::paint::field::Rgba> {
    painted_cells(app).into_iter().map(|(_, rgba)| rgba).collect()
}

/// How many voxels of the active body have any paint over them.
pub(super) fn covered_voxels(app: &Hani) -> usize {
    painted(app).iter().filter(|rgba| rgba[3] != 0).count()
}

/// How much paint is on the active body: how covered each voxel is, out of
/// 255, summed.
pub(super) fn coverage(app: &Hani) -> u64 {
    painted(app).iter().map(|rgba| u64::from(rgba[3])).sum()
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

// --- a test's own folder -------------------------------------------------

/// A folder of one test's own, removed when the test is done, passed or
/// failed: the one maker of a test's folder, the engine's (issue 528).
pub(super) use hani_core::testing::Scratch;

/// The folders of an application started over a [`Scratch`].
pub(super) trait PlacesIn {
    fn places(&self) -> crate::paths::Places;
}

impl PlacesIn for Scratch {
    fn places(&self) -> crate::paths::Places {
        crate::paths::Places::under(self)
    }
}

/// Build what a finished import delivers, with a chosen guess about which
/// way the mesh's own up pointed.
pub(super) fn imported_with(
    resting_up: Option<hani_core::Facing>,
) -> crate::app::document_io::Imported {
    let mut volume = hani_core::Volume::new(0.5);
    volume.seed_sphere(Vec3::new(0.0, 20.0, 0.0), 6.0);
    volume.mark_everything_dirty();
    crate::app::document_io::Imported {
        volume,
        report: hani_core::voxelise::VoxeliseReport::default(),
        source: std::path::PathBuf::from("nightwing.obj"),
        elapsed_ms: 0.0,
        resting_up,
    }
}

/// Give `app` an update that is downloaded, to put in place in `folder`, and
/// a new build that starts, which is none: no test starts a process.
pub(super) fn with_an_update(app: &mut Hani, folder: &Scratch) {
    let staged = folder.join("staged");
    std::fs::write(&staged, b"the new build").expect("the staged file");
    app.downloaded_update = Some(staged);
    app.offer = Some(crate::update::Offer {
        build: 2,
        version: None,
        running: 1,
        known_bad: false,
        requires_reinstall: false,
        payload: None,
        seq: 2,
        key_epoch: 1,
    });
    app.exe = Some(crate::update::apply::Target {
        path: folder.join("hanisculpt"),
        directory: folder.join(""),
    });
    app.restart.start = Box::new(|_| Ok(()));
}

/// Whether this session's own crash net is on disk: not one a previous
/// session left, which `Hani::offers_a_net` asks.
pub(super) fn wrote_a_net(app: &Hani) -> bool {
    app.net.written().is_some_and(std::path::Path::is_file)
}

/// `typed` in the field of a number that is `over`, and not entered.
pub(super) fn typed_in(field: impl Into<crate::ui::Field>, typed: &str, over: f32) -> Message {
    Message::Field(FieldMessage::Edited(
        field.into(),
        crate::ui::Draft { typed: typed.to_string(), over },
    ))
}

/// What the tips `draw` makes say, in the order made.
pub(super) fn tips_of<T>(draw: impl FnOnce() -> T) -> Vec<String> {
    crate::ui::DRAWN_TIPS.with(|tips| tips.borrow_mut().clear());
    drop(draw());
    crate::ui::DRAWN_TIPS.with(|tips| tips.take())
}
