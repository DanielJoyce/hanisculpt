// SPDX-License-Identifier: AGPL-3.0-only

//! The crash net this build refuses, by every road it can stay at its name
//! (issue 535): it is never written over, the start says where the
//! autosave goes instead, the next start offers what it should, and a
//! crash's line does not hide any of it.

use super::test_support::*;
use super::*;
use hani_core::testing::assert_file_holds;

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
    net.with_file_name("autosave-2.hani")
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

    assert_file_holds(&net, &bytes, "the refused net was written over");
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
    saver.net = crate::app::net::Net::at(net.clone());
    saver.write_autosave();
    let mut damaged = std::fs::read(&net).expect("the autosave should be there");
    damaged.extend_from_slice(b"HANIXXXX");
    damaged.extend_from_slice(&0u64.to_le_bytes());
    std::fs::write(&net, &damaged).expect("write failed");
    drop(saver);
    take_every_aside_name(&net);

    let mut app = app_over(places);
    assert_eq!(app.status, "an autosave from a previous session is in File > Recover");
    update(&mut app, Message::Document(DocumentMessage::RecoverAutosave));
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

    assert_file_holds(&net, &damaged, "the refused net was written over");
    assert!(reads(&beside(&net)), "the autosave was not written beside it");
}

/// Close `folder` to writing, or say why the test cannot ask what it asks.
#[cfg(unix)]
fn close(folder: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o555)).expect("chmod");
    if std::fs::write(folder.join("probe"), b"").is_ok() {
        // Root writes in a folder marked read-only, and there is nothing
        // for the test to ask then.
        eprintln!("skipped: a folder marked read-only is written here (run as root?)");
        return false;
    }
    true
}

/// A state folder that cannot be written: the refused net cannot be set
/// aside, is not offered as if it could be recovered, and the start does not
/// say that the autosave is written anywhere. By both roads a folder
/// refuses: the rename refused, and every name taken (which a folder that
/// cannot be written answers first).
#[cfg(unix)]
#[test]
fn a_net_refused_in_a_folder_that_cannot_be_written_is_not_offered() {
    for names_taken in [false, true] {
        let scratch = Scratch::new(&format!("net-read-only-folder-{names_taken}"));
        let places = scratch.places();
        let (net, bytes) = refused_net(&places);
        if names_taken {
            take_every_aside_name(&net);
        }
        if !close(net.parent().expect("a folder")) {
            return;
        }

        let mut app = app_over(places);
        assert_eq!(
            app.status,
            format!(
                "an autosave from a previous session could not be read; left as {}; autosave is off",
                crate::files::shown_path(&net),
            ),
            "every name taken: {names_taken}"
        );
        assert_eq!((app.net.written(), app.net.read()), (None, None));
        assert!(!app.offers_a_net(), "a net known unreadable is offered by File > Recover");
        stroke_and_autosave(&mut app);
        assert_file_holds(&net, &bytes, "the refused net was written over");
        assert!(!beside(&net).exists(), "something was written beside it");
    }
}

/// A state folder that cannot be written, with a refused net at the net's
/// name and one that reads beside it: the one that reads is offered and
/// recovered, and nothing is said to be written, or is.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_offers_the_net_that_reads_and_writes_none() {
    let scratch = Scratch::new("net-read-only-beside");
    let places = scratch.places();
    let (net, bytes) = refused_net(&places);
    let mut saver = app_with_unsaved_work();
    saver.net = super::net::Net::at(beside(&net));
    saver.write_autosave();
    let written = std::fs::read(beside(&net)).expect("the net beside");
    drop(saver);
    if !close(net.parent().expect("a folder")) {
        return;
    }

    let mut app = app_over(places);
    assert_eq!(
        app.status,
        format!(
            "an autosave from a previous session could not be read; left as {}; autosave is off; \
             an autosave from a previous session is in File > Recover",
            crate::files::shown_path(&net),
        )
    );
    assert!(app.offers_a_net());
    update(&mut app, Message::Document(DocumentMessage::RecoverAutosave));
    assert_eq!(app.status, "recovered the autosave; save it somewhere");
    stroke_and_autosave(&mut app);
    assert_file_holds(&net, &bytes, "the refused net was written over");
    assert_file_holds(&beside(&net), &written, "the net beside was written");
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
    assert!(!app.offers_a_net(), "a net that will not open is offered by File > Recover");
    stroke_and_autosave(&mut app);

    std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o600)).expect("chmod");
    assert_file_holds(&kept, &bytes, "the kept net is not the bytes that were");
    assert!(reads(&net), "the autosave was not written at the net's name, now free");
}

/// After a crash, the line that says where an unreadable net was kept is
/// said with the crash's and a rack's, and not in place of them.
#[test]
fn a_rack_a_crash_and_a_net_unread_are_all_said_at_start() {
    let scratch = Scratch::new("net-and-crash");
    let places = scratch.places();
    let (net, _) = refused_net(&places);
    let report = crate::crash::report_path(&places).expect("a crash report's place");
    std::fs::write(&report, "message:\n  boom\n").expect("write failed");

    // And a rack that would not read, whose words come first (issue 478).
    let racks = places.data_file("racks").expect("a folder of racks");
    std::fs::create_dir_all(racks.join("Broken.rack")).expect("a folder in a rack's place");

    let app = app_over(places);
    assert_eq!(
        app.status,
        format!(
            "the rack file Broken.rack could not be read; the last session crashed: Help > Report a bug opens an issue for it; \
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

    // Every name still taken. The net beside is offered, and this session
    // writes at the name after it (issue 558).
    let mut second = app_over(places.clone());
    assert_eq!(
        second.status,
        format!(
            "an autosave from a previous session could not be read; left as {}; autosaving to {}; \
             an autosave from a previous session is in File > Recover",
            crate::files::shown_path(&net),
            crate::files::shown_path(&net.with_file_name("autosave-3.hani"))
        )
    );
    update(&mut second, Message::Document(DocumentMessage::RecoverAutosave));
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
    assert_file_holds(&freed, &bytes, "the net set aside, or the one beside it");
    assert_file_holds(&beside(&net), &written, "the net set aside, or the one beside it");
    update(&mut third, Message::Document(DocumentMessage::RecoverAutosave));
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
    app.net = super::net::Net::off();
    let linked = |from: &std::path::Path, to: &std::path::Path| {
        std::fs::hard_link(from, to)?;
        let refused = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        Ok(crate::files::SetAside::Linked(refused))
    };
    let settled = super::net::settle(
        net.parent().expect("a folder"),
        super::net::Net::off(),
        super::net::look,
        linked,
    );
    let kept = net.with_file_name("autosave-unreadable-1.hani");
    assert_eq!(
        settled.said_at_start(),
        format!(
            "an autosave from a previous session could not be read; kept as {}; autosaving to {}",
            crate::files::shown_path(&kept),
            crate::files::shown_path(&beside(&net))
        )
    );
    app.net = settled.net;
    stroke_and_autosave(&mut app);

    assert_eq!(
        std::fs::read(&net).ok(),
        Some(bytes.clone()),
        "the net at its name was written over"
    );
    assert_file_holds(&kept, &bytes, "the kept copy is not the net");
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

    press(&mut app, centre_of_viewport());
    release(&mut app);
    interval_and_pause_gone_by(&mut app);
    let long_ago = app.last_autosave;
    update(&mut app, Message::Wake);
    assert_file_holds(&net, &bytes, "the refused net was written over");
    assert_eq!(app.net.written(), Some(beside(&net).as_path()));
    assert!(app.last_autosave > long_ago, "it is settled again on every frame after");

    app.write_autosave();
    assert_file_holds(&net, &bytes, "the refused net was written over");
    assert!(reads(&beside(&net)), "the autosave was not written beside it");
}

/// A link at either of the net's names, to a project of somebody's that
/// reads: it is refused without being followed, set aside as a link, never
/// offered, and never written through. The project it names is as it was
/// after a start, an autosave, a link put at the name during the session
/// and the timer's next look, and a second start.
#[cfg(unix)]
#[test]
fn a_link_at_a_nets_name_is_not_written_through() {
    let scratch = Scratch::new("net-link");
    let places = scratch.places();
    let net = places.state_file("autosave.hani").expect("a state folder");
    std::fs::create_dir_all(net.parent().expect("a folder")).expect("the state folder");
    let theirs = scratch.join("theirs.hani");
    app_with_unsaved_work().save_project(&theirs);
    let bytes = std::fs::read(&theirs).expect("the fixture saved nothing");
    std::os::unix::fs::symlink(&theirs, &net).expect("a link");
    std::os::unix::fs::symlink(&theirs, beside(&net)).expect("a link");
    let aside = |number: u32| net.with_file_name(format!("autosave-unreadable-{number}.hani"));

    let mut first = app_over(places.clone());
    assert_eq!(
        first.status,
        format!(
            "an autosave from a previous session is a link; kept as {}; \
             an autosave from a previous session is a link; kept as {}",
            crate::files::shown_path(&aside(1)),
            crate::files::shown_path(&aside(2)),
        )
    );
    assert!(!first.offers_a_net(), "a link is offered by File > Recover");
    for kept in [aside(1), aside(2)] {
        let data = std::fs::symlink_metadata(&kept).expect("the link kept");
        assert!(data.is_symlink(), "{} is not the link", kept.display());
    }
    stroke_and_autosave(&mut first);
    assert_file_holds(&theirs, &bytes, "written through a link");

    // A link put at the name during the session, where the timer looks.
    std::fs::remove_file(&net).expect("the session's net");
    std::os::unix::fs::symlink(&theirs, &net).expect("a link");
    first.write_autosave();
    assert_file_holds(&theirs, &bytes, "written through a link");
    drop(first);

    let second = app_over(places);
    assert!(!second.offers_a_net(), "a link is offered by File > Recover");
    assert!(
        !std::fs::symlink_metadata(&net).is_ok_and(|data| data.is_symlink()),
        "a link was left at the net's name"
    );
    assert_file_holds(&theirs, &bytes, "written through a link");
}

/// An autosave an older build wrote is said to be that, not to be damaged:
/// it is whole, and the build before still opens it. It is one of this
/// build's with either of its version numbers put back by one, which is what
/// an older build's file differs by where it is read. It is kept to the byte
/// and not offered.
#[test]
fn an_older_builds_autosave_is_said_to_be_older() {
    // Bytes 8..10 are the container's version and 10..12 the field's.
    for at in [8, 10] {
        let scratch = Scratch::new("net-older");
        let places = scratch.places();
        let net = places.state_file("autosave.hani").expect("a state folder");
        std::fs::create_dir_all(net.parent().expect("a folder")).expect("the state folder");
        app_with_unsaved_work().save_project(&net);
        let mut bytes = std::fs::read(&net).expect("the fixture saved nothing");
        let version = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        bytes[at..at + 2].copy_from_slice(&(version - 1).to_le_bytes());
        std::fs::write(&net, &bytes).expect("write failed");

        let app = app_over(places);
        let kept = net.with_file_name("autosave-unreadable-1.hani");
        assert_eq!(
            app.status,
            format!(
                "an autosave from a previous session was made by an older build; kept as {}",
                crate::files::shown_path(&kept)
            )
        );
        assert_file_holds(&kept, &bytes, "the kept copy is not the net");
        assert!(!app.offers_a_net(), "a net this build cannot open is offered");
    }
}

/// A net whose own name stays after a copy is kept (`SetAside::Linked`) is
/// known for that copy at the next start, and the next: one name, and the
/// same words, over three starts.
#[test]
fn a_net_kept_and_left_at_its_name_is_kept_once_over_three_starts() {
    let scratch = Scratch::new("net-kept-once");
    let (net, bytes) = refused_net(&scratch.places());
    let linked = |from: &std::path::Path, to: &std::path::Path| {
        std::fs::hard_link(from, to)?;
        let refused = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        Ok(crate::files::SetAside::Linked(refused))
    };
    let kept = net.with_file_name("autosave-unreadable-1.hani");
    for start in 1..=3 {
        let settled = super::net::settle(
            net.parent().expect("a folder"),
            super::net::Net::off(),
            super::net::look,
            linked,
        );
        assert_eq!(
            settled.said_at_start(),
            format!(
                "an autosave from a previous session could not be read; kept as {}; autosaving to {}",
                crate::files::shown_path(&kept),
                crate::files::shown_path(&beside(&net))
            ),
            "start {start}"
        );
    }
    assert_file_holds(&kept, &bytes, "the net set aside, or the one beside it");
    for number in 2..=3 {
        let another = net.with_file_name(format!("autosave-unreadable-{number}.hani"));
        assert!(!another.exists(), "the one net was kept again as {}", another.display());
    }
}

/// Recover meets a net offered at the start that will not open since (mode
/// 000): it is refused, kept, and said to be, and the autosave goes on at
/// this session's name, never over it.
#[cfg(unix)]
#[test]
fn a_net_that_will_not_open_at_recover_is_kept_and_said_to_be() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new("net-recover-will-not-open");
    let places = scratch.places();
    let net = places.state_file("autosave.hani").expect("a state folder");
    let mut saver = app_with_unsaved_work();
    saver.net = super::net::Net::at(net.clone());
    saver.write_autosave();
    let bytes = std::fs::read(&net).expect("the autosave should be there");
    drop(saver);

    let mut app = app_over(places);
    assert_eq!(app.status, "an autosave from a previous session is in File > Recover");
    std::fs::set_permissions(&net, std::fs::Permissions::from_mode(0o000)).expect("chmod");
    if std::fs::File::open(&net).is_ok() {
        eprintln!("skipped: a file of mode 000 opens here (run as root?)");
        return;
    }
    update(&mut app, Message::Document(DocumentMessage::RecoverAutosave));
    let kept = net.with_file_name("autosave-unreadable-1.hani");
    let tail = format!("; kept as {}", crate::files::shown_path(&kept));
    assert!(
        app.status.starts_with("could not open ") && app.status.ends_with(&tail),
        "the refusal said: {}",
        app.status
    );
    stroke_and_autosave(&mut app);
    std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o600)).expect("chmod");
    assert_file_holds(&kept, &bytes, "the kept net is not the bytes that were");
    // This session's net stays where it was written since the start
    // (issue 558).
    assert!(reads(&beside(&net)), "the autosave was not written at this session's name");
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
