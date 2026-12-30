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
    /// The deadline the application last asked for, before `rung` is taken
    /// from it: whether it still waits for the one rung.
    #[cfg(not(target_arch = "wasm32"))]
    asked: Option<Instant>,
    #[cfg(not(target_arch = "wasm32"))]
    ring: Option<iced::futures::channel::mpsc::Sender<()>>,
    #[cfg(not(target_arch = "wasm32"))]
    running: bool,
}

impl Clock {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The deadline the clock will ring at, for the tests of what sets it.
    #[cfg(test)]
    pub(super) fn due(&self) -> Option<Instant> {
        self.state().due
    }

    /// Ring at `due`, or not at all. A deadline the same as the one in hand
    /// changes nothing.
    pub(super) fn set(&self, due: Option<Instant>) {
        let mut state = self.state();
        #[cfg(not(target_arch = "wasm32"))]
        {
            state.asked = due;
        }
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
        // A new listener is owed what rang into the one before it while the
        // application still asks for that deadline: the ring may have gone
        // with a listener dropped, read or not, and the application has not
        // heard it. The window makes its listener once; a test makes one a
        // question (the review of pull request 259 found a test that, having
        // rung into a listener it dropped, waited for ever on the next).
        // Once the application asks for another deadline it has heard, and
        // moved on: ringing the old one again would wake it before the new
        // one is due (issue 288). What decides is what is asked when the
        // listener is made: one made while another deadline is asked for is
        // not owed the ring lost, and if the old deadline is asked for again
        // after that, it is not rung, for `set` takes it as rung. A source can
        // go back to an `Instant` it has left (the autosave's and the
        // thumbnails' are nothing for a while and may come back the same), but
        // the window makes its listener once, so only a test can meet that.
        if let Some(rung) = state.rung
            && state.asked == Some(rung)
        {
            state.rung = None;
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

/// The rule of [`Key::listen`], each order of events forced: what the clock's
/// thread does is waited for, and nothing sleeps.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::time::Duration;

    use iced::futures::channel::mpsc::Receiver;

    use super::*;

    /// How long the clock's thread may take to ring a deadline already
    /// past: a bound on liveness only.
    const LIVENESS: Duration = Duration::from_secs(10);

    /// Whether `listener` hears a ring within [`LIVENESS`].
    fn rung_within(listener: &mut Receiver<()>) -> bool {
        let until = std::time::Instant::now() + LIVENESS;
        while std::time::Instant::now() < until {
            if listener.try_recv().is_ok() {
                return true;
            }
            std::thread::yield_now();
        }
        false
    }

    /// Wait for the clock's thread to ring `due` into its listener, which is
    /// not read.
    fn rung_unread(clock: &Clock, due: Instant) {
        let until = std::time::Instant::now() + LIVENESS;
        while clock.state().rung != Some(due) {
            assert!(std::time::Instant::now() < until, "the clock never rang");
            std::thread::yield_now();
        }
    }

    /// Issue 288. A ring heard is not owed to the next listener once the
    /// application asks for another deadline. Before, a new listener was
    /// owed the deadline last rung whatever was asked, and rang with it at
    /// once: the test of the lit rows, whose questions each make a listener,
    /// was woken for the second row by the first row's time, now and then.
    #[test]
    fn a_ring_heard_is_not_rung_again_into_the_next_listener() {
        let clock = Arc::new(Clock::default());
        let key = Key(Arc::clone(&clock));
        let first = hani_core::testing::ago(Duration::from_secs(1));
        clock.set(Some(first));
        let mut listener = key.listen();
        assert!(rung_within(&mut listener), "the clock never rang");
        // Heard and done: the application asks for its next deadline, an
        // hour off, and a new listener is made.
        let next = Instant::now() + Duration::from_secs(3600);
        clock.set(Some(next));
        drop(listener);
        let mut listener = key.listen();
        assert_eq!(clock.state().due, Some(next), "the deadline heard is due again");
        assert!(listener.try_recv().is_err(), "the new listener was rung");
    }

    /// A deadline a little ahead is not rung before it comes: an early ring
    /// was what issue 288 saw. How late a ring may come is not held here,
    /// past the bound on liveness, nor anywhere: that would be a test by the
    /// wall clock, which load breaks.
    #[test]
    fn a_deadline_ahead_is_never_rung_early() {
        let mut ahead = Duration::from_millis(50);
        loop {
            let clock = Arc::new(Clock::default());
            let key = Key(Arc::clone(&clock));
            let due = Instant::now() + ahead;
            clock.set(Some(due));
            let mut listener = key.listen();
            // Held up past the deadline, the test would hear nothing early: it
            // asks again, further ahead (issue 308).
            if Instant::now() >= due {
                ahead *= 2;
                continue;
            }
            assert!(rung_within(&mut listener), "the clock never rang");
            let heard = Instant::now();
            assert!(heard >= due, "rung {:?} early", due - heard);
            return;
        }
    }

    /// The review of pull request 259. A ring that went into a listener
    /// since dropped, whether it was read there or not, is owed to the next
    /// while the application still asks for that deadline: it has not heard
    /// it.
    #[test]
    fn a_ring_lost_with_a_listener_is_owed_to_the_next() {
        for read in [true, false] {
            let clock = Arc::new(Clock::default());
            let key = Key(Arc::clone(&clock));
            let due = hani_core::testing::ago(Duration::from_secs(1));
            clock.set(Some(due));
            let mut question = key.listen();
            if read {
                assert!(rung_within(&mut question), "the clock never rang");
            } else {
                rung_unread(&clock, due);
            }
            drop(question);
            clock.set(Some(due));
            let mut listener = key.listen();
            assert!(
                rung_within(&mut listener),
                "a ring lost with a listener (read there: {read}) was not owed to the next"
            );
        }
    }
}
