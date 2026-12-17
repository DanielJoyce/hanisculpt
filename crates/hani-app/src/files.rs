// SPDX-License-Identifier: AGPL-3.0-only

//! Where a file is read from and written to.
//!
//! On the desktop that is the file system, by path. A browser has no paths:
//! a file the user picks arrives as a name and its bytes, and a file the
//! application writes can only be handed back as a download. So the readers
//! and writers that open, import and export go through here, and a path is
//! what they are given on every target:
//!
//! - A sculpt to open or a mesh to import is asked for by [`pick_to_open`].
//!   In a browser its bytes are **held** under its name ([`hold`]), and the
//!   name goes on as the path. [`open`] and [`read_mesh`] look there before
//!   the file system, and take the bytes out, so a picked file is read once.
//! - Where a file is written is asked by [`pick_save`]. In a browser,
//!   [`create`] gives a writer that collects the bytes and hands them to
//!   the browser as a download of that name when it is flushed. On the
//!   desktop it is `File::create`.
//! - Any other file picked to be read, a picture for a reference plane, a
//!   brush or a decal, a model, a brush's map, a brush file, comes by
//!   [`pick`] or [`pick_several`] as its name and its bytes, and never a
//!   path, on every target; one larger than its kind's most
//!   ([`Readable`]) is refused before it is read. A picture is decoded by
//!   [`decoded`], within a most side and a most of bytes decoded, and
//!   every refusal is one [`Refused`], worded once, with the file's name
//!   [`shown`] as a status line can hold it.
//! - The racks, the brushes, the pictures taken in for decals and the
//!   library's index and notes are written by [`write_replacing`], so that
//!   a crash or a failed write leaves the old file whole. A decal's
//!   `.slots` file is not yet, and the library's items have a writer of
//!   their own (`app/library.rs`) that does not flush to the disk.
//!
//! Every file dialog of the application is here. Each is async, and driven
//! through a `Task`, because the portal dialog is a round trip to another
//! process: the blocking form would stall the event loop, which is the
//! same thread that draws. Each opens unparented: iced 0.14 gives no way to
//! hand `rfd` a window handle (the one route, `iced::window::run`, hands
//! back a borrowed handle on the event loop thread, and its return type
//! must be `Send`, so it cannot reach an async task). In practice the
//! portal still centres the dialog on the right screen.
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

/// The most pixels a picture decoded may be on its longer side. A phone's
/// camera of 48 megapixels takes 8064 by 6048 (arithmetic), which is
/// under it; nothing that takes a picture in draws more: a reference is
/// brought down to `hani_gpu::MOST_PIXELS_ACROSS` (2048), a brush's
/// picture is averaged down to `MAX_ALPHA_SIZE` (512), and a decal is
/// held whole and laid over a body a few centimetres across.
pub const MOST_PICTURE_SIDE: u32 = 8192;

/// The most bytes a picture decoded may take: a picture [`MOST_PICTURE_SIDE`]
/// square at eight bits of red, green, blue and alpha, 8192 × 8192 × 4
/// (arithmetic). One of sixteen bits a channel is refused over 5792
/// square; one of sixteen bits of grey, as a brush's picture may be, is
/// not refused under the most side. What is held to it is the size the
/// header declares; what a decoder takes on the way is not: a progressive
/// JPEG of 8192 square was measured at about 600 MB at its peak, in the
/// review of pull request 506.
pub const MOST_DECODED_BYTES: u64 = 8192 * 8192 * 4;

/// A kind of file picked to be read: what one is called when it is
/// refused, the name of the dialog's filter, what its name may end in, and
/// the most bytes a file of a name may be. Every file picked to be read
/// whole is picked by [`pick`] or [`pick_several`], with one of these.
#[derive(Debug, Clone, Copy)]
pub struct Readable {
    /// What one is, as a refusal ends: "over the 64.0 MB *a picture* may
    /// be".
    pub what: &'static str,
    /// The filter the dialog offers.
    pub filter: &'static str,
    /// What a file's name may end in, without the dot.
    pub extensions: &'static [&'static str],
    /// The most bytes a file of this name may be. By its name, since a
    /// model's most is by its extension.
    pub most: fn(&str) -> u64,
}

/// A picture, for a reference plane, a brush or a decal.
pub const PICTURE: Readable = Readable {
    what: "a picture",
    filter: "Picture",
    extensions: &PICTURE_EXTENSIONS,
    most: |_| MOST_PICTURE_BYTES,
};

/// A file picked: its name, as the file had it, and its bytes. No path,
/// which in a browser it has not got.
#[derive(Debug, Clone, PartialEq)]
pub struct Picked {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Why a file picked was not read, or not taken as what it was picked to
/// be. Said the same way wherever it was picked, under the file's name as
/// [`shown`] fits it to a status line.
#[derive(Debug, Clone, PartialEq)]
pub enum Refused {
    /// Larger than the most `what` may be. `bytes` is as much of it as is
    /// known: its size, or the most and one more when it grew while it was
    /// read.
    TooLarge { name: String, bytes: u64, most: u64, what: &'static str },
    /// A picture wider or taller than [`MOST_PICTURE_SIDE`], refused before
    /// it is decoded.
    TooWide { name: String, width: u32, height: u32 },
    /// A picture that would take more than [`MOST_DECODED_BYTES`] decoded,
    /// refused before it is decoded.
    TooLargeDecoded { name: String, bytes: u64 },
    /// The file could not be read. On the desktop: in a browser the bytes
    /// of a picked file are handed over whole, or the page is gone.
    #[cfg_attr(target_arch = "wasm32", expect(dead_code))]
    Unread { name: String, why: String },
    /// The file was read, and its bytes are not what its taker can use.
    Undecoded { name: String, why: String },
}

impl std::fmt::Display for Refused {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge { name, bytes, most, what } => {
                let (size, most) = size_and_most(*bytes, *most);
                write!(out, "{} is {size}, over the {most} {what} may be", shown(name))
            }
            Self::TooWide { name, width, height } => write!(
                out,
                "{} is {width} by {height} pixels, over the {MOST_PICTURE_SIDE} a side a picture \
                 may be",
                shown(name)
            ),
            Self::TooLargeDecoded { name, bytes } => {
                let (size, most) = size_and_most(*bytes, MOST_DECODED_BYTES);
                write!(out, "{} is {size} decoded, over the {most} a picture may be", shown(name))
            }
            Self::Unread { name, why } | Self::Undecoded { name, why } => {
                write!(out, "{}: {why}", shown(name))
            }
        }
    }
}

/// The most characters of a file's name a status line shows.
pub const MOST_SHOWN: usize = 60;

/// The characters of the Unicode general categories Cf (format: the marks
/// and controls of the direction of writing, the joiners and the
/// zero-width spaces), Zl and Zp (the line and paragraph separators), as
/// `DerivedGeneralCategory.txt` of Unicode 16.0 gives them. Cc (control,
/// a line break or a tab among them) is `char::is_control`. Neither the
/// standard library nor a crate in the tree says a character's category.
const NOT_SHOWN: [std::ops::RangeInclusive<char>; 21] = [
    '\u{ad}'..='\u{ad}',
    '\u{600}'..='\u{605}',
    '\u{61c}'..='\u{61c}',
    '\u{6dd}'..='\u{6dd}',
    '\u{70f}'..='\u{70f}',
    '\u{890}'..='\u{891}',
    '\u{8e2}'..='\u{8e2}',
    '\u{180e}'..='\u{180e}',
    '\u{200b}'..='\u{200f}',
    '\u{2028}'..='\u{202e}',
    '\u{2060}'..='\u{2064}',
    '\u{2066}'..='\u{206f}',
    '\u{feff}'..='\u{feff}',
    '\u{fff9}'..='\u{fffb}',
    '\u{110bd}'..='\u{110bd}',
    '\u{110cd}'..='\u{110cd}',
    '\u{13430}'..='\u{1343f}',
    '\u{1bca0}'..='\u{1bca3}',
    '\u{1d173}'..='\u{1d17a}',
    '\u{e0001}'..='\u{e0001}',
    '\u{e0020}'..='\u{e007f}',
];

/// A file's name as a status line shows it: with nothing that ends a line,
/// changes the direction of writing or is not seen (the characters of the
/// categories Cc, Cf, Zl and Zp, [`NOT_SHOWN`]), and no longer than
/// [`MOST_SHOWN`] characters, shortened in the middle, where a name says
/// least, with an ellipsis. Cut by character and not by what a reader sees
/// as one, so a letter with a mark on it, or an emoji of several, may be
/// split at the cut: for a status line, no matter. A path is
/// [`shown_path`].
pub fn shown(name: impl std::fmt::Display) -> String {
    shortened(clean(name))
}

/// A path as a status line shows it, cleaned as [`shown`] cleans a name:
/// whole if it fits in [`MOST_SHOWN`] characters; otherwise its file's name
/// whole, after as much of the end of its folders as fits, from an
/// ellipsis; and a name too long to leave room for a folder alone, as
/// [`shown`] gives it. The start of a path, the home folder, is what is
/// let go first, and the file's name last.
pub fn shown_path(path: &std::path::Path) -> String {
    let whole = clean(path.display());
    let Some(name) = path.file_name().map(|name| clean(name.to_string_lossy())) else {
        return shortened(whole);
    };
    if whole.len() <= MOST_SHOWN || !whole.ends_with(&name) {
        return shortened(whole);
    }
    // An ellipsis, a separator at the least, and the name.
    if name.len() + 2 > MOST_SHOWN {
        return shortened(name);
    }
    let folders = &whole[..whole.len() - name.len()];
    let room = MOST_SHOWN - 1 - name.len();
    ['…'].iter().chain(&folders[folders.len() - room..]).chain(&name).collect()
}

/// The characters of `name` a status line shows.
fn clean(name: impl std::fmt::Display) -> Vec<char> {
    let unseen = |c: char| c.is_control() || NOT_SHOWN.iter().any(|range| range.contains(&c));
    name.to_string().chars().filter(|&c| !unseen(c)).collect()
}

/// `kept`, or no more than [`MOST_SHOWN`] of it, shortened in the middle.
fn shortened(kept: Vec<char>) -> String {
    if kept.len() <= MOST_SHOWN {
        return kept.into_iter().collect();
    }
    let tail = (MOST_SHOWN - 1) / 2;
    let head = MOST_SHOWN - 1 - tail;
    let (start, end) = (&kept[..head], &kept[kept.len() - tail..]);
    start.iter().chain(&['…']).chain(end).collect()
}

/// The bytes of the picture file called `name`, decoded within
/// [`MOST_PICTURE_SIDE`] and [`MOST_DECODED_BYTES`], and taken by its
/// taker's `take`; or why not, under the file's name, worded as every
/// refusal is. A picture over either most is refused by its header,
/// before a pixel of it is decoded.
pub fn decoded<T>(
    name: &str,
    bytes: &[u8],
    take: impl FnOnce(image::DynamicImage) -> Result<T, String>,
) -> Result<T, Refused> {
    let undecoded = |why: String| Refused::Undecoded { name: name.to_string(), why };
    take(decode_within(name, bytes)?).map_err(undecoded)
}

/// [`decoded`]'s decoding: the header read, held to the two mosts, and
/// then the pixels.
fn decode_within(name: &str, bytes: &[u8]) -> Result<image::DynamicImage, Refused> {
    use image::ImageDecoder;
    let undecoded = |why: String| Refused::Undecoded { name: name.to_string(), why };
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|why| undecoded(why.to_string()))?;
    let decoder = reader.into_decoder().map_err(|why| undecoded(why.to_string()))?;
    let (width, height) = decoder.dimensions();
    if width.max(height) > MOST_PICTURE_SIDE {
        return Err(Refused::TooWide { name: name.to_string(), width, height });
    }
    let decoded = decoder.total_bytes();
    if decoded > MOST_DECODED_BYTES {
        return Err(Refused::TooLargeDecoded { name: name.to_string(), bytes: decoded });
    }
    image::DynamicImage::from_decoder(decoder).map_err(|why| undecoded(why.to_string()))
}

/// A size over a most, both as a status line says them: to one place, in
/// megabytes, or in kilobytes for a most under a megabyte, so that the most
/// is never rounded to a number it is not; or in bytes, in threes, where
/// the two would read the same (the most and a byte), so that a refusal
/// never says one number twice.
pub fn size_and_most(bytes: u64, most: u64) -> (String, String) {
    const MEGABYTE: u64 = 1024 * 1024;
    let (unit, per) = if most < MEGABYTE { ("KB", 1024.0) } else { ("MB", MEGABYTE as f64) };
    let megabytes = |bytes: u64| format!("{:.1} {unit}", bytes as f64 / per);
    let in_threes = |n: u64| {
        let digits = n.to_string();
        let threes: Vec<&str> = digits
            .as_bytes()
            .rchunks(3)
            .rev()
            .map(|three| std::str::from_utf8(three).unwrap_or_default())
            .collect();
        threes.join(",")
    };
    let (size, said_most) = (megabytes(bytes), megabytes(most));
    match size == said_most {
        true => (format!("{} bytes", in_threes(bytes)), format!("{} bytes", in_threes(most))),
        false => (size, said_most),
    }
}

/// The dialog that asks for a file of `kind`, under `title`.
fn asking(title: &str, kind: Readable) -> rfd::AsyncFileDialog {
    rfd::AsyncFileDialog::new().set_title(title).add_filter(kind.filter, kind.extensions)
}

/// Ask for a file of `kind`, under the dialog's `title`, and read it: its
/// name and bytes, or why it was not read. `None` when the dialog is
/// dismissed, which is no error. One larger than its most is refused by
/// its size before a byte of it is read, on the desktop and in a browser.
pub async fn pick(title: &'static str, kind: Readable) -> Option<Result<Picked, Refused>> {
    let handle = asking(title, kind).pick_file().await?;
    Some(read_picked(&handle, kind).await)
}

/// [`pick`], for as many files of `kind` as are picked at once, each read
/// or refused as [`pick`] reads or refuses one.
pub async fn pick_several(
    title: &'static str,
    kind: Readable,
) -> Option<Vec<Result<Picked, Refused>>> {
    let handles = asking(title, kind).pick_files().await?;
    let mut read = Vec::with_capacity(handles.len());
    for handle in &handles {
        read.push(read_picked(handle, kind).await);
    }
    Some(read)
}

/// A picked file's name and bytes. On the desktop, read from its path, its
/// size asked first.
#[cfg(not(target_arch = "wasm32"))]
async fn read_picked(handle: &rfd::FileHandle, kind: Readable) -> Result<Picked, Refused> {
    let name = handle.file_name();
    let unread = |why: std::io::Error| Refused::Unread { name: name.clone(), why: why.to_string() };
    let file = std::fs::File::open(handle.path()).map_err(unread)?;
    let size = file.metadata().map_err(unread)?.len();
    read_capped(&name, size, file, (kind.most)(&name), kind.what)
}

/// A picked file's name and bytes. In a browser, which gives no path, from
/// the file the page was handed, its size asked first.
#[cfg(target_arch = "wasm32")]
async fn read_picked(handle: &rfd::FileHandle, kind: Readable) -> Result<Picked, Refused> {
    let name = handle.file_name();
    let most = (kind.most)(&name);
    within(&name, handle.inner().size() as u64, most, kind.what)?;
    let bytes = handle.read().await;
    within(&name, bytes.len() as u64, most, kind.what)?;
    Ok(Picked { name, bytes })
}

/// Refused, when a file called `name` of `bytes` is over `most`, the most
/// `what` may be.
pub fn within(name: &str, bytes: u64, most: u64, what: &'static str) -> Result<(), Refused> {
    match bytes > most {
        true => Err(Refused::TooLarge { name: name.to_string(), bytes, most, what }),
        false => Ok(()),
    }
}

/// The bytes of a file called `name`, whose size is said to be `size`,
/// from `source`: refused unread when `size` is over `most`, the most
/// `what` may be, and refused having read no more than `most` and one byte
/// when it turns out longer than its size said (a file that grew after it
/// was asked). On the desktop: in a browser the bytes are handed over
/// whole, and are only measured.
#[cfg(not(target_arch = "wasm32"))]
fn read_capped(
    name: &str,
    size: u64,
    source: impl Read,
    most: u64,
    what: &'static str,
) -> Result<Picked, Refused> {
    within(name, size, most, what)?;
    let mut bytes = Vec::with_capacity(size as usize);
    source
        .take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(|why| Refused::Unread { name: name.to_string(), why: why.to_string() })?;
    within(name, bytes.len() as u64, most, what)?;
    Ok(Picked { name: name.to_string(), bytes })
}

/// Ask where a file of `extension` goes, under `title`, offering `name`;
/// the path to [`create`] it at. A name handed back with no extension is
/// given this one, so that the file is known again by the dialog that
/// opens it. In a browser, which asks where a download goes itself, or
/// puts it with the others, `name`, with no dialog.
pub async fn pick_save(
    title: String,
    filter: &'static str,
    extension: &'static str,
    name: String,
) -> Option<PathBuf> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (title, filter, extension);
        Some(PathBuf::from(name))
    }
    #[cfg(not(target_arch = "wasm32"))]
    rfd::AsyncFileDialog::new()
        .set_title(title)
        .add_filter(filter, &[extension])
        .set_file_name(name)
        .save_file()
        .await
        .map(|handle| {
            let path = handle.path().to_path_buf();
            if path.extension().is_some() { path } else { path.with_extension(extension) }
        })
}

/// Ask for a file to open by its path, under `title`: a sculpt to open or
/// a mesh to import, which on the desktop is read from where it is, as it
/// is needed. In a browser, which gives no path, its bytes are [`hold`]
/// under its name, and the name is the path.
pub async fn pick_to_open(
    title: &'static str,
    filter: &'static str,
    extensions: &'static [&'static str],
) -> Option<PathBuf> {
    let handle = rfd::AsyncFileDialog::new()
        .set_title(title)
        .add_filter(filter, extensions)
        .pick_file()
        .await?;
    #[cfg(target_arch = "wasm32")]
    return Some(hold(&handle.file_name(), handle.read().await));
    #[cfg(not(target_arch = "wasm32"))]
    Some(handle.path().to_path_buf())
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
pub(crate) mod tests {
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
        let refused = read_capped("Moon.png", 5000, source, 1000, "a picture").unwrap_err();
        assert_eq!(
            refused,
            Refused::TooLarge {
                name: "Moon.png".into(),
                bytes: 5000,
                most: 1000,
                what: "a picture"
            }
        );
        assert_eq!(read.get(), 0, "read before it was refused");
    }

    /// A picture that is longer than its size said, as a file that grew
    /// after it was asked, is refused having read the most and one byte.
    #[test]
    fn a_picture_longer_than_said_is_refused_at_the_most() {
        let read = std::cell::Cell::new(0);
        let source = Counted { left: 1_000_000, read: &read };
        let refused = read_capped("Moon.png", 10, source, 1000, "a picture").unwrap_err();
        assert_eq!(
            refused,
            Refused::TooLarge {
                name: "Moon.png".into(),
                bytes: 1001,
                most: 1000,
                what: "a picture"
            }
        );
        assert_eq!(read.get(), 1001, "read past the most");
    }

    /// The refusal names the file, its size and the most, in megabytes.
    #[test]
    fn a_refusal_says_the_size_and_the_most() {
        let refused = Refused::TooLarge {
            name: "Moon.png".into(),
            bytes: 80 * 1024 * 1024,
            most: MOST_PICTURE_BYTES,
            what: "a picture",
        };
        assert_eq!(refused.to_string(), "Moon.png is 80.0 MB, over the 64.0 MB a picture may be");
    }

    /// A picture a byte over the most would read as the most in megabytes,
    /// so it is said in bytes: a refusal never says one number twice.
    #[test]
    fn a_refusal_a_byte_over_says_two_numbers() {
        let refused = Refused::TooLarge {
            name: "m.png".into(),
            bytes: MOST_PICTURE_BYTES + 1,
            most: MOST_PICTURE_BYTES,
            what: "a picture",
        };
        assert_eq!(
            refused.to_string(),
            "m.png is 67,108,865 bytes, over the 67,108,864 bytes a picture may be"
        );
        // A small most, as the tests give: a byte over is still two numbers.
        assert_eq!(size_and_most(1001, 1000), ("1,001 bytes".into(), "1,000 bytes".into()));
    }

    /// A most under a megabyte is said in kilobytes, where in megabytes to
    /// one place a quarter of one would read as 0.2 and a byte over it as
    /// 0.3.
    #[test]
    fn a_most_under_a_megabyte_is_said_in_kilobytes() {
        let most = 256 * 1024;
        assert_eq!(size_and_most(most + 1, most), ("262,145 bytes".into(), "262,144 bytes".into()));
        assert_eq!(size_and_most(300_000, most), ("293.0 KB".into(), "256.0 KB".into()));
        assert_eq!(size_and_most(3 << 20, 2 << 20), ("3.0 MB".into(), "2.0 MB".into()));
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
        let refused = read_capped("Moon.png", 10, Failing, 1000, "a picture").unwrap_err();
        assert_eq!(refused.to_string(), "Moon.png: the disk went away");
    }

    /// A PNG of one pixel whose header says it is `width` by `height`, of
    /// the PNG colour type `colour` (6 is red, green, blue and alpha) at
    /// `depth` bits a channel: a file of some seventy bytes that declares
    /// a picture as large as it likes. Its header's check is made again, so
    /// that a decoder reads on to its pixels, which are not there.
    pub(crate) fn png_declaring(width: u32, height: u32, depth: u8, colour: u8) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::RgbaImage::new(1, 1)
            .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
            .expect("a test picture");
        // Eight bytes of signature, then the header: its length and its
        // type, four bytes each, its thirteen bytes, and its check.
        bytes[16..20].copy_from_slice(&width.to_be_bytes());
        bytes[20..24].copy_from_slice(&height.to_be_bytes());
        (bytes[24], bytes[25]) = (depth, colour);
        let check = crc32(&bytes[12..29]);
        bytes[29..33].copy_from_slice(&check.to_be_bytes());
        bytes
    }

    /// The check a PNG's chunk ends with.
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = !0u32;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    /// A small file that declares a picture wider, or taller, than the
    /// most side is refused by its header, saying how large it says it is,
    /// and not a pixel of it is decoded; one at the most side goes on to
    /// its pixels, which this one has not got.
    #[test]
    fn a_picture_declared_wider_than_the_most_is_refused_by_its_header() {
        let wide = png_declaring(100_000, 1, 8, 6);
        let refused = decoded("Wide.png", &wide, |_| Ok(())).unwrap_err();
        assert_eq!(
            refused,
            Refused::TooWide { name: "Wide.png".into(), width: 100_000, height: 1 }
        );
        assert_eq!(
            refused.to_string(),
            "Wide.png is 100000 by 1 pixels, over the 8192 a side a picture may be"
        );
        let tall = png_declaring(1, MOST_PICTURE_SIDE + 1, 8, 6);
        assert!(matches!(decoded("Tall.png", &tall, |_| Ok(())), Err(Refused::TooWide { .. })));
        let edge = png_declaring(MOST_PICTURE_SIDE, 1, 8, 6);
        assert!(matches!(decoded("Edge.png", &edge, |_| Ok(())), Err(Refused::Undecoded { .. })));
    }

    /// A small file that declares a picture under the most side that would
    /// take more than the most bytes decoded, 8000 by 8000 at sixteen bits
    /// of four channels, 512,000,000 bytes (arithmetic), is refused by its
    /// header, and not a pixel of it is decoded.
    #[test]
    fn a_picture_declared_larger_decoded_than_the_most_is_refused_by_its_header() {
        let deep = png_declaring(8000, 8000, 16, 6);
        let refused = decoded("Deep.png", &deep, |_| Ok(())).unwrap_err();
        assert_eq!(
            refused,
            Refused::TooLargeDecoded { name: "Deep.png".into(), bytes: 512_000_000 }
        );
        assert_eq!(
            refused.to_string(),
            "Deep.png is 488.3 MB decoded, over the 256.0 MB a picture may be"
        );
    }

    /// A picture under both mosts is decoded and handed to its taker, and
    /// what the taker says against it is said under the file's name.
    #[test]
    fn a_picture_within_the_mosts_is_handed_to_its_taker() {
        let mut bytes = Vec::new();
        image::RgbaImage::new(3, 2)
            .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
            .expect("a test picture");
        let size = decoded("Small.png", &bytes, |picture| Ok((picture.width(), picture.height())));
        assert_eq!(size, Ok((3, 2)));
        let refused = decoded("Small.png", &bytes, |_| Err::<(), _>("too plain".to_string()));
        assert_eq!(refused.unwrap_err().to_string(), "Small.png: too plain");
    }

    /// A name with a line break, a tab and a turn of the direction of
    /// writing in it is shown without them; a long one is shown shortened
    /// in the middle, its start and its end kept.
    #[test]
    fn a_name_is_shown_clean_and_shortened_in_the_middle() {
        assert_eq!(shown("Moon\n.png"), "Moon.png");
        assert_eq!(shown("a\tb\u{202e}gnp.exe"), "abgnp.exe");
        let long = format!("{}middle{}.png", "s".repeat(40), "e".repeat(40));
        let said = shown(&long);
        assert_eq!(said.chars().count(), MOST_SHOWN);
        assert!(said.starts_with(&"s".repeat(30)) && said.ends_with("eeee.png"), "{said}");
        assert!(said.contains('…') && !said.contains("middle"), "{said}");
        let refused = Refused::Unread { name: "Moon\r\n.png".into(), why: "gone".into() };
        assert_eq!(refused.to_string(), "Moon.png: gone");
        // Every character of the categories, each between two letters.
        for c in unseen_by_category() {
            assert_eq!(shown(format!("a{c}b")), "ab", "U+{:04X}", u32::from(c));
        }
    }

    /// A path too long for a status line keeps its file's name whole and
    /// lets the start of its folders go; a name too long by itself is
    /// shortened as a name is, with no folder.
    #[test]
    fn a_path_shown_keeps_its_name_whole() {
        let path = |text: &str| shown_path(std::path::Path::new(text));
        let folders = "/home/someone/Documents/projects/2026/clients/sculpts/winter";
        assert_eq!(path("/home/u/moon.png"), "/home/u/moon.png");
        assert_eq!(
            path(&format!("{folders}/dragon_head_final_version_three.hani")),
            "…clients/sculpts/winter/dragon_head_final_version_three.hani"
        );
        assert_eq!(
            path(&format!("{folders}/moon\n.png")),
            format!("…{}/moon.png", &folders[folders.len() - 50..])
        );
        let long = "n".repeat(58);
        assert_eq!(path(&format!("{folders}/{long}")), format!("…/{long}"));
        let longer = "n".repeat(59);
        assert_eq!(path(&format!("{folders}/{longer}")), longer);
        let longest = format!("{}{}", "a".repeat(40), "z".repeat(40));
        assert_eq!(path(&format!("{folders}/{longest}")), shown(&longest));
    }

    /// The characters of the categories Cc, Cf, Zl and Zp, written out here
    /// from `DerivedGeneralCategory.txt` of Unicode 16.0 and not from the
    /// code's list, so that a character the code passes by is found.
    fn unseen_by_category() -> Vec<char> {
        let ranges: [(u32, u32); 24] = [
            (0x0, 0x1f),  // Cc
            (0x7f, 0x9f), // Cc
            (0xad, 0xad),
            (0x600, 0x605),
            (0x61c, 0x61c),
            (0x6dd, 0x6dd),
            (0x70f, 0x70f),
            (0x890, 0x891),
            (0x8e2, 0x8e2),
            (0x180e, 0x180e),
            (0x200b, 0x200f),
            (0x2028, 0x2028), // Zl
            (0x2029, 0x2029), // Zp
            (0x202a, 0x202e),
            (0x2060, 0x2064),
            (0x2066, 0x206f),
            (0xfeff, 0xfeff),
            (0xfff9, 0xfffb),
            (0x110bd, 0x110bd),
            (0x110cd, 0x110cd),
            (0x13430, 0x1343f),
            (0x1bca0, 0x1bca3),
            (0x1d173, 0x1d17a),
            (0xe0001, 0xe0001),
        ];
        let tags = (0xe0020..=0xe007f).filter_map(char::from_u32);
        ranges
            .iter()
            .flat_map(|&(from, to)| (from..=to).filter_map(char::from_u32))
            .chain(tags)
            .collect()
    }

    /// Any character, the unseen often, but not one that parts a path.
    fn any_but_a_separator() -> impl proptest::strategy::Strategy<Value = char> {
        use proptest::strategy::Strategy;
        proptest::prop_oneof![
            proptest::prelude::any::<char>(),
            proptest::sample::select(unseen_by_category()),
        ]
        .prop_filter("a separator", |&c| !std::path::is_separator(c))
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
            let answer = read_capped("Moon.png", said, source, most, "a picture");
            proptest::prop_assert!(read.get() <= most + 1, "read {} of {length}", read.get());
            if said <= most && length <= most {
                let picked = answer.expect("a picture under the most");
                proptest::prop_assert_eq!(picked.bytes.len() as u64, length);
                proptest::prop_assert_eq!(picked.name, "Moon.png");
            } else {
                let refused = matches!(answer, Err(Refused::TooLarge { .. }));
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

        /// Whatever a file is called, the name a status line shows of it
        /// has none of the characters not for showing and is no longer
        /// than the most; a name that had none and was no longer is shown
        /// as it is, and a longer one keeps its first and last characters.
        #[test]
        fn a_name_shown_is_clean_and_never_too_long(
            chars in proptest::collection::vec(
                proptest::prop_oneof![
                    proptest::prelude::any::<char>(),
                    proptest::sample::select(unseen_by_category()),
                ],
                0..200,
            ),
        ) {
            let unseen = unseen_by_category();
            let unshowable = |c: char| unseen.contains(&c);
            let name: String = chars.iter().collect();
            let said = shown(&name);
            proptest::prop_assert!(said.chars().count() <= MOST_SHOWN, "{said:?}");
            proptest::prop_assert!(!said.chars().any(unshowable), "{said:?}");
            let breaks = ['\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'];
            proptest::prop_assert!(!said.contains(breaks), "{said:?}");
            let clean: String = name.chars().filter(|&c| !unshowable(c)).collect();
            if clean.chars().count() <= MOST_SHOWN {
                proptest::prop_assert_eq!(said, clean);
            } else {
                proptest::prop_assert_eq!(said.chars().next(), clean.chars().next());
                proptest::prop_assert_eq!(said.chars().last(), clean.chars().last());
            }
        }

        /// For any folders and any file's name that fits, with room for an
        /// ellipsis and a separator, the path a status line shows ends with
        /// the whole name, cleaned, is no longer than the most, and has
        /// none of the characters not for showing.
        #[test]
        fn a_path_shown_ends_with_its_whole_name(
            folders in proptest::collection::vec(
                proptest::collection::vec(any_but_a_separator(), 1..30), 0..12,
            ),
            name in proptest::collection::vec(any_but_a_separator(), 1..80),
        ) {
            let unseen = unseen_by_category();
            let unshowable = |c: char| unseen.contains(&c);
            let name: String = name.into_iter().collect();
            let clean: String = name.chars().filter(|&c| !unshowable(c)).collect();
            proptest::prop_assume!(clean.chars().count() + 2 <= MOST_SHOWN);
            let mut path = std::path::PathBuf::from("/");
            for folder in &folders {
                path.push(folder.iter().collect::<String>());
            }
            path.push(&name);
            proptest::prop_assume!(path.file_name() == Some(std::ffi::OsStr::new(&name)));
            let said = shown_path(&path);
            proptest::prop_assert!(said.ends_with(&clean), "{said:?} {clean:?}");
            proptest::prop_assert!(said.chars().count() <= MOST_SHOWN, "{said:?}");
            proptest::prop_assert!(!said.chars().any(unshowable), "{said:?}");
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
