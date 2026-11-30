// SPDX-License-Identifier: AGPL-3.0-only

//! The application's own timer: one `()` when the next thing kept for later
//! is due (`app/redraw.rs`, `Hani::next_due`).
//!
//! iced's `time::every` is not there under the `thread-pool` feature this
//! is built with, so on the desktop the timer is a thread of the
//! application's, one for the window's life, fed each deadline as it
//! changes. Its subscription stays in place whether frames are asked for or
//! not, so that nothing about it is made again while the pointer moves.
//! The first form of it, a thread a deadline, made a thread after every
//! batch of messages, since the subscription went while frames were asked
//! for and came back after (the review of pull request 259: ten pointer
//! moves with unsaved work, one deadline, ten threads).
//!
//! In a browser there are no threads: the deadline is the subscription's
//! identity, and a timeout of the page's sleeps until it.

use std::sync::{Arc, Mutex};

use iced::Subscription;
use web_time::Instant;

/// The deadline, shared with the thread that waits for it.
#[derive(Debug, Default)]
pub(super) struct Clock {
    state: Mutex<State>,
    #[cfg(not(target_arch = "wasm32"))]
    changed: std::sync::Condvar,
    /// Threads started, for the test that holds it to one.
    #[cfg(test)]
    started: std::sync::atomic::AtomicUsize,
}

#[derive(Debug, Default)]
struct State {
    due: Option<Instant>,
    /// The deadline last rung, which is not set again: what came due and was
    /// not cleared by being done would otherwise ring for ever.
    rung: Option<Instant>,
    #[cfg(not(target_arch = "wasm32"))]
    ring: Option<iced::futures::channel::mpsc::Sender<()>>,
    #[cfg(not(target_arch = "wasm32"))]
    running: bool,
}

impl Clock {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Ring at `due`, or not at all. A deadline the same as the one in hand
    /// changes nothing.
    pub(super) fn set(&self, due: Option<Instant>) {
        let mut state = self.state();
        let due = due.filter(|due| Some(*due) != state.rung);
        if state.due != due {
            state.due = due;
            #[cfg(not(target_arch = "wasm32"))]
            self.changed.notify_all();
        }
    }

    /// How many threads have been started for this clock.
    #[cfg(test)]
    pub(super) fn threads_started(&self) -> usize {
        self.started.load(std::sync::atomic::Ordering::Relaxed)
    }
}

/// A clock as a subscription knows it: by which clock it is.
#[cfg(not(target_arch = "wasm32"))]
struct Key(Arc<Clock>);

#[cfg(not(target_arch = "wasm32"))]
impl std::hash::Hash for Key {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        (Arc::as_ptr(&self.0) as usize).hash(state);
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Key {
    /// Where the clock rings, the thread that rings it started if it is not.
    fn listen(&self) -> iced::futures::channel::mpsc::Receiver<()> {
        let (sender, receiver) = iced::futures::channel::mpsc::channel(1);
        let mut state = self.0.state();
        state.ring = Some(sender);
        // A new listener is owed what rang into the one before it, which may
        // not have been read: a ring is the listener's, not the clock's.
        // The window makes its listener once; a test makes one a question
        // (the review of pull request 259 found a test that, having rung
        // into a listener it dropped, waited for ever on the next).
        if let Some(rung) = state.rung.take() {
            state.due = Some(state.due.map_or(rung, |due| due.min(rung)));
        }
        self.0.changed.notify_all();
        if !state.running {
            state.running = true;
            #[cfg(test)]
            self.0.started.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let clock = Arc::downgrade(&self.0);
            let started = std::thread::Builder::new()
                .name("hani-timer".to_string())
                .spawn(move || wait(&clock));
            if let Err(why) = started {
                state.running = false;
                log::warn!("no timer could be started, so what is due waits for a frame: {why}");
            }
        }
        receiver
    }
}

/// The thread: wait for the deadline, ring, and wait for the next. It ends
/// within a second of the application going.
#[cfg(not(target_arch = "wasm32"))]
fn wait(clock: &std::sync::Weak<Clock>) {
    const AT_MOST: std::time::Duration = std::time::Duration::from_secs(1);
    loop {
        let Some(clock) = clock.upgrade() else {
            return;
        };
        let mut state = clock.state();
        let now = Instant::now();
        match state.due {
            Some(due) if due <= now => {
                // Rung only if it reached a listener: one gone, or not yet
                // there, keeps the deadline owed until one is.
                let delivered = match state.ring.as_mut().map(|ring| ring.try_send(())) {
                    Some(Ok(())) => true,
                    // One unread already: this is the same news.
                    Some(Err(refused)) if refused.is_full() => true,
                    Some(Err(_)) => {
                        state.ring = None;
                        false
                    }
                    None => false,
                };
                if delivered {
                    state.due = None;
                    state.rung = Some(due);
                } else {
                    drop(
                        clock
                            .changed
                            .wait_timeout(state, AT_MOST)
                            .unwrap_or_else(std::sync::PoisonError::into_inner),
                    );
                }
            }
            due => {
                let wait = due.map_or(AT_MOST, |due| (due - now).min(AT_MOST));
                drop(
                    clock
                        .changed
                        .wait_timeout(state, wait)
                        .unwrap_or_else(std::sync::PoisonError::into_inner),
                );
            }
        }
    }
}

/// One `()` each time `clock` comes due.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn rings(clock: &Arc<Clock>) -> Subscription<()> {
    Subscription::run_with(Key(Arc::clone(clock)), Key::listen)
}

/// One `()` when `clock` comes due: a timeout of the page's, the deadline
/// the subscription's identity. Sleeps first: iced's `time::every` in a
/// browser ticks at once, and a subscription made again after every
/// message ticked at the display's rate (the review of pull request 259).
#[cfg(target_arch = "wasm32")]
pub(super) fn rings(clock: &Arc<Clock>) -> Subscription<()> {
    let Some(due) = clock.state().due else {
        return Subscription::none();
    };
    let millis = due.saturating_duration_since(epoch()).as_millis() as u64;
    Subscription::run_with(millis, |millis| {
        let due = epoch() + std::time::Duration::from_millis(*millis);
        iced::futures::stream::once(sleep_until(due))
    })
}

/// A fixed instant the browser's deadlines are counted from, so that one
/// can be an identity.
#[cfg(target_arch = "wasm32")]
fn epoch() -> Instant {
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

/// Wait in a browser until `due`, by the page's `setTimeout`, cleared if
/// the wait is let go of first (its deadline dropped or changed).
#[cfg(target_arch = "wasm32")]
async fn sleep_until(due: Instant) {
    use wasm_bindgen::JsCast;
    let millis = due.saturating_duration_since(Instant::now()).as_millis().min(i32::MAX as u128);
    let mut id = None;
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        let global = js_sys::global();
        if let Ok(timeout) = js_sys::Reflect::get(&global, &"setTimeout".into()) {
            let timeout: js_sys::Function = timeout.unchecked_into();
            id = timeout.call2(&global, &resolve, &(millis as i32).into()).ok();
        }
    });
    let _cleared_on_drop = Timeout(id);
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

/// A page's timeout, cleared when this is dropped.
#[cfg(target_arch = "wasm32")]
struct Timeout(Option<wasm_bindgen::JsValue>);

#[cfg(target_arch = "wasm32")]
impl Drop for Timeout {
    fn drop(&mut self) {
        use wasm_bindgen::JsCast;
        let Some(id) = self.0.take() else {
            return;
        };
        let global = js_sys::global();
        if let Ok(clear) = js_sys::Reflect::get(&global, &"clearTimeout".into()) {
            let clear: js_sys::Function = clear.unchecked_into();
            let _ = clear.call1(&global, &id);
        }
    }
}
