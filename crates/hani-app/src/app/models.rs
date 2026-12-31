// SPDX-License-Identifier: AGPL-3.0-only

//! The models an insert brush holds: what each is, the exemplar it is kept
//! as, and the field it is made into to be set down. Issue 218.
//!
//! Asked for by the maintainer on 2026-11-28: "We need some sort of
//! exemplar format for the brush that is not lossy on storage / retrieval
//! so that it doesn't degrade. I think they probably should be stored in
//! their original format so long as it makes sense ( not super large ). So
//! obj or stl or hani. Convert on initial use."
//!
//! * **A model** is one of the five shapes that come with the application
//!   ([`Model::BuiltIn`]), or one kept in the library as a *shape* item
//!   under a name ([`Model::Kept`]).
//! * **The exemplar** is what a kept model is kept as, and is never
//!   rewritten: the file it came as, byte for byte (an OBJ stays that OBJ),
//!   or, for a body of the sculpt, a `.hani` of that body's shape alone
//!   ([`exemplar_of_body`]), which holds its field exactly. Not its paint
//!   and not its mask: "Leave the paint for now. No paint."
//! * **Made ready** ([`ready`]): the field that is set down, made from the
//!   exemplar the first time it is wanted and ALWAYS from the exemplar. A
//!   `.hani` is read; a mesh is made a field at the fineness that is asked
//!   for ([`Fineness`]): coarse for the picture and the drag, and, when it
//!   is set down, one of its own voxels to one of the document's at the
//!   size it was dragged to. Set down at another size or in a document of
//!   another voxel, it is made again from the mesh, never from what was
//!   made before, so nothing wears with use.
//! * **What was made is a cache** ([`forget_made`]): held in memory for the
//!   session, up to a bound (`app/cache/bounds.rs`), what was asked for longest
//!   ago let go first, and gone when the application closes. Nothing of it is on
//!   the disk, and throwing it away costs only the making again.
//! * **It is done beside the window** where there are threads: `app/making.rs`
//!   for what is in hand and for the pictures, a long work as it is set down.
//! * **Not super large**: an exemplar over [`MOST_BYTES`] is refused when it
//!   is added, with its size and the limit on the status line.

use std::path::Path;
use std::sync::{Arc, LazyLock};

use contracts::{debug_ensures, debug_requires};
use glam::Vec3;
use hani_core::Volume;
use hani_core::progress::{Progress, Stretch};
use hani_core::solid::Form;

use super::adding::Kind;
use super::cache::{Cache, bounds};
use super::library::{self, BuiltInItem, Library};
use super::maps::MapName;
use super::read_room::ReadRoom;
use crate::sha256::Hash;

/// The insert brush that comes with the application, holding the five
/// shapes there are.
pub(super) const SIMPLE_SHAPES: &str = "Simple shapes";

/// The most bytes a model's exemplar may be: 256 MiB for a body's
/// `.hani`, 64 MiB for a mesh. Chosen from what a model costs to keep and
/// to make ready, measured with `what_a_model_costs` (`models/tests.rs`)
/// and written up in `docs/LIBRARY.md`, "Stage 5". A body the size of a 75
/// mm figure is a `.hani` of 18 MB at 0.25 mm and 130 MB at 0.1 mm, read
/// in half a second, so the limit for a body holds a figure at a fine voxel
/// with room. A mesh costs by its triangles and not its bytes, and far more
/// to make ready: 300,000 triangles (an STL of 14.5 MB, an OBJ of 35 MB)
/// took two to five seconds to read and make for the drag on the loaded
/// build machine, so 64 MiB, an OBJ of about 550,000 triangles or an STL
/// of 1.3 million, is several seconds at its first use in a session.
pub(super) const MOST_BYTES: u64 = 256 * 1024 * 1024;
pub(super) const MOST_MESH_BYTES: u64 = 64 * 1024 * 1024;

/// **Which way up a model goes on**: its own up out of the surface, and
/// its front the way the drag goes. Decided by the lead on 2026-11-28, of a
/// gear set down on its edge: the maintainer's own examples are gears and
/// bolts, and a gear modelled flat on the bed goes on flat against the
/// surface, a bolt modelled standing stands out of it. Up is the sculpt's
/// Y, which is a file's Z after the importer's turn (every format is read
/// Z up and turned Y up), and front the sculpt's +Z.
///
/// A placement's frame has the surface's normal for its z and the drag
/// for its y, so this is the turn that takes a model's y to z and its z to
/// y, and its x to -x to keep it a turn: half a turn about (0, 1, 1). Only
/// a model of an insert brush: a body of the open document lent as a shape
/// has its own z out of the surface, as it always had.
pub(super) const STANDING: glam::Quat = glam::Quat::from_xyzw(
    0.0,
    std::f32::consts::FRAC_1_SQRT_2,
    std::f32::consts::FRAC_1_SQRT_2,
    0.0,
);

/// The most models an insert brush holds: four rows of pictures in the
/// panel at the widths there are, and room to spare.
pub(super) const MOST_MODELS: usize = 48;

/// What a kept model's file may end in: a mesh of a kind the application
/// opens, or a body of the sculpt.
pub(super) const HANI: &str = "hani";
pub(super) const EXTENSIONS: [&str; 4] = ["obj", "stl", "3mf", HANI];

/// What a model's file is to the picker: refused by its size, which is a
/// mesh's or a body's by what its name ends in, before it is read.
pub(super) const READABLE: crate::files::Readable = crate::files::Readable {
    what: "a model",
    filter: "Models",
    extensions: &EXTENSIONS,
    most: |file_name| {
        most_bytes(
            std::path::Path::new(file_name).extension().and_then(|of| of.to_str()).unwrap_or(""),
        )
    },
};

/// How many of its own voxels a mesh's preview is across its longest
/// side: enough to see what it is in a picture and while it is dragged.
const PREVIEW_ACROSS: f32 = 96.0;

/// How many exemplars are remembered as refused.
const MOST_REFUSALS: usize = 1024;

/// A model an insert brush holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    /// One of the five shapes that come with the application.
    BuiltIn(Form),
    /// One kept in the library, by its name there.
    Kept(MapName),
}

impl Model {
    /// What it is called: on its picture's tip, and in a brush file.
    pub(super) fn label(&self) -> &str {
        match self {
            Model::BuiltIn(form) => form.label(),
            Model::Kept(name) => name.as_str(),
        }
    }

    /// The model a brush file's `model:` names: a shape that comes with the
    /// application if it is called that, in any capitals, and one kept in
    /// the library if not, exactly as written.
    ///
    /// **A later stage names a model by its hash as well** (issue 215, stage
    /// 4), after its name: `model:Spur gear @9f86d081...`. A name cannot hold
    /// an `@` ([`MapName::new`]), so the two never run together, and this
    /// stage reads such a line and finds the model by its name.
    pub(super) fn named(text: &str) -> Option<Self> {
        let name = text.split_once('@').map_or(text, |(name, _)| name).trim();
        if let Some(BuiltInItem::Shape(form)) = library::built_in(library::Kind::Shape, name) {
            return Some(Model::BuiltIn(form));
        }
        MapName::new(name).filter(|kept| kept.as_str() == name).map(Model::Kept)
    }

    /// What a brush that adds holds in hand for this model.
    pub(super) fn kind(self) -> Kind {
        match self {
            Model::BuiltIn(form) => Kind::Shape(form),
            Model::Kept(name) => Kind::Model(name),
        }
    }

    /// The model a brush that adds holds in hand, if it holds one.
    pub(super) fn of_kind(kind: Kind) -> Option<Self> {
        match kind {
            Kind::Shape(form) => Some(Model::BuiltIn(form)),
            Kind::Model(name) => Some(Model::Kept(name)),
            _ => None,
        }
    }
}

/// The five shapes that come with the application: what *Simple shapes*
/// holds, in the order the buttons had them.
pub(super) fn simple_shapes() -> Vec<Model> {
    Form::ALL.into_iter().map(Model::BuiltIn).collect()
}

/// Why an exemplar of `bytes` called `name`, whose file ends in
/// `extension`, may not be kept, if it is too big to be: its size and the
/// limit, as the status line says them.
pub(super) fn too_big(name: &str, bytes: u64, extension: &str) -> Option<String> {
    let refused = crate::files::within(name, bytes, most_bytes(extension), READABLE.what).err();
    refused.map(|refused| refused.to_string())
}

/// The most bytes an exemplar whose file ends in `extension` may be.
pub(super) fn most_bytes(extension: &str) -> u64 {
    if extension.eq_ignore_ascii_case(HANI) { MOST_BYTES } else { MOST_MESH_BYTES }
}

/// The exemplar of a body of the sculpt: a `.hani` of its shape alone, at
/// its own voxel, standing where it stands. Written under the memory
/// ceiling, `ceiling` bytes, as a save is.
#[debug_ensures(ret.as_ref().is_err() || ret.as_ref().is_ok_and(|bytes| !bytes.is_empty()))]
pub(super) fn exemplar_of_body(volume: &Volume, ceiling: u64) -> Result<Vec<u8>, String> {
    let doc = hani_core::Document::from_volume(volume.shape_only());
    let mut bytes = Vec::new();
    let state = hani_core::project::ProjectState::default();
    hani_core::project::write_under(&mut bytes, &doc, &state, ceiling).map_err(|why| {
        format!("the body could not be written as a model: {}", super::refused_project::words(&why))
    })?;
    Ok(bytes)
}

/// Keep the exemplar `bytes`, whose file ends in `extension`, as a model
/// called as nearly `name` as can be, and say what it is called.
///
/// Bytes the library has already are the model they were, under the name
/// they have. A name that another model has, or that is the name of a shape
/// that comes with the application, is not taken from it: a number is put
/// after it, so that no brush that names the other model finds this one.
#[debug_requires(!extension.is_empty())]
#[debug_ensures(
    ret.as_ref().is_err()
        || ret.as_ref().is_ok_and(|kept| library.find(library::Kind::Shape, *kept).map(|item| item.hash) == Some(Hash::of(bytes))),
    "the name handed back finds the bytes that were kept"
)]
pub(super) fn keep_in(
    library: &mut Library,
    name: &str,
    bytes: &[u8],
    extension: &str,
) -> Result<MapName, String> {
    let extension = extension.to_ascii_lowercase();
    if !EXTENSIONS.contains(&extension.as_str()) {
        return Err(format!("a .{extension} file cannot be a model"));
    }
    let base = MapName::new(name).or_else(|| MapName::new("Model")).expect("a name");
    if let Some(why) = too_big(base.as_str(), bytes.len() as u64, &extension) {
        return Err(why);
    }
    let hash = Hash::of(bytes);
    let free = (1..1000)
        .filter_map(|count| {
            if count == 1 {
                Some(base)
            } else {
                MapName::new(&format!("{} {count}", base.as_str()))
            }
        })
        .find(|candidate| {
            library::refused(library::Kind::Shape, candidate.as_str()).is_none()
                && library
                    .find(library::Kind::Shape, *candidate)
                    .is_none_or(|item| item.hash == hash)
        })
        .ok_or_else(|| format!("no free name for {} among the models", base.as_str()))?;
    library.take_in(library::Kind::Shape, free, bytes, &extension).map(|taken| taken.label)
}

/// [`keep_in`] the application's library.
pub(super) fn keep(name: &str, bytes: &[u8], extension: &str) -> Result<MapName, String> {
    keep_in(&mut library::library(), name, bytes, extension)
}

/// Read a file to be a model: refused if it is not a kind that can be one,
/// too big, or not what it says it is, and kept if it is. What it is
/// called is its file's name without the extension.
pub(super) fn keep_file(file_name: &str, bytes: &[u8], room: ReadRoom) -> Result<MapName, String> {
    let path = Path::new(file_name);
    let extension =
        path.extension().map(|extension| extension.to_string_lossy().to_ascii_lowercase());
    let Some(extension) = extension.filter(|extension| EXTENSIONS.contains(&extension.as_str()))
    else {
        let file_name = crate::files::shown(file_name);
        return Err(format!("{file_name} is not an OBJ, STL, 3MF or HaniSculpt file"));
    };
    let stem = path.file_stem().map_or("Model".into(), |stem| stem.to_string_lossy());
    if let Some(why) = too_big(&stem, bytes.len() as u64, &extension) {
        return Err(why);
    }
    // Read through once now, so that a file that is not what it says is
    // refused here and not the first time it is set down. Nothing of what
    // is read is kept.
    let preview = make(bytes, &extension, Fineness::Preview, room, Progress::default().whole())
        .map_err(|refused| format!("{}: {}", crate::files::shown(file_name), refused.why))?
        .expect("nobody stops it");
    let kept = keep(&stem, bytes, &extension)?;
    // What was read is what its first use makes, and is held as that. If the
    // same bytes were refused before, for want of memory, they are not now.
    let field = extension == HANI;
    let fineness = (!field).then(|| fineness_bits(Fineness::Preview));
    let key = Key { hash: Hash::of(bytes), fineness };
    refusals().remove(&key.hash);
    made().put(key, Arc::new(Ready { key: Some(key), ..preview }));
    Ok(kept)
}

/// Call the model `from` is `to`. `from` goes on finding it, so a brush
/// file that named it does; `to` may not be another model's.
pub(super) fn rename(from: MapName, to: &str) -> Result<MapName, String> {
    let to = MapName::new(to).ok_or_else(|| "give the model a name".to_string())?;
    library::library().rename(library::Kind::Shape, from, to)?;
    Ok(to)
}

/// How finely a model made from a mesh is made a field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Fineness {
    /// For its picture and while it is dragged: [`PREVIEW_ACROSS`] of its
    /// own voxels across its longest side.
    Preview,
    /// One voxel this many of its own millimetres across.
    Voxel(f32),
}

/// A model made ready to set down: its field, and the box of its surface
/// that [`hani_core::solid::Lent`] asks for.
pub struct Ready {
    pub volume: Volume,
    pub extent: (Vec3, Vec3),
    /// Made from a mesh, and so made again at the fineness a set-down
    /// needs; a field is the field it was kept as.
    pub meshed: bool,
    /// Which making this is, one number each, for what is drawn of it to
    /// be drawn again when another is in hand.
    pub serial: u64,
    /// What the project a field was kept as is charged (`app/ceiling.rs`), and
    /// 0 for a model made from a mesh and for a body lent, which are held to no
    /// ceiling.
    charged: u64,
    /// What it is kept under. Nothing for a body lent.
    key: Option<Key>,
}

/// Two are one if they are the same making: a message holds one.
impl PartialEq for Ready {
    fn eq(&self, other: &Self) -> bool {
        self.serial == other.serial
    }
}

/// Without its field, which is no reading.
impl std::fmt::Debug for Ready {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { extent, meshed, serial, charged, key, volume: _ } = self;
        f.debug_struct("Ready")
            .field("extent", extent)
            .field("meshed", meshed)
            .field("serial", serial)
            .field("charged", charged)
            .field("key", key)
            .finish_non_exhaustive()
    }
}

impl Ready {
    /// `volume`, made ready, or nothing when it has no surface to set down.
    pub(super) fn of(volume: Volume, meshed: bool) -> Option<Self> {
        static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let extent = volume.surface_bounds()?;
        let serial = SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Some(Self { volume, extent, meshed, serial, charged: 0, key: None })
    }

    /// What it takes in memory, in bytes.
    fn bytes(&self) -> usize {
        self.volume.stats().resident_bytes
    }

    /// Whether this is what is kept under `key`, and `ceiling` holds it.
    fn is_for(&self, key: &Key, ceiling: u64) -> bool {
        self.key.as_ref() == Some(key) && self.charged <= ceiling
    }

    /// Whether this is still what the drag of the model kept as `name` is of,
    /// under `ceiling`.
    pub(super) fn is_still(&self, name: MapName, ceiling: u64) -> bool {
        preview_key(name).is_some_and(|key| self.is_for(&key, ceiling))
    }

    /// The fineness that sets this model down `half` from its middle, as
    /// `Lent::on` sizes it, with one of its own voxels to each `voxel` of
    /// the document.
    #[debug_requires(half > 0.0 && voxel > 0.0)]
    pub(super) fn fineness_for(&self, half: f32, voxel: f32) -> Fineness {
        let band = Vec3::splat((hani_core::OUTSIDE - 0.5) * self.volume.voxel_size());
        let radius = ((self.extent.1 - band) - (self.extent.0 + band)).length() * 0.5;
        Fineness::Voxel(voxel * radius / half)
    }
}

/// What a made model is kept under: the exemplar's hash, and the fineness
/// for one made from a mesh (nothing for a field, which is made one way).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    hash: Hash,
    fineness: Option<u32>,
}

/// What has been made, by what it was made from. One for the application and
/// not `Hani`'s: it is made on threads that have no `Hani`, and asked for by
/// functions that have none. One of more than the bound by itself is given to
/// who asked and not kept: what is in hand holds its own (`AddState::lent`).
fn made() -> &'static Cache<Key, Arc<Ready>> {
    static MADE: LazyLock<Cache<Key, Arc<Ready>>> =
        LazyLock::new(|| Cache::of_bytes(bounds::HERE.models, |ready| ready.bytes()));
    &MADE
}

/// Throw away everything that was made, and what was refused. Nothing breaks:
/// what is wanted again is made again from its exemplar.
pub(super) fn forget_made() {
    made().clear();
    refusals().clear();
}

/// How many finenesses the mesh of `hash` is kept made at: the drag's, and
/// those it was set down at.
#[cfg(test)]
pub(super) fn made_at(hash: Hash) -> (usize, usize) {
    let of_it: Vec<Key> = made().keys().into_iter().filter(|key| key.hash == hash).collect();
    let drags = of_it.iter().filter(|key| key.fineness == Some(0)).count();
    (drags, of_it.len() - drags)
}

/// What the models kept come to, in bytes.
#[cfg(test)]
pub(super) fn weight() -> usize {
    made().weight()
}

/// Let what was made go, for the memory. What was refused stays known.
/// Says how many bytes came free: not those of the one in hand, or of one being
/// set down.
pub(super) fn let_go() -> usize {
    made().let_go(Ready::bytes)
}

/// Whether the model whose exemplar is `hash` has been made at
/// `fineness`, for the tests.
#[cfg(test)]
pub(super) fn is_made(hash: Hash, fineness: Option<Fineness>) -> bool {
    let key = Key { hash, fineness: fineness.map(fineness_bits) };
    made().holds_if(&key, |_| true)
}

fn fineness_bits(fineness: Fineness) -> u32 {
    match fineness {
        Fineness::Preview => 0,
        Fineness::Voxel(voxel) => voxel.to_bits(),
    }
}

/// The model kept as `name`, made ready at `fineness`: from what was made
/// before at exactly that fineness, or from its exemplar. A field kept as
/// a project is held to `room` as a file opened is (`Hani::read_room`), and
/// refused with its words. One made before is handed back whatever the
/// machine can spare now: its memory is taken already.
pub(super) fn ready(
    name: MapName,
    fineness: Fineness,
    room: ReadRoom,
) -> Result<Arc<Ready>, String> {
    let made = made_ready(name, fineness, room, Progress::default().whole());
    made.map(|made| made.expect("nobody stops it")).map_err(|refused| refused.why)
}

/// What a picture of a model is asked for with: the room for one kept as a
/// project, and whether a model that is not ready is made so beside the window
/// (`app/making.rs`) and not here.
#[derive(Debug, Clone)]
pub(super) struct Asking {
    pub room: ReadRoom,
    pub beside: bool,
    /// One that who asks holds, and that may be too large to be kept.
    pub holding: Option<Arc<Ready>>,
}

/// Made here, where it is asked for.
impl From<ReadRoom> for Asking {
    fn from(room: ReadRoom) -> Self {
        Self { room, beside: false, holding: None }
    }
}

/// Why a picture is without its model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Without {
    /// It is not made ready yet.
    NotYet(MapName),
    /// It was refused for want of memory, held to this many bytes.
    Room(u64),
    /// It was refused for anything else, or is gone.
    ForGood,
}

impl Without {
    /// Whether the picture would be another now.
    pub(super) fn is_over(self, asking: &Asking) -> bool {
        match self {
            Without::NotYet(name) => !is_yet_to_be_made(name, asking),
            Without::Room(limit) => asking.room.is_more_than(limit),
            Without::ForGood => false,
        }
    }
}

/// The exemplars that could not be made ready, each with the bytes it was held
/// to where it was refused for want of memory. One forgotten is read once more.
fn refusals() -> &'static Cache<Hash, Option<u64>> {
    static REFUSED: LazyLock<Cache<Hash, Option<u64>>> =
        LazyLock::new(|| Cache::of_count(MOST_REFUSALS));
    &REFUSED
}

/// Why a picture of the exemplar `hash` is not to be asked for again, if it was
/// refused: until there is more room ([`ReadRoom::is_more_than`]) where that
/// was why (issue 824).
fn was_refused(hash: Hash, room: ReadRoom) -> Option<Without> {
    match refusals().get(&hash)? {
        Some(limit) if room.is_more_than(limit) => None,
        Some(limit) => Some(Without::Room(limit)),
        None => Some(Without::ForGood),
    }
}

/// The key a model is made ready under for the drag and for its picture.
fn preview_key(name: MapName) -> Option<Key> {
    let library = library::library();
    let item = library.find(library::Kind::Shape, name)?;
    let fineness = (item.extension != HANI).then(|| fineness_bits(Fineness::Preview));
    Some(Key { hash: item.hash, fineness })
}

/// What is ready under `key`, held by who asks or kept, where the ceiling holds
/// it: a field read under a higher ceiling is not handed out under a lower
/// (issue 557), and is kept once, whatever ceilings it has been read under
/// (issue 607).
fn at_hand(key: &Key, asking: &Asking) -> Option<Arc<Ready>> {
    let ceiling = asking.room.ceiling();
    let holding = asking.holding.as_ref().filter(|ready| ready.is_for(key, ceiling));
    holding.cloned().or_else(|| made().get_if(key, |ready| ready.charged <= ceiling))
}

/// The model kept as `name`, if it is ready for the drag.
pub(super) fn held(name: MapName, asking: &Asking) -> Option<Arc<Ready>> {
    at_hand(&preview_key(name)?, asking)
}

/// Whether the model kept as `name` is neither ready for its picture nor known
/// not to be possible.
pub(super) fn is_yet_to_be_made(name: MapName, asking: &Asking) -> bool {
    let Some(key) = preview_key(name) else {
        return false;
    };
    let ceiling = asking.room.ceiling();
    let holding = asking.holding.as_ref().is_some_and(|ready| ready.is_for(&key, ceiling));
    !holding
        && was_refused(key.hash, asking.room).is_none()
        && !made().holds_if(&key, |ready| ready.charged <= ceiling)
}

/// The model kept as `name`, for a picture of it, which is drawn again and
/// again: one that was refused is not read again for each.
pub(super) fn ready_to_picture(name: MapName, asking: &Asking) -> Result<Arc<Ready>, Without> {
    let Some(key) = preview_key(name) else {
        return Err(Without::ForGood);
    };
    if let Some(why) = was_refused(key.hash, asking.room) {
        return Err(why);
    }
    if let Some(ready) = at_hand(&key, asking) {
        return Ok(ready);
    }
    if asking.beside {
        return Err(Without::NotYet(name));
    }
    ready(name, Fineness::Preview, asking.room)
        .map_err(|_| was_refused(key.hash, asking.room).unwrap_or(Without::ForGood))
}

/// Why a model was not made ready.
#[derive(Debug)]
pub(super) struct NotReady {
    pub(super) why: String,
    /// The bytes it was held to, where it was refused for want of memory.
    limit: Option<u64>,
}

impl From<String> for NotReady {
    fn from(why: String) -> Self {
        Self { why, limit: None }
    }
}

/// [`ready`], telling how far it is. `None` if it was stopped.
pub(super) fn made_ready(
    name: MapName,
    fineness: Fineness,
    room: ReadRoom,
    stretch: Stretch<'_>,
) -> Result<Option<Arc<Ready>>, NotReady> {
    let (located, extension) = {
        let library = library::library();
        let item = library
            .find(library::Kind::Shape, name)
            .ok_or_else(|| format!("there is no model called {} in the library", name.as_str()))?;
        let extension = item.extension.clone();
        let located = library
            .locate(library::Kind::Shape, name)
            .ok_or_else(|| format!("the model {} has nothing kept", name.as_str()))?;
        (located, extension)
    };
    let field = extension == HANI;
    let key = Key { hash: located.hash, fineness: (!field).then(|| fineness_bits(fineness)) };
    if let Some(ready) = made().get_if(&key, |ready| ready.charged <= room.ceiling()) {
        return Ok(Some(ready));
    }
    let bytes = located.bytes().inspect_err(|_| {
        // Gone or changed on the disk: a picture does not read it again at every
        // drawing. Taken in hand it is, and so once the brushes are read again.
        refusals().put(located.hash, None);
    })?;
    let ready = match make(&bytes, &extension, fineness, room, stretch) {
        Ok(Some(ready)) => Arc::new(Ready { key: Some(key), ..ready }),
        Ok(None) => return Ok(None),
        Err(refused) => {
            // Of the exemplar, and not of one size: a thin model that a drag
            // made too small has its picture still.
            if field || fineness == Fineness::Preview {
                refusals().put(located.hash, refused.limit);
            }
            return Err(refused);
        }
    };
    refusals().remove(&located.hash);
    Ok(Some(made().keep(key, ready)))
}

/// Make an exemplar the field that is set down. `None` if it was stopped.
fn make(
    bytes: &[u8],
    extension: &str,
    fineness: Fineness,
    room: ReadRoom,
    stretch: Stretch<'_>,
) -> Result<Option<Ready>, NotReady> {
    if extension == HANI {
        let (mut doc, _) = room
            .read(&mut &bytes[..], Some(bytes.len() as u64))
            .map_err(|refused| NotReady { why: refused.words(), limit: refused.limit() })?;
        let bodies = doc.body_count();
        if bodies != 1 {
            return Err(format!("it holds {bodies} bodies, and a model is one").into());
        }
        let charged = hani_core::project::charged(&doc);
        let voxel = doc.voxel_size();
        let volume = std::mem::replace(doc.active_volume_mut(), Volume::new(voxel));
        return Ready::of(volume.shape_only(), false)
            .map(|ready| Some(Ready { charged, ..ready }))
            .ok_or_else(|| "it has nothing in it to set down".to_string().into());
    }
    let mesh = hani_core::import::read_named(Path::new(&format!("model.{extension}")), bytes)
        .map_err(|why| super::refused_mesh::words(&why))?;
    if stretch.is_stopped() {
        return Ok(None);
    }
    let (low, high) =
        mesh.positions.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), at| {
            (low.min(*at), high.max(*at))
        });
    let longest = (high - low).max_element();
    if !longest.is_finite() || longest <= 0.0 {
        return Err("it has nothing in it to set down".to_string().into());
    }
    let voxel = match fineness {
        Fineness::Preview => longest / PREVIEW_ACROSS,
        Fineness::Voxel(voxel) => voxel,
    };
    if !voxel.is_finite() || voxel <= 0.0 {
        return Err("it cannot be made at that size".to_string().into());
    }
    let options = hani_core::voxelise::VoxeliseOptions {
        // Its size is the drag's, so a mesh in metres or inches is as good
        // as one in millimetres, and made at the voxel asked for.
        refit_if_implausible: false,
        refine_to_resolve: false,
        ..hani_core::voxelise::VoxeliseOptions::at(voxel)
    };
    let made = hani_core::voxelise::voxelise_telling(&mesh, &options, stretch)
        .map_err(|why| super::refused_mesh::words(&why))?;
    let Some((volume, _)) = made else {
        return Ok(None);
    };
    let ready = Ready::of(volume, true);
    ready.map(Some).ok_or_else(|| "it has nothing in it to set down".to_string().into())
}

#[cfg(test)]
pub(super) mod tests;
