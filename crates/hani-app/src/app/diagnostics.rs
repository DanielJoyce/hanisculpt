// SPDX-License-Identifier: AGPL-3.0-only

//! What a bug report carries: the status line's trail, the facts of the
//! session, and the diagnostics; and the card it is written on. Moved out of
//! `app.rs` (issue 189).

use super::cards::{answer_button, modal_layer};
use super::*;
use crate::theme;
use iced::widget::{checkbox, column, container, row, scrollable, text, text_editor};
use iced::{Element, Length};

/// The bug report's card, and Help's entry that copies the diagnostics.
#[derive(Debug, Clone)]
pub enum BugReportMessage {
    /// Open the bug report dialog.
    Opened,
    /// The description editor did something.
    Edited(iced::widget::text_editor::Action),
    /// Include the session trail and diagnostics, or do not.
    DetailToggled(bool),
    /// Open it as a new issue on GitHub, the whole of it on the clipboard.
    /// See `report.rs`.
    Submitted,
    /// Put the whole body on the clipboard.
    Copied,
    Dismissed,
    /// Put the diagnostics on the clipboard, for pasting into a bug report.
    DiagnosticsCopied,
}

impl Hani {
    /// What a message of the bug report does.
    pub(super) fn bug_report_changed(&mut self, message: BugReportMessage) -> Task<Message> {
        match message {
            BugReportMessage::DiagnosticsCopied => {
                let report = self.diagnostics();
                self.status = Status::told("diagnostics copied");
                self.menu = None;
                return iced::clipboard::write(report);
            }
            BugReportMessage::Opened => {
                self.menu = None;
                self.bug_report = Some(BugReport::new());
            }
            BugReportMessage::Edited(action) => {
                if let Some(draft) = &mut self.bug_report {
                    draft.description.perform(action);
                }
            }
            BugReportMessage::DetailToggled(on) => {
                if let Some(draft) = &mut self.bug_report {
                    draft.with_detail = on;
                }
            }
            BugReportMessage::Dismissed => self.bug_report = None,
            BugReportMessage::Copied => {
                let Some(report) = self.assemble_report() else {
                    self.status =
                        Status::refused("could not build the report: describe the problem first");
                    return Task::none();
                };
                self.status = Status::told("report copied: paste it into an issue");
                return iced::clipboard::write(report.body());
            }
            // A new issue on GitHub, opened in the browser with as much of
            // the report as a link carries, and the whole of it on the
            // clipboard. See `report.rs`.
            BugReportMessage::Submitted => {
                let Some(report) = self.assemble_report() else {
                    self.status =
                        Status::refused("could not open an issue: describe the problem first");
                    return Task::none();
                };
                self.bug_report = None;
                let (link, cut) = report.link();
                self.status = Status::told(if cut {
                    "opened a new issue on GitHub; it was cut to fit, and the whole report is on \
                     the clipboard"
                } else {
                    "opened a new issue on GitHub; the report is on the clipboard too"
                }
                .to_string());
                let unopened = |why| format!("{why}; the report is on the clipboard");
                let opened = self.open_link_saying(&link, unopened);
                return Task::batch([iced::clipboard::write(report.body()), opened]);
            }
        }
        Task::none()
    }

    /// Note the status line in the trail if it has changed since last frame.
    ///
    /// Watching one line beat a `set_status` helper through two dozen call
    /// sites: this cannot be forgotten by the next person to add one, and the
    /// per-frame cost is nothing unless something was written.
    ///
    /// The consequence to know about is that a status set and replaced within
    /// a single frame is not recorded. Nothing here does that -- a status is
    /// something a user reads -- and the alternative was a trail with holes in
    /// it nobody would notice.
    pub(super) fn record_status_change(&mut self) {
        if self.status.is(&self.crumbed_status) {
            return;
        }
        self.crumbed_status = self.status.clone();
        self.breadcrumbs.crumb(self.status.words());
    }

    /// Record the things that are true of this session rather than the things
    /// that happened in it.
    ///
    /// Called once the renderer and the input devices have been looked at, so
    /// there is something to say. These are what make a report from a machine
    /// nobody here owns answerable: which graphics stack, which session type,
    /// whether the devices the application steers with were found at all.
    pub(super) fn record_session_facts(&mut self) {
        self.breadcrumbs.sticky_fact(&format!("[wgpu] {}", self.shared.adapter_summary()));
        self.breadcrumbs.sticky_fact(&format!(
            "[session] {} on {}",
            std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".into()),
            std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "unknown".into()),
        ));
        self.breadcrumbs.sticky_fact(&format!("[tablet] {}", self.tablet.describe()));
        self.breadcrumbs
            .sticky_fact(&format!("[spacemouse] {}", self.spacemouse.diagnosis().explain()));
    }

    /// Build the report the dialog would send, or `None` when there is nothing
    /// to send.
    ///
    /// One function for the preview, the clipboard and the upload, so what is
    /// shown is what is sent. A description of the payload that is assembled
    /// separately from the payload is a description that goes stale.
    pub(crate) fn assemble_report(&self) -> Option<crate::report::Report> {
        let draft = self.bug_report.as_ref()?;
        let description = draft.description.text();
        if description.trim().is_empty() {
            return None;
        }
        let (diagnostics, trail) = if draft.with_detail {
            (self.diagnostics(), self.breadcrumbs.all())
        } else {
            (String::new(), Vec::new())
        };
        Some(crate::report::Report::new(
            &description,
            &diagnostics,
            &trail,
            &format!("{} ({})", env!("CARGO_PKG_VERSION"), build_commit()),
            &self.shared.adapter_summary(),
        ))
    }

    /// Everything worth pasting into a bug report.
    ///
    /// Deliberately a string on the clipboard rather than an upload: there is no
    /// server, no endpoint, no telemetry and no consent question. The user can
    /// read exactly what they are sending before they send it.
    ///
    /// The session type is here because it is the single most likely cause of a
    /// bad report: running on XWayland puts the window outside the X screen's
    /// bounds and the compositor stops requesting frames, which reads as a 1 fps
    /// bug and is not one.
    pub(crate) fn diagnostics(&self) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        let _ = writeln!(out, "HaniSculpt {} ({})", env!("CARGO_PKG_VERSION"), build_commit());
        // **The build ordinal and the updater's own state, in every report.**
        // Costs two lines and turns every future "it stopped updating" into a
        // one-message diagnosis instead of a conversation: which build they are
        // on, whether it came from the updater, and when the channel last
        // answered. A commit stamp alone cannot say any of that, because a SHA
        // has no order.
        let _ = writeln!(
            out,
            "build: {}",
            build_number()
                .map_or_else(|| "none (not a release build)".to_string(), |n| n.to_string())
        );
        let _ = writeln!(out, "updates: {}", crate::update::outcome_line(&self.update_settings()));
        // **The update history, verbatim, and this is the route by which a
        // failed update reaches a maintainer at all.** A Windows release build
        // has no console, so before the journal existed a refused install left
        // no trace anywhere once the window was shut. A user cannot be asked to
        // go and find a file; Help > Report a bug is the button they already
        // press. A machine that has never updated has no history and gets no
        // heading, rather than a heading over nothing.
        let history = crate::update::journal::for_report();
        if !history.trim().is_empty() {
            let _ = writeln!(out, "update history:\n{}", history.trim_end());
        }
        // **The OS line, and it is not the same question on each platform.**
        // `XDG_SESSION_TYPE` and `XDG_CURRENT_DESKTOP` answer "Wayland or X11,
        // and which compositor", which is the first thing to know about a
        // Linux graphics report. They are unset everywhere else, so this used
        // to print "unknown on unknown" on Windows and macOS -- noise shaped
        // like data, in the one place a reader is scanning for facts. Off
        // Linux the version is the useful thing instead, and `report`'s
        // `os_build` already knows it.
        if cfg!(target_os = "linux") {
            let _ = writeln!(
                out,
                "session: {} on {}",
                std::env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".into()),
                std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_else(|_| "unknown".into()),
            );
        } else {
            let _ = writeln!(out, "os: {}", crate::report::os_build());
        }
        let _ = writeln!(out, "wgpu: {}", self.shared.adapter_summary());
        let _ = writeln!(
            out,
            "model: voxel {:.3} mm, {} dense + {} uniform bricks, {:.1} MB",
            self.doc.voxel_size(),
            self.doc_stats.dense_bricks,
            self.doc_stats.uniform_bricks,
            self.doc_stats.resident_bytes as f64 / (1024.0 * 1024.0),
        );
        let pool = self.shared.stats();
        let _ = writeln!(
            out,
            "view: {} triangles, {} drawn / {} culled / {} hidden, {}",
            pool.triangles,
            pool.drawn,
            pool.culled,
            pool.hidden,
            // Idle when no frames are asked for. See `app/redraw.rs`.
            self.frame_rate_said().trim(),
        );
        let _ = writeln!(out, "tablet: {}", self.tablet.describe());
        let _ = writeln!(out, "spacemouse: {}", self.spacemouse.diagnosis().explain());
        if !self.status.is_none() {
            let _ = writeln!(out, "last message: {}", self.status);
        }
        if let Some(not_kept) = self.not_kept() {
            let _ = writeln!(out, "{not_kept}");
        }
        let trail = self.breadcrumbs.all();
        if !trail.is_empty() {
            let _ = writeln!(out, "\ntrail:");
            for crumb in crate::report::trim_breadcrumbs(&trail) {
                let _ = writeln!(out, "  {crumb}");
            }
        }
        out
    }
}

impl Hani {
    /// The bug report dialog.
    ///
    /// It shows the payload rather than describing it. `diagnostics` was
    /// written on the principle that "the user can read exactly what they are
    /// sending before they send it", and uploading it would have quietly ended
    /// that -- so the whole body is on screen, scrollable, assembled by the
    /// same function that sends it. A summary of what is attached is a summary
    /// that goes out of date; this cannot.
    pub(super) fn bug_report_card<'a>(
        &'a self,
        draft: &'a super::BugReport,
    ) -> Element<'a, Message> {
        let payload = self.assemble_report();
        let ready = payload.is_some();

        let preview: Element<'_, Message> = match &payload {
            Some(report) => scrollable(
                text(report.body())
                    .size(theme::CAPTION_SIZE)
                    .font(theme::MONO)
                    .color(theme::TEXT_MUTE),
            )
            .height(Length::Fixed(150.0))
            .into(),
            None => text("describe the problem and the issue appears here")
                .size(theme::CAPTION_SIZE)
                .color(theme::TEXT_MUTE)
                .into(),
        };

        let card = container(
            column![
                text("Report a bug").size(theme::TEXT_SIZE).color(theme::TEXT),
                text("What happened? The first line becomes the title.")
                    .size(theme::TEXT_SIZE_SMALL)
                    .color(theme::TEXT_DIM),
                text_editor(&draft.description)
                    .height(Length::Fixed(110.0))
                    .on_action(|value| Message::BugReport(BugReportMessage::Edited(value))),
                checkbox(draft.with_detail)
                    .label("attach the diagnostics and what this session did")
                    .on_toggle(|value| Message::BugReport(BugReportMessage::DetailToggled(value)))
                    .text_size(theme::CAPTION_SIZE),
                preview,
                row![
                    crate::ui::tip(
                        answer_button(
                            "Open an issue on GitHub",
                            ready.then_some(Message::BugReport(BugReportMessage::Submitted)),
                            // Styled by whether it will actually do something. A
                            // button that looks pressable and is not is a worse
                            // failure than one that looks unavailable, because the
                            // user concludes the application ignored them.
                            if ready { theme::tool_button_active } else { theme::tool_button },
                        ),
                        "In the browser, with this filled in",
                    ),
                    // Always available, and not only as a fallback. A user
                    // without a network, or who would rather read it into an
                    // issue themselves, gets the same bytes.
                    answer_button(
                        "Copy",
                        payload.is_some().then_some(Message::BugReport(BugReportMessage::Copied)),
                        theme::tool_button,
                    ),
                    answer_button(
                        "Cancel",
                        Some(Message::BugReport(BugReportMessage::Dismissed)),
                        theme::tool_button
                    ),
                ]
                .spacing(theme::S3),
            ]
            .spacing(theme::S3)
            .width(Length::Fixed(520.0)),
        )
        .padding(theme::S5)
        .style(theme::menu_card);

        modal_layer(card)
    }
}
