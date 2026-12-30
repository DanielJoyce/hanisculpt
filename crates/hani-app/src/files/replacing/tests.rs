// SPDX-License-Identifier: AGPL-3.0-only

//! The one writer's rules, each on a file of its own: the bytes are whole,
//! a failure leaves the old file, links, the mode, and the sweep.

use super::*;
use hani_core::testing::Scratch;

/// The names in `folder`, sorted.
fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Write `bytes` at `path` by the streaming front.
fn replace(path: &Path, links: Links, bytes: &[u8]) -> std::io::Result<()> {
    let mut replacement = Replacement::begin(path, links)?;
    replacement.write_all(bytes)?;
    replacement.finish()
}

/// A file written replacing is the new one, whole, and nothing is left
/// beside it; one written where there was none, in a folder not made yet,
/// is there.
#[test]
fn a_file_written_replacing_is_the_new_one_whole() {
    let folder = Scratch::new("replacing-whole");
    let path = folder.join("Inks.rack");
    std::fs::write(&path, "the old one").unwrap();
    write_replacing(&path, b"the new one").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "the new one");
    let deeper = folder.join("not yet").join("Skin.rack");
    write_replacing(&deeper, b"made").unwrap();
    assert_eq!(std::fs::read_to_string(&deeper).unwrap(), "made");
    assert_eq!(names_in(&folder), ["Inks.rack", "not yet"], "something was left beside");
}

/// A write that fails leaves the old file as it was, byte for byte, and no
/// part, and says which file by its name and not its folder. It is made to
/// fail by folders where the parts go, which fails for root as it does
/// for anyone, as a folder made read-only would not.
#[test]
fn a_write_that_fails_leaves_the_old_file_whole() {
    let folder = Scratch::new("replacing-failing");
    let path = folder.join("Inks.rack");
    std::fs::write(&path, "the old one").unwrap();
    let _blocked = InTheWay::of(&path);
    let why = write_replacing(&path, b"the new one").unwrap_err();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "the old one");
    assert!(why.starts_with("Inks.rack: "), "{why}");
    assert!(!why.contains(&*folder.to_string_lossy()), "{why}");
    // Every slot was taken, and the last part in the way is named.
    let last = Part { process: this_process(), thread: this_thread(), slot: SLOTS - 1 };
    assert!(why.contains(&format!(": {} is in the way: ", last.name())), "{why}");
}

/// Windows says "access denied" both of a new file where a folder stands
/// and of one in a folder that cannot be written. The first is a part in
/// the way: it is passed over, and the last one is named when every slot is
/// taken. The second names the folder, once, though a part made earlier
/// stands in it.
#[test]
fn a_part_in_the_way_is_told_from_a_folder_that_cannot_be_written() {
    let folder = Scratch::new("replacing-denied");
    let path = folder.join("Inks.rack");
    let as_windows = |part: &Path| {
        if part.exists() {
            return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        }
        std::fs::File::create_new(part)
    };
    let slot = |slot| Part { process: this_process(), thread: this_thread(), slot };

    // Something at the first slot alone: the second is taken.
    std::fs::create_dir(part_of(&path)).unwrap();
    let (file, part, _held) = open_part_by(&path, as_windows).unwrap();
    assert_eq!(part, path.with_file_name(slot(1).name()));
    drop((file, _held));
    std::fs::remove_file(&part).unwrap();

    // At every slot: the last is named, and the folder is not blamed.
    let blocked = InTheWay::of(&path);
    let refused = open_part_by(&path, as_windows).unwrap_err();
    assert_eq!(refused.kind(), std::io::ErrorKind::AlreadyExists);
    let refused = refused.to_string();
    assert!(
        refused.starts_with(&format!("{} is in the way: ", slot(SLOTS - 1).name())),
        "{refused}"
    );
    drop(blocked);

    // At none, and refused all the same: it is the folder.
    let shut = |_: &Path| Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
    let refused = open_part_by(&path, shut).unwrap_err();
    assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied);
    let refused = refused.to_string();
    let named = folder.file_name().unwrap().to_string_lossy();
    let blames = format!("the folder {named} cannot be written: ");
    assert!(refused.starts_with(&blames), "{refused}");
}

/// Two files of the same bytes are two files, and a hard link to one is
/// that one, on every system: what tells a net already kept from another
/// that is to be kept too. A symbolic link is not what it names.
#[test]
fn two_files_of_the_same_bytes_are_not_one() {
    let folder = Scratch::new("replacing-same-file");
    let (one, other, link) = (folder.join("one"), folder.join("other"), folder.join("link"));
    std::fs::write(&one, "the same bytes").unwrap();
    std::fs::write(&other, "the same bytes").unwrap();
    std::fs::hard_link(&one, &link).unwrap();
    assert!(same_file(&one, &one));
    assert!(same_file(&one, &link), "a hard link is not known for the file");
    assert!(!same_file(&one, &other), "two files of the same bytes are taken for one");
    assert!(!same_file(&one, &folder.join("nothing")));
    #[cfg(unix)]
    {
        let soft = folder.join("soft");
        std::os::unix::fs::symlink(&one, &soft).unwrap();
        assert!(!same_file(&one, &soft), "a symbolic link is taken for what it names");
    }
}

/// A rename that fails, because a folder is where the file goes, takes its
/// part away.
#[test]
fn a_rename_that_fails_leaves_no_part() {
    let folder = Scratch::new("replacing-rename");
    let path = folder.join("Inks.rack");
    std::fs::create_dir_all(path.join("in the way")).unwrap();
    assert!(replace(&path, Links::Follow, b"the new one").is_err());
    assert_eq!(names_in(&folder), ["Inks.rack"], "a part was left");
}

/// A replacement dropped before it is finished, as one is that stops at an
/// error part way, leaves the old file whole and no part.
#[test]
fn a_replacement_given_up_leaves_the_old_file_and_no_part() {
    let folder = Scratch::new("replacing-given-up");
    let path = folder.join("sculpt.hani");
    std::fs::write(&path, "the old one").unwrap();
    let mut replacement = Replacement::begin(&path, Links::Follow).unwrap();
    replacement.write_all(b"half of the new").unwrap();
    drop(replacement);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "the old one");
    assert_eq!(names_in(&folder), ["sculpt.hani"]);
}

/// What is written can be read back before it is finished, as a save
/// checks it.
#[test]
fn what_is_written_reads_back_before_it_is_finished() {
    let folder = Scratch::new("replacing-read-back");
    let mut replacement = Replacement::begin(&folder.join("sculpt.hani"), Links::Follow).unwrap();
    replacement.write_all(b"the new one").unwrap();
    replacement.rewind().unwrap();
    let mut read = String::new();
    replacement.read_to_string(&mut read).unwrap();
    assert_eq!(read, "the new one");
}

/// Two replacements open at once on one thread, as an export writes its
/// picture while its mesh is open, have two parts, and each is written.
#[test]
fn two_replacements_open_on_one_thread_have_two_parts() {
    let folder = Scratch::new("replacing-nested");
    let mut mesh = Replacement::begin(&folder.join("Wolf.obj"), Links::Follow).unwrap();
    let mut picture = Replacement::begin(&folder.join("Wolf.png"), Links::Follow).unwrap();
    mesh.write_all(b"mesh").unwrap();
    picture.write_all(b"picture").unwrap();
    picture.finish().unwrap();
    mesh.finish().unwrap();
    assert_eq!(std::fs::read_to_string(folder.join("Wolf.obj")).unwrap(), "mesh");
    assert_eq!(std::fs::read_to_string(folder.join("Wolf.png")).unwrap(), "picture");
    assert_eq!(names_in(&folder), ["Wolf.obj", "Wolf.png"]);
}

/// Two writes of one file at once, on two threads of one process, as two
/// pictures taken in on the thread pool can be, each write it whole, and
/// it is one of them.
#[test]
fn two_writers_of_one_file_at_once_each_write_it_whole() {
    let folder = Scratch::new("replacing-two-writers");
    let path = folder.join("Inks.rack");
    let together = std::sync::Barrier::new(2);
    let written: Vec<Result<(), String>> = std::thread::scope(|scope| {
        let writers = (*b"ab").map(|byte| {
            let (path, together) = (&path, &together);
            scope.spawn(move || {
                let bytes = vec![byte; 64 * 1024];
                (0..20)
                    .map(|_| {
                        together.wait();
                        write_replacing(path, &bytes)
                    })
                    .collect::<Vec<_>>()
            })
        });
        writers.into_iter().flat_map(|writer| writer.join().unwrap()).collect()
    });
    let failed: Vec<&String> = written.iter().filter_map(|one| one.as_ref().err()).collect();
    assert!(failed.is_empty(), "{} of 40 failed: {:?}", failed.len(), failed.first());
    let now = std::fs::read(&path).unwrap();
    assert!(now == vec![b'a'; 64 * 1024] || now == vec![b'b'; 64 * 1024], "torn");
    assert_eq!(names_in(&folder), ["Inks.rack"], "something was left beside");
}

/// A file whose name is the longest the file system takes, 255 bytes, is
/// written: its part is not named longer than it.
#[test]
fn a_file_of_the_longest_name_is_written() {
    let name = format!("{}.rack", "y".repeat(250));
    assert_eq!(name.len(), 255);
    let folder = Scratch::new("replacing-long");
    let path = folder.join(name);
    assert_eq!(write_replacing(&path, b"long"), Ok(()));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "long");
}

/// The process is named by a number it drew, the same at every write, and
/// not by its id, which two processes in two process-id namespaces over one
/// data directory can share. (Two such processes cannot be made inside one
/// test; the review of pull request 473 ran them, as pid 1 each under
/// `unshare`, outside the suite.)
#[test]
fn a_process_is_named_by_a_number_it_drew_and_not_its_id() {
    assert_eq!(this_process(), this_process());
    assert_ne!(this_process(), u64::from(std::process::id()), "named by the process id");
}

/// A link to a file is followed: the file it names is replaced, and the
/// link is still a link. Relative, from the folder the link is in.
#[cfg(unix)]
#[test]
fn a_link_to_a_file_is_followed_and_stays_a_link() {
    let folder = Scratch::new("replacing-link");
    std::fs::create_dir_all(folder.join("real")).unwrap();
    std::fs::write(folder.join("real").join("sculpt.hani"), "the old one").unwrap();
    let link = folder.join("sculpt.hani");
    std::os::unix::fs::symlink(Path::new("real").join("sculpt.hani"), &link).unwrap();
    replace(&link, Links::Follow, b"the new one").unwrap();
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink(), "the link was replaced");
    assert_eq!(
        std::fs::read_to_string(folder.join("real").join("sculpt.hani")).unwrap(),
        "the new one"
    );
    assert_eq!(names_in(&folder.join("real")), ["sculpt.hani"], "a part was left");
    assert_eq!(names_in(&folder), ["real", "sculpt.hani"]);
}

/// A link to nothing has its file made where it points.
#[cfg(unix)]
#[test]
fn a_link_to_nothing_has_its_file_made_where_it_points() {
    let folder = Scratch::new("replacing-dangling");
    std::fs::create_dir_all(folder.join("real")).unwrap();
    let link = folder.join("sculpt.hani");
    std::os::unix::fs::symlink(folder.join("real").join("made.hani"), &link).unwrap();
    replace(&link, Links::Follow, b"made").unwrap();
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(std::fs::read_to_string(folder.join("real").join("made.hani")).unwrap(), "made");
}

/// A link in a circle is refused, and nothing is made.
#[cfg(unix)]
#[test]
fn a_link_in_a_circle_is_refused() {
    let folder = Scratch::new("replacing-circle");
    std::os::unix::fs::symlink("two", folder.join("one")).unwrap();
    std::os::unix::fs::symlink("one", folder.join("two")).unwrap();
    assert!(replace(&folder.join("one"), Links::Follow, b"x").is_err());
    assert_eq!(names_in(&folder), ["one", "two"]);
}

/// Where links are refused, a link to a file and a link to nothing are
/// each refused: the file the link names is as it was, and nothing is
/// made.
#[cfg(unix)]
#[test]
fn a_link_is_refused_where_links_are() {
    let folder = Scratch::new("replacing-refused");
    std::fs::write(folder.join("real"), "the old one").unwrap();
    std::os::unix::fs::symlink(folder.join("real"), folder.join("live")).unwrap();
    std::os::unix::fs::symlink(folder.join("nothing"), folder.join("dangling")).unwrap();
    assert!(replace(&folder.join("live"), Links::Refuse, b"the new one").is_err());
    assert!(replace(&folder.join("dangling"), Links::Refuse, b"the new one").is_err());
    assert_eq!(std::fs::read_to_string(folder.join("real")).unwrap(), "the old one");
    assert_eq!(names_in(&folder), ["dangling", "live", "real"]);
}

/// The mode of the file replaced is kept; where links are refused the part
/// is its owner's alone until the caller sets a mode.
#[cfg(unix)]
#[test]
fn the_old_files_mode_is_kept() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o7777;
    let folder = Scratch::new("replacing-mode");
    let path = folder.join("script.conf");
    std::fs::write(&path, "the old one").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o751)).unwrap();
    replace(&path, Links::Follow, b"the new one").unwrap();
    assert_eq!(mode(&path), 0o751);

    let download = folder.join("update-1");
    let replacement = Replacement::begin(&download, Links::Refuse).unwrap();
    let part = part_of(&download);
    assert_eq!(mode(&part), 0o600, "unchecked bytes are readable by others");
    replacement.file().set_permissions(std::fs::Permissions::from_mode(0o755)).unwrap();
    replacement.finish().unwrap();
    assert_eq!(mode(&download), 0o755);
}

/// A file kept private is no more readable while it is replaced than it
/// was: the part is made with the old file's mode, not the default. It can
/// fail only under a umask that leaves others read (022 or 002, as most
/// are), and not under 077, which keeps the default private too. It does
/// not set the umask: that is the whole process's, and the tests run in
/// threads of one.
#[cfg(unix)]
#[test]
fn a_private_file_is_not_readable_by_others_while_it_is_replaced() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let folder = Scratch::new("replacing-private");
    let path = folder.join("sculpt.hani");
    std::fs::write(&path, "the old one").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let mut replacement = Replacement::begin(&path, Links::Follow).unwrap();
    replacement.write_all(b"the new one, half written").unwrap();
    assert_eq!(mode(&part_of(&path)), 0o600, "the new bytes are readable by others");
    replacement.finish().unwrap();
    assert_eq!(mode(&path), 0o600);
}

/// A file its person marked not to be written is refused, as a write in
/// place of it was, before a part is made: the file stays as it was, with
/// its mark, and nothing is left beside it. Only where this user may not
/// write it: root may, and then there is nothing to refuse.
#[test]
fn a_file_marked_not_to_be_written_is_refused() {
    let folder = Scratch::new("replacing-marked");
    let path = folder.join("keepme.stl");
    std::fs::write(&path, "the old one").unwrap();
    if !mark_read_only(&path) {
        return;
    }
    let refused = replace(&path, Links::Follow, b"the new one").unwrap_err();
    assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied, "{refused}");
    assert_eq!(std::fs::read(&path).unwrap(), b"the old one");
    assert!(std::fs::metadata(&path).unwrap().permissions().readonly());
    assert_eq!(names_in(&folder), ["keepme.stl"]);
}

/// One that is marked after its part was begun is refused before any of several
/// is put in place.
#[test]
fn a_file_marked_meanwhile_has_no_room() {
    let folder = Scratch::new("replacing-marked-meanwhile");
    let path = folder.join("model.png");
    std::fs::write(&path, "the old one").unwrap();
    let ready = Replacement::begin(&path, Links::Follow).unwrap().ready().unwrap();
    assert!(ready.has_room().is_ok());
    if !mark_read_only(&path) {
        return;
    }
    let refused = ready.has_room().unwrap_err();
    assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied, "{refused}");
}

/// A folder that cannot be written in refuses the part, even where the
/// file in it can be written, and what is said names the folder, so that a
/// person knows what to change, as a status line shows a name: a long one
/// shortened, and none of the marks that turn the writing round, break the
/// line or are not seen. Only where this user may not write in it.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_is_named_in_the_refusal() {
    let Some(refused) = refused_in("shut", "Exports") else { return };
    assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied);
    let refused = refused.to_string();
    assert!(refused.starts_with("the folder Exports cannot be written: "), "{refused}");

    let hostile = format!("{}\u{200f}\n\u{200b}{}", "Exports ".repeat(12), "Exports ".repeat(13));
    assert!(hostile.chars().count() > 200);
    let Some(refused) = refused_in("hostile", &hostile) else { return };
    let refused = refused.to_string();
    // The words round the name, the name as shown, and room for the
    // system's own words for the refusal.
    let words = "the folder  cannot be written: ".chars().count();
    assert!(
        refused.chars().count() <= words + crate::files::MOST_SHOWN + 40,
        "{} characters: {refused}",
        refused.chars().count()
    );
    assert!(!refused.contains(['\u{200f}', '\n', '\u{200b}', '\\']), "{refused:?}");
    assert!(refused.starts_with("the folder Exports Exports"), "{refused}");
}

/// What replacing a file in a folder of `name` under a test folder of
/// `test`, made read-only, answered; `None` where this user may write in it
/// all the same (root). The file is left as it was either way.
#[cfg(unix)]
fn refused_in(test: &str, name: &str) -> Option<std::io::Error> {
    use std::os::unix::fs::PermissionsExt;
    let own = Scratch::new(&format!("replacing-{test}"));
    let folder = own.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("keepme.stl");
    std::fs::write(&path, "the old one").unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
    let shut = std::fs::File::create(folder.join("probe")).is_err();
    let answer = replace(&path, Links::Follow, b"the new one");
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        std::fs::read(&path).unwrap(),
        if shut { &b"the old one"[..] } else { b"the new one" }
    );
    shut.then(|| answer.unwrap_err())
}

/// A part this process left (its removal failed) does not stop the next
/// replacement in its folder: the next slot is taken, and the part left is
/// not touched.
#[test]
fn a_part_left_by_this_process_is_passed_over() {
    let folder = Scratch::new("replacing-left");
    let path = folder.join("Inks.rack");
    let left = part_of(&path);
    std::fs::write(&left, "a part whose removal failed").unwrap();
    replace(&path, Links::Follow, b"the new one").unwrap();
    replace(&folder.join("Paints.rack"), Links::Follow, b"another").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"the new one");
    assert_eq!(std::fs::read(&left).unwrap(), b"a part whose removal failed");
    assert_eq!(parts_in(&folder).len(), 1, "{:?}", names_in(&folder));
}

/// A file set aside goes where nothing is, and is refused where a file is,
/// or a link that names nothing (whose target a look by name does not
/// find): both are left as they were, and so is the file that was to move.
#[test]
fn a_file_set_aside_is_never_put_over_another() {
    let folder = Scratch::new("replacing-aside");
    let net = folder.join("autosave.hani");
    let kept = folder.join("kept-1.hani");
    std::fs::write(&net, "the net").unwrap();
    std::fs::write(&kept, "kept before").unwrap();
    let why = set_aside(&net, &kept).unwrap_err();
    assert_eq!(why.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read(&kept).unwrap(), b"kept before");
    assert_eq!(std::fs::read(&net).unwrap(), b"the net");

    #[cfg(unix)]
    {
        let link = folder.join("kept-2.hani");
        std::os::unix::fs::symlink(folder.join("nowhere"), &link).unwrap();
        let why = set_aside(&net, &link).unwrap_err();
        assert_eq!(why.kind(), std::io::ErrorKind::AlreadyExists);
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(std::fs::read(&net).unwrap(), b"the net");
    }

    let free = folder.join("kept-3.hani");
    assert!(matches!(set_aside(&net, &free), Ok(SetAside::Moved)));
    assert_eq!(std::fs::read(&free).unwrap(), b"the net");
    assert!(std::fs::symlink_metadata(&net).is_err(), "{:?}", names_in(&folder));
}

/// The move that replaces puts a file in place of the one it put there last,
/// and refuses a folder, a link or anybody else's file at its new name,
/// leaving both where they were (issue 580).
#[test]
fn a_file_put_over_its_own_replaces_a_file_and_nothing_else() {
    let folder = Scratch::new("replacing-put-over");
    let net = folder.join("autosave.hani");
    let kept = folder.join("kept.hani");
    std::fs::write(&net, "the net").unwrap();
    std::fs::write(&net, "kept before").unwrap();
    put_over_own(&net, &kept).unwrap();
    std::fs::write(&net, "the net").unwrap();
    put_over_own(&net, &kept).unwrap();
    assert_eq!(std::fs::read(&kept).unwrap(), b"the net");
    assert!(std::fs::symlink_metadata(&net).is_err(), "{:?}", names_in(&folder));

    std::fs::write(&net, "the next net").unwrap();
    let theirs = folder.join("theirs");
    std::fs::create_dir(&theirs).unwrap();
    let why = put_over_own(&net, &theirs).unwrap_err();
    assert_eq!(why.kind(), std::io::ErrorKind::AlreadyExists);
    assert!(theirs.is_dir());
    assert_eq!(std::fs::read(&net).unwrap(), b"the next net");

    #[cfg(unix)]
    {
        let target = folder.join("target");
        std::fs::write(&target, "theirs").unwrap();
        let link = folder.join("link.hani");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let why = put_over_own(&net, &link).unwrap_err();
        assert_eq!(why.kind(), std::io::ErrorKind::AlreadyExists);
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(std::fs::read(&target).unwrap(), b"theirs");
        assert_eq!(std::fs::read(&net).unwrap(), b"the next net");
    }
}

/// A file at the new name that was not put there last is somebody's: one that
/// was there first, and one written there since. And a crash after the note
/// and before the move leaves the file that is there known as this code's.
#[test]
fn a_file_somebody_else_wrote_is_not_put_over() {
    let folder = Scratch::new("replacing-put-over-theirs");
    let (net, kept) = (folder.join("autosave.hani"), folder.join("kept.hani"));
    let refused = |theirs: &[u8]| {
        std::fs::write(&net, "the net").unwrap();
        let why = put_over_own(&net, &kept).unwrap_err();
        assert_eq!(why.kind(), std::io::ErrorKind::AlreadyExists, "{why}");
        assert_eq!(std::fs::read(&kept).unwrap(), theirs);
        assert_eq!(std::fs::read(&net).unwrap(), b"the net", "the net was moved");
    };
    std::fs::write(&kept, "a person's own").unwrap();
    refused(b"a person's own");
    std::fs::remove_file(&kept).unwrap();
    put_over_own(&net, &kept).unwrap();
    std::fs::write(&kept, "a person's own, since").unwrap();
    refused(b"a person's own, since");
    // Of the same size, at another time.
    std::fs::remove_file(&kept).unwrap();
    put_over_own(&net, &kept).unwrap();
    std::fs::write(&kept, "THE NET").unwrap();
    let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000);
    std::fs::File::options().write(true).open(&kept).unwrap().set_modified(long_ago).unwrap();
    refused(b"THE NET");

    std::fs::remove_file(&kept).unwrap();
    put_over_own(&net, &kept).unwrap();
    std::fs::write(&net, "one that was noted").unwrap();
    let note = kept.with_extension("own");
    let before = std::fs::read_to_string(&note).unwrap();
    put_over_own(&net, &kept).unwrap();
    let both = std::fs::read_to_string(&note).unwrap();
    assert!(both.starts_with(&before) && both.lines().count() == 2, "{both}");
    // As the crash leaves it: the note of both, and the first file there.
    std::fs::remove_file(&kept).unwrap();
    std::fs::remove_file(&note).unwrap();
    std::fs::write(&net, "the first").unwrap();
    put_over_own(&net, &kept).unwrap();
    let first = std::fs::read_to_string(&note).unwrap();
    std::fs::write(&note, format!("{first}999 999\n")).unwrap();
    std::fs::write(&net, "the second").unwrap();
    put_over_own(&net, &kept).unwrap();
    assert_eq!(std::fs::read(&kept).unwrap(), b"the second");
}

/// A file linked under its new name whose old name cannot be taken away
/// (a folder whose sticky bit keeps another's names, a name marked not to
/// be removed) is kept, and said to be kept at both: not said to have
/// failed, when the copy is there.
#[test]
fn a_file_set_aside_whose_old_name_stays_is_kept_and_says_so() {
    let folder = Scratch::new("replacing-aside-old-name-stays");
    let net = folder.join("autosave.hani");
    let kept = folder.join("kept-1.hani");
    std::fs::write(&net, "the net").unwrap();
    let refused = |_: &Path| Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
    let done = set_aside_by(&net, &kept, |from, to| std::fs::hard_link(from, to), refused);
    assert!(
        matches!(&done, Ok(SetAside::Linked(why)) if why.kind() == std::io::ErrorKind::PermissionDenied),
        "{done:?}"
    );
    assert_eq!(std::fs::read(&kept).unwrap(), b"the net");
    assert_eq!(std::fs::read(&net).unwrap(), b"the net");
}

/// On a volume that keeps no hard links (FAT, exFAT, some network shares),
/// the file is renamed to a free name, and refused where anything is: on
/// Windows a rename replaces what is there, so the look before it is all
/// that keeps a kept file from being put over.
#[test]
fn a_file_set_aside_without_hard_links_is_renamed_and_never_over_another() {
    let folder = Scratch::new("replacing-aside-no-links");
    let net = folder.join("autosave.hani");
    let kept = folder.join("kept-1.hani");
    std::fs::write(&net, "the net").unwrap();
    std::fs::write(&kept, "kept before").unwrap();
    let no_links = |_: &Path, _: &Path| Err(std::io::Error::from(std::io::ErrorKind::Unsupported));
    let remove = |path: &Path| std::fs::remove_file(path);

    let why = set_aside_by(&net, &kept, no_links, remove).unwrap_err();
    assert_eq!(why.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read(&kept).unwrap(), b"kept before");
    assert_eq!(std::fs::read(&net).unwrap(), b"the net");

    let free = folder.join("kept-2.hani");
    assert!(matches!(set_aside_by(&net, &free, no_links, remove), Ok(SetAside::Moved)));
    assert_eq!(std::fs::read(&free).unwrap(), b"the net");
    assert!(std::fs::symlink_metadata(&net).is_err(), "{:?}", names_in(&folder));
}

/// Set when `path` was last written.
fn written_at(path: &Path, when: SystemTime) {
    std::fs::File::options().write(true).open(path).unwrap().set_modified(when).unwrap();
}

/// A time to sweep at, far enough from the epoch for a part to be an hour
/// older. Not the clock: a test decides nothing by it.
fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1 << 30)
}

/// Another process's part.
fn others(slot: u64) -> String {
    Part { process: this_process().wrapping_add(1), thread: 0, slot }.name()
}

/// The sweep takes another process's parts an hour old, in the folder and
/// the folders in it; it leaves a part younger, as a running copy's is, a
/// part of this process's own, every name that is not a part, and a
/// folder it reaches by a link.
#[test]
fn the_sweep_takes_old_parts_and_nothing_else() {
    let root = Scratch::new("replacing-sweep");
    let inner = root.join("library").join("items");
    std::fs::create_dir_all(&inner).unwrap();
    let old = now() - STALE;
    let young = now() - STALE + Duration::from_secs(1);
    let own = Part { process: this_process(), thread: 0, slot: 0 }.name();
    for (folder, name, when) in [
        (&*root, others(0), old),
        (&inner, others(1), old),
        (&root, others(2), young),
        (&root, own.clone(), old),
        (&root, "notes.part".to_string(), old),
        (&root, ".hidden.part".to_string(), old),
        (&root, "sculpt.hani".to_string(), old),
    ] {
        let path = folder.join(&name);
        std::fs::write(&path, "x").unwrap();
        written_at(&path, when);
    }
    let elsewhere = Scratch::new("replacing-sweep-elsewhere");
    std::fs::write(elsewhere.join(others(3)), "x").unwrap();
    written_at(&elsewhere.join(others(3)), old);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&elsewhere, root.join("linked")).unwrap();

    sweep_under(&root, now());

    let mut left = vec![
        ".hidden.part".to_string(),
        others(2),
        own,
        "library".to_string(),
        "notes.part".to_string(),
        "sculpt.hani".to_string(),
    ];
    #[cfg(unix)]
    left.push("linked".to_string());
    left.sort();
    assert_eq!(names_in(&root), left);
    assert!(names_in(&inner).is_empty(), "a part in a folder within was left");
    assert_eq!(names_in(&elsewhere), [others(3)], "the sweep followed a link");
}

/// `name` spelled as a part is, by a reading of the spelling of its own:
/// a dot, sixteen digits of lower-case hexadecimal, a dash, a number, a
/// dash, a number, `.part`, each number with no leading zero.
fn spelled_as_a_part(name: &str) -> bool {
    let number = |digits: &str| {
        !digits.is_empty()
            && digits.len() <= 20
            && digits.bytes().all(|byte| byte.is_ascii_digit())
            && (digits == "0" || !digits.starts_with('0'))
            && digits.parse::<u64>().is_ok()
    };
    let Some(rest) = name.strip_prefix('.').and_then(|rest| rest.strip_suffix(".part")) else {
        return false;
    };
    let fields: Vec<&str> = rest.split('-').collect();
    matches!(fields.as_slice(), [hex, thread, slot]
        if hex.len() == 16
            && hex.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
            && number(thread)
            && number(slot))
}

#[test]
fn names_a_person_gives_are_not_parts() {
    for name in [
        "Inks.rack",
        "sculpt.hani",
        "sculpt.hani.tmp",
        "notes.part",
        ".part",
        ".hidden.part",
        ".0123456789ABCDEF-0-0.part",
        ".0123456789abcdef-00-0.part",
        ".0123456789abcdef-0.part",
        ".0123456789abcdef-0-0-0.part",
        ".0123456789abcdef-0-0.part.part",
        "0123456789abcdef-0-0.part",
        ".0123456789abcde-0-0.part",
    ] {
        assert!(!is_part(name), "{name} was taken for a part");
    }
    assert!(is_part(".0123456789abcdef-0-0.part"));
}

proptest::proptest! {
    /// Every name this code makes is a part, and is the part it was made
    /// for.
    #[test]
    fn every_part_made_is_known_again(
        process in proptest::prelude::any::<u64>(),
        thread in proptest::prelude::any::<u64>(),
        slot in proptest::prelude::any::<u64>(),
    ) {
        let part = Part { process, thread, slot };
        proptest::prop_assert_eq!(Part::of(&part.name()), Some(part));
    }

    /// No name is taken for a part but one spelled exactly as a part is:
    /// any name at all, and any name near a part's.
    #[test]
    fn only_a_part_is_taken_for_one(
        name in proptest::prop_oneof![
            ".*",
            "\\.?[0-9a-fA-F]{14,18}-0?[0-9]{1,3}-0?[0-9]{1,3}(\\.part)?",
            "[ -~]{0,8}\\.part",
        ],
    ) {
        proptest::prop_assert_eq!(is_part(&name), spelled_as_a_part(&name), "{:?}", name);
    }

    /// Two processes, or two threads of one, or two slots of one thread,
    /// have two parts for any file, whatever their numbers.
    #[test]
    fn two_writers_have_two_parts(
        one in proptest::prelude::any::<u64>(),
        other in proptest::prelude::any::<u64>(),
        thread in 0u64..64,
        slot in 0u64..64,
    ) {
        proptest::prop_assume!(one != other);
        let part = |process, thread, slot| Part { process, thread, slot }.name();
        proptest::prop_assert_ne!(part(one, thread, slot), part(other, thread, slot));
        proptest::prop_assert_ne!(part(one, thread, slot), part(one, thread + 1, slot));
        proptest::prop_assert_ne!(part(one, thread, slot), part(one, thread, slot + 1));
    }
}

/// A folder that takes a part and will not give it back does not take one,
/// and what was in it before is left: the probe takes away only the part
/// it made (issue 558).
#[test]
fn a_folder_whose_part_will_not_go_does_not_take_one() {
    let folder = Scratch::new("replacing-takes-a-part");
    std::fs::write(folder.join("theirs"), b"theirs").unwrap();
    assert!(takes_a_part(&folder), "a folder that takes a part said it does not");
    assert_eq!(names_in(&folder), ["theirs"], "the probe left its part, or took another");

    let refused = |_: &Path| Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
    assert!(!takes_a_part_by(&folder, refused), "a part that would not go was taken for gone");
    let names = names_in(&folder);
    assert!(names.contains(&"theirs".to_string()), "the probe took another file: {names:?}");
}

/// Write `bytes` at `path` in the turn of the `number`-th.
fn in_turn(path: &Path, bytes: &[u8], down: &PutDown, number: u64) -> std::io::Result<Finished> {
    let mut part = Replacement::begin(path, Links::Follow)?.in_turn(down.turn(number));
    part.write_all(bytes)?;
    part.finish_in_turn()
}

/// One asked for later is not written over, by whatever path the older one
/// goes there, and the older one leaves nothing. A later one, one with no turn,
/// and one after all are forgotten are written over it.
#[test]
fn an_older_one_gives_way_to_a_later_one_that_is_there() {
    let folder = Scratch::new("replacing-turns");
    let there = folder.join("share").join("s.hani");
    std::fs::create_dir_all(folder.join("share")).unwrap();
    let down = PutDown::default();
    let is = |bytes: &[u8]| assert_eq!(std::fs::read(&there).unwrap(), bytes);
    // As long as each other, and written within a moment.
    assert_eq!(in_turn(&there, b"second", &down, 2).unwrap(), Finished::InPlace);
    #[cfg(unix)]
    let roads = {
        std::os::unix::fs::symlink(folder.join("share"), folder.join("road")).unwrap();
        std::os::unix::fs::symlink(&there, folder.join("other.hani")).unwrap();
        [there.clone(), folder.join("road").join("s.hani"), folder.join("other.hani")]
    };
    #[cfg(not(unix))]
    let roads = [there.clone()];
    for road in roads {
        assert_eq!(in_turn(&road, b"first", &down, 1).unwrap(), Finished::Overtaken, "{road:?}");
        assert_eq!(in_turn(&road, b"FIRST.", &down, 1).unwrap(), Finished::Overtaken, "{road:?}");
        is(b"second");
    }
    assert_eq!(in_turn(&there, b"third!", &down, 3).unwrap(), Finished::InPlace);
    is(b"third!");
    replace(&there, Links::Follow, b"anyone").unwrap();
    is(b"anyone");
    down.forget();
    assert_eq!(in_turn(&there, b"first!", &down, 1).unwrap(), Finished::InPlace);
    is(b"first!");
    assert_eq!(names_in(&folder.join("share")), ["s.hani"], "a part was left");
}

/// An older one that is ready and looks as soon as the later one's file is seen
/// at the target gives way: the later one is known before it is there.
#[test]
fn an_older_one_gives_way_at_whatever_moment_it_looks() {
    let folder = Scratch::new("replacing-turns-race");
    let there = folder.join("s.hani");
    let later_is_there = || {
        std::fs::metadata(&there).is_ok_and(|there| there.len() == b"the later one".len() as u64)
    };
    for round in 0..40 {
        std::fs::write(&there, b"before").unwrap();
        let down = PutDown::default();
        let begun = |number, bytes: &[u8]| {
            let mut part = Replacement::begin(&there, Links::Follow).unwrap();
            part.write_all(bytes).unwrap();
            // So that only the look and the rename are to come.
            part.file().sync_all().unwrap();
            part.in_turn(down.turn(number))
        };
        let (later, older) = (begun(2, b"the later one"), begun(1, b"older"));
        let came = std::thread::scope(|scope| {
            let older = scope.spawn(|| {
                let since = std::time::Instant::now();
                while !later_is_there() && since.elapsed() < Duration::from_secs(20) {
                    std::hint::spin_loop();
                }
                older.finish_in_turn().unwrap()
            });
            assert_eq!(later.finish_in_turn().unwrap(), Finished::InPlace);
            older.join().unwrap()
        });
        assert_eq!(came, Finished::Overtaken, "round {round}");
        assert_eq!(std::fs::read(&there).unwrap(), b"the later one", "round {round}");
    }
}

/// A file of one length with a later one's is that one's if it was written when
/// it was, to what a volume keeps of a time; and where an older one's is
/// nearer, it is the older one's, and is written over.
#[test]
fn the_file_that_stands_there_is_known_by_when_it_was_written() {
    let folder = Scratch::new("replacing-turns-times");
    let (elsewhere, there) = (folder.join("other.hani"), folder.join("s.hani"));
    let down = PutDown::default();
    assert_eq!(in_turn(&elsewhere, b"later.", &down, 5).unwrap(), Finished::InPlace);
    let written = std::fs::metadata(&elsewhere).unwrap().modified().unwrap();
    let at = |ms: u64, after: bool| {
        let apart = Duration::from_millis(ms);
        std::fs::write(&there, b"before").unwrap();
        let file = std::fs::File::options().write(true).open(&there).unwrap();
        file.set_modified(if after { written + apart } else { written - apart }).unwrap();
    };
    for (ms, after, came) in [
        (0, true, Finished::Overtaken),
        (1500, true, Finished::Overtaken),
        (1500, false, Finished::Overtaken),
        (2500, true, Finished::InPlace),
        (2500, false, Finished::InPlace),
    ] {
        // What the one before put down is not to count.
        let known = PutDown::default();
        *known.0.lock().unwrap() =
            vec![(5, Put::of(&std::fs::metadata(&elsewhere).unwrap()).unwrap())];
        at(ms, after);
        assert_eq!(in_turn(&there, b"older.", &known, 4).unwrap(), came, "{ms} {after}");
    }
    // A third save's own, which is nearer than the fifth's.
    at(1500, false);
    let third = Put::of(&std::fs::metadata(&there).unwrap()).unwrap();
    down.0.lock().unwrap().push((3, third));
    assert_eq!(in_turn(&there, b"older.", &down, 4).unwrap(), Finished::InPlace);
}

/// One whose rename fails has put nothing down.
#[test]
fn one_that_could_not_be_put_down_is_not_noted() {
    let folder = Scratch::new("replacing-turns-failing");
    let there = folder.join("s.hani");
    std::fs::create_dir_all(there.join("full")).unwrap();
    let down = PutDown::default();
    assert!(in_turn(&there, b"second", &down, 2).is_err());
    assert!(down.0.lock().unwrap().is_empty());
}

/// Several files written whole wait for each other: none is in place before it
/// is put there, one in whose place nothing can be put says so beforehand, and
/// one that is dropped leaves the old file and no part.
#[test]
fn a_file_that_is_ready_is_not_in_place_until_it_is_put() {
    let folder = Scratch::new("replacing-ready");
    let ready = |name: &str| {
        let mut file = Replacement::begin(&folder.join(name), Links::Follow).unwrap();
        std::io::Write::write_all(&mut file, b"new").unwrap();
        file.ready().unwrap()
    };
    std::fs::write(folder.join("first"), b"old").unwrap();
    std::fs::write(folder.join("dropped"), b"old").unwrap();
    std::fs::create_dir(folder.join("in the way")).unwrap();
    let (first, dropped, refused) = (ready("first"), ready("dropped"), ready("in the way"));
    assert_eq!(std::fs::read(folder.join("first")).unwrap(), b"old");
    assert!(first.has_room().is_ok() && refused.has_room().is_err());
    first.put().unwrap();
    assert!(refused.put().is_err());
    drop(dropped);
    assert_eq!(std::fs::read(folder.join("first")).unwrap(), b"new");
    assert_eq!(std::fs::read(folder.join("dropped")).unwrap(), b"old");
    assert_eq!(names_in(&folder), ["dropped", "first", "in the way"]);
}
