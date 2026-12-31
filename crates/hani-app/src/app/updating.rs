// SPDX-License-Identifier: AGPL-3.0-only

//! What is said of an update and done with it: the check, the download, the
//! way back, and the button that installs. The install and the restart are in
//! `app/restart.rs`.

use super::*;

/// An update: looked for, downloaded, installed, or taken back.
#[derive(Debug, Clone)]
pub enum UpdateMessage {
    /// The answer from the update check: `Some` when a build worth telling the
    /// user about is published. Never an error.
    ///
    /// **A different ordinal, not a different commit.** The old check compared
    /// git SHAs, which have no order, so it could only ever say *different*.
    /// This compares build ordinals from a signed manifest, so it can say which
    /// is newer -- and during a rollback the offer names a LOWER one, which is
    /// why the wording comes from [`crate::update::Offer::headline`] rather
    /// than being written at the call site.
    ///
    /// A failure is silence, deliberately: an update check that reports its own
    /// network problems is a check that interrupts people to tell them about
    /// GitHub. See `update::check`.
    Checked(Option<crate::update::Offer>),
    /// Accept a verified offer: download the payload and stop there.
    ///
    /// **Downloads, and does not install.** The bytes are verified against the
    /// signed manifest and left on disk; nothing is made executable and nothing
    /// restarts until [`Self::InstallPressed`].
    DownloadRequested,
    /// Take the offer to go back to the build that was replaced.
    ///
    /// Raised only when a crash report is pending, the running ordinal matches
    /// what this install put in place, and the kept copy is still there with a
    /// matching digest. Offered rather than performed: the application drew a
    /// frame, so the user is at a window and can decide. The automatic revert
    /// exists for the user who never got one.
    RevertRequested,
    /// The Install button, or the one to restart into what is installed.
    /// Resolves the window the way `TitleBarMessage::Close` does: the view
    /// has no window id to hand, and `iced::window::latest()` is how this
    /// application gets one.
    InstallPressed,
    /// Install the downloaded build and restart into it.
    ///
    /// **The update question is asked by the button, not by a modal; the WORK
    /// question goes through `guard`.** That split is the point. `guard` only
    /// prompts `if would_lose_work`, so routing the whole thing through it
    /// would restart the app under anyone whose document happened to be saved --
    /// but the consequence of pressing Install is exactly what `guard` is for,
    /// so `PendingAction::Restart` goes through it and nothing touches the disk
    /// until the work question is settled.
    InstallRequested(iced::window::Id),
    /// The new build's file is in place, or why it is not. What was done
    /// meanwhile is asked about next, and then it is started
    /// (`app/restart.rs`). Carries the window as the request did.
    Installed(iced::window::Id, Result<u64, String>),
    /// Where the verified payload landed, or why it did not.
    Downloaded(Result<std::path::PathBuf, String>),
    /// The update-check tick, from either surface that carries it.
    ///
    /// Two surfaces on purpose: the welcome screen, and Help, because the
    /// default is `always` and a switch reachable only from a screen the user
    /// turned off is not a switch.
    CheckSet(bool),
}

impl Hani {
    /// What a message of the updater does.
    pub(super) fn update_changed(&mut self, message: UpdateMessage) -> Task<Message> {
        match message {
            UpdateMessage::Checked(answer) => {
                // Also to the status line, and ONLY when the card is not up.
                // The card carries the same notice with a button on it, so
                // saying it twice would be noise -- and the person who needs
                // the status line is exactly the one who turned the card off.
                //
                // `status.is_empty()` guards it because the startup crash and
                // autosave notices are already in the line by now, and those
                // have something for the user to DO. An update is the least
                // urgent thing that can be said here.
                if let Some(offer) = &answer
                    && self.page != Some(Page::Welcome)
                    && self.status.is_none()
                {
                    self.status = Status::told(format!(
                        "{}: {}",
                        offer.headline(),
                        crate::links::RELEASE_PAGE
                    ));
                }
                self.offer = answer;
            }
            UpdateMessage::DownloadRequested => {
                if self.downloading_update {
                    return Task::none();
                }
                let Some(offer) = self.offer.clone() else {
                    return Task::none();
                };
                // A build that cannot be reached by replacing one file is not
                // downloadable here at all: the payload is a bare executable and
                // that user needs the full archive. Say so and send them to the
                // page rather than handing them something that will not work.
                if offer.requires_reinstall || offer.payload.is_none() {
                    self.status = Status::refused(format!(
                        "{} needs a full download: {}",
                        offer.name(),
                        crate::links::RELEASE_PAGE
                    ));
                    return Task::none();
                }
                // **Beside the binary when we can replace it, in the state
                // directory when we cannot.** `install` ends with
                // `rename(staged, target)`, and a cross-filesystem rename
                // degrades to a copy -- exactly the operation that fails against
                // a running image. So the destination is decided by whether this
                // install is replaceable at all, and the gates answer that
                // BEFORE 33 MB is transferred rather than after.
                let replaceable = self
                    .exe
                    .as_ref()
                    .filter(|target| {
                        crate::update::apply::gates(target, build_number(), build_commit()).is_ok()
                    })
                    .map(|target| target.staging_directory());
                let Some(into) = replaceable.or_else(crate::update::download_directory) else {
                    self.status = Status::refused("there is nowhere to put the download");
                    return Task::none();
                };
                self.downloading_update = true;
                self.status = Status::told(format!("downloading {}…", offer.name()));
                return Task::perform(
                    async move { crate::update::download(&offer, &into).map_err(|why| why.to_string()) },
                    |value| Message::Update(UpdateMessage::Downloaded(value)),
                );
            }
            UpdateMessage::Downloaded(answer) => {
                self.downloading_update = false;
                match answer {
                    // **Where it is, not just that it worked.** A user handed a
                    // verified file and not told where it landed has been given
                    // nothing they can act on, and there is no terminal here to
                    // go looking with.
                    Ok(path) => {
                        self.status =
                            Status::told(format!("verified and saved to {}", path.display()));
                        self.downloaded_update = Some(path);
                        // A download that worked answers the previous refusal.
                        self.update_failure = None;
                        crate::update::journal::ok(
                            crate::update::journal::Step::Download,
                            self.offer.as_ref().map(|o| o.build),
                        );
                    }
                    Err(why) => self.update_says(crate::update::journal::Step::Download, why),
                }
            }
            UpdateMessage::RevertRequested => self.go_back(crate::update::previous_sha256()),
            UpdateMessage::Installed(id, outcome) => return self.update_installed(id, outcome),
            UpdateMessage::InstallPressed => {
                // Before the workbench is left for it.
                if self.has_nothing_to_install() {
                    return Task::none();
                }
                return iced::window::latest().and_then(|id| {
                    Task::done(Message::Update(UpdateMessage::InstallRequested(id)))
                });
            }
            UpdateMessage::InstallRequested(id) => return self.install_requested(id),
            // Not the user's to turn on where a packager has turned it off.
            UpdateMessage::CheckSet(_) if self.updates_explained.is_some() => {}
            UpdateMessage::CheckSet(on) => {
                self.update_settings.when =
                    if on { crate::update::When::Always } else { crate::update::When::Never };
                self.keep_update_settings();
                // Turning it off also clears what a past check said. Leaving the
                // card up would be an update notice on a screen whose switch
                // now reads "off", which is the sort of thing that gets filed as
                // "it still checks".
                if !on {
                    self.offer = None;
                }
            }
        }
        Task::none()
    }
}
