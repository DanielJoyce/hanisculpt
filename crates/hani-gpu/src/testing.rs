// SPDX-License-Identifier: AGPL-3.0-only

//! A graphics device for a test, one at a time in a process.
//!
//! Every test that draws asks for its device here, in this crate and, behind
//! the `test-support` feature, in the application. Nothing else in a test
//! makes a `wgpu::Instance`: `clippy.toml` at the root refuses it, and names
//! this module.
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
//! **What a turn does not cover:** what a driver does when a test's thread
//! ends, which is after the turn is given back.
//!
//! **What it costs.** The tests that draw run one after another within a
//! binary. `tests/offscreen.rs` has done so since 2026-11-28, when its 36
//! tests took 35 to 39 s with its lock against 13 s without (three runs
//! each, on a four-core container). The application's ten viewport tests
//! take 2.8 s for 0.8 s at four threads on the CI runner, and its tests
//! outside `app::` 4.7 s for 3.1 s (the mean of the clean runs of the loop
//! above).

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Held by whichever test is talking to the graphics loader.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A test's turn at the graphics loader. While it is held no other test of
/// this process makes an instance, asks for an adapter, or makes or drops
/// a device.
#[must_use = "the turn ends where this is dropped"]
pub struct Turn {
    _held: MutexGuard<'static, ()>,
}

/// Wait for a turn. A [`TestDevice`] has one already: this is for a test of
/// something that makes an instance itself (the About card's question of
/// which adapter there is).
///
/// One thread cannot have two: a second request waits on the first for ever.
pub fn turn() -> Turn {
    // A test that panicked with the turn poisons it; the next may still
    // have its own.
    Turn { _held: ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner) }
}

/// A device and its queue, and the turn they were made in.
///
/// The fields are private so that the device cannot be moved out and left
/// alive after the turn: declare what is made from it (a renderer, a
/// texture) after this, so that it is dropped first.
pub struct TestDevice {
    // In this order: fields are dropped as declared, so the device and the
    // queue go before the turn does.
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter: wgpu::AdapterInfo,
    _turn: Turn,
}

impl TestDevice {
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Which adapter the device is on.
    pub fn adapter(&self) -> &wgpu::AdapterInfo {
        &self.adapter
    }
}

/// A device, when its turn comes, or `None` when this machine has no
/// adapter or the adapter gives no device.
pub fn device() -> Option<TestDevice> {
    let turn = turn();
    // The one place a test's instance is made: see the head of this file.
    #[expect(clippy::disallowed_methods, reason = "this is the door clippy.toml sends tests to")]
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .ok()?;
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
    Some(TestDevice { device, queue, adapter: adapter.get_info(), _turn: turn })
}

/// A device, or `None` on a developer's machine that has no adapter, and a
/// failure on CI, where an adapter is always meant to be there.
///
/// A test with no adapter prints "skipping the ... test" and returns, and
/// CI catches a runner that has none by running this crate's tests with
/// `--nocapture` and failing on that phrase. `cargo test --workspace`
/// captures what a test prints, so there the test would report `ok` having
/// asserted nothing: hence the check here as well, which holds however the
/// tests are run. `CI` is set to `true` by GitHub Actions for every step.
pub fn device_or_skip(what: &str) -> Option<TestDevice> {
    if let Some(device) = device() {
        return Some(device);
    }
    eprintln!("no usable wgpu adapter, skipping the {what} test");
    assert!(
        std::env::var_os("CI").is_none(),
        "no usable wgpu adapter on CI, so the {what} test asserted nothing. The runner image \
         is meant to provide one (Mesa's lavapipe); if it no longer does, fix the image rather \
         than letting this pass."
    );
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether some test has the turn now.
    fn turn_is_taken() -> bool {
        matches!(ONE_AT_A_TIME.try_lock(), Err(std::sync::TryLockError::WouldBlock))
    }

    /// The rule the rest stands on: a test's device has the turn for as
    /// long as it lives, so no other test is in the loader meanwhile.
    ///
    /// One test and not two. Nothing else in this binary takes the turn but
    /// through a device, so with the turn taken out of [`device`] nobody
    /// has it here and this fails every time, not only when no other test
    /// happened to hold it.
    #[test]
    fn a_device_holds_the_turn_for_as_long_as_it_lives() {
        // A turn asked for by itself is a turn, and is given back.
        let mine = turn();
        assert!(turn_is_taken());
        drop(mine);

        let Some(gpu) = device_or_skip("one device at a time") else {
            return;
        };
        assert!(turn_is_taken(), "a test's device is alive and the turn is free");
        drop(gpu);
        // And it is given back: this would wait for ever otherwise.
        let _mine = turn();
    }
}
