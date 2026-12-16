// SPDX-License-Identifier: AGPL-3.0-only

//! The library's index: what each item is called, what kind of thing it
//! is, and its tags, as plain text a person can read and mend.
//!
//! The file is the `key = value` lines every other file of the
//! application is (`crate::paths::entries`), with a format number at the
//! top and then one block an item, from its `item` line to the next:
//!
//! ```text
//! format = 1
//!
//! item = 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08
//! kind = height
//! name = Brick wall
//! also = Brick wall copy
//! tags = stone, wall
//! extension = png
//! ```
//!
//! * `item` is the SHA-256 of the item's bytes, which is what the item IS,
//!   and its file is `items/<item>.<extension>`.
//! * `name` is the label it is listed under, and each `also` is another
//!   name that finds it: a name a brush file used before two files turned
//!   out to be the same bytes, or before it was renamed. Names are one to
//!   a kind: a picture and a map may both be called `Ear`, as they could
//!   when each had a folder of its own.
//! * `tags` is room for tags, separated by commas. Nothing sets them yet.
//!
//! A key this build does not know is kept where it was and written back:
//! at the top, or in its item's block. A block whose kind this build does
//! not know, or that it cannot make sense of, is kept whole and written
//! back as it was, and its file is left alone.

use contracts::{debug_ensures, debug_requires};

use crate::app::MapName;
use crate::sha256::Hash;

/// The format this build writes. One that says a higher number was
/// written by a later build, and is read but not written over.
pub const FORMAT: u32 = 1;

/// What kind of thing an item is: what it is, and not what uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A greyscale picture, its brightness a height: a stamp, a tip.
    Height,
    /// A vector displacement map, OpenEXR.
    Vector,
    /// A picture in colours: a decal. Nothing is kept as one yet.
    Colour,
    /// A body an insert brush sets down. Nothing is kept as one yet.
    Shape,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Height, Kind::Vector, Kind::Colour, Kind::Shape];

    /// What the index calls it.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Height => "height",
            Kind::Vector => "vector",
            Kind::Colour => "colour",
            Kind::Shape => "shape",
        }
    }

    pub fn named(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.label().eq_ignore_ascii_case(text.trim()))
    }
}

/// One thing kept in the library.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub hash: Hash,
    pub kind: Kind,
    /// Every name that finds it, the first the label it is listed under.
    /// Empty only for an item a person has taken the names from by hand.
    pub names: Vec<MapName>,
    pub tags: Vec<String>,
    /// What its file is called after its hash: `png`, `jpg`, `exr`.
    pub extension: String,
    /// Keys of its block this build does not know, in order.
    pub unknown: Vec<(String, String)>,
}

impl Item {
    /// The name it is listed under.
    pub fn label(&self) -> Option<MapName> {
        self.names.first().copied()
    }

    /// What its file is called, in the library's `items` directory.
    pub fn file_name(&self) -> String {
        file_name(self.hash, &self.extension)
    }
}

/// What the file of the item with this hash and extension is called.
pub fn file_name(hash: Hash, extension: &str) -> String {
    format!("{}.{extension}", hash.hex())
}

/// A block this build cannot use, kept as it was.
#[derive(Debug, Clone, PartialEq)]
pub struct Foreign {
    /// Its `item` line read as a hash, if it is one: its file is kept.
    pub hash: Option<Hash>,
    pub lines: Vec<(String, String)>,
}

/// The whole index.
#[derive(Debug, Clone, PartialEq)]
pub struct Index {
    /// The format it was written in.
    pub format: u32,
    /// Keys above the first item this build does not know.
    pub head: Vec<(String, String)>,
    pub items: Vec<Item>,
    pub foreign: Vec<Foreign>,
}

impl Default for Index {
    fn default() -> Self {
        Self { format: FORMAT, head: Vec::new(), items: Vec::new(), foreign: Vec::new() }
    }
}

/// Whether `extension` is one an item's file may have: a few letters and
/// digits, so that it can never make a path of its own.
pub fn is_extension(extension: &str) -> bool {
    (1..=8).contains(&extension.len())
        && extension.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
}

impl Index {
    /// The index in `text`. Never fails: what cannot be read is kept to be
    /// written back, or, where it is not even a `key = value` line, left
    /// out, as every other file of the application does.
    #[debug_ensures(ret.is_consistent())]
    pub fn read(text: &str) -> Self {
        let mut index = Index { format: 0, ..Index::default() };
        // Where each hash and each name of a kind is, as the blocks are
        // read: a look each, and not a walk of every item before.
        let mut seen = Seen::default();
        let mut block: Option<Vec<(String, String)>> = None;
        for (key, value) in crate::paths::entries(text) {
            let line = (key.to_string(), value.to_string());
            if key == "item" {
                if let Some(done) = block.replace(vec![line]) {
                    index.take_block(done, &mut seen);
                }
            } else if let Some(block) = &mut block {
                block.push(line);
            } else if key == "format" && index.format == 0 {
                index.format = value.parse().unwrap_or(FORMAT);
            } else {
                index.head.push(line);
            }
        }
        if let Some(done) = block {
            index.take_block(done, &mut seen);
        }
        if index.format == 0 {
            index.format = FORMAT;
        }
        index
    }

    /// One block, made an item if it is one, and kept as it was if not.
    /// Two blocks of the one hash are one item; a name a block before has
    /// already given to an item of its kind is not given twice.
    fn take_block(&mut self, lines: Vec<(String, String)>, seen: &mut Seen) {
        let Some(mut item) = item_of(&lines) else {
            let hash = lines.first().and_then(|(_, value)| Hash::from_hex(value));
            self.foreign.push(Foreign { hash, lines });
            return;
        };
        let kind = item.kind;
        let mut names = std::mem::take(&mut item.names);
        names.retain(|name| !seen.names.contains(&(kind, *name)));
        let at = match seen.hashes.get(&item.hash) {
            Some(&at) if self.items[at].kind == kind => at,
            Some(_) => {
                self.foreign.push(Foreign { hash: Some(item.hash), lines });
                return;
            }
            None => {
                seen.hashes.insert(item.hash, self.items.len());
                self.items.push(item);
                self.items.len() - 1
            }
        };
        for name in names {
            seen.names.insert((kind, name));
            self.items[at].names.push(name);
        }
    }

    /// The index as its file says it.
    pub fn text(&self) -> String {
        let mut text = String::from(
            "# HaniSculpt's library: the pictures and maps brushes take, each kept\n\
             # in `items` under the SHA-256 of its bytes. One block an item, from\n\
             # its `item` line to the next. It may be mended by hand.\n",
        );
        let line = |text: &mut String, key: &str, value: &str| {
            text.push_str(key);
            text.push_str(" = ");
            text.push_str(value);
            text.push('\n');
        };
        line(&mut text, "format", &self.format.max(FORMAT).to_string());
        for (key, value) in &self.head {
            line(&mut text, key, value);
        }
        for item in &self.items {
            text.push('\n');
            line(&mut text, "item", &item.hash.hex());
            line(&mut text, "kind", item.kind.label());
            for (at, name) in item.names.iter().enumerate() {
                line(&mut text, if at == 0 { "name" } else { "also" }, name.as_str());
            }
            if !item.tags.is_empty() {
                line(&mut text, "tags", &item.tags.join(", "));
            }
            line(&mut text, "extension", &item.extension);
            for (key, value) in &item.unknown {
                line(&mut text, key, value);
            }
        }
        for foreign in &self.foreign {
            text.push('\n');
            for (key, value) in &foreign.lines {
                line(&mut text, key, value);
            }
        }
        text
    }

    /// Which item of `kind` `name` finds.
    pub fn find(&self, kind: Kind, name: MapName) -> Option<usize> {
        self.items.iter().position(|item| item.kind == kind && item.names.contains(&name))
    }

    /// Which item these bytes are.
    pub fn by_hash(&self, hash: Hash) -> Option<usize> {
        self.items.iter().position(|item| item.hash == hash)
    }

    /// Whether a file of this hash belongs to the index: an item's, or a
    /// block's kept as it was.
    pub fn owns(&self, hash: Hash) -> bool {
        self.by_hash(hash).is_some()
            || self.foreign.iter().any(|foreign| foreign.hash == Some(hash))
    }

    /// Give `name` to item `to`, taking it from whichever other item of
    /// the kind had it. What that leaves with no name at all is taken out
    /// and handed back, for its file to go: a name taken in again for
    /// other bytes means those bytes now, as a file of that name replaced
    /// did when each kind had a folder.
    #[debug_requires(self.items.get(to).is_some_and(|item| item.hash == hash_of_to))]
    #[debug_ensures(self.is_consistent())]
    #[debug_ensures(
        self.by_hash(hash_of_to).is_some_and(|at| self.find(self.items[at].kind, name) == Some(at)),
        "the name finds the item it was given to"
    )]
    #[debug_ensures(ret.iter().all(|gone| gone.names.is_empty() && self.by_hash(gone.hash).is_none()))]
    pub fn give(&mut self, name: MapName, to: usize, hash_of_to: Hash) -> Vec<Item> {
        let kind = self.items[to].kind;
        let mut from = None;
        for (at, item) in self.items.iter_mut().enumerate() {
            if at != to && item.kind == kind && item.names.contains(&name) {
                item.names.retain(|held| *held != name);
                from = Some(at);
            }
        }
        if !self.items[to].names.contains(&name) {
            self.items[to].names.push(name);
        }
        // Only the item the name was taken from: one a person left with
        // no name by hand is theirs to have left so.
        match from {
            Some(at) if self.items[at].names.is_empty() => vec![self.items.remove(at)],
            _ => Vec::new(),
        }
    }

    /// No two items of one hash, and no name finding two items of a kind.
    pub fn is_consistent(&self) -> bool {
        let hashes_apart = self
            .items
            .iter()
            .enumerate()
            .all(|(at, item)| self.items[..at].iter().all(|before| before.hash != item.hash));
        let names_apart = self.items.iter().enumerate().all(|(at, item)| {
            item.names.iter().enumerate().all(|(nth, name)| {
                !item.names[..nth].contains(name)
                    && self.items[..at]
                        .iter()
                        .all(|before| before.kind != item.kind || !before.names.contains(name))
            })
        });
        hashes_apart && names_apart && self.items.iter().all(|item| is_extension(&item.extension))
    }
}

/// What [`Index::read`] has read so far.
#[derive(Default)]
struct Seen {
    hashes: std::collections::HashMap<Hash, usize>,
    names: std::collections::HashSet<(Kind, MapName)>,
}

/// The item a block says, if it says one this build can use: a hash, a
/// kind it knows, and an extension.
fn item_of(lines: &[(String, String)]) -> Option<Item> {
    let hash = Hash::from_hex(&lines.first()?.1)?;
    let mut kind = None;
    let mut extension = None;
    let mut names = Vec::new();
    let mut tags = Vec::new();
    let mut unknown = Vec::new();
    for (key, value) in &lines[1..] {
        match key.as_str() {
            "kind" if kind.is_none() => kind = Some(Kind::named(value)?),
            "extension" if extension.is_none() => {
                let lower = value.to_ascii_lowercase();
                extension = Some(is_extension(&lower).then_some(lower)?);
            }
            // A name a person has typed that is not one exactly is the
            // name it would have been made on the way in.
            "name" | "also" => {
                if let Some(name) = MapName::new(value)
                    && !names.contains(&name)
                {
                    names.push(name);
                }
            }
            "tags" => tags.extend(
                value.split(',').map(str::trim).filter(|tag| !tag.is_empty()).map(String::from),
            ),
            _ => unknown.push((key.clone(), value.clone())),
        }
    }
    Some(Item { hash, kind: kind?, names, tags, extension: extension?, unknown })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use proptest::prelude::*;

    /// A name that is a name exactly as written.
    pub fn a_name() -> impl Strategy<Value = MapName> {
        "[A-Za-z0-9][A-Za-z0-9 _-]{0,14}[A-Za-z0-9]"
            .prop_filter_map("a name as written", |text| MapName::new(&text))
    }

    fn a_key(known: &'static [&'static str]) -> impl Strategy<Value = String> {
        "[a-z][a-z0-9_.-]{0,10}".prop_filter("a key this build does not know", move |key| {
            !known.contains(&key.as_str())
        })
    }

    fn a_value() -> impl Strategy<Value = String> {
        "[A-Za-z0-9=#,. -]{0,20}".prop_map(|value| value.trim().to_string())
    }

    fn an_item() -> impl Strategy<Value = Item> {
        (
            proptest::array::uniform32(any::<u8>()),
            0..4usize,
            proptest::collection::vec(a_name(), 0..4),
            proptest::collection::vec("[a-z][a-z0-9 ]{0,8}[a-z0-9]", 0..3),
            "[a-z0-9]{1,8}",
            proptest::collection::vec(
                (a_key(&["item", "kind", "name", "also", "tags", "extension"]), a_value()),
                0..3,
            ),
        )
            .prop_map(|(hash, kind, mut names, tags, extension, unknown)| {
                names.dedup();
                let mut seen = Vec::new();
                names.retain(|name| {
                    let new = !seen.contains(name);
                    seen.push(*name);
                    new
                });
                Item {
                    hash: Hash::of(&hash),
                    kind: Kind::ALL[kind],
                    names,
                    tags,
                    extension,
                    unknown,
                }
            })
    }

    /// Any index this build can write: items of hashes and names apart,
    /// unknown keys at the top and in the blocks, and blocks of kinds this
    /// build does not know.
    pub fn an_index() -> impl Strategy<Value = Index> {
        (
            proptest::collection::vec((a_key(&["format", "item"]), a_value()), 0..3),
            proptest::collection::vec(an_item(), 0..6),
            proptest::collection::vec(
                (
                    proptest::option::of(proptest::array::uniform32(any::<u8>())),
                    "[a-z]{3,8}".prop_filter("a kind this build does not know", |kind| {
                        Kind::named(kind).is_none()
                    }),
                    proptest::collection::vec((a_key(&["item"]), a_value()), 0..3),
                ),
                0..2,
            ),
        )
            .prop_map(|(head, items, foreign)| {
                let mut index = Index { head, ..Index::default() };
                for mut item in items {
                    item.names.retain(|name| index.find(item.kind, *name).is_none());
                    if index.by_hash(item.hash).is_none() {
                        index.items.push(item);
                    }
                }
                for (hash, kind, rest) in foreign {
                    let hash = hash.map(|hash| Hash::of(&hash));
                    let mut lines = vec![(
                        "item".to_string(),
                        hash.map(|hash| hash.hex()).unwrap_or_else(|| "not a hash".to_string()),
                    )];
                    lines.push(("kind".to_string(), kind));
                    lines.extend(rest);
                    if hash.is_none_or(|hash| !index.owns(hash)) {
                        index.foreign.push(Foreign { hash, lines });
                    }
                }
                index
            })
    }

    proptest! {
        /// An index written and read back is the same index, keys this
        /// build does not know and blocks it cannot use included.
        #[test]
        fn an_index_is_read_back_as_it_was_written(index in an_index()) {
            prop_assert!(index.is_consistent());
            let again = Index::read(&index.text());
            prop_assert_eq!(&again, &index);
            prop_assert_eq!(again.text(), index.text());
        }
    }

    /// A worked file, as a person might mend one: capitals in a hash, a
    /// name with a stray letter, a name given twice, a second block of one
    /// hash, a kind from a later build, and a key nobody knows.
    #[test]
    fn a_mended_index_is_read_as_meant() {
        let brick = Hash::of(b"brick");
        let ear = Hash::of(b"ear");
        let text = format!(
            "# a comment\nformat = 1\nwho = me\n\n\
             item = {}\nkind = Height\nname = Brick wall!\nalso = Bricks\ncolour = red\nextension = PNG\n\n\
             item = {}\nkind = vector\nname = Ear\nextension = exr\n\n\
             item = {}\nkind = height\nname = Bricks\nalso = Wall\nextension = png\n\n\
             item = {}\nkind = sound\nname = Bell\nextension = ogg\n\n\
             item = nonsense\nkind = height\n\n\
             line with no equals sign\n",
            brick.hex().to_uppercase(),
            ear.hex(),
            brick.hex(),
            Hash::of(b"bell").hex(),
        );
        let index = Index::read(&text);
        assert_eq!(index.format, 1);
        assert_eq!(index.head, vec![("who".to_string(), "me".to_string())]);
        assert_eq!(index.items.len(), 2);
        let wall = &index.items[0];
        assert_eq!(wall.hash, brick);
        assert_eq!(wall.kind, Kind::Height);
        let names: Vec<&str> = wall.names.iter().map(MapName::as_str).collect();
        assert_eq!(names, ["Brick wall", "Bricks", "Wall"]);
        assert_eq!(wall.extension, "png");
        assert_eq!(wall.unknown, vec![("colour".to_string(), "red".to_string())]);
        assert_eq!(index.find(Kind::Vector, MapName::new("Ear").unwrap()), Some(1));
        assert_eq!(index.find(Kind::Height, MapName::new("Ear").unwrap()), None);
        assert_eq!(index.foreign.len(), 2);
        assert!(index.owns(Hash::of(b"bell")), "a later build's file would be swept");
        assert_eq!(index.foreign[1].hash, None);
        // Written, it says the same again.
        assert_eq!(Index::read(&index.text()), index);
        assert!(index.text().contains("kind = sound"));
    }

    #[test]
    fn a_later_format_is_said_and_an_empty_file_is_an_empty_index() {
        assert_eq!(Index::read("format = 7\n").format, 7);
        assert_eq!(Index::read(""), Index::default());
        assert_eq!(Index::read("format = what\n").format, FORMAT);
    }
}
