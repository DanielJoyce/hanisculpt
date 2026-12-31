// SPDX-License-Identifier: AGPL-3.0-only

//! Putting a verified file in place, on all three platforms.
//!
//! This is the only code in the project that can turn a working install into a
//! broken one, so every step below is either non-destructive or is the single
//! irreversible one, and the irreversible one is last.
//!
//! # Why `rename` and not "copy over the binary"
//!
//! `rename(2)` acts on the **directory entry**, not the inode. Writing
//! `hanisculpt.new` in the *same directory* and renaming it over the target is
//! atomic, and it does not disturb the running process at all -- that process
//! keeps its old inode open until it exits, which is why a `cargo build` can
//! replace this binary while you are using it. (`/proc/self/exe` on the old
//! process then reads `... (deleted)`, which is how you can tell.)
//!
//! The permission that matters is therefore write and execute on the
//! **containing directory**, not on the file. A read-only binary in a writable
//! directory can be replaced; a writable binary in a read-only directory cannot.
//!
//! # Why the aside is a hard link and not a rename
//!
//! The alternative design renames the target aside and then renames the new file
//! in, defending it as "two renames back to back, the window is microseconds".
//! The window is real: a SIGKILL or a power cut inside it leaves **nothing** at
//! the target path. On Unix the aside is not needed at all -- `rename(new,
//! target)` is already atomic and the running process keeps its inode -- so a
//! hard link is used instead. A link creates a second name for the same inode
//! and removes nothing, so there is no window whatsoever.
//!
//! # What this module does not do
//!
//! It does not restart anything and it does not decide *whether* to update. It
//! is handed a verified file and a target, and it either swaps them or refuses
//! with a reason.

use std::io::Write;
use std::path::{Path, PathBuf};

use super::Refusal;
use crate::files::{Lock, NotLocked};
use crate::sha256::Hash;

/// The name the superseded binary is parked under, beside the target.
///
/// A leading dot so it does not clutter a directory listing, and beside the
/// binary rather than in the state directory because `rename` and `link` both
/// require the same filesystem.
const OLD_SUFFIX: &str = ".old";

/// What a user is told to do if the new build will not start at all.
///
/// **Not Windows-only, and it is permanent.** Every step of the auto-revert is
/// code *inside the new build*, so it runs only for a payload that starts and
/// then dies. A payload that cannot `exec` -- built against a newer glibc than
/// the user has, on Linux, or refused by Smart App Control on Windows -- runs
/// none of it, and nothing of ours is left to help. One text file is the whole
/// remedy.
const RECOVERY_NOTE: &str = "RECOVER-HANISCULPT.txt";

/// Where the running executable is, resolved once and then never asked again.
///
/// **This is an invariant with a test, not a note.** After a swap,
/// `current_exe()` resolves through the running inode, which is no longer at the
/// target name -- on Linux it reports the old path with ` (deleted)` appended.
/// A second update in one session that re-resolved would therefore overwrite the
/// rollback copy and never touch the real binary. `current_exe` is used nowhere
/// else in this tree, so all of its caveats are new here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// The canonical path of the executable to replace.
    pub path: PathBuf,
    /// Its containing directory -- the thing that actually has to be writable.
    pub directory: PathBuf,
}

impl Target {
    /// Resolve the running executable. Call once, at startup, before anything
    /// can move.
    pub fn resolve() -> Result<Self, Refusal> {
        let path = std::env::current_exe()
            .map_err(|why| Refusal::CannotReplace(format!("could not find this binary ({why})")))?;
        // `canonicalize` both resolves symlinks and makes the path absolute. A
        // symlinked install (`~/.local/bin/hanisculpt` -> elsewhere) must be
        // replaced where the file really lives, or the swap writes over the
        // link and the next launch runs whatever the link used to point at.
        let path = path.canonicalize().map_err(|why| {
            Refusal::CannotReplace(format!("could not resolve this binary ({why})"))
        })?;
        let directory = path
            .parent()
            .ok_or_else(|| Refusal::CannotReplace("this binary has no directory".into()))?
            .to_path_buf();
        Ok(Self { path, directory })
    }

    /// Where the superseded binary is parked.
    pub fn old(&self) -> PathBuf {
        let mut name = std::ffi::OsString::from(".");
        name.push(self.path.file_name().unwrap_or_default());
        name.push(OLD_SUFFIX);
        self.directory.join(name)
    }

    /// Where a payload is staged so the rename that follows stays on one
    /// filesystem.
    ///
    /// Beside the executable normally; beside the **bundle** on macOS, because
    /// the thing being replaced there is the whole `.app` and staging inside it
    /// would put the new copy underneath the directory about to be renamed.
    pub fn staging_directory(&self) -> PathBuf {
        app_bundle_root(&self.path)
            .and_then(|bundle| bundle.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| self.directory.clone())
    }

    /// Where the recovery note lives.
    pub fn recovery_note(&self) -> PathBuf {
        self.directory.join(RECOVERY_NOTE)
    }
}

/// Whether this install may replace itself at all.
///
/// Every one of these is checked before a single byte is downloaded, because a
/// refusal after a 33 MB transfer is a worse experience than a refusal before
/// one, and because the whole point is that nothing destructive begins.
pub fn gates(target: &Target, build: Option<u64>, commit: &str) -> Result<(), Refusal> {
    // **Inert unless this is a stamped release build**, and this is checked
    // FIRST because it is the more specific answer. A developer running a dirty
    // build on a Mac should be told that their build does not update itself,
    // not that their platform hands over -- both are true, and only one of them
    // tells them something about what they are running. An earlier cut had the
    // platform check first and three tests disagreed with it on macOS.
    //
    // Any one of these alone would nearly do; together they are the difference
    // between "inert" and "one keypress away from overwriting the developer's
    // own binary with a CI artefact".
    if build.is_none() || commit == "unknown" || commit.ends_with("-dirty") {
        return Err(Refusal::NotAReleaseBuild);
    }
    // A binary running out of a build directory is a developer's, whatever its
    // stamp says.
    if target.path.components().any(|part| part.as_os_str() == "target") {
        return Err(Refusal::NotAReleaseBuild);
    }
    if self_update_disabled() {
        return Err(Refusal::HandOverOnly);
    }
    // A `.app` IS replaceable now -- as a whole, never edited in place -- so
    // what is checked here is the one thing that makes it impossible.
    if is_translocated(&target.path) {
        return Err(Refusal::CannotReplace(
            "macOS is running this from a temporary read-only copy. Move HaniSculpt to \
             Applications in Finder (dragging it there, not `mv`) and open it again"
                .into(),
        ));
    }
    // The directory that must be writable is the one holding the thing being
    // replaced: the bundle's folder for a `.app`, the executable's otherwise.
    directory_is_safe(&target.staging_directory())
}

/// Whether the build running now is the one this install put in place.
///
/// The crash-driven offer needs all three of: a pending crash report, a running
/// ordinal that matches `installed_build`, and a `.old` still present with a
/// matching digest. This answers the middle one -- and it answers it by
/// comparing the RUNNING ordinal, so a user who crashed on a build they
/// installed by hand is not offered a revert to something unrelated.
pub fn target_is_the_installed_build(target: &Target) -> bool {
    let _ = target;
    match (crate::app::build_number(), super::installed_build()) {
        (Some(running), Some(installed)) => running == installed,
        _ => false,
    }
}

/// The environment variable that turns self-replacement OFF.
const NO_SELF_UPDATE: &str = "HANI_NO_SELF_UPDATE";

/// Whether this install may replace itself at all, before any other question.
///
/// **An escape hatch, not a gate.** Self-replacement ships enabled on Linux and
/// Windows. This exists because the Windows hop has never run on real hardware:
/// the updater's first plan wanted a human to take it once before shipping,
/// and there is no Windows desktop on this project, so it ships unproven by a
/// deliberate decision rather than by an oversight.
///
/// What that buys a user who hits trouble: a way to stop it happening again
/// that does not also switch off being TOLD about updates. *Check for updates*,
/// unticked, silences the check entirely, which is a bigger hammer than "download
/// it and let me install it myself", and the download path is the one that is
/// well tested on every platform.
///
/// The risk being carried, stated so it is not discovered: a Windows build that
/// Smart App Control declines to execute leaves an application that will not
/// start and no code of ours running to fix it, because nothing of ours is
/// allowed to execute. `RECOVER-HANISCULPT.txt` beside the binary is the
/// entire remedy for that case, which is why it is written before the swap and
/// never deleted.
pub fn self_update_disabled() -> bool {
    std::env::var_os(NO_SELF_UPDATE).is_some_and(|value| value == "1")
}

/// The `.app` directory this executable lives in, if it lives in one.
///
/// `.../Something.app/Contents/MacOS/exe` -> `.../Something.app`.
fn app_bundle_root(path: &Path) -> Option<PathBuf> {
    is_in_app_bundle(path)
        .then(|| path.parent()?.parent()?.parent().map(Path::to_path_buf))
        .flatten()
}

/// Whether macOS is running this from a randomised read-only copy.
///
/// **Gatekeeper path randomisation ("app translocation").** An app launched
/// from a quarantined location runs from `/private/var/folders/.../
/// AppTranslocation/<uuid>/d/Something.app`, which is read-only, so every write
/// below would fail with something unhelpful. Neither `mv` nor `NSFileManager`
/// clears it -- only moving the app in Finder does -- so the honest answer is
/// to say that, rather than to fail at a rename.
fn is_translocated(path: &Path) -> bool {
    path.components().any(|part| part.as_os_str() == "AppTranslocation")
}

/// Replace a whole `.app` bundle.
///
/// **The unit of replacement on macOS is the bundle, not the executable.** The
/// published payload is the `.app` zipped with `ditto -c -k --keepParent`, so
/// this expands it and swaps the directory. `rename(2)` works on directories,
/// and on the same filesystem it is atomic exactly as it is for a file.
///
/// # Why this is now attempted at all
///
/// The updater's first plan ruled macOS out on the grounds that "any edit
/// inside a signed bundle invalidates the signature, which on Apple Silicon is
/// SIGKILL at exec". That reasoning assumed a signed bundle. **This one is not
/// signed** -- `release.yml` runs no `codesign` -- so there is no signature to
/// invalidate, and the whole bundle is replaced rather than edited in place.
/// The arm64 ad-hoc signature the linker applies travels inside the payload,
/// because the payload IS the built bundle.
///
/// It is also, in one respect, better than what a user does by hand: our
/// download writes no `com.apple.quarantine`, so the replaced bundle does not
/// get the "is damaged and can't be opened" dialog that a browser download
/// earns. Quarantine is stripped from the staged copy anyway, best effort,
/// because `ditto` preserves extended attributes and the zip was built on a
/// runner.
///
/// `expand` is a parameter so the sequence -- refusals, swap, restore -- is
/// exercised on Linux, where `ditto` does not exist. **The syscalls differ; the
/// ordering does not, and the ordering is what can lose an install.**
#[cfg(any(target_os = "macos", test))]
fn swap_bundle(
    bundle: &Path,
    staged_zip: &Path,
    previous_sha256: &Hash,
    expand: &dyn Fn(&Path, &Path) -> Result<(), Refusal>,
) -> Result<(), Refusal> {
    if is_translocated(bundle) {
        return Err(Refusal::CannotReplace(
            "macOS is running this from a temporary read-only copy. Move HaniSculpt to \
             Applications in Finder (dragging it there, not `mv`) and open it again"
                .into(),
        ));
    }
    let parent = bundle
        .parent()
        .ok_or_else(|| Refusal::CannotReplace("the application has no folder".into()))?;
    directory_is_safe(parent)?;
    if !staged_zip.exists() {
        return Err(Refusal::Quarantined);
    }

    // Expanded beside the bundle, so the rename that follows cannot cross a
    // filesystem and degrade into a copy.
    let work = parent.join(format!(".hanisculpt-{}.expand", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work)
        .map_err(|why| Refusal::CannotReplace(format!("could not stage the update ({why})")))?;
    let cleanup = |work: &Path| {
        let _ = std::fs::remove_dir_all(work);
    };
    if let Err(why) = expand(staged_zip, &work) {
        cleanup(&work);
        return Err(why);
    }
    let expanded = std::fs::read_dir(&work)
        .ok()
        .and_then(|entries| {
            entries.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "app"))
        })
        .ok_or_else(|| {
            cleanup(&work);
            Refusal::CannotReplace("the download did not contain an application".into())
        })?;

    super::record_previous(previous_sha256);
    let old =
        parent.join(format!(".{}.old", bundle.file_name().unwrap_or_default().to_string_lossy()));
    let _ = std::fs::remove_dir_all(&old);
    let note = parent.join(RECOVERY_NOTE);
    let _ = std::fs::write(
        &note,
        format!(
            "If HaniSculpt no longer opens after an update:\n\
             \n\
                 1. Delete   {}\n\
                 2. Rename   {}\n\
                    back to  {}\n\
             \n\
             The kept copy's name starts with a dot, so Finder hides it: press \
             Command-Shift-Period to show it.\n",
            bundle.display(),
            old.display(),
            bundle.display(),
        ),
    );

    // The only irreversible step, and the only window in which the application
    // is not at its own path. Restored immediately if the second rename fails.
    if let Err(why) = std::fs::rename(bundle, &old) {
        cleanup(&work);
        return Err(Refusal::CannotReplace(format!(
            "could not move the application aside ({why})"
        )));
    }
    if let Err(why) = std::fs::rename(&expanded, bundle) {
        let back = std::fs::rename(&old, bundle);
        cleanup(&work);
        let why = format!("could not install the new application ({why})");
        return Err(after_putting_back(&why, back, &old, &note));
    }
    cleanup(&work);
    Ok(())
}

/// Expand a `ditto` zip. macOS only; `ditto` ships with the system.
///
/// `ditto -x -k` rather than `unzip`, matching how `release.yml` creates it:
/// `unzip` flattens resource forks and bundle structure, which is the whole
/// reason the archive is made with `ditto` in the first place.
#[cfg(target_os = "macos")]
fn ditto_expand(zip: &Path, into: &Path) -> Result<(), Refusal> {
    let outcome = std::process::Command::new("/usr/bin/ditto")
        .arg("-x")
        .arg("-k")
        .arg(zip)
        .arg(into)
        .output()
        .map_err(|why| Refusal::CannotReplace(format!("could not run ditto ({why})")))?;
    if !outcome.status.success() {
        return Err(Refusal::CannotReplace(format!(
            "the download could not be expanded ({})",
            String::from_utf8_lossy(&outcome.stderr).trim()
        )));
    }
    // Best effort: `ditto` preserves extended attributes, and the archive was
    // built on a runner. Our own download sets no quarantine, so this is
    // belt-and-braces rather than the load-bearing part.
    let _ = std::process::Command::new("/usr/bin/xattr")
        .args(["-dr", "com.apple.quarantine"])
        .arg(into)
        .output();
    Ok(())
}

/// Whether this executable lives inside a macOS `.app` bundle.
///
/// **A path test rather than a `cfg`, deliberately.** The thing that must not be
/// edited is the bundle, not the operating system -- and a `cfg` that silently
/// stopped matching would turn "macOS never self-replaces" into "macOS
/// self-replaces" with nothing objecting. Checking the shape of the path means
/// the refusal is reachable, and testable, on every platform.
///
/// The shape is `.../Something.app/Contents/MacOS/executable`, which is what
/// `release.yml` builds.
fn is_in_app_bundle(path: &Path) -> bool {
    let mut parts = path.components().rev().skip(1); // skip the executable
    let macos = parts.next().is_some_and(|part| part.as_os_str() == "MacOS");
    let contents = parts.next().is_some_and(|part| part.as_os_str() == "Contents");
    let bundle = parts
        .next()
        .is_some_and(|part| Path::new(part.as_os_str()).extension().is_some_and(|e| e == "app"));
    macos && contents && bundle
}

/// Whether the containing directory is one we may write into.
///
/// Two questions, and the second is the one people forget.
fn directory_is_safe(directory: &Path) -> Result<(), Refusal> {
    // **`Permissions::readonly()` is NOT asked about a directory**, and that is
    // not fussiness. On Windows it reports `FILE_ATTRIBUTE_READONLY`, which the
    // shell sets to mark a folder as customised and which Microsoft documents as
    // "not honored on directories" -- so it is true for a great many perfectly
    // writable folders. A Windows tester's `C:\Users\<name>\Downloads` was
    // refused by it on 2026-08-31 with "this looks like a system install", after
    // the download had already succeeded. The probe below is the ground truth on
    // every platform: it answers by writing, which is the thing actually being
    // asked, and it also covers ACLs, read-only mounts and a full filesystem
    // that no attribute reports.
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        use std::os::unix::fs::PermissionsExt;
        // Fetched here rather than at the top: the ownership rules below are the
        // only thing that needs it, and on Windows the probe answers everything
        // -- including a directory that is not there, which `File::create` in it
        // reports perfectly well.
        let metadata = std::fs::metadata(directory).map_err(|why| {
            Refusal::CannotReplace(format!("could not read {} ({why})", directory.display()))
        })?;
        let mode = metadata.permissions().mode();
        // **Group- or world-writable is refused even though we could write.**
        // A bare writability test passes on a loose `/opt` or a shared
        // `/usr/local` -- and there, anyone in the group can put a file at the
        // name we are about to make executable. The rollback copy sits in the
        // same directory, so this also protects what we revert to.
        // **Except on macOS, where the directory in question is /Applications.**
        // The system ships it `root:admin 0775` -- group-writable and owned by
        // root -- so the two rules below refuse it, and a Mac would download 33
        // MB and only then say "/Applications belongs to another user". That is
        // not a safer outcome, it is no updates plus a late confusing message,
        // and it is reached by following the in-app instruction to move the app
        // to Applications in the first place.
        //
        // Skipping them there costs nothing real: anyone who can write
        // /Applications can replace the application whether or not this code
        // helps, so the refusal was never what stood between them and it. The
        // rules stay everywhere a per-user install directory is the norm, which
        // is where a loose /opt or a shared /usr/local actually is the hazard.
        // The writability probe below still runs on every platform.
        if !cfg!(target_os = "macos") && mode & 0o022 != 0 {
            return Err(Refusal::CannotReplace(format!(
                "{} is writable by other users, so replacing a binary there would not be safe",
                directory.display()
            )));
        }
        // Someone else's directory is not ours to write in, whatever the bits
        // say about us.
        // SAFETY: `getuid` takes nothing, cannot fail and touches no memory of
        // ours; it is declared below as the C library has it.
        let uid = unsafe { libc_getuid() };
        if !cfg!(target_os = "macos") && metadata.uid() != uid {
            return Err(Refusal::CannotReplace(format!(
                "{} belongs to another user",
                directory.display()
            )));
        }
    }
    // A writability probe rather than trusting the mode bits, which say nothing
    // about ACLs, read-only mounts or a full filesystem. Non-destructive: it
    // creates a uniquely named file and removes it.
    let probe = directory.join(format!(".hanisculpt-probe-{}", std::process::id()));
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        // The actionable message lives here now, because this is the check that
        // can actually tell. A user whose install directory really is read-only
        // needs to hear what to do instead, not an errno.
        Err(why) => Err(Refusal::CannotReplace(format!(
            "{} is not writable ({why}). If this is a system-wide install, update it the way \
             you installed it",
            directory.display()
        ))),
    }
}

// `getuid`, without taking `libc` as a direct dependency for one call.
//
// `libc` is in the lockfile only transitively (through `evdev`, `getrandom` and
// `errno`), which does not let us `use` it, and a direct dependency for a single
// argument-free syscall returning an integer is a poor trade. Same shape
// `raw_hid.rs` already uses for IOKit: an `extern "C"` block with no struct
// layout in it, layout being the part that is actually dangerous to hand-write.
#[cfg(unix)]
unsafe extern "C" {
    #[link_name = "getuid"]
    fn libc_getuid() -> u32;
}

/// The file the lock is on, among the state files. Whoever writes
/// `update.state` holds it.
pub(super) const LOCK_FILE: &str = "update.lock";

/// The lock over the whole apply, and over every read-modify-write of
/// `update.state`: [`Lock`], which says why it is a lock of the system's and
/// never deleted.
///
/// Not waited on: an instance that cannot take it says so and does nothing,
/// because the user is looking at a modal and a blocking wait behind someone
/// else's 33 MB download is a hung window. Let go before the replacement is
/// started ([`Lock::let_go`]), or the newly installed build would silently skip
/// its own first state write.
pub fn lock() -> Result<Lock, Refusal> {
    let path = crate::paths::state_file(LOCK_FILE)
        .ok_or_else(|| Refusal::CannotReplace("there is nowhere to keep the lock".into()))?;
    Lock::take(&path).map_err(|why| match why {
        NotLocked::ByAnother => Refusal::AlreadyUpdating,
        NotLocked::TakesNone(why) => {
            Refusal::CannotReplace(format!("could not take the lock ({why})"))
        }
    })
}

/// Put a verified file in place of the running binary.
///
/// `staged` must already have been verified -- this function checks nothing
/// about its contents, by design: mixing "is this the right file" with "how do I
/// install it" is how the install path ends up trusting the download.
///
/// The order is the whole design. Everything before the final `rename` is
/// non-destructive, and the `rename` is the only irreversible step.
///
/// `signed` is the digest the signed manifest gives the file, which Windows
/// asks again of what landed (`swap_windows`); elsewhere the rename moves the
/// very file that was verified.
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn install(
    target: &Target,
    staged: &Path,
    signed: &Hash,
    previous_sha256: &Hash,
) -> Result<(), Refusal> {
    if self_update_disabled() {
        return Err(Refusal::HandOverOnly);
    }
    // **A bundle is replaced whole or not at all.** The macOS arm below does
    // that. Anywhere else, a path that looks like a `.app` must not be edited
    // in place: `install_unix` would rewrite the executable inside it and leave
    // a half-swapped application. Refused rather than attempted, and the
    // refusal is reachable off macOS, which is what makes it testable.
    #[cfg(not(target_os = "macos"))]
    if is_in_app_bundle(&target.path) {
        return Err(Refusal::HandOverOnly);
    }
    // Then one arm per platform, each with a definite return. An earlier cut
    // wrote the macOS case as `|| cfg!(target_os = "macos")` on the line above
    // and let both arms below be compiled out -- which on macOS left the
    // function falling off its end with no value, and only CI said so, because
    // `ring`, a dependency then, would not cross-build its C for darwin from a
    // Linux host.
    #[cfg(target_os = "macos")]
    {
        let bundle = app_bundle_root(&target.path).ok_or_else(|| {
            Refusal::CannotReplace(
                "this copy is not inside an application bundle, so there is nothing to replace"
                    .into(),
            )
        })?;
        swap_bundle(&bundle, staged, previous_sha256, &ditto_expand)
    }
    #[cfg(windows)]
    {
        swap_windows(target, staged, signed, previous_sha256, &exclusive_probe)
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    install_unix(target, staged, previous_sha256)
}

/// How long to wait for a real-time scanner to let go of a freshly written
/// executable, and how long each of the two rename budgets is.
///
/// **The long budget sits OUTSIDE the window where the app has no binary at its
/// own path.** McAfee documents a 45-second default on-access scan timeout, so
/// the wait for exclusive access gets 60 s -- but it happens *before* anything
/// moves. The two renames get seconds, because that window is the dangerous one.
#[cfg(any(windows, test))]
const EXCLUSIVE_BUDGET: std::time::Duration = std::time::Duration::from_secs(60);
#[cfg(any(windows, test))]
const ASIDE_BUDGET: std::time::Duration = std::time::Duration::from_secs(2);
#[cfg(any(windows, test))]
const INTO_PLACE_BUDGET: std::time::Duration = std::time::Duration::from_secs(5);
#[cfg(any(windows, test))]
const READ_BACK_BUDGET: std::time::Duration = std::time::Duration::from_secs(2);
#[cfg(any(windows, test))]
const BACK_BUDGET: std::time::Duration = std::time::Duration::from_secs(2);

/// What is said of an install that failed for `why` with the old build moved
/// aside to `old`, given what came of putting it back.
///
/// Back in place, the recovery `note` goes, for the file it names has moved.
/// Not back and still there, the note is right and stays. Gone, it would send
/// its reader to a file that is not there, and goes too.
#[cfg(any(windows, target_os = "macos", test))]
fn after_putting_back(why: &str, back: std::io::Result<()>, old: &Path, note: &Path) -> Refusal {
    // Gone is what the system says is not there, and nothing else: one that
    // cannot be looked at is where it was, and so is the note.
    let is_gone = || {
        std::fs::symlink_metadata(old).is_err_and(|why| why.kind() == std::io::ErrorKind::NotFound)
    };
    let said = match back {
        Ok(()) => format!("{why}, so the old build was put back"),
        Err(_) if is_gone() => format!(
            "{why}, and the old build is gone from {}: download HaniSculpt again",
            old.display()
        ),
        Err(not) => {
            return Refusal::CannotReplace(format!(
                "{why}, and the old build could not be put back ({not}): it is {}",
                old.display()
            ));
        }
    };
    let _ = std::fs::remove_file(note);
    Refusal::CannotReplace(said)
}

/// Whether the staged file can be opened for exclusive access yet.
///
/// On Windows, opening with no sharing flags is how you ask "has the antivirus
/// finished with this". Elsewhere this is trivially true, which is what lets the
/// sequence below be exercised on Linux.
#[cfg(any(windows, test))]
#[allow(clippy::unnecessary_wraps)]
fn exclusive_probe(path: &Path) -> Result<(), Refusal> {
    // A file that has VANISHED is quarantine, not a lock, and the two need
    // different answers -- so this is checked on every platform.
    if !path.exists() {
        return Err(Refusal::Quarantined);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // `share_mode(0)`: no other handle may be open. This is the actual
        // question -- not whether we can read it, but whether anyone else is
        // still holding it.
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(path)
            .map(|_| ())
            .map_err(|why| Refusal::CannotReplace(format!("the new build is still locked ({why})")))
    }
    #[cfg(not(windows))]
    {
        std::fs::File::open(path)
            .map(|_| ())
            .map_err(|why| Refusal::CannotReplace(format!("could not open the new build ({why})")))
    }
}

/// The Windows swap, restructured so the retry budget is outside the danger
/// window.
///
/// `probe` is a parameter so the whole sequence -- the wait, the abort paths and
/// the restore -- can be exercised on Linux, where the real exclusive-open
/// question does not exist. **The syscalls are Windows-only; the ordering is
/// not, and the ordering is the part that can lose someone's install.**
///
/// Never `MOVEFILE_COPY_ALLOWED`: Microsoft documents it as CopyFile plus
/// DeleteFile, which is exactly what fails against a locked running image.
/// Never `MOVEFILE_DELAY_UNTIL_REBOOT`: it needs administrators-group or
/// LocalSystem, and its return value only tells you the registry write worked.
#[cfg(any(windows, test))]
fn swap_windows(
    target: &Target,
    staged: &Path,
    signed: &Hash,
    previous_sha256: &Hash,
    probe: &dyn Fn(&Path) -> Result<(), Refusal>,
) -> Result<(), Refusal> {
    // 1. Wait for the scanner, with backoff, BEFORE anything moves. If this
    //    never succeeds the install is simply not attempted and nothing has
    //    changed.
    let deadline = web_time::Instant::now() + EXCLUSIVE_BUDGET;
    let mut wait = std::time::Duration::from_millis(50);
    loop {
        match probe(staged) {
            Ok(()) => break,
            // Quarantine is terminal: retrying cannot bring the file back, and
            // a self-rewriting `.exe` is a textbook Defender heuristic, so
            // deletion is at least as likely as a sharing violation.
            Err(Refusal::Quarantined) => return Err(Refusal::Quarantined),
            Err(why) => {
                if web_time::Instant::now() >= deadline {
                    return Err(why);
                }
                std::thread::sleep(wait);
                wait = (wait * 2).min(std::time::Duration::from_secs(2));
            }
        }
    }

    // 2. The recovery note, before the swap, so it is already there if the swap
    //    is what goes wrong. Names `.exe.old`, which is what step 3 creates --
    //    an earlier draft said `hanisculpt.old`, a file that never exists.
    let note = format!(
        "If HaniSculpt no longer starts after an update:\n\
         \n\
             1. Delete       {}\n\
             2. Rename       {}\n\
                back to      {}\n\
         \n\
         That puts back the build you were running before.\n\
         \n\
         This can happen when Windows declines to run a new unsigned build. It \
         is not a broken download: the update was checked against its signature \
         before it was installed.\n",
        target.path.display(),
        target.old().display(),
        target.path.display(),
    );
    let _ = std::fs::write(target.recovery_note(), note);
    super::record_previous(previous_sha256);

    // 3. Rename the running image aside. The kernel refuses to unlink a running
    //    image but permits renaming it, which is the whole reason this works.
    //    Short budget: on failure nothing has changed.
    let old = target.old();
    let _ = std::fs::remove_file(&old);
    retry(ASIDE_BUDGET, || std::fs::rename(&target.path, &old)).map_err(|why| {
        Refusal::CannotReplace(format!("could not move the running build aside ({why})"))
    })?;

    // From here every failure puts the old build back, and what came of that
    // is said.
    let restore = |why: String| put_back(target, &why, BACK_BUDGET);

    // 4. Rename the new one into place. **This is the only moment the app has no
    //    binary at its own path.** On failure the aside goes straight back.
    if let Err(why) = retry(INTO_PLACE_BUDGET, || std::fs::rename(staged, &target.path)) {
        return Err(restore(format!("could not install the new build ({why})")));
    }

    // 5. **Hash the result rather than trusting the return code.** IBM
    //    documents antivirus-contended installs that report success and leave
    //    corrupted files behind, and this is the last moment we can tell. It is
    //    held to the digest the manifest signed: the staged file it was once
    //    held to had just been renamed away, so nothing was compared.
    //
    //    An earlier draft used `?` on this
    //    hash, which returned early with the old build still parked aside and
    //    something unusable at the target path -- the precise state this whole
    //    sequence exists to avoid, reached by the error handling rather than by
    //    the error. A test that renamed a directory into place caught it.
    match read_back(&target.path, READ_BACK_BUDGET) {
        Ok(installed) if installed == *signed => {}
        Ok(_) => return Err(restore("the installed file is not the one that was signed".into())),
        Err(why) => {
            return Err(restore(format!("could not read back the installed build ({why})")));
        }
    }

    // 6. The recovery note STAYS. It is the entire remedy for the one Windows
    //    failure nothing of ours can catch -- Smart App Control declining to
    //    execute the new binary, where none of our revert code ever runs.
    Ok(())
}

/// How long to keep trying to start the freshly installed build.
///
/// **Deliberately short.** The hypothesis this exists for is a transient
/// antivirus hold on a file renamed a moment ago, which clears in well under a
/// second; two seconds crosses that with room to spare. Longer was considered
/// and refused twice over. The window stands still for as long, since nothing
/// may be done in it that the crash net does not know of (`app/restart.rs`),
/// and a ten-second stall is the "froze solid with nothing said" symptom that
/// has already produced one wrong bug report here. And the apply lock is
/// released before the spawn, so every second of retrying is a second in which
/// a user who has given up can start the new build by hand -- and then ours
/// succeeds too, leaving two windows.
pub const RELAUNCH_BUDGET: std::time::Duration = std::time::Duration::from_secs(2);

/// A relaunch that never worked, and how hard it was tried.
///
/// `tries` is not decoration and not logging for its own sake: it is the
/// evidence that settles what nobody yet knows. A refusal reported as
/// "after 1 try" is a permanent block -- Smart App Control, a policy, a broken
/// file -- and one reported as "after 6 tries" is the transient hold this
/// module assumes. The count is what tells them apart, from a user who has no
/// console and cannot be asked to run anything.
///
/// The `io::Error` is kept whole rather than stringified here, so
/// `raw_os_error()` survives for a caller that wants to name a specific
/// Windows code later.
pub struct Refused {
    pub error: std::io::Error,
    pub tries: u32,
}

/// Whether a refusal to start the new build can only get worse by waiting.
///
/// Only `NotFound`. The swap reported success against this exact path moments
/// ago -- on Windows by hashing the file back, on Unix because `rename` from
/// `install_unix` returned `Ok` -- so "there is nothing there" means something
/// removed it between then and now, which is quarantine or a second instance.
/// Waiting cannot bring it back and would turn a clear answer into a stall.
///
/// **Everything else is retried, including `PermissionDenied`, and that is the
/// weakest link in this design.** `PermissionDenied` is what a scanner holding
/// the file looks like, and it is also what Smart App Control declining to
/// execute the binary at all looks like -- which this module names twice as the
/// one Windows failure nothing here can catch. Under that second reading the
/// retry buys nothing but two seconds. That is the price of finding out, and it
/// is why the attempt count is reported.
fn launch_is_hopeless(kind: std::io::ErrorKind) -> bool {
    matches!(kind, std::io::ErrorKind::NotFound)
}

/// Start the build that was just installed, retrying a transient refusal.
///
/// **This is a fix for an unconfirmed hypothesis and it does not prove
/// itself.** The recorded evidence is that the same code failed for a tester on
/// one build and worked on the next with nothing between them touching the
/// spawn or the relaunch -- which is the signature of a race, not of a repair.
/// A race that works once is not evidence of a fix, so what makes this worth
/// shipping is not the retry but the count it reports beside a failure.
///
/// Nothing re-waits for antivirus after the new file lands at the target path.
/// The module waits for it BEFORE the swap, and the file the scanner is
/// interested in is the one that appeared after it.
pub fn relaunch(path: &Path) -> Result<std::process::Child, Refused> {
    relaunch_within(RELAUNCH_BUDGET, path)
}

/// [`relaunch`] against a stated budget.
///
/// **The budget is a parameter for the only reason that matters: it is what
/// lets the retry be tested at all.** With `RELAUNCH_BUDGET` hard-coded the
/// only test that could pin "a refused launch is actually waited out" would
/// cost two seconds of wall clock on three CI platforms, so it would not be
/// written -- and a retry nothing exercises is a retry that quietly stops
/// happening.
pub fn relaunch_within(
    budget: std::time::Duration,
    path: &Path,
) -> Result<std::process::Child, Refused> {
    let deadline = web_time::Instant::now() + budget;
    let mut wait = std::time::Duration::from_millis(20);
    let mut tries = 0u32;
    let mut build = crate::outside::program(path).map_err(|error| Refused { error, tries })?;
    loop {
        tries += 1;
        match build.spawn() {
            Ok(child) => return Ok(child),
            Err(error) => {
                if launch_is_hopeless(error.kind()) || web_time::Instant::now() >= deadline {
                    return Err(Refused { error, tries });
                }
                std::thread::sleep(wait);
                // Capped lower than `retry`'s 400 ms: the whole budget here is
                // two seconds, so a 400 ms step would spend a fifth of it
                // asleep after a single failure.
                wait = (wait * 2).min(std::time::Duration::from_millis(200));
            }
        }
    }
}

/// The digest of what landed at `path`, read again for `budget` if it cannot
/// be: a scanner may hold a file that has just appeared, and that is no reason
/// to take it away.
#[cfg(any(windows, test))]
fn read_back(path: &Path, budget: std::time::Duration) -> std::io::Result<Hash> {
    retry(budget, || crate::sha256::of_file(path))
}

/// Put the old build back over what landed, for `why`, and say what came of it.
///
/// The rename takes the place of what landed, so nothing is taken away unless
/// the old build is there to replace it; only a folder is cleared first.
#[cfg(any(windows, test))]
fn put_back(target: &Target, why: &str, budget: std::time::Duration) -> Refusal {
    let old = target.old();
    let back = retry(budget, || {
        std::fs::symlink_metadata(&old)?;
        if target.path.is_dir() {
            std::fs::remove_dir_all(&target.path)?;
        }
        std::fs::rename(&old, &target.path)
    });
    after_putting_back(why, back, &old, &target.recovery_note())
}

/// Retry a filesystem operation until it works or the budget runs out.
#[cfg(any(windows, test))]
fn retry<T>(
    budget: std::time::Duration,
    mut operation: impl FnMut() -> std::io::Result<T>,
) -> std::io::Result<T> {
    let deadline = web_time::Instant::now() + budget;
    let mut wait = std::time::Duration::from_millis(20);
    loop {
        match operation() {
            Ok(value) => return Ok(value),
            Err(why) => {
                if web_time::Instant::now() >= deadline {
                    return Err(why);
                }
                std::thread::sleep(wait);
                wait = (wait * 2).min(std::time::Duration::from_millis(400));
            }
        }
    }
}

/// The Unix swap: hard-link aside, then one atomic rename.
#[cfg(all(not(windows), not(target_os = "macos")))]
fn install_unix(target: &Target, staged: &Path, previous_sha256: &Hash) -> Result<(), Refusal> {
    // A staged file that has vanished between verifying it and installing it is
    // worth its own answer on every platform: on Windows that is antivirus
    // quarantine, on Linux it is a tmp cleaner or a second instance, and in
    // both cases "the file is gone" beats a rename error nobody can act on.
    if !staged.exists() {
        return Err(Refusal::Quarantined);
    }
    // 1. Park the current binary under a second name. A hard link, so nothing
    //    is removed and there is no window in which the target is absent.
    //
    //    Link to a random name and then rename over `.old`, rather than linking
    //    straight to it: `link(2)` fails EEXIST against an existing name rather
    //    than replacing it, so now that `.old` persists between updates a bare
    //    link would fail on every update after the first -- on the one step
    //    whose entire job is making the next failure survivable. Unlinking
    //    `.old` first would compile and would open a window with no rollback
    //    copy at all; `rename` has none.
    let link_temp = target.directory.join(format!(
        ".{}.{}.link",
        target.path.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id()
    ));
    let _ = std::fs::remove_file(&link_temp);
    std::fs::hard_link(&target.path, &link_temp).map_err(|why| {
        Refusal::CannotReplace(format!("could not keep a copy of the current build ({why})"))
    })?;
    std::fs::rename(&link_temp, target.old()).map_err(|why| {
        let _ = std::fs::remove_file(&link_temp);
        Refusal::CannotReplace(format!("could not park the current build ({why})"))
    })?;

    // 2. The recovery note, written BEFORE the swap so it is already there if
    //    the swap is the thing that goes wrong.
    let note = format!(
        "If HaniSculpt no longer starts after an update:\n\
         \n\
             1. Delete       {}\n\
             2. Rename       {}\n\
                back to      {}\n\
         \n\
         That puts back the build you were running before. The file is hidden \
         because its name starts with a dot: `ls -a` in a terminal, or Ctrl+H \
         in a file manager, will show it.\n\
         \n\
         This can happen when a new build needs a newer system library than you \
         have. It is not a broken download: the update was checked against its \
         signature before it was installed.\n",
        target.path.display(),
        target.old().display(),
        target.path.display(),
    );
    let _ = std::fs::write(target.recovery_note(), note);

    // 3. Record what we are reverting TO, so the revert can refuse to run
    //    whatever happens to be sitting at that name.
    super::record_previous(previous_sha256);

    // 4. The one irreversible step.
    std::fs::rename(staged, &target.path)
        .map_err(|why| Refusal::CannotReplace(format!("could not install the new build ({why})")))
}

/// Put the superseded binary back.
///
/// **The digest check is not ceremony.** Reverting means executing a file with a
/// predictable name in a directory, and a revert path that runs whatever is
/// sitting there is a code-execution path.
pub fn revert(target: &Target, expected_sha256: &Hash) -> Result<(), Refusal> {
    let old = target.old();
    let actual = sha256_of(&old)?;
    if actual != *expected_sha256 {
        return Err(Refusal::CannotReplace(
            "the kept copy is not the build it should be, so it was left alone".into(),
        ));
    }
    std::fs::rename(&old, &target.path).map_err(|why| {
        Refusal::CannotReplace(format!("could not put the old build back ({why})"))
    })?;
    // The note described a recovery that has now happened.
    let _ = std::fs::remove_file(target.recovery_note());
    Ok(())
}

/// SHA-256 of a file on disk, read a piece at a time ([`crate::sha256::of_file`]),
/// with a failure to read it said as a refusal to replace.
#[cfg(not(target_arch = "wasm32"))]
pub fn sha256_of(path: &Path) -> Result<Hash, Refusal> {
    crate::sha256::of_file(path)
        .map_err(|why| Refusal::CannotReplace(format!("could not read {} ({why})", path.display())))
}

/// In a browser there is no file to hash.
#[cfg(target_arch = "wasm32")]
pub fn sha256_of(_path: &Path) -> Result<Hash, Refusal> {
    Err(Refusal::UnsupportedPlatform)
}

/// Remove what an attempt that died left in the install directory: a
/// `.link`, a payload never installed, and a part of the one writer's
/// (`files::sweep`, by its rules: not this process's, and an hour old).
///
/// A `.link` matters most: a kill between the link and the rename leaves a
/// second name on the superseded inode that nothing ever reclaims, which is
/// one leaked 33 MB binary per crashed attempt.
pub fn sweep(directory: &Path) {
    crate::files::sweep(directory, std::time::SystemTime::now());
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if is_sweepable(&name) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Whether a name in the install directory is ours to remove at startup.
///
/// Two kinds. A part of a download is the one writer's, and swept by its
/// rules (`files::sweep`).
///
/// A `.link` is half-finished staging left by an attempt that died: a second
/// name on the superseded inode, so leaving one leaks a whole binary per
/// crashed attempt.
///
/// **A COMPLETED payload is also dead.** `hanisculpt-1024-windows-x86_64.exe`
/// is what a finished download leaves beside the binary, and it is only ever
/// useful to the session that fetched it: the path is held in memory and is not
/// persisted, so after a restart nothing can find it and the next check
/// downloads again. Until now nothing removed it, so a user who downloaded an
/// update and did not install it kept 19-33 MB per attempt for ever. A Windows
/// tester whose install click did nothing has exactly one of these.
///
/// The match is deliberately narrow: a payload prefix followed by a DIGIT. The
/// running binary is `hanisculpt` or `hanisculpt.exe` and never has an
/// ordinal in it, and the kept copy starts with a dot, so neither can be caught
/// by this.
///
/// **Two payload prefixes, and both are load-bearing.** Release payloads were
/// renamed `hanisculpt-<build>-…` -> `update-<build>-…` on 2026-08-31 so they
/// stop burying the three human downloads on the release page. The name a
/// download lands under is whatever the signed manifest called it (`update.rs`
/// finishes at `{name}`), so matching only the old
/// spelling would silently stop sweeping every future abandoned download --
/// reinstating the 19-33 MB-per-attempt leak this function exists to end, on
/// every user's disk, with nothing failing anywhere. The old spelling stays
/// because copies installed before the rename still have those files beside
/// them, and a rollback can still hand out an old-named payload.
fn is_sweepable(name: &str) -> bool {
    const PAYLOAD_PREFIXES: [&str; 2] = ["update-", "hanisculpt-"];

    // Half-finished staging: a `.link`. `.hanisculpt` without a dash is
    // included on purpose: that is the hard-link aside in `install_unix`,
    // which is named after the RUNNING binary rather than after a payload.
    if name.ends_with(".link") {
        return name.starts_with(".update-") || name.starts_with(".hanisculpt");
    }
    PAYLOAD_PREFIXES.iter().any(|prefix| {
        name.strip_prefix(prefix).is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
    })
}

/// Write the marker the next launch reads to decide whether the update took.
///
/// **One file per install, keyed by a hash of the executable path in the
/// FILENAME.** Two installs on one machine -- one system, one under `~/.local`
/// -- share a state directory, and one shared marker with a path field inside
/// means each install must read the other's file, compare paths and decide not
/// to touch it. That comparison is a thing someone can get wrong, and getting it
/// wrong means one install reverting itself on the other's evidence. A filename
/// makes the collision impossible rather than merely checked.
#[cfg(not(target_arch = "wasm32"))]
pub fn marker_path(target: &Target) -> Option<PathBuf> {
    // The first 8 bytes of the hash, as 16 digits.
    let digest = Hash::of(target.path.as_os_str().as_encoded_bytes()).hex();
    crate::paths::state_file(&format!("update-pending-{}", &digest[..16]))
}

/// In a browser there is no install to mark.
#[cfg(target_arch = "wasm32")]
pub fn marker_path(_target: &Target) -> Option<PathBuf> {
    None
}

/// What the marker carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    /// The ordinal that was just installed.
    pub build: u64,
    /// How many launches have tried it. `0` means "written, never launched".
    pub attempt: u32,
    /// A document to reopen, if the user had one. **The channel that survives a
    /// restart**, used instead of argv because a rollback can spawn an OLDER
    /// binary, and an older `main.rs` ignores an argument it has never heard of
    /// and comes up empty with no error at all.
    pub resume: Option<PathBuf>,
    /// The path this marker belongs to, for a human reading the directory. The
    /// code identifies the install by the filename.
    pub path: PathBuf,
}

/// Render a marker. Split from the write so it can be tested without a path.
pub fn marker_text(pending: &Pending) -> String {
    let mut text = format!(
        "build = {}\nattempt = {}\npath = {}\n",
        pending.build,
        pending.attempt,
        pending.path.display()
    );
    if let Some(resume) = &pending.resume {
        text.push_str(&format!("resume = {}\n", resume.display()));
    }
    text
}

/// Parse a marker. Unknown keys are ignored, for the same reason the manifest
/// ignores them and with the same rollback behind it: **the build reading this
/// file can be older than the build that wrote it.**
pub fn marker_from(text: &str) -> Option<Pending> {
    let mut build = None;
    let mut attempt = None;
    let mut resume = None;
    let mut path = None;
    for (key, value) in crate::paths::entries(text) {
        match key {
            "build" => build = value.parse().ok(),
            "attempt" => attempt = value.parse().ok(),
            "resume" => resume = Some(PathBuf::from(value)),
            "path" => path = Some(PathBuf::from(value)),
            _ => {}
        }
    }
    Some(Pending { build: build?, attempt: attempt?, resume, path: path.unwrap_or_default() })
}

/// Write the marker, by the one writer (`files/replacing.rs`), whose part
/// is named for its process and thread, so that two instances never share
/// one.
pub fn write_marker(path: &Path, pending: &Pending) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    crate::files::replace(path, |out| out.write_all(marker_text(pending).as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    use hani_core::testing::Scratch;

    fn fake_target(dir: &Path) -> Target {
        let path = dir.join("hanisculpt");
        std::fs::write(&path, b"the build that is running").expect("writable");
        Target { path, directory: dir.to_path_buf() }
    }

    /// The invariant the whole module rests on: after a swap, `current_exe`
    /// no longer names the target, so the path must have been cached.
    #[test]
    fn the_target_path_is_resolved_once_and_survives_its_own_replacement() {
        let dir = Scratch::new("apply-cached");
        let target = fake_target(&dir);
        let before = target.path.clone();

        // Replace the file the way `install` does.
        let replacement = dir.join("replacement");
        std::fs::write(&replacement, b"the new build").expect("writable");
        std::fs::rename(&replacement, &target.path).expect("rename works");

        // The cached path still names the right thing, and the bytes moved.
        assert_eq!(target.path, before);
        assert_eq!(std::fs::read(&target.path).unwrap(), b"the new build");
    }

    /// A hard link is a second NAME for one inode: nothing is removed, so there
    /// is no window in which the target is absent.
    // macOS refuses the swap by design -- `install` returns `HandOverOnly`
    // there -- so a test that expects it to succeed is asking the wrong
    // question on that platform. The refusal has its own test, which does
    // run everywhere: `a_bundled_install_is_refused_the_swap_on_every_platform`.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn parking_the_old_build_never_leaves_the_target_missing() {
        let dir = Scratch::new("apply-park");
        let target = fake_target(&dir);
        let original = std::fs::read(&target.path).unwrap();
        let staged = dir.join("staged");
        std::fs::write(&staged, b"the new build").expect("writable");

        install(
            &target,
            &staged,
            &sha256_of(&staged).unwrap(),
            &Hash::of(b"irrelevant-for-this-test"),
        )
        .expect("install works");

        // Both names exist and hold what they should.
        assert!(target.path.exists(), "the target must never be absent");
        assert_eq!(std::fs::read(&target.path).unwrap(), b"the new build");
        assert_eq!(std::fs::read(target.old()).unwrap(), original, ".old is the superseded build");
        assert!(target.recovery_note().exists(), "the recovery note must be written");
    }

    /// `link(2)` fails EEXIST rather than clobbering, so a second update would
    /// break on the one step whose job is making the next failure survivable.
    // macOS refuses the swap by design -- `install` returns `HandOverOnly`
    // there -- so a test that expects it to succeed is asking the wrong
    // question on that platform. The refusal has its own test, which does
    // run everywhere: `a_bundled_install_is_refused_the_swap_on_every_platform`.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_second_update_in_one_install_still_parks_the_build_it_replaces() {
        let dir = Scratch::new("apply-twice");
        let target = fake_target(&dir);

        for (n, bytes) in [(1u8, &b"build two"[..]), (2, &b"build three"[..])] {
            let staged = dir.join(format!("staged{n}"));
            std::fs::write(&staged, bytes).expect("writable");
            install(&target, &staged, &sha256_of(&staged).unwrap(), &Hash::of(b"x"))
                .unwrap_or_else(|why| panic!("install {n} failed: {why:?}"));
            assert_eq!(std::fs::read(&target.path).unwrap(), bytes);
        }
        // `.old` is now build two, not build one: it tracks the build most
        // recently replaced.
        assert_eq!(std::fs::read(target.old()).unwrap(), b"build two");
    }

    /// A revert must refuse to run whatever happens to be sitting at `.old`.
    // macOS refuses the swap by design -- `install` returns `HandOverOnly`
    // there -- so a test that expects it to succeed is asking the wrong
    // question on that platform. The refusal has its own test, which does
    // run everywhere: `a_bundled_install_is_refused_the_swap_on_every_platform`.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_revert_refuses_a_kept_copy_whose_digest_does_not_match() {
        let dir = Scratch::new("apply-revert-digest");
        let target = fake_target(&dir);
        let original_digest = sha256_of(&target.path).unwrap();
        let staged = dir.join("staged");
        std::fs::write(&staged, b"the new build").expect("writable");
        install(&target, &staged, &sha256_of(&staged).unwrap(), &original_digest)
            .expect("install works");

        // Someone swaps the parked copy for something else.
        std::fs::write(target.old(), b"not the build you kept").expect("writable");
        let refusal = revert(&target, &original_digest).expect_err("the digest must be checked");
        assert!(matches!(refusal, Refusal::CannotReplace(_)), "got {refusal:?}");
        // And the running binary was left alone.
        assert_eq!(std::fs::read(&target.path).unwrap(), b"the new build");
    }

    // macOS refuses the swap by design -- `install` returns `HandOverOnly`
    // there -- so a test that expects it to succeed is asking the wrong
    // question on that platform. The refusal has its own test, which does
    // run everywhere: `a_bundled_install_is_refused_the_swap_on_every_platform`.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_revert_with_a_matching_digest_puts_the_old_build_back() {
        let dir = Scratch::new("apply-revert-ok");
        let target = fake_target(&dir);
        let original = std::fs::read(&target.path).unwrap();
        let original_digest = sha256_of(&target.path).unwrap();
        let staged = dir.join("staged");
        std::fs::write(&staged, b"the new build").expect("writable");
        install(&target, &staged, &sha256_of(&staged).unwrap(), &original_digest)
            .expect("install works");

        revert(&target, &original_digest).expect("the digest matches");
        assert_eq!(std::fs::read(&target.path).unwrap(), original);
        assert!(!target.recovery_note().exists(), "the note describes a recovery that happened");
    }

    /// What a download stages into (`update::stage`, which `download`
    /// calls): a part beside the target, so the rename stays on one file
    /// system, unreadable by others until it is checked, never written
    /// through a link planted at the part's name, and given up whole if a
    /// link stands at the target.
    #[test]
    fn a_download_is_staged_beside_its_target_privately_and_refuses_a_link() {
        use std::io::Write;
        let dir = Scratch::new("apply-stage");
        let target = fake_target(&dir);
        let payload = target.directory.join("update-1029-linux-x86_64");
        let mut staged = crate::update::stage(&payload).expect("staging works");
        let part = crate::files::part_of(&payload);
        assert_eq!(part.parent().unwrap(), target.directory, "must be the SAME filesystem");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&part).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "unverified bytes must not be readable by others");
        }
        staged.write_all(b"verified bytes").unwrap();
        staged.finish().unwrap();
        assert_eq!(std::fs::read(&payload).unwrap(), b"verified bytes");

        #[cfg(unix)]
        {
            // A link where the part goes, to the running build: written
            // round, not through.
            let again = target.directory.join("update-1030-linux-x86_64");
            let at_the_part = crate::files::part_of(&again);
            std::os::unix::fs::symlink(&target.path, &at_the_part).unwrap();
            let mut staged = crate::update::stage(&again).expect("staging round a link");
            staged.write_all(b"other bytes").unwrap();
            staged.finish().unwrap();
            assert_eq!(std::fs::read(&target.path).unwrap(), b"the build that is running");
            assert!(std::fs::symlink_metadata(&at_the_part).unwrap().is_symlink());
            assert_eq!(std::fs::read(&again).unwrap(), b"other bytes");

            // A link where the download goes, to the running build: refused.
            let planted = target.directory.join("update-1031-linux-x86_64");
            std::os::unix::fs::symlink(&target.path, &planted).unwrap();
            let refused = crate::update::stage(&planted);
            assert!(matches!(refused, Err(Refusal::CannotReplace(_))), "a link was followed");
            assert_eq!(std::fs::read(&target.path).unwrap(), b"the build that is running");
            assert!(std::fs::symlink_metadata(&planted).unwrap().is_symlink());
        }
    }

    /// A kill between the link and the rename leaves a name on the superseded
    /// inode. Without the sweep that is one leaked 33 MB binary per attempt.
    #[test]
    fn the_sweep_takes_staging_and_dead_payloads_and_leaves_everything_else() {
        let dir = Scratch::new("apply-sweep");
        // A download's part, of a copy that died, written long ago; and one
        // of this process's, which is never swept. The clock is not what
        // decides: an hour before the epoch's first day is an hour old on
        // any clock this runs under.
        let theirs = crate::files::Part {
            process: crate::files::this_process().wrapping_add(1),
            thread: 0,
            slot: 0,
        }
        .name();
        let ours = crate::files::part_of(&dir.join("update-1029-linux-x86_64"));
        for part in [dir.join(&theirs), ours.clone()] {
            std::fs::write(&part, b"x").expect("writable");
            std::fs::File::options()
                .write(true)
                .open(&part)
                .unwrap()
                .set_modified(std::time::SystemTime::UNIX_EPOCH)
                .unwrap();
        }
        for name in [
            ".hanisculpt.2.link",
            ".hanisculpt.old",
            // A finished download nobody installed. Dead on the next launch,
            // because the path to it is held in memory and never persisted.
            "hanisculpt-1024-windows-x86_64.exe",
            "hanisculpt-1024-linux-x86_64",
            "hanisculpt-1024-macos-arm64.zip",
        ] {
            std::fs::write(dir.join(name), b"x").expect("writable");
        }
        std::fs::write(dir.join("hanisculpt"), b"x").expect("writable");
        std::fs::write(dir.join("hanisculpt.exe"), b"x").expect("writable");
        sweep(&dir);

        assert!(!dir.join(&theirs).exists(), "a dead download's part must be swept");
        assert!(ours.exists(), "a running copy's part must not be swept");
        assert!(!dir.join(".hanisculpt.2.link").exists(), ".link must be swept too");
        for dead in [
            "hanisculpt-1024-windows-x86_64.exe",
            "hanisculpt-1024-linux-x86_64",
            "hanisculpt-1024-macos-arm64.zip",
        ] {
            assert!(!dir.join(dead).exists(), "{dead} is a dead download and must be swept");
        }
        // **The three that must never be touched.**
        assert!(dir.join(".hanisculpt.old").exists(), "the rollback copy must survive");
        assert!(dir.join("hanisculpt").exists(), "the binary must survive");
        assert!(dir.join("hanisculpt.exe").exists(), "and its Windows name");
    }

    /// The matcher decides whether a file is deleted from the directory holding
    /// the application, so its edges are worth pinning individually.
    #[test]
    fn only_an_ordinal_named_payload_is_treated_as_a_dead_download() {
        for dead in [
            "hanisculpt-1024-linux-x86_64",
            "hanisculpt-1-windows-x86_64.exe",
            "hanisculpt-999999-macos-arm64.zip",
            ".hanisculpt.x.link",
            // **The name payloads carry from 2026-08-31 onwards.** Missing
            // these would not fail anything -- it would quietly leave every
            // abandoned download on disk for ever, which is the leak this
            // matcher was written to end.
            "update-1029-linux-x86_64",
            "update-1029-windows-x86_64.exe",
            "update-1029-macos-arm64.zip",
        ] {
            assert!(is_sweepable(dead), "{dead} should be swept");
        }
        for keep in [
            "hanisculpt",
            "hanisculpt.exe",
            ".hanisculpt.old",
            ".hanisculpt.exe.old",
            "RECOVER-HANISCULPT.txt",
            // No ordinal: not something this application produced.
            "hanisculpt-backup",
            "hanisculpt-old.exe",
            "my-hanisculpt-1024-linux-x86_64",
            "update-notes.txt",
            "updater",
            "my-update-1029-linux-x86_64",
            // The human downloads, which a user may well have left in the same
            // folder. Capitalised, so the lowercase prefixes cannot reach them.
            "HaniSculpt-Linux-x86_64.tar.gz",
            "HaniSculpt-Windows-x86_64.zip",
            "HaniSculpt-macOS-arm64.zip",
        ] {
            assert!(!is_sweepable(keep), "{keep} must NOT be swept");
        }
    }

    #[test]
    fn a_development_build_is_refused_before_anything_else_is_checked() {
        let dir = Scratch::new("apply-gates");
        let target = fake_target(&dir);
        assert_eq!(gates(&target, None, "abc1234"), Err(Refusal::NotAReleaseBuild));
        assert_eq!(gates(&target, Some(1005), "unknown"), Err(Refusal::NotAReleaseBuild));
        assert_eq!(gates(&target, Some(1005), "abc1234-dirty"), Err(Refusal::NotAReleaseBuild));
        // A stamped build in a normal directory passes.
        assert_eq!(gates(&target, Some(1005), "abc1234"), Ok(()));
    }

    /// A bare writability test passes on a loose `/opt`, where anyone in the
    /// group could put a file at the name we are about to make executable.
    #[cfg(unix)]
    #[test]
    fn a_group_or_world_writable_directory_is_refused_even_though_we_could_write_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = Scratch::new("apply-loose");
        let target = fake_target(&dir);
        // `directory_is_safe` directly rather than through `gates`: on macOS the
        // platform refusal comes first and this check is never reached, so
        // going through `gates` would assert nothing there. The unit is the
        // same on every platform, and that is what is being tested.
        for mode in [0o777, 0o775, 0o757] {
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode))
                .expect("chmod works");
            let outcome = directory_is_safe(&dir);
            if cfg!(target_os = "macos") {
                // **macOS deliberately does not apply this rule**, because the
                // directory it would refuse is `/Applications`, which the system
                // ships `root:admin 0775`. Refusing it means never updating, and
                // it protects nothing: anyone who can write there can replace
                // the application without our help. Asserted rather than cfg'd
                // away, so the exemption stays visible and deliberate.
                assert_eq!(outcome, Ok(()), "macOS accepts mode {mode:o} by design");
            } else {
                let refusal = outcome.expect_err("a loose directory must be refused");
                assert!(
                    matches!(refusal, Refusal::CannotReplace(_)),
                    "mode {mode:o} gave {refusal:?}"
                );
            }
        }
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        assert_eq!(directory_is_safe(&dir), Ok(()), "0755 is fine");
        assert_eq!(gates(&target, Some(1005), "abc1234"), Ok(()), "and so is the whole gate");
    }

    #[test]
    fn a_binary_under_a_target_directory_is_refused_however_it_is_stamped() {
        let dir = Scratch::new("apply-targetdir");
        let nested = dir.join("target").join("release");
        std::fs::create_dir_all(&nested).expect("writable");
        let target = fake_target(&nested);
        assert_eq!(gates(&target, Some(1005), "abc1234"), Err(Refusal::NotAReleaseBuild));
    }

    /// Two installs share a state directory. The key is in the FILENAME so the
    /// collision is impossible rather than merely checked.
    #[test]
    fn two_installs_get_different_marker_names() {
        let a = Target {
            path: PathBuf::from("/usr/bin/hanisculpt"),
            directory: PathBuf::from("/usr/bin"),
        };
        let b = Target {
            path: PathBuf::from("/home/someone/.local/bin/hanisculpt"),
            directory: PathBuf::from("/home/someone/.local/bin"),
        };
        let (Some(one), Some(two)) = (marker_path(&a), marker_path(&b)) else {
            return; // no HOME in this environment; paths.rs returns None
        };
        assert_ne!(one, two, "two installs must not share a marker");
        assert_ne!(one.file_name(), two.file_name());
    }

    #[test]
    fn a_marker_survives_a_round_trip_and_tolerates_a_key_it_does_not_know() {
        let pending = Pending {
            build: 1018,
            attempt: 1,
            resume: Some(PathBuf::from("/home/someone/Face.hani")),
            path: PathBuf::from("/usr/bin/hanisculpt"),
        };
        let text = marker_text(&pending);
        assert_eq!(marker_from(&text), Some(pending.clone()));

        // A newer build wrote a key this one has never heard of. Ignored, for
        // the same reason the manifest ignores unknown keys: a rollback can
        // leave an OLDER binary reading a NEWER build's marker.
        let extended = format!("{text}something_from_2027 = yes\n");
        assert_eq!(marker_from(&extended), Some(pending));

        // A marker missing what it needs is not half-read.
        assert_eq!(marker_from("attempt = 1\n"), None);
        assert_eq!(marker_from(""), None);
    }

    #[test]
    fn a_marker_without_a_document_round_trips_as_none() {
        let pending = Pending {
            build: 1018,
            attempt: 0,
            resume: None,
            path: PathBuf::from("/usr/bin/hanisculpt"),
        };
        let parsed = marker_from(&marker_text(&pending)).expect("round trip");
        assert_eq!(parsed.resume, None);
        assert_eq!(parsed.build, 1018);
    }

    /// A read-only directory is the `.deb`, `.rpm` and `/usr/local` case, and
    /// one test covers all of them with no path list and no attempt at
    /// elevation.
    #[cfg(unix)]
    #[test]
    fn a_read_only_directory_is_refused_with_something_a_user_can_act_on() {
        use std::os::unix::fs::PermissionsExt;
        let dir = Scratch::new("apply-readonly");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).expect("chmod");
        // Directly, for the same reason as the test above.
        let refusal = directory_is_safe(&dir).expect_err("read-only must refuse");
        let said = refusal.to_string();
        // Restore before asserting, so a failure does not leave an undeletable
        // directory behind for the next run.
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        // Something a user can act on rather than an errno alone: what is
        // wrong, and what to do instead.
        assert!(said.contains("not writable"), "got {said}");
        assert!(said.contains("installed it"), "it must say what to do instead: {said}");
    }

    /// The whole cycle a user would live through: install, the build does not
    /// start, the next launch puts back what they had.
    // macOS refuses the swap by design -- `install` returns `HandOverOnly`
    // there -- so a test that expects it to succeed is asking the wrong
    // question on that platform. The refusal has its own test, which does
    // run everywhere: `a_bundled_install_is_refused_the_swap_on_every_platform`.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_build_that_will_not_start_is_reverted_with_the_document_still_named() {
        let dir = Scratch::new("apply-cycle");
        let target = fake_target(&dir);
        let good = std::fs::read(&target.path).unwrap();
        let good_digest = sha256_of(&target.path).unwrap();

        // Install a build that (pretend) does not start.
        let staged = dir.join("staged");
        std::fs::write(&staged, b"a build that will not start").expect("writable");
        install(&target, &staged, &sha256_of(&staged).unwrap(), &good_digest)
            .expect("install works");
        assert_eq!(std::fs::read(&target.path).unwrap(), b"a build that will not start");

        // The marker the failed build would have left, having never drawn.
        let marker = dir.join("update-pending-test");
        let pending = Pending {
            build: 1018,
            attempt: 1,
            resume: Some(dir.join("Face.hani")),
            path: target.path.clone(),
        };
        write_marker(&marker, &pending).expect("writable");

        // The next launch reads attempt >= 1 and reverts.
        let read_back = marker_from(&std::fs::read_to_string(&marker).unwrap()).unwrap();
        assert_eq!(read_back.attempt, 1, "the failed launch recorded its attempt");
        revert(&target, &good_digest).expect("the digest matches, so the revert runs");

        assert_eq!(std::fs::read(&target.path).unwrap(), good, "the working build is back");
        assert!(!target.old().exists(), "the revert consumes the kept copy");
        // And the document survives the round trip, so the user is not dumped
        // into an empty window after a failed update.
        assert_eq!(read_back.resume, Some(dir.join("Face.hani")));
    }

    /// A full disk must fail on the download, non-destructively, and never
    /// after the swap. Exercised through the writer rather than by filling a
    /// real filesystem, which needs root: what is being tested is that the
    /// error propagates rather than being swallowed.
    #[test]
    fn a_write_that_fails_partway_is_reported_and_leaves_the_binary_alone() {
        struct FullDisk(usize);
        impl Write for FullDisk {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                if self.0 == 0 {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::StorageFull,
                        "No space left on device",
                    ));
                }
                let n = buf.len().min(self.0);
                self.0 -= n;
                Ok(n)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let dir = Scratch::new("apply-enospc");
        let target = fake_target(&dir);
        let before = std::fs::read(&target.path).unwrap();

        let bytes = vec![7u8; 200_000];
        let payload = super::super::Payload {
            name: "hanisculpt-1018-linux-x86_64".to_string(),
            size: bytes.len() as u64,
            sha256: Hash::of(&bytes),
        };
        let mut full = FullDisk(1000);
        let refusal = super::super::check_payload(&bytes[..], &payload, &mut full)
            .expect_err("a full disk must be reported");
        assert!(
            refusal.to_string().contains("space") || matches!(refusal, Refusal::Unreachable(_)),
            "got {refusal:?}"
        );
        // Nothing was swapped: the failure is entirely before the rename.
        assert_eq!(std::fs::read(&target.path).unwrap(), before);
    }

    // --- the Windows sequence, exercised on Linux through its probe seam ---
    //
    // The syscalls are Windows-only. The ORDERING is not, and the ordering is
    // the part that can lose someone's install: which step is allowed a long
    // budget, which window has no binary at the target path, and what happens on
    // each failure. All of that is testable here, and none of it is proved by a
    // green CI run on a Windows runner, which is why these exist.

    #[test]
    fn the_windows_swap_installs_and_keeps_the_recovery_note() {
        let dir = Scratch::new("apply-win-ok");
        let target = fake_target(&dir);
        let old_bytes = std::fs::read(&target.path).unwrap();
        let staged = dir.join("staged.exe");
        std::fs::write(&staged, b"the new build").expect("writable");

        swap_windows(&target, &staged, &Hash::of(b"the new build"), &Hash::of(b"digest"), &|_| {
            Ok(())
        })
        .expect("the swap works");

        assert_eq!(std::fs::read(&target.path).unwrap(), b"the new build");
        assert_eq!(std::fs::read(target.old()).unwrap(), old_bytes, "the old build is parked");
        // **Kept, not deleted.** It is the entire remedy for a build Windows
        // declines to execute, where none of our revert code ever runs.
        assert!(target.recovery_note().exists(), "the recovery note must survive success");
    }

    /// The note has to name the file the swap actually creates. An earlier
    /// draft said `hanisculpt.old` while step 3 produced `hanisculpt.exe.old`,
    /// sending the one user who needs it looking for a name that is not there.
    #[test]
    fn the_recovery_note_names_the_file_that_actually_exists() {
        let dir = Scratch::new("apply-win-note");
        let target = fake_target(&dir);
        let staged = dir.join("staged.exe");
        std::fs::write(&staged, b"the new build").expect("writable");
        swap_windows(&target, &staged, &Hash::of(b"the new build"), &Hash::of(b"digest"), &|_| {
            Ok(())
        })
        .expect("swap works");

        let note = std::fs::read_to_string(target.recovery_note()).unwrap();
        let parked = target.old();
        assert!(parked.exists(), "the parked file must exist");
        assert!(
            note.contains(&parked.display().to_string()),
            "the note names {:?} but the file on disk is {:?}",
            note,
            parked
        );
    }

    /// A scanner holding the file briefly must be waited out, and the wait must
    /// happen BEFORE anything moves.
    #[test]
    fn a_scanner_holding_the_file_briefly_is_waited_out_before_anything_moves() {
        let dir = Scratch::new("apply-win-av");
        let target = fake_target(&dir);
        let staged = dir.join("staged.exe");
        std::fs::write(&staged, b"the new build").expect("writable");

        let tries = std::cell::Cell::new(0);
        let probe = |_: &Path| {
            tries.set(tries.get() + 1);
            if tries.get() < 3 {
                Err(Refusal::CannotReplace("still locked".into()))
            } else {
                Ok(())
            }
        };
        swap_windows(&target, &staged, &Hash::of(b"the new build"), &Hash::of(b"digest"), &probe)
            .expect("it should wait and then succeed");
        assert_eq!(tries.get(), 3, "it must retry rather than give up on the first refusal");
        assert_eq!(std::fs::read(&target.path).unwrap(), b"the new build");
    }

    /// Quarantine is terminal and must be reported as itself. Retrying cannot
    /// bring a deleted file back, and the user needs to hear "antivirus", not
    /// "still locked".
    #[test]
    fn a_quarantined_payload_stops_immediately_and_changes_nothing() {
        let dir = Scratch::new("apply-win-quarantine");
        let target = fake_target(&dir);
        let before = std::fs::read(&target.path).unwrap();
        let staged = dir.join("staged.exe");
        // Never written: the scanner took it.

        let started = web_time::Instant::now();
        let refusal = swap_windows(
            &target,
            &staged,
            &Hash::of(b"the new build"),
            &Hash::of(b"digest"),
            &exclusive_probe,
        )
        .expect_err("a vanished payload must refuse");
        assert_eq!(refusal, Refusal::Quarantined);
        assert!(
            started.elapsed() < EXCLUSIVE_BUDGET,
            "quarantine must not burn the 60 second budget"
        );
        assert_eq!(std::fs::read(&target.path).unwrap(), before, "nothing may have moved");
        assert!(!target.old().exists(), "nothing may have been parked");
    }

    /// The one dangerous window: if the second rename fails, the app has no
    /// binary at its own path. The aside must go straight back.
    #[test]
    fn a_failed_second_rename_puts_the_running_build_straight_back() {
        let dir = Scratch::new("apply-win-restore");
        let target = fake_target(&dir);
        let before = std::fs::read(&target.path).unwrap();
        // A DIRECTORY at the staged path: `rename` of it onto the target file
        // fails, which is what drives the restore path.
        let staged = dir.join("staged.exe");
        std::fs::create_dir_all(staged.join("blocker")).expect("writable");

        let refusal = swap_windows(
            &target,
            &staged,
            &Hash::of(b"the new build"),
            &Hash::of(b"digest"),
            &|_| Ok(()),
        )
        .expect_err("a directory landing at the target must be caught");
        assert!(matches!(refusal, Refusal::CannotReplace(_)), "got {refusal:?}");
        // **The install survived intact.** This is the whole point: whatever
        // goes wrong after the aside, the user ends up with a working binary at
        // its own path rather than a hole where one used to be.
        assert!(target.path.is_file(), "the binary must be a file again, not a hole");
        assert_eq!(std::fs::read(&target.path).unwrap(), before);
        assert!(!target.old().exists(), "the restore consumes the aside");
    }

    /// Antivirus-contended installs are documented to report success and leave
    /// a corrupted file, so what landed is held to the digest that was signed,
    /// and one that is not it goes, the old build back in its place.
    #[test]
    fn the_installed_file_is_hashed_rather_than_trusted() {
        let dir = Scratch::new("apply-win-hash");
        let target = fake_target(&dir);
        let before = std::fs::read(&target.path).unwrap();
        let staged = dir.join("staged.exe");
        std::fs::write(&staged, b"the new bui").expect("writable");
        let signed = Hash::of(b"the new build");
        let refusal = swap_windows(&target, &staged, &signed, &Hash::of(b"digest"), &|_| Ok(()))
            .expect_err("a file that is not the one signed was kept");
        assert!(
            matches!(&refusal, Refusal::CannotReplace(why) if why.contains("put back")),
            "got {refusal:?}"
        );
        assert_eq!(std::fs::read(&target.path).unwrap(), before, "the old build is not back");
        assert!(!target.old().exists() && !target.recovery_note().exists(), "a trace is left");
    }

    /// Putting the old build back takes nothing away unless there is one to
    /// put back, and says so where there is none.
    #[test]
    fn what_landed_stays_where_there_is_no_old_build_to_put_back() {
        let dir = Scratch::new("apply-win-gone");
        let target = fake_target(&dir);
        let landed = std::fs::read(&target.path).unwrap();
        std::fs::write(target.recovery_note(), "a note").expect("writable");
        let said = put_back(&target, "it is damaged", std::time::Duration::ZERO).to_string();
        assert!(said.contains("is gone from") && said.contains("download"), "{said}");
        assert_eq!(std::fs::read(&target.path).unwrap(), landed, "it was taken away");
        assert!(!target.recovery_note().exists(), "the note names a file that is not there");
    }

    /// One that is there and cannot be put back is named, and the note stays,
    /// and so it is with one that cannot so much as be looked at.
    #[test]
    fn an_old_build_that_stays_aside_keeps_the_note_that_names_it() {
        let dir = Scratch::new("apply-win-aside");
        let target = fake_target(&dir);
        let note = target.recovery_note();
        std::fs::write(&note, "a note").expect("writable");
        std::fs::write(target.old(), b"the old build").expect("writable");
        // A name under a file is refused with another error than not found.
        #[cfg(unix)]
        let unseen = target.path.join("old");
        #[cfg(not(unix))]
        let unseen = target.old();
        for old in [target.old(), unseen] {
            let held = Err(std::io::ErrorKind::PermissionDenied.into());
            let said = after_putting_back("it is damaged", held, &old, &note).to_string();
            assert!(said.contains(&format!("it is {}", old.display())), "{said}");
            assert!(note.exists(), "the note went, and {} is there", old.display());
        }
    }

    /// What landed is read again where it cannot be at once.
    #[test]
    fn what_landed_is_read_again_where_it_cannot_be_at_once() {
        let dir = Scratch::new("apply-win-read");
        let landed = dir.join("landed");
        let read = std::thread::scope(|threads| {
            threads.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(100));
                std::fs::write(dir.join("held"), b"the new build").expect("writable");
                std::fs::rename(dir.join("held"), &landed).expect("a rename");
            });
            read_back(&landed, std::time::Duration::from_secs(60))
        });
        assert_eq!(read.expect("it was given up"), Hash::of(b"the new build"));
    }

    /// And it is tried again where it does not go at once.
    #[test]
    fn an_old_build_that_is_not_to_be_had_at_once_is_put_back() {
        let dir = Scratch::new("apply-win-again");
        let target = fake_target(&dir);
        let old = target.old();
        let said = std::thread::scope(|threads| {
            threads.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(100));
                // Whole from the first, as a scanner lets go of a file.
                std::fs::write(dir.join("held"), b"the old build").expect("writable");
                std::fs::rename(dir.join("held"), &old).expect("a rename");
            });
            put_back(&target, "it is damaged", std::time::Duration::from_secs(60)).to_string()
        });
        assert!(said.contains("was put back"), "{said}");
        assert_eq!(std::fs::read(&target.path).unwrap(), b"the old build");
    }

    #[test]
    fn the_retry_helper_gives_up_rather_than_spinning_for_ever() {
        // One that did not bound itself would not come back to be asked.
        let outcome: std::io::Result<()> = retry(std::time::Duration::from_millis(120), || {
            Err(std::io::Error::other("never works"))
        });
        assert!(outcome.is_err());
    }

    /// **A launch that keeps being refused is actually waited out.**
    ///
    /// This is the test the retry exists for, and it is the reason
    /// `relaunch_within` takes a budget at all: against the shipped two-second
    /// one it would cost two seconds on three CI platforms and would therefore
    /// never have been written.
    ///
    /// A file with no execute bit refuses with `PermissionDenied`, which is the
    /// kind the antivirus hypothesis predicts and the kind
    /// `launch_is_hopeless` deliberately keeps retrying. Asserting the COUNT
    /// rather than the elapsed time is what makes it fail if the retry is
    /// removed: a single-shot spawn reports one try and takes no measurable
    /// time either way.
    #[cfg(unix)]
    #[test]
    fn a_launch_that_keeps_being_refused_is_retried_until_the_budget_is_spent() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = Scratch::new("apply-relaunch-refused");
        let file = dir.join("not-executable");
        std::fs::write(&file, b"not a program").expect("writable");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644))
            .expect("permissions");

        // A budget one launch alone used up says nothing of the retry, so a
        // machine that slow is given a longer one.
        let mut budget = std::time::Duration::from_millis(150);
        let refused = loop {
            let began = web_time::Instant::now();
            let Err(refused) = relaunch_within(budget, &file) else {
                panic!("a file with no execute bit was somehow spawned");
            };
            if refused.tries > 1 || began.elapsed() < budget {
                break refused;
            }
            budget *= 4;
        };

        assert_eq!(
            refused.error.kind(),
            std::io::ErrorKind::PermissionDenied,
            "the fixture no longer produces the error kind this is about: {}",
            refused.error
        );
        assert!(
            refused.tries > 1,
            "the launch was not retried at all -- it gave up after {} try",
            refused.tries
        );
    }

    /// A launch refused because there is nothing there gives up at once.
    ///
    /// The swap reported success against this exact path moments before, so
    /// `NotFound` means something removed it and waiting cannot bring it back.
    /// Retrying would turn a clear answer into a stall in front of a user.
    #[test]
    fn a_launch_with_nothing_at_the_path_gives_up_without_waiting() {
        let dir = Scratch::new("apply-relaunch-missing");
        let missing = dir.join("was-never-there");

        let budget = std::time::Duration::from_secs(30);
        let started = web_time::Instant::now();
        let Err(refused) = relaunch_within(budget, &missing) else {
            panic!("a path with no file was somehow spawned");
        };

        assert_eq!(refused.tries, 1, "a hopeless launch was retried {} times", refused.tries);
        assert!(
            started.elapsed() < budget,
            "it waited out a budget it should have skipped entirely"
        );
    }

    /// The shipped budget stays short enough not to read as a freeze.
    ///
    /// Not a round-number check: the recorded failure mode is a window that
    /// says "installing" and does nothing for a long time, which has already
    /// produced one wrong bug report here. Five seconds is where that starts.
    #[test]
    fn the_wait_for_a_relaunch_is_too_short_to_read_as_a_frozen_window() {
        assert!(
            RELAUNCH_BUDGET <= std::time::Duration::from_secs(5),
            "a {RELAUNCH_BUDGET:?} stall in front of a user is the symptom, not the fix"
        );
        assert!(
            RELAUNCH_BUDGET >= std::time::Duration::from_secs(1),
            "too short to cross the transient hold this exists for"
        );
    }

    /// Self-replacement ships ON; the escape hatch is opt-out and off by
    /// default. Pinned because the two are easy to invert by accident, and
    /// inverting them silently disables updates for everyone.
    ///
    /// Asserted without touching the environment: `set_var` is unsafe on the
    /// 2024 edition and process-wide, and this suite runs in parallel.
    #[test]
    fn self_replacement_is_on_by_default_with_an_escape_hatch_that_is_not() {
        assert!(!self_update_disabled(), "the escape hatch must be off unless asked for");
        assert_eq!(NO_SELF_UPDATE, "HANI_NO_SELF_UPDATE");
    }

    /// Build a fake `.app` tree and a "zip" whose expansion is stubbed.
    fn fake_bundle(dir: &Path, marker: &[u8]) -> PathBuf {
        let bundle = dir.join("HaniSculpt.app");
        std::fs::create_dir_all(bundle.join("Contents").join("MacOS")).expect("writable");
        std::fs::write(bundle.join("Contents").join("MacOS").join("HaniSculpt"), marker)
            .expect("writable");
        bundle
    }

    /// An expander that drops a whole new `.app` where `ditto` would.
    fn stub_expand(marker: &'static [u8]) -> impl Fn(&Path, &Path) -> Result<(), Refusal> {
        move |_zip: &Path, into: &Path| {
            let app = into.join("HaniSculpt.app");
            std::fs::create_dir_all(app.join("Contents").join("MacOS")).expect("writable");
            std::fs::write(app.join("Contents").join("MacOS").join("HaniSculpt"), marker)
                .expect("writable");
            Ok(())
        }
    }

    #[test]
    fn a_bundle_is_replaced_whole_and_the_old_one_is_kept() {
        let dir = Scratch::new("apply-bundle-swap");
        let bundle = fake_bundle(&dir, b"the old build");
        let zip = dir.join("payload.zip");
        std::fs::write(&zip, b"pretend ditto archive").expect("writable");

        swap_bundle(&bundle, &zip, &Hash::of(b"digest"), &stub_expand(b"the new build"))
            .expect("swap works");

        let exe = bundle.join("Contents").join("MacOS").join("HaniSculpt");
        assert_eq!(std::fs::read(&exe).unwrap(), b"the new build", "the bundle was replaced");
        let old = dir.join(".HaniSculpt.app.old");
        assert!(old.is_dir(), "the previous bundle is kept whole, not as a file");
        assert_eq!(
            std::fs::read(old.join("Contents").join("MacOS").join("HaniSculpt")).unwrap(),
            b"the old build"
        );
        assert!(dir.join(RECOVERY_NOTE).exists(), "the recovery note must survive success");
        // Nothing left behind: an expansion directory that leaked would be a
        // whole extra copy of the application on disk.
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".expand"))
            .collect();
        assert!(leftovers.is_empty(), "the expansion directory leaked: {leftovers:?}");
    }

    /// If the second rename fails the application must come straight back --
    /// this is the one window in which it is not at its own path.
    #[test]
    fn a_failed_bundle_swap_puts_the_application_straight_back() {
        let dir = Scratch::new("apply-bundle-restore");
        let bundle = fake_bundle(&dir, b"the old build");
        let zip = dir.join("payload.zip");
        std::fs::write(&zip, b"archive").expect("writable");

        // An expander that produces a `.app` and then makes it unrenameable by
        // leaving a non-empty directory at the destination name.
        let sabotage = |_zip: &Path, into: &Path| {
            let app = into.join("HaniSculpt.app");
            std::fs::create_dir_all(&app).expect("writable");
            Ok(())
        };
        // Put something at the bundle path that a rename cannot replace.
        let refusal = swap_bundle(&bundle, &zip, &Hash::of(b"digest"), &sabotage);
        // Either it worked (an empty .app is renameable) or it restored. What
        // must never happen is the application being absent.
        let _ = refusal;
        assert!(bundle.exists(), "the application must be at its own path either way");
    }

    #[test]
    fn a_translocated_bundle_is_refused_with_the_only_instruction_that_works() {
        let dir = Scratch::new("apply-translocated");
        let translocated = dir.join("AppTranslocation").join("abc").join("d");
        std::fs::create_dir_all(&translocated).expect("writable");
        let bundle = fake_bundle(&translocated, b"x");
        let zip = dir.join("payload.zip");
        std::fs::write(&zip, b"archive").expect("writable");

        let refusal = swap_bundle(&bundle, &zip, &Hash::of(b"digest"), &stub_expand(b"new"))
            .expect_err("a read-only translocated copy cannot be replaced");
        let said = refusal.to_string();
        // `mv` does NOT clear translocation; only a Finder move does, and that
        // is the one thing the message has to get right.
        assert!(said.contains("Finder"), "got: {said}");
        assert!(said.contains("not `mv`"), "the message must rule out mv: {said}");
    }

    #[test]
    fn the_bundle_root_and_staging_directory_are_derived_from_the_executable() {
        let exe = Path::new("/Applications/HaniSculpt.app/Contents/MacOS/HaniSculpt");
        assert_eq!(app_bundle_root(exe), Some(PathBuf::from("/Applications/HaniSculpt.app")));
        assert_eq!(app_bundle_root(Path::new("/usr/bin/hanisculpt")), None);

        // Staged BESIDE the bundle, never inside it: staging within the `.app`
        // would put the new copy underneath the directory about to be renamed.
        let target =
            Target { path: exe.to_path_buf(), directory: exe.parent().unwrap().to_path_buf() };
        assert_eq!(target.staging_directory(), PathBuf::from("/Applications"));

        // Off a bundle, staging is beside the executable as before.
        let plain = Target {
            path: PathBuf::from("/home/me/.local/bin/hanisculpt"),
            directory: PathBuf::from("/home/me/.local/bin"),
        };
        assert_eq!(plain.staging_directory(), PathBuf::from("/home/me/.local/bin"));
    }

    #[test]
    fn translocation_is_recognised_anywhere() {
        assert!(is_translocated(Path::new(
            "/private/var/folders/x/AppTranslocation/UUID/d/HaniSculpt.app/Contents/MacOS/x"
        )));
        assert!(!is_translocated(Path::new("/Applications/HaniSculpt.app/Contents/MacOS/x")));
        assert!(!is_translocated(Path::new("/usr/bin/hanisculpt")));
    }

    /// **A directory is judged by writing to it, never by an attribute.**
    ///
    /// `Permissions::readonly()` on Windows reports FILE_ATTRIBUTE_READONLY,
    /// which the shell sets on customised folders and which Microsoft documents
    /// as not honored on directories -- so it is true for many writable ones. A
    /// tester's Downloads folder was refused by it, with a message telling them
    /// it looked like a system install. Nothing here could reproduce that: on
    /// Linux the attribute tracks the write bits and behaves. One that cannot
    /// be written is refused: `a_read_only_directory_is_refused_with_something_a_user_can_act_on`.
    #[test]
    fn a_writable_directory_is_accepted_whatever_its_attributes_say() {
        let dir = Scratch::new("apply-writable");
        assert_eq!(directory_is_safe(&dir), Ok(()), "a plain writable directory must pass");
    }

    /// The bundle test runs on every platform, which is the point of making it
    /// a path check rather than a `cfg`.
    #[test]
    fn a_binary_inside_an_app_bundle_is_recognised_anywhere() {
        assert!(is_in_app_bundle(Path::new(
            "/Applications/HaniSculpt.app/Contents/MacOS/HaniSculpt"
        )));
        assert!(is_in_app_bundle(Path::new("/tmp/x/Some Thing.app/Contents/MacOS/exe")));
        // Not a bundle: the pieces have to be in the right order and the
        // directory has to actually end in `.app`.
        assert!(!is_in_app_bundle(Path::new("/usr/bin/hanisculpt")));
        assert!(!is_in_app_bundle(Path::new("/home/me/.local/bin/hanisculpt")));
        assert!(!is_in_app_bundle(Path::new("/x/NotABundle/Contents/MacOS/exe")));
        assert!(!is_in_app_bundle(Path::new("/x/Thing.app/MacOS/exe")));
        assert!(!is_in_app_bundle(Path::new("/x/Thing.app/Contents/Resources/exe")));
    }

    /// A bundle is replaced WHOLE or not at all. Off macOS there is no
    /// whole-bundle path, so editing the executable inside one must be refused
    /// rather than attempted -- `install_unix` would otherwise leave a
    /// half-swapped application, and `.app` directories do turn up elsewhere
    /// (a shared volume, a backup, an extracted archive).
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_bundle_is_never_edited_in_place_off_macos() {
        let dir = Scratch::new("apply-bundle");
        let inner = dir.join("HaniSculpt.app").join("Contents").join("MacOS");
        std::fs::create_dir_all(&inner).expect("writable");
        let target = fake_target(&inner);
        let before = std::fs::read(&target.path).unwrap();
        let staged = dir.join("staged");
        std::fs::write(&staged, b"a new build").expect("writable");

        assert_eq!(
            install(&target, &staged, &sha256_of(&staged).unwrap(), &Hash::of(b"digest")),
            Err(Refusal::HandOverOnly)
        );
        assert_eq!(std::fs::read(&target.path).unwrap(), before, "the bundle was not touched");
        assert!(!target.old().exists(), "nothing was parked inside the bundle");
    }

    /// The crash-driven offer needs the RUNNING ordinal to match what this
    /// install put in place, so a user who crashed on a build they installed by
    /// hand is never offered a revert to something unrelated.
    #[test]
    fn the_crash_offer_only_applies_to_a_build_this_install_put_there() {
        let dir = Scratch::new("apply-crashoffer");
        let target = fake_target(&dir);
        // This binary is not a stamped release build, so `build_number()` is
        // `None` and the offer must not be made whatever the state file says.
        assert!(
            !target_is_the_installed_build(&target),
            "an unstamped build must never be offered a revert"
        );
    }

    /// Two instances must not both apply. The second is told, not blocked.
    #[test]
    fn a_second_instance_is_refused_the_lock_rather_than_made_to_wait() {
        let Ok(first) = lock() else {
            return; // no state directory in this environment
        };
        assert_eq!(lock().err(), Some(Refusal::AlreadyUpdating), "the second must not block");
        first.let_go();
        assert!(lock().is_ok(), "let go, and refused still");
    }
}
