// SPDX-License-Identifier: AGPL-3.0-only

//! Where a file is read from and written to.
//!
//! On the desktop that is the file system, by path. A browser has no paths:
//! a file the user picks arrives as a name and its bytes, and a file the
//! application writes can only be handed back as a download. So the readers
//! and writers that open, import and export go through here, and a path is
//! what they are given on every target:
//!
//! - A picked file's bytes are **held** under its name ([`hold`]), and the
//!   name goes on as the path. [`open`] and [`read_mesh`] look there before
//!   the file system, and take the bytes out, so a picked file is read once.
//! - In a browser, [`create`] gives a writer that collects the bytes and
//!   hands them to the browser as a download of that name when it is
//!   flushed. On the desktop it is `File::create`.
//!
//! - A picture picked to be taken in, for a reference plane, a brush or a
//!   decal, comes by [`pick_picture`] as its name and its bytes, and never
//!   a path, on every target; one larger than [`MOST_PICTURE_BYTES`] is
//!   refused before it is read.
//!
//! - The racks, the brushes, the pictures taken in for decals and the
//!   library's index and notes are written by [`write_replacing`], so that
//!   a crash or a failed write leaves the old file whole. A decal's
//!   `.slots` file is not yet, and the library's items have a writer of
//!   their own (`app/library.rs`) that does not flush to the disk.
//!
//! The store of sculpts kept inside the browser is `app/shelf.rs`. See
//! `docs/WEB.md`.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Picked files not yet read, by name. A few at most, and usually one.
static HELD: Mutex<Vec<(PathBuf, Vec<u8>)>> = Mutex::new(Vec::new());

/// Keep a picked file's bytes under its name until it is read, and return
/// the name to pass on as its path. A second file of the same name replaces
/// the first.
pub fn hold(name: &str, bytes: Vec<u8>) -> PathBuf {
    let path = PathBuf::from(name);
    let mut held = HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    held.retain(|(existing, _)| existing != &path);
    held.push((path.clone(), bytes));
    path
}

/// Take a held file's bytes out, if `path` names one.
fn take(path: &Path) -> Option<Vec<u8>> {
    let mut held = HELD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let at = held.iter().position(|(existing, _)| existing == path)?;
    Some(held.swap_remove(at).1)
}

/// Open a file to read: a held one if `path` names it, else the file on disk.
pub fn open(path: &Path) -> std::io::Result<Box<dyn Read>> {
    if let Some(bytes) = take(path) {
        return Ok(Box::new(std::io::Cursor::new(bytes)));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        Ok(Box::new(std::io::BufReader::new(std::fs::File::open(path)?)))
    }
    #[cfg(target_arch = "wasm32")]
    Err(std::io::Error::new(std::io::ErrorKind::NotFound, "pick the file again"))
}

/// Read a mesh to import: a held one if `path` names it, else from disk.
pub fn read_mesh(path: &Path) -> Result<hani_core::ExportMesh, hani_core::import::ImportError> {
    if let Some(bytes) = take(path) {
        return hani_core::import::read_named(path, &bytes);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        hani_core::import::read_path(path)
    }
    #[cfg(target_arch = "wasm32")]
    Err(hani_core::import::ImportError::Io(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "pick the file again",
    )))
}

/// What a picture file may end in, to be picked and to be read among the
/// pictures kept.
pub const PICTURE_EXTENSIONS: [&str; 3] = ["png", "jpg", "jpeg"];

/// The most bytes a picture file picked may be, for whatever takes it in:
/// the most a reference picture may be in a `.hani` file.
pub const MOST_PICTURE_BYTES: u64 = hani_core::reference::MAX_PICTURE_BYTES as u64;

/// A picture file picked: its name, as the file had it, and its bytes. No
/// path, which in a browser it has not got.
#[derive(Debug, Clone, PartialEq)]
pub struct Picked {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Why a picture file picked was not read, or not taken as a picture. Said
/// the same way wherever it was picked, under the file's name.
#[derive(Debug, Clone, PartialEq)]
pub enum PictureRefused {
    /// Larger than the most a picture may be. `bytes` is as much of it as
    /// is known: its size, or the most and one more when it grew while it
    /// was read.
    TooLarge { name: String, bytes: u64, most: u64 },
    /// The file could not be read.
    Unread { name: String, why: String },
    /// The file was read, and its bytes are not a picture its taker can use
    /// ([`decoded`]).
    Undecoded { name: String, why: String },
}

impl std::fmt::Display for PictureRefused {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge { name, bytes, most } => {
                let (size, most) = size_and_most(*bytes, *most);
                write!(out, "{name} is {size}, over the {most} a picture may be")
            }
            Self::Unread { name, why } | Self::Undecoded { name, why } => {
                write!(out, "{name}: {why}")
            }
        }
    }
}

/// The bytes of the picture file called `name`, decoded by its taker's
/// `decode`; or why not, under the file's name, worded as every refusal of
/// a picture is.
pub fn decoded<T>(
    name: &str,
    bytes: &[u8],
    decode: impl FnOnce(&[u8]) -> Result<T, String>,
) -> Result<T, PictureRefused> {
    decode(bytes).map_err(|why| PictureRefused::Undecoded { name: name.to_string(), why })
}

/// A size over a most, both as a status line says them: in megabytes to one
/// place, or in bytes where the two would read the same in megabytes (the
/// most and a byte), so that a refusal never says one number twice.
pub fn size_and_most(bytes: u64, most: u64) -> (String, String) {
    let megabytes = |bytes: u64| format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0));
    let (size, said_most) = (megabytes(bytes), megabytes(most));
    match size == said_most {
        true => (format!("{bytes} bytes"), format!("{most} bytes")),
        false => (size, said_most),
    }
}

/// Ask for a picture file, under the dialog's `title`, and read it: its
/// name and bytes, or why it was not read. `None` when the dialog is
/// dismissed, which is no error. One larger than [`MOST_PICTURE_BYTES`] is
/// refused by its size before a byte of it is read.
pub async fn pick_picture(title: &'static str) -> Option<Result<Picked, PictureRefused>> {
    let handle = rfd::AsyncFileDialog::new()
        .set_title(title)
        .add_filter("Picture", &PICTURE_EXTENSIONS)
        .pick_file()
        .await?;
    Some(read_picked(&handle, MOST_PICTURE_BYTES).await)
}

/// A picked file's name and bytes. On the desktop, read from its path, its
/// size asked first.
#[cfg(not(target_arch = "wasm32"))]
async fn read_picked(handle: &rfd::FileHandle, most: u64) -> Result<Picked, PictureRefused> {
    let name = handle.file_name();
    let unread =
        |why: std::io::Error| PictureRefused::Unread { name: name.clone(), why: why.to_string() };
    let file = std::fs::File::open(handle.path()).map_err(unread)?;
    let size = file.metadata().map_err(unread)?.len();
    read_capped(&name, size, file, most)
}

/// A picked file's name and bytes. In a browser, which gives no path, from
/// the file the page was handed, its size asked first.
#[cfg(target_arch = "wasm32")]
async fn read_picked(handle: &rfd::FileHandle, most: u64) -> Result<Picked, PictureRefused> {
    let name = handle.file_name();
    let size = handle.inner().size() as u64;
    within(&name, size, most)?;
    let bytes = handle.read().await;
    read_capped(&name, size, bytes.as_slice(), most)
}

/// Refused, when a file called `name` of `bytes` is over `most`.
fn within(name: &str, bytes: u64, most: u64) -> Result<(), PictureRefused> {
    match bytes > most {
        true => Err(PictureRefused::TooLarge { name: name.to_string(), bytes, most }),
        false => Ok(()),
    }
}

/// The bytes of a file called `name`, whose size is said to be `size`, from
/// `source`: refused unread when `size` is over `most`, and refused having
/// read no more than `most` and one byte when it turns out longer than its
/// size said (a file that grew after it was asked).
fn read_capped(
    name: &str,
    size: u64,
    source: impl Read,
    most: u64,
) -> Result<Picked, PictureRefused> {
    within(name, size, most)?;
    let mut bytes = Vec::with_capacity(size as usize);
    source
        .take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(|why| PictureRefused::Unread { name: name.to_string(), why: why.to_string() })?;
    within(name, bytes.len() as u64, most)?;
    Ok(Picked { name: name.to_string(), bytes })
}

/// Create a file to write. In a browser, a download of that file's name,
/// which starts when the writer is flushed.
pub fn create(path: &Path) -> std::io::Result<Box<dyn Write>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Ok(Box::new(std::fs::File::create(path)?))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "sculpt".to_string());
        Ok(Box::new(Download { name, bytes: Vec::new() }))
    }
}

/// How many bytes a file just written holds. In a browser, those of the
/// last download of that name.
pub fn size(path: &Path) -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::fs::metadata(path).map(|data| data.len()).unwrap_or(0)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned());
        let sizes = SIZES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        sizes.iter().rev().find(|(of, _)| Some(of) == name.as_ref()).map_or(0, |(_, size)| *size)
    }
}

/// Write `bytes` to `path` by way of a file beside it, so that what is
/// there is always the old file or the new one, whole: the new one is
/// written under another name, flushed to the disk, and renamed over the
/// old, under the name [`part_of`] gives it. The library's index and
/// notes, the racks, the brushes and the pictures taken in for decals are
/// written so (issue 423). A failure leaves the old file as it was and
/// takes away the one beside it. What it says of a failure names the file,
/// not its folder, for a status line.
pub fn write_replacing(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory).map_err(|why| format!("{name}: {why}"))?;
    }
    let part = part_of(path);
    let written = std::fs::File::create(&part)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&part, path));
    written.map_err(|why| {
        let _ = std::fs::remove_file(&part);
        format!("{name}: {why}")
    })
}

/// The threads that have written by [`write_replacing`], counted.
static WRITERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

thread_local! {
    /// This thread's number among the writers.
    static WRITER: u64 = WRITERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// A number drawn at random once in each process, to name its parts.
/// Not the process id: two processes in two process-id namespaces (two
/// sandboxed windows, two containers, two machines over one home on NFS)
/// can have one id and one data directory, and their first writing
/// threads would share a part.
fn this_process() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    static DRAWN: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *DRAWN.get_or_init(|| std::collections::hash_map::RandomState::new().build_hasher().finish())
}

/// The file beside `path` that [`write_replacing`] on this thread writes
/// first: `.<process>-<thread>.part`, the process by the number
/// [`this_process`] drew. Hidden, and of an extension no reader of the
/// data directory takes, so that one a crash leaves is read as nothing.
/// Named for the process and the thread, so that two writers, of one file
/// or of two in one folder, in two windows or on two threads, never write
/// into one file beside it (one thread's writes do not overlap); and not
/// for the file, so that a file whose name fits the file system is not
/// refused for the length of its part's.
pub(crate) fn part_of(path: &Path) -> PathBuf {
    WRITER.with(|thread| part_named(path, this_process(), *thread))
}

/// The part of `path` for the process that drew `process`, on its thread
/// numbered `thread`.
fn part_named(path: &Path, process: u64, thread: u64) -> PathBuf {
    path.with_file_name(format!(".{process:016x}-{thread}.part"))
}

/// The sizes of the downloads made, by name, for [`size`].
#[cfg(target_arch = "wasm32")]
static SIZES: Mutex<Vec<(String, u64)>> = Mutex::new(Vec::new());

/// A file written in a browser: its bytes, handed over as a download when
/// flushed. A writer dropped without a flush, as one is when a writer stops
/// at an error, downloads nothing.
#[cfg(target_arch = "wasm32")]
struct Download {
    name: String,
    bytes: Vec<u8>,
}

#[cfg(target_arch = "wasm32")]
impl Write for Download {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if self.bytes.is_empty() {
            return Ok(());
        }
        let bytes = std::mem::take(&mut self.bytes);
        crate::web::download(&self.name, &bytes);
        let mut sizes = SIZES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        sizes.retain(|(of, _)| of != &self.name);
        sizes.push((self.name.clone(), bytes.len() as u64));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_file_is_read_once_by_its_name() {
        let path = hold("held-once.hani", b"the bytes".to_vec());
        assert_eq!(path, PathBuf::from("held-once.hani"));
        let mut read = String::new();
        open(&path).unwrap().read_to_string(&mut read).unwrap();
        assert_eq!(read, "the bytes");
        // Taken out by the read: a second open goes to the disk, where there
        // is no such file.
        assert!(open(&path).is_err());
    }

    #[test]
    fn a_second_file_of_the_same_name_replaces_the_first() {
        hold("held-twice.hani", b"first".to_vec());
        let path = hold("held-twice.hani", b"second".to_vec());
        let mut read = String::new();
        open(&path).unwrap().read_to_string(&mut read).unwrap();
        assert_eq!(read, "second");
        assert!(open(&path).is_err());
    }

    #[test]
    fn a_held_mesh_is_read_by_the_extension_of_its_name() {
        let ascii = b"solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\n\
                      vertex 0 1 0\nendloop\nendfacet\nendsolid t\n";
        let path = hold("held-mesh.stl", ascii.to_vec());
        let mesh = read_mesh(&path).unwrap();
        assert_eq!(mesh.triangles.len(), 1);
    }

    /// A folder of this test's own, empty.
    fn folder(name: &str) -> PathBuf {
        let folder = crate::paths::test_root().join(format!("files-{name}"));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// A file written in place of one there is the new one, whole, and
    /// nothing is left beside it; one written where there was none, in a
    /// folder not made yet, is there.
    #[test]
    fn a_file_written_replacing_is_the_new_one_whole() {
        let folder = folder("replacing");
        let path = folder.join("Inks.rack");
        std::fs::write(&path, "the old one").unwrap();
        write_replacing(&path, b"the new one").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "the new one");
        let deeper = folder.join("not yet").join("Skin.rack");
        write_replacing(&deeper, b"made").unwrap();
        assert_eq!(std::fs::read_to_string(&deeper).unwrap(), "made");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2, "something was left beside");
    }

    /// A write that fails leaves the old file as it was, and says which
    /// file by its name and not its folder. It is made to fail by a folder
    /// where the file beside it would go, which fails for root as it does
    /// for anyone, as a folder made read-only would not.
    #[test]
    fn a_write_that_fails_leaves_the_old_file_whole() {
        let folder = folder("failing");
        let path = folder.join("Inks.rack");
        std::fs::write(&path, "the old one").unwrap();
        std::fs::create_dir_all(part_of(&path)).unwrap();
        let why = write_replacing(&path, b"the new one").unwrap_err();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "the old one");
        assert!(why.starts_with("Inks.rack: "), "{why}");
        assert!(!why.contains(&*folder.to_string_lossy()), "{why}");
    }

    /// Two writes of one file at once, on two threads of one process, as
    /// two pictures taken in on the thread pool can be, each write it
    /// whole, and it is one of them.
    #[test]
    fn two_writers_of_one_file_at_once_each_write_it_whole() {
        let folder = folder("two-writers");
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
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "something was left beside");
    }

    /// A file whose name fits the file system is written: the file beside
    /// it is not named longer than it.
    #[test]
    fn a_file_of_the_longest_name_is_written() {
        let path = folder("long").join(format!("{}.rack", "y".repeat(250)));
        assert_eq!(write_replacing(&path, b"long"), Ok(()));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "long");
    }

    /// The process is named by a number it drew, the same at every write,
    /// and not by its id, which two processes in two process-id namespaces
    /// over one data directory can share. (Two such processes cannot be
    /// made inside one test; the review of pull request 473 ran them, as
    /// pid 1 each under `unshare`, outside the suite.)
    #[test]
    fn a_process_is_named_by_a_number_it_drew_and_not_its_id() {
        assert_eq!(this_process(), this_process());
        assert_ne!(this_process(), u64::from(std::process::id()), "named by the process id");
    }

    /// A source of `left` bytes that counts what is read of it.
    struct Counted<'a> {
        left: u64,
        read: &'a std::cell::Cell<u64>,
    }

    impl Read for Counted<'_> {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            let n = (into.len() as u64).min(self.left) as usize;
            into[..n].fill(7);
            self.left -= n as u64;
            self.read.set(self.read.get() + n as u64);
            Ok(n)
        }
    }

    /// A picture whose size is over the most is refused by its size, and
    /// not a byte of it is read.
    #[test]
    fn a_picture_said_to_be_too_large_is_refused_unread() {
        let read = std::cell::Cell::new(0);
        let source = Counted { left: 5000, read: &read };
        let refused = read_capped("Moon.png", 5000, source, 1000).unwrap_err();
        assert_eq!(
            refused,
            PictureRefused::TooLarge { name: "Moon.png".into(), bytes: 5000, most: 1000 }
        );
        assert_eq!(read.get(), 0, "read before it was refused");
    }

    /// A picture that is longer than its size said, as a file that grew
    /// after it was asked, is refused having read the most and one byte.
    #[test]
    fn a_picture_longer_than_said_is_refused_at_the_most() {
        let read = std::cell::Cell::new(0);
        let source = Counted { left: 1_000_000, read: &read };
        let refused = read_capped("Moon.png", 10, source, 1000).unwrap_err();
        assert_eq!(
            refused,
            PictureRefused::TooLarge { name: "Moon.png".into(), bytes: 1001, most: 1000 }
        );
        assert_eq!(read.get(), 1001, "read past the most");
    }

    /// The refusal names the file, its size and the most, in megabytes.
    #[test]
    fn a_refusal_says_the_size_and_the_most() {
        let refused = PictureRefused::TooLarge {
            name: "Moon.png".into(),
            bytes: 80 * 1024 * 1024,
            most: MOST_PICTURE_BYTES,
        };
        assert_eq!(refused.to_string(), "Moon.png is 80.0 MB, over the 64.0 MB a picture may be");
    }

    /// A picture a byte over the most would read as the most in megabytes,
    /// so it is said in bytes: a refusal never says one number twice.
    #[test]
    fn a_refusal_a_byte_over_says_two_numbers() {
        let refused = PictureRefused::TooLarge {
            name: "m.png".into(),
            bytes: MOST_PICTURE_BYTES + 1,
            most: MOST_PICTURE_BYTES,
        };
        assert_eq!(
            refused.to_string(),
            "m.png is 67108865 bytes, over the 67108864 bytes a picture may be"
        );
        // A small most, as the tests give: a byte over is still two numbers.
        assert_eq!(size_and_most(1001, 1000), ("1001 bytes".into(), "1000 bytes".into()));
    }

    /// A read that fails is refused with the reason, under the file's name.
    #[test]
    fn a_picture_that_cannot_be_read_says_why() {
        struct Failing;
        impl Read for Failing {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("the disk went away"))
            }
        }
        let refused = read_capped("Moon.png", 10, Failing, 1000).unwrap_err();
        assert_eq!(refused.to_string(), "Moon.png: the disk went away");
    }

    proptest::proptest! {
        /// Whatever a picture's length and the most, and whatever its size
        /// is said to be, it is read whole when it is no longer than the
        /// most and its size said so, and refused otherwise; and no more
        /// than the most and one byte of it is ever read.
        #[test]
        fn a_picture_is_read_whole_or_refused_and_never_past_the_most(
            length in 0u64..4096,
            said in 0u64..4096,
            most in 0u64..2048,
        ) {
            let read = std::cell::Cell::new(0);
            let source = Counted { left: length, read: &read };
            let answer = read_capped("Moon.png", said, source, most);
            proptest::prop_assert!(read.get() <= most + 1, "read {} of {length}", read.get());
            if said <= most && length <= most {
                let picked = answer.expect("a picture under the most");
                proptest::prop_assert_eq!(picked.bytes.len() as u64, length);
                proptest::prop_assert_eq!(picked.name, "Moon.png");
            } else {
                let refused = matches!(answer, Err(PictureRefused::TooLarge { .. }));
                proptest::prop_assert!(refused);
            }
        }

        /// Whatever is over the most, its size and the most never read the
        /// same.
        #[test]
        fn a_size_over_the_most_never_reads_as_the_most(
            most in 0u64..1 << 40,
            over in 1u64..1 << 24,
        ) {
            let (size, said_most) = size_and_most(most + over, most);
            proptest::prop_assert_ne!(size, said_most);
        }

        /// Two processes, or two threads of one, have two parts for any
        /// file, whatever their numbers.
        #[test]
        fn two_writers_have_two_parts(
            one in proptest::prelude::any::<u64>(),
            other in proptest::prelude::any::<u64>(),
            thread in 0u64..64,
        ) {
            proptest::prop_assume!(one != other);
            let path = Path::new("racks").join("Inks.rack");
            proptest::prop_assert_ne!(part_named(&path, one, thread), part_named(&path, other, thread));
            proptest::prop_assert_ne!(part_named(&path, one, thread), part_named(&path, one, thread + 1));
        }
    }
}
