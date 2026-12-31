// SPDX-License-Identifier: AGPL-3.0-only

//! The restart into an update, in the order it is done (issues 568, 569).
//!
//! 1. **Install is pressed.** Work in no file is asked about, by the prompt a
//!    close asks ([`Hani::guard`]). *Cancel* ends it with nothing done.
//! 2. **The file is put in place**, on a thread of its own, while the window
//!    goes on working and the document can still be changed
//!    ([`put_in_place`]): the updater's lock is taken, what may be replaced is
//!    looked at, the old file is hashed, the new one is swapped in, the log
//!    says so, the floor is raised, the marker for the rollback is written,
//!    and the lock is let go. A refusal leaves the old build as it was, and
//!    the document with it.
//! 3. **The window hears of it** ([`Hani::update_installed`]), once any save
//!    under way is answered. What was done since step 1 is asked about, by
//!    the same prompt. *Cancel* stays in the old build with nothing lost: the
//!    next start uses the new file, and Install, pressed again, comes back to
//!    this step and installs nothing. Where another question is up already,
//!    that one stands, and the restart waits for the next press.
//! 4. **What a close owes is paid** ([`Hani::start_the_new_build`]). With work
//!    in no file, let go at a prompt, this session's crash net is left for the
//!    next start to offer, and one still being written is waited for; with
//!    none, the net is taken away. The document to open again goes into the
//!    marker. Then the claim on the net's name is let go: the new build
//!    offers no net that another copy has claimed (`app/net.rs`), and it looks
//!    as it starts, while this window may still be there.
//! 5. **The new build is started**, in the same update as step 4, so that
//!    nothing can be done in this window that the net does not know of. It is
//!    tried for up to two seconds, and the window stands still for as long.
//!    Started, the window closes, and nothing starts, installs or goes back
//!    in what is left of it ([`Install::Leaving`]). Not started, the window
//!    stays, the net's name is claimed again, and the failure is said, with
//!    where the autosave writes if a copy has come to that name.
//!
//! A new build is started once. It writes in the marker that it was
//! launched, and takes that away when it has drawn a frame; a second one
//! started before then reads there that a launch died, and puts the old build
//! back (`Hani::new`).
//!
//! **Going back to the build before** takes a build in place out again
//! ([`Hani::go_back`]).
//!
//! **The window closed during step 2** closes, and does no more than that: the
//! new build is not started ([`Hani::leave`]). The install goes on, and the
//! process ends once it is over ([`wait_for_an_install`]), so the new build is
//! there at the next start, and no file is left half put in place.

use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::let_go::LetGoFor;
use super::*;
use crate::sha256::Hash;
use crate::update::apply::{self, Pending, Refused, Target};
use crate::update::journal::{self, Step};

/// Starts the build at a path.
type Start = Box<dyn FnMut(&Path) -> Result<(), Refused>>;

/// How far a restart into an update has come, and what starts the new build.
pub(super) struct Restart {
    pub(super) install: Install,
    /// [`starts_a_process`] in the application, set by [`Hani::new`] beside
    /// the executable it starts. It refuses until then, so that no test starts
    /// a process by leaving it out.
    pub(super) start: Start,
    /// The installs of this process: [`INSTALLS`], and a test's own in a test
    /// that waits for one.
    installs: &'static Installs,
}

/// How many installs are under way in this process, for whoever is about to
/// end it.
#[derive(Default)]
struct Installs {
    count: Mutex<usize>,
    fewer: Condvar,
}

static INSTALLS: Installs = Installs { count: Mutex::new(0), fewer: Condvar::new() };

/// An install under way, until it is dropped: with the task that has it, done
/// or never run.
struct UnderWay(&'static Installs);

impl Installs {
    fn count(&self) -> MutexGuard<'_, usize> {
        self.count.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn begin(&'static self) -> UnderWay {
        *self.count() += 1;
        UnderWay(self)
    }

    /// Wait until none is under way, for `patience` at the most. Whether none
    /// is.
    fn wait(&self, patience: Duration) -> bool {
        let (left, _) = self
            .fewer
            .wait_timeout_while(self.count(), patience, |left| *left > 0)
            .unwrap_or_else(PoisonError::into_inner);
        *left == 0
    }
}

impl Drop for UnderWay {
    fn drop(&mut self) {
        *self.0.count() -= 1;
        self.0.fewer.notify_all();
    }
}

/// How long the end of the process waits for an install, with its window gone:
/// more than the minute an antivirus is given to let go of the new file
/// (`update/apply.rs`).
pub(crate) const AT_THE_END: Duration = Duration::from_secs(120);

/// How long it waits as it ends for a panic, with its window still there and
/// not answering: more than the moves themselves are given, which is 11 s, a
/// read of what landed and a move back in them (`update/apply.rs`). Before
/// them nothing has moved, and an install ended there leaves the old build
/// whole.
pub(crate) const AT_A_PANIC: Duration = Duration::from_secs(20);

/// Before this process ends: let an install that is under way finish, so that
/// none is ended between taking the old file away and putting the new one
/// there. Not in a browser, which installs nothing, has no clock to wait by,
/// and comes back from the application's start at once.
pub(crate) fn wait_for_an_install(patience: Duration) {
    if cfg!(target_arch = "wasm32") {
        return;
    }
    if !INSTALLS.wait(patience) {
        log::error!("an install is not over after {patience:?}, and is ended");
    }
}

/// Where the new build's file is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Install {
    /// Not put in place by this session.
    None,
    /// Being put in place. The Windows path can spend up to a minute waiting
    /// for antivirus to let go of the staged file, so a second press in that
    /// time would start a second swap.
    UnderWay { name: String },
    /// In place, and not started: this window is the old build still.
    InPlace { build: u64, name: String },
    /// This window is about to go, for whatever reason: the new build was
    /// started, or the person closed it. The last there is: what was
    /// pressed before the window went, or held for a save, is still to come.
    Leaving,
}

impl Default for Restart {
    fn default() -> Self {
        Self {
            install: Install::None,
            start: Box::new(|_| {
                Err(Refused { error: std::io::ErrorKind::NotFound.into(), tries: 1 })
            }),
            installs: &INSTALLS,
        }
    }
}

/// Start the build at `path` as a process of its own.
pub(super) fn starts_a_process(path: &Path) -> Result<(), Refused> {
    apply::relaunch(path).map(drop)
}

/// The downloaded file, and what it is to replace.
struct Swap {
    staged: PathBuf,
    offer: crate::update::Offer,
    target: Target,
}

/// Put the new file in the old one's place: step 2, off the interface thread.
/// Which build is in place, or why none is.
///
/// Every refusal is written down here, where it is raised. Everything before
/// the rename in [`apply::install`] destroys nothing, and a refusal after it
/// puts the old build back, or says that it could not.
fn put_in_place(swap: Swap) -> Result<u64, String> {
    put_in_place_of(swap, build_number(), build_commit())
}

/// [`put_in_place`], of the build `running`, made from `commit`.
fn put_in_place_of(
    Swap { staged, offer, target }: Swap,
    running: Option<u64>,
    commit: &str,
) -> Result<u64, String> {
    let build = Some(offer.build);
    let refused = |why: crate::update::Refusal| {
        let why = why.to_string();
        journal::failed(Step::Install, build, &why);
        why
    };
    // Never waited on: another copy mid-apply means this one says so rather
    // than blocking behind someone else's 33 MB.
    let lock = apply::lock().map_err(refused)?;
    apply::gates(&target, running, commit).map_err(refused)?;
    // Another copy may have installed a newer one since this was offered.
    offer.still_admitted().map_err(refused)?;
    // What was staged is this payload: there is no file without one.
    let signed = offer
        .payload
        .as_ref()
        .map(|payload| payload.sha256)
        .ok_or(crate::update::Refusal::UnsupportedPlatform)
        .map_err(refused)?;
    // What we are reverting TO, recorded before anything moves.
    let previous = apply::sha256_of(&target.path).map_err(refused)?;
    apply::install(&target, &staged, &signed, &previous).map_err(refused)?;
    // **The swap is done, so the record goes down before anything that follows
    // can fail.** A log that said only "relaunch failed" would leave a
    // maintainer unable to tell whether the new build is at the target path,
    // which is the first thing they need.
    journal::ok(Step::Install, build);
    // **The floor rises here and nowhere else.** Only a completed apply may
    // move it, so merely being shown a manifest cannot. After the swap rather
    // than before: a floor raised for an update that then failed would refuse
    // the manifest that could fix it.
    crate::update::record_applied(offer.seq, offer.key_epoch, offer.build);
    // Before the new build can be started by anybody, by this window or by
    // hand: it is how a build that dies as it starts is known for one.
    if let Some(marker) = apply::marker_path(&target) {
        let pending =
            Pending { build: offer.build, attempt: 0, resume: None, path: target.path.clone() };
        if let Err(why) = apply::write_marker(&marker, &pending) {
            log::warn!("the update's marker could not be written: {why}");
        }
    }
    // The build started next opens its own handle, and would be refused its
    // own first state write.
    lock.let_go();
    Ok(offer.build)
}

/// Say in the marker of the build just installed which document to open again.
///
/// The marker is the channel that survives the restart: argv would not,
/// because a rollback can start an OLDER binary that has never heard of the
/// flag. Only in a marker that is there and was never launched: a copy of the
/// new build started by hand may have proved it already.
fn open_again(target: &Target, build: u64, resume: Option<PathBuf>) {
    let Some(marker) = apply::marker_path(target) else { return };
    let pending = std::fs::read_to_string(&marker).ok().and_then(|text| apply::marker_from(&text));
    let Some(pending) = pending.filter(|it| it.build == build && it.attempt == 0) else {
        return;
    };
    if let Err(why) = apply::write_marker(&marker, &Pending { resume, ..pending }) {
        log::warn!("the document to open again could not be noted: {why}");
    }
}

impl Hani {
    /// The build in place that this window has not been left for.
    pub(super) fn update_in_place(&self) -> Option<&str> {
        match &self.restart.install {
            Install::InPlace { name, .. } => Some(name),
            Install::None | Install::UnderWay { .. } | Install::Leaving => None,
        }
    }

    /// The welcome card's button about an update: what it says, and what it
    /// sends unless something is under way. None with no update to speak of.
    pub(super) fn update_button(&self) -> Option<(String, Option<Message>)> {
        match &self.restart.install {
            Install::UnderWay { name } => return Some((format!("Installing {name}…"), None)),
            Install::InPlace { name, .. } => {
                return Some((
                    format!("Restart into {name}"),
                    Some(Message::Update(UpdateMessage::InstallPressed)),
                ));
            }
            Install::Leaving => return Some(("Closing…".to_string(), None)),
            Install::None => {}
        }
        let offer = self.offer.as_ref()?;
        if self.downloading_update {
            return Some((format!("Downloading {}…", offer.name()), None));
        }
        // Three states, in the order a user meets them: install what is
        // already verified on disk, download it, or, for a build that needs
        // the whole archive, the release page, which is the honest answer
        // rather than handing over a bare executable that will not work on
        // its own.
        Some(if self.downloaded_update.is_some() {
            let label = format!("Install {} and restart", offer.name());
            (label, Some(Message::Update(UpdateMessage::InstallPressed)))
        } else {
            let fetched = offer.payload.is_some() && !offer.requires_reinstall;
            let action = if fetched {
                Message::Update(UpdateMessage::DownloadRequested)
            } else {
                Message::Link(LinkMessage::Opened(crate::links::RELEASE_PAGE.to_string()))
            };
            (format!("{}. Get it", offer.headline()), Some(action))
        })
    }

    /// Install, or restart into what is installed, was pressed: step 1, or
    /// step 3 again.
    pub(super) fn install_requested(&mut self, id: iced::window::Id) -> Task<Message> {
        if self.has_nothing_to_install() {
            return Task::none();
        }
        match self.restart.install {
            // A second press changes nothing at all: not the note on the card
            // either, which says what is going on.
            Install::UnderWay { .. } | Install::Leaving => Task::none(),
            Install::None | Install::InPlace { .. } => self.guard(PendingAction::Restart(id)),
        }
    }

    /// The floor updates are looked for above, or none, and that said where it
    /// is read: the welcome card is over the status line at a start, and
    /// HaniSculpt would otherwise never look again and say nothing.
    pub(super) fn floor_or_said(
        &mut self,
        floor: Result<crate::update::Floor, crate::update::Refusal>,
    ) -> Option<crate::update::Floor> {
        floor
            .map_err(|why| {
                log::warn!("{why}");
                self.update_shows(why.to_string());
            })
            .ok()
    }

    /// Whether nothing is downloaded, nor installed already, and that said.
    pub(super) fn has_nothing_to_install(&mut self) -> bool {
        let nothing =
            matches!(self.restart.install, Install::None) && self.downloaded_update.is_none();
        if nothing {
            // Through the one writer like every other update outcome: this
            // is reachable from the welcome card's own button, so the
            // status line alone would put it behind the card.
            self.update_says(Step::Install, "download the update first".to_string());
        }
        nothing
    }

    /// The work is answered for: go on with the restart from where it is.
    pub(super) fn go_on_with_the_restart(&mut self, id: iced::window::Id) -> Task<Message> {
        match self.restart.install {
            Install::None => self.install_the_update(id),
            Install::UnderWay { .. } | Install::Leaving => Task::none(),
            Install::InPlace { build, .. } => self.start_the_new_build(build),
        }
    }

    /// Begin step 2, or say why not.
    ///
    /// **Off the interface thread, and that is not an optimisation.** An earlier
    /// revision did all of this inline, reasoning that after the download only
    /// "a handful of filesystem operations" remain. True on Linux. On Windows
    /// the sequence opens the staged file for exclusive access first and retries
    /// for up to sixty seconds, which is where antivirus interference is
    /// absorbed, so inline meant the window froze solid for up to a minute
    /// with nothing drawn and nothing said. A Windows tester clicked install and
    /// reported that nothing happened, which is exactly what that looks like.
    fn install_the_update(&mut self, id: iced::window::Id) -> Task<Message> {
        // A new attempt, so last attempt's refusal stops being the answer.
        self.update_failure = None;
        let Some(staged) = self.downloaded_update.clone() else {
            self.update_says(Step::Install, "there is no downloaded update to install".to_string());
            return Task::none();
        };
        let Some(offer) = self.offer.clone() else {
            // **Reachable, and it used to return in silence.** Turning update
            // checking off clears `self.offer` but leaves `downloaded_update`
            // alone, and the Help entry that starts an install is gated on the
            // download alone, so a user who downloads, unticks Check for
            // updates, then presses Install lands exactly here. With the clear
            // above and nothing said, the card would go blank and the press
            // would look like a dead button.
            self.update_says(
                Step::Install,
                "the update was withdrawn: switch checking back on and look again".to_string(),
            );
            return Task::none();
        };
        let Some(target) = self.exe.clone() else {
            self.update_says(Step::Install, "this copy cannot update itself".to_string());
            return Task::none();
        };
        // What the prompt let go is not asked about again unless something
        // changes until the file is in place. See `app/let_go.rs`.
        self.let_the_document_go(LetGoFor::ARestart);
        self.restart.install = Install::UnderWay { name: offer.name() };
        // Said before the work starts, because the work can take a minute and a
        // button that does nothing visible is indistinguishable from a broken
        // one, which is how this was reported.
        self.status = Status::told(format!("installing {}…", offer.name()));
        let swap = Swap { staged, offer, target };
        let under_way = self.restart.installs.begin();
        let install = async move {
            let _until_it_is_over = under_way;
            put_in_place(swap)
        };
        Task::perform(install, move |outcome| {
            Message::Update(UpdateMessage::Installed(id, outcome))
        })
    }

    /// The file is in place, or was refused: step 3. No save is under way.
    pub(super) fn update_installed(
        &mut self,
        id: iced::window::Id,
        outcome: Result<u64, String>,
    ) -> Task<Message> {
        if self.restart.install == Install::Leaving {
            return Task::none();
        }
        match outcome {
            Ok(build) => {
                self.note_in_place(build);
                // What changed meanwhile is paid as the close pays it
                // (`app/flush.rs`), before it is asked whether anything did.
                let flushed = self.flush_settings();
                // A question that is up is answered first: the person's next
                // press is meant for it. The build stays in place meanwhile.
                let restart = self.confirm.is_none().then_some(PendingAction::Restart(id));
                flushed.chain(self.replace_now(LetGoFor::ARestart, restart))
            }
            // Written to the journal already by the task that raised it.
            Err(why) => {
                self.restart.install = Install::None;
                // Where the file went with the attempt there is nothing to
                // install again, and the card offers the download.
                self.downloaded_update = self.downloaded_update.take().filter(|it| it.exists());
                // And one that may not be installed any more, for another
                // copy installed as new a one, is not on offer. A floor that
                // cannot be read just now says nothing of that.
                use crate::update::Refusal::{BelowFloor, EpochBelowFloor};
                let admitted = self.offer.as_ref().map(crate::update::Offer::still_admitted);
                if matches!(admitted, Some(Err(BelowFloor { .. } | EpochBelowFloor { .. }))) {
                    self.offer = None;
                    self.downloaded_update = None;
                }
                let stays = self.replace_now(LetGoFor::ARestart, None);
                self.update_shows(why);
                stays
            }
        }
    }

    /// The end of an install that waited for a save or an export, and that failed.
    /// The words of the failure are on the status line, and what is in no
    /// file is asked about whatever was let go: whoever pressed Install over a
    /// save under way took it for saved.
    pub(super) fn update_installed_unsaved(
        &mut self,
        id: iced::window::Id,
        build: u64,
    ) -> Task<Message> {
        let failure = std::mem::take(&mut self.status);
        self.note_in_place(build);
        self.status = failure;
        self.the_answer_stands(LetGoFor::ARestart);
        // With every change in a file, what failed was an export, or a save of
        // what is in a file already: there is nothing to ask about, and the
        // restart would take the words of it away before they are read. The
        // next start uses the build.
        if self.confirm.is_some()
            || self.restart.install == Install::Leaving
            || !self.document_unsaved()
        {
            return Task::none();
        }
        self.guard(PendingAction::Restart(id))
    }

    /// The build is in place, and says so until something else is said.
    fn note_in_place(&mut self, build: u64) {
        let name = match &self.restart.install {
            Install::UnderWay { name } | Install::InPlace { name, .. } => name.clone(),
            Install::None => format!("build {build}"),
            Install::Leaving => return,
        };
        self.restart.install = Install::InPlace { build, name };
        // It is not beside the old build any more.
        self.downloaded_update = None;
        self.say_it_is_in_place();
    }

    /// What the status line says while the old build runs on beside an
    /// installed one.
    pub(super) fn say_it_is_in_place(&mut self) {
        if let Some(name) = self.update_in_place() {
            self.status = Status::told(format!("{name} is in place, and the next start uses it"));
        }
    }

    /// Leave this window: close it, which ends the application. The one door
    /// for it (a quit, one that does not wait for its saves, a restart into an
    /// update, a card lost twice), so that nothing more is done in what is
    /// left of it: no build is started, put in or gone back from, no net is
    /// written, and a graphics card lost now neither keeps work that was
    /// answered for nor starts the application again (`app/lost_card.rs`).
    pub(super) fn leave(&mut self) -> Task<Message> {
        self.restart.install = Install::Leaving;
        self.net = super::net::Net::off();
        self.leave_the_export();
        self.keep_what_changed_since();
        // The window there is. It may not be the one that was asked to close:
        // that one is gone if the graphics card was lost while the question
        // was up, and another is open in its place.
        iced::window::latest().and_then(iced::window::close)
    }

    pub(super) fn is_leaving(&self) -> bool {
        self.restart.install == Install::Leaving
    }

    /// Whether `Help`'s entry does anything now: see [`Hani::go_back`].
    pub(super) fn can_go_back(&self) -> bool {
        matches!(self.restart.install, Install::None | Install::InPlace { .. })
    }

    /// Go back to the build before the last update, whose hash is `kept`:
    /// `Help`, offered after a crash.
    ///
    /// What is taken out is the build at the target: the one in place, if one
    /// is, and this window's own otherwise. It is the one to skip from now
    /// on, and its marker goes with it. Nothing is done while a build is
    /// being put there, nor once it was started: the file is not to be
    /// changed under either.
    pub(super) fn go_back(&mut self, kept: Option<Hash>) {
        let in_place = match &self.restart.install {
            Install::None => None,
            Install::InPlace { build, name } => Some((*build, name.clone())),
            Install::UnderWay { .. } | Install::Leaving => return,
        };
        let (Some(crashed), Some(target)) = (self.crash_revert.take(), self.exe.clone()) else {
            return;
        };
        let build = in_place.as_ref().map_or(crashed, |(build, _)| *build);
        let Some(kept) = kept else {
            let why = "there is no verified copy to go back to".to_string();
            self.update_says_of(Step::Revert, Some(build), why);
            return;
        };
        if let Err(why) = apply::revert(&target, &kept) {
            self.update_says_of(Step::Revert, Some(build), why.to_string());
            return;
        }
        // Stop revert -> notify -> update -> crash -> revert becoming a loop
        // with a network fetch per cycle.
        self.update_settings.skip_build = Some(build);
        self.keep_update_settings();
        journal::ok(Step::Revert, Some(build));
        // Left, it would take the next start of the old build for one of this.
        if let Some(marker) = apply::marker_path(&target) {
            let _ = std::fs::remove_file(marker);
        }
        self.restart.install = Install::None;
        // Skipped, it is not on offer, nor is what was fetched of it.
        if self.offer.as_ref().is_some_and(|offer| offer.build == build) {
            self.offer = None;
            self.downloaded_update = None;
        }
        self.status = Status::told(match in_place {
            Some((_, name)) => format!("went back from {name}, and the next start uses this build"),
            None => format!("went back from build {build}: restart HaniSculpt to use it"),
        });
    }

    /// Steps 4 and 5: leave this window for the build in place, or stay and
    /// say why.
    fn start_the_new_build(&mut self, build: u64) -> Task<Message> {
        self.update_failure = None;
        let Some(target) = self.exe.clone() else {
            self.update_says(Step::Relaunch, "this copy cannot update itself".to_string());
            return Task::none();
        };
        let kept = if self.document_unsaved() {
            // A disk that does not answer is not waited for without end: the
            // net before it stands.
            self.wait_for_the_net()
        } else {
            self.clear_autosave();
            Ok(())
        };
        match kept {
            Ok(()) => open_again(&target, build, self.project_path.clone()),
            // The new build may run in a moment and this window go, so the
            // update's log is what can tell of it. Nothing more is asked of a
            // disk that did not answer.
            Err(why) => journal::failed_as_it_closes(
                Step::Close,
                Some(build),
                format!("closed without the autosave of unsaved work: {why}"),
            ),
        }
        self.net.let_go();
        // Before the start and not only in `leave`: the new build reads its
        // settings while this window is still on its way out.
        self.keep_what_changed_since();
        // **Start first; the window closes only if this worked.** A user who
        // clicked restart and got a closed window with nothing coming back has
        // no terminal and no way to tell whether their install survived.
        match (self.restart.start)(&target.path) {
            Ok(()) => self.leave(),
            Err(refused) => {
                // Not for a start of it by hand, some time from now.
                open_again(&target, build, None);
                let autosave = self.claim_the_net_again();
                let name = self.update_in_place().unwrap_or("the update").to_string();
                let why = not_started(&name, &refused);
                journal::failed(Step::Relaunch, Some(build), &why);
                self.update_shows(why + &autosave);
                Task::none()
            }
        }
    }

    /// This window stays: its net's name is its own again, or another is, if
    /// a copy has come to it. What is to be said of that after the failure.
    fn claim_the_net_again(&mut self) -> String {
        if self.net.claimed() {
            return String::new();
        }
        let folder = self.net.written().and_then(Path::parent).map(Path::to_path_buf);
        let Some(folder) = folder else { return String::new() };
        let said = self.settle_the_nets(&folder, super::net::look);
        log::warn!("another copy has come to this session's autosave{said}");
        said
    }
}

/// What is said of a new build that would not start.
///
/// The count is what tells a permanent block apart from the transient hold the
/// retry assumes ([`apply::Refused`]).
fn not_started(name: &str, refused: &Refused) -> String {
    let tries = match refused.tries {
        1 => "one try".to_string(),
        tries => format!("{tries} tries"),
    };
    format!(
        "{name} is installed, but starting it failed after {tries} ({}). This window is still \
         the old build; close it and start HaniSculpt again",
        refused.error
    )
}

#[cfg(test)]
mod tests;
