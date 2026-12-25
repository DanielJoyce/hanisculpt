// SPDX-License-Identifier: AGPL-3.0-only

//! A graphics device for a test, one at a time in a process.
//!
//! Every test that draws asks for its device here, in this crate and, behind
//! the `test-support` feature, in the application. Nothing else in a test
//! makes a `wgpu::Instance`: `clippy.toml` at the root refuses the type
//! wherever it is written, `Instance::default()` included, and names this
//! module. The one function of wgpu 27 that returns an instance with the
//! type unwritten, `wgpu::util::new_instance_with_webgpu_detection`, is
//! refused by name.
//!
//! **Why one at a time** (issue 493). A test run has a thread a test, and
//! each test that draws used to make an instance, an adapter and a device of
//! its own, with nothing between them. The Vulkan loader keeps one list of
//! every instance in the process, and before its version 1.4.345 it read
//! that list under one lock and changed it under another:
//!
//! - `vkEnumeratePhysicalDevices`, which `request_adapter` calls, unloads
//!   every driver that found no device (`unload_drivers_without_physical_devices`):
//!   it frees the driver's record, closes its library, and only then takes
//!   the record out of its instance's list, all under `loader_lock`.
//! - `loader_get_icd_and_device`, which the loader calls to find the driver
//!   behind a device handle, walks every instance's list of drivers, and
//!   each driver's list of devices, under `loader_global_instance_list_lock`.
//!   Naming an object (`vkSetDebugUtilsObjectNameEXT`) goes through it, and
//!   in a debug build wgpu names every buffer, view, bind group and pipeline
//!   that has a label.
//!
//! So a test that was building its renderer read a record that another
//! test's `request_adapter` had just freed. On the CI runner, which has
//! every Mesa driver installed and a device for one of them, the viewport's
//! ten tests alone ended in SIGSEGV 43 times of 300 at four threads and not
//! once of 300 at one (measured by a loop on the runner, loader 1.4.341).
//! The five core dumps read all had the faulting thread in the loader below
//! `wgpu_hal::vulkan::DeviceShared::set_object_name`, and four had another
//! test's thread closing a driver's library inside
//! `vkEnumeratePhysicalDevices`; a sixth, of this crate's mesh pool tests
//! and read with the loader's symbols, has both functions by name. The
//! loader's 1.4.345 walks the list under `loader_lock`; a machine with that
//! loader never showed it (440 runs). With the turn, the same loop on the
//! runner: not once of 600 for the viewport's tests, at two threads and at
//! four, where 46 of 600 had ended so without it.
//!
//! Making a device and destroying one change the same lists, so one
//! instance shared among the tests would leave part of that.
//!
//! **And a second fault, with a loader that has that mend** (issue 247, on
//! 1.4.350 with NVIDIA's driver). Making an instance begins with
//! `vkEnumerateInstanceExtensionProperties`, in which the loader scans the
//! drivers twice (`loader_icd_scan`: it opens each one's library and asks
//! it its version), once under a lock and once under none. So two tests
//! that began at the same moment were in one driver's start together:
//! three core dumps read all had one thread under one of the two scans,
//! inside the driver's `vk_icdNegotiateLoaderICDInterfaceVersion` and
//! opening its display, and the faulting thread under the other scan,
//! having jumped to a null pointer. The mesh pool's seven
//! tests ended so 26 times of 100 at four threads, and not once of 400 with
//! the turn (a loop of the test binary on that machine, load 4 to 16).
//!
//! With a turn, held from before the instance is made until after the
//! device and its instance are gone, a test's calls into the loader have
//! the process to themselves, on any loader and any driver.
//!
//! **What a turn does not cover.** What a driver does when a test's thread
//! ends, which is after the turn is given back. The first core dump of
//! issue 247 had, beside the thread that faulted making its instance,
//! another test's thread ending through the thread-local destructors of
//! NVIDIA's EGL library; that is still open there. And a clone:
//! `wgpu::Device` and `wgpu::Queue` are counted handles, and one cloned out
//! of a [`TestDevice`] and kept past it is destroyed outside any turn.
//! Nothing refuses that: a clone must not outlive its `TestDevice`.
//!
//! **What it costs.** The tests that draw run one after another within a
//! binary. `tests/offscreen.rs` has done so since 2026-11-28, when its 36
//! tests took 35 to 39 s with its lock against 13 s without (three runs
//! each, on a four-core container). The application's ten viewport tests
//! take 2.8 s for 0.8 s at four threads on the CI runner, and its tests
//! outside `app::` 4.7 s for 3.1 s (the mean of the clean runs of the loop
//! above).

use std::cell::Cell;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Held by whichever test is talking to the graphics loader.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

thread_local! {
    /// Whether this thread is the one that has the turn.
    static MINE: Cell<bool> = const { Cell::new(false) };
}

/// A test's turn at the graphics loader. While it is held no other test of
/// this process makes an instance, asks for an adapter, or makes or drops
/// a device.
#[must_use = "the turn ends where this is dropped"]
pub struct Turn {
    _held: MutexGuard<'static, ()>,
}

impl Drop for Turn {
    fn drop(&mut self) {
        // The lock is let go after this, where the field is dropped.
        MINE.set(false);
    }
}

/// Wait for a turn. A [`TestDevice`] has one already: this is for a test of
/// something that makes an instance itself (the About card's question of
/// which adapter there is).
///
/// # Panics
///
/// When this thread has the turn already: it would wait on itself for ever.
pub fn turn() -> Turn {
    assert!(
        !MINE.get(),
        "this thread has its turn at the graphics loader already (a `TestDevice`, or a \
         `testing::turn()`, that is still alive), and a second would wait on the first for ever"
    );
    // A test that panicked with the turn poisons it; the next may still
    // have its own.
    let held = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    MINE.set(true);
    Turn { _held: held }
}

/// What a test made in its turn, and the turn.
struct InTurn<T> {
    // In this order: fields are dropped as declared, so what was made is
    // gone before the turn is given back. The test
    // `what_was_made_in_a_turn_is_dropped_before_the_turn_is_given_back`
    // fails with the two the other way round.
    made: T,
    _turn: Turn,
}

impl<T> InTurn<T> {
    /// Take a turn, and then make. `make` is handed the turn, which is what
    /// [`instance`] asks to see, so nothing it does reaches the loader
    /// before the turn is held; and what it leaves behind when it returns
    /// (the instance, the adapter) is dropped inside the turn as well.
    fn new(make: impl FnOnce(&Turn) -> Option<T>) -> Option<Self> {
        let turn = turn();
        let made = make(&turn)?;
        Some(Self { made, _turn: turn })
    }
}

/// The one place a test's instance is made: see the head of this file. It
/// asks to see a turn, so that the compiler, and not the order of two
/// lines, keeps the making inside one.
///
/// On Windows without the system's own debug layer, which wgpu's defaults
/// turn on in a debug build. Turned on while a device of the process is
/// alive, it takes that device away, and Direct3D 12 has one device an
/// adapter in a process, so none can be made after. The application's
/// tests keep such a device alive: the one iced lays screens out with
/// (`app/pressing.rs`), which has the layer off (issue 779). wgpu's own
/// validation is not the layer's and stays on.
#[expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "this is the door clippy.toml sends tests to"
)]
fn instance(_turn: &Turn) -> wgpu::Instance {
    let mut asked = wgpu::InstanceDescriptor::default();
    if cfg!(windows) {
        asked.flags.remove(wgpu::InstanceFlags::VALIDATION);
    }
    wgpu::Instance::new(&asked)
}

/// What [`device`] makes.
struct Made {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter: wgpu::AdapterInfo,
}

/// A device and its queue, and the turn they were made in, which is given
/// back after they are dropped.
///
/// The turn lasts as long as this does and no longer. So declare what is
/// made from the device (a renderer, a texture) after this, to be dropped
/// first. And a clone of the device or of the queue must not outlive this:
/// both are counted handles, the device is destroyed where the last one is
/// dropped, and past this that is outside the turn. Nothing checks either.
pub struct TestDevice(InTurn<Made>);

impl TestDevice {
    pub fn device(&self) -> &wgpu::Device {
        &self.0.made.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.0.made.queue
    }

    /// Which adapter the device is on.
    pub fn adapter(&self) -> &wgpu::AdapterInfo {
        &self.0.made.adapter
    }
}

/// A device, when its turn comes, or `None` when this machine has no
/// adapter or the adapter gives no device, and then what refused it is
/// printed.
#[expect(
    clippy::print_stderr,
    reason = "why there is no device is said beside the skip, or the failure, it leads to"
)]
pub fn device() -> Option<TestDevice> {
    InTurn::new(|turn| {
        let instance = instance(turn);
        let asked = wgpu::RequestAdapterOptions::default();
        let adapter = pollster::block_on(instance.request_adapter(&asked))
            .inspect_err(|why| eprintln!("no adapter: {why}"))
            .ok()?;
        let info = adapter.get_info();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .inspect_err(|why| eprintln!("no device from {info:?}: {why}"))
                .ok()?;
        Some(Made { device, queue, adapter: info })
    })
    .map(TestDevice)
}

// PROBE, taken out before this goes in (issue 779).
#[allow(clippy::disallowed_methods, clippy::disallowed_types, clippy::print_stderr)]
pub fn probe(when: &str, flags: wgpu::InstanceFlags) {
    let _turn = turn();
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor { flags, ..Default::default() });
    for adapter in instance.enumerate_adapters(wgpu::Backends::all()) {
        eprintln!("PROBE {when} {flags:?}: there is {:?}", adapter.get_info());
    }
    match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) {
        Err(why) => eprintln!("PROBE {when} {flags:?}: no adapter: {why:?}"),
        Ok(adapter) => {
            let device =
                pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()));
            eprintln!(
                "PROBE {when} {flags:?}: {} gives {:?}",
                adapter.get_info().name,
                device.map(|_| "a device")
            );
        }
    }
}

/// A device, or `None` on a machine that has no adapter, where the test
/// returns: see [`no_adapter`] for when it fails instead.
pub fn device_or_skip(what: &str) -> Option<TestDevice> {
    let device = device();
    if device.is_none() {
        no_adapter(what);
    }
    device
}

/// The environment variable that says a graphics adapter is required here.
/// CI and `scripts/gate.sh` set it to `1` for every test they run.
pub const REQUIRE_ADAPTER: &str = "HANI_REQUIRE_ADAPTER";

/// What a test that needs an adapter does when it found none: the one rule
/// for every such test of the workspace (issue 483).
///
/// It says "skipping the {what} test" and returns, so that a person on a
/// machine with no adapter can still run the tests. Where [`REQUIRE_ADAPTER`]
/// is `1` it fails instead, with a sentence that says why: a test that
/// returns early passes having asserted nothing, and `cargo test` keeps back
/// what a passing test prints, so a skip there is a green tick nobody reads.
///
/// # Panics
///
/// Where [`REQUIRE_ADAPTER`] is `1`.
pub fn no_adapter(what: &str) {
    stand_down(what, required(std::env::var_os(REQUIRE_ADAPTER).as_deref()));
}

/// Whether the value of [`REQUIRE_ADAPTER`] asks for an adapter.
fn required(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|value| value == "1")
}

/// [`no_adapter`], with whether an adapter is required already read.
#[expect(
    clippy::print_stderr,
    reason = "the skip is said where a person running the tests reads it, and the gate reads it"
)]
fn stand_down(what: &str, required: bool) {
    assert!(
        !required,
        "no usable wgpu adapter, and {REQUIRE_ADAPTER}=1 says this machine has one, so the \
         {what} test would have asserted nothing. scripts/gate.sh and CI set the variable. \
         Install a Vulkan driver, such as Mesa's lavapipe, whose package the README names \
         under \"Checking it\"; on CI, mend the runner rather than unsetting the variable."
    );
    eprintln!("no usable wgpu adapter, skipping the {what} test");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether some test has the turn now, this one or another.
    fn turn_is_taken() -> bool {
        matches!(ONE_AT_A_TIME.try_lock(), Err(std::sync::TryLockError::WouldBlock))
    }

    /// Whether this test has it. The other tests of this binary take turns
    /// too, so "somebody has it" would pass by luck; this cannot.
    fn the_turn_is_mine() -> bool {
        MINE.get()
    }

    /// The rule the rest stands on: a test's device has the turn for as
    /// long as it lives, so no other test is in the loader meanwhile.
    #[test]
    fn a_device_holds_the_turn_for_as_long_as_it_lives() {
        // A turn asked for by itself is a turn, and is given back.
        let mine = turn();
        assert!(turn_is_taken(), "a turn that locks nothing");
        assert!(the_turn_is_mine());
        drop(mine);
        assert!(!the_turn_is_mine());

        let Some(gpu) = device_or_skip("one device at a time") else {
            return;
        };
        assert!(the_turn_is_mine(), "a test's device is alive and the test has no turn");
        drop(gpu);
        assert!(!the_turn_is_mine(), "the device is gone and its turn is still held");
    }

    /// The far end of the same rule: the turn is given back after what was
    /// made in it is dropped, not before. With a device that is where the
    /// device and its instance are destroyed, which changes the loader's
    /// lists as making them does (the head of this file).
    ///
    /// Asked of a probe in a device's place, so that it is asked on a
    /// machine that has no adapter too: a [`TestDevice`] is this holder
    /// round a device, and has no order of its own to keep.
    #[test]
    fn what_was_made_in_a_turn_is_dropped_before_the_turn_is_given_back() {
        /// Notes, when it is dropped, whether the turn was still held.
        struct Probe<'a>(&'a Cell<Option<bool>>);
        impl Drop for Probe<'_> {
            fn drop(&mut self) {
                self.0.set(Some(the_turn_is_mine()));
            }
        }

        let in_the_turn = Cell::new(None);
        let held = InTurn::new(|_turn| Some(Probe(&in_the_turn))).expect("a probe is always made");
        assert_eq!(in_the_turn.get(), None, "the probe was dropped while it was held");
        drop(held);
        assert_eq!(
            in_the_turn.get(),
            Some(true),
            "the turn was given back before what was made in it was dropped"
        );
    }

    /// A second turn on the thread that has one would wait on the first for
    /// ever, which in a test run is a hang with nothing to read. It is
    /// refused in words instead.
    #[test]
    #[should_panic(expected = "has its turn at the graphics loader already")]
    fn a_second_turn_on_the_same_thread_is_refused() {
        let _first = turn();
        let _second = turn();
    }

    /// Issue 483: where an adapter is required, a test that found none
    /// fails, saying why, in place of passing having asserted nothing.
    #[test]
    #[should_panic(expected = "HANI_REQUIRE_ADAPTER=1 says this machine has one, so the \
                               mesh pool test would have asserted nothing")]
    fn where_an_adapter_is_required_a_test_without_one_fails() {
        stand_down("mesh pool", true);
    }

    /// And where none is required it returns, so that the tests still run
    /// on a machine with no adapter. Only `1` asks, as `HANI_TEST_UINPUT`.
    #[test]
    fn where_none_is_required_a_test_without_one_returns() {
        stand_down("mesh pool", false);
        assert!(required(Some(std::ffi::OsStr::new("1"))));
        for value in [None, Some(""), Some("0"), Some("true")] {
            assert!(!required(value.map(std::ffi::OsStr::new)), "{value:?} asked for an adapter");
        }
    }
}
