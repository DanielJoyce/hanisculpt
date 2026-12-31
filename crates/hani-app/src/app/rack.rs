// SPDX-License-Identifier: AGPL-3.0-only

//! Racks: sets of paints the user keeps, one of them in hand. Stage 2 of
//! `docs/PAINT-RACK.md`, sections 2 and 3; the index they are filled from
//! is [`crate::paint_index`].
//!
//! The rack in hand fills Paint's library, comes up at the pointer on P,
//! and its first eight are on the keys 1 to 8 while painting in colour.
//! Choosing a paint takes its colour into the brush, and its kind suits
//! the active layer: a wash, a stain or a contrast wants a layer of that
//! blend, so an empty active layer takes the blend and one with paint on
//! it gets a new layer over it, named for the paint. See `app/layers.rs`.
//!
//! Each rack is a file, `racks/<name>.rack` in the data directory, one
//! `paint = kind<TAB>hex<TAB>brand<TAB>name` a line, so that a rack can be
//! handed to someone; a metallic that is chrome has `<TAB>chrome` after its
//! name (added on 2026-11-27, after the name so that a copy from before
//! reads the line as the metallic it otherwise is). A varnish is the kind
//! `varnish` with its finish after its name, `<TAB>gloss`, `<TAB>satin` or
//! `<TAB>matte` (issue 240, 2026-11-29); a copy from before does not know
//! the kind and leaves the line out. Which rack is in hand is a setting,
//! `rack.conf`.
//!
//! A change writes what it changed and nothing else (issue 423): the rack
//! changed to its own file, through a file beside it
//! (`files::write_replacing`); a rack renamed to its new file before its
//! old one is taken away; a rack deleted takes its own file and no other.
//! A rack file that does not read is left as it is and said once, and a
//! file another window puts in the folder is never touched. Two names that
//! come to one file name, `a/b` and `a_b`, or `Inks` and `inks` on macOS
//! and Windows, are two files, the second with a number after it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use iced::widget::{button, column, container, image, pick_list, row, text, text_input};
use iced::{Alignment, Element, Length};

use super::Hani;
use super::status::Status;
use crate::app::{DesignerMessage, PaintMode, PaintTouch};
use crate::icon;
use crate::message::Message;
use crate::paint_index::{self, Filter, Kind};
use crate::theme;
use hani_core::paint::Finish;

/// The directory of racks in the data directory.
const DIRECTORY: &str = "racks";
/// The setting that says which rack is in hand.
const IN_HAND: &str = "rack.conf";
/// How many results a search shows.
const RESULTS: usize = 40;
/// Swatches a line, on the panel and at the pointer.
const A_ROW: usize = 8;
/// How big a paint's picture is on the rack, in pixels.
const PICTURE: usize = 22;

/// One paint on a rack: from the index, or a colour of the user's own,
/// whose brand is empty.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RackPaint {
    pub name: String,
    pub brand: String,
    pub rgb: [u8; 3],
    pub kind: Kind,
    /// A metallic that is chrome, nearly a mirror, and not a miniature
    /// paint's flake metal. Means nothing for any other kind. Set in the
    /// paint designer.
    pub chrome: bool,
    /// The finish a varnish lays. Means nothing for any other kind, and is
    /// [`Finish::Matte`] there. Set in the paint designer, or by the index.
    pub finish: Finish,
}

impl RackPaint {
    /// The paint at `at` of the index.
    fn of(at: usize) -> Option<Self> {
        paint_index::index().get(at).map(Self::of_the_index)
    }

    fn of_the_index(paint: &paint_index::IndexPaint) -> Self {
        Self {
            name: paint.name.to_string(),
            brand: paint.brand.to_string(),
            rgb: paint.rgb,
            kind: paint.kind,
            chrome: false,
            finish: if paint.kind == Kind::Varnish { paint.finish() } else { Finish::Matte },
        }
    }

    /// Whether it is laid as chrome: a metallic with its box ticked.
    pub(super) fn is_chrome(&self) -> bool {
        self.kind == Kind::Metallic && self.chrome
    }

    /// The finish it lays, a varnish's; matte for any other kind, where it
    /// means nothing.
    pub(super) fn varnish(&self) -> Finish {
        if self.kind == Kind::Varnish { self.finish } else { Finish::Matte }
    }

    /// What it is called on a tooltip: its name, its brand and its kind,
    /// with a varnish's finish.
    fn title(&self) -> String {
        let kind = match self.kind {
            Kind::Varnish => format!("{} {}", self.finish.label(), self.kind.label()),
            kind => kind.label().to_string(),
        };
        if self.brand.is_empty() {
            format!("{} ({kind})", self.name)
        } else {
            format!("{}, {} ({kind})", self.name, self.brand.replace('_', " "))
        }
    }
}

/// A set of paints with a name.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Rack {
    pub name: String,
    pub paints: Vec<RackPaint>,
    /// The file in the racks' folder this session read it from or wrote it
    /// to; `None` for one not written yet. The one file written for it,
    /// and the one taken away with it (issue 423).
    pub file: Option<String>,
    /// What is still to be written of it: a write that failed, until one
    /// does not.
    owes: Option<Owes>,
}

impl Rack {
    /// The rack as its file holds it.
    pub(crate) fn to_text(&self) -> String {
        let mut text = String::from("# A rack of paints: kind, colour, brand, name.\n");
        text.push_str(&format!("name = {}\n", self.name));
        for paint in &self.paints {
            text.push_str(&format!(
                "paint = {}\t{:02X}{:02X}{:02X}\t{}\t{}{}\n",
                paint.kind.code(),
                paint.rgb[0],
                paint.rgb[1],
                paint.rgb[2],
                paint.brand,
                paint.name,
                match paint.kind {
                    _ if paint.is_chrome() => "\tchrome".to_string(),
                    Kind::Varnish => format!("\t{}", paint.finish.label().to_lowercase()),
                    _ => String::new(),
                },
            ));
        }
        text
    }

    /// A rack from what its file holds. A paint line it cannot read is
    /// left out; a file with no name is no rack.
    pub(crate) fn from_text(text: &str) -> Option<Self> {
        let mut rack = Rack::default();
        for (key, value) in crate::paths::entries(text) {
            match key {
                "name" => rack.name = value.to_string(),
                "paint" => {
                    let mut fields = value.split('\t');
                    let (Some(kind), Some(rgb), Some(brand), Some(name)) =
                        (fields.next(), fields.next(), fields.next(), fields.next())
                    else {
                        continue;
                    };
                    let (Some(kind), Some(rgb)) = (Kind::from_code(kind), paint_index::hex(rgb))
                    else {
                        continue;
                    };
                    let name = name.trim();
                    if name.is_empty() {
                        continue;
                    }
                    let after: Vec<&str> = fields.map(str::trim).collect();
                    let chrome = after.contains(&"chrome");
                    let finish = after
                        .iter()
                        .find_map(|word| {
                            [Finish::Matte, Finish::Satin, Finish::Gloss]
                                .into_iter()
                                .find(|finish| finish.label().eq_ignore_ascii_case(word))
                        })
                        .unwrap_or_else(|| paint_index::varnish_finish(name));
                    let paint = RackPaint {
                        name: name.to_string(),
                        brand: brand.trim().to_string(),
                        rgb,
                        kind,
                        chrome: chrome && kind == Kind::Metallic,
                        finish: if kind == Kind::Varnish { finish } else { Finish::Matte },
                    };
                    rack.paints.push(paint);
                }
                _ => {}
            }
        }
        (!rack.name.is_empty()).then_some(rack)
    }

    /// The rack a first run starts with: a dozen of Citadel's, a wash and
    /// a contrast among them.
    fn starter() -> Self {
        const PAINTS: [(&str, &str); 12] = [
            ("Base", "Abaddon Black"),
            ("Layer", "White Scar"),
            ("Base", "Mephiston Red"),
            ("Base", "Macragge Blue"),
            ("Base", "Averland Sunset"),
            ("Base", "Caliban Green"),
            ("Base", "Mournfang Brown"),
            ("Base", "Rakarth Flesh"),
            ("Base", "Leadbelcher"),
            ("Base", "Retributor Armour"),
            ("Shade", "Nuln Oil"),
            ("Contrast", "Blood Angels Red"),
        ];
        let citadel = paint_index::of_brand("Citadel_Colour");
        let paints = PAINTS
            .iter()
            .filter_map(|(line, name)| {
                citadel.iter().find(|paint| paint.line == *line && paint.name == *name)
            })
            .map(RackPaint::of_the_index)
            .collect();
        Rack { name: "Starter".to_string(), paints, file: None, owes: None }
    }
}

/// The racks, and the rack panel's own state.
#[derive(Debug)]
pub(crate) struct RackState {
    pub racks: Vec<Rack>,
    pub in_hand: usize,
    /// Which paint of the rack in hand was chosen last.
    pub chosen: Option<usize>,
    /// Whether the index search is open.
    pub searching: bool,
    pub query: String,
    /// What is typed in the rack in hand's name field that is not its name:
    /// a blank, or the name of another rack. `None` while the field shows
    /// the rack's name.
    typed: Option<String>,
    pub by: SearchBy,
    pub kind: Option<Kind>,
    pub brand: Option<&'static str>,
    /// The folder the rack files are in. `None` where there is none, as in
    /// a browser: nothing is kept.
    folder: Option<PathBuf>,
    /// The setting of which rack is in hand, [`IN_HAND`].
    in_hand_file: Option<PathBuf>,
    /// The files of racks no longer there, that are to be taken away.
    to_go: Vec<String>,
    /// Whether which rack is in hand is still to be written.
    owes_in_hand: bool,
    /// What the status line was given when the racks were last not saved,
    /// until they are.
    unkept: Option<Status>,
}

/// What a rack's file is still to be given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Owes {
    Contents,
    /// Its contents, at the file its new name gives.
    Name,
}

impl Default for RackState {
    /// The starter alone, kept nowhere. [`RackState::kept`] reads the
    /// racks of a folder.
    fn default() -> Self {
        Self::with(Vec::new())
    }
}

/// What reading the racks' folder found.
#[derive(Debug, Default)]
struct Read {
    racks: Vec<Rack>,
    /// The rack files that did not read as a rack, by name: left as they
    /// are, never written and never taken away.
    unread: Vec<String>,
}

/// What a change to the racks writes: what it changed, and nothing else
/// (issue 423).
#[derive(Debug, Clone, PartialEq)]
enum Keep {
    Nothing,
    /// Which rack is in hand.
    InHand,
    /// The rack in hand's file.
    Rack,
    /// The rack in hand's file, and that it is in hand: a rack made.
    Made,
    /// The rack in hand, renamed: its new file, then its old one taken
    /// away, and that it is in hand.
    Renamed,
    /// A rack deleted, by its file, and which rack is in hand after it.
    Deleted(Option<String>),
}

impl RackState {
    /// These racks, or the starter if there are none.
    fn with(mut racks: Vec<Rack>) -> Self {
        if racks.is_empty() {
            racks.push(Rack::starter());
        }
        Self {
            racks,
            in_hand: 0,
            chosen: None,
            searching: false,
            query: String::new(),
            typed: None,
            by: SearchBy::Name,
            kind: None,
            brand: None,
            folder: None,
            in_hand_file: None,
            to_go: Vec::new(),
            owes_in_hand: false,
            unkept: None,
        }
    }

    /// The racks kept in `places`, and the one in hand as its setting
    /// says; with a status line when a rack file there did not read.
    pub(crate) fn kept(places: &crate::paths::Places) -> (Self, Option<String>) {
        let folder = places.data_file(DIRECTORY);
        let read = folder.as_deref().map(read_folder).unwrap_or_default();
        let mut state = Self::with(read.racks);
        state.folder = folder;
        state.in_hand_file = places.config_file(IN_HAND);
        let wanted = state
            .in_hand_file
            .as_ref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| {
                crate::paths::entries(&text)
                    .find(|(key, _)| *key == "in_hand")
                    .map(|(_, value)| value.to_string())
            });
        if let Some(at) =
            wanted.and_then(|name| state.racks.iter().position(|rack| rack.name == name))
        {
            state.in_hand = at;
        }
        let said = match read.unread.as_slice() {
            [] => None,
            [one] => Some(format!("the rack file {one} could not be read")),
            many => Some(format!("{} rack files could not be read", many.len())),
        };
        (state, said)
    }

    /// What the name field shows: what was typed, until it is a name the
    /// rack can have, and the rack's name after.
    pub(crate) fn name_field(&self) -> &str {
        self.typed.as_deref().unwrap_or(&self.rack().name)
    }

    pub(crate) fn rack(&self) -> &Rack {
        &self.racks[self.in_hand.min(self.racks.len() - 1)]
    }

    fn rack_mut(&mut self) -> &mut Rack {
        let at = self.in_hand.min(self.racks.len() - 1);
        &mut self.racks[at]
    }

    /// Put a paint on the rack in hand, in place of the one at `instead`
    /// or at the end, and keep the rack. Where it went, and whether the
    /// rack was kept.
    pub(super) fn keep_paint(
        &mut self,
        instead: Option<usize>,
        paint: RackPaint,
    ) -> (usize, Result<(), String>) {
        let paints = &mut self.rack_mut().paints;
        let at = match instead {
            Some(at) if at < paints.len() => {
                paints[at] = paint;
                at
            }
            _ => {
                paints.push(paint);
                paints.len() - 1
            }
        };
        self.chosen = Some(at);
        (at, self.keep(Keep::Rack))
    }

    /// The files in the folder now, their names in lower case: what
    /// another window, or the user's own hand, has put there since this
    /// one read it is taken. In lower case because the file systems of
    /// macOS and Windows take `Inks.rack` and `inks.rack` for one file.
    fn on_disk(&self) -> HashSet<String> {
        let Some(entries) = self.folder.as_ref().and_then(|folder| std::fs::read_dir(folder).ok())
        else {
            return HashSet::new();
        };
        entries
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .map(|name| name.to_lowercase())
            .collect()
    }

    /// A name no rack has, and whose file is not in the folder, from
    /// `wanted`.
    fn free_name(&self, wanted: &str) -> String {
        let disk = self.on_disk();
        let taken = |name: &str| {
            self.racks.iter().any(|rack| rack.name == name)
                || disk.contains(&format!("{}.rack", stem(name)).to_lowercase())
        };
        if !taken(wanted) {
            return wanted.to_string();
        }
        (2..).map(|n| format!("{wanted} {n}")).find(|name| !taken(name)).expect("a free name")
    }

    /// The file a rack called `name` is written to: its name as a file
    /// name, or with a number after it where that file is another rack's
    /// or is in the folder already, so that two names that come to one
    /// file name ("a/b" and "a_b") are two files. `own`, the file the rack
    /// has now, is its own to keep.
    fn free_file(&self, name: &str, own: Option<&str>) -> String {
        let disk = self.on_disk();
        let others: HashSet<String> = self
            .racks
            .iter()
            .filter_map(|rack| rack.file.as_deref())
            .filter(|file| Some(*file) != own)
            .map(str::to_lowercase)
            .collect();
        let stem = stem(name);
        (1..)
            .map(|n| if n == 1 { format!("{stem}.rack") } else { format!("{stem} {n}.rack") })
            .find_map(|file| {
                let lower = file.to_lowercase();
                match own {
                    Some(own) if own.to_lowercase() == lower => Some(own.to_string()),
                    _ if disk.contains(&lower) || others.contains(&lower) => None,
                    _ => Some(file),
                }
            })
            .expect("a free file name")
    }

    /// Write what a change changed, and what an earlier one could not
    /// write: a rack whose write failed is written with the next that is
    /// not, so that nothing said not to be saved is forgotten.
    fn keep(&mut self, keep: Keep) -> Result<(), String> {
        let at = self.in_hand.min(self.racks.len() - 1);
        let of_the_hand = !matches!(keep, Keep::Rack);
        let owes = match keep {
            Keep::Nothing => return Ok(()),
            Keep::InHand => None,
            Keep::Rack | Keep::Made => Some(Owes::Contents),
            Keep::Renamed => Some(Owes::Name),
            Keep::Deleted(file) => {
                self.to_go.extend(file);
                // The empty rack that takes the last one's place.
                self.racks[at].file.is_none().then_some(Owes::Contents)
            }
        };
        self.racks[at].owes = self.racks[at].owes.max(owes);
        self.owes_in_hand |= of_the_hand;
        self.write_what_is_owed()
    }

    /// Write what an earlier write could not, if anything is owed: at a
    /// close, which nothing comes after. Where racks are kept nowhere,
    /// nothing is owed.
    pub(super) fn write_if_owed(&mut self) -> Option<Result<(), String>> {
        let owed = self.owes_in_hand
            || !self.to_go.is_empty()
            || self.racks.iter().any(|rack| rack.owes.is_some());
        (owed && self.folder.is_some()).then(|| self.write_what_is_owed())
    }

    /// Write every rack that owes a write, take away every file that is to
    /// go, and keep which rack is in hand, as far as each is owed. One that
    /// fails does not keep the others from it, and is owed still; the first
    /// to fail is why.
    fn write_what_is_owed(&mut self) -> Result<(), String> {
        let folder = self.folder.clone().ok_or("no data directory")?;
        let mut kept = self.take_away_what_is_to_go(&folder);
        for at in 0..self.racks.len() {
            let written = match self.racks[at].owes {
                None => continue,
                Some(Owes::Contents) => self.write(at),
                Some(Owes::Name) => self.write_renamed(at),
            };
            if written.is_ok() {
                self.racks[at].owes = None;
            }
            kept = kept.and(written);
        }
        kept = kept.and(self.take_away_what_is_to_go(&folder));
        if self.owes_in_hand {
            let written = self.write_in_hand();
            self.owes_in_hand = written.is_err();
            kept = kept.and(written);
        }
        kept
    }

    /// Take away the files of the racks deleted, and those racks renamed
    /// had before.
    fn take_away_what_is_to_go(&mut self, folder: &Path) -> Result<(), String> {
        let mut gone = Ok(());
        self.to_go.retain(|file| {
            let taken = take_away(folder, file);
            let stays = taken.is_err();
            gone = std::mem::replace(&mut gone, Ok(())).and(taken);
            stays
        });
        gone
    }

    /// Write the rack at `at` to its file, or to a file of its own if it
    /// has none yet.
    fn write(&mut self, at: usize) -> Result<(), String> {
        let folder = self.folder.clone().ok_or("no data directory")?;
        // A file with no name in it does not read back as a rack.
        if self.racks[at].name.trim().is_empty() {
            return Err("the rack has no name".to_string());
        }
        let file = match &self.racks[at].file {
            Some(file) => file.clone(),
            None => self.free_file(&self.racks[at].name, None),
        };
        crate::files::write_replacing(&folder.join(&file), self.racks[at].to_text().as_bytes())?;
        self.racks[at].file = Some(file);
        Ok(())
    }

    /// Write the rack at `at`, renamed, to the file its new name gives; its
    /// old file is to go only after that: an interruption between the two
    /// leaves both, whole.
    fn write_renamed(&mut self, at: usize) -> Result<(), String> {
        let folder = self.folder.clone().ok_or("no data directory")?;
        let old = self.racks[at].file.clone();
        let file = self.free_file(&self.racks[at].name, old.as_deref());
        crate::files::write_replacing(&folder.join(&file), self.racks[at].to_text().as_bytes())?;
        self.racks[at].file = Some(file.clone());
        self.to_go.extend(old.filter(|old| *old != file));
        Ok(())
    }

    /// Keep which rack is in hand.
    fn write_in_hand(&self) -> Result<(), String> {
        let path = self.in_hand_file.as_ref().ok_or("no settings directory")?;
        crate::files::write_replacing(path, format!("in_hand = {}\n", self.rack().name).as_bytes())
    }
}

/// A rack's name as a file name's stem: what a file system will not take
/// turned to `_`.
fn stem(name: &str) -> String {
    let stem: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' })
        .collect();
    stem.trim().to_string()
}

/// Whether a file of the racks' folder, by its name, is a rack file. One
/// half written (`files::write_replacing`) is not.
fn is_rack_file(name: &str) -> bool {
    name.ends_with(".rack") && !name.starts_with('.')
}

/// Every rack in `directory`, sorted by name, each with its file; and the
/// rack files that are not a rack. A name two files give is the second's
/// under a free name, as it is shown, with its own file still.
fn read_folder(directory: &Path) -> Read {
    let mut read = Read::default();
    let Ok(entries) = std::fs::read_dir(directory) else {
        return read;
    };
    let mut files: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| is_rack_file(name))
        .collect();
    files.sort();
    for file in files {
        let text = std::fs::read_to_string(directory.join(&file)).ok();
        match text.as_deref().and_then(Rack::from_text) {
            Some(rack) => read.racks.push(Rack { file: Some(file), ..rack }),
            None => read.unread.push(file),
        }
    }
    // Of two of one name, the one whose file its name gives keeps it.
    read.racks.sort_by_key(|rack| {
        let own = rack.file.as_deref() == Some(format!("{}.rack", stem(&rack.name)).as_str());
        (rack.name.to_lowercase(), !own)
    });
    for at in 1..read.racks.len() {
        let name = read.racks[at].name.clone();
        if read.racks[..at].iter().any(|rack| rack.name == name) {
            let free = (2..)
                .map(|n| format!("{name} {n}"))
                .find(|free| read.racks.iter().all(|rack| &rack.name != free))
                .expect("a free name");
            read.racks[at].name = free;
        }
    }
    read
}

/// Take a file of the racks' folder away. One gone already is gone.
fn take_away(folder: &Path, file: &str) -> Result<(), String> {
    match std::fs::remove_file(folder.join(file)) {
        Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(format!("{file}: {why}")),
        _ => Ok(()),
    }
}

/// A rack in the list to swap from: its place and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RackChoice(usize, String);

impl std::fmt::Display for RackChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

/// A kind to narrow a search to, or any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KindChoice(Option<Kind>);

impl std::fmt::Display for KindChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.map_or("Any kind", Kind::label))
    }
}

/// A brand to narrow a search to, or any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BrandChoice(Option<&'static str>);

impl std::fmt::Display for BrandChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            Some(brand) => f.write_str(&brand.replace('_', " ")),
            None => f.write_str("Any brand"),
        }
    }
}

fn swatch(rgb: [u8; 3]) -> iced::Color {
    iced::Color::from_rgb8(rgb[0], rgb[1], rgb[2])
}

/// How the paint index is being searched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchBy {
    /// By the words of a name, a brand, a line or a code.
    #[default]
    Name,
    /// By the paints nearest the colour in hand.
    Colour,
}

/// A change to the racks of paints, or to the search that fills them. A
/// paint is named by its place on the rack in hand, or in the index.
#[derive(Debug, Clone, PartialEq)]
pub enum RackMessage {
    /// Take this rack in hand.
    Chosen(usize),
    New,
    Duplicated,
    Deleted,
    Renamed(String),
    /// Take this paint of the rack into the brush.
    Picked(usize),
    Raised(usize),
    Lowered(usize),
    Removed(usize),
    /// Open the index search, or shut it.
    Searching,
    Query(String),
    By(SearchBy),
    KindFilter(Option<crate::paint_index::Kind>),
    BrandFilter(Option<&'static str>),
    /// Take a paint of the index into the brush, without putting it on
    /// the rack.
    Tried(usize),
    /// Put a paint of the index on the rack.
    Added(usize),
}

impl Hani {
    pub(super) fn rack_changed(&mut self, message: RackMessage) {
        let state = &mut self.painting.rack;
        let keep = match message {
            RackMessage::Chosen(at) => {
                if at >= state.racks.len() {
                    return;
                }
                state.in_hand = at;
                state.chosen = None;
                state.typed = None;
                Keep::InHand
            }
            RackMessage::New => {
                let name = state.free_name("Rack");
                state.racks.push(Rack {
                    name: name.clone(),
                    paints: Vec::new(),
                    file: None,
                    owes: None,
                });
                state.in_hand = state.racks.len() - 1;
                state.chosen = None;
                state.searching = true;
                state.typed = None;
                self.status = Status::told(format!("made the rack {name}"));
                Keep::Made
            }
            RackMessage::Duplicated => {
                let mut copy = state.rack().clone();
                copy.name = state.free_name(&format!("{} copy", copy.name));
                copy.file = None;
                copy.owes = None;
                state.racks.push(copy);
                state.in_hand = state.racks.len() - 1;
                state.typed = None;
                Keep::Made
            }
            RackMessage::Deleted => {
                let gone = state.racks.remove(state.in_hand.min(state.racks.len() - 1));
                if state.racks.is_empty() {
                    state.racks.push(Rack {
                        name: "Rack".to_string(),
                        paints: Vec::new(),
                        file: None,
                        owes: None,
                    });
                }
                state.in_hand = state.in_hand.min(state.racks.len() - 1);
                state.chosen = None;
                state.typed = None;
                self.status = Status::told(format!("deleted the rack {}", gone.name));
                Keep::Deleted(gone.file)
            }
            RackMessage::Renamed(name) => {
                // The rack takes what is typed once it is a name, and not
                // one another rack has; until then the field shows it and
                // the rack is as it was, in memory as on disk.
                let taken = state
                    .racks
                    .iter()
                    .enumerate()
                    .any(|(at, rack)| at != state.in_hand && rack.name == name);
                if taken {
                    self.status = Status::refused(format!("another rack is called {name}"));
                }
                if taken || name.trim().is_empty() {
                    state.typed = Some(name);
                    Keep::Nothing
                } else {
                    state.typed = None;
                    state.rack_mut().name = name;
                    Keep::Renamed
                }
            }
            RackMessage::Picked(at) => {
                let Some(paint) = state.rack().paints.get(at).cloned() else {
                    return;
                };
                if self.take_up_paint(&paint) {
                    self.painting.rack.chosen = Some(at);
                }
                Keep::Nothing
            }
            RackMessage::Raised(at) => {
                let paints = &mut state.rack_mut().paints;
                if at == 0 || at >= paints.len() {
                    return;
                }
                paints.swap(at, at - 1);
                state.chosen = Some(at - 1);
                Keep::Rack
            }
            RackMessage::Lowered(at) => {
                let paints = &mut state.rack_mut().paints;
                if at + 1 >= paints.len() {
                    return;
                }
                paints.swap(at, at + 1);
                state.chosen = Some(at + 1);
                Keep::Rack
            }
            RackMessage::Removed(at) => {
                let paints = &mut state.rack_mut().paints;
                if at >= paints.len() {
                    return;
                }
                let gone = paints.remove(at);
                state.chosen = None;
                self.status = Status::told(format!("took {} off the rack", gone.name));
                Keep::Rack
            }
            RackMessage::Searching => {
                state.searching = !state.searching;
                Keep::Nothing
            }
            RackMessage::Query(query) => {
                state.query = query;
                Keep::Nothing
            }
            RackMessage::By(by) => {
                state.by = by;
                Keep::Nothing
            }
            RackMessage::KindFilter(kind) => {
                state.kind = kind;
                Keep::Nothing
            }
            RackMessage::BrandFilter(brand) => {
                state.brand = brand;
                Keep::Nothing
            }
            RackMessage::Tried(at) => {
                let Some(paint) = RackPaint::of(at) else { return };
                if self.take_up_paint(&paint) {
                    self.painting.rack.chosen = None;
                }
                Keep::Nothing
            }
            RackMessage::Added(at) => {
                let Some(paint) = RackPaint::of(at) else { return };
                let rack = state.rack_mut();
                if rack.paints.contains(&paint) {
                    self.status = Status::told(format!("{} is on the rack already", paint.name));
                    return;
                }
                self.status = Status::told(format!("put {} on the rack", paint.name));
                rack.paints.push(paint);
                Keep::Rack
            }
        };
        if keep != Keep::Nothing {
            let kept = self.painting.rack.keep(keep);
            self.say_whether_the_racks_are_kept(kept);
        }
    }

    /// Say that the racks were not saved, or take those words away once
    /// they are, if the status line still has them.
    pub(super) fn say_whether_the_racks_are_kept(&mut self, kept: Result<(), String>) {
        let said = self.painting.rack.unkept.take();
        match kept {
            Err(why) => {
                self.status = Status::refused(crate::files::not_kept("the racks", why));
                self.painting.rack.unkept = Some(self.status.clone());
            }
            Ok(()) if said.is_some_and(|said| said.is(&self.status)) => {
                self.status = Status::default();
            }
            Ok(()) => {}
        }
    }

    /// Take a paint into the brush: its colour, the way its kind is put
    /// on, and its kind's blend on the active layer. Puts the palette at
    /// the pointer away. Whether it was taken up: where the layer it wants is
    /// refused, the brush keeps the paint it had, and the status line says why
    /// (issue 607).
    fn take_up_paint(&mut self, paint: &RackPaint) -> bool {
        if paint.kind == Kind::Varnish {
            return self.take_up_varnish(paint);
        }
        let was = self.on_the_brush();
        self.painting.colour = paint.rgb;
        self.painting.varnish = false;
        self.close_palette();
        self.status = Status::told(format!("paint: {}", paint.name));
        // The way this kind of paint is put on, already chosen: a wash as a
        // wash, a contrast as a contrast, an air paint by the airbrush. Any
        // other touch is the user's to choose after, and its layer follows
        // it (`app/layers.rs`): a contrast drybrushed is a contrast layer
        // set by hand in the layers block. A plain paint keeps the touch in
        // hand, unless that touch was a wash's or a contrast's, or Smooth,
        // which lays none. In the
        // Decal touch a paint is taken up to give a slot of the picture
        // (`app/decal_slots.rs`): the touch stays, and the layer, which the
        // dab chooses for itself.
        let decal = self.catch.kind == PaintTouch::Decal;
        match paint.kind.touch() {
            _ if decal => {}
            Some(touch) => self.catch.kind = touch,
            None if self.catch.kind.gives_way_to_a_paint() => {
                self.catch.kind = PaintTouch::Loaded;
            }
            None => {}
        }
        // A stain glazes; any other paint, taken up while glazing, covers.
        self.painting.mode = match (paint.kind.blend(), self.painting.mode) {
            (hani_core::paint::layers::Blend::Glaze, _) => PaintMode::Glaze,
            (_, PaintMode::Erase) => PaintMode::Erase,
            _ => PaintMode::Paint,
        };
        let metal = match (paint.kind == Kind::Metallic, paint.is_chrome()) {
            (false, _) => super::layers::Metal::No,
            (true, false) => super::layers::Metal::Flakes,
            (true, true) => super::layers::Metal::Chrome,
        };
        self.painting.metal = metal;
        if !decal && self.suit_the_layer_to_the_brush(Some(&paint.name), Some(metal)) {
            self.put_back_on_the_brush(was);
            return false;
        }
        true
    }

    /// Take a varnish into the brush (issue 240): no colour, so the colour
    /// in hand stays as it was; its finish is what a stroke on a Varnish
    /// layer lays ([`Hani::pigment`]), the finish COATS' Varnish shows and
    /// coats with; and the active layer is suited to it, a Varnish layer
    /// ("Varnish") over one that has paint. Erasing, no layer changes, as
    /// for any paint taken up. The touch in hand stays, but
    /// for a wash's or a contrast's, which want layers of their own, and
    /// Smooth, which lays nothing: a
    /// varnish is brushed, sponged, sprayed or poured on as paint is. Until
    /// then a varnish from the rack was its index colour, white or grey,
    /// on a Normal layer. In the Decal touch a varnish gives a slot no
    /// colour, and is not taken up. Whether it was, as for a paint.
    fn take_up_varnish(&mut self, paint: &RackPaint) -> bool {
        if self.catch.kind == PaintTouch::Decal {
            self.status = Status::refused(format!("{} has no colour to give a decal", paint.name));
            return false;
        }
        let was = self.on_the_brush();
        self.close_palette();
        self.painting.coats.varnish = paint.varnish();
        self.painting.metal = super::layers::Metal::No;
        self.painting.varnish = true;
        if self.catch.kind.gives_way_to_a_paint() {
            self.catch.kind = PaintTouch::Loaded;
        }
        // Said first, so that what the layer did is said over it.
        self.status = Status::told(format!("varnish: {}, {}", paint.name, paint.varnish().label()));
        // Erasing, a paint taken up changes no layer, and the eraser goes on
        // taking paint off the layer it was on; so does a varnish, which is
        // in hand when Paint is chosen (`PaintingState::varnish`).
        if self.painting.mode == PaintMode::Erase {
            return true;
        }
        self.painting.mode = PaintMode::Paint;
        if self.suit_the_layer_for_a_varnish() {
            self.put_back_on_the_brush(was);
            return false;
        }
        true
    }

    /// The key from 1 to 8 in Paint, painting in colour: the rack's paint
    /// in that place.
    pub(super) fn rack_key(&mut self, key: usize) {
        if key < self.painting.rack.rack().paints.len() {
            self.rack_changed(RackMessage::Picked(key));
        }
    }

    /// The rack in hand's swatches, `across` a line, the chosen one lit.
    pub(super) fn rack_swatches(&self, across: usize) -> Element<'_, Message> {
        let state = &self.painting.rack;
        let paints = &state.rack().paints;
        let mut grid = column![].spacing(theme::S1);
        for (line_at, line) in paints.chunks(across).enumerate() {
            let mut swatches = row![].spacing(theme::S1);
            for (offset, paint) in line.iter().enumerate() {
                let at = line_at * across + offset;
                let lit = state.chosen == Some(at);
                let title = match at {
                    0..8 => format!("{}  {}", at + 1, paint.title()),
                    _ => paint.title(),
                };
                // Made at the pixels the interface has: iced stretches a
                // texture and does not make it again at another size.
                let pixels = self.picture_pixels(PICTURE);
                swatches = swatches.push(
                    crate::ui::picture_button(
                        self.pictures.paints.of_paint(
                            paint.rgb,
                            paint.kind,
                            paint.is_chrome(),
                            paint.varnish(),
                            pixels,
                            self.painting.pooling,
                        ),
                        PICTURE as f32,
                        PICTURE as f32,
                        title,
                    )
                    .lit(lit)
                    .on_press(Message::Rack(RackMessage::Picked(at))),
                );
            }
            grid = grid.push(swatches);
        }
        if paints.is_empty() {
            grid = grid.push(text("Empty").size(theme::LABEL_SIZE).color(theme::TEXT_MUTE));
        }
        grid.into()
    }

    /// The RACK block of Paint's library: which rack is in hand, its
    /// swatches, the chosen paint, and the index to fill it from.
    pub(super) fn rack_panel(&self) -> Element<'_, Message> {
        let state = &self.painting.rack;
        let choices: Vec<RackChoice> = state
            .racks
            .iter()
            .enumerate()
            .map(|(at, rack)| RackChoice(at, rack.name.clone()))
            .collect();
        let current = choices.get(state.in_hand).cloned();
        let icon_button = |name: icon::IconName,
                           tip: &'static str,
                           message: Message|
         -> Element<'static, Message> {
            crate::ui::icon_button(name, tip)
                .drawing(crate::ui::Drawing::Inline)
                .fitted(theme::PAD_CHOICE)
                .ink(theme::TEXT)
                .on_press(message)
                .into()
        };
        let header = row![
            pick_list(choices, current, |choice: RackChoice| Message::Rack(RackMessage::Chosen(
                choice.0
            )))
            .text_size(theme::LABEL_SIZE)
            .width(Length::Fill),
            icon_button(icon::IconName::Plus, "New rack", Message::Rack(RackMessage::New)),
            icon_button(
                icon::IconName::Copy,
                "Duplicate rack",
                Message::Rack(RackMessage::Duplicated)
            ),
            icon_button(icon::IconName::Trash, "Delete rack", Message::Rack(RackMessage::Deleted)),
        ]
        .spacing(theme::S1)
        .align_y(Alignment::Center);
        let name = text_input("Rack name", state.name_field())
            .on_input(|name| Message::Rack(RackMessage::Renamed(name)))
            .size(theme::LABEL_SIZE)
            .padding(theme::PAD_FIELD);

        let mut block = column![header, name, self.rack_swatches(A_ROW)].spacing(theme::S2);

        // The chosen paint: what it is, and its place on the rack.
        if let Some(at) = state.chosen
            && let Some(paint) = state.rack().paints.get(at)
        {
            let len = state.rack().paints.len();
            let word = |label: &'static str, message: Option<Message>| {
                button(text(label).size(theme::LABEL_SIZE))
                    .padding(theme::PAD_CHOICE)
                    .style(theme::tool_button)
                    .on_press_maybe(message)
            };
            block = block.push(
                row![
                    image(self.pictures.paints.of_paint(
                        paint.rgb,
                        paint.kind,
                        paint.is_chrome(),
                        paint.varnish(),
                        // At the pixels the screen has, as the swatches are.
                        self.picture_pixels(PICTURE),
                        self.painting.pooling
                    ))
                    .width(Length::Fixed(PICTURE as f32))
                    .height(Length::Fixed(PICTURE as f32)),
                    text(paint.title())
                        .size(theme::LABEL_SIZE)
                        .color(theme::TEXT_DIM)
                        .width(Length::Fill),
                    word("Up", (at > 0).then(|| Message::Rack(RackMessage::Raised(at)))),
                    word("Down", (at + 1 < len).then(|| Message::Rack(RackMessage::Lowered(at)))),
                    word("Edit", Some(Message::Designer(DesignerMessage::Edit(at)))),
                    icon_button(
                        icon::IconName::Trash,
                        "Take off the rack",
                        Message::Rack(RackMessage::Removed(at))
                    ),
                ]
                .spacing(theme::S1)
                .align_y(Alignment::Center),
            );
        }

        block = block.push(
            row![
                crate::ui::toggle(
                    "Add paints",
                    state.searching,
                    Message::Rack(RackMessage::Searching),
                ),
                button(text("New paint").size(theme::LABEL_SIZE))
                    .padding(theme::PAD_CHOICE)
                    .style(theme::tool_button)
                    .on_press(Message::Designer(DesignerMessage::New)),
            ]
            .spacing(theme::S2)
            .align_y(Alignment::Center),
        );
        if state.searching {
            block = block.push(self.index_search());
        }

        block.into()
    }

    /// The index search: words or the colour in hand, a kind and a brand,
    /// and what they find.
    fn index_search(&self) -> Element<'_, Message> {
        let state = &self.painting.rack;
        let filter = Filter { kind: state.kind, brand: state.brand };
        let found: Vec<(usize, Option<f32>)> = match state.by {
            SearchBy::Name => paint_index::search(&state.query, filter, RESULTS)
                .into_iter()
                .map(|at| (at, None))
                .collect(),
            SearchBy::Colour => paint_index::nearest(self.painting.colour, filter, RESULTS)
                .into_iter()
                .map(|(at, distance)| (at, Some(distance)))
                .collect(),
        };
        let by = crate::ui::segmented_tips(
            [
                (SearchBy::Name, "By name", "The words typed, in its name or its brand"),
                (SearchBy::Colour, "Nearest colour", "To the colour in hand"),
            ],
            state.by,
            |by| Message::Rack(RackMessage::By(by)),
        );
        let kinds: Vec<KindChoice> = std::iter::once(KindChoice(None))
            .chain(Kind::ALL.map(|kind| KindChoice(Some(kind))))
            .collect();
        let brands: Vec<BrandChoice> = std::iter::once(BrandChoice(None))
            .chain(paint_index::brands().iter().map(|brand| BrandChoice(Some(brand))))
            .collect();
        let filters = row![
            crate::ui::tip(
                pick_list(kinds, Some(KindChoice(state.kind)), |choice: KindChoice| {
                    Message::Rack(RackMessage::KindFilter(choice.0))
                })
                .text_size(theme::LABEL_SIZE)
                .width(Length::Fill),
                state.kind.map_or("Paints of every kind but colour references", Kind::tip),
            ),
            pick_list(brands, Some(BrandChoice(state.brand)), |choice: BrandChoice| {
                Message::Rack(RackMessage::BrandFilter(choice.0))
            })
            .text_size(theme::LABEL_SIZE)
            .width(Length::Fill),
        ]
        .spacing(theme::S1);

        let mut list = column![].spacing(2);
        for (at, distance) in found {
            let paint = &paint_index::index()[at];
            let mut label = format!("{}  {}", paint.name, paint.maker());
            if let Some(distance) = distance {
                label.push_str(&format!("  {:.1}", distance * 100.0));
            }
            list = list.push(
                row![
                    container(text(""))
                        .width(14)
                        .height(14)
                        .style(theme::swatch(swatch(paint.rgb))),
                    button(text(label).size(theme::LABEL_SIZE))
                        .width(Length::Fill)
                        .padding(theme::PAD_CHOICE)
                        .style(theme::section_heading)
                        .on_press(Message::Rack(RackMessage::Tried(at))),
                    text(paint.kind.label()).size(theme::LABEL_SIZE).color(theme::TEXT_MUTE),
                    crate::ui::icon_button(icon::IconName::Plus, "Put on the rack")
                        .drawing(crate::ui::Drawing::Inline)
                        .fitted(theme::PAD_CHOICE)
                        .ink(theme::TEXT)
                        .on_press(Message::Rack(RackMessage::Added(at))),
                ]
                .spacing(theme::S1)
                .align_y(Alignment::Center),
            );
        }
        let mut search = column![by].spacing(theme::S2);
        if state.by == SearchBy::Name {
            search = search.push(
                text_input("Search paints", &state.query)
                    .on_input(|query| Message::Rack(RackMessage::Query(query)))
                    .size(theme::LABEL_SIZE)
                    .padding(theme::PAD_FIELD),
            );
        }
        search.push(filters).push(list).into()
    }
}

#[cfg(test)]
mod file_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{
        BrushMessage, KeysMessage, LayersMessage, PaintTouchMessage, PaintingMessage,
        WorkspaceMessage,
    };
    use proptest::prelude::*;

    fn update(app: &mut Hani, message: Message) {
        drop(app.update(message));
    }

    fn rack(app: &mut Hani, message: RackMessage) {
        update(app, Message::Rack(message));
    }

    fn app() -> Hani {
        set_up(Hani::with_tablet(crate::tablet::Tablet::inert()))
    }

    /// The same over a 10 mm ball, for a test that coats the whole body or
    /// asks what holds whatever its size
    /// ([`with_ball`](crate::app::test_support::with_ball)).
    fn app_on_a_small_ball() -> Hani {
        set_up(crate::app::test_support::with_ball(10.0))
    }

    fn set_up(mut app: Hani) -> Hani {
        update(&mut app, Message::Brush(BrushMessage::Kind(hani_core::BrushKind::Paint)));
        update(
            &mut app,
            Message::Workspace(WorkspaceMessage::Chosen(crate::app::Workspace::Paint)),
        );
        app
    }

    fn at_in_index(brand: &str, line: &str, name: &str) -> usize {
        paint_index::index()
            .iter()
            .position(|paint| paint.brand == brand && paint.line == line && paint.name == name)
            .expect("in the index")
    }

    /// The starter rack is whole: every one of its paints is in the index.
    #[test]
    fn the_starter_rack_is_whole() {
        assert_eq!(Rack::starter().paints.len(), 12);
    }

    proptest! {
        /// Any rack written to its file reads back as it was.
        #[test]
        fn a_rack_reads_back_from_its_file(
            name in "[A-Za-z][A-Za-z0-9 ]{0,20}",
            paints in proptest::collection::vec(
                (
                    "[A-Za-z][A-Za-z0-9 '!]{0,20}",
                    0usize..Kind::ALL.len(),
                    any::<[u8; 3]>(),
                    proptest::bool::ANY,
                    proptest::bool::ANY,
                    0usize..3,
                ),
                0..20,
            ),
        ) {
            let rack = Rack {
                name: name.trim().to_string(),
                paints: paints
                    .into_iter()
                    .map(|(name, kind, rgb, custom, chrome, finish)| RackPaint {
                        name: name.trim().to_string(),
                        brand: if custom { String::new() } else { "Vallejo".to_string() },
                        rgb,
                        kind: Kind::ALL[kind],
                        // Kept only on a metallic, where it means something.
                        chrome: chrome && Kind::ALL[kind] == Kind::Metallic,
                        // And a finish only on a varnish.
                        finish: if Kind::ALL[kind] == Kind::Varnish {
                            [Finish::Matte, Finish::Satin, Finish::Gloss][finish]
                        } else {
                            Finish::Matte
                        },
                    })
                    .collect(),
                file: None,
                owes: None,
            };
            prop_assume!(!rack.name.is_empty());
            prop_assert_eq!(Rack::from_text(&rack.to_text()), Some(rack));
        }
    }

    /// A rack line from before chrome reads as it always did, a metallic
    /// that is chrome says so after its name, and the word means nothing
    /// on another kind.
    #[test]
    fn chrome_is_kept_after_the_name() {
        let text = "name = Metals\n\
                    paint = metallic\tC0C0C8\tVallejo\tSilver\n\
                    paint = metallic\tD0D0D8\t\tMirror\tchrome\n\
                    paint = paint\t802020\t\tRed\tchrome\n";
        let rack = Rack::from_text(text).expect("a rack");
        let chrome: Vec<bool> = rack.paints.iter().map(|paint| paint.chrome).collect();
        assert_eq!(chrome, [false, true, false]);
        assert_eq!(rack.paints[1].name, "Mirror");
        assert!(rack.to_text().contains("\tMirror\tchrome\n"));
        assert!(!rack.to_text().contains("\tRed\tchrome"));
    }

    /// A paint chosen from the rack is the colour in hand, on its key too;
    /// a wash over a painted layer makes a wash layer named for it, and
    /// over an empty layer makes that layer a wash.
    #[test]
    fn a_paint_chosen_takes_its_colour_and_its_kind_suits_the_layer() {
        let mut app = app_on_a_small_ball();
        let starter = Rack::starter();
        update(&mut app, Message::Keys(KeysMessage::Library(2)));
        assert_eq!(
            app.painting.colour, starter.paints[2].rgb,
            "key 3 did not pick the third paint"
        );
        let blend = |app: &Hani| {
            let layers = app.doc.active_volume().layers();
            layers.metas()[layers.active()].blend
        };
        // An empty layer takes the wash's blend.
        let wash =
            starter.paints.iter().position(|paint| paint.kind == Kind::Wash).expect("a wash");
        rack(&mut app, RackMessage::Picked(wash));
        assert_eq!(blend(&app), hani_core::paint::layers::Blend::Wash);
        assert_eq!(app.doc.active_volume().layers().len(), 1);
        // A plain paint takes it back to normal, still empty.
        rack(&mut app, RackMessage::Picked(0));
        assert_eq!(blend(&app), hani_core::paint::layers::Blend::Normal);
        // Painted, a wash makes a layer of its own over it.
        update(&mut app, Message::Painting(crate::app::PaintingMessage::Coated));
        rack(&mut app, RackMessage::Picked(wash));
        let names: Vec<String> =
            app.doc.active_volume().layers().metas().into_iter().map(|meta| meta.name).collect();
        assert_eq!(names, ["Paint", "Nuln Oil"]);
        assert_eq!(blend(&app), hani_core::paint::layers::Blend::Wash);
        update(&mut app, Message::Undo);
        assert_eq!(app.doc.active_volume().layers().len(), 1, "the new layer was not one undo");
    }

    /// A paint of a kind with its own way of going on has that touch chosen
    /// for it, and the user may change it after, the layer following the
    /// touch: a drybrush after a contrast goes on a Normal layer, which
    /// until 2026-11-27 it did not. A metallic goes on a metal layer.
    #[test]
    fn a_paint_kind_chooses_its_touch_and_the_user_may_change_it() {
        use hani_core::paint::layers::Blend;
        let mut app = app();
        let starter = Rack::starter();
        let at = |kind| {
            starter.paints.iter().position(|paint| paint.kind == kind).expect("in the starter")
        };
        let active = |app: &Hani| {
            let layers = app.doc.active_volume().layers();
            layers.metas()[layers.active()].clone()
        };
        rack(&mut app, RackMessage::Picked(at(Kind::Contrast)));
        assert_eq!(app.catch.kind, PaintTouch::Contrast);
        assert_eq!(active(&app).blend, Blend::Contrast);
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Drybrush)));
        assert_eq!(app.catch.kind, PaintTouch::Drybrush);
        assert_eq!(active(&app).blend, Blend::Normal, "a drybrush stayed on the contrast's layer");
        rack(&mut app, RackMessage::Picked(at(Kind::Wash)));
        assert_eq!(app.catch.kind, PaintTouch::Wash);
        rack(&mut app, RackMessage::Picked(at(Kind::Paint)));
        assert_eq!(app.catch.kind, PaintTouch::Loaded, "a plain paint kept the wash's touch");
        // Smooth lays no paint, so a paint taken up is not left unlaid.
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Smooth)));
        rack(&mut app, RackMessage::Picked(at(Kind::Paint)));
        assert_eq!(app.catch.kind, PaintTouch::Loaded, "a paint taken up kept Smooth");
        rack(&mut app, RackMessage::Picked(at(Kind::Metallic)));
        assert!(active(&app).metal, "a metallic is not on a metal layer");
        assert_eq!(active(&app).blend, Blend::Normal);
    }

    /// The touch lit says what the paint in hand will do, whatever was
    /// pressed since it was taken up. Paint pressed with a contrast in
    /// hand, as after erasing with it, dropped the touch to Loaded and put
    /// the paint on a Normal layer; and what was lit never followed the
    /// layer. Found on 2026-11-28 while looking for why the maintainer saw
    /// Contrast unlit with a contrast paint in hand.
    #[test]
    fn the_touch_lit_is_what_the_paint_in_hand_does() {
        use hani_core::paint::layers::Blend;
        let starter = Rack::starter();
        let at = |kind| {
            starter.paints.iter().position(|paint| paint.kind == kind).expect("in the starter")
        };
        let blend = |app: &Hani| {
            let layers = app.doc.active_volume().layers();
            layers.metas()[layers.active()].blend
        };
        let mode =
            |app: &mut Hani, mode| update(app, Message::Painting(PaintingMessage::Mode(mode)));

        for (kind, touch, film) in [
            (Kind::Contrast, PaintTouch::Contrast, Blend::Contrast),
            (Kind::Wash, PaintTouch::Wash, Blend::Wash),
        ] {
            // Erased with, then painted with again: still what it was.
            let mut app = app_on_a_small_ball();
            update(&mut app, Message::Painting(PaintingMessage::Coated));
            rack(&mut app, RackMessage::Picked(at(kind)));
            assert_eq!(app.touch_in_hand(), touch);
            mode(&mut app, PaintMode::Erase);
            assert_eq!(app.touch_in_hand(), touch, "{kind:?}: erasing changed the touch lit");
            mode(&mut app, PaintMode::Paint);
            assert_eq!(app.touch_in_hand(), touch, "{kind:?}: Paint after Erase dropped it");
            assert_eq!(blend(&app), film, "{kind:?}: Paint after Erase left its layer");
            // Paint pressed when it is lit already changes nothing.
            let layers = app.doc.active_volume().layers().len();
            mode(&mut app, PaintMode::Paint);
            assert_eq!((app.touch_in_hand(), blend(&app)), (touch, film));
            assert_eq!(app.doc.active_volume().layers().len(), layers);

            // A layer chosen by hand: the touch lit follows it, both ways.
            update(&mut app, Message::Layers(LayersMessage::Chosen(0)));
            assert_eq!(app.touch_in_hand(), PaintTouch::Loaded, "{kind:?} lit over Normal");
            update(&mut app, Message::Layers(LayersMessage::Chosen(1)));
            assert_eq!(app.touch_in_hand(), touch, "{kind:?} not lit on its own layer");

            // The layer's making undone: the paint would cover, and the
            // touch lit says so. Paint pressed then makes no film layer.
            update(&mut app, Message::Undo);
            assert_eq!(blend(&app), Blend::Normal);
            assert_eq!(app.touch_in_hand(), PaintTouch::Loaded, "{kind:?} lit, its layer undone");
            mode(&mut app, PaintMode::Paint);
            assert_eq!(blend(&app), Blend::Normal, "{kind:?}: Paint made a film layer unasked");
            // And the paint taken up again is itself again.
            rack(&mut app, RackMessage::Picked(at(kind)));
            assert_eq!((app.touch_in_hand(), blend(&app)), (touch, film));

            // Glaze is another way of painting: the touch is a brush again.
            mode(&mut app, PaintMode::Glaze);
            assert_eq!(app.touch_in_hand(), PaintTouch::Loaded);
            assert_eq!(app.mode_in_hand(), PaintMode::Glaze);
        }

        // A touch that is not one of the three is lit whatever the layer.
        let mut app = app_on_a_small_ball();
        rack(&mut app, RackMessage::Picked(at(Kind::Contrast)));
        update(&mut app, Message::PaintTouch(PaintTouchMessage::Chosen(PaintTouch::Sponge)));
        update(&mut app, Message::Layers(LayersMessage::Chosen(0)));
        assert_eq!(app.touch_in_hand(), PaintTouch::Sponge);
    }

    /// A stain taken up from the rack glazes: the mode goes to Glaze and
    /// the layer to a Glaze layer. A plain paint after it puts the mode
    /// back to Paint and the layer to Normal.
    #[test]
    fn a_stain_from_the_rack_glazes() {
        use hani_core::paint::layers::Blend;
        let mut app = app();
        let blend = |app: &Hani| {
            let layers = app.doc.active_volume().layers();
            layers.metas()[layers.active()].blend
        };
        rack(&mut app, RackMessage::Added(at_in_index("AK", "Ink (3rd Gen)", "Burnt Umber")));
        let stain = app.painting.rack.rack().paints.len() - 1;
        assert_eq!(app.painting.rack.rack().paints[stain].kind, Kind::Stain);
        rack(&mut app, RackMessage::Picked(stain));
        assert_eq!(app.painting.mode, PaintMode::Glaze);
        assert_eq!(blend(&app), Blend::Glaze);
        rack(&mut app, RackMessage::Picked(0));
        assert_eq!(app.painting.mode, PaintMode::Paint);
        assert_eq!(blend(&app), Blend::Normal);
    }

    /// Racks are made, filled from the index, ordered, emptied, swapped
    /// and deleted by their messages, and a colour of the user's own goes
    /// on by its name, from the paint designer.
    #[test]
    fn a_rack_is_made_filled_and_swapped() {
        let mut app = app();
        rack(&mut app, RackMessage::New);
        assert_eq!(app.painting.rack.rack().name, "Rack");
        assert!(app.painting.rack.searching);
        let black = at_in_index("Vallejo", "Model Color", "Black");
        rack(&mut app, RackMessage::Added(black));
        rack(&mut app, RackMessage::Added(black));
        assert_eq!(app.painting.rack.rack().paints.len(), 1, "a paint went on twice");
        update(&mut app, Message::Painting(crate::app::PaintingMessage::Colour([10, 200, 30])));
        let design = |app: &mut Hani, message| update(app, Message::Designer(message));
        design(&mut app, DesignerMessage::New);
        design(&mut app, DesignerMessage::Save);
        assert_eq!(app.painting.rack.rack().paints.len(), 1, "a colour with no name went on");
        design(&mut app, DesignerMessage::Name("Goblin".to_string()));
        design(&mut app, DesignerMessage::Save);
        let paints = &app.painting.rack.rack().paints;
        assert_eq!(paints[1].name, "Goblin");
        assert_eq!(paints[1].rgb, [10, 200, 30]);
        assert!(paints[1].brand.is_empty());
        rack(&mut app, RackMessage::Raised(1));
        assert_eq!(app.painting.rack.rack().paints[0].name, "Goblin");
        rack(&mut app, RackMessage::Removed(0));
        assert_eq!(app.painting.rack.rack().paints[0].name, "Black");
        // A name another rack has is not taken for a file.
        rack(&mut app, RackMessage::Renamed("Necrons".to_string()));
        rack(&mut app, RackMessage::Chosen(0));
        assert_eq!(app.painting.rack.rack().name, "Starter");
        rack(&mut app, RackMessage::Duplicated);
        assert_eq!(app.painting.rack.rack().name, "Starter copy");
        rack(&mut app, RackMessage::Deleted);
        assert_eq!(app.painting.rack.racks.len(), 2);
        // The last rack cannot go: an empty one takes its place.
        rack(&mut app, RackMessage::Deleted);
        rack(&mut app, RackMessage::Deleted);
        assert_eq!(app.painting.rack.racks.len(), 1);
        assert!(app.painting.rack.rack().paints.is_empty());
    }

    /// A paint tried from the search is the colour in hand and not on the
    /// rack; the panel draws with the search open either way.
    #[test]
    fn a_paint_is_tried_from_the_search() {
        let mut app = app();
        let khorne = at_in_index("Citadel_Colour", "Base", "Khorne Red");
        rack(&mut app, RackMessage::Tried(khorne));
        assert_eq!(app.painting.colour, paint_index::index()[khorne].rgb);
        assert_eq!(app.painting.rack.rack().paints.len(), 12);
        rack(&mut app, RackMessage::Searching);
        rack(&mut app, RackMessage::Query("khorne".to_string()));
        drop(app.rack_panel());
        rack(&mut app, RackMessage::By(SearchBy::Colour));
        rack(&mut app, RackMessage::KindFilter(Some(Kind::Wash)));
        drop(app.rack_panel());
    }
}
