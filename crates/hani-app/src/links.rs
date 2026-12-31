// SPDX-License-Identifier: AGPL-3.0-only

//! The one link the application opens in a browser, and the rule that
//! decides which links it may open.
//!
//! This was `articles.rs`, which also fetched TinkerAtlas's articles for the
//! welcome screen and carried its Join and Visit buttons. Those went on
//! 2026-11-26 at the maintainer's word: *"Remove the links to the external
//! website."* What is left is the release page the updater's button leads
//! to, the repository, which the welcome screen and Help link to (asked for
//! on 2026-11-26), its issue tracker and new-issue page, which Help and the
//! bug report open, its third-party notices, which About links to, and the
//! guard every link goes through.

use iced::Task;

/// The repository's address, which every address below begins with, and
/// the updater's downloads too (`update.rs`): one home for it, so that no
/// two of them can disagree.
macro_rules! repository {
    () => {
        "https://github.com/DanielJoyce/hanisculpt"
    };
}
pub(crate) use repository;

/// Where a user is sent to get a build: the newest release, which is what a
/// copy is offered. Never the rolling beta's page, whose packages are of a
/// build nobody signed and no copy is offered.
///
/// Here rather than in the updater for the reason above: this is one of the
/// prefixes [`may_be_opened`] admits, and a URL that lives apart from the rule
/// admitting it is a URL that will one day stop being admitted. It was in
/// `update_check.rs` until the updater replaced that module, and moving it was
/// not optional -- the allowlist and its test both read it, so deleting the old
/// module without moving this first does not compile.
pub const RELEASE_PAGE: &str = concat!(repository!(), "/releases/latest");

/// The project's own repository, linked from the welcome screen and from
/// Help.
pub const REPOSITORY: &str = repository!();

/// The issue tracker, which Help's *Open the issue tracker* opens.
pub const ISSUES: &str = concat!(repository!(), "/issues");

/// What the program is built from and under which licences, which the About
/// card links to beside its own: the crates' own texts are there and not in
/// the program (issue 494).
pub const NOTICES: &str = concat!(repository!(), "/blob/main/NOTICE.md");

/// GitHub's page for a new issue on it, which Snip and report and the bug
/// report open with a title and a body in its query.
pub const NEW_ISSUE: &str = concat!(repository!(), "/issues/new");

/// Text made safe for a URL's query: everything but the unreserved
/// characters percent-encoded, byte by byte.
pub(crate) fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// GitHub's new-issue page with a title and a body in it. Used by Snip and
/// report (`app/snip.rs`) and the bug report (`report.rs`).
pub(crate) fn new_issue(title: &str, body: &str) -> String {
    format!("{NEW_ISSUE}?title={}&body={}", encoded(title), encoded(body))
}

/// Whether a link may be handed to the user's browser.
///
/// **Split out of [`open_in_browser`] so acceptance can be tested.** That one
/// spawns a process the moment it approves, so a test proving a URL is allowed
/// would open a browser on whoever ran the suite -- which is why the existing
/// test only ever checks refusals. This is the same question with no side
/// effect.
///
/// # The rule, which is an invariant and not a heuristic
///
/// A link is admitted when it is exactly [`RELEASE_PAGE`], [`REPOSITORY`],
/// [`ISSUES`] or [`NOTICES`], or [`NEW_ISSUE`] with a query, and nothing
/// else is. The welcome screen's links to TinkerAtlas, its articles and its
/// sign-in were taken out on 2026-11-26 at the maintainer's word (*"Remove
/// the links to the external website"*), and the prefix that admitted that
/// site went with them. A link added later goes in as an exact page, or as a
/// prefix ending in `/`, which is what stops `https://site.com` admitting
/// `https://site.com.example.net/`.
pub(crate) fn may_be_opened(link: &str) -> bool {
    link == RELEASE_PAGE
        || link == REPOSITORY
        || link == ISSUES
        || link == NOTICES
        || link.strip_prefix(NEW_ISSUE).is_some_and(|query| query.starts_with('?'))
}

/// Hand a link to whatever the desktop opens links with, or in a browser to
/// a new tab of it.
///
/// The platform's own opener rather than a crate: `slicer.rs` already
/// spawns a process the same way, and a browser-opening dependency would be a
/// second one to audit for the sake of one command.
///
/// Under test nothing is opened: the link is written down for the test to
/// ask for (`opened`), and the answer is the one the test set
/// (`opener_answers`). So whatever opens a link is a seam a test can ask,
/// and no test opens a browser on whoever runs the suite.
///
/// Not opened, and the link is one it may open: why, with the address to go
/// to by hand. Said at once where it is known at once; an opener that has
/// started says it when it ends, which is what the task gives, and it gives
/// nothing when the link was opened, or when [`OPENER_ANSWERS_IN`] is over.
pub fn open_in_browser(link: &str) -> Result<Task<String>, String> {
    if !may_be_opened(link) {
        return Err("that link is not one this application opens".to_string());
    }
    // A new issue's own address holds the whole report.
    let address = if link.starts_with(NEW_ISSUE) { ISSUES } else { link }.to_string();
    let unopened = move |why: String| format!("nothing would open {address} ({why})");
    hand_over(link).map(|task| task.map(unopened.clone())).map_err(unopened)
}

/// The opener: a test's, the browser's (`web.rs`) or the desktop's.
fn hand_over(link: &str) -> Result<Task<String>, String> {
    #[cfg(test)]
    return asked_under_test(link);
    #[cfg(all(not(test), target_arch = "wasm32"))]
    return crate::web::open_tab(link).map(|()| Task::none());
    #[cfg(all(not(test), not(target_arch = "wasm32")))]
    open_on_desktop(link)
}

#[cfg(test)]
thread_local! {
    /// The links handed to the opener on this thread, in order.
    static OPENED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// What the opener answers on this thread.
    static ANSWER: std::cell::Cell<Answer> = const { std::cell::Cell::new(Answer::Opened) };
}

/// What the opener under test answers.
#[cfg(test)]
#[derive(Debug, Clone, Copy)]
pub(crate) enum Answer {
    Opened,
    /// Nothing to open links with: known at once.
    Fails(&'static str),
    /// Started, and ended without opening the link.
    FailsLater(&'static str),
}

/// The opener under test: the link written down, and the answer set.
#[cfg(test)]
fn asked_under_test(link: &str) -> Result<Task<String>, String> {
    OPENED.with_borrow_mut(|opened| opened.push(link.to_string()));
    match ANSWER.get() {
        Answer::Opened => Ok(Task::none()),
        Answer::Fails(why) => Err(why.to_string()),
        Answer::FailsLater(why) => Ok(Task::done(why.to_string())),
    }
}

/// The links handed to the opener on this thread since this was last
/// asked, in order.
#[cfg(test)]
pub(crate) fn opened() -> Vec<String> {
    OPENED.with_borrow_mut(std::mem::take)
}

/// Set what the opener on this thread answers from here on.
#[cfg(test)]
pub(crate) fn opener_answers(answer: Answer) {
    ANSWER.set(answer);
}

#[cfg(all(not(test), not(target_arch = "wasm32")))]
fn open_on_desktop(link: &str) -> Result<Task<String>, String> {
    // **One of these three, and no shell.** `xdg-open` exists only on
    // Linux; macOS has `open`; Windows has no single-word equivalent, and
    // `cmd /C start` would put a SHELL between us and a URL.
    // `rundll32 url.dll,FileProtocolHandler` is what `start` ends up calling
    // anyway, and it takes the argument directly.
    let (program, leading) = if cfg!(target_os = "macos") {
        ("open", None)
    } else if cfg!(target_os = "windows") {
        ("rundll32.exe", Some("url.dll,FileProtocolHandler"))
    } else {
        ("xdg-open", None)
    };
    let mut command = std::process::Command::new(program);
    if let Some(first) = leading {
        command.arg(first);
    }
    command.arg(link);
    opened_by(command, OPENER_ANSWERS_IN)
}

/// How long after a press an opener that ends in failure is believed. An
/// opener that found no browser running is the browser, and ends when it is
/// closed or crashes, hours after it opened the link.
#[cfg(all(not(target_arch = "wasm32"), any(not(test), unix)))]
const OPENER_ANSWERS_IN: std::time::Duration = std::time::Duration::from_secs(10);

/// Start `opener`, and the task that ends with why it did not open what it
/// was given, if it says so before `believed` is over, and nothing waits
/// for it. It is waited on to its end on a thread of its own, or it would
/// stay a zombie until the application ends.
#[cfg(all(not(target_arch = "wasm32"), any(not(test), unix)))]
fn opened_by(
    mut opener: std::process::Command,
    believed: std::time::Duration,
) -> Result<Task<String>, String> {
    use iced::futures::channel::oneshot;
    let started = std::time::Instant::now();
    let mut child = opener.spawn().map_err(|why| why.to_string())?;
    let (answer, answered) = oneshot::channel();
    std::thread::spawn(move || {
        let failed =
            child.wait().ok().filter(|ended| !ended.success() && started.elapsed() < believed);
        // Whoever asked may be gone.
        let _ = answer.send(failed.map(|ended| ended.to_string()));
    });
    Ok(Task::future(async { answered.await.ok().flatten() }).and_then(Task::done))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An opener that ends saying it could not open a link is believed,
    /// at once or after a while, though not once its time is over; one that
    /// did gives nothing; and one that is not there is said at once.
    #[cfg(unix)]
    #[test]
    fn how_the_opener_ended_is_what_is_said() {
        use iced_runtime::futures::futures::StreamExt;
        let within = |believed: u64, script: &str| -> Vec<String> {
            let believed = std::time::Duration::from_secs(believed);
            let mut command = std::process::Command::new("sh");
            command.args(["-c", script]);
            let task = opened_by(command, believed).expect("a shell starts");
            let answers = iced_runtime::task::into_stream(task).expect("it is waited on");
            pollster::block_on(answers.collect::<Vec<_>>())
                .into_iter()
                .filter_map(|action| match action {
                    iced_runtime::Action::Output(why) => Some(why),
                    _ => None,
                })
                .collect()
        };
        assert!(within(600, "exit 0").is_empty());
        assert!(within(0, "exit 3").is_empty(), "a browser closed later is no link unopened");
        for late in ["exit 3", "sleep 0.5; exit 3"] {
            let refused = within(600, late);
            assert!(refused.len() == 1 && refused[0].contains('3'), "{late}: {refused:?}");
        }
        assert!(
            opened_by(std::process::Command::new("no-such-opener"), OPENER_ANSWERS_IN).is_err()
        );
    }

    /// Whatever link is not opened, the address to go to by hand is said:
    /// the issue tracker's for a new issue, whose own holds the report.
    #[test]
    fn a_link_not_opened_is_said_with_its_address() {
        opener_answers(Answer::Fails("no handler"));
        let said = |link: &str| open_in_browser(link).expect_err("the opener fails");
        assert_eq!(said(REPOSITORY), format!("nothing would open {REPOSITORY} (no handler)"));
        assert_eq!(said(&new_issue("a", "b")), format!("nothing would open {ISSUES} (no handler)"));
        opener_answers(Answer::Opened);
        assert!(open_in_browser(REPOSITORY).is_ok());
        drop(opened());
    }

    /// The update button's page, the repository and its issues are
    /// admitted, and nothing else is: not the rest of GitHub, and not the
    /// site the welcome screen used to link to.
    #[test]
    fn only_the_projects_own_pages_may_be_opened() {
        assert!(may_be_opened(RELEASE_PAGE), "the update button would be refused: {RELEASE_PAGE}");
        assert!(may_be_opened(REPOSITORY), "the repository link would be refused");
        assert!(may_be_opened(ISSUES), "the issue tracker would be refused");
        assert!(may_be_opened(NOTICES), "the notices would be refused");
        assert!(!may_be_opened(&format!("{NOTICES}x")));
        assert!(!may_be_opened("https://github.com/DanielJoyce/hanisculpt/blob/main/x.md"));
        assert!(!may_be_opened(&format!("{ISSUES}/../../x")));
        assert!(!may_be_opened("https://github.com/DanielJoyce/hanisculpt.example.net"));
        assert!(!may_be_opened("https://github.com/DanielJoyce/hanisculpt/../other"));
        assert!(may_be_opened(&format!("{NEW_ISSUE}?title=a&body=b")));
        assert!(!may_be_opened(&format!("{NEW_ISSUE}s/../../x")));
        assert!(!may_be_opened("https://github.com/someone/else/releases/latest"));
        assert!(!may_be_opened(&format!("{RELEASE_PAGE}/x")));
        assert_eq!(RELEASE_PAGE, "https://github.com/DanielJoyce/hanisculpt/releases/latest");
        assert!(!may_be_opened("https://github.com/DanielJoyce/hanisculpt/releases/tag/beta"));
        assert!(!may_be_opened("https://tinkeratlas.com/"));
        assert!(open_in_browser("https://evil.example/phish").is_err());
        assert!(opened().is_empty(), "a refused link reached the opener");
    }
}
