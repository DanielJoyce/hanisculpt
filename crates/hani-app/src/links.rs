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
//! bug report open, and the guard every link goes through.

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
/// A link is admitted when it is exactly [`RELEASE_PAGE`], [`REPOSITORY`]
/// or [`ISSUES`], or [`NEW_ISSUE`] with a query, and nothing else is. The welcome screen's links to TinkerAtlas, its articles and its
/// sign-in were taken out on 2026-11-26 at the maintainer's word (*"Remove
/// the links to the external website"*), and the prefix that admitted that
/// site went with them. A link added later goes in as an exact page, or as a
/// prefix ending in `/`, which is what stops `https://site.com` admitting
/// `https://site.com.example.net/`.
pub(crate) fn may_be_opened(link: &str) -> bool {
    link == RELEASE_PAGE
        || link == REPOSITORY
        || link == ISSUES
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
/// ask for ([`opened`]), and the answer is the one the test set
/// ([`fail_opening`]). So whatever opens a link is a seam a test can ask,
/// and no test opens a browser on whoever runs the suite.
pub fn open_in_browser(link: &str) -> Result<(), String> {
    if !may_be_opened(link) {
        return Err("that link is not one this application opens".to_string());
    }
    #[cfg(test)]
    return asked_under_test(link);
    // In a browser, a new tab of it. See `web.rs`.
    #[cfg(all(not(test), target_arch = "wasm32"))]
    return crate::web::open_tab(link);
    #[cfg(all(not(test), not(target_arch = "wasm32")))]
    open_on_desktop(link)
}

#[cfg(test)]
thread_local! {
    /// The links handed to the opener on this thread, in order.
    static OPENED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// What the opener answers on this thread: `None`, that it opened.
    static FAILING: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// The opener under test: the link written down, and the answer set.
#[cfg(test)]
fn asked_under_test(link: &str) -> Result<(), String> {
    OPENED.with_borrow_mut(|opened| opened.push(link.to_string()));
    FAILING.with_borrow(|failing| failing.clone().map_or(Ok(()), Err))
}

/// The links handed to the opener on this thread since this was last
/// asked, in order.
#[cfg(test)]
pub(crate) fn opened() -> Vec<String> {
    OPENED.with_borrow_mut(std::mem::take)
}

/// Make the opener on this thread fail with `why`, as a desktop with
/// nothing to open links with does; `None`, open again.
#[cfg(test)]
pub(crate) fn fail_opening(why: Option<&str>) {
    FAILING.set(why.map(str::to_string));
}

#[cfg(all(not(test), not(target_arch = "wasm32")))]
fn open_on_desktop(link: &str) -> Result<(), String> {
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
    opened_by(command)
}

/// How long a press waits to hear that an opener could not open a link. An
/// opener with nothing to hand a link to ends at once, saying so; one that
/// is still at it has found something.
#[cfg(not(target_arch = "wasm32"))]
const OPENER_ANSWERS_IN: std::time::Duration = std::time::Duration::from_millis(250);

/// Start `opener`, and whether it opened what it was given, as far as it
/// says so within [`OPENER_ANSWERS_IN`]. It is waited on to its end on a
/// thread of its own, or it would stay a zombie until the application ends.
#[cfg(not(target_arch = "wasm32"))]
fn opened_by(mut opener: std::process::Command) -> Result<(), String> {
    let mut child = opener.spawn().map_err(|why| format!("nothing would open the link ({why})"))?;
    let (answer, answered) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // Whoever asked may have stopped waiting.
        let _ = answer.send(child.wait());
    });
    match answered.recv_timeout(OPENER_ANSWERS_IN) {
        Ok(Ok(ended)) if !ended.success() => Err(format!("nothing would open the link ({ended})")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An opener that says it could not open a link is believed, one that
    /// did or is at it still is not waited for, and one that is not there is
    /// said.
    #[cfg(unix)]
    #[test]
    fn how_the_opener_ended_is_what_is_said() {
        let running = |script: &str| {
            let mut command = std::process::Command::new("sh");
            command.args(["-c", script]);
            opened_by(command)
        };
        assert_eq!(running("exit 0"), Ok(()));
        let started = std::time::Instant::now();
        assert_eq!(running("sleep 5; exit 3"), Ok(()));
        assert!(started.elapsed() < std::time::Duration::from_secs(4), "it was waited for");
        let refused = running("exit 3").unwrap_err();
        assert!(refused.contains("nothing would open the link") && refused.contains('3'));
        assert!(opened_by(std::process::Command::new("no-such-opener")).is_err());
    }

    /// The update button's page, the repository and its issues are
    /// admitted, and nothing else is: not the rest of GitHub, and not the
    /// site the welcome screen used to link to.
    #[test]
    fn only_the_release_page_the_repository_and_its_issues_may_be_opened() {
        assert!(may_be_opened(RELEASE_PAGE), "the update button would be refused: {RELEASE_PAGE}");
        assert!(may_be_opened(REPOSITORY), "the repository link would be refused");
        assert!(may_be_opened(ISSUES), "the issue tracker would be refused");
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
