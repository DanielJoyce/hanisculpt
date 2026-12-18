// SPDX-License-Identifier: AGPL-3.0-only

//! The crash net this build refuses, by every road it can stay at its name
//! (issue 535): it is never written over, the start says where the
//! autosave goes instead, the next start offers what it should, and a
//! crash's line does not hide any of it.

use super::test_support::*;
use super::*;

/// Bytes no build reads as a project, at the net's name in `places`.
fn refused_net(places: &crate::paths::Places) -> (std::path::PathBuf, Vec<u8>) {
    let net = places.state_file("autosave.hani").expect("a test's places have a state folder");
    std::fs::create_dir_all(net.parent().expect("a folder")).expect("the state folder");
    let bytes = b"not a project".to_vec();
    std::fs::write(&net, &bytes).expect("write failed");
    (net, bytes)
}

/// Every name a refused net is set aside under, taken.
fn take_every_aside_name(net: &std::path::Path) {
    for number in 1..100 {
        let name = net.with_file_name(format!("autosave-unreadable-{number}.hani"));
        std::fs::write(name, b"kept before").expect("write failed");
    }
}

/// A stroke, and the autosave it makes due.
fn stroke_and_autosave(app: &mut Hani) {
    press(app, centre_of_viewport());
    release(app);
    assert!(app.unsaved, "the stroke made nothing to autosave");
    app.write_autosave();
}

fn beside(net: &std::path::Path) -> std::path::PathBuf {
    net.with_file_name("autosave-beside.hani")
}

fn reads(path: &std::path::Path) -> bool {
    std::fs::read(path).is_ok_and(|bytes| hani_core::project::read(&mut bytes.as_slice()).is_ok())
}

/// The road the ticket was opened on, at start: every name a refused net is
/// set aside under is taken, so it stays at its name, and the autosave
/// writes beside it.
#[test]
fn a_net_refused_at_start_with_every_name_taken_is_not_written_over() {
    let scratch = Scratch::new("net-names-taken");
    let places = scratch.places();
    let (net, bytes) = refused_net(&places);
    take_every_aside_name(&net);

    let mut app = app_over(places);
    assert_eq!(
        app.status,
        format!(
            "an autosave from a previous session could not be read; left as {}; autosaving to {}",
            crate::files::shown_path(&net),
            crate::files::shown_path(&beside(&net))
        )
    );
    stroke_and_autosave(&mut app);

    assert_eq!(std::fs::read(&net).ok(), Some(bytes), "the refused net was written over");
    assert!(reads(&beside(&net)), "the autosave was not written beside it");
}

/// The road the ticket was opened on, at Recover: a net whose outline reads
/// and whose sections do not is offered, refused by Recover's whole read,
/// and cannot be set aside.
#[test]
fn a_net_recover_refuses_with_every_name_taken_is_not_written_over() {
    let scratch = Scratch::new("net-recover-names-taken");
    let places = scratch.places();
    let net = places.state_file("autosave.hani").expect("a state folder");
    let mut saver = app_with_unsaved_work();
    saver.net = crate::app::net::Net::At(net.clone());
    saver.write_autosave();
    let mut damaged = std::fs::read(&net).expect("the autosave should be there");
    damaged.extend_from_slice(b"HANIXXXX");
    damaged.extend_from_slice(&0u64.to_le_bytes());
    std::fs::write(&net, &damaged).expect("write failed");
    take_every_aside_name(&net);

    let mut app = app_over(places);
    assert_eq!(app.status, "an autosave from a previous session is in File > Recover");
    update(&mut app, Message::RecoverAutosave);
    let tail = format!(
        "; left as {}; autosaving to {}",
        crate::files::shown_path(&net),
        crate::files::shown_path(&beside(&net))
    );
    assert!(
        app.status.starts_with("could not read ") && app.status.ends_with(&tail),
        "the refusal said: {}",
        app.status
    );
    stroke_and_autosave(&mut app);

    assert_eq!(std::fs::read(&net).ok(), Some(damaged), "the refused net was written over");
    assert!(reads(&beside(&net)), "the autosave was not written beside it");
}

/// A state folder that cannot be written: the refused net cannot be set
/// aside, and is not offered as if it could be recovered.
#[cfg(unix)]
#[test]
fn a_net_refused_in_a_folder_that_cannot_be_written_is_not_offered() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("net-read-only-folder");
    let places = scratch.places();
    let (net, bytes) = refused_net(&places);
    let folder = net.parent().expect("a folder").to_path_buf();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).expect("chmod");
    if std::fs::write(folder.join("probe"), b"").is_ok() {
        // Root writes in a folder marked read-only, and there is nothing
        // for this test to ask then.
        eprintln!("skipped: a folder marked read-only is written here (run as root?)");
        return;
    }

    let mut app = app_over(places);
    assert_eq!(
        app.status,
        format!(
            "an autosave from a previous session could not be read; left as {}; autosaving to {}",
            crate::files::shown_path(&net),
            crate::files::shown_path(&beside(&net))
        )
    );
    assert!(!app.has_autosave(), "a net known unreadable is offered by File > Recover");
    stroke_and_autosave(&mut app);
    assert_eq!(std::fs::read(&net).ok(), Some(bytes), "the refused net was written over");
}

/// A net that is there and will not open (mode 000) is refused, not taken
/// for one that reads: it is set aside with its mode, and not offered.
#[cfg(unix)]
#[test]
fn a_net_that_will_not_open_is_kept_and_not_offered() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("net-will-not-open");
    let places = scratch.places();
    let (net, bytes) = refused_net(&places);
    std::fs::set_permissions(&net, std::fs::Permissions::from_mode(0o000)).expect("chmod");
    if std::fs::File::open(&net).is_ok() {
        eprintln!("skipped: a file of mode 000 opens here (run as root?)");
        return;
    }

    let mut app = app_over(places);
    let kept = net.with_file_name("autosave-unreadable-1.hani");
    assert_eq!(
        app.status,
        format!(
            "an autosave from a previous session could not be opened; kept as {}",
            crate::files::shown_path(&kept)
        )
    );
    assert!(!app.has_autosave(), "a net that will not open is offered by File > Recover");
    stroke_and_autosave(&mut app);

    std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o600)).expect("chmod");
    assert_eq!(std::fs::read(&kept).ok(), Some(bytes), "the kept net is not the bytes that were");
    assert!(reads(&net), "the autosave was not written at the net's name, now free");
}

/// After a crash, the line that says where an unreadable net was kept is
/// said with the crash's, and not in place of it.
#[test]
fn a_crash_and_an_unreadable_net_are_both_said_at_start() {
    let scratch = Scratch::new("net-and-crash");
    let places = scratch.places();
    let (net, _) = refused_net(&places);
    let report = crate::crash::report_path(&places).expect("a crash report's place");
    std::fs::write(&report, "message:\n  boom\n").expect("write failed");

    let app = app_over(places);
    assert_eq!(
        app.status,
        format!(
            "the last session crashed: Help > Report a bug opens an issue for it; \
             an autosave from a previous session could not be read; kept as {}",
            crate::files::shown_path(&net.with_file_name("autosave-unreadable-1.hani"))
        )
    );
    assert!(app.crashed_last_session);
}

/// The next start after a session that wrote beside a refused net: while
/// the net still cannot be set aside, the net beside it is offered; once it
/// can, it is set aside and the net beside it is offered still. Neither is
/// lost, and the autosave goes on where the offered one is.
#[test]
fn the_next_start_offers_the_net_written_beside() {
    let scratch = Scratch::new("net-next-start");
    let places = scratch.places();
    let (net, bytes) = refused_net(&places);
    take_every_aside_name(&net);
    let mut first = app_over(places.clone());
    stroke_and_autosave(&mut first);
    let written = std::fs::read(beside(&net)).expect("the net beside");
    drop(first);

    // Every name still taken.
    let mut second = app_over(places.clone());
    assert_eq!(
        second.status,
        format!(
            "an autosave from a previous session could not be read; left as {}; autosaving to {}; \
             an autosave from a previous session is in File > Recover",
            crate::files::shown_path(&net),
            crate::files::shown_path(&beside(&net))
        )
    );
    update(&mut second, Message::RecoverAutosave);
    assert_eq!(second.status, "recovered the autosave; save it somewhere");
    drop(second);

    // A name made free: the refused net goes there, and the one beside is
    // what is offered.
    let freed = net.with_file_name("autosave-unreadable-7.hani");
    std::fs::remove_file(&freed).expect("remove failed");
    let mut third = app_over(places);
    assert_eq!(
        third.status,
        format!(
            "an autosave from a previous session could not be read; kept as {}; \
             an autosave from a previous session is in File > Recover",
            crate::files::shown_path(&freed)
        )
    );
    assert_eq!(std::fs::read(&freed).ok(), Some(bytes));
    assert_eq!(std::fs::read(beside(&net)).ok(), Some(written));
    update(&mut third, Message::RecoverAutosave);
    assert_eq!(third.status, "recovered the autosave; save it somewhere");
}

/// A net linked under a kept name whose own name cannot be taken away (a
/// folder whose sticky bit keeps another's names, a name marked not to be
/// removed) is kept, and said to be, and is still at its name: the
/// autosave writes beside it. Hard to bring about on a disk without root,
/// so the link that reports its removal refused is given to `settle`.
#[test]
fn a_net_whose_name_stays_after_it_is_kept_is_not_written_over() {
    let scratch = Scratch::new("net-name-stays");
    let mut app = app_over(scratch.places());
    let (net, bytes) = refused_net(&scratch.places());
    let linked = |from: &std::path::Path, to: &std::path::Path| {
        std::fs::hard_link(from, to)?;
        let refused = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        Ok(crate::files::SetAside::Linked(refused))
    };
    let settled = super::net::settle(net.parent().expect("a folder"), super::net::look, linked);
    let kept = net.with_file_name("autosave-unreadable-1.hani");
    assert_eq!(
        settled.said_at_start(),
        Some(format!(
            "an autosave from a previous session could not be read; kept as {}; autosaving to {}",
            crate::files::shown_path(&kept),
            crate::files::shown_path(&beside(&net))
        ))
    );
    app.net = settled.net;
    stroke_and_autosave(&mut app);

    assert_eq!(
        std::fs::read(&net).ok(),
        Some(bytes.clone()),
        "the net at its name was written over"
    );
    assert_eq!(std::fs::read(&kept).ok(), Some(bytes), "the kept copy is not the net");
    assert!(reads(&beside(&net)), "the autosave was not written beside it");
}

/// The timer asks too: a refused net put at the name after the start (by
/// another copy running, or an older build) is not written over. It is
/// settled again, and the next autosave goes where that says.
#[test]
fn a_net_refused_after_the_start_is_not_written_over_by_the_timer() {
    let scratch = Scratch::new("net-after-start");
    let mut app = app_over(scratch.places());
    assert_eq!(app.status, "", "nothing was there to say at the start");
    let (net, bytes) = refused_net(&scratch.places());
    take_every_aside_name(&net);

    stroke_and_autosave(&mut app);
    assert_eq!(std::fs::read(&net).ok(), Some(bytes.clone()), "the refused net was written over");
    assert_eq!(app.net, super::net::Net::Beside(beside(&net)));

    app.write_autosave();
    assert_eq!(std::fs::read(&net).ok(), Some(bytes), "the refused net was written over");
    assert!(reads(&beside(&net)), "the autosave was not written beside it");
}

/// No folder is left behind: one whose leave to write a test took away,
/// with a file of mode 000 in it, is taken away with the rest when the
/// test ends, as the tests above leave theirs.
#[cfg(unix)]
#[test]
fn a_folder_a_test_closed_is_not_left_behind() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("net-left-behind");
    let folder = scratch.join("state");
    std::fs::create_dir_all(&folder).expect("a folder");
    let net = folder.join("autosave.hani");
    std::fs::write(&net, b"not a project").expect("write failed");
    std::fs::set_permissions(&net, std::fs::Permissions::from_mode(0o000)).expect("a mode");
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o500)).expect("a mode");
    let path = scratch.to_path_buf();
    drop(scratch);
    assert!(std::fs::symlink_metadata(&path).is_err(), "{} was left behind", path.display());
}
