// SPDX-License-Identifier: AGPL-3.0-only

//! Helpers shared between the unit tests of several modules, and of the
//! application.
//!
//! Compiled under `cfg(test)` and under the `test-support` feature, which
//! `hani-app` turns on in its `dev-dependencies` alone, so nothing here
//! reaches a release binary (issue 195).
//!
//! Under `cargo test -p hani-core` the integration tests under `tests/` link
//! the crate without the feature, so `tests/hostile_meshes.rs` carries its
//! own copy of [`Noise`]. Under `--workspace`, as CI runs them, cargo unifies
//! the features of the workspace's crates and they get it all the same.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Bound, RangeBounds};
#[cfg(test)]
use std::sync::Arc;

use glam::{IVec3, Vec3};
use proptest::strategy::Strategy;

use crate::brick::{BRICK_VOXELS, Brick, BrickCoord, INSIDE, OUTSIDE};
use crate::brush::{Brush, BrushScratch, MaskOp, Stamp, Symmetry};
use crate::mask::stroke::MaskStroke;
use crate::mesh::{BrickMesh, MeshScratch};
#[cfg(test)]
use crate::paint::{ball::Relief, far_field::Region};
use crate::volume::Volume;

mod census;
mod changes;
mod figure;
mod kept_meshes;
mod kept_regions;
pub mod operations;
mod readings;
mod scratch;
pub(crate) mod sections;
pub use census::Census;
#[cfg(test)]
pub(crate) use census::voxels_of;
pub use changes::{Boxes, Changed, Kept};
pub use figure::{figure, painted_figure};
pub use kept_meshes::{meshes_read, meshes_written};
pub use kept_regions::{regions_read, regions_written};
#[cfg(test)]
pub(crate) use readings::same_mask;
pub use readings::{
    Bytes, assert_file_holds, assert_same_bytes, digest_of, field_digest, mask_bytes,
    painted_cells, same_bricks_and_field, same_grids, side_under, solid_voxels, stored_mask,
    voxels_that_differ,
};
pub use scratch::Scratch;
pub use sections::project_that_comes_to;

/// What an operation copies, visits and marks (`tally.rs`), counted for a test
/// by [`tally::counted`] or [`tally::counted_here`], and for an instrument by [`tally::count_everywhere`].
pub mod tally {
    pub use crate::tally::{
        Grid, Spent, Tally, clock, count_everywhere, counted, counted_here, spent, taken,
    };
}

/// How long a test waits for another thread before it says that nothing will
/// come. No test passes by it: it is long beside anything waited for, on a
/// machine ten times too busy as well, and is there so that a thread that
/// never answers fails a test by name, where it would hold the run for ever.
pub const NOTHING_WILL_COME: std::time::Duration = std::time::Duration::from_secs(300);

/// The moment `by` before now, for a test that says that something was long
/// ago. A clock that began later than that, as it is on Windows and macOS on
/// a machine just started, has no such moment, and taking it away would stop
/// the test (issue 309): there it is the clock's first, near enough.
pub fn ago(by: std::time::Duration) -> std::time::Instant {
    let mut at = std::time::Instant::now();
    if let Some(then) = at.checked_sub(by) {
        return then;
    }
    let mut step = by / 2;
    while step > std::time::Duration::from_millis(1) {
        at = at.checked_sub(step).unwrap_or(at);
        step /= 2;
    }
    at
}

/// A test's wait for what another thread does, in a loop that looks for it.
pub struct Patience {
    what: &'static str,
    began: std::time::Instant,
}

impl Patience {
    /// The wait for `what` begins.
    pub fn with(what: &'static str) -> Self {
        Self { what, began: std::time::Instant::now() }
    }

    /// It has not come yet: let the other threads run a moment, or fail once
    /// [`NOTHING_WILL_COME`] is over.
    #[track_caller]
    pub fn wait(&self) {
        let what = self.what;
        assert!(
            self.began.elapsed() < NOTHING_WILL_COME,
            "{what}: nothing in {NOTHING_WILL_COME:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// Do `work` with `threads` of its own to share it among, whatever the machine
/// has.
#[cfg(test)]
pub(crate) fn on_threads<T: Send>(threads: usize, work: impl FnOnce() -> T + Send) -> T {
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("a pool");
    pool.install(work)
}

/// A seeded xorshift.
///
/// Hand rolled rather than pulled in: `rand` is not a dependency of this
/// workspace, and adding one to shuffle bytes in a test would be a poor trade.
/// The point of seeding it is that a failure is reproducible from the seed
/// printed alongside it, on any machine and in CI, which is what makes a
/// randomised test usable as a gate.
pub struct Noise(pub u64);

impl Noise {
    /// A generator from `seed`, spread through a multiply so that neighbouring
    /// seeds do not produce neighbouring streams.
    pub fn seeded(seed: u64) -> Self {
        Self((seed | 1).wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }

    /// The next 64 bits of the stream. Never runs out, so not an
    /// [`Iterator`]; the lint sees the name now the module is exported to the
    /// application's tests.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A value in `0..limit`, or zero when the range is empty.
    pub fn below(&mut self, limit: usize) -> usize {
        if limit == 0 { 0 } else { (self.next() % limit as u64) as usize }
    }

    pub fn byte(&mut self) -> u8 {
        (self.next() >> 24) as u8
    }
}

/// One stroke of the mask tool, of one stamp, through the door the
/// application paints the mask by ([`MaskStroke`]). A test that wants
/// stamps to compound calls it again: each call is a stroke of its own.
pub fn mask_dab(volume: &mut Volume, brush: &Brush, stamp: &Stamp, op: MaskOp) {
    let mut stroke = MaskStroke::new(op);
    stroke.stamp(brush, volume, stamp, Symmetry::OFF, Vec3::ZERO, &mut BrushScratch::new());
}

/// A cube of solid material `side` bricks along each edge, every brick of it
/// one value and so a map entry and no array: a body of a great many bricks
/// that costs next to nothing, as the deep middle of a large sculpt does. No
/// surface is put round it, so it is for the file and for counting, not for
/// sculpting on.
pub fn solid_bricks(voxel_size: f32, side: i32) -> Volume {
    let mut volume = Volume::new(voxel_size);
    for at in 0..side.pow(3) {
        let coord = IVec3::new(at % side, at / side % side, at / (side * side));
        volume.insert_brick(BrickCoord(coord), Brick::Uniform(INSIDE));
    }
    volume
}

/// Assert two volumes hold the same field, brick for brick.
///
/// Compared through the storage rather than by sampling every voxel,
/// which makes it a memcmp per brick instead of a hash lookup per voxel.
/// The representation has to match too: a brick the unskipped path made
/// dense and then found it had not changed is rolled back to the tile it
/// was, so a difference there would mean one path is leaving 128 KB behind.
///
/// Shared rather than copied because the plane cut needs exactly the
/// comparison the brush's skipping tests need -- "bit-identical" is the same
/// claim whichever operation is making it, and two copies of it would drift.
pub fn assert_same_field(a: &Volume, b: &Volume, what: &str) {
    let mut left: Vec<BrickCoord> = a.brick_coords().collect();
    let mut right: Vec<BrickCoord> = b.brick_coords().collect();
    left.sort();
    right.sort();
    assert_eq!(left, right, "{what}: different bricks are stored");

    for coord in left {
        match (a.brick(coord), b.brick(coord)) {
            (Some(Brick::Uniform(x)), Some(Brick::Uniform(y))) => {
                assert_eq!(x, y, "{what}: tile {coord:?} differs");
            }
            (Some(Brick::Dense(x)), Some(Brick::Dense(y))) => {
                assert!(x[..] == y[..], "{what}: brick {coord:?} differs");
            }
            (x, y) => panic!(
                "{what}: brick {coord:?} is stored differently: {:?} against {:?}",
                x.map(|brick| matches!(brick, Brick::Dense(_))),
                y.map(|brick| matches!(brick, Brick::Dense(_))),
            ),
        }
    }
}

/// Assert two volumes hold the same field to the bit, which
/// [`assert_same_field`] does not quite: it takes a nought and a minus
/// nought for the same number, and they are not the same bits.
pub fn assert_same_bits(a: &Volume, b: &Volume, what: &str) {
    assert_same_field(a, b, what);
    for coord in a.brick_coords() {
        let same = match (a.brick(coord), b.brick(coord)) {
            (Some(Brick::Uniform(x)), Some(Brick::Uniform(y))) => x.to_bits() == y.to_bits(),
            (Some(Brick::Dense(x)), Some(Brick::Dense(y))) => {
                x.iter().zip(y.iter()).all(|(x, y)| x.to_bits() == y.to_bits())
            }
            _ => false,
        };
        assert!(same, "{what}: brick {coord:?} differs in the sign of a nought");
    }
}

/// Whether two volumes hold the same field to the bit, however each keeps
/// it: what [`Volume::sample_voxel`] would answer at every voxel, compared a
/// brick at a time.
///
/// Unlike [`assert_same_field`] it does not ask the bricks to be kept the
/// same way. An undo that puts a tile back as a dense brick of its one
/// value, or a brick of [`OUTSIDE`] stored where the other has none, is the
/// same field here, as it is to every voxel read. It is what the
/// application's tests mean by "the same body", where a stroke and its undo
/// need not leave the storage as they found it.
///
/// Voxel by voxel this was one hash lookup a voxel, tens of millions on the
/// application's 30 mm ball; this is one lookup a brick and a pass over the
/// dense ones (issue 195). The voxel size is not compared, as a voxel read
/// does not compare it.
pub fn same_field(a: &Volume, b: &Volume) -> bool {
    let only_in_b = b.brick_coords().filter(|&coord| a.brick(coord).is_none());
    a.brick_coords().chain(only_in_b).all(|coord| same_brick(a.brick(coord), b.brick(coord)))
}

/// The relief for a ball of `radius_mm`, worked out within `by_mm` of each of
/// `points` and no further: for a test that reads it nowhere else. It reads
/// there what the whole body's relief reads, to the bit (a test of
/// `paint/ball.rs` holds it to that), for a part of the cost. Where a relief
/// is not worked out it reads flat, which many a test would be content with,
/// so it is asked whether it is.
#[cfg(test)]
pub(crate) fn relief_round(
    volume: &Volume,
    radius_mm: f32,
    points: &[Vec3],
    by_mm: f32,
) -> Arc<Relief> {
    let round = |at: &Vec3| Region { lo: *at - Vec3::splat(by_mm), hi: *at + Vec3::splat(by_mm) };
    let regions: Vec<Region> = points.iter().map(round).collect();
    let relief = volume.relief_over(radius_mm, &regions);
    for region in &regions {
        assert!(relief.covers(radius_mm, region.lo, region.hi), "not worked out: {region:?}");
    }
    relief
}

/// Whether two stored bricks, or the absence of one, read the same in every
/// voxel, to the bit.
pub(crate) fn same_brick(x: Option<&Brick>, y: Option<&Brick>) -> bool {
    let tile = |brick: Option<&Brick>| match brick {
        None => Some(OUTSIDE.to_bits()),
        Some(Brick::Uniform(value)) => Some(value.to_bits()),
        Some(Brick::Dense(_)) => None,
    };
    fn dense(brick: Option<&Brick>) -> Option<&[f32]> {
        match brick {
            Some(Brick::Dense(values)) => Some(&values[..]),
            _ => None,
        }
    }
    match (tile(x), tile(y)) {
        (Some(x), Some(y)) => x == y,
        (Some(x), None) => dense(y).is_some_and(|y| y.iter().all(|v| v.to_bits() == x)),
        (None, Some(y)) => dense(x).is_some_and(|x| x.iter().all(|v| v.to_bits() == y)),
        (None, None) => match (dense(x), dense(y)) {
            (Some(x), Some(y)) => {
                debug_assert_eq!(x.len(), BRICK_VOXELS);
                x.iter().zip(y).all(|(x, y)| x.to_bits() == y.to_bits())
            }
            _ => false,
        },
    }
}

/// The mesh of every brick of `volume` that has one, as the application
/// draws it with Creases on, flattened to bytes so that two are the same
/// mesh when they are the same bytes. A brick with no triangles is not in
/// the map.
///
/// Every stored brick and the twenty-six round each is asked, because a
/// brick with no voxels of its own still owns the quads on its low faces.
///
/// For the rule the marks for the remesh are there to keep: after an edit,
/// no brick is drawn from a mesh that is no longer the one its voxels make
/// ([`bricks_drawn_differently`]).
///
/// What is compared is the whole of what is drawn: what
/// [`Volume::mesh_brick`] makes (the geometry, the mask, the paint and the
/// finish), and the normals and the crease shading of [`Volume::mesh_drawn`],
/// which read furthest past a brick's faces ([`crate::mesh::MESH_REACH`]).
/// With Creases off the application draws the same mesh less the creases, so a
/// brick drawn differently that way is drawn differently here too, and there
/// is no second form to ask for.
pub fn meshes(volume: &Volume) -> BTreeMap<BrickCoord, Vec<u8>> {
    let mut coords = BTreeSet::new();
    for coord in volume.brick_coords() {
        for index in 0..27 {
            let around = IVec3::new(index % 3, index / 3 % 3, index / 9) - IVec3::ONE;
            coords.insert(BrickCoord(coord.0 + around));
        }
    }
    let mut scratch = MeshScratch::new();
    let mut mesh = BrickMesh::default();
    let mut drawn = BTreeMap::new();
    for coord in coords {
        volume.mesh_drawn(coord, true, &mut scratch, &mut mesh);
        if mesh.is_empty() {
            continue;
        }
        drawn.insert(coord, mesh_bytes(&mesh));
    }
    drawn
}

/// Every byte `mesh` is drawn from, one array after another: two meshes with
/// the same bytes are drawn the same.
pub fn mesh_bytes(mesh: &BrickMesh) -> Vec<u8> {
    // Taken apart by name, so that a field added to a mesh does not
    // compile until it is counted here.
    let BrickMesh { vertices, indices, cells, mask, paint, finish, cavity } = mesh;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(bytemuck::cast_slice(vertices));
    bytes.extend_from_slice(bytemuck::cast_slice(indices));
    bytes.extend_from_slice(bytemuck::cast_slice(cells));
    bytes.extend_from_slice(mask);
    bytes.extend_from_slice(bytemuck::cast_slice(paint));
    bytes.extend_from_slice(bytemuck::cast_slice(finish));
    bytes.extend_from_slice(cavity);
    bytes
}

/// The bricks whose mesh is not the same in `before` and `after`
/// ([`meshes`]), in order: the ones an edit between the two has to have
/// marked for the remesh, or they are drawn as they were.
pub fn bricks_drawn_differently(
    before: &BTreeMap<BrickCoord, Vec<u8>>,
    after: &BTreeMap<BrickCoord, Vec<u8>>,
) -> Vec<BrickCoord> {
    let all: BTreeSet<BrickCoord> = before.keys().chain(after.keys()).copied().collect();
    all.into_iter().filter(|coord| before.get(coord) != after.get(coord)).collect()
}

/// Assert that an edit left nothing drawn as it was that is no longer so:
/// every brick whose mesh is not the same in `before` and `after`
/// ([`meshes`], taken either side of the edit) is among `marked`, the
/// bricks the edit marked for the remesh ([`Volume::take_dirty`]).
///
/// It is the least the marks may be, for everything drawn, the crease
/// shading with the rest. More may be marked than was drawn differently: a
/// writer marks by the box round the voxels it changed in each brick, and
/// as far round it as a mesh reads ([`crate::mesh::MESH_REACH`]), and a
/// changed voxel away from the surface is drawn by nothing. The most they
/// may be is [`Boxes::reached`], and [`Marks`] asks for both.
pub fn assert_marked_where_drawn_differently(
    before: &BTreeMap<BrickCoord, Vec<u8>>,
    after: &BTreeMap<BrickCoord, Vec<u8>>,
    marked: &[BrickCoord],
    what: &str,
) {
    let marked: BTreeSet<BrickCoord> = marked.iter().copied().collect();
    let stale: Vec<BrickCoord> = bricks_drawn_differently(before, after)
        .into_iter()
        .filter(|coord| !marked.contains(coord))
        .collect();
    assert!(stale.is_empty(), "{what}: drawn differently and not marked for the remesh: {stale:?}");
}

/// Assert that `marked` has no brick but those of `reached`
/// ([`Boxes::reached`]): the other end of
/// [`assert_marked_where_drawn_differently`].
pub fn assert_marked_no_more_than(
    reached: &BTreeSet<BrickCoord>,
    marked: &[BrickCoord],
    what: &str,
) {
    let over: BTreeSet<_> = marked.iter().filter(|coord| !reached.contains(coord)).collect();
    assert!(
        over.is_empty(),
        "{what}: marked for the remesh and nothing its mesh reads was changed: {over:?}"
    );
}

/// What a body marks for the remesh, held from both ends after each step of
/// a test: every brick drawn differently is marked, and none that reads
/// nothing changed.
pub struct Marks {
    drawn: BTreeMap<BrickCoord, Vec<u8>>,
    /// The body as the edit or the gesture found it.
    start: Kept,
    /// What a gesture has changed of `start` by its last step.
    laid: Boxes,
}

impl Marks {
    /// From `volume` as it stands, whose marks are taken.
    pub fn of(volume: &mut Volume) -> Self {
        volume.take_dirty(&mut Vec::new());
        Marks { drawn: meshes(volume), start: Kept::of(volume), laid: Boxes::default() }
    }

    /// Take what one edit marked and hold it to what the edit did. How many
    /// bricks it marked and how many are drawn differently.
    pub fn hold(&mut self, volume: &mut Volume, what: &str) -> (usize, usize) {
        let held = self.hold_step(volume, what);
        self.start.changes(volume);
        self.laid = Boxes::default();
        held
    }

    /// [`Marks::hold`] for one step of a gesture that puts back what it
    /// changed and lays it again from where it began: what the last step
    /// changed may be marked as well as what this one does.
    pub fn hold_step(&mut self, volume: &mut Volume, what: &str) -> (usize, usize) {
        let mut marked = Vec::new();
        volume.take_dirty(&mut marked);
        let now = meshes(volume);
        assert_marked_where_drawn_differently(&self.drawn, &now, &marked, what);
        let last = std::mem::replace(&mut self.laid, self.start.boxes(volume));
        let reached = last.with(self.start.boxes(volume)).reached();
        assert_marked_no_more_than(&reached, &marked, what);
        let differently = bricks_drawn_differently(&self.drawn, &now).len();
        self.drawn = now;
        (marked.len(), differently)
    }
}

/// How many even steps [`float_in`] divides a range into: as many as an f32
/// has bits of significand. A step is the range's width over this. On one
/// side of zero the width is at most the larger end's size, so a step is no
/// coarser than the floats just below that end; across zero the width may be
/// twice it, and a step twice as coarse: 2^-23 for `-1.0..1.0`, where the
/// floats below 1 are 2^-24 apart (arithmetic).
const FLOAT_STEPS: u32 = 1 << f32::MANTISSA_DIGITS;

/// A property test's float, drawn evenly from `range` (`low..high` or
/// `low..=high`), in place of proptest's own float range.
///
/// proptest 1.12.0's float sampler fails a debug assertion of its own when
/// `|low| < |high|` and `|low|` is not a whole number of `high`'s last-place
/// steps: its first split walks down from `high` in negative steps, overshoots
/// `low`, and a draw that lands in the overshoot is held to
/// `self.low - result < initial.step`, which a negative step never meets.
/// By arithmetic `0.3..3.0` trips it once in 60 million draws (ten in a
/// billion, counted); issue 534 has the arithmetic and a range that trips it
/// one draw in eight.
///
/// So the draw is an integer, which proptest samples soundly, scaled into the
/// range. It shrinks toward `low`. Its ends are finite, and so is their
/// difference: `-f32::MAX..f32::MAX` is refused.
pub fn float_in(range: impl RangeBounds<f32>) -> impl Strategy<Value = f32> + Clone {
    let Bound::Included(&low) = range.start_bound() else {
        panic!("a float range starts at a value it includes");
    };
    let (high, last) = match range.end_bound() {
        Bound::Included(&high) => (high, FLOAT_STEPS),
        Bound::Excluded(&high) => (high, FLOAT_STEPS - 1),
        Bound::Unbounded => panic!("a float range has an end"),
    };
    assert!(
        low.is_finite() && high.is_finite() && (low < high || last == FLOAT_STEPS && low == high),
        "no float lies in {low}..{high}"
    );
    assert!((high - low).is_finite(), "{low}..{high} is wider than an f32 holds");
    (0..=last).prop_map(move |step| float_at(low, high, last, step))
}

/// The float of step `step` of [`float_in`]'s range from `low` to `high`,
/// whose last step is `last`: [`FLOAT_STEPS`] where the range holds `high`.
fn float_at(low: f32, high: f32, last: u32, step: u32) -> f32 {
    // The sum below may fall short of `high` at the last step (for
    // `0.04..=0.2` it is 0.19999999), and may round up onto it before.
    if step == FLOAT_STEPS {
        return high;
    }
    // Exact: `step` and `FLOAT_STEPS` are integers an f32 holds, and the
    // second is a power of two.
    let along = step as f32 / FLOAT_STEPS as f32;
    let most = if last == FLOAT_STEPS { high } else { high.next_down() };
    (low + (high - low) * along).clamp(low, most)
}

/// A box of voxels, from the first to the one past the last.
#[cfg(test)]
pub(crate) type Block = ([i32; 3], [i32; 3]);

/// How far a voxel stands from the face of a box, below nought inside it.
#[cfg(test)]
pub(crate) fn from_the_face(at: Vec3, (first, past): Block) -> f32 {
    let (first, past) = (IVec3::from(first).as_vec3(), IVec3::from(past).as_vec3());
    (first - 0.5 - at).max(at - past + 0.5).max_element()
}

/// A body of boxes, a voxel to a millimetre.
#[cfg(test)]
pub(crate) fn body_of(blocks: &[Block]) -> Volume {
    let mut volume = Volume::new(1.0);
    for block in blocks {
        let (first, past) = (IVec3::from(block.0).as_vec3(), IVec3::from(block.1).as_vec3());
        volume.edit_box(first - 4.0, past + 4.0, |at, value| {
            value.min(from_the_face(at, *block).clamp(INSIDE, OUTSIDE))
        });
    }
    volume
}

/// The pieces of a body, largest first: found a voxel at a time, by
/// nothing that the walks under test have.
#[cfg(test)]
pub(crate) fn pieces_of(volume: &Volume) -> Vec<rustc_hash::FxHashSet<IVec3>> {
    in_pieces(
        (volume.brick_coords())
            .flat_map(|coord| {
                (0..crate::brick::BRICK_DIM.pow(3) as i32).map(move |index| {
                    let dim = crate::brick::BRICK_DIM as i32;
                    coord.origin() + IVec3::new(index % dim, index / dim % dim, index / dim / dim)
                })
            })
            .filter(|voxel| volume.sample_voxel(*voxel) < 0.0)
            .collect(),
    )
}

/// The pieces that voxels lie in, joined through faces, largest first.
#[cfg(test)]
pub(crate) fn in_pieces(
    mut left: rustc_hash::FxHashSet<IVec3>,
) -> Vec<rustc_hash::FxHashSet<IVec3>> {
    let mut pieces = Vec::new();
    while let Some(voxel) = left.iter().next().copied() {
        left.remove(&voxel);
        let (mut piece, mut waiting) = (rustc_hash::FxHashSet::default(), vec![voxel]);
        while let Some(voxel) = waiting.pop() {
            piece.insert(voxel);
            waiting.extend(
                crate::cavity::DIRECTIONS
                    .map(|step| voxel + step)
                    .iter()
                    .filter(|at| left.remove(*at)),
            );
        }
        pieces.push(piece);
    }
    pieces.sort_by_key(|piece| std::cmp::Reverse(piece.len()));
    pieces
}

/// Mask every voxel of `volume` whose world position `keep` accepts.
pub fn mask_where(volume: &mut Volume, keep: impl Fn(Vec3) -> bool + Sync) {
    let coords: Vec<BrickCoord> = volume.brick_coords().collect();
    for coord in coords {
        let lo = coord.origin();
        let hi = coord.max_voxel();
        volume.edit_mask(
            lo,
            hi,
            |_, world, byte| {
                if keep(world) { crate::mask::PROTECTED } else { byte }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brick::BRICK_DIM;
    use proptest::prelude::*;

    /// The comparison [`same_field`] stands in for: every voxel of every
    /// brick either volume stores, read one at a time.
    fn voxel_by_voxel(a: &Volume, b: &Volume) -> bool {
        let dim = BRICK_DIM as i32;
        a.brick_coords().chain(b.brick_coords()).all(|coord| {
            let origin = coord.origin();
            (0..dim).all(|z| {
                (0..dim).all(|y| {
                    (0..dim).all(|x| {
                        let at = origin + glam::IVec3::new(x, y, z);
                        a.sample_voxel(at).to_bits() == b.sample_voxel(at).to_bits()
                    })
                })
            })
        })
    }

    /// One brick of a fixture: absent, a tile, or dense, with some voxels
    /// set to other values (a later one of the same voxel wins).
    #[derive(Debug, Clone)]
    pub(super) enum Kept {
        Absent,
        Tile(f32),
        Dense(f32, Vec<(usize, f32)>),
    }

    impl Kept {
        /// This brick read as a voxel read reads it, with one voxel changed
        /// by `edit`: dense whatever it was kept as.
        fn edited(&self, index: usize, edit: Edit) -> Kept {
            let (fill, mut odd) = match self {
                Kept::Absent => (OUTSIDE, Vec::new()),
                Kept::Tile(value) => (*value, Vec::new()),
                Kept::Dense(fill, odd) => (*fill, odd.clone()),
            };
            let was = odd.iter().rev().find(|(at, _)| *at == index).map_or(fill, |(_, v)| *v);
            odd.push((index, edit.applied(was)));
            Kept::Dense(fill, odd)
        }
    }

    /// What is done to one voxel of the second volume.
    #[derive(Debug, Clone, Copy)]
    enum Edit {
        /// Its sign turned over: a nought to a minus nought, which only a
        /// comparison of the bits tells apart.
        Negated,
        /// Set to a value, perhaps the one it had.
        Set(f32),
    }

    impl Edit {
        fn applied(self, was: f32) -> f32 {
            match self {
                Edit::Negated => -was,
                Edit::Set(value) => value,
            }
        }
    }

    /// How the second volume differs from the first: in one brick, drawn
    /// again whole, or in one voxel of it.
    #[derive(Debug, Clone)]
    enum Change {
        Redrawn(Kept),
        Voxel(usize, Edit),
    }

    /// The values a brick is made of: the background, both noughts, and two
    /// distances, so that ties and near misses come up often.
    fn value() -> impl Strategy<Value = f32> {
        prop_oneof![Just(OUTSIDE), Just(0.0_f32), Just(-0.0_f32), Just(-1.0_f32), Just(0.25_f32)]
    }

    pub(super) fn kept() -> impl Strategy<Value = Kept> {
        prop_oneof![
            Just(Kept::Absent),
            value().prop_map(Kept::Tile),
            (value(), proptest::collection::vec((0..BRICK_VOXELS, value()), 0..=1))
                .prop_map(|(fill, odd)| Kept::Dense(fill, odd)),
        ]
    }

    fn change() -> impl Strategy<Value = Change> {
        let edit = prop_oneof![Just(Edit::Negated), value().prop_map(Edit::Set)];
        prop_oneof![
            kept().prop_map(Change::Redrawn),
            (0..BRICK_VOXELS, edit).prop_map(|(index, edit)| Change::Voxel(index, edit)),
        ]
    }

    /// Two volumes of four bricks that agree everywhere but in one brick, so
    /// that what that brick answers is what the whole answers. Drawn apart,
    /// three other pairs agreeing by chance came up about one case in
    /// seventy, and a fault in one branch of the comparison went unseen
    /// (the review of pull request 484).
    pub(super) fn pair() -> impl Strategy<Value = (Vec<Kept>, Vec<Kept>)> {
        (proptest::collection::vec(kept(), 4), 0..4_usize, change()).prop_map(|(a, at, change)| {
            let mut b = a.clone();
            b[at] = match change {
                Change::Redrawn(kept) => kept,
                Change::Voxel(index, edit) => a[at].edited(index, edit),
            };
            (a, b)
        })
    }

    /// Four bricks side by side, each kept as `bricks` says.
    pub(super) fn volume(bricks: &[Kept]) -> Volume {
        let mut volume = Volume::new(0.25);
        for (at, kept) in bricks.iter().enumerate() {
            let coord = BrickCoord::new(at as i32 % 2, at as i32 / 2, 0);
            match kept {
                Kept::Absent => {}
                Kept::Tile(value) => volume.insert_brick(coord, Brick::Uniform(*value)),
                Kept::Dense(fill, odd) => {
                    let mut brick = Brick::dense_filled(*fill);
                    let values = brick.make_dense();
                    for (index, value) in odd {
                        values[*index] = *value;
                    }
                    volume.insert_brick(coord, brick);
                }
            }
        }
        volume
    }

    /// A time longer than the clock has run is no moment of it, on any
    /// machine: the longest there is stands for a machine just started.
    #[test]
    fn long_ago_is_a_moment_though_the_clock_is_younger() {
        use std::time::{Duration, Instant};
        assert_eq!(Instant::now().checked_sub(Duration::MAX), None, "the fixture is a real moment");
        let then = ago(Duration::MAX);
        assert!(then <= ago(Duration::from_secs(1)), "it is not long ago");
        let before = Instant::now();
        let then = ago(Duration::from_millis(5));
        assert!(before.checked_sub(Duration::from_millis(5)).is_none_or(|early| then >= early));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(96))]

        /// Brick by brick says what voxel by voxel says, whatever each
        /// brick is kept as.
        #[test]
        fn same_field_agrees_with_reading_every_voxel((a, b) in pair()) {
            let (a, b) = (volume(&a), volume(&b));
            prop_assert_eq!(same_field(&a, &b), voxel_by_voxel(&a, &b));
            prop_assert_eq!(same_field(&b, &a), voxel_by_voxel(&a, &b));
        }
    }

    /// The edge cases by name: a tile and a dense brick of its value are the
    /// same field, so are an absent brick and a tile of the background, and
    /// a nought and a minus nought are not, in a tile or in a dense brick;
    /// and two dense bricks that differ in one voxel past the first differ.
    #[test]
    fn a_brick_kept_another_way_is_the_same_field() {
        let tile = volume(&[Kept::Tile(-1.0)]);
        let dense = |fill: f32, odd: &[(usize, f32)]| volume(&[Kept::Dense(fill, odd.to_vec())]);
        assert!(same_field(&tile, &dense(-1.0, &[])));
        assert!(!same_field(&tile, &dense(-1.0, &[(77, -0.5)])));
        assert!(same_field(&volume(&[]), &volume(&[Kept::Tile(OUTSIDE)])));
        assert!(same_field(&volume(&[]), &dense(OUTSIDE, &[])));
        assert!(!same_field(&volume(&[Kept::Tile(0.0)]), &volume(&[Kept::Tile(-0.0)])));
        assert!(!same_field(&volume(&[]), &tile));
        assert!(same_field(&dense(-1.0, &[(77, -0.5)]), &dense(-1.0, &[(77, -0.5)])));
        assert!(!same_field(&dense(-1.0, &[]), &dense(-1.0, &[(77, -0.5)])));
        // To the very last voxel, which an index drawn from all of them is
        // about once in 32,768.
        for odd in [0, BRICK_VOXELS - 1] {
            let odd = dense(-1.0, &[(odd, -0.5)]);
            assert!(!same_field(&dense(-1.0, &[]), &odd) && !same_field(&tile, &odd));
        }
        assert!(!same_field(&dense(0.0, &[]), &dense(-0.0, &[])));
        assert!(!same_field(&dense(0.25, &[(77, 0.0)]), &dense(0.25, &[(77, -0.0)])));
    }

    /// Every float [`float_in`] draws lies in its range, in ranges proptest's
    /// own float range trips its sampler on (issue 534) and in one whose end
    /// the scaled sum rounds onto. The first range here trips proptest's
    /// sampler one draw in eight, `0.3..3.0` is the range of the test where
    /// it was seen, and about half the steps of `1.0..1.0 + EPSILON` add up
    /// to its end, which a half-open range leaves out.
    #[test]
    fn a_float_drawn_in_a_range_lies_in_it() {
        use proptest::strategy::ValueTree;
        use proptest::test_runner::TestRunner;
        let ranges = [
            (1.0 - f32::EPSILON / 2.0, 1.0 + f32::EPSILON),
            (0.3, 3.0),
            (-0.3, 3.0),
            (-3.0, 0.3),
            (0.001, 5000.0),
            (1.0, 1.0 + f32::EPSILON),
        ];
        fn draw(runner: &mut TestRunner, strategy: impl Strategy<Value = f32>) -> f32 {
            strategy.new_tree(runner).unwrap().current()
        }
        let mut runner = TestRunner::deterministic();
        for _ in 0..1024 {
            for (low, high) in ranges {
                let value = draw(&mut runner, float_in(low..high));
                assert!(low <= value && value < high, "{value} drawn in {low}..{high}");
                let value = draw(&mut runner, float_in(low..=high));
                assert!(low <= value && value <= high, "{value} drawn in {low}..={high}");
            }
            assert_eq!(draw(&mut runner, float_in(1.5..=1.5)), 1.5);
        }
    }

    /// The first step of a range is its low end, and the last step of one
    /// that holds its high end is that end, where the scaled sum falls short
    /// of it (`0.04..=0.2`, found in review) as where it does not; the last
    /// step of one that leaves it out is below it. The steps are asked for
    /// directly: an even draw meets the last one once in 2^24.
    #[test]
    fn a_float_range_draws_both_its_ends() {
        let ranges = [
            (0.04, 0.2),
            (0.3, 3.0),
            (-0.9, 0.3),
            (0.02, 1.0),
            (-1.0, 1.0),
            (0.001, 5000.0),
            (0.0, f32::MAX),
        ];
        for (low, high) in ranges {
            assert_eq!(float_at(low, high, FLOAT_STEPS, 0), low, "the first of {low}..={high}");
            assert_eq!(
                float_at(low, high, FLOAT_STEPS, FLOAT_STEPS),
                high,
                "the last of {low}..={high}"
            );
            assert_eq!(float_at(low, high, FLOAT_STEPS - 1, 0), low, "the first of {low}..{high}");
            let last = float_at(low, high, FLOAT_STEPS - 1, FLOAT_STEPS - 1);
            assert!(low < last && last < high, "the last of {low}..{high} is {last}");
        }
    }

    /// A range whose ends are floats but whose width is not is refused for
    /// being too wide, and not as a range no float lies in (found in review).
    #[test]
    #[should_panic(expected = "is wider than an f32 holds")]
    fn a_range_too_wide_to_measure_is_refused_as_too_wide() {
        let _ = float_in(-f32::MAX..f32::MAX);
    }

    /// A test's [`Scratch`] is gone when the test is done, passed or failed:
    /// with a file in it, with a folder in it a test made read-only, and
    /// when the test panics (a failed assertion is a panic).
    #[test]
    fn a_scratch_folder_is_gone_when_its_test_is_done() {
        let kept = Scratch::new("scratch-passed");
        let passed = kept.to_path_buf();
        std::fs::write(kept.join("a file"), b"bytes").unwrap();
        std::fs::create_dir(kept.join("shut")).unwrap();
        std::fs::write(kept.join("shut").join("inside"), b"bytes").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let shut = std::fs::Permissions::from_mode(0o500);
            std::fs::set_permissions(kept.join("shut"), shut).unwrap();
        }
        assert!(passed.is_dir(), "no folder was made");
        drop(kept);
        assert!(!passed.exists(), "a folder of a test that passed is left");

        let mut failed = None;
        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let kept = Scratch::new("scratch-failed");
            std::fs::write(kept.join("a file"), b"bytes").unwrap();
            failed = Some(kept.to_path_buf());
            assert_eq!(1, 2, "the test fails here");
        }));
        assert!(unwound.is_err(), "the test did not fail");
        let failed = failed.expect("the folder was made");
        assert!(!failed.exists(), "a folder of a test that failed is left");
    }

    /// A file in a [`Scratch`] that is linked from outside it is somebody
    /// else's too, and one a link points at is theirs alone: neither one's
    /// mode is changed when the folder goes (issue 599).
    #[cfg(unix)]
    #[test]
    fn a_file_linked_from_outside_keeps_its_mode() {
        use std::os::unix::fs::PermissionsExt;
        let theirs = Scratch::new("scratch-theirs");
        let (linked, pointed_at) = (theirs.join("linked"), theirs.join("pointed at"));
        let kept = Scratch::new("scratch-linked");
        for file in [&linked, &pointed_at] {
            std::fs::write(file, b"bytes").unwrap();
            std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o444)).unwrap();
        }
        std::fs::hard_link(&linked, kept.join("mine")).unwrap();
        std::os::unix::fs::symlink(&pointed_at, kept.join("a link")).unwrap();
        let gone = kept.to_path_buf();
        drop(kept);
        assert!(!gone.exists(), "the folder is left");
        for file in [&linked, &pointed_at] {
            let mode = std::fs::metadata(file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o444, "{} was opened up", file.display());
        }
    }

    /// Two tests that ask for a folder of one name, side by side, are given
    /// two folders, and the one dropped first leaves the other's alone.
    #[test]
    fn two_scratch_folders_of_one_name_are_two_folders() {
        let (first, second) = (Scratch::new("scratch-twice"), Scratch::new("scratch-twice"));
        assert_ne!(first.to_path_buf(), second.to_path_buf());
        std::fs::write(first.join("mine"), b"first").unwrap();
        assert!(!second.join("mine").exists(), "the second sees the first's file");
        drop(second);
        assert_eq!(std::fs::read(first.join("mine")).unwrap(), b"first", "the second took it");
    }
}
