// SPDX-License-Identifier: AGPL-3.0-only

//! A status line is a refusal because it was made one, and nothing asks its
//! words (issue 536).

use super::status::Status;
use super::test_support::*;
use super::*;
use crate::message::DesignerMessage;

/// The words "could not" decided it: a refusal without them was not coloured
/// as one, and a success with them would have been.
#[test]
fn a_refusal_is_one_however_it_is_worded() {
    let mut app = app();
    app.status = Status::refused("a body holds 16 layers at most");
    assert!(app.status_line().1, "a refusal is not drawn as one");
    app.status = Status::told("opened could not.hani, a sculpt not exported yet");
    assert!(!app.status_line().1, "a success is drawn as a refusal");
}

/// What a tool asks for is drawn in the bar over a refusal, and not in its
/// colour.
#[test]
fn a_prompt_over_a_refusal_is_not_drawn_as_one() {
    let mut app = app();
    update(&mut app, Message::Measure(crate::message::MeasureMessage::Armed(true)));
    app.status = Status::refused("no room for b");
    let (shown, refused) = app.status_line();
    assert!(!shown.is_empty() && shown != "no room for b", "no prompt is up: {shown}");
    assert!(!refused, "the prompt is drawn as a refusal: {shown}");
}

/// What came of something is said as what was done or as a refusal, by which
/// it was.
#[test]
fn what_did_not_come_off_is_a_refusal() {
    assert!(!Status::from(Ok::<_, String>("saved a.hani")).is_a_refusal());
    assert!(Status::from(Err::<String, _>("no room for a.hani")).is_a_refusal());
}

/// Asked of the application, by what a person does, where the words have no
/// "could not" in them.
#[test]
fn what_was_asked_for_and_not_got_is_a_refusal() {
    type Ask = fn(&mut Hani);
    let asks: [(&str, Ask); 5] = [
        ("nothing to undo", |app| update(app, Message::Undo)),
        ("cannot delete the last body", |app| {
            update(app, Message::Outliner(OutlinerMessage::Deleted))
        }),
        ("carries no mask", |app| update(app, Message::Mask(MaskMessage::Cleared))),
        ("give the paint a name first", |app| {
            update(app, Message::Designer(DesignerMessage::New));
            update(app, Message::Designer(DesignerMessage::Save));
        }),
        ("only one body is drawn", |app| app.toggle_explode()),
    ];
    for (says, ask) in asks {
        let mut app = app();
        ask(&mut app);
        assert!(app.status.contains(says), "{says}: {}", app.status);
        assert!(app.status_line().1, "{} is not drawn as a refusal", app.status);
    }
    // The second time it is so already, which is no refusal either.
    let mut app = app();
    for _ in 0..2 {
        update(&mut app, Message::Mask(MaskMessage::AllApplied));
        assert!(!app.status.is_empty() && !app.status_line().1, "{}", app.status);
    }
    assert!(app.status.contains("already"), "{}", app.status);
}

#[test]
fn lines_put_together_are_a_refusal_if_one_of_them_is() {
    let told = || Status::told("saved a.hani");
    let refused = || Status::refused("no room for b");
    let joined = Status::joined([told(), Status::default(), refused()]);
    assert_eq!(joined, "saved a.hani; no room for b");
    assert!(joined.is_a_refusal());
    assert!(!Status::joined([told(), told()]).is_a_refusal());
    assert!(Status::joined([]).is_none());
    assert!(refused().and(", yet").is_a_refusal() && !told().and(", now").is_a_refusal());
}

/// The same words written again are another line: what remembers one, to take
/// it back or to write over it, leaves the other.
#[test]
fn a_line_is_itself_and_not_its_words() {
    let line = Status::told("resampling 10%");
    assert!(line.is(&line.clone()));
    assert!(!line.is(&Status::told("resampling 10%")));
    assert!(Status::default().is(&Status::told("")) && !line.is(&Status::default()));
}

/// What waits for a save is taken off the line alone: what was said before it
/// is there still, and is still the failure it was.
#[test]
fn that_something_waits_is_taken_off_a_failure_and_leaves_it_one() {
    let mut app = app();
    let failed = Status::refused("could not save a.hani: no room");
    for noted_after in [false, true] {
        app.status = failed.clone();
        app.saves.failure_said = Some(failed.clone());
        app.say_that_it_waits("waits for b.hani");
        if noted_after {
            app.saves.failure_said = Some(app.status.clone());
        }
        assert_eq!(app.status, "could not save a.hani: no room; waits for b.hani");
        assert!(app.status_line().1, "a failure with more said after it is not drawn as one");
        app.take_back_that_it_waits();
        assert!(app.status.is(&failed), "{}", app.status);
        assert!(app.saves.say_a_failure_in(&app.status), "nobody knows it for the failure");
    }
}

/// What was said since is not taken off with it.
#[test]
fn what_is_said_after_that_something_waits_is_left() {
    let mut app = app();
    app.status = Status::told("saved a.hani");
    app.say_that_it_waits("waits for b.hani");
    let since = Status::refused("no room for c");
    app.status = since.clone();
    app.take_back_that_it_waits();
    assert!(app.status.is(&since), "{}", app.status);
}

/// Who asks the words of a status line in `code`: what comes after a read of them asks
/// something.
fn who_asks_the_words(code: &str) -> Vec<String> {
    let code = on_one_line(code);
    let mut found = Vec::new();
    // Written into other words first, with `format!`.
    for read in READS.into_iter().chain([",self.status)", ",app.status)"]) {
        for (at, _) in code.match_indices(read) {
            let after = &code[at + read.len()..];
            if ["==", "!=", ".", "[", "asstr"].iter().any(|asks| after.starts_with(asks)) {
                found.push(code[at..].chars().take(read.len() + 30).collect());
            }
        }
    }
    found
}

/// `code` wherever its lines are broken.
fn on_one_line(code: &str) -> String {
    code.split_whitespace().collect()
}

/// Whether `code` comes by the words at all, whatever it does with them.
fn reads_the_words(code: &str) -> bool {
    let code = on_one_line(code);
    ["status.words()", "status.to_string()", "status_line()", "status_shown()"]
        .iter()
        .any(|read| code.contains(read))
}

/// How the application comes by the words of the status line.
const READS: [&str; 4] =
    ["status.words()", "status.to_string()", "status_line().0", "status_shown().0"];

/// The files that come by the words as text: to draw them, for the bug report,
/// for the name of an undo and for what an export came to. Another is asked to
/// be written here, since what is done with the words once they are in a
/// variable is not seen by [`who_asks_the_words`].
const READERS: [&str; 5] =
    ["app/cards.rs", "app/diagnostics.rs", "app/exporting.rs", "app/outliner.rs", "app/said.rs"];

#[test]
fn nothing_is_decided_by_the_words_of_a_status() {
    let code = crate::ui::tests::application_code();
    assert!(code.len() > 100, "the scan found only {} files", code.len());
    let mut readers = Vec::new();
    for (file, code) in code {
        let file = file.to_string_lossy().replace('\\', "/");
        let found = who_asks_the_words(&code);
        assert!(found.is_empty(), "{file}: ask the kind, or `Status::is`: {found:?}");
        if reads_the_words(&code) {
            readers.push(file.split("/src/").last().unwrap_or(&file).to_string());
        }
    }
    readers.sort();
    assert_eq!(readers, READERS, "who reads the words of the status line");
    for asks in [
        "if self.status.words().contains(\"could not\") {}",
        "if self.status\n    .to_string()\n    .starts_with(\"no\") {}",
        "if app.status.words() == READING {}",
        "let failed = self.status_shown().0.contains(\"could not\");",
        "if format!(\"{}\", self.status).contains(\"could not\") {}",
    ] {
        assert_eq!(who_asks_the_words(asks).len(), 1, "not seen: {asks}");
    }
    for reads in [
        "let words = self.status\n    .words();",
        "let words = self.status.to_string();",
        "let (words, _) = self.status_line();",
    ] {
        assert!(reads_the_words(reads), "not seen: {reads}");
    }
}
