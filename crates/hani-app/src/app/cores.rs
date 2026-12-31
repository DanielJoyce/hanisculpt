// SPDX-License-Identifier: AGPL-3.0-only

//! How many worker threads the application's work is spread over, and a
//! way to measure how many this machine wants.
//!
//! Asked by the maintainer on 2026-11-26: "Are we using all our cores
//! effectively, is there a way to test how many cores we should use on a
//! given PC". Unless told otherwise the pool has one worker for every
//! thread the machine has, which is what the measurements on the build
//! machine favour (`docs/PERFORMANCE.md`): the window's own thread waits
//! while the pool works, so no core needs keeping for it. Where that is
//! not best (hyper-threads, small efficiency cores) *Measure*, in
//! Preferences, times a stroke's kind of work with each count
//! ([`hani_core::calibrate`]) and chooses the fewest threads within a
//! few parts in a hundred of the fastest. The choice is a setting
//! (`settings::WORKER_THREADS`), read once as the application starts, which
//! is when the pool is sized. Long work beside the window has a pool of its
//! own, of the same size ([`pool_beside_the_window`]).

use hani_core::calibrate::{self, Trial};
use iced::Task;
use iced::widget::{button, pick_list, row, text};
use iced::{Alignment, Element, Length};

use super::Hani;
use super::status::Status;
use crate::message::Message;
use crate::settings::{Setting, WORKER_THREADS};
use crate::theme;

/// How many threads the machine has.
pub(crate) fn available() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from)
}

/// Size the pool every core's work runs on to `threads`, the setting as it
/// was read: before the window opens and before anything asks the pool for
/// work. With none it is left as it comes, a worker a thread.
pub(crate) fn start_pool(threads: Option<usize>) {
    let Some(threads) = threads else {
        return;
    };
    if let Err(why) = rayon::ThreadPoolBuilder::new().num_threads(threads).build_global() {
        log::warn!("the worker threads were not set to {threads}: {why}");
    }
}

/// A pool for one long work beside the window (`app/long_work.rs`), of as many
/// threads as the window's own has: the setting as the application started
/// with it, so that one changed since is "from the next start" here too. Asked
/// on the window's thread.
///
/// A pool of its own because the window waits for its own pool: what a stroke
/// shares out there is queued behind whatever else is, and behind a resample
/// one message of a stroke took 2 s (`docs/PERFORMANCE.md`). The relief has
/// one for the same reason (`hani_core::paint::ball`).
///
/// Its threads are named as the work's own is, so that a panic on one is
/// reported as what it is (`crash.rs`).
pub(super) fn pool_beside_the_window() -> Result<rayon::ThreadPool, rayon::ThreadPoolBuildError> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(rayon::current_num_threads())
        .thread_name(|_| crate::crash::OUTLIVED.to_string())
        .build()
}

/// Drop `what` on a thread of its own: bodies are as long to let go of as they
/// are large, and nothing waits for it. Here, in a browser, or where there is
/// no thread to be had.
pub(super) fn drop_beside(what: impl Send + 'static) {
    if !super::in_browser::BROWSER {
        // One that could not be started has dropped it here.
        let _ = std::thread::Builder::new().name("letting go".to_string()).spawn(|| drop(what));
    }
}

/// One choice in the list: a count, or `None` for one a thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreadsChoice(pub Option<usize>);

impl std::fmt::Display for ThreadsChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            None => write!(f, "All ({})", available()),
            Some(threads) => write!(f, "{threads}"),
        }
    }
}

/// What the list offers for `threads`: all of them, then every count of the
/// setting's own range, which is what a count read or set is held to.
fn choices(threads: &Setting<Option<usize>>) -> Vec<ThreadsChoice> {
    std::iter::once(None).chain(threads.range().counts().map(Some)).map(ThreadsChoice).collect()
}

/// A measurement under way. The choice itself is the setting.
#[derive(Debug, Default)]
pub(super) struct CoresState {
    pub measuring: bool,
}

/// Time the workload with each count, off the window's thread.
async fn measured() -> Vec<Trial> {
    let (send, receive) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = send.send(calibrate::measure(&calibrate::counts(available())));
    });
    receive.await.unwrap_or_default()
}

/// The worker threads, in Preferences.
#[derive(Debug, Clone, PartialEq)]
pub enum CoresMessage {
    Chosen(crate::app::ThreadsChoice),
    /// Time the work with each count of threads.
    Measure,
    Measured(Vec<hani_core::calibrate::Trial>),
}

impl Hani {
    pub(super) fn cores_changed(&mut self, message: CoresMessage) -> Task<Message> {
        match message {
            CoresMessage::Chosen(choice) => {
                self.settings.set(&WORKER_THREADS, choice.0);
                self.say_threads_kept(None);
            }
            CoresMessage::Measure => {
                if self.cores.measuring {
                    return Task::none();
                }
                self.cores.measuring = true;
                self.status = Status::told("measuring the worker threads");
                return Task::perform(measured(), |trials| {
                    Message::Cores(CoresMessage::Measured(trials))
                });
            }
            CoresMessage::Measured(trials) => {
                self.cores.measuring = false;
                let Some(best) = calibrate::recommend(&trials) else {
                    self.status = Status::refused("the worker threads could not be measured");
                    return Task::none();
                };
                // Every thread is "All", so the setting follows the machine.
                self.settings.set(&WORKER_THREADS, (best < available()).then_some(best));
                let times: Vec<String> = trials
                    .iter()
                    .map(|trial| format!("{}: {:.0} ms", trial.threads, trial.millis))
                    .collect();
                self.say_threads_kept(Some(times.join(", ")));
            }
        }
        Task::none()
    }

    fn say_threads_kept(&mut self, measured: Option<String>) {
        // The number is for the next start, which has it only if it is kept.
        let threads = self.keep_settings().then(|| {
            let threads = self.settings.get(&WORKER_THREADS).unwrap_or_else(available);
            format!("{threads} worker threads from the next start")
        });
        let said: Vec<String> =
            measured.map(|times| format!("measured {times}")).into_iter().chain(threads).collect();
        self.status =
            if said.is_empty() { Status::default() } else { Status::told(said.join("; ")) };
    }

    /// The row in Preferences.
    pub(super) fn cores_row(&self) -> Element<'_, Message> {
        row![
            text("Worker threads").size(theme::LABEL_SIZE).color(theme::TEXT_DIM),
            pick_list(
                choices(&WORKER_THREADS),
                Some(ThreadsChoice(self.settings.get(&WORKER_THREADS))),
                |choice| { Message::Cores(CoresMessage::Chosen(choice)) }
            )
            .text_size(theme::LABEL_SIZE)
            .width(Length::Fill),
            crate::ui::tip(
                button(
                    text(if self.cores.measuring { "Measuring" } else { "Measure" })
                        .size(theme::LABEL_SIZE)
                )
                .padding(theme::PAD_CHOICE)
                .style(theme::tool_button)
                .on_press_maybe(
                    (!self.cores.measuring).then_some(Message::Cores(CoresMessage::Measure))
                ),
                "Time a stroke on each number of threads and choose the fastest",
            ),
        ]
        .spacing(theme::S2)
        .align_y(Alignment::Center)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(app: &mut Hani, message: Message) -> Task<Message> {
        app.update(message)
    }

    /// A count chosen is the setting; a measurement chooses the fewest
    /// threads near the fastest, or all of them when that is all; the
    /// row draws.
    #[test]
    fn the_worker_threads_are_chosen_and_measured() {
        let mut app = crate::app::test_support::app_of_its_own();
        let chosen = |app: &Hani| app.settings.get(&WORKER_THREADS);
        assert_eq!(chosen(&app), None, "a fresh folder");
        drop(update(&mut app, Message::Cores(CoresMessage::Chosen(ThreadsChoice(Some(1))))));
        assert_eq!(chosen(&app), Some(1));
        drop(update(&mut app, Message::Cores(CoresMessage::Measure)));
        assert!(app.cores.measuring);
        let trial = |threads, millis| Trial { threads, millis };
        let all = available();
        drop(update(
            &mut app,
            Message::Cores(CoresMessage::Measured(vec![
                trial(1, 100.0),
                trial(all, 100.0 / all as f32),
            ])),
        ));
        assert!(!app.cores.measuring);
        // Every thread was fastest: "All", which follows the machine.
        assert_eq!(chosen(&app), None);
        drop(update(
            &mut app,
            Message::Cores(CoresMessage::Measured(vec![trial(1, 50.0), trial(all.max(2), 60.0)])),
        ));
        assert_eq!(chosen(&app), if all > 1 { Some(1) } else { None });
        // And it is what the next start is given.
        let places = app.places.clone();
        drop(app);
        let app = crate::app::test_support::app_over(places);
        assert_eq!(chosen(&app), if all > 1 { Some(1) } else { None });
        drop(app.cores_row());
        assert_eq!(ThreadsChoice(Some(3)).to_string(), "3");
    }

    /// The list offers the counts of the setting's range and no others, so
    /// a count chosen from it is kept as it was chosen. The range is the
    /// row's, whatever the machine has: asked of a row with a range of
    /// three and of one with five, neither of which need be this machine's.
    #[test]
    fn the_choices_are_the_counts_of_the_settings_range() {
        use crate::settings::Most;
        for most in [Most { least: 1, most: || 3 }, Most { least: 1, most: || 5 }] {
            let row = WORKER_THREADS.ranged(most);
            let offered: Vec<Option<usize>> =
                choices(&row).into_iter().map(|choice| choice.0).collect();
            let counts: Vec<Option<usize>> =
                std::iter::once(None).chain(most.counts().map(Some)).collect();
            assert_eq!(offered, counts);
            assert_eq!(offered.len(), most.counts().count() + 1);
        }
        // And of the row itself: every count offered is held as itself, and
        // one more than the last is not.
        let offered = choices(&WORKER_THREADS);
        let counts: Vec<usize> = offered.iter().filter_map(|choice| choice.0).collect();
        assert_eq!(offered.first(), Some(&ThreadsChoice(None)));
        assert_eq!(counts, WORKER_THREADS.range().counts().collect::<Vec<_>>());
        let mut settings = crate::settings::Settings::over(std::rc::Rc::new(
            crate::settings::backend::Memory::default(),
        ));
        for count in &counts {
            settings.set(&WORKER_THREADS, Some(*count));
            assert_eq!(settings.get(&WORKER_THREADS), Some(*count));
        }
        let beyond = counts.last().expect("a machine has a thread") + 1;
        settings.set(&WORKER_THREADS, Some(beyond));
        assert_eq!(settings.get(&WORKER_THREADS), Some(beyond - 1));
    }
}
