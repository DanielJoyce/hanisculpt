// SPDX-License-Identifier: AGPL-3.0-only

//! Boolean groups: a folder whose children are combined, top to bottom, into
//! one solid. `docs/BOOLEANS.md` is the design.
//!
//! A folder that **combines** reads its shown children as operands: the
//! first is the base, and each after it is added to, cut from or kept with
//! the result so far by its own [`BoolOp`]. A child that is a folder stands
//! for its own shape: a combining folder for its result, a plain one for the
//! union of what it holds. Hidden children are left out, which is how a cut
//! is tried with and without.
//!
//! Every body shares one lattice, so each operation is a pointwise `min` or
//! `max` of two fields, and a brick of a result depends on that brick of
//! each operand and on nothing else. The results are kept here, built whole
//! when the arrangement changes (which rows, in what order, shown or not,
//! with what operation) and a brick at a time when an operand's bricks do.
//! They are not saved: the arrangement is, in a section of its own
//! (`project.rs`), and a result is built again from it on load.
//!
//! What `body.rs` holds for this: one field on [`Document`], its value in
//! the two constructors, a line at the end of [`Document::take_dirty`], and
//! a fallback in the mesher's lookup so that a result is meshed as a body
//! is. `undo.rs` has one change, [`Change::Boolean`].

use std::hash::{Hash, Hasher};

use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHasher};

use crate::body::{Document, Node, NodeId};
use crate::brick::{BRICK_DIM, BRICK_VOXELS, Brick, BrickCoord, INSIDE, OUTSIDE};
use crate::undo::Change;
use crate::volume::Volume;

mod contact;
#[cfg(test)]
mod fold_tests;

/// The tag of the file's section that holds the boolean groups.
pub const TAG: &[u8; 8] = b"HANBOOLS";

/// The most a section can hold: a count and five bytes a row.
pub const MOST_SECTION_BYTES: u64 = 4 + 5 * crate::body::MAX_NODES as u64;

/// The section for a document: for each row whose state is not the default,
/// its place in the table (u32 LE) and one byte, bit 0 set where it
/// combines and bits 1 and 2 its operation. `None` where no row has a
/// state, so that a document without boolean groups gains no byte.
pub(crate) fn encode(doc: &Document) -> Option<Vec<u8>> {
    let rows: Vec<(u32, u8)> = doc
        .nodes()
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            let state = doc.bool_state(node.id);
            (state != BoolState::default()).then(|| {
                let blend = state.blend.min(MOST_BLEND_HALVES) << 3;
                (index as u32, u8::from(state.combines) | (state.op.code() << 1) | blend)
            })
        })
        .collect();
    if rows.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(4 + rows.len() * 5);
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    for (index, flags) in rows {
        out.extend_from_slice(&index.to_le_bytes());
        out.push(flags);
    }
    Some(out)
}

/// The section read back, for a table of `rows` rows: each row's place and
/// state. Forgiving, as the other tagged sections are: a row out of range or
/// a byte that names no operation is passed over, and a section cut short
/// gives what it holds.
pub(crate) fn decode(bytes: &[u8], rows: usize) -> Vec<(usize, BoolState)> {
    let Some((count, mut rest)) = bytes.split_first_chunk::<4>() else {
        return Vec::new();
    };
    let count = u32::from_le_bytes(*count) as usize;
    let mut out = Vec::new();
    for _ in 0..count.min(crate::body::MAX_NODES) {
        let Some((index, after)) = rest.split_first_chunk::<4>() else {
            break;
        };
        let Some((flags, after)) = after.split_first() else {
            break;
        };
        rest = after;
        let index = u32::from_le_bytes(*index) as usize;
        let Some(op) = BoolOp::from_code((flags >> 1) & 0b11) else {
            continue;
        };
        if index < rows {
            let blend = (flags >> 3).min(MOST_BLEND_HALVES);
            out.push((index, BoolState { combines: flags & 1 == 1, op, blend }));
        }
    }
    out
}

/// How a row joins the result of the rows above it, in a combining folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BoolOp {
    /// Union: the row's solid is added.
    #[default]
    Add,
    /// Difference: the row's solid is taken away.
    Cut,
    /// Intersection: only what is also inside the row is kept.
    Keep,
}

impl BoolOp {
    pub const ALL: [BoolOp; 3] = [BoolOp::Add, BoolOp::Cut, BoolOp::Keep];

    pub fn label(self) -> &'static str {
        match self {
            BoolOp::Add => "Add",
            BoolOp::Cut => "Cut",
            BoolOp::Keep => "Keep",
        }
    }

    /// The sign the list and the formula show.
    pub fn symbol(self) -> &'static str {
        match self {
            BoolOp::Add => "+",
            BoolOp::Cut => "\u{2212}",
            BoolOp::Keep => "\u{2229}",
        }
    }

    /// The one after this, for a chip pressed in turn.
    pub fn next(self) -> Self {
        match self {
            BoolOp::Add => BoolOp::Cut,
            BoolOp::Cut => BoolOp::Keep,
            BoolOp::Keep => BoolOp::Add,
        }
    }

    /// [`BoolOp::apply`] with the join softened over `soft` voxels, by as
    /// much as `weight` says: the polynomial smooth minimum (or maximum),
    /// which leaves the result as it was where the two are further apart
    /// than `soft` and fills the crease, or rounds the cut's edge, where
    /// they are nearer. `soft` or `weight` of nought is the hard join
    /// exactly.
    ///
    /// **The weight is where the two surfaces meet** (`combine/contact.rs`):
    /// nought wherever they do not meet nearby, which is how two shapes
    /// that do not touch are left as a hard join leaves them. Without it,
    /// two shapes a voxel apart were bridged and shapes up to three apart
    /// bulged toward each other: found by the maintainer on 2026-11-29
    /// (issue 240), "like the other meshes have a force field. Doesn't even
    /// have to touch". The softening can change by no more than
    /// `soft / 4` for a change of one in the weight.
    ///
    /// **Where either is past the end of its band the join is hard.** A
    /// field says how far only within the band; past it, it says
    /// [`OUTSIDE`] and means "at least this far". Taken for a distance, that
    /// made every voxel of a body within `soft` of the end of its own band
    /// "near" an operand that was nowhere near it: a soft add of a small
    /// shape lowered the outer band of the WHOLE body it was added to, by
    /// up to a quarter of `soft`, and that is where a surface's shading is
    /// read from. Found by the maintainer on 2026-11-28, on a shape set
    /// down in Sculpt with a soft join: the body it was set on looked
    /// "resampled", with "alias sampling artifacts". So the softening
    /// fades out over the last [`FADE`] of the band, to nothing where
    /// either is at its end.
    #[inline]
    pub fn apply_soft(self, so_far: f32, operand: f32, soft: f32, weight: f32) -> f32 {
        if soft <= 0.0 || weight <= 0.0 {
            return self.apply(so_far, operand);
        }
        let weight = weight.min(1.0);
        let smooth_min = |a: f32, b: f32| {
            let h = (soft - (a - b).abs()).max(0.0) / soft;
            // How much of a distance the further of the two still is.
            let known = ((OUTSIDE - a.max(b)) / FADE).clamp(0.0, 1.0);
            a.min(b) - weight * known * h * h * soft * 0.25
        };
        let value = match self {
            BoolOp::Add => smooth_min(so_far, operand),
            BoolOp::Cut => -smooth_min(-so_far, operand),
            BoolOp::Keep => -smooth_min(-so_far, -operand),
        };
        value.clamp(INSIDE, OUTSIDE)
    }

    /// The result so far and an operand, to the new result, at one voxel.
    #[inline]
    pub fn apply(self, so_far: f32, operand: f32) -> f32 {
        match self {
            BoolOp::Add => so_far.min(operand),
            BoolOp::Cut => so_far.max(-operand),
            BoolOp::Keep => so_far.max(operand),
        }
    }

    pub(crate) fn code(self) -> u8 {
        match self {
            BoolOp::Add => 0,
            BoolOp::Cut => 1,
            BoolOp::Keep => 2,
        }
    }

    pub(crate) fn from_code(code: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|op| op.code() == code)
    }
}

/// One row's boolean state: whether it combines its children (a folder
/// only), and how it joins the rows above it in a combining parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct BoolState {
    pub combines: bool,
    pub op: BoolOp,
    /// How soft the row's join is, in half voxels, up to
    /// [`MOST_BLEND_HALVES`]: nought a hard join.
    pub blend: u8,
}

/// Over how much of the end of the band a soft join fades to a hard one, in
/// voxels. See [`BoolOp::apply_soft`].
const FADE: f32 = 1.0;

/// The softest a row's join can be, in half voxels: the narrow band, past
/// which a fillet worked out voxel by voxel is clipped by the band.
pub const MOST_BLEND_HALVES: u8 = (crate::brick::NARROW_BAND * 2.0) as u8;

impl BoolState {
    /// The join's softness in voxels.
    pub fn blend_voxels(self) -> f32 {
        f32::from(self.blend.min(MOST_BLEND_HALVES)) * 0.5
    }
}

/// The document's boolean arrangement and the results built from it.
#[derive(Default)]
pub struct Booleans {
    /// Only rows whose state is not the default.
    states: FxHashMap<NodeId, BoolState>,
    /// One per combining folder, built from the arrangement.
    results: FxHashMap<NodeId, Volume>,
    /// The arrangement the results were built for.
    built_for: Option<u64>,
}

/// A brick of a shape being worked out: one value, or every voxel's.
enum Tile {
    Uniform(f32),
    Dense(Box<[f32; BRICK_VOXELS]>),
}

impl Tile {
    fn of(brick: Option<&Brick>) -> TileView<'_> {
        match brick {
            None => TileView::Uniform(OUTSIDE),
            Some(Brick::Uniform(value)) => TileView::Uniform(*value),
            Some(Brick::Dense(data)) => TileView::Dense(data),
        }
    }

    fn view(&self) -> TileView<'_> {
        match self {
            Tile::Uniform(value) => TileView::Uniform(*value),
            Tile::Dense(data) => TileView::Dense(data),
        }
    }

    /// A tile of its own holding what `view` holds.
    fn owned(view: TileView<'_>) -> Self {
        match view {
            TileView::Uniform(value) => Tile::Uniform(value),
            TileView::Dense(data) => Tile::Dense(Box::new(*data)),
        }
    }

    /// `self = op(self, operand)`, voxel by voxel: the hard join. A soft one
    /// needs the bricks round this one, and is `contact::soft_step`.
    fn apply(&mut self, op: BoolOp, operand: TileView<'_>) {
        match (&mut *self, operand) {
            (Tile::Uniform(held), TileView::Uniform(value)) => {
                *held = op.apply(*held, value);
            }
            (Tile::Uniform(held), TileView::Dense(data)) => {
                let held = *held;
                let mut out = Box::new([0.0; BRICK_VOXELS]);
                for (out, value) in out.iter_mut().zip(data.iter()) {
                    *out = op.apply(held, *value);
                }
                *self = Tile::Dense(out);
            }
            (Tile::Dense(held), TileView::Uniform(value)) => {
                for held in held.iter_mut() {
                    *held = op.apply(*held, value);
                }
            }
            (Tile::Dense(held), TileView::Dense(data)) => {
                for (held, value) in held.iter_mut().zip(data.iter()) {
                    *held = op.apply(*held, *value);
                }
            }
        }
        self.settle();
    }

    /// A dense tile that holds one saturated value throughout is that value.
    fn settle(&mut self) {
        if let Tile::Dense(data) = self {
            let first = data[0];
            if (first >= OUTSIDE || first <= INSIDE) && data.iter().all(|value| *value == first) {
                *self = Tile::Uniform(first);
            }
        }
    }

    /// As a brick, or nothing where it is all outside.
    fn into_brick(self) -> Option<Brick> {
        match self {
            Tile::Uniform(value) if value >= OUTSIDE => None,
            Tile::Uniform(value) => Some(Brick::Uniform(value)),
            Tile::Dense(data) => Some(Brick::Dense(data)),
        }
    }
}

#[derive(Clone, Copy)]
enum TileView<'a> {
    Uniform(f32),
    Dense(&'a [f32; BRICK_VOXELS]),
}

/// Why a boolean group was not baked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BakeRefusal {
    /// The row is not a folder that combines.
    NotBoolean,
    /// A row inside it is hidden, and would be lost or left out.
    Hidden,
    /// There is nothing in it.
    Empty,
}

impl Document {
    /// A row's boolean state; the default for a row that has none.
    pub fn bool_state(&self, id: NodeId) -> BoolState {
        self.booleans.states.get(&id).copied().unwrap_or_default()
    }

    /// Whether a row is a folder that combines its children.
    pub fn combines(&self, id: NodeId) -> bool {
        self.bool_state(id).combines && self.node(id).is_some_and(|node| !node.is_body())
    }

    /// Set a row's boolean state, and the change that puts it back; `None`
    /// when nothing changes, the row is not here, or a body is asked to
    /// combine.
    pub fn set_bool_state(&mut self, id: NodeId, state: BoolState) -> Option<Change> {
        let node = self.node(id)?;
        if state.combines && node.is_body() {
            return None;
        }
        let before = self.bool_state(id);
        if before == state {
            return None;
        }
        self.put_bool_state(id, state);
        Some(Change::Boolean { id, state: before })
    }

    /// Put a state in place and hand back the one it replaces. The one
    /// writer: a default state is not kept, so the map holds only what the
    /// file has to say.
    pub(crate) fn put_bool_state(&mut self, id: NodeId, state: BoolState) -> BoolState {
        let before = if state == BoolState::default() {
            self.booleans.states.remove(&id)
        } else {
            self.booleans.states.insert(id, state)
        };
        before.unwrap_or_default()
    }

    /// The combining folder a row is an operand of: its parent, when that
    /// combines.
    pub fn combining_parent(&self, id: NodeId) -> Option<NodeId> {
        self.parent_of(id).filter(|parent| self.combines(*parent))
    }

    /// Every combining folder a row is inside, the nearest first.
    pub fn combining_ancestors(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut at = self.parent_of(id);
        while let Some(folder) = at {
            if self.combines(folder) {
                out.push(folder);
            }
            at = self.parent_of(folder);
        }
        out
    }

    /// Whether a row is drawn only through a combining folder's result.
    pub fn inside_boolean(&self, id: NodeId) -> bool {
        !self.combining_ancestors(id).is_empty()
    }

    /// A folder's direct children, in order.
    pub fn children_of(&self, folder: NodeId) -> Vec<NodeId> {
        let Some(at) = self.index_of(folder) else {
            return Vec::new();
        };
        let depth = self.nodes()[at].depth();
        self.nodes()[at + 1..]
            .iter()
            .take_while(|node| node.depth() > depth)
            .filter(|node| node.depth() == depth + 1)
            .map(|node| node.id)
            .collect()
    }

    /// A combining folder's operands, in order, each with the operation it
    /// joins by: the shown children, the first of them the base, whose
    /// operation is [`BoolOp::Add`] whatever its row says.
    pub fn operands(&self, folder: NodeId) -> Vec<(NodeId, BoolOp)> {
        let mut out: Vec<(NodeId, BoolOp)> = self
            .children_of(folder)
            .into_iter()
            .filter(|id| self.node(*id).is_some_and(|node| node.visible))
            .map(|id| (id, self.bool_state(id).op))
            .collect();
        if let Some(first) = out.first_mut() {
            first.1 = BoolOp::Add;
        }
        out
    }

    /// A combining folder's result, as last built.
    pub fn boolean_result(&self, folder: NodeId) -> Option<&Volume> {
        self.booleans.results.get(&folder)
    }

    /// The fold written out by names with every bracket, as
    /// `((Body 1 − Hole) + Boss)`; a folder among the operands in brackets
    /// of its own.
    pub fn boolean_formula(&self, folder: NodeId) -> Option<String> {
        if !self.combines(folder) {
            return None;
        }
        Some(self.formula_of(folder))
    }

    fn formula_of(&self, id: NodeId) -> String {
        let Some(node) = self.node(id) else {
            return String::new();
        };
        if node.is_body() {
            return node.name.clone();
        }
        if !self.combines(id) {
            let names: Vec<String> = self
                .children_of(id)
                .into_iter()
                .filter(|child| self.node(*child).is_some_and(|node| node.visible))
                .map(|child| self.formula_of(child))
                .collect();
            return format!("({})", names.join(" + "));
        }
        let mut out = String::new();
        for (index, (operand, op)) in self.operands(id).into_iter().enumerate() {
            let named = self.formula_of(operand);
            out = if index == 0 { named } else { format!("({out} {} {named})", op.symbol()) };
        }
        out
    }

    /// The arrangement the results depend on: the rows, their places and
    /// eyes, and their boolean states.
    fn boolean_signature(&self) -> u64 {
        let mut hasher = FxHasher::default();
        for node in self.nodes() {
            (node.id, node.depth(), node.is_body(), node.visible).hash(&mut hasher);
            self.bool_state(node.id).hash(&mut hasher);
        }
        hasher.finish()
    }

    /// Whether the arrangement has changed since the results were built, so
    /// that the next [`Document::take_dirty`] builds them again.
    ///
    /// A document with no combining folder and no result left over is never
    /// stale: adding or moving a row of one changes the hash, and must not
    /// cost a remesh nobody asked for.
    pub fn booleans_stale(&self) -> bool {
        self.has_booleans() && self.booleans.built_for != Some(self.boolean_signature())
    }

    /// Whether any folder combines, or a result is still held.
    fn has_booleans(&self) -> bool {
        !self.booleans.results.is_empty()
            || self.booleans.states.values().any(|state| state.combines)
    }

    /// One operand's shape, read a brick at a time.
    ///
    /// A plain folder among the operands is the HARD union of its shown
    /// children, as the bake collapses it. It was each child joined with
    /// its own row's softness, which the bake never used.
    fn shape_of(&self, id: NodeId, coords: &[BrickCoord]) -> Shape<'_> {
        let Some(node) = self.node(id) else {
            return Shape::Field(None);
        };
        if let Some(volume) = node.volume() {
            Shape::Field(Some(volume))
        } else if self.combines(id) {
            Shape::Field(self.booleans.results.get(&id))
        } else {
            Shape::Tiles(
                coords.par_iter().map(|coord| (*coord, self.plain_tile(id, *coord))).collect(),
            )
        }
    }

    /// A plain folder's shape at one brick: the union of its shown children.
    fn plain_tile(&self, folder: NodeId, coord: BrickCoord) -> Tile {
        let mut plain = Tile::Uniform(OUTSIDE);
        for child in self.children_of(folder) {
            let Some(node) = self.node(child).filter(|node| node.visible) else {
                continue;
            };
            if let Some(volume) = node.volume() {
                plain.apply(BoolOp::Add, Tile::of(volume.brick(coord)));
            } else if self.combines(child) {
                let brick =
                    self.booleans.results.get(&child).and_then(|result| result.brick(coord));
                plain.apply(BoolOp::Add, Tile::of(brick));
            } else {
                let inner = self.plain_tile(child, coord);
                plain.apply(BoolOp::Add, inner.view());
            }
        }
        plain
    }

    /// A combining folder's operands, each with its operation and how soft
    /// its join is. The base's softness is none: it joins nothing.
    fn joins(&self, folder: NodeId) -> Vec<(NodeId, BoolOp, f32)> {
        self.operands(folder)
            .into_iter()
            .enumerate()
            .map(|(index, (id, op))| {
                let soft = if index == 0 { 0.0 } else { self.bool_state(id).blend_voxels() };
                (id, op, soft)
            })
            .collect()
    }

    /// How far a change to one brick of a body under a folder can carry in
    /// the folder's result, in voxels: nothing for a folder of hard joins,
    /// where a brick of the result is that brick of each operand and
    /// nothing else. A soft join reads the bricks round it
    /// (`combine/contact.rs`), and each soft join a change goes through,
    /// in the folder or in a combining folder inside it, carries it
    /// further.
    fn reach_of(&self, folder: NodeId) -> i32 {
        let Some(range) = self.subtree_of(folder) else {
            return 0;
        };
        let soft_rows = self.nodes()[range]
            .iter()
            .filter(|node| {
                self.combining_parent(node.id).is_some()
                    && self.bool_state(node.id).blend_voxels() > 0.0
            })
            .count();
        soft_rows as i32 * contact::INFLUENCE
    }

    /// A combining folder's result at the bricks `wanted`, from its operands
    /// as they stand (and from its nested folders' results as last built).
    ///
    /// With every join hard, each brick is its own work, as it always was.
    /// With a soft join among them the fold goes a row at a time over every
    /// brick a later row reads: a soft join of a brick reads the bricks
    /// round it as the rows above left them.
    fn fold_bricks(&self, folder: NodeId, wanted: &[BrickCoord]) -> Vec<(BrickCoord, Tile)> {
        let joins = self.joins(folder);
        if !joins.iter().any(|(_, _, soft)| *soft > 0.0) {
            return wanted
                .par_iter()
                .map(|coord| {
                    let mut tile = Tile::Uniform(OUTSIDE);
                    for (operand, op, _) in &joins {
                        let shape = self.shape_of(*operand, &[*coord]);
                        tile.apply(*op, shape.view(*coord));
                    }
                    (*coord, tile)
                })
                .collect();
        }
        let Some(((base, _, _), rest)) = joins.split_first() else {
            return wanted.iter().map(|coord| (*coord, Tile::Uniform(OUTSIDE))).collect();
        };
        // What each row has to be worked out over, from the last back. A
        // soft row reads the rows above over the bricks round its own, and
        // where they meet in those a voxel round each: two rings.
        let mut need: Vec<Vec<BrickCoord>> = vec![wanted.to_vec()];
        for (_, _, soft) in rest.iter().rev() {
            let after = need.last().expect("one to start from");
            let before = if *soft > 0.0 { around(&around(after)) } else { after.clone() };
            need.push(before);
        }
        need.reverse();
        // The base is read where it is, not copied.
        let base = self.shape_of(*base, &need[0]);
        let mut tiles: Option<FxHashMap<BrickCoord, Tile>> = None;
        for (row, (operand, op, soft)) in rest.iter().enumerate() {
            let here = &need[row + 1];
            let next = {
                let reads = if *soft > 0.0 { around(&around(here)) } else { here.clone() };
                let shape = self.shape_of(*operand, &reads);
                let so_far = |coord: BrickCoord| match &tiles {
                    None => base.view(coord),
                    Some(tiles) => tiles.get(&coord).map_or(TileView::Uniform(OUTSIDE), Tile::view),
                };
                let operand = |coord: BrickCoord| shape.view(coord);
                if *soft > 0.0 {
                    let seeds = contact::meetings(&around(here), *op, &so_far, &operand);
                    let seeds_in =
                        |coord: BrickCoord| seeds.get(&coord).map_or(&[][..], |seeds| &seeds[..]);
                    here.par_iter()
                        .map(|coord| {
                            let tile = contact::soft_step_with(
                                *coord, *op, *soft, &so_far, &operand, &seeds_in,
                            );
                            (*coord, tile)
                        })
                        .collect::<FxHashMap<BrickCoord, Tile>>()
                } else {
                    here.par_iter()
                        .map(|coord| (*coord, contact::hard(*coord, *op, &so_far, &operand)))
                        .collect()
                }
            };
            tiles = Some(next);
        }
        let mut tiles = tiles.unwrap_or_default();
        wanted
            .iter()
            .map(|coord| (*coord, tiles.remove(coord).unwrap_or(Tile::Uniform(OUTSIDE))))
            .collect()
    }

    /// Every brick any body inside a folder holds.
    fn coords_under(&self, folder: NodeId) -> Vec<BrickCoord> {
        let Some(range) = self.subtree_of(folder) else {
            return Vec::new();
        };
        let mut coords: Vec<BrickCoord> = self.nodes()[range]
            .iter()
            .filter_map(Node::volume)
            .flat_map(|volume| volume.brick_coords())
            .collect();
        coords.sort_unstable_by_key(|coord| (coord.0.x, coord.0.y, coord.0.z));
        coords.dedup();
        coords
    }

    /// Bring the results up to date with the document, and add each brick of
    /// a result that changed to `dirty`, for the mesher. Called with the
    /// bricks of the bodies that changed, from [`Document::take_dirty`].
    pub(crate) fn refresh_booleans(&mut self, dirty: &mut Vec<(NodeId, BrickCoord)>) {
        if !self.has_booleans() {
            return;
        }
        let signature = self.boolean_signature();
        if self.booleans.built_for != Some(signature) {
            self.rebuild_booleans(dirty);
            self.booleans.built_for = Some(signature);
            return;
        }
        if self.booleans.results.is_empty() || dirty.is_empty() {
            return;
        }
        // Each changed brick, in each combining folder it is inside: the
        // deepest folders first, so that a folder reads its nested ones'
        // results already brought up to date.
        let mut work: Vec<(u8, NodeId, BrickCoord)> = Vec::new();
        let mut seen_body = None;
        let mut ancestors = Vec::new();
        for (body, coord) in dirty.iter() {
            if seen_body != Some(*body) {
                seen_body = Some(*body);
                ancestors = self
                    .combining_ancestors(*body)
                    .into_iter()
                    .map(|folder| (self.node(folder).map_or(0, Node::depth), folder))
                    .collect();
            }
            for (depth, folder) in &ancestors {
                work.push((*depth, *folder, *coord));
            }
        }
        if work.is_empty() {
            return;
        }
        work.sort_unstable_by_key(|(depth, folder, coord)| {
            (u8::MAX - depth, folder.0, coord.0.x, coord.0.y, coord.0.z)
        });
        work.dedup();
        let mut at = 0;
        while at < work.len() {
            let folder = work[at].1;
            let mut coords: Vec<BrickCoord> = work[at..]
                .iter()
                .take_while(|(_, other, _)| *other == folder)
                .map(|(_, _, coord)| *coord)
                .collect();
            at += coords.len();
            // A soft join carries a change to the bricks round it: those
            // that hold anything, in a body under the folder or in what the
            // folder shows.
            let rings = (self.reach_of(folder) + BRICK_DIM as i32 - 1) / BRICK_DIM as i32;
            if rings > 0 {
                for _ in 0..rings {
                    coords = around(&coords);
                }
                let bodies: Vec<&Volume> = self
                    .subtree_of(folder)
                    .map(|range| self.nodes()[range].iter().filter_map(Node::volume).collect())
                    .unwrap_or_default();
                let shown = self.booleans.results.get(&folder);
                coords.retain(|coord| {
                    bodies.iter().any(|body| body.brick(*coord).is_some())
                        || shown.is_some_and(|result| result.brick(*coord).is_some())
                });
            }
            let tiles = self.fold_bricks(folder, &coords);
            if let Some(result) = self.booleans.results.get_mut(&folder) {
                for (coord, tile) in tiles {
                    match tile.into_brick() {
                        Some(brick) => result.insert_brick(coord, brick),
                        None => drop(result.take_brick(coord)),
                    }
                    dirty.push((folder, coord));
                }
            }
        }
    }

    /// Build every result again from nothing: after the arrangement changed.
    fn rebuild_booleans(&mut self, dirty: &mut Vec<(NodeId, BrickCoord)>) {
        let old = std::mem::take(&mut self.booleans.results);
        // The deepest folders first, for the same reason as above.
        let mut folders: Vec<(u8, NodeId)> = self
            .nodes()
            .iter()
            .filter(|node| !node.is_body() && self.combines(node.id))
            .map(|node| (node.depth(), node.id))
            .collect();
        folders.sort_unstable_by_key(|(depth, id)| (u8::MAX - depth, id.0));
        for (_, folder) in folders {
            let coords = self.coords_under(folder);
            let tiles = self.fold_bricks(folder, &coords);
            let mut result = Volume::new(self.voxel_size());
            for (coord, tile) in tiles {
                if let Some(brick) = tile.into_brick() {
                    result.insert_brick(coord, brick);
                }
                dirty.push((folder, coord));
            }
            // What the folder showed before and does not now, cleared.
            if let Some(before) = old.get(&folder) {
                for coord in before.brick_coords() {
                    if result.brick(coord).is_none() {
                        dirty.push((folder, coord));
                    }
                }
            }
            self.booleans.results.insert(folder, result);
        }
        // A folder that combined and no longer does: what it showed, cleared.
        for (folder, before) in &old {
            if !self.booleans.results.contains_key(folder) {
                dirty.extend(before.brick_coords().map(|coord| (*folder, coord)));
            }
        }
    }

    /// Collapse a combining folder into one body holding its result, in the
    /// folder's place and under its name. The changes one undo puts back.
    ///
    /// Nested folders are collapsed first, a plain one as the union of what
    /// it holds. The base keeps its paint and its mask; what an added row
    /// brings is carried as a merge carries it; a cut face is bare.
    pub fn bake_boolean(&mut self, folder: NodeId) -> Result<Vec<Change>, BakeRefusal> {
        if !self.combines(folder) {
            return Err(BakeRefusal::NotBoolean);
        }
        let range = self.subtree_of(folder).ok_or(BakeRefusal::NotBoolean)?;
        if self.nodes()[range.clone()].iter().skip(1).any(|node| !node.visible) {
            return Err(BakeRefusal::Hidden);
        }
        if !self.nodes()[range].iter().any(Node::is_body) {
            return Err(BakeRefusal::Empty);
        }
        let mut changes = Vec::new();
        self.collapse(folder, &mut changes);
        Ok(changes)
    }

    /// Collapse one folder into its first body, recursing into folders
    /// among its children first, and record every change.
    fn collapse(&mut self, folder: NodeId, changes: &mut Vec<Change>) -> Option<NodeId> {
        let combines = self.combines(folder);
        for child in self.children_of(folder) {
            if self.node(child).is_some_and(|node| !node.is_body()) {
                // An empty folder is dropped; it adds nothing.
                if self.collapse(child, changes).is_none()
                    && let Some(at) = self.index_of(child)
                {
                    let node = self.remove(at);
                    changes.push(Change::NodeRemoved { at, node: Box::new(node) });
                }
            }
        }
        let children = self.children_of(folder);
        let (&base, rest) = children.split_first()?;
        let ops: Vec<(NodeId, BoolOp, f32)> = rest
            .iter()
            .map(|id| {
                let state = self.bool_state(*id);
                match combines {
                    true => (*id, state.op, state.blend_voxels()),
                    false => (*id, BoolOp::Add, 0.0),
                }
            })
            .collect();

        let mut removed = Vec::new();
        self.volume_mut(base)?.begin_stroke();
        for (operand, op, soft) in ops {
            let at = self.index_of(operand)?;
            let node = self.remove(at);
            if let (Some(from), Some(into)) = (node.volume(), self.volume_mut(base)) {
                match op {
                    BoolOp::Add if soft <= 0.0 => drop(into.union_from(from)),
                    BoolOp::Add => {
                        into.combine_from(from, op, soft);
                        into.union_colour_from(from);
                        into.union_paint_from(from);
                    }
                    BoolOp::Cut | BoolOp::Keep => into.combine_from(from, op, soft),
                }
            }
            removed.push(Change::NodeRemoved { at, node: Box::new(node) });
        }
        if let Some(edit) = self.volume_mut(base)?.end_stroke().filter(|edit| !edit.is_empty()) {
            changes.push(Change::Bricks { body: base, edit });
        }
        changes.extend(removed);

        // The base rises out of the folder, and takes the folder's name.
        let name = self.node(folder)?.name.clone();
        let joined_as = self.bool_state(folder);
        changes.extend(self.ungroup(folder)?);
        let before = self.outline();
        let mut meta = before.iter().find(|meta| meta.id == base)?.clone();
        meta.name = name;
        self.set_meta(&meta);
        let after = self.outline();
        changes.push(Change::Outline { before, after });
        // **And the folder's own row: how it joins the rows above it.** A
        // folder inside a combining folder is cut, kept or added by its own
        // chip, softly or not. The base read its own row's instead, the
        // base's of the inner folder, so a nested folder shown as a cut
        // was baked as an add: found by the review of pull request 246,
        // 1563 voxels apart for a soft cut, 387 of them in sign. Whether it
        // combined goes with the folder; a body does not combine.
        let row = BoolState { combines: false, op: joined_as.op, blend: joined_as.blend };
        changes.extend(self.set_bool_state(base, row));
        Some(base)
    }
}

impl Volume {
    /// `self = op(self, other)`, brick by brick, on one lattice, recording
    /// for undo. The colour and the mask are left as they are: a cut face
    /// is bare.
    ///
    /// A soft join is worked out brick by brick as the folder shows it
    /// (`combine/contact.rs`), every brick from this body as it was before
    /// the join, and only then written: a brick of a soft join reads the
    /// bricks round it.
    pub(crate) fn combine_from(&mut self, other: &Volume, op: BoolOp, soft: f32) {
        debug_assert!(self.is_recording(), "an unbracketed boolean records nothing");
        let coords: Vec<BrickCoord> = match op {
            // Where the cutter has no brick it is all outside, and cuts
            // nothing.
            BoolOp::Cut => other.brick_coords().collect(),
            // Where the keeper has no brick it is all outside, and keeps
            // nothing of this brick.
            BoolOp::Keep => self.brick_coords().collect(),
            // Where the adder has no brick it is all outside, past the end
            // of its band, and a soft join is hard there
            // ([`BoolOp::apply_soft`]): it adds nothing. This went through
            // every brick of both, and wrote the whole body again for a
            // shape added to one corner of it.
            BoolOp::Add => other.brick_coords().collect(),
        };
        if soft > 0.0 {
            let this: &Volume = self;
            let so_far = |coord: BrickCoord| Tile::of(this.brick(coord));
            let operand = |coord: BrickCoord| Tile::of(other.brick(coord));
            let seeds = contact::meetings(&around(&coords), op, &so_far, &operand);
            let seeds_in =
                |coord: BrickCoord| seeds.get(&coord).map_or(&[][..], |seeds| &seeds[..]);
            let tiles: Vec<(BrickCoord, Tile)> = coords
                .par_iter()
                .map(|coord| {
                    (
                        *coord,
                        contact::soft_step_with(*coord, op, soft, &so_far, &operand, &seeds_in),
                    )
                })
                .collect();
            for (coord, tile) in tiles {
                self.put_joined(coord, tile);
            }
            return;
        }
        for coord in coords {
            let mut tile = Tile::owned(Tile::of(self.brick(coord)));
            tile.apply(op, Tile::of(other.brick(coord)));
            self.put_joined(coord, tile);
        }
    }

    /// One brick of a join written in, recorded for undo; a uniform brick
    /// that comes out as it went in is left.
    fn put_joined(&mut self, coord: BrickCoord, tile: Tile) {
        let before = match self.brick(coord) {
            None => Some(OUTSIDE),
            Some(Brick::Uniform(value)) => Some(*value),
            Some(Brick::Dense(_)) => None,
        };
        if before.is_some() && before == tile.view_value() {
            return;
        }
        self.record_for_undo(coord);
        match tile.into_brick() {
            Some(brick) => self.insert_brick(coord, brick),
            None => drop(self.take_brick(coord)),
        }
        self.mark_dirty_voxel_range(coord.origin(), coord.max_voxel());
    }
}

/// Bricks and every brick beside them, each once, in order.
fn around(coords: &[BrickCoord]) -> Vec<BrickCoord> {
    let mut out: Vec<BrickCoord> = coords
        .iter()
        .flat_map(|coord| {
            (-1..=1).flat_map(move |z| {
                (-1..=1).flat_map(move |y| {
                    (-1..=1).map(move |x| BrickCoord(coord.0 + glam::IVec3::new(x, y, z)))
                })
            })
        })
        .collect();
    out.sort_unstable_by_key(|coord| (coord.0.x, coord.0.y, coord.0.z));
    out.dedup();
    out
}

/// One operand's shape, read a brick at a time: a field held already, or
/// tiles worked out for the bricks wanted (a plain folder's union).
enum Shape<'a> {
    Field(Option<&'a Volume>),
    Tiles(FxHashMap<BrickCoord, Tile>),
}

impl Shape<'_> {
    fn view(&self, coord: BrickCoord) -> TileView<'_> {
        match self {
            Shape::Field(volume) => Tile::of(volume.and_then(|volume| volume.brick(coord))),
            Shape::Tiles(tiles) => tiles.get(&coord).map_or(TileView::Uniform(OUTSIDE), Tile::view),
        }
    }
}

impl Tile {
    /// The one value of a uniform tile.
    fn view_value(&self) -> Option<f32> {
        match self {
            Tile::Uniform(value) => Some(*value),
            Tile::Dense(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::{IVec3, Vec3};

    use super::*;
    use crate::brick::{INSIDE, OUTSIDE};
    use crate::undo::{Entry, History};

    const VOXEL: f32 = 0.5;

    /// A ball of radius `radius` about `centre`, on the document's lattice.
    fn ball(centre: Vec3, radius: f32) -> Volume {
        let mut volume = Volume::new(VOXEL);
        let reach = Vec3::splat(radius + 2.0);
        volume.edit_box(centre - reach, centre + reach, move |position, _| {
            ((position.distance(centre) - radius) / VOXEL).clamp(INSIDE, OUTSIDE)
        });
        volume
    }

    fn inside(volume: &Volume, point: Vec3) -> bool {
        volume.sample_world(point) < 0.0
    }

    /// A document with the three balls named A, B and C, A at the origin, B
    /// beside it overlapping, C over the place where they overlap. Each a
    /// top-level body; the first body of `Document::new` is A.
    fn three() -> (Document, [NodeId; 3]) {
        let mut doc = Document::from_volume(ball(Vec3::ZERO, 4.0));
        let a = doc.active();
        let b = doc.insert_body(1, 0, "B", ball(Vec3::new(5.0, 0.0, 0.0), 4.0));
        let c = doc.insert_body(2, 0, "C", ball(Vec3::new(2.5, 0.0, 0.0), 2.0));
        (doc, [a, b, c])
    }

    /// Put the three into one folder, combining, and refresh.
    fn combined(doc: &mut Document, [a, b, c]: [NodeId; 3]) -> NodeId {
        let (folder, _) = doc.group(a, "Group").expect("room for a folder");
        doc.move_to_folder(b, Some(folder)).expect("moved");
        doc.move_to_folder(c, Some(folder)).expect("moved");
        doc.set_bool_state(folder, BoolState { combines: true, op: BoolOp::Add, blend: 0 });
        let mut dirty = Vec::new();
        doc.take_dirty(&mut dirty);
        folder
    }

    fn refresh(doc: &mut Document) {
        let mut dirty = Vec::new();
        doc.take_dirty(&mut dirty);
    }

    /// The order is the order applied: A + B − C cuts C out of both, and
    /// with C moved above B (A − C + B) B fills back what C cut from it.
    #[test]
    fn the_order_of_the_rows_is_the_order_applied() {
        let (mut doc, [a, b, c]) = three();
        let folder = combined(&mut doc, [a, b, c]);
        doc.set_bool_state(c, BoolState { combines: false, op: BoolOp::Cut, blend: 0 });
        refresh(&mut doc);
        let result = doc.boolean_result(folder).expect("a result");
        let middle = Vec3::new(2.5, 0.0, 0.0);
        assert!(!inside(result, middle), "C did not cut the middle");
        assert!(inside(result, Vec3::new(-3.0, 0.0, 0.0)), "A is gone");
        assert!(inside(result, Vec3::new(8.0, 0.0, 0.0)), "B is gone");
        assert_eq!(doc.boolean_formula(folder).as_deref(), Some("((Body 1 + B) \u{2212} C)"));

        // C above B: the cut happens to A alone, and B is added after it.
        let changes = doc.move_to_folder(c, Some(folder));
        drop(changes);
        let at_b = doc.index_of(b).expect("B");
        let c_node = doc.remove(doc.index_of(c).expect("C"));
        let depth = doc.nodes()[at_b].depth();
        drop(c_node);
        let c2 = doc.insert_body(at_b, depth, "C", ball(Vec3::new(2.5, 0.0, 0.0), 2.0));
        doc.set_bool_state(c2, BoolState { combines: false, op: BoolOp::Cut, blend: 0 });
        refresh(&mut doc);
        let result = doc.boolean_result(folder).expect("a result");
        assert!(inside(result, middle), "B did not fill back the cut it came after");
        assert!(!inside(result, Vec3::new(1.0, 0.0, 0.0)), "the cut in A not left to see");
        assert_eq!(doc.boolean_formula(folder).as_deref(), Some("((Body 1 \u{2212} C) + B)"));
    }

    /// A nested folder is a bracket: A + (B − C) keeps all of A, where
    /// (A + B) − C does not.
    #[test]
    fn a_nested_folder_is_a_bracket() {
        let (mut doc, [a, b, c]) = three();
        let folder = combined(&mut doc, [a, b, c]);
        // B and C into a folder of their own, inside, combining, C cutting.
        let (inner, _) = doc.group(b, "Inner").expect("room");
        doc.move_to_folder(c, Some(inner)).expect("moved");
        doc.set_bool_state(inner, BoolState { combines: true, op: BoolOp::Add, blend: 0 });
        doc.set_bool_state(c, BoolState { combines: false, op: BoolOp::Cut, blend: 0 });
        refresh(&mut doc);
        assert_eq!(doc.parent_of(inner), Some(folder));
        let result = doc.boolean_result(folder).expect("a result");
        // Where C is but only A is: A is whole.
        assert!(inside(result, Vec3::new(1.5, 0.0, 0.0)), "the cut reached A");
        // Where C and B are and A is not: cut.
        assert!(!inside(result, Vec3::new(4.2, 0.0, 0.0)), "the cut missed B");
        assert_eq!(doc.boolean_formula(folder).as_deref(), Some("(Body 1 + (B \u{2212} C))"));
    }

    /// Every voxel of a result is the fold of its operands' voxels, for any
    /// choice of operations; and a brick changed in an operand is changed in
    /// the result to what building it again gives.
    #[test]
    fn a_result_is_the_fold_of_its_operands_at_every_voxel() {
        for (op_b, op_c) in [
            (BoolOp::Add, BoolOp::Cut),
            (BoolOp::Cut, BoolOp::Keep),
            (BoolOp::Keep, BoolOp::Add),
            (BoolOp::Cut, BoolOp::Cut),
        ] {
            let (mut doc, ids) = three();
            let folder = combined(&mut doc, ids);
            doc.set_bool_state(ids[1], BoolState { combines: false, op: op_b, blend: 0 });
            doc.set_bool_state(ids[2], BoolState { combines: false, op: op_c, blend: 0 });
            refresh(&mut doc);
            // An operand edited after the result was built: a lump on B.
            doc.volume_mut(ids[1]).expect("B").edit_box(
                Vec3::new(8.0, -1.0, -1.0),
                Vec3::new(10.0, 1.0, 1.0),
                |_, _| INSIDE,
            );
            refresh(&mut doc);
            let result = doc.boolean_result(folder).expect("a result");
            for z in -14..=24 {
                for y in -14..=14 {
                    for x in -14..=24 {
                        let voxel = IVec3::new(x, y, z);
                        let value = |id| doc.volume(id).expect("a body").sample_voxel(voxel);
                        let expected =
                            op_c.apply(op_b.apply(value(ids[0]), value(ids[1])), value(ids[2]));
                        assert_eq!(
                            result.sample_voxel(voxel),
                            expected,
                            "{op_b:?} {op_c:?} at {voxel}"
                        );
                    }
                }
            }
        }
    }

    /// A soft add fills the crease where two balls meet and leaves their far
    /// sides as a hard add does; its softness is saved and read back.
    #[test]
    fn a_soft_join_fills_the_crease_and_is_saved() {
        let (mut doc, ids) = three();
        let folder = combined(&mut doc, ids);
        // C out of it, so that the crease between A and B is bare.
        let mut meta = doc.outline().into_iter().find(|meta| meta.id == ids[2]).expect("C");
        meta.visible = false;
        doc.set_meta(&meta);
        refresh(&mut doc);
        // Where A and B meet, above the line between their middles.
        let crease = Vec3::new(2.5, 3.0, 0.0);
        let far = Vec3::new(-3.9, 0.0, 0.0);
        let hard = doc.boolean_result(folder).expect("result").sample_world(crease);
        let hard_far = doc.boolean_result(folder).expect("result").sample_world(far);
        doc.set_bool_state(ids[1], BoolState { combines: false, op: BoolOp::Add, blend: 6 });
        refresh(&mut doc);
        let soft = doc.boolean_result(folder).expect("result").sample_world(crease);
        let soft_far = doc.boolean_result(folder).expect("result").sample_world(far);
        assert!(soft < hard - 0.3, "the crease was not filled: {hard} then {soft}");
        assert!(
            (soft_far - hard_far).abs() < 1e-3,
            "the far side moved: {hard_far} then {soft_far}"
        );

        let mut bytes = Vec::new();
        crate::project::write(&mut bytes, &doc, &crate::project::ProjectState::default())
            .expect("written");
        let (read, _) = crate::project::read(&mut bytes.as_slice()).expect("read");
        let b = read.nodes().iter().find(|node| node.name == "B").expect("B").id;
        assert_eq!(read.bool_state(b).blend, 6);
    }

    /// A soft join leaves a body exactly as it was wherever what is joined
    /// to it is past the end of its own band, which is everywhere but
    /// beside it. Found by the maintainer on 2026-11-28: a shape set down in
    /// Sculpt with a soft join left the whole body it was set on looking
    /// resampled. The end of a band says "at least this far" and was taken
    /// for a distance, so every voxel of the body within the join's width
    /// of the end of its own band was lowered: its whole outer band.
    #[test]
    fn a_soft_join_leaves_the_body_alone_away_from_what_is_joined() {
        // A ball, and a small one on its far side, well clear of most of it.
        let big = ball(Vec3::ZERO, 8.0);
        let near = |voxel: IVec3| {
            let position = voxel.as_vec3() * VOXEL;
            position.distance(Vec3::new(8.0, 0.0, 0.0)) < 1.5 + (OUTSIDE + 1.0) * VOXEL
        };
        for (op, blend) in [(BoolOp::Add, 6), (BoolOp::Add, 2), (BoolOp::Cut, 6), (BoolOp::Cut, 3)]
        {
            // As the folder shows it, and as the bake leaves it.
            let mut doc = Document::from_volume(ball(Vec3::ZERO, 8.0));
            let a = doc.active();
            let b = doc.insert_body(1, 0, "B", ball(Vec3::new(8.0, 0.0, 0.0), 1.5));
            let (folder, _) = doc.group(a, "Group").expect("room for a folder");
            doc.move_to_folder(b, Some(folder)).expect("moved");
            doc.set_bool_state(folder, BoolState { combines: true, op: BoolOp::Add, blend: 0 });
            doc.set_bool_state(b, BoolState { combines: false, op, blend });
            refresh(&mut doc);
            // As shown, read before the bake takes the folder away.
            let shown: Vec<f32> = {
                let result = doc.boolean_result(folder).expect("a result");
                (-24..=24)
                    .flat_map(|z| (-24..=24).flat_map(move |y| (-24..=24).map(move |x| (x, y, z))))
                    .map(|(x, y, z)| result.sample_voxel(IVec3::new(x, y, z)))
                    .collect()
            };
            doc.bake_boolean(folder).expect("baked");
            let baked = doc.volume(a).expect("the body");

            let (mut changed, mut looked, mut at) = (0, 0, 0);
            for z in -24..=24 {
                for y in -24..=24 {
                    for x in -24..=24 {
                        let voxel = IVec3::new(x, y, z);
                        let shown_here = shown[at];
                        at += 1;
                        if near(voxel) {
                            changed +=
                                usize::from(baked.sample_voxel(voxel) != big.sample_voxel(voxel));
                            // Beside it the bake is what the folder showed.
                            assert_eq!(
                                baked.sample_voxel(voxel),
                                shown_here,
                                "{op:?} baked beside it at {voxel}"
                            );
                            continue;
                        }
                        looked += 1;
                        let was = big.sample_voxel(voxel);
                        assert_eq!(shown_here, was, "{op:?} shown at {voxel}");
                        assert_eq!(baked.sample_voxel(voxel), was, "{op:?} baked at {voxel}");
                    }
                }
            }
            assert!(
                looked > 100_000 && changed > 0,
                "{op:?}: {looked} looked at, {changed} joined"
            );
        }
    }

    proptest::proptest! {
        /// Past the end of either's band a soft join is the hard one, and
        /// on the way there it has no step in it: a voxel's worth of
        /// change in either moves the result by no more than a voxel's
        /// worth and what the softening can add. With no weight it is the
        /// hard join exactly, and a change in the weight moves it by no
        /// more than a quarter of the softness times that change, so where
        /// the weight fades over the voxels round where two meet
        /// (`combine/contact.rs`) the field has no step either.
        #[test]
        fn a_soft_join_is_hard_past_the_band_and_has_no_step(
            a in INSIDE..=OUTSIDE,
            b in INSIDE..=OUTSIDE,
            halves in 1u8..=MOST_BLEND_HALVES,
            op in 0usize..3,
            weight in 0.0f32..=1.0,
        ) {
            let op = BoolOp::ALL[op];
            let soft = f32::from(halves) * 0.5;
            // What "far" is for each: outside what is added or cut, inside
            // what is kept; and for the body, the side the join cannot reach.
            let far_operand = if op == BoolOp::Keep { INSIDE } else { OUTSIDE };
            proptest::prop_assert_eq!(op.apply_soft(a, far_operand, soft, weight), op.apply(a, far_operand));
            let far_body = if op == BoolOp::Add { OUTSIDE } else { INSIDE };
            proptest::prop_assert_eq!(op.apply_soft(far_body, b, soft, weight), op.apply(far_body, b));
            // No weight, no softening, to the bit.
            proptest::prop_assert_eq!(op.apply_soft(a, b, soft, 0.0).to_bits(), op.apply(a, b).to_bits());
            // No step: against the same join a hundredth of a voxel on.
            let step = 0.01;
            let nudged = (b + step).min(OUTSIDE);
            let moved = (op.apply_soft(a, nudged, soft, weight) - op.apply_soft(a, b, soft, weight)).abs();
            proptest::prop_assert!(moved <= step * 2.0, "{:?} soft {}: {} for a step of {}", op, soft, moved, step);
            // Nor a hundredth more weight.
            let heavier = (weight + step).min(1.0);
            let moved = (op.apply_soft(a, b, soft, heavier) - op.apply_soft(a, b, soft, weight)).abs();
            proptest::prop_assert!(moved <= step * soft * 0.25 + 1e-6, "{:?} soft {}: {} for a weight of {}", op, soft, moved, step);
        }
    }

    /// Two bodies in a folder that combines, the second joined by `op`
    /// over `blend` half voxels; refreshed.
    fn joined_pair(a: Volume, b: Volume, op: BoolOp, blend: u8) -> (Document, NodeId, [NodeId; 2]) {
        let mut doc = Document::from_volume(a);
        let first = doc.active();
        let second = doc.insert_body(1, 0, "B", b);
        let (folder, _) = doc.group(first, "Group").expect("room for a folder");
        doc.move_to_folder(second, Some(folder)).expect("moved");
        doc.set_bool_state(folder, BoolState { combines: true, op: BoolOp::Add, blend: 0 });
        doc.set_bool_state(second, BoolState { combines: false, op, blend });
        refresh(&mut doc);
        (doc, folder, [first, second])
    }

    /// Every voxel of a box, `reach` either way of the origin.
    fn every_voxel(reach: i32) -> impl Iterator<Item = IVec3> {
        (-reach..=reach).flat_map(move |z| {
            (-reach..=reach).flat_map(move |y| (-reach..=reach).map(move |x| IVec3::new(x, y, z)))
        })
    }

    /// Two shapes whose surfaces are a voxel or more apart are, after a
    /// soft join, bit for bit what the hard join gives: added, cut, and
    /// kept (a ball well inside another), as the folder shows them and as
    /// the bake leaves them. Found by the maintainer on 2026-11-29 (issue
    /// 240): a shape set down beside another, not touching, bulged toward
    /// it, "like the other meshes have a force field".
    #[test]
    fn shapes_apart_are_joined_as_a_hard_join_joins_them() {
        for gap in [1.0, 2.0, 4.0, 8.0] {
            // Off the lattice's axes, so that no voxel lines up with both.
            let along = Vec3::new(1.0, 0.07, 0.03).normalize();
            let beside = along * (4.0 + 2.0 + gap * VOXEL);
            let cases = [
                (BoolOp::Add, beside),
                (BoolOp::Cut, beside),
                // Kept: a ball inside the other, `gap` from its surface.
                (BoolOp::Keep, along * (4.0 - 2.0 - gap * VOXEL)),
            ];
            for (op, at) in cases {
                if op == BoolOp::Keep && gap > 2.0 {
                    continue;
                }
                for blend in [2, MOST_BLEND_HALVES] {
                    let (mut doc, folder, [a, b]) =
                        joined_pair(ball(Vec3::ZERO, 4.0), ball(at, 2.0), op, blend);
                    let want: Vec<f32> = every_voxel(24)
                        .map(|voxel| {
                            let value = |id| doc.volume(id).expect("a body").sample_voxel(voxel);
                            op.apply(value(a), value(b))
                        })
                        .collect();
                    let result = doc.boolean_result(folder).expect("a result");
                    for (voxel, want) in every_voxel(24).zip(&want) {
                        assert_eq!(
                            result.sample_voxel(voxel).to_bits(),
                            want.to_bits(),
                            "{op:?} over {blend} halves, {gap} voxels apart, shown at {voxel}"
                        );
                    }
                    doc.bake_boolean(folder).expect("baked");
                    let baked = doc.volume(a).expect("the body");
                    for (voxel, want) in every_voxel(24).zip(&want) {
                        assert_eq!(
                            baked.sample_voxel(voxel).to_bits(),
                            want.to_bits(),
                            "{op:?} over {blend} halves, {gap} voxels apart, baked at {voxel}"
                        );
                    }
                }
            }
        }
    }

    /// Where two meet, the folder shows what the bake leaves, to the bit,
    /// for each operation; and the soft join still changes something.
    #[test]
    fn where_two_meet_what_is_shown_is_what_is_baked() {
        for op in BoolOp::ALL {
            let (mut doc, folder, [a, b]) = joined_pair(
                ball(Vec3::ZERO, 4.0),
                ball(Vec3::new(5.0, 0.4, -0.3), 2.5),
                op,
                MOST_BLEND_HALVES,
            );
            let hard: Vec<f32> = every_voxel(24)
                .map(|voxel| {
                    let value = |id| doc.volume(id).expect("a body").sample_voxel(voxel);
                    op.apply(value(a), value(b))
                })
                .collect();
            let shown: Vec<f32> = every_voxel(24)
                .map(|voxel| doc.boolean_result(folder).expect("a result").sample_voxel(voxel))
                .collect();
            doc.bake_boolean(folder).expect("baked");
            let baked = doc.volume(a).expect("the body");
            let mut softened = 0;
            for ((voxel, shown), hard) in every_voxel(24).zip(&shown).zip(&hard) {
                assert_eq!(
                    baked.sample_voxel(voxel).to_bits(),
                    shown.to_bits(),
                    "{op:?} at {voxel}"
                );
                softened += usize::from(shown.to_bits() != hard.to_bits());
            }
            assert!(softened > 0, "{op:?}: the soft join changed nothing");
        }
    }

    /// A body under a folder with a soft join, changed beside the join, is
    /// shown as building the folder again from nothing shows it: the bricks
    /// round the one that changed, which the join reads, are worked out
    /// again too.
    #[test]
    fn a_change_beside_a_soft_join_is_shown_as_a_rebuild_shows_it() {
        // The second ball across a brick's face from the first, so that a
        // change to one brick reaches into the next.
        let (mut doc, folder, [a, _]) = joined_pair(
            ball(Vec3::new(11.0, 3.0, 3.0), 4.0),
            ball(Vec3::new(16.6, 3.4, 2.7), 2.5),
            BoolOp::Add,
            MOST_BLEND_HALVES,
        );
        // A lump on the first where the two meet, in brick 0 only: brick 1
        // starts at 16 mm, a few voxels on, within the join's reach.
        doc.volume_mut(a).expect("A").edit_box(
            Vec3::new(13.5, 4.5, 1.5),
            Vec3::new(15.0, 6.5, 4.0),
            |_, before| before.min(-1.0),
        );
        refresh(&mut doc);
        let refreshed: Vec<f32> = every_voxel(48)
            .map(|voxel| doc.boolean_result(folder).expect("a result").sample_voxel(voxel))
            .collect();
        // Built again from nothing: the arrangement changed and back.
        let state = doc.bool_state(folder);
        doc.set_bool_state(folder, BoolState { combines: false, ..state });
        refresh(&mut doc);
        doc.set_bool_state(folder, state);
        refresh(&mut doc);
        for (voxel, refreshed) in every_voxel(48).zip(&refreshed) {
            let rebuilt = doc.boolean_result(folder).expect("a result").sample_voxel(voxel);
            assert_eq!(refreshed.to_bits(), rebuilt.to_bits(), "at {voxel}");
        }
    }

    /// How many voxels hold a value within half a voxel of nought with no
    /// change of sign within a voxel: a surface the field says is there and
    /// is not. A distance that small always has a neighbour across the
    /// surface.
    fn ghosts(value: &dyn Fn(IVec3) -> f32, reach: i32) -> usize {
        every_voxel(reach)
            .filter(|voxel| {
                let here = value(*voxel);
                here.abs() < 0.5
                    && [IVec3::X, IVec3::Y, IVec3::Z, -IVec3::X, -IVec3::Y, -IVec3::Z]
                        .iter()
                        .all(|step| (value(*voxel + *step) < 0.0) == (here < 0.0))
            })
            .count()
    }

    /// `| |grad d| - 1 |` summed over the voxels `near` picks whose six
    /// neighbours are all inside the band, and how many: how far from a
    /// distance a field is there.
    fn drift(
        value: &dyn Fn(IVec3) -> f32,
        near: &dyn Fn(IVec3) -> bool,
        reach: i32,
    ) -> (f32, usize) {
        let in_band = |v: f32| v > INSIDE && v < OUTSIDE;
        every_voxel(reach)
            .filter(|voxel| near(*voxel))
            .filter_map(|voxel| {
                let at = |step: IVec3| value(voxel + step);
                let all =
                    [IVec3::ZERO, IVec3::X, -IVec3::X, IVec3::Y, -IVec3::Y, IVec3::Z, -IVec3::Z];
                all.iter().all(|step| in_band(at(*step))).then(|| {
                    let gradient = Vec3::new(
                        at(IVec3::X) - at(-IVec3::X),
                        at(IVec3::Y) - at(-IVec3::Y),
                        at(IVec3::Z) - at(-IVec3::Z),
                    ) * 0.5;
                    (gradient.length() - 1.0).abs()
                })
            })
            .fold((0.0, 0), |(sum, count), off| (sum + off, count + 1))
    }

    /// After a soft join the field is a distance again round the join. A
    /// ball set into another, and a third two voxels off the first: with the
    /// smooth minimum at every voxel, values were lowered toward nought
    /// where no surface is (between the two that do not touch), and the
    /// gradient round the crease was off one. Now no voxel says a surface
    /// is near where none is, and round the crease the gradient is nearer
    /// one, on the mean, than the smooth minimum left it.
    #[test]
    fn a_soft_join_leaves_a_distance() {
        let soft = f32::from(MOST_BLEND_HALVES) * 0.5;
        let along = Vec3::new(1.0, 0.07, 0.03).normalize();
        // The second crosses the first; the third is two voxels off it.
        let second = along * 5.0;
        let third = Vec3::new(-0.6, 1.0, 0.02).normalize() * (4.0 + 1.5 + 2.0 * VOXEL);
        let mut joined = ball(second, 2.5);
        joined.begin_stroke();
        joined.union_from(&ball(third, 1.5));
        drop(joined.end_stroke());
        let (mut doc, folder, [a, b]) =
            joined_pair(ball(Vec3::ZERO, 4.0), joined, BoolOp::Add, MOST_BLEND_HALVES);
        let value = |id, voxel| doc.volume(id).expect("a body").sample_voxel(voxel);
        let everywhere =
            |voxel| BoolOp::Add.apply_soft(value(a, voxel), value(b, voxel), soft, 1.0);
        let hard = |voxel| BoolOp::Add.apply(value(a, voxel), value(b, voxel));
        let changed = |voxel: IVec3| everywhere(voxel).to_bits() != hard(voxel).to_bits();
        let reach = 24;
        let (ghosts_hard, ghosts_before) = (ghosts(&hard, reach), ghosts(&everywhere, reach));
        let mean = |(sum, count): (f32, usize)| sum / count.max(1) as f32;
        let drift_before = mean(drift(&everywhere, &changed, reach));
        let drift_hard = mean(drift(&hard, &changed, reach));
        let result = |voxel| doc.boolean_result(folder).expect("result").sample_voxel(voxel);
        let (ghosts_shown, drift_shown) =
            (ghosts(&result, reach), mean(drift(&result, &changed, reach)));
        let shown: Vec<f32> = every_voxel(reach).map(result).collect();
        doc.bake_boolean(folder).expect("baked");
        let baked = |voxel| doc.volume(a).expect("the body").sample_voxel(voxel);
        let ghosts_baked = ghosts(&baked, reach);
        eprintln!(
            "voxels within half a voxel of nought and no change of sign within one: \
             hard {ghosts_hard}, the smooth minimum everywhere {ghosts_before}, \
             shown {ghosts_shown}, baked {ghosts_baked}; | |grad| - 1 | on the mean where the \
             smooth minimum changed a voxel: {drift_hard:.3} hard, {drift_before:.3} before, \
             {drift_shown:.3} now"
        );
        assert!(ghosts_before > ghosts_hard, "the fixture shows nothing: {ghosts_before}");
        assert!(ghosts_shown <= ghosts_hard, "{ghosts_shown} shown against {ghosts_hard} hard");
        assert!(drift_shown < drift_before, "{drift_shown} against {drift_before}");
        for (voxel, shown) in every_voxel(reach).zip(&shown) {
            assert_eq!(baked(voxel).to_bits(), shown.to_bits(), "baked at {voxel}");
        }
    }

    /// A hidden operand is left out, and shown again it is back.
    #[test]
    fn a_hidden_operand_is_left_out() {
        let (mut doc, ids) = three();
        let folder = combined(&mut doc, ids);
        doc.set_bool_state(ids[2], BoolState { combines: false, op: BoolOp::Cut, blend: 0 });
        refresh(&mut doc);
        let middle = Vec3::new(2.5, 0.0, 0.0);
        assert!(!inside(doc.boolean_result(folder).expect("result"), middle));
        let mut meta = doc.outline().into_iter().find(|meta| meta.id == ids[2]).expect("C");
        meta.visible = false;
        doc.set_meta(&meta);
        refresh(&mut doc);
        assert!(inside(doc.boolean_result(folder).expect("result"), middle), "C still cuts");
    }

    /// A state change is one undo away, and the result follows the undo.
    #[test]
    fn a_state_change_is_undone() {
        let (mut doc, ids) = three();
        let folder = combined(&mut doc, ids);
        let mut history = History::new(crate::DEFAULT_HISTORY_BUDGET);
        let change = doc
            .set_bool_state(ids[2], BoolState { combines: false, op: BoolOp::Cut, blend: 0 })
            .expect("a change");
        history.push(Entry::new(vec![change]));
        refresh(&mut doc);
        let middle = Vec3::new(2.5, 0.0, 0.0);
        assert!(!inside(doc.boolean_result(folder).expect("result"), middle));
        let visible = vec![true; doc.node_count()];
        let _ = history.undo(&mut doc, &visible);
        refresh(&mut doc);
        assert_eq!(doc.bool_state(ids[2]).op, BoolOp::Add);
        assert!(inside(doc.boolean_result(folder).expect("result"), middle));
        // A folder that stops combining has no result.
        doc.set_bool_state(folder, BoolState::default());
        refresh(&mut doc);
        assert!(doc.boolean_result(folder).is_none());
        // And a body cannot be made to combine.
        assert!(
            doc.set_bool_state(ids[0], BoolState { combines: true, op: BoolOp::Add, blend: 0 })
                .is_none()
        );
    }

    /// Saved and read back, the arrangement is as it was; a document with
    /// none gains no section.
    #[test]
    fn the_arrangement_is_saved() {
        let (mut doc, ids) = three();
        let mut plain = Vec::new();
        crate::project::write(&mut plain, &doc, &crate::project::ProjectState::default())
            .expect("written");
        assert!(!plain.windows(8).any(|window| window == TAG), "a section with nothing in it");
        let folder = combined(&mut doc, ids);
        doc.set_bool_state(ids[2], BoolState { combines: false, op: BoolOp::Keep, blend: 0 });
        let mut bytes = Vec::new();
        crate::project::write(&mut bytes, &doc, &crate::project::ProjectState::default())
            .expect("written");
        let (mut read, _) = crate::project::read(&mut bytes.as_slice()).expect("read");
        refresh(&mut read);
        let names = |doc: &Document, id: NodeId| doc.node(id).map(|node| node.name.clone());
        let folder_read = read
            .nodes()
            .iter()
            .find(|node| Some(node.name.clone()) == names(&doc, folder))
            .expect("the folder")
            .id;
        assert!(read.combines(folder_read));
        let c = read.nodes().iter().find(|node| node.name == "C").expect("C").id;
        assert_eq!(read.bool_state(c).op, BoolOp::Keep);
        assert!(read.boolean_result(folder_read).is_some());
    }

    /// Baked, the folder is one body in its place, under its name, with
    /// the result's field; one undo puts it all back.
    #[test]
    fn a_bake_is_the_result_and_is_undone_whole() {
        let (mut doc, ids) = three();
        let folder = combined(&mut doc, ids);
        doc.set_bool_state(ids[2], BoolState { combines: false, op: BoolOp::Cut, blend: 0 });
        refresh(&mut doc);
        let rows_before = doc.node_count();
        let expected: Vec<f32> = (-14..=24)
            .flat_map(|x| (-10..=10).map(move |y| IVec3::new(x, y, 0)))
            .map(|voxel| doc.boolean_result(folder).expect("result").sample_voxel(voxel))
            .collect();

        let changes = doc.bake_boolean(folder).expect("baked");
        let mut history = History::new(crate::DEFAULT_HISTORY_BUDGET);
        history.push(Entry::new(changes));
        refresh(&mut doc);
        assert_eq!(doc.node_count(), 1, "the folder and its operands are one body");
        let baked = doc.nodes()[0].id;
        assert_eq!(doc.nodes()[0].name, "Group");
        let got: Vec<f32> = (-14..=24)
            .flat_map(|x| (-10..=10).map(move |y| IVec3::new(x, y, 0)))
            .map(|voxel| doc.volume(baked).expect("body").sample_voxel(voxel))
            .collect();
        assert_eq!(got, expected);

        let visible = vec![true; doc.node_count()];
        let _ = history.undo(&mut doc, &visible);
        refresh(&mut doc);
        assert_eq!(doc.node_count(), rows_before);
        assert!(doc.combines(folder));
        let names: Vec<&str> = doc.nodes().iter().map(|node| node.name.as_str()).collect();
        assert_eq!(names, ["Group", "Body 1", "B", "C"]);
        // A's own field is back: the middle, which C cut, is inside A again.
        assert!(inside(doc.volume(ids[0]).expect("A"), Vec3::new(2.0, 0.0, 0.0)));
    }

    /// A hidden row stops a bake, which would lose it or leave it out.
    #[test]
    fn a_bake_with_a_hidden_row_is_refused() {
        let (mut doc, ids) = three();
        let folder = combined(&mut doc, ids);
        let mut meta = doc.outline().into_iter().find(|meta| meta.id == ids[1]).expect("B");
        meta.visible = false;
        doc.set_meta(&meta);
        assert_eq!(doc.bake_boolean(folder).err(), Some(BakeRefusal::Hidden));
        assert_eq!(doc.bake_boolean(ids[0]).err(), Some(BakeRefusal::NotBoolean));
    }
}
