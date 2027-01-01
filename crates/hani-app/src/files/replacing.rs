// SPDX-License-Identifier: AGPL-3.0-only

//! The one writer of every file the application replaces (issue 477).
//!
//! A file is written whole beside where it goes, under a name of this
//! module's own (a **part**), and renamed over the old one, so that what is
//! at the path is always the old file or the new one, whole. One rule each,
//! for every caller:
//!
//! - **Syncing.** The part is synced to the disk before the rename, and the
//!   folder after it, so that a crash or a lost power leaves the old file or
//!   the new one and never a name over nothing. A failure to sync the folder
//!   is logged and not returned: the file is already in place.
//! - **Links.** [`Links::Follow`]: a link at the path is followed, through
//!   every link, and the file it names is replaced, beside itself, so that
//!   the rename stays on one file system and the link stays a link; a link
//!   that names nothing has its file made where it points.
//!   [`Links::Refuse`]: a link at the path is refused, for the updater's
//!   download and the crash net, which are this code's own files.
//! - **Mode.** Under [`Links::Follow`] the old file's read, write and run
//!   permissions are kept (Unix), from the moment the part is made; a new
//!   file has the default. The file is a new one, so the set-user,
//!   set-group and sticky bits are dropped, its owner and group are the
//!   writer's, and access lists and extended attributes are not carried
//!   over. Under [`Links::Refuse`] the part is made readable by its owner
//!   alone, and the caller sets the mode it wants.
//! - **What is refused.** A file there that this user may not write (0444,
//!   or read-only on Windows) is refused under [`Links::Follow`], as writing
//!   it in place would be: the person's mark is honoured. The folder must
//!   be writable, for the part, even where the file is: a refusal there
//!   names the folder. A part this process left behind (its removal failed)
//!   is passed over for the next of [`SLOTS`].
//! - **Parts left by a crash.** A part is named `.<process>-<thread>-<slot>.part`
//!   ([`Part`]): hidden, of an extension no reader takes, and not named for
//!   the file, so that a file whose name fits the file system is never
//!   refused for its part's. [`Part::of`] is the one test of whether a name
//!   is one, asked by the maker and the sweeper alike. [`sweep_under`] takes
//!   away, from the folders the application keeps its files in, the parts
//!   at least [`STALE`] old that another process left: a part a running
//!   copy is writing is younger than that.
//! - **Setting aside.** [`set_aside`] moves a file to a name where nothing
//!   is, and never over another. One kept at its new name whose old name
//!   could not be taken away is kept, and says so: [`SetAside::Linked`].
//! - **Turns.** A replacement given a [`Turn`] is never put over one that was
//!   asked for later, by whatever path either was asked for: a save whose
//!   disk held it, and the save that did not wait for it (issue 747).
//!
//! - **Several at once.** What is one thing in several files, a model and its
//!   pictures, is written whole and synced part by part ([`Replacement::ready`])
//!   and only then put in place, each by a rename ([`Ready::put`]).
//!
//! A writer dropped without [`Replacement::finish`] takes its part away and
//! leaves the old file as it was. In a browser there are no files: a
//! replacement collects its bytes and hands them to the browser as a
//! download of the file's name when it is finished, and
//! [`write_replacing`], the front for a kept file, puts it in the page's
//! storage (`files/kept.rs`).

#[cfg(not(target_arch = "wasm32"))]
use std::cmp::Reverse;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

/// What a replacement does with a link at its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Links {
    /// Follow it, and replace the file it names. Every file the user or
    /// the application names.
    Follow,
    /// Refuse it, and make the part readable by its owner alone: for the
    /// updater's download, whose bytes are not checked until they are all
    /// written, into a folder on the user's `PATH`, and for a crash net. A
    /// browser has neither.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Refuse,
}

/// A file being written in place of the one at a path: write to it, then
/// [`finish`](Self::finish) it. Dropped unfinished, it leaves the old file
/// as it was and nothing beside it.
#[derive(Debug)]
pub struct Replacement {
    #[cfg(not(target_arch = "wasm32"))]
    inner: OnDisk,
    #[cfg(target_arch = "wasm32")]
    inner: Download,
}

/// A replacement on the desktop: the part, open, and where it goes.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
struct OnDisk {
    /// The file replaced: the path asked for, with its links followed.
    target: PathBuf,
    /// Before the part, so that it is closed before that is taken away.
    file: std::fs::File,
    part: PartFile,
    /// The old file's mode, given to the new when it is finished: under
    /// [`Links::Follow`], when there was an old file.
    #[cfg(unix)]
    keep: Option<u32>,
    turn: Option<Turn>,
}

/// A part on the disk: taken away when this is dropped, unless it was renamed
/// into place.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
struct PartFile {
    path: PathBuf,
    /// Its place among those open, given back on drop.
    _slot: Slot,
    in_place: bool,
}

/// A file written whole and synced, that needs only to be put in place of the
/// one at its path. Dropped, it leaves the old file as it was and nothing
/// beside it. It holds no file open, so there may be as many as are wanted.
#[derive(Debug)]
pub struct Ready {
    #[cfg(not(target_arch = "wasm32"))]
    target: PathBuf,
    #[cfg(not(target_arch = "wasm32"))]
    part: PartFile,
    #[cfg(not(target_arch = "wasm32"))]
    turn: Option<Turn>,
    #[cfg(target_arch = "wasm32")]
    inner: Download,
}

impl Replacement {
    /// Begin writing the file at `path`. The folder it is in must be there.
    pub fn begin(path: &Path, links: Links) -> std::io::Result<Self> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let target = match links {
                Links::Follow => followed(path)?,
                Links::Refuse => {
                    if std::fs::symlink_metadata(path).is_ok_and(|data| data.is_symlink()) {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::InvalidInput,
                            "a link is where the file goes",
                        ));
                    }
                    path.to_path_buf()
                }
            };
            if target.file_name().is_none() {
                return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "no file named"));
            }
            let old = std::fs::metadata(&target).ok().filter(std::fs::Metadata::is_file);
            if links == Links::Follow && old.is_some() {
                may_be_written(&target)?;
            }
            let mut options = std::fs::OpenOptions::new();
            // `create_new` is `O_EXCL`, which also refuses a link at the
            // part's name rather than writing through it.
            options.read(true).write(true).create_new(true);
            #[cfg(unix)]
            let keep = {
                use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
                // The reading, writing and running of each, and not the
                // set-user, set-group and sticky bits. The part is made
                // with them, so that it is never readable by more than the
                // file it replaces, and set to them again when finished,
                // past the umask.
                let keep = match links {
                    Links::Follow => old.map(|old| old.permissions().mode() & 0o777),
                    Links::Refuse => None,
                };
                options.mode(keep.unwrap_or(match links {
                    Links::Follow => 0o666,
                    Links::Refuse => 0o600,
                }));
                keep
            };
            let (file, part, slot) = open_part(&target, &options)?;
            Ok(Self {
                inner: OnDisk {
                    target,
                    file,
                    part: PartFile { path: part, _slot: slot, in_place: false },
                    #[cfg(unix)]
                    keep,
                    turn: None,
                },
            })
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = links;
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "sculpt".to_string());
            Ok(Self { inner: Download { name, bytes: std::io::Cursor::new(Vec::new()) } })
        }
    }

    /// Have it give way to one asked for later ([`Self::finish_in_turn`]). A
    /// browser's downloads land beside each other.
    pub fn in_turn(self, turn: Turn) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        return Self { inner: self.inner.in_turn(turn) };
        #[cfg(target_arch = "wasm32")]
        {
            let _ = turn;
            self
        }
    }

    /// The part, open to read and write: for a caller that sets its mode.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn file(&self) -> &std::fs::File {
        &self.inner.file
    }

    /// Put the file in place of the old one: its mode kept, synced, renamed
    /// over the old, and its folder synced. A failure leaves the old file
    /// as it was and takes the part away. In a browser, hand its bytes over
    /// as a download.
    pub fn finish(self) -> std::io::Result<()> {
        self.finish_in_turn().map(|_| ())
    }

    /// [`Self::finish`], but where the file of one asked for later stands
    /// already: that one is left as it is, and the part taken away. Looked at
    /// last, with only the rename to come. What a later one puts there between
    /// the look and the rename is still replaced.
    pub fn finish_in_turn(self) -> std::io::Result<Finished> {
        self.ready()?.put_in_turn()
    }

    /// All of [`Self::finish`] that takes long or is likely to fail, with the
    /// old file as it was: the mode, the sync and the closing of the part.
    pub fn ready(self) -> std::io::Result<Ready> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            #[cfg(unix)]
            if let Some(mode) = self.inner.keep {
                use std::os::unix::fs::PermissionsExt;
                self.inner.file.set_permissions(std::fs::Permissions::from_mode(mode))?;
            }
            self.inner.file.sync_all()?;
            let OnDisk { target, part, turn, .. } = self.inner;
            Ok(Ready { target, part, turn })
        }
        #[cfg(target_arch = "wasm32")]
        Ok(Ready { inner: self.inner })
    }
}

impl Ready {
    /// Whether nothing is seen to be in the way of [`Ready::put`]: asked of
    /// every one of several files before the first is put, so that one that is
    /// refused leaves the others as they were. A file that was marked not to be
    /// written since the part was begun is refused, as it is there. For parts
    /// begun with [`Links::Follow`].
    pub fn has_room(&self) -> std::io::Result<()> {
        #[cfg(not(target_arch = "wasm32"))]
        if self.target.is_dir() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::IsADirectory,
                "a folder is where the file goes",
            ));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.target.is_file() {
            may_be_written(&self.target)?;
        }
        Ok(())
    }

    /// Whether both go to one file: by one name, but for its case, which some
    /// disks do not tell apart, or by a link.
    pub fn goes_where(&self, other: &Ready) -> bool {
        super::place::go_to_one_file(self.goes_to(), other.goes_to())
    }

    fn goes_to(&self) -> &Path {
        #[cfg(not(target_arch = "wasm32"))]
        return &self.target;
        #[cfg(target_arch = "wasm32")]
        return Path::new(&self.inner.name);
    }

    /// Put it in place of the old file, and sync the folder. In a browser, hand
    /// its bytes over as a download.
    pub fn put(self) -> std::io::Result<()> {
        self.put_in_turn().map(|_| ())
    }

    fn put_in_turn(mut self) -> std::io::Result<Finished> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(turn) = &self.turn {
                let there = std::fs::symlink_metadata(&self.target);
                if there.is_ok_and(|there| turn.is_over(&there)) {
                    return Ok(Finished::Overtaken);
                }
                // Known before it is there, so that an older one finds it at
                // whatever moment it looks.
                turn.put_down(&std::fs::symlink_metadata(&self.part.path)?);
            }
            if let Err(error) = std::fs::rename(&self.part.path, &self.target) {
                self.turn.iter().for_each(Turn::nothing_put_down);
                return Err(error);
            }
            self.part.in_place = true;
            sync_folder_of(&self.target);
            if let Some(turn) = &self.turn
                && let Ok(there) = std::fs::symlink_metadata(&self.target)
            {
                // As it is read by any path. For a server that sets the time
                // late: a local disk does not, so no test here sees this one.
                turn.put_down(&there);
            }
            Ok(Finished::InPlace)
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.inner.hand_over();
            Ok(Finished::InPlace)
        }
    }
}

/// Asked of the file as writing it in place would ask: one marked not to be
/// written (0444, or read-only on Windows) is refused, with the words such a
/// write is refused with.
#[cfg(not(target_arch = "wasm32"))]
fn may_be_written(there: &Path) -> std::io::Result<()> {
    std::fs::OpenOptions::new().write(true).open(there).map(|_| ())
}

/// What came of [`Replacement::finish_in_turn`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub enum Finished {
    /// The file is in place of the old one.
    InPlace,
    /// One asked for later is there, and is as it was.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Overtaken,
}

/// The files that the replacements of this run with a [`Turn`] have put down,
/// each with the how many-th it was asked for as.
///
/// They are known by what is read of a file through any path to it, its length
/// and when it was written ([`Put`]), and not by a path: a linked folder, a
/// share mounted twice or mounted anew give one file several. Nor by its
/// inode, which a share or a stick may number anew.
#[derive(Debug, Clone, Default)]
pub struct PutDown(Arc<Mutex<Vec<(u64, Put)>>>);

impl PutDown {
    /// Forget them: for when nothing asked for before now is still to land.
    pub fn forget(&self) {
        self.files(Vec::clear);
    }

    /// The turn of the `number`-th asked for.
    pub fn turn(&self, number: u64) -> Turn {
        Turn { number, down: self.clone() }
    }

    /// No disk is to be asked in `with`: whoever is held by one would hold
    /// everybody.
    fn files<T>(&self, with: impl FnOnce(&mut Vec<(u64, Put)>) -> T) -> T {
        with(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// The place of a replacement among those of this run ([`PutDown`]).
#[derive(Debug)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub struct Turn {
    number: u64,
    down: PutDown,
}

#[cfg(not(target_arch = "wasm32"))]
impl Turn {
    /// Whether `there` is a file that was asked for after this one. Of several
    /// as long as it is, the one written nearest to its time.
    fn is_over(&self, there: &std::fs::Metadata) -> bool {
        let Ok(there) = Put::of(there) else {
            return false;
        };
        let which = |(number, put): &(u64, Put)| Some((there.apart(put)?, Reverse(*number)));
        let nearest = |files: &mut Vec<_>| files.iter().filter_map(which).min();
        self.down.files(nearest).is_some_and(|(_, Reverse(number))| number > self.number)
    }

    fn put_down(&self, file: &std::fs::Metadata) {
        if let Ok(put) = Put::of(file) {
            self.down.files(|files| files.push((self.number, put)));
        }
    }

    fn nothing_put_down(&self) {
        self.down.files(|files| files.retain(|(number, _)| *number != self.number));
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl OnDisk {
    fn in_turn(mut self, turn: Turn) -> Self {
        self.turn = Some(turn);
        self
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for PartFile {
    fn drop(&mut self) {
        if !self.in_place {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

impl Write for Replacement {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        #[cfg(not(target_arch = "wasm32"))]
        return self.inner.file.write(buf);
        #[cfg(target_arch = "wasm32")]
        return self.inner.bytes.write(buf);
    }

    fn flush(&mut self) -> std::io::Result<()> {
        #[cfg(not(target_arch = "wasm32"))]
        return self.inner.file.flush();
        #[cfg(target_arch = "wasm32")]
        return Ok(());
    }
}

/// What has been written can be read back before it is finished: the save
/// of a project checks it.
impl Read for Replacement {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        #[cfg(not(target_arch = "wasm32"))]
        return self.inner.file.read(buf);
        #[cfg(target_arch = "wasm32")]
        return self.inner.bytes.read(buf);
    }
}

impl Seek for Replacement {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        #[cfg(not(target_arch = "wasm32"))]
        return self.inner.file.seek(to);
        #[cfg(target_arch = "wasm32")]
        return self.inner.bytes.seek(to);
    }
}

/// Write the file at `path` by `write`, through a buffer, following a
/// link, and put it in place of the old one. The streaming front of the
/// one writer: an export, a picture, a sculpt in a browser.
pub fn replace(
    path: &Path,
    write: impl FnOnce(&mut std::io::BufWriter<Replacement>) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut out = std::io::BufWriter::new(Replacement::begin(path, Links::Follow)?);
    write(&mut out)?;
    out.into_inner().map_err(std::io::IntoInnerError::into_error)?.finish()
}

/// Write `bytes` to `path`, making the folder it goes in: the front of the
/// one writer for a file the application keeps, made whole in memory, a
/// rack, a brush, the library's index. What it says of a failure names the
/// file, not its folder, for a status line. In a browser it is a text in the
/// page's storage (`files/kept.rs`), and a path that is not there is refused:
/// a kept file is never handed to a person as a download, which is for what
/// they asked to save ([`replace`]).
pub fn write_replacing(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    #[cfg(any(test, target_arch = "wasm32"))]
    if let Some(written) = super::kept::written_in_page(path, bytes) {
        return written.map_err(|why| format!("{name}: {why}"));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|why| format!("{name}: {why}"))?;
        }
        replace(path, |out| out.write_all(bytes)).map_err(|why| format!("{name}: {why}"))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = bytes;
        Err(format!("{name}: {}", std::io::Error::from(std::io::ErrorKind::Unsupported)))
    }
}

/// Write a settings file at `path`, whole or not at all
/// ([`write_replacing`]); why not, where the machine has no folder for it.
pub fn keep(path: Option<&Path>, text: &str) -> Result<(), String> {
    write_replacing(path.ok_or("no settings directory")?, text.as_bytes())
}

/// Give the file at `from` the name `to`, which the caller has found free.
pub fn moved(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::rename(from, to).map_err(|why| why.to_string())
}

/// What the status line says of anything kept between runs that could not
/// be written: the one wording. It is as it was set until the application
/// closes, whatever it is.
pub fn not_kept(what: impl std::fmt::Display, why: impl std::fmt::Display) -> String {
    format!("{what} not kept: {why}")
}

/// What [`set_aside`] did with a file it kept.
#[derive(Debug)]
pub enum SetAside {
    /// The file is at its new name and not at its old.
    Moved,
    /// The file is at its new name, and its old name, which could not be
    /// taken away for the reason given, names it too.
    Linked(std::io::Error),
}

/// Move the file at `from` to `to`, where nothing is: the one move that
/// replaces nothing, for a file kept aside. Refused with `AlreadyExists`
/// when anything is at `to`, a link that names nothing too. The file is
/// linked under its new name and then its old name is taken away, so a
/// crash between the two leaves both names on the one file, and so does an
/// old name that cannot be taken away: [`SetAside::Linked`], a file kept,
/// not a failure. A volume that keeps no hard links (FAT) is looked at and
/// renamed over, which another process could still race.
pub fn set_aside(from: &Path, to: &Path) -> std::io::Result<SetAside> {
    set_aside_by(
        from,
        to,
        |from, to| std::fs::hard_link(from, to),
        |from| std::fs::remove_file(from),
    )
}

/// How many names are tried for a file set aside. A folder holding this many
/// is a bigger problem than the naming, and spinning here would be worse than
/// leaving the file at its name.
pub const ASIDE_NAMES: u32 = 99;

/// What became of a file that this build could not read.
#[derive(Debug, PartialEq, Eq)]
pub enum Became {
    /// Set aside here; its old name is free.
    Moved(PathBuf),
    /// A copy kept here; its old name could not be taken away, and holds it
    /// still.
    Linked(PathBuf),
    /// Left at its name: every name taken, or a folder that took neither a
    /// link nor a rename. Which of these does not say whether another file
    /// can be written beside it: a folder that cannot be written answers that
    /// a name is taken before it answers that it cannot be written, and a
    /// file marked not to be moved refuses a rename in a folder that takes a
    /// new file. So the folder is asked ([`takes_a_part`]).
    Left,
}

/// The name the file at `path` has set aside, its own stem being `stem`.
fn aside_name(path: &Path, stem: &str, number: u32) -> String {
    let ending = path.extension().unwrap_or_default().to_string_lossy();
    format!("{stem}-unreadable-{number}.{ending}")
}

/// The names [`set_aside_numbered`] tries for the file at `path`, in turn: for
/// what keeps files by name and has no folders (`settings/backend.rs`).
#[cfg(any(test, target_arch = "wasm32"))]
pub fn aside_names(path: &Path) -> impl Iterator<Item = String> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    (1..=ASIDE_NAMES).map(move |number| aside_name(path, &stem, number))
}

/// Set the file at `path` aside under the first free `STEM-unreadable-N`
/// beside it, with its own ending, by `set_aside`. Named by number rather than
/// by time, so that a test can say the name it lands on. A name that already
/// holds this very file (a copy kept by an earlier try whose old name could
/// not be taken away) is that copy, and no other is made: every name is
/// looked at for it first, so that a copy at a later name is found though a
/// sooner one is free.
pub fn set_aside_numbered(
    path: &Path,
    stem: &str,
    set_aside: &impl Fn(&Path, &Path) -> std::io::Result<SetAside>,
) -> Became {
    let aside = |number: u32| path.with_file_name(aside_name(path, stem, number));
    if let Some(copy) = (1..=ASIDE_NAMES).map(aside).find(|copy| same_file(path, copy)) {
        log::warn!("{} is kept already as {}", path.display(), copy.display());
        return Became::Linked(copy);
    }
    for number in 1..=ASIDE_NAMES {
        let aside = aside(number);
        match set_aside(path, &aside) {
            Ok(SetAside::Moved) => {
                log::warn!("kept {}, which was not read, as {}", path.display(), aside.display());
                return Became::Moved(aside);
            }
            Ok(SetAside::Linked(why)) => {
                log::warn!(
                    "kept {}, which was not read, as {}, and could not take its name away: {why}",
                    path.display(),
                    aside.display(),
                );
                return Became::Linked(aside);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                log::error!("could not set {} aside: {error}", path.display());
                return Became::Left;
            }
        }
    }
    log::error!(
        "could not set {} aside: {stem}-unreadable-1 to {ASIDE_NAMES} are taken",
        path.display()
    );
    Became::Left
}

/// Move the file at `from` to `to`, in place of the file this put there
/// before: the one move that replaces, for a file kept under one name until
/// the next replaces it (the crash net discarded last, `app/net.rs`).
///
/// Anything else at `to` is somebody else's (issue 580): a link, a folder, or
/// a file that is not the one put there last. It is refused with
/// `AlreadyExists`, and nothing moves. Which file that was is noted beside it,
/// in `to` with the ending `own`, by its size and the time it was written,
/// before it is moved, so that a crash between the two leaves both the file
/// there and the one to come known. Where that cannot be noted nothing moves
/// either: the next could not be put there.
///
/// [`set_aside`] replaces nothing, and [`Replacement`] follows a link and
/// writes bytes. What is put at `to` between the look and the rename would be
/// replaced, a link and not the file it names.
pub fn put_over_own(from: &Path, to: &Path) -> std::io::Result<()> {
    let coming = Put::of(&std::fs::symlink_metadata(from)?)?;
    let note = to.with_extension("own");
    let there = match std::fs::symlink_metadata(to) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
        Ok(data) => {
            let noted = std::fs::read_to_string(&note).unwrap_or_default();
            let there = Put::of(&data)
                .ok()
                .filter(|there| data.is_file() && noted.lines().any(|line| there.is(line)));
            Some(there.ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    format!("{} was not put there by HaniSculpt", super::shown_path(to)),
                )
            })?)
        }
    };
    let lines: String = there.iter().chain([&coming]).map(Put::line).collect();
    write_replacing(&note, lines.as_bytes()).map_err(std::io::Error::other)?;
    std::fs::rename(from, to)
}

/// A file that [`put_over_own`] or a [`Turn`] put somewhere, as it is known
/// again: its size, and when it was written. A move changes neither.
#[derive(Debug)]
struct Put {
    bytes: u64,
    /// Since 1970.
    written: Duration,
}

/// How far apart the times may be that are read of one file. A volume may keep
/// them to two seconds (FAT), and say one until it is unmounted and another
/// after.
const ONE_TIME: Duration = Duration::from_secs(2);

impl Put {
    fn of(data: &std::fs::Metadata) -> std::io::Result<Self> {
        let written = data.modified()?.duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        Ok(Self { bytes: data.len(), written })
    }

    fn line(&self) -> String {
        format!("{} {}\n", self.bytes, self.written.as_secs())
    }

    /// Whether `line` is of this file. A line has whole seconds.
    fn is(&self, line: &str) -> bool {
        let noted = line.split_once(' ').and_then(|(bytes, written)| {
            let written = Duration::from_secs(written.parse().ok()?);
            Some(Self { bytes: bytes.parse().ok()?, written })
        });
        let whole =
            Self { bytes: self.bytes, written: Duration::from_secs(self.written.as_secs()) };
        noted.is_some_and(|noted| whole.apart(&noted).is_some())
    }

    /// How far apart the two were written, if they may be one file.
    fn apart(&self, other: &Self) -> Option<Duration> {
        let apart = self.written.abs_diff(other.written);
        (self.bytes == other.bytes && apart <= ONE_TIME).then_some(apart)
    }
}

/// Whether a file in `folder` can be replaced, as far as the folder is
/// concerned: a part is made there as [`Replacement::begin`] makes one, and
/// taken away again. A folder that takes a part and will not give it back
/// does not take one: the autosave's parts would stay there. Nothing is
/// taken away but the part it made. For saying where the next write goes
/// only when it can go there. Never in a browser, which has no folders.
pub fn takes_a_part(folder: &Path) -> bool {
    takes_a_part_by(folder, |part| std::fs::remove_file(part))
}

/// [`takes_a_part`], with the part taken away by `remove`: a test's door to
/// a part that will not go.
fn takes_a_part_by(folder: &Path, remove: impl Fn(&Path) -> std::io::Result<()>) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        // The part's name is the slot's own; the file named only says the
        // folder.
        match open_part(&folder.join("probe"), &options) {
            Ok((file, part, _slot)) => {
                drop(file);
                match remove(&part) {
                    Ok(()) => true,
                    Err(why) => {
                        log::warn!("could not take away {}: {why}", part.display());
                        false
                    }
                }
            }
            Err(_) => false,
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (folder, remove);
        false
    }
}

/// Whether `a` and `b` name the one file, links not followed: so that a
/// copy [`set_aside`] kept under a name ([`SetAside::Linked`]) is known
/// again for what it is, and not kept a second time. On Unix, the same
/// device and inode; on Windows, the same volume and file index, which the
/// standard library does not give. Two files that hold the same bytes are
/// two files (issue 779). In a browser, which keeps no file of ours, never.
pub fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(any(unix, windows))]
    {
        let (Ok(at_a), Ok(at_b)) = (std::fs::symlink_metadata(a), std::fs::symlink_metadata(b))
        else {
            return false;
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            at_a.dev() == at_b.dev() && at_a.ino() == at_b.ino()
        }
        // It follows links, so neither may be one.
        #[cfg(windows)]
        {
            at_a.is_file() && at_b.is_file() && ::same_file::is_same_file(a, b).unwrap_or(false)
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (a, b);
        false
    }
}

/// [`set_aside`], with its link and its removal given, so that a test can
/// refuse either: a removal refused, or a link refused as a volume without
/// hard links refuses it, are each hard to bring about on a real disk.
fn set_aside_by(
    from: &Path,
    to: &Path,
    link: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
    remove: impl FnOnce(&Path) -> std::io::Result<()>,
) -> std::io::Result<SetAside> {
    match link(from, to) {
        Ok(()) => Ok(match remove(from) {
            Ok(()) => SetAside::Moved,
            Err(why) => SetAside::Linked(why),
        }),
        Err(why) if why.kind() == std::io::ErrorKind::AlreadyExists => Err(why),
        Err(why) if std::fs::symlink_metadata(to).is_ok() => {
            Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, why))
        }
        Err(_) => std::fs::rename(from, to).map(|()| SetAside::Moved),
    }
}

/// `path` with every link followed to the file it names, there or not: a
/// relative link from the folder the link is in.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn followed(path: &Path) -> std::io::Result<PathBuf> {
    /// As many links as Linux follows before it gives up (`ELOOP`).
    const MOST: usize = 40;
    let mut path = path.to_path_buf();
    for _ in 0..MOST {
        if !std::fs::symlink_metadata(&path).is_ok_and(|data| data.is_symlink()) {
            return Ok(path);
        }
        let to = std::fs::read_link(&path)?;
        path = match path.parent() {
            Some(folder) => folder.join(to),
            None => to,
        };
    }
    Err(std::io::Error::other("a link leads round in a circle"))
}

/// Sync the folder `path` is in, so that its new name is on the disk. Only
/// on Unix: Windows opens no folder as a file, and its rename is the
/// file system's own journal entry.
#[cfg(not(target_arch = "wasm32"))]
fn sync_folder_of(path: &Path) {
    #[cfg(unix)]
    {
        let folder = match path.parent() {
            Some(folder) if !folder.as_os_str().is_empty() => folder,
            _ => Path::new("."),
        };
        if let Err(why) = std::fs::File::open(folder).and_then(|folder| folder.sync_all()) {
            log::warn!("could not sync {}: {why}", folder.display());
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// The name of a part: `.<process>-<thread>-<slot>.part`, the process by the
/// number [`this_process`] drew, the thread by its number among those that
/// have written, and the slot by its place among that thread's parts open
/// at once (0 for the first). Two writers, of one file or of two in one
/// folder, in two windows, on two threads or one writing two at once, never
/// share a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub process: u64,
    pub thread: u64,
    pub slot: u64,
}

impl Part {
    /// The file's name.
    pub fn name(self) -> String {
        format!(".{:016x}-{}-{}.part", self.process, self.thread, self.slot)
    }

    /// The part `name` is the name of, if it is one: spelled exactly as
    /// [`Part::name`] spells it, and nothing else.
    pub fn of(name: &str) -> Option<Self> {
        let numbers = name.strip_prefix('.')?.strip_suffix(".part")?;
        let mut fields = numbers.split('-');
        let process = u64::from_str_radix(fields.next()?, 16).ok()?;
        let thread = fields.next()?.parse().ok()?;
        let slot = fields.next()?.parse().ok()?;
        let part = Self { process, thread, slot };
        (fields.next().is_none() && part.name() == name).then_some(part)
    }
}

/// Whether a file called `name` is a part this code made, for a test to
/// look for one left behind.
#[cfg(test)]
pub(crate) fn is_part(name: &str) -> bool {
    Part::of(name).is_some()
}

/// The part the next replacement begun on this thread writes `path` to,
/// when none is open on it: for a test to put something in its way.
#[cfg(test)]
pub(crate) fn part_of(path: &Path) -> PathBuf {
    let part = Part { process: this_process(), thread: this_thread(), slot: 0 };
    path.with_file_name(part.name())
}

/// A folder at every part a replacement of a path begun on this thread can
/// take, so that the write fails before a byte is written, for root as for
/// anyone, as a full disk would make it fail. Taken away when dropped.
#[cfg(test)]
pub(crate) struct InTheWay(Vec<PathBuf>);

#[cfg(test)]
impl InTheWay {
    pub(crate) fn of(path: &Path) -> Self {
        let first = part_of(path);
        let parts = (0..SLOTS)
            .map(|slot| {
                let part = Part { process: this_process(), thread: this_thread(), slot };
                first.with_file_name(part.name())
            })
            .collect::<Vec<_>>();
        for part in &parts {
            std::fs::create_dir_all(part.join("in the way")).expect("a folder in the part's way");
        }
        Self(parts)
    }
}

#[cfg(test)]
impl Drop for InTheWay {
    fn drop(&mut self) {
        for part in &self.0 {
            let _ = std::fs::remove_dir_all(part);
        }
    }
}

/// Mark the file at `path` read-only, as a person may, and say whether a
/// write to it is now refused: it is not for root, and a test of the
/// refusal has nothing to ask then.
#[cfg(test)]
pub(crate) fn mark_read_only(path: &Path) -> bool {
    let mut marked = std::fs::metadata(path).expect("a file to mark").permissions();
    marked.set_readonly(true);
    std::fs::set_permissions(path, marked).expect("a file that can be marked");
    refused_write(path).is_some()
}

/// What the system says of a write to the file at `path`, in its own words
/// ("Permission denied" on Unix, "Access is denied." on Windows), or
/// nothing where the write is not refused: for a test that a refusal is
/// passed on whole.
#[cfg(test)]
pub(crate) fn refused_write(path: &Path) -> Option<String> {
    let opened = std::fs::OpenOptions::new().write(true).open(path);
    opened.err().map(|why| why.to_string())
}

/// The names in `folder` that are parts this code made, for a test to see
/// that none was left.
#[cfg(test)]
pub(crate) fn parts_in(folder: &Path) -> Vec<String> {
    std::fs::read_dir(folder)
        .map(|names| {
            names
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| is_part(name))
                .collect()
        })
        .unwrap_or_default()
}

/// A number drawn at random once in each process, to name its parts. Not
/// the process id: two processes in two process-id namespaces (two
/// sandboxed windows, two containers, two machines over one home on NFS)
/// can have one id and one data directory, and their first writing
/// threads would share a part.
pub(crate) fn this_process() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    static DRAWN: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *DRAWN.get_or_init(|| std::collections::hash_map::RandomState::new().build_hasher().finish())
}

/// The threads that have begun a replacement, counted. This and the slots
/// below name the parts on disk, which a browser has none of.
#[cfg(not(target_arch = "wasm32"))]
static THREADS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

thread_local! {
    /// This thread's number among them.
    #[cfg(not(target_arch = "wasm32"))]
    static THREAD: u64 = THREADS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(not(target_arch = "wasm32"))]
fn this_thread() -> u64 {
    THREAD.with(|thread| *thread)
}

/// The parts open in this process, by thread and slot. A replacement may
/// be finished on another thread than the one that began it (the
/// autosave's is), so this is the process's and not a thread's.
#[cfg(not(target_arch = "wasm32"))]
static OPEN: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

/// A part's place, held while it is open.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
struct Slot {
    thread: u64,
    slot: u64,
}

#[cfg(not(target_arch = "wasm32"))]
impl Slot {
    /// The lowest slot this thread has not open.
    fn take() -> Self {
        let thread = this_thread();
        let mut open = OPEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let slot = (0..).find(|slot| !open.contains(&(thread, *slot))).unwrap_or_default();
        open.push((thread, slot));
        Self { thread, slot }
    }

    fn part(&self) -> Part {
        Part { process: this_process(), thread: self.thread, slot: self.slot }
    }
}

/// The most parts one thread has in one folder, open or left behind by a
/// removal that failed, before a replacement there is refused.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const SLOTS: u64 = 16;

/// Make the part `target` is written to, by `options`, in the lowest slot
/// that is free on the disk as well as among those open: a part this
/// process left (its removal failed) is passed over, and is not swept
/// until the process is gone. What refused is named, as a status line
/// shows a name ([`super::shown`]): a folder that cannot be written in, or
/// the last part in the way when every slot is taken.
#[cfg(not(target_arch = "wasm32"))]
fn open_part(
    target: &Path,
    options: &std::fs::OpenOptions,
) -> std::io::Result<(std::fs::File, PathBuf, Slot)> {
    open_part_by(target, |part| options.open(part))
}

/// [`open_part`], with the opening given: a test's door to a refusal
/// another system gives.
///
/// Windows answers "access denied", and not "already exists", for a new
/// file where a folder stands, as it does for one in a folder that cannot
/// be written. So which of the two it was is asked of the disk: a part with
/// something at its name is in the way (issue 779).
#[cfg(not(target_arch = "wasm32"))]
fn open_part_by(
    target: &Path,
    open: impl Fn(&Path) -> std::io::Result<std::fs::File>,
) -> std::io::Result<(std::fs::File, PathBuf, Slot)> {
    use std::io::ErrorKind::{AlreadyExists, PermissionDenied};
    // Held while the next is tried, so that it is not taken again.
    let mut passed = Vec::new();
    loop {
        let slot = Slot::take();
        let part = target.with_file_name(slot.part().name());
        let why = match open(&part) {
            Ok(file) => return Ok((file, part, slot)),
            Err(why) => why,
        };
        let in_the_way = why.kind() == AlreadyExists
            || why.kind() == PermissionDenied && std::fs::symlink_metadata(&part).is_ok();
        match why.kind() {
            _ if in_the_way && slot.slot + 1 < SLOTS => passed.push(slot),
            _ if in_the_way => {
                let part = part.file_name().unwrap_or_default().to_string_lossy();
                return Err(std::io::Error::new(
                    AlreadyExists,
                    format!("{} is in the way: {why}", super::shown(part)),
                ));
            }
            PermissionDenied => {
                let folder = target.parent().and_then(Path::file_name).unwrap_or_default();
                return Err(std::io::Error::new(
                    why.kind(),
                    format!(
                        "the folder {} cannot be written: {why}",
                        super::shown(folder.to_string_lossy())
                    ),
                ));
            }
            _ => return Err(why),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Slot {
    fn drop(&mut self) {
        let mut open = OPEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        open.retain(|held| *held != (self.thread, self.slot));
    }
}

/// How old a part, or a file of the library nothing names, must be before a
/// sweep takes it: older than any write takes, so that one another running
/// copy is half way through is never taken. A copy stopped for longer in
/// the middle of a write finds its part gone, and its write fails and
/// leaves the old file whole.
pub const STALE: Duration = Duration::from_secs(60 * 60);

/// Take away, from `folder`, the parts another process left that were last
/// written at least [`STALE`] before `now`.
pub fn sweep(folder: &Path, now: SystemTime) {
    swept(folder, now);
}

/// [`sweep`] `folder` and every folder in it, following no link.
pub fn sweep_under(folder: &Path, now: SystemTime) {
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        folders.extend(swept(&folder, now));
    }
}

/// [`sweep_under`] each of `folders`, the application's own three, on a
/// thread of its own, so that the start costs the drawing nothing however
/// many files they hold. A part of this process is never taken, so the
/// sweep may run beside the first writes.
pub fn sweep_at_start(folders: Vec<PathBuf>) {
    if folders.is_empty() {
        return;
    }
    let spawned = std::thread::Builder::new().name("sweep".to_string()).spawn(move || {
        let now = SystemTime::now();
        for folder in &folders {
            sweep_under(folder, now);
        }
    });
    if let Err(why) = spawned {
        log::warn!("could not start the sweep of parts: {why}");
    }
}

/// [`sweep`] one folder, and the folders in it, by one reading of it.
fn swept(folder: &Path, now: SystemTime) -> Vec<PathBuf> {
    let mut within = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return within;
    };
    for entry in entries.filter_map(Result::ok) {
        // Not followed: a link to a folder is not walked into.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            within.push(entry.path());
            continue;
        }
        let name = entry.file_name();
        let Some(part) = name.to_str().and_then(Part::of) else {
            continue;
        };
        if part.process == this_process() {
            continue;
        }
        let stale = entry
            .metadata()
            .and_then(|data| data.modified())
            .is_ok_and(|written| now.duration_since(written).is_ok_and(|age| age >= STALE));
        if stale && let Err(why) = std::fs::remove_file(entry.path()) {
            log::warn!("{}: {why}", entry.path().display());
        }
    }
    within
}

/// The sizes of the downloads made, by name, for [`super::size`].
#[cfg(target_arch = "wasm32")]
pub(super) static SIZES: Mutex<Vec<(String, u64)>> = Mutex::new(Vec::new());

/// A file written in a browser: its bytes, handed over as a download when
/// finished.
#[cfg(target_arch = "wasm32")]
#[derive(Debug)]
struct Download {
    name: String,
    bytes: std::io::Cursor<Vec<u8>>,
}

#[cfg(target_arch = "wasm32")]
impl Download {
    fn hand_over(&mut self) {
        let bytes = std::mem::take(self.bytes.get_mut());
        crate::web::download(&self.name, &bytes);
        let mut sizes = SIZES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        sizes.retain(|(of, _)| of != &self.name);
        sizes.push((self.name.clone(), bytes.len() as u64));
    }
}

#[cfg(test)]
mod tests;
