// SPDX-License-Identifier: AGPL-3.0-only

//! Whether the graphics card still answers (issue 739).
//!
//! A driver that is reset, or updated under a running session, takes the
//! device away, and everything on it. `wgpu` (27.0.1) says so in one place,
//! the callback set here, inside the very call that found it out; every other
//! error of a lost device it swallows, or ends the process with. What is done
//! about it is `app/lost_card.rs`.
//!
//! Not in a browser, where nothing listens.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use iced::futures::channel::mpsc::{Receiver, Sender, channel};

/// The device drawn with is gone, and nobody has seen to it yet. One for the
/// process, as there is one window: the panic hook has nothing else to ask.
static LOST: AtomicBool = AtomicBool::new(false);

/// Where the window is told.
static WAKER: Mutex<Option<Sender<()>>> = Mutex::new(None);

/// Hear of `device` being lost.
pub fn watch(device: &wgpu::Device) {
    if cfg!(target_arch = "wasm32") {
        return;
    }
    device.set_device_lost_callback(|reason, why| {
        log::error!("the graphics device was lost ({reason:?}): {why}");
        say_so();
    });
}

fn say_so() {
    LOST.store(true, Ordering::Release);
    if let Some(waker) = WAKER.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        // Full is one unread already, and gone is a window that closed.
        let _ = waker.try_send(());
    }
}

/// Whether the device is gone and it has not been seen to.
pub fn is_lost() -> bool {
    LOST.load(Ordering::Acquire)
}

/// It is being seen to: another device comes, or the application ends.
pub fn seen_to() {
    LOST.store(false, Ordering::Release);
}

/// One `()` each time the device is lost.
pub fn losses() -> iced::Subscription<()> {
    iced::Subscription::run(listen)
}

fn listen() -> Receiver<()> {
    let (sender, receiver) = channel(1);
    *WAKER.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender);
    // One lost before there was anybody to tell.
    if is_lost() {
        say_so();
    }
    receiver
}

/// Lose the device on purpose, to see what the application does: in a debug
/// build with `HANI_LOSE_CARD` set, the first time a device has drawn forty
/// frames. `frame` loses it while that frame is drawn and `between` five
/// seconds later, for which the window has to be at rest. See `docs/DRIVING-THE-APP.md`.
#[cfg(debug_assertions)]
pub fn lose_on_purpose(device: &wgpu::Device) {
    use std::sync::atomic::AtomicU32;
    static FRAMES: AtomicU32 = AtomicU32::new(0);
    let Ok(when) = std::env::var("HANI_LOSE_CARD") else {
        return;
    };
    if FRAMES.fetch_add(1, Ordering::Relaxed) != 40 {
        return;
    }
    let device = device.clone();
    let lose = move || {
        device.destroy();
        // A device destroyed is said to be lost once it is next asked; one
        // truly lost, at once.
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
    };
    if when == "frame" {
        lose();
    } else {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(5));
            lose();
        });
    }
}

/// A device that has been lost, and is not seen to. No other test loses one
/// for as long as it is kept: it has the turn at the graphics loader.
#[cfg(test)]
pub fn lost_for_tests(what: &str) -> Option<hani_gpu::testing::TestDevice> {
    let test = hani_gpu::testing::device_or_skip(what)?;
    watch(test.device());
    test.device().destroy();
    let _ = test.device().poll(wgpu::PollType::wait_indefinitely());
    assert!(is_lost(), "the device went and nobody knows");
    Some(test)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::futures::StreamExt;

    /// A device that goes is heard of: the window is woken, one that listens
    /// only afterwards too, and it is lost until it is seen to.
    #[test]
    fn a_device_that_goes_is_heard_of() {
        let Some(test) = hani_gpu::testing::device_or_skip("a device that is lost") else {
            return;
        };
        let mut heard = listen();
        watch(test.device());
        assert!(!is_lost() && heard.try_recv().is_err(), "lost before it went");

        test.device().destroy();
        let _ = test.device().poll(wgpu::PollType::wait_indefinitely());
        assert!(is_lost(), "the device went and nobody knows");
        assert_eq!(pollster::block_on(heard.next()), Some(()), "the window was not woken");
        assert!(listen().try_recv().is_ok(), "one that listens late is not told");

        seen_to();
        assert!(!is_lost());
    }
}
