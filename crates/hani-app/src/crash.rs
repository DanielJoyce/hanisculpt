// SPDX-License-Identifier: AGPL-3.0-only

//! What happens when the application panics, and how the next launch says so.
//!
//! Before this, a panic was invisible. The window vanished, the sculpt went
//! with it, and the only trace was a backtrace on a terminal nobody launched
//! the application from -- so on a machine that is not this one, the report
//! that reached the maintainer was "it closed". That is a fine state of affairs
//! while the only user builds from source; it is not one to open a beta with.
//!
//! # What this deliberately does NOT do
//!
//! **It does not save the document.** The obvious next thought is to write an
//! emergency copy of the field from the hook, and it is a trap: the panic may
//! be *because* the document is inconsistent, the hook has no access to it
//! anyway -- iced owns the state -- and a corrupt emergency file written over a
//! good autosave turns a recoverable crash into a lost afternoon. The sculpt is
//! already covered by the two-minute autosave and `File > Recover`; this covers
//! the thing that had nothing at all.
//!
//! **But for a graphics card that stopped answering** (issue 739). There the
//! cause is known and is not the document, which is only read while a frame is
//! drawn and is lent to the hook for it: the hook keeps the work, says in the
//! report that it was the card, and starts HaniSculpt again. See
//! `app/lost_card.rs`.
//!
//! # Rules a panic hook has to keep
//!
//! **It must not panic.** A panic inside a panic hook aborts the process
//! immediately, losing the very report it was writing, so every fallible step
//! here is `let _ =` or `if let Ok`. There is no `unwrap` in this file and
//! there must not be one.
//!
//! **It must chain to the hook it replaced.** Otherwise the terminal output
//! disappears for the developer who *is* running from a terminal, and the fix
//! for "I cannot see crashes" would have removed the one place they were
//! visible.
//!
//! **Everything written goes through [`crate::report::redact_user_paths`]**, by
//! the same argument the bug reporter makes: a backtrace is full of build paths
//! and a panic message can quote a filename. The file lands in the state
//! directory beside the autosave, where a user can read it before it goes
//! anywhere -- nothing here sends anything.

use std::fmt::Write;

/// Where the last crash is left for the next launch to find.
///
/// A state file rather than a config one: it is something the application
/// recovers from, not something the user set. See [`crate::paths::state_file`].
const CRASH_FILE: &str = "last-crash.txt";

/// The name of the threads of a long work (`app/long_work.rs`), and of those
/// of its pool. A panic on one ends the work and not the application, which
/// goes on and says so; the report is written all the same, and says which.
pub const OUTLIVED: &str = "long work";

/// What a report is of, which its first line says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Of {
    Crash,
    /// A panic that ended a long work and nothing else.
    WorkStopped,
    /// The graphics card stopped answering, and what was in no file is in the
    /// crash net.
    CardLost,
    /// The same, and it could not be kept.
    CardLostUnkept,
}

impl Of {
    const ALL: [Self; 4] = [Self::Crash, Self::WorkStopped, Self::CardLost, Self::CardLostUnkept];

    fn first_line(self) -> &'static str {
        match self {
            Self::Crash => "HaniSculpt crashed.",
            Self::WorkStopped => "HaniSculpt went on, but a long work in it stopped.",
            Self::CardLost => "The graphics card stopped answering, and HaniSculpt ended.",
            Self::CardLostUnkept => {
                "The graphics card stopped answering, and the work could not be kept."
            }
        }
    }

    /// What `report` is of. A crash, where its first line says nothing else.
    fn read(report: &str) -> Self {
        Self::ALL.into_iter().find(|of| report.starts_with(of.first_line())).unwrap_or(Self::Crash)
    }
}

/// How much of a report is kept.
///
/// A deep recursion produces a backtrace measured in megabytes, and the point
/// of this file is to be read -- by a person first and the bug reporter second,
/// where it has to fit in a payload the dialog shows in full.
const MAX_BYTES: usize = 64 * 1024;

/// Install the panic hook. Call once, before the window opens.
pub fn install() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if crate::card::is_lost() {
            let places = crate::paths::Places::of_user();
            let start =
                crate::app::rescue(|kept| report_a_lost_card(&places, payload_of(info), kept));
            if let Some(start) = start {
                previous(info);
                crate::app::wait_for_an_install(crate::app::AT_A_PANIC);
                // Not left to unwind: `wgpu` panics again on the way, which
                // aborts.
                if let Some(path) = start {
                    // Beside this one, which is about to end.
                    let _ = crate::update::apply::relaunch(&path);
                }
                std::process::exit(1);
            }
        }
        write_report(info);
        // Chained last, so the report exists even if the default hook decides
        // to abort.
        previous(info);
        // The window's own thread ends the process on its way out.
        if std::thread::current().name() == Some("main") {
            crate::app::wait_for_an_install(crate::app::AT_A_PANIC);
        }
    }));
}

/// Compose the report and put it beside the autosave. Never fails loudly.
fn write_report(info: &std::panic::PanicHookInfo<'_>) {
    let of = match std::thread::current().name() {
        Some(OUTLIVED) => Of::WorkStopped,
        _ => Of::Crash,
    };
    let where_ = info.location().map(|at| (at.file().to_string(), at.line()));
    let text = compose(of, payload_of(info), where_.as_ref().map(|(f, l)| (f.as_str(), *l)));
    if let Some(path) = report_path(&crate::paths::Places::of_user()) {
        let _ = put(&path, &text);
    }
}

/// What a panic says.
fn payload_of<'a>(info: &'a std::panic::PanicHookInfo<'_>) -> &'a str {
    // `payload_as_str` is not stable, so this is the two-cast dance every panic
    // hook does. A payload that is neither is not worth guessing at.
    info.payload()
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
        .unwrap_or("(a panic payload that was neither &str nor String)")
}

/// Leave word for the next start that the graphics card stopped answering,
/// and what became of the work.
pub fn report_a_lost_card(places: &crate::paths::Places, message: &str, kept: Result<(), String>) {
    let text = match kept {
        Ok(()) => compose(Of::CardLost, message, None),
        Err(why) => compose(Of::CardLostUnkept, &format!("{why}\n{message}"), None),
    };
    if let Some(path) = report_path(places) {
        let _ = put(&path, &text);
    }
}

/// The report's text, from the two things a panic actually carries.
///
/// **Split out from the hook so it can be tested without installing one.** A
/// test that sets the global panic hook and then panics inside `catch_unwind`
/// is not a local act: the suite runs tests in parallel, so any OTHER test's
/// failing assertion during that window would be swallowed by this hook instead
/// of printing. Testing the composition directly costs nothing and cannot mask
/// a real failure.
fn compose(of: Of, payload: &str, at: Option<(&str, u32)>) -> String {
    let mut text = String::with_capacity(4096);
    text.push_str(of.first_line());
    text.push_str("\n\n");
    let _ = writeln!(text, "version: {}", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(text, "target:  {}", std::env::consts::ARCH);
    let _ = writeln!(text, "os:      {}", std::env::consts::OS);
    if let Some((file, line)) = at {
        let _ = writeln!(text, "at:      {file}:{line}");
    }
    let _ = writeln!(text, "\nmessage:\n{payload}\n");
    let _ = writeln!(text, "backtrace:\n{}", std::backtrace::Backtrace::force_capture());

    let mut redacted = crate::report::redact_user_paths(&text);
    if redacted.len() > MAX_BYTES {
        // On a char boundary, because the result is written as UTF-8 and read
        // back as a String.
        let mut cut = MAX_BYTES;
        while cut > 0 && !redacted.is_char_boundary(cut) {
            cut -= 1;
        }
        redacted.truncate(cut);
        redacted.push_str("\n\n[truncated]\n");
    }
    redacted
}

/// Write a report to a given path, creating the directory. Errors are dropped.
fn put(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)
}

/// Take a report from a given path. The path is a parameter so a test never
/// touches the real one -- the suite runs in parallel, and two tests sharing
/// one file race, while clobbering the real file would swallow a crash report
/// the developer had not read yet.
fn take_from(path: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let _ = std::fs::remove_file(path);
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// The report a previous run left in `places`, if there is one, removing it
/// as it goes.
///
/// **Taken and not merely read**, so a crash is announced once. Left in place
/// it would greet the user on every launch for ever, and a notice that is
/// always there is one nobody reads -- which is the state the autosave notice
/// was deliberately designed out of.
///
/// The places are a parameter for the reason [`take_from`]'s path is: the
/// application the tests build is given a scratch folder's (issue 194).
pub fn take_pending(places: &crate::paths::Places) -> Option<String> {
    take_from(&report_path(places)?)
}

/// What the next launch says of `report`, which is no crash if the session
/// went on, or if it was the graphics card that stopped.
pub fn notice(report: &str) -> &'static str {
    match Of::read(report) {
        Of::Crash => "the last session crashed: Help > Report a bug opens an issue for it",
        Of::WorkStopped => {
            "a long work stopped in the last session: Help > Report a bug opens an issue for it"
        }
        Of::CardLost => "the graphics card stopped answering, and HaniSculpt had to start again",
        Of::CardLostUnkept => {
            "the graphics card stopped answering, and what was not saved could not be kept"
        }
    }
}

/// Whether `report` may be the build's own fault, and so a reason to offer
/// the build before it.
pub fn blames_the_build(report: &str) -> bool {
    match Of::read(report) {
        Of::Crash | Of::WorkStopped => true,
        Of::CardLost | Of::CardLostUnkept => false,
    }
}

/// Where a crash report would be written in `places`, for the message that
/// mentions it.
pub fn report_path(places: &crate::paths::Places) -> Option<std::path::PathBuf> {
    places.state_file(CRASH_FILE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hani_core::testing::Scratch;

    /// **A crash is announced once, not for ever.**
    ///
    /// The autosave notice is shown whenever an autosave exists, which is right
    /// for a file that stays useful. A crash report is not that: left in place
    /// it would greet every launch until the file were deleted by hand, and a
    /// notice that is always there is one nobody reads.
    #[test]
    fn a_pending_report_is_taken_rather_than_read() {
        let folder = Scratch::new("crash-taken");
        let path = folder.join(CRASH_FILE);
        put(&path, "a crash from a previous run").expect("the temp dir is writable");

        assert_eq!(take_from(&path).as_deref(), Some("a crash from a previous run"));
        assert_eq!(take_from(&path), None, "the report was announced a second time");
        assert!(!path.exists(), "the report file outlived being taken");
    }

    /// **A report carries the panic and not the user's home directory.**
    ///
    /// A backtrace is full of build paths and a panic message can quote a
    /// filename, which is the whole reason this goes through
    /// `redact_user_paths` -- the same argument the bug reporter makes about
    /// everything it collects.
    #[test]
    fn a_report_carries_the_panic_and_no_home_directory() {
        let text = compose(
            Of::Crash,
            "the field went missing at /home/somebody/Models/secret.hani",
            Some(("crates/hani-app/src/volume.rs", 42)),
        );

        assert!(notice(&text).contains("crashed") && blames_the_build(&text), "{text}");
        assert!(text.contains("the field went missing"), "the message is missing: {text}");
        assert!(text.contains("volume.rs:42"), "the panic location is missing: {text}");
        assert!(text.contains("backtrace:"), "no backtrace was captured");
        assert!(
            !text.contains("somebody"),
            "the report carries an unredacted home directory: {text}"
        );
    }

    /// A long work that panicked took nothing with it, and neither its report
    /// nor the next launch says that the session crashed.
    #[test]
    fn a_long_work_that_stopped_is_not_called_a_crash() {
        let text = compose(Of::WorkStopped, "index out of bounds", None);
        assert!(!text.contains("crashed") && text.contains("index out of bounds"), "{text}");
        assert!(notice(&text).starts_with("a long work stopped"), "{}", notice(&text));
    }

    /// A card that stopped answering is not called a crash and no other build
    /// is offered for it; and work that was not kept is not said to have been.
    #[test]
    fn a_lost_card_is_not_called_a_crash() {
        let folder = Scratch::new("card-lost");
        let places = crate::paths::Places::under(&folder);
        let told = |kept| {
            report_a_lost_card(&places, "Error in Surface::present", kept);
            take_pending(&places).expect("a report was left")
        };

        let kept = told(Ok(()));
        assert!(notice(&kept).starts_with("the graphics card stopped"), "{}", notice(&kept));
        assert!(!kept.contains("crashed") && !blames_the_build(&kept), "{kept}");

        let unkept = told(Err("the disk is full".to_string()));
        assert!(notice(&unkept).contains("could not be kept") && !blames_the_build(&unkept));
        assert!(unkept.contains("the disk is full"), "{unkept}");
        assert_ne!(notice(&kept), notice(&unkept));
    }

    /// An empty or whitespace-only file is not a crash.
    ///
    /// A zero-byte file is what a run killed mid-write leaves, and announcing
    /// "the last session crashed" over nothing would train the user to ignore
    /// the message that matters.
    #[test]
    fn an_empty_report_file_is_not_announced() {
        let folder = Scratch::new("crash-empty");
        let path = folder.join(CRASH_FILE);
        put(&path, "   \n\t\n ").expect("the temp dir is writable");
        assert_eq!(take_from(&path), None);
    }
}
